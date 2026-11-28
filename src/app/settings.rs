//! The Settings tab: link, role, hotkey, behaviour, administrator mode,
//! language and installation.

use eframe::egui;

use super::App;
use crate::config::{Hotkey, Language, Role};
use crate::core::CoreCmd;
use crate::i18n::{self, tr, trf};
use crate::link::LinkStatus;
use crate::{elevate, install, logfile, tray, updater};

/// A key-combination picker. Returns true when it changed.
pub(crate) fn hotkey_editor(ui: &mut egui::Ui, id: impl std::hash::Hash, hk: &mut Hotkey) -> bool {
    let mut changed = false;
    ui.push_id(id, |ui| {
        ui.horizontal(|ui| {
            changed |= ui.checkbox(&mut hk.ctrl, "Ctrl").changed();
            changed |= ui.checkbox(&mut hk.alt, "Alt").changed();
            changed |= ui.checkbox(&mut hk.shift, "Shift").changed();
            changed |= ui.checkbox(&mut hk.win, "Win").changed();
            ui.label("+");
            egui::ComboBox::from_id_salt("key")
                .selected_text(Hotkey::key_name(hk.vk))
                .height(320.0)
                .show_ui(ui, |ui| {
                    for (vk, name) in Hotkey::KEYS {
                        changed |= ui.selectable_value(&mut hk.vk, *vk, *name).changed();
                    }
                });
        });
    });
    changed
}

impl App {
    fn status_text(&self, status: &LinkStatus) -> (egui::Color32, String) {
        match status {
            LinkStatus::Stopped => (egui::Color32::GRAY, tr("Stopped").into()),
            LinkStatus::Listening { port } => (
                egui::Color32::YELLOW,
                trf("Waiting for the PC on port {0}", &[port]),
            ),
            LinkStatus::Connecting { addr } => {
                (egui::Color32::YELLOW, trf("Connecting to {0}...", &[addr]))
            }
            LinkStatus::Connected { peer, version, .. } => (
                egui::Color32::GREEN,
                if version.is_empty() {
                    trf("Connected to {0}", &[peer])
                } else {
                    trf("Connected to {0}, DeskBridge {1}", &[peer, version])
                },
            ),
        }
    }

