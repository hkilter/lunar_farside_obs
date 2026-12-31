//! The control deck on the left: where the array points, how it is tuned, what is switched on.

use crate::academy::Spot;
use crate::app::{LunarTerminalApp, ISOTOPE_POWER_W, RECORD_MB_S};
use crate::theme::*;
use crate::types::{InstrumentMode, BAND_MHZ};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Vec2};

/// How wide the deck is in a small window, and at the least.
pub(crate) const DECK_W: f32 = 326.0;
/// How tall the deck is with room to spare.
const DECK_H: f32 = 560.0;
/// How tall it is with every section and wider rows, but the smallest sky map.
const FULL_DECK_H: f32 = 990.0;

impl LunarTerminalApp {
    pub(crate) fn draw_control_deck(&mut self, ctx: &egui::Context) {
        let wide = crate::shell::is_wide(ctx);
        let frame = if wide { body(22.0, 18.0, 10.0, 10.0) } else { body(12.0, 10.0, 2.0, 6.0) };
        let panel = egui::SidePanel::left("control_deck").resizable(false).exact_width(self.side_w).frame(frame).show(ctx, |ui| {
            // A short window closes the rows up and takes some height off the sky map.
            let room = ui.available_height();
            let short = room < DECK_H;
            let tall = wide && room >= FULL_DECK_H;
            let map_h = if tall { (118.0 + room - FULL_DECK_H).min(ui.available_width() * 0.6) } else if wide { 76.0 } else { (118.0 - (DECK_H - room).max(0.0)).max(76.0) };
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(7.0, if short { 3.0 } else if tall { 9.0 } else { 6.0 });
                ui.add_space(if short { -5.0 } else { 0.0 });
                engraved(ui, "AIM");
                let scope = ui.scope(|ui| self.draw_sky_map(ui, map_h)).response.rect;
                rim(ui.painter(), scope);
                self.point_out(ui.painter(), scope, Spot::Map);
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    let now = ui.label(printed(format!("NOW {:.1}°  {:+.1}°", self.inst.actual_ra, self.inst.actual_dec), 11.0));
                    self.point_out(ui.painter(), now.rect.expand(3.0), Spot::Now);
                    ui.add_space(6.0);
                    let comp = switch(ui, &mut self.inst.libration_comp_enabled, "LIBCOMP 40W")
                        .on_hover_text("Cancels the Moon's slow rocking, which drags your aim away");
                    self.point_out(ui.painter(), comp.rect.expand(2.0), Spot::Libcomp);
                });
                let ra = fader(ui, &mut self.inst.target_ra, 0.0..=360.0, "RA°", 1);
                let dec = fader(ui, &mut self.inst.target_dec, -90.0..=90.0, "DEC°", 1);
                self.point_out(ui.painter(), ra.rect.union(dec.rect).expand(2.0), Spot::Aim);
                let mut moved = ra.changed() || dec.changed();

                ui.add_space(if short { -5.0 } else { 0.0 });
                engraved(ui, "TUNE");
                let bfo = fader(ui, &mut self.inst.bfo_freq_mhz, 0.5..=BAND_MHZ as f64, "BFO MHz", 2).on_hover_text("The frequency you listen to");
                let dm = fader(ui, &mut self.inst.dedispersion_dm, 0.0..=200.0, "DM", 2)
                    .on_hover_text("Undoes the smearing caused by gas between the stars");
                let fold = fader(ui, &mut self.fold.fold_period_sec, 0.10..=4.00, "FOLD s", 4)
                    .on_hover_text("Stack the signal at this period. A real pulse builds up");
                for (set, spot) in [(bfo, Spot::Bfo), (dm, Spot::Dm), (fold, Spot::Fold)] {
                    self.point_out(ui.painter(), set.rect.expand(2.0), spot);
                    moved |= set.changed();
                }
                if wide {
                    fader(ui, &mut self.inst.gain_db, 0.0..=40.0, "GAIN dB", 1).on_hover_text("How much the first amplifier lifts the signal");
                }
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    let auto = key(ui, "AUTOLOCK", Cap::Orange).on_hover_text("Set DM and FOLD to the strongest beat found on F5");
                    self.point_out(ui.painter(), auto.rect.expand(3.0), Spot::Autolock);
                    if auto.clicked() {
                        self.execute_command("AUTOLOCK");
                    }
                    let restart = key(ui, "RESTART FOLD", Cap::Dark);
                    self.point_out(ui.painter(), restart.rect.expand(3.0), Spot::Restart);
                    moved |= restart.clicked();
                });
                if moved {
                    self.fold.reset();
                }

                ui.add_space(if short { -5.0 } else { 0.0 });
                if wide {
                    engraved(ui, "POWER");
                    self.power_income(ui);
                    ui.columns(2, |cols| {
                        self.cooler_and_preamp(&mut cols[0]);
                        self.aux_switch(&mut cols[1]);
                    });
                    engraved(ui, "MASTS AND RADIATORS");
                    self.mast_row(ui);
                    self.radiator_switch(ui);
                    engraved(ui, "DATA");
                    self.draw_data(ui);
                    self.draw_upkeep(ui);
                } else {
                    engraved(ui, "STATION");
                    self.mast_row(ui);
                    self.power_income(ui);
                    ui.columns(2, |cols| {
                        self.cooler_and_preamp(&mut cols[0]);
                        self.aux_switch(&mut cols[0]);
                        self.radiator_switch(&mut cols[1]);
                        self.send_key(&mut cols[1]);
                    });
                }
                ui.add_space(if short { 0.0 } else { 6.0 });
                ui.allocate_space(Vec2::new(1.0, 1.0));
            });
        });
        let rect = panel.response.rect;
        let p = ctx.layer_painter(egui::LayerId::background());
        p.vline(rect.left() + 0.5, rect.y_range(), egui::Stroke::new(1.0, CHASSIS_HI));
    }

    /// Keys a wide window has room for. What belongs to a covered screen waits for its cover to come off.
    fn draw_upkeep(&mut self, ui: &mut egui::Ui) {
        engraved(ui, "CLOCK AND TRACKER");
        ui.add_enabled_ui(!self.is_covered(InstrumentMode::AstrometryClock), |ui| {
            ui.horizontal(|ui| {
                self.command_key(ui, "SET CLOCK", "CALIBRATE CLOCK", "Put the station clock right again");
                self.command_key(ui, "ZERO TRACKER", "CALIBRATE TRACKER", "Correct where the array thinks it is pointing");
            });
        });
        engraved(ui, "ROVER");
        ui.add_enabled_ui(!self.is_covered(InstrumentMode::RoverTelemetry), |ui| {
            ui.horizontal_wrapped(|ui| {
                self.command_key(ui, "CLEAN RADIATORS", "ROVER CLEAN", "Brush the dust off the radiators");
                self.command_key(ui, "REPAIR MAST", "ROVER REPAIR", "Repair the nearest mast. Drive there first");
                self.command_key(ui, "COME HOME", "ROVER GOTO 0 0", "Drive back to the charging pad");
            });
        });
    }

    fn mast_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(printed("MASTS", 10.5));
            for n in 0..5 {
                let worn = self.inst.array_node_health[n] < 80.0;
                lamp_key(ui, &mut self.inst.array_nodes_online[n], &n.to_string(), if worn { AMBER } else { GREEN })
                    .on_hover_text(format!("Node {n}: {:.0}% healthy", self.inst.array_node_health[n]));
            }
            ui.add_space(4.0);
            let stowed = self.progress.storm.stowed;
            if key(ui, if stowed { "RAISE" } else { "STOW" }, Cap::Light).on_hover_text("Folded flat, the masts are safe from proton storms, and deaf").clicked() {
                self.execute_command(if stowed { "MASTS RAISE" } else { "MASTS STOW" });
            }
        });
    }

    fn power_income(&self, ui: &mut egui::Ui) {
        let apu = self.progress.apu.watts();
        ui.label(mono(format!("IN: ISOTOPE {ISOTOPE_POWER_W:.0}W + SOLAR {:.0}W + AUX {apu:.0}W", self.solar_w()), 10.0, ENGRAVE_DIM));
    }

    fn cooler_and_preamp(&mut self, ui: &mut egui::Ui) {
        switch(ui, &mut self.inst.cryo_active, "COOLER 175W").on_hover_text("Keeps the detector cold enough to observe");
        switch(ui, &mut self.inst.high_voltage_enabled, "PREAMP HV 130W").on_hover_text("The array is deaf without it. Switch off to save power");
    }

    fn aux_switch(&mut self, ui: &mut egui::Ui) {
        let mut auto = !self.progress.apu.off;
        if switch(ui, &mut auto, "AUX POWER").on_hover_text("A fuel cell. It starts when the battery runs low, and stops when it is full").changed() {
            self.execute_command(if auto { "APU ON" } else { "APU OFF" });
        }
    }

    fn radiator_switch(&mut self, ui: &mut egui::Ui) {
        switch(ui, &mut self.facility.radiators_deployed, "RADIATORS OUT").on_hover_text("They cool the bay, but meteor showers damage them");
    }

    fn send_key(&mut self, ui: &mut egui::Ui) {
        let can_tx = self.truth.l2_relay_elevation_deg > 0.0 && self.facility.storage_mb > 0.1;
        let sending = self.facility.transmitting;
        let label = if sending { "SENDING..." } else { "SEND DATA 145W" };
        let hint = format!("{:.0} MB waiting", self.facility.storage_mb);
        let pressed = ui
            .add_enabled_ui(can_tx || sending, |ui| key(ui, label, if sending { Cap::Orange } else { Cap::Dark }).on_hover_text(hint).clicked())
            .inner;
        if pressed {
            self.execute_command("TX");
        }
    }

    /// What comes in from the array, what goes out to Earth, and how full the store between them is.
    fn draw_data(&mut self, ui: &mut egui::Ui) {
        let f = &self.facility;
        let (held, room) = (f.storage_mb, f.storage_capacity_mb);
        let full = held >= room - 0.05;
        let recording = self.inst.high_voltage_enabled && !full;
        let coming = if recording { RECORD_MB_S } else { 0.0 };
        let going = if f.transmitting { self.send_rate_mb_s() } else { 0.0 };
        let below = self.truth.l2_relay_elevation_deg <= 0.0;

        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 76.0), egui::Sense::hover());
        let p = ui.painter();
        let picture = picture_start(p);
        inset(p, rect, 3.0, Color32::from_rgb(8, 16, 11));
        let line = |y: f32, name: &str, state: &str, value: String, color: Color32| {
            let font = FontId::monospace(11.0);
            p.text(rect.left_top() + Vec2::new(10.0, y), Align2::LEFT_CENTER, name, font.clone(), DIM);
            p.text(rect.left_top() + Vec2::new(44.0, y), Align2::LEFT_CENTER, state, font.clone(), color);
            p.text(rect.right_top() + Vec2::new(-10.0, y), Align2::RIGHT_CENTER, value, font, color);
        };
        let (state, color) = if full { ("STORE FULL", RED) } else if recording { ("RECORDING", GREEN) } else { ("PREAMP OFF", DIM) };
        line(14.0, "IN", state, if coming > 0.0 { format!("+{coming:.2} MB/s") } else { "0.00 MB/s".into() }, color);
        let (state, color) = if f.transmitting {
            ("SENDING TO EARTH".to_string(), AMBER)
        } else if below {
            (format!("RELAY UP IN {:.0}s", self.truth.relay_rise_in_sec()), DIM)
        } else {
            ("READY TO SEND".to_string(), DIM)
        };
        line(31.0, "OUT", &state, if going > 0.0 { format!("-{going:.2} MB/s") } else { "0.00 MB/s".into() }, color);

        // The store, a lit segment for each part that is full
        let bar = Rect::from_min_size(rect.left_top() + Vec2::new(10.0, 42.0), Vec2::new(rect.width() - 20.0, 7.0));
        let segments = (bar.width() / 6.0) as usize;
        let lit = (held / room * segments as f32).ceil() as usize;
        let color = if held > room * 0.9 { RED } else if f.transmitting { AMBER } else { GREEN };
        for k in 0..segments {
            let at = bar.min + Vec2::new(k as f32 * 6.0, 0.0);
            p.rect_filled(Rect::from_min_size(at, Vec2::new(4.0, bar.height())), 0.0, if k < lit { color } else { Color32::from_rgb(22, 40, 29) });
        }
        let net = coming - going;
        let time = |sec: f32| if sec < 90.0 { format!("{sec:.0}s") } else { format!("{:.0} MIN", sec / 60.0) };
        let end = if net < 0.0 { format!("EMPTY IN {}", time(held / -net)) } else if net > 0.0 { format!("FULL IN {}", time((room - held) / net)) } else { String::new() };
        let y = rect.top() + 62.0;
        p.text(egui::pos2(bar.left(), y), Align2::LEFT_CENTER, format!("{held:.0} OF {room:.0} MB"), FontId::monospace(11.0), color);
        p.text(egui::pos2(bar.right(), y), Align2::RIGHT_CENTER, end, FontId::monospace(11.0), DIM);
        recolour(p, picture, self.inst.crt_phosphor);

        ui.horizontal(|ui| {
            self.send_key(ui);
            ui.add_space(6.0);
            ui.label(printed(format!("{:.0} MB SENT SO FAR", self.facility.transmitted_mb), 10.5));
        });
    }

    fn command_key(&mut self, ui: &mut egui::Ui, label: &str, command: &str, about: &str) {
        if key(ui, label, Cap::Dark).on_hover_text(about).clicked() {
            self.execute_command(command);
        }
    }
}
