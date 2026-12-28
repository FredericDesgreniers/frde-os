//! The machine without its kernel, for a web page. The page's worker has the
//! disk, the clock, the keys and the way to the internet, and hands them in.
//!
//! Owns: what the kernel does, when a browser takes its place: opening the disk, the order of the main loop, the border with JavaScript, which sites the page may reach, which tab has the machine, and what the tabs tell each other.
//! Never: decides what a command, an effect or its result means, lays out the screen, or lets a tab without the machine change its copy of the state by itself.
//! Instead: what a person does in such a tab goes to the machine as a command, rules go in `harness`, requests in `effects`, pages in `shell`, and what costs money on the website's server.
//! Distrusts: what the page passes on: names of keys, places, sizes, notes from other tabs, and answers from the internet.
#[cfg(target_arch = "wasm32")]
mod browser;
mod distant;
mod sites;
mod surface;
mod tabs;

use fos_effects::Carrier;
use fos_harness::{Actor, EffectKind, EffectResult, EffectState, Fatal, Outcome, Runtime, Start, State};
use fos_log::{BlockDevice, OpenError};
use fos_net::{Request, Response};
use fos_shell::{Edit, Key, Outside, Read, Status, To};
use fos_ui::Rect;
use serde::Deserialize;
use sites::Fetches;
use std::collections::BTreeMap;
use surface::Surface;

pub use sites::SERVICES;
pub use tabs::{Note, Tab, Wanted};
/// How long a screen stays that nobody looks at, so that a tab can be loaded again.
const EMPTY_MS: u64 = 10_000;
/// Always this list: a computer can be built with another one, which may be private.
const EXTENSIONS: &[fos_harness::Extension] = include!("../../../extensions/web.rs");

/// What an app or the agent hears then.
const NOT_NOW: &str = "the person was asked to connect Google, and said not now. Go on without it, and only try again if they want to";

/// Something that happened in the page.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Event {
    /// As in a browser's `KeyboardEvent.key`, or what to do to the text, such as `EraseWordLeft`.
    Key(String),
    Click(i32, i32),
    /// The mouse's button went down here, and came up again there. A press counts if both are on
    /// the same thing.
    Down(i32, i32),
    Up(i32, i32),
    /// A finger is on the glass here. Outside the page, it's on nothing anymore.
    Touch(i32, i32),
    /// One step back, by the browser's button or a phone's gesture for that.
    Back,
    /// Someone who hears the screen presses the one with this number and this `key`.
    Choose(usize, String),
    /// They are on it, and what comes next is a key.
    Stand(usize, String),
    /// The pointer moved with its button down.
    Drag(i32, i32),
    /// A wheel or a finger here moves things by this many pixels, to the right and downwards.
    Pan(i32, i32, i32, i32),
    /// How large the page is, in its own units.
    Size(i32, i32),
    /// How many pixels of the display there are to a unit, across and down.
    Sharp(i32),
    /// The pointer is here, with no button down. Outside the page, it's nowhere.
    Hover(i32, i32),
    /// Whether this person asked for less motion.
    Calm(bool),
    /// How many pixels a phone's keyboard covers at the bottom, or is about to.
    Covered(i32),
    Online(bool),
    /// The answer to a request. Its body comes separately.
    Answer { id: u64, status: u16, headers: Vec<(String, String)>, truncated: bool },
    /// More of an answer that is still coming, as the body.
    Part { id: u64 },
    /// A request got no answer, so nobody knows whether it arrived.
    Failed { id: u64, reason: String },
    /// Whether anyone can see this tab.
    Seen(bool),
    /// Another tab says something. It comes separately, like a body.
    Note,
    /// A tab that had joined was closed.
    Gone(String),
    /// The visitor signed in to Google, and this proves it for so many seconds.
    Google { token: String, seconds: u64 },
    /// The page can connect a Google account.
    #[serde(rename = "can_connect")]
    CanConnect,
    /// Whether that worked, for someone who just tried.
    Connected(bool),
}

