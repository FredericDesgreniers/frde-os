//! Durable, crash-safe event log.
//!
//! The device is split into two mirrors, and each mirror into two areas:
//!
//! ```text
//! | mirror 0: area 0 | area 1 | mirror 1: area 0 | area 1 |
//! ```
//!
//! One area is live. It starts with a snapshot record, followed by batches of
//! events. Every record starts on its own block, so writing one can never tear
//! an older one. Each record goes to both mirrors before a single flush, and
//! only after that flush is it acknowledged.
//!
//! Compaction writes a snapshot with the next generation number to the other
//! area. The live area is simply the one with the newest valid snapshot. Until
//! the first batch lands after a compaction, both areas describe the same
//! state, so no separate superblock is needed.
//!
//! Recovery distinguishes a torn tail (normal after a crash, never
//! acknowledged) from damage to acknowledged data. It repairs damage from the
//! other mirror, and refuses to open when both copies are bad.
//!
//! Owns: what is on disk: the layout, checksums, mirrors, repair, and when something counts as saved.
//! Never: knows what an event means, or which device it is on.
//! Instead: meaning goes in `harness`, drivers in `kernel`.
//! Distrusts: every byte it reads from the disk.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;
mod sparse;

use alloc::{vec, vec::Vec};

pub use sparse::Sparse;

pub const BLOCK: usize = 4096;
const HEADER: usize = 64;
const MAGIC: &[u8; 8] = b"FRDELOG1";
const KIND_SNAPSHOT: u32 = 1;
const KIND_BATCH: u32 = 2;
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
    /// Acknowledged data is damaged in both mirrors.
    Corrupt { seq: u64 },
    TooSmall,
    Io,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppendError {
    /// Doesn't fit in the live area. Compact, then retry. The log is still usable.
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

#[derive(Debug)]
pub struct Log<D> {
    dev: D,
    salt: u64,
    gen: u64,
    area: u64,
    /// Next free block, relative to the live area.
    tail: u64,
    next_seq: u64,
    chain: u32,
    failed: bool,
}

#[derive(Clone, Copy, Debug)]
struct Header {
    kind: u32,
    salt: u64,
    gen: u64,
    /// Sequence number of the first event (batch) or the next event (snapshot).
    seq: u64,
    count: u32,
    len: u32,
    chain: u32,
    payload_crc: u32,
    crc: u32,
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
        self.crc = crc32c(0, &b[..HEADER - 4]);
        b[HEADER - 4..].copy_from_slice(&self.crc.to_le_bytes());
        b
    }

    fn decode(b: &[u8]) -> Option<Header> {
        let u32_at = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        let u64_at = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
        if b.len() < HEADER || &b[..8] != MAGIC || crc32c(0, &b[..HEADER - 4]) != u32_at(60) {
            return None;
        }
        Some(Header {
            kind: u32_at(8),
            salt: u64_at(12),
            gen: u64_at(20),
            seq: u64_at(28),
            count: u32_at(36),
            len: u32_at(40),
            chain: u32_at(44),
            payload_crc: u32_at(48),
            crc: u32_at(60),
        })
    }

    fn blocks(&self) -> u64 {
        blocks_for(self.len as usize)
    }
}

fn blocks_for(payload: usize) -> u64 {
    (HEADER + payload).div_ceil(BLOCK) as u64
}

struct Geometry {
    mirror: u64,
    area: u64,
}

impl Geometry {
    fn of<D: BlockDevice>(dev: &D) -> Result<Self, OpenError> {
        let area = dev.blocks() / 4;
        if area < 4 {
            return Err(OpenError::TooSmall);
        }
        Ok(Geometry { mirror: area * 2, area })
    }
    fn at(&self, mirror: u64, area: u64, offset: u64) -> u64 {
        mirror * self.mirror + area * self.area + offset
    }
}

struct Record {
    header: Header,
    raw: Vec<u8>,
    good: [bool; 2],
}

