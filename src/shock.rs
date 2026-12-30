//! Racing a solar storm. A shock leaves the Sun ahead of a proton storm and hums as it climbs, and the
//! hum falls because the gas up there is thinner. The player measures the fall, works out when the shock
//! gets here, and can have the masts fold themselves at that time.
//!
//! The Sun's gas thins out here as Leblanc, Dulk and Bougeret measured it in 1998, and the hum is the
//! note of that gas. Speeds are those of real shocks. Real ones slow down on the way, and these don't.
//! The roll is played at thirty times its real speed, and the trip at six hundred.

use crate::app::LunarTerminalApp;
use crate::audio::UiSoundCue;
use crate::faces::{small, Graph};
use crate::screens::{big_button, split};
use crate::story::Card;
use crate::theme::*;
use crate::types::{InstrumentMode, BAND_MHZ};
use crate::weather::{Phase, WARN_SEC};
use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};
use serde::{Deserialize, Serialize};

const SUN_RADIUS_KM: f32 = 696_000.0;
const DISTANCE_KM: f32 = 150e6;
/// Where the hum starts, in Sun radii from its centre. There it is at the top of the band.
const START_RADII: f32 = 1.4;
/// Speeds a shock can have, and the dial.
const SLOWEST: f32 = 800.0;
const FASTEST: f32 = 2200.0;
const DIAL: std::ops::RangeInclusive<f32> = 500.0..=3000.0;
/// Seconds of play to an hour of the trip, and to a minute of the roll.
pub const HOUR_SEC: f64 = 6.0;
const MINUTE_SEC: f64 = 2.0;
/// What the roll shows.
const ROLL_MIN: f32 = 24.0;
const LEAD_MIN: f32 = 1.0;
const FLOOR_MHZ: f32 = 4.0;
/// How far off a time may be and still count as right.
const TOLERANCE: f32 = 0.08;
/// How far the sum may be from what the player's own speed gives.
const SLIP: f32 = 0.05;
/// The masts go down this long before the player's time.
const MARGIN_SEC: f64 = 3.0;

#[derive(Clone, Serialize, Deserialize)]
pub struct Shock {
    speed: f32,
    /// Play time of the flare.
    left_at: f64,
    guess_speed: f32,
    /// Hours after the flare, as the player worked them out.
    pub hours: Option<f32>,
    /// It has arrived, or gone by.
    pub came: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Shocks {
    /// The one on its way, or the last one, so that its roll can still be looked at.
    now: Option<Shock>,
    /// Arrivals the player had right.
    pub called: u32,
    /// The closest, in hours.
    pub best_h: Option<f32>,
    /// The masts fold themselves at the player's time.
    timer: bool,
    /// They have done so, and nobody has raised them since.
    timer_stowed: bool,
    /// F1 is showing the roll.
    #[serde(skip)]
    pub open: bool,
    #[serde(skip)]
    guess_h: Option<f32>,
}

/// The note of the Sun's gas at a height, in MHz.
fn hum_mhz(radii: f32) -> f32 {
    let r2 = radii * radii;
    let per_cm3 = 3.3e5 / r2 + 4.1e6 / (r2 * r2) + 8.0e7 / (r2 * r2 * r2);
    8.98e-3 * per_cm3.sqrt()
}

/// The hum of a shock with this speed, so many minutes after the flare.
fn hum_after(speed: f32, minutes: f32) -> f32 {
    hum_mhz(START_RADII + speed * minutes * 60.0 / SUN_RADIUS_KM)
}

fn trip_hours(speed: f32) -> f32 {
    DISTANCE_KM / speed / 3600.0
}

impl Shock {
    fn arrives_at(&self) -> f64 {
        self.left_at + trip_hours(self.speed) as f64 * HOUR_SEC
    }

    fn minutes(&self, now: f64) -> f32 {
        ((now - self.left_at) / MINUTE_SEC) as f32
    }

    /// Seconds of play until the player's own time.
    fn mine_in_sec(&self, now: f64) -> Option<f64> {
        self.hours.map(|h| self.left_at + h as f64 * HOUR_SEC - now)
    }
}

impl Shocks {
    fn on_its_way(&self) -> Option<&Shock> {
        self.now.as_ref().filter(|s| !s.came)
    }

    pub fn is_on_its_way(&self) -> bool {
        self.on_its_way().is_some()
    }

    /// For the strip under the tabs.
    pub fn banner(&self, now: f64) -> Option<String> {
        let left = self.on_its_way()?.mine_in_sec(now)?;
        Some(if left > 0.0 {
            format!(" BY YOUR SUM, STORM IN {}:{:02} ", left as u32 / 60, left as u32 % 60)
        } else {
            " BY YOUR SUM IT IS LATE ".into()
        })
    }

