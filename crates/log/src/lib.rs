//! Durable, crash-safe event log that keeps its history.
//!
//! The device is split into two mirrors with the same content:
//!
//! ```text
//! | layout | area 0 | area 1 | recent ring | older ring | oldest ring |
//! ```
//!
//! One area is live. It starts with a snapshot record, followed by batches of
//! events. Every record starts on its own block, so writing one can never tear
//! an older one. Each record goes to both mirrors before a single flush, and
//! only after that flush is it acknowledged.
//!
//! A checkpoint writes a snapshot with the next generation number to the other
//! area. The live area is simply the one with the newest valid snapshot. It can
//! be written in pieces while events keep arriving: those are carried over, and
//! the snapshot's first block, written last, makes it all count at once.
//!
//! The area that was live before then moves to the [`history`] rings. Until that
//! is recorded as done it isn't touched, so a crash only means doing it again.
//!
//! Recovery distinguishes a torn tail (normal after a crash, never
//! acknowledged) from damage to acknowledged data. It repairs damage from the
//! other mirror, and refuses to open when both copies are bad. Damaged history
//! never stops the log from opening: only that part of the past is gone.
//!
//! Owns: what is on disk: the layout, checksums, mirrors, repair, and when something counts as saved.
//! Never: knows what an event means, or which device it is on.
//! Instead: meaning goes in `harness`, drivers in `kernel`.
//! Distrusts: every byte it reads from the disk.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;
mod sparse;

mod ahead;
pub mod history;
pub mod old;
mod pack;

use ahead::Ahead;
use alloc::{vec, vec::Vec};
pub use pack::{Packed, Packer};
use history::{Heads, History, TIERS};

pub use sparse::Sparse;

pub const BLOCK: usize = 4096;
const HEADER: usize = 64;
const MAGIC: &[u8; 8] = b"FRDELOG2";
const LAYOUT_MAGIC: &[u8; 8] = b"FRDEDISK";
const KIND_SNAPSHOT: u32 = 1;
const KIND_BATCH: u32 = 2;
/// Where the history rings begin and end from now on.
const KIND_HISTORY: u32 = 3;
/// Events that arrived while a snapshot was written. Also in the area before,
/// so unlike a batch it proves nothing about this area.
const KIND_CARRIED: u32 = 4;
const SCAN_BLOCKS: u64 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IoError;

