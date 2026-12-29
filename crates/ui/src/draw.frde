//! Drawing any outline: what a path, an arc or an icon looks like in pixels.
use crate::{canvas::mix, Canvas, Fonts, Rect};
use alloc::{vec, vec::Vec};

/// Points are in 1/64 of a pixel, so that small shapes stay smooth.
pub(crate) const UNIT: i32 = 64;
type Points = Vec<(i32, i32)>;

/// Lucide's outlines on a grid of 192, one icon a line: its name, then its lines.
const ICONS: &str = include_str!("icons.txt");
const GRID: i32 = 192;
/// The pictures of an icon that turns. Each is drawn once and kept.
pub const TURNS: i32 = 24;

pub fn icon_names() -> impl Iterator<Item = &'static str> {
    ICONS.lines().filter_map(|l| l.split(':').next())
}

/// The coverage of an icon this large, as a square, turned around its middle by this many degrees.
pub(crate) fn icon(name: &str, size: i32, degrees: i32) -> Vec<u8> {
    let ((sin, cos), middle) = (turn(degrees), size * UNIT / 2);
    let turned = |(x, y): (i32, i32)| {
        let (x, y) = ((x - middle) as i64, (y - middle) as i64);
        (middle + ((x * cos - y * sin) / 4096) as i32, middle + ((x * sin + y * cos) / 4096) as i32)
    };
    let line = ICONS.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':')).unwrap_or("");
    let at = |n: &str| n.parse::<i32>().unwrap_or(0) * size * UNIT / GRID;
    let mut out = vec![];
    for part in line.split('|') {
        let points: Points = part.split(' ').filter_map(|p| p.split_once(',')).map(|(x, y)| (at(x), at(y))).map(|p| if degrees == 0 { p } else { turned(p) }).collect();
        // Lines are 2 of 24 wide. A large icon looks better with thinner ones.
        let width = if size > 24 { size * UNIT / 15 } else { size * UNIT / 12 };
        stroke(&points, width.max(UNIT * 5 / 4), &mut out);
    }
    cover(&out, Rect::new(0, 0, size, size))
}

/// Sine and cosine of degrees, times 4096.
pub(crate) fn turn(degrees: i32) -> (i64, i64) {
    let sine = |d: i32| {
        let d = d.rem_euclid(360);
        let (d, sign) = if d >= 180 { (d - 180, -1) } else { (d, 1) };
        // Bhaskara's, which is off by less than 0.2%.
        let p = (d * (180 - d)) as i64;
        sign * 4096 * 4 * p / (40500 - p)
    };
    (sine(degrees), sine(degrees + 90))
}

/// Points on a circle, clockwise from the top.
pub(crate) fn arc(center: (i32, i32), radius: i32, from: i32, to: i32) -> Points {
    let from = from.clamp(-3600, 3600);
    let sweep = to.clamp(-3600, 3600).saturating_sub(from).clamp(-360, 360);
    // Finer steps for larger circles.
    let steps = (sweep.abs() / if radius > 60 * UNIT { 2 } else { 6 }).max(1);
    let point = |i: i32| {
        let (sin, cos) = turn(from + sweep * i / steps);
        (center.0 + (radius as i64 * sin / 4096) as i32, center.1 - (radius as i64 * cos / 4096) as i32)
    };
    (0..=steps).map(point).collect()
}

/// How many points a curve has for each one it goes through.
pub(crate) const CURVE: i64 = 8;

/// A curve through these points. One that ends where it starts has no corner there.
pub(crate) fn curve(points: &[(i32, i32)]) -> Points {
    const STEPS: i64 = CURVE;
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let closed = points[0] == points[n - 1];
    let before = |i: usize| if i > 0 { points[i - 1] } else if closed { points[n - 2] } else { points[0] };
    let after = |i: usize| if i + 1 < n { points[i + 1] } else if closed { points[1] } else { points[n - 1] };
    // Catmull and Rom's.
    let at = |a: i32, b: i32, c: i32, d: i32, t: i64| {
        let (a, b, c, d) = (a as i64, b as i64, c as i64, d as i64);
        let (s, s2, s3) = (STEPS, STEPS * STEPS, STEPS * STEPS * STEPS);
        ((2 * b * s3 + (c - a) * t * s2 + (2 * a - 5 * b + 4 * c - d) * t * t * s + (3 * b - a - 3 * c + d) * t * t * t) / (2 * s3)) as i32
    };
    let mut out = vec![points[0]];
    for i in 0..n - 1 {
        let (p0, p1, p2, p3) = (before(i), points[i], points[i + 1], after(i + 1));
        for t in 1..=STEPS {
            let y = at(p0.1, p1.1, p2.1, p3.1, t);
            // A chart never shows more or less than its numbers.
            let y = if closed { y } else { y.clamp(p1.1.min(p2.1), p1.1.max(p2.1)) };
            out.push((at(p0.0, p1.0, p2.0, p3.0, t), y));
        }
    }
    out
}

