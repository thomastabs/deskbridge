//! Windows backend: low-level hooks for capture, `SendInput` for injection.
//!
//! Limits that come from Windows itself:
//! - Injected input cannot reach elevated windows, UAC prompts or the lock
//!   screen unless DeskBridge itself runs elevated.
//! - Ctrl+Alt+Del cannot be injected.

use std::collections::HashSet;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU8, Ordering::SeqCst};
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK,
    MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetCursorPos, GetMessageW, GetSystemMetrics, PostThreadMessageW, SetCursorPos,
    SetWindowsHookExW, UnhookWindowsHookEx, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_EXTENDED,
    LLKHF_INJECTED, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_XBUTTONDOWN, WM_XBUTTONUP, XBUTTON1,
};

use super::geometry::{self, Rect};
use super::{match_hotkey, mods, CaptureConfig, CaptureEvent, CaptureSink};
use crate::protocol::{Edge, Message, MouseButton};

pub fn virtual_screen() -> Rect {
    unsafe {
        Rect {
            x: GetSystemMetrics(SM_XVIRTUALSCREEN),
            y: GetSystemMetrics(SM_YVIRTUALSCREEN),
            w: GetSystemMetrics(SM_CXVIRTUALSCREEN),
            h: GetSystemMetrics(SM_CYVIRTUALSCREEN),
        }
    }
}

pub fn cursor_pos() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

/// Locks this machine's screen, like Win+L.
pub fn lock_workstation() -> anyhow::Result<()> {
    if unsafe { windows_sys::Win32::System::Shutdown::LockWorkStation() } == 0 {
        anyhow::bail!("LockWorkStation failed");
    }
    Ok(())
}

pub fn warp_cursor(x: i32, y: i32) {
    unsafe {
        SetCursorPos(x, y);
    }
}

// ---------------------------------------------------------------- capture

/// State shared between the hook procedures and the controller.
struct Shared {
    forwarding: AtomicBool,
    anchor_x: AtomicI32,
    anchor_y: AtomicI32,
    /// Where the cursor was before entering remote mode.
    saved_x: AtomicI32,
    saved_y: AtomicI32,
    at_edge: AtomicBool,
    /// The cursor is parked in the middle of the desktop (input is remote).
    parked: AtomicBool,
    /// Virtual key of a hotkey currently held (0 = none), to ignore repeats.
    hotkey_down: AtomicU32,
    /// Held modifiers, from the hook's own key events (`mods` bits).
    held: AtomicU8,
    /// Screen edges ignored (a full-screen app is in front).
    edges_paused: AtomicBool,
    config: CaptureConfig,
    sink: CaptureSink,
}

/// The hooks are process-wide, so only one capture can run at a time.
static SHARED: RwLock<Option<Arc<Shared>>> = RwLock::new(None);

fn shared() -> Option<Arc<Shared>> {
    SHARED.read().ok().and_then(|g| g.clone())
}

/// Installs the low-level keyboard and mouse hooks. Dropping it removes them.
pub struct Capture {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl Capture {
    pub fn start(config: CaptureConfig, sink: CaptureSink) -> anyhow::Result<Capture> {
        {
            let mut slot = SHARED
                .write()
                .map_err(|_| anyhow::anyhow!("capture state poisoned"))?;
            if slot.is_some() {
                anyhow::bail!("keyboard and mouse capture is already running");
            }
            *slot = Some(Arc::new(Shared {
                forwarding: AtomicBool::new(false),
                anchor_x: AtomicI32::new(0),
                anchor_y: AtomicI32::new(0),
                saved_x: AtomicI32::new(0),
                saved_y: AtomicI32::new(0),
                at_edge: AtomicBool::new(false),
                parked: AtomicBool::new(false),
                hotkey_down: AtomicU32::new(0),
                held: AtomicU8::new(0),
                edges_paused: AtomicBool::new(false),
                config,
                sink,
            }));
        }

        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let thread = thread::Builder::new()
            .name("deskbridge-hooks".into())
            .spawn(move || unsafe {
                let module = GetModuleHandleW(null());
                let kb = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0);
                let ms = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0);
                let ok = !kb.is_null() && !ms.is_null();
                let _ = ready_tx.send((GetCurrentThreadId(), ok));
                if ok {
                    // Low-level hooks are called on this thread, through its message loop.
                    let mut msg: MSG = std::mem::zeroed();
                    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {}
                }
                if !kb.is_null() {
                    UnhookWindowsHookEx(kb);
                }
                if !ms.is_null() {
                    UnhookWindowsHookEx(ms);
                }
            })?;