/// A device addressed in [`BLOCK`]-sized blocks. Writes may be cached and
/// reordered by the device until `flush` returns.
pub trait BlockDevice {
    fn blocks(&self) -> u64;
    fn read(&mut self, block: u64, buf: &mut [u8]) -> Result<(), IoError>;
    fn write(&mut self, block: u64, buf: &[u8]) -> Result<(), IoError>;
    fn flush(&mut self) -> Result<(), IoError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenError {
    /// Nothing here yet: safe to format.
    Blank,
    /// The device holds something that isn't ours. Never format this silently.
    Foreign,
    /// It is ours, from a version with another layout.
    Old,
    /// Acknowledged data is damaged in both mirrors.
    Corrupt { seq: u64 },
    TooSmall,
    Io,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppendError {
    /// Doesn't fit in the live area. Make a checkpoint. The log is still usable.
    Full,
    /// The device failed, so what reached it is unknown. Reopen the log.
    Failed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Report {
    /// Records whose bad copy was rewritten from the good one.
    pub repaired: u32,
    /// An unacknowledged partial write was discarded.
    pub torn_tail: bool,
}

#[derive(Debug)]
pub struct Opened<D> {
    pub log: Log<D>,
    pub snapshot: Vec<u8>,
    pub events: Vec<Vec<u8>>,
    pub report: Report,
}

/// A checkpoint being written.
#[derive(Debug)]
struct Writing {
    /// The sequence number of the first event that isn't in the snapshot.
    seq: u64,
    /// The first block, kept back until the end.
    first: Vec<u8>,
    /// Bytes for the next block.
    rest: Vec<u8>,
    /// Next block to write, relative to the area.
    offset: u64,
    len: usize,
    crc: u32,
    carried: Vec<Vec<u8>>,
    /// Where history is, according to this snapshot.
    heads: Heads,
}

#[derive(Debug)]
pub struct Log<D> {
    dev: Ahead<D>,
    layout: Layout,
    salt: u64,
    gen: u64,
    area: u64,
    /// Next free block, relative to the live area.
    tail: u64,
    /// Records in the live area so far.
    n: u32,
    /// Sequence number after the live snapshot.
    base: u64,
    next_seq: u64,
    chain: u32,
    writing: Option<Writing>,
    /// Events that went from memory straight into the live snapshot.
    extra: Vec<Vec<u8>>,
    history: History,
    /// The other area has been overwritten in part.
    spoiled: bool,
    failed: bool,
    /// The areas that may have something in one mirror that the other has replaced, until
    /// that is mended, or cleared once the area is spare.
    one_sided: [bool; 2],
    /// How far that has come.
    mending: Option<Cursor>,
}

#[derive(Clone, Copy, Debug)]
struct Header {
    kind: u32,
    salt: u64,
    gen: u64,
    /// Sequence number of the first event (batch) or the next event (others).
    seq: u64,
    count: u32,
    len: u32,
    chain: u32,
    payload_crc: u32,
    /// Position among the records of this area.
    n: u32,
    crc: u32,
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    b.get(i..i + 4).and_then(|b| b.try_into().ok()).map_or(0, u32::from_le_bytes)
}
fn u64_at(b: &[u8], i: usize) -> u64 {
    b.get(i..i + 8).and_then(|b| b.try_into().ok()).map_or(0, u64::from_le_bytes)
}

impl Header {
    fn encode(&mut self) -> [u8; HEADER] {
        let mut b = [0u8; HEADER];
        b[..8].copy_from_slice(MAGIC);
        b[8..12].copy_from_slice(&self.kind.to_le_bytes());
        b[12..20].copy_from_slice(&self.salt.to_le_bytes());
        b[20..28].copy_from_slice(&self.gen.to_le_bytes());
        b[28..36].copy_from_slice(&self.seq.to_le_bytes());
        b[36..40].copy_from_slice(&self.count.to_le_bytes());
        b[40..44].copy_from_slice(&self.len.to_le_bytes());
        b[44..48].copy_from_slice(&self.chain.to_le_bytes());
        b[48..52].copy_from_slice(&self.payload_crc.to_le_bytes());
        b[52..56].copy_from_slice(&self.n.to_le_bytes());
        self.crc = crc32c(0, &b[..HEADER - 4]);
        b[HEADER - 4..].copy_from_slice(&self.crc.to_le_bytes());
        b
    }

    fn decode(b: &[u8]) -> Option<Header> {
        if b.len() < HEADER || &b[..8] != MAGIC || crc32c(0, &b[..HEADER - 4]) != u32_at(b, 60) {
            return None;
        }
        Some(Header {
            kind: u32_at(b, 8),
            salt: u64_at(b, 12),
            gen: u64_at(b, 20),
            seq: u64_at(b, 28),
            count: u32_at(b, 36),
            len: u32_at(b, 40),
            chain: u32_at(b, 44),
            payload_crc: u32_at(b, 48),
            n: u32_at(b, 52),
            crc: u32_at(b, 60),
        })
    }

    fn blocks(&self) -> u64 {
        blocks_for(self.len as usize)
    }
}

fn blocks_for(payload: usize) -> u64 {
    (HEADER + payload).div_ceil(BLOCK) as u64
}

/// Where everything is. Chosen when a disk is set up, and kept from then on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Layout {
    mirror: u64,
    area: u64,
    tiers: [u64; TIERS],
}

impl Layout {
    /// The layout for a new disk of this size.
    fn new(blocks: u64) -> Result<Layout, OpenError> {
        let mirror = blocks / 2;
        // Big enough for the whole present, but no bigger: starting up reads all of it.
        let area = if mirror < 16 << 10 { mirror.saturating_sub(1) / 4 } else { (mirror / 8).clamp(4 << 10, 8 << 10) };
        if area < 6 {
            return Err(OpenError::TooSmall);
        }
        let left = mirror - 1 - 2 * area;
        Ok(Layout { mirror, area, tiers: [left / 2, left / 4, left / 4] })
    }

    /// Blocks that only notes about history may use, so that an area can always be left.
    fn reserve(&self) -> u64 {
        (self.area / 64).clamp(2, 64)
    }

    /// A block of an area.
    fn at(&self, mirror: u64, area: u64, offset: u64) -> u64 {
        mirror * self.mirror + 1 + area * self.area + offset
    }

    /// The first block of a history ring in the first mirror.
    fn ring(&self, tier: usize) -> u64 {
        1 + 2 * self.area + self.tiers[..tier].iter().sum::<u64>()
    }

    fn encode(&self, salt: u64) -> Vec<u8> {
        let mut b = vec![0u8; BLOCK];
        b[..8].copy_from_slice(LAYOUT_MAGIC);
        for (i, v) in [salt, self.mirror, self.area].iter().chain(&self.tiers).enumerate() {
            b[8 + i * 8..16 + i * 8].copy_from_slice(&v.to_le_bytes());
        }
        let crc = crc32c(0, &b[..BLOCK - 4]);
        b[BLOCK - 4..].copy_from_slice(&crc.to_le_bytes());
        b
    }

    fn decode(b: &[u8], blocks: u64) -> Option<Layout> {
        if !b.starts_with(LAYOUT_MAGIC) || crc32c(0, &b[..BLOCK - 4]) != u32_at(b, BLOCK - 4) {
            return None;
        }
        let v = |i: usize| u64_at(b, 16 + i * 8);
        let l = Layout { mirror: v(0), area: v(1), tiers: core::array::from_fn(|t| v(2 + t)) };
        let used = l.tiers.iter().try_fold(l.area.checked_mul(2)?.checked_add(1)?, |a, t| a.checked_add(*t))?;
        (l.area >= 6 && used <= l.mirror && l.mirror.checked_mul(2)? <= blocks).then_some(l)
    }
}

#[derive(Debug)]
struct Record {
    header: Header,
    raw: Vec<u8>,
    good: [bool; 2],
}

impl Record {
    fn payload(&self) -> &[u8] {
        &self.raw[HEADER..HEADER + self.header.len as usize]
    }
}

/// Read one record, taking whichever mirror holds a valid copy.
/// `Ok(None)` means neither copy is valid; an I/O error is only reported when
/// it could be hiding a valid copy.
fn read_record<D: BlockDevice>(
    dev: &mut D,
    layout: &Layout,
    area: u64,
    offset: u64,
    accept: impl Fn(&Header) -> bool,
) -> Result<Option<Record>, OpenError> {
    let mut found: Option<Record> = None;
    let mut io_failed = false;
    for mirror in 0..2u64 {
        let mut raw = vec![0u8; BLOCK];
        if dev.read(layout.at(mirror, area, offset), &mut raw).is_err() {
            io_failed = true;
            continue;
        }
        let Some(header) = Header::decode(&raw) else { continue };
        if !accept(&header) || header.blocks() > layout.area - offset {
            continue;
        }
        let total = header.blocks() as usize * BLOCK;
        if total > BLOCK {
            raw.resize(total, 0);
            if dev.read(layout.at(mirror, area, offset + 1), &mut raw[BLOCK..]).is_err() {
                io_failed = true;
                continue;
            }
        }
        if crc32c(0, &raw[HEADER..HEADER + header.len as usize]) != header.payload_crc {
            continue;
        }
        let clean = clear_rest(&mut raw, HEADER + header.len as usize);
        match &mut found {
            None => {
                let mut good = [false; 2];
                good[mirror as usize] = clean;
                found = Some(Record { header, raw, good });
            }
            Some(first) => first.good[1] = clean && first.header.crc == header.crc,
        }
    }
    if found.is_none() && io_failed {
        return Err(OpenError::Io);
    }
    Ok(found)
}

/// Clear what comes after a record in its last block. When the power fails during
/// a write, the record can be whole while older data is still behind it. False if
/// there was any, so that the copy on disk must be written again.
fn clear_rest(raw: &mut [u8], end: usize) -> bool {
    let clean = raw[end..].iter().all(|x| *x == 0);
    raw[end..].fill(0);
    clean
}

/// Look for any intact record header matching `hit` from `offset` onwards.
fn scan<D: BlockDevice>(
    dev: &mut D,
    layout: &Layout,
    area: u64,
    offset: u64,
    hit: impl Fn(&Header) -> bool,
) -> Result<Option<Header>, OpenError> {
    let mut buf = vec![0u8; SCAN_BLOCKS as usize * BLOCK];
    for mirror in 0..2 {
        let mut at = offset;
        while at < layout.area {
            let n = SCAN_BLOCKS.min(layout.area - at) as usize;
            let chunk = &mut buf[..n * BLOCK];
            dev.read(layout.at(mirror, area, at), chunk).map_err(|_| OpenError::Io)?;
            if let Some(h) = chunk.chunks(BLOCK).filter_map(Header::decode).find(|h| hit(h)) {
                return Ok(Some(h));
            }
            at += n as u64;
        }
    }
    Ok(None)
}

fn join<E: AsRef<[u8]>>(events: &[E]) -> Vec<u8> {
    let mut out = Vec::with_capacity(events.iter().map(|e| e.as_ref().len() + 4).sum());
    for e in events {
        let e = e.as_ref();
        out.extend_from_slice(&(e.len() as u32).to_le_bytes());
        out.extend_from_slice(e);
    }
    out
}

fn split(mut body: &[u8], count: u32) -> Option<Vec<Vec<u8>>> {
    let mut out = vec![];
    for _ in 0..count {
        let (len, rest) = body.split_first_chunk::<4>()?;
        let len = u32::from_le_bytes(*len) as usize;
        out.push(rest.get(..len)?.to_vec());
        body = &rest[len..];
    }
    Some(out)
}

/// A snapshot's payload starts with where history is, and events that were
/// never in an area.
fn prologue(history: &History, extra: &[Vec<u8>]) -> Vec<u8> {
    let mut out = history.encode().to_vec();
    let events = join(extra);
    out.extend_from_slice(&(extra.len() as u32).to_le_bytes());
    out.extend_from_slice(&(events.len() as u32).to_le_bytes());
    out.extend_from_slice(&events);
    out
}
type Prologue<'a> = (History, Vec<Vec<u8>>, &'a [u8]);
fn split_prologue(payload: &[u8]) -> Option<Prologue<'_>> {
    let history = History::decode(payload.get(..history::HEADS)?);
    let rest = &payload[history::HEADS..];
    let (count, len) = (u32_at(rest, 0), u32_at(rest, 4) as usize);
    let rest = rest.get(8..)?;
    Some((history, split(rest.get(..len)?, count)?, &rest[len..]))
}

