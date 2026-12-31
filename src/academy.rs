//! The academy: a short course Marit wrote for whoever came next. Each class runs on a practice
//! station of its own. The player's game waits in a box meanwhile and is put back untouched.

use crate::anomaly::AnomalyProfile;
use crate::app::LunarTerminalApp;
use crate::instruments::FOLD_MIN_SEC;
use crate::observatory::unix_now;
use crate::shell::TABS;
use crate::story::Card;
use crate::soundings::Soundings;
use crate::theme::*;
use crate::title::{menu_key, paint_sky};
use crate::transit::{PlanetHunt, Star, Verdict, ORBIT_SEC};
use crate::truth::{CelestialSource, ReferenceQuasar};
use crate::types::{InstrumentMode as Mode, SeismicEvent, FOLD_BINS};
use eframe::egui::{self, Align, Align2, Layout, Painter, Pos2, Rect, Stroke, Vec2};
use std::path::PathBuf;

/// Which classes have been finished. It belongs to the player, not to any one game.
pub const FILE: &str = "daedalus_academy.json";
/// Anything fainter draws no line in the spectrum of the practice station.
pub const LINE_JY: f32 = 0.5;
/// How long each of the two patches in class 3 must be listened to before an answer counts.
const LOOK_SEC: f64 = 20.0;
/// Commands that work in every class.
const ALLOWED: [&str; 14] =
    ["SLEW", "LIBCOMP", "CALIBRATE", "BFO", "DM", "FOLD", "AUTOLOCK", "GAIN", "NODE", "RADIATOR", "STATUS", "HINT", "ANSWER", "NEXT"];

/// Something on the station that a step can put a frame around.
#[derive(Clone, Copy, PartialEq)]
pub enum Spot {
    Map,
    Now,
    Libcomp,
    Aim,
    Bfo,
    Dm,
    Fold,
    Autolock,
    Restart,
    Pulse,
    Light,
    Line,
    Size,
    Vaults,
    QuakeMap,
    Compass,
    Echoes,
    Speed,
    Depth,
}

struct Step {
    title: &'static str,
    text: &'static str,
    /// Where to look. A step the player does alone has none, and nothing to type either.
    spot: Option<Spot>,
    type_in: Option<&'static str>,
    hint: &'static str,
    enter: fn(&mut LunarTerminalApp),
    good: fn(&LunarTerminalApp) -> bool,
    /// How long it has to stay good.
    hold_sec: f32,
    status: fn(&LunarTerminalApp) -> String,
    /// For a question: what can be answered, which of them is right, and what is said about the others.
    choices: &'static [&'static str],
    right: usize,
    wrong: &'static str,
}

const STEP: Step = Step {
    title: "",
    text: "",
    spot: None,
    type_in: None,
    hint: "",
    enter: |_| {},
    good: |a| a.academy.answered,
    hold_sec: 0.0,
    status: |_| String::new(),
    choices: &[],
    right: 0,
    wrong: "",
};

pub struct Lesson {
    id: &'static str,
    title: &'static str,
    note: &'static str,
    /// The screens without a cover. The first one is open.
    screens: &'static [Mode],
    /// Commands for this class only.
    commands: &'static [&'static str],
    intro: &'static [&'static str],
    outro: &'static [&'static str],
    steps: &'static [Step],
}

#[cfg(test)]
impl Academy {
    pub fn gap(&self, i: usize) -> Option<f32> {
        self.gaps[i]
    }

    pub fn step_title(&self) -> &'static str {
        self.step().map_or("", |s| s.title)
    }

    /// The right answer, if the step is a question with a fixed one.
    pub fn answer(&self) -> Option<&'static str> {
        let known = self.lesson()?.id != "patience";
        self.step().filter(|_| known)?.choices.get(self.step()?.right).copied()
    }
}

#[cfg(test)]
impl Lesson {
    pub fn steps(&self) -> usize {
        self.steps.len()
    }
}

const fn star(name: &'static str, ra_deg: f32, dec_deg: f32, base_freq_mhz: f32, flux_jy: f32, period_sec: f32, dm: f32) -> CelestialSource {
    CelestialSource { name, ra_deg, dec_deg, base_freq_mhz, flux_jy, period_sec, dispersion_measure: dm, pol_angle_rate: 0.9, intrinsic_rm: 20.0 }
}

// None of these exist. A beat must not be a whole number of 1/60 s, or the fold never fills all its bins.
const TEAPOT: CelestialSource = star("TEAPOT", 150.0, 20.0, 12.0, 4.6, 1.10, 20.0);
const COLANDER: CelestialSource = star("COLANDER", 287.0, -34.0, 12.0, 4.6, 0.90, 20.0);
const PIN: ReferenceQuasar = ReferenceQuasar { catalog_id: "PIN", ra_deg: 200.0, dec_deg: -30.0, flux_jy: 20.0 };
const CORK: ReferenceQuasar = ReferenceQuasar { catalog_id: "CORK", ra_deg: 250.0, dec_deg: -10.0, flux_jy: 20.0 };
const SPOON: CelestialSource = star("SPOON", 80.0, 30.0, 17.3, 4.6, 1.24, 35.0);
const WHISK: CelestialSource = star("WHISK", 230.0, 12.0, 23.6, 4.6, 0.863, 71.0);
const CANDLE: CelestialSource = star("CANDLE", 60.0, -15.0, 15.0, 0.36, 0.8137, 30.0);
const THIMBLE: CelestialSource = star("THIMBLE", 120.0, -20.0, 15.0, 0.45, 0.947, 30.0);
const SAUCER: CelestialSource = star("SAUCER", 165.0, 10.0, 15.0, 0.45, 0.947, 30.0);

const LAMPSHADE: Star = Star { name: "LAMPSHADE", planet: "LAMPSHADE b", star_radius_suns: 1.0, planet_radius_earths: 11.5, light_years: 0, story: "" };
const CORKSCREW: Star = Star { name: "CORKSCREW", planet: "CORKSCREW b", star_radius_suns: 0.25, planet_radius_earths: 2.6, light_years: 0, story: "" };

const VAULTS: [&str; 3] = ["NORTH", "WEST", "RIM"];
/// Kilometres for each second between the two shakes, from the speeds in the ground: 4.2 and 2.4 km/s.
const KM_PER_SEC: f32 = 5.6;
const SLOW_KM_S: f32 = 2.4;
/// In class the same quake comes again and again.
const QUAKE_EVERY_SEC: f64 = 30.0;
const FIRST_QUAKE: [f32; 2] = [-20.0, 5.0];
const SECOND_QUAKE: [f32; 2] = [15.0, 12.0];

/// The hiss of the photometer on the practice station, for orbits watched before the class.
const LIGHT_NOISE: f32 = 0.0005;

/// How far a vault is from a place on the map, in km.
fn from_vault(i: usize, at: [f32; 2]) -> f32 {
    crate::finds::distance(LunarTerminalApp::VAULT_COORDS_KM[i], at)
}

fn shake(a: &mut LunarTerminalApp, at: [f32; 2]) {
    a.academy.quake = Some(at);
    a.academy.quake_from = a.truth.mission_time_sec + 2.0;
    a.academy.gaps = [None; 3];
    a.academy.radii = [0.0; 3];
    a.inst.operator_est_epicenter = [0.0, 0.0];
}

fn circle_fits(a: &LunarTerminalApp, i: usize) -> bool {
    a.academy.quake.is_some_and(|q| (a.academy.radii[i] - from_vault(i, q)).abs() < 2.0)
}

fn place_fits(a: &LunarTerminalApp) -> bool {
    a.academy.quake.is_some_and(|q| crate::finds::distance(a.inst.operator_est_epicenter, q) < 3.5)
}

