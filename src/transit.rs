//! Finding planets: a planet crossing its star dims it, and the depth of the dip gives its size.

use crate::truth::phase_at;
use serde::{Deserialize, Serialize};

pub struct Star {
    pub name: &'static str,
    pub planet: &'static str,
    pub star_radius_suns: f32,
    pub planet_radius_earths: f32,
    pub light_years: u32,
    pub story: &'static str,
}

pub const STARS: &[Star] = &[
    Star { name: "HD 209458", planet: "HD 209458 b", star_radius_suns: 1.19, planet_radius_earths: 15.2, light_years: 157,
        story: "In 1999 this became the first planet ever seen crossing its star. It is so close in that its air is boiling away into space." },
    Star { name: "GJ 1214", planet: "GJ 1214 b", star_radius_suns: 0.215, planet_radius_earths: 2.74, light_years: 48,
        story: "Bigger than Earth, smaller than Neptune, and wrapped in haze. Our own Solar System has nothing like it." },
    Star { name: "TRAPPIST-1", planet: "TRAPPIST-1 e", star_radius_suns: 0.119, planet_radius_earths: 0.92, light_years: 41,
        story: "One of seven rocky worlds around a star barely larger than Jupiter. This one gets about as much warmth as it would need for seas." },
    Star { name: "WASP-39", planet: "WASP-39 b", star_radius_suns: 0.92, planet_radius_earths: 14.3, light_years: 700,
        story: "A puffy giant as wide as Jupiter but far lighter. The Webb telescope found carbon dioxide in its air, the first time on any planet beyond the Sun's." },
    Star { name: "LHS 1140", planet: "LHS 1140 b", star_radius_suns: 0.216, planet_radius_earths: 1.73, light_years: 49,
        story: "A dense world in its star's temperate zone. It may be a snowball with one round patch of open ocean that always faces its sun." },
    Star { name: "K2-18", planet: "K2-18 b", star_radius_suns: 0.445, planet_radius_earths: 2.61, light_years: 124,
        story: "A shallow dip, hard to measure. There is methane and carbon dioxide in its air, and a long argument about what that means." },
];

/// One orbit, squeezed into this many seconds of play.
pub const ORBIT_SEC: f32 = 20.0;
pub const BINS: usize = 100;
/// How close the measured radius must be.
const TOLERANCE: f32 = 0.10;
const MIN_ORBITS: f32 = 1.5;
const EARTHS_PER_SUN: f32 = 109.1;

impl Star {
    pub fn depth(&self) -> f32 {
        (self.planet_radius_earths / (self.star_radius_suns * EARTHS_PER_SUN)).powi(2)
    }

    pub fn planet_radius_for(&self, depth: f32) -> f32 {
        depth.max(0.0).sqrt() * self.star_radius_suns * EARTHS_PER_SUN
    }
}

/// Share of the planet that is in front of the star at this point in the orbit, 0 to 1.
fn cover(phase: f32) -> f32 {
    let from_mid = (phase - 0.5).abs();
    ((0.085 - from_mid) / 0.015).clamp(0.0, 1.0)
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PlanetHunt {
    pub star: usize,
    pub guess_depth: f32,
    #[serde(skip)]
    sums: Vec<(f32, u32)>,
    #[serde(skip)]
    pub watched_sec: f32,
    /// A made-up star, for the academy.
    #[serde(skip)]
    practice: Option<&'static Star>,
}

impl Default for PlanetHunt {
    fn default() -> Self {
        Self { star: 0, guess_depth: 0.004, sums: Vec::new(), watched_sec: 0.0, practice: None }
    }
}

pub enum Verdict {
    NeedMoreData,
    TooBig(f32),
    TooSmall(f32),
    Found,
}

impl PlanetHunt {
    pub fn target(&self) -> &'static Star {
        self.practice.unwrap_or(&STARS[self.star.min(STARS.len() - 1)])
    }

    pub fn practise(star: &'static Star) -> Self {
        Self { practice: Some(star), ..Self::default() }
    }

    pub fn choose(&mut self, star: usize) {
        *self = Self { star, guess_depth: self.guess_depth, ..Self::default() };
    }

    pub fn orbits(&self) -> f32 {
        self.watched_sec / ORBIT_SEC
    }

    /// Takes one brightness reading. `noise` is this reading's random error.
    pub fn observe(&mut self, t_sec: f64, dt: f32, noise: f32) -> f32 {
        let phase = phase_at(t_sec, ORBIT_SEC);
        let flux = 1.0 - self.target().depth() * cover(phase) + noise;
        self.sums.resize(BINS, (0.0, 0));
        let bin = &mut self.sums[((phase * BINS as f32) as usize).min(BINS - 1)];
        bin.0 += flux;
        bin.1 += 1;
        self.watched_sec += dt;
        flux
    }

    /// All orbits so far laid on top of each other.
    pub fn folded(&self) -> Vec<[f64; 2]> {
        self.sums
            .iter()
            .enumerate()
            .filter(|(_, (_, n))| *n > 0)
            .map(|(i, (sum, n))| [(i as f64 + 0.5) / BINS as f64, (*sum / *n as f32) as f64])
            .collect()
    }

    pub fn judge(&self) -> Verdict {
        let star = self.target();
        let radius = star.planet_radius_for(self.guess_depth);
        let ratio = radius / star.planet_radius_earths;
        if self.orbits() < MIN_ORBITS {
            Verdict::NeedMoreData
        } else if ratio > 1.0 + TOLERANCE {
            Verdict::TooBig(radius)
        } else if ratio < 1.0 - TOLERANCE {
            Verdict::TooSmall(radius)
        } else {
            Verdict::Found
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dips_have_believable_depths() {
        for s in STARS {
            assert!((0.002..0.025).contains(&s.depth()), "{} {}", s.name, s.depth());
            assert!((s.planet_radius_for(s.depth()) - s.planet_radius_earths).abs() < 0.01);
        }
    }

    #[test]
    fn measuring_the_folded_dip_finds_every_planet() {
        for star in 0..STARS.len() {
            let mut h = PlanetHunt::default();
            h.choose(star);
            assert!(matches!(h.judge(), Verdict::NeedMoreData));
            for n in 0..(40 * 60) {
                let noise = if n % 2 == 0 { 0.0012 } else { -0.0012 };
                h.observe(1.797e9 + n as f64 / 60.0, 1.0 / 60.0, noise);
            }
            // Read the floor of the dip off the plot, as a player would
            let floor: Vec<f64> =
                h.folded().iter().filter(|p| (p[0] - 0.5).abs() < 0.05).map(|p| p[1]).collect();
            h.guess_depth = 1.0 - (floor.iter().sum::<f64>() / floor.len() as f64) as f32;
            assert!(matches!(h.judge(), Verdict::Found), "{}", STARS[star].name);
            h.guess_depth *= 1.5;
            assert!(matches!(h.judge(), Verdict::TooBig(_)));
        }
    }
}