/// A place in an area while reading it from the start.
#[derive(Clone, Debug)]
pub struct Cursor {
    area: u64,
    gen: u64,
    offset: u64,
    n: u32,
    chain: u32,
    /// The next event's number.
    pub seq: u64,
    /// Where to stop.
    end: u64,
}

/// What was found in an area.
#[derive(Debug, PartialEq, Eq)]
pub enum Piece {
    /// The state before event `seq`.
    Snapshot { seq: u64, bytes: Vec<u8> },
    Events { first: u64, events: Vec<Vec<u8>> },
    /// This part of the area can't be read.
    Damaged,
}

impl<D: BlockDevice> Log<D> {
    /// Create an empty log. Only call this on a device reported as
    /// [`OpenError::Blank`], or one the user has agreed to erase.
    pub fn format(dev: D, salt: u64, snapshot: &[u8]) -> Result<Self, AppendError> {
        Self::format_at(dev, salt, snapshot, 1)
    }

    /// Like `format`, for a snapshot of what happened before event number `first`.
    pub fn format_at(mut dev: D, salt: u64, snapshot: &[u8], first: u64) -> Result<Self, AppendError> {
        let layout = Layout::new(dev.blocks()).map_err(|_| AppendError::Full)?;
        // Clear old headers so data from a previous log can't look current.
        let zero = vec![0u8; BLOCK];
        for mirror in 0..2 {
            dev.write(mirror * layout.mirror, &zero).map_err(|_| AppendError::Failed)?;
            for area in 0..2 {
                dev.write(layout.at(mirror, area, 0), &zero).map_err(|_| AppendError::Failed)?;
            }
        }
        dev.flush().map_err(|_| AppendError::Failed)?;
        let raw = layout.encode(salt);
        for mirror in 0..2 {
            dev.write(mirror * layout.mirror, &raw).map_err(|_| AppendError::Failed)?;
        }
        let history = History::new(salt, first - 1);
        let dev = Ahead::new(dev);
        let mut log = Log {
            dev, layout, salt, gen: 0, area: 1, tail: 0, n: 0, base: first, next_seq: first, chain: 0,
            writing: None, extra: vec![], history, spoiled: false, failed: false, one_sided: [false; 2], mending: None,
        };
        log.checkpoint(snapshot, &[])?;
        Ok(log)
    }

