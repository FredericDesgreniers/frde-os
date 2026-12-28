//! Filling in thousands of shapes at once, as a map needs. Where `draw::cover` looks
//! at every pixel, this only walks along the edges, and adds up what is to their right.
use crate::canvas::mix;
use alloc::{vec, vec::Vec};

/// Everything of one colour in an area of this size.
pub(crate) struct Ink {
    w: usize,
    h: usize,
    /// How much more of each pixel is covered than of the one to its left.
    change: Vec<f32>,
    /// From where to where that isn't zero, in each row.
    used: Vec<(usize, usize)>,
    /// How much more work this may take. Afterwards no edge is added.
    work: u32,
}

/// In pixels that edges pass through, and one for each edge. A tile can have a million edges
/// that all go from one side to the other, and drawing those would stop everything else.
/// The centre of Tokyo takes less than one million.
const MOST_WORK: u32 = 8_000_000;

type Point = (f64, f64);

impl Ink {
    pub fn new(w: usize, h: usize) -> Ink {
        Ink { w, h, change: vec![0.0; (w + 2) * h], used: vec![(usize::MAX, 0); h], work: MOST_WORK }
    }

    /// A closed outline. What goes around a hole has to turn the other way.
    pub fn outline(&mut self, points: impl Iterator<Item = Point>) {
        let mut points = points;
        let Some(first) = points.next() else { return };
        let mut before = first;
        for p in points {
            self.edge(before, p);
            before = p;
        }
        self.edge(before, first);
    }

