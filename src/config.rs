use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::lang;
use crate::layout::Action;
use crate::shortcut::{self, Shortcut};
use crate::theme::Theme;
use crate::update::CheckInterval;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseSizeError;

pub fn parse_size(input: &str) -> Result<f64, ParseSizeError> {
    let input = input.trim();
    let fraction = if let Some(percent) = input.strip_suffix('%') {
        let value: f64 = percent.trim().parse().map_err(|_| ParseSizeError)?;
        value / 100.0
    } else if let Some((num, den)) = input.split_once('/') {
        let n: f64 = num.trim().parse().map_err(|_| ParseSizeError)?;
        let d: f64 = den.trim().parse().map_err(|_| ParseSizeError)?;
        if d == 0.0 {
            return Err(ParseSizeError);
        }
        n / d
    } else {
        input.parse().map_err(|_| ParseSizeError)?
    };

    if fraction > 0.0 && fraction <= 1.0 {
        Ok(fraction)
    } else {
        Err(ParseSizeError)
    }
}

pub const SIZE_OPTIONS: [&str; 5] = ["1/2", "2/3", "3/4", "1/4", "1/3"];
const DEFAULT_SIZE_COUNT: usize = 3;

fn size_matches(entry: &str, option: &str) -> bool {
    match (parse_size(entry), parse_size(option)) {
        (Ok(a), Ok(b)) => (a - b).abs() < 1e-9,
        _ => false,
    }
}

// The checked options in list order. Anything that is not one of the five
// options, by fraction value, is dropped; nothing left means the defaults.
pub fn normalize_sizes(entries: &[String]) -> Vec<String> {
    let kept: Vec<String> = SIZE_OPTIONS
        .iter()
        .filter(|option| entries.iter().any(|entry| size_matches(entry, option)))
        .map(|option| option.to_string())
        .collect();
    if kept.is_empty() {
        default_size_strings()
    } else {
        kept
    }
}

pub fn size_checks(entries: &[String]) -> [bool; 5] {
    SIZE_OPTIONS.map(|option| entries.iter().any(|entry| entry == option))
}

