//! Keeps the log small and the past whole, in small steps between other work.
//!
//! When the live area is half full, a snapshot of the state goes to the other
//! area, piece by piece. Then the area that was left moves to history: its
//! snapshot as a key, its events packed. Old history is thinned: ticks in a row
//! become one event with the same effect, first those within a second, later
//! whole runs. Replaying thinned history gives exactly the same states.
use crate::{
    state::{summary, File, State, View},
    types::*,
};
use alloc::{
    boxed::Box,
    collections::btree_map::IntoIter,
    format,
    rc::Rc,
    string::String,
    vec,
    vec::Vec,
};
use fos_app::Input;
use fos_log::{
    history::{mark, Entry, Kind, Note, MARKS, TIERS},
    AppendError, BlockDevice, Cursor, Log, Piece,
};
use miniz_oxide::{
    deflate::core::{compress_to_output, CompressionStrategy, CompressorOxide, TDEFLFlush},
    inflate::decompress_to_vec_with_limit,
    DataFormat,
};
use serde::{Deserialize, Serialize};

/// Most bytes in one record of history, before packing.
const RECORD: usize = 256 << 10;
/// How hard to look for repetition, from 1 to 10.
const LEVEL: u8 = 5;
/// Bytes to handle in one step.
const STEP: usize = 32 << 10;
const SCRUB_MS: u64 = 10_000;

// Packing.

struct Packer {
    deflate: Box<CompressorOxide>,
    out: Vec<u8>,
    raw: usize,
}

impl Packer {
    fn new() -> Packer {
        Packer { deflate: Box::new(CompressorOxide::with_params(DataFormat::Raw, LEVEL, CompressionStrategy::Default, 15)), out: Vec::new(), raw: 0 }
    }
    fn feed(&mut self, bytes: &[u8], flush: TDEFLFlush) {
        let out = &mut self.out;
        compress_to_output(&mut self.deflate, bytes, flush, |b| {
            out.extend_from_slice(b);
            true
        });
        self.raw += bytes.len();
    }
    fn add(&mut self, bytes: &[u8]) {
        self.feed(bytes, TDEFLFlush::None);
    }
    fn finish(&mut self) -> (Vec<u8>, u32) {
        self.feed(&[], TDEFLFlush::Finish);
        self.deflate.reset();
        let raw = core::mem::take(&mut self.raw) as u32;
        (core::mem::take(&mut self.out), raw)
    }
}

/// A record's content as it was before packing.
pub(crate) fn unpack<D: BlockDevice>(log: &mut Log<D>, e: &Entry) -> Option<Vec<u8>> {
    let packed = log.content(e)?;
    decompress_to_vec_with_limit(&packed, e.raw as usize).ok()
}

/// The same, for a test that looks at a raw disk.
#[cfg(feature = "simulator")]
pub fn unpacked(packed: &[u8]) -> Option<Vec<u8>> {
    miniz_oxide::inflate::decompress_to_vec(packed).ok()
}

/// The words that something can be found by. Numbers alone aren't worth it.
pub(crate) fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    let word = |w: &&str| w.len() > 1 && !w.bytes().all(|b| b.is_ascii_digit());
    text.split(|c: char| !c.is_alphanumeric()).filter(word).map(str::to_lowercase)
}

// Snapshots.

/// A part of a snapshot after the first line, which is the state without these.
#[derive(Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)] // There is only ever one.
enum Part {
    F(String, File),
    V(String, View),
}

/// Writes a state down, a piece at a time.
pub(crate) struct Dump {
    base: Option<State>,
    files: IntoIter<String, File>,
    views: IntoIter<String, Rc<View>>,
}

impl Dump {
    pub fn new(state: &State) -> Dump {
        let mut base = state.clone();
        let files = core::mem::take(&mut base.files).into_iter();
        let views = core::mem::take(&mut base.views).into_iter();
        Dump { base: Some(base), files, views }
    }
    /// About `most` more bytes. `None` at the end.
    pub fn next(&mut self, most: usize) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        // Turning these into JSON can't fail.
        let mut line = |json: serde_json::Result<Vec<u8>>| {
            out.extend_from_slice(&json.unwrap_or_default());
            out.push(b'\n');
            out.len() < most
        };
        if let Some(base) = self.base.take() {
            line(serde_json::to_vec(&base));
        }
        for (path, file) in self.files.by_ref() {
            let part = Part::F(path, file);
            if !line(serde_json::to_vec(&part)) {
                return Some(out);
            }
        }
        for (name, view) in self.views.by_ref() {
            let part = Part::V(name, Rc::unwrap_or_clone(view));
            if !line(serde_json::to_vec(&part)) {
                return Some(out);
            }
        }
        (!out.is_empty()).then_some(out)
    }
}

