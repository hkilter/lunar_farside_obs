use crate::anomaly::AnomalyProfile;
use crate::observatory::{daedalus_next_change_sec, daedalus_sun_deg};
use crate::types::SeismicEvent;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// Fractional phase [0, 1) of a periodic signal. Mission time is Unix time, where f32 only
/// resolves 128 s, so the reduction must happen in f64 before narrowing.
pub fn phase_at(t_sec: f64, period_sec: f32) -> f32 {
    (t_sec / period_sec as f64).rem_euclid(1.0) as f32
}

/// L2 relay orbital phase rate (rad/s)
const RELAY_RATE: f64 = 0.022;

#[derive(Clone)]
pub struct CelestialSource {
    pub name: &'static str,
    pub ra_deg: f32,
    pub dec_deg: f32,
    pub base_freq_mhz: f32,
    pub flux_jy: f32,
    pub period_sec: f32,
    pub dispersion_measure: f32,
    pub pol_angle_rate: f32,
    pub intrinsic_rm: f32, // rad / m^2
}

impl CelestialSource {
    pub fn is_anomaly(&self) -> bool {
        self.name.starts_with("ANOMALY")
    }
}

#[derive(Clone)]
pub struct ReferenceQuasar {
    pub catalog_id: &'static str,
    pub ra_deg: f32,
    pub dec_deg: f32,
    pub flux_jy: f32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct UniverseTruth {
    pub mission_time_sec: f64,
    #[serde(skip)]
    pub sources: Vec<CelestialSource>,
    #[serde(skip)]
    pub quasars: Vec<ReferenceQuasar>,
    pub solar_flux_index: f32,
    /// Share of full solar power available, 0 at night.
    pub solar_illumination: f32,
    /// The Sun's height above the horizon.
    #[serde(skip)]
    pub sun_deg: f32,
    /// How far the Sun's clock runs ahead of mission time: a loaded game resumes at the time it
    /// was saved, but the Sun is always where it really is now.
    #[serde(skip)]
    pub sun_lead_sec: f64,
    /// The player chose day or night with the SUN command.
    #[serde(skip)]
    pub sun_simulated: bool,
    /// The player has slept since the Sun was last where it really is.
    #[serde(skip)]
    pub sun_slept: bool,
    pub seismic_activity: f32,
    pub l2_relay_elevation_deg: f32,
    pub micrometeorite_flux: f32,
    // Solar CME Space-Weather State
    pub cme_eta_sec: f32,
    pub cme_storm_active: bool,
    pub cme_plasma_density_cm3: f32,
    pub cme_faraday_rm: f32, // Additional Rotation Measure (rad/m^2) induced by CME plasma
    pub active_quake: SeismicEvent,
    pub last_quake_cycle_id: i32,
    #[serde(default = "AnomalyProfile::classic")]
    pub anomaly: AnomalyProfile,
}

impl UniverseTruth {
    /// Positions of the known sources, for placing the anomaly away from them.
    pub fn catalogued_positions() -> Vec<(f32, f32)> {
        Self::sources_with(&AnomalyProfile::classic())
            .iter()
            .filter(|s| !s.is_anomaly())
            .map(|s| (s.ra_deg, s.dec_deg))
            .collect()
    }

    pub fn sources_with(anomaly: &AnomalyProfile) -> Vec<CelestialSource> {
        vec![
            CelestialSource {
                name: "PSR B0329+54 (REF PULSAR)",
                ra_deg: 53.24,
                dec_deg: 54.57,
                base_freq_mhz: 14.2,
                flux_jy: 4.8,
                period_sec: 0.7145,
                dispersion_measure: 26.76,
                pol_angle_rate: 1.4,
                intrinsic_rm: -63.7,
            },
            CelestialSource {
                name: "JOVIAN DAM BURST-A",
                ra_deg: 112.40,
                dec_deg: 21.15,
                base_freq_mhz: 21.8,
                flux_jy: 7.2,
                period_sec: 3.4000,
                dispersion_measure: 4.10,
                pol_angle_rate: -0.6,
                intrinsic_rm: 12.4,
            },
            CelestialSource {
                name: "ANOMALY-09 [UNCATALOGED]",
                ra_deg: anomaly.ra_deg,
                dec_deg: anomaly.dec_deg,
                base_freq_mhz: anomaly.freq_mhz,
                flux_jy: 4.4,
                period_sec: anomaly.period_sec,
                dispersion_measure: anomaly.dm,
                pol_angle_rate: 3.873,
                intrinsic_rm: 314.15,
            },
        ]
    }

    pub fn default_quasars() -> Vec<ReferenceQuasar> {
        vec![
            ReferenceQuasar {
                catalog_id: "ICRF 3C-273",
                ra_deg: 187.28,
                dec_deg: 2.05,
                flux_jy: 42.0,
            },
            ReferenceQuasar {
                catalog_id: "ICRF 3C-48",
                ra_deg: 24.42,
                dec_deg: 33.16,
                flux_jy: 16.5,
            },
            ReferenceQuasar {
                catalog_id: "ICRF OJ-287",
                ra_deg: 133.70,
                dec_deg: 20.11,
                flux_jy: 9.8,
            },
        ]
    }

    pub fn new(anomaly: AnomalyProfile) -> Self {
        Self {
            mission_time_sec: 418_240.0,
            sources: Self::sources_with(&anomaly),
            quasars: Self::default_quasars(),
            solar_flux_index: 1.0,
            solar_illumination: 1.0,
            sun_deg: 0.0,
            sun_lead_sec: 0.0,
            sun_simulated: false,
            sun_slept: false,
            seismic_activity: 0.0,
            l2_relay_elevation_deg: 14.2,
            micrometeorite_flux: 0.0,
            cme_eta_sec: 42.0,
            cme_storm_active: false,
            cme_plasma_density_cm3: 6.5,
            cme_faraday_rm: 0.0,
            active_quake: SeismicEvent {
                origin_time_sec: 418_235.0,
                epicenter_x_km: 18.5,
                epicenter_y_km: -22.0,
                magnitude: 0.85,
                is_artificial: false,
            },
            last_quake_cycle_id: 0,
            anomaly,
        }
    }

