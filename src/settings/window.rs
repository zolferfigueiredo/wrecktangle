//! The Settings window and the update window: top-level Win32 windows drawn
//! with Direct2D.
//! Input handlers borrow the window state only to work out what happened,
//! and run the resulting `Command` (or any Win32 call that can re-enter this
//! window procedure) after the borrow is dropped.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use windows::Win32::Foundation::{
    COLORREF, D2DERR_RECREATE_TARGET, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreateSolidBrush, DeleteObject, EndPaint, FillRect,
    GetMonitorInfoW, HDC, HMONITOR, InvalidateRect, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromPoint, MonitorFromWindow, PAINTSTRUCT,
    ScreenToClient,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{LIM_LARGE, LIM_SMALL, LoadIconMetric, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CS_HREDRAW, CS_VREDRAW, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyMenu, DestroyWindow, GetClassInfoExW, GetClientRect, GetCursorPos, GetWindowRect,
    HTCLIENT, HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, IDC_HAND, IsIconic, IsWindowVisible,
    KillTimer, LoadCursorW, MF_CHECKED, MF_STRING, MINMAXINFO, RegisterClassExW, SC_KEYMENU,
    SPI_GETWHEELSCROLLLINES, SW_RESTORE, SW_SHOW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetCursor, SetForegroundWindow,
    SetTimer, SetWindowPos, SetWindowTextW, ShowWindow, SystemParametersInfoW, TPM_LEFTALIGN,
    TPM_RETURNCMD, TPM_TOPALIGN, TPM_VERTICAL, TPMPARAMS, TrackPopupMenuEx, WA_INACTIVE,
    WHEEL_DELTA, WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_CAPTURECHANGED, WM_CLOSE,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SETCURSOR,
    WM_SETTINGCHANGE, WM_SIZE, WM_SYSCOMMAND, WM_TIMER, WNDCLASSEXW, WS_CAPTION,
    WS_OVERLAPPEDWINDOW, WS_SYSMENU,
};
use windows::core::{Error, PCWSTR, Result, w};

use super::gfx::{Gfx, Text};
use crate::lang;
use crate::theme::{self, Mode, Theme};
use crate::ui::Snap;
use crate::ui::palette::{Accent, Rgba, palette};
use crate::ui::session::{Key, Session};
use crate::ui::view::{Model, Page, Target, UpdateScreen, UpdateStep};

const CLIENT_W: f32 = 640.0;
// Fits the Shortcuts page with a note under every row in every language
// (987 DIPs at most, when the intro wraps), so it opens without scrolling
// where the screen is tall enough.
const CLIENT_H: f32 = 990.0;
const MIN_W: f32 = 480.0;
const MIN_H: f32 = 320.0;
/// The update window is as tall as what it shows, as WeeJ's is.
const UPDATE_W: f32 = 480.0;
const PROGRESS_TIMER: usize = 1;
const PROGRESS_FRAME_MS: u32 = 33;
const PROGRESS_ROUND_SECS: f32 = 1.4;
/// SystemParametersInfo's "scroll one page per notch" value.
const WHEEL_PAGESCROLL: u32 = u32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Settings,
    /// Asks before an update and shows what's new, see `UpdateScreen`.
    Update,
}

impl Kind {
    const ALL: [Kind; 2] = [Kind::Settings, Kind::Update];

    fn class_name(self) -> PCWSTR {
        match self {
            Kind::Settings => w!("WrecktangleSettingsWindow"),
            Kind::Update => w!("WrecktangleUpdateWindow"),
        }
    }

    fn style(self) -> WINDOW_STYLE {
        match self {
            Kind::Settings => WS_OVERLAPPEDWINDOW,
            Kind::Update => WS_CAPTION | WS_SYSMENU,
        }
    }

    fn title(self) -> String {
        match self {
            Kind::Settings => lang::t("window.title"),
            Kind::Update => "Wrecktangle".to_string(),
        }
    }
}

struct Window {
    hwnd: HWND,
    gfx: Gfx,
    session: Session<Text>,
    mode: Mode,
    accent: Option<Accent>,
    tracking: bool,
    /// When the progress bar started moving.
    progress_since: Option<Instant>,
}

thread_local! {
    static WINDOWS: [RefCell<Option<Window>>; 2] =
        const { [RefCell::new(None), RefCell::new(None)] };
    static HANDLES: [Cell<Option<HWND>>; 2] = const { [Cell::new(None), Cell::new(None)] };
    static BACKGROUND: Cell<COLORREF> = const { Cell::new(COLORREF(0)) };
}

