//! Keyboard and mouse capture (host) and injection (client).
//!
//! The Windows implementation lives in `windows.rs`. Other platforms get a
//! stub that reports "not supported", so the rest of the app (GUI, link,
//! monitor control) still builds and runs there.

// Used by the Windows backend and by tests; other platforms only need part of it.
#[cfg_attr(not(windows), allow(dead_code))]
pub mod geometry;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::{lock_workstation, virtual_screen, warp_cursor, Capture, Injector};

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
pub use self::unsupported::{lock_workstation, virtual_screen, warp_cursor, Capture, Injector};

use crate::protocol::Message;

/// Keyboard hotkey that toggles between machines (and always brings input
/// back to the host). Scroll Lock is rarely used for anything else.
pub const TOGGLE_HOTKEY_NAME: &str = "Scroll Lock";

/// What the host-side capture reports to the controller.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone)]
pub enum CaptureEvent {
    /// A keyboard or mouse event to forward while in remote mode.
    Input(Message),
    /// The toggle hotkey was pressed.
    ToggleRequested,
    /// The cursor reached the configured screen edge.
    EdgeHit { pos: f32 },
}

pub type CaptureSink = Box<dyn Fn(CaptureEvent) + Send + Sync>;
