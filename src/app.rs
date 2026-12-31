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
use crate::shell::Notice;
use crate::live_feeds::{spawn_live_feed_poller, LiveFeedSnapshot};
use crate::observatory::{daedalus_sun_report, flare_class, unix_now, Feed, Observatory, Quake};
use crate::message::{self, Ending, Page};
use crate::pulsars;
use crate::story::{self, Card, Progress, ENTRIES, MEDALS};
use crate::finds;
use crate::instruments::TROUGH_SIGMA;
use crate::theme::{self, *};
use crate::tube::Tube;
use crate::truth::{phase_at, UniverseTruth};
use crate::tutorial::{StepAction, Tutorial, STEPS};
use crate::types::{
    FacilityState, InstrumentMode, InstrumentState, BAND_MHZ, FFT_SIZE,
    SAMPLE_RATE_MHZ, SCOPE_TRAIL_LEN, SEISMIC_LEN,
    WATERFALL_ROWS,
};
use eframe::egui;
use egui::{Color32, FontId, Key, Pos2, Rect, RichText, Stroke, Vec2};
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
pub(crate) const AUTOLOCK_MIN_SNR: f32 = 2.0;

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
    /// How many hints each problem has had.
    pub(crate) hints_given: std::collections::BTreeMap<String, u8>,
    pub logs: VecDeque<String>,
    pub cmd_input: String,
    pub(crate) cmd_history: Vec<String>,
    /// How far back in the history the arrow keys have gone; 0 is a fresh line.
    pub(crate) cmd_recall: usize,
    pub progress: Progress,
    pub message_pages: Vec<Page>,
    pub duet: message::Duet,
    pub(crate) leak_was_on: bool,
    pub(crate) x_flare_seen: bool,
    /// Stands in for today's date, so the nightly list can be tested.
    pub(crate) day_override: Option<i64>,
    pub(crate) notices: Vec<Notice>,
    pub(crate) card: Option<Card>,
    /// The bit of the message being recorded right now.
    incoming_bit: Option<bool>,
    /// Whether the pen is drawing or rubbing out.
    pub(crate) letter_ink: bool,
    /// Where the top of the console is, so notices can sit above it.
    pub(crate) notice_corner: Pos2,
    /// How wide the control deck is: the same as the terminal beside it.
    pub(crate) side_w: f32,
    pub(crate) atlas_pick: usize,
    pub(crate) archive_open: &'static str,
    pub(crate) archive_tab: crate::screens::ArchiveTab,
    pub(crate) letter_open: usize,
    pub(crate) desk: crate::station::Desk,
    pub(crate) ground_tape: crate::recorder::GroundTape,
    /// The title screen is showing and the station is paused.
    pub(crate) on_title: bool,
    pub(crate) game_started: bool,
    pub(crate) confirm_new: bool,
    pub(crate) confirm_load: bool,
    /// What the player last saved by hand, in words.
    pub(crate) hand_save: Option<String>,
    /// Whether SAVE has been pressed since the title screen opened.
    pub(crate) just_saved: bool,
    /// The newest save on disk and a line describing it.
    pub(crate) saved_game: Option<(String, String)>,
    /// How far chapter 6 has come in that game.
    pub(crate) saved_sixth: crate::sixth::Sixth,
    autosave_path: Option<PathBuf>,
    since_autosave_sec: f32,
    pub last_frame_time: f64,
    pub show_debrief_modal: bool,
    pub tutorial: Tutorial,
    pub(crate) academy: crate::academy::Academy,
    pub(crate) focus_cmd: bool,
    meteors_held: bool,
    rfi_alert_active: bool,
    cryo_alert_active: bool,
    low_power_alert_active: bool,
    /// Whether the Sun was up last frame, to announce sunrise and sunset.
    was_day: Option<bool>,
    debrief_path: PathBuf,
    pub(crate) tube: Tube,
}

/// What the array records while it is listening.
pub(crate) const RECORD_MB_S: f32 = 0.45;
/// Steady power from the isotope generator, day and night.
pub const ISOTOPE_POWER_W: f32 = 360.0;
/// Solar panels in full sunlight.
pub const SOLAR_POWER_W: f32 = 240.0;
/// What sending to Earth takes.
pub const TRANSMIT_W: f32 = 145.0;

const AUTOSAVE: &str = "daedalus_autosave.json";
pub(crate) const HAND_SAVE: &str = "daedalus_state.json";
/// The game that was replaced by the last "New game".
const PREVIOUS: &str = "daedalus_autosave_previous.json";
const AUTOSAVE_SEC: f32 = 60.0;

/// Each game's message starts at a different point.
fn message_seed(a: &AnomalyProfile) -> usize {
    (a.freq_mhz * 100.0 + a.dm * 10.0) as usize
}

/// The most recently written save that can be read, with a line for the title screen.
fn newest_save(paths: &[PathBuf]) -> Option<(String, String)> {
    let mut saves: Vec<_> = paths
        .iter()
        .filter_map(|p| Some((fs::metadata(p).ok()?.modified().ok()?, p)))
        .collect();
    saves.sort();
    saves.into_iter().rev().find_map(|(_, path)| {
        let snap: SaveSnapshot = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
        let chapter = if snap.campaign.chapter_completed[3] { 5 } else { snap.campaign.chapter };
        let note = if let Some(late) = snap.progress.late_chapter() {
            format!("Chapter {late}: {}", story::chapter_name(late))
        } else if snap.progress.message.ending.is_some() {
            "Free observing".into()
        } else if crate::watch::is_on(&snap.campaign, &snap.progress.watch) {
            "A quiet watch".into()
        } else {
            format!("Chapter {chapter}: {}", story::chapter_name(chapter))
        };
        Some((path.to_str()?.to_string(), note))
    })
}

/// How far chapter 6 has come in the save at `path`.
fn sixth_in(path: &str) -> crate::sixth::Sixth {
    let snap = fs::read_to_string(path).ok().and_then(|s| serde_json::from_str::<SaveSnapshot>(&s).ok());
    snap.map(|s| s.progress.sixth).unwrap_or_default()
}

