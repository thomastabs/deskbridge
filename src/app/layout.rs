//! The layout editor on the Machines tab: drag each machine to the side of
//! this PC's screens it sits on.

use eframe::egui;

use super::App;
use crate::config::Machine;
use crate::i18n::tr;
use crate::protocol::Edge;

const SLOT: egui::Vec2 = egui::vec2(170.0, 64.0);

fn edge_name(edge: Edge) -> &'static str {
    match edge {
        Edge::None => tr("Hotkey only"),
        Edge::Left => tr("Left"),
        Edge::Right => tr("Right"),
        Edge::Top => tr("Above"),
        Edge::Bottom => tr("Below"),
    }
}

/// One drop zone. Machines in it can be dragged elsewhere.
fn slot(ui: &mut egui::Ui, machines: &[Machine], edge: Edge, moved: &mut Option<(usize, Edge)>) {
    let frame = egui::Frame::group(ui.style()).inner_margin(6.0);
    let (_, dropped) = ui.dnd_drop_zone::<usize, ()>(frame, |ui| {
        ui.set_min_size(SLOT);
        ui.vertical_centered(|ui| {
            ui.weak(edge_name(edge));
            for (i, m) in machines.iter().enumerate().filter(|(_, m)| m.edge == edge) {
                let id = egui::Id::new(("layout-machine", i));
                ui.dnd_drag_source(id, i, |ui| {
                    egui::Frame::none()
                        .fill(ui.visuals().selection.bg_fill)
                        .rounding(4.0)
                        .inner_margin(egui::Margin::symmetric(8.0, 3.0))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(&m.name).color(egui::Color32::WHITE));
                        });
                });
            }
        });
    });
    if let Some(i) = dropped {
        *moved = Some((*i, edge));
    }
}

impl App {
    pub(super) fn layout_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr("Layout"));
        if self.cfg.machines.is_empty() {
            ui.weak(tr("Add a machine below, then drag it next to this PC."));
            return;
        }
        ui.weak(tr(
            "Drag each machine to the side of this PC's screens where it sits. Moving the \
             mouse off that edge switches to it. Machines under \"Hotkey only\" are reached \
             with the hotkey or the buttons below.",
        ));
        let mut moved = None;
        let machines = self.cfg.machines.clone();
        egui::Grid::new("layout")
            .num_columns(3)
            .spacing([8.0, 8.0])
            .show(ui, |ui| {
                ui.label("");
                slot(ui, &machines, Edge::Top, &mut moved);
                ui.label("");
                ui.end_row();
                slot(ui, &machines, Edge::Left, &mut moved);
                egui::Frame::group(ui.style())
                    .fill(ui.visuals().faint_bg_color)
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.set_min_size(SLOT);
                        ui.vertical_centered(|ui| {
                            ui.add_space(14.0);
                            ui.strong(tr("This PC"));
                            ui.weak(&self.cfg.machine_name);
                        });
                    });
                slot(ui, &machines, Edge::Right, &mut moved);
                ui.end_row();
                ui.label("");
                slot(ui, &machines, Edge::Bottom, &mut moved);
                ui.label("");
                ui.end_row();
            });
        ui.add_space(4.0);
        slot(ui, &machines, Edge::None, &mut moved);
        if let Some((i, edge)) = moved {
            if let Some(m) = self.cfg.machines.get_mut(i) {
                if m.edge != edge {
                    m.edge = edge;
                    self.save();
                }
            }
        }
    }
}