/// Read one record, taking whichever mirror holds a valid copy.
/// `Ok(None)` means neither copy is valid; an I/O error is only reported when
/// it could be hiding a valid copy.
fn read_record<D: BlockDevice>(
    dev: &mut D,
    geo: &Geometry,
    area: u64,
    offset: u64,
    accept: impl Fn(&Header) -> bool,
) -> Result<Option<Record>, OpenError> {
    let mut found: Option<Record> = None;
    let mut io_failed = false;
    for mirror in 0..2u64 {
        let mut raw = vec![0u8; BLOCK];
        if dev.read(geo.at(mirror, area, offset), &mut raw).is_err() {
            io_failed = true;
            continue;
        }
        let Some(header) = Header::decode(&raw) else { continue };
        if !accept(&header) || header.blocks() > geo.area - offset {
            continue;
        }
        let total = header.blocks() as usize * BLOCK;
        if total > BLOCK {
            raw.resize(total, 0);
            if dev.read(geo.at(mirror, area, offset + 1), &mut raw[BLOCK..]).is_err() {
                io_failed = true;
                continue;
            }
        }
        if crc32c(0, &raw[HEADER..HEADER + header.len as usize]) != header.payload_crc {
            continue;
        }
        match &mut found {
            None => {
                let mut good = [false; 2];
                good[mirror as usize] = true;
                found = Some(Record { header, raw, good });
            }
            Some(first) => first.good[1] = first.header.crc == header.crc,
        }
    }
    if found.is_none() && io_failed {
        return Err(OpenError::Io);
    }
    Ok(found)
}

/// Look for any intact record header matching `hit` from `offset` onwards.
fn scan<D: BlockDevice>(
    dev: &mut D,
    geo: &Geometry,
    area: u64,
    offset: u64,
    hit: impl Fn(&Header) -> bool,
) -> Result<Option<Header>, OpenError> {
    let mut buf = vec![0u8; SCAN_BLOCKS as usize * BLOCK];
    for mirror in 0..2 {
        let mut at = offset;
        while at < geo.area {
            let n = SCAN_BLOCKS.min(geo.area - at) as usize;
            let chunk = &mut buf[..n * BLOCK];
            dev.read(geo.at(mirror, area, at), chunk).map_err(|_| OpenError::Io)?;
            if let Some(h) = chunk.chunks(BLOCK).filter_map(Header::decode).find(|h| hit(h)) {
                return Ok(Some(h));
            }
            at += n as u64;
        }
    }
    Ok(None)
}

impl<D: BlockDevice> Log<D> {
    /// Create an empty log. Only call this on a device reported as
    /// [`OpenError::Blank`], or one the user has agreed to erase.
    pub fn format(mut dev: D, salt: u64, snapshot: &[u8]) -> Result<Self, AppendError> {
        let geo = Geometry::of(&dev).map_err(|_| AppendError::Full)?;
        // Clear old headers so data from a previous log can't look current.
        let zero = vec![0u8; BLOCK];
        for mirror in 0..2 {
            for area in 0..2 {
                dev.write(geo.at(mirror, area, 0), &zero).map_err(|_| AppendError::Failed)?;
            }
        }
        dev.flush().map_err(|_| AppendError::Failed)?;
        let mut log = Log { dev, salt, gen: 0, area: 1, tail: 0, next_seq: 1, chain: 0, failed: false };
        log.compact(snapshot)?;
        Ok(log)
    }

    pub fn open(mut dev: D) -> Result<Opened<D>, (OpenError, D)> {
        match Self::recover(&mut dev) {
            Ok((meta, snapshot, events, report)) => {
                let (salt, gen, area, tail, next_seq, chain) = meta;
                let log = Log { dev, salt, gen, area, tail, next_seq, chain, failed: false };
                Ok(Opened { log, snapshot, events, report })
            }
            Err(e) => Err((e, dev)),
        }
    }

