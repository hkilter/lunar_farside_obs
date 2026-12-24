//! The box on shelf 9: six calls from a radio station in 1928, on paper, and what came back after
//! each. Echoes that come seconds late were really reported then; this evening of them is invented.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::recorder::Strip;
use crate::screens::ArchiveTab;
use crate::story::Card;
use crate::theme::*;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};
use serde::{Deserialize, Serialize};

pub const CALLS: usize = 6;
/// Seconds from each call to its echo. Nothing came back after the last.
const DELAYS: [Option<f32>; CALLS] = [Some(3.0), Some(5.0), Some(7.0), Some(11.0), Some(13.0), None];
/// Single crackles of static, in seconds after each call. An echo has the three dots of the call.
const CRACKLES: [&[f32]; CALLS] = [&[8.4, 14.1], &[2.2, 11.6], &[3.9, 16.3], &[4.6, 7.1], &[6.2, 17.8], &[3.1, 9.7, 15.2]];
/// Paper before the call, and after it.
const LEAD_SEC: f32 = 1.0;
const AFTER_SEC: f32 = 20.0;
const PER_SEC: f32 = 20.0;
const DOT_EVERY_SEC: f32 = 0.35;
const DOT_SEC: f32 = 0.15;
/// How far before and behind the first dot of an echo the line may be put.
const EARLY_SEC: f32 = 0.4;
const LATE_SEC: f32 = 0.9;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Echoes {
    /// The log has said that the shelf is heavier than it should be.
    told: bool,
    /// The box is down from its shelf.
    pub taken: bool,
    /// Which calls have been measured.
    pub measured: [bool; CALLS],
    pub done: bool,
    /// The paper is on the board in the archive.
    #[serde(skip)]
    pub open: bool,
    /// Where the player has put the line on each call, in seconds after it.
    #[serde(skip)]
    lines: [Option<f32>; CALLS],
}

fn in_dots(t: f32) -> bool {
    (0.0..3.0 * DOT_EVERY_SEC).contains(&t) && t % DOT_EVERY_SEC < DOT_SEC
}

fn call_strip(n: usize) -> Strip {
    let trace: Vec<f32> = (0..=((LEAD_SEC + AFTER_SEC) * PER_SEC) as u32)
        .map(|k| {
            // The middle of a sample, so that rounding can't drop a dot.
            let t = (k as f32 + 0.5) / PER_SEC - LEAD_SEC;
            let hiss = 0.18 * scatter(k * 13 + n as u32 * 6007);
            if in_dots(t) {
                1.0
            } else if DELAYS[n].is_some_and(|d| in_dots(t - d)) {
                0.5 + hiss
            } else if CRACKLES[n].iter().any(|c| (0.0..1.0 / PER_SEC).contains(&(t - c))) {
                0.62
            } else {
                hiss
            }
        })
        .collect();
    Strip::new(&format!("CALL {}", n + 1), "", (LEAD_SEC + AFTER_SEC) as usize, &trace)
}

fn box_card() -> Card {
    Card::new(
        "SHELF 9",
        "A box marked WIRELESS",
        &[
            "The stores list has said for years that shelf 9 is empty, and that it weighs 1.4 kilos. Nobody has ever queried it.",
            "It's a cardboard box, with T.W. on the lid. In it are a drum of paper and a note. 'My mother had a wireless in the scullery. In the winter of 1928 a Dutch station was sending three dots at a time, to test its aerial, and some nights the dots came back. She ran the receiver into my grandfather's weather recorder, so that she'd be believed.'",
            "'They told her it was an echo. But an echo has one distance. Measure these. T.W.'",
        ],
        "UNROLL IT",
    )
}

fn easier_card() -> Card {
    Card::new(
        "SIX CALLS",
        "One easier",
        &[
            "Three, five, seven, eleven, thirteen. The same station, the same aerial, the same evening. An echo can't do that. Something had kept each call back for as long as it wanted to, and then handed it over.",
            "After the sixth there is nothing, to the end of the paper. You know by now what that is. The wait was the part meant for her. But she had only a receiver, and nothing to knock with.",
            "You look at the numbers for some time. On your own vaults it stopped at eleven, and waited for thirteen. It had had nearly a century to think about why nobody answered. It had made it one easier.",
            "On the inside of the lid she has copied out what the station wrote back to her. It is one word long. 'Atmospheric.'",
        ],
        "PUT IT BACK ON THE SHELF",
    )
}

impl LunarTerminalApp {
    /// There is something on shelf 9, for somebody who knows what a wait is for.
    pub(crate) fn box_is_waiting(&self) -> bool {
        self.progress.sixth.stage == crate::sixth::Stage::Done && !self.progress.echoes.taken
    }

