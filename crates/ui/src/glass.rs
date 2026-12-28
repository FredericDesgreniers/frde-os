//! What makes the screen look lit: glass that blurs what is under it, soft
//! shadows and glows, the agent's ring, and the wallpaper behind it all.
use crate::{
    canvas::{corner_coverage, mix},
    Canvas, Rect, Theme,
};
use alloc::{vec, vec::Vec};

/// Blurs are kept at a quarter of the size, since nobody can see the difference.
const CELL: i32 = 4;
/// How far from its edge glass bends the light.
const LENS: i32 = 9;
/// How far the light or shade around a panel reaches.
pub const REACH: i32 = 36;
const SHADOW_DOWN: i32 = 8;

/// A sine: a full circle is 65536, and the result runs from -256 to 256.
fn wave(angle: i32) -> i32 {
    let half = angle & 0x7fff;
    let v = (half * (0x8000 - half)) >> 20;
    if angle & 0x8000 == 0 { v } else { -v }
}

/// How far a change on the screen can show in a blurred copy, and a bit, in whole cells.
const SPREAD: i32 = 8 * CELL;

/// A blurred copy of part of the screen, all in pixels.
struct Blur {
    area: Rect,
    /// How many pixels one of its own is wide and high.
    cell: i32,
    w: i32,
    h: i32,
    px: Vec<u32>,
}

impl Blur {
    /// `area` has to be inside the picture. Two areas that start at multiples of
    /// a cell look the same where both are further than `SPREAD` from their edges.
    fn of(pixels: &[u32], stride: usize, area: Rect, scale: i32) -> Blur {
        let cell = CELL * scale;
        let (w, h) = ((area.w + cell - 1) / cell, (area.h + cell - 1) / cell);
        let mut px = Vec::with_capacity((w * h) as usize);
        let mut sums = vec![(0u32, 0u32); w as usize];
        for y in 0..h {
            sums.fill((0, 0));
            for dy in 0..cell {
                let sy = (area.y + (y * cell + dy).min(area.h - 1)) as usize;
                let row = &pixels[sy * stride + area.x as usize..][..area.w as usize];
                let (whole, rest) = row.as_chunks::<{ CELL as usize }>();
                let mut add = |i: usize, four: [u32; 4]| {
                    let sum = &mut sums[i / scale as usize];
                    sum.0 += four.iter().map(|p| p & 0xff00ff).sum::<u32>();
                    sum.1 += four.iter().map(|p| p & 0x00ff00).sum::<u32>();
                };
                whole.iter().enumerate().for_each(|(i, four)| add(i, *four));
                // The last one goes on as the picture ends.
                if let Some(last) = row.last() {
                    for i in whole.len()..(w * scale) as usize {
                        add(i, core::array::from_fn(|k| *rest.get((i - whole.len()) * CELL as usize + k).unwrap_or(last)));
                    }
                }
            }
            let all = (cell * cell) as u32;
            px.extend(sums.iter().map(|(rb, g)| (((rb >> 16) / all) << 16) | (((g >> 8) / all) << 8) | ((rb & 0xffff) / all)));
        }
        let mut blur = Blur { area, cell, w, h, px };
        if !blur.px.is_empty() {
            blur.smooth();
            blur.smooth();
        }
        blur
    }

    /// Average each pixel with two on every side, first across and then down.
    fn smooth(&mut self) {
        let w = self.w as usize;
        let mut across = Vec::with_capacity(self.px.len());
        let mut line = Vec::with_capacity(w + 4);
        for row in self.px.chunks(w) {
            line.clear();
            line.extend([row[0]; 2]);
            line.extend_from_slice(row);
            line.extend([row[w - 1]; 2]);
            across.extend(line.array_windows().map(|five| average(*five)));
        }
        for (y, out) in self.px.chunks_mut(w).enumerate() {
            let [a, b, c, d, e] = core::array::from_fn(|i| {
                let y = (y + i).saturating_sub(2).min(self.h as usize - 1);
                &across[y * w..][..w]
            });
            for (i, o) in out.iter_mut().enumerate() {
                *o = average([a[i], b[i], c[i], d[i], e[i]]);
            }
        }
    }

