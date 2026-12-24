use crate::anomaly::{AnomalyProfile, SEARCH_RADIUS_DEG};
use crate::instruments::{CosmologyPipeline, FoldAnalyzer, FrameInspector, RoverState, TROUGH_SIGMA};
use crate::finds::FINDS;
use crate::message::PAGE_COUNT;
use crate::pulsars::ATLAS;
use crate::story::Progress;
use crate::transit::STARS;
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
            if cosmo.trough_snr > TROUGH_SIGMA {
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
                self.chapter = 5;
                logs_out.push(
                    "CAMPAIGN [CH.04 COMPLETE]: NODE 2 IS BACK AND THE FALSE FRAMES ARE SAFE — ADVANCING TO CH.05 (THE MESSAGE)"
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
        progress: &Progress,
    ) -> String {
        let done = self.chapter_completed.iter().filter(|b| **b).count()
            + usize::from(progress.message.ending.is_some());
        let found = progress.pulsars.len() + progress.planets.len() + progress.finds.len();
        let rank = match (done, found) {
            (5, f) if f == ATLAS.len() + STARS.len() + FINDS.len() => "KEEPER OF THE QUIET",
            (5, f) if f >= 5 => "PRINCIPAL INVESTIGATOR",
            (5, _) => "OPERATOR OF RECORD",
            (3..=4, _) => "SENIOR OPERATOR",
            (1..=2, _) => "OPERATOR",
            _ => "NEW ARRIVAL",
        };
        let signal = if anomaly_stage >= 2 {
            format!("P = {:.4}s, DM = {:.2}", truth.anomaly.period_sec, truth.anomaly.dm)
        } else {
            "not yet identified".into()
        };
        let list = |names: &[String]| if names.is_empty() { "none yet".into() } else { names.join(", ") };
        let choice = progress
            .message
            .ending
            .map_or("still open".to_string(), |e| crate::story::ending_card(e).title);
        let rule = "-".repeat(64);
        let report = format!(
            "DAEDALUS-01 OPERATOR'S REPORT\n{rule}\n\
             RANK              {rank}\n\
             CHAPTERS          {done}/5 COMPLETED{}\n\
             TIME AT THE DESK  {:.0} min\n\
             {rule}\n\
             THE SIGNAL        {signal}\n\
             THE MESSAGE       {}/{PAGE_COUNT} pages read\n\
             THE DECISION      {choice}\n\
             FIRST HYDROGEN    {:.1} sigma after {:.1} h\n\
             PULSARS           {}/{}  {}\n\
             PLANETS           {}/{}  {}\n\
             IN THE CRATER     {}/{}  found by Perdix\n\
             BURSTS            {}/{}  recorded\n\
             JUPITER           {}/{}  storms forecast\n\
             TIMED             {} pulsars{}, six sessions each\n\
             NIGHTLY LISTS     {} finished, best run {}\n\
             {rule}\n\
             BATTERY {:.0}%   BAY {:.0} K   RADIATORS {:.0}%   MASTS {}/5\n\
             ORDERS ANSWERED {}/{}   FALSE FRAMES QUARANTINED {}   DATA SENT {:.0} MB\n",
            match progress.late_chapters_done() {
                0 => "",
                1 => ", AND ONE MORE",
                2 => ", AND TWO MORE",
                3 => ", AND THREE MORE",
                4 => ", AND FOUR MORE",
                _ => ", AND FIVE MORE",
            },
            progress.played_sec / 60.0,
            progress.message.read.iter().filter(|r| **r).count(),
            cosmo.trough_snr,
            cosmo.integrated_hours,
            progress.pulsars.len(),
            ATLAS.len(),
            list(&progress.pulsars),
            progress.planets.len(),
            STARS.len(),
            list(&progress.planets),
            progress.finds.len(),
            FINDS.len(),
            progress.bursts.caught.len(),
            crate::bursts::BURSTS.len(),
            progress.jupiter.recorded.len(),
            crate::jupiter::REGIONS.len(),
            progress.timing.stars_finished(),
            if progress.ripples.claimed { ", rippling together" } else { "" },
            progress.nightly.nights,
            progress.nightly.best,
            facility.battery_wh / facility.battery_capacity_wh * 100.0,
            facility.bay_temp_k,
            facility.radiator_health_pct,
            inst.array_nodes_online.iter().filter(|b| **b).count(),
            comms.uplink_verified_count,
            comms.directives.len(),
            inspector.quarantined_count,
            facility.transmitted_mb,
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
    #[serde(default)]
    pub progress: crate::story::Progress,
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
