//! Keeps the log small and the past whole, in small steps between other work.
//!
//! When the live area is half full, a snapshot of the state goes to the other
//! area, piece by piece. Then the area that was left moves to history: its
//! snapshot as a key, its events packed. Old history is thinned: ticks in a row
//! become one event with the same effect, first those within a second, later
//! whole runs. Replaying thinned history gives exactly the same states.
use crate::{
    state::{about, forget_answer, forget_result, gone, summary, File, State, View},
    types::*,
};
use alloc::{
    collections::btree_map::IntoIter,
    rc::Rc,
    string::String,
    vec,
    vec::Vec,
};
use fos_app::Input;
use fos_log::{
    history::{mark, Entry, Fits, Kind, Note, Rewrite, Wipe, MARKS, TIERS},
    AppendError, BlockDevice, Cursor, Log, Packed, Packer, Piece,
};
use serde::{Deserialize, Serialize};

/// Most bytes in one record of history, before packing.
const RECORD: usize = 256 << 10;
/// Bytes to handle in one step.
const STEP: usize = 32 << 10;
const SCRUB_MS: u64 = 10_000;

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

const BLANK: Note = Note { kind: Kind::Events, first: 0, last: 0, from: 0, to: 0, chapter: None, ends: true, marks: [0; MARKS] };

impl Pack {
    fn new() -> Pack {
        Pack { packer: Packer::default(), note: BLANK }
    }
    fn len(&self) -> usize {
        self.packer.len()
    }
    /// Add an event that starts at number `first`.
    fn add(&mut self, first: u64, ev: &Event, raw: &[u8], before: Option<&State>) {
        let n = &mut self.note;
        if self.packer.is_empty() {
            *n = Note { first, from: ev.at, ..BLANK };
        }
        (n.last, n.to) = (first + ev.count() - 1, ev.at);
        for w in words(&summary(ev, before)) {
            mark(&mut n.marks, &w);
        }
        self.packer.add(raw);
        self.packer.add(b"\n");
    }
    fn take(&mut self) -> Option<(Note, Packed)> {
        (!self.packer.is_empty()).then(|| (self.note, self.packer.finish()))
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
    ready: Option<(Note, Packed)>,
    read: bool,
}

impl Archive {
    fn new(at: Cursor) -> Archive {
        Archive { at, pack: Pack::new(), key: None, chapter: None, ready: None, read: false }
    }

    fn step<D: BlockDevice>(&mut self, log: &mut Log<D>) -> Result<Step, AppendError> {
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
            let ends = *done == bytes.len();
            self.ready = Some((Note { ends, ..*note }, Packed::of(part)));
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
                        let Ok(ev) = serde_json::from_slice::<Event>(&raw) else { continue };
                        size += raw.len();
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
    screen: u64,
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
    /// Its parts that are still to be moved.
    parts: vec::IntoIter<(Entry, Packed)>,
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
            tier: start.tier, start: start.pos, next: start.pos, keep_key, key: vec![], parts: vec![].into_iter(), state: None, lines: vec![], done: 0,
            run: None, pack: Pack::new(), chapter, broken: false,
        }
    }