    pub(crate) fn update_echoes(&mut self) {
        let free = self.card.is_none() && self.progress.late_chapter().is_none();
        if self.box_is_waiting() && !self.progress.echoes.told && free {
            self.progress.echoes.told = true;
            self.push_log("STORES: YEARLY COUNT. SHELF 9 IS EMPTY, AND WEIGHS 1.4 KG. TYPE 'STATION STORES'");
        }
    }

    pub(crate) fn echoes_hint(&self) -> Option<String> {
        let e = &self.progress.echoes;
        if self.box_is_waiting() {
            return Some("TYPE 'STATION STORES'. AN EMPTY SHELF OUGHT NOT TO WEIGH ANYTHING".into());
        }
        (e.taken && !e.done).then(|| {
            "ARCHIVE, CHART STRIPS, 'SIX CALLS, 1928': ON EACH CALL, CLICK WHERE THE THREE DOTS COME BACK. IF THEY NEVER DO, SAY SO".into()
        })
    }

    pub(crate) fn take_down_the_box(&mut self) {
        if !self.box_is_waiting() {
            return;
        }
        self.progress.echoes.taken = true;
        self.progress.echoes.open = true;
        self.archive_tab = ArchiveTab::Strips;
        self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
        self.push_log("STORES: ONE CARDBOARD BOX, NOT ON THE LIST. THE PAPER IS ON THE BOARD, UNDER CHART STRIPS");
        self.card = Some(box_card());
        self.autosave();
    }

    /// Under the list of strips.
    pub(crate) fn draw_echoes_help(&mut self, ui: &mut egui::Ui) {
        let e = &mut self.progress.echoes;
        if !e.taken {
            return;
        }
        ui.add_space(8.0);
        if ui.selectable_label(e.open, mono("SIX CALLS, 1928", 11.5, AMBER)).clicked() {
            e.open = !e.open;
        }
        if e.open && !e.done {
            ui.label(prose("The station sent three dots, six times. Click on each strip where the same three dots come back, fainter. One crackle by itself is only weather.\n\nIf nothing came back, press NOTHING.", 14.0, TEXT));
        }
    }

    pub(crate) fn draw_calls(&mut self, ui: &mut egui::Ui, board: Rect) {
        let p = ui.painter_at(board);
        p.rect_filled(board, 0.0, WELL);
        p.rect_stroke(board, 0.0, Stroke::new(1.0, EDGE));
        corners(&p, board, 12.0, Stroke::new(1.0, AMBER));
        let inner = board.shrink(14.0);
        let sheets = inner.shrink2(Vec2::new(0.0, 18.0));
        let step = sheets.height() / CALLS as f32;
        p.text(inner.left_bottom(), Align2::LEFT_BOTTOM, "SECONDS AFTER THE CALL. ONE FINE RULE IS ONE SECOND", FontId::monospace(10.0), DIM);
        let mut said = None;
        for n in 0..CALLS {
            let row = Rect::from_min_size(sheets.min + Vec2::new(0.0, n as f32 * step), Vec2::new(sheets.width(), step - 5.0));
            let paper = Rect::from_min_max(row.min, row.max - Vec2::new(86.0, 0.0));
            let area = paint_call(&p, paper, n);
            let x_at = |sec: f32| area.left() + (LEAD_SEC + sec) / (LEAD_SEC + AFTER_SEC) * area.width();
            if n == 0 {
                for sec in [0.0, 5.0, 10.0, 15.0, 20.0] {
                    p.text(Pos2::new(x_at(sec), inner.top()), Align2::CENTER_TOP, format!("{sec:.0} s"), FontId::monospace(10.0), DIM);
                }
            }
            let e = &mut self.progress.echoes;
            let (line, verdict) = match (e.measured[n], DELAYS[n], e.lines[n]) {
                (true, Some(d), _) => (Some(d), format!("{d:.0} s")),
                (true, None, _) => (None, "NOTHING".into()),
                (false, _, Some(at)) => (Some(at), format!("{at:.1} s ?")),
                _ => (None, String::new()),
            };
            if let Some(sec) = line {
                p.rect_filled(Rect::from_center_size(Pos2::new(x_at(sec), paper.center().y), Vec2::new(2.0, paper.height())), 0.0, ORANGE);
            }
            let side = Pos2::new(paper.right() + 12.0, row.center().y);
            if e.measured[n] {
                p.text(side, Align2::LEFT_CENTER, verdict, FontId::monospace(13.0), AMBER);
                continue;
            }
            p.text(side - Vec2::new(0.0, 22.0), Align2::LEFT_CENTER, verdict, FontId::monospace(11.0), DIM);
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(side - Vec2::new(4.0, 10.0), Vec2::new(80.0, 28.0))));
            if key(&mut c, "NOTHING", Cap::Dark).clicked() {
                said = Some((n, None));
            }
            let resp = ui.interact(area, ui.id().with(("call", n)), egui::Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            let at = resp.interact_pointer_pos().map(|at| ((at.x - area.left()) / area.width() * (LEAD_SEC + AFTER_SEC) - LEAD_SEC).clamp(0.0, AFTER_SEC));
            if let Some(sec) = at {
                self.progress.echoes.lines[n] = Some(sec);
                // Sliding past the place is not an answer; letting go there is.
                if resp.clicked() || resp.drag_stopped() {
                    said = Some((n, Some(sec)));
                }
            }
        }
        if let Some((n, sec)) = said {
            self.measure_call(n, sec);
        }
    }

    /// The player says that call `n` came back after `sec`, or that it never did.
    fn measure_call(&mut self, n: usize, sec: Option<f32>) {
        let right = match (DELAYS[n], sec) {
            (Some(d), Some(s)) => (-EARLY_SEC..LATE_SEC).contains(&(s - d)),
            (None, None) => true,
            _ => false,
        };
        let call = n + 1;
        if !right {
            self.audio_bridge.trigger_cue(UiSoundCue::Keystroke);
            self.push_log(&match sec {
                Some(_) => format!("RECORDER: CALL {call}: THAT ISN'T THE THREE DOTS"),
                None => format!("RECORDER: CALL {call}: SOMETHING DID COME BACK. LOOK FOR THREE DOTS, FAINTER THAN THE FIRST"),
            });
            return;
        }
        self.progress.echoes.measured[n] = true;
        self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
        self.push_log(&match DELAYS[n] {
            Some(d) => format!("RECORDER: CALL {call} CAME BACK AFTER {d:.0} s"),
            None => format!("RECORDER: CALL {call}. NOTHING CAME BACK"),
        });
        if self.progress.echoes.measured == [true; CALLS] {
            self.progress.echoes.done = true;
            self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
            self.card = Some(easier_card());
            self.autosave();
        }
    }
}

