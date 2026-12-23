//! What the picture tube does by itself: warms up, blinks between screens, and shows trouble.
//!
//! Nothing here flashes the whole picture on and off, and STEADY PICTURE stops all of it.

use crate::app::LunarTerminalApp;
use crate::theme::{self, light, scatter, TEXT, WELL};
use crate::weather::{Phase, WARN_SEC};
use eframe::egui::{layers::ShapeIdx, Color32, Painter, Pos2, Rect, Shape, Vec2};

const WARM_UP_SEC: f32 = 1.6;
const CHANGE_SEC: f32 = 0.22;
/// Battery charge below which the picture starts to suffer: where the low-battery warning comes.
const WEAK_BELOW_WH: f32 = 750.0;

pub struct Tube {
    /// Seconds since it was switched on.
    on_for: f32,
    /// Seconds since another screen was chosen.
    changed_for: f32,
    /// How bad the picture is, 0 to 1. Follows the station's trouble with a little delay.
    trouble: f32,
    clock: f32,
}

impl Default for Tube {
    /// Warm, and with nothing happening.
    fn default() -> Self {
        Self { on_for: WARM_UP_SEC, changed_for: CHANGE_SEC, trouble: 0.0, clock: 0.0 }
    }
}

impl Tube {
    pub fn switch_on(&mut self) {
        self.on_for = 0.0;
    }

    pub fn change_screen(&mut self) {
        self.changed_for = 0.0;
    }

    /// Moves bands of the picture sideways. Must come before the glow, so that the moved parts glow too.
    fn tear(&self, p: &Painter, glass: Rect, from: ShapeIdx) {
        if self.trouble < 0.3 {
            return;
        }
        let beat = (self.clock * 3.0) as u32;
        for k in 0..3 {
            let roll = |n: u32| scatter(beat * 16 + k * 4 + n);
            if roll(0) > self.trouble * 0.7 {
                continue;
            }
            let top = glass.top() + roll(1) * (glass.height() - 50.0);
            let band = Rect::from_min_size(Pos2::new(glass.left(), top), Vec2::new(glass.width(), 8.0 + 34.0 * roll(2)));
            let by = Vec2::new((roll(3) - 0.5) * 44.0 * self.trouble, 0.0);
            p.ctx().graphics_mut(|g| {
                let list = g.entry(p.layer_id());
                let moved: Vec<_> = list
                    .all_entries()
                    .skip(from.0)
                    .filter(|s| s.clip_rect.intersects(band) && s.shape.visual_bounding_rect().intersects(band))
                    .map(|s| (s.clip_rect.translate(by).intersect(band), s.shape.clone()))
                    .collect();
                list.add(band, Shape::rect_filled(band, 0.0, WELL));
                for (clip, mut shape) in moved {
                    match &mut shape {
                        // `translate` would copy every letter.
                        Shape::Text(text) => text.pos += by,
                        other => other.translate(by),
                    }
                    list.add(clip, shape);
                }
            });
        }
    }

    /// Static, and a dark bar that rolls slowly down.
    fn interference(&self, p: &Painter, glass: Rect) {
        if self.trouble < 0.02 {
            return;
        }
        let bar = 90.0;
        let top = glass.top() - bar + (self.clock / 5.0).fract() * (glass.height() + bar);
        let (dark, clear) = (Color32::from_black_alpha((120.0 * self.trouble) as u8), Color32::TRANSPARENT);
        let p = p.with_clip_rect(glass);
        theme::shade(&p, Rect::from_min_size(Pos2::new(glass.left(), top), Vec2::new(glass.width(), bar / 2.0)), clear, dark);
        theme::shade(&p, Rect::from_min_size(Pos2::new(glass.left(), top + bar / 2.0), Vec2::new(glass.width(), bar / 2.0)), dark, clear);

        let beat = (self.clock * 10.0) as u32;
        for k in 0..(320.0 * self.trouble * self.trouble) as u32 {
            let roll = |n: u32| scatter(beat.wrapping_mul(4096) + k * 4 + n);
            let at = glass.min + Vec2::new(roll(0) * glass.width(), roll(1) * glass.height());
            let speck = Rect::from_min_size(at, Vec2::new(2.0 + 16.0 * roll(2) * roll(2), 1.5));
            p.rect_filled(speck, 0.0, light(TEXT, 0.15 + 0.45 * roll(3)));
        }
    }

