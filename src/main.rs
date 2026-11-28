// Hide the console window in release builds on Windows.
#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod app;
mod config;
mod core;
mod discovery;
mod identity;
mod input;
mod link;
mod monitor;
mod protocol;
mod tls;
mod tray;
mod updater;
mod wol;

use eframe::egui;

fn main() -> eframe::Result<()> {
    // `--background` starts hidden in the tray (used when starting with Windows).
    let background = std::env::args().any(|a| a == "--background");
    let after_update = std::env::args().any(|a| a == "--after-update");
    // One copy per user: a second launch just brings the running one forward.
    // After an update, wait for the previous version to exit first.
    if !tray::single_instance(after_update) {
        return Ok(());
    }
    updater::cleanup_old();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([760.0, 560.0])
            .with_min_inner_size([560.0, 400.0])
            .with_visible(!background),
        ..Default::default()
    };

    eframe::run_native(
        "DeskBridge",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, background)))),
    )
}
