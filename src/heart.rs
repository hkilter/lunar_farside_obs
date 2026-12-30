//! The heart of the Moon. Quakes from one deep nest are nearly alike, so laid on top of each other they
//! grow and the noise doesn't, until an echo off the core shows.
//!
//! The core was found this way in 2011, in recordings the Apollo crews' instruments had made forty years
//! before. The nests, the depth, the speed and the radius are about right. The nest is put straight
//! under the station so that the sum can be done by hand: the echo goes down to the core and back up
//! past the nest.
//!
//! A nest speaks about once a month, so nobody can wait for eight. Seven are in the drawer already, kept
//! by the two who were here before. The eighth is the player's, and the ninth takes a real month.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::faces::{small, Graph};
use crate::observatory::unix_now;
use crate::screens::{big_button, split};
use crate::story::Card;
use crate::theme::*;
use crate::types::InstrumentMode;
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Stroke, Vec2};
use serde::{Deserialize, Serialize};

/// How many recordings it takes, how many are there to begin with, and how many there can be.
const DRAWER: usize = 8;
const INHERITED: usize = 7;
const MOST: usize = 9;
/// Play time before the eighth.
const EIGHTH_SEC: f32 = 600.0;
/// From one nearest approach of the Moon to the next, in real seconds: the nest keeps time by it.
const MONTH_SEC: f64 = 27.55 * 86_400.0;
/// How many months before the eighth the others came: three in Wren's time, four in Marit's.
const MONTHS_BEFORE: [f64; INHERITED] = [30.0, 29.0, 28.0, 4.0, 3.0, 2.0, 1.0];
const WRITTEN: [&str; INHERITED] = ["FROM UNDERNEATH", "AGAIN", "AGAIN. IT KEEPS TIME", "KEPT ANYWAY", "ON TIME", "ON TIME", "KEPT, IN CASE"];
/// How long the three vaults feel one, and how many letters fit on a recording.
const SWELL_SEC: f32 = 24.0;
const NOTE_LETTERS: usize = 36;
/// Those that come from somewhere else and look it.
const STRANGERS: [usize; 2] = [3, 6];
/// How far each was started late or early, in seconds. The first is the one to go by.
const STARTED: [i32; MOST] = [0, 24, -17, 11, -29, 33, -12, 19, -23];

/// From the nest to the middle of the Moon, and the size of the core, in km.
const NEST_KM: f32 = 837.0;
pub const CORE_KM: f32 = 330.0;
/// Speed of the slower waves, down there.
const KM_PER_SEC: f32 = 4.5;
const ECHO_SEC: f32 = 2.0 * (NEST_KM - CORE_KM) / KM_PER_SEC;
const ECHO_LOUD: f32 = 0.30;
const NOISE: f32 = 0.17;

/// The part of a recording that is drawn, in seconds from the loud wave.
const FROM_SEC: i32 = -40;
const TO_SEC: i32 = 300;
/// How well a recording must be lined up, and how close the radius must be.
const LINED_UP_SEC: f32 = 3.0;
const TOLERANCE_KM: f32 = 40.0;
const FEWEST: usize = 5;

/// The loud wave of the nest, always the same.
fn shape(t: f32) -> f32 {
    let envelope = if t < 0.0 { (-(t / 8.0).powi(2)).exp() } else { (-(t / 10.0).powi(2)).exp() };
    envelope * (t * std::f32::consts::TAU / 17.0).cos()
}

/// Quakes from elsewhere: two slow heaves, the second the larger.
fn strange(t: f32) -> f32 {
    let heave = |t: f32| (-(t / 16.0).powi(2)).exp() * (t * std::f32::consts::TAU / 34.0).sin();
    0.7 * heave(t) - heave(t - 46.0)
}

/// Rumble, always the same in the same recording: a mean of neighbours, so that it isn't all spikes.
fn rumble(n: usize, second: i32) -> f32 {
    let one = |s: i32| {
        let k = (n as u32 * 5000 + (s + 2000) as u32) * 2;
        // Two evenly spread numbers make one that is mostly small.
        scatter(k + 90_001) + scatter(k + 90_002) - 1.0
    };
    (one(second) + one(second + 1) + one(second + 2)) / 3.0_f32.sqrt() * NOISE / 0.41
}

