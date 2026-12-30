//! A bunk behind the stores. REST puts eight hours past: the Sun moves on, the ground recorder keeps
//! running, and there is paper to read on waking.
//!
//! The story holds its breath meanwhile. Nothing in it needs sleep, and nothing in it is slept through:
//! everything that waits on play time waits here too. Only the clock, the Sun and the battery move,
//! and whatever `longlook` was left on.

use crate::app::LunarTerminalApp;
use crate::audio::{AudioBridge, UiSoundCue};
use crate::incidents::GAPS;
use crate::longlook::NightWork;
use crate::ninth::Stage as Last;
use crate::observatory::daedalus_sun_deg;
use crate::recorder::Strip;
use crate::shelf::Bean;
use crate::sixth::Stage;
use crate::story::Card;
use crate::theme::*;
use crate::weather::Phase;
use eframe::egui::{self, Align2, Color32, FontId, Key, Pos2, Rect, Stroke, Vec2};
use serde::{Deserialize, Serialize};

pub const HOURS: usize = 8;
pub const SLEEP_SEC: f64 = HOURS as f64 * 3600.0;
/// Play time at the desk before anybody is tired: ten hours by the station's clock.
const TIRED_AFTER_SEC: f64 = 600.0;
/// How long the dark lasts, in real seconds, and how long the light takes to come and go in it.
const DARK_SEC: f32 = 16.0;
const FADE_SEC: f32 = 2.5;
const MINUTES: usize = HOURS * 60;
pub const STRIP: &str = "THE GROUND, OVERNIGHT";
/// The slow knock: when it begins, and how many minutes stand for one second of the usual one.
const KNOCK_FROM_MIN: usize = 120;
const KNOCK_MIN: usize = 6;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Rest {
    pub nights: u32,
    /// How far sleep has put the station's clock on.
    pub slept_sec: f64,
    /// Play time on waking.
    woke_at: f64,
    /// The bunk has been mentioned.
    pub offered: bool,
    /// Nights with a slow knock on the paper.
    pub visits: u32,
    /// Mornings already told.
    told: Vec<String>,
    /// When the bean went into the tin, in days since the player came. See `shelf`.
    pub planted: Option<f64>,
    /// Not saved: a game closed in the middle of the night was never asleep.
    #[serde(skip)]
    asleep: Option<Asleep>,
}

#[derive(Clone)]
struct Asleep {
    into_sec: f32,
    strip: Strip,
    quakes: usize,
    visited: bool,
    work: NightWork,
}

struct Morning {
    id: &'static str,
    title: &'static str,
    text: &'static str,
    fits: fn(&LunarTerminalApp) -> bool,
}

/// In the order they are told, as far as they fit.
const MORNINGS: [Morning; 11] = [
    Morning {
        id: "managed",
        title: "Nobody needed you",
        text: "You wake before the alarm and lie there listening for what's wrong. Nothing is. Eight hours have gone by, and the Moon has managed.",
        fits: |_| true,
    },
    Morning {
        id: "sprout",
        title: "Something green",
        text: "There is a tin on the shelf by the bunk, with a label in Marit's hand: 'One bean. Meant for soup. Water it and see.' You did, some days ago, and forgot about it. This morning a green loop is standing in the tin, like the handle of something that is about to be pulled up.",
        fits: |a| a.bean() >= Bean::Up,
    },
    Morning {
        id: "flower",
        title: "No bees",
        text: "The bean has a flower on it, white, and about as big as a fingernail. The nearest bee is nearly four hundred thousand kilometres away. You turn the tin round, and there's a second label on the back: 'They manage by themselves.'",
        fits: |a| a.bean() >= Bean::Flower,
    },
    Morning {
        id: "pods",
        title: "Not for soup",
        text: "There are pods on the bean. You open one, and count: five, where there was one. It seems a long time since you watered an old tin to see what would happen, and then you find that it is a long time.",
        fits: |a| a.bean() >= Bean::Pods,
    },
    Morning {
        id: "blanket",
        title: "The blanket",
        text: "The blanket was on the floor when you went to sleep. It's over you now, and tucked in, but only along one side, as if by somebody who had read about it.",
        fits: |a| a.progress.ninth.stage >= Last::Morning,
    },
    Morning {
        id: "tea",
        title: "Half a cup",
        text: "There is half a cup of tea on the shelf by the bunk. You don't remember making it. It's cold, and it's just how you take it.",
        fits: |a| a.progress.sixth.stage == Stage::Done,
    },
    Morning {
        id: "rain",
        title: "Rain",
        text: "You dreamt that it was raining. It takes a minute to work out that what you can hear is the sky, hissing, and another to decide that you don't mind.",
        fits: |_| true,
    },
    Morning {
        id: "marks",
        title: "Low on the wall",
        text: "There are pencil marks on the wall by the bunk, low down, where you'd only see them lying on your side. Forty-one, in fives. After the last one, in Marit's hand: 'Stopped counting. Slept better.' There's a pencil on a string. You start a row of your own underneath.",
        fits: |_| true,
    },
    Morning {
        id: "dark",
        title: "Still dark",
        text: "It was dark when you lay down, and it's dark now, and it will be dark the next time too. You put the light on and say good morning to Perdix, who has no opinion.",
        fits: |a| !a.truth.is_day(),
    },
    Morning {
        id: "shadow",
        title: "The width of a hand",
        text: "The shadow of the nearest mast lies almost where you left it. At home it would have gone right across the garden and into next door's. Here it has moved by about the width of a hand.",
        fits: |a| a.truth.is_day(),
    },
    Morning {
        id: "home",
        title: "Eight hours, elsewhere",
        text: "On Earth that was long enough for half of everybody to get up and the other half to go to bed. You find you have been lying on the side that faces them.",
        fits: |_| true,
    },
];

