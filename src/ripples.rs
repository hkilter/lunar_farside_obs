//! All the timed pulsars together. Every pair of stars drifts a little alike or unlike, and how that
//! depends on the angle between them tells a bad clock from a passing gravitational wave.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::pulsars::ATLAS;
use crate::screens::big_button;
use crate::story::Card;
use crate::theme::*;
use crate::timing::REFERENCE;
use eframe::egui::{self, Align2, FontId, Pos2, Stroke, Vec2};
use serde::{Deserialize, Serialize};

/// What `atlas_pick` is while this page is open. Jupiter comes just after the pulsars.
pub const PAGE: usize = ATLAS.len() + 1;
/// Stars that have to be timed before the pattern can be claimed.
pub const NEED: usize = 8;
/// How much worse than the best possible fit still counts.
const CLOSE_ENOUGH: f32 = 0.05;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ripples {
    /// How much the player has taken out for the station clock, and for the Moon's place.
    pub clock: f32,
    pub orbit: f32,
    pub claimed: bool,
}

/// Two stars: where they are, the angle between them, and how alike they drift.
pub struct Pair {
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub deg: f32,
    pub alike: f32,
}

/// What gravitational waves from all over the sky do to a pair of pulsars, after Hellings and Downs.
pub fn curve(deg: f32) -> f32 {
    let x = (1.0 - deg.to_radians().cos()) / 2.0;
    if x < 1e-6 { 0.5 } else { 0.5 - x / 4.0 + 1.5 * x * x.ln() }
}

fn angle_deg(a: (f32, f32), b: (f32, f32)) -> f32 {
    let (d1, d2, ra) = (a.1.to_radians(), b.1.to_radians(), (a.0 - b.0).to_radians());
    (d1.sin() * d2.sin() + d1.cos() * d2.cos() * ra.cos()).clamp(-1.0, 1.0).acos().to_degrees()
}

/// The errors in this game's clock and orbit, which every pair shares.
fn errors(seed: u32) -> (f32, f32) {
    let one = |n: u32| {
        let size = 0.25 + 0.3 * scatter(seed.wrapping_add(n));
        if scatter(seed.wrapping_add(n + 1)) < 0.5 { -size } else { size }
    };
    (one(1), one(3))
}

/// How far the dots lie from the curve, as a root mean square, with these two amounts taken out.
fn miss(pairs: &[Pair], clock: f32, orbit: f32) -> f32 {
    let sum: f32 = pairs.iter().map(|p| (p.alike - clock - orbit * p.deg.to_radians().cos() - curve(p.deg)).powi(2)).sum();
    (sum / pairs.len().max(1) as f32).sqrt()
}

/// The two amounts that bring the dots closest to the curve.
fn best(pairs: &[Pair]) -> (f32, f32) {
    let (mut n, mut c, mut cc, mut y, mut yc) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for p in pairs {
        let (cos, left) = (p.deg.to_radians().cos(), p.alike - curve(p.deg));
        n += 1.0;
        c += cos;
        cc += cos * cos;
        y += left;
        yc += left * cos;
    }
    let det: f32 = n * cc - c * c;
    if det.abs() < 1e-3 {
        return (0.0, 0.0);
    }
    ((y * cc - yc * c) / det, (n * yc - c * y) / det)
}

fn found_card() -> Card {
    Card::new(
        "ALL THE STARS TOGETHER",
        "Slow ripples",
        &[
            "Take out the clock, take out the Moon, and the stars still move together. Pairs close on the sky drift alike. Pairs at right angles drift a little opposite. Pairs on opposite sides half agree again. Nothing wrong with your station could do that.",
            "Space itself is stretching and shrinking, very slightly, over years. It is most likely the hum of giant black holes circling each other in the hearts of galaxies, all of them at once. Ron Hellings and George Downs drew this curve in 1983. In 2023 several teams showed the first good evidence for it, after fifteen years of listening or more.",
            "You are standing in it now. So is everyone you know.",
        ],
        "CARRY ON",
    )
}

