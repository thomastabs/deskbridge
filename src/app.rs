//! The egui front end: Machines, Monitors, Files, Settings, Updates, Log and
//! Help tabs.

mod files;
mod help;
mod layout;
mod machines;
mod settings;

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::config::{Config, Machine, Role, NOT_CONNECTED};
use crate::core::{Core, CoreCmd, UiEvent};
use crate::discovery::{self, Discovery, Seen};
use crate::files::Progress;
use crate::i18n::{self, tr, trf};
use crate::identity::{self, Identity};
use crate::install;
use crate::link::LinkStatus;
use crate::logfile;
use crate::monitor::{self, Cmd, Event, MonitorInfo};
use crate::tray::{self, TrayAction, TrayState};
use crate::updater::{self, UpdateCmd, UpdateGuards, UpdateState};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Machines,
    Monitors,
    Files,
    Settings,
    Updates,
    Log,
    Help,
}

impl Tab {
    /// Default order.
    const ALL: [Tab; 7] = [
        Tab::Machines,
        Tab::Monitors,
        Tab::Files,
        Tab::Settings,
        Tab::Updates,
        Tab::Log,
        Tab::Help,
    ];

    /// Stable name saved in the config.
    fn key(self) -> &'static str {
        match self {
            Tab::Machines => "machines",
            Tab::Monitors => "monitors",
            Tab::Files => "files",
            Tab::Settings => "settings",
            Tab::Updates => "updates",
            Tab::Log => "log",
            Tab::Help => "help",
        }
    }

    fn from_key(k: &str) -> Option<Tab> {
        Tab::ALL.into_iter().find(|t| t.key() == k)
    }

    fn title(self) -> &'static str {
        match self {
            Tab::Machines => tr("Machines"),
            Tab::Monitors => tr("Monitors"),
            Tab::Files => tr("Files"),
            Tab::Settings => tr("Settings"),
            Tab::Updates => tr("Updates"),
            Tab::Log => tr("Log"),
            Tab::Help => tr("Help"),
        }
    }
}

