//! Visual identity: deep navy surfaces, rounded dark cards and ember-orange accents.
//! Everything is drawn with egui painters (icons included) so no extra assets are needed.

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontFamily, FontId, Margin, Mesh, Painter, Pos2, Rect, Sense, Shape,
    Stroke, StrokeKind,
};

pub const BG_TOP: Color32 = Color32::from_rgb(0x12, 0x19, 0x2d);
pub const BG_BOT: Color32 = Color32::from_rgb(0x0a, 0x0e, 0x1a);
pub const CARD_TOP: Color32 = Color32::from_rgb(0x1b, 0x23, 0x3c);
pub const CARD_BOT: Color32 = Color32::from_rgb(0x12, 0x18, 0x2b);
pub const FIELD: Color32 = Color32::from_rgb(0x15, 0x1c, 0x31);
pub const FIELD_HI: Color32 = Color32::from_rgb(0x1e, 0x27, 0x42);
pub const TRACK: Color32 = Color32::from_rgb(0x0f, 0x14, 0x24);
pub const EDGE: Color32 = Color32::from_rgb(0x2c, 0x36, 0x55);
pub const EDGE_HI: Color32 = Color32::from_rgb(0x41, 0x4d, 0x72);
pub const TEXT: Color32 = Color32::from_rgb(0xEC, 0xF0, 0xF8);
pub const MUTED: Color32 = Color32::from_rgb(0xA3, 0xAE, 0xC4);
pub const ORANGE: Color32 = Color32::from_rgb(0xF0, 0x74, 0x1E);
pub const ORANGE_HI: Color32 = Color32::from_rgb(0xFF, 0x92, 0x3A);
pub const ORANGE_LO: Color32 = Color32::from_rgb(0xD9, 0x5A, 0x0C);
pub const OK: Color32 = Color32::from_rgb(0x4C, 0xD1, 0x7A);
pub const WARN: Color32 = Color32::from_rgb(0xF2, 0xC1, 0x4E);
pub const DANGER: Color32 = Color32::from_rgb(0xF0, 0x6A, 0x60);

const RADIUS: u8 = 16;
pub const WINDOW_RADIUS: u8 = 12;

pub fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn bold(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).font(FontId::new(size, bold_family()))
}

/// (file, collection index) candidates for a CJK-capable font, per language.
fn cjk_candidates(code: &str) -> &'static [(&'static str, u32)] {
    match code {
        "ja" => &[
            ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 0),
            ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 0),
            ("C:\\Windows\\Fonts\\YuGothR.ttc", 0),
            ("C:\\Windows\\Fonts\\meiryo.ttc", 0),
            ("/System/Library/Fonts/Hiragino Sans GB.ttc", 0),
        ],
        "ko" => &[
            ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 1),
            ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 1),
            ("C:\\Windows\\Fonts\\malgun.ttf", 0),
            ("/System/Library/Fonts/AppleSDGothicNeo.ttc", 0),
        ],
        "zh" => &[
            ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 2),
            ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 2),
            ("C:\\Windows\\Fonts\\msyh.ttc", 0),
            ("/System/Library/Fonts/PingFang.ttc", 0),
        ],
        _ => &[],
    }
}