    /// Seconds until the L2 relay rises, or 0 if it is up. A live LRO pass can come sooner.
    pub fn relay_rise_in_sec(&self) -> f32 {
        if self.l2_relay_elevation_deg > 0.0 {
            return 0.0;
        }
        let tau = std::f64::consts::TAU;
        ((tau - (self.mission_time_sec * RELAY_RATE).rem_euclid(tau)) / RELAY_RATE) as f32
    }

    pub fn sun_time(&self) -> f64 {
        self.mission_time_sec + self.sun_lead_sec
    }

    pub fn is_day(&self) -> bool {
        self.sun_deg > 0.0
    }

    /// Puts the Sun where it is at `real_now`, or a week into the next day or night if that
    /// isn't what it is now.
    pub fn set_sun(&mut self, real_now: f64, want_day: Option<bool>) {
        self.sun_lead_sec = real_now - self.mission_time_sec;
        self.sun_slept = false;
        let real_day = daedalus_sun_deg(real_now) > 0.0;
        self.sun_simulated = want_day.is_some_and(|d| d != real_day);
        if self.sun_simulated {
            self.sun_lead_sec += daedalus_next_change_sec(real_now) + 7.0 * 86_400.0;
        }
        self.update_sun();
    }

    /// Puts the Sun where it will be at `then`, for practice.
    pub fn move_sun_to(&mut self, then: f64) {
        self.sun_lead_sec = then - self.mission_time_sec;
        self.sun_simulated = true;
        self.update_sun();
    }

    /// Moves the Sun on by as long as the operator has slept.
    pub fn sleep(&mut self, sec: f64) {
        self.sun_lead_sec += sec;
        self.sun_slept = true;
        self.update_sun();
    }

    fn update_sun(&mut self) {
        self.sun_deg = daedalus_sun_deg(self.sun_time());
        // The panels turn to face the Sun, so they reach full power soon after sunrise.
        self.solar_illumination = (self.sun_deg / 4.0).clamp(0.0, 1.0);
    }

    /// Seconds since the active quake's origin time.
    pub fn since_quake_sec(&self) -> f32 {
        (self.mission_time_sec - self.active_quake.origin_time_sec).max(0.0) as f32
    }

    /// How high the relay will stand this many seconds from now, if nothing gets in its way.
    pub fn relay_elevation_in(&self, sec: f64) -> f32 {
        45.0 * ((self.mission_time_sec + sec) * RELAY_RATE).sin() as f32
    }

    pub fn step(&mut self, dt: f64, anomaly_stage: u8) {
        self.mission_time_sec += dt;
        // Keep absolute time in f64; only narrow bounded results.
        let t = self.mission_time_sec;

        self.l2_relay_elevation_deg = self.relay_elevation_in(0.0);
        self.update_sun();

        // Solar CME periodic shock cycle (~65s period)
        let cme_cycle = ((t - 418_240.0) % 65.0) as f32;
        if cme_cycle < 42.0 {
            self.cme_eta_sec = (42.0 - cme_cycle).max(0.0);
            self.cme_storm_active = false;
            self.cme_plasma_density_cm3 = 6.5 + 4.0 * (cme_cycle / 42.0);
            self.cme_faraday_rm = 0.08 * (cme_cycle / 42.0);
        } else {
            self.cme_eta_sec = 0.0;
            self.cme_storm_active = true;
            let storm_phase = ((cme_cycle - 42.0) / 23.0) * PI;
            let envelope = storm_phase.sin().max(0.0);
            self.cme_plasma_density_cm3 = 6.5 + 58.0 * envelope;
            self.cme_faraday_rm = 1.85 * envelope;
        }

        let solar_wave = (t * 0.035).sin() as f32;
        let base_solar = if solar_wave > 0.88 {
            1.0 + 3.5 * ((solar_wave - 0.88) / 0.12)
        } else {
            1.0 + 0.15 * (t * 0.11).cos().abs() as f32
        };
        self.solar_flux_index =
            base_solar + if self.cme_storm_active { 2.6 } else { 0.0 };

        let meteor_wave = (t * 0.019 + 1.2).sin() as f32;
        self.micrometeorite_flux = if meteor_wave > 0.95 {
            (meteor_wave - 0.95) / 0.05
        } else {
            0.0
        };

        let cycle_id = ((t - 418_240.0) / 22.0).floor() as i32;
        if cycle_id > self.last_quake_cycle_id {
            self.last_quake_cycle_id = cycle_id;
            let angle = ((cycle_id as f64 * 2.39996) % std::f64::consts::TAU) as f32;
            let rad = 12.0 + ((cycle_id as f64 * 17.3).sin().abs() as f32) * 32.0;
            self.active_quake = SeismicEvent {
                origin_time_sec: t,
                epicenter_x_km: rad * angle.cos(),
                epicenter_y_km: rad * angle.sin(),
                magnitude: if anomaly_stage >= 2 { 0.95 } else { 0.78 },
                is_artificial: anomaly_stage >= 2,
            };
        }

        let since_origin = self.since_quake_sec();
        self.seismic_activity = if since_origin < 14.0 {
            self.active_quake.magnitude * (-since_origin * 0.25).exp()
        } else {
            0.02
        };
    }
}