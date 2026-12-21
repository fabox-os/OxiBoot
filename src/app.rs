//! egui front-end: a three-card "forge" layout (target, source, options) with a
//! docked action bar. Logic (jobs, hashing, device refresh) lives in the other modules.

use oxiboot_core::device::{self, Device};
use oxiboot_core::hash::{self, Hashes};
use oxiboot_core::i18n::{I18n, K, LANGS};
use oxiboot_core::image::{self, ImageInfo};
use oxiboot_core::job::{Event, FsType, Job, PartScheme, Target};
use oxiboot_core::worker::cluster_choices;
use oxiboot_core::runner::{self, Running};
use crate::theme::{self, chip, chip_icon, primary_button, step_title, steel_card, BtnKind, Icon};
use eframe::egui::{self, vec2, Color32, RichText, Shape};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Image,
    Format,
}

#[derive(Default)]
struct HashState {
    running: bool,
    progress: (u64, u64),
    result: Option<Result<Hashes, String>>,
}

pub struct OxiBootApp {
    devices: Vec<Device>,
    selected: Option<String>,
    show_all: bool,
    last_scan: Instant,

    mode: Mode,
    image_path: Option<String>,
    image_info: Option<ImageInfo>,
    image_err: Option<String>,
    pick_rx: Option<Receiver<Option<String>>>,

    scheme: PartScheme,
    fs: FsType,
    label: String,
    quick: bool,
    verify: bool,
    eject: bool,
    target: Target,
    cluster: u32,
    check_bad: bool,
    bad_passes: u32,

    running: Option<Running>,
    status: String,
    progress: Option<(u64, u64)>,
    confirm: Option<Job>,
    log: Vec<String>,
    show_log: bool,
    adv_open: bool,
    show_settings: bool,
    i18n: I18n,
    result: Option<(bool, String)>,
    pending_bb: Option<Job>,

    hash: Arc<Mutex<HashState>>,
    hash_cancel: Arc<AtomicBool>,
    show_hash: bool,

    /// Development aid: `OXIBOOT_SHOT=/path.png` saves one frame and exits.
    shot_path: Option<String>,
    shot_frames: u32,
    shot_done: Arc<AtomicBool>,
}