fn circles_drawn(a: &LunarTerminalApp) -> String {
    let good = (0..3).filter(|i| circle_fits(a, *i)).count();
    format!("CIRCLES THAT FIT: {good} OF 3")
}

fn off(a: &LunarTerminalApp, s: &CelestialSource) -> f32 {
    a.inst.angular_separation(s.ra_deg, s.dec_deg)
}

fn away(a: &LunarTerminalApp, name: &str, ra: f32, dec: f32) -> String {
    format!("{:.1}° FROM {name}", a.inst.angular_separation(ra, dec))
}

fn has_locked(a: &LunarTerminalApp, s: &CelestialSource) -> bool {
    off(a, s) < 5.5 && (a.fold.fold_period_sec - s.period_sec).abs() < 0.02 && a.fold.is_locked()
}

fn collecting(a: &LunarTerminalApp) -> String {
    if a.fold.is_ready() {
        "NO CLEAR BEAT YET".into()
    } else {
        format!("COLLECTING {:.0} / {FOLD_MIN_SEC:.0} s", a.fold.elapsed_sec.min(FOLD_MIN_SEC))
    }
}

/// How many times taller the bump at the start of the fold is than the grass around it.
fn clarity(a: &LunarTerminalApp) -> f32 {
    const PULSE_BINS: usize = 7;
    let f = &a.fold;
    if f.bins_count.contains(&0) {
        return 0.0;
    }
    let bins: Vec<f32> = (0..FOLD_BINS).map(|i| f.bins_sum[i] / f.bins_count[i] as f32).collect();
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    // The bin where the pulse ends is part one and part the other
    let (pulse, grass) = (&bins[..PULSE_BINS], &bins[PULSE_BINS + 1..]);
    let floor = mean(grass);
    let rough = (grass.iter().map(|v| (v - floor).powi(2)).sum::<f32>() / grass.len() as f32).sqrt();
    ((mean(pulse) - floor) / rough.max(1e-6)).max(0.0)
}

fn point_at(a: &mut LunarTerminalApp, ra: f32, dec: f32) {
    (a.inst.target_ra, a.inst.target_dec) = (ra, dec);
    (a.inst.actual_ra, a.inst.actual_dec) = (ra, dec);
    a.fold.reset();
}

fn tune(a: &mut LunarTerminalApp, s: &CelestialSource) {
    a.inst.bfo_freq_mhz = s.base_freq_mhz;
    a.inst.dedispersion_dm = s.dispersion_measure;
    a.fold.fold_period_sec = s.period_sec;
    a.fold.reset();
}

fn steady(a: &mut LunarTerminalApp) {
    a.inst.libration_comp_enabled = true;
    a.inst.tracker_bias_ra_deg = 0.0;
    a.inst.tracker_bias_dec_deg = 0.0;
}

/// One of the two patches ticks and the other is empty. Which one is tossed for.
fn shuffle(a: &mut LunarTerminalApp) {
    a.academy.ticking = rand::random::<bool>() as usize;
    a.academy.looked = [0.0; 2];
    a.truth.sources = vec![THIMBLE, SAUCER];
    let empty = 1 - a.academy.ticking;
    a.truth.sources[empty].flux_jy = 0.0;
    a.fold.reset();
}

