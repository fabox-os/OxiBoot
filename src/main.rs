//! Tuxus Boot: a Rust + egui port of the core of Rufus.
//! GUI runs unprivileged; disk operations run in a `--worker` child (pkexec).

mod app;
mod device;
mod hash;
mod i18n;
mod image;
mod job;
mod runner;
mod strings;
mod theme;
mod worker;

fn main() -> eframe::Result {
    if std::env::args().nth(1).as_deref() == Some("--worker") {
        std::process::exit(worker::run_stdio());
    }

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/tuxus-boot-128.png")).ok();
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_inner_size([600.0, 940.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_min_inner_size([520.0, 700.0])
        .with_app_id("tuxus-boot");
    if let Some(i) = icon {
        viewport = viewport.with_icon(i);
    }
    eframe::run_native(
        "Tuxus Boot",
        eframe::NativeOptions { viewport, ..Default::default() },
        Box::new(|cc| Ok(Box::new(app::TuxusBootApp::new(cc)))),
    )
}
