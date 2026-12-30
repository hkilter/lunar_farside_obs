//! The Moon's breath. A sniffer hung outside sorts the almost-nothing above the ground by weight. The
//! player names the gases, and finds out how many atoms are the Moon's and how many are the station's.
//!
//! Apollo 17 left such an instrument, and it was only good by night: by day everything warm gave off gas
//! and drowned the rest. The helium, the total and the argon that rises before the Sun does are roughly
//! as it found them. Argon's lowest point is set higher than the real one, so that it can be read.
//!
//! Hours here are as in `shelf`: a minute at the desk is an hour, and a night in the bunk is a day of
//! kettles and doors, but eight hours of sniffing.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::faces::{small, Graph};
use crate::ninth::Stage as Last;
use crate::observatory::daedalus_next_change_sec;
use crate::rest::HOURS;
use crate::screens::{big_button, split};
use crate::seventh::KETTLE;
use crate::story::Card;
use crate::theme::*;
use crate::types::InstrumentMode;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use serde::{Deserialize, Serialize};

/// Everything is counted in thousands of atoms to the cubic centimetre.
const HELIUM_K: f32 = 40.0;
const NEON_K: f32 = 22.0;
const ARGON_K: f32 = 3.0;
const ARGON_AT_DAWN_K: f32 = 30.0;
/// How long before sunrise the argon begins to come.
const RISE_DAYS: f64 = 1.5;
const NIGHT_DAYS: f64 = 14.77;
/// What a usual day's kettles and doors put into the air, on average, and what a visitor does.
const WATER_K: f32 = 12.0;
const NITROGEN_K: f32 = 7.0;
const VISIT_K: f32 = 3.0;

const HELIUM: u32 = 4;
const WATER: u32 = 18;
const NEON: u32 = 20;
const NITROGEN: u32 = 28;
const ARGON: u32 = 40;
/// Those that belong to the Moon.
const MOONS: [u32; 3] = [HELIUM, NEON, ARGON];

/// What the player can call a peak: name, what one is made of, and its weight.
const GASES: [(&str, &str, u32); 9] = [
    ("HYDROGEN", "H H", 2),
    ("HELIUM", "He", HELIUM),
    ("METHANE", "C H H H H", 16),
    ("WATER", "H H O", WATER),
    ("NEON", "Ne", NEON),
    ("NITROGEN", "N N", NITROGEN),
    ("OXYGEN", "O O", 32),
    ("ARGON", "Ar", ARGON),
    ("CARBON DIOXIDE", "C O O", 44),
];

/// Weights on the scale, and points to each.
const HEAVIEST: u32 = 46;
const PER_WEIGHT: u32 = 4;
const PEAK_WIDTH: f32 = 0.28;
/// Random error of one point after one sweep, which takes an hour, and the sweeps that are kept.
const NOISE_K: f32 = 2.5;
const MOST_SWEEPS: u32 = 48;
/// How far above its own error a peak must stand before it can be named.
const CLEAR: f32 = 3.5;
/// How far a sum may be off: so much, or this share of it.
const TOLERANCE_K: f32 = 2.0;
const TOLERANCE_PART: f32 = 0.03;

/// Hours of the day at which the kettle boils and Perdix's door opens. And one that is nobody's.
const KETTLES: [f64; 4] = [7.0, 10.5, 16.0, 20.5];
const DOORS: [f64; 2] = [9.0, 17.5];
const VISITS: [f64; 1] = [2.8];
const DAY_H: f64 = 24.0;
const CHECK_SEC: f32 = 10.0;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Air {
    /// The sniffer has been found.
    pub hung_out: bool,
    /// Hours of night it has had so far.
    hours: f32,
    /// Weights that have their right names.
    named: Vec<u32>,
    /// The argon when it was last measured. It depends on how near the sunrise is.
    argon_k: Option<f32>,
    /// What the player made of the sum.
    pub total_k: Option<f32>,
    /// Up to when the hours below are filled in, and when the kettle boiled, the door opened, and
    /// there was water without either.
    up_to_h: Option<f64>,
    kettles: Vec<f64>,
    doors: Vec<f64>,
    visits: Vec<f64>,
    visit_logged: bool,
    /// The water that isn't the kettle's has been noticed.
    pub second_cup: bool,
    /// F2 is showing the sniffer instead of the ground.
    #[serde(skip)]
    pub open: bool,
    #[serde(skip)]
    picked: Option<u32>,
    #[serde(skip)]
    guess_k: Option<f32>,
    #[serde(skip)]
    check_in_sec: f32,
    /// How far into the night it is, in days.
    #[serde(skip)]
    into_night: Option<f64>,
}