pub const LESSONS: &[Lesson] = &[
    Lesson {
        id: "aim",
        title: "Aim",
        note: "Moving the array, and why it wanders",
        screens: &[Mode::VlfRadioArray, Mode::AstrometryClock],
        commands: &[],
        intro: &[
            "The array is five masts that hear in one direction at a time. Everything else you do here starts with pointing them, and with noticing when they've stopped pointing where you left them.",
            "About three minutes. Esc leaves at any time. I won't take it personally.",
        ],
        outro: &[
            "Two things move your aim. One is the ground, and LIBCOMP deals with that for 40 watts. The other is the tracker's opinion of where it is, which drifts, and which only a star with a known address can put right.",
            "I did mine with the first tea of the day. You'll find your own hour for it.",
        ],
        steps: &[
            Step {
                title: "Point the array",
                text: "The map is the whole sky, and the ring on it is the part you can hear. TEAPOT is at RA 150, DEC +20. Click on it, or slide RA and DEC. RA is how far round, DEC is how far up.",
                spot: Some(Spot::Map),
                type_in: None,
                hint: "CLICK THE GREEN MARK CALLED TEAPOT ON THE MAP, OR TYPE 'SLEW 150 20'",
                enter: |a| {
                    a.truth.sources = vec![TEAPOT, COLANDER];
                    a.truth.quasars = vec![PIN, CORK];
                    a.inst.libration_comp_enabled = false;
                    point_at(a, 60.0, -10.0);
                },
                good: |a| (a.inst.target_ra - TEAPOT.ra_deg).hypot(a.inst.target_dec - TEAPOT.dec_deg) < 4.0 && off(a, &TEAPOT) < 8.0,
                hold_sec: 0.5,
                status: |a| away(a, "TEAPOT", TEAPOT.ra_deg, TEAPOT.dec_deg),
                ..STEP
            },
            Step {
                title: "Watch it wander",
                text: "Now take your hands off and watch the numbers after NOW. Nobody is moving the array, and it moves. The Moon rocks a little as it goes round, and takes the masts with it.",
                spot: Some(Spot::Now),
                type_in: None,
                hint: "NOTHING TO DO. WATCH THE NUMBERS UNTIL THEY HAVE WANDERED BY 3 DEGREES",
                enter: |a| a.academy.rocked_from = Some([a.inst.libration_ra_offset, a.inst.libration_dec_offset]),
                good: |a| a.wandered() > 3.0,
                hold_sec: 0.0,
                status: |a| format!("WANDERED {:.1}°", a.wandered()),
                ..STEP
            },
            Step {
                title: "Hold it still",
                text: "LIBCOMP turns the masts against the rocking. It costs 40 watts, which is a kettle for two minutes in the hour. I've never regretted the forty watts.",
                spot: Some(Spot::Libcomp),
                type_in: Some("LIBCOMP ON"),
                hint: "SWITCH ON LIBCOMP UNDER THE MAP",
                enter: |_| {},
                good: |a| a.inst.libration_comp_enabled,
                hold_sec: 1.0,
                status: |a| away(a, "TEAPOT", TEAPOT.ra_deg, TEAPOT.dec_deg),
                ..STEP
            },
            Step {
                title: "Find a known address",
                text: "Something is still off, and this time it's the tracker, which has got its own position wrong. To correct it you need a star whose place is certain. Those are the blue rings. PIN is at RA 200, DEC -30.",
                spot: Some(Spot::Aim),
                type_in: Some("SLEW 200 -30"),
                hint: "SET RA TO 200 AND DEC TO -30, OR TYPE 'SLEW 200 -30'",
                enter: |a| (a.inst.tracker_bias_ra_deg, a.inst.tracker_bias_dec_deg) = (2.3, -1.9),
                good: |a| (a.inst.target_ra - PIN.ra_deg).hypot(a.inst.target_dec - PIN.dec_deg) < 1.0 && a.inst.angular_separation(PIN.ra_deg, PIN.dec_deg) < 5.0,
                hold_sec: 1.0,
                status: |a| away(a, "PIN", PIN.ra_deg, PIN.dec_deg),
                ..STEP
            },
            Step {
                title: "Correct the tracker",
                text: "You asked for exactly 200 and -30, and look what you got. PIN hasn't moved. Tell the tracker that this is PIN, and it will work out the rest.",
                spot: Some(Spot::Now),
                type_in: Some("CALIBRATE TRACKER"),
                hint: "WITH PIN IN THE RING, TYPE 'CALIBRATE TRACKER'",
                enter: |_| {},
                good: |a| a.inst.tracker_bias_ra_deg.abs() < 0.1 && a.inst.angular_separation(PIN.ra_deg, PIN.dec_deg) < 0.4,
                hold_sec: 0.5,
                status: |a| away(a, "PIN", PIN.ra_deg, PIN.dec_deg),
                ..STEP
            },
            Step {
                title: "Now you",
                text: "COLANDER, at RA 287, DEC -34. I've put everything back the way it was, wrong. Get within half a degree and stay there for ten seconds. There is another blue ring, CORK, at RA 250, DEC -10.",
                spot: None,
                type_in: None,
                hint: "THE SAME THREE THINGS: LIBCOMP, A BLUE RING WITH 'CALIBRATE TRACKER', THEN 'SLEW' TO THE EXACT NUMBERS",
                enter: |a| {
                    a.inst.libration_comp_enabled = false;
                    (a.inst.tracker_bias_ra_deg, a.inst.tracker_bias_dec_deg) = (-2.2, 1.8);
                },
                good: |a| off(a, &COLANDER) < 0.5,
                hold_sec: 10.0,
                status: |a| {
                    let far = away(a, "COLANDER", COLANDER.ra_deg, COLANDER.dec_deg);
                    if a.academy.held_sec > 0.0 { format!("{far}. HELD FOR {:.0} OF 10 s", a.academy.held_sec) } else { far }
                },
                ..STEP
            },
        ],
    },
    Lesson {
        id: "fold",
        title: "Tune and fold",
        note: "Finding a beat in the hiss",
        screens: &[Mode::VlfRadioArray, Mode::BlindSearchMatrix],
        commands: &[],
        intro: &[
            "A pulsar is a star that turns and sweeps a beam past you once a turn. One sweep is easily lost in the hiss. So you cut the recording into lengths of exactly one turn and lay them on top of each other. Whatever belongs to the star lands in the same place every time.",
            "That is called folding, and it's most of the job.",
        ],
        outro: &[
            "The note, the smear, the beat. F5 finds the last two for you, but only you can point the array and choose the note.",
            "WHISK turns once every 0.8630 seconds. Or it would, if it existed.",
        ],
        steps: &[
            Step {
                title: "Find the note",
                text: "The array is already on SPOON. In the spectrum, top right, its signal stands up as one tall line. Slide BFO until the dashed marker is on that line.",
                spot: Some(Spot::Bfo),
                type_in: None,
                hint: "THE LINE IS A LITTLE ABOVE 17 MHZ. SLIDE BFO THERE, OR TYPE 'BFO 17.3'",
                enter: |a| {
                    a.truth.sources = vec![SPOON, WHISK];
                    a.truth.quasars.clear();
                    steady(a);
                    point_at(a, SPOON.ra_deg, SPOON.dec_deg);
                    a.inst.bfo_freq_mhz = 8.0;
                    a.inst.dedispersion_dm = 0.0;
                    a.fold.fold_period_sec = 1.13;
                },
                good: |a| (a.inst.bfo_freq_mhz - SPOON.base_freq_mhz).abs() < 0.4,
                hold_sec: 0.8,
                status: |a| format!("LISTENING AT {:.2} MHz", a.inst.bfo_freq_mhz),
                ..STEP
            },
            Step {
                title: "Undo the smear",
                text: "The gas between the stars holds the low notes back more than the high ones, so every beat arrives smeared. DM says how much gas there is to undo. For SPOON it's 35.",
                spot: Some(Spot::Dm),
                type_in: Some("DM 35"),
                hint: "SLIDE DM TO 35, OR TYPE 'DM 35'",
                enter: |_| {},
                good: |a| (a.inst.dedispersion_dm - SPOON.dispersion_measure).abs() < 2.0,
                hold_sec: 0.8,
                status: |a| format!("DM IS {:.1}", a.inst.dedispersion_dm),
                ..STEP
            },
            Step {
                title: "The wrong length",
                text: "The fold is at the bottom right. It's cutting the recording every 1.13 seconds, and SPOON doesn't turn in 1.13 seconds, so the beats land all over the paper. Have a good look. This is what wrong looks like.",
                spot: Some(Spot::Pulse),
                type_in: None,
                hint: "NOTHING TO DO YET BUT LOOK",
                enter: |a| {
                    a.fold.fold_period_sec = 1.13;
                    a.fold.reset();
                },
                good: |a| a.academy.step_sec > 12.0,
                hold_sec: 0.0,
                status: |a| format!("FOLDING AT {:.4} s", a.fold.fold_period_sec),
                ..STEP
            },
            Step {
                title: "The right length",
                text: "Now 1.24. Give it ten seconds. The hiss lands anywhere and SPOON lands in one place.",
                spot: Some(Spot::Fold),
                type_in: Some("FOLD 1.24"),
                hint: "TYPE 'FOLD 1.24', THEN WAIT TEN SECONDS WITHOUT TOUCHING THE TUNING",
                enter: |_| {},
                good: |a| has_locked(a, &SPOON),
                hold_sec: 1.0,
                status: |a| {
                    if (a.fold.fold_period_sec - SPOON.period_sec).abs() < 0.01 { collecting(a) } else { format!("FOLDING AT {:.4} s", a.fold.fold_period_sec) }
                },
                ..STEP
            },
            Step {
                title: "Let the station look",
                text: "Nobody will tell you the numbers as a rule. F5 tries every beat and every smear at once, and AUTOLOCK takes the brightest spot. I've spoiled your settings. Get them back.",
                spot: Some(Spot::Autolock),
                type_in: Some("AUTOLOCK"),
                hint: "PRESS AUTOLOCK, THEN WAIT TEN SECONDS. F5 SHOWS WHAT IT IS CHOOSING FROM",
                enter: |a| {
                    a.fold.fold_period_sec = 2.7;
                    a.inst.dedispersion_dm = 140.0;
                    a.fold.reset();
                },
                good: |a| has_locked(a, &SPOON),
                hold_sec: 1.0,
                status: |a| {
                    if (a.fold.fold_period_sec - SPOON.period_sec).abs() < 0.02 { collecting(a) } else { "SETTINGS SPOILED".into() }
                },
                ..STEP
            },
            Step {
                title: "Now you",
                text: "WHISK is at RA 230, DEC +12. I'm not telling you its note, its smear or its beat. Lock on to it.",
                spot: None,
                type_in: None,
                hint: "AIM AT WHISK, SLIDE BFO TO ITS LINE IN THE SPECTRUM, PRESS AUTOLOCK, AND WAIT",
                enter: |_| {},
                good: |a| has_locked(a, &WHISK) && (a.inst.bfo_freq_mhz - WHISK.base_freq_mhz).abs() < 1.5,
                hold_sec: 1.0,
                status: |a| {
                    if off(a, &WHISK) > 5.5 {
                        away(a, "WHISK", WHISK.ra_deg, WHISK.dec_deg)
                    } else if (a.inst.bfo_freq_mhz - WHISK.base_freq_mhz).abs() > 1.5 {
                        "AIMED. WHERE IS ITS LINE?".into()
                    } else if (a.fold.fold_period_sec - WHISK.period_sec).abs() > 0.02 {
                        "TUNED. WHAT IS ITS BEAT?".into()
                    } else {
                        collecting(a)
                    }
                },
                ..STEP
            },
        ],
    },
    Lesson {
        id: "patience",
        title: "Noise and patience",
        note: "Why waiting makes things clearer, and when to stop",
        screens: &[Mode::VlfRadioArray],
        commands: &[],
        intro: &[
            "Most of what's worth finding is fainter than the hiss. You can't turn the hiss down. You can only outwait it.",
            "This class is mostly sitting still. Bring something to drink.",
        ],
        outro: &[
            "An empty patch that you've waited on for long enough is a result. Write it down and move on. An empty patch that you glanced at is only a patch.",
            "As for when to stop: when waiting longer wouldn't change what you do next. It took me most of a year to learn that, so you're welcome.",
        ],
        steps: &[
            Step {
                title: "Too soon",
                text: "You're on CANDLE, tuned, and folding at the right length. It's too faint to draw even a line in the spectrum. Look at the fold after a few seconds. Is there a star in that? You might think so. So might I, on a bad night.",
                spot: Some(Spot::Pulse),
                type_in: None,
                hint: "NOTHING TO DO. LOOK AT THE FOLD",
                enter: |a| {
                    a.truth.sources = vec![CANDLE];
                    a.truth.quasars.clear();
                    steady(a);
                    point_at(a, CANDLE.ra_deg, CANDLE.dec_deg);
                    tune(a, &CANDLE);
                },
                good: |a| a.fold.elapsed_sec >= 10.0 && clarity(a) > 0.0,
                hold_sec: 0.0,
                status: |a| format!("{:.0} s ON THE PAPER", a.fold.elapsed_sec),
                ..STEP
            },
            Step {
                title: "Wait",
                text: "Now don't touch anything. The hiss is different every turn, and slowly cancels itself out. The star is the same every turn, and doesn't. Four times as long makes it about twice as clear. That's the rate, and there's no discount.",
                spot: Some(Spot::Pulse),
                type_in: None,
                hint: "WAIT UNTIL IT LOCKS. IF THE TUNING WAS MOVED, TYPE 'FOLD 0.8137', 'BFO 15' AND 'DM 30'",
                enter: |_| {},
                good: |a| has_locked(a, &CANDLE) && a.fold.elapsed_sec >= 40.0,
                hold_sec: 1.0,
                status: |a| {
                    let (sec, then) = a.academy.early.unwrap_or_default();
                    format!("BUMP AGAINST GRASS: {then:.1} TO 1 AFTER {sec:.0} s, {:.1} TO 1 AFTER {:.0} s", clarity(a), a.fold.elapsed_sec)
                },
                ..STEP
            },
            Step {
                title: "Don't fiddle",
                text: "Move the aim or the tuning and the paper is thrown away, because the old turns no longer match the new ones. So choose first, and then sit on your hands. Throw this one away now, to see it go.",
                spot: Some(Spot::Restart),
                type_in: None,
                hint: "PRESS RESTART FOLD",
                enter: |_| {},
                good: |a| a.fold.elapsed_sec < 5.0,
                hold_sec: 0.0,
                status: |a| format!("{:.0} s ON THE PAPER", a.fold.elapsed_sec),
                ..STEP
            },
            Step {
                title: "Now you",
                text: "THIMBLE is at RA 120, DEC -20, and SAUCER at RA 165, DEC +10. One of them ticks every 0.947 seconds. The other is a bit of empty sky that I gave a name. You're tuned for both. Listen to each for as long as it takes, then say which one is there.",
                spot: None,
                type_in: None,
                hint: "'SLEW 120 -20', WAIT UP TO A MINUTE AND REMEMBER THE FOLD. THEN 'SLEW 165 10' FOR AS LONG. ONLY ONE OF THEM GROWS A BUMP",
                enter: |a| {
                    shuffle(a);
                    tune(a, &THIMBLE);
                },
                good: |a| a.academy.answered,
                choices: &["THIMBLE", "SAUCER"],
                hold_sec: 0.0,
                status: |a| {
                    let [t, s] = a.academy.looked;
                    format!("LONGEST LISTEN: THIMBLE {t:.0} s, SAUCER {s:.0} s")
                },
                ..STEP
            },
        ],
    },
    Lesson {
        id: "graph",
        title: "Reading a graph",
        note: "Scales, dips, and a planet's shadow",
        screens: &[Mode::TransitPhotometer],
        commands: &["MEASURE"],
        intro: &[
            "Every screen in this place is a graph of something, and a graph is a sentence with the words left out. The words are on the two scales. Read those first. The line in the middle will wait.",
            "I left the photometer on a star called LAMPSHADE over lunch, so there's something on the paper already.",
        ],
        outro: &[
            "Two dips of about the same depth. One planet is more than four times as wide as the other, because the stars are different. The graph was right both times. It just wasn't the whole sentence.",
            "Scales first. I have a note about it on the wall, and I wrote the note.",
        ],
        steps: &[
            Step {
                title: "Read the scales",
                text: "Along the bottom is time, as parts of one orbit. Up the side is how bright the star is, in percent of its full light. Look where the side scale begins: nowhere near nought, so a small dip looks like a cliff. How much light is missing at the bottom of it?",
                spot: Some(Spot::Light),
                hint: "FULL LIGHT IS 100. READ THE SCALE LEVEL WITH THE FLOOR OF THE DIP, AND TAKE ONE FROM THE OTHER",
                enter: |a| {
                    a.progress.hunt = PlanetHunt::practise(&LAMPSHADE);
                    let from = a.truth.mission_time_sec - 3.0 * ORBIT_SEC as f64;
                    for n in 0..(180.0 * ORBIT_SEC) as u32 {
                        let hiss = LIGHT_NOISE * 3.0 * (scatter(n) + scatter(n + 50_000) - 1.0);
                        a.progress.hunt.observe(from + n as f64 / 60.0, 1.0 / 60.0, hiss);
                    }
                },
                choices: &["1 PERCENT", "12 PERCENT", "99 PERCENT"],
                wrong: "FULL LIGHT IS 100. SEE WHAT THE SIDE SCALE SAYS AT THE FLOOR OF THE DIP. THE REST IS WHAT IS MISSING",
                ..STEP
            },
            Step {
                title: "Read along the bottom",
                text: "One dot out of line is only hiss. A lot of neighbours all going down together is something that happened: here, a planet passing in front of its star. Now use the bottom scale. For how much of its orbit is it in front?",
                spot: Some(Spot::Light),
                hint: "READ THE BOTTOM SCALE WHERE THE DIP BEGINS AND WHERE IT ENDS, AND TAKE ONE FROM THE OTHER",
                choices: &["0.02", "0.17", "0.60"],
                right: 1,
                wrong: "READ OFF WHERE IT BEGINS AND WHERE IT ENDS. THE DIFFERENCE IS THE ANSWER",
                ..STEP
            },
            Step {
                title: "Measure the depth",
                text: "The amber line is yours. Lay it along the floor of the dip, through the middle of the dots there and not under the lowest of them. The lowest dot is only the unluckiest.",
                spot: Some(Spot::Line),
                hint: "MOVE THE SLIDER '% DEEP' TO ABOUT 1.1",
                good: |a| matches!(a.progress.hunt.judge(), Verdict::Found),
                hold_sec: 1.5,
                status: |a| format!("YOUR LINE IS {:.2}% DOWN", a.progress.hunt.guess_depth * 100.0),
                ..STEP
            },
            Step {
                title: "From depth to size",
                text: "About a hundredth of the light is gone, so the planet covers a hundredth of the star's face. A tenth of the width does that, because a tenth times a tenth is a hundredth. LAMPSHADE is as wide as the Sun, and that's 109 Earths. So how wide is the planet, more or less?",
                spot: Some(Spot::Size),
                hint: "A TENTH OF 109. THE STATION HAS WORKED IT OUT TOO, UNDER THE SLIDER",
                choices: &["1 EARTH", "11 EARTHS", "109 EARTHS"],
                right: 1,
                wrong: "THE STAR IS 109 EARTHS WIDE, AND THE PLANET IS A TENTH OF THAT",
                ..STEP
            },
            Step {
                title: "Now you",
                text: "CORKSCREW is a small star, a quarter as wide as the Sun, and there's nothing on its paper yet. Watch at least one and a half orbits, which is half a minute. Then lay your line, and press RECORD THIS SIZE.",
                hint: "WAIT 30 SECONDS, LAY THE LINE THROUGH THE MIDDLE OF THE DOTS ON THE FLOOR, THEN 'MEASURE'",
                enter: |a| a.progress.hunt = PlanetHunt::practise(&CORKSCREW),
                good: |a| a.progress.planets.iter().any(|p| p == CORKSCREW.planet),
                status: |a| format!("{:.1} ORBITS ON THE PAPER", a.progress.hunt.orbits()),
                ..STEP
            },
        ],
    },
    Lesson {
        id: "quake",
        title: "Three clocks, one place",
        note: "Finding a quake from three vaults",
        screens: &[Mode::Seismometer],
        commands: &["EPICENTER", "CIRCLE"],
        intro: &[
            "There are three vaults in the ground, a long walk apart, and each of them only knows when it was shaken. None of them knows where from. Between them they do.",
            "I've arranged a quake. It'll come again every half minute until you've finished with it, which is more than the real ones do.",
        ],
        outro: &[
            "One clock gives a distance. Two give two places, and you can't tell which. Three give one. That's why there are three vaults, and why I was so unpleasant to Earth about the batteries in the third.",
            "On your own station the circles are drawn for you. Now you know what they're made of.",
        ],
        steps: &[
            Step {
                title: "Who felt it first",
                text: "Watch the three traces. The newest part is at the right. The quake reaches the nearest vault first and the others later. Which vault is nearest?",
                spot: Some(Spot::Vaults),
                hint: "WAIT FOR THE NEXT QUAKE. THE TRACE THAT RATTLES FIRST IS THE NEAREST VAULT",
                enter: |a| shake(a, FIRST_QUAKE),
                choices: &VAULTS,
                right: 1,
                wrong: "WATCH IT COME ROUND AGAIN. IT'S THE TRACE THAT STARTS TO RATTLE BEFORE THE OTHERS",
                ..STEP
            },
            Step {
                title: "Seconds into kilometres",
                text: "Each vault is shaken twice: by a quick light wave, then a slow heavy one. The further they've come, the longer the gap, 5.6 km for every second. The gap at WEST is 3.8 seconds. Multiply, and set the circle round WEST to that.",
                spot: Some(Spot::Compass),
                type_in: Some("CIRCLE WEST 21"),
                hint: "3.8 TIMES 5.6 IS ABOUT 21. SLIDE WEST TO 21 km, OR TYPE 'CIRCLE WEST 21'",
                good: |a| circle_fits(a, 1),
                hold_sec: 0.8,
                status: |a| format!("WEST IS AT {:.1} km", a.academy.radii[1]),
                ..STEP
            },
            Step {
                title: "What one clock knows",
                text: "So it was 21 km from WEST. In which direction? WEST has no idea. It could be anywhere on that circle. Click on the map, anywhere on the circle, and you'll be as right as WEST is.",
                spot: Some(Spot::QuakeMap),
                hint: "CLICK ON THE GREEN CIRCLE",
                good: |a| (from_vault(1, a.inst.operator_est_epicenter) - a.academy.radii[1]).abs() < 3.0,
                hold_sec: 0.3,
                status: |a| format!("YOUR MARK IS {:.0} km FROM WEST", from_vault(1, a.inst.operator_est_epicenter)),
                ..STEP
            },
            Step {
                title: "Three circles",
                text: "NORTH has a gap of 6.0 seconds, which is 34 km. RIM has 9.5, which is 53. Set those two circles as well. Only one place is on all three. Click on it.",
                spot: Some(Spot::Compass),
                hint: "'CIRCLE NORTH 34', 'CIRCLE RIM 53', THEN CLICK WHERE ALL THREE CIRCLES MEET",
                good: |a| (0..3).all(|i| circle_fits(a, i)) && place_fits(a),
                hold_sec: 0.5,
                status: circles_drawn,
                ..STEP
            },
            Step {
                title: "Now you",
                text: "Another quake, somewhere else. The gaps appear under the map as the waves come in, and the rest is up to you. The multiplying is still by 5.6.",
                hint: "WAIT FOR ALL THREE GAPS. EACH ONE TIMES 5.6 IS THE CIRCLE FOR THAT VAULT. THEN CLICK WHERE THE THREE MEET",
                enter: |a| shake(a, SECOND_QUAKE),
                good: |a| (0..3).all(|i| circle_fits(a, i)) && place_fits(a),
                hold_sec: 0.5,
                status: circles_drawn,
                ..STEP
            },
        ],
    },
    Lesson {
        id: "echoes",
        title: "From picture to number",
        note: "Echoes: half the time, times the speed",
        screens: &[Mode::RoverTelemetry],
        commands: &["DEPTH"],
        intro: &[
            "You can measure a thing you can't reach by shouting at it and waiting. Radar does that, sonar does that, and so does anybody who has ever stood in front of a cliff.",
            "It's all one sum: half the time, times the speed. This class is about the half, which everybody forgets, and the speed, which nobody tells you.",
        ],
        outro: &[
            "A picture, then a time, then a speed, then a depth. Most of the numbers in the books here were got that way, in that order, by somebody tired.",
            "That's the last class. You know what I knew, apart from where I hid the good biscuits.",
        ],
        steps: &[
            Step {
                title: "There and back",
                text: "Imagine some air, and a cliff. You shout, and the echo comes back after 2 seconds. Sound goes 340 metres in a second. How far away is the cliff?",
                hint: "IN 2 SECONDS THE SOUND WENT TO THE CLIFF AND CAME BACK. ONLY HALF OF THAT IS THE WAY THERE",
                enter: |a| a.progress.soundings = Soundings::practise(0),
                choices: &["170 METRES", "340 METRES", "680 METRES"],
                right: 1,
                wrong: "THE SOUND WENT THERE AND CAME BACK IN 2 SECONDS. SO IT TOOK 1 SECOND TO GET THERE",
                ..STEP
            },
            Step {
                title: "Find the top of the arch",
                text: "Perdix has driven 24 metres with his radar pointing down. Time runs down the side. A buried stone draws an arch, because he hears it before he reaches it and after he has gone by. He's nearest when he's right over it, and that's the top. Click on it, in the middle of the bright band.",
                spot: Some(Spot::Echoes),
                hint: "CLICK ON THE HIGHEST POINT OF THE ARCH, IN THE MIDDLE OF THE BRIGHT BAND",
                good: |a| a.progress.soundings.top_is_right(),
                hold_sec: 0.5,
                status: |a| a.progress.soundings.readings().0.map_or("NOT MARKED YET".into(), |ns| format!("THERE AND BACK IN {ns:.1} ns")),
                ..STEP
            },
            Step {
                title: "Get the speed",
                text: "How fast radio goes in this soil isn't written down anywhere, but the arch knows. The slower it goes, the narrower the arch. Slide the speed until the amber curve lies on the arch, all the way down both sides.",
                spot: Some(Spot::Speed),
                hint: "SLIDE 'cm/ns' UNTIL THE CURVE LIES ALONG THE BRIGHT BAND ON BOTH SIDES. LOOK AT THE ENDS, NOT AT THE TOP",
                good: |a| a.progress.soundings.top_is_right() && a.progress.soundings.speed_is_right(),
                hold_sec: 1.5,
                status: |a| format!("{:.1} cm IN A NANOSECOND", a.progress.soundings.readings().1),
                ..STEP
            },
            Step {
                title: "Do the sum",
                text: "Half the time, times the speed, is the depth in centimetres. A hundred of those make a metre. Work it out from the numbers above, set the depth, and press RECORD THIS DEPTH.",
                spot: Some(Spot::Depth),
                hint: "HALF THE NANOSECONDS, TIMES THE cm/ns, DIVIDED BY 100. SET THAT MANY METRES AND RECORD IT, OR TYPE 'DEPTH' AND THE NUMBER",
                enter: |a| a.academy.depth_m = None,
                good: |a| a.academy.depth_m.is_some(),
                status: |a| {
                    let (ns, speed) = a.progress.soundings.readings();
                    format!("HALF OF {:.1} ns, TIMES {speed:.1} cm, DIVIDED BY 100", ns.unwrap_or_default())
                },
                ..STEP
            },
            Step {
                title: "Now you",
                text: "Another line, in other soil, with another stone. Top, speed, sum. Record how deep it is.",
                hint: "CLICK THE TOP OF THE ARCH, BEND THE CURVE ONTO IT, THEN HALF THE TIME, TIMES THE SPEED, DIVIDED BY 100",
                enter: |a| {
                    a.academy.depth_m = None;
                    a.progress.soundings = Soundings::practise(9);
                },
                good: |a| a.academy.depth_m.is_some(),
                status: |a| a.progress.soundings.readings().0.map_or("NOT MARKED YET".into(), |ns| format!("THERE AND BACK IN {ns:.1} ns")),
                ..STEP
            },
        ],
    },
];