    pub(super) fn settings_ui(&mut self, ui: &mut egui::Ui) {
        let running = self.running();

        ui.heading(tr("Link"));
        if self.statuses.is_empty() || !running {
            ui.horizontal(|ui| {
                super::dot(ui, egui::Color32::GRAY);
                ui.strong(tr("Stopped"));
            });
        } else {
            let mut keys: Vec<&String> = self.statuses.keys().collect();
            keys.sort();
            for k in keys {
                let (color, text) = self.status_text(&self.statuses[k]);
                ui.horizontal(|ui| {
                    super::dot(ui, color);
                    if self.cfg.role == Role::Host {
                        ui.strong(format!("{}: ", self.cfg.machine_name(k)));
                    }
                    ui.label(text);
                });
            }
        }
        ui.horizontal(|ui| {
            if !running {
                if ui
                    .add_enabled(self.core.is_some(), egui::Button::new(tr("Start")))
                    .clicked()
                {
                    self.apply();
                    self.core(CoreCmd::Start);
                }
            } else if ui.button(tr("Stop")).clicked() {
                self.core(CoreCmd::Stop);
            }
            if running && ui.button(tr("Restart")).clicked() {
                self.apply();
                self.core(CoreCmd::Start);
            }
        });
        ui.separator();

        ui.heading(tr("This machine"));
        let mut save = false;
        ui.add_enabled_ui(!running, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("This machine is:"));
                save |= ui
                    .radio_value(
                        &mut self.cfg.role,
                        Role::Host,
                        tr("the PC with the keyboard and mouse"),
                    )
                    .changed();
                save |= ui
                    .radio_value(&mut self.cfg.role, Role::Client, tr("driven by another PC"))
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label(tr("Name:"));
                save |= ui
                    .text_edit_singleline(&mut self.cfg.machine_name)
                    .lost_focus();
                ui.label(tr("Port:"));
                save |= ui
                    .add(egui::DragValue::new(&mut self.cfg.port).range(1024..=65535))
                    .lost_focus();
            });
        });
        if running {
            ui.weak(tr("Stop the link to change these."));
        }

        if self.cfg.role == Role::Host {
            ui.add_space(6.0);
            ui.label(tr(
                "Switch hotkey (cycles this PC and each connected machine):",
            ));
            if hotkey_editor(ui, "main-hotkey", &mut self.cfg.hotkey) {
                save = true;
            }
            ui.weak(tr(
                "Each machine can also have its own shortcut (Machines tab, Edit). \
                 A combination with Ctrl or Alt is less likely to clash with other apps.",
            ));
        }
        ui.separator();

        ui.heading(tr("When switching"));
        save |= ui
            .checkbox(&mut self.cfg.switch_monitors, tr("Switch monitor inputs"))
            .changed();
        save |= ui
            .checkbox(
                &mut self.cfg.restore_windows,
                tr("Put windows back where they were when the monitors return"),
            )
            .changed();
        save |= ui
            .checkbox(
                &mut self.cfg.sync_clipboard,
                tr("Copy the clipboard (text and copied files)"),
            )
            .changed();
        ui.horizontal(|ui| {
            ui.label(tr("Copied files up to"));
            save |= ui
                .add(
                    egui::DragValue::new(&mut self.cfg.clipboard_files_max_mb)
                        .range(1..=100_000)
                        .suffix(" MB"),
                )
                .lost_focus();
            ui.label(tr(
                "are sent automatically; bigger ones go through the Files tab.",
            ));
        });
        ui.separator();

        ui.heading(tr("Startup"));
        save |= ui
            .checkbox(
                &mut self.cfg.auto_start_link,
                tr("Start the link when DeskBridge opens"),
            )
            .changed();
        if self.tray_ok {
            let mut autostart = self.autostart;
            if ui
                .add_enabled(
                    !self.admin_autostart,
                    egui::Checkbox::new(
                        &mut autostart,
                        tr("Start with Windows (hidden in the tray)"),
                    ),
                )
                .changed()
            {
                match tray::set_autostart(autostart) {
                    Ok(()) => {
                        self.autostart = autostart;
                        self.push_log(if autostart {
                            "DeskBridge will start with Windows".to_string()
                        } else {
                            "DeskBridge will no longer start with Windows".to_string()
                        });
                    }
                    Err(e) => self.push_log(format!("ERROR: {e:#}")),
                }
            }
            ui.weak(tr(
                "Closing the window keeps DeskBridge running in the tray. Quit it from the tray menu.",
            ));
        }
        ui.separator();

        self.admin_ui(ui);
        ui.separator();

        ui.heading(tr("Language"));
        let before = self.cfg.language;
        ui.horizontal(|ui| {
            ui.radio_value(
                &mut self.cfg.language,
                Language::System,
                tr("Same as Windows"),
            );
            ui.radio_value(&mut self.cfg.language, Language::English, "English");
            ui.radio_value(&mut self.cfg.language, Language::Portuguese, "Português");
        });
        if self.cfg.language != before {
            i18n::set_language(self.cfg.language);
            save = true;
        }
        ui.separator();

        self.tab_order_ui(ui);
        ui.separator();

        ui.heading(tr("Bug reports"));
        ui.horizontal(|ui| {
            if ui.button(tr("Open log folder")).clicked() {
                logfile::open_folder();
            }
            ui.weak(tr("Attach deskbridge.log when reporting a problem."));
        });

        if save {
            self.save();
        }
    }

    fn tab_order_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr("Tabs"));
        ui.weak(tr(
            "Drag the tabs at the top of the window, or use the arrows here.",
        ));
        let order = super::tab_order(&self.cfg.tab_order);
        let mut moved = None;
        for (i, t) in order.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(i > 0, egui::Button::new(tr("Move up")).small())
                    .clicked()
                {
                    moved = Some((i, i - 1));
                }
                if ui
                    .add_enabled(
                        i + 1 < order.len(),
                        egui::Button::new(tr("Move down")).small(),
                    )
                    .clicked()
                {
                    moved = Some((i, i + 2));
                }
                ui.label(format!("{}. {}", i + 1, t.title()));
            });
        }
        if ui.button(tr("Reset tab order")).clicked() {
            self.set_tab_order(super::Tab::ALL.to_vec());
        }
        if let Some((from, to)) = moved {
            let mut order = order;
            super::move_tab(&mut order, from, to);
            self.set_tab_order(order);
        }
    }

    fn admin_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr("Administrator mode"));
        if !cfg!(windows) {
            ui.weak(tr("Only available on Windows."));
            return;
        }
        ui.label(tr(
            "Windows blocks typed keys and clicks from reaching windows that run as \
             administrator (Task Manager, installers, admin terminals). Run DeskBridge as \
             administrator on the machine being driven to control those too.",
        ));
        if self.elevated {
            ui.colored_label(
                egui::Color32::GREEN,
                tr("DeskBridge is running as administrator."),
            );
        } else if ui.button(tr("Restart as administrator")).clicked() {
            match elevate::restart_elevated() {
                Ok(()) => std::process::exit(0),
                Err(e) => self.push_log(format!("ERROR: {e:#}")),
            }
        }
        let mut admin_start = self.admin_autostart;
        if ui
            .checkbox(
                &mut admin_start,
                tr("Start with Windows as administrator (no prompt at sign-in)"),
            )
            .changed()
        {
            match elevate::set_autostart(admin_start) {
                Ok(()) => {
                    // The prompt returns before schtasks finishes.
                    std::thread::sleep(std::time::Duration::from_millis(800));
                    self.admin_autostart = elevate::autostart_enabled();
                    if self.admin_autostart && self.autostart {
                        // One way to start is enough.
                        if tray::set_autostart(false).is_ok() {
                            self.autostart = false;
                        }
                    }
                }
                Err(e) => self.push_log(format!("ERROR: {e:#}")),
            }
        }
        ui.weak(tr(
            "Even as administrator, nothing can type on the secure desktop: UAC prompts, \
             Ctrl+Alt+Del and the sign-in screen. Those need the laptop's own keyboard \
             (or a hardware KVM). See Help.",
        ));
    }

    pub(super) fn do_install(&mut self) {
        match install::install(self.install_desktop) {
            Ok(exe) => {
                self.push_log(format!(
                    "Installed to {}; restarting from there",
                    exe.display()
                ));
                // Hand over to the installed copy (it waits for this one to exit).
                updater::restart(&exe, false);
            }
            Err(e) => self.push_log(format!("ERROR: install failed: {e:#}")),
        }
    }

    pub(super) fn installation_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr("Installation"));
        if !cfg!(windows) {
            ui.weak(tr("Installing is only available on Windows."));
            return;
        }
        if self.installed {
            let dir = install::install_dir()
                .map(|d| d.display().to_string())
                .unwrap_or_default();
            ui.label(trf("Installed in {0}.", &[&dir]));
            ui.weak(tr(
                "It is in the Start menu and Windows Search, and in Settings > Apps.",
            ));
            let mut desktop = self.desktop_shortcut;
            if ui.checkbox(&mut desktop, tr("Desktop shortcut")).changed() {
                match install::set_desktop_shortcut(desktop) {
                    Ok(()) => self.desktop_shortcut = desktop,
                    Err(e) => self.push_log(format!("ERROR: {e:#}")),
                }
            }
            if !self.uninstall_armed {
                if ui.button(tr("Uninstall DeskBridge...")).clicked() {
                    self.uninstall_armed = true;
                }
            } else {
                ui.horizontal(|ui| {
                    ui.colored_label(
                        egui::Color32::YELLOW,
                        tr("Remove DeskBridge from this PC? Your settings and pairing are kept."),
                    );
                    if ui.button(tr("Uninstall")).clicked() {
                        match install::uninstall() {
                            Ok(()) => std::process::exit(0),
                            Err(e) => self.push_log(format!("ERROR: uninstall failed: {e:#}")),
                        }
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        self.uninstall_armed = false;
                    }
                });
            }
        } else {
            let here = std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            ui.label(trf("Running from {0} (not installed).", &[&here]));
            ui.weak(tr(
                "Installing copies DeskBridge to your programs folder, adds it to the Start \
                 menu and Windows Search, and to Settings > Apps. No administrator rights \
                 are needed. Your settings are kept.",
            ));
            ui.checkbox(&mut self.install_desktop, tr("Also add a desktop shortcut"));
            if ui.button(tr("Install DeskBridge")).clicked() {
                self.do_install();
            }
        }
    }

    /// A one-time bar offering to install when running from Downloads etc.
    pub(super) fn install_banner(&mut self, ctx: &egui::Context) {
        if !cfg!(windows) || self.installed || self.cfg.install_prompt_dismissed {
            return;
        }
        egui::TopBottomPanel::top("install-banner").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr(
                    "Install DeskBridge to find it in Start and Windows Search.",
                ));
                if ui.button(tr("Install")).clicked() {
                    self.do_install();
                }
                if ui.button(tr("Not now")).clicked() {
                    self.cfg.install_prompt_dismissed = true;
                    self.save();
                }
            });
        });
    }
}