/// Installs Noto Sans (when present) plus a CJK fallback for the selected language.
pub fn install_fonts(ctx: &egui::Context, lang: &str) {
    use std::sync::Arc;
    const DIRS: [&str; 3] = ["/usr/share/fonts/truetype/noto", "/usr/share/fonts/noto", "/usr/share/fonts/TTF"];
    let read = |name: &str| DIRS.iter().find_map(|d| std::fs::read(format!("{d}/{name}")).ok());
    let mut fonts = egui::FontDefinitions::default();
    let fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut bold_list = vec![];
    if let Some(b) = read("NotoSans-Bold.ttf") {
        fonts.font_data.insert("rb-bold".into(), Arc::new(egui::FontData::from_owned(b)));
        bold_list.push("rb-bold".to_string());
    }
    if let Some(r) = read("NotoSans-Regular.ttf") {
        fonts.font_data.insert("rb-regular".into(), Arc::new(egui::FontData::from_owned(r)));
        fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "rb-regular".into());
        if bold_list.is_empty() {
            bold_list.push("rb-regular".into());
        }
    }
    bold_list.extend(fallback);
    // CJK glyphs come from a system font, appended as the last resort for both families.
    for (path, index) in cjk_candidates(lang) {
        if let Ok(bytes) = std::fs::read(path) {
            let mut data = egui::FontData::from_owned(bytes);
            data.index = *index;
            fonts.font_data.insert("rb-cjk".into(), Arc::new(data));
            fonts.families.get_mut(&FontFamily::Proportional).unwrap().push("rb-cjk".into());
            bold_list.push("rb-cjk".into());
            break;
        }
    }
    fonts.families.insert(bold_family(), bold_list);
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context, lang: &str) {
    install_fonts(ctx, lang);
    // Always dark: otherwise a light OS theme makes egui swap in its own light style.
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = CARD_BOT;
    v.window_stroke = Stroke::new(1.0, EDGE);
    v.window_corner_radius = CornerRadius::same(14);
    v.extreme_bg_color = TRACK;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = ORANGE_LO.gamma_multiply(0.6);
    v.selection.stroke = Stroke::new(1.0, ORANGE);
    v.hyperlink_color = ORANGE_HI;
    let r = CornerRadius::same(12);
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = r;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, EDGE);
    v.widgets.inactive.weak_bg_fill = FIELD;
    v.widgets.inactive.bg_fill = FIELD;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, EDGE_HI);
    v.widgets.hovered.weak_bg_fill = FIELD_HI;
    v.widgets.hovered.bg_fill = FIELD_HI;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, ORANGE.gamma_multiply(0.7));
    v.widgets.open.weak_bg_fill = FIELD_HI;
    v.widgets.open.bg_fill = FIELD_HI;
    v.widgets.open.bg_stroke = Stroke::new(1.0, ORANGE.gamma_multiply(0.7));
    v.widgets.active.weak_bg_fill = ORANGE_LO.gamma_multiply(0.5);
    v.widgets.active.bg_fill = ORANGE_LO.gamma_multiply(0.5);
    ctx.set_visuals(v);

    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = vec2(10.0, 8.0);
        s.spacing.button_padding = vec2(14.0, 6.0);
        s.spacing.interact_size.y = 36.0;
        s.text_styles.insert(egui::TextStyle::Heading, FontId::proportional(22.0));
        s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(15.0));
        s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(15.0));
        s.text_styles.insert(egui::TextStyle::Small, FontId::proportional(12.5));
        s.text_styles.insert(egui::TextStyle::Monospace, FontId::monospace(13.0));
    });
}

// ------------------------------------------------------------ shape helpers

/// Vertical two-colour gradient filling `r` (corners square).
pub fn vgrad(r: Rect, top: Color32, bottom: Color32) -> Shape {
    let mut m = Mesh::default();
    m.colored_vertex(r.left_top(), top);
    m.colored_vertex(r.right_top(), top);
    m.colored_vertex(r.right_bottom(), bottom);
    m.colored_vertex(r.left_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    Shape::mesh(m)
}

/// Horizontal two-colour gradient filling `r`.
pub fn hgrad(r: Rect, left: Color32, right: Color32) -> Shape {
    let mut m = Mesh::default();
    m.colored_vertex(r.left_top(), left);
    m.colored_vertex(r.right_top(), right);
    m.colored_vertex(r.right_bottom(), right);
    m.colored_vertex(r.left_bottom(), left);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    Shape::mesh(m)
}

/// Rounded rectangle with a vertical gradient (banded strips; only the outer strips are rounded).
fn rounded_vgrad(r: Rect, radius: u8, top: Color32, bot: Color32) -> Vec<Shape> {
    const BANDS: usize = 24;
    let mut v = vec![];
    for i in 0..BANDS {
        let t0 = i as f32 / BANDS as f32;
        let t1 = (i + 1) as f32 / BANDS as f32;
        let y0 = r.top() + r.height() * t0;
        let y1 = r.top() + r.height() * t1;
        let col = top.lerp_to_gamma(bot, t0);
        let rad = CornerRadius {
            nw: if i == 0 { radius } else { 0 },
            ne: if i == 0 { radius } else { 0 },
            sw: if i == BANDS - 1 { radius } else { 0 },
            se: if i == BANDS - 1 { radius } else { 0 },
        };
        let y1 = if i == BANDS - 1 { y1 } else { y1 + 0.6 };
        v.push(Shape::rect_filled(Rect::from_min_max(pos2(r.left(), y0), pos2(r.right(), y1)), rad, col));
    }
    v
}

// ------------------------------------------------------------ icons

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Usb,
    Refresh,
    ChevronDown,
    ChevronRight,
    Check,
    CheckCircle,
    Disc,
    Folder,
    Document,
    Gauge,
    Play,
    Minimize,
    Maximize,
    Close,
    Gear,
    Globe,
}

