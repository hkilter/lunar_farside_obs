//! The small details of real equipment on the F2, F4, F5 and F10 screens: scales, reticles, station marks
//! and catalogue stars on the glass, and the labels stuck to the moulding around it.

use crate::app::{LunarTerminalApp, AUTOLOCK_MIN_SNR};
use crate::instruments::BlindSearchMatrix;
use crate::observatory::wrap_lon;
use crate::theme::*;
use crate::timing::MAX_DRIFT_US;
use crate::recorder::two_turns;
use crate::types::{InstrumentMode, SCOPE_BRIGHT_LEN, SEARCH_DM_BINS, SEARCH_P_BINS, SEISMIC_LEN};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use std::f32::consts::TAU;

/// Bright stars the tracker steers by: name, right ascension and declination in degrees, magnitude.
const STARS: [(&str, f32, f32, f32); 56] = [
    ("SIRIUS", 101.29, -16.72, -1.46), ("CANOPUS", 95.99, -52.70, -0.74), ("RIGIL KENT", 219.90, -60.83, -0.27),
    ("ARCTURUS", 213.92, 19.18, -0.05), ("VEGA", 279.23, 38.78, 0.03), ("CAPELLA", 79.17, 46.00, 0.08),
    ("RIGEL", 78.63, -8.20, 0.13), ("PROCYON", 114.83, 5.22, 0.34), ("ACHERNAR", 24.43, -57.24, 0.46),
    ("BETELGEUSE", 88.79, 7.41, 0.50), ("HADAR", 210.96, -60.37, 0.61), ("ALTAIR", 297.70, 8.87, 0.76),
    ("ACRUX", 186.65, -63.10, 0.76), ("ALDEBARAN", 68.98, 16.51, 0.86), ("ANTARES", 247.35, -26.43, 0.96),
    ("SPICA", 201.30, -11.16, 0.97), ("POLLUX", 116.33, 28.03, 1.14), ("FOMALHAUT", 344.41, -29.62, 1.16),
    ("DENEB", 310.36, 45.28, 1.25), ("MIMOSA", 191.93, -59.69, 1.25), ("REGULUS", 152.09, 11.97, 1.40),
    ("ADHARA", 104.66, -28.97, 1.50), ("CASTOR", 113.65, 31.89, 1.58), ("SHAULA", 263.40, -37.10, 1.62),
    ("BELLATRIX", 81.28, 6.35, 1.64), ("ELNATH", 81.57, 28.61, 1.65), ("ALNILAM", 84.05, -1.20, 1.69),
    ("ALNITAK", 85.19, -1.94, 1.77), ("ALIOTH", 193.51, 55.96, 1.77), ("DUBHE", 165.93, 61.75, 1.79),
    ("MIRFAK", 51.08, 49.86, 1.79), ("WEZEN", 107.10, -26.39, 1.84), ("ALKAID", 206.89, 49.31, 1.86),
    ("MENKALINAN", 89.88, 44.95, 1.90), ("ALHENA", 99.43, 16.40, 1.93), ("MIRZAM", 95.67, -17.96, 1.98),
    ("POLARIS", 37.95, 89.26, 1.98), ("ALPHARD", 141.90, -8.66, 1.98), ("HAMAL", 31.79, 23.46, 2.00),
    ("DIPHDA", 10.90, -17.99, 2.04), ("MIZAR", 200.98, 54.93, 2.04), ("NUNKI", 283.82, -26.30, 2.05),
    ("MIRACH", 17.43, 35.62, 2.05), ("ALPHERATZ", 2.10, 29.09, 2.06), ("SAIPH", 86.94, -9.67, 2.09),
    ("RASALHAGUE", 263.73, 12.56, 2.07), ("KOCHAB", 222.68, 74.16, 2.08), ("ALGOL", 47.04, 40.96, 2.12),
    ("DENEBOLA", 177.26, 14.57, 2.13), ("ALMACH", 30.97, 42.33, 2.26), ("ALPHECCA", 233.67, 26.71, 2.23),
    ("SCHEDAR", 10.13, 56.54, 2.24), ("CAPH", 2.29, 59.15, 2.28), ("SHERATAN", 28.66, 20.81, 2.64),
    ("NAVI", 14.18, 60.72, 2.47), ("RUCHBAH", 21.45, 60.24, 2.68),
];

/// Half the width of the tracker's view, in degrees.
const VIEW_DEG: f32 = 12.0;
/// The tracker's error is drawn this many times too large, or it could not be seen.
const ERROR_TIMES: f32 = 6.0;

