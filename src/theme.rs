//! The look of the station: a painted metal instrument with real keys, switches and faders,
//! and a green picture tube set into it. Colours and widgets shared by every screen.

use eframe::egui::{
    self,
    epaint::{ColorMode, RectShape},
    layers::ShapeIdx, style::HandleShape, Color32, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect, RichText, Rounding,
    Shape, Stroke, TextStyle, Vec2,
};

// ---- On the glass: phosphor colours -------------------------------------------------

/// Unlit glass, for letters on a lit strip.
pub const INK: Color32 = Color32::from_rgb(4, 12, 7);
pub const PANEL: Color32 = Color32::from_rgb(9, 22, 15);
/// The tube's face with nothing on it.
pub const WELL: Color32 = Color32::from_rgb(7, 18, 12);
pub const RAISED: Color32 = Color32::from_rgb(18, 44, 29);
pub const GRID: Color32 = Color32::from_rgb(22, 56, 35);
pub const EDGE: Color32 = Color32::from_rgb(48, 118, 72);
/// The phosphor at full drive, for anything that has to be read.
pub const TEXT: Color32 = Color32::from_rgb(176, 255, 196);
pub const DIM: Color32 = Color32::from_rgb(86, 168, 110);
pub const AMBER: Color32 = Color32::from_rgb(255, 196, 64);
pub const GREEN: Color32 = Color32::from_rgb(84, 255, 136);
pub const BLUE: Color32 = Color32::from_rgb(120, 232, 236);
pub const RED: Color32 = Color32::from_rgb(255, 98, 70);

// ---- Off the glass: the instrument's body -------------------------------------------

/// Painted metal.
pub const CHASSIS: Color32 = Color32::from_rgb(186, 181, 170);
pub const CHASSIS_HI: Color32 = Color32::from_rgb(218, 214, 204);
pub const CHASSIS_LO: Color32 = Color32::from_rgb(126, 122, 113);
/// Lettering printed on the metal.
pub const ENGRAVE: Color32 = Color32::from_rgb(42, 40, 36);
pub const ENGRAVE_DIM: Color32 = Color32::from_rgb(92, 88, 80);
/// The one loud colour on the body.
pub const ORANGE: Color32 = Color32::from_rgb(238, 86, 30);
/// A sheet of paper.
pub const PAPER: Color32 = Color32::from_rgb(238, 233, 223);
pub const PAPER_INK: Color32 = Color32::from_rgb(27, 38, 50);
/// The hole a display or a key sits in.
const RECESS: Color32 = Color32::from_rgb(24, 24, 22);

fn display_family() -> FontFamily {
    FontFamily::Name("display".into())
}

/// The wide lettering used for titles and key caps.
pub fn display_font(size: f32) -> FontId {
    FontId::new(size, display_family())
}

/// Must be called before the first frame is drawn.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [
        ("plex_mono", &include_bytes!("../assets/fonts/IBMPlexMono-Medium.ttf")[..]),
        ("plex_sans", &include_bytes!("../assets/fonts/IBMPlexSans.ttf")[..]),
        ("michroma", &include_bytes!("../assets/fonts/Michroma-Regular.ttf")[..]),
    ] {
        fonts.font_data.insert(name.into(), FontData::from_static(bytes));
    }
    // The built-in faces stay at the back of each list, for arrows, ticks and the like.
    let rest = fonts.families[&FontFamily::Monospace].clone();
    let with = |first: &[&str]| first.iter().map(|s| s.to_string()).chain(rest.iter().cloned()).collect::<Vec<_>>();
    fonts.families.insert(FontFamily::Monospace, with(&["plex_mono"]));
    fonts.families.insert(FontFamily::Proportional, with(&["plex_sans"]));
    fonts.families.insert(display_family(), with(&["michroma", "plex_sans"]));
    ctx.set_fonts(fonts);
}

/// A context with the station's fonts, for drawing without a window.
#[cfg(test)]
pub fn context() -> egui::Context {
    let ctx = egui::Context::default();
    install_fonts(&ctx);
    ctx
}

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let mono = |s| FontId::new(s, FontFamily::Monospace);
    style.text_styles = [
        (TextStyle::Small, mono(10.0)),
        (TextStyle::Body, mono(11.5)),
        (TextStyle::Monospace, mono(11.5)),
        (TextStyle::Button, mono(11.5)),
        (TextStyle::Heading, display_font(17.0)),
    ]
    .into();
    style.spacing.item_spacing = Vec2::new(7.0, 5.0);
    style.spacing.button_padding = Vec2::new(8.0, 3.0);
    style.spacing.slider_width = 112.0;
    style.spacing.slider_rail_height = 4.0;
    style.spacing.icon_width = 13.0;
    style.spacing.icon_width_inner = 7.0;
    let v = &mut style.visuals;
    *v = egui::Visuals::dark();
    v.override_text_color = None;
    v.panel_fill = PANEL;
    v.window_fill = PANEL;
    v.window_stroke = Stroke::new(1.0, EDGE);
    v.window_rounding = Rounding::ZERO;
    v.menu_rounding = Rounding::ZERO;
    v.window_shadow = egui::Shadow::NONE;
    v.popup_shadow = egui::Shadow::NONE;
    v.extreme_bg_color = WELL;
    v.faint_bg_color = RAISED;
    v.selection.bg_fill = Color32::from_rgb(30, 104, 58);
    v.selection.stroke = Stroke::new(1.0, TEXT);
    v.slider_trailing_fill = true;
    v.handle_shape = HandleShape::Rect { aspect_ratio: 0.55 };
    v.hyperlink_color = BLUE;
    v.text_cursor.stroke = Stroke::new(2.0, GREEN);
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, GRID);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    w.noninteractive.rounding = Rounding::ZERO;
    // Soft keys drawn on the tube: outlined when idle, brighter when touched.
    for (state, fill, edge, ink) in [
        (&mut w.inactive, Color32::from_rgb(12, 32, 21), EDGE, TEXT),
        (&mut w.hovered, Color32::from_rgb(22, 60, 38), GREEN, GREEN),
        (&mut w.active, Color32::from_rgb(30, 104, 58), GREEN, TEXT),
        (&mut w.open, RAISED, AMBER, TEXT),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, edge);
        state.rounding = Rounding::ZERO;
        state.fg_stroke = Stroke::new(1.3, ink);
        state.expansion = 0.0;
    }
    ctx.set_style(style);
}