/// Draws `icon` centred on `c`, fitting a `s`×`s` box.
pub fn draw_icon(p: &Painter, icon: Icon, c: Pos2, s: f32, col: Color32) {
    let w = (s * 0.1).clamp(1.4, 2.4);
    let st = Stroke::new(w, col);
    let at = |x: f32, y: f32| pos2(c.x + x * s, c.y + y * s);
    let poly = |pts: &[(f32, f32)], closed: bool| {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| at(x, y)).collect();
        if closed {
            p.add(Shape::closed_line(v, st));
        } else {
            p.add(Shape::line(v, st));
        }
    };
    match icon {
        Icon::Usb => {
            // Flash drive, plug pointing left.
            poly(&[(-0.5, -0.17), (-0.12, -0.17), (-0.12, 0.17), (-0.5, 0.17)], true);
            p.circle_filled(at(-0.34, -0.0), s * 0.045, col);
            p.rect_stroke(Rect::from_min_max(at(-0.12, -0.3), at(0.5, 0.3)), CornerRadius::same((s * 0.12) as u8), st, StrokeKind::Middle);
        }
        Icon::Refresh => {
            let r = 0.36;
            let (a0, a1) = (0.9_f32, 5.55_f32);
            let pts: Vec<Pos2> = (0..=32)
                .map(|i| {
                    let a = a0 + (a1 - a0) * i as f32 / 32.0;
                    at(r * a.cos(), r * a.sin())
                })
                .collect();
            p.add(Shape::line(pts, st));
            let (ca, sa) = (a1.cos(), a1.sin());
            let tip = at(r * ca - sa * 0.17, r * sa + ca * 0.17);
            let w1 = at((r + 0.15) * ca, (r + 0.15) * sa);
            let w2 = at((r - 0.15) * ca, (r - 0.15) * sa);
            p.add(Shape::convex_polygon(vec![w1, tip, w2], col, Stroke::NONE));
        }
        Icon::ChevronDown => poly(&[(-0.3, -0.12), (0.0, 0.18), (0.3, -0.12)], false),
        Icon::ChevronRight => poly(&[(-0.12, -0.3), (0.18, 0.0), (-0.12, 0.3)], false),
        Icon::Check => poly(&[(-0.36, 0.02), (-0.1, 0.28), (0.38, -0.26)], false),
        Icon::CheckCircle => {
            p.circle_stroke(c, s * 0.46, st);
            poly(&[(-0.22, 0.02), (-0.04, 0.2), (0.25, -0.15)], false);
        }
        Icon::Disc => {
            p.circle_stroke(c, s * 0.44, st);
            p.circle_stroke(c, s * 0.13, st);
        }
        Icon::Folder => poly(&[(-0.5, -0.32), (-0.18, -0.32), (-0.06, -0.19), (0.5, -0.19), (0.5, 0.36), (-0.5, 0.36)], true),
        Icon::Document => {
            poly(&[(-0.32, -0.5), (0.08, -0.5), (0.36, -0.22), (0.36, 0.5), (-0.32, 0.5)], true);
            poly(&[(0.08, -0.5), (0.08, -0.22), (0.36, -0.22)], false);
            poly(&[(-0.16, 0.05), (0.2, 0.05)], false);
            poly(&[(-0.16, 0.26), (0.2, 0.26)], false);
        }
        Icon::Gauge => {
            let r = 0.46;
            let pts: Vec<Pos2> = (0..=28)
                .map(|i| {
                    let a = std::f32::consts::PI * (0.88 + 1.24 * i as f32 / 28.0);
                    at(r * a.cos(), 0.12 + r * a.sin())
                })
                .collect();
            p.add(Shape::line(pts, st));
            poly(&[(0.0, 0.12), (0.22, -0.16)], false);
            p.circle_filled(at(0.0, 0.12), s * 0.07, col);
        }
        Icon::Play => poly(&[(-0.24, -0.38), (0.4, 0.0), (-0.24, 0.38)], true),
        Icon::Minimize => poly(&[(-0.3, 0.0), (0.3, 0.0)], false),
        Icon::Maximize => {
            p.rect_stroke(Rect::from_center_size(c, vec2(s * 0.56, s * 0.56)), CornerRadius::same(2), st, StrokeKind::Middle);
        }
        Icon::Gear => {
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let (ca, sa) = (a.cos(), a.sin());
                p.add(Shape::line_segment([at(0.34 * ca, 0.34 * sa), at(0.48 * ca, 0.48 * sa)], Stroke::new(w * 1.9, col)));
            }
            p.circle_stroke(c, s * 0.34, st);
            p.circle_stroke(c, s * 0.14, st);
        }
        Icon::Globe => {
            p.circle_stroke(c, s * 0.44, st);
            p.add(Shape::line_segment([at(-0.44, 0.0), at(0.44, 0.0)], st));
            p.add(Shape::ellipse_stroke(c, vec2(s * 0.19, s * 0.44), st));
        }
        Icon::Close => {
            poly(&[(-0.28, -0.28), (0.28, 0.28)], false);
            poly(&[(0.28, -0.28), (-0.28, 0.28)], false);
        }
    }
}

