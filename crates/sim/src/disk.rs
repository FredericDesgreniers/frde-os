//! A disk that behaves as badly as real ones are allowed to.
use crate::Rng;
use fos_log::{history::content_at, BlockDevice, IoError, BLOCK};
use std::collections::{BTreeMap, BTreeSet};

const SECTOR: usize = 512;

#[derive(Clone, Debug)]
pub struct SimDisk {
    blocks: u64,
    /// What survives a power cut, by sector. Missing sectors read as zero.
    media: BTreeMap<u64, [u8; SECTOR]>,
    /// Writes since the last flush, in order.
    cache: Vec<(u64, [u8; SECTOR])>,
    /// Sectors in the last write.
    latest: usize,
    /// Cut power when this many more write/flush operations have started.
    pub crash_in: Option<u64>,
    pub crashed: bool,
    /// Chance, out of 1000, that an operation fails without a crash.
    pub io_error_permille: u64,
    /// Chance, out of 1000, that a read fails, and works the next time.
    pub read_error_permille: u64,
    /// Blocks that can be neither read nor written.
    pub broken: Vec<u64>,
    /// Blocks that can be read, but not written.
    pub stuck: Vec<u64>,
    /// Writes that failed because of that.
    pub refused: u64,
    pub ops: u64,
    /// Blocks that a power cut may have broken, until they're written again.
    torn: BTreeSet<u64>,
    pub rng: Rng,
}

impl SimDisk {
    pub fn new(blocks: u64, seed: u64) -> Self {
        SimDisk {
            blocks,
            media: BTreeMap::new(),
            cache: Vec::new(),
            latest: 0,
            crash_in: None,
            crashed: false,
            io_error_permille: 0,
            read_error_permille: 0,
            broken: Vec::new(),
            stuck: Vec::new(),
            refused: 0,
            ops: 0,
            torn: BTreeSet::new(),
            rng: Rng::new(seed),
        }
    }

    /// Cut the power. All writes landed, or all except the last one.
    pub fn cut_in_order(&mut self, lost: bool) {
        let landed = self.cache.len() - if lost { self.latest.min(self.cache.len()) } else { 0 };
        self.media.extend(self.cache.drain(..).take(landed));
        self.crashed = false;
        self.crash_in = None;
    }

    /// Cut the power. Each unflushed sector independently survives, is lost, or
    /// is left as garbage. Then power comes back.
    pub fn power_cycle(&mut self) {
        let keep = self.rng.below(101); // from "nothing landed" to "everything did"
        for (s, data) in std::mem::take(&mut self.cache) {
            if self.rng.below(100) < keep {
                self.media.insert(s, data);
                continue;
            }
            self.torn.insert(s / (BLOCK / SECTOR) as u64);
            if self.rng.below(50) == 0 {
                let mut junk = [0u8; SECTOR];
                junk.iter_mut().for_each(|b| *b = self.rng.next() as u8);
                self.media.insert(s, junk);
            }
        }
        self.crashed = false;
        self.crash_in = None;
    }

    /// Whether a power cut may have broken something close to a block. A record is at
    /// most this long.
    pub fn torn_near(&self, block: u64) -> bool {
        const RECORD: u64 = 80;
        self.torn.range(block.saturating_sub(RECORD)..=block + RECORD).next().is_some()
    }

    /// Flip one bit in a stored block, as failing media would.
    pub fn rot(&mut self, block: u64) {
        let byte = self.rng.below(BLOCK as u64);
        self.rot_at(block, byte as usize);
    }

    pub fn rot_at(&mut self, block: u64, byte: usize) {
        let sector = block * (BLOCK / SECTOR) as u64 + (byte / SECTOR) as u64;
        let bit = self.rng.below(8);
        self.media.entry(sector).or_insert([0; SECTOR])[byte % SECTOR] ^= 1 << bit;
    }

    pub fn block(&mut self, block: u64) -> Vec<u8> {
        let mut b = vec![0; BLOCK];
        self.read(block, &mut b).expect("a working disk");
        b
    }