impl Rest {
    pub fn is_asleep(&self) -> bool {
        self.asleep.is_some()
    }

    pub fn has_told(&self, id: &str) -> bool {
        self.told.iter().any(|t| t == id)
    }

    /// Seconds of play before there is any point in lying down.
    fn awake_for_sec(&self, played_sec: f64) -> f64 {
        (self.woke_at + TIRED_AFTER_SEC - played_sec).max(0.0)
    }
}

/// Eight hours of the ground, a point a minute, and how many quakes are in it. Moonquakes start sharply
/// and take the best part of an hour to die away. With a visitor there is a slow knock as well.
fn overnight(night: u32, visited: bool) -> (Vec<f32>, usize) {
    let pick = |k: u32| scatter(night * 64 + k + 70_001);
    let starts: Vec<usize> = if visited {
        // Clear of the knock, which would be lost in one
        vec![15 + (pick(0) * 25.0) as usize, 330 + (pick(1) * 60.0) as usize]
    } else {
        let count = 2 + (pick(0) * 3.0) as usize;
        let slot = MINUTES / count;
        (0..count).map(|k| k * slot + (slot as f32 * (0.1 + 0.5 * pick(k as u32 + 1))) as usize).collect()
    };
    let mut trace: Vec<f32> = (0..MINUTES)
        .map(|m| {
            let wobble = 2.0 * scatter(night * 1000 + m as u32 + 80_001) - 1.0;
            let shaking: f32 = starts
                .iter()
                .enumerate()
                .filter(|(_, from)| m >= **from)
                .map(|(k, from)| (0.6 + 0.4 * pick(k as u32 + 10)) * (-((m - from) as f32) / 13.0).exp())
                .sum();
            let side = if m % 2 == 0 { 1.0 } else { -1.0 };
            0.04 * wobble + shaking * side * (0.65 + 0.35 * wobble.abs())
        })
        .collect();
    if visited {
        for m in knock_minutes() {
            trace[m] = 0.4;
        }
    }
    (trace, starts.len())
}

fn knock_minutes() -> impl Iterator<Item = usize> {
    (0..=GAPS.len()).map(|tap| KNOCK_FROM_MIN + KNOCK_MIN * GAPS[..tap].iter().sum::<u32>() as usize)
}

fn hour_and_minute(sec: f64) -> String {
    let s = sec.rem_euclid(86_400.0) as i64;
    format!("{:02}:{:02}", s / 3600, s / 60 % 60)
}

/// How much of the night has gone, so many seconds into the dark.
fn gone_by(into_sec: f32) -> f32 {
    ((into_sec - FADE_SEC * 0.5) / (DARK_SEC - 1.5 * FADE_SEC)).clamp(0.0, 1.0)
}

impl LunarTerminalApp {
    /// The time on the station's clock: mission time, and what has been slept.
    pub(crate) fn clock_sec(&self) -> f64 {
        self.truth.mission_time_sec + self.progress.rest.slept_sec
    }

    /// Why this is no time to sleep, if it isn't.
    fn kept_up_by(&self) -> Option<String> {
        let p = &self.progress;
        let why = if !self.campaign.chapter_completed[0] {
            "THERE IS A BUNK, BUT THIS IS YOUR FIRST WATCH, AND EARTH IS WAITING TO HEAR THAT THE ARRAY WORKS"
        } else if p.sixth.stage == Stage::Knocking || p.incidents.is_knocking() {
            "SOMETHING IS KNOCKING. YOU WOULD ONLY LIE THERE AND COUNT"
        } else if p.ninth.is_busy() {
            "NOT NOW. LISTEN"
        } else if p.storm.phase != Phase::Clear {
            "NOT WITH A PROTON STORM ON. IT WILL BE OVER IN A MINUTE"
        } else if p.eclipse.running() {
            "NOT DURING AN ECLIPSE. THERE WON'T BE ANOTHER FOR A LONG WHILE"
        } else {
            let left = p.rest.awake_for_sec(p.played_sec);
            if left > 0.0 {
                let minutes = (left / 60.0).ceil();
                return Some(format!(
                    "YOU LIE DOWN AND LOOK AT THE CEILING. YOU AREN'T TIRED YET. TRY AGAIN IN {minutes:.0} MINUTE{}",
                    if minutes > 1.0 { "S" } else { "" }
                ));
            }
            return None;
        };
        Some(why.into())
    }

