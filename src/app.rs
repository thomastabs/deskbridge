//! The egui front end: Monitors, Link and Log tabs.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

use eframe::egui;

use crate::config::{Config, Role};
use crate::core::{Core, CoreCmd, UiEvent};
use crate::identity::{self, Identity};
use crate::input::TOGGLE_HOTKEY_NAME;
use crate::link::LinkStatus;
use crate::monitor::{self, Cmd, Event, MonitorInfo};
use crate::protocol::Edge;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Monitors,
    Link,
    Log,
}

pub struct App {
    tab: Tab,
    cfg: Config,
    monitors: Vec<MonitorInfo>,
    caps: HashMap<String, String>,
    log: Vec<String>,
    mon_tx: Sender<Cmd>,
    mon_rx: Receiver<Event>,
    identity: Result<Arc<Identity>, String>,
    core: Option<Core>,
    ui_rx: Receiver<UiEvent>,
    status: LinkStatus,
    remote: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let (mon_tx, mon_rx) = monitor::spawn_worker(cc.egui_ctx.clone());
        let _ = mon_tx.send(Cmd::Refresh);
        let cfg = Config::load();

        let identity = identity::load_or_create(&identity::data_dir())
            .map(Arc::new)
            .map_err(|e| format!("{e:#}"));

        let (ui_tx, ui_rx) = mpsc::channel();
        let core = identity.as_ref().ok().map(|id| {
            let ctx = cc.egui_ctx.clone();
            Core::spawn(id.clone(), cfg.clone(), mon_tx.clone(), move |ev| {
                let _ = ui_tx.send(ev);
                ctx.request_repaint();
            })
        });

