//! Tonight's list: three small things to observe, new each real day, for after the story.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::observatory::unix_now;
use crate::pulsars::{Pulsar, ATLAS};
use crate::theme::AMBER;
use crate::transit::STARS;
use serde::{Deserialize, Serialize};

pub const QUASARS: [&str; 3] = ["3C-273", "3C-48", "OJ-287"];
/// How close a quake has to be placed, in kilometres.
pub const QUAKE_KM: f32 = 6.0;
pub const ORBITS: f32 = 2.0;

pub enum Task {
    Pulsar(&'static Pulsar),
    Star(usize),
    Quake,
    Tracker(&'static str),
}

impl Task {
    pub fn label(&self) -> String {
        match self {
            Task::Pulsar(p) => format!("Lock on to {}", p.name),
            Task::Star(i) => format!("Watch {} for {ORBITS:.0} orbits", STARS[*i].name),
            Task::Quake => format!("Place a moonquake within {QUAKE_KM:.0} km"),
            Task::Tracker(q) => format!("Zero the tracker on {q}"),
        }
    }

    pub fn how(&self) -> String {
        match self {
            Task::Pulsar(p) => format!("'SURVEY {}', THEN 'AUTOLOCK' WHEN THE ARRAY ARRIVES", p.name),
            Task::Star(i) => format!("ON F3, PICK {} AND LEAVE IT RUNNING FOR 40 SECONDS", STARS[*i].name),
            Task::Quake => "ON F2, WORK OUT WHERE A QUAKE BEGAN AND TYPE 'EPICENTER <X> <Y>'".into(),
            Task::Tracker(q) => format!("SLEW TO {q} (F10 LISTS THEM) AND TYPE 'CALIBRATE TRACKER'"),
        }
    }
}

/// The same three for everyone on the same day.
pub fn tasks(day: i64) -> [Task; 3] {
    let pick = |n: usize, step: i64| (day * step).rem_euclid(n as i64) as usize;
    [
        Task::Pulsar(&ATLAS[pick(ATLAS.len(), 7)]),
        Task::Star(pick(STARS.len(), 5)),
        if day.rem_euclid(2) == 0 { Task::Quake } else { Task::Tracker(QUASARS[pick(QUASARS.len(), 1)]) },
    ]
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Nightly {
    pub day: i64,
    pub done: [bool; 3],
    /// Days in a row with a finished list, ending at `last_full_day`.
    pub streak: u32,
    pub best: u32,
    pub last_full_day: i64,
    pub nights: u32,
}

impl Nightly {
    /// Starts a new list if the day has changed.
    pub fn roll(&mut self, today: i64) {
        if self.day != today {
            self.day = today;
            self.done = [false; 3];
        }
    }

    /// The run of nights still alive today.
    pub fn running(&self, today: i64) -> u32 {
        if self.nights > 0 && today - self.last_full_day <= 1 { self.streak } else { 0 }
    }

    /// Ticks off a task. Returns the run of nights if that finished the list.
    pub fn mark(&mut self, task: usize, today: i64) -> Option<u32> {
        self.roll(today);
        if std::mem::replace(&mut self.done[task], true) || self.done != [true; 3] {
            return None;
        }
        self.streak = if self.nights > 0 && today - self.last_full_day == 1 { self.streak + 1 } else { 1 };
        self.best = self.best.max(self.streak);
        self.last_full_day = today;
        self.nights += 1;
        Some(self.streak)
    }
}

impl LunarTerminalApp {
    /// Days since 1970, so the list changes at midnight UTC.
    pub(crate) fn today(&self) -> i64 {
        self.day_override.unwrap_or_else(|| (unix_now() / 86_400.0).floor() as i64)
    }

    pub(crate) fn tick_tonight(&mut self, task: usize) {
        let today = self.today();
        self.progress.nightly.roll(today);
        if !self.campaign.campaign_complete || self.progress.nightly.done[task] {
            return;
        }
        let label = tasks(today)[task].label();
        self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
        match self.progress.nightly.mark(task, today) {
            Some(run) => {
                let nights = if run == 1 { "The first night of a run".to_string() } else { format!("{run} nights running") };
                self.notify("TONIGHT'S LIST IS DONE", &nights, AMBER);
                self.push_log(&format!("TONIGHT: ALL THREE DONE. {}. A NEW LIST COMES AT MIDNIGHT UTC", nights.to_uppercase()));
            }
            None => self.push_log(&format!("TONIGHT: DONE, {}", label.to_uppercase())),
        }
    }

    pub(crate) fn update_nightly(&mut self) {
        if !self.campaign.campaign_complete {
            return;
        }
        let today = self.today();
        self.progress.nightly.roll(today);
        let [pulsar, star, _] = tasks(today);
        if let Task::Pulsar(p) = pulsar {
            if self.locked_target() == Some(p.name) {
                self.tick_tonight(0);
            }
        }
        if let Task::Star(i) = star {
            if self.progress.hunt.star == i && self.progress.hunt.orbits() >= ORBITS {
                self.tick_tonight(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_of_nights_counts_up_and_breaks() {
        let mut n = Nightly::default();
        let night = |n: &mut Nightly, day| (0..3).filter_map(|t| n.mark(t, day)).last();
        assert_eq!(night(&mut n, 100), Some(1));
        assert_eq!(n.mark(0, 100), None, "counted the same night twice");
        assert_eq!(night(&mut n, 101), Some(2));
        assert_eq!(n.running(102), 2);
        assert_eq!(n.running(103), 0);
        assert_eq!(night(&mut n, 104), Some(1));
        assert_eq!((n.best, n.nights), (2, 3));
        // Half a list doesn't count.
        n.mark(0, 105);
        n.roll(106);
        assert_eq!(n.done, [false; 3]);
        assert_eq!(n.running(106), 0);
    }

    #[test]
    fn the_list_changes_from_day_to_day_and_covers_everything() {
        let labels = |day| tasks(day).map(|t| t.label());
        assert_ne!(labels(20_000), labels(20_001));
        let all: std::collections::BTreeSet<String> = (0..80).flat_map(labels).collect();
        assert_eq!(all.len(), ATLAS.len() + STARS.len() + 1 + QUASARS.len());
        assert!(tasks(-3).iter().all(|t| !t.how().is_empty()));
    }
}
