//! Chapters seven and eight. The answer to a knock takes eleven seconds and not thirteen: they are
//! counting down. The map in the second letter turns out to be a date, and the station, which was
//! built to be quiet, has to be made quiet.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::campaign::EarthDirective;
use crate::pulsars::{self, SURVEY_MHZ};
use crate::recorder::{Mark, Strip};
use crate::story::Card;
use crate::theme::*;
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Stroke, Vec2};
use serde::{Deserialize, Serialize};

/// The night on which every star on the map ticks at the number it is given there.
pub const DAY: u32 = 23;
const LAST_DAY: u32 = 60;
const CODE: &str = "LAMBDA-13";
/// Seconds of play between chapter 7 and the message that opens chapter 8.
const EARTH_AFTER_SEC: f64 = 45.0;

/// A line on the map that the player can check.
pub struct MapLine {
    pub star: &'static str,
    /// The beat it gives, which the star will not have for some weeks yet. Real pulsars slow down
    /// far too little for it to show.
    pub period_sec: f32,
    /// How far a fold at that beat leans today, in turns from top to bottom.
    lean: f32,
}

/// Shortest first.
pub const LINES: [MapLine; 3] = [
    MapLine { star: "B0950+08", period_sec: 0.2532, lean: 0.52 },
    MapLine { star: "B2217+47", period_sec: 0.5387, lean: 0.34 },
    MapLine { star: "B1919+21", period_sec: 1.3379, lean: 0.62 },
];

/// What the station still has running, loudest first.
pub const THINGS: [&str; 4] = ["RELAY", "BEACONS", "RADAR", "KETTLE"];
const LOUD: [f32; 4] = [1.0, 0.42, 0.17, 0.06];
const AT_MHZ: [f32; 4] = [22.0, 11.5, 17.0, 7.3];
pub const RELAY: usize = 0;
pub const BEACONS: usize = 1;
pub const RADAR: usize = 2;
pub const KETTLE: usize = 3;

#[derive(Clone, Copy, Default, PartialEq, PartialOrd, Debug, Serialize, Deserialize)]
pub enum Stage {
    #[default]
    Waiting,
    /// The answer took eleven seconds. The card comes a moment later.
    Eleven,
    Map,
    /// The date is known, and Earth has been written to.
    Dated,
    /// Earth has replied.
    Asked,
    Hum,
    Quiet,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Seventh {
    pub stage: Stage,
    /// Play time this stage began.
    pub(crate) since: f64,
    /// How far ahead the date in the archive is set.
    pub day: u32,
    /// Stars seen to stand straight.
    pub stood: Vec<String>,
    /// Which of `THINGS` are switched off.
    pub off: [bool; 4],
}

impl Seventh {
    pub fn chapter(&self) -> Option<u8> {
        match self.stage {
            Stage::Eleven | Stage::Map => Some(7),
            Stage::Dated | Stage::Asked | Stage::Hum => Some(8),
            _ => None,
        }
    }

    /// The last chapter begun, for the row of segments on the mission strip.
    pub fn reached(&self) -> u8 {
        if self.stage == Stage::Waiting { 0 } else { self.chapter().unwrap_or(8) }
    }

