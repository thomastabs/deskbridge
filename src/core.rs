//! The controller: owns the links, the input capture/injection and the
//! "who has the keyboard" state, and decides when monitors switch.
//!
//! The PC with the keyboard (the host) keeps a link to every machine it
//! drives and the table of monitor inputs for each of them. When the
//! keyboard moves, the machine whose picture is on screen at that moment is
//! told which inputs to select, because a monitor showing one machine often
//! ignores DDC commands from the others.
//!
//! It runs on its own thread so switching keeps working while the window is
//! minimised (egui only runs its update loop when it repaints).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::audio::Audio;
use crate::cliphistory::ClipHistory;
use crate::config::{Config, Role};
use crate::files::{self, Progress, Transfers};
use crate::identity::{self, Identity};
use crate::input::{
    self, Capture, CaptureConfig, CaptureEvent, HotkeyAction, Injector, MouseScaler,
};
use crate::link::{Link, LinkEvent, LinkParams, LinkStatus};
use crate::monitor;
use crate::protocol::{Edge, Message, Plan, RemoteCommand, MAX_CLIPBOARD_BYTES};
use crate::stats::Stats;
use crate::winlayout::{self, Snapshot};

/// Status key of the client's listener (it is not tied to one machine).
pub const LISTENER: &str = "";

/// Commands from the GUI.
pub enum CoreCmd {
    /// Store new settings. Link settings take effect on the next `Start`.
    Apply(Box<Config>),
    Start,
    Stop,
    /// Host: next machine in the cycle (this PC -> each machine -> back).
    Toggle,
    /// Host: put keyboard, mouse and monitors on this machine (`None` = here).
    SwitchTo(Option<String>),
    /// Host: only switch the monitors to show this machine (`None` = here).
    ShowScreens(Option<String>),
    /// Ask a connected machine to do something.
    Remote {
        fingerprint: String,
        cmd: RemoteCommand,
    },
    /// Send files. Host: to this machine (`None` = the one being driven).
    /// Client: to the host.
    SendFiles {
        fingerprint: Option<String>,
        paths: Vec<PathBuf>,
    },
    CancelTransfer(u64),
    /// Host: back to the machine used before the current one.
    Back,
    /// Screenshot of all screens, sent like `SendFiles`.
    SendScreenshot {
        fingerprint: Option<String>,
    },
    /// Use this monitor scene ("" = each monitor's checkbox). Saved.
    SetScene(String),
    /// Send Wake-on-LAN to a saved machine.
    Wake(String),
    /// Apply the Day (`false`) or Night (`true`) brightness preset.
    Preset {
        night: bool,
    },
    /// Start or stop the live preview of a connected machine's screen.
    Preview {
        fingerprint: String,
        on: bool,
    },
    /// Tests: pretend this text was just copied here.
    #[cfg(test)]
    Copied(String),
}

/// What the controller reports to the GUI.
#[derive(Debug, Clone)]
pub enum UiEvent {
    /// `key` is the machine's fingerprint, or [`LISTENER`] on a client.
    Status {
        key: String,
        status: LinkStatus,
    },
    /// Host: the machine being driven (`None` = this PC).
    /// Client: the host driving this machine, if any.
    Active(Option<String>),
    Transfer(Progress),
    /// The monitor scene changed from outside the window (tray).
    Scene(String),
    /// A live preview picture from a machine.
    Preview {
        fingerprint: String,
        image: Arc<crate::desktop::Image>,
    },
    /// Keyboard hook state (host).
    Capture(bool),
    Log(String),
}

enum Event {
    Cmd(CoreCmd),
    Link(String, LinkEvent),
    Capture(CaptureEvent),
    Log(String),
    /// Once a second: full-screen check, queued "Send to" requests.
    Tick,
}

#[derive(Clone)]
pub struct Core {
    tx: Sender<Event>,
    /// Time per machine (kept by the controller, read by the window).
    pub stats: Arc<Mutex<Stats>>,
    /// Texts copied on any machine.
    pub clips: Arc<Mutex<ClipHistory>>,
}

/// Where the controller reads and writes files, and what it talks to.
pub struct Paths {
    /// Received files.
    pub inbox: PathBuf,
    /// "Send to" requests from Explorer.
    pub outbox: Option<PathBuf>,
    /// Save the config when the tray changes it.
    pub save_config: bool,
    /// Where time per machine is kept.
    pub stats: Option<PathBuf>,
    pub audio: Arc<dyn Audio>,
}

impl Core {
    pub fn spawn(
        identity: Arc<Identity>,
        cfg: Config,
        monitors: Sender<monitor::Cmd>,
        ui: impl Fn(UiEvent) + Send + Sync + 'static,
    ) -> Core {
        let paths = Paths {
            inbox: files::inbox(),
            outbox: Some(files::outbox()),
            save_config: true,
            stats: Some(identity::data_dir().join("stats.json")),
            audio: Arc::new(crate::audio::System),
        };
        Self::spawn_with(identity, cfg, monitors, paths, ui)
    }

    /// `spawn` with explicit folders (tests use temporary ones).
    pub fn spawn_with(
        identity: Arc<Identity>,
        cfg: Config,
        monitors: Sender<monitor::Cmd>,
        paths: Paths,
        ui: impl Fn(UiEvent) + Send + Sync + 'static,
    ) -> Core {
        let (tx, rx) = mpsc::channel::<Event>();
        let self_tx = tx.clone();
        let tick_tx = tx.clone();
        thread::Builder::new()
            .name("deskbridge-tick".into())
            .spawn(move || {
                while tick_tx.send(Event::Tick).is_ok() {
                    thread::sleep(Duration::from_secs(1));
                }
            })
            .expect("spawning the timer thread");
        let ui: Arc<dyn Fn(UiEvent) + Send + Sync> = Arc::new(ui);
        let stats = Arc::new(Mutex::new(
            paths.stats.as_deref().map(Stats::load).unwrap_or_default(),
        ));
        let clips = Arc::new(Mutex::new(ClipHistory::default()));
        let (stats2, clips2) = (stats.clone(), clips.clone());
        thread::Builder::new()
            .name("deskbridge-core".into())
            .spawn(move || {
                let report = {
                    let ui = ui.clone();
                    Arc::new(move |p: Progress| ui(UiEvent::Transfer(p)))
                };
                let mut c = Controller {
                    identity,
                    cfg,
                    monitors,
                    ui,
                    self_tx,
                    links: HashMap::new(),
                    statuses: HashMap::new(),
                    capture: None,
                    injector: Injector::new(),
                    target: None,
                    driven_by: None,
                    leave_edge: Edge::None,
                    return_plan: Vec::new(),
                    snapshot: None,
                    transfers: Transfers::new(report, paths.inbox.clone()),
                    paths,
                    previous: None,
                    edges_paused: false,
                    stats: stats2,
                    clips: clips2,
                    last_clip: String::new(),
                    muted_by_us: false,
                    preview_to: Vec::new(),
                    scaler: MouseScaler::default(),
                    ticks: 0,
                };
                if c.cfg.role == Role::Host {
                    c.stats_switched(None);
                }
                for ev in rx {
                    c.handle(ev);
                }
            })
            .expect("spawning the controller thread");
        Core { tx, stats, clips }
    }

    pub fn send(&self, cmd: CoreCmd) {
        let _ = self.tx.send(Event::Cmd(cmd));
    }
}

