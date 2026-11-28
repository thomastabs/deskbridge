// Hide the console window in release builds on Windows.
#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod app;
mod config;
mod core;
mod identity;
mod input;
mod link;
mod monitor;
mod protocol;
mod tls;
mod tray;
mod updater;

use eframe::egui;

fn main() -> eframe::Result<()> {
    // `--background` starts hidden in the tray (used when starting with Windows).
    let background = std::env::args().any(|a| a == "--background");
    if std::env::args().any(|a| a == "--after-update") {
        // Give the previous version a moment to exit and free the port and hooks.
        std::thread::sleep(std::time::Duration::from_millis(1500));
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
