//! The message inside the anomaly: three pictures sent as plain strings of ones and zeros.
//!
//! Each has a prime width and a prime height, so there is only one sensible way to fold it.

use serde::{Deserialize, Serialize};

pub const PAGE_COUNT: usize = 3;
/// How fast the receiver reads the message while locked on.
const BITS_PER_SEC: f32 = 45.0;

pub struct Page {
    pub title: &'static str,
    pub clue: &'static str,
    pub meaning: &'static str,
    pub width: usize,
    #[cfg(test)]
    pub height: usize,
    /// The order the bits arrive in.
    pub bits: Vec<bool>,
    /// What the player must set the start to.
    pub start: usize,
    pub inverted: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Ending {
    Answer,
    Listen,
    Share,
}

/// What the player has the decoder set to.
#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Dials {
    pub width: usize,
    pub start: usize,
    pub invert: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MessageState {
    pub received: [f32; PAGE_COUNT],
    pub dials: [Dials; PAGE_COUNT],
    pub read: [bool; PAGE_COUNT],
    pub open_page: usize,
    pub ending: Option<Ending>,
    /// The picture the player draws, `REPLY_W` by `REPLY_H`.
    pub reply: Vec<bool>,
    pub composing: bool,
    /// Play time when the reply was sent.
    pub sent_at: Option<f64>,
    pub echo_heard: bool,
    pub second: SecondLetter,
    /// The width the old tape is folded at. Whoever made it got as far as 22.
    pub tape_width: usize,
    pub tape_solved: bool,
}

/// Decoder tabs after the three pages.
pub const TAB_SENT: usize = PAGE_COUNT;
pub const TAB_REPLY: usize = PAGE_COUNT + 1;
pub const TAB_SECOND: usize = PAGE_COUNT + 2;
pub const TAB_TAPE: usize = PAGE_COUNT + 3;

/// How long after their answer the second letter begins, in seconds of play.
pub const SECOND_AFTER_SEC: f64 = 240.0;

/// What comes after the answer: two pictures sent at once, one in the gaps of the other.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SecondLetter {
    pub due_at: Option<f64>,
    pub announced: bool,
    pub received: f32,
    pub dials: Dials,
    /// 0 listens to every bit, 1 and 2 to every other one.
    pub voice: u8,
    pub seen: [bool; 2],
    pub read: bool,
}

impl Default for SecondLetter {
    fn default() -> Self {
        Self {
            due_at: None,
            announced: false,
            received: 0.0,
            dials: Dials { width: 12, start: 0, invert: false },
            voice: 0,
            seen: [false; 2],
            read: false,
        }
    }
}

impl Default for MessageState {
    fn default() -> Self {
        Self {
            received: [0.0; PAGE_COUNT],
            dials: [Dials { width: 12, start: 0, invert: false }; PAGE_COUNT],
            read: [false; PAGE_COUNT],
            open_page: 0,
            ending: None,
            reply: blank_reply(),
            composing: false,
            sent_at: None,
            echo_heard: false,
            second: SecondLetter::default(),
            tape_width: 22,
            tape_solved: false,
        }
    }
}

/// Two primes, like theirs.
pub const REPLY_W: usize = 23;
pub const REPLY_H: usize = 17;
/// How long they take to answer, in seconds of play.
pub const ECHO_AFTER_SEC: f64 = 75.0;

/// An empty page under the solid first line.
pub fn blank_reply() -> Vec<bool> {
    (0..REPLY_W * REPLY_H).map(|i| i < REPLY_W).collect()
}

const FIGURE: [&str; 5] = [".#.", "###", ".#.", "#.#", "#.#"];

fn figure() -> impl Iterator<Item = (usize, usize)> {
    FIGURE.iter().enumerate().flat_map(|(y, row)| {
        row.bytes().enumerate().filter(|(_, b)| *b == b'#').map(move |(x, _)| (x, y))
    })
}

/// What comes back: the player's picture with one more person in it, where there is most room.
/// Returns the picture and the cells they added.
pub fn echo(reply: &[bool]) -> (Vec<bool>, Vec<usize>) {
    let crowd = |cx: usize, cy: usize| {
        (0..7).flat_map(|y| (0..5).map(move |x| (x, y)))
            .filter(|(x, y)| reply[(cy + y - 1) * REPLY_W + cx + x - 1])
            .count()
    };
    let spots = (3..=REPLY_H - 6).rev().flat_map(|y| (1..=REPLY_W - 4).rev().map(move |x| (x, y)));
    let (sx, sy) = spots.min_by_key(|&(x, y)| crowd(x, y)).unwrap_or((19, 11));
    let added: Vec<usize> = figure().map(|(x, y)| (sy + y) * REPLY_W + sx + x).collect();
    let mut out = reply.to_vec();
    for &i in &added {
        out[i] = true;
    }
    (out, added)
}

