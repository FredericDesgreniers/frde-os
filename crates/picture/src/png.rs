//! PNG. Its rows are unpacked one at a time.
use crate::{sane, Damaged, Picture, Shrink, MOST_PIXELS, MOST_WHOLE};
use alloc::{vec, vec::Vec};
use miniz_oxide::{inflate::stream::{inflate, InflateState}, DataFormat, MZError, MZFlush, MZStatus};

struct Head {
    w: usize,
    h: usize,
    depth: usize,
    /// How many numbers a pixel has, and whether that is one from a list of colours, or has how solid it is.
    parts: usize,
    listed: bool,
    alpha: bool,
}

impl Head {
    fn read(b: &[u8]) -> Result<(Head, bool), Damaged> {
        let &[w0, w1, w2, w3, h0, h1, h2, h3, depth, kind, 0, 0, woven @ (0 | 1)] = b else { return Err(Damaged) };
        let (w, h) = (u32::from_be_bytes([w0, w1, w2, w3]) as usize, u32::from_be_bytes([h0, h1, h2, h3]) as usize);
        let (parts, depths): (_, &[u8]) = match kind {
            0 => (1, &[1, 2, 4, 8, 16]),
            2 => (3, &[8, 16]),
            3 => (1, &[1, 2, 4, 8]),
            4 => (2, &[8, 16]),
            6 => (4, &[8, 16]),
            _ => return Err(Damaged),
        };
        if !depths.contains(&depth) {
            return Err(Damaged);
        }
        sane(w, h, if woven == 1 { MOST_WHOLE } else { MOST_PIXELS })?;
        Ok((Head { w, h, depth: depth as usize, parts, listed: kind == 3, alpha: kind & 4 != 0 }, woven == 1))
    }
    /// Bytes in a row this wide.
    fn long(&self, w: usize) -> usize {
        (w * self.parts * self.depth).div_ceil(8)
    }
}

/// Unpacks what is in all of the file's parts with pixels.
struct Unpack<'a> {
    parts: core::slice::Iter<'a, &'a [u8]>,
    now: &'a [u8],
    state: alloc::boxed::Box<InflateState>,
    over: bool,
}

impl Unpack<'_> {
    /// Fill this. False if the file ends before that.
    fn fill(&mut self, mut to: &mut [u8]) -> bool {
        while !to.is_empty() {
            if self.over {
                return false;
            }
            if self.now.is_empty() {
                self.now = self.parts.next().copied().unwrap_or(&[]);
            }
            let r = inflate(&mut self.state, self.now, to, MZFlush::None);
            self.now = &self.now[r.bytes_consumed..];
            to = &mut to[r.bytes_written..];
            self.over = match r.status {
                Ok(MZStatus::Ok) | Err(MZError::Buf) => r.bytes_consumed + r.bytes_written == 0 && self.parts.len() == 0,
                _ => true,
            };
        }
        true
    }
}

/// Undo what makes a row pack better. `before` is the one above it, and `step` how many bytes a pixel has.
fn plain(way: u8, row: &mut [u8], before: &[u8], step: usize) -> Result<(), Damaged> {
    match way {
        0 => {}
        1 => (step..row.len()).for_each(|i| row[i] = row[i].wrapping_add(row[i - step])),
        2 => row.iter_mut().zip(before).for_each(|(v, up)| *v = v.wrapping_add(*up)),
        3 => (0..row.len()).for_each(|i| {
            let left = if i >= step { row[i - step] as u16 } else { 0 };
            row[i] = row[i].wrapping_add(((left + before[i] as u16) / 2) as u8);
        }),
        4 => (0..row.len()).for_each(|i| {
            let (a, c) = if i >= step { (row[i - step] as i16, before[i - step] as i16) } else { (0, 0) };
            let b = before[i] as i16;
            let (pa, pb, pc) = ((b - c).abs(), (a - c).abs(), (a + b - 2 * c).abs());
            let best = if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c };
            row[i] = row[i].wrapping_add(best as u8);
        }),
        _ => return Err(Damaged),
    }
    Ok(())
}

/// What the numbers in a row mean.
struct Colors {
    /// Red, green, blue and how solid, for each that is in the list.
    list: Vec<[u8; 4]>,
    /// The one that can't be seen, as it's written.
    clear: Option<[u16; 3]>,
}

