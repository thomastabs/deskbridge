//! The egui front end: Monitors, Machines, Link, Updates, Log and Help tabs.

mod help;
mod machines;

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::config::{Config, Machine, Role};
use crate::core::{Core, CoreCmd, UiEvent};
use crate::discovery::{self, Discovery, Seen};
use crate::identity::{self, Identity};
use crate::input::TOGGLE_HOTKEY_NAME;
use crate::install;
use crate::link::LinkStatus;
use crate::monitor::{self, Cmd, Event, MonitorInfo};
use crate::protocol::Edge;
use crate::tray::{self, TrayAction, TrayState};
use crate::updater::{self, UpdateCmd, UpdateGuards, UpdateState};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Monitors,
    Machines,
    Link,
    Updates,
    Log,
    Help,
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
    /// Native window handle, for showing and hiding from the tray.
    hwnd: isize,
    /// True when the tray icon exists, so closing the window hides it instead.
    tray_ok: bool,
    autostart: bool,
    update_tx: Sender<UpdateCmd>,
    update_rx: Receiver<UpdateState>,
    update_state: UpdateState,
    guards: UpdateGuards,
    ctx: egui::Context,
    discovery: Option<Discovery>,
    disc_tx: Sender<Seen>,
    disc_rx: Receiver<Seen>,
    /// Latest beacon per fingerprint.
    discovered: HashMap<String, Seen>,
    local_ip: Option<IpAddr>,
    new_machine: Machine,
    installed: bool,
    install_desktop: bool,
    desktop_shortcut: bool,
    uninstall_armed: bool,
    help_filter: String,
}

fn tray_state(status: &LinkStatus, remote: bool) -> TrayState {
    match status {
        LinkStatus::Stopped => TrayState::Off,
        LinkStatus::Connected { .. } if remote => TrayState::Remote,
        LinkStatus::Connected { .. } => TrayState::Connected,
        _ => TrayState::Waiting,
    }
}