/// The key we know for a browser's name of it.
fn key(name: &str) -> Option<Key> {
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return Some(Key::Char(c));
    }
    Some(match name {
        "Enter" => Key::Enter,
        "Backspace" => Key::Backspace,
        "Tab" => Key::Tab,
        "BackTab" => Key::BackTab,
        "Escape" => Key::Esc,
        "ArrowUp" => Key::Up,
        "ArrowDown" => Key::Down,
        "ArrowLeft" => Key::Left,
        "ArrowRight" => Key::Right,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "Meta" => Key::Agent,
        "All" => Key::Edit(Edit::All),
        "Copy" => Key::Edit(Edit::Copy),
        "Cut" => Key::Edit(Edit::Cut),
        _ => return edit(name).or_else(|| Some(Key::F(name.strip_prefix('F')?.parse().ok()?))),
    })
}

fn edit(name: &str) -> Option<Key> {
    let ways = ["Move", "Select", "Erase"];
    let (way, to) = ways.iter().find_map(|w| Some((*w, name.strip_prefix(w)?)))?;
    let to = match to {
        "Left" => To::Left,
        "Right" => To::Right,
        "WordLeft" => To::WordLeft,
        "WordRight" => To::WordRight,
        "Start" => To::Start,
        "End" => To::End,
        _ => return None,
    };
    Some(Key::Edit(match way {
        "Move" => Edit::Move(to),
        "Select" => Edit::Select(to),
        _ => Edit::Erase(to),
    }))
}

/// What the page has to do after a step.
#[derive(Default)]
pub struct Step {
    pub requests: Vec<(u64, Request)>,
    /// The part of the picture that changed.
    pub drawn: Option<Rect>,
    /// Where the texts are that can be typed in, if that changed.
    pub texts: Option<Vec<Rect>>,
    /// Where the caret is, with the room after it.
    pub caret: Rect,
    /// Whether the page is at its top, and at its end.
    pub ends: (bool, bool),
    /// The screen in words, if that changed.
    pub words: Option<Vec<Read>>,
    /// How many steps back there are now, if that changed.
    pub depth: Option<usize>,
    /// Text for the browser's clipboard.
    pub copied: Option<String>,
    /// What only the page can do for someone who asks for it.
    pub outside: Option<Outside>,
    /// Turn off, or on again.
    pub power: Option<bool>,
    /// The tab that should have the machine from now on.
    pub give: Option<String>,
    /// Why this tab can't be used right now.
    pub trouble: Option<&'static str>,
}

/// Another tab, which shows this machine too.
struct Guest {
    screen: u64,
    seen: bool,
}

pub struct Machine<D> {
    rt: Runtime<D>,
    surface: Surface,
    /// Which of the screens this tab is.
    screen: u64,
    /// Since when we have it without having had it before, so another tab may still come for it.
    borrowed: Option<u64>,
    seen: bool,
    carrier: Carrier,
    fetches: Fetches,
    online: bool,
    durable: bool,
    guests: BTreeMap<String, Guest>,
    /// Since when nobody looks at a screen.
    empty: BTreeMap<u64, u64>,
    beat: u64,
    /// What the other tabs last heard that the agent is saying.
    said: Option<String>,
    /// What waits until the visitor connects their Google account. Its effects are in the log, so after a restart it's asked again.
    held: Vec<Start>,
    /// What the other tabs last heard of whether something waits for that.
    asked: bool,
    out: Vec<Note>,
    joined: Vec<String>,
}