// ------------------------------------------------------------ containers

/// A dark rounded panel. The background is painted after the contents are laid out.
pub fn steel_card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let idx = ui.painter().add(Shape::Noop);
    let out = egui::Frame::default()
        .inner_margin(Margin::symmetric(18, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
    let r = out.response.rect;
    let mut v = rounded_vgrad(r, RADIUS, CARD_TOP, CARD_BOT);
    v.push(Shape::line_segment(
        [pos2(r.left() + RADIUS as f32, r.top() + 0.5), pos2(r.right() - RADIUS as f32, r.top() + 0.5)],
        Stroke::new(1.0, Color32::from_white_alpha(22)),
    ));
    v.push(Shape::rect_stroke(r, RADIUS, Stroke::new(1.0, EDGE), StrokeKind::Inside));
    ui.painter().set(idx, Shape::Vec(v));
}

/// Numbered step: glowing orange badge plus title.
pub fn step_title(ui: &mut egui::Ui, n: u8, title: &str, hint: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        let (rect, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
        let p = ui.painter();
        let c = rect.center();
        p.circle_filled(c, 18.0, ORANGE.gamma_multiply(0.14));
        p.circle_filled(c, 15.5, Color32::from_rgb(0x6e, 0x31, 0x10));
        p.circle_filled(c - vec2(0.0, 4.0), 10.0, ORANGE.gamma_multiply(0.18));
        p.circle_stroke(c, 15.0, Stroke::new(2.0, ORANGE));
        p.text(c, Align2::CENTER_CENTER, n.to_string(), FontId::new(16.0, bold_family()), Color32::WHITE);
        ui.label(bold(title, 20.0));
        if !hint.is_empty() {
            ui.label(egui::RichText::new(hint).color(MUTED).size(13.5));
        }
    });
    ui.add_space(0.0);
}

/// Small rounded status pill, optionally with a leading icon.
pub fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    chip_icon(ui, text, color, None);
}

