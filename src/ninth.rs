//! Chapters nine and ten. Something passes between the station and its calibration star, and the six
//! masts between them draw its shadow. The sixth mast turns out to be standing on somebody's
//! doorstep. Then the counting reaches the bottom, and there is one tap.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::finds::distance;
use crate::incidents::tap_motion;
use crate::recorder::Strip;
use crate::seventh::{self, KETTLE, RELAY};
use crate::sixth::{footing, CLOSEST};
use crate::story::Card;
use crate::theme::*;
use crate::timing::REFERENCE;
use crate::types::InstrumentMode;
use crate::weather::Phase;
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Shape, Stroke, Vec2};
use serde::{Deserialize, Serialize};

/// Seconds of play between the end of chapter 8 and chapter 9.
const BEGINS_AFTER_SEC: f64 = 30.0;
/// How long the star has to stand on the screen before it goes out.
const DWELL_SEC: f32 = 25.0;

/// When each mast lost the star, and for how long, in seconds. The masts near the edge of the shadow
/// lost it for less time than those in the middle, and at Node 5 somebody stopped.
const LOST: [f32; 6] = [2.6, 1.6, 0.0, 4.0, 5.6, 6.8];
const GONE: [f32; 6] = [12.0, 9.0, 10.5, 8.2, 10.6, 16.0];
/// The masts, in the order they lost the star.
pub const ORDER: [u8; 6] = [2, 1, 0, 3, 4, 5];
/// When the last mast has it back.
const PASSED_SEC: f32 = 24.0;
/// Paper before the first mast loses it, and the length of a strip, in seconds.
const LEAD_SEC: f32 = 3.0;
const PAPER_SEC: f32 = 29.0;
const PER_SEC: f32 = 20.0;

const LIFT_SEC: f32 = 12.0;
/// Each of the two times Perdix goes over the plate.
const BRUSH_SEC: f32 = 6.0;

/// How long the player has to sit still before the hiss stops.
const STILL_SEC: f32 = 20.0;
/// After the hiss stops: the ground moves, and then the tap.
const SITS_AT: f32 = 7.0;
const SITS_FOR: f32 = 5.0;
const TAP_AT: f32 = 18.0;

#[derive(Clone, Copy, Default, PartialEq, PartialOrd, Debug, Serialize, Deserialize)]
pub enum Stage {
    #[default]
    Waiting,
    /// The calibration star, for company.
    Alone,
    Shadow,
    /// The star is back, and there is something to put on paper.
    Passed,
    Order,
    /// Wren's second page.
    Letter,
    Lift,
    /// Chapter 10: the patch, F2, and sitting still.
    Last,
    Hush,
    /// There has been one tap.
    Door,
    Morning,
    /// The relay is awake, and Ruza Tamm would like to know.
    Post,
    Spring,
    Done,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ninth {
    pub stage: Stage,
    /// Seconds the condition of this stage has held.
    held: f32,
    /// Seconds into the shadow, or into the silence.
    into: f32,
    /// The six strips from top to bottom, by mast.
    pub order: [u8; 6],
    /// Seconds Perdix has worked on the mast.
    pub(crate) lifting: f32,
    /// Hints asked for at the door.
    pub hints: u32,
    /// The six strips are on the board after they have been put in order.
    #[serde(skip)]
    pub pinned: bool,
}

impl Ninth {
    pub fn chapter(&self) -> Option<u8> {
        match self.stage {
            Stage::Waiting | Stage::Done => None,
            s if s < Stage::Last => Some(9),
            _ => Some(10),
        }
    }

    pub fn reached(&self) -> u8 {
        match self.stage {
            Stage::Waiting => 0,
            s if s < Stage::Last => 9,
            _ => 10,
        }
    }

    pub fn chapters_done(&self) -> u8 {
        (self.stage >= Stage::Last) as u8 + (self.stage == Stage::Done) as u8
    }