pub fn mono(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(FontId::monospace(size)).color(color)
}

/// The display face sets its words too close together. This opens them up.
pub fn wide(text: impl Into<String>) -> String {
    text.into().replace(' ', "  ")
}

/// Wide capitals, for names and titles.
pub fn display(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(wide(text)).font(display_font(size)).color(color)
}

/// A section label on the glass: dark letters on a lit strip, with a rule running off it.
pub fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 15.0), egui::Sense::hover());
    let p = ui.painter();
    let galley = p.layout_no_wrap(wide(text), display_font(8.5), INK);
    let tag = Rect::from_min_size(rect.min, Vec2::new(galley.size().x + 14.0, rect.height()));
    p.rect_filled(tag, 1.0, DIM);
    p.galley(tag.left_center() + Vec2::new(7.0, -galley.size().y / 2.0), galley, INK);
    p.hline(tag.right()..=rect.right(), rect.bottom() - 0.5, Stroke::new(1.0, EDGE));
    ui.add_space(1.0);
}

/// A section label printed on the metal, with a hairline running off it.
pub fn engraved(ui: &mut egui::Ui, text: &str) {
    ui.add_space(9.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 13.0), egui::Sense::hover());
    let p = ui.painter();
    let label = p.text(rect.left_center(), egui::Align2::LEFT_CENTER, wide(text), display_font(8.5), ENGRAVE);
    let y = rect.center().y.round() + 0.5;
    p.hline(label.right() + 8.0..=rect.right(), y, Stroke::new(1.0, ENGRAVE_DIM));
    p.vline(rect.right() - 0.5, y..=y + 5.0, Stroke::new(1.0, ENGRAVE_DIM));
    ui.add_space(3.0);
}

/// Small lettering printed on the metal.
pub fn printed(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(FontId::monospace(size)).color(ENGRAVE)
}

/// Running prose. Anything large is a title, and titles are set in the display face.
pub fn prose(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    if size >= 20.0 {
        return display(text, (size * 0.7).round(), color);
    }
    RichText::new(text).font(FontId::proportional(size)).color(color)
}

/// A reading in its own little window in the metal, with a meter made of segments.
pub fn gauge(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
    level: f32,
    color: Color32,
    width: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 42.0), egui::Sense::hover());
    let p = ui.painter();
    p.text(rect.left_top() + Vec2::new(1.0, 0.0), egui::Align2::LEFT_TOP, wide(label), display_font(7.0), ENGRAVE_DIM);
    let window = Rect::from_min_max(rect.left_top() + Vec2::new(0.0, 11.0), rect.right_bottom());
    inset(p, window, 3.0, Color32::from_rgb(8, 16, 11));
    p.text(window.left_top() + Vec2::new(6.0, 3.0), egui::Align2::LEFT_TOP, value, FontId::monospace(12.0), color);
    let segments = ((width - 12.0) / 5.0).floor().max(4.0) as usize;
    let lit = (level.clamp(0.0, 1.0) * segments as f32).round() as usize;
    for k in 0..segments {
        let at = window.left_bottom() + Vec2::new(6.0 + k as f32 * 5.0, -7.0);
        let fill = if k < lit { color } else { Color32::from_rgb(22, 40, 29) };
        p.rect_filled(Rect::from_min_size(at, Vec2::new(3.0, 3.0)), 0.0, fill);
    }
    resp
}

// ---- Hardware -----------------------------------------------------------------------

/// A rectangle shaded from one colour at the top to another at the bottom.
pub fn shade(p: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    p.add(mesh);
}

fn soft_shadow(p: &egui::Painter, rect: Rect, rounding: f32, drop: f32, blur: f32, alpha: u8) {
    let shadow = egui::Shadow { offset: Vec2::new(0.0, drop), blur, spread: 0.0, color: Color32::from_black_alpha(alpha) };
    p.add(shadow.as_shape(rect, Rounding::same(rounding)));
}

