//! Ground radar, along a line. Perdix drives 24 m and the echoes from below are laid side by side, so
//! that a buried stone draws an arch. The shape of the arch gives the speed of radio in the soil, and
//! the speed gives the depth.
//!
//! China's Yutu-2 rover does this on the far side. The speeds are those of dry lunar soil, 15 to 19 cm
//! in a nanosecond. What is buried here is invented, and always the same in the same place.

use crate::academy::Spot;
use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::faces::{small, Graph};
use crate::finds::distance;
use crate::ninth::Stage as Last;
use crate::screens::{big_button, split};
use crate::seventh::RADAR;
use crate::sixth::footing;
use crate::story::Card;
use crate::theme::*;
use crate::types::InstrumentMode;
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Stroke, Vec2};
use serde::{Deserialize, Serialize};

/// Half the length of a line, and how fast it is driven.
const HALF_M: f32 = 12.0;
const M_PER_SEC: f32 = 1.6;
/// The deepest echo drawn, by the time it takes.
const DEEPEST_NS: f32 = 60.0;
const COLS: usize = 120;
const ROWS: usize = 90;
/// The same stone is under every line begun in one square of this size.
const SQUARE_M: f32 = 40.0;
/// How near the plate a line has to begin to go over it.
const NEAR_PLATE_M: f32 = 30.0;
/// An old surface, all over the crater floor. Lunar soil deepens by about a metre in a billion years.
pub const LAYER_M: f32 = 3.6;
/// How far each step is below the one before, and where each begins and ends along the line.
pub const STEP_M: f32 = 0.9;
const STEPS: [(f32, f32); 2] = [(-3.5, 1.5), (1.5, 6.5)];
/// How close a depth must be, as a share of the true one.
const TOLERANCE: f32 = 0.10;
const SPEEDS: std::ops::RangeInclusive<f32> = 8.0..=26.0;
const FIRST_SPEED: f32 = 11.0;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
enum Site {
    /// Open ground, by its square.
    Soil([i32; 2]),
    /// Across the plate at the sixth footing.
    Plate,
}

impl Site {
    fn at(pos_m: [f32; 2]) -> Self {
        if distance(pos_m, footing()) < NEAR_PLATE_M {
            Site::Plate
        } else {
            Site::Soil(pos_m.map(|v| ((v / SQUARE_M).round() as i32).clamp(-13, 13)))
        }
    }

    /// Beyond the crater floor, where only the academy goes.
    fn is_practice(self) -> bool {
        matches!(self, Site::Soil([x, y]) if x.abs().max(y.abs()) > 13)
    }

    fn middle_m(self) -> [f32; 2] {
        match self {
            Site::Soil(square) => square.map(|k| k as f32 * SQUARE_M),
            Site::Plate => footing(),
        }
    }

    fn chance(self, k: u32) -> f32 {
        match self {
            Site::Soil([x, y]) => scatter(((x + 50) * 100 + y + 50) as u32 * 7 + k),
            Site::Plate => 0.5,
        }
    }

    /// Speed of radio in the soil, in centimetres a nanosecond.
    fn speed(self) -> f32 {
        15.0 + 4.0 * self.chance(0)
    }

    /// Where the stone is along the line, and how deep, in metres.
    fn stone(self) -> Option<(f32, f32)> {
        // None at half the depth of the layer, or forgetting to halve the time would seem to find that
        let deep = 1.0 + 1.35 * self.chance(2);
        (self != Site::Plate).then(|| (-6.0 + 12.0 * self.chance(1), if deep > 1.55 { deep + 0.5 } else { deep }))
    }

    /// Nanoseconds there and back.
    fn echo_ns(self, away_m: f32) -> f32 {
        2.0 * away_m * 100.0 / self.speed()
    }

