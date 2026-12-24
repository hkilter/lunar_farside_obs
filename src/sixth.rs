//! Chapter six, "Company", which comes some time after the story has ended.
//!
//! The knocking returns and waits for an answer. Then there is a sixth mast to raise, on the footing
//! nobody planned, and with it a second, fainter peak in the anomaly's beat: an echo. Wren drew the
//! same echo on paper years ago. Laid side by side, the strips show how much closer it has come.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::finds::{distance, FINDS};
use crate::incidents::{tap_motion, tap_time, GAPS};
use crate::message::Ending;
use crate::recorder::{two_turns, Mark, Strip};
use crate::story::Card;
use crate::theme::*;
use crate::timing::ANOMALY;
use crate::weather::Phase;
use eframe::egui;
use serde::{Deserialize, Serialize};

/// The gap the player has to leave: the next prime.
const ANSWER_SEC: f64 = 13.0;
const ANSWER_SLACK_SEC: f64 = 1.5;
/// From the first tap of one round to the first of the next.
const ROUND_SEC: f64 = 70.0;
const RAISE_SEC: f32 = 20.0;
/// How long after its beat the echo comes, as a share of the beat: tonight, and in Wren's day.
pub const ECHO_NOW: f32 = 0.22;
const ECHO_THEN: f32 = 0.42;
/// Answers after which it comes no closer, and how much closer each one brings it.
pub const CLOSEST: u32 = 7;
const STEP: f32 = 0.01;
/// Seconds of play between one answer and the next.
const REST_SEC: f64 = 240.0;
/// How well the strips have to be lined up, as a share of a beat.
const LINED_UP: f32 = 0.03;

#[derive(Clone, Copy, Default, PartialEq, PartialOrd, Debug, Serialize, Deserialize)]
pub enum Stage {
    #[default]
    Waiting,
    /// Six taps, and a pause for the player's one.
    Knocking,
    Footing,
    Print,
    Compare,
    Done,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sixth {
    pub stage: Stage,
    /// Play time it begins.
    pub due_at: Option<f64>,
    /// Mission time of the first tap of this round, and how many have come.
    round: f64,
    taps: usize,
    pub misses: u32,
    /// Mission time the player last knocked.
    knocked_at: f64,
    raising_sec: f32,
    /// Knocks answered since the chapter ended.
    pub answers: u32,
    /// Mission time of the next answer, if one is coming, and of the last.
    answer_due: Option<f64>,
    answered_at: f64,
    /// How long that answer takes.
    answer_after: f64,
    /// Play time before which it stays silent.
    rests_until: f64,
    /// The sixth mast has been taken off its plate again.
    pub lifted: bool,
}

impl Sixth {
    pub fn running(&self) -> bool {
        self.stage > Stage::Waiting && self.stage < Stage::Done
    }

    /// The sixth mast is up.
    pub fn has_mast(&self) -> bool {
        self.stage >= Stage::Print && !self.lifted
    }

    /// How long after its beat the echo comes, as a share of the beat.
    pub fn echo(&self) -> f32 {
        ECHO_NOW - STEP * self.answers.min(CLOSEST) as f32
    }

