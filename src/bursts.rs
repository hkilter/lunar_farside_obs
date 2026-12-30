//! Fast radio bursts: one sweep down the band, gone in a second, and never from the same place twice.
//!
//! The dispersions are those of real bursts. Their arrival here, and the time they take to cross
//! the band, are the game's.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::story::Card;
use crate::theme::*;
use crate::faces::Graph;
use crate::types::{InstrumentMode, BAND_MHZ};
use eframe::egui::{self, Pos2, Rect, Stroke, Vec2};
use rand::Rng;
use serde::{Deserialize, Serialize};

pub struct Burst {
    pub name: &'static str,
    pub dm: f32,
    pub distance: &'static str,
    pub story: &'static str,
}

pub const BURSTS: [Burst; 7] = [
    Burst {
        name: "FRB 20010724",
        dm: 375.0,
        distance: "Never pinned down. Perhaps a billion light years.",
        story: "The first. It was recorded at Parkes in 2001 and sat in the archive for six years, until Duncan Lorimer and a student, David Narkevic, found it while looking for something else. One flash, brighter than anything near it, and it has never come back.",
    },
    Burst {
        name: "FRB 20121102A",
        dm: 557.0,
        distance: "A dwarf galaxy about 3 billion light years away.",
        story: "The first one that repeated. That ruled out anything that destroys itself in the act, and it let telescopes around the world take turns until they had its address: a small, dim galaxy that nobody would have looked at twice.",
    },
    Burst {
        name: "FRB 20180916B",
        dm: 349.0,
        distance: "A spiral galaxy about 500 million light years away.",
        story: "It keeps a timetable. Four days of bursts, twelve days of nothing, every 16.35 days. Something is turning, or orbiting, or swinging its beam past us like a slow lighthouse.",
    },
    Burst {
        name: "FRB 20200120E",
        dm: 87.8,
        distance: "The galaxy M81, 12 million light years away.",
        story: "The nearest one outside our Galaxy, and it lives in the wrong kind of place: a globular cluster, a ball of stars so old that nothing young and violent should be left in it.",
    },
    Burst {
        name: "FRB 20200428",
        dm: 332.7,
        distance: "Inside our own Galaxy, about 30,000 light years away.",
        story: "This one came from a star we already knew: a magnetar, a dead star with a magnetic field a thousand million million times the Earth's. It was the first proof of what at least some of the bursts are. Its dispersion is all Milky Way, so the rule of thumb about distance is no use here.",
    },
    Burst {
        name: "FRB 20190520B",
        dm: 1205.0,
        distance: "A dwarf galaxy about 3 billion light years away.",
        story: "Far more smeared than its distance allows. Most of the gas it passed through is right at the source, wrapped around whatever is making the bursts. Dispersion counts the electrons on the way. It doesn't say where on the way they were.",
    },
    Burst {
        name: "FRB 20220610A",
        dm: 1458.0,
        distance: "Its light set out about 8 billion years ago.",
        story: "One of the most distant ever caught. When this left, the Sun had not formed. On the way it crossed so much thin gas between the galaxies that astronomers used it to weigh that gas, which can't be seen any other way.",
    },
];

/// How long a burst can be caught after it starts.
pub const CATCH_SEC: f32 = 8.0;
/// The lowest frequency the sweep is followed to.
const FLOOR_MHZ: f32 = 4.0;
/// How much time the frozen picture covers.
const WINDOW_SEC: f32 = 2.1;
/// Where the top of the band arrives in the frozen picture.
const LEAD_SEC: f32 = 0.1;
/// How close the dial must be, as a share of the true dispersion.
const TOLERANCE: f32 = 0.04;
const DIAL: std::ops::RangeInclusive<f32> = 50.0..=1600.0;