    /// How strong the echo is at a place along the line. It swings to both sides of 0.
    fn echo(self, x: f32, ns: f32) -> f32 {
        let pulse = |at_ns: f32| {
            let a = ((ns - at_ns) / 1.3).powi(2);
            (1.0 - a) * (-a / 2.0).exp()
        };
        let mut sum = 1.2 * pulse(1.0);
        // The old floor is for the player to find, not for a class.
        let mut layer = if self.is_practice() { 0.0 } else { 0.5 };
        if let Some((at, deep)) = self.stone() {
            let off = x - at;
            sum += 1.1 / (1.0 + (off / 4.0).powi(2)) * pulse(self.echo_ns(deep.hypot(off)));
        } else {
            for (k, (from, to)) in STEPS.iter().enumerate() {
                // Flat along the tread, and an arch hanging from each end of it
                let off = (from - x).max(x - to).max(0.0);
                let loud = 1.0 / (1.0 + (off / 1.8).powi(2));
                sum += loud * pulse(self.echo_ns((STEP_M * (k + 1) as f32).hypot(off)));
            }
            // Whoever made the steps dug through it.
            layer *= ((x.abs() - 8.0) / 1.0).clamp(0.0, 1.0);
        }
        sum + layer * pulse(self.echo_ns(LAYER_M) + 0.5 * (x * 0.9).sin())
    }

