//! Stand-ins for platforms without an input backend yet.
#![allow(dead_code)]

use super::geometry::Rect;
use super::{CaptureConfig, CaptureSink};
use crate::protocol::{Edge, Message};

pub struct Capture;

impl Capture {
    pub fn start(_config: CaptureConfig, _sink: CaptureSink) -> anyhow::Result<Capture> {
        anyhow::bail!("keyboard and mouse capture is only implemented on Windows")
    }

    pub fn set_forwarding(&self, _on: bool) {}

    pub fn restore_cursor(&self) {}

    pub fn unpark(&self) {}
}

#[derive(Default)]
pub struct Injector;

impl Injector {
    pub fn new() -> Self {
        Injector
    }

    pub fn inject(&mut self, _msg: &Message, _leave_edge: Edge) -> Option<f32> {
        None
    }

    pub fn release_all(&mut self) {}

    pub fn place_cursor(&self, _edge: Edge, _pos: f32) {}
}

pub fn virtual_screen() -> Rect {
    Rect {
        x: 0,
        y: 0,
        w: 1920,
        h: 1080,
    }
}

pub fn warp_cursor(_x: i32, _y: i32) {}

pub fn lock_workstation() -> anyhow::Result<()> {
    anyhow::bail!("locking the screen is only implemented on Windows")
}