fn window_handle(cc: &eframe::CreationContext<'_>) -> isize {
    match cc.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(w)) => w.hwnd.get(),
        _ => 0,
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, background: bool) -> Self {
        let (mon_tx, mon_rx) = monitor::spawn_worker(cc.egui_ctx.clone());
        let _ = mon_tx.send(Cmd::Refresh);
        let cfg = Config::load();

        let identity = identity::load_or_create(&identity::data_dir())
            .map(Arc::new)
            .map_err(|e| format!("{e:#}"));

        let hwnd = window_handle(cc);
        let (tray_handle, tray_rx) = tray::channel();

        let guards = UpdateGuards::default();
        guards.hidden.store(background, Ordering::SeqCst);

        let (ui_tx, ui_rx) = mpsc::channel();
        let core = identity.as_ref().ok().map(|id| {
            let ctx = cc.egui_ctx.clone();
            let tray_handle = tray_handle.clone();
            let busy = guards.busy.clone();
            // The controller reports here even while the window is hidden,
            // so the tray icon always shows the real state.
            let state = Mutex::new((LinkStatus::Stopped, false));
            Core::spawn(id.clone(), cfg.clone(), mon_tx.clone(), move |ev| {
                if let Ok(mut st) = state.lock() {
                    match &ev {
                        UiEvent::Status(s) => st.0 = s.clone(),
                        UiEvent::Remote(r) => {
                            st.1 = *r;
                            busy.store(*r, Ordering::SeqCst);
                        }
                        UiEvent::Log(_) => {}
                    }
                    tray_handle.set_state(tray_state(&st.0, st.1));
                }
                let _ = ui_tx.send(ev);
                ctx.request_repaint();
            })
        });

        let (update_state_tx, update_rx) = mpsc::channel();
        let update_tx = {
            let ctx = cc.egui_ctx.clone();
            let tray_handle = tray_handle.clone();
            updater::spawn_worker(
                cfg.check_updates,
                cfg.auto_install_updates,
                guards.clone(),
                move |state| {
                    tray_handle.set_update(match &state {
                        UpdateState::Available(r) => Some(r.version.clone()),
                        _ => None,
                    });
                    let _ = update_state_tx.send(state);
                    ctx.request_repaint();
                },
            )
        };

        let tray_result = {
            let core = core.clone();
            let ctx = cc.egui_ctx.clone();
            let update_tx = update_tx.clone();
            let hidden = guards.hidden.clone();
            tray::spawn(tray_rx, move |action| match action {
                TrayAction::Show => {
                    tray::show_window(hwnd);
                    hidden.store(false, Ordering::SeqCst);
                    ctx.request_repaint();
                }
                TrayAction::InstallUpdate => {
                    let _ = update_tx.send(UpdateCmd::Install);
                }
                TrayAction::Toggle => {
                    if let Some(c) = &core {
                        c.send(CoreCmd::Toggle);
                    }
                }
                // Hooks, sockets and the tray are all released by the OS.
                TrayAction::Quit => std::process::exit(0),
            })
        };

        let (disc_tx, disc_rx) = mpsc::channel();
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
            hwnd,
            tray_ok: tray_result.is_ok(),
            autostart: tray::autostart_enabled(),
            update_tx,
            update_rx,
            update_state: UpdateState::Idle,
            guards,
            ctx: cc.egui_ctx.clone(),
            discovery: None,
            disc_tx,
            disc_rx,
            discovered: HashMap::new(),
            local_ip: discovery::local_ip(),
            new_machine: Machine::default(),
            installed: install::running_installed(),
            install_desktop: false,
            desktop_shortcut: install::has_desktop_shortcut(),
            uninstall_armed: false,
            help_filter: String::new(),
        };
        // First run (nothing configured yet): open on the guide.
        if app.cfg.profiles.is_empty() && app.cfg.machines.is_empty() {
            app.tab = Tab::Help;
        }
        app.sync_discovery();
        if let Err(e) = &app.identity {
            app.push_log(format!(
                "ERROR: cannot load or create the TLS identity: {e}"
            ));
        }
        match tray_result {
            Ok(()) => {}
            Err(e) => {
                app.push_log(format!("No tray icon: {e:#}"));
                // Without a tray there is no way back to a hidden window.
                if background {
                    tray::show_window(hwnd);
                    app.guards.hidden.store(false, Ordering::SeqCst);
                }
            }
        }
        if app.cfg.auto_start_link && !app.cfg.peer_fingerprint.trim().is_empty() {
            app.core(CoreCmd::Start);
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
        self.sync_discovery();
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
        while let Ok(state) = self.update_rx.try_recv() {
            match &state {
                UpdateState::Available(r) => {
                    self.push_log(format!("Update available: DeskBridge {}", r.version))
                }
                UpdateState::Installing(v) => {
                    self.push_log(format!("Installing DeskBridge {v}..."))
                }
                UpdateState::Failed(e) => {
                    self.push_log(format!("Update check or install failed: {e}"))
                }
                _ => {}
            }
            self.update_state = state;
        }
        while let Ok(seen) = self.disc_rx.try_recv() {
            self.discovered
                .insert(crate::identity::normalize(&seen.beacon.fingerprint), seen);
        }
        while let Ok(ev) = self.ui_rx.try_recv() {
            match ev {
                UiEvent::Status(s) => {
                    let connected = s.is_connected();
                    self.status = s;
                    if let Some(d) = &self.discovery {
                        d.update(|b| b.connected = connected);
                    }
                }
                UiEvent::Remote(r) => self.remote = r,
                UiEvent::Log(s) => self.push_log(s),
            }
        }
    }

    /// Detected monitors, in the user's order (new ones at the end).
    fn ordered_monitors(&self) -> Vec<MonitorInfo> {
        let mut list = self.monitors.clone();
        let pos = |id: &str| {
            self.cfg
                .monitor_order
                .iter()
                .position(|x| x == id)
                .unwrap_or(usize::MAX)
        };
        list.sort_by_key(|m| pos(&m.id));
        list
    }

    fn monitors_ui(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        ui.horizontal(|ui| {
            if ui.button("Refresh").clicked() {
                let _ = self.mon_tx.send(Cmd::Refresh);
            }
            if ui
                .button("Switch ticked monitors to other machine")
                .clicked()
            {
                let _ = self.mon_tx.send(Cmd::SwitchAll {
                    to_remote: true,
                    plan: self.cfg.switch_plan(),
                    quiet: false,
                });
            }
            if ui
                .button("Switch ticked monitors to this machine")
                .clicked()
            {
                let _ = self.mon_tx.send(Cmd::SwitchAll {
                    to_remote: false,
                    plan: self.cfg.switch_plan(),
                    quiet: false,
                });
            }
            if ui.button("Save config").clicked() {
                changed = true;
            }
        });
        ui.weak(
            "Tick \"Switch with keyboard & mouse\" on the monitors the other machine is \
             plugged into. Monitors switch in the order shown here.",
        );
        ui.separator();

        if self.monitors.is_empty() {
            ui.label(
                "No DDC/CI monitors found yet. Enable DDC/CI in each monitor's on-screen \
                 menu, then press Refresh.",
            );
        }

        let ordered = self.ordered_monitors();
        let known: Vec<String> = ordered.iter().map(|m| m.id.clone()).collect();
        let count = ordered.len();
        let mut move_req: Option<(String, isize)> = None;

        let mut forget: Option<String> = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (i, m) in ordered.iter().enumerate() {
                if monitor::is_unidentified(&m.id) {
                    ui.group(|ui| {
                        ui.set_min_width(ui.available_width());
                        ui.strong(format!("{}. Unidentified monitor", i + 1));
                        ui.colored_label(
                            egui::Color32::YELLOW,
                            "Windows did not return this monitor's model, so it cannot be \
                             configured. Make sure DDC/CI is on in its menu and that it is \
                             showing this machine, then press Refresh.",
                        );
                    });
                    continue;
                }
                let p = self.cfg.profiles.entry(m.id.clone()).or_default();
                ui.push_id(&m.id, |ui| {
                    ui.group(|ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let title = if p.label.trim().is_empty() {
                                m.name.clone()
                            } else {
                                format!("{} ({})", p.label.trim(), m.name)
                            };
                            ui.strong(format!("{}. {title}", i + 1));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add_enabled(i + 1 < count, egui::Button::new("Move down")).clicked() {
                                    move_req = Some((m.id.clone(), 1));
                                }
                                if ui.add_enabled(i > 0, egui::Button::new("Move up")).clicked() {
                                    move_req = Some((m.id.clone(), -1));
                                }
                            });
                        });
                        ui.horizontal(|ui| {
                            changed |= ui.checkbox(&mut p.enabled, "Switch with keyboard & mouse").changed();
                            ui.label("Name:");
                            changed |= ui
                                .add(egui::TextEdit::singleline(&mut p.label).hint_text(&m.name).desired_width(160.0))
                                .lost_focus();
                        });
                        match m.current_input {
                            Some(v) => ui.label(format!("Showing: {}", monitor::input_name(v))),
                            None => ui.colored_label(
                                egui::Color32::YELLOW,
                                "Current input not readable (DDC/CI off, or the monitor is busy switching)",
                            ),
                        };
                        let current: Vec<u16> = m.current_input.into_iter().chain([p.local, p.remote]).collect();
                        let choices = monitor::input_choices(&m.supported_inputs, &current);
                        let label_for = |v: u16| {
                            let listed = m.supported_inputs.contains(&v);
                            if listed || m.supported_inputs.is_empty() {
                                monitor::input_name(v)
                            } else {
                                format!("{} (not listed)", monitor::input_name(v))
                            }
                        };
                        ui.horizontal(|ui| {
                            ui.label("This machine is on:");
                            egui::ComboBox::from_id_salt("local")
                                .selected_text(monitor::input_name(p.local))
                                .show_ui(ui, |ui| {
                                    for v in &choices {
                                        changed |= ui.selectable_value(&mut p.local, *v, label_for(*v)).changed();
                                    }
                                });
                            ui.label("Other machine is on:");
                            egui::ComboBox::from_id_salt("remote")
                                .selected_text(monitor::input_name(p.remote))
                                .show_ui(ui, |ui| {
                                    for v in &choices {
                                        changed |= ui.selectable_value(&mut p.remote, *v, label_for(*v)).changed();
                                    }
                                });
                        });
                        if p.local == p.remote {
                            ui.colored_label(egui::Color32::YELLOW, "Both machines are set to the same input.");
                        }
                        ui.horizontal(|ui| {
                            if ui.button("Switch to other machine").clicked() {
                                let _ = self.mon_tx.send(Cmd::SetInput { id: m.id.clone(), value: p.remote });
                            }
                            if ui.button("Switch to this machine").clicked() {
                                let _ = self.mon_tx.send(Cmd::SetInput { id: m.id.clone(), value: p.local });
                            }
                            if ui.button("Read capabilities").clicked() {
                                let _ = self.mon_tx.send(Cmd::ReadCapabilities { id: m.id.clone() });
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

            // Saved monitors that are not detected right now.
            let mut missing: Vec<String> = self
                .cfg
                .profiles
                .keys()
                .filter(|k| !known.contains(k))
                .cloned()
                .collect();
            missing.sort();
            if !missing.is_empty() {
                ui.add_space(6.0);
                ui.strong("Saved monitors not detected right now");
                ui.weak(
                    "A monitor showing the other machine disappears from Windows until it \
                     comes back. Forget the ones you no longer use.",
                );
                for id in missing {
                    ui.horizontal(|ui| {
                        let p = self.cfg.profiles.get(&id).cloned().unwrap_or_default();
                        let label = if p.label.trim().is_empty() { id.clone() } else { format!("{} ({id})", p.label) };
                        ui.label(label);
                        if ui.button("Forget").clicked() {
                            forget = Some(id.clone());
                        }
                    });
                }
            }
        });

        if let Some(id) = forget {
            self.cfg.profiles.remove(&id);
            self.cfg.monitor_order.retain(|x| x != &id);
            changed = true;
        }
        if let Some((id, delta)) = move_req {
            self.cfg.move_monitor(&known, &id, delta);
            changed = true;
        }

        ui.separator();
        ui.weak(
            "Inputs marked \"not listed\" are not in the monitor's capabilities string; \
             some monitors accept them anyway.",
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
                LinkStatus::Connected { peer, version } => (
                    egui::Color32::GREEN,
                    if version.is_empty() {
                        format!("Connected to {peer}")
                    } else {
                        format!("Connected to {peer}, DeskBridge {version}")
                    },
                ),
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
        ui.checkbox(
            &mut self.cfg.auto_start_link,
            "Start the link when DeskBridge opens",
        );
        if self.tray_ok {
            let mut autostart = self.autostart;
            if ui
                .checkbox(&mut autostart, "Start with Windows (hidden in the tray)")
                .changed()
            {
                match tray::set_autostart(autostart) {
                    Ok(()) => {
                        self.autostart = autostart;
                        self.push_log(if autostart {
                            "DeskBridge will start with Windows from this folder".to_string()
                        } else {
                            "DeskBridge will no longer start with Windows".to_string()
                        });
                    }
                    Err(e) => self.push_log(format!("ERROR: {e:#}")),
                }
            }
            ui.weak(
                "Closing the window keeps DeskBridge running in the tray. \
                 Quit it from the tray menu.",
            );
        }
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

    fn do_install(&mut self) {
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

    fn installation_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Installation");
        if !cfg!(windows) {
            ui.weak("Installing is only available on Windows.");
            return;
        }
        if self.installed {
            let dir = install::install_dir()
                .map(|d| d.display().to_string())
                .unwrap_or_default();
            ui.label(format!("Installed in {dir}."));
            ui.weak("It is in the Start menu and Windows Search, and in Settings > Apps.");
            let mut desktop = self.desktop_shortcut;
            if ui.checkbox(&mut desktop, "Desktop shortcut").changed() {
                match install::set_desktop_shortcut(desktop) {
                    Ok(()) => self.desktop_shortcut = desktop,
                    Err(e) => self.push_log(format!("ERROR: {e:#}")),
                }
            }
            if !self.uninstall_armed {
                if ui.button("Uninstall DeskBridge...").clicked() {
                    self.uninstall_armed = true;
                }
            } else {
                ui.horizontal(|ui| {
                    ui.colored_label(
                        egui::Color32::YELLOW,
                        "Remove DeskBridge from this PC? Your settings and pairing are kept.",
                    );
                    if ui.button("Uninstall").clicked() {
                        match install::uninstall() {
                            Ok(()) => std::process::exit(0),
                            Err(e) => self.push_log(format!("ERROR: uninstall failed: {e:#}")),
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        self.uninstall_armed = false;
                    }
                });
            }
        } else {
            let here = std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            ui.label(format!("Running from {here} (not installed)."));
            ui.weak(
                "Installing copies DeskBridge to your programs folder, adds it to the Start \
                 menu and Windows Search, and to Settings > Apps. No administrator rights \
                 are needed. Your settings are kept.",
            );
            ui.checkbox(&mut self.install_desktop, "Also add a desktop shortcut");
            if ui.button("Install DeskBridge").clicked() {
                self.do_install();
            }
        }
    }

    /// A one-time bar offering to install when running from Downloads etc.
    fn install_banner(&mut self, ctx: &egui::Context) {
        if !cfg!(windows) || self.installed || self.cfg.install_prompt_dismissed {
            return;
        }
        egui::TopBottomPanel::top("install-banner").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Install DeskBridge to find it in Start and Windows Search.");
                if ui.button("Install").clicked() {
                    self.do_install();
                }
                if ui.button("Not now").clicked() {
                    self.cfg.install_prompt_dismissed = true;
                    self.save();
                }
            });
        });
    }

    fn updates_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading(format!("DeskBridge {}", updater::CURRENT_VERSION));
        ui.add_space(4.0);
        let busy = matches!(
            self.update_state,
            UpdateState::Checking | UpdateState::Installing(_)
        );
        match &self.update_state {
            UpdateState::Idle => ui.label("Not checked yet."),
            UpdateState::Checking => ui.label("Checking GitHub for a new release..."),
            UpdateState::UpToDate => ui.label("You have the latest version."),
            UpdateState::Available(r) => ui.colored_label(
                egui::Color32::LIGHT_BLUE,
                format!("Version {} is available.", r.version),
            ),
            UpdateState::Installing(v) => ui.label(format!(
                "Downloading and installing {v}. DeskBridge will restart."
            )),
            UpdateState::Failed(e) => {
                ui.colored_label(egui::Color32::YELLOW, format!("Last attempt failed: {e}"))
            }
        };
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!busy, egui::Button::new("Check now"))
                .clicked()
            {
                let _ = self.update_tx.send(UpdateCmd::CheckNow);
            }
            if let UpdateState::Available(r) = &self.update_state {
                let label = format!("Install {} and restart", r.version);
                if ui
                    .add_enabled(!busy && !self.remote, egui::Button::new(label))
                    .clicked()
                {
                    let _ = self.update_tx.send(UpdateCmd::Install);
                }
                ui.hyperlink_to("Release notes", &r.page);
            }
        });
        if let UpdateState::Available(r) = &self.update_state {
            if self.remote {
                ui.weak("Take the keyboard and mouse back before installing.");
            }
            ui.weak(format!(
                "Download size: {:.1} MB",
                r.size as f64 / 1_048_576.0
            ));
            if !r.notes.trim().is_empty() {
                ui.collapsing("What's new", |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(220.0)
                        .show(ui, |ui| {
                            ui.label(&r.notes);
                        });
                });
            }
        }
        ui.separator();
        let mut changed = ui
            .checkbox(
                &mut self.cfg.check_updates,
                "Check for updates automatically (at start and every 6 hours)",
            )
            .changed();
        changed |= ui
            .add_enabled(
                self.cfg.check_updates,
                egui::Checkbox::new(
                    &mut self.cfg.auto_install_updates,
                    "Install updates automatically",
                ),
            )
            .changed();
        if changed {
            let _ = self.update_tx.send(UpdateCmd::Settings(
                self.cfg.check_updates,
                self.cfg.auto_install_updates,
            ));
            self.save();
        }
        ui.weak(
            "Automatic installs wait while the keyboard and mouse are on the other machine. \
             Updates are downloaded from this project's GitHub releases and checked against \
             the release's SHA-256 checksum before they replace the app.",
        );
        ui.hyperlink_to("All releases", updater::RELEASES_PAGE);
        ui.separator();
        self.installation_ui(ui);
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

        // The close button hides the window; the app keeps running in the tray.
        if self.tray_ok && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            tray::hide_window(self.hwnd);
            self.guards.hidden.store(true, Ordering::SeqCst);
        }

        egui::TopBottomPanel::top("tabs").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Monitors, "Monitors");
                ui.selectable_value(&mut self.tab, Tab::Machines, "Machines");
                ui.selectable_value(&mut self.tab, Tab::Link, "Link");
                let updates = if matches!(self.update_state, UpdateState::Available(_)) {
                    "Updates (1)"
                } else {
                    "Updates"
                };
                ui.selectable_value(&mut self.tab, Tab::Updates, updates);
                ui.selectable_value(&mut self.tab, Tab::Log, "Log");
                ui.selectable_value(&mut self.tab, Tab::Help, "Help");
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

        self.install_banner(ctx);

        egui::CentralPanel::default().show(ctx, |ui| match self.tab {
            Tab::Monitors => self.monitors_ui(ui),
            Tab::Link => {
                egui::ScrollArea::vertical().show(ui, |ui| self.link_ui(ui));
            }
            Tab::Machines => {
                egui::ScrollArea::vertical().show(ui, |ui| self.machines_ui(ui));
            }
            Tab::Updates => self.updates_ui(ui),
            Tab::Log => self.log_ui(ui),
            Tab::Help => self.help_ui(ui),
        });
    }
}