#[derive(Debug, PartialEq)]
enum Verdict {
    Unnamed,
    WithWater,
    WithDoor,
    WithBoth,
    Wrong,
    Right,
}

/// The argon this many days before sunrise.
fn argon_before(days: f64) -> f32 {
    ARGON_K + (ARGON_AT_DAWN_K - ARGON_K) * (-days / RISE_DAYS).exp() as f32
}

fn peak(x: f32) -> f32 {
    (-(x / PEAK_WIDTH).powi(2) / 2.0).exp()
}

/// How a puff of gas comes and goes, so many hours after it was let out.
fn puff(age_h: f64) -> f32 {
    if age_h < 0.0 { 0.0 } else { ((1.0 - (-age_h / 0.15).exp()) * (-age_h / 1.2).exp()) as f32 }
}

fn weight_of(bin: usize) -> f32 {
    bin as f32 / PER_WEIGHT as f32
}

/// Every moment between two times at which the day's clock says one of `hours`.
fn times(from: f64, to: f64, hours: &'static [f64]) -> impl Iterator<Item = f64> {
    let first = (from / DAY_H).floor() as i64;
    let last = (to / DAY_H).floor() as i64;
    (first..=last).flat_map(move |day| hours.iter().map(move |h| day as f64 * DAY_H + h)).filter(move |t| *t > from && *t <= to)
}

impl Air {
    pub fn is_waiting(&self) -> bool {
        self.hung_out && self.total_k.is_none()
    }

    fn sweeps(&self) -> u32 {
        (self.hours as u32).min(MOST_SWEEPS)
    }

    /// Fills in the hours since the last time.
    fn live(&mut self, now_h: f64, kettle_on: bool, company: bool) -> bool {
        let from = self.up_to_h.unwrap_or(now_h - DAY_H).max(now_h - DAY_H);
        if kettle_on {
            self.kettles.extend(times(from, now_h, &KETTLES));
        }
        self.doors.extend(times(from, now_h, &DOORS));
        let before = self.visits.len();
        if company {
            self.visits.extend(times(from, now_h, &VISITS));
        }
        let visited = self.visits.len() > before;
        for list in [&mut self.kettles, &mut self.doors, &mut self.visits] {
            list.retain(|t| *t > now_h - DAY_H);
        }
        self.up_to_h = Some(now_h);
        visited
    }

    fn water_k(&self) -> f32 {
        WATER_K * self.kettles.len() as f32 / KETTLES.len() as f32 + VISIT_K * self.visits.len() as f32
    }

    fn nitrogen_k(&self) -> f32 {
        NITROGEN_K * self.doors.len() as f32 / DOORS.len() as f32
    }

    fn argon_k(&self) -> f32 {
        self.argon_k.unwrap_or(ARGON_K)
    }

    fn peaks(&self) -> [(u32, f32); 5] {
        [(HELIUM, HELIUM_K), (WATER, self.water_k()), (NEON, NEON_K), (NITROGEN, self.nitrogen_k()), (ARGON, self.argon_k())]
    }

    fn moons_k(&self) -> f32 {
        HELIUM_K + NEON_K + self.argon_k()
    }

    /// The mean of all the sweeps, point by point.
    fn spectrum(&self) -> Vec<f32> {
        let n = self.sweeps();
        let peaks = self.peaks();
        (0..=(HEAVIEST * PER_WEIGHT) as usize)
            .map(|bin| {
                let one = |sweep: u32| 2.0 * ((0..3).map(|k| scatter(sweep * 1024 + bin as u32 * 4 + k + 510_000)).sum::<f32>() - 1.5);
                let noise = NOISE_K * (0..n).map(one).sum::<f32>() / n.max(1) as f32;
                noise + peaks.iter().map(|(w, k)| k * peak(weight_of(bin) - *w as f32)).sum::<f32>()
            })
            .collect()
    }

    /// The height of a peak at `weight`, and how far that may be off.
    fn read(&self, spectrum: &[f32], weight: u32) -> (f32, f32) {
        let near = |bin: &usize| (weight_of(*bin) - weight as f32).abs() < 1.0;
        let shape = |bin: usize| peak(weight_of(bin) - weight as f32);
        let whole: f32 = (0..spectrum.len()).filter(near).map(|b| shape(b).powi(2)).sum();
        let height = (0..spectrum.len()).filter(near).map(|b| shape(b) * spectrum[b]).sum::<f32>() / whole;
        (height, NOISE_K / (self.sweeps().max(1) as f32 * whole).sqrt())
    }

