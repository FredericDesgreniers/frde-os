//! What happened before the live area: three rings of records on the same disk.
//!
//! New records go to the first ring. When it runs out of room, its oldest
//! chapter moves to the second in a shorter form, and from there to the third.
//! A chapter starts with a key (a whole state) followed by the events after it.
//!
//! A position counts blocks since the ring was created, so it never repeats,
//! and `position % length` is the place on disk. Whether something is still
//! there is just a comparison with the ring's tail.
//!
//! There is no index to load or to rebuild. Each record points at the one
//! before it, and at one much further back, chosen so that any moment can be
//! found in a number of steps that grows with the logarithm of the history.
//!
//! Nothing here counts until [`Log::commit_history`]. Until then, only space
//! that was already free is written to, so a crash leaves the old history whole.
use crate::{clear_rest, crc32c, u32_at, u64_at, AppendError, BlockDevice, Layout, Log, OpenError, Packed, BLOCK};
use alloc::{vec, vec::Vec};
use core::ops::Range;

pub const TIERS: usize = 3;
/// Bytes that `Heads` take on disk.
pub(crate) const HEADS: usize = 8 + TIERS * 32;
const ENTRY: usize = 288;
const MAGIC: &[u8; 8] = b"FRDEHIST";
const NOWHERE: u64 = u64::MAX;
/// Words in a record's marks.
pub const MARKS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Fills the end of the ring, where the next record didn't fit.
    Pad,
    /// A part of a whole state.
    Key,
    Events,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Ring {
    tail: u64,
    head: u64,
    /// Records written so far.
    n: u64,
    /// The newest record.
    last: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Heads {
    /// The last event that is in history.
    through: u64,
    rings: [Ring; TIERS],
}

#[derive(Clone, Debug, Default)]
pub struct History {
    pub(crate) salt: u64,
    pub(crate) now: Heads,
    /// As the disk has it.
    pub(crate) done: Heads,
    /// Events for the snapshot that is being written.
    pub(crate) extra: Vec<Vec<u8>>,
}

/// What a record holds, without its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub tier: usize,
    pub pos: u64,
    pub kind: Kind,
    /// The events inside. For a key, `first` is the event after the state.
    pub first: u64,
    pub last: u64,
    /// The times of those events.
    pub from: u64,
    pub to: u64,
    /// The key that this builds on.
    pub chapter: u64,
    /// The size before it was packed.
    raw: u32,
    /// A key can take several records. This one ends it.
    pub ends: bool,
    /// Which words are inside, see [`mark`].
    pub marks: [u64; MARKS],
    /// How often it was rewritten. All parts of a key say the same.
    version: u64,
    n: u64,
    prev: u64,
    jump: Jump,
    len: u32,
    blocks: u32,
    crc: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Jump {
    pos: u64,
    n: u64,
    first: u64,
    from: u64,
}

/// What the writer of a record says about it.
#[derive(Clone, Copy, Debug)]
pub struct Note {
    pub kind: Kind,
    pub first: u64,
    pub last: u64,
    pub from: u64,
    pub to: u64,
    /// `None` if this starts a chapter.
    pub chapter: Option<u64>,
    pub ends: bool,
    pub marks: [u64; MARKS],
}

/// Room to leave after a record. When words are taken out of it, it's packed again, and
/// that can take a few bytes more although there is less in it.
const fn spare(len: usize) -> usize {
    64 + len / 32
}
fn blocks_for(len: usize) -> u64 {
    (ENTRY + len + spare(len)).div_ceil(BLOCK) as u64
}

/// Whether something fits in a ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fits {
    Now,
    /// Once older records are gone.
    Later,
    Never,
}

/// How far clearing unused space has come.
#[derive(Clone, Debug, Default)]
pub struct Wipe {
    from: u64,
    /// Where history was, now and for the disk.
    heads: (Heads, Heads),
}

