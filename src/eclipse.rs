//! A lunar eclipse, from the side that can't see it.
//!
//! The Moon is only eclipsed when it is full, and then it is the middle of the night at Daedalus.
//! What reaches the far side is that the relay loses its sunlight and goes silent, and that the
//! rock of the near side, suddenly cold, cracks loudly enough for the vaults to hear.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::incidents::tap_motion;
use crate::observatory::{unix_now, utc_parts};
use crate::story::Card;
use crate::theme::{scatter, BLUE};
use crate::types::InstrumentMode;
use serde::{Deserialize, Serialize};

/// The middle of every total lunar eclipse from 2028 to 2051, in Unix time, to about a minute.
/// Worked out as in Meeus, Astronomical Algorithms, chapter 54; the ones up to 2040 were compared
/// with NASA's tables.
const TOTAL: [i64; 21] = [
    1_861_894_320, 1_877_138_580, 1_892_500_920, 1_966_518_840, 1_981_738_980, 1_997_118_780, 2_012_381_700,
    2_086_380_780, 2_101_690_320, 2_117_023_200, 2_221_645_560, 2_236_878_180, 2_310_906_600, 2_326_240_320,
    2_341_510_620, 2_356_860_000, 2_430_869_160, 2_446_108_440, 2_461_474_380, 2_535_489_120, 2_550_712_860,
];
/// How near the middle of a real one the Sun's clock has to be for it to begin by itself.
const REAL_HALF_SEC: f64 = 1.75 * 3600.0;

// Seconds since the shadow touched. A real one takes three or four hours.
const APPROACH: f32 = -12.0;
const TOTAL_AT: f32 = 50.0;
const TOTAL_ENDS: f32 = 190.0;
const ENDS: f32 = 240.0;
/// In the middle the ground holds still for this long, once the anomaly has been noticed.
const STILL: std::ops::Range<f32> = 113.5..126.5;
/// About how far apart the cracks are.
const SLOT: f32 = 1.9;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Eclipse {
    /// How far along it is. Not saved: a loaded game goes back to the real Sun.
    #[serde(skip)]
    into: Option<f32>,
    /// Sat through to the end.
    pub seen: u32,
    /// The ground was put on paper while the shadow was complete.
    pub recorded: bool,
    /// So was the silence in the middle.
    pub gap_recorded: bool,
    /// The last real one that began by itself.
    last_real: i64,
}

pub fn next_total(unix_sec: f64) -> Option<i64> {
    TOTAL.into_iter().find(|t| *t as f64 > unix_sec)
}

pub(crate) fn date(unix_sec: i64) -> String {
    let (y, m, d, _) = utc_parts(unix_sec as f64);
    format!("{d:02}/{m:02}/{y}")
}

impl Eclipse {
    pub fn running(&self) -> bool {
        self.into.is_some()
    }

    /// The relay has no sunlight.
    pub fn relay_is_dark(&self) -> bool {
        self.into.is_some_and(|t| (TOTAL_AT * 0.5..TOTAL_ENDS + 20.0).contains(&t))
    }

    fn is_total(&self) -> bool {
        self.into.is_some_and(|t| (TOTAL_AT..TOTAL_ENDS).contains(&t))
    }

    /// The middle, when nothing in the ground moves at all.
    pub fn is_still(&self, holds_still: bool) -> bool {
        holds_still && self.into.is_some_and(|t| STILL.contains(&t))
    }

    pub fn banner(&self) -> Option<String> {
        let t = self.into?;
        Some(if t < TOTAL_AT {
            format!(" ECLIPSE: TOTAL IN {:.0}s ", TOTAL_AT - t)
        } else if t < TOTAL_ENDS {
            format!(" ECLIPSE: TOTAL FOR {:.0}s MORE ", TOTAL_ENDS - t)
        } else {
            " ECLIPSE: THE LIGHT IS COMING BACK ".into()
        })
    }