#[derive(Default)]
pub struct Academy {
    /// The list of classes is showing in place of the title screen.
    pub open: bool,
    /// Finished classes.
    pub done: Vec<String>,
    pub path: Option<PathBuf>,

    // The rest is only used by the practice station.
    /// The player's own station, while this one is for practice.
    waiting: Option<Box<LunarTerminalApp>>,
    lesson: usize,
    step: usize,
    step_sec: f32,
    held_sec: f32,
    /// The step is done, and stays on screen until the player asks for the next one.
    passed: bool,
    finished: bool,
    /// Going back is left to the start of the next frame, when nothing is being drawn.
    leave: bool,
    rocked_from: Option<[f32; 2]>,
    early: Option<(f64, f32)>,
    looked: [f64; 2],
    ticking: usize,
    answered: bool,
    quake: Option<[f32; 2]>,
    quake_from: f64,
    /// Seconds between the two shakes at each vault, once both have come in.
    gaps: [Option<f32>; 3],
    /// The circles the player has drawn, in km. 0 is none.
    radii: [f32; 3],
    depth_m: Option<f32>,
}

impl Academy {
    /// The player's record, from the file if there is one.
    pub fn from_file(path: PathBuf) -> Self {
        let done = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Self { done, path: Some(path), ..Self::default() }
    }

