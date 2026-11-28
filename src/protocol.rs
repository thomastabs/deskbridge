//! Messages exchanged between the two DeskBridge agents.
//!
//! Newline-delimited JSON keeps it easy to debug. Switch to MessagePack or a
//! binary format later if latency or bandwidth ever matters.
#![allow(dead_code)]

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u16 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    X1,
    X2,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Message {
    Hello { version: u16, name: String },
    /// Scan codes, not virtual keys, so keyboard layouts can differ per machine.
    KeyEvent { scancode: u16, extended: bool, pressed: bool },
    MouseMove { dx: i32, dy: i32 },
    MouseButton { button: MouseButton, pressed: bool },
    MouseWheel { dx: i32, dy: i32 },
    /// The remote machine now owns the keyboard and mouse.
    Enter,
    /// Input goes back to the host.
    Leave,
    Clipboard { text: String },
    /// Ask the peer to switch the monitors' input source.
    SwitchMonitors { to_remote: bool },
    Heartbeat,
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
    fn round_trip() {
        let msg = Message::KeyEvent {
            scancode: 0x1E,
            extended: false,
            pressed: true,
        };
        let line = encode(&msg).unwrap();
        assert!(line.ends_with('\n'));
        assert_eq!(decode(&line).unwrap(), msg);
    }
}