    /// There is no sky at all.
    pub fn is_silent(&self) -> bool {
        matches!(self.stage, Stage::Hush | Stage::Door)
    }

    /// Something is going on that nothing else should break into.
    pub fn is_busy(&self) -> bool {
        self.stage == Stage::Shadow || self.is_silent()
    }

    /// How much of the calibration star the masts still see.
    fn star_left(&self) -> f32 {
        if self.stage != Stage::Shadow {
            return 1.0;
        }
        let seen = (0..6).filter(|n| !is_dark(*n, self.into)).count() as f32 / 6.0;
        seen * seen
    }

    /// How much of the hiss is left.
    pub fn hiss(&self) -> f32 {
        if self.is_silent() { 0.0 } else { 0.6 + 0.4 * self.star_left() }
    }

    /// The same at every vault: somebody sitting down, and later a tap.
    pub fn motion(&self) -> f32 {
        if !self.is_silent() {
            return 0.0;
        }
        let u = (self.into - SITS_AT) / SITS_FOR;
        let sits = if (0.0..1.0).contains(&u) { -0.35 * (u * std::f32::consts::PI).sin().powi(2) } else { 0.0 };
        sits + tap_motion((self.into - TAP_AT) as f64)
    }

    /// The board in the archive is showing the six strips.
    pub fn on_board(&self) -> bool {
        self.stage == Stage::Order || self.pinned
    }

