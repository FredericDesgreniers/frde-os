//! Looking at the past: the state as it was at any moment that is still kept.
use crate::{
    archive::{read_state, words},
    diary::{told_at_all, Told},
    state::{summary, State},
    types::*,
};
use alloc::{string::String, vec, vec::Vec};
use fos_app::Input;
use serde::{Deserialize, Serialize};
use fos_log::{
    history::{marked, Entry, Kind, Moment, TIERS},
    BlockDevice, Cursor, Log, Piece,
};

/// Keep a copy of the state every so many events, so that stepping around is quick.
const COPIES: usize = 24;
/// Records to unpack in one search.
const LOOK_AT: usize = 24;
/// Records to pass by in one search.
const PASS_BY: usize = 3000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// A chapter in a ring.
    Ring(usize, u64),
    /// An area, by the event it started after, up to an event.
    Area(u64, u64),
}

/// A stretch of the past, unpacked.
pub(crate) struct Loaded {
    place: Place,
    /// States at some points, with how many events led there. The first is the start.
    states: Vec<(usize, State)>,
    pub events: Vec<Event>,
    /// The number of each event, or of the last tick in it.
    pub numbers: Vec<u64>,
}

impl Loaded {
    fn new(place: Place, start: State) -> Loaded {
        Loaded { place, states: vec![(0, start)], events: vec![], numbers: vec![] }
    }

    pub fn start(&self) -> &State {
        &self.states[0].1
    }

    fn add(&mut self, ev: Event) {
        let last = self.numbers.last().copied().unwrap_or(self.start().events);
        self.numbers.push(last + ev.count());
        self.events.push(ev);
    }

    /// Copies of the state at regular distances.
    fn index(&mut self) {
        let every = (self.events.len() / COPIES).max(500);
        let mut s = self.start().clone();
        for (i, ev) in self.events.iter().enumerate() {
            if i > 0 && i % every == 0 {
                self.states.push((i, s.clone()));
            }
            s.apply(ev);
        }
    }

    /// How many of the events had happened at a moment.
    fn until(&self, when: Moment) -> usize {
        match when {
            Moment::Event(n) => self.numbers.partition_point(|x| *x <= n),
            Moment::Time(at) => self.events.partition_point(|e| e.at <= at),
        }
    }

    fn has(&self, when: Moment) -> bool {
        match when {
            Moment::Event(n) => self.start().events <= n && self.numbers.last().is_some_and(|l| n <= *l),
            Moment::Time(at) => self.start().now <= at && self.events.last().is_some_and(|e| at <= e.at),
        }
    }

    /// Whether it goes up to event `n`. If not, something between is damaged.
    pub fn reaches(&self, n: u64) -> bool {
        self.numbers.last().copied().unwrap_or(self.start().events) >= n
    }

    /// The next event after number `n`, or the last tick of a row.
    pub fn after(&self, n: u64) -> Option<u64> {
        let from = self.numbers.partition_point(|x| *x <= n);
        let ticks = self.events[from..].iter().take_while(|e| matches!(e.body, Body::AppRan { input: Input::Tick, .. })).count();
        self.numbers.get(from + ticks.max(1) - 1).copied()
    }

    pub fn state(&self, when: Moment) -> State {
        let n = self.until(when);
        let near = self.states.partition_point(|(i, _)| *i <= n);
        let (from, start) = &self.states[near.saturating_sub(1)];
        let mut s = start.clone();
        for ev in &self.events[*from..n] {
            s.apply(ev);
        }
        s
    }
}