        let (thread_id, ok) = ready_rx.recv()?;
        let capture = Capture {
            thread_id,
            thread: Some(thread),
        };
        if !ok {
            drop(capture);
            anyhow::bail!("SetWindowsHookExW failed; keyboard and mouse capture is unavailable");
        }
        Ok(capture)
    }

    /// Start or stop sending local input to the other machine. While on,
    /// local input is swallowed and the cursor is parked in the middle of the
    /// desktop so relative movement never gets stuck at a screen border.
    pub fn set_forwarding(&self, on: bool) {
        let Some(s) = shared() else { return };
        if !on {
            s.forwarding.store(false, SeqCst);
            return;
        }
        if !s.parked.swap(true, SeqCst) {
            let (x, y) = cursor_pos();
            s.saved_x.store(x, SeqCst);
            s.saved_y.store(y, SeqCst);
            let (cx, cy) = virtual_screen().center();
            warp_cursor(cx, cy);
            s.anchor_x.store(cx, SeqCst);
            s.anchor_y.store(cy, SeqCst);
        }
        // Modifiers held right now (e.g. Ctrl+Alt of a hotkey) would stay
        // "down" here, because their key-ups will go to the other machine.
        release_local_modifiers(s.held.load(SeqCst));
        s.forwarding.store(true, SeqCst);
    }

    /// Put the cursor back where it was before entering remote mode.
    pub fn restore_cursor(&self) {
        if let Some(s) = shared() {
            s.parked.store(false, SeqCst);
            warp_cursor(s.saved_x.load(SeqCst), s.saved_y.load(SeqCst));
        }
    }

    /// Ignore screen edges (hotkeys keep working), e.g. during a game.
    pub fn set_edges_paused(&self, paused: bool) {
        if let Some(s) = shared() {
            s.edges_paused.store(paused, SeqCst);
        }
    }

    /// Marks the cursor as no longer parked, after the caller placed it.
    pub fn unpark(&self) {
        if let Some(s) = shared() {
            s.parked.store(false, SeqCst);
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        if let Ok(mut slot) = SHARED.write() {
            *slot = None;
        }
    }
}

/// Sends key-ups for the given modifier bits (injected, so the hook ignores them).
fn release_local_modifiers(held: u8) {
    let mut inputs = Vec::new();
    for (bit, vks) in [
        (mods::CTRL, [0xA2u16, 0xA3]),
        (mods::ALT, [0xA4, 0xA5]),
        (mods::SHIFT, [0xA0, 0xA1]),
        (mods::WIN, [0x5B, 0x5C]),
    ] {
        if held & bit != 0 {
            for vk in vks {
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: vk,
                            wScan: 0,
                            dwFlags: KEYEVENTF_KEYUP,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                });
            }
        }
    }
    if !inputs.is_empty() {
        send(&inputs);
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let kb = &*(lparam as *const KBDLLHOOKSTRUCT);
        if kb.flags & LLKHF_INJECTED == 0 {
            if let Some(s) = shared() {
                let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                let bit = mods::bit(kb.vkCode);
                if bit != 0 {
                    if down {
                        s.held.fetch_or(bit, SeqCst);
                    } else {
                        s.held.fetch_and(!bit, SeqCst);
                    }
                }
                // A hotkey's main key: act once per press, never pass it on.
                if s.hotkey_down.load(SeqCst) == kb.vkCode {
                    if !down {
                        s.hotkey_down.store(0, SeqCst);
                    }
                    return 1;
                }
                if down {
                    if let Some(action) =
                        match_hotkey(&s.config.hotkeys, kb.vkCode, s.held.load(SeqCst))
                    {
                        s.hotkey_down.store(kb.vkCode, SeqCst);
                        // Fail-safe: input comes back to this machine at once,
                        // even if the controller is busy or the link is down.
                        s.forwarding.store(false, SeqCst);
                        (s.sink)(CaptureEvent::Hotkey(action));
                        return 1;
                    }
                }
                if s.forwarding.load(SeqCst) {
                    (s.sink)(CaptureEvent::Input(Message::KeyEvent {
                        scancode: kb.scanCode as u16,
                        extended: kb.flags & LLKHF_EXTENDED != 0,
                        pressed: down,
                    }));
                    return 1;
                }
            }
        }
    }
    CallNextHookEx(null_mut(), code, wparam, lparam)
}