    /// Seconds between a knock and its answer, once these chapters have begun.
    pub fn answer_sec(&self) -> Option<f64> {
        match self.stage {
            Stage::Waiting => None,
            s if s < Stage::Letter => Some(5.0),
            s if s < Stage::Last => Some(3.0),
            Stage::Done => Some(1.0),
            _ => Some(2.0),
        }
    }
}

/// Mast `n` has lost the star, `into` seconds after the first of them did.
fn is_dark(n: usize, into: f32) -> bool {
    (LOST[n]..LOST[n] + GONE[n]).contains(&into)
}

/// What mast `n` wrote: a mark for every beat, and hiss, and less hiss where the star is gone.
fn mast_strip(n: usize) -> Strip {
    let trace: Vec<f32> = (0..(PAPER_SEC * PER_SEC) as u32)
        .map(|k| {
            let t = k as f32 / PER_SEC;
            let hiss = scatter(k * 11 + n as u32 * 7919);
            if is_dark(n, t - LEAD_SEC) {
                0.05 * hiss
            } else if (t / 0.7145).fract() < 0.13 {
                0.8 + 0.2 * hiss
            } else {
                0.22 * hiss
            }
        })
        .collect();
    Strip::new(&format!("NODE {n}"), "1 s A RULE", PAPER_SEC as usize, &trace)
}

fn step_card() -> Card {
    Card::new(
        "CHAPTER 9",
        "The Step",
        &[
            "Five. You find out how much of a day was other people. You have read Ilse's old letters in order, and then in the wrong order.",
            "You have knocked most nights. The small peak on the fold has come up close behind the tall one, and stopped there.",
            "In the evenings you put your dead star on for company, the one from the very first day, and let the bump stand there while you eat.",
        ],
        "PUT THE STAR ON",
    )
}

fn passed_card() -> Card {
    Card::new(
        "THE NINTH EVENING",
        "It went out",
        &[
            "It didn't fade. It went, and some of the hiss went with it, and a little later both came back.",
            "Something has walked between you.",
            "Every mast keeps its own record, and no two of them lost the star at quite the same moment. PRINT them.",
        ],
        "SWITCH ON THE RECORDER",
    )
}

fn circle_card() -> Card {
    Card::new(
        "SIX STRIPS",
        "A round hole",
        &[
            "Node 2 lost it first, out on the north-west arm. Then the middle of the station. Then Node 5, last of all. A shadow has gone over you from corner to corner, a good deal slower than anything that's falling ought to go.",
            "The masts at the edge lost the star for less time than the ones in the middle. You draw that out on squared paper, and it comes to a circle. A round hole in the noise. You have had that picture for months. You had thought it was a picture of you.",
            "On the last strip, Node 5's, the star is gone longest. It looks as if somebody stopped there to see what was on the ground.",
            "Dov said that you'd know when to open the second envelope. You decide that this is when.",
        ],
        "FIND THE ENVELOPE",
    )
}

fn last_card() -> Card {
    Card::new(
        "CHAPTER 10",
        "Somebody Patient",
        &[
            "The plate is clean. Perdix went over it twice with his brush. You hadn't asked him to, and you don't know that there's a command for it.",
            "Three. And then, on the last day, two.",
            "You have wondered what one tidies, for this. You wash both mugs. You put the lamp on low. Everything else in the place is off, and you can hear your own sleeves.",
            "Turn the dish to the patch, open F2, and let it hiss.",
        ],
        "SIT DOWN",
    )
}

fn morning_card(knows_chair: bool) -> Card {
    Card::new(
        "ONE",
        "Company",
        &[
            "You can't say. If you could, they'd like it.",
            "You can say that you switched the kettle back on, and that it's a noisy kettle, and that nobody minded. You can say it's possible to sit with somebody for six hours without a word, and that Wren was right, and it isn't waiting.",
            if knows_chair {
                "In the morning the hiss is back. Perdix does his round. There isn't a mark in the dust near the plate but his. Out to the north the folding chair has been moved. It has only gone a little to one side, as you'd shift your own chair to make room for another."
            } else {
                "In the morning the hiss is back. Perdix does his round. The plate is clean, and there isn't a mark in the dust near it but his."
            },
            "There are twenty-three days of post waiting, behind a relay that is switched off. WAKE ALL.",
        ],
        "GOOD MORNING",
    )
}

fn spring_card() -> Card {
    Card::new(
        "IN THE SPRING",
        "Three mugs",
        &[
            "The lander comes in the spring, and it is Marit who gets out of it. She asked them to send her back. She only had to ask once.",
            "You have left her a handover note. It says to turn on the libration compensation first thing and not argue with it. It says that the wait is the part meant for you. It says two mugs.",
            "There are three. Marit counts them, and looks at you, and you look at the kettle. She takes off her gloves and fills it.",
        ],
        "GO HOME",
    )
}

fn home_card() -> Card {
    Card::new(
        "EARTH",
        "Straight away",
        &[
            "You have your flat back, and both plants. Nobody had told Pia that the other one was dead, so she had gone on watering it, and it has a leaf. Pia is eight. You missed it, and by a good deal more than four days.",
            "The city makes a racket all night long, everybody at once, and you had thought you would mind it. You lie there and listen, and after a while you stop hearing it, like the sea.",
            "Then there is a knock, on the bedroom wall, low down. Just one. You know how to wait. You've had a lot of practice, and you've been told you're good at it.",
            "You knock back straight away.",
            "But that is in the spring. Tonight it is still quiet, and the chair is yours.",
        ],
        "KEEP OBSERVING",
    )
}

impl LunarTerminalApp {
    fn go_on_to(&mut self, stage: Stage) {
        let n = &mut self.progress.ninth;
        n.stage = stage;
        n.held = 0.0;
        self.autosave();
    }

    fn all_off(&self) -> bool {
        self.progress.seventh.off == [true; 4]
    }

    /// No storm, no eclipse, and the Earth under the rim.
    fn undisturbed(&self) -> bool {
        self.card.is_none()
            && self.progress.storm.phase == Phase::Clear
            && self.earth_leak() == 0.0
            && !self.progress.eclipse.running()
            && !self.progress.incidents.is_knocking()
            && self.inst.high_voltage_enabled
    }

    fn aimed_at_the_patch(&self) -> bool {
        let a = &self.truth.anomaly;
        self.inst.angular_separation(a.ra_deg, a.dec_deg) < 5.5
    }

