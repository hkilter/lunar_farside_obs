//! Jupiter's radio storms: they come when the right side of Jupiter faces us and Io is in the right
//! part of its orbit. The player reads both off a chart and says when the next one starts.
//!
//! The regions are the ones observers use, rounded. Jupiter's day and Io's month keep their real
//! lengths relative to each other, but run 240 times faster.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::pulsars::ATLAS;
use crate::story::Card;
use crate::theme::*;
use crate::types::{InstrumentMode, BAND_MHZ};
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Stroke, Vec2};
use serde::{Deserialize, Serialize};

/// Where Jupiter stands in the game's sky, and where in the band it is loudest.
pub const AT: (f32, f32) = (112.40, 21.15);
const MHZ: f32 = 21.8;
const DM: f32 = 4.10;

/// Seconds of play for an hour at Jupiter.
const HOUR_SEC: f64 = 15.0;
const DAY_SEC: f64 = 9.925 * HOUR_SEC;
const IO_SEC: f64 = 42.46 * HOUR_SEC;

/// How close a forecast has to be, in seconds.
pub const TOLERANCE_SEC: f64 = 12.0;
/// A forecast is made at least this far ahead.
pub const LEAD_SEC: std::ops::RangeInclusive<f32> = 20.0..=720.0;
/// How long the array has to hear a storm to record it.
const DWELL_SEC: f32 = 5.0;

pub struct Region {
    pub name: &'static str,
    /// Which longitudes of Jupiter must face us, and where Io must be, counted from behind the planet.
    longitude: (f32, f32),
    io: (f32, f32),
    story: &'static str,
}

pub const REGIONS: [Region; 3] = [
    Region {
        name: "IO-A",
        longitude: (200.0, 290.0),
        io: (205.0, 260.0),
        story: "Long, rolling bursts that sound like surf. In 1955 Bernard Burke and Kenneth Franklin kept finding a scruffy signal on their charts in Maryland and suspected a farmhand's car, driving home from a date. It rose with the stars, so it wasn't a car. It was the first radio signal ever heard from another planet.",
    },
    Region {
        name: "IO-B",
        longitude: (90.0, 200.0),
        io: (70.0, 115.0),
        story: "The most dependable of them. In 1964 Keith Bigg noticed that the storms keep Io's timetable as well as Jupiter's. Io ploughs through Jupiter's magnetic field and drives a current of millions of amperes down to the planet. The storm is what that current sounds like where it lands.",
    },
    Region {
        name: "IO-C",
        longitude: (300.0, 20.0),
        io: (225.0, 260.0),
        story: "The faint one, from the other edge of the planet. The beam is a thin hollow cone, and we hear it only while its wall sweeps across us: twice a turn, once from each side of Jupiter. Between times it is just as loud, and aimed at somebody else.",
    },
];

/// The longitude of Jupiter that faces us, and Io's place in its orbit, in degrees.
pub fn angles(played_sec: f64) -> (f32, f32) {
    let turn = |period: f64, from: f64| ((played_sec / period + from).rem_euclid(1.0) * 360.0) as f32;
    (turn(DAY_SEC, 0.1), turn(IO_SEC, 0.05))
}

fn within(deg: f32, (from, to): (f32, f32)) -> bool {
    if from <= to { (from..to).contains(&deg) } else { deg >= from || deg < to }
}