fn high_word(v: u32) -> i16 {
    (v >> 16) as u16 as i16
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let ms = &*(lparam as *const MSLLHOOKSTRUCT);
        if ms.flags & LLMHF_INJECTED == 0 {
            if let Some(s) = shared() {
                let msg = wparam as u32;
                if s.forwarding.load(SeqCst) {
                    let button = |button, pressed| Some(Message::MouseButton { button, pressed });
                    let out = match msg {
                        WM_MOUSEMOVE => {
                            // The event is swallowed, so the cursor stays at the
                            // anchor and `pt` is where it would have gone.
                            let dx = ms.pt.x - s.anchor_x.load(SeqCst);
                            let dy = ms.pt.y - s.anchor_y.load(SeqCst);
                            (dx != 0 || dy != 0).then_some(Message::MouseMove { dx, dy })
                        }
                        WM_LBUTTONDOWN => button(MouseButton::Left, true),
                        WM_LBUTTONUP => button(MouseButton::Left, false),
                        WM_RBUTTONDOWN => button(MouseButton::Right, true),
                        WM_RBUTTONUP => button(MouseButton::Right, false),
                        WM_MBUTTONDOWN => button(MouseButton::Middle, true),
                        WM_MBUTTONUP => button(MouseButton::Middle, false),
                        WM_XBUTTONDOWN | WM_XBUTTONUP => {
                            let which = if high_word(ms.mouseData) as u16 == XBUTTON1 {
                                MouseButton::X1
                            } else {
                                MouseButton::X2
                            };
                            button(which, msg == WM_XBUTTONDOWN)
                        }
                        WM_MOUSEWHEEL => Some(Message::MouseWheel {
                            dx: 0,
                            dy: high_word(ms.mouseData) as i32,
                        }),
                        WM_MOUSEHWHEEL => Some(Message::MouseWheel {
                            dx: high_word(ms.mouseData) as i32,
                            dy: 0,
                        }),
                        _ => None,
                    };
                    if let Some(m) = out {
                        (s.sink)(CaptureEvent::Input(m));
                    }
                    return 1;
                }
                if msg == WM_MOUSEMOVE && !s.config.edges.is_empty() && !s.edges_paused.load(SeqCst)
                {
                    let r = virtual_screen();
                    let hit = s.config.edges.iter().find_map(|e| {
                        geometry::edge_hit(&r, *e, ms.pt.x, ms.pt.y).map(|pos| (*e, pos))
                    });
                    match hit {
                        Some((edge, pos)) => {
                            if !s.at_edge.swap(true, SeqCst) {
                                (s.sink)(CaptureEvent::EdgeHit { edge, pos });
                            }
                        }
                        None => s.at_edge.store(false, SeqCst),
                    }
                }
            }
        }
    }
    CallNextHookEx(null_mut(), code, wparam, lparam)
}

// ---------------------------------------------------------------- injection

fn send(inputs: &[INPUT]) {
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

fn key_input(scancode: u16, extended: bool, pressed: bool) -> INPUT {
    let mut flags = KEYEVENTF_SCANCODE;
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if !pressed {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: 0,
                wScan: scancode,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn mouse_input(dx: i32, dy: i32, data: u32, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn button_input(button: MouseButton, pressed: bool) -> INPUT {
    let (down, up, data) = match button {
        MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
        MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
        MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
        MouseButton::X1 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
        MouseButton::X2 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
    };
    mouse_input(0, 0, data, if pressed { down } else { up })
}

/// Replays forwarded input and remembers what is held down, so everything
/// can be released if the link drops mid-press.
#[derive(Default)]
pub struct Injector {
    keys: HashSet<(u16, bool)>,
    buttons: HashSet<MouseButton>,
}

impl Injector {
    pub fn new() -> Self {
        Self::default()
    }

    /// Injects one event. For mouse moves that push past `leave_edge`, nothing
    /// is injected and the position along the edge is returned instead.
    pub fn inject(&mut self, msg: &Message, leave_edge: Edge) -> Option<f32> {
        match *msg {
            Message::KeyEvent {
                scancode,
                extended,
                pressed,
            } => {
                if pressed {
                    self.keys.insert((scancode, extended));
                } else {
                    self.keys.remove(&(scancode, extended));
                }
                send(&[key_input(scancode, extended, pressed)]);
            }
            Message::MouseMove { dx, dy } => {
                let r = virtual_screen();
                let (x, y) = cursor_pos();
                if let Some(pos) = geometry::leave_hit(&r, leave_edge, x, y, dx, dy) {
                    return Some(pos);
                }
                // Absolute positioning avoids applying pointer acceleration twice.
                let (nx, ny) = r.clamp(x + dx, y + dy);
                let (ax, ay) = geometry::normalize_absolute(&r, nx, ny);
                send(&[mouse_input(
                    ax,
                    ay,
                    0,
                    MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                )]);
            }
            Message::MouseButton { button, pressed } => {
                if pressed {
                    self.buttons.insert(button);
                } else {
                    self.buttons.remove(&button);
                }
                send(&[button_input(button, pressed)]);
            }
            Message::MouseWheel { dx, dy } => {
                if dy != 0 {
                    send(&[mouse_input(0, 0, dy as u32, MOUSEEVENTF_WHEEL)]);
                }
                if dx != 0 {
                    send(&[mouse_input(0, 0, dx as u32, MOUSEEVENTF_HWHEEL)]);
                }
            }
            _ => {}
        }
        None
    }

    /// Lift every key and button that is still held.
    pub fn release_all(&mut self) {
        let mut inputs: Vec<INPUT> = self
            .keys
            .drain()
            .map(|(scancode, extended)| key_input(scancode, extended, false))
            .collect();
        inputs.extend(self.buttons.drain().map(|b| button_input(b, false)));
        if !inputs.is_empty() {
            send(&inputs);
        }
    }

    /// Put the cursor just inside `edge`, at `pos` along it.
    pub fn place_cursor(&self, edge: Edge, pos: f32) {
        if edge != Edge::None {
            let (x, y) = geometry::point_on_edge(&virtual_screen(), edge, pos, 8);
            warp_cursor(x, y);
        }
    }
}
