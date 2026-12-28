//! One machine in many tabs. Only one tab can have the disk, so the machine
//! runs there. Every other tab starts from its state, applies the events that
//! follow, and draws that for itself. What a person does there goes to the
//! machine as a command, like from its own screen.
//!
//! The browser gives the disk to the next tab when the one with the machine is
//! gone. To the machine, that is a power cut.
use crate::{distant::{About, Answer, Distant}, sites, surface::Surface, Event, Machine, Step};
use fos_harness::{Command, Event as Happened, Fatal, State};
use fos_log::BlockDevice;
use fos_shell::{Intent, Outside, Status};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// How long a tab waits before it asks again.
const ASK_MS: u64 = 1000;
/// After this long without an answer, the person should know.
const STUCK_MS: u64 = 3000;

/// What tabs tell each other. All of them hear everything.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Note {
    /// The machine is somewhere else than before, so ask to join. For one tab, or for all.
    Here { tab: Option<String> },
    /// Let me join, on the screen that I had. `seen` is whether anyone can see me.
    Hello { tab: String, screen: Option<u64>, seen: bool },
    Welcome { tab: String, screen: u64, state: Box<State>, saying: Option<String>, durable: bool },
    /// There are too many already.
    Full { tab: String },
    /// What happened after the state had `after` events.
    Events { after: u64, events: Vec<Happened>, beat: u64, saying: Option<String> },
    Seen { tab: String, seen: bool },
    Do { tab: String, n: u64, wanted: Wanted },
    /// The machine took what `Do` asked, or says why not.
    Did { tab: String, n: u64, refused: Option<String> },
    /// The past is only on the disk, so the other tabs ask about it.
    Ask { tab: String, about: About },
    Told { tab: String, about: About, answer: Answer },
}

/// What a person wants from the machine, as in `Intent`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Wanted {
    User(Command),
    View { name: String, action: Value },
    /// Go on without the account that something waits for.
    NotNow,
}

impl From<Intent> for Wanted {
    fn from(i: Intent) -> Self {
        match i {
            Intent::User(c) => Wanted::User(c),
            Intent::View { name, action } => Wanted::View { name, action },
        }
    }
}

impl Wanted {
    /// In words, if anyone would miss it.
    fn describe(&self) -> Option<String> {
        match self {
            Wanted::User(Command::AppKey { .. } | Command::ViewClose { .. }) | Wanted::NotNow => None,
            Wanted::User(c) => Some(c.describe()),
            Wanted::View { name, .. } => Some(format!("The button in {name}")),
        }
    }
}

/// A tab without the machine.
struct Follower {
    surface: Surface,
    screen: Option<u64>,
    state: Option<State>,
    beat: u64,
    saying: Option<String>,
    past: Distant,
    durable: bool,
    joined: bool,
    /// When we last asked to join.
    asked: Option<u64>,
    /// Since when we wait for the machine to answer.
    waiting: Option<u64>,
    full: bool,
    /// What the machine hasn't confirmed, by number, in words.
    sent: BTreeMap<u64, Option<String>>,
    /// What the person did while there was no machine to tell.
    queue: Vec<Wanted>,
    count: u64,
}

impl Follower {
    fn new(screen: Option<u64>) -> Self {
        Follower {
            surface: Surface::new(0, &State::default()), screen, state: None, beat: 0, saying: None, past: Distant::default(), durable: true, joined: false,
            asked: None, waiting: None, full: false, sent: BTreeMap::new(), queue: vec![], count: 0,
        }
    }

    /// The machine we knew is gone. Whether it still did the last things, only the person can find out.
    fn lose(&mut self) {
        (self.joined, self.asked) = (false, None);
        let lost: Vec<String> = std::mem::take(&mut self.sent).into_values().flatten().collect();
        if !lost.is_empty() {
            self.surface.notify(format!("The machine stopped before it answered, so check whether this happened: {}", lost.join(", ")));
        }
    }

    fn want(&mut self, wanted: Wanted, me: &str, out: &mut Vec<Note>) {
        if !self.joined {
            return self.queue.push(wanted);
        }
        self.count += 1;
        self.sent.insert(self.count, wanted.describe());
        out.push(Note::Do { tab: me.into(), n: self.count, wanted });
    }