    fn judge(self, depth_m: f32) -> Verdict {
        let is = |real: f32| (depth_m / real - 1.0).abs() <= TOLERANCE;
        if let Some((_, deep)) = self.stone() {
            if is(deep) {
                return Verdict::Stone;
            } else if is(LAYER_M) {
                return Verdict::Layer;
            } else if is(deep * 2.0) || is(LAYER_M * 2.0) {
                return Verdict::Doubled;
            }
        } else if is(STEP_M) || is(STEP_M * 2.0) {
            return Verdict::Steps;
        } else if is(LAYER_M) {
            return Verdict::Layer;
        }
        Verdict::Nothing
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Verdict {
    Stone,
    Layer,
    Steps,
    /// The way down and the way back.
    Doubled,
    Nothing,
}

#[derive(Clone, Serialize, Deserialize)]
struct Line {
    site: Site,
    /// Metres done. None while Perdix is on his way to where it begins.
    done_m: Option<f32>,
}

impl Line {
    fn finished(&self) -> bool {
        self.done_m.is_some_and(|m| m >= 2.0 * HALF_M)
    }

    fn place_m(&self, done_m: f32) -> [f32; 2] {
        let [x, y] = self.site.middle_m();
        [x - HALF_M + done_m, y]
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Soundings {
    line: Option<Line>,
    /// Squares whose stone has been measured.
    pub stones: Vec<[i32; 2]>,
    pub layer: bool,
    pub steps: bool,
    /// Perdix has gone to stand at the plate by himself, after the end.
    called: bool,
    /// The top of the curve, as metres along the line and nanoseconds.
    top: Option<[f32; 2]>,
    speed: Option<f32>,
    depth_m: Option<f32>,
    /// F8 is showing the line instead of the map.
    #[serde(skip)]
    pub open: bool,
}

impl Soundings {
    pub fn count(&self) -> usize {
        self.stones.len() + self.layer as usize + self.steps as usize
    }

    pub fn running(&self) -> bool {
        self.line.as_ref().is_some_and(|l| !l.finished())
    }

    /// A finished line for the academy, over a stone that is nowhere in the crater.
    pub fn practise(n: i32) -> Self {
        let line = Line { site: Site::Soil([20 + n, 20]), done_m: Some(2.0 * HALF_M) };
        Self { line: Some(line), open: true, ..Self::default() }
    }

    fn practice_stone(&self) -> Option<(Site, f32, f32)> {
        let site = self.line.as_ref()?.site;
        site.stone().map(|(along, deep)| (site, along, deep))
    }

    /// Whether the top of the arch has been marked, near enough to give the depth.
    pub fn top_is_right(&self) -> bool {
        let (Some((site, along, deep)), Some([x, ns])) = (self.practice_stone(), self.top) else { return false };
        (x - along).abs() < 1.0 && (ns / site.echo_ns(deep) - 1.0).abs() < 0.045
    }

    pub fn speed_is_right(&self) -> bool {
        self.practice_stone().zip(self.speed).is_some_and(|((site, ..), v)| (v / site.speed() - 1.0).abs() < 0.055)
    }

    /// How many times too deep a measured depth is.
    pub fn times_too_deep(&self, depth_m: f32) -> f32 {
        self.practice_stone().map_or(0.0, |(_, _, deep)| depth_m / deep)
    }

    /// What the player has read off so far: nanoseconds there and back, and centimetres a nanosecond.
    pub fn readings(&self) -> (Option<f32>, f32) {
        (self.top.map(|t| t[1]), self.speed.unwrap_or(FIRST_SPEED))
    }

    pub fn has_line(&self) -> bool {
        self.line.is_some()
    }

    /// Where stones have been measured, for the map.
    pub fn marks(&self) -> impl Iterator<Item = ([f32; 2], f32)> + '_ {
        self.stones.iter().filter_map(|s| {
            let site = Site::Soil(*s);
            let ([x, y], (along, deep)) = (site.middle_m(), site.stone()?);
            Some(([x + along, y], deep))
        })
    }

    /// Everything on this line is in the book.
    fn read(&self, site: Site) -> bool {
        match site {
            Site::Soil(square) => self.layer && self.stones.contains(&square),
            Site::Plate => self.steps,
        }
    }
}

impl LunarTerminalApp {
    /// ROVER LINE
    pub(crate) fn run_line(&mut self) {
        if self.is_off(RADAR) {
            return self.push_log("ROVER: THE GROUND RADAR IS SWITCHED OFF");
        }
        if self.rover.battery_pct < 5.0 {
            return self.push_log("ROVER: THE BATTERY IS TOO LOW FOR A LINE. LET HIM CHARGE FIRST");
        }
        let site = Site::at(self.rover.pos_m);
        if site == Site::Plate && self.progress.ninth.stage < Last::Morning {
            return self.push_log("ROVER: THERE IS A PLATE HERE, AND IT THROWS EVERYTHING BACK. NOTHING UNDER IT CAN BE SEEN");
        }
        let line = Line { site, done_m: None };
        self.rover.active_task = None;
        self.rover.target_m = line.place_m(0.0);
        let s = &mut self.progress.soundings;
        s.line = Some(line);
        (s.top, s.speed, s.depth_m) = (None, None, None);
        self.switch_mode(InstrumentMode::RoverTelemetry);
        self.progress.soundings.open = true;
        self.push_log("ROVER: RUNNING A LINE, 24 m, STRAIGHT EAST, RADAR DOWN");
    }

    pub(crate) fn update_soundings(&mut self, dt: f32) {
        let ended = self.progress.ninth.stage == Last::Done && !self.is_off(RADAR) && self.card.is_none();
        if ended && !self.progress.soundings.called {
            self.progress.soundings.called = true;
            if !self.progress.soundings.steps {
                self.push_log("ROVER: PERDIX KEEPS LOOKING TOWARD THE PLATE AT 110, -500. HIS GROUND RADAR IS ON. 'ROVER LINE' RUNS IT ALONG A LINE");
            }
        }
        let Some(mut line) = self.progress.soundings.line.clone().filter(|l| !l.finished()) else { return };
        let at = line.place_m(line.done_m.unwrap_or(0.0));
        if self.rover.target_m != at || self.rover.active_task.is_some() || self.is_off(RADAR) {
            self.progress.soundings.line = None;
            self.push_log("ROVER: CALLED AWAY FROM THE LINE. IT WILL HAVE TO BE RUN AGAIN");
            return;
        }
        match line.done_m {
            None if distance(self.rover.pos_m, at) <= 4.5 => line.done_m = Some(0.0),
            None => return,
            Some(m) => line.done_m = Some((m + M_PER_SEC * dt).min(2.0 * HALF_M)),
        }
        let now = line.place_m(line.done_m.unwrap_or(0.0));
        (self.rover.pos_m, self.rover.target_m) = (now, now);
        if line.finished() {
            self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
            self.push_log("ROVER: LINE DONE. ANYTHING SMALL AND BURIED DRAWS AN ARCH");
        }
        self.progress.soundings.line = Some(line);
    }

    /// DEPTH with a number of metres.
    pub(crate) fn depth_command(&mut self, depth_m: f32) {
        let s = &self.progress.soundings;
        let Some(line) = s.line.as_ref().filter(|l| l.finished()) else {
            return self.push_log("RADAR: THERE IS NO FINISHED LINE TO READ. 'ROVER LINE' RUNS ONE WHERE PERDIX IS");
        };
        let site = line.site;
        let known = match (site.judge(depth_m), site) {
            (Verdict::Stone, Site::Soil(square)) => s.stones.contains(&square),
            (Verdict::Layer, _) => s.layer,
            (Verdict::Steps, _) => s.steps,
            _ => false,
        };
        if known {
            return self.push_log("RADAR: THAT ONE IS IN THE BOOK ALREADY");
        }
        let card = match site.judge(depth_m) {
            Verdict::Doubled => return self.push_log("RADAR: THAT IS THE WAY DOWN AND THE WAY BACK. THE GROUND IS ONLY HALF OF IT"),
            Verdict::Nothing => {
                let speed = s.speed.unwrap_or(FIRST_SPEED) / site.speed();
                return self.push_log(if speed > 1.08 {
                    "RADAR: NOTHING AT THAT DEPTH. THE CURVE IS WIDER THAN THE ARCH, SO THE SPEED IS TOO HIGH"
                } else if speed < 0.92 {
                    "RADAR: NOTHING AT THAT DEPTH. THE CURVE IS NARROWER THAN THE ARCH, SO THE SPEED IS TOO LOW"
                } else {
                    "RADAR: NOTHING AT THAT DEPTH. THE SPEED IS GOOD. TAKE HALF THE TIME, AND MULTIPLY"
                });
            }
            Verdict::Stone => {
                let (_, deep) = site.stone().unwrap_or_default();
                let first = self.progress.soundings.stones.is_empty();
                if let Site::Soil(square) = site {
                    self.progress.soundings.stones.push(square);
                    self.progress.known.note(format!("stone {},{}", square[0], square[1]), depth_m);
                }
                self.push_log(&format!("RADAR: A STONE, {deep:.1} m DOWN, IN SOIL WHERE RADIO GOES {:.0} cm A NANOSECOND", site.speed()));
                let title = format!("{deep:.1} metres");
                if first {
                    Card::new("UNDER THE GROUND", &title, &[
                        "A stone, about as big as a kitchen table. Something hit the Moon a long way off, and this came down here, and the dust has been closing over it ever since.",
                        "The arch comes from Perdix, not from the stone. He hears it before he gets to it and after he has gone by, and it is nearest when he is right on top. How wide the arch opens gives the speed of radio in the soil, and that turns a time into a depth.",
                        "Nobody has ever known that it was there. You put a small cross on the map.",
                    ], "CARRY ON")
                } else {
                    Card::new("UNDER THE GROUND", &title, &["Another one. You put a small cross on the map."], "CARRY ON")
                }
            }
            Verdict::Layer => {
                self.progress.soundings.layer = true;
                self.progress.known.note("floor", depth_m);
                self.push_log("RADAR: AN OLD SURFACE, 3.6 m DOWN, UNDER THE WHOLE CRATER FLOOR");
                Card::new("UNDER THE GROUND", "An old floor", &[
                    "It draws no arch, because it is under every part of the line. It is a floor: this was the top once, with the sky on it.",
                    "The soil gets deeper by about a millimetre in a million years, as small things strike it and break it up. Three and a half metres is more than three billion years. The dust that settles on a boot is much quicker, but most of that has only hopped over from next door.",
                    "When that floor was the top, the only things alive on the Earth were too small to see.",
                ], "CARRY ON")
            }
            Verdict::Steps => {
                self.progress.soundings.steps = true;
                self.progress.known.note("stairs", depth_m);
                // Home, as the card says
                self.rover.target_m = [40.0, -40.0];
                self.push_log("RADAR: UNDER THE PLATE, TWO MORE LIKE IT, EACH 0.9 m LOWER THAN THE LAST");
                Card::new("UNDER THE PLATE", "One more step down", &[
                    "And then another. Each is five metres deep from front to back, and nine tenths of a metre below the one before. Nobody you know has legs like that.",
                    "The old floor of the crater stops on one side of them and goes on again on the other.",
                    "You had thought of the plate as a doorstep. It is, but it's the top one.",
                    "The line could be made longer. You look at that for a while, and then you call Perdix home. You don't look down somebody's stairs just because they left the door open.",
                ], "CARRY ON")
            }
        };
        self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
        self.card = Some(card);
    }

    /// F8 while it shows a line.
    pub(crate) fn draw_soundings(&mut self, ui: &mut egui::Ui) {
        let Some(line) = self.progress.soundings.line.clone() else {
            self.progress.soundings.open = false;
            return;
        };
        let (main, mut side) = split(ui, 330.0);
        let mut left = ui.new_child(egui::UiBuilder::new().max_rect(main));
        let [x, y] = line.site.middle_m();
        let class = self.academy.is_practising();
        let place = if class { String::new() } else { format!(" AT {x:.0}, {y:.0}") };
        left.label(mono(format!("WHAT CAME BACK FROM UNDER PERDIX, ALONG 24 m{place}"), 11.5, TEXT));
        let (rect, response) = left.allocate_exact_size(left.available_size(), egui::Sense::click_and_drag());
        let g = self.draw_echoes(&left.painter_at(rect), rect, &line, response.hover_pos());
        self.point_out(left.painter(), rect.expand(2.0), Spot::Echoes);
        let held = response.clicked() || response.dragged();
        if let Some(pos) = response.interact_pointer_pos().filter(|pos| held && line.finished() && g.r.contains(*pos)) {
            let along = (pos.x - g.r.left()) / g.r.width() * 2.0 * HALF_M - HALF_M;
            self.progress.soundings.top = Some([along, (pos.y - g.r.top()) / g.r.height() * DEEPEST_NS]);
        }

        egui::ScrollArea::vertical().auto_shrink(false).show(&mut side, |ui| {
            let (mut speed_at, mut depth_at) = (Rect::NOTHING, Rect::NOTHING);
            let s = &mut self.progress.soundings;
            if !class {
                ui.label(mono(format!("STONES MEASURED  {}", s.stones.len()), 11.0, AMBER));
            }
            for (found, text) in [(s.layer, "AN OLD FLOOR, 3.6 m DOWN"), (s.steps, "TWO MORE STEPS, 0.9 m EACH")] {
                if found {
                    ui.label(mono(text, 11.0, GREEN));
                }
            }
            ui.add_space(4.0);
            let mut again = false;
            let mut record = None;
            if !line.finished() {
                let text = if line.done_m.is_none() { "Perdix is on his way to where the line begins." } else { "He drives slowly and listens. Anything small and buried draws an arch, with its top where he passed right over it." };
                ui.label(prose(text, 14.0, TEXT));
            } else {
                ui.label(prose("Soil slows radio down, by how much nobody knows until it is measured. The slower it goes, the narrower the arch.", 14.0, TEXT));
                ui.add_space(4.0);
                ui.label(mono("1. CLICK ON THE TOP OF AN ARCH", 11.0, DIM));
                let top = s.top.map_or("NOT MARKED YET".into(), |[_, ns]| format!("THERE AND BACK IN {ns:.1} ns"));
                ui.label(mono(top, 11.0, BLUE));
                ui.add_space(4.0);
                ui.label(mono("2. BEND THE CURVE ONTO IT", 11.0, DIM));
                ui.spacing_mut().slider_width = 180.0;
                let mut speed = s.speed.unwrap_or(FIRST_SPEED);
                let bend = ui.add(egui::Slider::new(&mut speed, SPEEDS).suffix(" cm/ns").fixed_decimals(1));
                speed_at = bend.rect.expand(3.0);
                if bend.changed() {
                    s.speed = Some(speed);
                }
                ui.add_space(4.0);
                ui.label(mono("3. HOW DEEP IS IT?", 11.0, DIM));
                ui.label(prose("Half the time, multiplied by the speed. A hundred centimetres make a metre. A flat line has a depth too, at the same speed.", 14.0, TEXT));
                let mut depth = s.depth_m.unwrap_or(0.1);
                let set = ui.add(egui::Slider::new(&mut depth, 0.1..=6.0).suffix(" m").fixed_decimals(2));
                depth_at = set.rect.expand(3.0);
                if set.changed() {
                    s.depth_m = Some(depth);
                }
                if big_button(ui, "RECORD THIS DEPTH", s.depth_m.is_some() && !s.read(line.site)) {
                    record = Some(depth);
                }
                if s.read(line.site) {
                    ui.label(prose("Everything on this line is in the book. Drive somewhere else and run another.", 14.0, TEXT));
                }
                ui.add_space(8.0);
                again = !class && ui.button(mono("RUN A LINE WHERE PERDIX IS", 11.0, TEXT)).clicked();
            }
            self.point_out(ui.painter(), speed_at, Spot::Speed);
            self.point_out(ui.painter(), depth_at, Spot::Depth);
            if !class && ui.button(mono("BACK TO THE MAP", 11.0, TEXT)).clicked() {
                self.progress.soundings.open = false;
            }
            if let Some(depth) = record {
                self.execute_command(&format!("DEPTH {depth:.2}"));
            }
            if again {
                self.execute_command("ROVER LINE");
            }
        });
    }

    /// The echoes side by side, and the curve to lay on them.
    fn draw_echoes(&self, p: &egui::Painter, rect: Rect, line: &Line, pointer: Option<Pos2>) -> Graph {
        let g = Graph {
            r: Rect::from_min_max(rect.min + Vec2::new(46.0, 18.0), rect.max - Vec2::new(12.0, 42.0)),
            x: (0.0, 2.0 * HALF_M),
            y: (DEEPEST_NS, 0.0),
        };
        small(p, rect.left_top(), Align2::LEFT_TOP, "ns, THERE AND BACK", DIM);
        p.rect_filled(g.r, 0.0, WELL);
        let done = line.done_m.unwrap_or(0.0);
        let cell = Vec2::new(g.r.width() / COLS as f32, g.r.height() / ROWS as f32);
        for col in 0..COLS {
            let along = (col as f32 + 0.5) / COLS as f32 * 2.0 * HALF_M;
            if along > done {
                break;
            }
            for row in 0..ROWS {
                let ns = (row as f32 + 0.5) / ROWS as f32 * DEEPEST_NS;
                let noise = 0.5 * (scatter((col * ROWS + row) as u32 + (line.site.chance(3) * 1e6) as u32) - 0.5);
                let v = line.site.echo(along - HALF_M, ns) + noise;
                let at = g.r.min + Vec2::new(col as f32 * cell.x, row as f32 * cell.y);
                p.rect_filled(Rect::from_min_size(at, cell).expand(0.3).intersect(g.r), 0.0, heat(0.24 + 0.5 * v));
            }
        }
        g.rule_x(p, 4.0, 4);
        g.rule_y(p, 10.0);
        small(p, g.r.center_bottom() + Vec2::new(0.0, 22.0), Align2::CENTER_TOP, "METRES ALONG THE LINE", DIM);
        if !line.finished() {
            p.vline(g.at(done, 0.0).x, g.r.y_range(), Stroke::new(1.5, AMBER));
            return g;
        }
        if let Some([top_x, top_ns]) = self.progress.soundings.top {
            let speed = self.progress.soundings.speed.unwrap_or(FIRST_SPEED);
            let curve: Vec<Pos2> = (0..=COLS)
                .map(|k| (k as f32 / COLS as f32 * 2.0 * HALF_M, k))
                .map(|(along, _)| (along, top_ns.hypot(2.0 * (along - HALF_M - top_x) * 100.0 / speed)))
                .filter(|(_, ns)| *ns <= DEEPEST_NS)
                .map(|(along, ns)| g.at(along, ns))
                .collect();
            p.add(egui::Shape::line(curve, Stroke::new(1.8, AMBER)));
            p.circle_stroke(g.at(top_x + HALF_M, top_ns), 4.0, Stroke::new(1.2, AMBER));
        }
        if let Some(pos) = pointer.filter(|pos| g.r.contains(*pos)) {
            p.hline(g.r.x_range(), pos.y, Stroke::new(1.0, AMBER.gamma_multiply(0.5)));
            let ns = (pos.y - g.r.top()) / g.r.height() * DEEPEST_NS;
            p.text(Pos2::new(g.r.right() - 8.0, pos.y - 3.0), Align2::RIGHT_BOTTOM, format!("{ns:.1} ns"), FontId::monospace(11.0), AMBER);
        }
        g
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    impl Soundings {
        /// Marks the top of the arch and gives the curve its true speed, for a picture.
        pub fn fit(&mut self) {
            let Some(site) = self.line.as_ref().map(|l| l.site) else { return };
            let (x, deep) = site.stone().unwrap_or((STEPS[1].1, 2.0 * STEP_M));
            (self.top, self.speed) = (Some([x, site.echo_ns(deep)]), Some(site.speed()));
        }

        /// The depth of the stone under the line.
        pub fn answer(&self) -> f32 {
            self.line.as_ref().and_then(|l| l.site.stone()).map_or(STEP_M, |s| s.1)
        }
    }

    #[test]
    fn the_stones_for_the_academy_differ_and_fit_on_the_picture() {
        let stones = [0, 9].map(|n| Soundings::practise(n).practice_stone().unwrap());
        for (site, along, deep) in stones {
            assert!(along.abs() < 6.5 && site.echo_ns(deep) < 40.0);
            // The speed the curve starts at must be wrong enough to need moving
            assert!((FIRST_SPEED / site.speed() - 1.0).abs() > 0.15);
        }
        assert!((stones[0].2 / stones[1].2 - 1.0).abs() > 0.2 && (stones[0].1 - stones[1].1).abs() > 2.0);
        assert!((stones[0].0.speed() - stones[1].0.speed()).abs() > 1.0);
    }

    fn every_square() -> impl Iterator<Item = Site> {
        (-13..=13).flat_map(|x| (-13..=13).map(move |y| Site::Soil([x, y])))
    }

    #[test]
    fn every_arch_gives_its_own_speed_and_depth() {
        for site in every_square() {
            let (x, deep) = site.stone().unwrap();
            // What the eye does: the curve with the most echo under it, over all tops and speeds
            let mut best = (f32::MIN, 0.0, 0.0);
            for speed in (80..=260).step_by(5).map(|k| k as f32 / 10.0) {
                for ns in (0..=40).map(|k| site.echo_ns(deep) - 4.0 + k as f32 * 0.2) {
                    let sum: f32 = (-8..=8).map(|k| k as f32 * 0.5).map(|off| site.echo(x + off, ns.hypot(200.0 * off / speed))).sum();
                    if sum > best.0 {
                        best = (sum, speed, ns);
                    }
                }
            }
            let (_, speed, ns) = best;
            assert_eq!(site.judge(ns / 2.0 * speed / 100.0), Verdict::Stone, "{site:?}: {speed} cm/ns, {ns} ns");
        }
    }

    #[test]
    fn nothing_is_taken_for_something_else_or_runs_off_the_picture() {
        for site in every_square() {
            let (_, deep) = site.stone().unwrap();
            assert_eq!(site.judge(deep), Verdict::Stone);
            assert_eq!(site.judge(LAYER_M), Verdict::Layer);
            assert_eq!(site.judge(2.0 * deep), Verdict::Doubled);
            assert!(site.echo_ns(LAYER_M) < DEEPEST_NS - 5.0);
            assert!(SPEEDS.contains(&site.speed()));
        }
        assert_eq!(Site::Plate.judge(STEP_M), Verdict::Steps);
        assert_eq!(Site::Plate.judge(2.0 * STEP_M), Verdict::Steps);
        assert_eq!(Site::Plate.judge(3.0), Verdict::Nothing);
    }
}