    /// The blink between two screens: the new picture comes up out of the dark behind a falling line.
    fn blink(&self, p: &Painter, glass: Rect) {
        let t = self.changed_for / CHANGE_SEC;
        if t >= 1.0 {
            return;
        }
        p.rect_filled(glass, 9.0, WELL.gamma_multiply((1.0 - t) * 0.75));
        let y = glass.top() + t * glass.height();
        p.rect_filled(Rect::from_x_y_ranges(glass.x_range(), y - 1.0..=y + 1.0), 0.0, light(TEXT, 0.35 * (1.0 - t)));
    }

    /// Dark, then a bright line, then the line opens into the picture.
    fn warm_up(&self, p: &Painter, glass: Rect) {
        let t = self.on_for;
        if t >= WARM_UP_SEC {
            return;
        }
        let step = |from: f32, to: f32| ((t - from) / (to - from)).clamp(0.0, 1.0);
        let (wide, open, fade) = (step(0.3, 0.7), step(0.7, 1.1).powi(2), step(1.0, WARM_UP_SEC));
        let half = open * glass.height() / 2.0;
        let mid = glass.center().y;
        p.rect_filled(Rect::from_min_max(glass.min, Pos2::new(glass.right(), mid - half)), 0.0, WELL);
        p.rect_filled(Rect::from_min_max(Pos2::new(glass.left(), mid + half), glass.max), 0.0, WELL);
        let line = Rect::from_center_size(glass.center(), Vec2::new(glass.width() * wide, 2.0 + 2.0 * half));
        p.rect_filled(line, 0.0, light(TEXT, (1.0 - fade) * (0.9 - 0.65 * open)));
    }
}

impl LunarTerminalApp {
    /// How bad the picture should be right now, 0 to 1.
    fn picture_trouble(&self) -> f32 {
        let storm = &self.progress.storm;
        let protons = match storm.phase {
            Phase::Clear => 0.0,
            Phase::Warning => 0.3 * (1.0 - storm.left_sec / WARN_SEC),
            Phase::Raging if storm.stowed => 0.25,
            Phase::Raging => 1.0,
        };
        let draining = self.facility.net_power_w < 0.0 || self.anomaly.brownout_alert_active;
        let weak = if draining { 0.6 * (1.0 - self.facility.battery_wh / WEAK_BELOW_WH).clamp(0.0, 1.0) } else { 0.0 };
        protons.max(weak)
    }

    pub(crate) fn update_tube(&mut self, dt: f32) {
        // The window's clock can step back.
        let dt = dt.max(0.0);
        let want = self.picture_trouble();
        let tube = &mut self.tube;
        tube.clock += dt;
        tube.changed_for += dt;
        // A cold tube waits for the player to finish reading the card in front of it.
        if self.card.is_none() {
            tube.on_for += dt;
        }
        tube.trouble += (want - tube.trouble).clamp(-dt, dt);
    }

    /// Everything that happens to the picture between drawing it and putting the glass in front.
    /// `bare` marks where the empty tube was drawn, and `from` where the picture on it begins.
    pub(crate) fn finish_picture(&self, p: &Painter, glass: Rect, bare: ShapeIdx, from: ShapeIdx) {
        let moving = !self.inst.crt_steady;
        if moving {
            self.tube.tear(p, glass, from);
        }
        theme::glow(p, from, self.inst.crt_glow);
        if moving {
            self.tube.interference(p, glass);
            self.tube.blink(p, glass);
            self.tube.warm_up(p, glass);
        }
        theme::recolour(p, bare, self.inst.crt_phosphor);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    impl Tube {
        pub fn at(on_for: f32, trouble: f32) -> Self {
            Self { on_for, trouble, clock: 1.4, ..Default::default() }
        }

        /// Finishes a change of screen, for pictures of how a screen normally looks.
        pub fn settle(&mut self) {
            self.changed_for = CHANGE_SEC;
        }

        pub fn trouble(&self) -> f32 {
            self.trouble
        }

        pub fn is_warm(&self) -> bool {
            self.on_for >= WARM_UP_SEC
        }
    }
}
