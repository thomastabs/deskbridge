//! Windows tray icon (via `tray-icon`), window show/hide and "start with
//! Windows" (the per-user `Run` registry key).

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use tray_icon::menu::{
    CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, PeekMessageW, SetForegroundWindow, ShowWindow, TranslateMessage, MSG,
    PM_REMOVE, SW_HIDE, SW_RESTORE, SW_SHOW,
};

use super::{icon_rgba, Labels, TrayAction, TrayMenu, TrayMsg, TrayState};

/// The submenus that change with the machines and scenes.
struct Dynamic {
    go_to: Submenu,
    lock: Submenu,
    scenes: Submenu,
    /// Items currently in them, kept alive, with what each does.
    items: Vec<(Box<dyn IsMenuItem>, MenuId, TrayAction)>,
}

impl Dynamic {
    fn rebuild(&mut self, labels: &Labels, m: &TrayMenu) {
        for (item, _, _) in self.items.drain(..) {
            let _ = self.go_to.remove(item.as_ref());
            let _ = self.lock.remove(item.as_ref());
            let _ = self.scenes.remove(item.as_ref());
        }
        let mut add = |menu: &Submenu, item: Box<dyn IsMenuItem>, id: MenuId, a: TrayAction| {
            let _ = menu.append(item.as_ref());
            self.items.push((item, id, a));
        };
        let here = MenuItem::new(&labels.this_pc, m.host, None);
        let id = here.id().clone();
        add(&self.go_to, Box::new(here), id, TrayAction::GoTo(None));
        for mach in &m.machines {
            let go = MenuItem::new(&mach.name, m.host && mach.connected, None);
            let id = go.id().clone();
            add(
                &self.go_to,
                Box::new(go),
                id,
                TrayAction::GoTo(Some(mach.fingerprint.clone())),
            );
            let lock = MenuItem::new(&mach.name, mach.connected, None);
            let id = lock.id().clone();
            add(
                &self.lock,
                Box::new(lock),
                id,
                TrayAction::Lock(mach.fingerprint.clone()),
            );
        }
        let own = CheckMenuItem::new(&labels.own_setting, true, m.active_scene.is_empty(), None);
        let id = own.id().clone();
        add(
            &self.scenes,
            Box::new(own),
            id,
            TrayAction::Scene(String::new()),
        );
        for name in &m.scenes {
            let item = CheckMenuItem::new(name, true, *name == m.active_scene, None);
            let id = item.id().clone();
            add(
                &self.scenes,
                Box::new(item),
                id,
                TrayAction::Scene(name.clone()),
            );
        }
        self.go_to.set_enabled(m.host);
        self.lock.set_enabled(!m.machines.is_empty());
        self.scenes.set_enabled(m.host);
    }

    fn action(&self, id: &MenuId) -> Option<TrayAction> {
        self.items
            .iter()
            .find(|(_, i, _)| i == id)
            .map(|(_, _, a)| a.clone())
    }
}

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
    labels: Labels,
    on_action: impl Fn(TrayAction) + Send + 'static,
) -> anyhow::Result<()> {
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
    thread::Builder::new()
        .name("deskbridge-tray".into())
        .spawn(move || {
            let open = MenuItem::new(&labels.open, true, None);
            let toggle = MenuItem::new(&labels.toggle, true, None);
            let back = MenuItem::new(&labels.back, true, None);
            let screenshot = MenuItem::new(&labels.screenshot, true, None);
            let update = MenuItem::new(&labels.no_update, false, None);
            let quit = MenuItem::new(&labels.quit, true, None);
            let mut dynamic = Dynamic {
                go_to: Submenu::new(&labels.go_to, false),
                lock: Submenu::new(&labels.lock, false),
                scenes: Submenu::new(&labels.scenes, false),
                items: Vec::new(),
            };
            let menu = Menu::new();
            let built = menu
                .append(&open)
                .and_then(|_| menu.append(&toggle))
                .and_then(|_| menu.append(&back))
                .and_then(|_| menu.append(&dynamic.go_to))
                .and_then(|_| menu.append(&dynamic.lock))
                .and_then(|_| menu.append(&dynamic.scenes))
                .and_then(|_| menu.append(&screenshot))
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
                    } else if ev.id == *back.id() {
                        on_action(TrayAction::Back);
                    } else if ev.id == *screenshot.id() {
                        on_action(TrayAction::Screenshot);
                    } else if ev.id == *update.id() {
                        on_action(TrayAction::InstallUpdate);
                    } else if ev.id == *quit.id() {
                        on_action(TrayAction::Quit);
                    } else if let Some(a) = dynamic.action(&ev.id) {
                        on_action(a);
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
                                update.set_text(labels.install.replace("{0}", version));
                                update.set_enabled(true);
                            }
                            None => {
                                update.set_text(&labels.no_update);
                                update.set_enabled(false);
                            }
                        }
                        pending = v;
                        let _ = tray.set_tooltip(Some(tooltip(state, pending.as_deref())));
                    }
                    Ok(TrayMsg::Menu(m)) => {
                        toggle.set_enabled(m.host);
                        back.set_enabled(m.host);
                        dynamic.rebuild(&labels, &m);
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