    fn hear(&mut self, note: Note, me: &str, out: &mut Vec<Note>) {
        match note {
            Note::Here { tab } if tab.as_deref().is_none_or(|t| t == me) => self.lose(),
            Note::Welcome { tab, screen, mut state, saying, durable } if tab == me && !self.joined && self.asked.is_some() => {
                state.modernize();
                self.past.forget();
                self.saying = saying;
                if self.state.is_none() {
                    self.surface.restart(screen, &state);
                } else {
                    self.surface.move_to(screen);
                }
                (self.screen, self.state, self.durable) = (Some(screen), Some(*state), durable);
                (self.joined, self.full) = (true, false);
                for wanted in std::mem::take(&mut self.queue) {
                    self.want(wanted, me, out);
                }
            }
            Note::Full { tab } if tab == me => self.full = true,
            Note::Events { after, events, beat, saying } if self.joined => {
                let Some(state) = self.state.as_mut().filter(|s| s.events == after) else {
                    // We missed something, so start from the state again.
                    (self.joined, self.asked) = (false, None);
                    return;
                };
                events.iter().for_each(|e| state.apply(e));
                (self.beat, self.saying) = (beat, saying);
            }
            Note::Told { tab, about, answer } if tab == me => self.past.hear(about, answer),
            Note::Did { tab, n, refused } if tab == me => {
                if let (Some(_), Some(why)) = (self.sent.remove(&n), refused) {
                    self.surface.notify(why);
                }
            }
            _ => {}
        }
    }

    fn step(&mut self, now: u64, up: u64, (me, seen): (&str, bool), connected: bool, out: &mut Vec<Note>) -> Step {
        let mut step = Step { copied: self.surface.shell.take_copied(), outside: self.surface.shell.take_outside(), ..Step::default() };
        if step.outside.take_if(|o| *o == Outside::NotNow).is_some() {
            self.want(Wanted::NotNow, me, out);
        }
        if !self.joined && self.asked.is_none_or(|at| up >= at + ASK_MS) {
            self.asked = Some(up);
            out.push(Note::Hello { tab: me.into(), screen: self.screen, seen });
        }
        if self.joined && self.sent.is_empty() && !self.past.asking() {
            self.waiting = None;
        } else if up >= *self.waiting.get_or_insert(up) + STUCK_MS {
            step.trouble = Some(if self.full {
                "This machine is open in too many places. Close another tab to use it here."
            } else {
                "The machine runs in another tab, and that one doesn't answer. Your browser may have put it to sleep. Open it or close it to go on here."
            });
        }
        if let (true, Some(state)) = (self.joined, &self.state) {
            if let Some(c) = self.surface.shell.left(state) {
                self.want(Wanted::User(c), me, out);
            }
        }
        if let Some(state) = &self.state {
            let found = self.joined && self.past.show(state, |all| self.surface.shell.recall(all));
            out.extend(self.past.questions().into_iter().map(|about| Note::Ask { tab: me.into(), about }));
            let status = Status { durable: self.durable, saying: self.saying.as_deref(), asks: self.surface.asks(state, connected) };
            step.drawn = self.surface.draw(state, now, up, (self.beat, found), status);
            (step.texts, step.caret, step.ends) = (self.surface.take_texts(), self.surface.caret, self.surface.ends);
            (step.words, step.depth) = self.surface.take_words(up);
        }
        step
    }
}

enum Role<D> {
    Machine(Box<Machine<D>>),
    Follower(Box<Follower>),
}

/// A tab, with the machine or without.
pub struct Tab<D> {
    name: String,
    /// Whether anyone can see it.
    seen: bool,
    online: bool,
    /// Proof of who the visitor is, and until when. The machine may come here, so every tab keeps it, and never says it.
    google: Option<(String, u64)>,
    up: u64,
    role: Role<D>,
    out: Vec<Note>,
}

impl<D: BlockDevice> Tab<D> {
    /// A tab with a name that no other has, which had this screen before.
    pub fn new(name: String, screen: Option<u64>) -> Self {
        Tab { name, seen: true, online: true, google: None, up: 0, role: Role::Follower(Box::new(Follower::new(screen))), out: vec![] }
    }

    /// The machine, if it's in this tab.
    pub fn machine(&mut self) -> Option<&mut Machine<D>> {
        match &mut self.role {
            Role::Machine(m) => Some(m),
            Role::Follower(_) => None,
        }
    }
    /// What this tab knows of the state.
    pub fn state(&self) -> Option<&State> {
        match &self.role {
            Role::Machine(m) => Some(m.state()),
            Role::Follower(f) => f.state.as_ref(),
        }
    }
    pub fn screen(&self) -> Option<u64> {
        match &self.role {
            Role::Machine(m) => Some(m.screen),
            Role::Follower(f) => f.screen,
        }
    }
    pub fn frame(&self) -> (&[u32], i32) {
        match &self.role {
            Role::Machine(m) => m.frame(),
            Role::Follower(f) => f.surface.frame(),
        }
    }