struct Controller {
    identity: Arc<Identity>,
    cfg: Config,
    monitors: Sender<monitor::Cmd>,
    ui: Arc<dyn Fn(UiEvent) + Send + Sync>,
    self_tx: Sender<Event>,
    /// Host: one per machine, by fingerprint. Client: one listener.
    links: HashMap<String, Link>,
    statuses: HashMap<String, LinkStatus>,
    capture: Option<Capture>,
    injector: Injector,
    /// Host: the machine being driven.
    target: Option<String>,
    /// Client: the host driving this machine.
    driven_by: Option<String>,
    /// Client: the edge that hands input back to the host.
    leave_edge: Edge,
    /// Client: puts the monitors back on the host if the link drops.
    return_plan: Plan,
    /// Window positions saved before this machine's monitors went away.
    snapshot: Option<Snapshot>,
    transfers: Transfers,
    paths: Paths,
    /// Host: where the keyboard was before the current machine, for Back.
    previous: Option<Option<String>>,
    /// Screen edges paused for a full-screen app.
    edges_paused: bool,
    stats: Arc<Mutex<Stats>>,
    clips: Arc<Mutex<ClipHistory>>,
    /// Clipboard text last seen or set here, to notice new copies.
    last_clip: String,
    /// DeskBridge muted the sound (so it may unmute it).
    muted_by_us: bool,
    /// Links that asked for preview pictures.
    preview_to: Vec<String>,
    scaler: MouseScaler,
    ticks: u64,
}

impl Controller {
    fn log(&self, s: impl Into<String>) {
        (self.ui)(UiEvent::Log(s.into()));
    }

    fn handle(&mut self, ev: Event) {
        match ev {
            Event::Cmd(cmd) => self.on_cmd(cmd),
            Event::Link(key, LinkEvent::Status(s)) => self.on_status(key, s),
            Event::Link(key, LinkEvent::Message(m)) => self.on_message(key, m),
            Event::Link(key, LinkEvent::Log(s)) => {
                if key == LISTENER {
                    self.log(s)
                } else {
                    self.log(format!("{}: {s}", self.cfg.machine_name(&key)))
                }
            }
            Event::Capture(c) => self.on_capture(c),
            Event::Log(s) => self.log(s),
            Event::Tick => self.tick(),
        }
    }

    fn on_cmd(&mut self, cmd: CoreCmd) {
        match cmd {
            CoreCmd::Apply(cfg) => {
                self.cfg = *cfg;
                if self.capture.is_some() {
                    self.start_capture();
                }
            }
            CoreCmd::Start => self.start(),
            CoreCmd::Stop => self.stop(),
            CoreCmd::Toggle => self.hotkey(HotkeyAction::Toggle),
            CoreCmd::SwitchTo(fp) => {
                if self.cfg.role == Role::Client {
                    self.log("switching is done from the PC with the keyboard and mouse");
                    return;
                }
                self.host_switch(fp.map(|f| identity::normalize(&f)), Edge::None, None)
            }
            CoreCmd::ShowScreens(fp) => {
                let plan = self.cfg.plan_for(fp.as_deref());
                match self.on_screen() {
                    None => self.apply_plan(plan, false),
                    Some(o) => self.send_to(&o, Message::ApplyPlan { plan }),
                }
            }
            CoreCmd::Remote { fingerprint, cmd } => {
                let key = self.link_key(&fingerprint);
                if self.is_connected(&key) {
                    self.send_to(&key, Message::Command(cmd));
                    self.log(format!(
                        "asked {} to {}",
                        self.cfg.machine_name(&fingerprint),
                        describe(cmd)
                    ));
                } else {
                    self.log(format!(
                        "{} is not connected",
                        self.cfg.machine_name(&fingerprint)
                    ));
                }
            }
            CoreCmd::SendFiles { fingerprint, paths } => {
                let peer = match self.cfg.role {
                    Role::Host => fingerprint
                        .map(|f| identity::normalize(&f))
                        .or(self.target.clone())
                        .or_else(|| match self.connected_machines().as_slice() {
                            [only] => Some(only.clone()),
                            _ => None,
                        }),
                    Role::Client => self.client_peer(),
                };
                let Some(peer) = peer.filter(|p| self.is_connected(&self.link_key(p))) else {
                    self.log("files: pick a connected machine first");
                    return;
                };
                let items = files::expand(&paths);
                if items.is_empty() {
                    self.log("files: nothing to send (folders are sent with their contents)");
                    return;
                }
                self.log(format!(
                    "sending {} file(s), {}, to {}",
                    items.len(),
                    human_size(files::total_size(&items)),
                    self.cfg.machine_name(&peer)
                ));
                self.send_files(&peer, items);
            }
            CoreCmd::Back => self.hotkey(HotkeyAction::Back),
            CoreCmd::Wake(fp) => self.wake(&identity::normalize(&fp)),
            CoreCmd::Preset { night } => {
                for (id, p) in &self.cfg.profiles {
                    let Some((b, c)) = (if night { p.night } else { p.day }) else {
                        continue;
                    };
                    for (code, value) in [(monitor::BRIGHTNESS, b), (monitor::CONTRAST, c)] {
                        let _ = self.monitors.send(monitor::Cmd::SetVcp {
                            id: id.clone(),
                            code,
                            value,
                        });
                    }
                }
                self.log(if night { "night preset" } else { "day preset" });
            }
            CoreCmd::SendScreenshot { fingerprint } => match crate::desktop::screenshot_file() {
                Ok(path) => self.on_cmd(CoreCmd::SendFiles {
                    fingerprint,
                    paths: vec![path],
                }),
                Err(e) => self.log(format!("screenshot failed: {e:#}")),
            },
            CoreCmd::SetScene(name) => {
                self.cfg.active_scene = name.clone();
                if self.paths.save_config {
                    if let Err(e) = self.cfg.save() {
                        self.log(format!("ERROR saving config: {e}"));
                    }
                }
                self.log(match self.cfg.scene() {
                    Some(s) => format!("monitors that follow: {}", s.name),
                    None => "monitors that follow: each monitor's own setting".into(),
                });
                (self.ui)(UiEvent::Scene(name));
            }
            CoreCmd::Preview { fingerprint, on } => {
                let key = self.link_key(&fingerprint);
                self.send_to(&key, Message::PreviewRequest { on });
            }
            #[cfg(test)]
            CoreCmd::Copied(text) => self.local_copied(text),
            CoreCmd::CancelTransfer(id) => {
                let links = &self.links;
                let role = self.cfg.role;
                self.transfers.cancel(id, |peer, m| {
                    let key = if role == Role::Client { LISTENER } else { peer };
                    if let Some(l) = links.get(key) {
                        l.send(m);
                    }
                });
            }
        }
    }

    // ------------------------------------------------------------- links

