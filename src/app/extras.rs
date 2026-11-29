//! Health check, statistics, clipboard history, live previews, the phone
//! remote, the mini window and remembering where the window was.

use std::time::{Duration, Instant};

use eframe::egui;

use super::{App, PreviewWindow, Tab};
use crate::core::CoreCmd;
use crate::health::{self, Finding, Fix, Level};
use crate::i18n::{tr, trf};
use crate::identity;
use crate::remote::{self, Action};
use crate::stats;
use crate::updater::UpdateState;

pub(super) fn level_color(l: Level) -> egui::Color32 {
    match l {
        Level::Ok => egui::Color32::from_rgb(80, 200, 120),
        Level::Warning => egui::Color32::from_rgb(230, 190, 60),
        Level::Problem => egui::Color32::from_rgb(235, 90, 80),
    }
}

pub(super) fn fix_label(f: Fix) -> &'static str {
    match f {
        Fix::Firewall => tr("Allow through the firewall"),
        Fix::RestartLink => tr("Restart the link"),
        Fix::OpenMachines => tr("Open Machines"),
        Fix::OpenMonitors => tr("Open Monitors"),
        Fix::InstallUpdate => tr("Update"),
        Fix::RestartAsAdmin => tr("Restart as administrator"),
    }
}

impl App {
    /// Runs the health check on what the app knows right now.
    pub(super) fn run_health(&mut self) -> Vec<Finding> {
        let seen = self
            .discovered
            .iter()
            .map(|(fp, s)| {
                (
                    fp.clone(),
                    health::Seen {
                        online: s.online(),
                        version: s.beacon.version.clone(),
                    },
                )
            })
            .collect();
        let start = self.log.len().saturating_sub(100);
        let recent_errors = self.log[start..]
            .iter()
            .filter(|l| l.starts_with("ERROR"))
            .count();
        let update = match &self.update_state {
            UpdateState::Available(r) => Some(r.version.clone()),
            _ => None,
        };
        let findings = health::check(&health::Snapshot {
            cfg: &self.cfg,
            identity_ok: self.identity.is_ok(),
            statuses: &self.statuses,
            monitors: &self.monitors,
            seen,
            capture_ok: self.capture_ok,
            my_version: crate::updater::CURRENT_VERSION,
            update,
            elevated: self.elevated,
            recent_errors,
            link_known: true,
        });
        self.health = Some(findings.clone());
        findings
    }

    pub(super) fn do_fix(&mut self, fix: Fix) {
        match fix {
            Fix::Firewall => match crate::elevate::add_firewall_rule() {
                Ok(()) => self.push_log(
                    "Asked Windows to allow DeskBridge through the firewall (private networks)"
                        .into(),
                ),
                Err(e) => self.push_log(format!("ERROR: firewall rule: {e:#}")),
            },
            Fix::RestartLink => {
                self.apply();
                self.core(CoreCmd::Start);
            }
            Fix::OpenMachines => self.tab = Tab::Machines,
            Fix::OpenMonitors => self.tab = Tab::Monitors,
            Fix::InstallUpdate => {
                if matches!(self.update_state, UpdateState::Available(_)) {
                    let _ = self.update_tx.send(crate::updater::UpdateCmd::Install);
                } else {
                    self.tab = Tab::Updates;
                }
            }
            Fix::RestartAsAdmin => match crate::elevate::restart_elevated() {
                Ok(()) => std::process::exit(0),
                Err(e) => self.push_log(format!("ERROR: {e:#}")),
            },
        }
    }