impl<D: BlockDevice> Machine<D> {
    /// Start from what is on the disk, setting it up if it's blank. `durable`
    /// is false for a disk that is gone when the page closes.
    pub fn open(mut dev: D, now: u64, salt: u64, durable: bool) -> Result<Self, Fatal> {
        let mut formatted = false;
        let rt = loop {
            match Runtime::open(dev, now, EXTENSIONS) {
                Ok((rt, _)) => break rt,
                Err((Fatal::Open(OpenError::Blank), Some(d))) if !formatted => {
                    dev = Runtime::format(d, salt | 1)?;
                    formatted = true;
                }
                // Never write to a disk we don't understand.
                Err((e, _)) => return Err(e),
            }
        };
        let screen = rt.state().place(0);
        Ok(Machine {
            surface: Surface::new(screen, rt.state()), rt, screen, borrowed: None, seen: true, carrier: Carrier::new(SERVICES), fetches: Fetches::default(),
            online: true, durable, guests: BTreeMap::new(), empty: BTreeMap::new(), beat: 0, said: None, held: vec![], asked: false, out: vec![], joined: vec![],
        })
    }

    pub fn state(&self) -> &State {
        self.rt.state()
    }
    pub fn into_device(self) -> D {
        self.rt.into_device()
    }
    /// Tell the user something, until they press a key.
    pub fn notify(&mut self, text: String) {
        self.surface.notify(text);
    }
    /// Where the texts are that can be typed in.
    pub fn texts(&self) -> &[Rect] {
        &self.surface.texts
    }
    /// The screen in words, as the page last heard it.
    pub fn words(&self) -> &[Read] {
        &self.surface.words
    }
    /// The picture, and its width.
    pub fn frame(&self) -> (&[u32], i32) {
        self.surface.frame()
    }

    /// Go on as the screen that this tab had before, if it's still there.
    fn sit(&mut self, now: u64, wanted: Option<u64>) -> Result<(), Fatal> {
        let screen = wanted.filter(|s| self.state().screens.contains_key(s)).unwrap_or(self.screen);
        if screen != self.screen {
            self.screen = screen;
            self.surface.restart(screen, self.rt.state());
        }
        self.borrowed = (wanted != Some(screen)).then_some(self.fetches.now);
        self.rt.screen(now, screen, true).map(drop)
    }

    /// A screen for a tab that joins: the one it had, or one that nobody looks at, or a new one.
    fn seat(&self, wanted: Option<u64>) -> u64 {
        let free = |s: &u64| *s != self.screen && self.guests.values().all(|g| g.screen != *s);
        let screens = &self.state().screens;
        let had = wanted.filter(|s| screens.contains_key(s) && free(s));
        had.or_else(|| screens.keys().copied().find(free)).or_else(|| (0..).find(|n| !screens.contains_key(n) && free(n))).unwrap_or(0)
    }

    /// This tab is new, and the one whose screen it got is still there. So take another.
    fn make_room(&mut self, now: u64) -> Result<(), Fatal> {
        self.borrowed = None;
        let screen = self.seat(None);
        if self.rt.screen(now, screen, true)? {
            self.screen = screen;
            self.surface.restart(screen, self.rt.state());
        }
        Ok(())
    }

    /// Do what the person at this tab wants.
    fn want(&mut self, now: u64, wanted: Wanted) -> Result<(), Fatal> {
        self.borrowed = None;
        if let Some(why) = self.carry_out(self.screen, now, wanted)? {
            self.surface.notify(why);
        }
        Ok(())
    }

    /// Do what someone wants, or say why not.
    fn carry_out(&mut self, screen: u64, now: u64, wanted: Wanted) -> Result<Option<String>, Fatal> {
        let outcome = match wanted {
            Wanted::User(c) => self.rt.submit_on(screen, now, Actor::User, c)?,
            Wanted::View { name, action } => self.rt.submit_raw(screen, now, &name, &action)?,
            Wanted::NotNow => return self.let_go(now, |_, _| true).map(|()| None),
        };
        Ok(match outcome {
            Outcome::Rejected(why) => Some(why),
            Outcome::Done(_) => None,
        })
    }

