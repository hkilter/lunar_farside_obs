//! Pulsar timing: come back to the same star several times and see how far its beat has drifted
//! from a perfect clock. What the drift looks like says what is happening to the star.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::pulsars;
use crate::story::Card;
use crate::theme::{scatter, BLUE};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Sessions needed before the pattern is clear.
pub const POINTS: usize = 6;
/// How long one session has to stay locked.
pub const DWELL_SEC: f32 = 8.0;
/// The station clock must be closer to true than this, in microseconds.
pub const MAX_DRIFT_US: f32 = 25.0;

pub const REFERENCE: &str = "B0329+54";
pub const ANOMALY: &str = "ANOMALY-09";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    SpinDown,
    Glitch,
    Wander,
    Companion,
    Kept,
}

pub fn kind(name: &str) -> Kind {
    match name {
        "B0525+21" => Kind::Glitch,
        "B1642-03" => Kind::Wander,
        REFERENCE => Kind::Companion,
        ANOMALY => Kind::Kept,
        _ => Kind::SpinDown,
    }
}

/// How late the pulse is at session `k`, in milliseconds, against a clock that never changes.
pub fn residual_ms(name: &str, k: usize) -> f32 {
    let seed = name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let noise = (scatter(seed.wrapping_add(k as u32)) - 0.5) * 0.3;
    let t = k as f32;
    let slowing = 0.35 * t * t;
    noise
        + match kind(name) {
            Kind::SpinDown => slowing,
            Kind::Glitch => slowing - if k >= 3 { 2.5 * (t - 2.0) } else { 0.0 },
            Kind::Wander => slowing + 1.6 * (1.9 * t).sin(),
            Kind::Companion => 0.05 * t * t + 2.0 * (1.3 * t).sin(),
            Kind::Kept => -noise * 0.9,
        }
}

