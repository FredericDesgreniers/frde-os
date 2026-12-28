//! Filling in thousands of shapes at once, as a map needs. Where `draw::cover` looks
//! at every pixel, this only walks along the edges, and adds up what is to their right.
//! All in whole numbers: the kernel has no others, and a city took seconds with those.
use crate::canvas::mix;
use alloc::{vec, vec::Vec};

/// Points and widths are in so many parts of a pixel.
pub(crate) const FINE: i64 = 256;
/// Across, an edge is followed in these parts of a pixel.
const FINER: i64 = 1 << 16;
/// A pixel that is covered whole.
const WHOLE: i64 = 1 << 14;

/// Everything of one colour in an area of this size.
pub(crate) struct Ink {
    w: usize,
    h: usize,
    /// How much more of each pixel is covered than of the one to its left.
    change: Vec<i32>,
    /// From where to where that isn't zero, in each row.
    used: Vec<(usize, usize)>,
    /// How much more work this may take. Afterwards no edge is added.
    pub work: u32,
}

/// In pixels that edges pass through, and one for each edge and each point. A tile can have a million edges
/// that all go from one side to the other, and drawing those would stop everything else.
/// The centre of Tokyo takes less than one million.
pub(crate) const MOST_WORK: u32 = 8_000_000;

/// What looking at a point of a line counts for.
const LOOK: u32 = 1;

type Point = (i64, i64);

impl Ink {
    pub fn new(w: usize, h: usize, work: u32) -> Ink {
        Ink { w, h, change: vec![0; (w + 2) * h], used: vec![(usize::MAX, 0); h], work }
    }

    /// A closed outline. What goes around a hole has to turn the other way.
    pub fn outline(&mut self, points: impl Iterator<Item = Point>) {
        let mut points = points;
        let Some(first) = points.next() else { return };
        let mut before = first;
        for p in points {
            if self.spent(1) {
                return;
            }
            self.edge(before, p);
            before = p;
        }
        self.edge(before, first);
    }

    /// A line of this width. It has round corners where they can be seen.
    pub fn line(&mut self, points: impl Iterator<Item = Point>, width: i64, dash: Option<(i64, i64)>) {
        let half = width / 2;
        let round = width > FINE * 26 / 10;
        let (w, h) = (self.w as i64 * FINE, self.h as i64 * FINE);
        let near = |p: Point| (-half..=w + half).contains(&p.0) && (-half..=h + half).contains(&p.1);
        let mut before: Option<Point> = None;
        // Which way it went, where 4096 is all the way.
        let mut way: Option<Point> = None;
        // How far along the line is, for the dashes.
        let mut far = 0;
        for p in points {
            let Some(from) = before.replace(p) else { continue };
            // This takes time too, also if nothing of it shows.
            if self.spent(LOOK) {
                return;
            }
            // A part that is far outside on one side has nothing to show.
            let (low, high) = (from.0.min(p.0), from.0.max(p.0));
            let (top, foot) = (from.1.min(p.1), from.1.max(p.1));
            let out = low > w + half || foot < -half || top > h + half;
            if out && dash.is_none() {
                way = None;
                continue;
            }
            let (dx, dy) = (p.0 - from.0, p.1 - from.1);
            let long = ((dx * dx + dy * dy) as u64).isqrt() as i64;
            if long == 0 {
                continue;
            }
            let to = (dx * 4096 / long, dy * 4096 / long);
            // How far its two sides are from its middle.
            let side = (dy * half / long, -dx * half / long);
            match dash {
                None => {
                    self.band(from, p, side);
                    // Only where it turns so much that a gap would show.
                    let turns = way.is_none_or(|w| w.0 * to.0 + w.1 * to.1 < 4096 * 4096 / 1000 * 995);
                    if round && turns && near(from) {
                        self.dot(from, half);
                    }
                }
                Some((on, off)) => {
                    let each = (on + off).max(1);
                    if !out && high >= -half && long < 20_000 * FINE {
                        let mut at = -(far % each);
                        while at < long && self.work > 0 {
                            let (a, b) = (at.max(0), (at + on).min(long));
                            if b > a {
                                self.band((from.0 + dx * a / long, from.1 + dy * a / long), (from.0 + dx * b / long, from.1 + dy * b / long), side);
                            }
                            at += each;
                        }
                    }
                    far += long;
                }
            }
            way = Some(to);
        }
        if let Some(end) = before.filter(|p| round && dash.is_none() && near(*p)) {
            self.dot(end, half);
        }
    }

    /// Whether there was nothing left for this much more work.
    fn spent(&mut self, more: u32) -> bool {
        let out = self.work == 0;
        self.spend(more);
        out
    }

    pub fn spend(&mut self, more: u32) {
        self.work = self.work.saturating_sub(more);
    }

    fn band(&mut self, a: Point, b: Point, (nx, ny): Point) {
        let all = [(a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny)];
        (0..4).for_each(|i| self.edge(all[i], all[(i + 1) % 4]));
    }

