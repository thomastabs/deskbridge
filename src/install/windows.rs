//! Windows install, shortcuts and the Settings > Apps entry.

use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

use anyhow::Context;
use windows_sys::Win32::System::Registry::{
    RegDeleteTreeW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD, REG_SZ,
};

use super::same_path;
use crate::tray;

const APP: &str = "DeskBridge";
const EXE: &str = "deskbridge.exe";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\DeskBridge";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from)
}

/// `%LOCALAPPDATA%\Programs\DeskBridge`
pub fn install_dir() -> Option<PathBuf> {
    Some(env_dir("LOCALAPPDATA")?.join("Programs").join(APP))
}

fn installed_exe() -> Option<PathBuf> {
    Some(install_dir()?.join(EXE))
}

fn start_menu_shortcut() -> Option<PathBuf> {
    Some(
        env_dir("APPDATA")?
            .join(r"Microsoft\Windows\Start Menu\Programs")
            .join(format!("{APP}.lnk")),
    )
}

fn desktop_shortcut() -> Option<PathBuf> {
    Some(
        env_dir("USERPROFILE")?
            .join("Desktop")
            .join(format!("{APP}.lnk")),
    )
}

/// True when this process is the installed copy.
pub fn running_installed() -> bool {
    match (std::env::current_exe(), installed_exe()) {
        (Ok(me), Some(installed)) => same_path(&me, &installed),
        _ => false,
    }
}

pub fn has_desktop_shortcut() -> bool {
    desktop_shortcut().is_some_and(|p| p.exists())
}

/// Explorer's right-click "Send to" folder.
fn send_to_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(r"Microsoft\Windows\SendTo"))
}

const SEND_TO_PREFIX: &str = "DeskBridge - ";

/// Puts one "DeskBridge - <machine>" entry per machine in Explorer's
/// "Send to" menu (and removes old ones). Each runs
/// `deskbridge.exe --send <fingerprint> <files...>`.
pub fn sync_send_to(machines: &[(String, String)]) -> anyhow::Result<()> {
    let Some(dir) = send_to_dir() else {
        return Ok(());
    };
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with(SEND_TO_PREFIX) && name.ends_with(".lnk") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    if machines.is_empty() {
        return Ok(());
    }
    let exe = installed_exe()
        .filter(|p| p.exists())
        .map(Ok)
        .unwrap_or_else(std::env::current_exe)?;
    for (name, fp) in machines {
        let safe: String = name
            .chars()
            .map(|c| if r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
            .collect();
        let link = dir.join(format!("{SEND_TO_PREFIX}{}.lnk", safe.trim()));
        let mut sl = mslnk::ShellLink::new(&exe).map_err(|e| anyhow::anyhow!("{e:?}"))?;
        sl.set_name(Some(format!("Send to {name} with DeskBridge")));
        sl.set_arguments(Some(format!("--send {fp}")));
        sl.set_icon_location(Some(exe.to_string_lossy().into_owned()));
        sl.create_lnk(&link)
            .map_err(|e| anyhow::anyhow!("creating {}: {e:?}", link.display()))?;
    }
    Ok(())
}

fn create_shortcut(target: &Path, link: &Path) -> anyhow::Result<()> {
    if let Some(dir) = link.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut sl = mslnk::ShellLink::new(target).map_err(|e| anyhow::anyhow!("{e:?}"))?;
    sl.set_name(Some(format!("{APP}: software KVM and monitor switcher")));
    if let Some(dir) = target.parent() {
        sl.set_working_dir(Some(dir.to_string_lossy().into_owned()));
    }
    sl.set_icon_location(Some(target.to_string_lossy().into_owned()));
    sl.create_lnk(link)
        .map_err(|e| anyhow::anyhow!("creating {}: {e:?}", link.display()))
}

fn reg_set_str(name: &str, value: &str) -> u32 {
    let (key, name, data) = (wide(UNINSTALL_KEY), wide(name), wide(value));
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            data.as_ptr() as *const c_void,
            (data.len() * 2) as u32,
        )
    }
}

fn reg_set_dword(name: &str, value: u32) -> u32 {
    let (key, name) = (wide(UNINSTALL_KEY), wide(name));
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_DWORD,
            &value as *const u32 as *const c_void,
            4,
        )
    }
}