    pub(crate) fn update_ninth(&mut self, dt: f32) {
        match self.progress.ninth.stage {
            Stage::Waiting => {
                let s = &self.progress.seventh;
                if s.stage == seventh::Stage::Quiet && self.progress.played_sec > s.since + BEGINS_AFTER_SEC && self.undisturbed() {
                    // Weeks of evenings have gone by, and it has come as near as it does.
                    let answers = &mut self.progress.sixth.answers;
                    *answers = (*answers).max(CLOSEST);
                    self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
                    self.push_log("EVENT [THE STEP]: FIVE. 'SLEW 53.24 54.57' AND 'FOLD 0.7145', FOR COMPANY");
                    self.card = Some(step_card());
                    self.go_on_to(Stage::Alone);
                }
            }
            Stage::Alone => {
                let on = self.all_off() && self.undisturbed() && self.locked_target() == Some(REFERENCE);
                if self.held_for(on, dt) > DWELL_SEC {
                    self.progress.ninth.into = 0.0;
                    self.push_log("RADIO: NODE 2 HAS LOST THE STAR");
                    self.go_on_to(Stage::Shadow);
                }
            }
            Stage::Shadow => self.update_shadow(dt),
            Stage::Letter if self.progress.letters.second_page_read() && self.card.is_none() => {
                self.push_log("ROVER: PERDIX IS READY. THE SIXTH MAST IS STANDING ON SOMEBODY'S STEP");
                self.go_on_to(Stage::Lift);
            }
            Stage::Lift => self.update_lift(dt),
            Stage::Last => {
                let on = self.all_off() && self.undisturbed() && self.aimed_at_the_patch() && self.inst.mode == InstrumentMode::Seismometer;
                if self.held_for(on, dt) > STILL_SEC {
                    self.progress.ninth.into = 0.0;
                    self.go_on_to(Stage::Hush);
                    self.refresh_sources();
                    self.fold.reset();
                    self.push_log("RADIO: NO SIGNAL. NO NOISE. NOTHING");
                }
            }
            Stage::Hush | Stage::Door => self.update_silence(dt),
            Stage::Morning if self.truth.l2_relay_elevation_deg > 4.0 && self.card.is_none() => {
                self.go_on_to(Stage::Post);
                self.post_after_the_silence();
            }
            Stage::Post if self.progress.letters.ruza_answered() && self.card.is_none() => {
                self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
                self.push_log("CAMPAIGN [CH.10 COMPLETE]: SOMEBODY PATIENT");
                self.card = Some(spring_card());
                self.go_on_to(Stage::Spring);
            }
            Stage::Spring if self.card.is_none() => {
                self.card = Some(home_card());
                self.go_on_to(Stage::Done);
            }
            _ => {}
        }
    }

    /// Counts the seconds for which `on` has been true without a break.
    fn held_for(&mut self, on: bool, dt: f32) -> f32 {
        let held = &mut self.progress.ninth.held;
        *held = if on { *held + dt } else { 0.0 };
        *held
    }

    // ------------------------------------------------------------ the shadow

    fn update_shadow(&mut self, dt: f32) {
        let before = self.progress.ninth.into;
        let now = before + dt;
        self.progress.ninth.into = now;
        let left = self.progress.ninth.star_left();
        // The list is made afresh so that the star comes back at its full strength.
        self.refresh_sources();
        for s in self.truth.sources.iter_mut().filter(|s| s.name.contains(REFERENCE)) {
            s.flux_jy *= left;
        }
        let dark = LOST[5];
        if before < dark && now >= dark {
            self.push_log("RADIO: THE STAR HAS GONE OUT. SOME OF THE HISS WENT WITH IT");
        }
        if now >= PASSED_SEC {
            self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
            self.push_log("RADIO: THE STAR IS BACK. NOTHING IS WRONG WITH THE MASTS. PRINT IT");
            self.card = Some(passed_card());
            self.go_on_to(Stage::Passed);
            self.refresh_sources();
        }
    }

