//! Long looks: the array left on one pulsar, and the photometer on one planet, for whole nights. Each
//! night is laid on the ones before, and what no shift is long enough to show comes up out of the noise:
//! the shape of a pulsar's beat, and the small dip when a planet goes behind its star.
//!
//! Noise falls as the square root of the time, so twice as clear takes four nights. That is the lesson.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::faces::{small, Graph};
use crate::pulsars::{self, ATLAS};
use crate::rest::SLEEP_SEC;
use crate::screens::{big_button, split};
use crate::story::Card;
use crate::theme::*;
use crate::transit::STARS;
use crate::types::InstrumentMode;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Points across one beat, and across the half of an orbit with the far side in the middle.
const BEAT_BINS: usize = 200;
const ORBIT_BINS: usize = 60;
/// Random error of one point after one night: of the tallest peak, and in millionths of the star's light.
const BEAT_NOISE: f32 = 0.08;
const LIGHT_NOISE: f32 = 250.0;
/// Noise hardly ever stands higher than this many times its usual size.
const CLEAR: f32 = 3.5;
/// A planet's orbit is twenty minutes by the station's clock.
const ORBITS_A_NIGHT: f64 = SLEEP_SEC / (crate::transit::ORBIT_SEC as f64 * 60.0);
/// Nights without a dip before anybody would believe that there is none.
const SURE_NIGHTS: u32 = 3;
/// How close a temperature must be, as a share of the true one in kelvin.
const TOLERANCE: f32 = 0.08;
const ZERO_C: f32 = 273.15;
/// The photometer looks at heat, at 8 millionths of a metre. This is hc/kT there, for one kelvin.
const HEAT_K: f32 = 1798.5;

/// One peak of a pulsar's beat: where in the turn, how wide, how tall.
type Peak = (f32, f32, f32);

struct Shape {
    star: &'static str,
    peaks: &'static [Peak],
    story: &'static str,
}

/// In the order of `ATLAS`. How many peaks each has follows the published profiles, simplified.
const SHAPES: [Shape; 13] = [
    Shape { star: "B1919+21", peaks: &[(0.475, 0.011, 1.0), (0.52, 0.011, 0.8)],
        story: "Two, side by side. The bit of scruff on that first paper chart was this, a quarter of an inch wide." },
    Shape { star: "B0950+08", peaks: &[(0.5, 0.018, 1.0), (0.08, 0.02, 0.26)],
        story: "One, and then a small one where you had stopped looking, two fifths of a turn away. It may be the star's other pole. You are seeing a little of the far side of the lamp." },
    Shape { star: "B1133+16", peaks: &[(0.48, 0.009, 1.0), (0.52, 0.009, 0.75)],
        story: "Two, clean as a pair of footprints. The beam is a hollow cone, and we go in through one wall and out through the other." },
    Shape { star: "B0834+06", peaks: &[(0.482, 0.009, 0.8), (0.518, 0.009, 1.0)],
        story: "Two again, close together. The clouds make the whole star twinkle, but they can't change this." },
    Shape { star: "B0809+74", peaks: &[(0.5, 0.03, 1.0)],
        story: "One, broad and smooth. The small beats that march across it have trodden it flat, like a path." },
    Shape { star: "B1237+25", peaks: &[(0.44, 0.0075, 0.75), (0.47, 0.0075, 0.36), (0.50, 0.0075, 0.32), (0.53, 0.0075, 0.4), (0.56, 0.0075, 1.0)],
        story: "Five. Two hollow cones, one inside the other, and a core, and we cut straight through the middle of the lot. Hardly any star lets you see so much." },
    Shape { star: "B2217+47", peaks: &[(0.5, 0.010, 1.0)],
        story: "One. The gas on the way here pushes it about a little, from year to year. The star itself hasn't changed." },
    Shape { star: "B0628-28", peaks: &[(0.5, 0.028, 1.0)],
        story: "One, and wide. It takes its time over everything, this one." },
    Shape { star: "B0525+21", peaks: &[(0.468, 0.010, 1.0), (0.532, 0.010, 0.9)],
        story: "Two, a long way apart. In the gap the beam is dark, and it is pointing straight at you." },
    Shape { star: "B2045-16", peaks: &[(0.465, 0.009, 0.7), (0.50, 0.009, 0.4), (0.535, 0.009, 1.0)],
        story: "Three: one wall of the cone, the bright core, and the other wall. You could draw the lamp from this." },
    Shape { star: "B0818-13", peaks: &[(0.5, 0.014, 1.0)],
        story: "One. It fell silent a good many times during the night, and none of it shows. It always came back to the same place." },
    Shape { star: "B1642-03", peaks: &[(0.5, 0.009, 1.0)],
        story: "One, and thin. It may wander early and late for years, but it always looks like itself." },
    Shape { star: "B1749-28", peaks: &[(0.5, 0.011, 1.0)],
        story: "One. Nothing strange about it, all night long. There is a lot to be said for that." },
];

struct FarSide {
    planet: &'static str,
    star_k: f32,
    /// How hot its day side is, in kelvin.
    day_k: f32,
    story: &'static str,
}

