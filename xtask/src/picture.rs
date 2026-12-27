//! Turns each new frame into the least a browser needs to update its copy.
//!
//! A message is a length, then an LZ4 block of that length: the picture's width
//! and height, a list of areas to copy from elsewhere in the old picture, a list
//! of rectangles, a list of colours, and the rectangles' pixels. Each pixel is
//! one byte, its place in the list, or four bytes of RGBA if the list is empty
//! because there were too many colours. Numbers are 16-bit.
use std::collections::HashMap;

const TILE: (usize, usize) = (32, 8);
/// Scrolling must save at least this many rows to be worth looking into.
const MIN_ROWS: usize = 16;

#[derive(Default)]
pub struct Encoder {
    width: usize,
    height: usize,
    /// What the browser has.
    shown: Vec<u32>,
    next: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

impl Encoder {
    /// `frame` is XRGB. Returns nothing if it looks the same as before.
    pub fn encode(&mut self, width: usize, height: usize, frame: &[u8]) -> Option<Vec<u8>> {
        self.next.clear();
        self.next.extend(frame.as_chunks().0.iter().map(|&[b, g, r, _]| u32::from_le_bytes([r, g, b, 255])));
        if (self.width, self.height) != (width, height) {
            (self.width, self.height) = (width, height);
            self.shown = vec![0; width * height];
        }
        let mut out = vec![];
        let mut put = |numbers: &[usize]| numbers.iter().for_each(|n| out.extend((*n as u16).to_le_bytes()));
        put(&[width, height]);
        match self.moved() {
            Some((a, from)) => {
                put(&[1, a.x, a.y, a.w, a.h, from]);
                let rows: Vec<u32> = (0..a.h).flat_map(|y| self.shown[(from + y) * width + a.x..][..a.w].to_vec()).collect();
                for (y, row) in rows.chunks(a.w).enumerate() {
                    self.shown[(a.y + y) * width + a.x..][..a.w].copy_from_slice(row);
                }
            }
            None => put(&[0]),
        }
        let areas = self.changed();
        if areas.is_empty() && self.shown == self.next && out.len() == 6 {
            return None;
        }
        let mut put = |numbers: &[usize]| numbers.iter().for_each(|n| out.extend((*n as u16).to_le_bytes()));
        put(&[areas.len()]);
        areas.iter().for_each(|a| put(&[a.x, a.y, a.w, a.h]));
        let rows = || {
            let starts = areas.iter().flat_map(|a| (a.y..a.y + a.h).map(move |y| (y * width + a.x, a.w)));
            starts.map(|(start, w)| &self.next[start..][..w])
        };
        match palette(rows()) {
            Some((colours, places)) => {
                out.extend((colours.len() as u16).to_le_bytes());
                out.extend(colours.iter().flat_map(|c| c.to_le_bytes()));
                out.extend(places);
            }
            None => {
                out.extend([0, 0]);
                rows().for_each(|r| out.extend(r.iter().flat_map(|p| p.to_le_bytes())));
            }
        }
        std::mem::swap(&mut self.shown, &mut self.next);
        let mut message = (out.len() as u32).to_le_bytes().to_vec();
        message.extend(lz4_flex::block::compress(&out));
        Some(message)
    }

    /// Rectangles that together cover every difference.
    fn changed(&self) -> Vec<Area> {
        let mut areas: Vec<Area> = vec![];
        for y in (0..self.height).step_by(TILE.1) {
            let h = TILE.1.min(self.height - y);
            let differs = |x: usize, w: usize| {
                (y..y + h).any(|y| self.shown[y * self.width + x..][..w] != self.next[y * self.width + x..][..w])
            };
            if !differs(0, self.width) {
                continue;
            }
            let mut run: Option<Area> = None;
            for x in (0..self.width).step_by(TILE.0) {
                let w = TILE.0.min(self.width - x);
                match (&mut run, differs(x, w)) {
                    (Some(a), true) => a.w += w,
                    (None, true) => run = Some(Area { x, y, w, h }),
                    (_, false) => add(&mut areas, run.take()),
                }
            }
            add(&mut areas, run);
        }
        areas
    }