/// One call on its paper. Returns where the trace is.
fn paint_call(p: &egui::Painter, paper: Rect, n: usize) -> Rect {
    let strip = call_strip(n);
    // Older than anything else on the board
    p.rect_filled(paper, 1.0, Color32::from_rgb(228, 214, 184));
    p.text(paper.left_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, &strip.title, FontId::monospace(12.0), PAPER_INK);
    let area = Rect::from_min_max(paper.min + Vec2::new(78.0, 6.0), paper.max - Vec2::new(8.0, 6.0));
    for k in 0..=strip.rules {
        let x = area.left() + area.width() * k as f32 / strip.rules as f32;
        let wide = if (k + 4) % 5 == 0 { 1.5 } else { 0.5 };
        p.rect_filled(Rect::from_min_size(Pos2::new(x, paper.top()), Vec2::new(wide, paper.height())), 0.0, Color32::from_rgb(196, 160, 128));
    }
    let trace = strip.trace();
    let last = (trace.len() - 1) as f32;
    let points = trace.iter().enumerate().map(|(k, v)| Pos2::new(area.left() + k as f32 / last * area.width(), area.bottom() - v * area.height())).collect();
    p.add(Shape::line(points, Stroke::new(1.2, PAPER_INK)));
    area
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Seconds after the call at which three dots begin, other than the call's own.
    fn three_dots(n: usize) -> Vec<f32> {
        let trace = call_strip(n).trace();
        let starts: Vec<f32> = (1..trace.len())
            .filter(|&k| trace[k] > 0.4 && trace[k - 1] <= 0.4)
            .map(|k| k as f32 / PER_SEC - LEAD_SEC)
            .collect();
        starts
            .windows(3)
            .filter(|w| w[0] > 0.5 && w[2] - w[0] < 3.0 * DOT_EVERY_SEC)
            .map(|w| w[0])
            .collect()
    }

    #[test]
    fn the_paper_shows_each_echo_once_and_none_after_the_last_call() {
        for (n, d) in DELAYS.iter().enumerate() {
            let seen = three_dots(n);
            assert_eq!(seen.len(), d.is_some() as usize, "call {}: {seen:?}", n + 1);
            if let Some(d) = d {
                assert!((seen[0] - d).abs() < 0.11, "call {}: {} not {d}", n + 1, seen[0]);
                // As late as the echoes that were reported at the time
                assert!((3.0..=15.0).contains(d));
            }
            // No crackle may be taken for the answer.
            assert!(CRACKLES[n].iter().all(|c| d.map_or(true, |d| (c - d).abs() > 1.5)));
        }
    }
}