pub fn verdict(name: &str) -> (&'static str, &'static str) {
    match kind(name) {
        Kind::SpinDown => (
            "It is slowing down",
            "Each session it arrives a little later than a perfect clock would, and the lateness grows faster and faster. The star is spinning down. It pays for its beam with its own rotation, and every natural pulsar does.",
        ),
        Kind::Glitch => (
            "It jumped",
            "Slowing, slowing, and then, between two sessions, suddenly early. The star sped up all at once. Either its crust cracked and settled, or the liquid inside, which spins freely, caught hold of the crust and gave it a shove. It is called a glitch. This star has done it before.",
        ),
        Kind::Wander => (
            "It wanders",
            "Early and late by turns, on top of the usual slowing. Nobody is sure why. The star may be wobbling like a top, or its magnetic field may be switching between two states. People have timed this one for decades without settling it.",
        ),
        Kind::Companion => (
            "Something may be pulling on it",
            "Your calibration star keeps time with a slow swing in it: early, late, early. A planet tugging the star to and fro would do that. One was claimed in 1979, given up in the nineties, and claimed again in 2017. Here the swing takes minutes. In the sky it takes decades, and the argument is still open.",
        ),
        Kind::Kept => (
            "It does not slow down",
            "Six sessions, and the points lie on a straight line. Not nearly straight. Straight. No slowing, no jump, no wander. Marit wrote that only two kinds of clock keep perfect time: one that nobody has ever built, and one that someone keeps correcting.",
        ),
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Session {
    pub name: String,
    pub dwell: f32,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TimingLog {
    pub points: BTreeMap<String, Vec<f32>>,
    pub session: Option<Session>,
}

impl TimingLog {
    pub fn count(&self, name: &str) -> usize {
        self.points.get(name).map_or(0, Vec::len)
    }

    pub fn finished(&self, name: &str) -> bool {
        self.count(name) >= POINTS
    }

    /// Pulsars timed all the way, not counting the anomaly.
    pub fn stars_finished(&self) -> usize {
        self.points.iter().filter(|(n, p)| n.as_str() != ANOMALY && p.len() >= POINTS).count()
    }
}

pub fn verdict_card(name: &str) -> Card {
    let (title, text) = verdict(name);
    let who = if name == ANOMALY { name.to_string() } else { format!("PSR {name}") };
    Card::new(&format!("{who}, TIMED {POINTS} TIMES"), title, &[text], "CARRY ON")
}

impl LunarTerminalApp {
    /// The known source the fold is locked on to, if any.
    pub(crate) fn locked_target(&self) -> Option<&'static str> {
        if !self.fold.is_locked() {
            return None;
        }
        let period_fits = |p: f32| (self.fold.fold_period_sec - p).abs() < 0.02;
        if let Some(p) = self.progress.survey.as_deref().and_then(pulsars::find) {
            if self.inst.angular_separation(p.ra_deg, p.dec_deg) < 5.0 && period_fits(p.period_sec) {
                return Some(p.name);
            }
        }
        let a = &self.truth.anomaly;
        if self.anomaly.stage >= 2 && self.inst.angular_separation(a.ra_deg, a.dec_deg) < 5.5 && period_fits(a.period_sec) {
            return Some(ANOMALY);
        }
        (self.inst.angular_separation(53.24, 54.57) < 6.0 && period_fits(0.7145)).then_some(REFERENCE)
    }

    pub(crate) fn start_timing(&mut self) {
        let Some(name) = self.locked_target() else {
            self.push_log("TIMING: LOCK ON TO A PULSAR FIRST. THE FOLD HAS TO SAY 'LOCKED'");
            return;
        };
        if self.progress.timing.finished(name) {
            self.card = Some(verdict_card(name));
        } else if self.inst.rb_clock_drift_us.abs() > MAX_DRIFT_US {
            self.push_log(&format!(
                "TIMING: THE STATION CLOCK IS {:.0} us OUT. TYPE 'CALIBRATE CLOCK', LOCK AGAIN, THEN 'TIME'",
                self.inst.rb_clock_drift_us
            ));
        } else {
            self.progress.timing.session = Some(Session { name: name.into(), dwell: 0.0 });
            self.push_log(&format!("TIMING: SESSION STARTED ON {name}. HOLD THE LOCK FOR {DWELL_SEC:.0} SECONDS"));
        }
    }

    pub(crate) fn update_timing(&mut self, dt: f32) {
        let Some(mut s) = self.progress.timing.session.take() else { return };
        if self.earth_leak() > 0.3 {
            // Too noisy to time anything. The session waits.
        } else if self.locked_target() == Some(s.name.as_str()) {
            s.dwell += dt;
        } else {
            s.dwell = 0.0;
        }
        if s.dwell < DWELL_SEC {
            self.progress.timing.session = Some(s);
            return;
        }
        let points = self.progress.timing.points.entry(s.name.clone()).or_default();
        points.push(residual_ms(&s.name, points.len()));
        let (n, late) = (points.len(), points[points.len() - 1]);
        self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
        self.push_log(&format!("TIMING: {} SESSION {n}/{POINTS}: {late:+.2} ms AGAINST A PERFECT CLOCK", s.name));
        if n >= POINTS {
            self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
            self.card = Some(verdict_card(&s.name));
            let (stars, need) = (self.progress.timing.stars_finished(), crate::ripples::NEED);
            if s.name != ANOMALY && !self.progress.ripples.claimed {
                self.push_log(&format!("TIMING: {stars} STARS TIMED TO THE END, {need} NEEDED TO 'COMPARE' THEM ALL"));
            }
        } else {
            self.notify("TIMING", &format!("{} session {n} of {POINTS}", s.name), BLUE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points(name: &str) -> Vec<f32> {
        (0..POINTS).map(|k| residual_ms(name, k)).collect()
    }

    #[test]
    fn each_kind_of_star_leaves_its_own_mark() {
        let plain = points("B1919+21");
        assert!(plain.windows(2).skip(1).all(|w| w[1] > w[0]), "{plain:?}");
        let jumped = points("B0525+21");
        assert!(jumped[3] < jumped[2], "{jumped:?}");
        let kept = points(ANOMALY);
        assert!(kept.iter().all(|r| r.abs() < 0.05), "{kept:?}");
        let swing = points(REFERENCE);
        assert!(swing.iter().any(|r| *r > 1.0) && swing.iter().any(|r| *r < -0.5), "{swing:?}");
        for p in pulsars::ATLAS {
            assert!(points(p.name).iter().all(|r| r.abs() < 12.0));
        }
    }
}