    #[allow(clippy::type_complexity)]
    fn recover(
        dev: &mut D,
    ) -> Result<((u64, u64, u64, u64, u64, u32), Vec<u8>, Vec<Vec<u8>>, Report), OpenError> {
        let geo = Geometry::of(dev)?;
        let mut best: Option<(u64, Record)> = None;
        for area in 0..2 {
            let rec = read_record(dev, &geo, area, 0, |h| h.kind == KIND_SNAPSHOT)?;
            if let Some(rec) = rec {
                if best.as_ref().is_none_or(|(_, b)| rec.header.gen > b.header.gen) {
                    best = Some((area, rec));
                }
            }
        }
        let Some((area, snap)) = best else {
            return Err(Self::classify_unopenable(dev, &geo)?);
        };
        let (salt, gen) = (snap.header.salt, snap.header.gen);

        // Batches from a newer generation mean its snapshot was acknowledged
        // and has since been destroyed. Falling back would lose events.
        let newer = scan(dev, &geo, 1 - area, 0, |h| h.kind == KIND_BATCH && h.salt == salt && h.gen > gen)?;
        if let Some(h) = newer {
            return Err(OpenError::Corrupt { seq: h.seq });
        }

        let mut report = Report::default();
        let mut events = Vec::new();
        let mut tail = snap.header.blocks();
        let mut next_seq = snap.header.seq;
        let mut chain = snap.header.crc;
        repair(dev, &geo, area, 0, &snap, &mut report)?;
        while tail < geo.area {
            let (want_seq, want_chain) = (next_seq, chain);
            let rec = read_record(dev, &geo, area, tail, |h| {
                h.kind == KIND_BATCH
                    && h.salt == salt
                    && h.gen == gen
                    && h.seq == want_seq
                    && h.chain == want_chain
            })?;
            let Some(rec) = rec else { break };
            let mut body = &rec.raw[HEADER..HEADER + rec.header.len as usize];
            for _ in 0..rec.header.count {
                let Some((len, rest)) = body.split_first_chunk::<4>() else {
                    return Err(OpenError::Corrupt { seq: next_seq });
                };
                let len = u32::from_le_bytes(*len) as usize;
                if len > rest.len() {
                    return Err(OpenError::Corrupt { seq: next_seq });
                }
                events.push(rest[..len].to_vec());
                body = &rest[len..];
            }
            repair(dev, &geo, area, tail, &rec, &mut report)?;
            tail += rec.header.blocks();
            next_seq += rec.header.count as u64;
            chain = rec.header.crc;
        }

        if tail < geo.area {
            // A batch is only written once the one before it was acknowledged,
            // so anything later than the gap proves the gap is damage.
            let later = scan(dev, &geo, area, tail + 1, |h| {
                h.kind == KIND_BATCH && h.salt == salt && h.gen == gen && h.seq > next_seq
            })?;
            if later.is_some() {
                return Err(OpenError::Corrupt { seq: next_seq });
            }
            let mut b = vec![0u8; BLOCK];
            for mirror in 0..2 {
                dev.read(geo.at(mirror, area, tail), &mut b).map_err(|_| OpenError::Io)?;
                report.torn_tail |=
                    Header::decode(&b).is_some_and(|h| h.salt == salt && h.gen == gen && h.seq == next_seq);
            }
        }
        // The last batch may have reached the disk without being acknowledged.
        // We're about to build on it, so make sure it is durable.
        dev.flush().map_err(|_| OpenError::Io)?;
        let len = snap.header.len as usize;
        let snapshot = snap.raw[HEADER..HEADER + len].to_vec();
        Ok(((salt, gen, area, tail, next_seq, chain), snapshot, events, report))
    }

    fn classify_unopenable(dev: &mut D, geo: &Geometry) -> Result<OpenError, OpenError> {
        for area in 0..2 {
            // Generation 1 is the empty log being formatted: a crash there loses nothing.
            let lost = scan(dev, geo, area, 0, |h| h.kind == KIND_BATCH || h.gen > 1)?;
            if let Some(h) = lost {
                return Ok(OpenError::Corrupt { seq: h.seq });
            }
        }
        let mut b = vec![0u8; BLOCK];
        for mirror in 0..2 {
            for area in 0..2 {
                dev.read(geo.at(mirror, area, 0), &mut b).map_err(|_| OpenError::Io)?;
                if !b.starts_with(MAGIC) && b[..512].iter().any(|&x| x != 0) {
                    return Ok(OpenError::Foreign);
                }
            }
        }
        Ok(OpenError::Blank)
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
        let mut payload = Vec::new();
        for e in events {
            let e = e.as_ref();
            payload.extend_from_slice(&(e.len() as u32).to_le_bytes());
            payload.extend_from_slice(e);
        }
        if blocks_for(payload.len()) > self.area_blocks() - self.tail {
            return Err(AppendError::Full);
        }
        let header = Header {
            kind: KIND_BATCH,
            salt: self.salt,
            gen: self.gen,
            seq: first,
            count: events.len() as u32,
            len: payload.len() as u32,
            chain: self.chain,
            payload_crc: 0,
            crc: 0,
        };
        let (blocks, crc) = self.write_record(self.area, self.tail, header, &payload)?;
        self.tail += blocks;
        self.next_seq += events.len() as u64;
        self.chain = crc;
        Ok(first)
    }

