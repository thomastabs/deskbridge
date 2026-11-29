//! The egui front end: Machines, Monitors, Files, Settings, Updates, Log and
//! Help tabs.

mod extras;
mod files;
mod help;
mod layout;
mod machines;
mod settings;
mod showcase;
mod wizard;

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Machines,
    Monitors,
    Files,
    Settings,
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
    /// Link status per machine fingerprint (host) or for the listener (client).
    statuses: HashMap<String, LinkStatus>,
    /// Host: the machine being driven. Client: the host driving this one.
    active: Option<String>,
    /// Transfers by id, newest last.
    transfers: Vec<Progress>,
    tray: tray::TrayHandle,
    menu_base: Arc<Mutex<MenuBase>>,
    /// Recent switches, newest last.
    history: Vec<Switch>,
    /// Brightness/contrast slider values by (monitor, VCP code).
    vcp: HashMap<(String, u8), u16>,
    /// Input test results by monitor.
    tested: HashMap<String, Vec<(u16, String)>>,
    /// "Send to" entries last written, to avoid rewriting them on every save.
    send_to_written: Option<Vec<(String, String)>>,
    /// What the phone remote shows.
    live: crate::remote::Live,
    remote: Option<crate::remote::Remote>,
    /// Key the running remote was started with.
    remote_key_running: String,
    /// Last health check results.
    health: Option<Vec<crate::health::Finding>>,
    /// Mini window mode.
    mini: bool,
    clip_query: String,
    /// Setup wizard step, when it is open.
    wizard: Option<usize>,
    /// Switch history length when the wizard's hotkey step started.
    wizard_mark: usize,
    /// Last window rectangle seen, and since when it has not changed.
    window_seen: Option<([f32; 4], std::time::Instant)>,
    /// Keyboard hook state, once the link has started (host).
    capture_ok: Option<bool>,
    /// Open live previews by machine fingerprint.
    previews: HashMap<String, PreviewWindow>,
    /// README screenshot mode (sample data, nothing saved).
    showcase: Option<showcase::Showcase>,
    /// Name typed for a new monitor scene.
    new_scene: String,
    /// Files received since the Files tab was last opened.
    unseen_files: usize,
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

/// What the tray menu needs from the settings; the app refreshes it on every
/// save, and the controller callback combines it with live link states.
#[derive(Default, Clone)]
pub(crate) struct MenuBase {
    machines: Vec<(String, String)>,
    scenes: Vec<String>,
    active_scene: String,
    host: bool,
    this_pc: String,
    /// Machines with a MAC (can be woken).
    wakeable: Vec<String>,
    has_presets: bool,
}

impl MenuBase {
    fn of(cfg: &Config) -> Self {
        MenuBase {
            machines: cfg
                .machines
                .iter()
                .map(|m| (identity::normalize(&m.fingerprint), m.name.clone()))
                .collect(),
            scenes: cfg.scenes.iter().map(|s| s.name.clone()).collect(),
            active_scene: cfg.active_scene.clone(),
            host: cfg.role == Role::Host,
            this_pc: cfg.machine_name.clone(),
            wakeable: cfg
                .machines
                .iter()
                .filter(|m| !m.mac.trim().is_empty())
                .map(|m| identity::normalize(&m.fingerprint))
                .collect(),
            has_presets: cfg
                .profiles
                .values()
                .any(|p| p.day.is_some() || p.night.is_some()),
        }
    }

    /// What the phone remote shows.
    fn live(
        &self,
        statuses: &HashMap<String, LinkStatus>,
        active: Option<String>,
    ) -> crate::remote::LiveState {
        let menu = self.menu(statuses);
        crate::remote::LiveState {
            this_pc: self.this_pc.clone(),
            host: self.host,
            active,
            machines: menu
                .machines
                .into_iter()
                .map(|m| crate::remote::RemoteMachine {
                    can_wake: self.wakeable.contains(&m.fingerprint),
                    fingerprint: m.fingerprint,
                    name: m.name,
                    connected: m.connected,
                })
                .collect(),
            scenes: self.scenes.clone(),
            active_scene: self.active_scene.clone(),
            has_presets: self.has_presets,
        }
    }

