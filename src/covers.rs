//! Dust covers. A new game starts with most of the instruments under them. They come off a few at a
//! time as the story goes on, or whenever the player opens the screen.

use crate::app::LunarTerminalApp;
use crate::shell::TABS;
use crate::theme::*;
use crate::types::InstrumentMode as Mode;
use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, Vec2};

/// What Marit wrote on the label of each cover.
const LABELS: [(Mode, &str); 12] = [
    (Mode::PulsarAtlas, "Thirteen that tick. Start with the first one anybody heard."),
    (Mode::RoverTelemetry, "Perdix. Let him wander. He finds things."),
    (Mode::TransitPhotometer, "Six shadows. Be patient, and measure the bottom of the dip."),
    (Mode::Cosmology21Cm, "The one they built the place for. Wait until the relay sets."),
    (Mode::Seismometer, "The ground. It talks most just after sunrise."),
    (Mode::AstrometryClock, "Runs fast. Set it right before you time anything."),
    (Mode::LiveSky, "A window, of sorts. For when you miss the weather."),
    (Mode::BlindSearchMatrix, "For when you don't know what you're looking for."),
    (Mode::PolarizationScope, "Pretty. Lock on to something first, and it turns."),
    (Mode::InterferometerUv, "Five masts make one eye. A rather blurred one."),
    (Mode::FrameInspector, "Check now and then that we wrote what it says we wrote."),
    (Mode::Decoder, "I don't know what this desk is for. I dusted it anyway."),
];

pub fn all() -> Vec<Mode> {
    LABELS.iter().map(|(mode, _)| *mode).collect()
}

/// What each chapter, or the quiet watch after it, needs.
pub fn wanted(chapter: u8, watch: bool) -> &'static [Mode] {
    match (chapter, watch) {
        (1, true) => &[Mode::PulsarAtlas, Mode::RoverTelemetry, Mode::TransitPhotometer],
        (2, false) => &[Mode::Cosmology21Cm],
        (2, true) => &[Mode::Seismometer, Mode::AstrometryClock, Mode::LiveSky],
        (3, false) => &[Mode::BlindSearchMatrix],
        (3, true) => &[Mode::PolarizationScope, Mode::InterferometerUv],
        (4, false) => &[Mode::FrameInspector],
        (5, false) => &[Mode::Decoder],
        _ => &[],
    }
}

impl LunarTerminalApp {
    pub(crate) fn is_covered(&self, mode: Mode) -> bool {
        self.progress.covers.contains(&mode)
    }

    /// Returns whether there was a cover to take off.
    pub(crate) fn uncover(&mut self, mode: Mode) -> bool {
        if !self.is_covered(mode) {
            return false;
        }
        self.progress.covers.retain(|m| *m != mode);
        let label = LABELS.iter().find(|(m, _)| *m == mode).map_or("", |(_, l)| *l);
        if let Some((_, hotkey, name, _)) = TABS.iter().find(|t| t.0 == mode) {
            self.push_log(&format!("COVERS: {name} [{hotkey}]. MARIT'S LABEL SAYS '{}'", label.to_uppercase()));
            self.notify(&format!("MARIT'S LABEL: {name}"), label, BLUE);
        }
        true
    }

    /// Takes covers off, and gives a line for the card that comes with them.
    pub(crate) fn uncover_all(&mut self, modes: &[Mode]) -> Option<String> {
        let mut names = Vec::new();
        for mode in modes {
            if self.uncover(*mode) {
                names.extend(TABS.iter().find(|t| t.0 == *mode).map(|t| format!("{} ({})", t.2, t.1.replace("SH ", "Shift+"))));
            }
        }
        let last = names.pop()?;
        Some(if names.is_empty() {
            format!("You take the dust cover off {last}.")
        } else {
            format!("You take the dust covers off {} and {last}.", names.join(", "))
        })
    }
}

/// A cap of cloudy plastic snapped over one of the screen keys, which shows through it.
pub fn paint(p: &egui::Painter, key: Rect, hotkey: &str, name: &str, hovered: bool, days: f64) {
    // Adds exactly this much light. Color32::from_white_alpha would come out far brighter.
    let white = |v: u8| Color32::from_rgba_premultiplied(v, v, v, v);
    // It stands a little proud of the key all round, and clears when a hand is on it
    let cap = key.expand2(Vec2::new(2.0, 1.5));
    let milk = if hovered { 20 } else { 56 };
    p.rect_filled(cap, 5.0, white(milk));
    // The raised top, with sloping sides that catch the light above and lose it below
    let top = cap.shrink2(Vec2::new(5.0, 4.5));
    shade(p, Rect::from_min_max(cap.min + Vec2::new(4.0, 1.0), Pos2::new(cap.right() - 4.0, top.top())), white(70), white(10));
    shade(p, Rect::from_min_max(Pos2::new(cap.left() + 4.0, top.bottom()), cap.max - Vec2::new(4.0, 1.0)), Color32::TRANSPARENT, Color32::from_black_alpha(80));
    p.rect_stroke(top, 2.5, Stroke::new(1.0, white(34)));
    p.rect_stroke(cap, 5.0, Stroke::new(1.0, white(if hovered { 190 } else { 110 })));
    // A reflection across one end
    let slant = |x: f32| [Pos2::new(top.left() + x + 9.0, top.top() + 1.0), Pos2::new(top.left() + x, top.bottom() - 1.0)];
    for (from, to, light) in [(0.66, 0.78, 20), (0.81, 0.84, 16)] {
        let ([a, d], [b, c]) = (slant(top.width() * from), slant(top.width() * to));
        p.add(Shape::convex_polygon(vec![a, b, c, d], white(light), Stroke::NONE));
    }
    // Dust, lying differently on each, and a little more of it every day
    let mut seed = hotkey.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    let mut part = || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16 & 0xFF) as f32 / 255.0
    };
    for _ in 0..11 + (days * 2.5).min(75.0) as u32 {
        let at = top.min + Vec2::new(part() * top.width(), part() * top.height());
        p.circle_filled(at, 0.4 + 0.5 * part(), white(70));
    }
    // The key's own lettering, dulled by the plastic
    let ink = Color32::from_rgb(226, 222, 212);
    p.text(key.left_top() + Vec2::new(7.0, 5.0), egui::Align2::LEFT_TOP, hotkey, egui::FontId::monospace(8.5), ink.gamma_multiply(0.7));
    p.text(key.center_bottom() - Vec2::new(0.0, 9.0), egui::Align2::CENTER_BOTTOM, wide(name), display_font(8.5), ink);
    // The tab to lift it by
    let tab = Rect::from_center_size(cap.center_bottom() + Vec2::new(0.0, 0.5), Vec2::new(26.0, 5.0));
    p.rect_filled(tab, 2.0, Color32::from_rgb(142, 142, 135));
    p.hline(tab.shrink(2.0).x_range(), tab.top() + 1.0, Stroke::new(1.0, white(70)));
}