    fn start(&mut self) {
        self.stop();
        match self.cfg.role {
            Role::Host => {
                let machines: Vec<_> = self
                    .cfg
                    .machines
                    .iter()
                    .filter(|m| m.connect)
                    .cloned()
                    .collect();
                for m in &machines {
                    let fp = identity::normalize(&m.fingerprint);
                    if fp.is_empty() || m.address.trim().is_empty() {
                        self.log(format!(
                            "{}: needs an address and a fingerprint (Machines tab)",
                            m.name
                        ));
                        continue;
                    }
                    let tx = self.self_tx.clone();
                    let key = fp.clone();
                    let link = Link::start(
                        LinkParams {
                            role: Role::Host,
                            peer_addr: m.address.clone(),
                            port: if m.port == 0 { self.cfg.port } else { m.port },
                            bind_addr: "0.0.0.0".into(),
                            peer_fingerprints: vec![fp.clone()],
                            name: self.cfg.machine_name.clone(),
                            identity: self.identity.clone(),
                        },
                        move |ev| {
                            let _ = tx.send(Event::Link(key.clone(), ev));
                        },
                    );
                    self.links.insert(fp, link);
                }
                if self.links.is_empty() {
                    self.log("no machine to connect to: add one in the Machines tab");
                    return;
                }
                self.start_capture();
            }
            Role::Client => {
                let trusted = self.cfg.trusted_fingerprints();
                if trusted.is_empty() {
                    self.log("pair with the PC first: add it in the Machines tab");
                    return;
                }
                let tx = self.self_tx.clone();
                let link = Link::start(
                    LinkParams {
                        role: Role::Client,
                        peer_addr: String::new(),
                        port: self.cfg.port,
                        bind_addr: "0.0.0.0".into(),
                        peer_fingerprints: trusted,
                        name: self.cfg.machine_name.clone(),
                        identity: self.identity.clone(),
                    },
                    move |ev| {
                        let _ = tx.send(Event::Link(LISTENER.into(), ev));
                    },
                );
                self.links.insert(LISTENER.into(), link);
            }
        }
    }

    /// (Re)installs the hooks with the current edges and hotkeys.
    fn start_capture(&mut self) {
        if self.cfg.role != Role::Host {
            return;
        }
        let forwarding = self.target.is_some();
        self.capture = None;
        let mut config = CaptureConfig {
            edges: Vec::new(),
            hotkeys: vec![(self.cfg.hotkey, HotkeyAction::Toggle)],
        };
        if let Some(hk) = self.cfg.back_hotkey {
            config.hotkeys.push((hk, HotkeyAction::Back));
        }
        for m in self.cfg.machines.iter().filter(|m| m.connect) {
            let fp = identity::normalize(&m.fingerprint);
            if m.edge != Edge::None && !config.edges.contains(&m.edge) {
                config.edges.push(m.edge);
            }
            if let Some(hk) = m.hotkey {
                config.hotkeys.push((hk, HotkeyAction::Machine(fp)));
            }
        }
        let tx = self.self_tx.clone();
        match Capture::start(
            config,
            Box::new(move |ev| {
                let _ = tx.send(Event::Capture(ev));
            }),
        ) {
            Ok(c) => {
                if forwarding {
                    c.set_forwarding(true);
                }
                self.capture = Some(c);
                let mut keys = vec![format!("{} cycles", self.cfg.hotkey.label())];
                for m in self.cfg.machines.iter().filter(|m| m.connect) {
                    if let Some(hk) = m.hotkey {
                        keys.push(format!("{} = {}", hk.label(), m.name));
                    }
                }
                self.log(format!(
                    "keyboard and mouse capture ready ({})",
                    keys.join(", ")
                ));
                (self.ui)(UiEvent::Capture(true));
            }
            Err(e) => {
                self.log(format!("capture unavailable: {e:#}"));
                (self.ui)(UiEvent::Capture(false));
            }
        }
    }

    fn stop(&mut self) {
        self.save_stats();
        let keys: Vec<String> = self.links.keys().cloned().collect();
        for k in keys {
            self.lost(&k);
        }
        self.capture = None;
        self.links.clear();
        self.statuses.clear();
    }

    fn is_connected(&self, key: &str) -> bool {
        self.statuses.get(key).is_some_and(|s| s.is_connected())
    }

    /// The link a fingerprint is reached through.
    fn link_key(&self, fingerprint: &str) -> String {
        match self.cfg.role {
            Role::Host => identity::normalize(fingerprint),
            Role::Client => LISTENER.into(),
        }
    }

    /// Client: the host currently connected.
    fn client_peer(&self) -> Option<String> {
        match self.statuses.get(LISTENER) {
            Some(LinkStatus::Connected { fingerprint, .. }) => {
                Some(identity::normalize(fingerprint))
            }
            _ => None,
        }
    }

    /// Fingerprint of the machine that sent a message on link `key`.
    fn peer_of(&self, key: &str) -> String {
        if key == LISTENER {
            self.client_peer().unwrap_or_default()
        } else {
            key.to_string()
        }
    }

    fn send_to(&self, key: &str, msg: Message) {
        if let Some(l) = self.links.get(key) {
            l.send(msg);
        }
    }

    fn on_status(&mut self, key: String, status: LinkStatus) {
        let was = self.is_connected(&key);
        let peer_before = self.peer_of(&key);
        let now = status.is_connected();
        self.statuses.insert(key.clone(), status.clone());
        (self.ui)(UiEvent::Status {
            key: key.clone(),
            status,
        });
        if was && !now {
            self.preview_to.retain(|k| *k != key);
            self.transfers.peer_lost(&peer_before);
            self.lost(&key);
        }
    }

    /// A link dropped: never leave anyone without a keyboard.
    fn lost(&mut self, key: &str) {
        match self.cfg.role {
            Role::Host => {
                if self.target.as_deref() != Some(key) {
                    return;
                }
                self.target = None;
                (self.ui)(UiEvent::Active(None));
                if let Some(c) = &self.capture {
                    c.set_forwarding(false);
                    c.restore_cursor();
                }
                // Best effort: some monitors accept DDC from an input that is
                // not on screen.
                self.apply_plan(self.cfg.plan_for(None), true);
                self.restore_windows();
                let _ = self.monitors.send(monitor::Cmd::Undim);
                self.set_away(false);
                self.stats_switched(None);
                self.log("link lost: keyboard and mouse are back on this PC");
            }
            Role::Client => {
                if self.driven_by.take().is_none() {
                    return;
                }
                (self.ui)(UiEvent::Active(None));
                self.injector.release_all();
                let plan = std::mem::take(&mut self.return_plan);
                self.apply_plan(plan, true);
                self.set_away(false);
                self.log("link lost: monitors sent back to the PC");
            }
        }
    }

    /// Select monitor inputs on this machine.
    fn apply_plan(&self, plan: Plan, quiet: bool) {
        if plan.is_empty() {
            return;
        }
        let _ = self.monitors.send(monitor::Cmd::Apply {
            plan,
            quiet,
            repair: self.cfg.repair_switches && !quiet,
        });
    }

    fn apply_plan_later(&self, plan: Plan, delay: Duration) {
        if plan.is_empty() {
            return;
        }
        let tx = self.monitors.clone();
        thread::spawn(move || {
            thread::sleep(delay);
            let _ = tx.send(monitor::Cmd::Apply {
                plan,
                quiet: true,
                repair: false,
            });
        });
    }

    /// Before this machine's monitors go away: remember the windows.
    fn save_windows(&mut self) {
        if self.cfg.restore_windows && self.snapshot.is_none() {
            let s = winlayout::snapshot();
            if s.len() > 0 {
                self.snapshot = Some(s);
            }
        }
    }

    /// The monitors are coming back: put the windows back once they are.
    fn restore_windows(&mut self) {
        if let Some(s) = self.snapshot.take() {
            let tx = self.self_tx.clone();
            winlayout::restore_when_back(s, move |line| {
                let _ = tx.send(Event::Log(line));
            });
        }
    }

    // ---------------------------------------------------------- clipboard