/// The frame for a panel of the body.
pub fn body(left: f32, right: f32, top: f32, bottom: f32) -> egui::Frame {
    egui::Frame::none().fill(CHASSIS).inner_margin(egui::Margin { left, right, top, bottom })
}

/// A cross-head screw.
pub fn screw(p: &egui::Painter, at: Pos2) {
    p.circle_filled(at + Vec2::new(0.0, 1.0), 5.0, Color32::from_black_alpha(70));
    p.circle_filled(at, 4.5, Color32::from_rgb(148, 144, 136));
    p.circle_stroke(at, 4.5, Stroke::new(1.0, CHASSIS_LO));
    p.circle_filled(at - Vec2::new(0.8, 0.8), 2.6, Color32::from_rgb(168, 164, 156));
    let slot = Stroke::new(1.2, Color32::from_rgb(70, 67, 62));
    p.line_segment([at - Vec2::new(2.4, 1.6), at + Vec2::new(2.4, 1.6)], slot);
    p.line_segment([at - Vec2::new(-1.6, 2.4), at + Vec2::new(-1.6, 2.4)], slot);
}

/// A window sunk into the metal: dark inside, shadowed under its top lip, lit along the bottom one.
pub fn inset(p: &egui::Painter, rect: Rect, rounding: f32, fill: Color32) {
    p.rect_filled(rect.expand(1.0).translate(Vec2::new(0.0, 1.0)), rounding + 1.0, CHASSIS_HI);
    p.rect_filled(rect.expand(1.0), rounding + 1.0, RECESS);
    p.rect_filled(rect, rounding, fill);
    let lip = Rect::from_min_size(rect.min + Vec2::new(rounding, 0.0), Vec2::new(rect.width() - 2.0 * rounding, 4.0));
    shade(p, lip, Color32::from_black_alpha(110), Color32::TRANSPARENT);
}

/// The lip around something already drawn that should look sunk into the metal.
pub fn rim(p: &egui::Painter, rect: Rect) {
    p.hline(rect.x_range(), rect.bottom() + 2.0, Stroke::new(1.0, CHASSIS_HI));
    p.rect_stroke(rect.expand(1.0), 2.0, Stroke::new(2.0, RECESS));
    shade(p, Rect::from_min_size(rect.min, Vec2::new(rect.width(), 6.0)), Color32::from_black_alpha(120), Color32::TRANSPARENT);
}

/// The joins between panels of the body, drawn over a panel once it has been laid out.
pub fn seams(ctx: &egui::Context, rect: Rect, screws: bool) {
    let p = ctx.layer_painter(egui::LayerId::background());
    p.hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, CHASSIS_HI));
    p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, CHASSIS_LO));
    if screws {
        for at in [rect.left_bottom() + Vec2::new(9.0, -9.0), rect.right_bottom() + Vec2::new(-9.0, -9.0)] {
            screw(&p, at);
        }
    }
}

/// A small lamp.
pub fn led(p: &egui::Painter, at: Pos2, color: Color32, on: bool) {
    p.circle_filled(at, 4.0, RECESS);
    if on {
        p.circle_filled(at, 7.5, color.gamma_multiply(0.16));
        p.circle_filled(at, 5.5, color.gamma_multiply(0.22));
        p.circle_filled(at, 3.0, color);
        p.circle_filled(at - Vec2::new(0.8, 0.8), 1.0, Color32::from_white_alpha(200));
    } else {
        p.circle_filled(at, 3.0, Color32::from_rgb(86, 76, 70));
        p.circle_filled(at - Vec2::new(0.8, 0.8), 0.9, Color32::from_white_alpha(60));
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Cap {
    Dark,
    Light,
    Orange,
}

/// Paints a key and returns the rectangle of its top face and the colour of its lettering.
pub fn keycap(p: &egui::Painter, rect: Rect, cap: Cap, hovered: bool, down: bool, enabled: bool) -> (Rect, Color32) {
    let rgb = Color32::from_rgb;
    let (face, lit, skirt, ink) = match cap {
        Cap::Dark => (rgb(50, 49, 48), rgb(68, 67, 65), rgb(22, 22, 22), rgb(236, 232, 222)),
        Cap::Light => (rgb(226, 222, 212), rgb(240, 237, 229), rgb(150, 146, 137), ENGRAVE),
        Cap::Orange => (ORANGE, rgb(250, 112, 56), rgb(156, 50, 14), Color32::WHITE),
    };
    let ink = if enabled { ink } else { ink.gamma_multiply(0.45) };
    // The hole it sits in, then its shadow, its skirt and its face
    p.rect_filled(rect.expand(1.5), 4.5, RECESS);
    if !down {
        soft_shadow(p, rect, 4.0, 3.0, 7.0, 90);
    }
    p.rect_filled(rect, 3.5, skirt);
    let travel = if down { 2.0 } else { 0.0 };
    let top = Rect::from_min_max(rect.min + Vec2::new(0.0, travel), rect.max - Vec2::new(0.0, 3.0 - travel));
    let colour = if hovered && enabled && !down { lit } else { face };
    p.rect_filled(top, 3.5, colour);
    let sheen = Rect::from_min_max(top.min + Vec2::new(3.0, 1.0), Pos2::new(top.right() - 3.0, top.top() + top.height() * 0.5));
    shade(p, sheen, Color32::from_white_alpha(if cap == Cap::Dark { 16 } else { 34 }), Color32::TRANSPARENT);
    (top, ink)
}

/// A key with a word on it.
pub fn key(ui: &mut egui::Ui, label: &str, cap: Cap) -> egui::Response {
    let font = FontId::monospace(10.5);
    let width = ui.painter().layout_no_wrap(label.to_string(), font.clone(), ENGRAVE).size().x + 20.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 27.0), egui::Sense::click());
    let enabled = ui.is_enabled();
    let (top, ink) = keycap(ui.painter(), rect, cap, resp.hovered(), resp.is_pointer_button_down_on(), enabled);
    ui.painter().text(top.center(), egui::Align2::CENTER_CENTER, label, font, ink);
    resp
}