pub(crate) fn write_state(state: &State) -> Vec<u8> {
    let mut dump = Dump::new(state);
    let mut out = Vec::new();
    while let Some(piece) = dump.next(usize::MAX) {
        out.extend_from_slice(&piece);
    }
    out
}

/// The state in a snapshot. Older ones have everything in the first line.
pub(crate) fn read_state(bytes: &[u8]) -> Option<State> {
    let mut lines = bytes.split(|b| *b == b'\n').filter(|l| !l.is_empty());
    let mut state: State = serde_json::from_slice(lines.next()?).ok()?;
    for l in lines {
        match serde_json::from_slice(l).ok()? {
            Part::F(path, file) => drop(state.files.insert(path, file)),
            Part::V(name, view) => drop(state.views.insert(name, Rc::new(view))),
        }
    }
    state.modernize();
    Some(state)
}

/// When a snapshot was made.
fn time_of(snapshot: &[u8]) -> u64 {
    #[derive(Deserialize)]
    struct When {
        now: u64,
    }
    let line = snapshot.split(|b| *b == b'\n').next().unwrap_or_default();
    serde_json::from_slice::<When>(line).map_or(0, |w| w.now)
}

// Writing records.

/// Events on their way into one record.
struct Pack {
    packer: Packer,
    note: Note,
}

const BLANK: Note = Note { kind: Kind::Events, first: 0, last: 0, from: 0, to: 0, chapter: None, raw: 0, ends: true, marks: [0; MARKS] };

impl Pack {
    fn new() -> Pack {
        Pack { packer: Packer::new(), note: BLANK }
    }
    fn len(&self) -> usize {
        self.packer.raw
    }
    /// Add an event that starts at number `first`.
    fn add(&mut self, first: u64, ev: &Event, raw: &[u8], before: Option<&State>) {
        let n = &mut self.note;
        if self.packer.raw == 0 {
            *n = Note { first, from: ev.at, ..BLANK };
        }
        (n.last, n.to) = (first + ev.count() - 1, ev.at);
        for w in words(&summary(ev, before)) {
            mark(&mut n.marks, &w);
        }
        self.packer.add(raw);
        self.packer.add(b"\n");
    }
    fn take(&mut self) -> Option<(Note, Vec<u8>)> {
        if self.packer.raw == 0 {
            return None;
        }
        let (content, raw) = self.packer.finish();
        Some((Note { raw, ..self.note }, content))
    }
}

/// Whether history needs a new key to go on at event `seq`. A key costs space, but
/// makes everything after it quicker to reach.
fn needs_key<D: BlockDevice>(log: &mut Log<D>, tier: usize, seq: u64) -> bool {
    let Some(end) = log.history_end(tier).filter(|e| e.last + 1 == seq) else { return true };
    let Some(mut key) = log.entry(tier, end.chapter).filter(|k| k.kind == Kind::Key) else { return true };
    let start = key.pos;
    while !key.ends {
        match log.history_from(tier, key.end()) {
            Some(next) if next.kind == Kind::Key && next.chapter == start => key = next,
            _ => return true,
        }
    }
    let worth = (key.end() - start).clamp(64, 512).min(log.history_size(tier) / 6);
    end.end() - key.end() >= worth
}

/// Where the chapter that starts here ends, and the blocks it surely fits in elsewhere.
fn measure<D: BlockDevice>(log: &mut Log<D>, start: &Entry) -> (u64, u64) {
    let mut at = *start;
    let mut largest = 0;
    let end = loop {
        // As much as the largest record can be lost at the end of a ring.
        largest = largest.max(at.end() - at.pos);
        match log.history_from(at.tier, at.end()) {
            Some(e) if e.kind == Kind::Key && e.chapter == e.pos => break e.pos,
            Some(e) => at = e,
            None => break u64::MAX,
        }
    };
    (end, at.end() - start.pos + largest + 2)
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    More,
    Done,
    /// Nothing fits until the oldest history goes.
    NoRoom,
}