/// Seconds a frequency arrives after the top of the band: later the lower it is, as 1/f².
pub fn delay_sec(dm: f32, mhz: f32) -> f32 {
    let to_5_mhz = 0.25 + dm / 1000.0;
    to_5_mhz * ((BAND_MHZ / mhz.max(0.1)).powi(2) - 1.0) / 35.0
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Held {
    pub index: usize,
    pub guess_dm: f32,
}

/// A burst crossing the band now.
#[derive(Clone)]
pub struct Live {
    pub index: usize,
    pub age: f32,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BurstLog {
    pub caught: Vec<String>,
    /// Play time of the next burst; 0 before the first is planned.
    pub next_at: f64,
    pub held: Option<Held>,
    #[serde(skip)]
    pub live: Option<Live>,
}

impl BurstLog {
    pub fn has(&self, name: &str) -> bool {
        self.caught.iter().any(|n| n == name)
    }

    /// One that hasn't been recorded if there is one.
    fn pick(&self, rng: &mut impl Rng) -> usize {
        let fresh: Vec<usize> = (0..BURSTS.len()).filter(|&i| !self.has(BURSTS[i].name)).collect();
        if fresh.is_empty() {
            rng.gen_range(0..BURSTS.len())
        } else {
            fresh[rng.gen_range(0..fresh.len())]
        }
    }

    /// Brightens the newest waterfall row where the sweep crossed it in the last `dt` seconds.
    pub fn paint_row(&self, row: &mut [f32], dt: f32) {
        let Some(live) = &self.live else { return };
        let dm = BURSTS[live.index].dm;
        let n = row.len();
        for (k, db) in row.iter_mut().enumerate() {
            let mhz = |k: usize| k as f32 / n as f32 * BAND_MHZ;
            if mhz(k) < FLOOR_MHZ {
                continue;
            }
            let (late, early) = (delay_sec(dm, mhz(k)), delay_sec(dm, mhz(k + 1)));
            if early <= live.age && late > live.age - dt {
                *db += 17.0;
            }
        }
    }
}

fn card(b: &Burst) -> Card {
    Card {
        kicker: "BURST RECORDED".into(),
        title: b.name.into(),
        body: vec![format!("Dispersion {:.0}. {}", b.dm, b.distance), b.story.into()],
        button: "CARRY ON",
    }
}

impl LunarTerminalApp {
    /// Whether the receiver could see a faint sweep right now.
    fn can_see_bursts(&self) -> bool {
        self.inst.high_voltage_enabled
            && self.inst.cryo_temp_k < 10.0
            && self.truth.solar_flux_index <= 2.4
            && self.earth_leak() < 0.4
            && !self.progress.ninth.is_busy()
    }

    pub(crate) fn update_bursts(&mut self, dt: f32) {
        if !self.campaign.chapter_completed[0] {
            return;
        }
        let now = self.progress.played_sec;
        let visible = self.can_see_bursts();
        let log = &mut self.progress.bursts;
        if log.next_at == 0.0 {
            log.next_at = now + self.rng.gen_range(90.0..180.0);
        }
        if let Some(live) = &mut log.live {
            live.age += dt;
            if live.age > CATCH_SEC {
                log.live = None;
                self.push_log("BURST: OVERWRITTEN. THE BUFFER ONLY HOLDS A FEW SECONDS. THERE WILL BE ANOTHER");
            }
        } else if now >= log.next_at && log.held.is_none() {
            if !visible {
                // Lost in the noise. Nobody will ever know.
                log.next_at = now + self.rng.gen_range(50.0..110.0);
                return;
            }
            log.next_at = now + self.rng.gen_range(150.0..300.0);
            log.live = Some(Live { index: log.pick(&mut self.rng), age: 0.0 });
            self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
            self.notify("SOMETHING SWEPT DOWN THE BAND", "Type CAPTURE before it scrolls away", BLUE);
            self.push_log("EVENT [BURST]: ONE SWEEP ACROSS THE WHOLE BAND, HIGH TO LOW. TYPE 'CAPTURE' TO FREEZE THE BUFFER");
        }
    }

    pub(crate) fn capture_burst(&mut self) {
        let Some(live) = self.progress.bursts.live.take() else {
            self.push_log(if self.progress.bursts.held.is_some() {
                "BURST: ONE IS ALREADY FROZEN ON F1. RECORD IT OR LET IT GO"
            } else {
                "BURST: NOTHING IN THE BUFFER BUT HISS"
            });
            return;
        };
        self.progress.bursts.held = Some(Held { index: live.index, guess_dm: 700.0 });
        self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
        self.switch_mode(InstrumentMode::VlfRadioArray);
        self.push_log("BURST: BUFFER FROZEN. ON F1, LAY THE CURVE ON THE SWEEP TO MEASURE ITS DISPERSION");
    }

    pub(crate) fn record_burst(&mut self) {
        let Some(held) = self.progress.bursts.held.clone() else { return };
        let b = &BURSTS[held.index];
        let off = (held.guess_dm - b.dm) / b.dm;
        if off.abs() > TOLERANCE {
            self.push_log(if off > 0.0 {
                "BURST: THE CURVE BENDS MORE THAN THE SWEEP DOES. LOWER THE DISPERSION"
            } else {
                "BURST: THE SWEEP BENDS MORE THAN THE CURVE DOES. RAISE THE DISPERSION"
            });
            return;
        }
        self.progress.bursts.held = None;
        self.progress.known.note(format!("gas {}", b.name), held.guess_dm);
        if !self.progress.bursts.has(b.name) {
            self.progress.bursts.caught.push(b.name.into());
        }
        self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
        self.push_log(&format!("BURST: {} RECORDED, DISPERSION {:.0}", b.name, b.dm));
        self.card = Some(card(b));
    }

    /// The bursts recorded so far, each a button that shows it again.
    pub(crate) fn draw_burst_shelf(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(mono(format!("BURSTS {}/{}", self.progress.bursts.caught.len(), BURSTS.len()), 11.0, AMBER));
            for b in BURSTS.iter().filter(|b| self.progress.bursts.has(b.name)) {
                if ui.small_button(mono(&b.name[4..], 10.5, TEXT)).on_hover_text(b.distance).clicked() {
                    self.card = Some(card(b));
                }
            }
        });
    }

    /// The frozen buffer, with a curve to lay on the sweep.
    pub(crate) fn draw_burst_fit(&mut self, ui: &mut egui::Ui, height: f32) {
        let Some(mut held) = self.progress.bursts.held.clone() else { return };
        let b = &BURSTS[held.index];
        ui.label(mono("FROZEN BUFFER, EARLIEST AT THE TOP, 4-30 MHz", 11.5, TEXT).strong());
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), (height - 96.0).max(120.0)), egui::Sense::hover());
        let p = ui.painter_at(rect);
        let g = Graph { r: Rect::from_min_max(rect.min + Vec2::new(38.0, 6.0), rect.max - Vec2::new(8.0, 24.0)), x: (FLOOR_MHZ, BAND_MHZ), y: (WINDOW_SEC, 0.0) };
        g.rule_x(&p, 5.0, 5);
        g.rule_y(&p, 0.5);
        p.text(rect.left_bottom(), egui::Align2::LEFT_BOTTOM, "s, MHz", egui::FontId::monospace(9.5), DIM);
        let rect = g.r;
        const COLS: usize = 104;
        const ROWS: usize = 56;
        let cell = Vec2::new(rect.width() / COLS as f32, rect.height() / ROWS as f32);
        let mhz_at = |c: f32| FLOOR_MHZ + c / COLS as f32 * (BAND_MHZ - FLOOR_MHZ);
        for r in 0..ROWS {
            let t = (r as f32 + 0.5) / ROWS as f32 * WINDOW_SEC;
            for c in 0..COLS {
                let noise = 0.14 + 0.24 * scatter((held.index * 9973 + r * COLS + c) as u32);
                let on = (t - LEAD_SEC - delay_sec(b.dm, mhz_at(c as f32 + 0.5))).abs() < 0.04;
                let at = rect.min + Vec2::new(c as f32 * cell.x, r as f32 * cell.y);
                p.rect_filled(Rect::from_min_size(at, cell.ceil()).intersect(rect), 0.0, heat(noise + if on { 0.5 } else { 0.0 }));
            }
        }
        let curve: Vec<Pos2> = (0..=COLS)
            .map(|c| {
                let t = LEAD_SEC + delay_sec(held.guess_dm, mhz_at(c as f32));
                rect.min + Vec2::new(c as f32 * cell.x, t / WINDOW_SEC * rect.height())
            })
            .collect();
        p.add(egui::Shape::line(curve, Stroke::new(1.8, GREEN)));
        p.rect_stroke(rect, 0.0, Stroke::new(1.0, EDGE));

        ui.label(prose("Low notes arrive late: the gas on the way holds them back. Bend the green curve until it lies on the sweep.", 14.0, TEXT));
        ui.horizontal(|ui| {
            // The box, the word and the two buttons need the rest of the row.
            ui.spacing_mut().slider_width = (ui.available_width() - 285.0).clamp(80.0, 260.0);
            ui.add(egui::Slider::new(&mut held.guess_dm, DIAL).text("DISPERSION").fixed_decimals(0));
            self.progress.bursts.held = Some(held);
            if ui.button(mono("RECORD", 12.0, AMBER)).clicked() {
                self.record_burst();
            }
            if ui.button("LET IT GO").clicked() {
                self.progress.bursts.held = None;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_burst_fits_the_dial_and_the_frozen_picture() {
        for b in &BURSTS {
            assert!(DIAL.contains(&b.dm), "{}", b.name);
            assert!(LEAD_SEC + delay_sec(b.dm, 5.0) < WINDOW_SEC, "{} runs off the picture", b.name);
            assert_eq!(delay_sec(b.dm, BAND_MHZ), 0.0);
            assert!(delay_sec(b.dm, 10.0) > delay_sec(b.dm, 20.0));
        }
        // Two bursts must not be mistaken for each other.
        for (i, a) in BURSTS.iter().enumerate() {
            for b in &BURSTS[i + 1..] {
                assert!((a.dm - b.dm).abs() / a.dm.min(b.dm) > TOLERANCE, "{} and {}", a.name, b.name);
            }
        }
    }

    #[test]
    fn a_sweep_touches_each_channel_once() {
        let mut log = BurstLog { live: Some(Live { index: 0, age: 0.0 }), ..Default::default() };
        let mut hits = vec![0; 128];
        let dt = 1.0 / 30.0;
        for _ in 0..(CATCH_SEC / dt) as usize {
            log.live.as_mut().unwrap().age += dt;
            let mut row = vec![0.0; 128];
            log.paint_row(&mut row, dt);
            for (h, db) in hits.iter_mut().zip(&row) {
                *h += usize::from(*db > 0.0);
            }
        }
        let first = (FLOOR_MHZ / BAND_MHZ * 128.0).ceil() as usize;
        assert!(hits[..first].iter().all(|h| *h == 0));
        // Low channels are slow to cross, so the sweep lingers in them.
        assert!(hits[first..].iter().all(|h| (1..=5).contains(h)), "{hits:?}");
        assert!(hits[100..].iter().all(|h| *h == 1), "{hits:?}");
    }
}
