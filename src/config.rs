//! Persistent settings, stored as `deskbridge.json` next to where the app is run.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Role {
    /// The machine the physical keyboard and mouse are plugged into.
    #[default]
    Host,
    /// The machine that receives forwarded input.
    Client,
}

/// Which VCP 0x60 input value each machine uses on a given monitor.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputProfile {
    pub local: u16,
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
pub struct Config {
    pub role: Role,
    pub peer_addr: String,
    pub port: u16,
    /// Keyed by the monitor id reported by DDC enumeration.
    pub profiles: HashMap<String, InputProfile>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            role: Role::Host,
            peer_addr: String::new(),
            port: 45454,
            profiles: HashMap::new(),
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        PathBuf::from("deskbridge.json")
    }

    pub fn load() -> Self {
        fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        fs::write(Self::path(), serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}