/// Note that `word` is inside. A search can skip records without its marks.
pub fn mark(marks: &mut [u64; MARKS], word: &str) {
    for bit in bits(word) {
        marks[bit / 64] |= 1 << (bit % 64);
    }
}
/// False if `word` is certainly not inside.
pub fn marked(marks: &[u64; MARKS], word: &str) -> bool {
    bits(word).iter().all(|bit| marks[bit / 64] >> (bit % 64) & 1 == 1)
}
fn bits(word: &str) -> [usize; 3] {
    let a = crc32c(0, word.as_bytes()) as usize;
    let b = crc32c(7, word.as_bytes()) as usize | 1;
    [0, 1, 2].map(|i| a.wrapping_add(b.wrapping_mul(i)) % (MARKS * 64))
}

impl Heads {
    fn encode(&self) -> [u8; HEADS] {
        let mut b = [0u8; HEADS];
        let rings = self.rings.iter().flat_map(|r| [r.tail, r.head, r.n, r.last]);
        for (i, v) in core::iter::once(self.through).chain(rings).enumerate() {
            b[i * 8..i * 8 + 8].copy_from_slice(&v.to_le_bytes());
        }
        b
    }
    fn decode(b: &[u8]) -> Heads {
        let v = |i: usize| u64_at(b, i * 8);
        let ring = |t: usize| Ring { tail: v(1 + t * 4), head: v(2 + t * 4), n: v(3 + t * 4), last: v(4 + t * 4) };
        Heads { through: v(0), rings: core::array::from_fn(ring) }
    }
}

impl History {
    pub(crate) fn new(salt: u64, through: u64) -> History {
        let ring = Ring { last: NOWHERE, ..Default::default() };
        let heads = Heads { through, rings: [ring; TIERS] };
        History { salt, now: heads, done: heads, extra: vec![] }
    }
    pub(crate) fn encode(&self) -> [u8; HEADS] {
        self.now.encode()
    }
    pub(crate) fn decode(b: &[u8]) -> History {
        let heads = Heads::decode(b);
        History { salt: 0, now: heads, done: heads, extra: vec![] }
    }
    /// The last event that has moved here.
    pub fn through(&self) -> u64 {
        self.now.through
    }
    /// Whether there are changes that don't count yet.
    pub fn pending(&self) -> bool {
        self.now != self.done
    }
    /// Blocks in use in each ring.
    pub fn used(&self) -> [u64; TIERS] {
        self.now.rings.map(|r| r.head - r.tail)
    }
}

/// The content of the record that starts here, whichever log and time it's from.
/// For looking at a raw disk.
pub fn content_at(bytes: &[u8]) -> Option<Vec<u8>> {
    let salt = u64_at(bytes.get(..ENTRY)?, 8);
    let e = Entry::decode(bytes, salt)?;
    e.packed(bytes)?.open()
}

/// The blocks of the first copy that hold history, on a device of this size. The
/// second copy has them half a device further on.
pub fn blocks(device: u64) -> Result<Range<u64>, OpenError> {
    let layout = Layout::new(device)?;
    Ok(layout.ring(0)..layout.ring(TIERS))
}

impl Entry {
    fn encode(&self, salt: u64) -> [u8; ENTRY] {
        let mut b = [0u8; ENTRY];
        b[..8].copy_from_slice(MAGIC);
        let kind = match self.kind {
            Kind::Pad => 0,
            Kind::Key => 1,
            Kind::Events => 2,
        };
        let words = [
            salt, self.tier as u64 | kind << 8 | (self.ends as u64) << 16, self.pos, self.first, self.last, self.from, self.to,
            self.chapter, self.n, self.prev, self.jump.pos, self.jump.n, self.jump.first, self.jump.from,
            self.raw as u64 | (self.len as u64) << 32, self.blocks as u64 | (self.crc as u64) << 32,
        ];
        for (i, v) in words.iter().chain(&self.marks).chain([&self.version]).enumerate() {
            b[8 + i * 8..16 + i * 8].copy_from_slice(&v.to_le_bytes());
        }
        let crc = crc32c(0, &b[..ENTRY - 4]);
        b[ENTRY - 4..].copy_from_slice(&crc.to_le_bytes());
        b
    }