    pub fn open(dev: D) -> Result<Opened<D>, (OpenError, D)> {
        let mut dev = Ahead::new(dev);
        match recover(&mut dev) {
            Ok(r) => {
                let history = r.history;
                let log = Log {
                    dev, layout: r.layout, salt: r.salt, gen: r.at.gen, area: r.at.area, tail: r.at.offset, n: r.at.n,
                    base: r.base, next_seq: r.at.seq, chain: r.at.chain, writing: None, extra: r.extra, history, spoiled: false, failed: false, one_sided: r.one_sided, mending: None,
                };
                Ok(Opened { log, snapshot: r.snapshot, events: r.events, report: r.report })
            }
            Err(e) => Err((e, dev.into_inner())),
        }
    }

    /// Append events as one atomic batch. When this returns `Ok`, they are durable.
    /// Returns the sequence number of the first one.
    pub fn append<E: AsRef<[u8]>>(&mut self, events: &[E]) -> Result<u64, AppendError> {
        if self.failed {
            return Err(AppendError::Failed);
        }
        let first = self.next_seq;
        if events.is_empty() {
            return Ok(first);
        }
        let payload = join(events);
        if blocks_for(payload.len()) + self.layout.reserve() > self.layout.area.saturating_sub(self.tail) {
            return Err(AppendError::Full);
        }
        self.add(KIND_BATCH, events.len() as u32, &payload)?;
        self.next_seq += events.len() as u64;
        if let Some(w) = &mut self.writing {
            w.carried.extend(events.iter().map(|e| e.as_ref().to_vec()));
        }
        Ok(first)
    }