    /// Something stands clear of the noise at this weight.
    fn stands(&self, spectrum: &[f32], weight: u32) -> bool {
        let (height, error) = self.read(spectrum, weight);
        self.sweeps() > 0 && height > CLEAR * error && self.peaks().iter().any(|(w, k)| *w == weight && *k > 0.5)
    }

    fn judge(&self, k: f32) -> Verdict {
        let moon = self.moons_k();
        let near = |sum: f32| (k - sum).abs() <= TOLERANCE_K.max(sum * TOLERANCE_PART);
        let (water, nitrogen) = (self.water_k(), self.nitrogen_k());
        if MOONS.iter().any(|w| !self.named.contains(w)) {
            Verdict::Unnamed
        } else if near(moon) {
            Verdict::Right
        } else if near(moon + water + nitrogen) {
            Verdict::WithBoth
        } else if near(moon + water) {
            Verdict::WithWater
        } else if near(moon + nitrogen) {
            Verdict::WithDoor
        } else {
            Verdict::Wrong
        }
    }
}

fn counted_card(k: f32) -> Card {
    Card::new(
        "THE MOON'S BREATH",
        "Almost nothing",
        &[
            &format!("{k:.0} thousand atoms in a space the size of a sugar lump. In the galley, the same sugar lump holds about twenty-five million million million. They hardly ever meet. Each one goes up, and comes down again, and might as well be the only one there is."),
            "The helium blew here from the Sun, and so did most of the neon. The argon is the Moon's own. It was potassium once, deep in the rock, and every so often some of it gets out. At night it settles on the cold ground like frost, and it's up again before the Sun is.",
            "All of it together, the whole way round, weighs less than ten tonnes. You have been here a while with a kettle and a door, and you've already made a difference. You think about that for a moment, and then you breathe out, carefully.",
        ],
        "BREATHE IN",
    )
}

fn second_cup_card() -> Card {
    Card::new(
        "WATER",
        "Not the kettle",
        &[
            "It rises, and goes away again over an hour or two, as it does after every kettle. But the galley had nothing on.",
            "The Moon has no water to spare for this. All the water the sniffer has ever caught came out of this station, with somebody's tea.",
            "It's a small one. It's just about one mug.",
        ],
        "LEAVE THE LIGHT ON",
    )
}

impl LunarTerminalApp {
    fn air_hours(&self) -> f64 {
        self.days_here() * DAY_H
    }

    /// Measures the argon again, if it is night.
    fn look_at_the_night(&mut self) {
        let left = (!self.truth.is_day()).then(|| daedalus_next_change_sec(self.truth.sun_time()) / 86_400.0);
        let air = &mut self.progress.air;
        air.check_in_sec = CHECK_SEC;
        air.into_night = left.map(|days| (NIGHT_DAYS - days).clamp(0.0, NIGHT_DAYS));
        if let Some(days) = left {
            air.argon_k = Some(argon_before(days));
        }
    }

    pub(crate) fn update_air(&mut self, dt: f32) {
        if !self.campaign.chapter_completed[2] || self.progress.ninth.is_silent() {
            return;
        }
        if !self.progress.air.hung_out {
            if self.card.is_some() {
                return;
            }
            self.progress.air.hung_out = true;
            self.push_log("SEISMIC: BEHIND THE RECORDER ON F2 IS A STEEL BOX MARKED 'NOSE', IN MARIT'S HAND. PERDIX HAS HUNG IT OUTSIDE. 'SNIFF' SHOWS WHAT IT SMELLS, WHICH IS ALMOST NOTHING");
        }
        self.progress.air.check_in_sec -= dt;
        if self.progress.air.check_in_sec <= 0.0 {
            self.look_at_the_night();
        }
        if !self.truth.is_day() {
            self.progress.air.hours += dt / 60.0;
        }
        self.live_and_breathe();
    }

    fn live_and_breathe(&mut self) {
        let now = self.air_hours();
        let kettle_on = !self.is_off(KETTLE);
        let company = self.progress.ninth.stage >= Last::Morning;
        let air = &mut self.progress.air;
        if air.live(now, kettle_on, company) && !air.visit_logged {
            air.visit_logged = true;
            self.push_log("SNIFFER: WATER, A LITTLE. THE GALLEY SAYS IT WASN'T THEM");
        }
    }

