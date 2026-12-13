//! Colours and small widgets shared by every screen.

use eframe::egui::{self, Color32, FontFamily, FontId, RichText, Rounding, Stroke, TextStyle, Vec2};

pub const INK: Color32 = Color32::from_rgb(9, 11, 16);
pub const PANEL: Color32 = Color32::from_rgb(15, 19, 26);
pub const WELL: Color32 = Color32::from_rgb(5, 7, 11);
pub const RAISED: Color32 = Color32::from_rgb(25, 32, 42);
pub const GRID: Color32 = Color32::from_rgb(27, 35, 46);
pub const EDGE: Color32 = Color32::from_rgb(50, 62, 78);
pub const TEXT: Color32 = Color32::from_rgb(214, 220, 222);
pub const DIM: Color32 = Color32::from_rgb(131, 145, 158);
pub const AMBER: Color32 = Color32::from_rgb(255, 188, 92);
pub const GREEN: Color32 = Color32::from_rgb(98, 226, 166);
pub const BLUE: Color32 = Color32::from_rgb(116, 198, 255);
pub const RED: Color32 = Color32::from_rgb(255, 116, 92);

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let mono = |s| FontId::new(s, FontFamily::Monospace);
    style.text_styles = [
        (TextStyle::Small, mono(10.0)),
        (TextStyle::Body, mono(11.5)),
        (TextStyle::Monospace, mono(11.5)),
        (TextStyle::Button, mono(11.5)),
        (TextStyle::Heading, FontId::new(22.0, FontFamily::Proportional)),
    ]
    .into();
    style.spacing.item_spacing = Vec2::new(7.0, 5.0);
    style.spacing.button_padding = Vec2::new(7.0, 3.0);
    style.spacing.slider_width = 112.0;
    let v = &mut style.visuals;
    *v = egui::Visuals::dark();
    v.override_text_color = Some(TEXT);
    v.panel_fill = PANEL;
    v.window_fill = PANEL;
    v.window_stroke = Stroke::new(1.0, EDGE);
    v.window_rounding = Rounding::same(6.0);
    v.extreme_bg_color = WELL;
    v.faint_bg_color = RAISED;
    v.selection.bg_fill = Color32::from_rgb(92, 66, 26);
    v.selection.stroke = Stroke::new(1.0, AMBER);
    v.slider_trailing_fill = true;
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, GRID);
    w.noninteractive.fg_stroke = Stroke::new(1.0, DIM);
    for (state, fill, edge) in [
        (&mut w.inactive, RAISED, EDGE),
        (&mut w.hovered, Color32::from_rgb(36, 46, 60), DIM),
        (&mut w.active, Color32::from_rgb(64, 52, 30), AMBER),
        (&mut w.open, RAISED, EDGE),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, edge);
        state.rounding = Rounding::same(3.0);
        state.fg_stroke = Stroke::new(1.2, TEXT);
    }
    ctx.set_style(style);
}

pub fn mono(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(FontId::monospace(size)).color(color)
}

pub fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(5.0);
    ui.label(mono(text, 11.5, AMBER).strong());
}

/// Running prose, in the proportional face.
pub fn prose(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(FontId::proportional(size)).color(color)
}

/// A labelled reading with a level bar under it.
pub fn gauge(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
    level: f32,
    color: Color32,
    width: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 34.0), egui::Sense::hover());
    let p = ui.painter();
    p.text(rect.left_top(), egui::Align2::LEFT_TOP, label, FontId::monospace(9.5), DIM);
    p.text(
        rect.left_top() + Vec2::new(0.0, 12.0),
        egui::Align2::LEFT_TOP,
        value,
        FontId::monospace(12.0),
        color,
    );
    let bar = egui::Rect::from_min_size(
        rect.left_bottom() - Vec2::new(0.0, 4.0),
        Vec2::new(width - 8.0, 3.0),
    );
    p.rect_filled(bar, 1.5, RAISED);
    let mut fill = bar;
    fill.set_width(bar.width() * level.clamp(0.0, 1.0));
    p.rect_filled(fill, 1.5, color);
    resp
}

/// Dark violet through orange to white, for maps of brightness.
pub fn heat(t: f32) -> Color32 {
    const STOPS: [[f32; 3]; 6] = [
        [6.0, 8.0, 16.0],
        [38.0, 24.0, 78.0],
        [120.0, 36.0, 98.0],
        [214.0, 78.0, 62.0],
        [252.0, 168.0, 72.0],
        [255.0, 244.0, 206.0],
    ];
    let x = t.clamp(0.0, 1.0) * (STOPS.len() - 1) as f32;
    let i = (x as usize).min(STOPS.len() - 2);
    let f = x - i as f32;
    let c = |k: usize| (STOPS[i][k] + (STOPS[i + 1][k] - STOPS[i][k]) * f) as u8;
    Color32::from_rgb(c(0), c(1), c(2))
}

/// A scattered number in 0..1 for each `n`, the same every time.
pub fn scatter(n: u32) -> f32 {
    let mut z = (n as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}