    /// A fold has just been printed. If the star has been out, every mast's own strip comes with it.
    pub(crate) fn print_the_shadow(&mut self) {
        if self.progress.ninth.stage != Stage::Passed {
            return;
        }
        self.progress.ninth.order = [0, 1, 2, 3, 4, 5];
        self.archive_tab = crate::screens::ArchiveTab::Strips;
        self.progress.echoes.open = false;
        self.push_log("RECORDER: SIX MORE CAME OUT WITH IT, ONE FROM EACH MAST. PUT THEM IN ORDER IN THE ARCHIVE, UNDER CHART STRIPS");
        self.go_on_to(Stage::Order);
    }

    /// Under the list of strips.
    pub(crate) fn draw_shadow_help(&mut self, ui: &mut egui::Ui) {
        let n = &mut self.progress.ninth;
        if n.stage < Stage::Order {
            return;
        }
        ui.add_space(8.0);
        if n.stage == Stage::Order {
            ui.label(prose("Six masts, one star. Drag the strips up and down until the mast that lost it first is at the top, and the one that lost it last is at the bottom.", 14.0, TEXT));
        } else if ui.selectable_label(n.pinned, mono("THE SHADOW, ON SIX MASTS", 11.5, AMBER)).clicked() {
            n.pinned = !n.pinned;
            self.progress.echoes.open = false;
        }
    }

    /// The board, when it holds the six strips.
    pub(crate) fn draw_masts(&mut self, ui: &mut egui::Ui, board: Rect) {
        let p = ui.painter_at(board);
        p.rect_filled(board, 0.0, WELL);
        p.rect_stroke(board, 0.0, Stroke::new(1.0, EDGE));
        corners(&p, board, 12.0, Stroke::new(1.0, AMBER));
        let inner = board.shrink(14.0);
        p.text(inner.left_top(), Align2::LEFT_TOP, "LOST IT FIRST", FontId::monospace(10.0), DIM);
        p.text(inner.left_bottom(), Align2::LEFT_BOTTOM, "LOST IT LAST", FontId::monospace(10.0), DIM);
        let sheets = inner.shrink2(Vec2::new(0.0, 18.0));
        let step = sheets.height() / 6.0;
        let sorting = self.progress.ninth.stage == Stage::Order;
        let mut held = false;
        let mut to = None;
        for (row, mast) in self.progress.ninth.order.into_iter().enumerate() {
            let n = (mast as usize).min(5);
            let paper = Rect::from_min_size(sheets.min + Vec2::new(0.0, row as f32 * step), Vec2::new(sheets.width(), step - 5.0));
            if sorting {
                let resp = ui.interact(paper, ui.id().with(("mast", n)), egui::Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeVertical);
                if resp.dragged() {
                    held = true;
                    if let Some(at) = resp.interact_pointer_pos() {
                        to = Some((row, ((at.y - sheets.top()) / step).clamp(0.0, 5.0) as usize));
                    }
                }
            }
            let area = paint_mast(&p, paper, n);
            if !sorting {
                // Where the edge of whatever it was went over this mast
                for sec in [LOST[n], LOST[n] + GONE[n]] {
                    let x = area.left() + (LEAD_SEC + sec) / PAPER_SEC * area.width();
                    p.rect_filled(Rect::from_min_size(Pos2::new(x - 1.0, paper.top()), Vec2::new(2.0, paper.height())), 0.0, ORANGE);
                }
            }
        }
        if let Some((from, to)) = to.filter(|(from, to)| from != to) {
            let order = &mut self.progress.ninth.order;
            if from < to {
                order[from..=to].rotate_left(1);
            } else {
                order[to..=from].rotate_right(1);
            }
        }
        if sorting && !held && self.progress.ninth.order == ORDER {
            self.masts_in_order();
        }
    }

    fn masts_in_order(&mut self) {
        self.progress.ninth.pinned = true;
        self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
        self.push_log("RECORDER: NODE 2 FIRST, NODE 5 LAST. IT WAS ROUND, AND IT WAS IN NO HURRY");
        self.second_envelope();
        self.card = Some(circle_card());
        self.go_on_to(Stage::Letter);
    }

