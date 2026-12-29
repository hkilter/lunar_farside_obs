//! The pulsar atlas: real pulsars the player can find, hear and collect.

use crate::truth::CelestialSource;

pub struct Pulsar {
    pub name: &'static str,
    pub ra_deg: f32,
    pub dec_deg: f32,
    pub period_sec: f32,
    pub dm: f32,
    /// Approximate distance in light years.
    pub light_years: u32,
    pub story: &'static str,
}

const fn psr(
    name: &'static str,
    (ra_deg, dec_deg): (f32, f32),
    period_sec: f32,
    dm: f32,
    light_years: u32,
    story: &'static str,
) -> Pulsar {
    Pulsar { name, ra_deg, dec_deg, period_sec, dm, light_years, story }
}

/// Positions, periods and dispersions follow the published catalogues, rounded.
pub const ATLAS: &[Pulsar] = &[
    psr("B1919+21", (290.44, 21.88), 1.3373, 12.44, 1_000,
        "The first one. Jocelyn Bell Burnell saw it in 1967 as a bit of scruff on a paper chart. Its beat was so even that the team jokingly labelled it LGM-1, for Little Green Men."),
    psr("B0950+08", (148.29, 7.93), 0.2531, 2.97, 850,
        "One of the closest pulsars, beating about four times a second. Its signal crosses so little gas on the way that it arrives almost unsmeared."),
    psr("B1133+16", (174.01, 15.85), 1.1879, 4.84, 1_200,
        "One of the fastest stars known. The explosion that made it threw it across the sky at more than 600 km/s."),
    psr("B0834+06", (129.27, 6.17), 1.2738, 12.86, 2_000,
        "Its radio light twinkles through clouds of gas between the stars. Astronomers use that twinkling to map the clouds themselves."),
    psr("B0809+74", (123.75, 74.48), 1.2922, 5.75, 1_400,
        "The classic drifter. Each beat is made of smaller ones that march steadily across it, like sparks circling the star's magnetic pole."),
    psr("B1237+25", (189.92, 24.90), 1.3824, 9.25, 2_700,
        "Its beat has more parts than most, and it takes a long look to count them. Now and then the whole pattern flips to another shape, stays there for a while, and flips back."),
    psr("B2217+47", (334.95, 47.91), 0.5385, 43.50, 7_800,
        "Found in 1968. Its pulse has slowly changed shape over the years as clumps of gas drifted across our line of sight."),
    psr("B0628-28", (97.71, -28.58), 1.2444, 34.40, 1_000,
        "An old, slow pulsar that still shines in X-rays more brightly than it should."),
    psr("B0525+21", (82.20, 22.00), 3.7455, 50.90, 4_000,
        "A slow giant near the Crab Nebula on the sky. The two were found together in 1968, and for a while people wondered if they were related."),
    psr("B2045-16", (312.15, -16.28), 1.9616, 11.46, 3_000,
        "A slow, steady beat. The beam is a hollow cone with a bright core, and we look straight through it."),
    psr("B0818-13", (125.11, -13.84), 1.2381, 40.90, 6_200,
        "It sometimes falls silent for a few beats. When it returns, it picks up its pattern just where it left off."),
    psr("B1642-03", (251.26, -3.30), 0.3877, 35.70, 13_000,
        "Over the years its timing wanders early and late by a few thousandths of a second, as if something inside the star were shifting."),
    psr("B1749-28", (268.25, -28.11), 0.5626, 50.40, 4_000,
        "It lies toward the centre of the Galaxy. Nothing about it is strange, and that makes it the best test of whether your ears can be trusted."),
];

/// Brightest part of the band for these, clear of the calibration pulsar at 14.2 MHz.
pub const SURVEY_MHZ: f32 = 18.0;

pub fn find(name: &str) -> Option<&'static Pulsar> {
    let want = name.to_uppercase();
    let want = want.trim_start_matches("PSR").trim();
    ATLAS.iter().find(|p| p.name == want)
}

impl Pulsar {
    pub fn source(&self) -> CelestialSource {
        CelestialSource {
            name: self.name,
            ra_deg: self.ra_deg,
            dec_deg: self.dec_deg,
            base_freq_mhz: SURVEY_MHZ,
            flux_jy: 4.6,
            period_sec: self.period_sec,
            dispersion_measure: self.dm,
            pol_angle_rate: 0.9,
            intrinsic_rm: 20.0,
        }
    }
}
