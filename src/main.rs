#![windows_subsystem = "windows"]
// The pure modules (config, lang, layout, owners, shortcut, startup,
// takeover, theme, ui, update, usage, xfce) carry Windows-only helpers that
// the Linux build doesn't call.
#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
mod app;
mod config;
mod lang;
mod layout;
mod owners;
#[cfg(windows)]
mod settings;
mod shortcut;
mod startup;
mod takeover;
mod theme;
#[cfg(windows)]
mod tray;
mod ui;
mod update;
mod usage;
#[cfg(windows)]
mod window_ops;
#[cfg(any(not(windows), test))]
mod xfce;

// The Linux build answers to the same module names as the Windows one, so
// shared code such as `update` can call `crate::app` on both.
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux::app;

#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, LPARAM, WPARAM};
#[cfg(windows)]
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx,
};
#[cfg(windows)]
use windows::Win32::System::Threading::CreateMutexW;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, DispatchMessageW, FindWindowW, GetMessageW, GetWindowThreadProcessId,
    MSG, PostMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, TranslateMessage, WM_CLOSE,
};
#[cfg(windows)]
use windows::core::w;

#[cfg(windows)]
fn main() {
    unsafe {
        let mutex = CreateMutexW(None, true, w!("Local\\Wrecktangle.SingleInstance"));
        let already_running =
            mutex.is_ok() && windows::Win32::Foundation::GetLastError() == ERROR_ALREADY_EXISTS;

        if already_running {
            // Starting it again opens Settings, but not when it is Windows
            // that does, at sign-in from a shortcut in the Startup folder:
            // the logon task has the app running by then.
            if !startup::from_startup_folder()
                && let Ok(hwnd) = FindWindowW(app::WINDOW_CLASS_NAME, None)
            {
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                let _ = PostMessageW(Some(hwnd), app::WM_APP_OPEN_SETTINGS, WPARAM(0), LPARAM(0));
            }
            if let Ok(handle) = mutex {
                let _ = CloseHandle(handle);
            }
            return;
        }

        close_legacy_instance();

        // ShellExecuteW (opening links) and WIC (the About logo) need COM on
        // this thread.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);

        let Ok(_hwnd) = app::init() else {
            if let Ok(handle) = mutex {
                let _ = CloseHandle(handle);
            }
            return;
        };

        // GetMessageW returns -1 on failure, which is truthy, so test for > 0.
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if let Ok(handle) = mutex {
            let _ = CloseHandle(handle);
        }
    }
}

/// Quits a copy still running under the app's earlier name, Wectangle, which
/// holds the same hotkeys. WM_CLOSE is its tray Quit path, and its hotkeys are
/// unregistered by the time SendMessageTimeoutW returns.
#[cfg(windows)]
fn close_legacy_instance() {
    unsafe {
        if let Ok(hwnd) = FindWindowW(w!("WectangleMainWindow"), None) {
            let _ = SendMessageTimeoutW(
                hwnd,
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                5000,
                None,
            );
        }
    }
}

#[cfg(target_os = "linux")]
fn main() {
    linux::run();
}

#[cfg(not(any(windows, target_os = "linux")))]
fn main() {}