    /// Look for a part of the picture that moved up or down, as when scrolling.
    /// Returns where it is now, and the row it came from.
    fn moved(&self) -> Option<(Area, usize)> {
        let w = self.width;
        let differs = |y: &usize| self.shown[y * w..][..w] != self.next[y * w..][..w];
        let top = (0..self.height).find(differs)?;
        let bottom = (0..self.height).rfind(differs)? + 1;
        let h = bottom - top;
        let (mut left, mut right) = (w, 0);
        for y in top..bottom {
            let (a, b) = (&self.shown[y * w..][..w], &self.next[y * w..][..w]);
            if let Some(x) = (0..left).find(|&x| a[x] != b[x]) {
                left = x;
            }
            if let Some(x) = (right..w).rfind(|&x| a[x] != b[x]) {
                right = x + 1;
            }
        }
        if h < 2 * MIN_ROWS || right - left < 64 {
            return None;
        }
        let hash = |pixels: &[u32], y: usize| {
            pixels[y * w + left..y * w + right].iter().fold(0u64, |h, p| (h ^ *p as u64).wrapping_mul(0x100_0000_01b3))
        };
        let old: Vec<u64> = (top..bottom).map(|y| hash(&self.shown, y)).collect();
        let new: Vec<u64> = (top..bottom).map(|y| hash(&self.next, y)).collect();
        // Every changed row that appears exactly once in the old picture votes for
        // how far it came. Repeated ones, such as blank rows, say nothing.
        let mut places = HashMap::new();
        for (y, hash) in old.iter().enumerate() {
            places.entry(*hash).and_modify(|p| *p = None).or_insert(Some(y));
        }
        let mut votes = HashMap::new();
        for (y, hash) in new.iter().enumerate().filter(|(y, hash)| old[*y] != **hash) {
            if let Some(Some(from)) = places.get(hash) {
                *votes.entry(*from as i64 - y as i64).or_insert(0) += 1;
            }
        }
        let (by, count) = votes.into_iter().max_by_key(|(by, count)| (*count, *by))?;
        if count < MIN_ROWS {
            return None;
        }
        let start = by.unsigned_abs() as usize;
        let (to, from) = if by > 0 { (top, top + start) } else { (top + start, top) };
        Some((Area { x: left, y: to, w: right - left, h: h - start }, from))
    }
}

/// List the colours and say which one each pixel has, if there are few enough.
fn palette<'a>(rows: impl Iterator<Item = &'a [u32]>) -> Option<(Vec<u32>, Vec<u8>)> {
    let (mut colours, mut places) = (vec![], vec![]);
    // A small hash table, with 0 for empty. No pixel is 0, since all are opaque.
    let mut table = [(0u32, 0u8); 1024];
    let (mut last, mut place) = (0, 0);
    for row in rows {
        for &p in row {
            // Neighbours are mostly equal.
            if p != last {
                let mut i = (p.wrapping_mul(0x9e37_79b1) >> 22) as usize;
                while table[i].0 != p {
                    if table[i].0 == 0 {
                        if colours.len() == 256 {
                            return None;
                        }
                        table[i] = (p, colours.len() as u8);
                        colours.push(p);
                        break;
                    }
                    i = (i + 1) % table.len();
                }
                (last, place) = table[i];
            }
            places.push(place);
        }
    }
    Some((colours, places))
}

