//! Where and what ANOMALY-09 is. New games roll a random one; saves keep theirs.

use rand::Rng;
use serde::{Deserialize, Serialize};

/// Radius of the search area Earth gives the player.
pub const SEARCH_RADIUS_DEG: f32 = 15.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnomalyProfile {
    pub ra_deg: f32,
    pub dec_deg: f32,
    pub freq_mhz: f32,
    pub period_sec: f32,
    pub dm: f32,
    /// Centre of the search area, deliberately off target.
    pub search_ra_deg: f32,
    pub search_dec_deg: f32,
}

impl AnomalyProfile {
    /// The fixed anomaly every game had before they were randomised. Old saves use it.
    pub fn classic() -> Self {
        Self {
            ra_deg: 266.41,
            dec_deg: -29.00,
            freq_mhz: 8.65,
            period_sec: 1.6180,
            dm: 142.50,
            search_ra_deg: 266.41,
            search_dec_deg: -29.00,
        }
    }

    /// `avoid` lists catalogued (RA, DEC) positions whose signals could be mistaken for it.
    pub fn random(rng: &mut impl Rng, avoid: &[(f32, f32)]) -> Self {
        let round = |v: f32, step: f32| (v / step).round() * step;

        // Far enough from other sources that none is in the beam anywhere in the search area.
        let (ra_deg, dec_deg) = loop {
            let ra = round(rng.gen_range(35.0..325.0), 0.01);
            let dec = round(rng.gen_range(-60.0..60.0), 0.01);
            if avoid.iter().all(|&(r, d)| (ra - r).hypot(dec - d) > 55.0) {
                break (ra, dec);
            }
        };
        // Off target, so the player has to hunt, but with the anomaly well inside the area.
        let angle = rng.gen_range(0.0..std::f32::consts::TAU);
        let offset = rng.gen_range(8.0..13.0);

        // Away from the reference pulsar's 14.2 MHz, so the receiver must be retuned.
        let freq_mhz = loop {
            let f = round(rng.gen_range(5.0..25.0), 0.05);
            if (f - 14.2_f32).abs() > 4.0 {
                break f;
            }
        };
        // A period that is a whole number of video frames always samples the same few phases,
        // so the fold never fills in. Keep clear of those.
        let period_sec = loop {
            let p = round(rng.gen_range(1.15..2.80), 0.0001);
            let frames = p * 30.0;
            if (frames - frames.round()).abs() > 0.25 {
                break p;
            }
        };
        Self {
            ra_deg,
            dec_deg,
            freq_mhz,
            period_sec,
            dm: round(rng.gen_range(60.0..185.0), 0.1),
            search_ra_deg: (ra_deg + offset * angle.cos()).round(),
            search_dec_deg: (dec_deg + offset * angle.sin()).round(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};

    #[test]
    fn random_anomalies_differ_and_stay_findable() {
        let avoid = [(53.24, 54.57), (112.40, 21.15)];
        let mut seen: Vec<AnomalyProfile> = Vec::new();
        for seed in 0..500 {
            let a = AnomalyProfile::random(&mut StdRng::seed_from_u64(seed), &avoid);
            let off = (a.ra_deg - a.search_ra_deg).hypot(a.dec_deg - a.search_dec_deg);
            assert!((7.0..14.0).contains(&off), "{a:?}");
            assert!((15.0..345.0).contains(&a.search_ra_deg) && a.search_dec_deg.abs() < 75.0);
            assert!(!seen.contains(&a), "repeat: {a:?}");
            seen.push(a);
        }
    }
}
