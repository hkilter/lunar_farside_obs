//! The small details of real equipment on the F1 to F11 and Atlas screens: scales, reticles, station marks
//! and catalogue stars on the glass, and the labels stuck to the moulding around it.

use crate::app::{LunarTerminalApp, AUTOLOCK_MIN_SNR};
use crate::instruments::{BlindSearchMatrix, CosmologyPipeline, FOLD_LOCK_SIGMA, TROUGH_SIGMA};
use crate::observatory::wrap_lon;
use crate::theme::*;
use crate::timing::{MAX_DRIFT_US, POINTS};
use crate::recorder::two_turns;
use crate::types::{InstrumentMode, BAND_MHZ, FFT_SIZE, SCOPE_BRIGHT_LEN, SEARCH_DM_BINS, SEARCH_P_BINS, SEISMIC_LEN, UV_GRID_SIZE};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use std::f32::consts::TAU;

/// Bright stars the tracker steers by: name, right ascension and declination in degrees, magnitude.
const STARS: [(&str, f32, f32, f32); 66] = [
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
    ("GACRUX", 187.79, -57.11, 1.63), ("MIAPLACIDUS", 138.30, -69.72, 1.68), ("ALNAIR", 332.06, -46.96, 1.74),
    ("REGOR", 122.38, -47.34, 1.78), ("KAUS AUSTRALIS", 276.04, -34.38, 1.85), ("AVIOR", 125.63, -59.51, 1.86),
    ("SARGAS", 264.33, -43.00, 1.87), ("ATRIA", 252.17, -69.03, 1.92), ("PEACOCK", 306.41, -56.73, 1.94),
    ("ALSEPHINA", 131.18, -54.71, 1.96),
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

pub fn small(p: &egui::Painter, at: Pos2, align: Align2, text: impl ToString, color: Color32) {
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

/// A step of 1, 2 or 5 and noughts that cuts `span` into about `parts`.
fn round_step(span: f32, parts: f32) -> f32 {
    let rough = (span / parts).max(1e-6);
    let ten = 10.0_f32.powf(rough.log10().floor());
    [1.0, 2.0, 5.0, 10.0].map(|k| k * ten).into_iter().find(|s| *s >= rough * 0.999).unwrap_or(10.0 * ten)
}

/// A ruled graph. Either scale may run backwards.
pub struct Graph {
    pub r: Rect,
    pub x: (f32, f32),
    pub y: (f32, f32),
}

/// The multiples of `step` between two ends, as whole numbers.
fn marks(ends: (f32, f32), step: f32) -> std::ops::RangeInclusive<i32> {
    (ends.0.min(ends.1) / step - 0.001).ceil() as i32..=(ends.0.max(ends.1) / step + 0.001).floor() as i32
}

/// A number on a scale with this step, with no more decimals than it needs.
fn on_scale(v: f32, step: f32) -> String {
    if step >= 1000.0 && v.abs() > 0.5 {
        return format!("{:.0}k", v / 1000.0);
    }
    format!("{v:.*}", (-(step * 1.001).log10().floor()).max(0.0) as usize)
}

impl Graph {
    pub fn at(&self, x: f32, y: f32) -> Pos2 {
        let part = |v: f32, ends: (f32, f32)| ((v - ends.0) / (ends.1 - ends.0)).clamp(0.0, 1.0);
        self.r.left_bottom() + Vec2::new(part(x, self.x) * self.r.width(), -part(y, self.y) * self.r.height())
    }

    /// Ticks and numbers under the graph, with `parts` small steps to each numbered one.
    pub fn rule_x(&self, p: &egui::Painter, step: f32, parts: i32) {
        let fine = step / parts as f32;
        for k in marks(self.x, fine) {
            let x = self.at(k as f32 * fine, 0.0).x;
            let long = k % parts == 0;
            p.vline(x, self.r.bottom()..=self.r.bottom() + if long { 7.0 } else { 4.0 }, Stroke::new(1.0, EDGE));
            if long {
                p.vline(x, self.r.y_range(), Stroke::new(1.0, GRID));
                small(p, Pos2::new(x, self.r.bottom() + 9.0), Align2::CENTER_TOP, on_scale(k as f32 * fine, step), TEXT);
            }
        }
    }

    pub fn rule_y(&self, p: &egui::Painter, step: f32) {
        for k in marks(self.y, step) {
            let y = self.at(self.x.0, k as f32 * step).y;
            p.hline(self.r.x_range(), y, Stroke::new(1.0, GRID));
            p.hline(self.r.left() - 6.0..=self.r.left(), y, Stroke::new(1.0, EDGE));
            small(p, Pos2::new(self.r.left() - 9.0, y), Align2::RIGHT_CENTER, on_scale(k as f32 * step, step), TEXT);
        }
        p.rect_stroke(self.r, 0.0, Stroke::new(1.0, EDGE));
    }

    fn trace(&self, p: &egui::Painter, points: &[[f32; 2]], stroke: Stroke) {
        p.add(egui::Shape::line(points.iter().map(|v| self.at(v[0], v[1])).collect(), stroke));
    }

    /// The point nearest the pointer, in words.
    fn read(&self, p: &egui::Painter, points: &[[f32; 2]], pointer: Option<Pos2>, words: impl Fn([f32; 2]) -> String) {
        let Some(pos) = pointer.filter(|pos| self.r.contains(*pos)) else { return };
        let off = |v: &[f32; 2]| (self.at(v[0], v[1]).x - pos.x).abs();
        let Some(v) = points.iter().min_by(|a, b| off(a).total_cmp(&off(b))) else { return };
        let at = self.at(v[0], v[1]);
        p.vline(at.x, self.r.y_range(), Stroke::new(1.0, AMBER.gamma_multiply(0.5)));
        p.circle_stroke(at, 4.0, Stroke::new(1.2, AMBER));
        p.text(self.r.right_bottom() - Vec2::new(8.0, 6.0), Align2::RIGHT_BOTTOM, words(*v), FontId::monospace(11.0), AMBER);
    }
}

/// A bar that fills along a ruled scale from nought to `full`, with a mark at `need`.
fn bar_gauge(p: &egui::Painter, r: Rect, value: f32, full: f32, step: f32, need: Option<f32>, color: Color32) {
    let x = |v: f32| r.left() + (v / full).clamp(0.0, 1.0) * r.width();
    p.rect_stroke(r, 0.0, Stroke::new(1.0, EDGE));
    p.rect_filled(Rect::from_min_max(r.min + Vec2::splat(2.0), Pos2::new(x(value).max(r.left() + 2.0), r.bottom() - 2.0)), 0.0, color.gamma_multiply(0.7));
    for k in 0..=(full / step).round() as i32 {
        let v = k as f32 * step;
        p.vline(x(v), r.bottom()..=r.bottom() + 4.0, Stroke::new(1.0, EDGE));
        small(p, Pos2::new(x(v), r.bottom() + 5.0), Align2::CENTER_TOP, format!("{v:.0}"), DIM);
    }
    if let Some(need) = need {
        p.vline(x(need), r.top() - 5.0..=r.bottom() + 3.0, Stroke::new(1.6, AMBER));
    }
}

/// A cut from east to west through the brightest point of an image. Ghosts are the bumps beside it.
fn draw_cut(p: &egui::Painter, r: Rect, grid: &[[f32; UV_GRID_SIZE]; UV_GRID_SIZE]) {
    let best = |row: &[f32; UV_GRID_SIZE]| row.iter().copied().fold(0.0, f32::max);
    let Some(row) = grid.iter().max_by(|a, b| best(a).total_cmp(&best(b))) else { return };
    for k in 0..=4 {
        p.hline(r.x_range(), r.top() + r.height() * k as f32 / 4.0, Stroke::new(1.0, GRID));
        p.hline(r.left() - 4.0..=r.left(), r.top() + r.height() * k as f32 / 4.0, Stroke::new(1.0, EDGE));
    }
    let cell = r.width() / UV_GRID_SIZE as f32;
    let points = row.iter().enumerate().map(|(x, v)| Pos2::new(r.right() - (x as f32 + 0.5) * cell, r.bottom() - v * r.height()));
    p.add(egui::Shape::line(points.collect(), Stroke::new(1.4, GREEN)));
    small(p, r.left_top() - Vec2::new(8.0, 0.0), Align2::RIGHT_CENTER, "1", DIM);
    small(p, r.left_bottom() - Vec2::new(8.0, 0.0), Align2::RIGHT_CENTER, "0", DIM);
    small(p, r.center_bottom() + Vec2::new(0.0, 4.0), Align2::CENTER_TOP, "A CUT THROUGH THE BRIGHTEST POINT", DIM);
}

/// How many of an antenna's beams the image is wide. `InterferometerSystem::update` lays it out so.
const FIELD_BEAMS: f32 = 2.5;
/// The width at half height of the spot that CLEAN puts back for each point, in cells.
const BEAM_CELLS: f32 = 1.25 * 2.355;

/// How near the pad Perdix has to be to charge, in metres. `RoverState::update` has the same.
const CHARGER_M: f32 = 65.0;
/// The most that noise moves one timing session. `timing::residual_ms` adds it.
const TIMING_NOISE_MS: f32 = 0.15;
/// The levels the waterfall draws darkest and brightest.
const FAINT_DB: f32 = -42.0;
const BRIGHT_DB: f32 = -10.0;
/// The rest frequency of hydrogen's 21-cm line.
const HYDROGEN_MHZ: f32 = 1420.4;

/// A scale bar in Earths side by side. `radius` is how wide half an Earth is drawn.
pub fn earths_bar(p: &egui::Painter, right_bottom: Pos2, radius: f32) {
    let earths = round_step(44.0 / (2.0 * radius), 1.0);
    let w = earths * 2.0 * radius;
    let y = right_bottom.y - 13.0;
    p.hline(right_bottom.x - w..=right_bottom.x, y, Stroke::new(1.5, TEXT));
    for x in [right_bottom.x - w, right_bottom.x] {
        p.vline(x, y - 4.0..=y, Stroke::new(1.2, TEXT));
    }
    small(p, right_bottom, Align2::RIGHT_BOTTOM, format!("{earths:.0} EARTHS"), TEXT);
}

/// Rulers along the top and left of a picture made of square cells, counting them.
pub fn cell_rulers(p: &egui::Painter, corner: Pos2, cell: f32, across: usize, down: usize) {
    let fine = if cell >= 5.0 { 1 } else { 5 };
    let edge = corner - Vec2::splat(2.0);
    let long = |k: usize| if k % 10 == 0 { 7.0 } else if k % 5 == 0 { 5.0 } else { 3.0 };
    for k in (0..=across).step_by(fine) {
        let x = corner.x + k as f32 * cell;
        p.vline(x, edge.y - long(k)..=edge.y, Stroke::new(1.0, EDGE));
        if k % 10 == 0 {
            small(p, Pos2::new(x, edge.y - 7.0), Align2::CENTER_BOTTOM, k, DIM);
        }
    }
    for k in (0..=down).step_by(fine) {
        let y = corner.y + k as f32 * cell;
        p.hline(edge.x - long(k)..=edge.x, y, Stroke::new(1.0, EDGE));
        if k > 0 && k % 10 == 0 {
            small(p, Pos2::new(edge.x - 8.0, y), Align2::RIGHT_CENTER, k, DIM);
        }
    }
}

/// How well the rows of a folded signal agree, on a scale of a hundred.
pub fn rows_agree(ui: &mut egui::Ui, fit: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(200.0, 42.0), egui::Sense::hover());
    let p = ui.painter();
    small(p, rect.left_top(), Align2::LEFT_TOP, "ROWS AGREE, PERCENT", DIM);
    let bar = Rect::from_min_size(rect.min + Vec2::new(4.0, 15.0), Vec2::new(180.0, 9.0));
    bar_gauge(p, bar, fit * 100.0, 100.0, 25.0, None, if fit > 0.97 { GREEN } else { DIM });
}

/// The Sun's X-rays over the last six hours. The classes are bands, each ten times the one below.
/// `readings` are hours from now and W/m².
pub fn xray_graph(ui: &mut egui::Ui, readings: &[(f64, f64)]) {
    let w = ui.available_width().min(460.0);
    let h = (w * 0.55).min(ui.clip_rect().height() * 0.25).max(158.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::hover());
    let p = ui.painter_at(rect);
    let g = Graph { r: Rect::from_min_max(rect.min + Vec2::new(36.0, 16.0), rect.max - Vec2::new(24.0, 24.0)), x: (-6.0, 0.0), y: (-8.0, -3.0) };
    small(&p, Pos2::new(rect.left(), rect.top()), Align2::LEFT_TOP, "W/m²", DIM);
    small(&p, Pos2::new(rect.right(), rect.top()), Align2::RIGHT_TOP, "CLASS", DIM);
    g.rule_x(&p, 2.0, 4);
    for (k, class) in (-8..=-3).zip(["A", "B", "C", "M", "X", ""]) {
        let y = g.at(-6.0, k as f32).y;
        p.hline(g.r.x_range(), y, Stroke::new(1.0, GRID));
        p.hline(g.r.left() - 6.0..=g.r.left(), y, Stroke::new(1.0, EDGE));
        small(&p, Pos2::new(g.r.left() - 8.0, y), Align2::RIGHT_CENTER, format!("1e{k}"), TEXT);
        if !class.is_empty() {
            for n in 2..10 {
                let y = g.at(0.0, k as f32 + (n as f32).log10()).y;
                p.hline(g.r.right()..=g.r.right() + if n == 5 { 5.0 } else { 3.0 }, y, Stroke::new(1.0, EDGE));
            }
            small(&p, Pos2::new(g.r.right() + 15.0, g.at(0.0, k as f32 + 0.5).y), Align2::CENTER_CENTER, class, TEXT);
        }
    }
    p.rect_stroke(g.r, 0.0, Stroke::new(1.0, EDGE));
    small(&p, g.r.right_bottom() + Vec2::new(22.0, 9.0), Align2::RIGHT_TOP, "h", DIM);
    let line: Vec<[f32; 2]> = readings.iter().filter(|(_, f)| *f > 0.0).map(|&(h, f)| [h as f32, f.log10() as f32]).filter(|v| v[0] >= -6.0).collect();
    g.trace(&p, &line, Stroke::new(1.6, AMBER));
}

/// The survey laid over the crater floor: hundred-metre squares, how far Perdix may go, and the reach
/// of the charging pad.
pub fn survey_grid(p: &egui::Painter, rect: Rect, center: Pos2, scale: f32) {
    let line = Stroke::new(1.0, EDGE.gamma_multiply(0.35));
    let across = (rect.width() / 2.0 / scale / 20.0) as i32;
    for k in -across..=across {
        let (x, long) = (center.x + k as f32 * 20.0 * scale, k % 5 == 0);
        p.vline(x, rect.bottom() - if long { 8.0 } else { 4.0 }..=rect.bottom(), Stroke::new(1.0, EDGE));
        if long {
            p.vline(x, rect.y_range(), line);
            // The scale bar has this corner to itself.
            let fits = 100.0 * scale > 34.0 || k % 10 == 0;
            if fits && x > rect.left() + 150.0 && x < rect.right() - 16.0 {
                small(p, Pos2::new(x, rect.bottom() - 10.0), Align2::CENTER_BOTTOM, k * 20, DIM);
            }
        }
    }
    let up = (rect.height() / 2.0 / scale / 20.0) as i32;
    for k in -up..=up {
        let (y, long) = (center.y - k as f32 * 20.0 * scale, k % 5 == 0);
        p.hline(rect.left()..=rect.left() + if long { 8.0 } else { 4.0 }, y, Stroke::new(1.0, EDGE));
        if long {
            p.hline(rect.x_range(), y, line);
            if y > rect.top() + 14.0 && y < rect.bottom() - 40.0 {
                small(p, Pos2::new(rect.left() + 11.0, y), Align2::LEFT_CENTER, k * 20, DIM);
            }
        }
    }
    let limit = Rect::from_center_size(center, Vec2::splat(2.0 * 550.0 * scale));
    let corners = [limit.left_top(), limit.right_top(), limit.right_bottom(), limit.left_bottom(), limit.left_top()];
    p.extend(egui::Shape::dashed_line(&corners, Stroke::new(1.0, DIM), 8.0, 6.0));
    small(p, limit.right_top() + Vec2::new(-6.0, 5.0), Align2::RIGHT_TOP, "HIS LIMIT", DIM);
    reach_ring(p, center, CHARGER_M * scale, DIM);

    let bar = rect.left_bottom() + Vec2::new(14.0, -22.0);
    for k in 0..4 {
        let piece = Rect::from_min_size(bar + Vec2::new(k as f32 * 50.0 * scale, 0.0), Vec2::new(50.0 * scale, 4.0));
        p.rect(piece, 0.0, if k % 2 == 0 { TEXT } else { WELL }, Stroke::new(1.0, TEXT));
    }
    small(p, bar - Vec2::new(0.0, 4.0), Align2::LEFT_BOTTOM, "200 m", TEXT);
    let north = rect.right_top() + Vec2::new(-20.0, 34.0);
    p.arrow(north, Vec2::new(0.0, -14.0), Stroke::new(1.2, TEXT));
    small(p, north + Vec2::new(0.0, 2.0), Align2::CENTER_TOP, "N", TEXT);
}

/// How near something has to be to be of use.
pub fn reach_ring(p: &egui::Painter, at: Pos2, radius: f32, color: Color32) {
    let ring: Vec<Pos2> = (0..=48).map(|k| at + Vec2::angled(k as f32 / 48.0 * TAU) * radius).collect();
    p.extend(egui::Shape::dashed_line(&ring, Stroke::new(1.0, color), 3.0, 4.0));
}

/// Perdix from above: six wheels, a body and a mast at the front.
pub fn rover_mark(p: &egui::Painter, at: Pos2, toward: Vec2) {
    let ahead = if toward.length() > 0.01 { toward.normalized() } else { -Vec2::Y };
    let side = ahead.rot90();
    let block = |c: Pos2, long: f32, wide: f32| {
        [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)].map(|(a, b)| c + ahead * a * long + side * b * wide).to_vec()
    };
    for along in [-6.0, 0.0, 6.0] {
        for out in [-5.5, 5.5] {
            p.add(egui::Shape::convex_polygon(block(at + ahead * along + side * out, 2.2, 1.3), BLUE, Stroke::NONE));
        }
    }
    p.add(egui::Shape::convex_polygon(block(at, 6.0, 3.2), WELL, Stroke::new(1.3, BLUE)));
    p.circle_filled(at + ahead * 3.5, 1.5, TEXT);
}

