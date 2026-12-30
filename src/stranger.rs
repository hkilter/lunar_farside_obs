//! The Earth as a stranger would find it: its radio, taped each time it shows over the rim, and folded
//! like a pulsar's. The land stands still at one period and the broadcasts at another.
//!
//! Both periods are real. The Moon goes round the way the Earth turns, so the same land faces it again
//! only after 24 hours and 50 minutes. People go by the Sun, so their broadcasts repeat after 24 hours.
//! The Earth shows once in 400 seconds of play, which stands for 59 days. In that time the land comes
//! round 57 times and the Sun 59 times, so every showing begins with the same view.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::faces::{small, Graph};
use crate::screens::{big_button, split};
use crate::story::Card;
use crate::theme::*;
use crate::types::InstrumentMode;
use crate::weather::{leak, LEAK_EVERY_SEC, LEAK_LASTS_SEC};
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Stroke, Vec2};
use rand_distr::{Distribution, Normal};
use serde::{Deserialize, Serialize};

/// How often broadcasts repeat, and how often the same land comes round, in hours.
const SUN_HOURS: f32 = 24.0;
pub const LAND_HOURS: f32 = 24.0 * 59.0 / 57.0;
const HOURS_PER_SEC: f64 = 59.0 * 24.0 / LEAK_EVERY_SEC;
/// Readings on the tape for each second of play.
const PER_SEC: f64 = 12.0;
const SLOTS: usize = (LEAK_LASTS_SEC * PER_SEC) as usize;
const SLOT_HOURS: f32 = (HOURS_PER_SEC / PER_SEC) as f32;
/// How many showings the tape keeps.
const KEPT: usize = 3;
/// Readings needed before an answer counts: more than one showing has.
const ENOUGH: usize = SLOTS * 3 / 2;
/// How close a period must be, in hours. The two are 0.84 apart.
const TOLERANCE: f32 = 0.2;
const NOISE: f32 = 0.45;
const TRIALS: std::ops::RangeInclusive<f32> = 18.0..=30.0;
const FIRST_TRIAL: f32 = 20.0;
const BINS: usize = 60;

/// Hours into a turn when each stretch of crowded land is under the edge that shows, and how loud it
/// is: Europe and Africa, the Americas, Asia and Australia. The turn begins over the Indian Ocean.
const LANDS: [(f32, f32, f32); 3] = [(0.7, 4.8, 0.85), (6.9, 12.2, 0.8), (18.6, 24.1, 1.0)];
/// The Pacific, between the last two.
const GAP: (f32, f32) = (12.2, 18.6);
/// When in a day of 24 hours the great broadcasts come on. Shortwave goes round the world by bouncing,
/// so they are heard whichever land is facing.
const CALLS: [f32; 4] = [5.5, 13.5, 14.5, 21.5];
const CALL_LASTS: f32 = 0.55;

/// The Earth's radio so many hours after it began to show, without noise.
fn loudness(hours: f32) -> f32 {
    let turn = hours.rem_euclid(LAND_HOURS);
    let day = hours.rem_euclid(SUN_HOURS);
    let land = LANDS.iter().map(|(from, to, loud)| loud * ((turn - from).min(to - turn) / 0.3).clamp(0.0, 1.0)).sum::<f32>();
    let call = CALLS.iter().any(|at| (0.0..CALL_LASTS).contains(&(day - at)));
    land + if call { 1.5 } else { 0.0 }
}

/// One showing.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Showing {
    /// Which one it is, counted from the start of the game.
    number: u64,
    /// Hundredths. None where the masts were deaf.
    tape: Vec<Option<i16>>,
}

/// What the player makes of the last line of the report.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Home {
    Yes,
    CantTell,
    Knock,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stranger {
    showings: Vec<Showing>,
    /// The length of the turn, the longest silence, and the hours that are kept.
    pub land: bool,
    pub gap: bool,
    pub hours: bool,
    pub answer: Option<Home>,
    trial: Option<f32>,
    /// F1 is showing the tape instead of the sky.
    #[serde(skip)]
    pub open: bool,
}