/// Recording `n` at a whole second of its own.
fn motion(n: usize, second: i32) -> f32 {
    let t = (second - STARTED[n]) as f32;
    let quake = if STRANGERS.contains(&n) { strange(t) } else { shape(t) + ECHO_LOUD * shape(t - ECHO_SEC) };
    quake + rumble(n, second)
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Core {
    /// Recordings in the drawer.
    taped: usize,
    since_sec: f32,
    /// Real time at which the eighth came.
    eighth_at: Option<f64>,
    /// What the player wrote on the ninth.
    pub note: String,
    /// Seconds left of the one that is shaking the ground.
    #[serde(skip)]
    swell_sec: f32,
    /// How far each has been slid, in seconds, and whether it is left out.
    slid: Vec<f32>,
    left_out: Vec<bool>,
    /// Where the player has marked the echo, in seconds after the loud wave.
    echo_sec: Option<f32>,
    guess_km: Option<f32>,
    pub found: bool,
    /// F2 is showing the drawer instead of the ground.
    #[serde(skip)]
    pub open: bool,
}

#[derive(Debug, PartialEq)]
enum Verdict {
    NeedMore,
    Strangers,
    Crooked,
    TooFew,
    /// The distance from the nest down to the core, not from the middle.
    FromTheNest,
    Wrong,
    Right,
}

impl Core {
    pub fn is_waiting(&self) -> bool {
        self.taped > 0 && !self.found
    }

    pub fn is_full(&self) -> bool {
        self.taped >= DRAWER
    }

    pub fn has_ninth(&self) -> bool {
        self.taped >= MOST
    }

    fn slid(&self, n: usize) -> f32 {
        self.slid.get(n).copied().unwrap_or(0.0)
    }

    fn is_out(&self, n: usize) -> bool {
        self.left_out.get(n).copied().unwrap_or(false)
    }

    fn slide(&mut self, n: usize, sec: f32) {
        self.slid.resize(MOST, 0.0);
        self.slid[n] = sec.clamp(-60.0, 60.0);
    }

    fn leave_out(&mut self, n: usize) {
        self.left_out.resize(MOST, false);
        self.left_out[n] = !self.left_out[n];
    }

    /// The same in every vault at once, since it comes from straight below.
    pub fn swell(&self) -> f32 {
        if self.swell_sec > 0.0 { 0.45 * shape(SWELL_SEC / 2.0 - self.swell_sec) } else { 0.0 }
    }

    /// When recording `n` was made. Before the eighth has come, it is taken to be due `now`.
    fn made_at(&self, n: usize, now: f64) -> f64 {
        let eighth = self.eighth_at.unwrap_or(now);
        MONTHS_BEFORE.get(n).map_or(eighth + (n as f64 + 1.0 - DRAWER as f64) * MONTH_SEC, |months| eighth - months * MONTH_SEC)
    }

    fn used(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.taped.min(MOST)).filter(|n| !self.is_out(*n))
    }

    /// Recording `n` where it has been slid to.
    fn at(&self, n: usize, second: i32) -> f32 {
        motion(n, second - self.slid(n).round() as i32)
    }

    /// The mean of all that are in, second by second.
    fn sum(&self) -> Vec<f32> {
        let used = self.used().count().max(1) as f32;
        (FROM_SEC..=TO_SEC).map(|s| self.used().map(|n| self.at(n, s)).sum::<f32>() / used).collect()
    }

    fn judge(&self, km: f32) -> Verdict {
        let off = |n: usize| (self.slid(n) + STARTED[n] as f32).abs();
        if !self.is_full() {
            Verdict::NeedMore
        } else if self.used().any(|n| STRANGERS.contains(&n)) {
            Verdict::Strangers
        } else if self.used().count() < FEWEST {
            Verdict::TooFew
        } else if self.used().any(|n| off(n) > LINED_UP_SEC) {
            Verdict::Crooked
        } else if (km - CORE_KM).abs() <= TOLERANCE_KM {
            Verdict::Right
        } else if (km - (NEST_KM - CORE_KM)).abs() <= TOLERANCE_KM {
            Verdict::FromTheNest
        } else {
            Verdict::Wrong
        }
    }
}

