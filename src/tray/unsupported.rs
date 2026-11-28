//! No tray on other platforms yet: the window simply stays open.
#![allow(dead_code)]

use std::sync::mpsc::Receiver;

use super::{Labels, TrayAction, TrayMsg};

pub fn spawn(
    _rx: Receiver<TrayMsg>,
    _labels: Labels,
    _on_action: impl Fn(TrayAction) + Send + 'static,
) -> anyhow::Result<()> {
    anyhow::bail!("the tray icon is only implemented on Windows")
}

pub fn show_window(_hwnd: isize) {}

pub fn hide_window(_hwnd: isize) {}

pub fn autostart_enabled() -> bool {
    false
}

pub fn set_autostart(_enabled: bool) -> anyhow::Result<()> {
    anyhow::bail!("start with the system is only implemented on Windows")
}

pub fn single_instance(_wait: bool) -> bool {
    true
}

pub fn set_autostart_for(_enabled: bool, _exe: &std::path::Path) -> anyhow::Result<()> {
    anyhow::bail!("start with the system is only implemented on Windows")
}