/// Moves the area that was left to history.
struct Archive {
    at: Cursor,
    pack: Pack,
    /// The area's snapshot, how much of it is stored, and the time it's from.
    key: Option<(Vec<u8>, usize, Note)>,
    /// Where its chapter starts. Without one, events can't be used.
    chapter: Option<u64>,
    ready: Option<(Note, Vec<u8>)>,
    read: bool,
}

impl Archive {
    fn new(at: Cursor) -> Archive {
        Archive { at, pack: Pack::new(), key: None, chapter: None, ready: None, read: false }
    }

    fn step<D: BlockDevice>(&mut self, log: &mut Log<D>, erasing: &Erasing) -> Result<Step, AppendError> {
        if let Some((note, content)) = &self.ready {
            let Some(pos) = log.put_history(0, Note { chapter: self.chapter, ..*note }, content)? else { return Ok(Step::NoRoom) };
            self.chapter = self.chapter.or(Some(pos));
            if note.kind == Kind::Events {
                log.archived(note.last);
            }
            self.ready = None;
            return Ok(Step::More);
        }
        if let Some((bytes, done, note)) = &mut self.key {
            let part = &bytes[*done..bytes.len().min(*done + RECORD)];
            *done += part.len();
            let mut p = Packer::new();
            p.add(part);
            let (content, raw) = p.finish();
            let ends = *done == bytes.len();
            self.ready = Some((Note { raw, ends, ..*note }, content));
            if ends {
                self.key = None;
            }
            return Ok(Step::More);
        }
        if self.read {
            self.ready = self.pack.take().filter(|_| self.chapter.is_some());
            if self.ready.is_some() {
                return Ok(Step::More);
            }
            log.archived(log.base() - 1);
            return match log.commit_history() {
                // The next checkpoint takes it along.
                Ok(()) | Err(AppendError::Full) => Ok(Step::Done),
                Err(e) => Err(e),
            };
        }
        let mut size = 0;
        while size < STEP && self.ready.is_none() {
            match log.read(&mut self.at)? {
                Some(Piece::Snapshot { seq, bytes }) => {
                    let through = log.history().through();
                    let end = log.history_end(0);
                    if through >= seq {
                        // We were interrupted. Go on where we were, if that is still there.
                        let chapter = end.filter(|e| e.last == through).map(|e| e.chapter);
                        self.chapter = chapter.filter(|c| log.entry(0, *c).is_some());
                    } else if needs_key(log, 0, seq) {
                        let bytes = if erasing.is_empty() { bytes } else { erasing.snapshot(&bytes, seq) };
                        let now = time_of(&bytes);
                        // It's how things were right after the event before `seq`.
                        let note = Note { kind: Kind::Key, first: seq - 1, last: seq - 1, from: now, to: now, ..BLANK };
                        self.key = Some((bytes, 0, note));
                    } else {
                        self.chapter = end.map(|e| e.chapter);
                    }
                    return Ok(Step::More);
                }
                Some(Piece::Events { first, events }) => {
                    let through = log.history().through();
                    for (n, raw) in (first..).zip(events).filter(|(n, _)| *n > through) {
                        let Ok(mut ev) = serde_json::from_slice::<Event>(&raw) else { continue };
                        size += raw.len();
                        let raw = if erasing.redact(n, &mut ev) { to_json(&ev) } else { raw };
                        self.pack.add(n, &ev, &raw, None);
                    }
                    if self.pack.len() >= RECORD {
                        self.ready = self.pack.take().filter(|_| self.chapter.is_some());
                    }
                }
                Some(Piece::Damaged) => {}
                None => {
                    self.read = true;
                    break;
                }
            }
        }
        Ok(Step::More)
    }
}

fn to_json(ev: &Event) -> Vec<u8> {
    serde_json::to_vec(ev).unwrap_or_default()
}

/// Ticks in a row that will be one event.
struct Run {
    name: String,
    by: Actor,
    first: u64,
    at: u64,
    times: u64,
    before: Option<Rc<View>>,
}