impl LunarTerminalApp {
    pub(crate) const VAULT_COORDS_KM: [[f32; 2]; 3] = [[0.0, 32.0], [-30.0, -14.0], [28.0, -18.0]];

    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        let audio_bridge = AudioBridge::new();
        let audio_stream = spawn_audio_stream(audio_bridge.clone());
        let anomaly =
            AnomalyProfile::random(&mut rand::thread_rng(), &UniverseTruth::catalogued_positions());
        let mut app = Self::build(audio_bridge, audio_stream, spawn_live_feed_poller(), anomaly);
        app.observatory.start();
        app.on_title = true;
        app.game_started = false;
        app.autosave_path = Some(AUTOSAVE.into());
        app.saved_game = newest_save(&[AUTOSAVE.into(), HAND_SAVE.into()]);
        app.academy = crate::academy::Academy::from_file(crate::academy::FILE.into());
        app.find_hand_save();
        app.saved_sixth = app.saved_game.as_ref().map(|(path, _)| sixth_in(path)).unwrap_or_default();
        app
    }

    pub(crate) fn build(
        audio_bridge: Arc<AudioBridge>,
        audio_stream: Option<cpal::Stream>,
        live_feeds: Arc<Mutex<LiveFeedSnapshot>>,
        anomaly: AnomalyProfile,
    ) -> Self {
        let audio_available = audio_stream.is_some();

        let comms = CommsSystem::new(&anomaly);
        let message_pages = message::pages(message_seed(&anomaly));
        let duet = message::duet(message_seed(&anomaly));
        let mut truth = UniverseTruth::new(anomaly);
        if let Ok(dur) = SystemTime::now().duration_since(UNIX_EPOCH) {
            truth.mission_time_sec = dur.as_secs_f64();
        }

        let mut logs = VecDeque::with_capacity(180);
        logs.push_back("[00:00:01] LUNA-FARSIDE STATION // CRATER DAEDALUS TERMINAL v8.8".into());
        logs.push_back("[00:00:02] F1-F12 SWITCH SCREENS | HOVER OVER ANYTHING TO LEARN WHAT IT IS".into());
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
            hints_given: Default::default(),
            logs,
            cmd_input: String::new(),
            cmd_history: Vec::new(),
            cmd_recall: 0,
            progress: Progress::default(),
            message_pages,
            duet,
            leak_was_on: false,
            x_flare_seen: false,
            day_override: None,
            notices: Vec::new(),
            card: None,
            incoming_bit: None,
            letter_ink: true,
            notice_corner: Pos2::ZERO,
            side_w: crate::deck::DECK_W,
            atlas_pick: 0,
            archive_open: "",
            archive_tab: Default::default(),
            desk: Default::default(),
            letter_open: 0,
            ground_tape: Default::default(),
            on_title: false,
            game_started: true,
            confirm_new: false,
            confirm_load: false,
            hand_save: None,
            just_saved: false,
            saved_game: None,
            saved_sixth: Default::default(),
            autosave_path: None,
            since_autosave_sec: 0.0,
            last_frame_time: 0.0,
            show_debrief_modal: false,
            tutorial: Tutorial::start(),
            academy: Default::default(),
            focus_cmd: false,
            meteors_held: true,
            rfi_alert_active: false,
            cryo_alert_active: false,
            low_power_alert_active: false,
            was_day: None,
            debrief_path: "daedalus_debrief.txt".into(),
            tube: Tube::default(),
        }
    }

    pub fn push_log(&mut self, msg: &str) {
        let t = self.clock_sec() as u64;
        let h = (t / 3600) % 24;
        let m = (t / 60) % 60;
        let s = t % 60;
        if self.logs.len() >= 180 {
            self.logs.pop_front();
        }
        self.logs
            .push_back(format!("[{:02}:{:02}:{:02}] {}", h, m, s, msg));
    }

    pub(crate) fn switch_mode(&mut self, mode: InstrumentMode) {
        if self.academy.is_practising() {
            if self.is_covered(mode) {
                return self.push_log("ACADEMY: THAT ONE STAYS COVERED. IT ISN'T PART OF THIS CLASS");
            }
            // Pressing the key of the screen that's open would put away what the class is about.
            if self.inst.mode == mode {
                return;
            }
        }
        self.uncover(mode);
        self.progress.stranger.open = false;
        self.progress.soundings.open = false;
        self.progress.core.open = false;
        self.progress.air.open = false;
        self.progress.shock.open = false;
        if self.inst.mode != mode {
            self.inst.mode = mode;
            self.tube.change_screen();
            self.audio_bridge.trigger_cue(UiSoundCue::ModeSwitch);
        }
    }

    fn apply_live_feeds(&mut self) {
        if !self.use_live_data {
            self.live_status_banner = "SYNTHETIC EPHEMERIS (LIVE DATA IS OFF)".into();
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
            if day {
                self.begin_creaking();
            } else {
                self.roll_call(false);
            }
        }
    }

    /// Starts over with a new anomaly. Sound, live data and screen settings stay as they are.
    pub(crate) fn new_game(&mut self) {
        let anomaly =
            AnomalyProfile::random(&mut rand::thread_rng(), &UniverseTruth::catalogued_positions());
        let mut new = Self::build(self.audio_bridge.clone(), None, self.live_feeds.clone(), anomaly);
        std::mem::swap(&mut new._audio_stream, &mut self._audio_stream);
        std::mem::swap(&mut new.observatory, &mut self.observatory);
        std::mem::swap(&mut new.live_view, &mut self.live_view);
        new.take_settings_of(self);
        new.use_live_data = self.use_live_data;
        std::mem::swap(&mut new.academy, &mut self.academy);
        new.progress.covers = crate::covers::all();
        new.autosave_path = self.autosave_path.take();
        // Keep the game being replaced, in case this was a mistake.
        if let Some(path) = new.autosave_path.as_ref().filter(|p| p.exists()) {
            let _ = fs::rename(path, path.with_file_name(PREVIOUS));
        }
        *self = new;
    }

    /// Sound and picture, which stay as they are when one station takes another's place.
    pub(crate) fn take_settings_of(&mut self, old: &Self) {
        self.audio_enabled = old.audio_enabled;
        self.audio_volume = old.audio_volume;
        self.inst.crt_scanlines = old.inst.crt_scanlines;
        self.inst.crt_glow = old.inst.crt_glow;
        self.inst.crt_steady = old.inst.crt_steady;
        self.inst.crt_phosphor = old.inst.crt_phosphor;
        self.last_frame_time = old.last_frame_time;
    }

    pub(crate) fn open_title(&mut self) {
        if self.academy.is_practising() {
            return self.ask_to_leave_class();
        }
        self.autosave();
        self.find_hand_save();
        self.on_title = true;
    }

    pub(crate) fn find_hand_save(&mut self) {
        self.hand_save = newest_save(&[HAND_SAVE.into()]).map(|(_, note)| note);
    }

    pub(crate) fn autosave(&mut self) {
        self.since_autosave_sec = 0.0;
        if !self.game_started {
            return;
        }
        if let (Some(path), Ok(json)) = (self.autosave_path.clone(), self.state_json()) {
            // Written beside the old one first, so a crash halfway can't lose both.
            let draft = path.with_extension("part.json");
            if let Err(e) = fs::write(&draft, json).and_then(|_| fs::rename(&draft, &path)) {
                self.push_log(&format!("WARN: AUTOSAVE FAILED ({e})"));
            }
        }
    }

    /// Adds the atlas pulsar being surveyed to what the receiver can hear.
    pub(crate) fn refresh_sources(&mut self) {
        if self.progress.ninth.is_silent() {
            self.truth.sources.clear();
            return;
        }
        self.truth.sources = UniverseTruth::sources_with(&self.truth.anomaly);
        if let Some(p) = self.progress.survey.as_deref().and_then(pulsars::find) {
            self.truth.sources.push(p.source());
        }
    }

    pub(crate) fn aim_at_anomaly(&mut self) {
        let a = self.truth.anomaly.clone();
        self.progress.survey = None;
        self.refresh_sources();
        self.inst.libration_comp_enabled = true;
        self.inst.bfo_freq_mhz = a.freq_mhz;
        self.inst.dedispersion_dm = a.dm;
        self.fold.fold_period_sec = a.period_sec;
        self.execute_command(&format!("SLEW {:.2} {:.2}", a.ra_deg, a.dec_deg));
    }

    pub(crate) fn choose_ending(&mut self, ending: Ending) {
        if self.progress.message.ending.is_some() || !self.progress.message.all_read() {
            return;
        }
        self.progress.message.ending = Some(ending);
        self.progress.message.composing = false;
        if ending == Ending::Answer {
            self.progress.message.sent_at = Some(self.progress.played_sec);
            self.progress.message.open_page = message::PAGE_COUNT;
        }
        self.campaign.campaign_complete = true;
        self.push_log("CAMPAIGN [STORY COMPLETE]: THE STATION IS YOURS. TYPE 'DEBRIEF' FOR YOUR REPORT");
        self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
        self.finish_debrief();
        self.show_debrief_modal = false;
        self.card = Some(story::ending_card(ending));
        self.autosave();
    }

    /// Message, atlas, archive and commendations.
    fn update_progress(&mut self, dt: f32) {
        self.progress.played_sec += dt as f64;
        let a = &self.truth.anomaly;
        let on_anomaly = self.inst.angular_separation(a.ra_deg, a.dec_deg) < 5.5
            && (self.inst.dedispersion_dm - a.dm).abs() < 6.0
            && (self.fold.fold_period_sec - a.period_sec).abs() < 0.025
            && self.fold.is_locked();
        self.incoming_bit = None;
        let msg = &mut self.progress.message;
        if !msg.echo_heard && msg.sent_at.is_some_and(|t| self.progress.played_sec > t + message::ECHO_AFTER_SEC) {
            msg.echo_heard = true;
            msg.open_page = message::PAGE_COUNT + 1;
            self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
            self.card = Some(story::echo_card());
            self.switch_mode(InstrumentMode::Decoder);
            self.push_log("EVENT [MESSAGE]: THE ANOMALY IS BACK, AT 0.7145 s. SOMETHING IS IN THE DECODER");
            self.autosave();
        }
        let played = self.progress.played_sec;
        let second = &mut self.progress.message.second;
        // Without an answer it comes after chapter 6: a knock will do instead.
        let knocked = self.progress.sixth.stage == crate::sixth::Stage::Done;
        if (self.progress.message.echo_heard || knocked) && second.due_at.is_none() {
            second.due_at = Some(played + message::SECOND_AFTER_SEC);
        }
        if !second.announced && second.due_at.is_some_and(|t| played > t) {
            second.announced = true;
            self.progress.message.open_page = message::TAB_SECOND;
            self.switch_mode(InstrumentMode::Decoder);
            self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
            self.card = Some(if self.progress.message.echo_heard { story::second_letter_card() } else { story::unasked_letter_card() });
            self.push_log("EVENT [MESSAGE]: THE ANOMALY IS TICKING AGAIN, AND THERE IS MORE UNDER IT. LOCK ON AND RECORD");
            self.autosave();
        }
        let total = self.duet.stream.len();
        let second = &mut self.progress.message.second;
        if second.announced && on_anomaly && (second.received as usize) < total {
            self.incoming_bit = self.duet.stream.get(second.received as usize).copied();
            if second.receive(total, dt) {
                self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
                self.notify("MESSAGE", "The second letter is complete", AMBER);
                self.push_log("EVENT [MESSAGE]: THE SECOND LETTER IS RECORDED. OPEN THE DECODER");
            }
        }
        if self.campaign.chapter >= 5 && on_anomaly {
            if self.incoming_bit.is_none() {
                self.incoming_bit = self.progress.message.incoming(&self.message_pages);
            }
            if let Some(page) = self.progress.message.receive(&self.message_pages, dt) {
                self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
                self.notify("MESSAGE", &format!("Page {} is complete", page + 1), AMBER);
                self.push_log(&format!("EVENT [MESSAGE]: PAGE {} RECORDED. OPEN THE DECODER", page + 1));
            }
        }

        if let Some(p) = self.progress.survey.as_deref().and_then(pulsars::find) {
            let target_off = (self.inst.target_dec - p.dec_deg).abs() > 15.0
                || crate::observatory::wrap_lon(self.inst.target_ra - p.ra_deg).abs() > 15.0;
            if target_off {
                // The player has moved on.
                self.progress.survey = None;
                self.refresh_sources();
            } else if self.fold.is_locked()
                && self.inst.angular_separation(p.ra_deg, p.dec_deg) < 5.0
                && (self.fold.fold_period_sec - p.period_sec).abs() < 0.02
                && !self.progress.pulsars.iter().any(|n| n == p.name)
            {
                self.progress.pulsars.push(p.name.into());
                self.progress.known.note(format!("beat {}", p.name), self.fold.fold_period_sec);
                self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
                self.notify("PULSAR FOUND", &format!("PSR {}", p.name), AMBER);
                self.push_log(&format!("ATLAS: PSR {} BEATS EVERY {:.4}s. ADDED TO THE ATLAS", p.name, p.period_sec));
            }
        }
        let seen = &self.progress.finds;
        let here = self.rover.pos_m;
        if let Some(f) = finds::FINDS
            .iter()
            .find(|f| finds::distance(f.at_m, here) < finds::REACH_M && !seen.iter().any(|id| id == f.id))
        {
            self.progress.finds.push(f.id.into());
            // On a line he goes on to the end of it.
            if !self.progress.soundings.running() {
                self.rover.target_m = here;
            }
            self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
            self.push_log(&format!("ROVER: PERDIX HAS FOUND SOMETHING: {}", f.name.to_uppercase()));
            self.card = Some(story::Card::new("PERDIX HAS FOUND SOMETHING", f.name, f.text, "CARRY ON"));
        }
        self.update_bursts(dt);
        self.update_timing(dt);
        self.update_nightly();
        self.update_letters();
        self.update_logbook(dt);
        self.progress.heard_earthquake |= self.earthquakes.playing.is_some();
        self.progress.slept_through_night |= !self.truth.is_day();

        for e in ENTRIES {
            if !self.progress.entries.iter().any(|id| id == e.id) && (e.unlocked)(self) {
                self.progress.entries.push(e.id.into());
                self.progress.unread.push(e.id.into());
                self.notify("ARCHIVE", e.title, BLUE);
                self.push_log(&format!("ARCHIVE: NEW ENTRY, \"{}\"", e.title.to_uppercase()));
            }
        }
        for m in MEDALS {
            if !self.progress.medals.iter().any(|id| id == m.id) && (m.earned)(self) {
                self.progress.medals.push(m.id.into());
                self.notify("COMMENDATION", m.name, AMBER);
            }
        }
        self.update_watch(dt);
        if self.campaign.chapter > self.progress.cards_seen {
            self.progress.cards_seen = self.campaign.chapter;
            let mut card = story::chapter_card(self.campaign.chapter);
            if self.campaign.chapter == 1 && self.academy.done.is_empty() {
                card.body.push("If you would rather try the instruments first, there is an academy on the menu.".into());
            }
            card.body.extend(self.uncover_all(crate::covers::wanted(self.campaign.chapter, false)));
            self.card = Some(card);
        }
        self.since_autosave_sec += dt;
        if self.since_autosave_sec > AUTOSAVE_SEC {
            self.autosave();
        }
    }

    fn state_json(&self) -> serde_json::Result<String> {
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
                sun_slept: self.truth.sun_slept,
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
            progress: self.progress.clone(),
        };
        serde_json::to_string_pretty(&snap)
    }

    pub fn save_state_json(&mut self, path: &str) {
        match self.state_json() {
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
                    snap.truth.quasars = UniverseTruth::default_quasars();
                    self.truth = snap.truth;
                    self.truth.set_sun(unix_now(), None);
                    self.was_day = None;
                    self.earthquakes.playing = None;
                    self.facility = snap.facility;
                    // Asked for on the title screen, it must hold for the game being loaded.
                    let (steady, phosphor) = (self.inst.crt_steady, self.inst.crt_phosphor);
                    self.inst = snap.inst;
                    self.inst.crt_steady |= steady;
                    if phosphor != Phosphor::default() {
                        self.inst.crt_phosphor = phosphor;
                    }
                    self.ground_tape = Default::default();
                    self.cosmo = snap.cosmo;
                    self.comms = snap.comms;
                    self.campaign = snap.campaign;
                    self.anomaly = snap.anomaly;
                    self.fold.fold_period_sec = snap.fold_period_sec;
                    self.fold.reset();
                    self.logs = snap.logs.into_iter().collect();
                    self.rover = snap.rover;
                    self.tutorial = snap.tutorial;
                    self.progress = snap.progress;
                    self.letter_open = self.progress.letters.received.len().saturating_sub(1);
                    self.message_pages = message::pages(message_seed(&self.truth.anomaly));
                    self.duet = message::duet(message_seed(&self.truth.anomaly));
                    self.leak_was_on = false;
                    self.refresh_sources();
                    self.card = None;
                    self.notices.clear();
                    // Saves from before there was a fifth chapter
                    if self.campaign.chapter_completed[3] && self.progress.message.ending.is_none() && !self.on_quiet_watch() {
                        self.campaign.chapter = 5;
                        self.campaign.campaign_complete = false;
                    }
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
            "MET: {:.1}s | CHAPTER: {}/5 | ANOMALY STAGE: {} | UPLINKS: {}/{}\n",
            self.truth.mission_time_sec,
            self.campaign.chapter,
            self.anomaly.stage,
            self.comms.uplink_verified_count,
            self.comms.directives.len(),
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
            load += TRANSMIT_W;
        }
        load += self.progress.incidents.load_w();
        self.facility.load_w = load;
        self.facility.generation_w += self.run_apu(self.facility.generation_w - load, dt);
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
                    "WARN: BATTERY LOW, EMPTY IN ABOUT {:.0} MIN — 'APU ON', OR SWITCH OFF PREAMP HV WHEN YOU ARE NOT OBSERVING",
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
                (self.facility.storage_mb + RECORD_MB_S * dt).min(self.facility.storage_capacity_mb);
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
                let sent = (self.send_rate_mb_s() * dt).min(self.facility.storage_mb);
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
            if !self.comms.directives[1].received && self.campaign.chapter >= 3 {
                self.comms.directives[1].received = true;
                self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
                self.push_log(
                    "COMMS [INCOMING L2]: ENCRYPTED DIRECTIVE DIR-104 RECEIVED — OPEN F11 OR TYPE 'DECRYPT'",
                );
            }
            if self.anomaly.stage >= 2 && self.campaign.chapter >= 4 && !self.comms.directives[2].received {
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
                "SPACE-WX [SOLAR WIND GUST]: PLASMA DENSITY {:.1} cm^-3 | FARADAY RM +{:.2} rad/m^2",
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
        }
    }

    pub(crate) fn hint(&self) -> String {
        if let Some(hint) = self.creaks_hint() {
            return hint;
        }
        if let Some(hint) = self.eclipse_hint() {
            return hint;
        }
        if self.on_quiet_watch() {
            return self.watch_hint();
        }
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
            _ if self.progress.sixth.running() => self.sixth_hint().unwrap_or_default(),
            _ if self.progress.seventh.chapter().is_some() => self.seventh_hint().unwrap_or_default(),
            _ if self.progress.ninth.chapter().is_some() => self.ninth_hint().unwrap_or_default(),
            _ if self.campaign.campaign_complete => {
                let second = &self.progress.message.second;
                if second.announced && (second.received as usize) < self.duet.stream.len() {
                    return "OPEN THE DECODER, CHOOSE 'SECOND LETTER' AND PRESS 'AIM AND TUNE', THEN HOLD STILL".into();
                }
                if second.announced && !second.read {
                    return format!(
                        "SECOND LETTER: LISTEN TO ONE VOICE AT A TIME, WIDTH {}, THEN PUT THE SOLID LINE AT THE TOP. DO IT FOR BOTH VOICES",
                        self.duet.width
                    );
                }
                if let Some(hint) = self.seventh_hint() {
                    return hint;
                }
                if let Some(hint) = self.echoes_hint() {
                    return hint;
                }
                let today = self.today();
                let night = &self.progress.nightly;
                match crate::nightly::tasks(today).iter().zip(night.done).find(|(_, done)| !done || night.day != today) {
                    Some((task, _)) => format!("TONIGHT'S LIST: {}", task.how()),
                    None => "TONIGHT'S LIST IS DONE. TIME A PULSAR FROM THE ATLAS, WATCH F1 FOR A BURST, OR SEND PERDIX EXPLORING".into(),
                }
            }
            5 => {
                let m = &self.progress.message;
                match (0..message::PAGE_COUNT).find(|&i| !m.read[i]) {
                    None => "OPEN THE DECODER. THE LAST STEP IS YOURS TO CHOOSE".into(),
                    Some(i) if !m.is_received(&self.message_pages, i) => {
                        "OPEN THE DECODER AND PRESS 'AIM AND TUNE', THEN HOLD STILL WHILE THE PAGE COMES IN".into()
                    }
                    Some(i) => {
                        let p = &self.message_pages[i];
                        format!(
                            "PAGE {}: WIDTH {}{}",
                            i + 1,
                            p.width,
                            match i {
                                0 => "",
                                1 => ". THEN MOVE START UNTIL THE SOLID LINE IS AT THE TOP",
                                _ => ", SWAP ONES AND ZEROS, AND PUT THE SOLID LINE AT THE TOP",
                            }
                        )
                    }
                }
            }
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
            &self.progress,
        );
        self.show_debrief_modal = true;
        let path = self.debrief_path.display().to_string();
        match fs::write(&self.debrief_path, report) {
            Ok(_) => self.push_log(&format!(
                "SYS: REPORT GENERATED & SAVED TO '{}'",
                path
            )),
            Err(e) => self.push_log(&format!("ERR: DEBRIEF SAVE FAILED ({})", e)),
        }
    }

    /// The world outside, the story and everything that comes unasked. None of it happens in class.
    fn update_station_life(&mut self, dt: f32) {
        self.apply_live_feeds();
        self.update_eclipse(dt);
        if self.progress.eclipse.relay_is_dark() || self.is_off(crate::seventh::RELAY) {
            self.truth.l2_relay_elevation_deg = self.truth.l2_relay_elevation_deg.min(-1.0);
        }
        self.apply_real_flares();
        self.apply_day_and_night();
        self.announce_earthquakes();
        self.update_storm(dt);
        self.update_shock();
        self.update_rim();
        self.update_incidents(dt);
        self.update_sixth(dt);
        self.update_seventh();
        self.update_ninth(dt);
        self.update_soundings(dt);
        self.update_core(dt);
        self.update_air(dt);
        self.update_rest();
        self.update_echoes();
        self.update_jupiter(dt);
        self.update_facility(dt);
        self.update_events_and_anomalies(dt);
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
        if self.academy.is_practising() {
            self.apply_day_and_night();
            self.update_facility(dt);
        } else {
            self.update_station_life(dt);
        }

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

        if self.academy.is_practising() {
            self.update_lesson(dt);
        } else {
            self.update_progress(dt);
        }

        let mut tutorial = std::mem::take(&mut self.tutorial);
        let finished = tutorial.update(self, dt);
        self.tutorial = tutorial;
        if finished {
            self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
            self.push_log("GUIDE: FIRST MISSION COMPLETE — WHAT YOU CAN DO NEXT IS LISTED UNDER THE TABS");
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

        let silent = self.progress.ninth.is_silent();
        let leak = if silent { 0.0 } else { self.earth_leak() };
        // Fewer masts collect less sky, so the same signal sits in more noise.
        let masts = self.inst.array_nodes_online.iter().filter(|b| **b).count().max(1) as f32;
        let sky_noise_factor = self.truth.solar_flux_index.sqrt()
            * story::hush(self.progress.played_sec)
            * (1.0 + 0.6 * leak)
            * (5.0 / masts).sqrt();
        let thermal_sigma = 0.12 * (self.inst.cryo_temp_k / 4.2).sqrt() * sky_noise_factor * self.progress.ninth.hiss();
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

        let in_class = self.academy.is_practising();
        for n in 0..FFT_SIZE {
            let sample_t = t_base + (n as f64) / (SAMPLE_RATE_MHZ as f64 * 1_000_000.0);
            let mut v = normal.sample(&mut self.rng);

            if self.inst.high_voltage_enabled && leak > 0.0 {
                // Shortwave stations from over the rim, each fading in and out by itself.
                for (k, mhz) in crate::weather::BROADCAST_MHZ.iter().enumerate() {
                    let fade = 0.6 + 0.4 * (2.0 * PI * phase_at(t_base, 5.0 + k as f32)).sin();
                    v += leak * 0.22 * fade * (2.0 * PI * mhz * (n as f32) / SAMPLE_RATE_MHZ).sin();
                }
            }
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
                        // With the sixth mast up, the anomaly's beat has a faint echo.
                        let echo = self.progress.sixth.has_mast()
                            && src.is_anomaly()
                            && (0.0..duty).contains(&(phase - self.progress.sixth.echo()));
                        let pulse_envelope = if phase < duty {
                            smear_factor
                        } else if echo {
                            0.08 + 0.4 * smear_factor
                        } else {
                            0.08
                        };

                        let carrier = (2.0 * PI * freq * (n as f32) / SAMPLE_RATE_MHZ).sin();
                        let wobble = (2.0 * PI * phase_at(sample_t, 4.0)).cos() * 0.15;
                        if !in_class || src.flux_jy >= crate::academy::LINE_JY {
                            v += beam_gain * src.flux_jy * 0.18 * pulse_envelope * (carrier + wobble);
                        }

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
                            pol_y += mag * pa.sin() as f32;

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
            // In the silence the whole search goes dark.
            .update(&self.inst, &self.truth, if silent { 10.0 } else { thermal_sigma }, dt);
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

        if self.inst.high_voltage_enabled && !silent {
            self.progress.bursts.paint_row(&mut current_row, dt);
            self.progress.jupiter.paint_row(&mut current_row, self.jupiter_beam(), t_base);
            self.progress.shock.paint_row(&mut current_row, self.progress.played_sec);
        }
        self.waterfall_history.pop_back();
        self.waterfall_history.push_front(current_row);

        let vp_km_s = 4.2_f32;
        let vs_km_s = 2.4_f32;
        let since_origin = self.truth.since_quake_sec();
        let mut vault0_latest = 0.0_f32;
        let earth_swell = self.earthquakes.step(dt);
        let tap = self.progress.incidents.motion(t_base) + self.progress.sixth.motion(t_base) + self.progress.ninth.motion();

        let holds_still = self.anomaly.stage >= 1;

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
            let cracks = self.progress.eclipse.motion(idx, holds_still);
            // Moonquakes stop too, in the middle of an eclipse.
            let quake = if silent || self.progress.eclipse.is_still(holds_still) { 0.0 } else { p_wave + s_wave + self.progress.core.swell() };
            let creak = if silent { 0.0 } else { self.progress.creaks.motion(t_base, *coords) };
            let val = quake + creak + earth_swell + tap + cracks + seis_noise;
            if idx == 0 {
                vault0_latest = val;
            }
            self.seismic_vaults[idx].pop_front();
            self.seismic_vaults[idx].push_back(val);
        }

        self.ground_tape.push(vault0_latest, dt);

        // Scattered sunlight makes daytime photometry noisier.
        let dust_noise = 0.0004
            * (1.0 + self.facility.optical_dust_pct * 0.04)
            * (1.0 + 1.5 * self.truth.solar_illumination);
        let photo_noise = Normal::new(0.0, dust_noise).unwrap().sample(&mut self.rng);
        let latest_photo = self.progress.hunt.observe(t_base, dt, photo_noise);
        self.photometer_buffer.pop_front();
        self.photometer_buffer.push_back(latest_photo);
        self.update_shields(t_base, dt);

        self.audio_bridge
            .enabled
            .store(self.audio_enabled, Ordering::Relaxed);
        let mode_code = match self.inst.mode {
            InstrumentMode::Seismometer => 1,
            InstrumentMode::TransitPhotometer => 2,
            InstrumentMode::Decoder if self.incoming_bit.is_some() => 4,
            _ => 0,
        };
        if let Some(bit) = self.incoming_bit.filter(|_| mode_code == 4) {
            best_audio_pitch = if bit { 660.0 } else { 440.0 };
        }
        self.audio_bridge.mode.store(mode_code, Ordering::Relaxed);
        AudioBridge::store_f32(&self.audio_bridge.volume, self.audio_volume);
        AudioBridge::store_f32(
            &self.audio_bridge.noise_level,
            (thermal_sigma * (gain_linear / 8.0)).clamp(if silent { 0.0 } else { 0.02 }, 0.85),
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
        if self.class_command(&parts) {
            return;
        }
        match parts[0].to_uppercase().as_str() {
            "ACADEMY" => self.open_academy(),
            word @ ("ANSWER" | "NEXT" | "CIRCLE") => self.push_log(&format!("ERR: {word} IS FOR THE ACADEMY. TYPE 'ACADEMY' TO GO THERE")),
            "GUIDE" => {
                if parts.get(1).is_some_and(|a| a.eq_ignore_ascii_case("OFF")) {
                    self.tutorial.active = false;
                    self.push_log("GUIDE: HIDDEN — TYPE 'GUIDE' TO START IT AGAIN");
                } else if self.campaign.chapter_completed[0] {
                    self.push_log("GUIDE: COVERS CHAPTER 1, WHICH YOU HAVE FINISHED");
                } else {
                    self.tutorial = Tutorial::start();
                    self.push_log("GUIDE: STARTED — FOLLOW THE STEPS UNDER THE TABS");
                }
            }
            "MENU" => self.open_title(),
            "CAPTURE" => self.capture_burst(),
            "TIME" => self.start_timing(),
            "PRINT" => self.print_strip(),
            "KNOCK" => self.knock(),
            "OPEN" => self.open_door(),
            "COMPARE" => self.open_ripples(),
            "LOG" => self.log_command(&cmd[parts[0].len()..]),
            "LETTERS" => self.open_letters(),
            "KNOWN" => self.open_known(),
            "STATION" => self.station_command(parts.get(1).copied()),
            "STANDBY" if parts.len() >= 2 => self.standby(&parts[1..].join(" ")),
            "WAKE" if parts.len() == 2 => self.wake(parts[1]),
            "JUPITER" => self.aim_at_jupiter(),
            "FORECAST" if parts.len() == 2 => {
                if let Ok(sec) = parts[1].parse::<f32>() {
                    self.forecast_storm(sec);
                }
            }
            "BURSTS" => {
                let caught = self.progress.bursts.caught.clone();
                self.push_log(&format!("BURSTS RECORDED: {}/{}", caught.len(), crate::bursts::BURSTS.len()));
                for b in crate::bursts::BURSTS.iter().filter(|b| caught.iter().any(|n| n == b.name)) {
                    self.push_log(&format!("  {}  DISPERSION {:.0}  {}", b.name, b.dm, b.distance.to_uppercase()));
                }
            }
            "TONIGHT" => {
                if self.campaign.campaign_complete {
                    let today = self.today();
                    self.progress.nightly.roll(today);
                    for (task, done) in crate::nightly::tasks(today).iter().zip(self.progress.nightly.done) {
                        self.push_log(&format!("TONIGHT: [{}] {}", if done { "X" } else { " " }, task.how()));
                    }
                } else {
                    self.push_log("TONIGHT: THE NIGHTLY LIST STARTS WHEN THE STORY IS DONE");
                }
            }
            "MASTS" if parts.len() == 2 => match parts[1].to_uppercase().as_str() {
                "STOW" => self.stow_masts(true),
                "RAISE" => self.stow_masts(false),
                "TIMER" => self.masts_timer(),
                _ => self.push_log("ERR: USE MASTS STOW|RAISE|TIMER"),
            },
            "MEASURE" => self.record_planet(),
            "LISTEN" if parts.len() >= 2 => self.listen_to_world(&parts[1..].join(" ")),
            "DEPTH" if parts.len() == 2 => {
                if let Ok(metres) = parts[1].parse::<f32>() {
                    self.depth_command(metres);
                }
            }
            "REST" => self.rest_command(),
            "OVERNIGHT" => self.overnight_command(&parts[1..].join(" ")),
            "PEAKS" if parts.len() == 2 => {
                if let Ok(count) = parts[1].parse::<usize>() {
                    self.peaks_command(count);
                }
            }
            "HEAT" => self.heat_command(parts.get(1).copied().unwrap_or_default()),
            "APU" => self.apu_command(parts.get(1).copied()),
            "DEEP" => self.deep_command(&parts[1..]),
            "CORE" if parts.len() == 2 => {
                if let Ok(km) = parts[1].parse::<f32>() {
                    self.core_command(km);
                }
            }
            "SNIFF" => self.sniff_command(&parts[1..]),
            "AIR" if parts.len() == 2 => {
                if let Ok(k) = parts[1].parse::<f32>() {
                    self.air_command(k);
                }
            }
            "EARTH" => self.earth_command(&parts[1..]),
            "SHOCK" => self.shock_command(&parts[1..]),
            "FIELD" => self.field_command(parts.get(1).copied().unwrap_or_default()),
            "LISTEN" => {
                if story::hush(self.progress.played_sec) < 0.8 {
                    self.progress.felt_the_hush = true;
                    self.push_log("YOU LISTEN. IT IS SMOOTHER THAN IT SHOULD BE, AS IF SOMEBODY HAD PUT A HAND ON IT");
                } else {
                    self.push_log("YOU LISTEN. IT IS ONLY HISS");
                }
            }
            "SURVEY" if parts.len() >= 2 => {
                let name = parts[1..].join(" ");
                let Some(p) = pulsars::find(&name) else {
                    self.push_log(&format!("ERR: NO PULSAR '{name}' IN THE ATLAS. TRY 'SURVEY B1919+21'"));
                    return;
                };
                self.progress.survey = Some(p.name.into());
                self.atlas_pick = pulsars::ATLAS.iter().position(|a| a.name == p.name).unwrap_or(0);
                self.refresh_sources();
                self.inst.libration_comp_enabled = true;
                self.inst.target_ra = p.ra_deg;
                self.inst.target_dec = p.dec_deg;
                self.inst.bfo_freq_mhz = pulsars::SURVEY_MHZ;
                self.fold.reset();
                self.push_log(&format!("ATLAS: TURNING TO PSR {}. AUTOLOCK WHEN YOU GET THERE", p.name));
            }
            "HELP" => {
                self.push_log("NEW HERE? TYPE 'GUIDE' FOR A GUIDED FIRST MISSION, OR 'ACADEMY' TO PRACTISE | STUCK? TYPE 'HINT'");
                self.push_log("SCREENS: F1-F12, SHIFT+F1 ATLAS, SHIFT+F2 DECODER, SHIFT+F3 ARCHIVE, ESC MENU | SURVEY <PULSAR> | MEASURE | DEBRIEF");
                self.push_log("DSP/CAL: SLEW <RA> <DEC> | BFO <MHZ> | DM <VAL> | FOLD <SEC> | AUTOLOCK | CLEAN <ON|OFF|ITERS> | CALIBRATE <CLOCK|TRACKER>");
                self.push_log("FIELD/LIVE: LIVE <ON|OFF> | SUN <REAL|DAY|NIGHT|ECLIPSE> | NODE <0-4> <ON|OFF> | EPICENTER <X> <Y> | ROVER <GOTO X Y|REPAIR|CLEAN> | AUDIT | QUARANTINE <ID>");
                self.push_log("COMMS/IO: DIRECTIVES | DECRYPT | REPLY <AUTH> | TX | SAVE [FILE] | LOAD [FILE] | EXPORT [FILE] | STATUS");
                self.push_log("EXTRAS: CAPTURE (FREEZE A BURST) | BURSTS | TIME (TIME THE LOCKED PULSAR) | MASTS <STOW|RAISE> | APU <ON|OFF> | REST | OVERNIGHT <NAME> | TONIGHT | PRINT | LOG [TEXT] | LETTERS | STATION | COMPARE | JUPITER | FORECAST <SECONDS>");
            }
            "SUN" if parts.len() == 2 => {
                let want_day = match parts[1].to_uppercase().as_str() {
                    "ECLIPSE" => {
                        self.practise_eclipse();
                        return;
                    }
                    "REAL" => None,
                    "DAY" => Some(true),
                    "NIGHT" => Some(false),
                    _ => {
                        self.push_log("ERR: USE SUN REAL|DAY|NIGHT|ECLIPSE");
                        return;
                    }
                };
                self.truth.set_sun(unix_now(), want_day);
                self.progress.eclipse.call_off();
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
                        if let crate::nightly::Task::Tracker(q) = crate::nightly::tasks(self.today())[2] {
                            if qid.contains(q) {
                                self.tick_tonight(2);
                            }
                        }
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
                let path = parts.get(1).copied().unwrap_or(HAND_SAVE);
                self.save_state_json(path);
            }
            "LOAD" => {
                let path = match parts.get(1).copied() {
                    Some(word) if word.eq_ignore_ascii_case("PREVIOUS") => PREVIOUS,
                    Some(path) => path,
                    None => HAND_SAVE,
                };
                self.load_state_json(path);
            }
            "EXPORT" => {
                match parts.get(1).copied() {
                    Some(word) if word.eq_ignore_ascii_case("LOGBOOK") => self.export_logbook(crate::logbook::FILE),
                    path => self.export_mission_log(path.unwrap_or("daedalus_mission_log.txt")),
                }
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
                "LINE" => self.run_line(),
                "LIFT" => self.lift_mast(),
                _ => self.push_log("ERR: USE ROVER GOTO <X> <Y> | REPAIR | CLEAN | LINE | LIFT"),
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
                let hint = self.next_hint();
                self.push_log(&format!("HINT: {hint}"));
                self.progress.ninth.hints += (self.progress.ninth.stage == crate::ninth::Stage::Door) as u32;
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
                    if self.traces_the_creaking([x, y]) {
                        return;
                    }
                    let err_km = ((x - self.truth.active_quake.epicenter_x_km).powi(2)
                        + (y - self.truth.active_quake.epicenter_y_km).powi(2))
                    .sqrt();
                    self.progress.known.note_least("quake", err_km);
                    self.push_log(&format!(
                        "SEISMIC TRIANGULATION LOGGED: ({:.1}, {:.1}) km | RESIDUAL ERROR: {:.2} km",
                        x, y, err_km
                    ));
                    let quake_tonight = matches!(crate::nightly::tasks(self.today())[2], crate::nightly::Task::Quake);
                    if quake_tonight && !self.academy.is_practising() && err_km < crate::nightly::QUAKE_KM {
                        self.tick_tonight(2);
                    }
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
                    "SUN: {}{} | SOLAR {:.0}W + ISOTOPE {:.0}W + AUX {:.0}W",
                    daedalus_sun_report(self.truth.sun_time()),
                    if self.truth.sun_simulated { " (PRACTICE)" } else { "" },
                    self.solar_w(),
                    ISOTOPE_POWER_W,
                    self.progress.apu.watts()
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
                    self.aim_at_map_star();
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
                    target_idx = Some(if i.modifiers.shift && idx < 3 { idx + 12 } else { idx });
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
        // The scan lines are on the glass over the whole console. Here only the tube's own edge.
        theme::corners(painter, rect.shrink(0.5), 9.0, Stroke::new(1.0, DIM));
    }

    pub(crate) fn draw_sky_map(&mut self, ui: &mut egui::Ui, height: f32) {
        let desired_size = Vec2::new(ui.available_width(), height);
        let (rect, response) =
            ui.allocate_exact_size(desired_size, egui::Sense::click_and_drag());
        let painter = ui.painter_at(rect);

        let picture = theme::picture_start(&painter);
        painter.rect_filled(rect, 0.0, WELL);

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

        let grid_stroke = Stroke::new(0.75, GRID);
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
                AMBER
            } else {
                GREEN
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
            let amber = AMBER;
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
            painter.circle_stroke(p, 2.5, Stroke::new(1.0, BLUE));
            if self.academy.is_practising() {
                painter.text(p + Vec2::new(5.0, -4.0), egui::Align2::LEFT_CENTER, q.catalog_id, FontId::monospace(9.5), BLUE);
            }
        }

        let act_pos = to_screen(self.inst.actual_ra, self.inst.actual_dec);
        let rx = (self.inst.beamwidth_deg / 360.0) * rect.width();
        let ry = (self.inst.beamwidth_deg / 180.0) * rect.height();
        let beam_r = rx.max(ry).max(7.0);
        let beam_color = if self.inst.libration_comp_enabled {
            GREEN
        } else {
            AMBER
        };

        painter.circle_stroke(act_pos, beam_r, Stroke::new(1.4, beam_color));
        painter.circle_filled(act_pos, 2.0, beam_color);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, EDGE));
        theme::recolour(&painter, picture, self.inst.crt_phosphor);
    }

    fn draw_polarization_scope(&mut self, ui: &mut egui::Ui) {
        if self.progress.shields.on.is_some() {
            return self.draw_shields(ui);
        }
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "HOW THE RADIO WAVES ARE TWISTED (STOKES Q, U)   SOLAR STORM {:+.2} rad/m²   PLASMA {:.1} cm⁻³",
                    self.truth.cme_faraday_rm, self.truth.cme_plasma_density_cm3
                ))
                .font(FontId::monospace(11.5))
                .strong(),
            );
            let next = self.world_to_hear().map(|w| w.planet).or(self.progress.planets.last().map(|n| n.as_str())).map(str::to_string);
            if let Some(planet) = next {
                if ui.button(RichText::new("LISTEN TO A PLANET").font(FontId::monospace(11.0))).clicked() {
                    self.execute_command(&format!("LISTEN {planet}"));
                }
            }
        });

        let desired_size = Vec2::new(ui.available_width(), ui.available_height());
        let (rect, _response) = ui.allocate_exact_size(desired_size, egui::Sense::hover());
        let painter = ui.painter_at(rect);

        painter.rect_filled(rect, 0.0, WELL);

        self.draw_polarimeter(&painter, rect);

        self.apply_crt_overlay(&painter, rect);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, EDGE));
    }

    fn draw_blind_search_matrix(&mut self, ui: &mut egui::Ui) {
        self.draw_hum(ui);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "EVERY PERIOD AND DISPERSION AT ONCE   BEST: {:.2} DM, {:.4} s, {:.1}σ",
                    self.blind_search.best_dm,
                    self.blind_search.best_period,
                    self.blind_search.best_snr
                ))
                .font(FontId::monospace(11.5))
                .strong()
                .color(AMBER),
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

        painter.rect_filled(rect, 0.0, WELL);

        let picked = response.interact_pointer_pos().filter(|_| response.clicked());
        if let Some((dm, p)) = self.draw_search(&painter, rect, picked) {
            self.inst.dedispersion_dm = dm;
            self.fold.fold_period_sec = p;
            self.fold.reset();
            self.push_log(&format!("MATRIX CELL SELECTED: DM {dm:.2} PC/CM^3 | FOLD P {p:.4}s"));
        }

        self.apply_crt_overlay(&painter, rect);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, EDGE));
    }

    fn draw_interferometer_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "FIVE MASTS, ONE EYE   PAIRS {}/10   WAVELENGTH {:.1} m   PEAK {:.2}",
                    self.interferometer.active_baselines,
                    299.792 / self.inst.bfo_freq_mhz.max(1.0),
                    self.interferometer.clean_peak_flux
                ))
                .font(FontId::monospace(11.5))
                .strong(),
            );
            ui.checkbox(&mut self.interferometer.clean_enabled, "REMOVE GHOSTS");
            ui.add(
                egui::Slider::new(&mut self.interferometer.clean_gain, 0.05..=0.50)
                    .text("STRENGTH"),
            );
        });

        let (rect, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        self.draw_image(&painter, rect);
        self.apply_crt_overlay(&painter, rect);
    }

    fn draw_triaxial_seismic_view(&mut self, ui: &mut egui::Ui) {
        if self.progress.core.open {
            return self.draw_core(ui);
        }
        if self.progress.air.open {
            return self.draw_air(ui);
        }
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
                    AMBER,
                    GREEN,
                    BLUE,
                ];
                let plot_h = ((avail_h - 14.0) / 3.0).max(90.0);

                for idx in 0..3 {
                    self.draw_vault_trace(ui, idx, station_names[idx], station_colors[idx], plot_h);
                }
                self.point_out(ui.painter(), ui.min_rect(), crate::academy::Spot::Vaults);
            });

            ui.vertical(|ui| {
                ui.set_width(right_w);
                ui.label(
                    RichText::new("CRATER DAEDALUS IMPACT LOCATOR (CLICK TO TRIANGULATE)")
                        .font(FontId::monospace(10.5))
                        .strong(),
                );
                let knocking = self.progress.sixth.stage == crate::sixth::Stage::Knocking;
                if knocking && crate::screens::big_button(ui, "KNOCK", true) {
                    self.execute_command("KNOCK");
                }
                let drawer = self.progress.core.is_waiting();
                if drawer {
                    self.draw_drawer_shelf(ui);
                }
                let sniffer = self.progress.air.is_waiting();
                if sniffer {
                    self.draw_air_shelf(ui);
                }
                let map_h = (avail_h - 24.0 - 176.0 - if knocking { 33.0 } else { 0.0 } - if drawer { 26.0 } else { 0.0 } - if sniffer { 26.0 } else { 0.0 }).max(200.0);
                let map_h = if self.academy.is_practising() { (avail_h - 136.0).max(140.0) } else { map_h };
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(right_w, map_h), egui::Sense::click());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, WELL);

                let center = rect.center();
                let scale = (rect.width().min(rect.height()) * 0.44) / 50.0;

                if response.clicked() {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let est_x = ((pos.x - center.x) / scale).clamp(-50.0, 50.0);
                        let est_y = ((center.y - pos.y) / scale).clamp(-50.0, 50.0);
                        self.execute_command(&format!("EPICENTER {:.1} {:.1}", est_x, est_y));
                    }
                }

                crate::faces::map_frame(&painter, rect, scale);

                let creaking = self.creaks_to_find();
                if creaking {
                    painter.text(rect.left_top() + Vec2::new(8.0, 8.0), egui::Align2::LEFT_TOP, "AMBER: THE TICKING", FontId::monospace(10.0), AMBER);
                } else if self.progress.creaks.found {
                    painter.circle_filled(center, 2.5, AMBER);
                    painter.text(center + Vec2::new(7.0, 0.0), egui::Align2::LEFT_CENTER, "THE HOUSE", FontId::monospace(10.0), AMBER);
                }
                let vault_labels = ["V-N", "V-W", "V-R"];
                for (i, coords) in Self::VAULT_COORDS_KM.iter().enumerate() {
                    let vp = Pos2::new(center.x + coords[0] * scale, center.y - coords[1] * scale);
                    let dx = coords[0] - self.truth.active_quake.epicenter_x_km;
                    let dy = coords[1] - self.truth.active_quake.epicenter_y_km;
                    let true_dist_km = (dx * dx + dy * dy).sqrt();

                    if let Some(km) = self.academy.circle(i) {
                        // In class the player draws the circles.
                        painter.circle_stroke(vp, km * scale, Stroke::new(1.5, [AMBER, GREEN, BLUE][i]));
                    } else {
                        painter.circle_stroke(
                            vp,
                            true_dist_km * scale,
                            Stroke::new(0.7, Color32::from_rgba_unmultiplied(90, 175, 135, 65)),
                        );
                    }
                    if creaking {
                        // Over the quake's own circle: how far off the ticking is
                        let km = finds::distance(*coords, crate::creaks::SOURCE_KM);
                        painter.circle_stroke(vp, km * scale, Stroke::new(1.3, AMBER.gamma_multiply(0.75)));
                    }
                    crate::faces::vault_mark(&painter, vp, vault_labels[i]);
                }

                let est_pos = Pos2::new(
                    center.x + self.inst.operator_est_epicenter[0] * scale,
                    center.y - self.inst.operator_est_epicenter[1] * scale,
                );
                crate::faces::estimate_mark(&painter, est_pos);

                self.apply_crt_overlay(&painter, rect);
                painter.rect_stroke(rect, 0.0, Stroke::new(1.0, EDGE));
                self.point_out(ui.painter(), rect, crate::academy::Spot::QuakeMap);
                if self.academy.is_practising() {
                    self.draw_compass(ui);
                } else {
                    self.draw_earthquake_list(ui);
                }
            });
        });
    }

    fn draw_earthquake_list(&mut self, ui: &mut egui::Ui) {
        let dim = DIM;
        let blue = BLUE;
        let text = |s: String, color: Color32| {
            RichText::new(s).font(FontId::monospace(10.5)).color(color)
        };
        ui.add_space(4.0);
        ui.label(text("REAL EARTHQUAKES, LAST 24 H (CLICK TO REPLAY)".into(), AMBER));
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
                "Tick LIVE DATA at the top to load them.".into()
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
                let button = egui::Button::new(text(row, TEXT))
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
        let snr = self.cosmo.trough_snr;
        ui.label(
            RichText::new(format!(
                "THE FIRST HYDROGEN   {:.1} h OF DATA   DIP {:.1}σ OF {TROUGH_SIGMA} NEEDED   NODE NOISE {:.0}%",
                self.cosmo.integrated_hours,
                snr,
                self.cosmo.rfi_contamination * 100.0,
            ))
            .font(FontId::monospace(11.5))
            .color(if snr > TROUGH_SIGMA { GREEN } else { AMBER }),
        );
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.cosmo.fg_spectral_index, 2.00..=3.10).text("BETA"))
                .on_hover_text("How steeply the Galaxy fades with frequency");
            ui.add(egui::Slider::new(&mut self.cosmo.fg_gain_scale, 0.70..=1.30).text("GAIN"))
                .on_hover_text("How bright the Galaxy is");
            if ui.button("CLEAR BUFFER").clicked() {
                self.cosmo.clear_buffer();
                self.push_log("COSMO: 21-CM INTEGRATION BUFFER FLUSHED");
            }
        });

        let (rect, response) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        self.draw_hydrogen(&painter, rect, response.hover_pos());
        self.apply_crt_overlay(&painter, rect);
    }

    fn draw_rover_console(&mut self, ui: &mut egui::Ui) {
        if self.progress.soundings.open {
            return self.draw_soundings(ui);
        }
        ui.label(
            RichText::new(format!(
                "PERDIX   AT {:.0}, {:.0} m   BATTERY {:.0}%   {}",
                self.rover.pos_m[0], self.rover.pos_m[1], self.rover.battery_pct, self.rover.status_text
            ))
            .font(FontId::monospace(11.5))
            .color(AMBER),
        );
        ui.horizontal(|ui| {
            for (label, command, hint) in [
                ("REPAIR MAST", "ROVER REPAIR", "Repair the nearest mast. Drive there first"),
                ("CLEAN RADIATORS", "ROVER CLEAN", "Brush the dust off the radiators"),
                ("COME HOME", "ROVER GOTO 0 0", "Drive back to the charging pad"),
                ("RUN A LINE", "ROVER LINE", "Drive a short straight line here, and see what is under the ground"),
            ] {
                if ui.button(label).on_hover_text(hint).clicked() {
                    self.execute_command(command);
                }
            }
            if self.progress.soundings.has_line() && ui.button("SEE THE LINE").clicked() {
                self.progress.soundings.open = true;
            }
            for node in 0..5 {
                let [x, y] = self.interferometer.node_xy_m[node];
                if self.inst.array_node_health[node] < 95.0
                    && ui.button(format!("GO TO N{node}")).clicked()
                {
                    self.execute_command(&format!("ROVER GOTO {x:.0} {y:.0}"));
                }
            }
            if self.progress.ninth.stage == crate::ninth::Stage::Lift && self.progress.sixth.has_mast() {
                for (label, command) in [("GO TO N5", "ROVER GOTO 110 -500"), ("LIFT THE MAST", "ROVER LIFT")] {
                    if ui.button(label).clicked() {
                        self.execute_command(command);
                    }
                }
            }
            ui.label(RichText::new("or click the map").font(FontId::monospace(10.0)).color(DIM));
        });

        let (rect, mut side) = crate::screens::split(ui, 250.0);
        let response = ui.interact(rect, ui.id().with("rover_map"), egui::Sense::click());
        self.draw_ground_radar(&mut side);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(10, 27, 18));

        let center = rect.center();
        let scale = (rect.width().min(rect.height()) * 0.44) / 550.0;

        if response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                let wx = ((pos.x - center.x) / scale).clamp(-550.0, 550.0);
                let wy = ((center.y - pos.y) / scale).clamp(-550.0, 550.0);
                self.execute_command(&format!("ROVER GOTO {:.0} {:.0}", wx, wy));
            }
        }

        // The ground: craters in low light, always in the same places
        for n in 0..110u32 {
            let h = |k: u32| theme::scatter(n * 3 + k);
            let at = rect.min + Vec2::new(h(0) * rect.width(), h(1) * rect.height());
            let r = 3.0 + h(2).powi(6) * 42.0;
            painter.circle_filled(at + Vec2::splat(r * 0.10), r, Color32::from_rgb(26, 70, 44));
            painter.circle_filled(at, r, Color32::from_rgb(4, 11, 7));
            painter.circle_filled(at + Vec2::splat(r * 0.16), r * 0.78, Color32::from_rgb(8, 21, 14));
        }
        for n in 1..5 {
            let [x, y] = self.interferometer.node_xy_m[n];
            let mast = center + Vec2::new(x, -y) * scale;
            painter.line_segment([center, mast], Stroke::new(1.0, EDGE));
        }
        crate::faces::survey_grid(&painter, rect, center, scale);

        for n in 0..5 {
            let nx = center.x + self.interferometer.node_xy_m[n][0] * scale;
            let ny = center.y - self.interferometer.node_xy_m[n][1] * scale;
            let np = Pos2::new(nx, ny);
            let hp = self.inst.array_node_health[n];
            let col = if hp >= 90.0 {
                GREEN
            } else {
                AMBER
            };
            painter.circle_stroke(np, 6.0, Stroke::new(1.4, col));
            if hp < 95.0 {
                // Perdix can mend it from here. RoverState::update has the same distance.
                crate::faces::reach_ring(&painter, np, 45.0 * scale, col.gamma_multiply(0.6));
            }
            painter.text(
                np + if hp < 95.0 { Vec2::new(45.0 * scale + 5.0, 0.0) } else { Vec2::new(8.0, -5.0) },
                egui::Align2::LEFT_CENTER,
                format!("N{} ({:.0}%)", n, hp),
                FontId::monospace(10.0),
                col,
            );
        }

        if self.progress.sixth.has_mast() {
            let [x, y] = crate::sixth::footing();
            let mast = center + Vec2::new(x, -y) * scale;
            painter.line_segment([center, mast], Stroke::new(1.0, EDGE));
            painter.circle_stroke(mast, 6.0, Stroke::new(1.4, GREEN));
            painter.text(mast + Vec2::new(8.0, -5.0), egui::Align2::LEFT_CENTER, "N5", FontId::monospace(10.0), GREEN);
        }
        for f in finds::FINDS.iter().filter(|f| self.progress.finds.iter().any(|id| id == f.id)) {
            // Moved a little to one side, to make room for another
            let moved = f.id == "chair" && self.progress.ninth.stage >= crate::ninth::Stage::Morning;
            let at = center + Vec2::new(f.at_m[0] + if moved { 14.0 } else { 0.0 }, -f.at_m[1]) * scale;
            painter.add(egui::Shape::convex_polygon(
                [(0.0, -5.0), (5.0, 0.0), (0.0, 5.0), (-5.0, 0.0)].map(|(x, y)| at + Vec2::new(x, y)).to_vec(),
                AMBER,
                Stroke::NONE,
            ));
            painter.text(at + Vec2::new(0.0, 8.0), egui::Align2::CENTER_TOP, f.name, FontId::proportional(11.0), DIM);
        }
        // Stones that have been measured under the ground
        for ([x, y], deep) in self.progress.soundings.marks() {
            let at = center + Vec2::new(x, -y) * scale;
            for d in [Vec2::splat(3.0), Vec2::new(3.0, -3.0)] {
                painter.line_segment([at - d, at + d], Stroke::new(1.0, BLUE));
            }
            painter.text(at + Vec2::new(6.0, 0.0), egui::Align2::LEFT_CENTER, format!("{deep:.1} m"), FontId::monospace(9.0), DIM);
        }
        // The radar sweeping the ground around the rover
        let sweep = (self.truth.mission_time_sec * 0.6).fract() as f32;
        painter.circle_stroke(
            center + Vec2::new(self.rover.pos_m[0], -self.rover.pos_m[1]) * scale,
            sweep * finds::RADAR_M * scale,
            Stroke::new(1.0, BLUE.gamma_multiply(0.45 * (1.0 - sweep))),
        );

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
        if finds::distance(self.rover.pos_m, self.rover.target_m) > 25.0 {
            painter.circle_stroke(wp, 4.0, Stroke::new(1.2, AMBER));
        }
        crate::faces::rover_mark(&painter, rp, wp - rp);
        painter.text(rp + Vec2::new(12.0, 10.0), egui::Align2::LEFT_CENTER, "PERDIX", FontId::monospace(10.0), BLUE);

        self.apply_crt_overlay(&painter, rect);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, EDGE));
    }

    fn draw_ground_radar(&mut self, ui: &mut egui::Ui) {
        ui.label(theme::mono("GROUND RADAR", 11.0, AMBER));
        let off = self.is_off(crate::seventh::RADAR);
        let level = if off { 0.0 } else { finds::radar(self.rover.pos_m, &self.progress.finds) };
        ui.add(egui::ProgressBar::new(level).desired_height(10.0).rounding(0.0).fill(if level > 0.75 { AMBER } else { BLUE }));
        let all = self.progress.finds.len() == finds::FINDS.len();
        let text = match level {
            _ if off => "Switched off. Perdix is following his own tracks.",
            _ if all => "Nothing left to find. Perdix keeps looking.",
            l if l > 0.75 => "Very close.",
            l if l > 0.35 => "Something is out here.",
            l if l > 0.0 => "A faint echo.",
            _ => "Only dust. Drive somewhere new.",
        };
        ui.label(theme::prose(text, 15.0, TEXT));
        ui.add_space(8.0);
        ui.label(theme::mono(
            format!("FOUND  {}/{}", self.progress.finds.len(), finds::FINDS.len()),
            11.0,
            AMBER,
        ));
        for f in finds::FINDS.iter() {
            if !self.progress.finds.iter().any(|id| id == f.id) {
                ui.label(theme::mono("?", 12.0, DIM));
            } else if ui.button(theme::prose(f.name, 14.0, TEXT)).on_hover_text("Look at it again").clicked() {
                self.card = Some(story::Card::new("FOUND IN THE CRATER", f.name, f.text, "CARRY ON"));
            }
        }
        ui.add_space(10.0);
        self.draw_rover_dials(ui);
    }

    fn draw_frame_inspector(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "STATION DATA FRAMES   FALSE {}   QUARANTINED {}",
                    self.inspector.spoof_detected_count, self.inspector.quarantined_count
                ))
                .font(FontId::monospace(11.5))
                .color(AMBER),
            );
            if ui.button("CHECK ALL").on_hover_text("AUDIT: work out every checksum again").clicked() {
                self.execute_command("AUDIT");
            }
        });
        ui.label(
            RichText::new("Each line is one packet. Its last two bytes should match its contents. A red one was not written by this station.")
                .size(13.0)
                .color(DIM),
        );

        ui.label(theme::mono(
            format!("{:<6}{:<9}{:<8}{:<6}| {:<12}| {:<12}| {:<60}| {:<6} OURS", "NO.", "FROM", "", "MARK", "NUMBER", "CLOCK", "DATA", "SUM"),
            10.0,
            DIM,
        ));
        let mut quarantine_target = None;
        let room = ui.available_height();
        // Eighteen packets need this much. What is left under them is for the newest one.
        let bits = room > 505.0;
        egui::ScrollArea::vertical().max_height(if bits { room - 92.0 } else { room }).show(ui, |ui| {
            for f in self.inspector.frames.iter().rev() {
                let crc_ok = f.computed_crc == f.packet_crc;
                let row_col = if f.quarantined {
                    DIM
                } else if !crc_ok || f.spoof_flag {
                    RED
                } else {
                    TEXT
                };

                let mut hex_str = String::with_capacity(96);
                for (idx, b) in f.bytes.iter().enumerate() {
                    if idx == 2 || idx == 6 || idx == 10 || idx == 30 {
                        hex_str.push_str("| ");
                    }
                    hex_str.push_str(&format!("{:02X} ", b));
                }

                ui.horizontal(|ui| {
                    let status_tag = if f.quarantined {
                        "[ASIDE]"
                    } else if !crc_ok {
                        "[FALSE]"
                    } else {
                        "[OK]"
                    };
                    ui.label(
                        RichText::new(format!(
                            "{:<6}{:<9}{:<8}{} {:04X}",
                            f.frame_id,
                            f.subsystem,
                            status_tag,
                            hex_str,
                            f.computed_crc
                        ))
                        .font(FontId::monospace(10.0))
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

        if bits {
            self.draw_packet_bits(ui);
        }

        if let Some(id) = quarantine_target {
            self.execute_command(&format!("QUARANTINE {}", id));
        }
    }

    fn draw_astrometry_clock_view(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new(format!(
                "CLOCK {:+.1} μs OFF, DRIFTING {:.2} μs/s   STAR TRACKER OFF BY {:+.2}°, {:+.2}°",
                self.inst.rb_clock_drift_us,
                self.inst.rb_clock_rate_us_s,
                self.inst.tracker_bias_ra_deg,
                self.inst.tracker_bias_dec_deg
            ))
            .font(FontId::monospace(11.5))
            .color(AMBER),
        );
        ui.horizontal(|ui| {
            for (label, command) in [("SET CLOCK", "CALIBRATE CLOCK"), ("ZERO TRACKER", "CALIBRATE TRACKER")] {
                if ui.button(label).clicked() {
                    self.execute_command(command);
                }
            }
            ui.label(RichText::new("TURN TO QUASAR").font(FontId::monospace(10.0)).color(DIM));
            for q in self.truth.quasars.clone() {
                if ui.button(q.catalog_id.to_string()).clicked() {
                    self.execute_command(&format!("SLEW {:.2} {:.2}", q.ra_deg, q.dec_deg));
                }
            }
        });

        ui.add_space(4.0);
        let desired_size = Vec2::new(ui.available_width(), ui.available_height());
        let (rect, _) = ui.allocate_exact_size(desired_size, egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, WELL);

        self.draw_tracker(&painter, rect);

        let cme_status = if self.truth.cme_storm_active {
            format!(
                "SOLAR WIND GUSTING | Np: {:.1} cm^-3 | RM: +{:.2} rad/m^2",
                self.truth.cme_plasma_density_cm3, self.truth.cme_faraday_rm
            )
        } else {
            format!(
                "SOLAR WIND NOMINAL | NEXT GUST IN {:.0}s",
                self.truth.cme_eta_sec
            )
        };
        painter.text(
            rect.left_bottom() + Vec2::new(10.0, -10.0),
            egui::Align2::LEFT_BOTTOM,
            cme_status,
            FontId::monospace(11.0),
            if self.truth.cme_storm_active {
                RED
            } else {
                GREEN
            },
        );

        self.apply_crt_overlay(&painter, rect);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, EDGE));
    }

    fn draw_comms_uplink_view(&mut self, ui: &mut egui::Ui) {
        let snap = self.live_feeds.lock().unwrap().clone();

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "MESSAGES FROM EARTH   LUNAR RECONNAISSANCE ORBITER {:+.0}° UP, {:.0} km AWAY, ORBIT {:.1}°   OMEGA KEY {}",
                    snap.lro_elevation_deg,
                    snap.lro_range_km,
                    snap.lro_inclination_deg,
                    if self.comms.cipher_key_unlocked {
                        "UNLOCKED"
                    } else {
                        "LOCKED"
                    }
                ))
                .font(FontId::monospace(11.5))
                .strong()
                .color(BLUE),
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
        // With height to spare, the relay's forecast goes under the messages and the sky gets its whole column.
        let tall = avail_h > 800.0;
        let forecast_h = if tall { avail_h * 0.34 } else { 0.0 };

        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(left_w);
                if tall {
                    let column = ui.available_rect_before_wrap();
                    let rect = Rect::from_min_size(Pos2::new(column.left(), column.top() + avail_h - 5.0 - forecast_h), Vec2::new(left_w, forecast_h));
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, 0.0, WELL);
                    self.draw_relay_forecast(&painter, rect);
                    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, EDGE));
                }
                ui.label(
                    RichText::new("HOUSTON / L2 ENCRYPTED DIRECTIVE QUEUE")
                        .font(FontId::monospace(11.0))
                        .strong(),
                );
                ui.add_space(4.0);

                let mut pending_reply_code: Option<String> = None;
                let mut trigger_decrypt = false;

                egui::ScrollArea::vertical()
                    .max_height((avail_h - 38.0 - forecast_h).max(200.0))
                    .show(ui, |ui| {
                        for d in &self.comms.directives {
                            let frame_col = if d.replied {
                                GREEN
                            } else if d.decrypted {
                                AMBER
                            } else if d.received {
                                RED
                            } else {
                                DIM
                            };

                            egui::Frame::none()
                                .fill(WELL)
                                .stroke(Stroke::new(1.0, frame_col))
                                .inner_margin(8.0)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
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
                                        "[NO CARRIER. NOTHING ON THIS CHANNEL YET]"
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
                                                        .color(GREEN),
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
                                                    .color(GREEN),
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
                    RichText::new("THE SKY OVER DAEDALUS (LRO & L2 RELAY)")
                        .font(FontId::monospace(11.0))
                        .strong(),
                );
                let radar_h = (avail_h - 28.0).max(200.0);
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(right_w, radar_h), egui::Sense::hover());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, WELL);

                if tall {
                    self.draw_passes(&painter, rect, snap.lro_elevation_deg);
                } else {
                    let split = rect.bottom() - 96.0_f32.max(rect.height() * 0.27) - 18.0;
                    let (dial, forecast) = rect.split_top_bottom_at_y(split);
                    self.draw_passes(&painter, dial, snap.lro_elevation_deg);
                    self.draw_relay_forecast(&painter, forecast);
                }

                self.apply_crt_overlay(&painter, rect);
                painter.rect_stroke(rect, 0.0, Stroke::new(1.0, EDGE));
            });
        });
    }
}

