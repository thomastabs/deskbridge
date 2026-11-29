//! First-run setup: role, pairing, monitor inputs, hotkey, then a health
//! check. Can be run again from Settings.

use eframe::egui;

use super::settings::hotkey_editor;
use super::{App, Tab};
use crate::config::Role;
use crate::core::CoreCmd;
use crate::i18n::{tr, trf};

pub const STEPS: usize = 5;

fn title(step: usize) -> &'static str {
    match step {
        0 => tr("Welcome"),
        1 => tr("Pair the computers"),
        2 => tr("Monitor inputs"),
        3 => tr("Try the hotkey"),
        _ => tr("All set"),
    }
}

impl App {
    pub(super) fn start_wizard(&mut self) {
        self.wizard = Some(0);
    }

    fn finish_wizard(&mut self) {
        self.wizard = None;
        self.cfg.setup_done = true;
        self.tab = Tab::Machines;
        self.save();
    }

    /// Makes sure the link runs, for the steps that need it.
    fn wizard_link(&mut self) {
        if !self.running() && !self.cfg.machines.is_empty() {
            self.apply();
            self.core(CoreCmd::Start);
        }
    }

    pub(super) fn wizard_ui(&mut self, ui: &mut egui::Ui) {
        let Some(step) = self.wizard else {
            return;
        };
        let host = self.cfg.role == Role::Host;
        ui.horizontal(|ui| {
            for i in 0..STEPS {
                let t = format!("{}. {}", i + 1, title(i));
                if i == step {
                    ui.strong(t);
                } else {
                    ui.weak(t);
                }
                if i + 1 < STEPS {
                    ui.weak("-");
                }
            }
        });
        ui.separator();
        let mut next_ok = true;
        egui::ScrollArea::vertical()
            .max_height(ui.available_height() - 44.0)
            .show(ui, |ui| match step {
                0 => {
                    ui.heading(tr("Set up DeskBridge"));
                    ui.label(tr(
                        "A few steps: say what this computer is, pair it with the other one, \
                         tell DeskBridge which monitor inputs to use, and try the hotkey. Do \
                         the same on the other computer.",
                    ));
                    ui.add_space(8.0);
                    ui.label(tr("This computer is:"));
                    let mut save = ui
                        .radio_value(&mut self.cfg.role, Role::Host, tr("the PC with the keyboard and mouse"))
                        .changed();
                    save |= ui
                        .radio_value(&mut self.cfg.role, Role::Client, tr("driven by another PC"))
                        .changed();
                    ui.horizontal(|ui| {
                        ui.label(tr("Name:"));
                        save |= ui.text_edit_singleline(&mut self.cfg.machine_name).lost_focus();
                    });
                    if save {
                        self.save();
                    }
                }
                1 => {
                    ui.label(tr(
                        "Open DeskBridge on the other computer too. It appears below with a \
                         code; check the other computer shows the same code, then press Add. \
                         Do the same over there.",
                    ));
                    ui.add_space(6.0);
                    self.saved_machines_ui(ui);
                    ui.separator();
                    self.discovered_ui(ui);
                    ui.separator();
                    self.add_machine_ui(ui);
                    next_ok = !self.cfg.machines.is_empty();
                    if !next_ok {
                        ui.weak(tr("Add at least one machine to continue (or Skip)."));
                    }
                }
                2 => {
                    if host {
                        ui.label(tr(
                            "For each monitor, pick the input this PC uses and the input the \
                             other computer is plugged into. Show tries one; Test inputs finds \
                             them for you.",
                        ));
                        self.monitors_ui(ui);
                    } else {
                        ui.label(tr(
                            "Nothing to do here: the PC with the keyboard keeps the monitor \
                             inputs and tells this computer what to switch.",
                        ));
                    }
                }
                3 => {
                    self.wizard_link();
                    if host {
                        ui.label(tr("Pick the key that moves the keyboard and mouse between computers:"));
                        if hotkey_editor(ui, "wizard-hotkey", &mut self.cfg.hotkey) {
                            self.save();
                        }
                        ui.add_space(8.0);
                        let switches = self.history.len().saturating_sub(self.wizard_mark);
                        if !self.any_connected() {
                            ui.colored_label(
                                egui::Color32::YELLOW,
                                tr("Waiting for the other computer to connect..."),
                            );
                        } else if switches >= 2 {
                            ui.colored_label(egui::Color32::GREEN, tr("It works: there and back."));
                        } else {
                            ui.label(trf(
                                "Now press {0}: the keyboard, mouse and monitors go to the other computer. Press it again to come back.",
                                &[&self.cfg.hotkey.label()],
                            ));
                        }
                    } else {
                        ui.label(tr(
                            "The link is waiting for the PC. Press the hotkey on the PC to try it.",
                        ));
                        if self.any_connected() {
                            ui.colored_label(egui::Color32::GREEN, tr("Connected to the PC."));
                        }
                    }
                }
                _ => {
                    ui.heading(tr("All set"));
                    ui.label(tr("Here is what DeskBridge checked:"));
                    let findings = self.health.clone().unwrap_or_else(|| self.run_health());
                    self.findings_ui(ui, &findings);
                    if ui.button(tr("Check again")).clicked() {
                        self.run_health();
                    }
                    ui.weak(tr("You can run setup again from Settings."));
                }
            });
        ui.separator();
        ui.horizontal(|ui| {
            if step > 0 && ui.button(tr("Back")).clicked() {
                self.wizard = Some(step - 1);
            }
            if step + 1 < STEPS {
                if ui
                    .add_enabled(next_ok, egui::Button::new(tr("Next")))
                    .clicked()
                {
                    if step + 1 == 3 {
                        self.wizard_mark = self.history.len();
                    }
                    if step + 1 == STEPS - 1 {
                        self.health = None;
                    }
                    self.wizard = Some(step + 1);
                }
            } else if ui.button(tr("Finish")).clicked() {
                self.finish_wizard();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tr("Skip setup")).clicked() {
                    self.finish_wizard();
                }
            });
        });
    }
}
