//! The atlas, planet hunt, decoder and archive screens.

use crate::app::LunarTerminalApp;
use crate::message::{
    blank_reply, echo, Ending, DUET_CLUE, DUET_MEANING, PAGE_COUNT, REPLY_H, REPLY_W, TAB_REPLY, TAB_SECOND, TAB_SENT,
    TAB_TAPE, WIDTHS,
};
use crate::timing::{self, DWELL_SEC, POINTS};
use crate::pulsars::ATLAS;
use crate::ripples;
use crate::story::{ENTRIES, MEDALS};
use crate::theme::*;
use crate::transit::{Verdict, STARS};
use eframe::egui::{self, Align2, Color32, FontId, Key, Pos2, Rect, Stroke, Vec2};
use egui_plot::{HLine, Line, Plot, PlotPoints, Points};

/// Splits the screen into a main area and a panel of the given width on the right.
pub(crate) fn split(ui: &mut egui::Ui, panel_w: f32) -> (Rect, egui::Ui) {
    let area = ui.available_rect_before_wrap();
    ui.allocate_rect(area, egui::Sense::hover());
    let x = area.right() - panel_w;
    let main = Rect::from_min_max(area.min, Pos2::new(x - 14.0, area.bottom()));
    let side = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(Pos2::new(x, area.top()), area.max)));
    (main, side)
}

pub(crate) fn big_button(ui: &mut egui::Ui, text: &str, enabled: bool) -> bool {
    let button = egui::Button::new(mono(text, 12.5, if enabled { INK } else { DIM }).strong())
        .fill(if enabled { AMBER } else { RAISED })
        .min_size(Vec2::new(ui.available_width().min(290.0), 28.0));
    ui.add_enabled(enabled, button).clicked()
}

/// Draws a string of bits folded into rows of `width`. `cell` gives each one, or None if it
/// hasn't arrived yet.
fn paint_fold(p: &egui::Painter, main: Rect, width: usize, shown: usize, lit: Color32, cell: impl Fn(usize) -> Option<bool>) {
    let rows = shown.div_ceil(width);
    let size = ((main.width() - 40.0) / width as f32).min((main.height() - 40.0) / rows as f32).min(22.0);
    let origin = main.center() - Vec2::new(width as f32, rows as f32) * size / 2.0;
    let gap = if size > 5.0 { 1.0 } else { 0.0 };
    for i in 0..shown {
        let at = origin + Vec2::new((i % width) as f32, (i / width) as f32) * size;
        let color = match cell(i) {
            None => Color32::from_rgb(9, 22, 15),
            Some(true) => lit,
            Some(false) => RAISED,
        };
        p.rect_filled(Rect::from_min_size(at, Vec2::splat(size - gap)), 0.0, color);
    }
}

fn rows_agree(ui: &mut egui::Ui, fit: f32) {
    ui.horizontal(|ui| {
        ui.label(mono("ROWS AGREE", 10.5, DIM));
        ui.add(egui::ProgressBar::new(fit).desired_width(130.0).desired_height(8.0).rounding(0.0).fill(if fit > 0.97 { GREEN } else { EDGE }));
    });
}

/// What the archive is showing.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum ArchiveTab {
    #[default]
    Documents,
    Strips,
    Logbook,
    Letters,
    Station,
}

impl LunarTerminalApp {
    // ---------------------------------------------------------------- atlas

