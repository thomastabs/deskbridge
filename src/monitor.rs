//! Monitor control over DDC/CI (VCP code 0x60 = input source).
//!
//! DDC calls can take hundreds of milliseconds, and the display handles are
//! not guaranteed to be `Send`, so a dedicated worker thread owns them. The GUI
//! talks to it through two channels (`Cmd` in, `Event` out).

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use ddc_hi::{Ddc, Display};
use eframe::egui;

use crate::config::InputProfile;

/// MCCS VCP feature code for "input source".
pub const INPUT_SOURCE: u8 = 0x60;

#[derive(Debug, Clone)]
pub struct MonitorInfo {
    pub id: String,
    pub name: String,
    pub current_input: Option<u16>,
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
    /// Switch every monitor that has a profile to the given side. With
    /// `quiet`, failures are not reported (used for best-effort fallbacks).
    SwitchAll {
        to_remote: bool,
        profiles: HashMap<String, InputProfile>,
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

fn name_of(d: &Display) -> String {
    d.info
        .model_name
        .clone()
        .unwrap_or_else(|| d.info.id.clone())
}

fn describe(d: &mut Display) -> MonitorInfo {
    let current_input = d
        .handle
        .get_vcp_feature(INPUT_SOURCE)
        .ok()
        .map(|v| v.value());
    MonitorInfo {
        id: d.info.id.clone(),
        name: name_of(d),
        current_input,
    }
}

fn worker(cmd_rx: Receiver<Cmd>, ev_tx: Sender<Event>, ctx: egui::Context) {
    let mut displays: Vec<Display> = Vec::new();
    let send = |e: Event| {
        let _ = ev_tx.send(e);
        ctx.request_repaint();
    };

    for cmd in cmd_rx {
        match cmd {
            Cmd::Refresh => {
                displays = Display::enumerate();
                let infos = displays.iter_mut().map(describe).collect();
                send(Event::Monitors(infos));
            }
            Cmd::SetInput { id, value } => match displays.iter_mut().find(|d| d.info.id == id) {
                Some(d) => match d.handle.set_vcp_feature(INPUT_SOURCE, value) {
                    Ok(()) => send(Event::Info(format!(
                        "{}: input set to {value} (0x{value:02X})",
                        name_of(d)
                    ))),
                    Err(e) => send(Event::Error(format!(
                        "{}: set input failed: {e}",
                        name_of(d)
                    ))),
                },
                None => send(Event::Error(format!("unknown monitor {id}, press Refresh"))),
            },
            Cmd::SwitchAll {
                to_remote,
                profiles,
                quiet,
            } => {
                if displays.is_empty() {
                    displays = Display::enumerate();
                }
                let side = if to_remote {
                    "other machine"
                } else {
                    "this machine"
                };
                for d in displays.iter_mut() {
                    let Some(p) = profiles.get(&d.info.id) else {
                        if !quiet {
                            send(Event::Info(format!(
                                "{}: no input profile saved, skipped",
                                name_of(d)
                            )));
                        }
                        continue;
                    };
                    let value = if to_remote { p.remote } else { p.local };
                    match d.handle.set_vcp_feature(INPUT_SOURCE, value) {
                        Ok(()) => send(Event::Info(format!(
                            "{}: switched to {side} (0x{value:02X})",
                            name_of(d)
                        ))),
                        Err(e) if !quiet => send(Event::Error(format!(
                            "{}: switch to {side} failed: {e}",
                            name_of(d)
                        ))),
                        Err(_) => {}
                    }
                }
            }
            Cmd::ReadCapabilities { id } => match displays.iter_mut().find(|d| d.info.id == id) {
                Some(d) => match d.handle.capabilities_string() {
                    Ok(bytes) => send(Event::Capabilities {
                        id,
                        text: String::from_utf8_lossy(&bytes).into_owned(),
                    }),
                    Err(e) => send(Event::Error(format!(
                        "{}: capabilities failed: {e}",
                        name_of(d)
                    ))),
                },
                None => send(Event::Error(format!("unknown monitor {id}, press Refresh"))),
            },
        }
    }
}
