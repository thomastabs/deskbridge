//! Monitor control over DDC/CI (VCP code 0x60 = input source).
//!
//! DDC calls can take hundreds of milliseconds, and the display handles are
//! not guaranteed to be `Send`, so a dedicated worker thread owns them. The GUI
//! talks to it through two channels (`Cmd` in, `Event` out).

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use ddc_hi::{Ddc, Display};
use eframe::egui;

use crate::config::InputProfile;

/// MCCS VCP feature code for "input source".
pub const INPUT_SOURCE: u8 = 0x60;

#[derive(Debug, Clone)]
pub struct MonitorInfo {
    /// Stable key used for input profiles, e.g. `AOC 24G4ZR`.
    pub id: String,
    pub name: String,
    pub current_input: Option<u16>,
    /// Input values listed in the capabilities string, if any.
    pub supported_inputs: Vec<u16>,
}

pub enum Cmd {
    Refresh,
    SetInput {
        id: String,
        value: u16,
    },
    ReadCapabilities {
        id: String,
    },
    /// Switch the monitors in `plan`, in that order, to the given side.
    /// With `quiet`, failures are not reported (used for fallbacks).
    SwitchAll {
        to_remote: bool,
        plan: Vec<(String, InputProfile)>,
        quiet: bool,
    },
}

pub enum Event {
    Monitors(Vec<MonitorInfo>),
    Capabilities { id: String, text: String },
    Info(String),
    Error(String),
}

pub fn spawn_worker(ctx: egui::Context) -> (Sender<Cmd>, Receiver<Event>) {
    let (cmd_tx, cmd_rx) = mpsc::channel::<Cmd>();
    let (ev_tx, ev_rx) = mpsc::channel::<Event>();
    thread::spawn(move || worker(cmd_rx, ev_tx, ctx));
    (cmd_tx, ev_rx)
}

/// A display plus the key and name DeskBridge uses for it.
struct Known {
    display: Display,
    key: String,
    name: String,
    caps: Option<String>,
}

/// Pulls `model(...)` out of an MCCS capabilities string.
pub fn caps_model(caps: &str) -> Option<String> {
    let start = caps.find("model(")? + "model(".len();
    let end = caps[start..].find(')')? + start;
    let model = caps[start..end].trim();
    (!model.is_empty()).then(|| model.to_string())
}

/// Pulls the values listed for VCP code 60 out of a capabilities string,
/// e.g. `vcp(... 60(0F 11 12) ...)` gives `[0x0F, 0x11, 0x12]`.
pub fn caps_inputs(caps: &str) -> Vec<u16> {
    let Some(vcp) = caps.find("vcp(") else {
        return Vec::new();
    };
    let body = &caps[vcp + 4..];
    let mut depth = 0usize;
    let mut i = 0;
    let bytes = body.as_bytes();
    while i + 2 < bytes.len() {
        match bytes[i] {
            b'(' => depth += 1,
            b')' => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            _ => {
                let at_token_start = i == 0 || matches!(bytes[i - 1], b' ' | b')');
                if depth == 0
                    && at_token_start
                    && body[i..].len() >= 3
                    && body[i..i + 2].eq_ignore_ascii_case("60")
                    && bytes[i + 2] == b'('
                {
                    let rest = &body[i + 3..];
                    let end = rest.find(')').unwrap_or(rest.len());
                    return rest[..end]
                        .split_whitespace()
                        .filter_map(|t| u16::from_str_radix(t, 16).ok())
                        .collect();
                }
            }
        }
        i += 1;
    }
    Vec::new()
}