impl OxiBootApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let i18n = I18n::load();
        theme::apply(&cc.egui_ctx, i18n.code);
        let mut a = Self {
            devices: vec![],
            selected: None,
            show_all: false,
            last_scan: Instant::now(),
            mode: Mode::Image,
            image_path: None,
            image_info: None,
            image_err: None,
            pick_rx: None,
            scheme: PartScheme::Mbr,
            fs: FsType::Fat32,
            label: String::new(),
            quick: true,
            verify: true,
            eject: false,
            target: Target::BiosUefi,
            cluster: 0,
            check_bad: false,
            bad_passes: 1,
            running: None,
            status: "Ready".into(),
            progress: None,
            confirm: None,
            log: vec![],
            show_log: false,
            adv_open: false,
            show_settings: std::env::var_os("OXIBOOT_SHOW_SETTINGS").is_some(),
            i18n,
            result: None,
            pending_bb: None,
            hash: Arc::new(Mutex::new(HashState::default())),
            hash_cancel: Arc::new(AtomicBool::new(false)),
            show_hash: false,
            shot_path: std::env::var("OXIBOOT_SHOT").ok(),
            shot_frames: 0,
            shot_done: Arc::new(AtomicBool::new(false)),
        };
        a.log("OxiBoot (Rust/egui)");
        if !runner::is_root() {
            a.log(if cfg!(windows) {
                "Not running as administrator: writes will ask for permission (UAC)."
            } else {
                "Running unprivileged: writes will ask for authentication (pkexec)."
            });
        }
        a.rescan();
        a
    }

    fn t(&self, k: K) -> &'static str {
        self.i18n.t(k)
    }

    /// Translates the few fixed status strings; worker messages pass through unchanged.
    fn status_text(&self) -> String {
        match self.status.as_str() {
            "Ready" => self.t(K::StatusReady).into(),
            "Cancelling…" => self.t(K::StatusCancelling).into(),
            "Finished" => self.t(K::StatusFinished).into(),
            "Failed" => self.t(K::StatusFailed).into(),
            "Starting…" => self.t(K::StatusStarting).into(),
            other => other.to_string(),
        }
    }

    fn log(&mut self, s: impl Into<String>) {
        self.log.push(s.into());
    }

    fn rescan(&mut self) {
        self.devices = device::enumerate(self.show_all);
        self.last_scan = Instant::now();
        if let Some(sel) = &self.selected {
            if !self.devices.iter().any(|d| &d.path == sel) {
                self.selected = None;
            }
        }
        if self.selected.is_none() {
            self.selected = self.devices.iter().find(|d| !d.system).map(|d| d.path.clone());
        }
    }

    fn selected_dev(&self) -> Option<&Device> {
        let s = self.selected.as_ref()?;
        self.devices.iter().find(|d| &d.path == s)
    }

    fn load_image(&mut self, path: String) {
        match image::inspect(&path) {
            Ok(info) => {
                if let Some(l) = &info.label {
                    self.label = l.clone();
                }
                self.log(format!("Selected image {path}"));
                self.image_info = Some(info);
                self.image_err = None;
            }
            Err(e) => {
                self.image_info = None;
                self.image_err = Some(format!("Cannot read image: {e}"));
            }
        }
        self.image_path = Some(path);
    }

    fn start_job(&mut self, job: Job, ctx: &egui::Context) {
        match runner::start(&job, {
            let c = ctx.clone();
            std::sync::Arc::new(move || c.request_repaint())
        }) {
            Ok(r) => {
                self.running = Some(r);
                self.progress = None;
                self.result = None;
                self.status = "Starting…".into();
            }
            Err(e) => {
                self.result = Some((false, e.clone()));
                self.log(format!("ERROR: {e}"));
            }
        }
    }

    fn build_job(&self) -> Option<Job> {
        let dev = self.selected.clone()?;
        Some(match self.mode {
            Mode::Image => Job::WriteImage {
                device: dev,
                image: self.image_path.clone()?,
                verify: self.verify,
                eject: self.eject,
            },
            Mode::Format => Job::Format {
                device: dev,
                scheme: self.scheme,
                fs: self.fs,
                label: self.label.clone(),
                quick: self.quick,
                target: self.target,
                cluster: self.cluster,
            },
        })
    }

    fn poll_events(&mut self, ctx: &egui::Context) {
        let mut finished = None;
        let mut evs = vec![];
        if let Some(r) = &self.running {
            while let Ok(e) = r.rx.try_recv() {
                evs.push(e);
            }
        }
        for e in evs {
            match e {
                Event::Log(l) => self.log(l),
                Event::Status(s) => {
                    self.log(s.clone());
                    self.status = s;
                    self.progress = None;
                }
                Event::Progress(d, t) => self.progress = Some((d, t)),
                Event::Done(m) => finished = Some((true, m)),
                Event::Failed(m) => finished = Some((false, m)),
                Event::Cancelled => finished = Some((false, "Cancelled".into())),
            }
        }
        if let Some((ok, msg)) = finished {
            self.running = None;
            self.log(format!("{}: {msg}", if ok { "DONE" } else { "FAILED" }));
            self.status = if ok { "Finished".into() } else { "Failed".into() };
            self.progress = None;
            if ok {
                if let Some(bb) = self.pending_bb.take() {
                    self.result = None;
                    self.start_job(bb, ctx);
                    return;
                }
            }
            self.pending_bb = None;
            self.result = Some((ok, msg));
            self.rescan();
        }
    }

    fn start_hash(&mut self, ctx: &egui::Context) {
        let Some(path) = self.image_path.clone() else { return };
        let total = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        *self.hash.lock().unwrap() = HashState { running: true, progress: (0, total), result: None };
        self.hash_cancel.store(false, Ordering::Relaxed);
        self.show_hash = true;
        let (st, cancel, ctx) = (self.hash.clone(), self.hash_cancel.clone(), ctx.clone());
        std::thread::spawn(move || {
            let st2 = st.clone();
            let ctx2 = ctx.clone();
            let mut last = Instant::now();
            let r = hash::hash_file(&path, &cancel, move |n| {
                if last.elapsed() > Duration::from_millis(100) {
                    last = Instant::now();
                    st2.lock().unwrap().progress.0 = n;
                    ctx2.request_repaint();
                }
            });
            let mut h = st.lock().unwrap();
            h.running = false;
            h.result = Some(r.map_err(|e| e.to_string()));
            ctx.request_repaint();
        });
    }

    fn pick_image(&mut self, ctx: &egui::Context) {
        if self.pick_rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        self.pick_rx = Some(rx);
        let c = ctx.clone();
        std::thread::spawn(move || {
            let p = rfd::FileDialog::new()
                .add_filter("Disk images", &["iso", "img", "raw", "bin", "gz", "xz", "bz2", "zst"])
                .add_filter("All files", &["*"])
                .pick_file()
                .map(|p| p.to_string_lossy().into_owned());
            let _ = tx.send(p);
            c.request_repaint();
        });
    }

    fn ready_to_start(&self) -> bool {
        self.running.is_none()
            && self.selected_dev().is_some_and(|d| !d.system)
            && match self.mode {
                Mode::Image => self.image_info.is_some(),
                Mode::Format => true,
            }
    }

    // ------------------------------------------------------------ sections

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            theme::logo(ui);
            let n = self.devices.len();
            let pill_text = self.i18n.tn(if n == 1 { K::DriveOne } else { K::DriveMany }, n);
            let pill_w = ui.painter().layout_no_wrap(pill_text, egui::FontId::proportional(15.0), theme::MUTED).size().x + 32.0;
            let text_w = (ui.available_width() - 16.0 * 2.0 - 42.0 - pill_w - 6.0).max(80.0);
            ui.vertical(|ui| {
                ui.set_max_width(text_w);
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut job = egui::text::LayoutJob::default();
                let font = egui::FontId::new(36.0, theme::bold_family());
                job.append("Oxi", 0.0, egui::text::TextFormat { font_id: font.clone(), color: theme::TEXT, ..Default::default() });
                job.append("Boot", 0.0, egui::text::TextFormat { font_id: font, color: theme::ORANGE, ..Default::default() });
                ui.label(job);
                // Shrink the font until the tagline fits next to the buttons (truncate only as a last resort).
                let tag = self.t(K::Tagline);
                let natural = ui.painter().layout_no_wrap(tag.into(), egui::FontId::proportional(15.0), theme::MUTED).size().x;
                let size = (15.0 * text_w / natural.max(1.0)).clamp(10.5, 15.0);
                ui.add(egui::Label::new(RichText::new(tag).size(size).color(theme::MUTED)).truncate()).on_hover_text(tag);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::icon_button(ui, Icon::Gear, self.i18n.t(K::Settings)).clicked() {
                    self.show_settings = !self.show_settings;
                }
                let n = self.devices.len();
                let word = self.i18n.tn(if n == 1 { K::DriveOne } else { K::DriveMany }, n);
                theme::pill(ui, &word, theme::MUTED);
                if self.running.is_some() {
                    theme::pill(ui, self.t(K::Busy), theme::ORANGE);
                }
            });
        });
    }

    fn target_card(&mut self, ui: &mut egui::Ui) {
        steel_card(ui, |ui| {
            step_title(ui, 1, self.t(K::TargetDrive), self.t(K::TargetHint));
            ui.horizontal(|ui| {
                let cur = self.selected_dev().map(|d| d.label()).unwrap_or_else(|| self.t(K::NoDrive).into());
                let width = ui.available_width() - 62.0;
                theme::combo(ui, "dev", Icon::Usb, &cur, width, |ui| {
                    let sysname = self.i18n.t(K::SystemDisk);
                    let items: Vec<(String, String, bool)> =
                        self.devices.iter().map(|d| (d.path.clone(), d.label(), d.system)).collect();
                    for (p, l, sys) in items {
                        let text = if sys { format!("⚠ {l} ({})", sysname) } else { l };
                        ui.selectable_value(&mut self.selected, Some(p), text);
                    }
                });
                if theme::ring_button(ui, self.i18n.t(K::Rescan)).clicked() {
                    self.rescan();
                }
            });
            if let Some(d) = self.selected_dev() {
                ui.horizontal_wrapped(|ui| {
                    if d.system {
                        chip(ui, self.i18n.t(K::SystemLocked), theme::DANGER);
                    } else if !d.mounts.is_empty() {
                        chip_icon(ui, self.i18n.t(K::Mounted), theme::OK, Some(Icon::Check));
                        ui.label(RichText::new(d.mounts.join(", ")).size(14.5).color(theme::MUTED));
                    } else {
                        chip_icon(ui, self.i18n.t(K::ReadyChip), theme::OK, Some(Icon::Check));
                    }
                });
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                // Reserve room for "Drive Health" + switch on the right; the checkbox gets the rest.
                let hl = self.i18n.t(K::DriveHealth);
                let hw = ui.painter().layout_no_wrap(hl.into(), egui::FontId::proportional(15.5), theme::TEXT).size().x;
                let left_w = (ui.available_width() - hw - 46.0 - ui.spacing().item_spacing.x * 3.0).max(60.0);
                ui.scope(|ui| {
                    ui.set_max_width(left_w);
                    if theme::checkbox(ui, &mut self.show_all, self.i18n.t(K::ShowInternal)).changed() {
                        self.rescan();
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    theme::switch(ui, &mut self.check_bad).on_hover_text(self.i18n.t(K::DriveHealthTip));
                    ui.label(RichText::new(hl).size(15.5).color(theme::TEXT));
                });
            });
        });
    }

    fn source_card(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        steel_card(ui, |ui| {
            step_title(ui, 2, self.t(K::Source), "");
            ui.horizontal(|ui| {
                ui.label(RichText::new(self.i18n.t(K::BootSelection)).size(16.0));
                let cur = match self.mode {
                    Mode::Image => self.i18n.t(K::DiskOrIso),
                    Mode::Format => self.i18n.t(K::NonBootable),
                };
                theme::combo(ui, "boot", Icon::Disc, cur, 226.0, |ui| {
                    ui.selectable_value(&mut self.mode, Mode::Image, self.i18n.t(K::DiskOrIso));
                    ui.selectable_value(&mut self.mode, Mode::Format, self.i18n.t(K::NonBootable));
                    ui.separator();
                    for name in UNAVAILABLE_BOOT {
                        ui.add_enabled(false, egui::Label::new(format!("{name} ({})", self.i18n.t(K::WindowsOnly))));
                    }
                });
            });
            ui.add_space(8.0);
            if self.mode == Mode::Format {
                ui.label(RichText::new(self.i18n.t(K::FormatInfo)).color(theme::MUTED));
                return;
            }
            ui.horizontal(|ui| {
                let name = self
                    .image_path
                    .as_deref()
                    .and_then(|p| Path::new(p).file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| self.i18n.t(K::NoImage).into());
                let col = if self.image_path.is_some() { theme::TEXT } else { theme::MUTED };
                ui.vertical(|ui| {
                    ui.label(RichText::new(name).strong().color(col));
                    if let Some(i) = self.image_info.clone() {
                        ui.horizontal_wrapped(|ui| {
                            chip(ui, if i.is_iso { "ISO 9660" } else { "RAW" }, theme::ORANGE);
                            chip(ui, &device::human_size(i.file_size), theme::MUTED);
                            if i.compression != image::Compression::None {
                                chip(ui, i.compression.name(), theme::MUTED);
                            }
                        });
                    }
                    if let Some(w) = self.image_info.as_ref().and_then(|i| i.dd_warning()) {
                        ui.colored_label(theme::WARN, format!("⚠ {w}"));
                    }
                    if let Some(e) = &self.image_err {
                        ui.colored_label(theme::DANGER, e);
                    }
                    if self.image_path.is_some() && ui.small_button(self.i18n.t(K::Checksums)).clicked() {
                        self.start_hash(ctx);
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                    if theme::button(ui, BtnKind::Accent, Some(Icon::Folder), self.i18n.t(K::ChooseImage), self.pick_rx.is_none(), 0.0).clicked() {
                        self.pick_image(ctx);
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                for t in ["ISO", "VHD", "VHDX", "etc"] {
                    theme::file_tile(ui, t);
                }
            });
        });
    }

    fn options_card(&mut self, ui: &mut egui::Ui) {
        steel_card(ui, |ui| {
            step_title(ui, 3, self.t(K::Options), "");
            match self.mode {
                Mode::Image => {
                    theme::checkbox(ui, &mut self.verify, self.i18n.t(K::Verify));
                    theme::checkbox(ui, &mut self.eject, self.i18n.t(K::Poweroff));
                }
                Mode::Format => {
                    egui::Grid::new("fmt").num_columns(2).spacing([14.0, 10.0]).show(ui, |ui| {
                        ui.label(self.i18n.t(K::PartitionScheme));
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut self.scheme, PartScheme::Mbr, "MBR");
                            ui.selectable_value(&mut self.scheme, PartScheme::Gpt, "GPT");
                        });
                        ui.end_row();

                        ui.label(self.i18n.t(K::TargetSystem));
                        egui::ComboBox::from_id_salt("target").selected_text(self.target.name()).width(230.0).show_ui(ui, |ui| {
                            for t in Target::ALL {
                                ui.selectable_value(&mut self.target, t, t.name());
                            }
                        });
                        ui.end_row();

                        ui.label(self.i18n.t(K::FileSystem));
                        ui.horizontal_wrapped(|ui| {
                            for f in FsType::ALL.into_iter().filter(|f| f.supported()) {
                                if ui.selectable_value(&mut self.fs, f, f.name()).changed() {
                                    if !cluster_choices(f).contains(&self.cluster) {
                                        self.cluster = 0;
                                    }
                                }
                            }
                        });
                        ui.end_row();

                        ui.label(self.i18n.t(K::ClusterSize));
                        egui::ComboBox::from_id_salt("cluster").selected_text(cluster_label(self.cluster, self.i18n.t(K::Default))).width(230.0).show_ui(ui, |ui| {
                            for &c in cluster_choices(self.fs) {
                                ui.selectable_value(&mut self.cluster, c, cluster_label(c, self.i18n.t(K::Default)));
                            }
                        });
                        ui.end_row();

                        ui.label(self.i18n.t(K::Label));
                        ui.add(egui::TextEdit::singleline(&mut self.label).desired_width(230.0));
                        ui.end_row();
                    });
                    theme::checkbox(ui, &mut self.quick, self.i18n.t(K::QuickFormat));
                    theme::checkbox(ui, &mut self.eject, self.i18n.t(K::Poweroff));
                }
            }

            let (arect, aresp) = ui.allocate_exact_size(vec2(ui.available_width().min(220.0), 28.0), egui::Sense::click());
            if aresp.clicked() {
                self.adv_open = !self.adv_open;
            }
            let acol = if aresp.hovered() { theme::ORANGE_HI } else { theme::TEXT };
            theme::draw_icon(
                ui.painter(),
                if self.adv_open { Icon::ChevronDown } else { Icon::ChevronRight },
                egui::pos2(arect.left() + 14.0, arect.center().y),
                18.0,
                acol,
            );
            ui.painter().text(egui::pos2(arect.left() + 40.0, arect.center().y), egui::Align2::LEFT_CENTER, self.i18n.t(K::Advanced), egui::FontId::proportional(15.5), acol);
            if self.adv_open {
                theme::checkbox(ui, &mut self.check_bad, self.i18n.t(K::BadBlocks));
                ui.add_enabled_ui(self.check_bad, |ui| {
                    ui.add(egui::Slider::new(&mut self.bad_passes, 1..=4).text(self.i18n.t(K::Passes)));
                });
                ui.add_space(6.0);
                ui.label(RichText::new(self.i18n.t(K::LinuxNa)).small().color(theme::MUTED));
                for name in UNAVAILABLE_OPTIONS {
                    let mut off = false;
                    ui.add_enabled_ui(false, |ui| theme::checkbox(ui, &mut off, name));
                }
            }
        });
    }

    fn action_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let busy = self.running.is_some();
        let ready = self.ready_to_start();
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let (r, _) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::hover());
            let ok = !matches!(self.result, Some((false, _)));
            theme::draw_icon(ui.painter(), Icon::CheckCircle, r.center(), 24.0, if ok { theme::OK } else { theme::DANGER });
            ui.label(theme::bold(self.status_text(), 17.0));
        });
        if let Some((ok, msg)) = &self.result {
            ui.colored_label(if *ok { theme::OK } else { theme::DANGER }, msg);
        }
        ui.add_space(2.0);
        // Idle shows an empty bar; the indeterminate sweep is only for a busy job without progress.
        let frac = if busy { self.progress.map(|(d, t)| frac_of(d, t)) } else { Some(0.0) };
        theme::gradient_bar(ui, frac, ui.input(|i| i.time));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let log_label = if self.show_log { self.i18n.t(K::HideLog) } else { self.i18n.t(K::Log) };
            if theme::button(ui, BtnKind::Plain, Some(Icon::Document), log_label, true, 0.0).clicked() {
                self.show_log = !self.show_log;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if busy {
                    if theme::button(ui, BtnKind::Primary, None, self.i18n.t(K::Cancel), true, 150.0).clicked() {
                        if let Some(r) = self.running.as_mut() {
                            r.cancel();
                        }
                        self.status = "Cancelling…".into();
                    }
                } else {
                    if theme::button(ui, BtnKind::Primary, Some(Icon::Play), self.i18n.t(K::Start), ready, 150.0).clicked() {
                        self.confirm = self.build_job();
                    }
                    let can_test = self.selected_dev().is_some_and(|d| !d.system);
                    if theme::button(ui, BtnKind::Plain, Some(Icon::Gauge), self.i18n.t(K::DriveTest), can_test, 0.0)
                        .on_hover_text(self.i18n.t(K::DriveTestTip))
                        .clicked()
                    {
                        if let Some(d) = self.selected.clone() {
                            self.confirm = Some(Job::BadBlocks { device: d, passes: self.bad_passes });
                        }
                    }
                }
            });
        });
        ui.add_space(16.0);
        let _ = ctx;
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let mut open = true;
        let mut pick: Option<Option<String>> = None;
        egui::Window::new(self.i18n.t(K::Settings))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_min_width(340.0);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::hover());
                    theme::draw_icon(ui.painter(), Icon::Globe, r.center(), 20.0, theme::ORANGE);
                    ui.label(theme::bold(self.i18n.t(K::Language), 16.0));
                });
                let current = match &self.i18n.choice {
                    None => self.i18n.t(K::AutoLang).to_string(),
                    Some(_) => self.i18n.native_name().to_string(),
                };
                theme::combo(ui, "lang", Icon::Globe, &current, 340.0, |ui| {
                    let auto = format!("{} – {}", self.i18n.t(K::AutoLang), oxiboot_core::i18n::detect_name());
                    if ui.selectable_label(self.i18n.choice.is_none(), auto).clicked() {
                        pick = Some(None);
                    }
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for (code, name) in LANGS {
                            let sel = self.i18n.choice.as_deref() == Some(*code);
                            if ui.selectable_label(sel, *name).clicked() {
                                pick = Some(Some((*code).to_string()));
                            }
                        }
                    });
                });
            });
        if let Some(c) = pick {
            self.i18n.set(c);
            theme::install_fonts(ctx, self.i18n.code);
        }
        if !open {
            self.show_settings = false;
        }
    }

    fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some(job) = self.confirm.clone() else { return };
        let mut close = false;
        egui::Window::new(self.i18n.t(K::ConfirmTitle))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let (dev, about) = match &job {
                    Job::WriteImage { device, .. } => (device.clone(), self.i18n.t(K::AboutWrite)),
                    Job::Format { device, .. } => (device.clone(), self.i18n.t(K::AboutFormat)),
                    Job::BadBlocks { device, .. } => (device.clone(), self.i18n.t(K::AboutTest)),
                };
                let name = self.devices.iter().find(|d| d.path == dev).map(|d| d.label()).unwrap_or(dev);
                ui.label(about);
                ui.label(RichText::new(name).strong());
                ui.add_space(6.0);
                ui.colored_label(theme::DANGER, self.i18n.t(K::EraseWarn));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, self.i18n.t(K::EraseContinue), true).clicked() {
                        close = true;
                        if self.check_bad && !matches!(job, Job::BadBlocks { .. }) {
                            if let Some(d) = self.selected.clone() {
                                self.pending_bb = Some(job.clone());
                                self.start_job(Job::BadBlocks { device: d, passes: self.bad_passes }, ctx);
                            }
                        } else {
                            self.start_job(job.clone(), ctx);
                        }
                    }
                    if ui.button(self.i18n.t(K::Cancel)).clicked() {
                        close = true;
                    }
                });
            });
        if close {
            self.confirm = None;
        }
    }

    fn hash_window(&mut self, ctx: &egui::Context) {
        if !self.show_hash {
            return;
        }
        let mut open = true;
        egui::Window::new(self.i18n.t(K::Checksums).trim_end_matches(['…', '.'])).open(&mut open).default_width(420.0).show(ctx, |ui| {
            let h = self.hash.lock().unwrap();
            if h.running {
                ui.add(egui::ProgressBar::new(frac_of(h.progress.0, h.progress.1)).show_percentage());
            }
            match &h.result {
                Some(Ok(r)) => {
                    for (n, v) in [("MD5", &r.md5), ("SHA-1", &r.sha1), ("SHA-256", &r.sha256), ("SHA-512", &r.sha512)] {
                        ui.label(RichText::new(n).small().color(theme::MUTED));
                        ui.add(egui::Label::new(RichText::new(v).monospace().size(12.0)).wrap().selectable(true));
                        ui.add_space(4.0);
                    }
                }
                Some(Err(e)) => {
                    ui.colored_label(theme::DANGER, e);
                }
                None => {}
            }
        });
        if !open {
            self.show_hash = false;
            self.hash_cancel.store(true, Ordering::Relaxed);
        }
    }
}

