//! The station's own records, in the archive: who is on the roster, what needs mending, what is in
//! the stores, and who has been through the airlock. Forms fill themselves in. Nobody announces it
//! when a line changes, but it is marked the next time the page is opened.

use crate::app::LunarTerminalApp;
use crate::ninth::Stage as Last;
use crate::pulsars::ATLAS;
use crate::screens::ArchiveTab;
use crate::seventh::{Stage as Late, KETTLE};
use crate::shelf::Bean;
use crate::sixth::Stage;
use crate::stranger::Home;
use crate::theme::*;
use crate::transit::STARS;
use eframe::egui::{self, Rect};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Letters a second.
const TYPED_PER_SEC: f32 = 260.0;
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Page {
    #[default]
    Roster,
    Upkeep,
    Stores,
    Airlock,
}

const PAGES: [(Page, &str, &str); 4] = [
    (Page::Roster, "ROSTER", "STATION ROSTER"),
    (Page::Upkeep, "UPKEEP", "UPKEEP"),
    (Page::Stores, "STORES", "STORES, YEARLY COUNT"),
    (Page::Airlock, "AIRLOCK", "AIRLOCK, CYCLES OF NOTE"),
];

/// What the player has read. Saved, so that a change is still a change in the next session.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Records {
    seen: BTreeMap<String, String>,
}

/// The page on the screen.
#[derive(Default)]
pub struct Desk {
    pub page: Page,
    /// Letters typed so far.
    typed: f32,
    /// Lines that weren't like this last time.
    changed: Vec<&'static str>,
    /// When it was last drawn, to tell when it is opened again.
    drawn_at: Option<f64>,
}

struct Row {
    id: &'static str,
    left: String,
    right: String,
    /// A reading, which changes all the time and means nothing by it.
    reading: bool,
}

impl Row {
    fn text(&self, changed: bool) -> String {
        format!("{} {:<29}{}", if changed { "*" } else { " " }, self.left, self.right)
    }
}

fn row(id: &'static str, left: &str, right: &str) -> Row {
    Row { id, left: left.into(), right: right.into(), reading: false }
}

fn reading(id: &'static str, left: &str, right: String) -> Row {
    Row { id, left: left.into(), right, reading: true }
}