// Flips one option. The last checked option stays checked.
pub fn toggle_size(entries: &[String], index: usize) -> Vec<String> {
    let mut checks = size_checks(entries);
    let Some(slot) = checks.get(index).copied() else {
        return entries.to_vec();
    };
    if slot && checks.iter().filter(|checked| **checked).count() == 1 {
        return entries.to_vec();
    }
    checks[index] = !slot;
    SIZE_OPTIONS
        .iter()
        .zip(checks)
        .filter(|(_, checked)| *checked)
        .map(|(option, _)| option.to_string())
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Missing,
    Loaded,
    Invalid,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shortcuts {
    pub left: Option<Shortcut>,
    pub right: Option<Shortcut>,
    pub top: Option<Shortcut>,
    pub bottom: Option<Shortcut>,
    pub top_left: Option<Shortcut>,
    pub top_right: Option<Shortcut>,
    pub bottom_left: Option<Shortcut>,
    pub bottom_right: Option<Shortcut>,
    pub maximize: Option<Shortcut>,
    pub center: Option<Shortcut>,
    pub next_display: Option<Shortcut>,
    pub previous_display: Option<Shortcut>,
    pub display_mode: Option<Shortcut>,
    pub rotate_next: Option<Shortcut>,
    pub rotate_0: Option<Shortcut>,
    pub rotate_90: Option<Shortcut>,
    pub rotate_180: Option<Shortcut>,
    pub rotate_270: Option<Shortcut>,
}

impl Shortcuts {
    pub fn get(&self, action: Action) -> Option<Shortcut> {
        match action {
            Action::Left => self.left,
            Action::Right => self.right,
            Action::Top => self.top,
            Action::Bottom => self.bottom,
            Action::TopLeft => self.top_left,
            Action::TopRight => self.top_right,
            Action::BottomLeft => self.bottom_left,
            Action::BottomRight => self.bottom_right,
            Action::Maximize => self.maximize,
            Action::Center => self.center,
            Action::NextDisplay => self.next_display,
            Action::PreviousDisplay => self.previous_display,
            Action::DisplayMode => self.display_mode,
            Action::RotateNext => self.rotate_next,
            Action::Rotate0 => self.rotate_0,
            Action::Rotate90 => self.rotate_90,
            Action::Rotate180 => self.rotate_180,
            Action::Rotate270 => self.rotate_270,
        }
    }

    pub fn set(&mut self, action: Action, value: Option<Shortcut>) {
        let slot = match action {
            Action::Left => &mut self.left,
            Action::Right => &mut self.right,
            Action::Top => &mut self.top,
            Action::Bottom => &mut self.bottom,
            Action::TopLeft => &mut self.top_left,
            Action::TopRight => &mut self.top_right,
            Action::BottomLeft => &mut self.bottom_left,
            Action::BottomRight => &mut self.bottom_right,
            Action::Maximize => &mut self.maximize,
            Action::Center => &mut self.center,
            Action::NextDisplay => &mut self.next_display,
            Action::PreviousDisplay => &mut self.previous_display,
            Action::DisplayMode => &mut self.display_mode,
            Action::RotateNext => &mut self.rotate_next,
            Action::Rotate0 => &mut self.rotate_0,
            Action::Rotate90 => &mut self.rotate_90,
            Action::Rotate180 => &mut self.rotate_180,
            Action::Rotate270 => &mut self.rotate_270,
        };
        *slot = value;
    }

    pub fn entries(&self) -> [(Action, Option<Shortcut>); Action::ALL.len()] {
        Action::ALL.map(|action| (action, self.get(action)))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub sizes: Vec<String>,
    pub shortcuts: Shortcuts,
    pub check_updates: bool,
    /// How often to check while `check_updates` is on; None until picked, for
    /// the version's default.
    pub check_interval: Option<CheckInterval>,
    /// Hourly was picked once, so every version goes on offering it.
    pub picked_hourly: bool,
    pub install_updates: bool,
    /// Whether checks look for betas too; None until the switch or a beta
    /// sets it, which counts as off.
    pub check_betas: Option<bool>,
    /// "Send usage data". The rest is what stats.zolfer.com was last told:
    /// this copy's random ID, the version and the week (`usage`).
    pub usage_data: bool,
    pub usage_id: String,
    pub usage_version: String,
    pub usage_week: u64,
    pub last_update_check: u64,
    /// The version that ran last, to tell an update from a restart; empty
    /// when it was one that did not write it down (0.10.0 or before).
    pub last_version: String,
    /// The version whose update window an automatic check opened last, so each
    /// one opens it once.
    pub offered_version: String,
    pub language: String,
    pub theme: Theme,
    pub wrecktangle_colors: bool,
    pub block_windows_snap: bool,
}

impl Config {
    pub fn defaults() -> Config {
        resolve(ConfigFile::default()).expect("default config must resolve")
    }

    pub fn size_fractions(&self) -> Vec<f64> {
        self.sizes
            .iter()
            .filter_map(|s| parse_size(s).ok())
            .collect()
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct ConfigFile {
    #[serde(default)]
    sizes: Option<Vec<String>>,
    #[serde(default)]
    shortcuts: Option<ShortcutsFile>,
    #[serde(default)]
    check_updates: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    check_interval: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    picked_hourly: Option<bool>,
    #[serde(default)]
    install_updates: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    check_betas: Option<bool>,
    #[serde(default)]
    usage_data: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    usage_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    usage_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    usage_week: Option<u64>,
    #[serde(default)]
    last_update_check: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    offered_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    language: Option<String>,
    #[serde(default)]
    theme: Option<String>,
    #[serde(default)]
    wrecktangle_colors: Option<bool>,
    #[serde(default)]
    block_windows_snap: Option<bool>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct ShortcutsFile {
    #[serde(default)]
    left: Option<String>,
    #[serde(default)]
    right: Option<String>,
    #[serde(default)]
    top: Option<String>,
    #[serde(default)]
    bottom: Option<String>,
    #[serde(default)]
    top_left: Option<String>,
    #[serde(default)]
    top_right: Option<String>,
    #[serde(default)]
    bottom_left: Option<String>,
    #[serde(default)]
    bottom_right: Option<String>,
    #[serde(default)]
    maximize: Option<String>,
    #[serde(default)]
    center: Option<String>,
    #[serde(default)]
    next_display: Option<String>,
    #[serde(default)]
    previous_display: Option<String>,
    #[serde(default)]
    display_mode: Option<String>,
    #[serde(default)]
    rotate_next: Option<String>,
    #[serde(default)]
    rotate_0: Option<String>,
    #[serde(default)]
    rotate_90: Option<String>,
    #[serde(default)]
    rotate_180: Option<String>,
    #[serde(default)]
    rotate_270: Option<String>,
}

fn default_size_strings() -> Vec<String> {
    SIZE_OPTIONS[..DEFAULT_SIZE_COUNT]
        .iter()
        .map(|option| option.to_string())
        .collect()
}

// A missing key defaults, an explicit "" is unbound, anything else must
// parse; the outer Option is None when the file should count as invalid.
fn resolve_shortcut(raw: Option<String>, default_str: &str) -> Option<Option<Shortcut>> {
    match raw {
        None if default_str.is_empty() => Some(None),
        None => Some(Some(
            shortcut::parse(default_str).expect("built in default shortcut must parse"),
        )),
        Some(s) if s.is_empty() => Some(None),
        Some(s) => shortcut::parse(&s).ok().map(Some),
    }
}

fn resolve(file: ConfigFile) -> Option<Config> {
    let sizes = match file.sizes {
        Some(list) => normalize_sizes(&list),
        None => default_size_strings(),
    };

    let sf = file.shortcuts.unwrap_or_default();
    let shortcuts = Shortcuts {
        left: resolve_shortcut(sf.left, "Ctrl+Alt+Left")?,
        right: resolve_shortcut(sf.right, "Ctrl+Alt+Right")?,
        top: resolve_shortcut(sf.top, "Ctrl+Alt+Up")?,
        bottom: resolve_shortcut(sf.bottom, "Ctrl+Alt+Down")?,
        top_left: resolve_shortcut(sf.top_left, "Ctrl+Alt+F")?,
        top_right: resolve_shortcut(sf.top_right, "Ctrl+Alt+G")?,
        bottom_left: resolve_shortcut(sf.bottom_left, "Ctrl+Alt+V")?,
        bottom_right: resolve_shortcut(sf.bottom_right, "Ctrl+Alt+B")?,
        maximize: resolve_shortcut(sf.maximize, "Ctrl+Alt+Enter")?,
        center: resolve_shortcut(sf.center, "Ctrl+Alt+Home")?,
        next_display: resolve_shortcut(sf.next_display, "Ctrl+Alt+Win+Right")?,
        previous_display: resolve_shortcut(sf.previous_display, "Ctrl+Alt+Win+Left")?,
        display_mode: resolve_shortcut(sf.display_mode, "")?,
        rotate_next: resolve_shortcut(sf.rotate_next, "")?,
        rotate_0: resolve_shortcut(sf.rotate_0, "")?,
        rotate_90: resolve_shortcut(sf.rotate_90, "")?,
        rotate_180: resolve_shortcut(sf.rotate_180, "")?,
        rotate_270: resolve_shortcut(sf.rotate_270, "")?,
    };

    Some(Config {
        sizes,
        shortcuts,
        check_updates: file.check_updates.unwrap_or(true),
        check_interval: file
            .check_interval
            .and_then(|code| CheckInterval::from_code(&code)),
        picked_hourly: file.picked_hourly.unwrap_or(false),
        install_updates: file.install_updates.unwrap_or(true),
        check_betas: file.check_betas,
        usage_data: file.usage_data.unwrap_or(true),
        usage_id: file.usage_id.unwrap_or_default(),
        usage_version: file.usage_version.unwrap_or_default(),
        usage_week: file.usage_week.unwrap_or(0),
        last_update_check: file.last_update_check.unwrap_or(0),
        last_version: file.last_version.unwrap_or_default(),
        offered_version: file.offered_version.unwrap_or_default(),
        language: file
            .language
            .filter(|code| lang::is_supported(code))
            .unwrap_or_default(),
        // An unknown value follows the system, like an unknown language.
        theme: file
            .theme
            .and_then(|code| Theme::from_code(&code))
            .unwrap_or_default(),
        wrecktangle_colors: file.wrecktangle_colors.unwrap_or(false),
        block_windows_snap: file.block_windows_snap.unwrap_or(false),
    })
}

// A field absent from otherwise-valid JSON falls back to its default; a
// parse failure anywhere makes the whole file Invalid, so the caller can
// notify and must not overwrite it until the user presses Save.
pub fn load_from_str(text: &str) -> (Config, Source) {
    match serde_json::from_str::<ConfigFile>(text) {
        Ok(file) => match resolve(file) {
            Some(config) => (config, Source::Loaded),
            None => (Config::defaults(), Source::Invalid),
        },
        Err(_) => (Config::defaults(), Source::Invalid),
    }
}

fn format_opt(shortcut: &Option<Shortcut>) -> String {
    match shortcut {
        Some(s) => shortcut::format(s),
        None => String::new(),
    }
}

pub fn to_json_string(config: &Config) -> String {
    let file = ConfigFile {
        sizes: Some(normalize_sizes(&config.sizes)),
        shortcuts: Some(ShortcutsFile {
            left: Some(format_opt(&config.shortcuts.left)),
            right: Some(format_opt(&config.shortcuts.right)),
            top: Some(format_opt(&config.shortcuts.top)),
            bottom: Some(format_opt(&config.shortcuts.bottom)),
            top_left: Some(format_opt(&config.shortcuts.top_left)),
            top_right: Some(format_opt(&config.shortcuts.top_right)),
            bottom_left: Some(format_opt(&config.shortcuts.bottom_left)),
            bottom_right: Some(format_opt(&config.shortcuts.bottom_right)),
            maximize: Some(format_opt(&config.shortcuts.maximize)),
            center: Some(format_opt(&config.shortcuts.center)),
            next_display: Some(format_opt(&config.shortcuts.next_display)),
            previous_display: Some(format_opt(&config.shortcuts.previous_display)),
            display_mode: Some(format_opt(&config.shortcuts.display_mode)),
            rotate_next: Some(format_opt(&config.shortcuts.rotate_next)),
            rotate_0: Some(format_opt(&config.shortcuts.rotate_0)),
            rotate_90: Some(format_opt(&config.shortcuts.rotate_90)),
            rotate_180: Some(format_opt(&config.shortcuts.rotate_180)),
            rotate_270: Some(format_opt(&config.shortcuts.rotate_270)),
        }),
        check_updates: Some(config.check_updates),
        check_interval: config
            .check_interval
            .map(|interval| interval.code().to_string()),
        picked_hourly: config.picked_hourly.then_some(true),
        install_updates: Some(config.install_updates),
        check_betas: config.check_betas,
        usage_data: Some(config.usage_data),
        usage_id: Some(config.usage_id.clone()).filter(|id| !id.is_empty()),
        usage_version: Some(config.usage_version.clone()).filter(|version| !version.is_empty()),
        usage_week: Some(config.usage_week).filter(|week| *week != 0),
        last_update_check: Some(config.last_update_check),
        last_version: Some(config.last_version.clone()).filter(|version| !version.is_empty()),
        offered_version: Some(config.offered_version.clone()).filter(|version| !version.is_empty()),
        language: Some(config.language.clone()).filter(|code| !code.is_empty()),
        theme: Some(config.theme.code().to_string()),
        wrecktangle_colors: Some(config.wrecktangle_colors),
        block_windows_snap: Some(config.block_windows_snap),
    };
    serde_json::to_string_pretty(&file).expect("config always serializes")
}

// The app was called Wectangle before; its settings folder kept that name.
const LEGACY_DIR: &str = "Wectangle";

#[cfg(windows)]
pub fn config_path() -> PathBuf {
    appdata().join("Wrecktangle").join("config.json")
}

#[cfg(not(windows))]
pub fn config_path() -> PathBuf {
    app_config_dir().join("config.json")
}

pub fn legacy_config_path() -> PathBuf {
    appdata().join(LEGACY_DIR).join("config.json")
}

fn appdata() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").expect("APPDATA must be set on Windows"))
}

/// `$XDG_CONFIG_HOME/wrecktangle`, which holds config.json and the record
/// of the Xfce shortcuts Wrecktangle took over.
#[cfg(not(windows))]
pub fn app_config_dir() -> PathBuf {
    xdg_config_home().join("wrecktangle")
}

#[cfg(not(windows))]
pub fn xdg_config_home() -> PathBuf {
    config_home_from(
        std::env::var("XDG_CONFIG_HOME").ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
    )
}

/// XDG_CONFIG_HOME when it is an absolute path, as the spec requires, and
/// `~/.config` otherwise.
#[cfg(any(not(windows), test))]
fn config_home_from(xdg_config_home: Option<&str>, home: Option<&str>) -> PathBuf {
    match xdg_config_home.filter(|dir| dir.starts_with('/')) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(home.unwrap_or("/")).join(".config"),
    }
}

/// Copies the config from `legacy` to `path` when only the legacy one exists,
/// leaving the legacy file in place. Returns whether it copied.
pub fn migrate_legacy(legacy: &Path, path: &Path) -> std::io::Result<bool> {
    if path.exists() || !legacy.exists() {
        return Ok(false);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(legacy, path)?;
    Ok(true)
}

pub fn load(path: &Path) -> (Config, Source) {
    match fs::read_to_string(path) {
        Ok(text) => load_from_str(&text),
        Err(_) => (Config::defaults(), Source::Missing),
    }
}

pub fn save(path: &Path, config: &Config) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, to_json_string(config))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_size_fraction() {
        let f = parse_size("2/7").unwrap();
        assert!((f - 2.0 / 7.0).abs() < 1e-9);
    }

    #[test]
    fn parse_size_percent() {
        let f = parse_size("40%").unwrap();
        assert!((f - 0.4).abs() < 1e-9);
    }

    fn sizes(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn default_sizes_are_the_first_three_options() {
        assert_eq!(Config::defaults().sizes, sizes(&["1/2", "2/3", "3/4"]));
    }

    #[test]
    fn sizes_are_kept_in_canonical_order() {
        assert_eq!(
            normalize_sizes(&sizes(&["1/3", "3/4", "1/2"])),
            sizes(&["1/2", "3/4", "1/3"])
        );
        assert_eq!(
            normalize_sizes(&sizes(&["1/3", "1/3", "1/4"])),
            sizes(&["1/4", "1/3"])
        );
    }

    #[test]
    fn old_sizes_migrate_by_fraction_value() {
        let (config, source) = load_from_str(r#"{"sizes": ["1/2", "2/3", "2/7", "1/3"]}"#);
        assert_eq!(source, Source::Loaded);
        assert_eq!(config.sizes, sizes(&["1/2", "2/3", "1/3"]));

        let (config, _) = load_from_str(r#"{"sizes": ["50%", "0.75", "25 %"]}"#);
        assert_eq!(config.sizes, sizes(&["1/2", "3/4", "1/4"]));
    }

    #[test]
    fn sizes_with_nothing_valid_fall_back_to_the_defaults_without_an_error() {
        for json in [
            r#"{"sizes": ["2/7"]}"#,
            r#"{"sizes": []}"#,
            r#"{"sizes": ["not a size", "40%"]}"#,
        ] {
            let (config, source) = load_from_str(json);
            assert_eq!(source, Source::Loaded, "{json}");
            assert_eq!(config.sizes, Config::defaults().sizes, "{json}");
        }
    }

    #[test]
    fn saved_sizes_are_the_checked_subset_in_order() {
        let mut config = Config::defaults();
        config.sizes = sizes(&["1/3", "1/2"]);
        let json = to_json_string(&config);
        let (loaded, _) = load_from_str(&json);
        assert_eq!(loaded.sizes, sizes(&["1/2", "1/3"]));
        assert!(json.find("\"1/2\"").unwrap() < json.find("\"1/3\"").unwrap());
    }

    #[test]
    fn the_cycle_steps_through_the_checked_sizes_in_list_order() {
        let mut config = Config::defaults();
        config.sizes = sizes(&["1/2", "3/4", "1/3"]);
        let fractions = config.size_fractions();
        assert_eq!(fractions.len(), 3);
        let frame = crate::layout::Rect::new(0, 0, 100, 100);
        let mut stored = None;
        let mut visited = Vec::new();
        for _ in 0..4 {
            let index =
                crate::layout::next_cycle_index(stored, Action::Left, frame, fractions.len(), 2);
            visited.push(fractions[index]);
            stored = Some((Action::Left, index, frame));
        }
        let expected = [0.5, 0.75, 1.0 / 3.0, 0.5];
        for (got, want) in visited.iter().zip(expected) {
            assert!((got - want).abs() < 1e-9, "{visited:?}");
        }
    }

    #[test]
    fn toggling_keeps_list_order_and_at_least_one_checked() {
        let start = sizes(&["1/2", "2/3", "3/4"]);
        assert_eq!(toggle_size(&start, 4), sizes(&["1/2", "2/3", "3/4", "1/3"]));
        assert_eq!(toggle_size(&start, 3), sizes(&["1/2", "2/3", "3/4", "1/4"]));
        assert_eq!(toggle_size(&start, 1), sizes(&["1/2", "3/4"]));

        let one = sizes(&["2/3"]);
        assert_eq!(toggle_size(&one, 1), one);
        assert_eq!(toggle_size(&one, 0), sizes(&["1/2", "2/3"]));
        assert_eq!(toggle_size(&one, 9), one);
    }

    #[test]
    fn size_checks_mark_the_checked_options() {
        assert_eq!(
            size_checks(&sizes(&["2/3", "1/3"])),
            [false, true, false, false, true]
        );
    }

    #[test]
    fn language_is_kept_only_when_supported() {
        let (config, _) = load_from_str(r#"{"language": "de"}"#);
        assert_eq!(config.language, "de");
        let (config, _) = load_from_str(r#"{"language": "xx"}"#);
        assert_eq!(config.language, "");
        let (config, source) = load_from_str("{}");
        assert_eq!(config.language, "");
        assert_eq!(source, Source::Loaded);
    }

    #[test]
    fn language_round_trips_and_is_left_out_when_unset() {
        let mut config = Config::defaults();
        assert!(!to_json_string(&config).contains("language"));
        config.language = "ja".to_string();
        let (loaded, _) = load_from_str(&to_json_string(&config));
        assert_eq!(loaded.language, "ja");
    }

    #[test]
    fn parse_size_rejects_invalid_input() {
        assert!(parse_size("abc").is_err());
        assert!(parse_size("").is_err());
        assert!(parse_size("0").is_err());
        assert!(parse_size("1/0").is_err());
        assert!(parse_size("150%").is_err());
        assert!(parse_size("-10%").is_err());
    }

    #[test]
    fn defaults_match_the_documented_table() {
        let config = Config::defaults();
        assert_eq!(config.sizes, vec!["1/2", "2/3", "3/4"]);
        assert_eq!(config.shortcuts.left, shortcut::parse("Ctrl+Alt+Left").ok());
        assert_eq!(
            config.shortcuts.right,
            shortcut::parse("Ctrl+Alt+Right").ok()
        );
        assert_eq!(config.shortcuts.top, shortcut::parse("Ctrl+Alt+Up").ok());
        assert_eq!(
            config.shortcuts.bottom,
            shortcut::parse("Ctrl+Alt+Down").ok()
        );
        assert_eq!(
            config.shortcuts.top_left,
            shortcut::parse("Ctrl+Alt+F").ok()
        );
        assert_eq!(
            config.shortcuts.top_right,
            shortcut::parse("Ctrl+Alt+G").ok()
        );
        assert_eq!(
            config.shortcuts.bottom_left,
            shortcut::parse("Ctrl+Alt+V").ok()
        );
        assert_eq!(
            config.shortcuts.bottom_right,
            shortcut::parse("Ctrl+Alt+B").ok()
        );
        assert_eq!(
            config.shortcuts.maximize,
            shortcut::parse("Ctrl+Alt+Enter").ok()
        );
        assert_eq!(
            config.shortcuts.center,
            shortcut::parse("Ctrl+Alt+Home").ok()
        );
        assert_eq!(
            config.shortcuts.next_display,
            shortcut::parse("Ctrl+Alt+Win+Right").ok()
        );
        assert_eq!(
            config.shortcuts.previous_display,
            shortcut::parse("Ctrl+Alt+Win+Left").ok()
        );
        assert_eq!(config.shortcuts.display_mode, None);
        for action in Action::ALL {
            let turns = action.rotation_after(0).is_some();
            let unset = turns || action == Action::DisplayMode;
            assert_eq!(config.shortcuts.get(action).is_none(), unset, "{action:?}");
        }
    }

    #[test]
    fn rotate_shortcuts_are_read_and_round_trip() {
        let (config, source) = load_from_str(
            r#"{"shortcuts": {"rotate_next": "Ctrl+Alt+R", "rotate_90": "Ctrl+Alt+9"}}"#,
        );
        assert_eq!(source, Source::Loaded);
        let next = shortcut::parse("Ctrl+Alt+R").ok();
        assert_eq!(config.shortcuts.get(Action::RotateNext), next);
        assert_eq!(config.shortcuts.get(Action::Rotate0), None);

        let json = to_json_string(&config);
        assert!(json.contains(r#""rotate_90": "Ctrl+Alt+9""#), "{json}");
        assert!(json.contains(r#""rotate_270": """#), "{json}");
        assert_eq!(load_from_str(&json), (config, Source::Loaded));
    }

    #[test]
    fn a_config_saved_before_the_display_mode_shortcut_loads_it_unbound() {
        let (config, source) = load_from_str(
            r#"{"shortcuts": {"left": "Ctrl+Alt+Left", "previous_display": "Ctrl+Alt+Win+Left"}}"#,
        );
        assert_eq!(source, Source::Loaded);
        assert_eq!(config.shortcuts.display_mode, None);
    }

    #[test]
    fn display_mode_shortcut_is_read_and_round_trips() {
        let (config, source) = load_from_str(r#"{"shortcuts": {"display_mode": "Ctrl+Alt+P"}}"#);
        assert_eq!(source, Source::Loaded);
        assert_eq!(
            config.shortcuts.display_mode,
            shortcut::parse("Ctrl+Alt+P").ok()
        );
        assert_eq!(config.shortcuts.left, Config::defaults().shortcuts.left);

        let json = to_json_string(&config);
        assert!(json.contains(r#""display_mode": "Ctrl+Alt+P""#), "{json}");
        let (reloaded, source) = load_from_str(&json);
        assert_eq!(source, Source::Loaded);
        assert_eq!(reloaded, config);
    }

    #[test]
    fn unbound_display_mode_shortcut_is_saved_empty_and_stays_unbound() {
        let config = Config::defaults();
        let json = to_json_string(&config);
        assert!(json.contains(r#""display_mode": """#), "{json}");
        let (reloaded, _) = load_from_str(&json);
        assert_eq!(reloaded.shortcuts.display_mode, None);
    }

    #[test]
    fn unparseable_display_mode_shortcut_is_invalid() {
        let (config, source) = load_from_str(r#"{"shortcuts": {"display_mode": "Ctrl+Nope"}}"#);
        assert_eq!(source, Source::Invalid);
        assert_eq!(config, Config::defaults());
    }

    #[test]
    fn set_then_get_round_trips_for_every_action() {
        let mut shortcuts = Config::defaults().shortcuts;
        let chord = shortcut::parse("Ctrl+Shift+F12").ok();
        for action in Action::ALL {
            shortcuts.set(action, chord);
            assert_eq!(shortcuts.get(action), chord, "{action:?}");
            shortcuts.set(action, None);
            assert_eq!(shortcuts.get(action), None, "{action:?}");
        }
        assert!(shortcuts.entries().iter().all(|(_, sc)| sc.is_none()));
    }

    #[test]
    fn entries_follow_the_action_order() {
        let shortcuts = Config::defaults().shortcuts;
        let actions: Vec<Action> = shortcuts.entries().iter().map(|(a, _)| *a).collect();
        assert_eq!(actions, Action::ALL);
    }

    #[test]
    fn update_fields_default_to_checking_with_no_previous_check() {
        let config = Config::defaults();
        assert!(config.check_updates);
        assert!(config.install_updates);
        assert_eq!(config.last_update_check, 0);
    }

    #[test]
    fn config_without_update_fields_still_loads() {
        let (config, source) = load_from_str(r#"{"sizes": ["1/2"], "shortcuts": {"left": ""}}"#);
        assert_eq!(source, Source::Loaded);
        assert!(config.check_updates);
        assert!(config.install_updates);
        assert_eq!(config.last_update_check, 0);
        assert_eq!(config.shortcuts.left, None);
    }

    #[test]
    fn update_fields_are_read_and_round_trip() {
        let (config, source) = load_from_str(
            r#"{"check_updates": false, "install_updates": false, "last_update_check": 1760000000}"#,
        );
        assert_eq!(source, Source::Loaded);
        assert!(!config.check_updates);
        assert!(!config.install_updates);
        assert_eq!(config.last_update_check, 1_760_000_000);

        let (reloaded, source) = load_from_str(&to_json_string(&config));
        assert_eq!(source, Source::Loaded);
        assert_eq!(reloaded, config);
    }

    #[test]
    fn the_beta_switch_round_trips_and_is_left_out_until_set() {
        let mut config = Config::defaults();
        assert_eq!(config.check_betas, None);
        assert!(!to_json_string(&config).contains("check_betas"));
        for on in [true, false] {
            config.check_betas = Some(on);
            let (config, _) = load_from_str(&to_json_string(&config));
            assert_eq!(config.check_betas, Some(on));
        }
    }

    #[test]
    fn usage_data_is_on_and_round_trips() {
        let (mut config, _) = load_from_str("{}");
        assert!(config.usage_data);
        assert!(!to_json_string(&config).contains("usage_id"));
        config.usage_id = "a".to_string();
        config.usage_version = "0.12.0".to_string();
        config.usage_week = 2975;
        assert_eq!(load_from_str(&to_json_string(&config)).0, config);
        crate::usage::switch(&mut config, false);
        let json = to_json_string(&config);
        assert!(!json.contains("usage_id"));
        assert_eq!(load_from_str(&json).0, config);
    }

    #[test]
    fn the_last_version_round_trips_and_is_left_out_until_known() {
        let (mut config, _) = load_from_str("{}");
        assert_eq!(config.last_version, "");
        assert!(!to_json_string(&config).contains("last_version"));
        config.last_version = "0.11.0".to_string();
        let (config, _) = load_from_str(&to_json_string(&config));
        assert_eq!(config.last_version, "0.11.0");
    }

    #[test]
    fn the_offered_version_round_trips_and_is_left_out_until_known() {
        let (mut config, _) = load_from_str("{}");
        assert!(!to_json_string(&config).contains("offered_version"));
        config.offered_version = "0.12.0".to_string();
        let (config, _) = load_from_str(&to_json_string(&config));
        assert_eq!(config.offered_version, "0.12.0");
    }

    #[test]
    fn the_check_interval_is_left_out_until_picked_and_round_trips() {
        for json in ["{}", r#"{"check_interval": "yearly"}"#] {
            let (config, source) = load_from_str(json);
            assert_eq!(source, Source::Loaded, "{json}");
            assert_eq!(config.check_interval, None, "{json}");
            assert!(!to_json_string(&config).contains("picked_hourly"));
        }
        let (mut config, _) = load_from_str(r#"{"check_interval": "weekly"}"#);
        assert!(config.check_updates);
        assert_eq!(config.check_interval, Some(CheckInterval::Weekly));
        config.picked_hourly = true;
        assert_eq!(load_from_str(&to_json_string(&config)).0, config);
    }

    #[test]
    fn wrecktangle_colors_default_off_and_round_trip() {
        assert!(!Config::defaults().wrecktangle_colors);
        let (config, source) = load_from_str(r#"{"wrecktangle_colors": true}"#);
        assert_eq!(source, Source::Loaded);
        assert!(config.wrecktangle_colors);
        let (reloaded, _) = load_from_str(&to_json_string(&config));
        assert_eq!(reloaded, config);
    }

    #[test]
    fn theme_defaults_to_system_and_round_trips() {
        assert_eq!(Config::defaults().theme, Theme::System);
        assert!(to_json_string(&Config::defaults()).contains(r#""theme": "system""#));
        for theme in Theme::ALL {
            let mut config = Config::defaults();
            config.theme = theme;
            let (reloaded, source) = load_from_str(&to_json_string(&config));
            assert_eq!(source, Source::Loaded);
            assert_eq!(reloaded.theme, theme);
        }
    }

    #[test]
    fn unknown_theme_follows_the_system_and_a_wrong_type_is_invalid() {
        let (config, source) = load_from_str(r#"{"theme": "sepia"}"#);
        assert_eq!(source, Source::Loaded);
        assert_eq!(config.theme, Theme::System);
        let (_, source) = load_from_str(r#"{"theme": 1}"#);
        assert_eq!(source, Source::Invalid);
    }

    #[test]
    fn block_windows_snap_defaults_off_and_round_trips() {
        assert!(!Config::defaults().block_windows_snap);
        let (config, source) = load_from_str(r#"{"block_windows_snap": true}"#);
        assert_eq!(source, Source::Loaded);
        assert!(config.block_windows_snap);
        let json = to_json_string(&config);
        assert!(json.contains(r#""block_windows_snap": true"#), "{json}");
        let (reloaded, _) = load_from_str(&json);
        assert_eq!(reloaded, config);
        assert!(to_json_string(&Config::defaults()).contains(r#""block_windows_snap": false"#));
    }

    #[test]
    fn wrongly_typed_block_windows_snap_is_invalid() {
        let (config, source) = load_from_str(r#"{"block_windows_snap": "yes"}"#);
        assert_eq!(source, Source::Invalid);
        assert_eq!(config, Config::defaults());
    }

    #[test]
    fn wrongly_typed_update_field_is_invalid() {
        let (config, source) = load_from_str(r#"{"check_updates": "yes"}"#);
        assert_eq!(source, Source::Invalid);
        assert_eq!(config, Config::defaults());
    }

    #[test]
    fn missing_fields_fall_back_to_defaults_individually() {
        let (config, source) = load_from_str(r#"{"sizes": ["1/4"]}"#);
        assert_eq!(source, Source::Loaded);
        assert_eq!(config.sizes, vec!["1/4"]);
        assert_eq!(config.shortcuts, Config::defaults().shortcuts);
    }

    #[test]
    fn empty_object_yields_defaults() {
        let (config, source) = load_from_str("{}");
        assert_eq!(source, Source::Loaded);
        assert_eq!(config, Config::defaults());
    }

    #[test]
    fn explicit_empty_string_means_unbound() {
        let (config, source) = load_from_str(r#"{"shortcuts": {"center": ""}}"#);
        assert_eq!(source, Source::Loaded);
        assert_eq!(config.shortcuts.center, None);
        assert_eq!(config.shortcuts.left, Config::defaults().shortcuts.left);
    }

    #[test]
    fn malformed_json_is_invalid_and_falls_back_to_defaults() {
        let (config, source) = load_from_str("{not json");
        assert_eq!(source, Source::Invalid);
        assert_eq!(config, Config::defaults());
    }

    #[test]
    fn unparseable_value_is_invalid_and_falls_back_to_defaults() {
        let (config, source) = load_from_str(r#"{"shortcuts": {"left": "NotAKey"}}"#);
        assert_eq!(source, Source::Invalid);
        assert_eq!(config, Config::defaults());
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("wrecktangle-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");

        let config = Config::defaults();
        save(&path, &config).unwrap();
        let (loaded, source) = load(&path);
        assert_eq!(source, Source::Loaded);
        assert_eq!(loaded, config);

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_reports_missing_file() {
        let dir =
            std::env::temp_dir().join(format!("wrecktangle-test-missing-{}", std::process::id()));
        let path = dir.join("config.json");
        let (config, source) = load(&path);
        assert_eq!(source, Source::Missing);
        assert_eq!(config, Config::defaults());
    }

    fn migrate_dirs(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root =
            std::env::temp_dir().join(format!("wrecktangle-test-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let legacy = root.join("Wectangle").join("config.json");
        let path = root.join("Wrecktangle").join("config.json");
        (root, legacy, path)
    }

    #[test]
    fn migrate_legacy_copies_the_old_config() {
        let (root, legacy, path) = migrate_dirs("migrate-copy");
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, r#"{"sizes": ["1/2"]}"#).unwrap();

        assert!(migrate_legacy(&legacy, &path).unwrap());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            r#"{"sizes": ["1/2"]}"#
        );
        assert!(legacy.exists());

        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn migrate_legacy_keeps_an_existing_config() {
        let (root, legacy, path) = migrate_dirs("migrate-keep");
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&legacy, "old").unwrap();
        std::fs::write(&path, "new").unwrap();

        assert!(!migrate_legacy(&legacy, &path).unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");

        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn migrate_legacy_without_an_old_config_does_nothing() {
        let (root, legacy, path) = migrate_dirs("migrate-none");

        assert!(!migrate_legacy(&legacy, &path).unwrap());
        assert!(!path.exists());

        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn config_home_follows_xdg_and_falls_back_to_dot_config() {
        assert_eq!(
            config_home_from(Some("/tmp/conf"), Some("/home/z")),
            PathBuf::from("/tmp/conf")
        );
        assert_eq!(
            config_home_from(Some("relative"), Some("/home/z")),
            PathBuf::from("/home/z/.config")
        );
        assert_eq!(
            config_home_from(None, Some("/home/z")),
            PathBuf::from("/home/z/.config")
        );
    }
}