/// A small square key with a lamp over it, which stays lit while the thing is on.
pub fn lamp_key(ui: &mut egui::Ui, on: &mut bool, label: &str, lamp: Color32) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(27.0, 38.0), egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let p = ui.painter();
    led(p, Pos2::new(rect.center().x, rect.top() + 5.0), lamp, *on);
    let cap = Rect::from_min_max(rect.min + Vec2::new(1.0, 13.0), rect.max - Vec2::new(1.0, 0.0));
    let (top, ink) = keycap(p, cap, Cap::Dark, resp.hovered(), resp.is_pointer_button_down_on(), true);
    p.text(top.center(), egui::Align2::CENTER_CENTER, label, FontId::monospace(11.0), ink);
    resp
}

/// A slide switch, orange when on, with its name printed beside it.
pub fn switch(ui: &mut egui::Ui, on: &mut bool, label: &str) -> egui::Response {
    let font = FontId::monospace(10.5);
    let text = ui.painter().layout_no_wrap(label.to_string(), font, ENGRAVE);
    let gap = if label.is_empty() { 0.0 } else { 7.0 };
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(32.0 + gap + text.size().x, 20.0), egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let p = ui.painter();
    let slot = Rect::from_min_size(Pos2::new(rect.left(), rect.center().y - 8.0), Vec2::new(32.0, 16.0));
    inset(p, slot, 8.0, if *on { ORANGE } else { Color32::from_rgb(64, 62, 59) });
    let knob = Pos2::new(if *on { slot.right() - 8.0 } else { slot.left() + 8.0 }, slot.center().y);
    p.circle_filled(knob + Vec2::new(0.0, 1.5), 6.5, Color32::from_black_alpha(90));
    p.circle_filled(knob, 6.0, if resp.hovered() { Color32::WHITE } else { Color32::from_rgb(232, 228, 219) });
    p.circle_filled(knob, 2.2, Color32::from_rgb(196, 192, 183));
    p.galley(Pos2::new(slot.right() + gap, rect.center().y - text.size().y / 2.0), text, ENGRAVE);
    resp
}

/// Draws the slot and the cap of a fader set at `t` (0..1) and returns where it was dragged to, if it was.
fn fader_track(ui: &mut egui::Ui, t: f32, width: f32) -> (egui::Response, Option<f32>) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 22.0), egui::Sense::click_and_drag());
    let travel = rect.shrink2(Vec2::new(9.0, 0.0));
    let moved = resp
        .interact_pointer_pos()
        .filter(|_| resp.dragged() || resp.clicked())
        .map(|at| ((at.x - travel.left()) / travel.width()).clamp(0.0, 1.0));
    let t = moved.unwrap_or(t).clamp(0.0, 1.0);
    let p = ui.painter();
    for k in 0..=10 {
        let x = (travel.left() + travel.width() * k as f32 / 10.0).round() + 0.5;
        let long = k % 5 == 0;
        p.vline(x, rect.top() + if long { 0.0 } else { 2.0 }..=rect.top() + 4.0, Stroke::new(1.0, ENGRAVE_DIM));
    }
    let slot = Rect::from_min_max(Pos2::new(rect.left() + 2.0, rect.center().y), Pos2::new(rect.right() - 2.0, rect.center().y + 5.0));
    inset(p, slot, 2.5, Color32::from_rgb(20, 20, 19));
    let x = travel.left() + travel.width() * t;
    let cap = Rect::from_center_size(Pos2::new(x, slot.center().y), Vec2::new(14.0, 17.0));
    soft_shadow(p, cap, 2.5, 2.0, 5.0, 100);
    p.rect_filled(cap, 2.5, Color32::from_rgb(120, 117, 110));
    let face = Rect::from_min_max(cap.min, cap.max - Vec2::new(0.0, 2.0));
    p.rect_filled(face, 2.5, if resp.hovered() || resp.dragged() { Color32::from_rgb(246, 243, 236) } else { Color32::from_rgb(228, 224, 215) });
    p.vline(x.round() + 0.5, face.top() + 3.0..=face.bottom() - 3.0, Stroke::new(1.5, ORANGE));
    (resp, moved)
}