/// What a printed star atlas has behind its marks: fine rulings, the bright stars, and the Sun's path.
pub fn star_chart(p: &egui::Painter, map: Rect, at: impl Fn(f32, f32) -> Pos2) {
    let tick = Stroke::new(1.0, EDGE);
    for k in 1..48 {
        let x = at(k as f32 * 7.5, 0.0).x;
        let long = if k % 2 == 0 { 7.0 } else { 3.5 };
        p.vline(x, map.top()..=map.top() + long, tick);
        p.vline(x, map.bottom() - long..=map.bottom(), tick);
    }
    for k in -17..18 {
        let y = at(0.0, k as f32 * 5.0).y;
        let long = if k % 2 == 0 { 7.0 } else { 3.5 };
        p.hline(map.left()..=map.left() + long, y, tick);
        p.hline(map.right() - long..=map.right(), y, tick);
    }
    for (_, ra, dec, mag) in STARS {
        p.circle_filled(at(ra, dec), (2.3 - mag * 0.5).max(0.9), TEXT.gamma_multiply(0.55));
    }
    // Stopping short of 0h and 24h, which are the two edges of the chart
    let road: Vec<Pos2> = (1..180).map(|k| at(k as f32 * 2.0, sun_path_dec(k as f32 * 2.0))).collect();
    p.extend(egui::Shape::dashed_line(&road, Stroke::new(1.0, AMBER.gamma_multiply(0.5)), 5.0, 5.0));
    p.text(at(205.0, sun_path_dec(205.0)) + Vec2::new(0.0, 8.0), Align2::CENTER_TOP, "the Sun's path", FontId::proportional(11.0), DIM);
    small(p, map.right_top() + Vec2::new(-14.0, 12.0), Align2::RIGHT_TOP, "FILLED: HEARD   RING: NOT YET", DIM);
    small(p, map.left_top() + Vec2::new(14.0, 12.0), Align2::LEFT_TOP, "EQUINOX 2000.0", DIM);
}

