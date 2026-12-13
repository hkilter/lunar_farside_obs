use crate::anomaly::{AnomalyProfile, SEARCH_RADIUS_DEG};
use crate::instruments::{CosmologyPipeline, FoldAnalyzer, FrameInspector, RoverState};
use crate::truth::UniverseTruth;
use crate::tutorial::Tutorial;
use crate::types::{FacilityState, InstrumentState};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct EarthDirective {
    pub id: String,
    pub title: String,
    pub encrypted_payload: String,
    pub decrypted_text: String,
    pub auth_code: String,
    pub received: bool,
    pub decrypted: bool,
    pub replied: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CommsSystem {
    pub directives: Vec<EarthDirective>,
    pub pending_uplink_reply: Option<String>,
    pub uplink_verified_count: u32,
    pub cipher_key_unlocked: bool,
}

impl CommsSystem {
    pub fn new(anomaly: &AnomalyProfile) -> Self {
        Self {
            directives: vec![
                EarthDirective {
                    id: "DIR-101".into(),
                    title: "CALIBRATION & PULSAR EPOCH FOLD".into(),
                    encrypted_payload: "0x9F2A::77C1::E40B::[AES-256-GCM]".into(),
                    decrypted_text:
                        "VERIFY PSR B0329+54 (RA 53.24 DEC 54.57) AT FOLD PERIOD 0.7145s. THEN SEND: REPLY ALPHA-09".into(),
                    auth_code: "ALPHA-09".into(),
                    received: true,
                    decrypted: true,
                    replied: false,
                },
                EarthDirective {
                    id: "DIR-104".into(),
                    title: "UNCATALOGED SIGNAL SWEEP".into(),
                    encrypted_payload: "0x4B88::19D0::F21E::[AES-256-GCM]".into(),
                    decrypted_text: format!(
                        "UNCATALOGED EMISSION WITHIN {:.0} DEG OF RA {:.0} DEC {:.0}. FIND IT, THEN ISOLATE ITS FREQUENCY, DM & PERIOD. THEN SEND: REPLY SIGMA-42",
                        SEARCH_RADIUS_DEG, anomaly.search_ra_deg, anomaly.search_dec_deg
                    ),
                    auth_code: "SIGMA-42".into(),
                    received: false,
                    decrypted: false,
                    replied: false,
                },
                EarthDirective {
                    id: "DIR-109".into(),
                    title: "PRIORITY QUARANTINE & HARMONIC AUDIT".into(),
                    encrypted_payload: "0xCC01::88A4::339F::[OMEGA-CIPHER]".into(),
                    decrypted_text: format!(
                        "ANOMALY-09 CONFIRMED NON-NATURAL (P={:.4}s, DM={:.1}). QUARANTINE SPOOFED FRAMES. THEN SEND: REPLY OMEGA-00",
                        anomaly.period_sec, anomaly.dm
                    ),
                    auth_code: "OMEGA-00".into(),
                    received: false,
                    decrypted: false,
                    replied: false,
                },
            ],
            pending_uplink_reply: None,
            uplink_verified_count: 0,
            cipher_key_unlocked: false,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CampaignManager {
    pub chapter: u8,
    pub chapter_completed: [bool; 4],
    pub campaign_complete: bool,
    pub debrief_text: Option<String>,
}

impl CampaignManager {
    pub fn new() -> Self {
        Self {
            chapter: 1,
            chapter_completed: [false; 4],
            campaign_complete: false,
            debrief_text: None,
        }
    }

    pub fn current_objective(&self) -> &'static str {
        match self.chapter {
            1 => "CH.01 [CALIBRATION]: Lock PSR B0329+54 (10s, SNR > 2.3σ) & Uplink REPLY ALPHA-09",
            2 => "CH.02 [COSMOLOGY]: Fit β~2.55, Gain~1.0; CLEAR BUFFER at Relay Set; SNR > 3.5σ",
            3 => "CH.03 [ANOMALY-09]: Find it in the DIR-104 Area, Tune BFO, AUTOLOCK, Hold Lock & REPLY SIGMA-42",
            _ => "CH.04 [CONTAINMENT]: Quarantine Spoofed Frame, Repair Node-2, & REPLY OMEGA-00",
        }
    }

    pub fn evaluate(
        &mut self,
        inst: &InstrumentState,
        fold: &FoldAnalyzer,
        cosmo: &CosmologyPipeline,
        comms: &CommsSystem,
        inspector: &FrameInspector,
        anomaly_stage: u8,
        logs_out: &mut Vec<String>,
    ) {
        if self.campaign_complete {
            return;
        }

        if !self.chapter_completed[0] {
            let sep_ref = inst.angular_separation(53.24, 54.57);
            if sep_ref < 6.0 && fold.is_locked() && comms.directives[0].replied {
                self.chapter_completed[0] = true;
                self.chapter = 2;
                logs_out.push(
                    "CAMPAIGN [CH.01 COMPLETE]: REFERENCE PULSAR CALIBRATED — ADVANCING TO CH.02 (21-CM DARK AGES)"
                        .into(),
                );
            }
        }

        if self.chapter == 2 && !self.chapter_completed[1] {
            if cosmo.trough_snr > 3.5 {
                self.chapter_completed[1] = true;
                self.chapter = 3;
                logs_out.push(
                    "CAMPAIGN [CH.02 COMPLETE]: 21-CM ABSORPTION TROUGH RESOLVED — ADVANCING TO CH.03 (ANOMALY-09)"
                        .into(),
                );
            }
        }

        if self.chapter == 3 && !self.chapter_completed[2] {
            if anomaly_stage >= 2 && comms.directives[1].replied {
                self.chapter_completed[2] = true;
                self.chapter = 4;
                logs_out.push(
                    "CAMPAIGN [CH.03 COMPLETE]: ANOMALY-09 CHARACTERIZED — ADVANCING TO CH.04 (CONTAINMENT)"
                        .into(),
                );
            }
        }

        if self.chapter == 4 && !self.chapter_completed[3] {
            if inspector.quarantined_count >= 1
                && inst.array_node_health[2] >= 95.0
                && comms.directives[2].replied
            {
                self.chapter_completed[3] = true;
                self.campaign_complete = true;
                logs_out.push(
                    "CAMPAIGN [ALL CHAPTERS COMPLETE]: MISSION DEBRIEFING READY — TYPE 'DEBRIEF' OR CLICK 'DEBRIEF'"
                        .into(),
                );
            }
        }
    }

    pub fn generate_debrief(
        &mut self,
        truth: &UniverseTruth,
        facility: &FacilityState,
        inst: &InstrumentState,
        cosmo: &CosmologyPipeline,
        comms: &CommsSystem,
        inspector: &FrameInspector,
        anomaly_stage: u8,
    ) -> String {
        let completed_count = self.chapter_completed.iter().filter(|&&b| b).count();
        let rank = match (completed_count, inspector.quarantined_count) {
            (4, q) if q >= 2 => "S-TIER // PRINCIPAL INVESTIGATOR (ZERO DATA CONTAMINATION)",
            (4, _) => "A-TIER // SENIOR OBSERVATORY DIRECTOR",
            (2..=3, _) => "B-TIER // FLIGHT TELEMETRY SPECIALIST",
            _ => "C-TIER // PROVISIONAL STATION OPERATOR",
        };

        let anomaly_result = if anomaly_stage >= 2 {
            format!(
                "P = {:.4}s, DM = {:.2} pc/cm^3",
                truth.anomaly.period_sec, truth.anomaly.dm
            )
        } else {
            "UNRESOLVED".into()
        };

        let report = format!(
            "====================================================================\n\
             DAEDALUS-01 // POST-MISSION SCIENTIFIC & FORENSIC DEBRIEFING\n\
             ====================================================================\n\
             MISSION ELAPSED TIME : {:.1} s\n\
             CAMPAIGN CHAPTERS    : {}/4 COMPLETED (CURRENT: CH.{:02})\n\
             OPERATOR EVALUATION  : {}\n\
             --------------------------------------------------------------------\n\
             [1] ASTROPHYSICAL & COSMOLOGICAL YIELD\n\
                 - Anomaly-09 Classification : Stage-{} ({})\n\
                 - 21-cm Dark Ages Trough    : {:.2} sigma ({:.1} hrs integrated)\n\
                 - Active Interferometer Net : {}/5 dipole nodes online\n\
             [2] FACILITY & FIELD ENGINEERING\n\
                 - Battery Reserve / Bay Temp: {:.0}/{:.0} Wh | {:.1} K\n\
                 - Radiator Integrity / Dust : {:.0}% HP | {:.0}% optical dust\n\
                 - L2 Telemetry Downlinked   : {:.2} MB\n\
             [3] COMMS & CYBER-FORENSIC AUDIT\n\
                 - Earth Directives Verified : {}/3\n\
                 - Spoofed Frames Detected   : {}\n\
                 - Spoofed Frames Quarantined: {}\n\
             ====================================================================",
            truth.mission_time_sec,
            completed_count,
            self.chapter,
            rank,
            anomaly_stage,
            anomaly_result,
            cosmo.trough_snr,
            cosmo.integrated_hours,
            inst.array_nodes_online.iter().filter(|&&b| b).count(),
            facility.battery_wh,
            facility.battery_capacity_wh,
            facility.bay_temp_k,
            facility.radiator_health_pct,
            facility.optical_dust_pct,
            facility.transmitted_mb,
            comms.uplink_verified_count,
            inspector.spoof_detected_count,
            inspector.quarantined_count,
        );

        self.debrief_text = Some(report.clone());
        report
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct AnomalyEngine {
    pub stage: u8,
    pub lock_dwell_sec: f32,
    pub dedispersed_dwell_sec: f32,
    pub fold_locked_dwell_sec: f32,
    pub solar_alert_active: bool,
    pub cme_alert_active: bool,
    pub meteor_alert_active: bool,
    pub brownout_alert_active: bool,
}

impl AnomalyEngine {
    pub fn new() -> Self {
        Self {
            stage: 0,
            lock_dwell_sec: 0.0,
            dedispersed_dwell_sec: 0.0,
            fold_locked_dwell_sec: 0.0,
            solar_alert_active: false,
            cme_alert_active: false,
            meteor_alert_active: false,
            brownout_alert_active: false,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct SaveSnapshot {
    pub truth: UniverseTruth,
    pub facility: FacilityState,
    pub inst: InstrumentState,
    pub cosmo: CosmologyPipeline,
    pub comms: CommsSystem,
    pub campaign: CampaignManager,
    pub anomaly: AnomalyEngine,
    pub fold_period_sec: f32,
    pub logs: Vec<String>,
    // Missing from saves made before these were stored.
    #[serde(default = "RoverState::new")]
    pub rover: RoverState,
    #[serde(default)]
    pub frames: FrameProgress,
    #[serde(default)]
    pub tutorial: Tutorial,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct FrameProgress {
    pub next_id: u32,
    pub spoof_detected: u32,
    pub quarantined: u32,
}
