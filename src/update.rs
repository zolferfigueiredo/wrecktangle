use std::cmp::Ordering;
use std::sync::{Mutex, PoisonError};

use serde::Deserialize;

use crate::lang;

#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
#[cfg(windows)]
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetTimeouts,
};
#[cfg(windows)]
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
#[cfg(windows)]
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    CreateProcessW, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTUPINFOW, WaitForSingleObject,
};
#[cfg(windows)]
use windows::Win32::UI::Shell::ShellExecuteW;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL};
#[cfg(windows)]
use windows::core::{PCWSTR, PWSTR, w};

const DEFAULT_URL: &str =
    "https://api.github.com/repos/zolferfigueiredo/wrecktangle/releases/latest";
/// Every release, pre-releases included, newest first. A copy that looks for
/// betas asks this one; GitHub never marks a pre-release as the latest release.
const RELEASES_URL: &str =
    "https://api.github.com/repos/zolferfigueiredo/wrecktangle/releases?per_page=30";
const URL_OVERRIDE_VAR: &str = "WRECKTANGLE_UPDATE_URL";
/// Where a release's files download from, `v<version>/<file>`, betas too.
#[cfg(any(windows, target_os = "linux"))]
const DOWNLOADS_URL: &str = "https://github.com/zolferfigueiredo/wrecktangle/releases/download";

const BAD_REPLY: &str = "unexpected reply";
const NO_DOWNLOAD: &str = "no download link";
const BAD_VERSION: &str = "unreadable release version";
const TOO_LARGE: &str = "reply too large";
const NOT_STARTED: &str = "could not start the update check";
const UNREACHABLE: &str = "could not connect";
const BAD_URL: &str = "invalid update URL";
const SERVER_ANSWERED: &str = "server answered ";
const DOWNLOAD_FAILED: &str = "the download failed";
const BAD_CHECKSUM: &str = "the download was damaged";
const INSTALLER_FAILED: &str = "the installer did not finish";
const SUMS_NAME: &str = "SHA256SUMS";
const DAY_SECS: u64 = 24 * 60 * 60;
/// How often the app looks whether an automatic check is due. Checking the
/// time, rather than waiting a whole day or week, keeps to the interval
/// across sleep and right after it changes, and tries again soon after a check
/// that could not connect. Every 10 minutes, as an hourly check would miss a
/// look every hour by a moment.
pub const AUTO_CHECK_POLL_SECS: u64 = 10 * 60;

#[cfg(windows)]
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
#[cfg(windows)]
const MAX_INSTALLER_BYTES: usize = 64 * 1024 * 1024;
/// The installer closes this app before it installs, so a wait that ends
/// with the app still running means the update did not happen.
#[cfg(windows)]
const INSTALLER_WAIT_MS: u32 = 2 * 60 * 1000;
// The installer's AppId (installer/wrecktangle.iss) names this key.
#[cfg(windows)]
const UNINSTALL_KEY: PCWSTR = w!(
    "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{5FC369EA-4EC3-4B23-9F2C-DAA462C9BD79}_is1"
);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Idle,
    Checking,
    UpToDate {
        checked_at: u64,
    },
    /// `url` is the installer, or the release page when the release has no
    /// installer for this architecture. `error` is why the last update
    /// attempt failed, so the next one waits for a click.
    Available {
        version: String,
        url: String,
        sums_url: Option<String>,
        error: Option<String>,
    },
    Downloading {
        version: String,
    },
    Installing {
        version: String,
    },
    NoReleases,
    Failed(String),
}

static STATE: Mutex<State> = Mutex::new(State::Idle);
/// The available release's latest.json, kept whole so its notes follow a
/// change of language.
static LATEST_JSON: Mutex<String> = Mutex::new(String::new());

/// The notes of this version and those before it, gathered by build.rs, so
/// they show after an update without asking the server again.
const OWN_NOTES: &str = include_str!(concat!(env!("OUT_DIR"), "/release-notes.json"));
/// The version this copy was before it was updated; empty when not known.
static UPDATED_FROM: Mutex<String> = Mutex::new(String::new());

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn state() -> State {
    STATE.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn set_state(state: State) {
    *STATE.lock().unwrap_or_else(PoisonError::into_inner) = state;
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn status_line(state: &State) -> String {
    let version = current_version();
    match state {
        State::Idle => lang::format("about.version", &[("version", version)]),
        State::Checking => lang::t("status.checking"),
        State::UpToDate { .. } => format!(
            "{} \u{b7} {}",
            lang::format("about.version", &[("version", version)]),
            lang::t("status.up_to_date")
        ),
        State::Available {
            version,
            error: Some(reason),
            ..
        } => lang::format(
            "status.install_failed",
            &[("version", version), ("reason", &failure_text(reason))],
        ),
        State::Available { version, .. } => {
            lang::format("status.version_available", &[("version", version)])
        }
        State::Downloading { version } => {
            lang::format("status.downloading", &[("version", version)])
        }
        State::Installing { version } => lang::format("status.installing", &[("version", version)]),
        State::NoReleases => lang::t("status.no_releases"),
        State::Failed(message) => {
            lang::format("status.failed", &[("reason", &failure_text(message))])
        }
    }
}

pub fn status_detail(state: &State) -> String {
    match state {
        State::Idle => String::new(),
        State::UpToDate { .. } => lang::t("status.up_to_date"),
        other => status_line(other),
    }
}

fn failure_text(message: &str) -> String {
    let key = match message {
        BAD_REPLY => "failure.bad_reply",
        NO_DOWNLOAD => "failure.no_download",
        BAD_VERSION => "failure.bad_version",
        TOO_LARGE => "failure.too_large",
        NOT_STARTED => "failure.not_started",
        UNREACHABLE => "failure.unreachable",
        BAD_URL => "failure.bad_url",
        DOWNLOAD_FAILED => "failure.download",
        BAD_CHECKSUM => "failure.checksum",
        INSTALLER_FAILED => "failure.installer",
        other => {
            return match other.strip_prefix(SERVER_ANSWERED) {
                Some(code) => lang::format("failure.server", &[("code", code)]),
                None => other.to_string(),
            };
        }
    };
    lang::t(key)
}

/// How often to look for a new release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckInterval {
    Hourly,
    Daily,
    Weekly,
}

impl CheckInterval {
    /// The value config.json holds.
    pub fn code(self) -> &'static str {
        match self {
            CheckInterval::Hourly => "hourly",
            CheckInterval::Daily => "daily",
            CheckInterval::Weekly => "weekly",
        }
    }

    pub fn from_code(code: &str) -> Option<CheckInterval> {
        [
            CheckInterval::Hourly,
            CheckInterval::Daily,
            CheckInterval::Weekly,
        ]
        .into_iter()
        .find(|interval| interval.code() == code)
    }

    /// How often `version` checks until someone picks: betas come more often.
    fn default_for(version: &str) -> CheckInterval {
        if is_pre_release(version) {
            CheckInterval::Daily
        } else {
            CheckInterval::Weekly
        }
    }

    fn secs(self) -> u64 {
        match self {
            CheckInterval::Hourly => 60 * 60,
            CheckInterval::Daily => DAY_SECS,
            CheckInterval::Weekly => 7 * DAY_SECS,
        }
    }
}

/// The tray menu's "Check automatically" choices, as (label key, interval);
/// None is never.
pub const AUTO_CHECK_CHOICES: [(&str, Option<CheckInterval>); 4] = [
    ("tray.auto_hourly", Some(CheckInterval::Hourly)),
    ("tray.auto_daily", Some(CheckInterval::Daily)),
    ("tray.auto_weekly", Some(CheckInterval::Weekly)),
    ("tray.auto_never", None),
];

/// Whether "Check automatically" has `interval`. Hourly is for betas, and stays
/// for good once it was picked, in final versions too.
fn offers(interval: Option<CheckInterval>, version: &str, picked_hourly: bool) -> bool {
    interval != Some(CheckInterval::Hourly) || picked_hourly || is_pre_release(version)
}

/// Whether an automatic check is due. A clock set back past the last check
/// counts as due, so a wrong clock cannot suppress checks indefinitely.
pub fn auto_check_due(interval: Option<CheckInterval>, last_check: u64, now: u64) -> bool {
    interval.is_some_and(|interval| last_check > now || now - last_check >= interval.secs())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Option<String>,
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(pre) = &self.pre {
            write!(f, "-{pre}")?;
        }
        Ok(())
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        let core =
            (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch));
        core.then_with(|| match (&self.pre, &other.pre) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => cmp_pre_release(a, b),
        })
    }
}

