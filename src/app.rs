use crate::anomaly::{AnomalyProfile, SEARCH_RADIUS_DEG};
use crate::audio::{spawn_audio_stream, AudioBridge, UiSoundCue};
use crate::campaign::{
    AnomalyEngine, CampaignManager, CommsSystem, FrameProgress, SaveSnapshot,
};
use crate::instruments::{
    BlindSearchMatrix, CosmologyPipeline, FoldAnalyzer, FrameInspector, InterferometerSystem,
    QuarantineResult, RoverState, RFI_LIMIT,
};
use crate::commands;
use crate::earthquakes::{Earthquakes, MIN_MAGNITUDE};
use crate::live_view::{ago, LiveViewState};
use crate::live_feeds::{spawn_live_feed_poller, LiveFeedSnapshot};
use crate::observatory::{daedalus_sun_report, flare_class, unix_now, Feed, Observatory, Quake};
use crate::truth::{phase_at, UniverseTruth};
use crate::tutorial::{StepAction, Tutorial, STEPS};
use crate::types::{
    FacilityState, InstrumentMode, InstrumentState, BAND_MHZ, COSMO_BINS, FFT_SIZE,
    SAMPLE_RATE_MHZ, SCOPE_TRAIL_LEN, SEARCH_DM_BINS, SEARCH_P_BINS, SEISMIC_LEN, UV_GRID_SIZE,
    WATERFALL_ROWS,
};
use eframe::egui;
use egui::{Color32, FontId, Key, Pos2, Rect, RichText, Stroke, Vec2};
use egui_plot::{Line, Plot, PlotPoints};
use rand::rngs::StdRng;
use rand::SeedableRng;
use rand_distr::{Distribution, Normal};
use rustfft::{num_complex::Complex, FftPlanner};
use std::collections::VecDeque;
use std::f32::consts::PI;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// The search matrix reads about 1 on empty sky and 10+ with a source centred.
const AUTOLOCK_MIN_SNR: f32 = 2.0;

pub struct LunarTerminalApp {
    pub truth: UniverseTruth,
    pub facility: FacilityState,
    pub inst: InstrumentState,
    pub fold: FoldAnalyzer,
    pub blind_search: BlindSearchMatrix,
    pub interferometer: InterferometerSystem,
    pub cosmo: CosmologyPipeline,
    pub rover: RoverState,
    pub inspector: FrameInspector,
    pub comms: CommsSystem,
    pub campaign: CampaignManager,
    pub anomaly: AnomalyEngine,
    pub audio_bridge: Arc<AudioBridge>,
    _audio_stream: Option<cpal::Stream>,
    pub audio_enabled: bool,
    pub audio_volume: f32,
    pub live_feeds: Arc<Mutex<LiveFeedSnapshot>>,
    pub use_live_data: bool,
    pub observatory: Observatory,
    pub live_view: LiveViewState,
    flare_alert_active: bool,
    pub earthquakes: Earthquakes,
    quakes_summarised: bool,
    pub live_status_banner: String,
    pub rng: StdRng,
    pub fft_planner: FftPlanner<f32>,
    pub latest_spectrum_db: Vec<f32>,
    pub waterfall_history: VecDeque<Vec<f32>>,
    pub seismic_vaults: [VecDeque<f32>; 3],
    pub photometer_buffer: VecDeque<f32>,
    pub scope_trail: VecDeque<[f32; 2]>,
    pub logs: VecDeque<String>,
    pub cmd_input: String,
    pub last_frame_time: f64,
    pub show_debrief_modal: bool,
    pub tutorial: Tutorial,
    focus_cmd: bool,
    meteors_held: bool,
    rfi_alert_active: bool,
    cryo_alert_active: bool,
    low_power_alert_active: bool,
    /// Whether the Sun was up last frame, to announce sunrise and sunset.
    was_day: Option<bool>,
    debrief_path: PathBuf,
}

/// Steady power from the isotope generator, day and night.
const ISOTOPE_POWER_W: f32 = 360.0;
/// Solar panels in full sunlight.
const SOLAR_POWER_W: f32 = 240.0;

