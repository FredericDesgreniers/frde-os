//! What makes the screen look lit: glass that blurs what is under it, soft
//! shadows and glows, the agent's ring, and the wallpaper behind it all.
use crate::{
    canvas::{corner_coverage, mix},
    Canvas, Rect, Theme,
};
use alloc::{vec, vec::Vec};

/// Blurs are kept at a quarter of the size, since nobody can see the difference.
const SCALE: i32 = 4;
/// How far from its edge glass bends the light.
const LENS: i32 = 9;
/// How far the light or shade around a panel reaches.
pub const REACH: i32 = 28;
const SHADOW_DOWN: i32 = 8;

/// A sine: a full circle is 65536, and the result runs from -256 to 256.
fn wave(angle: i32) -> i32 {
    let half = angle & 0x7fff;
    let v = (half * (0x8000 - half)) >> 20;
    if angle & 0x8000 == 0 { v } else { -v }
}

/// A blurred copy of part of the screen.
pub struct Blur {
    area: Rect,
    w: i32,
    h: i32,
    px: Vec<u32>,
}

impl Blur {
    pub fn of(c: &Canvas, area: Rect, radius: i32) -> Blur {
        let area = area.intersect(&c.size);
        let (w, h) = ((area.w + SCALE - 1) / SCALE, (area.h + SCALE - 1) / SCALE);
        let mut px = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let (mut rb, mut g) = (0, 0);
                for dy in 0..SCALE {
                    let sy = area.y + (y * SCALE + dy).min(area.h - 1);
                    for dx in 0..SCALE {
                        let sx = area.x + (x * SCALE + dx).min(area.w - 1);
                        let p = c.pixels[sy as usize * c.stride + sx as usize];
                        rb += p & 0xff00ff;
                        g += p & 0x00ff00;
                    }
                }
                px.push(rb >> 4 & 0xff00ff | g >> 4 & 0x00ff00);
            }
        }
        let mut line = Vec::new();
        for _ in 0..2 {
            (0..h).for_each(|y| smooth(&mut px, (y * w) as usize, 1, w, radius, &mut line));
            (0..w).for_each(|x| smooth(&mut px, x as usize, w as usize, h, radius, &mut line));
        }
        Blur { area, w, h, px }
    }

    /// Mix a colour into all of it.
    pub fn tint(mut self, color: u32, part: u32) -> Blur {
        self.px.iter_mut().for_each(|p| *p = mix(*p, color, part));
        self
    }

    /// Fill `out` with the blurred row at `y`, starting at `x`.
    pub fn row(&self, x: i32, y: i32, out: &mut [u32]) {
        if self.px.is_empty() {
            return;
        }
        // Where a pixel's centre falls between two blurred ones, in eighths.
        let place = |v: i32, n: i32| {
            let v = (2 * v - 3).clamp(0, (n - 1) * 8);
            (v >> 3, ((v >> 3) + 1).min(n - 1), ((v & 7) * 32) as u32)
        };
        let (a, b, down) = place(y - self.area.y, self.h);
        let at = |x: i32| mix(self.px[(a * self.w + x) as usize], self.px[(b * self.w + x) as usize], down);
        let mut pair = (-1, 0, 0);
        for (i, o) in out.iter_mut().enumerate() {
            let (a, b, right) = place(x + i as i32 - self.area.x, self.w);
            if pair.0 != a {
                pair = (a, at(a), at(b));
            }
            *o = mix(pair.1, pair.2, right);
        }
    }
}

/// Average each of `n` pixels, `step` apart, with its neighbours.
fn smooth(px: &mut [u32], start: usize, step: usize, n: i32, radius: i32, line: &mut Vec<u64>) {
    // Three sums in one number, with 21 bits each.
    let spread = |p: u32| (p & 0xff) as u64 | ((p >> 8 & 0xff) as u64) << 21 | ((p >> 16 & 0xff) as u64) << 42;
    line.clear();
    line.extend((0..n as usize).map(|i| spread(px[start + i * step])));
    let get = |i: i32| line[i.clamp(0, n - 1) as usize];
    let mut sum: u64 = (-radius..=radius).map(get).sum();
    let share = 65536 / (2 * radius as u64 + 1) + 1;
    for i in 0..n {
        let part = |shift: u32| (((sum >> shift & 0x1f_ffff) * share) >> 16) as u32;
        px[start + i as usize * step] = part(0) | part(21) << 8 | part(42) << 16;
        sum = sum + get(i + radius + 1) - get(i - radius);
    }
}

/// Squared so that light falls off softly. `x` runs from 0 to `of`.
fn soft(x: i32, of: i32, strength: u32) -> u32 {
    let left = (of - x).clamp(0, of) * 256 / of.max(1);
    (((left * left) >> 8) as u32 * strength) >> 8
}

