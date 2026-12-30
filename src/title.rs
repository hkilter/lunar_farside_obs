//! The title screen, which is also the pause menu.

use crate::app::{LunarTerminalApp, HAND_SAVE};
use crate::story::{chapter_name, GAME_NAME};
use crate::sixth::{Sixth, Stage};
use crate::theme::*;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Stroke, Vec2};
use std::f32::consts::TAU;

/// A repeatable random number from 0 to 1.
fn scatter(n: u32) -> f32 {
    let mut h = n.wrapping_mul(374_761_393) ^ 0x9E37_79B9;
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) % 100_000) as f32 / 100_000.0
}

/// Stars, the Milky Way, the Moon's edge and the array. One star beats like the calibration
/// pulsar. Chapter 6 adds a sixth dish, and then a lit window. Chapter 9 takes the dish away again.
pub fn paint_sky(p: &egui::Painter, r: Rect, time: f64, sixth: &Sixth) {
    p.rect_filled(r, 0.0, Color32::from_rgb(5, 6, 11));
    let at = |x: f32, y: f32| Pos2::new(r.left() + x * r.width(), r.top() + y * r.height());
    let drift = (time * 0.0006).fract() as f32;

    // A faint glow under the Milky Way: additive, brightest along the middle
    let (from, to) = (at(-0.1, 0.675), at(1.1, 0.015));
    let across = (to - from).normalized().rot90() * r.height();
    let mut glow = egui::Mesh::default();
    let profile = [(-0.24, 0.0), (-0.12, 0.35), (-0.04, 0.9), (0.0, 0.7), (0.05, 1.0), (0.13, 0.35), (0.24, 0.0)];
    for k in 0..=24 {
        let along = k as f32 / 24.0;
        let bulge = 0.45 + 0.55 * (-((along - 0.72) / 0.22).powi(2)).exp();
        for (off, level) in profile {
            let v = level * bulge;
            let color = Color32::from_rgba_premultiplied((30.0 * v) as u8, (28.0 * v) as u8, (44.0 * v) as u8, 0);
            glow.colored_vertex(from.lerp(to, along) + across * off, color);
        }
    }
    let w = profile.len() as u32;
    for k in 0..24 * w {
        if k % w < w - 1 {
            glow.add_triangle(k, k + 1, k + w);
            glow.add_triangle(k + 1, k + w, k + w + 1);
        }
    }
    p.add(glow);
    for n in 0..2600u32 {
        // Bell-shaped spread around a tilted line
        let along = (scatter(n * 5) + drift).fract();
        let off = (scatter(n * 5 + 1) + scatter(n * 5 + 2) + scatter(n * 5 + 3) - 1.5) * 0.23;
        let pos = at(along, 0.62 - along * 0.55 + off);
        let a = (26.0 + 60.0 * scatter(n * 5 + 4)) as u8;
        let tint = if n % 5 == 0 { (255, 206, 160) } else { (170, 190, 235) };
        p.circle_filled(pos, 0.8, Color32::from_rgba_unmultiplied(tint.0, tint.1, tint.2, a));
    }
    for n in 0..420u32 {
        let k = 50_000 + n * 4;
        let pos = at((scatter(k) + drift).fract(), scatter(k + 1) * 0.95);
        let size = 0.5 + scatter(k + 2).powi(6) * 1.7;
        let a = 90.0 + 150.0 * scatter(k + 3);
        p.circle_filled(pos, size, Color32::from_white_alpha(a as u8));
    }

    let beat = (time / 0.7145).fract() as f32;
    let glow = (1.0 - beat * 2.2).max(0.0);
    let star = at(0.735, 0.22);
    for (radius, alpha) in [(26.0, 10.0), (13.0, 26.0), (6.0, 70.0)] {
        p.circle_filled(star, radius, Color32::from_rgba_unmultiplied(255, 200, 120, (alpha * glow) as u8));
    }
    p.circle_filled(star, 1.5 + glow, Color32::from_rgb(255, 232, 196));
    p.circle_stroke(
        star,
        8.0 + beat * 70.0,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 200, 120, ((1.0 - beat) * 46.0) as u8)),
    );

    // The Moon's edge: ground height for x from 0 to 1
    let ground = |x: f32| {
        let curve = 0.79 + (x - 0.45).powi(2) * 0.20;
        let rough = (x * 23.0).sin() * 0.006 + (x * 61.0 + 1.3).sin() * 0.003 + (x * 141.0).sin() * 0.0014;
        curve + rough
    };
    let mut mesh = egui::Mesh::default();
    const N: u32 = 240;
    for i in 0..=N {
        let x = i as f32 / N as f32;
        let y = ground(x);
        let light = 0.35 + 0.65 * (1.0 - (x - 0.12).abs()).clamp(0.0, 1.0).powi(2);
        let c = |v: f32| (v * light) as u8;
        mesh.colored_vertex(at(x, y), Color32::from_rgb(c(128.0), c(124.0), c(122.0)));
        mesh.colored_vertex(at(x, y + 0.035), Color32::from_rgb(c(60.0), c(60.0), c(66.0)));
        mesh.colored_vertex(at(x, 1.02), Color32::from_rgb(9, 10, 15));
        if i < N {
            let a = i * 3;
            for (u, v, w) in [(a, a + 3, a + 1), (a + 1, a + 3, a + 4), (a + 1, a + 4, a + 2), (a + 2, a + 4, a + 5)] {
                mesh.add_triangle(u, v, w);
            }
        }
    }
    p.add(mesh);
    for n in 0..26u32 {
        let k = 90_000 + n * 3;
        let x = scatter(k);
        let depth = 0.03 + scatter(k + 1).powi(2) * 0.17;
        let w = (6.0 + 70.0 * depth * 4.0 * scatter(k + 2)) * r.width() / 1680.0;
        let c = at(x, ground(x) + depth);
        let size = Vec2::new(w, w * 0.20);
        // Sunlight from the left: the far wall is lit and the near one is in shadow
        let shift = Vec2::new(size.x * 0.10, size.y * 0.16);
        let dark = Color32::from_rgb(9, 9, 11);
        p.add(egui::epaint::EllipseShape::filled(c + shift, size, Color32::from_rgb(58, 57, 60)));
        p.add(egui::epaint::EllipseShape::filled(c, size, dark));
        p.add(egui::epaint::EllipseShape::filled(c + shift * 1.3, size * 0.7, Color32::from_rgb(22, 22, 25)));
    }

    if sixth.stage == Stage::Done {
        // The station itself, with the light left on
        let foot = at(0.945, ground(0.945) + 0.008);
        let (w, h) = (r.width() * 0.036, r.height() * 0.034);
        let hut = Rect::from_min_max(foot - Vec2::new(w / 2.0, h), foot + Vec2::new(w / 2.0, 0.0));
        p.rect_filled(hut, egui::Rounding { nw: h * 0.7, ne: h * 0.7, sw: 0.0, se: 0.0 }, Color32::from_rgb(38, 40, 50));
        p.hline(hut.left() + h * 0.6..=hut.right() - h * 0.6, hut.top(), Stroke::new(1.0, Color32::from_rgb(110, 106, 102)));
        let window = Rect::from_center_size(hut.center() + Vec2::new(-w * 0.12, h * 0.05), Vec2::new(w * 0.16, h * 0.26));
        for (grow, alpha) in [(9.0, 10), (5.0, 18), (2.0, 40)] {
            p.rect_filled(window.expand(grow), grow, Color32::from_rgba_unmultiplied(255, 190, 100, alpha));
        }
        p.rect_filled(window, 1.0, Color32::from_rgb(255, 214, 140));
    }

    // Five dishes, or six, all turned toward the beating star, with slow red lamps
    let dishes = [(0.60, 1.0), (0.665, 0.72), (0.715, 0.55), (0.80, 0.84), (0.875, 0.62), (0.535, 0.78)];
    let up = if sixth.has_mast() { 6 } else { 5 };
    for (n, (x, size)) in dishes.into_iter().take(up).enumerate() {
        let base = at(x, ground(x) + 0.004);
        let h = r.height() * 0.085 * size;
        let dark = Color32::from_rgb(17, 19, 26);
        let top = base - Vec2::new(0.0, h);
        p.line_segment([base - Vec2::new(h * 0.16, 0.0), top], Stroke::new(2.4 * size, dark));
        p.line_segment([base + Vec2::new(h * 0.16, 0.0), top], Stroke::new(2.4 * size, dark));
        let aim = (star - top).normalized();
        let side = Vec2::new(-aim.y, aim.x);
        let dish: Vec<Pos2> = (0..=16)
            .map(|k| {
                let u = k as f32 / 8.0 - 1.0;
                top + side * (u * h * 0.62) + aim * (u * u * h * 0.24)
            })
            .collect();
        p.add(egui::Shape::convex_polygon(dish.clone(), Color32::from_rgb(24, 27, 36), Stroke::NONE));
        p.add(egui::Shape::line(dish, Stroke::new(1.3, Color32::from_rgb(150, 142, 134))));
        p.line_segment([top, top + aim * h * 0.46], Stroke::new(1.0, dark));
        let lamp = ((time as f32 * 0.5 + n as f32 * 0.21).fract() * TAU).sin().max(0.0).powi(6);
        p.circle_filled(top + aim * h * 0.46, 1.6, Color32::from_rgba_unmultiplied(255, 90, 70, (50.0 + 205.0 * lamp) as u8));
    }
}