pub fn chip_icon(ui: &mut egui::Ui, text: &str, color: Color32, icon: Option<Icon>) {
    egui::Frame::default()
        .fill(color.gamma_multiply(0.16))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.55)))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(12, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if let Some(ic) = icon {
                    let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    draw_icon(ui.painter(), ic, r.center(), 15.0, color);
                }
                ui.label(egui::RichText::new(text).color(color).size(14.0));
            });
        });
}

/// Large outlined pill (the "1 drive" counter in the header).
pub fn pill(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::default()
        .fill(Color32::TRANSPARENT)
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(16, 9))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).color(color).size(15.0));
        });
}

/// Small dark tile labelled with a file type, as shown bottom-left of the Source card.
pub fn file_tile(ui: &mut egui::Ui, label: &str) {
    egui::Frame::default()
        .fill(FIELD_HI)
        .stroke(Stroke::new(1.0, EDGE))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(11, 6))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(label).color(MUTED).size(14.5));
        });
}

// ------------------------------------------------------------ controls

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    /// Solid ember-orange call to action.
    Primary,
    /// Dark orange glass with a bright rim.
    Accent,
    /// Quiet dark button with a grey rim.
    Plain,
}

/// Rounded button with an optional vector icon. `min_w` is the minimum width.
pub fn button(ui: &mut egui::Ui, kind: BtnKind, icon: Option<Icon>, text: &str, enabled: bool, min_w: f32) -> egui::Response {
    let font = FontId::new(16.0, if kind == BtnKind::Primary { bold_family() } else { FontFamily::Proportional });
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, Color32::WHITE);
    let icon_w = if icon.is_some() { 26.0 } else { 0.0 };
    let w = (galley.size().x + icon_w + 40.0).max(min_w);
    let size = vec2(w, 42.0);
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let hot = enabled && resp.hovered();
    let dim = if enabled { 1.0 } else { 0.7 };
    let fade = |c: Color32| c.lerp_to_gamma(BG_BOT, 1.0 - dim);
    let rad = CornerRadius::same(12);
    let p = ui.painter();
    match kind {
        BtnKind::Primary => {
            let (top, bot) = if hot { (ORANGE_HI, ORANGE) } else { (ORANGE, ORANGE_LO) };
            for s in rounded_vgrad(rect, 12, fade(top), fade(bot)) {
                p.add(s);
            }
            p.rect_stroke(rect, rad, Stroke::new(1.0, fade(ORANGE_HI.gamma_multiply(0.6))), StrokeKind::Inside);
        }
        BtnKind::Accent => {
            let (top, bot) = if hot {
                (Color32::from_rgb(0x72, 0x3a, 0x14), Color32::from_rgb(0x4a, 0x26, 0x10))
            } else {
                (Color32::from_rgb(0x5c, 0x2f, 0x12), Color32::from_rgb(0x3a, 0x1f, 0x10))
            };
            for s in rounded_vgrad(rect, 12, fade(top), fade(bot)) {
                p.add(s);
            }
            p.rect_stroke(rect, rad, Stroke::new(1.5, fade(ORANGE)), StrokeKind::Inside);
        }
        BtnKind::Plain => {
            let (top, bot) = if hot { (FIELD_HI, FIELD) } else { (FIELD, TRACK) };
            for s in rounded_vgrad(rect, 12, fade(top), fade(bot)) {
                p.add(s);
            }
            p.rect_stroke(rect, rad, Stroke::new(1.0, if hot { EDGE_HI } else { EDGE }), StrokeKind::Inside);
        }
    }
    let col = if enabled { Color32::WHITE } else { MUTED };
    let content_w = galley.size().x + icon_w;
    let x0 = rect.center().x - content_w / 2.0;
    if let Some(ic) = icon {
        let ic_col = match kind {
            BtnKind::Plain if enabled => Color32::from_rgb(0xC6, 0xCF, 0xE2),
            _ => col,
        };
        draw_icon(p, ic, pos2(x0 + 10.0, rect.center().y), 20.0, ic_col);
    }
    let gp = pos2(x0 + icon_w, rect.center().y - galley.size().y / 2.0);
    p.galley(gp, galley, col);
    resp
}

