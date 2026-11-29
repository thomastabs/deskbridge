//! Monitor control over DDC/CI (VCP code 0x60 = input source).
//!
//! DDC calls can take hundreds of milliseconds, and the display handles are
//! not guaranteed to be `Send`, so a dedicated worker thread owns them. The GUI
//! talks to it through two channels (`Cmd` in, `Event` out).

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use ddc_hi::{Ddc, Display};
use eframe::egui;

use crate::protocol::Plan;

/// MCCS VCP feature code for "input source".
pub const INPUT_SOURCE: u8 = 0x60;
pub const BRIGHTNESS: u8 = 0x10;
pub const CONTRAST: u8 = 0x12;

#[derive(Debug, Clone)]
pub struct MonitorInfo {
    /// Stable key used for input profiles, e.g. `AOC 24G4ZR`.
    pub id: String,
    pub name: String,
    pub current_input: Option<u16>,
    /// Input values listed in the capabilities string, if any.
    pub supported_inputs: Vec<u16>,
    /// (current, maximum), when the monitor reports them.
    pub brightness: Option<(u16, u16)>,
    pub contrast: Option<(u16, u16)>,
}

#[derive(Debug)]
pub enum Cmd {
    Refresh,
    SetInput {
        id: String,
        value: u16,
    },
    ReadCapabilities {
        id: String,
    },
    /// Select these inputs, in order. With `quiet`, failures are not
    /// reported (used for best-effort fallbacks).
    Apply {
        plan: Plan,
        quiet: bool,
        /// Check afterwards and retry monitors that did not switch.
        repair: bool,
    },
    /// Set a VCP feature (brightness, contrast). Quick repeats are merged.
    SetVcp {
        id: String,
        code: u8,
        value: u16,
    },
    /// Lower the brightness of every monitor not in `except` to `percent`
    /// of its maximum, remembering the old value.
    Dim {
        except: Vec<String>,
        percent: u16,
    },
    /// Put back the brightness `Dim` changed.
    Undim,
    /// Try each input and report which show a picture, then go back.
    TestInputs {
        id: String,
        inputs: Vec<u16>,
        back: u16,
    },
}

pub enum Event {
    Monitors(Vec<MonitorInfo>),
    Capabilities {
        id: String,
        text: String,
    },
    /// Results of `TestInputs`: (input, what happened).
    Tested {
        id: String,
        results: Vec<(u16, String)>,
    },
    Info(String),
    Error(String),
}

pub fn spawn_worker(ctx: egui::Context) -> (Sender<Cmd>, Receiver<Event>) {
    let (cmd_tx, cmd_rx) = mpsc::channel::<Cmd>();
    let (ev_tx, ev_rx) = mpsc::channel::<Event>();
    let self_tx = cmd_tx.clone();
    thread::spawn(move || worker(cmd_rx, self_tx, ev_tx, ctx));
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
    let mut silent = 0;
    for (index, mut d) in Display::enumerate().into_iter().enumerate() {
        // The Windows backend only knows "Generic PnP Monitor", so read the
        // capabilities string for the real model name.
        let caps = d
            .handle
            .capabilities_string()
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned());
        // A screen that answers nothing at all cannot be switched: a
        // laptop's own screen never speaks DDC/CI. Leave it out.
        if caps.is_none() && d.handle.get_vcp_feature(INPUT_SOURCE).is_err() {
            silent += 1;
            continue;
        }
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
            say_once(
                ev,
                &format!("caps:{key}"),
                format!("{key}: no capabilities string, but it answers DDC/CI"),
            );
        }
        known.push(Known {
            display: d,
            name: key.clone(),
            key,
            caps,
        });
    }
    if silent > 0 {
        say_once(
            ev,
            "silent",
            format!(
                "{silent} screen(s) do not answer DDC/CI and are not listed (a laptop's \
                 own screen never does; for an external monitor, turn on DDC/CI in its menu)"
            ),
        );
    }
    known
}

/// Logs a message only the first time (enumeration runs on every refresh).
fn say_once(ev: &dyn Fn(Event), id: &str, text: String) {
    use std::sync::{Mutex, OnceLock};
    static SAID: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let said = SAID.get_or_init(Default::default);
    let Ok(mut m) = said.lock() else { return };
    if m.get(id) != Some(&text) {
        m.insert(id.to_string(), text.clone());
        ev(Event::Info(text));
    }
}

