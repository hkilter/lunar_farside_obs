use crate::truth::{phase_at, UniverseTruth};
use crate::types::{
    FacilityState, InstrumentState, COSMO_BINS, FOLD_BINS, SEARCH_DM_BINS, SEARCH_P_BINS,
    UV_GRID_SIZE,
};
use rand::rngs::StdRng;
use rand::Rng;
use rand_distr::{Distribution, Normal};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::f32::consts::PI;

/// Fold score (σ) that counts as a pulse lock. A perfect 12%-duty pulse scores about 2.7.
pub const FOLD_LOCK_SIGMA: f32 = 2.3;
/// Minimum fold time before the score is trusted (or 5 periods, if longer).
pub const FOLD_MIN_SEC: f64 = 10.0;
/// Bins averaged when scoring: roughly one pulse width, so lone noisy bins don't count.
const FOLD_PULSE_BINS: usize = 7;

pub struct FoldAnalyzer {
    pub fold_period_sec: f32,
    pub bins_sum: [f32; FOLD_BINS],
    pub bins_count: [u32; FOLD_BINS],
    pub total_samples: u64,
    pub first_sample_sec: Option<f64>,
    pub elapsed_sec: f64,
    pub snr_sigma: f32,
}

impl FoldAnalyzer {
    pub fn new() -> Self {
        Self {
            fold_period_sec: 0.7145,
            bins_sum: [0.0; FOLD_BINS],
            bins_count: [0; FOLD_BINS],
            total_samples: 0,
            first_sample_sec: None,
            elapsed_sec: 0.0,
            snr_sigma: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.bins_sum = [0.0; FOLD_BINS];
        self.bins_count = [0; FOLD_BINS];
        self.total_samples = 0;
        self.first_sample_sec = None;
        self.elapsed_sec = 0.0;
        self.snr_sigma = 0.0;
    }

    /// Enough data has been folded for `snr_sigma` to mean anything.
    pub fn is_ready(&self) -> bool {
        self.elapsed_sec >= FOLD_MIN_SEC.max(5.0 * self.fold_period_sec as f64)
            && self.bins_count.iter().all(|&c| c > 0)
    }

    pub fn is_locked(&self) -> bool {
        self.is_ready() && self.snr_sigma > FOLD_LOCK_SIGMA
    }

    pub fn push_sample(&mut self, t_sec: f64, power: f32) {
        let p = self.fold_period_sec.max(0.05);
        let phase = phase_at(t_sec, p);
        let idx = ((phase * FOLD_BINS as f32) as usize).min(FOLD_BINS - 1);
        self.bins_sum[idx] += power;
        self.bins_count[idx] = self.bins_count[idx].saturating_add(1);
        self.total_samples += 1;
        self.elapsed_sec = t_sec - *self.first_sample_sec.get_or_insert(t_sec);

        if self.total_samples % 8 == 0 {
            let mut profile = [0.0_f32; FOLD_BINS];
            let mut mean = 0.0_f32;
            for i in 0..FOLD_BINS {
                let v = if self.bins_count[i] > 0 {
                    self.bins_sum[i] / self.bins_count[i] as f32
                } else {
                    0.0
                };
                profile[i] = v;
                mean += v;
            }
            mean /= FOLD_BINS as f32;
            let var: f32 =
                profile.iter().map(|&v| (v - mean).powi(2)).sum::<f32>() / FOLD_BINS as f32;
            let std_dev = var.sqrt().max(1e-5);
            let peak = (0..FOLD_BINS)
                .map(|start| {
                    (0..FOLD_PULSE_BINS)
                        .map(|k| profile[(start + k) % FOLD_BINS])
                        .sum::<f32>()
                        / FOLD_PULSE_BINS as f32
                })
                .fold(f32::MIN, f32::max);
            self.snr_sigma = ((peak - mean) / std_dev).max(0.0);
        }
    }

    pub fn normalized_profile(&self) -> Vec<[f64; 2]> {
        let mut vals = Vec::with_capacity(FOLD_BINS);
        let mut min_v = f32::MAX;
        let mut max_v = f32::MIN;
        for i in 0..FOLD_BINS {
            let v = if self.bins_count[i] > 0 {
                self.bins_sum[i] / self.bins_count[i] as f32
            } else {
                0.0
            };
            min_v = min_v.min(v);
            max_v = max_v.max(v);
            vals.push(v);
        }
        let span = (max_v - min_v).max(1e-4);
        vals.into_iter()
            .enumerate()
            .map(|(i, v)| [i as f64 / FOLD_BINS as f64, ((v - min_v) / span) as f64])
            .collect()
    }
}

pub struct BlindSearchMatrix {
    pub grid_snr: [[f32; SEARCH_P_BINS]; SEARCH_DM_BINS],
    pub best_dm: f32,
    pub best_period: f32,
    pub best_snr: f32,
    pub sweep_active: bool,
}

impl BlindSearchMatrix {
    pub fn new() -> Self {
        Self {
            grid_snr: [[0.0; SEARCH_P_BINS]; SEARCH_DM_BINS],
            best_dm: 26.76,
            best_period: 0.7145,
            best_snr: 0.0,
            sweep_active: true,
        }
    }

