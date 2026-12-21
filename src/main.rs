//! OxiBoot: a Rust + egui port of the core of Rufus.
//! GUI runs unprivileged; disk operations run in a `--worker` child (pkexec on Linux, UAC on Windows).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod theme;

use oxiboot_core::worker;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--worker") {
        std::process::exit(worker::run_stdio());
    }
    // Windows UAC relaunch: job, event log and cancel flag are exchanged through files.
    if args.first().map(String::as_str) == Some("--worker-files") && args.len() == 4 {
        std::process::exit(worker::run_files(&args[1], &args[2], &args[3]));
    }

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/oxiboot-128.png")).ok();
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_inner_size([600.0, 940.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_min_inner_size([520.0, 700.0])
        .with_app_id("oxiboot");
    if let Some(i) = icon {
        viewport = viewport.with_icon(i);
    }
    eframe::run_native(
        "OxiBoot",
        eframe::NativeOptions { viewport, ..Default::default() },
        Box::new(|cc| Ok(Box::new(app::OxiBootApp::new(cc)))),
    )
}
