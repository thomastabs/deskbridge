//! Monitor control over DDC/CI (VCP code 0x60 = input source).
//!
//! DDC calls can take hundreds of milliseconds, and the display handles are
//! not guaranteed to be `Send`, so a dedicated worker thread owns them. The GUI
//! talks to it through two channels (`Cmd` in, `Event` out).

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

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

fn worker(cmd_rx: Receiver<Cmd>, ev_tx: Sender<Event>, ctx: egui::Context) {
    let mut displays: Vec<Known> = Vec::new();
    let send = |e: Event| {
        let _ = ev_tx.send(e);
        ctx.request_repaint();
    };

    for cmd in cmd_rx {
        match cmd {
            Cmd::Refresh => {
                let previous: Vec<String> = displays.iter().map(|k| k.key.clone()).collect();
                displays = enumerate(&send, &previous);
                let infos = displays.iter_mut().map(describe).collect();
                send(Event::Monitors(infos));
            }
            Cmd::SetInput { id, value } => match displays.iter_mut().find(|k| k.key == id) {
                Some(k) => match k.display.handle.set_vcp_feature(INPUT_SOURCE, value) {
                    Ok(()) => send(Event::Info(format!(
                        "{}: input set to 0x{value:02X}",
                        k.name
                    ))),
                    Err(e) => send(Event::Error(format!("{}: set input failed: {e}", k.name))),
                },
                None => send(Event::Error(format!("unknown monitor {id}, press Refresh"))),
            },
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
                    let Some(k) = displays.iter_mut().find(|k| &k.key == id) else {
                        if !quiet {
                            send(Event::Info(format!("{id}: not connected, skipped")));
                        }
                        continue;
                    };
                    let name = if p.label.trim().is_empty() {
                        k.name.clone()
                    } else {
                        p.label.clone()
                    };
                    let value = if to_remote { p.remote } else { p.local };
                    match k.display.handle.set_vcp_feature(INPUT_SOURCE, value) {
                        Ok(()) => send(Event::Info(format!(
                            "{name}: switched to {side} (0x{value:02X})"
                        ))),
                        Err(e) if !quiet => send(Event::Error(format!(
                            "{name}: switch to {side} failed: {e}"
                        ))),
                        Err(_) => {}
                    }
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
                None => send(Event::Error(format!("unknown monitor {id}, press Refresh"))),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAPS: &str = "(prot(monitor)type(lcd)model(24G4ZR)cmds(01 02 03 07 0C E3 F3)vcp(02 04 05 08 10 12 14(01 05 06 08 0B) 16 18 1A 52 60( 0F 11 12) 62 6C 6E 70 87 AC AE B6 C6 C8 CA CC(01 02 03 04 05 06 07 08 09 0A 0C 0D 14 16 1E) D6(01 04 05) DF FF)mswhql(1)asset_eep(40)mccs_ver(2.2))";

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