    pub fn dm_for_row(row: usize) -> f32 {
        (row as f32 / (SEARCH_DM_BINS - 1) as f32) * 200.0
    }

    pub fn period_for_col(col: usize) -> f32 {
        0.20 + (col as f32 / (SEARCH_P_BINS - 1) as f32) * 3.80
    }

    pub fn update(&mut self, inst: &InstrumentState, truth: &UniverseTruth, noise_sigma: f32, dt: f32) {
        if !self.sweep_active {
            return;
        }
        let alpha = (dt * 2.5).clamp(0.05, 0.4);
        let mut max_val = -1.0_f32;
        let mut max_dm = self.best_dm;
        let mut max_p = self.best_period;

        for r in 0..SEARCH_DM_BINS {
            let trial_dm = Self::dm_for_row(r);
            for c in 0..SEARCH_P_BINS {
                let trial_p = Self::period_for_col(c);
                let mut cell_score = 0.15 / (noise_sigma.max(0.05));

                if inst.high_voltage_enabled {
                    for src in &truth.sources {
                        let sep = inst.angular_separation(src.ra_deg, src.dec_deg);
                        let beam_gain = (-0.5 * (sep / inst.beamwidth_deg).powi(2)).exp();
                        if beam_gain > 0.05 {
                            let dm_err = (src.dispersion_measure - trial_dm).abs();
                            let dm_resp = (-0.5 * (dm_err / 7.5).powi(2)).exp();
                            let p_err = (src.period_sec - trial_p).abs();
                            let p_resp = (-0.5 * (p_err / 0.08).powi(2)).exp();
                            cell_score += beam_gain * (src.flux_jy / 3.0) * dm_resp * p_resp * 8.5;
                        }
                    }
                }

                let smoothed = self.grid_snr[r][c] * (1.0 - alpha) + cell_score * alpha;
                self.grid_snr[r][c] = smoothed;

                if smoothed > max_val {
                    max_val = smoothed;
                    max_dm = trial_dm;
                    max_p = trial_p;
                }
            }
        }

        self.best_snr = max_val;
        self.best_dm = max_dm;
        self.best_period = max_p;
        self.refine_peak();
    }
}

impl BlindSearchMatrix {
    /// The grid is too coarse to land inside a fold lock, so fit a Gaussian through the peak
    /// cell and its neighbours to place the peak between cells.
    fn refine_peak(&mut self) {
        let mut floor = f32::MAX;
        let (mut pr, mut pc) = (0, 0);
        for r in 0..SEARCH_DM_BINS {
            for c in 0..SEARCH_P_BINS {
                floor = floor.min(self.grid_snr[r][c]);
                if self.grid_snr[r][c] > self.grid_snr[pr][pc] {
                    (pr, pc) = (r, c);
                }
            }
        }
        let peak = self.grid_snr[pr][pc] - floor;
        // No source in the beam: leave the grid value alone.
        if peak < 0.5 {
            return;
        }
        // Distance in cells from the middle of three neighbours to the top of the curve. At the
        // edge of the grid the three cells are the first or last ones, so the top can be one
        // cell further out than the middle.
        let top = |cells: [f32; 3]| {
            let [l, m, h] = cells.map(|v| (v - floor).max(1e-6).ln());
            (0.5 * (l - h) / (l - 2.0 * m + h)).clamp(-1.5, 1.5)
        };
        let r = pr.clamp(1, SEARCH_DM_BINS - 2);
        let c = pc.clamp(1, SEARCH_P_BINS - 2);
        let d = top([r - 1, r, r + 1].map(|i| self.grid_snr[i][pc]));
        self.best_dm = (Self::dm_for_row(r) + d * Self::dm_for_row(1)).max(0.0);
        let d = top([c - 1, c, c + 1].map(|i| self.grid_snr[pr][i]));
        self.best_period =
            Self::period_for_col(c) + d * (Self::period_for_col(1) - Self::period_for_col(0));
    }
}

pub struct InterferometerSystem {
    pub node_xy_m: [[f32; 2]; 5],
    pub uv_tracks: VecDeque<[[f32; 2]; 20]>,
    pub dirty_map: [[f32; UV_GRID_SIZE]; UV_GRID_SIZE],
    pub clean_map: [[f32; UV_GRID_SIZE]; UV_GRID_SIZE],
    pub clean_enabled: bool,
    pub clean_gain: f32,
    pub clean_iterations: usize,
    pub clean_peak_flux: f32,
    pub active_baselines: usize,
}

impl InterferometerSystem {
    pub fn new() -> Self {
        Self {
            node_xy_m: [
                [0.0, 0.0],
                [420.0, 180.0],
                [-310.0, 390.0],
                [-480.0, -260.0],
                [290.0, -440.0],
            ],
            uv_tracks: VecDeque::with_capacity(48),
            dirty_map: [[0.0; UV_GRID_SIZE]; UV_GRID_SIZE],
            clean_map: [[0.0; UV_GRID_SIZE]; UV_GRID_SIZE],
            clean_enabled: true,
            clean_gain: 0.18,
            clean_iterations: 45,
            clean_peak_flux: 0.0,
            active_baselines: 10,
        }
    }