/// Where something is in the tracker's view, in degrees right and up. None if it is out of it. As on
/// any chart of the sky, east is to the left.
fn in_view(aim: (f32, f32), ra: f32, dec: f32) -> Option<Vec2> {
    let at = Vec2::new(-wrap_lon(ra - aim.0) * dec.to_radians().cos(), dec - aim.1);
    (at.length() < VIEW_DEG && at.y.abs() < VIEW_DEG).then_some(at)
}

fn small(p: &egui::Painter, at: Pos2, align: Align2, text: impl ToString, color: Color32) {
    p.text(at, align, text, FontId::monospace(9.5), color);
}

/// A needle on a curved scale from `-full` to `full`. The part it may stay in is marked.
fn needle_meter(p: &egui::Painter, area: Rect, title: &str, value: f32, full: f32, good: f32) {
    p.rect_stroke(area, 3.0, Stroke::new(1.0, EDGE));
    let pivot = area.center_bottom() - Vec2::new(0.0, 22.0);
    let r = (area.width() * 0.42).min(area.height() - 58.0);
    let at = |v: f32, r: f32| {
        let turn = (v / full).clamp(-1.08, 1.08) * 0.92;
        pivot + Vec2::new(turn.sin() * r, -turn.cos() * r)
    };
    let arc = |from: f32, to: f32, r: f32, stroke: Stroke| {
        let points = (0..=30).map(|k| at(from + (to - from) * k as f32 / 30.0, r)).collect();
        p.add(egui::Shape::line(points, stroke));
    };
    arc(-full, full, r, Stroke::new(1.2, DIM));
    arc(-good, good, r - 5.0, Stroke::new(3.0, GREEN.gamma_multiply(0.55)));
    for side in [-1.0, 1.0] {
        arc(side * good, side * full, r - 5.0, Stroke::new(3.0, RED.gamma_multiply(0.45)));
    }
    for k in -10..=10 {
        let v = full * k as f32 / 10.0;
        let long = k % 5 == 0;
        p.line_segment([at(v, r), at(v, r + if long { 9.0 } else { 5.0 })], Stroke::new(1.0, if long { TEXT } else { DIM }));
        if long {
            small(p, at(v, r + 17.0), Align2::CENTER_CENTER, format!("{v:.0}"), TEXT);
        }
    }
    p.line_segment([pivot, at(value, r - 1.0)], Stroke::new(1.8, AMBER));
    p.circle_filled(pivot, 4.0, AMBER);
    small(p, area.center_bottom() - Vec2::new(0.0, 5.0), Align2::CENTER_BOTTOM, title, DIM);
}

/// Three lines of a trace's graticule: a fine scale along the middle, divisions, and full scale.
fn graticule(p: &egui::Painter, r: Rect) {
    const ACROSS: usize = 10;
    let fine = Stroke::new(1.0, GRID);
    for k in 0..=ACROSS {
        p.vline(r.left() + r.width() * k as f32 / ACROSS as f32, r.y_range(), fine);
    }
    for k in 0..=4 {
        p.hline(r.x_range(), r.top() + r.height() * k as f32 / 4.0, fine);
    }
    let tick = Stroke::new(1.0, EDGE);
    for k in 0..=ACROSS * 5 {
        let x = r.left() + r.width() * k as f32 / (ACROSS * 5) as f32;
        p.vline(x, r.center().y - 2.5..=r.center().y + 2.5, tick);
    }
    for k in 0..=20 {
        let y = r.top() + r.height() * k as f32 / 20.0;
        p.hline(r.left()..=r.left() + if k % 5 == 0 { 7.0 } else { 4.0 }, y, tick);
    }
}

/// The mark for a seismic station on any map of them: a triangle.
fn station_mark(p: &egui::Painter, at: Pos2, color: Color32) {
    let points = vec![at + Vec2::new(0.0, -6.5), at + Vec2::new(6.0, 4.5), at + Vec2::new(-6.0, 4.5)];
    p.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
}