fn load_ring<D: BlockDevice>(log: &mut Log<D>, found: &Entry) -> Option<Loaded> {
    let mut key = vec![];
    let mut at = log.entry(found.tier, found.chapter).filter(|e| e.kind == Kind::Key)?;
    loop {
        key.extend_from_slice(&log.content(&at)?);
        if at.ends {
            break;
        }
        at = log.history_from(at.tier, at.end()).filter(|e| e.kind == Kind::Key && e.chapter == found.chapter)?;
    }
    let mut out = Loaded::new(Place::Ring(found.tier, found.chapter), read_state(&key)?);
    let mut next = out.start().events + 1;
    while let Some(e) = log.history_from(at.tier, at.end()).filter(|e| e.chapter == found.chapter && e.first == next) {
        let Some(raw) = log.content(&e) else { break };
        let lines = raw.split(|b| *b == b'\n').filter(|l| !l.is_empty());
        let Ok(events) = lines.map(serde_json::from_slice::<Event>).collect::<Result<Vec<_>, _>>() else { break };
        // Erasing can have emptied it. The numbers after it would be too low then.
        if events.iter().map(Event::count).sum::<u64>() != e.last + 1 - e.first {
            break;
        }
        events.into_iter().for_each(|ev| out.add(ev));
        next = e.last + 1;
        at = e;
    }
    Some(out)
}

/// The start of an area, and the rest of it if that is wanted.
fn load_area<D: BlockDevice>(log: &mut Log<D>, mut at: Cursor, wanted: impl Fn(&State) -> bool) -> Option<Loaded> {
    let Ok(Some(Piece::Snapshot { seq, bytes })) = log.read(&mut at) else { return None };
    let start = read_state(&bytes).filter(|s| wanted(s))?;
    let mut out = Loaded::new(Place::Area(seq, 0), start);
    while let Ok(Some(Piece::Events { events, .. })) = log.read(&mut at) {
        for raw in events {
            let Ok(ev) = serde_json::from_slice(&raw) else { return Some(out) };
            out.add(ev);
        }
    }
    out.place = Place::Area(seq, out.numbers.last().copied().unwrap_or(0));
    Some(out)
}

/// Makes sure that `loaded` holds a moment, or the closest one before it.
pub(crate) fn load<'a, D: BlockDevice>(log: &mut Log<D>, loaded: &'a mut Option<Loaded>, when: Moment) -> Option<&'a Loaded> {
    if !loaded.as_ref().is_some_and(|l| l.has(when)) {
        let holds = |s: &State| match when {
            Moment::Event(n) => s.events <= n,
            Moment::Time(at) => s.now <= at,
        };
        let mut new = None;
        let areas = [Some(log.live()), log.unarchived()];
        // What the numbers rule out doesn't have to be read.
        let too_new = |area: usize| matches!(when, Moment::Event(n) if area == 0 && n + 1 < log.base());
        let skip = [too_new(0), too_new(1)];
        for (at, _) in areas.into_iter().zip(skip).filter(|(_, skip)| !skip) {
            new = at.and_then(|at| load_area(log, at, holds));
            if new.is_some() {
                break;
            }
        }
        if new.is_none() {
            let mut found = log.find_history(when);
            // If this chapter is damaged, an earlier one is the closest.
            while let Some(e) = found.filter(|_| new.is_none()) {
                new = load_ring(log, &e);
                found = if new.is_none() { chapter_before(log, &e) } else { None };
            }
        }
        let mut l = new?;
        l.index();
        *loaded = Some(l);
    }
    loaded.as_ref()
}

fn chapter_before<D: BlockDevice>(log: &mut Log<D>, e: &Entry) -> Option<Entry> {
    let mut at = *e;
    while at.chapter == e.chapter {
        at = log.history_before(&at)?;
    }
    Some(at)
}

/// The first moment that is still kept: the number of its last event, and its time.
pub(crate) fn oldest<D: BlockDevice>(log: &mut Log<D>) -> Option<(u64, u64)> {
    for tier in (0..TIERS).rev() {
        let mut at = log.history_start(tier);
        while let Some(e) = at {
            if e.kind == Kind::Key {
                return Some((e.last, e.from));
            }
            at = log.history_from(tier, e.end());
        }
    }
    let areas = [log.unarchived(), Some(log.live())];
    areas.into_iter().flatten().find_map(|mut at| match log.read(&mut at) {
        Ok(Some(Piece::Snapshot { bytes, .. })) => read_state(&bytes).map(|s| (s.events, s.now)),
        _ => None,
    })
}

