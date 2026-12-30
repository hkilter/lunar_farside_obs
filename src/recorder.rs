//! The paper chart recorder. PRINT puts the trace on the screen on a strip of paper; strips can be
//! pinned up in the archive and slid along each other.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::screens::ArchiveTab;
use crate::seventh::{lean_on, paint_rows};
use crate::theme::*;
use crate::types::InstrumentMode;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Strips kept, and strips pinned up at once.
pub const KEEP: usize = 8;
pub const PINS: usize = 3;
/// How much of the ground's movement a strip shows.
pub const GROUND_SEC: usize = 90;
const PER_SEC: usize = 10;

/// What a strip means to the story, if anything.
#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
pub enum Mark {
    #[default]
    Plain,
    /// The patch, folded with six masts by the player.
    Tonight,
    /// The patch, folded by Wren.
    Wren,
    /// A star on the map, folded at the number it has there.
    Line,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Strip {
    pub title: String,
    pub when: String,
    pub scale: String,
    /// Rules across the paper.
    pub rules: usize,
    /// The trace as two hex digits a sample, which keeps saves small.
    pub(crate) ink: String,
    pub pinned: bool,
    /// How far it has been slid sideways, as a share of its length.
    pub shift: f32,
    /// A folded beat: what slides off one end comes back at the other.
    pub wraps: bool,
    pub mark: Mark,
    /// How far it leans from top to bottom, in turns. Only for `Mark::Line`.
    pub lean: f32,
}

impl Strip {
    /// Draws `trace` to the full height of the paper.
    pub fn new(title: &str, scale: &str, rules: usize, trace: &[f32]) -> Self {
        let (lo, hi) = trace.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        let span = (hi - lo).max(1e-6);
        let ink = trace.iter().map(|v| format!("{:02x}", ((v - lo) / span * 255.0) as u8)).collect();
        Self { title: title.into(), scale: scale.into(), rules, ink, ..Default::default() }
    }

    /// The trace, 0 to 1.
    pub fn trace(&self) -> Vec<f32> {
        self.ink
            .as_bytes()
            .chunks_exact(2)
            .map(|c| std::str::from_utf8(c).ok().and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(0) as f32 / 255.0)
            .collect()
    }

    /// Where the tallest peak of a folded beat stands on the board, as a share of one turn.
    /// The strip shows two turns.
    pub fn tall_peak(&self) -> f32 {
        let trace = self.trace();
        let turn = (trace.len() / 2).max(1);
        let wide = (turn / 8).max(1);
        let sum = |from: usize| (0..wide).map(|k| trace.get((from + k) % turn).copied().unwrap_or(0.0)).sum::<f32>();
        let best = (0..turn).max_by(|&a, &b| sum(a).total_cmp(&sum(b))).unwrap_or(0);
        ((best as f32 + wide as f32 / 2.0) / turn as f32 + 2.0 * self.shift).rem_euclid(1.0)
    }