#[derive(Debug, PartialEq)]
enum Verdict {
    NeedMore,
    Land,
    Hours,
    Neither,
}

impl Stranger {
    pub fn found(&self) -> usize {
        [self.land, self.gap, self.hours].into_iter().filter(|b| *b).count()
    }

    fn trial(&self) -> f32 {
        self.trial.unwrap_or(FIRST_TRIAL)
    }

    fn heard(&self) -> usize {
        self.showings.iter().map(|s| s.tape.iter().flatten().count()).sum()
    }

    fn enough(&self) -> bool {
        self.heard() >= ENOUGH
    }

    /// On tape and not yet filed.
    pub fn is_waiting(&self) -> bool {
        self.has_tape() && self.answer.is_none()
    }

    pub fn has_tape(&self) -> bool {
        !self.showings.is_empty()
    }

    /// Fills the tape up to this moment. `noise` gives each reading its random error.
    fn record(&mut self, played_sec: f64, hears: bool, mut noise: impl FnMut() -> f32) {
        let number = (played_sec / LEAK_EVERY_SEC) as u64;
        let into = played_sec.rem_euclid(LEAK_EVERY_SEC) - (LEAK_EVERY_SEC - LEAK_LASTS_SEC);
        if into <= 0.0 || self.answer.is_some() {
            return;
        }
        if self.showings.last().map(|s| s.number) != Some(number) {
            if !hears {
                return;
            }
            self.showings.push(Showing { number, tape: Vec::new() });
            if self.showings.len() > KEPT {
                self.showings.remove(0);
            }
        }
        let tape = &mut self.showings.last_mut().unwrap().tape;
        let now = ((into * PER_SEC) as usize).min(SLOTS);
        // More than a moment ago, nobody was listening.
        while tape.len() + PER_SEC as usize <= now {
            tape.push(None);
        }
        while tape.len() < now {
            let slot = tape.len();
            let at = number as f64 * LEAK_EVERY_SEC + LEAK_EVERY_SEC - LEAK_LASTS_SEC + (slot as f64 + 0.5) / PER_SEC;
            let v = leak(at) * loudness((slot as f32 + 0.5) * SLOT_HOURS) + noise();
            tape.push(hears.then_some((v * 100.0) as i16));
        }
    }

    /// Every reading as the showing it is from, the hours since that began, and how loud it is.
    fn readings(&self) -> impl Iterator<Item = (usize, f32, f32)> + '_ {
        self.showings.iter().enumerate().flat_map(|(n, s)| {
            s.tape.iter().enumerate().filter_map(move |(k, v)| v.map(|v| (n, (k as f32 + 0.5) * SLOT_HOURS, v as f32 / 100.0)))
        })
    }

    /// All the turns together, folded at a period in hours.
    fn folded(&self, period: f32) -> Vec<f32> {
        let mut sums = [(0.0, 0u32); BINS];
        for (_, t, v) in self.readings() {
            let bin = &mut sums[((t / period).fract() * BINS as f32) as usize % BINS];
            *bin = (bin.0 + v, bin.1 + 1);
        }
        sums.iter().map(|(sum, n)| sum / (*n).max(1) as f32).collect()
    }

    pub fn profile(&self) -> Vec<f32> {
        self.folded(self.trial())
    }

    fn judge(&self, period: f32) -> Verdict {
        if !self.enough() {
            Verdict::NeedMore
        } else if (period - LAND_HOURS).abs() <= TOLERANCE {
            Verdict::Land
        } else if (period - SUN_HOURS).abs() <= TOLERANCE {
            Verdict::Hours
        } else {
            Verdict::Neither
        }
    }
}