    /// Iterative Hogbom CLEAN deconvolution:
    /// 1. Synthesize Dirty Beam (PSF) from active (u,v) coverage.
    /// 2. Iteratively locate residual peak, subtract loop_gain * PSF, accumulate delta component.
    /// 3. Convolve clean components with a compact Gaussian restoring beam + residual noise floor.
    pub fn run_hogbom_clean(&mut self, active_uvs: &[[f32; 2]]) {
        let mid = (UV_GRID_SIZE / 2) as isize;
        let max_uv = 60.0_f32;

        // 1. Compute normalized Dirty Beam (Point Spread Function) centered at (mid, mid)
        let mut psf = [[0.0_f32; UV_GRID_SIZE]; UV_GRID_SIZE];
        let mut psf_center = 0.0_f32;
        for py in 0..UV_GRID_SIZE {
            let dm = (py as isize - mid) as f32 / (UV_GRID_SIZE - 1) as f32;
            for px in 0..UV_GRID_SIZE {
                let dl = (px as isize - mid) as f32 / (UV_GRID_SIZE - 1) as f32;
                let mut acc = 0.0_f32;
                for uv in active_uvs {
                    let u_norm = (uv[0] / max_uv) * 14.0;
                    let v_norm = (uv[1] / max_uv) * 14.0;
                    acc += (2.0 * PI * (u_norm * dl + v_norm * dm)).cos();
                }
                psf[py][px] = acc;
                if py as isize == mid && px as isize == mid {
                    psf_center = acc.max(1e-4);
                }
            }
        }
        for py in 0..UV_GRID_SIZE {
            for px in 0..UV_GRID_SIZE {
                psf[py][px] /= psf_center;
            }
        }

        // 2. Initialize residual map from dirty map (mean-subtracted)
        let mut residual = self.dirty_map;
        let mut components = [[0.0_f32; UV_GRID_SIZE]; UV_GRID_SIZE];
        let mut max_comp = 0.0_f32;

        for _ in 0..self.clean_iterations {
            let mut peak_val = -1.0_f32;
            let mut peak_x = 0usize;
            let mut peak_y = 0usize;

            for y in 0..UV_GRID_SIZE {
                for x in 0..UV_GRID_SIZE {
                    if residual[y][x] > peak_val {
                        peak_val = residual[y][x];
                        peak_x = x;
                        peak_y = y;
                    }
                }
            }

            if peak_val <= 0.12 {
                break;
            }

            let step_flux = peak_val * self.clean_gain;
            components[peak_y][peak_x] += step_flux;
            max_comp = max_comp.max(components[peak_y][peak_x]);

            for y in 0..UV_GRID_SIZE {
                let py = (y as isize - peak_y as isize) + mid;
                if py < 0 || py >= UV_GRID_SIZE as isize {
                    continue;
                }
                for x in 0..UV_GRID_SIZE {
                    let px = (x as isize - peak_x as isize) + mid;
                    if px >= 0 && px < UV_GRID_SIZE as isize {
                        residual[y][x] -= step_flux * psf[py as usize][px as usize];
                    }
                }
            }
        }
        self.clean_peak_flux = max_comp;

        // 3. Convolve clean components with Gaussian restoring beam (sigma = 1.25 px) + residual
        let mut restored = [[0.0_f32; UV_GRID_SIZE]; UV_GRID_SIZE];
        let mut r_min = f32::MAX;
        let mut r_max = f32::MIN;

        for y in 0..UV_GRID_SIZE {
            for x in 0..UV_GRID_SIZE {
                let mut conv = 0.0_f32;
                for cy in 0..UV_GRID_SIZE {
                    let dy = y as f32 - cy as f32;
                    if dy.abs() > 5.0 {
                        continue;
                    }
                    for cx in 0..UV_GRID_SIZE {
                        let c_val = components[cy][cx];
                        if c_val <= 0.0 {
                            continue;
                        }
                        let dx = x as f32 - cx as f32;
                        if dx.abs() > 5.0 {
                            continue;
                        }
                        let r2 = dx * dx + dy * dy;
                        conv += c_val * (-0.5 * r2 / (1.25 * 1.25)).exp();
                    }
                }
                let val = conv + residual[y][x] * 0.25;
                restored[y][x] = val;
                r_min = r_min.min(val);
                r_max = r_max.max(val);
            }
        }

        let span = (r_max - r_min).max(1e-4);
        for y in 0..UV_GRID_SIZE {
            for x in 0..UV_GRID_SIZE {
                self.clean_map[y][x] = ((restored[y][x] - r_min) / span).clamp(0.0, 1.0);
            }
        }
    }