/// The look of a number shown in a little lit window, for stock widgets placed on the metal.
pub fn readout_style(ui: &mut egui::Ui) {
    let v = ui.visuals_mut();
    v.extreme_bg_color = Color32::from_rgb(8, 16, 11);
    v.override_text_color = Some(GREEN);
    for state in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        state.bg_fill = Color32::from_rgb(8, 16, 11);
        state.weak_bg_fill = Color32::from_rgb(8, 16, 11);
        state.bg_stroke = Stroke::new(1.0, RECESS);
        state.fg_stroke = Stroke::new(1.0, GREEN);
        state.rounding = Rounding::same(3.0);
    }
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, ORANGE);
}

/// A fader with a lit readout beside it and its name printed after that.
/// The readout can be dragged, or clicked and typed into.
pub fn fader<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut N,
    range: std::ops::RangeInclusive<f64>,
    label: &str,
    decimals: usize,
) -> egui::Response {
    let (lo, hi) = (*range.start(), *range.end());
    let mut v = value.to_f64();
    let resp = ui
        .horizontal(|ui| {
            let (mut resp, moved) = fader_track(ui, ((v - lo) / (hi - lo)) as f32, (ui.available_width() - 180.0).clamp(122.0, 260.0));
            if let Some(t) = moved {
                v = lo + (hi - lo) * t as f64;
                resp.mark_changed();
            }
            let typed = ui
                .scope(|ui| {
                    readout_style(ui);
                    let number = egui::DragValue::new(&mut v)
                        .range(range.clone())
                        .speed((hi - lo) / 600.0)
                        .custom_formatter(move |n, _| format!("{n:.decimals$}"));
                    ui.add_sized([60.0, 20.0], number)
                })
                .inner;
            ui.label(printed(label, 10.5));
            resp.union(typed)
        })
        .inner;
    if resp.changed() {
        *value = N::from_f64(v.clamp(lo, hi));
    }
    resp
}

/// A fader with nothing beside it.
pub fn plain_fader(ui: &mut egui::Ui, value: &mut f32, width: f32) -> egui::Response {
    let (mut resp, moved) = fader_track(ui, *value, width);
    if let Some(t) = moved {
        *value = t;
        resp.mark_changed();
    }
    resp
}

// ---- The picture tube ---------------------------------------------------------------

/// An enamel mug standing on `foot`, seen from the side.
pub fn mug(p: &egui::Painter, foot: Pos2, enamel: Color32) {
    let cup = Rect::from_min_max(foot - Vec2::new(9.0, 20.0), foot + Vec2::new(9.0, 0.0));
    p.rect_filled(Rect::from_center_size(foot + Vec2::new(2.0, 1.0), Vec2::new(26.0, 3.0)), 1.5, Color32::from_black_alpha(50));
    p.circle_stroke(Pos2::new(cup.right() + 1.0, cup.center().y), 5.0, Stroke::new(2.4, enamel.gamma_multiply(0.85).to_opaque()));
    p.rect_filled(cup, egui::Rounding { nw: 1.0, ne: 1.0, sw: 4.0, se: 4.0 }, enamel);
    // Shaded on the right, lit on the left, with a dark rim where the enamel ends
    p.rect_filled(Rect::from_min_max(Pos2::new(cup.right() - 5.0, cup.top()), cup.max), egui::Rounding { nw: 0.0, ne: 1.0, sw: 0.0, se: 4.0 }, Color32::from_black_alpha(38));
    p.rect_filled(Rect::from_min_size(cup.min + Vec2::new(2.5, 4.0), Vec2::new(2.0, 11.0)), 1.0, Color32::from_white_alpha(90));
    p.rect_filled(Rect::from_min_size(cup.min, Vec2::new(cup.width(), 2.0)), 1.0, Color32::from_rgb(40, 48, 60));
}

/// The metal around the tube: bare chassis outside, then the moulding.
#[derive(Clone, Copy)]
pub struct Casing {
    pub gap: Vec2,
    pub moulding: Vec2,
}

impl Casing {
    pub const SNUG: Self = Self { gap: Vec2::new(6.0, 6.0), moulding: Vec2::new(10.0, 10.0) };
    /// For a wide window: more metal above and below the glass.
    pub const WIDE: Self = Self { gap: Vec2::new(12.0, 16.0), moulding: Vec2::new(12.0, 26.0) };

    /// How far the picture sits in from the edge of the panel that holds the tube.
    pub fn margin(self) -> Vec2 {
        self.gap + self.moulding + Vec2::splat(20.0)
    }
}

/// Paints the moulding around the tube and the dark glass. Returns the glass.
pub fn tube(p: &egui::Painter, outer: Rect, casing: Casing) -> Rect {
    p.rect_filled(outer, 0.0, CHASSIS);
    let bezel = outer.shrink2(casing.gap);
    soft_shadow(p, bezel, 16.0, 3.0, 10.0, 110);
    p.rect_filled(bezel, 16.0, Color32::from_rgb(204, 199, 188));
    p.rect_stroke(bezel.shrink(0.5), 16.0, Stroke::new(1.0, CHASSIS_HI));
    let recess = bezel.shrink2(casing.moulding);
    p.rect_filled(recess.expand(1.0), 14.0, CHASSIS_LO);
    p.rect_filled(recess, 13.0, RECESS);
    let glass = recess.shrink(7.0);
    p.rect_filled(glass, 9.0, WELL);
    glass
}

