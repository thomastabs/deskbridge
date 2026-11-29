//! Screenshots for the README: `DESKBRIDGE_SHOWCASE=<folder>` starts the
//! window with sample data (two monitors, a laptop, a transfer...), opens
//! each tab in turn, saves a PNG of it and exits. Nothing is saved to the
//! real settings and no connection is made.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;

use super::{App, Switch, Tab};
use crate::config::{Config, Hotkey, InputProfile, Machine, Role, Scene};
use crate::discovery::{Beacon, Seen};
use crate::files::{Progress, TransferState};
use crate::link::LinkStatus;
use crate::monitor::MonitorInfo;
use crate::protocol::Edge;

pub struct Showcase {
    dir: PathBuf,
    shots: Vec<(&'static str, Tab)>,
    step: usize,
    frames: u32,
    requested: bool,
}

/// A made-up fingerprint in the usual format.
fn fingerprint(seed: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(seed.as_bytes())
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

impl Showcase {
    pub fn from_env() -> Option<Showcase> {
        let dir = std::env::var_os("DESKBRIDGE_SHOWCASE")?;
        Some(Showcase {
            dir: PathBuf::from(dir),
            shots: vec![
                ("machines", Tab::Machines),
                ("monitors", Tab::Monitors),
                ("files", Tab::Files),
                ("settings", Tab::Settings),
                ("help", Tab::Help),
                ("setup", Tab::Machines),
                ("health", Tab::Settings),
                // The same tab in Portuguese.
                ("machines-pt", Tab::Machines),
            ],
            step: 0,
            frames: 0,
            requested: false,
        })
    }
}

impl App {
    /// Replaces everything shown with sample data.
    pub(super) fn load_showcase_data(&mut self) {
        let laptop = fingerprint("laptop");
        let office = fingerprint("office");
        let mut cfg = Config {
            role: Role::Host,
            machine_name: "DESKTOP-PC".into(),
            auto_start_link: false,
            install_prompt_dismissed: true,
            back_hotkey: Some(Hotkey {
                vk: 0x08,
                ctrl: true,
                alt: true,
                ..Hotkey::key(0)
            }),
            ..Config::default()
        };
        cfg.machines.push(Machine {
            name: "LAPTOP".into(),
            address: "192.168.1.50".into(),
            port: 45454,
            fingerprint: laptop.clone(),
            mac: "3C:52:82:1A:9F:40".into(),
            edge: Edge::Right,
            hotkey: Some(Hotkey {
                vk: 0x31,
                ctrl: true,
                alt: true,
                ..Hotkey::key(0)
            }),
            ..Machine::default()
        });
        let mut aoc = InputProfile {
            local: 0x0F,
            label: "Main".into(),
            day: Some((80, 50)),
            night: Some((25, 45)),
            ..InputProfile::default()
        };
        aoc.set_input_for(&laptop, 0x11);
        let mut lenovo = InputProfile {
            local: 0x11,
            label: "Side".into(),
            ..InputProfile::default()
        };
        lenovo.set_input_for(&laptop, 0x0F);
        cfg.profiles.insert("AOC 24G4ZR".into(), aoc);
        cfg.profiles.insert("LEN E24-29".into(), lenovo);
        cfg.monitor_order = vec!["AOC 24G4ZR".into(), "LEN E24-29".into()];
        cfg.scenes.push(Scene {
            name: "AOC only".into(),
            monitors: vec!["AOC 24G4ZR".into()],
        });
        cfg.migrated_v5 = true;
        cfg.migrated_v6 = true;
        self.cfg = cfg;

        self.monitors = vec![
            MonitorInfo {
                id: "AOC 24G4ZR".into(),
                name: "AOC 24G4ZR".into(),
                current_input: Some(0x0F),
                supported_inputs: vec![0x0F, 0x11, 0x12],
                brightness: Some((80, 100)),
                contrast: Some((50, 100)),
            },
            MonitorInfo {
                id: "LEN E24-29".into(),
                name: "LEN E24-29".into(),
                current_input: Some(0x11),
                supported_inputs: vec![0x01, 0x11],
                brightness: Some((70, 100)),
                contrast: Some((75, 100)),
            },
        ];
        self.statuses = HashMap::from([(
            laptop.clone(),
            LinkStatus::Connected {
                peer: "LAPTOP (192.168.1.50)".into(),
                version: crate::updater::CURRENT_VERSION.into(),
                fingerprint: laptop.clone(),
            },
        )]);
        let seen = |name: &str, fp: &str, ip: [u8; 4], role| Seen {
            beacon: Beacon::new(name.into(), fp.into(), role, 45454, false),
            ip: std::net::IpAddr::from(ip),
            at: Instant::now() + Duration::from_secs(3600),
        };
        self.discovered = HashMap::from([
            (
                laptop.clone(),
                seen("LAPTOP", &laptop, [192, 168, 1, 50], Role::Client),
            ),
            (
                office.clone(),
                seen("MEETING-ROOM", &office, [192, 168, 1, 64], Role::Client),
            ),
        ]);
        self.local_ip = Some(std::net::IpAddr::from([192, 168, 1, 20]));
        self.history = vec![
            Switch {
                when: "09:12:40".into(),
                to: "LAPTOP".into(),
            },
            Switch {
                when: "12:30:05".into(),
                to: "DESKTOP-PC".into(),
            },
        ];
        let downloads = crate::files::inbox();
        self.transfers = vec![
            Progress {
                id: 1,
                peer: laptop.clone(),
                name: "Q4 report.pdf".into(),
                incoming: true,
                done: 2_400_000,
                total: 2_400_000,
                state: TransferState::Done,
                path: Some(downloads.join("Q4 report.pdf")),
            },
            Progress {
                id: 2,
                peer: laptop.clone(),
                name: "photos/holiday.zip".into(),
                incoming: false,
                done: 61_000_000,
                total: 148_000_000,
                state: TransferState::Running,
                path: None,
            },
        ];
        self.file_target = Some(laptop.clone());
        if let Some(core) = &self.core {
            if let Ok(mut h) = core.clips.lock() {
                h.push("git push origin main", "DESKTOP-PC", "09:41");
                h.push(
                    "https://teams.microsoft.com/l/meetup-join/...",
                    "LAPTOP",
                    "10:02",
                );
                h.push(
                    "Ticket OPS-1432: monitor input switching",
                    "LAPTOP",
                    "11:15",
                );
            }
            if let Ok(mut st) = core.stats.lock() {
                let today = chrono::Local::now()
                    .date_naive()
                    .format("%Y-%m-%d")
                    .to_string();
                let day = st.days.entry(today).or_default();
                day.insert(crate::stats::HERE.into(), 2 * 3600 + 25 * 60);
                day.insert(laptop.clone(), 5 * 3600 + 10 * 60);
            }
        }
        self.log = [
            "Found 2 monitor(s)",
            "keyboard and mouse capture ready (Scroll Lock cycles, Ctrl+Alt+1 = LAPTOP)",
            "LAPTOP: connected (DeskBridge 0.7.0)",
            "AOC 24G4ZR: switched to HDMI 1 (0x11)",
            "LEN E24-29: switched to DisplayPort 1 (0x0F)",
            "keyboard and mouse: LAPTOP",
            "keyboard and mouse: this PC",
            "restored 9 of 9 window positions",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
    }

    /// Steps through the tabs, saving a screenshot of each. Returns true
    /// while it is running.
    pub(super) fn run_showcase(&mut self, ctx: &egui::Context) -> bool {
        let Some(sc) = &self.showcase else {
            return false;
        };
        let Some((name, tab)) = sc.shots.get(sc.step).cloned() else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            std::process::exit(0);
        };
        self.tab = tab;
        self.wizard = (name == "setup").then_some(1);
        if name == "health" && self.health.is_none() {
            self.run_health();
        }
        let Some(sc) = &mut self.showcase else {
            return false;
        };
        crate::i18n::set_language(if name.ends_with("-pt") {
            crate::config::Language::Portuguese
        } else {
            crate::config::Language::English
        });
        let image = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = image {
            let img = crate::desktop::Image {
                width: image.size[0] as u32,
                height: image.size[1] as u32,
                rgba: image.as_raw().to_vec(),
            };
            let _ = std::fs::create_dir_all(&sc.dir);
            let path = sc.dir.join(format!("{name}.png"));
            if let Err(e) = crate::desktop::save_png(&img, &path) {
                eprintln!("{}: {e:#}", path.display());
            }
            sc.step += 1;
            sc.frames = 0;
            sc.requested = false;
        } else {
            sc.frames += 1;
            // A few frames for layout and fonts to settle.
            if sc.frames > 8 && !sc.requested {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
                sc.requested = true;
            }
        }
        ctx.request_repaint();
        true
    }
}