        let mut app = Self {
            tab: Tab::Monitors,
            cfg,
            monitors: Vec::new(),
            caps: HashMap::new(),
            log: Vec::new(),
            mon_tx,
            mon_rx,
            identity,
            core,
            ui_rx,
            status: LinkStatus::Stopped,
            remote: false,
        };
        if let Err(e) = &app.identity {
            app.push_log(format!(
                "ERROR: cannot load or create the TLS identity: {e}"
            ));
        }
        app
    }

    fn push_log(&mut self, line: String) {
        self.log.push(line);
        if self.log.len() > 500 {
            self.log.remove(0);
        }
    }

    fn core(&self, cmd: CoreCmd) {
        if let Some(core) = &self.core {
            core.send(cmd);
        }
    }

    fn apply(&mut self) {
        self.core(CoreCmd::Apply(self.cfg.clone()));
    }

    fn save(&mut self) {
        self.apply();
        match self.cfg.save() {
            Ok(()) => self.push_log(format!("Config saved to {}", Config::path().display())),
            Err(e) => self.push_log(format!("ERROR saving config: {e}")),
        }
    }

    fn poll(&mut self) {
        while let Ok(ev) = self.mon_rx.try_recv() {
            match ev {
                Event::Monitors(m) => {
                    self.push_log(format!("Found {} monitor(s)", m.len()));
                    self.monitors = m;
                }
                Event::Capabilities { id, text } => {
                    self.caps.insert(id, text);
                }
                Event::Info(s) => self.push_log(s),
                Event::Error(s) => self.push_log(format!("ERROR: {s}")),
            }
        }
        while let Ok(ev) = self.ui_rx.try_recv() {
            match ev {
                UiEvent::Status(s) => self.status = s,
                UiEvent::Remote(r) => self.remote = r,
                UiEvent::Log(s) => self.push_log(s),
            }
        }
    }

    fn monitors_ui(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        ui.horizontal(|ui| {
            if ui.button("Refresh").clicked() {
                let _ = self.mon_tx.send(Cmd::Refresh);
            }
            if ui.button("All to other machine").clicked() {
                let _ = self.mon_tx.send(Cmd::SwitchAll {
                    to_remote: true,
                    profiles: self.cfg.profiles.clone(),
                    quiet: false,
                });
            }
            if ui.button("All to this machine").clicked() {
                let _ = self.mon_tx.send(Cmd::SwitchAll {
                    to_remote: false,
                    profiles: self.cfg.profiles.clone(),
                    quiet: false,
                });
            }
            if ui.button("Save config").clicked() {
                changed = true;
            }
        });
        ui.separator();

        if self.monitors.is_empty() {
            ui.label(
                "No DDC/CI monitors found yet. Enable DDC/CI in each monitor's on-screen \
                 menu, then press Refresh.",
            );
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            for m in &self.monitors {
                let p = self.cfg.profiles.entry(m.id.clone()).or_default();
                ui.push_id(&m.id, |ui| {
                    ui.group(|ui| {
                        ui.strong(&m.name);
                        if !m.supported_inputs.is_empty() {
                            let list: Vec<String> = m
                                .supported_inputs
                                .iter()
                                .map(|v| format!("0x{v:02X}"))
                                .collect();
                            ui.weak(format!("Inputs it accepts: {}", list.join(", ")));
                        }
                        match m.current_input {
                            Some(v) => {
                                ui.label(format!("Current input (VCP 0x60): {v} (0x{v:02X})"))
                            }
                            None => ui.colored_label(
                                egui::Color32::YELLOW,
                                "Input source not readable: DDC/CI off, unsupported, or the \
                             monitor is showing the other machine",
                            ),
                        };
                        ui.horizontal(|ui| {
                            ui.label("This machine input:");
                            ui.add(
                                egui::DragValue::new(&mut p.local)
                                    .range(0..=255)
                                    .hexadecimal(2, false, true),
                            );
                            ui.label("Other machine input:");
                            ui.add(
                                egui::DragValue::new(&mut p.remote)
                                    .range(0..=255)
                                    .hexadecimal(2, false, true),
                            );
                        });
                        ui.horizontal(|ui| {
                            if ui.button("Switch to other machine").clicked() {
                                let _ = self.mon_tx.send(Cmd::SetInput {
                                    id: m.id.clone(),
                                    value: p.remote,
                                });
                            }
                            if ui.button("Switch to this machine").clicked() {
                                let _ = self.mon_tx.send(Cmd::SetInput {
                                    id: m.id.clone(),
                                    value: p.local,
                                });
                            }
                            if ui.button("Read capabilities").clicked() {
                                let _ =
                                    self.mon_tx.send(Cmd::ReadCapabilities { id: m.id.clone() });
                            }
                        });
                        if let Some(text) = self.caps.get(&m.id) {
                            ui.collapsing("Capabilities", |ui| {
                                ui.monospace(text);
                            });
                        }
                    })
                });
            }
        });

        ui.separator();
        ui.weak(
            "Common VCP 0x60 values: 0x0F = DisplayPort 1, 0x10 = DisplayPort 2, \
             0x11 = HDMI 1, 0x12 = HDMI 2. Monitors vary, so check the capabilities string. \
             Save the config so automatic switching knows these values.",
        );
        if changed {
            self.save();
        }
    }

    fn link_ui(&mut self, ui: &mut egui::Ui) {
        let running = !matches!(self.status, LinkStatus::Stopped);

        // Status line
        ui.horizontal(|ui| {
            let (color, text) = match &self.status {
                LinkStatus::Stopped => (egui::Color32::GRAY, "Stopped".to_string()),
                LinkStatus::Listening { port } => (
                    egui::Color32::YELLOW,
                    format!("Waiting for the host on port {port}"),
                ),
                LinkStatus::Connecting { addr } => {
                    (egui::Color32::YELLOW, format!("Connecting to {addr}..."))
                }
                LinkStatus::Connected { peer } => {
                    (egui::Color32::GREEN, format!("Connected to {peer}"))
                }
            };
            let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 5.0, color);
            ui.strong(text);
        });
        if self.status.is_connected() {
            ui.label(if self.remote {
                "Keyboard and mouse are driving the other machine."
            } else {
                "Keyboard and mouse are on the host."
            });
        }

        ui.horizontal(|ui| {
            if !running {
                if ui
                    .add_enabled(self.core.is_some(), egui::Button::new("Start"))
                    .clicked()
                {
                    self.apply();
                    self.core(CoreCmd::Start);
                }
            } else if ui.button("Stop").clicked() {
                self.core(CoreCmd::Stop);
            }
            if self.cfg.role == Role::Host {
                let label = if self.remote {
                    "Take back keyboard & mouse"
                } else {
                    "Switch to other machine"
                };
                if ui
                    .add_enabled(self.status.is_connected(), egui::Button::new(label))
                    .clicked()
                {
                    self.core(CoreCmd::Toggle);
                }
                ui.weak(format!("Hotkey: {TOGGLE_HOTKEY_NAME}"));
            }
        });
        ui.separator();

        // Pairing
        ui.heading("Pairing");
        match &self.identity {
            Ok(id) => {
                ui.label("This machine's fingerprint (paste it on the other machine):");
                ui.horizontal(|ui| {
                    ui.monospace(&id.fingerprint);
                    if ui.button("Copy").clicked() {
                        ui.ctx().copy_text(id.fingerprint.clone());
                    }
                });
            }
            Err(e) => {
                ui.colored_label(egui::Color32::RED, format!("No TLS identity: {e}"));
            }
        }
        ui.label("Other machine's fingerprint:");
        ui.add(
            egui::TextEdit::singleline(&mut self.cfg.peer_fingerprint)
                .font(egui::TextStyle::Monospace)
                .desired_width(f32::INFINITY),
        );
        let normalized = identity::normalize(&self.cfg.peer_fingerprint);
        if !self.cfg.peer_fingerprint.is_empty() && normalized.len() != 95 {
            ui.colored_label(
                egui::Color32::YELLOW,
                "That does not look like a full fingerprint (32 bytes).",
            );
        }
        ui.separator();

        // Settings
        ui.heading("Settings");
        ui.add_enabled_ui(!running, |ui| {
            ui.horizontal(|ui| {
                ui.label("This machine is the:");
                ui.radio_value(
                    &mut self.cfg.role,
                    Role::Host,
                    "Host (has the keyboard and mouse)",
                );
                ui.radio_value(&mut self.cfg.role, Role::Client, "Client");
            });
            if self.cfg.role == Role::Host {
                ui.horizontal(|ui| {
                    ui.label("Client address:");
                    ui.text_edit_singleline(&mut self.cfg.peer_addr);
                });
            }
            ui.horizontal(|ui| {
                ui.label("Port:");
                ui.add(egui::DragValue::new(&mut self.cfg.port).range(1024..=65535));
            });
            ui.horizontal(|ui| {
                ui.label("Machine name:");
                ui.text_edit_singleline(&mut self.cfg.machine_name);
            });
            if self.cfg.role == Role::Host {
                egui::ComboBox::from_label("Screen edge that switches to the other machine")
                    .selected_text(self.cfg.edge.label())
                    .show_ui(ui, |ui| {
                        for e in Edge::ALL {
                            ui.selectable_value(&mut self.cfg.edge, e, e.label());
                        }
                    });
            }
        });
        if running {
            ui.weak("Stop the link to change these.");
        }
        ui.checkbox(
            &mut self.cfg.switch_monitors,
            "Switch monitor inputs when switching machines",
        );
        ui.checkbox(
            &mut self.cfg.sync_clipboard,
            "Sync clipboard text when switching machines",
        );
        if ui.button("Save config").clicked() {
            self.save();
        }

        ui.separator();
        ui.weak(format!(
            "Press {TOGGLE_HOTKEY_NAME} on the host to switch, and again to come back. \
             Allow DeskBridge through Windows Firewall on the client. Injected input \
             cannot reach UAC prompts, elevated windows or the lock screen."
        ));
    }

    fn log_ui(&mut self, ui: &mut egui::Ui) {
        if ui.button("Clear").clicked() {
            self.log.clear();
        }
        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for line in &self.log {
                    ui.monospace(line);
                }
            });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();

        egui::TopBottomPanel::top("tabs").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Monitors, "Monitors");
                ui.selectable_value(&mut self.tab, Tab::Link, "Link");
                ui.selectable_value(&mut self.tab, Tab::Log, "Log");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (color, text) = match (&self.status, self.remote) {
                        (s, true) if s.is_connected() => {
                            (egui::Color32::LIGHT_BLUE, "on other machine")
                        }
                        (s, false) if s.is_connected() => (egui::Color32::GREEN, "connected"),
                        (LinkStatus::Stopped, _) => (egui::Color32::GRAY, "link off"),
                        _ => (egui::Color32::YELLOW, "waiting"),
                    };
                    ui.colored_label(color, text);
                });
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| match self.tab {
            Tab::Monitors => self.monitors_ui(ui),
            Tab::Link => {
                egui::ScrollArea::vertical().show(ui, |ui| self.link_ui(ui));
            }
            Tab::Log => self.log_ui(ui),
        });
    }
}