    pub(crate) fn draw_atlas(&mut self, ui: &mut egui::Ui) {
        let (map, mut side) = split(ui, 300.0);
        let p = ui.painter_at(map);
        p.rect_filled(map, 0.0, WELL);
        let at = |ra: f32, dec: f32| {
            // Right ascension runs leftward on the sky.
            Pos2::new(
                map.right() - ra.rem_euclid(360.0) / 360.0 * map.width(),
                map.top() + (90.0 - dec) / 180.0 * map.height(),
            )
        };
        for h in (0..24).step_by(3) {
            let x = at(h as f32 * 15.0, 0.0).x;
            p.vline(x, map.y_range(), Stroke::new(1.0, GRID));
            p.text(Pos2::new(x - 4.0, map.bottom() - 4.0), Align2::RIGHT_BOTTOM, format!("{h}h"), FontId::monospace(9.5), DIM);
        }
        for d in [-60, -30, 0, 30, 60] {
            let y = at(0.0, d as f32).y;
            p.hline(map.x_range(), y, Stroke::new(1.0, GRID));
            p.text(Pos2::new(map.left() + 5.0, y - 2.0), Align2::LEFT_BOTTOM, format!("{d:+}°"), FontId::monospace(9.5), DIM);
        }
        // The plane of the Galaxy
        let (pole_ra, pole_dec, node) = (192.86_f32.to_radians(), 27.13_f32.to_radians(), 32.93_f32);
        let on_plane = |deg: f32| {
            let l = (deg - node).to_radians();
            let dec = (l.sin() * pole_dec.cos()).asin();
            let ra = pole_ra + l.cos().atan2(-l.sin() * pole_dec.sin());
            at(ra.to_degrees(), dec.to_degrees())
        };
        for k in 0..180 {
            let deg = k as f32 * 2.0;
            let (a, b) = (on_plane(deg), on_plane(deg + 2.0));
            if (a.x - b.x).abs() > map.width() / 2.0 {
                continue;
            }
            // Both ends of a piece share their edge points with the next piece.
            let edge = |deg: f32| {
                let toward_center = 1.0 - ((deg + 180.0).rem_euclid(360.0) - 180.0).abs() / 180.0;
                let mut along = on_plane(deg + 2.0) - on_plane(deg - 2.0);
                if along.x.abs() > map.width() / 2.0 {
                    along.x -= map.width() * along.x.signum();
                }
                let side = along.normalized().rot90() * (16.0 + 26.0 * toward_center);
                (side, Color32::from_rgba_unmultiplied(214, 150, 70, (18.0 + 52.0 * toward_center) as u8))
            };
            let ((side_a, color_a), (side_b, color_b)) = (edge(deg), edge(deg + 2.0));
            let mut mesh = egui::Mesh::default();
            for (pos, color) in [
                (a - side_a, Color32::TRANSPARENT), (a, color_a), (a + side_a, Color32::TRANSPARENT),
                (b - side_b, Color32::TRANSPARENT), (b, color_b), (b + side_b, Color32::TRANSPARENT),
            ] {
                mesh.colored_vertex(pos, color);
            }
            for (u, v, w) in [(0, 1, 3), (1, 3, 4), (1, 2, 4), (2, 4, 5)] {
                mesh.add_triangle(u, v, w);
            }
            p.add(mesh);
        }
        p.text(at(266.4, -29.0) + Vec2::new(0.0, 20.0), Align2::CENTER_TOP, "centre of the Galaxy", FontId::proportional(11.0), DIM);

        // The star tracker drifts by a degree or two, which is well inside the beam. Draw
        // the beam on the pulsar it is hearing, so the drift doesn't read as a miss.
        let heard = ATLAS.iter().find(|s| self.inst.angular_separation(s.ra_deg, s.dec_deg) < 4.0);
        let beam = heard.map_or(at(self.inst.actual_ra, self.inst.actual_dec), |s| at(s.ra_deg, s.dec_deg));
        p.circle_stroke(beam, 15.0, Stroke::new(1.2, GREEN));
        p.circle_filled(beam, 1.8, GREEN);

        let together = self.atlas_pick == ripples::PAGE;
        if together {
            // Every pair, amber where the two drift alike and blue where they drift apart
            let r = &self.progress.ripples;
            for q in self.star_pairs() {
                let alike = q.alike - r.clock - r.orbit * q.deg.to_radians().cos();
                let color = if alike > 0.0 { AMBER } else { BLUE };
                let ends = [at(q.a.0, q.a.1), at(q.b.0, q.b.1)];
                p.line_segment(ends, Stroke::new(1.0, color.gamma_multiply((alike.abs() * 1.4).clamp(0.06, 0.7))));
            }
        }
        let click = ui.interact(map, ui.id().with("atlas_map"), egui::Sense::click());
        let mouse = click.interact_pointer_pos().filter(|_| click.clicked());
        let t = self.truth.mission_time_sec;
        for (i, star) in ATLAS.iter().enumerate() {
            let c = at(star.ra_deg, star.dec_deg);
            if mouse.is_some_and(|m| m.distance(c) < 18.0) {
                self.atlas_pick = i;
            }
            let found = self.progress.pulsars.iter().any(|n| n == star.name);
            if found {
                let beat = crate::truth::phase_at(t, star.period_sec);
                let glow = (1.0 - beat * 3.0).max(0.0);
                p.circle_filled(c, 3.0 + 5.0 * glow, AMBER.gamma_multiply(0.25 + 0.5 * glow));
                p.circle_filled(c, 2.5, AMBER);
            } else {
                p.circle_stroke(c, 4.0, Stroke::new(1.2, DIM));
            }
            if i == self.atlas_pick {
                p.circle_stroke(c, 10.0, Stroke::new(1.3, TEXT));
            }
            let right = c.x < map.right() - 90.0;
            let (dx, align) = if right { (10.0, Align2::LEFT_CENTER) } else { (-10.0, Align2::RIGHT_CENTER) };
            p.text(c + Vec2::new(dx, -7.0), align, star.name, FontId::monospace(10.0), if found { TEXT } else { DIM });
        }
        let (ra, dec) = crate::jupiter::AT;
        let c = at(ra, dec);
        if mouse.is_some_and(|m| m.distance(c) < 18.0) {
            self.atlas_pick = ATLAS.len();
        }
        let picked = self.atlas_pick == ATLAS.len();
        // Jupiter, and Io going round it
        let storming = crate::jupiter::storm(self.progress.played_sec).is_some();
        p.circle_filled(c, 5.0, if storming { AMBER } else { DIM });
        let io = (crate::jupiter::angles(self.progress.played_sec).1 - 90.0).to_radians();
        p.circle_filled(c + Vec2::new(io.cos() * 9.0, io.sin() * 3.0), 1.3, TEXT);
        if picked {
            p.circle_stroke(c, 13.0, Stroke::new(1.3, TEXT));
        }
        p.text(c + Vec2::new(if picked { 18.0 } else { 12.0 }, -8.0), Align2::LEFT_CENTER, "JUPITER", FontId::monospace(10.0), if picked { TEXT } else { DIM });
        p.rect_stroke(map, 0.0, Stroke::new(1.0, EDGE));
        corners(&p, map, 10.0, Stroke::new(1.0, AMBER));

        let place = Rect::from_min_size(map.left_bottom() + Vec2::new(12.0, -54.0), Vec2::new(190.0, 26.0));
        let label = mono(format!("ALL TOGETHER  {}/{}", self.progress.timing.stars_finished(), ripples::NEED), 11.0, if together { TEXT } else { GREEN });
        if ui.put(place, egui::Button::new(label)).on_hover_text("Compare every pair of stars timed to the end").clicked() {
            self.atlas_pick = ripples::PAGE;
        }
        // Asked again, because the click above may just have changed it
        if self.atlas_pick == ripples::PAGE {
            egui::ScrollArea::vertical().auto_shrink(false).show(&mut side, |ui| self.draw_ripples(ui));
            return;
        }
        if picked {
            egui::ScrollArea::vertical().auto_shrink(false).show(&mut side, |ui| self.draw_jupiter(ui));
            return;
        }
        let star = &ATLAS[self.atlas_pick];
        let found = self.progress.pulsars.iter().any(|n| n == star.name);
        let tuned = self.progress.survey.as_deref() == Some(star.name);
        egui::ScrollArea::vertical().auto_shrink(false).show(&mut side, |ui| {
        ui.label(mono(format!("PULSAR ATLAS  {}/{}", self.progress.pulsars.len(), ATLAS.len()), 11.0, AMBER));
        ui.label(prose(format!("PSR {}", star.name), 25.0, TEXT));
        ui.label(mono(format!("ABOUT {} LIGHT YEARS AWAY", star.light_years), 10.5, DIM));
        ui.add_space(4.0);
        if found {
            ui.label(mono(format!("BEATS EVERY {:.4} s", star.period_sec), 12.0, GREEN));
            ui.label(mono(format!("DISPERSION {:.1}", star.dm), 11.0, DIM));
            ui.add_space(4.0);
            ui.label(prose(star.story, 15.0, TEXT));
        } else {
            ui.label(prose("A dead star, spinning. Its beam sweeps past us like a lighthouse. Nobody on this shift has heard it yet.", 15.0, TEXT));
        }
        ui.add_space(8.0);
        let off = self.inst.angular_separation(star.ra_deg, star.dec_deg);
        let aimed = tuned && off < 4.0;
        let label = if aimed { "ON TARGET" } else if found { "LISTEN AGAIN" } else { "1. AIM THE ARRAY" };
        if big_button(ui, label, !tuned) {
            self.execute_command(&format!("SURVEY {}", star.name));
        }
        if big_button(ui, "2. AUTOLOCK", aimed) {
            self.execute_command("AUTOLOCK");
        }
        ui.add_space(4.0);
        let status = if !tuned {
            "Aim first. The array takes a few seconds to turn.".to_string()
        } else if !aimed {
            format!("Turning: {off:.0}° to go")
        } else if (self.fold.fold_period_sec - star.period_sec).abs() > 0.02 {
            "On target. AUTOLOCK finds its beat.".into()
        } else if self.fold.is_locked() {
            "Locked. Turn the sound up: that is its real rhythm.".into()
        } else if self.fold.is_ready() {
            "No clear pulse yet. Keep still with LIBCOMP on, or press AUTOLOCK again.".into()
        } else {
            format!("Stacking pulses: {:.0} s so far", self.fold.elapsed_sec)
        };
        ui.label(mono(status, 11.0, BLUE));
        let late = self.progress.timing.points.get(star.name).cloned().unwrap_or_default();
        if found {
            let session = self.progress.timing.session.as_ref().filter(|s| s.name == star.name).map(|s| s.dwell);
            let locked = aimed && self.fold.is_locked();
            if late.len() >= POINTS {
                if big_button(ui, "3. TIMED. READ IT AGAIN", true) {
                    self.card = Some(timing::verdict_card(star.name));
                }
            } else if let Some(dwell) = session {
                big_button(ui, &format!("TIMING: HOLD THE LOCK {:.0} s", (DWELL_SEC - dwell).max(0.0)), false);
            } else if big_button(ui, &format!("3. TIME IT  {}/{POINTS}", late.len()), locked) {
                self.execute_command("TIME");
            }
        }
        if late.is_empty() {
            let curve: PlotPoints = self.fold.normalized_profile().into();
            Plot::new("atlas_fold")
                .height(96.0)
                .show_axes(false)
                .allow_drag(false)
                .allow_zoom(false)
                .allow_scroll(false)
                .include_y(-0.05)
                .include_y(1.1)
                .show(ui, |pu| pu.line(Line::new(curve).color(AMBER).width(1.6)));
        } else {
            ui.label(mono("HOW LATE EACH SESSION WAS, IN ms", 10.5, DIM));
            let dots: Vec<[f64; 2]> = late.iter().enumerate().map(|(k, ms)| [k as f64 + 1.0, *ms as f64]).collect();
            Plot::new("atlas_timing")
                .height(96.0)
                .show_axes([false, true])
                .allow_drag(false)
                .allow_zoom(false)
                .allow_scroll(false)
                .include_x(0.5)
                .include_x(POINTS as f64 + 0.5)
                .include_y(-1.0)
                .include_y(3.0)
                .show(ui, |pu| {
                    pu.hline(HLine::new(0.0).color(EDGE));
                    pu.line(Line::new(PlotPoints::from(dots.clone())).color(EDGE).width(1.0));
                    pu.points(Points::new(PlotPoints::from(dots)).radius(3.2).color(AMBER));
                });
        }
        });
    }