fn found_card() -> Card {
    Card::new(
        "THE HEART OF THE MOON",
        "Still warm",
        &[
            "Three hundred and thirty kilometres. It's a small heart for something this size. The outside of it is liquid iron, or the slow waves would have gone on through and not come back like that.",
            "The nest shakes because the Earth pulls at it, a little harder and a little less, as the Moon goes round. It has said the same thing every month for longer than there has been anyone to say it to. No single one of them could have told you.",
            "One of those eight is yours. The rest were kept by two people who never got to see this, and didn't know what they were keeping it for.",
            "People have been calling it dead for as long as they've been calling it anything.",
        ],
        "CARRY ON",
    )
}

fn ninth_card() -> Card {
    Card::new(
        "A MONTH LATER",
        "On time",
        &[
            "There it is again. Straight up from underneath, the same as the last one, and the one before that.",
            "It came because the Moon has been once round the Earth, and for no other reason. It would have come if you had never opened the drawer. You find you don't mind that. You find it's rather the point.",
            "You don't need this one for anything. Put a few words on it, as the others did, and put it back. Somebody will want it, and won't be able to tell you.",
        ],
        "PUT IT WITH THE OTHERS",
    )
}

impl LunarTerminalApp {
    pub(crate) fn update_core(&mut self, dt: f32) {
        if !self.campaign.chapter_completed[1] || self.progress.ninth.is_silent() {
            return;
        }
        let now = unix_now();
        let busy = self.card.is_some();
        let c = &mut self.progress.core;
        c.swell_sec = (c.swell_sec - dt).max(0.0);
        if c.taped < INHERITED {
            c.taped = INHERITED;
            self.push_log("SEISMIC: THERE'S A DRAWER UNDER THE RECORDER ON F2, WITH SEVEN OLD DEEP QUAKES IN IT. ON THE LID: 'ONE A MONTH. NOT UNTIL THERE ARE EIGHT'");
        } else if c.taped == INHERITED {
            c.since_sec += dt;
            if c.since_sec >= EIGHTH_SEC {
                c.taped = DRAWER;
                c.eighth_at = Some(now);
                c.swell_sec = SWELL_SEC;
                self.push_log("SEISMIC: ALL THREE VAULTS AT ONCE, FROM 900 km STRAIGHT DOWN. THAT'S THE EIGHTH, AND IT'S YOURS. 'DEEP' OPENS THE DRAWER");
            }
        } else if c.taped == DRAWER && c.found && !busy && now >= *c.eighth_at.get_or_insert(now) + MONTH_SEC {
            c.taped = MOST;
            c.swell_sec = SWELL_SEC;
            self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
            self.push_log("SEISMIC: THE NINTH DEEP QUAKE, ON TIME. IT NEEDS SOMETHING WRITTEN ON IT: 'DEEP NOTE' AND YOUR WORDS");
            self.card = Some(ninth_card());
        }
    }

    /// Whose hand is on recording `n`, when it was made, and what is written there.
    fn written_on(&self, n: usize) -> String {
        let c = &self.progress.core;
        let date = crate::eclipse::date(c.made_at(n, unix_now()) as i64);
        // Nobody says who had the station first until the name has been found.
        let knows_wren = self.progress.finds.iter().any(|f| f == "tape");
        let who = match n {
            0..=2 if knows_wren => "T.W.",
            0..=2 => "NOT SIGNED",
            3..=6 => "M.O.",
            _ => "YOU",
        };
        let words = WRITTEN.get(n).copied().unwrap_or(if n == DRAWER { &c.note } else { "" });
        format!("{date}  {who}{}{words}", if words.is_empty() { "" } else { "  " })
    }

