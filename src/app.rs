//! The egui front end: Monitors, Link and Log tabs.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender};

use eframe::egui;

use crate::config::{Config, Role};
use crate::monitor::{self, Cmd, Event, MonitorInfo};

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
    tx: Sender<Cmd>,
    rx: Receiver<Event>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let (tx, rx) = monitor::spawn_worker(cc.egui_ctx.clone());
        let _ = tx.send(Cmd::Refresh);
        Self {
            tab: Tab::Monitors,
            cfg: Config::load(),
            monitors: Vec::new(),
            caps: HashMap::new(),
            log: Vec::new(),
            tx,
            rx,
        }
    }

    fn push_log(&mut self, line: String) {
        self.log.push(line);
        if self.log.len() > 300 {
            self.log.remove(0);
        }
    }

    fn poll(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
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
    }

    fn monitors_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("Refresh").clicked() {
                let _ = self.tx.send(Cmd::Refresh);
            }
            if ui.button("All → other machine").clicked() {
                for m in &self.monitors {
                    let p = self.cfg.profiles.get(&m.id).cloned().unwrap_or_default();
                    let _ = self.tx.send(Cmd::SetInput {
                        id: m.id.clone(),
                        value: p.remote,
                    });
                }
            }
            if ui.button("All → this machine").clicked() {
                for m in &self.monitors {
                    let p = self.cfg.profiles.get(&m.id).cloned().unwrap_or_default();
                    let _ = self.tx.send(Cmd::SetInput {
                        id: m.id.clone(),
                        value: p.local,
                    });
                }
            }
            if ui.button("Save config").clicked() {
                match self.cfg.save() {
                    Ok(()) => self.log.push("Config saved".into()),
                    Err(e) => self.log.push(format!("ERROR saving config: {e}")),
                }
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
                ui.group(|ui| {
                    ui.strong(&m.name);
                    ui.weak(format!("id: {}", m.id));
                    match m.current_input {
                        Some(v) => ui.label(format!("Current input (VCP 0x60): {v} (0x{v:02X})")),
                        None => ui.colored_label(
                            egui::Color32::YELLOW,
                            "Input source not readable: DDC/CI off, unsupported, or the \
                             monitor is showing the other machine",
                        ),
                    };
                    ui.horizontal(|ui| {
                        ui.label("This machine input:");
                        ui.add(egui::DragValue::new(&mut p.local).range(0..=255));
                        ui.label("Other machine input:");
                        ui.add(egui::DragValue::new(&mut p.remote).range(0..=255));
                    });
                    ui.horizontal(|ui| {
                        if ui.button("→ other machine").clicked() {
                            let _ = self.tx.send(Cmd::SetInput {
                                id: m.id.clone(),
                                value: p.remote,
                            });
                        }
                        if ui.button("→ this machine").clicked() {
                            let _ = self.tx.send(Cmd::SetInput {
                                id: m.id.clone(),
                                value: p.local,
                            });
                        }
                        if ui.button("Read capabilities").clicked() {
                            let _ = self.tx.send(Cmd::ReadCapabilities { id: m.id.clone() });
                        }
                    });
                    if let Some(text) = self.caps.get(&m.id) {
                        ui.collapsing("Capabilities", |ui| {
                            ui.monospace(text);
                        });
                    }
                });
            }
        });

        ui.separator();
        ui.weak(
            "Common VCP 0x60 values: 15 = DisplayPort 1, 16 = DisplayPort 2, \
             17 = HDMI 1, 18 = HDMI 2. Monitors vary, so check the capabilities string.",
        );
    }

    fn link_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Keyboard & mouse link");
        ui.weak("Not implemented yet (milestone 2). Settings are saved for when it is.");
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Role:");
            ui.radio_value(&mut self.cfg.role, Role::Host, "Host (has the keyboard and mouse)");
            ui.radio_value(&mut self.cfg.role, Role::Client, "Client");
        });
        ui.horizontal(|ui| {
            ui.label("Peer address:");
            ui.text_edit_singleline(&mut self.cfg.peer_addr);
        });
        ui.horizontal(|ui| {
            ui.label("Port:");
            ui.add(egui::DragValue::new(&mut self.cfg.port).range(1024..=65535));
        });
    }

    fn log_ui(&mut self, ui: &mut egui::Ui) {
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
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| match self.tab {
            Tab::Monitors => self.monitors_ui(ui),
            Tab::Link => self.link_ui(ui),
            Tab::Log => self.log_ui(ui),
        });
    }
}