    fn decode(b: &[u8], salt: u64) -> Option<Entry> {
        if b.len() < ENTRY || !b.starts_with(MAGIC) || crc32c(0, &b[..ENTRY - 4]) != u32_at(b, ENTRY - 4) {
            return None;
        }
        let v = |i: usize| u64_at(b, 8 + i * 8);
        let kind = match v(1) >> 8 & 0xff {
            0 => Kind::Pad,
            1 => Kind::Key,
            2 => Kind::Events,
            _ => return None,
        };
        (v(0) == salt).then(|| Entry {
            tier: (v(1) & 0xff) as usize, kind, ends: v(1) >> 16 & 1 == 1, pos: v(2), first: v(3), last: v(4), from: v(5), to: v(6),
            chapter: v(7), n: v(8), prev: v(9), jump: Jump { pos: v(10), n: v(11), first: v(12), from: v(13) },
            raw: v(14) as u32, len: (v(14) >> 32) as u32, blocks: v(15) as u32, crc: (v(15) >> 32) as u32,
            marks: core::array::from_fn(|i| v(16 + i)),
            version: v(16 + MARKS),
        })
    }

    /// The content, from the bytes of the whole record.
    fn packed(&self, bytes: &[u8]) -> Option<Packed> {
        Some(Packed { bytes: bytes.get(ENTRY..ENTRY + self.len as usize)?.to_vec(), raw: self.raw })
    }

    /// The position after this record.
    pub fn end(&self) -> u64 {
        self.pos + self.blocks as u64
    }
    pub fn bytes(&self) -> usize {
        self.blocks as usize * BLOCK
    }
    /// Whether this can take the place of what is inside.
    pub fn fits(&self, content: &Packed) -> bool {
        ENTRY + content.bytes.len() <= self.bytes()
    }
}

/// What to look for: an event's number or a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    Event(u64),
    /// Milliseconds since 1970.
    Time(u64),
}

impl<D: BlockDevice> Log<D> {
    fn place(&self, tier: usize, pos: u64) -> u64 {
        self.layout.ring(tier) + pos % self.layout.tiers[tier]
    }

    /// Blocks in this ring.
    pub fn history_size(&self, tier: usize) -> u64 {
        self.layout.tiers[tier]
    }

    /// Blocks in this ring that may be written now.
    pub fn history_free(&self, tier: usize) -> u64 {
        // Only what the disk already knows to be free may be overwritten.
        self.history.done.rings[tier].tail + self.layout.tiers[tier] - self.history.now.rings[tier].head
    }

    pub fn history_used(&self, tier: usize) -> u64 {
        self.history.used()[tier]
    }