/// Writes the Settings > Apps entry for the installed exe.
fn register(exe: &Path) -> anyhow::Result<()> {
    let exe_s = exe.to_string_lossy();
    let dir = exe
        .parent()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    let size_kb = std::fs::metadata(exe)
        .map(|m| (m.len() / 1024) as u32)
        .unwrap_or(0);
    let failures: Vec<u32> = [
        reg_set_str("DisplayName", APP),
        reg_set_str("DisplayVersion", env!("CARGO_PKG_VERSION")),
        reg_set_str("Publisher", "Tomás Taborda"),
        reg_set_str("DisplayIcon", &exe_s),
        reg_set_str("InstallLocation", &dir),
        reg_set_str("UninstallString", &format!("\"{exe_s}\" --uninstall")),
        reg_set_str("URLInfoAbout", "https://github.com/thomastabs/deskbridge"),
        reg_set_dword("NoModify", 1),
        reg_set_dword("NoRepair", 1),
        reg_set_dword("EstimatedSize", size_kb),
    ]
    .into_iter()
    .filter(|rc| *rc != 0)
    .collect();
    if let Some(rc) = failures.first() {
        anyhow::bail!("could not register in Settings > Apps (error {rc})");
    }
    Ok(())
}

/// Copies this exe into the install folder, creates the Start menu (and
/// optionally desktop) shortcut and registers it. Returns the installed exe.
pub fn install(desktop_shortcut_too: bool) -> anyhow::Result<PathBuf> {
    let dir = install_dir().context("LOCALAPPDATA is not set")?;
    let target = installed_exe().context("LOCALAPPDATA is not set")?;
    let me = std::env::current_exe()?;
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    if !same_path(&me, &target) {
        std::fs::copy(&me, &target).with_context(|| {
            format!(
                "copying to {} (if an installed DeskBridge is running, quit it first)",
                target.display()
            )
        })?;
    }
    create_shortcut(
        &target,
        &start_menu_shortcut().context("APPDATA is not set")?,
    )?;
    if desktop_shortcut_too {
        create_shortcut(
            &target,
            &desktop_shortcut().context("USERPROFILE is not set")?,
        )?;
    }
    register(&target)?;
    // Keep "start with Windows" pointing at the installed copy.
    if tray::autostart_enabled() {
        tray::set_autostart_for(true, &target)?;
    }
    Ok(target)
}

pub fn set_desktop_shortcut(on: bool) -> anyhow::Result<()> {
    let link = desktop_shortcut().context("USERPROFILE is not set")?;
    if on {
        create_shortcut(&std::env::current_exe()?, &link)
    } else {
        match std::fs::remove_file(&link) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

/// Called at start: keeps the Settings > Apps version current after the
/// updater replaced the exe, and restores a deleted Start menu shortcut.
pub fn refresh_registration() {
    if !running_installed() {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = register(&exe);
        if let Some(link) = start_menu_shortcut() {
            if !link.exists() {
                let _ = create_shortcut(&exe, &link);
            }
        }
    }
}

/// Removes shortcuts, the Settings > Apps entry, start-with-Windows and the
/// install folder. Settings in `%APPDATA%\DeskBridge` are kept.
pub fn uninstall() -> anyhow::Result<()> {
    for link in [start_menu_shortcut(), desktop_shortcut()]
        .into_iter()
        .flatten()
    {
        let _ = std::fs::remove_file(link);
    }
    let _ = tray::set_autostart(false);
    let _ = sync_send_to(&[]);
    let key = wide(UNINSTALL_KEY);
    unsafe {
        RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr());
    }
    if let Some(dir) = install_dir() {
        // The folder holds the running exe, so a hidden helper deletes it
        // once every DeskBridge process has exited.
        let script = format!(
            "timeout /t 2 /nobreak >nul & taskkill /f /im {EXE} >nul 2>&1 & timeout /t 1 /nobreak >nul & rmdir /s /q \"{}\"",
            dir.display()
        );
        std::process::Command::new("cmd")
            .args(["/c", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .context("starting the clean-up helper")?;
    }
    Ok(())
}