    pub(crate) fn paint(&self, p: &egui::Painter, paper: Rect, day: u32) {
        p.rect_filled(paper, 1.0, PAPER);
        // Rects, because lines on the tube are given a glow.
        let rule = Color32::from_rgb(226, 190, 168);
        for k in 0..=self.rules * 5 {
            let x = paper.left() + paper.width() * k as f32 / (self.rules * 5) as f32;
            let tall = k % 5 == 0;
            let (w, color) = if tall { (1.0, rule) } else { (0.5, rule.gamma_multiply(0.55)) };
            p.rect_filled(Rect::from_min_size(Pos2::new(x, paper.top()), Vec2::new(w, paper.height())), 0.0, color);
        }
        for k in 1..4 {
            let y = paper.top() + paper.height() * k as f32 / 4.0;
            p.rect_filled(Rect::from_min_size(Pos2::new(paper.left(), y), Vec2::new(paper.width(), 0.5)), 0.0, rule);
        }
        // The holes that feed it through
        let mut x = paper.left() + 8.0;
        while x < paper.right() - 4.0 {
            for y in [paper.top() + 5.0, paper.bottom() - 5.0] {
                p.rect_filled(Rect::from_center_size(Pos2::new(x, y), Vec2::splat(4.0)), 2.0, Color32::from_rgb(120, 114, 102));
            }
            x += 16.0;
        }
        let trace = self.trace();
        let n = trace.len();
        // Clear of the writing along the top
        let area = Rect::from_min_max(paper.min + Vec2::new(0.0, 27.0), paper.max - Vec2::new(0.0, 14.0));
        if self.mark == Mark::Line {
            paint_rows(p, area, self.tall_peak(), lean_on(self, day));
        } else if n > 1 {
            let slid = (self.shift * n as f32).round() as i64;
            let points: Vec<Pos2> = (0..n as i64)
                .filter_map(|i| {
                    let from = i - slid;
                    let k = if self.wraps { from.rem_euclid(n as i64) } else { from };
                    let v = *trace.get(usize::try_from(k).ok()?)?;
                    Some(Pos2::new(area.left() + i as f32 / (n - 1) as f32 * area.width(), area.bottom() - v * area.height()))
                })
                .collect();
            p.add(Shape::line(points, Stroke::new(1.3, PAPER_INK)));
        }
        p.text(paper.left_top() + Vec2::new(8.0, 11.0), Align2::LEFT_TOP, format!("{}  {}", self.title, self.when), FontId::monospace(10.0), PAPER_INK);
        p.text(paper.right_top() + Vec2::new(-8.0, 11.0), Align2::RIGHT_TOP, &self.scale, FontId::monospace(10.0), ENGRAVE_DIM);
    }
}

/// The last minute and a half of the ground, at the pace of the paper. Each point is the strongest
/// movement in a tenth of a second, so that a single tap is not lost.
#[derive(Default)]
pub struct GroundTape {
    points: VecDeque<f32>,
    strongest: f32,
    since_sec: f32,
}

impl GroundTape {
    pub fn push(&mut self, v: f32, dt: f32) {
        if v.abs() > self.strongest.abs() {
            self.strongest = v;
        }
        self.since_sec += dt;
        while self.since_sec >= 1.0 / PER_SEC as f32 {
            self.since_sec -= 1.0 / PER_SEC as f32;
            if self.points.len() >= GROUND_SEC * PER_SEC {
                self.points.pop_front();
            }
            self.points.push_back(std::mem::take(&mut self.strongest));
        }
    }

    fn trace(&self) -> Vec<f32> {
        let blank = GROUND_SEC * PER_SEC - self.points.len();
        std::iter::repeat(0.0).take(blank).chain(self.points.iter().copied()).collect()
    }
}

/// One turn of a folded beat, laid out twice as smoothly drawn paper.
pub fn two_turns(turn: &[f32]) -> Vec<f32> {
    let n = turn.len();
    (0..4 * n)
        .map(|i| (turn[(i / 2) % n] + turn[i.div_ceil(2) % n]) / 2.0)
        .collect()
}

impl LunarTerminalApp {
    /// What the screen is drawing, ready for paper. None where there is no trace.
    fn current_trace(&self) -> Option<Strip> {
        if let Some((name, scale, trace)) = self.look_trace() {
            return Some(Strip::new(&format!("{name}, OVERNIGHT"), scale, 5, &trace));
        }
        let strip = match self.inst.mode {
            InstrumentMode::VlfRadioArray if self.shows_earth_tape() => {
                Strip::new("THE EARTH, FOLDED", "ONE TURN", 6, &self.progress.stranger.profile())
            }
            InstrumentMode::VlfRadioArray | InstrumentMode::PulsarAtlas | InstrumentMode::Archive => {
                let turn: Vec<f32> = self.fold.normalized_profile().iter().map(|p| p[1] as f32).collect();
                let title = format!("FOLD {:.4} s", self.fold.fold_period_sec);
                Strip { wraps: true, ..Strip::new(&title, "TWO BEATS", 4, &two_turns(&turn)) }
            }
            InstrumentMode::Seismometer => {
                Strip::new("VAULT NORTH", "10 s A RULE", GROUND_SEC / 10, &self.ground_tape.trace())
            }
            InstrumentMode::TransitPhotometer => {
                // The folded orbit is a cloud of points; the paper gets their average.
                let mut sums = [(0.0_f64, 0u32); 120];
                for [x, y] in self.progress.hunt.folded() {
                    let bin = &mut sums[((x * 120.0) as usize).min(119)];
                    *bin = (bin.0 + y, bin.1 + 1);
                }
                let mut last = 1.0;
                let trace: Vec<f32> = sums
                    .iter()
                    .map(|(sum, n)| {
                        if *n > 0 {
                            last = (sum / *n as f64) as f32;
                        }
                        last
                    })
                    .collect();
                Strip::new(self.progress.hunt.target().name, "ONE ORBIT", 4, &trace)
            }
            InstrumentMode::PolarizationScope if self.progress.shields.on.is_some() => {
                Strip::new("POLAR, CIRCULAR", "0 TO 8 MHz", 8, &self.progress.shields.by_frequency())
            }
            InstrumentMode::PolarizationScope => {
                let trace: Vec<f32> = self.scope_trail.iter().map(|q| q[0]).collect();
                Strip::new("POLAR, STOKES Q", "LAST FEW SECONDS", 8, &trace)
            }
            InstrumentMode::Cosmology21Cm if !self.cosmo.residual_mk.is_empty() => {
                Strip::new("21-CM RESIDUAL", "THE WHOLE BAND", 8, &self.cosmo.residual_mk)
            }
            _ => return None,
        };
        Some(strip)
    }

