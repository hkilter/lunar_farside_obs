//! What can be made out from the bunk with the lamp on: a tally on the wall, and a shelf with a tin on
//! it. Nothing here is announced. It is only a little different every time the light goes out.

use crate::app::LunarTerminalApp;
use crate::sixth::Stage;
use crate::theme::*;
use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, Vec2};
use std::f32::consts::TAU;

/// How many nights Marit counted.
const MARIT: u32 = 41;
/// Days from planting until the bean is up, in flower and in pod.
const UP: f64 = 2.5;
const FLOWER: f64 = 16.0;
const PODS: f64 = 28.0;

#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub enum Bean {
    Soup,
    Soil,
    Up,
    Flower,
    Pods,
}

impl LunarTerminalApp {
    /// How long the player has been here: ten hours at the desk are a day, and so is a night in the bunk.
    pub(crate) fn days_here(&self) -> f64 {
        self.progress.played_sec / 600.0 + self.progress.rest.nights as f64
    }

    fn bean_days(&self) -> Option<f64> {
        self.progress.rest.planted.map(|from| (self.days_here() - from).max(0.0))
    }

    pub(crate) fn bean(&self) -> Bean {
        match self.bean_days() {
            None => Bean::Soup,
            Some(d) if d < UP => Bean::Soil,
            Some(d) if d < FLOWER => Bean::Up,
            Some(d) if d < PODS => Bean::Flower,
            Some(_) => Bean::Pods,
        }
    }

    /// What there is to paint, `gone` of the way through a night.
    pub(crate) fn beside_the_bunk(&self, gone: f32) -> Bedside {
        let rest = &self.progress.rest;
        Bedside {
            bean_days: self.bean_days().map_or(0.0, |d| d + gone as f64),
            days: self.days_here(),
            tally: if rest.has_told("marks") { rest.nights } else { 0 },
            mugs: if self.progress.sixth.stage == Stage::Done { 2 } else { 1 },
        }
    }
}

pub struct Bedside {
    bean_days: f64,
    days: f64,
    tally: u32,
    mugs: u32,
}

impl Bedside {
    /// Below the paper, which is what gives the light.
    pub fn paint(&self, p: &egui::Painter, paper: Rect) {
        let wall = paper.left_bottom() + Vec2::new(0.0, 74.0);
        tally(p, wall, MARIT, Color32::from_gray(70));
        tally(p, wall + Vec2::new(0.0, 24.0), self.tally, AMBER.gamma_multiply(0.6));

        // The top of the shelf, seen a little from above
        let left = paper.right() - 250.0;
        let back = paper.bottom() + 132.0;
        let board = vec![Pos2::new(left + 10.0, back), Pos2::new(paper.right() - 10.0, back), Pos2::new(paper.right(), back + 20.0), Pos2::new(left, back + 20.0)];
        p.add(Shape::convex_polygon(board, Color32::from_rgb(34, 31, 29), Stroke::NONE));
        p.rect_filled(Rect::from_min_max(Pos2::new(left, back + 20.0), Pos2::new(paper.right(), back + 25.0)), 0.0, Color32::from_rgb(20, 18, 18));
        // A ring for every few days of putting a mug down
        for n in 0..((self.days / 3.0) as u32).min(9) {
            let at = Pos2::new(left + 24.0 + 128.0 * scatter(n + 400), back + 7.0 + 6.0 * scatter(n + 500));
            p.add(egui::epaint::EllipseShape::stroke(at, Vec2::new(11.0, 4.0), Stroke::new(1.0, Color32::from_rgb(78, 58, 40))));
        }
        for n in 0..self.mugs {
            mug(p, Pos2::new(left + 48.0 + 44.0 * n as f32, back + 12.0));
        }
        bean(p, Pos2::new(paper.right() - 52.0, back + 11.0), self.bean_days);
    }
}

/// Strokes in fives, the fifth across the other four.
fn tally(p: &egui::Painter, at: Pos2, count: u32, color: Color32) {
    // As many as there is wall for
    for n in 0..count.min(3 * 45) {
        let (five, k) = (n / 5, n % 5);
        let from = at + Vec2::new((five % 9) as f32 * 30.0, (five / 9) as f32 * 20.0);
        let lean = 2.0 * scatter(n + 900) - 1.0;
        let line = if k < 4 {
            [from + Vec2::new(k as f32 * 5.0 + lean, 0.0), from + Vec2::new(k as f32 * 5.0 - lean, 13.0 + lean)]
        } else {
            [from + Vec2::new(-4.0, 11.0 + lean), from + Vec2::new(19.0, 2.0 - lean)]
        };
        p.line_segment(line, Stroke::new(1.2, color));
    }
}