    /// Copies this machine's clipboard text to `key`'s machine. Files are
    /// sent from the Files tab instead.
    fn share_clipboard(&mut self, key: &str) {
        if !self.cfg.sync_clipboard {
            return;
        }
        let Ok(mut cb) = arboard::Clipboard::new() else {
            return;
        };
        if let Ok(text) = cb.get_text() {
            if !text.is_empty() && text.len() <= MAX_CLIPBOARD_BYTES {
                self.send_to(key, Message::Clipboard { text });
            }
        }
    }

    fn clipboard_set(&self, text: String) {
        if !self.cfg.sync_clipboard {
            return;
        }
        let result = arboard::Clipboard::new().and_then(|mut c| c.set_text(text));
        if let Err(e) = result {
            self.log(format!("clipboard update failed: {e}"));
        }
    }

    fn send_files(&mut self, peer: &str, items: Vec<files::Item>) {
        let key = self.link_key(peer);
        let Some(link) = self.links.get(&key) else {
            return;
        };
        self.transfers.send(peer, items, link.sender());
    }

    // ---------------------------------------------------------- host side

    /// The machine whose picture is on the monitors (`None` = this PC).
    fn on_screen(&self) -> Option<String> {
        match self.cfg.role {
            Role::Host => self.target.clone(),
            Role::Client => None,
        }
    }

    fn connected_machines(&self) -> Vec<String> {
        self.cfg
            .machines
            .iter()
            .map(|m| identity::normalize(&m.fingerprint))
            .filter(|fp| self.is_connected(fp))
            .collect()
    }

    fn hotkey(&mut self, action: HotkeyAction) {
        if self.cfg.role != Role::Host {
            self.log("switching is done from the PC with the keyboard and mouse");
            return;
        }
        let next = match action {
            HotkeyAction::Toggle => {
                let list = self.connected_machines();
                match &self.target {
                    None => list.first().cloned(),
                    Some(t) => {
                        let i = list.iter().position(|x| x == t);
                        i.and_then(|i| list.get(i + 1).cloned())
                    }
                }
                .or_else(|| {
                    if self.target.is_none() {
                        self.log("no machine is connected");
                    }
                    None
                })
            }
            HotkeyAction::Machine(fp) if self.target.as_deref() == Some(fp.as_str()) => None,
            HotkeyAction::Machine(fp) => {
                if !self.is_connected(&fp) && self.cfg.wake_on_shortcut {
                    self.wake(&fp);
                }
                Some(fp)
            }
            HotkeyAction::Back => match self.previous.clone() {
                Some(p) if p.as_ref().is_none_or(|fp| self.is_connected(fp)) => p,
                Some(_) => {
                    self.log("the previous machine is not connected");
                    self.target.clone()
                }
                None => {
                    self.log("no previous machine yet");
                    self.target.clone()
                }
            },
        };
        if next == self.target {
            // Nothing changes: the hook stopped forwarding as a fail-safe.
            if self.target.is_some() {
                if let Some(c) = &self.capture {
                    c.set_forwarding(true);
                }
            }
            return;
        }
        self.host_switch(next, Edge::None, None);
    }

    fn on_capture(&mut self, ev: CaptureEvent) {
        if self.cfg.role != Role::Host {
            return;
        }
        match ev {
            CaptureEvent::Input(m) => {
                if let Some(t) = self.target.clone() {
                    let m = match m {
                        Message::MouseMove { dx, dy } => {
                            let speed = self
                                .cfg
                                .machine_by_fp(&t)
                                .map(|m| m.mouse_speed)
                                .unwrap_or(100);
                            let (dx, dy) = self.scaler.scale(dx, dy, speed);
                            Message::MouseMove { dx, dy }
                        }
                        m => m,
                    };
                    self.send_to(&t, m);
                }
            }
            CaptureEvent::Hotkey(action) => self.hotkey(action),
            CaptureEvent::EdgeHit { edge, pos } => {
                if self.target.is_some() {
                    return;
                }
                let fp = self
                    .cfg
                    .machines
                    .iter()
                    .filter(|m| m.connect && m.edge == edge)
                    .map(|m| identity::normalize(&m.fingerprint))
                    .find(|fp| self.is_connected(fp));
                if let Some(fp) = fp {
                    self.host_switch(Some(fp), edge, Some(pos));
                }
            }
        }
    }

    /// Moves keyboard, mouse and monitors to `new` (`None` = this PC).
    /// `edge`/`pos`: where the cursor crossed, entering or coming back.
    fn host_switch(&mut self, new: Option<String>, edge: Edge, pos: Option<f32>) {
        if new == self.target {
            return;
        }
        if let Some(n) = &new {
            if !self.is_connected(n) {
                self.log(format!("{} is not connected", self.cfg.machine_name(n)));
                return;
            }
            if self.capture.is_none() {
                self.log("keyboard and mouse capture is not running");
                return;
            }
        }
        let old = self.target.clone();
        let plan = if self.cfg.switch_monitors {
            self.cfg.plan_for(new.as_deref())
        } else {
            Vec::new()
        };

        // Whoever is on screen now switches the monitors.
        match &old {
            None => {
                if !plan.is_empty() {
                    self.save_windows();
                }
                if self.cfg.dim_left {
                    let _ = self.monitors.send(monitor::Cmd::Dim {
                        except: plan.iter().map(|(id, _)| id.clone()).collect(),
                        percent: self.cfg.dim_percent,
                    });
                }
                self.set_away(true);
                self.apply_plan(plan.clone(), false);
            }
            Some(o) => {
                self.send_to(
                    o,
                    Message::Leave {
                        pos: pos.unwrap_or(0.5),
                        plan: plan.clone(),
                    },
                );
                if new.is_none() {
                    // In case that machine could not switch them.
                    self.apply_plan_later(plan.clone(), Duration::from_millis(1500));
                }
            }
        }

        match &new {
            Some(n) => {
                if old.is_none() {
                    self.share_clipboard(n);
                }
                if let Some(c) = &self.capture {
                    c.set_forwarding(true);
                }
                let return_plan = if self.cfg.switch_monitors {
                    self.cfg.plan_for(None)
                } else {
                    Vec::new()
                };
                self.send_to(
                    n,
                    Message::Enter {
                        edge,
                        pos: pos.unwrap_or(0.5),
                        return_plan,
                    },
                );
                self.log(format!("keyboard and mouse: {}", self.cfg.machine_name(n)));
            }
            None => {
                if let Some(c) = &self.capture {
                    c.set_forwarding(false);
                    let back_edge = old
                        .as_deref()
                        .and_then(|o| self.cfg.machine_by_fp(o))
                        .map(|m| m.edge)
                        .unwrap_or(Edge::None);
                    match pos {
                        Some(p) if back_edge != Edge::None => {
                            let r = input::virtual_screen();
                            let (x, y) = input::geometry::point_on_edge(&r, back_edge, p, 40);
                            c.unpark();
                            input::warp_cursor(x, y);
                        }
                        _ => c.restore_cursor(),
                    }
                }
                if !plan.is_empty() {
                    self.restore_windows();
                }
                let _ = self.monitors.send(monitor::Cmd::Undim);
                self.set_away(false);
                self.log("keyboard and mouse: this PC");
            }
        }
        if new.is_none() && self.cfg.show_switch_label {
            crate::osd::flash(self.cfg.machine_name.clone());
        }
        self.previous = Some(old);
        self.scaler = MouseScaler::default();
        self.stats_switched(new.as_deref());
        self.target = new.clone();
        (self.ui)(UiEvent::Active(new));
    }

