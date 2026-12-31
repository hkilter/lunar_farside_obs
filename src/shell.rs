//! Everything around the instrument: readings, tabs, objectives, console, cards and notices.

use crate::app::LunarTerminalApp;
use crate::commands::COMMANDS;
use crate::deck::DECK_W;
use crate::instruments::{RFI_LIMIT, TROUGH_SIGMA};
use crate::observatory::{daedalus_sun_report, utc_parts};
use crate::pulsars::ATLAS;
use crate::bursts::BURSTS;
use crate::finds::FINDS;
use crate::weather::{leak_in_sec, Phase};
use crate::story::{chapter_name, hush};
use crate::theme::*;
use crate::transit::STARS;
use crate::types::InstrumentMode;
use eframe::egui::{self, Align, Align2, Color32, Key, Layout, Pos2, Rect, Stroke, Vec2};

/// The keys in their groups, and how many are in each.
const TAB_GROUPS: [(&str, usize); 3] = [("RECEIVERS", 7), ("STATION", 4), ("LIBRARY", 4)];

pub const TABS: [(InstrumentMode, &str, &str, &str); 15] = [
    (InstrumentMode::VlfRadioArray, "F1", "RADIO", "The sky's radio spectrum, and the pulse folded out of it"),
    (InstrumentMode::Seismometer, "F2", "SEISMIC", "Three buried vaults: local rattles and real earthquakes"),
    (InstrumentMode::TransitPhotometer, "F3", "PLANETS", "Measure planets by their shadows"),
    (InstrumentMode::PolarizationScope, "F4", "POLAR", "The twist of incoming radio waves"),
    (InstrumentMode::BlindSearchMatrix, "F5", "SEARCH", "Look for a beat without knowing its period"),
    (InstrumentMode::InterferometerUv, "F6", "IMAGE", "Combine the five masts into a picture"),
    (InstrumentMode::Cosmology21Cm, "F7", "21-CM", "Hydrogen from before the first stars"),
    (InstrumentMode::RoverTelemetry, "F8", "ROVER", "Perdix: repairs and cleaning"),
    (InstrumentMode::FrameInspector, "F9", "FRAMES", "Check the station's data for forgeries"),
    (InstrumentMode::AstrometryClock, "F10", "CLOCK", "Star tracker and atomic clock"),
    (InstrumentMode::CommsUplink, "F11", "COMMS", "Orders from Earth"),
    (InstrumentMode::LiveSky, "F12", "LIVE", "The real Sun, Moon, Earth and deep space, now"),
    (InstrumentMode::PulsarAtlas, "SH F1", "ATLAS", "Find and listen to real pulsars"),
    (InstrumentMode::Decoder, "SH F2", "DECODER", "Fold the hidden message into pictures"),
    (InstrumentMode::Archive, "SH F3", "ARCHIVE", "Logs, letters and commendations"),
];

pub struct Notice {
    title: String,
    text: String,
    color: Color32,
    age: f32,
}

const NOTICE_SEC: f32 = 6.0;

/// The least room the instrument screens need between the control deck and the terminal.
const MIDDLE_MIN_W: f32 = 980.0;
/// From this width on, the terminal has its own column on the right.
const THREE_COLUMNS_W: f32 = 1680.0;
/// How wide each side column is to begin with, if the window allows.
const SIDE_W: f32 = 480.0;

/// Whether the window is wide enough for three columns, and for more air around everything.
pub(crate) fn is_wide(ctx: &egui::Context) -> bool {
    ctx.screen_rect().width() >= THREE_COLUMNS_W
}

impl LunarTerminalApp {
    pub fn notify(&mut self, title: &str, text: &str, color: Color32) {
        self.notices.push(Notice { title: title.into(), text: text.into(), color, age: 0.0 });
    }