    /// Add a record to a ring. `None` if there is no room for it.
    pub fn put_history(&mut self, tier: usize, note: Note, content: &Packed) -> Result<Option<u64>, AppendError> {
        if self.failed {
            return Err(AppendError::Failed);
        }
        let (raw_len, content) = (content.raw, &content.bytes[..]);
        let len = self.layout.tiers[tier];
        let blocks = blocks_for(content.len());
        let limit = self.history.done.rings[tier].tail + len;
        let mut ring = self.history.now.rings[tier];
        if len == 0 || blocks > len {
            return Ok(None);
        }
        let to_end = len - ring.head % len;
        let start = if blocks > to_end { ring.head + to_end } else { ring.head };
        if start + blocks > limit {
            return Ok(None);
        }
        let nowhere = Jump { pos: NOWHERE, n: 0, first: 0, from: 0 };
        let mut entry = Entry {
            tier, pos: ring.head, kind: Kind::Pad, first: note.first, last: note.last, from: note.from, to: note.to, chapter: NOWHERE,
            raw: 0, ends: false, marks: [0; MARKS], version: 0, n: ring.n, prev: ring.last, jump: nowhere, len: 0, blocks: to_end as u32, crc: 0,
        };
        if start != ring.head {
            let mut raw = vec![0u8; BLOCK];
            raw[..ENTRY].copy_from_slice(&entry.encode(self.salt));
            self.put(self.place(tier, ring.head), &raw)?;
            ring.head = start;
        }
        // Two equal jumps in a row become one that covers both.
        if let Some(prev) = self.entry(tier, ring.last) {
            entry.jump = Jump { pos: prev.pos, n: prev.n, first: prev.first, from: prev.from };
            if let Some(far) = self.entry(tier, prev.jump.pos) {
                if prev.n - far.n == far.n - far.jump.n && far.jump.pos != NOWHERE {
                    entry.jump = far.jump;
                }
            }
        }
        entry = Entry {
            pos: start, kind: note.kind, chapter: note.chapter.unwrap_or(start), raw: raw_len, ends: note.ends, marks: note.marks,
            len: content.len() as u32, blocks: blocks as u32, crc: crc32c(0, content), ..entry
        };
        let mut raw = vec![0u8; blocks as usize * BLOCK];
        raw[..ENTRY].copy_from_slice(&entry.encode(self.salt));
        raw[ENTRY..ENTRY + content.len()].copy_from_slice(content);
        self.put(self.place(tier, start), &raw)?;
        ring.head = start + blocks;
        ring.last = start;
        ring.n += 1;
        self.history.now.rings[tier] = ring;
        Ok(Some(start))
    }

    /// Everything up to this event is in history now.
    pub fn archived(&mut self, through: u64) {
        self.history.now.through = through;
    }

    /// Give up everything in a ring before this position.
    pub fn drop_history(&mut self, tier: usize, before: u64) {
        let r = &mut self.history.now.rings[tier];
        r.tail = before.clamp(r.tail, r.head);
        if r.tail == r.head {
            r.last = NOWHERE;
        }
    }

    /// Make all changes to history count, together.
    /// `Full` if the live area can't take the note about it: the next
    /// checkpoint does it then. The same goes while one is being written.
    pub fn commit_history(&mut self) -> Result<(), AppendError> {
        if self.failed {
            return Err(AppendError::Failed);
        }
        if self.history.now == self.history.done {
            return Ok(());
        }
        if self.checkpointing() {
            return Err(AppendError::Full);
        }
        self.flush()?;
        let heads = self.history.now.encode();
        self.add(crate::KIND_HISTORY, 0, &heads)?;
        self.history.done = self.history.now;
        Ok(())
    }

    /// Forget changes to history since the last commit.
    pub fn revert_history(&mut self) {
        self.history.now = self.history.done;
    }

    /// Reading can fail once and work the next time. What can't be read may be given up.
    fn read_again(&mut self, block: u64, b: &mut [u8]) -> Result<(), crate::IoError> {
        self.dev.read(block, b).or_else(|_| self.dev.read(block, b))
    }

    /// The record at a position, if it is still there and readable.
    pub fn entry(&mut self, tier: usize, pos: u64) -> Option<Entry> {
        let r = self.history.now.rings[tier];
        if pos < r.tail || pos >= r.head {
            return None;
        }
        let place = self.place(tier, pos);
        let mut b = vec![0u8; BLOCK];
        (0..2).find_map(|m| {
            self.read_again(place + m * self.layout.mirror, &mut b).ok()?;
            Entry::decode(&b, self.salt).filter(|e| (e.tier, e.pos) == (tier, pos) && e.end() <= r.head)
        })
    }

    /// A record's content.
    pub fn content(&mut self, e: &Entry) -> Option<Vec<u8>> {
        self.packed(e)?.open()
    }

