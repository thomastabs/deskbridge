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
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::config::{Config, Role};
use crate::files::{self, Progress, Transfers};
use crate::identity::{self, Identity};
use crate::input::{self, Capture, CaptureConfig, CaptureEvent, HotkeyAction, Injector};
use crate::link::{Link, LinkEvent, LinkParams, LinkStatus};
use crate::monitor;
use crate::protocol::{Edge, Message, Plan, RemoteCommand, MAX_CLIPBOARD_BYTES};
use crate::winlayout::{self, Snapshot};

/// Status key of the client's listener (it is not tied to one machine).
pub const LISTENER: &str = "";

/// Commands from the GUI.
pub enum CoreCmd {
    /// Store new settings. Link settings take effect on the next `Start`.
    Apply(Config),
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
    Log(String),
}

enum Event {
    Cmd(CoreCmd),
    Link(String, LinkEvent),
    Capture(CaptureEvent),
    Log(String),
}

#[derive(Clone)]
pub struct Core {
    tx: Sender<Event>,
}

impl Core {
    pub fn spawn(
        identity: Arc<Identity>,
        cfg: Config,
        monitors: Sender<monitor::Cmd>,
        ui: impl Fn(UiEvent) + Send + Sync + 'static,
    ) -> Core {
        let (tx, rx) = mpsc::channel::<Event>();
        let self_tx = tx.clone();
        let ui: Arc<dyn Fn(UiEvent) + Send + Sync> = Arc::new(ui);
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
                    transfers: Transfers::new(report),
                    clip_files: Vec::new(),
                };
                for ev in rx {
                    c.handle(ev);
                }
            })
            .expect("spawning the controller thread");
        Core { tx }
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
    /// Clipboard file list last sent or received, so it is not sent twice.
    clip_files: Vec<PathBuf>,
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
        }
    }

    fn on_cmd(&mut self, cmd: CoreCmd) {
        match cmd {
            CoreCmd::Apply(cfg) => {
                self.cfg = cfg;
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
                        .or(self.target.clone()),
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
                self.send_files(&peer, items, false);
            }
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
            }
            Err(e) => self.log(format!("capture unavailable: {e:#}")),
        }
    }

    fn stop(&mut self) {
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
                self.log("link lost: monitors sent back to the PC");
            }
        }
    }

    /// Select monitor inputs on this machine.
    fn apply_plan(&self, plan: Plan, quiet: bool) {
        if plan.is_empty() {
            return;
        }
        let _ = self.monitors.send(monitor::Cmd::Apply { plan, quiet });
    }

    fn apply_plan_later(&self, plan: Plan, delay: Duration) {
        if plan.is_empty() {
            return;
        }
        let tx = self.monitors.clone();
        thread::spawn(move || {
            thread::sleep(delay);
            let _ = tx.send(monitor::Cmd::Apply { plan, quiet: true });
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

    /// Copies this machine's clipboard to `key`'s machine: text always,
    /// copied files when they fit the size limit.
    fn share_clipboard(&mut self, key: &str, peer: &str) {
        if !self.cfg.sync_clipboard {
            return;
        }
        let Ok(mut cb) = arboard::Clipboard::new() else {
            return;
        };
        let list = cb.get().file_list().unwrap_or_default();
        if !list.is_empty() {
            if list == self.clip_files {
                return;
            }
            self.clip_files = list.clone();
            let items = files::expand(&list);
            let size = files::total_size(&items);
            let max = self.cfg.clipboard_files_max_mb.saturating_mul(1024 * 1024);
            if size > max {
                self.log(format!(
                    "copied files are {} (limit {} MB): use Send files instead",
                    human_size(size),
                    self.cfg.clipboard_files_max_mb
                ));
                return;
            }
            self.log(format!(
                "copying {} file(s) ({}) to {}",
                items.len(),
                human_size(size),
                self.cfg.machine_name(peer)
            ));
            self.send_files(peer, items, true);
            return;
        }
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

    fn send_files(&mut self, peer: &str, items: Vec<files::Item>, paste: bool) {
        let key = self.link_key(peer);
        let Some(link) = self.links.get(&key) else {
            return;
        };
        self.transfers.send(peer, items, paste, link.sender());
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
            HotkeyAction::Machine(fp) => Some(fp),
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
                if let Some(t) = &self.target {
                    self.send_to(t, m);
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
                    self.share_clipboard(n, n);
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
                self.log("keyboard and mouse: this PC");
            }
        }
        self.target = new.clone();
        (self.ui)(UiEvent::Active(new));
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
                self.clipboard_set(text.clone());
                // Host: pass it on when going straight from one machine to another.
                if let Some(t) = &self.target {
                    if *t != key {
                        self.send_to(t, Message::Clipboard { text });
                    }
                }
            }
            Message::ApplyPlan { plan } => self.apply_plan(plan, false),
            m @ (Message::FileOffer { .. }
            | Message::FileChunk { .. }
            | Message::FileDone { .. }
            | Message::FileAck { .. }
            | Message::FileCancel { .. }) => {
                let link = self.links.get(&key);
                let pasted = self.transfers.on_message(&peer, m, |r| {
                    if let Some(l) = link {
                        l.send(r);
                    }
                });
                if let Some(paths) = pasted {
                    self.log(format!(
                        "received {} item(s) from {}; they are on the clipboard",
                        paths.len(),
                        self.cfg.machine_name(&peer)
                    ));
                    let ok = arboard::Clipboard::new()
                        .and_then(|mut c| c.set().file_list(&paths))
                        .is_ok();
                    if ok {
                        self.clip_files = paths;
                    }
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
                }
                (self.ui)(UiEvent::Active(Some(peer.clone())));
                self.log(format!("driven by {}", self.cfg.machine_name(&peer)));
            }
            Message::Leave { plan, .. } => {
                if self.driven_by.take().is_some() {
                    self.injector.release_all();
                    (self.ui)(UiEvent::Active(None));
                    self.share_clipboard(LISTENER, &peer);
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
                    self.share_clipboard(LISTENER, &peer);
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