    /// Brightens the newest waterfall row where the hum is now.
    pub fn paint_row(&self, row: &mut [f32], now: f64) {
        let Some(s) = self.on_its_way() else { return };
        let mhz = hum_after(s.speed, s.minutes(now));
        if !(FLOOR_MHZ..BAND_MHZ).contains(&mhz) {
            return;
        }
        let n = row.len();
        for (k, db) in row.iter_mut().enumerate() {
            let at = (k as f32 + 0.5) / n as f32 * BAND_MHZ;
            if (at / mhz).ln().abs() < 0.04 {
                *db += 15.0;
            }
        }
    }
}

impl LunarTerminalApp {
    /// A frozen burst needs the whole of F1, so it comes before the roll.
    pub(crate) fn shows_shock(&self) -> bool {
        self.inst.mode == InstrumentMode::VlfRadioArray && self.progress.shock.open && self.progress.bursts.held.is_none()
    }

    /// Called after the storm itself, which keeps its own time: the shock leaves early enough to
    /// arrive with it.
    pub(crate) fn update_shock(&mut self) {
        let now = self.progress.played_sec;
        let phase = self.progress.storm.phase;
        if self.progress.shock.timer_stowed && !self.progress.storm.stowed {
            self.progress.shock.timer_stowed = false;
        }
        if !self.progress.shock.is_on_its_way() {
            if phase == Phase::Clear {
                self.progress.shock.timer = false;
                self.watch_for_a_shock(now);
            } else {
                self.stow_at_my_time(now);
            }
            return;
        }
        self.stow_at_my_time(now);
        let arrives_at = self.progress.shock.now.as_ref().map_or(now, |s| s.arrives_at());
        if phase == Phase::Raging {
            self.shock_arrives();
        } else if now > arrives_at + 3.0 {
            // Night has fallen since, or something in the story has kept the storm away.
            let s = &mut self.progress.shock;
            s.now.as_mut().unwrap().came = true;
            s.timer = false;
            self.push_log("SHOCK: IT HAS GONE BY, AND NOTHING REACHED THE CRATER");
            if std::mem::take(&mut self.progress.shock.timer_stowed) {
                self.stow_masts(false);
            }
        }
    }

    fn watch_for_a_shock(&mut self, now: f64) {
        let next_at = self.progress.storm.next_at;
        let can = self.campaign.chapter_completed[1]
            && self.campaign.chapter != 4
            && !self.progress.ninth.is_busy()
            && self.inst.high_voltage_enabled
            && self.truth.is_day();
        if !can || next_at == 0.0 {
            return;
        }
        let speed = SLOWEST + (FASTEST - SLOWEST) * scatter(next_at as u32);
        let left_at = next_at + WARN_SEC as f64 - trip_hours(speed) as f64 * HOUR_SEC;
        // Only at the flare itself. A roll with its beginning missing can't be measured.
        if !(left_at..left_at + 1.0).contains(&now) {
            return;
        }
        let s = &mut self.progress.shock;
        s.now = Some(Shock { speed, left_at, guess_speed: *DIAL.end(), hours: None, came: false });
        s.guess_h = None;
        self.audio_bridge.trigger_cue(UiSoundCue::AlertChime);
        if self.progress.shock.called == 0 {
            self.notify("A FLARE ON THE SUN", "Something is humming its way down the band. SHOCK shows the roll", AMBER);
        }
        self.push_log("SPACE-WX: A FLARE ON THE SUN, AND A SHOCK AHEAD OF IT, HUMMING ITS WAY DOWN THE BAND. 'SHOCK' SHOWS THE ROLL. ITS SPEED SAYS WHEN THE STORM GETS HERE");
    }

    fn stow_at_my_time(&mut self, now: f64) {
        let s = &mut self.progress.shock;
        let due = s.now.as_ref().and_then(|x| x.mine_in_sec(now)).is_some_and(|left| left <= MARGIN_SEC);
        if s.timer && due {
            s.timer = false;
            if !self.progress.storm.stowed {
                self.progress.shock.timer_stowed = true;
                self.push_log("MASTS: IT IS THE TIME YOU SAID");
                self.stow_masts(true);
            }
        }
    }

