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
    autostart_enabled, hide_window, set_autostart, show_window, single_instance, spawn,
};

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
pub use self::unsupported::{
    autostart_enabled, hide_window, set_autostart, show_window, single_instance, spawn,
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

/// Menu and icon actions the app reacts to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Toggle,
    InstallUpdate,
    Quit,
}

pub enum TrayMsg {
    State(TrayState),
    /// The version of an available update, or `None`.
    Update(Option<String>),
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
}

/// Creates the handle first, so other parts can hold it before the tray exists.
pub fn channel() -> (TrayHandle, Receiver<TrayMsg>) {
    let (tx, rx) = mpsc::channel();
    (TrayHandle { tx }, rx)
}

/// A round status icon, `size` x `size` RGBA, anti-aliased.
pub fn icon_rgba(state: TrayState, size: u32) -> Vec<u8> {
    let [r, g, b] = state.rgb();
    let c = (size as f32 - 1.0) / 2.0;
    let outer = size as f32 / 2.0 - 0.5;
    let ring = outer - size as f32 * 0.12;
    let mut px = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
            let alpha = (outer - d + 0.5).clamp(0.0, 1.0);
            // A white ring around the coloured centre keeps it readable on
            // both light and dark taskbars.
            let (pr, pg, pb) = if d > ring { (255, 255, 255) } else { (r, g, b) };
            px.extend_from_slice(&[pr, pg, pb, (alpha * 255.0) as u8]);
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_has_the_right_size_and_transparent_corners() {
        let px = icon_rgba(TrayState::Connected, 32);
        assert_eq!(px.len(), 32 * 32 * 4);
        assert_eq!(px[3], 0, "top-left corner is transparent");
        let centre = ((16 * 32 + 16) * 4) as usize;
        assert_eq!(&px[centre..centre + 4], &[60, 190, 90, 255]);
    }
}
