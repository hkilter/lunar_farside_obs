//! What I know: a page of the archive with everything the player has measured. Their own number, the
//! one in the books if there is one, and how it was got.
//!
//! The rest of the game only remembers that a thing was measured. The player's figures are kept here,
//! and games older than this page have none for what was found before it.

use crate::app::LunarTerminalApp;
use crate::bursts::BURSTS;
use crate::pulsars;
use crate::screens::ArchiveTab;
use crate::theme::*;
use crate::timing::ANOMALY;
use crate::transit::STARS;
use eframe::egui::{self, Rect};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    mine: BTreeMap<String, f32>,
    /// The part of the page that is open.
    #[serde(skip)]
    part: usize,
}

impl Known {
    pub fn note(&mut self, what: impl Into<String>, value: f32) {
        self.mine.insert(what.into(), value);
    }

    /// Only if it is smaller than what is there, for how near a guess came.
    pub fn note_least(&mut self, what: &str, value: f32) {
        let least = self.mine.get(what).map_or(value, |v| v.min(value));
        self.note(what, least);
    }

    pub fn get(&self, what: &str) -> Option<f32> {
        self.mine.get(what).copied()
    }
}

struct Row {
    what: String,
    yours: String,
    books: String,
    close: String,
}

/// Things measured in the same way.
struct Group {
    title: &'static str,
    how: &'static str,
    /// Where to go for it, while there is nothing here. Left out where that would give something away.
    todo: Option<&'static str>,
    rows: Vec<Row>,
}

const NOT_KEPT: &str = "NOT KEPT";
const NOBODY: &str = "NOBODY ELSE HAS";

/// A line with a number of the player's, and one from the books.
fn number(what: impl Into<String>, mine: Option<f32>, book: Option<f32>, places: usize, unit: &str) -> Row {
    let say = |v: f32| format!("{v:.places$} {unit}").trim_end().to_string();
    let close = match (mine, book) {
        (Some(m), Some(b)) if b != 0.0 => {
            let off = ((m / b - 1.0) * 100.0).abs();
            match off {
                _ if say(m) == say(b) => "SPOT ON".into(),
                _ if off < 0.05 => "UNDER 0.1% OUT".into(),
                _ => format!("{off:.1}% OUT"),
            }
        }
        _ => String::new(),
    };
    Row { what: what.into(), yours: mine.map_or(NOT_KEPT.into(), say), books: book.map_or(NOBODY.into(), say), close }
}

/// A line whose answer isn't a number.
fn words(what: impl Into<String>, yours: impl Into<String>) -> Row {
    Row { what: what.into(), yours: yours.into(), books: String::new(), close: String::new() }
}

impl LunarTerminalApp {
    /// KNOWN
    pub(crate) fn open_known(&mut self) {
        self.open_archive(ArchiveTab::Known);
    }