    /// A line of this width. It has round corners where they can be seen.
    pub fn line(&mut self, points: impl Iterator<Item = Point>, width: f64, dash: Option<(f64, f64)>) {
        let half = width / 2.0;
        let round = width > 2.6;
        let (w, h) = (self.w as f64 + half, self.h as f64 + half);
        let near = |p: Point| (-half..=w).contains(&p.0) && (-half..=h).contains(&p.1);
        let mut before: Option<Point> = None;
        let mut way: Option<Point> = None;
        // How far along the line is, for the dashes.
        let mut far = 0.0;
        for p in points {
            let Some(from) = before.replace(p) else { continue };
            let (dx, dy) = (p.0 - from.0, p.1 - from.1);
            let long = fos_map::long(dx, dy);
            if long < 1e-6 {
                continue;
            }
            let to = (dx / long, dy / long);
            match dash {
                None => {
                    self.band(from, p, to, half);
                    // Only where it turns so much that a gap would show.
                    let turns = way.is_none_or(|w| w.0 * to.0 + w.1 * to.1 < 0.995);
                    if round && turns && near(from) {
                        self.dot(from, half);
                    }
                }
                Some((on, off)) => {
                    // What is far outside is long, and has nothing to show.
                    let (low, high) = (from.0.min(p.0), from.0.max(p.0));
                    let (top, foot) = (from.1.min(p.1), from.1.max(p.1));
                    if high >= 0.0 && low <= self.w as f64 && foot >= 0.0 && top <= self.h as f64 && long < 20_000.0 {
                        let mut at = -(far % (on + off));
                        while at < long && self.work > 0 {
                            let (a, b) = (at.max(0.0), (at + on).min(long));
                            if b > a {
                                self.band((from.0 + to.0 * a, from.1 + to.1 * a), (from.0 + to.0 * b, from.1 + to.1 * b), to, half);
                            }
                            at += on + off;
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

    fn band(&mut self, a: Point, b: Point, way: Point, half: f64) {
        let (nx, ny) = (way.1 * half, -way.0 * half);
        let all = [(a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny)];
        (0..4).for_each(|i| self.edge(all[i], all[(i + 1) % 4]));
    }

    /// A circle, turning the same way as a band.
    fn dot(&mut self, at: Point, r: f64) {
        const D: f64 = core::f64::consts::FRAC_1_SQRT_2;
        const EIGHT: [Point; 8] = [(0.0, -1.0), (D, -D), (1.0, 0.0), (D, D), (0.0, 1.0), (-D, D), (-1.0, 0.0), (-D, -D)];
        const BETWEEN: [Point; 8] = [(0.3827, -0.9239), (0.9239, -0.3827), (0.9239, 0.3827), (0.3827, 0.9239), (-0.3827, 0.9239), (-0.9239, 0.3827), (-0.9239, -0.3827), (-0.3827, -0.9239)];
        let place = |p: Point| (at.0 + p.0 * r, at.1 + p.1 * r);
        for i in 0..8 {
            let (a, b) = (place(EIGHT[i]), place(EIGHT[(i + 1) % 8]));
            if r > 3.0 {
                self.edge(a, place(BETWEEN[i]));
                self.edge(place(BETWEEN[i]), b);
            } else {
                self.edge(a, b);
            }
        }
    }

    fn edge(&mut self, a: Point, b: Point) {
        if self.work == 0 {
            return;
        }
        self.work = self.work.saturating_sub(1);
        let (way, a, b) = if a.1 < b.1 { (1.0, a, b) } else { (-1.0, b, a) };
        let high = self.h as f64;
        if a.1 >= high || b.1 <= 0.0 || a.1 == b.1 || a.0.min(b.0) >= self.w as f64 {
            return;
        }
        let slope = (b.0 - a.0) / (b.1 - a.1);
        let (mut y, end) = (a.1.max(0.0), b.1.min(high));
        let mut x = a.0 + (y - a.1) * slope;
        let mut row = y as usize;
        self.work = self.work.saturating_sub((end - y) as u32);
        while y < end && row < self.h {
            let down = ((row + 1) as f64).min(end);
            let next = x + (down - y) * slope;
            self.piece(row, x, next, (down - y) * way);
            (x, y, row) = (next, down, row + 1);
        }
    }

    /// The part of an edge that is in one row. `much` is how much of the row's height it passes.
    fn piece(&mut self, row: usize, a: f64, b: f64, mut much: f64) {
        let wide = self.w as f64;
        let (mut low, mut high) = if a < b { (a, b) } else { (b, a) };
        if low >= wide {
            return;
        }
        let start = row * (self.w + 2);
        let used = &mut self.used[row];
        if low < 0.0 {
            // All that is to its left covers whole pixels here.
            let part = if high <= 0.0 { 1.0 } else { -low / (high - low) };
            self.change[start] += (much * part) as f32;
            *used = (0, used.1.max(1));
            much *= 1.0 - part;
            low = 0.0;
            if high <= 0.0 {
                return;
            }
        }
        if high > wide {
            much *= (wide - low) / (high - low);
            high = wide;
        }
        let (first, last) = (low as usize, high as usize);
        *used = (used.0.min(first), used.1.max(last + 2));
        let cells = &mut self.change[start..start + self.w + 2];
        if first == last {
            let middle = (low + high) / 2.0 - first as f64;
            cells[first] += (much * (1.0 - middle)) as f32;
            cells[first + 1] += (much * middle) as f32;
            return;
        }
        self.work = self.work.saturating_sub((last - first) as u32);
        // How much is covered grows with every pixel that it goes through.
        let each = much / (high - low);
        let mut before = 0.0;
        for (i, cell) in cells.iter_mut().enumerate().take(last + 1).skip(first) {
            let (from, to) = (low.max(i as f64), high.min((i + 1) as f64));
            let own = (to - from) * each;
            // What passes here covers all of the pixels after this one, and this one from there on.
            let covered = own * ((i + 1) as f64 - (from + to) / 2.0);
            *cell += (before + covered) as f32;
            before = own - covered;
        }
        cells[last + 1] += before as f32;
    }

    /// Colour in what is covered, `strong` of 256, and begin again.
    pub fn dry(&mut self, color: u32, strong: u32, pixels: &mut [u32], stride: usize) {
        for (y, used) in self.used.iter_mut().enumerate() {
            let (from, to) = core::mem::replace(used, (usize::MAX, 0));
            if from >= to {
                continue;
            }
            let cells = &mut self.change[y * (self.w + 2)..][..self.w + 2];
            let row = &mut pixels[y * stride..][..self.w];
            let mut sum = 0.0f32;
            for (x, cell) in cells.iter_mut().enumerate().take(to).skip(from) {
                sum += core::mem::take(cell);
                if let Some(p) = row.get_mut(x) {
                    let part = (sum.abs().min(1.0) * strong as f32 + 0.5) as u32;
                    if part >= 256 {
                        *p = color;
                    } else if part > 0 {
                        *p = mix(*p, color, part);
                    }
                }
            }
            // The other side of it is outside, or it would have ended.
            let part = (sum.abs().min(1.0) * strong as f32 + 0.5) as u32;
            if part > 1 && to < self.w {
                row[to..].iter_mut().for_each(|p| *p = if part >= 256 { color } else { mix(*p, color, part) });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(w: usize, h: usize, f: impl Fn(&mut Ink)) -> Vec<u32> {
        let (mut ink, mut out) = (Ink::new(w, h), vec![0; w * h]);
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
        let square = |x: f64, y: f64, s: f64| [(x, y), (x + s, y), (x + s, y + s), (x, y + s)];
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
        let points = [(-30.0, 3.0), (17.3, 9.8), (9.1, 25.0), (44.0, 31.5), (60.0, -8.0)];
        let draw = |ink: &mut Ink, x: f64, y: f64| {
            let moved = || points.iter().map(move |p| (p.0 - x, p.1 - y));
            ink.line(moved(), 4.3, None);
            ink.outline(moved().map(|p| (p.0 + 3.0, p.1)));
        };
        let whole = filled(40, 30, |ink| draw(ink, 0.0, 0.0));
        for (x, y, w, h) in [(0, 0, 13, 30), (13, 0, 27, 30), (7, 11, 5, 9), (39, 0, 1, 30), (0, 29, 40, 1)] {
            let part = filled(w, h, |ink| draw(ink, x as f64, y as f64));
            for (i, p) in part.iter().enumerate() {
                let same = whole[(y + i / w) * 40 + x + i % w];
                assert!(p.abs_diff(same) <= 1, "{p} and {same} at {}, {} of {x}, {y}", i % w, i / w);
            }
        }
    }

    /// All that a tile holds could go from one side to the other. What comes after too much of that is left out.
    #[test]
    fn it_only_does_so_much() {
        let high = [(1.0, 0.0), (1.0, 500.0)];
        let mut ink = Ink::new(500, 500);
        (0..MOST_WORK / 500).for_each(|i| ink.edge(high[i as usize % 2], high[1 - i as usize % 2]));
        assert_eq!(ink.work, 0);
        let before = ink.change.clone();
        ink.outline([(10.0, 10.0), (90.0, 10.0), (90.0, 90.0)].into_iter());
        ink.line([(10.0, 200.0), (400.0, 200.0)].into_iter(), 4.0, Some((0.001, 0.001)));
        assert!(ink.change == before);
        // Wide counts as much as high.
        let mut ink = Ink::new(500, 500);
        (0..MOST_WORK / 500 + 1).for_each(|_| ink.edge((0.0, 1.2), (499.5, 1.8)));
        assert_eq!(ink.work, 0);
    }

    #[test]
    fn dashes_have_gaps() {
        let line = filled(40, 3, |ink| ink.line([(0.0, 1.5), (40.0, 1.5)].into_iter(), 1.0, Some((4.0, 6.0))));
        assert_eq!(line[40..80].iter().filter(|p| **p == 255).count(), 16);
    }
}