    /// Replace the log's history with a snapshot of the state it produced.
    pub fn compact(&mut self, snapshot: &[u8]) -> Result<(), AppendError> {
        if self.failed {
            return Err(AppendError::Failed);
        }
        if blocks_for(snapshot.len()) >= self.area_blocks() {
            return Err(AppendError::Full);
        }
        let header = Header {
            kind: KIND_SNAPSHOT,
            salt: self.salt,
            gen: self.gen + 1,
            seq: self.next_seq,
            count: 0,
            len: snapshot.len() as u32,
            chain: 0,
            payload_crc: 0,
            crc: 0,
        };
        let area = 1 - self.area;
        let (blocks, crc) = self.write_record(area, 0, header, snapshot)?;
        self.area = area;
        self.gen += 1;
        self.tail = blocks;
        self.chain = crc;
        Ok(())
    }

    fn write_record(
        &mut self,
        area: u64,
        offset: u64,
        mut header: Header,
        payload: &[u8],
    ) -> Result<(u64, u32), AppendError> {
        let geo = Geometry::of(&self.dev).map_err(|_| AppendError::Failed)?;
        header.payload_crc = crc32c(0, payload);
        let blocks = blocks_for(payload.len());
        let mut raw = vec![0u8; blocks as usize * BLOCK];
        raw[..HEADER].copy_from_slice(&header.encode());
        raw[HEADER..HEADER + payload.len()].copy_from_slice(payload);
        // One bad mirror is survivable and is repaired on the next open.
        let ok = (0..2).filter(|&m| self.dev.write(geo.at(m, area, offset), &raw).is_ok()).count();
        if ok == 0 || self.dev.flush().is_err() {
            self.failed = true;
            return Err(AppendError::Failed);
        }
        Ok((blocks, header.crc))
    }

    fn area_blocks(&self) -> u64 {
        self.dev.blocks() / 4
    }
    pub fn next_seq(&self) -> u64 {
        self.next_seq
    }
    /// Account for events that the next snapshot will contain but that were never
    /// appended, because the live area had no room for them.
    pub fn skip(&mut self, events: u64) {
        self.next_seq += events;
    }
    /// Bytes one area can hold.
    pub fn capacity_bytes(&self) -> u64 {
        self.area_blocks() * BLOCK as u64
    }
    pub fn generation(&self) -> u64 {
        self.gen
    }
    /// How full the live area is, in percent.
    pub fn used_percent(&self) -> u64 {
        self.tail * 100 / self.area_blocks()
    }
    pub fn into_device(self) -> D {
        self.dev
    }
    pub fn device(&mut self) -> &mut D {
        &mut self.dev
    }
}

fn repair<D: BlockDevice>(
    dev: &mut D,
    geo: &Geometry,
    area: u64,
    offset: u64,
    rec: &Record,
    report: &mut Report,
) -> Result<(), OpenError> {
    for mirror in 0..2 {
        if !rec.good[mirror as usize] {
            // A mirror that can't be written stays bad; the other copy still counts.
            if dev.write(geo.at(mirror, area, offset), &rec.raw).is_ok() {
                report.repaired += 1;
            }
        }
    }
    Ok(())
}

const CRC_TABLE: [u32; 256] = {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0x82F6_3B78 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
};

pub fn crc32c(seed: u32, data: &[u8]) -> u32 {
    let mut c = !seed;
    for &b in data {
        c = CRC_TABLE[((c ^ b as u32) & 0xff) as usize] ^ (c >> 8);
    }
    !c
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crc_matches_published_vector() {
        assert_eq!(crc32c(0, b"123456789"), 0xE306_9283);
    }
}
