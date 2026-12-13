//! Real earthquakes on the F2 seismometers.
//!
//! A real quake shows as a slow swell on all three vaults at once. A local event is a fast
//! rattle that reaches each vault at a different time.

use crate::observatory::Quake;
use std::collections::VecDeque;

/// Weaker quakes are lost in the instrument noise.
pub const MIN_MAGNITUDE: f32 = 4.5;
/// A quake first reported later than this is listed, but not played as news.
const NEWS_SEC: f64 = 3600.0;
const SWELL_SEC: f32 = 20.0;

/// Height of the swell on the traces. Real ground motion grows tenfold per magnitude; this is
/// squeezed to about threefold so that both M5 and M7 fit on one screen.
pub fn swell_height(magnitude: f32) -> f32 {
    if magnitude < MIN_MAGNITUDE {
        return 0.0;
    }
    (0.06 * 10f32.powf(0.5 * (magnitude - 5.0))).min(0.9)
}

pub struct Swell {
    pub quake: Quake,
    pub replay: bool,
    age_sec: f32,
}

#[derive(Default)]
pub struct Earthquakes {
    pub playing: Option<Swell>,
    waiting: VecDeque<Quake>,
    heard: Vec<Quake>,
}

impl Earthquakes {
    /// Queues quakes that have just happened and returns them, oldest first.
    pub fn notice(&mut self, reported: &[Quake], unix_now: f64) -> Vec<Quake> {
        let mut news: Vec<Quake> = Vec::new();
        for q in reported.iter().filter(|q| q.magnitude >= MIN_MAGNITUDE) {
            if !self.heard.iter().any(|h| same_quake(h, q)) {
                self.heard.push(q.clone());
                if unix_now - q.unix_sec < NEWS_SEC {
                    news.push(q.clone());
                }
            }
        }
        self.heard.retain(|h| unix_now - h.unix_sec < 2.0 * 86_400.0);
        news.sort_by(|a, b| a.unix_sec.total_cmp(&b.unix_sec));
        self.waiting.extend(news.iter().cloned());
        news
    }

    pub fn replay(&mut self, quake: Quake) {
        self.playing = Some(Swell { quake, replay: true, age_sec: 0.0 });
    }

    /// Moves on by `dt` and returns the ground motion to add to every vault.
    pub fn step(&mut self, dt: f32) -> f32 {
        if self.playing.as_ref().is_some_and(|s| s.age_sec > SWELL_SEC) {
            self.playing = None;
        }
        if self.playing.is_none() {
            self.playing = self
                .waiting
                .pop_front()
                .map(|quake| Swell { quake, replay: false, age_sec: 0.0 });
        }
        let Some(swell) = &mut self.playing else {
            return 0.0;
        };
        swell.age_sec += dt;
        let t = swell.age_sec;
        // Builds to full height in 3 s, then dies away.
        let envelope = (t / 3.0) * (1.0 - t / 3.0).exp();
        swell_height(swell.quake.magnitude) * envelope * (t * 4.0).sin()
    }
}

/// USGS revises the id, place and size of a quake in the minutes after it.
fn same_quake(a: &Quake, b: &Quake) -> bool {
    a.id == b.id
        || ((a.unix_sec - b.unix_sec).abs() < 60.0
            && (a.lat - b.lat).abs() < 2.0
            && crate::observatory::wrap_lon(a.lon - b.lon).abs() < 2.0)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn quake(id: &str, magnitude: f32, unix_sec: f64) -> Quake {
        Quake {
            id: id.into(),
            magnitude,
            place: "199 km NW of Tobelo, Indonesia".into(),
            unix_sec,
            lat: 3.1,
            lon: 126.9,
            depth_km: 51.0,
        }
    }

    #[test]
    fn bigger_quakes_make_bigger_swells() {
        assert_eq!(swell_height(4.4), 0.0);
        assert!(swell_height(4.5) > 0.02);
        assert!(swell_height(6.0) > 3.0 * swell_height(5.0));
        assert_eq!(swell_height(9.5), 0.9);
        let peak = |magnitude| {
            let mut e = Earthquakes::default();
            e.replay(quake("a", magnitude, 0.0));
            (0..600).map(|_| e.step(1.0 / 60.0).abs()).fold(0.0, f32::max)
        };
        let m7 = peak(7.0);
        assert!((0.5..=0.61).contains(&m7), "{m7}");
    }

    #[test]
    fn only_fresh_strong_quakes_are_news_and_only_once() {
        let now = 1_797_152_901.0;
        let mut e = Earthquakes::default();
        let list = [
            quake("new", 5.2, now - 300.0),
            quake("old", 6.5, now - 7200.0),
            quake("weak", 3.0, now - 60.0),
        ];
        let ids = |v: Vec<Quake>| v.into_iter().map(|q| q.id).collect::<Vec<_>>();
        assert_eq!(ids(e.notice(&list, now)), ["new"]);
        assert!(e.notice(&list, now).is_empty());
        // The same quake, revised
        assert!(e.notice(&[quake("renamed", 5.4, now - 305.0)], now).is_empty());
    }

    #[test]
    fn swells_play_one_after_another_then_stop() {
        let now = 1_797_152_901.0;
        let mut e = Earthquakes::default();
        e.notice(&[quake("b", 5.0, now - 100.0), quake("a", 5.0, now - 900.0)], now);
        let mut order = Vec::new();
        for _ in 0..(45 * 30) {
            e.step(1.0 / 30.0);
            if let Some(s) = &e.playing {
                if order.last() != Some(&s.quake.id) {
                    order.push(s.quake.id.clone());
                }
            }
        }
        assert_eq!(order, ["a", "b"]);
        assert!(e.playing.is_none());
    }
}
