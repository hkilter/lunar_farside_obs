//! Small things that happen on quiet nights. Each comes once, sets off no alarm and is never explained.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::finds::WREN;
use crate::theme::scatter;
use crate::weather::Phase;
use serde::{Deserialize, Serialize};

/// Quiet time before the first one, in seconds of play.
const FIRST_AFTER_SEC: f32 = 150.0;
/// The beat of the calibration star, and of other things.
const BEAT_SEC: f32 = 0.7145;
const KETTLE_SEC: f32 = 180.0;
const KETTLE_W: f32 = 60.0;
/// How far Perdix goes, in metres.
const TRIP_M: f32 = 110.0;
/// Seconds between one tap and the next.
pub const GAPS: [u32; 5] = [2, 3, 5, 7, 11];

/// In the order they come, as far as the story allows.
const ALL: [&str; 6] = ["kettle", "rollcall", "perdix", "note", "shift", "knock"];

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Incidents {
    /// Those that have begun.
    pub seen: Vec<String>,
    /// Quiet time since the last one.
    quiet_sec: f32,
    kettle_left_sec: f32,
    trip: Option<Trip>,
    knock: Option<Knock>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Trip {
    home_m: [f32; 2],
    away_m: [f32; 2],
    waited_sec: f32,
}

#[derive(Clone, Serialize, Deserialize)]
struct Knock {
    /// Mission time of the first tap.
    start: f64,
    taps: usize,
}

/// When tap number `tap` of a round comes, counting from 0.
pub fn tap_time(start: f64, tap: usize) -> f64 {
    start + GAPS[..tap].iter().sum::<u32>() as f64
}

/// Ground motion `age_sec` after a tap.
pub fn tap_motion(age_sec: f64) -> f32 {
    if !(0.0..5.0).contains(&age_sec) {
        return 0.0;
    }
    let age = age_sec as f32;
    0.9 * (-age * 9.0).exp() * (age * 20.0).cos()
}

impl Knock {
    fn time_of(&self, tap: usize) -> f64 {
        tap_time(self.start, tap)
    }
}

impl Incidents {
    pub fn has(&self, id: &str) -> bool {
        self.seen.iter().any(|s| s == id)
    }

    fn wait_sec(&self) -> f32 {
        match self.seen.len() {
            0 => FIRST_AFTER_SEC,
            n => 240.0 + 180.0 * scatter(n as u32),
        }
    }

    /// What the galley is drawing.
    pub fn load_w(&self) -> f32 {
        if self.kettle_left_sec > 0.0 { KETTLE_W } else { 0.0 }
    }

    /// Ground motion from the last tap, the same at every vault.
    pub fn motion(&self, now: f64) -> f32 {
        let Some(knock) = self.knock.as_ref().filter(|k| k.taps > 0) else { return 0.0 };
        tap_motion(now - knock.time_of(knock.taps - 1))
    }

    /// How far along the kettle is, 0 when it is off.
    pub fn kettle(&self) -> f32 {
        if self.kettle_left_sec > 0.0 { (1.0 - self.kettle_left_sec / KETTLE_SEC).clamp(0.01, 1.0) } else { 0.0 }
    }

    pub fn is_knocking(&self) -> bool {
        self.knock.is_some()
    }

    /// The knocking has become the story's business.
    pub fn skip_knock(&mut self) {
        if !self.has("knock") {
            self.seen.push("knock".into());
        }
    }
}

fn is_near(a: [f32; 2], b: [f32; 2]) -> bool {
    crate::finds::distance(a, b) < 5.0
}

impl LunarTerminalApp {
    /// The masts report in at nightfall.
    pub(crate) fn roll_call(&mut self, one_more: bool) {
        if self.is_off(crate::seventh::BEACONS) {
            return;
        }
        let mut line = String::from("MASTS: NIGHT ROLL CALL.");
        for (n, up) in self.inst.array_nodes_online.iter().enumerate() {
            line += &format!(" NODE {n} {}.", if *up { "OK" } else { "DOWN" });
        }
        if one_more || self.progress.sixth.has_mast() {
            line += " NODE 5 OK.";
        }
        self.push_log(&line);
    }

    /// Night, after chapter 2, with nothing else going on.
    pub(crate) fn is_quiet(&self) -> bool {
        let i = &self.progress.incidents;
        self.campaign.chapter_completed[1]
            && !self.truth.is_day()
            && self.progress.storm.phase == Phase::Clear
            && self.earth_leak() == 0.0
            && !self.progress.eclipse.running()
            && !self.anomaly.brownout_alert_active
            && i.kettle_left_sec <= 0.0
            && i.trip.is_none()
            && i.knock.is_none()
    }

    fn may_happen(&self, id: &str) -> bool {
        match id {
            "kettle" => self.facility.battery_wh > 1200.0 && !self.is_off(crate::seventh::KETTLE),
            // On its pad, and only once the player has driven it, or its archive note would give this away.
            "perdix" => {
                self.rover.pos_m[0].hypot(self.rover.pos_m[1]) < 65.0
                    && is_near(self.rover.pos_m, self.rover.target_m)
                    && self.rover.active_task.is_none()
                    && self.rover.battery_pct > 30.0
                    && self.progress.entries.iter().any(|e| e == "perdix")
            }
            // It speaks of the patch of sky.
            "note" => self.anomaly.stage >= 1,
            "shift" => WREN.iter().any(|w| self.progress.finds.iter().any(|f| f == w)),
            "knock" => self.progress.message.read[0],
            _ => true,
        }
    }

    pub(crate) fn update_incidents(&mut self, dt: f32) {
        self.update_kettle(dt);
        self.update_trip(dt);
        self.update_knock();
        if !self.is_quiet() {
            return;
        }
        let i = &mut self.progress.incidents;
        i.quiet_sec += dt;
        if i.quiet_sec < i.wait_sec() {
            return;
        }
        let next = ALL.into_iter().find(|id| !self.progress.incidents.has(id) && self.may_happen(id));
        let i = &mut self.progress.incidents;
        let Some(id) = next else {
            // Not the moment the story allows another: a minute after.
            i.quiet_sec = i.wait_sec() - 60.0;
            return;
        };
        i.quiet_sec = 0.0;
        i.seen.push(id.into());
        match id {
            "kettle" => i.kettle_left_sec = KETTLE_SEC,
            "rollcall" => self.roll_call(true),
            "perdix" => {
                let home_m = self.rover.pos_m;
                let away_m = [home_m[0], home_m[1] - TRIP_M];
                i.trip = Some(Trip { home_m, away_m, waited_sec: 0.0 });
                self.rover.target_m = away_m;
            }
            "shift" => self.push_log("STATION: OPERATOR T. WREN SIGNED OFF. SHIFT LENGTH: 6 YEARS, 41 DAYS"),
            // Just after a whole second, so that the times in the log are exactly as far apart as the taps.
            "knock" => i.knock = Some(Knock { start: self.truth.mission_time_sec.ceil() + 0.2, taps: 0 }),
            // The archive picks up the note by itself.
            _ => {}
        }
    }

    fn update_kettle(&mut self, dt: f32) {
        let left = &mut self.progress.incidents.kettle_left_sec;
        if *left > 0.0 {
            *left -= dt;
            if *left <= 0.0 {
                self.audio_bridge.trigger_cue(UiSoundCue::Keystroke);
                self.push_log("POWER: GALLEY CIRCUIT, 3 MIN. OPERATOR PRESENT: YES");
            }
        }
    }

    fn update_trip(&mut self, dt: f32) {
        let Some(trip) = &mut self.progress.incidents.trip else { return };
        let going = self.rover.target_m == trip.away_m;
        if !going && self.rover.target_m != trip.home_m || self.rover.active_task.is_some() {
            // The player has sent it somewhere else.
            self.progress.incidents.trip = None;
        } else if going && is_near(self.rover.pos_m, trip.away_m) {
            trip.waited_sec += dt;
            if trip.waited_sec >= BEAT_SEC {
                self.rover.target_m = trip.home_m;
            }
        } else if !going && is_near(self.rover.pos_m, trip.home_m) {
            self.progress.incidents.trip = None;
            self.push_log("ROVER: RETURNED TO PAD. REASON FOR TRIP: ASKED");
        }
    }

    fn update_knock(&mut self) {
        let now = self.truth.mission_time_sec;
        let Some(knock) = &mut self.progress.incidents.knock else { return };
        if knock.taps > GAPS.len() {
            if now > knock.time_of(GAPS.len()) + 2.0 {
                self.progress.incidents.knock = None;
            }
        } else if now >= knock.time_of(knock.taps) {
            knock.taps += 1;
            self.audio_bridge.trigger_cue(UiSoundCue::Tap);
            self.push_log("SEISMIC: ONE TAP, ALL THREE VAULTS AT ONCE. NO SOURCE");
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    impl Incidents {
        /// Makes `id` the next to come, as soon as it is quiet.
        pub fn only_left(id: &str) -> Self {
            let seen = ALL.iter().filter(|a| **a != id).map(|a| a.to_string()).collect();
            Self { seen, quiet_sec: 1000.0, ..Default::default() }
        }

        pub fn none_yet_but_due() -> Self {
            Self { quiet_sec: 1000.0, ..Default::default() }
        }
    }
}