    /// A record's content as it is stored, to put it elsewhere. If one mirror's
    /// copy is bad, it is repaired.
    ///
    /// When the power fails while a record is rewritten, one copy can be new and
    /// the other old, or one can be broken. So each is judged by its own header,
    /// and the first good one wins, which either finishes or undoes the rewrite. The parts
    /// of a key do the same as its first one, or they wouldn't belong together.
    pub fn packed(&mut self, e: &Entry) -> Option<Packed> {
        let r = self.history.now.rings[e.tier];
        if e.pos < r.tail || e.kind == Kind::Pad {
            return None;
        }
        let place = self.place(e.tier, e.pos);
        let same = |found: &Entry| (found.tier, found.pos, found.n, found.blocks) == (e.tier, e.pos, e.n, e.blocks);
        let mut copies = [None, None];
        let mut versions = [None, None];
        for m in 0..2 {
            let mut b = vec![0u8; e.bytes()];
            if self.read_again(place + m * self.layout.mirror, &mut b).is_ok() {
                let found = Entry::decode(&b, self.salt).filter(same);
                let packed = found.and_then(|f| f.packed(&b).filter(|p| crc32c(0, &p.bytes) == f.crc));
                versions[m as usize] = found.filter(|_| packed.is_some()).map(|f| f.version);
                copies[m as usize] = Some((b, packed));
            }
        }
        let mut good = versions.iter().position(Option::is_some)?;
        if e.kind == Kind::Key && e.chapter != e.pos && versions[1].is_some_and(|v| versions[0] != Some(v)) {
            let first = self.entry(e.tier, e.chapter).filter(|f| f.chapter == f.pos);
            // Reading it settles which one it is.
            if let Some(first) = first.filter(|f| self.packed(f).is_some()).and_then(|f| self.entry(f.tier, f.pos)) {
                good = versions.iter().position(|v| *v == Some(first.version)).unwrap_or(good);
            }
        }
        let packed = copies[good].as_mut()?.1.take()?;
        let mut whole = copies[good].as_ref()?.0.clone();
        clear_rest(&mut whole, ENTRY + packed.bytes.len());
        for m in [1 - good, good] {
            // What can't be read now may be an old copy, which could come back later.
            let was = match copies[m].take() {
                Some((bytes, _)) if bytes == whole => continue,
                Some((_, was)) => was,
                None => None,
            };
            let written = self.dev.write(place + m as u64 * self.layout.mirror, &whole);
            // Failing to repair a broken copy is no reason to fail: the good one is
            // still there. But a whole one that is out of date must not stay.
            self.failed |= (m == good || was.is_some()) && written.is_err();
            // One copy at a time, also when the caller goes on to rewrite this record.
            self.flush().ok()?;
        }
        Some(packed)
    }

    /// Where the chapter that starts with this record ends.
    pub fn chapter_end(&mut self, start: &Entry) -> u64 {
        self.measure(start).0
    }

    /// Whether the chapter that starts with this record fits in another ring.
    pub fn chapter_fits(&mut self, start: &Entry, tier: usize) -> Fits {
        let needs = self.measure(start).1;
        match () {
            _ if needs > self.history_size(tier) => Fits::Never,
            _ if needs > self.history_free(tier) => Fits::Later,
            _ => Fits::Now,
        }
    }

    /// Where a chapter ends, and the blocks it surely fits in elsewhere.
    fn measure(&mut self, start: &Entry) -> (u64, u64) {
        let mut at = *start;
        let mut largest = 0;
        // Older records have no room to spare, and get it there.
        let mut more = 0;
        let end = loop {
            more += blocks_for(at.len as usize).saturating_sub(at.end() - at.pos);
            // As much as the largest record can be lost at the end of a ring.
            largest = largest.max(at.end() - at.pos);
            match self.history_from(at.tier, at.end()) {
                Some(e) if e.kind == Kind::Key && e.chapter == e.pos => break e.pos,
                Some(e) => at = e,
                None => break u64::MAX,
            }
        };
        (end, at.end() - start.pos + more + largest + 2)
    }

    /// The first readable record at or after a position. Padding and damage are skipped.
    pub fn history_from(&mut self, tier: usize, pos: u64) -> Option<Entry> {
        let r = self.history.now.rings[tier];
        let mut pos = pos.max(r.tail);
        while pos < r.head {
            match self.entry(tier, pos) {
                Some(e) if e.kind == Kind::Pad => pos = e.end(),
                Some(e) => return Some(e),
                None => pos += 1,
            }
        }
        None
    }