fn rows(a: &LunarTerminalApp, page: Page) -> Vec<Row> {
    let p = &a.progress;
    let found = |id: &str| p.finds.iter().any(|f| f == id);
    let company = p.sixth.stage == Stage::Done;
    let morning = p.ninth.stage >= Last::Morning;
    // The records don't name Wren to somebody who hasn't found the name.
    let wren = found("tape");
    match page {
        Page::Roster => vec![
            row("kessler", "01 KESSLER, D.", "ENGINEERING   EARTH"),
            row("tamm", "02 TAMM, R.", "SCIENCE       EARTH"),
            row(
                "wren",
                if wren { "03 WREN, T." } else { "03 ---------" },
                if p.seventh.stage >= Late::Quiet {
                    "OPERATIONS    EARTH. NOBODY HAD ASKED"
                } else if wren {
                    "OPERATIONS    REASSIGNED"
                } else {
                    "OPERATIONS    LINE STRUCK OUT"
                },
            ),
            row(
                "oyelaran",
                "04 OYELARAN, M.",
                if a.campaign.chapter >= 4 { "OPERATIONS    EARTH. 9 REPORTS, READ" } else { "OPERATIONS    EARTH. 9 REPORTS, UNREAD" },
            ),
            row("you", "05 YOU", "OPERATIONS    ON DUTY"),
            row("six", "06 N/A", if morning { "N/A           PRESENT" } else { "" }),
            row(
                "perdix",
                "   PERDIX",
                if p.ninth.stage >= Last::Last { "EQUIPMENT     SWEEPS UNASKED" } else { "EQUIPMENT     GOOD" },
            ),
            row(
                "count",
                "PERSONS ON STATION",
                if morning {
                    "NOT A MATTER FOR THIS FORM"
                } else if company {
                    "1 BY THE AIR. 2 BY THE MUGS"
                } else {
                    "1"
                },
            ),
        ],
        Page::Upkeep => vec![
            row(
                "node2",
                "NODE 2",
                if a.inst.array_node_health[2] >= 95.0 { "MENDED BY PERDIX" } else { "REPORTED 9 TIMES. NO FAULT FOUND" },
            ),
            reading("radiators", "RADIATORS", format!("{:.0}% GOOD", a.facility.radiator_health_pct)),
            reading("optics", "OPTICS", format!("{:.0}% DUST", a.facility.optical_dust_pct)),
            row(
                "footings",
                "MAST FOOTINGS",
                if p.sixth.lifted {
                    "5 IN USE. THE SIXTH IS NOT OURS"
                } else if p.sixth.has_mast() {
                    "6 IN USE. PLAN NOT AMENDED"
                } else {
                    "5 ON THE PLAN. 6 INSPECTED"
                },
            ),
            row(
                "decoder",
                "DECODER DESK",
                if p.message.tape_solved { "SOUND. ORDERED BY: WREN, T." } else { "SOUND. ORDERED BY: NOBODY" },
            ),
            row(
                "tap",
                "GALLEY TAP",
                if p.message.ending.is_some() { "STOPPED BY ITSELF. WASHER NEVER CAME" } else { "DRIPS, EVERY 0.7 s. WASHER ON ORDER" },
            ),
            row(
                "kettle",
                "KETTLE",
                if p.seventh.off[KETTLE] {
                    "OFF AT THE WALL"
                } else if p.seventh.stage >= Late::Quiet {
                    "CLOCK 4 MIN SLOW. LOUDER THAN IT LOOKS"
                } else {
                    "CLOCK 4 MIN SLOW. NOT URGENT"
                },
            ),
            row(
                "storms",
                "MASTS, IN A PROTON STORM",
                &match (p.shock.best_h, p.storm.ridden) {
                    (Some(h), _) => format!("STOW THEM. FORECAST GOOD TO {:.1} HOURS", h.max(0.1)),
                    (_, true) => "STOW THEM. ADVICE NOT ALWAYS TAKEN".into(),
                    _ => "STOW THEM".into(),
                },
            ),
            row(
                "frame",
                "DOOR FRAME, GALLEY",
                &match p.bursts.caught.len() {
                    0 => "SOUND".into(),
                    1 => "1 PENCIL MARK. ONE FOR EACH BURST".into(),
                    n => format!("{n} PENCIL MARKS. ONE FOR EACH BURST"),
                },
            ),
            row(
                "under",
                "GROUND, UNDER STATION",
                &match (p.soundings.steps, p.soundings.stones.len()) {
                    (true, _) => "GOES DOWN FURTHER THAN THE PLAN".into(),
                    (_, 0) => "TAKEN AS READ".into(),
                    (_, 1) => "1 STONE MEASURED. LEFT IN PLACE".into(),
                    (_, n) => format!("{n} STONES MEASURED. LEFT IN PLACE"),
                },
            ),
            row("core", "MOON, CENTRE OF", if p.core.found { "330 KM. RUNS WARM. NO ACTION NEEDED" } else { "NOT INSPECTED" }),
            row(
                "air",
                "AIR, OUTSIDE",
                &match (p.air.second_cup, p.air.total_k) {
                    (true, _) => "THIN. SLIGHTLY DAMP. NOT A LEAK".into(),
                    (_, Some(k)) => format!("{k:.0},000 ATOMS TO THE cm3. DO NOT RELY ON"),
                    _ => "NONE TO SPEAK OF".into(),
                },
            ),
            row("hull", "HULL", if p.creaks.found { "TICKS AT SUNRISE. ONLY THE HOUSE" } else { "SAID TO TICK AT SUNRISE. NOT TRACED" }),
            row(
                "bunk",
                "BUNK",
                match (p.rest.nights, company) {
                    (0, _) => "MADE UP. NOT SLEPT IN",
                    (_, false) => "SLEPT IN. MADE UP AGAIN, MORE OR LESS",
                    (_, true) => "SLEPT IN. MADE UP AGAIN, VERY NEATLY",
                },
            ),
            row(
                "overnight",
                "INSTRUMENTS, AT NIGHT",
                &match p.looks.longest() {
                    0 => "IDLE. SWITCHES WARM ANYWAY".into(),
                    1 => "LEFT RUNNING ONCE. NOTED".into(),
                    n => format!("LEFT RUNNING. {n} NIGHTS ON ONE THING"),
                },
            ),
            row("plate", "FLOOR PLATE, DESK", if company { "WORN IN ONE PLACE. KNUCKLES" } else { "SOUND" }),
            row("summary", "SUMMARY", "ALL SYSTEMS WITHIN LIMITS"),
        ],
        Page::Stores => vec![
            row(
                "mugs",
                "MUGS, STATION",
                if morning {
                    "2 ISSUED. 3 COUNTED"
                } else if company || found("mug") {
                    "2 ISSUED. 2 COUNTED"
                } else {
                    "2 ISSUED. 1 COUNTED"
                },
            ),
            row(
                "tea",
                "TEA",
                if company { "GOING TWICE AS FAST AS IT SHOULD" } else { "ENOUGH FOR ONE" },
            ),
            row(
                "bean",
                "BEAN, DRIED",
                match a.bean() {
                    Bean::Soup => "1. MEANT FOR SOUP",
                    Bean::Soil => "0. SEE TIN, SHELF BY BUNK",
                    Bean::Up => "0. 1 PLANT. NO FORM FOR PLANTS",
                    Bean::Flower => "0. 1 PLANT, IN FLOWER. STILL NO FORM",
                    Bean::Pods => "5, FROM 1. PLEASE RECOUNT",
                },
            ),
            row(
                "mast",
                "MAST, SPARE",
                if p.sixth.lifted {
                    "1. BACK BEHIND THE DRILL BITS"
                } else if p.sixth.has_mast() {
                    "0. SEE FOOTINGS"
                } else {
                    "1, SCRAPPED. SIGNED FOR BY D.K."
                },
            ),
            row(
                "atlas",
                "ATLAS, DESK COPY",
                &match p.pulsars.len() {
                    0 => format!("{} STARS. NONE TICKED", ATLAS.len()),
                    n if n >= ATLAS.len() => "EVERY STAR TICKED. DO NOT REPLACE".into(),
                    n => format!("{} STARS. {n} TICKED, IN PENCIL", ATLAS.len()),
                },
            ),
            row(
                "worlds",
                "WORLDS, CARD INDEX",
                &match (p.planets.len(), p.shields.silent.len()) {
                    (0, _) => "NO WIDTHS FILLED IN".into(),
                    (n, 0) => format!("{n} OF {} WIDTHS FILLED IN", STARS.len()),
                    (n, k) => format!("{n} OF {} WIDTHS. {k} MARKED CAN'T TELL", STARS.len()),
                },
            ),
            row(
                "neighbour",
                "NEIGHBOURS, CARD INDEX",
                match p.stranger.answer {
                    None => "NO CARDS",
                    Some(Home::Yes) => "1 CARD. SOMEBODY HOME",
                    Some(Home::CantTell) => "1 CARD. CAN'T TELL IF HOME",
                    Some(Home::Knock) => "1 CARD. KNOCK AND SEE",
                },
            ),
            row(
                "lists",
                "NIGHT LISTS, TRAY",
                &match p.nightly.nights {
                    0 => "NONE HANDED IN".into(),
                    n => format!("{n} HANDED IN. TRAY EMPTY AGAIN"),
                },
            ),
            row("bolts", "BOLTS, LEFT-HAND DRAWER", "CUT BY HAND. NO ORDER ON FILE"),
            row(
                "spanner",
                "SPANNER, 14 MM",
                if found("spanner") { "1. FOUR REPORTS WITHDRAWN" } else { "0. FOUR REPORTS ATTACHED" },
            ),
            row(
                "chair",
                "CHAIR, FOLDING",
                if found("chair") && morning {
                    "1, OUT. MOVED. LEAVE IT WHERE IT IS"
                } else if found("chair") {
                    "1, OUT. LEAVE IT WHERE IT IS"
                } else {
                    "0. NOT SIGNED FOR"
                },
            ),
            reading(
                "water",
                "WATER, FROM AUX POWER",
                if p.apu.water_l < 0.1 { "NONE YET".into() } else { format!("{:.1} L. GOOD FOR TEA", p.apu.water_l) },
            ),
            row("shelf8", "SHELF 8", "FILTERS. 0.9 KG"),
            row(
                "shelf9",
                "SHELF 9",
                if p.echoes.done {
                    "1 BOX, 'WIRELESS'. KEEP"
                } else if p.echoes.taken {
                    "1 BOX, 'WIRELESS'. ON THE DESK"
                } else {
                    "EMPTY. 1.4 KG"
                },
            ),
            row("shelf10", "SHELF 10", "EMPTY. 0.0 KG"),
        ],
        Page::Airlock => vec![
            row(
                "nights",
                "NIGHTS, BEFORE FIRST LIGHT",
                if wren { "WREN, T. OUT, 6 H. RADIO OFF" } else { "1 OUT, 6 H. NAME REMOVED" },
            ),
            row("marit", "LANDER, LAST", "OYELARAN, M. OUT. YOU IN"),
            row(
                "next",
                "LANDER, NEXT",
                if morning {
                    "IN THE SPRING"
                } else if p.seventh.stage >= Late::Hum {
                    "HELD ON EARTH. REASON GIVEN: A VALVE"
                } else {
                    "NO DATE"
                },
            ),
            row("notice", "NOTICE ON OUTER DOOR", "PLEASE KNOCK"),
            row(
                "inner",
                "INNER DOOR, LAST OPENED",
                if morning { "FROM THE INSIDE. 1 IN, 0 SUITS" } else { "FROM THE LANDER. 1 IN, 1 SUIT" },
            ),
        ],
    }
}