/// Dark combo box with a leading icon and a custom chevron.
pub fn combo<R>(ui: &mut egui::Ui, id: &str, icon: Icon, text: &str, width: f32, add: impl FnOnce(&mut egui::Ui) -> R) {
    let out = egui::ComboBox::from_id_salt(id)
        .width(width)
        .truncate()
        .selected_text(format!("        {text}"))
        .icon(|ui, rect, vis, _open| {
            draw_icon(ui.painter(), Icon::ChevronDown, rect.center(), 18.0, vis.fg_stroke.color);
        })
        .show_ui(ui, add);
    let r = out.response.rect;
    draw_icon(ui.painter(), icon, pos2(r.left() + 24.0, r.center().y), 19.0, Color32::from_rgb(0xC6, 0xCF, 0xE2));
}

/// Square rounded rescan button with a refresh glyph.
pub fn ring_button(ui: &mut egui::Ui, tooltip: &str) -> egui::Response {
    icon_button(ui, Icon::Refresh, tooltip)
}

/// Square rounded button showing one orange icon.
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, tooltip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::click());
    let hot = resp.hovered();
    let p = ui.painter();
    let (top, bot) = if hot { (FIELD_HI, FIELD) } else { (FIELD, TRACK) };
    for s in rounded_vgrad(rect, 12, top, bot) {
        p.add(s);
    }
    p.rect_stroke(rect, CornerRadius::same(12), Stroke::new(1.0, if hot { ORANGE.gamma_multiply(0.7) } else { EDGE_HI }), StrokeKind::Inside);
    draw_icon(p, icon, rect.center(), 22.0, if hot { ORANGE_HI } else { ORANGE });
    resp.on_hover_text(tooltip)
}

/// Rounded checkbox: orange when ticked.
pub fn checkbox(ui: &mut egui::Ui, on: &mut bool, label: &str) -> egui::Response {
    let max_w = (ui.available_width() - 40.0).max(40.0);
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_owned(), FontId::proportional(15.5), TEXT);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    let galley = ui.painter().layout_job(job);
    let size = vec2(24.0 + 14.0 + galley.size().x, 26.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let enabled = ui.is_enabled();
    let p = ui.painter();
    let b = Rect::from_min_size(pos2(rect.left(), rect.center().y - 11.0), vec2(22.0, 22.0));
    let dim = if enabled { 1.0 } else { 0.5 };
    let fade = |c: Color32| c.lerp_to_gamma(CARD_BOT, 1.0 - dim);
    if *on {
        for s in rounded_vgrad(b, 6, fade(ORANGE_HI), fade(ORANGE_LO)) {
            p.add(s);
        }
        p.rect_stroke(b, CornerRadius::same(6), Stroke::new(1.0, fade(ORANGE)), StrokeKind::Inside);
        draw_icon(p, Icon::Check, b.center(), 17.0, fade(Color32::WHITE));
    } else {
        p.rect_filled(b, CornerRadius::same(6), FIELD);
        p.rect_stroke(b, CornerRadius::same(6), Stroke::new(1.0, if resp.hovered() { ORANGE.gamma_multiply(0.7) } else { EDGE_HI }), StrokeKind::Inside);
    }
    let tc = if enabled { TEXT } else { MUTED };
    p.galley(pos2(rect.left() + 36.0, rect.center().y - galley.size().y / 2.0), galley, tc);
    resp
}

/// On/off switch.
pub fn switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(46.0, 26.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let p = ui.painter();
    let rad = CornerRadius::same(13);
    if *on {
        p.rect_filled(rect, rad, ORANGE);
        p.rect_stroke(rect, rad, Stroke::new(1.0, ORANGE_HI), StrokeKind::Inside);
    } else {
        p.rect_filled(rect, rad, TRACK);
        p.rect_stroke(rect, rad, Stroke::new(1.0, EDGE_HI), StrokeKind::Inside);
    }
    let kx = if *on { rect.right() - 13.0 } else { rect.left() + 13.0 };
    p.circle_filled(pos2(kx, rect.center().y), 9.0, if *on { Color32::WHITE } else { Color32::from_rgb(0x9A, 0xA3, 0xB8) });
    resp
}