    /// This tab has the disk now, and `m` was just started from it.
    pub fn take(&mut self, now: u64, mut m: Machine<D>) -> Result<(), Fatal> {
        let Role::Follower(f) = &mut self.role else { return Ok(()) };
        f.lose();
        // This tab's clock goes on, and what lasts a while starts from it.
        (m.online, m.seen, m.fetches.now) = (self.online, self.seen, self.up);
        m.sit(now, f.screen)?;
        // What was half typed here stays.
        let mut mine = std::mem::replace(&mut f.surface, Surface::new(0, &State::default()));
        if f.state.is_some() {
            mine.move_to(m.screen);
        } else {
            mine.restart(m.screen, m.state());
        }
        m.surface = mine;
        if let Some((token, until)) = &self.google {
            m.fetches.signed_in(token.clone(), until.saturating_sub(self.up) / 1000);
        }
        // They may have said not now.
        m.look_for_account(self.up);
        for wanted in std::mem::take(&mut f.queue) {
            m.want(now, wanted)?;
        }
        m.out.push(Note::Here { tab: None });
        self.role = Role::Machine(Box::new(m));
        Ok(())
    }

    /// Give up the disk, and go on as a follower of whoever has it next.
    pub fn give(&mut self) -> Option<D> {
        let follower = Role::Follower(Box::new(Follower::new(None)));
        match std::mem::replace(&mut self.role, follower) {
            Role::Machine(m) => {
                let Role::Follower(f) = &mut self.role else { return None };
                (f.screen, f.state, f.durable) = (Some(m.screen), Some(m.state().clone()), m.durable);
                self.out.extend(m.out);
                // What the others want from now on has to wait for the next machine.
                self.out.push(Note::Here { tab: None });
                f.surface = m.surface;
                Some(m.rt.into_device())
            }
            role => {
                self.role = role;
                None
            }
        }
    }

    pub fn event(&mut self, now: u64, event: Event, body: &[u8]) -> Result<(), Fatal> {
        match &event {
            Event::Seen(seen) => self.seen = *seen,
            Event::Online(on) => self.online = *on,
            Event::Google { token, seconds } => self.google = Some((token.clone(), self.up.saturating_add(seconds.saturating_mul(1000)))),
            _ => {}
        }
        let f = match &mut self.role {
            Role::Machine(m) => return m.event(now, event, body),
            Role::Follower(f) => f,
        };
        match event {
            Event::Seen(seen) => self.out.push(Note::Seen { tab: self.name.clone(), seen }),
            Event::Note => {
                if let Ok(note) = serde_json::from_slice(body) {
                    f.hear(note, &self.name, &mut self.out);
                }
            }
            Event::Connected(all) => f.surface.connected(all && self.google.as_ref().is_some_and(|(_, until)| self.up < *until)),
            // Before the first state there is nothing to do anything with.
            event => {
                let nothing = State::default();
                if let Event::Size(..) | Event::Sharp(_) | Event::Calm(_) | Event::Covered(_) | Event::CanConnect = event {
                    f.surface.input(event, &nothing);
                } else if let Some(intent) = f.state.as_ref().and_then(|s| f.surface.input(event, s)) {
                    f.want(intent.into(), &self.name, &mut self.out);
                }
            }
        }
        Ok(())
    }

    pub fn step(&mut self, now: u64, up: u64) -> Result<Step, Fatal> {
        self.up = up;
        match &mut self.role {
            Role::Machine(m) => m.step(now, up),
            Role::Follower(f) => {
                let connected = self.google.as_ref().is_some_and(|(_, until)| up + sites::SPARE_MS < *until);
                Ok(f.step(now, up, (&self.name, self.seen), connected, &mut self.out))
            }
        }
    }

    /// What the other tabs should hear. Everything in it but an app's own ticks is durable.
    pub fn notes(&mut self) -> Vec<Note> {
        let mut out = std::mem::take(&mut self.out);
        if let Role::Machine(m) = &mut self.role {
            out.append(&mut m.out);
        }
        out
    }
    /// Tabs that joined, so say `Event::Gone` when they are closed.
    pub fn joined(&mut self) -> Vec<String> {
        self.machine().map(|m| std::mem::take(&mut m.joined)).unwrap_or_default()
    }
}
