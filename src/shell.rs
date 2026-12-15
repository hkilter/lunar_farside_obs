//! Everything around the instrument: readings, tabs, objectives, console, cards and notices.

use crate::app::LunarTerminalApp;
use crate::commands::COMMANDS;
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
    (InstrumentMode::PulsarAtlas, "⇧F1", "ATLAS", "Find and listen to real pulsars"),
    (InstrumentMode::Decoder, "⇧F2", "DECODER", "Fold the hidden message into pictures"),
    (InstrumentMode::Archive, "⇧F3", "ARCHIVE", "Logs, letters and commendations"),
];

pub struct Notice {
    title: String,
    text: String,
    color: Color32,
    age: f32,
}

const NOTICE_SEC: f32 = 6.0;

impl LunarTerminalApp {
    pub fn notify(&mut self, title: &str, text: &str, color: Color32) {
        self.notices.push(Notice { title: title.into(), text: text.into(), color, age: 0.0 });
    }

    /// What the player has to do now, and which parts are done.
    pub fn objectives(&self) -> Vec<(String, bool)> {
        let replied = |i: usize| self.comms.directives[i].replied;
        let item = |t: &str, done| (t.to_string(), done);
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
        match self.campaign.chapter {
            1 => vec![
                item("Lock on to pulsar B0329+54 (F1)", self.fold.is_locked() && self.inst.angular_separation(53.24, 54.57) < 6.0),
                item("Send REPLY ALPHA-09", replied(0)),
            ],
            2 => vec![
                item("F7: beta 2.55, gain 1.00", (self.cosmo.fg_spectral_index - 2.55).abs() < 0.02 && (self.cosmo.fg_gain_scale - 1.0).abs() < 0.02),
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
        egui::TopBottomPanel::top("readings")
            .frame(egui::Frame::none().fill(INK).inner_margin(egui::Margin::symmetric(10.0, 6.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(mono("MENU", 11.5, TEXT))).on_hover_text("Esc").clicked() {
                        self.open_title();
                    }
                    ui.add_space(6.0);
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
                    let (text, level, color) = if el > 0.0 {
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
                        let (_, month, day, _) = utc_parts(self.truth.mission_time_sec);
                        let s = self.truth.mission_time_sec.rem_euclid(86_400.0) as i64;
                        ui.label(mono(format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60), 17.0, TEXT));
                        ui.label(mono(format!("UTC {day:02}/{month:02}"), 10.0, DIM));
                        ui.checkbox(&mut self.use_live_data, "LIVE DATA").on_hover_text(&self.live_status_banner);
                    });
                });
            });

        egui::TopBottomPanel::top("tabs")
            .frame(egui::Frame::none().fill(INK).inner_margin(egui::Margin { left: 8.0, right: 8.0, top: 0.0, bottom: 0.0 }))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    let width = ((ui.available_width() - 14.0) / TABS.len() as f32).min(104.0);
                    for (mode, key, name, about) in TABS {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 34.0), egui::Sense::click());
                        let here = self.inst.mode == mode;
                        let p = ui.painter();
                        if here {
                            p.rect_filled(rect, 0.0, PANEL);
                            p.rect_filled(Rect::from_min_size(rect.min, Vec2::new(width, 2.0)), 0.0, AMBER);
                        } else if resp.hovered() {
                            p.rect_filled(rect, 0.0, RAISED);
                        }
                        let c = rect.center();
                        p.text(c - Vec2::new(0.0, 8.0), Align2::CENTER_CENTER, key, egui::FontId::monospace(9.0), DIM);
                        p.text(c + Vec2::new(0.0, 5.0), Align2::CENTER_CENTER, name, egui::FontId::monospace(11.5), if here { AMBER } else { TEXT });
                        let alert = match mode {
                            InstrumentMode::Archive => !self.progress.unread.is_empty(),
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
                        if alert {
                            p.circle_filled(rect.right_top() + Vec2::new(-9.0, 9.0), 3.5, RED);
                        }
                        if resp.on_hover_text(about).clicked() {
                            self.switch_mode(mode);
                        }
                    }
                });
            });

        egui::TopBottomPanel::top("objectives").show(ctx, |ui| {
            ui.add_space(1.0);
            ui.horizontal(|ui| {
                let done = self.campaign.campaign_complete;
                let chapter = self.campaign.chapter;
                for c in 1..=5u8 {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(9.0, 9.0), egui::Sense::hover());
                    if done || c < chapter {
                        ui.painter().circle_filled(rect.center(), 4.0, GREEN);
                    } else if c == chapter {
                        ui.painter().circle_filled(rect.center(), 4.0, AMBER);
                    } else {
                        ui.painter().circle_stroke(rect.center(), 3.5, Stroke::new(1.0, DIM));
                    }
                }
                let title = if done { "Free observing".to_string() } else { format!("{chapter}. {}", chapter_name(chapter)) };
                ui.label(prose(title, 15.0, AMBER));
                ui.add_space(6.0);
                for (text, ok) in self.objectives() {
                    let (mark, color) = if ok { ("✔", GREEN) } else { ("○", TEXT) };
                    ui.label(mono(format!("{mark} {text}"), 11.0, color));
                    ui.add_space(3.0);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("HINT").clicked() {
                        self.execute_command("HINT");
                    }
                    let storm = &self.progress.storm;
                    let (phase, left, stowed) = (storm.phase, storm.left_sec.max(0.0), storm.stowed);
                    if phase != Phase::Clear || stowed {
                        if ui.button(if stowed { "RAISE MASTS" } else { "STOW MASTS" }).clicked() {
                            self.execute_command(if stowed { "MASTS RAISE" } else { "MASTS STOW" });
                        }
                        let text = match phase {
                            Phase::Warning => format!("PROTON STORM IN {left:.0}s"),
                            Phase::Raging if stowed => format!("STORM: {left:.0}s LEFT, MASTS SAFE"),
                            Phase::Raging => format!("STORM: {left:.0}s LEFT, MASTS WEARING"),
                            Phase::Clear => "MASTS STOWED: THE ARRAY IS DEAF".into(),
                        };
                        ui.label(mono(text, 11.5, RED).strong());
                    }
                });
            });
            ui.add_space(1.0);
        });
    }

    pub(crate) fn draw_console(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("console_panel")
            .resizable(true)
            .default_height(140.0)
            .frame(egui::Frame::none().fill(INK).inner_margin(egui::Margin::symmetric(10.0, 6.0)))
            .show(ctx, |ui| {
                let full = ui.available_rect_before_wrap();
                self.console_top = full.top();
                let orders_w = (full.width() * 0.27).clamp(290.0, 420.0);
                let split = full.right() - orders_w;
                let left = Rect::from_min_max(full.min, Pos2::new(split - 12.0, full.bottom()));
                let right = Rect::from_min_max(Pos2::new(split, full.top()), full.max);
                ui.allocate_rect(full, egui::Sense::hover());
                ui.painter().vline(split - 6.0, full.y_range(), Stroke::new(1.0, GRID));

                let mut l = ui.new_child(egui::UiBuilder::new().max_rect(left));
                egui::ScrollArea::vertical()
                    .max_height((left.height() - 28.0).max(30.0))
                    .auto_shrink(false)
                    .stick_to_bottom(true)
                    .show(&mut l, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for text in &self.logs {
                            ui.label(mono(text, 11.0, log_color(text)));
                        }
                    });
                self.draw_command_line(&mut l);

                let mut r = ui.new_child(egui::UiBuilder::new().max_rect(right));
                r.horizontal_wrapped(|ui| {
                    for cmd in ["SAVE", "LOAD", "DEBRIEF", "STATUS", "DECRYPT"] {
                        if ui.button(cmd).clicked() {
                            self.execute_command(cmd);
                        }
                    }
                });
                egui::ScrollArea::vertical().id_salt("orders").auto_shrink(false).show(&mut r, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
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
            });
    }

    fn draw_command_line(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(mono(">", 14.0, AMBER).strong());
            let typed = self.cmd_input.to_uppercase();
            let matches: Vec<&str> = COMMANDS
                .iter()
                .filter(|c| !typed.trim().is_empty() && c.usage.starts_with(typed.split_whitespace().next().unwrap_or("")))
                .map(|c| c.usage)
                .collect();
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
                if let (true, Some(first)) = (tab && !typed.contains(' '), matches.first()) {
                    self.cmd_input = format!("{} ", first.split_whitespace().next().unwrap_or(""));
                    self.focus_cmd = true;
                }
            }
            let out = egui::TextEdit::singleline(&mut self.cmd_input)
                .id(id)
                .lock_focus(true)
                .hint_text("Type a command, or HELP. Tab completes, arrows recall")
                .font(egui::FontId::monospace(13.0))
                .desired_width((ui.available_width() * 0.52).max(220.0))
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
            if !matches.is_empty() {
                ui.add(egui::Label::new(mono(matches[..matches.len().min(3)].join("   "), 10.5, BLUE)).truncate());
            }
        });
    }

    pub(crate) fn draw_notices(&mut self, ctx: &egui::Context, dt: f32) {
        for n in &mut self.notices {
            n.age += dt;
        }
        self.notices.retain(|n| n.age < NOTICE_SEC);
        // Newest few only
        let skip = self.notices.len().saturating_sub(3);
        let mut y = self.console_top - ctx.screen_rect().bottom() - 12.0;
        for (i, n) in self.notices.iter().enumerate().skip(skip) {
            let fade = (n.age * 4.0).min(1.0).min((NOTICE_SEC - n.age) * 2.0).clamp(0.0, 1.0);
            let resp = egui::Area::new(egui::Id::new(("notice", i)))
                .order(egui::Order::Foreground)
                .interactable(false)
                .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-16.0 + (1.0 - fade) * 24.0, y))
                .show(ctx, |ui| {
                    ui.set_opacity(fade);
                    egui::Frame::none()
                        .fill(Color32::from_rgb(20, 25, 34))
                        .stroke(Stroke::new(1.0, n.color))
                        .rounding(5.0)
                        .inner_margin(11.0)
                        .show(ui, |ui| {
                            ui.set_width(290.0);
                            ui.label(mono(&n.title, 10.0, n.color));
                            ui.label(prose(&n.text, 15.0, TEXT));
                        });
                });
            y -= resp.response.rect.height() + 8.0;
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
                ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(205));
            });
        egui::Area::new(egui::Id::new("card"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0, EDGE))
                    .rounding(8.0)
                    .inner_margin(30.0)
                    .show(ui, |ui| {
                        ui.set_width(600.0);
                        ui.spacing_mut().item_spacing.y = 11.0;
                        ui.label(mono(&card.kicker, 11.5, AMBER));
                        ui.label(prose(&card.title, 33.0, Color32::from_rgb(242, 240, 232)));
                        for p in &card.body {
                            ui.label(prose(p, 16.0, TEXT));
                        }
                        ui.add_space(8.0);
                        let button = egui::Button::new(mono(card.button, 13.0, INK).strong())
                            .fill(AMBER)
                            .min_size(Vec2::new(0.0, 32.0));
                        close = ui.add(button).clicked() || ui.input(|i| i.key_pressed(Key::Enter));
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
    } else if has(&["GUIDE:", "HINT:", "SUN:", "ATLAS:", "PLANETS:", "ARCHIVE:", "DECODER:", "BURST:", "TIMING:", "TONIGHT:"]) {
        BLUE
    } else if line.contains("] >") {
        DIM
    } else {
        TEXT
    }
}