impl eframe::App for LunarTerminalApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.draw_frame(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.leave_class();
        self.autosave();
    }
}

impl LunarTerminalApp {
    fn draw_tutorial(&mut self, ctx: &egui::Context) {
        let Some(step) = self.tutorial.current() else {
            return;
        };
        let done = self.tutorial.step_is_done();
        let status = self.tutorial.status(self);
        let green = GREEN;
        let amber = AMBER;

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
                            .color(BLUE),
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

    /// Perdix driving and the kettle, as heard at the desk.
    fn set_room_sounds(&self, on: bool) {
        let far = finds::distance(self.rover.pos_m, [0.0, 0.0]);
        let driving = finds::distance(self.rover.pos_m, self.rover.target_m) > 4.0 && self.rover.battery_pct > 2.0;
        let motor = if on && driving { 1.0 / (1.0 + far / 150.0) } else { 0.0 };
        let kettle = if on { self.progress.incidents.kettle() } else { 0.0 };
        AudioBridge::store_f32(&self.audio_bridge.motor, motor);
        AudioBridge::store_f32(&self.audio_bridge.kettle, kettle);
    }

    /// How fast data goes to Earth. The higher the relay stands, the faster.
    pub(crate) fn send_rate_mb_s(&self) -> f32 {
        4.5 * (self.truth.l2_relay_elevation_deg / 45.0).clamp(0.25, 1.0)
    }

    fn draw_frame(&mut self, ctx: &egui::Context) {
        if self.academy.wants_out() {
            self.leave_class();
        }
        if self.on_title {
            theme::apply(ctx);
            self.last_frame_time = ctx.input(|i| i.time);
            self.live_feeds.lock().unwrap().enabled = self.use_live_data;
            self.observatory.watch(self.use_live_data, false, self.live_view.tab, 0);
            self.audio_bridge.enabled.store(self.audio_enabled, Ordering::Relaxed);
            self.audio_bridge.mode.store(3, Ordering::Relaxed);
            self.set_room_sounds(false);
            AudioBridge::store_f32(&self.audio_bridge.volume, self.audio_volume);
            ctx.request_repaint();
            self.draw_title(ctx);
            theme::glass(ctx, self.inst.crt_scanlines);
            return;
        }
        if self.progress.rest.is_asleep() {
            theme::apply(ctx);
            self.set_room_sounds(false);
            self.draw_asleep(ctx);
            return;
        }
        self.handle_hotkeys(ctx);

        let now = ctx.input(|i| i.time);
        let dt = if self.last_frame_time == 0.0 {
            0.016
        } else {
            (now - self.last_frame_time).min(0.1)
        };
        self.last_frame_time = now;

        self.live_feeds.lock().unwrap().enabled = self.use_live_data;
        self.observatory.watch(
            self.use_live_data,
            self.inst.mode == InstrumentMode::LiveSky,
            self.live_view.tab,
            self.live_view.sun_band,
        );
        ctx.request_repaint();
        if ctx.input(|i| i.key_pressed(Key::Escape)) && self.card.is_none() {
            self.open_title();
            return;
        }
        // The station waits while the player reads a card.
        let running = !self.draw_card(ctx);
        if running {
            self.update_simulation(dt as f32);
        }
        self.set_room_sounds(running);
        self.update_tube(dt as f32);

        theme::apply(ctx);
        self.draw_notices(ctx, dt as f32);

        if self.show_debrief_modal {
            egui::Window::new("OPERATOR'S REPORT")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .min_width(620.0)
                .show(ctx, |ui| {
                    ui.set_min_width(600.0);
                    if let Some(ref text) = self.campaign.debrief_text {
                        ui.label(RichText::new(text).font(FontId::monospace(11.5)));
                    }
                    ui.add_space(8.0);
                    if ui.button("CLOSE").clicked() {
                        self.show_debrief_modal = false;
                    }
                });
        }

        self.draw_header(ctx);
        self.draw_tutorial(ctx);
        self.draw_lesson(ctx);
        self.draw_console(ctx);
        self.draw_control_deck(ctx);

        let casing = if crate::shell::is_wide(ctx) { theme::Casing::WIDE } else { theme::Casing::SNUG };
        let screen = egui::Frame::none().fill(theme::CHASSIS).inner_margin(casing.margin());
        egui::CentralPanel::default().frame(screen).show(ctx, |ui| {
            let bare = theme::picture_start(ui.painter());
            let glass = theme::tube(ui.painter(), ui.max_rect().expand2(casing.margin()), casing);
            let picture = theme::picture_start(ui.painter());
            match self.inst.mode {
            InstrumentMode::VlfRadioArray if self.shows_earth_tape() => self.draw_stranger(ui),
            InstrumentMode::VlfRadioArray if self.shows_shock() => self.draw_shock(ui),
            InstrumentMode::VlfRadioArray => {
                let total_w = ui.available_width();
                let avail_h = ui.available_height();
                let left_w = (total_w * 0.54).max(320.0);
                let right_w = (total_w - left_w - 10.0).max(260.0);

                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(left_w);
                        let mut waterfall_h = avail_h - 24.0;
                        if self.progress.bursts.held.is_some() || !self.progress.bursts.caught.is_empty() {
                            self.draw_burst_shelf(ui);
                            waterfall_h -= 26.0;
                        }
                        if self.progress.shock.is_on_its_way() && self.progress.bursts.held.is_none() {
                            self.draw_shock_shelf(ui);
                            waterfall_h -= 26.0;
                        }
                        if self.progress.stranger.is_waiting() && self.progress.bursts.held.is_none() {
                            self.draw_earth_shelf(ui);
                            waterfall_h -= 26.0;
                        }
                        if self.progress.bursts.held.is_some() {
                            self.draw_burst_fit(ui, waterfall_h);
                            return;
                        }
                        ui.label(
                            RichText::new(format!(
                                "RADIO SKY, NEWEST AT THE TOP, 0-30 MHz (LISTENING AT {:.2})",
                                self.inst.bfo_freq_mhz
                            ))
                            .font(FontId::monospace(11.5))
                            .strong(),
                        );
                        self.draw_waterfall_sized(ui, waterfall_h.max(220.0));
                    });

                    ui.vertical(|ui| {
                        ui.set_width(right_w);
                        let (rect, response) = ui.allocate_exact_size(Vec2::new(right_w, avail_h), egui::Sense::hover());
                        self.draw_analyser(&ui.painter_at(rect), rect, response.hover_pos());
                    });
                });
            }
            InstrumentMode::Seismometer => self.draw_triaxial_seismic_view(ui),
            InstrumentMode::TransitPhotometer => self.draw_planet_hunt(ui),
            InstrumentMode::PolarizationScope => self.draw_polarization_scope(ui),
            InstrumentMode::BlindSearchMatrix => self.draw_blind_search_matrix(ui),
            InstrumentMode::InterferometerUv => self.draw_interferometer_view(ui),
            InstrumentMode::Cosmology21Cm => self.draw_cosmology_21cm_view(ui),
            InstrumentMode::RoverTelemetry => self.draw_rover_console(ui),
            InstrumentMode::FrameInspector => self.draw_frame_inspector(ui),
            InstrumentMode::AstrometryClock => self.draw_astrometry_clock_view(ui),
            InstrumentMode::CommsUplink => self.draw_comms_uplink_view(ui),
            InstrumentMode::LiveSky => self.draw_live_view(ui),
            InstrumentMode::PulsarAtlas => self.draw_atlas(ui),
            InstrumentMode::Decoder => self.draw_decoder(ui),
            InstrumentMode::Archive => self.draw_archive(ui),
            }
            self.finish_picture(ui.painter(), glass, bare, picture);
            theme::tube_front(ui.painter(), glass, self.inst.crt_scanlines);
            self.draw_labels(ui.painter(), glass, casing);
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::incidents::Incidents;
    use crate::screens::ArchiveTab;
    use crate::types::{SEARCH_DM_BINS, SEARCH_P_BINS, UV_GRID_SIZE};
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

    /// Waits for the end of chapter `after`, then times the calibration star and prints it on F4.
    fn spend_a_quiet_watch(app: &mut LunarTerminalApp, after: u8) {
        run_until(app, "a quiet watch", 120.0, |a| a.on_quiet_watch() && a.campaign.chapter == after);
        for cmd in ["CALIBRATE TRACKER", "SLEW 53.24 54.57", "BFO 14.2", "DM 26.76", "FOLD 0.7145"] {
            app.execute_command(cmd);
        }
        let locked = |a: &LunarTerminalApp| a.locked_target() == Some(crate::timing::REFERENCE);
        run_until(app, "the calibration star", 90.0, locked);
        app.execute_command("CALIBRATE CLOCK");
        run_until(app, "the calibration star again", 90.0, locked);
        app.execute_command("TIME");
        run_until(app, "one thing done", 40.0, |a| a.progress.watch.done == ["timing"]);
        // One thing is not enough, however long it is left.
        wait(app, 30.0);
        assert_eq!(app.campaign.chapter, after);
        run_until(app, "a lock to print", 90.0, locked);
        let mode = app.inst.mode;
        app.switch_mode(InstrumentMode::PolarizationScope);
        app.execute_command("PRINT");
        app.switch_mode(mode);
        run_until(app, "the next chapter", 40.0, |a| a.campaign.chapter == after + 1);
        assert!(!app.on_quiet_watch());
    }

    #[test]
    fn test_a_quiet_watch_offers_what_is_new_and_survives_a_save() {
        for after in 1..=4 {
            let mut app = night_app(after);
            app.tutorial.active = false;
            app.campaign.chapter_completed[after as usize - 1] = true;
            // This much has been done already, and is not what the watch should suggest first.
            app.progress.planets.push("GJ 1214 b".into());
            wait(&mut app, 0.1);
            assert!(app.on_quiet_watch());
            assert!(app.card.take().is_some_and(|c| c.kicker == "A QUIET WATCH"));
            let goals = app.objectives();
            assert_eq!(goals.len(), 4);
            assert!(goals.iter().all(|(text, done)| !done && !text.contains("planet")), "{goals:?}");
            assert!(!app.hint().is_empty());

            // Finding two of one kind is still one thing, and it counts without being suggested.
            app.progress.planets.push("K2-18 b".into());
            wait(&mut app, 0.1);
            app.progress.planets.push("WASP-39 b".into());
            wait(&mut app, 25.0);
            assert_eq!(app.progress.watch.done, ["planet"]);
            assert_eq!(app.objectives().len(), 5);

            let file = temp_file(&format!("watch-{after}.json"));
            app.save_state_json(file.to_str().unwrap());
            assert_eq!(newest_save(&[file.clone()]).unwrap().1, "A quiet watch");
            let mut back = offline_app();
            back.load_state_json(file.to_str().unwrap());
            fs::remove_file(&file).unwrap();
            assert!(back.on_quiet_watch() && back.campaign.chapter == after);
            assert_eq!(back.progress.watch.done, ["planet"]);

            let ctx = theme::context();
            for page in ["ROSTER", "UPKEEP", "STORES", "AIRLOCK"] {
                back.execute_command(&format!("STATION {page}"));
                draw_frames(&mut back, &ctx, 2);
            }
            run_until(&mut back, "the next chapter", 30.0, |a| a.campaign.chapter == after + 1);
            wait(&mut back, 0.1);
            assert_eq!(back.progress.cards_seen, after + 1);
        }
    }

    #[test]
    fn test_covers_come_off_with_the_story_or_with_a_click() {
        use InstrumentMode::*;
        let mut app = offline_app();
        assert!(app.progress.covers.is_empty(), "covers outside a new game");
        app.new_game();
        app.use_live_data = false;
        app.game_started = true;
        app.tutorial.active = false;
        assert_eq!(app.progress.covers.len(), crate::shell::TABS.len() - 3);
        assert!([VlfRadioArray, CommsUplink, Archive].iter().all(|m| !app.is_covered(*m)));

        // Nothing is locked.
        let ctx = theme::context();
        wait(&mut app, 0.1);
        assert!(app.card.take().is_some_and(|c| c.button == "TAKE THE CHAIR"));
        click_on(&mut app, &ctx, "POLAR");
        assert!(app.inst.mode == PolarizationScope && !app.is_covered(PolarizationScope));
        assert!(app.logs.iter().any(|l| l.contains("COVERS: POLAR")));

        let json = serde_json::to_string(&app.progress).unwrap();
        let back: story::Progress = serde_json::from_str(&json).unwrap();
        assert_eq!(back.covers, app.progress.covers);

        // By chapter 5 the story has taken off the rest.
        for after in 1..=4 {
            app.campaign.chapter_completed[after as usize - 1] = true;
            wait(&mut app, 0.1);
            for x in app.progress.covers.iter() {
                assert!(!crate::covers::wanted(after, true).contains(x));
            }
            app.campaign.chapter = after + 1;
            app.card = None;
            wait(&mut app, 0.1);
            assert!(app.card.is_some());
        }
        assert!(app.progress.covers.is_empty(), "{:?}", app.progress.covers);
    }

    #[test]
    fn test_hints_give_the_answer_only_the_third_time() {
        let ask = |a: &mut LunarTerminalApp| {
            a.execute_command("HINT");
            a.logs.back().unwrap().clone()
        };
        let mut app = night_app(2);
        let said: Vec<String> = (0..4).map(|_| ask(&mut app)).collect();
        assert!(said[0].contains("F7") && !said[0].contains("2.55"), "{said:?}");
        assert!(!said[1].contains("2.55") && said[1] != said[0], "{said:?}");
        assert!(said[2].contains("2.55") && said[3].contains("2.55"), "{said:?}");

        // Another problem starts from the beginning.
        app.campaign.chapter = 4;
        assert!(ask(&mut app).contains("F9"));
        app.inspector.quarantined_count = 1;
        assert!(ask(&mut app).contains("F8"));

        // A watch has its own, for whatever is on the screen.
        let mut app = night_app(1);
        app.campaign.chapter_completed[0] = true;
        wait(&mut app, 0.1);
        app.switch_mode(InstrumentMode::TransitPhotometer);
        let said: Vec<String> = (0..3).map(|_| ask(&mut app)).collect();
        assert!(said[0].contains("F3") && !said[1].contains("MEASURE'") && said[2].contains("'MEASURE'"), "{said:?}");
    }

    #[test]
    fn test_a_save_from_before_the_watches_goes_straight_on() {
        let mut app = night_app(3);
        wait(&mut app, 1.0);
        let mut old: serde_json::Value = serde_json::from_str(&app.state_json().unwrap()).unwrap();
        old["progress"].as_object_mut().unwrap().remove("watch");
        let file = temp_file("before-watches.json");
        fs::write(&file, old.to_string()).unwrap();
        let mut back = offline_app();
        back.load_state_json(file.to_str().unwrap());
        fs::remove_file(&file).unwrap();
        wait(&mut back, 1.0);
        assert!(!back.on_quiet_watch() && back.campaign.chapter == 3);
    }