fn cmp_pre_release(a: &str, b: &str) -> Ordering {
    let mut left = a.split('.');
    let mut right = b.split('.');
    loop {
        match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let order = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(x), Ok(y)) => x.cmp(&y),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => x.cmp(y),
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

pub fn parse_version(text: &str) -> Option<Version> {
    let text = text.trim();
    let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
    let text = text.split('+').next()?;
    let (core, pre) = match text.split_once('-') {
        Some((core, pre)) if !pre.is_empty() => (core, Some(pre.to_string())),
        Some(_) => return None,
        None => (text, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(Version {
        major,
        minor,
        patch,
        pre,
    })
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(candidate), Some(current)) => candidate > current,
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub url: String,
    pub sums_url: Option<String>,
}

#[derive(Deserialize)]
struct ReleaseJson {
    tag_name: String,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<AssetJson>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

#[derive(Deserialize)]
struct AssetJson {
    name: String,
    #[serde(default)]
    browser_download_url: Option<String>,
}

/// The architecture this copy was built for, as release files name it, so a
/// 32-bit copy updates to the 32-bit installer.
const ARCH: &str = if cfg!(target_arch = "x86") {
    "x86"
} else {
    "x64"
};

/// The installer a release publishes for this architecture, named after the
/// release's version.
fn installer_name(tag: &str) -> String {
    format!(
        "Wrecktangle-{}-{ARCH}-setup.exe",
        tag.trim_start_matches('v')
    )
}

pub fn parse_release(json: &str) -> Result<Release, &'static str> {
    let release: ReleaseJson = serde_json::from_str(json).map_err(|_| BAD_REPLY)?;
    let wanted = wanted_asset(&release.tag_name);
    release_from(release, wanted.as_deref())
}

/// The newest release in a `/releases` list, or None when there is none.
/// Drafts never count, and pre-releases only when `pre_releases` is set,
/// which "Check for beta releases" does.
pub fn parse_release_list(json: &str, pre_releases: bool) -> Result<Option<Release>, &'static str> {
    let releases: Vec<ReleaseJson> = serde_json::from_str(json).map_err(|_| BAD_REPLY)?;
    releases
        .into_iter()
        .filter(|release| !release.draft && (pre_releases || !release.prerelease))
        .filter_map(|release| Some((parse_version(&release.tag_name)?, release)))
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, release)| {
            let wanted = wanted_asset(&release.tag_name);
            release_from(release, wanted.as_deref())
        })
        .transpose()
}

/// Whether a version is a pre-release, such as 0.9.0-beta.1.
pub fn is_pre_release(version: &str) -> bool {
    parse_version(version).is_some_and(|v| v.pre.is_some())
}

/// "Check for beta releases" once `version` has run: a beta turns it on,
/// unless it was already set. Nothing takes it back, so every later version,
/// releases too, keeps the switch as it was left. As the other apps do.
fn remember_beta(version: &str, check_betas: Option<bool>) -> Option<bool> {
    check_betas.or(is_pre_release(version).then_some(true))
}

/// One version's lines from release-notes/<version>.json, which the Release
/// workflow gathers into each release's latest.json.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReleaseNote {
    pub version: String,
    pub date: String,
    pub lines: Vec<String>,
}

/// The notes in latest.json of the versions after `installed` up to
/// `latest`, newest first, in `language`, else in English. A release from
/// before the notes, or none fetched, has none.
pub fn release_notes(
    json: &str,
    installed: &str,
    latest: &str,
    language: &str,
) -> Vec<ReleaseNote> {
    let Ok(file) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let mut notes: Vec<ReleaseNote> = file["notes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|note| {
            let version = note["version"].as_str()?;
            if !is_newer(version, installed) || is_newer(version, latest) {
                return None;
            }
            let lines: Vec<String> = [language, "en"]
                .into_iter()
                .find_map(|code| note[code].as_array())?
                .iter()
                .filter_map(|line| line.as_str().map(str::to_string))
                .collect();
            (!lines.is_empty()).then(|| ReleaseNote {
                version: version.to_string(),
                date: note["date"].as_str().unwrap_or_default().to_string(),
                lines,
            })
        })
        .collect();
    notes.sort_by_key(|note| std::cmp::Reverse(parse_version(&note.version)));
    notes
}

fn language() -> &'static str {
    lang::LANGUAGES[lang::current_index()].code
}

/// What's new in the available update since this version, in the app's
/// language.
pub fn notes(latest: &str) -> Vec<ReleaseNote> {
    let json = LATEST_JSON.lock().unwrap_or_else(PoisonError::into_inner);
    release_notes(&json, current_version(), latest, language())
}

/// What an update from `from` to `to` brought: the notes since `from`, or
/// only those of `to` when `from` isn't known. A release leaves out the
/// betas before it, whose changes its own notes tell. As WeeJ does.
fn notes_of_update(json: &str, from: &str, to: &str, language: &str) -> Vec<ReleaseNote> {
    let known = is_newer(to, from);
    let mut notes = release_notes(json, if known { from } else { "0.0.0" }, to, language);
    notes.retain(|note| {
        note.version == to || (known && (is_pre_release(to) || !is_pre_release(&note.version)))
    });
    notes
}

/// What's new since the version this copy was before its update.
pub fn notes_since_update() -> Vec<ReleaseNote> {
    let from = UPDATED_FROM.lock().unwrap_or_else(PoisonError::into_inner);
    notes_of_update(OWN_NOTES, &from, current_version(), language())
}

/// Whether the app now running as `now` is an update of the `before` that
/// ran last. `relaunched` is the installer saying so, which versions that
/// did not write down theirs need.
fn was_updated(before: &str, now: &str, relaunched: bool) -> bool {
    relaunched || is_newer(now, before)
}

/// Writes down which version runs now, and that a beta ran; true the first
/// time after an update.
#[cfg(any(windows, target_os = "linux"))]
pub fn note_version(relaunched: bool) -> bool {
    let config = crate::app::current_config();
    let before = config.last_version;
    let now = current_version();
    let check_betas = remember_beta(now, config.check_betas);
    if before != now || check_betas != config.check_betas {
        crate::app::update_config(|config| {
            config.last_version = now.to_string();
            config.check_betas = check_betas;
        });
    }
    let updated = was_updated(&before, now, relaunched);
    *UPDATED_FROM.lock().unwrap_or_else(PoisonError::into_inner) = before;
    updated
}

/// The release file this copy updates from: the Windows installer for its
/// architecture, or on Linux the package of the kind it was installed from.
/// None (a Linux copy that came from none of them, such as a development
/// build) leaves the release page. Tests use the Windows name on every
/// system, so they read the same everywhere.
#[cfg(any(windows, test))]
fn wanted_asset(tag: &str) -> Option<String> {
    Some(installer_name(tag))
}

#[cfg(all(not(windows), not(test)))]
fn wanted_asset(tag: &str) -> Option<String> {
    // dpkg lists the files of every package it installed here.
    const DPKG_LIST: &str = "/var/lib/dpkg/info/wrecktangle.list";
    let kind = linux_install_kind(
        std::env::var("APPIMAGE").ok().as_deref(),
        &std::env::current_exe().ok()?,
        std::path::Path::new(DPKG_LIST).exists(),
    )?;
    linux_package_name(tag, kind, std::env::consts::ARCH)
}

/// The Linux packages a release carries.
#[cfg(any(not(windows), test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinuxInstall {
    Deb,
    Rpm,
    AppImage,
    Tarball,
}

/// How this copy was installed, from where it runs. An AppImage says so in
/// `APPIMAGE`. The .deb and the .rpm both put it in /usr/bin, and dpkg
/// knowing the package tells them apart. install.sh, from the .tar.gz or a
/// build from source, puts it in ~/.local/bin. Anything else is None.
#[cfg(any(not(windows), test))]
pub(crate) fn linux_install_kind(
    appimage: Option<&str>,
    exe: &std::path::Path,
    dpkg_knows: bool,
) -> Option<LinuxInstall> {
    if appimage.is_some_and(|path| !path.is_empty()) {
        return Some(LinuxInstall::AppImage);
    }
    if exe == std::path::Path::new("/usr/bin/wrecktangle") {
        return Some(if dpkg_knows {
            LinuxInstall::Deb
        } else {
            LinuxInstall::Rpm
        });
    }
    exe.ends_with(".local/bin/wrecktangle")
        .then_some(LinuxInstall::Tarball)
}