fn answer_card(home: Home) -> Card {
    let (title, line) = match home {
        Home::Yes => ("Yes", "You write YES. It is the only line in the report that you didn't measure, and the only one you are sure of."),
        Home::CantTell => ("Can't tell", "You write CAN'T TELL. A stranger would have to. A clock on an empty wall keeps hours too."),
        Home::Knock => ("Knock and see", "You write KNOCK AND SEE. It isn't a measurement. But there is only so much you can learn about a house by standing outside it."),
    };
    Card::new(
        "IS ANYBODY HOME?",
        title,
        &[line, "You file it under N, for neighbours. Anybody who listened from out here, for long enough, would have this same page."],
        "FILE IT",
    )
}

impl LunarTerminalApp {
    pub(crate) fn update_stranger(&mut self) {
        if self.earth_leak() <= 0.0 {
            return;
        }
        let hears = self.inst.high_voltage_enabled && !self.progress.ninth.is_silent();
        let error = Normal::new(0.0, NOISE).unwrap();
        let rng = &mut self.rng;
        self.progress.stranger.record(self.progress.played_sec, hears, || error.sample(rng));
    }

    /// The Earth has just gone below the rim again.
    pub(crate) fn tape_is_in(&mut self) {
        let s = &self.progress.stranger;
        if s.is_waiting() {
            self.push_log(if s.enough() {
                "RECORDER: THE EARTH IS ON TAPE, ENOUGH OF IT TO MEASURE. 'EARTH' SHOWS IT"
            } else {
                "RECORDER: THE EARTH IS ON TAPE. 'EARTH' SHOWS IT. ONE MORE SHOWING AND IT CAN BE MEASURED"
            });
        }
    }

    /// A frozen burst needs the whole of F1, so it comes before the tape.
    pub(crate) fn shows_earth_tape(&self) -> bool {
        self.inst.mode == InstrumentMode::VlfRadioArray && self.progress.stranger.open && self.progress.bursts.held.is_none()
    }

    /// Whether there is something left to find on a tape that is long enough.
    pub(crate) fn earth_can_be_read(&self) -> bool {
        self.progress.stranger.enough() && self.progress.stranger.answer.is_none()
    }

    /// EARTH, alone or with an answer.
    pub(crate) fn earth_command(&mut self, args: &[&str]) {
        const USAGE: &str = "ERR: USE EARTH, EARTH FOLD <HOURS>, EARTH GAP <HOURS> OR EARTH ANSWER <YES|UNKNOWN|KNOCK>";
        if !self.progress.stranger.has_tape() {
            self.push_log("EARTH: NOTHING ON TAPE YET. FROM CHAPTER 4 IT SHOWS OVER THE RIM NOW AND THEN, AND THE RECORDER STARTS BY ITSELF");
            return;
        }
        let word = args.first().map(|w| w.to_uppercase());
        let number = args.get(1).and_then(|w| w.parse::<f32>().ok()).filter(|v| v.is_finite() && *v > 0.0);
        let known = match (word.as_deref(), number) {
            (None, _) => true,
            (Some("FOLD"), Some(hours)) => {
                self.record_period(hours);
                true
            }
            (Some("GAP"), Some(hours)) => {
                self.record_gap(hours);
                true
            }
            (Some("ANSWER"), _) => match args.get(1).map(|w| w.to_uppercase()).as_deref() {
                Some("YES") => self.answer_report(Home::Yes),
                Some("UNKNOWN") => self.answer_report(Home::CantTell),
                Some("KNOCK") => self.answer_report(Home::Knock),
                _ => false,
            },
            _ => false,
        };
        if !known {
            self.push_log(USAGE);
            return;
        }
        self.switch_mode(InstrumentMode::VlfRadioArray);
        self.progress.shock.open = false;
        self.progress.stranger.open = true;
    }