/// One numbered line of the menu. `main` is the one that comes first to hand.
pub fn menu_key(ui: &mut egui::Ui, number: usize, size: Vec2, title: &str, note: &str, main: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hot = resp.hovered() || resp.has_focus();
    let p = ui.painter();
    let (face, ink) = keycap(p, rect, Cap::Dark, hot, resp.is_pointer_button_down_on(), true);
    // The key's number, orange on the main one
    let cap = Rect::from_min_size(face.min, Vec2::new(48.0, face.height()));
    if hot || main {
        p.rect_filled(cap, egui::Rounding { nw: 3.5, sw: 3.5, ne: 0.0, se: 0.0 }, ORANGE);
    } else {
        p.vline(cap.right(), face.y_range(), Stroke::new(1.0, Color32::from_rgb(84, 82, 78)));
    }
    p.text(cap.center(), Align2::CENTER_CENTER, format!("{number:02}"), display_font(13.0), if hot || main { Color32::WHITE } else { Color32::from_rgb(150, 146, 138) });
    let gap = (size.y - 34.0) / 2.0;
    p.text(face.left_top() + Vec2::new(62.0, gap), Align2::LEFT_TOP, wide(title), display_font(12.0), ink);
    p.text(face.left_top() + Vec2::new(62.0, gap + 20.0), Align2::LEFT_TOP, note, FontId::monospace(10.0), Color32::from_rgb(160, 156, 146));
    resp.clicked()
}

