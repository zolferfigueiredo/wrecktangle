use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(windows)]
use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
#[cfg(windows)]
use windows::core::PWSTR;

pub struct Language {
    pub code: &'static str,
    pub name: &'static str,
    /// The BCP 47 locale DirectWrite shapes the language's text with, which
    /// also picks the right font fallback for Han characters.
    pub locale: &'static str,
    catalog: &'static str,
}

pub const LANGUAGES: [Language; 12] = [
    Language {
        code: "de",
        name: "Deutsch",
        locale: "de-DE",
        catalog: include_str!("../lang/de.json"),
    },
    Language {
        code: "en",
        name: "English",
        locale: "en-US",
        catalog: include_str!("../lang/en.json"),
    },
    Language {
        code: "es",
        name: "Español",
        locale: "es-ES",
        catalog: include_str!("../lang/es.json"),
    },
    Language {
        code: "fr",
        name: "Français",
        locale: "fr-FR",
        catalog: include_str!("../lang/fr.json"),
    },
    Language {
        code: "it",
        name: "Italiano",
        locale: "it-IT",
        catalog: include_str!("../lang/it.json"),
    },
    Language {
        code: "pl",
        name: "Polski",
        locale: "pl-PL",
        catalog: include_str!("../lang/pl.json"),
    },
    Language {
        code: "pt",
        name: "Português",
        locale: "pt-BR",
        catalog: include_str!("../lang/pt.json"),
    },
    Language {
        code: "ru",
        name: "Русский",
        locale: "ru-RU",
        catalog: include_str!("../lang/ru.json"),
    },
    Language {
        code: "uk",
        name: "Українська",
        locale: "uk-UA",
        catalog: include_str!("../lang/uk.json"),
    },
    Language {
        code: "zh",
        name: "中文",
        locale: "zh-CN",
        catalog: include_str!("../lang/zh.json"),
    },
    Language {
        code: "ja",
        name: "日本語",
        locale: "ja-JP",
        catalog: include_str!("../lang/ja.json"),
    },
    Language {
        code: "ko",
        name: "한국어",
        locale: "ko-KR",
        catalog: include_str!("../lang/ko.json"),
    },
];

const ENGLISH: usize = 1;

/// The system's name in text such as "Reserved by {system}".
pub const SYSTEM: &str = if cfg!(target_os = "linux") {
    "Linux"
} else {
    "Windows"
};

static CURRENT: AtomicUsize = AtomicUsize::new(ENGLISH);
static TABLES: OnceLock<Vec<HashMap<String, String>>> = OnceLock::new();

fn tables() -> &'static [HashMap<String, String>] {
    TABLES.get_or_init(|| {
        LANGUAGES
            .iter()
            .map(|language| {
                serde_json::from_str(language.catalog).expect("every catalog is valid JSON")
            })
            .collect()
    })
}

pub fn index_of(code: &str) -> Option<usize> {
    LANGUAGES.iter().position(|language| language.code == code)
}

pub fn is_supported(code: &str) -> bool {
    index_of(code).is_some()
}

pub fn set(code: &str) -> bool {
    match index_of(code) {
        Some(index) => {
            CURRENT.store(index, Ordering::Relaxed);
            true
        }
        None => false,
    }
}

pub fn current_index() -> usize {
    CURRENT.load(Ordering::Relaxed)
}

// Each CJK language uses its own Windows UI font, so Han characters never
// come out of another language's font (simplified Chinese glyphs differ from
// Japanese ones).
pub fn ui_font() -> &'static str {
    match LANGUAGES[current_index()].code {
        "zh" => "Microsoft YaHei UI",
        "ja" => "Yu Gothic UI",
        "ko" => "Malgun Gothic",
        _ => "",
    }
}

pub fn t(key: &str) -> String {
    lookup(current_index(), key)
}

#[cfg(test)]
pub fn t_in(code: &str, key: &str) -> String {
    lookup(index_of(code).unwrap_or(ENGLISH), key)
}