    /// Write the next record of the live area.
    fn add(&mut self, kind: u32, count: u32, payload: &[u8]) -> Result<(), AppendError> {
        if blocks_for(payload.len()) > self.layout.area.saturating_sub(self.tail) {
            return Err(AppendError::Full);
        }
        let header = self.header(kind, self.gen, self.next_seq, count, payload, self.chain, self.n);
        let (blocks, crc) = self.write_record(self.area, self.tail, header, payload)?;
        self.flush()?;
        self.tail += blocks;
        self.n += 1;
        self.chain = crc;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn header(&self, kind: u32, gen: u64, seq: u64, count: u32, payload: &[u8], chain: u32, n: u32) -> Header {
        let payload_crc = crc32c(0, payload);
        Header { kind, salt: self.salt, gen, seq, count, len: payload.len() as u32, chain, payload_crc, n, crc: 0 }
    }

    fn write_record(&mut self, area: u64, offset: u64, mut header: Header, payload: &[u8]) -> Result<(u64, u32), AppendError> {
        let blocks = blocks_for(payload.len());
        let mut raw = vec![0u8; blocks as usize * BLOCK];
        raw[..HEADER].copy_from_slice(&header.encode());
        raw[HEADER..HEADER + payload.len()].copy_from_slice(payload);
        self.put(self.layout.at(0, area, offset), &raw)?;
        Ok((blocks, header.crc))
    }

    /// Whether one mirror may still have what the other has replaced, outside of history.
    pub fn one_sided(&self) -> bool {
        self.one_sided != [false; 2]
    }

    /// Make both mirrors of the live area the same again if a write has failed, a record at a
    /// time. True when there's no more to do, also if a block is still broken.
    pub fn mend(&mut self) -> Result<bool, AppendError> {
        if self.failed {
            return Err(AppendError::Failed);
        }
        if !self.one_sided[self.area as usize] {
            return Ok(true);
        }
        let mut at = self.mending.take().unwrap_or(Cursor { area: self.area, gen: self.gen, offset: 0, n: 0, chain: 0, seq: 0, end: 0 });
        let start = at.offset;
        let rec = if start == 0 {
            let (salt, gen) = (self.salt, self.gen);
            let rec = read_record(&mut self.dev, &self.layout, self.area, 0, |h| h.kind == KIND_SNAPSHOT && h.gen == gen && h.salt == salt);
            if let Ok(Some(r)) = &rec {
                (at.offset, at.n, at.chain, at.seq) = (r.header.blocks(), 1, r.header.crc, r.header.seq);
            }
            rec
        } else {
            next(&mut self.dev, &self.layout, self.salt, &mut at)
        };
        // If neither copy can be read, that's for the next start to say.
        let Ok(Some(rec)) = rec else { return Ok(true) };
        if !repair(&mut self.dev, &self.layout, self.area, start, &rec, &mut Report::default()) {
            return Ok(true);
        }
        self.flush()?;
        if at.offset < self.tail {
            self.mending = Some(at);
            return Ok(false);
        }
        self.one_sided[self.area as usize] = false;
        Ok(true)
    }

    /// Write to both mirrors. One bad mirror is survivable and is repaired on the next open.
    fn put(&mut self, block: u64, raw: &[u8]) -> Result<(), AppendError> {
        let mirror = self.layout.mirror;
        let ok = (0..2).filter(|m| self.dev.write(block + m * mirror, raw).is_ok()).count();
        self.failed |= ok == 0;
        // After the areas comes history.
        match self.one_sided.get_mut((block.saturating_sub(1) / self.layout.area) as usize) {
            Some(area) => *area |= ok == 1,
            None => self.history.missed += (ok == 1) as u64,
        }
        if ok == 0 { Err(AppendError::Failed) } else { Ok(()) }
    }

    fn flush(&mut self) -> Result<(), AppendError> {
        self.failed |= self.dev.flush().is_err();
        if self.failed { Err(AppendError::Failed) } else { Ok(()) }
    }

    // Checkpoints.

    /// Write a whole snapshot at once. `extra` are the events that it includes
    /// but that didn't fit in the live area. If they don't fit here either, only history misses them.
    pub fn checkpoint(&mut self, snapshot: &[u8], extra: &[Vec<u8>]) -> Result<(), AppendError> {
        self.abandon_checkpoint();
        let size = prologue(&self.history, extra).len() + snapshot.len();
        let fits = blocks_for(size) + self.layout.reserve() <= self.layout.area;
        self.start_checkpoint(if fits { extra } else { &[] })?;
        self.writing.iter_mut().filter(|_| !fits).for_each(|w| w.seq += extra.len() as u64);
        self.next_seq += if fits { 0 } else { extra.len() as u64 };
        self.write_checkpoint(snapshot)?;
        self.finish_checkpoint()
    }

    /// Start a snapshot of the state as it is now. Events may keep coming
    /// while it is written.
    pub fn begin_checkpoint(&mut self) -> Result<(), AppendError> {
        self.start_checkpoint(&[])
    }

    fn start_checkpoint(&mut self, extra: &[Vec<u8>]) -> Result<(), AppendError> {
        if self.failed {
            return Err(AppendError::Failed);
        }
        self.next_seq += extra.len() as u64;
        self.writing = Some(Writing {
            seq: self.next_seq, first: vec![], rest: vec![], offset: 0, len: 0, crc: 0, carried: vec![], heads: self.history.now,
        });
        // What is in the other area is in history by now, or given up.
        self.spoiled = true;
        self.history.extra = extra.to_vec();
        let start = prologue(&self.history, extra);
        self.write_checkpoint(&start)
    }

    pub fn write_checkpoint(&mut self, bytes: &[u8]) -> Result<(), AppendError> {
        if self.failed {
            return Err(AppendError::Failed);
        }
        let Some(mut w) = self.writing.take() else { return Err(AppendError::Full) };
        w.len += bytes.len();
        if blocks_for(w.len) + self.layout.reserve() > self.layout.area {
            // Too large ever to fit. The live area is as it was.
            return Err(AppendError::Full);
        }
        w.crc = crc32c(w.crc, bytes);
        let mut bytes = bytes;
        if w.first.len() < BLOCK - HEADER {
            let n = bytes.len().min(BLOCK - HEADER - w.first.len());
            w.first.extend_from_slice(&bytes[..n]);
            bytes = &bytes[n..];
            w.offset = 1;
        }
        w.rest.extend_from_slice(bytes);
        let whole = w.rest.len() / BLOCK * BLOCK;
        if whole > 0 {
            let place = self.layout.at(0, 1 - self.area, w.offset);
            self.put(place, &w.rest[..whole])?;
            w.offset += (whole / BLOCK) as u64;
            w.rest.drain(..whole);
        }
        self.writing = Some(w);
        Ok(())
    }

    /// Make the snapshot count. From now on, its area is the live one.
    pub fn finish_checkpoint(&mut self) -> Result<(), AppendError> {
        if self.failed {
            return Err(AppendError::Failed);
        }
        let Some(mut w) = self.writing.take() else { return Err(AppendError::Full) };
        let carried = join(&w.carried);
        let blocks = blocks_for(w.len);
        let more = if w.carried.is_empty() { 0 } else { blocks_for(carried.len()) };
        if blocks + more + self.layout.reserve() > self.layout.area {
            return Err(AppendError::Full);
        }
        let area = 1 - self.area;
        if !w.rest.is_empty() {
            w.rest.resize(BLOCK, 0);
            self.put(self.layout.at(0, area, w.offset), &w.rest)?;
        }
        let gen = self.gen + 1;
        let mut header = Header {
            // How many events were carried over, so that losing them can't look like a torn write.
            kind: KIND_SNAPSHOT, salt: self.salt, gen, seq: w.seq, count: w.carried.len() as u32, len: w.len as u32, chain: 0, payload_crc: w.crc, n: 0, crc: 0,
        };
        let head = header.encode();
        let mut chain = header.crc;
        let (mut tail, mut n) = (blocks, 1);
        if more > 0 {
            let h = self.header(KIND_CARRIED, gen, w.seq, w.carried.len() as u32, &carried, chain, n);
            (_, chain) = self.write_record(area, blocks, h, &carried)?;
            tail += more;
            n += 1;
        }
        // Everything it needs must be there before it counts.
        self.flush()?;
        let mut first = vec![0u8; BLOCK];
        first[..HEADER].copy_from_slice(&head);
        first[HEADER..HEADER + w.first.len()].copy_from_slice(&w.first);
        self.put(self.layout.at(0, area, 0), &first)?;
        self.flush()?;
        self.extra = core::mem::take(&mut self.history.extra);
        self.history.done = w.heads;
        (self.spoiled, self.mending) = (false, None);
        (self.area, self.gen, self.tail, self.n, self.chain, self.base) = (area, gen, tail, n, chain, w.seq);
        Ok(())
    }

    /// Forget a checkpoint that isn't finished.
    pub fn abandon_checkpoint(&mut self) {
        self.writing = None;
    }

    pub fn checkpointing(&self) -> bool {
        self.writing.is_some()
    }

    // Reading areas.

    /// Read the live area from its start.
    pub fn live(&self) -> Cursor {
        Cursor { area: self.area, gen: self.gen, offset: 0, n: 0, chain: 0, seq: 0, end: self.next_seq }
    }

    /// The area before the live one, if it still has to move to history.
    pub fn unarchived(&self) -> Option<Cursor> {
        let waiting = self.gen > 1 && !self.spoiled && self.history.through() + 1 < self.base;
        waiting.then_some(Cursor { area: 1 - self.area, gen: self.gen.saturating_sub(1), offset: 0, n: 0, chain: 0, seq: 0, end: self.base })
    }

    /// The next piece of an area, or `None` at its end.
    pub fn read(&mut self, at: &mut Cursor) -> Result<Option<Piece>, AppendError> {
        if self.failed {
            return Err(AppendError::Failed);
        }
        let fail = |_| AppendError::Failed;
        if at.offset == 0 {
            let gen = at.gen;
            let salt = self.salt;
            let rec = read_record(&mut self.dev, &self.layout, at.area, 0, |h| h.kind == KIND_SNAPSHOT && h.gen == gen && h.salt == salt).map_err(fail)?;
            let Some((rec, state)) = rec.as_ref().and_then(|r| Some((r, split_prologue(r.payload())?.2))) else {
                (at.offset, at.seq) = (self.layout.area, at.end);
                return Ok(Some(Piece::Damaged));
            };
            let bytes = state.to_vec();
            (at.offset, at.n, at.chain, at.seq) = (rec.header.blocks(), 1, rec.header.crc, rec.header.seq);
            return Ok(Some(Piece::Snapshot { seq: at.seq, bytes }));
        }
        loop {
            if at.seq >= at.end {
                return Ok(None);
            }
            let first = at.seq;
            let rec = if at.offset < self.layout.area { next(&mut self.dev, &self.layout, self.salt, at).map_err(fail)? } else { None };
            let Some(rec) = rec else {
                // What isn't in the area went into the snapshot after it.
                let from = at.end - (self.extra.len() as u64).min(at.end);
                if at.gen < self.gen && first == from {
                    at.seq = at.end;
                    return Ok(Some(Piece::Events { first, events: self.extra.clone() }));
                }
                at.seq = at.end;
                return Ok(Some(Piece::Damaged));
            };
            if rec.header.kind == KIND_HISTORY {
                continue;
            }
            let Some(mut events) = split(rec.payload(), rec.header.count) else { return Ok(Some(Piece::Damaged)) };
            events.truncate((at.end - first) as usize);
            return Ok(Some(Piece::Events { first, events }));
        }
    }

    pub fn next_seq(&self) -> u64 {
        self.next_seq
    }
    /// The first event after the live snapshot.
    pub fn base(&self) -> u64 {
        self.base
    }
    /// The first event that the live area still holds in full. It can be from
    /// before the snapshot, when a batch didn't fit and went in along with it.
    pub fn live_from(&self) -> u64 {
        self.base - self.extra.len() as u64
    }
    /// Bytes one area can hold.
    pub fn capacity_bytes(&self) -> u64 {
        self.layout.area * BLOCK as u64
    }
    pub fn generation(&self) -> u64 {
        self.gen
    }
    /// How full the live area is, in percent.
    pub fn used_percent(&self) -> u64 {
        self.tail * 100 / self.layout.area
    }
    pub fn history(&self) -> &History {
        &self.history
    }
    pub fn into_device(self) -> D {
        self.dev.into_inner()
    }
    pub fn device(&mut self) -> &mut D {
        self.dev.inner()
    }
}

struct Recovered {
    layout: Layout,
    salt: u64,
    base: u64,
    at: Cursor,
    snapshot: Vec<u8>,
    extra: Vec<Vec<u8>>,
    events: Vec<Vec<u8>>,
    history: History,
    one_sided: [bool; 2],
    report: Report,
}

fn recover<D: BlockDevice>(dev: &mut D) -> Result<Recovered, OpenError> {
    let guess = Layout::new(dev.blocks())?;
    let mut report = Report::default();
    // Without a readable layout, look where it would be on a disk of this size.
    let mut layout = None;
    let mut good = [false; 2];
    for mirror in 0..2 {
        let mut b = vec![0u8; BLOCK];
        let place = mirror * layout.unwrap_or(guess).mirror;
        dev.read(place, &mut b).map_err(|_| OpenError::Io)?;
        let found = Layout::decode(&b, dev.blocks());
        good[mirror as usize] = found.is_some();
        layout = layout.or(found);
    }
    let layout = layout.unwrap_or(guess);

    let mut best: Option<(u64, Record)> = None;
    for area in 0..2 {
        let rec = read_record(dev, &layout, area, 0, |h| h.kind == KIND_SNAPSHOT)?;
        if let Some(rec) = rec {
            if best.as_ref().is_none_or(|(_, b)| rec.header.gen > b.header.gen) {
                best = Some((area, rec));
            }
        }
    }
    let Some((area, snap)) = best else {
        return Err(classify_unopenable(dev, &layout)?);
    };
    let (salt, gen) = (snap.header.salt, snap.header.gen);

    // Batches from a newer generation mean its snapshot was acknowledged
    // and has since been destroyed. Falling back would lose events.
    let proof = |h: &Header| matches!(h.kind, KIND_BATCH | KIND_HISTORY) && h.salt == salt;
    if let Some(h) = scan(dev, &layout, 1 - area, 0, |h| proof(h) && h.gen > gen)? {
        return Err(OpenError::Corrupt { seq: h.seq });
    }

    let corrupt = OpenError::Corrupt { seq: snap.header.seq };
    let (mut history, extra, state) = split_prologue(snap.payload()).ok_or(corrupt)?;
    let snapshot = state.to_vec();
    let base = snap.header.seq;
    let mut events = Vec::new();
    let mut at = Cursor { area, gen, offset: snap.header.blocks(), n: 1, chain: snap.header.crc, seq: base, end: u64::MAX };
    for mirror in 0..2u64 {
        if !good[mirror as usize] && dev.write(mirror * layout.mirror, &layout.encode(salt)).is_ok() {
            report.repaired += 1;
        }
    }
    let mut same = repair(dev, &layout, area, 0, &snap, &mut report);
    while at.offset < layout.area {
        let start = at.offset;
        let Some(rec) = next(dev, &layout, salt, &mut at)? else { break };
        if rec.header.kind == KIND_HISTORY {
            history = History::decode(rec.payload());
        } else {
            events.extend(split(rec.payload(), rec.header.count).ok_or(OpenError::Corrupt { seq: rec.header.seq })?);
        }
        same &= repair(dev, &layout, area, start, &rec, &mut report);
    }

    // What was carried over was there before the snapshot counted.
    if snap.header.count > 0 && at.n == 1 {
        return Err(corrupt);
    }
    if at.offset < layout.area {
        // A record is only written once the one before it was acknowledged,
        // so anything later than the gap proves the gap is damage.
        let later = scan(dev, &layout, area, at.offset + 1, |h| proof(h) && h.gen == gen && h.n > at.n)?;
        if later.is_some() {
            return Err(OpenError::Corrupt { seq: at.seq });
        }
        let mut b = vec![0u8; BLOCK];
        for mirror in 0..2 {
            dev.read(layout.at(mirror, area, at.offset), &mut b).map_err(|_| OpenError::Io)?;
            report.torn_tail |= Header::decode(&b).is_some_and(|h| h.salt == salt && h.gen == gen && h.n == at.n);
        }
    }
    // The last batch may have reached the disk without being acknowledged.
    // We're about to build on it, so make sure it is durable.
    dev.flush().map_err(|_| OpenError::Io)?;
    history.salt = salt;
    let one_sided = [0, 1].map(|a| a == area && !same);
    Ok(Recovered { layout, salt, base, at, snapshot, extra, events, history, one_sided, report })
}

fn classify_unopenable<D: BlockDevice>(dev: &mut D, layout: &Layout) -> Result<OpenError, OpenError> {
    let mut b = vec![0u8; BLOCK];
    dev.read(0, &mut b).map_err(|_| OpenError::Io)?;
    if b.starts_with(old::MAGIC) {
        return Ok(OpenError::Old);
    }
    for area in 0..2 {
        // Generation 1 is the empty log being formatted: a crash there loses nothing.
        let lost = scan(dev, layout, area, 0, |h| h.kind == KIND_BATCH || h.gen > 1)?;
        if let Some(h) = lost {
            return Ok(OpenError::Corrupt { seq: h.seq });
        }
    }
    for mirror in 0..2 {
        let ours = [mirror * layout.mirror, layout.at(mirror, 0, 0), layout.at(mirror, 1, 0)];
        for place in ours {
            dev.read(place, &mut b).map_err(|_| OpenError::Io)?;
            if !b.starts_with(MAGIC) && !b.starts_with(LAYOUT_MAGIC) && b[..512].iter().any(|&x| x != 0) {
                return Ok(OpenError::Foreign);
            }
        }
    }
    Ok(OpenError::Blank)
}

/// Read the record at a cursor and move past it.
fn next<D: BlockDevice>(dev: &mut D, layout: &Layout, salt: u64, at: &mut Cursor) -> Result<Option<Record>, OpenError> {
    let want = at.clone();
    let rec = read_record(dev, layout, at.area, at.offset, |h| {
        matches!(h.kind, KIND_BATCH | KIND_HISTORY | KIND_CARRIED)
            && h.salt == salt
            && (h.gen, h.seq, h.chain, h.n) == (want.gen, want.seq, want.chain, want.n)
    })?;
    if let Some(r) = &rec {
        at.offset += r.header.blocks();
        at.seq += r.header.count as u64;
        at.chain = r.header.crc;
        at.n += 1;
    }
    Ok(rec)
}

/// Make both copies like the good one. False if a mirror can't be written: it stays bad, and
/// the other copy still counts.
fn repair<D: BlockDevice>(dev: &mut D, layout: &Layout, area: u64, offset: u64, rec: &Record, report: &mut Report) -> bool {
    let mut same = true;
    for mirror in (0..2).filter(|m| !rec.good[*m as usize]) {
        if dev.write(layout.at(mirror, area, offset), &rec.raw).is_ok() {
            report.repaired += 1;
            // Never both copies at once. The flush that matters for errors comes at the end.
            let _ = dev.flush();
        } else {
            same = false;
        }
    }
    same
}

/// Tables for eight bytes at a time.
static CRC_TABLES: [[u32; 256]; 8] = {
    let mut t = [[0u32; 256]; 8];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0x82F6_3B78 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[0][i] = c;
        i += 1;
    }
    let mut n = 1;
    while n < 8 {
        let mut i = 0;
        while i < 256 {
            let c = t[n - 1][i];
            t[n][i] = t[0][(c & 0xff) as usize] ^ (c >> 8);
            i += 1;
        }
        n += 1;
    }
    t
};

/// `crc32c(crc32c(0, a), b)` is that of `a` and `b` together.
pub fn crc32c(seed: u32, data: &[u8]) -> u32 {
    let t = &CRC_TABLES;
    let mut c = !seed;
    let (eights, rest) = data.as_chunks::<8>();
    for e in eights {
        let v = u64::from_le_bytes(*e) ^ c as u64;
        c = 0;
        for (i, table) in t.iter().rev().enumerate() {
            c ^= table[(v >> (i * 8) & 0xff) as usize];
        }
    }
    for &b in rest {
        c = t[0][((c ^ b as u32) & 0xff) as usize] ^ (c >> 8);
    }
    !c
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crc_matches_published_vector() {
        assert_eq!(crc32c(0, b"123456789"), 0xE306_9283);
        let data: Vec<u8> = (0..100u8).collect();
        for cut in 0..100 {
            assert_eq!(crc32c(crc32c(0, &data[..cut]), &data[cut..]), crc32c(0, &data));
        }
    }
}