    // ------------------------------------------------------------ the step

    pub(crate) fn lift_mast(&mut self) {
        let r = &self.rover;
        let there = distance(r.pos_m, footing()) < 30.0 && distance(r.pos_m, r.target_m) < 5.0;
        let n = &mut self.progress.ninth;
        let say = if n.stage != Stage::Lift {
            "ROVER: THERE IS NOTHING HERE THAT PERDIX OUGHT TO LIFT"
        } else if n.lifting > 0.0 {
            "ROVER: PERDIX IS AT IT ALREADY"
        } else if !there {
            "ROVER: THE SIXTH MAST IS AT 110 -500. 'ROVER GOTO 110 -500' FIRST, AND 'ROVER LIFT' WHEN HE IS THERE"
        } else {
            n.lifting = 0.001;
            "ROVER: TAKING NODE 5 OFF ITS PLATE. THE BOLTS COME OUT AS EASILY AS THEY WENT IN"
        };
        self.push_log(say);
    }

    fn update_lift(&mut self, dt: f32) {
        let before = self.progress.ninth.lifting;
        if before == 0.0 {
            return;
        }
        if distance(self.rover.pos_m, footing()) > 30.0 && !self.progress.sixth.lifted {
            self.progress.ninth.lifting = 0.0;
            self.push_log("ROVER: CALLED AWAY. NODE 5 IS STILL ON ITS PLATE");
            return;
        }
        let now = before + dt;
        self.progress.ninth.lifting = now;
        let passed = |at: f32| before < at && now >= at;
        if passed(LIFT_SEC) {
            self.progress.sixth.lifted = true;
            // The echo goes with it.
            self.fold.reset();
            self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
            self.push_log("MASTS: NODE 5 IS ON PERDIX'S BACK");
        }
        if passed(LIFT_SEC + 1.0) {
            self.push_log("ROVER: BRUSHING THE PLATE. COMMAND ON RECORD: NONE");
        }
        if passed(LIFT_SEC + 1.0 + BRUSH_SEC) {
            self.push_log("ROVER: BRUSHING THE PLATE AGAIN");
        }
        if now >= LIFT_SEC + 1.0 + 2.0 * BRUSH_SEC && self.card.is_none() {
            self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
            self.push_log("CAMPAIGN [CH.09 COMPLETE]: NOTHING IS STANDING ON THE STEP");
            self.card = Some(last_card());
            self.go_on_to(Stage::Last);
        }
    }

    // ------------------------------------------------------------ the door

    fn update_silence(&mut self, dt: f32) {
        let before = self.progress.ninth.into;
        let now = before + dt;
        self.progress.ninth.into = now;
        let passed = |at: f32| before < at && now >= at;
        if passed(SITS_AT) {
            self.push_log("SEISMIC: ALL THREE VAULTS TOGETHER, VERY GENTLY. NO SOURCE");
        }
        if self.progress.ninth.stage == Stage::Hush && now >= TAP_AT {
            self.audio_bridge.trigger_cue(UiSoundCue::Tap);
            self.push_log("SEISMIC: ONE TAP");
            self.go_on_to(Stage::Door);
        }
        if passed(TAP_AT + 13.0) {
            self.push_log("YOU COUNT TO THIRTEEN, AND NOTHING COMES. WHEN THERE IS A WAIT, IT IS MEANT FOR YOU");
        }
    }

    /// The player has knocked when knocking isn't what is wanted. Returns whether that was so.
    pub(crate) fn holds_the_knock(&mut self) -> bool {
        match self.progress.ninth.stage {
            Stage::Hush => self.push_log("YOUR HAND IS OUT. BUT IT ISN'T YOUR TURN"),
            Stage::Door => self.push_log("YOUR HAND IS OUT. BUT THEY HAVE COUNTED ALL THE WAY DOWN, AND THERE IS NOTHING UNDER TWO. ONE IS ONLY SOMEBODY AT A DOOR"),
            _ => return false,
        }
        true
    }

