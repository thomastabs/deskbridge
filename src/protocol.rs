//! Messages exchanged between the two DeskBridge agents.
//!
//! Newline-delimited JSON over a TLS stream keeps it easy to debug. Switch to
//! a binary format later if latency or bandwidth ever matters.

use serde::{Deserialize, Serialize};

/// Bump when a change to `Message` would break an older peer.
pub const PROTOCOL_VERSION: u16 = 3;

/// Clipboard text above this size is not synced.
pub const MAX_CLIPBOARD_BYTES: usize = 1024 * 1024;

/// Raw bytes per file chunk (sent base64-encoded). Small enough that input
/// events never wait long behind a chunk on the shared connection.
pub const FILE_CHUNK_BYTES: usize = 64 * 1024;

/// Monitor inputs to select: (monitor key, VCP 0x60 value). Monitor keys are
/// model names, the same on every machine.
pub type Plan = Vec<(String, u16)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    X1,
    X2,
}

/// A side of the desktop. In the config it says on which side of the host
/// the other machine sits, for screen-edge switching. `None` means hotkey only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Edge {
    #[default]
    None,
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    pub fn opposite(self) -> Edge {
        match self {
            Edge::None => Edge::None,
            Edge::Left => Edge::Right,
            Edge::Right => Edge::Left,
            Edge::Top => Edge::Bottom,
            Edge::Bottom => Edge::Top,
        }
    }

    pub const ALL: [Edge; 5] = [Edge::None, Edge::Left, Edge::Right, Edge::Top, Edge::Bottom];
}

/// Actions one machine can ask the other to perform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RemoteCommand {
    /// Lock the screen (Windows: Win+L).
    Lock,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Message {
    Hello {
        version: u16,
        name: String,
        /// The app's own version, e.g. "0.3.0" (absent from 0.2.x peers).
        #[serde(default)]
        app_version: String,
    },
    /// Ask the peer to do something on its machine.
    Command(RemoteCommand),
    /// Scan codes, not virtual keys, so keyboard layouts can differ per machine.
    KeyEvent {
        scancode: u16,
        extended: bool,
        pressed: bool,
    },
    /// Relative movement in pixels.
    MouseMove {
        dx: i32,
        dy: i32,
    },
    MouseButton {
        button: MouseButton,
        pressed: bool,
    },
    /// Wheel deltas in Windows units (120 = one notch).
    MouseWheel {
        dx: i32,
        dy: i32,
    },
    /// Host to client: you now own the keyboard and mouse. `edge` is the side
    /// of the host the client sits on (`None` when switched by hotkey) and
    /// `pos` is where along that edge the cursor left, from 0.0 to 1.0.
    /// `return_plan` puts the monitors back on the host; the client applies it
    /// if the link drops while it owns them.
    Enter {
        edge: Edge,
        pos: f32,
        #[serde(default)]
        return_plan: Plan,
    },
    /// Input goes back to the host. From the host it carries the monitor
    /// `plan` the client must apply (its signal is the one on screen). From
    /// the client it asks to give control back (edge reached), with no plan.
    Leave {
        pos: f32,
        #[serde(default)]
        plan: Plan,
    },
    Clipboard {
        text: String,
    },
    /// Apply these monitor inputs (sent to whoever is on screen).
    ApplyPlan {
        plan: Plan,
    },
    /// A file is coming. Files sent together share a `batch` of
    /// `batch_total` files. `paste` is unused since 0.6 (always false).
    /// `name` may contain `/` for files inside a copied folder.
    FileOffer {
        id: u64,
        batch: u64,
        batch_total: u32,
        name: String,
        size: u64,
        paste: bool,
    },
    /// Base64 data at `offset`.
    FileChunk {
        id: u64,
        offset: u64,
        data: String,
    },
    FileDone {
        id: u64,
    },
    /// Receiver: everything up to `received` bytes arrived.
    FileAck {
        id: u64,
        received: u64,
    },
    FileCancel {
        id: u64,
        reason: String,
    },
    /// Start (`on`) or stop sending `Preview` pictures of your screen.
    PreviewRequest {
        on: bool,
    },
    /// A small PNG of the sender's screens (base64).
    Preview {
        png: String,
    },
    /// Text copied on the sender, for the clipboard history (does not
    /// change the receiver's clipboard).
    ClipCopied {
        text: String,
    },
    Heartbeat,
}

impl Message {
    /// Keyboard, mouse button, move and wheel events.
    pub fn is_input(&self) -> bool {
        matches!(
            self,
            Message::KeyEvent { .. }
                | Message::MouseMove { .. }
                | Message::MouseButton { .. }
                | Message::MouseWheel { .. }
        )
    }
}

pub fn encode(msg: &Message) -> serde_json::Result<String> {
    let mut s = serde_json::to_string(msg)?;
    s.push('\n');
    Ok(s)
}

pub fn decode(line: &str) -> serde_json::Result<Message> {
    serde_json::from_str(line.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_all_variants() {
        let msgs = [
            Message::Hello {
                version: PROTOCOL_VERSION,
                name: "pc".into(),
                app_version: "0.3.0".into(),
            },
            Message::Command(RemoteCommand::Lock),
            Message::KeyEvent {
                scancode: 0x1E,
                extended: false,
                pressed: true,
            },
            Message::MouseMove { dx: -3, dy: 7 },
            Message::MouseButton {
                button: MouseButton::X2,
                pressed: false,
            },
            Message::MouseWheel { dx: 0, dy: -120 },
            Message::Enter {
                edge: Edge::Right,
                pos: 0.25,
                return_plan: vec![("24G4ZR".into(), 0x0F)],
            },
            Message::Leave {
                pos: 0.5,
                plan: vec![("24G4ZR".into(), 0x12), ("E24-29".into(), 0x0F)],
            },
            Message::ApplyPlan { plan: vec![] },
            Message::FileOffer {
                id: 1,
                batch: 7,
                batch_total: 2,
                name: "docs/report.pdf".into(),
                size: 123,
                paste: true,
            },
            Message::FileChunk {
                id: 1,
                offset: 0,
                data: "aGVsbG8=".into(),
            },
            Message::FileDone { id: 1 },
            Message::FileAck { id: 1, received: 5 },
            Message::FileCancel {
                id: 1,
                reason: "too big".into(),
            },
            Message::Clipboard {
                text: "olá\nmundo".into(),
            },
            Message::Heartbeat,
        ];
        for msg in msgs {
            let line = encode(&msg).unwrap();
            assert!(line.ends_with('\n'));
            assert_eq!(line.matches('\n').count(), 1, "one line per message");
            assert_eq!(decode(&line).unwrap(), msg);
        }
    }

    #[test]
    fn hello_from_older_versions_still_decodes() {
        let old = r#"{"Hello":{"version":2,"name":"laptop"}}"#;
        match decode(old).unwrap() {
            Message::Hello {
                name, app_version, ..
            } => {
                assert_eq!(name, "laptop");
                assert!(app_version.is_empty());
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn opposite_edges() {
        assert_eq!(Edge::Right.opposite(), Edge::Left);
        assert_eq!(Edge::Top.opposite(), Edge::Bottom);
        assert_eq!(Edge::None.opposite(), Edge::None);
    }

    #[test]
    fn input_classification() {
        assert!(Message::MouseMove { dx: 1, dy: 0 }.is_input());
        assert!(!Message::Heartbeat.is_input());
        assert!(!Message::Leave {
            pos: 0.0,
            plan: vec![]
        }
        .is_input());
    }
}