fn lookup(index: usize, key: &str) -> String {
    let tables = tables();
    tables[index]
        .get(key)
        .or_else(|| tables[ENGLISH].get(key))
        .cloned()
        .unwrap_or_else(|| key.to_string())
}

pub fn format(key: &str, vars: &[(&str, &str)]) -> String {
    fill(t(key), vars)
}

#[cfg(test)]
pub fn format_in(code: &str, key: &str, vars: &[(&str, &str)]) -> String {
    fill(t_in(code, key), vars)
}

fn fill(mut text: String, vars: &[(&str, &str)]) -> String {
    for (name, value) in vars {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

pub fn pick_supported<S: AsRef<str>>(tags: &[S]) -> &'static str {
    tags.iter()
        .filter_map(|tag| tag.as_ref().get(..2))
        .find_map(|prefix| {
            let prefix = prefix.to_ascii_lowercase();
            LANGUAGES
                .iter()
                .find(|language| language.code == prefix)
                .map(|language| language.code)
        })
        .unwrap_or("en")
}

#[cfg(windows)]
pub fn detect_system() -> &'static str {
    pick_supported(&preferred_ui_languages())
}

#[cfg(not(windows))]
pub fn detect_system() -> &'static str {
    let var = |name: &str| std::env::var(name).ok();
    pick_supported(&locale_tags([
        var("LANGUAGE").as_deref(),
        var("LC_ALL").as_deref(),
        var("LC_MESSAGES").as_deref(),
        var("LANG").as_deref(),
    ]))
}

/// The languages a Linux session asks for, in order of preference, from
/// LANGUAGE (a colon-separated list), LC_ALL, LC_MESSAGES and LANG. "C" and
/// "POSIX" name no language.
#[cfg(any(not(windows), test))]
pub fn locale_tags(vars: [Option<&str>; 4]) -> Vec<String> {
    vars.into_iter()
        .flatten()
        .flat_map(|value| value.split(':'))
        .map(str::trim)
        .filter(|tag| {
            let name = tag.split(['.', '@']).next().unwrap_or(tag);
            !name.is_empty() && name != "C" && name != "POSIX"
        })
        .map(str::to_string)
        .collect()
}

#[cfg(windows)]
fn preferred_ui_languages() -> Vec<String> {
    unsafe {
        let mut count = 0u32;
        let mut len = 0u32;
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut len).is_err()
            || len == 0
        {
            return Vec::new();
        }
        let mut buffer = vec![0u16; len as usize];
        if GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut len,
        )
        .is_err()
        {
            return Vec::new();
        }
        buffer
            .split(|&unit| unit == 0)
            .filter(|tag| !tag.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    }
}

/// The months as a date names them, in the languages that spell them out.
fn months(code: &str) -> Option<[&'static str; 12]> {
    let names = match code {
        "de" => {
            "Januar Februar März April Mai Juni Juli August September Oktober November Dezember"
        }
        "es" => {
            "enero febrero marzo abril mayo junio julio agosto septiembre octubre noviembre diciembre"
        }
        "fr" => {
            "janvier février mars avril mai juin juillet août septembre octobre novembre décembre"
        }
        "it" => {
            "gennaio febbraio marzo aprile maggio giugno luglio agosto settembre ottobre novembre dicembre"
        }
        "pl" => {
            "stycznia lutego marca kwietnia maja czerwca lipca sierpnia września października listopada grudnia"
        }
        "pt" => {
            "janeiro fevereiro março abril maio junho julho agosto setembro outubro novembro dezembro"
        }
        "ru" => "января февраля марта апреля мая июня июля августа сентября октября ноября декабря",
        "uk" => {
            "січня лютого березня квітня травня червня липня серпня вересня жовтня листопада грудня"
        }
        "ja" | "ko" | "zh" => return None,
        _ => {
            "January February March April May June July August September October November December"
        }
    };
    let mut months = [""; 12];
    for (month, name) in months.iter_mut().zip(names.split(' ')) {
        *month = name;
    }
    Some(months)
}