impl LunarTerminalApp {
    const VAULT_COORDS_KM: [[f32; 2]; 3] = [[0.0, 32.0], [-30.0, -14.0], [28.0, -18.0]];

    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let audio_bridge = AudioBridge::new();
        let audio_stream = spawn_audio_stream(audio_bridge.clone());
        let anomaly =
            AnomalyProfile::random(&mut rand::thread_rng(), &UniverseTruth::catalogued_positions());
        let app = Self::build(audio_bridge, audio_stream, spawn_live_feed_poller(), anomaly);
        app.observatory.start();
        app
    }

    fn build(
        audio_bridge: Arc<AudioBridge>,
        audio_stream: Option<cpal::Stream>,
        live_feeds: Arc<Mutex<LiveFeedSnapshot>>,
        anomaly: AnomalyProfile,
    ) -> Self {
        let audio_available = audio_stream.is_some();

        let comms = CommsSystem::new(&anomaly);
        let mut truth = UniverseTruth::new(anomaly);
        if let Ok(dur) = SystemTime::now().duration_since(UNIX_EPOCH) {
            truth.mission_time_sec = dur.as_secs_f64();
        }

        let mut logs = VecDeque::with_capacity(180);
        logs.push_back("[00:00:01] LUNA-FARSIDE STATION // CRATER DAEDALUS TERMINAL v8.8".into());
        logs.push_back("[00:00:02] HOTKEYS: F1..F12 SWITCH INSTRUMENTS | ENTER SUBMIT CMD".into());
        if audio_available {
            logs.push_back("[00:00:02] CPAL BFO & PROCEDURAL CRT AUDIO SYNTH ONLINE".into());
        } else {
            logs.push_back("[00:00:02] WARN: NO AUDIO DEVICE — VISUAL TELEMETRY MODE".into());
        }
        logs.push_back(
            "[00:00:03] LIVE UPLINK ARMED (NOAA SWPC RTSW + USGS SEISMIC + CELESTRAK LRO)".into(),
        );

        logs.push_back(format!(
            "[00:00:04] SUN AT DAEDALUS: {}",
            daedalus_sun_report(truth.sun_time())
        ));

        let mut waterfall_history = VecDeque::with_capacity(WATERFALL_ROWS);
        for _ in 0..WATERFALL_ROWS {
            waterfall_history.push_back(vec![-110.0; FFT_SIZE / 2]);
        }

        let mut seismic_vaults = [
            VecDeque::with_capacity(SEISMIC_LEN),
            VecDeque::with_capacity(SEISMIC_LEN),
            VecDeque::with_capacity(SEISMIC_LEN),
        ];
        for v in &mut seismic_vaults {
            for _ in 0..SEISMIC_LEN {
                v.push_back(0.0);
            }
        }

        let mut photometer_buffer = VecDeque::with_capacity(200);
        for _ in 0..200 {
            photometer_buffer.push_back(1.0);
        }

        let mut scope_trail = VecDeque::with_capacity(SCOPE_TRAIL_LEN);
        for _ in 0..SCOPE_TRAIL_LEN {
            scope_trail.push_back([0.0, 0.0]);
        }

        Self {
            truth,
            facility: FacilityState::new(),
            inst: InstrumentState::new(),
            fold: FoldAnalyzer::new(),
            blind_search: BlindSearchMatrix::new(),
            interferometer: InterferometerSystem::new(),
            cosmo: CosmologyPipeline::new(),
            rover: RoverState::new(),
            inspector: FrameInspector::new(),
            comms,
            campaign: CampaignManager::new(),
            anomaly: AnomalyEngine::new(),
            audio_bridge,
            _audio_stream: audio_stream,
            audio_enabled: true,
            audio_volume: 0.25,
            live_feeds,
            use_live_data: true,
            observatory: Observatory::idle(),
            live_view: LiveViewState::new(),
            flare_alert_active: false,
            earthquakes: Earthquakes::default(),
            quakes_summarised: false,
            live_status_banner: "POLLING NOAA SWPC, USGS & CELESTRAK LRO...".into(),
            rng: StdRng::seed_from_u64(19790720),
            fft_planner: FftPlanner::new(),
            latest_spectrum_db: vec![-110.0; FFT_SIZE / 2],
            waterfall_history,
            seismic_vaults,
            photometer_buffer,
            scope_trail,
            logs,
            cmd_input: String::new(),
            last_frame_time: 0.0,
            show_debrief_modal: false,
            tutorial: Tutorial::start(),
            focus_cmd: false,
            meteors_held: true,
            rfi_alert_active: false,
            cryo_alert_active: false,
            low_power_alert_active: false,
            was_day: None,
            debrief_path: "daedalus_debrief.txt".into(),
        }
    }

    pub fn push_log(&mut self, msg: &str) {
        let t = self.truth.mission_time_sec as u64;
        let h = (t / 3600) % 24;
        let m = (t / 60) % 60;
        let s = t % 60;
        if self.logs.len() >= 180 {
            self.logs.pop_front();
        }
        self.logs
            .push_back(format!("[{:02}:{:02}:{:02}] {}", h, m, s, msg));
    }

    fn switch_mode(&mut self, mode: InstrumentMode) {
        if self.inst.mode != mode {
            self.inst.mode = mode;
            self.audio_bridge.trigger_cue(UiSoundCue::ModeSwitch);
        }
    }

    fn apply_live_feeds(&mut self) {
        if !self.use_live_data {
            self.live_status_banner = "SYNTHETIC EPHEMERIS (LIVE FEED DISABLED)".into();
            return;
        }

        let snap = {
            let mut guard = self.live_feeds.lock().unwrap();
            guard.propagate_lro_pass();
            if guard.lro_connected {
                self.truth.l2_relay_elevation_deg =
                    self.truth.l2_relay_elevation_deg.max(guard.lro_elevation_deg);
            }
            guard.clone()
        };

        self.live_status_banner = snap.status_line.clone();

        if !snap.connected {
            return;
        }

        self.truth.cme_plasma_density_cm3 = snap.proton_density_cm3.max(0.5);
        self.truth.cme_faraday_rm =
            (snap.proton_density_cm3 * snap.imf_bz_nt.abs() * 0.035).clamp(0.0, 4.5);
        self.truth.cme_storm_active = snap.imf_bz_nt < -7.5 || snap.proton_density_cm3 > 20.0;
        if self.truth.cme_storm_active {
            self.truth.cme_eta_sec = 0.0;
            self.truth.solar_flux_index =
                (1.2 + (snap.proton_density_cm3 / 12.0) + (snap.imf_bz_nt.abs() / 6.0)).min(6.0);
        } else {
            self.truth.solar_flux_index = (1.0 + (snap.proton_density_cm3 / 35.0)).clamp(1.0, 2.2);
        }
    }

    /// Strong flares on the real Sun raise the receiver's noise.
    fn apply_real_flares(&mut self) {
        let flux = self
            .use_live_data
            .then(|| self.observatory.data.lock().unwrap().current_xray())
            .flatten()
            .unwrap_or(0.0);
        if flux < 1e-5 {
            self.flare_alert_active = false;
            return;
        }
        // M1 gives 2.6 and X1 gives 4.6
        let noise = (2.6 + 2.0 * (flux / 1e-5).log10() as f32).min(6.0);
        self.truth.solar_flux_index = self.truth.solar_flux_index.max(noise);
        if !self.flare_alert_active {
            self.flare_alert_active = true;
            self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
            self.push_log(&format!(
                "ALERT: REAL {} SOLAR FLARE IN PROGRESS — {}. SEE IT ON F12",
                flare_class(flux),
                if self.truth.is_day() {
                    "RECEIVER NOISE IS UP"
                } else {
                    "BUT IT IS NIGHT HERE, SO THE MOON SHIELDS YOU"
                }
            ));
        }
    }

    /// Real earthquakes of the last day that are strong enough to show, biggest first.
    fn strong_quakes(&self) -> Vec<Quake> {
        let now = unix_now();
        let mut quakes = self.observatory.data.lock().unwrap().quakes.clone();
        quakes.retain(|q| q.magnitude >= MIN_MAGNITUDE && now - q.unix_sec < 86_400.0);
        quakes.sort_by(|a, b| b.magnitude.total_cmp(&a.magnitude));
        quakes
    }

    fn announce_earthquakes(&mut self) {
        if !self.use_live_data {
            return;
        }
        let quakes = self.strong_quakes();
        let news = self.earthquakes.notice(&quakes, unix_now());
        if let (false, Some(q)) = (self.quakes_summarised, quakes.first()) {
            self.quakes_summarised = true;
            self.push_log(&format!(
                "USGS: {} REAL EARTHQUAKES OF M{MIN_MAGNITUDE}+ IN THE LAST DAY, STRONGEST M{:.1}. REPLAY THEM ON F2",
                quakes.len(),
                q.magnitude
            ));
        }
        for q in news {
            if q.magnitude >= 6.0 {
                self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
            }
            self.push_log(&format!(
                "USGS: REAL M{:.1} EARTHQUAKE, {} ({}) — WATCH F2 FOR A SLOW SWELL",
                q.magnitude,
                q.place.to_uppercase(),
                ago(unix_now() - q.unix_sec).to_uppercase()
            ));
        }
    }

    /// Announces sunrise and sunset. At night the Moon blocks the Sun's radio noise.
    fn apply_day_and_night(&mut self) {
        let day = self.truth.is_day();
        if !day {
            self.truth.solar_flux_index = 1.0;
        }
        if self.was_day.replace(day).is_some_and(|before| before != day) {
            self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
            self.push_log(if day {
                "SUNRISE AT DAEDALUS: SOLAR POWER IS BACK. EXPECT HEAT AND SOLAR RADIO NOISE"
            } else {
                "SUNSET AT DAEDALUS: NO SOLAR POWER, BUT THE SKY IS COLD AND RADIO-QUIET. SWITCH OFF WHAT YOU DON'T NEED"
            });
        }
    }

    pub fn save_state_json(&mut self, path: &str) {
        let snap = SaveSnapshot {
            truth: UniverseTruth {
                mission_time_sec: self.truth.mission_time_sec,
                sources: Vec::new(),
                quasars: Vec::new(),
                solar_flux_index: self.truth.solar_flux_index,
                solar_illumination: self.truth.solar_illumination,
                sun_deg: self.truth.sun_deg,
                sun_lead_sec: self.truth.sun_lead_sec,
                sun_simulated: self.truth.sun_simulated,
                seismic_activity: self.truth.seismic_activity,
                l2_relay_elevation_deg: self.truth.l2_relay_elevation_deg,
                micrometeorite_flux: self.truth.micrometeorite_flux,
                cme_eta_sec: self.truth.cme_eta_sec,
                cme_storm_active: self.truth.cme_storm_active,
                cme_plasma_density_cm3: self.truth.cme_plasma_density_cm3,
                cme_faraday_rm: self.truth.cme_faraday_rm,
                active_quake: self.truth.active_quake.clone(),
                last_quake_cycle_id: self.truth.last_quake_cycle_id,
                anomaly: self.truth.anomaly.clone(),
            },
            facility: self.facility.clone(),
            inst: self.inst.clone(),
            cosmo: CosmologyPipeline {
                fg_spectral_index: self.cosmo.fg_spectral_index,
                fg_gain_scale: self.cosmo.fg_gain_scale,
                integrated_hours: self.cosmo.integrated_hours,
                rfi_contamination: self.cosmo.rfi_contamination,
                raw_sky_k: Vec::new(),
                residual_mk: Vec::new(),
                trough_snr: self.cosmo.trough_snr,
            },
            comms: self.comms.clone(),
            campaign: self.campaign.clone(),
            anomaly: self.anomaly.clone(),
            fold_period_sec: self.fold.fold_period_sec,
            logs: self.logs.iter().cloned().collect(),
            rover: self.rover.clone(),
            frames: FrameProgress {
                next_id: self.inspector.next_id,
                spoof_detected: self.inspector.spoof_detected_count,
                quarantined: self.inspector.quarantined_count,
            },
            tutorial: self.tutorial.clone(),
        };

        match serde_json::to_string_pretty(&snap) {
            Ok(json) => match fs::write(path, json) {
                Ok(_) => {
                    self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
                    self.push_log(&format!("SYS: STATE SERIALIZED TO '{}'", path));
                }
                Err(e) => self.push_log(&format!("ERR: SAVE FAILED ({})", e)),
            },
            Err(e) => self.push_log(&format!("ERR: JSON ENCODE FAILED ({})", e)),
        }
    }

    pub fn load_state_json(&mut self, path: &str) {
        match fs::read_to_string(path) {
            Ok(content) => match serde_json::from_str::<SaveSnapshot>(&content) {
                Ok(mut snap) => {
                    snap.truth.sources = UniverseTruth::sources_with(&snap.truth.anomaly);
                    snap.truth.quasars = UniverseTruth::default_quasars();
                    self.truth = snap.truth;
                    self.truth.set_sun(unix_now(), None);
                    self.was_day = None;
                    self.earthquakes.playing = None;
                    self.facility = snap.facility;
                    self.inst = snap.inst;
                    self.cosmo = snap.cosmo;
                    self.comms = snap.comms;
                    self.campaign = snap.campaign;
                    self.anomaly = snap.anomaly;
                    self.fold.fold_period_sec = snap.fold_period_sec;
                    self.fold.reset();
                    self.logs = snap.logs.into_iter().collect();
                    self.rover = snap.rover;
                    self.tutorial = snap.tutorial;
                    self.inspector = FrameInspector::new();
                    self.inspector.next_id = snap.frames.next_id.max(self.inspector.next_id);
                    self.inspector.spoof_detected_count = snap.frames.spoof_detected;
                    self.inspector.quarantined_count = snap.frames.quarantined;
                    self.rfi_alert_active = false;
                    self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
                    self.push_log(&format!("SYS: RESTORED SESSION SNAPSHOT FROM '{}'", path));
                }
                Err(e) => self.push_log(&format!("ERR: INVALID SAVE FORMAT ({})", e)),
            },
            Err(e) => self.push_log(&format!("ERR: CANNOT READ '{}' ({})", path, e)),
        }
    }

    pub fn export_mission_log(&mut self, path: &str) {
        let mut out = String::new();
        out.push_str("====================================================================\n");
        out.push_str("DAEDALUS-01 // LUNAR FAR-SIDE OBSERVATORY TELEMETRY & MISSION LOG\n");
        out.push_str("====================================================================\n");
        out.push_str(&format!(
            "MET: {:.1}s | CHAPTER: {}/4 | ANOMALY STAGE: {} | UPLINKS: {}/3\n",
            self.truth.mission_time_sec,
            self.campaign.chapter,
            self.anomaly.stage,
            self.comms.uplink_verified_count,
        ));
        out.push_str("--------------------------------------------------------------------\n");
        for line in &self.logs {
            out.push_str(line);
            out.push('\n');
        }
        match fs::write(path, out) {
            Ok(_) => {
                self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
                self.push_log(&format!("SYS: MISSION LOG EXPORTED TO '{}'", path));
            }
            Err(e) => self.push_log(&format!("ERR: LOG EXPORT FAILED ({})", e)),
        }
    }

    fn update_facility(&mut self, dt: f32) {
        let dust_loss = (self.facility.optical_dust_pct / 100.0) * 0.35;
        self.facility.generation_w = ISOTOPE_POWER_W + SOLAR_POWER_W * self.truth.solar_illumination * (1.0 - dust_loss);
        self.facility.optical_dust_pct = (self.facility.optical_dust_pct + 0.08 * dt).min(65.0);

        let mut load = 95.0;
        if self.inst.cryo_active {
            load += 175.0;
        }
        if self.inst.high_voltage_enabled {
            load += 130.0;
        }
        if self.inst.libration_comp_enabled {
            load += 40.0;
        }
        if self.facility.transmitting {
            load += 145.0;
        }
        self.facility.load_w = load;
        self.facility.net_power_w = self.facility.generation_w - self.facility.load_w;

        self.facility.battery_wh = (self.facility.battery_wh
            + (self.facility.net_power_w * dt * 60.0) / 3600.0)
            .clamp(0.0, self.facility.battery_capacity_wh);

        let net = self.facility.net_power_w;
        if self.facility.battery_wh <= 1.0 && net < 0.0 {
            self.inst.high_voltage_enabled = false;
            self.facility.transmitting = false;
            if !self.anomaly.brownout_alert_active {
                self.anomaly.brownout_alert_active = true;
                self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
                self.push_log("CRIT: BATTERY DEPLETED — AUTOMATIC LOAD SHEDDING (HV & TX ISOLATED)");
                self.push_log("POWER: SWITCH THE CRYOCOOLER OFF TOO AND THE BATTERY WILL RECHARGE FASTER");
            }
        } else if self.facility.battery_wh > 600.0 && self.anomaly.brownout_alert_active {
            self.anomaly.brownout_alert_active = false;
            self.push_log("POWER: BATTERY BACK TO 20% — YOU CAN SWITCH THE COOLER AND HV ON AGAIN");
        }
        if self.facility.battery_wh < 750.0 && net < 0.0 && !self.facility.transmitting {
            if !self.low_power_alert_active && !self.anomaly.brownout_alert_active {
                self.low_power_alert_active = true;
                self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
                // One minute of play uses an hour of battery.
                self.push_log(&format!(
                    "WARN: BATTERY LOW, EMPTY IN ABOUT {:.0} MIN — SWITCH OFF PREAMP HV WHEN YOU ARE NOT OBSERVING",
                    (self.facility.battery_wh / -net).max(1.0)
                ));
            }
        } else if self.facility.battery_wh > 1000.0 {
            self.low_power_alert_active = false;
        }

        if self.truth.micrometeorite_flux > 0.25 && self.facility.radiators_deployed {
            self.facility.radiator_health_pct =
                (self.facility.radiator_health_pct - 2.2 * self.truth.micrometeorite_flux * dt)
                    .max(15.0);
        }

        // Sunlit ground bakes the bay; at night it loses heat to the sky.
        let outside_heat_w = if self.truth.is_day() {
            40.0 * self.truth.sun_deg.to_radians().sin()
        } else {
            -70.0
        };
        let heat_in_w = self.facility.load_w * 0.85 + outside_heat_w;
        let radiator_eff = if self.facility.radiators_deployed {
            (self.facility.radiator_health_pct / 100.0) * 520.0
        } else {
            65.0
        };
        let d_temp = ((heat_in_w - radiator_eff) * 0.018) * dt;
        self.facility.bay_temp_k = (self.facility.bay_temp_k + d_temp).clamp(265.0, 345.0);

        let bay_thermal_penalty = ((self.facility.bay_temp_k - 312.0).max(0.0)) * 0.45;
        if self.inst.cryo_active {
            let target_cryo = 4.2 + bay_thermal_penalty;
            self.inst.cryo_temp_k += (target_cryo - self.inst.cryo_temp_k) * 0.8 * dt;
        } else {
            self.inst.cryo_temp_k = (self.inst.cryo_temp_k + 2.4 * dt).min(78.0);
        }

        if self.inst.high_voltage_enabled {
            self.facility.storage_mb =
                (self.facility.storage_mb + 0.45 * dt).min(self.facility.storage_capacity_mb);
        }

        // Queued replies go out by themselves when the relay rises.
        if self.comms.pending_uplink_reply.is_some()
            && !self.facility.transmitting
            && self.truth.l2_relay_elevation_deg > 0.0
        {
            self.facility.transmitting = true;
            self.push_log("COMMS: RELAY IN VIEW — SENDING QUEUED REPLY");
        }

        if self.facility.transmitting {
            if self.truth.l2_relay_elevation_deg <= 0.0 {
                self.facility.transmitting = false;
                self.push_log("WARN: L2/LRO RELAY OCCULTED BELOW HORIZON — DOWNLINK ABORTED");
            } else if self.facility.storage_mb <= 0.05 && self.comms.pending_uplink_reply.is_none() {
                self.facility.storage_mb = 0.0;
                self.facility.transmitting = false;
                self.push_log("INFO: TELEMETRY BUFFER EMPTY — ORBITAL DOWNLINK COMPLETE");
            } else {
                let tx_rate_mb_s =
                    4.5 * (self.truth.l2_relay_elevation_deg / 45.0).clamp(0.25, 1.0);
                let sent = (tx_rate_mb_s * dt).min(self.facility.storage_mb);
                self.facility.storage_mb -= sent;
                self.facility.transmitted_mb += sent;

                if let Some(code) = self.comms.pending_uplink_reply.take() {
                    let mut matched_title = None;
                    for d in &mut self.comms.directives {
                        if d.received && d.decrypted && !d.replied && d.auth_code == code {
                            d.replied = true;
                            matched_title = Some((d.id.clone(), d.title.clone()));
                            break;
                        }
                    }
                    if let Some((id, title)) = matched_title {
                        self.comms.uplink_verified_count += 1;
                        self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
                        self.push_log(&format!(
                            "COMMS [UPLINK ACK]: EARTH HOUSTON VERIFIED {} ({}) // AUTH {}",
                            id, title, code
                        ));
                    } else {
                        self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
                        self.push_log(&format!(
                            "COMMS [UPLINK REJECT]: INVALID OR UNLOCKED AUTH TOKEN '{}'",
                            code
                        ));
                    }
                }
            }
        }
    }

    fn update_events_and_anomalies(&mut self, dt: f32) {
        if self.truth.l2_relay_elevation_deg > 4.0 {
            if !self.comms.directives[1].received && self.campaign.chapter >= 2 {
                self.comms.directives[1].received = true;
                self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
                self.push_log(
                    "COMMS [INCOMING L2]: ENCRYPTED DIRECTIVE DIR-104 RECEIVED — OPEN F11 OR TYPE 'DECRYPT'",
                );
            }
            if self.anomaly.stage >= 2 && !self.comms.directives[2].received {
                self.comms.directives[2].received = true;
                self.comms.cipher_key_unlocked = true;
                self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
                self.push_log(
                    "COMMS [PRIORITY L2]: OMEGA-CIPHER KEY & DIRECTIVE DIR-109 RECEIVED — OPEN F11 OR TYPE 'DECRYPT'",
                );
            }
        }

        if self.truth.cme_storm_active && !self.anomaly.cme_alert_active {
            self.anomaly.cme_alert_active = true;
            self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
            self.push_log(&format!(
                "SPACE-WX [CME SHOCK IMPACT]: PLASMA DENSITY {:.1} cm^-3 | FARADAY RM +{:.2} rad/m^2",
                self.truth.cme_plasma_density_cm3, self.truth.cme_faraday_rm
            ));
        } else if !self.truth.cme_storm_active {
            self.anomaly.cme_alert_active = false;
        }

        if self.truth.solar_flux_index > 2.4 && !self.anomaly.solar_alert_active {
            self.anomaly.solar_alert_active = true;
            self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
            self.push_log("ALERT: TYPE-III SOLAR RADIO BURST DETECTED — VLF NOISE FLOOR ELEVATED");
        } else if self.truth.solar_flux_index < 1.5 {
            self.anomaly.solar_alert_active = false;
        }

        if self.truth.micrometeorite_flux > 0.2 && !self.anomaly.meteor_alert_active {
            self.anomaly.meteor_alert_active = true;
            self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
            self.push_log(
                "ALERT: MICROMETEORITE FLUX SPIKE — RECOMMEND 'RADIATOR RETRACT' TO PREVENT DAMAGE",
            );
        } else if self.truth.micrometeorite_flux <= 0.05 {
            self.anomaly.meteor_alert_active = false;
        }

        let target = self.truth.anomaly.clone();
        let sep_anom = self.inst.angular_separation(target.ra_deg, target.dec_deg);
        let on_target =
            sep_anom < 5.5 && self.inst.high_voltage_enabled && self.inst.cryo_temp_k < 10.0;
        let dm_locked = (self.inst.dedispersion_dm - target.dm).abs() < 6.0;
        let fold_locked =
            (self.fold.fold_period_sec - target.period_sec).abs() < 0.025 && self.fold.is_locked();

        if on_target {
            self.anomaly.lock_dwell_sec += dt;
            if self.anomaly.stage == 0 && self.anomaly.lock_dwell_sec > 2.5 {
                self.anomaly.stage = 1;
                self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
                self.push_log(&format!(
                    "EVENT [STAGE 1]: UNKNOWN CARRIER DETECTED AT RA {:.2} DEC {:.2} — MARKED ON SKY MAP",
                    target.ra_deg, target.dec_deg
                ));
                self.push_log(
                    "ANALYSIS: READ ITS FREQUENCY OFF THE [F1] SPECTRUM & TUNE 'BFO', THEN 'AUTOLOCK' AND HOLD FOR FOLD LOCK",
                );
            }

            if self.anomaly.stage >= 1 && dm_locked {
                self.anomaly.dedispersed_dwell_sec += dt;
                if fold_locked {
                    self.anomaly.fold_locked_dwell_sec += dt;
                }
                if self.anomaly.stage == 1 && self.anomaly.fold_locked_dwell_sec > 2.0 {
                    self.anomaly.stage = 2;
                    self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
                    self.push_log(&format!(
                        "EVENT [STAGE 2]: ANOMALY-09 PHASE LOCKED (DM {:.1} | P {:.4}s) — TIMING TOO STEADY TO BE NATURAL",
                        target.dm, target.period_sec
                    ));
                    self.push_log(
                        "WARNING: SEISMIC RESONANCE COUPLING & FRAME SPOOFING DETECTED — AUDIT FRAMES [F9]",
                    );
                }
            }
        }

        if self.anomaly.stage == 2
            && self.facility.transmitting
            && self.truth.l2_relay_elevation_deg > 0.0
        {
            self.anomaly.stage = 3;
            self.push_log(
                "EVENT [STAGE 3]: ANOMALY-09 TELEMETRY PACKET TRANSMITTED TO ORBITAL RELAY",
            );
        }

        let mut camp_logs: Vec<String> = Vec::new();
        self.campaign.evaluate(
            &self.inst,
            &self.fold,
            &self.cosmo,
            &self.comms,
            &self.inspector,
            self.anomaly.stage,
            &mut camp_logs,
        );
        if !camp_logs.is_empty() {
            self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
            for l in camp_logs {
                self.push_log(&l);
            }
            if self.campaign.campaign_complete {
                self.finish_debrief();
            }
        }
    }

    fn hint(&self) -> String {
        let a = &self.truth.anomaly;
        match self.campaign.chapter {
            1 => "TYPE 'GUIDE' FOR STEP-BY-STEP HELP WITH THIS CHAPTER".into(),
            2 => "ON F7 SET BETA 2.55 AND GAIN 1.00, THEN PRESS CLEAR BUFFER JUST AFTER THE RELAY SETS".into(),
            3 if !self.comms.directives[1].decrypted => {
                "TYPE 'DECRYPT' TO READ DIR-104. IT ARRIVES WHEN THE RELAY IS UP".into()
            }
            3 if self.anomaly.stage == 0 => {
                if self.inst.angular_separation(a.search_ra_deg, a.search_dec_deg)
                    > SEARCH_RADIUS_DEG + 10.0
                {
                    return format!(
                        "AIM AT THE SEARCH AREA FIRST: 'SLEW {:.0} {:.0}'",
                        a.search_ra_deg, a.search_dec_deg
                    );
                }
                let mut way = Vec::new();
                let (dra, ddec) = (a.ra_deg - self.inst.actual_ra, a.dec_deg - self.inst.actual_dec);
                if ddec.abs() > 2.0 {
                    way.push(if ddec > 0.0 { "HIGHER DEC (UP)" } else { "LOWER DEC (DOWN)" });
                }
                if dra.abs() > 2.0 {
                    way.push(if dra > 0.0 { "HIGHER RA (RIGHT)" } else { "LOWER RA (LEFT)" });
                }
                if way.is_empty() {
                    "YOU ARE ON TARGET: HOLD STILL WITH 'LIBCOMP ON'".into()
                } else {
                    format!("IT LIES TOWARD {}. F5 SNR RISES AS YOU GET CLOSER", way.join(" AND "))
                }
            }
            3 if self.anomaly.stage == 1 => format!(
                "AIM AT THE MARKER, TYPE 'BFO {:.0}', THEN 'AUTOLOCK', AND HOLD FOR ABOUT 15 SECONDS",
                a.freq_mhz
            ),
            3 => "TYPE 'REPLY SIGMA-42' TO REPORT WHAT YOU FOUND".into(),
            _ if self.campaign.campaign_complete => "MISSION COMPLETE. RESTART FOR A NEW ANOMALY".into(),
            _ => "QUARANTINE A CRC-ERR FRAME ON F9, REPAIR NODE 2 ('ROVER GOTO -310 390', THEN 'ROVER REPAIR'), THEN 'DECRYPT' AND 'REPLY OMEGA-00'".into(),
        }
    }

    fn finish_debrief(&mut self) {
        let report = self.campaign.generate_debrief(
            &self.truth,
            &self.facility,
            &self.inst,
            &self.cosmo,
            &self.comms,
            &self.inspector,
            self.anomaly.stage,
        );
        self.show_debrief_modal = true;
        let path = self.debrief_path.display().to_string();
        match fs::write(&self.debrief_path, report) {
            Ok(_) => self.push_log(&format!(
                "SYS: POST-MISSION DEBRIEFING GENERATED & SAVED TO '{}'",
                path
            )),
            Err(e) => self.push_log(&format!("ERR: DEBRIEF SAVE FAILED ({})", e)),
        }
    }

    pub fn update_simulation(&mut self, dt: f32) {
        self.truth.step(dt as f64, self.anomaly.stage);
        // No meteor showers until chapter 1 is done, and never start one halfway through.
        if self.campaign.chapter_completed[0] && self.truth.micrometeorite_flux == 0.0 {
            self.meteors_held = false;
        }
        if self.meteors_held {
            self.truth.micrometeorite_flux = 0.0;
        }
        self.apply_live_feeds();
        self.apply_real_flares();
        self.apply_day_and_night();
        self.announce_earthquakes();
        self.update_facility(dt);
        self.update_events_and_anomalies(dt);

        let mut rover_msg = None;
        self.rover.update(
            dt,
            &self.interferometer.node_xy_m,
            &mut self.inst,
            &mut self.facility,
            &mut rover_msg,
        );
        if let Some(m) = rover_msg {
            self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
            self.push_log(&m);
        }

        self.inspector
            .update(dt, &self.truth, self.anomaly.stage, &mut self.rng);
        self.cosmo
            .update(&self.inst, &self.truth, dt, &mut self.rng);

        if self.inst.cryo_temp_k >= 10.0 && !self.cryo_alert_active {
            self.cryo_alert_active = true;
            self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
            self.push_log(&format!(
                "CRIT: DETECTOR TOO WARM TO OBSERVE ({:.0} K) — BAY {:.0} K, RADIATORS {:.0}%: DEPLOY OR 'ROVER CLEAN' THEM",
                self.inst.cryo_temp_k, self.facility.bay_temp_k, self.facility.radiator_health_pct
            ));
        } else if self.inst.cryo_temp_k < 8.0 {
            self.cryo_alert_active = false;
        }

        let rfi_blocked = self.cosmo.rfi_contamination >= RFI_LIMIT;
        if rfi_blocked && !self.rfi_alert_active && self.campaign.chapter == 2 {
            self.rfi_alert_active = true;
            self.push_log(
                "COSMO: RELAY RFI HAS SWAMPED THE 21-CM BUFFER — PRESS 'CLEAR BUFFER' [F7] ONCE THE RELAY SETS",
            );
        } else if !rfi_blocked {
            self.rfi_alert_active = false;
        }

        let mut tutorial = std::mem::take(&mut self.tutorial);
        let finished = tutorial.update(self, dt);
        self.tutorial = tutorial;
        if finished {
            self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
            self.push_log("GUIDE: FIRST MISSION COMPLETE — YOUR NEXT GOAL IS IN YELLOW AT THE TOP. OPEN F7 TO BEGIN");
        }

        let t_base = self.truth.mission_time_sec;

        self.inst.rb_clock_drift_us += self.inst.rb_clock_rate_us_s * dt;
        self.inst.tracker_bias_ra_deg =
            (self.inst.tracker_bias_ra_deg + 0.004 * dt).clamp(-2.5, 2.5);
        self.inst.tracker_bias_dec_deg =
            (self.inst.tracker_bias_dec_deg - 0.003 * dt).clamp(-2.5, 2.5);

        self.inst.libration_ra_offset = (4.8 * (t_base * 0.07).sin() + 1.4 * (t_base * 0.19).cos()) as f32;
        self.inst.libration_dec_offset =
            (3.6 * (t_base * 0.055).cos() + 1.1 * (t_base * 0.14).sin()) as f32;

        let effective_target_ra = if self.inst.libration_comp_enabled {
            (self.inst.target_ra + self.inst.tracker_bias_ra_deg).rem_euclid(360.0)
        } else {
            (self.inst.target_ra + self.inst.libration_ra_offset + self.inst.tracker_bias_ra_deg)
                .rem_euclid(360.0)
        };
        let effective_target_dec = if self.inst.libration_comp_enabled {
            (self.inst.target_dec + self.inst.tracker_bias_dec_deg).clamp(-90.0, 90.0)
        } else {
            (self.inst.target_dec
                + self.inst.libration_dec_offset
                + self.inst.tracker_bias_dec_deg)
                .clamp(-90.0, 90.0)
        };

        let slew_rate = 12.0 * dt;
        let mut dra = effective_target_ra - self.inst.actual_ra;
        if dra > 180.0 {
            dra -= 360.0;
        } else if dra < -180.0 {
            dra += 360.0;
        }
        let ddec = effective_target_dec - self.inst.actual_dec;

        if dra.abs() > 0.01 {
            self.inst.actual_ra =
                (self.inst.actual_ra + dra.signum() * dra.abs().min(slew_rate)).rem_euclid(360.0);
        }
        if ddec.abs() > 0.01 {
            self.inst.actual_dec += ddec.signum() * ddec.abs().min(slew_rate);
        }

        let sky_noise_factor = self.truth.solar_flux_index.sqrt();
        let thermal_sigma = 0.12 * (self.inst.cryo_temp_k / 4.2).sqrt() * sky_noise_factor;
        let normal = Normal::new(0.0, thermal_sigma).unwrap();
        let gain_linear = 10.0_f32.powf(self.inst.gain_db / 20.0);

        let mut buffer: Vec<Complex<f32>> = Vec::with_capacity(FFT_SIZE);

        let mut best_audio_amp = 0.0_f32;
        let mut best_audio_period = 0.7145_f32;
        let mut best_audio_duty = 0.12_f32;
        let mut best_audio_pitch = 520.0_f32;

        let mut demod_power_accum = normal.sample(&mut self.rng).abs();
        let mut pol_x = normal.sample(&mut self.rng) * 0.45;
        let mut pol_y = normal.sample(&mut self.rng) * 0.45;

        for n in 0..FFT_SIZE {
            let sample_t = t_base + (n as f64) / (SAMPLE_RATE_MHZ as f64 * 1_000_000.0);
            let mut v = normal.sample(&mut self.rng);

            if self.inst.high_voltage_enabled {
                for src in &self.truth.sources {
                    let sep = self.inst.angular_separation(src.ra_deg, src.dec_deg);
                    let beam_gain = (-0.5 * (sep / self.inst.beamwidth_deg).powi(2)).exp();
                    if beam_gain > 0.02 {
                        let freq = src.base_freq_mhz.max(1.0);
                        let dm_residual = (src.dispersion_measure - self.inst.dedispersion_dm).abs();
                        let smear_factor = 1.0 / (1.0 + 0.04 * dm_residual);
                        let duty = (0.12 / smear_factor).min(0.95);

                        let phase = phase_at(t_base, src.period_sec);
                        let pulse_envelope = if phase < duty { smear_factor } else { 0.08 };

                        let carrier = (2.0 * PI * freq * (n as f32) / SAMPLE_RATE_MHZ).sin();
                        let wobble = (2.0 * PI * phase_at(sample_t, 4.0)).cos() * 0.15;
                        v += beam_gain * src.flux_jy * 0.18 * pulse_envelope * (carrier + wobble);

                        if n == 0 {
                            let freq_offset = (freq - self.inst.bfo_freq_mhz).abs();
                            let bfo_attenuation = (-0.5 * (freq_offset / 1.4).powi(2)).exp();
                            let audible_strength =
                                beam_gain * bfo_attenuation * (src.flux_jy / 5.0) * smear_factor;
                            demod_power_accum += audible_strength * pulse_envelope;

                            let wavelength_m = 299.792 / freq;
                            let total_rm = src.intrinsic_rm * 0.01 + self.truth.cme_faraday_rm;
                            let faraday_rot_rad = total_rm * wavelength_m * wavelength_m * 0.02;
                            let pa = t_base * src.pol_angle_rate as f64 + faraday_rot_rad as f64;
                            let mag = (audible_strength * (0.25 + pulse_envelope)).min(1.0);
                            pol_x += mag * pa.cos() as f32;
                            pol_y += mag * (pa * 1.618).sin() as f32;

                            if audible_strength > best_audio_amp {
                                best_audio_amp = audible_strength.min(1.0);
                                best_audio_period = src.period_sec;
                                best_audio_duty = duty;
                                best_audio_pitch = 340.0 + freq_offset * 260.0;
                            }
                        }
                    }
                }
            }

            buffer.push(Complex::new(v * gain_linear, 0.0));
        }

        let rb_clock_t = t_base + (self.inst.rb_clock_drift_us as f64 * 1e-6);
        self.fold.push_sample(rb_clock_t, demod_power_accum);
        self.blind_search
            .update(&self.inst, &self.truth, thermal_sigma, dt);
        self.interferometer
            .update(t_base, &self.inst, &self.truth);

        self.scope_trail.pop_front();
        self.scope_trail
            .push_back([pol_x.clamp(-1.0, 1.0), pol_y.clamp(-1.0, 1.0)]);

        let fft = self.fft_planner.plan_fft_forward(FFT_SIZE);
        fft.process(&mut buffer);

        let alpha = self.inst.integration_alpha.clamp(0.05, 1.0);
        let mut current_row = Vec::with_capacity(FFT_SIZE / 2);

        for k in 0..(FFT_SIZE / 2) {
            let mag = buffer[k].norm() / (FFT_SIZE as f32);
            let power_db = 20.0 * (mag.max(1e-7)).log10();
            let smoothed = self.latest_spectrum_db[k] * (1.0 - alpha) + power_db * alpha;
            self.latest_spectrum_db[k] = smoothed;
            current_row.push(smoothed);
        }

        self.waterfall_history.pop_back();
        self.waterfall_history.push_front(current_row);

        let vp_km_s = 4.2_f32;
        let vs_km_s = 2.4_f32;
        let since_origin = self.truth.since_quake_sec();
        let mut vault0_latest = 0.0_f32;
        let earth_swell = self.earthquakes.step(dt);

        for (idx, coords) in Self::VAULT_COORDS_KM.iter().enumerate() {
            let dx = coords[0] - self.truth.active_quake.epicenter_x_km;
            let dy = coords[1] - self.truth.active_quake.epicenter_y_km;
            let dist_km = (dx * dx + dy * dy).sqrt().max(1.0);

            let tp = dist_km / vp_km_s;
            let ts = dist_km / vs_km_s;
            let atten = 1.0 / (1.0 + dist_km * 0.025);

            let p_wave = if since_origin >= tp && since_origin < tp + 3.5 {
                let dt_p = since_origin - tp;
                self.truth.active_quake.magnitude
                    * atten
                    * 0.55
                    * (-dt_p * 1.1).exp()
                    * (dt_p * 34.0).sin()
            } else {
                0.0
            };

            let s_wave = if since_origin >= ts && since_origin < ts + 8.5 {
                let dt_s = since_origin - ts;
                self.truth.active_quake.magnitude
                    * atten
                    * 0.95
                    * (-dt_s * 0.45).exp()
                    * (dt_s * 19.0).sin()
            } else {
                0.0
            };

            let seis_noise = Normal::new(0.0, 0.014).unwrap().sample(&mut self.rng);
            let val = p_wave + s_wave + earth_swell + seis_noise;
            if idx == 0 {
                vault0_latest = val;
            }
            self.seismic_vaults[idx].pop_front();
            self.seismic_vaults[idx].push_back(val);
        }

        // Scattered sunlight makes daytime photometry noisier.
        let dust_noise = 0.0004
            * (1.0 + self.facility.optical_dust_pct * 0.04)
            * (1.0 + 1.5 * self.truth.solar_illumination);
        let photo_noise = Normal::new(0.0, dust_noise).unwrap().sample(&mut self.rng);
        let transit_phase = phase_at(t_base, 20.0);
        let transit_dip = if transit_phase > 0.42 && transit_phase < 0.58 {
            -0.0085
        } else {
            0.0
        };
        let latest_photo = 1.0 + transit_dip + photo_noise;
        self.photometer_buffer.pop_front();
        self.photometer_buffer.push_back(latest_photo);

        self.audio_bridge
            .enabled
            .store(self.audio_enabled, Ordering::Relaxed);
        let mode_code = match self.inst.mode {
            InstrumentMode::Seismometer => 1,
            InstrumentMode::TransitPhotometer => 2,
            _ => 0,
        };
        self.audio_bridge.mode.store(mode_code, Ordering::Relaxed);
        AudioBridge::store_f32(&self.audio_bridge.volume, self.audio_volume);
        AudioBridge::store_f32(
            &self.audio_bridge.noise_level,
            (thermal_sigma * (gain_linear / 8.0)).clamp(0.02, 0.85),
        );
        AudioBridge::store_f32(&self.audio_bridge.pulse_freq_hz, best_audio_pitch);
        AudioBridge::store_f32(&self.audio_bridge.pulse_period_sec, best_audio_period);
        AudioBridge::store_f32(&self.audio_bridge.pulse_duty, best_audio_duty);
        AudioBridge::store_f32(&self.audio_bridge.pulse_amp, best_audio_amp);
        AudioBridge::store_f32(&self.audio_bridge.seismic_amp, vault0_latest);
        AudioBridge::store_f32(&self.audio_bridge.photo_flux, latest_photo);
    }

    pub fn execute_command(&mut self, raw_cmd: &str) {
        let cmd = raw_cmd.trim();
        if cmd.is_empty() {
            return;
        }
        self.audio_bridge.trigger_cue(UiSoundCue::Keystroke);
        self.push_log(&format!("> {}", cmd));
        let parts: Vec<&str> = cmd.split_whitespace().collect();
        if let Some(usage) = commands::bad_number_usage(&parts) {
            self.push_log(&format!("ERR: NEEDS A NUMBER — USAGE IS '{}'", usage));
            return;
        }
        match parts[0].to_uppercase().as_str() {
            "GUIDE" => {
                if parts.get(1).is_some_and(|a| a.eq_ignore_ascii_case("OFF")) {
                    self.tutorial.active = false;
                    self.push_log("GUIDE: HIDDEN — TYPE 'GUIDE' TO START IT AGAIN");
                } else if self.campaign.chapter_completed[0] {
                    self.push_log("GUIDE: COVERS CHAPTER 1, WHICH YOU HAVE FINISHED");
                } else {
                    self.tutorial = Tutorial::start();
                    self.push_log("GUIDE: STARTED — FOLLOW THE STEPS ABOVE THE MAIN SCREEN");
                }
            }
            "HELP" => {
                self.push_log("NEW HERE? TYPE 'GUIDE' FOR A GUIDED FIRST MISSION | STUCK? TYPE 'HINT'");
                self.push_log("HOTKEYS: F1..F12 INSTRUMENTS (F12: LIVE SUN, MOON, EARTH & DEEP SPACE) | DEBRIEF (POST-MISSION REPORT)");
                self.push_log("DSP/CAL: SLEW <RA> <DEC> | BFO <MHZ> | DM <VAL> | FOLD <SEC> | AUTOLOCK | CLEAN <ON|OFF|ITERS> | CALIBRATE <CLOCK|TRACKER>");
                self.push_log("FIELD/LIVE: LIVE <ON|OFF> | SUN <REAL|DAY|NIGHT> | NODE <0-4> <ON|OFF> | EPICENTER <X> <Y> | ROVER <GOTO X Y|REPAIR|CLEAN> | AUDIT | QUARANTINE <ID>");
                self.push_log("COMMS/IO: DIRECTIVES | DECRYPT | REPLY <AUTH> | TX | SAVE [FILE] | LOAD [FILE] | EXPORT [FILE] | STATUS");
            }
            "SUN" if parts.len() == 2 => {
                let want_day = match parts[1].to_uppercase().as_str() {
                    "REAL" => None,
                    "DAY" => Some(true),
                    "NIGHT" => Some(false),
                    _ => {
                        self.push_log("ERR: USE SUN REAL|DAY|NIGHT");
                        return;
                    }
                };
                self.truth.set_sun(unix_now(), want_day);
                self.push_log(&format!(
                    "SUN: {} — {}",
                    if self.truth.sun_simulated {
                        "PRACTICE MODE, 'SUN REAL' GOES BACK"
                    } else {
                        "REAL POSITION, RIGHT NOW"
                    },
                    daedalus_sun_report(self.truth.sun_time())
                ));
            }
            "LIVE" if parts.len() == 2 => match parts[1].to_uppercase().as_str() {
                "ON" => {
                    self.use_live_data = true;
                    self.push_log("LIVE TELEMETRY: NOAA SWPC, USGS SEISMIC & CELESTRAK LRO ENABLED");
                }
                "OFF" => {
                    self.use_live_data = false;
                    self.push_log("LIVE TELEMETRY: SWITCHED TO INTERNAL SYNTHETIC EPHEMERIS");
                }
                _ => self.push_log("ERR: USE LIVE <ON|OFF>"),
            },
            "CLEAN" if parts.len() >= 2 => match parts[1].to_uppercase().as_str() {
                "ON" => {
                    self.interferometer.clean_enabled = true;
                    self.push_log("INTERFEROMETER: HOGBOM CLEAN DECONVOLUTION SOLVER ENABLED");
                }
                "OFF" => {
                    self.interferometer.clean_enabled = false;
                    self.push_log("INTERFEROMETER: HOGBOM CLEAN SOLVER BYPASSED");
                }
                _ => {
                    if let Ok(iters) = parts[1].parse::<usize>() {
                        self.interferometer.clean_iterations = iters.clamp(5, 200);
                        self.push_log(&format!(
                            "INTERFEROMETER: CLEAN ITERATIONS SET TO {}",
                            self.interferometer.clean_iterations
                        ));
                    }
                }
            },
            "CALIBRATE" if parts.len() == 2 => match parts[1].to_uppercase().as_str() {
                "CLOCK" => {
                    self.inst.rb_clock_drift_us = 0.0;
                    self.inst.rb_clock_rate_us_s *= 0.25;
                    self.fold.reset();
                    self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
                    self.push_log(
                        "CAL: RUBIDIUM ATOMIC CLOCK DISCIPLINED TO GPS/L2 1PPS (DRIFT = 0.00 us)",
                    );
                }
                "TRACKER" => {
                    let mut locked_quasar = None;
                    for q in &self.truth.quasars {
                        let max_sep = 6.0 + (q.flux_jy / 15.0).min(3.5);
                        if self.inst.angular_separation(q.ra_deg, q.dec_deg) < max_sep {
                            locked_quasar = Some((q.catalog_id, q.flux_jy));
                            break;
                        }
                    }
                    if let Some((qid, flux)) = locked_quasar {
                        self.inst.tracker_bias_ra_deg = 0.0;
                        self.inst.tracker_bias_dec_deg = 0.0;
                        self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
                        self.push_log(&format!(
                            "CAL: STAR-TRACKER ZEROED ON {} ({:.1} Jy) — RESIDUAL 0.000°",
                            qid, flux
                        ));
                    } else {
                        self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
                        self.push_log(
                            "ERR: NO ICRF REFERENCE QUASAR IN BEAM — SLEW TO 3C-273, 3C-48, OR OJ-287",
                        );
                    }
                }
                _ => self.push_log("ERR: USE CALIBRATE <CLOCK|TRACKER>"),
            },
            "DEBRIEF" => {
                self.finish_debrief();
                self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
            }
            "SAVE" => {
                let path = parts.get(1).copied().unwrap_or("daedalus_state.json");
                self.save_state_json(path);
            }
            "LOAD" => {
                let path = parts.get(1).copied().unwrap_or("daedalus_state.json");
                self.load_state_json(path);
            }
            "EXPORT" => {
                let path = parts.get(1).copied().unwrap_or("daedalus_mission_log.txt");
                self.export_mission_log(path);
            }
            "ROVER" if parts.len() >= 2 => match parts[1].to_uppercase().as_str() {
                "GOTO" if parts.len() == 4 => {
                    if let (Ok(x), Ok(y)) = (parts[2].parse::<f32>(), parts[3].parse::<f32>()) {
                        self.rover.target_m = [x.clamp(-550.0, 550.0), y.clamp(-550.0, 550.0)];
                        self.rover.active_task = None;
                        self.push_log(&format!(
                            "ROVER: WAYPOINT UPLINKED ({:.0}m, {:.0}m)",
                            self.rover.target_m[0], self.rover.target_m[1]
                        ));
                    }
                }
                "REPAIR" => {
                    self.rover.active_task = Some("REPAIR".into());
                    self.rover.task_progress_sec = 0.0;
                    self.push_log("ROVER: INITIATING DIPOLE PREAMP DIAGNOSTIC & REPAIR SEQUENCE");
                }
                "CLEAN" => {
                    self.rover.active_task = Some("CLEAN".into());
                    self.rover.task_progress_sec = 0.0;
                    self.push_log("ROVER: DEPLOYING ELECTROSTATIC DUST MITIGATION BRUSH");
                }
                _ => self.push_log("ERR: USE ROVER GOTO <X> <Y> | REPAIR | CLEAN"),
            },
            "AUDIT" => {
                let mut flagged = 0;
                for f in &self.inspector.frames {
                    if !f.quarantined && (f.spoof_flag || f.computed_crc != f.packet_crc) {
                        flagged += 1;
                    }
                }
                self.push_log(&format!(
                    "AUDIT: {} UNQUARANTINED CRC/SPOOF ANOMALIES IN FRAME RING BUFFER",
                    flagged
                ));
            }
            "QUARANTINE" if parts.len() == 2 => {
                if let Ok(target_id) = parts[1].parse::<u32>() {
                    let msg = match self.inspector.quarantine(target_id) {
                        QuarantineResult::Done => {
                            self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
                            format!(
                                "AUDIT: FRAME #{} ISOLATED & PURGED FROM L2 DOWNLINK QUEUE",
                                target_id
                            )
                        }
                        QuarantineResult::AlreadyDone => {
                            format!("AUDIT: FRAME #{} IS ALREADY QUARANTINED", target_id)
                        }
                        QuarantineResult::FrameIsValid => {
                            format!("ERR: FRAME #{} PASSES CRC — NOT A SPOOF", target_id)
                        }
                        QuarantineResult::NotFound => {
                            format!("ERR: FRAME #{} NOT IN ACTIVE BUFFER", target_id)
                        }
                    };
                    self.push_log(&msg);
                }
            }
            "HINT" => {
                let hint = self.hint();
                self.push_log(&format!("HINT: {hint}"));
            }
            "AUTOLOCK" if self.blind_search.best_snr < AUTOLOCK_MIN_SNR => {
                self.push_log("ERR: NOTHING TO LOCK — NO SIGNAL IN THE BEAM. AIM AT A SOURCE FIRST");
            }
            "AUTOLOCK" => {
                self.inst.dedispersion_dm = self.blind_search.best_dm;
                self.fold.fold_period_sec = self.blind_search.best_period;
                self.fold.reset();
                self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
                self.push_log(&format!(
                    "BLIND SEARCH LOCKED PEAK: DM {:.2} PC/CM^3 | P {:.4}s (SNR {:.1})",
                    self.blind_search.best_dm,
                    self.blind_search.best_period,
                    self.blind_search.best_snr
                ));
            }
            "NODE" if parts.len() == 3 => {
                if let Ok(idx) = parts[1].parse::<usize>() {
                    if idx < 5 {
                        match parts[2].to_uppercase().as_str() {
                            "ON" => {
                                self.inst.array_nodes_online[idx] = true;
                                self.push_log(&format!("INTERFEROMETER DIPOLE NODE-{} ONLINE", idx));
                            }
                            "OFF" => {
                                self.inst.array_nodes_online[idx] = false;
                                self.push_log(&format!("INTERFEROMETER DIPOLE NODE-{} ISOLATED", idx));
                            }
                            _ => self.push_log("ERR: USE NODE <0-4> ON|OFF"),
                        }
                    }
                }
            }
            "EPICENTER" if parts.len() == 3 => {
                if let (Ok(x), Ok(y)) = (parts[1].parse::<f32>(), parts[2].parse::<f32>()) {
                    self.inst.operator_est_epicenter = [x.clamp(-50.0, 50.0), y.clamp(-50.0, 50.0)];
                    let err_km = ((x - self.truth.active_quake.epicenter_x_km).powi(2)
                        + (y - self.truth.active_quake.epicenter_y_km).powi(2))
                    .sqrt();
                    self.push_log(&format!(
                        "SEISMIC TRIANGULATION LOGGED: ({:.1}, {:.1}) km | RESIDUAL ERROR: {:.2} km",
                        x, y, err_km
                    ));
                }
            }
            "DIRECTIVES" => {
                let mut lines = Vec::new();
                for d in &self.comms.directives {
                    if d.received {
                        let status = if d.replied {
                            "VERIFIED"
                        } else if d.decrypted {
                            "DECRYPTED"
                        } else {
                            "ENCRYPTED"
                        };
                        let body = if d.decrypted {
                            d.decrypted_text.as_str()
                        } else {
                            d.encrypted_payload.as_str()
                        };
                        lines.push(format!("  [{} | {}] {}: {}", d.id, status, d.title, body));
                    }
                }
                for l in lines {
                    self.push_log(&l);
                }
            }
            "DECRYPT" => {
                let mut unlocked = Vec::new();
                for d in &mut self.comms.directives {
                    if d.received && !d.decrypted {
                        if d.id == "DIR-109" && !self.comms.cipher_key_unlocked {
                            unlocked.push("ERR: DIR-109 REQUIRES OMEGA-CIPHER KEY (STAGE 2 LOCK)".into());
                        } else {
                            d.decrypted = true;
                            unlocked.push(format!("DECRYPTED {}: {}", d.id, d.decrypted_text));
                        }
                    }
                }
                if unlocked.is_empty() {
                    self.push_log("COMMS: NO PENDING ENCRYPTED DIRECTIVES IN BUFFER");
                } else {
                    self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
                    for msg in unlocked {
                        self.push_log(&msg);
                    }
                }
            }
            "REPLY" if parts.len() == 2 => {
                let token = parts[1].to_uppercase();
                self.comms.pending_uplink_reply = Some(token.clone());
                if self.truth.l2_relay_elevation_deg > 0.0 {
                    self.facility.transmitting = true;
                    self.push_log(&format!(
                        "COMMS: ENCRYPTED REPLY [{}] QUEUED & TRANSMITTING VIA ORBITAL RELAY",
                        token
                    ));
                } else {
                    self.push_log(&format!(
                        "COMMS: REPLY [{}] QUEUED — SENDS AUTOMATICALLY WHEN THE RELAY RISES",
                        token
                    ));
                }
            }
            "STATUS" => {
                self.push_log(&format!(
                    "PWR: GEN {:.0}W / LOAD {:.0}W (NET {:+.0}W) | BAT: {:.0}/{:.0}Wh | BAY: {:.1}K | DUST: {:.0}%",
                    self.facility.generation_w,
                    self.facility.load_w,
                    self.facility.net_power_w,
                    self.facility.battery_wh,
                    self.facility.battery_capacity_wh,
                    self.facility.bay_temp_k,
                    self.facility.optical_dust_pct
                ));
                self.push_log(&format!(
                    "SUN: {}{} | SOLAR {:.0}W + ISOTOPE {:.0}W",
                    daedalus_sun_report(self.truth.sun_time()),
                    if self.truth.sun_simulated { " (PRACTICE)" } else { "" },
                    self.facility.generation_w - ISOTOPE_POWER_W,
                    ISOTOPE_POWER_W
                ));
                self.push_log(&format!(
                    "FEED: {} | RB-DRIFT: {:+.2}us | CME-RM: +{:.2} rad/m^2",
                    self.live_status_banner,
                    self.inst.rb_clock_drift_us,
                    self.truth.cme_faraday_rm
                ));
            }
            "SLEW" if parts.len() == 3 => {
                if let (Ok(ra), Ok(dec)) = (parts[1].parse::<f32>(), parts[2].parse::<f32>()) {
                    self.inst.target_ra = ra.clamp(0.0, 360.0);
                    self.inst.target_dec = dec.clamp(-90.0, 90.0);
                    self.fold.reset();
                    self.push_log(&format!(
                        "SLEWING ARRAY TO RA {:.2} DEG, DEC {:.2} DEG",
                        self.inst.target_ra, self.inst.target_dec
                    ));
                }
            }
            "BFO" if parts.len() == 2 => {
                if let Ok(mhz) = parts[1].parse::<f32>() {
                    self.inst.bfo_freq_mhz = mhz.clamp(0.5, BAND_MHZ);
                    self.fold.reset();
                    self.push_log(&format!(
                        "AUDIO DEMODULATOR BFO TUNED TO {:.2} MHz",
                        self.inst.bfo_freq_mhz
                    ));
                }
            }
            "DM" if parts.len() == 2 => {
                if let Ok(dm) = parts[1].parse::<f32>() {
                    self.inst.dedispersion_dm = dm.clamp(0.0, 500.0);
                    self.fold.reset();
                    self.push_log(&format!(
                        "DEDISPERSION COMPENSATOR SET TO {:.2} PC/CM^3",
                        self.inst.dedispersion_dm
                    ));
                }
            }
            "FOLD" if parts.len() == 2 => {
                if let Ok(p) = parts[1].parse::<f32>() {
                    self.fold.fold_period_sec = p.clamp(0.10, 5.00);
                    self.fold.reset();
                    self.push_log(&format!(
                        "EPOCH FOLDING PERIOD SET TO {:.4} SEC",
                        self.fold.fold_period_sec
                    ));
                }
            }
            "GAIN" if parts.len() == 2 => {
                if let Ok(g) = parts[1].parse::<f32>() {
                    self.inst.gain_db = g.clamp(0.0, 40.0);
                    self.push_log(&format!("LNA GAIN SET TO {:.1} dB", self.inst.gain_db));
                }
            }
            "LIBCOMP" if parts.len() == 2 => match parts[1].to_uppercase().as_str() {
                "ON" => {
                    self.inst.libration_comp_enabled = true;
                    self.push_log("EPHEMERIS LIBRATION COMPENSATION ENGAGED (+40W)");
                }
                "OFF" => {
                    self.inst.libration_comp_enabled = false;
                    self.push_log("WARN: LIBRATION COMPENSATION OFF — BORESIGHT DRIFT ACTIVE");
                }
                _ => self.push_log("ERR: USE LIBCOMP ON|OFF"),
            },
            "RADIATOR" if parts.len() == 2 => match parts[1].to_uppercase().as_str() {
                "DEPLOY" => {
                    self.facility.radiators_deployed = true;
                    self.push_log("THERMAL RADIATOR LOUVERS DEPLOYED");
                }
                "RETRACT" => {
                    self.facility.radiators_deployed = false;
                    self.push_log("THERMAL RADIATOR LOUVERS RETRACTED — PASSIVE COOLING ONLY");
                }
                _ => self.push_log("ERR: USE RADIATOR DEPLOY|RETRACT"),
            },
            "TX" => {
                if self.truth.l2_relay_elevation_deg <= 0.0 {
                    self.push_log("ERR: CANNOT TRANSMIT — L2/LRO RELAY OCCULTED BELOW HORIZON");
                } else if self.facility.storage_mb <= 0.1
                    && self.comms.pending_uplink_reply.is_none()
                {
                    self.push_log("INFO: TELEMETRY STORAGE BUFFER EMPTY");
                } else {
                    self.facility.transmitting = !self.facility.transmitting;
                    if self.facility.transmitting {
                        self.push_log("L2 HIGH-GAIN TRANSMITTER ACTIVE (+145W) — DOWNLINKING PACKETS");
                    } else {
                        self.push_log("L2 TRANSMITTER STANDBY");
                    }
                }
            }
            _ => {
                let open_codes: Vec<&str> = self
                    .comms
                    .directives
                    .iter()
                    .filter(|d| d.received && d.decrypted)
                    .map(|d| d.auth_code.as_str())
                    .collect();
                let msg = commands::explain_failure(&parts, &open_codes);
                self.push_log(&msg);
            }
        }
    }

    fn handle_hotkeys(&mut self, ctx: &egui::Context) {
        let f_keys = [
            Key::F1,
            Key::F2,
            Key::F3,
            Key::F4,
            Key::F5,
            Key::F6,
            Key::F7,
            Key::F8,
            Key::F9,
            Key::F10,
            Key::F11,
            Key::F12,
        ];
        let mut target_idx = None;
        ctx.input(|i| {
            for (idx, &k) in f_keys.iter().enumerate() {
                if i.key_pressed(k) {
                    target_idx = Some(idx);
                    break;
                }
            }
            if !i.events.is_empty() {
                for ev in &i.events {
                    if let egui::Event::Text(_) = ev {
                        self.audio_bridge.trigger_cue(UiSoundCue::Keystroke);
                    }
                }
            }
        });
        if let Some(idx) = target_idx {
            if let Some(m) = InstrumentMode::from_hotkey_index(idx) {
                self.switch_mode(m);
            }
        }
    }

    fn apply_crt_overlay(&self, painter: &egui::Painter, rect: Rect) {
        if !self.inst.crt_scanlines {
            return;
        }
        let scan_stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 52));
        let mut y = rect.top() + 2.0;
        while y < rect.bottom() {
            painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], scan_stroke);
            y += 3.0;
        }
        painter.rect_stroke(
            rect.shrink(1.5),
            4.0,
            Stroke::new(3.0, Color32::from_rgba_unmultiplied(0, 20, 12, 95)),
        );
    }

    fn draw_sky_map(&mut self, ui: &mut egui::Ui) {
        let desired_size = Vec2::new(ui.available_width(), 145.0);
        let (rect, response) =
            ui.allocate_exact_size(desired_size, egui::Sense::click_and_drag());
        let painter = ui.painter_at(rect);

        painter.rect_filled(rect, 0.0, Color32::from_rgb(7, 11, 9));

        if response.clicked() || response.dragged() {
            if let Some(pos) = response.interact_pointer_pos() {
                let nx = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                let ny = ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
                self.inst.target_ra = nx * 360.0;
                self.inst.target_dec = 90.0 - ny * 180.0;
                self.fold.reset();
            }
        }

        let to_screen = |ra: f32, dec: f32| -> Pos2 {
            let x = rect.left() + (ra.rem_euclid(360.0) / 360.0) * rect.width();
            let y = rect.top() + ((90.0 - dec.clamp(-90.0, 90.0)) / 180.0) * rect.height();
            egui::pos2(x, y)
        };

        let grid_stroke = Stroke::new(0.75, Color32::from_rgb(24, 48, 36));
        for i in 1..6 {
            let x = rect.left() + (i as f32 / 6.0) * rect.width();
            painter.line_segment(
                [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                grid_stroke,
            );
        }
        for j in 1..6 {
            let y = rect.top() + (j as f32 / 6.0) * rect.height();
            painter.line_segment(
                [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                grid_stroke,
            );
        }

        for src in &self.truth.sources {
            let p = to_screen(src.ra_deg, src.dec_deg);
            let is_anomaly = src.is_anomaly();
            if is_anomaly && self.anomaly.stage == 0 {
                continue;
            }
            let col = if is_anomaly {
                Color32::from_rgb(240, 175, 45)
            } else {
                Color32::from_rgb(110, 220, 170)
            };
            painter.circle_stroke(p, 3.5, Stroke::new(1.2, col));
            let short_tag = src.name.split_whitespace().next().unwrap_or("SRC");
            painter.text(
                p + Vec2::new(5.0, -4.0),
                egui::Align2::LEFT_CENTER,
                short_tag,
                FontId::monospace(9.5),
                col,
            );
        }

        if self.anomaly.stage == 0 && self.comms.directives[1].decrypted {
            let a = &self.truth.anomaly;
            let amber = Color32::from_rgb(240, 175, 45);
            let center = to_screen(a.search_ra_deg, a.search_dec_deg);
            let radius = Vec2::new(
                SEARCH_RADIUS_DEG / 360.0 * rect.width(),
                SEARCH_RADIUS_DEG / 180.0 * rect.height(),
            );
            painter.add(egui::epaint::EllipseShape::stroke(
                center,
                radius,
                Stroke::new(1.2, amber),
            ));
            painter.text(
                center + Vec2::new(radius.x + 3.0, 0.0),
                egui::Align2::LEFT_CENTER,
                "SEARCH",
                FontId::monospace(9.5),
                amber,
            );
        }

        for q in &self.truth.quasars {
            let p = to_screen(q.ra_deg, q.dec_deg);
            painter.circle_stroke(p, 2.5, Stroke::new(1.0, Color32::from_rgb(95, 195, 250)));
        }

        let act_pos = to_screen(self.inst.actual_ra, self.inst.actual_dec);
        let rx = (self.inst.beamwidth_deg / 360.0) * rect.width();
        let ry = (self.inst.beamwidth_deg / 180.0) * rect.height();
        let beam_r = rx.max(ry).max(7.0);
        let beam_color = if self.inst.libration_comp_enabled {
            Color32::from_rgb(0, 230, 140)
        } else {
            Color32::from_rgb(240, 175, 45)
        };

        painter.circle_stroke(act_pos, beam_r, Stroke::new(1.4, beam_color));
        painter.circle_filled(act_pos, 2.0, beam_color);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::from_rgb(45, 90, 70)));
    }

    fn draw_waterfall_sized(&self, ui: &mut egui::Ui, height: f32) {
        let desired_size = Vec2::new(ui.available_width(), height);
        let (rect, _response) = ui.allocate_exact_size(desired_size, egui::Sense::hover());
        let painter = ui.painter_at(rect);

        painter.rect_filled(rect, 0.0, Color32::from_rgb(8, 12, 10));

        let cols = FFT_SIZE / 2;
        let rows = self.waterfall_history.len();
        let cell_w = rect.width() / cols as f32;
        let cell_h = rect.height() / rows as f32;

        for (r_idx, row) in self.waterfall_history.iter().enumerate() {
            let age_decay = self
                .inst
                .crt_persistence
                .powf((r_idx as f32) * 0.06)
                .clamp(0.35, 1.0);
            let y = rect.top() + r_idx as f32 * cell_h;
            for (c_idx, &db) in row.iter().enumerate() {
                let norm = (((db + 85.0) / 65.0) * age_decay).clamp(0.0, 1.0);
                let color = if norm < 0.75 {
                    let g = (18.0 + norm * 240.0) as u8;
                    let b = (12.0 + norm * 90.0) as u8;
                    Color32::from_rgb(8, g, b)
                } else {
                    let t = (norm - 0.75) / 0.25;
                    Color32::from_rgb((8.0 + t * 240.0) as u8, 225, (82.0 + t * 140.0) as u8)
                };

                let cell_rect = Rect::from_min_size(
                    egui::pos2(rect.left() + c_idx as f32 * cell_w, y),
                    Vec2::new(cell_w.ceil(), cell_h.ceil()),
                );
                painter.rect_filled(cell_rect, 0.0, color);
            }
        }

        let bfo_x = rect.left() + (self.inst.bfo_freq_mhz / BAND_MHZ) * rect.width();
        painter.line_segment(
            [egui::pos2(bfo_x, rect.top()), egui::pos2(bfo_x, rect.bottom())],
            Stroke::new(1.2, Color32::from_rgba_unmultiplied(245, 95, 75, 210)),
        );

        self.apply_crt_overlay(&painter, rect);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::from_rgb(45, 90, 70)));
    }

    fn draw_polarization_scope(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "STOKES Q / U POLARIZATION VECTOR SCOPE // CME RM: +{:.2} rad/m² | SOLAR PLASMA: {:.1} cm⁻³",
                    self.truth.cme_faraday_rm, self.truth.cme_plasma_density_cm3
                ))
                .font(FontId::monospace(11.5))
                .strong(),
            );
        });

        let desired_size = Vec2::new(ui.available_width(), ui.available_height());
        let (rect, _response) = ui.allocate_exact_size(desired_size, egui::Sense::hover());
        let painter = ui.painter_at(rect);

        painter.rect_filled(rect, 0.0, Color32::from_rgb(6, 11, 9));

        let center = rect.center();
        let radius = (rect.width().min(rect.height()) * 0.44).max(20.0);

        let grat_stroke = Stroke::new(0.85, Color32::from_rgb(28, 62, 46));
        for frac in [0.33, 0.66, 1.0] {
            painter.circle_stroke(center, radius * frac, grat_stroke);
        }
        painter.line_segment(
            [
                Pos2::new(center.x - radius, center.y),
                Pos2::new(center.x + radius, center.y),
            ],
            grat_stroke,
        );
        painter.line_segment(
            [
                Pos2::new(center.x, center.y - radius),
                Pos2::new(center.x, center.y + radius),
            ],
            grat_stroke,
        );

        let len = self.scope_trail.len();
        if len >= 2 {
            for i in 1..len {
                let age = i as f32 / len as f32;
                let alpha = (age.powf(2.0 - self.inst.crt_persistence) * 245.0) as u8;
                let p0 = Pos2::new(
                    center.x + self.scope_trail[i - 1][0] * radius,
                    center.y - self.scope_trail[i - 1][1] * radius,
                );
                let p1 = Pos2::new(
                    center.x + self.scope_trail[i][0] * radius,
                    center.y - self.scope_trail[i][1] * radius,
                );
                let col = if self.truth.cme_storm_active {
                    Color32::from_rgba_unmultiplied(245, 175, 55, alpha)
                } else {
                    Color32::from_rgba_unmultiplied(15, 245, 155, alpha)
                };
                painter.line_segment([p0, p1], Stroke::new(1.6, col));
            }
        }

        self.apply_crt_overlay(&painter, rect);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::from_rgb(45, 90, 70)));
    }

    fn draw_blind_search_matrix(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "BLIND DM × PERIOD SEARCH MATRIX // PEAK: DM {:.2} pc/cm³ | P {:.4}s | SNR {:.1}",
                    self.blind_search.best_dm,
                    self.blind_search.best_period,
                    self.blind_search.best_snr
                ))
                .font(FontId::monospace(11.5))
                .strong()
                .color(Color32::from_rgb(245, 200, 75)),
            );
            if ui
                .button(RichText::new("AUTO-LOCK PEAK").font(FontId::monospace(11.0)))
                .clicked()
            {
                self.execute_command("AUTOLOCK");
            }
        });

        let desired_size = Vec2::new(ui.available_width(), ui.available_height());
        let (rect, response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
        let painter = ui.painter_at(rect);

        painter.rect_filled(rect, 0.0, Color32::from_rgb(7, 11, 9));

        let cell_w = rect.width() / SEARCH_P_BINS as f32;
        let cell_h = rect.height() / SEARCH_DM_BINS as f32;
        let norm_denom = self.blind_search.best_snr.max(4.0);

        if response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                let c = (((pos.x - rect.left()) / cell_w) as usize).min(SEARCH_P_BINS - 1);
                let r = (((rect.bottom() - pos.y) / cell_h) as usize).min(SEARCH_DM_BINS - 1);
                let dm = BlindSearchMatrix::dm_for_row(r);
                let p = BlindSearchMatrix::period_for_col(c);
                self.inst.dedispersion_dm = dm;
                self.fold.fold_period_sec = p;
                self.fold.reset();
                self.push_log(&format!(
                    "MATRIX CELL SELECTED: DM {:.2} PC/CM^3 | FOLD P {:.4}s",
                    dm, p
                ));
            }
        }

        for r in 0..SEARCH_DM_BINS {
            let y = rect.bottom() - (r + 1) as f32 * cell_h;
            for c in 0..SEARCH_P_BINS {
                let val = self.blind_search.grid_snr[r][c];
                let norm = (val / norm_denom).clamp(0.0, 1.0);
                let col = if norm < 0.65 {
                    Color32::from_rgb(8, (18.0 + norm * 220.0) as u8, (25.0 + norm * 140.0) as u8)
                } else {
                    let t = (norm - 0.65) / 0.35;
                    Color32::from_rgb((20.0 + t * 235.0) as u8, 220, (110.0 - t * 65.0) as u8)
                };
                let cell_rect = Rect::from_min_size(
                    Pos2::new(rect.left() + c as f32 * cell_w, y),
                    Vec2::new(cell_w.ceil(), cell_h.ceil()),
                );
                painter.rect_filled(cell_rect, 0.0, col);
            }
        }

        let peak_x = rect.left()
            + ((self.blind_search.best_period - 0.20) / 3.80).clamp(0.0, 1.0) * rect.width();
        let peak_y =
            rect.bottom() - (self.blind_search.best_dm / 200.0).clamp(0.0, 1.0) * rect.height();
        let peak_pos = Pos2::new(peak_x, peak_y);
        painter.circle_stroke(peak_pos, 9.0, Stroke::new(1.5, Color32::from_rgb(255, 95, 75)));

        self.apply_crt_overlay(&painter, rect);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::from_rgb(45, 90, 70)));
    }

    fn render_sky_grid(
        painter: &egui::Painter,
        rect: Rect,
        grid: &[[f32; UV_GRID_SIZE]; UV_GRID_SIZE],
        title: &str,
        amber_palette: bool,
    ) {
        painter.rect_filled(rect, 0.0, Color32::from_rgb(7, 11, 9));
        let cw = rect.width() / UV_GRID_SIZE as f32;
        let ch = rect.height() / UV_GRID_SIZE as f32;
        for gy in 0..UV_GRID_SIZE {
            // Row 0 is the lowest declination, and north is up.
            let y = rect.bottom() - (gy + 1) as f32 * ch;
            for gx in 0..UV_GRID_SIZE {
                let b = grid[gy][gx];
                let col = if amber_palette {
                    Color32::from_rgb(
                        (12.0 + b * 240.0) as u8,
                        (14.0 + b.powf(1.3) * 195.0) as u8,
                        (10.0 + b.powf(2.0) * 65.0) as u8,
                    )
                } else if b < 0.7 {
                    Color32::from_rgb(8, (20.0 + b * 220.0) as u8, (18.0 + b * 120.0) as u8)
                } else {
                    let t = (b - 0.7) / 0.3;
                    Color32::from_rgb((15.0 + t * 240.0) as u8, 230, (100.0 + t * 130.0) as u8)
                };
                let cr = Rect::from_min_size(
                    Pos2::new(rect.left() + gx as f32 * cw, y),
                    Vec2::new(cw.ceil(), ch.ceil()),
                );
                painter.rect_filled(cr, 0.0, col);
            }
        }
        painter.text(
            rect.left_top() + Vec2::new(6.0, 5.0),
            egui::Align2::LEFT_TOP,
            title,
            FontId::monospace(10.0),
            Color32::from_rgb(235, 240, 225),
        );
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::from_rgb(45, 90, 70)));
    }

    fn draw_interferometer_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "APERTURE SYNTHESIS // BASELINES: {}/10 | λ: {:.2}m | CLEAN PEAK: {:.2}",
                    self.interferometer.active_baselines,
                    299.792 / self.inst.bfo_freq_mhz.max(1.0),
                    self.interferometer.clean_peak_flux
                ))
                .font(FontId::monospace(11.5))
                .strong(),
            );
            ui.checkbox(&mut self.interferometer.clean_enabled, "HOGBOM CLEAN");
            ui.add(
                egui::Slider::new(&mut self.interferometer.clean_gain, 0.05..=0.50)
                    .text("LOOP GAIN"),
            );
        });

        let total_w = ui.available_width();
        let avail_h = ui.available_height();
        let third_w = ((total_w - 16.0) / 3.0).max(160.0);

        ui.horizontal(|ui| {
            let (uv_rect, _) =
                ui.allocate_exact_size(Vec2::new(third_w, avail_h), egui::Sense::hover());
            let uv_painter = ui.painter_at(uv_rect);
            uv_painter.rect_filled(uv_rect, 0.0, Color32::from_rgb(7, 11, 9));

            let c = uv_rect.center();
            let rad = (uv_rect.width().min(uv_rect.height()) * 0.43).max(20.0);
            let grat = Stroke::new(0.8, Color32::from_rgb(26, 56, 42));
            for f in [0.33, 0.66, 1.0] {
                uv_painter.circle_stroke(c, rad * f, grat);
            }

            let max_uv = 60.0_f32;
            let track_len = self.interferometer.uv_tracks.len();
            for (t_idx, snap) in self.interferometer.uv_tracks.iter().enumerate() {
                let age = (t_idx + 1) as f32 / track_len.max(1) as f32;
                let alpha = (age * 220.0) as u8;
                let col = Color32::from_rgba_unmultiplied(0, 230, 145, alpha);
                for uv in snap.iter() {
                    if uv[0] == 0.0 && uv[1] == 0.0 {
                        continue;
                    }
                    let px = c.x + (uv[0] / max_uv).clamp(-1.0, 1.0) * rad;
                    let py = c.y - (uv[1] / max_uv).clamp(-1.0, 1.0) * rad;
                    uv_painter.circle_filled(Pos2::new(px, py), 2.0, col);
                }
            }
            uv_painter.text(
                uv_rect.left_top() + Vec2::new(6.0, 5.0),
                egui::Align2::LEFT_TOP,
                "(u,v) VISIBILITY TRACKS",
                FontId::monospace(10.0),
                Color32::from_rgb(185, 235, 205),
            );
            self.apply_crt_overlay(&uv_painter, uv_rect);
            uv_painter.rect_stroke(uv_rect, 0.0, Stroke::new(1.0, Color32::from_rgb(45, 90, 70)));

            let (dirty_rect, _) =
                ui.allocate_exact_size(Vec2::new(third_w, avail_h), egui::Sense::hover());
            let dirty_painter = ui.painter_at(dirty_rect);
            Self::render_sky_grid(
                &dirty_painter,
                dirty_rect,
                &self.interferometer.dirty_map,
                "DIRTY MAP (PSF SIDELOBES)",
                false,
            );
            self.apply_crt_overlay(&dirty_painter, dirty_rect);

            let (clean_rect, _) =
                ui.allocate_exact_size(Vec2::new(third_w, avail_h), egui::Sense::hover());
            let clean_painter = ui.painter_at(clean_rect);
            Self::render_sky_grid(
                &clean_painter,
                clean_rect,
                &self.interferometer.clean_map,
                "HOGBOM CLEAN RESTORED MAP",
                true,
            );
            self.apply_crt_overlay(&clean_painter, clean_rect);
        });
    }

    fn draw_triaxial_seismic_view(&mut self, ui: &mut egui::Ui) {
        let total_w = ui.available_width();
        let avail_h = ui.available_height();
        let left_w = (total_w * 0.58).max(240.0);
        let right_w = (total_w - left_w - 8.0).max(200.0);

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(left_w);
                let station_names = [
                    "VAULT-NORTH (0, +32 km)",
                    "VAULT-WEST (-30, -14 km)",
                    "VAULT-RIM (+28, -18 km)",
                ];
                let station_colors = [
                    Color32::from_rgb(240, 180, 40),
                    Color32::from_rgb(80, 220, 160),
                    Color32::from_rgb(95, 195, 250),
                ];
                let plot_h = ((avail_h - 68.0) / 3.0).max(75.0);

                for idx in 0..3 {
                    ui.label(
                        RichText::new(station_names[idx])
                            .font(FontId::monospace(10.5))
                            .color(station_colors[idx]),
                    );
                    let pts: PlotPoints = self.seismic_vaults[idx]
                        .iter()
                        .enumerate()
                        .map(|(i, &v)| [i as f64, v as f64])
                        .collect();
                    Plot::new(format!("seismic_vault_plot_{}", idx))
                        .height(plot_h)
                        .include_y(-1.0)
                        .include_y(1.0)
                        .show(ui, |plot_ui| {
                            plot_ui.line(Line::new(pts).color(station_colors[idx]).width(1.4));
                        });
                }
            });

            ui.vertical(|ui| {
                ui.set_width(right_w);
                ui.label(
                    RichText::new("CRATER DAEDALUS IMPACT LOCATOR (CLICK TO TRIANGULATE)")
                        .font(FontId::monospace(10.5))
                        .strong(),
                );
                let map_h = (avail_h - 24.0 - 176.0).max(200.0);
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(right_w, map_h), egui::Sense::click());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, Color32::from_rgb(7, 11, 9));

                let center = rect.center();
                let scale = (rect.width().min(rect.height()) * 0.44) / 50.0;

                if response.clicked() {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let est_x = ((pos.x - center.x) / scale).clamp(-50.0, 50.0);
                        let est_y = ((center.y - pos.y) / scale).clamp(-50.0, 50.0);
                        self.execute_command(&format!("EPICENTER {:.1} {:.1}", est_x, est_y));
                    }
                }

                let rim_stroke = Stroke::new(0.85, Color32::from_rgb(30, 62, 46));
                for r_km in [15.0, 30.0, 46.0] {
                    painter.circle_stroke(center, r_km * scale, rim_stroke);
                }

                let vault_labels = ["V-N", "V-W", "V-R"];
                for (i, coords) in Self::VAULT_COORDS_KM.iter().enumerate() {
                    let vp = Pos2::new(center.x + coords[0] * scale, center.y - coords[1] * scale);
                    let dx = coords[0] - self.truth.active_quake.epicenter_x_km;
                    let dy = coords[1] - self.truth.active_quake.epicenter_y_km;
                    let true_dist_km = (dx * dx + dy * dy).sqrt();

                    painter.circle_stroke(
                        vp,
                        true_dist_km * scale,
                        Stroke::new(0.7, Color32::from_rgba_unmultiplied(90, 175, 135, 65)),
                    );
                    painter.circle_filled(vp, 3.5, Color32::from_rgb(0, 225, 135));
                    painter.text(
                        vp + Vec2::new(6.0, -5.0),
                        egui::Align2::LEFT_CENTER,
                        vault_labels[i],
                        FontId::monospace(10.0),
                        Color32::from_rgb(175, 235, 205),
                    );
                }

                let est_pos = Pos2::new(
                    center.x + self.inst.operator_est_epicenter[0] * scale,
                    center.y - self.inst.operator_est_epicenter[1] * scale,
                );
                painter.circle_stroke(est_pos, 6.5, Stroke::new(1.5, Color32::from_rgb(245, 195, 65)));

                self.apply_crt_overlay(&painter, rect);
                painter.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::from_rgb(45, 90, 70)));
                self.draw_earthquake_list(ui);
            });
        });
    }

    fn draw_earthquake_list(&mut self, ui: &mut egui::Ui) {
        let dim = Color32::from_rgb(120, 150, 135);
        let blue = Color32::from_rgb(95, 205, 255);
        let text = |s: String, color: Color32| {
            RichText::new(s).font(FontId::monospace(10.5)).color(color)
        };
        ui.add_space(4.0);
        ui.label(text("REAL EARTHQUAKES, LAST 24 H (CLICK TO REPLAY)".into(), Color32::from_rgb(245, 200, 75)));
        let (status, color) = match &self.earthquakes.playing {
            Some(s) => (
                format!(
                    "ON THE TRACES NOW: M{:.1}{}",
                    s.quake.magnitude,
                    if s.replay { " (REPLAY)" } else { ", JUST IN" }
                ),
                blue,
            ),
            None => ("A slow swell on all three at once is Earth. A fast rattle is local.".into(), dim),
        };
        ui.add(egui::Label::new(text(status, color)).truncate());

        let quakes = self.strong_quakes();
        if quakes.is_empty() {
            let data = self.observatory.data.lock().unwrap();
            let why = if let Some(e) = data.errors.get(&Feed::Quakes) {
                format!("Couldn't reach USGS: {e}. Will retry.")
            } else if !self.use_live_data {
                "Tick LIVE FEED at the top to load them.".into()
            } else if data.updated.contains_key(&Feed::Quakes) {
                format!("None of M{MIN_MAGNITUDE} or more.")
            } else {
                "Loading...".into()
            };
            ui.label(text(why, dim));
            return;
        }
        let now = unix_now();
        egui::ScrollArea::vertical().id_salt("quake_list").auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for q in quakes {
                let chosen = self.earthquakes.playing.as_ref().is_some_and(|s| s.quake.id == q.id);
                let row = format!("M{:.1} {}, {}", q.magnitude, q.place, ago(now - q.unix_sec));
                let button = egui::Button::new(text(row, Color32::from_rgb(185, 235, 205)))
                    .truncate()
                    .frame(chosen)
                    .min_size(Vec2::new(ui.available_width(), 0.0));
                if ui.add(button).clicked() {
                    self.earthquakes.replay(q);
                }
            }
        });
    }

    fn draw_cosmology_21cm_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "21-CM DARK AGES PIPELINE (z ~ 65–95) // INT: {:.1}h | RFI: {:.0}% | TROUGH SNR: {:.2} σ",
                    self.cosmo.integrated_hours,
                    self.cosmo.rfi_contamination * 100.0,
                    self.cosmo.trough_snr
                ))
                .font(FontId::monospace(11.5))
                .strong()
                .color(if self.cosmo.trough_snr > 4.0 {
                    Color32::from_rgb(0, 230, 145)
                } else {
                    Color32::from_rgb(240, 185, 65)
                }),
            );
            if ui
                .button(RichText::new("CLEAR BUFFER").font(FontId::monospace(10.5)))
                .clicked()
            {
                self.cosmo.clear_buffer();
                self.push_log("COSMO: 21-CM INTEGRATION BUFFER FLUSHED");
            }
            ui.add(
                egui::Slider::new(&mut self.cosmo.fg_spectral_index, 2.00..=3.10)
                    .text("β (2.55)"),
            );
            ui.add(
                egui::Slider::new(&mut self.cosmo.fg_gain_scale, 0.70..=1.30)
                    .text("GAIN (1.00)"),
            );
        });

        let total_w = ui.available_width();
        let avail_h = ui.available_height();
        let half_w = ((total_w - 10.0) * 0.5).max(260.0);

        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(half_w);
                ui.label(
                    RichText::new("RAW SYNCHROTRON FOREGROUND (KELVIN vs MHz)")
                        .font(FontId::monospace(10.5)),
                );
                let fg_pts: PlotPoints = self
                    .cosmo
                    .raw_sky_k
                    .iter()
                    .enumerate()
                    .map(|(i, &k)| {
                        let freq = 10.0 + (i as f64 / (COSMO_BINS - 1) as f64) * 18.0;
                        [freq, k as f64]
                    })
                    .collect();
                Plot::new("cosmo_fg_plot")
                    .height((avail_h - 24.0).max(160.0))
                    .show(ui, |plot_ui| {
                        plot_ui.line(
                            Line::new(fg_pts)
                                .color(Color32::from_rgb(235, 115, 75))
                                .width(1.6),
                        );
                    });
            });

            ui.vertical(|ui| {
                ui.set_width(half_w);
                ui.label(
                    RichText::new("SUBTRACTED RESIDUAL (mK vs MHz) — TARGET: -165 mK @ 16.8 MHz")
                        .font(FontId::monospace(10.5))
                        .strong(),
                );
                let res_pts: PlotPoints = self
                    .cosmo
                    .residual_mk
                    .iter()
                    .enumerate()
                    .map(|(i, &mk)| {
                        let freq = 10.0 + (i as f64 / (COSMO_BINS - 1) as f64) * 18.0;
                        [freq, mk as f64]
                    })
                    .collect();
                Plot::new("cosmo_res_plot")
                    .height((avail_h - 24.0).max(160.0))
                    .include_y(-260.0)
                    .include_y(160.0)
                    .show(ui, |plot_ui| {
                        plot_ui.line(
                            Line::new(res_pts)
                                .color(Color32::from_rgb(0, 235, 155))
                                .width(1.8),
                        );
                    });
            });
        });
    }

    fn draw_rover_console(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "HERMES-01 TELEOPERATION // POS: ({:.0}, {:.0})m | BAT: {:.0}% | MOTOR: {:.2}A | DUST: {:.0}%",
                    self.rover.pos_m[0],
                    self.rover.pos_m[1],
                    self.rover.battery_pct,
                    self.rover.wheel_current_a,
                    self.facility.optical_dust_pct
                ))
                .font(FontId::monospace(11.0))
                .strong(),
            );
            ui.label(
                RichText::new(format!("| {}", self.rover.status_text))
                    .font(FontId::monospace(11.0))
                    .color(Color32::from_rgb(245, 200, 75)),
            );
            if ui
                .button(RichText::new("REPAIR NODE").font(FontId::monospace(10.5)))
                .clicked()
            {
                self.execute_command("ROVER REPAIR");
            }
            if ui
                .button(RichText::new("CLEAN DUST").font(FontId::monospace(10.5)))
                .clicked()
            {
                self.execute_command("ROVER CLEAN");
            }
            if ui
                .button(RichText::new("RTB PAD").font(FontId::monospace(10.5)))
                .clicked()
            {
                self.execute_command("ROVER GOTO 0 0");
            }
        });

        let desired_size = Vec2::new(ui.available_width(), ui.available_height());
        let (rect, response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(7, 11, 9));

        let center = rect.center();
        let scale = (rect.width().min(rect.height()) * 0.44) / 550.0;

        if response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                let wx = ((pos.x - center.x) / scale).clamp(-550.0, 550.0);
                let wy = ((center.y - pos.y) / scale).clamp(-550.0, 550.0);
                self.execute_command(&format!("ROVER GOTO {:.0} {:.0}", wx, wy));
            }
        }

        let topo_stroke = Stroke::new(0.8, Color32::from_rgb(24, 52, 38));
        for r_m in [120.0, 260.0, 400.0, 520.0] {
            painter.circle_stroke(center, r_m * scale, topo_stroke);
        }

        for n in 0..5 {
            let nx = center.x + self.interferometer.node_xy_m[n][0] * scale;
            let ny = center.y - self.interferometer.node_xy_m[n][1] * scale;
            let np = Pos2::new(nx, ny);
            let hp = self.inst.array_node_health[n];
            let col = if hp >= 90.0 {
                Color32::from_rgb(0, 225, 135)
            } else {
                Color32::from_rgb(240, 155, 50)
            };
            painter.circle_stroke(np, 6.0, Stroke::new(1.4, col));
            painter.text(
                np + Vec2::new(8.0, -5.0),
                egui::Align2::LEFT_CENTER,
                format!("N{} ({:.0}%)", n, hp),
                FontId::monospace(10.0),
                col,
            );
        }

        let rp = Pos2::new(
            center.x + self.rover.pos_m[0] * scale,
            center.y - self.rover.pos_m[1] * scale,
        );
        let wp = Pos2::new(
            center.x + self.rover.target_m[0] * scale,
            center.y - self.rover.target_m[1] * scale,
        );
        painter.line_segment(
            [rp, wp],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(245, 200, 75, 160)),
        );
        painter.circle_filled(rp, 4.5, Color32::from_rgb(95, 205, 255));

        self.apply_crt_overlay(&painter, rect);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::from_rgb(45, 90, 70)));
    }

    fn draw_frame_inspector(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "CCSDS TELEMETRY FRAME INSPECTOR // SPOOFED DETECTED: {} | QUARANTINED: {}",
                    self.inspector.spoof_detected_count, self.inspector.quarantined_count
                ))
                .font(FontId::monospace(11.5))
                .strong(),
            );
            if ui
                .button(RichText::new("RUN CRC AUDIT").font(FontId::monospace(10.5)))
                .clicked()
            {
                self.execute_command("AUDIT");
            }
        });

        let mut quarantine_target = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for f in self.inspector.frames.iter().rev() {
                let crc_ok = f.computed_crc == f.packet_crc;
                let row_col = if f.quarantined {
                    Color32::from_rgb(105, 130, 115)
                } else if !crc_ok || f.spoof_flag {
                    Color32::from_rgb(240, 95, 75)
                } else {
                    Color32::from_rgb(175, 235, 205)
                };

                let mut hex_str = String::with_capacity(96);
                for (idx, b) in f.bytes.iter().enumerate() {
                    if idx == 2 || idx == 10 || idx == 30 {
                        hex_str.push_str("| ");
                    }
                    hex_str.push_str(&format!("{:02X} ", b));
                }

                ui.horizontal(|ui| {
                    let status_tag = if f.quarantined {
                        "[PURGED]"
                    } else if !crc_ok {
                        "[CRC-ERR]"
                    } else {
                        "[VALID]  "
                    };
                    ui.label(
                        RichText::new(format!(
                            "#{} {:<8} {} {} (CALC:{:04X}/PKT:{:04X})",
                            f.frame_id,
                            f.subsystem,
                            status_tag,
                            hex_str,
                            f.computed_crc,
                            f.packet_crc
                        ))
                        .font(FontId::monospace(10.5))
                        .color(row_col),
                    );
                    if !f.quarantined && !crc_ok {
                        if ui
                            .button(RichText::new("QUARANTINE").font(FontId::monospace(10.0)))
                            .clicked()
                        {
                            quarantine_target = Some(f.frame_id);
                        }
                    }
                });
            }
        });

        if let Some(id) = quarantine_target {
            self.execute_command(&format!("QUARANTINE {}", id));
        }
    }

    fn draw_astrometry_clock_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "ASTROMETRIC STAR-TRACKER & RUBIDIUM CLOCK // RB DRIFT: {:+.2} μs ({:.3} μs/s) | BIAS: ({:+.3}°, {:+.3}°)",
                    self.inst.rb_clock_drift_us,
                    self.inst.rb_clock_rate_us_s,
                    self.inst.tracker_bias_ra_deg,
                    self.inst.tracker_bias_dec_deg
                ))
                .font(FontId::monospace(11.5))
                .strong()
                .color(Color32::from_rgb(245, 200, 75)),
            );
            if ui
                .button(RichText::new("DISCIPLINE RB CLOCK (1PPS)").font(FontId::monospace(10.5)))
                .clicked()
            {
                self.execute_command("CALIBRATE CLOCK");
            }
            if ui
                .button(RichText::new("ZERO TRACKER ON QUASAR").font(FontId::monospace(10.5)))
                .clicked()
            {
                self.execute_command("CALIBRATE TRACKER");
            }
            for q in self.truth.quasars.clone() {
                if ui
                    .button(
                        RichText::new(format!("SLEW {}", q.catalog_id)).font(FontId::monospace(10.0)),
                    )
                    .clicked()
                {
                    self.execute_command(&format!("SLEW {:.2} {:.2}", q.ra_deg, q.dec_deg));
                }
            }
        });

        ui.add_space(4.0);
        let desired_size = Vec2::new(ui.available_width(), ui.available_height());
        let (rect, _) = ui.allocate_exact_size(desired_size, egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(6, 11, 9));

        let center = rect.center();
        let rad = (rect.width().min(rect.height()) * 0.42).max(24.0);
        let grat = Stroke::new(0.85, Color32::from_rgb(26, 58, 44));
        for f in [0.25, 0.5, 0.75, 1.0] {
            painter.circle_stroke(center, rad * f, grat);
        }
        painter.line_segment(
            [Pos2::new(center.x - rad, center.y), Pos2::new(center.x + rad, center.y)],
            grat,
        );
        painter.line_segment(
            [Pos2::new(center.x, center.y - rad), Pos2::new(center.x, center.y + rad)],
            grat,
        );

        for q in &self.truth.quasars {
            let mut dra = q.ra_deg - self.inst.actual_ra;
            if dra > 180.0 {
                dra -= 360.0;
            } else if dra < -180.0 {
                dra += 360.0;
            }
            let ddec = q.dec_deg - self.inst.actual_dec;
            if dra.abs() < 12.0 && ddec.abs() < 12.0 {
                let scale = rad / 12.0;
                let true_pos = Pos2::new(center.x + dra * scale, center.y - ddec * scale);
                let app_pos = Pos2::new(
                    true_pos.x + self.inst.tracker_bias_ra_deg * scale * 6.0,
                    true_pos.y - self.inst.tracker_bias_dec_deg * scale * 6.0,
                );
                painter.circle_stroke(true_pos, 5.0, Stroke::new(1.3, Color32::from_rgb(0, 230, 145)));
                painter.circle_filled(app_pos, 3.5, Color32::from_rgb(245, 105, 75));
                painter.line_segment(
                    [true_pos, app_pos],
                    Stroke::new(1.0, Color32::from_rgb(245, 200, 75)),
                );
                painter.text(
                    true_pos + Vec2::new(8.0, -6.0),
                    egui::Align2::LEFT_CENTER,
                    format!("{} ({:.1} Jy)", q.catalog_id, q.flux_jy),
                    FontId::monospace(10.5),
                    Color32::from_rgb(185, 235, 205),
                );
            }
        }

        let cme_status = if self.truth.cme_storm_active {
            format!(
                "CME STORM ACTIVE | Np: {:.1} cm^-3 | RM: +{:.2} rad/m^2",
                self.truth.cme_plasma_density_cm3, self.truth.cme_faraday_rm
            )
        } else {
            format!(
                "SOLAR WIND NOMINAL | NEXT CME SHOCK ETA: {:.0}s",
                self.truth.cme_eta_sec
            )
        };
        painter.text(
            rect.left_bottom() + Vec2::new(10.0, -10.0),
            egui::Align2::LEFT_BOTTOM,
            cme_status,
            FontId::monospace(11.0),
            if self.truth.cme_storm_active {
                Color32::from_rgb(245, 105, 75)
            } else {
                Color32::from_rgb(110, 220, 170)
            },
        );

        self.apply_crt_overlay(&painter, rect);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::from_rgb(45, 90, 70)));
    }

    fn draw_comms_uplink_view(&mut self, ui: &mut egui::Ui) {
        let snap = self.live_feeds.lock().unwrap().clone();

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "ORBITAL RELAY & L2 DIRECTIVE CONSOLE // LRO (NORAD 35315): EL {:+.1}° | RNG {:.0} km | INC {:.2}° | OMEGA-KEY: {}",
                    snap.lro_elevation_deg,
                    snap.lro_range_km,
                    snap.lro_inclination_deg,
                    if self.comms.cipher_key_unlocked {
                        "UNLOCKED"
                    } else {
                        "LOCKED (REQ STAGE 2)"
                    }
                ))
                .font(FontId::monospace(11.5))
                .strong()
                .color(Color32::from_rgb(95, 205, 255)),
            );
            if ui
                .button(RichText::new("DECRYPT ALL PENDING").font(FontId::monospace(10.5)))
                .clicked()
            {
                self.execute_command("DECRYPT");
            }
            if ui
                .button(RichText::new("TOGGLE L2 TX (+145W)").font(FontId::monospace(10.5)))
                .clicked()
            {
                self.execute_command("TX");
            }
        });

        ui.add_space(6.0);

        let total_w = ui.available_width();
        let avail_h = ui.available_height();
        let left_w = (total_w * 0.62).max(380.0);
        let right_w = (total_w - left_w - 10.0).max(240.0);

        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(left_w);
                ui.label(
                    RichText::new("HOUSTON / L2 ENCRYPTED DIRECTIVE QUEUE")
                        .font(FontId::monospace(11.0))
                        .strong(),
                );
                ui.add_space(4.0);

                let mut pending_reply_code: Option<String> = None;
                let mut trigger_decrypt = false;

                egui::ScrollArea::vertical()
                    .max_height((avail_h - 28.0).max(200.0))
                    .show(ui, |ui| {
                        for d in &self.comms.directives {
                            let frame_col = if d.replied {
                                Color32::from_rgb(0, 225, 135)
                            } else if d.decrypted {
                                Color32::from_rgb(245, 200, 75)
                            } else if d.received {
                                Color32::from_rgb(240, 105, 75)
                            } else {
                                Color32::from_rgb(80, 105, 90)
                            };

                            egui::Frame::none()
                                .fill(Color32::from_rgb(13, 19, 16))
                                .stroke(Stroke::new(1.0, frame_col))
                                .inner_margin(8.0)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let state_str = if !d.received {
                                            "AWAITING ORBITAL PASS"
                                        } else if d.replied {
                                            "VERIFIED & ACKNOWLEDGED"
                                        } else if d.decrypted {
                                            "DECRYPTED — READY FOR UPLINK"
                                        } else {
                                            "ENCRYPTED CIPHERTEXT"
                                        };
                                        ui.label(
                                            RichText::new(format!(
                                                "{} // {} [{}]",
                                                d.id, d.title, state_str
                                            ))
                                            .font(FontId::monospace(11.5))
                                            .strong()
                                            .color(frame_col),
                                        );
                                    });

                                    ui.add_space(3.0);
                                    let body_text = if !d.received {
                                        "[NO CARRIER — ADVANCE CAMPAIGN OR ANOMALY STAGE]"
                                    } else if d.decrypted {
                                        d.decrypted_text.as_str()
                                    } else {
                                        d.encrypted_payload.as_str()
                                    };
                                    ui.label(
                                        RichText::new(body_text).font(FontId::monospace(10.5)),
                                    );

                                    if d.received {
                                        ui.add_space(5.0);
                                        ui.horizontal(|ui| {
                                            if !d.decrypted {
                                                if ui
                                                    .button(
                                                        RichText::new("DECRYPT DIRECTIVE")
                                                            .font(FontId::monospace(10.5)),
                                                    )
                                                    .clicked()
                                                {
                                                    trigger_decrypt = true;
                                                }
                                            } else if !d.replied {
                                                if ui
                                                    .button(
                                                        RichText::new(format!(
                                                            "TRANSMIT REPLY AUTH: {}",
                                                            d.auth_code
                                                        ))
                                                        .font(FontId::monospace(10.5))
                                                        .color(Color32::from_rgb(0, 235, 150)),
                                                    )
                                                    .clicked()
                                                {
                                                    pending_reply_code = Some(d.auth_code.clone());
                                                }
                                            } else {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "HANDSHAKE CONFIRMED ({})",
                                                        d.auth_code
                                                    ))
                                                    .font(FontId::monospace(10.5))
                                                    .color(Color32::from_rgb(0, 225, 135)),
                                                );
                                            }
                                        });
                                    }
                                });
                            ui.add_space(6.0);
                        }
                    });

                if trigger_decrypt {
                    self.execute_command("DECRYPT");
                }
                if let Some(code) = pending_reply_code {
                    self.execute_command(&format!("REPLY {}", code));
                }
            });

            ui.vertical(|ui| {
                ui.set_width(right_w);
                ui.label(
                    RichText::new("CRATER DAEDALUS SKY HORIZON (LRO & L2 RELAY)")
                        .font(FontId::monospace(11.0))
                        .strong(),
                );
                let radar_h = (avail_h - 28.0).max(200.0);
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(right_w, radar_h), egui::Sense::hover());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, Color32::from_rgb(6, 11, 9));

                let center = rect.center();
                let rad = (rect.width().min(rect.height()) * 0.42).max(24.0);
                let grat = Stroke::new(0.85, Color32::from_rgb(26, 58, 44));
                for f in [0.33, 0.66, 1.0] {
                    painter.circle_stroke(center, rad * f, grat);
                }
                painter.line_segment(
                    [Pos2::new(center.x - rad, center.y), Pos2::new(center.x + rad, center.y)],
                    grat,
                );
                painter.line_segment(
                    [Pos2::new(center.x, center.y - rad), Pos2::new(center.x, center.y + rad)],
                    grat,
                );

                let lro_r = ((90.0 - snap.lro_elevation_deg.clamp(-30.0, 90.0)) / 90.0) * rad;
                let lro_az = (self.truth.mission_time_sec * 0.03).rem_euclid(std::f64::consts::TAU) as f32 + 0.6;
                let lro_pos = Pos2::new(
                    center.x + lro_r * lro_az.cos(),
                    center.y - lro_r * lro_az.sin(),
                );
                let lro_col = if snap.lro_elevation_deg > 0.0 {
                    Color32::from_rgb(95, 205, 255)
                } else {
                    Color32::from_rgb(240, 105, 75)
                };
                painter.circle_filled(lro_pos, 4.5, lro_col);
                painter.text(
                    lro_pos + Vec2::new(7.0, -5.0),
                    egui::Align2::LEFT_CENTER,
                    format!("LRO ({:+.1}°)", snap.lro_elevation_deg),
                    FontId::monospace(10.0),
                    lro_col,
                );

                let l2_r =
                    ((90.0 - self.truth.l2_relay_elevation_deg.clamp(-30.0, 90.0)) / 90.0) * rad;
                let l2_az = -((self.truth.mission_time_sec * 0.015).rem_euclid(std::f64::consts::TAU) as f32) + 2.1;
                let l2_pos = Pos2::new(
                    center.x + l2_r * l2_az.cos(),
                    center.y - l2_r * l2_az.sin(),
                );
                let l2_col = if self.truth.l2_relay_elevation_deg > 0.0 {
                    Color32::from_rgb(0, 230, 145)
                } else {
                    Color32::from_rgb(245, 175, 55)
                };
                painter.circle_stroke(l2_pos, 5.0, Stroke::new(1.4, l2_col));
                painter.text(
                    l2_pos + Vec2::new(7.0, -5.0),
                    egui::Align2::LEFT_CENTER,
                    format!("L2-SAT ({:+.1}°)", self.truth.l2_relay_elevation_deg),
                    FontId::monospace(10.0),
                    l2_col,
                );

                self.apply_crt_overlay(&painter, rect);
                painter.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::from_rgb(45, 90, 70)));
            });
        });
    }
}

