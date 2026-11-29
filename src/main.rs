// Hide the console window in release builds on Windows.
#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod app;
mod audio;
mod cliphistory;
mod config;
mod core;
mod desktop;
mod discovery;
mod elevate;
mod files;
mod health;
mod i18n;
mod identity;
mod input;
mod install;
mod link;
mod logfile;
mod monitor;
mod osd;
mod protocol;
mod remote;
mod stats;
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
    // `--health-report <file>`: write a JSON report for the test scripts
    // and exit, without opening the window (works while the app runs).
    {
        let args: Vec<String> = std::env::args().collect();
        if let Some(i) = args.iter().position(|a| a == "--health-report") {
            let cfg = config::Config::load();
            let identity_ok = identity::load_or_create(&identity::data_dir()).is_ok();
            let report = health::report(&cfg, identity_ok);
            let json = serde_json::to_string_pretty(&report).unwrap_or_default();
            match args.get(i + 1) {
                Some(path) => {
                    let _ = std::fs::write(path, json);
                }
                None => println!("{json}"),
            }
            return Ok(());
        }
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
    let saved = config::Config::load();
    let background =
        sending.is_some() || saved.start_minimised || args.iter().any(|a| a == "--background");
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
    // Where the window was last time (if it still fits on a screen).
    let mut viewport = egui::ViewportBuilder::default().with_inner_size([760.0, 560.0]);
    if let Some([x, y, w, h]) = saved.window {
        // A monitor showing another computer is gone from Windows: only put
        // the window back if its title bar is on a screen that is here now.
        let screen = input::virtual_screen();
        let on_screen = |px: f32, py: f32| {
            px >= screen.x as f32
                && py >= screen.y as f32
                && px < (screen.x + screen.w) as f32
                && py < (screen.y + screen.h) as f32
        };
        if w >= 400.0 && h >= 300.0 && on_screen(x + 60.0, y + 15.0) {
            viewport = viewport.with_position([x, y]).with_inner_size([w, h]);
        }
    }
    let options = eframe::NativeOptions {
        viewport: viewport
            .with_min_inner_size([300.0, 90.0])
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
