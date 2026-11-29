//! Keyboard and mouse capture (host) and injection (client).
//!
//! The Windows implementation lives in `windows.rs`. Other platforms get a
//! stub that reports "not supported", so the rest of the app (GUI, link,
//! monitor control) still builds and runs there.

// Used by the Windows backend and by tests; other platforms only need part of it.
#[cfg_attr(any(not(windows), test), allow(dead_code))]
pub mod geometry;

// Tests use the stub backend everywhere: the real hooks are process-wide
// and would clash between tests running in parallel.
#[cfg(all(windows, not(test)))]
mod windows;
#[cfg(all(windows, not(test)))]
pub use self::windows::{lock_workstation, virtual_screen, warp_cursor, Capture, Injector};

#[cfg(any(not(windows), test))]
mod unsupported;
#[cfg(any(not(windows), test))]
pub use self::unsupported::{lock_workstation, virtual_screen, warp_cursor, Capture, Injector};

use crate::config::Hotkey;
use crate::protocol::{Edge, Message};

/// What a hotkey does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyAction {
    /// Cycle: this PC -> each connected machine -> back to this PC.
    Toggle,
    /// Go to this machine (by fingerprint), or back home if already there.
    Machine(String),
    /// Back to the machine used before the current one.
    Back,
}

/// What the host-side capture reports to the controller.
#[cfg_attr(any(not(windows), test), allow(dead_code))]
#[derive(Debug, Clone)]
pub enum CaptureEvent {
    /// A keyboard or mouse event to forward while in remote mode.
    Input(Message),
    /// A hotkey was pressed. Forwarding has already stopped (fail-safe);
    /// the controller turns it back on if the new target is remote.
    Hotkey(HotkeyAction),
    /// The cursor reached one of the configured screen edges.
    EdgeHit { edge: Edge, pos: f32 },
}

/// What the capture watches for.
#[derive(Debug, Clone, Default)]
pub struct CaptureConfig {
    /// Screen edges that lead to a machine.
    pub edges: Vec<Edge>,
    pub hotkeys: Vec<(Hotkey, HotkeyAction)>,
}

/// Modifier bits, tracked by the hook from left/right key events.
#[cfg_attr(any(not(windows), test), allow(dead_code))]
pub mod mods {
    pub const CTRL: u8 = 1;
    pub const ALT: u8 = 2;
    pub const SHIFT: u8 = 4;
    pub const WIN: u8 = 8;

    /// The modifier bit for a left/right-specific virtual-key code.
    pub fn bit(vk: u32) -> u8 {
        match vk {
            0xA2 | 0xA3 | 0x11 => CTRL,
            0xA4 | 0xA5 | 0x12 => ALT,
            0xA0 | 0xA1 | 0x10 => SHIFT,
            0x5B | 0x5C => WIN,
            _ => 0,
        }
    }

    pub fn of(hk: &crate::config::Hotkey) -> u8 {
        (if hk.ctrl { CTRL } else { 0 })
            | (if hk.alt { ALT } else { 0 })
            | (if hk.shift { SHIFT } else { 0 })
            | (if hk.win { WIN } else { 0 })
    }
}

/// The action for a key press with the given held modifiers, if any.
#[cfg_attr(any(not(windows), test), allow(dead_code))]
pub fn match_hotkey(hotkeys: &[(Hotkey, HotkeyAction)], vk: u32, held: u8) -> Option<HotkeyAction> {
    hotkeys
        .iter()
        .find(|(hk, _)| hk.vk == vk && mods::of(hk) == held)
        .map(|(_, a)| a.clone())
}

/// Scales forwarded mouse movement by a percentage, carrying the remainder
/// so slow movements are not lost.
#[derive(Debug, Default)]
pub struct MouseScaler {
    rest_x: f32,
    rest_y: f32,
}

impl MouseScaler {
    pub fn scale(&mut self, dx: i32, dy: i32, percent: u16) -> (i32, i32) {
        if percent == 100 {
            return (dx, dy);
        }
        let f = percent as f32 / 100.0;
        let x = dx as f32 * f + self.rest_x;
        let y = dy as f32 * f + self.rest_y;
        let (ox, oy) = (x.trunc(), y.trunc());
        self.rest_x = x - ox;
        self.rest_y = y - oy;
        (ox as i32, oy as i32)
    }
}

pub type CaptureSink = Box<dyn Fn(CaptureEvent) + Send + Sync>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_scaling_keeps_small_movements() {
        let mut s = MouseScaler::default();
        assert_eq!(s.scale(10, -4, 100), (10, -4));
        assert_eq!(s.scale(10, 10, 200), (20, 20));
        // At 50 %, single-pixel moves add up instead of vanishing.
        let total: i32 = (0..10).map(|_| s.scale(1, 0, 50).0).sum();
        assert_eq!(total, 5);
        let (mut x, mut y) = (0, 0);
        for _ in 0..3 {
            let (a, b) = s.scale(-1, 1, 150);
            x += a;
            y += b;
        }
        assert_eq!((x, y), (-4, 4));
    }

    #[test]
    fn hotkeys_match_exact_modifiers_only() {
        let keys = vec![
            (Hotkey::key(0x91), HotkeyAction::Toggle),
            (
                Hotkey {
                    vk: 0x31,
                    ctrl: true,
                    alt: true,
                    ..Hotkey::key(0)
                },
                HotkeyAction::Machine("aa".into()),
            ),
        ];
        assert_eq!(match_hotkey(&keys, 0x91, 0), Some(HotkeyAction::Toggle));
        assert_eq!(match_hotkey(&keys, 0x91, mods::CTRL), None);
        assert_eq!(
            match_hotkey(&keys, 0x31, mods::CTRL | mods::ALT),
            Some(HotkeyAction::Machine("aa".into()))
        );
        assert_eq!(match_hotkey(&keys, 0x31, mods::CTRL), None);
        assert_eq!(mods::bit(0xA3), mods::CTRL);
        assert_eq!(mods::bit(0x41), 0);
    }
}