/// A release's file of `kind` for `arch` (as Rust names the architecture),
/// named the way the Release workflow names it. None for an architecture
/// the release builds nothing for.
#[cfg(any(not(windows), test))]
fn linux_package_name(tag: &str, kind: LinuxInstall, arch: &str) -> Option<String> {
    let version = tag.trim_start_matches('v');
    let deb_arch = match arch {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        _ => return None,
    };
    Some(match kind {
        LinuxInstall::Deb => format!("Wrecktangle-{version}-{deb_arch}.deb"),
        LinuxInstall::Rpm => format!("Wrecktangle-{version}-{arch}.rpm"),
        LinuxInstall::AppImage => format!("Wrecktangle-{version}-{arch}.AppImage"),
        LinuxInstall::Tarball => format!("Wrecktangle-{version}-{arch}-linux.tar.gz"),
    })
}

fn release_from(release: ReleaseJson, wanted: Option<&str>) -> Result<Release, &'static str> {
    let asset_url = |name: &str| {
        release
            .assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(name))
            .and_then(|a| a.browser_download_url.clone())
            .filter(|u| is_openable_url(u))
    };
    let url = wanted
        .and_then(asset_url)
        .or(release.html_url.clone())
        .filter(|u| is_openable_url(u))
        .ok_or(NO_DOWNLOAD)?;
    let sums_url = asset_url(SUMS_NAME);
    Ok(Release {
        tag: release.tag_name,
        url,
        sums_url,
    })
}

/// Only web links are handed to the shell, never a file path or other
/// scheme from a server reply.
pub fn is_openable_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// What an update needs to install itself: the installer and the
/// SHA256SUMS that vouches for it. None when the release only offers its page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    pub version: String,
    pub file: String,
    pub url: String,
    pub sums_url: String,
}

pub fn download_for(state: &State) -> Option<Download> {
    let State::Available {
        version,
        url,
        sums_url: Some(sums_url),
        ..
    } = state
    else {
        return None;
    };
    let file = installer_name(version);
    let named = url
        .rsplit('/')
        .next()
        .is_some_and(|last| last.eq_ignore_ascii_case(&file));
    named.then(|| Download {
        version: version.clone(),
        file,
        url: url.clone(),
        sums_url: sums_url.clone(),
    })
}