    /// Ground motion from cracking rock, a little different at each vault.
    pub fn motion(&self, vault: usize, holds_still: bool) -> f32 {
        let Some(t) = self.into.filter(|t| *t > 0.0) else { return 0.0 };
        // It comes on as the ground cools, tires, and starts again as the light returns.
        let strength = |at: f32| match at {
            a if a < TOTAL_AT * 0.5 || a > ENDS - 10.0 => 0.0,
            a if a < TOTAL_AT => (a - TOTAL_AT * 0.5) / (TOTAL_AT * 0.5),
            a if a < TOTAL_ENDS => 1.0 - 0.6 * (a - TOTAL_AT) / (TOTAL_ENDS - TOTAL_AT),
            _ => 0.7,
        };
        let slot = (t / SLOT) as u32;
        (slot.saturating_sub(3)..=slot)
            .map(|k| {
                let at = k as f32 * SLOT + 1.4 * scatter(k * 7 + 1);
                if holds_still && STILL.contains(&at) {
                    return 0.0;
                }
                let arrives = at + 0.25 * scatter(k * 7 + 2 + vault as u32);
                tap_motion((t - arrives) as f64) * strength(at) * (0.25 + 0.6 * scatter(k * 7 + 5))
            })
            .sum()
    }

    /// A loaded game, or a Sun moved by hand, has no eclipse going on.
    pub fn call_off(&mut self) {
        self.into = None;
    }
}

fn card() -> Card {
    Card::new(
        "ECLIPSE",
        "The other side of the dark",
        &[
            "The Sun, the Earth and the Moon are about to stand in line. Everyone on the night half of the Earth can go outside and watch the Moon turn red.",
            "You can't. The near side is only full in the middle of your night, and nothing in your sky will change.",
            "But the relay lives on sunlight, and it is about to have none. And on the other side of this rock the ground is going to cool by well over a hundred degrees in an hour or so. Rock that cools that fast cracks.",
            "Go to F2. When the shadow is complete, PRINT the ground.",
        ],
        "LISTEN",
    )
}

impl LunarTerminalApp {
    /// SUN ECLIPSE: moves the Sun to the next real one.
    pub(crate) fn practise_eclipse(&mut self) {
        if !self.campaign.chapter_completed[0] {
            self.push_log("ECLIPSE: FINISH CHAPTER 1 FIRST. YOU WILL NEED THE RELAY FOR IT");
            return;
        }
        if self.progress.sixth.stage == crate::sixth::Stage::Knocking {
            self.push_log("ECLIPSE: NOT NOW. SOMETHING IS KNOCKING, AND YOU WOULD NOT HEAR IT");
            return;
        }
        if self.progress.ninth.is_busy() {
            self.push_log("ECLIPSE: NOT NOW. LISTEN");
            return;
        }
        if self.progress.eclipse.running() {
            self.push_log("ECLIPSE: IT HAS ALREADY BEGUN");
            return;
        }
        let Some(middle) = next_total(unix_now()) else {
            self.push_log("ECLIPSE: THE ALMANAC ENDS IN 2051");
            return;
        };
        self.truth.move_sun_to(middle as f64);
        self.push_log(&format!("ECLIPSE: THE NEXT TOTAL ONE IS ON {}. PRACTICE MODE, 'SUN REAL' GOES BACK", date(middle)));
        self.begin_eclipse();
    }

    fn begin_eclipse(&mut self) {
        self.progress.eclipse.into = Some(APPROACH);
        self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
        if self.card.is_none() && self.progress.eclipse.seen == 0 {
            self.card = Some(card());
        } else {
            self.notify("ECLIPSE", "The Earth's shadow is almost here", BLUE);
        }
    }