/// The region whose storm is reaching us, if any.
pub fn storm(played_sec: f64) -> Option<usize> {
    let (longitude, io) = angles(played_sec);
    REGIONS.iter().position(|r| within(longitude, r.longitude) && within(io, r.io))
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Jupiter {
    pub recorded: Vec<String>,
    /// Play time the player says the next storm will start.
    pub forecast: Option<f64>,
    /// How far ahead the dial on the chart is set.
    pub ahead_sec: f32,
    /// The storm now running was forecast, and has been heard for this long.
    #[serde(skip)]
    heard_sec: Option<f32>,
    #[serde(skip)]
    raging: Option<usize>,
    /// How strong the storm is here, 0 to 1.
    #[serde(skip)]
    level: f32,
}

impl Jupiter {
    pub fn has(&self, name: &str) -> bool {
        self.recorded.iter().any(|n| n == name)
    }

    /// Ragged bursts across the upper half of the band, in the newest row of the waterfall.
    pub fn paint_row(&self, row: &mut [f32], beam: f32, t_sec: f64) {
        let level = self.level * beam;
        if level < 0.05 {
            return;
        }
        let slot = (t_sec * 9.0).rem_euclid(100_000.0) as u32;
        let swell = 0.4 + 0.6 * scatter(slot / 4);
        let n = row.len();
        for (k, db) in row.iter_mut().enumerate() {
            let mhz = k as f32 / n as f32 * BAND_MHZ;
            // Loudest in the middle of its range and gone at both ends
            let reach = (1.0 - ((mhz - 21.5) / 7.5).powi(2)).max(0.0);
            let grain = scatter(slot.wrapping_mul(977).wrapping_add(k as u32 / 3));
            *db += 20.0 * level * reach * swell * (grain - 0.25).max(0.0);
        }
    }
}

impl LunarTerminalApp {
    pub(crate) fn jupiter_beam(&self) -> f32 {
        let off = self.inst.angular_separation(AT.0, AT.1);
        (-0.5 * (off / self.inst.beamwidth_deg).powi(2)).exp()
    }

    fn hears_jupiter(&self) -> bool {
        self.inst.angular_separation(AT.0, AT.1) < 6.0
            && self.inst.high_voltage_enabled
            && self.inst.cryo_temp_k < 10.0
            && (self.inst.bfo_freq_mhz - MHZ).abs() < 3.0
    }

    pub(crate) fn update_jupiter(&mut self, dt: f32) {
        // The window's clock can step back.
        let dt = dt.max(0.0);
        let now = self.progress.played_sec;
        let kind = storm(now);
        let hears = self.hears_jupiter();
        let j = &mut self.progress.jupiter;
        let want = if kind.is_some() { 1.0 } else { 0.0 };
        j.level += (want - j.level).clamp(-dt / 1.5, dt / 1.5);
        let flux = 0.5 + 6.7 * j.level;
        for s in self.truth.sources.iter_mut().filter(|s| s.name.starts_with("JOVIAN")) {
            s.flux_jy = flux;
        }
        let before = std::mem::replace(&mut j.raging, kind);
        if !self.campaign.chapter_completed[0] {
            return;
        }
        if let (None, Some(_)) = (before, kind) {
            match j.forecast {
                Some(at) if (at - now).abs() <= TOLERANCE_SEC => {
                    j.forecast = None;
                    j.heard_sec = Some(0.0);
                    self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
                    self.push_log(&format!(
                        "JUPITER: THE STORM HAS STARTED, {:.0} s FROM YOUR FORECAST. {}",
                        (at - now).abs(),
                        if hears { "HOLD THE ARRAY ON IT" } else { "TURN THE ARRAY TO IT: 'JUPITER'" }
                    ));
                }
                None if hears => self.push_log("JUPITER: A STORM, AND NOBODY FORECAST IT. IT ONLY COUNTS IF YOU SAID WHEN"),
                _ => {}
            }
        }
        let j = &mut self.progress.jupiter;
        if let (Some(k), Some(heard)) = (kind, &mut j.heard_sec) {
            if hears {
                *heard += dt;
            }
            if *heard >= DWELL_SEC {
                j.heard_sec = None;
                let r = &REGIONS[k];
                if !j.has(r.name) {
                    j.recorded.push(r.name.into());
                }
                self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
                self.push_log(&format!("JUPITER: STORM {} FORECAST AND RECORDED", r.name));
                self.card = Some(Card::new("STORM ON JUPITER", r.name, &[r.story], "CARRY ON"));
            }
        } else if kind.is_none() && j.heard_sec.take().is_some() {
            self.push_log("JUPITER: THE STORM IS OVER, AND TOO LITTLE OF IT WAS HEARD. BE ON TARGET BEFORE IT STARTS");
        }
        if self.progress.jupiter.forecast.is_some_and(|at| now > at + TOLERANCE_SEC) {
            self.progress.jupiter.forecast = None;
            self.push_log(&format!("JUPITER: NO STORM BEGAN WITHIN {TOLERANCE_SEC:.0} s OF YOUR FORECAST. TRY AGAIN"));
        }
    }

    pub(crate) fn aim_at_jupiter(&mut self) {
        self.progress.survey = None;
        self.refresh_sources();
        self.inst.libration_comp_enabled = true;
        self.inst.target_ra = AT.0;
        self.inst.target_dec = AT.1;
        self.inst.bfo_freq_mhz = MHZ;
        self.inst.dedispersion_dm = DM;
        self.fold.reset();
        self.atlas_pick = ATLAS.len();
        self.switch_mode(InstrumentMode::PulsarAtlas);
        self.push_log("JUPITER: TURNING THE ARRAY. WORK OUT WHEN THE NEXT STORM STARTS, THEN 'FORECAST <SECONDS>'");
    }

    pub(crate) fn forecast_storm(&mut self, ahead_sec: f32) {
        if !self.campaign.chapter_completed[0] {
            self.push_log("JUPITER: FINISH THE FIRST CHAPTER, THEN THERE IS TIME FOR PLANETS");
            return;
        }
        if !LEAD_SEC.contains(&ahead_sec) {
            self.push_log(&format!("JUPITER: A FORECAST IS {:.0} TO {:.0} SECONDS AHEAD", LEAD_SEC.start(), LEAD_SEC.end()));
            return;
        }
        self.progress.jupiter.forecast = Some(self.progress.played_sec + ahead_sec as f64);
        self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
        self.push_log(&format!("JUPITER: STORM FORECAST IN {ahead_sec:.0} s, GIVE OR TAKE {TOLERANCE_SEC:.0}. BE LISTENING"));
    }

    /// Jupiter's page beside the atlas map.
    pub(crate) fn draw_jupiter(&mut self, ui: &mut egui::Ui) {
        let now = self.progress.played_sec;
        ui.label(mono(format!("RADIO STORMS  {}/{}", self.progress.jupiter.recorded.len(), REGIONS.len()), 11.0, AMBER));
        ui.label(prose("Jupiter", 25.0, TEXT));
        ui.label(prose("It storms when the dot is inside a box: the right side of Jupiter toward us, and Io in the right place. Slide the ring to where the dot next enters one.", 14.0, TEXT));

        let mut ahead = self.progress.jupiter.ahead_sec.clamp(*LEAD_SEC.start(), *LEAD_SEC.end());
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().min(300.0), 176.0), egui::Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, WELL);
        let at = |(x, y): (f32, f32)| Pos2::new(rect.left() + x / 360.0 * rect.width(), rect.bottom() - y / 360.0 * rect.height());
        for k in 1..4 {
            let q = at((k as f32 * 90.0, k as f32 * 90.0));
            p.vline(q.x, rect.y_range(), Stroke::new(1.0, GRID));
            p.hline(rect.x_range(), q.y, Stroke::new(1.0, GRID));
        }
        for r in &REGIONS {
            let color = if self.progress.jupiter.has(r.name) { AMBER } else { DIM };
            let (a, b) = r.longitude;
            let parts = if a <= b { vec![(a, b)] } else { vec![(a, 360.0), (0.0, b)] };
            for (n, (a, b)) in parts.into_iter().enumerate() {
                let zone = Rect::from_two_pos(at((a, r.io.0)), at((b, r.io.1)));
                p.rect(zone, 0.0, color.gamma_multiply(0.16), Stroke::new(1.0, color));
                if n == 0 {
                    p.text(zone.center_top() - Vec2::new(0.0, 2.0), Align2::CENTER_BOTTOM, r.name, FontId::monospace(9.5), color);
                }
            }
        }
        // Where it has been, fading
        for k in 1..60 {
            let q = at(angles(now - k as f64 * 2.5));
            p.circle_filled(q, 1.0, DIM.gamma_multiply(1.0 - k as f32 / 60.0));
        }
        let storming = storm(now).is_some();
        p.circle_filled(at(angles(now)), 3.5, if storming { AMBER } else { GREEN });
        p.circle_stroke(at(angles(now + ahead as f64)), 5.0, Stroke::new(1.4, TEXT));
        if let Some(when) = self.progress.jupiter.forecast {
            corners(&p, Rect::from_center_size(at(angles(when)), Vec2::splat(16.0)), 4.0, Stroke::new(1.3, AMBER));
        }
        p.rect_stroke(rect, 0.0, Stroke::new(1.0, EDGE));
        ui.label(mono("ACROSS: JUPITER'S LONGITUDE.  UP: IO'S PLACE", 9.5, DIM));

        ui.spacing_mut().slider_width = 190.0;
        ui.add(egui::Slider::new(&mut ahead, LEAD_SEC).suffix(" s").fixed_decimals(0));
        self.progress.jupiter.ahead_sec = ahead;
        ui.label(mono(format!("THAT IS {:.1} HOURS AT JUPITER", ahead as f64 / HOUR_SEC), 10.0, DIM));
        let hears = self.hears_jupiter();
        if crate::screens::big_button(ui, if hears { "ON TARGET" } else { "1. AIM AT JUPITER" }, !hears) {
            self.execute_command("JUPITER");
        }
        let waiting = self.progress.jupiter.forecast;
        let label = match waiting {
            Some(when) => format!("FORECAST: IN {:.0} s", (when - now).max(0.0)),
            None => format!("2. FORECAST A STORM IN {ahead:.0} s"),
        };
        if crate::screens::big_button(ui, &label, waiting.is_none() && self.campaign.chapter_completed[0]) {
            self.execute_command(&format!("FORECAST {ahead:.0}"));
        }
        let status = match (storming, self.progress.jupiter.heard_sec, hears) {
            (true, Some(_), true) => "Your storm. Hold still.",
            (true, _, true) => "It is storming now. The next one is yours to call.",
            (_, _, true) => "Only hiss from Jupiter, for now.",
            _ => "The array isn't on Jupiter.",
        };
        ui.label(mono(status, 11.0, BLUE));
        for r in REGIONS.iter().filter(|r| self.progress.jupiter.has(r.name)) {
            ui.add_space(4.0);
            ui.label(mono(r.name, 11.0, AMBER));
            ui.label(prose(r.story, 14.0, TEXT));
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Start and length of each storm in the first `sec` seconds, and its region.
    pub fn storms(sec: f64) -> Vec<(f64, f64, usize)> {
        let mut out: Vec<(f64, f64, usize)> = Vec::new();
        let mut last = None;
        for n in 0..(sec * 4.0) as u64 {
            let t = n as f64 / 4.0;
            let now = storm(t);
            match (last, now) {
                (None, Some(k)) => out.push((t, 0.0, k)),
                (Some(_), None) => out.last_mut().unwrap().1 = t - out.last().unwrap().0,
                _ => {}
            }
            last = now;
        }
        out
    }

    #[test]
    fn every_kind_of_storm_comes_round_within_an_hour() {
        let all = storms(3600.0);
        let mut long_enough = [0; 3];
        for (_, length, kind) in &all {
            long_enough[*kind] += usize::from(*length > 2.0 * DWELL_SEC as f64);
        }
        assert!(long_enough.iter().all(|n| *n >= 2), "{all:?}");
        let gaps = all.windows(2).map(|w| w[1].0 - w[0].0).fold(0.0, f64::max);
        assert!(gaps < *LEAD_SEC.end() as f64, "nothing to forecast for {gaps} s");
        // Regions never overlap, or one storm could hide another.
        for r in 0..REGIONS.len() {
            for q in 0..r {
                let both = (0..360).any(|d| within(d as f32, REGIONS[r].longitude) && within(d as f32, REGIONS[q].longitude));
                let io = (0..360).any(|d| within(d as f32, REGIONS[r].io) && within(d as f32, REGIONS[q].io));
                assert!(!(both && io));
            }
        }
    }
}