    pub(crate) fn print_strip(&mut self) {
        let Some(mut strip) = self.current_trace() else {
            self.push_log("RECORDER: NOTHING ON THIS SCREEN DRAWS A LINE. TRY F1, F2, F3, F4, F7 OR THE ATLAS");
            return;
        };
        let s = self.clock_sec().rem_euclid(86_400.0) as i64;
        strip.when = format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
        let title = strip.title.clone();
        let tonight = strip.wraps && self.marks_tonight(&mut strip);
        let folded = strip.wraps;
        if folded {
            self.marks_line(&mut strip);
        }
        self.file_strip(strip);
        self.audio_bridge.trigger_cue(UiSoundCue::Printer);
        self.push_log(&format!("RECORDER: {title} IS ON PAPER. THE STRIPS ARE IN THE ARCHIVE"));
        self.notify("CHART RECORDER", &format!("{title}, filed in the archive"), BLUE);
        if tonight {
            self.strips_ready();
        }
        self.note_eclipse_on_paper();
        self.watch_notes_print();
        if folded {
            self.print_the_shadow();
        }
    }

    /// Adds a strip, throwing out the oldest that isn't pinned if there are too many.
    pub(crate) fn file_strip(&mut self, strip: Strip) {
        let strips = &mut self.progress.strips;
        if strip.pinned && strips.iter().filter(|s| s.pinned).count() >= PINS {
            if let Some(s) = strips.iter_mut().find(|s| s.pinned && s.mark == Mark::Plain) {
                s.pinned = false;
            }
        }
        if strips.len() >= KEEP {
            if let Some(k) = strips.iter().position(|s| !s.pinned && s.mark == Mark::Plain) {
                strips.remove(k);
            }
        }
        strips.push(strip);
        self.progress.printed = true;
    }

    /// The parts of the archive.
    pub(crate) fn draw_archive_switch(&mut self, ui: &mut egui::Ui) {
        let post = if self.progress.letters.unread() { AMBER } else { TEXT };
        let records = if self.records_changed() { AMBER } else { TEXT };
        ui.horizontal_wrapped(|ui| {
            for (tab, label, color) in [
                (ArchiveTab::Documents, "DOCUMENTS".to_string(), TEXT),
                (ArchiveTab::Strips, format!("CHART STRIPS {}", self.progress.strips.len()), TEXT),
                (ArchiveTab::Logbook, "LOGBOOK".into(), TEXT),
                (ArchiveTab::Letters, format!("LETTERS {}", self.progress.letters.count()), post),
                (ArchiveTab::Station, "STATION".into(), records),
                (ArchiveTab::Known, "WHAT I KNOW".into(), TEXT),
            ] {
                if ui.selectable_label(self.archive_tab == tab, mono(label, 11.0, color)).clicked() {
                    self.archive_tab = tab;
                }
            }
        });
    }

