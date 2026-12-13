//! Guided first mission: walks a new operator through chapter 1.

use crate::app::LunarTerminalApp;
use crate::instruments::FOLD_MIN_SEC;
use crate::types::InstrumentMode;
use serde::{Deserialize, Serialize};

/// How long a finished step stays on screen before the next one appears.
const DONE_PAUSE_SEC: f32 = 1.8;

#[derive(Clone, Copy)]
pub enum StepAction {
    Type(&'static str),
    Open(InstrumentMode, &'static str),
}

pub struct Step {
    pub title: &'static str,
    pub text: &'static str,
    pub action: StepAction,
    done: fn(&LunarTerminalApp) -> bool,
    /// What the station is doing right now, when the player has to wait for something.
    status: fn(&LunarTerminalApp) -> Option<String>,
}

pub const STEPS: &[Step] = &[
    Step {
        title: "STEADY THE ANTENNA",
        text: "The Moon rocks slightly, which drags your aim off target. Turn on compensation.",
        action: StepAction::Type("LIBCOMP ON"),
        done: |a| a.inst.libration_comp_enabled,
        status: |_| None,
    },
    Step {
        title: "AIM AT A REFERENCE QUASAR",
        text: "Your aim slowly drifts. To correct it, first point at something with a known position: quasar 3C-48.",
        action: StepAction::Type("SLEW 24.42 33.16"),
        done: |a| a.inst.angular_separation(24.42, 33.16) < 3.0,
        status: |a| {
            Some(format!(
                "{:.0}° FROM TARGET",
                a.inst.angular_separation(24.42, 33.16)
            ))
        },
    },
    Step {
        title: "ZERO THE STAR TRACKER",
        text: "With the quasar in view, reset the tracker. Do this again whenever your aim has wandered.",
        action: StepAction::Type("CALIBRATE TRACKER"),
        done: |a| a.inst.tracker_bias_ra_deg.abs() < 0.1 && a.inst.tracker_bias_dec_deg.abs() < 0.1,
        status: |_| None,
    },
    Step {
        title: "POINT AT THE PULSAR",
        text: "Pulsar B0329+54 is a star that ticks like a clock. Aim at its sky position (RA, DEC).",
        action: StepAction::Type("SLEW 53.24 54.57"),
        done: |a| a.inst.angular_separation(53.24, 54.57) < 2.0,
        status: |a| {
            Some(format!(
                "{:.0}° FROM TARGET",
                a.inst.angular_separation(53.24, 54.57)
            ))
        },
    },
    Step {
        title: "LOCK ONTO THE PULSE",
        text: "On F1, the lower plot stacks the signal every 0.7145 s. A clear bump is the pulse. Set the period, then wait.",
        action: StepAction::Type("FOLD 0.7145"),
        done: |a| {
            a.fold.is_locked()
                && (a.fold.fold_period_sec - 0.7145).abs() < 0.01
                && a.inst.mode == InstrumentMode::VlfRadioArray
        },
        status: |a| {
            Some(if a.inst.mode != InstrumentMode::VlfRadioArray {
                "PRESS F1 TO SEE THE PULSE".into()
            } else if (a.fold.fold_period_sec - 0.7145).abs() >= 0.01 {
                format!("PERIOD IS {:.4} s, NEEDS 0.7145 s", a.fold.fold_period_sec)
            } else if a.fold.is_ready() {
                "NO CLEAR PULSE YET: TRY 'BFO 14.2' AND 'DM 26.76'".into()
            } else {
                format!("COLLECTING {:.0} / {:.0} s", a.fold.elapsed_sec.min(FOLD_MIN_SEC), FOLD_MIN_SEC)
            })
        },
    },
    Step {
        title: "READ YOUR ORDERS",
        text: "Earth has sent directive DIR-101. Open the comms screen and find its reply code.",
        action: StepAction::Open(InstrumentMode::CommsUplink, "F11"),
        done: |a| a.inst.mode == InstrumentMode::CommsUplink,
        status: |_| None,
    },
    Step {
        title: "REPORT TO EARTH",
        text: "Send the code back. Messages only travel while the relay satellite is above the horizon.",
        action: StepAction::Type("REPLY ALPHA-09"),
        done: |a| a.campaign.chapter_completed[0],
        status: |a| {
            if a.comms.directives[0].replied {
                return Some("REPLY RECEIVED: KEEP THE PULSAR LOCKED ON F1".into());
            }
            let wait = a.truth.relay_rise_in_sec().round();
            match (&a.comms.pending_uplink_reply, wait > 0.0) {
                (Some(_), true) => Some(format!("QUEUED: SENDS WHEN RELAY RISES (~{wait:.0} s)")),
                (Some(_), false) => Some("SENDING...".into()),
                (None, true) => Some(format!("RELAY RISES IN ~{wait:.0} s: YOU CAN QUEUE IT NOW")),
                (None, false) => Some("RELAY IS UP".into()),
            }
        },
    },
];

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Tutorial {
    pub active: bool,
    pub step: usize,
    #[serde(skip)]
    done_sec: Option<f32>,
}

impl Tutorial {
    pub fn start() -> Self {
        Self { active: true, step: 0, done_sec: None }
    }

    pub fn current(&self) -> Option<&'static Step> {
        STEPS.get(self.step).filter(|_| self.active)
    }

    pub fn step_is_done(&self) -> bool {
        self.done_sec.is_some()
    }

    pub fn status(&self, app: &LunarTerminalApp) -> Option<String> {
        self.current().and_then(|s| (s.status)(app))
    }

    /// Advances past finished steps. Returns true once the last one is finished.
    pub fn update(&mut self, app: &LunarTerminalApp, dt: f32) -> bool {
        let Some(step) = self.current() else {
            return false;
        };
        match &mut self.done_sec {
            None => {
                if (step.done)(app) {
                    self.done_sec = Some(0.0);
                }
            }
            Some(t) => {
                *t += dt;
                if *t >= DONE_PAUSE_SEC {
                    self.done_sec = None;
                    self.step += 1;
                }
            }
        }
        if self.step >= STEPS.len() {
            self.active = false;
            return true;
        }
        false
    }
}
