//! The Machines tab: this PC, the saved machines with their live status, the
//! ones found on the network, and per-machine actions.

use eframe::egui;

use super::App;
use crate::config::{Machine, Role};
use crate::core::CoreCmd;
use crate::discovery::{self, Beacon, Seen};
use crate::identity;
use crate::link::LinkStatus;
use crate::protocol::RemoteCommand;
use crate::{updater, wol};

/// How a saved machine looks right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Presence {
    Connected,
    Online,
    Offline,
}

impl Presence {
    fn color(self) -> egui::Color32 {
        match self {
            Presence::Connected => egui::Color32::from_rgb(60, 190, 90),
            Presence::Online => egui::Color32::from_rgb(70, 150, 240),
            Presence::Offline => egui::Color32::GRAY,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Presence::Connected => "connected",
            Presence::Online => "online",
            Presence::Offline => "offline",
        }
    }
}

fn short(fp: &str) -> String {
    let fp = identity::normalize(fp);
    if fp.len() > 17 {
        format!("{}…{}", &fp[..8], &fp[fp.len() - 5..]).replace('…', "...")
    } else {
        fp
    }
}

fn dot(ui: &mut egui::Ui, color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 5.0, color);
}

impl App {
    /// The latest beacon from a fingerprint, if any.
    fn seen(&self, fingerprint: &str) -> Option<&Seen> {
        self.discovered.get(&identity::normalize(fingerprint))
    }

    fn presence(&self, index: usize) -> Presence {
        let m = &self.cfg.machines[index];
        if self.status.is_connected() && self.cfg.active_machine() == Some(index) {
            Presence::Connected
        } else if self.seen(&m.fingerprint).is_some_and(|s| s.online()) {
            Presence::Online
        } else {
            Presence::Offline
        }
    }

    /// What this machine announces on the network.
    pub(super) fn own_beacon(&self) -> Option<Beacon> {
        let id = self.identity.as_ref().ok()?;
        Some(Beacon::new(
            self.cfg.machine_name.clone(),
            id.fingerprint.clone(),
            self.cfg.role,
            self.cfg.port,
            self.status.is_connected(),
        ))
    }

    /// Starts or stops discovery to match the setting.
    pub(super) fn sync_discovery(&mut self) {
        if !self.cfg.discovery {
            self.discovery = None;
            return;
        }
        if let Some(d) = &self.discovery {
            if let Some(b) = self.own_beacon() {
                d.update(|own| *own = b);
            }
            return;
        }
        let Some(beacon) = self.own_beacon() else {
            return;
        };
        let tx = self.disc_tx.clone();
        let ctx = self.ctx.clone();
        match discovery::Discovery::start(beacon, move |seen| {
            let _ = tx.send(seen);
            ctx.request_repaint();
        }) {
            Ok(d) => self.discovery = Some(d),
            Err(e) => self.push_log(format!(
                "Network discovery unavailable (UDP port {}): {e}",
                discovery::DISCOVERY_PORT
            )),
        }
    }

    fn restart_link(&mut self) {
        let running = !matches!(self.status, LinkStatus::Stopped);
        self.save();
        if running {
            self.core(CoreCmd::Stop);
            self.core(CoreCmd::Start);
        }
    }

    pub(super) fn machines_ui(&mut self, ui: &mut egui::Ui) {
        // Keep "online" accurate while the tab is open.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(2));

        self.this_pc_ui(ui);
        ui.separator();
        self.saved_machines_ui(ui);
        ui.separator();
        self.discovered_ui(ui);
        ui.separator();
        self.add_machine_ui(ui);
    }