/// The declination of the Sun when it is at this right ascension.
fn sun_path_dec(ra: f32) -> f32 {
    (23.44_f32.to_radians().tan() * ra.to_radians().sin()).atan().to_degrees()
}

/// How late each timing session was, with how far a session can be trusted.
pub fn lateness(ui: &mut egui::Ui, late: &[f32]) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 124.0), egui::Sense::hover());
    let p = ui.painter_at(rect);
    let (lo, hi) = late.iter().fold((-1.0_f32, 3.0_f32), |(lo, hi), v| (lo.min(v - 0.3), hi.max(v + 0.3)));
    let g = Graph {
        r: Rect::from_min_max(rect.min + Vec2::new(34.0, 6.0), rect.max - Vec2::new(10.0, 32.0)),
        x: (0.5, POINTS as f32 + 0.5),
        y: (lo, hi),
    };
    g.rule_x(&p, 1.0, 1);
    g.rule_y(&p, round_step(hi - lo, 5.0));
    small(&p, g.r.center_bottom() + Vec2::new(0.0, 21.0), Align2::CENTER_TOP, "SESSION", DIM);
    p.extend(egui::Shape::dashed_line(&[g.at(0.5, 0.0), g.at(9.0, 0.0)], Stroke::new(1.0, DIM), 5.0, 4.0));
    let points: Vec<[f32; 2]> = late.iter().enumerate().map(|(k, ms)| [k as f32 + 1.0, *ms]).collect();
    g.trace(&p, &points, Stroke::new(1.0, EDGE));
    for v in &points {
        let ends = [g.at(v[0], v[1] - TIMING_NOISE_MS), g.at(v[0], v[1] + TIMING_NOISE_MS)];
        p.line_segment(ends, Stroke::new(1.2, AMBER));
        for end in ends {
            p.hline(end.x - 3.0..=end.x + 3.0, end.y, Stroke::new(1.2, AMBER));
        }
        p.circle_filled(g.at(v[0], v[1]), 2.8, AMBER);
    }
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
    pub(crate) fn draw_labels(&self, p: &egui::Painter, glass: Rect, casing: crate::theme::Casing) {
        let (name, note, color) = match self.inst.mode {
            InstrumentMode::VlfRadioArray if self.shows_earth_tape() => ("TAPE RECORDER   ONE NEIGHBOUR", "PRETEND YOU HAVE NEVER BEEN THERE", Color32::from_rgb(120, 78, 24)),
            InstrumentMode::VlfRadioArray if self.shows_shock() => ("SPECTROGRAPH   SOLAR ROLL", "IT IS FURTHER AWAY THAN IT SOUNDS", Color32::from_rgb(120, 78, 24)),
            InstrumentMode::VlfRadioArray => ("SPECTROGRAPH   0 TO 30 MHz", "IF IT BLINKS IN TIME, FOLD IT", Color32::from_rgb(120, 78, 24)),
            InstrumentMode::PulsarAtlas if self.shows_star_look() => ("PULSE SHAPES   WHOLE NIGHTS", "GO TO BED. IT LISTENS BETTER ALONE", Color32::from_rgb(38, 78, 58)),
            InstrumentMode::TransitPhotometer if self.shows_planet_look() => ("PHOTOMETER   THE FAR SIDE", "SEE WHAT YOU MISS WHEN IT GOES", Color32::from_rgb(30, 84, 84)),
            InstrumentMode::TransitPhotometer => ("PHOTOMETER   ONE STAR AT A TIME", "WAIT FOR A FEW ORBITS", Color32::from_rgb(30, 84, 84)),
            InstrumentMode::Seismometer if self.progress.core.open => ("SEISMIC RECORDER   DEEP DRAWER", "ONE OF THEM ALONE SAYS NOTHING", Color32::from_rgb(44, 62, 96)),
            InstrumentMode::Seismometer if self.progress.air.open => ("SNIFFER   WEIGHTS 1 TO 46", "HOLD YOUR BREATH", Color32::from_rgb(44, 62, 96)),
            InstrumentMode::Seismometer => ("SEISMIC RECORDER   3 CHANNELS", "ONE VAULT ALWAYS HEARS IT FIRST", Color32::from_rgb(44, 62, 96)),
            InstrumentMode::PolarizationScope if self.progress.shields.on.is_some() => ("POLARIMETER   CIRCULAR", "GIVE IT A WHOLE ORBIT AT EACH SETTING", Color32::from_rgb(38, 78, 58)),
            InstrumentMode::PolarizationScope => ("POLARIMETER   LINEAR", "IF IT SCRIBBLES IT'S ONLY SKY", Color32::from_rgb(38, 78, 58)),
            InstrumentMode::BlindSearchMatrix => ("PERIOD SEARCH   1024 TRIALS", "MOVE SLOWLY AND WATCH THE NUMBER", Color32::from_rgb(44, 44, 46)),
            InstrumentMode::InterferometerUv => ("INTERFEROMETER   5 MASTS", "GHOSTS MOVE. REAL THINGS STAY PUT", Color32::from_rgb(86, 52, 92)),
            InstrumentMode::Cosmology21Cm => ("21-CM RECEIVER   10 TO 28 MHz", "KEEP IT COLD AND LEAVE IT ALONE", Color32::from_rgb(38, 72, 88)),
            InstrumentMode::RoverTelemetry if self.progress.soundings.open => ("GROUND RADAR   60 ns DOWN", "HALF OF IT IS THE WAY BACK", Color32::from_rgb(112, 52, 30)),
            InstrumentMode::RoverTelemetry => ("ROVER CONTROL   PERDIX", "DON'T LET HIM RUN FLAT", Color32::from_rgb(112, 52, 30)),
            InstrumentMode::PulsarAtlas => ("STAR ATLAS   THIRTEEN PULSARS", "THE SLOW ONES NEED LONGER", Color32::from_rgb(52, 56, 100)),
            InstrumentMode::FrameInspector => ("PACKET MONITOR   32 BYTES A LINE", "OURS ALWAYS ADD UP", Color32::from_rgb(96, 36, 44)),
            InstrumentMode::CommsUplink => ("EARTH LINK   VIA L2 RELAY", "NO RELAY, NO EARTH", Color32::from_rgb(34, 66, 104)),
            InstrumentMode::LiveSky => ("REMOTE FEEDS   FROM EARTH", "NOTHING HERE IS MADE UP", Color32::from_rgb(70, 74, 40)),
            InstrumentMode::Decoder => ("SIGNAL FOLDER   ONES AND ZEROS", "TURN ONE DIAL AT A TIME", Color32::from_rgb(92, 66, 40)),
            InstrumentMode::AstrometryClock => ("RUBIDIUM CLOCK   STAR TRACKER", "RUNS FAST - SET IT BEFORE YOU TIME", Color32::from_rgb(120, 34, 30)),
            InstrumentMode::Archive => return,
        };
        // The flat of the moulding, above the glass
        let y = glass.top() - 7.0 - casing.moulding.y / 2.0;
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

    /// The array's three pictures: what the pairs of masts measure, the image that makes, and the image
    /// with the ghosts taken out.
    pub(crate) fn draw_image(&self, p: &egui::Painter, rect: Rect) {
        let gap = 34.0;
        let third = (rect.width() - 36.0 - 2.0 * gap) / 3.0;
        let side = third.min(rect.height() - 56.0).max(40.0);
        let top = rect.top() + 28.0;
        let left = |k: usize| rect.left() + 28.0 + k as f32 * (third + gap) + (third - side) / 2.0;
        // What is left under the squares holds the plan of the masts and a cut through each image.
        let below = |k: usize| Rect::from_min_max(Pos2::new(left(k), top + side + 44.0), Pos2::new(left(k) + side, rect.bottom() - 22.0));
        let extra = below(0).height() > 46.0;

        self.draw_pairs(p, Rect::from_min_size(Pos2::new(left(0), top), Vec2::splat(side)));
        if extra {
            self.draw_mast_plan(p, below(0));
        }
        let i = &self.interferometer;
        let stale = if i.clean_enabled { "" } else { "OFF. AN OLD PICTURE" };
        for (k, title, note, grid) in [(1, "RAW IMAGE, WITH GHOSTS", "", &i.dirty_map), (2, "CLEANED IMAGE", stale, &i.clean_map)] {
            let r = Rect::from_min_size(Pos2::new(left(k), top), Vec2::splat(side));
            self.draw_sky_square(p, r, title, note, grid, k == 2);
            if extra {
                draw_cut(p, below(k), grid);
            }
        }
    }

    /// Every pair of masts, as a point: how far apart it is in wavelengths, and which way it lies.
    fn draw_pairs(&self, p: &egui::Painter, r: Rect) {
        const REACH: f32 = 60.0;
        let c = Pos2::new(r.center().x.floor() + 0.5, r.center().y.floor() + 0.5);
        let rad = r.width() / 2.0;
        p.text(r.left_top() - Vec2::new(0.0, 6.0), Align2::LEFT_BOTTOM, "WHAT EACH PAIR SEES (u, v)", FontId::monospace(10.0), TEXT);
        for d in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
            p.line_segment([c, c + d * rad], Stroke::new(1.0, GRID));
            for k in 1..=12 {
                let half = d.rot90() * if k % 4 == 0 { 4.5 } else { 2.0 };
                let at = c + d * rad * k as f32 / 12.0;
                p.line_segment([at - half, at + half], Stroke::new(1.0, EDGE));
            }
        }
        let len = self.interferometer.uv_tracks.len().max(1) as f32;
        for (k, snap) in self.interferometer.uv_tracks.iter().enumerate() {
            let color = GREEN.gamma_multiply(0.86 * (k + 1) as f32 / len);
            for uv in snap.iter().filter(|uv| **uv != [0.0, 0.0]) {
                let at = Vec2::new(uv[0], -uv[1]) / REACH;
                p.circle_filled(c + at.clamp(-Vec2::splat(1.0), Vec2::splat(1.0)) * rad, 2.0, color);
            }
        }
        for lambda in [20.0, 40.0, 60.0] {
            p.circle_stroke(c, rad * lambda / REACH, Stroke::new(0.85, GRID));
            small(p, c + Vec2::new(rad * lambda / REACH - 4.0, 6.0), Align2::RIGHT_TOP, format!("{lambda:.0}"), DIM);
        }
        small(p, r.center_bottom() + Vec2::new(0.0, 9.0), Align2::CENTER_TOP, "WAVELENGTHS APART", DIM);
    }

    /// The masts from above, and which are working.
    fn draw_mast_plan(&self, p: &egui::Painter, r: Rect) {
        let scale = (r.height() / 960.0).min(r.width() * 0.6 / 1040.0);
        let at = |m: [f32; 2]| Pos2::new(r.left() + 500.0 * scale + 14.0 + m[0] * scale, r.center().y - m[1] * scale);
        let (masts, on) = (&self.interferometer.node_xy_m, &self.inst.array_nodes_online);
        for i in 0..masts.len() {
            for j in i + 1..masts.len() {
                if on[i] && on[j] {
                    p.line_segment([at(masts[i]), at(masts[j])], Stroke::new(1.0, GRID));
                }
            }
        }
        for (k, m) in masts.iter().enumerate() {
            if on[k] {
                p.circle_filled(at(*m), 3.0, GREEN);
            } else {
                p.circle_stroke(at(*m), 3.5, Stroke::new(1.2, RED));
            }
            small(p, at(*m) + Vec2::new(6.0, -5.0), Align2::LEFT_CENTER, k, TEXT);
        }
        let bar = Pos2::new(r.right() - 500.0 * scale - 4.0, r.center().y);
        p.hline(bar.x..=bar.x + 500.0 * scale, bar.y, Stroke::new(1.5, TEXT));
        for x in [0.0, 250.0, 500.0] {
            p.vline(bar.x + x * scale, bar.y - 4.0..=bar.y, Stroke::new(1.2, TEXT));
        }
        small(p, bar + Vec2::new(250.0 * scale, 4.0), Align2::CENTER_TOP, "500 m", TEXT);
        small(p, r.right_top() - Vec2::new(4.0, 0.0), Align2::RIGHT_TOP, "THE MASTS", DIM);
    }

    /// An image of the sky, ruled in degrees from the middle. East is to the left.
    fn draw_sky_square(&self, p: &egui::Painter, r: Rect, title: &str, note: &str, grid: &[[f32; UV_GRID_SIZE]; UV_GRID_SIZE], beam: bool) {
        let cell = r.width() / UV_GRID_SIZE as f32;
        for (gy, row) in grid.iter().enumerate() {
            for (gx, v) in row.iter().enumerate() {
                let at = Pos2::new(r.right() - (gx + 1) as f32 * cell, r.bottom() - (gy + 1) as f32 * cell);
                p.rect_filled(Rect::from_min_size(at, Vec2::splat(cell.ceil())).intersect(r), 0.0, heat(*v));
            }
        }
        p.rect_stroke(r, 0.0, Stroke::new(1.0, EDGE));
        p.text(r.left_top() - Vec2::new(0.0, 6.0), Align2::LEFT_BOTTOM, title, FontId::monospace(10.0), TEXT);
        small(p, r.right_top() - Vec2::new(0.0, 6.0), Align2::RIGHT_BOTTOM, note, AMBER);

        // The outer cells' middles are the edges of the field.
        let field = self.inst.beamwidth_deg * FIELD_BEAMS;
        let per_deg = (r.width() - cell) / field;
        let step = round_step(field, 5.0);
        let most = (field / 2.0 / step) as i32;
        for k in -most * 2..=most * 2 {
            let off = k as f32 * step / 2.0 * per_deg;
            let long = if k % 2 == 0 { 6.0 } else { 3.0 };
            p.vline(r.center().x + off, r.bottom()..=r.bottom() + long, Stroke::new(1.0, EDGE));
            p.hline(r.left() - long..=r.left(), r.center().y + off, Stroke::new(1.0, EDGE));
            if k % 2 == 0 {
                let deg = k as f32 * step / 2.0;
                let text = if k == 0 { "0".into() } else if step < 1.0 { format!("{deg:+.1}") } else { format!("{deg:+.0}") };
                small(p, Pos2::new(r.center().x - off, r.bottom() + 8.0), Align2::CENTER_TOP, &text, TEXT);
                small(p, Pos2::new(r.left() - 8.0, r.center().y - off), Align2::RIGHT_CENTER, &text, TEXT);
            }
        }
        small(p, Pos2::new(r.center().x, r.bottom() + 21.0), Align2::CENTER_TOP, "DEGREES FROM THE MIDDLE", DIM);
        small(p, r.left_center() + Vec2::new(5.0, 0.0), Align2::LEFT_CENTER, "E", TEXT);
        small(p, r.center_top() + Vec2::new(0.0, 4.0), Align2::CENTER_TOP, "N", TEXT);
        for d in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
            p.line_segment([r.center() + d * 9.0, r.center() + d * 16.0], Stroke::new(1.0, AMBER));
        }
        if beam {
            // The smallest thing the cleaned image can show, as on any radio map
            let at = r.left_bottom() + Vec2::new(1.0, -1.0) * (BEAM_CELLS / 2.0 * cell + 6.0);
            p.circle(at, BEAM_CELLS / 2.0 * cell, WELL, Stroke::new(1.3, AMBER));
            let deg = BEAM_CELLS * cell / per_deg;
            small(p, at + Vec2::new(BEAM_CELLS / 2.0 * cell + 6.0, 0.0), Align2::LEFT_CENTER, format!("SHARPEST {deg:.1}°"), AMBER);
        }
    }

    /// The radio sky falling past, with its frequency underneath and the colours' strengths beside it.
    pub(crate) fn draw_waterfall_sized(&self, ui: &mut egui::Ui, height: f32) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), egui::Sense::hover());
        let p = ui.painter_at(rect);
        let g = Graph {
            r: Rect::from_min_max(rect.min + Vec2::new(8.0, 9.0), rect.max - Vec2::new(54.0, 34.0)),
            x: (0.0, BAND_MHZ),
            y: (0.0, 1.0),
        };
        g.rule_x(&p, 5.0, 5);
        p.rect_filled(g.r, 0.0, WELL);
        let cell = Vec2::new(g.r.width() / (FFT_SIZE / 2) as f32, g.r.height() / self.waterfall_history.len().max(1) as f32);
        let shade_of = |db: f32| ((db - FAINT_DB) / (BRIGHT_DB - FAINT_DB)).clamp(0.0, 1.0);
        for (r, row) in self.waterfall_history.iter().enumerate() {
            let fade = self.inst.crt_persistence.powf(r as f32 * 0.06).clamp(0.35, 1.0);
            for (c, db) in row.iter().enumerate() {
                let at = g.r.min + Vec2::new(c as f32 * cell.x, r as f32 * cell.y);
                let level = ((db - FAINT_DB) / (BRIGHT_DB - FAINT_DB) * fade).clamp(0.0, 1.0);
                p.rect_filled(Rect::from_min_size(at, cell.ceil()).intersect(g.r), 0.0, heat(level));
            }
        }
        p.rect_stroke(g.r, 0.0, Stroke::new(1.0, EDGE));
        small(&p, g.r.center_bottom() + Vec2::new(0.0, 21.0), Align2::CENTER_TOP, "MHz", DIM);

        // The receiver's pointer
        let x = g.at(self.inst.bfo_freq_mhz, 0.0).x;
        p.vline(x, g.r.y_range(), Stroke::new(1.2, Color32::from_rgba_unmultiplied(120, 245, 160, 200)));
        for (y, d) in [(g.r.top(), -1.0), (g.r.bottom(), 1.0)] {
            let points = vec![Pos2::new(x, y), Pos2::new(x - 5.0, y + d * 8.0), Pos2::new(x + 5.0, y + d * 8.0)];
            p.add(egui::Shape::convex_polygon(points, AMBER, Stroke::NONE));
        }

        // What the colours mean, for the newest line
        let wedge = Rect::from_min_max(Pos2::new(g.r.right() + 12.0, g.r.top() + 14.0), Pos2::new(g.r.right() + 22.0, g.r.bottom()));
        let bands = 32;
        for k in 0..bands {
            let h = wedge.height() / bands as f32;
            let at = Pos2::new(wedge.left(), wedge.bottom() - (k + 1) as f32 * h);
            p.rect_filled(Rect::from_min_size(at, Vec2::new(wedge.width(), h.ceil())), 0.0, heat(k as f32 / (bands - 1) as f32));
        }
        p.rect_stroke(wedge, 0.0, Stroke::new(1.0, EDGE));
        for db in [-40.0, -30.0, -20.0, -10.0] {
            let y = wedge.bottom() - shade_of(db) * wedge.height();
            p.hline(wedge.right()..=wedge.right() + 4.0, y, Stroke::new(1.0, EDGE));
            small(&p, Pos2::new(wedge.right() + 7.0, y), Align2::LEFT_CENTER, format!("{db:.0}"), TEXT);
        }
        small(&p, Pos2::new(wedge.left(), g.r.top()), Align2::LEFT_TOP, "dB", DIM);
    }

    /// The spectrum analyser, and the pulse folded from it.
    pub(crate) fn draw_analyser(&self, p: &egui::Painter, rect: Rect, pointer: Option<Pos2>) {
        let half = rect.height() / 2.0;
        let title = |y: f32, text: &str| p.text(Pos2::new(rect.left(), y), Align2::LEFT_TOP, text, FontId::monospace(11.5), TEXT);

        title(rect.top(), "SPECTRUM NOW (dB AGAINST MHz)");
        let mhz = |k: usize| k as f32 / (FFT_SIZE / 2) as f32 * BAND_MHZ;
        let now: Vec<[f32; 2]> = self.latest_spectrum_db.iter().enumerate().map(|(k, db)| [mhz(k), *db]).collect();
        let peaks: Vec<[f32; 2]> = (0..FFT_SIZE / 2)
            .map(|k| [mhz(k), self.waterfall_history.iter().filter_map(|row| row.get(k)).copied().fold(-110.0, f32::max)])
            .collect();
        let top = peaks.iter().map(|v| v[1]).fold(-10.0, f32::max);
        let g = Graph {
            r: Rect::from_min_max(rect.min + Vec2::new(34.0, 20.0), Pos2::new(rect.right() - 10.0, rect.top() + half - 30.0)),
            x: (0.0, BAND_MHZ),
            y: (-60.0, (top / 10.0).ceil() * 10.0),
        };
        g.rule_x(p, 5.0, 5);
        g.rule_y(p, 10.0);
        g.trace(p, &peaks, Stroke::new(1.0, GREEN.gamma_multiply(0.35)));
        g.trace(p, &now, Stroke::new(1.5, GREEN));
        let tuned = g.at(self.inst.bfo_freq_mhz, 0.0).x;
        p.extend(egui::Shape::dashed_line(&[Pos2::new(tuned, g.r.top()), Pos2::new(tuned, g.r.bottom())], Stroke::new(1.0, AMBER.gamma_multiply(0.7)), 4.0, 4.0));
        small(p, g.r.right_top() + Vec2::new(-6.0, 5.0), Align2::RIGHT_TOP, "FAINT LINE: LOUDEST IN VIEW", DIM);
        g.read(p, &now, pointer, |v| format!("{:.1} MHz  {:.0} dB", v[0], v[1]));

        let y = rect.top() + half;
        let f = &self.fold;
        let state = if f.is_locked() { "LOCKED" } else if f.is_ready() { "" } else { "ACQUIRING" };
        title(y, &format!("PULSE FOLD: PERIOD {:.4}s, {} SAMPLES, {:.2}σ {state}", f.fold_period_sec, f.total_samples, f.snr_sigma));
        self.point_out(p, Rect::from_min_max(Pos2::new(rect.left(), y - 5.0), rect.max).shrink(2.0), crate::academy::Spot::Pulse);
        let g = Graph {
            r: Rect::from_min_max(Pos2::new(rect.left() + 34.0, y + 20.0), Pos2::new(rect.right() - 10.0, rect.bottom() - 66.0)),
            x: (0.0, 2.0),
            y: (-0.08, 1.4),
        };
        g.rule_x(p, 0.5, 5);
        g.rule_y(p, 0.5);
        let turn: Vec<f32> = f.normalized_profile().iter().map(|v| v[1] as f32).collect();
        let beats = two_turns(&turn);
        let last = (beats.len().max(2) - 1) as f32;
        let trace: Vec<[f32; 2]> = beats.iter().enumerate().map(|(i, v)| [i as f32 / last * 2.0, *v]).collect();
        g.trace(p, &trace, Stroke::new(1.8, AMBER));
        small(p, g.r.right_top() + Vec2::new(-6.0, 5.0), Align2::RIGHT_TOP, "TURNS OF THE STAR. THE SAME BEAT TWICE", DIM);
        g.read(p, &trace, pointer, |v| format!("{:.2} TURNS  {:.3} s", v[0], v[0] * f.fold_period_sec));

        let gauge = Rect::from_min_size(Pos2::new(g.r.left(), rect.bottom() - 26.0), Vec2::new(g.r.width(), 8.0));
        small(p, gauge.left_top() - Vec2::new(0.0, 5.0), Align2::LEFT_BOTTOM, "STRENGTH OF THE BEAT, IN SIGMAS. PAST THE MARK IT LOCKS", DIM);
        bar_gauge(p, gauge, f.snr_sigma, 5.0, 1.0, Some(FOLD_LOCK_SIGMA), if f.is_locked() { GREEN } else { AMBER });
    }

    /// The folded pulse, small, as the atlas shows it.
    pub(crate) fn draw_beat(&self, ui: &mut egui::Ui) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 124.0), egui::Sense::hover());
        let p = ui.painter_at(rect);
        let g = Graph { r: Rect::from_min_max(rect.min + Vec2::new(8.0, 6.0), rect.max - Vec2::new(10.0, 32.0)), x: (0.0, 2.0), y: (-0.08, 1.12) };
        g.rule_x(&p, 0.5, 5);
        p.rect_stroke(g.r, 0.0, Stroke::new(1.0, EDGE));
        small(&p, g.r.center_bottom() + Vec2::new(0.0, 21.0), Align2::CENTER_TOP, "THE PULSE YOU ARE TUNED TO, TWICE", DIM);
        let turn: Vec<f32> = self.fold.normalized_profile().iter().map(|v| v[1] as f32).collect();
        let beats = two_turns(&turn);
        let last = (beats.len().max(2) - 1) as f32;
        let trace: Vec<[f32; 2]> = beats.iter().enumerate().map(|(i, v)| [i as f32 / last * 2.0, *v]).collect();
        g.trace(&p, &trace, Stroke::new(1.5, AMBER));
    }

    /// Perdix's own dials, if there is room left for them.
    pub(crate) fn draw_rover_dials(&self, ui: &mut egui::Ui) {
        if ui.available_height() < 96.0 {
            return;
        }
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 92.0), egui::Sense::hover());
        let p = ui.painter_at(rect);
        let low = self.rover.battery_pct < 20.0;
        let dials = [
            ("BATTERY, PERCENT", self.rover.battery_pct, 100.0, 20.0, if low { RED } else { GREEN }),
            ("WHEEL MOTORS, AMPS", self.rover.wheel_current_a, 8.0, 2.0, BLUE),
        ];
        for (k, (name, value, full, step, color)) in dials.into_iter().enumerate() {
            let at = rect.min + Vec2::new(8.0, 4.0 + k as f32 * 44.0);
            small(&p, at, Align2::LEFT_TOP, name, DIM);
            bar_gauge(&p, Rect::from_min_size(at + Vec2::new(0.0, 14.0), Vec2::new(rect.width() - 24.0, 8.0)), value, full, step, None, color);
        }
    }

    /// The newest packet as it comes down the wire, with its parts marked off.
    pub(crate) fn draw_packet_bits(&self, ui: &mut egui::Ui) {
        let Some(frame) = self.inspector.frames.back() else { return };
        let size = Vec2::new(ui.available_width(), ui.available_height().min(260.0));
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let p = ui.painter_at(rect);
        let r = Rect::from_min_max(rect.min + Vec2::new(4.0, 24.0), rect.max - Vec2::new(4.0, 26.0));
        let title = format!("PACKET {} ON THE WIRE, 256 BITS", frame.frame_id);
        small(&p, rect.left_top() + Vec2::new(4.0, 6.0), Align2::LEFT_TOP, title, DIM);
        let bit_w = r.width() / 256.0;
        let level = |k: usize| if frame.bytes[k / 8] >> (7 - k % 8) & 1 == 1 { r.top() + 4.0 } else { r.bottom() - 6.0 };
        for byte in 0..=32 {
            let x = r.left() + byte as f32 * 8.0 * bit_w;
            p.vline(x, r.y_range(), Stroke::new(1.0, GRID));
        }
        let mut wave = Vec::with_capacity(512);
        for k in 0..256 {
            for x in [k, k + 1] {
                wave.push(Pos2::new(r.left() + x as f32 * bit_w, level(k)));
            }
        }
        let fits = frame.computed_crc == frame.packet_crc;
        p.add(egui::Shape::line(wave, Stroke::new(1.2, if fits { GREEN } else { RED })));
        for (from, to, name) in [(0, 2, "MARK"), (2, 6, "NUMBER"), (6, 10, "CLOCK"), (10, 30, "DATA"), (30, 32, "SUM")] {
            let x = |byte: usize| r.left() + byte as f32 * 8.0 * bit_w;
            let (a, b, y) = (x(from) + 2.0, x(to) - 2.0, r.bottom() + 6.0);
            p.hline(a..=b, y, Stroke::new(1.0, AMBER));
            for end in [a, b] {
                p.vline(end, y - 4.0..=y, Stroke::new(1.0, AMBER));
            }
            small(&p, Pos2::new((a + b) / 2.0, y + 4.0), Align2::CENTER_TOP, name, TEXT);
        }
    }

    /// Where the two spacecraft are in the sky, and the relay's way across it.
    pub(crate) fn draw_passes(&self, p: &egui::Painter, dial: Rect, lro_deg: f32) {
        let c = Pos2::new(dial.center().x.floor() + 0.5, dial.center().y.floor() + 0.5);
        let rad = (dial.width().min(dial.height()) * 0.5 - 24.0).max(24.0);
        for up in [0.0, 30.0, 60.0] {
            let r = (90.0 - up) / 90.0 * rad;
            p.circle_stroke(c, r, Stroke::new(if up == 0.0 { 1.3 } else { 0.85 }, if up == 0.0 { EDGE } else { GRID }));
            small(p, c + Vec2::new(4.0, -r - 1.0), Align2::LEFT_BOTTOM, format!("{up:.0}°"), DIM);
        }
        for d in [Vec2::X, Vec2::Y] {
            p.line_segment([c - d * rad, c + d * rad], Stroke::new(1.0, GRID));
        }
        for deg in (0..360).step_by(10) {
            let out = Vec2::angled((deg as f32).to_radians());
            p.line_segment([c + out * rad, c + out * (rad + if deg % 30 == 0 { 8.0 } else { 4.0 })], Stroke::new(1.0, EDGE));
        }
        small(p, dial.left_bottom() + Vec2::new(12.0, -4.0), Align2::LEFT_BOTTOM, "OUTER RING: THE HORIZON", DIM);
        // Things below the horizon wait just outside it.
        let at = |up: f32, turn: f32| c + Vec2::new(turn.cos(), -turn.sin()) * ((90.0 - up.clamp(-8.0, 90.0)) / 90.0 * rad);
        let t = self.truth.mission_time_sec;
        let tau = std::f64::consts::TAU;
        let relay_turn = |t: f64| 2.1 - (t * 0.015).rem_euclid(tau) as f32;

        let relay = self.truth.l2_relay_elevation_deg;
        let dark = self.progress.eclipse.relay_is_dark() || self.is_off(crate::seventh::RELAY);
        if !dark {
            // The rest of this pass, or the whole of the next one
            let up: Vec<f64> = (0..150).map(|k| k as f64 * 2.0).skip_while(|s| self.truth.relay_elevation_in(*s) <= 0.0).take_while(|s| self.truth.relay_elevation_in(*s) > 0.0).collect();
            let road: Vec<Pos2> = up.iter().map(|s| at(self.truth.relay_elevation_in(*s), relay_turn(t + s))).collect();
            p.extend(egui::Shape::dashed_line(&road, Stroke::new(1.0, GREEN.gamma_multiply(0.6)), 4.0, 4.0));
        }
        let lro = at(lro_deg, (t * 0.03).rem_euclid(tau) as f32 + 0.6);
        let l2 = at(relay, relay_turn(t));
        for (pos, name, up, color) in [(lro, "LRO", lro_deg, if lro_deg > 0.0 { BLUE } else { RED }), (l2, "L2-SAT", relay, if relay > 0.0 { GREEN } else { AMBER })] {
            // A spacecraft: a box with two panels
            p.rect_filled(Rect::from_center_size(pos, Vec2::splat(5.0)), 0.0, color);
            for side in [-7.0, 7.0] {
                p.rect_stroke(Rect::from_center_size(pos + Vec2::new(side, 0.0), Vec2::new(7.0, 4.0)), 0.0, Stroke::new(1.0, color));
            }
            let left = pos.x > c.x + rad * 0.4;
            let (dx, align) = if left { (-14.0, Align2::RIGHT_CENTER) } else { (14.0, Align2::LEFT_CENTER) };
            p.text(pos + Vec2::new(dx, -7.0), align, format!("{name} ({up:+.1}°)"), FontId::monospace(10.0), color);
        }

    }

    /// When the relay comes and goes.
    pub(crate) fn draw_relay_forecast(&self, p: &egui::Painter, rect: Rect) {
        let dark = self.progress.eclipse.relay_is_dark() || self.is_off(crate::seventh::RELAY);
        let g = Graph {
            r: Rect::from_min_max(rect.min + Vec2::new(38.0, 22.0), rect.max - Vec2::new(14.0, 34.0)),
            x: (0.0, 300.0),
            y: (-50.0, 50.0),
        };
        small(p, Pos2::new(g.r.left(), g.r.top() - 4.0), Align2::LEFT_BOTTOM, "RELAY FORECAST, DEGREES UP", DIM);
        g.rule_x(p, 60.0, 6);
        g.rule_y(p, 25.0);
        small(p, g.r.center_bottom() + Vec2::new(0.0, 21.0), Align2::CENTER_TOP, "SECONDS FROM NOW", DIM);
        p.line_segment([g.at(0.0, 0.0), g.at(300.0, 0.0)], Stroke::new(1.2, EDGE));
        if dark {
            p.rect_filled(Rect::from_center_size(g.at(150.0, 25.0), Vec2::new(200.0, 13.0)), 0.0, WELL);
            p.text(g.at(150.0, 25.0), Align2::CENTER_CENTER, "NO FORECAST. THE RELAY IS DARK", FontId::monospace(10.5), RED);
            return;
        }
        for k in 0..150 {
            let s = k as f64 * 2.0;
            let (a, b) = (self.truth.relay_elevation_in(s), self.truth.relay_elevation_in(s + 2.0));
            let up = a > 0.0;
            p.line_segment([g.at(s as f32, a), g.at(s as f32 + 2.0, b)], Stroke::new(1.5, if up { GREEN } else { AMBER }));
            if up != (b > 0.0) {
                let (word, color) = if up { ("SETS", AMBER) } else { ("RISES", GREEN) };
                let x = g.at(s as f32 + 1.0, 0.0);
                p.circle_filled(x, 2.5, color);
                // On the side of the crossing that the curve leaves empty
                let (dx, dy, align) = match up {
                    true if x.x > g.r.right() - 70.0 => (-6.0, 4.0, Align2::RIGHT_TOP),
                    true => (6.0, -3.0, Align2::LEFT_BOTTOM),
                    false if x.x > g.r.right() - 70.0 => (-6.0, -3.0, Align2::RIGHT_BOTTOM),
                    false => (6.0, 4.0, Align2::LEFT_TOP),
                };
                small(p, x + Vec2::new(dx, dy), align, format!("{word} {:.0} s", s + 1.0), color);
            }
        }
    }

    /// The light of a star: every orbit on top of the last, and the light arriving now.
    pub(crate) fn draw_light(&self, p: &egui::Painter, rect: Rect, pointer: Option<Pos2>) {
        let hunt = &self.progress.hunt;
        let depth = hunt.target().depth() * 100.0;
        let ends = |points: &[[f32; 2]], lo: f32, hi: f32| (points.iter().map(|v| v[1]).fold(lo, f32::min), points.iter().map(|v| v[1]).fold(hi, f32::max));
        let split = rect.top() + rect.height() * 0.64;

        let folded: Vec<[f32; 2]> = hunt.folded().iter().map(|v| [v[0] as f32, v[1] as f32 * 100.0]).collect();
        let g = Graph {
            r: Rect::from_min_max(rect.min + Vec2::new(46.0, 16.0), Pos2::new(rect.right() - 12.0, split - 38.0)),
            x: (0.0, 1.0),
            y: ends(&folded, 100.0 - depth * 1.7, 100.0 + depth * 0.7),
        };
        small(p, Pos2::new(g.r.left(), rect.top()), Align2::LEFT_TOP, "PERCENT OF FULL LIGHT", DIM);
        g.rule_x(p, 0.1, 5);
        g.rule_y(p, round_step(g.y.1 - g.y.0, 8.0));
        small(p, g.r.center_bottom() + Vec2::new(0.0, 22.0), Align2::CENTER_TOP, "PART OF ONE ORBIT", DIM);
        for v in &folded {
            p.circle_filled(g.at(v[0], v[1]), 2.3, BLUE);
        }
        // The player's line, and its depth marked off as on a drawing
        let guess = 100.0 - hunt.guess_depth * 100.0;
        let (full, floor) = (g.at(0.0, 100.0).y, g.at(0.0, guess).y);
        p.extend(egui::Shape::dashed_line(&[Pos2::new(g.r.left(), full), Pos2::new(g.r.right(), full)], Stroke::new(1.0, DIM), 6.0, 5.0));
        p.hline(g.r.x_range(), floor, Stroke::new(1.8, AMBER));
        let x = g.at(0.1, 0.0).x;
        p.vline(x, full..=floor, Stroke::new(1.0, AMBER));
        if floor - full > 12.0 {
            for (y, d) in [(full, 1.0), (floor, -1.0)] {
                for side in [-3.0, 3.0] {
                    p.line_segment([Pos2::new(x, y), Pos2::new(x + side, y + d * 5.0)], Stroke::new(1.0, AMBER));
                }
            }
        }
        small(p, Pos2::new(x + 7.0, floor + 5.0), Align2::LEFT_TOP, format!("{:.3}% DEEP", hunt.guess_depth * 100.0), AMBER);
        g.read(p, &folded, pointer, |v| format!("{:.2} OF AN ORBIT  {:.3}%", v[0], v[1]));

        let live = if self.truth.is_day() { "LIVE. DAYTIME: SCATTERED SUNLIGHT ADDS NOISE" } else { "LIVE. NIGHT: BEST CONDITIONS" };
        p.text(Pos2::new(rect.left(), split), Align2::LEFT_TOP, live, FontId::monospace(10.5), DIM);
        let raw: Vec<[f32; 2]> = self.photometer_buffer.iter().enumerate().map(|(i, v)| [i as f32, v * 100.0]).collect();
        let g = Graph {
            r: Rect::from_min_max(Pos2::new(rect.left() + 46.0, split + 20.0), rect.max - Vec2::new(12.0, 8.0)),
            x: (0.0, raw.len().max(2) as f32 - 1.0),
            y: ends(&raw, 98.0, 100.6),
        };
        small(p, Pos2::new(g.r.right(), split + 2.0), Align2::RIGHT_TOP, "NEWEST AT THE RIGHT", DIM);
        for k in 1..10 {
            p.vline(g.r.left() + g.r.width() * k as f32 / 10.0, g.r.y_range(), Stroke::new(1.0, GRID));
        }
        g.rule_y(p, round_step(g.y.1 - g.y.0, 6.0));
        g.trace(p, &raw, Stroke::new(1.2, BLUE));
    }

    /// The hydrogen receiver: the whole sky, what is left without the Galaxy, and how sure it is.
    pub(crate) fn draw_hydrogen(&self, p: &egui::Painter, rect: Rect, pointer: Option<Pos2>) {
        let s = &self.cosmo;
        let half = rect.width() / 2.0;
        let graph = |k: f32, y: (f32, f32)| Graph {
            r: Rect::from_min_max(
                Pos2::new(rect.left() + k * half + 46.0, rect.top() + 46.0),
                Pos2::new(rect.left() + (k + 1.0) * half - 14.0, rect.bottom() - 76.0),
            ),
            x: (10.0, 28.0),
            y,
        };
        let points = |values: &[f32]| -> Vec<[f32; 2]> { values.iter().enumerate().map(|(i, v)| [CosmologyPipeline::freq_mhz(i), *v]).collect() };
        // Along the top, the redshift that hydrogen's line would need to land there
        let rule = |g: &Graph, step: f32| {
            g.rule_x(p, 2.0, 4);
            g.rule_y(p, step);
            for z in [50.0, 60.0, 70.0, 80.0, 100.0, 120.0, 140.0] {
                let x = g.at(HYDROGEN_MHZ / (1.0 + z), 0.0).x;
                p.vline(x, g.r.top() - 6.0..=g.r.top(), Stroke::new(1.0, EDGE));
                small(p, Pos2::new(x, g.r.top() - 7.0), Align2::CENTER_BOTTOM, format!("{z:.0}"), DIM);
            }
        };
        let title = |g: &Graph, text: &str| {
            p.text(Pos2::new(g.r.left(), rect.top() + 6.0), Align2::LEFT_TOP, text, FontId::monospace(10.5), TEXT);
            small(p, g.r.left_top() + Vec2::new(-16.0, -7.0), Align2::RIGHT_BOTTOM, "z", DIM);
            small(p, g.r.left_bottom() + Vec2::new(-9.0, 9.0), Align2::RIGHT_TOP, "MHz", DIM);
        };
        // Whole steps, so that the scale holds still while the noise moves
        let fit = |values: &[f32], lo: f32, hi: f32| {
            let lo = values.iter().copied().fold(lo, f32::min);
            let hi = values.iter().copied().fold(hi, f32::max);
            let step = round_step(hi - lo, 7.0);
            ((lo / step).floor() * step, (hi / step).ceil() * step, step)
        };

        let (lo, hi, step) = fit(&s.raw_sky_k, 0.0, 1000.0);
        let sky = graph(0.0, (lo, hi));
        title(&sky, "THE GALAXY, IN THE WAY (KELVIN)");
        rule(&sky, step);
        let raw = points(&s.raw_sky_k);
        sky.trace(p, &raw, Stroke::new(1.6, RED));
        sky.read(p, &raw, pointer, |v| format!("{:.1} MHz  {:.0} K", v[0], v[1]));

        let (lo, hi, step) = fit(&s.residual_mk, -260.0, 160.0);
        let left = graph(1.0, (lo, hi));
        title(&left, "WHAT IS LEFT (mK). LOOK FOR A DIP");
        rule(&left, step);
        let zero = |mhz: f32| left.at(mhz, 0.0);
        p.extend(egui::Shape::dashed_line(&[zero(10.0), zero(28.0)], Stroke::new(1.0, DIM), 6.0, 5.0));
        let residual = points(&s.residual_mk);
        left.trace(p, &residual, Stroke::new(1.6, GREEN));
        // How far noise alone throws a point, drawn to the graph's own scale
        let noise = s.noise_mk(self.inst.cryo_temp_k);
        let bar = noise / (hi - lo) * left.r.height();
        let at = Pos2::new(left.r.right() - 18.0, left.r.top() + 12.0 + bar.min(left.r.height() * 0.4));
        if bar < left.r.height() * 0.4 {
            p.vline(at.x, at.y - bar..=at.y + bar, Stroke::new(1.3, AMBER));
            for y in [-bar, bar] {
                p.hline(at.x - 4.0..=at.x + 4.0, at.y + y, Stroke::new(1.3, AMBER));
            }
        }
        small(p, at - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, format!("NOISE ±{noise:.0}"), AMBER);
        left.read(p, &residual, pointer, |v| format!("{:.1} MHz  {:.0} mK", v[0], v[1]));

        let gauge = |g: &Graph, name: &str| {
            let y = rect.bottom() - 30.0;
            small(p, Pos2::new(g.r.left(), y - 6.0), Align2::LEFT_BOTTOM, name, DIM);
            Rect::from_min_max(Pos2::new(g.r.left(), y), Pos2::new(g.r.right(), y + 9.0))
        };
        // The receiver stops counting at 500 hours, and the dip at 18.
        bar_gauge(p, gauge(&sky, "HOURS OF DATA"), s.integrated_hours, 500.0, 100.0, None, GREEN);
        let sure = s.trough_snr > TROUGH_SIGMA;
        bar_gauge(p, gauge(&left, "HOW SURE THE DIP IS, IN SIGMAS. PAST THE MARK IS ENOUGH"), s.trough_snr, 18.0, 3.0, Some(TROUGH_SIGMA), if sure { GREEN } else { AMBER });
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
    fn a_scale_may_run_backwards_and_shows_no_spare_decimals() {
        let g = Graph { r: Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.0)), x: (0.0, 10.0), y: (2.0, 0.0) };
        assert_eq!((g.at(5.0, 0.0), g.at(5.0, 2.0)), (Pos2::new(50.0, 0.0), Pos2::new(50.0, 100.0)));
        assert_eq!(marks(g.y, 0.5), 0..=4);
        assert_eq!([on_scale(0.5, 0.5), on_scale(99.8, 0.2), on_scale(5.0, 1.0), on_scale(20_000.0, 10_000.0)], ["0.5", "99.8", "5", "20k"]);
    }

    #[test]
    fn jupiter_is_near_the_suns_path() {
        let (ra, dec) = crate::jupiter::AT;
        assert!((sun_path_dec(ra) - dec).abs() < 2.0, "{} {dec}", sun_path_dec(ra));
        assert!((sun_path_dec(90.0) - 23.44).abs() < 0.01 && (sun_path_dec(270.0) + 23.44).abs() < 0.01);
    }

    #[test]
    fn scales_go_up_in_round_steps() {
        for (span, step) in [(420.0, 100.0), (52_000.0, 10_000.0), (12.5, 2.0), (1.4, 0.2)] {
            assert!((round_step(span, 7.0) / step - 1.0).abs() < 0.01, "{span}: {}", round_step(span, 7.0));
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