    fn put<D: BlockDevice>(&mut self, log: &mut Log<D>, note: Note, content: &Packed) -> Result<(), AppendError> {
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
        if let Some((e, packed)) = self.parts.next().filter(|_| !self.broken) {
            self.next = e.end();
            let Some(raw) = packed.open() else {
                self.broken = true;
                return Ok(Step::More);
            };
            if self.keep_key {
                let note = Note { kind: Kind::Key, first: e.first, last: e.last, from: e.from, to: e.to, ends: e.ends, ..BLANK };
                self.put(log, note, &packed)?;
            }
            self.key.extend_from_slice(&raw);
            if e.ends {
                self.state = read_state(&core::mem::take(&mut self.key));
                self.broken |= self.state.is_none();
            }
            return Ok(Step::More);
        }
        let entry = log.history_from(self.tier, self.next).filter(|e| !self.broken && e.chapter == self.start);
        let Some(e) = entry else {
            self.end_run();
            if let Some((note, content)) = self.pack.take().filter(|_| !self.broken && self.chapter.is_some()) {
                self.put(log, note, &content)?;
            }
            let first = log.entry(self.tier, self.start);
            let end = first.map_or(self.next, |f| log.chapter_end(&f));
            log.drop_history(self.tier, end);
            return match log.commit_history() {
                Ok(()) | Err(AppendError::Full) => Ok(Step::Done),
                Err(e) => Err(e),
            };
        };
        self.next = e.end();
        if e.kind == Kind::Key {
            let parts = log.key(&e);
            self.broken |= parts.is_none();
            self.parts = parts.unwrap_or_default().into_iter();
        } else if let Some(raw) = log.content(&e) {
            // Without what came before it, this means nothing.
            self.broken |= self.state.as_ref().is_none_or(|s| s.events + 1 != e.first);
            (self.lines, self.done) = (raw, 0);
        } else {
            self.broken = true;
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
            let tick = match &ev {
                Event { cause: None, body: Body::AppRan { name, input: Input::Tick, heard: None, gave: 0, .. }, .. } => Some(name),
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
                    name: name.clone(), by: ev.by.clone(), screen: ev.screen, first, at: ev.at, times: ev.count(), before: state.views.get(name).cloned(),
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
        let ev = Event { at: r.at, by: r.by, cause: None, asker: None, screen: r.screen, body };
        self.pack.add(r.first, &ev, &to_json(&ev), None);
    }
}

/// Files whose content must go from history, up to an event.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Erasing(Vec<(String, u64)>);

impl Erasing {
    pub fn of(state: &State) -> Erasing {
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
        match &mut ev.body {
            Body::FileWritten { path, content } if self.has(path, n) && !content.is_empty() => content.clear(),
            Body::FileEdited { path, start, end, text } if self.has(path, n) && (*end > 0 || !text.is_empty()) => {
                (*start, *end) = (0, 0);
                text.clear();
            }
            Body::TurnFeedback { text, did, of, .. } => {
                let old = self.0.iter().filter(|(_, last)| n <= *last);
                return old.fold(false, |found, (p, _)| forget_result(did, text, of, p) | found);
            }
            // A service may repeat what it was asked, and that had what the agent read.
            Body::EffectRetry { reason, .. } if self.0.iter().any(|(_, last)| n <= *last) => return gone(reason),
            Body::EffectFinished { result, of, .. } if self.0.iter().any(|(p, last)| n <= *last && about(of, p)) => return forget_answer(result),
            _ => return false,
        }
        true
    }

    /// The same for a state from before event `seq`.
    pub fn state(&self, s: &mut State, seq: u64) -> bool {
        let mut found = false;
        for (path, _) in self.0.iter().filter(|(_, last)| seq <= last + 1) {
            if let Some(f) = s.files.get_mut(path).filter(|f| !f.content.is_empty()) {
                f.content = "".into();
                found = true;
            }
            for t in s.turns.values_mut().flat_map(|t| &mut t.feedback) {
                found |= t.forget(path);
            }
        }
        found
    }
}

/// Packed so that it fits there, if there's a way. Older records have no room to spare.
fn pack_for(e: &Entry, raw: &[u8]) -> Option<Packed> {
    let packed = Packed::of(raw);
    if e.fits(&packed) { Some(packed) } else { Some(packed.tighter()).filter(|p| e.fits(p)) }
}

/// Cut a state into parts that fit there, at the same lengths as before if possible. What
/// packed well may be gone, and other things take its place. Then a part gets as much as
/// fits, and the next ones have to take the rest.
fn cut_again(new: &[u8], parts: &[(Entry, usize)]) -> Option<Vec<Packed>> {
    let mut out = vec![];
    let (mut done, mut goal) = (0, 0);
    for (i, (part, len)) in parts.iter().enumerate() {
        goal = if i + 1 == parts.len() { new.len() } else { new.len().min(goal + len) };
        let mut packed = pack_for(part, &new[done..goal]);
        let mut end = goal;
        if packed.is_none() {
            // Every try packs it again, so this only gets close.
            let (mut fits, mut too_far) = (done, goal);
            packed = Some(Packed::default());
            for _ in 0..7 {
                let middle = (fits + too_far) / 2;
                let p = Packed::of(&new[done..middle]);
                if part.fits(&p) {
                    (fits, packed) = (middle, Some(p));
                } else {
                    too_far = middle;
                }
            }
            end = fits;
        }
        out.push(packed?);
        done = end;
    }
    (done == new.len()).then_some(out)
}

/// Takes files out of the history that is already stored.
struct Erase {
    what: Erasing,
    tier: usize,
    next: u64,
    /// Then clear unused space, which still has what was there before.
    wipe: Option<Wipe>,
    /// Not every block could be checked or written, in both mirrors. Whatever is there could
    /// have some of it once it works again.
    unsure: bool,
}

/// Until the next try to erase something, if a part of the disk is broken.
const TRY_AGAIN_MS: u64 = 600_000;

impl Erase {
    fn step<D: BlockDevice>(&mut self, log: &mut Log<D>) -> Result<Step, AppendError> {
        if let Some(wipe) = &mut self.wipe {
            let done = log.wipe_unused(wipe)?;
            self.look(log);
            self.unsure |= done && log.one_sided();
            return Ok(if done { Step::Done } else { Step::More });
        }
        let next = log.clear_history_to(self.tier, self.next)?;
        self.look(log);
        let Some(e) = next else {
            (self.tier, self.next) = (self.tier + 1, 0);
            if self.tier == TIERS {
                self.wipe = Some(Wipe::default());
            }
            return Ok(Step::More);
        };
        self.next = e.end();
        if e.kind == Kind::Events {
            let Some(raw) = log.content(&e) else { return self.empty(log, &[e]) };
            self.look(log);
            let mut p = Packer::default();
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
                let content = p.finish();
                let mut done = log.rewrite_history(&[(e, content.clone())])?;
                if done == Rewrite::TooLarge {
                    // Older records have no room to spare.
                    done = log.rewrite_history(&[(e, content.tighter())])?;
                }
                if done == Rewrite::TooLarge {
                    return self.empty(log, &[e]);
                }
                self.unsure |= done == Rewrite::Broken;
            }
            return Ok(Step::More);
        }
        // A key: put its parts together, and cut the same places out of each. What is
        // between them is cleared.
        let mut parts = vec![e];
        loop {
            let more = log.clear_history_to(self.tier, self.next)?;
            self.look(log);
            let Some(more) = more.filter(|m| m.kind == Kind::Key && m.chapter == e.chapter) else { break };
            self.next = more.end();
            parts.push(more);
        }
        let whole = log.key(&e).and_then(|key| {
            let raws = key.iter().map(|(_, p)| p.open()).collect::<Option<Vec<_>>>()?;
            Some((read_state(&raws.concat())?, raws))
        });
        let Some((mut state, raws)) = whole else { return self.empty(log, &parts) };
        self.look(log);
        if self.what.state(&mut state, e.last + 1) {
            let new = write_state(&state);
            let old: Vec<(Entry, usize)> = parts.iter().copied().zip(raws.iter().map(Vec::len)).collect();
            // If nothing fits, it goes entirely, like what can't be read.
            let cut = cut_again(&new, &old).unwrap_or_else(|| vec![Packed::default(); parts.len()]);
            // Together, because a new part and an old one are no state.
            self.unsure |= log.rewrite_history(&parts.into_iter().zip(cut).collect::<Vec<_>>())? != Rewrite::Done;
        }
        Ok(Step::More)
    }

    /// Whether the last call could write all that it had to. A copy that it couldn't write can
    /// have anything that was there before, whatever it should have.
    fn look<D: BlockDevice>(&mut self, log: &Log<D>) {
        self.unsure |= log.history().repair().failed;
    }

    /// What doesn't fit or can't be read goes entirely: erasing was asked for, and comes
    /// first. Nobody can say what is in there, and it's of no use to anyone else.
    fn empty<D: BlockDevice>(&mut self, log: &mut Log<D>, records: &[Entry]) -> Result<Step, AppendError> {
        self.unsure |= log.rewrite_history(&records.iter().map(|e| (*e, Packed::default())).collect::<Vec<_>>())? != Rewrite::Done;
        Ok(Step::More)
    }
}

/// Looks after the log. Each step takes a few milliseconds at most.
#[derive(Default)]
pub(crate) struct Keeper {
    freeze: Option<Dump>,
    archive: Option<Archive>,
    thin: Option<Thin>,
    erase: Option<Erase>,
    /// What couldn't be erased for sure, and when to try again.
    again: Option<(Erasing, u64)>,
    /// There was a checkpoint to clear the area that was live, before this try.
    moved_on: bool,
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
        if self.archive.is_none() {
            self.archive = log.unarchived().map(Archive::new);
        }
        if let Some(a) = self.archive.as_mut().filter(|_| !self.stuck) {
            match a.step(log)? {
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
        let erasing = Erasing::of(state);
        let waiting = erasing.0.iter().any(|(_, n)| *n >= log.live_from());
        let used = log.used_percent();
        let small = (self.dumped.max(state.stored_bytes()) as u64 * 100 / log.capacity_bytes()) * 2;
        let due = !erasing.is_empty() && self.again.as_ref().is_none_or(|(what, at)| *what != erasing || now >= *at);
        // Once for each try, because the other area can be broken too.
        let one_sided = due && self.erase.is_none() && !self.moved_on && log.live_one_sided();
        if waiting || self.stuck || one_sided || used >= 50 && used > small {
            self.moved_on |= one_sided;
            (self.archive, self.stuck) = (None, false);
            log.begin_checkpoint()?;
            self.freeze = Some(Dump::new(state));
            self.written = 0;
            return Ok(None);
        }
        if due {
            let new = || Erase { what: erasing.clone(), tier: 0, next: 0, wipe: None, unsure: false };
            let e = self.erase.get_or_insert_with(new);
            if e.what != erasing {
                *e = new();
            }
            if e.step(log)? == Step::Done {
                self.moved += 1;
                self.moved_on = false;
                self.again = self.erase.take().filter(|e| e.unsure).map(|e| (e.what, now + TRY_AGAIN_MS));
                if self.again.is_some() {
                    return Ok(None);
                }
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
                    log.key(&e);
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
            let whole = start.kind == Kind::Key && start.chapter == start.pos;
            let fits = if tier + 1 < TIERS && whole { log.chapter_fits(&start, tier + 1) } else { Fits::Never };
            if fits == Fits::Never {
                let end = log.chapter_end(&start);
                log.drop_history(tier, end);
                break;
            }
            if fits == Fits::Now {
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
