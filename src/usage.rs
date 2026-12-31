//! What Wrecktangle tells stats.zolfer.com to count the copies in use: that
//! this one was installed, updated or used this week. The switch in Settings
//! and the README say this is all that's sent, so change them with it.

use crate::config::Config;

#[cfg(any(windows, target_os = "linux"))]
use std::sync::{Mutex, PoisonError};

/// The ID and the week the server has just been told about, until the UI
/// thread, which holds the settings, writes them down.
#[cfg(any(windows, target_os = "linux"))]
static SENT: Mutex<Option<(String, u64)>> = Mutex::new(None);

/// The week `now` is in. It starts on Sunday in UTC on every computer, as the
/// server counts it; 1970 began on a Thursday.
fn week_of(now: u64) -> u64 {
    (now / (24 * 60 * 60) + 4) / 7
}

/// What to tell now, if anything: `installed` once, `updated` once per
/// version, else `active` once a week.
fn due(config: &Config, version: &str, now: u64) -> Option<&'static str> {
    if !config.usage_data {
        None
    } else if config.usage_version.is_empty() {
        Some("installed")
    } else if config.usage_version != version {
        Some("updated")
    } else {
        (config.usage_week != week_of(now)).then_some("active")
    }
}

/// Off also forgets the ID, so a copy turned on again can't be told to be the
/// same one.
pub fn switch(config: &mut Config, on: bool) {
    config.usage_data = on;
    if !on {
        config.usage_id.clear();
        config.usage_version.clear();
        config.usage_week = 0;
    }
}

/// Turned off while it was being sent, the copy stays forgotten.
fn mark_sent(config: &mut Config, id: &str, version: &str, week: u64) {
    if config.usage_id == id {
        config.usage_version = version.to_string();
        config.usage_week = week;
    }
}

/// The form the server takes. Every value is letters, digits, dots and
/// dashes, so none needs escaping.
fn form(config: &Config, event: &str, version: &str, os_version: &str) -> String {
    let id = &config.usage_id;
    let previous = match event {
        "updated" => format!("&previous={}", config.usage_version),
        _ => String::new(),
    };
    let os = std::env::consts::OS;
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    format!(
        "app=wrecktangle&event={event}&id={id}&version={version}{previous}&os={os}&os_version={os_version}&arch={arch}"
    )
}

/// `VERSION_ID` of /etc/os-release, and "0" for a system without a number
/// there, such as Arch Linux.
#[cfg(any(target_os = "linux", test))]
fn number_in(os_release: &str) -> &str {
    let is_version = |text: &&str| {
        let parts: Vec<&str> = text.split('.').collect();
        parts.len() <= 4
            && parts[0].len() <= 3
            && parts
                .iter()
                .all(|p| (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
    };
    os_release
        .lines()
        .find_map(|line| line.strip_prefix("VERSION_ID="))
        .map(|value| value.trim_matches(['"', '\'']))
        .filter(is_version)
        .unwrap_or("0")
}

#[cfg(target_os = "linux")]
fn os_version() -> String {
    number_in(&std::fs::read_to_string("/etc/os-release").unwrap_or_default()).to_string()
}

/// Windows 10 and 11 are both 10.0, and the build tells them apart.
#[cfg(windows)]
fn os_version() -> String {
    use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    use windows::core::w;
    let build = crate::update::registry_text(
        HKEY_LOCAL_MACHINE,
        w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
        w!("CurrentBuildNumber"),
    );
    format!("10.0.{}", build.as_deref().unwrap_or("0"))
}

#[cfg(target_os = "linux")]
fn new_id() -> Option<String> {
    let id = std::fs::read_to_string("/proc/sys/kernel/random/uuid").ok()?;
    Some(id.trim().to_string())
}

#[cfg(windows)]
fn new_id() -> Option<String> {
    let id = windows::core::GUID::new().ok()?;
    Some(format!("{id:?}").to_lowercase())
}

/// A development build tells nothing, unless STATS_URL names a server to try
/// it on.
#[cfg(any(windows, target_os = "linux"))]
fn server() -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var("STATS_URL").ok()
    } else {
        Some("https://stats.zolfer.com/".to_string())
    }
}