/// Marks where the picture begins in the paint list. Pass it to `glow` once the picture is drawn.
pub fn picture_start(p: &egui::Painter) -> ShapeIdx {
    p.ctx().graphics_mut(|g| g.entry(p.layer_id()).next_idx())
}

/// Light spilling from the phosphor: a soft halo around everything written or traced on the glass
/// since `from`. Pictures and filled panels are left alone. The rules of charts are dimmed, so
/// that the data is the brightest thing on them, whether the glow is `on` or not.
pub fn glow(p: &egui::Painter, from: ShapeIdx, on: bool) {
    p.ctx().graphics_mut(|g| {
        let list = g.entry(p.layer_id());
        // Lit squares sit edge to edge, so their light goes on top once they are all drawn.
        let mut squares = Vec::new();
        for k in from.0..list.next_idx().0 {
            list.mutate_shape(ShapeIdx(k), |clipped| {
                if dim_chart_rule(&mut clipped.shape) || !on {
                    return;
                }
                if let Shape::Rect(r) = &clipped.shape {
                    if is_lit_square(r) {
                        let reach = r.rect.width() * 0.45;
                        let halo = RectShape::filled(r.rect.expand(reach), 0.0, light(r.fill, 0.16)).with_blur_width(reach * 2.0);
                        squares.push((clipped.clip_rect, halo));
                    }
                    return;
                }
                let mut halo = Vec::new();
                add_halo(&clipped.shape, &mut halo);
                if !halo.is_empty() {
                    halo.push(std::mem::replace(&mut clipped.shape, Shape::Noop));
                    clipped.shape = Shape::Vec(halo);
                }
            });
        }
        for (clip, halo) in squares {
            list.add(clip, halo.into());
        }
    });
}

/// The phosphor in the tube. Screens are drawn in green, and recoloured when they are done.
#[derive(Clone, Copy, Default, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Phosphor {
    #[default]
    Green,
    Amber,
    White,
}

impl Phosphor {
    pub fn name(self) -> &'static str {
        match self {
            Self::Green => "GREEN",
            Self::Amber => "AMBER",
            Self::White => "WHITE",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Green => Self::Amber,
            Self::Amber => Self::White,
            Self::White => Self::Green,
        }
    }

    /// What `c` looks like on this tube. Greens take the tube's colour. On an amber tube the amber
    /// accents turn nearly white, to stand out as they do on green. Everything else stays.
    pub fn tint(self, c: Color32) -> Color32 {
        let (r, g, b) = (c.r() as f32, c.g() as f32, c.b() as f32);
        let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
        let strength = (hi - lo) / hi.max(1.0);
        if self == Self::Green || strength < 0.12 {
            return c;
        }
        let is_green = g >= hi && g - r > 0.25 * (hi - lo) && g - b > 0.15 * (hi - lo);
        let is_amber = r >= hi && b <= lo && (0.45..0.85).contains(&((g - b) / (hi - lo)));
        let (fr, fg, fb) = match self {
            Self::Amber if is_green => (1.0, 1.0 - 0.5 * strength, (1.0 - 1.25 * strength).max(0.05)),
            Self::Amber if is_amber => (1.0, 1.0 - 0.06 * strength, 1.0 - 0.2 * strength),
            Self::White if is_green => (1.0 - 0.45 * strength, 1.0 - 0.08 * strength, 1.0),
            _ => return c,
        };
        let part = |f: f32| (hi * f).round() as u8;
        Color32::from_rgba_premultiplied(part(fr), part(fg), part(fb), c.a())
    }
}

/// Changes everything drawn since `from` to the colours of `phosphor`. Photographs stay as they are.
pub fn recolour(p: &egui::Painter, from: ShapeIdx, phosphor: Phosphor) {
    if phosphor == Phosphor::Green {
        return;
    }
    p.ctx().graphics_mut(|g| {
        let list = g.entry(p.layer_id());
        for k in from.0..list.next_idx().0 {
            list.mutate_shape(ShapeIdx(k), |clipped| tint_shape(&mut clipped.shape, phosphor));
        }
    });
}

fn tint_shape(shape: &mut Shape, phosphor: Phosphor) {
    let tint = |c: &mut Color32| *c = phosphor.tint(*c);
    let tint_line = |c: &mut ColorMode| {
        if let ColorMode::Solid(c) = c {
            *c = phosphor.tint(*c);
        }
    };
    match shape {
        Shape::Vec(shapes) => shapes.iter_mut().for_each(|s| tint_shape(s, phosphor)),
        Shape::Circle(c) => {
            tint(&mut c.fill);
            tint(&mut c.stroke.color);
        }
        Shape::Ellipse(e) => {
            tint(&mut e.fill);
            tint(&mut e.stroke.color);
        }
        Shape::LineSegment { stroke, .. } => tint_line(&mut stroke.color),
        Shape::Path(path) => {
            tint(&mut path.fill);
            tint_line(&mut path.stroke.color);
        }
        Shape::Rect(r) if r.fill_texture_id == egui::TextureId::default() => {
            tint(&mut r.fill);
            tint(&mut r.stroke.color);
        }
        Shape::Mesh(mesh) if mesh.texture_id == egui::TextureId::default() => {
            mesh.vertices.iter_mut().for_each(|v| tint(&mut v.color));
        }
        Shape::Text(text) => {
            tint(&mut text.fallback_color);
            tint(&mut text.underline.color);
            if let Some(color) = &mut text.override_text_color {
                tint(color);
            } else if let Some(section) = text.galley.job.sections.first() {
                // Text on the tube is always of one colour.
                let color = section.format.color;
                if color != Color32::PLACEHOLDER {
                    text.override_text_color = Some(phosphor.tint(color));
                }
            }
        }
        _ => {}
    }
}