/// In the order of `STARS`. The first two hot ones are roughly as measured; the cool ones are what is
/// expected, and make a dip far too shallow to see.
const FAR_SIDES: [FarSide; 6] = [
    FarSide { planet: "HD 209458 b", star_k: 6065.0, day_k: 1500.0,
        story: "Hot enough to melt copper, on the side that faces its star. It is always the same side. There is a line on that world where it is for ever about to be evening." },
    FarSide { planet: "GJ 1214 b", star_k: 3250.0, day_k: 553.0,
        story: "An oven, turned up as far as it goes. That is cooler than it ought to be. All that haze must be throwing half of the light straight back." },
    FarSide { planet: "TRAPPIST-1 e", star_k: 2566.0, day_k: 250.0,
        story: "It went behind its star two dozen times a night, and the light never flickered. It isn't hot. Of all the things you could have failed to find there, that is the best." },
    FarSide { planet: "WASP-39 b", star_k: 5485.0, day_k: 1200.0,
        story: "It would glow, if you could get near enough to look: a dull red, like a stove with the kitchen light off." },
    FarSide { planet: "LHS 1140 b", star_k: 3096.0, day_k: 230.0,
        story: "Nothing went missing when it did. Whatever is there keeps its heat to itself. Ice would do that, and so would a sea." },
    FarSide { planet: "K2-18 b", star_k: 3457.0, day_k: 270.0,
        story: "No dip. It isn't an oven, and that is all this says. The people who argue about it will find that it supports them, whichever side they're on." },
];

impl FarSide {
    /// How much of the light goes, in millionths, when a day side this hot is out of sight.
    fn dip(&self, kelvin: f32) -> f32 {
        let k = FAR_SIDES.iter().position(|f| f.planet == self.planet).unwrap_or(0);
        let glow = |t: f32| 1.0 / ((HEAT_K / t).exp() - 1.0);
        STARS[k].depth() * glow(kelvin) / glow(self.star_k) * 1e6
    }

    /// The hottest day side whose dip would still be lost in this many nights' noise.
    fn hidden_k(&self, nights: u32) -> f32 {
        let least = 205.0 / (nights.max(1) as f32).sqrt();
        (100..3000).map(|t| t as f32).find(|t| self.dip(*t) > least).unwrap_or(3000.0)
    }

    /// By day, to the nearest ten degrees Celsius.
    fn day_c(&self) -> f32 {
        ((self.day_k - ZERO_C) / 10.0).round() * 10.0
    }

    fn can_be_seen(&self) -> bool {
        self.dip(self.day_k) > 100.0
    }
}

/// The mean of `nights` nights of noise in one point, about 1 in size after the first.
fn noise(name: &str, nights: u32, bin: usize) -> f32 {
    let seed = name.bytes().fold(11u32, |n, c| n.wrapping_mul(31).wrapping_add(c as u32));
    let one = |night: u32| {
        let at = seed.wrapping_add(night * 4096 + bin as u32 * 4);
        2.0 * ((0..3).map(|k| scatter(at.wrapping_add(k))).sum::<f32>() - 1.5)
    };
    (0..nights).map(one).sum::<f32>() / nights.max(1) as f32
}

/// One beat of a pulsar, every beat of all those nights laid on top of each other.
fn beat(star: usize, nights: u32) -> Vec<f32> {
    let s = &SHAPES[star];
    (0..BEAT_BINS)
        .map(|bin| {
            let x = (bin as f32 + 0.5) / BEAT_BINS as f32;
            let peaks: f32 = s.peaks.iter().map(|(at, wide, tall)| tall * (-((x - at) / wide).powi(2) / 2.0).exp()).sum();
            peaks + BEAT_NOISE * noise(s.star, nights, bin)
        })
        .collect()
}

/// The light of a star, in millionths more or less than usual, while its planet goes behind it.
/// Runs from three quarters of the way round to a quarter.
fn light(planet: usize, nights: u32) -> Vec<f32> {
    let f = &FAR_SIDES[planet];
    let dip = f.dip(f.day_k);
    (0..ORBIT_BINS).map(|bin| -dip * hidden(orbit_part(bin)) + LIGHT_NOISE * noise(f.planet, nights, bin)).collect()
}

/// How far from the middle of the far side a point is, as a part of the orbit.
fn orbit_part(bin: usize) -> f32 {
    ((bin as f32 + 0.5) / ORBIT_BINS as f32 - 0.5) / 2.0
}

/// Share of the planet that is behind the star. As long as it takes to cross in front.
fn hidden(part: f32) -> f32 {
    ((0.085 - part.abs()) / 0.015).clamp(0.0, 1.0)
}

fn name_of(list: usize, k: usize) -> &'static str {
    if list == 0 { SHAPES[k].star } else { FAR_SIDES[k].planet }
}

/// How many peaks a pulsar's beat has.
pub fn peaks_of(star: &str) -> Option<usize> {
    SHAPES.iter().find(|s| s.star == star).map(|s| s.peaks.len())
}

