//! Installing is Windows-only for now.
#![allow(dead_code)]

use std::path::PathBuf;

pub fn install_dir() -> Option<PathBuf> {
    None
}

pub fn running_installed() -> bool {
    false
}

pub fn has_desktop_shortcut() -> bool {
    false
}

pub fn install(_desktop_shortcut: bool) -> anyhow::Result<PathBuf> {
    anyhow::bail!("installing is only implemented on Windows")
}

pub fn set_desktop_shortcut(_on: bool) -> anyhow::Result<()> {
    anyhow::bail!("shortcuts are only implemented on Windows")
}

pub fn refresh_registration() {}

pub fn uninstall() -> anyhow::Result<()> {
    anyhow::bail!("uninstalling is only implemented on Windows")
}

pub fn sync_send_to(_machines: &[(String, String)]) -> anyhow::Result<()> {
    Ok(())
}
