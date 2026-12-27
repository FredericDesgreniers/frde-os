//! A disk that remembers which parts of it were ever written.
//!
//! The log looks through all of its disk when it opens. Where each read takes
//! long, such as in a browser, that adds up, and nearly all of them find zeros.
//! This keeps a map of what was written, in a block before the rest, and answers for
//! the other parts itself.
//!
//! A part gets on the map, and the map on the disk, before anything is written
//! there. So the map may say too much after a power cut, but never too little.
use crate::{crc32c, BlockDevice, IoError, BLOCK};
use alloc::vec;

/// Blocks in a part: what the log reads at once.
const PART: u64 = 64;
/// The map fits in one sector, which a disk writes whole or not at all.
const MAP: usize = 500;
const MAGIC: &[u8; 8] = b"FRDEMAP1";

pub struct Sparse<D> {
    dev: D,
    written: [u8; MAP],
}

impl<D: BlockDevice> Sparse<D> {
    /// `new` is for a disk that certainly holds nothing but zeros.
    pub fn open(mut dev: D, new: bool) -> Self {
        assert!(dev.blocks().div_ceil(PART) <= MAP as u64 * 8, "too large for the map");
        if new {
            return Sparse { dev, written: [0; MAP] };
        }
        let mut b = [0; BLOCK];
        if dev.read(0, &mut b).is_ok() && b == Self::block(b[8..8 + MAP].try_into().unwrap()) {
            let written = b[8..8 + MAP].try_into().unwrap();
            return Sparse { dev, written };
        }
        // The map is damaged, or the first write never finished. Look at everything once.
        let mut s = Sparse { dev, written: [0; MAP] };
        let mut found = [0; MAP];
        let mut buf = vec![0; PART as usize * BLOCK];
        for part in 0..s.blocks().div_ceil(PART) {
            let buf = &mut buf[..PART.min(s.blocks() - part * PART) as usize * BLOCK];
            // What can't be read now may hold something.
            if s.dev.read(1 + part * PART, buf).is_err() || buf.iter().any(|b| *b != 0) {
                found[part as usize / 8] |= 1 << (part % 8);
            }
        }
        // If this fails, we look again the next time. It may be on the disk all
        // the same, so from here on every other part has to be added to it first.
        let _ = s.save(found);
        s.written = found;
        s
    }

    pub fn into_device(self) -> D {
        self.dev
    }

    fn block(written: [u8; MAP]) -> [u8; BLOCK] {
        let mut b = [0; BLOCK];
        b[..8].copy_from_slice(MAGIC);
        b[8..8 + MAP].copy_from_slice(&written);
        let crc = crc32c(0, &b[..8 + MAP]);
        b[8 + MAP..12 + MAP].copy_from_slice(&crc.to_le_bytes());
        b
    }

    fn save(&mut self, written: [u8; MAP]) -> Result<(), IoError> {
        self.dev.write(0, &Self::block(written))?;
        self.dev.flush()?;
        self.written = written;
        Ok(())
    }

    fn has(&self, part: u64) -> bool {
        self.written[part as usize / 8] >> (part % 8) & 1 == 1
    }
}

/// The pieces of `len` bytes from `block` on, each in one part: its part, its
/// first block, and which of the bytes.
fn pieces(block: u64, len: usize) -> impl Iterator<Item = (u64, u64, core::ops::Range<usize>)> {
    let end = block + (len / BLOCK) as u64;
    let mut at = block;
    core::iter::from_fn(move || {
        let (from, part) = (at, at / PART);
        at = end.min((part + 1) * PART);
        let byte = |b: u64| (b - block) as usize * BLOCK;
        (from < end).then(|| (part, from, byte(from)..byte(at)))
    })
}

impl<D: BlockDevice> BlockDevice for Sparse<D> {
    fn blocks(&self) -> u64 {
        self.dev.blocks().saturating_sub(1)
    }
    fn read(&mut self, block: u64, buf: &mut [u8]) -> Result<(), IoError> {
        for (part, from, bytes) in pieces(block, buf.len()) {
            if self.has(part) {
                self.dev.read(1 + from, &mut buf[bytes])?;
            } else {
                buf[bytes].fill(0);
            }
        }
        Ok(())
    }
    fn write(&mut self, block: u64, buf: &[u8]) -> Result<(), IoError> {
        let mut written = self.written;
        for (part, ..) in pieces(block, buf.len()) {
            written[part as usize / 8] |= 1 << (part % 8);
        }
        if written != self.written {
            // Setting up a disk clears what it already knows to be clear.
            if buf.iter().all(|b| *b == 0) && pieces(block, buf.len()).all(|(part, ..)| !self.has(part)) {
                return Ok(());
            }
            self.save(written)?;
        }
        self.dev.write(1 + block, buf)
    }
    fn flush(&mut self) -> Result<(), IoError> {
        self.dev.flush()
    }
}