    /// The sniffer has had a night to itself, if any of it was dark.
    pub(crate) fn air_after_sleep(&mut self, was_day: bool, body: &mut Vec<String>) {
        if !self.progress.air.hung_out || was_day && self.truth.is_day() {
            return;
        }
        self.progress.air.hours += HOURS as f32;
        self.look_at_the_night();
        self.live_and_breathe();
        if self.progress.air.total_k.is_none() {
            body.push("The sniffer had eight quiet hours, and has made eight more sweeps. SNIFF shows them.".into());
        }
    }

    /// SNIFF, alone, with a weight and a gas, or with WATER.
    pub(crate) fn sniff_command(&mut self, args: &[&str]) {
        if !self.progress.air.hung_out {
            return self.push_log("SNIFFER: YOU HAVEN'T COME ACROSS ONE YET. THERE'S TIME, AFTER CHAPTER 3");
        }
        let weight = args.first().and_then(|w| w.parse::<u32>().ok());
        match (weight, args.len()) {
            (_, 0) => {}
            (Some(weight), 2..) => self.name_a_peak(weight, &args[1..].join(" ").to_uppercase()),
            (None, 1) if args[0].eq_ignore_ascii_case("WATER") => self.look_at_the_water(),
            _ => return self.push_log("ERR: USE SNIFF, SNIFF <WEIGHT> <GAS> OR SNIFF WATER"),
        }
        self.look_at_the_night();
        self.switch_mode(InstrumentMode::Seismometer);
        self.progress.air.open = true;
    }

    fn look_at_the_water(&mut self) {
        let air = &mut self.progress.air;
        if air.visits.is_empty() || air.second_cup {
            let say = if air.second_cup {
                "SNIFFER: ABOUT ONE MUG, WITH THE KETTLE OFF. IT'S IN THE LOG"
            } else if air.kettles.is_empty() {
                "SNIFFER: NO WATER AT ALL, NOW THAT THE KETTLE IS OFF. IT WAS ONLY EVER YOU"
            } else {
                "SNIFFER: IT COMES EVERY TIME THE GALLEY CIRCUIT DOES. THAT IS YOU, MAKING TEA"
            };
            return self.push_log(say);
        }
        air.second_cup = true;
        self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
        self.push_log("SNIFFER: WATER, ABOUT ONE MUG. THE GALLEY CIRCUIT WAS OFF. NOT LOGGED AS A LEAK");
        self.card = Some(second_cup_card());
    }

    fn name_a_peak(&mut self, weight: u32, name: &str) {
        let Some((name, _, true_weight)) = GASES.iter().find(|(n, ..)| *n == name) else {
            return self.push_log(&format!("SNIFFER: '{name}' ISN'T ON THE CARD IN THE LID"));
        };
        let air = &mut self.progress.air;
        let spectrum = air.spectrum();
        if !air.stands(&spectrum, weight) {
            return self.push_log(&format!("SNIFFER: NOTHING STANDS CLEAR OF THE NOISE AT {weight}. GIVE IT MORE SWEEPS. A NIGHT'S SLEEP IS EIGHT"));
        }
        air.picked = Some(weight);
        if weight != *true_weight {
            return self.push_log(&format!("SNIFFER: ONE {name} WEIGHS {true_weight}, AND THIS WEIGHS {weight}"));
        }
        if !air.named.contains(&weight) {
            air.named.push(weight);
        }
        self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
        self.push_log(&format!("SNIFFER: {weight} IS {name}"));
    }

    /// AIR with thousands of atoms.
    pub(crate) fn air_command(&mut self, k: f32) {
        if !self.progress.air.hung_out {
            return self.push_log("SNIFFER: YOU HAVEN'T COME ACROSS ONE YET. THERE'S TIME, AFTER CHAPTER 3");
        }
        if let Some(k) = self.progress.air.total_k {
            return self.push_log(&format!("SNIFFER: THE MOON'S AIR IS IN THE BOOK, {k:.0} THOUSAND ATOMS TO THE CUBIC CENTIMETRE"));
        }
        let say = match self.progress.air.judge(k) {
            Verdict::Unnamed => "SNIFFER: NOT EVERY PEAK HAS A NAME YET. THERE IS A SMALL ONE, FAR TO THE RIGHT, THAT TAKES TIME".into(),
            Verdict::WithBoth => "SNIFFER: THAT IS EVERYTHING OUT THERE. BUT YOU LIVE HERE. SOME OF IT COMES AFTER THE KETTLE, AND SOME AFTER THE DOOR".into(),
            Verdict::WithWater => "SNIFFER: THERE IS TEA IN THAT. LOOK WHEN THE WATER COMES, AND WHAT CAME JUST BEFORE IT".into(),
            Verdict::WithDoor => "SNIFFER: SOME OF THAT IS OUT OF THE STATION. LOOK WHAT THE NITROGEN COMES AFTER".into(),
            Verdict::Wrong => "SNIFFER: THAT ISN'T WHAT THE MOON'S OWN PEAKS ADD UP TO".into(),
            Verdict::Right => {
                self.progress.known.note("air", k);
                let k = self.progress.air.moons_k().round();
                self.progress.air.total_k = Some(k);
                self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
                self.card = Some(counted_card(k));
                format!("SNIFFER: {k:.0} THOUSAND ATOMS TO THE CUBIC CENTIMETRE, AND EVERY ONE THE MOON'S OWN")
            }
        };
        self.push_log(&say);
    }