    /// Sends a Wake-on-LAN packet to a saved machine that has a MAC.
    fn wake(&self, fp: &str) {
        let Some(m) = self.cfg.machine_by_fp(fp) else {
            return;
        };
        if m.mac.trim().is_empty() {
            return;
        }
        match crate::wol::wake(&m.mac) {
            Ok(()) => {
                self.log(format!(
                    "{} is not connected: sent a wake-up packet",
                    m.name
                ));
                if self.cfg.show_switch_label {
                    crate::osd::flash(crate::i18n::trf("Waking {0}...", &[&m.name]));
                }
            }
            Err(e) => self.log(format!("wake failed: {e:#}")),
        }
    }

    fn stats_switched(&self, target: Option<&str>) {
        if let Ok(mut s) = self.stats.lock() {
            s.switched(target.unwrap_or(crate::stats::HERE), chrono::Local::now());
        }
    }

    fn save_stats(&self) {
        let Some(path) = &self.paths.stats else {
            return;
        };
        if let Ok(mut s) = self.stats.lock() {
            s.flush(chrono::Local::now());
            let _ = s.save(path);
        }
    }

    /// Mutes this machine while the keyboard is elsewhere (if asked to), and
    /// unmutes only what DeskBridge muted.
    fn set_away(&mut self, away: bool) {
        if away && self.cfg.mute_when_away && !self.muted_by_us {
            match self.paths.audio.set_muted(true) {
                Ok(was_muted) => self.muted_by_us = !was_muted,
                Err(e) => self.log(format!("could not mute: {e:#}")),
            }
        } else if !away && self.muted_by_us {
            self.muted_by_us = false;
            if let Err(e) = self.paths.audio.set_muted(false) {
                self.log(format!("could not unmute: {e:#}"));
            }
        }
    }

    fn remember_clip(&self, text: &str, from: &str) {
        let when = chrono::Local::now().format("%H:%M").to_string();
        if let Ok(mut h) = self.clips.lock() {
            h.push(text, from, &when);
        }
    }

    /// A text was copied on this machine: history, and the other machines.
    fn local_copied(&mut self, text: String) {
        self.last_clip = text.clone();
        let me = self.cfg.machine_name.clone();
        self.remember_clip(&text, &me);
        if !self.cfg.sync_clipboard || text.len() > MAX_CLIPBOARD_BYTES {
            return;
        }
        let keys = match self.cfg.role {
            Role::Host => self.connected_machines(),
            Role::Client => vec![LISTENER.to_string()],
        };
        for k in keys {
            self.send_to(&k, Message::ClipCopied { text: text.clone() });
        }
    }

    fn poll_clipboard(&mut self) {
        if !self.cfg.sync_clipboard || crate::desktop::clipboard_is_private() {
            return;
        }
        let Ok(mut cb) = arboard::Clipboard::new() else {
            return;
        };
        if let Ok(text) = cb.get_text() {
            if !text.is_empty() && text != self.last_clip {
                self.local_copied(text);
            }
        }
    }

    fn send_previews(&mut self) {
        let statuses = &self.statuses;
        self.preview_to
            .retain(|k| statuses.get(k).is_some_and(|s| s.is_connected()));
        if self.preview_to.is_empty() {
            return;
        }
        match crate::desktop::preview_png(640) {
            Ok(bytes) => {
                use base64::Engine;
                let png = base64::engine::general_purpose::STANDARD.encode(bytes);
                for k in self.preview_to.clone() {
                    self.send_to(&k, Message::Preview { png: png.clone() });
                }
            }
            Err(e) => {
                self.log(format!("preview: {e:#}"));
                self.preview_to.clear();
            }
        }
    }

    fn tick(&mut self) {
        self.ticks += 1;
        if self.ticks.is_multiple_of(60) {
            self.save_stats();
        }
        self.poll_clipboard();
        self.send_previews();
        // Full-screen app in front: pause the screen edges (not hotkeys).
        if let Some(c) = &self.capture {
            let pause = self.cfg.pause_edges_fullscreen
                && self.target.is_none()
                && crate::desktop::foreground_is_fullscreen();
            if pause != self.edges_paused {
                self.edges_paused = pause;
                c.set_edges_paused(pause);
                self.log(if pause {
                    "a full-screen app is in front: screen edges paused (hotkeys still work)"
                } else {
                    "screen edges active again"
                });
            }
        }
        if let Some(dir) = &self.paths.outbox {
            for q in files::take_queued(dir) {
                self.on_cmd(CoreCmd::SendFiles {
                    fingerprint: Some(q.fingerprint),
                    paths: q.paths,
                });
            }
        }
    }

    // --------------------------------------------------------- both sides

    fn on_message(&mut self, key: String, msg: Message) {
        let peer = self.peer_of(&key);
        match msg {
            Message::Command(cmd) => {
                self.log(format!(
                    "{} asked to {}",
                    self.cfg.machine_name(&peer),
                    describe(cmd)
                ));
                let result = match cmd {
                    RemoteCommand::Lock => input::lock_workstation(),
                };
                if let Err(e) = result {
                    self.log(format!("could not {}: {e:#}", describe(cmd)));
                }
            }
            Message::Clipboard { text } => {
                self.last_clip = text.clone();
                self.remember_clip(&text, &self.cfg.machine_name(&peer));
                self.clipboard_set(text.clone());
                // Host: pass it on when going straight from one machine to another.
                if let Some(t) = &self.target {
                    if *t != key {
                        self.send_to(t, Message::Clipboard { text });
                    }
                }
            }
            Message::ApplyPlan { plan } => self.apply_plan(plan, false),
            Message::ClipCopied { text } => {
                self.remember_clip(&text, &self.cfg.machine_name(&peer));
                // The PC passes it on to the other machines.
                if self.cfg.role == Role::Host {
                    for k in self.connected_machines() {
                        if k != key {
                            self.send_to(&k, Message::ClipCopied { text: text.clone() });
                        }
                    }
                }
            }
            Message::PreviewRequest { on } => {
                self.preview_to.retain(|k| *k != key);
                if on {
                    self.preview_to.push(key.clone());
                    self.log(format!(
                        "{} is watching this screen",
                        self.cfg.machine_name(&peer)
                    ));
                }
            }
            Message::Preview { png } => {
                use base64::Engine;
                let image = base64::engine::general_purpose::STANDARD
                    .decode(png.as_bytes())
                    .ok()
                    .and_then(|b| crate::desktop::decode_png(&b).ok());
                if let Some(image) = image {
                    (self.ui)(UiEvent::Preview {
                        fingerprint: peer,
                        image: Arc::new(image),
                    });
                }
            }
            m @ (Message::FileOffer { .. }
            | Message::FileChunk { .. }
            | Message::FileDone { .. }
            | Message::FileAck { .. }
            | Message::FileCancel { .. }) => {
                let link = self.links.get(&key);
                let saved = self.transfers.on_message(&peer, m, |r| {
                    if let Some(l) = link {
                        l.send(r);
                    }
                });
                if let Some(paths) = saved {
                    if self.cfg.notify_files {
                        let text = match paths.as_slice() {
                            [one] => crate::i18n::trf(
                                "{0} sent {1}. Click to open.",
                                &[
                                    &self.cfg.machine_name(&peer),
                                    &one.file_name().unwrap_or_default().to_string_lossy(),
                                ],
                            ),
                            many => crate::i18n::trf(
                                "{0} sent {1} items. Click to open.",
                                &[&self.cfg.machine_name(&peer), &many.len()],
                            ),
                        };
                        let open = match paths.as_slice() {
                            [one] => Some(one.clone()),
                            _ => Some(self.paths.inbox.clone()),
                        };
                        crate::osd::notify(text, open);
                    }
                    let names: Vec<String> = paths
                        .iter()
                        .filter_map(|p| p.file_name())
                        .map(|n| n.to_string_lossy().into_owned())
                        .collect();
                    self.log(format!(
                        "received from {}: {}",
                        self.cfg.machine_name(&peer),
                        names.join(", ")
                    ));
                }
            }
            m => match self.cfg.role {
                Role::Host => {
                    // The driven machine's cursor reached its edge back here.
                    if let Message::Leave { pos, .. } = m {
                        if self.target.as_deref() == Some(key.as_str()) {
                            self.host_switch(None, Edge::None, Some(pos));
                        }
                    }
                }
                Role::Client => self.client_message(peer, m),
            },
        }
    }

