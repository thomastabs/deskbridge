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

/// How DeskBridge treats one monitor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct InputProfile {
    /// The VCP 0x60 input this machine is connected to.
    pub local: u16,
    /// The VCP 0x60 input the other machine is connected to.
    pub remote: u16,
    /// Whether this monitor switches together with the keyboard and mouse.
    pub enabled: bool,
    /// Optional name shown instead of the model.
    pub label: String,
}

impl Default for InputProfile {
    fn default() -> Self {
        // 0x0F = DisplayPort 1, 0x11 = HDMI 1 (typical MCCS values, verify per monitor)
        Self {
            local: 0x0F,
            remote: 0x11,
            enabled: true,
            label: String::new(),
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
    /// Look for new releases on GitHub at start and every 6 hours.
    pub check_updates: bool,
    /// Install new releases without asking (never while input is on the
    /// other machine).
    pub auto_install_updates: bool,
    /// Keyed by the monitor id reported by DDC enumeration.
    pub profiles: HashMap<String, InputProfile>,
    /// Monitor ids in the order the user arranged them. Monitors switch in
    /// this order, and the Monitors tab lists them this way.
    pub monitor_order: Vec<String>,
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
            check_updates: true,
            auto_install_updates: false,
            profiles: HashMap::new(),
            monitor_order: Vec::new(),
        }
    }
}

fn default_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "deskbridge".into())
}

impl Config {
    /// Monitors to switch, in the user's order, with their profiles.
    pub fn switch_plan(&self) -> Vec<(String, InputProfile)> {
        let mut ids: Vec<&String> = self
            .monitor_order
            .iter()
            .filter(|id| self.profiles.contains_key(*id))
            .collect();
        let mut rest: Vec<&String> = self
            .profiles
            .keys()
            .filter(|id| !self.monitor_order.contains(id))
            .collect();
        rest.sort();
        ids.extend(rest);
        ids.into_iter()
            .filter_map(|id| self.profiles.get(id).map(|p| (id.clone(), p.clone())))
            .filter(|(_, p)| p.enabled)
            .collect()
    }

    /// Moves a monitor up (-1) or down (+1) in the order. `known` is the
    /// list currently on screen, so new monitors get a place first.
    pub fn move_monitor(&mut self, known: &[String], id: &str, delta: isize) {
        for k in known {
            if !self.monitor_order.contains(k) {
                self.monitor_order.push(k.clone());
            }
        }
        let Some(i) = self.monitor_order.iter().position(|x| x == id) else {
            return;
        };
        let j = i as isize + delta;
        if j >= 0 && (j as usize) < self.monitor_order.len() {
            self.monitor_order.swap(i, j as usize);
        }
    }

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
        assert!(cfg.profiles["m1"].enabled, "old profiles stay switched");
    }

    #[test]
    fn switch_plan_follows_order_and_skips_disabled() {
        let mut cfg = Config::default();
        for (id, enabled) in [("aoc", true), ("lenovo", false), ("third", true)] {
            cfg.profiles.insert(
                id.into(),
                InputProfile {
                    enabled,
                    ..Default::default()
                },
            );
        }
        cfg.monitor_order = vec!["third".into(), "lenovo".into(), "aoc".into()];
        let ids: Vec<String> = cfg.switch_plan().into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, vec!["third", "aoc"]);

        let known = vec!["aoc".to_string(), "lenovo".to_string(), "third".to_string()];
        cfg.move_monitor(&known, "aoc", -1);
        assert_eq!(cfg.monitor_order, vec!["third", "aoc", "lenovo"]);
        cfg.move_monitor(&known, "third", -1);
        assert_eq!(
            cfg.monitor_order,
            vec!["third", "aoc", "lenovo"],
            "already first"
        );
    }
}