fn add(areas: &mut Vec<Area>, a: Option<Area>) {
    let Some(a) = a else { return };
    match areas.iter_mut().rev().take(8).find(|b| (b.x, b.w, b.y + b.h) == (a.x, a.w, a.y)) {
        Some(b) => b.h += a.h,
        None => areas.push(a),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fos_sim::Rng;

    /// What the page's script does.
    fn apply(picture: &mut Vec<u32>, m: &[u8]) {
        let len = u32::from_le_bytes(m[..4].try_into().unwrap()) as usize;
        let data = lz4_flex::block::decompress(&m[4..], len).unwrap();
        let mut at = 0;
        let mut next = || {
            at += 2;
            u16::from_le_bytes([data[at - 2], data[at - 1]]) as usize
        };
        let (w, h) = (next(), next());
        picture.resize(w * h, 0);
        for _ in 0..next() {
            let (a, from) = (Area { x: next(), y: next(), w: next(), h: next() }, next());
            let old = picture.clone();
            for y in 0..a.h {
                picture[(a.y + y) * w + a.x..][..a.w].copy_from_slice(&old[(from + y) * w + a.x..][..a.w]);
            }
        }
        let areas: Vec<Area> = (0..next()).map(|_| Area { x: next(), y: next(), w: next(), h: next() }).collect();
        let count = next();
        let colours: Vec<u32> = (0..count).map(|_| next() as u32 | (next() as u32) << 16).collect();
        let mut pixels: Box<dyn Iterator<Item = u32>> = match count {
            0 => Box::new(data[at..].as_chunks().0.iter().map(|b| u32::from_le_bytes(*b))),
            _ => Box::new(data[at..].iter().map(|p| colours[*p as usize])),
        };
        for a in areas {
            for y in a.y..a.y + a.h {
                picture[y * w + a.x..][..a.w].fill_with(|| pixels.next().unwrap());
            }
        }
        assert_eq!(pixels.next(), None);
    }

    /// Random drawing and scrolling: the browser's copy must always be exact.
    #[test]
    fn copies_stay_exact() {
        for seed in 0..60 {
            let mut rng = Rng::new(seed);
            let (w, h) = (70 + rng.below(200) as usize, 60 + rng.below(200) as usize);
            let mut frame = vec![0u32; w * h];
            let (mut e, mut copy) = (Encoder::default(), vec![]);
            for step in 0..40 {
                match rng.below(5) {
                    0 | 1 => {
                        let by = rng.below(h as u64) as usize * w;
                        if rng.below(2) == 0 { frame.rotate_left(by) } else { frame[w * 20..].rotate_right(by % (w * (h - 20))) }
                    }
                    2 => {}
                    _ => {
                        for _ in 0..rng.below(60) {
                            let (x, y) = (rng.below(w as u64) as usize, rng.below(h as u64) as usize);
                            let len = (rng.below(40) as usize).min(w - x);
                            // Some pictures have few colours and some have many.
                            let colour = rng.next() as u32 & if seed % 2 == 0 { 0x070707 } else { u32::MAX };
                            frame[y * w + x..][..len].fill(colour);
                        }
                    }
                }
                let bytes: Vec<u8> = frame.iter().flat_map(|p| p.to_le_bytes()).collect();
                if let Some(m) = e.encode(w, h, &bytes) {
                    apply(&mut copy, &m);
                }
                let want: Vec<u32> = frame.iter().map(|p| 0xff00_0000 | (p & 0xff) << 16 | p & 0xff00 | p >> 16 & 0xff).collect();
                assert!(copy == want, "seed {seed}, step {step}");
                assert_eq!(e.encode(w, h, &bytes), None);
            }
        }
    }

    #[test]
    fn scrolling_is_cheap() {
        let (w, h) = (900, 700);
        let mut rng = Rng::new(1);
        let page: Vec<u8> = (0..w * (h + 100) * 4).map(|_| rng.next() as u8).collect();
        let mut e = Encoder::default();
        let at = |y: usize| &page[y * w * 4..][..w * h * 4];
        e.encode(w, h, at(0));
        let sizes = [40, 47, 7].map(|y| e.encode(w, h, at(y)).unwrap().len());
        assert!(sizes.iter().all(|s| *s < w * 4 * 60), "{sizes:?}");
    }
}
