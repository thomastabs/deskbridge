//! The Files tab: send files and folders, see transfers, open the folder
//! received files go to.

use std::path::PathBuf;

use eframe::egui;

use super::App;
use crate::config::Role;
use crate::core::{human_size, CoreCmd};
use crate::files::{inbox, TransferState};
use crate::i18n::{tr, trf};
use crate::identity;

impl App {
    /// Connected machines files can go to: (fingerprint, name).
    fn file_destinations(&self) -> Vec<(String, String)> {
        self.cfg
            .machines
            .iter()
            .map(|m| (identity::normalize(&m.fingerprint), m.name.clone()))
            .filter(|(fp, _)| self.connected(fp))
            .collect()
    }

    /// Where files go when none is picked: the machine being driven, else
    /// the only connected one.
    fn default_destination(&self) -> Option<String> {
        let dests = self.file_destinations();
        if let Some(t) = &self.file_target {
            if dests.iter().any(|(fp, _)| fp == t) {
                return Some(t.clone());
            }
        }
        if self.cfg.role == Role::Host {
            if let Some(a) = &self.active {
                return Some(a.clone());
            }
        }
        (dests.len() == 1).then(|| dests[0].0.clone())
    }

    pub(super) fn send_paths(&mut self, paths: Vec<PathBuf>) {
        match self.default_destination() {
            Some(fp) => self.core(CoreCmd::SendFiles {
                fingerprint: Some(fp),
                paths,
            }),
            None => self.push_log(tr("Pick a connected machine to send files to first.").into()),
        }
    }

    pub(super) fn files_ui(&mut self, ui: &mut egui::Ui) {
        let dests = self.file_destinations();
        let current = self.default_destination();
        ui.horizontal(|ui| {
            ui.label(tr("Send to:"));
            let name = current
                .as_deref()
                .map(|fp| self.cfg.machine_name(fp))
                .unwrap_or_else(|| tr("(no machine connected)").into());
            egui::ComboBox::from_id_salt("file-target")
                .selected_text(name)
                .show_ui(ui, |ui| {
                    for (fp, n) in &dests {
                        if ui
                            .selectable_label(current.as_deref() == Some(fp), n)
                            .clicked()
                        {
                            self.file_target = Some(fp.clone());
                        }
                    }
                });
        });
        ui.horizontal(|ui| {
            let ok = current.is_some();
            if ui
                .add_enabled(ok, egui::Button::new(tr("Send files...")))
                .clicked()
            {
                if let Some(paths) = pick_files() {
                    self.send_paths(paths);
                }
            }
            if ui
                .add_enabled(ok, egui::Button::new(tr("Send a folder...")))
                .clicked()
            {
                if let Some(paths) = pick_folder() {
                    self.send_paths(paths);
                }
            }
            if ui
                .add_enabled(ok, egui::Button::new(tr("Send a screenshot")))
                .on_hover_text(tr(
                    "Captures all of this machine's screens and sends the picture.",
                ))
                .clicked()
            {
                self.core(CoreCmd::SendScreenshot {
                    fingerprint: current.clone(),
                });
            }
            if ui.button(tr("Open received files")).clicked() {
                let dir = inbox();
                let _ = std::fs::create_dir_all(&dir);
                crate::osd::open_path(&dir);
            }
        });
        ui.weak(tr(
            "You can also drop files on this window. Received files are saved in \
             Downloads\\DeskBridge. Only text is copied with the clipboard.",
        ));
        self.clip_history_ui(ui);
        ui.separator();

        if self.transfers.is_empty() {
            ui.weak(tr("No transfers yet."));
            return;
        }
        let mut cancel = None;
        let mut clear = false;
        ui.horizontal(|ui| {
            ui.strong(tr("Transfers"));
            if ui.button(tr("Clear finished")).clicked() {
                clear = true;
            }
        });
        egui::ScrollArea::vertical().show(ui, |ui| {
            for t in self.transfers.iter().rev() {
                ui.push_id((&t.peer, t.id), |ui| {
                    ui.horizontal(|ui| {
                        let peer = self.cfg.machine_name(&t.peer);
                        let dir = if t.incoming {
                            trf("from {0}", &[&peer])
                        } else {
                            trf("to {0}", &[&peer])
                        };
                        ui.label(format!("{}  ({dir})", t.name));
                        let frac = if t.total == 0 {
                            1.0
                        } else {
                            t.done as f32 / t.total as f32
                        };
                        match &t.state {
                            TransferState::Running => {
                                ui.add(egui::ProgressBar::new(frac).desired_width(160.0).text(
                                    format!("{} / {}", human_size(t.done), human_size(t.total)),
                                ));
                                if ui.small_button(tr("Cancel")).clicked() {
                                    cancel = Some(t.id);
                                }
                            }
                            TransferState::Done => {
                                ui.colored_label(
                                    egui::Color32::GREEN,
                                    trf("done, {0}", &[&human_size(t.total)]),
                                );
                                if let Some(p) = &t.path {
                                    if t.incoming && ui.small_button(tr("Show")).clicked() {
                                        crate::osd::open_path(p);
                                    }
                                }
                            }
                            TransferState::Failed(e) => {
                                ui.colored_label(egui::Color32::YELLOW, trf("failed: {0}", &[e]));
                            }
                        }
                    });
                });
            }
        });
        if let Some(id) = cancel {
            self.core(CoreCmd::CancelTransfer(id));
        }
        if clear {
            self.transfers.retain(|t| t.state == TransferState::Running);
        }
    }
}

#[cfg(windows)]
fn pick_files() -> Option<Vec<PathBuf>> {
    rfd::FileDialog::new().pick_files()
}

#[cfg(windows)]
fn pick_folder() -> Option<Vec<PathBuf>> {
    rfd::FileDialog::new().pick_folders()
}

#[cfg(not(windows))]
fn pick_files() -> Option<Vec<PathBuf>> {
    None
}

#[cfg(not(windows))]
fn pick_folder() -> Option<Vec<PathBuf>> {
    None
}