/// The SHA-256 that SHA256SUMS (`sha256sum` output) lists for `file`, in
/// lowercase hex.
pub fn expected_sha256(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, name) = line.trim().split_once(char::is_whitespace)?;
        let name = name.trim_start().trim_start_matches('*');
        let valid = hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit());
        (valid && name.eq_ignore_ascii_case(file)).then(|| hash.to_ascii_lowercase())
    })
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether two folder paths are the same folder, as Windows compares them.
pub fn same_dir(a: &str, b: &str) -> bool {
    let normal = |p: &str| {
        p.trim()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    let a = normal(a);
    !a.is_empty() && a == normal(b)
}

pub fn evaluate(status: u16, body: &str, current: &str, betas: bool, now: u64) -> State {
    match status {
        404 => State::NoReleases,
        200 => {
            // `/releases` answers with a list, `/releases/latest` with one.
            let parsed = if body.trim_start().starts_with('[') {
                parse_release_list(body, betas)
            } else {
                parse_release(body).map(Some)
            };
            let release = match parsed {
                Ok(Some(release)) => release,
                Ok(None) => return State::NoReleases,
                Err(message) => return State::Failed(message.to_string()),
            };
            let Some(latest) = parse_version(&release.tag) else {
                return State::Failed(BAD_VERSION.to_string());
            };
            if is_newer(&release.tag, current) {
                State::Available {
                    version: latest.to_string(),
                    url: release.url,
                    sums_url: release.sums_url,
                    error: None,
                }
            } else {
                State::UpToDate { checked_at: now }
            }
        }
        other => State::Failed(format!("{SERVER_ANSWERED}{other}")),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Url {
    pub secure: bool,
    pub host: String,
    pub port: u16,
    pub path: String,
}

/// Plain http is accepted only when `allow_http` is set, which is the case
/// only for the `WRECKTANGLE_UPDATE_URL` override and a development build's
/// `STATS_URL`.
pub fn parse_url(url: &str, allow_http: bool) -> Option<Url> {
    let (secure, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else if allow_http && let Some(rest) = url.strip_prefix("http://") {
        (false, rest)
    } else {
        return None;
    };
    let rest = rest.split('#').next()?;
    let split = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(split);
    if authority.is_empty() || authority.contains(['@', '[', ']']) {
        return None;
    }
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, port.parse::<u16>().ok().filter(|p| *p != 0)?),
        None => (authority, if secure { 443 } else { 80 }),
    };
    if host.is_empty() {
        return None;
    }
    let path = if tail.is_empty() {
        "/".to_string()
    } else if tail.starts_with('?') {
        format!("/{tail}")
    } else {
        tail.to_string()
    };
    Some(Url {
        secure,
        host: host.to_string(),
        port,
        path,
    })
}

fn url_override() -> Option<String> {
    std::env::var(URL_OVERRIDE_VAR)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn endpoint(betas: bool) -> Result<Url, String> {
    match url_override() {
        Some(value) => parse_url(&value, true)
            .ok_or_else(|| format!("{URL_OVERRIDE_VAR} is not a valid http or https URL")),
        None => {
            let url = if betas { RELEASES_URL } else { DEFAULT_URL };
            parse_url(url, false).ok_or_else(|| BAD_URL.to_string())
        }
    }
}

#[cfg(any(windows, target_os = "linux"))]
pub fn auto_check() -> Option<CheckInterval> {
    let config = crate::app::current_config();
    let default = || CheckInterval::default_for(current_version());
    config
        .check_updates
        .then(|| config.check_interval.unwrap_or_else(default))
}

/// Whether the tray menu shows this choice of "Check automatically".
#[cfg(any(windows, target_os = "linux"))]
pub fn offers_auto_check(interval: Option<CheckInterval>) -> bool {
    let picked = crate::app::current_config().picked_hourly;
    offers(interval, current_version(), picked)
}

#[cfg(any(windows, target_os = "linux"))]
pub fn set_auto(enabled: bool) {
    crate::app::update_config(|config| config.check_updates = enabled);
}

/// Checks this often from now on, or never. Turned off, the interval stays
/// for when the switch in Settings turns checking on again.
#[cfg(any(windows, target_os = "linux"))]
pub fn set_auto_check(interval: Option<CheckInterval>) {
    crate::app::update_config(|config| {
        config.check_updates = interval.is_some();
        if let Some(interval) = interval {
            config.check_interval = Some(interval);
            config.picked_hourly |= interval == CheckInterval::Hourly;
        }
    });
}

#[cfg(windows)]
pub fn auto_install_enabled() -> bool {
    crate::app::current_config().install_updates
}

#[cfg(windows)]
pub fn set_auto_install(enabled: bool) {
    crate::app::update_config(|config| config.install_updates = enabled);
}

/// Whether checks look for betas too: off until the switch or a beta turns
/// it on.
#[cfg(any(windows, target_os = "linux"))]
pub fn checks_betas() -> bool {
    crate::app::current_config().check_betas.unwrap_or(false)
}

/// A beta found while the switch was on isn't offered once it is off.
#[cfg(any(windows, target_os = "linux"))]
pub fn set_check_betas(on: bool) {
    crate::app::update_config(|config| config.check_betas = Some(on));
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    if !on && matches!(&*state, State::Available { version, .. } if is_pre_release(version)) {
        *state = State::Idle;
    }
}

#[cfg(any(windows, target_os = "linux"))]
pub fn check_now() {
    start_check(false);
}

#[cfg(any(windows, target_os = "linux"))]
pub fn check_auto_if_due() {
    let last_check = crate::app::current_config().last_update_check;
    if auto_check_due(auto_check(), last_check, now_unix()) {
        start_check(true);
    }
}

/// Whether the available update can install itself: this is the installed
/// copy (a portable or dev copy is never replaced) and the release has an
/// installer with checksums.
#[cfg(windows)]
pub fn can_install() -> bool {
    download_for(&state()).is_some() && is_installed_copy()
}

/// Whether to install the available update without a click: the switch is
/// on and the last attempt did not fail.
#[cfg(windows)]
pub fn should_install_now() -> bool {
    matches!(state(), State::Available { error: None, .. })
        && auto_install_enabled()
        && can_install()
}

/// Downloads the installer, checks it against SHA256SUMS and runs it
/// silently; the installer closes this app, installs and opens the new
/// version. Without an installable update this opens the download in the
/// browser, as before.
#[cfg(windows)]
pub fn install() {
    let current = state();
    let Some(download) = download_for(&current).filter(|_| is_installed_copy()) else {
        if let State::Available { url, .. } = current {
            open_url(&url);
        }
        return;
    };
    set_state(State::Downloading {
        version: download.version.clone(),
    });
    let hwnd = crate::app::main_hwnd().0 as isize;
    post_update_done(hwnd);
    let spawned = std::thread::Builder::new()
        .name("update-install".to_string())
        .spawn(move || {
            if let Err(reason) = download_and_run(&download, hwnd) {
                set_state(State::Available {
                    version: download.version.clone(),
                    url: download.url.clone(),
                    sums_url: Some(download.sums_url.clone()),
                    error: Some(reason),
                });
            }
            post_update_done(hwnd);
        });
    if spawned.is_err() {
        set_state(current);
    }
}

#[cfg(windows)]
fn download_and_run(download: &Download, hwnd: isize) -> Result<(), String> {
    let installer = fetch_file(&download.url, MAX_INSTALLER_BYTES)?;
    let sums = fetch_file(&download.sums_url, MAX_BODY_BYTES)?;
    let expected =
        expected_sha256(&String::from_utf8_lossy(&sums), &download.file).ok_or(BAD_CHECKSUM)?;
    if sha256(&installer).as_deref() != Some(expected.as_str()) {
        return Err(BAD_CHECKSUM.to_string());
    }

    let folder = downloads_dir();
    std::fs::create_dir_all(&folder).map_err(|_| DOWNLOAD_FAILED.to_string())?;
    let path = folder.join(&download.file);
    std::fs::write(&path, &installer).map_err(|_| DOWNLOAD_FAILED.to_string())?;

    set_state(State::Installing {
        version: download.version.clone(),
    });
    post_update_done(hwnd);
    let process = start_installer(&path)?;
    unsafe {
        WaitForSingleObject(process, INSTALLER_WAIT_MS);
        let _ = CloseHandle(process);
    }
    Err(INSTALLER_FAILED.to_string())
}

#[cfg(windows)]
fn downloads_dir() -> std::path::PathBuf {
    std::env::temp_dir().join("Wrecktangle")
}

/// Removes installers left from earlier updates.
#[cfg(windows)]
pub fn clean_downloads() {
    let _ = std::fs::remove_dir_all(downloads_dir());
}

#[cfg(windows)]
fn start_installer(path: &std::path::Path) -> Result<HANDLE, String> {
    let mut command = to_wide(&format!(
        "\"{}\" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-",
        path.display()
    ));
    let startup = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut info = PROCESS_INFORMATION::default();
    unsafe {
        CreateProcessW(
            PCWSTR::null(),
            Some(PWSTR(command.as_mut_ptr())),
            None,
            None,
            false,
            PROCESS_CREATION_FLAGS(0),
            None,
            PCWSTR::null(),
            &startup,
            &mut info,
        )
        .map_err(|_| INSTALLER_FAILED.to_string())?;
        let _ = CloseHandle(info.hThread);
    }
    Ok(info.hProcess)
}

#[cfg(windows)]
fn post_update_done(hwnd: isize) {
    unsafe {
        let _ = PostMessageW(
            Some(HWND(hwnd as *mut core::ffi::c_void)),
            crate::app::WM_APP_UPDATE_DONE,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

/// Whether this exe is the copy the installer put in place, by the
/// uninstall entry's InstallLocation.
#[cfg(windows)]
pub fn is_installed_copy() -> bool {
    let Some(location) = install_location() else {
        return false;
    };
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.display().to_string()))
        .is_some_and(|dir| same_dir(&location, &dir))
}

#[cfg(windows)]
fn install_location() -> Option<String> {
    registry_text(HKEY_CURRENT_USER, UNINSTALL_KEY, w!("InstallLocation"))
}

#[cfg(windows)]
pub fn registry_text(root: HKEY, key: PCWSTR, value: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let err = unsafe {
        RegGetValueW(
            root,
            key,
            value,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut len),
        )
    };
    if err.0 != 0 {
        return None;
    }
    let chars = (len as usize / 2).min(buf.len());
    Some(
        String::from_utf16_lossy(&buf[..chars])
            .trim_end_matches('\0')
            .to_string(),
    )
}

#[cfg(windows)]
fn sha256(data: &[u8]) -> Option<String> {
    let mut hash = [0u8; 32];
    let status = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash) };
    status.is_ok().then(|| to_hex(&hash))
}

/// Downloads a release file. Release links are https; plain http is
/// accepted only with the `WRECKTANGLE_UPDATE_URL` override, as for the
/// check itself.
#[cfg(windows)]
fn fetch_file(url: &str, limit: usize) -> Result<Vec<u8>, String> {
    let url = parse_url(url, url_override().is_some()).ok_or(DOWNLOAD_FAILED)?;
    let agent = format!("Wrecktangle/{}", current_version());
    match fetch_bytes(
        &url,
        &agent,
        "Accept: application/octet-stream\r\n",
        None,
        limit,
    )? {
        (200, body) => Ok(body),
        _ => Err(DOWNLOAD_FAILED.to_string()),
    }
}

#[cfg(windows)]
pub fn open_url(url: &str) {
    if !is_openable_url(url) {
        return;
    }
    let wide = to_wide(url);
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

// Runs on the UI thread. The worker posts the result back instead of
// touching any UI state itself.
#[cfg(any(windows, target_os = "linux"))]
fn start_check(auto: bool) {
    {
        let mut guard = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        if *guard == State::Checking {
            return;
        }
        *guard = State::Checking;
    }

    // The settings live on this thread, not on the worker's.
    let betas = checks_betas();
    let report = check_reporter();
    let spawned = std::thread::Builder::new()
        .name("update-check".to_string())
        .spawn(move || {
            let result = run_check(betas);
            let checked_at = match &result {
                State::UpToDate { checked_at } => *checked_at,
                State::Available { .. } | State::NoReleases => now_unix(),
                _ => 0,
            };
            set_state(result);
            report(auto, checked_at);
        });
    if spawned.is_err() {
        set_state(State::Failed(NOT_STARTED.to_string()));
    }
}

/// Tells the UI thread a check finished: whether it was automatic, and
/// when it reached the server (0 when it didn't).
#[cfg(windows)]
fn check_reporter() -> impl Fn(bool, u64) + Send + 'static {
    let hwnd = crate::app::main_hwnd().0 as isize;
    move |auto, checked_at| unsafe {
        let _ = PostMessageW(
            Some(HWND(hwnd as *mut core::ffi::c_void)),
            crate::app::WM_APP_UPDATE_DONE,
            WPARAM(auto as usize),
            LPARAM(checked_at as isize),
        );
    }
}

#[cfg(target_os = "linux")]
fn check_reporter() -> impl Fn(bool, u64) + Send + 'static {
    |auto, checked_at| {
        crate::linux::x11::post(crate::linux::x11::Message::UpdateDone { auto, checked_at })
    }
}

#[cfg(any(windows, target_os = "linux"))]
fn run_check(betas: bool) -> State {
    let url = match endpoint(betas) {
        Ok(url) => url,
        Err(message) => return State::Failed(message),
    };
    let agent = format!("Wrecktangle/{}", current_version());
    let state = match fetch(&url, &agent) {
        Ok((status, body)) => evaluate(status, &body, current_version(), betas, now_unix()),
        Err(message) => State::Failed(message),
    };
    // The notes are in the new release's own latest.json, which for a beta
    // also has the betas'. Without them the update is offered all the same.
    if let State::Available { version, .. } = &state {
        let json = parse_url(&format!("{DOWNLOADS_URL}/v{version}/latest.json"), false)
            .and_then(|url| match fetch(&url, &agent) {
                Ok((200, body)) => Some(body),
                _ => None,
            })
            .unwrap_or_default();
        *LATEST_JSON.lock().unwrap_or_else(PoisonError::into_inner) = json;
    }
    state
}

