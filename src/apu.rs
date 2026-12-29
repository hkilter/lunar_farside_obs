//! The auxiliary power unit: a fuel cell that starts by itself when the battery runs low, so that a long
//! night can be listened to and not counted in watt-hours. The Apollo ships ran on the same kind, and
//! drank what came out of them.

use crate::app::{LunarTerminalApp, ISOTOPE_POWER_W, SOLAR_POWER_W, TRANSMIT_W};
use crate::observatory::daedalus_sun_deg;
use crate::rest::SLEEP_SEC;
use serde::{Deserialize, Serialize};

pub const APU_W: f32 = 240.0;
/// How full the battery is when the unit starts, and when it has done enough.
const STARTS_AT: f32 = 0.35;
const STOPS_AT: f32 = 0.90;
/// Water from each kilowatt-hour.
const L_PER_KWH: f32 = 0.42;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Apu {
    /// Switched off by hand. Otherwise it looks after itself.
    pub off: bool,
    running: bool,
    /// It has been announced once, and that will do.
    announced: bool,
    pub water_l: f32,
}

impl Apu {
    pub fn watts(&self) -> f32 {
        if self.running { APU_W } else { 0.0 }
    }

    /// `net_w` is what the station gains or loses without the unit. Returns whether it has just started.
    fn step(&mut self, charge: f32, net_w: f32, hours: f32) -> bool {
        let was = self.running;
        self.running = !self.off && if was { charge < STOPS_AT } else { charge < STARTS_AT && net_w < 0.0 };
        self.water_l += self.watts() / 1000.0 * hours * L_PER_KWH;
        self.running && !was
    }
}

impl LunarTerminalApp {
    pub(crate) fn solar_w(&self) -> f32 {
        (self.facility.generation_w - ISOTOPE_POWER_W - self.progress.apu.watts()).max(0.0)
    }

    /// Power from the unit now. One second of play uses a minute of battery.
    pub(crate) fn run_apu(&mut self, net_w: f32, dt: f32) -> f32 {
        let charge = self.facility.battery_wh / self.facility.battery_capacity_wh;
        let apu = &mut self.progress.apu;
        if apu.step(charge, net_w, dt / 60.0) && !apu.announced {
            apu.announced = true;
            self.push_log("POWER: BATTERY AT 35%. THE AUXILIARY UNIT HAS STARTED BY ITSELF, AND WILL STOP BY ITSELF. LEAVE IT TO IT");
        }
        self.progress.apu.watts()
    }

    /// The battery and the unit after a night's sleep, or `None` if the battery would run flat.
    pub(crate) fn power_overnight(&self) -> Option<(f32, Apu)> {
        const STEP_SEC: f64 = 300.0;
        let f = &self.facility;
        let mut apu = self.progress.apu.clone();
        let mut battery_wh = f.battery_wh;
        // As the station is now, but not sending all night.
        let load_w = f.load_w - if f.transmitting { TRANSMIT_W } else { 0.0 };
        let dust = 1.0 - f.optical_dust_pct / 100.0 * 0.35;
        for k in 0..(SLEEP_SEC / STEP_SEC) as u32 {
            let sun = (daedalus_sun_deg(self.truth.sun_time() + k as f64 * STEP_SEC) / 4.0).clamp(0.0, 1.0);
            let net_w = ISOTOPE_POWER_W + SOLAR_POWER_W * sun * dust - load_w;
            let hours = (STEP_SEC / 3600.0) as f32;
            apu.announced |= apu.step(battery_wh / f.battery_capacity_wh, net_w, hours);
            let net_w = net_w + apu.watts();
            battery_wh = (battery_wh + net_w * hours).clamp(0.0, f.battery_capacity_wh);
            if battery_wh <= 1.0 && net_w < 0.0 {
                return None;
            }
        }
        Some((battery_wh, apu))
    }

    pub(crate) fn apu_command(&mut self, word: Option<&str>) {
        let apu = &mut self.progress.apu;
        match word.map(|w| w.to_uppercase()).as_deref() {
            Some("ON" | "AUTO") => apu.off = false,
            Some("OFF") => (apu.off, apu.running) = (true, false),
            None => {}
            _ => return self.push_log("ERR: USE APU ON|OFF"),
        }
        let say = match (apu.off, apu.running) {
            (true, _) => "POWER: AUXILIARY UNIT OFF. THE BATTERY IS YOURS TO WATCH".to_string(),
            (_, true) => format!("POWER: AUXILIARY UNIT RUNNING, {APU_W:.0} W. {:.1} L OF WATER SO FAR", apu.water_l),
            _ => format!("POWER: AUXILIARY UNIT READY. IT STARTS WHEN THE BATTERY IS AT {:.0}%", STARTS_AT * 100.0),
        };
        self.push_log(&say);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_starts_low_stops_high_and_stays_off_when_told() {
        let mut a = Apu::default();
        assert!(!a.step(0.5, -80.0, 0.1));
        assert!(!a.step(0.3, 80.0, 0.1), "started while the battery was charging");
        assert!(a.step(0.3, -80.0, 0.1) && a.watts() == APU_W);
        // Its own power doesn't make it stop and start.
        assert!(!a.step(0.6, -80.0, 0.1) && a.watts() == APU_W);
        a.step(0.95, -80.0, 0.1);
        assert_eq!(a.watts(), 0.0);
        assert!(a.water_l > 0.0);
        a.off = true;
        a.step(0.1, -80.0, 0.1);
        assert_eq!(a.watts(), 0.0);
    }
}
