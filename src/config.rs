//! Persistent settings, stored as `deskbridge.json` in the data folder
//! (`%APPDATA%\DeskBridge` on Windows).

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::identity;
use crate::protocol::Edge;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Role {
    /// The machine the physical keyboard and mouse are plugged into.
    #[default]
    Host,
    /// The machine that receives forwarded input.
    Client,
}

/// Which VCP 0x60 input value each machine uses on a given monitor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputProfile {
    /// The input this machine is connected to.
    pub local: u16,
    /// The input the other machine is connected to.
    pub remote: u16,
}

impl Default for InputProfile {
    fn default() -> Self {
        // 0x0F = DisplayPort 1, 0x11 = HDMI 1 (typical MCCS values, verify per monitor)
        Self {
            local: 0x0F,
            remote: 0x11,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub role: Role,
    /// Host only: address of the client machine.
    pub peer_addr: String,
    pub port: u16,
    /// SHA-256 fingerprint of the other machine's certificate.
    pub peer_fingerprint: String,
    /// Name shown to the other machine.
    pub machine_name: String,
    /// Host only: on which side of this desktop the other machine sits.
    /// `None` disables screen-edge switching (hotkey only).
    pub edge: Edge,
    /// Switch the monitors' inputs whenever keyboard and mouse switch.
    pub switch_monitors: bool,
    /// Copy clipboard text to the other machine on every switch.
    pub sync_clipboard: bool,
    /// Start the link as soon as DeskBridge opens (once it is paired).
    pub auto_start_link: bool,
    /// Keyed by the monitor id reported by DDC enumeration.
    pub profiles: HashMap<String, InputProfile>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            role: Role::Host,
            peer_addr: String::new(),
            port: 45454,
            peer_fingerprint: String::new(),
            machine_name: default_name(),
            edge: Edge::None,
            switch_monitors: true,
            sync_clipboard: true,
            auto_start_link: true,
            profiles: HashMap::new(),
        }
    }
}

fn default_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "deskbridge".into())
}

impl Config {
    pub fn path() -> PathBuf {
        identity::data_dir().join("deskbridge.json")
    }

    pub fn load() -> Self {
        // Fall back to the working directory, where version 0.1 kept it.
        [Self::path(), PathBuf::from("deskbridge.json")]
            .iter()
            .find_map(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_config_files_still_load() {
        // A 0.1 config, before the link settings existed.
        let old = r#"{"role":"Client","peer_addr":"","port":45454,"profiles":{"m1":{"local":15,"remote":17}}}"#;
        let cfg: Config = serde_json::from_str(old).unwrap();
        assert_eq!(cfg.role, Role::Client);
        assert_eq!(cfg.profiles["m1"].remote, 17);
        assert!(cfg.switch_monitors);
        assert_eq!(cfg.edge, Edge::None);
    }
}