fn handle(kind: Kind) -> Option<HWND> {
    HANDLES.with(|handles| handles[kind as usize].get())
}

/// Runs `f` on the window state, then schedules a repaint if the session
/// changed what shows. Re-entering while it is borrowed is a bug (see
/// CLAUDE.md); it is skipped rather than aborting the process.
fn with<R>(kind: Kind, f: impl FnOnce(&mut Window) -> R) -> Option<R> {
    WINDOWS.with(|windows| {
        let Ok(mut state) = windows[kind as usize].try_borrow_mut() else {
            debug_assert!(false, "{kind:?} window state borrowed re-entrantly");
            return None;
        };
        let window = state.as_mut()?;
        let result = f(window);
        if window.session.take_dirty() {
            window.invalidate();
        }
        Some(result)
    })
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn dpi(hwnd: HWND) -> u32 {
    match unsafe { GetDpiForWindow(hwnd) } {
        0 => 96,
        dpi => dpi,
    }
}

fn colorref(c: Rgba) -> COLORREF {
    COLORREF(u32::from(c.r) | (u32::from(c.g) << 8) | (u32::from(c.b) << 16))
}

/// The outer size of a window whose client area is `w` x `h` DIPs.
fn frame_size(kind: Kind, w: f32, h: f32, dpi: u32) -> (i32, i32) {
    let scale = dpi as f32 / 96.0;
    // Never a pixel short, which would make the update window scroll.
    let to_px = |v: f32| (v * scale - 0.01).ceil() as i32;
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: to_px(w),
        bottom: to_px(h),
    };
    let _ = unsafe {
        AdjustWindowRectExForDpi(
            &mut rect,
            kind.style(),
            false,
            WINDOW_EX_STYLE::default(),
            dpi,
        )
    };
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn work_area(monitor: HMONITOR) -> RECT {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        info.rcWork
    } else {
        RECT {
            left: 0,
            top: 0,
            right: 1280,
            bottom: 800,
        }
    }
}

/// The work area and the DPI of the monitor under the cursor, which is where
/// the tray icon was just clicked.
fn monitor_under_cursor() -> (RECT, u32) {
    unsafe {
        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        let (mut dpi_x, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        (work_area(monitor), dpi_x)
    }
}

/// The client size a window opens with, in DIPs.
fn client_size(kind: Kind, session: &Session<Text>, gfx: &mut Gfx, dpi: u32) -> (f32, f32) {
    match kind {
        Kind::Settings => (CLIENT_W, CLIENT_H),
        Kind::Update => {
            let snap = Snap::new(dpi as f32 / 96.0);
            (UPDATE_W, session.natural_height(gfx, UPDATE_W, snap))
        }
    }
}

/// Centered on `work`; returns x, y, width and height.
fn centered(kind: Kind, client: (f32, f32), work: RECT, dpi: u32) -> (i32, i32, i32, i32) {
    let (w, h) = frame_size(kind, client.0, client.1, dpi);
    let work_w = work.right - work.left;
    let work_h = work.bottom - work.top;
    let (w, h) = (w.min(work_w), h.min(work_h));
    (
        work.left + (work_w - w) / 2,
        work.top + (work_h - h) / 2,
        w,
        h,
    )
}

pub fn exists(kind: Kind) -> bool {
    handle(kind).is_some()
}

/// Registered on the first open only: a window is built on every open, and
/// loading the class icons again would leak them.
fn register_class(kind: Kind) -> Result<()> {
    unsafe {
        let hinstance = GetModuleHandleW(None)?;
        let mut registered = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            ..Default::default()
        };
        if GetClassInfoExW(Some(hinstance.into()), kind.class_name(), &mut registered).is_ok() {
            return Ok(());
        }
        // MAKEINTRESOURCEW(1): the pointer value itself is resource id 1
        // (assets/wrecktangle.rc), not a real memory address.
        #[allow(clippy::manual_dangling_ptr)]
        let icon = PCWSTR(1usize as *const u16);
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(match kind {
                Kind::Settings => settings_proc,
                Kind::Update => update_proc,
            }),
            hInstance: hinstance.into(),
            hIcon: LoadIconMetric(Some(hinstance.into()), icon, LIM_LARGE).unwrap_or_default(),
            hIconSm: LoadIconMetric(Some(hinstance.into()), icon, LIM_SMALL).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: kind.class_name(),
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(Error::from_thread());
        }
        Ok(())
    }
}

