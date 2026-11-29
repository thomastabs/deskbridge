//! Persistent settings, stored as `deskbridge.json` in the data folder
//! (`%APPDATA%\DeskBridge` on Windows).

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::identity;
use crate::protocol::{Edge, Plan};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Role {
    /// The machine the physical keyboard and mouse are plugged into.
    #[default]
    Host,
    /// A machine that receives forwarded input.
    Client,
}

/// Input value meaning "this machine is not plugged into this monitor".
pub const NOT_CONNECTED: u16 = 0;

/// How DeskBridge treats one monitor. Inputs are configured on the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct InputProfile {
    /// The VCP 0x60 input this machine is connected to.
    pub local: u16,
    /// The input "the other machine" used in 0.4 and earlier. Only read by
    /// the migrations; machines without an entry in `inputs` are not
    /// connected to this monitor.
    pub remote: u16,
    /// Input per machine, keyed by fingerprint. `NOT_CONNECTED` = not
    /// plugged into this monitor.
    pub inputs: HashMap<String, u16>,
    /// Whether this monitor switches together with the keyboard and mouse.
    pub enabled: bool,
    /// Optional name shown instead of the model.
    pub label: String,
    /// Saved (brightness, contrast) for the Day and Night presets.
    pub day: Option<(u16, u16)>,
    pub night: Option<(u16, u16)>,
}

impl Default for InputProfile {
    fn default() -> Self {
        // 0x0F = DisplayPort 1, 0x11 = HDMI 1 (typical MCCS values, verify per monitor)
        Self {
            local: 0x0F,
            remote: 0x11,
            inputs: HashMap::new(),
            enabled: true,
            label: String::new(),
            day: None,
            night: None,
        }
    }
}

impl InputProfile {
    /// The input a machine (by fingerprint) is plugged into.
    pub fn input_for(&self, fingerprint: &str) -> u16 {
        self.inputs
            .get(&identity::normalize(fingerprint))
            .copied()
            .unwrap_or(NOT_CONNECTED)
    }

    pub fn set_input_for(&mut self, fingerprint: &str, value: u16) {
        self.inputs.insert(identity::normalize(fingerprint), value);
    }
}

/// A keyboard shortcut: a Windows virtual-key code plus modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkey {
    pub vk: u32,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

impl Default for Hotkey {
    fn default() -> Self {
        Self::key(VK_SCROLL)
    }
}

const VK_SCROLL: u32 = 0x91;

impl Hotkey {
    pub const fn key(vk: u32) -> Self {
        Self {
            vk,
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
        }
    }

    /// Keys offered in the hotkey pickers: rarely used ones first.
    pub const KEYS: &'static [(u32, &'static str)] = &[
        (0x91, "Scroll Lock"),
        (0x13, "Pause"),
        (0x2D, "Insert"),
        (0x7B, "F12"),
        (0x7A, "F11"),
        (0x79, "F10"),
        (0x78, "F9"),
        (0x77, "F8"),
        (0x76, "F7"),
        (0x75, "F6"),
        (0x74, "F5"),
        (0x73, "F4"),
        (0x72, "F3"),
        (0x71, "F2"),
        (0x70, "F1"),
        (0x24, "Home"),
        (0x08, "Backspace"),
        (0x23, "End"),
        (0x21, "Page Up"),
        (0x22, "Page Down"),
        (0xC0, "` (backtick)"),
        (0x31, "1"),
        (0x32, "2"),
        (0x33, "3"),
        (0x34, "4"),
        (0x35, "5"),
        (0x36, "6"),
        (0x37, "7"),
        (0x38, "8"),
        (0x39, "9"),
        (0x60, "Numpad 0"),
        (0x61, "Numpad 1"),
        (0x62, "Numpad 2"),
        (0x63, "Numpad 3"),
    ];

    pub fn key_name(vk: u32) -> String {
        Self::KEYS
            .iter()
            .find(|(k, _)| *k == vk)
            .map(|(_, n)| n.to_string())
            .unwrap_or_else(|| format!("key 0x{vk:02X}"))
    }

    pub fn label(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        if self.win {
            parts.push("Win".to_string());
        }
        parts.push(Self::key_name(self.vk));
        parts.join("+")
    }
}

/// A saved machine on the Machines tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Machine {
    pub name: String,
    /// IP address or host name (the host connects to it).
    pub address: String,
    pub port: u16,
    /// Its certificate fingerprint; this is what the link trusts.
    pub fingerprint: String,
    /// Optional, for Wake-on-LAN.
    pub mac: String,
    /// Host only: connect to this machine whenever the link runs.
    pub connect: bool,
    /// Host only: the side of this desktop the machine sits on, for
    /// screen-edge switching. `None` = hotkey only.
    pub edge: Edge,
    /// Host only: a shortcut that switches straight to this machine.
    pub hotkey: Option<Hotkey>,
    /// Mouse speed on this machine, in percent (PC side).
    pub mouse_speed: u16,
}