    pub fn event(&mut self, now: u64, event: Event, body: &[u8]) -> Result<(), Fatal> {
        match event {
            Event::Online(on) => self.online = on,
            Event::Seen(seen) => self.seen = seen,
            Event::Answer { id, status, headers, truncated } => {
                self.fetches.answered(id, Response { status, headers, body: body.to_vec(), truncated });
            }
            Event::Part { id } => self.fetches.grew(id, body),
            Event::Failed { id, reason } => self.fetches.failed(id, reason),
            Event::Google { token, seconds } => self.fetches.signed_in(token, seconds),
            Event::Connected(all) => self.surface.connected(all && self.fetches.knows_visitor(self.fetches.now)),
            Event::Note => {
                if let Ok(note) = serde_json::from_slice(body) {
                    self.hear(now, note)?;
                }
            }
            Event::Gone(tab) => drop(self.guests.remove(&tab)),
            event => {
                if let Some(intent) = self.surface.input(event, self.rt.state()) {
                    self.want(now, intent.into())?;
                }
            }
        }
        self.tell();
        Ok(())
    }

    /// Another tab says something.
    fn hear(&mut self, now: u64, note: Note) -> Result<(), Fatal> {
        match note {
            Note::Hello { tab, screen, seen } => {
                if self.borrowed.is_some() && screen == Some(self.screen) {
                    self.make_room(now)?;
                }
                let known = self.guests.get(&tab).map(|g| g.screen);
                let screen = known.unwrap_or_else(|| self.seat(screen));
                if !self.rt.screen(now, screen, true)? {
                    self.out.push(Note::Full { tab });
                    return Ok(());
                }
                // The others hear what is new first, because the state already has it.
                self.tell();
                self.rt.follow();
                if known.is_none() {
                    self.joined.push(tab.clone());
                }
                self.guests.insert(tab.clone(), Guest { screen, seen });
                let state = Box::new(self.rt.state().clone());
                self.out.push(Note::Welcome { tab, screen, state, saying: self.rt.saying().map(String::from), asks: self.asks(), durable: self.durable });
            }
            Note::Seen { tab, seen } => {
                if let Some(g) = self.guests.get_mut(&tab) {
                    g.seen = seen;
                }
            }
            Note::Do { tab, n, wanted } => {
                let Some(screen) = self.guests.get(&tab).map(|g| g.screen) else {
                    // It may have asked the machine in the tab before this one, which may have done it. It says so itself.
                    self.out.push(Note::Here { tab: Some(tab) });
                    return Ok(());
                };
                let refused = self.carry_out(screen, now, wanted)?;
                self.out.push(Note::Did { tab, n, refused });
            }
            Note::Ask { tab, about } => {
                let answer = about.answer(&mut self.rt);
                self.out.push(Note::Told { tab, about, answer });
            }
            // Only the tab with the machine says these.
            Note::Told { .. } | Note::Here { .. } | Note::Welcome { .. } | Note::Full { .. } | Note::Events { .. } | Note::Did { .. } => {}
        }
        Ok(())
    }

    /// Go on without the account, for those of what waits for it.
    fn let_go(&mut self, now: u64, which: impl Fn(&State, u64) -> bool) -> Result<(), Fatal> {
        let state = self.rt.state();
        let gone: Vec<Start> = self.held.extract_if(.., |s| which(state, s.id)).collect();
        gone.iter().try_for_each(|s| self.rt.effect_done(now, s.id, EffectResult::Failed(NOT_NOW.into())))
    }

    /// Whether something waits until the visitor connects their Google account.
    fn asks(&self) -> bool {
        !self.held.is_empty()
    }

    /// Whether this needs the visitor's account, and they can be asked for it now. An app
    /// that works by itself never interrupts them.
    fn must_ask(&self, start: &Start, up: u64) -> bool {
        let google = matches!(&start.kind, EffectKind::Web(w) if w.sign_in.as_deref() == Some("google"));
        google && self.surface.can_connect && !self.fetches.knows_visitor(up) && self.state().awaited(start.id)
    }