/// The outlines of a line along these points, with round ends and corners.
pub(crate) fn stroke(points: &[(i32, i32)], width: i32, out: &mut Vec<Points>) {
    let half = (width / 2).max(1);
    for p in points {
        let steps = if half > 4 * UNIT { 10 } else { 30 };
        out.push((0..360 / steps).map(|i| turn(i * steps)).map(|(s, c)| (p.0 + (half as i64 * s / 4096) as i32, p.1 - (half as i64 * c / 4096) as i32)).collect());
    }
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (dx, dy) = ((b.0 - a.0) as i64, (b.1 - a.1) as i64);
        let long = ((dx * dx + dy * dy) as u64).isqrt() as i64;
        if long > 0 {
            let (nx, ny) = ((dy * half as i64 / long) as i32, (-dx * half as i64 / long) as i32);
            // Turning the same way as the circles, so that they never cancel out.
            out.push(vec![(a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny)]);
        }
    }
}

/// How much of each pixel in `area` these outlines cover, together.
pub(crate) fn cover(outlines: &[Points], area: Rect) -> Vec<u8> {
    const ROWS: i32 = 8;
    let mut out = vec![0u8; (area.w.max(0) * area.h.max(0)) as usize];
    let mut edges = vec![];
    for o in outlines {
        for i in 0..o.len() {
            let (a, b) = (o[i], o[(i + 1) % o.len()]);
            if a.1 != b.1 {
                edges.push(if a.1 < b.1 { (a, b, 1) } else { (b, a, -1) });
            }
        }
    }
    edges.sort_unstable_by_key(|e| e.0 .1);
    let (mut next, mut near, mut crossings, mut sums) = (0, vec![], vec![], vec![0i32; area.w.max(0) as usize]);
    for y in area.y..area.y + area.h {
        let (top, bottom) = (y * UNIT, (y + 1) * UNIT);
        while next < edges.len() && edges[next].0 .1 < bottom {
            near.push(edges[next]);
            next += 1;
        }
        near.retain(|e| e.1 .1 > top);
        if near.is_empty() {
            continue;
        }
        sums.fill(0);
        for i in 0..ROWS {
            let at = top + (2 * i + 1) * UNIT / (2 * ROWS);
            crossings.clear();
            for (a, b, way) in near.iter().filter(|(a, b, _)| a.1 <= at && at < b.1) {
                let x = a.0 as i64 + (b.0 - a.0) as i64 * (at - a.1) as i64 / (b.1 - a.1) as i64;
                crossings.push((x as i32 - area.x * UNIT, *way));
            }
            crossings.sort_unstable();
            let (mut inside, mut from) = (0, 0);
            for (x, way) in &crossings {
                if inside == 0 {
                    from = *x;
                }
                inside += way;
                if inside == 0 {
                    let (a, b) = (from.clamp(0, area.w * UNIT), (*x).clamp(0, area.w * UNIT));
                    let (first, last) = (a / UNIT, b / UNIT);
                    if first == last {
                        if let Some(s) = sums.get_mut(first as usize) { *s += b - a }
                        continue;
                    }
                    sums[first as usize] += (first + 1) * UNIT - a;
                    sums[first as usize + 1..last as usize].iter_mut().for_each(|s| *s += UNIT);
                    if let Some(s) = sums.get_mut(last as usize) { *s += b - last * UNIT }
                }
            }
        }
        let row = &mut out[((y - area.y) * area.w) as usize..][..area.w as usize];
        for (o, s) in row.iter_mut().zip(&sums) {
            *o = (s * 255 / (UNIT * ROWS)).min(255) as u8;
        }
    }
    out
}

