use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{LIM_SMALL, LoadIconMetric};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NIM_SETVERSION, NIN_BALLOONUSERCLICK, NIN_SELECT, NOTIFYICON_VERSION_4,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::core::PCWSTR;

// Not exposed by this version of the windows crate; matches shellapi.h's
// NIN_KEYSELECT = (NIN_SELECT | 0x1).
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, HICON, HMENU, MF_CHECKED, MF_POPUP,
    MF_SEPARATOR, MF_STRING, PostMessageW, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, WM_CLOSE, WM_CONTEXTMENU, WM_NULL,
};

use crate::{app, lang, settings, startup, update};

const TRAY_ICON_ID: u32 = 1;
const ID_SETTINGS: u16 = 1001;
const ID_STARTUP: u16 = 1002;
const ID_QUIT: u16 = 1003;
const ID_CHECK_UPDATES: u16 = 1004;
const ID_ABOUT: u16 = 1005;
/// The first of the "Check automatically" choices; the rest follow it.
const ID_AUTO_CHECK: u16 = 1101;

thread_local! {
    // Clicking any balloon sends NIN_BALLOONUSERCLICK, so only the update
    // balloon, when it is the last one shown, may open the update's notes.
    static BALLOON_CLICK: Cell<Click> = const { Cell::new(Click::Nothing) };
}

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

// Returns a whole array rather than filling a field in place: on 32-bit
// Windows NOTIFYICONDATAW is packed, so its fields can't be borrowed.
fn wide_buf<const N: usize>(text: &str) -> [u16; N] {
    let mut buf = [0u16; N];
    for (slot, unit) in buf.iter_mut().zip(text.encode_utf16().take(N - 1)) {
        *slot = unit;
    }
    buf
}

fn base_nid(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        ..Default::default()
    }
}

fn load_icon() -> HICON {
    unsafe {
        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        // MAKEINTRESOURCEW(1): the pointer value itself is resource id 1
        // (assets/wrecktangle.rc), not a real memory address.
        #[allow(clippy::manual_dangling_ptr)]
        let name = PCWSTR(1usize as *const u16);
        LoadIconMetric(Some(hinstance.into()), name, LIM_SMALL).unwrap_or_default()
    }
}

/// Adds the tray icon and switches it to version 4 so NIN_SELECT and
/// WM_CONTEXTMENU replace the legacy mouse messages. Fails while there is no
/// taskbar or it doesn't answer; calling again finishes what is missing.
pub fn add(hwnd: HWND) -> windows::core::Result<()> {
    unsafe {
        let mut nid = base_nid(hwnd);
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        nid.uCallbackMessage = app::WM_APP_TRAY;
        let icon = load_icon();
        nid.hIcon = icon;
        nid.szTip = wide_buf("Wrecktangle");

        // A busy taskbar can add the icon after the call has given up on it,
        // and adding it again then fails. NIM_MODIFY works only on an icon
        // that is there.
        let added = Shell_NotifyIconW(NIM_ADD, &nid)
            .ok()
            .or_else(|_| Shell_NotifyIconW(NIM_MODIFY, &nid).ok());
        // The shell keeps its own copy; this runs again on every Explorer restart.
        let _ = DestroyIcon(icon);
        added?;
        nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &nid).ok()?;
        Ok(())
    }
}