    fn known_parts(&self) -> Vec<(&'static str, Vec<Group>)> {
        let p = &self.progress;
        let mine = |what: String| p.known.get(&what);
        let only = |yes: bool, row: Row| if yes { vec![row] } else { Vec::new() };

        let beats = p.pulsars.iter().filter_map(|n| pulsars::find(n)).map(|s| number(s.name, mine(format!("beat {}", s.name)), Some(s.period_sec), 4, "s")).collect();
        let shapes = p.looks.shapes.iter().filter_map(|n| Some((n, crate::longlook::peaks_of(n)?)))
            .map(|(n, k)| words(n.as_str(), if k == 1 { "1 PEAK".into() } else { format!("{k} PEAKS") })).collect();
        let timed = p.timing.points.keys().filter(|n| p.timing.finished(n))
            .map(|n| words(if n == ANOMALY { "THE PATCH" } else { n.as_str() }, crate::timing::verdict(n).0.to_uppercase())).collect();

        let bursts = BURSTS.iter().filter(|b| p.bursts.has(b.name)).map(|b| number(b.name, mine(format!("gas {}", b.name)), Some(b.dm), 0, "")).collect();
        let shock = Row { books: p.known.get("shock took").map_or(String::new(), |h| format!("{h:.1} h, IT TOOK")), ..number("YOUR CLOSEST", p.known.get("shock"), p.known.get("shock took"), 1, "h") };
        let storms = p.jupiter.recorded.iter().map(|n| words(n.to_uppercase(), "CAME WHEN YOU SAID")).collect();
        let calls = only(p.echoes.done, words("SIX CALLS, 1928", "5 CAME BACK"));

        let widths = STARS.iter().filter(|s| p.planets.iter().any(|n| n == s.planet))
            .map(|s| number(s.planet, mine(format!("width {}", s.planet)), Some(s.planet_radius_earths), 2, "EARTHS")).collect();
        let fields = p.shields.measured.iter().map(|n| number(n.as_str(), mine(format!("field {n}")), None, 1, "GAUSS"))
            .chain(p.shields.silent.iter().map(|n| Row { books: NOBODY.into(), ..words(n.as_str(), "CAN'T TELL") })).collect();
        let heats = p.looks.warm.iter().map(|n| number(n.as_str(), mine(format!("heat {n}")), crate::longlook::day_c(n), 0, "C"))
            .chain(p.looks.cool.iter().map(|n| words(n.as_str(), "NO DIP"))).collect();

        let quake = p.known.get("quake").filter(|km| *km < 10.0);
        let quakes = quake.map(|km| words("YOUR CLOSEST", format!("{km:.1} km OUT"))).into_iter()
            .chain(only(p.creaks.found, words("WHAT TICKS AT SUNRISE", "ONLY THE HOUSE"))).collect();
        let core = only(p.core.found, number("THE CORE", p.known.get("core"), Some(330.0), 0, "km"));
        let stones = p.soundings.stones.iter().map(|[x, y]| number(format!("STONE AT {}, {}", x * 40, y * 40), mine(format!("stone {x},{y}")), None, 1, "m"));
        let under = stones.chain(only(p.soundings.layer, number("AN OLDER FLOOR", p.known.get("floor"), None, 1, "m")))
            .chain(only(p.soundings.steps, number("THE NEXT STEP DOWN", p.known.get("stairs"), None, 1, "m"))).collect();
        let air = only(p.air.total_k.is_some(), number("ALL OF IT", p.known.get("air"), None, 0, "THOUSAND"));

        let turns = only(p.stranger.land, number("THE LAND COMES ROUND", p.known.get("earth land"), Some(crate::stranger::LAND_HOURS), 2, "h")).into_iter()
            .chain(only(p.stranger.hours, number("SOMETHING KEEPS HOURS", p.known.get("earth hours"), Some(24.0), 2, "h")))
            .chain(only(p.stranger.gap, words("THE LONGEST SILENCE", "THE PACIFIC"))).collect();

        let group = |title, how, todo, rows| Group { title, how, todo, rows };
        let mut parts = vec![
            ("PULSARS", vec![
                group("THE BEAT", "You laid the signal on itself, turn upon turn, and changed the length of the turn until the beat stood still.", Some("Pick a star in the atlas, Shift+F1, and lock on to it."), beats),
                group("KEEPING TIME", "Six sessions against the station's clock. A straight line is a perfect clock, and any bend in it is news.", Some("Lock on to a star, set the clock right, and type TIME."), timed),
                group("THE SHAPE OF THE BEAT", "Whole nights of beats, laid on top of each other until the noise gave up.", Some("LISTEN ALL NIGHT, in the atlas, and then some sleep."), shapes),
                group("ALL OF THEM TOGETHER", "Your timed stars, compared in pairs. The space between here and there is being stretched, and all of them say so at once.", None, only(p.ripples.claimed, words("GRAVITATIONAL WAVES", "THERE"))),
            ]),
            ("RADIO SKY", vec![
                group("BURSTS: HOW MUCH GAS THEY CROSSED", "Low notes are held back by the gas on the way, so the sweep bends. You bent a curve until it was the same. The number is a count of electrons.", Some("On F1, at night. Type CAPTURE when something sweeps down the band."), bursts),
                group("STORMS FROM THE SUN: HOURS TO GET HERE", "The speed from a falling note, and the time from the speed.", Some("After chapter 2, by day. Wait for a flare, and type SHOCK."), only(p.shock.called > 0, shock)),
                group("STORMS ON JUPITER", "They come when one side of the planet and its moon Io are both in the right place. You said when that would be.", Some("Jupiter is in the atlas too."), storms),
                group("THE FIRST HYDROGEN", "You took the whole Galaxy away, and what was left had a dip in it, from before there were stars.", None, only(self.campaign.chapter_completed[1], words("A DIP IN THE HISS", "THERE"))),
                group("OLD ECHOES", "You put a ruler on somebody else's paper, a hundred years late.", None, calls),
            ]),
            ("PLANETS", vec![
                group("HOW WIDE", "A planet in front of its star hides a little of the light. How much says how big it is.", Some("F3. Wait for a few orbits, and lay the line on the dip."), widths),
                group("HOW STRONG A FIELD", "The highest note it sings, in MHz, divided by 2.8.", Some("LISTEN, on F3, to a planet you have measured."), fields),
                group("HOW HOT BY DAY", "When it goes behind its star, all that goes missing is its own warmth.", Some("WATCH IT ALL NIGHT, on F3, and then some sleep."), heats),
            ]),
            ("THE MOON", vec![
                group("QUAKES: WHERE", "Three vaults, three times, three circles, and one place that is on all of them.", Some("F2. Click on the map where the circles cross."), quakes),
                group("THE MIDDLE: FROM CENTRE TO EDGE", "Six deep quakes on top of each other, and behind the loud wave the same shape again, smaller, 225 seconds late.", Some("After chapter 2 there is a drawer on F2. DEEP opens it."), core),
                group("UNDER THE GROUND: HOW DEEP", "Half the time an echo takes, times the speed of radio in the soil.", Some("F8. Have Perdix run a line."), under),
                group("THE AIR: ATOMS IN A cm3", "Each gas by its weight, added up, without the kettle and the door. It is more towards sunrise.", Some("After chapter 3, by night, on F2. SNIFF."), air),
            ]),
        ];
        // Before it has shown there is no reason to mention it.
        if p.stranger.found() > 0 {
            parts.push(("THE EARTH", vec![group("HOW LONG IT TAKES TO TURN", "You cut the tape into turns of one length, and changed the length until something stood straight.", None, turns)]));
        }
        parts
    }