    // ---------------------------------------------------------------- planets

    pub(crate) fn draw_planet_hunt(&mut self, ui: &mut egui::Ui) {
        let (main, mut side) = split(ui, 330.0);
        let star = self.progress.hunt.target();
        let found = self.progress.planets.iter().any(|n| n == star.planet);
        let mut left = ui.new_child(egui::UiBuilder::new().max_rect(main));
        {
            let ui = &mut left;
            ui.label(mono(format!("BRIGHTNESS OF {}: {:.1} ORBITS LAID ON TOP OF EACH OTHER", star.name, self.progress.hunt.orbits()), 11.5, TEXT));
            let folded = self.progress.hunt.folded();
            let guess = 1.0 - self.progress.hunt.guess_depth as f64;
            let h = (main.height() - 60.0) * 0.64;
            Plot::new("folded_transit")
                .height(h)
                .include_y(1.0 - star.depth() as f64 * 1.7)
                .include_y(1.0 + star.depth() as f64 * 0.7)
                .include_x(0.0)
                .include_x(1.0)
                .allow_drag(false)
                .allow_zoom(false)
                .allow_scroll(false)
                .show(ui, |pu| {
                    pu.points(Points::new(PlotPoints::from(folded)).radius(2.3).color(BLUE));
                    pu.hline(HLine::new(1.0).color(EDGE));
                    pu.hline(HLine::new(guess).color(AMBER).width(1.8));
                });
            ui.label(mono(
                if self.truth.is_day() { "LIVE. DAYTIME: SCATTERED SUNLIGHT ADDS NOISE" } else { "LIVE. NIGHT: BEST CONDITIONS" },
                10.5,
                DIM,
            ));
            let raw: PlotPoints = self.photometer_buffer.iter().enumerate().map(|(i, &v)| [i as f64, v as f64]).collect();
            Plot::new("raw_transit")
                .height((main.height() - h - 52.0).max(60.0))
                .show_x(false)
                .include_y(0.98)
                .include_y(1.005)
                .allow_drag(false)
                .allow_zoom(false)
                .allow_scroll(false)
                .show(ui, |pu| pu.line(Line::new(raw).color(BLUE).width(1.2)));
        }

        let ui = &mut side;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.label(mono(format!("PLANETS MEASURED  {}/{}", self.progress.planets.len(), STARS.len()), 11.0, AMBER));
            ui.horizontal_wrapped(|ui| {
                for (i, s) in STARS.iter().enumerate() {
                    let done = self.progress.planets.iter().any(|n| n == s.planet);
                    let text = mono(s.name, 11.0, if done { GREEN } else { TEXT });
                    if ui.selectable_label(self.progress.hunt.star == i, text).clicked() && self.progress.hunt.star != i {
                        self.progress.hunt.choose(i);
                    }
                }
            });
            // Star and planet to scale
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 138.0), egui::Sense::hover());
            let p = ui.painter_at(r);
            p.rect_filled(r, 0.0, WELL);
            let star_r = 56.0;
            let hue = match star.star_radius_suns {
                s if s > 0.9 => Color32::from_rgb(255, 226, 170),
                s if s > 0.3 => Color32::from_rgb(255, 160, 100),
                _ => Color32::from_rgb(236, 104, 72),
            };
            for (grow, a) in [(1.28, 0.06), (1.14, 0.14), (1.0, 1.0)] {
                p.circle_filled(r.center(), star_r * grow, hue.gamma_multiply(a));
            }
            let phase = crate::truth::phase_at(self.truth.mission_time_sec, 20.0);
            let guessed = star.planet_radius_for(self.progress.hunt.guess_depth);
            let planet_r = guessed / (star.star_radius_suns * 109.1) * star_r;
            let x = r.center().x + (phase - 0.5) / 0.0775 * star_r;
            p.circle_filled(Pos2::new(x, r.center().y + 10.0), planet_r.max(0.8), Color32::from_rgb(12, 12, 18));
            p.circle_stroke(Pos2::new(x, r.center().y + 10.0), planet_r.max(0.8), Stroke::new(0.8, DIM));
            p.text(r.left_bottom() + Vec2::new(6.0, -5.0), Align2::LEFT_BOTTOM, "to scale, with your measurement", FontId::proportional(10.5), DIM);

            ui.label(prose("The planet blocks a little light each time it crosses. Move the amber line to the floor of the dip.", 14.0, TEXT));
            let mut percent = self.progress.hunt.guess_depth * 100.0;
            ui.spacing_mut().slider_width = 190.0;
            if ui.add(egui::Slider::new(&mut percent, 0.05..=2.6).text("% deep").fixed_decimals(3)).changed() {
                self.progress.hunt.guess_depth = percent / 100.0;
            }
            ui.label(mono(format!("STAR: {:.3} SUNS WIDE", star.star_radius_suns), 11.0, DIM));
            ui.label(mono(format!("PLANET: {guessed:.2} EARTHS WIDE"), 13.0, AMBER));
            if big_button(ui, if found { "MEASURED" } else { "RECORD THIS SIZE" }, !found) {
                self.execute_command("MEASURE");
            }
            if found {
                ui.add_space(4.0);
                ui.label(prose(star.planet, 21.0, TEXT));
                ui.label(mono(format!("{:.2} EARTHS WIDE, {} LIGHT YEARS AWAY", star.planet_radius_earths, star.light_years), 10.5, GREEN));
                ui.label(prose(star.story, 14.5, TEXT));
            }
        });
    }

    pub(crate) fn record_planet(&mut self) {
        let star = self.progress.hunt.target();
        if self.progress.planets.iter().any(|n| n == star.planet) {
            self.push_log(&format!("PLANETS: {} IS ALREADY IN THE LOG", star.planet));
            return;
        }
        match self.progress.hunt.judge() {
            Verdict::NeedMoreData => {
                self.push_log("PLANETS: WATCH AT LEAST ONE AND A HALF ORBITS FIRST (30 s). THE DIP GETS CLEARER");
            }
            Verdict::TooBig(r) => {
                self.push_log(&format!("PLANETS: {r:.2} EARTHS DOESN'T FIT THE DIP. YOUR LINE IS TOO LOW"));
            }
            Verdict::TooSmall(r) => {
                self.push_log(&format!("PLANETS: {r:.2} EARTHS DOESN'T FIT THE DIP. YOUR LINE IS TOO HIGH"));
            }
            Verdict::Found => {
                self.progress.planets.push(star.planet.into());
                self.audio_bridge.trigger_cue(crate::audio::UiSoundCue::Discovery);
                self.notify("PLANET MEASURED", star.planet, BLUE);
                self.push_log(&format!("PLANETS: {} MEASURED, {:.2} EARTHS WIDE", star.planet, star.planet_radius_earths));
            }
        }
    }

    // ---------------------------------------------------------------- decoder

    pub(crate) fn draw_decoder(&mut self, ui: &mut egui::Ui) {
        let (main, mut side) = split(ui, 330.0);
        let p = ui.painter_at(main);
        p.rect_filled(main, 0.0, WELL);
        p.rect_stroke(main, 0.0, Stroke::new(1.0, EDGE));
        corners(&p, main, 10.0, Stroke::new(1.0, AMBER));
        let has_tape = self.progress.finds.iter().any(|f| f == "tape");
        if self.campaign.chapter < 5 && has_tape {
            return self.draw_tape(&p, main, &mut side, false);
        }
        if self.campaign.chapter < 5 {
            p.text(main.center() - Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, "Nothing to decode yet", FontId::proportional(24.0), TEXT);
            p.text(main.center() + Vec2::new(0.0, 16.0), Align2::CENTER_CENTER, "This desk is for messages. It has never been used.", FontId::proportional(15.0), DIM);
            side.label(mono("DECODER", 11.0, AMBER));
            side.label(prose("It turns a string of ones and zeros into a picture, by folding it into rows. Nobody at the station remembers asking for it. It is on the original plans.", 15.0, TEXT));
            return;
        }

        if !self.progress.message.composing {
            match self.progress.message.open_page {
                TAB_TAPE if has_tape => return self.draw_tape(&p, main, &mut side, true),
                TAB_SECOND if self.progress.message.second.announced => return self.draw_second_letter(&p, main, &mut side),
                _ => {}
            }
        }
        if self.progress.message.composing || self.progress.message.open_page >= PAGE_COUNT {
            return self.draw_letter(ui, main, &mut side);
        }

        let i = self.progress.message.open_page;
        let received = self.progress.message.received[i] as usize;
        let whole = self.progress.message.is_received(&self.message_pages, i);
        let read = self.progress.message.read[i];
        let total = self.message_pages[i].bits.len();
        let mut dials = self.progress.message.dials[i];

        // Arrow keys nudge the picture, unless the player is typing.
        if whole && !read && !ui.ctx().wants_keyboard_input() {
            let w = dials.width;
            ui.input(|inp| {
                if inp.key_pressed(Key::ArrowRight) { dials.start += total - 1; }
                if inp.key_pressed(Key::ArrowLeft) { dials.start += 1; }
                if inp.key_pressed(Key::ArrowDown) { dials.start += total - w % total; }
                if inp.key_pressed(Key::ArrowUp) { dials.start += w; }
            });
        }

        let page = &self.message_pages[i];
        let rows = total.div_ceil(dials.width);
        let cell = ((main.width() - 40.0) / dials.width as f32).min((main.height() - 40.0) / rows as f32).min(22.0);
        let size = Vec2::new(cell * dials.width as f32, cell * rows as f32);
        let origin = main.center() - size / 2.0;
        let lit = if read { AMBER } else { GREEN };
        let gap = if cell > 5.0 { 1.0 } else { 0.0 };
        for y in 0..rows {
            for x in 0..dials.width {
                let Some(bit) = page.cell(&dials, x, y) else { continue };
                let r = Rect::from_min_size(origin + Vec2::new(x as f32, y as f32) * cell, Vec2::splat(cell - gap));
                let color = if bit >= received {
                    Color32::from_rgb(9, 22, 15)
                } else if page.bits[bit] != dials.invert {
                    lit
                } else {
                    RAISED
                };
                p.rect_filled(r, 0.0, color);
            }
        }

        let ui = &mut side;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            self.draw_page_tabs(ui);
            ui.add_space(4.0);
            let page = &self.message_pages[i];
            ui.label(mono(format!("{}  {received}/{total} BITS", page.title), 11.0, AMBER));
            if !whole {
                self.draw_recording(ui, received, total);
                return;
            }
            if read {
                ui.label(prose(page.meaning, 17.0, TEXT));
            } else {
                ui.label(prose(page.clue, 14.5, TEXT));
                ui.add_space(4.0);
                ui.spacing_mut().slider_width = 180.0;
                ui.add(egui::Slider::new(&mut dials.width, crate::message::WIDTHS).text("WIDTH"));
                rows_agree(ui, page.agreement(dials.width));
                if i > 0 {
                    dials.start %= total;
                    ui.add(egui::Slider::new(&mut dials.start, 0..=total - 1).text("START"));
                    ui.horizontal(|ui| {
                        if ui.button("◀").clicked() { dials.start += 1; }
                        if ui.button("▶").clicked() { dials.start += total - 1; }
                        if ui.button("▲").clicked() { dials.start += dials.width; }
                        if ui.button("▼").clicked() { dials.start += total - dials.width; }
                        ui.label(mono("or arrow keys", 10.5, DIM));
                    });
                }
                if i > 1 {
                    ui.checkbox(&mut dials.invert, "SWAP ONES AND ZEROS");
                }
                dials.start %= total;
            }
            if self.progress.message.all_read() {
                self.draw_decision(ui);
            }
        });
        self.progress.message.dials[i] = dials;
        if self.progress.message.check(&self.message_pages) {
            self.audio_bridge.trigger_cue(crate::audio::UiSoundCue::Discovery);
            self.notify("DECODER", &format!("Page {} read", i + 1), AMBER);
            self.push_log(&format!("DECODER: PAGE {} MAKES A PICTURE", i + 1));
        }
    }

    /// What to do while a page is still coming in.
    fn draw_recording(&mut self, ui: &mut egui::Ui, received: usize, total: usize) {
        ui.add(egui::ProgressBar::new(received as f32 / total as f32).desired_height(8.0).rounding(0.0).fill(AMBER));
        ui.label(prose("Recording. Keep the array on the anomaly, locked to its beat. The picture can be folded once the whole page is in.", 15.0, TEXT));
        let a = &self.truth.anomaly;
        let off = self.inst.angular_separation(a.ra_deg, a.dec_deg);
        let state = if off > 5.5 {
            format!("{off:.0}° off target")
        } else if !self.fold.is_locked() {
            "On target, waiting for a fold lock".into()
        } else {
            "Receiving".into()
        };
        ui.label(mono(state, 11.0, BLUE));
        if big_button(ui, "AIM AND TUNE", off > 5.5 || !self.fold.is_locked()) {
            self.aim_at_anomaly();
        }
    }

    /// Two pictures sent at once, a bit of each in turn.
    fn draw_second_letter(&mut self, p: &egui::Painter, main: Rect, side: &mut egui::Ui) {
        let total = self.duet.stream.len();
        let each = self.duet.each();
        let mut s = self.progress.message.second.clone();
        let received = s.received as usize;
        let whole = received >= total;
        let voice = if whole { s.voice } else { 0 };
        let start = if whole { s.dials.start } else { 0 };
        paint_fold(p, main, s.dials.width, self.duet.shown(voice), if s.read { AMBER } else { GREEN }, |i| {
            let bit = self.duet.cell(voice, start, i);
            (bit < received).then(|| self.duet.stream[bit])
        });

        egui::ScrollArea::vertical().auto_shrink(false).show(side, |ui| {
            self.draw_page_tabs(ui);
            ui.add_space(4.0);
            ui.label(mono(format!("SECOND LETTER  {received}/{total} BITS"), 11.0, AMBER));
            if !whole {
                self.draw_recording(ui, received, total);
                return;
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(mono("LISTEN TO", 10.5, DIM));
                for (v, name) in [(0, "BOTH"), (1, "FIRST VOICE"), (2, "SECOND VOICE")] {
                    ui.selectable_value(&mut s.voice, v, mono(name, 11.0, TEXT));
                }
            });
            if s.read {
                ui.label(prose(DUET_MEANING, 17.0, TEXT));
                self.draw_map_lines(ui);
                return;
            }
            ui.label(prose(DUET_CLUE, 14.5, TEXT));
            if s.seen != [false; 2] {
                ui.label(prose("One voice is read. The other has been talking all along.", 14.5, AMBER));
            }
            ui.add_space(4.0);
            ui.spacing_mut().slider_width = 180.0;
            ui.add(egui::Slider::new(&mut s.dials.width, WIDTHS).text("WIDTH"));
            rows_agree(ui, self.duet.agreement(s.voice, s.dials.width));
            if s.voice != 0 {
                s.dials.start %= each;
                ui.add(egui::Slider::new(&mut s.dials.start, 0..=each - 1).text("START"));
                ui.horizontal(|ui| {
                    if ui.button("◀").clicked() { s.dials.start += 1; }
                    if ui.button("▶").clicked() { s.dials.start += each - 1; }
                    if ui.button("▲").clicked() { s.dials.start += s.dials.width; }
                    if ui.button("▼").clicked() { s.dials.start += each - s.dials.width; }
                });
            }
        });
        s.dials.start %= each;
        let heard = s.check(&self.duet);
        let read = s.read;
        self.progress.message.second = s;
        if let Some(v) = heard {
            self.audio_bridge.trigger_cue(crate::audio::UiSoundCue::Discovery);
            let which = if v == 1 { "first" } else { "second" };
            self.notify("DECODER", &format!("The {which} voice makes a picture"), AMBER);
            self.push_log(if read {
                "DECODER: BOTH VOICES READ. THE SECOND LETTER IS TWO PICTURES"
            } else {
                "DECODER: ONE VOICE MAKES A PICTURE. NOW THE OTHER"
            });
        }
    }

    /// The first page, recorded by somebody else long ago and never folded right.
    fn draw_tape(&mut self, p: &egui::Painter, main: Rect, side: &mut egui::Ui, tabs: bool) {
        let mut width = self.progress.message.tape_width.clamp(*WIDTHS.start(), *WIDTHS.end());
        let solved = self.progress.message.tape_solved;
        let page = &self.message_pages[0];
        let (total, right, fit) = (page.bits.len(), page.width, page.agreement(width));
        paint_fold(p, main, width, total, if solved { AMBER } else { GREEN }, |i| Some(page.bits[i]));
        if tabs {
            self.draw_page_tabs(side);
            side.add_space(4.0);
        }
        side.label(mono(format!("OLD TAPE  {total} BITS"), 11.0, AMBER));
        if solved {
            side.label(prose("Two, three, five, seven, eleven. It is the first page, recorded years before Marit heard a tick. Whoever made this tape stopped one short.", 17.0, TEXT));
            return;
        }
        side.label(prose("Somebody recorded this long before you came, and tried to fold it. The widths from 12 to 22 are pencilled on the label, one at a time, each crossed out.", 15.0, TEXT));
        side.add_space(4.0);
        side.spacing_mut().slider_width = 180.0;
        side.add(egui::Slider::new(&mut width, WIDTHS).text("WIDTH"));
        rows_agree(side, fit);
        self.progress.message.tape_width = width;
        if width == right {
            self.progress.message.tape_solved = true;
            self.audio_bridge.trigger_cue(crate::audio::UiSoundCue::Discovery);
            self.notify("DECODER", "The old tape makes a picture", AMBER);
            self.push_log("DECODER: THE OLD TAPE FOLDS AT 23. SOMEBODY RECORDED THIS BEFORE THE STATION OPENED");
        }
    }

    fn draw_page_tabs(&mut self, ui: &mut egui::Ui) {
        let msg = &self.progress.message;
        let mut tabs: Vec<(usize, String, Color32)> = (0..PAGE_COUNT)
            .map(|n| {
                let color = if msg.read[n] { GREEN } else if msg.is_received(&self.message_pages, n) { TEXT } else { DIM };
                (n, format!("PAGE {}", n + 1), color)
            })
            .collect();
        if msg.sent_at.is_some() {
            tabs.push((TAB_SENT, "SENT".into(), AMBER));
        }
        if msg.echo_heard {
            tabs.push((TAB_REPLY, "REPLY".into(), BLUE));
        }
        if msg.second.announced {
            let whole = msg.second.received as usize >= self.duet.stream.len();
            tabs.push((TAB_SECOND, "SECOND LETTER".into(), if msg.second.read { GREEN } else if whole { TEXT } else { DIM }));
        }
        if self.progress.finds.iter().any(|f| f == "tape") {
            tabs.push((TAB_TAPE, "OLD TAPE".into(), if msg.tape_solved { GREEN } else { TEXT }));
        }
        ui.horizontal_wrapped(|ui| {
            for (n, label, color) in tabs {
                if ui.selectable_label(n == self.progress.message.open_page, mono(label, 12.0, color)).clicked() {
                    self.progress.message.open_page = n;
                }
            }
        });
    }

    /// The player's own page: drawing it, then looking at it, then at what came back.
    fn draw_letter(&mut self, ui: &mut egui::Ui, main: Rect, side: &mut egui::Ui) {
        let composing = self.progress.message.composing;
        let echoed = !composing && self.progress.message.open_page > PAGE_COUNT;
        let (bits, added) = if echoed {
            echo(&self.progress.message.reply)
        } else {
            (self.progress.message.reply.clone(), Vec::new())
        };
        let cell = ((main.width() - 40.0) / REPLY_W as f32).min((main.height() - 40.0) / REPLY_H as f32);
        let grid = Rect::from_center_size(main.center(), Vec2::new(REPLY_W as f32, REPLY_H as f32) * cell);
        let resp = ui.interact(grid, ui.id().with("letter"), egui::Sense::click_and_drag());
        let under = resp.interact_pointer_pos().or(resp.hover_pos()).filter(|p| grid.contains(*p)).map(|pos| {
            let at = (pos - grid.min) / cell;
            (at.y as usize).min(REPLY_H - 1) * REPLY_W + (at.x as usize).min(REPLY_W - 1)
        });
        let p = ui.painter();
        for (i, lit) in bits.iter().enumerate() {
            let at = grid.min + Vec2::new((i % REPLY_W) as f32, (i / REPLY_W) as f32) * cell;
            let r = Rect::from_min_size(at, Vec2::splat(cell - 1.0));
            let color = if added.contains(&i) { BLUE } else if *lit { AMBER } else { RAISED };
            p.rect_filled(r, 0.0, color);
            if composing && under == Some(i) {
                p.rect_stroke(r, 0.0, Stroke::new(1.5, TEXT));
            }
        }
        if composing {
            // The first cell touched decides whether this stroke draws or rubs out.
            let pressed = ui.input(|i| i.pointer.primary_pressed());
            let down = ui.input(|i| i.pointer.primary_down());
            if let Some(i) = under.filter(|i| *i >= REPLY_W && down) {
                if pressed {
                    self.letter_ink = !self.progress.message.reply[i];
                }
                self.progress.message.reply[i] = self.letter_ink;
            }
        }

        if !composing {
            self.draw_page_tabs(side);
            side.add_space(4.0);
            let text = if echoed {
                "Your picture, come home. The blue one is theirs. They have put somebody in it."
            } else if self.progress.message.echo_heard {
                "What you sent."
            } else {
                "Sent. Nothing but hiss, so far."
            };
            side.label(prose(text, 17.0, TEXT));
            return;
        }
        let drawn = self.progress.message.reply.iter().skip(REPLY_W).filter(|b| **b).count();
        side.label(prose("What do you want to say?", 22.0, TEXT));
        side.label(prose("Click and drag to draw. Click a lit square to rub it out. The solid line stays, so they know where the page starts.", 15.0, TEXT));
        side.label(mono(format!("{REPLY_W} x {REPLY_H}, {drawn} LIT"), 11.0, DIM));
        side.add_space(6.0);
        if big_button(side, "SEND IT", drawn > 0) {
            self.choose_ending(Ending::Answer);
        }
        side.label(prose("It takes forty seconds, and can't be undone.", 13.0, DIM));
        side.add_space(6.0);
        side.horizontal(|ui| {
            if ui.button("CLEAR").clicked() {
                self.progress.message.reply = blank_reply();
            }
            if ui.button("NOT YET").clicked() {
                self.progress.message.composing = false;
            }
        });
    }

    fn draw_decision(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.separator();
        if let Some(ending) = self.progress.message.ending {
            ui.label(mono("YOU CHOSE", 11.0, AMBER));
            ui.label(prose(crate::story::ending_card(ending).title, 18.0, TEXT));
            return;
        }
        ui.label(prose("So. What now?", 22.0, TEXT));
        ui.label(prose("Nobody is going to tell you what to do. This can't be undone.", 14.0, DIM));
        for (ending, title, note) in [
            (Ending::Answer, "ANSWER THEM", "Break the silence. Send a picture back."),
            (Ending::Listen, "KEEP LISTENING", "Say nothing. File it as a fault, as Marit did."),
            (Ending::Share, "TELL EVERYONE", "Send it all to Earth on the open channel."),
        ] {
            ui.add_space(3.0);
            if big_button(ui, title, true) {
                if ending == Ending::Answer {
                    self.progress.message.composing = true;
                } else {
                    self.choose_ending(ending);
                }
            }
            ui.label(prose(note, 13.0, DIM));
        }
    }

    // ---------------------------------------------------------------- archive

    pub(crate) fn draw_archive(&mut self, ui: &mut egui::Ui) {
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, egui::Sense::hover());
        // Long things to read get the whole height.
        let six_strips = self.archive_tab == ArchiveTab::Strips && (self.progress.ninth.on_board() || self.progress.echoes.open);
        let medals_h = if six_strips || matches!(self.archive_tab, ArchiveTab::Logbook | ArchiveTab::Letters | ArchiveTab::Station) { -10.0 } else { 189.0 };
        let list = Rect::from_min_size(area.min, Vec2::new(290.0, area.height() - medals_h - 10.0));
        let reader = Rect::from_min_max(Pos2::new(list.right() + 14.0, area.top()), Pos2::new(area.right(), list.bottom()));
        let medals = Rect::from_min_max(Pos2::new(area.left(), area.bottom() - medals_h), area.max);

        match self.archive_tab {
            ArchiveTab::Documents => self.draw_documents(ui, list, reader),
            ArchiveTab::Strips => self.draw_strips(ui, list, reader),
            ArchiveTab::Logbook => self.draw_logbook(ui, list, reader),
            ArchiveTab::Letters => self.draw_letters(ui, list, reader),
            ArchiveTab::Station => self.draw_station(ui, list, reader),
        }

        if medals_h < 0.0 {
            return;
        }
        let mut m = ui.new_child(egui::UiBuilder::new().max_rect(medals));
        m.label(mono(format!("COMMENDATIONS  {}/{}", self.progress.medals.len(), MEDALS.len()), 11.0, AMBER));
        egui::ScrollArea::vertical().id_salt("medals").auto_shrink(false).show(&mut m, |ui| {
            let rows = MEDALS.len().div_ceil(6);
            let (grid, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), rows as f32 * 41.0), egui::Sense::hover());
            let w = grid.width() / 6.0;
            for (i, medal) in MEDALS.iter().enumerate() {
                let have = self.progress.medals.iter().any(|id| id == medal.id);
                let c = grid.min + Vec2::new((i % 6) as f32 * w, (i / 6) as f32 * 41.0);
                let p = ui.painter();
                let o = c + Vec2::new(13.0, 16.0);
                // A lamp behind a cut-cornered window, lit once the commendation is earned
                let lamp = Rect::from_center_size(o, Vec2::splat(19.0));
                if have {
                    p.add(egui::Shape::convex_polygon(notched(lamp, 6.0), AMBER, Stroke::NONE));
                    p.rect_filled(Rect::from_center_size(o + Vec2::new(-1.0, 1.0), Vec2::splat(5.0)), 0.0, INK);
                } else {
                    p.add(egui::Shape::convex_polygon(notched(lamp, 6.0), Color32::TRANSPARENT, Stroke::new(1.0, EDGE)));
                }
                p.text(c + Vec2::new(31.0, 3.0), Align2::LEFT_TOP, medal.name, FontId::proportional(13.5), if have { TEXT } else { DIM });
                p.text(c + Vec2::new(31.0, 20.0), Align2::LEFT_TOP, medal.how, FontId::proportional(10.5), DIM);
            }
        });
    }

    fn draw_documents(&mut self, ui: &mut egui::Ui, list: Rect, reader: Rect) {
        let mut l = ui.new_child(egui::UiBuilder::new().max_rect(list));
        self.draw_archive_switch(&mut l);
        l.label(mono(format!("STATION ARCHIVE  {}/{}", self.progress.entries.len(), ENTRIES.len()), 11.0, AMBER));
        egui::ScrollArea::vertical().id_salt("entries").auto_shrink(false).show(&mut l, |ui| {
            for e in ENTRIES {
                let have = self.progress.entries.iter().any(|id| id == e.id);
                if !have {
                    ui.add(egui::Label::new(mono(format!("  ?  {}", e.how), 11.0, DIM)).truncate());
                    continue;
                }
                let unread = self.progress.unread.iter().any(|id| id == e.id);
                let text = mono(format!("{} {}", if unread { "●" } else { " " }, e.title), 12.0, if unread { AMBER } else { TEXT });
                if ui.selectable_label(self.archive_open == e.id, text).clicked() {
                    self.archive_open = e.id;
                }
            }
        });
        let open = self.archive_open;
        self.progress.unread.retain(|id| id != open);

        let mut r = reading_desk(ui, reader);
        if let Some(e) = ENTRIES.iter().find(|e| e.id == open && self.progress.entries.iter().any(|id| id == e.id)) {
            egui::ScrollArea::vertical().id_salt("reader").auto_shrink(false).show(&mut r, |ui| {
                ui.set_max_width(ui.available_width().min(620.0));
                ui.label(mono(e.from, 11.0, DIM));
                ui.label(prose(e.title, 27.0, TEXT));
                ui.add_space(6.0);
                ui.label(prose(e.body, 16.5, TEXT));
            });
        }
    }
}