    /// A circle, turning the same way as a band.
    fn dot(&mut self, at: Point, r: i64) {
        // Its points for a radius of 4096. Small ones only need every second one.
        const ROUND: [Point; 16] = [
            (0, -4096), (1567, -3784), (2896, -2896), (3784, -1567), (4096, 0), (3784, 1567), (2896, 2896), (1567, 3784),
            (0, 4096), (-1567, 3784), (-2896, 2896), (-3784, 1567), (-4096, 0), (-3784, -1567), (-2896, -2896), (-1567, -3784),
        ];
        let step = if r > 3 * FINE { 1 } else { 2 };
        self.outline(ROUND.iter().step_by(step).map(|p| (at.0 + p.0 * r / 4096, at.1 + p.1 * r / 4096)));
    }

    fn edge(&mut self, a: Point, b: Point) {
        if self.spent(1) {
            return;
        }
        let (way, a, b) = if a.1 < b.1 { (1, a, b) } else { (-1, b, a) };
        let high = self.h as i64 * FINE;
        if a.1 >= high || b.1 <= 0 || a.1 == b.1 || a.0.min(b.0) >= self.w as i64 * FINE {
            return;
        }
        // How far it goes across for each part of a pixel down, in 1/65536 of those.
        let slope = ((b.0 - a.0) << 16) / (b.1 - a.1);
        let (mut y, end) = (a.1.max(0), b.1.min(high));
        let mut x = (a.0 << 16) + (y - a.1) * slope;
        let mut row = (y / FINE) as usize;
        self.work = self.work.saturating_sub(((end - y) / FINE) as u32);
        while y < end {
            let down = ((row as i64 + 1) * FINE).min(end);
            let next = x + (down - y) * slope;
            self.piece(row, x >> 8, next >> 8, (down - y) * way * (WHOLE / FINE));
            (x, y, row) = (next, down, row + 1);
        }
    }

    /// The part of an edge that is in one row. `much` is how much of the row's height it passes.
    fn piece(&mut self, row: usize, a: i64, b: i64, mut much: i64) {
        let wide = self.w as i64 * FINER;
        let (mut low, mut high) = if a < b { (a, b) } else { (b, a) };
        if low >= wide {
            return;
        }
        let start = row * (self.w + 2);
        let used = &mut self.used[row];
        // More than a tile can have of these on top of each other may only look wrong.
        let add = |cell: &mut i32, n: i64| *cell = cell.wrapping_add(n as i32);
        if low < 0 {
            // All that is to its left covers whole pixels here.
            let part = if high <= 0 { much } else { much * -low / (high - low) };
            add(&mut self.change[start], part);
            *used = (0, used.1.max(1));
            much -= part;
            low = 0;
            if high <= 0 {
                return;
            }
        }
        if high > wide {
            much = much * (wide - low) / (high - low);
            high = wide;
        }
        let (first, last) = ((low / FINER) as usize, (high / FINER) as usize);
        *used = (used.0.min(first), used.1.max(last + 2));
        let cells = &mut self.change[start..start + self.w + 2];
        if first == last {
            let right = much * ((low + high) / 2 - first as i64 * FINER) / FINER;
            add(&mut cells[first], much - right);
            add(&mut cells[first + 1], right);
            return;
        }
        self.work = self.work.saturating_sub((last - first) as u32);
        // How much is covered grows with every pixel that it goes through. Together it has to be
        // exactly all, or there would be a trace of it up to the end of the row.
        let each = (much << 16) / (high - low);
        let (mut before, mut done) = (0, 0);
        for (i, cell) in cells.iter_mut().enumerate().take(last + 1).skip(first) {
            let left = i as i64 * FINER;
            let (from, to) = (low.max(left), high.min(left + FINER));
            let so_far = if to == high { much } else { ((to - low) * each) >> 16 };
            let own = so_far - done;
            // What passes here covers all of the pixels after this one, and this one from there on.
            let covered = own * (left + FINER - (from + to) / 2) / FINER;
            add(cell, before + covered);
            (before, done) = (own - covered, so_far);
            if to == high {
                add(&mut cells[i + 1], before);
                return;
            }
        }
    }

