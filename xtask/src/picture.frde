use std::collections::HashMap;

const TILE: (usize, usize) = (32, 8);
const FEWEST_ROWS_WORTH_LOOKING_FOR_SCROLLING: usize = 16;

type LengthBeforeItIsPacked = u32;

#[derive(Default)]
pub struct Encoder {
    width: usize,
    height: usize,
    shown_in_the_browser: Vec<u32>,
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
    // WHY: `viewer.html` reads this message, so they only change together.
    pub fn encode_what_changed(&mut self, width: usize, height: usize, xrgb_frame: &[u8]) -> Option<Vec<u8>> {
        self.next.clear();
        self.next.extend(xrgb_frame.as_chunks().0.iter().map(|&[b, g, r, _]| u32::from_le_bytes([r, g, b, 255])));
        if (self.width, self.height) != (width, height) {
            (self.width, self.height) = (width, height);
            self.shown_in_the_browser = vec![0; width * height];
        }
        let mut out = vec![];
        let mut put = |numbers: &[usize]| numbers.iter().for_each(|n| out.extend((*n as u16).to_le_bytes()));
        const PARTS_THAT_SCROLLED: usize = 1;
        put(&[width, height]);
        match self.part_that_scrolled_and_its_old_row() {
            Some((a, from)) => {
                put(&[PARTS_THAT_SCROLLED, a.x, a.y, a.w, a.h, from]);
                let rows: Vec<u32> = (0..a.h).flat_map(|y| self.shown_in_the_browser[(from + y) * width + a.x..][..a.w].to_vec()).collect();
                for (y, row) in rows.chunks(a.w).enumerate() {
                    self.shown_in_the_browser[(a.y + y) * width + a.x..][..a.w].copy_from_slice(row);
                }
            }
            None => put(&[0]),
        }
        let areas = self.areas_that_cover_every_difference();
        if areas.is_empty() && self.shown_in_the_browser == self.next && out.len() == 6 {
            return None;
        }
        let mut put = |numbers: &[usize]| numbers.iter().for_each(|n| out.extend((*n as u16).to_le_bytes()));
        put(&[areas.len()]);
        areas.iter().for_each(|a| put(&[a.x, a.y, a.w, a.h]));
        let rows = || {
            let starts = areas.iter().flat_map(|a| (a.y..a.y + a.h).map(move |y| (y * width + a.x, a.w)));
            starts.map(|(start, w)| &self.next[start..][..w])
        };
        match few_colours_and_the_place_of_each_pixel(rows()) {
            Some((colours, places)) => {
                out.extend((colours.len() as u16).to_le_bytes());
                out.extend(colours.iter().flat_map(|c| c.to_le_bytes()));
                out.extend(places);
            }
            None => {
                let no_list_but_four_bytes_a_pixel = 0u16;
                out.extend(no_list_but_four_bytes_a_pixel.to_le_bytes());
                rows().for_each(|r| out.extend(r.iter().flat_map(|p| p.to_le_bytes())));
            }
        }
        std::mem::swap(&mut self.shown_in_the_browser, &mut self.next);
        let mut message = (out.len() as LengthBeforeItIsPacked).to_le_bytes().to_vec();
        message.extend(crate::lz4::pack(&out));
        Some(message)
    }

