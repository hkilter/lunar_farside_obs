//! The operator's logbook. It writes a line whenever something happens, and the player can add
//! their own with LOG.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::bursts::BURSTS;
use crate::finds::FINDS;
use crate::message::Ending;
use crate::observatory::utc_parts;
use crate::screens::ArchiveTab;
use crate::sixth::Stage;
use crate::theme::*;
use crate::transit::STARS;
use crate::types::InstrumentMode;
use crate::weather::Phase;
use eframe::egui::{self, Rect, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;

pub const FILE: &str = "daedalus_logbook.txt";
/// A minute of play is an hour at the station, so this is ten hours of it.
const WATCH_SEC: f64 = 600.0;
const KEEP: usize = 600;
const LONGEST: usize = 240;
const EPIGRAPH: &str = "On the inside of the cover, in Marit's hand: 'Write it down. You won't believe it later.'";

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub watch: u32,
    /// Mission time.
    pub at: f64,
    pub text: String,
    /// Written by the player.
    pub mine: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Logbook {
    pub lines: Vec<Line>,
    /// How many times each thing had happened when it was last written down.
    noted: BTreeMap<String, u32>,
    started: bool,
    #[serde(skip)]
    since_sec: f32,
}

/// Something worth a line, and how often it has happened.
struct Fact {
    id: String,
    count: u32,
    text: String,
}

pub fn watch(played_sec: f64) -> u32 {
    (played_sec / WATCH_SEC) as u32 + 1
}

fn clock(at: f64) -> String {
    let s = at.rem_euclid(86_400.0) as i64;
    format!("{:02}:{:02}", s / 3600, s / 60 % 60)
}

/// The heading over a watch's lines.
fn heading_of(line: &Line) -> String {
    let (y, m, d, _) = utc_parts(line.at);
    format!("WATCH {}   {d:02}/{m:02}/{y}", line.watch)
}

impl LunarTerminalApp {
    fn facts(&self) -> Vec<Fact> {
        let p = &self.progress;
        let c = &self.campaign;
        let mut facts = Vec::new();
        let mut once = |id: &str, happened: bool, text: &str| facts.push(Fact { id: id.into(), count: happened as u32, text: text.into() });

        once("arrived", true, "Took over from Marit Oyelaran. The array hisses.");
        once("ch1", c.chapter_completed[0], "Locked on to the calibration star and told Earth so. The array works.");
        once("ch2", c.chapter_completed[1], "Found the dip in the 21-cm band. Hydrogen, from before there were stars.");
        once("dark", p.slept_through_night, "First hours of the night. It lasts two weeks.");
        let a = &self.truth.anomaly;
        once("found", self.anomaly.stage >= 1, &format!("Something at RA {:.1}, DEC {:.1} that is on no chart.", a.ra_deg, a.dec_deg));
        once("ticks", self.anomaly.stage >= 2, &format!("It ticks every {:.4} s. It isn't slowing down.", a.period_sec));
        once("node2", self.inst.array_node_health[2] >= 95.0, "Perdix mended Node 2.");
        once("ch4", c.chapter_completed[3], "The false frames are set aside. They were never an attack.");
        for (i, text) in [
            "First page: it counts in primes.",
            "Second page: my own station, from above.",
            "Third page: the hole in the noise, and somebody standing in it.",
        ]
        .iter()
        .enumerate()
        {
            once(&format!("page{i}"), p.message.read[i], text);
        }
        once("ending", p.message.ending.is_some(), match p.message.ending {
            Some(Ending::Answer) => "Sent them a picture.",
            Some(Ending::Listen) => "Filed it as an equipment fault, Node 2.",
            _ => "Told everyone, on the open channel.",
        });
        once("echo", p.message.echo_heard, "They answered, at the beat of my calibration star.");
        once("second", p.message.second.read, "Read the second letter. It is two pictures at once.");
        once("tape", p.message.tape_solved, "Folded Wren's tape at twenty-three.");
        once("hush", p.felt_the_hush, "The hiss went smooth for a while. Not logged as a fault.");
        once("quake", p.heard_earthquake, "Watched an earthquake go by on all three vaults.");
        once("rim", p.rim_seen, "The Earth's edge came over the rim, and its radio stations with it.");
        once("knocking", p.sixth.stage >= Stage::Knocking, "Something is knocking on all three vaults.");
        once("mast", p.sixth.has_mast(), "The spare mast fits the sixth footing. Six masts now.");
        once("company", p.sixth.stage == Stage::Done, "Laid my strip under Wren's. The echo is closer than it was.");
        use crate::seventh::Stage as Late;
        once("eleven", p.seventh.stage >= Late::Eleven, "Knocked, and it was eleven. It has always been thirteen.");
        once("date", p.seventh.stage >= Late::Dated, "They've said when. Twenty-three days.");
        once("reply-113", p.seventh.stage >= Late::Hum, "Ruza Tamm is holding the lander, and didn't ask why.");
        once("hum", p.seventh.stage >= Late::Quiet, "It was the kettle. Nothing on F5 now but sky.");
        use crate::ninth::Stage as Last;
        once("shadow", p.ninth.stage >= Last::Passed, "The calibration star went out, and came back. Something walked between us.");
        once("round", p.ninth.stage >= Last::Letter, "Six strips in order. It was round.");
        once("lifted", p.ninth.stage >= Last::Last, "Took the sixth mast off the plate. Perdix swept it.");
        once("opened", p.ninth.stage >= Last::Morning, "Company.");
        once("ruza", p.ninth.stage >= Last::Spring, "Told Ruza Tamm who it was.");
        once("creaks", p.creaks.found, "Traced the ticking at sunrise. It is only the house.");
        once("box", p.echoes.taken, "Shelf 9 was not empty. A box of Wren's, with his mother's paper in it.");
        once("calls", p.echoes.done, "Measured six calls from 1928. They never were an echo.");
        once("twist-paper", p.watch.polar_prints > 0, "Put the twist of a pulsar on paper.");
        once("rim-paper", p.watch.rim_prints > 0, "Put the Earth on paper. Thin bright lines, like a street at night.");
        once("core", p.core.found, "The Moon has a heart. 330 km, and still warm.");
        once("ninth_quake", !p.core.note.is_empty(), "A month went by, and the ninth came. Wrote on it, and put it back.");
        once("air", p.air.total_k.is_some(), "Counted the Moon's air, and left out my own.");
        once("secondcup", p.air.second_cup, "Water outside, about one mug of it. The kettle was cold.");
        once("stone", !p.soundings.stones.is_empty(), "Measured a stone nobody has seen, under the dust. Left it there.");
        once("old-floor", p.soundings.layer, "There is an older floor under this one, 3.6 m down.");
        once("stairs", p.soundings.steps, "Ran a line across the plate. It is only the top step.");
        once("earth-land", p.stranger.land, "The Earth's land comes round every 24 hours and 50 minutes, seen from here.");
        once("earth-gap", p.stranger.gap, "A quarter of the Earth is silent. That will be the Pacific.");
        once("earth-hours", p.stranger.hours, "Something on the Earth keeps hours, and goes by the Sun.");
        once("earth-report", p.stranger.answer.is_some(), "Filed a report on a neighbour.");
        once("tooth", p.letters.tooth_read(), "For the record: Pia has lost a tooth.");
        once("bean", p.rest.has_told("sprout"), "Something has come up in the tin. It's a bean.");
        once("slow-knock", p.rest.visits >= 2, "Somebody knocks at night, very slowly, so as not to wake me.");
        once("ridden", p.storm.ridden, "Held a lock through a proton storm. Not advised.");
        once("shock", p.shock.called > 0, "Heard a storm leave the Sun, and said when it would get here. It did.");
        once("ripples", p.ripples.claimed, "Eight stars, compared in pairs, all rippling together.");
        once("line", p.timing.finished(crate::timing::ANOMALY), "Timed the patch. The points lie on a ruler.");
        once("eclipse-paper", p.eclipse.recorded, "Put an eclipse on paper, from the side that can't see it.");

        let mut add = |id: &str, count: u32, text: String| facts.push(Fact { id: id.into(), count, text });
        for n in &p.pulsars {
            add(&format!("pulsar {n}"), 1, format!("Found pulsar {n}."));
        }
        for s in STARS.iter().filter(|s| p.planets.iter().any(|n| n == s.planet)) {
            add(&format!("planet {}", s.planet), 1, format!("Measured {} from its shadow.", s.planet));
        }
        for n in &p.shields.measured {
            add(&format!("field {n}"), 1, format!("{n} has a magnetic field. Something in there is moving."));
        }
        for n in &p.shields.silent {
            add(&format!("field {n}"), 1, format!("Listened to {n}, and couldn't tell."));
        }
        for n in &p.looks.shapes {
            add(&format!("shape {n}"), 1, format!("Counted the peaks of {n}. It has a face of its own."));
        }
        for n in &p.looks.warm {
            add(&format!("heat {n}"), 1, format!("Watched {n} go behind its star, and missed its warmth."));
        }
        for n in &p.looks.cool {
            add(&format!("heat {n}"), 1, format!("Watched {n} go behind its star, and nothing was missing."));
        }
        for f in FINDS.iter().filter(|f| p.finds.iter().any(|id| id == f.id)) {
            add(&format!("find {}", f.id), 1, format!("Perdix found something: {}.", f.name));
        }
        for n in &p.bursts.caught {
            add(&format!("burst {n}"), 1, format!("Caught a fast radio burst, {n}. {} of {}.", p.bursts.caught.len(), BURSTS.len()));
        }
        for n in &p.jupiter.recorded {
            add(&format!("jupiter {n}"), 1, format!("Jupiter stormed when I said it would. {n}."));
        }
        add("timed", p.timing.stars_finished() as u32, "Finished timing a pulsar. Six sessions.".into());

        // Written once it is over, when the damage is known.
        let storms = p.storm.count.saturating_sub((p.storm.phase != Phase::Clear) as u32);
        let up = self.inst.array_nodes_online.iter().filter(|b| **b).count();
        add("storm", storms, format!("Proton storm. {up} of 5 masts still up."));
        add("rest", p.rest.nights, "Slept. Eight hours, and the paper ran on without me.".into());
        add("eclipse", p.eclipse.seen, "The Moon was eclipsed. No relay, and the ground cracking.".into());
        add("tonight", p.nightly.nights, "Did everything on tonight's list.".into());
        add("answer", p.sixth.answers, "Knocked. It knocked back.".into());
        for (n, subject, reply) in p.letters.for_the_log() {
            add(&format!("letter {n}"), 1, format!("A letter from {subject}."));
            if let Some(reply) = reply {
                add(&format!("reply {n}"), 1, format!("Wrote back. '{reply}'"));
            }
        }
        facts
    }

    /// Which watch this is. Sleep always begins another.
    fn watch_now(&self) -> u32 {
        watch(self.progress.played_sec) + self.progress.rest.nights
    }

    fn write_line(&mut self, text: String, mine: bool) {
        let line = Line { watch: self.watch_now(), at: self.clock_sec(), text, mine };
        let lines = &mut self.progress.logbook.lines;
        if lines.len() >= KEEP {
            // The player's own words are the last thing to go.
            let oldest = lines.iter().position(|l| !l.mine).unwrap_or(0);
            lines.remove(oldest);
        }
        lines.push(line);
    }

    pub(crate) fn update_logbook(&mut self, dt: f32) {
        let book = &mut self.progress.logbook;
        book.since_sec += dt;
        if book.started && book.since_sec < 1.0 {
            return;
        }
        book.since_sec = 0.0;
        let begins_late = !std::mem::replace(&mut book.started, true) && self.progress.played_sec > 30.0;
        for f in self.facts() {
            let before = self.progress.logbook.noted.get(&f.id).copied().unwrap_or(0);
            if f.count > before {
                self.progress.logbook.noted.insert(f.id, f.count);
                if !begins_late {
                    self.write_line(f.text, false);
                }
            }
        }
        if begins_late {
            // A game from before there was a logbook
            let p = &self.progress;
            let text = format!(
                "The pages before this one are missing. By now: {:.0} minutes at the desk, {} pulsars, {} planets, {} things from the crater, {} bursts.",
                p.played_sec / 60.0, p.pulsars.len(), p.planets.len(), p.finds.len(), p.bursts.caught.len()
            );
            self.write_line(text, false);
        }
    }

    /// LOG, alone or with something to write down.
    pub(crate) fn log_command(&mut self, text: &str) {
        let text: String = text.trim().chars().take(LONGEST).collect();
        if text.is_empty() {
            self.open_archive(ArchiveTab::Logbook);
            return;
        }
        self.write_line(text, true);
        self.push_log("LOGBOOK: WRITTEN DOWN");
    }

    fn logbook_text(&self) -> String {
        let mut out = format!("DAEDALUS-01, OPERATOR'S LOGBOOK\n\n{EPIGRAPH}\n");
        let mut last = None;
        for l in &self.progress.logbook.lines {
            if last.replace(l.watch) != Some(l.watch) {
                out += &format!("\n{}\n", heading_of(l));
            }
            out += &format!("  {}  {}{}\n", clock(l.at), if l.mine { "* " } else { "" }, l.text);
        }
        out + "\nLines marked * are the operator's own.\n"
    }

    pub(crate) fn export_logbook(&mut self, path: &str) {
        match fs::write(path, self.logbook_text()) {
            Ok(_) => {
                self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
                self.push_log(&format!("LOGBOOK: COPIED OUT TO '{path}'"));
            }
            Err(e) => self.push_log(&format!("ERR: THE LOGBOOK COULD NOT BE WRITTEN ({e})")),
        }
    }

    pub(crate) fn open_archive(&mut self, tab: ArchiveTab) {
        self.archive_tab = tab;
        self.switch_mode(InstrumentMode::Archive);
    }

    pub(crate) fn draw_logbook(&mut self, ui: &mut egui::Ui, list: Rect, page: Rect) {
        let mut l = ui.new_child(egui::UiBuilder::new().max_rect(list));
        self.draw_archive_switch(&mut l);
        l.label(mono(format!("LOGBOOK, WATCH {}", self.watch_now()), 11.0, AMBER));
        l.label(prose("It keeps itself. Anything you want to add goes in with LOG, and stays in your own words.", 14.0, TEXT));
        l.add_space(6.0);
        if l.button("WRITE A LINE").clicked() {
            self.cmd_input = "LOG ".into();
            self.focus_cmd = true;
        }
        if l.button("COPY IT OUT TO A FILE").clicked() {
            self.execute_command("EXPORT LOGBOOK");
        }

        let mut r = reading_desk(ui, page);
        egui::ScrollArea::vertical().id_salt("logbook").auto_shrink(false).stick_to_bottom(true).show(&mut r, |ui| {
            ui.set_max_width(ui.available_width().min(680.0));
            ui.label(prose(EPIGRAPH, 14.0, DIM));
            let mut last = None;
            for line in &self.progress.logbook.lines {
                if last.replace(line.watch) != Some(line.watch) {
                    ui.add_space(10.0);
                    ui.label(mono(heading_of(line), 11.0, AMBER));
                }
                ui.horizontal_top(|ui| {
                    ui.add_sized(Vec2::new(44.0, 18.0), egui::Label::new(mono(clock(line.at), 11.0, DIM)));
                    ui.add(egui::Label::new(prose(&line.text, 15.5, if line.mine { AMBER } else { TEXT })).wrap());
                });
            }
        });
    }
}