    fn shock_arrives(&mut self) {
        let s = &mut self.progress.shock;
        let Some(shock) = &mut s.now else { return };
        shock.came = true;
        let took = trip_hours(shock.speed);
        let Some(said) = shock.hours else { return };
        let off = (said - took).abs();
        if off / took > TOLERANCE {
            let which = if said > took { "FASTER" } else { "SLOWER" };
            self.push_log(&format!(
                "SHOCK: YOU SAID {said:.1} HOURS, AND IT TOOK {took:.1}. IT WAS {which} THAN YOUR CURVE. THE ROLL IS STILL THERE TO LOOK AT"
            ));
            return;
        }
        s.called += 1;
        let best = s.best_h.is_none_or(|b| off <= b);
        s.best_h = Some(s.best_h.map_or(off, |b| b.min(off)));
        let first = s.called == 1;
        if best {
            self.progress.known.note("shock", said);
            self.progress.known.note("shock took", took);
        }
        self.audio_bridge.trigger_cue(UiSoundCue::Discovery);
        self.push_log(&format!("SHOCK: YOU SAID {said:.1} HOURS, AND IT TOOK {took:.1}"));
        if first {
            self.card = Some(Card::new(
                "THE STORM IS HERE",
                "When you said",
                &[
                    &format!("You said {said:.1} hours, and it took {took:.1}. It crossed a hundred and fifty million kilometres to get here, and you were expecting it."),
                    "You never saw it. You heard a note fall, and knew from that how fast it was climbing out of the Sun, and the rest was division.",
                    "The station's own alarm goes off 25 seconds ahead. It sounded a little put out.",
                ],
                "HOLD ON TO SOMETHING",
            ));
        } else {
            self.notify("WHEN YOU SAID", &format!("{said:.1} hours, and it took {took:.1}"), GREEN);
        }
    }

    /// SHOCK, alone, with a speed for the curve, or with the hours the trip takes.
    pub(crate) fn shock_command(&mut self, args: &[&str]) {
        const USAGE: &str = "ERR: USE SHOCK, SHOCK SPEED <KM/S> OR SHOCK <HOURS>";
        if self.progress.shock.now.is_none() {
            self.push_log("SHOCK: NOTHING ON THE ROLL. AFTER CHAPTER 2, BY DAY, ONE COMES AHEAD OF MOST PROTON STORMS");
            return;
        }
        let number = |w: Option<&&str>| w.and_then(|w| w.parse::<f32>().ok()).filter(|v| v.is_finite() && *v > 0.0);
        match args {
            [] => {
                self.switch_mode(InstrumentMode::VlfRadioArray);
                self.progress.stranger.open = false;
                self.progress.shock.open = true;
                if self.progress.bursts.held.is_some() {
                    self.push_log("SHOCK: THERE IS A BURST ON THE SCREEN. RECORD IT OR LET IT GO, AND THE ROLL IS BEHIND IT");
                }
            }
            [word, ..] if word.eq_ignore_ascii_case("SPEED") => match number(args.get(1)) {
                Some(v) => {
                    let v = v.clamp(*DIAL.start(), *DIAL.end());
                    self.progress.shock.now.as_mut().unwrap().guess_speed = v;
                    self.push_log(&format!("SHOCK: CURVE DRAWN FOR {v:.0} km/s"));
                }
                None => self.push_log(USAGE),
            },
            _ => match number(args.first()) {
                Some(h) => self.record_arrival(h),
                None => self.push_log(USAGE),
            },
        }
    }

    fn record_arrival(&mut self, hours: f32) {
        let now = self.progress.played_sec;
        let shock = self.progress.shock.now.as_mut().unwrap();
        if shock.came || self.progress.storm.phase != Phase::Clear {
            self.push_log("SHOCK: TOO LATE TO SAY. THE ALARM HAS SAID IT FOR YOU");
            return;
        }
        let by_curve = trip_hours(shock.guess_speed);
        if (hours / by_curve - 1.0).abs() > SLIP {
            let what = if hours > by_curve { "LESS" } else { "MORE" };
            let v = shock.guess_speed;
            self.push_log(&format!(
                "SHOCK: CHECK THE SUM. AT {v:.0} km/s IT TAKES {what} THAN {hours:.1} HOURS. 150 MILLION km, DIVIDED BY THE SPEED, DIVIDED BY 3600"
            ));
            return;
        }
        if hours as f64 * HOUR_SEC < now - shock.left_at {
            self.push_log("SHOCK: THAT WOULD BE BEFORE NOW, AND IT ISN'T HERE. LOOK AT THE CURVE AGAIN");
            return;
        }
        shock.hours = Some(hours);
        self.audio_bridge.trigger_cue(UiSoundCue::ConfirmAck);
        self.push_log(&format!("SHOCK: STORM EXPECTED {hours:.1} HOURS AFTER THE FLARE. IT WILL SAY WHETHER YOU ARE RIGHT. 'MASTS TIMER' FOLDS THE MASTS AT THAT TIME"));
    }