    /// Tell the other tabs what happened.
    fn tell(&mut self) {
        let (events, beat) = (self.rt.news(), self.rt.beat());
        let new = !events.is_empty() || beat != self.beat || self.rt.saying() != self.said.as_deref() || self.asks() != self.asked;
        if new {
            (self.beat, self.said, self.asked) = (beat, self.rt.saying().map(String::from), self.asks());
        }
        if new && !self.guests.is_empty() {
            let after = self.rt.state().events - events.len() as u64;
            self.out.push(Note::Events { after, events, beat, saying: self.said.clone(), asks: self.asked });
        }
    }

    /// Close screens that nobody has looked at for a while.
    fn tidy(&mut self, now: u64, up: u64) -> Result<(), Fatal> {
        let screens = self.rt.state().screens.keys().copied();
        let empty: Vec<u64> = screens.filter(|s| *s != self.screen && self.guests.values().all(|g| g.screen != *s)).collect();
        self.empty.retain(|s, _| empty.contains(s));
        for s in empty {
            if up >= *self.empty.entry(s).or_insert(up) + EMPTY_MS {
                self.rt.screen(now, s, false)?;
            }
        }
        Ok(())
    }

    /// Who should have the machine instead. A browser slows down a tab that
    /// nobody sees, and may put it to sleep. Work in progress would be cut off, so that goes first.
    fn heir(&self) -> Option<String> {
        let busy = self.rt.state().effects.values().any(|e| matches!(e.state, EffectState::Running { .. }));
        if self.seen || busy || !self.durable || !self.rt.settled() {
            return None;
        }
        self.guests.iter().find(|(_, g)| g.seen).map(|(tab, _)| tab.clone())
    }

    /// Go once around the main loop. `up` counts milliseconds and never jumps.
    pub fn step(&mut self, now: u64, up: u64) -> Result<Step, Fatal> {
        let mut out = Step { copied: self.surface.shell.take_copied(), outside: self.surface.shell.take_outside(), ..Step::default() };
        if out.outside.take_if(|o| *o == Outside::NotNow).is_some() {
            self.want(now, Wanted::NotNow)?;
        }
        if let Some(c) = self.surface.shell.left(self.rt.state()) {
            self.rt.submit_on(self.screen, now, Actor::User, c)?;
        }
        self.rt.network(now, self.online.then(|| "through your browser".into()))?;
        for (id, text) in self.carrier.growing(&mut self.fetches) {
            self.rt.answering(id, &text);
        }
        for (id, result) in self.carrier.finished(&mut self.fetches, up) {
            self.rt.effect_done(now, id, result)?;
        }
        let state = self.rt.state();
        self.carrier.keep(&mut self.fetches, up, |id| state.effects.contains_key(&id));
        // Someone who stops the agent has answered too.
        self.let_go(now, |s, id| s.effects.get(&id).is_none_or(|e| e.waiter().is_some() && !s.awaited(id)))?;
        let held = if self.fetches.knows_visitor(up) { std::mem::take(&mut self.held) } else { vec![] };
        for start in held.into_iter().chain(self.rt.pump(now)?) {
            if self.must_ask(&start, up) {
                self.held.push(start);
                continue;
            }
            if let EffectKind::Power { reboot } = start.kind {
                out.power = Some(reboot);
            } else if !self.carrier.start(&mut self.fetches, up, &start) {
                self.rt.effect_done(now, start.id, EffectResult::Failed("that can't be done".into()))?;
            }
        }
        out.requests = self.fetches.due(up);
        self.borrowed.take_if(|since| up >= *since + EMPTY_MS);
        self.tidy(now, up)?;
        self.tell();
        out.give = self.heir();
        out.drawn = {
            let fresh = self.surface.shell.recall(&mut self.rt);
            let status = Status { durable: self.durable, saying: self.rt.saying(), asks: !self.held.is_empty() };
            self.surface.draw(self.rt.state(), now, up, (self.rt.beat(), fresh), status)
        };
        (out.texts, out.caret, out.ends) = (self.surface.take_texts(), self.surface.caret, self.surface.ends);
        (out.words, out.depth) = self.surface.take_words(up);
        Ok(out)
    }
}