    /// Change every colour in it.
    fn map(mut self, f: impl Fn(u32) -> u32) -> Blur {
        self.px.iter_mut().for_each(|p| *p = f(*p));
        self
    }

    /// Fill `out` with the blurred row at `y`, starting at `x`. `line` is only room to work in.
    fn row(&self, x: i32, y: i32, out: &mut [u32], line: &mut Vec<u32>) {
        if self.px.is_empty() {
            return;
        }
        // Where the middle of a pixel falls between those of two blurred ones, in 1/256.
        let v = ((2 * (y - self.area.y) + 1) * 128 / self.cell - 128).clamp(0, (self.h - 1) * 256);
        let row = |y: i32| &self.px[(y.min(self.h - 1) * self.w) as usize..][..self.w as usize];
        line.clear();
        line.extend(row(v >> 8).iter().zip(row((v >> 8) + 1)).map(|(a, b)| mix(*a, *b, (v & 255) as u32)));
        // Across, that place goes through the same steps from each to the next.
        let x = x - self.area.x - self.cell / 2;
        let (mut from, mut step) = (x.div_euclid(self.cell), x.rem_euclid(self.cell));
        let at = |cell: i32| line[cell.clamp(0, self.w - 1) as usize];
        let mut rest = out;
        while !rest.is_empty() {
            let (now, later) = rest.split_at_mut(rest.len().min((self.cell - step) as usize));
            let (a, b) = (at(from), at(from + 1));
            now.iter_mut().zip(step..).for_each(|(o, i)| *o = mix(a, b, ((2 * i + 1) * 128 / self.cell) as u32));
            (rest, from, step) = (later, from + 1, 0);
        }
    }
}

/// Bring `far`, a copy of a whole page that is dimmer and out of focus, up to
/// date with a change in the part `r` of the page. Returns where that shows.
/// Both are pictures as large as `full`, with `scale` pixels to a unit.
pub fn unfocus(page: &[u32], (full, scale): (Rect, i32), r: Rect, far: &mut [u32], t: &Theme) -> Rect {
    // Blurred copies only agree when their cells do.
    let around = |r: Rect| {
        let down = |v: i32| (v - SPREAD).div_euclid(SPREAD) * SPREAD;
        let up = |v: i32| -down(-v);
        let (x, y) = (down(r.x), down(r.y));
        Rect::new(x, y, up(r.x + r.w) - x, up(r.y + r.h) - y).intersect(&full)
    };
    let shows = around(r);
    let width = (full.w * scale) as usize;
    let blur = Blur::of(page, width, around(shows).times(scale), scale).map(|p| mix(p, t.bg, 80));
    let mut room = Vec::new();
    let px = shows.times(scale);
    for y in px.y..px.y + px.h {
        let row = &mut far[y as usize * width + px.x as usize..][..px.w as usize];
        blur.row(px.x, y, row, &mut room);
    }
    shows
}

fn average(five: [u32; 5]) -> u32 {
    const FIFTH: u32 = 65536 / 5 + 1;
    let rb: u32 = five.iter().map(|p| p & 0xff00ff).sum();
    let g: u32 = five.iter().map(|p| p >> 8 & 0xff).sum();
    let part = |sum: u32| (sum * FIFTH) >> 16;
    part(rb & 0xffff) | part(g) << 8 | part(rb >> 16) << 16
}

/// Squared so that light falls off softly. `x` runs from 0 to `of`.
fn soft(x: i32, of: i32, strength: u32) -> u32 {
    let left = (of - x).clamp(0, of) * 256 / of.max(1);
    (((left * left) >> 8) as u32 * strength) >> 8
}

/// How strong a light around a panel is, by how far a place is from the middle of its
/// round corner, across and down. All in pixels.
pub(crate) struct Halo {
    radius: i32,
    side: i32,
    fades: Vec<u32>,
}

impl Halo {
    pub(crate) fn new(radius: i32, reach: i32, strength: u32, scale: i32) -> Halo {
        let (radius, reach) = (radius * scale, reach * scale);
        let side = radius + reach + 1;
        let at = |dx: i32, dy: i32| soft((((dx * dx + dy * dy) as u32).isqrt() as i32 - radius).max(0), reach, strength);
        Halo { radius, side, fades: (0..side).flat_map(|dy| (0..side).map(move |dx| at(dx, dy))).collect() }
    }
    fn reach(&self) -> i32 {
        self.side - self.radius - 1
    }
}