    pub(crate) fn open_door(&mut self) {
        match self.progress.ninth.stage {
            Stage::Door => {}
            Stage::Hush => return self.push_log("OPEN: NOT YET. NOBODY HAS KNOCKED"),
            s if s > Stage::Door => return self.push_log("OPEN: IT ISN'T LOCKED"),
            _ => return self.push_log("OPEN: THERE IS ONE DOOR, AND NOBODY AT IT"),
        }
        self.progress.seventh.off[KETTLE] = false;
        self.go_on_to(Stage::Morning);
        self.refresh_sources();
        self.fold.reset();
        self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
        self.push_log("YOU GET UP, AND STRAIGHTEN YOUR COLLAR, AND OPEN THE DOOR");
        let knows_chair = self.progress.finds.iter().any(|f| f == "chair");
        self.card = Some(morning_card(knows_chair));
    }

    // ------------------------------------------------------------ what to do

    pub(crate) fn ninth_objectives(&self) -> Vec<(String, bool)> {
        let item = |t: &str, done| (t.to_string(), done);
        let quiet = item("Everything switched off (F5)", self.all_off());
        match self.progress.ninth.stage {
            Stage::Alone | Stage::Shadow => vec![quiet, item("Put your first star on: B0329+54 (F1)", self.locked_target() == Some(REFERENCE))],
            Stage::Passed => vec![item("PRINT the fold (F1)", false)],
            Stage::Order => vec![item("Archive, CHART STRIPS: the mast that lost it first goes on top", false)],
            Stage::Letter => vec![item("Read Wren's second page (LETTERS)", false)],
            Stage::Lift => vec![
                item("Send Perdix to the sixth mast (110, -500)", distance(self.rover.pos_m, footing()) < 30.0),
                item("ROVER LIFT", self.progress.sixth.lifted),
            ],
            Stage::Last => vec![
                quiet,
                item("Turn the dish to the patch", self.aimed_at_the_patch()),
                item("Open F2, and sit still", self.inst.mode == InstrumentMode::Seismometer),
            ],
            Stage::Hush => vec![item("Listen", false)],
            Stage::Door => vec![item("The wait is meant for you", false)],
            Stage::Morning => vec![item("WAKE ALL, and wait for the relay", false)],
            Stage::Post => vec![item("Write back to Ruza Tamm (LETTERS)", false)],
            _ => Vec::new(),
        }
    }