/// The chart library rules its charts in the text colour, more or less faded. Nothing else draws
/// lines in it.
fn dim_chart_rule(shape: &mut Shape) -> bool {
    let Shape::LineSegment { stroke, .. } = shape else { return false };
    let ColorMode::Solid(color) = &mut stroke.color else { return false };
    let faded = TEXT.gamma_multiply(color.a() as f32 / 255.0);
    let near = |a: u8, b: u8| a.abs_diff(b) <= 2;
    let is_rule = near(color.r(), faded.r()) && near(color.g(), faded.g()) && near(color.b(), faded.b());
    if is_rule {
        *color = color.gamma_multiply(0.5);
    }
    is_rule
}

/// A cell of a picture in the decoder.
fn is_lit_square(r: &RectShape) -> bool {
    let size = r.rect.size();
    [GREEN, AMBER, BLUE, TEXT].contains(&r.fill) && size.x < 24.0 && (size.x - size.y).abs() < 0.1
}

/// `color` as light added to what is behind it: with no alpha of its own, it covers nothing.
/// Only a phosphor driven hard spills light, so grid lines and dim lettering stay crisp.
pub fn light(color: Color32, strength: f32) -> Color32 {
    let brightest = color.r().max(color.g()).max(color.b()) as f32;
    let strength = strength * ((brightest - 130.0) / 125.0).clamp(0.0, 1.0);
    let c = |v: u8| (v as f32 * strength).round() as u8;
    Color32::from_rgba_premultiplied(c(color.r()), c(color.g()), c(color.b()), 0)
}

fn add_halo(shape: &Shape, halo: &mut Vec<Shape>) {
    /// How much wider than the line each layer is, and how bright.
    const SPREAD: [(f32, f32); 3] = [(2.5, 0.15), (5.5, 0.08), (10.0, 0.045)];
    /// Distance of each ring of copies of the text, and how bright one copy is.
    const RINGS: [(f32, f32); 2] = [(2.0, 0.02), (4.0, 0.018)];
    const COPIES: usize = 8;
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|s| add_halo(s, halo)),
        Shape::Text(text) => {
            let color = text.override_text_color.or(text.galley.job.sections.first().map(|s| s.format.color));
            let color = color.filter(|c| *c != Color32::PLACEHOLDER).unwrap_or(text.fallback_color);
            if light(color, 1.0) == Color32::TRANSPARENT {
                return;
            }
            for (ring, (distance, strength)) in RINGS.into_iter().enumerate() {
                for k in 0..COPIES {
                    let angle = (k as f32 + ring as f32 * 0.5) / COPIES as f32 * std::f32::consts::TAU;
                    let mut copy = text.clone();
                    copy.pos += Vec2::angled(angle) * distance;
                    copy.override_text_color = Some(light(color, strength * text.opacity_factor));
                    copy.opacity_factor = 1.0;
                    halo.push(copy.into());
                }
            }
        }
        Shape::LineSegment { points, stroke } => {
            if let ColorMode::Solid(color) = stroke.color {
                for (wider, strength) in SPREAD {
                    halo.push(Shape::line_segment(*points, Stroke::new(stroke.width + wider, light(color, strength))));
                }
            }
        }
        Shape::Path(path) => {
            if let (ColorMode::Solid(color), true) = (&path.stroke.color, path.stroke.width > 0.0) {
                for (wider, strength) in SPREAD {
                    let mut copy = path.clone();
                    copy.fill = Color32::TRANSPARENT;
                    copy.stroke = Stroke::new(path.stroke.width + wider, light(*color, strength)).into();
                    halo.push(copy.into());
                }
            }
        }
        Shape::Circle(c) => {
            for (wider, strength) in SPREAD {
                let mut copy = *c;
                copy.fill = light(c.fill, strength);
                copy.radius += if c.fill == Color32::TRANSPARENT { 0.0 } else { wider / 2.0 };
                copy.stroke = if c.stroke.is_empty() {
                    Stroke::NONE
                } else {
                    Stroke::new(c.stroke.width + wider, light(c.stroke.color, strength))
                };
                halo.push(copy.into());
            }
        }
        _ => {}
    }
}