impl LunarTerminalApp {
    fn changed_rows(&self, page: Page) -> Vec<&'static str> {
        let seen = &self.progress.records.seen;
        rows(self, page)
            .iter()
            .filter(|r| !r.reading && seen.get(r.id).is_some_and(|old| *old != r.text(false)))
            .map(|r| r.id)
            .collect()
    }

    /// Whether the archive should draw attention to the records.
    pub(crate) fn records_changed(&self) -> bool {
        self.box_is_waiting() || PAGES.iter().any(|(page, ..)| !self.changed_rows(*page).is_empty())
    }

    /// STATION, alone or with the name of a page.
    pub(crate) fn station_command(&mut self, page: Option<&str>) {
        if let Some(name) = page {
            match PAGES.iter().find(|(_, n, _)| n.eq_ignore_ascii_case(name)) {
                Some((page, ..)) => self.desk.page = *page,
                None => {
                    self.push_log("ERR: USE STATION ROSTER|UPKEEP|STORES|AIRLOCK");
                    return;
                }
            }
        }
        self.desk.drawn_at = None;
        self.open_archive(ArchiveTab::Station);
    }

    /// The page has just been put on the screen.
    fn open_page(&mut self) {
        let page = self.desk.page;
        self.watch_notes_page(page as usize);
        self.desk.changed = self.changed_rows(page);
        self.desk.typed = 0.0;
        for r in rows(self, page).into_iter().filter(|r| !r.reading) {
            self.progress.records.seen.insert(r.id.into(), r.text(false));
        }
    }

    pub(crate) fn draw_station(&mut self, ui: &mut egui::Ui, list: Rect, reader: Rect) {
        let now = ui.input(|i| i.time);
        if self.desk.drawn_at.map_or(true, |at| !(0.0..0.5).contains(&(now - at))) {
            self.open_page();
        }
        self.desk.drawn_at = Some(now);

        let mut l = ui.new_child(egui::UiBuilder::new().max_rect(list));
        self.draw_archive_switch(&mut l);
        l.label(mono("STATION RECORDS", 11.0, AMBER));
        for (page, name, _) in PAGES {
            let open = self.desk.page == page;
            let new = !open && (!self.changed_rows(page).is_empty() || (page == Page::Stores && self.box_is_waiting()));
            let text = mono(format!("{} {name}", if new { "●" } else { " " }), 12.0, if new { AMBER } else { TEXT });
            if l.selectable_label(open, text).clicked() && !open {
                self.desk.page = page;
                self.open_page();
            }
        }
        l.add_space(6.0);
        l.label(prose("The forms keep themselves up to date. A star marks a line that has changed since you last read it.", 14.0, TEXT));

        let lines = rows(self, self.desk.page);
        let title = PAGES.iter().find(|(p, ..)| *p == self.desk.page).map_or("", |(_, _, t)| t);
        let rule = "=".repeat(title.len());
        let mut out = vec![("DAEDALUS-01".to_string(), DIM), (title.into(), AMBER), (rule, DIM), (String::new(), DIM)];
        for r in &lines {
            let changed = self.desk.changed.contains(&r.id);
            out.push((r.text(changed), if changed { AMBER } else { TEXT }));
        }
        let total: usize = out.iter().map(|(t, _)| t.chars().count()).sum();
        if self.inst.crt_steady || ui.rect_contains_pointer(reader) && ui.input(|i| i.pointer.any_click()) {
            self.desk.typed = total as f32;
        }
        self.desk.typed = (self.desk.typed + ui.input(|i| i.stable_dt).min(0.1) * TYPED_PER_SEC).min(total as f32);
        let mut left = self.desk.typed as usize;
        let done = left >= total;

        let mut r = reading_desk(ui, reader);
        let mut take = false;
        if done && self.desk.page == Page::Stores && self.box_is_waiting() {
            // In sight however small the window is.
            egui::TopBottomPanel::bottom("shelf_9").frame(egui::Frame::none().inner_margin(4.0)).show_separator_line(false).show_inside(&mut r, |ui| {
                take = key(ui, "LOOK ON SHELF 9", Cap::Orange).clicked();
            });
        }
        egui::ScrollArea::vertical().id_salt("station").auto_shrink(false).show(&mut r, |ui| {
            for (text, color) in out {
                let n = text.chars().count();
                if left < n {
                    // Where the typing has got to
                    let part: String = text.chars().take(left).chain(['_']).collect();
                    ui.label(mono(part, 13.0, color));
                    ui.ctx().request_repaint();
                    return;
                }
                left -= n;
                ui.label(mono(if text.is_empty() { " ".into() } else { text }, 13.0, color));
                ui.add_space(3.0);
            }
        });
        if take {
            self.take_down_the_box();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The widest line that fits in the smallest window.
    const WIDEST: usize = 72;

    /// Every line on every page, for looking through.
    pub fn everything(a: &LunarTerminalApp) -> String {
        let mut out = String::new();
        let mut ids = Vec::new();
        for (page, ..) in PAGES {
            for r in rows(a, page) {
                let text = r.text(false);
                assert!(text.chars().count() <= WIDEST, "too wide: {text}");
                assert!(r.left.chars().count() < 29 || r.right.is_empty(), "runs together: {text}");
                assert!(!ids.contains(&r.id), "two lines called {}", r.id);
                ids.push(r.id);
                out += &(text + "\n");
            }
        }
        out
    }
}