/// Finds the monitors and reads their state, once (for `--health-report`).
pub fn scan() -> Vec<MonitorInfo> {
    let mut known = enumerate(&|_| {}, &[]);
    known.iter_mut().map(describe).collect()
}

fn describe(k: &mut Known) -> MonitorInfo {
    let current_input = read(k, INPUT_SOURCE).map(|(v, _)| v);
    // Only ask for what the monitor says it supports; some hang on others.
    let has = |code: &str| k.caps.as_deref().is_none_or(|c| caps_has_vcp(c, code));
    let (has_b, has_c) = (has("10"), has("12"));
    MonitorInfo {
        id: k.key.clone(),
        name: k.name.clone(),
        current_input,
        supported_inputs: k.caps.as_deref().map(caps_inputs).unwrap_or_default(),
        brightness: if has_b { read(k, BRIGHTNESS) } else { None },
        contrast: if has_c { read(k, CONTRAST) } else { None },
    }
}

/// (current, maximum) of a VCP feature.
fn read(k: &mut Known, code: u8) -> Option<(u16, u16)> {
    k.display
        .handle
        .get_vcp_feature(code)
        .ok()
        .map(|v| (v.value(), v.maximum()))
}

/// Does the capabilities string list this VCP code (two hex digits)?
pub fn caps_has_vcp(caps: &str, code: &str) -> bool {
    let Some(vcp) = caps.find("vcp(") else {
        return false;
    };
    let mut depth = 0usize;
    let mut token = String::new();
    for c in caps[vcp + 4..].chars() {
        match c {
            '(' => {
                if depth == 0 && token.eq_ignore_ascii_case(code) {
                    return true;
                }
                token.clear();
                depth += 1;
            }
            ')' => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
                token.clear();
            }
            ' ' => {
                if depth == 0 && token.eq_ignore_ascii_case(code) {
                    return true;
                }
                token.clear();
            }
            c if depth == 0 => token.push(c),
            _ => {}
        }
    }
    depth == 0 && token.eq_ignore_ascii_case(code)
}

