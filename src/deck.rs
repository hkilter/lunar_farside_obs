//! The control deck on the left: where the array points, how it is tuned, what is switched on.

use crate::app::{LunarTerminalApp, ISOTOPE_POWER_W};
use crate::theme::*;
use crate::types::BAND_MHZ;
use eframe::egui::{self, Vec2};

impl LunarTerminalApp {
    pub(crate) fn draw_control_deck(&mut self, ctx: &egui::Context) {
        let panel = egui::SidePanel::left("control_deck").resizable(false).exact_width(326.0).frame(body(12.0, 10.0, 2.0, 6.0)).show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(7.0, 6.0);
                engraved(ui, "AIM");
                let scope = ui.scope(|ui| self.draw_sky_map(ui)).response.rect;
                rim(ui.painter(), scope);
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.label(printed(format!("NOW {:.1}°  {:+.1}°", self.inst.actual_ra, self.inst.actual_dec), 11.0));
                    ui.add_space(6.0);
                    switch(ui, &mut self.inst.libration_comp_enabled, "LIBCOMP 40W")
                        .on_hover_text("Cancels the Moon's slow rocking, which drags your aim away");
                });
                let mut moved = fader(ui, &mut self.inst.target_ra, 0.0..=360.0, "RA°", 1).changed();
                moved |= fader(ui, &mut self.inst.target_dec, -90.0..=90.0, "DEC°", 1).changed();

                engraved(ui, "TUNE");
                moved |= fader(ui, &mut self.inst.bfo_freq_mhz, 0.5..=BAND_MHZ as f64, "BFO MHz", 2)
                    .on_hover_text("The frequency you listen to")
                    .changed();
                moved |= fader(ui, &mut self.inst.dedispersion_dm, 0.0..=200.0, "DM", 2)
                    .on_hover_text("Undoes the smearing caused by gas between the stars")
                    .changed();
                moved |= fader(ui, &mut self.fold.fold_period_sec, 0.10..=4.00, "FOLD s", 4)
                    .on_hover_text("Stack the signal at this period. A real pulse builds up")
                    .changed();
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    if key(ui, "AUTOLOCK", Cap::Orange).on_hover_text("Set DM and FOLD to the strongest beat found on F5").clicked() {
                        self.execute_command("AUTOLOCK");
                    }
                    moved |= key(ui, "RESTART FOLD", Cap::Dark).clicked();
                });
                if moved {
                    self.fold.reset();
                }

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
                ui.label(
                    mono(format!("POWER IN: ISOTOPE {ISOTOPE_POWER_W:.0}W + SOLAR {:.0}W", self.facility.generation_w - ISOTOPE_POWER_W), 10.0, ENGRAVE_DIM),
                );
                ui.columns(2, |cols| {
                    let ui = &mut cols[0];
                    switch(ui, &mut self.inst.cryo_active, "COOLER 175W").on_hover_text("Keeps the detector cold enough to observe");
                    switch(ui, &mut self.inst.high_voltage_enabled, "PREAMP HV 130W").on_hover_text("The array is deaf without it. Switch off to save power");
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
                engraved(ui, "SOUND AND PICTURE");
                ui.horizontal(|ui| {
                    switch(ui, &mut self.audio_enabled, "");
                    plain_fader(ui, &mut self.audio_volume, 96.0);
                    ui.add_space(4.0);
                    switch(ui, &mut self.inst.crt_scanlines, "SCAN LINES");
                });
                ui.horizontal(|ui| {
                    switch(ui, &mut self.inst.crt_glow, "GLOW");
                    ui.add_space(4.0);
                    switch(ui, &mut self.inst.crt_steady, "STEADY PICTURE").on_hover_text("No flicker, tearing or static, whatever happens to the station");
                });
                ui.horizontal(|ui| {
                    let phosphor = &mut self.inst.crt_phosphor;
                    if key(ui, &format!("TUBE: {}", phosphor.name()), Cap::Dark).on_hover_text("The colour of the picture tube").clicked() {
                        *phosphor = phosphor.next();
                    }
                });
                ui.add_space(6.0);
                ui.allocate_space(Vec2::new(1.0, 1.0));
            });
        });
        let rect = panel.response.rect;
        let p = ctx.layer_painter(egui::LayerId::background());
        p.vline(rect.left() + 0.5, rect.y_range(), egui::Stroke::new(1.0, CHASSIS_HI));
    }
}