    fn this_pc_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("This PC");
        egui::Grid::new("this-pc")
            .num_columns(2)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                ui.label("Name");
                ui.label(&self.cfg.machine_name);
                ui.end_row();
                ui.label("Role");
                ui.label(match self.cfg.role {
                    Role::Host => "Host (keyboard and mouse plugged in here)",
                    Role::Client => "Client (receives keyboard and mouse)",
                });
                ui.end_row();
                ui.label("Address");
                ui.label(match &self.local_ip {
                    Some(ip) => format!("{ip}, port {}", self.cfg.port),
                    None => format!("unknown, port {}", self.cfg.port),
                });
                ui.end_row();
                ui.label("Version");
                ui.label(updater::CURRENT_VERSION);
                ui.end_row();
                ui.label("Fingerprint");
                ui.horizontal(|ui| {
                    if let Ok(id) = &self.identity {
                        ui.monospace(short(&id.fingerprint));
                        if ui.button("Copy").clicked() {
                            ui.ctx().copy_text(id.fingerprint.clone());
                        }
                    }
                });
                ui.end_row();
            });
        let mut announce = self.cfg.discovery;
        if ui
            .checkbox(
                &mut announce,
                "Show this PC to other DeskBridge machines on the network",
            )
            .changed()
        {
            self.cfg.discovery = announce;
            self.save();
            self.sync_discovery();
        }
    }

    fn saved_machines_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Your machines");
        if self.cfg.machines.is_empty() {
            ui.weak("None yet. Add one found on the network below, or add it by hand.");
            return;
        }
        let active = self.cfg.active_machine();
        let mut use_idx = None;
        let mut remove_idx = None;
        let mut save = false;

        for i in 0..self.cfg.machines.len() {
            let presence = self.presence(i);
            let seen = self.seen(&self.cfg.machines[i].fingerprint).cloned();
            ui.push_id(("machine", i), |ui| {
                ui.group(|ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        dot(ui, presence.color());
                        let m = &self.cfg.machines[i];
                        let name = if m.name.trim().is_empty() {
                            "Unnamed machine"
                        } else {
                            m.name.trim()
                        };
                        ui.strong(name);
                        ui.label(presence.label());
                        if active == Some(i) {
                            ui.colored_label(egui::Color32::LIGHT_BLUE, "in use");
                        }
                    });

                    let m = &self.cfg.machines[i];
                    let mut details = vec![];
                    if !m.address.trim().is_empty() {
                        details.push(format!("{}:{}", m.address.trim(), m.port));
                    } else if let Some(s) = &seen {
                        details.push(format!("seen at {}", s.ip));
                    }
                    if let Some(s) = &seen {
                        details.push(format!("DeskBridge {}", s.beacon.version));
                        if s.beacon.version != updater::CURRENT_VERSION {
                            details.push("different version: update both".into());
                        }
                    }
                    details.push(format!("fingerprint {}", short(&m.fingerprint)));
                    ui.weak(details.join("  ·  "));

                    ui.horizontal(|ui| {
                        if active != Some(i) && ui.button("Use this machine").clicked() {
                            use_idx = Some(i);
                        }
                        if presence == Presence::Connected && ui.button("Lock its screen").clicked()
                        {
                            self.core(CoreCmd::Remote(RemoteCommand::Lock));
                        }
                        if !self.cfg.machines[i].mac.trim().is_empty()
                            && ui.button("Wake").clicked()
                        {
                            match wol::wake(&self.cfg.machines[i].mac) {
                                Ok(()) => self.push_log(format!(
                                    "Sent a wake-up packet to {}",
                                    self.cfg.machines[i].name
                                )),
                                Err(e) => self.push_log(format!("ERROR: wake failed: {e:#}")),
                            }
                        }
                        if ui.button("Remove").clicked() {
                            remove_idx = Some(i);
                        }
                    });

                    ui.collapsing("Edit", |ui| {
                        let m = &mut self.cfg.machines[i];
                        egui::Grid::new("edit").num_columns(2).show(ui, |ui| {
                            ui.label("Name");
                            save |= ui.text_edit_singleline(&mut m.name).lost_focus();
                            ui.end_row();
                            ui.label("Address");
                            save |= ui.text_edit_singleline(&mut m.address).lost_focus();
                            ui.end_row();
                            ui.label("Port");
                            save |= ui
                                .add(egui::DragValue::new(&mut m.port).range(1024..=65535))
                                .lost_focus();
                            ui.end_row();
                            ui.label("MAC (for Wake)");
                            save |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut m.mac)
                                        .hint_text("AA:BB:CC:DD:EE:FF"),
                                )
                                .lost_focus();
                            ui.end_row();
                            ui.label("Fingerprint");
                            save |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut m.fingerprint)
                                        .font(egui::TextStyle::Monospace),
                                )
                                .lost_focus();
                            ui.end_row();
                        });
                    });
                });
            });
        }

        if let Some(i) = use_idx {
            self.cfg.use_machine(i);
            self.push_log(format!("Link now uses {}", self.cfg.machines[i].name));
            self.restart_link();
        } else if let Some(i) = remove_idx {
            let removed = self.cfg.machines.remove(i);
            if active == Some(i) {
                self.cfg.peer_fingerprint.clear();
                self.core(CoreCmd::Stop);
            }
            self.push_log(format!("Removed {}", removed.name));
            self.save();
        } else if save {
            if let Some(a) = active {
                // Keep the link target in step with edits to the machine in use.
                self.cfg.use_machine(a);
            }
            self.save();
        }
    }

    fn discovered_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Found on your network");
        if !self.cfg.discovery {
            ui.weak("Turn on \"Show this PC to other DeskBridge machines\" above to see them.");
            return;
        }
        let saved: Vec<String> = self
            .cfg
            .machines
            .iter()
            .map(|m| identity::normalize(&m.fingerprint))
            .collect();
        let mut found: Vec<Seen> = self
            .discovered
            .values()
            .filter(|s| s.online() && !saved.contains(&identity::normalize(&s.beacon.fingerprint)))
            .cloned()
            .collect();
        found.sort_by(|a, b| a.beacon.name.cmp(&b.beacon.name));
        if found.is_empty() {
            ui.weak(
                "No other DeskBridge machines right now. Start DeskBridge on the other PC \
                 (same network) and allow it through Windows Firewall.",
            );
            return;
        }
        let mut add = None;
        for s in &found {
            ui.horizontal(|ui| {
                dot(ui, Presence::Online.color());
                ui.strong(&s.beacon.name);
                ui.weak(format!(
                    "{}  ·  {:?}  ·  DeskBridge {}  ·  fingerprint {}",
                    s.ip,
                    s.beacon.role,
                    s.beacon.version,
                    short(&s.beacon.fingerprint)
                ));
                if ui.button("Add").clicked() {
                    add = Some(s.clone());
                }
            });
        }
        ui.weak(
            "Before adding, check that the fingerprint matches the one shown on that PC's \
             Machines tab. Add each PC on the other one too.",
        );
        if let Some(s) = add {
            self.cfg.machines.push(Machine {
                name: s.beacon.name.clone(),
                address: s.ip.to_string(),
                port: s.beacon.port,
                fingerprint: identity::normalize(&s.beacon.fingerprint),
                mac: String::new(),
            });
            if self.cfg.active_machine().is_none() {
                self.cfg.use_machine(self.cfg.machines.len() - 1);
            }
            self.push_log(format!("Added {} ({})", s.beacon.name, s.ip));
            self.save();
        }
    }

    fn add_machine_ui(&mut self, ui: &mut egui::Ui) {
        ui.collapsing("Add a machine by hand", |ui| {
            let m = &mut self.new_machine;
            egui::Grid::new("add-machine")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label("Name");
                    ui.text_edit_singleline(&mut m.name);
                    ui.end_row();
                    ui.label("Address");
                    ui.add(egui::TextEdit::singleline(&mut m.address).hint_text("192.168.1.50"));
                    ui.end_row();
                    ui.label("Port");
                    ui.add(egui::DragValue::new(&mut m.port).range(1024..=65535));
                    ui.end_row();
                    ui.label("Fingerprint");
                    ui.add(
                        egui::TextEdit::singleline(&mut m.fingerprint)
                            .font(egui::TextStyle::Monospace)
                            .hint_text("copy it from the other PC's Machines tab"),
                    );
                    ui.end_row();
                    ui.label("MAC (optional)");
                    ui.add(egui::TextEdit::singleline(&mut m.mac).hint_text("for Wake-on-LAN"));
                    ui.end_row();
                });
            let valid = identity::normalize(&m.fingerprint).len() == 95;
            if !m.fingerprint.is_empty() && !valid {
                ui.colored_label(
                    egui::Color32::YELLOW,
                    "That does not look like a full fingerprint.",
                );
            }
            if ui
                .add_enabled(valid, egui::Button::new("Add machine"))
                .clicked()
            {
                let mut machine = std::mem::take(&mut self.new_machine);
                machine.fingerprint = identity::normalize(&machine.fingerprint);
                if machine.name.trim().is_empty() {
                    machine.name = "Machine".into();
                }
                self.push_log(format!("Added {}", machine.name));
                self.cfg.machines.push(machine);
                if self.cfg.active_machine().is_none() {
                    self.cfg.use_machine(self.cfg.machines.len() - 1);
                }
                self.save();
            }
        });
    }
}