/// Tells the server what's due, on a thread of its own. Offline or refused,
/// it's due again at the next hourly look. Runs on the UI thread.
#[cfg(any(windows, target_os = "linux"))]
pub fn report_if_due() {
    let mut config = crate::app::current_config();
    let version = crate::update::current_version();
    let now = crate::update::now_unix();
    let (Some(event), Some(server)) = (due(&config, version, now), server()) else {
        return;
    };
    // An invalid config.json isn't written to, so every start would be a new
    // copy.
    if !crate::app::saves_config() {
        return;
    }
    if config.usage_id.is_empty() {
        let Some(id) = new_id() else { return };
        config.usage_id = id;
        crate::app::update_config(|saved| saved.usage_id = config.usage_id.clone());
    }
    let message = form(&config, event, version, &os_version());
    let report = reporter();
    let _ = std::thread::Builder::new()
        .name("usage-data".to_string())
        .spawn(move || {
            if crate::update::post_form(&server, &message) == Some(204) {
                *SENT.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some((config.usage_id, week_of(now)));
                report();
            }
        });
}

/// Tells the UI thread that the server has it.
#[cfg(windows)]
fn reporter() -> impl FnOnce() + Send + 'static {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
    let hwnd = crate::app::main_hwnd().0 as isize;
    move || unsafe {
        let _ = PostMessageW(
            Some(HWND(hwnd as *mut core::ffi::c_void)),
            crate::app::WM_APP_USAGE_SENT,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

#[cfg(target_os = "linux")]
fn reporter() -> impl FnOnce() + Send + 'static {
    || crate::linux::x11::post(crate::linux::x11::Message::UsageSent)
}

/// Writes down what the server has. Runs on the UI thread.
#[cfg(any(windows, target_os = "linux"))]
pub fn note_sent() {
    let sent = SENT.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some((id, week)) = sent {
        let version = crate::update::current_version();
        crate::app::update_config(|config| mark_sent(config, &id, version, week));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUNDAY: u64 = 1_798_934_400; // 2027-01-03 00:00 UTC
    const WEEK: u64 = 7 * 24 * 60 * 60;

    /// Tells the server, which has it, and gives back what it was told.
    fn tell(config: &mut Config, version: &str, now: u64) -> Option<&'static str> {
        let event = due(config, version, now)?;
        if config.usage_id.is_empty() {
            config.usage_id = "a".to_string();
        }
        let id = config.usage_id.clone();
        mark_sent(config, &id, version, week_of(now));
        Some(event)
    }

    #[test]
    fn a_copy_tells_installed_once_updated_once_a_version_and_active_once_a_week() {
        let mut config = Config::defaults();
        assert!(config.usage_data);
        assert_eq!(tell(&mut config, "1.0.0", SUNDAY - 1), Some("installed"));
        assert_eq!(tell(&mut config, "1.0.0", SUNDAY - 1), None);
        // Sunday at 00:00 UTC starts the next week.
        assert_eq!(tell(&mut config, "1.0.0", SUNDAY), Some("active"));
        assert_eq!(tell(&mut config, "1.0.0", SUNDAY + WEEK - 1), None);
        assert_eq!(tell(&mut config, "1.1.0", SUNDAY + 1), Some("updated"));
        assert_eq!(tell(&mut config, "1.1.0", SUNDAY + 2), None);
        assert_eq!(tell(&mut config, "1.1.0", SUNDAY + WEEK), Some("active"));
    }

    #[test]
    fn off_tells_nothing_and_forgets_the_copy() {
        let mut config = Config::defaults();
        tell(&mut config, "1.0.0", SUNDAY);
        switch(&mut config, false);
        assert_eq!(due(&config, "1.1.0", SUNDAY + WEEK), None);
        // The answer to a message sent just before changes nothing.
        mark_sent(&mut config, "a", "1.0.0", week_of(SUNDAY));
        switch(&mut config, true);
        assert_eq!(config, Config::defaults());
    }

    #[test]
    fn a_message_holds_only_what_the_switch_says() {
        let mut config = Config::defaults();
        tell(&mut config, "1.0.0", SUNDAY);
        let names = |event| -> Vec<String> {
            form(&config, event, "1.1.0", "24.04")
                .split('&')
                .map(|field| field.split('=').next().unwrap_or_default().to_string())
                .collect()
        };
        assert_eq!(
            names("updated"),
            [
                "app",
                "event",
                "id",
                "version",
                "previous",
                "os",
                "os_version",
                "arch"
            ]
        );
        assert!(!names("active").contains(&"previous".to_string()));
        assert!(form(&config, "updated", "1.1.0", "24.04").contains("&previous=1.0.0&"));
    }

    #[test]
    fn the_linux_version_is_a_number_the_server_takes() {
        for (line, number) in [
            ("VERSION_ID=\"24.04\"", "24.04"),
            ("NAME=x\nVERSION_ID=43\nID=fedora", "43"),
            ("VERSION_ID=\"20270103\"", "0"),
            ("VERSION_ID=\"rolling\"", "0"),
            ("VERSION_ID=", "0"),
            ("NAME=\"Arch Linux\"", "0"),
        ] {
            assert_eq!(number_in(line), number, "{line}");
        }
    }
}