impl Canvas<'_> {
    /// Glass over whatever has been drawn so far. However bright or dark that
    /// is, text on the glass stays readable: see `Theme::limit`.
    pub fn glass(&mut self, r: Rect, radius: i32, t: &Theme) {
        let radius = radius.min(r.w / 2).min(r.h / 2).max(0);
        let back = Blur::of(self, r.inset(-REACH), 2);
        self.around(r, radius, SHADOW_DOWN, 0x000000, if t.light { 50 } else { 120 });
        let mut line = vec![0; r.w.max(0) as usize];
        for y in r.y.max(self.clip.y)..(r.y + r.h).min(self.clip.y + self.clip.h) {
            let (above, below) = (y - r.y, r.y + r.h - 1 - y);
            let bend = |d: i32| (LENS - d).max(0).pow(2) / 5;
            back.row(r.x, y - bend(above) + bend(below), &mut line);
            // Light gathers just inside the upper edge, and a little at the lower one.
            let sheen = soft(above, 15, 26) + soft(below, 9, 10);
            for (i, p) in line.iter().enumerate() {
                let i = i as i32;
                let (dx, dy) = (i.min(r.w - 1 - i), above.min(below));
                let a = if dx < radius && dy < radius { corner_coverage(radius, dx, dy) } else { 256 };
                if a > 0 {
                    let p = limited(mix(*p, t.glass, 256 - (t.glass >> 24)), t);
                    self.blend(r.x + i, y, mix(p, 0xffffff, sheen), a);
                }
            }
        }
        self.outline(r, radius, t.rim);
    }

    /// Light or shade around a panel, up to `REACH` away from it.
    pub fn around(&mut self, r: Rect, radius: i32, down: i32, color: u32, strength: u32) {
        let core = Rect { y: r.y + down, ..r }.inset(radius);
        let all = r.inset(-REACH).intersect(&self.clip);
        for y in all.y..all.y + all.h + down {
            let dy = (core.y - y).max(y - core.y - core.h + 1).max(0);
            let above = (y - r.y).min(r.y + r.h - 1 - y);
            let mut x = all.x;
            while x < all.x + all.w {
                let side = (x - r.x).min(r.x + r.w - 1 - x);
                let mut open = 256;
                if above >= 0 && side >= 0 {
                    // The panel covers this, except beside its round corners.
                    if above >= radius || side >= radius {
                        x = r.x + r.w - if above >= radius { 0 } else { radius };
                        continue;
                    }
                    open -= corner_coverage(radius, side, above);
                }
                let dx = (core.x - x).max(x - core.x - core.w + 1).max(0);
                let d = if dx == 0 || dy == 0 { dx + dy } else { ((dx * dx + dy * dy) as u32).isqrt() as i32 };
                let a = (soft((d - radius).max(0), REACH, strength) * open) >> 8;
                if a > 0 {
                    self.blend(x, y, color, a);
                }
                x += 1;
            }
        }
    }

    /// An oval of light, brightest in the middle.
    pub fn glow(&mut self, r: Rect, color: u32, strength: u32) {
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
                if down + across < 1024 {
                    *p = mix(*p, color, soft(down + across, 1024, strength));
                }
            }
        }
    }

    /// The agent's mark: a thin ring, lit from the direction `angle`.
    pub fn ring(&mut self, x: i32, y: i32, color: u32, angle: i32) {
        // In sixteenths of a pixel.
        const RADIUS: i32 = 136;
        const HALF: i32 = 15;
        let light = (wave(angle + 0x4000), wave(angle));
        for py in -11..11 {
            for px in -11..11 {
                let (dx, dy) = (px * 16 + 8, py * 16 + 8);
                let d = ((dx * dx + dy * dy) as u32).isqrt() as i32;
                let covered = ((HALF + 8 - (d - RADIUS).abs()) * 16).clamp(0, 256);
                if covered > 0 {
                    let facing = ((dx * light.0 + dy * light.1) / d).clamp(-256, 256);
                    let lit = 40 + (facing + 256) * 216 / 512;
                    self.blend(x + px, y + py, color, ((covered * lit) >> 8) as u32);
                }
            }
        }
    }
}

/// Hold back a colour that text would be hard to read on.
fn limited(p: u32, t: &Theme) -> u32 {
    let p = if t.light { !p & 0xffffff } else { p & 0xffffff };
    let most = (p & 0xff).max(p >> 8 & 0xff).max(p >> 16);
    let p = if most > t.limit { mix(0, p, t.limit * 256 / most) } else { p };
    if t.light { !p & 0xffffff } else { p }
}

/// Hills under a sky, as far as the eye can see.
pub fn wallpaper(t: &Theme, w: i32, h: i32) -> Vec<u32> {
    // Each hill: how far down it starts, its height, how wide its waves are, and where they start.
    const HILLS: [(i32, i32, i32, i32); 3] = [(135, 18, 52000, 9000), (172, 16, 44000, 40000), (212, 14, 60000, 21000)];
    let line = |x: i32, (top, tall, wide, from): (i32, i32, i32, i32)| {
        let at = |part: i32| wave(((x as i64 * part as i64 / w.max(1) as i64) as i32).wrapping_add(from));
        // In 1/256 pixel.
        h * top + tall * h / 256 * (at(wide) + at(wide * 5 / 2) / 3)
    };
    let lines: Vec<[i32; 3]> = (0..w).map(|x| HILLS.map(|hill| line(x, hill))).collect();
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let part = y * 512 / h;
        let sky = if part < 256 { mix(t.sky[0], t.sky[1], part as u32) } else { mix(t.sky[1], t.sky[2], part as u32 - 256) };
        for tops in &lines {
            let mut p = sky;
            for (top, color) in tops.iter().zip(t.hills) {
                let inside = y * 256 + 128 - top;
                if inside > 0 {
                    // The crest catches a little of the sky's light.
                    let crest = soft((inside >> 8).min(h / 4), h / 4, 60);
                    p = mix(p, mix(color, t.sky[2], crest), inside.min(256) as u32);
                }
            }
            out.push(p);
        }
    }
    out
}