    pub fn motion(&self, now: f64) -> f32 {
        let theirs = if self.stage == Stage::Knocking && self.taps > 0 {
            tap_motion(now - tap_time(self.round, self.taps - 1))
        } else {
            0.0
        };
        theirs + tap_motion(now - self.knocked_at) + tap_motion(now - self.answered_at)
    }
}

pub fn footing() -> [f32; 2] {
    FINDS.iter().find(|f| f.id == "footing").map_or([110.0, -500.0], |f| f.at_m)
}

/// How far off the thing is that sends back the echo, in km: the delay is there and back.
fn echo_km(share: f32, period_sec: f32) -> f32 {
    (share * period_sec / 2.0 * 299.792).round() * 1000.0
}

fn thousands(km: f32) -> String {
    format!("{},000", (km / 1000.0) as u32)
}

pub fn chapter_card() -> Card {
    Card::new(
        "CHAPTER 6",
        "Company",
        &[
            "You had thought the story was over. You have had the station to yourself for a while now, or believed so.",
            "Tonight something taps on all three vaults at once. Six taps, then a long wait. Then the same six again, with the same wait after them.",
            "The wait is the part meant for you. Count the seconds between the taps, or PRINT them on F2 and measure. When you know what comes next, KNOCK.",
        ],
        "LISTEN",
    )
}

fn answered_card() -> Card {
    Card::new(
        "THIRTEEN SECONDS",
        "It heard you",
        &[
            "You knock once on the floor plate, thirteen seconds after the last tap. One tap comes straight back.",
            "Then the masts report in, though nobody called them. Node 0, Node 1, and on up, and after Node 4 a Node 5. There is no Node 5. There is only a place for one: a plate drilled into the rock south of the station, twenty-three holes one way and seventeen the other.",
            "There is a spare mast in the store, signed out as scrap in Dov's handwriting. Perdix already has it on its back. You didn't ask it to.",
        ],
        "SEND PERDIX",
    )
}

fn mast_card() -> Card {
    Card::new(
        "THE SIXTH FOOTING",
        "It fits",
        &[
            "The bolts go in as if they had been cut for each other. The plate is eleven degrees warmer than the ground around it.",
            "Under the plate is a strip of chart paper, folded small and sealed against the dust. 'The patch, on six masts, borrowed for one night. T.W.' It shows two peaks where there should be one: the beat, and something small and late behind it.",
            "Now you have six masts too. Lock on to the patch and PRINT the fold. Then pin both strips up in the archive and lay one tall peak under the other.",
        ],
        "CARRY ON",
    )
}

fn final_card(period_sec: f32) -> Card {
    let (then, now) = (echo_km(ECHO_THEN, period_sec), echo_km(ECHO_NOW, period_sec));
    Card::new(
        "SIDE BY SIDE",
        "Company",
        &[
            "The tall peaks match. The small one has moved.",
            &format!(
                "It is an echo: the same tick, gone past you, bounced off something and come back late. Half the delay gives the distance. On the night Wren drew it, whatever sent it back was {} km away. Tonight it is {} km.",
                thousands(then),
                thousands(now)
            ),
            "The Earth is several times farther off than that. Something has been crossing the dark toward the one place quiet enough to hear it, and when it got near it knocked, and waited to be answered.",
            "There are two mugs on the desk. You don't remember putting out the second one. You leave it where it is.",
        ],
        "LEAVE THE LIGHT ON",
    )
}

impl LunarTerminalApp {
    pub(crate) fn update_sixth(&mut self, dt: f32) {
        match self.progress.sixth.stage {
            Stage::Waiting => self.await_company(),
            Stage::Knocking => self.update_knocking(),
            Stage::Footing => self.update_footing(dt),
            Stage::Done => self.update_answer(),
            _ => {}
        }
    }

    fn await_company(&mut self) {
        // After an answer there is a second letter first.
        let wait = match self.progress.message.ending {
            Some(Ending::Answer) if self.progress.message.second.read => 180.0,
            Some(Ending::Listen | Ending::Share) => 420.0,
            _ => return,
        };
        let now = self.progress.played_sec;
        let due = *self.progress.sixth.due_at.get_or_insert(now + wait);
        let busy = self.card.is_some()
            || self.progress.storm.phase != Phase::Clear
            || self.earth_leak() > 0.0
            || self.progress.eclipse.running()
            || self.progress.incidents.is_knocking();
        if now < due || busy {
            return;
        }
        self.progress.incidents.skip_knock();
        self.progress.sixth.stage = Stage::Knocking;
        self.start_round(8.0);
        self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
        self.card = Some(chapter_card());
        self.push_log("EVENT [COMPANY]: SOMETHING IS KNOCKING AGAIN. LISTEN ON F2, AND 'KNOCK' WHEN THE NEXT TAP IS DUE");
        self.autosave();
    }

    /// The first tap comes just after a whole second, so the times in the log are as far apart as the taps.
    fn start_round(&mut self, in_sec: f64) {
        let s = &mut self.progress.sixth;
        s.round = (self.truth.mission_time_sec + in_sec).ceil() + 0.2;
        s.taps = 0;
    }

    fn update_knocking(&mut self) {
        let now = self.truth.mission_time_sec;
        let s = &mut self.progress.sixth;
        if now > s.round + ROUND_SEC || now < s.round - ROUND_SEC {
            self.start_round(1.0);
        } else if s.taps <= GAPS.len() && now >= tap_time(s.round, s.taps) {
            s.taps += 1;
            self.audio_bridge.trigger_cue(UiSoundCue::Tap);
            self.push_log("SEISMIC: ONE TAP, ALL THREE VAULTS AT ONCE. NO SOURCE");
        }
    }

    /// Night, and the station keeping still.
    fn may_answer(&self) -> bool {
        self.is_quiet() && !self.facility.transmitting
    }

    fn update_answer(&mut self) {
        let Some(due) = self.progress.sixth.answer_due else { return };
        let now = self.truth.mission_time_sec;
        if !self.may_answer() {
            self.progress.sixth.answer_due = None;
        } else if now >= due {
            let s = &mut self.progress.sixth;
            s.answer_due = None;
            s.answered_at = now;
            s.answers += 1;
            s.rests_until = self.progress.played_sec + REST_SEC;
            let after = s.answer_after;
            self.audio_bridge.trigger_cue(UiSoundCue::Tap);
            self.push_log("SEISMIC: ONE TAP, ALL THREE VAULTS AT ONCE. NO SOURCE");
            self.heard_an_answer(after);
        }
    }

