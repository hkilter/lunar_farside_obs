//! Two things that spoil the quiet: the Earth peeping over the crater rim, and proton storms.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::theme::{scatter, RED};
use rand::Rng;
use serde::{Deserialize, Serialize};

/// The Moon rocks a little as it goes round. Every so often that lifts the Earth's edge over the
/// rim, and its radio stations with it.
pub const LEAK_EVERY_SEC: f64 = 400.0;
pub const LEAK_LASTS_SEC: f64 = 55.0;
/// Shortwave broadcast bands, which are the loudest thing the Earth has at these frequencies.
pub const BROADCAST_MHZ: [f32; 6] = [6.1, 9.6, 11.8, 15.3, 17.8, 21.6];

/// How much of the Earth's noise is getting over the rim, 0 to 1.
pub fn leak(played_sec: f64) -> f32 {
    let into = played_sec.rem_euclid(LEAK_EVERY_SEC) - (LEAK_EVERY_SEC - LEAK_LASTS_SEC);
    if into <= 0.0 {
        return 0.0;
    }
    ((into / LEAK_LASTS_SEC * std::f64::consts::PI).sin() * 1.6).clamp(0.0, 1.0) as f32
}

/// Seconds until the Earth next shows, or 0 while it does.
pub fn leak_in_sec(played_sec: f64) -> f32 {
    (LEAK_EVERY_SEC - LEAK_LASTS_SEC - played_sec.rem_euclid(LEAK_EVERY_SEC)).max(0.0) as f32
}

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
pub enum Phase {
    #[default]
    Clear,
    Warning,
    Raging,
}

pub const WARN_SEC: f32 = 25.0;
pub const RAGE_SEC: f32 = 30.0;
/// Health a raised mast loses each second, give or take.
const DAMAGE_PER_SEC: f32 = 1.3;
/// A mast this worn switches itself off.
pub const TRIP_BELOW: f32 = 50.0;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Storm {
    /// Play time of the next storm; 0 before the first is planned.
    pub next_at: f64,
    pub phase: Phase,
    pub left_sec: f32,
    pub stowed: bool,
    pub count: u32,
    /// The fold has stayed locked for all of this storm so far.
    pub lock_held: bool,
    pub ridden: bool,
    pub seen: bool,
}

impl LunarTerminalApp {
    /// The Earth's noise over the rim right now. Nothing before chapter 4.
    pub(crate) fn earth_leak(&self) -> f32 {
        if self.campaign.chapter >= 4 {
            leak(self.progress.played_sec)
        } else {
            0.0
        }
    }

    pub(crate) fn update_rim(&mut self) {
        let on = self.earth_leak() > 0.0;
        if on && !self.leak_was_on {
            self.progress.rim_seen = true;
            self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
            self.push_log("WARN: THE MOON HAS ROCKED THE EARTH'S EDGE OVER THE RIM. ITS BROADCASTS ARE IN THE BAND FOR ABOUT A MINUTE");
        } else if !on && self.leak_was_on {
            self.push_log("EARTH IS BELOW THE RIM AGAIN. THE BAND IS CLEAN");
            self.tape_is_in();
        }
        self.leak_was_on = on;
        self.update_stranger();
    }

    pub(crate) fn stow_masts(&mut self, stow: bool) {
        if self.progress.storm.stowed == stow {
            self.push_log(if stow { "MASTS: ALREADY STOWED" } else { "MASTS: ALREADY UP" });
            return;
        }
        self.progress.storm.stowed = stow;
        self.inst.high_voltage_enabled = !stow;
        self.fold.reset();
        self.push_log(if stow {
            "MASTS: FOLDED FLAT AND EARTHED. THE ARRAY IS DEAF UNTIL 'MASTS RAISE'"
        } else {
            "MASTS: RAISED. PREAMP HV ON"
        });
    }

    fn begin_storm(&mut self, why: &str) {
        let s = &mut self.progress.storm;
        s.phase = Phase::Warning;
        s.left_sec = WARN_SEC;
        s.seen = true;
        s.count += 1;
        self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
        self.notify("PROTON STORM COMING", "Stow the masts and lose the sky, or stay up and risk them", RED);
        self.push_log(&format!(
            "ALERT: {why}. PROTONS ARRIVE IN {WARN_SEC:.0} s. 'MASTS STOW' SAVES THE MASTS BUT YOU GO DEAF; STAY UP AND THEY WEAR"
        ));
    }