    pub(crate) fn update_eclipse(&mut self, dt: f32) {
        let Some(before) = self.progress.eclipse.into else {
            // A real one, if the player is at the desk for it.
            let now = self.truth.sun_time();
            let real = TOTAL.into_iter().find(|t| (now - *t as f64).abs() < REAL_HALF_SEC);
            if let Some(t) = real.filter(|t| {
                !self.truth.sun_simulated && !self.truth.sun_slept && self.campaign.chapter_completed[0] && self.progress.eclipse.last_real != *t
            }) {
                if self.card.is_none() && self.progress.sixth.stage != crate::sixth::Stage::Knocking && !self.progress.ninth.is_busy() {
                    self.progress.eclipse.last_real = t;
                    self.push_log("ECLIPSE: THIS ONE IS REAL. IT IS HAPPENING NOW, ON THE OTHER SIDE OF THE MOON");
                    self.begin_eclipse();
                }
            }
            return;
        };
        let now = before + dt.max(0.0);
        let passed = |at: f32| before < at && now >= at;
        self.progress.eclipse.into = Some(now);
        if passed(0.0) {
            self.push_log("ECLIPSE: THE EARTH'S SHADOW HAS TOUCHED THE NEAR SIDE");
        }
        if passed(TOTAL_AT * 0.5) {
            self.push_log("ECLIPSE: THE RELAY HAS LOST THE SUN AND SHUT ITSELF DOWN. NOBODY CAN REACH YOU, OR YOU THEM");
        }
        if passed(TOTAL_AT) {
            self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
            self.push_log("ECLIPSE: TOTAL. THE NEAR SIDE IS CRACKING AS IT COOLS. PRINT THE GROUND ON F2");
        }
        if passed(TOTAL_ENDS) {
            self.push_log("ECLIPSE: SUNLIGHT ON THE NEAR SIDE AGAIN");
        }
        if passed(TOTAL_ENDS + 20.0) {
            self.push_log("ECLIPSE: THE RELAY IS AWAKE");
        }
        if now >= ENDS {
            self.progress.eclipse.into = None;
            self.progress.eclipse.seen += 1;
            self.push_log(if self.progress.eclipse.recorded {
                "ECLIPSE: OVER"
            } else {
                "ECLIPSE: OVER, AND NOTHING ON PAPER. 'SUN ECLIPSE' BRINGS IT ROUND AGAIN"
            });
        }
    }

    /// Called when a strip has just been printed.
    pub(crate) fn note_eclipse_on_paper(&mut self) {
        let e = &mut self.progress.eclipse;
        // The paper shows the last minute and a half, so a little late is soon enough.
        let Some(t) = e.into.filter(|t| (TOTAL_AT + 5.0..ENDS).contains(t)) else { return };
        if self.inst.mode != InstrumentMode::Seismometer {
            return;
        }
        if !std::mem::replace(&mut e.recorded, true) {
            self.push_log("ECLIPSE: ON PAPER. THE ONLY RECORD OF IT FROM THIS SIDE");
        }
        let e = &mut self.progress.eclipse;
        e.gap_recorded |= self.anomaly.stage >= 1 && t >= STILL.end && t < STILL.start + 85.0;
    }

    pub(crate) fn eclipse_hint(&self) -> Option<String> {
        let e = &self.progress.eclipse;
        (e.running() && !e.recorded).then(|| {
            if e.is_total() {
                "OPEN F2 AND PRESS PRINT, WHILE THE SHADOW IS COMPLETE".into()
            } else {
                "OPEN F2. PRESS PRINT ONCE THE ECLIPSE IS TOTAL".into()
            }
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::observatory::{daedalus_sun_deg, moon_subsolar};

    impl Eclipse {
        pub fn at(into: f32) -> Self {
            Self { into: Some(into), ..Default::default() }
        }
    }

    #[test]
    fn eclipses_come_at_full_moon_in_the_middle_of_the_night() {
        for t in TOTAL {
            let (_, lon) = moon_subsolar(t as f64);
            // Off by the Moon's rocking, at most
            assert!(lon.abs() < 8.0, "{}: {lon}", date(t));
            assert!(daedalus_sun_deg(t as f64) < -75.0);
        }
        assert!(TOTAL.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(date(next_total(1_798_000_000.0).unwrap()), "31/12/2028");
        assert_eq!(next_total(3e9), None);
    }

    #[test]
    fn the_ground_cracks_and_then_holds_its_breath() {
        let loudest = |from: f32, to: f32, still: bool| {
            (0..((to - from) * 60.0) as usize)
                .map(|k| Eclipse::at(from + k as f32 / 60.0).motion(0, still).abs())
                .fold(0.0, f32::max)
        };
        assert_eq!(loudest(0.0, 20.0, true), 0.0);
        assert!(loudest(TOTAL_AT, 100.0, true) > 0.4);
        assert!(loudest(STILL.start + 1.0, STILL.end, true) < 0.02);
        assert!(loudest(STILL.start + 1.0, STILL.end, false) > 0.2);
        assert_eq!(Eclipse::default().motion(0, false), 0.0);
    }
}