/// Rufus features that depend on Windows tooling and are shown disabled here.
const UNAVAILABLE_BOOT: &[&str] = &["Windows To Go", "FreeDOS", "MS-DOS", "Windows ISO (extract & customise)"];
const UNAVAILABLE_OPTIONS: &[&str] = &[
    "Persistent partition for Linux live ISOs",
    "UEFI:NTFS boot loader",
    "Windows 11 hardware check removal",
    "Windows user experience (local account, privacy)",
    "Syslinux / GRUB installation",
    "Create extended label and icon files",
];

fn cluster_label(c: u32, default: &str) -> String {
    if c == 0 {
        default.into()
    } else if c >= 1024 {
        format!("{} KB", c / 1024)
    } else {
        format!("{c} bytes")
    }
}

fn frac_of(done: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (done as f64 / total as f64).clamp(0.0, 1.0) as f32
    }
}

impl eframe::App for OxiBootApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let busy = self.running.is_some();
        if let Some(path) = self.shot_path.clone() {
            self.shot_frames += 1;
            if self.shot_frames == 60 {
                let done = self.shot_done.clone();
                ctx.request_screenshot(move |img: Arc<egui::ColorImage>| {
                    let bytes: Vec<u8> = img.as_raw().to_vec();
                    let [w, h] = img.resolution();
                    match ::image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                        Some(buf) => match buf.save(&path) {
                            Ok(()) => eprintln!("screenshot saved to {path}"),
                            Err(e) => eprintln!("screenshot failed: {e}"),
                        },
                        None => eprintln!("screenshot failed: bad buffer"),
                    }
                    done.store(true, Ordering::Relaxed);
                });
            }
            if self.shot_done.load(Ordering::Relaxed) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint();
        }
        let bg = ui.painter().add(Shape::Noop);
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        ui.painter().set(bg, theme::background(ui.max_rect(), maximized));
        self.poll_events(&ctx);

        if let Some(rx) = &self.pick_rx {
            if let Ok(res) = rx.try_recv() {
                self.pick_rx = None;
                if let Some(p) = res {
                    self.load_image(p);
                }
            }
        }
        if busy {
            ctx.request_repaint_after(Duration::from_millis(60));
        } else if self.confirm.is_none() {
            if self.last_scan.elapsed() > Duration::from_secs(2) {
                self.rescan();
            }
            ctx.request_repaint_after(Duration::from_secs(2));
        }

        egui::Panel::top("title").frame(egui::Frame::default()).show_separator_line(false).show(ui, |ui| {
            theme::title_bar(ui, &ctx);
        });

        egui::Panel::bottom("actions")
            .frame(egui::Frame::default().fill(Color32::from_black_alpha(60)).inner_margin(egui::Margin::symmetric(18, 0)))
            .show(ui, |ui| {
                self.action_bar(ui, &ctx);
            });

        if self.show_log {
            egui::Panel::bottom("log").resizable(true).default_size(150.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(self.i18n.t(K::Log).to_uppercase()).small().strong().color(theme::MUTED));
                    if ui.small_button(self.i18n.t(K::Copy)).clicked() {
                        ctx.copy_text(self.log.join("\n"));
                    }
                });
                egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                    for l in &self.log {
                        ui.label(RichText::new(l).monospace().size(12.0).color(theme::MUTED));
                    }
                });
            });
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::default().inner_margin(egui::Margin::symmetric(18, 14)))
            .show(ui, |ui| {
                self.header(ui);
                ui.add_space(8.0);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.add_enabled_ui(!busy, |ui| {
                        self.target_card(ui);
                        ui.add_space(6.0);
                        self.source_card(ui, &ctx);
                        ui.add_space(6.0);
                        self.options_card(ui);
                    });
                });
            });

        theme::resize_edges(ui, &ctx);
        self.settings_window(&ctx);
        self.confirm_window(&ctx);
        self.hash_window(&ctx);
    }
}