/// What is left of a light where the round corner of its panel covers some of it.
fn open(fade: u32, radius: i32, side: i32, above: i32) -> u32 {
    if side < 0 || above < 0 { fade } else { (fade * (256 - corner_coverage(radius, side, above))) >> 8 }
}

impl Canvas<'_> {
    /// Glass over whatever has been drawn so far. However bright or dark that
    /// is, text on the glass stays readable: see `Theme::limit`.
    /// `shadow` is how much of its shadow there is, of 256.
    pub fn glass(&mut self, r: Rect, radius: i32, shadow: u32, t: &Theme) {
        let n = self.scale();
        let clear = 256 - (t.glass >> 24);
        let back = Blur::of(self.pixels, self.stride, r.inset(-REACH).intersect(&self.size).times(n), n);
        let back = back.map(|p| limited(mix(vivid(p), t.glass, clear), t));
        self.around(r, radius, SHADOW_DOWN, 0x000000, if t.light { 30 } else { 120 } * shadow / 256);
        let (all, wide) = (r, radius);
        let (r, radius) = (r.times(n), radius * n);
        let radius = radius.min(r.w / 2).min(r.h / 2).max(0);
        let (mut line, mut room) = (vec![0; r.w.max(0) as usize], Vec::new());
        for y in r.y.max(self.clip.y)..(r.y + r.h).min(self.clip.y + self.clip.h) {
            let (above, below) = (y - r.y, r.y + r.h - 1 - y);
            let bend = |d: i32| (LENS * n - d).max(0).pow(2) / (5 * n);
            back.row(r.x, y - bend(above) + bend(below), &mut line, &mut room);
            // Light gathers just inside the upper edge, and a little at the lower one.
            let sheen = soft(above, 15 * n, 26) + soft(below, 9 * n, 10);
            if sheen > 0 {
                line.iter_mut().for_each(|p| *p = mix(*p, 0xffffff, sheen));
            }
            let dy = above.min(below);
            let round = if dy < radius { radius } else { 0 };
            for i in 0..round {
                let a = corner_coverage(radius, i, dy);
                self.blend(r.x + i, y, line[i as usize], a);
                self.blend(r.x + r.w - 1 - i, y, line[(r.w - 1 - i) as usize], a);
            }
            self.copy(r.x + round, y, &line[round as usize..(r.w - round) as usize]);
        }
        self.lined(all, wide, t.rim, 60);
    }

    /// Light or shade around a panel, up to `REACH` away from it.
    pub fn around(&mut self, r: Rect, radius: i32, down: i32, color: u32, strength: u32) {
        let radius = radius.min(r.w / 2).min(r.h / 2).max(0);
        self.halo(r, &Halo::new(radius, REACH, strength, self.scale()), down, color);
    }

    /// The same, for many panels with the same corners.
    pub(crate) fn halo(&mut self, r: Rect, halo: &Halo, down: i32, color: u32) {
        let n = self.scale();
        let (r, down, radius) = (r.times(n), down * n, halo.radius);
        let core = Rect { y: r.y + down, ..r }.inset(radius);
        let all = Rect { h: r.h + 2 * halo.reach() + down, ..r.inset(-halo.reach()) }.intersect(&self.clip);
        let (left, right) = (core.x, core.x + core.w);
        for y in all.y..all.y + all.h {
            let dy = (core.y - y).max(y - core.y - core.h + 1).max(0);
            let Some(fades) = halo.fades.chunks(halo.side as usize).nth(dy as usize) else { continue };
            let above = (y - r.y).min(r.y + r.h - 1 - y);
            if above < 0 {
                self.row(left, y, core.w).iter_mut().for_each(|p| *p = mix(*p, color, fades[0]));
            }
            // The panel covers what is inside of it, except beside its round corners.
            let cover = if above >= radius { radius } else { 0 };
            let from = (left - halo.side + 1).max(all.x);
            for (x, p) in (from..).zip(self.row(from, y, left - cover - from)) {
                *p = mix(*p, color, open(fades[(left - x) as usize], halo.radius, x - r.x, above));
            }
            let from = (right + cover).max(all.x);
            for (x, p) in (from..).zip(self.row(from, y, (right + halo.side - 1).min(all.x + all.w) - from)) {
                *p = mix(*p, color, open(fades[(x - right + 1) as usize], halo.radius, r.x + r.w - 1 - x, above));
            }
        }
    }

    /// An oval of light, brightest in the middle.
    pub fn glow(&mut self, r: Rect, color: u32, strength: u32) {
        let r = r.times(self.scale());
        let seen = r.intersect(&self.clip);
        // How far out, from 0 in the middle to 1024 at the rim.
        let out = |v: i32, start: i32, size: i32| {
            let d = ((v - start) * 2 + 1 - size) as i64;
            (d * d * 1024 / (size as i64 * size as i64).max(1)) as i32
        };
        let columns: Vec<i32> = (seen.x..seen.x + seen.w).map(|x| out(x, r.x, r.w)).collect();
        for y in seen.y..seen.y + seen.h {
            let down = out(y, r.y, r.h);
            for (p, across) in self.row(seen.x, y, seen.w).iter_mut().zip(&columns) {
                *p = mix(*p, color, soft(down + across, 1024, strength));
            }
        }
    }

    /// The agent's mark: an f that runs on into a ring as one line. While it
    /// opens, the f is pulled out into the ring, which turns amber and is lit
    /// from the direction `angle`. `open` goes up to 256.
    pub fn mark(&mut self, (x, y): (i32, i32), angle: i32, open: i32, t: &Theme) {
        // In sixteenths of a pixel, like F.
        const RADIUS: i32 = 136;
        const HALF: i32 = 15;
        let color = mix(t.text, t.fills[0], open as u32);
        let light = (wave(angle + 0x4000), wave(angle));
        let letter = letter(open);
        let n = self.scale();
        let (x, y) = (x * n, y * n);
        for py in -11 * n..11 * n {
            for px in -11 * n..11 * n {
                let (dx, dy) = ((px * 16 + 8) / n, (py * 16 + 8) / n);
                let d = length(dx, dy);
                let near = letter.iter().map(|(a, b)| from_line((dx, dy), *a, *b)).fold((d - RADIUS).abs(), i32::min);
                let covered = ((HALF - near) * 16 * n + 128).clamp(0, 256);
                if covered > 0 {
                    let facing = ((dx * light.0 + dy * light.1) / d).clamp(-256, 256);
                    let lit = 40 + (facing + 256) * 216 / 512;
                    let lit = 256 - (256 - lit) * open / 256;
                    self.blend(x + px, y + py, color, ((covered * lit) >> 8) as u32);
                }
            }
        }
    }
}