    /// Whether the way to the bunk should be shown at the desk.
    pub(crate) fn may_offer_rest(&self) -> bool {
        self.progress.rest.offered && self.kept_up_by().is_none()
    }

    pub(crate) fn update_rest(&mut self) {
        if !self.progress.rest.offered && self.card.is_none() && self.kept_up_by().is_none() {
            self.progress.rest.offered = true;
            self.push_log("STATION: YOU HAVE BEEN AT THE DESK FOR TEN HOURS. THERE IS A BUNK BEHIND THE STORES. 'REST' WHENEVER YOU LIKE, OR NEVER. EVERYTHING WILL WAIT");
        }
        if self.progress.rest.offered && self.progress.rest.planted.is_none() {
            self.progress.rest.planted = Some(self.days_here());
        }
    }

    /// REST
    pub(crate) fn rest_command(&mut self) {
        if self.progress.rest.is_asleep() {
            return;
        }
        if let Some(why) = self.kept_up_by() {
            return self.push_log(&format!("REST: {why}"));
        }
        if self.power_overnight().is_none() {
            return self.push_log("REST: THE BATTERY WON'T LAST EIGHT HOURS WITH THE AUXILIARY UNIT OFF. 'APU ON' FIRST, OR SWITCH SOMETHING OFF");
        }
        let visited = self.progress.sixth.stage == Stage::Done;
        let (trace, quakes) = overnight(self.progress.rest.nights, visited);
        let from = self.clock_sec();
        let strip = Strip {
            when: format!("{} TO {}", hour_and_minute(from), hour_and_minute(from + SLEEP_SEC)),
            ..Strip::new(STRIP, "AN HOUR A RULE", HOURS, &trace)
        };
        let work = self.begin_night_work();
        self.push_log("REST: LIGHT OUT. THE RECORDER IS RUNNING");
        self.audio_bridge.trigger_cue(UiSoundCue::Keystroke);
        self.progress.rest.asleep = Some(Asleep { into_sec: 0.0, strip, quakes, visited, work });
    }

    /// Eight hours later.
    pub(crate) fn wake_up(&mut self) {
        let Some(night) = self.progress.rest.asleep.take() else { return };
        let was_day = daedalus_sun_deg(self.truth.sun_time()) > 0.0;
        let water = self.progress.apu.water_l;
        if let Some((battery_wh, apu)) = self.power_overnight() {
            self.facility.battery_wh = battery_wh;
            self.progress.apu = apu;
        }
        self.truth.sleep(SLEEP_SEC);
        let rest = &mut self.progress.rest;
        rest.slept_sec += SLEEP_SEC;
        rest.nights += 1;
        rest.visits += night.visited as u32;
        rest.woke_at = self.progress.played_sec;
        // Last night's paper goes, unless it was wanted. It isn't the player's first print, either.
        self.progress.strips.retain(|s| s.pinned || s.title != STRIP);
        let printed = self.progress.printed;
        self.file_strip(night.strip);
        self.progress.printed = printed;

        let day = self.truth.is_day();
        let mut body = Vec::new();
        let title = self.morning(&mut body);
        let quakes = ["No", "One", "Two", "Three", "Four"].get(night.quakes).copied().unwrap_or("Several");
        let mut paper = format!("{quakes} quakes went by without you. They are on the paper, in the archive, under CHART STRIPS.");
        if night.visited {
            paper += " In the quiet between them are six small marks that aren't quakes. You could measure how far apart they are.";
        }
        body.push(paper);
        self.end_night_work(&night.work, &mut body);
        self.air_after_sleep(was_day, &mut body);
        if day != was_day {
            body.push(if day { "The Sun came up while you slept." } else { "The Sun went down while you slept. It won't be back for two weeks." }.into());
        }
        if self.progress.apu.water_l > water + 0.05 {
            body.push("The auxiliary unit ran for part of the night. You didn't hear it.".into());
        }
        self.push_log(&format!("REST: {HOURS} HOURS. {} QUAKES ON THE PAPER, IN THE ARCHIVE", night.quakes));
        self.audio_bridge.trigger_cue(UiSoundCue::Keystroke);
        self.card = Some(Card { kicker: "EIGHT HOURS LATER".into(), title, body, button: "GET UP" });
        self.autosave();
    }