impl LunarTerminalApp {
    /// Every pair of the pulsars that have been timed to the end.
    pub(crate) fn star_pairs(&self) -> Vec<Pair> {
        let stars: Vec<(&str, (f32, f32))> = ATLAS
            .iter()
            .map(|p| (p.name, (p.ra_deg, p.dec_deg)))
            .chain([(REFERENCE, (53.24, 54.57))])
            .filter(|(name, _)| self.progress.timing.finished(name))
            .collect();
        let seed = (self.truth.anomaly.period_sec * 10_000.0) as u32;
        let (clock, orbit) = errors(seed);
        let mut pairs = Vec::new();
        for (i, (name, a)) in stars.iter().enumerate() {
            for (other, b) in &stars[..i] {
                // The same noise for a pair whatever else has been timed
                let id = name.bytes().chain(other.bytes()).fold(seed, |n, c| n.wrapping_mul(31).wrapping_add(c as u32));
                let deg = angle_deg(*a, *b);
                let alike = curve(deg) + clock + orbit * deg.to_radians().cos() + 0.3 * (scatter(id) - 0.5);
                pairs.push(Pair { a: *a, b: *b, deg, alike });
            }
        }
        pairs
    }

    pub(crate) fn open_ripples(&mut self) {
        self.atlas_pick = PAGE;
        self.switch_mode(crate::types::InstrumentMode::PulsarAtlas);
    }

    pub(crate) fn claim_ripples(&mut self) {
        let stars = self.progress.timing.stars_finished();
        if self.progress.ripples.claimed {
            self.card = Some(found_card());
            return;
        }
        if stars < NEED {
            self.push_log(&format!("TIMING: {stars} STARS TIMED TO THE END. IT TAKES {NEED} TO SEE A PATTERN BETWEEN THEM"));
            return;
        }
        let pairs = self.star_pairs();
        let (clock, orbit) = best(&pairs);
        let r = &self.progress.ripples;
        let excess = (miss(&pairs, r.clock, r.orbit).powi(2) - miss(&pairs, clock, orbit).powi(2)).max(0.0).sqrt();
        if excess > CLOSE_ENOUGH {
            self.push_log("TIMING: THE DOTS DON'T FOLLOW THE CURVE YET. NOBODY WOULD BELIEVE IT. KEEP TAKING OUT THE ERRORS");
            return;
        }
        self.progress.ripples.claimed = true;
        self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
        self.push_log("TIMING: THE STARS DRIFT TOGETHER THE WAY A GRAVITATIONAL WAVE WOULD MOVE THEM");
        self.card = Some(found_card());
        self.autosave();
    }