pub fn remove(hwnd: HWND) {
    unsafe {
        let nid = base_nid(hwnd);
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

/// What a click on a notification opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    Nothing,
    WhatsNew,
}

pub fn notify(hwnd: HWND, title: &str, message: &str, click: Click) {
    unsafe {
        let mut nid = base_nid(hwnd);
        nid.uFlags = NIF_INFO;
        nid.szInfo = wide_buf(message);
        nid.szInfoTitle = wide_buf(title);
        nid.dwInfoFlags = NIIF_INFO;
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
    BALLOON_CLICK.with(|c| c.set(click));
}

/// Dispatches the tray callback message. With NOTIFYICON_VERSION_4 the
/// mouse or keyboard event is in LOWORD(lParam); the cursor position is in
/// wParam. Settings opens on NIN_SELECT/NIN_KEYSELECT only, since a left
/// click also sends WM_LBUTTONUP and handling both would open it twice.
pub fn handle_callback(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
    let event = (lparam.0 as u32) & 0xFFFF;
    match event {
        e if e == NIN_SELECT || e == NIN_KEYSELECT => {
            settings::open();
        }
        e if e == NIN_BALLOONUSERCLICK => match BALLOON_CLICK.with(|c| c.replace(Click::Nothing)) {
            Click::Nothing => {}
            Click::WhatsNew => settings::open_whats_new(),
        },
        e if e == WM_CONTEXTMENU => {
            let x = (wparam.0 as u16) as i16 as i32;
            let y = ((wparam.0 >> 16) as u16) as i16 as i32;
            show_context_menu(hwnd, x, y);
        }
        _ => {}
    }
}

unsafe fn append_item(menu: HMENU, id: u16, key: &str, checked: bool) {
    let label = to_wide(&lang::t(key));
    let flags = if checked {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING
    };
    unsafe {
        let _ = AppendMenuW(menu, flags, id as usize, PCWSTR(label.as_ptr()));
    }
}

unsafe fn append_line(menu: HMENU) {
    unsafe {
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    }
}

/// "Check automatically" with its choices, the current one checked. The menu
/// it is added to owns it.
unsafe fn append_auto_check(menu: HMENU) {
    unsafe {
        let Ok(choices) = CreatePopupMenu() else {
            return;
        };
        let current = update::auto_check();
        for (id, (key, interval)) in (ID_AUTO_CHECK..).zip(update::AUTO_CHECK_CHOICES) {
            if update::offers_auto_check(interval) {
                append_item(choices, id, key, interval == current);
            }
        }
        let label = to_wide(&lang::t("tray.auto_check"));
        let added = AppendMenuW(
            menu,
            MF_STRING | MF_POPUP,
            choices.0 as usize,
            PCWSTR(label.as_ptr()),
        );
        if added.is_err() {
            let _ = DestroyMenu(choices);
        }
    }
}

fn show_context_menu(hwnd: HWND, x: i32, y: i32) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        append_item(menu, ID_SETTINGS, "tray.settings", false);
        append_line(menu);
        append_item(menu, ID_STARTUP, "tray.startup", startup::is_enabled());
        append_line(menu);
        append_item(menu, ID_ABOUT, "tray.about", false);
        append_line(menu);
        append_item(menu, ID_CHECK_UPDATES, "tray.check_updates", false);
        append_auto_check(menu);
        append_line(menu);
        append_item(menu, ID_QUIT, "tray.quit", false);

        // TrackPopupMenu needs the window in the foreground, or the menu can
        // fail to dismiss when the user clicks away.
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            x,
            y,
            Some(0),
            hwnd,
            None,
        );
        // Required after TrackPopupMenu so the menu closes if the user clicks
        // outside it without choosing an item.
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);

        match cmd.0 as u16 {
            ID_SETTINGS => settings::open(),
            ID_ABOUT => settings::open_about(),
            ID_CHECK_UPDATES => {
                // An update that it finds opens the update window.
                settings::open_about();
                update::check_now();
                settings::on_update_state_changed();
            }
            ID_STARTUP => {
                let _ = startup::toggle();
                settings::on_tray_choice();
            }
            ID_QUIT => {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            id => {
                let choice = id
                    .checked_sub(ID_AUTO_CHECK)
                    .and_then(|index| update::AUTO_CHECK_CHOICES.get(index as usize));
                if let Some((_, interval)) = choice {
                    update::set_auto_check(*interval);
                    settings::on_tray_choice();
                }
            }
        }
    }
}