    pub fn update(&mut self, t_sec: f64, inst: &InstrumentState, truth: &UniverseTruth) {
        let hour_angle = (t_sec * 0.035).rem_euclid(std::f64::consts::TAU) as f32;
        let dec_rad = inst.actual_dec.to_radians();
        let wavelength_m = 299.792 / inst.bfo_freq_mhz.max(1.0);

        let mut snapshot = [[0.0_f32; 2]; 20];
        let mut active_uv_list = Vec::with_capacity(20);
        let mut idx = 0;
        let mut active_count = 0;

        for i in 0..5 {
            for j in (i + 1)..5 {
                if inst.array_nodes_online[i] && inst.array_nodes_online[j] {
                    active_count += 1;
                    let bx = (self.node_xy_m[j][0] - self.node_xy_m[i][0]) / wavelength_m;
                    let by = (self.node_xy_m[j][1] - self.node_xy_m[i][1]) / wavelength_m;

                    let u = bx * hour_angle.sin() + by * hour_angle.cos();
                    let v = -bx * dec_rad.sin() * hour_angle.cos()
                        + by * dec_rad.sin() * hour_angle.sin();

                    snapshot[idx] = [u, v];
                    snapshot[idx + 1] = [-u, -v];
                    active_uv_list.push([u, v]);
                    active_uv_list.push([-u, -v]);
                }
                idx += 2;
            }
        }
        self.active_baselines = active_count;

        if self.uv_tracks.len() >= 48 {
            self.uv_tracks.pop_front();
        }
        self.uv_tracks.push_back(snapshot);

        let max_uv = 60.0_f32;
        let mut min_b = f32::MAX;
        let mut max_b = f32::MIN;

        let mut field_sources: Vec<(f32, f32, f32)> = Vec::new();
        if inst.high_voltage_enabled {
            for src in &truth.sources {
                let mut dra = src.ra_deg - inst.actual_ra;
                if dra > 180.0 {
                    dra -= 360.0;
                } else if dra < -180.0 {
                    dra += 360.0;
                }
                let ddec = src.dec_deg - inst.actual_dec;
                let sep = (dra * dra + ddec * ddec).sqrt();
                if sep < inst.beamwidth_deg * 1.5 {
                    let atten = (-0.5 * (sep / inst.beamwidth_deg).powi(2)).exp();
                    let l = (dra / (inst.beamwidth_deg * 2.5)).clamp(-0.45, 0.45);
                    let m = (ddec / (inst.beamwidth_deg * 2.5)).clamp(-0.45, 0.45);
                    field_sources.push((l, m, src.flux_jy * atten));
                }
            }
        }

        for gy in 0..UV_GRID_SIZE {
            let m_pix = (gy as f32 / (UV_GRID_SIZE - 1) as f32) - 0.5;
            for gx in 0..UV_GRID_SIZE {
                let l_pix = (gx as f32 / (UV_GRID_SIZE - 1) as f32) - 0.5;
                let mut sum_real = 0.0_f32;

                for track in self.uv_tracks.iter().rev().take(12) {
                    for uv in track.iter() {
                        if uv[0] == 0.0 && uv[1] == 0.0 {
                            continue;
                        }
                        let u_norm = (uv[0] / max_uv) * 14.0;
                        let v_norm = (uv[1] / max_uv) * 14.0;

                        if field_sources.is_empty() {
                            let phase = 2.0 * PI * (u_norm * l_pix + v_norm * m_pix);
                            sum_real += phase.cos() * 0.25;
                        } else {
                            for &(ls, ms, flux) in &field_sources {
                                let phase =
                                    2.0 * PI * (u_norm * (l_pix - ls) + v_norm * (m_pix - ms));
                                sum_real += flux * phase.cos();
                            }
                        }
                    }
                }

                self.dirty_map[gy][gx] = sum_real;
                min_b = min_b.min(sum_real);
                max_b = max_b.max(sum_real);
            }
        }

        let span = (max_b - min_b).max(1e-4);
        for gy in 0..UV_GRID_SIZE {
            for gx in 0..UV_GRID_SIZE {
                self.dirty_map[gy][gx] = ((self.dirty_map[gy][gx] - min_b) / span).clamp(0.0, 1.0);
            }
        }

        if self.clean_enabled {
            self.run_hogbom_clean(&active_uv_list);
        }
    }
}

/// Above this contamination the 21-cm trough can't be measured until the buffer is cleared.
pub const RFI_LIMIT: f32 = 0.25;
/// How clearly the 21-cm dip must stand out to finish chapter 2.
pub const TROUGH_SIGMA: f32 = 3.5;

#[derive(Clone, Serialize, Deserialize)]
pub struct CosmologyPipeline {
    pub fg_spectral_index: f32,
    pub fg_gain_scale: f32,
    pub integrated_hours: f32,
    pub rfi_contamination: f32,
    #[serde(skip)]
    pub raw_sky_k: Vec<f32>,
    #[serde(skip)]
    pub residual_mk: Vec<f32>,
    pub trough_snr: f32,
}

impl CosmologyPipeline {
    pub fn new() -> Self {
        Self {
            fg_spectral_index: 2.35,
            fg_gain_scale: 0.92,
            integrated_hours: 12.0,
            rfi_contamination: 0.0,
            raw_sky_k: vec![0.0; COSMO_BINS],
            residual_mk: vec![0.0; COSMO_BINS],
            trough_snr: 0.0,
        }
    }

