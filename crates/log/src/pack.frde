//! Makes the content of history's records smaller.
use alloc::{boxed::Box, vec, vec::Vec};
use miniz_oxide::{
    deflate::{
        compress_to_vec,
        core::{compress_to_output, CompressionStrategy, CompressorOxide, TDEFLFlush},
    },
    inflate::decompress_to_vec_with_limit,
    DataFormat,
};

/// How hard to look for repetition, from 1 to 10.
const LEVEL: u8 = 5;

/// Repetition is only found this far back.
const NEAR: usize = 32 << 10;
/// The first byte of content where what is further back was taken out before packing. No
/// packed content starts with it otherwise.
const FAR: u8 = 7;
/// Bytes that are compared at once to find that, and how far apart they're noted.
const SAME: usize = 32;
const APART: usize = 16;

/// Packs content a piece at a time, since a whole record takes a while.
pub struct Packer {
    deflate: Box<CompressorOxide>,
    out: Vec<u8>,
    raw: usize,
}

impl Default for Packer {
    fn default() -> Packer {
        let deflate = CompressorOxide::with_params(DataFormat::Raw, LEVEL, CompressionStrategy::Default, 15);
        Packer { deflate: Box::new(deflate), out: Vec::new(), raw: 0 }
    }
}

impl Packer {
    fn feed(&mut self, bytes: &[u8], flush: TDEFLFlush) {
        let out = &mut self.out;
        compress_to_output(&mut self.deflate, bytes, flush, |b| {
            out.extend_from_slice(b);
            true
        });
        self.raw += bytes.len();
    }
    pub fn add(&mut self, bytes: &[u8]) {
        self.feed(bytes, TDEFLFlush::None);
    }
    /// The size of what was added, before packing.
    pub fn len(&self) -> usize {
        self.raw
    }
    pub fn is_empty(&self) -> bool {
        self.raw == 0
    }
    /// What was added, packed. After this it starts again with nothing.
    pub fn finish(&mut self) -> Packed {
        self.feed(&[], TDEFLFlush::Finish);
        self.deflate.reset();
        Packed { raw: core::mem::take(&mut self.raw) as u32, bytes: core::mem::take(&mut self.out) }
    }
}

/// Content, packed.
#[derive(Clone, Debug, Default)]
pub struct Packed {
    pub(crate) bytes: Vec<u8>,
    /// The size before it was packed.
    pub(crate) raw: u32,
}

impl Packed {
    pub fn of(bytes: &[u8]) -> Packed {
        let mut p = Packer::default();
        p.add(bytes);
        p.finish()
    }
    /// The same in fewer bytes, if there's a way. It takes longer.
    pub fn tighter(self) -> Packed {
        let Some(raw) = self.open() else { return self };
        let bytes = match without_far(&raw) {
            Some(rest) => [&[FAR][..], &compress_to_vec(&rest, 10)].concat(),
            None => compress_to_vec(&raw, 10),
        };
        if bytes.len() < self.bytes.len() { Packed { bytes, ..self } } else { self }
    }
    pub fn open(&self) -> Option<Vec<u8>> {
        if self.bytes.is_empty() {
            return Some(Vec::new());
        }
        let raw = self.raw as usize;
        match self.bytes.strip_prefix(&[FAR]) {
            // A copy is noted in 12 bytes, and is of at least `SAME`.
            Some(rest) => with_far(&decompress_to_vec_with_limit(rest, 4 + raw + raw / SAME * 12).ok()?, raw),
            None => decompress_to_vec_with_limit(&self.bytes, raw).ok(),
        }
    }
}