struct Canvas {
    width: usize,
    height: usize,
    cells: Vec<bool>,
}

impl Canvas {
    /// Every picture opens with one solid line, so the reader can find its top.
    fn new(width: usize, height: usize) -> Self {
        let mut c = Self { width, height, cells: vec![false; width * height] };
        (0..width).for_each(|x| c.dot(x as i32, 0));
        c
    }

    fn set(&mut self, x: i32, y: i32, on: bool) {
        if x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height {
            self.cells[y as usize * self.width + x as usize] = on;
        }
    }

    fn dot(&mut self, x: i32, y: i32) {
        self.set(x, y, true);
    }

    fn art(&mut self, x: i32, y: i32, rows: &[&str]) {
        for (j, row) in rows.iter().enumerate() {
            for (i, ch) in row.chars().enumerate() {
                self.set(x + i as i32, y + j as i32, ch == '#');
            }
        }
    }

    fn line(&mut self, (x0, y0): (i32, i32), (x1, y1): (i32, i32), gap: i32) {
        let n = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
        for k in (0..=n).filter(|k| k % gap == 0) {
            self.dot(x0 + (x1 - x0) * k / n, y0 + (y1 - y0) * k / n);
        }
    }
}

/// Counting in primes: 2, 3, 5, 7, 11.
fn counting() -> Canvas {
    let mut c = Canvas::new(23, 17);
    for (row, n) in [2, 3, 5, 7, 11].into_iter().enumerate() {
        for k in 0..n {
            c.line((1 + k * 2, 2 + row as i32 * 3), (1 + k * 2, 4 + row as i32 * 3), 1);
        }
    }
    c
}

/// The player's own station, seen from above: five masts joined to the middle, one broken.
fn station() -> Canvas {
    let mut c = Canvas::new(37, 31);
    let mast = |x: f32, y: f32| ((18.0 + x / 34.0) as i32, (16.0 - y / 36.0) as i32);
    let nodes = [(420.0, 180.0), (-310.0, 390.0), (-480.0, -260.0), (290.0, -440.0)];
    let hub = mast(0.0, 0.0);
    for (i, &(x, y)) in nodes.iter().enumerate() {
        let broken = i == 1;
        c.line(hub, mast(x, y), if broken { 2 } else { 1 });
    }
    for (i, &(x, y)) in nodes.iter().enumerate() {
        let (mx, my) = mast(x, y);
        let shape: [&str; 5] = if i == 1 {
            ["#...#", ".#.#.", "..#..", ".#.#.", "#...#"]
        } else {
            [".###.", "#####", "#####", "#####", ".###."]
        };
        c.art(mx - 2, my - 2, &shape);
    }
    c.art(hub.0 - 2, hub.1 - 2, &["#####", "#...#", "#.#.#", "#...#", "#####"]);
    c
}

/// A field of noise with one round hole of silence in it, and somebody standing in the hole.
fn silence() -> Canvas {
    let mut c = Canvas::new(43, 37);
    for y in 2..37 {
        for x in 0..43 {
            let (dx, dy) = (x as f32 - 21.0, y as f32 - 19.0);
            let r = dx.hypot(dy);
            // Scattered dots that are the same every time
            if r > 15.5 && crate::theme::scatter((y * 43 + x) as u32) < 0.45 {
                c.dot(x, y);
            } else if (13.6..14.6).contains(&r) {
                c.dot(x, y);
            }
        }
    }
    c.art(
        17,
        11,
        &[
            "...###...", "...###...", "...###...", "....#....", ".#######.", "#...#...#", "#...#...#",
            "....#....", "...#.#...", "..#...#..", "..#...#..", "..#...#..", ".##...##.",
        ],
    );
    c.line((10, 25), (32, 25), 1);
    c
}