/// Everything there is to see of the present and the past. It can only be looked at.
pub trait Past {
    fn present(&self) -> &State;
    /// The state right after an event, or at a time. `None` if that isn't kept.
    /// If something there is damaged, it's the closest moment before.
    fn past(&mut self, when: Moment) -> Option<State>;
    /// The first moment that can be looked at: its event number and its time.
    fn oldest(&mut self) -> Option<(u64, u64)>;
    /// The next thing that happened after an event, with ticks in a row as one.
    fn after(&mut self, n: u64) -> Option<u64>;
    /// The moment before the last thing that had happened by an event.
    fn before(&mut self, n: u64) -> Option<u64> {
        let last = self.past(Moment::Event(n))?.recent_at.back().copied().unwrap_or(0);
        Some(last.min(n).saturating_sub(1).max(self.oldest()?.0))
    }
    /// What happened, by the words in its summary, newest first. The second part
    /// is where to go on looking, if there may be more.
    fn find(&mut self, text: &str, before: Option<u64>, most: usize) -> (Vec<Hit>, Option<u64>);
    /// Whether the last answers were empty because the real ones are still on
    /// their way, from a machine that is elsewhere. Then ask the same again later.
    fn waiting(&self) -> bool {
        false
    }
}

/// Something that a search found.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hit {
    pub event: u64,
    pub at: u64,
    pub line: String,
    /// The same for people.
    pub told: Told,
}

/// Events before number `before` with all these words, newest first, and
/// where to go on looking if this isn't all.
pub(crate) fn find<D: BlockDevice>(log: &mut Log<D>, text: &str, before: u64, most: usize) -> (Vec<Hit>, Option<u64>) {
    let text = text.to_lowercase();
    // Only whole words, since that is what records are marked with.
    let marks: Vec<String> = words(&text).collect();
    let numbers: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| words(w).next().is_none()).collect();
    let mut hits: Vec<Hit> = vec![];
    let hit = |n: u64, ev: &Event| {
        if n >= before || matches!(ev.body, Body::AppRan { input: Input::Tick, .. }) {
            return None;
        }
        let line = summary(ev, None);
        let has: Vec<String> = words(&line).collect();
        let all = marks.iter().all(|w| has.contains(w)) && numbers.iter().all(|n| line.contains(n));
        all.then(|| Hit { event: n, at: ev.at, line, told: told_at_all(ev) })
    };
    for mut at in [Some(log.live()), log.unarchived()].into_iter().flatten() {
        let mut found = vec![];
        while let Ok(Some(piece)) = log.read(&mut at) {
            let Piece::Events { first, events } = piece else { continue };
            for (n, raw) in (first..).zip(events).take_while(|(n, _)| *n < before) {
                found.extend(serde_json::from_slice(&raw).ok().and_then(|ev| hit(n, &ev)));
            }
        }
        hits.extend(found.into_iter().rev());
        if hits.len() > most {
            hits.truncate(most);
            return (hits.clone(), hits.last().map(|h| h.event));
        }
    }
    let (mut looked, mut passed) = (0, 0);
    let mut at = log.find_history(Moment::Event(before.min(log.base()).saturating_sub(1)));
    // From one ring to the older one, each has only what is older.
    while let Some(e) = at {
        passed += 1;
        if e.kind == Kind::Events && marks.iter().all(|w| marked(&e.marks, w)) {
            looked += 1;
            let mut found = vec![];
            let mut n = e.first;
            for line in log.content(&e).unwrap_or_default().split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
                let Ok(ev) = serde_json::from_slice::<Event>(line) else { break };
                found.extend(hit(n, &ev));
                n += ev.count();
            }
            hits.extend(found.into_iter().rev());
        }
        if hits.len() > most {
            hits.truncate(most);
            return (hits.clone(), hits.last().map(|h| h.event));
        }
        if looked >= LOOK_AT || passed >= PASS_BY {
            return (hits, Some(e.first));
        }
        at = log.history_before(&e).or_else(|| (e.tier + 1..TIERS).find_map(|t| log.history_end(t)));
    }
    (hits, None)
}
