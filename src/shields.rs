//! Worlds with shields: a planet with a magnetic field sings in circularly polarised radio, up to a
//! frequency that gives the strength of the field. F4 hears it once the planet's size is known.
//!
//! The fields are invented: nobody has surely heard a planet of another star. That the two hot giants
//! are silent is not. The air boiling off a planet that close in is too full of loose electrons to let
//! the radio out (Weber and others, 2017), so silence there doesn't mean that there is no field.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::faces::{small, Graph};
use crate::screens::{big_button, split};
use crate::story::Card;
use crate::theme::*;
use crate::transit::{ORBIT_SEC, STARS};
use crate::truth::phase_at;
use crate::types::InstrumentMode;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use rand_distr::{Distribution, Normal};
use serde::{Deserialize, Serialize};

/// Electrons circle a field this many million times a second for every gauss.
pub const MHZ_PER_GAUSS: f32 = 2.8;
/// How much of the band F4 draws, in how many rows and columns.
const TOP_MHZ: f32 = 8.0;
const ROWS: usize = 48;
const COLS: usize = 50;
/// The receiver hears this far to each side of where it is tuned.
const REACH_MHZ: f32 = 1.0;
/// Share of the picture that must be filled in before an answer counts.
const ENOUGH: f32 = 0.6;
/// How close the field must be, as a share of the true one.
const TOLERANCE: f32 = 0.12;
/// Random error of one reading, as a share of the full signal.
const NOISE: f32 = 0.9;

pub struct World {
    pub planet: &'static str,
    ra_deg: f32,
    dec_deg: f32,
    /// Gauss at the poles, and +1 for right-handed waves or -1 for left. None if no radio gets out.
    pub field: Option<(f32, f32)>,
    story: &'static str,
}

/// In the order of `STARS`.
pub const WORLDS: [World; 6] = [
    World { planet: "HD 209458 b", ra_deg: 330.80, dec_deg: 18.88, field: None,
        story: "Its air is boiling off into space, and what comes off is full of loose electrons. Radio this low can't get out through that. It may have a field as strong as Jupiter's, and be shouting. It may have none. From here the two sound the same." },
    World { planet: "GJ 1214 b", ra_deg: 258.83, dec_deg: 4.96, field: Some((2.2, 1.0)),
        story: "About a sixth of Jupiter's. Somewhere under all that haze something is stirring: metal, or water squeezed so hard that it carries a current." },
    World { planet: "TRAPPIST-1 e", ra_deg: 346.62, dec_deg: -5.04, field: Some((0.5, -1.0)),
        story: "Close to the Earth's own, at the poles. A compass would work there. It would take you some time to find out which end was north." },
    World { planet: "WASP-39 b", ra_deg: 217.33, dec_deg: -3.44, field: None,
        story: "Another giant, as close in to its sun as the first one. Its air should be thick with loose electrons too, and then nothing gets out, whatever is going on inside." },
    World { planet: "LHS 1140 b", ra_deg: 11.25, dec_deg: -15.27, field: Some((1.1, 1.0)),
        story: "Nearly twice the Earth's. A snowball, perhaps, with one round patch of sea. And a long way down under the ice, something hot that has never stopped moving." },
    World { planet: "K2-18 b", ra_deg: 172.56, dec_deg: 7.59, field: Some((1.7, -1.0)),
        story: "One more thing for people to argue about, and the first about this planet that can be settled with a pencil." },
];