    fn play_campaign(start: f64) {
        let mut app = offline_app_with(random_anomaly(7));
        app.truth.mission_time_sec = start;
        for cmd in ["LIBCOMP ON", "CALIBRATE TRACKER", "CALIBRATE CLOCK"] {
            app.execute_command(cmd);
        }
        run_until(&mut app, "relay rise", 300.0, relay_up);
        app.execute_command("REPLY ALPHA-09");
        spend_a_quiet_watch(&mut app, 1);

        // Small slider errors on either side must not decide the result.
        app.cosmo.fg_spectral_index = 2.553;
        app.cosmo.fg_gain_scale = 0.996;
        run_until(&mut app, "relay set", 300.0, |a| a.truth.l2_relay_elevation_deg < 0.0);
        app.cosmo.clear_buffer();
        app.update_simulation(0.03);
        assert_eq!(app.campaign.chapter, 2, "trough found with no data");
        assert!(!app.comms.directives[1].received, "an order in the middle of chapter 2");
        spend_a_quiet_watch(&mut app, 2);

        // The radiators may still be in from a meteor shower, and a warm detector hears nothing.
        run_until(&mut app, "a cold detector", 200.0, |a| a.facility.radiators_deployed && a.inst.cryo_temp_k < 6.0);
        find_anomaly_from_instruments(&mut app);
        run_until(&mut app, "relay rise", 300.0, relay_up);
        app.execute_command("DECRYPT");
        app.execute_command("REPLY SIGMA-42");
        spend_a_quiet_watch(&mut app, 3);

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
        spend_a_quiet_watch(&mut app, 4);

        app.aim_at_anomaly();
        run_until(&mut app, "whole message", 240.0, |a| {
            (0..message::PAGE_COUNT).all(|i| a.progress.message.is_received(&a.message_pages, i))
        });
        app.choose_ending(Ending::Answer);
        assert!(app.progress.message.ending.is_none(), "ended before reading the message");
        for i in 0..message::PAGE_COUNT {
            let p = &app.message_pages[i];
            app.progress.message.open_page = i;
            app.progress.message.dials[i] =
                message::Dials { width: p.width, start: p.start, invert: p.inverted };
            assert!(app.progress.message.check(&app.message_pages));
        }
        app.choose_ending(Ending::Listen);
        wait(&mut app, 0.1);
        assert!(app.campaign.campaign_complete);
        assert!(app.progress.medals.iter().any(|m| m == "end"));
        assert_eq!(app.progress.cards_seen, 5);

        println!("campaign: {:.0} s, battery {:.0} Wh", app.truth.mission_time_sec - start, app.facility.battery_wh);
        let report = fs::read_to_string(&app.debrief_path).unwrap();
        fs::remove_file(&app.debrief_path).unwrap();
        assert!(report.contains("5/5 COMPLETED"));
        assert!(report.contains("You left the silence as it was"));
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
        assert!(app.on_quiet_watch() && app.campaign.chapter == 1);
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
        app.execute_command("APU OFF");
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
    fn test_with_the_auxiliary_unit_a_night_needs_no_watching() {
        let mut app = offline_app();
        app.truth.mission_time_sec = noon_and_midnight().1;
        app.execute_command("LIBCOMP ON");
        app.facility.battery_wh = 1300.0;
        let mut lowest = f32::MAX;
        for _ in 0..(40 * 60 * 10) {
            app.update_simulation(0.1);
            lowest = lowest.min(app.facility.battery_wh);
        }
        assert!(lowest > 900.0, "{lowest}");
        assert!(app.inst.high_voltage_enabled && app.inst.cryo_active);
        assert_eq!(log_count(&app, "THE AUXILIARY UNIT HAS STARTED"), 1);
        assert_eq!(log_count(&app, "BATTERY LOW"), 0);
        assert_eq!(app.solar_w(), 0.0);
        assert!(app.progress.apu.water_l > 0.5);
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

    /// Made-up earthquakes over the last day and a little more.
    fn sample_quakes() -> Vec<Quake> {
        let spots = [("Fiji", -17.8, -178.6), ("Hokkaido, Japan", 42.1, 143.2), ("Central Chile", -31.6, -71.4), ("Alaska", 61.3, -150.1), ("Crete, Greece", 35.0, 25.4)];
        (0..30)
            .map(|k| {
                let (place, lat, lon) = spots[k % spots.len()];
                let shake = theme::scatter(k as u32);
                Quake { id: k.to_string(), magnitude: 2.5 + shake.powi(3) * 4.0, place: place.into(), unix_sec: unix_now() - k as f64 * 3000.0 - 600.0, lat, lon, depth_km: 12.0 }
            })
            .collect()
    }

    #[test]
    fn test_live_tabs_draw_with_and_without_data() {
        use crate::observatory::{parse_contacts, tests::DSN_SAMPLE, MoonNow, SkyTab};
        let (small, large) = (Vec2::new(1280.0, 760.0), Vec2::new(2560.0, 1440.0));
        for (with_data, size) in [(false, small), (true, small), (false, large), (true, large)] {
            let mut app = offline_app();
            app.switch_mode(InstrumentMode::LiveSky);
            if with_data {
                let mut d = app.observatory.data.lock().unwrap();
                d.contacts = parse_contacts(DSN_SAMPLE).unwrap();
                d.moon = Some(MoonNow::sample());
                d.quakes = sample_quakes();
            }
            let ctx = theme::context();
            for (n, (tab, name)) in SkyTab::ALL.into_iter().enumerate() {
                app.live_view.tab = tab;
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    time: Some(n as f64 / 60.0 + 1.0),
                    ..Default::default()
                };
                let out = ctx.run(input, |ctx| app.draw_frame(ctx));
                assert!(ctx.tessellate(out.shapes, 1.0).len() > 5, "{name}");
            }
        }
    }

    #[test]
    fn test_an_answer_is_drawn_sent_and_comes_back() {
        let mut app = offline_app();
        app.campaign.chapter = 5;
        app.campaign.chapter_completed = [true; 4];
        app.progress.message.read = [true; message::PAGE_COUNT];
        app.switch_mode(InstrumentMode::Decoder);
        app.progress.message.composing = true;
        app.card = None;

        // Draw with the mouse, through the real screen.
        let ctx = theme::context();
        let frame = |app: &mut LunarTerminalApp, events: Vec<egui::Event>| {
            app.card = None;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 760.0))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.draw_frame(ctx));
        };
        let lit = |app: &LunarTerminalApp| app.progress.message.reply.iter().filter(|b| **b).count();
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(&mut app, vec![]);
        let from = Pos2::new(600.0, 360.0);
        let to = Pos2::new(640.0, 360.0);
        frame(&mut app, vec![egui::Event::PointerMoved(from)]);
        frame(&mut app, vec![button(from, true)]);
        for n in 0..=10 {
            frame(&mut app, vec![egui::Event::PointerMoved(from.lerp(to, n as f32 / 10.0))]);
        }
        frame(&mut app, vec![button(to, false)]);
        assert!(lit(&app) > message::REPLY_W, "the pen drew nothing");
        let sent = app.progress.message.reply.clone();

        app.choose_ending(Ending::Answer);
        app.card = None;
        wait(&mut app, message::ECHO_AFTER_SEC as f32 - 5.0);
        assert!(!app.progress.message.echo_heard);
        wait(&mut app, 10.0);
        assert!(app.progress.message.echo_heard);
        assert_eq!(app.progress.message.reply, sent);

        // The picture survives saving, and an older save without one still loads.
        let json = serde_json::to_string(&app.progress).unwrap();
        let back: story::Progress = serde_json::from_str(&json).unwrap();
        assert_eq!(back.message.reply, sent);
        let old: story::Progress = serde_json::from_str("{}").unwrap();
        assert_eq!(old.message.reply.len(), message::REPLY_W * message::REPLY_H);
    }

    #[test]
    fn test_autosave_new_game_and_continue() {
        let dir = temp_file("saves");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(AUTOSAVE);
        let mut app = offline_app_with(random_anomaly(4));
        app.autosave_path = Some(path.clone());
        app.game_started = false;
        wait(&mut app, 70.0);
        assert!(!path.exists(), "saved before the game began");

        app.game_started = true;
        app.progress.pulsars.push("B1919+21".into());
        app.campaign.chapter = 3;
        run_until(&mut app, "autosave", 70.0, |_| path.exists());
        let (found, note) = newest_save(&[path.clone()]).unwrap();
        assert!(note.contains(story::chapter_name(3)));

        let mut next = offline_app();
        next.load_state_json(&found);
        assert_eq!(next.progress.pulsars, ["B1919+21"]);
        assert_eq!(next.truth.anomaly, random_anomaly(4));

        // A new game starts clean and keeps the old one.
        app.new_game();
        assert!(app.progress.pulsars.is_empty());
        assert_eq!(app.campaign.chapter, 1);
        assert!(!path.exists());
        app.game_started = true;
        app.autosave();
        let (_, note) = newest_save(&[path.clone()]).unwrap();
        assert!(note.contains(story::chapter_name(1)));
        next.load_state_json(dir.join(PREVIOUS).to_str().unwrap());
        assert_eq!(next.progress.pulsars, ["B1919+21"]);

        // A damaged autosave doesn't hide the other save.
        fs::write(&path, "{").unwrap();
        let (found, _) = newest_save(&[path, dir.join(PREVIOUS)]).unwrap();
        assert!(found.ends_with(PREVIOUS));
        fs::remove_dir_all(dir).unwrap();
    }

    /// Draws the app and clicks the first text that matches, as a player would.
    fn click_on(app: &mut LunarTerminalApp, ctx: &egui::Context, label: &str) {
        click_by(app, ctx, label, |r| r.center());
    }

    /// Clicks at a place worked out from where `label` is written.
    fn click_by(app: &mut LunarTerminalApp, ctx: &egui::Context, label: &str, place: fn(Rect) -> Pos2) {
        fn texts(shape: &egui::Shape, out: &mut Vec<(String, Rect)>) {
            match shape {
                egui::Shape::Text(t) => {
                    out.push((t.galley.text().to_string(), t.visual_bounding_rect()))
                }
                egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
                _ => {}
            }
        }
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 760.0))),
                events,
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| app.draw_frame(ctx));
            let mut found = Vec::new();
            out.shapes.iter().for_each(|s| texts(&s.shape, &mut found));
            found
        };
        frame(vec![]);
        let found = frame(vec![]);
        let written = found
            .iter()
            .find(|(t, _)| t.split_whitespace().collect::<Vec<_>>().join(" ") == label)
            .unwrap_or_else(|| panic!("no '{label}' on screen"))
            .1;
        let pos = place(written);
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![egui::Event::PointerMoved(pos)]);
        frame(vec![press(true)]);
        frame(vec![press(false)]);
        frame(vec![]);
    }

    #[test]
    fn test_a_player_can_click_through_the_start_and_the_ending() {
        let mut app = offline_app();
        let ctx = theme::context();
        app.on_title = true;
        app.game_started = false;
        click_on(&mut app, &ctx, "NEW GAME");
        assert!(app.game_started && !app.on_title);
        assert!(!app.tube.is_warm(), "a new game starts with a cold tube");
        app.use_live_data = false;
        app.debrief_path = temp_file("click-debrief.txt");
        click_on(&mut app, &ctx, "TAKE THE CHAIR");
        assert!(app.card.is_none());
        click_on(&mut app, &ctx, "ROVER");
        assert!(app.inst.mode == InstrumentMode::RoverTelemetry);
        click_on(&mut app, &ctx, "MENU");
        assert!(app.on_title);
        click_on(&mut app, &ctx, "NEW GAME");
        assert!(app.on_title, "a running game was dropped without asking");
        app.hand_save = Some("Chapter 2".into());
        click_on(&mut app, &ctx, "LOAD");
        assert!(app.on_title && app.confirm_load, "a saved game was loaded without asking");
        click_on(&mut app, &ctx, "NO, KEEP THIS ONE");
        assert!(app.on_title && !app.confirm_load);
        click_on(&mut app, &ctx, "RESUME");
        assert!(!app.on_title);

        app.campaign.chapter = 5;
        app.campaign.chapter_completed = [true; 4];
        app.progress.cards_seen = 5;
        app.progress.message.read = [true; message::PAGE_COUNT];
        app.progress.message.received = [9999.0; message::PAGE_COUNT];
        app.tutorial.active = false;
        click_on(&mut app, &ctx, "DECODER");
        click_on(&mut app, &ctx, "ANSWER THEM");
        assert!(app.progress.message.composing && app.progress.message.ending.is_none());
        click_on(&mut app, &ctx, "SEND IT");
        assert!(app.progress.message.ending.is_none(), "sent an empty page");
        app.progress.message.reply[100] = true;
        click_on(&mut app, &ctx, "SEND IT");
        assert_eq!(app.progress.message.ending, Some(Ending::Answer));
        click_on(&mut app, &ctx, "KEEP OBSERVING");
        assert!(app.card.is_none());
    }

    #[test]
    fn test_listening_works_only_while_it_is_hushed() {
        let mut app = offline_app();
        app.progress.played_sec = 100.0;
        app.execute_command("LISTEN");
        assert!(!app.progress.felt_the_hush);
        app.progress.played_sec = 540.0 - 12.5;
        app.execute_command("LISTEN");
        assert!(app.progress.felt_the_hush);
        wait(&mut app, 0.1);
        assert!(app.progress.entries.iter().any(|e| e == "hand"));
        let least = (0..5400).map(|s| story::hush(s as f64 / 10.0)).fold(1.0, f32::min);
        assert!((0.29..0.35).contains(&least));
    }

    #[test]
    fn test_the_rover_finds_what_it_drives_over() {
        let mut app = offline_app();
        for (n, f) in finds::FINDS.iter().enumerate() {
            app.execute_command(&format!("ROVER GOTO {} {}", f.at_m[0], f.at_m[1]));
            run_until(&mut app, f.name, 90.0, |a| a.progress.finds.len() == n + 1);
            assert!(app.card.take().is_some_and(|c| c.title == f.name));
        }
        wait(&mut app, 1.0);
        assert!(app.card.is_none(), "found the same thing twice");
        assert!(app.progress.medals.iter().any(|m| m == "finds"));
    }

    #[test]
    fn test_drawing_leaves_the_tuning_alone() {
        let mut app = offline_app();
        app.execute_command("SURVEY B0525+21");
        app.inst.dedispersion_dm = 50.934;
        app.fold.fold_period_sec = 3.74552;
        let ctx = theme::context();
        for n in 0..40 {
            app.card = None;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 760.0))),
                time: Some(1.0 + n as f64 / 30.0),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.draw_frame(ctx));
        }
        assert_eq!(app.inst.target_ra, 82.20);
        assert_eq!(app.inst.dedispersion_dm, 50.934);
        assert_eq!(app.fold.fold_period_sec, 3.74552);
        assert!(app.fold.elapsed_sec > 1.0, "fold restarted by drawing");
    }

    #[test]
    fn test_every_atlas_pulsar_can_be_found() {
        for p in pulsars::ATLAS {
            let mut app = offline_app();
            app.truth.mission_time_sec = noon_and_midnight().1;
            app.execute_command(&format!("SURVEY {}", p.name));
            run_until(&mut app, p.name, 60.0, |a| a.inst.angular_separation(p.ra_deg, p.dec_deg) < 2.5);
            wait(&mut app, 2.0);
            app.execute_command("AUTOLOCK");
            run_until(&mut app, p.name, 90.0, |a| !a.progress.pulsars.is_empty());
            assert_eq!(app.progress.pulsars, [p.name]);
            assert!(knows(&app, &format!("{} | {:.4} s | {:.4} s | SPOT ON", p.name, p.period_sec, p.period_sec)));
            // Pointing elsewhere puts the receiver back to normal.
            app.execute_command("SLEW 180 -60");
            app.update_simulation(0.03);
            assert_eq!(app.truth.sources.len(), 3);
        }
    }

    fn draw_frames(app: &mut LunarTerminalApp, ctx: &egui::Context, frames: usize) {
        for _ in 0..frames {
            app.card = None;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 760.0))),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.draw_frame(ctx));
        }
    }

    /// An app in the middle of a quiet night, past the guided chapter.
    fn night_app(chapter: u8) -> LunarTerminalApp {
        let mut app = offline_app();
        app.truth.mission_time_sec = noon_and_midnight().1;
        app.campaign.chapter = chapter;
        for done in app.campaign.chapter_completed.iter_mut().take(chapter as usize - 1) {
            *done = true;
        }
        app.progress.cards_seen = chapter;
        app
    }

    /// Whether a line of WHAT I KNOW has this in it.
    fn knows(app: &LunarTerminalApp, text: &str) -> bool {
        crate::known::tests::all_of_it(app).iter().any(|l| l.contains(text))
    }

    fn has_medal(app: &LunarTerminalApp, id: &str) -> bool {
        app.progress.medals.iter().any(|m| m == id)
    }

    fn has_entry(app: &LunarTerminalApp, id: &str) -> bool {
        app.progress.entries.iter().any(|e| e == id)
    }

    /// Draws one frame of a window of this size, with these things done to it.
    fn draw_window(app: &mut LunarTerminalApp, ctx: &egui::Context, size: Vec2, events: Vec<egui::Event>) {
        app.card = None;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), events, ..Default::default() };
        let _ = ctx.run(input, |ctx| app.draw_frame(ctx));
    }

    #[test]
    fn test_commands_can_be_typed_in_small_and_wide_windows() {
        for size in [Vec2::new(1280.0, 760.0), Vec2::new(1680.0, 960.0), Vec2::new(2560.0, 1440.0)] {
            let mut app = night_app(2);
            let ctx = theme::context();
            app.inst.gain_db = 18.0;
            app.focus_cmd = true;
            for _ in 0..3 {
                draw_window(&mut app, &ctx, size, vec![]);
            }
            draw_window(&mut app, &ctx, size, vec![egui::Event::Text("GAIN 25".into())]);
            assert_eq!(app.cmd_input, "GAIN 25", "{size:?}");
            let enter = egui::Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
            draw_window(&mut app, &ctx, size, vec![enter]);
            assert!(app.cmd_input.is_empty() && app.inst.gain_db == 25.0, "{size:?}");
        }
    }

    #[test]
    fn test_the_side_columns_match_and_leave_room_for_the_instrument() {
        let mut app = night_app(2);
        let ctx = theme::context();
        let widths = |ctx: &egui::Context| {
            let side = |id: &str| egui::containers::panel::PanelState::load(ctx, egui::Id::new(id)).unwrap().rect.width();
            (side("control_deck"), side("console_side"))
        };
        let size = Vec2::new(2560.0, 1440.0);
        for _ in 0..3 {
            draw_window(&mut app, &ctx, size, vec![]);
        }
        assert_eq!(widths(&ctx), (480.0, 480.0));

        // Dragging the terminal's edge a long way in widens both, and stops in time
        let button = |x: f32, pressed| egui::Event::PointerButton { pos: Pos2::new(x, 700.0), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let to = |x: f32| egui::Event::PointerMoved(Pos2::new(x, 700.0));
        for events in [vec![to(2080.0)], vec![button(2080.0, true)], vec![to(1900.0)], vec![to(1000.0)], vec![button(1000.0, false)], vec![], vec![]] {
            draw_window(&mut app, &ctx, size, events);
        }
        let (left, right) = widths(&ctx);
        assert_eq!(left, right);
        assert!(right > 600.0 && size.x - left - right >= 980.0, "{left} {right}");

        // The same station in a window just wide enough, and then in a small one
        for _ in 0..3 {
            draw_window(&mut app, &ctx, Vec2::new(1680.0, 960.0), vec![]);
        }
        let (left, right) = widths(&ctx);
        assert!(left == right && 1680.0 - left - right >= 980.0, "{left} {right}");
        draw_window(&mut app, &ctx, Vec2::new(1280.0, 760.0), vec![]);
        assert_eq!(app.side_w, crate::deck::DECK_W);
    }

    #[test]
    fn test_a_burst_is_caught_measured_and_recorded() {
        use crate::bursts::{BURSTS, CATCH_SEC};
        let mut app = night_app(1);
        app.progress.bursts.next_at = 1.0;
        wait(&mut app, 3.0);
        assert!(app.progress.bursts.live.is_none(), "a burst during the guided chapter");

        let mut app = night_app(2);
        let soon = |a: &mut LunarTerminalApp| a.progress.bursts.next_at = a.progress.played_sec + 0.5;
        wait(&mut app, 1.0);
        // A channel well away from anything in the catalogue
        let loudest = |a: &LunarTerminalApp| a.waterfall_history.iter().map(|row| row[107]).fold(f32::MIN, f32::max);
        let quiet = loudest(&app);
        soon(&mut app);
        run_until(&mut app, "a burst", 5.0, |a| a.progress.bursts.live.is_some());
        wait(&mut app, 0.5);
        let loud = loudest(&app);
        assert!(loud > quiet + 8.0, "nothing to see on the waterfall: {quiet} then {loud}");

        app.execute_command("CAPTURE");
        assert!(app.inst.mode == InstrumentMode::VlfRadioArray);
        let index = app.progress.bursts.held.as_ref().expect("nothing was frozen").index;
        let ctx = theme::context();
        draw_frames(&mut app, &ctx, 3);
        let guess = |a: &mut LunarTerminalApp, dm: f32| {
            a.progress.bursts.held.as_mut().unwrap().guess_dm = dm;
            a.record_burst();
        };
        guess(&mut app, BURSTS[index].dm * 1.2);
        assert!(app.progress.bursts.caught.is_empty() && app.progress.bursts.held.is_some());
        guess(&mut app, BURSTS[index].dm * 1.02);
        assert_eq!(app.progress.bursts.caught, [BURSTS[index].name]);
        assert!(knows(&app, &format!("{} | {:.0} | {:.0} | 2.0% OUT", BURSTS[index].name, BURSTS[index].dm * 1.02, BURSTS[index].dm)), "{:?}", crate::known::tests::all_of_it(&app));
        assert!(app.card.take().is_some_and(|c| c.title == BURSTS[index].name));
        wait(&mut app, 0.1);
        assert!(has_medal(&app, "catch") && has_entry(&app, "scruff"));
        draw_frames(&mut app, &ctx, 2);

        // A deaf array hears nothing, and a burst left alone is lost.
        app.inst.high_voltage_enabled = false;
        soon(&mut app);
        wait(&mut app, 2.0);
        assert!(app.progress.bursts.live.is_none());
        app.inst.high_voltage_enabled = true;
        soon(&mut app);
        run_until(&mut app, "another burst", 5.0, |a| a.progress.bursts.live.is_some());
        let second = app.progress.bursts.live.as_ref().unwrap().index;
        assert_ne!(second, index, "the same burst again while others are unrecorded");
        wait(&mut app, CATCH_SEC + 0.5);
        app.execute_command("CAPTURE");
        assert!(app.progress.bursts.held.is_none());

        // What was recorded survives a save.
        let json = serde_json::to_string(&app.progress).unwrap();
        let back: story::Progress = serde_json::from_str(&json).unwrap();
        assert_eq!(back.bursts.caught, [BURSTS[index].name]);
    }

    #[test]
    fn test_a_pulsar_is_timed_over_six_sessions() {
        use crate::timing::{POINTS, REFERENCE};
        let mut app = night_app(2);
        app.execute_command("TIME");
        assert!(app.progress.timing.session.is_none());

        let name = "B0525+21";
        let locked = |a: &LunarTerminalApp| a.locked_target() == Some(name);
        app.execute_command(&format!("SURVEY {name}"));
        run_until(&mut app, "arrival", 60.0, |a| a.inst.angular_separation(82.20, 22.00) < 2.5);
        wait(&mut app, 2.0);
        app.execute_command("AUTOLOCK");
        run_until(&mut app, "lock", 90.0, locked);
        run_until(&mut app, "clock drift", 60.0, |a| a.inst.rb_clock_drift_us > crate::timing::MAX_DRIFT_US);
        run_until(&mut app, "lock", 90.0, locked);
        app.execute_command("TIME");
        assert!(app.progress.timing.session.is_none(), "timed against a clock that had drifted");
        app.execute_command("CALIBRATE CLOCK");

        let ctx = theme::context();
        for k in 1..=POINTS {
            run_until(&mut app, "lock", 90.0, locked);
            app.execute_command("TIME");
            assert!(app.progress.timing.session.is_some());
            run_until(&mut app, "a timing point", 40.0, |a| a.progress.timing.count(name) == k);
        }
        assert!(app.card.take().is_some_and(|c| c.title == "It jumped"));
        wait(&mut app, 0.1);
        assert!(has_medal(&app, "timer") && !has_medal(&app, "line"));
        app.switch_mode(InstrumentMode::PulsarAtlas);
        draw_frames(&mut app, &ctx, 3);

        // The calibration star can be timed without the atlas.
        app.execute_command("SLEW 53.24 54.57");
        app.execute_command("BFO 14.2");
        app.execute_command("DM 26.76");
        app.execute_command("FOLD 0.7145");
        run_until(&mut app, "the calibration star", 90.0, |a| a.locked_target() == Some(REFERENCE));
        app.execute_command("TIME");
        run_until(&mut app, "its first point", 40.0, |a| a.progress.timing.count(REFERENCE) == 1);
    }

    #[test]
    fn test_a_proton_storm_wears_raised_masts_and_spares_stowed_ones() {
        use crate::weather::{Phase, RAGE_SEC, TRIP_BELOW, WARN_SEC};
        let (noon, _) = noon_and_midnight();
        let soon = |a: &mut LunarTerminalApp| a.progress.storm.next_at = a.progress.played_sec + 0.5;
        let warned = |a: &LunarTerminalApp| a.progress.storm.phase == Phase::Warning;
        let mut app = night_app(2);
        app.truth.mission_time_sec = noon;

        // Staying up
        soon(&mut app);
        run_until(&mut app, "a warning", 5.0, warned);
        let before = app.inst.array_node_health;
        wait(&mut app, WARN_SEC + RAGE_SEC + 1.0);
        assert_eq!(app.progress.storm.phase, Phase::Clear);
        for n in 0..5 {
            let now = app.inst.array_node_health[n];
            assert!(now < before[n] - 10.0, "node {n} was not worn: {} to {now}", before[n]);
            assert_eq!(app.inst.array_nodes_online[n], now >= TRIP_BELOW, "node {n} at {now}");
        }
        assert!(app.logs.iter().any(|l| l.contains("MASTS STILL WORKING")));
        wait(&mut app, 0.1);
        assert!(has_entry(&app, "protons"));

        // Folding them away
        app.progress.storm.ridden = false;
        soon(&mut app);
        run_until(&mut app, "a second warning", 5.0, warned);
        app.execute_command("MASTS STOW");
        assert!(!app.inst.high_voltage_enabled);
        let before = app.inst.array_node_health;
        wait(&mut app, WARN_SEC + 2.0);
        app.inst.high_voltage_enabled = true;
        wait(&mut app, 1.0);
        assert!(!app.inst.high_voltage_enabled, "listened through stowed masts");
        let ctx = theme::context();
        draw_frames(&mut app, &ctx, 2);
        wait(&mut app, RAGE_SEC);
        assert_eq!(app.inst.array_node_health, before);
        assert!(!app.progress.storm.stowed && app.inst.high_voltage_enabled, "masts stayed down after the storm");
        assert!(!app.progress.storm.ridden);

        // The Moon is a shield at night, and nothing happens while Node 2 is the story.
        let mut app = night_app(2);
        soon(&mut app);
        wait(&mut app, 3.0);
        assert_eq!(app.progress.storm.phase, Phase::Clear);
        assert!(app.logs.iter().any(|l| l.contains("THE MOON IS IN THE WAY")));
        let mut app = night_app(4);
        app.truth.mission_time_sec = noon;
        soon(&mut app);
        wait(&mut app, 3.0);
        assert_eq!(app.progress.storm.phase, Phase::Clear);
    }

    /// By day, with a flare about to go off and the storm behind it. Waits for the flare.
    fn flare_app(id: &str) -> LunarTerminalApp {
        let mut app = quiet_app(id);
        app.truth.mission_time_sec = noon_and_midnight().0;
        app.progress.storm.next_at = app.progress.played_sec + 301.0;
        run_until(&mut app, "a flare", 250.0, |a| a.progress.shock.is_on_its_way());
        app
    }

    /// Nearly everything measured, some of it before the page was begun.
    fn knowing_app() -> LunarTerminalApp {
        let mut app = quiet_app("known");
        let p = &mut app.progress;
        for (n, s) in pulsars::ATLAS.iter().enumerate() {
            p.pulsars.push(s.name.into());
            if n > 1 {
                p.known.note(format!("beat {}", s.name), s.period_sec * (1.0 + n as f32 * 1e-4));
            }
        }
        for s in crate::transit::STARS {
            p.planets.push(s.planet.into());
            p.known.note(format!("width {}", s.planet), s.planet_radius_earths * 1.013);
        }
        p.shields.measured.push("GJ 1214 b".into());
        p.known.note("field GJ 1214 b", 2.1);
        p.shields.silent.push("HD 209458 b".into());
        p.looks.warm.push("GJ 1214 b".into());
        p.known.note("heat GJ 1214 b", 285.0);
        p.looks.cool.push("K2-18 b".into());
        p.looks.shapes.push("B1237+25".into());
        p.timing.points.insert("B1919+21".into(), vec![0.0; 6]);
        for b in crate::bursts::BURSTS.iter().take(4) {
            p.bursts.caught.push(b.name.into());
            p.known.note(format!("gas {}", b.name), b.dm * 1.02);
        }
        p.core.found = true;
        p.soundings.stones.push([5, 0]);
        p.known.note("stone 5,0", 2.2);
        p.stranger.land = true;
        p.known.note("earth land", 24.86);
        app
    }

    #[test]
    fn test_what_was_measured_is_kept_with_the_players_own_number() {
        let mut app = night_app(3);
        let ctx = theme::context();
        assert_eq!(crate::known::tests::all_of_it(&app).len(), 1);
        assert!(knows(&app, "A DIP IN THE HISS"));
        app.execute_command("KNOWN");
        assert!(app.archive_tab == ArchiveTab::Known);
        draw_frames(&mut app, &ctx, 2);

        let star = app.progress.hunt.target();
        wait(&mut app, 35.0);
        app.progress.hunt.guess_depth = star.depth() * 1.04;
        app.execute_command("MEASURE");
        let mine = star.planet_radius_for(star.depth() * 1.04);
        let line = format!("{} | {mine:.2} EARTHS | {:.2} EARTHS | 2.0% OUT", star.planet, star.planet_radius_earths);
        assert!(knows(&app, &line), "{:?}", crate::known::tests::all_of_it(&app));
        // It is still there after a save.
        let kept = serde_json::to_string(&app.progress).unwrap();
        app.progress = serde_json::from_str(&kept).unwrap();
        assert!(knows(&app, &line));

        // What was found before there was a page is on it, without a number.
        let app = knowing_app();
        assert!(knows(&app, "THE CORE | NOT KEPT | 330 km | "));
    }

    #[test]
    fn test_a_measured_shock_says_when_the_storm_comes() {
        use crate::weather::{Phase, RAGE_SEC, WARN_SEC};
        let raging = |a: &LunarTerminalApp| a.progress.storm.phase == Phase::Raging;
        let mut app = flare_app("shock");
        let (speed, hours) = app.progress.shock.truth().unwrap();
        let flare_at = app.progress.played_sec;
        app.execute_command("SHOCK");
        assert!(app.shows_shock());
        let ctx = theme::context();
        wait(&mut app, 20.0);
        draw_frames(&mut app, &ctx, 2);

        // A slip in the sum is pointed out. A wrong curve isn't: the storm does that.
        app.execute_command("MASTS TIMER");
        app.execute_command(&format!("SHOCK SPEED {speed}"));
        app.execute_command(&format!("SHOCK {}", hours * 2.0));
        assert!(app.logs.back().unwrap().contains("TAKES LESS"));
        assert!(app.progress.shock.banner(app.progress.played_sec).is_none());
        app.execute_command(&format!("SHOCK {hours:.1}"));
        assert!(app.progress.shock.banner(app.progress.played_sec).is_some());
        app.execute_command("MASTS TIMER");
        draw_frames(&mut app, &ctx, 2);

        // It survives a save, and the masts fold by themselves in time.
        let kept = serde_json::to_string(&app.progress).unwrap();
        app.progress = serde_json::from_str(&kept).unwrap();
        let before = app.inst.array_node_health;
        run_until(&mut app, "the storm", 320.0, raging);
        let took = (app.progress.played_sec - flare_at) / crate::shock::HOUR_SEC;
        assert!((took - hours as f64).abs() < 0.3, "{took} hours, not {hours}");
        assert!(app.progress.storm.stowed, "the timer didn't fold them");
        wait(&mut app, 0.2);
        assert_eq!(app.progress.shock.called, 1);
        assert!(app.card.take().is_some_and(|c| c.title == "When you said"));
        wait(&mut app, RAGE_SEC + 1.0);
        assert_eq!(app.inst.array_node_health, before);
        assert!(!app.progress.storm.stowed);
        assert!(knows(&app, &format!("YOUR CLOSEST | {hours:.1} h | {hours:.1} h, IT TOOK | ")));
        assert!(has_medal(&app, "shock") && has_entry(&app, "shock") && has_line(&app, "Heard a storm leave the Sun"));

        // A wrong curve with a right sum isn't refused, and doesn't count. Nothing can be said after the alarm.
        let mut app = flare_app("shock");
        let (speed, hours) = app.progress.shock.truth().unwrap();
        app.execute_command(&format!("SHOCK SPEED {}", speed * 0.8));
        app.execute_command(&format!("SHOCK {:.1}", hours / 0.8));
        run_until(&mut app, "the alarm", 320.0, |a| a.progress.storm.phase == Phase::Warning);
        app.execute_command(&format!("SHOCK SPEED {speed}"));
        app.execute_command(&format!("SHOCK {hours:.1}"));
        assert!(app.logs.back().unwrap().contains("TOO LATE"));
        run_until(&mut app, "the storm", WARN_SEC + 2.0, raging);
        wait(&mut app, 0.2);
        assert_eq!(app.progress.shock.called, 0);
        assert!(app.logs.iter().any(|l| l.contains("FASTER THAN YOUR CURVE")));
    }

    #[test]
    fn test_a_shock_that_misses_leaves_the_masts_up() {
        let mut app = flare_app("shock");
        let (speed, hours) = app.progress.shock.truth().unwrap();
        app.execute_command(&format!("SHOCK SPEED {speed}"));
        app.execute_command(&format!("SHOCK {hours:.1}"));
        app.execute_command("MASTS TIMER");
        app.truth.mission_time_sec = noon_and_midnight().1;
        run_until(&mut app, "it to go by", 330.0, |a| !a.progress.shock.is_on_its_way());
        assert!(!app.progress.storm.stowed && app.inst.high_voltage_enabled);
        assert_eq!(app.progress.shock.called, 0);
        // None at night, and none before the end of chapter 2.
        for (chapter, time) in [(5, noon_and_midnight().1), (2, noon_and_midnight().0)] {
            let mut app = night_app(chapter);
            app.truth.mission_time_sec = time;
            app.progress.storm.next_at = app.progress.played_sec + 301.0;
            wait(&mut app, 240.0);
            assert!(!app.progress.shock.is_on_its_way(), "one in chapter {chapter}");
        }
    }

    #[test]
    fn test_the_earth_shows_over_the_rim_from_chapter_four() {
        let station_db = |a: &LunarTerminalApp| {
            crate::weather::BROADCAST_MHZ
                .iter()
                .map(|mhz| a.latest_spectrum_db[(mhz / BAND_MHZ * (FFT_SIZE / 2) as f32).round() as usize])
                .fold(f32::MIN, f32::max)
        };
        let mut app = night_app(3);
        app.progress.played_sec = 365.0;
        wait(&mut app, 3.0);
        assert!(!app.progress.rim_seen && app.earth_leak() == 0.0);
        let quiet = station_db(&app);

        let mut app = night_app(4);
        app.progress.played_sec = 365.0;
        wait(&mut app, 3.0);
        assert!(app.progress.rim_seen && app.earth_leak() > 0.9);
        assert!(station_db(&app) > quiet + 8.0, "no broadcast lines: {quiet} then {}", station_db(&app));
        assert!(has_entry(&app, "rim"));
        let ctx = theme::context();
        draw_frames(&mut app, &ctx, 2);
        wait(&mut app, 40.0);
        assert!(app.logs.iter().any(|l| l.contains("BELOW THE RIM")));
    }

    #[test]
    fn test_a_second_letter_comes_after_the_answer() {
        let mut app = offline_app_with(random_anomaly(3));
        app.truth.mission_time_sec = noon_and_midnight().1;
        app.campaign.chapter = 5;
        app.campaign.chapter_completed = [true; 4];
        app.progress.cards_seen = 5;
        app.anomaly.stage = 2;
        app.progress.message.read = [true; message::PAGE_COUNT];
        app.progress.message.received = [9999.0; message::PAGE_COUNT];
        app.progress.message.reply[100] = true;
        app.choose_ending(Ending::Answer);
        wait(&mut app, message::ECHO_AFTER_SEC as f32 + 2.0);
        assert!(app.progress.message.echo_heard && !app.progress.message.second.announced);
        app.progress.played_sec += message::SECOND_AFTER_SEC;
        wait(&mut app, 0.1);
        assert!(app.card.take().is_some_and(|c| c.title == "It has more to say"));
        assert_eq!(app.progress.message.open_page, message::TAB_SECOND);
        assert!(app.hint().contains("SECOND LETTER"));

        let ctx = theme::context();
        draw_frames(&mut app, &ctx, 2);
        let total = app.duet.stream.len();
        app.aim_at_anomaly();
        run_until(&mut app, "the second letter", 240.0, |a| a.progress.message.second.received as usize >= total);
        assert!(app.hint().contains(&format!("WIDTH {}", app.duet.width)));

        // Folded on the real screen, one voice at a time.
        let dials = message::Dials { width: app.duet.width, start: app.duet.start, invert: false };
        app.progress.message.second.dials = dials;
        draw_frames(&mut app, &ctx, 2);
        assert_eq!(app.progress.message.second.seen, [false; 2], "read with both voices talking");
        app.progress.message.second.voice = 2;
        draw_frames(&mut app, &ctx, 2);
        assert_eq!(app.progress.message.second.seen, [false, true]);
        app.progress.message.second.voice = 1;
        draw_frames(&mut app, &ctx, 2);
        assert!(app.progress.message.second.read);
        wait(&mut app, 0.1);
        assert!(has_medal(&app, "voices") && has_entry(&app, "page4"));

        let json = serde_json::to_string(&app.progress).unwrap();
        let back: story::Progress = serde_json::from_str(&json).unwrap();
        assert!(back.message.second.read && back.message.second.dials.width == app.duet.width);
    }

    #[test]
    fn test_the_old_tape_can_be_folded_before_the_message_arrives() {
        let mut app = night_app(2);
        let ctx = theme::context();
        app.switch_mode(InstrumentMode::Decoder);
        draw_frames(&mut app, &ctx, 2);
        app.execute_command("ROVER GOTO 330 430");
        run_until(&mut app, "the tape", 60.0, |a| a.progress.finds.iter().any(|f| f == "tape"));
        wait(&mut app, 0.1);
        assert!(has_entry(&app, "roster"));
        draw_frames(&mut app, &ctx, 2);
        assert!(!app.progress.message.tape_solved);
        app.progress.message.tape_width = app.message_pages[0].width;
        draw_frames(&mut app, &ctx, 2);
        assert!(app.progress.message.tape_solved);
        assert!(!app.progress.message.read[0], "the tape stood in for the real page");
        wait(&mut app, 0.1);
        assert!(has_medal(&app, "tape") && has_entry(&app, "desk"));

        // Later it is one tab among the pages.
        app.campaign.chapter = 5;
        app.progress.cards_seen = 5;
        app.progress.message.open_page = message::TAB_TAPE;
        draw_frames(&mut app, &ctx, 2);
        assert_eq!(app.progress.message.open_page, message::TAB_TAPE);
    }

    #[test]
    fn test_tonights_list_is_ticked_off_by_observing() {
        use crate::nightly::{tasks, Task};
        let mut app = night_app(5);
        app.progress.message.ending = Some(Ending::Listen);
        app.campaign.campaign_complete = true;
        app.day_override = Some(20_000);
        let [Task::Pulsar(p), Task::Star(star), Task::Quake] = tasks(20_000) else { panic!("not the list expected") };
        wait(&mut app, 0.1);
        assert_eq!(app.progress.nightly.done, [false; 3]);
        assert!(app.hint().contains(p.name));
        assert!(app.objectives().iter().any(|(text, done)| text.contains(p.name) && !done));

        app.execute_command(&format!("SURVEY {}", p.name));
        run_until(&mut app, "arrival", 60.0, |a| a.inst.angular_separation(p.ra_deg, p.dec_deg) < 2.5);
        wait(&mut app, 2.0);
        app.execute_command("AUTOLOCK");
        run_until(&mut app, "tonight's pulsar", 120.0, |a| a.progress.nightly.done[0]);
        app.progress.hunt.choose(star);
        run_until(&mut app, "tonight's star", 60.0, |a| a.progress.nightly.done[1]);
        app.execute_command("EPICENTER 49 49");
        assert!(!app.progress.nightly.done[2]);
        let q = app.truth.active_quake.clone();
        app.execute_command(&format!("EPICENTER {} {}", q.epicenter_x_km, q.epicenter_y_km));
        assert!(knows(&app, "YOUR CLOSEST | 0.0 km OUT"));
        assert_eq!(app.progress.nightly.done, [true; 3]);
        assert_eq!((app.progress.nightly.nights, app.progress.nightly.streak), (1, 1));
        wait(&mut app, 0.1);
        assert!(has_medal(&app, "list") && !has_medal(&app, "run"));
        app.execute_command("TONIGHT");
        let ctx = theme::context();
        draw_frames(&mut app, &ctx, 2);

        // The next day there is a new list, and this one asks for a quasar.
        app.day_override = Some(20_001);
        wait(&mut app, 0.1);
        assert_eq!(app.progress.nightly.done, [false; 3]);
        let Task::Tracker(want) = tasks(20_001)[2] else { panic!("not the list expected") };
        let quasar = app.truth.quasars.iter().find(|q| q.catalog_id.contains(want)).unwrap().clone();
        app.execute_command(&format!("SLEW {} {}", quasar.ra_deg, quasar.dec_deg));
        run_until(&mut app, "the quasar", 90.0, |a| a.inst.angular_separation(quasar.ra_deg, quasar.dec_deg) < 3.0);
        app.execute_command("CALIBRATE TRACKER");
        assert!(app.progress.nightly.done[2]);
        assert!(app.objectives().iter().any(|(text, done)| text.contains("1 night running") && *done));
    }

    /// Writes pictures of the main screens to the folder named by SHOTS_DIR.
    /// `SHOTS_DIR=/some/folder cargo test screens_to_pictures -- --ignored`
    #[test]
    #[ignore]
    fn screens_to_pictures() {
        let dir = PathBuf::from(std::env::var("SHOTS_DIR").expect("set SHOTS_DIR to a folder"));
        fs::create_dir_all(&dir).unwrap();
        let only = std::env::var("SHOTS_ONLY").unwrap_or_default();
        let scale: f32 = std::env::var("SHOTS_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
        // SHOTS_SIZE=2560x1440 draws a window of that size
        let size = std::env::var("SHOTS_SIZE").ok().and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some(Vec2::new(w.parse().ok()?, h.parse().ok()?))
        });
        let size = size.unwrap_or(Vec2::new(1680.0, 960.0));
        let shoot = |name: &str, app: &mut LunarTerminalApp| {
            if !only.is_empty() && !only.split(',').any(|n| n == name) {
                return;
            }
            app.tube.settle();
            let ctx = theme::context();
            let mut renderer = crate::shots::Renderer::default();
            let mut picture = None;
            for n in 0..4 {
                let card = app.card.take();
                app.card = card;
                picture = Some(renderer.frame(&ctx, size, scale, 10.0 + n as f64 / 30.0, |ctx| app.draw_frame(ctx)));
            }
            picture.unwrap().save(dir.join(format!("{name}.jpg"))).unwrap();
        };

        let mut app = offline_app();
        app.on_title = true;
        app.game_started = false;
        shoot("title", &mut app);
        app.game_started = true;
        app.hand_save = Some("Chapter 2: Before the Stars".into());
        shoot("title-running", &mut app);
        app.academy.open = true;
        app.academy.done = vec!["aim".into()];
        shoot("academy", &mut app);
        for lesson in 0..crate::academy::LESSONS.len() {
            app.begin_lesson(lesson);
            app.inst.crt_steady = true;
            shoot(&format!("class-{lesson}-card"), &mut app);
            app.card = None;
            for step in 0..crate::academy::LESSONS[lesson].steps() {
                wait(&mut app, 7.0);
                shoot(&format!("class-{lesson}-{step}"), &mut app);
                if (lesson, step) == (0, 0) {
                    app.execute_command("SLEW 150 20");
                    wait(&mut app, 12.0);
                    shoot("class-next", &mut app);
                }
                do_step(&mut app);
            }
            shoot(&format!("class-{lesson}-end"), &mut app);
            app.leave_class();
        }

        let mut app = offline_app();
        app.progress.covers = crate::covers::all();
        app.progress.cards_seen = 1;
        app.tutorial.active = false;
        app.inst.crt_steady = true;
        wait(&mut app, 12.0);
        shoot("covers", &mut app);
        app.progress.played_sec += 15_000.0;
        shoot("covers-later", &mut app);
        app.progress.played_sec -= 15_000.0;
        app.campaign.chapter_completed[0] = true;
        wait(&mut app, 0.1);
        shoot("covers-off", &mut app);

        for after in 1..=4 {
            let mut app = night_app(after);
            app.tutorial.active = false;
            app.campaign.chapter_completed[after as usize - 1] = true;
            wait(&mut app, 0.1);
            shoot(&format!("watch-card-{after}"), &mut app);
            app.card = None;
            app.progress.pulsars.push("B1919+21".into());
            wait(&mut app, 0.1);
            shoot(&format!("watch-{after}"), &mut app);
        }

        let mut app = night_app(3);
        app.tutorial.active = false;
        wait(&mut app, 1.0);
        app.execute_command("SUN DAY");
        app.switch_mode(InstrumentMode::Seismometer);
        wait(&mut app, 40.0);
        app.card = None;
        shoot("creaks", &mut app);
        app.execute_command("EPICENTER 0 0");
        shoot("creaks-card", &mut app);
        app.card = None;
        wait(&mut app, 1.0);
        shoot("creaks-found", &mut app);

        let mut app = night_app(5);
        app.tutorial.active = false;
        app.inst.crt_steady = true;
        app.execute_command("STATION ROSTER");
        shoot("station", &mut app);
        app.progress.message.ending = Some(Ending::Listen);
        app.progress.sixth = crate::sixth::Sixth::at(crate::sixth::Stage::Done);
        app.execute_command("STATION ROSTER");
        shoot("station-later", &mut app);
        app.execute_command("STATION STORES");
        app.progress.pulsars = crate::pulsars::ATLAS.iter().take(4).map(|p| p.name.to_string()).collect();
        app.progress.bursts.caught.push(crate::bursts::BURSTS[0].name.into());
        shoot("stores", &mut app);
        app.execute_command("STATION UPKEEP");
        shoot("upkeep", &mut app);
        app.execute_command("STATION STORES");
        app.take_down_the_box();
        shoot("box", &mut app);
        app.card = None;
        app.notices.clear();
        app.progress.echoes.measured = [true, true, false, false, false, true];
        shoot("calls", &mut app);

        let mut app = offline_app();
        app.tutorial.active = false;
        app.execute_command("LIBCOMP ON");
        wait(&mut app, 25.0);
        shoot("card", &mut app);
        app.card = None;
        shoot("radio", &mut app);
        app.facility.storage_mb = 180.0;
        app.facility.transmitting = true;
        shoot("sending", &mut app);
        app.facility.transmitting = false;
        for (name, mode) in [
            ("seismic", InstrumentMode::Seismometer),
            ("planets", InstrumentMode::TransitPhotometer),
            ("search", InstrumentMode::BlindSearchMatrix),
            ("image", InstrumentMode::InterferometerUv),
            ("cosmo", InstrumentMode::Cosmology21Cm),
            ("rover", InstrumentMode::RoverTelemetry),
            ("frames", InstrumentMode::FrameInspector),
            ("clock", InstrumentMode::AstrometryClock),
            ("comms", InstrumentMode::CommsUplink),
            ("live", InstrumentMode::LiveSky),
            ("polar", InstrumentMode::PolarizationScope),
            ("atlas", InstrumentMode::PulsarAtlas),
            ("archive", InstrumentMode::Archive),
        ] {
            app.switch_mode(mode);
            app.card = None;
            if name == "archive" {
                app.archive_open = "handover";
            }
            shoot(name, &mut app);
        }

        // The live tabs with made-up data, since nothing here may use the network
        {
            use crate::observatory::{parse_contacts, tests::DSN_SAMPLE, MoonNow, SkyTab};
            app.switch_mode(InstrumentMode::LiveSky);
            {
                let mut d = app.observatory.data.lock().unwrap();
                d.contacts = parse_contacts(DSN_SAMPLE).unwrap();
                d.moon = Some(MoonNow::sample());
                d.quakes = sample_quakes();
                d.xray = (0..=360).map(|m| (unix_now() - (360 - m) as f64 * 60.0, 1e-6 * (1.0 + 20.0 * (-((m - 200) as f64 / 25.0).powi(2)).exp()))).collect();
            }
            for (tab, name) in SkyTab::ALL {
                app.live_view.tab = tab;
                shoot(&format!("live-{}", name.to_lowercase().replace(' ', "-")), &mut app);
            }
            app.live_view.tab = SkyTab::Sun;
        }

        // A planet with a field, and one that keeps quiet
        if only.is_empty() || only.contains("shields") {
            let mut app = offline_app();
            app.tutorial.active = false;
            for s in crate::transit::STARS {
                app.progress.planets.push(s.planet.into());
            }
            for (name, planet) in [("shields", "K2-18 b"), ("shields-silent", "HD 209458 b")] {
                app.execute_command(&format!("LISTEN {planet}"));
                wait(&mut app, 12.0);
                for mhz in ["1", "3", "5", "7", "4.2"] {
                    app.execute_command(&format!("BFO {mhz}"));
                    wait(&mut app, if mhz == "4.2" { 8.0 } else { 20.0 });
                }
                app.card = None;
                shoot(name, &mut app);
            }
            app.execute_command("FIELD UNKNOWN");
            shoot("shields-card", &mut app);
        }

        // The drawer of deep quakes: as it comes, and lined up
        if only.is_empty() || only.contains("deep") {
            let mut app = quiet_app("deep");
            app.tutorial.active = false;
            wait(&mut app, 3.0);
            app.card = None;
            app.notices.clear();
            app.execute_command("DEEP");
            shoot("deep-seven", &mut app);
            app.progress.core = crate::heart::Core::full();
            app.switch_mode(InstrumentMode::Seismometer);
            shoot("deep-shelf", &mut app);
            app.execute_command("DEEP");
            shoot("deep", &mut app);
            app.progress.core.line_up();
            shoot("deep-sum", &mut app);
            app.progress.core.mark();
            app.execute_command("CORE 330");
            shoot("deep-card", &mut app);
            app.card = None;
            shoot("deep-due", &mut app);
            app.progress.core.a_month_later();
            wait(&mut app, 1.0);
            shoot("deep-month", &mut app);
            app.card = None;
            app.execute_command("DEEP NOTE Still here, and so was I");
            shoot("deep-ninth", &mut app);
        }

        // The sniffer: too early, after a night, named, by day, and with company
        if only.is_empty() || only.contains("air") {
            let mut app = quiet_app("air");
            app.tutorial.active = false;
            wait(&mut app, 3.0);
            app.card = None;
            app.notices.clear();
            app.switch_mode(InstrumentMode::Seismometer);
            shoot("air-shelf", &mut app);
            app.progress.air = crate::air::tests::with_company(false);
            wait(&mut app, 0.1);
            app.execute_command("SNIFF");
            shoot("air-night", &mut app);
            for gas in ["4 HELIUM", "18 WATER", "20 NEON", "28 NITROGEN", "40 ARGON"] {
                app.execute_command(&format!("SNIFF {gas}"));
            }
            shoot("air-named", &mut app);
            let sun = noon_and_midnight().1;
            app.truth.move_sun_to(sun + 7.2 * 86_400.0);
            app.execute_command("SNIFF");
            shoot("air-dawn", &mut app);
            app.truth.move_sun_to(sun);
            app.execute_command("SNIFF");
            app.execute_command("AIR 65");
            shoot("air-card", &mut app);
            app.card = None;
            app.truth.move_sun_to(noon_and_midnight().0);
            app.execute_command("SNIFF");
            shoot("air-day", &mut app);
            app.truth.move_sun_to(sun);
            app.progress.air = crate::air::tests::with_company(true);
            app.progress.ninth = crate::ninth::Ninth::at(crate::ninth::Stage::Done);
            app.progress.played_sec = 300.0;
            wait(&mut app, 0.1);
            app.execute_command("SNIFF");
            shoot("air-company", &mut app);
            app.execute_command("SNIFF WATER");
            shoot("air-second", &mut app);
        }

        // A night in the bunk, before and after there is company
        if only.is_empty() || only.contains("rest") {
            let mut app = quiet_app("rest");
            app.tutorial.active = false;
            app.progress.played_sec = 700.0;
            wait(&mut app, 2.0);
            app.card = None;
            app.notices.clear();
            shoot("rest-desk", &mut app);
            for name in ["rest", "rest-company"] {
                app.progress.rest.tired(app.progress.played_sec);
                app.execute_command("REST");
                app.progress.rest.halfway();
                shoot(name, &mut app);
                app.wake_up();
                shoot(&format!("{name}-card"), &mut app);
                app.card = None;
                app.progress.message.ending = Some(Ending::Listen);
                app.progress.sixth = crate::sixth::Sixth::at(crate::sixth::Stage::Done);
            }
            app.progress.strips.last_mut().unwrap().pinned = true;
            app.archive_tab = ArchiveTab::Strips;
            app.switch_mode(InstrumentMode::Archive);
            app.notices.clear();
            shoot("rest-strip", &mut app);
        }

        // The shelf by the bunk, as the weeks go by
        if only.is_empty() || only.contains("shelf") {
            let mut app = quiet_app("shelf");
            app.tutorial.active = false;
            app.progress.played_sec = 700.0;
            wait(&mut app, 0.2);
            for night in 1..=20 {
                app.card = None;
                app.progress.played_sec += 600.0;
                app.progress.rest.tired(app.progress.played_sec);
                app.execute_command("REST");
                app.progress.rest.halfway();
                if [1, 2, 3, 5, 10, 20].contains(&night) {
                    shoot(&format!("shelf-{night}"), &mut app);
                }
                app.wake_up();
                if night == 2 {
                    shoot("shelf-card", &mut app);
                }
            }
        }

        // Long looks: before the first night, after one, after four, and what is made of them
        if only.is_empty() || only.contains("look") {
            let mut app = quiet_app("looks");
            app.tutorial.active = false;
            app.progress.played_sec = 700.0;
            app.progress.pulsars = pulsars::ATLAS.iter().map(|p| p.name.to_string()).collect();
            app.progress.planets = crate::transit::STARS.iter().map(|s| s.planet.to_string()).collect();
            app.execute_command("OVERNIGHT GJ 1214");
            app.execute_command("OVERNIGHT B1237+25");
            shoot("look-before", &mut app);
            for night in 1..=4 {
                app.progress.rest.tired(app.progress.played_sec);
                app.execute_command("REST");
                if night == 1 {
                    app.progress.rest.halfway();
                    shoot("look-dark", &mut app);
                }
                app.wake_up();
                if night == 2 {
                    shoot("look-morning", &mut app);
                }
                app.card = None;
                app.notices.clear();
                if night == 1 || night == 4 {
                    app.execute_command("OVERNIGHT B1237+25");
                    shoot(&format!("look-star-{night}"), &mut app);
                    app.execute_command("OVERNIGHT GJ 1214");
                    shoot(&format!("look-planet-{night}"), &mut app);
                }
            }
            app.execute_command("HEAT 280");
            shoot("look-card", &mut app);
            app.card = None;
            app.notices.clear();
            shoot("look-done", &mut app);
            app.progress.looks.planet_page = false;
            shoot("look-f3", &mut app);
            app.progress.looks.star_page = false;
            app.switch_mode(InstrumentMode::PulsarAtlas);
            shoot("look-atlas", &mut app);
        }

        // Under the ground: a line half driven, one with its curve on the arch, and one over the plate
        if only.is_empty() || only.contains("line") {
            let mut app = quiet_app("line");
            app.tutorial.active = false;
            app.execute_command("ROVER GOTO 200 0");
            wait(&mut app, 8.0);
            app.execute_command("ROVER LINE");
            wait(&mut app, 10.0);
            app.card = None;
            app.notices.clear();
            shoot("line-driving", &mut app);
            wait(&mut app, 15.0);
            shoot("line", &mut app);
            app.progress.soundings.fit();
            shoot("line-fit", &mut app);
            app.execute_command(&format!("DEPTH {}", app.progress.soundings.answer()));
            println!("the stone at 200, 0 is {} m down", app.progress.soundings.answer());
            shoot("line-card", &mut app);
            app.card = None;
            app.progress.soundings.open = false;
            shoot("line-map", &mut app);
            app.progress.ninth = crate::ninth::Ninth::at(crate::ninth::Stage::Done);
            app.rover.pos_m = crate::sixth::footing();
            app.execute_command("ROVER LINE");
            wait(&mut app, 25.0);
            app.card = None;
            app.notices.clear();
            app.progress.soundings.fit();
            shoot("line-plate", &mut app);
            app.execute_command("DEPTH 0.9");
            shoot("line-plate-card", &mut app);
        }

        // What I know: nothing yet, and nearly everything
        if only.is_empty() || only.contains("known") {
            let mut app = night_app(2);
            app.tutorial.active = false;
            app.execute_command("KNOWN");
            app.card = None;
            shoot("known-empty", &mut app);
            let mut app = knowing_app();
            app.tutorial.active = false;
            app.execute_command("KNOWN");
            for part in 0..5 {
                app.progress.known.open_part(part);
                app.card = None;
                app.notices.clear();
                shoot(&format!("known-{part}"), &mut app);
            }
        }

        // A shock: the way in, the roll half played, the curve laid on it with a time, and afterwards
        if only.is_empty() || only.contains("shock") {
            let mut app = flare_app("shock");
            app.tutorial.active = false;
            app.card = None;
            app.notices.clear();
            let (speed, hours) = app.progress.shock.truth().unwrap();
            println!("{speed} km/s, {hours} hours");
            wait(&mut app, 8.0);
            app.card = None;
            shoot("shock-shelf", &mut app);
            app.execute_command("SHOCK");
            app.notices.clear();
            shoot("shock-early", &mut app);
            wait(&mut app, 40.0);
            app.card = None;
            app.execute_command(&format!("SHOCK SPEED {}", speed * 1.08));
            shoot("shock-off", &mut app);
            app.execute_command(&format!("SHOCK SPEED {speed}"));
            app.execute_command(&format!("SHOCK {hours:.1}"));
            app.execute_command("MASTS TIMER");
            app.notices.clear();
            shoot("shock-timed", &mut app);
            run_until(&mut app, "the storm", 320.0, |a| a.progress.shock.called > 0);
            app.notices.clear();
            shoot("shock-card", &mut app);
            app.card = None;
            shoot("shock-after", &mut app);
        }

        // The Earth's tape: before anything is found, with the land straight, and with the hours straight
        if only.is_empty() || only.contains("earth") {
            let mut app = quiet_app("earth");
            app.tutorial.active = false;
            for n in 0..2 {
                app.progress.played_sec = n as f64 * 400.0 + 340.0;
                wait(&mut app, 61.0);
            }
            app.card = None;
            shoot("earth-shelf", &mut app);
            app.execute_command("EARTH");
            shoot("earth", &mut app);
            app.execute_command("EARTH FOLD 24.84");
            shoot("earth-card", &mut app);
            app.card = None;
            app.notices.clear();
            shoot("earth-land", &mut app);
            app.execute_command("EARTH GAP 15.4");
            app.execute_command("EARTH FOLD 24");
            app.card = None;
            app.notices.clear();
            shoot("earth-hours", &mut app);
        }

        // The tracker on its reference quasar
        app.execute_command("SLEW 24.42 33.16");
        wait(&mut app, 8.0);
        app.switch_mode(InstrumentMode::AstrometryClock);
        shoot("clock-quasar", &mut app);

        // The tube warming up, in a storm, and on a dying battery
        app.switch_mode(InstrumentMode::VlfRadioArray);
        for (name, on_for, trouble) in [("warming-line", 0.6, 0.0), ("warming-open", 0.95, 0.0), ("trouble-storm", 9.0, 1.0), ("trouble-battery", 9.0, 0.5)] {
            app.tube = Tube::at(on_for, trouble);
            shoot(name, &mut app);
        }

        // Other tubes
        app.tube = Tube::default();
        for phosphor in [Phosphor::Amber, Phosphor::White] {
            app.inst.crt_phosphor = phosphor;
            for (name, mode) in [("radio", InstrumentMode::VlfRadioArray), ("seismic", InstrumentMode::Seismometer), ("atlas", InstrumentMode::PulsarAtlas)] {
                app.switch_mode(mode);
                shoot(&format!("{}-{name}", phosphor.name().to_lowercase()), &mut app);
            }
        }

        // Jupiter in a storm, and strips laid side by side
        let mut app = night_app(3);
        app.tutorial.active = false;
        app.execute_command("JUPITER");
        app.progress.played_sec = crate::jupiter::tests::storms(3000.0).iter().find(|s| s.0 > 60.0 && s.1 > 12.0).unwrap().0 - 30.0;
        wait(&mut app, 38.0);
        app.card = None;
        shoot("jupiter", &mut app);
        app.switch_mode(InstrumentMode::VlfRadioArray);
        shoot("jupiter-radio", &mut app);

        let mut app = night_app(5);
        app.tutorial.active = false;
        app.anomaly.stage = 2;
        app.campaign.campaign_complete = true;
        app.progress.sixth = crate::sixth::Sixth::at(crate::sixth::Stage::Footing);
        app.rover.pos_m = crate::sixth::footing();
        app.rover.target_m = crate::sixth::footing();
        for _ in 0..(25 * 30) {
            app.update_simulation(1.0 / 30.0);
            app.card = None;
        }
        app.aim_at_anomaly();
        wait(&mut app, 60.0);
        app.card = None;
        app.execute_command("PRINT");
        app.switch_mode(InstrumentMode::Seismometer);
        app.execute_command("PRINT");
        app.progress.strips.last_mut().unwrap().pinned = true;
        shoot("sixth-seismic", &mut app);
        app.archive_tab = ArchiveTab::Strips;
        app.switch_mode(InstrumentMode::Archive);
        shoot("strips", &mut app);
        app.progress.sixth = crate::sixth::Sixth::at(crate::sixth::Stage::Done);
        app.on_title = true;
        shoot("title-company", &mut app);
        app.on_title = false;
        for star in pulsars::ATLAS.iter().take(10) {
            app.progress.timing.points.insert(star.name.into(), vec![0.0; crate::timing::POINTS]);
        }
        app.execute_command("COMPARE");
        shoot("ripples-raw", &mut app);
        app.fit_ripples();
        shoot("ripples", &mut app);
        app.progress.sixth = crate::sixth::Sixth::at(crate::sixth::Stage::Knocking);
        app.switch_mode(InstrumentMode::Seismometer);
        shoot("knocking", &mut app);

        // They are counting down, and the station hums
        use crate::seventh;
        let mut app = night_app(5);
        app.tutorial.active = false;
        app.campaign.campaign_complete = true;
        app.anomaly.stage = 2;
        app.progress.sixth = crate::sixth::Sixth::at(crate::sixth::Stage::Done);
        app.progress.message.second.announced = true;
        app.progress.message.second.read = true;
        app.progress.message.second.received = app.duet.stream.len() as _;
        app.progress.message.second.voice = 2;
        app.progress.message.open_page = message::TAB_SECOND;
        app.progress.seventh = seventh::Seventh::at(seventh::Stage::Map);
        app.switch_mode(InstrumentMode::Decoder);
        shoot("map-lines", &mut app);
        app.switch_mode(InstrumentMode::VlfRadioArray);
        for line in &seventh::LINES[..2] {
            let star = pulsars::find(line.star).unwrap();
            app.execute_command(&format!("SLEW {:.2} {:.2}", star.ra_deg, star.dec_deg));
            app.execute_command(&format!("FOLD {:.4}", line.period_sec));
            run_until(&mut app, "a lock", 120.0, |a| a.locked_target() == Some(line.star));
            app.execute_command("PRINT");
        }
        app.card = None;
        app.archive_tab = ArchiveTab::Strips;
        app.switch_mode(InstrumentMode::Archive);
        app.progress.seventh.day = 9;
        shoot("lean", &mut app);
        app.progress.seventh.day = seventh::DAY;
        shoot("straight", &mut app);
        app.progress.seventh = seventh::Seventh::at(seventh::Stage::Hum);
        app.last_post();
        app.execute_command("LETTERS");
        shoot("last-post", &mut app);
        app.letter_open += 1;
        shoot("last-post-wren", &mut app);
        app.switch_mode(InstrumentMode::BlindSearchMatrix);
        shoot("hum", &mut app);
        app.progress.seventh.off = [true, true, true, false];
        shoot("hum-kettle", &mut app);

        // Somebody goes by, and later there is no sky
        use crate::ninth;
        app.progress.seventh = seventh::Seventh::at(seventh::Stage::Quiet);
        app.progress.seventh.off = [true; 4];
        app.archive_tab = ArchiveTab::Strips;
        app.switch_mode(InstrumentMode::Archive);
        app.progress.ninth = ninth::Ninth::at(ninth::Stage::Order);
        app.card = None;
        shoot("masts", &mut app);
        app.progress.ninth.order = ninth::ORDER;
        draw_frames(&mut app, &theme::context(), 1);
        shoot("masts-card", &mut app);
        app.card = None;
        shoot("masts-round", &mut app);
        app.execute_command("LETTERS");
        shoot("second-page", &mut app);
        app.switch_mode(InstrumentMode::RoverTelemetry);
        app.progress.ninth = ninth::Ninth::at(ninth::Stage::Lift);
        shoot("lift", &mut app);
        app.progress.ninth = ninth::Ninth::at(ninth::Stage::Hush);
        app.refresh_sources();
        app.fold.reset();
        app.switch_mode(InstrumentMode::Seismometer);
        wait(&mut app, 19.5);
        shoot("door", &mut app);
        app.switch_mode(InstrumentMode::VlfRadioArray);
        wait(&mut app, 10.0);
        shoot("silence", &mut app);
        app.switch_mode(InstrumentMode::BlindSearchMatrix);
        shoot("silence-search", &mut app);
        app.execute_command("OPEN");
        shoot("morning", &mut app);

        // An eclipse, a night's worth of logbook, and post
        let mut app = night_app(3);
        app.tutorial.active = false;
        app.anomaly.stage = 1;
        app.card = None;
        app.execute_command("SUN ECLIPSE");
        shoot("eclipse-card", &mut app);
        app.card = None;
        app.switch_mode(InstrumentMode::Seismometer);
        wait(&mut app, 72.0);
        shoot("eclipse", &mut app);
        wait(&mut app, 78.0);
        app.execute_command("PRINT");
        app.progress.strips.last_mut().unwrap().pinned = true;
        app.progress.pulsars = vec!["B1919+21".into(), "B0833-45".into()];
        app.progress.finds = vec!["mug".into(), "chair".into()];
        wait(&mut app, 2.0);
        app.execute_command("LOG Thirteen seconds. I counted it twice, and then I went and put the kettle on, because what else do you do.");
        app.card = None;
        app.notices.clear();
        app.execute_command("LOG");
        shoot("logbook", &mut app);
        app.archive_tab = ArchiveTab::Strips;
        shoot("eclipse-strip", &mut app);
        let post: Vec<_> = [Some(0), Some(1), None].into_iter().map(|reply| crate::letters::Received { read: true, reply, ..Default::default() }).collect();
        app.progress.letters.received = post;
        app.letter_open = 2;
        app.progress.letters.received[2].aside = "burst".into();
        app.execute_command("LETTERS");
        shoot("letters", &mut app);

        let mut app = night_app(5);
        app.tutorial.active = false;
        app.progress.message.received = [9999.0; message::PAGE_COUNT];
        app.progress.message.read[0] = true;
        app.progress.message.open_page = 1;
        app.progress.message.dials[1].width = app.message_pages[1].width;
        app.switch_mode(InstrumentMode::Decoder);
        wait(&mut app, 2.0);
        app.card = None;
        shoot("decoder", &mut app);
    }

    fn log_count(app: &LunarTerminalApp, text: &str) -> usize {
        app.logs.iter().filter(|l| l.contains(text)).count()
    }

    /// A quiet night in the last chapter, with `id` the only incident still to come.
    fn quiet_app(id: &str) -> LunarTerminalApp {
        let mut app = night_app(5);
        app.progress.incidents = Incidents::only_left(id);
        app
    }

    #[test]
    fn test_incidents_come_only_on_quiet_nights_and_one_at_a_time() {
        let begun = |app: &LunarTerminalApp| app.progress.incidents.seen.len();
        let mut app = night_app(5);
        app.progress.incidents = Incidents::none_yet_but_due();
        wait(&mut app, 1.0);
        assert_eq!(app.progress.incidents.seen, ["kettle"]);
        wait(&mut app, 60.0);
        assert_eq!(begun(&app), 1);

        let mut app = night_app(2);
        app.progress.incidents = Incidents::none_yet_but_due();
        wait(&mut app, 1.0);
        assert_eq!(begun(&app), 0, "too early in the story");

        let mut app = night_app(5);
        app.truth.mission_time_sec = noon_and_midnight().0;
        app.progress.incidents = Incidents::none_yet_but_due();
        wait(&mut app, 1.0);
        assert_eq!(begun(&app), 0, "by day");

        let mut app = night_app(5);
        app.progress.incidents = Incidents::none_yet_but_due();
        app.progress.storm.phase = crate::weather::Phase::Raging;
        app.progress.storm.left_sec = 20.0;
        wait(&mut app, 1.0);
        assert_eq!(begun(&app), 0, "in a storm");
    }

    #[test]
    fn test_the_masts_count_one_too_many_once() {
        let mut app = quiet_app("rollcall");
        app.inst.array_nodes_online[2] = false;
        wait(&mut app, 5.0);
        assert_eq!(log_count(&app, "NODE 1 OK. NODE 2 DOWN. NODE 3 OK. NODE 4 OK. NODE 5 OK."), 1);
        app.roll_call(false);
        assert_eq!(log_count(&app, "NODE 5"), 1);
        assert_eq!(log_count(&app, "ROLL CALL"), 2);
    }

    #[test]
    fn test_somebody_makes_tea() {
        let mut app = quiet_app("kettle");
        app.progress.incidents.seen.clear();
        let before = {
            let mut calm = night_app(5);
            wait(&mut calm, 1.0);
            calm.facility.load_w
        };
        wait(&mut app, 1.0);
        assert_eq!(app.facility.load_w, before + 60.0);
        run_until(&mut app, "the kettle", 200.0, |a| log_count(a, "GALLEY CIRCUIT") == 1);
        wait(&mut app, 0.1);
        assert_eq!(app.facility.load_w, before);
    }

    #[test]
    fn test_perdix_goes_out_and_comes_back_unless_it_is_needed() {
        let ready = || {
            let mut app = quiet_app("perdix");
            app.progress.entries.push("perdix".into());
            wait(&mut app, 0.5);
            assert_ne!(app.rover.target_m, [40.0, -40.0], "it did not leave");
            app
        };
        let mut app = ready();
        run_until(&mut app, "the trip", 30.0, |a| log_count(a, "REASON FOR TRIP: ASKED") == 1);
        assert_eq!(app.rover.target_m, [40.0, -40.0]);
        assert!(app.progress.finds.is_empty(), "it drove over something");

        let mut app = ready();
        app.execute_command("ROVER GOTO 100 100");
        wait(&mut app, 20.0);
        assert_eq!(app.rover.target_m, [100.0, 100.0]);
        assert_eq!(log_count(&app, "REASON FOR TRIP"), 0);

        // Saved halfway, it still finds its way home.
        let app = ready();
        let path = temp_file("trip.json");
        fs::write(&path, app.state_json().unwrap()).unwrap();
        let mut loaded = night_app(5);
        loaded.load_state_json(path.to_str().unwrap());
        fs::remove_file(&path).unwrap();
        loaded.truth.mission_time_sec = noon_and_midnight().1;
        run_until(&mut loaded, "the trip", 30.0, |a| log_count(a, "REASON FOR TRIP: ASKED") == 1);
    }

    #[test]
    fn test_notes_and_shifts_wait_for_the_story() {
        let mut app = quiet_app("note");
        app.anomaly.stage = 0;
        wait(&mut app, 1.0);
        assert!(!has_entry(&app, "quietnight"));
        app.anomaly.stage = 1;
        app.progress.incidents = Incidents::only_left("note");
        wait(&mut app, 1.0);
        assert!(has_entry(&app, "quietnight"));

        let mut app = quiet_app("shift");
        wait(&mut app, 1.0);
        assert_eq!(log_count(&app, "WREN"), 0);
        app.progress.finds.push("chair".into());
        app.progress.incidents = Incidents::only_left("shift");
        wait(&mut app, 1.0);
        assert_eq!(log_count(&app, "T. WREN SIGNED OFF"), 1);
    }

    #[test]
    fn test_the_knocking_counts_in_primes() {
        let mut app = quiet_app("knock");
        wait(&mut app, 1.0);
        assert_eq!(log_count(&app, "ONE TAP"), 0);
        app.progress.message.read[0] = true;
        app.progress.incidents = Incidents::only_left("knock");
        run_until(&mut app, "a tap", 5.0, |a| log_count(a, "ONE TAP") == 1);
        wait(&mut app, 0.2);
        for vault in &app.seismic_vaults {
            let peak = vault.iter().rev().take(8).fold(0.0_f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.25, "the tap is not on the trace: {peak}");
        }
        wait(&mut app, 40.0);
        let times: Vec<i32> = app
            .logs
            .iter()
            .filter(|l| l.contains("ONE TAP"))
            .map(|l| l[1..9].split(':').fold(0, |t, part| t * 60 + part.parse::<i32>().unwrap()))
            .collect();
        let gaps: Vec<i32> = times.windows(2).map(|w| (w[1] - w[0]).rem_euclid(86_400)).collect();
        assert_eq!(gaps, [2, 3, 5, 7, 11]);
    }

    #[test]
    fn test_the_picture_suffers_with_the_station() {
        let mut app = offline_app();
        let settle = |app: &mut LunarTerminalApp| (0..90).for_each(|_| app.update_tube(1.0 / 30.0));
        app.update_tube(-1.0);
        settle(&mut app);
        assert_eq!(app.tube.trouble(), 0.0);
        app.progress.storm.phase = crate::weather::Phase::Raging;
        settle(&mut app);
        assert_eq!(app.tube.trouble(), 1.0);
        app.progress.storm.stowed = true;
        settle(&mut app);
        assert!((0.1..0.4).contains(&app.tube.trouble()), "stowed masts should mean a better picture");
        app.progress.storm = Default::default();
        settle(&mut app);
        assert_eq!(app.tube.trouble(), 0.0);
        app.facility.battery_wh = 100.0;
        app.facility.net_power_w = -200.0;
        settle(&mut app);
        assert!(app.tube.trouble() > 0.4);
        app.facility.net_power_w = 200.0;
        settle(&mut app);
        assert_eq!(app.tube.trouble(), 0.0, "a charging battery is not trouble");
    }

    #[test]
    fn test_a_steady_picture_is_the_same_whatever_the_tube_does() {
        let mut app = offline_app();
        let ctx = theme::context();
        let shapes = |app: &mut LunarTerminalApp, tube: Tube| {
            app.tube = tube;
            app.last_frame_time = 0.0;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 760.0))),
                time: Some(1.0),
                ..Default::default()
            };
            app.card = Some(story::echo_card());
            ctx.run(input, |ctx| app.draw_frame(ctx)).shapes.len()
        };
        shapes(&mut app, Tube::default());
        let calm = shapes(&mut app, Tube::default());
        assert!(shapes(&mut app, Tube::at(9.0, 1.0)) > calm + 100);
        app.inst.crt_steady = true;
        assert_eq!(shapes(&mut app, Tube::at(9.0, 1.0)), calm);
        assert_eq!(shapes(&mut app, Tube::at(0.5, 0.0)), calm);
    }

    #[test]
    fn test_picture_settings_survive_and_older_saves_load() {
        let mut app = offline_app();
        app.inst.crt_glow = false;
        let mut json: serde_json::Value = serde_json::from_str(&app.state_json().unwrap()).unwrap();
        let path = temp_file("picture.json");
        let load = |json: &serde_json::Value, steady: bool| {
            fs::write(&path, json.to_string()).unwrap();
            let mut loaded = offline_app();
            loaded.inst.crt_steady = steady;
            loaded.inst.target_ra = 1.0;
            loaded.load_state_json(path.to_str().unwrap());
            fs::remove_file(&path).unwrap();
            assert_eq!(loaded.inst.target_ra, app.inst.target_ra, "the save did not load");
            (loaded.inst.crt_glow, loaded.inst.crt_steady)
        };
        assert_eq!(load(&json, false), (false, false));
        assert_eq!(load(&json, true), (false, true), "a steady picture asked for on the title screen was lost");
        let inst = json["inst"].as_object_mut().unwrap();
        inst.remove("crt_glow").unwrap();
        inst.remove("crt_steady").unwrap();
        assert_eq!(load(&json, false), (true, false));
    }

    #[test]
    fn test_a_world_is_heard_on_f4_and_a_silent_one_gets_its_own_answer() {
        let mut app = quiet_app("shields");
        app.execute_command("LISTEN GJ 1214 b");
        assert!(app.progress.shields.on.is_none(), "listened before the size was known");
        app.execute_command("FIELD 2.2");
        assert!(app.progress.shields.measured.is_empty());
        for planet in ["GJ 1214 b", "HD 209458 b"] {
            app.progress.planets.push(planet.into());
        }
        let ctx = theme::context();
        let listen = |app: &mut LunarTerminalApp, planet: &str| {
            app.execute_command(&format!("LISTEN {planet}"));
            assert_eq!(app.inst.mode, InstrumentMode::PolarizationScope);
            wait(app, 12.0);
            for mhz in [1.0, 3.0, 5.0, 7.0] {
                app.execute_command(&format!("BFO {mhz}"));
                wait(app, 20.0);
                draw_frames(app, &ctx, 1);
            }
        };
        listen(&mut app, "GJ 1214 b");
        for wrong in ["UNKNOWN", "6.2", "1.0", "", "NAN", "-2"] {
            app.execute_command(&format!("FIELD {wrong}"));
            assert_eq!(app.progress.shields.answered(), 0, "{wrong}");
        }
        app.execute_command("FIELD 2.1");
        assert_eq!(app.progress.shields.measured, ["GJ 1214 b"]);
        assert!(app.card.take().is_some());
        app.execute_command("PRINT");
        assert!(app.progress.strips.iter().any(|s| s.title == "POLAR, CIRCULAR"));

        listen(&mut app, "hd 209458");
        app.execute_command("FIELD 2.1");
        assert!(app.progress.shields.silent.is_empty());
        app.execute_command("FIELD UNKNOWN");
        assert!(knows(&app, "GJ 1214 b | 2.1 GAUSS | NOBODY") && knows(&app, "HD 209458 b | CAN'T TELL"));
        assert_eq!(app.progress.shields.silent, ["HD 209458 b"]);
        app.card = None;
        wait(&mut app, 2.0);
        assert!(has_medal(&app, "field") && app.progress.entries.iter().any(|e| e == "cantell"));

        // The next letter from home has heard about the silence, and only that one.
        assert_eq!(app.progress.letters.count(), 1);
        app.progress.letters.received[0].read = true;
        run_until(&mut app, "the next letter", 900.0, |a| a.progress.letters.count() == 2);
        let said = |n| crate::letters::body(&app, n).contains("OPERATOR HEARS NOTHING");
        assert!((0..7).all(|n| said(n) == (n == 1)));

        // The answers and the planet being listened to are saved.
        let mut back = offline_app();
        let path = temp_file("shields-save.json");
        app.save_state_json(path.to_str().unwrap());
        back.load_state_json(path.to_str().unwrap());
        fs::remove_file(&path).unwrap();
        assert_eq!(back.progress.shields.answered(), 2);
        assert_eq!(back.progress.shields.on, Some(0));
        draw_frames(&mut back, &ctx, 2);
    }

    #[test]
    fn test_deep_quakes_are_laid_together_until_the_core_answers() {
        let mut app = quiet_app("deep");
        app.tutorial.active = false;
        let ctx = theme::context();
        app.execute_command("DEEP");
        assert!(!app.progress.core.open);
        app.execute_command("CORE 330");
        // Seven were here already.
        assert_eq!(log_count(&app, "SEVEN OLD DEEP QUAKES"), 0);
        wait(&mut app, 1.0);
        assert!(log_count(&app, "SEVEN OLD DEEP QUAKES") == 1 && !app.progress.core.is_full());
        app.execute_command("CORE 330");
        assert_eq!(log_count(&app, "NOT UNTIL THERE ARE EIGHT. "), 2);
        run_until(&mut app, "the eighth", 700.0, |a| a.progress.core.is_full());
        app.switch_mode(InstrumentMode::Seismometer);
        draw_frames(&mut app, &ctx, 2);
        click_on(&mut app, &ctx, "OPEN THE DRAWER");
        assert!(app.progress.core.open);
        app.execute_command("CORE 330");
        assert!(!app.progress.core.found, "found before anything was lined up");
        // The two of another shape
        draw_frames(&mut app, &ctx, 2);
        click_at(&mut app, &ctx, Pos2::new(700.0, 311.0));
        assert_eq!(app.progress.core.state(3), (0.0, true, false));
        app.execute_command("DEEP LEAVE 7");
        // Dragging moves a recording and doesn't leave it out; the first stays.
        for (y, moves) in [(261.0, true), (236.0, false)] {
            let at = Pos2::new(600.0, y);
            let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            mouse(&mut app, &ctx, vec![egui::Event::PointerMoved(at)]);
            mouse(&mut app, &ctx, vec![button(at, true)]);
            for k in 1..=4 {
                mouse(&mut app, &ctx, vec![egui::Event::PointerMoved(at - Vec2::new(10.0 * k as f32, 0.0))]);
            }
            mouse(&mut app, &ctx, vec![button(at - Vec2::new(40.0, 0.0), false)]);
            let (slid, out, _) = app.progress.core.state(if moves { 1 } else { 0 });
            assert!(!out && if moves { (-40.0..-15.0).contains(&slid) } else { slid == 0.0 }, "{slid}");
        }
        click_at(&mut app, &ctx, Pos2::new(700.0, 500.0));
        assert!(app.progress.core.state(0).2, "the echo can't be marked");
        for wrong in ["SLIDE", "SLIDE 9 3", "SLIDE 1 20", "SLIDE 2 NAN", "LEAVE 0", "HELLO"] {
            app.execute_command(&format!("DEEP {wrong}"));
        }
        for (n, sec) in [(2, -23), (3, 18), (5, 29), (6, -34), (8, -19)] {
            app.execute_command(&format!("DEEP SLIDE {n} {sec}"));
        }
        draw_frames(&mut app, &ctx, 2);
        let path = temp_file("deep-save.json");
        app.save_state_json(path.to_str().unwrap());
        app.load_state_json(path.to_str().unwrap());
        fs::remove_file(&path).unwrap();
        for wrong in ["507", "0", "NAN", "-3", "ABC"] {
            app.execute_command(&format!("CORE {wrong}"));
            assert!(!app.progress.core.found, "{wrong}");
        }
        app.execute_command("CORE 340");
        assert!(app.progress.core.found && app.card.is_some());
        app.card = None;
        wait(&mut app, 2.0);
        assert!(has_medal(&app, "core") && has_entry(&app, "core") && has_line(&app, "still warm"));
        assert!(knows(&app, "THE CORE | 340 km | 330 km | 3.0% OUT"));
        assert!(!has_entry(&app, "oneover"));
        app.anomaly.stage = 2;
        wait(&mut app, 1.0);
        assert!(has_entry(&app, "oneover"));

        // The ninth takes a month, also while the game is closed.
        app.execute_command("DEEP NOTE too early");
        assert!(!app.progress.core.has_ninth() && app.progress.core.note.is_empty());
        app.progress.core.a_month_later();
        wait(&mut app, 1.0);
        assert!(app.progress.core.has_ninth() && app.card.is_some());
        app.card = None;
        app.execute_command("DEEP");
        draw_frames(&mut app, &ctx, 2);
        click_on(&mut app, &ctx, "WRITE ON THE NINTH");
        assert_eq!(app.cmd_input, "DEEP NOTE ");
        assert!(!has_entry(&app, "ninth"));
        app.execute_command("DEEP NOTE Still here, and so was I");
        assert_eq!(app.progress.core.note, "Still here, and so was I");
        wait(&mut app, 1.0);
        assert!(has_entry(&app, "ninth") && has_line(&app, "the ninth"));
    }

    #[test]
    fn test_the_air_is_sorted_named_and_added_up() {
        use crate::ninth::{Ninth, Stage as Last};
        let ctx = theme::context();
        let mut app = night_app(3);
        app.tutorial.active = false;
        app.progress.incidents = Incidents::only_left("air");
        wait(&mut app, 1.0);
        app.execute_command("SNIFF");
        app.execute_command("AIR 65");
        assert!(!app.progress.air.open && log_count(&app, "HAVEN'T COME ACROSS ONE") == 2);
        app.campaign.chapter = 5;
        app.campaign.chapter_completed = [true; 4];
        app.card = None;
        wait(&mut app, 1.0);
        assert_eq!(log_count(&app, "A STEEL BOX MARKED"), 1);

        // By the way in on F2, and too early for anything
        app.switch_mode(InstrumentMode::Seismometer);
        draw_frames(&mut app, &ctx, 2);
        click_on(&mut app, &ctx, "WHAT IS IN THE AIR");
        assert!(app.progress.air.open);
        app.execute_command("SNIFF 40 ARGON");
        assert_eq!(log_count(&app, "NOTHING STANDS CLEAR"), 1);

        // By day it is shut. A minute of night is an hour, and a night's sleep is eight.
        let before = app.progress.air.state().0;
        app.execute_command("SUN DAY");
        wait(&mut app, 60.0);
        assert!(app.progress.air.state().0 - before < 0.1);
        app.execute_command("SUN NIGHT");
        wait(&mut app, 120.0);
        assert!((app.progress.air.state().0 - before - 2.0).abs() < 0.1);
        app.card = None;
        app.progress.rest.tired(app.progress.played_sec);
        app.execute_command("REST");
        app.wake_up();
        assert!(app.card.take().is_some_and(|c| c.body.iter().any(|b| b.contains("eight more sweeps"))));
        assert!(app.progress.air.state().0 > before + 9.0);

        // Names: by clicking on the peak and the gas, or typed
        app.execute_command("SNIFF");
        draw_frames(&mut app, &ctx, 2);
        let hits_helium = (380..600).step_by(6).any(|x| {
            click_at(&mut app, &ctx, Pos2::new(x as f32, 300.0));
            app.progress.air.pick() == Some(4)
        });
        assert!(hits_helium);
        click_on(&mut app, &ctx, "HELIUM");
        assert_eq!((app.progress.air.state().1, log_count(&app, "4 IS HELIUM")), (1, 1));
        app.execute_command("AIR 65");
        assert!(app.progress.air.total_k.is_none());
        for (cmd, words) in [("SNIFF 40 NEON", "ONE NEON WEIGHS 20"), ("SNIFF 33 OXYGEN", "NOTHING STANDS CLEAR OF THE NOISE AT 33"), ("SNIFF 4 CHEESE", "ON THE CARD"), ("SNIFF SOUP", "ERR: USE SNIFF"), ("SNIFF WATER", "MAKING TEA")] {
            app.execute_command(cmd);
            assert_eq!(log_count(&app, words), 1, "{cmd}");
        }
        assert_eq!(app.progress.air.state().1, 1);
        app.execute_command("SNIFF 40 ARGON");
        assert_eq!(app.progress.air.pick(), Some(40));
        for gas in ["4 HELIUM", "18 WATER", "20 NEON", "28 NITROGEN"] {
            app.execute_command(&format!("SNIFF {gas}"));
        }
        assert_eq!(app.progress.air.state().1, 5);

        // It survives a save, and a sum with the station in it isn't taken.
        let path = temp_file("air-save.json").display().to_string();
        app.save_state_json(&path);
        app.load_state_json(&path);
        fs::remove_file(&path).unwrap();
        assert_eq!(app.progress.air.state().1, 5);
        app.execute_command("SUN NIGHT");
        app.execute_command("SNIFF");
        app.execute_command("AIR NAN");
        app.execute_command("AIR 10");
        assert!(app.progress.air.total_k.is_none() && log_count(&app, "OWN PEAKS ADD UP TO") == 1);
        let night = app.truth.mission_time_sec;
        app.truth.move_sun_to(noon_and_midnight().1);
        app.execute_command("SNIFF");
        for (cmd, words) in [("AIR 84", "BUT YOU LIVE HERE"), ("AIR 77", "THERE IS TEA IN THAT"), ("AIR 72", "OUT OF THE STATION")] {
            app.execute_command(cmd);
            assert_eq!(log_count(&app, words), 1, "{cmd}");
        }
        assert_eq!(app.truth.mission_time_sec, night);
        app.execute_command("AIR 65");
        assert!(app.progress.air.total_k == Some(65.0) && app.card.take().is_some());
        wait(&mut app, 2.0);
        assert!(has_medal(&app, "air") && has_entry(&app, "air") && has_line(&app, "left out my own"));
        assert!(knows(&app, "ALL OF IT | 65 THOUSAND"));
        assert!(!has_entry(&app, "secondcup") && log_count(&app, "WASN'T THEM") == 0);

        // Afterwards there is water with the kettle off, and it can be clicked on or asked about.
        app.progress.seventh = crate::seventh::Seventh::at(crate::seventh::Stage::Quiet);
        app.progress.sixth = crate::sixth::Sixth::at(crate::sixth::Stage::Done);
        app.progress.ninth = Ninth::at(Last::Done);
        app.progress.message.ending = Some(Ending::Listen);
        app.execute_command("STANDBY KETTLE");
        app.progress.rest.nights += 2;
        app.card = None;
        wait(&mut app, 1.0);
        let (_, _, kettles, visits) = app.progress.air.state();
        assert_eq!((kettles, visits, log_count(&app, "WASN'T THEM")), (0, 1, 1));
        app.execute_command("SNIFF WATER");
        assert!(app.progress.air.second_cup && app.card.take().is_some_and(|c| c.title == "Not the kettle"));
        wait(&mut app, 2.0);
        assert!(has_entry(&app, "secondcup") && has_line(&app, "The kettle was cold"));
        draw_frames(&mut app, &ctx, 2);
    }

    #[test]
    fn test_what_is_left_running_gets_clearer_every_night() {
        let mut app = quiet_app("looks");
        app.tutorial.active = false;
        app.progress.played_sec = 700.0;
        let sleep = |app: &mut LunarTerminalApp| {
            app.card = None;
            app.progress.rest.tired(app.progress.played_sec);
            app.execute_command("REST");
            assert!(app.progress.rest.is_asleep());
            app.wake_up();
        };
        let says = |app: &LunarTerminalApp, words: &str| app.card.as_ref().is_some_and(|c| c.body.iter().any(|b| b.contains(words)));
        // Only what has been met by day, and not the patch
        app.execute_command("OVERNIGHT");
        app.execute_command("OVERNIGHT B1237+25");
        app.execute_command("OVERNIGHT GJ 1214");
        app.execute_command("OVERNIGHT ANOMALY-09");
        app.execute_command("OVERNIGHT THE KETTLE");
        assert!(log_count(&app, "FIND A PULSAR IN THE ATLAS") == 1 && log_count(&app, "HEAR IT ONCE FIRST") == 1);
        assert!(log_count(&app, "MEASURE ITS SIZE") == 1 && log_count(&app, "RATHER BE AWAKE") == 1 && log_count(&app, "ISN'T IN THE ATLAS") == 1);
        assert!(app.progress.looks.star.is_none() && app.progress.looks.planet.is_none());
        app.progress.pulsars = vec!["B1237+25".into(), "B1749-28".into()];
        app.progress.planets = vec!["GJ 1214 b".into(), "TRAPPIST-1 e".into()];
        sleep(&mut app);
        assert!(says(&app, "nothing to do all night"));

        // One of each in the same night
        app.execute_command("OVERNIGHT B1237+25");
        assert!(app.shows_star_look());
        app.execute_command("PEAKS 5");
        assert_eq!(log_count(&app, "NOTHING TO COUNT YET"), 1);
        app.execute_command("OVERNIGHT GJ 1214 B");
        assert!(app.shows_planet_look() && app.inst.mode == InstrumentMode::TransitPhotometer);
        app.execute_command("HEAT 280");
        assert_eq!(log_count(&app, "NOTHING TO READ YET"), 1);
        sleep(&mut app);
        assert!(says(&app, "B1237+25, for the first time, and GJ 1214 b, for the first time"));
        sleep(&mut app);
        assert!(app.progress.looks.nights_on("B1237+25") == 2 && app.progress.looks.nights_on("GJ 1214 b") == 2);

        // An array that is switched off hears nothing; the photometer doesn't mind.
        app.inst.high_voltage_enabled = false;
        sleep(&mut app);
        app.inst.high_voltage_enabled = true;
        assert!(app.progress.looks.nights_on("B1237+25") == 2 && app.progress.looks.nights_on("GJ 1214 b") == 3);

        // It is all still there after a save, and answers are judged.
        let path = temp_file("looks-save.json").display().to_string();
        app.save_state_json(&path);
        app = offline_app();
        app.load_state_json(&path);
        fs::remove_file(&path).unwrap();
        app.execute_command("OVERNIGHT B1237+25");
        for (cmd, words) in [("PEAKS 3", "MORE IN IT THAN THAT"), ("PEAKS 6", "NOT THAT MANY")] {
            app.execute_command(cmd);
            assert_eq!(log_count(&app, words), 1, "{cmd}");
        }
        assert_eq!(app.progress.looks.answered(), 0);
        app.execute_command("PEAKS 5");
        assert!(app.card.as_ref().is_some_and(|c| c.title == "5 peaks") && app.progress.looks.star.is_none());
        app.execute_command("OVERNIGHT GJ 1214");
        for (cmd, words) in [("HEAT 900", "TOO LOW"), ("HEAT 100", "TOO HIGH"), ("HEAT NONE", "SOMETHING GOES OUT"), ("HEAT NAN", "ERR: USE HEAT")] {
            app.execute_command(cmd);
            assert_eq!(log_count(&app, words), 1, "{cmd}");
        }
        app.execute_command("HEAT 285");
        assert!(knows(&app, "GJ 1214 b | 285 C | 280 C | 1.8% OUT"));
        assert_eq!(app.progress.looks.warm, ["GJ 1214 b"]);

        // That there is nothing to see takes three nights to say.
        app.execute_command("OVERNIGHT TRAPPIST-1");
        for night in 1..=3 {
            sleep(&mut app);
            app.card = None;
            app.execute_command("HEAT NONE");
            assert_eq!(app.progress.looks.cool.len(), (night == 3) as usize, "night {night}");
        }
        app.card = None;
        wait(&mut app, 2.0);
        assert!(has_entry(&app, "fingerprint") && has_entry(&app, "farside"));
        for medal in ["shape", "heat"] {
            assert!(app.progress.medals.iter().any(|m| m == medal), "{medal}");
        }
        // Finished with, they are not listened to again.
        sleep(&mut app);
        assert_eq!(app.progress.looks.nights_on("TRAPPIST-1 e"), 3);
    }

    #[test]
    fn test_a_night_in_the_bunk_moves_the_clock_and_the_sun_and_nothing_else() {
        let ctx = theme::context();
        let mut app = quiet_app("rest");
        app.tutorial.active = false;
        app.progress.played_sec = 100.0;
        wait(&mut app, 1.0);
        app.card = None;
        // Not on the first watch, not before being tired, and not in a storm.
        app.campaign.chapter_completed[0] = false;
        app.execute_command("REST");
        app.campaign.chapter_completed[0] = true;
        app.execute_command("REST");
        assert!(log_count(&app, "FIRST WATCH") == 1 && log_count(&app, "TRY AGAIN IN 9 MINUTES") == 1);
        assert_eq!(log_count(&app, "THERE IS A BUNK BEHIND"), 0);
        app.progress.played_sec = 700.0;
        app.progress.storm.next_at = 9000.0;
        wait(&mut app, 0.2);
        app.card = None;
        assert_eq!(log_count(&app, "THERE IS A BUNK BEHIND"), 1);
        app.progress.storm.phase = crate::weather::Phase::Raging;
        app.execute_command("REST");
        app.progress.storm.phase = Default::default();
        assert!(log_count(&app, "PROTON STORM ON") == 1 && !app.progress.rest.is_asleep());
        // Without the auxiliary unit a low battery would run flat; with it, it looks after itself.
        app.facility.battery_wh = 300.0;
        app.execute_command("APU OFF");
        app.execute_command("REST");
        assert!(log_count(&app, "WON'T LAST EIGHT HOURS") == 1 && !app.progress.rest.is_asleep());
        app.execute_command("APU ON");

        for n in 0..crate::recorder::KEEP {
            app.progress.strips.push(crate::recorder::Strip::new(&format!("MINE {n}"), "", 4, &[0.0, 1.0]));
        }
        app.progress.printed = false;
        app.execute_command("REST");
        assert!(app.progress.rest.is_asleep());
        // Closed in the dark, the game goes on from the evening before.
        let path = temp_file("rest-save.json").display().to_string();
        app.save_state_json(&path);
        let mut evening = offline_app();
        evening.load_state_json(&path);
        assert!(!evening.progress.rest.is_asleep() && evening.progress.rest.nights == 0);

        let (played, mission, clock) = (app.progress.played_sec, app.truth.mission_time_sec, app.clock_sec());
        let (sun, water) = (app.truth.sun_time(), app.progress.apu.water_l);
        let mut frames = 0;
        while app.progress.rest.is_asleep() {
            draw_frames(&mut app, &ctx, 1);
            frames += 1;
            assert!(frames < 2000, "never wakes");
        }
        assert_eq!((app.progress.played_sec, app.truth.mission_time_sec), (played, mission));
        assert!((app.clock_sec() - clock - 8.0 * 3600.0).abs() < 1.0);
        assert!((app.truth.sun_time() - sun - 8.0 * 3600.0).abs() < 1.0);
        assert!(app.progress.apu.water_l > water + 0.1 && app.facility.battery_wh > 300.0);
        assert!(app.card.as_ref().is_some_and(|c| c.title == "Nobody needed you"));
        assert!(!app.progress.printed, "the player hasn't printed anything");
        assert!(app.progress.strips.len() == crate::recorder::KEEP && app.progress.strips.last().unwrap().title == crate::rest::STRIP);
        app.card = None;
        wait(&mut app, 2.0);
        assert!(has_entry(&app, "bunk") && !has_entry(&app, "slowly"));
        assert!(app.progress.medals.iter().any(|m| m == "rest"));
        app.execute_command("REST");
        assert!(!app.progress.rest.is_asleep(), "tired again at once");

        // The clock keeps what was slept; the Sun of a loaded game is the real one.
        app.save_state_json(&path);
        let clock = app.clock_sec();
        app.load_state_json(&path);
        fs::remove_file(&path).unwrap();
        assert!((app.clock_sec() - clock).abs() < 1.0 && !app.truth.sun_slept);
        assert!((app.truth.sun_time() - unix_now()).abs() < 5.0);

        // With company, twice. Only the last night's paper is kept, unless it is pinned up.
        app.progress.message.ending = Some(Ending::Listen);
        app.progress.sixth = crate::sixth::Sixth::at(crate::sixth::Stage::Done);
        for night in 1..=2 {
            assert!(!has_entry(&app, "slowly"));
            app.card = None;
            app.progress.rest.tired(app.progress.played_sec);
            app.execute_command("REST");
            assert!(app.progress.rest.is_asleep(), "{night}");
            app.wake_up();
            assert!(app.card.as_ref().unwrap().body.iter().any(|b| b.contains("six small marks")));
            let papers = app.progress.strips.iter().filter(|s| s.title == crate::rest::STRIP).count();
            assert_eq!(papers, 1);
            app.card = None;
            wait(&mut app, 2.0);
        }
        assert!(has_entry(&app, "slowly"));
    }

    #[test]
    fn test_time_shows_by_the_bunk_and_in_the_letters() {
        use crate::shelf::Bean;
        let mut app = quiet_app("shelf");
        app.tutorial.active = false;
        assert!(app.bean() == Bean::Soup && crate::station::tests::everything(&app).contains("MEANT FOR SOUP"));
        app.progress.played_sec = 700.0;
        wait(&mut app, 0.2);
        assert_eq!(app.bean(), Bean::Soil);
        // A shift and a night, over and over. Each thing is told once, and none before it is there to see.
        let mut told = Vec::new();
        for night in 1..=20 {
            app.card = None;
            app.progress.played_sec += 600.0;
            app.progress.rest.tired(app.progress.played_sec);
            app.execute_command("REST");
            assert!(app.progress.rest.is_asleep(), "{night}");
            app.wake_up();
            told.push(app.card.as_ref().unwrap().title.clone());
            crate::station::tests::everything(&app);
        }
        let on = |title: &str| told.iter().position(|t| t == title).unwrap_or_else(|| panic!("{title}: {told:?}"));
        assert!(on("Something green") < on("No bees") && on("No bees") < on("Not for soup"));
        assert!(on("Something green") <= 2 && on("No bees") >= 5 && on("Not for soup") >= 10, "{told:?}");
        app.card = None;
        wait(&mut app, 2.0);
        assert!(has_entry(&app, "bean") && has_line(&app, "come up in the tin"));
        assert!(app.bean() == Bean::Pods && crate::station::tests::everything(&app).contains("5, FROM 1"));

        // The tin keeps its days in a save. In one from before there was a tin, the bean starts now.
        let path = temp_file("shelf.json");
        let json = app.state_json().unwrap();
        fs::write(&path, &json).unwrap();
        app.load_state_json(path.to_str().unwrap());
        assert_eq!(app.bean(), Bean::Pods);
        let mut old: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(old["progress"]["rest"].as_object_mut().unwrap().remove("planted").is_some());
        fs::write(&path, old.to_string()).unwrap();
        app.load_state_json(path.to_str().unwrap());
        fs::remove_file(&path).unwrap();
        wait(&mut app, 0.2);
        assert_eq!(app.bean(), Bean::Soil);

        // Pia's tooth goes in the log once the letter has been read.
        app.progress.letters.received = vec![Default::default(); 3];
        wait(&mut app, 1.5);
        assert!(!has_line(&app, "a tooth"));
        app.progress.letters.received[2].read = true;
        wait(&mut app, 1.5);
        assert!(has_line(&app, "a tooth"));
    }

    #[test]
    fn test_a_drawer_from_before_the_ninth_still_opens() {
        let old = serde_json::json!({"taped": 5, "slid": [0.0, 4.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], "left_out": [false, false, false, true, false, false, false, false]});
        let mut app = quiet_app("deep");
        app.progress.core = serde_json::from_value(old).unwrap();
        wait(&mut app, 1.0);
        app.execute_command("DEEP SLIDE 7 5");
        assert_eq!(app.progress.core.state(1), (4.0, false, false));
        assert_eq!(app.progress.core.state(6).0, 5.0);
        assert!(app.progress.core.state(3).1);
    }

    #[test]
    fn test_a_line_is_driven_and_what_is_under_it_measured() {
        let mut app = quiet_app("line");
        app.tutorial.active = false;
        let ctx = theme::context();
        app.execute_command("DEPTH 2");
        assert_eq!(app.progress.soundings.count(), 0);
        app.execute_command("ROVER GOTO 200 0");
        wait(&mut app, 8.0);
        app.execute_command("ROVER LINE");
        assert!(app.progress.soundings.open && app.inst.mode == InstrumentMode::RoverTelemetry);
        wait(&mut app, 5.0);
        draw_frames(&mut app, &ctx, 2);
        app.execute_command("DEPTH 3.6");
        assert_eq!(app.progress.soundings.count(), 0, "read before it was finished");
        // Sent away in the middle, he leaves the line.
        app.execute_command("ROVER GOTO 200 80");
        wait(&mut app, 0.1);
        assert!(!app.progress.soundings.has_line());
        draw_frames(&mut app, &ctx, 2);
        wait(&mut app, 8.0);

        app.execute_command("ROVER LINE");
        run_until(&mut app, "the end of the line", 40.0, |a| log_count(a, "LINE DONE") == 1);
        let path = temp_file("line-save.json");
        app.save_state_json(path.to_str().unwrap());
        app.load_state_json(path.to_str().unwrap());
        fs::remove_file(&path).unwrap();
        app.switch_mode(InstrumentMode::RoverTelemetry);
        draw_frames(&mut app, &ctx, 2);
        click_on(&mut app, &ctx, "SEE THE LINE");
        click_at(&mut app, &ctx, Pos2::new(640.0, 360.0));
        draw_frames(&mut app, &ctx, 2);
        let deep = app.progress.soundings.answer();
        for wrong in ["0", "NAN", "-1", "9", "ABC"] {
            app.execute_command(&format!("DEPTH {wrong}"));
        }
        app.execute_command(&format!("DEPTH {}", deep * 2.0));
        assert_eq!(app.progress.soundings.count(), 0);
        for _ in 0..2 {
            app.execute_command(&format!("DEPTH {deep}"));
            app.execute_command("DEPTH 3.5");
        }
        assert_eq!((app.progress.soundings.stones.len(), app.progress.soundings.layer), (1, true));
        app.card = None;
        wait(&mut app, 2.0);
        assert!(has_medal(&app, "under") && has_entry(&app, "under") && has_line(&app, "a stone nobody"));
        assert!(knows(&app, "AN OLDER FLOOR | 3.5 m") && knows(&app, "STONE AT") && knows(&app, "NOBODY ELSE HAS"));

        // The plate throws everything back, until the last chapter is over.
        app.execute_command("ROVER GOTO 110 -500");
        run_until(&mut app, "the plate", 60.0, |a| finds::distance(a.rover.pos_m, crate::sixth::footing()) < 30.0);
        wait(&mut app, 2.0);
        app.execute_command("ROVER LINE");
        assert_eq!(log_count(&app, "THROWS EVERYTHING BACK"), 1);
        app.progress.ninth = crate::ninth::Ninth::at(crate::ninth::Stage::Done);
        app.card = None;
        wait(&mut app, 1.0);
        assert_eq!(log_count(&app, "KEEPS LOOKING TOWARD THE PLATE"), 1);
        app.progress.seventh.off[crate::seventh::RADAR] = true;
        app.execute_command("ROVER LINE");
        assert_eq!(log_count(&app, "SWITCHED OFF"), 1);
        app.execute_command("WAKE ALL");
        // Coming across something on the way doesn't end the line.
        app.progress.finds.retain(|id| id != "footing");
        app.execute_command("ROVER LINE");
        run_until(&mut app, "the second line", 40.0, |a| log_count(a, "LINE DONE") == 2);
        app.execute_command("DEPTH 0.92");
        assert!(knows(&app, "THE NEXT STEP DOWN | 0.9 m"));
        assert!(app.progress.soundings.steps && app.card.is_some());
        assert_eq!(app.rover.target_m, [40.0, -40.0]);
        app.card = None;
        wait(&mut app, 2.0);
        assert!(has_medal(&app, "stairs") && has_entry(&app, "stairs"));
    }

    #[test]
    fn test_the_earth_is_taped_and_measured_like_a_stranger() {
        use crate::stranger::Home;
        let mut app = night_app(3);
        app.progress.played_sec = 340.0;
        wait(&mut app, 61.0);
        app.execute_command("EARTH");
        assert!(!app.progress.stranger.open && !app.progress.stranger.has_tape(), "taped before chapter 4");

        let mut app = quiet_app("earth");
        app.tutorial.active = false;
        let ctx = theme::context();
        let showing = |app: &mut LunarTerminalApp| {
            app.progress.played_sec = (app.progress.played_sec / 400.0).floor() * 400.0 + 340.0;
            wait(app, 61.0);
        };
        showing(&mut app);
        assert!(log_count(&app, "ONE MORE SHOWING") == 1);
        app.execute_command("EARTH FOLD 24.84");
        assert_eq!(app.progress.stranger.found(), 0, "measured from one showing");
        // The first is still there after a save.
        let path = temp_file("earth-save.json");
        app.save_state_json(path.to_str().unwrap());
        app.load_state_json(path.to_str().unwrap());
        fs::remove_file(&path).unwrap();
        showing(&mut app);
        assert!(app.earth_can_be_read());

        app.execute_command("EARTH");
        assert!(app.shows_earth_tape());
        draw_frames(&mut app, &ctx, 2);
        for wrong in ["FOLD 23", "FOLD", "FOLD NAN", "GAP 15.4", "ANSWER YES", "ANSWER", "HELLO"] {
            app.execute_command(&format!("EARTH {wrong}"));
            assert_eq!((app.progress.stranger.found(), app.progress.stranger.answer), (0, None), "{wrong}");
        }
        app.execute_command("EARTH FOLD 24");
        assert!(knows(&app, "KEEPS HOURS | 24.00 h | 24.00 h | SPOT ON") && !knows(&app, "THE LAND"));
        assert!(app.progress.stranger.hours && !app.progress.stranger.land);
        app.execute_command("EARTH FOLD 24.8");
        assert!(knows(&app, "THE LAND COMES ROUND | 24.80 h | 24.84 h | 0.2% OUT"));
        assert!(app.progress.stranger.land);
        for wrong in ["9", "5.8", "24.5"] {
            app.execute_command(&format!("EARTH GAP {wrong}"));
            assert!(!app.progress.stranger.gap, "{wrong}");
        }
        // The picture itself can be clicked: right of the middle is the Pacific.
        draw_frames(&mut app, &ctx, 2);
        click_at(&mut app, &ctx, Pos2::new(706.0, 330.0));
        assert!(app.progress.stranger.gap, "{:?}", app.logs.back());
        app.execute_command("PRINT");
        assert!(app.progress.strips.iter().any(|s| s.title == "THE EARTH, FOLDED"));
        app.card = None;
        app.execute_command("EARTH");
        draw_frames(&mut app, &ctx, 2);
        click_on(&mut app, &ctx, "KNOCK AND SEE");
        assert_eq!(app.progress.stranger.answer, Some(Home::Knock));
        app.card = None;
        wait(&mut app, 2.0);
        assert!(has_medal(&app, "neighbour") && has_entry(&app, "neighbour") && !has_entry(&app, "goingby"));
        assert!(has_line(&app, "a report on a neighbour"));
        app.switch_mode(InstrumentMode::VlfRadioArray);
        assert!(!app.shows_earth_tape(), "F1 doesn't lead back to the sky");
        draw_frames(&mut app, &ctx, 2);
    }

    #[test]
    fn test_a_storm_on_jupiter_counts_only_when_it_was_forecast() {
        use crate::jupiter::{storm, tests::storms, REGIONS};
        let mut app = night_app(2);
        let all = storms(3000.0);
        // Two storms long enough to hear, with time to turn the array before the first
        let good: Vec<_> = all.iter().filter(|(start, length, _)| *start > 60.0 && *length > 12.0).take(2).copied().collect();
        app.execute_command("JUPITER");
        assert!(app.inst.mode == InstrumentMode::PulsarAtlas);
        app.progress.played_sec = good[0].0 - 45.0;
        wait(&mut app, 44.0);
        let calm = app.waterfall_history.iter().map(|row| row[92]).fold(f32::MIN, f32::max);
        wait(&mut app, 12.0);
        assert!(storm(app.progress.played_sec).is_some());
        let loud = app.waterfall_history.iter().map(|row| row[92]).fold(f32::MIN, f32::max);
        assert!(loud > calm + 4.0, "nothing to see: {calm} then {loud}");
        assert_eq!(log_count(&app, "NOBODY FORECAST IT"), 1);
        assert!(app.progress.jupiter.recorded.is_empty());

        // A wrong forecast lapses, and one too soon is refused.
        app.progress.played_sec = good[1].0 - 100.0;
        app.execute_command("FORECAST 5");
        assert!(app.progress.jupiter.forecast.is_none());
        app.execute_command("FORECAST 30");
        wait(&mut app, 45.0);
        assert_eq!(log_count(&app, "NO STORM BEGAN"), 1);

        let left = good[1].0 - app.progress.played_sec;
        app.execute_command(&format!("FORECAST {:.0}", left + 6.0));
        app.card = None;
        wait(&mut app, left as f32 + 9.0);
        app.update_jupiter(-1.0);
        assert_eq!(app.progress.jupiter.recorded, [REGIONS[good[1].2].name]);
        assert!(app.card.take().is_some_and(|c| c.title == REGIONS[good[1].2].name));
        assert!(has_medal(&app, "jove") && has_entry(&app, "jove"));
        let ctx = theme::context();
        draw_frames(&mut app, &ctx, 2);
        // A pulsar picked afterwards gets its own page back.
        app.execute_command("SURVEY B1919+21");
        draw_frames(&mut app, &ctx, 2);
        assert_eq!(app.atlas_pick, 0);
    }

    #[test]
    fn test_print_puts_every_trace_on_paper_and_keeps_the_pinned_ones() {
        use crate::recorder::KEEP;
        let mut app = quiet_app("knock");
        app.progress.message.read[0] = true;
        run_until(&mut app, "the last tap", 45.0, |a| log_count(a, "ONE TAP") == 6);
        wait(&mut app, 1.0);
        app.switch_mode(InstrumentMode::Seismometer);
        app.execute_command("PRINT");
        // The gaps can be measured on the strip.
        let trace = app.progress.strips[0].trace();
        let rest = trace[0];
        for before_last in [28, 26, 23, 18, 11, 0] {
            let at = trace.len() - 11 - before_last * 10;
            let peak = trace[at - 3..(at + 4).min(trace.len())].iter().fold(0.0_f32, |m, v| m.max(v - rest));
            assert!(peak > 0.25, "no tap {before_last} s before the last: {peak}");
        }
        app.progress.strips[0].pinned = true;

        for mode in [
            InstrumentMode::VlfRadioArray,
            InstrumentMode::TransitPhotometer,
            InstrumentMode::PolarizationScope,
            InstrumentMode::Cosmology21Cm,
            InstrumentMode::PulsarAtlas,
        ] {
            app.switch_mode(mode);
            let before = app.progress.strips.len();
            app.execute_command("PRINT");
            assert_eq!(app.progress.strips.len(), before + 1);
        }
        app.switch_mode(InstrumentMode::FrameInspector);
        app.execute_command("PRINT");
        assert_eq!(log_count(&app, "NOTHING ON THIS SCREEN"), 1);
        app.switch_mode(InstrumentMode::VlfRadioArray);
        for _ in 0..KEEP {
            app.execute_command("PRINT");
        }
        assert_eq!(app.progress.strips.len(), KEEP);
        assert!(app.progress.strips[0].pinned && app.progress.strips[0].title == "VAULT NORTH");
        wait(&mut app, 0.1);
        assert!(has_entry(&app, "recorder"));
        app.archive_tab = ArchiveTab::Strips;
        app.switch_mode(InstrumentMode::Archive);
        draw_frames(&mut app, &theme::context(), 2);
    }

    #[test]
    fn test_chapter_six_can_be_played_to_its_end() {
        use crate::recorder::Mark;
        use crate::sixth::Stage;
        let mut app = offline_app_with(random_anomaly(3));
        app.truth.mission_time_sec = noon_and_midnight().1;
        app.campaign.chapter = 5;
        app.campaign.chapter_completed = [true; 4];
        app.progress.cards_seen = 5;
        app.anomaly.stage = 2;
        app.progress.message.read = [true; message::PAGE_COUNT];
        app.progress.message.received = [9999.0; message::PAGE_COUNT];
        app.choose_ending(Ending::Listen);
        app.card = None;
        wait(&mut app, 5.0);
        assert_eq!(app.progress.sixth.stage, Stage::Waiting, "it came at once");
        app.progress.played_sec += 420.0;
        let stage = |s: Stage| move |a: &LunarTerminalApp| a.progress.sixth.stage == s;
        run_until(&mut app, "the knocking", 200.0, stage(Stage::Knocking));
        assert!(app.card.take().is_some_and(|c| c.title == "Company"));
        assert!(app.objectives()[0].0.contains("KNOCK"));
        let ctx = theme::context();
        app.switch_mode(InstrumentMode::Seismometer);
        draw_frames(&mut app, &ctx, 2);

        // Knocking at the wrong time only starts it again, and it repeats by itself.
        run_until(&mut app, "six taps", 60.0, |a| log_count(a, "ONE TAP") == 6);
        app.execute_command("KNOCK");
        assert_eq!((app.progress.sixth.stage, app.progress.sixth.misses), (Stage::Knocking, 1));
        run_until(&mut app, "two more rounds", 200.0, |a| log_count(a, "ONE TAP") == 18);

        // Saved in the middle, it goes on.
        let path = temp_file("sixth.json");
        fs::write(&path, app.state_json().unwrap()).unwrap();
        app.load_state_json(path.to_str().unwrap());
        assert!(newest_save(&[path.clone()]).unwrap().1.contains("Chapter 6: Company"));
        fs::remove_file(&path).unwrap();
        let due = app.progress.sixth.answer_due();
        run_until(&mut app, "the right moment", 60.0, |a| a.truth.mission_time_sec >= due - 0.5);
        app.execute_command("KNOCK");
        assert_eq!(app.progress.sixth.stage, Stage::Footing);
        assert_eq!(log_count(&app, "NODE 5 OK"), 1);
        app.card = None;

        app.execute_command("ROVER GOTO 110 -500");
        for _ in 0..(90 * 30) {
            app.update_simulation(1.0 / 30.0);
            // The footing itself may be a new find, with a card of its own.
            if app.progress.sixth.stage == Stage::Footing {
                app.card = None;
            }
        }
        assert_eq!(app.progress.sixth.stage, Stage::Print);
        assert!(app.card.take().is_some_and(|c| c.title == "It fits"));
        assert_eq!(app.progress.strips.last().unwrap().mark, Mark::Wren);
        app.switch_mode(InstrumentMode::RoverTelemetry);
        draw_frames(&mut app, &ctx, 2);

        // Only a fold of the patch will do.
        app.switch_mode(InstrumentMode::VlfRadioArray);
        app.execute_command("PRINT");
        assert_eq!(app.progress.sixth.stage, Stage::Print);
        app.aim_at_anomaly();
        run_until(&mut app, "the patch", 240.0, |a| a.locked_target() == Some(crate::timing::ANOMALY));
        wait(&mut app, 20.0);
        assert!(app.fold.is_locked(), "the echo broke the lock");
        app.execute_command("PRINT");
        assert_eq!(app.progress.sixth.stage, Stage::Compare);

        // The echo is on the paper, where it should be.
        let strip = app.progress.strips.last().unwrap().clone();
        let (trace, turn) = (strip.trace(), 128);
        let near = |at: f32| (0..8).map(|k| trace[((at * turn as f32) as usize + k + turn - 4) % turn]).sum::<f32>() / 8.0;
        let (echo, empty) = (near(strip.tall_peak() + crate::sixth::ECHO_NOW), near(strip.tall_peak() + 0.6));
        assert!(echo > empty + 0.15, "echo {echo}, nothing {empty}");

        app.archive_tab = ArchiveTab::Strips;
        app.switch_mode(InstrumentMode::Archive);
        draw_frames(&mut app, &ctx, 3);
        assert_eq!(app.progress.sixth.stage, Stage::Compare, "it lined itself up");
        let peak = |a: &LunarTerminalApp, mark| a.progress.strips.iter().find(|s| s.mark == mark).unwrap().tall_peak();
        let by = (peak(&app, Mark::Tonight) - peak(&app, Mark::Wren)) / 2.0;
        app.progress.strips.iter_mut().find(|s| s.mark == Mark::Wren).unwrap().shift += by;
        draw_frames(&mut app, &ctx, 1);
        assert_eq!(app.progress.sixth.stage, Stage::Done);
        wait(&mut app, 0.1);
        assert!(has_medal(&app, "company") && has_entry(&app, "company") && has_entry(&app, "sparemast"));
        assert!(app.objectives().len() > 1, "free observing did not come back");
        app.roll_call(false);
        assert_eq!(log_count(&app, "NODE 4 OK. NODE 5 OK"), 2);
    }

    #[test]
    fn test_chapter_six_waits_for_the_second_letter_after_an_answer() {
        use crate::sixth::Stage;
        let mut app = night_app(5);
        app.campaign.campaign_complete = true;
        app.progress.message.ending = Some(Ending::Answer);
        app.progress.played_sec = 5000.0;
        wait(&mut app, 1.0);
        assert!(app.progress.sixth.due_at.is_none());
        app.progress.message.second.read = true;
        wait(&mut app, 1.0);
        assert!(app.progress.sixth.due_at.is_some_and(|t| t > app.progress.played_sec + 100.0));
        assert_eq!(app.progress.sixth.stage, Stage::Waiting);
    }

    #[test]
    fn test_chapters_seven_and_eight_can_be_played_to_their_end() {
        use crate::recorder::Mark;
        use crate::seventh::{Stage, DAY, LINES};
        let mut app = night_app(5);
        app.tutorial.active = false;
        app.campaign.campaign_complete = true;
        app.anomaly.stage = 2;
        app.progress.message.read = [true; message::PAGE_COUNT];
        app.progress.message.received = [9999.0; message::PAGE_COUNT];
        app.progress.message.ending = Some(Ending::Listen);
        app.progress.incidents = crate::incidents::Incidents::only_left("none");
        app.progress.sixth = crate::sixth::Sixth::at(crate::sixth::Stage::Done);
        app.execute_command("STANDBY RELAY");
        assert!(!app.is_off(crate::seventh::RELAY), "switched off before there was a reason");

        // Nothing was ever sent, and the second letter comes all the same.
        wait(&mut app, 1.0);
        assert!(app.progress.message.second.due_at.is_some());
        app.progress.played_sec += 1000.0;
        run_until(&mut app, "the second letter", 200.0, |a| a.progress.message.second.announced);
        assert!(app.card.take().is_some_and(|c| c.title == "It has more to say"));
        app.progress.message.second.read = true;
        app.progress.message.second.received = app.duet.stream.len() as _;
        assert!(app.objectives().iter().any(|o| o.0.contains("KNOCK")));

        // The first answer takes thirteen seconds as ever, and the next one eleven.
        for (answers, early, late) in [(1, 12.0, 2.0), (2, 10.0, 2.0)] {
            app.progress.sixth.rest_is_over();
            run_until(&mut app, "the Earth to rise", 400.0, |a| a.earth_leak() > 0.0);
            run_until(&mut app, "quiet", 200.0, |a| a.is_quiet() && !a.facility.transmitting);
            app.card = None;
            app.execute_command("KNOCK");
            wait(&mut app, early);
            assert_eq!(app.progress.sixth.answers, answers - 1, "it came early");
            wait(&mut app, late);
            assert_eq!(app.progress.sixth.answers, answers);
        }
        run_until(&mut app, "chapter 7", 20.0, |a| a.progress.seventh.stage == Stage::Map);
        assert!(app.card.take().is_some_and(|c| c.title == "Eleven"));
        let ctx = theme::context();
        app.switch_mode(InstrumentMode::Decoder);
        draw_frames(&mut app, &ctx, 2);

        for (n, line) in LINES.iter().enumerate() {
            let star = pulsars::find(line.star).unwrap();
            app.execute_command(&format!("SLEW {:.2} {:.2}", star.ra_deg, star.dec_deg));
            app.switch_mode(InstrumentMode::VlfRadioArray);
            // At our own number it stands straight and proves nothing.
            app.execute_command(&format!("FOLD {:.4}", star.period_sec));
            run_until(&mut app, "a lock at our number", 120.0, |a| a.locked_target() == Some(line.star));
            app.execute_command("PRINT");
            assert_eq!(app.progress.strips.iter().filter(|s| s.mark == Mark::Line).count(), n);
            app.execute_command(&format!("FOLD {:.4}", line.period_sec));
            run_until(&mut app, "a lock at theirs", 120.0, |a| a.locked_target() == Some(line.star));
            app.execute_command("PRINT");
            assert_eq!(app.progress.strips.iter().filter(|s| s.mark == Mark::Line).count(), n + 1);
            app.card = None;
            app.archive_tab = ArchiveTab::Strips;
            app.switch_mode(InstrumentMode::Archive);
            for (day, stood) in [(0, n), (DAY - 1, n), (DAY, n + 1)] {
                app.progress.seventh.day = day;
                draw_frames(&mut app, &ctx, 1);
                assert_eq!(app.progress.seventh.stood.len(), stood, "{} on day {day}", line.star);
            }
        }
        assert_eq!(app.progress.seventh.stage, Stage::Dated);
        assert!(app.card.take().is_some_and(|c| c.title == "It was never their address"));

        // Saved between the chapters, it goes on.
        let path = temp_file("seventh.json");
        fs::write(&path, app.state_json().unwrap()).unwrap();
        app.load_state_json(path.to_str().unwrap());
        assert!(newest_save(&[path.clone()]).unwrap().1.contains("Chapter 8: Everything Off"));
        fs::remove_file(&path).unwrap();

        run_until(&mut app, "Earth", 900.0, |a| a.progress.seventh.stage == Stage::Asked);
        app.card = None;
        app.execute_command("DECRYPT");
        app.execute_command("REPLY LAMBDA-13");
        run_until(&mut app, "the reply to go", 900.0, |a| a.progress.seventh.stage == Stage::Hum);
        app.execute_command("STANDBY RELAY");
        assert!(!app.is_off(crate::seventh::RELAY), "the last post was not read");
        app.execute_command("LETTERS");
        for n in 0..2 {
            app.letter_open = crate::letters::tests::COUNT + n;
            draw_frames(&mut app, &ctx, 2);
        }
        app.execute_command("STANDBY TOASTER");
        app.switch_mode(InstrumentMode::BlindSearchMatrix);
        for thing in crate::seventh::THINGS {
            assert_eq!(app.progress.seventh.stage, Stage::Hum);
            app.execute_command(&format!("STANDBY {thing}"));
            draw_frames(&mut app, &ctx, 2);
        }
        assert_eq!(app.progress.seventh.stage, Stage::Quiet);
        app.card = None;
        wait(&mut app, 0.1);
        for id in ["date", "hum"] {
            assert!(has_medal(&app, id), "{id}");
        }
        for id in ["address", "held", "humming"] {
            assert!(has_entry(&app, id), "{id}");
        }
        app.execute_command("WAKE ALL");
        assert_eq!(app.progress.seventh.off, [false; 4]);
    }

    #[test]
    fn test_chapters_nine_and_ten_can_be_played_to_their_end() {
        use crate::ninth::{Stage, ORDER};
        let mut app = night_app(5);
        app.tutorial.active = false;
        app.campaign.campaign_complete = true;
        app.anomaly.stage = 2;
        app.progress.message.read = [true; message::PAGE_COUNT];
        app.progress.message.received = [9999.0; message::PAGE_COUNT];
        app.progress.message.ending = Some(Ending::Listen);
        app.progress.message.second.announced = true;
        app.progress.message.second.read = true;
        app.progress.message.second.received = app.duet.stream.len() as _;
        app.progress.incidents = crate::incidents::Incidents::only_left("none");
        app.progress.sixth = crate::sixth::Sixth::at(crate::sixth::Stage::Done);
        app.progress.finds = finds::FINDS.iter().map(|f| f.id.to_string()).collect();
        app.last_post();
        app.progress.seventh = crate::seventh::Seventh::at(crate::seventh::Stage::Quiet);
        let ctx = theme::context();
        app.execute_command("LETTERS");
        for n in 0..2 {
            app.letter_open = crate::letters::tests::COUNT + n;
            draw_frames(&mut app, &ctx, 1);
        }
        let stage = |s: Stage| move |a: &LunarTerminalApp| a.progress.ninth.stage == s;
        app.execute_command("OPEN");
        app.execute_command("ROVER LIFT");
        assert_eq!(app.progress.ninth.stage, Stage::Waiting);
        run_until(&mut app, "chapter 9", 200.0, stage(Stage::Alone));
        assert!(app.card.take().is_some_and(|c| c.title == "The Step"));
        assert_eq!(app.answer_sec(), 5.0);

        // An old save may have the station switched on again. Then nobody comes.
        app.execute_command("SLEW 53.24 54.57");
        app.execute_command("FOLD 0.7145");
        app.switch_mode(InstrumentMode::VlfRadioArray);
        wait(&mut app, 90.0);
        assert_eq!(app.progress.ninth.stage, Stage::Alone);
        assert!(app.hint().contains("STANDBY RELAY"));
        for thing in crate::seventh::THINGS {
            app.execute_command(&format!("STANDBY {thing}"));
        }
        run_until(&mut app, "the shadow", 300.0, stage(Stage::Shadow));
        let flux = |a: &LunarTerminalApp| a.truth.sources[0].flux_jy;
        run_until(&mut app, "the star to go out", 15.0, |a| flux(a) == 0.0);
        assert!(app.progress.ninth.hiss() < 0.7);

        // Saved in the middle of it, it goes on.
        let path = temp_file("ninth.json");
        fs::write(&path, app.state_json().unwrap()).unwrap();
        app.load_state_json(path.to_str().unwrap());
        assert!(newest_save(&[path.clone()]).unwrap().1.contains("Chapter 9: The Step"));
        run_until(&mut app, "the star to come back", 40.0, stage(Stage::Passed));
        assert_eq!(flux(&app), 4.8);
        app.card = None;

        app.switch_mode(InstrumentMode::Seismometer);
        app.execute_command("PRINT");
        assert_eq!(app.progress.ninth.stage, Stage::Passed, "the ground has no star in it");
        app.switch_mode(InstrumentMode::VlfRadioArray);
        app.execute_command("PRINT");
        assert_eq!(app.progress.ninth.stage, Stage::Order);
        app.archive_tab = ArchiveTab::Strips;
        app.switch_mode(InstrumentMode::Archive);
        draw_frames(&mut app, &ctx, 2);
        assert_eq!(app.progress.ninth.stage, Stage::Order, "they were in order from the start");

        // Node 2 is dragged to the top with the mouse, and then the two under it are swapped.
        for (name, to) in [("NODE 2", "NODE 0"), ("NODE 1", "NODE 0")] {
            drag(&mut app, &ctx, name, to);
        }
        assert_eq!(app.progress.ninth.order, ORDER);
        assert_eq!(app.progress.ninth.stage, Stage::Letter);
        app.card = None;
        assert!(app.progress.letters.unread());
        wait(&mut app, 0.5);
        assert_eq!(app.progress.ninth.stage, Stage::Letter);
        app.execute_command("LETTERS");
        draw_frames(&mut app, &ctx, 2);
        run_until(&mut app, "the page to be read", 5.0, stage(Stage::Lift));

        app.execute_command("ROVER LIFT");
        wait(&mut app, 1.0);
        assert!(app.progress.sixth.has_mast(), "lifted from afar");
        app.execute_command("ROVER GOTO 110 -500");
        run_until(&mut app, "the footing", 60.0, |a| finds::distance(a.rover.pos_m, crate::sixth::footing()) < 4.5);
        app.execute_command("ROVER LIFT");
        // Called away and sent back
        app.execute_command("ROVER GOTO 0 0");
        wait(&mut app, 20.0);
        assert!(app.progress.sixth.has_mast());
        app.execute_command("ROVER GOTO 110 -500");
        run_until(&mut app, "the footing again", 60.0, |a| finds::distance(a.rover.pos_m, crate::sixth::footing()) < 4.5);
        app.execute_command("ROVER LIFT");
        app.switch_mode(InstrumentMode::RoverTelemetry);
        run_until(&mut app, "chapter 10", 60.0, stage(Stage::Last));
        assert!(!app.progress.sixth.has_mast());
        assert!(app.card.take().is_some_and(|c| c.title == "Somebody Patient"));
        assert_eq!(app.answer_sec(), 2.0);

        app.aim_at_anomaly();
        wait(&mut app, 60.0);
        assert_eq!(app.progress.ninth.stage, Stage::Last, "it came without F2");
        app.switch_mode(InstrumentMode::Seismometer);
        run_until(&mut app, "the hush", 300.0, stage(Stage::Hush));
        app.execute_command("OPEN");
        assert_eq!(app.progress.ninth.stage, Stage::Hush);
        app.execute_command("SLEW 53.24 54.57");
        run_until(&mut app, "the tap", 30.0, stage(Stage::Door));
        assert!(app.truth.sources.is_empty());

        // The silence is in the save as well, and a knock is not an answer to it.
        fs::write(&path, app.state_json().unwrap()).unwrap();
        app.load_state_json(path.to_str().unwrap());
        fs::remove_file(&path).unwrap();
        assert!(app.truth.sources.is_empty());
        let answers = app.progress.sixth.answers;
        app.execute_command("KNOCK");
        wait(&mut app, 20.0);
        assert_eq!((app.progress.ninth.stage, app.progress.sixth.answers), (Stage::Door, answers));
        for mode in [InstrumentMode::VlfRadioArray, InstrumentMode::BlindSearchMatrix, InstrumentMode::InterferometerUv, InstrumentMode::Seismometer] {
            app.switch_mode(mode);
            draw_frames(&mut app, &ctx, 2);
        }
        assert!(app.hint().contains("INSIDE"));
        app.execute_command("HINT");
        assert!(app.hint().contains("'OPEN'"));
        app.execute_command("OPEN");
        assert!(app.card.take().is_some_and(|c| c.title == "Company" && c.body[2].contains("chair")));
        assert_eq!(app.truth.sources.len(), 3);

        // Nothing comes until the relay is on.
        wait(&mut app, 300.0);
        assert_eq!(app.progress.ninth.stage, Stage::Morning);
        app.execute_command("WAKE ALL");
        run_until(&mut app, "the post", 600.0, stage(Stage::Post));
        app.execute_command("LETTERS");
        app.letter_open = crate::letters::tests::COUNT + 3;
        click_on(&mut app, &ctx, "Somebody patient.");
        run_until(&mut app, "the spring", 5.0, stage(Stage::Spring));
        assert!(app.card.take().is_some_and(|c| c.title == "Three mugs"));
        wait(&mut app, 0.1);
        assert_eq!(app.progress.ninth.stage, Stage::Done);
        assert!(app.card.take().is_some_and(|c| c.title == "Straight away"));
        wait(&mut app, 2.0);
        for id in ["step", "door"] {
            assert!(has_medal(&app, id), "{id}");
        }
        for id in ["doorstep", "ladder", "inside", "near"] {
            assert!(has_entry(&app, id), "{id}");
        }
        assert!(has_line(&app, "Company.") && has_line(&app, "Wrote back. 'Somebody patient.'"));
        assert!(app.objectives().len() > 1, "free observing did not come back");
        assert_eq!(app.progress.late_chapters_done(), 5);
    }

    /// Where `text` is written on the screen.
    fn place_of(app: &mut LunarTerminalApp, ctx: &egui::Context, text: &str) -> Pos2 {
        fn find(shape: &egui::Shape, text: &str, out: &mut Option<Pos2>) {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == text => *out = Some(t.visual_bounding_rect().center()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| find(s, text, out)),
                _ => {}
            }
        }
        let mut at = None;
        mouse(app, ctx, vec![]);
        mouse(app, ctx, vec![]).iter().for_each(|s| find(&s.shape, text, &mut at));
        at.unwrap_or_else(|| panic!("{text} is not on the screen"))
    }

    fn mouse(app: &mut LunarTerminalApp, ctx: &egui::Context, events: Vec<egui::Event>) -> Vec<egui::epaint::ClippedShape> {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 760.0))),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| app.draw_frame(ctx)).shapes
    }

    fn click_at(app: &mut LunarTerminalApp, ctx: &egui::Context, at: Pos2) {
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        mouse(app, ctx, vec![egui::Event::PointerMoved(at)]);
        mouse(app, ctx, vec![button(true)]);
        mouse(app, ctx, vec![button(false)]);
        mouse(app, ctx, vec![egui::Event::PointerGone]);
    }

    #[test]
    fn test_the_box_on_shelf_nine_can_be_found_and_its_calls_measured() {
        use crate::station::tests::everything;
        let ctx = theme::context();
        let mut app = night_app(5);
        app.tutorial.active = false;
        app.campaign.campaign_complete = true;
        app.progress.message.ending = Some(Ending::Listen);
        app.progress.incidents = crate::incidents::Incidents::only_left("none");

        // Before chapter 6 there is only a line that doesn't add up.
        app.execute_command("STATION STORES");
        draw_frames(&mut app, &ctx, 2);
        assert!(everything(&app).contains("EMPTY. 1.4 KG"));
        assert!(!app.records_changed());
        app.take_down_the_box();
        assert!(!app.progress.echoes.taken);
        assert!(app.echoes_hint().is_none());

        app.progress.sixth = crate::sixth::Sixth::at(crate::sixth::Stage::Done);
        assert!(app.records_changed());
        wait(&mut app, 1.0);
        let said = |a: &LunarTerminalApp| a.logs.iter().filter(|l| l.contains("SHELF 9 IS EMPTY")).count();
        assert_eq!(said(&app), 1);
        app.execute_command("STATION STORES");
        app.inst.crt_steady = true;
        app.card = None;
        let at = place_of(&mut app, &ctx, "LOOK ON SHELF 9");
        click_at(&mut app, &ctx, at);
        assert!(app.card.take().is_some_and(|c| c.title == "A box marked WIRELESS"));

        // The seconds are written along the top, so any time can be found from two of them.
        let (zero, ten) = (place_of(&mut app, &ctx, "0 s"), place_of(&mut app, &ctx, "10 s"));
        let point = |app: &mut LunarTerminalApp, call: usize, sec: f32| {
            let y = place_of(app, &ctx, &format!("CALL {call}")).y;
            click_at(app, &ctx, Pos2::new(zero.x + (ten.x - zero.x) * sec / 10.0, y));
        };
        point(&mut app, 1, 8.4);
        point(&mut app, 6, 9.7);
        assert_eq!(app.progress.echoes.measured, [false; 6], "static was taken for an echo");
        assert!(!app.notices.is_empty(), "a commendation should be lying over the corner");
        let button = place_of(&mut app, &ctx, "NOTHING");
        click_at(&mut app, &ctx, button);
        assert!(app.progress.echoes.measured[5], "the last NOTHING on the board belongs to the last call");
        for (k, sec) in [3.1, 5.2, 7.0].into_iter().enumerate() {
            point(&mut app, k + 1, sec);
            assert!(app.progress.echoes.measured[k], "call {}", k + 1);
        }

        // Half done, saved, and loaded
        let path = temp_file("echoes.json");
        fs::write(&path, app.state_json().unwrap()).unwrap();
        app.load_state_json(path.to_str().unwrap());
        app.card = None;
        assert!(app.echoes_hint().is_some_and(|h| h.contains("SIX CALLS")));
        app.archive_tab = ArchiveTab::Strips;
        app.switch_mode(InstrumentMode::Archive);
        let at = place_of(&mut app, &ctx, "SIX CALLS, 1928");
        click_at(&mut app, &ctx, at);
        point(&mut app, 4, 11.3);
        assert!(!app.progress.echoes.done);
        point(&mut app, 5, 13.0);
        assert!(app.progress.echoes.done);
        assert!(app.card.take().is_some_and(|c| c.title == "One easier"));
        wait(&mut app, 2.0);
        assert!(has_medal(&app, "calls") && has_entry(&app, "latecalls") && has_entry(&app, "easier"));
        assert!(app.echoes_hint().is_none());
        assert_eq!(said(&app), 1, "it was said twice");

        // A save from before any of this
        let mut json: serde_json::Value = serde_json::from_str(&app.state_json().unwrap()).unwrap();
        let progress = json["progress"].as_object_mut().unwrap();
        progress.remove("echoes").unwrap();
        progress.remove("records").unwrap();
        fs::write(&path, json.to_string()).unwrap();
        app.load_state_json(path.to_str().unwrap());
        fs::remove_file(&path).unwrap();
        assert!(app.box_is_waiting());
    }

    #[test]
    fn test_the_ticking_at_sunrise_can_be_traced_to_the_station() {
        let ctx = theme::context();
        let mut app = night_app(3);
        app.tutorial.active = false;
        wait(&mut app, 1.0);
        app.switch_mode(InstrumentMode::Seismometer);
        app.execute_command("EPICENTER 0 0");
        assert!(!app.progress.creaks.found, "found before it began");
        app.execute_command("SUN DAY");
        wait(&mut app, 10.0);
        assert!(app.creaks_to_find());
        assert!(app.hint().contains("AMBER CIRCLE"));
        app.execute_command("EPICENTER 20 5");
        assert!(!app.progress.creaks.found);

        // Saved in the middle of it, it goes on.
        let path = temp_file("creaks.json");
        fs::write(&path, app.state_json().unwrap()).unwrap();
        app.load_state_json(path.to_str().unwrap());
        fs::remove_file(&path).unwrap();
        assert!(app.creaks_to_find());

        // Between the west and the right-hand vaults, and as far below the north one as the circles say
        app.card = None;
        let north = place_of(&mut app, &ctx, "V-N");
        let west = place_of(&mut app, &ctx, "V-W");
        let km = (west.y - north.y) / 46.0;
        click_at(&mut app, &ctx, Pos2::new(north.x - 14.0, north.y + 5.0 + 32.0 * km));
        assert!(app.progress.creaks.found);
        assert!(app.card.take().is_some_and(|c| c.title == "Only the house" && c.body.len() == 3));
        assert!(!app.creaks_to_find());
        wait(&mut app, 2.0);
        assert!(has_medal(&app, "creaks") && has_entry(&app, "creaks"));

        // The next morning it is only the house.
        app.execute_command("SUN NIGHT");
        wait(&mut app, 1.0);
        app.execute_command("SUN DAY");
        wait(&mut app, 10.0);
        assert!(app.progress.creaks.sounding(app.truth.mission_time_sec) && !app.creaks_to_find());
        assert!(app.logs.iter().any(|l| l.contains("GOOD MORNING")));

        // Not in the guided chapters
        let mut app = night_app(1);
        wait(&mut app, 1.0);
        app.execute_command("SUN DAY");
        wait(&mut app, 10.0);
        assert!(!app.progress.creaks.sounding(app.truth.mission_time_sec));
    }

    #[test]
    fn test_the_station_records_follow_the_story_and_mark_what_changed() {
        use crate::station::tests::everything;
        let ctx = theme::context();
        let mut app = night_app(2);
        app.tutorial.active = false;
        let first = everything(&app);
        assert!(!first.contains("WREN"), "it gives his name away");
        app.execute_command("STATION");
        draw_frames(&mut app, &ctx, 2);
        assert!(app.inst.mode == InstrumentMode::Archive && app.archive_tab == ArchiveTab::Station);
        assert!(!app.records_changed());

        app.progress.finds = finds::FINDS.iter().map(|f| f.id.to_string()).collect();
        assert!(app.records_changed());
        assert!(everything(&app).contains("03 WREN, T."));
        app.inst.crt_steady = true;
        app.execute_command("STATION ROSTER");
        place_of(&mut app, &ctx, &format!("* {:<29}{}", "03 WREN, T.", "OPERATIONS    REASSIGNED"));
        // Read once, it is only a line again.
        app.execute_command("STATION ROSTER");
        place_of(&mut app, &ctx, &format!("  {:<29}{}", "03 WREN, T.", "OPERATIONS    REASSIGNED"));

        app.execute_command("STATION KITCHEN");
        assert!(app.logs.iter().any(|l| l.contains("ERR: USE STATION")));
        // Every stage of the story has lines that fit.
        app.progress.message.ending = Some(Ending::Answer);
        app.progress.message.tape_solved = true;
        app.campaign.chapter = 5;
        for stage in [crate::sixth::Stage::Print, crate::sixth::Stage::Done] {
            app.progress.sixth = crate::sixth::Sixth::at(stage);
            everything(&app);
        }
        for stage in [crate::seventh::Stage::Hum, crate::seventh::Stage::Quiet] {
            app.progress.seventh = crate::seventh::Seventh::at(stage);
            everything(&app);
        }
        app.progress.sixth.lifted = true;
        app.progress.ninth = crate::ninth::Ninth::at(crate::ninth::Stage::Done);
        let last = everything(&app);
        assert!(last.contains("PRESENT") && last.contains("3 COUNTED") && last.contains("FROM THE INSIDE"));
        app.progress.echoes.taken = true;
        app.progress.echoes.done = true;
        everything(&app);
    }

    /// Picks up whatever `name` is written on and puts it where `to` is.
    fn drag(app: &mut LunarTerminalApp, ctx: &egui::Context, name: &str, to: &str) {
        fn find(shape: &egui::Shape, text: &str, out: &mut Option<Pos2>) {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == text => *out = Some(t.visual_bounding_rect().center()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| find(s, text, out)),
                _ => {}
            }
        }
        let mut frame = |events: Vec<egui::Event>| {
            app.card = None;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 760.0))),
                events,
                ..Default::default()
            };
            ctx.run(input, |ctx| app.draw_frame(ctx)).shapes
        };
        frame(vec![]);
        let shapes = frame(vec![]);
        let place = |text: &str| {
            let mut at = None;
            shapes.iter().for_each(|s| find(&s.shape, text, &mut at));
            at.unwrap_or_else(|| panic!("{text} is not on the screen"))
        };
        let (from, to) = (place(name), place(to));
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(vec![egui::Event::PointerMoved(from)]);
        frame(vec![button(from, true)]);
        frame(vec![egui::Event::PointerMoved(from.lerp(to, 0.5))]);
        frame(vec![egui::Event::PointerMoved(to)]);
        frame(vec![button(to, false)]);
        frame(vec![]);
    }

    #[test]
    fn test_the_tube_can_be_another_colour() {
        let mut app = offline_app();
        app.tutorial.active = false;
        let ctx = theme::context();
        let greens = |app: &mut LunarTerminalApp| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 760.0))),
                ..Default::default()
            };
            app.card = None;
            let out = ctx.run(input, |ctx| app.draw_frame(ctx));
            let waterfall = Rect::from_min_max(Pos2::new(400.0, 200.0), Pos2::new(700.0, 500.0));
            out.shapes
                .iter()
                .filter(|s| matches!(&s.shape, egui::Shape::Rect(r) if waterfall.contains_rect(r.rect) && r.fill.g() > r.fill.r() && r.fill.g() > r.fill.b()))
                .count()
        };
        greens(&mut app);
        assert!(greens(&mut app) > 1000);
        for phosphor in [Phosphor::Amber, Phosphor::White] {
            app.inst.crt_phosphor = phosphor;
            assert_eq!(greens(&mut app), 0, "{phosphor:?}");
        }
        // Chosen on the title screen, it holds for the game being loaded; saves without it still load.
        let mut json: serde_json::Value = serde_json::from_str(&offline_app().state_json().unwrap()).unwrap();
        json["inst"].as_object_mut().unwrap().remove("crt_phosphor").unwrap();
        for field in ["jupiter", "strips", "sixth", "printed", "shields", "stranger", "soundings", "core", "apu", "rest", "looks", "air", "shock", "known"] {
            json["progress"].as_object_mut().unwrap().remove(field).unwrap();
        }
        let path = temp_file("phosphor.json");
        fs::write(&path, json.to_string()).unwrap();
        app.load_state_json(path.to_str().unwrap());
        fs::remove_file(&path).unwrap();
        assert_eq!(log_count(&app, "RESTORED"), 1);
        assert_eq!(app.inst.crt_phosphor, Phosphor::White);
    }

    #[test]
    fn test_perdix_and_the_kettle_can_be_heard() {
        let mut app = quiet_app("kettle");
        let level = |a: &LunarTerminalApp| {
            a.set_room_sounds(true);
            (AudioBridge::load_f32(&a.audio_bridge.motor), AudioBridge::load_f32(&a.audio_bridge.kettle))
        };
        assert_eq!(level(&app), (0.0, 0.0));
        wait(&mut app, 90.0);
        assert!((0.3..0.7).contains(&level(&app).1));
        app.execute_command("ROVER GOTO 500 0");
        let near = level(&app).0;
        wait(&mut app, 10.0);
        assert!(level(&app).0 > 0.0 && level(&app).0 < near);
        app.set_room_sounds(false);
        assert_eq!(AudioBridge::load_f32(&app.audio_bridge.motor), 0.0);
    }

    #[test]
    fn test_eight_timed_stars_show_the_gravitational_waves() {
        use crate::ripples::{NEED, PAGE};
        let ctx = theme::context();
        for seed in 0..6 {
            let mut app = offline_app_with(random_anomaly(seed));
            app.tutorial.active = false;
            app.execute_command("COMPARE");
            assert_eq!(app.atlas_pick, PAGE);
            draw_frames(&mut app, &ctx, 2);
            // Any eight stars will do.
            let finish = |app: &mut LunarTerminalApp, k: usize| {
                let name = pulsars::ATLAS[(k * 5 + seed as usize) % pulsars::ATLAS.len()].name;
                app.progress.timing.points.insert(name.into(), vec![0.0; crate::timing::POINTS]);
            };
            (1..NEED).for_each(|k| finish(&mut app, k));
            app.fit_ripples();
            app.claim_ripples();
            assert!(!app.progress.ripples.claimed, "claimed with too few");
            finish(&mut app, NEED);
            assert_eq!(app.star_pairs().len(), NEED * (NEED - 1) / 2);
            (app.progress.ripples.clock, app.progress.ripples.orbit) = (0.0, 0.0);
            app.claim_ripples();
            assert!(!app.progress.ripples.claimed, "claimed with the errors still in");
            draw_frames(&mut app, &ctx, 2);
            app.fit_ripples();
            app.claim_ripples();
            assert!(app.progress.ripples.claimed);
            assert!(app.card.take().is_some_and(|c| c.title == "Slow ripples"));
            wait(&mut app, 0.1);
            assert!(has_medal(&app, "ripples") && has_entry(&app, "ripples") && !has_entry(&app, "unmoved"));
            app.progress.timing.points.insert(crate::timing::ANOMALY.into(), vec![0.0; crate::timing::POINTS]);
            wait(&mut app, 0.1);
            assert!(has_entry(&app, "unmoved"));
        }
    }

    #[test]
    fn test_every_page_of_the_atlas_opens_with_a_click_from_every_other() {
        let mut app = night_app(3);
        wait(&mut app, 1.0);
        app.tutorial.active = false;
        app.card = None;
        app.switch_mode(InstrumentMode::PulsarAtlas);
        let ctx = theme::context();
        let (star, jupiter, together) = (4, pulsars::ATLAS.len(), crate::ripples::PAGE);
        for page in [together, star, together, jupiter, star, jupiter, together] {
            if page == together {
                click_on(&mut app, &ctx, "ALL TOGETHER 0/8");
            } else {
                // The mark is a little below and to the left of its name.
                let name = if page == star { pulsars::ATLAS[star].name } else { "JUPITER" };
                click_by(&mut app, &ctx, name, |r| r.left_center() + Vec2::new(-11.0, 7.0));
            }
            assert_eq!(app.atlas_pick, page);
        }
    }

    #[test]
    fn test_after_chapter_six_a_knock_is_answered_on_quiet_nights() {
        use crate::sixth::{Sixth, Stage, CLOSEST, ECHO_NOW};
        let mut app = night_app(5);
        app.campaign.campaign_complete = true;
        app.progress.incidents = crate::incidents::Incidents::only_left("none");
        app.progress.sixth = Sixth::at(Stage::Done);
        // The Earth is over the rim now and then; start just after it has gone.
        let quiet = |a: &LunarTerminalApp| a.is_quiet() && !a.facility.transmitting;
        let settle = |a: &mut LunarTerminalApp| {
            run_until(a, "the Earth to rise", 400.0, |a| a.earth_leak() > 0.0);
            run_until(a, "quiet", 200.0, quiet);
        };
        settle(&mut app);
        app.execute_command("KNOCK");
        wait(&mut app, 12.0);
        assert_eq!(log_count(&app, "ONE TAP"), 0);
        wait(&mut app, 2.0);
        assert_eq!((log_count(&app, "ONE TAP"), app.progress.sixth.answers), (1, 1));
        assert!(has_entry(&app, "closer") && !has_entry(&app, "near"));
        assert!(app.progress.sixth.echo() < ECHO_NOW);
        // Not again at once
        app.execute_command("KNOCK");
        wait(&mut app, 15.0);
        assert_eq!(app.progress.sixth.answers, 1);
        // Nor by day
        settle(&mut app);
        app.truth.mission_time_sec = noon_and_midnight().0;
        app.execute_command("KNOCK");
        wait(&mut app, 15.0);
        assert_eq!(app.progress.sixth.answers, 1);

        app.progress.sixth.answers = CLOSEST;
        let nearest = app.progress.sixth.echo();
        assert!(nearest > 0.13, "the echo has run into the pulse");
        app.progress.sixth.answers = CLOSEST + 5;
        assert_eq!(app.progress.sixth.echo(), nearest);
        wait(&mut app, 0.1);
        assert!(has_entry(&app, "near"));

        // The title screen knows from the save.
        let path = temp_file("company.json");
        fs::write(&path, app.state_json().unwrap()).unwrap();
        assert_eq!(sixth_in(path.to_str().unwrap()).stage, Stage::Done);
        fs::remove_file(&path).unwrap();
        assert_eq!(sixth_in("/nowhere.json").stage, Stage::Waiting);
    }

    fn has_line(app: &LunarTerminalApp, text: &str) -> bool {
        app.progress.logbook.lines.iter().any(|l| l.text.contains(text))
    }

    #[test]
    fn test_letters_come_one_at_a_time_and_remember_the_replies() {
        use crate::letters::tests::{all_versions, first_reply, COUNT};
        let mut app = offline_app();
        let ctx = theme::context();
        let count = |a: &LunarTerminalApp| a.progress.letters.received.len();
        wait(&mut app, 60.0);
        assert_eq!(count(&app), 0, "a letter before chapter 1 was done");
        app.campaign.chapter_completed[0] = true;
        app.campaign.chapter = 2;
        app.progress.cards_seen = 2;
        app.card = None;
        run_until(&mut app, "the first letter", 400.0, |a| a.progress.letters.received.len() == 1);
        assert!(app.progress.letters.unread() && app.truth.l2_relay_elevation_deg > 0.0);
        app.card = None;
        // The next has its reason, but waits until this one is read.
        app.campaign.chapter_completed[1] = true;
        app.progress.played_sec += 2000.0;
        for _ in 0..(150 * 30) {
            app.update_simulation(1.0 / 30.0);
            app.card = None;
        }
        assert_eq!(count(&app), 1);
        app.execute_command("LETTERS");
        click_on(&mut app, &ctx, first_reply(0));
        assert!(!app.progress.letters.unread());
        assert_eq!(app.progress.letters.received[0].reply, Some(0));
        wait(&mut app, 2.0);
        assert!(has_line(&app, "Wrote back. 'It hisses"));

        // The rest, in a story that has ended. Every other one goes unanswered.
        app.anomaly.stage = 2;
        app.progress.message.read = [true; message::PAGE_COUNT];
        app.progress.message.ending = Some(Ending::Share);
        app.progress.eclipse.seen = 1;
        app.switch_mode(InstrumentMode::VlfRadioArray);
        for n in 1..COUNT {
            if n == COUNT - 1 {
                wait(&mut app, 1.0);
                assert_eq!(count(&app), n, "the last letter came before the eclipse it is about");
                app.progress.eclipse.seen += 1;
            }
            // Its reason is noticed, and then the time passes.
            wait(&mut app, 0.1);
            app.progress.played_sec += 650.0;
            let mut left = 400 * 30;
            while count(&app) == n && left > 0 {
                app.update_simulation(1.0 / 30.0);
                app.card = None;
                left -= 1;
            }
            assert_eq!(count(&app), n + 1, "letter {n} never came");
            app.letter_open = n;
            app.switch_mode(InstrumentMode::Archive);
            draw_frames(&mut app, &ctx, 2);
            if n % 2 == 0 {
                click_on(&mut app, &ctx, first_reply(n));
                assert_eq!(app.progress.letters.received[n].reply, Some(0));
            }
        }
        wait(&mut app, 1.0);
        assert!(has_medal(&app, "letters"));

        let letters = all_versions(&mut app);
        assert!(letters.iter().all(|l| l.ends_with("Ilse") && !l.contains("{}")));
        // Each reply changes the next letter, and one nobody wrote is taken as none.
        for n in 1..COUNT {
            let v = &letters[n * 5..n * 5 + 5];
            assert!((0..4).all(|i| (0..i).all(|j| v[i] != v[j])), "letter {n}");
            assert_eq!(v[0], v[4]);
        }
    }

    #[test]
    fn test_what_is_measured_for_its_own_sake_is_noticed() {
        use crate::letters::tests::{asides, COUNT};
        let mut app = offline_app();
        app.campaign.chapter_completed = [true; 4];
        app.campaign.chapter = 5;
        app.progress.cards_seen = 5;
        app.anomaly.stage = 2;
        app.progress.message.read = [true; message::PAGE_COUNT];
        let before = crate::station::tests::everything(&app);
        let entry = |a: &LunarTerminalApp, id: &str| a.progress.entries.iter().any(|e| e == id);
        wait(&mut app, 1.0);
        let marit = ["names", "lateness", "twist", "street"];
        assert!(marit.iter().all(|id| !entry(&app, id)));

        app.progress.pulsars = crate::pulsars::ATLAS.iter().take(3).map(|p| p.name.to_string()).collect();
        app.progress.planets.push("GJ 1214 b".into());
        app.progress.shields.measured.push("GJ 1214 b".into());
        app.progress.bursts.caught.push(crate::bursts::BURSTS[0].name.into());
        app.progress.timing.points.insert("B1919+21".into(), vec![0.0; crate::timing::POINTS]);
        app.progress.watch.polar_prints = 1;
        app.progress.watch.rim_prints = 1;
        app.progress.storm.ridden = true;
        app.progress.nightly.nights = 1;
        wait(&mut app, 2.0);
        for id in marit {
            assert!(entry(&app, id), "{id}");
        }
        let after = crate::station::tests::everything(&app);
        assert_eq!(before.lines().zip(after.lines()).filter(|(a, b)| a != b).count(), 5);
        assert!(has_line(&app, "the Earth on paper"));

        // One remark to a letter, none twice, and none in the first. The fourth is the last there is a reason for.
        for n in 0..4 {
            wait(&mut app, 0.1);
            app.progress.played_sec += 650.0;
            for _ in 0..(400 * 30) {
                if app.progress.letters.received.len() > n {
                    break;
                }
                app.update_simulation(1.0 / 30.0);
                app.card = None;
            }
            app.progress.letters.received[n].read = true;
        }
        let told: Vec<_> = app.progress.letters.received.iter().map(|r| r.aside.as_str()).collect();
        assert_eq!(told, ["", "burst", "field", "planet"]);
        for (id, text) in asides() {
            for n in 0..COUNT {
                let times = n < 4 && app.progress.letters.received[n].aside == id;
                assert_eq!(crate::letters::body(&app, n).contains(text), times, "{id} in letter {n}");
            }
        }
        // It is still in the letter after a save, and a letter from before there were any has none.
        let json = app.state_json().unwrap();
        let path = temp_file("asides.json");
        fs::write(&path, &json).unwrap();
        let mut back = offline_app();
        back.load_state_json(path.to_str().unwrap());
        assert_eq!(back.progress.letters.received[1].aside, "burst");
        let mut old: serde_json::Value = serde_json::from_str(&json).unwrap();
        for r in old["progress"]["letters"]["received"].as_array_mut().unwrap() {
            r.as_object_mut().unwrap().remove("aside").unwrap();
        }
        fs::write(&path, old.to_string()).unwrap();
        back.load_state_json(path.to_str().unwrap());
        fs::remove_file(&path).unwrap();
        assert_eq!(back.progress.letters.received.len(), 4);
        assert!(back.progress.letters.received.iter().all(|r| r.aside.is_empty()));
    }

    #[test]
    fn test_the_logbook_writes_each_thing_once_and_keeps_the_players_words() {
        let mut app = night_app(3);
        wait(&mut app, 2.0);
        assert!(has_line(&app, "Took over from Marit") && has_line(&app, "Hydrogen"));
        assert!(!has_line(&app, "ticks every"));
        app.progress.pulsars.push("B1919+21".into());
        app.progress.planets.push("GJ 1214 b".into());
        app.execute_command("log  Marit was right about the Hiss.");
        app.progress.storm.count = 1;
        app.progress.storm.phase = crate::weather::Phase::Raging;
        app.progress.storm.left_sec = 20.0;
        app.progress.storm.next_at = 1e9;
        wait(&mut app, 1.5);
        assert!(!has_line(&app, "Proton storm"), "written before it was over");
        wait(&mut app, 30.0);
        for once in ["Found pulsar B1919+21.", "Measured GJ 1214 b from its shadow.", "Proton storm.", "Marit was right about the Hiss."] {
            assert_eq!(app.progress.logbook.lines.iter().filter(|l| l.text.contains(once)).count(), 1, "{once}");
        }

        // Written out, and carried over by a save
        let (txt, json) = (temp_file("logbook.txt"), temp_file("logbook.json"));
        app.export_logbook(txt.to_str().unwrap());
        let text = fs::read_to_string(&txt).unwrap();
        assert!(text.contains("WATCH 1") && text.contains("* Marit was right"));
        let lines = app.progress.logbook.lines.len();
        fs::write(&json, app.state_json().unwrap()).unwrap();
        app.load_state_json(json.to_str().unwrap());
        wait(&mut app, 3.0);
        assert_eq!(app.progress.logbook.lines.len(), lines);

        // A game from before there was one gets a single line, not everything at once.
        let mut old: serde_json::Value = serde_json::from_str(&fs::read_to_string(&json).unwrap()).unwrap();
        for new in ["logbook", "letters", "eclipse"] {
            assert!(old["progress"].as_object_mut().unwrap().remove(new).is_some());
        }
        old["progress"]["played_sec"] = 3000.0.into();
        fs::write(&json, old.to_string()).unwrap();
        app.load_state_json(json.to_str().unwrap());
        wait(&mut app, 3.0);
        assert_eq!(app.progress.logbook.lines.len(), 1);
        assert!(has_line(&app, "1 pulsars") || has_line(&app, "1 pulsar,"));
        fs::remove_file(&txt).unwrap();
        fs::remove_file(&json).unwrap();

        app.execute_command("LOG");
        let ctx = theme::context();
        click_on(&mut app, &ctx, "WRITE A LINE");
        assert_eq!(app.cmd_input, "LOG ");
    }

    #[test]
    fn test_an_eclipse_silences_the_relay_and_cracks_the_ground() {
        let mut app = offline_app();
        app.execute_command("SUN ECLIPSE");
        assert!(!app.progress.eclipse.running(), "it came in the guided chapter");
        app.campaign.chapter_completed[0] = true;
        app.campaign.chapter = 2;
        app.progress.cards_seen = 2;
        app.anomaly.stage = 1;
        app.execute_command("SUN ECLIPSE");
        assert!(app.card.take().is_some_and(|c| c.kicker == "ECLIPSE"));
        assert!(!app.truth.is_day() && app.truth.sun_simulated);
        app.switch_mode(InstrumentMode::Seismometer);
        // Too early for the paper
        wait(&mut app, 20.0);
        app.execute_command("PRINT");
        assert!(!app.progress.eclipse.recorded);
        wait(&mut app, 25.0);
        app.execute_command("REPLY ALPHA-09");
        for _ in 0..(120 * 30) {
            app.update_simulation(1.0 / 30.0);
            assert!(app.truth.l2_relay_elevation_deg <= 0.0, "the relay is up without sunlight");
        }
        assert!(app.comms.pending_uplink_reply.is_some());
        let ctx = theme::context();
        draw_frames(&mut app, &ctx, 2);
        click_on(&mut app, &ctx, "PRINT");
        assert!(app.progress.eclipse.recorded && app.progress.eclipse.gap_recorded);
        // The gap can be seen on the paper: twelve seconds with nothing in them.
        let trace = app.progress.strips.last().unwrap().trace();
        let rest = trace.iter().sum::<f32>() / trace.len() as f32;
        let longest = trace.split(|v| (v - rest).abs() > 0.08).map(|s| s.len()).max().unwrap();
        assert!((115..=150).contains(&longest), "{longest} tenths of a second");
        wait(&mut app, 120.0);
        assert!(!app.progress.eclipse.running());
        assert_eq!(app.progress.eclipse.seen, 1);
        assert!(has_medal(&app, "eclipse") && has_entry(&app, "gap") && has_line(&app, "Put an eclipse on paper"));
        run_until(&mut app, "the reply to go out", 300.0, |a| a.comms.pending_uplink_reply.is_none());

        // Moving the Sun, or loading a game, ends one.
        app.execute_command("SUN ECLIPSE");
        app.execute_command("SUN REAL");
        assert!(!app.progress.eclipse.running());

        // A real one begins by itself, once.
        app.truth.mission_time_sec = crate::eclipse::next_total(UNIX_START).unwrap() as f64;
        app.truth.sun_lead_sec = 0.0;
        app.truth.sun_simulated = false;
        app.card = None;
        wait(&mut app, 1.0);
        assert!(app.progress.eclipse.running());
        wait(&mut app, 270.0);
        assert_eq!(app.progress.eclipse.seen, 2);
        assert!(!app.progress.eclipse.running());
    }

    #[test]
    fn test_every_screen_draws() {
        let mut app = offline_app();
        let ctx = theme::context();
        for idx in 0..15 {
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

    /// Does what the current step of a class asks, with only what is on the screen.
    fn do_step(app: &mut LunarTerminalApp) {
        let (whole, title) = (app.academy.plan().unwrap().0, app.academy.step_title());
        let is_done = |a: &LunarTerminalApp| a.academy.plan().unwrap().1.iter().any(|s| s.0 == title && s.1);
        if let Some(answer) = app.academy.answer() {
            app.execute_command(&format!("ANSWER {answer}"));
        }
        match (whole.as_str(), title) {
            (_, "Measure the depth") => app.progress.hunt.guess_depth = app.progress.hunt.target().depth(),
            ("CLASS 4: READING A GRAPH", "Now you") => {
                wait(app, 31.0);
                app.progress.hunt.guess_depth = app.progress.hunt.target().depth() * 1.04;
                app.execute_command("MEASURE");
            }
            (_, "Seconds into kilometres") => app.execute_command("CIRCLE WEST 21"),
            (_, "What one clock knows") => app.execute_command("EPICENTER -30 7"),
            (_, "Three circles") => {
                app.execute_command("CIRCLE NORTH 34");
                app.execute_command("CIRCLE RIM 53");
                app.execute_command("EPICENTER -20 5");
            }
            ("CLASS 5: THREE CLOCKS, ONE PLACE", "Now you") => {
                wait(app, 26.0);
                for (name, i) in [("NORTH", 0), ("WEST", 1), ("RIM", 2)] {
                    let gap = app.academy.gap(i).expect("the gaps are shown once the waves are in");
                    app.execute_command(&format!("CIRCLE {name} {:.0}", gap * 5.6));
                }
                app.execute_command("EPICENTER 15 12");
            }
            (_, "Find the top of the arch") => app.progress.soundings.fit(),
            (_, "Do the sum") | ("CLASS 6: FROM PICTURE TO NUMBER", "Now you") => {
                app.progress.soundings.fit();
                let deep = app.progress.soundings.answer();
                app.execute_command(&format!("DEPTH {:.2}", deep * 2.0));
                assert!(!is_done(app), "the way there and back is not the depth");
                app.execute_command(&format!("DEPTH {deep:.2}"));
            }
            ("CLASS 1: AIM", "Point the array") => app.execute_command("SLEW 151 19"),
            (_, "Hold it still") => app.execute_command("LIBCOMP ON"),
            (_, "Find a known address") => app.execute_command("SLEW 200 -30"),
            (_, "Correct the tracker") => app.execute_command("CALIBRATE TRACKER"),
            ("CLASS 1: AIM", "Now you") => {
                app.execute_command("LIBCOMP ON");
                app.execute_command("SLEW 250 -10");
                wait(app, 12.0);
                app.execute_command("CALIBRATE TRACKER");
                app.execute_command("SLEW 287 -34");
            }
            (_, "Find the note") => app.execute_command("BFO 17.3"),
            (_, "Undo the smear") => app.execute_command("DM 35"),
            (_, "The right length") => app.execute_command("FOLD 1.24"),
            (_, "Let the station look") => app.execute_command("AUTOLOCK"),
            ("CLASS 2: TUNE AND FOLD", "Now you") => {
                app.execute_command("SLEW 230 12");
                app.execute_command("BFO 23.6");
                wait(app, 20.0);
                app.execute_command("AUTOLOCK");
            }
            (_, "Don't fiddle") => app.fold.reset(),
            ("CLASS 3: NOISE AND PATIENCE", "Now you") => {
                let mut locked = Vec::new();
                for (name, aim) in [("THIMBLE", "SLEW 120 -20"), ("SAUCER", "SLEW 165 10")] {
                    app.execute_command(aim);
                    wait(app, 75.0);
                    if app.fold.is_locked() {
                        locked.push(name);
                    }
                }
                assert_eq!(locked.len(), 1, "{locked:?} at {:.2} sigma", app.fold.snr_sigma);
                app.execute_command(&format!("ANSWER {}", locked[0]));
            }
            _ => {}
        }
        run_until(app, title, 150.0, is_done);
        app.execute_command("NEXT");
    }

    #[test]
    fn test_every_class_can_be_finished_and_leaves_the_game_alone() {
        let ctx = theme::context();
        let mut app = night_app(3);
        app.academy.path = Some(temp_file("academy.json"));
        app.audio_volume = 0.4;
        app.execute_command("SLEW 10 20");
        app.execute_command("ACADEMY");
        assert!(app.on_title && app.academy.open);
        let before = app.state_json().unwrap();
        for (n, label) in ["AIM", "TUNE AND FOLD", "NOISE AND PATIENCE", "READING A GRAPH", "THREE CLOCKS, ONE PLACE", "FROM PICTURE TO NUMBER"].into_iter().enumerate() {
            click_on(&mut app, &ctx, &theme::wide(label).split_whitespace().collect::<Vec<_>>().join(" "));
            assert!(app.academy.is_practising() && app.audio_volume == 0.4);
            click_on(&mut app, &ctx, &theme::wide("SIT DOWN").split_whitespace().collect::<Vec<_>>().join(" "));
            assert!(app.card.is_none());
            for _ in 0..crate::academy::LESSONS[n].steps() {
                do_step(&mut app);
            }
            assert_eq!(app.card.as_ref().unwrap().title, "That's the class");
            draw_frames(&mut app, &ctx, 3);
            assert!(!app.academy.is_practising() && app.on_title && app.academy.open);
            assert_eq!(app.academy.done.len(), n + 1);
            assert!(app.state_json().unwrap() == before, "class {n} changed the player's game");
        }
        let kept = crate::academy::Academy::from_file(temp_file("academy.json"));
        assert_eq!(kept.done, ["aim", "fold", "patience", "graph", "quake", "echoes"]);
        fs::remove_file(temp_file("academy.json")).unwrap();
        // A new game doesn't send you back to school.
        app.new_game();
        assert_eq!(app.academy.done.len(), 6);
    }

    #[test]
    fn test_a_class_touches_no_files_and_can_be_left_halfway() {
        let ctx = theme::context();
        let mut app = night_app(3);
        app.use_live_data = true;
        app.autosave_path = Some(temp_file("academy-save.json"));
        app.begin_lesson(0);
        app.card = None;
        assert!(!app.use_live_data, "a class must not use the network");
        let file = temp_file("academy-typed.json");
        for cmd in ["SAVE", "EXPORT", "LOAD"] {
            app.execute_command(&format!("{cmd} {}", file.display()));
        }
        app.execute_command("DEBRIEF");
        app.autosave();
        assert!(!file.exists() && !temp_file("academy-save.json").exists());
        app.switch_mode(InstrumentMode::RoverTelemetry);
        assert!(app.inst.mode == InstrumentMode::VlfRadioArray);

        // A finished part waits for the player, and NEXT does nothing before that.
        let title = |a: &LunarTerminalApp| a.academy.step_title();
        app.execute_command("NEXT");
        assert_eq!(title(&app), "Point the array");
        app.execute_command("SLEW 150 20");
        wait(&mut app, 60.0);
        assert_eq!(title(&app), "Point the array");
        click_on(&mut app, &ctx, "NEXT");
        assert_eq!(title(&app), "Watch it wander");
        app.execute_command("MENU");
        assert!(app.academy.is_practising(), "nothing is swapped while the screen is being drawn");
        draw_frames(&mut app, &ctx, 1);
        assert!(!app.academy.is_practising() && app.use_live_data && app.campaign.chapter == 3);
        assert!(app.academy.done.is_empty(), "half a class is not a class");
    }

    #[test]
    fn test_a_wrong_answer_in_class_explains_itself_and_changes_nothing() {
        let mut app = offline_app();
        for lesson in 3..6 {
            app.begin_lesson(lesson);
            app.card = None;
            wait(&mut app, 1.0);
            let title = app.academy.step_title();
            let wrong = ["99", "RIM", "680"][lesson - 3];
            app.execute_command(&format!("ANSWER {wrong}"));
            wait(&mut app, 1.0);
            assert!(app.logs.back().unwrap().contains("ACADEMY: NO. "));
            app.execute_command("NEXT");
            assert_eq!(app.academy.step_title(), title);
            // Pressing the key of the open screen keeps what is on it.
            app.switch_mode(app.inst.mode);
            assert!(lesson != 5 || app.progress.soundings.open);
            app.leave_class();
        }
    }

    #[test]
    fn test_guessing_does_not_count_in_class_three() {
        let mut app = offline_app();
        app.begin_lesson(2);
        app.card = None;
        for _ in 0..3 {
            do_step(&mut app);
        }
        let done = |a: &LunarTerminalApp| a.academy.plan().unwrap().1.iter().all(|s| s.1);
        for name in ["THIMBLE", "SAUCER", "TEAPOT"] {
            app.execute_command(&format!("ANSWER {name}"));
            wait(&mut app, 1.0);
            assert!(!done(&app));
        }
        app.execute_command("AUTOLOCK");
        assert!((app.fold.fold_period_sec - 0.947).abs() < 1e-4, "AUTOLOCK gave the answer away");
        do_step(&mut app);
        assert!(app.card.is_some());
    }
}
