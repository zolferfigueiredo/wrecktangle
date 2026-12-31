# Wrecktangle

A Rectangle-style keyboard window manager for Windows and Linux (X11), in
Rust.

## Build and test

- Format: `cargo fmt`
- Lint: `cargo clippy --all-targets -- -D warnings`
- Test: `cargo test`
- Build: `cargo build --release`
- Linux: `./run.sh` builds and (re)starts it; `scripts/install-linux.sh`
  installs it into `~/.local`.

## Invariants

- All window geometry uses the visible DWM frame
  (`DWMWA_EXTENDED_FRAME_BOUNDS`) minus the border Windows 11 draws inside it
  (`DWMWA_VISIBLE_FRAME_BORDER_THICKNESS`), so that border lands outside the
  tile. Never `GetWindowRect`'s raw rect, which includes the invisible resize
  border.
- A `thread_local` `RefCell` must never be borrowed across a Win32 call that
  can re-enter a window procedure: `SetWindowPos`, `ShowWindow`,
  `SendMessage` to a control, `MessageBoxW`, `TrackPopupMenu`,
  `DestroyWindow`, `RegisterHotKey`/`UnregisterHotKey`, and the Task
  Scheduler COM calls in `src/startup.rs` (out-of-process calls from an STA
  pump messages). Copy the data out, drop the borrow, then make the call.
- No em or en dashes anywhere in `src/*.rs` (enforced by the pre-commit
  hook).
- The takeover keyboard hook (`src/takeover.rs`) runs on the UI thread, so it
  must stay fast and must not touch `app.rs`'s `STATE`: it keeps its own
  `thread_local` state and only posts a message to the main window.
- Pure modules (`config`, `lang`, `layout`, `owners`, `shortcut`,
  `startup`, `takeover`, `theme`, `ui`, `update`, `usage`) are declared
  unconditionally in `main.rs`, with Win32 code behind `#[cfg(windows)]` and Linux code behind
  `#[cfg(target_os = "linux")]` (or `not(windows)`) inside them, because CI
  runs `cargo test` on Linux without the `windows` crate. `xfce` is pure too,
  declared for `any(not(windows), test)`. A pure item only one system uses
  needs such a `cfg`, or Clippy fails the other system's build on dead code.
- The Settings window keeps its layout and painting in `ui::view`, what the
  pointer and keys do in `ui::session`, and the model's rows in `ui::model`
  (all pure, tested on Linux). `settings/window.rs` and `settings/gfx.rs`
  (Win32, Direct2D) and `linux/settings/window.rs` and
  `linux/settings/gfx.rs` (X11, tiny-skia, cosmic-text) only translate
  events and draw the operations.
- The update window (`window::Kind::Update`) is drawn by the same code from
  `Model::update_screen` (`ui::view::update_window`): it asks before an
  update, shows its progress, and lists what an update brought. Its layout,
  texts and rules match WeeJ's update window and the macOS apps' one, so
  change them together. Only a check the app makes on its own installs
  without asking; after an update the window waits for a click on the
  notification. `Config::last_version` (`update::note_version`) tells an
  update from a restart.
- The Linux build lives in `src/linux/` and answers to the same module names
  as the Windows one (`crate::app` is `linux::app` there), so shared code
  such as `update` calls the same functions on both.