    // -------------------------------------------------------- client side

    fn client_message(&mut self, peer: String, msg: Message) {
        match msg {
            Message::Enter {
                edge,
                pos,
                return_plan,
            } => {
                self.leave_edge = edge.opposite();
                self.return_plan = return_plan;
                self.injector.place_cursor(self.leave_edge, pos);
                let was = self.driven_by.replace(peer.clone());
                if was.is_none() {
                    // This machine's monitors are coming back.
                    self.restore_windows();
                    self.set_away(false);
                }
                (self.ui)(UiEvent::Active(Some(peer.clone())));
                if was.is_none() && self.cfg.show_switch_label {
                    crate::osd::flash(self.cfg.machine_name.clone());
                }
                self.log(format!("driven by {}", self.cfg.machine_name(&peer)));
            }
            Message::Leave { plan, .. } => {
                if self.driven_by.take().is_some() {
                    self.injector.release_all();
                    (self.ui)(UiEvent::Active(None));
                    self.share_clipboard(LISTENER);
                    self.set_away(true);
                    self.log("keyboard and mouse: back to the PC");
                }
                // The monitors show this machine, so it switches them.
                if !plan.is_empty() {
                    self.save_windows();
                }
                self.apply_plan(plan, false);
            }
            m if m.is_input() => {
                if self.driven_by.is_none() {
                    return;
                }
                if let Some(pos) = self.injector.inject(&m, self.leave_edge) {
                    // The cursor left through the edge facing the PC. Stop
                    // here; the PC answers with `Leave` and the monitor plan.
                    self.injector.release_all();
                    self.driven_by = None;
                    (self.ui)(UiEvent::Active(None));
                    self.share_clipboard(LISTENER);
                    self.set_away(true);
                    self.send_to(
                        LISTENER,
                        Message::Leave {
                            pos,
                            plan: Vec::new(),
                        },
                    );
                }
            }
            _ => {}
        }
    }
}

fn describe(cmd: RemoteCommand) -> &'static str {
    match cmd {
        RemoteCommand::Lock => "lock the screen",
    }
}