impl Default for Machine {
    fn default() -> Self {
        Self {
            name: String::new(),
            address: String::new(),
            port: 45454,
            fingerprint: String::new(),
            mac: String::new(),
            connect: true,
            edge: Edge::None,
            hotkey: None,
            mouse_speed: 100,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Language {
    /// Follow the Windows display language.
    #[default]
    System,
    English,
    Portuguese,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub role: Role,
    /// 0.2 to 0.4: the single machine the link used. Kept for migration.
    pub peer_addr: String,
    pub port: u16,
    /// 0.2 to 0.4: the single paired machine. Kept for migration.
    pub peer_fingerprint: String,
    /// Name shown to the other machines.
    pub machine_name: String,
    /// 0.4 and earlier: one edge for the one machine. Kept for migration.
    pub edge: Edge,
    /// Host: cycles between this PC and the connected machines.
    pub hotkey: Hotkey,
    /// Switch the monitors' inputs whenever keyboard and mouse switch.
    pub switch_monitors: bool,
    /// Copy clipboard text on every switch (files go through the Files tab).
    pub sync_clipboard: bool,
    /// Put windows back where they were when the monitors return.
    pub restore_windows: bool,
    /// Start the link as soon as DeskBridge opens (once it is paired).
    pub auto_start_link: bool,
    /// Look for new releases on GitHub at start and every 6 hours.
    pub check_updates: bool,
    /// Install new releases without asking (never while input is on
    /// another machine).
    pub auto_install_updates: bool,
    /// Keyed by the monitor id reported by DDC enumeration.
    pub profiles: HashMap<String, InputProfile>,
    /// Monitor ids in the order the user arranged them. Monitors switch in
    /// this order, and the Monitors tab lists them this way.
    pub monitor_order: Vec<String>,
    /// Machines saved on the Machines tab.
    pub machines: Vec<Machine>,
    /// Announce this machine on the local network and list the others.
    pub discovery: bool,
    /// The user dismissed the "install DeskBridge" banner.
    pub install_prompt_dismissed: bool,
    pub language: Language,
    /// 0.5 migration ran (per-machine inputs and edges).
    pub migrated_v5: bool,
    /// 0.6 migration ran (no fallback input for unconfigured machines).
    pub migrated_v6: bool,
    /// A short label on screen when the keyboard arrives on this machine.
    pub show_switch_label: bool,
    /// A notice in the corner when files arrive.
    pub notify_files: bool,
    /// Machines appear in Explorer's right-click "Send to" menu.
    pub send_to_menu: bool,
    /// Goes back to the previous machine.
    pub back_hotkey: Option<Hotkey>,
    /// A machine's shortcut wakes it (Wake-on-LAN) when it is offline.
    pub wake_on_shortcut: bool,
    /// Screen edges do nothing while a full-screen app (a game) is in front.
    pub pause_edges_fullscreen: bool,
    /// After a switch, check every monitor and retry the ones that missed it.
    pub repair_switches: bool,
    /// Named sets of monitors that follow the keyboard.
    pub scenes: Vec<Scene>,
    /// The scene in use; empty = each monitor's own checkbox.
    pub active_scene: String,
    /// The setup wizard was finished or skipped.
    pub setup_done: bool,
    /// Dim the monitors that stay on this PC while on another machine.
    pub dim_left: bool,
    /// Brightness for dimmed monitors, in percent of their maximum.
    pub dim_percent: u16,
    /// Mute this machine's sound while the keyboard is elsewhere.
    pub mute_when_away: bool,
    /// Start hidden in the tray.
    pub start_minimised: bool,
    /// Phone remote: serve the remote page on the network.
    pub remote_enabled: bool,
    pub remote_port: u16,
    /// Secret part of the remote's address.
    pub remote_key: String,
    /// Main window position and size: x, y, width, height.
    pub window: Option<[f32; 4]>,
    /// Mini window position: x, y.
    pub mini_window: Option<[f32; 2]>,
}

/// Which monitors switch with the keyboard, e.g. "Both screens" or "AOC only".
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Scene {
    pub name: String,
    /// Monitor ids that follow the keyboard in this scene.
    pub monitors: Vec<String>,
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
            hotkey: Hotkey::default(),
            switch_monitors: true,
            sync_clipboard: true,
            restore_windows: true,
            auto_start_link: true,
            check_updates: true,
            auto_install_updates: false,
            profiles: HashMap::new(),
            monitor_order: Vec::new(),
            machines: Vec::new(),
            discovery: true,
            install_prompt_dismissed: false,
            language: Language::System,
            migrated_v5: false,
            migrated_v6: false,
            show_switch_label: true,
            notify_files: true,
            send_to_menu: true,
            back_hotkey: None,
            wake_on_shortcut: true,
            pause_edges_fullscreen: true,
            repair_switches: true,
            scenes: Vec::new(),
            active_scene: String::new(),
            setup_done: false,
            dim_left: false,
            dim_percent: 20,
            mute_when_away: false,
            start_minimised: false,
            remote_enabled: false,
            remote_port: 45456,
            remote_key: String::new(),
            window: None,
            mini_window: None,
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
            .filter(|(id, p)| self.follows(id, p) && !crate::monitor::is_unidentified(id))
            .collect()
    }

    /// Does this monitor switch with the keyboard (scene, or its checkbox)?
    pub fn follows(&self, id: &str, p: &InputProfile) -> bool {
        match self.scene() {
            Some(sc) => sc.monitors.iter().any(|m| m == id),
            None => p.enabled,
        }
    }

    pub fn scene(&self) -> Option<&Scene> {
        if self.active_scene.is_empty() {
            return None;
        }
        self.scenes.iter().find(|s| s.name == self.active_scene)
    }

    /// The monitor inputs that show `target` (a machine fingerprint, or
    /// `None` for this PC). Monitors that machine is not plugged into are
    /// left out, so they stay where they are.
    pub fn plan_for(&self, target: Option<&str>) -> Plan {
        self.switch_plan()
            .into_iter()
            .map(|(id, p)| {
                let value = match target {
                    None => p.local,
                    Some(fp) => p.input_for(fp),
                };
                (id, value)
            })
            .filter(|(_, v)| *v != NOT_CONNECTED)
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

    pub fn machine_by_fp(&self, fingerprint: &str) -> Option<&Machine> {
        let fp = identity::normalize(fingerprint);
        self.machines
            .iter()
            .find(|m| identity::normalize(&m.fingerprint) == fp)
    }

    pub fn machine_name(&self, fingerprint: &str) -> String {
        self.machine_by_fp(fingerprint)
            .map(|m| m.name.clone())
            .unwrap_or_else(|| "the other machine".into())
    }

    /// Fingerprints the link accepts: every saved machine.
    pub fn trusted_fingerprints(&self) -> Vec<String> {
        self.machines
            .iter()
            .map(|m| identity::normalize(&m.fingerprint))
            .filter(|f| !f.is_empty())
            .collect()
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

    /// Brings older configs up to date:
    /// - 0.2: the single paired peer becomes the first saved machine;
    /// - 0.5: the single "other machine" input and edge move onto that
    ///   machine, so several machines can each have their own;
    /// - unidentified monitors are dropped.
    pub fn migrate(&mut self) {
        if self.machines.is_empty() && !self.peer_fingerprint.trim().is_empty() {
            self.machines.push(Machine {
                name: "Paired machine".into(),
                address: self.peer_addr.clone(),
                port: self.port,
                fingerprint: identity::normalize(&self.peer_fingerprint),
                ..Default::default()
            });
        }
        if !self.migrated_v5 {
            let active = identity::normalize(&self.peer_fingerprint);
            if let Some(m) = self
                .machines
                .iter_mut()
                .find(|m| !active.is_empty() && identity::normalize(&m.fingerprint) == active)
            {
                if m.edge == Edge::None {
                    m.edge = self.edge;
                }
                for p in self.profiles.values_mut() {
                    p.inputs.entry(active.clone()).or_insert(p.remote);
                }
            }
            self.migrated_v5 = true;
        }
        if !self.setup_done && (!self.machines.is_empty() || !self.profiles.is_empty()) {
            // Set up before the wizard existed.
            self.setup_done = true;
        }
        if !self.migrated_v6 {
            // Until 0.6 a machine without its own input used the old "other
            // machine" value. Keep that working for a single laptop.
            if let [m] = self.machines.as_slice() {
                let fp = identity::normalize(&m.fingerprint);
                if !fp.is_empty() {
                    for p in self.profiles.values_mut() {
                        p.inputs.entry(fp.clone()).or_insert(p.remote);
                    }
                }
            }
            self.migrated_v6 = true;
        }
        self.profiles
            .retain(|k, _| !crate::monitor::is_unidentified(k));
        self.monitor_order
            .retain(|k| !crate::monitor::is_unidentified(k));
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
        assert_eq!(cfg.hotkey, Hotkey::key(0x91));
        assert!(cfg.profiles["m1"].enabled, "old profiles stay switched");
    }

    #[test]
    fn migration_moves_the_old_peer_input_and_edge_onto_the_machine() {
        let mut cfg = Config {
            peer_addr: "192.168.1.50".into(),
            peer_fingerprint: "ab:cd".into(),
            edge: Edge::Right,
            ..Default::default()
        };
        cfg.profiles
            .insert("Generic PnP Monitor".into(), InputProfile::default());
        cfg.profiles.insert(
            "24G4ZR".into(),
            InputProfile {
                local: 0x0F,
                remote: 0x12,
                ..Default::default()
            },
        );
        cfg.migrate();
        assert_eq!(cfg.machines.len(), 1);
        assert_eq!(cfg.machines[0].address, "192.168.1.50");
        assert_eq!(cfg.machines[0].edge, Edge::Right);
        assert_eq!(cfg.profiles["24G4ZR"].input_for("AB:CD"), 0x12);
        assert!(!cfg.profiles.contains_key("Generic PnP Monitor"));
        cfg.migrate();
        assert_eq!(cfg.machines.len(), 1, "migration runs once");
    }

    #[test]
    fn scenes_choose_which_monitors_follow() {
        let mut cfg = Config::default();
        cfg.profiles.insert("aoc".into(), InputProfile::default());
        cfg.profiles.insert(
            "lenovo".into(),
            InputProfile {
                enabled: false,
                ..Default::default()
            },
        );
        cfg.monitor_order = vec!["aoc".into(), "lenovo".into()];
        let ids = |c: &Config| {
            c.plan_for(None)
                .into_iter()
                .map(|(k, _)| k)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&cfg), vec!["aoc"]);
        cfg.scenes.push(Scene {
            name: "Both".into(),
            monitors: vec!["lenovo".into(), "aoc".into()],
        });
        cfg.active_scene = "Both".into();
        // The user's monitor order still decides the order.
        assert_eq!(ids(&cfg), vec!["aoc", "lenovo"]);
        cfg.active_scene = "Gone".into();
        assert_eq!(ids(&cfg), vec!["aoc"]);
    }

    #[test]
    fn machines_without_an_input_are_not_connected() {
        let p = InputProfile {
            remote: 0x11,
            ..Default::default()
        };
        assert_eq!(p.input_for("aa"), NOT_CONNECTED);
    }

    #[test]
    fn v6_migration_keeps_a_single_laptop_switching() {
        let mut cfg = Config {
            migrated_v5: true,
            ..Default::default()
        };
        cfg.machines.push(Machine {
            fingerprint: "aa:bb".into(),
            ..Default::default()
        });
        cfg.profiles.insert(
            "aoc".into(),
            InputProfile {
                remote: 0x12,
                ..Default::default()
            },
        );
        cfg.migrate();
        assert_eq!(cfg.profiles["aoc"].input_for("AABB"), 0x12);

        // With two machines nothing is guessed.
        let mut two = Config {
            migrated_v5: true,
            ..Default::default()
        };
        for fp in ["aa", "bb"] {
            two.machines.push(Machine {
                fingerprint: fp.into(),
                ..Default::default()
            });
        }
        two.profiles.insert("aoc".into(), InputProfile::default());
        two.migrate();
        assert_eq!(two.profiles["aoc"].input_for("aa"), NOT_CONNECTED);
    }

    #[test]
    fn plans_pick_each_machines_input_and_skip_unplugged_monitors() {
        let mut cfg = Config::default();
        let mut aoc = InputProfile {
            local: 0x0F,
            ..Default::default()
        };
        aoc.set_input_for("aa", 0x12);
        aoc.set_input_for("bb", 0x11);
        let mut lenovo = InputProfile {
            local: 0x11,
            ..Default::default()
        };
        lenovo.set_input_for("aa", NOT_CONNECTED);
        lenovo.set_input_for("bb", 0x0F);
        cfg.profiles.insert("aoc".into(), aoc);
        cfg.profiles.insert("lenovo".into(), lenovo);
        cfg.monitor_order = vec!["aoc".into(), "lenovo".into()];

        assert_eq!(
            cfg.plan_for(None),
            vec![("aoc".to_string(), 0x0F), ("lenovo".to_string(), 0x11)]
        );
        assert_eq!(cfg.plan_for(Some("AA")), vec![("aoc".to_string(), 0x12)]);
        assert_eq!(
            cfg.plan_for(Some("bb")),
            vec![("aoc".to_string(), 0x11), ("lenovo".to_string(), 0x0F)]
        );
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

    #[test]
    fn hotkey_labels() {
        let hk = Hotkey {
            vk: 0x31,
            ctrl: true,
            alt: true,
            ..Hotkey::key(0)
        };
        assert_eq!(hk.label(), "Ctrl+Alt+1");
        assert_eq!(Hotkey::default().label(), "Scroll Lock");
    }
}