impl LunarTerminalApp {
    pub(crate) fn draw_title(&mut self, ctx: &egui::Context) {
        if self.academy.open {
            return self.draw_academy(ctx);
        }
        let time = ctx.input(|i| i.time);
        let mut action = None;
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let r = ui.max_rect();
            let sixth = if self.game_started { &self.progress.sixth } else { &self.saved_sixth };
            paint_sky(ui.painter(), r, time, sixth);
            let left = r.left() + r.width() * 0.075;
            let top = r.top() + r.height() * 0.15;
            let p = ui.painter();
            let cream = Color32::from_rgb(244, 230, 196);
            p.rect_filled(Rect::from_min_size(Pos2::new(left, top - 1.0), Vec2::new(5.0, 15.0)), 0.0, AMBER);
            p.text(Pos2::new(left + 13.0, top), Align2::LEFT_TOP, "DAEDALUS-01  //  LUNAR FAR SIDE  //  5.9 S  179.4 E", FontId::monospace(12.0), AMBER);
            // The name, with a little of the tube's glow around it
            let name = wide(GAME_NAME.to_uppercase());
            let at = Pos2::new(left - 2.0, top + 30.0);
            for (dx, dy) in [(-2.0, 0.0), (2.0, 0.0), (0.0, -2.0), (0.0, 2.0)] {
                p.text(at + Vec2::new(dx, dy), Align2::LEFT_TOP, &name, display_font(46.0), Color32::from_rgba_unmultiplied(255, 176, 32, 26));
            }
            let title = p.text(at, Align2::LEFT_TOP, &name, display_font(46.0), cream);
            let rule = title.bottom() + 12.0;
            p.hline(left..=title.right(), rule, Stroke::new(1.0, AMBER));
            p.rect_filled(Rect::from_min_size(Pos2::new(left, rule - 2.0), Vec2::new(120.0, 4.0)), 0.0, AMBER);
            for k in 0..=24 {
                let x = left + k as f32 * (title.right() - left) / 24.0;
                p.vline(x, rule..=rule + if k % 4 == 0 { 8.0 } else { 4.0 }, Stroke::new(1.0, AMBER));
            }
            p.text(
                Pos2::new(left, rule + 20.0),
                Align2::LEFT_TOP,
                "THE QUIETEST PLACE WE KNOW. UNTIL IT WASN'T.",
                FontId::monospace(14.0),
                cream,
            );

            let menu = Rect::from_min_size(Pos2::new(left, rule + 64.0), Vec2::new(380.0, 540.0));
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(menu));
            ui.spacing_mut().item_spacing.y = 10.0;
            let mut number = 0;
            // A short window closes the keys up a little
            let h = if r.height() < 820.0 { 46.0 } else { 52.0 };
            let mut item_sized = |ui: &mut egui::Ui, w: f32, title: &str, note: &str, main: bool| {
                number += 1;
                menu_key(ui, number, Vec2::new(w, h), title, note, main)
            };
            let mut item = |ui: &mut egui::Ui, title: &str, note: &str, main: bool| item_sized(ui, 380.0, title, note, main);
            if self.game_started {
                let note = if let Some(late) = self.progress.late_chapter() {
                    format!("Chapter {late}: {}", chapter_name(late))
                } else if self.progress.message.ending.is_some() {
                    "Free observing".to_string()
                } else if self.on_quiet_watch() {
                    "A quiet watch".to_string()
                } else {
                    format!("Chapter {}: {}", self.campaign.chapter, chapter_name(self.campaign.chapter))
                };
                if item(&mut ui, "RESUME", &note, true) {
                    action = Some(0);
                }
            } else if let Some((_, note)) = &self.saved_game {
                if item(&mut ui, "CONTINUE", note, true) {
                    action = Some(1);
                }
            }
            if self.confirm_load {
                if item(&mut ui, "YES, LOAD IT", "This replaces the game above", true) {
                    action = Some(4);
                }
                if item(&mut ui, "NO, KEEP THIS ONE", "Go back", false) {
                    self.confirm_load = false;
                }
            } else {
                // Side by side, or one alone when there is nothing to save or load
                let w = if self.game_started && self.hand_save.is_some() { 185.0 } else { 380.0 };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if self.game_started && item_sized(ui, w, "SAVE", if self.just_saved { "Saved just now" } else { "A copy to keep" }, false) {
                        self.save_state_json(HAND_SAVE);
                        self.find_hand_save();
                        self.just_saved = self.hand_save.is_some();
                    }
                    if let Some(note) = self.hand_save.clone() {
                        if item_sized(ui, w, "LOAD", if w < 200.0 { note.split(':').next().unwrap_or_default() } else { &note }, false) {
                            self.confirm_load = true;
                        }
                    }
                });
            }
            let mut item = |ui: &mut egui::Ui, title: &str, note: &str, main: bool| item_sized(ui, 380.0, title, note, main);
            let fresh = !self.game_started && self.saved_game.is_none();
            if self.confirm_new {
                if item(&mut ui, "YES, START A NEW GAME", "To go back to the old one: LOAD PREVIOUS", true) {
                    action = Some(2);
                }
            } else if item(&mut ui, "NEW GAME", "A new signal, somewhere else in the sky", fresh) {
                if self.game_started || self.saved_game.is_some() {
                    self.confirm_new = true;
                } else {
                    action = Some(2);
                }
            }
            if !self.confirm_load && item(&mut ui, "ACADEMY", "Learn the instruments. Your game waits", false) {
                self.academy.open = true;
            }
            if item(&mut ui, "SAVE AND QUIT", "The game also saves itself every minute", false) {
                action = Some(3);
            }
            ui.add_space(6.0);
            // A plate of the station's own switches
            egui::Frame::none()
                .fill(CHASSIS)
                .rounding(4.0)
                .stroke(Stroke::new(1.0, CHASSIS_HI))
                .shadow(egui::Shadow { offset: Vec2::new(0.0, 4.0), blur: 12.0, spread: 0.0, color: Color32::from_black_alpha(160) })
                .inner_margin(14.0)
                .show(&mut ui, |ui| {
                    ui.set_width(352.0);
                    ui.spacing_mut().item_spacing.y = 9.0;
                    ui.horizontal(|ui| {
                        switch(ui, &mut self.audio_enabled, "SOUND");
                        plain_fader(ui, &mut self.audio_volume, 150.0);
                    });
                    switch(ui, &mut self.use_live_data, "LIVE DATA FROM NASA, NOAA AND USGS");
                    ui.horizontal(|ui| {
                        switch(ui, &mut self.inst.crt_scanlines, "SCAN LINES");
                        ui.add_space(8.0);
                        switch(ui, &mut self.inst.crt_glow, "GLOW");
                        ui.add_space(8.0);
                        let phosphor = &mut self.inst.crt_phosphor;
                        if key(ui, &format!("TUBE: {}", phosphor.name()), Cap::Dark).clicked() {
                            *phosphor = phosphor.next();
                        }
                    });
                    switch(ui, &mut self.inst.crt_steady, "STEADY PICTURE, NO FLICKER OR STATIC");
                });
            ui.add_space(4.0);
            ui.label(RichText::new("ESC OPENS THIS MENU AT ANY TIME").font(FontId::monospace(10.0)).color(Color32::from_rgb(226, 222, 212)));
        });
        if self.game_started && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            action = Some(0);
        }
        match action {
            Some(0) => self.leave_title(),
            Some(1) => {
                if let Some((path, _)) = self.saved_game.clone() {
                    self.load_state_json(&path);
                    self.tube.switch_on();
                    self.leave_title();
                }
            }
            Some(4) => {
                self.load_state_json(HAND_SAVE);
                self.tube.switch_on();
                self.leave_title();
            }
            Some(2) => {
                self.new_game();
                self.tube.switch_on();
                self.leave_title();
            }
            Some(_) => {
                self.autosave();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            None => {}
        }
    }

    fn leave_title(&mut self) {
        self.on_title = false;
        self.game_started = true;
        self.confirm_new = false;
        self.confirm_load = false;
        self.just_saved = false;
    }
}