    /// Whether some text can still be found anywhere, also inside packed history.
    pub fn holds(&mut self, text: &str) -> bool {
        let text = text.as_bytes();
        assert!(!text.is_empty() && !text.contains(&0), "what was never written is full of zeros");
        // Looking at one byte first is many times faster, and this reads whole disks.
        let has = |b: &[u8]| b.windows(text.len()).any(|w| w[0] == text[0] && w == text);
        assert!(!self.crashed && self.broken.is_empty() && self.read_error_permille == 0, "a working disk");
        // Most of a disk was never written, so it's only zeros. Filling in the rest is much
        // quicker than going through all of it, and so is emptying it for the next time.
        thread_local!(static EMPTY: std::cell::Cell<Vec<u8>> = const { std::cell::Cell::new(vec![]) });
        let mut all = EMPTY.take();
        all.resize(all.len().max(self.blocks as usize * BLOCK), 0);
        let end = self.blocks as usize * BLOCK;
        let written: BTreeMap<usize, &[u8; SECTOR]> = self.media.iter().chain(self.cache.iter().map(|(s, d)| (s, d))).map(|(s, d)| (*s as usize * SECTOR, d)).collect();
        written.iter().for_each(|(at, data)| all[*at..at + SECTOR].copy_from_slice(*data));
        let mut parts: Vec<std::ops::Range<usize>> = vec![];
        for at in written.keys() {
            match parts.last_mut() {
                Some(p) if p.end == *at => p.end += SECTOR,
                _ => parts.push(*at..at + SECTOR),
            }
        }
        let found = parts.into_iter().any(|p| has(&all[p]))
            || written.keys().filter(|at| at.is_multiple_of(BLOCK)).filter_map(|at| content_at(&all[*at..end])).any(|content| has(&content));
        written.keys().for_each(|at| all[*at..at + SECTOR].fill(0));
        EMPTY.set(all);
        found
    }

    fn has_any(blocks: &[u64], block: u64, buf: &[u8]) -> bool {
        blocks.iter().any(|b| (block..block + (buf.len() / BLOCK) as u64).contains(b))
    }

    fn op(&mut self) -> Result<(), IoError> {
        if self.crashed {
            return Err(IoError);
        }
        self.ops += 1;
        if let Some(n) = &mut self.crash_in {
            if *n == 0 {
                self.crashed = true;
                return Err(IoError);
            }
            *n -= 1;
        }
        if self.io_error_permille > 0 && self.rng.below(1000) < self.io_error_permille {
            return Err(IoError);
        }
        Ok(())
    }
}

impl BlockDevice for SimDisk {
    fn blocks(&self) -> u64 {
        self.blocks
    }
    fn read(&mut self, block: u64, buf: &mut [u8]) -> Result<(), IoError> {
        if self.crashed || Self::has_any(&self.broken, block, buf) || (self.read_error_permille > 0 && self.rng.below(1000) < self.read_error_permille) {
            return Err(IoError);
        }
        assert!(buf.len().is_multiple_of(BLOCK) && block + (buf.len() / BLOCK) as u64 <= self.blocks, "read out of range");
        let first = block * (BLOCK / SECTOR) as u64;
        let last = first + (buf.len() / SECTOR) as u64;
        buf.fill(0);
        for (s, data) in self.media.range(first..last) {
            let at = (s - first) as usize * SECTOR;
            buf[at..at + SECTOR].copy_from_slice(data);
        }
        for (s, data) in &self.cache {
            if (first..last).contains(s) {
                let at = (s - first) as usize * SECTOR;
                buf[at..at + SECTOR].copy_from_slice(data);
            }
        }
        Ok(())
    }
    fn write(&mut self, block: u64, buf: &[u8]) -> Result<(), IoError> {
        assert!(buf.len().is_multiple_of(BLOCK) && block + (buf.len() / BLOCK) as u64 <= self.blocks, "write out of range");
        let was_up = !self.crashed;
        if Self::has_any(&self.broken, block, buf) || Self::has_any(&self.stuck, block, buf) {
            self.refused += 1;
            return Err(IoError);
        }
        let result = self.op();
        // Power can fail partway through a write, so the sectors are in flight either way.
        if was_up {
            self.latest = buf.len() / SECTOR;
            let first = block * (BLOCK / SECTOR) as u64;
            for (i, c) in buf.chunks(SECTOR).enumerate() {
                self.cache.push((first + i as u64, c.try_into().unwrap()));
            }
        }
        result
    }
    fn flush(&mut self) -> Result<(), IoError> {
        self.op()?;
        for (s, d) in std::mem::take(&mut self.cache) {
            // Whole blocks are written.
            self.torn.remove(&(s / (BLOCK / SECTOR) as u64));
            self.media.insert(s, d);
        }
        Ok(())
    }
}