    /// The same, but damage on the way there is cleared: a record that has lost its beginning
    /// is of no use, and can still have all the rest.
    pub fn clear_history_to(&mut self, tier: usize, pos: u64) -> Result<Option<Entry>, AppendError> {
        let r = self.history.now.rings[tier];
        let next = self.history_from(tier, pos);
        let end = next.as_ref().map_or(r.head, |e| e.pos);
        let mut pos = pos.max(r.tail);
        while pos < end {
            if let Some(pad) = self.entry(tier, pos) {
                pos = pad.end();
                continue;
            }
            for m in 0..2 {
                self.failed |= self.dev.write(self.place(tier, pos) + m * self.layout.mirror, &[0; BLOCK]).is_err();
            }
            pos += 1;
            if pos == end || self.failed {
                self.flush()?;
            }
        }
        Ok(next)
    }

    /// The oldest record of a ring.
    pub fn history_start(&mut self, tier: usize) -> Option<Entry> {
        self.history_from(tier, 0)
    }

    /// The newest record of a ring.
    pub fn history_end(&mut self, tier: usize) -> Option<Entry> {
        let last = self.history.now.rings[tier].last;
        self.entry(tier, last).or_else(|| self.last_before(tier, last))
    }

    /// The record before this one in its ring.
    pub fn history_before(&mut self, e: &Entry) -> Option<Entry> {
        self.entry(e.tier, e.prev).or_else(|| self.last_before(e.tier, e.pos))
    }

    /// Replace the content of a record, or of all parts of a key, where it is. False if it
    /// doesn't fit there. One mirror at a time, so that there is a good copy of all of it at
    /// every moment. Read them first, which settles what an earlier try has left.
    pub fn rewrite_history(&mut self, records: &[(Entry, Packed)]) -> Result<bool, AppendError> {
        if self.failed {
            return Err(AppendError::Failed);
        }
        if !records.iter().all(|(e, content)| e.fits(content)) {
            return Ok(false);
        }
        let version = records.iter().map(|(e, _)| e.version).max().unwrap_or(0) + 1;
        // The first part says which copy counts, and it's the first one that can be read. So
        // the second mirror comes first, then that part, and then the others.
        for (m, range) in [(1, 0..records.len()), (0, 0..1), (0, 1..records.len())] {
            for (e, content) in records.get(range).unwrap_or_default() {
                self.failed |= self.put_again(m, &Entry { version, ..*e }, content).is_err();
            }
            self.flush()?;
        }
        Ok(true)
    }

    fn put_again(&mut self, mirror: u64, e: &Entry, content: &Packed) -> Result<(), crate::IoError> {
        let (raw, content) = (content.raw, &content.bytes[..]);
        let new = Entry { raw, len: content.len() as u32, crc: crc32c(0, content), ..*e };
        let mut b = vec![0u8; e.bytes()];
        b[..ENTRY].copy_from_slice(&new.encode(self.salt));
        b[ENTRY..ENTRY + content.len()].copy_from_slice(content);
        self.dev.write(self.place(e.tier, e.pos) + mirror * self.layout.mirror, &b)
    }