/// Builds the Settings window, not shown yet.
pub fn create() -> Result<()> {
    create_window(Kind::Settings, Session::default())
}

fn create_window(kind: Kind, session: Session<Text>) -> Result<()> {
    register_class(kind)?;
    let (work, monitor_dpi) = monitor_under_cursor();
    let mode = theme::current_mode(crate::app::current_config().theme);
    let accent = theme::system_accent();
    BACKGROUND.with(|bg| bg.set(colorref(palette(mode, false, None).background)));
    let mut gfx = Gfx::new(monitor_dpi)?;
    let client = client_size(kind, &session, &mut gfx, monitor_dpi);
    let (x, y, w, h) = centered(kind, client, work, monitor_dpi);
    let title = wide(&kind.title());
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            kind.class_name(),
            PCWSTR(title.as_ptr()),
            kind.style(),
            x,
            y,
            w,
            h,
            None,
            None,
            Some(GetModuleHandleW(None)?.into()),
            None,
        )?
    };
    let mut window = Window {
        hwnd,
        gfx,
        session,
        mode,
        accent,
        tracking: false,
        progress_since: None,
    };
    window.gfx.set_dpi(dpi(hwnd));
    WINDOWS.with(|windows| *windows[kind as usize].borrow_mut() = Some(window));
    HANDLES.with(|handles| handles[kind as usize].set(Some(hwnd)));
    theme::apply_title_bar(hwnd, mode == Mode::Dark);
    Ok(())
}

/// Puts `screen` in the update window, which is built, not shown yet, when
/// there is none. `installable` is whether its button installs the update.
pub fn set_update_screen(screen: UpdateScreen, installable: bool) -> Result<()> {
    let colors = crate::app::current_config().wrecktangle_colors;
    let installing = screen.step == UpdateStep::Installing;
    let fill = |session: &mut Session<Text>| {
        session.model.update_installable = installable;
        session.model.wrecktangle_colors = colors;
        session.set_update_screen(screen);
    };
    if exists(Kind::Update) {
        with(Kind::Update, |w| fill(&mut w.session));
        fit_update();
    } else {
        let mut session = Session::default();
        fill(&mut session);
        create_window(Kind::Update, session)?;
    }
    let Some(hwnd) = handle(Kind::Update) else {
        return Ok(());
    };
    let started = with(Kind::Update, |w| {
        let started = w.progress_since.is_some();
        if started != installing {
            w.progress_since = installing.then(Instant::now);
        }
        started
    })
    .unwrap_or(false);
    unsafe {
        if installing && !started {
            SetTimer(Some(hwnd), PROGRESS_TIMER, PROGRESS_FRAME_MS, None);
        } else if started && !installing {
            let _ = KillTimer(Some(hwnd), PROGRESS_TIMER);
        }
    }
    Ok(())
}

/// Which of its screens the update window shows, if it is open.
pub fn update_step() -> Option<UpdateStep> {
    with(Kind::Update, |w| w.session.update_step())?
}