/// A date such as 2026-12-21 written out in `code`'s language, as WeeJ and
/// the macOS apps show it; empty when it isn't one.
fn long_date_in(code: &str, date: &str) -> String {
    let mut parts = date.splitn(3, '-').map(|part| part.parse::<usize>().ok());
    let (Some(Some(year)), Some(Some(month)), Some(Some(day))) =
        (parts.next(), parts.next(), parts.next())
    else {
        return String::new();
    };
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return String::new();
    }
    let Some(months) = months(code) else {
        return match code {
            "ko" => format!("{year}년 {month}월 {day}일"),
            _ => format!("{year}年{month}月{day}日"),
        };
    };
    let month = months[month - 1];
    match code {
        "de" => format!("{day}. {month} {year}"),
        "es" | "pt" => format!("{day} de {month} de {year}"),
        "fr" if day == 1 => format!("1er {month} {year}"),
        "fr" | "it" | "pl" => format!("{day} {month} {year}"),
        "ru" => format!("{day} {month} {year} г."),
        "uk" => format!("{day} {month} {year} р."),
        _ => format!("{month} {day}, {year}"),
    }
}

/// A date such as 2026-12-21 written out in the app's language.
pub fn long_date(date: &str) -> String {
    long_date_in(LANGUAGES[current_index()].code, date)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholders(text: &str) -> Vec<String> {
        let mut found = Vec::new();
        let mut rest = text;
        while let Some(start) = rest.find('{') {
            let Some(end) = rest[start..].find('}') else {
                break;
            };
            let name = &rest[start..start + end + 1];
            if name[1..name.len() - 1]
                .chars()
                .all(|c| c.is_ascii_lowercase() || c == '_')
                && !found.contains(&name.to_string())
            {
                found.push(name.to_string());
            }
            rest = &rest[start + end + 1..];
        }
        found.sort();
        found
    }

    fn catalog(code: &str) -> &'static HashMap<String, String> {
        &tables()[index_of(code).expect("language exists")]
    }

    #[test]
    fn there_are_twelve_languages_with_unique_codes_and_names() {
        assert_eq!(LANGUAGES.len(), 12);
        let mut codes: Vec<_> = LANGUAGES.iter().map(|l| l.code).collect();
        let mut names: Vec<_> = LANGUAGES.iter().map(|l| l.name).collect();
        codes.sort_unstable();
        codes.dedup();
        names.sort_unstable();
        names.dedup();
        assert_eq!(codes.len(), 12);
        assert_eq!(names.len(), 12);
        assert!(LANGUAGES.iter().all(|l| l.code.len() == 2));
        assert_eq!(LANGUAGES[ENGLISH].code, "en");
    }

    #[test]
    fn every_language_has_every_english_key_and_no_extras() {
        let english = catalog("en");
        for language in &LANGUAGES {
            let table = catalog(language.code);
            for key in english.keys() {
                assert!(table.contains_key(key), "{}: missing {key}", language.code);
            }
            for key in table.keys() {
                assert!(
                    english.contains_key(key),
                    "{}: extra {key} not in English",
                    language.code
                );
            }
        }
    }

    #[test]
    fn placeholders_match_english() {
        let english = catalog("en");
        for language in &LANGUAGES {
            for (key, value) in catalog(language.code) {
                assert_eq!(
                    placeholders(value),
                    placeholders(&english[key]),
                    "{}: {key}",
                    language.code
                );
            }
        }
    }

    #[test]
    fn no_value_is_empty_or_has_dashes_or_three_dots() {
        for language in &LANGUAGES {
            for (key, value) in catalog(language.code) {
                assert!(
                    !value.trim().is_empty(),
                    "{}: {key} is empty",
                    language.code
                );
                assert!(
                    !value.contains('\u{2014}') && !value.contains('\u{2013}'),
                    "{}: {key} has a dash",
                    language.code
                );
                assert!(
                    !value.contains("..."),
                    "{}: {key} has three dots",
                    language.code
                );
            }
        }
    }

    #[test]
    fn catalog_files_have_no_dashes_and_keys_in_sorted_order() {
        for language in &LANGUAGES {
            assert!(
                !language.catalog.contains('\u{2014}') && !language.catalog.contains('\u{2013}'),
                "{} has a dash",
                language.code
            );
            let keys: Vec<&str> = language
                .catalog
                .lines()
                .filter_map(|line| line.strip_prefix("  \""))
                .filter_map(|line| line.split_once("\": "))
                .map(|(key, _)| key)
                .collect();
            assert!(!keys.is_empty());
            assert!(
                keys.windows(2).all(|pair| pair[0] < pair[1]),
                "{} keys are not sorted",
                language.code
            );
        }
    }

    #[test]
    fn every_action_and_owner_key_exists() {
        let english = catalog("en");
        for action in crate::layout::Action::ALL {
            assert!(english.contains_key(action.key()), "{}", action.key());
        }
        assert!(english.keys().filter(|k| k.starts_with("owner.")).count() >= 40);
    }

    #[test]
    fn lookup_falls_back_to_english_and_then_the_key() {
        assert_eq!(t_in("de", "tab.about"), "Info");
        assert_eq!(t_in("xx", "tab.about"), "About");
        assert_eq!(t_in("de", "no.such.key"), "no.such.key");
    }

    #[test]
    fn format_fills_named_placeholders() {
        assert_eq!(
            format_in("en", "recorder.duplicate", &[("action", "Center")]),
            "Already used by Center."
        );
        assert_eq!(
            format_in("de", "about.version", &[("version", "1.2.3")]),
            "Version 1.2.3"
        );
    }

    #[test]
    fn pick_supported_uses_the_first_known_language() {
        assert_eq!(pick_supported(&["pt-BR", "en-US"]), "pt");
        assert_eq!(pick_supported(&["sv-SE", "ja-JP", "de-DE"]), "ja");
        assert_eq!(pick_supported(&["sv-SE", "nl-NL"]), "en");
        assert_eq!(pick_supported(&["ZH-hans-CN"]), "zh");
        assert_eq!(pick_supported::<&str>(&[]), "en");
        assert_eq!(pick_supported(&["e"]), "en");
    }

    #[test]
    fn set_rejects_unknown_codes() {
        assert!(!set("xx"));
        assert!(is_supported("uk"));
        assert!(!is_supported("EN"));
    }

    #[test]
    fn linux_locale_variables_give_the_languages_in_order() {
        assert_eq!(
            locale_tags([Some("pt_BR:en"), None, None, Some("en_US.UTF-8")]),
            ["pt_BR", "en", "en_US.UTF-8"]
        );
        assert_eq!(
            locale_tags([Some(""), Some("C"), Some("POSIX"), Some("de_DE.UTF-8")]),
            ["de_DE.UTF-8"]
        );
        assert_eq!(
            locale_tags([None, None, None, Some("C.UTF-8")]),
            Vec::<String>::new()
        );
        assert_eq!(
            pick_supported(&locale_tags([None, None, Some("uk_UA@euro"), Some("C")])),
            "uk"
        );
    }

    #[test]
    fn dates_are_written_out_in_every_language() {
        for (code, want) in [
            ("de", "21. Dezember 2026"),
            ("en", "December 21, 2026"),
            ("es", "21 de diciembre de 2026"),
            ("fr", "21 décembre 2026"),
            ("it", "21 dicembre 2026"),
            ("ja", "2026年12月21日"),
            ("ko", "2026년 12월 21일"),
            ("pl", "21 grudnia 2026"),
            ("pt", "21 de dezembro de 2026"),
            ("ru", "21 декабря 2026 г."),
            ("uk", "21 грудня 2026 р."),
            ("zh", "2026年12月21日"),
        ] {
            assert_eq!(long_date_in(code, "2026-12-21"), want);
        }
        assert_eq!(long_date_in("fr", "2026-05-01"), "1er mai 2026");
        for language in LANGUAGES {
            if let Some(months) = months(language.code) {
                assert!(
                    months.iter().all(|month| !month.is_empty()),
                    "{}",
                    language.code
                );
            }
        }
        for bad in ["", "2026", "2026-13-01", "2026-12-00", "soon"] {
            assert_eq!(long_date_in("en", bad), "", "{bad}");
        }
    }
}