    /// MASTS TIMER
    pub(crate) fn masts_timer(&mut self) {
        let s = &mut self.progress.shock;
        if s.on_its_way().is_none_or(|x| x.hours.is_none()) {
            self.push_log("MASTS: THE TIMER NEEDS A TIME. MEASURE A SHOCK FIRST ('SHOCK')");
            return;
        }
        s.timer = !s.timer;
        let on = s.timer;
        self.push_log(if on {
            "MASTS: THEY WILL FOLD THEMSELVES AT YOUR TIME, AND COME UP AFTER THE STORM. THEY TRUST YOU"
        } else {
            "MASTS: TIMER OFF"
        });
    }

    /// The way in from F1, above the sky.
    pub(crate) fn draw_shock_shelf(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(mono("A SHOCK HAS LEFT THE SUN", 11.0, AMBER));
            if ui.small_button(mono("OPEN THE ROLL", 10.5, TEXT)).clicked() {
                self.execute_command("SHOCK");
            }
        });
    }

    /// F1 while it shows the roll.
    pub(crate) fn draw_shock(&mut self, ui: &mut egui::Ui) {
        let Some(shock) = self.progress.shock.now.clone() else {
            self.progress.shock.open = false;
            return;
        };
        let now = self.progress.played_sec;
        let (main, mut side) = split(ui, 330.0);
        let mut left = ui.new_child(egui::UiBuilder::new().max_rect(main));
        left.label(mono("THE BAND SINCE JUST BEFORE THE FLARE, LOW NOTES AT THE BOTTOM", 11.5, TEXT));
        let (rect, _) = left.allocate_exact_size(left.available_size(), egui::Sense::hover());
        draw_roll(&left.painter_at(rect), rect, &shock, now);

        egui::ScrollArea::vertical().auto_shrink(false).show(&mut side, |ui| {
            let waiting = !shock.came && self.progress.storm.phase == Phase::Clear;
            ui.label(prose("A shock from the Sun shakes the gas it climbs through, and the gas hums. Higher up the gas is thinner and the note is lower. The faster the shock, the faster it falls.", 14.0, TEXT));
            ui.add_space(4.0);
            ui.label(mono("1. LAY THE CURVE ON THE HUM", 11.0, DIM));
            ui.spacing_mut().slider_width = 180.0;
            let mut speed = shock.guess_speed;
            if ui.add(egui::Slider::new(&mut speed, DIAL).suffix(" km/s").fixed_decimals(0)).changed() {
                if let Some(s) = &mut self.progress.shock.now {
                    s.guess_speed = speed;
                }
            }
            ui.add_space(4.0);
            ui.label(mono("2. WHEN DOES IT GET HERE?", 11.0, DIM));
            ui.label(prose("The Sun is 150 million km away. Divide that by the speed and you have seconds. 3600 of them make an hour.", 14.0, TEXT));
            let mut hours = self.progress.shock.guess_h.or(shock.hours).unwrap_or(10.0);
            if ui.add(egui::Slider::new(&mut hours, 10.0..=80.0).suffix(" hours").fixed_decimals(1)).changed() {
                self.progress.shock.guess_h = Some(hours);
            }
            if big_button(ui, "RECORD THIS TIME", waiting && self.progress.shock.guess_h.is_some()) {
                self.execute_command(&format!("SHOCK {hours:.1}"));
            }
            ui.add_space(4.0);
            if shock.came {
                let took = trip_hours(shock.speed);
                let said = shock.hours.map_or("YOU DIDN'T SAY".into(), |h| format!("YOU SAID {h:.1}"));
                ui.label(mono(format!("IT TOOK {took:.1} HOURS. {said}"), 11.0, GREEN));
            } else if waiting {
                let gone = (now - shock.left_at) / HOUR_SEC;
                let mine = shock.hours.map_or(String::new(), |h| format!(". YOURS: {h:.1}"));
                ui.label(mono(format!("HOURS SINCE THE FLARE: {gone:.1}{mine}"), 11.0, BLUE));
                if shock.hours.is_some() {
                    let text = if self.progress.shock.timer { "MASTS FOLD AT MY TIME: ON" } else { "MASTS FOLD AT MY TIME: OFF" };
                    if ui.button(mono(text, 11.0, AMBER)).clicked() {
                        self.execute_command("MASTS TIMER");
                    }
                }
            } else {
                ui.label(mono("THE ALARM HAS GONE. IT IS NEARLY HERE", 11.0, RED));
            }
            ui.add_space(4.0);
            ui.label(prose("The roll is played slowly, so that it can be followed. The trip isn't: an hour of it takes six seconds.", 13.0, DIM));
            if ui.button(mono("BACK TO THE SKY", 11.0, TEXT)).clicked() {
                self.progress.shock.open = false;
            }
        });
    }
}