#[cfg(any(windows, target_os = "linux"))]
fn fetch(url: &Url, agent: &str) -> Result<(u16, String), String> {
    request(url, agent, None)
}

/// Posts a form (`usage`) and gives back the status the server answered with.
#[cfg(any(windows, target_os = "linux"))]
pub fn post_form(url: &str, form: &str) -> Option<u16> {
    let url = parse_url(url, cfg!(debug_assertions))?;
    let agent = format!("Wrecktangle/{}", current_version());
    let (status, _) = request(&url, &agent, Some(form)).ok()?;
    Some(status)
}

/// A Linux copy is built from source by the install script, so it never
/// replaces itself: an update opens the release page.
#[cfg(target_os = "linux")]
pub fn can_install() -> bool {
    false
}

#[cfg(target_os = "linux")]
pub fn should_install_now() -> bool {
    false
}

/// Downloads the new release's file of the kind this copy was installed
/// from, in the browser, or opens the release page when there is none.
#[cfg(target_os = "linux")]
pub fn install() {
    if let State::Available { url, .. } = state() {
        open_url(&url);
    }
}

#[cfg(target_os = "linux")]
pub fn open_url(url: &str) {
    if is_openable_url(url) {
        crate::linux::spawn("xdg-open", &[url]);
    }
}

#[cfg(target_os = "linux")]
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

