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

/// A cloth over one of the screen keys, with the name showing through.
pub fn paint(p: &egui::Painter, key: Rect, hotkey: &str, name: &str, hovered: bool) {
    let cloth = if hovered { Color32::from_rgb(206, 200, 184) } else { Color32::from_rgb(190, 184, 168) };
    let fold = Color32::from_rgb(160, 154, 138);
    let r = key.expand2(Vec2::new(1.0, 0.0));
    let hem = |k: usize| Pos2::new(r.left() + r.width() * k as f32 / 8.0, r.bottom() - if k % 2 == 0 { 0.0 } else { 3.0 });
    p.rect_filled(Rect::from_min_max(r.min, Pos2::new(r.right(), r.bottom() - 3.0)), 3.0, cloth);
    for k in 0..8 {
        let (a, b) = (hem(k), hem(k + 1));
        let top = r.bottom() - 6.0;
        p.add(Shape::convex_polygon(vec![Pos2::new(a.x, top), Pos2::new(b.x, top), b, a], cloth, Stroke::NONE));
    }
    for (k, down) in [(1, 0.62), (3, 0.78), (5, 0.7), (7, 0.55)] {
        let x = hem(k).x;
        p.line_segment([Pos2::new(x, r.bottom() - 4.0), Pos2::new(x + 2.0, r.top() + r.height() * down)], Stroke::new(1.0, fold));
    }
    let ink = Color32::from_rgb(112, 106, 92);
    p.text(r.left_top() + Vec2::new(8.0, 5.0), egui::Align2::LEFT_TOP, hotkey, egui::FontId::monospace(8.5), ink);
    p.text(r.center() + Vec2::new(0.0, 3.0), egui::Align2::CENTER_CENTER, wide(name), display_font(8.5), ink);
}