/// Moves the oldest chapter of a ring to the next one, with fewer ticks.
struct Thin {
    tier: usize,
    start: u64,
    next: u64,
    /// Whether the other ring needs this chapter's key.
    keep_key: bool,
    key: Vec<u8>,
    state: Option<State>,
    /// Lines of the record at hand, and how far we are.
    lines: Vec<u8>,
    done: usize,
    run: Option<Run>,
    pack: Pack,
    chapter: Option<u64>,
    /// The rest can't be read or written.
    broken: bool,
}

impl Thin {
    fn new<D: BlockDevice>(log: &mut Log<D>, start: &Entry) -> Thin {
        let to = start.tier + 1;
        let keep_key = needs_key(log, to, start.last + 1);
        let chapter = if keep_key { None } else { log.history_end(to).map(|e| e.chapter) };
        Thin {
            tier: start.tier, start: start.pos, next: start.pos, keep_key, key: vec![], state: None, lines: vec![], done: 0,
            run: None, pack: Pack::new(), chapter, broken: false,
        }
    }

    fn put<D: BlockDevice>(&mut self, log: &mut Log<D>, note: Note, content: &[u8]) -> Result<(), AppendError> {
        match log.put_history(self.tier + 1, Note { chapter: self.chapter, ..note }, content)? {
            Some(pos) => self.chapter = self.chapter.or(Some(pos)),
            None => self.broken = true,
        }
        Ok(())
    }

    fn step<D: BlockDevice>(&mut self, log: &mut Log<D>) -> Result<Step, AppendError> {
        if !self.broken && self.done < self.lines.len() {
            self.events(log)?;
            return Ok(Step::More);
        }
        let entry = log.history_from(self.tier, self.next).filter(|e| !self.broken && e.chapter == self.start);
        let Some(e) = entry else {
            self.end_run();
            if let Some((note, content)) = self.pack.take().filter(|_| !self.broken && self.chapter.is_some()) {
                self.put(log, note, &content)?;
            }
            let first = log.entry(self.tier, self.start);
            let end = first.map_or(self.next, |f| measure(log, &f).0);
            log.drop_history(self.tier, end);
            return match log.commit_history() {
                Ok(()) | Err(AppendError::Full) => Ok(Step::Done),
                Err(e) => Err(e),
            };
        };
        self.next = e.end();
        let Some(content) = log.content(&e) else {
            self.broken = true;
            return Ok(Step::More);
        };
        let Ok(raw) = decompress_to_vec_with_limit(&content, e.raw as usize) else {
            self.broken = true;
            return Ok(Step::More);
        };
        if e.kind == Kind::Key {
            if self.keep_key {
                let note = Note { kind: Kind::Key, first: e.first, last: e.last, from: e.from, to: e.to, ends: e.ends, raw: e.raw, ..BLANK };
                self.put(log, note, &content)?;
            }
            self.key.extend_from_slice(&raw);
            if e.ends {
                self.state = read_state(&core::mem::take(&mut self.key));
                self.broken |= self.state.is_none();
            }
        } else {
            // Without what came before it, this means nothing.
            self.broken |= self.state.as_ref().is_none_or(|s| s.events + 1 != e.first);
            (self.lines, self.done) = (raw, 0);
        }
        Ok(Step::More)
    }

    fn events<D: BlockDevice>(&mut self, log: &mut Log<D>) -> Result<(), AppendError> {
        let stop = self.done + STEP;
        while self.done < self.lines.len().min(stop) {
            let rest = &self.lines[self.done..];
            let line = &rest[..rest.iter().position(|b| *b == b'\n').unwrap_or(rest.len())];
            self.done += line.len() + 1;
            let (Ok(ev), Some(state)) = (serde_json::from_slice::<Event>(line), &mut self.state) else {
                self.broken = true;
                return Ok(());
            };
            let tick = match &ev.body {
                Body::AppRan { name, input: Input::Tick, heard: None, gave: 0, .. } => Some(name),
                _ => None,
            };
            if let (Some(name), Some(run)) = (tick, &mut self.run) {
                if run.name == *name && run.by == ev.by && (self.tier > 0 || run.at / 1000 == ev.at / 1000) {
                    run.at = ev.at;
                    run.times += ev.count();
                    state.apply(&ev);
                    continue;
                }
            }
            let first = state.events + 1;
            if let Some(name) = tick {
                let run = Run {
                    name: name.clone(), by: ev.by.clone(), first, at: ev.at, times: ev.count(), before: state.views.get(name).cloned(),
                };
                self.end_run();
                self.run = Some(run);
            } else {
                self.end_run();
                self.pack.add(first, &ev, &to_json(&ev), self.state.as_ref());
            }
            if let Some(s) = &mut self.state {
                s.apply(&ev);
            }
            if self.pack.len() >= RECORD {
                if let Some((note, content)) = self.pack.take() {
                    self.put(log, note, &content)?;
                }
            }
        }
        Ok(())
    }