/// Thin progress bar. `frac` None means indeterminate (sweeping highlight).
pub fn gradient_bar(ui: &mut egui::Ui, frac: Option<f32>, busy_time: f64) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 12.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(6), TRACK);
    let inner = rect.shrink(1.5);
    match frac {
        Some(f) if f > 0.0 => {
            let fill = Rect::from_min_size(inner.min, vec2(inner.width() * f.clamp(0.0, 1.0), inner.height()));
            p.add(hgrad(fill, ORANGE_LO, ORANGE_HI));
        }
        Some(_) => {}
        None => {
            let w = inner.width() * 0.22;
            let x = ((busy_time * 0.7).fract() as f32) * (inner.width() + w) - w;
            let seg = Rect::from_min_max(pos2(inner.left() + x.max(0.0), inner.top()), pos2((inner.left() + x + w).min(inner.right()), inner.bottom()));
            if seg.width() > 0.0 {
                p.add(hgrad(seg, ORANGE_LO, ORANGE_HI));
            }
        }
    }
    p.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, EDGE), StrokeKind::Inside);
}

fn logo_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    #[allow(deprecated)]
    let id = egui::Id::new("oxiboot_logo");
    if let Some(t) = ctx.data_mut(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(t);
    }
    let img = image::load_from_memory(include_bytes!("../assets/oxiboot-128.png")).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let ci = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    let t = ctx.load_texture("oxiboot_logo", ci, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

/// App icon in a dark rounded tile for the header.
pub fn logo(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(68.0, 68.0), Sense::hover());
    let p = ui.painter();
    for s in rounded_vgrad(rect, 18, Color32::from_rgb(0x20, 0x28, 0x42), Color32::from_rgb(0x0f, 0x14, 0x25)) {
        p.add(s);
    }
    p.rect_stroke(rect, CornerRadius::same(18), Stroke::new(1.0, EDGE), StrokeKind::Inside);
    if let Some(t) = logo_texture(ui.ctx()) {
        egui::Image::new(&t).paint_at(ui, rect.shrink(7.0));
    }
}

/// Small app icon for the title bar.
fn logo_small(ui: &egui::Ui, rect: Rect) {
    if let Some(t) = logo_texture(ui.ctx()) {
        egui::Image::new(&t).paint_at(ui, rect);
    }
}

/// Full-window background: deep navy gradient inside a rounded, outlined frame.
pub fn background(rect: Rect, maximized: bool) -> Shape {
    let r = if maximized { 0 } else { WINDOW_RADIUS };
    let rr = r as f32;
    let mut v = vec![
        Shape::rect_filled(rect, CornerRadius { nw: r, ne: r, sw: 0, se: 0 }, BG_TOP),
        Shape::rect_filled(rect, CornerRadius { nw: 0, ne: 0, sw: r, se: r }, BG_BOT),
        vgrad(Rect::from_min_max(pos2(rect.left(), rect.top() + rr), pos2(rect.right(), rect.bottom() - rr)), BG_TOP, BG_BOT),
    ];
    // Keep the corner caps from showing the wrong colour: rebuild them as exact halves.
    v[0] = Shape::rect_filled(
        Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + rr * 2.0)),
        CornerRadius { nw: r, ne: r, sw: 0, se: 0 },
        BG_TOP,
    );
    v[1] = Shape::rect_filled(
        Rect::from_min_max(pos2(rect.left(), rect.bottom() - rr * 2.0), rect.max),
        CornerRadius { nw: 0, ne: 0, sw: r, se: r },
        BG_BOT,
    );
    if !maximized {
        v.push(Shape::rect_stroke(rect, CornerRadius::same(r), Stroke::new(1.0, EDGE), StrokeKind::Inside));
    }
    Shape::Vec(v)
}

/// Default primary action used by dialogs.
pub fn primary_button(ui: &mut egui::Ui, text: &str, enabled: bool) -> egui::Response {
    button(ui, BtnKind::Primary, None, text, enabled, 150.0)
}