fn mug(p: &egui::Painter, foot: Pos2) {
    let china = Color32::from_rgb(92, 88, 82);
    p.circle_stroke(foot + Vec2::new(10.0, -9.0), 5.0, Stroke::new(2.0, china));
    p.rect_filled(Rect::from_min_max(foot + Vec2::new(-9.0, -18.0), foot + Vec2::new(9.0, 0.0)), 2.0, china);
    p.add(egui::epaint::EllipseShape::filled(foot - Vec2::new(0.0, 18.0), Vec2::new(9.0, 2.5), Color32::from_rgb(38, 28, 22)));
}

fn leaf(p: &egui::Painter, at: Pos2, along: Vec2, color: Color32) {
    let side = along.rot90() * 0.32;
    let outline = vec![at, at + along * 0.35 + side, at + along * 0.7 + side * 0.7, at + along, at + along * 0.7 - side * 0.7, at + along * 0.35 - side];
    p.add(Shape::convex_polygon(outline, color, Stroke::NONE));
}

fn bean(p: &egui::Painter, foot: Pos2, days: f64) {
    let green = Color32::from_rgb(74, 122, 62);
    let rim = foot - Vec2::new(0.0, 24.0);
    if days >= UP {
        let grown = 1.0 - (-(days - UP) as f32 / 12.0).exp();
        let tall = 6.0 + 74.0 * grown;
        // Up and a little toward the lamp, and never quite straight
        let stalk = |t: f32| rim + Vec2::new(-16.0 * grown * t * t + 3.0 * grown * (t * TAU * 1.2).sin(), -tall * t);
        if grown < 0.12 {
            // Still bent double
            let bend: Vec<Pos2> = (0..=10).map(|k| rim + Vec2::new(5.0 * (k as f32 * TAU / 20.0).cos(), -8.0 * (k as f32 * TAU / 20.0).sin())).collect();
            p.add(Shape::line(bend, Stroke::new(2.2, green)));
        } else {
            p.add(Shape::line((0..=20).map(|k| stalk(k as f32 / 20.0)).collect(), Stroke::new(1.8, green)));
            let pairs = 1 + (grown * 5.0) as usize;
            for k in 1..=pairs {
                let t = k as f32 / pairs as f32;
                // The youngest are at the top
                let size = 7.0 + 9.0 * (1.0 - t) * grown + 3.0 * grown;
                for side in [-1.0, 1.0] {
                    let droop = 0.25 - 0.55 * t;
                    leaf(p, stalk(t), Vec2::new(side, droop) * size, green.gamma_multiply(0.8 + 0.2 * t));
                }
                let flowers = days >= FLOWER && days < PODS + 4.0 && k % 2 == 0;
                if flowers {
                    p.circle_filled(stalk(t - 0.08) + Vec2::new(4.0, 1.0), 2.4, Color32::from_rgb(214, 210, 200));
                }
                if days >= PODS && k > 1 && k < pairs {
                    let from = stalk(t - 0.06);
                    let hang = if k % 2 == 0 { 5.0 } else { -5.0 };
                    p.line_segment([from, from + Vec2::new(hang, 17.0)], Stroke::new(3.0, Color32::from_rgb(120, 142, 74)));
                }
            }
        }
    }
    // The tin, with Marit's label
    let tin = Rect::from_min_max(rim - Vec2::new(14.0, 0.0), foot + Vec2::new(14.0, 0.0));
    p.rect_filled(tin, 1.0, Color32::from_rgb(84, 86, 90));
    p.add(egui::epaint::EllipseShape::filled(rim, Vec2::new(14.0, 3.0), Color32::from_rgb(40, 29, 22)));
    if days >= UP {
        p.line_segment([rim, rim - Vec2::new(0.0, 3.0)], Stroke::new(2.0, green));
    }
    let label = Rect::from_min_max(tin.min + Vec2::new(4.0, 8.0), tin.max - Vec2::new(4.0, 5.0));
    p.rect_filled(label, 0.0, Color32::from_rgb(132, 124, 106));
    for y in [3.5, 7.0] {
        p.hline(label.left() + 3.0..=label.right() - y, label.top() + y, Stroke::new(0.8, Color32::from_rgb(60, 54, 48)));
    }
}