    fn end_run(&mut self) {
        let Some(r) = self.run.take() else { return };
        let after = self.state.as_ref().and_then(|s| s.views.get(&r.name));
        let changes = match (&r.before, after) {
            (Some(a), Some(b)) => fos_app::diff(&a.vars, &b.vars),
            _ => vec![],
        };
        let body = Body::AppRan { name: r.name, input: Input::Tick, changes, heard: None, gave: 0, times: r.times };
        let ev = Event { at: r.at, by: r.by, body };
        self.pack.add(r.first, &ev, &to_json(&ev), None);
    }
}

/// Files whose content must go from history, up to an event.
#[derive(Clone, Default, PartialEq)]
struct Erasing(Vec<(String, u64)>);

const ERASED: &str = "(erased)";

impl Erasing {
    fn of(state: &State) -> Erasing {
        Erasing(state.erasing.iter().map(|(p, n)| (p.clone(), *n)).collect())
    }
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    fn has(&self, path: &str, n: u64) -> bool {
        self.0.iter().any(|(p, last)| p == path && n <= *last)
    }

    /// Take what the files held out of event number `n`. True if there was something.
    fn redact(&self, n: u64, ev: &mut Event) -> bool {
        if self.is_empty() {
            return false;
        }
        let read = |text: &String| self.0.iter().find(|(p, last)| n <= *last && text.starts_with(&format!("{p} contains:"))).map(|(p, _)| p);
        match &mut ev.body {
            Body::FileWritten { path, content } if self.has(path, n) && !content.is_empty() => content.clear(),
            Body::FileEdited { path, start, end, text } if self.has(path, n) && *end > 0 => {
                (*start, *end) = (0, 0);
                text.clear();
            }
            Body::TurnFeedback { text, .. } => match read(text) {
                Some(p) => *text = format!("{p} contained: {ERASED}"),
                None => return false,
            },
            _ => return false,
        }
        true
    }

    fn state(&self, s: &mut State, seq: u64) -> bool {
        let mut found = false;
        for (path, last) in &self.0 {
            if let Some(f) = s.files.get_mut(path).filter(|f| seq <= last + 1 && !f.content.is_empty()) {
                f.content = "".into();
                found = true;
            }
            for t in s.turns.values_mut().flat_map(|t| &mut t.feedback) {
                if t.starts_with(&format!("{path} contains:")) {
                    *t = format!("{path} contained: {ERASED}");
                    found = true;
                }
            }
        }
        found
    }

    fn snapshot(&self, bytes: &[u8], seq: u64) -> Vec<u8> {
        if let Some(mut s) = read_state(bytes) {
            if self.state(&mut s, seq) {
                return write_state(&s);
            }
        }
        bytes.to_vec()
    }
}

/// Takes files out of the history that is already stored.
struct Erase {
    what: Erasing,
    tier: usize,
    next: u64,
    /// Then clear unused space, which still has what was there before.
    wipe: Option<u64>,
    seen: [u64; TIERS],
}