    fn record_period(&mut self, hours: f32) {
        self.progress.stranger.trial = Some(hours.clamp(*TRIALS.start(), *TRIALS.end()));
        let s = &mut self.progress.stranger;
        let (title, body): (&str, [&str; 2]) = match s.judge(hours) {
            Verdict::NeedMore => return self.push_log("EARTH: TOO FEW TURNS ON TAPE TO BE SURE. WAIT UNTIL IT HAS SHOWN ONCE MORE"),
            Verdict::Neither => return self.push_log("EARTH: NOTHING STANDS STRAIGHT AT THAT. LOOK AT WHICH WAY THE COLUMNS LEAN"),
            Verdict::Land if s.land => return self.push_log("EARTH: THE WIDE COLUMNS ARE IN THE REPORT ALREADY. THE THIN BRIGHT MARKS STILL LEAN"),
            Verdict::Hours if s.hours => return self.push_log("EARTH: THE THIN MARKS ARE IN THE REPORT ALREADY. IT IS THE WIDE COLUMNS THAT LEAN NOW"),
            Verdict::Land => {
                s.land = true;
                self.progress.known.note("earth land", hours);
                ("24 hours, 50 minutes", [
                    "The wide columns are the land. A strip of it shows along the rim, and it is as loud as it is crowded. When they stand straight, you have the time it takes the same land to come round again.",
                    "You know the place, so you had expected 24. But the Moon goes round the way the Earth turns. By the time the land is back you have moved on, and it needs fifty minutes more to catch you up. The tides are late by as much, every day, for the same reason.",
                ])
            }
            Verdict::Hours => {
                s.hours = true;
                self.progress.known.note("earth hours", hours);
                ("24 hours", [
                    "The thin marks don't come round with the land. They keep a day of their own, fifty minutes shorter, and that is the day the Sun makes down there.",
                    "They come on at the same hours every time, and those are whole hours apart. Wind doesn't do that, and neither does rock. Something on that world looks at the light and says: now.",
                ])
            }
        };
        self.push_log(&format!("EARTH: {} EVERY {}", if title == "24 hours" { "THE THIN MARKS COME" } else { "THE LAND COMES ROUND" }, title.to_uppercase()));
        self.earth_found(title, &body);
    }

    fn record_gap(&mut self, hours: f32) {
        let s = &mut self.progress.stranger;
        if s.gap {
            return self.push_log("EARTH: THE LONG SILENCE IS IN THE REPORT ALREADY");
        }
        if !s.land || (s.trial() - LAND_HOURS).abs() > TOLERANCE {
            return self.push_log("EARTH: MAKE THE WIDE COLUMNS STAND STRAIGHT FIRST, OR THE SILENCE HAS NO PLACE");
        }
        if !(GAP.0 + 0.8..=GAP.1 - 0.8).contains(&hours) {
            let loud = LANDS.iter().any(|(from, to, _)| (*from..=*to).contains(&hours));
            return self.push_log(if loud {
                "EARTH: THAT IS ONE OF THE LOUD PARTS. LOOK FOR WHERE THERE IS NOBODY"
            } else {
                "EARTH: IT IS QUIET THERE, BUT NOT FOR LONG. FIND THE MIDDLE OF THE WIDEST SILENCE"
            });
        }
        s.gap = true;
        self.push_log("EARTH: ONE SILENCE LASTS MORE THAN SIX HOURS, A QUARTER OF A TURN");
        self.earth_found("A quarter of a turn", &[
            "Three crowds, and between two of them a silence more than six hours wide. A stranger would guess at water, and be right. You know its name. You flew over it once and slept through most of it.",
            "It is the one part of the Earth that sounds the way it does here.",
        ]);
    }

    fn earth_found(&mut self, title: &str, body: &[&str]) {
        self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
        let mut card = Card::new("REPORT ON A NEIGHBOUR", title, body, "CARRY ON");
        if self.progress.stranger.found() == 3 {
            card.body.push("That is all three. The report has one line left to fill in.".into());
        }
        self.card = Some(card);
    }