/// The tabs in the saved order; unknown keys are skipped and tabs missing
/// from the saved order (new in an update) go at the end.
fn tab_order(saved: &[String]) -> Vec<Tab> {
    let mut out: Vec<Tab> = Vec::new();
    for t in saved.iter().filter_map(|k| Tab::from_key(k)) {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    for t in Tab::ALL {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

/// Moves the tab at `from` so it ends up at `to` (an index in the list
/// before the move; `to == len` means last).
fn move_tab(order: &mut Vec<Tab>, from: usize, to: usize) {
    if from >= order.len() || to > order.len() || from == to || from + 1 == to {
        return;
    }
    let t = order.remove(from);
    let to = if to > from { to - 1 } else { to };
    order.insert(to, t);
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
    /// Link status per machine fingerprint (host) or for the listener (client).
    statuses: HashMap<String, LinkStatus>,
    /// Host: the machine being driven. Client: the host driving this one.
    active: Option<String>,
    /// Transfers by id, newest last.
    transfers: Vec<Progress>,
    /// Files tab: where to send (fingerprint).
    file_target: Option<String>,
    /// Native window handle, for showing and hiding from the tray.
    hwnd: isize,
    /// True when the tray icon exists, so closing the window hides it instead.
    tray_ok: bool,
    autostart: bool,
    admin_autostart: bool,
    elevated: bool,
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

/// The tray colour for a set of link statuses.
fn tray_state(statuses: &HashMap<String, LinkStatus>, active: bool) -> TrayState {
    let any_connected = statuses.values().any(|s| s.is_connected());
    let any_running = statuses.values().any(|s| !matches!(s, LinkStatus::Stopped));
    match () {
        _ if any_connected && active => TrayState::Remote,
        _ if any_connected => TrayState::Connected,
        _ if any_running => TrayState::Waiting,
        _ => TrayState::Off,
    }
}

fn window_handle(cc: &eframe::CreationContext<'_>) -> isize {
    match cc.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(w)) => w.hwnd.get(),
        _ => 0,
    }
}

pub(crate) fn dot(ui: &mut egui::Ui, color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 5.0, color);
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, background: bool) -> Self {
        let (mon_tx, mon_rx) = monitor::spawn_worker(cc.egui_ctx.clone());
        let _ = mon_tx.send(Cmd::Refresh);
        let cfg = Config::load();
        i18n::set_language(cfg.language);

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
            let ui_tx = Mutex::new(ui_tx);
            // The controller reports here even while the window is hidden,
            // so the tray icon always shows the real state.
            let state = Mutex::new((HashMap::<String, LinkStatus>::new(), false));
            Core::spawn(id.clone(), cfg.clone(), mon_tx.clone(), move |ev| {
                if let Ok(mut st) = state.lock() {
                    match &ev {
                        UiEvent::Status { key, status } => {
                            st.0.insert(key.clone(), status.clone());
                        }
                        UiEvent::Active(a) => {
                            st.1 = a.is_some();
                            busy.store(a.is_some(), Ordering::SeqCst);
                        }
                        UiEvent::Log(line) => logfile::write(line),
                        UiEvent::Transfer(_) => {}
                    }
                    tray_handle.set_state(tray_state(&st.0, st.1));
                }
                if let Ok(tx) = ui_tx.lock() {
                    let _ = tx.send(ev);
                }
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
            let labels = tray::Labels {
                open: tr("Open DeskBridge").into(),
                toggle: trf("Switch machines ({0})", &[&cfg.hotkey.label()]),
                no_update: tr("No update available").into(),
                install: tr("Install update {0}").into(),
                quit: tr("Quit").into(),
            };
            tray::spawn(tray_rx, labels, move |action| match action {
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
        let first_tab = tab_order(&cfg.tab_order)[0];
        let mut app = Self {
            tab: first_tab,
            cfg,
            monitors: Vec::new(),
            caps: HashMap::new(),
            log: Vec::new(),
            mon_tx,
            mon_rx,
            identity,
            core,
            ui_rx,
            statuses: HashMap::new(),
            active: None,
            transfers: Vec::new(),
            file_target: None,
            hwnd,
            tray_ok: tray_result.is_ok(),
            autostart: tray::autostart_enabled(),
            admin_autostart: crate::elevate::autostart_enabled(),
            elevated: crate::elevate::is_elevated(),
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
        if app.elevated {
            app.push_log("Running as administrator".into());
        }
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
        if app.cfg.auto_start_link && !app.cfg.machines.is_empty() {
            app.core(CoreCmd::Start);
        }
        app
    }

    /// A line for the Log tab and the log file. Lines from the controller
    /// are written to the file where they are produced.
    fn push_log(&mut self, line: String) {
        logfile::write(&line);
        self.show_log(line);
    }

    fn show_log(&mut self, line: String) {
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
            Ok(()) => {}
            Err(e) => self.push_log(format!("ERROR saving config: {e}")),
        }
    }

    /// Any link running (connected, connecting or listening).
    fn running(&self) -> bool {
        self.statuses
            .values()
            .any(|s| !matches!(s, LinkStatus::Stopped))
    }

    fn any_connected(&self) -> bool {
        self.statuses.values().any(|s| s.is_connected())
    }

    /// Is this machine (by fingerprint) connected right now?
    fn connected(&self, fingerprint: &str) -> bool {
        let fp = identity::normalize(fingerprint);
        match self.cfg.role {
            Role::Host => self.statuses.get(&fp).is_some_and(|s| s.is_connected()),
            Role::Client => matches!(
                self.statuses.get(crate::core::LISTENER),
                Some(LinkStatus::Connected { fingerprint, .. }) if identity::normalize(fingerprint) == fp
            ),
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
                .insert(identity::normalize(&seen.beacon.fingerprint), seen);
        }
        while let Ok(ev) = self.ui_rx.try_recv() {
            match ev {
                UiEvent::Status { key, status } => {
                    self.statuses.insert(key, status);
                    let connected = self.any_connected();
                    if let Some(d) = &self.discovery {
                        d.update(|b| b.connected = connected);
                    }
                }
                UiEvent::Active(a) => self.active = a,
                UiEvent::Log(s) => self.show_log(s),
                UiEvent::Transfer(p) => {
                    match self
                        .transfers
                        .iter_mut()
                        .find(|t| t.id == p.id && t.peer == p.peer)
                    {
                        Some(t) => *t = p,
                        None => {
                            self.transfers.push(p);
                            if self.transfers.len() > 200 {
                                self.transfers.remove(0);
                            }
                        }
                    }
                }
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
        let host = self.cfg.role == Role::Host;
        let machines: Vec<(String, String)> = self
            .cfg
            .machines
            .iter()
            .map(|m| (identity::normalize(&m.fingerprint), m.name.clone()))
            .collect();
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Refresh")).clicked() {
                let _ = self.mon_tx.send(Cmd::Refresh);
            }
            if host {
                if ui.button(tr("Show this PC on all")).clicked() {
                    self.core(CoreCmd::ShowScreens(None));
                }
                for (fp, name) in &machines {
                    if ui.button(trf("Show {0} on all", &[name])).clicked() {
                        self.core(CoreCmd::ShowScreens(Some(fp.clone())));
                    }
                }
            }
        });
        ui.weak(if host {
            tr(
                "For each monitor, pick the input every machine is plugged into. \
                Monitors switch in the order shown here, together with the keyboard and mouse.",
            )
        } else {
            tr(
                "The PC with the keyboard keeps the table of inputs and tells this machine \
                which ones to select. Set them up on that PC.",
            )
        });
        ui.separator();

        if self.monitors.is_empty() {
            ui.label(tr(
                "No DDC/CI monitors found yet. Enable DDC/CI in each monitor's on-screen \
                 menu, then press Refresh.",
            ));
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
                        ui.strong(trf("{0}. Unidentified monitor", &[&(i + 1)]));
                        ui.colored_label(
                            egui::Color32::YELLOW,
                            tr("Windows did not return this monitor's model, so it cannot be \
                                configured. Make sure DDC/CI is on in its menu and that it is \
                                showing this machine, then press Refresh."),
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
                                if ui.add_enabled(i + 1 < count, egui::Button::new(tr("Move down"))).clicked() {
                                    move_req = Some((m.id.clone(), 1));
                                }
                                if ui.add_enabled(i > 0, egui::Button::new(tr("Move up"))).clicked() {
                                    move_req = Some((m.id.clone(), -1));
                                }
                            });
                        });
                        ui.horizontal(|ui| {
                            changed |= ui.checkbox(&mut p.enabled, tr("Switch with keyboard & mouse")).changed();
                            ui.label(tr("Name:"));
                            changed |= ui
                                .add(egui::TextEdit::singleline(&mut p.label).hint_text(&m.name).desired_width(160.0))
                                .lost_focus();
                        });
                        match m.current_input {
                            Some(v) => ui.label(trf("Showing: {0}", &[&monitor::input_name(v)])),
                            None => ui.colored_label(
                                egui::Color32::YELLOW,
                                tr("Current input not readable (DDC/CI off, or the monitor is busy switching)"),
                            ),
                        };
                        let mut current: Vec<u16> = m.current_input.into_iter().chain([p.local]).collect();
                        current.extend(p.inputs.values().copied().filter(|v| *v != NOT_CONNECTED));
                        let choices = monitor::input_choices(&m.supported_inputs, &current);
                        let label_for = |v: u16| {
                            if v == NOT_CONNECTED {
                                return tr("Not connected").to_string();
                            }
                            let listed = m.supported_inputs.contains(&v);
                            if listed || m.supported_inputs.is_empty() {
                                monitor::input_name(v)
                            } else {
                                trf("{0} (not listed)", &[&monitor::input_name(v)])
                            }
                        };
                        egui::Grid::new("inputs").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
                            ui.label(tr("This machine is on:"));
                            egui::ComboBox::from_id_salt("local")
                                .selected_text(label_for(p.local))
                                .show_ui(ui, |ui| {
                                    for v in &choices {
                                        changed |= ui.selectable_value(&mut p.local, *v, label_for(*v)).changed();
                                    }
                                });
                            if ui.button(tr("Show")).clicked() {
                                let _ = self.mon_tx.send(Cmd::SetInput { id: m.id.clone(), value: p.local });
                            }
                            ui.end_row();
                            if host {
                                for (fp, name) in &machines {
                                    ui.label(trf("{0} is on:", &[name]));
                                    let mut v = p.input_for(fp);
                                    let before = v;
                                    egui::ComboBox::from_id_salt(("m", fp.as_str()))
                                        .selected_text(label_for(v))
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut v, NOT_CONNECTED, label_for(NOT_CONNECTED));
                                            for c in &choices {
                                                ui.selectable_value(&mut v, *c, label_for(*c));
                                            }
                                        });
                                    if v != before {
                                        p.set_input_for(fp, v);
                                        changed = true;
                                    }
                                    if ui
                                        .add_enabled(v != NOT_CONNECTED, egui::Button::new(tr("Show")))
                                        .clicked()
                                    {
                                        let _ = self.mon_tx.send(Cmd::SetInput { id: m.id.clone(), value: v });
                                    }
                                    ui.end_row();
                                }
                            }
                        });
                        if host {
                            let clash = machines.iter().any(|(fp, _)| p.input_for(fp) == p.local);
                            if clash {
                                ui.colored_label(
                                    egui::Color32::YELLOW,
                                    tr("A machine is set to the same input as this PC."),
                                );
                            }
                        }
                        ui.horizontal(|ui| {
                            if ui.button(tr("Read capabilities")).clicked() {
                                let _ = self.mon_tx.send(Cmd::ReadCapabilities { id: m.id.clone() });
                            }
                        });
                        if let Some(text) = self.caps.get(&m.id) {
                            ui.collapsing(tr("Capabilities"), |ui| {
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
                ui.strong(tr("Saved monitors not detected right now"));
                ui.weak(tr(
                    "A monitor showing another machine disappears from Windows until it \
                     comes back. Forget the ones you no longer use.",
                ));
                for id in missing {
                    ui.horizontal(|ui| {
                        let p = self.cfg.profiles.get(&id).cloned().unwrap_or_default();
                        let label = if p.label.trim().is_empty() { id.clone() } else { format!("{} ({id})", p.label) };
                        ui.label(label);
                        if ui.button(tr("Forget")).clicked() {
                            forget = Some(id.clone());
                        }
                    });
                }
            }
            ui.separator();
            ui.weak(tr(
                "Inputs marked \"not listed\" are not in the monitor's capabilities string; \
                 some monitors accept them anyway.",
            ));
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
        if changed {
            self.save();
        }
    }

    fn updates_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading(format!("DeskBridge {}", updater::CURRENT_VERSION));
        ui.add_space(4.0);
        let busy = matches!(
            self.update_state,
            UpdateState::Checking | UpdateState::Installing(_)
        );
        let remote = self.active.is_some();
        match &self.update_state {
            UpdateState::Idle => ui.label(tr("Not checked yet.")),
            UpdateState::Checking => ui.label(tr("Checking GitHub for a new release...")),
            UpdateState::UpToDate => ui.label(tr("You have the latest version.")),
            UpdateState::Available(r) => ui.colored_label(
                egui::Color32::LIGHT_BLUE,
                trf("Version {0} is available.", &[&r.version]),
            ),
            UpdateState::Installing(v) => ui.label(trf(
                "Downloading and installing {0}. DeskBridge will restart.",
                &[v],
            )),
            UpdateState::Failed(e) => {
                ui.colored_label(egui::Color32::YELLOW, trf("Last attempt failed: {0}", &[e]))
            }
        };
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!busy, egui::Button::new(tr("Check now")))
                .clicked()
            {
                let _ = self.update_tx.send(UpdateCmd::CheckNow);
            }
            if let UpdateState::Available(r) = &self.update_state {
                let label = trf("Install {0} and restart", &[&r.version]);
                if ui
                    .add_enabled(!busy && !remote, egui::Button::new(label))
                    .clicked()
                {
                    let _ = self.update_tx.send(UpdateCmd::Install);
                }
                ui.hyperlink_to(tr("Release notes"), &r.page);
            }
        });
        if let UpdateState::Available(r) = &self.update_state {
            if remote {
                ui.weak(tr("Take the keyboard and mouse back before installing."));
            }
            ui.weak(trf(
                "Download size: {0} MB",
                &[&format!("{:.1}", r.size as f64 / 1_048_576.0)],
            ));
            if !r.notes.trim().is_empty() {
                ui.collapsing(tr("What's new"), |ui| {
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
                tr("Check for updates automatically (at start and every 6 hours)"),
            )
            .changed();
        changed |= ui
            .add_enabled(
                self.cfg.check_updates,
                egui::Checkbox::new(
                    &mut self.cfg.auto_install_updates,
                    tr("Install updates automatically"),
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
        ui.weak(tr(
            "Automatic installs wait while the keyboard and mouse are on another machine. \
             Updates are downloaded from this project's GitHub releases and checked against \
             the release's SHA-256 checksum before they replace the app.",
        ));
        ui.hyperlink_to(tr("All releases"), updater::RELEASES_PAGE);
        ui.separator();
        self.installation_ui(ui);
    }

    fn log_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button(tr("Clear")).clicked() {
                self.log.clear();
            }
            if ui.button(tr("Open log folder")).clicked() {
                logfile::open_folder();
            }
            ui.weak(trf(
                "Saved to {0} (attach it to bug reports)",
                &[&logfile::dir().display()],
            ));
        });
        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for line in &self.log {
                    ui.monospace(line);
                }
            });
    }

    fn status_badge(&self, ui: &mut egui::Ui) {
        let (color, text) = if self.active.is_some() && self.any_connected() {
            let name = self
                .active
                .as_deref()
                .map(|fp| self.cfg.machine_name(fp))
                .unwrap_or_default();
            (
                egui::Color32::LIGHT_BLUE,
                match self.cfg.role {
                    Role::Host => trf("on {0}", &[&name]),
                    Role::Client => trf("driven by {0}", &[&name]),
                },
            )
        } else if self.any_connected() {
            let n = self.statuses.values().filter(|s| s.is_connected()).count();
            (egui::Color32::GREEN, trf("{0} connected", &[&n]))
        } else if self.running() {
            (egui::Color32::YELLOW, tr("waiting").to_string())
        } else {
            (egui::Color32::GRAY, tr("link off").to_string())
        };
        ui.colored_label(color, text);
    }

    /// The tabs, in the user's order. Drag a tab to move it.
    fn tab_bar(&mut self, ui: &mut egui::Ui) {
        let order = tab_order(&self.cfg.tab_order);
        let mut drop: Option<(usize, usize)> = None;
        for (i, t) in order.iter().enumerate() {
            let mut title = t.title().to_string();
            if *t == Tab::Updates && matches!(self.update_state, UpdateState::Available(_)) {
                title.push_str(" (1)");
            }
            let id = egui::Id::new(("tab", t.key()));
            let r = ui.dnd_drag_source(id, i, |ui| {
                if ui.selectable_label(self.tab == *t, title).clicked() {
                    self.tab = *t;
                }
            });
            let rect = r.response.rect;
            // While dragging over a tab: drop before it (left half) or after.
            if let Some(from) = r.response.dnd_hover_payload::<usize>() {
                let pos = ui.ctx().pointer_interact_pos().unwrap_or(rect.center());
                let after = pos.x > rect.center().x;
                let x = if after {
                    rect.right() + 2.0
                } else {
                    rect.left() - 2.0
                };
                if *from != i {
                    ui.painter().vline(
                        x,
                        rect.y_range(),
                        egui::Stroke::new(2.0_f32, ui.visuals().selection.stroke.color),
                    );
                }
                if let Some(from) = r.response.dnd_release_payload::<usize>() {
                    drop = Some((*from, if after { i + 1 } else { i }));
                }
            }
        }
        if let Some((from, to)) = drop {
            let mut order = order;
            move_tab(&mut order, from, to);
            self.set_tab_order(order);
        }
    }

    fn set_tab_order(&mut self, order: Vec<Tab>) {
        let keys: Vec<String> = order.iter().map(|t| t.key().to_string()).collect();
        if keys != self.cfg.tab_order {
            self.cfg.tab_order = keys;
            self.save();
        }
    }

    /// Files dropped on the window are sent.
    fn handle_drops(&mut self, ctx: &egui::Context) {
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if dropped.is_empty() {
            return;
        }
        self.tab = Tab::Files;
        self.send_paths(dropped);
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        self.handle_drops(ctx);

        // The close button hides the window; the app keeps running in the tray.
        if self.tray_ok && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            tray::hide_window(self.hwnd);
            self.guards.hidden.store(true, Ordering::SeqCst);
        }

        egui::TopBottomPanel::top("tabs").show(ctx, |ui| {
            ui.horizontal(|ui| {
                self.tab_bar(ui);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.status_badge(ui);
                });
            });
        });

        self.install_banner(ctx);

        egui::CentralPanel::default().show(ctx, |ui| match self.tab {
            Tab::Monitors => self.monitors_ui(ui),
            Tab::Machines => {
                egui::ScrollArea::vertical().show(ui, |ui| self.machines_ui(ui));
            }
            Tab::Files => self.files_ui(ui),
            Tab::Settings => {
                egui::ScrollArea::vertical().show(ui, |ui| self.settings_ui(ui));
            }
            Tab::Updates => {
                egui::ScrollArea::vertical().show(ui, |ui| self.updates_ui(ui));
            }
            Tab::Log => self.log_ui(ui),
            Tab::Help => self.help_ui(ui),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_order_is_completed_and_cleaned() {
        let saved = vec!["help".into(), "bogus".into(), "files".into(), "help".into()];
        let order = tab_order(&saved);
        assert_eq!(order.len(), Tab::ALL.len());
        assert_eq!(&order[..3], &[Tab::Help, Tab::Files, Tab::Machines]);
        assert_eq!(tab_order(&[]), Tab::ALL.to_vec());
    }

    #[test]
    fn tabs_move_before_and_after() {
        let mut o = Tab::ALL.to_vec();
        move_tab(&mut o, 6, 0); // Help to the front
        assert_eq!(o[0], Tab::Help);
        assert_eq!(o[1], Tab::Machines);
        move_tab(&mut o, 0, 7); // and to the end
        assert_eq!(o, Tab::ALL.to_vec());
        move_tab(&mut o, 1, 3); // Monitors after Files
        assert_eq!(
            &o[..4],
            &[Tab::Machines, Tab::Files, Tab::Monitors, Tab::Settings]
        );
        let before = o.clone();
        move_tab(&mut o, 2, 3); // onto itself: no change
        assert_eq!(o, before);
    }
}