/// The frame of the crater map: rings with their distance, a ruler round the edge, north and a scale bar.
pub fn map_frame(p: &egui::Painter, rect: Rect, scale: f32) {
    let c = rect.center();
    for km in [15.0, 30.0, 46.0] {
        p.circle_stroke(c, km * scale, Stroke::new(0.85, GRID));
        small(p, c + Vec2::new(km * scale * 0.71 + 3.0, km * scale * 0.71 + 2.0), Align2::LEFT_TOP, format!("{km:.0}"), DIM);
    }
    p.hline(c.x - 7.0..=c.x + 7.0, c.y, Stroke::new(1.0, EDGE));
    p.vline(c.x, c.y - 7.0..=c.y + 7.0, Stroke::new(1.0, EDGE));
    let tick = |km: i32| (if km % 10 == 0 { 7.0 } else { 3.5 }, Stroke::new(1.0, EDGE));
    let reach = |half: f32| (half / scale) as i32 / 5 * 5;
    for km in (-reach(rect.width() / 2.0)..=reach(rect.width() / 2.0)).step_by(5) {
        let (long, stroke) = tick(km);
        p.vline(c.x + km as f32 * scale, rect.bottom() - long..=rect.bottom(), stroke);
    }
    for km in (-reach(rect.height() / 2.0)..=reach(rect.height() / 2.0)).step_by(5) {
        let (long, stroke) = tick(km);
        p.hline(rect.right() - long..=rect.right(), c.y + km as f32 * scale, stroke);
    }
    let north = rect.right_top() + Vec2::new(-24.0, 34.0);
    p.arrow(north, Vec2::new(0.0, -14.0), Stroke::new(1.2, TEXT));
    small(p, north + Vec2::new(0.0, 2.0), Align2::CENTER_TOP, "N", TEXT);
    let bar = rect.left_bottom() + Vec2::new(12.0, -18.0);
    let w = 20.0 * scale;
    p.hline(bar.x..=bar.x + w, bar.y, Stroke::new(1.5, TEXT));
    for k in 0..=2 {
        p.vline(bar.x + w * k as f32 / 2.0, bar.y - 4.0..=bar.y, Stroke::new(1.2, TEXT));
    }
    small(p, bar + Vec2::new(w + 6.0, 0.0), Align2::LEFT_CENTER, "20 km", TEXT);
}

pub fn vault_mark(p: &egui::Painter, at: Pos2, name: &str) {
    station_mark(p, at, GREEN);
    p.text(at + Vec2::new(9.0, -5.0), Align2::LEFT_CENTER, name, FontId::monospace(10.0), TEXT);
}

/// Where the operator thinks it began: cross hairs with a gap in the middle.
pub fn estimate_mark(p: &egui::Painter, at: Pos2) {
    let stroke = Stroke::new(1.5, AMBER);
    p.circle_stroke(at, 6.5, stroke);
    for d in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
        p.line_segment([at + d * 6.5, at + d * 12.0], stroke);
    }
}

/// The angle of a wave with these two outputs, 0 to 180.
fn angle_deg(q: [f32; 2]) -> f32 {
    (q[1].atan2(q[0]).to_degrees() / 2.0).rem_euclid(180.0)
}

/// Embossed plastic tape, stuck to the moulding by somebody who worked here.
fn tape(p: &egui::Painter, right_top: Pos2, text: &str, color: Color32) {
    let ink = Color32::from_rgb(236, 234, 226);
    let galley = p.layout_no_wrap(text.into(), FontId::monospace(10.0), ink);
    let r = Rect::from_min_size(right_top - Vec2::new(galley.size().x + 16.0, 0.0), Vec2::new(galley.size().x + 16.0, 15.0));
    p.rect_filled(r.translate(Vec2::new(0.0, 1.5)), 1.0, Color32::from_black_alpha(80));
    p.rect_filled(r, 1.0, color);
    p.hline(r.x_range(), r.top() + 1.5, Stroke::new(1.0, Color32::from_white_alpha(38)));
    p.galley(r.left_center() + Vec2::new(8.0, -galley.size().y / 2.0), galley, ink);
}

impl LunarTerminalApp {
    /// The maker's lettering and the operators' labels, on the moulding and not on the glass.
    pub(crate) fn draw_labels(&self, p: &egui::Painter, glass: Rect) {
        let (name, note, color) = match self.inst.mode {
            InstrumentMode::Seismometer => ("SEISMIC RECORDER   3 CHANNELS", "ONE VAULT ALWAYS HEARS IT FIRST", Color32::from_rgb(44, 62, 96)),
            InstrumentMode::PolarizationScope => ("POLARIMETER   LINEAR", "IF IT SCRIBBLES IT'S ONLY SKY", Color32::from_rgb(38, 78, 58)),
            InstrumentMode::BlindSearchMatrix => ("PERIOD SEARCH   1024 TRIALS", "MOVE SLOWLY AND WATCH THE NUMBER", Color32::from_rgb(44, 44, 46)),
            InstrumentMode::AstrometryClock => ("RUBIDIUM CLOCK   STAR TRACKER", "RUNS FAST - SET IT BEFORE YOU TIME", Color32::from_rgb(120, 34, 30)),
            _ => return,
        };
        // The flat of the moulding, above the glass
        let y = glass.top() - 12.0;
        p.text(Pos2::new(glass.left() + 26.0, y - 2.5), Align2::LEFT_CENTER, wide(name), display_font(7.0), ENGRAVE_DIM);
        tape(p, Pos2::new(glass.right() - 30.0, y - 6.0), note, color);
    }