type Spot = (i32, i32);

impl Canvas<'_> {
    /// A sun that turns into a moon: its rays draw in while it grows, and then a shadow comes
    /// over it. `night` goes up to 256.
    pub fn sky(&mut self, (x, y): (i32, i32), night: i32, color: u32) {
        // In sixteenths of a pixel. At both ends it looks like our icons.
        const HALF: i32 = 13;
        const BITE: i32 = 85;
        let part = |from: i32, to: i32, of: i32| from + (to - from) * of / 256;
        let radius = part(53, 118, night);
        // Where the shadow is, up and to the right.
        let off = part(180, 60, night);
        let shade = (off, -off);
        // The two places where its edge cuts that of the moon, if it's there yet.
        let far = length(off, off);
        let along = (far * far + radius * radius - BITE * BITE) / (2 * far);
        let aside = radius * radius - along * along;
        let tips = (aside > 0).then(|| {
            let (a, b) = (along * 181 / 256, (aside as u32).isqrt() as i32 * 181 / 256);
            [(a + b, b - a), (a - b, -a - b)]
        });
        // They are gone before it has grown to where they were.
        let left = (256 - 2 * night).max(0);
        let rays: Vec<(Spot, Spot)> = (0..if left > 0 { 8 } else { 0 }).map(|i| {
            let angle = i * 0x2000 + night * 64;
            let at = |r: i32| (wave(angle + 0x4000) * r / 256, wave(angle) * r / 256);
            (at(107), at(part(107, 133, left)))
        }).collect();
        let n = self.scale();
        let (x, y) = (x * n, y * n);
        for py in -11 * n..11 * n {
            for px in -11 * n..11 * n {
                let p = ((px * 16 + 8) / n, (py * 16 + 8) / n);
                // Each edge counts only where the other one leaves it, and between them there are the tips.
                let on = |(x, y): Spot, from: Spot, r: i32| {
                    let far = length(x - from.0, y - from.1).max(1);
                    (from.0 + (x - from.0) * r / far, from.1 + (y - from.1) * r / far, (far - r).abs())
                };
                let (rim, edge) = (on(p, (0, 0), radius), on(p, shade, BITE));
                let rim = (length(rim.0 - shade.0, rim.1 - shade.1) >= BITE).then_some(rim.2);
                let edge = (length(edge.0, edge.1) <= radius).then_some(edge.2);
                let tips = tips.iter().flatten().map(|t| length(p.0 - t.0, p.1 - t.1));
                let near = tips.chain(rim).chain(edge).min().unwrap_or(1 << 12);
                let covered = |near: i32, half: i32| ((half - near) * 16 * n + 128).clamp(0, 256);
                let ray = rays.iter().map(|(a, b)| from_line(p, *a, *b)).min().map_or(0, |near| covered(near, HALF * left / 256));
                self.blend(x + px, y + py, color, covered(near, HALF).max(ray) as u32);
            }
        }
    }
}