    /// Clear what is left of old data in unused space, a piece at a time. True
    /// when all of it is clear. This commits history first, since what was dropped
    /// isn't unused until then. If that has to wait for a checkpoint, so does this.
    pub fn wipe_unused(&mut self, wipe: &mut Wipe) -> Result<bool, AppendError> {
        const PIECE: u64 = 256;
        if self.failed {
            return Err(AppendError::Failed);
        }
        match self.commit_history() {
            Err(AppendError::Full) => return Ok(false),
            r => r?,
        }
        // First the spare area, then the end of the live one, and the free part of each ring.
        let area = self.layout.area;
        let heads = (self.history.now, self.history.done);
        if heads != wipe.heads {
            // Records that came or went have moved the unused space.
            *wipe = Wipe { from: 0, heads };
        }
        let mut from = wipe.from;
        if (area..area + self.tail).contains(&from) {
            from = area + self.tail;
        }
        let mut place = match from {
            f if f < area => Some((self.layout.at(0, 1 - self.area, f), area - f)),
            f if f < 2 * area => Some((self.layout.at(0, self.area, f - area), 2 * area - f)),
            _ => None,
        };
        let mut skip = from.saturating_sub(2 * area);
        for tier in 0..TIERS {
            if tier > 0 {
                skip = skip.saturating_sub(self.history_free(tier - 1));
            }
            if place.is_none() && skip < self.history_free(tier) {
                let pos = self.history.now.rings[tier].head + skip;
                let to_end = self.layout.tiers[tier] - pos % self.layout.tiers[tier];
                place = Some((self.place(tier, pos), to_end.min(self.history_free(tier) - skip)));
            }
        }
        let Some((block, left)) = place else {
            (0..TIERS).try_for_each(|tier| self.clear_gap(tier))?;
            return Ok(true);
        };
        let n = left.min(PIECE);
        let mut b = vec![0u8; n as usize * BLOCK];
        for m in 0..2 {
            // Writing only where it's needed keeps a virtual disk small.
            let read = self.dev.read(block + m * self.layout.mirror, &mut b);
            if read.is_err() || b.iter().any(|x| *x != 0) {
                b.fill(0);
                self.failed |= self.dev.write(block + m * self.layout.mirror, &b).is_err();
                self.flush()?;
            }
        }
        wipe.from = from + n;
        Ok(false)
    }

    /// Where a record didn't fit before the end of a ring, only the first block of the gap
    /// says so. It counts as used, but the rest of it is still what was there before.
    fn clear_gap(&mut self, tier: usize) -> Result<(), AppendError> {
        let (r, len) = (self.history.now.rings[tier], self.layout.tiers[tier]);
        let end = r.head - r.head % len.max(1);
        // The record after it knows the one before it. What else reads as a record in there
        // may be from a write that was undone.
        let Some(after) = self.entry(tier, end) else { return Ok(()) };
        let start = if (r.tail..end).contains(&after.prev) { self.entry(tier, after.prev).map(|e| e.end()) } else { Some(r.tail) };
        let Some(gap) = start.filter(|start| start + 1 < end) else { return Ok(()) };
        let mut b = vec![0u8; (end - gap - 1) as usize * BLOCK];
        for m in 0..2 {
            let place = self.place(tier, gap) + 1 + m * self.layout.mirror;
            if self.dev.read(place, &mut b).is_err() || b.iter().any(|x| *x != 0) {
                b.fill(0);
                self.failed |= self.dev.write(place, &b).is_err();
                self.flush()?;
            }
        }
        Ok(())
    }

    /// The last readable record before a position, when the pointers there are damaged.
    fn last_before(&mut self, tier: usize, pos: u64) -> Option<Entry> {
        let r = self.history.now.rings[tier];
        let mut pos = pos.min(r.head);
        while pos > r.tail {
            pos -= 1;
            if let Some(e) = self.entry(tier, pos).filter(|e| e.kind != Kind::Pad) {
                return Some(e);
            }
        }
        None
    }

    /// The newest record that starts at or before a moment.
    pub fn find_history(&mut self, when: Moment) -> Option<Entry> {
        (0..TIERS).find_map(|t| {
            let past = |first: u64, from: u64| match when {
                Moment::Event(n) => first > n,
                Moment::Time(at) => from > at,
            };
            let mut e = self.history_end(t)?;
            while past(e.first, e.from) {
                let far = e.jump.pos != NOWHERE && past(e.jump.first, e.jump.from);
                let next = if far { self.entry(t, e.jump.pos) } else { None };
                e = match next.or_else(|| self.entry(t, e.prev)) {
                    Some(e) => e,
                    None => self.last_before(t, e.pos)?,
                };
            }
            Some(e)
        })
    }
}