    pub fn is_practising(&self) -> bool {
        self.waiting.is_some()
    }

    pub fn wants_out(&self) -> bool {
        self.leave
    }

    fn lesson(&self) -> Option<&'static Lesson> {
        LESSONS.get(self.lesson).filter(|_| self.is_practising())
    }

    fn step(&self) -> Option<&'static Step> {
        self.lesson()?.steps.get(self.step)
    }

    /// For the strip under the tabs: the name of the class, and each step with whether it's done.
    pub fn plan(&self) -> Option<(String, Vec<(String, bool)>)> {
        let lesson = self.lesson()?;
        let done = |i| i < self.step || i == self.step && self.passed;
        let steps = lesson.steps.iter().enumerate().map(|(i, s)| (s.title.to_string(), done(i))).collect();
        Some((format!("CLASS {}: {}", self.lesson + 1, lesson.title.to_uppercase()), steps))
    }

    /// The player's own circle round a vault, in class. None on the real station.
    pub fn circle(&self, i: usize) -> Option<f32> {
        self.is_practising().then(|| self.radii[i])
    }

    fn has_done(&self, id: &str) -> bool {
        self.done.iter().any(|d| d == id)
    }

    fn pass(&mut self, id: &str) {
        if self.has_done(id) {
            return;
        }
        self.done.push(id.into());
        if let (Some(path), Ok(json)) = (&self.path, serde_json::to_string(&self.done)) {
            // Only a tick on a list, so losing it is no reason to bother anybody.
            let _ = std::fs::write(path, json);
        }
    }
}

