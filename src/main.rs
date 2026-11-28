// Hide the console window in release builds on Windows.
#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod app;
mod config;
mod core;
mod desktop;
mod discovery;
mod elevate;
mod files;
mod i18n;
mod identity;
mod input;
mod install;
mod link;
mod logfile;
mod monitor;
mod osd;
mod protocol;
mod tls;
mod tray;
mod updater;
mod winlayout;
mod wol;

use eframe::egui;

fn main() -> eframe::Result<()> {
    // `--background` starts hidden in the tray (used when starting with Windows).
    if std::env::args().any(|a| a == "--uninstall") {
        // Run by Settings > Apps. Errors are best ignored here: nothing is shown.
        let _ = install::uninstall();
        return Ok(());
    }
    // Explorer's "Send to": `--send <fingerprint> <files...>`. Queue it for the
    // running copy (or for this one, if none is running).
    let args: Vec<String> = std::env::args().collect();
    let sending = args.iter().position(|a| a == "--send");
    if let Some(i) = sending {
        if let Some(fp) = args.get(i + 1) {
            let q = files::Queued {
                fingerprint: fp.clone(),
                paths: args[i + 2..].iter().map(Into::into).collect(),
            };
            let _ = files::queue(&files::outbox(), &q);
        }
    }
    let background = sending.is_some() || args.iter().any(|a| a == "--background");
    // After an update or a restart as administrator, the previous copy is
    // still exiting: wait for it.
    let after_update = std::env::args().any(|a| a == "--after-update" || a == "--restarted");
    // One copy per user: a second launch just brings the running one forward.
    // After an update, wait for the previous version to exit first.
    if !tray::single_instance(after_update && sending.is_none()) {
        return Ok(());
    }
    logfile::init();
    updater::cleanup_old();
    install::refresh_registration();

    let icon = egui::IconData {
        rgba: include_bytes!("../assets/icon64.rgba").to_vec(),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([760.0, 560.0])
            .with_min_inner_size([560.0, 400.0])
            .with_visible(!background)
            .with_icon(icon),
        ..Default::default()
    };

    eframe::run_native(
        "DeskBridge",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, background)))),
    )
}