impl eframe::App for LunarTerminalApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.draw_frame(ctx);
    }
}

impl LunarTerminalApp {
    fn draw_tutorial(&mut self, ctx: &egui::Context) {
        let Some(step) = self.tutorial.current() else {
            return;
        };
        let done = self.tutorial.step_is_done();
        let status = self.tutorial.status(self);
        let green = Color32::from_rgb(0, 230, 145);
        let amber = Color32::from_rgb(245, 200, 75);

        egui::TopBottomPanel::top("tutorial_panel").show(ctx, |ui| {
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "GUIDE {}/{}  {}",
                        self.tutorial.step + 1,
                        STEPS.len(),
                        step.title
                    ))
                    .font(FontId::monospace(13.0))
                    .strong()
                    .color(if done { green } else { amber }),
                );
                if done {
                    ui.label(RichText::new("DONE").font(FontId::monospace(13.0)).color(green));
                } else if let Some(status) = status {
                    ui.label(
                        RichText::new(status)
                            .font(FontId::monospace(12.0))
                            .color(Color32::from_rgb(95, 205, 255)),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("SKIP GUIDE").clicked() {
                        self.execute_command("GUIDE OFF");
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(step.text).font(FontId::monospace(12.0)));
                let label = match step.action {
                    StepAction::Type(cmd) => format!("TYPE: {cmd}"),
                    StepAction::Open(_, key) => format!("PRESS {key}"),
                };
                let button = egui::Button::new(
                    RichText::new(label).font(FontId::monospace(12.0)).strong(),
                );
                if ui.add_enabled(!done, button).clicked() {
                    match step.action {
                        // Fill in the command line so the player still presses Enter.
                        StepAction::Type(cmd) => {
                            self.cmd_input = cmd.into();
                            self.focus_cmd = true;
                        }
                        StepAction::Open(mode, _) => self.switch_mode(mode),
                    }
                }
            });
            ui.add_space(3.0);
        });
    }

    fn draw_frame(&mut self, ctx: &egui::Context) {
        self.handle_hotkeys(ctx);

        let now = ctx.input(|i| i.time);
        let dt = if self.last_frame_time == 0.0 {
            0.016
        } else {
            (now - self.last_frame_time).min(0.1)
        };
        self.last_frame_time = now;

        self.observatory.watch(
            self.use_live_data,
            self.inst.mode == InstrumentMode::LiveSky,
            self.live_view.tab,
            self.live_view.sun_band,
        );
        self.update_simulation(dt as f32);
        ctx.request_repaint();

        let mut style = (*ctx.style()).clone();
        style.visuals.window_fill = Color32::from_rgb(10, 14, 12);
        style.visuals.panel_fill = Color32::from_rgb(10, 14, 12);
        style.visuals.override_text_color = Some(Color32::from_rgb(185, 235, 205));
        ctx.set_style(style);

        if self.show_debrief_modal {
            egui::Window::new("POST-MISSION DEBRIEFING REPORT")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    if let Some(ref text) = self.campaign.debrief_text {
                        ui.label(RichText::new(text).font(FontId::monospace(11.5)));
                    }
                    ui.add_space(8.0);
                    if ui.button("CLOSE DEBRIEFING").clicked() {
                        self.show_debrief_modal = false;
                    }
                });
        }

        egui::TopBottomPanel::top("telemetry_header").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("DAEDALUS-01")
                        .font(FontId::monospace(14.0))
                        .strong()
                        .color(Color32::from_rgb(0, 220, 130)),
                );
                ui.separator();
                ui.label(
                    RichText::new(format!("MET:{:.0}s", self.truth.mission_time_sec))
                        .font(FontId::monospace(12.0)),
                );
                ui.separator();
                let bat_pct = (self.facility.battery_wh / self.facility.battery_capacity_wh) * 100.0;
                ui.label(
                    RichText::new(format!(
                        "PWR:{:+.0}W ({:.0}%)",
                        self.facility.net_power_w, bat_pct
                    ))
                    .font(FontId::monospace(12.0)),
                );
                ui.separator();
                ui.label(
                    RichText::new(format!(
                        "BAY:{:.0}K | CRYO:{:.1}K",
                        self.facility.bay_temp_k, self.inst.cryo_temp_k
                    ))
                    .font(FontId::monospace(12.0)),
                );
                ui.separator();
                let relay_status = if self.truth.l2_relay_elevation_deg > 0.0 {
                    format!("RELAY:+{:.1}° [LOCK]", self.truth.l2_relay_elevation_deg)
                } else {
                    format!("RELAY:{:.1}° [OCCULT]", self.truth.l2_relay_elevation_deg)
                };
                ui.label(RichText::new(relay_status).font(FontId::monospace(12.0)));
                ui.separator();
                ui.checkbox(&mut self.use_live_data, "LIVE FEED");
                ui.label(
                    RichText::new(&self.live_status_banner)
                        .font(FontId::monospace(11.0))
                        .color(if self.use_live_data {
                            Color32::from_rgb(95, 205, 255)
                        } else {
                            Color32::from_rgb(130, 155, 140)
                        }),
                );
            });

            ui.separator();

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let short_labels = [
                    "F1:VLF/FOLD",
                    "F2:SEISMIC",
                    "F3:PHOTOM",
                    "F4:STOKES",
                    "F5:SEARCH",
                    "F6:(u,v)CLEAN",
                    "F7:21-CM",
                    "F8:ROVER",
                    "F9:CCSDS",
                    "F10:CAL/CLK",
                    "F11:L2/LRO",
                    "F12:LIVE",
                ];
                for idx in 0..short_labels.len() {
                    if let Some(mode) = InstrumentMode::from_hotkey_index(idx) {
                        let selected = self.inst.mode == mode;
                        let btn = egui::SelectableLabel::new(
                            selected,
                            RichText::new(short_labels[idx]).font(FontId::monospace(11.5)),
                        );
                        if ui.add(btn).clicked() {
                            self.switch_mode(mode);
                        }
                    }
                }
                ui.separator();
                ui.label(
                    RichText::new(self.campaign.current_objective())
                        .font(FontId::monospace(11.0))
                        .color(Color32::from_rgb(245, 200, 75)),
                );
            });
        });

        self.draw_tutorial(ctx);

        egui::TopBottomPanel::bottom("console_panel")
            .resizable(true)
            .default_height(132.0)
            .show(ctx, |ui| {
                let total_w = ui.available_width();
                let log_w = (total_w * 0.66).max(420.0);
                let ops_w = (total_w - log_w - 10.0).max(240.0);

                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(log_w);
                        egui::ScrollArea::vertical()
                            .max_height(92.0)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                for line in &self.logs {
                                    let color = if line.contains("CRIT:") || line.contains("ALERT:") {
                                        Color32::from_rgb(240, 105, 75)
                                    } else if line.contains("EVENT [")
                                        || line.contains("COMMS [")
                                        || line.contains("CAMPAIGN [")
                                        || line.contains("SPACE-WX [")
                                        || line.contains("USGS:")
                                    {
                                        Color32::from_rgb(245, 200, 75)
                                    } else {
                                        Color32::from_rgb(185, 235, 205)
                                    };
                                    ui.label(
                                        RichText::new(line)
                                            .font(FontId::monospace(11.0))
                                            .color(color),
                                    );
                                }
                            });

                        ui.horizontal(|ui| {
                            ui.label(RichText::new("CMD>").font(FontId::monospace(12.5)).strong());
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.cmd_input)
                                    .font(FontId::monospace(12.5))
                                    .desired_width(ui.available_width()),
                            );
                            if self.focus_cmd {
                                self.focus_cmd = false;
                                resp.request_focus();
                            }
                            if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                let cmd = self.cmd_input.clone();
                                self.cmd_input.clear();
                                self.execute_command(&cmd);
                                resp.request_focus();
                            }
                        });
                    });

                    ui.separator();

                    ui.vertical(|ui| {
                        ui.set_width(ops_w);
                        ui.horizontal(|ui| {
                            if ui
                                .button(RichText::new("DEBRIEF").font(FontId::monospace(10.0)))
                                .clicked()
                            {
                                self.execute_command("DEBRIEF");
                            }
                            if ui
                                .button(RichText::new("SAVE").font(FontId::monospace(10.0)))
                                .clicked()
                            {
                                self.execute_command("SAVE");
                            }
                            if ui
                                .button(RichText::new("LOAD").font(FontId::monospace(10.0)))
                                .clicked()
                            {
                                self.execute_command("LOAD");
                            }
                            if ui
                                .button(RichText::new("EXPORT").font(FontId::monospace(10.0)))
                                .clicked()
                            {
                                self.execute_command("EXPORT");
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui
                                .button(RichText::new("DECRYPT L2").font(FontId::monospace(10.0)))
                                .clicked()
                            {
                                self.execute_command("DECRYPT");
                            }
                            if ui
                                .button(RichText::new("COMMS TAB").font(FontId::monospace(10.0)))
                                .clicked()
                            {
                                self.switch_mode(InstrumentMode::CommsUplink);
                            }
                        });
                        for d in &self.comms.directives {
                            if d.received {
                                let badge = if d.replied {
                                    "[OK]"
                                } else if d.decrypted {
                                    "[OPEN]"
                                } else {
                                    "[ENC]"
                                };
                                ui.label(
                                    RichText::new(format!("{} {} {}", badge, d.id, d.title))
                                        .font(FontId::monospace(10.0)),
                                );
                            }
                        }
                    });
                });
            });

        egui::SidePanel::left("control_deck")
            .resizable(false)
            .default_width(345.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("ARRAY POINTING (J2000 SKY MAP)")
                            .font(FontId::monospace(11.5))
                            .strong(),
                    );
                    self.draw_sky_map(ui);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "ACT: {:.2}°, {:+.2}°",
                                self.inst.actual_ra, self.inst.actual_dec
                            ))
                            .font(FontId::monospace(10.5)),
                        );
                        ui.checkbox(&mut self.inst.libration_comp_enabled, "LIB COMP (+40W)");
                    });
                    if ui
                        .add(
                            egui::Slider::new(&mut self.inst.target_ra, 0.0..=360.0)
                                .text("TGT RA°"),
                        )
                        .changed()
                    {
                        self.fold.reset();
                    }
                    if ui
                        .add(
                            egui::Slider::new(&mut self.inst.target_dec, -90.0..=90.0)
                                .text("TGT DEC°"),
                        )
                        .changed()
                    {
                        self.fold.reset();
                    }

                    ui.separator();
                    ui.label(
                        RichText::new("DSP, EPOCH FOLD & CPAL AUDIO")
                            .font(FontId::monospace(11.5))
                            .strong(),
                    );
                    if ui
                        .add(
                            egui::Slider::new(&mut self.inst.bfo_freq_mhz, 0.5..=BAND_MHZ)
                                .text("BFO MHz"),
                        )
                        .changed()
                    {
                        self.fold.reset();
                    }
                    if ui
                        .add(
                            egui::Slider::new(&mut self.inst.dedispersion_dm, 0.0..=200.0)
                                .text("DM pc/cm³"),
                        )
                        .changed()
                    {
                        self.fold.reset();
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Slider::new(&mut self.fold.fold_period_sec, 0.10..=4.00)
                                    .text("FOLD P(s)"),
                            )
                            .changed()
                        {
                            self.fold.reset();
                        }
                        if ui.button("RST").clicked() {
                            self.fold.reset();
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.audio_enabled, "AUDIO");
                        ui.checkbox(&mut self.inst.crt_scanlines, "CRT FX");
                        ui.add(
                            egui::Slider::new(&mut self.audio_volume, 0.0..=1.0).text("AF GAIN"),
                        );
                    });

                    ui.separator();
                    ui.label(
                        RichText::new("INTERFEROMETER NODES & FACILITY")
                            .font(FontId::monospace(11.5))
                            .strong(),
                    );
                    ui.horizontal(|ui| {
                        for n in 0..5 {
                            ui.checkbox(&mut self.inst.array_nodes_online[n], format!("N{}", n));
                        }
                    });
                    let (sun, color) = if self.truth.is_day() {
                        (format!("DAY: SUN {:.0}° UP", self.truth.sun_deg), Color32::from_rgb(245, 200, 75))
                    } else {
                        (
                            format!("NIGHT: SUN {:.0}° DOWN", -self.truth.sun_deg),
                            Color32::from_rgb(95, 205, 255),
                        )
                    };
                    ui.label(
                        RichText::new(format!(
                            "{sun}, SOLAR {:.0}W{}",
                            self.facility.generation_w - ISOTOPE_POWER_W,
                            if self.truth.sun_simulated { " (PRACTICE)" } else { "" }
                        ))
                        .font(FontId::monospace(11.0))
                        .color(color),
                    )
                    .on_hover_text(daedalus_sun_report(self.truth.sun_time()));
                    ui.checkbox(&mut self.inst.cryo_active, "HELIUM CRYOCOOLER (+175W)");
                    ui.checkbox(&mut self.inst.high_voltage_enabled, "ARRAY PREAMP HV (+130W)");
                    ui.checkbox(
                        &mut self.facility.radiators_deployed,
                        format!("RADIATORS ({:.0}% HP)", self.facility.radiator_health_pct),
                    );
                    let can_tx =
                        self.truth.l2_relay_elevation_deg > 0.0 && self.facility.storage_mb > 0.1;
                    if ui
                        .add_enabled(
                            can_tx || self.facility.transmitting,
                            egui::Button::new(
                                RichText::new("TRANSMIT PACKETS TO RELAY (+145W)")
                                    .font(FontId::monospace(10.5)),
                            ),
                        )
                        .clicked()
                    {
                        self.execute_command("TX");
                    }
                });
            });

        egui::CentralPanel::default().show(ctx, |ui| match self.inst.mode {
            InstrumentMode::VlfRadioArray => {
                let total_w = ui.available_width();
                let avail_h = ui.available_height();
                let left_w = (total_w * 0.54).max(320.0);
                let right_w = (total_w - left_w - 10.0).max(260.0);

                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(left_w);
                        ui.label(
                            RichText::new(format!(
                                "DYNAMIC WATERFALL [0.0—30.0 MHz] // BFO: {:.2} MHz",
                                self.inst.bfo_freq_mhz
                            ))
                            .font(FontId::monospace(11.5))
                            .strong(),
                        );
                        self.draw_waterfall_sized(ui, (avail_h - 24.0).max(220.0));
                    });

                    ui.vertical(|ui| {
                        ui.set_width(right_w);
                        let half_h = ((avail_h - 52.0) * 0.5).max(120.0);

                        ui.label(
                            RichText::new("REAL-TIME FFT PSD (dBFS vs MHz)")
                                .font(FontId::monospace(11.5))
                                .strong(),
                        );
                        let psd_points: PlotPoints = self
                            .latest_spectrum_db
                            .iter()
                            .enumerate()
                            .map(|(k, &db)| {
                                let freq_mhz =
                                    (k as f64 / (FFT_SIZE / 2) as f64) * BAND_MHZ as f64;
                                [freq_mhz, db as f64]
                            })
                            .collect();

                        Plot::new("fft_psd_plot")
                            .height(half_h)
                            .include_y(-100.0)
                            .include_y(-10.0)
                            .show(ui, |plot_ui| {
                                plot_ui.line(
                                    Line::new(psd_points)
                                        .color(Color32::from_rgb(0, 230, 140))
                                        .width(1.5),
                                );
                            });

                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "EPOCH FOLD (P={:.4}s | N={} | SNR={:.2}σ{})",
                                self.fold.fold_period_sec,
                                self.fold.total_samples,
                                self.fold.snr_sigma,
                                if self.fold.is_locked() {
                                    " LOCKED"
                                } else if self.fold.is_ready() {
                                    ""
                                } else {
                                    " ACQUIRING"
                                }
                            ))
                            .font(FontId::monospace(11.5))
                            .strong(),
                        );
                        let fold_points: PlotPoints = self.fold.normalized_profile().into();
                        Plot::new("epoch_fold_plot")
                            .height(half_h)
                            .include_x(0.0)
                            .include_x(1.0)
                            .include_y(-0.05)
                            .include_y(1.1)
                            .show(ui, |plot_ui| {
                                plot_ui.line(
                                    Line::new(fold_points)
                                        .color(Color32::from_rgb(245, 195, 65))
                                        .width(1.8),
                                );
                            });
                    });
                });
            }
            InstrumentMode::Seismometer => self.draw_triaxial_seismic_view(ui),
            InstrumentMode::TransitPhotometer => {
                ui.label(
                    RichText::new(if self.truth.is_day() {
                        "TRANSIT PHOTOMETRY (RELATIVE FLUX) // DAYTIME: SCATTERED SUNLIGHT ADDS NOISE"
                    } else {
                        "TRANSIT PHOTOMETRY (RELATIVE FLUX) // LUNAR NIGHT: BEST CONDITIONS"
                    })
                        .font(FontId::monospace(11.5))
                        .strong(),
                );
                let points: PlotPoints = self
                    .photometer_buffer
                    .iter()
                    .enumerate()
                    .map(|(i, &v)| [i as f64, v as f64])
                    .collect();
                Plot::new("photometer_plot")
                    .height(ui.available_height())
                    .include_y(0.985)
                    .include_y(1.005)
                    .show(ui, |plot_ui| {
                        plot_ui.line(
                            Line::new(points)
                                .color(Color32::from_rgb(90, 200, 255))
                                .width(1.5),
                        );
                    });
            }
            InstrumentMode::PolarizationScope => self.draw_polarization_scope(ui),
            InstrumentMode::BlindSearchMatrix => self.draw_blind_search_matrix(ui),
            InstrumentMode::InterferometerUv => self.draw_interferometer_view(ui),
            InstrumentMode::Cosmology21Cm => self.draw_cosmology_21cm_view(ui),
            InstrumentMode::RoverTelemetry => self.draw_rover_console(ui),
            InstrumentMode::FrameInspector => self.draw_frame_inspector(ui),
            InstrumentMode::AstrometryClock => self.draw_astrometry_clock_view(ui),
            InstrumentMode::CommsUplink => self.draw_comms_uplink_view(ui),
            InstrumentMode::LiveSky => self.draw_live_view(ui),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A realistic start time: the app seeds mission time from the Unix clock.
    const UNIX_START: f64 = 1_797_148_687.8;
    const FRAME_DT: f64 = 1.0 / 60.0;

    #[test]
    fn test_sim_clock_advances_every_frame_at_unix_time() {
        let mut truth = UniverseTruth::new(AnomalyProfile::classic());
        truth.mission_time_sec = UNIX_START;
        truth.step(FRAME_DT, 0);

        let mut quakes = 0;
        let mut epicenters = Vec::new();
        for _ in 0..(60 * 60) {
            let (cycle, since, elev) = (
                truth.last_quake_cycle_id,
                truth.since_quake_sec(),
                truth.l2_relay_elevation_deg,
            );
            truth.step(FRAME_DT, 0);
            assert_ne!(truth.l2_relay_elevation_deg, elev, "relay elevation froze");
            if truth.last_quake_cycle_id != cycle {
                quakes += 1;
                epicenters.push((
                    truth.active_quake.epicenter_x_km,
                    truth.active_quake.epicenter_y_km,
                ));
                assert_eq!(truth.since_quake_sec(), 0.0);
            } else {
                let advanced = truth.since_quake_sec() - since;
                assert!((advanced - FRAME_DT as f32).abs() < 1e-3, "quake clock: {advanced}");
            }
        }
        // 22 s quake cycle over 60 s
        assert!((2..=3).contains(&quakes), "quakes = {quakes}");
        assert_ne!(epicenters[0], epicenters[1]);
    }

    #[test]
    fn test_fold_fills_bins_and_recovers_pulse_at_unix_time() {
        let period = 0.7145_f32;
        let fold_with = |trial_period: f32| {
            let mut fold = FoldAnalyzer::new();
            fold.fold_period_sec = trial_period;
            for n in 0..(60 * 30) {
                let t = UNIX_START + n as f64 * FRAME_DT;
                let power = if phase_at(t, period) < 0.12 { 1.0 } else { 0.0 };
                fold.push_sample(t, power);
            }
            fold
        };

        let matched = fold_with(period);
        assert!(matched.bins_count.iter().all(|&c| c > 0), "fold phase froze");
        let wrong = fold_with(0.9);
        assert!(
            matched.snr_sigma > 1.5 * wrong.snr_sigma,
            "matched {} vs wrong {}",
            matched.snr_sigma,
            wrong.snr_sigma
        );
    }

    /// Folds a noisy pulsar (or pure noise) and returns whether it ever locked, and when.
    fn first_lock_sec(src: Option<f32>, trial: f32, seed: u64) -> Option<f64> {
        let mut rng = StdRng::seed_from_u64(seed);
        let noise = Normal::new(0.0_f32, 0.13).unwrap();
        let mut fold = FoldAnalyzer::new();
        fold.fold_period_sec = trial;
        let start = UNIX_START + seed as f64 * 0.137;
        for n in 0..(60 * 45) {
            let t = start + n as f64 * FRAME_DT;
            let pulse = src.map_or(0.0, |p| if phase_at(t, p) < 0.12 { 0.9 } else { 0.07 });
            fold.push_sample(t, noise.sample(&mut rng).abs() + pulse);
            if fold.is_locked() {
                return Some(t - start);
            }
        }
        None
    }

    #[test]
    fn test_fold_lock_needs_real_pulse_and_enough_data() {
        for seed in 0..10 {
            for period in [0.7145, 1.6180] {
                let locked_at = first_lock_sec(Some(period), period, seed);
                assert!(
                    locked_at.is_some_and(|t| (9.99..12.0).contains(&t)),
                    "P={period} seed={seed}: {locked_at:?}"
                );
                assert_eq!(first_lock_sec(None, period, seed), None, "noise locked");
            }
            for wrong in [0.5, 0.9, 1.0, 3.3, 5.0] {
                assert_eq!(first_lock_sec(Some(0.7145), wrong, seed), None, "P={wrong} locked");
            }
        }
    }

    fn temp_file(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("lfo-test-{}-{name}", std::process::id()))
    }

    /// The app with no window, sound or network.
    fn offline_app() -> LunarTerminalApp {
        offline_app_with(AnomalyProfile::classic())
    }

    fn random_anomaly(seed: u64) -> AnomalyProfile {
        AnomalyProfile::random(
            &mut StdRng::seed_from_u64(seed),
            &UniverseTruth::catalogued_positions(),
        )
    }

    fn offline_app_with(anomaly: AnomalyProfile) -> LunarTerminalApp {
        let mut app = LunarTerminalApp::build(
            AudioBridge::new(),
            None,
            Arc::new(Mutex::new(LiveFeedSnapshot::default())),
            anomaly,
        );
        app.truth.mission_time_sec = UNIX_START;
        app.use_live_data = false;
        app.debrief_path = temp_file("debrief.txt");
        app
    }

    fn run_until(
        app: &mut LunarTerminalApp,
        what: &str,
        limit_sec: f32,
        done: impl Fn(&LunarTerminalApp) -> bool,
    ) {
        let dt = 1.0 / 30.0;
        for _ in 0..(limit_sec / dt) as usize {
            if done(app) {
                return;
            }
            app.update_simulation(dt);
            // Play sensibly: shelter the radiators while meteors are falling.
            app.facility.radiators_deployed = app.truth.micrometeorite_flux <= 0.2;
            // Do what the overheating alert says.
            if app.cryo_alert_active && app.facility.radiators_deployed && app.rover.active_task.is_none() {
                app.execute_command("ROVER CLEAN");
            }
        }
        let log: Vec<_> = app.logs.iter().rev().take(12).collect();
        panic!("never reached: {what}\nRA {:.1} DEC {:.1} HV {} cryo {:.1}K bay {:.0}K battery {:.0}Wh net {:.0}W\n{log:#?}", app.inst.actual_ra, app.inst.actual_dec, app.inst.high_voltage_enabled, app.inst.cryo_temp_k, app.facility.bay_temp_k, app.facility.battery_wh, app.facility.net_power_w);
    }

    fn relay_up(app: &LunarTerminalApp) -> bool {
        app.truth.l2_relay_elevation_deg > 5.0
    }

    fn wait(app: &mut LunarTerminalApp, sec: f32) {
        for _ in 0..(sec * 30.0) as usize {
            app.update_simulation(1.0 / 30.0);
        }
    }

    /// Solves chapter 3 using only what a player can see: the search area from DIR-104,
    /// the F5 signal strength, and the F1 spectrum.
    fn find_anomaly_from_instruments(app: &mut LunarTerminalApp) {
        app.execute_command("LIBCOMP ON");
        app.inst.tracker_bias_ra_deg = 0.0;
        app.inst.tracker_bias_dec_deg = 0.0;
        let a = &app.truth.anomaly;
        let (mut ra, mut dec) = (a.search_ra_deg, a.search_dec_deg);
        let mut settle = 14.0;
        for step in [7.0, 3.5] {
            let (ra0, dec0) = (ra, dec);
            let mut best = 0.0;
            for dy in [-1.0, 0.0, 1.0] {
                for dx in [-1.0, 0.0, 1.0] {
                    let (r, d) = (ra0 + dx * step, dec0 + dy * step);
                    app.execute_command(&format!("SLEW {r} {d}"));
                    wait(app, settle);
                    settle = 4.0;
                    if app.blind_search.best_snr > best {
                        (best, ra, dec) = (app.blind_search.best_snr, r, d);
                    }
                }
            }
        }
        app.execute_command(&format!("SLEW {ra} {dec}"));
        wait(app, 5.0);
        assert_eq!(app.anomaly.stage, 1, "not found: {:?}", app.truth.anomaly);

        app.execute_command("AUTOLOCK");
        wait(app, 25.0);
        assert_eq!(app.anomaly.stage, 1, "stage 2 without tuning the BFO");

        // Skip the first bins: that is where the receiver's slow wobble shows up.
        let mut peak = (0, f32::MIN);
        for _ in 0..90 {
            app.update_simulation(1.0 / 30.0);
            for (k, &db) in app.latest_spectrum_db.iter().enumerate().skip(8) {
                if db > peak.1 {
                    peak = (k, db);
                }
            }
        }
        let mhz = peak.0 as f32 / (FFT_SIZE / 2) as f32 * BAND_MHZ;
        assert!(
            (mhz - app.truth.anomaly.freq_mhz).abs() < 0.5,
            "spectrum peak {mhz}: {:?}",
            app.truth.anomaly
        );
        app.execute_command(&format!("BFO {mhz:.1}"));
        run_until(app, "anomaly stage 2", 40.0, |a| a.anomaly.stage >= 2);
    }

    #[test]
    fn test_random_anomalies_can_be_solved_from_the_instruments() {
        for seed in 100..112 {
            let mut app = offline_app_with(random_anomaly(seed));
            find_anomaly_from_instruments(&mut app);
        }
    }

    /// The near-regular array gives several spots of similar brightness, so this checks that
    /// the true position is one of them, not that it is the single brightest.
    #[test]
    fn test_interferometer_map_is_bright_at_the_source() {
        for (dra, ddec) in [(8.0, 0.0), (0.0, 8.0), (-6.0, -6.0)] {
            let mut app = offline_app_with(random_anomaly(3));
            app.inst.bfo_freq_mhz = 5.0;
            app.inst.actual_ra = app.truth.anomaly.ra_deg - dra;
            app.inst.actual_dec = app.truth.anomaly.dec_deg - ddec;
            for n in 0..14 {
                let t = UNIX_START + n as f64 * FRAME_DT;
                app.interferometer.update(t, &app.inst, &app.truth);
            }
            // The map spans 30 degrees
            let cell = |deg: f32| ((deg / 30.0 + 0.5) * (UV_GRID_SIZE - 1) as f32).round() as usize;
            let here = app.interferometer.dirty_map[cell(ddec)][cell(dra)];
            assert!(here > 0.9, "{here} at ({dra}, {ddec})");
        }
    }

    #[test]
    fn test_hints_lead_to_the_anomaly() {
        let mut app = offline_app_with(random_anomaly(5));
        app.execute_command("LIBCOMP ON");
        app.inst.tracker_bias_ra_deg = 0.0;
        app.inst.tracker_bias_dec_deg = 0.0;
        app.campaign.chapter = 3;
        app.comms.directives[1].received = true;
        app.execute_command("DECRYPT");
        for _ in 0..12 {
            let hint = app.hint();
            if let Some(cmd) = hint.split('\'').find(|p| p.starts_with("SLEW")) {
                app.execute_command(cmd);
                wait(&mut app, 16.0);
                continue;
            }
            let (mut ra, mut dec) = (app.inst.target_ra, app.inst.target_dec);
            ra += 3.0 * (hint.contains("RIGHT") as i32 - hint.contains("LEFT") as i32) as f32;
            dec += 3.0 * (hint.contains("UP") as i32 - hint.contains("DOWN") as i32) as f32;
            app.execute_command(&format!("SLEW {ra} {dec}"));
            wait(&mut app, 4.0);
            if app.anomaly.stage == 1 {
                return;
            }
        }
        panic!("hints never reached it: {}", app.hint());
    }

    #[test]
    fn test_campaign_can_be_completed_by_day_and_by_night() {
        let (noon, midnight) = noon_and_midnight();
        play_campaign(noon);
        play_campaign(midnight);
    }

    fn play_campaign(start: f64) {
        let mut app = offline_app_with(random_anomaly(7));
        app.truth.mission_time_sec = start;
        for cmd in ["LIBCOMP ON", "CALIBRATE TRACKER", "CALIBRATE CLOCK"] {
            app.execute_command(cmd);
        }
        run_until(&mut app, "relay rise", 300.0, relay_up);
        app.execute_command("REPLY ALPHA-09");
        run_until(&mut app, "chapter 2", 60.0, |a| a.campaign.chapter == 2);

        // Small slider errors on either side must not decide the result.
        app.cosmo.fg_spectral_index = 2.553;
        app.cosmo.fg_gain_scale = 0.996;
        run_until(&mut app, "relay set", 300.0, |a| a.truth.l2_relay_elevation_deg < 0.0);
        app.cosmo.clear_buffer();
        app.update_simulation(0.03);
        assert_eq!(app.campaign.chapter, 2, "trough found with no data");
        run_until(&mut app, "chapter 3", 120.0, |a| a.campaign.chapter == 3);

        find_anomaly_from_instruments(&mut app);
        run_until(&mut app, "relay rise", 300.0, relay_up);
        app.execute_command("DECRYPT");
        app.execute_command("REPLY SIGMA-42");
        run_until(&mut app, "chapter 4", 60.0, |a| a.campaign.chapter == 4);

        let spoof = |a: &LunarTerminalApp| {
            a.inspector.frames.iter().find(|f| f.spoof_flag).map(|f| f.frame_id)
        };
        run_until(&mut app, "spoofed frame", 30.0, |a| spoof(a).is_some());
        let id = spoof(&app).unwrap();
        app.execute_command(&format!("QUARANTINE {id}"));
        app.execute_command("ROVER GOTO -310 390");
        run_until(&mut app, "rover arrival", 60.0, |a| a.rover.pos_m[0] < -300.0);
        app.execute_command("ROVER REPAIR");
        run_until(&mut app, "relay rise", 300.0, relay_up);
        app.execute_command("DECRYPT");
        app.execute_command("REPLY OMEGA-00");
        run_until(&mut app, "campaign complete", 60.0, |a| a.campaign.campaign_complete);

        println!("campaign: {:.0} s, battery {:.0} Wh", app.truth.mission_time_sec - start, app.facility.battery_wh);
        let report = fs::read_to_string(&app.debrief_path).unwrap();
        fs::remove_file(&app.debrief_path).unwrap();
        assert!(report.contains("4/4 COMPLETED"));
        assert!(report.contains(&format!("P = {:.4}s", app.truth.anomaly.period_sec)));
    }

    #[test]
    fn test_guide_leads_a_new_player_through_chapter_one() {
        let mut app = offline_app();
        for (idx, step) in STEPS.iter().enumerate() {
            assert_eq!(app.tutorial.step, idx, "guide skipped ahead");
            match step.action {
                StepAction::Type(cmd) => app.execute_command(cmd),
                StepAction::Open(mode, _) => app.switch_mode(mode),
            }
            // The relay can be down for up to half its 286 s cycle.
            run_until(&mut app, step.title, 200.0, |a| a.tutorial.step > idx);
        }
        assert!(!app.tutorial.active);
        assert_eq!(app.campaign.chapter, 2);
        assert!(!app.logs.iter().any(|l| l.contains("ERR:")));
    }

    #[test]
    fn test_meteors_wait_for_chapter_one_and_start_from_the_beginning() {
        let mut app = offline_app();
        let dt = 1.0 / 30.0;
        let raw_flux = |a: &LunarTerminalApp| {
            let mut t = a.truth.clone();
            t.step(0.0, 0);
            t.micrometeorite_flux
        };
        // Longer than one 331 s shower cycle
        for _ in 0..(400 * 30) {
            app.update_simulation(dt);
            assert_eq!(app.truth.micrometeorite_flux, 0.0);
        }
        assert_eq!(app.facility.radiator_health_pct, 100.0);
        assert!(!app.logs.iter().any(|l| l.contains("MICROMETEORITE")));

        // Finish chapter 1 in the middle of a would-be shower.
        run_until(&mut app, "hidden shower", 400.0, |a| raw_flux(a) > 0.5);
        app.campaign.chapter_completed[0] = true;
        app.campaign.chapter = 2;
        app.update_simulation(dt);
        assert_eq!(app.truth.micrometeorite_flux, 0.0);

        run_until(&mut app, "first shower", 400.0, |a| a.truth.micrometeorite_flux > 0.0);
        assert!(app.truth.micrometeorite_flux < 0.1, "shower started halfway");
    }

    #[test]
    fn test_queued_reply_sends_itself_when_relay_rises() {
        let mut app = offline_app();
        run_until(&mut app, "relay up", 300.0, relay_up);
        run_until(&mut app, "relay set", 300.0, |a| a.truth.l2_relay_elevation_deg < 0.0);
        app.execute_command("REPLY ALPHA-09");
        let predicted = app.truth.relay_rise_in_sec();
        let asked_at = app.truth.mission_time_sec;
        run_until(&mut app, "reply sent", 300.0, |a| a.comms.directives[0].replied);
        let waited = (app.truth.mission_time_sec - asked_at) as f32;
        assert!((waited - predicted).abs() < 1.0, "waited {waited}, predicted {predicted}");
    }

    #[test]
    fn test_autolock_lands_inside_fold_lock_window() {
        for src in UniverseTruth::sources_with(&random_anomaly(1)) {
            let mut app = offline_app_with(random_anomaly(1));
            app.inst.actual_ra = src.ra_deg + 2.0;
            app.inst.actual_dec = src.dec_deg - 2.0;
            for _ in 0..60 {
                app.blind_search.update(&app.inst, &app.truth, 0.12, 0.1);
            }
            let (dm, p) = (app.blind_search.best_dm, app.blind_search.best_period);
            assert!((p - src.period_sec).abs() < 0.005, "{}: P {p}", src.name);
            assert!((dm - src.dispersion_measure).abs() < 1.0, "{}: DM {dm}", src.name);
        }
    }

    #[test]
    fn test_quarantine_counts_each_spoof_once() {
        let mut app = offline_app();
        app.anomaly.stage = 1;
        run_until(&mut app, "full buffer", 60.0, |a| a.inspector.frames.len() == 18);
        let id_of = |a: &LunarTerminalApp, spoof: bool| {
            a.inspector.frames.iter().find(|f| f.spoof_flag == spoof).unwrap().frame_id
        };
        let (bad, good) = (id_of(&app, true), id_of(&app, false));
        assert_eq!(app.inspector.quarantine(good), QuarantineResult::FrameIsValid);
        assert_eq!(app.inspector.quarantine(bad), QuarantineResult::Done);
        assert_eq!(app.inspector.quarantine(bad), QuarantineResult::AlreadyDone);
        assert_eq!(app.inspector.quarantine(1), QuarantineResult::NotFound);
        assert_eq!(app.inspector.quarantined_count, 1);
    }

    #[test]
    fn test_save_keeps_rover_and_frames_and_old_saves_load() {
        let file = temp_file("save.json");
        let path = file.to_str().unwrap();
        let mut app = offline_app_with(random_anomaly(9));
        app.rover.pos_m = [-300.0, 120.0];
        app.inspector.next_id = 2000;
        app.inspector.quarantined_count = 5;
        app.save_state_json(path);

        let mut loaded = offline_app();
        loaded.load_state_json(path);
        assert_eq!(loaded.truth.anomaly, random_anomaly(9));
        assert_eq!(loaded.truth.sources[2].ra_deg, random_anomaly(9).ra_deg);
        assert_eq!(loaded.rover.pos_m, [-300.0, 120.0]);
        assert_eq!(loaded.inspector.quarantined_count, 5);
        assert_eq!(loaded.inspector.next_id, 2000);

        // Saves from before this change have neither field.
        let mut old: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        old.as_object_mut().unwrap().remove("rover");
        old.as_object_mut().unwrap().remove("frames");
        old["truth"].as_object_mut().unwrap().remove("anomaly");
        old["facility"]["battery_wh"] = 1234.0.into();
        fs::write(path, old.to_string()).unwrap();
        loaded.load_state_json(path);
        fs::remove_file(path).unwrap();
        assert_eq!(loaded.facility.battery_wh, 1234.0);
        assert_eq!(loaded.truth.anomaly, AnomalyProfile::classic());
        assert_eq!(loaded.inspector.quarantined_count, 0);
    }

    #[test]
    fn test_real_flares_raise_noise_and_alert_once() {
        let mut app = offline_app();
        app.execute_command("LIVE ON");
        let set = |app: &LunarTerminalApp, flux, age| {
            app.observatory.data.lock().unwrap().xray = vec![(unix_now() - age, flux)];
        };
        let alerts = |app: &LunarTerminalApp| {
            app.logs.iter().filter(|l| l.contains("REAL M2.0 SOLAR FLARE")).count()
        };
        set(&app, 5e-7, 60.0);
        wait(&mut app, 1.0);
        assert_eq!(alerts(&app), 0);
        set(&app, 2e-5, 7200.0);
        wait(&mut app, 1.0);
        assert_eq!(alerts(&app), 0, "stale reading used");
        set(&app, 2e-5, 60.0);
        wait(&mut app, 2.0);
        assert_eq!(alerts(&app), 1);
        assert!(app.truth.solar_flux_index > 3.0);
    }

    #[test]
    fn test_real_earthquakes_reach_every_vault_without_hiding_local_ones() {
        use crate::earthquakes::tests::quake;
        let mut app = offline_app();
        wait(&mut app, 1.0);
        app.use_live_data = true;
        let now = unix_now();
        app.observatory.data.lock().unwrap().quakes = vec![
            quake("new", 7.0, now - 300.0),
            quake("tiny", 2.6, now - 60.0),
        ];
        let before = app.truth.active_quake.origin_time_sec;
        app.update_simulation(1.0 / 30.0);
        assert_eq!(app.truth.active_quake.origin_time_sec, before, "local event replaced");
        app.truth.active_quake.magnitude = 0.0;
        wait(&mut app, 3.0);
        for vault in &app.seismic_vaults {
            assert!(vault.iter().any(|v| v.abs() > 0.4), "swell missing");
        }
        wait(&mut app, 30.0);
        assert!(app.earthquakes.playing.is_none());
        let count = |t: &str| app.logs.iter().filter(|l| l.contains(t)).count();
        assert_eq!((count("REAL M7.0 EARTHQUAKE"), count("REAL M2.6"), count("USGS: 1 REAL")), (1, 0, 1));

        // The feed being off means no new ones.
        app.use_live_data = false;
        app.observatory.data.lock().unwrap().quakes.push(quake("later", 6.0, now - 5000.0 + 4000.0));
        wait(&mut app, 1.0);
        assert!(app.earthquakes.playing.is_none());
    }

    /// Mission times in the middle of a day and a night at Daedalus.
    fn noon_and_midnight() -> (f64, f64) {
        use crate::observatory::daedalus_next_change_sec;
        let sunset = UNIX_START + daedalus_next_change_sec(UNIX_START);
        (sunset - 7.0 * 86_400.0, sunset + 7.0 * 86_400.0)
    }

    #[test]
    fn test_day_gives_power_and_night_gives_quiet() {
        let (noon, midnight) = noon_and_midnight();
        let run = |start: f64| {
            let mut app = offline_app();
            app.truth.mission_time_sec = start;
            let mut noisiest = 0.0_f32;
            for _ in 0..(200 * 30) {
                app.update_simulation(1.0 / 30.0);
                noisiest = noisiest.max(app.truth.solar_flux_index);
            }
            (app.facility.net_power_w, noisiest)
        };
        let (day_net, day_noise) = run(noon);
        let (night_net, night_noise) = run(midnight);
        assert!(day_net > 80.0, "{day_net}");
        assert!(day_noise > 2.4, "{day_noise}");
        assert!(night_net < 0.0, "{night_net}");
        assert_eq!(night_noise, 1.0);
    }

    #[test]
    fn test_sunset_is_announced_once() {
        use crate::observatory::daedalus_next_change_sec;
        let mut app = offline_app();
        app.truth.mission_time_sec += daedalus_next_change_sec(UNIX_START) - 900.0;
        wait(&mut app, 1.0);
        let sunsets = |a: &LunarTerminalApp| {
            a.logs.iter().filter(|l| l.contains("SUNSET AT DAEDALUS")).count()
        };
        assert_eq!(sunsets(&app), 0);
        app.truth.mission_time_sec += 1800.0;
        wait(&mut app, 1.0);
        assert_eq!(sunsets(&app), 1);
        assert_eq!(app.truth.solar_illumination, 0.0);
    }

    #[test]
    fn test_flat_battery_always_sheds_load_then_recovers() {
        let mut app = offline_app();
        app.truth.mission_time_sec = noon_and_midnight().1;
        app.execute_command("LIBCOMP ON");
        app.facility.battery_wh = 700.0;
        run_until(&mut app, "empty battery", 900.0, |a| !a.inst.high_voltage_enabled);
        assert!(app.logs.iter().any(|l| l.contains("BATTERY LOW, EMPTY IN")));
        wait(&mut app, 30.0);
        assert!(app.facility.battery_wh > 1.0);

        // Switching straight back on must not give free power.
        app.inst.high_voltage_enabled = true;
        run_until(&mut app, "second shutdown", 120.0, |a| !a.inst.high_voltage_enabled);

        app.inst.cryo_active = false;
        run_until(&mut app, "recharge", 300.0, |a| a.facility.battery_wh > 605.0);
        assert!(app.logs.iter().any(|l| l.contains("BATTERY BACK TO 20%")));
    }

    #[test]
    fn test_loaded_games_use_the_real_sun() {
        use crate::observatory::daedalus_sun_deg;
        let path = temp_file("sun.json").display().to_string();
        let mut app = offline_app();
        app.truth.mission_time_sec = noon_and_midnight().1;
        app.save_state_json(&path);
        app.load_state_json(&path);
        fs::remove_file(&path).unwrap();
        wait(&mut app, 0.1);
        assert!((app.truth.sun_deg - daedalus_sun_deg(unix_now())).abs() < 0.1);

        for (cmd, day) in [("SUN NIGHT", false), ("SUN DAY", true)] {
            app.execute_command(cmd);
            wait(&mut app, 0.1);
            assert_eq!(app.truth.is_day(), day, "{cmd}");
        }
        app.execute_command("SUN REAL");
        assert!(!app.truth.sun_simulated);
        assert!((app.truth.sun_deg - daedalus_sun_deg(unix_now())).abs() < 0.1);
    }

    #[test]
    fn test_live_tabs_draw_with_and_without_data() {
        use crate::observatory::{parse_contacts, tests::DSN_SAMPLE, MoonNow, SkyTab};
        for with_data in [false, true] {
            let mut app = offline_app();
            app.switch_mode(InstrumentMode::LiveSky);
            if with_data {
                let mut d = app.observatory.data.lock().unwrap();
                d.contacts = parse_contacts(DSN_SAMPLE).unwrap();
                d.moon = Some(MoonNow::sample());
            }
            let ctx = egui::Context::default();
            for (n, (tab, name)) in SkyTab::ALL.into_iter().enumerate() {
                app.live_view.tab = tab;
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 760.0))),
                    time: Some(n as f64 / 60.0 + 1.0),
                    ..Default::default()
                };
                let out = ctx.run(input, |ctx| app.draw_frame(ctx));
                assert!(ctx.tessellate(out.shapes, 1.0).len() > 5, "{name}");
            }
        }
    }

    #[test]
    fn test_every_screen_draws() {
        let mut app = offline_app();
        let ctx = egui::Context::default();
        for idx in 0..12 {
            app.switch_mode(InstrumentMode::from_hotkey_index(idx).unwrap());
            for n in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 760.0))),
                    time: Some((idx * 3 + n) as f64 / 60.0 + 1.0),
                    ..Default::default()
                };
                let out = ctx.run(input, |ctx| app.draw_frame(ctx));
                let meshes = ctx.tessellate(out.shapes, out.pixels_per_point);
                assert!(meshes.len() > 5, "screen {idx} drew almost nothing");
            }
        }
    }

    #[test]
    fn test_crc16_ccitt_deterministic() {
        let payload = [0xEB, 0x90, 0x00, 0x01, 0x42, 0xFF];
        let c1 = FrameInspector::crc16_ccitt(&payload);
        let c2 = FrameInspector::crc16_ccitt(&payload);
        assert_eq!(c1, c2);
        assert_ne!(c1, 0);
    }

    #[test]
    fn test_blind_search_grid_bounds() {
        assert!((BlindSearchMatrix::dm_for_row(0) - 0.0).abs() < 1e-4);
        assert!((BlindSearchMatrix::dm_for_row(SEARCH_DM_BINS - 1) - 200.0).abs() < 1e-4);
        assert!((BlindSearchMatrix::period_for_col(0) - 0.20).abs() < 1e-4);
        assert!((BlindSearchMatrix::period_for_col(SEARCH_P_BINS - 1) - 4.00).abs() < 1e-4);
    }

    #[test]
    fn test_angular_separation_wraparound() {
        let mut inst = InstrumentState::new();
        inst.actual_ra = 359.0;
        inst.actual_dec = 0.0;
        let sep = inst.angular_separation(1.0, 0.0);
        assert!((sep - 2.0).abs() < 0.05);
    }

    #[test]
    fn test_hogbom_clean_recovers_point_source() {
        let mut interf = InterferometerSystem::new();
        let inst = InstrumentState::new();
        let truth = UniverseTruth::new(AnomalyProfile::classic());
        interf.update(418_240.0, &inst, &truth);
        assert!(interf.clean_peak_flux > 0.0);
        let max_clean = interf
            .clean_map
            .iter()
            .flatten()
            .copied()
            .fold(0.0_f32, f32::max);
        assert!((max_clean - 1.0).abs() < 1e-4);
    }
}