/// `previous` is the last enumeration's keys, by position: while a monitor is
/// switching inputs it often cannot answer DDC, and keeping its old key keeps
/// its saved profile attached.
fn enumerate(ev: &dyn Fn(Event), previous: &[String]) -> Vec<Known> {
    let mut known: Vec<Known> = Vec::new();
    for (index, mut d) in Display::enumerate().into_iter().enumerate() {
        // The Windows backend only knows "Generic PnP Monitor", so read the
        // capabilities string for the real model name.
        let caps = d
            .handle
            .capabilities_string()
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned());
        let model = d
            .info
            .model_name
            .clone()
            .or_else(|| caps.as_deref().and_then(caps_model));
        let base = match (&d.info.manufacturer_id, &model) {
            (Some(m), Some(model)) => format!("{m} {model}"),
            (None, Some(model)) => model.clone(),
            _ => match previous.get(index) {
                Some(prev) => prev.clone(),
                None => d.info.id.clone(),
            },
        };
        let mut key = base.clone();
        let mut n = 2;
        while known.iter().any(|k| k.key == key) {
            key = format!("{base} #{n}");
            n += 1;
        }
        if caps.is_none() {
            ev(Event::Info(format!(
                "{key}: no capabilities string (DDC/CI may be off)"
            )));
        }
        known.push(Known {
            display: d,
            name: key.clone(),
            key,
            caps,
        });
    }
    known
}

fn describe(k: &mut Known) -> MonitorInfo {
    let current_input = k
        .display
        .handle
        .get_vcp_feature(INPUT_SOURCE)
        .ok()
        .map(|v| v.value());
    MonitorInfo {
        id: k.key.clone(),
        name: k.name.clone(),
        current_input,
        supported_inputs: k.caps.as_deref().map(caps_inputs).unwrap_or_default(),
    }
}

/// Explains a monitor that Windows no longer lists.
fn vanished(name: &str) -> String {
    format!(
        "{name}: Windows no longer sees this monitor, most likely because it is showing \
         the other machine. Switch it back from the other machine (DeskBridge running \
         there) or with the monitor's own input button."
    )
}

/// Sets one monitor's input. Windows invalidates a monitor's handle whenever
/// the monitor drops off and comes back (for example after showing another
/// input), so on failure the monitors are detected again and the command is
/// retried once with a fresh handle.
fn set_input(
    displays: &mut Vec<Known>,
    send: &dyn Fn(Event),
    id: &str,
    name: &str,
    value: u16,
) -> Result<(), String> {
    let first = match displays.iter_mut().find(|k| k.key == id) {
        Some(k) => k
            .display
            .handle
            .set_vcp_feature(INPUT_SOURCE, value)
            .map_err(|e| e.to_string()),
        None => Err("not detected".into()),
    };
    if first.is_ok() {
        return Ok(());
    }
    let previous: Vec<String> = displays.iter().map(|k| k.key.clone()).collect();
    *displays = enumerate(send, &previous);
    let infos = displays.iter_mut().map(describe).collect();
    send(Event::Monitors(infos));
    match displays.iter_mut().find(|k| k.key == id) {
        Some(k) => k
            .display
            .handle
            .set_vcp_feature(INPUT_SOURCE, value)
            .map_err(|e| format!("{name}: switching failed: {e}")),
        None => Err(vanished(name)),
    }
}

fn worker(cmd_rx: Receiver<Cmd>, ev_tx: Sender<Event>, ctx: egui::Context) {
    let mut displays: Vec<Known> = Vec::new();
    let send = |e: Event| {
        let _ = ev_tx.send(e);
        ctx.request_repaint();
    };
    let refresh = |displays: &mut Vec<Known>| {
        let previous: Vec<String> = displays.iter().map(|k| k.key.clone()).collect();
        *displays = enumerate(&send, &previous);
        let infos = displays.iter_mut().map(describe).collect();
        send(Event::Monitors(infos));
    };

    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            Cmd::Refresh => refresh(&mut displays),
            Cmd::SetInput { id, value } => {
                let name = displays
                    .iter()
                    .find(|k| k.key == id)
                    .map(|k| k.name.clone())
                    .unwrap_or(id.clone());
                match set_input(&mut displays, &send, &id, &name, value) {
                    Ok(()) => send(Event::Info(format!("{name}: input set to 0x{value:02X}"))),
                    Err(e) => send(Event::Error(e)),
                }
                // Let the monitor settle, then show what Windows sees now.
                thread::sleep(Duration::from_secs(3));
                refresh(&mut displays);
            }
            Cmd::SwitchAll {
                to_remote,
                plan,
                quiet,
            } => {
                if displays.is_empty() {
                    displays = enumerate(&send, &[]);
                }
                let side = if to_remote {
                    "other machine"
                } else {
                    "this machine"
                };
                if plan.is_empty() && !quiet {
                    send(Event::Info(
                        "no monitors are set to switch (Monitors tab)".into(),
                    ));
                }
                for (id, p) in &plan {
                    let name = if p.label.trim().is_empty() {
                        id.clone()
                    } else {
                        p.label.clone()
                    };
                    let value = if to_remote { p.remote } else { p.local };
                    match set_input(&mut displays, &send, id, &name, value) {
                        Ok(()) => send(Event::Info(format!(
                            "{name}: switched to {side} (0x{value:02X})"
                        ))),
                        Err(e) if !quiet => send(Event::Error(e)),
                        Err(_) => {}
                    }
                }
                if !quiet {
                    thread::sleep(Duration::from_secs(3));
                    refresh(&mut displays);
                }
            }
            Cmd::ReadCapabilities { id } => match displays.iter_mut().find(|k| k.key == id) {
                Some(k) => match k.display.handle.capabilities_string() {
                    Ok(bytes) => {
                        let text = String::from_utf8_lossy(&bytes).into_owned();
                        k.caps = Some(text.clone());
                        send(Event::Capabilities { id, text });
                    }
                    Err(e) => send(Event::Error(format!(
                        "{}: capabilities failed: {e}",
                        k.name
                    ))),
                },
                None => send(Event::Error(vanished(&id))),
            },
        }
    }
}