    /// Seconds between a knock and its answer.
    pub fn answer_sec(&self) -> f64 {
        match self.stage {
            Stage::Waiting => 13.0,
            Stage::Eleven | Stage::Map => 11.0,
            Stage::Dated | Stage::Asked | Stage::Hum => 7.0,
            Stage::Quiet => 5.0,
        }
    }
}

/// How far a strip leans with the date set to `day`.
pub fn lean_on(strip: &Strip, day: u32) -> f32 {
    strip.lean * (1.0 - day as f32 / DAY as f32)
}

fn eleven_card() -> Card {
    Card::new(
        "CHAPTER 7",
        "Eleven",
        &[
            "It was eleven. It has always been thirteen, and tonight you counted eleven.",
            "When the wait gets shorter, somebody is getting nearer. That was your first thought, and you liked it. But something that was only getting nearer would have gone through twelve.",
            "They are counting again, and this time they are counting down. You only do that if there is something at the bottom.",
            "Get out the page from the second voice. You called it a map, and theirs, and put it away. Look at it properly.",
        ],
        "OPEN THE DRAWER",
    )
}

fn date_card() -> Card {
    Card::new(
        "TWENTY-THREE DAYS",
        "It was never their address",
        &[
            "Pulsars slow down. Every one of them, always. So the number isn't only a name, it is a date. On an old map every star would be ticking too fast. These were all too slow.",
            "Three of them stand up straight on the same night. You do the other eleven, to be sure, and so do they. The night hasn't happened yet.",
            "At that hour those fourteen will be over the horizon, and the ones that were left out will be under it. There is one place with that sky, and you are sitting in it.",
            "It isn't a map of where they live. It is your address, with a time on it.",
        ],
        "WRITE IT DOWN",
    )
}

fn off_card() -> Card {
    Card::new(
        "CHAPTER 8",
        "Everything Off",
        &[
            "There is a lander due that same week, and a lander comes down like a dropped piano. You had to tell somebody. You wrote to Ruza Tamm, gave the date, and said that you couldn't say why.",
            "The answer has come, sealed. DECRYPT it.",
        ],
        "OPEN IT",
    )
}

fn quiet_card() -> Card {
    Card::new(
        "NOTHING BUT SKY",
        "Everything Off",
        &[
            "It was the kettle. There is a clock in it.",
            "Now there is nothing on F5 but sky. You came to the quietest place there is, all of you, and then you sat in it, one after another, humming.",
            "You drink cold water, and feel noble about it. Then you knock on the floor plate, once, and count. You don't get very far.",
        ],
        "SIT STILL",
    )
}

impl LunarTerminalApp {
    fn enter(&mut self, stage: Stage) {
        self.progress.seventh.stage = stage;
        self.progress.seventh.since = self.progress.played_sec;
    }

    /// Whether the next answer is the one that comes too soon.
    fn counts_down_next(&self) -> bool {
        let p = &self.progress;
        p.seventh.stage == Stage::Waiting && p.sixth.answers >= 1 && p.message.second.read
    }

    /// Seconds the answer to a knock takes tonight.
    pub(crate) fn answer_sec(&self) -> f64 {
        if self.counts_down_next() { 11.0 } else { self.progress.ninth.answer_sec().unwrap_or(self.progress.seventh.answer_sec()) }
    }

    /// An answer has just come, `after` seconds after the knock.
    pub(crate) fn heard_an_answer(&mut self, after: f64) {
        if after < 12.0 && self.counts_down_next() {
            self.enter(Stage::Eleven);
        }
    }