/// The f of the mark, from its foot to where it meets the ring.
const F: [Spot; 10] = [(-32, 80), (-32, -16), (-28, -46), (-16, -71), (1, -89), (23, -101), (47, -105), (72, -102), (96, -89), (118, -68)];

/// The lines that are left of the f when the mark is this far open.
fn letter(open: i32) -> Vec<(Spot, Spot)> {
    let part = |a: i32, b: i32, done: i32, all: i32| a + (b - a) * done / all.max(1);
    let lines = || F.iter().zip(&F[1..]).map(|(a, b)| (*a, *b, length(b.0 - a.0, b.1 - a.1)));
    let mut gone = lines().map(|l| l.2).sum::<i32>() * open / 256;
    let mut left = Vec::new();
    for (a, b, long) in lines() {
        if gone < long {
            left.push(((part(a.0, b.0, gone, long), part(a.1, b.1, gone, long)), b));
        }
        gone = (gone - long).max(0);
    }
    if open < 256 {
        // The bar draws back into the stem.
        left.push(((part(-74, F[0].0, open, 256), 0), (part(20, F[0].0, open, 256), 0)));
    }
    left
}

fn length(x: i32, y: i32) -> i32 {
    ((x * x + y * y) as u32).isqrt() as i32
}

/// How far `p` is from the line between `a` and `b`.
fn from_line(p: Spot, a: Spot, b: Spot) -> i32 {
    let (to, off) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
    let along = ((to.0 * off.0 + to.1 * off.1) * 256 / (to.0 * to.0 + to.1 * to.1).max(1)).clamp(0, 256);
    length(off.0 - to.0 * along / 256, off.1 - to.1 * along / 256)
}

/// More of its own colour, as what is behind frosted glass has.
fn vivid(p: u32) -> u32 {
    let part = |by: u32| (p >> by & 255) as i32;
    let grey = (part(16) * 3 + part(8) * 6 + part(0)) / 10;
    let more = |by: u32| ((grey + (part(by) - grey) * 3 / 2).clamp(0, 255) as u32) << by;
    more(16) | more(8) | more(0)
}

/// Hold back a colour that text would be hard to read on.
fn limited(p: u32, t: &Theme) -> u32 {
    let p = if t.light { !p & 0xffffff } else { p & 0xffffff };
    let most = (p & 0xff).max(p >> 8 & 0xff).max(p >> 16);
    let p = if most > t.limit { mix(0, p, t.limit * 256 / most) } else { p };
    if t.light { !p & 0xffffff } else { p }
}