    pub(crate) fn draw_known(&mut self, ui: &mut egui::Ui, list: Rect, page: Rect) {
        let parts = self.known_parts();
        let mut l = ui.new_child(egui::UiBuilder::new().max_rect(list));
        self.draw_archive_switch(&mut l);
        l.label(mono("WHAT I KNOW", 11.0, AMBER));
        let open = self.progress.known.part.min(parts.len() - 1);
        for (i, (name, groups)) in parts.iter().enumerate() {
            let count: usize = groups.iter().map(|g| g.rows.len()).sum();
            let text = mono(format!("{name}  {count}"), 12.0, if count > 0 { TEXT } else { DIM });
            if l.selectable_label(open == i, text).clicked() {
                self.progress.known.part = i;
            }
        }
        l.add_space(6.0);
        l.label(prose("Your number, and the one in the books. Where the books have none, yours is the only one there is.", 14.0, TEXT));
        if parts.iter().flat_map(|(_, g)| g).flat_map(|g| &g.rows).any(|r| r.yours == NOT_KEPT) {
            l.add_space(4.0);
            l.label(prose("NOT KEPT: you measured it before this page was begun.", 13.0, DIM));
        }

        let mut r = reading_desk(ui, page);
        egui::ScrollArea::vertical().id_salt("known").auto_shrink(false).show(&mut r, |ui| {
            ui.set_max_width(ui.available_width().min(720.0));
            let (name, groups) = &parts[open];
            ui.label(prose(*name, 24.0, TEXT));
            for g in groups {
                if g.rows.is_empty() && g.todo.is_none() {
                    continue;
                }
                ui.add_space(12.0);
                ui.label(mono(g.title, 11.5, if g.rows.is_empty() { DIM } else { AMBER }));
                if let (true, Some(todo)) = (g.rows.is_empty(), g.todo) {
                    ui.label(prose(format!("Not yet. {todo}"), 14.0, DIM));
                    continue;
                }
                ui.label(prose(g.how, 14.5, TEXT));
                ui.add_space(3.0);
                let compared = g.rows.iter().any(|r| !r.books.is_empty());
                let w = ui.available_width();
                egui::Grid::new(g.title).striped(true).spacing([14.0, 5.0]).min_col_width(w * 0.18).show(ui, |ui| {
                    let heads: &[&str] = if compared { &["", "YOURS", "IN THE BOOKS", "HOW CLOSE"] } else { &["", "YOURS"] };
                    for h in heads {
                        ui.label(mono(*h, 10.0, DIM));
                    }
                    ui.end_row();
                    for r in &g.rows {
                        ui.label(mono(&r.what, 12.0, TEXT));
                        ui.label(mono(&r.yours, 12.0, if r.yours == NOT_KEPT { DIM } else { GREEN }));
                        if compared {
                            ui.label(mono(&r.books, 12.0, if r.books == NOBODY { DIM } else { TEXT }));
                            ui.label(mono(&r.close, 12.0, TEXT));
                        }
                        ui.end_row();
                    }
                });
            }
        });
    }
}

#[cfg(test)]
impl Known {
    pub fn open_part(&mut self, part: usize) {
        self.part = part;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Every line of the page.
    pub fn all_of_it(app: &LunarTerminalApp) -> Vec<String> {
        app.known_parts().into_iter().flat_map(|(_, g)| g).flat_map(|g| g.rows)
            .map(|r| [r.what, r.yours, r.books, r.close].join(" | ")).collect()
    }

    #[test]
    fn a_number_is_compared_only_when_there_are_two() {
        let show = |r: Row| format!("{} / {} / {}", r.yours, r.books, r.close);
        assert_eq!(show(number("a", Some(2.8), Some(2.74), 2, "EARTHS")), "2.80 EARTHS / 2.74 EARTHS / 2.2% OUT");
        assert_eq!(show(number("a", Some(375.0), Some(375.0), 0, "")), "375 / 375 / SPOT ON");
        assert_eq!(show(number("a", Some(1.1881), Some(1.1879), 4, "s")), "1.1881 s / 1.1879 s / UNDER 0.1% OUT");
        assert_eq!(show(number("a", Some(2.2), None, 1, "m")), "2.2 m / NOBODY ELSE HAS / ");
        assert_eq!(show(number("a", None, Some(330.0), 0, "km")), "NOT KEPT / 330 km / ");
    }
}
