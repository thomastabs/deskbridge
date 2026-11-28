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

/// A saved machine on the Machines tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Machine {
    pub name: String,
    /// IP address or host name (used when this machine is the host).
    pub address: String,
    pub port: u16,
    /// Its certificate fingerprint; this is what the link trusts.
    pub fingerprint: String,
    /// Optional, for Wake-on-LAN.
    pub mac: String,
}

impl Default for Machine {
    fn default() -> Self {
        Self {
            name: String::new(),
            address: String::new(),
            port: 45454,
            fingerprint: String::new(),
            mac: String::new(),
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
    /// Machines saved on the Machines tab. The one whose fingerprint equals
    /// `peer_fingerprint` is the one the link uses.
    pub machines: Vec<Machine>,
    /// Announce this machine on the local network and list the others.
    pub discovery: bool,
    /// The user dismissed the "install DeskBridge" banner.
    pub install_prompt_dismissed: bool,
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
            machines: Vec::new(),
            discovery: true,
            install_prompt_dismissed: false,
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
            .filter(|(id, p)| p.enabled && !crate::monitor::is_unidentified(id))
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
        let mut cfg: Config = [Self::path(), PathBuf::from("deskbridge.json")]
            .iter()
            .find_map(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        cfg.migrate();
        cfg
    }

    /// Brings older configs up to date: the single paired peer of 0.2
    /// becomes the first saved machine, and unidentified monitors go away.
    pub fn migrate(&mut self) {
        if self.machines.is_empty() && !self.peer_fingerprint.trim().is_empty() {
            self.machines.push(Machine {
                name: "Paired machine".into(),
                address: self.peer_addr.clone(),
                port: self.port,
                fingerprint: identity::normalize(&self.peer_fingerprint),
                mac: String::new(),
            });
        }
        self.profiles
            .retain(|k, _| !crate::monitor::is_unidentified(k));
        self.monitor_order
            .retain(|k| !crate::monitor::is_unidentified(k));
    }

    /// The saved machine the link is set to, if any.
    pub fn active_machine(&self) -> Option<usize> {
        let fp = identity::normalize(&self.peer_fingerprint);
        if fp.is_empty() {
            return None;
        }
        self.machines
            .iter()
            .position(|m| identity::normalize(&m.fingerprint) == fp)
    }

    /// Makes a saved machine the one the link uses.
    pub fn use_machine(&mut self, index: usize) {
        if let Some(m) = self.machines.get(index) {
            self.peer_fingerprint = identity::normalize(&m.fingerprint);
            self.peer_addr = m.address.clone();
            self.port = m.port;
        }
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
    fn migration_turns_the_old_peer_into_a_machine() {
        let mut cfg = Config {
            peer_addr: "192.168.1.50".into(),
            peer_fingerprint: "ab:cd".into(),
            ..Default::default()
        };
        cfg.profiles
            .insert("Generic PnP Monitor".into(), InputProfile::default());
        cfg.profiles
            .insert("24G4ZR".into(), InputProfile::default());
        cfg.migrate();
        assert_eq!(cfg.machines.len(), 1);
        assert_eq!(cfg.machines[0].address, "192.168.1.50");
        assert_eq!(cfg.active_machine(), Some(0));
        assert!(!cfg.profiles.contains_key("Generic PnP Monitor"));
        assert!(cfg.profiles.contains_key("24G4ZR"));
        cfg.migrate();
        assert_eq!(cfg.machines.len(), 1, "migration runs once");
    }

    #[test]
    fn using_a_machine_sets_the_link_target() {
        let mut cfg = Config::default();
        cfg.machines.push(Machine {
            name: "Laptop".into(),
            address: "10.0.0.7".into(),
            port: 50000,
            fingerprint: "11:22".into(),
            mac: String::new(),
        });
        cfg.use_machine(0);
        assert_eq!(cfg.peer_addr, "10.0.0.7");
        assert_eq!(cfg.port, 50000);
        assert_eq!(cfg.active_machine(), Some(0));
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