    /// Adds what there is to notice on waking, and returns what to call it.
    fn morning(&mut self, body: &mut Vec<String>) -> String {
        let fitting: Vec<&Morning> = MORNINGS.iter().filter(|m| (m.fits)(self)).collect();
        let rest = &mut self.progress.rest;
        let fresh = fitting.iter().find(|m| !rest.has_told(m.id));
        let Some(m) = fresh else {
            return "Another eight hours".into();
        };
        rest.told.push(m.id.into());
        body.push(m.text.into());
        m.title.into()
    }

    /// The station with the light out: the pen, the paper and the clock.
    pub(crate) fn draw_asleep(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let dt = if self.last_frame_time == 0.0 { 0.016 } else { (now - self.last_frame_time).clamp(0.0, 0.1) };
        self.last_frame_time = now;
        ctx.request_repaint();
        let clock = self.clock_sec();
        let into = self.progress.rest.asleep.as_ref().map_or(0.0, |a| a.into_sec);
        let bedside = self.beside_the_bunk(gone_by(into));
        let Some(night) = &mut self.progress.rest.asleep else { return };
        night.into_sec += dt as f32;
        let t = night.into_sec;
        let light = (t / FADE_SEC).min((DARK_SEC - t) / FADE_SEC).clamp(0.0, 1.0);
        let gone = gone_by(t);

        let skipped = ctx.input(|i| i.pointer.any_click() || [Key::Escape, Key::Enter, Key::Space].iter().any(|k| i.key_pressed(*k)));
        egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::from_rgb(3, 4, 6))).show(ctx, |ui| {
            let room = ui.max_rect();
            let mut p = ui.painter().clone();
            p.set_opacity(light);
            let time = hour_and_minute(clock + gone as f64 * SLEEP_SEC);
            p.text(room.center() - Vec2::new(0.0, 130.0), Align2::CENTER_CENTER, time, display_font(30.0), AMBER.gamma_multiply(0.55));
            let paper = Rect::from_center_size(room.center() + Vec2::new(0.0, 20.0), Vec2::new((room.width() * 0.7).min(980.0), 170.0));
            // As much of the paper as has gone past the pen, lit by the lamp on the recorder
            let pen = paper.left() + paper.width() * gone;
            let mut inked = p.with_clip_rect(Rect::from_min_max(paper.min, Pos2::new(pen, paper.bottom())));
            inked.set_opacity(light * 0.55);
            night.strip.paint(&inked, paper, 0);
            p.vline(pen, paper.y_range(), Stroke::new(1.5, ORANGE.gamma_multiply(0.8)));
            for (k, line) in night.work.so_far(gone).iter().enumerate() {
                p.text(paper.left_bottom() + Vec2::new(0.0, 18.0 + 18.0 * k as f32), Align2::LEFT_TOP, line, FontId::monospace(12.0), GREEN.gamma_multiply(0.55));
            }
            bedside.paint(&p, paper);
            p.text(room.center_bottom() - Vec2::new(0.0, 28.0), Align2::CENTER_CENTER, "CLICK TO SLEEP ON TO THE MORNING", FontId::monospace(10.0), Color32::from_gray(90));
        });
        let over = t >= DARK_SEC;
        AudioBridge::store_f32(&self.audio_bridge.volume, self.audio_volume * (1.0 - 0.7 * light));
        // Not with the click that put the light out.
        if over || skipped && t > 0.3 {
            self.wake_up();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    impl Rest {
        /// Has been at the desk long enough.
        pub fn tired(&mut self, played_sec: f64) {
            self.woke_at = played_sec - TIRED_AFTER_SEC;
        }

        /// Partway through a night, for looking at.
        pub fn halfway(&mut self) {
            self.asleep.as_mut().unwrap().into_sec = DARK_SEC * 0.7;
        }
    }

    #[test]
    fn every_night_has_its_quakes_and_a_visitor_leaves_six_marks_between_them() {
        for night in 0..200 {
            let (trace, quakes) = overnight(night, false);
            assert!(trace.len() == MINUTES && (2..=4).contains(&quakes), "{night}: {quakes}");
            assert!(trace.iter().any(|v| v.abs() > 0.4));
            let (trace, quakes) = overnight(night, true);
            assert_eq!(quakes, 2);
            // Nothing else in the middle of that night comes near them.
            let marks: Vec<usize> = (KNOCK_FROM_MIN - 5..KNOCK_FROM_MIN + 180).filter(|m| trace[*m] > 0.2).collect();
            assert_eq!(marks, knock_minutes().collect::<Vec<_>>(), "{night}");
        }
        let marks: Vec<usize> = knock_minutes().collect();
        let gaps: Vec<usize> = marks.windows(2).map(|w| w[1] - w[0]).collect();
        assert_eq!(gaps, [12, 18, 30, 42, 66]);
    }
}