    pub(crate) fn update_seventh(&mut self) {
        let waited = self.progress.played_sec - self.progress.seventh.since;
        match self.progress.seventh.stage {
            Stage::Eleven if waited > 2.5 && self.card.is_none() => {
                self.enter(Stage::Map);
                self.progress.message.open_page = crate::message::TAB_SECOND;
                self.progress.message.second.voice = 2;
                self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
                self.push_log("EVENT [ELEVEN]: THE ANSWER CAME TOO SOON. LOOK AT THE SECOND VOICE AGAIN, IN THE DECODER");
                self.card = Some(eleven_card());
                self.autosave();
            }
            Stage::Dated if waited > EARTH_AFTER_SEC && self.card.is_none() && self.truth.l2_relay_elevation_deg > 4.0 => {
                self.comms.directives.push(EarthDirective {
                    id: "DIR-113".into(),
                    title: "LANDER, AND THE RELAY".into(),
                    encrypted_payload: "0x7C13::1D0E::5A17::[TAMM, PERSONAL]".into(),
                    decrypted_text: format!(
                        "LANDER HELD. YOU MAY ALSO SWITCH OFF THE RELAY. THAT IS {DAY} DAYS WITHOUT A VOICE FROM HOME. IF YOU BREAK A LEG NOBODY WILL KNOW. IF YOU UNDERSTAND THIS, SEND: REPLY {CODE}"
                    ),
                    auth_code: CODE.into(),
                    received: true,
                    decrypted: false,
                    replied: false,
                });
                self.enter(Stage::Asked);
                self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
                self.push_log("COMMS [INCOMING L2]: SEALED DIRECTIVE DIR-113 RECEIVED. OPEN F11 OR TYPE 'DECRYPT'");
                self.card = Some(off_card());
                self.autosave();
            }
            Stage::Asked if self.comms.directives.iter().any(|d| d.auth_code == CODE && d.replied) => {
                self.enter(Stage::Hum);
                self.last_post();
                self.autosave();
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ the map

    /// Pointing at a star on the map tunes in to it, as SURVEY would.
    pub(crate) fn aim_at_map_star(&mut self) {
        if self.progress.seventh.stage != Stage::Map {
            return;
        }
        let (ra, dec) = (self.inst.target_ra, self.inst.target_dec);
        let star = LINES.iter().filter_map(|l| pulsars::find(l.star)).find(|p| (p.ra_deg - ra).hypot(p.dec_deg - dec) < 3.0);
        if let Some(p) = star {
            self.progress.survey = Some(p.name.into());
            self.refresh_sources();
            self.inst.libration_comp_enabled = true;
            self.inst.bfo_freq_mhz = SURVEY_MHZ;
            self.inst.dedispersion_dm = p.dm;
            self.push_log(&format!("ATLAS: THAT IS PSR {}. TUNED TO IT. NOW FOLD IT AT THE NUMBER ON THE MAP", p.name));
        }
    }

    /// Beside the second voice's picture: what the lengths of the lines say.
    pub(crate) fn draw_map_lines(&mut self, ui: &mut egui::Ui) {
        let s = &self.progress.seventh;
        if s.stage < Stage::Map {
            return;
        }
        ui.add_space(6.0);
        if s.stage > Stage::Map {
            ui.label(prose("Not a map of where they live. Your address, and a night twenty-three days off.", 15.0, AMBER));
            return;
        }
        ui.label(prose(
            "Every line has a different length, and you never asked why. Each is a star that ticks, and the length is how long its beat takes, counted in the beat of cold hydrogen, the one ruler you both own. You know three of them by their walk.",
            14.5,
            TEXT,
        ));
        let mut aim = None;
        for (n, line) in LINES.iter().enumerate() {
            let stood = s.stood.iter().any(|x| x == line.star);
            let Some(p) = pulsars::find(line.star) else { continue };
            ui.horizontal(|ui| {
                ui.label(mono(format!("{} {}  {:.4} s", if stood { "■" } else { "□" }, line.star, line.period_sec), 12.0, if stood { DIM } else { AMBER }));
                if ui.button("AIM AT IT").on_hover_text(format!("SLEW {:.2} {:.2}, FOLD {:.4}", p.ra_deg, p.dec_deg, line.period_sec)).clicked() {
                    aim = Some(n);
                }
            });
        }
        ui.label(prose("Fold each one at their number, not ours, and PRINT it on F1.", 14.0, DIM));
        if let Some(line) = aim.map(|n| &LINES[n]) {
            let p = pulsars::find(line.star).expect("map stars are in the atlas");
            self.execute_command(&format!("SLEW {:.2} {:.2}", p.ra_deg, p.dec_deg));
            self.execute_command(&format!("FOLD {:.4}", line.period_sec));
            self.switch_mode(crate::types::InstrumentMode::VlfRadioArray);
        }
    }

    /// Marks a fold of a star on the map, if that is what is being printed.
    pub(crate) fn marks_line(&mut self, strip: &mut Strip) {
        if self.progress.seventh.stage != Stage::Map {
            return;
        }
        let Some(line) = self.locked_target().and_then(|name| LINES.iter().find(|l| l.star == name)) else { return };
        if (self.fold.fold_period_sec - line.period_sec).abs() > 0.000_06 {
            self.push_log(&format!("RECORDER: AT OUR NUMBER {} STANDS STRAIGHT, AS IT SHOULD. TRY THEIRS: 'FOLD {:.4}'", line.star, line.period_sec));
            return;
        }
        self.progress.strips.retain(|s| !(s.mark == Mark::Line && s.title == line.star));
        // Room on the board for all three
        for s in self.progress.strips.iter_mut().filter(|s| s.mark != Mark::Line) {
            s.pinned = false;
        }
        strip.title = line.star.into();
        strip.scale = "BEAT UNDER BEAT, THEIR NUMBER".into();
        strip.mark = Mark::Line;
        strip.lean = line.lean;
        strip.pinned = true;
        self.progress.seventh.day = 0;
        self.push_log("RECORDER: IT LEANS. THEIR NUMBER IS OFF, BY ALMOST NOTHING. TURN THE DATE IN THE ARCHIVE, UNDER CHART STRIPS");
    }

    /// The date dial, under the list of strips.
    pub(crate) fn draw_date(&mut self, ui: &mut egui::Ui) {
        if self.progress.seventh.stage != Stage::Map || !self.progress.strips.iter().any(|s| s.mark == Mark::Line) {
            return;
        }
        ui.add_space(8.0);
        ui.label(prose("Pulsars slow down. If their number is wrong today, on what day is it right?", 14.0, TEXT));
        ui.spacing_mut().slider_width = 150.0;
        ui.add(egui::Slider::new(&mut self.progress.seventh.day, 0..=LAST_DAY).text("DATE"));
        let day = self.progress.seventh.day;
        ui.label(mono(if day == 0 { "TODAY".into() } else { format!("{day} DAYS FROM NOW") }, 11.0, AMBER));
        ui.horizontal(|ui| {
            if ui.button("◀").clicked() {
                self.progress.seventh.day = day.saturating_sub(1);
            }
            if ui.button("▶").clicked() {
                self.progress.seventh.day = (day + 1).min(LAST_DAY);
            }
        });
        // Only once the player has let go of it
        if day == DAY && !ui.input(|i| i.pointer.any_down()) {
            self.stands_straight();
        }
        for star in &self.progress.seventh.stood {
            ui.label(mono(format!("■ {star} STANDS STRAIGHT ON DAY {DAY}"), 10.5, GREEN));
        }
        let left = LINES.len() - self.progress.seventh.stood.len();
        if left > 0 && !self.progress.seventh.stood.is_empty() {
            ui.label(prose(if left == 1 { "One more, to be sure." } else { "One star could be chance. Do another." }, 14.0, DIM));
        }
    }

    fn stands_straight(&mut self) {
        let s = &mut self.progress.seventh;
        let new: Vec<String> = self
            .progress
            .strips
            .iter()
            .filter(|p| p.mark == Mark::Line && !s.stood.contains(&p.title))
            .map(|p| p.title.clone())
            .collect();
        if new.is_empty() {
            return;
        }
        for star in new {
            self.push_log(&format!("RECORDER: {star} STANDS STRAIGHT ON DAY {DAY}"));
            self.progress.seventh.stood.push(star);
        }
        self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
        if self.progress.seventh.stood.len() >= LINES.len() {
            self.enter(Stage::Dated);
            self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
            self.push_log("CAMPAIGN [CH.07 COMPLETE]: ALL ON THE SAME NIGHT, AND IT HASN'T HAPPENED YET");
            self.card = Some(date_card());
            self.autosave();
        }
    }

    // ------------------------------------------------------------ the hum

    pub(crate) fn is_off(&self, thing: usize) -> bool {
        self.progress.seventh.off[thing]
    }

    pub(crate) fn standby(&mut self, word: &str) {
        if self.progress.seventh.stage < Stage::Hum {
            self.push_log("STANDBY: THERE IS NO REASON TO SWITCH ANYTHING OFF YET");
            return;
        }
        let word = word.to_uppercase();
        let Some(n) = THINGS.iter().position(|t| *t == word) else {
            self.push_log(&format!("STANDBY: YOU SWITCH OFF THE {word}. NOT ONE LINE ON F5 MOVES, SO YOU SWITCH IT ON AGAIN"));
            return;
        };
        if self.progress.seventh.off[n] {
            self.push_log(&format!("STANDBY: THE {word} IS ALREADY OFF"));
            return;
        }
        if n == RELAY && self.progress.letters.last_post_unread() {
            self.push_log("STANDBY: THERE IS POST YOU HAVEN'T READ, AND IT IS THE LAST. TYPE 'LETTERS' FIRST");
            return;
        }
        self.progress.seventh.off[n] = true;
        self.audio_bridge.trigger_cue(UiSoundCue::Keystroke);
        self.push_log(match n {
            RELAY => "STANDBY: THE RELAY IS OFF. THAT WAS EARTH",
            BEACONS => "STANDBY: THE MASTS HAVE STOPPED SAYING THEIR NAMES",
            RADAR => "STANDBY: THE RADAR IS OFF. PERDIX WILL HAVE TO FIND HIS WAY BY HIS OWN TRACKS",
            _ => "STANDBY: THE KETTLE IS OFF AT THE WALL. THERE IS A CLOCK IN IT",
        });
        if self.progress.seventh.stage == Stage::Hum {
            if self.progress.seventh.off == [true; 4] {
                self.enter(Stage::Quiet);
                self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
                self.push_log("CAMPAIGN [CH.08 COMPLETE]: THERE IS NOTHING ON F5 BUT SKY");
                self.card = Some(quiet_card());
                self.autosave();
            } else if self.progress.seventh.off[..3] == [true; 3] {
                self.push_log("STANDBY: THAT WAS THE LAST THING ON THE LIST. THERE IS STILL ONE LINE ON F5");
            }
        }
    }

    pub(crate) fn wake(&mut self, word: &str) {
        let word = word.to_uppercase();
        let named = THINGS.iter().position(|t| *t == word);
        if named.is_none() && word != "ALL" {
            self.push_log("ERR: USE WAKE RELAY|BEACONS|RADAR|KETTLE|ALL");
            return;
        }
        for (n, off) in self.progress.seventh.off.iter_mut().enumerate() {
            *off &= named.is_some_and(|k| k != n);
        }
        self.push_log(&format!("WAKE: {word} BACK ON"));
    }

    /// Above the search on F5: what the station itself puts into the sky.
    pub(crate) fn draw_hum(&mut self, ui: &mut egui::Ui) {
        if self.progress.seventh.stage < Stage::Hum {
            return;
        }
        let off = self.progress.seventh.off;
        let silent = self.progress.ninth.is_silent();
        ui.label(mono("THE STATION'S OWN NOISE, 0-30 MHz, DRAWN TO THE HEIGHT OF WHAT IS LEFT", 11.0, AMBER));
        let height = (ui.available_height() * 0.42).max(120.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), egui::Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, WELL);
        p.rect_stroke(rect, 0.0, Stroke::new(1.0, EDGE));
        let now = if self.inst.crt_steady { 0.0 } else { ui.input(|i| i.time) };
        let slot = (now * 8.0).rem_euclid(10_000.0) as u32;
        // The plot grows until the loudest thing left fills it, so each line hides the next.
        let top = (0..4).filter(|n| !off[*n]).map(|n| LOUD[n]).fold(0.03, f32::max);
        let level = |n: usize| -> f32 {
            let sway = match n {
                // The masts take turns, the radar sweeps, and the kettle does nothing at all.
                BEACONS => 0.55 + 0.45 * ((now * 1.2).fract() < 0.5) as u8 as f32,
                RADAR => 0.65 + 0.35 * (now as f32 * 1.7).sin(),
                _ => 1.0,
            };
            if off[n] { 0.0 } else { LOUD[n] * sway }
        };
        let points: Vec<Pos2> = (0..=300)
            .map(|k| {
                let mhz = k as f32 / 10.0;
                let sky = if silent { 0.0 } else { 0.012 * scatter(slot.wrapping_mul(577).wrapping_add(k)) };
                let own: f32 = (0..4).map(|n| level(n) * (-((mhz - AT_MHZ[n]) / 0.16).powi(2)).exp()).sum();
                let y = ((sky + own) / top).min(1.0);
                Pos2::new(rect.left() + mhz / 30.0 * rect.width(), rect.bottom() - 6.0 - y * (rect.height() - 34.0))
            })
            .collect();
        p.add(egui::Shape::line(points, Stroke::new(1.3, GREEN)));
        for n in 0..4 {
            // Too small to have a name until the louder ones are gone
            if off[n] || LOUD[n] / top < 0.12 {
                continue;
            }
            let name = if n == KETTLE && self.progress.seventh.stage == Stage::Hum { "?  STEADY, FROM NO DIRECTION" } else { THINGS[n] };
            let at = Pos2::new(rect.left() + AT_MHZ[n] / 30.0 * rect.width() + 8.0, rect.top() + 8.0);
            p.text(at, Align2::LEFT_TOP, name, FontId::monospace(11.0), AMBER);
        }
        if off == [true; 4] {
            p.text(rect.center_top() + Vec2::new(0.0, 12.0), Align2::CENTER_TOP, if silent { "NOT EVEN SKY" } else { "NOTHING BUT SKY" }, FontId::monospace(12.0), DIM);
        }
        let mut press = None;
        ui.horizontal(|ui| {
            ui.label(mono("RUNNING:", 10.5, DIM));
            for (n, name) in THINGS.iter().enumerate().take(3) {
                let text = mono(format!("{name} {}", if off[n] { "OFF" } else { "ON" }), 11.0, if off[n] { DIM } else { TEXT });
                if ui.button(text).clicked() {
                    press = Some(format!("{} {name}", if off[n] { "WAKE" } else { "STANDBY" }));
                }
            }
            if off[KETTLE] {
                ui.label(mono("KETTLE OFF", 11.0, DIM));
            } else if off[..3] == [true; 3] && self.progress.seventh.stage == Stage::Hum {
                ui.label(mono("AND SOMETHING THAT ISN'T ON THE LIST. 'STANDBY' AND ITS NAME", 10.5, BLUE));
            }
        });
        if let Some(cmd) = press {
            self.execute_command(&cmd);
        }
        ui.add_space(4.0);
    }

    // ------------------------------------------------------------ what to do

    pub(crate) fn seventh_objectives(&self) -> Vec<(String, bool)> {
        let s = &self.progress.seventh;
        let order = self.comms.directives.iter().find(|d| d.auth_code == CODE);
        match s.stage {
            Stage::Eleven => vec![("KNOCK, and count".into(), false)],
            Stage::Map => LINES.iter().map(|l| (format!("{} on its day", l.star), s.stood.iter().any(|x| x == l.star))).collect(),
            Stage::Dated => vec![("Wait for Earth to answer".into(), false)],
            Stage::Asked => vec![
                ("Read DIR-113 (F11)".into(), order.is_some_and(|d| d.decrypted)),
                (format!("Send REPLY {CODE}"), order.is_some_and(|d| d.replied)),
            ],
            Stage::Hum => vec![
                ("Read the last post".into(), !self.progress.letters.last_post_unread()),
                (format!("Switch off everything on F5: {} so far", s.off.iter().filter(|o| **o).count()), false),
            ],
            _ => Vec::new(),
        }
    }

    pub(crate) fn seventh_hint(&self) -> Option<String> {
        let s = &self.progress.seventh;
        Some(match s.stage {
            Stage::Map => {
                let on_paper = self.progress.strips.iter().any(|p| p.mark == Mark::Line && !s.stood.contains(&p.title));
                let line = LINES.iter().find(|l| !s.stood.iter().any(|x| x == l.star))?;
                let p = pulsars::find(line.star)?;
                if on_paper {
                    format!("IN THE ARCHIVE, UNDER CHART STRIPS, TURN THE DATE FORWARD UNTIL THE LEANING LINE STANDS UP. IT IS DAY {DAY}")
                } else {
                    format!("'SLEW {:.2} {:.2}', 'FOLD {:.4}', AND WHEN F1 SAYS LOCKED, PRINT", p.ra_deg, p.dec_deg, line.period_sec)
                }
            }
            Stage::Dated => "EARTH WILL ANSWER WHEN THE RELAY IS UP. GIVE IT A MINUTE".into(),
            Stage::Asked => format!("'DECRYPT', AND THEN 'REPLY {CODE}'"),
            Stage::Hum if self.progress.letters.last_post_unread() => "TYPE 'LETTERS'. TWO HAVE COME".into(),
            Stage::Hum if s.off[..3] != [true; 3] => "ON F5, SWITCH OFF WHAT THE STATION HAS RUNNING: 'STANDBY RELAY', 'STANDBY BEACONS', 'STANDBY RADAR'".into(),
            Stage::Hum => "ONE LINE LEFT. IT IS INDOORS, AND YOU USE IT EVERY DAY. 'STANDBY KETTLE'".into(),
            Stage::Quiet if self.progress.ninth.stage == crate::ninth::Stage::Waiting => "SIT STILL. NOTHING NEEDS DOING FOR A MOMENT".into(),
            Stage::Quiet if s.off != [false; 4] => "'WAKE ALL' SWITCHES THE REST OF THE STATION BACK ON".into(),
            Stage::Waiting if self.counts_down_next() => "KNOCK AGAIN ON A QUIET NIGHT, AND COUNT THE SECONDS UNTIL THE ANSWER".into(),
            Stage::Waiting if self.wants_a_knock() => "KNOCK ON A QUIET NIGHT, AND LISTEN. 'SUN NIGHT' MAKES IT NIGHT".into(),
            _ => return None,
        })
    }

    /// Free observing, with chapter 7 waiting for a knock.
    pub(crate) fn wants_a_knock(&self) -> bool {
        let p = &self.progress;
        p.sixth.stage == crate::sixth::Stage::Done && p.message.second.read && p.seventh.stage == Stage::Waiting
    }
}

/// The rows of a leaning strip: one short bar for every few beats, each a little to one side.
pub fn paint_rows(p: &egui::Painter, area: Rect, peak: f32, lean: f32) {
    const ROWS: usize = 13;
    let tall = area.height() / ROWS as f32;
    for row in 0..ROWS {
        let down = row as f32 / (ROWS - 1) as f32 - 0.5;
        for turn in -1..=2 {
            let x = (peak + turn as f32 + lean * down) / 2.0;
            let wide = 0.03 + 0.012 * scatter(row as u32 * 3 + 40);
            let (from, to) = ((x - wide / 2.0).max(0.0), (x + wide / 2.0).min(1.0));
            if to > from {
                let top = area.top() + row as f32 * tall;
                p.rect_filled(
                    Rect::from_min_max(Pos2::new(area.left() + from * area.width(), top), Pos2::new(area.left() + to * area.width(), top + tall - 1.5)),
                    0.0,
                    PAPER_INK,
                );
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    impl Seventh {
        pub fn at(stage: Stage) -> Self {
            Self { stage, ..Default::default() }
        }
    }

    #[test]
    fn their_numbers_are_a_little_slow_and_right_on_one_day() {
        for l in &LINES {
            let ours = pulsars::find(l.star).unwrap().period_sec;
            assert!(l.period_sec > ours + 0.000_07 && l.period_sec < ours + 0.001, "{}", l.star);
            let strip = Strip { lean: l.lean, ..Default::default() };
            assert_eq!(lean_on(&strip, DAY), 0.0);
            assert!(lean_on(&strip, 0) > 0.3 && lean_on(&strip, LAST_DAY) < -0.3);
        }
        assert!(LINES.windows(2).all(|w| w[0].period_sec < w[1].period_sec));
    }
}