    /// True, because the answer was understood, whether or not it is time for it.
    fn answer_report(&mut self, home: Home) -> bool {
        let s = &mut self.progress.stranger;
        if s.answer.is_some() {
            self.push_log("EARTH: THE REPORT IS FILED");
        } else if s.found() < 3 {
            self.push_log("EARTH: THE LAST LINE COMES LAST. THE REPORT NEEDS THE LAND, THE SILENCE AND THE HOURS FIRST");
        } else {
            s.answer = Some(home);
            self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
            self.push_log("EARTH: REPORT ON A NEIGHBOUR, FILED");
            self.card = Some(answer_card(home));
        }
        true
    }

    /// The way in from F1, above the sky.
    pub(crate) fn draw_earth_shelf(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(mono(format!("EARTH ON TAPE  {}/3 MEASURED", self.progress.stranger.found()), 11.0, AMBER));
            if ui.small_button(mono("OPEN THE TAPE", 10.5, TEXT)).clicked() {
                self.execute_command("EARTH");
            }
        });
    }

    /// F1 while it shows the tape.
    pub(crate) fn draw_stranger(&mut self, ui: &mut egui::Ui) {
        let (main, mut side) = split(ui, 330.0);
        let mut left = ui.new_child(egui::UiBuilder::new().max_rect(main));
        left.label(mono("THE EARTH'S RADIO, CUT INTO TURNS AND LAID ONE UNDER ANOTHER", 11.5, TEXT));
        let asks_gap = self.progress.stranger.land && !self.progress.stranger.gap;
        let (rect, response) = left.allocate_exact_size(left.available_size(), if asks_gap { egui::Sense::click() } else { egui::Sense::hover() });
        let g = self.draw_earth_tape(&left.painter_at(rect), rect, response.hover_pos());
        if let Some(pos) = response.interact_pointer_pos().filter(|pos| response.clicked() && g.r.x_range().contains(pos.x)) {
            let hours = (pos.x - g.r.left()) / g.r.width() * g.x.1;
            self.execute_command(&format!("EARTH GAP {hours:.1}"));
        }

        egui::ScrollArea::vertical().auto_shrink(false).show(&mut side, |ui| {
            let s = &self.progress.stranger;
            let (land, gap, hours, enough, answer) = (s.land, s.gap, s.hours, s.enough(), s.answer);
            ui.label(mono("REPORT ON A NEIGHBOUR", 11.0, AMBER));
            for (name, done, text) in [
                ("THE LAND COMES ROUND IN", land, "24 h 50 min"),
                ("LONGEST SILENCE", gap, "6 h, A QUARTER TURN"),
                ("SOMETHING KEEPS HOURS OF", hours, "24 h"),
            ] {
                ui.label(mono(format!("{name}  {}", if done { text } else { "?" }), 11.0, if done { GREEN } else { TEXT }));
            }
            ui.add_space(6.0);
            if let Some(home) = answer {
                let said = match home {
                    Home::Yes => "YES",
                    Home::CantTell => "CAN'T TELL",
                    Home::Knock => "KNOCK AND SEE",
                };
                ui.label(mono(format!("IS ANYBODY HOME?  {said}"), 11.0, GREEN));
            } else if land && gap && hours {
                ui.label(prose("One line left.", 14.0, TEXT));
                ui.label(prose("Is anybody home?", 21.0, TEXT));
                for (text, word) in [("YES", "YES"), ("CAN'T TELL", "UNKNOWN"), ("KNOCK AND SEE", "KNOCK")] {
                    if big_button(ui, text, true) {
                        self.execute_command(&format!("EARTH ANSWER {word}"));
                    }
                }
            } else {
                ui.label(prose("Measure it as if you had never heard of the place. Wide columns are crowded land, going by along the rim. Thin bright marks are something else.", 14.0, TEXT));
                if !enough {
                    let wait = crate::weather::leak_in_sec(self.progress.played_sec);
                    let when = if wait > 0.0 { format!("THE EARTH SHOWS AGAIN IN {wait:.0} s") } else { "IT IS BEING TAPED NOW".into() };
                    ui.label(mono(format!("NOT ENOUGH ON TAPE YET. {when}"), 11.0, BLUE));
                }
            }
            ui.add_space(6.0);
            ui.label(mono("LENGTH OF ONE TURN", 11.0, DIM));
            ui.spacing_mut().slider_width = 190.0;
            let mut trial = self.progress.stranger.trial();
            if ui.add(egui::Slider::new(&mut trial, TRIALS).suffix(" h").fixed_decimals(2)).changed() {
                self.progress.stranger.trial = Some(trial);
            }
            if !(land && hours) {
                ui.label(prose(
                    if land || hours { "One kind stands straight, and the other still leans. Find where that one stands." } else { "Slide until something stands straight, from the top of each showing to the bottom." },
                    14.0,
                    TEXT,
                ));
                if big_button(ui, "IT STANDS STRAIGHT", enough) {
                    self.execute_command(&format!("EARTH FOLD {trial:.2}"));
                }
            }
            if asks_gap {
                ui.add_space(4.0);
                ui.label(prose("With the land standing straight, click on the picture in the middle of the widest silence.", 14.0, TEXT));
            }
            ui.add_space(8.0);
            if ui.button(mono("BACK TO THE SKY", 11.0, TEXT)).clicked() {
                self.progress.stranger.open = false;
            }
        });
    }

    /// The showings, one block each, and the sum of all turns under them.
    fn draw_earth_tape(&self, p: &egui::Painter, rect: Rect, pointer: Option<Pos2>) -> Graph {
        let s = &self.progress.stranger;
        let period = s.trial();
        let g = Graph {
            r: Rect::from_min_max(rect.min + Vec2::new(46.0, 18.0), rect.max - Vec2::new(12.0, 42.0)),
            x: (0.0, period),
            y: (0.0, 2.2),
        };
        small(p, Pos2::new(g.r.right(), rect.top()), Align2::RIGHT_TOP, "EACH ROW IS ONE TURN, THE NEXT TURN UNDER IT", DIM);
        let sum = Graph { r: Rect::from_min_max(Pos2::new(g.r.left(), g.r.bottom() - 90.0), g.r.max), x: g.x, y: g.y };
        let blocks = Rect::from_min_max(g.r.min, Pos2::new(g.r.right(), sum.r.top() - 12.0));
        let each = (blocks.height() + 8.0) / KEPT as f32;
        let turns = SLOTS as f32 * SLOT_HOURS / period;
        let row_h = (each - 8.0) / turns;
        for n in 0..KEPT {
            let r = Rect::from_min_size(blocks.min + Vec2::new(0.0, n as f32 * each), Vec2::new(blocks.width(), each - 8.0));
            p.rect_filled(r, 0.0, WELL);
            p.text(Pos2::new(r.left() - 8.0, r.center().y), Align2::RIGHT_CENTER, format!("{}", n + 1), FontId::monospace(13.0), DIM);
            if n >= s.showings.len() && s.answer.is_none() {
                small(p, r.center(), Align2::CENTER_CENTER, "WAITING FOR THE EARTH TO SHOW AGAIN", DIM);
            }
        }
        let slot_w = SLOT_HOURS / period * blocks.width();
        for (n, t, v) in s.readings() {
            let turn = (t / period).floor();
            let x = blocks.left() + (t / period - turn) * blocks.width() - slot_w / 2.0;
            let block = Rect::from_min_size(blocks.min + Vec2::new(0.0, n as f32 * each), Vec2::new(blocks.width(), each - 8.0));
            let at = Pos2::new(x, block.top() + turn * row_h);
            let cell = Rect::from_min_size(at, Vec2::new(slot_w + 0.4, row_h - 1.0)).intersect(block);
            p.rect_filled(cell, 0.0, heat(0.08 + v.max(0.0) * 0.36));
        }

        p.rect_filled(sum.r, 0.0, WELL);
        sum.rule_x(p, 2.0, 4);
        let points: Vec<Pos2> = s.profile().iter().enumerate().map(|(k, v)| sum.at((k as f32 + 0.5) / BINS as f32 * period, *v)).collect();
        p.add(egui::Shape::line(points, Stroke::new(1.5, GREEN)));
        p.rect_stroke(sum.r, 0.0, Stroke::new(1.0, EDGE));
        small(p, sum.r.left_top() + Vec2::new(6.0, 4.0), Align2::LEFT_TOP, "ALL TURNS TOGETHER", DIM);
        small(p, Pos2::new(sum.r.center().x, rect.bottom()), Align2::CENTER_BOTTOM, "HOURS INTO THE TURN", DIM);
        if let Some(pos) = pointer.filter(|pos| g.r.contains(*pos)) {
            p.vline(pos.x, g.r.y_range(), Stroke::new(1.0, AMBER.gamma_multiply(0.6)));
            let hours = (pos.x - g.r.left()) / g.r.width() * period;
            let side = if pos.x > g.r.center().x { (Align2::RIGHT_BOTTOM, -6.0) } else { (Align2::LEFT_BOTTOM, 6.0) };
            p.text(pos + Vec2::new(side.1, -3.0), side.0, format!("{hours:.1} h"), FontId::monospace(11.0), AMBER);
        }
        g
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};

    /// A tape of this many showings.
    fn taped(showings: usize, seed: u64) -> Stranger {
        let mut s = Stranger::default();
        let mut rng = StdRng::seed_from_u64(seed);
        let error = Normal::new(0.0, NOISE).unwrap();
        for k in 0..(showings * 400 * 30) {
            s.record(k as f64 / 30.0, true, || error.sample(&mut rng));
        }
        s
    }

    /// The trial at which `score` of the folded turns is best, as a player sliding along would find it.
    fn best(s: &Stranger, score: fn(&[f32]) -> f32) -> f32 {
        let trials = (1800..=3000).step_by(4).map(|k| k as f32 / 100.0);
        trials.max_by(|a, b| score(&s.folded(*a)).total_cmp(&score(&s.folded(*b)))).unwrap()
    }

    #[test]
    fn land_and_broadcasts_stand_straight_at_their_own_periods() {
        assert!((LAND_HOURS - 24.84).abs() < 0.01);
        for seed in 0..4 {
            let s = taped(2, seed);
            assert!(s.heard() >= 2 * SLOTS - 4, "{}", s.heard());
            // The land fills whole stretches evenly; the calls pile up in single bins.
            let quiet = best(&s, |f| {
                let mut f = f.to_vec();
                f.sort_by(f32::total_cmp);
                -f[..BINS / 4].iter().sum::<f32>()
            });
            assert_eq!(s.judge(quiet), Verdict::Land, "{quiet}");
            let calls = best(&s, |f| {
                let mut f = f.to_vec();
                f.sort_by(f32::total_cmp);
                f[BINS - 4..].iter().sum()
            });
            assert_eq!(s.judge(calls), Verdict::Hours, "{calls}");
            assert_eq!(s.judge(22.0), Verdict::Neither);
        }
        assert_eq!(taped(1, 0).judge(LAND_HOURS), Verdict::NeedMore);
    }

    #[test]
    fn the_widest_silence_is_the_one_asked_for() {
        assert_eq!((LANDS[1].1, LANDS[2].0), GAP);
        assert!(GAP.1 - GAP.0 > 2.0 * (LANDS[1].0 - LANDS[0].1));
    }

    #[test]
    fn the_tape_keeps_the_last_showings_and_leaves_out_what_was_not_heard() {
        let s = taped(5, 1);
        assert_eq!(s.showings.iter().map(|s| s.number).collect::<Vec<_>>(), [2, 3, 4]);
        let mut s = Stranger::default();
        // Begun half-way through, and deaf for the last part
        for k in 0..(28 * 30) {
            let t = 372.0 + k as f64 / 30.0;
            s.record(t, t < 390.0, || 0.0);
        }
        let tape = &s.showings[0].tape;
        assert!(tape.len() <= SLOTS && tape[100].is_none() && tape[400].is_some() && tape[600].is_none());
    }
}