- On X11 the visible frame is the client window plus `_NET_FRAME_EXTENTS`
  (the window manager's decorations) minus `_GTK_FRAME_EXTENTS` (a CSD
  window's invisible shadow), as `linux/window_ops.rs` `visible_from` does.
  Never tile the client rect alone.
- Adding the tray icon can fail while Explorer is still starting, and
  `TaskbarCreated` comes only once. `add_tray_icon` in `src/app.rs` therefore
  tries again on a timer until `tray::add` works; don't treat one failure as
  final.
- The name and publisher Windows shows for the exe ("Wrecktangle" and
  "zolfer.com" in Startup apps) are the version resource that `build.rs`
  writes. Keep its texts like WeeJ's (`winres/winres.json` there).
- A second start opens Settings in the running copy, except one that Windows
  makes at sign-in from a shortcut in a Startup folder
  (`startup::from_startup_folder`).
- The Rotate actions count clockwise turns of the monitor itself, which is
  what both `DMDO_90` and RandR's `ROTATE_90` mean, so degrees map one to one.
  On Windows the change runs on its own thread (`rotate_screen` in
  `src/window_ops.rs`), because it can take seconds and the UI thread also
  serves the keyboard hook. On Linux `linux/rotate.rs` moves the screens
  beside the turned one itself (`layout::make_room`), which Windows does on
  its own.
- On Linux only the main thread reads X events or touches app state. Other
  threads (tray, notifications, update check, timer, signals) post a
  ClientMessage with `x11::post`. The desktop theme watchers in
  `linux/desktop.rs` read their own X connection and the session bus, and
  reach an open Settings window with `settings::desktop_changed`. A process that messages a running copy
  (a second start, `--quit`) makes a round trip before it exits, or the X
  server can drop the message.
- The Xfce takeover (`linux/app.rs` `register_all`, `linux/xfconf.rs`)
  records each Xfce binding it removes in
  `~/.config/wrecktangle/xfce-takeover.json` before grabbing the chord, and
  puts it back on quit, SIGTERM/SIGHUP/SIGINT, X connection loss, the next
  start, and in `scripts/uninstall-linux.sh` (`--restore-xfce-shortcuts`).
  Ungrab before restoring, or Xfce can't grab the key back.
- `config.json` writes the Win key as "Win" on every system; only display
  text uses `shortcut::WIN_LABEL` ("Super" on Linux) through
  `shortcut::display` and `key_caps`.
- Owner lookups (`src/owners.rs`) read hotkey fields only. Never read, log or
  store other keys from those files (Twinkle Tray `udpKey`, tokens in the
  Claude config).
- The app was called Wectangle before. That name stays on purpose in the
  migration code only: `LEGACY_DIR` (`config.rs`), `LEGACY_VALUE_NAME`
  (`startup.rs`) and `close_legacy_instance` (`main.rs`). Don't rename them.
- `assets/wrecktangle.ico`, `assets/wrecktangle-256.png`, the Linux window
  icons `assets/wrecktangle-32.png` to `-64.png` and the Linux tray icons
  `assets/wrecktangle-tray-white-16.png` to `-tray-black-64.png` are
  generated: edit `assets/wrecktangle.svg` (40 px and up) or
  `assets/wrecktangle-16.svg` to `-32.svg` (pixel-snapped small sizes) for
  the logo, or `assets/wrecktangle-tray.svg` and `-tray-16.svg` to
  `-tray-32.svg` for the one-color tray icon (drawn black; the white one is
  made from it), then run `cargo run --example make_icon`. A design change
  belongs in all five SVGs of its set.
- The Theme setting (`theme::Theme`) picks the mode through
  `theme::current_mode`. Its System choice on Linux, and the accent there
  when Wrecktangle colors are off, come from `linux/desktop.rs`: the
  portal's `org.freedesktop.appearance` `color-scheme` and `accent-color`
  first, then the GTK theme named in XSETTINGS (`Net/ThemeName` containing
  "dark") and its gtk.css selection color.

## Developer overrides

- `WRECKTANGLE_THEME=light|dark` forces the Settings and menu theme, and
  the Linux tray icon's, over the Theme setting.
- `WRECKTANGLE_UPDATE_URL` replaces the GitHub releases API URL for the update
  check; plain `http://` is accepted only through it. Use it with a local
  server. A second `wrecktangle.exe` does not start: it only opens Settings in
  the running instance, so quit that one before trying a new build.

## Releasing

`scripts\release.bat <version>` (`scripts/release.ps1`) opens the bump pull request
into `dev`: `version` in `Cargo.toml`, `Cargo.lock`, and the README's release
badge and download links (CI checks they all match). Merging `dev` into `main`
then releases it: a push to `main` that changes `Cargo.toml` starts the Release
workflow, which publishes a version with no release yet and tags the merged
commit. `scripts\release.bat` with no version is the by-hand way, for after a
failed release: it checks CI on `main`, then starts that workflow there. Either way
the Release workflow publishes `Wrecktangle-<version>-<arch>-setup.exe` and
`Wrecktangle-<version>-<arch>.zip` for `x64` (64-bit) and `x86` (32-bit),
plus `SHA256SUMS` and `latest.json`. Every version needs
`release-notes/<version>.json` (CI, the Release workflow and `release.ps1`
check it): `latest.json` carries all of them, and the update check
reads the new release's `latest.json` (`update::release_notes`) to list
what's new in the update window. `build.rs` also puts every
`release-notes/*.json` in the app, which shows them after an update
(`update::notes_since_update`). The release text is
the English lines. There are no unversioned copies. The
update check looks for the installer named after the release's tag and the
running build's architecture (`installer_name` and `ARCH` in
`src/update.rs`), so keep those names and the workflow in sync. The 32-bit
build differs in places (some Win32 structs are packed, so their fields
can't be borrowed); CI runs Clippy for it. The installer is
`installer/wrecktangle.iss`; its Run value name must match `src/startup.rs`.
It has no `AppMutex`: its `[Code]` quits a running copy itself (`WM_CLOSE` to
`WINDOW_CLASS_NAME` from `src/app.rs`, then waits on the mutex from
`src/main.rs`), so those names must match too.

The `linux` job builds the Linux files on `ubuntu-22.04` (x86_64) and
`ubuntu-22.04-arm` (aarch64), from the tree `packaging/linux/stage.sh` lays
out: `.deb` and `.rpm` with nfpm (`packaging/linux/nfpm.yaml`), the
AppImage with appimagetool, and the `.tar.gz` with `install.sh` and
`uninstall.sh`. nfpm, appimagetool and the AppImage runtime are pinned
releases checked against their SHA-256 in the workflow. The publish job
makes `SHA256SUMS` over every file. On Linux the update downloads the
release's file of the kind this copy came from (`update::linux_install_kind`:
`APPIMAGE` set, `/usr/bin` with or without dpkg knowing the package, or
`~/.local/bin`) for its architecture (`linux_package_name`, named like the
workflow's files), and opens the release page for any other copy. An
AppImage's launch at startup names the AppImage file (`APPIMAGE`), not its
temporary mount. A package can't change the user's own autostart entry, so
an installed copy (any `linux_install_kind`) takes it over when it starts,
even as a second start (`startup::adopt_autostart`); a development build
never does.

A version with a pre-release part (`0.9.0-beta.1`) is a beta. The Release
workflow publishes it from `dev` as a GitHub pre-release, which
`/releases/latest` never returns. With "Check for beta releases" on,
`update::endpoint` asks for the whole `/releases` list (`RELEASES_URL`) and
`parse_release_list` picks the newest. The switch (`Config::check_betas`) is
off until someone turns it on or a beta runs (`update::remember_beta`), and
nothing removes it afterwards. The README keeps its badge and links on the latest release
while a beta is out; CI and `release.ps1` skip the README check for one.

Installed copies update themselves (`update::install`): the app downloads the
release's installer, checks it against the release's `SHA256SUMS`, and runs
it with `/VERYSILENT`. The installer closes the app and starts the new version
with `--updated`. A portable or dev copy (not in the installer's
`InstallLocation`) only opens the download in the browser.

Launch at startup is a per-user Task Scheduler logon task, because Explorer
starts Run-key apps late and one at a time. The installer's checkbox still
writes the Run value, and the app moves it to the task on launch
(`migrate_run_value`). The task's name (`task_name` in `src/startup.rs`) must
match the installer's `[UninstallRun]` entry, which deletes it.