/// Hills under a sky, as far as the eye can see, `w` by `h` pixels. Mist lies
/// between them, so that each stands out from the one behind it.
pub fn wallpaper(t: &Theme, w: i32, h: i32) -> Vec<u32> {
    const COUNT: usize = 5;
    // Each hill, in 1/256 of the height: how far down it starts, how high its waves are,
    // how many of them there are to a height, in 1/65536, and where they start.
    const HILLS: [(i32, i32, i32, i32); COUNT] = [(136, 9, 41000, 9000), (152, 12, 33000, 40000), (172, 12, 37000, 21000), (196, 13, 27000, 52000), (224, 12, 23000, 30000)];
    // A narrow screen shows the middle of a wide one, and not all of it squeezed.
    let line = |x: i32, (top, tall, many, from): (i32, i32, i32, i32)| {
        let at = |part: i32| wave((((x - w / 2) as i64 * part as i64 / h.max(1) as i64) as i32).wrapping_add(from));
        // In 1/256 pixel.
        h * top + tall * h / 256 * (at(many) + at(many * 5 / 2) / 3)
    };
    let lines: Vec<[i32; COUNT]> = (0..w).map(|x| HILLS.map(|hill| line(x, hill))).collect();
    // Colours in 1/256 of what a screen can show, which `grain` then hides the steps between.
    type Fine = [u32; 3];
    let fine = |c: u32| [c >> 16 & 255, c >> 8 & 255, c & 255].map(|v| v << 8);
    let between = |a: Fine, b: Fine, part: i64, of: i64| -> Fine {
        core::array::from_fn(|i| (a[i] as i64 + (b[i] as i64 - a[i] as i64) * part.clamp(0, of) / of.max(1)) as u32)
    };
    let grain = |x: i32, y: i32, c: Fine| {
        let n = ((((x * 4398 + y * 382) & 0xffff) * 53) >> 8 & 255) as u32;
        let part = |v: u32| ((v + n) >> 8).min(255);
        part(c[0]) << 16 | part(c[1]) << 8 | part(c[2])
    };
    let deepest = (h / 6).max(1);
    let [far, near] = t.hills;
    let mut shades: [Vec<Fine>; COUNT] = Default::default();
    for (i, shades) in shades.iter_mut().enumerate() {
        let part = |a: u32, b: u32| between(fine(a), fine(b), i as i64, COUNT as i64 - 1);
        let (top, below) = (part(far.0, near.0), part(far.1, near.1));
        shades.extend((0..=deepest).map(|d| between(top, below, d as i64, deepest as i64)));
    }
    let (sky, dawn) = (t.sky.map(fine), fine(t.dawn.0));
    // The light of the sun, which is about to come up a little left of the middle.
    let sun = |v: i32, at: i32, reach: i32| ((v - at) as i64 * 256 / reach.max(1) as i64).pow(2);
    let (sun_x, sun_y, reach) = (w / 2 - h / 4, h * 9 / 16, h * 3 / 4);
    let across: Vec<i64> = (0..w).map(|x| sun(x, sun_x, reach)).collect();
    // The far ridges are out of focus.
    let soft = |i: usize| (256 * h / 800 * (5 - 2 * i as i32).max(1)).max(256);
    let edges: [i32; COUNT] = core::array::from_fn(soft);
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        // It ends where the first hills begin.
        let (part, half) = (y as i64, h as i64 * 9 / 32);
        let sky = if part < half { between(sky[0], sky[1], part, half) } else { between(sky[1], sky[2], part - half, half) };
        let down = sun(y, sun_y, reach * 5 / 8);
        for (x, tops) in lines.iter().enumerate() {
            let lit = (65536 - down - across[x]).max(0);
            let lit = ((lit * lit) >> 16) * t.dawn.1 as i64;
            let mut p = sky;
            // What is in front covers what is behind, so begin with the nearest that does.
            let depth = |i: usize| y * 256 + 128 - tops[i];
            let first = (0..COUNT).rev().find(|i| depth(*i) >= edges[*i]);
            if first.is_none_or(|i| i < 2) && lit > 0 {
                p = between(p, dawn, lit, 1 << 24);
            }
            for i in first.unwrap_or(0)..COUNT {
                let inside = depth(i);
                if inside > 0 {
                    let mut shade = shades[i][(inside >> 8).min(deepest) as usize];
                    // It still reaches the farthest hills.
                    if i < 2 && lit > 0 {
                        shade = between(shade, dawn, lit >> (i + 1), 1 << 24);
                    }
                    p = if inside >= edges[i] { shade } else { between(p, shade, inside as i64, edges[i] as i64) };
                }
            }
            out.push(grain(x as i32, y, p));
        }
    }
    out
}