    /// What the player has to do now, and which parts are done.
    pub fn objectives(&self) -> Vec<(String, bool)> {
        let replied = |i: usize| self.comms.directives[i].replied;
        let item = |t: &str, done| (t.to_string(), done);
        if let Some((_, steps)) = self.academy.plan() {
            return steps;
        }
        if self.progress.sixth.running() {
            return self.sixth_objectives();
        }
        if self.progress.seventh.chapter().is_some() {
            return self.seventh_objectives();
        }
        if self.progress.ninth.chapter().is_some() {
            return self.ninth_objectives();
        }
        if self.campaign.campaign_complete {
            let p = &self.progress;
            let today = self.today();
            let night = &p.nightly;
            let mut v: Vec<(String, bool)> = crate::nightly::tasks(today)
                .iter()
                .zip(night.done)
                .map(|(task, done)| (task.label(), done && night.day == today))
                .collect();
            let run = night.running(today);
            if run > 0 {
                v.push((format!("{run} night{} running", if run == 1 { "" } else { "s" }), true));
            }
            let second = &p.message.second;
            if second.announced && !second.read {
                v.push(("Read the second letter".into(), false));
            } else if self.wants_a_knock() {
                v.push(("KNOCK on a quiet night, and count".into(), false));
            } else {
                let all = p.pulsars.len() == ATLAS.len()
                    && p.planets.len() == STARS.len()
                    && p.finds.len() == FINDS.len()
                    && p.bursts.caught.len() == BURSTS.len();
                v.push((
                    format!(
                        "Pulsars {}/{}  Planets {}/{}  Finds {}/{}  Bursts {}/{}",
                        p.pulsars.len(), ATLAS.len(), p.planets.len(), STARS.len(), p.finds.len(), FINDS.len(),
                        p.bursts.caught.len(), BURSTS.len()
                    ),
                    all,
                ));
            }
            return v;
        }
        if self.on_quiet_watch() {
            return self.watch_objectives();
        }
        match self.campaign.chapter {
            1 => vec![
                item("Lock on to pulsar B0329+54 (F1)", self.fold.is_locked() && self.inst.angular_separation(53.24, 54.57) < 6.0),
                item("Send REPLY ALPHA-09", replied(0)),
            ],
            2 => vec![
                item("Take the Galaxy away (F7)", (self.cosmo.fg_spectral_index - 2.55).abs() < 0.02 && (self.cosmo.fg_gain_scale - 1.0).abs() < 0.02),
                item("Clear the buffer once the relay sets", self.cosmo.rfi_contamination < RFI_LIMIT),
                (format!("Find the dip: {:.1} of {TROUGH_SIGMA} sigma", self.cosmo.trough_snr.max(0.0)), false),
            ],
            3 => vec![
                item("Read DIR-104 (F11)", self.comms.directives[1].decrypted),
                item("Find the signal", self.anomaly.stage >= 1),
                item("Tune, AUTOLOCK and hold", self.anomaly.stage >= 2),
                item("Send REPLY SIGMA-42", replied(1)),
            ],
            4 => vec![
                item("Quarantine a false frame (F9)", self.inspector.quarantined_count >= 1),
                item("Repair Node 2 (F8)", self.inst.array_node_health[2] >= 95.0),
                item("Read DIR-109 (F11)", self.comms.directives[2].decrypted),
                item("Send REPLY OMEGA-00", replied(2)),
            ],
            _ => {
                let m = &self.progress.message;
                let pages = &self.message_pages;
                let total: usize = pages.iter().map(|p| p.bits.len()).sum();
                let got: f32 = m.received.iter().sum();
                let mut v = vec![(
                    format!("Stay locked and record: {:.0}%", got / total as f32 * 100.0),
                    got as usize >= total,
                )];
                for (i, done) in m.read.iter().enumerate() {
                    v.push((format!("Page {}", i + 1), *done));
                }
                v.push(item("Decide", m.ending.is_some()));
                v
            }
        }
    }