    /// The findings list with colours and Fix buttons.
    pub(super) fn findings_ui(&mut self, ui: &mut egui::Ui, findings: &[Finding]) {
        let mut fix = None;
        for (i, f) in findings.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                super::dot(ui, level_color(f.level));
                ui.label(&f.text);
                if let Some(x) = f.fix {
                    if f.level != Level::Ok
                        && ui
                            .push_id(i, |ui| ui.small_button(fix_label(x)))
                            .inner
                            .clicked()
                    {
                        fix = Some(x);
                    }
                }
            });
        }
        if let Some(x) = fix {
            self.do_fix(x);
        }
    }

    pub(super) fn health_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr("Health check"));
        ui.horizontal(|ui| {
            if ui.button(tr("Check everything")).clicked() {
                self.run_health();
            }
            ui.weak(tr(
                "Looks at the connections, monitors, hotkey and versions.",
            ));
        });
        if let Some(findings) = self.health.clone() {
            let problems = findings.iter().filter(|f| f.level != Level::Ok).count();
            if problems == 0 {
                ui.colored_label(level_color(Level::Ok), tr("Everything looks good."));
            }
            self.findings_ui(ui, &findings);
        }
    }

    /// The explanation under a log line, if one is known.
    pub(super) fn explain_ui(&mut self, ui: &mut egui::Ui, line: &str, i: usize) {
        let Some(e) = health::explain(line) else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.add_space(16.0);
            ui.colored_label(egui::Color32::from_rgb(230, 190, 60), e.cause);
            if let Some(fix) = e.fix {
                if ui
                    .push_id(("explain", i), |ui| ui.small_button(fix_label(fix)))
                    .inner
                    .clicked()
                {
                    self.do_fix(fix);
                }
            }
        });
    }

    pub(super) fn stats_ui(&mut self, ui: &mut egui::Ui) {
        let Some(core) = &self.core else {
            return;
        };
        let view = match core.stats.lock() {
            Ok(s) => s.view(chrono::Local::now()),
            Err(_) => return,
        };
        let today = chrono::Local::now().date_naive();
        let name = |k: &str| {
            if k == stats::HERE {
                self.cfg.machine_name.clone()
            } else {
                self.cfg.machine_name(k)
            }
        };
        egui::CollapsingHeader::new(tr("Time on each machine"))
            .id_salt("time-per-machine")
            .default_open(true)
            .show(ui, |ui| {
                for (title, data) in [
                    (tr("Today"), view.day(today)),
                    (tr("Last 7 days"), view.last_days(today, 7)),
                ] {
                    ui.strong(title);
                    let total: u64 = data.values().sum::<u64>().max(1);
                    if data.is_empty() {
                        ui.weak(tr("Nothing yet."));
                    }
                    let mut rows: Vec<(String, u64)> =
                        data.iter().map(|(k, v)| (name(k), *v)).collect();
                    rows.sort_by_key(|r| std::cmp::Reverse(r.1));
                    for (n, secs) in rows {
                        ui.horizontal(|ui| {
                            ui.add_sized([120.0, 18.0], egui::Label::new(n).truncate());
                            ui.add(
                                egui::ProgressBar::new(secs as f32 / total as f32)
                                    .desired_width(200.0)
                                    .text(stats::human(secs)),
                            );
                        });
                    }
                }
            });
    }

    pub(super) fn clip_history_ui(&mut self, ui: &mut egui::Ui) {
        let Some(core) = &self.core else {
            return;
        };
        let clips = core.clips.clone();
        let n = clips.lock().map(|h| h.len()).unwrap_or(0);
        let title = format!("{} ({n})", tr("Clipboard history"));
        egui::CollapsingHeader::new(title)
            .id_salt("clip-history")
            .show(ui, |ui| {
                ui.weak(tr(
                    "The last texts copied on any machine, newest first. Kept in memory only; \
                 passwords copied from password managers are left out.",
                ));
                let mut clear = false;
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.clip_query)
                            .hint_text(tr("Search"))
                            .desired_width(200.0),
                    );
                    clear = ui.button(tr("Clear")).clicked();
                });
                let Ok(mut h) = clips.lock() else {
                    return;
                };
                if clear {
                    h.clear();
                }
                let entries = h.search(&self.clip_query);
                if entries.is_empty() {
                    ui.weak(tr("Nothing copied yet."));
                }
                for (i, e) in entries.iter().enumerate() {
                    ui.push_id(("clip", i), |ui| {
                        ui.horizontal(|ui| {
                            if ui.small_button(tr("Copy")).clicked() {
                                ui.ctx().copy_text(e.text.clone());
                            }
                            ui.weak(format!("{}  {}", e.when, e.from));
                            let one_line: String =
                                e.text.split_whitespace().collect::<Vec<_>>().join(" ");
                            let short: String = one_line.chars().take(80).collect();
                            let more = if one_line.chars().count() > 80 {
                                "..."
                            } else {
                                ""
                            };
                            ui.label(format!("{short}{more}")).on_hover_text(&e.text);
                        });
                    });
                }
            });
    }

    pub(super) fn open_preview(&mut self, fingerprint: String) {
        if !self.previews.contains_key(&fingerprint) {
            self.previews
                .insert(fingerprint.clone(), PreviewWindow::default());
            self.core(CoreCmd::Preview {
                fingerprint,
                on: true,
            });
        }
    }

    pub(super) fn preview_windows(&mut self, ctx: &egui::Context) {
        let mut closed = Vec::new();
        let keys: Vec<String> = self.previews.keys().cloned().collect();
        for fp in keys {
            let title = trf("{0} (live)", &[&self.cfg.machine_name(&fp)]);
            let mut open = true;
            let p = self.previews.get_mut(&fp).expect("listed");
            egui::Window::new(title)
                .id(egui::Id::new(("preview", &fp)))
                .open(&mut open)
                .default_width(480.0)
                .resizable(true)
                .show(ctx, |ui| {
                    if p.texture.is_none() {
                        if let Some(img) = &p.image {
                            let color = egui::ColorImage::from_rgba_unmultiplied(
                                [img.width as usize, img.height as usize],
                                &img.rgba,
                            );
                            p.texture = Some(ctx.load_texture(
                                format!("preview-{fp}"),
                                color,
                                Default::default(),
                            ));
                        }
                    }
                    match &p.texture {
                        Some(t) => {
                            let w = ui.available_width().max(160.0);
                            let size = t.size_vec2();
                            ui.image((t.id(), egui::vec2(w, w * size.y / size.x.max(1.0))));
                        }
                        None => {
                            ui.spinner();
                            ui.weak(tr("Waiting for the first picture..."));
                        }
                    }
                    ui.weak(tr(
                        "About one picture a second, only while this window is open.",
                    ));
                });
            if !open {
                closed.push(fp);
            }
        }
        for fp in closed {
            self.previews.remove(&fp);
            self.core(CoreCmd::Preview {
                fingerprint: fp,
                on: false,
            });
        }
        if !self.previews.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    /// The address the phone opens.
    pub(super) fn remote_url(&self) -> Option<String> {
        let ip = self.local_ip?;
        Some(format!(
            "http://{ip}:{}/?k={}",
            self.cfg.remote_port, self.cfg.remote_key
        ))
    }

    /// Starts or stops the remote server to match the settings.
    pub(super) fn sync_remote(&mut self) {
        let want = self.cfg.remote_enabled && self.showcase.is_none();
        let running_ok = self
            .remote
            .as_ref()
            .is_some_and(|r| r.port == self.cfg.remote_port);
        if !want {
            self.remote = None;
            return;
        }
        if self.cfg.remote_key.is_empty() {
            self.cfg.remote_key = remote::new_key();
            let _ = self.cfg.save();
        }
        if running_ok && self.remote_key_running == self.cfg.remote_key {
            return;
        }
        self.remote = None;
        let Some(core) = self.core.clone() else {
            return;
        };
        let act = move |a: Action| {
            core.send(match a {
                Action::Go(fp) => CoreCmd::SwitchTo(fp),
                Action::Back => CoreCmd::Back,
                Action::Lock(fp) => CoreCmd::Remote {
                    fingerprint: fp,
                    cmd: crate::protocol::RemoteCommand::Lock,
                },
                Action::Wake(fp) => CoreCmd::Wake(fp),
                Action::Scene(s) => CoreCmd::SetScene(s),
                Action::Preset { night } => CoreCmd::Preset { night },
            })
        };
        match remote::start(
            self.cfg.remote_port,
            self.cfg.remote_key.clone(),
            self.live.clone(),
            act,
        ) {
            Ok(r) => {
                self.push_log(format!("Phone remote on port {}", r.port));
                self.remote = Some(r);
                self.remote_key_running = self.cfg.remote_key.clone();
            }
            Err(e) => self.push_log(format!("ERROR: phone remote: {e:#}")),
        }
    }

    pub(super) fn remote_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr("Phone remote"));
        let mut changed = ui
            .checkbox(
                &mut self.cfg.remote_enabled,
                tr("Control DeskBridge from a phone on the same network"),
            )
            .changed();
        if self.cfg.remote_enabled {
            ui.horizontal(|ui| {
                ui.label(tr("Port:"));
                changed |= ui
                    .add(egui::DragValue::new(&mut self.cfg.remote_port).range(1024..=65535))
                    .lost_focus();
                if ui
                    .button(tr("New address"))
                    .on_hover_text(tr("The old address stops working."))
                    .clicked()
                {
                    self.cfg.remote_key = remote::new_key();
                    changed = true;
                }
            });
            match self.remote_url() {
                Some(url) => {
                    ui.label(tr("Scan with the phone's camera, or open:"));
                    ui.horizontal(|ui| {
                        ui.monospace(&url);
                        if ui.small_button(tr("Copy")).clicked() {
                            ui.ctx().copy_text(url.clone());
                        }
                    });
                    qr_ui(ui, &url);
                }
                None => {
                    ui.weak(tr("This PC's network address is unknown."));
                }
            }
            ui.weak(tr(
                "Anyone with this address on your network can switch your machines: keep it \
                 to yourself, and make a new one if it leaks. Allow DeskBridge through the \
                 firewall if the phone cannot open it.",
            ));
        }
        if changed {
            self.save();
        }
    }

    /// The small always-on-top bar.
    pub(super) fn mini_ui(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            let drag = ui.interact(
                ui.max_rect(),
                egui::Id::new("mini-drag"),
                egui::Sense::drag(),
            );
            if drag.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            ui.horizontal_wrapped(|ui| {
                let here = self.cfg.machine_name.clone();
                let on = self
                    .active
                    .as_deref()
                    .map(|fp| self.cfg.machine_name(fp))
                    .unwrap_or(here.clone());
                super::dot(
                    ui,
                    if self.active.is_some() {
                        egui::Color32::LIGHT_BLUE
                    } else {
                        egui::Color32::GREEN
                    },
                );
                ui.strong(on);
                ui.separator();
                if self.cfg.role == crate::config::Role::Host {
                    if ui.selectable_label(self.active.is_none(), here).clicked() {
                        self.core(CoreCmd::SwitchTo(None));
                    }
                    let machines: Vec<(String, String)> = self
                        .cfg
                        .machines
                        .iter()
                        .map(|m| (identity::normalize(&m.fingerprint), m.name.clone()))
                        .collect();
                    for (fp, name) in machines {
                        let ok = self.connected(&fp);
                        let sel = self.active.as_deref() == Some(fp.as_str());
                        if ui
                            .add_enabled(ok, egui::SelectableLabel::new(sel, name))
                            .clicked()
                        {
                            self.core(CoreCmd::SwitchTo(Some(fp)));
                        }
                    }
                    if ui.small_button(tr("Back")).clicked() {
                        self.core(CoreCmd::Back);
                    }
                }
                if ui.small_button(tr("Full window")).clicked() {
                    self.set_mini(false, ctx);
                }
            });
        });
    }

    pub(super) fn set_mini(&mut self, on: bool, ctx: &egui::Context) {
        if on == self.mini {
            return;
        }
        self.mini = on;
        if on {
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                egui::WindowLevel::AlwaysOnTop,
            ));
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(460.0, 40.0)));
            if let Some([x, y]) = self.cfg.mini_window {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
            }
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                egui::WindowLevel::Normal,
            ));
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
            let [x, y, w, h] = self.cfg.window.unwrap_or([200.0, 150.0, 760.0, 560.0]);
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
        }
        self.window_seen = None;
    }

    /// Saves where the window is, once it has stayed put for two seconds.
    pub(super) fn remember_window(&mut self, ctx: &egui::Context) {
        if self.showcase.is_some() {
            return;
        }
        let (outer, inner) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
        let (Some(outer), Some(inner)) = (outer, inner) else {
            return;
        };
        let rect = [outer.min.x, outer.min.y, inner.width(), inner.height()];
        match self.window_seen {
            Some((r, since)) if r == rect => {
                if since.elapsed() > Duration::from_secs(2) {
                    let changed = if self.mini {
                        let p = Some([rect[0], rect[1]]);
                        let c = self.cfg.mini_window != p;
                        self.cfg.mini_window = p;
                        c
                    } else {
                        let c = self.cfg.window != Some(rect);
                        self.cfg.window = Some(rect);
                        c
                    };
                    if changed {
                        let _ = self.cfg.save();
                    }
                    self.window_seen = Some((rect, Instant::now() + Duration::from_secs(3600)));
                }
            }
            _ => self.window_seen = Some((rect, Instant::now())),
        }
    }
}

/// Draws `text` as a QR code.
fn qr_ui(ui: &mut egui::Ui, text: &str) {
    let Ok(code) = qrcode::QrCode::new(text.as_bytes()) else {
        return;
    };
    let n = code.width();
    let colors = code.to_colors();
    let cell = 4.0;
    let quiet = 4.0 * cell;
    let side = n as f32 * cell + 2.0 * quiet;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 4.0, egui::Color32::WHITE);
    for (i, c) in colors.iter().enumerate() {
        if *c == qrcode::Color::Dark {
            let (x, y) = ((i % n) as f32, (i / n) as f32);
            let min = rect.min + egui::vec2(quiet + x * cell, quiet + y * cell);
            p.rect_filled(
                egui::Rect::from_min_size(min, egui::vec2(cell, cell)),
                0.0,
                egui::Color32::BLACK,
            );
        }
    }
}
