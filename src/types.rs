use serde::{Deserialize, Serialize};

pub const FFT_SIZE: usize = 256;
pub const WATERFALL_ROWS: usize = 88;
/// Width of the receiver band. The spectrum shows 0 to this.
pub const BAND_MHZ: f32 = 30.0;
/// Showing a band needs twice its width in samples (Nyquist).
pub const SAMPLE_RATE_MHZ: f32 = 2.0 * BAND_MHZ;
pub const FOLD_BINS: usize = 64;
pub const SCOPE_TRAIL_LEN: usize = 480;
/// The newest part of the trail, drawn bright. The rest is afterglow.
pub const SCOPE_BRIGHT_LEN: usize = 160;
pub const SEARCH_DM_BINS: usize = 32;
pub const SEARCH_P_BINS: usize = 32;
pub const UV_GRID_SIZE: usize = 32;
pub const SEISMIC_LEN: usize = 220;
pub const COSMO_BINS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstrumentMode {
    VlfRadioArray,
    Seismometer,
    TransitPhotometer,
    PolarizationScope,
    BlindSearchMatrix,
    InterferometerUv,
    Cosmology21Cm,
    RoverTelemetry,
    FrameInspector,
    AstrometryClock,
    CommsUplink,
    LiveSky,
    PulsarAtlas,
    Decoder,
    Archive,
}

impl InstrumentMode {
    pub fn from_hotkey_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(Self::VlfRadioArray),
            1 => Some(Self::Seismometer),
            2 => Some(Self::TransitPhotometer),
            3 => Some(Self::PolarizationScope),
            4 => Some(Self::BlindSearchMatrix),
            5 => Some(Self::InterferometerUv),
            6 => Some(Self::Cosmology21Cm),
            7 => Some(Self::RoverTelemetry),
            8 => Some(Self::FrameInspector),
            9 => Some(Self::AstrometryClock),
            10 => Some(Self::CommsUplink),
            11 => Some(Self::LiveSky),
            12 => Some(Self::PulsarAtlas),
            13 => Some(Self::Decoder),
            14 => Some(Self::Archive),
            _ => None,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct SeismicEvent {
    pub origin_time_sec: f64,
    pub epicenter_x_km: f32,
    pub epicenter_y_km: f32,
    pub magnitude: f32,
    pub is_artificial: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct FacilityState {
    pub battery_wh: f32,
    pub battery_capacity_wh: f32,
    pub net_power_w: f32,
    pub generation_w: f32,
    pub load_w: f32,
    pub bay_temp_k: f32,
    pub radiators_deployed: bool,
    pub radiator_health_pct: f32,
    pub storage_mb: f32,
    pub storage_capacity_mb: f32,
    pub transmitted_mb: f32,
    pub transmitting: bool,
    pub optical_dust_pct: f32,
}

impl FacilityState {
    pub fn new() -> Self {
        Self {
            battery_wh: 2400.0,
            battery_capacity_wh: 3000.0,
            net_power_w: 0.0,
            generation_w: 480.0,
            load_w: 390.0,
            bay_temp_k: 291.0,
            radiators_deployed: true,
            radiator_health_pct: 100.0,
            storage_mb: 14.0,
            storage_capacity_mb: 512.0,
            transmitted_mb: 0.0,
            transmitting: false,
            optical_dust_pct: 8.0,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct InstrumentState {
    pub mode: InstrumentMode,
    pub target_ra: f32,
    pub target_dec: f32,
    pub actual_ra: f32,
    pub actual_dec: f32,
    pub libration_ra_offset: f32,
    pub libration_dec_offset: f32,
    pub libration_comp_enabled: bool,
    pub bfo_freq_mhz: f32,
    pub gain_db: f32,
    pub integration_alpha: f32,
    pub dedispersion_dm: f32,
    pub cryo_temp_k: f32,
    pub cryo_active: bool,
    pub high_voltage_enabled: bool,
    pub beamwidth_deg: f32,
    pub crt_scanlines: bool,
    /// Bright things on the tube spill a little light.
    #[serde(default = "on")]
    pub crt_glow: bool,
    /// Keeps the picture still: no tearing, static, blinking or warming up.
    #[serde(default)]
    pub crt_steady: bool,
    /// What colour the tube glows.
    #[serde(default)]
    pub crt_phosphor: crate::theme::Phosphor,
    pub crt_persistence: f32,
    pub array_nodes_online: [bool; 5],
    pub array_node_health: [f32; 5],
    pub operator_est_epicenter: [f32; 2],
    // Star-Tracker & Rubidium Clock Calibration State
    pub tracker_bias_ra_deg: f32,
    pub tracker_bias_dec_deg: f32,
    pub rb_clock_drift_us: f32,
    pub rb_clock_rate_us_s: f32,
}

/// For settings missing from older saves.
fn on() -> bool {
    true
}

impl InstrumentState {
    pub fn new() -> Self {
        Self {
            mode: InstrumentMode::VlfRadioArray,
            target_ra: 53.24,
            target_dec: 54.57,
            actual_ra: 53.24,
            actual_dec: 54.57,
            libration_ra_offset: 0.0,
            libration_dec_offset: 0.0,
            libration_comp_enabled: false,
            bfo_freq_mhz: 14.2,
            gain_db: 18.0,
            integration_alpha: 0.35,
            dedispersion_dm: 26.76,
            cryo_temp_k: 4.2,
            cryo_active: true,
            high_voltage_enabled: true,
            beamwidth_deg: 12.0,
            crt_scanlines: true,
            crt_glow: true,
            crt_steady: false,
            crt_phosphor: Default::default(),
            crt_persistence: 0.88,
            array_nodes_online: [true; 5],
            array_node_health: [100.0, 100.0, 74.0, 100.0, 88.0],
            operator_est_epicenter: [0.0, 0.0],
            tracker_bias_ra_deg: 0.42,
            tracker_bias_dec_deg: -0.31,
            rb_clock_drift_us: 14.5,
            rb_clock_rate_us_s: 0.38,
        }
    }

    pub fn angular_separation(&self, ra: f32, dec: f32) -> f32 {
        let mut dra_deg = (self.actual_ra - ra).abs();
        if dra_deg > 180.0 {
            dra_deg = 360.0 - dra_deg;
        }
        let dra = dra_deg.to_radians();
        let ddec = (self.actual_dec - dec).to_radians();
        (dra * dra + ddec * ddec).sqrt().to_degrees()
    }
}