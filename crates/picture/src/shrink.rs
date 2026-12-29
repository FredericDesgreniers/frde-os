//! Making a picture smaller while its rows come in, so that all of it is never needed at once.
use crate::{kept, Picture};
use alloc::{vec, vec::Vec};

/// Takes a picture's rows, from the top. Each pixel of the smaller one is the average of all that it
/// covers, also of the parts of pixels at its edges. Otherwise small letters would get uneven.
pub(crate) struct Shrink {
    from: (usize, usize),
    to: (usize, usize),
    /// How many rows came.
    y: usize,
    /// How much of the row that is being made is still to come, in steps of which one that comes has `to.1`.
    below: usize,
    /// One row, made smaller across.
    row: Vec<[u32; 4]>,
    /// What the row that is being made has so far.
    sum: Vec<[u64; 4]>,
    px: Vec<u32>,
    solid: bool,
}

fn pixel([r, g, b, a]: [u8; 4]) -> u32 {
    ((255 - a) as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

impl Shrink {
    pub fn new((w, h): (usize, usize), room: (i32, i32)) -> Shrink {
        let to = kept((w as i32, h as i32), room);
        Shrink::to((w, h), (to.0 as usize, to.1 as usize))
    }

    /// Exactly this large, which must not be larger.
    fn to((w, h): (usize, usize), to: (usize, usize)) -> Shrink {
        Shrink { from: (w, h), to, y: 0, below: h, row: vec![[0; 4]; to.0], sum: vec![[0; 4]; to.0], px: Vec::with_capacity(to.0 * to.1), solid: true }
    }

    /// The next row, as red, green, blue and how solid it is.
    pub fn row(&mut self, of: impl Iterator<Item = [u8; 4]>) {
        let ((w, h), (tw, th)) = (self.from, self.to);
        if self.y >= h {
            return;
        }
        self.y += 1;
        if (w, h) == (tw, th) {
            for p in of.take(w) {
                self.solid &= p[3] == 255;
                self.px.push(pixel(p));
            }
            // A file can end early. What is missing can't be seen.
            self.px.resize(self.y * w, 0xff00_0000);
            return;
        }
        self.row.fill([0; 4]);
        // In steps so small that a pixel of either size is a whole number of them: one here is `tw`, and one there `w`.
        let (mut at, mut left) = (0, w);
        for p in of.take(w) {
            let a = p[3] as u32;
            self.solid &= a == 255;
            // What can't be seen has no colour to add.
            let c = if a == 255 { p.map(u32::from) } else { [p[0] as u32 * a / 255, p[1] as u32 * a / 255, p[2] as u32 * a / 255, a] };
            let mut wide = tw;
            while wide > 0 && at < tw {
                let part = wide.min(left);
                self.row[at].iter_mut().zip(c).for_each(|(sum, c)| *sum += c * part as u32);
                (wide, left) = (wide - part, left - part);
                if left == 0 {
                    (at, left) = (at + 1, w);
                }
            }
        }
        let mut high = th;
        while high > 0 {
            let part = high.min(self.below);
            for (sum, row) in self.sum.iter_mut().zip(&self.row) {
                sum.iter_mut().zip(row).for_each(|(s, r)| *s += *r as u64 * part as u64);
            }
            (high, self.below) = (high - part, self.below - part);
            if self.below == 0 {
                self.below = h;
                self.finish_row();
            }
        }
    }

    fn finish_row(&mut self) {
        let whole = (self.from.0 * self.from.1) as u64;
        for sum in &mut self.sum {
            let [r, g, b, a] = core::mem::take(sum).map(|v| ((v + whole / 2) / whole).min(255) as u32);
            let full = |c: u32| if a == 0 { 0 } else { (c * 255 / a).min(255) as u8 };
            self.px.push(pixel(if a == 255 { [r as u8, g as u8, b as u8, 255] } else { [full(r), full(g), full(b), a as u8] }));
        }
    }

    pub fn done(mut self) -> Picture {
        let ((w, h), (tw, th)) = (self.from, self.to);
        if self.px.len() < tw * th {
            self.solid = false;
            self.px.resize(tw * th, 0xff00_0000);
        }
        Picture { size: (w as i32, h as i32), w: tw as i32, h: th as i32, px: self.px, solid: self.solid }
    }
}

/// The same picture, but this large.
pub(crate) fn sized(p: &Picture, (w, h): (i32, i32)) -> Picture {
    let (w, h) = (w.max(1), h.max(1));
    let parts = |v: u32| [(v >> 16) as u8, (v >> 8) as u8, v as u8, 255 - (v >> 24) as u8];
    if w <= p.w && h <= p.h {
        let mut out = Shrink::to((p.w as usize, p.h as usize), (w as usize, h as usize));
        p.px.chunks(p.w as usize).for_each(|row| out.row(row.iter().map(|v| parts(*v))));
        return Picture { size: p.size, ..out.done() };
    }
    // Between the middles of four pixels, in parts of 256.
    let along = |n: i32, to: i32, from: i32| {
        let at = ((2 * n as i64 + 1) * from as i64 * 128 / to as i64 - 128).clamp(0, (from as i64 - 1) * 256);
        ((at >> 8) as usize, ((at >> 8) as usize + 1).min(from as usize - 1), (at & 255) as u32)
    };
    let across: Vec<_> = (0..w).map(|x| along(x, w, p.w)).collect();
    let mut px = Vec::with_capacity(w as usize * h as usize);
    for y in 0..h {
        let (above, below, down) = along(y, h, p.h);
        let row = |y: usize| &p.px[y * p.w as usize..][..p.w as usize];
        let (above, below) = (row(above), row(below));
        px.extend(across.iter().map(|&(l, r, right)| {
            let mix = |a: u32, b: u32, n: u32| (a * (256 - n) + b * n) >> 8;
            let [a, b, c, d] = [above[l], above[r], below[l], below[r]];
            let one = |by: u32| {
                let v = |p: u32| p >> by & 255;
                mix(mix(v(a), v(b), right), mix(v(c), v(d), right), down) << by
            };
            one(24) | one(16) | one(8) | one(0)
        }));
    }
    Picture { size: p.size, w, h, px, solid: p.solid }
}

/// The picture as its camera was held: `way` is 1 to 8, as in a photo's notes.
pub(crate) fn turned(p: Picture, way: u8) -> Picture {
    if way == 1 {
        return p;
    }
    let (w, h) = (p.w, p.h);
    let aside = way >= 5;
    let (nw, nh) = if aside { (h, w) } else { (w, h) };
    let mut px = Vec::with_capacity(p.px.len());
    for y in 0..nh {
        for x in 0..nw {
            let (fx, fy) = match way {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            px.push(p.px[(fy * w + fx) as usize]);
        }
    }
    let size = if aside { (p.size.1, p.size.0) } else { p.size };
    Picture { size, w: nw, h: nh, px, solid: p.solid }
}