/// The day side of a planet, in degrees Celsius.
pub fn day_c(planet: &str) -> Option<f32> {
    FAR_SIDES.iter().find(|f| f.planet == planet).map(|f| f.day_c())
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Looks {
    /// What the array and the photometer are left on at night.
    pub star: Option<String>,
    pub planet: Option<String>,
    /// Nights spent on each pulsar and planet so far.
    nights: BTreeMap<String, u32>,
    /// Pulsars whose peaks are counted, planets whose heat is measured, and planets too cool for it.
    pub shapes: Vec<String>,
    pub warm: Vec<String>,
    pub cool: Vec<String>,
    /// The page is open in place of the atlas, or of F3.
    #[serde(skip)]
    pub star_page: bool,
    #[serde(skip)]
    pub planet_page: bool,
    #[serde(skip)]
    guess_peaks: Option<usize>,
    #[serde(skip)]
    guess_c: Option<f32>,
}

impl Looks {
    pub fn nights_on(&self, name: &str) -> u32 {
        self.nights.get(name).copied().unwrap_or(0)
    }

    pub fn answered(&self) -> usize {
        self.shapes.len() + self.warm.len() + self.cool.len()
    }

    pub fn has(&self, name: &str) -> bool {
        self.shapes.iter().chain(&self.warm).chain(&self.cool).any(|n| n == name)
    }

    pub fn longest(&self) -> u32 {
        self.nights.values().copied().max().unwrap_or(0)
    }
}

/// What the instruments do during one night.
#[derive(Clone, Default)]
pub struct NightWork {
    star: Option<usize>,
    planet: Option<usize>,
}

impl NightWork {
    /// What to say in the dark, with this share of the night gone.
    pub fn so_far(&self, gone: f32) -> Vec<String> {
        let sec = gone as f64 * SLEEP_SEC;
        let mut lines = Vec::new();
        if let Some(k) = self.star {
            lines.push(format!("ARRAY  {}  {} BEATS", SHAPES[k].star, thousands(sec / ATLAS[k].period_sec as f64)));
        }
        if let Some(k) = self.planet {
            lines.push(format!("PHOTOMETER  {}  {:.0} ORBITS", STARS[k].name, (gone as f64 * ORBITS_A_NIGHT).floor()));
        }
        lines
    }
}

fn thousands(n: f64) -> String {
    let n = n as u64;
    if n < 1000 { n.to_string() } else { format!("{},{:03}", n / 1000, n % 1000) }
}

fn nights_text(n: u32) -> String {
    match n {
        1 => "ONE NIGHT".into(),
        n => format!("{n} NIGHTS"),
    }
}

impl LunarTerminalApp {
    fn is_known(&self, name: &str) -> bool {
        self.progress.pulsars.iter().chain(&self.progress.planets).any(|n| n == name)
    }

    /// Something known has a shape or a heat that hasn't been read.
    pub(crate) fn has_a_long_look(&self) -> bool {
        self.progress.pulsars.iter().chain(&self.progress.planets).any(|n| !self.progress.looks.has(n))
    }

    /// OVERNIGHT, alone, with a name or with OFF.
    pub(crate) fn overnight_command(&mut self, name: &str) {
        let name = name.trim().to_uppercase();
        if name.is_empty() {
            // Whatever has been left on, or the page for what is on the screen
            let looks = &self.progress.looks;
            let planet = self.inst.mode == InstrumentMode::TransitPhotometer || looks.star.is_none() && looks.planet.is_some();
            let left_on = if planet { looks.planet.clone() } else { looks.star.clone() };
            let first = if planet { self.progress.planets.first() } else { self.progress.pulsars.first() };
            let Some(name) = left_on.or(first.cloned()) else {
                return self.push_log("OVERNIGHT: FIND A PULSAR IN THE ATLAS OR MEASURE A PLANET ON F3. THEN IT CAN BE LISTENED TO ALL NIGHT");
            };
            return self.open_look(&name);
        }
        if name == "OFF" {
            (self.progress.looks.star, self.progress.looks.planet) = (None, None);
            return self.push_log("OVERNIGHT: NOTHING WILL BE LEFT RUNNING BUT THE GROUND RECORDER");
        }
        if name.starts_with("ANOMALY") {
            return self.push_log("OVERNIGHT: NOT THE PATCH. YOU WOULD RATHER BE AWAKE FOR THAT ONE");
        }
        let star = pulsars::find(&name).map(|p| p.name);
        let planet = STARS.iter().find(|s| s.planet.to_uppercase() == name || s.name.to_uppercase() == name).map(|s| s.planet);
        let Some(found) = star.or(planet) else {
            return self.push_log(&format!("ERR: '{name}' ISN'T IN THE ATLAS OR ON F3. TRY 'OVERNIGHT B1919+21' OR 'OVERNIGHT GJ 1214'"));
        };
        if !self.is_known(found) {
            let how = if star.is_some() { "HEAR IT ONCE FIRST" } else { "MEASURE ITS SIZE ON F3 FIRST" };
            return self.push_log(&format!("OVERNIGHT: {found}. {how}, SO YOU KNOW WHAT YOU ARE LEAVING RUNNING"));
        }
        self.open_look(found);
        if self.progress.looks.has(found) {
            return self.push_log(&format!("OVERNIGHT: {found} HAS TOLD YOU WHAT IT HAD TO TELL"));
        }
        let looks = &mut self.progress.looks;
        let (slot, what) = if star.is_some() { (&mut looks.star, "ARRAY") } else { (&mut looks.planet, "PHOTOMETER") };
        *slot = Some(found.into());
        self.push_log(&format!("OVERNIGHT: THE {what} GOES TO {found} WHENEVER YOU SLEEP"));
    }

    fn open_look(&mut self, name: &str) {
        if let Some(k) = ATLAS.iter().position(|p| p.name == name) {
            self.atlas_pick = k;
            self.progress.looks.star_page = true;
            self.progress.looks.guess_peaks = None;
            self.switch_mode(InstrumentMode::PulsarAtlas);
        } else if let Some(k) = STARS.iter().position(|s| s.planet == name) {
            if self.progress.hunt.star != k {
                self.progress.hunt.choose(k);
            }
            self.progress.looks.planet_page = true;
            self.progress.looks.guess_c = None;
            self.switch_mode(InstrumentMode::TransitPhotometer);
        }
    }

    pub(crate) fn shows_star_look(&self) -> bool {
        self.progress.looks.star_page && ATLAS.get(self.atlas_pick).is_some_and(|p| self.is_known(p.name))
    }

    pub(crate) fn shows_planet_look(&self) -> bool {
        self.progress.looks.planet_page && self.is_known(self.progress.hunt.target().planet)
    }

    /// What can be left running tonight. Says so if the array would hear nothing.
    pub(crate) fn begin_night_work(&mut self) -> NightWork {
        let looks = &self.progress.looks;
        let mut work = NightWork {
            star: looks.star.as_ref().and_then(|n| ATLAS.iter().position(|p| p.name == n)),
            planet: looks.planet.as_ref().and_then(|n| STARS.iter().position(|s| s.planet == n)),
        };
        let hears = self.inst.high_voltage_enabled && self.inst.cryo_temp_k < 10.0 && self.inst.array_nodes_online.iter().any(|on| *on);
        if let Some(k) = work.star.filter(|_| !hears) {
            work.star = None;
            self.push_log(&format!("OVERNIGHT: THE ARRAY IS SWITCHED OFF OR TOO WARM TO HEAR. {} WILL HAVE TO WAIT", SHAPES[k].star));
        }
        work
    }

    /// Adds the night to what was there, and says so on the card.
    pub(crate) fn end_night_work(&mut self, work: &NightWork, body: &mut Vec<String>) {
        let mut names = Vec::new();
        for (list, k) in [(0, work.star), (1, work.planet)] {
            let Some(k) = k else { continue };
            let name = name_of(list, k);
            let n = self.progress.looks.nights.entry(name.into()).or_default();
            *n += 1;
            let n = *n;
            names.push((name, n));
            let noise = if n > 1 { format!(". THE NOISE IS DOWN TO {:.0}% OF THE FIRST NIGHT'S", 100.0 / (n as f32).sqrt()) } else { String::new() };
            self.push_log(&format!("OVERNIGHT: {name}, {} SO FAR{noise}", nights_text(n)));
        }
        let words = |(name, n): &(&str, u32)| match n {
            1 => format!("{name}, for the first time"),
            2 => format!("{name}, for the second night"),
            3 => format!("{name}, for the third night"),
            n => format!("{name}, for {n} nights now"),
        };
        if !names.is_empty() {
            let all = names.iter().map(words).collect::<Vec<_>>().join(", and ");
            body.push(format!("The instruments went on without you: {all}. The night is laid on top of any before it. OVERNIGHT shows it."));
        } else if self.progress.looks.nights.is_empty() && self.has_a_long_look() {
            body.push("The instruments had nothing to do all night. You could leave them on something: OVERNIGHT, with the name of a pulsar you have found or a planet you have measured.".into());
        }
    }

    /// PEAKS with a number.
    pub(crate) fn peaks_command(&mut self, count: usize) {
        if !self.shows_star_look() {
            return self.push_log("OVERNIGHT: OPEN A PULSAR'S NIGHTS FIRST, WITH 'OVERNIGHT' AND ITS NAME");
        }
        let s = &SHAPES[self.atlas_pick];
        let nights = self.progress.looks.nights_on(s.star);
        if self.progress.looks.has(s.star) {
            self.push_log(&format!("OVERNIGHT: {} IS ALREADY IN THE LOG", s.star));
        } else if nights == 0 {
            self.push_log("OVERNIGHT: THERE IS NOTHING TO COUNT YET. LEAVE THE ARRAY ON IT AND GET SOME SLEEP");
        } else if count > s.peaks.len() {
            self.push_log("OVERNIGHT: NOT THAT MANY. ANOTHER NIGHT MOVES THE NOISE ABOUT. IT NEVER MOVES THE STAR");
        } else if count < s.peaks.len() {
            self.push_log("OVERNIGHT: THERE IS MORE IN IT THAN THAT. LOOK ALL THE WAY ALONG, OR GIVE IT ANOTHER NIGHT");
        } else {
            self.progress.looks.shapes.push(s.star.into());
            self.progress.looks.star = None;
            let beats = thousands(nights as f64 * SLEEP_SEC / ATLAS[self.atlas_pick].period_sec as f64);
            let peaks = if count == 1 { "One peak".to_string() } else { format!("{count} peaks") };
            self.push_log(&format!("OVERNIGHT: PSR {}, {}. ITS OWN AND NO OTHER'S", s.star, peaks.to_uppercase()));
            let why = format!("No two of its beats are alike. Any one of them could be anybody's. But lay {beats} on top of each other and this is what you get, and it will be the same next year. They call it a fingerprint.");
            self.finish_look(&format!("PSR {}", s.star), &peaks, s.story, &why);
        }
    }

    /// HEAT with a temperature in degrees Celsius, or NONE.
    pub(crate) fn heat_command(&mut self, word: &str) {
        let celsius = match (word.to_uppercase().as_str(), word.parse::<f32>()) {
            ("NONE", _) => None,
            (_, Ok(c)) if c.is_finite() => Some(c),
            _ => return self.push_log("ERR: USE HEAT <DEGREES C>, OR HEAT NONE IF THERE IS NO DIP"),
        };
        if !self.shows_planet_look() {
            return self.push_log("OVERNIGHT: OPEN A PLANET'S NIGHTS FIRST, WITH 'OVERNIGHT' AND ITS NAME");
        }
        let f = &FAR_SIDES[self.progress.hunt.star];
        let nights = self.progress.looks.nights_on(f.planet);
        if self.progress.looks.has(f.planet) {
            return self.push_log(&format!("OVERNIGHT: {} IS ALREADY IN THE LOG", f.planet));
        }
        if nights == 0 {
            return self.push_log("OVERNIGHT: THERE IS NOTHING TO READ YET. LEAVE THE PHOTOMETER ON IT AND GET SOME SLEEP");
        }
        let limit_c = f.hidden_k(nights) - ZERO_C;
        let why = "When a planet goes behind its star, all that goes missing is the planet's own warmth.";
        match (f.can_be_seen(), celsius) {
            (true, None) => self.push_log("OVERNIGHT: SOMETHING GOES OUT WHEN IT PASSES BEHIND, ONCE EVERY ORBIT. IT CAN BE MEASURED"),
            (false, Some(_)) => self.push_log("OVERNIGHT: A NUMBER NEEDS A DIP TO COME FROM. WHERE IS IT?"),
            (true, Some(c)) if (c + ZERO_C) > f.day_k * (1.0 + TOLERANCE) => {
                self.push_log("OVERNIGHT: SOMETHING THAT HOT WOULD LEAVE A DEEPER DIP. YOUR LINE IS TOO LOW");
            }
            (true, Some(c)) if (c + ZERO_C) < f.day_k * (1.0 - TOLERANCE) => {
                self.push_log("OVERNIGHT: THE DIP IS DEEPER THAN THAT. YOUR LINE IS TOO HIGH");
            }
            (false, None) if nights < SURE_NIGHTS => {
                self.push_log(&format!("OVERNIGHT: TOO SOON TO SAY. ANYTHING UP TO {limit_c:.0} C COULD STILL BE HIDING IN THAT NOISE. GIVE IT ANOTHER NIGHT"));
            }
            (true, Some(mine)) => {
                self.progress.known.note(format!("heat {}", f.planet), mine);
                let c = f.day_c();
                self.progress.looks.warm.push(f.planet.into());
                self.progress.looks.planet = None;
                self.push_log(&format!("OVERNIGHT: {}, ABOUT {c:.0} C BY DAY", f.planet));
                self.finish_look(f.planet, &format!("About {c:.0} degrees"), f.story, why);
            }
            (false, None) => {
                self.progress.looks.cool.push(f.planet.into());
                self.progress.looks.planet = None;
                self.push_log(&format!("OVERNIGHT: {}, NO DIP IN {}. COOLER THAN {limit_c:.0} C", f.planet, nights_text(nights)));
                let why = format!("{why} After {} you would have seen anything hotter than {limit_c:.0} degrees. That isn't a temperature. It is what is left when the others have been ruled out.", nights_text(nights).to_lowercase());
                self.finish_look(f.planet, &format!("Cooler than {limit_c:.0} degrees"), f.story, &why);
            }
        }
    }

    fn finish_look(&mut self, kicker: &str, title: &str, story: &str, why: &str) {
        self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
        self.card = Some(Card::new(kicker, title, &[why, story], "CARRY ON"));
        self.autosave();
    }

    /// The key on the atlas and on F3 that opens the page.
    pub(crate) fn look_button(&mut self, ui: &mut egui::Ui, name: &str) {
        let looks = &self.progress.looks;
        let verb = if pulsars::find(name).is_some() { "LISTEN" } else { "WATCH IT" };
        let label = match looks.nights_on(name) {
            _ if looks.has(name) => "THE NIGHTS SPENT ON IT".to_string(),
            0 => format!("{verb} ALL NIGHT"),
            n => format!("{verb} ALL NIGHT  {n} SO FAR"),
        };
        if ui.button(mono(label, 11.0, TEXT)).on_hover_text("Leave the instruments on it while you sleep").clicked() {
            self.open_look(name);
        }
    }

    /// The part of the side panel that both pages share. Returns whether an answer can be given.
    fn look_heading(&mut self, ui: &mut egui::Ui, list: usize, name: &'static str) -> bool {
        let (known, total) = if list == 0 { (&self.progress.pulsars, ATLAS.len()) } else { (&self.progress.planets, STARS.len()) };
        let read = known.iter().filter(|n| self.progress.looks.has(n)).count();
        ui.label(mono(format!("READ OVERNIGHT  {read}/{total}"), 11.0, AMBER));
        let chips: Vec<&'static str> = (0..total).map(|k| name_of(list, k)).filter(|n| known.iter().any(|k| k == n)).collect();
        ui.horizontal_wrapped(|ui| {
            for other in chips {
                let text = mono(other, 11.0, if self.progress.looks.has(other) { GREEN } else { TEXT });
                if ui.selectable_label(other == name, text).clicked() && other != name {
                    self.open_look(other);
                }
            }
        });
        ui.add_space(4.0);
        let nights = self.progress.looks.nights_on(name);
        ui.label(prose(name, 25.0, TEXT));
        let so_far = if nights == 0 { "NO NIGHTS YET".to_string() } else { format!("{} SO FAR", nights_text(nights)) };
        ui.label(mono(so_far, 12.0, GREEN));
        let done = self.progress.looks.has(name);
        if !done {
            let slot = if list == 0 { &self.progress.looks.star } else { &self.progress.looks.planet };
            let left_on = slot.as_deref() == Some(name);
            if big_button(ui, if left_on { "RUNS WHENEVER YOU SLEEP" } else { "LEAVE IT RUNNING TONIGHT" }, !left_on) {
                self.execute_command(&format!("OVERNIGHT {name}"));
            }
            if left_on && nights == 0 {
                ui.label(prose("Now go to bed. REST, when you are tired.", 14.0, TEXT));
            }
        }
        ui.add_space(4.0);
        nights > 0 && !done
    }

    /// The atlas while it shows the nights spent on one pulsar.
    pub(crate) fn draw_star_look(&mut self, ui: &mut egui::Ui) {
        let k = self.atlas_pick;
        let s = &SHAPES[k];
        let nights = self.progress.looks.nights_on(s.star);
        let (main, mut side) = split(ui, 330.0);
        let mut left = ui.new_child(egui::UiBuilder::new().max_rect(main));
        let beats = thousands(nights as f64 * SLEEP_SEC / ATLAS[k].period_sec as f64);
        left.label(mono(format!("ONE BEAT OF {}: {beats} BEATS LAID ON TOP OF EACH OTHER", s.star), 11.5, TEXT));
        let (rect, response) = left.allocate_exact_size(left.available_size(), egui::Sense::hover());
        let p = left.painter_at(rect);
        let g = Graph {
            r: Rect::from_min_max(rect.min + Vec2::new(46.0, 18.0), rect.max - Vec2::new(12.0, 40.0)),
            x: (0.0, 1.0),
            y: (-0.4, 1.2),
        };
        p.rect_filled(g.r, 0.0, WELL);
        g.rule_x(&p, 0.1, 5);
        g.rule_y(&p, 0.2);
        small(&p, rect.left_top(), Align2::LEFT_TOP, "TALLEST = 1", DIM);
        small(&p, g.r.center_bottom() + Vec2::new(0.0, 22.0), Align2::CENTER_TOP, "PART OF ONE TURN", DIM);
        if nights == 0 {
            nothing_yet(&p, g.r);
        } else {
            let clear = CLEAR * BEAT_NOISE / (nights as f32).sqrt();
            noise_line(&p, &g, clear, "BELOW THIS IT MAY ONLY BE NOISE");
            let trace: Vec<Pos2> = beat(k, nights).iter().enumerate().map(|(b, v)| g.at((b as f32 + 0.5) / BEAT_BINS as f32, *v)).collect();
            p.add(egui::Shape::line(trace, Stroke::new(1.6, GREEN)));
            if let Some(pos) = response.hover_pos().filter(|pos| g.r.contains(*pos)) {
                p.vline(pos.x, g.r.y_range(), Stroke::new(1.0, AMBER.gamma_multiply(0.6)));
            }
        }

        egui::ScrollArea::vertical().auto_shrink(false).show(&mut side, |ui| {
            let ready = self.look_heading(ui, 0, s.star);
            if self.progress.looks.has(s.star) {
                let n = s.peaks.len();
                ui.label(mono(if n == 1 { "ONE PEAK".into() } else { format!("{n} PEAKS") }, 12.0, GREEN));
                ui.label(prose(s.story, 15.0, TEXT));
            } else {
                ui.label(prose("Every beat of a pulsar is different. The average of thousands is always the same, and no two stars have the same one. How many peaks has this?", 14.0, TEXT));
                ui.label(prose("The dashed line comes down each night. Twice as clear takes four times as long.", 14.0, TEXT));
                ui.add_space(4.0);
                ui.label(mono("HOW MANY PEAKS?", 11.0, DIM));
                ui.horizontal(|ui| {
                    for n in 1..=6 {
                        if ui.selectable_label(self.progress.looks.guess_peaks == Some(n), mono(format!(" {n} "), 14.0, TEXT)).clicked() {
                            self.progress.looks.guess_peaks = Some(n);
                        }
                    }
                });
                let guess = self.progress.looks.guess_peaks;
                if big_button(ui, "RECORD THIS SHAPE", ready && guess.is_some()) {
                    self.execute_command(&format!("PEAKS {}", guess.unwrap_or(1)));
                }
            }
            ui.add_space(8.0);
            if ui.button(mono("BACK TO THE MAP", 11.0, TEXT)).clicked() {
                self.progress.looks.star_page = false;
            }
        });
    }

    /// F3 while it shows the nights spent on one planet.
    pub(crate) fn draw_planet_look(&mut self, ui: &mut egui::Ui) {
        let k = self.progress.hunt.star;
        let f = &FAR_SIDES[k];
        let nights = self.progress.looks.nights_on(f.planet);
        let done = self.progress.looks.has(f.planet);
        let (main, mut side) = split(ui, 330.0);
        let mut left = ui.new_child(egui::UiBuilder::new().max_rect(main));
        let orbits = nights as f64 * ORBITS_A_NIGHT;
        left.label(mono(format!("{} WHILE ITS PLANET IS BEHIND IT: {orbits:.0} ORBITS LAID ON TOP OF EACH OTHER", STARS[k].name), 11.5, TEXT));
        let (rect, response) = left.allocate_exact_size(left.available_size(), egui::Sense::hover());
        let p = left.painter_at(rect);
        let g = Graph {
            r: Rect::from_min_max(rect.min + Vec2::new(52.0, 18.0), rect.max - Vec2::new(12.0, 40.0)),
            x: (-0.25, 0.25),
            y: (-3200.0, 1000.0),
        };
        p.rect_filled(g.r, 0.0, WELL);
        g.rule_x(&p, 0.05, 5);
        g.rule_y(&p, 500.0);
        small(&p, rect.left_top(), Align2::LEFT_TOP, "MILLIONTHS OF ITS LIGHT", DIM);
        small(&p, g.r.center_bottom() + Vec2::new(0.0, 22.0), Align2::CENTER_TOP, "PART OF ONE ORBIT, BEFORE AND AFTER THE MIDDLE OF THE FAR SIDE", DIM);
        // From the first touch to the last, as when it crosses in front
        for x in [-0.085, 0.085] {
            let ends = [Pos2::new(g.at(x, 0.0).x, g.r.top()), Pos2::new(g.at(x, 0.0).x, g.r.bottom())];
            p.extend(egui::Shape::dashed_line(&ends, Stroke::new(1.0, DIM), 4.0, 5.0));
        }
        small(&p, Pos2::new(g.at(0.0, 0.0).x, g.r.top() + 8.0), Align2::CENTER_TOP, "BEHIND THE STAR", DIM);
        let guess = self.progress.looks.guess_c;
        if nights == 0 {
            nothing_yet(&p, g.r);
        } else {
            for (b, v) in light(k, nights).iter().enumerate() {
                let x = orbit_part(b);
                let error = LIGHT_NOISE / (nights as f32).sqrt();
                p.vline(g.at(x, 0.0).x, g.at(x, v + error).y..=g.at(x, v - error).y, Stroke::new(1.0, GREEN.gamma_multiply(0.45)));
                p.circle_filled(g.at(x, *v), 2.6, GREEN);
            }
            let shown = if done { f.can_be_seen().then_some(f.day_k) } else { guess.map(|c| c + ZERO_C) };
            if let Some(kelvin) = shown {
                let dip = -f.dip(kelvin);
                let line = [(-0.25, 0.0), (-0.085, 0.0), (-0.07, dip), (0.07, dip), (0.085, 0.0), (0.25, 0.0)].map(|(x, y)| g.at(x, y));
                p.add(egui::Shape::line(line.to_vec(), Stroke::new(1.6, AMBER)));
            }
            if let Some(pos) = response.hover_pos().filter(|pos| g.r.contains(*pos)) {
                p.hline(g.r.x_range(), pos.y, Stroke::new(1.0, AMBER.gamma_multiply(0.5)));
            }
        }

        egui::ScrollArea::vertical().auto_shrink(false).show(&mut side, |ui| {
            let ready = self.look_heading(ui, 1, f.planet);
            if nights > 0 {
                let limit = f.hidden_k(nights) - ZERO_C;
                ui.label(mono(format!("ANYTHING HOTTER THAN {limit:.0} °C WOULD SHOW BY NOW"), 10.5, BLUE));
            }
            if done {
                let line = if f.can_be_seen() { format!("ABOUT {:.0} °C BY DAY", ((f.day_k - ZERO_C) / 10.0).round() * 10.0) } else { "NO DIP. NOT HOT".into() };
                ui.label(mono(line, 12.0, GREEN));
                ui.label(prose(f.story, 15.0, TEXT));
            } else {
                ui.label(prose("You know it by its shadow. Half an orbit later it goes behind the star, and all that goes missing is its own warmth. A hot world leaves a small dip. A cool one leaves none.", 14.0, TEXT));
                ui.add_space(4.0);
                ui.label(mono("HOW HOT IS ITS DAY?", 11.0, DIM));
                ui.spacing_mut().slider_width = 190.0;
                let mut c = guess.unwrap_or(0.0);
                if ui.add(egui::Slider::new(&mut c, 0.0..=1800.0).suffix(" °C").fixed_decimals(0)).changed() {
                    self.progress.looks.guess_c = Some(c);
                }
                ui.label(prose("Move the amber line to the floor of the dip, if there is one.", 14.0, TEXT));
                if big_button(ui, "RECORD THIS HEAT", ready && guess.is_some()) {
                    self.execute_command(&format!("HEAT {c:.0}"));
                }
                if big_button(ui, "THERE IS NO DIP", ready) {
                    self.execute_command("HEAT NONE");
                }
            }
            ui.add_space(8.0);
            if ui.button(mono("BACK TO ITS SHADOW", 11.0, TEXT)).clicked() {
                self.progress.looks.planet_page = false;
            }
        });
    }

    /// What the open page draws, for the chart recorder.
    pub(crate) fn look_trace(&self) -> Option<(&'static str, &'static str, Vec<f32>)> {
        let (list, k) = match self.inst.mode {
            InstrumentMode::PulsarAtlas if self.shows_star_look() => (0, self.atlas_pick),
            InstrumentMode::TransitPhotometer if self.shows_planet_look() => (1, self.progress.hunt.star),
            _ => return None,
        };
        let nights = self.progress.looks.nights_on(name_of(list, k));
        if nights == 0 {
            return None;
        }
        Some(if list == 0 { (name_of(0, k), "ONE BEAT", beat(k, nights)) } else { (name_of(1, k), "HALF AN ORBIT", light(k, nights)) })
    }
}

fn nothing_yet(p: &egui::Painter, r: Rect) {
    p.text(r.center() - Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, "Nothing yet", FontId::proportional(24.0), TEXT);
    p.text(r.center() + Vec2::new(0.0, 16.0), Align2::CENTER_CENTER, "This takes longer than anybody can sit still.", FontId::proportional(15.0), DIM);
}

fn noise_line(p: &egui::Painter, g: &Graph, y: f32, words: &str) {
    let ends = [g.at(g.x.0, y), g.at(g.x.1, y)];
    let ink: Color32 = AMBER.gamma_multiply(0.7);
    p.extend(egui::Shape::dashed_line(&ends, Stroke::new(1.0, ink), 6.0, 5.0));
    small(p, ends[1] - Vec2::new(8.0, 4.0), Align2::RIGHT_BOTTOM, words, ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a careful eye counts: tops above the dashed line, with a clear drop between any two.
    fn count_peaks(star: usize, nights: u32) -> usize {
        let trace = beat(star, nights);
        let sigma = BEAT_NOISE / (nights as f32).sqrt();
        let (mut count, mut top, mut low, mut climbing) = (0, 0.0_f32, 0.0_f32, true);
        for v in trace {
            if climbing {
                top = top.max(v);
                if v < top - 3.0 * sigma && top > CLEAR * sigma {
                    (count, low, climbing) = (count + 1, v, false);
                }
            } else {
                low = low.min(v);
                if v > low + 3.0 * sigma && v > CLEAR * sigma {
                    (top, climbing) = (v, true);
                }
            }
            if climbing && v < CLEAR * sigma {
                top = v;
            }
        }
        count
    }

    #[test]
    fn the_tables_match_the_atlas_and_f3() {
        assert!(SHAPES.iter().zip(ATLAS).all(|(s, p)| s.star == p.name) && SHAPES.len() == ATLAS.len());
        assert!(FAR_SIDES.iter().zip(STARS).all(|(f, s)| f.planet == s.planet) && FAR_SIDES.len() == STARS.len());
    }

    #[test]
    fn a_few_nights_are_enough_to_count_every_star_and_one_is_not() {
        for (k, s) in SHAPES.iter().enumerate() {
            assert_eq!(count_peaks(k, 4), s.peaks.len(), "{} after 4 nights", s.star);
        }
        let early = SHAPES.iter().enumerate().filter(|(k, s)| count_peaks(*k, 1) == s.peaks.len()).count();
        assert!((8..13).contains(&early), "{early} of 13 can be told after one night");
    }

    #[test]
    fn noise_falls_with_the_root_of_the_nights() {
        for nights in [1, 4, 16] {
            let mean_square = (0..4000).map(|b| noise("ANY", nights, b).powi(2)).sum::<f32>() / 4000.0;
            assert!((mean_square * nights as f32 - 1.0).abs() < 0.1, "{nights}: {mean_square}");
        }
    }

    #[test]
    fn hot_worlds_dip_as_deep_as_they_are_hot_and_cool_ones_not_at_all() {
        for (k, f) in FAR_SIDES.iter().enumerate() {
            let dip = f.dip(f.day_k);
            assert_eq!(f.can_be_seen(), dip > 200.0, "{} is neither one thing nor the other: {dip}", f.planet);
            assert!(dip < 3000.0, "{} runs off the graph", f.planet);
            assert!(f.hidden_k(4) < f.hidden_k(1));
            for nights in [2, 3, 6] {
                // Read off as a player would: the floor against what lies outside it.
                let trace = light(k, nights);
                let mean = |inside: bool| {
                    let v: Vec<f32> = trace.iter().enumerate().filter(|(b, _)| hidden(orbit_part(*b)) == if inside { 1.0 } else { 0.0 }).map(|(_, v)| *v).collect();
                    v.iter().sum::<f32>() / v.len() as f32
                };
                let read = mean(false) - mean(true);
                if f.can_be_seen() {
                    let kelvin = (200..3000).map(|t| t as f32).find(|t| f.dip(*t) > read).unwrap();
                    assert!((kelvin / f.day_k - 1.0).abs() < TOLERANCE, "{} read as {kelvin} after {nights}", f.planet);
                } else {
                    assert!(read < 205.0 / (nights as f32).sqrt(), "{} seems to dip by {read}", f.planet);
                }
            }
        }
    }
}