/// Monitor keys DeskBridge could not identify (DDC/CI off or unreadable).
pub fn is_unidentified(key: &str) -> bool {
    key.starts_with("Generic PnP Monitor") || key.starts_with("Generic Non-PnP Monitor")
}

/// Friendly names for common VCP 0x60 input values (MCCS 2.2).
pub fn input_name(value: u16) -> String {
    let name = match value {
        0x01 => "VGA 1",
        0x02 => "VGA 2",
        0x03 => "DVI 1",
        0x04 => "DVI 2",
        0x0F => "DisplayPort 1",
        0x10 => "DisplayPort 2",
        0x11 => "HDMI 1",
        0x12 => "HDMI 2",
        0x13 => "HDMI 3",
        0x1B => "USB-C",
        _ => "",
    };
    if name.is_empty() {
        format!("Input 0x{value:02X}")
    } else {
        format!("{name} (0x{value:02X})")
    }
}

/// The inputs worth offering for a monitor: the common ones, everything its
/// capabilities list, and whatever is currently selected.
pub fn input_choices(listed: &[u16], extra: &[u16]) -> Vec<u16> {
    let mut v: Vec<u16> = [0x0F, 0x10, 0x11, 0x12, 0x1B].to_vec();
    v.extend_from_slice(listed);
    v.extend_from_slice(extra);
    v.sort_unstable();
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAPS: &str = "(prot(monitor)type(lcd)model(24G4ZR)cmds(01 02 03 07 0C E3 F3)vcp(02 04 05 08 10 12 14(01 05 06 08 0B) 16 18 1A 52 60( 0F 11 12) 62 6C 6E 70 87 AC AE B6 C6 C8 CA CC(01 02 03 04 05 06 07 08 09 0A 0C 0D 14 16 1E) D6(01 04 05) DF FF)mswhql(1)asset_eep(40)mccs_ver(2.2))";

    #[test]
    fn input_names_and_choices() {
        assert_eq!(input_name(0x12), "HDMI 2 (0x12)");
        assert_eq!(input_name(0x55), "Input 0x55");
        assert_eq!(
            input_choices(&[0x01, 0x11], &[0x0F]),
            vec![0x01, 0x0F, 0x10, 0x11, 0x12, 0x1B]
        );
        assert!(is_unidentified("Generic PnP Monitor #2"));
        assert!(!is_unidentified("E24-29"));
    }

    #[test]
    fn model_name_from_capabilities() {
        assert_eq!(caps_model(CAPS).as_deref(), Some("24G4ZR"));
        assert_eq!(caps_model("(vcp(60(0F)))"), None);
    }

    #[test]
    fn input_values_from_capabilities() {
        assert_eq!(caps_inputs(CAPS), vec![0x0F, 0x11, 0x12]);
        // 60 inside another feature's value list is not the input source.
        assert_eq!(caps_inputs("(vcp(14(60 61) 60(03 11)))"), vec![0x03, 0x11]);
        assert!(caps_inputs("(vcp(10 12))").is_empty());
    }
}