impl Erase {
    fn step<D: BlockDevice>(&mut self, log: &mut Log<D>) -> Result<Step, AppendError> {
        if let Some(from) = self.wipe {
            // Records that were added have moved the unused space.
            let used = log.history().used();
            let from = if used == self.seen { from } else { 0 };
            self.seen = used;
            self.wipe = log.wipe_unused(from)?;
            return Ok(if self.wipe.is_none() { Step::Done } else { Step::More });
        }
        let Some(e) = log.history_from(self.tier, self.next) else {
            (self.tier, self.next) = (self.tier + 1, 0);
            if self.tier == TIERS {
                self.wipe = Some(0);
            }
            return Ok(Step::More);
        };
        self.next = e.end();
        if e.kind == Kind::Events {
            let Some(raw) = unpack(log, &e) else { return Ok(Step::More) };
            let mut p = Packer::new();
            let mut n = e.first;
            let mut found = false;
            for line in raw.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
                let ev = serde_json::from_slice::<Event>(line).ok().map(|mut ev| (self.what.redact(n, &mut ev), ev));
                n += ev.as_ref().map_or(1, |(_, ev)| ev.count());
                match ev {
                    Some((true, ev)) => {
                        found = true;
                        p.add(&to_json(&ev));
                    }
                    _ => p.add(line),
                }
                p.add(b"\n");
            }
            if found {
                let (content, raw) = p.finish();
                self.rewrite(log, &e, raw, &content)?;
            }
            return Ok(Step::More);
        }
        // A key: put its parts together, and cut the same places out of each.
        let mut parts = vec![e];
        while let Some(more) = log.history_from(self.tier, self.next).filter(|m| m.kind == Kind::Key && m.chapter == e.pos) {
            self.next = more.end();
            parts.push(more);
        }
        let mut raws = vec![];
        for p in &parts {
            let Some(raw) = unpack(log, p) else { return Ok(Step::More) };
            raws.push(raw);
        }
        let Some(mut state) = read_state(&raws.concat()) else { return Ok(Step::More) };
        if self.what.state(&mut state, e.last + 1) {
            let new = write_state(&state);
            let mut done = 0;
            for (i, (part, raw)) in parts.iter().zip(&raws).enumerate() {
                // What is left over goes in the last part, which can't need more than all did.
                let end = if i + 1 == parts.len() { new.len() } else { new.len().min(done + raw.len()) };
                let mut p = Packer::new();
                p.add(&new[done..end]);
                let (content, raw) = p.finish();
                done = end;
                self.rewrite(log, part, raw, &content)?;
            }
        }
        Ok(Step::More)
    }

    /// If it doesn't fit, it goes entirely: erasing was asked for, and comes first.
    fn rewrite<D: BlockDevice>(&self, log: &mut Log<D>, e: &Entry, raw: u32, content: &[u8]) -> Result<(), AppendError> {
        if !log.rewrite_history(e, raw, content)? {
            log.rewrite_history(e, 0, &[])?;
        }
        Ok(())
    }
}

/// Looks after the log. Each step takes a few milliseconds at most.
#[derive(Default)]
pub(crate) struct Keeper {
    freeze: Option<Dump>,
    archive: Option<Archive>,
    thin: Option<Thin>,
    erase: Option<Erase>,
    /// Bytes of the latest snapshot.
    dumped: usize,
    written: usize,
    /// History can't go on until the next checkpoint.
    stuck: bool,
    /// Goes up when old positions in history may no longer be right.
    pub moved: u64,
    scrub: (usize, u64, u64),
}

impl Keeper {
    /// `dumped` is the size of the snapshot we started from.
    pub fn new(dumped: usize) -> Keeper {
        Keeper { dumped, ..Default::default() }
    }

