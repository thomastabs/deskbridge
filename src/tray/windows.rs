//! Windows tray icon (via `tray-icon`), window show/hide and "start with
//! Windows" (the per-user `Run` registry key).

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, PeekMessageW, SetForegroundWindow, ShowWindow, TranslateMessage, MSG,
    PM_REMOVE, SW_HIDE, SW_RESTORE, SW_SHOW,
};

use super::{icon_rgba, TrayAction, TrayMsg, TrayState};
use crate::input::TOGGLE_HOTKEY_NAME;

fn icon(state: TrayState) -> Option<Icon> {
    Icon::from_rgba(icon_rgba(state, 32), 32, 32).ok()
}

fn tooltip(state: TrayState, update: Option<&str>) -> String {
    match update {
        Some(v) => format!("DeskBridge: {} (update {v} available)", state.describe()),
        None => format!("DeskBridge: {}", state.describe()),
    }
}

/// Starts the tray thread. Actions from the menu or the icon are passed to
/// `on_action` on that thread.
pub fn spawn(
    rx: Receiver<TrayMsg>,
    on_action: impl Fn(TrayAction) + Send + 'static,
) -> anyhow::Result<()> {
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
    thread::Builder::new()
        .name("deskbridge-tray".into())
        .spawn(move || {
            let open = MenuItem::new("Open DeskBridge", true, None);
            let toggle = MenuItem::new(
                format!("Switch machines ({TOGGLE_HOTKEY_NAME})"),
                true,
                None,
            );
            let update = MenuItem::new("No update available", false, None);
            let quit = MenuItem::new("Quit", true, None);
            let menu = Menu::new();
            let built = menu
                .append(&open)
                .and_then(|_| menu.append(&toggle))
                .and_then(|_| menu.append(&PredefinedMenuItem::separator()))
                .and_then(|_| menu.append(&update))
                .and_then(|_| menu.append(&PredefinedMenuItem::separator()))
                .and_then(|_| menu.append(&quit));
            if let Err(e) = built {
                let _ = ready_tx.send(Err(e.to_string()));
                return;
            }

            let mut builder = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .with_tooltip(tooltip(TrayState::Off, None));
            if let Some(i) = icon(TrayState::Off) {
                builder = builder.with_icon(i);
            }
            let tray = match builder.build() {
                Ok(t) => t,
                Err(e) => {
                    let _ = ready_tx.send(Err(e.to_string()));
                    return;
                }
            };
            let _ = ready_tx.send(Ok(()));

            let mut state = TrayState::Off;
            let mut pending: Option<String> = None;
            loop {
                // The tray's hidden window lives on this thread, so pump its messages.
                unsafe {
                    let mut msg: MSG = std::mem::zeroed();
                    while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                while let Ok(ev) = MenuEvent::receiver().try_recv() {
                    if ev.id == *open.id() {
                        on_action(TrayAction::Show);
                    } else if ev.id == *toggle.id() {
                        on_action(TrayAction::Toggle);
                    } else if ev.id == *update.id() {
                        on_action(TrayAction::InstallUpdate);
                    } else if ev.id == *quit.id() {
                        on_action(TrayAction::Quit);
                    }
                }
                while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
                    match ev {
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                        | TrayIconEvent::DoubleClick {
                            button: MouseButton::Left,
                            ..
                        } => on_action(TrayAction::Show),
                        _ => {}
                    }
                }
                match rx.recv_timeout(Duration::from_millis(30)) {
                    Ok(TrayMsg::State(s)) => {
                        if s != state {
                            state = s;
                            let _ = tray.set_icon(icon(s));
                            let _ = tray.set_tooltip(Some(tooltip(s, pending.as_deref())));
                        }
                    }
                    Ok(TrayMsg::Update(v)) => {
                        match &v {
                            Some(version) => {
                                update.set_text(format!("Install update {version}"));
                                update.set_enabled(true);
                            }
                            None => {
                                update.set_text("No update available");
                                update.set_enabled(false);
                            }
                        }
                        pending = v;
                        let _ = tray.set_tooltip(Some(tooltip(state, pending.as_deref())));
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        })?;
    ready_rx
        .recv()
        .map_err(|_| anyhow::anyhow!("the tray thread exited"))?
        .map_err(|e| anyhow::anyhow!("cannot create the tray icon: {e}"))
}

/// Holds a named mutex for the life of the process so only one DeskBridge
/// runs per user session. If another copy is running, its window is brought
/// forward and `false` is returned. With `wait`, keeps trying for a few
/// seconds first (used right after an update, while the old copy exits).
pub fn single_instance(wait: bool) -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;

    let name = wide("Local\\DeskBridge.SingleInstance");
    let attempts = if wait { 40 } else { 1 };
    for attempt in 0..attempts {
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if !handle.is_null() && !exists {
            // Intentionally never closed: the OS releases it when we exit.
            return true;
        }
        if !handle.is_null() {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(handle);
            }
        }
        if attempt + 1 < attempts {
            thread::sleep(Duration::from_millis(250));
        }
    }
    let title = wide("DeskBridge");
    let hwnd = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
    show_window(hwnd as isize);
    false
}

pub fn show_window(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    let h = hwnd as *mut c_void;
    unsafe {
        ShowWindow(h, SW_SHOW);
        ShowWindow(h, SW_RESTORE);
        SetForegroundWindow(h);
    }
}

pub fn hide_window(hwnd: isize) {
    if hwnd != 0 {
        unsafe {
            ShowWindow(hwnd as *mut c_void, SW_HIDE);
        }
    }
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "DeskBridge";
const ERROR_FILE_NOT_FOUND: u32 = 2;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Whether DeskBridge is registered to start when the user signs in.
pub fn autostart_enabled() -> bool {
    let (key, value) = (wide(RUN_KEY), wide(RUN_VALUE));
    let mut size = 0u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            &mut size,
        ) == 0
    }
}

/// Registers (or removes) this exe to start hidden in the tray at sign-in.
pub fn set_autostart(enabled: bool) -> anyhow::Result<()> {
    set_autostart_for(enabled, &std::env::current_exe()?)
}

/// Like `set_autostart`, for a specific exe (used after installing).
pub fn set_autostart_for(enabled: bool, exe: &std::path::Path) -> anyhow::Result<()> {
    let (key, value) = (wide(RUN_KEY), wide(RUN_VALUE));
    let rc = if enabled {
        let command = wide(&format!("\"{}\" --background", exe.display()));
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                REG_SZ,
                command.as_ptr() as *const c_void,
                (command.len() * 2) as u32,
            )
        }
    } else {
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr()) } {
            ERROR_FILE_NOT_FOUND => 0,
            rc => rc,
        }
    };
    if rc != 0 {
        anyhow::bail!("registry update failed (error {rc})");
    }
    Ok(())
}