    pub(crate) fn draw_strips(&mut self, ui: &mut egui::Ui, list: Rect, board: Rect) {
        let mut l = ui.new_child(egui::UiBuilder::new().max_rect(list));
        self.draw_archive_switch(&mut l);
        egui::ScrollArea::vertical().id_salt("strips").auto_shrink(false).show(&mut l, |ui| {
            if self.progress.strips.is_empty() {
                ui.label(prose("No strips yet. PRINT, beside HINT, puts the trace on the screen on paper.", 14.0, TEXT));
            } else {
                ui.label(mono(format!("CLICK TO PIN UP, {PINS} AT MOST"), 10.0, DIM));
            }
            let pinned = self.progress.strips.iter().filter(|s| s.pinned).count();
            for s in self.progress.strips.iter_mut().rev() {
                let text = mono(format!("{} {}", s.title, s.when), 11.5, if s.mark == Mark::Plain { TEXT } else { AMBER });
                if ui.add_enabled(s.pinned || pinned < PINS, egui::SelectableLabel::new(s.pinned, text)).clicked() {
                    s.pinned = !s.pinned;
                }
            }
            self.draw_sixth_help(ui);
            self.draw_date(ui);
            self.draw_shadow_help(ui);
            self.draw_echoes_help(ui);
        });
        if self.progress.echoes.open {
            self.draw_calls(ui, board);
            return;
        }
        if self.progress.ninth.on_board() {
            self.draw_masts(ui, board);
            return;
        }

        let p = ui.painter_at(board);
        p.rect_filled(board, 0.0, WELL);
        p.rect_stroke(board, 0.0, Stroke::new(1.0, EDGE));
        corners(&p, board, 12.0, Stroke::new(1.0, AMBER));
        let inner = board.shrink(14.0);
        let height = ((inner.height() - 20.0) / PINS as f32 - 8.0).min(130.0);
        let mut held = false;
        let day = self.progress.seventh.day;
        for (row, (k, s)) in self.progress.strips.iter_mut().enumerate().filter(|(_, s)| s.pinned).enumerate() {
            let paper = Rect::from_min_size(inner.min + Vec2::new(0.0, row as f32 * (height + 8.0)), Vec2::new(inner.width(), height));
            let resp = ui.interact(paper, ui.id().with(("strip", k)), egui::Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if resp.dragged() {
                held = true;
                s.shift += resp.drag_delta().x / paper.width();
                s.shift = if s.wraps { s.shift.rem_euclid(1.0) } else { s.shift.clamp(-0.9, 0.9) };
            }
            s.paint(&p, paper, day);
        }
        // A straight edge laid across all of them
        if let Some(at) = ui.input(|i| i.pointer.hover_pos()).filter(|at| inner.contains(*at)) {
            p.rect_filled(Rect::from_min_max(Pos2::new(at.x, inner.top()), Pos2::new(at.x + 1.0, inner.bottom() - 18.0)), 0.0, ORANGE);
        }
        p.text(inner.left_bottom(), Align2::LEFT_BOTTOM, "DRAG A STRIP SIDEWAYS TO LINE IT UP WITH ANOTHER", FontId::monospace(10.0), DIM);
        if !held {
            self.compare_strips();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strip_keeps_its_trace_and_finds_its_peak() {
        let trace: Vec<f32> = (0..64).map(|k| if (20..28).contains(&k) { 1.0 } else { 0.1 }).collect();
        let mut s = Strip { wraps: true, ..Strip::new("T", "S", 4, &two_turns(&trace)) };
        assert_eq!(s.trace().len(), 256);
        assert!((s.tall_peak() - 24.0 / 64.0).abs() < 0.03, "{}", s.tall_peak());
        s.shift = 0.25;
        assert!((s.tall_peak() - 56.0 / 64.0).abs() < 0.03, "{}", s.tall_peak());
        let back: Strip = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.trace(), s.trace());
        // A damaged or empty strip is only an empty strip.
        let blank = Strip { ink: "zz5é".into(), ..Default::default() };
        blank.trace();
        Strip::default().tall_peak();
    }

    #[test]
    fn the_ground_tape_keeps_single_taps() {
        let mut tape = GroundTape::default();
        for n in 0..(60 * 100) {
            tape.push(if n == 60 * 50 { -0.7 } else { 0.01 }, 1.0 / 60.0);
        }
        let trace = tape.trace();
        assert_eq!(trace.len(), GROUND_SEC * PER_SEC);
        assert_eq!(trace.iter().filter(|v| **v < -0.6).count(), 1);
    }
}