    /// Do one step. The result is a file that is now erased, if any.
    pub fn step<D: BlockDevice>(&mut self, log: &mut Log<D>, state: &State, now: u64) -> Result<Option<Vec<String>>, AppendError> {
        if let Some(t) = &mut self.thin {
            if t.step(log)? == Step::Done {
                self.thin = None;
                self.moved += 1;
            }
            return Ok(None);
        }
        if let Some(dump) = &mut self.freeze {
            let r = match dump.next(RECORD) {
                Some(bytes) => {
                    self.written += bytes.len();
                    log.write_checkpoint(&bytes)
                }
                None => {
                    self.freeze = None;
                    self.dumped = self.written;
                    log.finish_checkpoint()
                }
            };
            if r == Err(AppendError::Full) {
                // The live area is as it was. When that is full, there's another way.
                self.freeze = None;
                log.abandon_checkpoint();
                return Ok(None);
            }
            return r.map(|()| None);
        }
        if self.need_room(log)? {
            return Ok(None);
        }
        let erasing = Erasing::of(state);
        if self.archive.is_none() {
            self.archive = log.unarchived().map(Archive::new);
        }
        if let Some(a) = self.archive.as_mut().filter(|_| !self.stuck) {
            match a.step(log, &erasing)? {
                Step::More => {}
                Step::Done => self.archive = None,
                Step::NoRoom if log.history().pending() => match log.commit_history() {
                    // Only a checkpoint can go on from here, so the rest of this area is lost.
                    Err(AppendError::Full) => self.stuck = true,
                    r => r?,
                },
                Step::NoRoom => {
                    // This is larger than all of history. Start over from here.
                    for tier in 0..TIERS {
                        log.drop_history(tier, u64::MAX);
                    }
                    (a.chapter, a.key, a.ready) = (None, None, None);
                    self.moved += 1;
                }
            }
            return Ok(None);
        }
        // What is to be erased must be out of the live area first.
        let waiting = erasing.0.iter().any(|(_, n)| *n >= log.base());
        let used = log.used_percent();
        let small = (self.dumped.max(state.stored_bytes()) as u64 * 100 / log.capacity_bytes()) * 2;
        if waiting || self.stuck || used >= 50 && used > small {
            (self.archive, self.stuck) = (None, false);
            log.begin_checkpoint()?;
            self.freeze = Some(Dump::new(state));
            self.written = 0;
            return Ok(None);
        }
        if !erasing.is_empty() {
            let new = || Erase { what: erasing.clone(), tier: 0, next: 0, wipe: None, seen: [0; TIERS] };
            let e = self.erase.get_or_insert_with(new);
            if e.what != erasing {
                *e = new();
            }
            if e.step(log)? == Step::Done {
                self.erase = None;
                self.moved += 1;
                return Ok(Some(erasing.0.into_iter().map(|(p, _)| p).collect()));
            }
            return Ok(None);
        }
        // Reading everything now and then finds damage while the other copy is good.
        let (tier, pos, last) = self.scrub;
        if now >= last + SCRUB_MS {
            self.scrub = match log.history_from(tier, pos) {
                Some(e) => {
                    log.content(&e);
                    (tier, e.end(), now)
                }
                None => ((tier + 1) % TIERS, 0, now),
            };
        }
        Ok(None)
    }

    /// Make room in history before it's needed. True if that was the step.
    fn need_room<D: BlockDevice>(&mut self, log: &mut Log<D>) -> Result<bool, AppendError> {
        let short = |log: &Log<D>, t: usize| log.history_used(t) > 0 && log.history_free(t) < log.history_size(t) / 8;
        let Some(mut tier) = (0..TIERS).find(|t| short(log, *t)) else { return Ok(false) };
        loop {
            let Some(start) = log.history_start(tier) else {
                log.drop_history(tier, u64::MAX);
                break;
            };
            let (end, needs) = measure(log, &start);
            let whole = start.kind == Kind::Key && start.chapter == start.pos;
            if tier + 1 == TIERS || !whole || needs > log.history_size(tier + 1) {
                log.drop_history(tier, end);
                break;
            }
            if log.history_free(tier + 1) >= needs {
                if let Some(a) = self.archive.as_mut().filter(|a| tier == 0 && a.chapter == Some(start.pos)) {
                    // Its beginning is about to go, so the rest of this area can't be used.
                    (a.chapter, a.key, a.ready) = (None, None, None);
                }
                self.thin = Some(Thin::new(log, &start));
                return Ok(true);
            }
            tier += 1;
        }
        self.moved += 1;
        match log.commit_history() {
            Ok(()) => Ok(true),
            // Until the next checkpoint, this frees nothing.
            Err(AppendError::Full) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// The live area is full. Commit what the state has with a snapshot of it.
    pub fn overflow<D: BlockDevice>(&mut self, log: &mut Log<D>, state: &State, extra: &[Vec<u8>]) -> Result<(), AppendError> {
        self.freeze = None;
        log.abandon_checkpoint();
        // The other area is about to be overwritten, so move it to history first.
        let mut steps = 0;
        while !self.stuck && steps < 1 << 20 && (log.unarchived().is_some() || self.archive.is_some() || self.thin.is_some()) {
            self.step(log, state, 0)?;
            steps += 1;
        }
        if self.thin.take().is_some() {
            log.revert_history();
        }
        (self.archive, self.stuck) = (None, false);
        let bytes = write_state(state);
        self.dumped = bytes.len();
        log.checkpoint(&bytes, extra)
    }

    pub fn idle(&self) -> bool {
        self.freeze.is_none() && self.archive.is_none() && self.thin.is_none() && self.erase.is_none()
    }
}
