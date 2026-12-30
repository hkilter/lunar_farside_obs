//! The control deck on the left: where the array points, how it is tuned, what is switched on.

use crate::academy::Spot;
use crate::app::{LunarTerminalApp, ISOTOPE_POWER_W};
use crate::theme::*;
use crate::types::BAND_MHZ;
use eframe::egui::{self, Vec2};

/// How tall the deck is with room to spare.
const DECK_H: f32 = 560.0;

impl LunarTerminalApp {
    pub(crate) fn draw_control_deck(&mut self, ctx: &egui::Context) {
        let panel = egui::SidePanel::left("control_deck").resizable(false).exact_width(326.0).frame(body(12.0, 10.0, 2.0, 6.0)).show(ctx, |ui| {
            // A short window closes the rows up and takes some height off the sky map.
            let room = ui.available_height();
            let short = room < DECK_H;
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(7.0, if short { 3.0 } else { 6.0 });
                ui.add_space(if short { -5.0 } else { 0.0 });
                engraved(ui, "AIM");
                let scope = ui.scope(|ui| self.draw_sky_map(ui, (118.0 - (DECK_H - room).max(0.0)).max(76.0))).response.rect;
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
                engraved(ui, "STATION");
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
                let apu = self.progress.apu.watts();
                ui.label(mono(format!("IN: ISOTOPE {ISOTOPE_POWER_W:.0}W + SOLAR {:.0}W + AUX {apu:.0}W", self.solar_w()), 10.0, ENGRAVE_DIM));
                ui.columns(2, |cols| {
                    let ui = &mut cols[0];
                    switch(ui, &mut self.inst.cryo_active, "COOLER 175W").on_hover_text("Keeps the detector cold enough to observe");
                    switch(ui, &mut self.inst.high_voltage_enabled, "PREAMP HV 130W").on_hover_text("The array is deaf without it. Switch off to save power");
                    let mut auto = !self.progress.apu.off;
                    if switch(ui, &mut auto, "AUX POWER").on_hover_text("A fuel cell. It starts when the battery runs low, and stops when it is full").changed() {
                        self.execute_command(if auto { "APU ON" } else { "APU OFF" });
                    }
                    let ui = &mut cols[1];
                    switch(ui, &mut self.facility.radiators_deployed, "RADIATORS OUT").on_hover_text("They cool the bay, but meteor showers damage them");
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
                });
                ui.add_space(if short { 0.0 } else { 6.0 });
                ui.allocate_space(Vec2::new(1.0, 1.0));
            });
        });
        let rect = panel.response.rect;
        let p = ctx.layer_painter(egui::LayerId::background());
        p.vline(rect.left() + 0.5, rect.y_range(), egui::Stroke::new(1.0, CHASSIS_HI));
    }
}