    pub(crate) fn update_storm(&mut self, dt: f32) {
        let now = self.progress.played_sec;
        if self.progress.storm.stowed {
            self.inst.high_voltage_enabled = false;
        }
        // An X-class flare on the real Sun brings one too.
        let x_flare = self.use_live_data
            && self.observatory.data.lock().unwrap().current_xray().is_some_and(|f| f >= 1e-4);
        // Not on top of one that is already on its way.
        let real = x_flare && !self.x_flare_seen && !self.progress.shock.is_on_its_way();
        self.x_flare_seen = x_flare;

        match self.progress.storm.phase {
            Phase::Clear => {
                // Not in the guided first chapter, and not while Node 2 is the story.
                if !self.campaign.chapter_completed[0] || self.campaign.chapter == 4 || self.progress.ninth.is_busy() {
                    return;
                }
                let s = &mut self.progress.storm;
                if s.next_at == 0.0 {
                    s.next_at = now + self.rng.gen_range(300.0..540.0);
                }
                let due = now >= s.next_at;
                if !(due || real) {
                    return;
                }
                s.next_at = now + self.rng.gen_range(420.0..780.0);
                if self.truth.is_day() {
                    self.begin_storm(if real { "X-CLASS FLARE ON THE REAL SUN" } else { "SOLAR PROTON EVENT" });
                } else {
                    self.push_log("SPACE-WX: A PROTON STORM IS CROSSING THE NEAR SIDE. IT IS NIGHT HERE, AND THE MOON IS IN THE WAY");
                }
            }
            Phase::Warning => {
                self.progress.storm.left_sec -= dt;
                if self.progress.storm.left_sec <= 0.0 {
                    let s = &mut self.progress.storm;
                    s.phase = Phase::Raging;
                    s.left_sec = RAGE_SEC;
                    s.lock_held = !s.stowed && self.fold.is_locked();
                    self.push_log(if self.progress.storm.stowed {
                        "SPACE-WX: THE STORM IS HERE. MASTS ARE FLAT AND SAFE"
                    } else {
                        "CRIT: THE STORM IS HERE AND THE MASTS ARE UP. THEY ARE TAKING DAMAGE"
                    });
                }
            }
            Phase::Raging => {
                self.progress.storm.left_sec -= dt;
                let stowed = self.progress.storm.stowed;
                if !stowed {
                    self.truth.solar_flux_index = self.truth.solar_flux_index.max(3.0);
                    self.progress.storm.lock_held &= self.fold.is_locked();
                    let mut tripped = Vec::new();
                    for n in 0..5 {
                        if !self.inst.array_nodes_online[n] {
                            continue;
                        }
                        let rate = DAMAGE_PER_SEC * (0.5 + scatter(self.progress.storm.count * 5 + n as u32));
                        let health = &mut self.inst.array_node_health[n];
                        *health = (*health - rate * dt).max(20.0);
                        if *health < TRIP_BELOW {
                            self.inst.array_nodes_online[n] = false;
                            tripped.push(n);
                        }
                    }
                    for n in tripped {
                        self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
                        self.push_log(&format!("CRIT: NODE {n} HAS TRIPPED. SEND PERDIX TO REPAIR IT (F8)"));
                    }
                }
                if self.progress.storm.left_sec <= 0.0 {
                    self.progress.storm.phase = Phase::Clear;
                    if stowed {
                        self.push_log("SPACE-WX: THE STORM HAS PASSED");
                        self.stow_masts(false);
                    } else {
                        self.progress.storm.ridden |= self.progress.storm.lock_held;
                        let up = self.inst.array_nodes_online.iter().filter(|b| **b).count();
                        self.push_log(&format!(
                            "SPACE-WX: THE STORM HAS PASSED. {up}/5 MASTS STILL WORKING{}",
                            if up < 5 { ". FEWER MASTS MEANS MORE NOISE" } else { "" }
                        ));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_earth_shows_briefly_and_on_time() {
        assert_eq!(leak(0.0), 0.0);
        assert_eq!(leak(340.0), 0.0);
        assert!(leak(372.0) > 0.99);
        assert_eq!(leak(401.0), 0.0);
        assert!((leak_in_sec(300.0) - 45.0).abs() < 0.01);
        assert_eq!(leak_in_sec(372.0), 0.0);
        let on = (0..4000).filter(|s| leak(*s as f64 / 10.0) > 0.0).count();
        assert!((540..=550).contains(&on), "{on}");
    }
}