    /// The page beside the atlas map.
    pub(crate) fn draw_ripples(&mut self, ui: &mut egui::Ui) {
        let stars = self.progress.timing.stars_finished();
        let pairs = self.star_pairs();
        ui.label(mono(format!("STARS TIMED TO THE END  {stars}, NEED {NEED}"), 11.0, AMBER));
        ui.label(prose("All together", 25.0, TEXT));
        ui.label(prose("Each dot is two stars. Its height is how alike they drift. If space itself is rippling, the dots will lie along the line.", 14.0, TEXT));

        let r = &mut self.progress.ripples;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().min(300.0), 190.0), egui::Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, WELL);
        // Dots beyond the chart wait at its edge.
        let at = |deg: f32, alike: f32| {
            Pos2::new(rect.left() + deg / 180.0 * rect.width(), rect.top() + ((1.2 - alike) / 2.2).clamp(0.03, 0.97) * rect.height())
        };
        for deg in [45.0, 90.0, 135.0] {
            p.vline(at(deg, 0.0).x, rect.y_range(), Stroke::new(1.0, GRID));
        }
        p.hline(rect.x_range(), at(0.0, 0.0).y, Stroke::new(1.0, EDGE));
        let line: Vec<Pos2> = (0..=60).map(|k| at(k as f32 * 3.0, curve(k as f32 * 3.0))).collect();
        p.add(egui::Shape::line(line, Stroke::new(1.5, GREEN)));
        let left = |q: &Pair| q.alike - r.clock - r.orbit * q.deg.to_radians().cos();
        for q in &pairs {
            p.circle_filled(at(q.deg, left(q)), 1.8, DIM);
        }
        // Averages over 30 degrees at a time
        for k in 0..6 {
            let near: Vec<&Pair> = pairs.iter().filter(|q| ((q.deg / 30.0) as usize).min(5) == k).collect();
            if near.len() >= 2 {
                let n = near.len() as f32;
                let deg = near.iter().map(|q| q.deg).sum::<f32>() / n;
                p.circle_filled(at(deg, near.iter().map(|q| left(q)).sum::<f32>() / n), 4.0, AMBER);
            }
        }
        p.text(rect.left_top() + Vec2::new(5.0, 4.0), Align2::LEFT_TOP, "ALIKE", FontId::monospace(9.5), DIM);
        p.text(rect.left_bottom() + Vec2::new(5.0, -4.0), Align2::LEFT_BOTTOM, "OPPOSITE", FontId::monospace(9.5), DIM);
        p.rect_stroke(rect, 0.0, Stroke::new(1.0, EDGE));
        ui.label(mono("ACROSS: ANGLE BETWEEN THE TWO, 0 TO 180°", 9.5, DIM));

        if stars < 2 {
            ui.add_space(4.0);
            ui.label(prose("Pick a star on the map, lock on to it and time it six times. Two finished stars make the first dot.", 14.0, TEXT));
            return;
        }
        ui.label(prose("Two mistakes of ours are in there too. A wrong clock lifts or lowers every pair. A wrong place for the Moon tips the whole pattern. Take them out.", 14.0, TEXT));
        ui.spacing_mut().slider_width = 190.0;
        ui.label(mono("STATION CLOCK", 10.0, DIM));
        ui.add(egui::Slider::new(&mut r.clock, -0.8..=0.8).fixed_decimals(2));
        ui.label(mono("THE MOON'S PLACE", 10.0, DIM));
        ui.add(egui::Slider::new(&mut r.orbit, -0.8..=0.8).fixed_decimals(2));
        ui.label(mono(format!("DOTS MISS THE LINE BY {:.2}", miss(&pairs, r.clock, r.orbit)), 11.0, BLUE));
        let label = match (r.claimed, stars >= NEED) {
            (true, _) => "FOUND. READ IT AGAIN".to_string(),
            (_, true) => "CLAIM IT: THEY FOLLOW THE LINE".into(),
            _ => format!("TIME {} MORE", NEED - stars),
        };
        if big_button(ui, &label, r.claimed || stars >= NEED) {
            self.claim_ripples();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    impl LunarTerminalApp {
        /// Drags both sliders to where the dots fit best, to two decimals as a player could.
        pub fn fit_ripples(&mut self) {
            let (clock, orbit) = best(&self.star_pairs());
            let round = |v: f32| (v * 100.0).round() / 100.0;
            (self.progress.ripples.clock, self.progress.ripples.orbit) = (round(clock), round(orbit));
        }
    }

    #[test]
    fn the_curve_is_hellings_and_downs() {
        assert!((curve(0.0) - 0.5).abs() < 1e-3 && (curve(180.0) - 0.25).abs() < 1e-3);
        let lowest = (0..=180).min_by(|a, b| curve(*a as f32).total_cmp(&curve(*b as f32))).unwrap();
        assert!((80..=85).contains(&lowest) && (curve(lowest as f32) + 0.15).abs() < 0.01, "{lowest}");
        assert!((angle_deg((10.0, 0.0), (350.0, 0.0)) - 20.0).abs() < 0.01);
    }

    #[test]
    fn the_errors_always_hide_the_curve_and_stay_on_the_sliders() {
        for seed in 11_500..28_000 {
            let (clock, orbit) = errors(seed);
            assert!([clock, orbit].iter().all(|e| (0.25..=0.55).contains(&e.abs())));
        }
    }
}