    /// Colour in what is covered, `strong` of 256, and begin again.
    pub fn dry(&mut self, color: u32, strong: u32, pixels: &mut [u32], stride: usize) {
        let part = |sum: i32| ((sum.unsigned_abs().min(WHOLE as u32) * strong + WHOLE as u32 / 2) >> 14).min(256);
        for (y, used) in self.used.iter_mut().enumerate() {
            let (from, to) = core::mem::replace(used, (usize::MAX, 0));
            if from >= to {
                continue;
            }
            let cells = &mut self.change[y * (self.w + 2)..][..self.w + 2];
            let row = &mut pixels[y * stride..][..self.w];
            let mut sum = 0i32;
            for (x, cell) in cells.iter_mut().enumerate().take(to).skip(from) {
                sum = sum.wrapping_add(core::mem::take(cell));
                if let Some(p) = row.get_mut(x) {
                    let part = part(sum);
                    if part == 256 {
                        *p = color;
                    } else if part > 0 {
                        *p = mix(*p, color, part);
                    }
                }
            }
            // The other side of it is outside, or it would have ended.
            let part = part(sum);
            if part > 1 && to < self.w {
                row[to..].iter_mut().for_each(|p| *p = if part == 256 { color } else { mix(*p, color, part) });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fine(p: (f64, f64)) -> Point {
        ((p.0 * FINE as f64) as i64, (p.1 * FINE as f64) as i64)
    }

    fn filled(w: usize, h: usize, f: impl Fn(&mut Ink)) -> Vec<u32> {
        let (mut ink, mut out) = (Ink::new(w, h, MOST_WORK), vec![0; w * h]);
        f(&mut ink);
        ink.dry(0xffffff, 256, &mut out, w);
        // It begins again with nothing.
        let mut again = vec![0; w * h];
        ink.dry(0xffffff, 256, &mut again, w);
        assert!(again.iter().all(|p| *p == 0));
        out.into_iter().map(|p| p & 255).collect()
    }

    #[test]
    fn it_covers_what_is_inside() {
        let square = |x: f64, y: f64, s: f64| [(x, y), (x + s, y), (x + s, y + s), (x, y + s)].map(fine);
        let one = filled(6, 6, |ink| ink.outline(square(1.0, 1.0, 3.5).into_iter()));
        assert_eq!(&one[6..12], [0, 255, 255, 255, 127, 0]);
        assert_eq!(one[4 * 6 + 2], 127);
        // A hole, and one that is larger than the picture on every side.
        let holed = filled(6, 6, |ink| {
            ink.outline(square(-100.0, -100.0, 300.0).into_iter());
            ink.outline(square(2.0, 2.0, 2.0).into_iter().rev());
        });
        assert_eq!(&holed[12..18], [255, 255, 0, 0, 255, 255]);
        assert!(holed[..6].iter().all(|p| *p == 255));
    }

    /// A map is drawn in strips, and nobody may see where they meet.
    #[test]
    fn a_part_looks_like_that_part_of_the_whole() {
        let points = [(-30.0, 3.0), (17.3, 9.8), (9.1, 25.0), (44.0, 31.5), (60.0, -8.0)].map(fine);
        let draw = |ink: &mut Ink, x: i64, y: i64| {
            let moved = || points.iter().map(move |p| (p.0 - x * FINE, p.1 - y * FINE));
            ink.line(moved(), FINE * 43 / 10, None);
            ink.outline(moved().map(|p| (p.0 + 3 * FINE, p.1)));
        };
        let whole = filled(40, 30, |ink| draw(ink, 0, 0));
        for (x, y, w, h) in [(0, 0, 13, 30), (13, 0, 27, 30), (7, 11, 5, 9), (39, 0, 1, 30), (0, 29, 40, 1)] {
            let part = filled(w, h, |ink| draw(ink, x as i64, y as i64));
            for (i, p) in part.iter().enumerate() {
                let same = whole[(y + i / w) * 40 + x + i % w];
                assert!(p.abs_diff(same) <= 1, "{p} and {same} at {}, {} of {x}, {y}", i % w, i / w);
            }
        }
    }

    /// All that a tile holds could go from one side to the other. What comes after too much of that is left out.
    #[test]
    fn it_only_does_so_much() {
        let high = [(1.0, 0.0), (1.0, 500.0)].map(fine);
        let mut ink = Ink::new(500, 500, MOST_WORK);
        (0..MOST_WORK / 500).for_each(|i| ink.edge(high[i as usize % 2], high[1 - i as usize % 2]));
        assert_eq!(ink.work, 0);
        let before = ink.change.clone();
        ink.outline([(10.0, 10.0), (90.0, 10.0), (90.0, 90.0)].map(fine).into_iter());
        ink.line([(10.0, 200.0), (400.0, 200.0)].map(fine).into_iter(), 4 * FINE, Some((0, 1)));
        assert!(ink.change == before);
        // Wide counts as much as high.
        let mut ink = Ink::new(500, 500, MOST_WORK);
        (0..MOST_WORK / 500 + 1).for_each(|_| ink.edge(fine((0.0, 1.2)), fine((499.5, 1.8))));
        assert_eq!(ink.work, 0);
    }

    #[test]
    fn dashes_have_gaps() {
        let line = filled(40, 3, |ink| ink.line([(0.0, 1.5), (40.0, 1.5)].map(fine).into_iter(), FINE, Some((4 * FINE, 6 * FINE))));
        assert_eq!(line[40..80].iter().filter(|p| **p == 255).count(), 16);
    }
}