/// The pages as this game's anomaly sends them. `seed` varies where each one starts.
pub fn pages(seed: usize) -> Vec<Page> {
    let page = |title, clue, meaning, canvas: Canvas, start: usize, inverted| {
        let total = canvas.cells.len();
        // Bit `start` of the stream is the picture's first cell.
        let bits = (0..total)
            .map(|i| canvas.cells[(i + total - start) % total] != inverted)
            .collect();
        Page { title, clue, meaning, width: canvas.width, #[cfg(test)] height: canvas.height, bits, start, inverted }
    };
    vec![
        page(
            "FIRST PAGE",
            "391 bits. Two whole numbers make 391, and neither can be divided further: 17 and 23. Change the WIDTH until the bits line up.",
            "Two, three, five, seven, eleven. No star counts in primes. This is only a way of saying: someone is here, and you can read this.",
            counting(),
            0,
            false,
        ),
        page(
            "SECOND PAGE",
            "Every page opens with one solid line. This recording began partway through, so once the WIDTH is right, move the START until the solid line is at the top.",
            "A square hub. Four arms. One mast crossed out. It is your own station from above, and the broken mast is Node 2. They are showing you what they see.",
            station(),
            37 * (5 + seed % 19) + seed % 31 + 3,
            false,
        ),
        page(
            "THIRD PAGE",
            "Same rules, but something about this one is backwards. Look for the line that should be solid.",
            "Noise everywhere, and one round hole in the noise. Someone is standing in it. They did not find us by our noise. They found us by the one place we kept silent.",
            silence(),
            43 * (7 + seed % 23) + seed % 37 + 2,
            true,
        ),
    ]
}

/// What the width dial covers. Narrower folds agree with themselves whatever the picture is.
pub const WIDTHS: std::ops::RangeInclusive<usize> = 12..=60;

impl Page {
    pub fn cell(&self, dials: &Dials, x: usize, y: usize) -> Option<usize> {
        let i = y * dials.width + x;
        (i < self.bits.len()).then(|| (i + dials.start) % self.bits.len())
    }

    pub fn solved_by(&self, d: &Dials) -> bool {
        d.width == self.width && d.start % self.bits.len() == self.start && d.invert == self.inverted
    }

    /// How strongly each row resembles the one above it, from 0 (chance) to 1.
    /// The same for every width on the dial, as a share of the best one.
    pub fn agreement(&self, width: usize) -> f32 {
        let best = WIDTHS.map(|w| self.alignment(w)).fold(0.01, f32::max);
        self.alignment(width) / best
    }

    pub fn alignment(&self, width: usize) -> f32 {
        alignment(&self.bits, width)
    }
}

fn alignment(bits: &[bool], width: usize) -> f32 {
    let n = bits.len();
    let ones = bits.iter().filter(|b| **b).count() as f32 / n as f32;
    let same = (0..n).filter(|&i| bits[i] == bits[(i + width) % n]).count() as f32 / n as f32;
    let chance = ones * ones + (1.0 - ones) * (1.0 - ones);
    ((same - chance) / (1.0 - chance)).clamp(0.0, 1.0)
}

const WALKER: [&str; 7] = ["..#..", ".###.", "..#..", "#####", "..#..", ".#.#.", "#...#"];

/// The hole in the noise again, with two people standing in it.
fn together() -> Canvas {
    let mut c = Canvas::new(31, 29);
    for y in 2..29 {
        for x in 0..31 {
            let r = (x as f32 - 15.0).hypot(y as f32 - 15.0);
            // The noise comes in pairs of rows, so the right width stands out.
            if (r > 12.5 && crate::theme::scatter((y / 2 * 31 + x + 5000) as u32) < 0.4) || (10.6..11.6).contains(&r) {
                c.dot(x, y);
            }
        }
    }
    c.art(9, 12, &WALKER);
    c.art(17, 12, &WALKER);
    c
}

/// Fourteen lines from one point, each a different length: a map made of pulsars, like ours.
fn map_home() -> Canvas {
    let mut c = Canvas::new(31, 29);
    let from = (12, 15);
    for k in 0..14 {
        let angle = 0.45 + k as f32 * std::f32::consts::TAU / 14.6;
        let reach = |len: f32| (from.0 + (angle.cos() * len) as i32, from.1 + (angle.sin() * len) as i32);
        let fits = |(x, y): (i32, i32)| (1..30).contains(&x) && (4..27).contains(&y);
        let mut len = 6.0 + 7.0 * crate::theme::scatter(k + 77);
        while !fits(reach(len)) {
            len -= 1.0;
        }
        let end = reach(len);
        c.line(from, end, 1);
        // Each line ends in a short upright mark, as the ones on the plaque end in a number.
        c.line((end.0, end.1 - 1), (end.0, end.1 + 1), 1);
    }
    c.art(from.0 - 1, from.1 - 1, &["###", "###", "###"]);
    // The long one, as on the plaque: the way to the middle of the Galaxy.
    c.line(from, (29, 15), 1);
    c
}

/// The second letter as it arrives: two pictures of the same size, taking turns bit by bit.
pub struct Duet {
    pub width: usize,
    #[cfg(test)]
    pub height: usize,
    pub start: usize,
    pub stream: Vec<bool>,
}

pub const DUET_CLUE: &str = "Twice as long as a page should be, and no width makes it settle. Two voices are talking in turn, one bit each. Listen to one of them at a time. Then it's the old rules: WIDTH, and the solid line at the top.";
pub const DUET_MEANING: &str = "Two pictures, sent at once. In the first, the round hole in the noise again, and this time two people are standing in it. In the second, fourteen lines from one point, every one a different length. We sent a map like that in 1972, with our own address on it. This one must be theirs.";

pub fn duet(seed: usize) -> Duet {
    let (a, b) = (together(), map_home());
    let n = a.cells.len();
    let start = 31 * (4 + seed % 17) + seed % 23 + 5;
    let stream = (0..2 * n)
        .map(|i| {
            let from = (i / 2 + n - start) % n;
            if i % 2 == 0 { a.cells[from] } else { b.cells[from] }
        })
        .collect();
    Duet { width: a.width, #[cfg(test)] height: a.height, start, stream }
}

impl Duet {
    /// How many bits one voice has.
    pub fn each(&self) -> usize {
        self.stream.len() / 2
    }

    /// How many cells the fold shows when listening to `voice`.
    pub fn shown(&self, voice: u8) -> usize {
        if voice == 0 { self.stream.len() } else { self.each() }
    }

    /// The bit of the stream shown at cell `i` of the fold.
    pub fn cell(&self, voice: u8, start: usize, i: usize) -> usize {
        match voice {
            0 => (i + 2 * start) % self.stream.len(),
            v => 2 * ((i + start) % self.each()) + (v as usize - 1),
        }
    }

    pub fn solved_by(&self, d: &Dials, voice: u8) -> bool {
        voice != 0 && d.width == self.width && d.start % self.each() == self.start
    }

    /// As `Page::agreement`, for what `voice` hears.
    pub fn agreement(&self, voice: u8, width: usize) -> f32 {
        let heard: Vec<bool> = (0..self.shown(voice)).map(|i| self.stream[self.cell(voice, 0, i)]).collect();
        let best = WIDTHS.map(|w| alignment(&heard, w)).fold(0.01, f32::max);
        alignment(&heard, width) / best
    }
}

impl SecondLetter {
    /// Records the signal for `dt` seconds. True when that completes it.
    pub fn receive(&mut self, total: usize, dt: f32) -> bool {
        let before = self.received;
        self.received = (before + BITS_PER_SEC * dt).min(total as f32);
        before < total as f32 && self.received >= total as f32
    }

    /// Notes a voice whose dials are right. Returns the voice if that is new.
    pub fn check(&mut self, duet: &Duet) -> Option<u8> {
        if (self.received as usize) < duet.stream.len() || !duet.solved_by(&self.dials, self.voice) {
            return None;
        }
        let v = self.voice as usize - 1;
        if std::mem::replace(&mut self.seen[v], true) {
            return None;
        }
        self.read = self.seen == [true; 2];
        Some(self.voice)
    }
}

impl MessageState {
    pub fn is_received(&self, pages: &[Page], i: usize) -> bool {
        self.received[i] as usize >= pages[i].bits.len()
    }

    pub fn all_read(&self) -> bool {
        self.read.iter().all(|r| *r)
    }

    /// The bit coming in now, if any.
    pub fn incoming(&self, pages: &[Page]) -> Option<bool> {
        let i = (0..PAGE_COUNT).find(|&i| !self.is_received(pages, i))?;
        pages[i].bits.get(self.received[i] as usize).copied()
    }

    /// Records the signal for `dt` seconds. Returns a page that has just been completed.
    pub fn receive(&mut self, pages: &[Page], dt: f32) -> Option<usize> {
        let i = (0..PAGE_COUNT).find(|&i| !self.is_received(pages, i))?;
        self.received[i] = (self.received[i] + BITS_PER_SEC * dt).min(pages[i].bits.len() as f32);
        self.is_received(pages, i).then_some(i)
    }

    /// Marks the open page as read if the dials are right. True only the first time.
    pub fn check(&mut self, pages: &[Page]) -> bool {
        let i = self.open_page;
        // The SENT and REPLY tabs sit past the last page and have nothing to solve.
        if i >= PAGE_COUNT {
            return false;
        }
        let solved = !self.read[i] && self.is_received(pages, i) && pages[i].solved_by(&self.dials[i]);
        self.read[i] |= solved;
        solved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_folds_one_way_and_the_right_width_stands_out() {
        for seed in [0, 865, 1234, 2499] {
            for p in pages(seed) {
                assert_eq!(p.bits.len(), p.width * p.height);
                for n in [p.width, p.height] {
                    assert!((2..n).all(|d| n % d != 0), "{n} is not prime");
                }
                assert!(p.start < p.bits.len());
                let best = WIDTHS.max_by(|&a, &b| p.alignment(a).total_cmp(&p.alignment(b)));
                assert_eq!(best, Some(p.width), "{}", p.title);
                let d = Dials { width: p.width, start: p.start, invert: p.inverted };
                assert!(p.solved_by(&d));
                // The solid first line, once the dials are right
                assert!((0..p.width).all(|x| p.bits[p.cell(&d, x, 0).unwrap()] != d.invert), "{}", p.title);
            }
        }
    }

    #[test]
    fn the_echo_adds_one_person_and_keeps_the_picture() {
        for picture in [blank_reply(), vec![true; REPLY_W * REPLY_H]] {
            let (out, added) = echo(&picture);
            assert_eq!(added.len(), figure().count());
            assert!((0..out.len()).all(|i| out[i] == (picture[i] || added.contains(&i))));
        }
        // Somewhere empty, if there is anywhere
        let mut half = blank_reply();
        for i in REPLY_W..half.len() {
            half[i] = i % REPLY_W < 14;
        }
        assert!(echo(&half).1.iter().all(|&i| !half[i]));
    }

    #[test]
    fn pages_arrive_in_order_and_count_once() {
        let pages = pages(7);
        let mut m = MessageState::default();
        let mut done = Vec::new();
        for _ in 0..(90 * 30) {
            done.extend(m.receive(&pages, 1.0 / 30.0));
        }
        assert_eq!(done, [0, 1, 2]);
        assert!(!m.check(&pages));
        m.dials[0].width = 23;
        assert!(m.check(&pages));
        assert!(!m.check(&pages));
        assert!(m.read[0] && !m.all_read());
    }

    #[test]
    fn the_second_letter_is_two_pictures_that_only_one_setting_separates() {
        for seed in [0, 865, 1234, 2499] {
            let d = duet(seed);
            assert_eq!(d.stream.len(), 2 * d.width * d.height);
            for n in [d.width, d.height] {
                assert!((2..n).all(|k| n % k != 0), "{n} is not prime");
            }
            assert!(d.start < d.each());
            let dials = Dials { width: d.width, start: d.start, invert: false };
            assert!(!d.solved_by(&dials, 0));
            for voice in [1, 2] {
                let best = WIDTHS.max_by(|&a, &b| d.agreement(voice, a).total_cmp(&d.agreement(voice, b)));
                assert_eq!(best, Some(d.width), "voice {voice}");
                assert!(d.solved_by(&dials, voice));
                assert!((0..d.width).all(|x| d.stream[d.cell(voice, d.start, x)]), "voice {voice} has no solid line");
            }
            // Heard together, it only half settles at twice the width.
            assert!(d.agreement(0, d.width) < 0.6);

            let mut s = SecondLetter { dials, voice: 1, ..Default::default() };
            assert_eq!(s.check(&d), None, "read before it arrived");
            let mut done = 0;
            for _ in 0..(60 * 30) {
                done += usize::from(s.receive(d.stream.len(), 1.0 / 30.0));
            }
            assert_eq!(done, 1);
            assert_eq!(s.check(&d), Some(1));
            assert_eq!(s.check(&d), None);
            assert!(!s.read);
            s.voice = 2;
            assert_eq!(s.check(&d), Some(2));
            assert!(s.read);
        }
        // The two pictures are different.
        let d = duet(0);
        assert!((0..d.each()).filter(|k| d.stream[2 * k] != d.stream[2 * k + 1]).count() > 100);
    }

    #[test]
    fn the_sent_and_reply_tabs_have_nothing_to_check() {
        let pages = pages(7);
        let mut m = MessageState::default();
        for open in [PAGE_COUNT, PAGE_COUNT + 1] {
            m.open_page = open;
            assert!(!m.check(&pages));
        }
    }
}