// ------------------------------------------------------------ window chrome

pub const TITLE_H: f32 = 36.0;

/// Custom title bar (the native one is disabled): icon + name, drag to move, window buttons.
pub fn title_bar(ui: &mut egui::Ui, ctx: &egui::Context) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), TITLE_H), Sense::click_and_drag());
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if resp.drag_started_by(egui::PointerButton::Primary) {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if resp.double_clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }

    // Centred icon + title.
    let galley = ui.painter().layout_no_wrap("OxiBoot".into(), FontId::new(17.0, bold_family()), TEXT);
    let total = 22.0 + 10.0 + galley.size().x;
    let x0 = rect.center().x - total / 2.0;
    logo_small(ui, Rect::from_min_size(pos2(x0, rect.center().y - 11.0), vec2(22.0, 22.0)));
    ui.painter().galley(pos2(x0 + 32.0, rect.center().y - galley.size().y / 2.0), galley, TEXT);

    // Window buttons, right-aligned.
    let btns = [(Icon::Minimize, 2usize), (Icon::Maximize, 1), (Icon::Close, 0)];
    for (icon, from_right) in btns {
        let (w, h, gap) = (30.0, 26.0, 8.0);
        let x = rect.right() - 14.0 - w - from_right as f32 * (w + gap);
        let b = Rect::from_min_size(pos2(x, rect.center().y - h / 2.0), vec2(w, h));
        let r = ui.interact(b, ui.scope_id().with(("winbtn", from_right)), Sense::click());
        let danger = icon == Icon::Close;
        let fill = if r.hovered() {
            if danger { DANGER.gamma_multiply(0.9) } else { FIELD_HI }
        } else {
            FIELD
        };
        let p = ui.painter();
        p.rect_filled(b, CornerRadius::same(8), fill);
        p.rect_stroke(b, CornerRadius::same(8), Stroke::new(1.0, EDGE), StrokeKind::Inside);
        draw_icon(p, icon, b.center(), 16.0, TEXT);
        if r.clicked() {
            match icon {
                Icon::Minimize => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                Icon::Maximize => ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized)),
                _ => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
    }
}

/// Invisible grab areas on the window edges so the undecorated window can still be resized.
pub fn resize_edges(ui: &mut egui::Ui, ctx: &egui::Context) {
    use egui::{CursorIcon as C, ResizeDirection as D};
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let r = ui.ctx().content_rect();
    let t = 5.0;
    let c = 12.0;
    let zones: [(Rect, D, C); 8] = [
        (Rect::from_min_max(pos2(r.left() + c, r.top()), pos2(r.right() - c, r.top() + t)), D::North, C::ResizeVertical),
        (Rect::from_min_max(pos2(r.left() + c, r.bottom() - t), pos2(r.right() - c, r.bottom())), D::South, C::ResizeVertical),
        (Rect::from_min_max(pos2(r.left(), r.top() + c), pos2(r.left() + t, r.bottom() - c)), D::West, C::ResizeHorizontal),
        (Rect::from_min_max(pos2(r.right() - t, r.top() + c), pos2(r.right(), r.bottom() - c)), D::East, C::ResizeHorizontal),
        (Rect::from_min_size(r.left_top(), vec2(c, c)), D::NorthWest, C::ResizeNwSe),
        (Rect::from_min_size(pos2(r.right() - c, r.top()), vec2(c, c)), D::NorthEast, C::ResizeNeSw),
        (Rect::from_min_size(pos2(r.left(), r.bottom() - c), vec2(c, c)), D::SouthWest, C::ResizeNeSw),
        (Rect::from_min_size(pos2(r.right() - c, r.bottom() - c), vec2(c, c)), D::SouthEast, C::ResizeNwSe),
    ];
    for (i, (rect, dir, cursor)) in zones.into_iter().enumerate() {
        let resp = ui.interact(rect, ui.scope_id().with(("resize", i)), Sense::drag());
        if resp.hovered() || resp.dragged() {
            ctx.set_cursor_icon(cursor);
        }
        if resp.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
        }
    }
}