    pub(crate) fn ninth_hint(&self) -> Option<String> {
        let n = &self.progress.ninth;
        let running = seventh::THINGS.iter().zip(self.progress.seventh.off).find(|(_, off)| !off).map(|(t, _)| t);
        Some(match (n.stage, running) {
            (Stage::Alone | Stage::Last, Some(thing)) => format!("THE STATION HAS TO BE QUIET FOR THIS. 'STANDBY {thing}'"),
            (Stage::Alone | Stage::Last, _) if !self.inst.high_voltage_enabled => "THE MASTS ARE DEAF. RAISE THEM WITH 'MASTS RAISE', OR SWITCH ON THE HIGH VOLTAGE".into(),
            (Stage::Alone, _) => "'SLEW 53.24 54.57', 'FOLD 0.7145', AND LET IT STAND THERE FOR HALF A MINUTE".into(),
            (Stage::Shadow, _) => "WATCH F1".into(),
            (Stage::Passed, _) => "PRESS PRINT ON F1".into(),
            (Stage::Order, _) => "IN THE ARCHIVE, UNDER CHART STRIPS, DRAG THE STRIPS UP AND DOWN. FROM THE TOP: NODE 2, 1, 0, 3, 4, 5".into(),
            (Stage::Letter, _) => "TYPE 'LETTERS'. THE SECOND ENVELOPE IS FOR NOW".into(),
            (Stage::Lift, _) if n.lifting > 0.0 => "LEAVE PERDIX TO IT".into(),
            (Stage::Lift, _) => "'ROVER GOTO 110 -500', AND WHEN HE IS THERE 'ROVER LIFT'".into(),
            (Stage::Last, _) => {
                let a = &self.truth.anomaly;
                format!("'SLEW {:.2} {:.2}', THEN OPEN F2, TOUCH NOTHING, AND WAIT FOR THE HISS TO STOP", a.ra_deg, a.dec_deg)
            }
            (Stage::Hush, _) => "LISTEN".into(),
            (Stage::Door, _) if n.hints == 0 => "WHO KNOCKS FROM THE INSIDE?".into(),
            (Stage::Door, _) => "SOMEBODY IS AT THE DOOR. TYPE 'OPEN'".into(),
            (Stage::Morning, _) if self.is_off(RELAY) => "'WAKE ALL' SWITCHES THE STATION BACK ON".into(),
            (Stage::Morning, _) => "THE POST COMES WHEN THE RELAY IS UP. GIVE IT A FEW MINUTES".into(),
            (Stage::Post, _) => "TYPE 'LETTERS', AND WRITE BACK TO RUZA TAMM".into(),
            _ => return None,
        })
    }
}

/// One mast's strip, with its name at the left. Returns where the trace is.
fn paint_mast(p: &egui::Painter, paper: Rect, n: usize) -> Rect {
    let strip = mast_strip(n);
    p.rect_filled(paper, 1.0, PAPER);
    p.text(paper.left_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, &strip.title, FontId::monospace(12.0), PAPER_INK);
    let area = Rect::from_min_max(paper.min + Vec2::new(78.0, 6.0), paper.max - Vec2::new(8.0, 6.0));
    let rule = egui::Color32::from_rgb(226, 190, 168);
    for k in 0..=strip.rules {
        let x = area.left() + area.width() * k as f32 / strip.rules as f32;
        let wide = if k % 5 == 0 { 1.0 } else { 0.5 };
        p.rect_filled(Rect::from_min_size(Pos2::new(x, paper.top()), Vec2::new(wide, paper.height())), 0.0, rule);
    }
    let trace = strip.trace();
    let last = (trace.len() - 1) as f32;
    let points = trace.iter().enumerate().map(|(k, v)| Pos2::new(area.left() + k as f32 / last * area.width(), area.bottom() - v * area.height())).collect();
    p.add(Shape::line(points, Stroke::new(1.2, PAPER_INK)));
    area
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    impl Ninth {
        pub fn at(stage: Stage) -> Self {
            Self { stage, order: [0, 1, 2, 3, 4, 5], ..Default::default() }
        }
    }

    #[test]
    fn the_shadow_is_round_and_goes_from_node_two_to_node_five() {
        let mut by_loss = [0u8, 1, 2, 3, 4, 5];
        by_loss.sort_by(|a, b| LOST[*a as usize].total_cmp(&LOST[*b as usize]));
        assert_eq!(by_loss, ORDER);
        // Far enough apart to be told on paper
        assert!(ORDER.windows(2).all(|w| LOST[w[1] as usize] - LOST[w[0] as usize] >= 0.9));
        // The outer masts, 1 and 3, lose it for less time than any other; Node 5 for the longest.
        assert!([0, 2, 4, 5].iter().all(|n| GONE[*n] > GONE[1].max(GONE[3])));
        assert!((0..5).all(|n| GONE[n] < GONE[5]));
        // For a while no mast has it, and all have it back before the end.
        let shadow = |into| Ninth { stage: Stage::Shadow, into, ..Default::default() };
        assert!((0..240).any(|k| shadow(k as f32 / 10.0).star_left() == 0.0));
        assert_eq!(shadow(PASSED_SEC).star_left(), 1.0);
        assert!(LEAD_SEC + PASSED_SEC < PAPER_SEC);
    }
}