impl Canvas<'_> {
    /// One of our icons, as large as this square.
    pub fn icon(&mut self, fonts: &mut Fonts, name: &'static str, r: Rect, color: u32) {
        let r = r.times(self.scale());
        self.stamp(fonts.icon(name, r.w, 0), r, color);
    }

    /// The same, this far around: in parts of `TURNS`.
    pub(crate) fn spun(&mut self, fonts: &mut Fonts, name: &'static str, r: Rect, turn: i32, color: u32) {
        let r = r.times(self.scale());
        self.stamp(fonts.icon(name, r.w, turn.rem_euclid(TURNS) * 360 / TURNS), r, color);
    }

    /// Fill in these outlines, moved by `by` pixels. `reach` is where they are before that.
    pub(crate) fn outlines(&mut self, outlines: &[Points], reach: Rect, by: (i32, i32), color: u32) {
        let n = self.scale();
        let (reach, by) = (reach.times(n), (by.0 * n, by.1 * n));
        let larger: Vec<Points>;
        let outlines = if n == 1 { outlines } else {
            larger = outlines.iter().map(|o| o.iter().map(|p| (p.0 * n, p.1 * n)).collect()).collect();
            &larger
        };
        let clip = Rect { x: self.clip.x - by.0, y: self.clip.y - by.1, ..self.clip };
        let area = reach.intersect(&clip);
        if !area.is_empty() {
            self.stamp(&cover(outlines, area), Rect { x: area.x + by.0, y: area.y + by.1, ..area }, color);
        }
    }

    /// Colour in what `coverage` says, one byte for each pixel of `r`, which is in pixels.
    pub(crate) fn stamp(&mut self, coverage: &[u8], r: Rect, color: u32) {
        let solid = 256 - (color >> 24);
        let seen = r.intersect(&self.clip);
        if seen.is_empty() {
            return;
        }
        for y in seen.y..seen.y + seen.h {
            let from = ((y - r.y) * r.w + seen.x - r.x) as usize;
            for (p, a) in self.row(seen.x, y, seen.w).iter_mut().zip(&coverage[from..]) {
                if *a != 0 {
                    *p = mix(*p, color, ((*a as u32 + (*a as u32 >> 7)) * solid) >> 8);
                }
            }
        }
    }

    /// A rounded box whose colour goes from one to another, top to bottom.
    pub(crate) fn shade(&mut self, r: Rect, radius: i32, from: u32, to: u32) {
        let (all, old) = (r.times(self.scale()), self.clip);
        let row = Rect { h: 1, ..all };
        for y in all.y.max(old.y)..(all.y + all.h).min(old.y + old.h) {
            let part = ((y - all.y) as i64 * 256 / all.h.max(1) as i64) as u32;
            let clear = ((from >> 24) * (256 - part) + (to >> 24) * part) >> 8;
            let color = mix(from, to, part) & 0xffffff | clear << 24;
            self.clip = old.intersect(&Rect { y, ..row });
            self.rounded(r, radius, color);
        }
        self.clip = old;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outlines_cover_what_they_should() {
        let square = vec![(UNIT, UNIT), (3 * UNIT, UNIT), (3 * UNIT, 3 * UNIT + UNIT / 2), (UNIT, 3 * UNIT + UNIT / 2)];
        let got = cover(&[square.clone(), square], Rect::new(0, 0, 4, 4));
        assert_eq!(got, [0, 0, 0, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 127, 127, 0]);
        let r = 50 * UNIT;
        let circle = cover(&[arc((r, r), r, 0, 360)], Rect::new(0, 0, 100, 100));
        let area = circle.iter().map(|c| *c as f64 / 255.0).sum::<f64>();
        assert!((area - 7854.0).abs() < 40.0, "{area}");
        for name in icon_names() {
            for size in [12, 16, 24, 48] {
                let ink = icon(name, size, 0).iter().map(|c| *c as i32).sum::<i32>() / 255;
                assert!(ink > size * size / 40 && ink < size * size * 6 / 10, "{name} at {size}: {ink}");
            }
        }
    }
}
