//! The control deck on the left: where the array points, how it is tuned, what is switched on.

use crate::app::{LunarTerminalApp, ISOTOPE_POWER_W};
use crate::theme::*;
use crate::types::BAND_MHZ;
use eframe::egui::{self, Vec2};

impl LunarTerminalApp {
    pub(crate) fn draw_control_deck(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("control_deck").resizable(false).exact_width(326.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                heading(ui, "AIM");
                self.draw_sky_map(ui);
                ui.horizontal(|ui| {
                    ui.label(mono(
                        format!("NOW {:.1}°  {:+.1}°", self.inst.actual_ra, self.inst.actual_dec),
                        11.0,
                        TEXT,
                    ));
                    ui.checkbox(&mut self.inst.libration_comp_enabled, "LIBCOMP 40W")
                        .on_hover_text("Cancels the Moon's slow rocking, which drags your aim away");
                });
                let mut moved = ui
                    .add(egui::Slider::new(&mut self.inst.target_ra, 0.0..=360.0).text("RA°").custom_formatter(|v, _| format!("{v:.1}")))
                    .changed();
                moved |= ui
                    .add(egui::Slider::new(&mut self.inst.target_dec, -90.0..=90.0).text("DEC°").custom_formatter(|v, _| format!("{v:.1}")))
                    .changed();

                heading(ui, "TUNE");
                moved |= ui
                    .add(egui::Slider::new(&mut self.inst.bfo_freq_mhz, 0.5..=BAND_MHZ).text("BFO MHz").custom_formatter(|v, _| format!("{v:.2}")))
                    .on_hover_text("The frequency you listen to")
                    .changed();
                moved |= ui
                    .add(egui::Slider::new(&mut self.inst.dedispersion_dm, 0.0..=200.0).text("DM").custom_formatter(|v, _| format!("{v:.2}")))
                    .on_hover_text("Undoes the smearing caused by gas between the stars")
                    .changed();
                moved |= ui
                    .add(egui::Slider::new(&mut self.fold.fold_period_sec, 0.10..=4.00).text("FOLD s").custom_formatter(|v, _| format!("{v:.4}")))
                    .on_hover_text("Stack the signal at this period. A real pulse builds up")
                    .changed();
                ui.horizontal(|ui| {
                    if ui.button("AUTOLOCK").on_hover_text("Set DM and FOLD to the strongest beat found on F5").clicked() {
                        self.execute_command("AUTOLOCK");
                    }
                    moved |= ui.button("RESTART FOLD").clicked();
                });
                if moved {
                    self.fold.reset();
                }

                heading(ui, "STATION");
                ui.horizontal(|ui| {
                    ui.label(mono("MASTS", 11.0, DIM));
                    for n in 0..5 {
                        let worn = self.inst.array_node_health[n] < 80.0;
                        let text = mono(format!("{n}"), 11.5, if worn { AMBER } else { TEXT });
                        ui.checkbox(&mut self.inst.array_nodes_online[n], text)
                            .on_hover_text(format!("Node {n}: {:.0}% healthy", self.inst.array_node_health[n]));
                    }
                    let stowed = self.progress.storm.stowed;
                    if ui.small_button(if stowed { "RAISE" } else { "STOW" }).on_hover_text("Folded flat, the masts are safe from proton storms, and deaf").clicked() {
                        self.execute_command(if stowed { "MASTS RAISE" } else { "MASTS STOW" });
                    }
                });
                ui.label(mono(
                    format!("POWER IN: ISOTOPE {ISOTOPE_POWER_W:.0}W + SOLAR {:.0}W", self.facility.generation_w - ISOTOPE_POWER_W),
                    10.5,
                    DIM,
                ));
                ui.columns(2, |cols| {
                let ui = &mut cols[0];
                ui.checkbox(&mut self.inst.cryo_active, "COOLER 175W").on_hover_text("Keeps the detector cold enough to observe");
                ui.checkbox(&mut self.inst.high_voltage_enabled, "PREAMP HV 130W").on_hover_text("The array is deaf without it. Switch off to save power");
                let ui = &mut cols[1];
                ui.checkbox(&mut self.facility.radiators_deployed, "RADIATORS OUT").on_hover_text("They cool the bay, but meteor showers damage them");
                let can_tx = self.truth.l2_relay_elevation_deg > 0.0 && self.facility.storage_mb > 0.1;
                let sending = self.facility.transmitting;
                let label = if sending {
                    "SENDING...".to_string()
                } else {
                    "SEND DATA 145W".to_string()
                };
                if ui.add_enabled(can_tx || sending, egui::Button::new(label)).on_hover_text(format!("{:.0} MB waiting", self.facility.storage_mb)).clicked() {
                    self.execute_command("TX");
                }
                });
                heading(ui, "SOUND");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.audio_enabled, "");
                    ui.add(egui::Slider::new(&mut self.audio_volume, 0.0..=1.0).show_value(false));
                    ui.checkbox(&mut self.inst.crt_scanlines, "SCAN LINES");
                });
                ui.add_space(6.0);
                ui.allocate_space(Vec2::new(1.0, 1.0));
            });
        });
    }
}