    fn menu(&self, statuses: &HashMap<String, LinkStatus>) -> tray::TrayMenu {
        let connected = |fp: &str| {
            statuses.iter().any(|(k, s)| match s {
                LinkStatus::Connected { fingerprint, .. } => {
                    k == fp || identity::normalize(fingerprint) == fp
                }
                _ => false,
            })
        };
        tray::TrayMenu {
            machines: self
                .machines
                .iter()
                .map(|(fp, name)| tray::TrayMachine {
                    fingerprint: fp.clone(),
                    name: name.clone(),
                    connected: connected(fp),
                })
                .collect(),
            scenes: self.scenes.clone(),
            active_scene: self.active_scene.clone(),
            host: self.host,
        }
    }
}

/// A live preview of another machine's screen.
#[derive(Default)]
pub(crate) struct PreviewWindow {
    image: Option<Arc<crate::desktop::Image>>,
    texture: Option<egui::TextureHandle>,
}

/// One entry of the switch history.
#[derive(Clone)]
pub(crate) struct Switch {
    pub when: String,
    pub to: String,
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

/// Screenshot mode: a fixed window size so the images line up.
fn ctx_size(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(860.0, 640.0)));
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

        let menu_base = Arc::new(Mutex::new(MenuBase::of(&cfg)));
        let live: crate::remote::Live =
            Arc::new(Mutex::new(MenuBase::of(&cfg).live(&HashMap::new(), None)));
        let (ui_tx, ui_rx) = mpsc::channel();
        let core = identity.as_ref().ok().map(|id| {
            let ctx = cc.egui_ctx.clone();
            let tray_handle = tray_handle.clone();
            let busy = guards.busy.clone();
            let ui_tx = Mutex::new(ui_tx);
            // The controller reports here even while the window is hidden,
            // so the tray icon always shows the real state.
            let state = Mutex::new((HashMap::<String, LinkStatus>::new(), None::<String>));
            let base = menu_base.clone();
            let live = live.clone();
            Core::spawn(id.clone(), cfg.clone(), mon_tx.clone(), move |ev| {
                if let Ok(mut st) = state.lock() {
                    match &ev {
                        UiEvent::Status { key, status } => {
                            st.0.insert(key.clone(), status.clone());
                            if let Ok(b) = base.lock() {
                                tray_handle.set_menu(b.menu(&st.0));
                            }
                        }
                        UiEvent::Active(a) => {
                            st.1 = a.clone();
                            busy.store(a.is_some(), Ordering::SeqCst);
                        }
                        UiEvent::Scene(name) => {
                            if let Ok(mut b) = base.lock() {
                                b.active_scene = name.clone();
                                tray_handle.set_menu(b.menu(&st.0));
                            }
                        }
                        UiEvent::Log(line) => logfile::write(line),
                        UiEvent::Transfer(_) | UiEvent::Preview { .. } | UiEvent::Capture(_) => {}
                    }
                    tray_handle.set_state(tray_state(&st.0, st.1.is_some()));
                    if let (Ok(b), Ok(mut l)) = (base.lock(), live.lock()) {
                        *l = b.live(&st.0, st.1.clone());
                    }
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
                back: tr("Back to the previous machine").into(),
                go_to: tr("Keyboard and mouse to").into(),
                this_pc: tr("This PC").into(),
                lock: tr("Lock the screen of").into(),
                screenshot: tr("Send a screenshot").into(),
                scenes: tr("Monitors that follow").into(),
                own_setting: tr("Each monitor's own setting").into(),
                no_update: tr("No update available").into(),
                install: tr("Install update {0}").into(),
                quit: tr("Quit").into(),
            };
            let send = move |cmd: CoreCmd| {
                if let Some(c) = &core {
                    c.send(cmd);
                }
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
                TrayAction::Toggle => send(CoreCmd::Toggle),
                TrayAction::Back => send(CoreCmd::Back),
                TrayAction::GoTo(fp) => send(CoreCmd::SwitchTo(fp)),
                TrayAction::Lock(fp) => send(CoreCmd::Remote {
                    fingerprint: fp,
                    cmd: crate::protocol::RemoteCommand::Lock,
                }),
                TrayAction::Screenshot => send(CoreCmd::SendScreenshot { fingerprint: None }),
                TrayAction::Scene(name) => send(CoreCmd::SetScene(name)),
                // Hooks, sockets and the tray are all released by the OS.
                TrayAction::Quit => std::process::exit(0),
            })
        };

        let (disc_tx, disc_rx) = mpsc::channel();
        let mut app = Self {
            tab: Tab::Machines,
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
            tray: tray_handle.clone(),
            menu_base,
            history: Vec::new(),
            vcp: HashMap::new(),
            tested: HashMap::new(),
            new_scene: String::new(),
            showcase: showcase::Showcase::from_env(),
            capture_ok: None,
            previews: HashMap::new(),
            live: live.clone(),
            remote: None,
            remote_key_running: String::new(),
            health: None,
            mini: false,
            clip_query: String::new(),
            wizard: None,
            wizard_mark: 0,
            window_seen: None,
            send_to_written: None,
            unseen_files: 0,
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
        if !app.cfg.setup_done && app.showcase.is_none() {
            app.start_wizard();
        }
        app.sync_remote();
        if app.showcase.is_some() {
            app.load_showcase_data();
            ctx_size(&cc.egui_ctx);
            return app;
        }
        app.sync_discovery();
        app.sync_send_to();
        if let Ok(b) = app.menu_base.lock() {
            app.tray.set_menu(b.menu(&app.statuses));
        }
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
        self.core(CoreCmd::Apply(Box::new(self.cfg.clone())));
    }

    fn save(&mut self) {
        if self.showcase.is_some() {
            return;
        }
        self.apply();
        if let Ok(mut b) = self.menu_base.lock() {
            *b = MenuBase::of(&self.cfg);
            self.tray.set_menu(b.menu(&self.statuses));
            if let Ok(mut l) = self.live.lock() {
                *l = b.live(&self.statuses, self.active.clone());
            }
        }
        self.sync_remote();
        self.sync_send_to();
        self.sync_discovery();
        match self.cfg.save() {
            Ok(()) => {}
            Err(e) => self.push_log(format!("ERROR saving config: {e}")),
        }
    }

    /// Keeps Explorer's "Send to" entries in step with the machines.
    fn sync_send_to(&mut self) {
        let list: Vec<(String, String)> = if self.cfg.send_to_menu {
            self.cfg
                .machines
                .iter()
                .map(|m| (m.name.clone(), identity::normalize(&m.fingerprint)))
                .filter(|(_, fp)| !fp.is_empty())
                .collect()
        } else {
            Vec::new()
        };
        if self.send_to_written.as_ref() == Some(&list) {
            return;
        }
        match install::sync_send_to(&list) {
            Ok(()) => self.send_to_written = Some(list),
            Err(e) => self.push_log(format!("ERROR: Send to menu: {e:#}")),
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
            if self.showcase.is_some() {
                continue;
            }
            match ev {
                Event::Monitors(m) => {
                    self.push_log(format!("Found {} monitor(s)", m.len()));
                    for mon in &m {
                        for (code, v) in [
                            (monitor::BRIGHTNESS, mon.brightness),
                            (monitor::CONTRAST, mon.contrast),
                        ] {
                            if let Some((cur, _)) = v {
                                self.vcp.insert((mon.id.clone(), code), cur);
                            }
                        }
                    }
                    self.monitors = m;
                }
                Event::Tested { id, results } => {
                    for (v, r) in &results {
                        self.push_log(format!("{id}: {}: {r}", monitor::input_name(*v)));
                    }
                    self.tested.insert(id, results);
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
                UiEvent::Active(a) => {
                    let to = match &a {
                        Some(fp) => self.cfg.machine_name(fp),
                        None => self.cfg.machine_name.clone(),
                    };
                    let when = logfile::timestamp(std::time::SystemTime::now());
                    // "2026-11-28 13:25:07Z" -> "13:25:07"
                    let when = when.get(11..19).unwrap_or(&when).to_string();
                    self.history.push(Switch { when, to });
                    if self.history.len() > 20 {
                        self.history.remove(0);
                    }
                    self.active = a;
                }
                UiEvent::Scene(name) => self.cfg.active_scene = name,
                UiEvent::Capture(ok) => self.capture_ok = Some(ok),
                UiEvent::Preview { fingerprint, image } => {
                    // Shown only while its window is open.
                    if let Some(p) = self.previews.get_mut(&fingerprint) {
                        p.image = Some(image);
                        p.texture = None;
                    }
                }
                UiEvent::Log(s) => self.show_log(s),
                UiEvent::Transfer(p) => {
                    if p.incoming && p.state == crate::files::TransferState::Done {
                        self.unseen_files += 1;
                    }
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
            let has_presets = self
                .cfg
                .profiles
                .values()
                .any(|p| p.day.is_some() || p.night.is_some());
            if has_presets {
                ui.separator();
                if ui.button(tr("Day")).clicked() {
                    self.apply_preset(false);
                }
                if ui.button(tr("Night")).clicked() {
                    self.apply_preset(true);
                }
            }
        });
        if host {
            changed |= self.scenes_ui(ui);
        }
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
        let scene = self.cfg.scene().cloned();
        let scene_idx = self
            .cfg
            .scenes
            .iter()
            .position(|s| Some(s) == scene.as_ref());
        let mut scene_toggles: Vec<(String, bool)> = Vec::new();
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
                            let mut follows = match &scene {
                                Some(sc) => sc.monitors.contains(&m.id),
                                None => p.enabled,
                            };
                            if ui.checkbox(&mut follows, tr("Switch with keyboard & mouse")).changed() {
                                match scene_idx {
                                    Some(_) => scene_toggles.push((m.id.clone(), follows)),
                                    None => p.enabled = follows,
                                }
                                changed = true;
                            }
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
                        // Brightness and contrast, when the monitor reports them.
                        for (code, label, info) in [
                            (monitor::BRIGHTNESS, tr("Brightness"), m.brightness),
                            (monitor::CONTRAST, tr("Contrast"), m.contrast),
                        ] {
                            let Some((cur, max)) = info else { continue };
                            let v = self.vcp.entry((m.id.clone(), code)).or_insert(cur);
                            ui.horizontal(|ui| {
                                ui.label(label);
                                let r = ui.add(egui::Slider::new(v, 0..=max.max(1)));
                                if r.changed() {
                                    let _ = self.mon_tx.send(Cmd::SetVcp { id: m.id.clone(), code, value: *v });
                                }
                            });
                        }
                        if m.brightness.is_some() {
                            let b = self.vcp.get(&(m.id.clone(), monitor::BRIGHTNESS)).copied().unwrap_or(0);
                            let c = self.vcp.get(&(m.id.clone(), monitor::CONTRAST)).copied().unwrap_or(0);
                            ui.horizontal(|ui| {
                                if ui.small_button(tr("Save as Day")).clicked() {
                                    p.day = Some((b, c));
                                    changed = true;
                                }
                                if ui.small_button(tr("Save as Night")).clicked() {
                                    p.night = Some((b, c));
                                    changed = true;
                                }
                                let show = |x: Option<(u16, u16)>| x.map(|(b, c)| format!("{b}/{c}")).unwrap_or_else(|| "-".into());
                                ui.weak(trf("Day {0}, Night {1} (brightness/contrast)", &[&show(p.day), &show(p.night)]));
                            });
                        }
                        ui.horizontal(|ui| {
                            if ui.button(tr("Read capabilities")).clicked() {
                                let _ = self.mon_tx.send(Cmd::ReadCapabilities { id: m.id.clone() });
                            }
                            let back = m.current_input.unwrap_or(p.local);
                            let inputs = if m.supported_inputs.is_empty() {
                                monitor::input_choices(&[], &[])
                            } else {
                                m.supported_inputs.clone()
                            };
                            if ui
                                .button(tr("Test inputs"))
                                .on_hover_text(tr(
                                    "Tries every input for a few seconds and comes back. If an input \
                                     shows another computer, this PC may lose the monitor until you \
                                     switch it back from there or with the monitor's button.",
                                ))
                                .clicked()
                            {
                                self.tested.remove(&m.id);
                                let _ = self.mon_tx.send(Cmd::TestInputs { id: m.id.clone(), inputs, back });
                            }
                        });
                        if let Some(results) = self.tested.get(&m.id) {
                            for (v, r) in results {
                                ui.weak(format!("{}: {r}", monitor::input_name(*v)));
                            }
                        }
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

        if let Some(i) = scene_idx {
            for (id, on) in scene_toggles {
                let mons = &mut self.cfg.scenes[i].monitors;
                mons.retain(|m| *m != id);
                if on {
                    mons.push(id);
                }
            }
        }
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

    /// Brightness and contrast presets on every monitor that has one saved.
    fn apply_preset(&mut self, night: bool) {
        for (id, p) in &self.cfg.profiles {
            let Some((b, c)) = (if night { p.night } else { p.day }) else {
                continue;
            };
            for (code, value) in [(monitor::BRIGHTNESS, b), (monitor::CONTRAST, c)] {
                self.vcp.insert((id.clone(), code), value);
                let _ = self.mon_tx.send(Cmd::SetVcp {
                    id: id.clone(),
                    code,
                    value,
                });
            }
        }
        self.push_log(if night {
            "Night preset applied".into()
        } else {
            "Day preset applied".into()
        });
    }

    /// Picks which monitors follow the keyboard. Returns true when changed.
    fn scenes_ui(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Monitors that follow:"));
            let current = if self.cfg.active_scene.is_empty() {
                tr("Each monitor's own setting").to_string()
            } else {
                self.cfg.active_scene.clone()
            };
            egui::ComboBox::from_id_salt("scene")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    changed |= ui
                        .selectable_value(
                            &mut self.cfg.active_scene,
                            String::new(),
                            tr("Each monitor's own setting"),
                        )
                        .changed();
                    for sc in &self.cfg.scenes {
                        changed |= ui
                            .selectable_value(&mut self.cfg.active_scene, sc.name.clone(), &sc.name)
                            .changed();
                    }
                });
            ui.add(
                egui::TextEdit::singleline(&mut self.new_scene)
                    .hint_text(tr("e.g. AOC only"))
                    .desired_width(120.0),
            );
            let name = self.new_scene.trim().to_string();
            let ok = !name.is_empty() && !self.cfg.scenes.iter().any(|s| s.name == name);
            if ui
                .add_enabled(ok, egui::Button::new(tr("Save as scene")))
                .on_hover_text(tr("Saves the monitors ticked now under this name."))
                .clicked()
            {
                let monitors = self
                    .cfg
                    .switch_plan()
                    .into_iter()
                    .map(|(id, _)| id)
                    .collect();
                self.cfg.scenes.push(crate::config::Scene {
                    name: name.clone(),
                    monitors,
                });
                self.cfg.active_scene = name;
                self.new_scene.clear();
                changed = true;
            }
            if !self.cfg.active_scene.is_empty() && ui.button(tr("Delete scene")).clicked() {
                let name = std::mem::take(&mut self.cfg.active_scene);
                self.cfg.scenes.retain(|s| s.name != name);
                changed = true;
            }
        });
        changed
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
                let lines = self.log.clone();
                for (i, line) in lines.iter().enumerate() {
                    ui.monospace(line);
                    self.explain_ui(ui, line, i);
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
        self.run_showcase(ctx);
        self.handle_drops(ctx);

        // The close button hides the window; the app keeps running in the tray.
        if self.tray_ok && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            tray::hide_window(self.hwnd);
            self.guards.hidden.store(true, Ordering::SeqCst);
        }
        self.remember_window(ctx);
        self.preview_windows(ctx);

        if self.mini {
            self.mini_ui(ctx);
            return;
        }
        if self.wizard.is_some() {
            egui::CentralPanel::default().show(ctx, |ui| self.wizard_ui(ui));
            return;
        }

        egui::TopBottomPanel::top("tabs").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Machines, tr("Machines"));
                ui.selectable_value(&mut self.tab, Tab::Monitors, tr("Monitors"));
                let files = if self.unseen_files > 0 && self.tab != Tab::Files {
                    format!("{} ({})", tr("Files"), self.unseen_files)
                } else {
                    tr("Files").to_string()
                };
                ui.selectable_value(&mut self.tab, Tab::Files, files);
                if self.tab == Tab::Files {
                    self.unseen_files = 0;
                }
                ui.selectable_value(&mut self.tab, Tab::Settings, tr("Settings"));
                let updates = if matches!(self.update_state, UpdateState::Available(_)) {
                    format!("{} (1)", tr("Updates"))
                } else {
                    tr("Updates").to_string()
                };
                ui.selectable_value(&mut self.tab, Tab::Updates, updates);
                ui.selectable_value(&mut self.tab, Tab::Log, tr("Log"));
                ui.selectable_value(&mut self.tab, Tab::Help, tr("Help"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button(tr("Mini"))
                        .on_hover_text(tr("A small bar that stays on top"))
                        .clicked()
                    {
                        self.set_mini(true, ui.ctx());
                    }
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