/// Fetches the release JSON, or posts a form, with curl, which follows the
/// system's proxy settings and CA store. The status code comes after the
/// body, on a line of its own.
#[cfg(target_os = "linux")]
fn request(url: &Url, agent: &str, form: Option<&str>) -> Result<(u16, String), String> {
    let scheme = if url.secure { "https" } else { "http" };
    let address = format!("{scheme}://{}:{}{}", url.host, url.port, url.path);
    let protocols = if url.secure { "=https" } else { "=http,https" };
    let limit = MAX_BODY_BYTES.to_string();
    let output = std::process::Command::new("curl")
        .args([
            "--silent",
            "--location",
            "--proto",
            protocols,
            "--proto-redir",
            protocols,
            "--max-time",
            "15",
            "--max-filesize",
            &limit,
            "--user-agent",
            agent,
            "--header",
            "Accept: application/vnd.github+json",
            "--write-out",
            "\n%{http_code}",
            &address,
        ])
        .args(form.map(|form| ["--data", form]).into_iter().flatten())
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .map_err(|_| UNREACHABLE.to_string())?;
    if !output.status.success() {
        return Err(UNREACHABLE.to_string());
    }
    if output.stdout.len() > MAX_BODY_BYTES + 8 {
        return Err(TOO_LARGE.to_string());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let (body, code) = text.rsplit_once('\n').ok_or(BAD_REPLY)?;
    let status = code
        .trim()
        .parse::<u16>()
        .map_err(|_| BAD_REPLY.to_string())?;
    if status == 0 {
        return Err(UNREACHABLE.to_string());
    }
    Ok((status, body.to_string()))
}

#[cfg(windows)]
fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
struct Handle(*mut core::ffi::c_void);

#[cfg(windows)]
impl Handle {
    fn new(raw: *mut core::ffi::c_void) -> Result<Handle, String> {
        if raw.is_null() {
            Err(UNREACHABLE.to_string())
        } else {
            Ok(Handle(raw))
        }
    }
}

#[cfg(windows)]
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
fn request(url: &Url, agent: &str, form: Option<&str>) -> Result<(u16, String), String> {
    let headers = match form {
        Some(_) => "Content-Type: application/x-www-form-urlencoded\r\n",
        None => "Accept: application/vnd.github+json\r\n",
    };
    let (status, body) = fetch_bytes(url, agent, headers, form, MAX_BODY_BYTES)?;
    Ok((status, String::from_utf8_lossy(&body).into_owned()))
}

// WinHTTP follows the redirect GitHub answers release downloads with.
#[cfg(windows)]
fn fetch_bytes(
    url: &Url,
    agent: &str,
    headers: &str,
    form: Option<&str>,
    limit: usize,
) -> Result<(u16, Vec<u8>), String> {
    let unreachable = |_| UNREACHABLE.to_string();
    unsafe {
        let agent_w = to_wide(agent);
        let session = Handle::new(WinHttpOpen(
            PCWSTR(agent_w.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        let _ = WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, 15_000);

        let host_w = to_wide(&url.host);
        let connection = Handle::new(WinHttpConnect(
            session.0,
            PCWSTR(host_w.as_ptr()),
            url.port,
            0,
        ))?;

        let path_w = to_wide(&url.path);
        let flags = if url.secure {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            if form.is_some() {
                w!("POST")
            } else {
                w!("GET")
            },
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        ))?;

        let headers: Vec<u16> = headers.encode_utf16().collect();
        let form = form.unwrap_or_default();
        let length = form.len() as u32;
        WinHttpSendRequest(
            request.0,
            Some(&headers),
            (length > 0).then_some(form.as_ptr() as *const core::ffi::c_void),
            length,
            length,
            0,
        )
        .map_err(unreachable)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(unreachable)?;

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut core::ffi::c_void),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .map_err(unreachable)?;

        let mut body = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let mut read = 0u32;
            WinHttpReadData(
                request.0,
                chunk.as_mut_ptr() as *mut core::ffi::c_void,
                chunk.len() as u32,
                &mut read,
            )
            .map_err(unreachable)?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read as usize]);
            if body.len() > limit {
                return Err(TOO_LARGE.to_string());
            }
        }
        Ok((status as u16, body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASE_JSON: &str = r#"{
        "url": "https://api.github.com/repos/zolferfigueiredo/wrecktangle/releases/1",
        "html_url": "https://github.com/zolferfigueiredo/wrecktangle/releases/tag/v0.3.0",
        "tag_name": "v0.3.0",
        "name": "v0.3.0",
        "draft": false,
        "prerelease": false,
        "body": "notes",
        "assets": [
            {"name": "notes.txt", "browser_download_url": "https://github.com/x/releases/download/v0.3.0/notes.txt"},
            {"name": "Wrecktangle-0.2.2-x64-setup.exe", "browser_download_url": "https://github.com/x/releases/download/v0.3.0/Wrecktangle-0.2.2-x64-setup.exe"},
            {"name": "Wrecktangle-0.3.0-x86-setup.exe", "browser_download_url": "https://github.com/x/releases/download/v0.3.0/Wrecktangle-0.3.0-x86-setup.exe"},
            {"name": "Wrecktangle-0.3.0-x64-setup.exe", "browser_download_url": "https://github.com/x/releases/download/v0.3.0/Wrecktangle-0.3.0-x64-setup.exe"},
            {"name": "SHA256SUMS", "browser_download_url": "https://github.com/x/releases/download/v0.3.0/SHA256SUMS"}
        ]
    }"#;

    const SUMS_URL: &str = "https://github.com/x/releases/download/v0.3.0/SHA256SUMS";

    /// The installer RELEASE_JSON offers this build's architecture.
    fn expected_installer() -> String {
        format!("https://github.com/x/releases/download/v0.3.0/Wrecktangle-0.3.0-{ARCH}-setup.exe")
    }

    #[test]
    fn parse_version_accepts_plain_and_prefixed_versions() {
        let v = parse_version("v1.2.3").unwrap();
        assert_eq!(v.to_string(), "1.2.3");
        assert_eq!(parse_version("0.10.0").unwrap().to_string(), "0.10.0");
        assert_eq!(parse_version("1.2.3+build.5").unwrap().to_string(), "1.2.3");
        assert_eq!(
            parse_version("1.2.3-rc.1").unwrap().to_string(),
            "1.2.3-rc.1"
        );
    }

    #[test]
    fn parse_version_rejects_malformed_input() {
        for bad in [
            "", "v", "1", "1.2", "1.2.3.4", "a.b.c", "1.2.x", "1.2.3-", "latest",
        ] {
            assert!(parse_version(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn versions_compare_numerically_not_textually() {
        assert!(is_newer("0.10.0", "0.9.0"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(is_newer("v0.2.1", "0.2.0"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
    }

    #[test]
    fn pre_releases_sort_below_their_release() {
        assert!(is_newer("1.0.0", "1.0.0-rc.1"));
        assert!(!is_newer("1.0.0-rc.1", "1.0.0"));
        assert!(is_newer("1.0.0-rc.2", "1.0.0-rc.1"));
        assert!(is_newer("1.0.0-rc.10", "1.0.0-rc.9"));
        assert!(is_newer("1.0.0-rc.1", "1.0.0-beta.9"));
        assert!(is_newer("1.0.0-rc.1.1", "1.0.0-rc.1"));
    }

    #[test]
    fn unparseable_versions_are_never_newer() {
        assert!(!is_newer("latest", "0.2.0"));
        assert!(!is_newer("0.3.0", "dev"));
    }

    #[test]
    fn current_version_is_valid_semver() {
        assert!(parse_version(current_version()).is_some());
    }

    #[test]
    fn release_json_picks_the_installer_named_for_its_version() {
        let release = parse_release(RELEASE_JSON).unwrap();
        assert_eq!(release.tag, "v0.3.0");
        assert_eq!(release.url, expected_installer());
    }

    #[test]
    fn release_json_picks_the_checksums() {
        assert_eq!(
            parse_release(RELEASE_JSON).unwrap().sums_url.as_deref(),
            Some(SUMS_URL)
        );
        let without =
            r#"{"tag_name":"v0.3.0","html_url":"https://github.com/x/releases/tag/v0.3.0"}"#;
        assert_eq!(parse_release(without).unwrap().sums_url, None);
    }

    fn available(url: &str, sums_url: Option<&str>) -> State {
        State::Available {
            version: "0.3.0".to_string(),
            url: url.to_string(),
            sums_url: sums_url.map(str::to_string),
            error: None,
        }
    }

    #[test]
    fn an_update_installs_from_its_installer_with_checksums() {
        assert_eq!(
            download_for(&available(&expected_installer(), Some(SUMS_URL))),
            Some(Download {
                version: "0.3.0".to_string(),
                file: format!("Wrecktangle-0.3.0-{ARCH}-setup.exe"),
                url: expected_installer(),
                sums_url: SUMS_URL.to_string(),
            })
        );
        assert_eq!(download_for(&available(&expected_installer(), None)), None);
        let page = "https://github.com/x/releases/tag/v0.3.0";
        assert_eq!(download_for(&available(page, Some(SUMS_URL))), None);
        assert_eq!(download_for(&State::Checking), None);
    }

    #[test]
    fn checksums_are_read_from_sha256sum_output() {
        let a = "a".repeat(64);
        let b = "B".repeat(64);
        let sums = format!(
            "{a}  Wrecktangle-0.3.0-x64.zip\n{b} *Wrecktangle-0.3.0-x64-setup.exe\nnot a line\n"
        );
        assert_eq!(
            expected_sha256(&sums, "Wrecktangle-0.3.0-x64-setup.exe"),
            Some("b".repeat(64))
        );
        assert_eq!(
            expected_sha256(&sums, "Wrecktangle-0.3.0-x64.zip"),
            Some(a.clone())
        );
        assert_eq!(expected_sha256(&sums, "other.exe"), None);
        assert_eq!(expected_sha256("abc  short.exe", "short.exe"), None);
    }

    #[test]
    fn hex_is_lowercase_and_two_digits_a_byte() {
        assert_eq!(to_hex(&[0x00, 0x0f, 0xab, 0xff]), "000fabff");
    }

    #[test]
    fn same_dir_ignores_case_slashes_and_a_trailing_separator() {
        assert!(same_dir(
            "C:\\Users\\Zolfe\\AppData\\Local\\Programs\\Wrecktangle\\",
            "c:\\users\\zolfe\\appdata\\local\\programs\\wrecktangle"
        ));
        assert!(same_dir("C:/Apps/Wrecktangle", "C:\\Apps\\Wrecktangle"));
        assert!(!same_dir(
            "C:\\Users\\Zolfe\\AppData\\Local\\Programs\\Wrecktangle",
            "C:\\dev\\wrecktangle\\target\\release"
        ));
        assert!(!same_dir("", ""));
    }

    #[test]
    fn release_json_falls_back_to_the_release_page() {
        let json = r#"{"tag_name":"v0.3.0","html_url":"https://github.com/x/releases/tag/v0.3.0","assets":[{"name":"other.zip","browser_download_url":"https://example.com/other.zip"}]}"#;
        let release = parse_release(json).unwrap();
        assert_eq!(release.url, "https://github.com/x/releases/tag/v0.3.0");

        let no_assets =
            r#"{"tag_name":"v0.3.0","html_url":"https://github.com/x/releases/tag/v0.3.0"}"#;
        assert_eq!(parse_release(no_assets).unwrap().url, release.url);
    }

    #[test]
    fn installer_name_follows_the_tag() {
        assert_eq!(
            installer_name("v0.3.0"),
            format!("Wrecktangle-0.3.0-{ARCH}-setup.exe")
        );
        assert_eq!(
            installer_name("1.0.0"),
            format!("Wrecktangle-1.0.0-{ARCH}-setup.exe")
        );
        let expected = if cfg!(target_pointer_width = "32") {
            "x86"
        } else {
            "x64"
        };
        assert_eq!(ARCH, expected);
    }

    #[test]
    fn release_json_without_tag_or_link_is_rejected() {
        assert!(parse_release("{}").is_err());
        assert!(parse_release("not json").is_err());
        assert!(parse_release(r#"{"tag_name":"v1.0.0"}"#).is_err());
    }

    #[test]
    fn release_json_ignores_non_web_links() {
        let json = r#"{"tag_name":"v0.3.0","html_url":"file:///c:/windows/system32/calc.exe","assets":[]}"#;
        assert!(parse_release(json).is_err());
    }

    #[test]
    fn evaluate_reports_a_newer_release_as_available() {
        let state = evaluate(200, RELEASE_JSON, "0.2.0", false, 1000);
        assert_eq!(
            state,
            State::Available {
                version: "0.3.0".to_string(),
                url: expected_installer(),
                sums_url: Some(SUMS_URL.to_string()),
                error: None,
            }
        );
    }

    #[test]
    fn evaluate_reports_the_same_or_older_release_as_up_to_date() {
        assert_eq!(
            evaluate(200, RELEASE_JSON, "0.3.0", false, 1000),
            State::UpToDate { checked_at: 1000 }
        );
        assert_eq!(
            evaluate(200, RELEASE_JSON, "1.0.0", false, 7),
            State::UpToDate { checked_at: 7 }
        );
    }

    fn release_list() -> String {
        let release = |tag: &str, prerelease: bool, draft: bool| {
            format!(
                r#"{{"tag_name":"{tag}","html_url":"https://github.com/zolferfigueiredo/wrecktangle/releases/tag/{tag}","prerelease":{prerelease},"draft":{draft},"assets":[]}}"#
            )
        };
        format!(
            "[{},{},{},{}]",
            release("v0.9.0-beta.10", true, true),
            release("v0.9.0-beta.2", true, false),
            release("v0.8.0", false, false),
            release("v0.9.0-beta.1", true, false),
        )
    }

    #[test]
    fn a_linux_copy_knows_how_it_was_installed() {
        use std::path::Path;
        let usr = Path::new("/usr/bin/wrecktangle");
        assert_eq!(
            linux_install_kind(Some("/home/z/Wrecktangle.AppImage"), usr, true),
            Some(LinuxInstall::AppImage)
        );
        assert_eq!(linux_install_kind(None, usr, true), Some(LinuxInstall::Deb));
        assert_eq!(
            linux_install_kind(Some(""), usr, false),
            Some(LinuxInstall::Rpm)
        );
        assert_eq!(
            linux_install_kind(None, Path::new("/home/z/.local/bin/wrecktangle"), false),
            Some(LinuxInstall::Tarball)
        );
        assert_eq!(
            linux_install_kind(
                None,
                Path::new("/home/z/www/wrecktangle/target/debug/wrecktangle"),
                true
            ),
            None
        );
    }

    #[test]
    fn linux_packages_are_named_like_the_release_files() {
        let name = |kind, arch| linux_package_name("v0.9.0-beta.3", kind, arch);
        assert_eq!(
            name(LinuxInstall::Deb, "x86_64").as_deref(),
            Some("Wrecktangle-0.9.0-beta.3-amd64.deb")
        );
        assert_eq!(
            name(LinuxInstall::Deb, "aarch64").as_deref(),
            Some("Wrecktangle-0.9.0-beta.3-arm64.deb")
        );
        assert_eq!(
            name(LinuxInstall::Rpm, "aarch64").as_deref(),
            Some("Wrecktangle-0.9.0-beta.3-aarch64.rpm")
        );
        assert_eq!(
            name(LinuxInstall::AppImage, "x86_64").as_deref(),
            Some("Wrecktangle-0.9.0-beta.3-x86_64.AppImage")
        );
        assert_eq!(
            name(LinuxInstall::Tarball, "x86_64").as_deref(),
            Some("Wrecktangle-0.9.0-beta.3-x86_64-linux.tar.gz")
        );
        assert_eq!(name(LinuxInstall::Deb, "riscv64"), None);
    }

    #[test]
    fn a_linux_copy_downloads_its_own_package_or_opens_the_page() {
        let json = r#"{"tag_name":"v0.9.0-beta.3","html_url":"https://github.com/zolferfigueiredo/wrecktangle/releases/tag/v0.9.0-beta.3","assets":[
            {"name":"Wrecktangle-0.9.0-beta.3-x64-setup.exe","browser_download_url":"https://example.com/setup.exe"},
            {"name":"Wrecktangle-0.9.0-beta.3-amd64.deb","browser_download_url":"https://example.com/amd64.deb"}]}"#;
        let release = |wanted: Option<&str>| {
            release_from(serde_json::from_str(json).unwrap(), wanted)
                .unwrap()
                .url
        };
        assert_eq!(
            release(Some("Wrecktangle-0.9.0-beta.3-amd64.deb")),
            "https://example.com/amd64.deb"
        );
        // A release without that file, or a copy installed some other way:
        // the page.
        let page = "https://github.com/zolferfigueiredo/wrecktangle/releases/tag/v0.9.0-beta.3";
        assert_eq!(release(Some("Wrecktangle-0.9.0-beta.3-x86_64.rpm")), page);
        assert_eq!(release(None), page);
    }

    #[test]
    fn a_beta_turns_the_switch_on_and_later_versions_keep_it() {
        // Who never ran a beta isn't offered one.
        assert_eq!(remember_beta("0.12.0", None), None);
        assert_eq!(remember_beta("0.12.0-beta.1", None), Some(true));
        for set in [Some(true), Some(false)] {
            for version in ["0.12.0", "0.13.0-beta.1"] {
                assert_eq!(remember_beta(version, set), set);
            }
        }
    }

    #[test]
    fn only_versions_with_a_pre_release_part_are_betas() {
        assert!(is_pre_release("0.9.0-beta.1"));
        assert!(!is_pre_release("0.9.0"));
        assert!(!is_pre_release("nonsense"));
    }

    #[test]
    fn a_release_list_gives_the_newest_release_a_copy_may_see() {
        let list = release_list();
        let tag = |pre_releases| {
            parse_release_list(&list, pre_releases)
                .unwrap()
                .map(|release| release.tag)
        };
        // The draft beta.10 never counts.
        assert_eq!(tag(true).as_deref(), Some("v0.9.0-beta.2"));
        assert_eq!(tag(false).as_deref(), Some("v0.8.0"));
        assert_eq!(parse_release_list("[]", true), Ok(None));
        assert!(parse_release_list("{}", true).is_err());
    }

    #[test]
    fn only_copies_that_look_for_betas_hear_about_them() {
        let list = release_list();
        assert!(matches!(
            evaluate(200, &list, "0.9.0-beta.1", true, 1),
            State::Available { version, .. } if version == "0.9.0-beta.2"
        ));
        assert_eq!(
            evaluate(200, &list, "0.9.0-beta.2", true, 1),
            State::UpToDate { checked_at: 1 }
        );
        assert_eq!(
            evaluate(200, &list, "0.8.0", false, 1),
            State::UpToDate { checked_at: 1 }
        );
        // A release with "Check for beta releases" on, and a beta with it off.
        assert!(matches!(
            evaluate(200, &list, "0.8.0", true, 1),
            State::Available { version, .. } if version == "0.9.0-beta.2"
        ));
        assert_eq!(
            evaluate(200, &list, "0.9.0-beta.1", false, 1),
            State::UpToDate { checked_at: 1 }
        );
        assert_eq!(
            evaluate(200, "[]", "0.9.0-beta.1", true, 1),
            State::NoReleases
        );
    }

    #[test]
    fn an_update_shows_the_notes_since_the_version_it_was() {
        let json = r#"{"notes": [
            {"version": "0.9.0", "en": ["nine"]},
            {"version": "0.10.0", "en": ["ten"]},
            {"version": "0.11.0-beta.1", "en": ["beta"]},
            {"version": "0.11.0", "en": ["eleven"], "it": ["undici"]},
            {"version": "0.12.0", "en": ["later"]}
        ]}"#;
        for (from, to, want) in [
            ("0.9.0", "0.11.0", vec!["0.11.0", "0.10.0"]),
            // 0.10.0 and before never wrote down which version they were.
            ("", "0.11.0", vec!["0.11.0"]),
            ("0.10.0", "0.11.0-beta.1", vec!["0.11.0-beta.1"]),
            ("0.11.0", "0.11.0", vec!["0.11.0"]),
        ] {
            let got: Vec<String> = notes_of_update(json, from, to, "it")
                .into_iter()
                .map(|note| note.version)
                .collect();
            assert_eq!(got, want, "from {from:?} to {to}");
        }
        assert_eq!(
            notes_of_update(json, "0.10.0", "0.11.0", "it")[0].lines,
            ["undici"]
        );
    }

    #[test]
    fn only_a_newer_version_than_the_last_is_an_update() {
        assert!(was_updated("0.10.0", "0.11.0", false));
        assert!(was_updated("", "0.11.0", true));
        assert!(!was_updated("", "0.11.0", false), "a first start");
        assert!(!was_updated("0.11.0", "0.11.0", false), "a restart");
        assert!(!was_updated("0.12.0", "0.11.0", false), "an older version");
    }

    #[test]
    fn this_versions_notes_come_with_the_app_in_every_language() {
        for language in lang::LANGUAGES {
            let notes = notes_of_update(OWN_NOTES, "", current_version(), language.code);
            assert_eq!(notes.len(), 1, "{}", language.code);
            assert!(!notes[0].lines.is_empty() && !notes[0].date.is_empty());
        }
    }

    #[test]
    fn release_notes_are_the_versions_after_this_one() {
        let json = r#"{"version": "0.12.0", "notes": [
            {"version": "0.12.0", "date": "2027-01-10", "en": ["Twelve"], "fr": ["Douze"]},
            {"version": "0.11.0-beta.1", "en": ["Eleven beta"]},
            {"version": "0.11.0", "date": "2026-12-21", "en": ["Eleven"], "fr": ["Onze"]},
            {"version": "0.10.0", "en": ["Ten"]}]}"#;
        let note = |version: &str, date: &str, line: &str| ReleaseNote {
            version: version.to_string(),
            date: date.to_string(),
            lines: vec![line.to_string()],
        };
        assert_eq!(
            release_notes(json, "0.11.0-beta.1", "0.12.0", "fr"),
            [
                note("0.12.0", "2027-01-10", "Douze"),
                note("0.11.0", "2026-12-21", "Onze"),
            ]
        );
        // English when the language has none; nothing past the offered version.
        assert_eq!(
            release_notes(json, "0.10.0", "0.11.0", "de"),
            [
                note("0.11.0", "2026-12-21", "Eleven"),
                note("0.11.0-beta.1", "", "Eleven beta"),
            ]
        );
        // A latest.json from before the notes, or none fetched.
        assert!(release_notes(r#"{"version": "0.12.0"}"#, "0.10.0", "0.12.0", "en").is_empty());
        assert!(release_notes("", "0.10.0", "0.12.0", "en").is_empty());
    }

    #[test]
    fn evaluate_treats_404_as_no_releases_yet() {
        assert_eq!(
            evaluate(404, r#"{"message":"Not Found"}"#, "0.2.0", false, 1),
            State::NoReleases
        );
    }

    #[test]
    fn evaluate_turns_other_statuses_and_bad_bodies_into_failures() {
        assert!(
            matches!(evaluate(403, "", "0.2.0", false, 1), State::Failed(m) if m.contains("403"))
        );
        assert!(matches!(
            evaluate(500, "", "0.2.0", false, 1),
            State::Failed(_)
        ));
        assert!(matches!(
            evaluate(200, "oops", "0.2.0", false, 1),
            State::Failed(_)
        ));
        let odd_tag = r#"{"tag_name":"nightly","html_url":"https://github.com/x/releases"}"#;
        assert!(matches!(
            evaluate(200, odd_tag, "0.2.0", false, 1),
            State::Failed(_)
        ));
    }

    #[test]
    fn auto_check_is_due_after_its_interval_or_when_the_clock_went_back() {
        let last = 1_000_000;
        for (interval, secs) in [
            (CheckInterval::Hourly, 60 * 60),
            (CheckInterval::Daily, DAY_SECS),
            (CheckInterval::Weekly, 7 * DAY_SECS),
        ] {
            let interval = Some(interval);
            assert!(auto_check_due(interval, 0, 100 * DAY_SECS));
            assert!(!auto_check_due(interval, last, last + secs - 1));
            assert!(auto_check_due(interval, last, last + secs));
            assert!(auto_check_due(interval, 2 * last, last));
        }
        assert!(!auto_check_due(None, 0, 100 * DAY_SECS));
        assert!(!auto_check_due(None, 2 * last, last));
    }

    #[test]
    fn betas_check_daily_and_offer_hourly_which_stays_once_picked() {
        let (beta, last) = ("0.12.0-beta.3", "0.12.0");
        assert_eq!(CheckInterval::default_for(beta), CheckInterval::Daily);
        assert_eq!(CheckInterval::default_for(last), CheckInterval::Weekly);
        let hourly = Some(CheckInterval::Hourly);
        assert!(offers(hourly, beta, false) && !offers(hourly, last, false));
        assert!(offers(hourly, last, true));
        assert!(offers(None, last, false) && offers(Some(CheckInterval::Daily), last, false));
    }

    #[test]
    fn check_interval_codes_round_trip() {
        for interval in [
            CheckInterval::Hourly,
            CheckInterval::Daily,
            CheckInterval::Weekly,
        ] {
            assert_eq!(CheckInterval::from_code(interval.code()), Some(interval));
        }
        assert_eq!(CheckInterval::from_code("never"), None);
    }

    #[test]
    fn status_line_covers_every_state() {
        let version = current_version();
        assert_eq!(status_line(&State::Idle), format!("Version {version}"));
        assert_eq!(status_line(&State::Checking), "Checking\u{2026}");
        assert_eq!(
            status_line(&State::UpToDate { checked_at: 5 }),
            format!("Version {version} \u{b7} Up to date")
        );
        assert_eq!(
            status_line(&State::Available {
                version: "9.9.9".to_string(),
                url: "https://example.com".to_string(),
                sums_url: None,
                error: None,
            }),
            "Version 9.9.9 is available"
        );
        assert_eq!(
            status_line(&State::Available {
                version: "9.9.9".to_string(),
                url: "https://example.com".to_string(),
                sums_url: None,
                error: Some(BAD_CHECKSUM.to_string()),
            }),
            "Couldn't update to 9.9.9: the download was damaged"
        );
        assert_eq!(
            status_line(&State::Downloading {
                version: "9.9.9".to_string()
            }),
            "Downloading version 9.9.9\u{2026}"
        );
        assert_eq!(
            status_line(&State::Installing {
                version: "9.9.9".to_string()
            }),
            "Installing version 9.9.9\u{2026}"
        );
        assert_eq!(status_line(&State::NoReleases), "No releases published yet");
        assert_eq!(
            status_line(&State::Failed("could not connect".to_string())),
            "Update check failed: could not connect"
        );
    }

    #[test]
    fn status_detail_leaves_out_the_current_version() {
        assert_eq!(status_detail(&State::Idle), "");
        assert_eq!(
            status_detail(&State::UpToDate { checked_at: 5 }),
            "Up to date"
        );
        assert_eq!(status_detail(&State::Checking), "Checking\u{2026}");
        assert_eq!(
            status_detail(&State::NoReleases),
            "No releases published yet"
        );
    }

    #[test]
    fn urls_parse_into_host_port_and_path() {
        assert_eq!(
            parse_url(DEFAULT_URL, false),
            Some(Url {
                secure: true,
                host: "api.github.com".to_string(),
                port: 443,
                path: "/repos/zolferfigueiredo/wrecktangle/releases/latest".to_string(),
            })
        );
        assert_eq!(
            parse_url("http://localhost:8000/releases/latest?x=1#frag", true),
            Some(Url {
                secure: false,
                host: "localhost".to_string(),
                port: 8000,
                path: "/releases/latest?x=1".to_string(),
            })
        );
        assert_eq!(parse_url("http://127.0.0.1", true).unwrap().path, "/");
        assert_eq!(parse_url("http://127.0.0.1", true).unwrap().port, 80);
        assert_eq!(parse_url("https://h?q=1", false).unwrap().path, "/?q=1");
    }

    #[test]
    fn plain_http_needs_the_override_flag() {
        assert_eq!(parse_url("http://localhost:8000/x", false), None);
        assert!(parse_url("http://localhost:8000/x", true).is_some());
        assert!(parse_url("https://localhost:8443/x", false).is_some());
    }

    #[test]
    fn malformed_urls_are_rejected() {
        for bad in [
            "",
            "ftp://example.com/x",
            "file:///c:/x",
            "https://",
            "https:///path",
            "https://user@example.com/x",
            "https://example.com:0/x",
            "https://example.com:notaport/x",
            "https://[::1]/x",
            "api.github.com/x",
        ] {
            assert_eq!(parse_url(bad, true), None, "{bad}");
        }
    }

    #[test]
    fn only_web_links_are_openable() {
        assert!(is_openable_url("https://github.com/x/releases"));
        assert!(is_openable_url("http://localhost:8000/wrecktangle.exe"));
        assert!(!is_openable_url("file:///c:/windows/system32/calc.exe"));
        assert!(!is_openable_url("c:\\windows\\system32\\calc.exe"));
        assert!(!is_openable_url("ms-settings:"));
    }

    #[cfg(windows)]
    fn serve_once(status_line: &str, body: &'static str) -> (u16, std::thread::JoinHandle<String>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let status_line = status_line.to_string();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buf = [0u8; 1024];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = stream.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buf[..n]);
            }
            let response = format!(
                "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
            String::from_utf8_lossy(&request).into_owned()
        });
        (port, server)
    }

    #[cfg(windows)]
    #[test]
    fn fetch_sends_the_github_headers_and_returns_status_and_body() {
        let (port, server) = serve_once("200 OK", RELEASE_JSON);
        let url = parse_url(
            &format!("http://127.0.0.1:{port}/repos/x/y/releases/latest"),
            true,
        )
        .unwrap();
        let (status, body) = fetch(&url, "Wrecktangle/test").unwrap();
        let request = server.join().unwrap().to_ascii_lowercase();
        assert_eq!(status, 200);
        assert_eq!(body, RELEASE_JSON);
        assert!(request.starts_with("get /repos/x/y/releases/latest http/1.1"));
        assert!(request.contains("user-agent: wrecktangle/test"));
        assert!(request.contains("accept: application/vnd.github+json"));
        assert_eq!(
            evaluate(status, &body, "0.2.0", false, 1),
            State::Available {
                version: "0.3.0".to_string(),
                url: expected_installer(),
                sums_url: Some(SUMS_URL.to_string()),
                error: None,
            }
        );
    }

    #[cfg(windows)]
    #[test]
    fn fetch_returns_a_404_as_a_status_not_an_error() {
        let (port, server) = serve_once("404 Not Found", r#"{"message":"Not Found"}"#);
        let url = parse_url(&format!("http://127.0.0.1:{port}/x"), true).unwrap();
        let (status, body) = fetch(&url, "Wrecktangle/test").unwrap();
        server.join().unwrap();
        assert_eq!(
            evaluate(status, &body, "0.2.0", false, 1),
            State::NoReleases
        );
    }

    #[cfg(windows)]
    #[test]
    fn fetch_reports_an_unreachable_server_as_an_error() {
        let port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        let url = parse_url(&format!("http://127.0.0.1:{port}/x"), true).unwrap();
        assert_eq!(
            fetch(&url, "Wrecktangle/test"),
            Err("could not connect".to_string())
        );
    }
}