/// What lies in front of the picture: scan lines, the dark at the edges, a little of the room reflected.
pub fn tube_front(p: &egui::Painter, glass: Rect, scan_lines: bool) {
    if scan_lines {
        let line = Stroke::new(1.0, Color32::from_black_alpha(42));
        let mut y = glass.top() + 1.5;
        while y < glass.bottom() {
            p.hline(glass.x_range(), y, line);
            y += 3.0;
        }
    }
    // Darker toward the edges
    let (dark, clear) = (Color32::from_black_alpha(130), Color32::TRANSPARENT);
    let depth = 46.0;
    shade(p, Rect::from_min_size(glass.min, Vec2::new(glass.width(), depth)), dark, clear);
    shade(p, Rect::from_min_max(Pos2::new(glass.left(), glass.bottom() - depth), glass.max), clear, dark);
    for (x0, x1, c0, c1) in [(glass.left(), glass.left() + depth, dark, clear), (glass.right() - depth, glass.right(), clear, dark)] {
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(Pos2::new(x0, glass.top()), c0);
        mesh.colored_vertex(Pos2::new(x1, glass.top()), c1);
        mesh.colored_vertex(Pos2::new(x0, glass.bottom()), c0);
        mesh.colored_vertex(Pos2::new(x1, glass.bottom()), c1);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 2, 3);
        p.add(mesh);
    }
    // A window somewhere behind the operator, on the curve of the glass
    let mut mesh = egui::Mesh::default();
    let (w, h) = (glass.width(), glass.height());
    let at = |x: f32, y: f32| Pos2::new(glass.left() + x * w, glass.top() + y * h);
    for (x, y, alpha) in [(0.78, 0.0, 0u8), (0.87, 0.0, 6), (0.96, 0.0, 0), (0.66, 0.6, 0), (0.75, 0.6, 1), (0.84, 0.6, 0)] {
        mesh.colored_vertex(at(x, y), Color32::from_white_alpha(alpha));
    }
    for [a, b, c] in [[0, 1, 3], [1, 3, 4], [1, 2, 4], [2, 4, 5]] {
        mesh.add_triangle(a, b, c);
    }
    p.add(mesh);
    // The lip of the moulding, over the picture's square corners
    p.rect_stroke(glass.expand(3.5), 12.5, Stroke::new(7.0, RECESS));
    p.rect_stroke(glass.expand(0.5), 9.5, Stroke::new(1.0, Color32::from_rgb(52, 58, 52)));
}

/// Square brackets at the corners of a rectangle.
pub fn corners(p: &egui::Painter, rect: Rect, len: f32, stroke: Stroke) {
    for (corner, dx, dy) in [
        (rect.left_top(), 1.0, 1.0),
        (rect.right_top(), -1.0, 1.0),
        (rect.left_bottom(), 1.0, -1.0),
        (rect.right_bottom(), -1.0, -1.0),
    ] {
        p.line_segment([corner, corner + Vec2::new(dx * len, 0.0)], stroke);
        p.line_segment([corner, corner + Vec2::new(0.0, dy * len)], stroke);
    }
}

/// A framed place to read something long. Returns the inside of it.
pub fn reading_desk(ui: &mut egui::Ui, rect: Rect) -> egui::Ui {
    ui.painter().rect(rect, 0.0, WELL, Stroke::new(1.0, EDGE));
    corners(ui.painter(), rect, 12.0, Stroke::new(1.0, AMBER));
    ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(28.0, 20.0))))
}

/// A box with one corner cut off, as stamped panels have.
pub fn notched(rect: Rect, cut: f32) -> Vec<Pos2> {
    vec![
        rect.left_top(),
        rect.right_top() - Vec2::new(cut, 0.0),
        rect.right_top() + Vec2::new(0.0, cut),
        rect.right_bottom(),
        rect.left_bottom(),
    ]
}

/// For the title screen, which is all picture: scan lines, and corners that fall away into the dark.
pub fn glass(ctx: &egui::Context, scan_lines: bool) {
    let screen = ctx.screen_rect();
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("glass")));
    if scan_lines {
        let line = Stroke::new(1.0, Color32::from_black_alpha(34));
        let mut y = screen.top() + 1.5;
        while y < screen.bottom() {
            p.hline(screen.x_range(), y, line);
            y += 3.0;
        }
    }
    // Darker toward the edges, darkest in the corners
    let mut mesh = egui::Mesh::default();
    let (c, half) = (screen.center(), screen.size() / 2.0);
    const RINGS: usize = 5;
    const AROUND: usize = 48;
    for ring in 0..=RINGS {
        let r = 0.72 + 0.75 * ring as f32 / RINGS as f32;
        let dark = (ring as f32 / RINGS as f32).powf(1.5) * 120.0;
        for k in 0..AROUND {
            let a = k as f32 / AROUND as f32 * std::f32::consts::TAU;
            mesh.colored_vertex(c + Vec2::new(a.cos() * half.x, a.sin() * half.y) * r, Color32::from_black_alpha(dark as u8));
        }
    }
    for ring in 0..RINGS {
        for k in 0..AROUND {
            let (a, b) = ((ring * AROUND + k) as u32, (ring * AROUND + (k + 1) % AROUND) as u32);
            mesh.add_triangle(a, b, a + AROUND as u32);
            mesh.add_triangle(b, a + AROUND as u32, b + AROUND as u32);
        }
    }
    p.add(mesh);
}

/// Dark glass through green to nearly white: one phosphor, driven harder.
pub fn heat(t: f32) -> Color32 {
    const STOPS: [[f32; 3]; 6] = [
        [5.0, 14.0, 9.0],
        [8.0, 48.0, 26.0],
        [16.0, 104.0, 52.0],
        [40.0, 190.0, 92.0],
        [120.0, 255.0, 150.0],
        [232.0, 255.0, 226.0],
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
