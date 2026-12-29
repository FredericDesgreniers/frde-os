//! The machine's side: who has joined, on which screen, and what they hear.
use crate::{Note, Wanted};
use alloc::{boxed::Box, collections::BTreeMap, string::String, vec::Vec};
use fos_harness::{Actor, Fatal, Outcome, Runtime, State};
use fos_log::BlockDevice;

/// How long a screen stays that nobody looks at, so that a page can be loaded again.
const EMPTY_MS: u64 = 10_000;

/// Someone elsewhere who shows this machine too.
struct Guest {
    screen: u64,
    seen: bool,
}

#[derive(Default)]
pub struct Host {
    guests: BTreeMap<String, Guest>,
    /// Since when nobody looks at a screen.
    empty: BTreeMap<u64, u64>,
    beat: u64,
    /// What the others last heard that the agent is saying.
    said: Option<String>,
    out: Vec<Note>,
    joined: Vec<String>,
}

/// Do what someone wants, or say why not.
pub fn carry_out<D: BlockDevice>(rt: &mut Runtime<D>, screen: u64, now: u64, wanted: Wanted) -> Result<Option<String>, Fatal> {
    let outcome = match wanted {
        Wanted::User(c) => rt.submit_on(screen, now, Actor::User, c)?,
        Wanted::View { name, action } => rt.submit_raw(screen, now, &name, &action)?,
    };
    Ok(match outcome {
        Outcome::Rejected(why) => Some(why),
        Outcome::Done(_) => None,
    })
}

impl Host {
    /// A screen for someone who joins: the one it had, or one that nobody looks at, or a new one.
    /// `own` is the one that the machine shows itself.
    pub fn seat(&self, state: &State, own: u64, wanted: Option<u64>) -> u64 {
        let free = |s: &u64| *s != own && self.guests.values().all(|g| g.screen != *s);
        let screens = &state.screens;
        let had = wanted.filter(|s| screens.contains_key(s) && free(s));
        had.or_else(|| screens.keys().copied().find(free)).or_else(|| (0..).find(|n| !screens.contains_key(n) && free(n))).unwrap_or(0)
    }

    /// Someone elsewhere says something.
    pub fn hear<D: BlockDevice>(&mut self, rt: &mut Runtime<D>, now: u64, own: u64, durable: bool, note: Note) -> Result<(), Fatal> {
        match note {
            Note::Hello { tab, screen, seen } => {
                let known = self.guests.get(&tab).map(|g| g.screen);
                let screen = known.unwrap_or_else(|| self.seat(rt.state(), own, screen));
                if !rt.screen(now, screen, true)? {
                    self.out.push(Note::Full { tab });
                    return Ok(());
                }
                // The others hear what is new first, because the state already has it.
                self.tell(rt);
                rt.follow();
                if known.is_none() {
                    self.joined.push(tab.clone());
                }
                self.guests.insert(tab.clone(), Guest { screen, seen });
                let state = Box::new(rt.state().clone());
                self.out.push(Note::Welcome { tab, screen, state, saying: rt.saying().map(String::from), durable });
            }
            Note::Seen { tab, seen } => {
                if let Some(g) = self.guests.get_mut(&tab) {
                    g.seen = seen;
                    if seen {
                        self.out.push(Note::Heard { tab });
                    }
                }
            }
            Note::Do { tab, n, wanted } => {
                let Some(screen) = self.guests.get(&tab).map(|g| g.screen) else {
                    // It may have asked the machine in the tab before this one, which may have done it. It says so itself.
                    self.out.push(Note::Here { tab: Some(tab) });
                    return Ok(());
                };
                let refused = carry_out(rt, screen, now, wanted)?;
                self.out.push(Note::Did { tab, n, refused });
            }
            Note::Ask { tab, about } => {
                let answer = about.answer(rt);
                self.out.push(Note::Told { tab, about, answer });
            }
            // Only the machine says these.
            Note::Told { .. } | Note::Here { .. } | Note::Welcome { .. } | Note::Full { .. } | Note::Events { .. } | Note::Heard { .. } | Note::Did { .. } => {}
        }
        Ok(())
    }

    /// This one isn't there anymore.
    pub fn gone(&mut self, tab: &str) {
        self.guests.remove(tab);
    }

    /// Tell the others what happened.
    pub fn tell<D: BlockDevice>(&mut self, rt: &mut Runtime<D>) {
        let (events, beat) = (rt.news(), rt.beat());
        let new = !events.is_empty() || beat != self.beat || rt.saying() != self.said.as_deref();
        if new {
            (self.beat, self.said) = (beat, rt.saying().map(String::from));
        }
        if new && !self.guests.is_empty() {
            let after = rt.state().events - events.len() as u64;
            self.out.push(Note::Events { after, events, beat, saying: self.said.clone() });
        }
    }

    /// Close screens that nobody has looked at for a while.
    pub fn tidy<D: BlockDevice>(&mut self, rt: &mut Runtime<D>, now: u64, up: u64, own: u64) -> Result<(), Fatal> {
        let screens = rt.state().screens.keys().copied();
        let empty: Vec<u64> = screens.filter(|s| *s != own && self.guests.values().all(|g| g.screen != *s)).collect();
        self.empty.retain(|s, _| empty.contains(s));
        for s in empty {
            if up >= *self.empty.entry(s).or_insert(up) + EMPTY_MS {
                rt.screen(now, s, false)?;
            }
        }
        Ok(())
    }

    /// The first one that someone can see.
    pub fn seen(&self) -> Option<&str> {
        self.guests.iter().find(|(_, g)| g.seen).map(|(tab, _)| tab.as_str())
    }
    /// Say this to the others.
    pub fn say(&mut self, note: Note) {
        self.out.push(note);
    }
    /// What the others should hear. Everything in it but an app's own ticks is durable.
    pub fn notes(&mut self) -> Vec<Note> {
        core::mem::take(&mut self.out)
    }
    /// Who joined since the last time.
    pub fn joined(&mut self) -> Vec<String> {
        core::mem::take(&mut self.joined)
    }
}