/// Makes the update window as tall as what it shows, where it is.
fn fit_update() {
    let Some(hwnd) = handle(Kind::Update) else {
        return;
    };
    let dpi = dpi(hwnd);
    let Some(client) = with(Kind::Update, |w| {
        client_size(Kind::Update, &w.session, &mut w.gfx, dpi)
    }) else {
        return;
    };
    unsafe {
        let work = work_area(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST));
        let (_, _, w, h) = centered(Kind::Update, client, work, dpi);
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err()
            || (rect.right - rect.left, rect.bottom - rect.top) == (w, h)
        {
            return;
        }
        let y = rect.top.min(work.bottom - h).max(work.top);
        let _ = SetWindowPos(
            hwnd,
            None,
            rect.left,
            y,
            w,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

pub fn close(kind: Kind) {
    if let Some(hwnd) = handle(kind) {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

pub fn is_visible() -> bool {
    handle(Kind::Settings).is_some_and(|hwnd| unsafe { IsWindowVisible(hwnd) }.as_bool())
}

/// Quiet, it opens above the other windows and leaves the keyboard where it
/// is. Windows opens the window of an app in the background behind the one in
/// use, unless it is topmost for a moment.
pub fn show(kind: Kind, quiet: bool) {
    let Some(hwnd) = handle(kind) else { return };
    retheme_window(kind, hwnd);
    unsafe {
        if MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL).is_invalid() {
            let (work, dpi) = monitor_under_cursor();
            if let Some(client) = with(kind, |w| client_size(kind, &w.session, &mut w.gfx, dpi)) {
                let (x, y, w, h) = centered(kind, client, work, dpi);
                let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        if quiet {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            for after in [HWND_TOPMOST, HWND_NOTOPMOST] {
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
                let _ = SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, flags);
            }
            return;
        }
        let command = if IsIconic(hwnd).as_bool() {
            SW_RESTORE
        } else {
            SW_SHOW
        };
        let _ = ShowWindow(hwnd, command);
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Changes what Settings shows; it repaints on its own.
pub fn update(change: impl FnOnce(&mut Model)) {
    with(Kind::Settings, |w| w.session.update(change));
}

/// Wrecktangle colors was switched, for every open window.
pub fn set_colors(on: bool) {
    for kind in Kind::ALL {
        with(kind, |w| {
            w.session.update(|model| model.wrecktangle_colors = on);
        });
    }
}

/// Switches the page; false if it was already showing.
pub fn set_page(page: Page) -> bool {
    with(Kind::Settings, |w| w.session.set_page(page)).unwrap_or(false)
}

pub fn language_changed() {
    for kind in Kind::ALL {
        with(kind, |w| {
            w.gfx.language_changed();
            w.session.relayout();
        });
        if let Some(hwnd) = handle(kind) {
            let title = wide(&kind.title());
            unsafe {
                let _ = SetWindowTextW(hwnd, PCWSTR(title.as_ptr()));
            }
        }
    }
}

/// Shows the languages as a menu under the language box and returns the
/// chosen index.
pub fn pick_language(current: usize) -> Option<usize> {
    let names: Vec<&str> = lang::LANGUAGES.iter().map(|l| l.name).collect();
    pick(Target::Language, &names, current)
}

/// Shows System, Light and Dark as a menu under the theme box and returns
/// the chosen index into `Theme::ALL`.
pub fn pick_theme(current: Theme) -> Option<usize> {
    let names: Vec<String> = Theme::ALL
        .iter()
        .map(|theme| lang::t(theme.label_key()))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    pick(Target::Theme, &names, current.index())
}

/// A menu of `names` under a box, with `current` checked; the chosen index.
fn pick(target: Target, names: &[&str], current: usize) -> Option<usize> {
    let hwnd = handle(Kind::Settings)?;
    let (rect, scale) = with(Kind::Settings, |w| {
        w.ensure_layout();
        let rect = w.session.window_rect(target)?;
        Some((rect, w.session.snap().scale))
    })??;
    let to_px = |v: f32| (v * scale).round() as i32;
    let mut top_left = POINT {
        x: to_px(rect.x),
        y: to_px(rect.y),
    };
    let mut bottom_right = POINT {
        x: to_px(rect.right()),
        y: to_px(rect.bottom()),
    };
    unsafe {
        let _ = ClientToScreen(hwnd, &mut top_left);
        let _ = ClientToScreen(hwnd, &mut bottom_right);
        let menu = CreatePopupMenu().ok()?;
        for (index, name) in names.iter().enumerate() {
            let name = wide(name);
            let flags = if index == current {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING
            };
            let _ = AppendMenuW(menu, flags, index + 1, PCWSTR(name.as_ptr()));
        }
        // rcExclude keeps the menu off the box, flipping it above when there
        // is no room below.
        let params = TPMPARAMS {
            cbSize: std::mem::size_of::<TPMPARAMS>() as u32,
            rcExclude: RECT {
                left: top_left.x,
                top: top_left.y,
                right: bottom_right.x,
                bottom: bottom_right.y,
            },
        };
        let chosen = TrackPopupMenuEx(
            menu,
            (TPM_RETURNCMD | TPM_LEFTALIGN | TPM_TOPALIGN | TPM_VERTICAL).0,
            top_left.x,
            bottom_right.y,
            hwnd,
            Some(&params),
        );
        let _ = DestroyMenu(menu);
        usize::try_from(chosen.0).ok()?.checked_sub(1)
    }
}

impl Window {
    fn snap(&self) -> Snap {
        Snap::new(dpi(self.hwnd) as f32 / 96.0)
    }

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn ensure_layout(&mut self) {
        let snap = self.snap();
        let mut client = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut client) };
        let width = (client.right - client.left) as f32 / snap.scale;
        let height = (client.bottom - client.top) as f32 / snap.scale;
        self.session
            .ensure_layout(&mut self.gfx, width, height, snap);
    }

    /// Draws a frame; true if the device was lost and it must be redrawn.
    fn paint(&mut self) -> bool {
        self.ensure_layout();
        let palette = palette(
            self.mode,
            self.session.model.wrecktangle_colors,
            self.accent,
        );
        let Some(ops) = self.session.paint(&palette) else {
            return false;
        };
        matches!(self.gfx.draw(self.hwnd, &ops), Err(e) if e.code() == D2DERR_RECREATE_TARGET)
    }
}

/// Takes the light or dark mode and the accent again, after the Theme
/// setting changed.
pub fn retheme() {
    for kind in Kind::ALL {
        if let Some(hwnd) = handle(kind) {
            retheme_window(kind, hwnd);
        }
    }
}

// Also when the accent color changes, which Windows announces the same way.
fn retheme_window(kind: Kind, hwnd: HWND) {
    let mode = theme::current_mode(crate::app::current_config().theme);
    // Read before borrowing the window state, since it calls into Windows.
    let accent = theme::system_accent();
    BACKGROUND.with(|bg| bg.set(colorref(palette(mode, false, None).background)));
    with(kind, |w| {
        w.mode = mode;
        w.accent = accent;
        w.session.invalidate();
    });
    theme::apply_title_bar(hwnd, mode == Mode::Dark);
}

fn mouse_point(hwnd: HWND, lparam: LPARAM) -> (f32, f32) {
    let scale = dpi(hwnd) as f32 / 96.0;
    let x = (lparam.0 & 0xFFFF) as u16 as i16;
    let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16;
    (f32::from(x) / scale, f32::from(y) / scale)
}

fn mouse_move(kind: Kind, hwnd: HWND, x: f32, y: f32) {
    let start_tracking = with(kind, |w| {
        w.ensure_layout();
        w.session.mouse_move(x, y);
        !std::mem::replace(&mut w.tracking, true)
    })
    .unwrap_or(false);
    if start_tracking {
        let mut track = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        unsafe {
            let _ = TrackMouseEvent(&mut track);
        }
    }
}

fn mouse_down(kind: Kind, hwnd: HWND, x: f32, y: f32) {
    let capture = with(kind, |w| {
        w.ensure_layout();
        w.session.mouse_down(x, y)
    })
    .unwrap_or(false);
    if capture {
        unsafe {
            SetCapture(hwnd);
        }
    }
}

fn mouse_up(kind: Kind, x: f32, y: f32) {
    let (release, command) = with(kind, |w| w.session.mouse_up(x, y)).unwrap_or((false, None));
    if release {
        unsafe {
            let _ = ReleaseCapture();
        }
    }
    if let Some(command) = command {
        super::run(command);
    }
}

fn wheel(kind: Kind, delta: i16) {
    let mut lines = 3u32;
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            Some(&mut lines as *mut u32 as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    let lines = (lines != WHEEL_PAGESCROLL).then_some(lines as f32);
    with(kind, |w| {
        w.ensure_layout();
        w.session
            .wheel(f32::from(delta) / WHEEL_DELTA as f32, lines);
    });
}

fn set_cursor(kind: Kind, hwnd: HWND) {
    let scale = dpi(hwnd) as f32 / 96.0;
    let mut point = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut point);
        let _ = ScreenToClient(hwnd, &mut point);
    }
    let hand = with(kind, |w| {
        w.ensure_layout();
        w.session
            .wants_hand_cursor(point.x as f32 / scale, point.y as f32 / scale)
    })
    .unwrap_or(false);
    let cursor = if hand { IDC_HAND } else { IDC_ARROW };
    unsafe {
        SetCursor(LoadCursorW(None, cursor).ok());
    }
}

fn key_down(kind: Kind, vk: VIRTUAL_KEY, repeat: bool) -> bool {
    let key = match vk {
        VK_TAB => Key::Tab,
        VK_RETURN => Key::Enter,
        VK_SPACE => Key::Space,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_ESCAPE => Key::Escape,
        _ => return false,
    };
    let pressed = |key: VIRTUAL_KEY| unsafe { GetKeyState(i32::from(key.0)) } < 0;
    let (ctrl, shift) = (pressed(VK_CONTROL), pressed(VK_SHIFT));
    let (handled, command) = with(kind, |w| {
        w.ensure_layout();
        w.session.key(key, ctrl, shift, repeat)
    })
    .unwrap_or((false, None));
    if let Some(command) = command {
        super::run(command);
    }
    handled
}

// A window procedure for each kind, so that the messages of its creation
// already know which window they are for.
extern "system" fn settings_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    wndproc(Kind::Settings, hwnd, msg, wparam, lparam)
}

extern "system" fn update_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    wndproc(Kind::Update, hwnd, msg, wparam, lparam)
}

fn wndproc(kind: Kind, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            // BeginPaint can send WM_ERASEBKGND, so it comes before the borrow.
            let mut ps = PAINTSTRUCT::default();
            unsafe { BeginPaint(hwnd, &mut ps) };
            let lost = with(kind, |w| w.paint()).unwrap_or(false);
            unsafe {
                let _ = EndPaint(hwnd, &ps);
                if lost {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => {
            unsafe {
                let hdc = HDC(wparam.0 as *mut core::ffi::c_void);
                let mut client = RECT::default();
                let _ = GetClientRect(hwnd, &mut client);
                let brush = CreateSolidBrush(BACKGROUND.with(Cell::get));
                FillRect(hdc, &client, brush);
                let _ = DeleteObject(brush.into());
            }
            LRESULT(1)
        }
        WM_SIZE => {
            let width = (lparam.0 & 0xFFFF) as u32;
            let height = ((lparam.0 >> 16) & 0xFFFF) as u32;
            with(kind, |w| {
                w.gfx.resize(width, height);
                w.session.relayout();
            });
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as u32;
            let suggested = unsafe { *(lparam.0 as *const RECT) };
            with(kind, |w| {
                w.gfx.set_dpi(new_dpi);
                w.session.relayout();
            });
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            if kind == Kind::Update {
                fit_update();
            }
            LRESULT(0)
        }
        WM_GETMINMAXINFO if kind == Kind::Settings => {
            let (w, h) = frame_size(kind, MIN_W, MIN_H, dpi(hwnd));
            let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
            info.ptMinTrackSize = POINT { x: w, y: h };
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == PROGRESS_TIMER => {
            with(kind, |w| {
                if let Some(since) = w.progress_since {
                    let rounds = since.elapsed().as_secs_f32() / PROGRESS_ROUND_SECS;
                    w.session.set_progress(rounds.fract());
                }
            });
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = mouse_point(hwnd, lparam);
            mouse_move(kind, hwnd, x, y);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with(kind, |w| {
                w.tracking = false;
                w.session.mouse_leave();
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = mouse_point(hwnd, lparam);
            mouse_down(kind, hwnd, x, y);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = mouse_point(hwnd, lparam);
            mouse_up(kind, x, y);
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            with(kind, |w| w.session.capture_lost());
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            wheel(kind, ((wparam.0 >> 16) & 0xFFFF) as u16 as i16);
            LRESULT(0)
        }
        WM_SETCURSOR if (lparam.0 & 0xFFFF) as u32 == HTCLIENT => {
            set_cursor(kind, hwnd);
            LRESULT(1)
        }
        WM_KEYDOWN => {
            let repeat = lparam.0 & (1 << 30) != 0;
            if key_down(kind, VIRTUAL_KEY(wparam.0 as u16), repeat) {
                LRESULT(0)
            } else {
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
        // A lone Alt press and release would enter menu mode, which a
        // window with no menu bar has no use for. The recorder swallows the
        // key between Alt's press and release, so this happens after every
        // recorded Alt shortcut. Alt+Space (lParam is the key) still works.
        WM_SYSCOMMAND if (wparam.0 as u32 & 0xFFF0) == SC_KEYMENU && lparam.0 == 0 => LRESULT(0),
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                with(kind, |w| w.session.deactivated());
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_SETTINGCHANGE => {
            if theme::is_immersive_color_set_change(lparam) {
                retheme_window(kind, hwnd);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_DISPLAYCHANGE if kind == Kind::Settings => {
            super::show_displays();
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        // Destroyed rather than hidden: its Direct2D device and swap chain
        // stay allocated as long as the window exists. settings::open builds
        // it again.
        WM_CLOSE => {
            if kind == Kind::Settings {
                super::on_close();
            }
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            HANDLES.with(|handles| handles[kind as usize].set(None));
            // Taken out of the cell first, so Gfx is released after the borrow.
            let state = WINDOWS.with(|windows| {
                let mut state = windows[kind as usize].try_borrow_mut().ok()?;
                state.take()
            });
            drop(state);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