/// Content with notes instead of what is also further back than the packer looks: how many
/// notes, then for each the bytes before it, how far back and how much, then all other bytes.
fn without_far(raw: &[u8]) -> Option<Vec<u8>> {
    const BITS: u32 = 15;
    // A hash that can move on by one byte.
    const BY: u32 = 0x0100_0193;
    let out = (1..SAME).fold(1u32, |n, _| n.wrapping_mul(BY));
    let mut noted = vec![u32::MAX; 1 << BITS];
    let (mut notes, mut rest) = (vec![], vec![]);
    let (mut count, mut done, mut hash) = (0u32, 0, 0u32);
    for end in 0..raw.len() {
        hash = hash.wrapping_mul(BY).wrapping_add(raw[end] as u32 + 1);
        let Some(at) = (end + 1).checked_sub(SAME) else { continue };
        let slot = (hash.wrapping_mul(0x9e37_79b1) >> (32 - BITS)) as usize;
        let was = noted[slot] as usize;
        if at % APART == 0 {
            noted[slot] = at as u32;
        }
        hash = hash.wrapping_sub(out.wrapping_mul(raw[at] as u32 + 1));
        if at < done || was >= at || at - was <= NEAR || raw[was..was + SAME] != raw[at..=end] {
            continue;
        }
        let before = (0..was.min(at - done)).take_while(|n| raw[was - n - 1] == raw[at - n - 1]).count();
        let after = raw[at..].iter().zip(&raw[was..]).take_while(|(a, b)| a == b).count();
        rest.extend_from_slice(&raw[done..at - before]);
        for n in [at - before - done, at - was, before + after] {
            notes.extend_from_slice(&(n as u32).to_le_bytes());
        }
        count += 1;
        done = at + after;
    }
    rest.extend_from_slice(&raw[done..]);
    (count > 0).then(|| [&count.to_le_bytes()[..], &notes, &rest].concat())
}

/// The other way around. `None` if that isn't exactly `raw` bytes.
fn with_far(bytes: &[u8], raw: usize) -> Option<Vec<u8>> {
    let (count, bytes) = bytes.split_first_chunk::<4>()?;
    let (notes, mut rest) = bytes.split_at_checked((u32::from_le_bytes(*count) as usize).checked_mul(12)?)?;
    let mut out = Vec::with_capacity(raw.min(1 << 20));
    for note in notes.as_chunks::<12>().0 {
        let n = |i: usize| crate::u32_at(note, i) as usize;
        let (new, more) = rest.split_at_checked(n(0))?;
        out.extend_from_slice(new);
        rest = more;
        let (back, mut len) = (n(4), n(8));
        if back == 0 || back > out.len() || len > raw.saturating_sub(out.len()) {
            return None;
        }
        while len > 0 {
            let from = out.len() - back;
            let part = len.min(back);
            out.extend_from_within(from..from + part);
            len -= part;
        }
    }
    out.extend_from_slice(rest);
    (out.len() == raw).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_far_back_is_found() {
        let mut n = 1u32;
        let mut noise = |len: usize| (0..len).map(|_| { n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (n >> 24) as u8 }).collect::<Vec<u8>>();
        let (text, between) = (noise(20_000), noise(40_000));
        let twice = [&text[..], &between, &text, b"!"].concat();
        let long = [&text[..], &between].concat().repeat(4);
        for (raw, most) in [(twice, 61_000), (long, 61_000), (between, 41_000), (vec![7; 200_000], 1000), (vec![], 2)] {
            let packed = Packed::of(&raw).tighter();
            assert!(packed.open().as_ref() == Some(&raw) && packed.bytes.len() <= most, "{} of {}", packed.bytes.len(), raw.len());
        }
    }

    /// Whatever is on the disk, it takes no more than it says, and ends.
    #[test]
    fn damaged_notes_are_refused() {
        let note = |count: u32, n: [u32; 3], rest: &[u8]| [&count.to_le_bytes()[..], &n.map(u32::to_le_bytes).concat(), rest].concat();
        assert_eq!(with_far(&note(1, [2, 2, 5], b"abc"), 8).unwrap(), b"abababac");
        for (bytes, raw) in [
            (note(1, [2, 0, 5], b"abc"), 8), (note(1, [2, 3, 5], b"abc"), 8), (note(1, [4, 2, 5], b"abc"), 8), (note(1, [2, 2, u32::MAX], b"abc"), 8),
            (note(1, [2, 2, 5], b"abc"), 7), (note(1, [2, 2, 5], b"abc"), 9), (note(u32::MAX, [2, 2, 5], b"abc"), 8), (vec![1, 0], 0), (vec![], 0),
        ] {
            assert_eq!(with_far(&bytes, raw), None, "{bytes:?}");
        }
    }
}