/// How strong the planet's radio is at this point in its orbit, 0 to 1. The beam sweeps over us once
/// each time round, and its two edges lean together toward the top.
fn beam(cutoff_mhz: f32, phase: f32, mhz: f32) -> f32 {
    let x = mhz / cutoff_mhz;
    let half = 0.26 - 0.10 * x * x;
    let side = ((half - (phase - 0.42).abs()) / 0.03).clamp(0.0, 1.0);
    let top = ((cutoff_mhz - mhz) / 0.12 + 0.5).clamp(0.0, 1.0);
    side * top
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Shields {
    /// The planet F4 is set up for. None while it shows the twist of pulsars.
    pub on: Option<usize>,
    guess_gauss: Option<f32>,
    /// Planets whose field is measured, and those that gave no answer.
    pub measured: Vec<String>,
    pub silent: Vec<String>,
    /// Sum and number of readings in each cell of the picture, row by row from the bottom.
    #[serde(skip)]
    sums: Vec<(f32, u32)>,
    /// Handedness where the receiver is tuned now, smoothed. Right is positive.
    #[serde(skip)]
    hand: f32,
}

#[derive(Debug, PartialEq)]
pub enum Verdict {
    NeedMore,
    TooStrong,
    TooWeak,
    /// A number was given, and there was nothing to base it on.
    NothingThere,
    /// "Can't tell", with a planet to be heard.
    SomethingThere,
    Right,
}

impl Shields {
    pub fn answered(&self) -> usize {
        self.measured.len() + self.silent.len()
    }

    pub fn has(&self, planet: &str) -> bool {
        self.measured.iter().chain(&self.silent).any(|n| n == planet)
    }

    fn world(&self) -> Option<&'static World> {
        self.on.and_then(|k| WORLDS.get(k))
    }

    fn choose(&mut self, world: usize) {
        self.on = Some(world);
        self.guess_gauss = None;
        self.sums.clear();
        self.hand = 0.0;
    }

    /// Takes one reading in every row within reach. `noise` gives each its random error.
    fn observe(&mut self, t_sec: f64, dt: f32, tuned_mhz: f32, mut noise: impl FnMut() -> f32) {
        let Some(w) = self.world() else { return };
        let phase = phase_at(t_sec, ORBIT_SEC);
        let heard = |mhz: f32| w.field.map_or(0.0, |(gauss, hand)| 0.6 * hand * beam(gauss * MHZ_PER_GAUSS, phase, mhz));
        self.sums.resize(ROWS * COLS, (0.0, 0));
        let col = ((phase * COLS as f32) as usize).min(COLS - 1);
        for row in 0..ROWS {
            let mhz = (row as f32 + 0.5) / ROWS as f32 * TOP_MHZ;
            if (mhz - tuned_mhz).abs() <= REACH_MHZ {
                let cell = &mut self.sums[row * COLS + col];
                cell.0 += heard(mhz) + noise();
                cell.1 += 1;
            }
        }
        // The meter takes everything within reach together, so it is steadier than one row.
        self.hand += (heard(tuned_mhz) + 0.35 * noise() - self.hand) * (dt / 0.7).clamp(0.0, 1.0);
    }

    fn filled(&self) -> f32 {
        self.sums.iter().filter(|(_, n)| *n > 0).count() as f32 / (ROWS * COLS) as f32
    }

    /// Mean of a cell, held back while there are few readings in it.
    fn cell(&self, row: usize, col: usize) -> Option<f32> {
        self.sums.get(row * COLS + col).filter(|(_, n)| *n > 0).map(|(sum, n)| sum / (*n as f32 + 4.0))
    }

    /// The whole picture as one line: how one-sided the waves are at each frequency.
    pub fn by_frequency(&self) -> Vec<f32> {
        (0..ROWS).map(|r| (0..COLS).filter_map(|c| self.cell(r, c)).sum::<f32>() / COLS as f32).collect()
    }

    /// What to make of an answer. None stands for "can't tell".
    fn judge(&self, gauss: Option<f32>) -> Verdict {
        let Some(w) = self.world() else { return Verdict::NeedMore };
        if self.filled() < ENOUGH {
            return Verdict::NeedMore;
        }
        match (w.field, gauss) {
            (None, None) => Verdict::Right,
            (None, Some(_)) => Verdict::NothingThere,
            (Some(_), None) => Verdict::SomethingThere,
            (Some((real, _)), Some(g)) if g > real * (1.0 + TOLERANCE) => Verdict::TooStrong,
            (Some((real, _)), Some(g)) if g < real * (1.0 - TOLERANCE) => Verdict::TooWeak,
            _ => Verdict::Right,
        }
    }
}

impl LunarTerminalApp {
    fn is_measured(&self, planet: &str) -> bool {
        self.progress.planets.iter().any(|n| n == planet)
    }