impl LunarTerminalApp {
    pub(crate) fn open_academy(&mut self) {
        self.open_title();
        self.academy.open = true;
    }

    /// Puts the player's station aside and sets up one for practice.
    pub(crate) fn begin_lesson(&mut self, n: usize) {
        let Some(lesson) = LESSONS.get(n).filter(|_| !self.academy.is_practising()) else { return };
        let mut class = Self::build(self.audio_bridge.clone(), None, self.live_feeds.clone(), AnomalyProfile::classic());
        class.take_settings_of(self);
        // Always the same quiet night, with nothing from outside
        class.use_live_data = false;
        class.truth.mission_time_sec = 418_240.0;
        class.truth.set_sun(unix_now(), Some(false));
        class.truth.sources.clear();
        class.truth.quasars.clear();
        class.tutorial.active = false;
        class.comms.directives.iter_mut().for_each(|d| d.received = false);
        class.progress.covers = TABS.iter().map(|t| t.0).filter(|m| !lesson.screens.contains(m)).collect();
        class.inst.mode = lesson.screens[0];
        class.logs.clear();
        class.push_log("ACADEMY: THIS IS A PRACTICE STATION. YOURS IS WAITING WHERE YOU LEFT IT. ESC GOES BACK");
        class.card = Some(Card::new(&format!("ACADEMY, CLASS {}", n + 1), lesson.title, lesson.intro, "SIT DOWN"));
        let player = std::mem::replace(self, class);
        self.academy = Academy { waiting: Some(Box::new(player)), lesson: n, ..Academy::default() };
        self.enter_step();
    }

    /// Puts the player's own station back, as it was.
    pub(crate) fn leave_class(&mut self) {
        let Some(mut player) = self.academy.waiting.take() else { return };
        player.last_frame_time = self.last_frame_time;
        if self.academy.finished {
            player.academy.pass(LESSONS[self.academy.lesson].id);
        }
        *self = *player;
    }

    pub(crate) fn ask_to_leave_class(&mut self) {
        self.academy.leave = true;
    }

    fn enter_step(&mut self) {
        self.academy.step_sec = 0.0;
        self.academy.held_sec = 0.0;
        self.academy.passed = false;
        self.academy.answered = false;
        if let Some(step) = self.academy.step() {
            (step.enter)(self);
        }
    }

    /// How far the Moon's rocking has carried the array since the step began.
    fn wandered(&self) -> f32 {
        let [ra, dec] = self.academy.rocked_from.unwrap_or_default();
        (self.inst.libration_ra_offset - ra).hypot(self.inst.libration_dec_offset - dec)
    }