    fn note_on_the_ninth(&mut self, words: &str) {
        if !self.progress.core.has_ninth() {
            return self.push_log("DEEP: THE NINTH HASN'T COME. THERE IS NOTHING TO WRITE ON YET");
        }
        let words: String = words.trim().chars().filter(|c| !c.is_control()).take(NOTE_LETTERS).collect();
        if words.is_empty() {
            return self.push_log("ERR: USE DEEP NOTE <YOUR WORDS>");
        }
        self.progress.core.note = words;
        self.push_log("DEEP: WRITTEN ON THE NINTH, AND PUT BACK FOR WHOEVER IS NEXT");
    }

    /// DEEP, alone or to move a recording.
    pub(crate) fn deep_command(&mut self, args: &[&str]) {
        if self.progress.core.taped == 0 {
            self.push_log("DEEP: YOU HAVEN'T LOOKED IN THE DRAWERS YET. THERE'S TIME, AFTER CHAPTER 2");
            return;
        }
        let word = args.first().map(|w| w.to_uppercase());
        let which = args.get(1).and_then(|w| w.parse::<usize>().ok()).filter(|n| (1..=self.progress.core.taped).contains(n));
        let far = args.get(2).and_then(|w| w.parse::<f32>().ok()).filter(|v| v.is_finite());
        match (word.as_deref(), which, far) {
            (None, ..) => {}
            (Some("NOTE"), ..) => self.note_on_the_ninth(&args[1..].join(" ")),
            (Some("SLIDE"), Some(1), Some(_)) => return self.push_log("DEEP: NUMBER 1 STAYS WHERE IT IS. LINE THE OTHERS UP WITH IT"),
            (Some("SLIDE"), Some(n), Some(sec)) => self.progress.core.slide(n - 1, sec),
            (Some("LEAVE"), Some(n), _) => self.progress.core.leave_out(n - 1),
            _ => return self.push_log("ERR: USE DEEP, DEEP SLIDE <NUMBER> <SECONDS>, DEEP LEAVE <NUMBER> OR DEEP NOTE <WORDS>"),
        }
        self.switch_mode(InstrumentMode::Seismometer);
        self.progress.core.open = true;
    }

    /// CORE with a radius in km.
    pub(crate) fn core_command(&mut self, km: f32) {
        if self.progress.core.found {
            return self.push_log("DEEP: THE CORE IS IN THE BOOK, 330 km");
        }
        let say = match self.progress.core.judge(km) {
            Verdict::NeedMore => "DEEP: NOT UNTIL THERE ARE EIGHT. IT SAYS SO ON THE LID, AND THE EIGHTH IS DUE TONIGHT",
            Verdict::Strangers => "DEEP: ONE OF THESE HAS ANOTHER SHAPE. IT CAME FROM SOMEWHERE ELSE, AND SPOILS THE SUM. LEAVE IT OUT",
            Verdict::TooFew => "DEEP: TOO FEW ARE IN. THE NOISE IS STILL LOUDER THAN ANY ECHO",
            Verdict::Crooked => "DEEP: THEY AREN'T ALL LINED UP. PUT EVERY LOUD WAVE UNDER THE FIRST ONE",
            Verdict::FromTheNest => "DEEP: THAT IS HOW FAR THE CORE IS BELOW THE NEST. THE NEST IS 837 km FROM THE MIDDLE",
            Verdict::Wrong => "DEEP: THE ECHO DOESN'T FIT A CORE THAT SIZE. TIMES 4.5, HALVED, AND TAKEN FROM 837",
            Verdict::Right => {
                self.progress.known.note("core", km);
                self.progress.core.found = true;
                self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
                self.card = Some(found_card());
                "DEEP: THE MOON HAS A CORE, 330 km FROM THE MIDDLE TO THE EDGE, AND THE OUTSIDE OF IT IS LIQUID"
            }
        };
        self.push_log(say);
    }

