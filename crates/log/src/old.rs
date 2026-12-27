//! Reads the log as it was before it kept history, so that an old disk can be
//! brought up to date. Two mirrors, each with two areas: a snapshot and the
//! events after it. The live area is the one with the newest snapshot.
use crate::{crc32c, BlockDevice, OpenError, BLOCK};
use alloc::{vec, vec::Vec};

const HEADER: usize = 64;
pub(crate) const MAGIC: &[u8; 8] = b"FRDELOG1";
const KIND_SNAPSHOT: u32 = 1;
const KIND_BATCH: u32 = 2;
const SCAN_BLOCKS: u64 = 64;

/// What an old disk holds: a snapshot of the state, and the events after it.
pub struct Opened {
    pub snapshot: Vec<u8>,
    pub events: Vec<Vec<u8>>,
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

/// Whether a device holds a log from then. Every area of either copy starts with its name.
pub fn is_old<D: BlockDevice>(dev: &mut D) -> bool {
    let Ok(geo) = Geometry::of(dev) else { return false };
    let mut b = vec![0; BLOCK];
    let mut starts = (0..4).map(|i| geo.at(i / 2, i % 2, 0));
    starts.any(|at| dev.read(at, &mut b).is_ok() && b.starts_with(MAGIC))
}

/// Read what is there, and change nothing.
pub fn read<D: BlockDevice>(dev: &mut D) -> Result<Opened, OpenError> {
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
        return Err(classify(dev, &geo)?);
    };
    let (salt, gen) = (snap.header.salt, snap.header.gen);

    // Batches from a newer generation mean its snapshot was acknowledged
    // and has since been destroyed. Falling back would lose events.
    let newer = scan(dev, &geo, 1 - area, 0, |h| h.kind == KIND_BATCH && h.salt == salt && h.gen > gen)?;
    if let Some(h) = newer {
        return Err(OpenError::Corrupt { seq: h.seq });
    }

    let mut events = Vec::new();
    let mut tail = snap.header.blocks();
    let mut next_seq = snap.header.seq;
    let mut chain = snap.header.crc;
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
    }
    let len = snap.header.len as usize;
    let snapshot = snap.raw[HEADER..HEADER + len].to_vec();
    Ok(Opened { snapshot, events })
}

fn classify<D: BlockDevice>(dev: &mut D, geo: &Geometry) -> Result<OpenError, OpenError> {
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

/// The blocks that the old version would have written: a snapshot, and one batch for
/// each event. For tests, which have no old version to ask.
pub fn write(blocks: u64, snapshot: &[u8], first: u64, events: &[Vec<u8>]) -> Vec<(u64, Vec<u8>)> {
    let geo = Geometry { mirror: blocks / 4 * 2, area: blocks / 4 };
    let mut header = Header { kind: KIND_SNAPSHOT, salt: 5, gen: 3, seq: first, count: 0, len: 0, chain: 0, payload_crc: 0, crc: 0 };
    let (mut tail, mut out) = (0, vec![]);
    let batches = events.iter().map(|e| [&(e.len() as u32).to_le_bytes()[..], e].concat());
    for payload in core::iter::once(snapshot.to_vec()).chain(batches) {
        (header.len, header.payload_crc) = (payload.len() as u32, crc32c(0, &payload));
        let mut raw = [&header.encode()[..], &payload].concat();
        raw.resize(raw.len().next_multiple_of(BLOCK), 0);
        for block in raw.chunks(BLOCK) {
            out.extend([0, 1].map(|mirror| (geo.at(mirror, 1, tail), block.to_vec())));
            tail += 1;
        }
        header = Header { kind: KIND_BATCH, seq: header.seq + header.count as u64, count: 1, chain: header.crc, ..header };
    }
    out
}