    pub(crate) fn update_lesson(&mut self, dt: f32) {
        if self.academy.finished {
            self.academy.leave |= self.card.is_none();
            return;
        }
        let Some(step) = self.academy.step() else { return };
        self.academy.step_sec += dt;
        for (i, s) in [THIMBLE, SAUCER].iter().enumerate() {
            let tuned = (self.fold.fold_period_sec - s.period_sec).abs() < 0.01
                && (self.inst.bfo_freq_mhz - s.base_freq_mhz).abs() < 0.7
                && (self.inst.dedispersion_dm - s.dispersion_measure).abs() < 6.0;
            if tuned && off(self, s) < 4.0 {
                self.academy.looked[i] = self.academy.looked[i].max(self.fold.elapsed_sec);
            }
        }
        self.repeat_quake();
        if self.academy.passed {
            return;
        }
        if (step.good)(self) {
            self.academy.held_sec += dt;
            if self.academy.held_sec >= step.hold_sec {
                self.academy.passed = true;
                // Kept from the first step of class 3, however long the player then looks around
                self.academy.early.get_or_insert((self.fold.elapsed_sec, clarity(self)));
                self.audio_bridge.trigger_cue(crate::audio::UiSoundCue::ConfirmAck);
            }
        } else {
            self.academy.held_sec = 0.0;
        }
    }

    /// Goes on to the next step, once this one is done.
    fn next_step(&mut self) {
        let Some(lesson) = self.academy.lesson().filter(|_| !self.academy.finished) else { return };
        if !self.academy.passed {
            self.push_log("ACADEMY: NOT YET. THIS PART ISN'T DONE. 'HINT' HELPS");
            return;
        }
        self.academy.step += 1;
        self.enter_step();
        if self.academy.step == lesson.steps.len() {
            self.academy.finished = true;
            self.card = Some(Card::new(&format!("ACADEMY, CLASS {}", self.academy.lesson + 1), "That's the class", lesson.outro, "BACK TO THE ACADEMY"));
        }
    }

    /// Commands typed in class. Returns whether the command goes no further.
    pub(crate) fn class_command(&mut self, parts: &[&str]) -> bool {
        let Some(lesson) = self.academy.lesson() else { return false };
        match parts[0].to_uppercase().as_str() {
            "MENU" | "ACADEMY" => self.ask_to_leave_class(),
            "HINT" => {
                if let Some(step) = self.academy.step() {
                    self.push_log(&format!("HINT: {}", step.hint));
                }
            }
            "HELP" => self.push_log(&format!("ACADEMY: IN CLASS YOU CAN USE {}. MENU GOES BACK", ALLOWED.iter().chain(lesson.commands).copied().collect::<Vec<_>>().join(", "))),
            "NEXT" => self.next_step(),
            "ANSWER" => self.class_answer(&parts[1..].join(" ").to_uppercase()),
            "AUTOLOCK" if lesson.id == "patience" => self.push_log("ACADEMY: NOT IN THIS CLASS. AUTOLOCK WOULD ONLY TELL YOU THE ANSWER"),
            "DEPTH" if lesson.id == "echoes" => {
                if let Some(depth) = parts.get(1).and_then(|s| s.parse::<f32>().ok()) {
                    self.class_depth(depth);
                }
            }
            "CIRCLE" if lesson.id == "quake" => {
                let vault = parts.get(1).and_then(|name| VAULTS.iter().position(|v| v.eq_ignore_ascii_case(name)));
                match (vault, parts.get(2).and_then(|s| s.parse::<f32>().ok()).filter(|km| km.is_finite())) {
                    (Some(i), Some(km)) => self.academy.radii[i] = km.clamp(0.0, 70.0),
                    _ => self.push_log("ERR: USE CIRCLE <NORTH|WEST|RIM> <KM>"),
                }
            }
            word if ALLOWED.contains(&word) || lesson.commands.contains(&word) => return false,
            word => self.push_log(&format!("ACADEMY: {word} IS FOR THE REAL STATION. 'HELP' LISTS WHAT WORKS IN CLASS")),
        }
        true
    }

    fn class_answer(&mut self, name: &str) {
        let Some(step) = self.academy.step().filter(|s| !s.choices.is_empty() && !self.academy.passed) else {
            self.push_log("ACADEMY: NOBODY HAS ASKED YOU ANYTHING YET");
            return;
        };
        if self.academy.lesson().is_some_and(|l| l.id != "patience") {
            // The first word is enough: 11 for 11 EARTHS
            let pick = step.choices.iter().position(|c| *c == name || c.split(' ').next() == Some(name));
            match pick {
                None => self.push_log(&format!("ERR: USE ANSWER <{}>", step.choices.join("|"))),
                Some(i) if i == step.right => {
                    self.academy.answered = true;
                    self.push_log(&format!("ACADEMY: YES, {}", step.choices[i]));
                }
                Some(_) => self.push_log(&format!("ACADEMY: NO. {}", step.wrong)),
            }
            return;
        }
        let Some(pick) = [THIMBLE, SAUCER].iter().position(|s| s.name.eq_ignore_ascii_case(name)) else {
            self.push_log("ERR: USE ANSWER <THIMBLE|SAUCER>");
            return;
        };
        if let Some(i) = self.academy.looked.iter().position(|sec| *sec < LOOK_SEC) {
            let short = [THIMBLE, SAUCER][i].name;
            self.push_log(&format!("ACADEMY: YOU MAY BE RIGHT, BUT YOU HAVEN'T LISTENED TO {short} FOR {LOOK_SEC:.0} SECONDS YET. THAT'S CALLED GUESSING"));
        } else if pick == self.academy.ticking {
            self.academy.answered = true;
            self.push_log("ACADEMY: YES. AND THE OTHER ONE IS EMPTY, WHICH YOU NOW KNOW TOO");
        } else {
            shuffle(self);
            self.push_log("ACADEMY: NO, THAT ONE IS EMPTY. I'VE SHUFFLED THEM. LISTEN TO EACH FOR LONGER THIS TIME");
        }
    }

    fn class_depth(&mut self, depth_m: f32) {
        let s = &self.progress.soundings;
        let times = s.times_too_deep(depth_m);
        if (times - 1.0).abs() <= 0.11 {
            self.academy.depth_m = Some(depth_m);
            self.push_log(&format!("ACADEMY: YES, {depth_m:.2} m"));
        } else if (times - 2.0).abs() <= 0.20 {
            self.push_log("ACADEMY: NO. THAT IS THE WAY DOWN AND THE WAY BACK. TAKE HALF THE TIME");
        } else if !s.top_is_right() {
            self.push_log("ACADEMY: NO. FIRST MARK THE VERY TOP OF THE ARCH");
        } else if !s.speed_is_right() {
            self.push_log("ACADEMY: NO. THE CURVE DOESN'T LIE ON THE ARCH YET, SO THE SPEED IS WRONG");
        } else {
            self.push_log("ACADEMY: NO. THE TIME AND THE SPEED ARE GOOD. HALF THE TIME, TIMES THE SPEED, AND 100 cm TO THE METRE");
        }
    }

    /// Class 5 has one quake at a time, which comes again every half minute.
    fn repeat_quake(&mut self) {
        let Some(at) = self.academy.quake else { return };
        let from = self.academy.quake_from;
        let since = (self.truth.mission_time_sec - from).max(0.0);
        self.truth.active_quake = SeismicEvent {
            origin_time_sec: from + (since / QUAKE_EVERY_SEC).floor() * QUAKE_EVERY_SEC,
            epicenter_x_km: at[0],
            epicenter_y_km: at[1],
            magnitude: 0.95,
            is_artificial: false,
        };
        for i in 0..3 {
            let km = from_vault(i, at);
            if since as f32 > km / SLOW_KM_S + 1.0 {
                self.academy.gaps[i] = Some(km / KM_PER_SEC);
            }
        }
    }