    /// The way in from F2.
    pub(crate) fn draw_air_shelf(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(mono(format!("SNIFFER  {} SWEEPS", self.progress.air.sweeps()), 11.0, AMBER));
            if ui.small_button(mono("WHAT IS IN THE AIR", 10.5, TEXT)).clicked() {
                self.execute_command("SNIFF");
            }
        });
    }

    /// F2 while it shows the sniffer.
    pub(crate) fn draw_air(&mut self, ui: &mut egui::Ui) {
        let (main, mut side) = split(ui, 330.0);
        let night = self.progress.air.into_night.is_some();
        let sweeps = self.progress.air.sweeps();
        let mut left = ui.new_child(egui::UiBuilder::new().max_rect(main));
        let state = match (night, sweeps) {
            (false, _) => "SHUT UNTIL SUNSET".into(),
            (_, 0) => "FIRST SWEEP UNDER WAY".into(),
            (_, 1) => "1 SWEEP".into(),
            (_, n) => format!("{n} SWEEPS"),
        };
        left.label(mono(format!("THE AIR OUTSIDE, SORTED BY WEIGHT. {state}"), 11.5, TEXT));
        let (rect, _) = left.allocate_exact_size(left.available_size(), egui::Sense::hover());
        let h = rect.height();
        let row = |top: f32, bottom: f32| Rect::from_min_max(Pos2::new(rect.left() + 44.0, rect.top() + top), Pos2::new(rect.right() - 12.0, rect.top() + bottom));
        self.draw_weights(&mut left, row(6.0, h * 0.44 - 24.0));
        self.draw_day(&mut left, row(h * 0.44 + 14.0, h * 0.74 - 22.0));
        self.draw_marits_roll(&left, row(h * 0.74 + 14.0, h - 26.0));

        egui::ScrollArea::vertical().auto_shrink(false).show(&mut side, |ui| {
            if let Some(k) = self.progress.air.total_k {
                ui.label(mono(format!("THE MOON'S OWN AIR, {k:.0} THOUSAND ATOMS"), 11.0, GREEN));
                ui.label(prose("To the cubic centimetre. The rest is you.", 14.0, TEXT));
                ui.add_space(6.0);
            }
            if !night {
                ui.label(mono("SHUT UNTIL SUNSET", 11.0, BLUE));
                ui.label(prose("By day everything out there is warm and gives off gas, the station most of all, and nothing else can be heard over it. SUN NIGHT is for the impatient.", 14.0, TEXT));
                ui.add_space(4.0);
            }
            ui.label(mono("1. NAME THE PEAKS", 11.0, DIM));
            ui.label(prose("Click on a peak and read its weight. Then find what weighs that much. A hydrogen atom, H, weighs 1, C 12, N 14 and O 16. Helium, He, weighs 4, neon, Ne, 20 and argon, Ar, 40. Small ones need more sweeps: one for every minute at the desk, or eight for a night's sleep.", 14.0, TEXT));
            let picked = self.progress.air.picked;
            let label = match picked {
                None => "NO PEAK CHOSEN".into(),
                Some(w) => format!("WEIGHT {w}. ONE OF THESE:"),
            };
            ui.label(mono(label, 11.0, BLUE));
            let mut name = None;
            ui.horizontal_wrapped(|ui| {
                for (gas, made_of, _) in GASES {
                    if ui.add_enabled(picked.is_some(), egui::Button::new(mono(gas, 10.5, TEXT))).on_hover_text(made_of).clicked() {
                        name = Some(gas);
                    }
                }
            });
            if let (Some(gas), Some(w)) = (name, picked) {
                self.execute_command(&format!("SNIFF {w} {gas}"));
            }
            ui.add_space(4.0);
            ui.label(mono("2. HOW MUCH OF IT IS THE MOON'S?", 11.0, DIM));
            ui.label(prose("The number on a peak is thousands of atoms in a cubic centimetre, about a sugar lump. Add them up. But you live here, and you breathe and boil water. Look at the last day, under the peaks: leave out whatever came after something you did.", 14.0, TEXT));
            let counted = self.progress.air.total_k.is_some();
            ui.spacing_mut().slider_width = 180.0;
            let mut k = self.progress.air.guess_k.unwrap_or(0.0);
            if ui.add(egui::Slider::new(&mut k, 0.0..=150.0).suffix(" thousand").fixed_decimals(0)).changed() {
                self.progress.air.guess_k = Some(k);
            }
            if big_button(ui, "RECORD THE MOON'S AIR", !counted && self.progress.air.guess_k.is_some()) {
                self.execute_command(&format!("AIR {k:.0}"));
            }
            ui.add_space(8.0);
            if ui.button(mono("BACK TO THE GROUND", 11.0, TEXT)).clicked() {
                self.progress.air.open = false;
            }
        });
    }

    fn draw_weights(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter().clone();
        let air = &self.progress.air;
        let g = Graph { r, x: (0.0, HEAVIEST as f32), y: (-3.0, 46.0) };
        p.rect_filled(r, 0.0, WELL);
        g.rule_x(&p, 4.0, 4);
        g.rule_y(&p, 10.0);
        small(&p, r.left_top() + Vec2::new(6.0, 4.0), Align2::LEFT_TOP, "THOUSANDS OF ATOMS TO THE cm3", DIM);
        p.rect_stroke(r, 0.0, Stroke::new(1.0, EDGE));
        if air.sweeps() == 0 {
            let say = if air.into_night.is_some() { "A SWEEP TAKES AN HOUR. THAT IS A MINUTE, HERE" } else { "NOTHING YET. IT ONLY WORKS AT NIGHT" };
            p.text(r.center(), Align2::CENTER_CENTER, say, FontId::monospace(12.0), DIM);
            return;
        }
        let spectrum = air.spectrum();
        let line: Vec<Pos2> = spectrum.iter().enumerate().map(|(bin, v)| g.at(weight_of(bin), *v)).collect();
        p.add(egui::Shape::line(line, Stroke::new(1.5, GREEN)));
        for (weight, _) in air.peaks() {
            if !air.stands(&spectrum, weight) {
                continue;
            }
            let height = air.read(&spectrum, weight).0;
            let gas = GASES.iter().find(|(.., w)| *w == weight && air.named.contains(w)).map(|(n, ..)| *n);
            let at = g.at(weight as f32, height) - Vec2::new(0.0, 6.0);
            // Water and neon stand close together, so their names go to either side.
            let (align, aside) = match weight {
                WATER => (Align2::RIGHT_BOTTOM, 10.0),
                NEON => (Align2::LEFT_BOTTOM, -10.0),
                HELIUM => (Align2::LEFT_BOTTOM, -10.0),
                _ => (Align2::CENTER_BOTTOM, 0.0),
            };
            let at = Pos2::new(at.x + aside, at.y.max(r.top() + 30.0));
            p.text(at, align, format!("{}  {height:.1}", gas.unwrap_or("?")), FontId::monospace(11.0), if gas.is_some() { AMBER } else { TEXT });
        }
        if let Some(w) = air.picked {
            p.vline(g.at(w as f32, 0.0).x, r.y_range(), Stroke::new(1.0, AMBER.gamma_multiply(0.7)));
        }
        let response = ui.interact(r, ui.id().with("air_weights"), egui::Sense::click());
        let weight = |x: f32| (x - r.left()) / r.width() * HEAVIEST as f32;
        if let Some(pos) = response.hover_pos() {
            p.vline(pos.x, r.y_range(), Stroke::new(1.0, AMBER.gamma_multiply(0.4)));
            small(&p, Pos2::new(pos.x + 5.0, r.bottom() - 4.0), Align2::LEFT_BOTTOM, format!("{:.1}", weight(pos.x)), AMBER);
        }
        if let Some(pos) = response.interact_pointer_pos().filter(|_| response.clicked()) {
            let at = weight(pos.x);
            // The nearest peak, if one is near
            let near = air.peaks().map(|(w, _)| w).into_iter().filter(|w| air.stands(&spectrum, *w) && (*w as f32 - at).abs() < 1.0);
            let picked = near.min_by(|a, b| (*a as f32 - at).abs().total_cmp(&(*b as f32 - at).abs()));
            self.progress.air.picked = Some(picked.unwrap_or(at.round().max(1.0) as u32));
        }
    }

    /// The last day: water and nitrogen, and what the station was doing.
    fn draw_day(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter().clone();
        let now = self.air_hours();
        let air = &self.progress.air;
        let g = Graph { r, x: (-DAY_H as f32, 0.0), y: (-0.65, 1.5) };
        p.rect_filled(r, 0.0, WELL);
        g.rule_x(&p, 3.0, 3);
        let trace = |puffs: &[(&Vec<f64>, f32)], seed: u32| -> Vec<Pos2> {
            (0..=480)
                .map(|k| {
                    let ago = -DAY_H + k as f64 * DAY_H / 480.0;
                    // The noise belongs to the hour, so it moves along with the trace.
                    let hiss = 0.05 * (scatter(((now + ago + DAY_H) * 20.0) as u32 + seed) - 0.5);
                    let level: f32 = puffs.iter().map(|(list, tall)| tall * list.iter().map(|t| puff(now + ago - t)).sum::<f32>()).sum();
                    g.at(ago as f32, hiss + level)
                })
                .collect()
        };
        let name = |w: u32, known: &'static str, not: &'static str| if air.named.contains(&w) { known } else { not };
        p.add(egui::Shape::line(trace(&[(&air.doors, 0.75)], 620_000), Stroke::new(1.3, GREEN)));
        p.add(egui::Shape::line(trace(&[(&air.kettles, 1.2), (&air.visits, 0.9)], 640_000), Stroke::new(1.5, BLUE)));
        small(&p, r.left_top() + Vec2::new(6.0, 4.0), Align2::LEFT_TOP, name(WATER, "WATER, 18", "WEIGHT 18"), BLUE);
        small(&p, r.left_top() + Vec2::new(86.0, 4.0), Align2::LEFT_TOP, name(NITROGEN, "NITROGEN, 28", "WEIGHT 28"), GREEN);
        for (list, word, y) in [(&air.kettles, "GALLEY", -0.2), (&air.doors, "DOOR", -0.48)] {
            for t in list {
                let at = g.at((t - now) as f32, y);
                p.rect_filled(Rect::from_center_size(at, Vec2::new(5.0, 7.0)), 0.0, AMBER);
            }
            small(&p, Pos2::new(r.left() - 6.0, g.at(0.0, y).y), Align2::RIGHT_CENTER, word, AMBER);
        }
        p.rect_stroke(r, 0.0, Stroke::new(1.0, EDGE));
        small(&p, r.right_top() + Vec2::new(-6.0, 4.0), Align2::RIGHT_TOP, "THE LAST DAY, IN HOURS", TEXT);
        let response = ui.interact(r, ui.id().with("air_day"), egui::Sense::click());
        if let Some(pos) = response.interact_pointer_pos().filter(|_| response.clicked()) {
            let at = now - DAY_H + ((pos.x - r.left()) / r.width()) as f64 * DAY_H;
            if air.visits.iter().any(|t| (-0.6..2.5).contains(&(at - t))) {
                self.execute_command("SNIFF WATER");
            }
        }
    }

    /// A whole night that somebody sat through before: argon gets up before the Sun does.
    fn draw_marits_roll(&self, ui: &egui::Ui, r: Rect) {
        let p = ui.painter();
        let g = Graph { r, x: (0.0, NIGHT_DAYS as f32), y: (0.0, 58.0) };
        p.rect_filled(r, 0.0, WELL);
        g.rule_x(p, 2.0, 2);
        let line = |level: &dyn Fn(f64) -> f32, seed: u32| -> Vec<Pos2> {
            (0..=220).map(|k| { let day = k as f64 * NIGHT_DAYS / 220.0; g.at(day as f32, level(day) + 2.0 * (scatter(seed + k) - 0.5)) }).collect()
        };
        p.add(egui::Shape::line(line(&|_| HELIUM_K, 660_000), Stroke::new(1.0, DIM)));
        p.add(egui::Shape::line(line(&|day| argon_before(NIGHT_DAYS - day), 670_000), Stroke::new(1.5, GREEN)));
        small(p, g.at(0.15, HELIUM_K - 3.0), Align2::LEFT_TOP, "WEIGHT 4", DIM);
        small(p, g.at(0.15, ARGON_K + 3.0), Align2::LEFT_BOTTOM, "WEIGHT 40", GREEN);
        p.text(g.at(NIGHT_DAYS as f32 * 0.5, 21.0), Align2::CENTER_CENTER, "SOMETHING GETS UP BEFORE THE SUN DOES.  M.O.", FontId::monospace(11.0), Color32::from_rgb(214, 206, 180));
        if let Some(day) = self.progress.air.into_night {
            let x = g.at(day as f32, 0.0).x;
            p.vline(x, r.y_range(), Stroke::new(1.0, AMBER));
            let (align, off) = if day > NIGHT_DAYS * 0.8 { (Align2::RIGHT_CENTER, -4.0) } else { (Align2::LEFT_CENTER, 4.0) };
            small(p, Pos2::new(x + off, g.at(0.0, 33.0).y), align, "TONIGHT", AMBER);
        }
        p.rect_stroke(r, 0.0, Stroke::new(1.0, EDGE));
        small(p, r.right_top() + Vec2::new(-6.0, 4.0), Align2::RIGHT_TOP, "ONE WHOLE NIGHT, SUNSET TO SUNRISE, IN DAYS", TEXT);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    impl Air {
        /// Has been out for so many hours of night.
        pub fn after(hours: f32) -> Self {
            Self { hung_out: true, hours, ..Default::default() }
        }

        pub fn state(&self) -> (f32, usize, usize, usize) {
            (self.hours, self.named.len(), self.kettles.len(), self.visits.len())
        }

        pub fn pick(&self) -> Option<u32> {
            self.picked
        }
    }

    /// After a good night, for looking at. With company there is a whole evening to come.
    pub fn with_company(yes: bool) -> Air {
        Air { visit_logged: !yes, ..Air::after(14.0) }
    }

    fn a_day(hours: f32) -> Air {
        let mut a = Air::after(hours);
        a.live(100.0, true, false);
        a
    }

    #[test]
    fn a_night_brings_out_every_peak_and_an_hour_does_not() {
        let standing = |a: &Air| (1..HEAVIEST).filter(|w| a.stands(&a.spectrum(), *w)).collect::<Vec<_>>();
        assert!(standing(&a_day(0.5)).is_empty());
        assert!(!standing(&a_day(1.0)).contains(&ARGON));
        for hours in 10..60 {
            let a = a_day(hours as f32);
            let spectrum = a.spectrum();
            assert_eq!(standing(&a), [HELIUM, WATER, NEON, NITROGEN, ARGON], "{hours}");
            // What is written on the peaks adds up well enough to be believed.
            let mut a = a;
            a.named = MOONS.to_vec();
            let sum: f32 = MOONS.iter().map(|w| (a.read(&spectrum, *w).0 * 10.0).round() / 10.0).sum();
            assert_eq!(a.judge(sum.round()), Verdict::Right, "{hours}: {sum}");
        }
    }

    #[test]
    fn each_way_of_adding_up_is_told_apart_all_night_long() {
        for days in [0.0, 0.5, 1.5, 4.0, 14.0] {
            let mut a = a_day(20.0);
            a.argon_k = Some(argon_before(days));
            let moon = a.moons_k();
            assert_eq!(a.judge(moon), Verdict::Unnamed);
            a.named = MOONS.to_vec();
            for (k, verdict) in [
                (moon, Verdict::Right),
                (moon + NITROGEN_K, Verdict::WithDoor),
                (moon + WATER_K, Verdict::WithWater),
                (moon + WATER_K + NITROGEN_K, Verdict::WithBoth),
                (moon - a.argon_k(), Verdict::Wrong),
                (0.0, Verdict::Wrong),
                (f32::NAN, Verdict::Wrong),
            ] {
                assert_eq!(a.judge(k), verdict, "{k} with sunrise in {days} days");
            }
        }
        assert!(argon_before(0.0) > 9.0 * argon_before(10.0));
    }

    #[test]
    fn water_goes_by_the_kettle_until_somebody_else_has_some() {
        let mut a = a_day(20.0);
        assert_eq!((a.water_k(), a.nitrogen_k()), (WATER_K, NITROGEN_K));
        // However the hours are filled in, a day has four kettles.
        for k in 0..2000 {
            a.live(100.0 + k as f64 * 0.05, true, false);
            assert_eq!((a.kettles.len(), a.doors.len()), (4, 2));
        }
        // Off, it is gone within a day, and in company it isn't.
        assert!(!a.live(230.0, false, false));
        assert_eq!(a.water_k(), 0.0);
        assert!(a.live(260.0, false, true));
        assert_eq!((a.kettles.len(), a.water_k()), (0, VISIT_K));
        // Never near enough to a kettle to be taken for one
        for v in VISITS {
            assert!(KETTLES.iter().all(|k| (k - v).rem_euclid(DAY_H) > 3.0 && (v - k).rem_euclid(DAY_H) > 5.0));
        }
    }
}