pub fn human_size(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= 1024.0 * MB {
        format!("{:.1} GB", b / (1024.0 * MB))
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= 1024.0 {
        format!("{:.0} KB", b / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// End-to-end: real controllers talking over loopback TLS, with the input
/// hooks stubbed and the monitor worker replaced by a channel.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{InputProfile, Machine};
    use crate::files::TransferState;
    use std::sync::mpsc::Receiver;
    use std::sync::Mutex;
    use std::time::Instant;

    const WAIT: Duration = Duration::from_secs(15);

    /// Records mute calls instead of touching the sound.
    #[derive(Default)]
    struct FakeAudio(Mutex<Vec<bool>>);

    impl Audio for FakeAudio {
        fn set_muted(&self, muted: bool) -> anyhow::Result<bool> {
            self.0.lock().unwrap().push(muted);
            Ok(false)
        }
    }

    struct Node {
        audio: Arc<FakeAudio>,
        core: Core,
        ui: Receiver<UiEvent>,
        mon: Receiver<monitor::Cmd>,
        fp: String,
    }

    impl Node {
        /// Waits for a UI event `f` accepts, skipping others.
        fn wait_ui<T>(&self, what: &str, mut f: impl FnMut(&UiEvent) -> Option<T>) -> T {
            let end = Instant::now() + WAIT;
            while Instant::now() < end {
                if let Ok(ev) = self.ui.recv_timeout(Duration::from_millis(50)) {
                    if let Some(t) = f(&ev) {
                        return t;
                    }
                }
            }
            panic!("timed out waiting for {what}");
        }

        fn wait_active(&self, want: Option<&str>) {
            let want = want.map(str::to_string);
            self.wait_ui(&format!("Active({want:?})"), |e| match e {
                UiEvent::Active(a) if *a == want => Some(()),
                _ => None,
            });
        }

        /// The next monitor plan this machine applies.
        /// The next monitor plan, skipping brightness commands.
        fn next_plan(&self) -> (Plan, bool) {
            loop {
                match self.mon.recv_timeout(WAIT) {
                    Ok(monitor::Cmd::Apply { plan, quiet, .. }) => return (plan, quiet),
                    Ok(monitor::Cmd::Dim { .. } | monitor::Cmd::Undim) => {}
                    Ok(other) => panic!("unexpected monitor command {other:?}"),
                    Err(_) => panic!("no monitor plan"),
                }
            }
        }

        /// Waits for a monitor command `f` accepts, skipping others.
        fn wait_mon<T>(&self, what: &str, mut f: impl FnMut(&monitor::Cmd) -> Option<T>) -> T {
            let end = Instant::now() + WAIT;
            while Instant::now() < end {
                if let Ok(c) = self.mon.recv_timeout(Duration::from_millis(50)) {
                    if let Some(t) = f(&c) {
                        return t;
                    }
                }
            }
            panic!("timed out waiting for {what}");
        }

        fn no_plan(&self) {
            if let Ok(c) = self.mon.recv_timeout(Duration::from_millis(300)) {
                panic!("unexpected monitor command {c:?}");
            }
        }
    }

    fn free_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    fn spawn(id: Arc<Identity>, cfg: Config, inbox: PathBuf, outbox: Option<PathBuf>) -> Node {
        let (ui_tx, ui) = mpsc::channel();
        let (mon_tx, mon) = mpsc::channel();
        let fp = identity::normalize(&id.fingerprint);
        let ui_tx = Mutex::new(ui_tx);
        let audio = Arc::new(FakeAudio::default());
        let paths = Paths {
            inbox,
            outbox,
            save_config: false,
            stats: None,
            audio: audio.clone(),
        };
        let core = Core::spawn_with(id, cfg, mon_tx, paths, move |e| {
            let _ = ui_tx.lock().unwrap().send(e);
        });
        Node {
            audio,
            core,
            ui,
            mon,
            fp,
        }
    }

    fn base_cfg(role: Role, name: &str) -> Config {
        Config {
            role,
            machine_name: name.into(),
            sync_clipboard: false,
            restore_windows: false,
            switch_monitors: true,
            ..Config::default()
        }
    }

    /// A PC driving two laptops. MON is wired to all three; MON2 only to
    /// the PC and laptop 1.
    struct Desk {
        host: Node,
        l1: Node,
        l2: Node,
        dir: PathBuf,
    }

    fn desk(tag: &str) -> Desk {
        desk_with(tag, |_| {})
    }

    /// `desk`, with `tweak` applied to every machine's settings.
    fn desk_with(tag: &str, tweak: impl Fn(&mut Config)) -> Desk {
        let dir = std::env::temp_dir().join(format!("db-core-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let id = |n: &str| Arc::new(identity::load_or_create(&dir.join(n)).unwrap());
        let (hid, id1, id2) = (id("host"), id("l1"), id("l2"));
        let (p1, p2) = (free_port(), free_port());
        let fp = |i: &Identity| identity::normalize(&i.fingerprint);

        let mut host = base_cfg(Role::Host, "PC");
        for (name, port, i) in [("L1", p1, &id1), ("L2", p2, &id2)] {
            host.machines.push(Machine {
                name: name.into(),
                address: "127.0.0.1".into(),
                port,
                fingerprint: fp(i),
                ..Machine::default()
            });
        }
        let mut mon = InputProfile {
            local: 0x0F,
            enabled: true,
            ..InputProfile::default()
        };
        mon.set_input_for(&fp(&id1), 0x11);
        mon.set_input_for(&fp(&id2), 0x12);
        let mut mon2 = InputProfile {
            local: 0x0F,
            enabled: true,
            ..InputProfile::default()
        };
        mon2.set_input_for(&fp(&id1), 0x10);
        host.profiles.insert("MON".into(), mon);
        host.profiles.insert("MON2".into(), mon2);
        host.monitor_order = vec!["MON".into(), "MON2".into()];

        let client = |name: &str, port| {
            let mut c = base_cfg(Role::Client, name);
            c.port = port;
            c.machines.push(Machine {
                name: "PC".into(),
                fingerprint: fp(&hid),
                ..Machine::default()
            });
            c
        };
        host.scenes.push(crate::config::Scene {
            name: "MON only".into(),
            monitors: vec!["MON".into()],
        });
        let (mut c1, mut c2) = (client("L1", p1), client("L2", p2));
        for c in [&mut host, &mut c1, &mut c2] {
            tweak(c);
        }
        let l1 = spawn(id1, c1, dir.join("in-l1"), None);
        let l2 = spawn(id2, c2, dir.join("in-l2"), None);
        let host = spawn(hid, host, dir.join("in-host"), Some(dir.join("outbox")));
        for n in [&l1, &l2, &host] {
            n.core.send(CoreCmd::Start);
        }
        let mut pending = vec![l1.fp.clone(), l2.fp.clone()];
        host.wait_ui("host connected to both", |e| {
            if let UiEvent::Status { key, status } = e {
                if status.is_connected() {
                    pending.retain(|p| p != key);
                }
            }
            pending.is_empty().then_some(())
        });
        for l in [&l1, &l2] {
            l.wait_ui("laptop connected", |e| match e {
                UiEvent::Status { status, .. } if status.is_connected() => Some(()),
                _ => None,
            });
        }
        Desk { host, l1, l2, dir }
    }

    fn plan(items: &[(&str, u16)]) -> Plan {
        items.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn hotkey_cycles_and_the_machine_on_screen_switches_monitors() {
        let d = desk("cycle");
        let (h, l1, l2) = (&d.host, &d.l1, &d.l2);

        // PC -> L1: the PC is on screen, so the PC switches both monitors.
        h.core.send(CoreCmd::Toggle);
        assert_eq!(
            h.next_plan(),
            (plan(&[("MON", 0x11), ("MON2", 0x10)]), false)
        );
        h.wait_active(Some(&l1.fp));
        l1.wait_active(Some(&h.fp));

        // L1 -> L2: L1 is on screen, so L1 switches. MON2 is not wired to
        // L2 and stays put.
        h.core.send(CoreCmd::Toggle);
        assert_eq!(l1.next_plan(), (plan(&[("MON", 0x12)]), false));
        l1.wait_active(None);
        l2.wait_active(Some(&h.fp));
        h.wait_active(Some(&l2.fp));
        h.no_plan();

        // L2 -> PC: L2 switches, and the PC repeats it quietly as a fallback.
        h.core.send(CoreCmd::Toggle);
        assert_eq!(
            l2.next_plan(),
            (plan(&[("MON", 0x0F), ("MON2", 0x0F)]), false)
        );
        l2.wait_active(None);
        h.wait_active(None);
        assert_eq!(
            h.next_plan(),
            (plan(&[("MON", 0x0F), ("MON2", 0x0F)]), true)
        );

        // Straight to a machine and back.
        h.core.send(CoreCmd::SwitchTo(Some(l2.fp.clone())));
        assert_eq!(h.next_plan().0, plan(&[("MON", 0x12)]));
        l2.wait_active(Some(&h.fp));
        h.core.send(CoreCmd::SwitchTo(Some(l2.fp.clone()))); // already there
        h.core.send(CoreCmd::SwitchTo(None));
        assert_eq!(l2.next_plan().0, plan(&[("MON", 0x0F), ("MON2", 0x0F)]));
        h.wait_active(None);
        let _ = std::fs::remove_dir_all(&d.dir);
    }

    #[test]
    fn a_dropped_link_gives_everything_back_to_the_pc() {
        let d = desk("drop");
        let (h, l1) = (&d.host, &d.l1);
        h.core.send(CoreCmd::SwitchTo(Some(l1.fp.clone())));
        let _ = h.next_plan();
        l1.wait_active(Some(&h.fp));

        l1.core.send(CoreCmd::Stop);
        // The laptop sends the monitors back with the plan it was given...
        assert_eq!(
            l1.next_plan(),
            (plan(&[("MON", 0x0F), ("MON2", 0x0F)]), true)
        );
        l1.wait_active(None);
        // ...and the PC takes the keyboard back and tries too.
        h.wait_active(None);
        assert_eq!(
            h.next_plan(),
            (plan(&[("MON", 0x0F), ("MON2", 0x0F)]), true)
        );

        // The other laptop is unaffected and still reachable.
        h.core.send(CoreCmd::SwitchTo(Some(d.l2.fp.clone())));
        d.l2.wait_active(Some(&h.fp));
        let _ = std::fs::remove_dir_all(&d.dir);
    }

    #[test]
    fn files_go_both_ways_through_the_app() {
        let d = desk("files");
        let (h, l2) = (&d.host, &d.l2);
        let src = d.dir.join("report.txt");
        let body = "quarterly numbers\n".repeat(20_000); // ~360 KB, several chunks
        std::fs::write(&src, &body).unwrap();

        h.core.send(CoreCmd::SendFiles {
            fingerprint: Some(l2.fp.clone()),
            paths: vec![src.clone()],
        });
        let saved = l2.wait_ui("file received", |e| match e {
            UiEvent::Transfer(p) if p.incoming && p.state == TransferState::Done => p.path.clone(),
            _ => None,
        });
        assert_eq!(saved, d.dir.join("in-l2").join("report.txt"));
        assert_eq!(std::fs::read_to_string(&saved).unwrap(), body);
        h.wait_ui("sender done", |e| match e {
            UiEvent::Transfer(p) if !p.incoming && p.state == TransferState::Done => Some(()),
            _ => None,
        });

        // Back from the laptop: same name on the PC side, no clash there.
        l2.core.send(CoreCmd::SendFiles {
            fingerprint: None,
            paths: vec![saved],
        });
        let back = h.wait_ui("file received on the PC", |e| match e {
            UiEvent::Transfer(p) if p.incoming && p.state == TransferState::Done => p.path.clone(),
            _ => None,
        });
        assert_eq!(std::fs::read_to_string(back).unwrap(), body);
        let _ = std::fs::remove_dir_all(&d.dir);
    }

    #[test]
    fn back_returns_to_the_previous_machine() {
        let d = desk("back");
        let (h, l1, l2) = (&d.host, &d.l1, &d.l2);
        h.core.send(CoreCmd::Back); // nothing to go back to yet
        h.no_plan();
        h.core.send(CoreCmd::SwitchTo(Some(l1.fp.clone())));
        let _ = h.next_plan();
        l1.wait_active(Some(&h.fp));
        h.core.send(CoreCmd::SwitchTo(Some(l2.fp.clone())));
        let _ = l1.next_plan();
        l2.wait_active(Some(&h.fp));
        h.core.send(CoreCmd::Back);
        // L2 is on screen, so L2 switches the monitors to L1.
        assert_eq!(l2.next_plan().0, plan(&[("MON", 0x11), ("MON2", 0x10)]));
        l1.wait_active(Some(&h.fp));
        h.core.send(CoreCmd::Back);
        assert_eq!(l1.next_plan().0, plan(&[("MON", 0x12)]));
        l2.wait_active(Some(&h.fp));
        let _ = std::fs::remove_dir_all(&d.dir);
    }

    #[test]
    fn a_scene_limits_which_monitors_follow() {
        let d = desk("scene");
        let (h, l1) = (&d.host, &d.l1);
        h.core.send(CoreCmd::SetScene("MON only".into()));
        h.wait_ui("scene", |e| {
            matches!(e, UiEvent::Scene(n) if n == "MON only").then_some(())
        });
        h.core.send(CoreCmd::SwitchTo(Some(l1.fp.clone())));
        assert_eq!(h.next_plan().0, plan(&[("MON", 0x11)]));
        let _ = std::fs::remove_dir_all(&d.dir);
    }

    #[test]
    fn explorer_send_to_requests_are_picked_up() {
        let d = desk("sendto");
        let src = d.dir.join("photo.jpg");
        std::fs::write(&src, b"not really a photo").unwrap();
        files::queue(
            &d.dir.join("outbox"),
            &files::Queued {
                fingerprint: d.l1.fp.clone(),
                paths: vec![src],
            },
        )
        .unwrap();
        let saved = d.l1.wait_ui("queued file received", |e| match e {
            UiEvent::Transfer(p) if p.incoming && p.state == TransferState::Done => p.path.clone(),
            _ => None,
        });
        assert_eq!(std::fs::read(saved).unwrap(), b"not really a photo");
        let _ = std::fs::remove_dir_all(&d.dir);
    }

    #[test]
    fn monitors_left_behind_are_dimmed_and_restored() {
        let d = desk_with("dim", |c| {
            c.dim_left = true;
            c.dim_percent = 15;
        });
        let (h, l2) = (&d.host, &d.l2);
        // L2 is only on MON: MON2 stays on the PC and is dimmed.
        h.core.send(CoreCmd::SwitchTo(Some(l2.fp.clone())));
        let (except, percent) = h.wait_mon("dim", |c| match c {
            monitor::Cmd::Dim { except, percent } => Some((except.clone(), *percent)),
            _ => None,
        });
        assert_eq!((except, percent), (vec!["MON".to_string()], 15));
        l2.wait_active(Some(&h.fp));
        h.core.send(CoreCmd::SwitchTo(None));
        h.wait_mon("undim", |c| matches!(c, monitor::Cmd::Undim).then_some(()));
        let _ = std::fs::remove_dir_all(&d.dir);
    }

    #[test]
    fn sound_is_muted_while_away_and_only_unmuted_by_us() {
        let d = desk_with("mute", |c| c.mute_when_away = true);
        let (h, l1) = (&d.host, &d.l1);
        h.core.send(CoreCmd::SwitchTo(Some(l1.fp.clone())));
        l1.wait_active(Some(&h.fp));
        h.core.send(CoreCmd::SwitchTo(None));
        h.wait_active(None);
        l1.wait_active(None);
        // The PC muted when it left and unmuted when it came back; the
        // laptop was never muted by us before, then muted when left.
        let wait = Instant::now() + WAIT;
        while l1.audio.0.lock().unwrap().is_empty() && Instant::now() < wait {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(*h.audio.0.lock().unwrap(), vec![true, false]);
        assert_eq!(*l1.audio.0.lock().unwrap(), vec![true]);
        h.core.send(CoreCmd::SwitchTo(Some(l1.fp.clone())));
        l1.wait_active(Some(&h.fp));
        assert_eq!(*l1.audio.0.lock().unwrap(), vec![true, false]);
        let _ = std::fs::remove_dir_all(&d.dir);
    }

    #[test]
    fn live_preview_sends_small_pictures_while_open() {
        let d = desk("preview");
        let (h, l1) = (&d.host, &d.l1);
        h.core.send(CoreCmd::Preview {
            fingerprint: l1.fp.clone(),
            on: true,
        });
        let (from, w, hgt) = h.wait_ui("preview picture", |e| match e {
            UiEvent::Preview { fingerprint, image } => {
                Some((fingerprint.clone(), image.width, image.height))
            }
            _ => None,
        });
        assert_eq!(from, l1.fp);
        assert!(w <= 640 && w > 0 && hgt > 0, "{w}x{hgt}");
        h.core.send(CoreCmd::Preview {
            fingerprint: l1.fp.clone(),
            on: false,
        });
        // Drain what was already on its way, then nothing more arrives.
        std::thread::sleep(Duration::from_millis(1500));
        while h.ui.try_recv().is_ok() {}
        std::thread::sleep(Duration::from_millis(2500));
        assert!(
            !h.ui
                .try_iter()
                .any(|e| matches!(e, UiEvent::Preview { .. })),
            "pictures kept coming after the preview was closed"
        );
        let _ = std::fs::remove_dir_all(&d.dir);
    }

    #[test]
    fn copied_text_reaches_every_machines_history() {
        let d = desk_with("clips", |c| c.sync_clipboard = true);
        let (h, l1, l2) = (&d.host, &d.l1, &d.l2);
        l1.core.send(CoreCmd::Copied(
            "meeting link: https://example.com/x".into(),
        ));
        let has = |n: &Node, text: &str, from: &str| {
            let end = Instant::now() + WAIT;
            while Instant::now() < end {
                if n.core
                    .clips
                    .lock()
                    .unwrap()
                    .search(text)
                    .iter()
                    .any(|e| e.from == from)
                {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            false
        };
        assert!(has(l1, "meeting link", "L1"));
        assert!(has(h, "meeting link", "L1"), "the PC got it");
        assert!(
            has(l2, "meeting link", "PC"),
            "passed on to the other laptop"
        );
        // The other machines' clipboards are not replaced.
        let _ = std::fs::remove_dir_all(&d.dir);
    }

    #[test]
    fn laptops_cannot_take_the_keyboard() {
        let d = desk("client");
        d.l1.core.send(CoreCmd::SwitchTo(None));
        d.l1.core.send(CoreCmd::Toggle);
        d.l1.no_plan();
        d.host.no_plan();
        let _ = std::fs::remove_dir_all(&d.dir);
    }
}