    /// Under the map in class 5: how long the gap was at each vault, and a circle for each.
    pub(crate) fn draw_compass(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.label(mono("SECONDS BETWEEN THE TWO SHAKES, AND YOUR CIRCLES", 10.5, AMBER));
        let area = ui
            .scope(|ui| {
                ui.spacing_mut().slider_width = 130.0;
                for (i, name) in VAULTS.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let gap = self.academy.gaps[i].map_or("  ...".into(), |s| format!("{s:4.1} s"));
                        ui.label(mono(format!("{name:<5} {gap}"), 11.0, [AMBER, GREEN, BLUE][i]));
                        ui.add(egui::Slider::new(&mut self.academy.radii[i], 0.0..=70.0).suffix(" km").fixed_decimals(1));
                    });
                }
            })
            .response
            .rect;
        self.point_out(ui.painter(), area.expand(3.0), Spot::Compass);
    }

    /// A frame around whatever the step is about.
    pub(crate) fn point_out(&self, p: &Painter, rect: Rect, spot: Spot) {
        let Some(step) = self.academy.step() else { return };
        if step.spot != Some(spot) || self.academy.passed || self.card.is_some() {
            return;
        }
        let beat = if self.inst.crt_steady { 1.0 } else { 0.65 + 0.35 * (p.ctx().input(|i| i.time) * 4.0).sin() as f32 };
        p.rect_stroke(rect, 4.0, Stroke::new(2.5, ORANGE.gamma_multiply(beat)));
    }

    /// Marit's instructions, on a strip of paper under the tabs.
    pub(crate) fn draw_lesson(&mut self, ctx: &egui::Context) {
        let Some(step) = self.academy.step() else { return };
        let done = self.academy.passed;
        let status = if done { "DONE. LOOK AROUND FOR AS LONG AS YOU LIKE, THEN PRESS NEXT".into() } else { (step.status)(self) };
        let wide = crate::shell::is_wide(ctx);
        let frame = egui::Frame::none().fill(PAPER).inner_margin(egui::Margin { left: if wide { 22.0 } else { 16.0 }, right: if wide { 22.0 } else { 12.0 }, top: 7.0, bottom: 9.0 });
        egui::TopBottomPanel::top("lesson_panel").frame(frame).show(ctx, |ui| {
            // Always as tall as three lines of text, so the station doesn't jump from step to step
            ui.set_min_height(76.0);
            let full = ui.available_rect_before_wrap();
            const KEYS_W: f32 = 300.0;
            let words = Rect::from_min_size(full.min, Vec2::new((full.width() - KEYS_W - 20.0).min(1000.0), full.height()));
            let keys = Rect::from_min_max(Pos2::new(full.right() - KEYS_W, full.top()), full.max);
            let mut w = ui.new_child(egui::UiBuilder::new().max_rect(words));
            w.spacing_mut().item_spacing.y = 5.0;
            w.horizontal(|ui| {
                ui.label(display(step.title.to_uppercase(), 11.0, PAPER_INK));
                ui.add_space(10.0);
                ui.label(mono(status, 11.0, if done { egui::Color32::from_rgb(40, 110, 60) } else { ENGRAVE_DIM }));
            });
            w.label(prose(step.text, 15.0, PAPER_INK));
            let used = w.min_rect();
            let mut k = ui.new_child(egui::UiBuilder::new().max_rect(keys).layout(Layout::top_down(Align::Max)));
            k.spacing_mut().item_spacing = Vec2::new(8.0, 9.0);
            if key(&mut k, "LEAVE THE CLASS", Cap::Light).on_hover_text("Esc").clicked() {
                self.ask_to_leave_class();
            }
            if done && key(&mut k, "NEXT", Cap::Orange).clicked() {
                self.execute_command("NEXT");
            }
            if let (Some(cmd), false) = (step.type_in, done) {
                // Fills in the command line, so the player still presses Enter
                if key(&mut k, &format!("TYPE: {cmd}"), Cap::Orange).clicked() {
                    self.cmd_input = cmd.into();
                    self.focus_cmd = true;
                }
            }
            if !step.choices.is_empty() && !done {
                k.horizontal(|ui| {
                    for name in step.choices.iter().rev() {
                        if key(ui, name, Cap::Orange).clicked() {
                            self.execute_command(&format!("ANSWER {name}"));
                        }
                    }
                });
            }
            ui.allocate_rect(used.union(k.min_rect()), egui::Sense::hover());
        });
    }

    /// The list of classes, in place of the title screen.
    pub(crate) fn draw_academy(&mut self, ctx: &egui::Context) {
        let mut begin = None;
        let mut back = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let r = ui.max_rect();
            let sixth = if self.game_started { &self.progress.sixth } else { &self.saved_sixth };
            paint_sky(ui.painter(), r, ctx.input(|i| i.time), sixth);
            let left = r.left() + r.width() * 0.075;
            let top = r.top() + r.height() * 0.15;
            let p = ui.painter();
            let title = p.text(Pos2::new(left - 1.0, top), Align2::LEFT_TOP, wide("ACADEMY"), display_font(34.0), egui::Color32::from_rgb(244, 230, 196));
            let rule = title.bottom() + 12.0;
            p.hline(left..=left + 980.0_f32.min(r.width() * 0.85), rule, Stroke::new(1.0, AMBER));
            p.rect_filled(Rect::from_min_size(Pos2::new(left, rule - 2.0), Vec2::new(120.0, 4.0)), 0.0, AMBER);

            let menu = Rect::from_min_size(Pos2::new(left, rule + 30.0), Vec2::new(420.0, 520.0));
            let mut m = ui.new_child(egui::UiBuilder::new().max_rect(menu));
            m.spacing_mut().item_spacing.y = 10.0;
            // The orange one is the first that hasn't been finished
            let next = LESSONS.iter().position(|l| !self.academy.has_done(l.id));
            for (i, l) in LESSONS.iter().enumerate() {
                let title = l.title.to_uppercase();
                let note = if self.academy.has_done(l.id) { format!("Done. {}", l.note) } else { l.note.to_string() };
                if menu_key(&mut m, i + 1, Vec2::new(420.0, 52.0), &title, &note, next == Some(i)) {
                    begin = Some(i);
                }
            }
            back |= menu_key(&mut m, LESSONS.len() + 1, Vec2::new(420.0, 52.0), "BACK", "To the menu", next.is_none());

            // Marit's covering letter
            let sheet = Rect::from_min_size(Pos2::new(left + 460.0, rule + 30.0), Vec2::new(520.0_f32.min(r.right() - left - 480.0), 10.0));
            let mut s = ui.new_child(egui::UiBuilder::new().max_rect(sheet));
            egui::Frame::none().fill(PAPER).rounding(3.0).inner_margin(26.0).show(&mut s, |ui| {
                ui.spacing_mut().item_spacing.y = 11.0;
                ui.label(display("TO WHOEVER IS NEXT", 12.0, PAPER_INK));
                for text in [
                    "I wrote this in a week when Earth had nothing to say. It's a training course in the way that the packets in the stores are soup.",
                    "Each class takes a few minutes, and you can take them in any order. The first time I'll point at things. The second time I won't, and the answer will be different.",
                    "You'll be working on a practice station. Your own waits where you left it, and nothing you do in here goes in anybody's log. There are no marks. There's nobody here to give them.",
                    "The stars are made up. I named them after what was on the draining board.",
                ] {
                    ui.label(prose(text, 16.0, PAPER_INK));
                }
                ui.label(prose("Marit Oyelaran", 16.0, ENGRAVE_DIM));
            });
        });
        if back {
            self.academy.open = false;
        } else if let Some(n) = begin {
            self.begin_lesson(n);
        }
    }
}
