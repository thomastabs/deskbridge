//! Keyboard and mouse capture/injection. Not implemented yet (milestone 2).
//!
//! Windows plan:
//! - Add the `windows` crate with the features `Win32_UI_WindowsAndMessaging`,
//!   `Win32_UI_Input_KeyboardAndMouse` and `Win32_Foundation`.
//! - Capture: `SetWindowsHookExW` with `WH_KEYBOARD_LL` and `WH_MOUSE_LL` on a
//!   thread that runs a message loop. While forwarding, return 1 from the hook
//!   to swallow the event locally. Use relative mouse deltas while remote.
//! - Inject: `SendInput` with `KEYEVENTF_SCANCODE`; mouse via relative moves.
//! - Release every held key and button when the connection drops.
//! - Limits: injected input cannot reach elevated windows, UAC prompts or the
//!   lock screen unless the agent runs elevated, and Ctrl+Alt+Del cannot be sent.
#![allow(dead_code)]

use std::sync::mpsc::Sender;

use crate::protocol::Message;

/// Runs on the machine that has the physical keyboard and mouse.
pub trait InputCapture {
    fn start(&mut self, out: Sender<Message>) -> anyhow::Result<()>;
    /// When true, local events are swallowed and sent to `out` instead.
    fn set_forwarding(&self, forwarding: bool);
    fn stop(&mut self);
}

/// Runs on the machine that receives forwarded input.
pub trait InputInject {
    fn inject(&mut self, msg: &Message) -> anyhow::Result<()>;
}
