//! GIF, of which only the first picture is read: nothing here moves.
use crate::{sane, Damaged, Picture, Shrink, MOST_WHOLE};
use alloc::{vec, vec::Vec};

/// The most different pieces that it can have at once.
const PIECES: usize = 4096;

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Damaged> {
        let (a, b) = self.0.split_at_checked(n).ok_or(Damaged)?;
        self.0 = b;
        Ok(a)
    }
    fn byte(&mut self) -> Result<u8, Damaged> {
        Ok(self.take(1)?[0])
    }
    fn short(&mut self) -> Result<usize, Damaged> {
        Ok(self.take(2).map(|b| u16::from_le_bytes([b[0], b[1]]))? as usize)
    }
    /// Its colours, if `flags` say that there are any.
    fn colors(&mut self, flags: u8) -> Result<Option<&'a [u8]>, Damaged> {
        if flags & 0x80 == 0 { Ok(None) } else { self.take(3 << ((flags & 7) + 1)).map(Some) }
    }
    /// A block's pieces, up to the empty one that ends it. A file that was cut off ends it too.
    fn pieces(&mut self) -> impl Iterator<Item = &'a [u8]> + '_ {
        core::iter::from_fn(|| {
            let n = self.byte().ok().filter(|n| *n > 0)? as usize;
            self.take(n.min(self.0.len())).ok()
        })
    }
}

pub(crate) fn read(data: &[u8], room: (i32, i32)) -> Result<Picture, Damaged> {
    let mut r = Reader(data);
    r.take(6)?;
    let (w, h) = (r.short()?, r.short()?);
    sane(w, h, MOST_WHOLE)?;
    let flags = r.byte()?;
    r.take(2)?;
    let shared = r.colors(flags)?;
    let mut clear = None;
    loop {
        match r.byte()? {
            0x21 => {
                let label = r.byte()?;
                for (n, piece) in r.pieces().enumerate() {
                    if let (0xf9, 0, [flags, _, _, color, ..]) = (label, n, piece) {
                        clear = (flags & 1 != 0).then_some(*color);
                    }
                }
            }
            0x2c => break,
            _ => return Err(Damaged),
        }
    }
    let (x0, y0, iw, ih, flags) = (r.short()?, r.short()?, r.short()?, r.short()?, r.byte()?);
    let colors = r.colors(flags)?.or(shared).ok_or(Damaged)?;
    sane(iw, ih, MOST_WHOLE)?;
    let least = r.byte()?;
    if !(1..=8).contains(&least) {
        return Err(Damaged);
    }
    let packed: Vec<u8> = r.pieces().flatten().copied().collect();
    let dots = unpack(&packed, least as u32, iw * ih);
    if dots.is_empty() {
        return Err(Damaged);
    }
    let mut all = vec![[0u8; 4]; w * h];
    let order: Vec<usize> = if flags & 0x40 == 0 { (0..ih).collect() } else { [(0, 8), (4, 8), (2, 4), (1, 2)].into_iter().flat_map(|(from, by)| (from..ih).step_by(by)).collect() };
    for (line, y) in dots.chunks(iw).zip(order) {
        for (x, dot) in line.iter().enumerate() {
            let (x, y) = (x0 + x, y0 + y);
            if let (true, Some(c)) = (x < w && y < h && Some(*dot) != clear, colors.get(*dot as usize * 3..*dot as usize * 3 + 3)) {
                all[y * w + x] = [c[0], c[1], c[2], 255];
            }
        }
    }
    let mut out = Shrink::new((w, h), room);
    all.chunks(w).for_each(|row| out.row(row.iter().copied()));
    Ok(out.done())
}

/// LZW: each code stands for a piece that came before, and one more dot. Stops at what makes no sense.
fn unpack(data: &[u8], least: u32, most: usize) -> Vec<u8> {
    let (fresh, end) = (1usize << least, (1usize << least) + 1);
    // The piece that each code adds to, its last dot, and how long it is.
    let mut pieces: Vec<(u16, u8, u16)> = Vec::with_capacity(PIECES);
    let start = |pieces: &mut Vec<(u16, u8, u16)>| {
        pieces.clear();
        pieces.extend((0..fresh + 2).map(|i| (0, i as u8, 1)));
    };
    start(&mut pieces);
    let mut out = Vec::with_capacity(most);
    let (mut bits, mut have, mut wide) = (0u32, 0, least + 1);
    let mut before: Option<usize> = None;
    let mut bytes = data.iter();
    while out.len() < most {
        while have < wide {
            let Some(b) = bytes.next() else { return out };
            bits |= (*b as u32) << have;
            have += 8;
        }
        let code = (bits & ((1 << wide) - 1)) as usize;
        (bits, have) = (bits >> wide, have - wide);
        if code == fresh {
            start(&mut pieces);
            (before, wide) = (None, least + 1);
            continue;
        }
        if code == end || code > pieces.len() || code == pieces.len() && before.is_none() {
            return out;
        }
        // One that is only being made is the last one, and its own first dot again.
        let (from, again) = if code == pieces.len() { (before.unwrap_or(0), true) } else { (code, false) };
        let (at, long) = (out.len(), pieces[from].2 as usize);
        out.resize(at + long, 0);
        let mut piece = from;
        for i in (at..at + long).rev() {
            out[i] = pieces[piece].1;
            piece = pieces[piece].0 as usize;
        }
        let first = out[at];
        if again {
            out.push(first);
        }
        if let (Some(b), true) = (before, pieces.len() < PIECES) {
            pieces.push((b as u16, first, pieces[b].2 + 1));
        }
        if pieces.len() == 1 << wide && wide < 12 {
            wide += 1;
        }
        before = Some(code);
    }
    out.truncate(most);
    out
}