    pub(crate) fn knock(&mut self) {
        let now = self.truth.mission_time_sec;
        if self.holds_the_knock() {
            return;
        }
        self.audio_bridge.trigger_cue(UiSoundCue::Tap);
        let s = &mut self.progress.sixth;
        s.knocked_at = now;
        if s.stage == Stage::Done {
            let rested = self.progress.played_sec >= s.rests_until;
            if rested && s.answer_due.is_none() && self.may_answer() {
                let after = self.answer_sec();
                self.progress.sixth.answer_after = after;
                self.progress.sixth.answer_due = Some(now + after);
            }
            self.push_log("YOU KNOCK ON THE FLOOR PLATE, AND LISTEN");
            return;
        }
        if s.stage != Stage::Knocking {
            self.push_log("YOU KNOCK ON THE FLOOR PLATE. THE VAULTS HEAR IT. NOTHING ANSWERS");
            return;
        }
        let due = tap_time(s.round, GAPS.len()) + ANSWER_SEC;
        if s.taps <= GAPS.len() || (now - due).abs() > ANSWER_SLACK_SEC {
            s.misses += 1;
            self.push_log("YOU KNOCK. IT STOPS, AS IF TO THINK, AND BEGINS AGAIN");
            self.start_round(5.0);
            return;
        }
        s.stage = Stage::Footing;
        self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
        self.push_log("YOU KNOCK. ONE TAP COMES STRAIGHT BACK");
        self.roll_call(true);
        self.card = Some(answered_card());
        self.autosave();
    }

    fn update_footing(&mut self, dt: f32) {
        let r = &self.rover;
        if distance(r.pos_m, footing()) > 30.0 || distance(r.pos_m, r.target_m) > 5.0 {
            self.progress.sixth.raising_sec = 0.0;
            return;
        }
        if self.progress.sixth.raising_sec == 0.0 {
            self.push_log(&format!("ROVER: THE SPARE MAST FITS THE PLATE. RAISING IT, {RAISE_SEC:.0} s"));
        }
        self.progress.sixth.raising_sec += dt;
        if self.progress.sixth.raising_sec < RAISE_SEC || self.card.is_some() {
            return;
        }
        self.progress.sixth.stage = Stage::Print;
        self.file_strip(wrens_strip());
        // What was folded so far was heard with five masts.
        self.fold.reset();
        self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
        self.push_log("MASTS: NODE 5 OK");
        self.card = Some(mast_card());
        self.autosave();
    }

    /// Marks a fresh fold of the patch as the one to hold against Wren's. Returns whether it is.
    pub(crate) fn marks_tonight(&mut self, strip: &mut Strip) -> bool {
        if !matches!(self.progress.sixth.stage, Stage::Print | Stage::Compare) || self.locked_target() != Some(ANOMALY) {
            return false;
        }
        for s in self.progress.strips.iter_mut().filter(|s| s.mark == Mark::Tonight) {
            (s.mark, s.pinned) = (Mark::Plain, false);
        }
        strip.mark = Mark::Tonight;
        strip.pinned = true;
        // Never lined up by luck: the player has to see it happen.
        let peak = strip.tall_peak();
        if let Some(w) = self.progress.strips.iter_mut().find(|s| s.mark == Mark::Wren) {
            w.shift = 0.0;
            w.shift = ((peak + 0.35 - w.tall_peak()) / 2.0).rem_euclid(1.0);
            w.pinned = true;
        }
        true
    }

    pub(crate) fn strips_ready(&mut self) {
        self.progress.sixth.stage = Stage::Compare;
        self.push_log("EVENT [COMPANY]: TWO PEAKS, AS ON WREN'S STRIP. LAY ONE UNDER THE OTHER IN THE ARCHIVE");
    }

    /// Ends the chapter once the tall peaks of both strips are lined up.
    pub(crate) fn compare_strips(&mut self) {
        if self.progress.sixth.stage != Stage::Compare {
            return;
        }
        let peak = |mark| self.progress.strips.iter().find(|s| s.mark == mark && s.pinned).map(Strip::tall_peak);
        let (Some(a), Some(b)) = (peak(Mark::Wren), peak(Mark::Tonight)) else { return };
        let off = ((a - b + 0.5).rem_euclid(1.0) - 0.5).abs();
        if off > LINED_UP {
            return;
        }
        self.progress.sixth.stage = Stage::Done;
        self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
        self.push_log("CAMPAIGN [CH.06 COMPLETE]: THE ECHO HAS MOVED. IT IS CLOSER THAN IT WAS");
        self.card = Some(final_card(self.truth.anomaly.period_sec));
        self.autosave();
    }

