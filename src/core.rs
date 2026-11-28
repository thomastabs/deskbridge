//! The controller: owns the link, the input capture/injection and the
//! "who has the keyboard" state, and decides when monitors switch.
//!
//! It runs on its own thread so switching keeps working while the window is
//! minimised (egui only runs its update loop when it repaints).

use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::config::{Config, Role};
use crate::identity::Identity;
use crate::input::{self, Capture, CaptureEvent, Injector};
use crate::link::{Link, LinkEvent, LinkParams, LinkStatus};
use crate::monitor;
use crate::protocol::{Edge, Message, RemoteCommand, MAX_CLIPBOARD_BYTES};

/// Commands from the GUI.
pub enum CoreCmd {
    /// Store new settings. Link settings take effect on the next `Start`.
    Apply(Config),
    Start,
    Stop,
    /// Host: hand keyboard and mouse to the other machine, or take them back.
    Toggle,
    /// Ask the connected machine to do something.
    Remote(RemoteCommand),
}

/// What the controller reports to the GUI.
#[derive(Debug, Clone)]
pub enum UiEvent {
    Status(LinkStatus),
    /// True while keyboard and mouse drive the client.
    Remote(bool),
    Log(String),
}

enum Event {
    Cmd(CoreCmd),
    Link(LinkEvent),
    Capture(CaptureEvent),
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
        ui: impl Fn(UiEvent) + Send + 'static,
    ) -> Core {
        let (tx, rx) = mpsc::channel::<Event>();
        let self_tx = tx.clone();
        thread::Builder::new()
            .name("deskbridge-core".into())
            .spawn(move || {
                let mut c = Controller {
                    identity,
                    cfg,
                    monitors,
                    ui: Box::new(ui),
                    self_tx,
                    link: None,
                    capture: None,
                    injector: Injector::new(),
                    connected: false,
                    remote: false,
                    leave_edge: Edge::None,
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
    ui: Box<dyn Fn(UiEvent) + Send>,
    self_tx: Sender<Event>,
    link: Option<Link>,
    capture: Option<Capture>,
    injector: Injector,
    connected: bool,
    /// Host: forwarding input. Client: being driven by the host.
    remote: bool,
    /// Client: the edge that hands input back to the host.
    leave_edge: Edge,
}

impl Controller {
    fn log(&self, s: impl Into<String>) {
        (self.ui)(UiEvent::Log(s.into()));
    }

    fn handle(&mut self, ev: Event) {
        match ev {
            Event::Cmd(cmd) => self.on_cmd(cmd),
            Event::Link(LinkEvent::Status(s)) => self.on_status(s),
            Event::Link(LinkEvent::Message(m)) => self.on_message(m),
            Event::Link(LinkEvent::Log(s)) => self.log(s),
            Event::Capture(c) => self.on_capture(c),
        }
    }

    fn on_cmd(&mut self, cmd: CoreCmd) {
        match cmd {
            CoreCmd::Apply(cfg) => self.cfg = cfg,
            CoreCmd::Start => self.start(),
            CoreCmd::Stop => self.stop(),
            CoreCmd::Toggle => match self.cfg.role {
                Role::Host if self.remote => self.host_leave(None),
                Role::Host => self.host_enter(Edge::None, 0.5),
                Role::Client => {
                    self.log("switching is done from the host (the machine with the keyboard)")
                }
            },
            CoreCmd::Remote(cmd) => {
                if self.connected {
                    self.send(Message::Command(cmd));
                    self.log(format!("asked the other machine to {}", describe(cmd)));
                } else {
                    self.log("not connected to the other machine");
                }
            }
        }
    }

    fn start(&mut self) {
        self.stop();
        if self.cfg.peer_fingerprint.trim().is_empty() {
            self.log("paste the other machine's fingerprint first (Link tab)");
            return;
        }
        if self.cfg.role == Role::Host && self.cfg.peer_addr.trim().is_empty() {
            self.log("enter the other machine's address first (Link tab)");
            return;
        }

        let tx = self.self_tx.clone();
        self.link = Some(Link::start(
            LinkParams {
                role: self.cfg.role,
                peer_addr: self.cfg.peer_addr.clone(),
                port: self.cfg.port,
                bind_addr: "0.0.0.0".into(),
                peer_fingerprint: self.cfg.peer_fingerprint.clone(),
                name: self.cfg.machine_name.clone(),
                identity: self.identity.clone(),
            },
            move |ev| {
                let _ = tx.send(Event::Link(ev));
            },
        ));

        if self.cfg.role == Role::Host {
            let tx = self.self_tx.clone();
            match Capture::start(
                self.cfg.edge,
                Box::new(move |ev| {
                    let _ = tx.send(Event::Capture(ev));
                }),
            ) {
                Ok(c) => {
                    self.capture = Some(c);
                    self.log(format!(
                        "keyboard and mouse capture ready; press {} to switch",
                        input::TOGGLE_HOTKEY_NAME
                    ));
                }
                Err(e) => self.log(format!("capture unavailable: {e:#}")),
            }
        }
    }

    fn stop(&mut self) {
        if self.remote {
            self.on_disconnect();
        }
        self.capture = None;
        self.link = None;
        self.connected = false;
    }

    fn on_status(&mut self, status: LinkStatus) {
        let was = self.connected;
        self.connected = status.is_connected();
        (self.ui)(UiEvent::Status(status));
        if was && !self.connected {
            self.on_disconnect();
        }
    }

    /// The link dropped: never leave anyone without a keyboard.
    fn on_disconnect(&mut self) {
        if !self.remote {
            return;
        }
        self.set_remote(false);
        match self.cfg.role {
            Role::Host => {
                if let Some(c) = &self.capture {
                    c.set_forwarding(false);
                    c.restore_cursor();
                }
                self.switch_monitors(false, true, Duration::ZERO);
            }
            Role::Client => {
                self.injector.release_all();
                self.switch_monitors(true, true, Duration::ZERO);
            }
        }
        self.log("link lost: keyboard and mouse are back on the host");
    }

    fn send(&self, msg: Message) {
        if let Some(l) = &self.link {
            l.send(msg);
        }
    }

    fn set_remote(&mut self, remote: bool) {
        self.remote = remote;
        (self.ui)(UiEvent::Remote(remote));
    }

    /// Switch all monitors after `delay`. `to_remote` is from this machine's
    /// point of view (its profile's `remote` value).
    fn switch_monitors(&self, to_remote: bool, quiet: bool, delay: Duration) {
        if !self.cfg.switch_monitors {
            return;
        }
        let cmd = monitor::Cmd::SwitchAll {
            to_remote,
            plan: self.cfg.switch_plan(),
            quiet,
        };
        if delay.is_zero() {
            let _ = self.monitors.send(cmd);
        } else {
            let tx = self.monitors.clone();
            thread::spawn(move || {
                thread::sleep(delay);
                let _ = tx.send(cmd);
            });
        }
    }

    fn send_clipboard(&self) {
        if !self.cfg.sync_clipboard {
            return;
        }
        if let Some(text) = clipboard_get() {
            self.send(Message::Clipboard { text });
        }
    }

    // ------------------------------------------------------------ host side

    fn on_capture(&mut self, ev: CaptureEvent) {
        if self.cfg.role != Role::Host {
            return;
        }
        match ev {
            CaptureEvent::Input(m) => {
                if self.remote {
                    self.send(m);
                }
            }
            CaptureEvent::ToggleRequested => {
                if self.remote {
                    self.host_leave(None);
                } else {
                    self.host_enter(Edge::None, 0.5);
                }
            }
            CaptureEvent::EdgeHit { pos } => {
                if !self.remote && self.connected {
                    self.host_enter(self.cfg.edge, pos);
                }
            }
        }
    }

    fn host_enter(&mut self, edge: Edge, pos: f32) {
        if !self.connected {
            self.log("not connected to the other machine");
            return;
        }
        let Some(capture) = &self.capture else {
            self.log("keyboard and mouse capture is not running");
            return;
        };
        capture.set_forwarding(true);
        self.set_remote(true);
        self.send_clipboard();
        self.send(Message::Enter { edge, pos });
        // This machine's signal is still on screen, so it flips the monitors.
        self.switch_monitors(true, false, Duration::ZERO);
        self.log("keyboard and mouse: other machine");
    }

    /// `pos` is set when the client handed control back through an edge.
    fn host_leave(&mut self, pos: Option<f32>) {
        if let Some(c) = &self.capture {
            c.set_forwarding(false);
            match pos {
                Some(pos) if self.cfg.edge != Edge::None => {
                    let r = input::virtual_screen();
                    let (x, y) = input::geometry::point_on_edge(&r, self.cfg.edge, pos, 40);
                    input::warp_cursor(x, y);
                }
                _ => c.restore_cursor(),
            }
        }
        let was_remote = self.remote;
        self.set_remote(false);
        if was_remote && pos.is_none() {
            // The client switches the monitors back when it gets `Leave`.
            self.send(Message::Leave { pos: 0.5 });
        }
        // Fallback in case the client could not switch them: some monitors
        // also accept DDC commands from an input that is not on screen.
        self.switch_monitors(false, true, Duration::from_millis(1500));
        self.log("keyboard and mouse: this machine");
    }

    // ------------------------------------------------------------ both sides

    fn on_message(&mut self, msg: Message) {
        if let Message::Command(cmd) = msg {
            self.log(format!("the other machine asked to {}", describe(cmd)));
            let result = match cmd {
                RemoteCommand::Lock => input::lock_workstation(),
            };
            if let Err(e) = result {
                self.log(format!("could not {}: {e:#}", describe(cmd)));
            }
            return;
        }
        match self.cfg.role {
            Role::Host => match msg {
                Message::Leave { pos } => {
                    if self.remote {
                        self.host_leave(Some(pos));
                    }
                }
                Message::Clipboard { text } => self.clipboard_set(text),
                Message::SwitchMonitors { to_remote } => {
                    self.switch_monitors(to_remote, false, Duration::ZERO)
                }
                _ => {}
            },
            Role::Client => self.client_message(msg),
        }
    }

    // ---------------------------------------------------------- client side

    fn client_message(&mut self, msg: Message) {
        match msg {
            Message::Enter { edge, pos } => {
                self.leave_edge = edge.opposite();
                self.injector.place_cursor(self.leave_edge, pos);
                self.set_remote(true);
                self.log("driven by the other machine");
            }
            Message::Leave { .. } => {
                if self.remote {
                    self.client_leave(None);
                }
            }
            Message::Clipboard { text } => self.clipboard_set(text),
            Message::SwitchMonitors { to_remote } => {
                self.switch_monitors(to_remote, false, Duration::ZERO)
            }
            m if m.is_input() => {
                if !self.remote {
                    return;
                }
                if let Some(pos) = self.injector.inject(&m, self.leave_edge) {
                    self.client_leave(Some(pos));
                }
            }
            _ => {}
        }
    }

    /// `pos` is set when the cursor left through the edge on this side.
    fn client_leave(&mut self, pos: Option<f32>) {
        self.injector.release_all();
        self.set_remote(false);
        self.send_clipboard();
        if let Some(pos) = pos {
            self.send(Message::Leave { pos });
        }
        // This machine's signal is on screen, so it flips the monitors back.
        self.switch_monitors(true, false, Duration::ZERO);
        self.log("keyboard and mouse: back to the host");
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
}

fn describe(cmd: RemoteCommand) -> &'static str {
    match cmd {
        RemoteCommand::Lock => "lock the screen",
    }
}

fn clipboard_get() -> Option<String> {
    let text = arboard::Clipboard::new().ok()?.get_text().ok()?;
    (!text.is_empty() && text.len() <= MAX_CLIPBOARD_BYTES).then_some(text)
}
