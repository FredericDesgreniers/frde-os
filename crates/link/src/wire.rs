//! Many screens on one wire. Each has a number, and each note is a line of text:
//! the number, a space and the note. A number alone says that this one is gone, or
//! has to go. Lines, because the machine can stop halfway through one: what comes
//! next begins on a new line, so nobody loses their place.
use crate::{Host, Note};
use alloc::{
    collections::{BTreeMap, VecDeque},
    format,
    string::{String, ToString},
    vec::Vec,
};
use fos_harness::{Fatal, Runtime};
use fos_log::BlockDevice;

/// What the machine says first. Whoever was there before has to join again.
pub const START: &[u8] = b"\nstart\n";
/// The longest note from a screen. Whatever a person does is much shorter.
pub const MOST: usize = 4 << 20;
/// How much can wait for a wire that nobody reads, before everyone has to join again.
const MOST_WAITING: usize = 64 << 20;
/// While this much waits, nobody gets more: a state for everyone at once would never fit.
const BUSY: usize = 1 << 20;
/// Names are made up by the screens, and each is kept while it's there.
const LONGEST_NAME: usize = 64;
/// Screens on the wire at once. The harness decides how many of those can join.
const CROWD: usize = 64;

#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    Start,
    Said(u32, Vec<u8>),
    Gone(u32),
    /// It said more than it may.
    TooLong(u32),
}

/// Whether this can be one line. JSON never needs anything else, and with it, someone could speak for another.
pub fn clean(note: &[u8]) -> bool {
    note.iter().all(|b| *b >= b' ')
}
pub fn say(who: u32, note: &[u8]) -> Vec<u8> {
    [who.to_string().as_bytes(), b" ", note, b"\n"].concat()
}
pub fn close(who: u32) -> Vec<u8> {
    format!("{who}\n").into_bytes()
}

/// Puts lines together again from what comes in.
pub struct Lines {
    most: usize,
    line: Vec<u8>,
    long: bool,
}

impl Lines {
    pub fn new(most: usize) -> Self {
        Lines { most, line: Vec::new(), long: false }
    }

    /// How much of an unfinished line is kept.
    pub fn kept(&self) -> usize {
        self.line.len()
    }

    pub fn read(&mut self, bytes: &[u8]) -> Vec<Line> {
        let mut out = Vec::new();
        for part in bytes.split_inclusive(|b| *b == b'\n') {
            let (text, ends) = part.strip_suffix(b"\n").map_or((part, false), |t| (t, true));
            // Only its beginning is kept, which says who it was.
            let room = (self.most + 12).saturating_sub(self.line.len());
            self.long |= text.len() > room;
            self.line.extend_from_slice(&text[..text.len().min(room)]);
            if ends {
                out.extend(parse(core::mem::take(&mut self.line), core::mem::take(&mut self.long)));
            }
        }
        out
    }
}

/// Anything else is the end of something that was cut off, or what the firmware had to say.
fn parse(mut line: Vec<u8>, long: bool) -> Option<Line> {
    if line == b"start" {
        return Some(Line::Start);
    }
    let digits = line.iter().take_while(|b| b.is_ascii_digit()).count();
    let who = core::str::from_utf8(&line[..digits]).ok()?.parse().ok()?;
    match line.get(digits) {
        None => Some(Line::Gone(who)),
        Some(b' ') if long => Some(Line::TooLong(who)),
        Some(b' ') => Some(Line::Said(who, line.split_off(digits + 1))),
        Some(_) => None,
    }
}

/// The machine's end of the wire.
pub struct Door {
    host: Host,
    lines: Lines,
    /// Who is who. A name belongs to the last one that said hello with it.
    names: BTreeMap<u32, String>,
    out: VecDeque<u8>,
    /// What came in, and has to wait until less goes out.
    held: VecDeque<Line>,
    /// The screen that the machine shows itself.
    own: u64,
    durable: bool,
}

impl Door {
    pub fn new(own: u64, durable: bool) -> Self {
        Door { host: Host::default(), lines: Lines::new(MOST), names: BTreeMap::new(), out: START.iter().copied().collect(), held: VecDeque::new(), own, durable }
    }

    /// Whether to take more from the wire. Otherwise it has to wait there.
    pub fn listens(&self) -> bool {
        self.held.is_empty()
    }

    /// Take what came in.
    pub fn hear<D: BlockDevice>(&mut self, rt: &mut Runtime<D>, now: u64, bytes: &[u8]) -> Result<(), Fatal> {
        self.held.extend(self.lines.read(bytes));
        while self.out.len() < BUSY {
            let Some(line) = self.held.pop_front() else { break };
            match line {
                Line::Said(who, text) => {
                    let Ok(note) = fos_json::from_slice::<Note>(&text) else { continue };
                    if self.knows(who, &note) {
                        self.host.hear(rt, now, self.own, self.durable, note)?;
                        self.pass_on();
                    }
                }
                Line::Gone(who) => self.leave(who),
                Line::TooLong(who) => self.send_away(who),
                Line::Start => {}
            }
        }
        Ok(())
    }

    /// Whether this one can say that: nobody speaks for another.
    fn knows(&mut self, who: u32, note: &Note) -> bool {
        let Some(name) = note.from() else { return false };
        if let Some(known) = self.names.get(&who) {
            return known == name;
        }
        if !matches!(note, Note::Hello { .. }) {
            return false;
        }
        if name.len() > LONGEST_NAME || self.names.len() >= CROWD {
            self.send_away(who);
            return false;
        }
        // It lost its connection and is back, before anyone noticed that the old one is dead.
        if let Some(old) = self.names.iter().find(|(_, n)| *n == name).map(|(old, _)| *old) {
            self.names.remove(&old);
            self.out.extend(close(old));
        }
        self.names.insert(who, name.into());
        true
    }

    fn leave(&mut self, who: u32) {
        if let Some(name) = self.names.remove(&who) {
            self.host.gone(&name);
        }
    }

    fn send_away(&mut self, who: u32) {
        self.leave(who);
        self.out.extend(close(who));
    }

    /// Go once around: tell everyone what happened.
    pub fn step<D: BlockDevice>(&mut self, rt: &mut Runtime<D>, now: u64, up: u64) -> Result<(), Fatal> {
        self.host.tidy(rt, now, up, self.own)?;
        self.host.tell(rt);
        self.pass_on();
        Ok(())
    }

    fn pass_on(&mut self) {
        // The names say who is there.
        self.host.joined();
        for note in self.host.notes() {
            let text = fos_json::to_string(&note);
            let to = note.to();
            for (who, _) in self.names.iter().filter(|(_, name)| to.is_none_or(|t| t == *name)) {
                self.out.extend(say(*who, text.as_bytes()));
            }
        }
        if self.out.len() > MOST_WAITING {
            // Everyone starts from the state again, once somebody reads this.
            *self = Door::new(self.own, self.durable);
        }
    }

    /// What goes out next, at most this much.
    pub fn send(&mut self, most: usize) -> Vec<u8> {
        self.out.drain(..self.out.len().min(most)).collect()
    }
}