    /// The way in from F2.
    pub(crate) fn draw_drawer_shelf(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(mono(format!("DEEP QUAKES  {}", self.progress.core.taped), 11.0, AMBER));
            if ui.small_button(mono("OPEN THE DRAWER", 10.5, TEXT)).clicked() {
                self.execute_command("DEEP");
            }
        });
    }

    /// F2 while it shows the drawer.
    pub(crate) fn draw_core(&mut self, ui: &mut egui::Ui) {
        let (main, mut side) = split(ui, 330.0);
        let mut left = ui.new_child(egui::UiBuilder::new().max_rect(main));
        left.label(mono("QUAKES FROM 900 km DOWN, ONE UNDER ANOTHER, AND THEIR SUM", 11.5, TEXT));
        let (rect, _) = left.allocate_exact_size(left.available_size(), egui::Sense::hover());
        self.draw_recordings(&mut left, rect);

        egui::ScrollArea::vertical().auto_shrink(false).show(&mut side, |ui| {
            let full = self.progress.core.is_full();
            if self.progress.core.found {
                ui.label(mono("THE CORE OF THE MOON, 330 km", 11.0, GREEN));
                ui.label(prose("Liquid on the outside, and still warm.", 14.0, TEXT));
                ui.add_space(6.0);
            }
            ui.label(prose("A nest of quakes says the same thing every time. Lay enough of them on top of each other and the noise cancels, and what is left is what they all say.", 14.0, TEXT));
            if !full {
                ui.label(mono("THE EIGHTH IS DUE TONIGHT", 11.0, BLUE));
                ui.label(prose("It speaks once a month, when the Moon is nearest the Earth. Somebody has written 'Not until there are eight' on the lid. You can line up these seven while you wait.", 14.0, TEXT));
            } else if self.progress.core.has_ninth() {
                if ui.button(mono("WRITE ON THE NINTH", 11.0, AMBER)).clicked() {
                    self.cmd_input = "DEEP NOTE ".into();
                    self.focus_cmd = true;
                }
            } else if self.progress.core.found {
                let due = crate::eclipse::date(self.progress.core.made_at(DRAWER, unix_now()) as i64);
                ui.label(mono(format!("THE NINTH IS DUE ON {due}"), 11.0, BLUE));
                ui.label(prose("That's a real month. It comes whether you are here or not.", 14.0, TEXT));
            }
            ui.add_space(4.0);
            ui.label(mono("1. LINE THEM UP", 11.0, DIM));
            ui.label(prose("Drag each one sideways until its loud wave is under the first. If one has another shape, it isn't from this nest: click on it to leave it out.", 14.0, TEXT));
            ui.add_space(4.0);
            ui.label(mono("2. FIND THE ECHO", 11.0, DIM));
            ui.label(prose("The same shape, much smaller, a few minutes later. Click on the middle of it in the sum.", 14.0, TEXT));
            let c = &mut self.progress.core;
            let marked = c.echo_sec.map_or("NOT MARKED YET".into(), |s| format!("{s:.0} s AFTER THE LOUD WAVE"));
            ui.label(mono(marked, 11.0, BLUE));
            ui.add_space(4.0);
            ui.label(mono("3. HOW BIG IS THE CORE?", 11.0, DIM));
            ui.label(prose("The wave does 4.5 km a second. Times that, and halved, for it went down and came back: so far below the nest is the core. The nest is 837 km from the middle of the Moon. What is left over?", 14.0, TEXT));
            ui.spacing_mut().slider_width = 180.0;
            let mut km = c.guess_km.unwrap_or(0.0);
            if ui.add(egui::Slider::new(&mut km, 0.0..=830.0).suffix(" km").fixed_decimals(0)).changed() {
                c.guess_km = Some(km);
            }
            if big_button(ui, "RECORD THIS RADIUS", full && !c.found && c.guess_km.is_some()) {
                self.execute_command(&format!("CORE {km:.0}"));
            }
            ui.add_space(8.0);
            if ui.button(mono("BACK TO THE GROUND", 11.0, TEXT)).clicked() {
                self.progress.core.open = false;
            }
        });
    }

    fn draw_recordings(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let p = ui.painter_at(rect);
        let area = Rect::from_min_max(rect.min + Vec2::new(30.0, 6.0), rect.max - Vec2::new(12.0, 40.0));
        let sum_h = (area.height() * 0.27).max(90.0);
        let row_h = (area.height() - sum_h - 8.0) / MOST as f32;
        let across = (TO_SEC - FROM_SEC) as f32;
        let graph = |r: Rect, reach: f32| Graph { r, x: (FROM_SEC as f32, TO_SEC as f32), y: (-reach, reach) };
        let line = |g: &Graph, v: &dyn Fn(i32) -> f32| -> Vec<Pos2> { (FROM_SEC..=TO_SEC).map(|s| g.at(s as f32, v(s))).collect() };

        for n in 0..MOST {
            let r = Rect::from_min_size(area.min + Vec2::new(0.0, n as f32 * row_h), Vec2::new(area.width(), row_h - 3.0));
            p.rect_filled(r, 0.0, WELL);
            if n >= self.progress.core.taped {
                continue;
            }
            let response = ui.interact(r, ui.id().with(("deep", n)), egui::Sense::click_and_drag());
            if response.dragged() && n > 0 {
                let moved = self.progress.core.slid(n) + response.drag_delta().x / r.width() * across;
                self.progress.core.slide(n, moved);
            }
            if response.clicked() && n > 0 {
                self.progress.core.leave_out(n);
            }
            let written = self.written_on(n);
            let c = &self.progress.core;
            let out = c.is_out(n);
            let ink = if out { DIM.gamma_multiply(0.5) } else if response.hovered() && n > 0 { AMBER } else { GREEN };
            p.add(egui::Shape::line(line(&graph(r, 1.2), &|s| c.at(n, s)), Stroke::new(1.0, ink)));
            p.text(Pos2::new(r.left() - 8.0, r.center().y), Align2::RIGHT_CENTER, format!("{}", n + 1), FontId::monospace(12.0), if out { DIM } else { TEXT });
            // In a small window there is no room above the trace, so the words wait for the mouse.
            let roomy = row_h > 34.0;
            let words = match (out, roomy || response.hovered()) {
                (true, true) => format!("LEFT OUT  {written}"),
                (true, false) => "LEFT OUT".into(),
                (false, true) => written,
                (false, false) => continue,
            };
            if !roomy {
                let wide = words.chars().count() as f32 * 6.0 + 12.0;
                p.rect_filled(Rect::from_min_max(Pos2::new(r.right() - wide, r.top()), r.max), 0.0, WELL);
            }
            small(&p, r.right_top() + Vec2::new(-6.0, if roomy { 1.0 } else { 6.0 }), Align2::RIGHT_TOP, words, if out { AMBER } else if roomy { DIM } else { TEXT });
        }

        // Drawn three times as tall as the rest, so the loud wave runs off it.
        let r = Rect::from_min_max(Pos2::new(area.left(), area.bottom() - sum_h), area.max);
        let g = graph(r, 0.5);
        p.rect_filled(r, 0.0, WELL);
        g.rule_x(&p, 20.0, 2);
        let c = &self.progress.core;
        let sum = c.sum();
        p.add(egui::Shape::line(line(&g, &|s| sum[(s - FROM_SEC) as usize]), Stroke::new(1.5, GREEN)));
        p.rect_stroke(r, 0.0, Stroke::new(1.0, EDGE));
        small(&p, r.right_top() + Vec2::new(-6.0, 4.0), Align2::RIGHT_TOP, format!("SUM OF {}, THREE TIMES AS TALL", c.used().count()), TEXT);
        small(&p, Pos2::new(r.center().x, rect.bottom() - 2.0), Align2::CENTER_BOTTOM, "SECONDS AFTER THE LOUD WAVE", DIM);
        let zero = g.at(0.0, 0.0).x;
        p.extend(egui::Shape::dashed_line(&[Pos2::new(zero, area.top()), Pos2::new(zero, r.bottom())], Stroke::new(1.0, AMBER.gamma_multiply(0.6)), 5.0, 5.0));
        if let Some(sec) = c.echo_sec {
            p.vline(g.at(sec, 0.0).x, r.y_range(), Stroke::new(1.5, AMBER));
        }
        let response = ui.interact(r, ui.id().with("deep_sum"), egui::Sense::click_and_drag());
        let second = |x: f32| FROM_SEC as f32 + (x - r.left()) / r.width() * across;
        if let Some(pos) = response.hover_pos() {
            p.vline(pos.x, r.y_range(), Stroke::new(1.0, AMBER.gamma_multiply(0.5)));
            small(&p, Pos2::new(pos.x + 5.0, r.bottom() - 4.0), Align2::LEFT_BOTTOM, format!("{:.0} s", second(pos.x)), AMBER);
        }
        if let Some(pos) = response.interact_pointer_pos().filter(|_| response.clicked() || response.dragged()) {
            self.progress.core.echo_sec = Some(second(pos.x).clamp(0.0, TO_SEC as f32));
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    impl Core {
        /// A full drawer, as it comes.
        pub fn full() -> Self {
            Self { taped: DRAWER, eighth_at: Some(unix_now()), ..Default::default() }
        }

        /// As if a month had gone by.
        pub fn a_month_later(&mut self) {
            self.eighth_at = self.eighth_at.map(|t| t - MONTH_SEC);
        }

        pub fn line_up(&mut self) {
            self.slid = STARTED.map(|s| -s as f32).to_vec();
            self.left_out = (0..MOST).map(|n| STRANGERS.contains(&n)).collect();
        }

        pub fn state(&self, n: usize) -> (f32, bool, bool) {
            (self.slid(n), self.is_out(n), self.echo_sec.is_some())
        }

        pub fn mark(&mut self) {
            self.echo_sec = Some(ECHO_SEC);
        }
    }

    /// How well the nest's own shape fits at a second, which is what the eye looks for.
    fn fit(trace: &[f32], second: i32) -> f32 {
        (-12..=20).filter_map(|k| Some(shape(k as f32) * trace.get((second + k - FROM_SEC) as usize)?)).sum()
    }

    fn best_after_the_wave(trace: &[f32]) -> i32 {
        (60..270).max_by(|a, b| fit(trace, *a).total_cmp(&fit(trace, *b))).unwrap()
    }

    #[test]
    fn the_echo_shows_in_the_sum_and_not_before() {
        let mut c = Core::full();
        let is_echo = |s: i32| (s as f32 - ECHO_SEC).abs() < 5.0;
        c.line_up();
        let sum = c.sum();
        let at = best_after_the_wave(&sum);
        assert!(is_echo(at), "{at}");
        // Well clear of anything else, so that it can be seen
        let next = (60..270).filter(|s| (s - at).abs() > 20).map(|s| fit(&sum, s)).fold(0.0, f32::max);
        assert!(fit(&sum, at) > 1.5 * next, "{} against {next}", fit(&sum, at));
        let km = NEST_KM - at as f32 * KM_PER_SEC / 2.0;
        assert_eq!(c.judge(km), Verdict::Right);
        // As they come out of the drawer there is nothing to find.
        assert!(!is_echo(best_after_the_wave(&Core::full().sum())));
        // Nor does the echo stand clear in most of them alone.
        let clear = (0..DRAWER).filter(|n| !STRANGERS.contains(n)).filter(|n| {
            let one: Vec<f32> = (FROM_SEC..=TO_SEC).map(|s| c.at(*n, s)).collect();
            let at = best_after_the_wave(&one);
            let next = (60..270).filter(|s| (s - at).abs() > 20).map(|s| fit(&one, s)).fold(0.0, f32::max);
            is_echo(at) && fit(&one, at) > 1.5 * next
        });
        assert_eq!(clear.count(), 0);
    }

    #[test]
    fn what_is_wrong_with_the_sum_is_said() {
        let mut c = Core::default();
        assert_eq!(c.judge(CORE_KM), Verdict::NeedMore);
        c = Core::full();
        assert_eq!(c.judge(CORE_KM), Verdict::Strangers);
        for n in STRANGERS {
            c.leave_out(n);
        }
        assert_eq!(c.judge(CORE_KM), Verdict::Crooked);
        c.line_up();
        assert_eq!(c.judge(507.0), Verdict::FromTheNest);
        assert_eq!(c.judge(100.0), Verdict::Wrong);
        (c.left_out[1], c.left_out[2]) = (true, true);
        assert_eq!(c.judge(CORE_KM), Verdict::TooFew);
    }
}