    /// There is a planet of known size that hasn't been listened to.
    pub(crate) fn world_to_hear(&self) -> Option<&'static World> {
        WORLDS.iter().find(|w| self.is_measured(w.planet) && !self.progress.shields.has(w.planet))
    }

    fn hears_world(&self) -> bool {
        self.progress.shields.world().is_some_and(|w| self.inst.angular_separation(w.ra_deg, w.dec_deg) < 4.0)
            && self.inst.high_voltage_enabled
            && self.inst.cryo_temp_k < 10.0
    }

    pub(crate) fn update_shields(&mut self, t_sec: f64, dt: f32) {
        if dt > 0.0 && self.hears_world() {
            let error = Normal::new(0.0, NOISE).unwrap();
            let rng = &mut self.rng;
            self.progress.shields.observe(t_sec, dt, self.inst.bfo_freq_mhz, || error.sample(rng));
        }
    }

    /// LISTEN with the name of a planet.
    pub(crate) fn listen_to_world(&mut self, name: &str) {
        let name = name.trim().to_uppercase();
        let found = WORLDS.iter().zip(STARS).position(|(w, s)| w.planet.to_uppercase() == name || s.name.to_uppercase() == name);
        let Some(k) = found else {
            self.push_log(&format!("ERR: NO PLANET '{name}'. TRY 'LISTEN TRAPPIST-1 E'"));
            return;
        };
        let w = &WORLDS[k];
        if !self.is_measured(w.planet) {
            self.push_log(&format!("PLANETS: MEASURE THE SIZE OF {} ON F3 FIRST", w.planet));
            return;
        }
        if self.progress.shields.on != Some(k) {
            self.progress.shields.choose(k);
        }
        self.progress.survey = None;
        self.refresh_sources();
        self.inst.libration_comp_enabled = true;
        self.inst.target_ra = w.ra_deg;
        self.inst.target_dec = w.dec_deg;
        self.inst.bfo_freq_mhz = REACH_MHZ;
        self.fold.reset();
        self.switch_mode(InstrumentMode::PolarizationScope);
        self.push_log(&format!("POLAR: TURNING TO {}. TUNE UPWARD SLOWLY, AN ORBIT AT A TIME", w.planet));
    }

    /// FIELD with a number, or without one that can be given.
    pub(crate) fn field_command(&mut self, word: &str) {
        let gauss = match (word.to_uppercase().as_str(), word.parse::<f32>()) {
            ("UNKNOWN", _) => None,
            (_, Ok(g)) if g.is_finite() && g > 0.0 => Some(g),
            _ => return self.push_log("ERR: USE FIELD <GAUSS>, OR FIELD UNKNOWN IF NOBODY COULD TELL"),
        };
        let Some(w) = self.progress.shields.world() else {
            self.push_log("POLAR: LISTEN TO A PLANET FIRST. F3 MEASURES THEM, AND 'LISTEN' WITH A NAME TURNS THE ARRAY");
            return;
        };
        if self.progress.shields.has(w.planet) {
            self.push_log(&format!("POLAR: {} IS ALREADY IN THE LOG", w.planet));
            return;
        }
        match self.progress.shields.judge(gauss) {
            Verdict::NeedMore => self.push_log("POLAR: TOO MUCH OF THE PICTURE IS STILL EMPTY. LISTEN HIGHER AND LOWER, AN ORBIT AT EACH"),
            Verdict::TooStrong => self.push_log("POLAR: A FIELD THAT STRONG WOULD SING HIGHER THAN THIS. LOOK AT WHERE IT STOPS"),
            Verdict::TooWeak => self.push_log("POLAR: IT SINGS HIGHER THAN A FIELD THAT WEAK COULD. LOOK AT WHERE IT STOPS"),
            Verdict::NothingThere => self.push_log("POLAR: A NUMBER NEEDS AN EDGE TO COME FROM. WHERE IS IT?"),
            Verdict::SomethingThere => self.push_log("POLAR: SOMETHING THERE LEANS TO ONE SIDE, ONCE EVERY ORBIT. IT CAN BE TOLD"),
            Verdict::Right => {
                self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
                if let Some(g) = gauss {
                    self.progress.known.note(format!("field {}", w.planet), g);
                }
                let s = &mut self.progress.shields;
                let (title, body) = if let Some((real, hand)) = w.field {
                    s.measured.push(w.planet.into());
                    let side = if hand > 0.0 { "RIGHT" } else { "LEFT" };
                    self.push_log(&format!("POLAR: {} HAS A FIELD OF {real:.1} GAUSS. ITS WAVES TURN {side}", w.planet));
                    (format!("{real:.1} gauss"), "A field needs something inside that carries a current and keeps moving. That is what the number says. It doesn't say that the air is safe: people used to think so, and now they aren't sure.")
                } else {
                    s.silent.push(w.planet.into());
                    self.push_log(&format!("POLAR: {}. NOTHING HEARD, AND NOTHING PROVED", w.planet));
                    ("Can't tell".into(), "You write CAN'T TELL, which is an answer. NO FIELD would have been a guess.")
                };
                self.card = Some(Card::new(w.planet, &title, &[w.story, body], "CARRY ON"));
            }
        }
    }

    /// F4 while it listens to a planet.
    pub(crate) fn draw_shields(&mut self, ui: &mut egui::Ui) {
        let Some(w) = self.progress.shields.world() else { return };
        let (main, mut side) = split(ui, 330.0);
        let mut left = ui.new_child(egui::UiBuilder::new().max_rect(main));
        left.label(mono(format!("WHICH WAY THE WAVES OF {} TURN: ORBITS LAID ON TOP OF EACH OTHER", w.planet.to_uppercase()), 11.5, TEXT));
        let (rect, response) = left.allocate_exact_size(left.available_size(), egui::Sense::hover());
        self.draw_song(&left.painter_at(rect), rect, response.hover_pos());

        let hears = self.hears_world();
        let done = self.progress.shields.has(w.planet);
        let ready = !done && self.progress.shields.filled() >= ENOUGH;
        egui::ScrollArea::vertical().auto_shrink(false).show(&mut side, |ui| {
            ui.label(mono(format!("WORLDS LISTENED TO  {}/{}", self.progress.shields.answered(), WORLDS.len()), 11.0, AMBER));
            ui.horizontal_wrapped(|ui| {
                for (k, other) in WORLDS.iter().enumerate() {
                    if !self.is_measured(other.planet) {
                        continue;
                    }
                    let text = mono(other.planet, 11.0, if self.progress.shields.has(other.planet) { GREEN } else { TEXT });
                    if ui.selectable_label(self.progress.shields.on == Some(k), text).clicked() && self.progress.shields.on != Some(k) {
                        self.execute_command(&format!("LISTEN {}", other.planet));
                    }
                }
            });
            ui.add_space(4.0);
            ui.label(prose("The hiss of the sky turns no way in particular. A planet with a magnetic field turns the waves one way, and only up to a certain frequency.", 14.0, TEXT));
            if big_button(ui, if hears { "ON TARGET" } else { "1. AIM THE ARRAY" }, !hears) {
                self.execute_command(&format!("LISTEN {}", w.planet));
            }
            ui.add_space(4.0);
            ui.label(mono("2. TUNE", 11.0, DIM));
            ui.spacing_mut().slider_width = 190.0;
            ui.add(egui::Slider::new(&mut self.inst.bfo_freq_mhz, 0.5..=TOP_MHZ).clamping(egui::SliderClamping::Never).suffix(" MHz").fixed_decimals(2));
            ui.label(mono(format!("{:.0}% OF THE PICTURE FILLED IN", self.progress.shields.filled() * 100.0), 11.0, BLUE));
            ui.add_space(4.0);
            ui.label(mono("3. HOW STRONG IS THE FIELD?", 11.0, DIM));
            ui.label(prose("Find the highest frequency it reaches, in MHz, and divide by 2.8. That is the field in gauss.", 14.0, TEXT));
            let mut gauss = self.progress.shields.guess_gauss.unwrap_or(0.1);
            if ui.add(egui::Slider::new(&mut gauss, 0.1..=3.0).suffix(" gauss").fixed_decimals(2)).changed() {
                self.progress.shields.guess_gauss = Some(gauss);
            }
            if big_button(ui, "RECORD THIS FIELD", ready && self.progress.shields.guess_gauss.is_some()) {
                self.execute_command(&format!("FIELD {gauss:.2}"));
            }
            if big_button(ui, "CAN'T TELL", ready) {
                self.execute_command("FIELD UNKNOWN");
            }
            if done {
                ui.add_space(4.0);
                ui.label(prose(w.planet, 21.0, TEXT));
                let line = w.field.map_or("NOTHING HEARD, NOTHING PROVED".into(), |(g, _)| format!("{g:.1} GAUSS"));
                ui.label(mono(line, 10.5, GREEN));
                ui.label(prose(w.story, 14.5, TEXT));
            }
            ui.add_space(8.0);
            if ui.button(mono("BACK TO THE PULSARS' TWIST", 11.0, TEXT)).clicked() {
                self.progress.shields.on = None;
            }
        });
    }

    /// The picture of the planet's song, and the left-or-right meter under it.
    fn draw_song(&self, p: &egui::Painter, rect: Rect, pointer: Option<Pos2>) {
        let s = &self.progress.shields;
        let g = Graph {
            r: Rect::from_min_max(rect.min + Vec2::new(46.0, 18.0), rect.max - Vec2::new(12.0, 106.0)),
            x: (0.0, 1.0),
            y: (0.0, TOP_MHZ),
        };
        small(p, rect.left_top(), Align2::LEFT_TOP, "MHz", DIM);
        small(p, Pos2::new(g.r.right(), rect.top()), Align2::RIGHT_TOP, "BRIGHT: ALL TURNING THE SAME WAY", DIM);
        p.rect_filled(g.r, 0.0, WELL);
        let cell = Vec2::new(g.r.width() / COLS as f32, g.r.height() / ROWS as f32);
        for row in 0..ROWS {
            for col in 0..COLS {
                let Some(v) = s.cell(row, col) else { continue };
                let at = Pos2::new(g.r.left() + col as f32 * cell.x, g.r.bottom() - (row + 1) as f32 * cell.y);
                p.rect_filled(Rect::from_min_size(at, cell).expand(0.3).intersect(g.r), 0.0, heat(0.12 + v.abs() * 1.1));
            }
        }
        g.rule_x(p, 0.1, 5);
        g.rule_y(p, 1.0);
        small(p, g.r.center_bottom() + Vec2::new(0.0, 22.0), Align2::CENTER_TOP, "PART OF ONE ORBIT", DIM);

        // Where it is listening: a stretch of the band, at this point in the orbit
        let tuned = self.inst.bfo_freq_mhz;
        let hears = self.hears_world();
        let ink = if hears { AMBER } else { DIM };
        let x = g.at(phase_at(self.truth.mission_time_sec, ORBIT_SEC), 0.0).x;
        let (low, high) = ((tuned - REACH_MHZ).max(0.0), (tuned + REACH_MHZ).min(TOP_MHZ));
        if low < high {
            p.vline(x, g.at(0.0, high).y..=g.at(0.0, low).y, Stroke::new(2.0, ink));
        }
        if tuned <= TOP_MHZ {
            let y = g.at(0.0, tuned).y;
            p.extend(egui::Shape::dashed_line(&[Pos2::new(g.r.left(), y), Pos2::new(g.r.right(), y)], Stroke::new(1.0, ink), 5.0, 5.0));
        }
        let note = if !hears { "THE ARRAY ISN'T ON IT, OR CAN'T HEAR" } else if tuned > TOP_MHZ + REACH_MHZ { "TUNED ABOVE THIS PICTURE" } else { "" };
        p.text(g.r.center_top() + Vec2::new(0.0, 10.0), Align2::CENTER_TOP, note, FontId::monospace(12.0), AMBER);
        if let Some(pos) = pointer.filter(|pos| g.r.contains(*pos)) {
            p.hline(g.r.x_range(), pos.y, Stroke::new(1.0, AMBER.gamma_multiply(0.6)));
            let mhz = (g.r.bottom() - pos.y) / g.r.height() * TOP_MHZ;
            p.text(Pos2::new(g.r.right() - 8.0, pos.y - 3.0), Align2::RIGHT_BOTTOM, format!("{mhz:.2} MHz"), FontId::monospace(11.0), AMBER);
        }

        // Left or right, now
        let r = Rect::from_min_max(Pos2::new(g.r.left(), rect.bottom() - 46.0), Pos2::new(g.r.right(), rect.bottom() - 28.0));
        small(p, r.left_top() - Vec2::new(0.0, 4.0), Align2::LEFT_BOTTOM, "LEFT-HANDED", TEXT);
        small(p, r.center_top() - Vec2::new(0.0, 4.0), Align2::CENTER_BOTTOM, format!("WHERE IT IS TUNED, {tuned:.2} MHz"), DIM);
        small(p, r.right_top() - Vec2::new(0.0, 4.0), Align2::RIGHT_BOTTOM, "RIGHT-HANDED", TEXT);
        p.rect_filled(r, 0.0, WELL);
        for k in -10i32..=10 {
            let x = r.center().x + k as f32 / 10.0 * r.width() / 2.0;
            let long = k % 5 == 0;
            p.vline(x, r.bottom()..=r.bottom() + if long { 7.0 } else { 4.0 }, Stroke::new(1.0, EDGE));
            if long {
                small(p, Pos2::new(x.clamp(r.left() + 14.0, r.right() - 14.0), r.bottom() + 9.0), Align2::CENTER_TOP, format!("{}%", (k * 10).abs()), TEXT);
            }
        }
        if hears {
            let x = r.center().x + s.hand.clamp(-1.0, 1.0) * r.width() / 2.0;
            let color: Color32 = GREEN;
            p.rect_filled(Rect::from_two_pos(Pos2::new(r.center().x, r.top() + 4.0), Pos2::new(x, r.bottom() - 4.0)), 0.0, color.gamma_multiply(0.55));
            p.vline(x, r.y_range(), Stroke::new(2.0, color));
        }
        p.rect_stroke(r, 0.0, Stroke::new(1.0, EDGE));
        p.vline(r.center().x, r.y_range(), Stroke::new(1.0, DIM));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};

    /// One orbit at each of four places in the band, as a patient player would do it.
    fn listened(world: usize) -> Shields {
        let mut s = Shields::default();
        s.choose(world);
        let mut rng = StdRng::seed_from_u64(world as u64);
        let error = Normal::new(0.0, NOISE).unwrap();
        for k in 0..(80 * 30) {
            let t = 1_797_148_687.8 + k as f64 / 30.0;
            s.observe(t, 1.0 / 30.0, 1.0 + 2.0 * (k / 600) as f32, || error.sample(&mut rng));
        }
        s
    }

    #[test]
    fn worlds_are_the_planets_of_f3() {
        for (w, s) in WORLDS.iter().zip(STARS) {
            assert_eq!(w.planet, s.planet);
            if let Some((gauss, hand)) = w.field {
                assert!(gauss * MHZ_PER_GAUSS < TOP_MHZ - 0.5 && hand.abs() == 1.0);
            }
        }
        assert_eq!(WORLDS.len(), STARS.len());
    }

    #[test]
    fn the_edge_in_the_picture_gives_the_field() {
        for (k, w) in WORLDS.iter().enumerate() {
            let s = listened(k);
            assert!(s.filled() > 0.95, "{}", s.filled());
            // What the eye does: the highest row that stands out, in the part of the orbit where any do
            let row_level = |r: usize| (18..24).filter_map(|c| s.cell(r, c)).sum::<f32>().abs() / 6.0;
            let top = (0..ROWS).rev().find(|r| row_level(*r) > 0.28);
            let read = top.map(|r| (r + 1) as f32 / ROWS as f32 * TOP_MHZ / MHZ_PER_GAUSS);
            assert_eq!(read.is_some(), w.field.is_some(), "{}", w.planet);
            assert_eq!(s.judge(read), Verdict::Right, "{} read as {read:?}", w.planet);
        }
    }

    #[test]
    fn wrong_answers_are_told_apart() {
        let (loud, quiet) = (listened(1), listened(0));
        assert_eq!(loud.judge(Some(6.16)), Verdict::TooStrong);
        assert_eq!(loud.judge(Some(1.0)), Verdict::TooWeak);
        assert_eq!(loud.judge(None), Verdict::SomethingThere);
        assert_eq!(quiet.judge(Some(2.0)), Verdict::NothingThere);
        let mut early = Shields::default();
        early.choose(0);
        assert_eq!(early.judge(None), Verdict::NeedMore);
    }
}