    pub(crate) fn sixth_objectives(&self) -> Vec<(String, bool)> {
        let item = |t: &str, done| vec![(t.to_string(), done)];
        match self.progress.sixth.stage {
            Stage::Knocking => item("Listen on F2. KNOCK when the next tap is due", false),
            Stage::Footing => item("Send Perdix to the sixth footing (110, -500) and wait there", false),
            Stage::Print => vec![
                ("Lock on to the patch".into(), self.locked_target() == Some(ANOMALY)),
                ("PRINT the fold (F1)".into(), false),
            ],
            Stage::Compare => item("Archive, CHART STRIPS: line up the tall peaks", false),
            _ => Vec::new(),
        }
    }

    pub(crate) fn sixth_hint(&self) -> Option<String> {
        let s = &self.progress.sixth;
        Some(match s.stage {
            Stage::Knocking if s.misses < 2 => "THE GAPS BETWEEN THE TAPS ARE 2, 3, 5, 7 AND 11 SECONDS. YOU KNOW THIS LIST. KNOCK WHEN THE NEXT ONE IS DUE".into(),
            Stage::Knocking => "TYPE 'KNOCK' AND PRESS ENTER 13 SECONDS AFTER THE LAST OF THE SIX TAPS".into(),
            Stage::Footing => "TYPE 'ROVER GOTO 110 -500' AND LEAVE PERDIX THERE FOR 20 SECONDS".into(),
            Stage::Print => "IN THE ARCHIVE, UNDER CHART STRIPS, PRESS 'AIM AT THE PATCH'. WHEN THE FOLD ON F1 SAYS LOCKED, PRESS PRINT".into(),
            Stage::Compare => "IN THE ARCHIVE, UNDER CHART STRIPS, DRAG ONE STRIP SIDEWAYS UNTIL ITS TALL PEAK IS UNDER THE OTHER'S".into(),
            _ => return None,
        })
    }

    /// What to do next, beside the list of strips.
    pub(crate) fn draw_sixth_help(&mut self, ui: &mut egui::Ui) {
        match self.progress.sixth.stage {
            Stage::Print => {
                ui.add_space(6.0);
                ui.label(prose("Wren's strip is of the patch. Lock on to it and print your own.", 14.0, TEXT));
                if self.locked_target() == Some(ANOMALY) {
                    if ui.button("PRINT THE FOLD").clicked() {
                        self.execute_command("PRINT");
                    }
                } else if ui.button("AIM AT THE PATCH").clicked() {
                    self.aim_at_anomaly();
                }
            }
            Stage::Compare => {
                ui.add_space(6.0);
                ui.label(prose("Drag one strip until the tall peaks stand in line. Then look at the small ones.", 14.0, TEXT));
            }
            _ => {}
        }
    }
}

/// The patch as Wren folded it: the beat, and an echo farther behind than it is now.
fn wrens_strip() -> Strip {
    const BINS: usize = 64;
    let bump = |k: usize, at: f32| {
        let x = (k as f32 / BINS as f32 - at).rem_euclid(1.0) / 0.12;
        if x < 1.0 { (x * std::f32::consts::PI).sin().max(0.0).sqrt() } else { 0.0 }
    };
    let turn: Vec<f32> = (0..BINS)
        .map(|k| bump(k, 0.3) + 0.45 * bump(k, 0.3 + ECHO_THEN) + 0.07 * scatter(k as u32 + 600))
        .collect();
    Strip {
        when: "NIGHT 9".into(),
        wraps: true,
        pinned: true,
        mark: Mark::Wren,
        ..Strip::new("T. WREN, THE PATCH", "TWO BEATS", 4, &two_turns(&turn))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    impl Sixth {
        /// Mission time when the player's knock is due.
        pub fn answer_due(&self) -> f64 {
            tap_time(self.round, GAPS.len()) + ANSWER_SEC
        }

        /// Lets the next knock be answered at once.
        pub fn rest_is_over(&mut self) {
            self.rests_until = 0.0;
        }

        pub fn at(stage: Stage) -> Self {
            Self { stage, ..Default::default() }
        }
    }

    #[test]
    fn the_echo_is_closer_now_and_nearer_than_the_earth() {
        // Every beat the anomaly can have
        for period in [1.15, 1.618, 2.8] {
            let (then, now) = (echo_km(ECHO_THEN, period), echo_km(ECHO_NOW, period));
            assert!(now < then && then < 384_000.0, "{period}: {then} then {now}");
        }
    }
}