    fn areas_that_cover_every_difference(&self) -> Vec<Area> {
        let mut areas: Vec<Area> = vec![];
        for y in (0..self.height).step_by(TILE.1) {
            let h = TILE.1.min(self.height - y);
            let differs = |x: usize, w: usize| {
                (y..y + h).any(|y| self.shown_in_the_browser[y * self.width + x..][..w] != self.next[y * self.width + x..][..w])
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

    fn part_that_scrolled_and_its_old_row(&self) -> Option<(Area, usize)> {
        let w = self.width;
        let differs = |y: &usize| self.shown_in_the_browser[y * w..][..w] != self.next[y * w..][..w];
        let top = (0..self.height).find(differs)?;
        let bottom = (0..self.height).rfind(differs)? + 1;
        let h = bottom - top;
        let (mut left, mut right) = (w, 0);
        for y in top..bottom {
            let (a, b) = (&self.shown_in_the_browser[y * w..][..w], &self.next[y * w..][..w]);
            if let Some(x) = (0..left).find(|&x| a[x] != b[x]) {
                left = x;
            }
            if let Some(x) = (right..w).rfind(|&x| a[x] != b[x]) {
                right = x + 1;
            }
        }
        if h < 2 * FEWEST_ROWS_WORTH_LOOKING_FOR_SCROLLING || right - left < 64 {
            return None;
        }
        let hash = |pixels: &[u32], y: usize| {
            pixels[y * w + left..y * w + right].iter().fold(0u64, |h, p| (h ^ *p as u64).wrapping_mul(0x100_0000_01b3))
        };
        let old: Vec<u64> = (top..bottom).map(|y| hash(&self.shown_in_the_browser, y)).collect();
        let new: Vec<u64> = (top..bottom).map(|y| hash(&self.next, y)).collect();
        let mut only_place_of_a_row = HashMap::new();
        for (y, hash) in old.iter().enumerate() {
            only_place_of_a_row.entry(*hash).and_modify(|p| *p = None).or_insert(Some(y));
        }
        let mut votes_for_how_far_it_came = HashMap::new();
        for (y, hash) in new.iter().enumerate().filter(|(y, hash)| old[*y] != **hash) {
            if let Some(Some(from)) = only_place_of_a_row.get(hash) {
                *votes_for_how_far_it_came.entry(*from as i64 - y as i64).or_insert(0) += 1;
            }
        }
        let (by, count) = votes_for_how_far_it_came.into_iter().max_by_key(|(by, count)| (*count, *by))?;
        if count < FEWEST_ROWS_WORTH_LOOKING_FOR_SCROLLING {
            return None;
        }
        let start = by.unsigned_abs() as usize;
        let (to, from) = if by > 0 { (top, top + start) } else { (top + start, top) };
        Some((Area { x: left, y: to, w: right - left, h: h - start }, from))
    }
}

fn few_colours_and_the_place_of_each_pixel<'a>(rows: impl Iterator<Item = &'a [u32]>) -> Option<(Vec<u32>, Vec<u8>)> {
    let (mut colours, mut places) = (vec![], vec![]);
    const EMPTY_AS_NO_OPAQUE_PIXEL_IS: u32 = 0;
    let mut table = [(EMPTY_AS_NO_OPAQUE_PIXEL_IS, 0u8); 1024];
    let (mut last, mut place) = (EMPTY_AS_NO_OPAQUE_PIXEL_IS, 0);
    for row in rows {
        for &p in row {
            let differs_from_its_neighbour = p != last;
            if differs_from_its_neighbour {
                let mut i = (p.wrapping_mul(0x9e37_79b1) >> 22) as usize;
                while table[i].0 != p {
                    if table[i].0 == EMPTY_AS_NO_OPAQUE_PIXEL_IS {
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

    fn what_the_page_does_with_a_message(picture: &mut Vec<u32>, m: &[u8]) {
        let len = u32::from_le_bytes(m[..4].try_into().unwrap()) as usize;
        let data = crate::lz4::unpack(&m[4..]);
        assert_eq!(data.len(), len);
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

    #[test]
    fn copies_stay_exact_whatever_is_drawn_and_scrolled() {
        for seed in 0..60 {
            let mut rng = Rng::new(seed);
            let (w, h) = (70 + rng.below(200) as usize, 60 + rng.below(200) as usize);
            let mut frame = vec![0u32; w * h];
            let few_colours = seed % 2 == 0;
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
                            let colour = rng.next() as u32 & if few_colours { 0x070707 } else { u32::MAX };
                            frame[y * w + x..][..len].fill(colour);
                        }
                    }
                }
                let bytes: Vec<u8> = frame.iter().flat_map(|p| p.to_le_bytes()).collect();
                if let Some(m) = e.encode_what_changed(w, h, &bytes) {
                    what_the_page_does_with_a_message(&mut copy, &m);
                }
                let want: Vec<u32> = frame.iter().map(|p| 0xff00_0000 | (p & 0xff) << 16 | p & 0xff00 | p >> 16 & 0xff).collect();
                assert!(copy == want, "seed {seed}, step {step}");
                assert_eq!(e.encode_what_changed(w, h, &bytes), None);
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
        e.encode_what_changed(w, h, at(0));
        let sizes = [40, 47, 7].map(|y| e.encode_what_changed(w, h, at(y)).unwrap().len());
        assert!(sizes.iter().all(|s| *s < w * 4 * 60), "{sizes:?}");
    }
}
