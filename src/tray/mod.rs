//! Notification-area (tray) icon and background-mode helpers.
//!
//! The tray runs on its own thread with its own message loop, so it keeps
//! working while the main window is hidden.

// Only the Windows backend uses all of this; other platforms get stubs.
#![cfg_attr(not(windows), allow(dead_code, unused_imports))]

use std::sync::mpsc::{self, Receiver, Sender};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::{
    autostart_enabled, hide_window, set_autostart, set_autostart_for, show_window, single_instance,
    spawn,
};

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
pub use self::unsupported::{
    autostart_enabled, hide_window, set_autostart, set_autostart_for, show_window, single_instance,
    spawn,
};

/// What the icon shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayState {
    /// Link stopped.
    Off,
    /// Listening or connecting.
    Waiting,
    Connected,
    /// Keyboard and mouse are on the other machine.
    Remote,
}

impl TrayState {
    pub fn rgb(self) -> [u8; 3] {
        match self {
            TrayState::Off => [140, 140, 140],
            TrayState::Waiting => [230, 180, 40],
            TrayState::Connected => [60, 190, 90],
            TrayState::Remote => [70, 150, 240],
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            TrayState::Off => "link off",
            TrayState::Waiting => "waiting for the other machine",
            TrayState::Connected => "connected",
            TrayState::Remote => "keyboard and mouse on the other machine",
        }
    }
}

/// Menu text, in the interface language. `install` contains `{0}` for the
/// version.
pub struct Labels {
    pub open: String,
    pub toggle: String,
    pub back: String,
    pub go_to: String,
    pub this_pc: String,
    pub lock: String,
    pub screenshot: String,
    pub scenes: String,
    /// The default scene: each monitor's own checkbox.
    pub own_setting: String,
    pub no_update: String,
    pub install: String,
    pub quit: String,
}

/// Menu and icon actions the app reacts to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Toggle,
    Back,
    /// Keyboard and mouse to this machine (`None` = this PC).
    GoTo(Option<String>),
    Lock(String),
    /// Screenshot to the machine being driven (or the only connected one).
    Screenshot,
    Scene(String),
    InstallUpdate,
    Quit,
}

/// A machine for the tray menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayMachine {
    pub fingerprint: String,
    pub name: String,
    pub connected: bool,
}

/// Everything the per-machine part of the menu shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrayMenu {
    pub machines: Vec<TrayMachine>,
    /// Scene names, and the active one ("" = own setting).
    pub scenes: Vec<String>,
    pub active_scene: String,
    /// Switching is possible here (the PC with the keyboard).
    pub host: bool,
}

pub enum TrayMsg {
    State(TrayState),
    /// The version of an available update, or `None`.
    Update(Option<String>),
    Menu(TrayMenu),
}

/// Cheap, cloneable handle for updating the icon from any thread.
#[derive(Clone)]
pub struct TrayHandle {
    tx: Sender<TrayMsg>,
}

impl TrayHandle {
    pub fn set_state(&self, state: TrayState) {
        let _ = self.tx.send(TrayMsg::State(state));
    }

    pub fn set_update(&self, version: Option<String>) {
        let _ = self.tx.send(TrayMsg::Update(version));
    }

    pub fn set_menu(&self, menu: TrayMenu) {
        let _ = self.tx.send(TrayMsg::Menu(menu));
    }
}

/// Creates the handle first, so other parts can hold it before the tray exists.
pub fn channel() -> (TrayHandle, Receiver<TrayMsg>) {
    let (tx, rx) = mpsc::channel();
    (TrayHandle { tx }, rx)
}

/// The app icon (64x64 RGBA), shared with the window.
const APP_ICON_64: &[u8] = include_bytes!("../../assets/icon64.rgba");

/// The app icon scaled to `size` with a status dot in the bottom-right corner.
pub fn icon_rgba(state: TrayState, size: u32) -> Vec<u8> {
    let s = size as usize;
    let mut px = vec![0u8; s * s * 4];
    // Box-filter the 64px icon down to `size`.
    for y in 0..s {
        for x in 0..s {
            let (x0, x1) = (x * 64 / s, ((x + 1) * 64 / s).max(x * 64 / s + 1));
            let (y0, y1) = (y * 64 / s, ((y + 1) * 64 / s).max(y * 64 / s + 1));
            let mut acc = [0u32; 4];
            let mut n = 0;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let i = (sy * 64 + sx) * 4;
                    for c in 0..4 {
                        acc[c] += APP_ICON_64[i + c] as u32;
                    }
                    n += 1;
                }
            }
            let o = (y * s + x) * 4;
            for c in 0..4 {
                px[o + c] = (acc[c] / n) as u8;
            }
        }
    }
    // Status dot: white ring with the state colour inside.
    let [r, g, b] = state.rgb();
    let radius = size as f32 * 0.24;
    let (cx, cy) = (size as f32 - radius - 0.5, size as f32 - radius - 0.5);
    for y in 0..s {
        for x in 0..s {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            if d <= radius {
                let o = (y * s + x) * 4;
                let ring = d > radius - size as f32 * 0.07;
                let c = if ring { [255, 255, 255] } else { [r, g, b] };
                px[o..o + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_has_the_right_size_and_a_status_dot() {
        assert_eq!(APP_ICON_64.len(), 64 * 64 * 4);
        let px = icon_rgba(TrayState::Connected, 32);
        assert_eq!(px.len(), 32 * 32 * 4);
        assert_eq!(px[3], 0, "top-left corner is transparent");
        // Centre of the dot, bottom-right.
        let r: f32 = 32.0 * 0.24;
        let c = (32.0 - r - 0.5).round() as usize;
        let i = (c * 32 + c) * 4;
        assert_eq!(&px[i..i + 4], &[60, 190, 90, 255]);
    }
}