    pub fn freq_mhz(bin: usize) -> f32 {
        10.0 + (bin as f32 / (COSMO_BINS - 1) as f32) * 18.0
    }

    /// How far each point scatters. Four times the data halves it.
    pub fn noise_mk(&self, detector_k: f32) -> f32 {
        420.0 / self.integrated_hours.max(0.5).sqrt() * (detector_k / 4.2)
    }

    pub fn clear_buffer(&mut self) {
        self.integrated_hours = 0.0;
        self.rfi_contamination = 0.0;
        self.trough_snr = 0.0;
    }

    pub fn update(&mut self, inst: &InstrumentState, truth: &UniverseTruth, dt: f32, rng: &mut StdRng) {
        if self.raw_sky_k.len() != COSMO_BINS {
            self.raw_sky_k = vec![0.0; COSMO_BINS];
            self.residual_mk = vec![0.0; COSMO_BINS];
        }

        let clean_window =
            inst.high_voltage_enabled && inst.cryo_temp_k < 8.0 && truth.l2_relay_elevation_deg <= 0.0;

        if clean_window {
            self.integrated_hours = (self.integrated_hours + dt * 4.5).min(500.0);
        } else if inst.high_voltage_enabled && truth.l2_relay_elevation_deg > 12.0 {
            self.rfi_contamination = (self.rfi_contamination + dt * 0.08).min(1.0);
        }

        let radiometer_noise_mk = self.noise_mk(inst.cryo_temp_k);
        let noise_dist = Normal::new(0.0, radiometer_noise_mk).unwrap();

        let true_beta = 2.55_f32;
        let fg_ref_k = 18_500.0_f32;
        let mut min_trough = 0.0_f32;

        // Once the operator's model is close, the pipeline fits out what foreground is left.
        // Otherwise a 0.1% gain error (~18 K) would swamp the 165 mK trough.
        let fg_err = (self.fg_spectral_index - true_beta).abs() * 10.0
            + (self.fg_gain_scale - 1.0).abs() * 25.0;
        let fg_fitted = fg_err < 0.35;

        for i in 0..COSMO_BINS {
            let freq_mhz = Self::freq_mhz(i);
            let ratio = freq_mhz / 15.0;
            let true_fg_k = fg_ref_k * ratio.powf(-true_beta);
            let cosmo_21cm_mk = -165.0 * (-0.5 * ((freq_mhz - 16.8) / 2.1).powi(2)).exp();
            let model_fg_k = fg_ref_k * self.fg_gain_scale * ratio.powf(-self.fg_spectral_index);

            let rfi_spike_mk = if self.rfi_contamination > 0.05 && (i == 22 || i == 41) {
                self.rfi_contamination * 240.0
            } else {
                0.0
            };

            self.raw_sky_k[i] = true_fg_k + (cosmo_21cm_mk / 1000.0);
            let fg_left_k = if fg_fitted { 0.0 } else { true_fg_k - model_fg_k };
            let res_mk = fg_left_k * 1000.0
                + cosmo_21cm_mk
                + rfi_spike_mk
                + noise_dist.sample(rng);
            self.residual_mk[i] = res_mk;

            if (freq_mhz - 16.8).abs() < 1.5 {
                min_trough = min_trough.min(res_mk);
            }
        }

        if fg_fitted && self.rfi_contamination < RFI_LIMIT {
            self.trough_snr = ((-min_trough) / radiometer_noise_mk.max(8.0)).clamp(0.0, 18.0);
        } else {
            self.trough_snr = 0.0;
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct RoverState {
    pub pos_m: [f32; 2],
    pub target_m: [f32; 2],
    pub battery_pct: f32,
    pub wheel_current_a: f32,
    pub status_text: String,
    pub active_task: Option<String>,
    pub task_progress_sec: f32,
}

impl RoverState {
    pub fn new() -> Self {
        Self {
            pos_m: [40.0, -40.0],
            target_m: [40.0, -40.0],
            battery_pct: 94.0,
            wheel_current_a: 0.4,
            status_text: "IDLE // STATION PAD".into(),
            active_task: None,
            task_progress_sec: 0.0,
        }
    }

    pub fn update(
        &mut self,
        dt: f32,
        node_xy_m: &[[f32; 2]; 5],
        inst: &mut InstrumentState,
        facility: &mut FacilityState,
        event_log: &mut Option<String>,
    ) {
        let dx = self.target_m[0] - self.pos_m[0];
        let dy = self.target_m[1] - self.pos_m[1];
        let dist = (dx * dx + dy * dy).sqrt();

        if dist > 4.0 && self.battery_pct > 2.0 {
            let speed_m_s = 28.0;
            let step = (speed_m_s * dt).min(dist);
            self.pos_m[0] += (dx / dist) * step;
            self.pos_m[1] += (dy / dist) * step;
            self.wheel_current_a = 4.8 + (self.pos_m[0] * 0.02).sin().abs() * 1.4;
            self.battery_pct = (self.battery_pct - 0.18 * dt).max(0.0);
            self.status_text = format!(
                "TRAVERSING -> ({:.0}, {:.0})m | DIST {:.0}m",
                self.target_m[0], self.target_m[1], dist
            );
        } else {
            self.wheel_current_a = 0.35;
            if let Some(task) = self.active_task.clone() {
                self.task_progress_sec += dt;
                self.status_text = format!("EXECUTING {} ({:.1}/3.0s)", task, self.task_progress_sec);
                if self.task_progress_sec >= 3.0 {
                    self.active_task = None;
                    self.task_progress_sec = 0.0;
                    if task == "REPAIR" {
                        let mut repaired_any = false;
                        for n in 0..5 {
                            let ndx = node_xy_m[n][0] - self.pos_m[0];
                            let ndy = node_xy_m[n][1] - self.pos_m[1];
                            if (ndx * ndx + ndy * ndy).sqrt() < 45.0 {
                                inst.array_node_health[n] = 100.0;
                                inst.array_nodes_online[n] = true;
                                repaired_any = true;
                                *event_log = Some(format!(
                                    "ROVER: DIPOLE NODE-{} PREAMP REPLACED & RE-CALIBRATED (100% HP)",
                                    n
                                ));
                            }
                        }
                        if !repaired_any {
                            *event_log = Some(
                                "ROVER: NO DIPOLE NODE WITHIN 45m — MOVE CLOSER TO A NODE".into(),
                            );
                        }
                    } else if task == "CLEAN" {
                        facility.optical_dust_pct = 0.0;
                        facility.radiator_health_pct =
                            (facility.radiator_health_pct + 12.0).min(100.0);
                        *event_log = Some(
                            "ROVER: ELECTROSTATIC DUST BRUSHED FROM OPTICAL & RADIATOR SURFACES"
                                .into(),
                        );
                    }
                    self.status_text = "TASK COMPLETE // STANDBY".into();
                }
            } else {
                let base_dist = (self.pos_m[0].powi(2) + self.pos_m[1].powi(2)).sqrt();
                if base_dist < 65.0 {
                    self.battery_pct = (self.battery_pct + 1.5 * dt).min(100.0);
                    self.status_text = "DOCKED // INDUCTIVE PAD CHARGING".into();
                } else {
                    self.status_text = "HOLDING POSITION // TELEMETRY NOMINAL".into();
                }
            }
        }
    }
}

pub struct TelemetryFrame {
    pub frame_id: u32,
    pub subsystem: &'static str,
    pub bytes: [u8; 32],
    pub computed_crc: u16,
    pub packet_crc: u16,
    pub spoof_flag: bool,
    pub quarantined: bool,
}

pub struct FrameInspector {
    pub frames: VecDeque<TelemetryFrame>,
    pub next_id: u32,
    pub frame_timer: f32,
    pub spoof_detected_count: u32,
    pub quarantined_count: u32,
}

#[derive(Debug, PartialEq)]
pub enum QuarantineResult {
    Done,
    AlreadyDone,
    FrameIsValid,
    NotFound,
}

impl FrameInspector {
    pub fn quarantine(&mut self, frame_id: u32) -> QuarantineResult {
        match self.frames.iter_mut().find(|f| f.frame_id == frame_id) {
            None => QuarantineResult::NotFound,
            Some(f) if f.quarantined => QuarantineResult::AlreadyDone,
            Some(f) if f.computed_crc == f.packet_crc => QuarantineResult::FrameIsValid,
            Some(f) => {
                f.quarantined = true;
                self.quarantined_count += 1;
                QuarantineResult::Done
            }
        }
    }

    pub fn new() -> Self {
        Self {
            frames: VecDeque::with_capacity(18),
            next_id: 1024,
            frame_timer: 0.0,
            spoof_detected_count: 0,
            quarantined_count: 0,
        }
    }

    pub fn crc16_ccitt(data: &[u8]) -> u16 {
        let mut crc: u16 = 0xFFFF;
        for &b in data {
            crc ^= (b as u16) << 8;
            for _ in 0..8 {
                if (crc & 0x8000) != 0 {
                    crc = (crc << 1) ^ 0x1021;
                } else {
                    crc <<= 1;
                }
            }
        }
        crc
    }

    pub fn update(&mut self, dt: f32, truth: &UniverseTruth, anomaly_stage: u8, rng: &mut StdRng) {
        self.frame_timer += dt;
        if self.frame_timer < 0.75 {
            return;
        }
        self.frame_timer = 0.0;

        let id = self.next_id;
        self.next_id += 1;

        let subsystems = ["VLF-ADC", "SEIS-NET", "L2-RELAY", "CRYO-BUS"];
        let sub = subsystems[(id as usize) % subsystems.len()];

        let mut bytes = [0u8; 32];
        bytes[0] = 0xEB;
        bytes[1] = 0x90;
        bytes[2..6].copy_from_slice(&id.to_be_bytes());
        let met_u32 = truth.mission_time_sec as u32;
        bytes[6..10].copy_from_slice(&met_u32.to_be_bytes());

        for b in &mut bytes[10..30] {
            *b = rng.gen::<u8>();
        }

        let inject_spoof = (anomaly_stage >= 1 && id % 5 == 0)
            || (truth.l2_relay_elevation_deg > 18.0 && id % 7 == 0);

        let computed_crc = Self::crc16_ccitt(&bytes[0..30]);
        let packet_crc = if inject_spoof {
            bytes[14] = 0xFF;
            bytes[15] = 0xFF;
            bytes[16] = 0x00;
            self.spoof_detected_count += 1;
            computed_crc ^ 0x4A1F
        } else {
            computed_crc
        };

        bytes[30..32].copy_from_slice(&packet_crc.to_be_bytes());

        if self.frames.len() >= 18 {
            self.frames.pop_front();
        }
        self.frames.push_back(TelemetryFrame {
            frame_id: id,
            subsystem: sub,
            bytes,
            computed_crc,
            packet_crc,
            spoof_flag: inject_spoof,
            quarantined: false,
        });
    }
}