    pub(crate) fn draw_header(&mut self, ctx: &egui::Context) {
        let wide_window = is_wide(ctx);
        let edge = if wide_window { 22.0 } else { 12.0 };
        let top = egui::TopBottomPanel::top("readings")
            .frame(if wide_window { body(edge, edge, 12.0, 9.0) } else { body(edge, edge, 7.0, 5.0) })
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    // The maker's plate, riveted on
                    let (plate, _) = ui.allocate_exact_size(Vec2::new(150.0, 40.0), egui::Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(plate.translate(Vec2::new(0.0, 1.0)), 2.0, CHASSIS_LO);
                    shade(p, plate, Color32::from_rgb(214, 210, 200), Color32::from_rgb(196, 192, 182));
                    p.rect_stroke(plate, 2.0, Stroke::new(1.0, CHASSIS_LO));
                    for x in [plate.left() + 6.0, plate.right() - 6.0] {
                        p.circle_filled(Pos2::new(x, plate.center().y), 1.8, CHASSIS_LO);
                    }
                    p.text(plate.center_top() + Vec2::new(0.0, 7.0), Align2::CENTER_TOP, "DAEDALUS-01", display_font(11.0), ENGRAVE);
                    p.text(plate.center_bottom() - Vec2::new(0.0, 6.0), Align2::CENTER_BOTTOM, "FAR SIDE  5.9S 179.4E", egui::FontId::monospace(8.5), ENGRAVE_DIM);
                    if key(ui, "MENU", Cap::Light).on_hover_text("Esc").clicked() {
                        self.open_title();
                    }
                    let f = &self.facility;
                    let charge = f.battery_wh / f.battery_capacity_wh;
                    let net = f.net_power_w;
                    let color = match charge {
                        c if c < 0.25 => RED,
                        _ if net < 0.0 => AMBER,
                        _ => GREEN,
                    };
                    let hours = if net < -1.0 {
                        format!("Empty in about {:.0} min of play", f.battery_wh / -net)
                    } else {
                        "Charging".into()
                    };
                    gauge(ui, "BATTERY", &format!("{:.0}% {net:+.0}W", charge * 100.0), charge, color, 108.0)
                        .on_hover_text(hours);
                    let bay = f.bay_temp_k;
                    gauge(ui, "BAY", &format!("{bay:.0} K"), (bay - 260.0) / 85.0, if bay > 318.0 { RED } else if bay > 308.0 { AMBER } else { GREEN }, 66.0)
                        .on_hover_text("Over about 325 K the detector can't stay cold");
                    let cryo = self.inst.cryo_temp_k;
                    gauge(ui, "DETECTOR", &format!("{cryo:.1} K"), cryo / 20.0, if cryo >= 10.0 { RED } else if cryo > 6.0 { AMBER } else { GREEN }, 76.0)
                        .on_hover_text("Too warm to observe at 10 K");
                    let rad = f.radiator_health_pct;
                    gauge(ui, "RADIATORS", &format!("{rad:.0}%{}", if f.radiators_deployed { "" } else { " IN" }), rad / 100.0, if rad < 60.0 { RED } else if rad < 85.0 { AMBER } else { GREEN }, 82.0)
                        .on_hover_text("ROVER CLEAN repairs wear. Retract them in meteor showers");
                    let wait = self.truth.relay_rise_in_sec();
                    let el = self.truth.l2_relay_elevation_deg;
                    let (text, level, color) = if self.progress.eclipse.relay_is_dark() {
                        ("NO SUNLIGHT".to_string(), 0.0, RED)
                    } else if self.is_off(crate::seventh::RELAY) {
                        ("SWITCHED OFF".to_string(), 0.0, DIM)
                    } else if el > 0.0 {
                        ("IN VIEW".to_string(), el / 45.0, GREEN)
                    } else {
                        (format!("UP IN {wait:.0}s"), 1.0 - wait / 143.0, DIM)
                    };
                    gauge(ui, "RELAY", &text, level, color, 92.0).on_hover_text("Messages to Earth only travel while the relay is in view");
                    let day = self.truth.is_day();
                    gauge(
                        ui,
                        if self.truth.sun_simulated { "SUN (PRACTICE)" } else { "SUN" },
                        &format!("{} {:+.0}°", if day { "DAY" } else { "NIGHT" }, self.truth.sun_deg),
                        self.truth.sun_deg.abs() / 90.0,
                        if day { AMBER } else { BLUE },
                        92.0,
                    )
                    .on_hover_text(daedalus_sun_report(self.truth.sun_time()));
                    let leak = self.earth_leak();
                    let noise = self.truth.solar_flux_index * hush(self.progress.played_sec) * (1.0 + 0.6 * leak).powi(2);
                    gauge(ui, "RADIO NOISE", &format!("x{noise:.1}"), noise / 6.0, if noise > 2.4 { RED } else if noise > 1.5 { AMBER } else { GREEN }, 84.0)
                        .on_hover_text("Solar bursts, flares, and the Earth when it shows. Quietest at night");
                    if self.campaign.chapter >= 4 {
                        let wait = leak_in_sec(self.progress.played_sec);
                        let (text, level, color) = if leak > 0.0 {
                            ("OVER THE RIM".to_string(), leak, RED)
                        } else {
                            (format!("RISES IN {wait:.0}s"), 1.0 - wait / 345.0, if wait < 30.0 { AMBER } else { DIM })
                        };
                        gauge(ui, "EARTH", &text, level, color, 98.0)
                            .on_hover_text("The Moon's rocking lifts the Earth's edge over the rim now and then, and its radio noise with it");
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (_, month, day, _) = utc_parts(self.clock_sec());
                        let s = self.clock_sec().rem_euclid(86_400.0) as i64;
                        let (clock, _) = ui.allocate_exact_size(Vec2::new(124.0, 32.0), egui::Sense::hover());
                        inset(ui.painter(), clock, 3.0, Color32::from_rgb(8, 16, 11));
                        let time = format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
                        ui.painter().text(clock.center(), Align2::CENTER_CENTER, time, display_font(14.0), AMBER);
                        ui.label(mono(format!("UTC {day:02}/{month:02}"), 10.0, ENGRAVE_DIM));
                        // There is no outside in class
                        ui.add_enabled_ui(!self.academy.is_practising(), |ui| {
                            switch(ui, &mut self.use_live_data, "LIVE DATA").on_hover_text(&self.live_status_banner);
                        });
                        // The operator's mug, and later somebody else's
                        let third = self.progress.ninth.stage >= crate::ninth::Stage::Morning;
                        let shelf_w = if third { 102.0 } else { 70.0 };
                        if ui.available_width() > shelf_w + 20.0 {
                            let (shelf, _) = ui.allocate_exact_size(Vec2::new(shelf_w, 40.0), egui::Sense::hover());
                            if third {
                                mug(ui.painter(), shelf.left_bottom() + Vec2::new(78.0, -4.0), Color32::from_rgb(34, 34, 40));
                            }
                            mug(ui.painter(), shelf.left_bottom() + Vec2::new(46.0, -4.0), Color32::from_rgb(232, 228, 216));
                            if self.progress.sixth.stage == crate::sixth::Stage::Done {
                                mug(ui.painter(), shelf.left_bottom() + Vec2::new(14.0, -4.0), Color32::from_rgb(74, 96, 104));
                            }
                        }
                    });
                });
            });
        seams(ctx, top.response.rect, false);

        egui::TopBottomPanel::top("tabs")
            .frame(if wide_window { body(edge, edge, 9.0, 11.0) } else { body(edge, edge, 6.0, 8.0) })
            .show(ctx, |ui| {
                let blink = ui.input(|i| i.time).fract() < 0.55;
                const GAP: f32 = 16.0;
                let spare = 6.0 * (TABS.len() - 1) as f32 + GAP * (TAB_GROUPS.len() - 1) as f32;
                let width = ((ui.available_width() - spare) / TABS.len() as f32).min(if wide_window { 124.0 } else { 112.0 });
                // The name of each group, with a line over its keys
                let (heads, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 9.0), egui::Sense::hover());
                // Receivers on the left, the station in the middle, the library on the right
                let [first, second, third] = TAB_GROUPS.map(|(_, count)| count as f32 * (width + 6.0) - 6.0);
                let last = heads.right() - third;
                let middle = (heads.center().x - second / 2.0).min(last - GAP - second).max(heads.left() + first + GAP);
                let starts = [heads.left(), middle, last];
                for ((name, count), x) in TAB_GROUPS.into_iter().zip(starts) {
                    let end = x + count as f32 * (width + 6.0) - 6.0;
                    let y = heads.center().y.round() + 0.5;
                    let p = ui.painter();
                    let label = p.text(Pos2::new(x + 2.0, y), Align2::LEFT_CENTER, wide(name), display_font(7.0), ENGRAVE_DIM);
                    p.hline(label.right() + 7.0..=end, y, Stroke::new(1.0, ENGRAVE_DIM));
                    p.vline(end - 0.5, y..=y + 4.0, Stroke::new(1.0, ENGRAVE_DIM));
                }
                ui.add_space(-1.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (n, (mode, hotkey, name, about)) in TABS.into_iter().enumerate() {
                        let group = if n == TAB_GROUPS[0].1 { 1 } else if n == TAB_GROUPS[0].1 + TAB_GROUPS[1].1 { 2 } else { 0 };
                        if group > 0 {
                            ui.add_space(starts[group] - ui.cursor().left());
                        }
                        // Each screen has a key. The one showing is the orange one.
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 42.0), egui::Sense::click());
                        let here = self.inst.mode == mode;
                        let covered = self.is_covered(mode);
                        let p = ui.painter();
                        let cap = if here { Cap::Orange } else { Cap::Dark };
                        let (face, ink) = keycap(p, rect, cap, resp.hovered(), resp.is_pointer_button_down_on(), true);
                        if covered {
                            crate::covers::paint(p, rect, hotkey, name, resp.hovered(), self.days_here());
                        } else {
                            p.text(face.left_top() + Vec2::new(7.0, 5.0), Align2::LEFT_TOP, hotkey, egui::FontId::monospace(8.5), ink.gamma_multiply(0.6));
                            p.text(face.center_bottom() - Vec2::new(0.0, 6.0), Align2::CENTER_BOTTOM, wide(name), display_font(8.5), ink);
                        }
                        let alert = match mode {
                            InstrumentMode::Archive => !self.progress.unread.is_empty() || self.progress.letters.unread(),
                            InstrumentMode::CommsUplink => self.comms.directives.iter().any(|d| d.received && !d.decrypted),
                            InstrumentMode::Decoder => {
                                let m = &self.progress.message;
                                let second = !m.second.read && m.second.received as usize >= self.duet.stream.len();
                                let tape = !m.tape_solved && self.progress.finds.iter().any(|f| f == "tape");
                                second || tape
                                    || self.campaign.chapter >= 5
                                        && (0..m.read.len()).any(|i| !m.read[i] && m.is_received(&self.message_pages, i))
                            }
                            _ => false,
                        };
                        // A lamp in the corner of the key, which blinks when something is waiting there
                        led(p, face.right_top() + Vec2::new(-10.0, 9.0), RED, alert && blink);
                        let about = if covered && self.academy.is_practising() {
                            "Not part of this class".to_string()
                        } else if covered { format!("Under a dust cover. Click to take it off. {about}") } else { about.to_string() };
                        if resp.on_hover_text(about).clicked() {
                            self.switch_mode(mode);
                        }
                    }
                });
            });

        let bar = egui::TopBottomPanel::top("objectives").frame(if wide_window { body(edge, edge, 11.0, 14.0) } else { body(edge, edge, 0.0, 9.0) }).show(ctx, |ui| {
            let full = ui.available_rect_before_wrap();
            let full = Rect::from_min_size(full.min, Vec2::new(full.width(), 30.0));
            ui.allocate_rect(full, egui::Sense::hover());
            let storm = &self.progress.storm;
            let (phase, left, stowed) = (storm.phase, storm.left_sec.max(0.0), storm.stowed);
            let stormy = phase != Phase::Clear || stowed;
            let keys_w = if stormy { 252.0 } else { 124.0 };
            // The mission is shown on a strip of liquid crystal: dark letters on grey-green
            let lcd = Rect::from_min_max(full.min + Vec2::new(0.0, 1.0), Pos2::new(full.right() - keys_w, full.bottom() - 1.0));
            let (paper, ink) = (Color32::from_rgb(168, 180, 146), Color32::from_rgb(30, 40, 26));
            inset(ui.painter(), lcd, 3.0, paper);
            let mut ui_lcd = ui.new_child(egui::UiBuilder::new().max_rect(lcd.shrink2(Vec2::new(10.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
            ui_lcd.set_clip_rect(lcd);
            {
                let ui = &mut ui_lcd;
                let done = self.campaign.campaign_complete;
                let chapter = self.campaign.chapter;
                // One segment for each chapter
                ui.spacing_mut().item_spacing.x = 3.0;
                let class = self.academy.plan();
                let (count, lit) = match &class {
                    Some((_, steps)) => (steps.len() as u8, steps.iter().filter(|s| s.1).count() as u8 + 1),
                    None => (self.progress.chapters_shown(), if done { u8::MAX } else { chapter }),
                };
                for c in 1..=count {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(7.0, 12.0), egui::Sense::hover());
                    let lamp = rect.shrink2(Vec2::new(0.0, 1.0));
                    if c <= lit {
                        ui.painter().rect_filled(lamp, 0.0, ink);
                    } else {
                        ui.painter().rect_filled(lamp, 0.0, ink.gamma_multiply(0.16));
                    }
                }
                ui.spacing_mut().item_spacing.x = 7.0;
                ui.add_space(4.0);
                let title = if let Some((name, _)) = class {
                    name
                } else if let Some(late) = self.progress.late_chapter() {
                    format!("{late:02} {}", chapter_name(late).to_uppercase())
                } else if done {
                    "FREE OBSERVING".to_string()
                } else if self.on_quiet_watch() {
                    "QUIET WATCH: ANY TWO".to_string()
                } else { format!("{chapter:02} {}", chapter_name(chapter).to_uppercase()) };
                ui.label(display(title, 9.5, ink));
                ui.add_space(8.0);
                for (text, ok) in self.objectives() {
                    let mark = if ok { "■" } else { "□" };
                    ui.label(mono(format!("{mark} {text}"), 11.0, if ok { ink.gamma_multiply(0.62) } else { ink }));
                    ui.add_space(3.0);
                }
                if stormy {
                    let text = match phase {
                        Phase::Warning => format!(" PROTON STORM IN {left:.0}s "),
                        Phase::Raging if stowed => format!(" STORM: {left:.0}s LEFT, MASTS SAFE "),
                        Phase::Raging => format!(" STORM: {left:.0}s LEFT, MASTS WEARING "),
                        Phase::Clear => " MASTS STOWED: THE ARRAY IS DEAF ".into(),
                    };
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(mono(text, 11.0, paper).background_color(ink));
                    });
                } else if let Some(text) = self.progress.eclipse.banner().or_else(|| self.progress.shock.banner(self.progress.played_sec)) {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(mono(text, 11.0, paper).background_color(ink));
                    });
                }
            }
            let keys = Rect::from_min_max(Pos2::new(lcd.right() + 8.0, full.top()), full.max);
            let mut ui_keys = ui.new_child(egui::UiBuilder::new().max_rect(keys).layout(Layout::right_to_left(Align::Center)));
            if key(&mut ui_keys, "HINT", Cap::Light).clicked() {
                self.execute_command("HINT");
            }
            if key(&mut ui_keys, "PRINT", Cap::Light).on_hover_text("Puts the trace on this screen on paper").clicked() {
                self.execute_command("PRINT");
            }
            if stormy && key(&mut ui_keys, if stowed { "RAISE MASTS" } else { "STOW MASTS" }, Cap::Orange).clicked() {
                self.execute_command(if stowed { "MASTS RAISE" } else { "MASTS STOW" });
            }
        });
        seams(ctx, Rect::from_min_max(top.response.rect.left_bottom(), bar.response.rect.max), false);
    }

    /// The terminal: on the right in a wide window, along the bottom in a smaller one.
    pub(crate) fn draw_console(&mut self, ctx: &egui::Context) {
        if is_wide(ctx) {
            self.draw_facts(ctx);
            self.draw_console_right(ctx);
        } else {
            self.side_w = DECK_W;
            self.draw_console_bottom(ctx);
        }
    }

    /// A narrow strip along the bottom: how things stand with what has no gauge at the top.
    fn draw_facts(&mut self, ctx: &egui::Context) {
        let bar = egui::TopBottomPanel::bottom("facts").frame(body(26.0, 26.0, 8.0, 9.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.set_min_height(14.0);
                let locked = self.fold.is_locked();
                let drift = self.inst.rb_clock_drift_us;
                let late = drift.abs() > crate::timing::MAX_DRIFT_US;
                let (held, room) = (self.facility.storage_mb, self.facility.storage_capacity_mb);
                let mut facts = vec![(if locked { "FOLD LOCKED".to_string() } else { "FOLD NOT LOCKED".to_string() }, GREEN, locked)];
                if !self.is_covered(InstrumentMode::AstrometryClock) {
                    facts.push((format!("CLOCK {drift:+.1} μs"), if late { RED } else { GREEN }, true));
                }
                facts.push((format!("DATA {held:.0} OF {room:.0} MB"), if held > room * 0.9 { RED } else { AMBER }, self.facility.transmitting || held > room * 0.9));
                if !self.is_covered(InstrumentMode::RoverTelemetry) {
                    facts.push((format!("ROVER {:.0}%  {}", self.rover.battery_pct, self.rover.status_text), AMBER, self.rover.active_task.is_some()));
                }
                for (text, color, on) in facts {
                    let (lamp, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                    led(ui.painter(), lamp.center(), color, on);
                    ui.label(printed(text, 10.5));
                    ui.add_space(22.0);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(mono("F1-F12 SCREENS   SHIFT F1-F3 LIBRARY   ESC MENU", 10.5, ENGRAVE_DIM));
                });
            });
        });
        seams(ctx, bar.response.rect, false);
        for x in [bar.response.rect.left() + 11.0, bar.response.rect.right() - 11.0] {
            screw(&ctx.layer_painter(egui::LayerId::background()), Pos2::new(x, bar.response.rect.center().y));
        }
    }

    fn draw_console_right(&mut self, ctx: &egui::Context) {
        // The control deck is always as wide as this, so dragging the edge moves both
        let widest = ((ctx.screen_rect().width() - MIDDLE_MIN_W) / 2.0).min(640.0);
        let panel = egui::SidePanel::right("console_side")
            .resizable(true)
            .default_width(SIDE_W)
            .width_range(DECK_W..=widest)
            .frame(body(18.0, 22.0, 16.0, 16.0))
            .show(ctx, |ui| {
                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, egui::Sense::hover());
                // As tall as the orders in it, up to a third of the column
                let received = self.comms.directives.iter().filter(|d| d.received).count().max(3);
                let orders_h = (46.0 + 17.0 * received as f32).min(full.height() * 0.33);
                let orders = Rect::from_min_size(full.min, Vec2::new(full.width(), orders_h));
                self.draw_orders(&mut ui.new_child(egui::UiBuilder::new().max_rect(orders)));

                let head = Rect::from_min_size(orders.left_bottom() + Vec2::new(0.0, 10.0), Vec2::new(full.width(), 22.0));
                engraved(&mut ui.new_child(egui::UiBuilder::new().max_rect(head)), "TERMINAL");
                let keys = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - 30.0), full.max);
                let tube = Rect::from_min_max(Pos2::new(full.left(), head.bottom() + 6.0), Pos2::new(full.right(), keys.top() - 10.0));
                let picture = picture_start(ui.painter());
                inset(ui.painter(), tube, 6.0, WELL);
                let mut t = ui.new_child(egui::UiBuilder::new().max_rect(tube.shrink2(Vec2::new(12.0, 10.0))));
                let log_h = t.available_height() - 52.0;
                self.draw_log(&mut t, log_h);
                // This line keeps its place when there is nothing to suggest
                t.allocate_ui(Vec2::new(t.available_width(), 16.0), |ui| {
                    ui.set_min_height(16.0);
                    ui.add(egui::Label::new(mono(self.command_matches().into_iter().take(3).collect::<Vec<_>>().join("   "), 10.5, BLUE)).truncate());
                });
                t.horizontal(|ui| {
                    ui.label(display(">", 12.0, GREEN));
                    let width = ui.available_width() - 8.0;
                    self.draw_command_box(ui, width, "Type a command, or HELP");
                });
                recolour(ui.painter(), picture, self.inst.crt_phosphor);

                let mut k = ui.new_child(egui::UiBuilder::new().max_rect(keys).layout(Layout::left_to_right(Align::Center)));
                for (cmd, about) in self.console_keys() {
                    if key(&mut k, cmd, Cap::Dark).on_hover_text(about).clicked() {
                        self.execute_command(cmd);
                    }
                }
            });
        let rect = panel.response.rect;
        self.side_w = rect.width();
        self.notice_corner = rect.left_bottom() + Vec2::new(-48.0, -62.0);
        let p = ctx.layer_painter(egui::LayerId::background());
        p.vline(rect.left() + 0.5, rect.y_range(), Stroke::new(1.0, CHASSIS_LO));
    }

    fn draw_console_bottom(&mut self, ctx: &egui::Context) {
        let panel = egui::TopBottomPanel::bottom("console_panel")
            .resizable(true)
            .default_height(140.0)
            .frame(body(24.0, 24.0, 10.0, 12.0))
            .show(ctx, |ui| {
                let full = ui.available_rect_before_wrap();
                self.notice_corner = Pos2::new(ctx.screen_rect().right() - 16.0, full.top() - 12.0);
                let orders_w = (full.width() * 0.27).clamp(318.0, 420.0);
                let split = full.right() - orders_w;
                // The log is a second, smaller tube
                let tube = Rect::from_min_max(full.min, Pos2::new(split - 14.0, full.bottom()));
                let picture = picture_start(ui.painter());
                inset(ui.painter(), tube, 6.0, WELL);
                let left = tube.shrink2(Vec2::new(12.0, 8.0));
                let right = Rect::from_min_max(Pos2::new(split, full.top()), full.max);
                ui.allocate_rect(full, egui::Sense::hover());

                let mut l = ui.new_child(egui::UiBuilder::new().max_rect(left));
                self.draw_log(&mut l, (left.height() - 30.0).max(30.0));
                self.draw_command_line(&mut l);
                recolour(ui.painter(), picture, self.inst.crt_phosphor);

                self.draw_orders(&mut ui.new_child(egui::UiBuilder::new().max_rect(right)));
            });
        seams(ctx, panel.response.rect, true);
    }

    fn draw_log(&self, ui: &mut egui::Ui, height: f32) {
        egui::ScrollArea::vertical().max_height(height).auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for text in &self.logs {
                ui.label(mono(text, 11.0, log_color(text)));
            }
        });
    }

    fn draw_orders(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(display("ORDERS FROM EARTH", 8.0, ENGRAVE_DIM));
            // Orange while there is something it can open
            let sealed = self.comms.directives.iter().any(|d| d.received && !d.decrypted && (d.id != "DIR-109" || self.comms.cipher_key_unlocked));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if key(ui, "DECRYPT", if sealed { Cap::Orange } else { Cap::Dark }).on_hover_text("Open the sealed orders").clicked() {
                    self.execute_command("DECRYPT");
                }
            });
        });
        ui.add_space(2.0);
        let window = ui.available_rect_before_wrap();
        inset(ui.painter(), window, 3.0, Color32::from_rgb(8, 16, 11));
        let mut r = ui.new_child(egui::UiBuilder::new().max_rect(window.shrink2(Vec2::new(8.0, 5.0))));
        egui::ScrollArea::vertical().id_salt("orders").auto_shrink(false).show(&mut r, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            if self.academy.is_practising() {
                ui.label(mono("NONE. EARTH DOESN'T KNOW ABOUT THE ACADEMY", 10.5, DIM));
            }
            for d in self.comms.directives.iter().filter(|d| d.received) {
                let (state, color) = if d.replied {
                    ("ANSWERED", DIM)
                } else if d.decrypted {
                    ("OPEN", AMBER)
                } else {
                    ("SEALED", RED)
                };
                ui.add(egui::Label::new(mono(format!("{} {state}: {}", d.id, d.title), 10.5, color)).truncate())
                    .on_hover_text(if d.decrypted { &d.decrypted_text } else { "Type DECRYPT to read it" });
            }
        });
    }

    /// The commands that begin with the word being typed.
    fn command_matches(&self) -> Vec<&'static str> {
        let typed = self.cmd_input.to_uppercase();
        let Some(word) = typed.split_whitespace().next() else { return Vec::new() };
        COMMANDS.iter().filter(|c| c.usage.starts_with(word)).map(|c| c.usage).collect()
    }

    /// The keys that go with the terminal, and what each is for.
    fn console_keys(&self) -> Vec<(&'static str, &'static str)> {
        let mut keys = vec![("STATUS", "Power, heat and dust, in the log"), ("DEBRIEF", "Write your report")];
        if self.may_offer_rest() {
            keys.insert(0, ("REST", "Sleep for eight hours. Everything will wait"));
        }
        keys
    }

    fn draw_command_line(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(display(">", 12.0, GREEN));
            let matches = self.command_matches();
            let width = (ui.available_width() * 0.52).max(220.0);
            self.draw_command_box(ui, width, "Type a command, or HELP. Tab completes, arrows recall");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (cmd, about) in self.console_keys().into_iter().rev() {
                    if ui.button(mono(cmd, 10.5, TEXT)).on_hover_text(about).clicked() {
                        self.execute_command(cmd);
                    }
                }
                if matches.is_empty() {
                    return;
                }
                ui.add(egui::Label::new(mono(matches[..matches.len().min(3)].join("   "), 10.5, BLUE)).truncate());
            });
        });
    }

    fn draw_command_box(&mut self, ui: &mut egui::Ui, width: f32, hint: &str) {
        let id = egui::Id::new("command_line");
        let focused = ui.memory(|m| m.has_focus(id));
        if focused {
            // Taken before the text box sees them
            let (up, down, tab) = ui.input_mut(|i| {
                let none = egui::Modifiers::NONE;
                (i.consume_key(none, Key::ArrowUp), i.consume_key(none, Key::ArrowDown), i.consume_key(none, Key::Tab))
            });
            if up || down {
                let n = self.cmd_history.len();
                self.cmd_recall = if up { (self.cmd_recall + 1).min(n) } else { self.cmd_recall.saturating_sub(1) };
                self.cmd_input = match self.cmd_recall {
                    0 => String::new(),
                    back => self.cmd_history[n - back].clone(),
                };
            }
            if let (true, Some(first)) = (tab && !self.cmd_input.contains(' '), self.command_matches().first()) {
                self.cmd_input = format!("{} ", first.split_whitespace().next().unwrap_or(""));
                self.focus_cmd = true;
            }
        }
        let out = egui::TextEdit::singleline(&mut self.cmd_input)
            .id(id)
            .lock_focus(true)
            .hint_text(hint)
            .font(egui::FontId::monospace(13.0))
            .desired_width(width)
            .show(ui);
        if self.focus_cmd {
            self.focus_cmd = false;
            out.response.request_focus();
            let mut state = out.state;
            let end = egui::text::CCursor::new(self.cmd_input.chars().count());
            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
            state.store(ui.ctx(), id);
        }
        if out.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            let cmd = std::mem::take(&mut self.cmd_input);
            if !cmd.trim().is_empty() {
                self.cmd_history.push(cmd.clone());
            }
            self.cmd_recall = 0;
            self.execute_command(&cmd);
            out.response.request_focus();
        }
    }

    pub(crate) fn draw_notices(&mut self, ctx: &egui::Context, dt: f32) {
        for n in &mut self.notices {
            n.age += dt;
        }
        self.notices.retain(|n| n.age < NOTICE_SEC);
        // Newest few only
        let skip = self.notices.len().saturating_sub(3);
        let mut y = 0.0;
        for (i, n) in self.notices.iter().enumerate().skip(skip) {
            let fade = (n.age * 4.0).min(1.0).min((NOTICE_SEC - n.age) * 2.0).clamp(0.0, 1.0);
            // Painted, not made of widgets: a label up here would take the clicks meant for what is under it.
            let mut p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new(("notice", i))));
            p.set_opacity(fade);
            let lay_out = |text: egui::RichText| {
                let mut job = egui::WidgetText::from(text).into_layout_job(&ctx.style(), egui::FontSelection::Default, egui::Align::Min);
                job.wrap.max_width = 280.0;
                ctx.fonts(|f| f.layout_job(job))
            };
            let title = lay_out(display(&n.title, 8.0, ENGRAVE_DIM));
            let text = lay_out(prose(&n.text, 15.0, PAPER_INK));
            // A slip of paper, with a lamp of the notice's colour
            let size = Vec2::new(322.0, 9.0 + title.size().y + 3.0 + text.size().y + 10.0);
            let corner = self.notice_corner + Vec2::new((1.0 - fade) * 24.0, y);
            let r = Rect::from_min_size(corner - size, size);
            let shadow = egui::Shadow { offset: Vec2::new(0.0, 5.0), blur: 14.0, spread: 0.0, color: Color32::from_black_alpha(150) };
            p.add(shadow.as_shape(r, 2.0));
            p.rect_filled(r, 2.0, PAPER);
            let at = r.min + Vec2::new(30.0, 9.0);
            let below = Vec2::new(0.0, title.size().y + 3.0);
            p.galley(at, title, ENGRAVE_DIM);
            p.galley(at + below, text, PAPER_INK);
            led(&p, r.left_top() + Vec2::new(15.0, 15.0), n.color, true);
            y -= size.y + 8.0;
        }
    }

    /// Shows the story card, if there is one. Returns whether it is still open.
    pub(crate) fn draw_card(&mut self, ctx: &egui::Context) -> bool {
        let Some(card) = &self.card else {
            return false;
        };
        let mut close = false;
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("card_shade"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                ui.allocate_rect(screen, egui::Sense::click());
                ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(165));
            });
        egui::Area::new(egui::Id::new("card"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                // A printed sheet, laid on the desk
                egui::Frame::none()
                    .fill(PAPER)
                    .rounding(3.0)
                    .shadow(egui::Shadow { offset: Vec2::new(0.0, 14.0), blur: 40.0, spread: 0.0, color: Color32::from_black_alpha(190) })
                    .inner_margin(egui::Margin { left: 40.0, right: 40.0, top: 0.0, bottom: 30.0 })
                    .show(ui, |ui| {
                        ui.set_width(620.0);
                        ui.spacing_mut().item_spacing.y = 12.0;
                        // The kicker hangs from the top edge like a tab on a file
                        let galley = ui.painter().layout_no_wrap(wide(card.kicker.as_str()), display_font(9.0), Color32::WHITE);
                        let (tab, _) = ui.allocate_exact_size(galley.size() + Vec2::new(24.0, 16.0), egui::Sense::hover());
                        ui.painter().rect_filled(tab, 0.0, ORANGE);
                        ui.painter().galley(tab.min + Vec2::new(12.0, 8.0), galley, Color32::WHITE);
                        ui.add_space(12.0);
                        ui.label(display(card.title.to_uppercase(), 22.0, PAPER_INK));
                        let rule = ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.0), egui::Sense::hover()).0;
                        ui.painter().hline(rule.x_range(), rule.center().y, Stroke::new(1.0, Color32::from_rgb(201, 193, 177)));
                        ui.painter().rect_filled(Rect::from_min_size(rule.left_center() - Vec2::new(0.0, 1.5), Vec2::new(64.0, 3.0)), 0.0, ORANGE);
                        for p in &card.body {
                            ui.label(prose(p, 16.5, PAPER_INK));
                        }
                        ui.add_space(12.0);
                        let label = wide(card.button);
                        let width = ui.painter().layout_no_wrap(label.clone(), display_font(10.5), Color32::WHITE).size().x + 44.0;
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 40.0), egui::Sense::click());
                        let (face, ink) = keycap(ui.painter(), rect, Cap::Orange, resp.hovered(), resp.is_pointer_button_down_on(), true);
                        ui.painter().text(face.center(), Align2::CENTER_CENTER, label, display_font(10.5), ink);
                        close = resp.clicked() || ui.input(|i| i.key_pressed(Key::Enter));
                    });
            });
        if close {
            self.card = None;
        }
        self.card.is_some()
    }

}

fn log_color(line: &str) -> Color32 {
    let has = |words: &[&str]| words.iter().any(|w| line.contains(w));
    if has(&["CRIT:", "ALERT:", "ERR:"]) {
        RED
    } else if has(&["EVENT [", "COMMS [", "CAMPAIGN [", "USGS:", "WARN", "SUNSET", "SUNRISE", "POWER:"]) {
        AMBER
    } else if has(&["GUIDE:", "HINT:", "COVERS:", "SUN:", "ATLAS:", "PLANETS:", "ARCHIVE:", "DECODER:", "BURST:", "TIMING:", "JUPITER:", "RECORDER:", "TONIGHT:", "ECLIPSE:", "ACADEMY:", "LOGBOOK:", "REST:", "OVERNIGHT:"]) {
        BLUE
    } else if line.contains("] >") {
        DIM
    } else {
        TEXT
    }
}
