//! Small regular ticks in the ground after sunrise, and where they come from. The seismometers that
//! Apollo 17 left behind heard the same thing every lunar morning.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::story::Card;
use crate::theme::scatter;
use crate::types::InstrumentMode;
use serde::{Deserialize, Serialize};

/// Seconds of ticking after a sunrise, and before the first tick.
const LASTS_SEC: f32 = 300.0;
const FIRST_SEC: f32 = 4.0;
/// Where it comes from, on the map of the vaults, and how near the player has to get.
pub const SOURCE_KM: [f32; 2] = [0.0, 0.0];
const FOUND_WITHIN_KM: f32 = 5.0;
/// As fast as the first waves of a moonquake.
const SPEED_KM_S: f32 = 4.2;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Creaks {
    /// Mission time of the last sunrise.
    since: Option<f64>,
    pub found: bool,
}

/// When tick number `k` happens, in seconds after sunrise. They come further apart as it warms through.
fn tick_at(k: u32) -> f32 {
    let n = k as f32;
    FIRST_SEC + 3.2 * n + 0.06 * n * n + 0.6 * scatter(k * 17 + 3)
}

fn creak(age: f32) -> f32 {
    if (0.0..2.0).contains(&age) { 0.55 * (-age * 6.0).exp() * (age * 42.0).cos() } else { 0.0 }
}

impl Creaks {
    fn into(&self, now: f64) -> Option<f32> {
        let into = (now - self.since?) as f32;
        (0.0..LASTS_SEC).contains(&into).then_some(into)
    }

    pub fn sounding(&self, now: f64) -> bool {
        self.into(now).is_some_and(|t| t > FIRST_SEC)
    }

    /// Ground motion at a vault. The nearer ones hear each tick a little earlier.
    pub fn motion(&self, now: f64, vault_km: [f32; 2]) -> f32 {
        let Some(into) = self.into(now) else { return 0.0 };
        let late = crate::finds::distance(vault_km, SOURCE_KM) / SPEED_KM_S;
        (0..).map(tick_at).take_while(|t| t + late <= into).map(|t| creak(into - late - t)).sum()
    }
}

fn found_card(knows_taps: bool) -> Card {
    let mut body = vec![
        "Three circles, and they cross in the middle of the map. You are sitting in the middle of the map.",
        "It's the station. It has been shrinking all night, and now the Sun is on it and it is stretching, one bolt at a time. It has done that every month since it was built. Nobody had asked it what the matter was.",
    ];
    if knows_taps {
        body.push("So that's how to tell them apart. A creak comes from somewhere, and one vault always hears it first. The other ones come to all three at the same moment, and from nowhere.");
    }
    body.push("You say good morning to it. There isn't anybody to hear you, and it seems rude not to.");
    Card::new("SUNRISE", "Only the house", &body, "PUT THE KETTLE ON")
}

impl LunarTerminalApp {
    /// The Sun has just come up.
    pub(crate) fn begin_creaking(&mut self) {
        if !self.campaign.chapter_completed[1] || self.progress.ninth.is_busy() {
            return;
        }
        let c = &mut self.progress.creaks;
        c.since = Some(self.truth.mission_time_sec);
        let say = if c.found {
            "SEISMIC: THE STATION IS TICKING AS IT WARMS. GOOD MORNING"
        } else {
            "SEISMIC: SMALL REGULAR TICKS SINCE SUNRISE. NOT A QUAKE. LOOK AT THE AMBER CIRCLES ON F2"
        };
        self.push_log(say);
    }

    /// There is ticking to be traced.
    pub(crate) fn creaks_to_find(&self) -> bool {
        let c = &self.progress.creaks;
        !c.found && c.sounding(self.truth.mission_time_sec) && !self.progress.ninth.is_silent()
    }

    pub(crate) fn creaks_hint(&self) -> Option<String> {
        (self.inst.mode == InstrumentMode::Seismometer && self.creaks_to_find())
            .then(|| "THE TICKING: EACH AMBER CIRCLE IS HOW FAR IT IS FROM ONE VAULT. CLICK ON THE MAP WHERE ALL THREE CROSS".into())
    }

    /// The player has marked a place on the map. Returns whether it is where the ticking comes from.
    pub(crate) fn traces_the_creaking(&mut self, at_km: [f32; 2]) -> bool {
        if !self.creaks_to_find() || crate::finds::distance(at_km, SOURCE_KM) > FOUND_WITHIN_KM {
            return false;
        }
        self.progress.creaks.found = true;
        self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
        self.push_log("SEISMIC: THE TICKING COMES FROM DAEDALUS-01. THAT IS HERE");
        let knows_taps = self.progress.incidents.has("knock") || self.progress.sixth.stage > crate::sixth::Stage::Waiting;
        self.card = Some(found_card(knows_taps));
        self.autosave();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_ticks_after_sunrise_slows_down_and_stops() {
        let c = Creaks { since: Some(1.797e9), found: false };
        let loudest = |from: f32, to: f32| {
            ((from * 60.0) as u32..(to * 60.0) as u32)
                .map(|k| c.motion(1.797e9 + k as f64 / 60.0, [0.0, 32.0]).abs())
                .fold(0.0, f32::max)
        };
        assert_eq!(loudest(0.0, FIRST_SEC), 0.0);
        assert!(loudest(12.0, 20.0) > 0.3);
        assert_eq!(loudest(LASTS_SEC, LASTS_SEC + 20.0), 0.0);
        assert!(tick_at(40) - tick_at(39) > tick_at(2) - tick_at(1) + 2.0);
        // The clock may have been set back by an older save.
        assert_eq!(c.motion(1.7e9, [0.0, 32.0]), 0.0);
        assert_eq!(Creaks::default().motion(1.797e9, [0.0, 32.0]), 0.0);
    }
}