/// What a monitor did when given an input it was not on.
fn test_one(displays: &mut Vec<Known>, send: &dyn Fn(Event), id: &str, input: u16) -> String {
    if let Err(e) = set_input(displays, send, id, id, input) {
        return format!("not accepted: {e}");
    }
    // Monitors look for a signal for a few seconds before giving up.
    thread::sleep(Duration::from_secs(5));
    let previous: Vec<String> = displays.iter().map(|k| k.key.clone()).collect();
    *displays = enumerate(send, &previous);
    match displays.iter_mut().find(|k| k.key == id) {
        None => "picture (another computer is on it: the monitor left this one)".into(),
        Some(k) => match read(k, INPUT_SOURCE) {
            Some((v, _)) if v == input => "picture".into(),
            Some((v, _)) => format!("no signal (went back to {})", input_name(v)),
            None => "no answer".into(),
        },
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

fn worker(cmd_rx: Receiver<Cmd>, self_tx: Sender<Cmd>, ev_tx: Sender<Event>, ctx: egui::Context) {
    let mut displays: Vec<Known> = Vec::new();
    // Brightness before dimming, by monitor.
    let mut dimmed: HashMap<String, u16> = HashMap::new();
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
            Cmd::SetVcp {
                mut id,
                mut code,
                mut value,
            } => {
                // A slider being dragged sends many values: only the last counts.
                let mut later = Vec::new();
                while let Ok(next) = cmd_rx.try_recv() {
                    match next {
                        Cmd::SetVcp {
                            id: i,
                            code: c,
                            value: v,
                        } if i == id && c == code => value = v,
                        Cmd::SetVcp {
                            id: i,
                            code: c,
                            value: v,
                        } => {
                            if let Some(k) = displays.iter_mut().find(|k| k.key == id) {
                                let _ = k.display.handle.set_vcp_feature(code, value);
                            }
                            (id, code, value) = (i, c, v);
                        }
                        other => later.push(other),
                    }
                }
                if let Some(k) = displays.iter_mut().find(|k| k.key == id) {
                    if let Err(e) = k.display.handle.set_vcp_feature(code, value) {
                        send(Event::Error(format!(
                            "{}: could not set 0x{code:02X}: {e}",
                            k.name
                        )));
                    }
                }
                // Anything else that was queued runs after.
                for c in later {
                    let _ = self_tx.send(c);
                }
            }
            Cmd::Dim { except, percent } => {
                for k in displays.iter_mut().filter(|k| !except.contains(&k.key)) {
                    let Some((cur, max)) = read(k, BRIGHTNESS) else {
                        continue;
                    };
                    let target = (max as u32 * percent.min(100) as u32 / 100) as u16;
                    if target >= cur {
                        continue;
                    }
                    dimmed.entry(k.key.clone()).or_insert(cur);
                    if k.display.handle.set_vcp_feature(BRIGHTNESS, target).is_ok() {
                        send(Event::Info(format!("{}: dimmed", k.name)));
                    }
                }
            }
            Cmd::Undim => {
                // Monitors not here now (showing another computer) keep
                // their value for the next time.
                let keys: Vec<String> = dimmed.keys().cloned().collect();
                for key in keys {
                    if let Some(k) = displays.iter_mut().find(|k| k.key == key) {
                        let v = dimmed[&key];
                        if k.display.handle.set_vcp_feature(BRIGHTNESS, v).is_ok() {
                            dimmed.remove(&key);
                        }
                    }
                }
            }
            Cmd::TestInputs { id, inputs, back } => {
                send(Event::Info(format!(
                    "{id}: testing {} input(s), about {} seconds",
                    inputs.len(),
                    inputs.len() * 7
                )));
                let mut results = Vec::new();
                for input in inputs.into_iter().filter(|v| *v != back) {
                    let r = test_one(&mut displays, &send, &id, input);
                    results.push((input, r));
                    if set_input(&mut displays, &send, &id, &id, back).is_err() {
                        results.push((
                            back,
                            "could not switch back: use the monitor's button or the other \
                             computer"
                                .into(),
                        ));
                        break;
                    }
                    thread::sleep(Duration::from_secs(2));
                }
                send(Event::Tested { id, results });
                refresh(&mut displays);
            }
            Cmd::Apply {
                plan,
                quiet,
                repair,
            } => {
                if displays.is_empty() {
                    displays = enumerate(&send, &[]);
                }
                if plan.is_empty() && !quiet {
                    send(Event::Info(
                        "no monitors to switch for that machine (Monitors tab)".into(),
                    ));
                }
                for (id, value) in &plan {
                    let name = displays
                        .iter()
                        .find(|k| &k.key == id)
                        .map(|k| k.name.clone())
                        .unwrap_or(id.clone());
                    match set_input(&mut displays, &send, id, &name, *value) {
                        Ok(()) => send(Event::Info(format!(
                            "{name}: switched to {}",
                            input_name(*value)
                        ))),
                        Err(e) if !quiet => send(Event::Error(e)),
                        Err(_) => {}
                    }
                }
                if !quiet && !plan.is_empty() {
                    thread::sleep(Duration::from_secs(3));
                    refresh(&mut displays);
                    if repair {
                        repair_plan(&mut displays, &send, &plan);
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
                None => send(Event::Error(vanished(&id))),
            },
        }
    }
}

/// Monitors that are still here but not on the input asked for get one more
/// try. (A monitor that left Windows is showing another computer: fine.)
fn repair_plan(displays: &mut Vec<Known>, send: &dyn Fn(Event), plan: &Plan) {
    let missed: Vec<(String, u16)> = plan
        .iter()
        .filter(|(id, v)| {
            displays
                .iter_mut()
                .find(|k| &k.key == id)
                .and_then(|k| read(k, INPUT_SOURCE))
                .is_some_and(|(cur, _)| cur != *v)
        })
        .cloned()
        .collect();
    for (id, v) in missed {
        match set_input(displays, send, &id, &id, v) {
            Ok(()) => send(Event::Info(format!(
                "{id}: had not switched, tried again ({})",
                input_name(v)
            ))),
            Err(e) => send(Event::Error(e)),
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
    fn vcp_codes_from_capabilities() {
        assert!(caps_has_vcp(CAPS, "10"));
        assert!(caps_has_vcp(CAPS, "12"));
        assert!(caps_has_vcp(CAPS, "60"));
        assert!(caps_has_vcp(CAPS, "FF"));
        assert!(caps_has_vcp(CAPS, "05"));
        // 0B only appears inside 14(...)'s value list.
        assert!(!caps_has_vcp(CAPS, "0B"));
        assert!(!caps_has_vcp("(vcp(60(0F)))", "10"));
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
