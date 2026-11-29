//! The Machines tab: this PC, the saved machines with their live status, the
//! ones found on the network, and per-machine actions.

use eframe::egui;

use super::settings::hotkey_editor;
use super::App;
use crate::config::{Hotkey, Machine, Role};
use crate::core::CoreCmd;
use crate::discovery::{self, Beacon, Seen};
use crate::i18n::{tr, trf};
use crate::identity;
use crate::protocol::{Edge, RemoteCommand};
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
            Presence::Connected => tr("connected"),
            Presence::Online => tr("online"),
            Presence::Offline => tr("offline"),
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

impl App {
    /// The latest beacon from a fingerprint, if any.
    fn seen(&self, fingerprint: &str) -> Option<&Seen> {
        self.discovered.get(&identity::normalize(fingerprint))
    }

    fn presence(&self, index: usize) -> Presence {
        let m = &self.cfg.machines[index];
        if self.connected(&m.fingerprint) {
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
            self.any_connected(),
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

    /// Saves, and restarts the link if it is running so it picks up
    /// changed addresses or fingerprints.
    fn restart_link(&mut self) {
        let running = self.running();
        self.save();
        if running {
            self.core(CoreCmd::Start);
        }
    }

    /// The pairing code for this PC and another machine.
    fn pair_code(&self, other: &str) -> Option<String> {
        let me = self.identity.as_ref().ok()?;
        (!identity::normalize(other).is_empty())
            .then(|| identity::pairing_code(&me.fingerprint, other))
    }

    pub(super) fn machines_ui(&mut self, ui: &mut egui::Ui) {
        // Keep "online" accurate while the tab is open.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(2));

        self.this_pc_ui(ui);
        ui.separator();
        self.saved_machines_ui(ui);
        if self.cfg.role == Role::Host {
            self.stats_ui(ui);
        }
        if !self.history.is_empty() {
            ui.collapsing(tr("Recent switches"), |ui| {
                for h in self.history.iter().rev().take(10) {
                    ui.weak(format!("{}  {}", h.when, h.to));
                }
            });
        }
        if self.cfg.role == Role::Host {
            ui.separator();
            self.layout_ui(ui);
        }
        ui.separator();
        self.discovered_ui(ui);
        ui.separator();
        self.add_machine_ui(ui);
    }

    fn this_pc_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr("This PC"));
        egui::Grid::new("this-pc")
            .num_columns(2)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                ui.label(tr("Name"));
                ui.label(&self.cfg.machine_name);
                ui.end_row();
                ui.label(tr("Role"));
                ui.label(match self.cfg.role {
                    Role::Host => tr("Keyboard and mouse are plugged in here"),
                    Role::Client => tr("Driven by another PC"),
                });
                ui.end_row();
                ui.label(tr("Address"));
                ui.label(match &self.local_ip {
                    Some(ip) => trf("{0}, port {1}", &[ip, &self.cfg.port]),
                    None => trf("unknown, port {0}", &[&self.cfg.port]),
                });
                ui.end_row();
                ui.label(tr("Version"));
                ui.label(updater::CURRENT_VERSION);
                ui.end_row();
                ui.label(tr("Fingerprint"));
                ui.horizontal(|ui| {
                    if let Ok(id) = &self.identity {
                        ui.monospace(short(&id.fingerprint));
                        if ui.button(tr("Copy")).clicked() {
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
                tr("Show this PC to other DeskBridge machines on the network"),
            )
            .changed()
        {
            self.cfg.discovery = announce;
            self.save();
            self.sync_discovery();
        }
    }

    pub(super) fn saved_machines_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr("Your machines"));
        if self.cfg.machines.is_empty() {
            ui.weak(tr(
                "None yet. Add one found on the network below, or add it by hand.",
            ));
            return;
        }
        let host = self.cfg.role == Role::Host;
        let mut remove_idx = None;
        let mut save = false;
        let mut relink = false;
        let mut send_to = None;
        let mut preview = None;

        for i in 0..self.cfg.machines.len() {
            let presence = self.presence(i);
            let seen = self.seen(&self.cfg.machines[i].fingerprint).cloned();
            let fp = identity::normalize(&self.cfg.machines[i].fingerprint);
            let active = self.active.as_deref() == Some(fp.as_str());
            ui.push_id(("machine", i), |ui| {
                ui.group(|ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        super::dot(ui, presence.color());
                        let m = &self.cfg.machines[i];
                        let name = if m.name.trim().is_empty() {
                            tr("Unnamed machine")
                        } else {
                            m.name.trim()
                        };
                        ui.strong(name);
                        ui.label(presence.label());
                        if active {
                            ui.colored_label(
                                egui::Color32::LIGHT_BLUE,
                                if host {
                                    tr("keyboard and mouse here")
                                } else {
                                    tr("driving this PC")
                                },
                            );
                        }
                        if host && !m.connect {
                            ui.weak(tr("(not connected automatically)"));
                        }
                    });

                    let m = &self.cfg.machines[i];
                    let mut details = vec![];
                    if !m.address.trim().is_empty() {
                        details.push(format!("{}:{}", m.address.trim(), m.port));
                    } else if let Some(s) = &seen {
                        details.push(trf("seen at {0}", &[&s.ip]));
                    }
                    if let Some(s) = &seen {
                        details.push(format!("DeskBridge {}", s.beacon.version));
                        if s.beacon.version != updater::CURRENT_VERSION {
                            details.push(tr("different version: update both").into());
                        }
                    }
                    if host {
                        let mut how = vec![];
                        if m.edge != Edge::None {
                            how.push(trf(
                                "mouse off the {0} edge",
                                &[&edge_label(m.edge).to_lowercase()],
                            ));
                        }
                        if let Some(hk) = m.hotkey {
                            how.push(hk.label());
                        }
                        if !how.is_empty() {
                            details.push(how.join(", "));
                        }
                    }
                    if let Some(code) = self.pair_code(&m.fingerprint) {
                        details.push(trf("code {0}", &[&code]));
                    }
                    ui.weak(details.join("  ·  "));

                    ui.horizontal_wrapped(|ui| {
                        let connected = presence == Presence::Connected;
                        if host && connected {
                            if active {
                                if ui.button(tr("Take keyboard and mouse back")).clicked() {
                                    self.core(CoreCmd::SwitchTo(None));
                                }
                            } else if ui.button(tr("Use keyboard and mouse here")).clicked() {
                                self.core(CoreCmd::SwitchTo(Some(fp.clone())));
                            }
                            if ui.button(tr("Show its screens")).clicked() {
                                self.core(CoreCmd::ShowScreens(Some(fp.clone())));
                            }
                        }
                        if connected
                            && ui
                                .button(tr("Preview"))
                                .on_hover_text(tr("See its screen in a small window"))
                                .clicked()
                        {
                            preview = Some(fp.clone());
                        }
                        if connected && ui.button(tr("Send files...")).clicked() {
                            send_to = Some(fp.clone());
                        }
                        if connected && ui.button(tr("Lock its screen")).clicked() {
                            self.core(CoreCmd::Remote {
                                fingerprint: fp.clone(),
                                cmd: RemoteCommand::Lock,
                            });
                        }
                        if !self.cfg.machines[i].mac.trim().is_empty()
                            && ui.button(tr("Wake")).clicked()
                        {
                            match wol::wake(&self.cfg.machines[i].mac) {
                                Ok(()) => self.push_log(format!(
                                    "Sent a wake-up packet to {}",
                                    self.cfg.machines[i].name
                                )),
                                Err(e) => self.push_log(format!("ERROR: wake failed: {e:#}")),
                            }
                        }
                        if ui.button(tr("Remove")).clicked() {
                            remove_idx = Some(i);
                        }
                    });

                    ui.collapsing(tr("Edit"), |ui| {
                        let m = &mut self.cfg.machines[i];
                        egui::Grid::new("edit").num_columns(2).show(ui, |ui| {
                            ui.label(tr("Name"));
                            save |= ui.text_edit_singleline(&mut m.name).lost_focus();
                            ui.end_row();
                            ui.label(tr("Address"));
                            relink |= ui.text_edit_singleline(&mut m.address).lost_focus();
                            ui.end_row();
                            ui.label(tr("Port"));
                            relink |= ui
                                .add(egui::DragValue::new(&mut m.port).range(1024..=65535))
                                .lost_focus();
                            ui.end_row();
                            ui.label(tr("MAC (for Wake)"));
                            save |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut m.mac)
                                        .hint_text("AA:BB:CC:DD:EE:FF"),
                                )
                                .lost_focus();
                            ui.end_row();
                            ui.label(tr("Fingerprint"));
                            relink |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut m.fingerprint)
                                        .font(egui::TextStyle::Monospace),
                                )
                                .lost_focus();
                            ui.end_row();
                            if host {
                                ui.label(tr("Connect"));
                                relink |= ui
                                    .checkbox(&mut m.connect, tr("whenever the link runs"))
                                    .changed();
                                ui.end_row();
                                ui.label(tr("Side"));
                                egui::ComboBox::from_id_salt("edge")
                                    .selected_text(edge_label(m.edge))
                                    .show_ui(ui, |ui| {
                                        for e in Edge::ALL {
                                            save |= ui
                                                .selectable_value(&mut m.edge, e, edge_label(e))
                                                .changed();
                                        }
                                    });
                                ui.end_row();
                                ui.label(tr("Mouse speed"));
                                save |= ui
                                    .add(
                                        egui::Slider::new(&mut m.mouse_speed, 50..=200)
                                            .suffix(" %"),
                                    )
                                    .drag_stopped();
                                ui.end_row();
                                ui.label(tr("Shortcut"));
                                ui.horizontal(|ui| {
                                    let mut on = m.hotkey.is_some();
                                    if ui.checkbox(&mut on, "").changed() {
                                        m.hotkey = on.then(|| Hotkey {
                                            vk: 0x31 + i as u32 % 9,
                                            ctrl: true,
                                            alt: true,
                                            ..Hotkey::key(0)
                                        });
                                        save = true;
                                    }
                                    if let Some(hk) = &mut m.hotkey {
                                        save |= hotkey_editor(ui, "hk", hk);
                                    }
                                });
                                ui.end_row();
                            }
                        });
                    });
                });
            });
        }

        if let Some(fp) = preview {
            self.open_preview(fp);
        }
        if let Some(fp) = send_to {
            self.file_target = Some(fp);
            self.tab = super::Tab::Files;
        }
        if let Some(i) = remove_idx {
            let removed = self.cfg.machines.remove(i);
            self.push_log(format!("Removed {}", removed.name));
            self.restart_link();
        } else if relink {
            self.restart_link();
        } else if save {
            self.save();
        }
    }

    pub(super) fn discovered_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr("Found on your network"));
        if !self.cfg.discovery {
            ui.weak(tr(
                "Turn on \"Show this PC to other DeskBridge machines\" above to see them.",
            ));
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
            ui.weak(tr(
                "No other DeskBridge machines right now. Start DeskBridge on the other PC \
                 (same network) and allow it through Windows Firewall.",
            ));
            return;
        }
        let mut add = None;
        for s in &found {
            ui.horizontal(|ui| {
                super::dot(ui, Presence::Online.color());
                ui.strong(&s.beacon.name);
                let role = match s.beacon.role {
                    Role::Host => tr("has a keyboard"),
                    Role::Client => tr("can be driven"),
                };
                ui.weak(format!(
                    "{}  ·  {role}  ·  DeskBridge {}",
                    s.ip, s.beacon.version
                ));
                if let Some(code) = self.pair_code(&s.beacon.fingerprint) {
                    ui.label(trf("code {0}", &[&code]));
                }
                if ui.button(tr("Add")).clicked() {
                    add = Some(s.clone());
                }
            });
        }
        ui.weak(tr(
            "Before adding, check that the other PC shows the same code next to this PC's \
             name. Add each PC on the other one too.",
        ));
        if let Some(s) = add {
            self.cfg.machines.push(Machine {
                name: s.beacon.name.clone(),
                address: s.ip.to_string(),
                port: s.beacon.port,
                fingerprint: identity::normalize(&s.beacon.fingerprint),
                ..Machine::default()
            });
            self.push_log(format!("Added {} ({})", s.beacon.name, s.ip));
            self.restart_link();
        }
    }

    pub(super) fn add_machine_ui(&mut self, ui: &mut egui::Ui) {
        let mut added = false;
        ui.collapsing(tr("Add a machine by hand"), |ui| {
            let m = &mut self.new_machine;
            egui::Grid::new("add-machine")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label(tr("Name"));
                    ui.text_edit_singleline(&mut m.name);
                    ui.end_row();
                    ui.label(tr("Address"));
                    ui.add(egui::TextEdit::singleline(&mut m.address).hint_text("192.168.1.50"));
                    ui.end_row();
                    ui.label(tr("Port"));
                    ui.add(egui::DragValue::new(&mut m.port).range(1024..=65535));
                    ui.end_row();
                    ui.label(tr("Fingerprint"));
                    ui.add(
                        egui::TextEdit::singleline(&mut m.fingerprint)
                            .font(egui::TextStyle::Monospace)
                            .hint_text(tr("copy it from the other PC's Machines tab")),
                    );
                    ui.end_row();
                    ui.label(tr("MAC (optional)"));
                    ui.add(egui::TextEdit::singleline(&mut m.mac).hint_text(tr("for Wake-on-LAN")));
                    ui.end_row();
                });
            let valid = identity::normalize(&m.fingerprint).len() == 95;
            if !m.fingerprint.is_empty() && !valid {
                ui.colored_label(
                    egui::Color32::YELLOW,
                    tr("That does not look like a full fingerprint."),
                );
            }
            if ui
                .add_enabled(valid, egui::Button::new(tr("Add machine")))
                .clicked()
            {
                added = true;
            }
        });
        if added {
            let mut machine = std::mem::take(&mut self.new_machine);
            machine.fingerprint = identity::normalize(&machine.fingerprint);
            if machine.name.trim().is_empty() {
                machine.name = "Machine".into();
            }
            self.push_log(format!("Added {}", machine.name));
            self.cfg.machines.push(machine);
            self.restart_link();
        }
    }
}

fn edge_label(e: Edge) -> &'static str {
    match e {
        Edge::None => tr("None (hotkey only)"),
        Edge::Left => tr("Left"),
        Edge::Right => tr("Right"),
        Edge::Top => tr("Top"),
        Edge::Bottom => tr("Bottom"),
    }
}
