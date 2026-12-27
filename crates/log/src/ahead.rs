//! Reads ahead when blocks are read one after another, as when starting up.
use crate::{BlockDevice, IoError, BLOCK};
use alloc::{vec, vec::Vec};

const BLOCKS: u64 = 64;

#[derive(Debug)]
pub struct Ahead<D> {
    dev: D,
    /// Where each piece starts, and its content. One for each mirror.
    pieces: [(u64, Vec<u8>); 2],
    /// The latest single blocks that weren't in there.
    missed: [u64; 2],
    turn: usize,
}

impl<D: BlockDevice> Ahead<D> {
    pub fn new(dev: D) -> Self {
        Ahead { dev, pieces: Default::default(), missed: [u64::MAX - 1; 2], turn: 0 }
    }
    pub fn into_inner(self) -> D {
        self.dev
    }
    /// The device itself. Whoever has it may change it.
    pub fn inner(&mut self) -> &mut D {
        self.forget();
        &mut self.dev
    }
    fn forget(&mut self) {
        self.pieces = Default::default();
    }
}

impl<D: BlockDevice> BlockDevice for Ahead<D> {
    fn blocks(&self) -> u64 {
        self.dev.blocks()
    }
    fn read(&mut self, block: u64, buf: &mut [u8]) -> Result<(), IoError> {
        for (start, data) in &self.pieces {
            let from = block.wrapping_sub(*start).saturating_mul(BLOCK as u64) as usize;
            if let Some(found) = from.checked_add(buf.len()).and_then(|to| data.get(from..to)) {
                buf.copy_from_slice(found);
                return Ok(());
            }
        }
        if buf.len() == BLOCK {
            self.turn ^= 1;
            if let Some(i) = self.missed.iter().position(|m| m + 1 == block) {
                let n = BLOCKS.min(self.blocks().saturating_sub(block));
                let mut data = vec![0u8; n as usize * BLOCK];
                // If one block in there can't be read, the others still count.
                if n > 0 && self.dev.read(block, &mut data).is_ok() {
                    buf.copy_from_slice(&data[..BLOCK]);
                    self.pieces[i] = (block, data);
                    self.missed[i] = block + n - 1;
                    return Ok(());
                }
                self.missed[i] = block;
            } else {
                self.missed[self.turn] = block;
            }
        }
        self.dev.read(block, buf)
    }
    fn write(&mut self, block: u64, buf: &[u8]) -> Result<(), IoError> {
        let n = (buf.len() / BLOCK) as u64;
        for (start, data) in &mut self.pieces {
            if block < *start + (data.len() / BLOCK) as u64 && *start < block + n {
                *data = Vec::new();
            }
        }
        self.dev.write(block, buf)
    }
    fn flush(&mut self) -> Result<(), IoError> {
        self.dev.flush()
    }
}