    /// One vault's trace, on a tube's own scale.
    pub(crate) fn draw_vault_trace(&self, ui: &mut egui::Ui, idx: usize, name: &str, color: Color32, height: f32) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), egui::Sense::hover());
        let p = ui.painter_at(rect);
        let side = 30.0;
        let r = Rect::from_min_max(rect.min + Vec2::new(side, 15.0), rect.max - Vec2::new(4.0, 3.0));
        p.text(rect.left_top() + Vec2::new(side, 0.0), Align2::LEFT_TOP, format!("CH {}  {name}", idx + 1), FontId::monospace(10.5), color);
        if idx == 0 {
            small(&p, Pos2::new(r.right(), rect.top()), Align2::RIGHT_TOP, "NEWEST AT THE RIGHT", DIM);
        }
        graticule(&p, r);
        for (text, y) in [("+1", r.top() + 5.0), (" 0", r.center().y), ("-1", r.bottom() - 5.0)] {
            small(&p, Pos2::new(r.left() - 6.0, y), Align2::RIGHT_CENTER, text, DIM);
        }
        let step = r.width() / (SEISMIC_LEN - 1) as f32;
        let line = |behind: usize| -> Vec<Pos2> {
            let trace = self.seismic_vaults[idx].iter().take(SEISMIC_LEN - behind).enumerate();
            trace.map(|(i, v)| Pos2::new(r.left() + (i + behind) as f32 * step, r.center().y - v.clamp(-1.0, 1.0) * r.height() / 2.0)).collect()
        };
        if self.inst.crt_glow {
            // The trace runs to the left, and leaves its light behind on the right.
            for (n, behind) in [3usize, 6, 10, 15, 21, 28].into_iter().enumerate() {
                p.add(egui::Shape::line(line(behind), Stroke::new(1.2, light(color, 0.22 * 0.72_f32.powi(n as i32)))));
            }
        }
        p.add(egui::Shape::line(line(0), Stroke::new(1.4, color)));
    }

    /// The polarimeter: a dial for the angle of the waves, and a strip for each of its outputs.
    pub(crate) fn draw_polarimeter(&self, p: &egui::Painter, rect: Rect) {
        let rad = (rect.width() * 0.25).min(rect.height() * 0.5 - 30.0).max(24.0);
        let c = Pos2::new((rect.left() + rad + 44.0).floor() + 0.5, rect.center().y.floor() + 0.5);
        for k in 1..=4 {
            p.circle_stroke(c, rad * k as f32 / 4.0, Stroke::new(0.85, GRID));
        }
        for d in [Vec2::X, Vec2::Y] {
            p.line_segment([c - d * rad, c + d * rad], Stroke::new(1.0, GRID));
        }
        // Once round the dial is half a turn of the waves: a wave upside down is the same wave.
        for deg in (0..180).step_by(5) {
            let (sin, cos) = (deg as f32 / 180.0 * TAU).sin_cos();
            let out = Vec2::new(cos, -sin);
            let long = deg % 15 == 0;
            p.line_segment([c + out * rad, c + out * (rad + if long { 8.0 } else { 4.0 })], Stroke::new(1.0, EDGE));
            if deg % 45 == 0 {
                small(p, c + out * (rad + 21.0), Align2::CENTER_CENTER, format!("{deg}°"), TEXT);
            }
        }
        for (d, text) in [(Vec2::X, "+Q"), (-Vec2::X, "-Q"), (-Vec2::Y, "+U"), (Vec2::Y, "-U")] {
            small(p, c + d * (rad - 13.0) + Vec2::new(d.y.abs() * 12.0, d.x.abs() * -9.0), Align2::CENTER_CENTER, text, DIM);
        }

        let len = self.scope_trail.len();
        let bright = len.saturating_sub(SCOPE_BRIGHT_LEN);
        let color = if self.truth.cme_storm_active { AMBER } else { GREEN };
        for (i, q) in self.scope_trail.iter().enumerate() {
            let at = c + Vec2::new(q[0], -q[1]) * rad;
            if i >= bright {
                let age = (i - bright) as f32 / SCOPE_BRIGHT_LEN as f32;
                p.circle_filled(at, 1.7, color.gamma_multiply(0.35 + 0.65 * age));
            } else if self.inst.crt_glow {
                // Slow phosphor, still giving up its light
                let left = i as f32 / bright.max(1) as f32;
                p.circle_filled(at, 1.3, color.gamma_multiply(0.06 + 0.2 * left * left));
            }
        }
        // The needle is the average of the newest few, so that single spikes don't throw it.
        const NEWEST: usize = 12;
        let sum = self.scope_trail.iter().rev().take(NEWEST).fold(Vec2::ZERO, |s, q| s + Vec2::new(q[0], q[1]));
        let mean = sum / NEWEST as f32;
        let locked = self.locked_target().or(self.fold.is_locked().then_some("A PULSE"));
        if mean.length() > 0.02 {
            let dir = mean.normalized();
            let ink = if locked.is_some() { AMBER } else { DIM };
            p.line_segment([c, c + Vec2::new(dir.x, -dir.y) * rad], Stroke::new(1.6, ink));
        }
        p.circle_filled(c, 3.0, AMBER);

        let right = Rect::from_min_max(Pos2::new(c.x + rad + 74.0, rect.top() + 12.0), rect.max - Vec2::new(12.0, 10.0));
        if right.width() < 160.0 {
            return;
        }
        let head = |x: f32, name: &str, value: String, ink: Color32| {
            small(p, Pos2::new(right.left() + x * right.width(), right.top()), Align2::LEFT_TOP, name, DIM);
            p.text(Pos2::new(right.left() + x * right.width(), right.top() + 13.0), Align2::LEFT_TOP, value, FontId::monospace(14.0), ink);
        };
        head(0.0, "ANGLE", if locked.is_some() { format!("{:.0}°", angle_deg([mean.x, mean.y])) } else { "---".into() }, AMBER);
        head(0.26, "STRENGTH", format!("{:.0}%", mean.length().min(1.0) * 100.0), TEXT);
        head(0.54, "LOCK", locked.unwrap_or("NONE").into(), if locked.is_some() { GREEN } else { RED });

        let strips = [("Q", "+1", "-1"), ("U", "+1", "-1"), ("ANGLE", "180", "0")];
        let tall = (right.height() - 42.0) / strips.len() as f32;
        for (k, (name, top, bottom)) in strips.into_iter().enumerate() {
            let y = right.top() + 42.0 + k as f32 * tall;
            let r = Rect::from_min_max(Pos2::new(right.left() + 30.0, y + 15.0), Pos2::new(right.right(), y + tall - 3.0));
            small(p, Pos2::new(r.left(), y + 1.0), Align2::LEFT_TOP, name, TEXT);
            if k == 0 {
                small(p, Pos2::new(r.right(), y + 1.0), Align2::RIGHT_TOP, "NEWEST AT THE RIGHT", DIM);
            }
            graticule(p, r);
            small(p, Pos2::new(r.left() - 5.0, r.top() + 5.0), Align2::RIGHT_CENTER, top, DIM);
            small(p, Pos2::new(r.left() - 5.0, r.bottom() - 5.0), Align2::RIGHT_CENTER, bottom, DIM);
            let step = r.width() / (len.max(2) - 1) as f32;
            if k < 2 {
                let points = self.scope_trail.iter().enumerate().map(|(i, q)| Pos2::new(r.left() + i as f32 * step, r.center().y - q[k] * r.height() / 2.0));
                p.add(egui::Shape::line(points.collect(), Stroke::new(1.2, color)));
                continue;
            }
            for (i, q) in self.scope_trail.iter().enumerate() {
                // Too weak to have an angle worth the name
                let strong = (Vec2::new(q[0], q[1]).length() / 0.3).min(1.0);
                let at = Pos2::new(r.left() + i as f32 * step, r.bottom() - angle_deg(*q) / 180.0 * r.height());
                p.circle_filled(at, 1.4, AMBER.gamma_multiply(0.12 + 0.88 * strong * strong));
            }
        }
    }

    /// The search as pulsar hunters print it: every trial, the best at each period above and at each
    /// dispersion beside, and the pulse itself. Returns the trial the player picked.
    pub(crate) fn draw_search(&self, p: &egui::Painter, rect: Rect, picked: Option<Pos2>) -> Option<(f32, f32)> {
        let s = &self.blind_search;
        let roomy = rect.height() > 250.0 && rect.width() > 520.0;
        let (top_h, side_w) = if roomy { ((rect.height() * 0.24).min(130.0), (rect.width() * 0.24).min(270.0)) } else { (8.0, 8.0) };
        let grid = Rect::from_min_max(rect.min + Vec2::new(46.0, top_h + 10.0), rect.max - Vec2::new(side_w + 10.0, 36.0));
        let cell = Vec2::new(grid.width() / SEARCH_P_BINS as f32, grid.height() / SEARCH_DM_BINS as f32);
        // A trial's value belongs to the middle of its cell.
        let (p0, p_step) = (BlindSearchMatrix::period_for_col(0), BlindSearchMatrix::period_for_col(1) - BlindSearchMatrix::period_for_col(0));
        let dm_step = BlindSearchMatrix::dm_for_row(1);
        let x_of = |period: f32| (grid.left() + ((period - p0) / p_step + 0.5) * cell.x).clamp(grid.left(), grid.right());
        let y_of = |dm: f32| (grid.bottom() - (dm / dm_step + 0.5) * cell.y).clamp(grid.top(), grid.bottom());

        let full = s.best_snr.max(AUTOLOCK_MIN_SNR * 1.5);
        for (r, row) in s.grid_snr.iter().enumerate() {
            for (c, v) in row.iter().enumerate() {
                let at = Pos2::new(grid.left() + c as f32 * cell.x, grid.bottom() - (r + 1) as f32 * cell.y);
                p.rect_filled(Rect::from_min_size(at, Vec2::new(cell.x.ceil(), cell.y.ceil())).intersect(grid), 0.0, heat(v / full));
            }
        }
        p.rect_stroke(grid, 0.0, Stroke::new(1.0, EDGE));

        let tick = Stroke::new(1.0, EDGE);
        for k in 1..=20 {
            let (period, long) = (k as f32 * 0.2, k % 5 == 0);
            let x = x_of(period);
            p.vline(x, grid.bottom()..=grid.bottom() + if long { 7.0 } else { 4.0 }, tick);
            if long {
                small(p, Pos2::new(x, grid.bottom() + 9.0), Align2::CENTER_TOP, format!("{period:.0} s"), TEXT);
            }
        }
        for k in 0..=20 {
            let (dm, long) = (k as f32 * 10.0, k % 5 == 0);
            let y = y_of(dm);
            p.hline(grid.left() - if long { 7.0 } else { 4.0 }..=grid.left(), y, tick);
            if long {
                small(p, Pos2::new(grid.left() - 10.0, y), Align2::RIGHT_CENTER, format!("{dm:.0}"), TEXT);
            }
        }
        small(p, Pos2::new(grid.left() - 10.0, grid.top() - 9.0), Align2::RIGHT_CENTER, "DM", DIM);
        let foot = grid.bottom() + 22.0;
        small(p, Pos2::new(grid.left(), foot), Align2::LEFT_TOP, "PERIOD ACROSS, DISPERSION UP. CLICK TO TUNE", DIM);
        small(p, Pos2::new(grid.right(), foot), Align2::RIGHT_TOP, "CIRCLE: BEST   CROSS: TUNED HERE", DIM);

        let found = s.best_snr >= AUTOLOCK_MIN_SNR;
        let best = Pos2::new(x_of(s.best_period), y_of(s.best_dm));
        let hair = Stroke::new(1.0, RED.gamma_multiply(0.45));
        if found {
            p.vline(best.x, if roomy { rect.top() + 14.0 } else { grid.top() }..=grid.bottom(), hair);
            p.hline(grid.left()..=if roomy { rect.right() - 8.0 } else { grid.right() }, best.y, hair);
        }
        p.circle_stroke(best, 9.0, Stroke::new(1.5, if found { RED } else { DIM }));
        let tuned = Pos2::new(x_of(self.fold.fold_period_sec), y_of(self.inst.dedispersion_dm));
        for d in [Vec2::X, Vec2::Y] {
            for side in [-1.0, 1.0] {
                p.line_segment([tuned + d * side * 11.0, tuned + d * side * 17.0], Stroke::new(1.5, AMBER));
            }
        }

        if roomy {
            let above = Rect::from_min_max(Pos2::new(grid.left(), rect.top() + 18.0), Pos2::new(grid.right(), grid.top() - 6.0));
            let beside = Rect::from_min_max(Pos2::new(grid.right() + 6.0, grid.top()), Pos2::new(rect.right() - 8.0, grid.bottom()));
            let part = |v: f32| (v / (full * 1.08)).clamp(0.0, 1.0);
            let by_period = (0..SEARCH_P_BINS).map(|c| {
                let v = s.grid_snr.iter().map(|row| row[c]).fold(0.0, f32::max);
                Pos2::new(grid.left() + (c as f32 + 0.5) * cell.x, above.bottom() - part(v) * above.height())
            });
            let by_dm = s.grid_snr.iter().enumerate().map(|(r, row)| {
                let v = row.iter().copied().fold(0.0, f32::max);
                Pos2::new(beside.left() + part(v) * beside.width(), grid.bottom() - (r as f32 + 0.5) * cell.y)
            });
            p.rect_stroke(above, 0.0, Stroke::new(1.0, GRID));
            p.rect_stroke(beside, 0.0, Stroke::new(1.0, GRID));
            // Below this the station won't lock.
            let need = part(AUTOLOCK_MIN_SNR);
            let dashes = |from: Pos2, to: Pos2| p.extend(egui::Shape::dashed_line(&[from, to], Stroke::new(1.0, AMBER.gamma_multiply(0.6)), 5.0, 5.0));
            let y = above.bottom() - need * above.height();
            dashes(Pos2::new(above.left(), y), Pos2::new(above.right(), y));
            let x = beside.left() + need * beside.width();
            dashes(Pos2::new(x, beside.top()), Pos2::new(x, beside.bottom()));
            p.add(egui::Shape::line(by_period.collect(), Stroke::new(1.4, GREEN)));
            p.add(egui::Shape::line(by_dm.collect(), Stroke::new(1.4, GREEN)));
            small(p, Pos2::new(above.left(), rect.top() + 3.0), Align2::LEFT_TOP, "BEST AT EACH PERIOD", DIM);
            small(p, Pos2::new(above.right() - 16.0, rect.top() + 3.0), Align2::RIGHT_TOP, format!("DASHES: {AUTOLOCK_MIN_SNR:.0}σ, ENOUGH TO LOCK"), AMBER);
            small(p, Pos2::new(beside.right() - 4.0, beside.bottom() - 4.0), Align2::RIGHT_BOTTOM, "BEST AT EACH DM", DIM);

            let pulse = Rect::from_min_max(Pos2::new(beside.left(), above.top()), Pos2::new(beside.right(), above.bottom()));
            p.rect_stroke(pulse, 0.0, Stroke::new(1.0, GRID));
            let locked = self.fold.is_locked();
            let text = format!("PULSE, TWICE   {}", if locked { "LOCKED" } else { "NO LOCK" });
            small(p, Pos2::new(pulse.left(), rect.top() + 3.0), Align2::LEFT_TOP, text, if locked { GREEN } else { DIM });
            let turn: Vec<f32> = self.fold.normalized_profile().iter().map(|v| v[1] as f32).collect();
            let beats = two_turns(&turn);
            let step = pulse.width() / (beats.len().max(2) - 1) as f32;
            let trace = beats.iter().enumerate().map(|(i, v)| Pos2::new(pulse.left() + i as f32 * step, pulse.bottom() - 5.0 - v * (pulse.height() - 10.0)));
            p.add(egui::Shape::line(trace.collect(), Stroke::new(1.4, AMBER)));
        }

        let at = picked.filter(|at| grid.contains(*at))?;
        let c = (((at.x - grid.left()) / cell.x) as usize).min(SEARCH_P_BINS - 1);
        let r = (((grid.bottom() - at.y) / cell.y) as usize).min(SEARCH_DM_BINS - 1);
        Some((BlindSearchMatrix::dm_for_row(r), BlindSearchMatrix::period_for_col(c)))
    }

    /// What the star tracker sees, and how far the clock is out.
    pub(crate) fn draw_tracker(&self, p: &egui::Painter, rect: Rect) {
        let rad = (rect.width().min(rect.height()) * 0.5 - 26.0).max(24.0);
        // Room for the meter on the left, if there is any.
        let meter = rect.width() > rad * 2.0 + 330.0;
        let c = if meter { Pos2::new(rect.right() - rad - 70.0, rect.center().y) } else { rect.center() };
        // On whole pixels, so that the cross hairs are sharp
        let c = Pos2::new(c.x.floor() + 0.5, c.y.floor() + 0.5);
        let scale = rad / VIEW_DEG;
        let aim = (self.inst.actual_ra, self.inst.actual_dec);

        for k in 1..=4 {
            p.circle_stroke(c, rad * k as f32 / 4.0, Stroke::new(0.85, GRID));
        }
        // Cross hairs ruled in degrees, open in the middle so as not to hide the target
        for d in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
            p.line_segment([c + d * 8.0, c + d * rad], Stroke::new(1.0, EDGE));
            for deg in 1..=VIEW_DEG as i32 {
                let half = d.rot90() * if deg % 3 == 0 { 4.5 } else { 2.0 };
                let at = c + d * deg as f32 * scale;
                p.line_segment([at - half, at + half], Stroke::new(1.0, EDGE));
            }
        }
        for deg in (0..360).step_by(5) {
            let (sin, cos) = (deg as f32 / 360.0 * TAU).sin_cos();
            let (out, long) = (Vec2::new(sin, -cos), if deg % 30 == 0 { 9.0 } else { 4.0 });
            p.line_segment([c + out * rad, c + out * (rad + long)], Stroke::new(1.0, EDGE));
        }
        for (d, text) in [(-Vec2::Y, "N"), (Vec2::X, "W"), (Vec2::Y, "S"), (-Vec2::X, "E")] {
            small(p, c + d * (rad + 16.0), Align2::CENTER_CENTER, text, TEXT);
        }

        let mut steering = Vec::new();
        for (name, ra, dec, mag) in STARS {
            let Some(at) = in_view(aim, ra, dec) else { continue };
            let pos = c + Vec2::new(at.x, -at.y) * scale;
            p.circle_filled(pos, (4.2 - mag * 0.9).max(1.6), TEXT);
            small(p, pos + Vec2::new(9.0, 7.0), Align2::LEFT_CENTER, name, DIM);
            steering.push((name, mag));
        }
        for q in &self.truth.quasars {
            let Some(at) = in_view(aim, q.ra_deg, q.dec_deg) else { continue };
            let pos = c + Vec2::new(at.x, -at.y) * scale;
            let error = Vec2::new(-self.inst.tracker_bias_ra_deg, -self.inst.tracker_bias_dec_deg) * scale * ERROR_TIMES;
            p.rect_stroke(Rect::from_center_size(pos, Vec2::splat(13.0)), 0.0, Stroke::new(1.3, GREEN));
            p.line_segment([pos, pos + error], Stroke::new(1.0, AMBER));
            p.circle_filled(pos + error, 3.5, RED);
            let label = format!("{} ({:.1} Jy)", q.catalog_id, q.flux_jy);
            p.text(pos + Vec2::new(11.0, -9.0), Align2::LEFT_CENTER, label, FontId::monospace(10.5), TEXT);
            small(p, c + Vec2::new(0.0, rad - 14.0), Align2::CENTER_CENTER, format!("ERROR DRAWN {ERROR_TIMES:.0}x"), DIM);
        }

        let corner = rect.left_top() + Vec2::new(12.0, 14.0);
        if !meter {
            return;
        }
        let w = (c.x - rad - rect.left() - 60.0).min(380.0);
        let dial = Rect::from_min_size(corner, Vec2::new(w, (w * 0.62).min(rect.height() * 0.5)));
        needle_meter(p, dial, "CLOCK ERROR, MICROSECONDS", self.inst.rb_clock_drift_us, 50.0, MAX_DRIFT_US);
        let mut y = dial.bottom() + 20.0;
        let mut row = |left: &str, right: String, color: Color32| {
            if y < rect.bottom() - 34.0 {
                p.text(Pos2::new(dial.left(), y), Align2::LEFT_CENTER, left, FontId::monospace(10.5), DIM);
                p.text(Pos2::new(dial.right(), y), Align2::RIGHT_CENTER, right, FontId::monospace(10.5), color);
                y += 17.0;
            }
        };
        row("BORESIGHT", format!("RA {:.2}h  DEC {:+.1}°", aim.0.rem_euclid(360.0) / 15.0, aim.1), TEXT);
        row("FIELD", format!("{:.0}° ACROSS", VIEW_DEG * 2.0), TEXT);
        row("STEERING BY", format!("{} STAR{}", steering.len(), if steering.len() == 1 { "" } else { "S" }), if steering.is_empty() { AMBER } else { GREEN });
        for (name, mag) in steering {
            row(&format!("  {name}"), format!("MAG {mag:.2}"), TEXT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_a_turn_of_the_waves_is_once_round_the_dial() {
        for (q, deg) in [([1.0, 0.0], 0.0), ([0.0, 1.0], 45.0), ([-1.0, 0.0], 90.0), ([0.0, -1.0], 135.0)] {
            assert!((angle_deg(q) - deg).abs() < 0.01, "{q:?}");
        }
    }

    #[test]
    fn the_sky_is_the_right_way_round() {
        let aim = (358.0, 30.0);
        // Alpheratz is east of here, across 0h, so to the left; and a little below.
        let at = in_view(aim, 2.10, 29.09).unwrap();
        assert!(at.x < -3.0 && at.x > -4.1 && at.y < 0.0, "{at:?}");
        assert!(in_view(aim, 180.0, 30.0).is_none());
        // Two of Orion's belt, less than a degree and a half apart
        let belt = in_view((84.05, -1.20), 85.19, -1.94).unwrap();
        assert!((1.2..1.5).contains(&belt.length()));
    }
}