impl Colors {
    fn row<'a>(&'a self, head: &'a Head, row: &'a [u8], w: usize) -> impl Iterator<Item = [u8; 4]> + 'a {
        let (depth, parts) = (head.depth, head.parts);
        let most = (1u32 << depth) - 1;
        let number = move |i: usize| -> u16 {
            match depth {
                16 => u16::from_be_bytes([row[2 * i], row[2 * i + 1]]),
                8 => row[i] as u16,
                _ => (row[i * depth / 8] >> (8 - depth - i * depth % 8)) as u16 & most as u16,
            }
        };
        let byte = move |v: u16| match depth {
            16 => (v >> 8) as u8,
            8 => v as u8,
            _ => (v as u32 * 255 / most) as u8,
        };
        (0..w).map(move |x| {
            let at = x * parts;
            if head.listed {
                return self.list.get(number(at) as usize).copied().unwrap_or([0, 0, 0, 255]);
            }
            let c = if parts >= 3 { [number(at), number(at + 1), number(at + 2)] } else { [number(at); 3] };
            let a = if head.alpha { byte(number(at + parts - 1)) } else if self.clear == Some(c) { 0 } else { 255 };
            [byte(c[0]), byte(c[1]), byte(c[2]), a]
        })
    }
}

pub(crate) fn read(data: &[u8], room: (i32, i32)) -> Result<Picture, Damaged> {
    let mut rest = data.get(8..).ok_or(Damaged)?;
    let mut head = None;
    let mut colors = Colors { list: vec![], clear: None };
    let mut packed: Vec<&[u8]> = vec![];
    // Each part has a length, a name, what is in it, and a checksum. What unpacks to nonsense only looks wrong, so nobody checks that.
    while let Some((lead, more)) = rest.split_at_checked(8) {
        let long = u32::from_be_bytes([lead[0], lead[1], lead[2], lead[3]]) as usize;
        let body = &more[..long.min(more.len())];
        match &lead[4..] {
            b"IHDR" if head.is_none() => head = Some(Head::read(body)?),
            b"PLTE" => colors.list = body.as_chunks::<3>().0.iter().take(256).map(|c| [c[0], c[1], c[2], 255]).collect(),
            b"tRNS" => {
                colors.list.iter_mut().zip(body).for_each(|(c, a)| c[3] = *a);
                let n = |i: usize| body.get(2 * i..2 * i + 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
                colors.clear = n(0).map(|first| [first, n(1).unwrap_or(first), n(2).unwrap_or(first)]);
            }
            b"IDAT" => packed.push(body),
            b"IEND" => break,
            _ => {}
        }
        rest = more.get(long.saturating_add(4)..).unwrap_or(&[]);
    }
    let (head, woven) = head.ok_or(Damaged)?;
    if head.listed && colors.list.is_empty() {
        return Err(Damaged);
    }
    let mut from = Unpack { parts: packed.iter(), now: &[], state: InflateState::new_boxed(DataFormat::Zlib), over: false };
    let mut out = Shrink::new((head.w, head.h), room);
    let step = (head.parts * head.depth).div_ceil(8);
    if !woven {
        rows(&mut from, &head, (head.w, head.h), step, |_, row| out.row(colors.row(&head, row, head.w)))?;
        return Ok(out.done());
    }
    // Seven smaller pictures, whose pixels go between each other.
    let mut all = vec![[0u8; 4]; head.w * head.h];
    for (x0, y0, dx, dy) in [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)] {
        let (w, h) = (head.w.saturating_sub(x0).div_ceil(dx), head.h.saturating_sub(y0).div_ceil(dy));
        if w > 0 && h > 0 {
            rows(&mut from, &head, (w, h), step, |y, row| {
                let line = (y0 + y * dy) * head.w;
                colors.row(&head, row, w).enumerate().for_each(|(x, p)| all[line + x0 + x * dx] = p);
            })?;
        }
    }
    all.chunks(head.w).for_each(|row| out.row(row.iter().copied()));
    Ok(out.done())
}

/// Hand out rows. If the file ends early, there are fewer, as long as there's at least one.
fn rows(from: &mut Unpack, head: &Head, (w, h): (usize, usize), step: usize, mut each: impl FnMut(usize, &[u8])) -> Result<(), Damaged> {
    let long = head.long(w);
    let (mut row, mut before) = (vec![0; long + 1], vec![0; long + 1]);
    for y in 0..h {
        if !from.fill(&mut row) {
            return if y > 0 { Ok(()) } else { Err(Damaged) };
        }
        let way = row[0];
        plain(way, &mut row[1..], &before[1..], step)?;
        each(y, &row[1..]);
        core::mem::swap(&mut row, &mut before);
    }
    Ok(())
}