fn draw_roll(p: &egui::Painter, rect: Rect, shock: &Shock, now: f64) {
    let r = Rect::from_min_max(rect.min + Vec2::new(38.0, 6.0), rect.max - Vec2::new(12.0, 26.0));
    let g = Graph { r, x: (-LEAD_MIN, ROLL_MIN), y: (FLOOR_MHZ, BAND_MHZ) };
    const COLS: usize = 150;
    const ROWS: usize = 78;
    let cell = Vec2::new(r.width() / COLS as f32, r.height() / ROWS as f32);
    let so_far = shock.minutes(now);
    p.rect_filled(r, 0.0, WELL);
    for c in 0..COLS {
        let t = (c as f32 + 0.5) / COLS as f32 * (ROLL_MIN + LEAD_MIN) - LEAD_MIN;
        if t > so_far {
            break;
        }
        for k in 0..ROWS {
            let mhz = BAND_MHZ - (k as f32 + 0.5) / ROWS as f32 * (BAND_MHZ - FLOOR_MHZ);
            let noise = 0.12 + 0.24 * scatter((shock.left_at as u32).wrapping_mul(7919).wrapping_add((c * ROWS + k) as u32));
            // The flare itself: fast electrons, across the whole band at once
            let flare = (0.0..0.35).contains(&t);
            let hum = t > 0.0 && (mhz / hum_after(shock.speed, t)).ln().abs() < 0.045;
            let lit = if hum { 0.5 } else if flare { 0.3 } else { 0.0 };
            let at = r.min + Vec2::new(c as f32 * cell.x, k as f32 * cell.y);
            p.rect_filled(Rect::from_min_size(at, cell.ceil()).intersect(r), 0.0, heat(noise + lit));
        }
    }
    g.rule_x(p, 5.0, 5);
    g.rule_y(p, 5.0);
    let curve: Vec<Pos2> = (0..=240)
        .map(|k| k as f32 / 240.0 * ROLL_MIN)
        .map(|t| (t, hum_after(shock.guess_speed, t)))
        .take_while(|(_, mhz)| *mhz >= FLOOR_MHZ)
        .map(|(t, mhz)| g.at(t, mhz))
        .collect();
    p.add(egui::Shape::line(curve, Stroke::new(1.8, AMBER)));
    small(p, r.right_top() + Vec2::new(-8.0, 5.0), Align2::RIGHT_TOP, "MHz, AGAINST MINUTES AFTER THE FLARE", TEXT);
}

#[cfg(test)]
impl Shocks {
    /// The true speed and the hours it gives.
    pub fn truth(&self) -> Option<(f32, f32)> {
        self.now.as_ref().map(|s| (s.speed, trip_hours(s.speed)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_hum_fits_the_roll_and_every_trip_fits_between_storms() {
        assert!((29.0..32.0).contains(&hum_mhz(START_RADII)));
        for speed in [SLOWEST, 1200.0, 1700.0, FASTEST] {
            assert!(hum_after(speed, ROLL_MIN) < FLOOR_MHZ, "{speed} km/s runs off the roll");
            let trip = trip_hours(speed) as f64 * HOUR_SEC;
            // The first storm is planned 300 s ahead or more, and the roll is over before the alarm.
            assert!(trip < 300.0 + WARN_SEC as f64, "{speed} km/s takes {trip} s");
            let low = (0..240).map(|k| k as f32 / 10.0).find(|t| hum_after(speed, *t) < FLOOR_MHZ).unwrap();
            assert!(low as f64 * MINUTE_SEC + 40.0 < trip - WARN_SEC as f64, "{speed} km/s leaves no time");
        }
        // The fastest on record, in August 1972, took 14.6 hours.
        assert!(trip_hours(FASTEST) > 14.6);
    }

    #[test]
    fn a_wrong_speed_can_be_seen() {
        for speed in [SLOWEST, 1200.0, 1700.0, FASTEST] {
            // Where the hum leaves the roll moves by more than two of its columns.
            let end = |v: f32| (0..6000).map(|k| k as f32 / 200.0).find(|t| hum_after(v, *t) < FLOOR_MHZ).unwrap();
            assert!(end(speed) - end(speed * (1.0 + TOLERANCE)) > 2.0 * (ROLL_MIN + LEAD_MIN) / 150.0);
        }
    }
}
