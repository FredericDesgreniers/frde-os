use crate::{
    archive::{read_state, write_state, Erasing, Keeper},
    library::Extension,
    model::{model_request, parse_command, parse_reply, said_so_far},
    past::{self, Hit, Loaded, Past},
    state::{clip, date, file_size, filed, kept, map_size, part, printable, timer_size, view_size, Changed, Effect, EffectState, Live, State, APP_ALLOWANCE, APP_REGAIN_MS, BACKGROUND_MS, ERROR_KEPT, STOPPED_KEPT},
    types::*,
};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    rc::Rc,
    string::{String, ToString},
    vec::Vec,
};
use fos_app::{Did, Fault, Input, Program};
use fos_log::{history::Moment, AppendError, BlockDevice, Log, OpenError, Report};
use fos_ui::{Map, Node, Spot, Theme};
use fos_json::Value;

/// The disk stopped cooperating. The only safe move is to reopen from what is
/// durable, which on a real machine means restarting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fatal {
    Disk,
    /// The log is intact, but holds something this version can't read.
    Unreadable { seq: u64 },
    Open(OpenError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Done(String),
    Rejected(String),
}

/// Work for the machine to carry out. Its start is already durable.
#[derive(Debug, Clone, PartialEq)]
pub struct Start {
    pub id: u64,
    pub kind: EffectKind,
    /// For model calls, the request to send.
    pub request: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenReport {
    pub log: Report,
    pub replayed: usize,
}

pub struct Runtime<D> {
    log: Log<D>,
    state: State,
    batch: Vec<Event>,
    /// The event that leads to what is happening now.
    cause: Option<u64>,
    /// Keeps time moving forward if the hardware clock went back.
    skew: u64,
    now: u64,
    /// Most bytes of user files and apps to keep.
    budget: usize,
    /// Compiled apps, by name, with the code and start they are for.
    programs: BTreeMap<String, (String, u64, Rc<Program>)>,
    /// Milliseconds between the ticks of each app, as far as we know them.
    rhythm: BTreeMap<String, u64>,
    /// The apps on a screen, and when each last ticked.
    ticking: BTreeMap<String, u64>,
    /// The turn on whose behalf commands are running.
    asker: Option<u64>,
    /// It's for someone else too, so that turn didn't do it.
    shared: bool,
    /// It comes from something that no turn waits for any more.
    loose: bool,
    /// The screen that what happens now came from.
    screen: u64,
    /// What happened since `news` was last called, if anyone follows.
    news: Option<Vec<Event>>,
    /// Goes up when a tick may have changed the picture without changing anything kept.
    beat: u64,
    /// Inputs that apps took during this step, so that they can't go round in circles.
    runs: u32,
    /// The batch holds something that may not wait.
    urgent: bool,
    /// When the oldest tick in the batch happened.
    since: u64,
    keeper: Keeper,
    /// Files that have just gone from history.
    erased: Vec<String>,
    /// The part of the past that was looked at last, and when.
    loaded: Option<Loaded>,
    looked: u64,
    /// The first moment that is kept, and what the log was like when we found it.
    oldest: Option<((u64, u64), (u64, u64))>,
    /// What an unfinished answer says so far, and to which effect. It's only for
    /// the screen: the log gets the answer once it's whole.
    saying: Option<(u64, String)>,
    /// What this build offers to install.
    library: &'static [Extension],
    /// An account that isn't connected, and that the person can be asked for.
    missing: Option<&'static str>,
}

/// How long the past stays in memory after someone looked at it.
const LOOKED_MS: u64 = 60_000;
/// How long ticks may wait to be written together. A power cut loses at most
/// this much of an app's own motion, and nothing that anyone did.
const TICKS_WAIT_MS: u64 = 250;
const MAX_RUNS: u32 = 32;
/// Requests that apps may make in one step of a turn without being held back.
const MAX_ASKED: u32 = 40;
/// After this many in one step, the turn no longer waits for what they ask, or one that always asks again would keep it forever.
const MAX_AWAITED: u32 = 80;

impl<D: BlockDevice> Runtime<D> {
    /// Set up an empty system on a blank device.
    pub fn format(dev: D, salt: u64) -> Result<D, Fatal> {
        Log::format(dev, salt, &write_state(&State::default())).map(Log::into_device).map_err(|_| Fatal::Disk)
    }

    /// Replay the log and record this boot. `library` is what can be installed.
    pub fn open(dev: D, now: u64, library: &'static [Extension]) -> Result<(Self, OpenReport), (Fatal, Option<D>)> {
        let opened = Log::open(dev).map_err(|(e, d)| (Fatal::Open(e), Some(d)))?;
        let first = opened.log.next_seq() - opened.events.len() as u64;
        let unreadable = |seq| (Fatal::Unreadable { seq }, None);
        let mut state = read_state(&opened.snapshot).ok_or(unreadable(first))?;
        let keeper = Keeper::new(opened.snapshot.len());
        for (i, raw) in opened.events.iter().enumerate() {
            let ev: Event = fos_json::from_slice(raw).map_err(|_| unreadable(first + i as u64))?;
            state.apply(&ev);
        }
        let report = OpenReport { log: opened.report, replayed: opened.events.len() };
        let budget = opened.log.capacity_bytes() as usize / 4;
        let skew = state.now.saturating_sub(now);
        let mut rt = Runtime {
            log: opened.log, state, batch: Vec::new(), cause: None, skew, now, budget, programs: BTreeMap::new(), rhythm: BTreeMap::new(), ticking: BTreeMap::new(), asker: None, shared: false, loose: false, screen: 0, news: None, beat: 0, runs: 0,
            urgent: false, since: 0, keeper, erased: Vec::new(), loaded: None, looked: 0, oldest: None, saying: None, library, missing: None,
        };
        rt.tick(now);
        let new = rt.state.events == 0;
        rt.emit(&Actor::System, Body::Booted);
        if new {
            rt.emit(&Actor::System, Body::Tour { on: true });
        }
        match rt.commit() {
            Ok(()) => Ok((rt, report)),
            Err(e) => Err((e, Some(rt.into_device()))),
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }
    /// Whether everything in `state` is durable. If not, only ticks are missing.
    pub fn settled(&self) -> bool {
        self.batch.is_empty()
    }
    /// Changes when an app on screen may look different, though its state is the same.
    pub fn beat(&self) -> u64 {
        self.beat
    }
    /// From now on, keep every event for `news`. Someone who starts from the
    /// state as it is now, and applies those, has the same state.
    pub fn follow(&mut self) {
        self.news.get_or_insert_default();
    }
    /// What happened since the last time. Only an app's own ticks may be in here before they are durable.
    pub fn news(&mut self) -> Vec<Event> {
        self.news.as_mut().map(core::mem::take).unwrap_or_default()
    }
    /// What the agent is saying right now, before it has finished.
    pub fn saying(&self) -> Option<&str> {
        let (id, text) = self.saying.as_ref()?;
        self.state.effects.contains_key(id).then_some(text)
    }
    pub fn log(&self) -> &Log<D> {
        &self.log
    }
    /// Writing here goes around the log, so only the simulator can.
    #[cfg(feature = "simulator")]
    pub fn device(&mut self) -> &mut D {
        self.log.device()
    }
    pub fn into_device(self) -> D {
        self.log.into_device()
    }

    fn tick(&mut self, now: u64) {
        self.now = (now + self.skew).max(self.state.now);
        self.runs = 0;
        self.screen = 0;
    }

    /// Record an event and fold it in. Nothing outside may see the result until `commit`.
    fn emit(&mut self, by: &Actor, body: Body) {
        let cause = self.cause.filter(|c| *c <= self.state.events);
        let asker = self.asker.filter(|_| matches!(by, Actor::View { .. }) && !self.shared);
        let ev = Event { at: self.now, by: by.clone(), cause, asker, screen: self.screen, body };
        self.state.apply(&ev);
        if let Body::ViewSaved { name, .. } | Body::AppChanged { name, .. } | Body::AppRestarted { name, .. } | Body::ViewDeleted { name } = &ev.body {
            self.rhythm.remove(name);
        }
        if let Body::ViewDeleted { name } = &ev.body {
            self.programs.remove(name);
        }
        if self.batch.is_empty() {
            self.since = self.now;
        }
        self.urgent |= !matches!(ev.body, Body::AppRan { input: Input::Tick, .. });
        if let Some(news) = &mut self.news {
            news.push(ev.clone());
        }
        self.batch.push(ev);
    }

    /// Record something that is about a certain screen, if one was named.
    fn emit_on(&mut self, screen: Option<u64>, by: &Actor, body: Body) {
        let from = self.screen;
        self.screen = screen.unwrap_or(from);
        self.emit(by, body);
        self.screen = from;
    }

    /// Where an app that acts by itself does so: where it can be seen, if anywhere.
    fn home_of(&self, name: &str) -> u64 {
        let shows = self.state.screens.keys().find(|s| self.state.open_on(**s) == Some(name));
        self.state.place(shows.copied().unwrap_or(self.state.last_screen))
    }

    /// Make this step's events durable, all or nothing.
    fn commit(&mut self) -> Result<(), Fatal> {
        self.make_room();
        if self.batch.is_empty() {
            return Ok(());
        }
        self.urgent = false;
        let raw: Vec<Vec<u8>> = self.batch.drain(..).map(|e| fos_json::to_vec(&e)).collect();
        match self.log.append(&raw) {
            Ok(_) => Ok(()),
            // The state already includes this batch, so a snapshot of it is the commit.
            Err(AppendError::Full) => self.keeper.overflow(&mut self.log, &self.state, &raw).map_err(|_| Fatal::Disk),
            Err(AppendError::Failed) => Err(Fatal::Disk),
        }
    }

    /// Long answers from the web that nobody asked to keep make way for what someone did, the oldest first.
    fn make_room(&mut self) {
        while self.state.stored_bytes() > self.budget {
            let oldest = self.state.fetched().min_by_key(|(_, f)| f.event).map(|(path, _)| path.clone());
            let Some(path) = oldest else { return };
            self.emit(&Actor::System, Body::FileDeleted { path });
        }
    }

    /// One small step of looking after the log, or more when it's getting full.
    fn keep(&mut self) -> Result<(), Fatal> {
        let steps = if self.log.used_percent() >= 80 { 8 } else { 1 };
        for _ in 0..steps {
            if let Some(erased) = self.keeper.step(&mut self.log, &self.state, self.now).map_err(|_| Fatal::Disk)? {
                self.loaded = None;
                // This step has been written already, so it becomes known in the next.
                self.erased = erased;
            }
        }
        Ok(())
    }

    /// Whether everything is where it should be, so there's nothing to do in between.
    pub fn tidy(&self) -> bool {
        self.keeper.idle() && self.log.unarchived().is_none()
    }

    // The past.

    fn moment(&self, p: When) -> Result<Moment, String> {
        match (p.event, p.ago, p.time) {
            (Some(n), ..) => Ok(Moment::Event(n)),
            (_, Some(secs), _) => Ok(Moment::Time(self.now.saturating_sub(secs.saturating_mul(1000)))),
            (.., Some(at)) => Ok(Moment::Time(at)),
            _ => Err("say when: with event, ago (in seconds) or time".into()),
        }
    }

    fn state_at(&mut self, p: When) -> Result<State, String> {
        let when = self.moment(p)?;
        self.past(when).ok_or_else(|| match self.oldest() {
            Some((n, at)) => format!("history starts at event {n}, on {}", date(at)),
            None => "there's no history yet".into(),
        })
    }

    fn read_history(&mut self, p: When, file: Option<String>, view: Option<String>, which: Part) -> Result<String, String> {
        let s = self.state_at(p)?;
        let when = format!("event {}, on {}", s.events, date(s.now));
        if let Some(path) = file {
            let f = s.files.get(&path).ok_or(format!("{path} didn't exist at {when}"))?;
            let (place, shown) = part(&f.content, which);
            return Ok(format!("{path} at {when} contained{place}:\n{shown}"));
        }
        if let Some(name) = view {
            s.views.get(&name).ok_or(format!("there was no view called {name} at {when}"))?;
            let (place, shown) = part(&crate::apps::describe(&s, &name, s.now, usize::MAX).to_string(), which);
            return Ok(format!("{name} at {when} was{place}:\n{shown}"));
        }
        let files: Vec<_> = s.files.keys().take(100).collect();
        let views: Vec<_> = s.views.keys().collect();
        let mut out = format!("At {when}, there were {} files: {files:?}, and the views {views:?}, with {:?} open. What had just happened:", s.files.len(), s.open_on(s.place(self.screen)));
        for (n, line) in s.news(0).collect::<Vec<_>>().into_iter().rev().take(20) {
            out += &format!("\n{n} {line}");
        }
        Ok(out)
    }

    fn search_history(&mut self, text: &str, before: Option<u64>) -> String {
        let (hits, more) = self.find(text, before, 20);
        let mut out = format!("Found {} events, newest first:", hits.len());
        for h in &hits {
            out += &format!("\n{} on {}: {}", h.event, date(h.at), h.line);
        }
        if let Some(n) = more {
            out += &format!("\nThere may be more: use \"before\": {n}");
        }
        out
    }

    /// Make files and views as they were in another state. `None` is all of them.
    fn restore(&mut self, by: &Actor, then: &State, wanted_files: Option<&[String]>, wanted_views: Option<&[String]>) -> Result<(Vec<String>, Vec<Back>), String> {
        let (mut files, mut views) = then.differs(&self.state);
        files.retain(|p| wanted_files.is_none_or(|w| w.contains(p)));
        views.retain(|n| wanted_views.is_none_or(|w| w.contains(n)));
        let size = |s: &State| files.iter().map(|p| s.kept_file(p)).sum::<usize>() + views.iter().map(|n| s.kept_view(n)).sum::<usize>();
        // Timers only come back with everything else.
        let timers = |s: &State| if wanted_files.is_none() && wanted_views.is_none() { s.timer_bytes } else { 0 };
        self.room(size(&self.state) + timers(&self.state), size(then) + timers(then)).map_err(|_| "storage is too full for that")?;
        let known = |view: bool| move |name: &String| Some(Back { name: name.clone(), view, event: then.changed_in(view, name)? });
        let back = files.iter().filter_map(known(false)).chain(views.iter().filter_map(known(true))).collect();
        for path in &files {
            match then.files.get(path) {
                Some(f) if f.fetched => {
                    self.emit(by, Body::FileWritten { path: path.clone(), content: f.content.to_string(), fetched: true })
                }
                Some(f) => self.write_file(by, path.clone(), &f.content),
                None => self.emit(by, Body::FileDeleted { path: path.clone() }),
            }
        }
        for name in &views {
            match then.views.get(name) {
                Some(v) => {
                    let (tree, code, vars) = (v.tree.clone(), v.code.clone(), v.vars.clone());
                    self.emit(by, Body::ViewSaved { name: name.clone(), tree, code, vars, data: Value::Null })
                }
                None => self.emit(by, Body::ViewDeleted { name: name.clone() }),
            }
        }
        Ok((files.into_iter().chain(views).collect(), back))
    }

    /// Bring something back as it was. The past itself stays as it is.
    fn rewind(&mut self, by: &Actor, p: When, file: Option<String>, view: Option<String>) -> Result<String, String> {
        let then = self.state_at(p)?;
        let when = format!("event {}, on {}", then.events, date(then.now));
        let one = file.is_some() || view.is_some();
        if let Some(missing) = file.iter().find(|f| !then.files.contains_key(*f)).or(view.iter().find(|v| !then.views.contains_key(*v))) {
            return Err(format!("there was no {missing} at {when}"));
        }
        if let Some(path) = file.as_ref().filter(|p| self.state.erasing.contains_key(*p)) {
            return Err(format!("{path} is being erased for good"));
        }
        let (changed, back) = if one {
            self.restore(by, &then, Some(&file.clone().into_iter().collect::<Vec<_>>()), Some(&view.clone().into_iter().collect::<Vec<_>>()))?
        } else {
            let restored = self.restore(by, &then, None, None)?;
            if self.state.theme != then.theme {
                self.emit(by, Body::ThemeChanged { name: then.theme.clone() });
            }
            if self.state.budget != then.budget {
                self.emit(by, Body::BudgetChanged { millionths: then.budget });
            }
            let timers: Vec<u64> = self.state.timers.keys().filter(|id| !then.timers.contains_key(id)).copied().collect();
            for id in timers {
                self.emit(by, Body::TimerCancelled { id });
            }
            // One that has gone off since can't go off in the past.
            for (id, t) in &then.timers {
                if t.due > self.now && !self.state.timers.contains_key(id) {
                    self.emit(by, Body::TimerSet { id: *id, due: t.due, label: t.label.clone() });
                }
            }
            // Every screen there is shows what it did, and this one what someone saw then.
            for n in self.state.screens.keys().copied().collect::<Vec<_>>() {
                let was = if n == self.screen { then.place(n) } else { n };
                let open = then.open_on(was).map(String::from);
                if then.screens.contains_key(&was) && self.state.open_on(n) != open.as_deref() {
                    self.emit_on(Some(n), by, open.map_or(Body::ViewClosed, |name| Body::ViewOpened { name }));
                }
            }
            restored
        };
        let what = file.or(view);
        self.emit(by, Body::Rewound { to: then.events, time: then.now, what: what.clone(), back, turn: None });
        Ok(format!("{} is as it was at {when}. Changed: {changed:?}", what.as_deref().unwrap_or("Everything")))
    }

    /// The state after an event that isn't the latest. Unlike `past`, this never gives
    /// an earlier one where something is damaged, though ticks in a row can be joined.
    fn exactly(&mut self, n: u64) -> Option<State> {
        let state = self.past(Moment::Event(n))?;
        let saved = n.min(self.log.next_seq() - 1);
        self.loaded.as_ref().is_some_and(|l| l.reaches(saved)).then_some(state)
    }

    /// Bring back what a request changed, except what someone else has changed since.
    fn undo(&mut self, by: &Actor, turn: Option<u64>) -> Result<String, String> {
        let me = if let Actor::Agent { turn } = by { *turn } else { self.asker.unwrap_or(0) };
        let s = &self.state;
        let over = s.finished.iter().map(|f| (f.turn, f.first));
        let mut turns: Vec<(u64, u64)> = over.chain(s.turns.iter().filter(|(id, _)| **id != me).map(|(id, t)| (*id, t.first))).collect();
        turns.retain(|(id, _)| turn.is_none_or(|t| t == *id));
        if turns.is_empty() {
            return Err("that request isn't known any more. Use rewind to go back to a moment".into());
        }
        let (turn, first) = turns.into_iter().rfind(|(id, _)| s.undoable(*id)).ok_or("there's nothing left to undo in what was asked for")?;
        let did = s.did(turn).cloned().unwrap_or_default();
        let (its, newer): (Vec<_>, Vec<_>) = did.changed.into_iter().partition(|c| s.as_left(c));
        let to = first.saturating_sub(1);
        let asked = s.chat.iter().find(|c| c.turn == Some(turn)).map_or(s.now, |c| c.at);
        let time = self.exactly(to).map_or(asked, |s| s.now);

        // Everything as it is, except for what goes back.
        let mut then = self.state.clone();
        for c in &its {
            if c.view { then.views.remove(&c.name).is_some() } else { then.files.remove(&c.name).is_some() };
        }
        let moments: BTreeSet<u64> = its.iter().filter(|c| c.was.is_some()).map(|c| c.before).collect();
        let mut gone = Vec::new();
        for at in moments {
            let old = self.exactly(at);
            for Changed { name, view, was, .. } in its.iter().filter(|c| c.before == at && c.was.is_some()) {
                let Some(old) = &old else {
                    gone.push(Back { name: name.clone(), view: *view, event: was.unwrap_or(0) });
                    continue;
                };
                if *view {
                    then.views.extend(old.views.get(name).map(|v| (name.clone(), v.clone())));
                } else {
                    then.files.extend(old.files.get(name).map(|f| (name.clone(), f.clone())));
                }
            }
        }
        if !gone.is_empty() {
            let names = gone.iter().map(|b| b.name.as_str()).collect::<Vec<_>>().join(", ");
            self.emit(by, Body::UndoLost { turn, gone });
            let rest = if self.state.undoable(turn) { ". The rest can still be undone" } else { "" };
            return Err(format!("what was there before request {turn} isn't kept any more: {}{rest}", clip(&names)));
        }
        self.restore(by, &then, None, None)?;
        // Also what the request wrote just as it was already.
        let back = its.iter().filter_map(|c| Some(Back { name: c.name.clone(), view: c.view, event: c.was? })).collect();
        let names = |of: &[Changed]| of.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", ");
        self.emit(by, Body::Rewound { to, time, what: Some(clip(&names(&its))), back, turn: Some(turn) });
        let mut done = format!("Undid request {turn}. As before: {}.", clip(&names(&its)));
        if !newer.is_empty() {
            done += &format!(" Left alone, because it changed since: {}.", clip(&names(&newer)));
        }
        if did.more {
            done += " It changed more than could be remembered, so look at the rest.";
        }
        Ok(done)
    }

    /// Record a file's new content, or only what changed if that is much shorter.
    fn write_file(&mut self, by: &Actor, path: String, content: &str) {
        let old = self.state.files.get(&path).map_or("", |f| &*f.content);
        let start = old.bytes().zip(content.bytes()).take_while(|(a, b)| a == b).count();
        let start = old.floor_char_boundary(start).min(content.floor_char_boundary(start));
        let same = old[start..].bytes().rev().zip(content[start..].bytes().rev()).take_while(|(a, b)| a == b).count();
        let end = old.ceil_char_boundary(old.len() - same).max(old.len() + content.ceil_char_boundary(content.len() - same) - content.len());
        let text = &content[start..content.len() + end - old.len()];
        let body = if text.len() + 100 < content.len() {
            Body::FileEdited { path, start, end, text: text.into() }
        } else {
            Body::FileWritten { path, content: content.into(), fetched: false }
        };
        self.emit(by, body);
    }

    fn find_files(&self, text: &str) -> String {
        let low = text.to_lowercase();
        let mut found = 0;
        let mut out = String::new();
        for (path, f) in &self.state.files {
            let line = f.content.lines().find(|l| l.to_lowercase().contains(&low));
            if line.is_none() && !path.to_lowercase().contains(&low) {
                continue;
            }
            found += 1;
            if found <= 40 {
                out += &format!("\n{path} ({} bytes): {}", f.content.len(), clip(line.unwrap_or("")));
            }
        }
        format!("{found} files have \"{}\" in their name or content{}{out}", clip(text), if found > 40 { ". The first 40:" } else { ":" })
    }

    /// Every place in one file that has a text, a screenful at a time.
    fn find_in(&self, path: &str, text: &str, from: usize) -> String {
        const MOST: usize = 20;
        // One character for each, so that they stay in the same place.
        let low = |s: &str| s.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect::<String>();
        let content = self.state.files.get(path).map_or("", |f| &*f.content);
        let (all, wanted) = (low(content), low(text));
        let start = all.char_indices().nth(from).map_or(all.len(), |(i, _)| i);
        let (mut at, mut last, mut found, mut next) = (from, start, 0, None);
        let mut out = String::new();
        for (i, _) in all[start..].match_indices(&wanted) {
            at += all[last..start + i].chars().count();
            last = start + i;
            found += 1;
            if found > MOST {
                next = next.or(Some(at));
                continue;
            }
            let around = content.chars().skip(at.saturating_sub(100)).take(400);
            out += &format!("\n{at}: {}", around.map(|c| if c == '\n' { ' ' } else { c }).collect::<String>());
        }
        let more = next.map_or(String::new(), |n| format!(" The first {MOST}, and the rest is from {n} on."));
        format!("{path} has \"{}\" in {found} places from character {from} on.{more}{out}", clip(text))
    }

    /// Run a command from the user, or from a view the user is looking at, on the machine's own screen.
    pub fn submit(&mut self, now: u64, actor: Actor, command: Command) -> Result<Outcome, Fatal> {
        self.submit_on(0, now, actor, command)
    }

    pub fn submit_on(&mut self, screen: u64, now: u64, actor: Actor, command: Command) -> Result<Outcome, Fatal> {
        self.tick(now);
        self.screen = self.state.place(screen);
        let out = self.run(&actor, command);
        self.commit()?;
        Ok(out)
    }

    /// Run a command that a view's author put on a button, which the person pressed. It is checked like any untrusted input.
    pub fn submit_raw(&mut self, screen: u64, now: u64, view: &str, command: &Value) -> Result<Outcome, Fatal> {
        self.tick(now);
        self.screen = self.state.place(screen);
        let actor = Actor::Press { view: view.into() };
        let out = self.run_raw(&actor, command);
        self.commit()?;
        Ok(out)
    }

    /// Do something that `cause` led to, unless all this began even earlier.
    fn led_by<T>(&mut self, cause: u64, what: impl FnOnce(&mut Self) -> T) -> T {
        let outer = self.cause;
        self.cause = outer.or(Some(cause));
        let out = what(self);
        self.cause = outer;
        out
    }

    fn run_raw(&mut self, actor: &Actor, command: &Value) -> Outcome {
        match parse_command(command) {
            Ok(c) => self.run(actor, c),
            Err(reason) => {
                let reason = format!("invalid command: {reason}");
                // Keep the evidence, but don't let junk fill the log.
                let command = Value::String(clip(&command.to_string()));
                self.emit(actor, Body::CommandRejected { command, reason: kept(&reason, ERROR_KEPT) });
                Outcome::Rejected(reason)
            }
        }
    }

    fn run(&mut self, actor: &Actor, command: Command) -> Outcome {
        if let Err(reason) = self.check(&command) {
            return self.reject(actor, &command.describe(), reason);
        }
        // Whatever this makes apps ask for is for the same turn.
        let before = self.asker;
        if let Actor::Agent { turn } = actor {
            self.asker = Some(*turn);
        }
        // The first event of a command leads to all others.
        let out = self.led_by(self.state.events + 1, |rt| rt.perform(actor, command));
        self.asker = before;
        out
    }

    fn reject(&mut self, actor: &Actor, what: &str, reason: String) -> Outcome {
        let command = Value::String(clip(what));
        self.emit(actor, Body::CommandRejected { command, reason: kept(&reason, ERROR_KEPT) });
        Outcome::Rejected(reason)
    }

    // Apps.

    /// The compiled code of an app.
    fn program(&mut self, name: &str) -> Result<Rc<Program>, String> {
        let v = self.state.views.get(name).ok_or("that app is gone")?;
        if let Some((code, born, p)) = self.programs.get(name) {
            if *born == v.born && *code == v.code {
                return Ok(p.clone());
            }
        }
        let p = Rc::new(Program::new(&v.code, v.born, &Live(&self.state, self.now))?);
        self.programs.insert(name.into(), (v.code.clone(), v.born, p.clone()));
        Ok(p)
    }

    /// The maps that a view shows now.
    fn maps_on(&mut self, name: &str) -> Result<Vec<Map>, String> {
        let shown;
        let tree = if self.state.views[name].is_app() {
            let program = self.program(name)?;
            shown = program.view(&self.state.views[name].vars, &Live(&self.state, self.now))?;
            &shown
        } else {
            &self.state.views[name].tree
        };
        let mut out = Vec::new();
        tree.walk(&mut |n| {
            if let Node::Map(m) = n {
                out.push((**m).clone());
            }
        });
        Ok(out)
    }

    /// Commands that an app gave, in the same batch as the input that made it give them.
    fn obey(&mut self, name: &str, commands: Vec<Value>) {
        let actor = Actor::View { name: name.into() };
        for c in commands {
            self.run_raw(&actor, &c);
        }
    }

    /// Milliseconds between the ticks of an app, or `u64::MAX` if it has none.
    fn every(&mut self, name: &str) -> u64 {
        if let Some(every) = self.rhythm.get(name) {
            return *every;
        }
        let program = self.program(name).ok();
        let every = program.and_then(|p| p.every(&self.state.views[name].vars, &Live(&self.state, self.now))).unwrap_or(u64::MAX);
        self.rhythm.insert(name.into(), every);
        every
    }

    /// Do something with the answer to a request. What an app makes of it is part of the turn
    /// that asked for it, also when that is over.
    fn answer<T>(&mut self, to: &Effect, what: impl FnOnce(&mut Self) -> T) -> T {
        self.asker = to.asker.or(to.turn);
        self.loose = to.turn.is_none();
        self.shared = match (to.asker, &to.by, &to.kind) {
            (Some(turn), Actor::View { name }, EffectKind::Web(Web { tag: Some(_), .. })) => self.state.used_since(name, turn, to.cause),
            (asker, ..) => asker.is_none(),
        };
        let out = what(self);
        (self.asker, self.shared, self.loose) = (None, false, false);
        out
    }

    /// Tell an app how a request of its own ended. A turn that waited for it
    /// gets what the app makes of the answer.
    fn tell(&mut self, name: &str, w: &Web, result: EffectResult, to: &Effect) {
        let turn = to.turn;
        let mut event = fos_json::json!({"type": "web", "tag": w.tag, "status": 0, "body": ""});
        let what = w.describe();
        let how;
        if to.kind.watches() {
            event["watch"] = true.into();
        }
        match result {
            EffectResult::Answer { status, body, truncated } => {
                how = format!("answered {status} with {} characters{}", body.chars().count(), if truncated { ", which is only the start" } else { "" });
                if truncated {
                    event["error"] = format!("the answer is larger than there is room for, so this is only the first {} bytes", body.len()).into();
                }
                (event["status"], event["body"], event["truncated"]) = (status.into(), body.into(), truncated.into());
            }
            EffectResult::Failed(why) => {
                how = format!("didn't go through: {why}");
                event["error"] = why.into();
            }
            _ => {
                how = "was interrupted".into();
                event["error"] = "it was interrupted, and may or may not have gone through".into();
            }
        }
        // What it opens now belongs where the agent was asked, or else where the app is.
        let asked_on = turn.and_then(|t| self.state.turns.get(&t)).map(|t| self.state.place(t.screen));
        self.screen = asked_on.unwrap_or_else(|| self.home_of(name));
        let app = Actor::View { name: name.into() };
        let (out, answer) = self.give(&app, name, Input::Event(event), None);
        let text = match (out, answer) {
            (Outcome::Rejected(why), _) => Some(why),
            (_, Some(answer)) => Some(self.quote(format!("{name} answered"), &answer)),
            // An app that shows a mistake of its own hasn't failed, so only the agent can see that something is wrong.
            (Outcome::Done(did), _) => Some(format!("{what} {how}. {did}")),
        };
        // Something the app did may have ended the turn.
        if let (Some(turn), Some(mut text)) = (turn.filter(|t| self.state.turns.contains_key(t)), text) {
            if self.state.turns[&turn].asked >= MAX_AWAITED {
                text += " Apps asked for so much in this step that what they ask for from now on goes on without you.";
            }
            self.emit(&app, Body::TurnFeedback { turn, text });
        }
    }

    fn drive(&mut self, by: &Actor, name: &str, input: Input, heard: Option<u64>) -> Outcome {
        self.give(by, name, input, heard).0
    }

    /// Give an app one input. This is the only way an app ever runs. Also
    /// returns what it answered, if it did.
    fn give(&mut self, by: &Actor, name: &str, input: Input, heard: Option<u64>) -> (Outcome, Option<Value>) {
        let what = format!("{name}: {}", input.describe());
        self.runs += 1;
        if self.runs > MAX_RUNS {
            return (self.reject(by, &what, "apps are setting each other off in circles".into()), None);
        }
        let waited_for = !self.loose && self.asker.and_then(|t| self.state.turns.get(&t)).is_some_and(|t| t.asked < MAX_ASKED);
        let alone = matches!(input, Input::Tick | Input::Event(_)) && !waited_for;
        let background = input == Input::Tick && self.every(name) >= BACKGROUND_MS;
        let program = self.program(name);
        // To go on watching after an answer is free, since that comes only when there's something new.
        let watched = match &input {
            Input::Event(e) if e["type"] == "web" => e["tag"].clone(),
            _ => Value::Null,
        };
        let counts = |c: &&Value| watched.is_null() || c["watch"] != true || c["tag"] != watched || c["do"] != "web.request";
        let v = &self.state.views[name];
        let ran = program.map_err(Fault::Broke).and_then(|p| p.run(&v.vars, &input, &Live(&self.state, self.now)));
        let ran = ran.and_then(|did: Did| {
            let gave = did.commands.iter().filter(counts).count() as u64;
            let wait = v.busy_until.max(self.now) + APP_REGAIN_MS * gave;
            if alone && gave > 0 && wait > self.now + APP_REGAIN_MS * APP_ALLOWANCE {
                return Err(Fault::Broke("it gave too many commands by itself".into()));
            }
            let grown = did.vars.as_ref().map_or(0, |n| view_size(&v.code, fos_app::size(n))).saturating_sub(self.state.kept_view(name));
            if grown > 0 {
                self.room(0, grown).map_err(Fault::Broke)?;
            }
            Ok(did)
        });
        match ran {
            Ok(did) => {
                self.rhythm.insert(name.into(), did.every.unwrap_or(u64::MAX));
                let changes = did.vars.as_ref().map(|new| fos_app::diff(&v.vars, new)).unwrap_or_default();
                if input == Input::Tick && !background && changes.is_empty() && did.commands.is_empty() {
                    // Nothing happened, but a clock may show another time.
                    self.beat += 1;
                    return (Outcome::Done(what), None);
                }
                let asked = if let Input::Run { action, .. } = &input { Some(format!("{name} answered to {action}")) } else { None };
                let done = match (&asked, &did.vars) {
                    // Nobody reads what a tick or an event did.
                    _ if alone => what,
                    (_, Some(new)) => format!("{what}. {}", crate::apps::explain(&v.vars, new)),
                    _ => format!("{what}. Nothing changed."),
                };
                let gave = if alone { did.commands.iter().filter(counts).count() as u64 } else { 0 };
                self.emit(by, Body::AppRan { name: name.into(), input, changes, heard, gave, times: 1 });
                self.led_by(self.state.events, |rt| rt.obey(name, did.commands));
                let done = match (asked, &did.answer) {
                    (Some(what), Some(answer)) => self.quote(what, answer),
                    _ => done,
                };
                (Outcome::Done(done), did.answer)
            }
            Err(Fault::Refused(why)) => (self.reject(by, &what, why), None),
            Err(Fault::Broke(error)) => {
                self.emit(by, Body::AppFailed { name: name.into(), input, error: kept(&error, STOPPED_KEPT) });
                (Outcome::Rejected(format!("{name} stopped: {error}")), None)
            }
        }
    }

    /// New values for an app's variables, if it works with them.
    fn changes(&mut self, name: &str, values: fos_json::Map) -> Result<Vec<fos_app::Change>, String> {
        let program = self.program(name)?;
        let old = &self.state.views[name].vars;
        let mut new = old.clone();
        for (path, to) in values {
            let mut at: Vec<Value> = Vec::new();
            let mut place = Some(old);
            for step in path.split('.') {
                // A number is a place in a list, unless it's a name here.
                let step = match (place, step.parse::<u64>()) {
                    (Some(Value::Array(_)), Ok(n)) => Value::from(n),
                    _ => Value::from(step),
                };
                place = place.and_then(|p| match &step {
                    Value::String(k) => p.get(k.as_str()),
                    n => p.get(n.as_u64()? as usize),
                });
                at.push(step);
            }
            if !fos_app::fits(&new, &at) {
                let names: Vec<&String> = old.as_object().into_iter().flat_map(|o| o.keys()).collect();
                return Err(format!("there's no {} in {name}. Its variables: {names:?}", clip(&path)));
            }
            fos_app::apply(&mut new, &[fos_app::Change { at, to, gone: false, more: false }]);
        }
        self.room(fos_app::size(old), fos_app::size(&new))?;
        program.view(&new, &Live(&self.state, self.now)).map_err(|e| format!("the app doesn't work with that: {e}"))?;
        Ok(fos_app::diff(old, &new))
    }

    /// Let apps hear what happened, and tick: slow ones always, fast ones on a screen.
    fn run_apps(&mut self) {
        let last = self.state.signals.back().map_or(0, |s| s.n);
        let behind = |v: &crate::View| v.is_app() && v.error.is_none() && v.heard < last;
        let names: Vec<String> = self.state.views.iter().filter(|(_, v)| behind(v)).map(|(n, _)| n.clone()).collect();
        for name in names {
            if !self.program(&name).is_ok_and(|p| p.hears) {
                continue;
            }
            let heard = self.state.views[&name].heard;
            let news: Vec<_> = self.state.signals.iter().filter(|s| s.n > heard && s.n <= last).cloned().collect();
            for s in news {
                // An earlier one may have stopped or deleted it.
                if self.state.views.get(&name).is_some_and(|v| v.is_app() && v.error.is_none() && v.heard < s.n) && self.runs < MAX_RUNS {
                    self.screen = self.home_of(&name);
                    self.drive(&Actor::View { name: name.clone() }, &name, Input::Event(s.event), Some(s.n));
                }
            }
        }

        let runs = |v: &crate::View| v.is_app() && v.error.is_none();
        let slow: Vec<String> = self.state.views.iter().filter(|(_, v)| runs(v) && self.now >= v.ticked + BACKGROUND_MS).map(|(n, _)| n.clone()).collect();
        for name in slow {
            let every = self.every(&name);
            // An earlier one may have stopped or deleted it.
            let due = self.state.views.get(&name).is_some_and(|v| runs(v) && self.now >= v.ticked.saturating_add(every));
            if every >= BACKGROUND_MS && due && self.runs < MAX_RUNS {
                self.screen = self.home_of(&name);
                self.drive(&Actor::View { name: name.clone() }, &name, Input::Tick, None);
            }
        }
        let open: BTreeSet<String> = self.state.screens.values().filter_map(|s| s.open.clone()).collect();
        self.ticking.retain(|n, _| open.contains(n));
        for name in open {
            // One that ticked just now may have stopped or deleted it.
            if !self.state.views.get(&name).is_some_and(|v| runs(v)) {
                self.ticking.remove(&name);
                continue;
            }
            let every = self.every(&name);
            let last = *self.ticking.entry(name.clone()).or_insert(self.now);
            if every < BACKGROUND_MS && self.now >= last + every {
                // Don't try to catch up on ticks that were missed.
                self.ticking.insert(name.clone(), self.now);
                self.screen = self.home_of(&name);
                self.drive(&Actor::View { name: name.clone() }, &name, Input::Tick, None);
            }
        }
    }

    /// Is this command valid right now, whoever is asking?
    fn check(&self, c: &Command) -> Result<(), String> {
        let s = &self.state;
        let need = |ok: bool, why: &str| if ok { Ok(()) } else { Err(why.to_string()) };
        match c {
            Command::Prompt { text } => {
                need(!text.trim().is_empty(), "nothing to ask")?;
                let long = if text.len() > MAX_PROMPT { file_size(MAX_PATH, text.len()) } else { 0 };
                self.room(0, s.turn_size() + long)
            }
            Command::CancelTurn { turn } => need(s.turns.contains_key(turn), "that request isn't running"),
            Command::FileWrite { path, content } => {
                check_name(path)?;
                need(clean(content), "files can only hold text")?;
                self.room(s.kept_file(path), file_size(path.len(), content.len()))
            }
            Command::FileEdit { path, old, new } => {
                let f = s.files.get(path).ok_or_else(|| format!("{} doesn't exist", clip(path)))?;
                need(clean(new), "files can only hold text")?;
                need(!old.is_empty(), "say which text to change")?;
                match f.content.matches(old.as_str()).count() {
                    0 => return Err(format!("{} doesn't have that text", clip(path))),
                    1 => {}
                    n => return Err(format!("{} has that text {n} times: give more of what is around it", clip(path))),
                }
                self.room(s.kept_file(path), file_size(path.len(), f.content.len() + new.len() - old.len()))
            }
            Command::FileRead { path, .. } | Command::FileDelete { path } => {
                need(s.files.contains_key(path), &format!("{} doesn't exist", clip(path)))
            }
            Command::FileMove { path, to } => {
                need(s.files.contains_key(path), &format!("{} doesn't exist", clip(path)))?;
                check_name(to)?;
                need(!s.files.contains_key(to), &format!("{} already exists", clip(to)))?;
                let size = s.files.get(path).map_or(0, |f| f.content.len());
                self.room(s.kept_file(path), file_size(to.len(), size))
            }
            Command::FileFind { path: Some(path), .. } if !s.files.contains_key(path) => Err(format!("{} doesn't exist", clip(path))),
            Command::FileFind { text, .. } | Command::HistoryFind { text, .. } | Command::TimerFind { text } => {
                need(!text.trim().is_empty() && text.len() <= 200, "say what to look for")
            }
            Command::FileErase { path } => {
                check_name(path)?;
                need(!s.erasing.contains_key(path), "that is being erased already")?;
                self.room(s.kept_file(path), s.erase_size())
            }
            Command::HistoryRead { file, view, .. } | Command::Rewind { file, view, .. } => {
                need(file.is_none() || view.is_none(), "give a file or a view, not both")
            }
            Command::Undo { .. } => Ok(()),
            Command::TimerSet { secs, label } => {
                need((1..=31_536_000).contains(secs), "timers run from 1 second to 1 year")?;
                need(clean(label), "that label can't be used")?;
                self.room(0, timer_size(label))
            }
            Command::TimerCancel { id } => need(s.timers.contains_key(id), "that timer doesn't exist"),
            Command::ViewSave { name, tree, code } => {
                check_name(name)?;
                let old = s.kept_view(name);
                let tree = match (tree, code) {
                    (Some(tree), None) => tree,
                    (None, Some(code)) => {
                        self.room(old, view_size(code, 0))?;
                        let command = |c: &Value| parse_command(c).map(|_| ());
                        return fos_app::try_out(code, &Value::Null, &Live(s, self.now), &command)
                            .map_err(|e| format!("the app was tried out and doesn't work yet: {e}"));
                    }
                    _ => return Err("a view needs either a tree or code".into()),
                };
                let size = fos_json::to_string(tree).len();
                self.room(old, view_size("", size))?;
                tree.validate(&mut |a| parse_command(a).map(|_| ())).and_then(|_| tree.slip()).map_err(|e| e.0)
            }
            Command::AppKey { name, .. } | Command::AppPress { name, .. } | Command::AppSet { name, .. } => {
                let app = s.views.get(name).filter(|v| v.is_app());
                let app = app.ok_or_else(|| format!("there's no app called {}", clip(name)))?;
                need(app.error.is_none(), "that app has stopped: fix its code, or restart it")
            }
            Command::AppRun { name, action, .. } => {
                let app = s.views.get(name).filter(|v| v.is_app());
                let app = app.ok_or_else(|| format!("there's no app called {}", clip(name)))?;
                need(app.error.is_none(), "that app has stopped: fix its code, or restart it")?;
                need(action.len() <= MAX_PATH, "that isn't the name of an action")
            }
            Command::AppInstall { name } => {
                let known: Vec<&str> = self.library.iter().map(|a| a.name).collect();
                let app = self.library.iter().find(|a| a.name == name);
                let app = app.ok_or_else(|| {
                    let (last, others) = known.split_last().unwrap_or((&"nothing", &[]));
                    format!("only {}{}{last} can be installed", others.join(", "), if others.is_empty() { "" } else { " and " })
                })?;
                self.check(&Command::ViewSave { name: name.clone(), tree: None, code: Some(app.code.into()) })
            }
            Command::MapMove { name, center: (lat, lon), zoom, .. } => {
                need(s.views.contains_key(name), &format!("there's no view called {}", clip(name)))?;
                need((-90.0..=90.0).contains(lat) && (-180.0..=180.0).contains(lon), "the center of a map is its latitude, from -90 to 90, and its longitude, from -180 to 180")?;
                need(zoom.is_none_or(|z| (0.0..=20.0).contains(&z)), "the zoom of a map goes from 0 to 20")
            }
            Command::AppRestart { name, .. } => {
                need(s.views.get(name).is_some_and(|v| v.is_app()), &format!("there's no app called {}", clip(name)))
            }
            Command::ViewClose { screen: Some(n) } | Command::ViewOpen { screen: Some(n), .. } if !s.screens.contains_key(n) => {
                Err(format!("there's no screen {n}"))
            }
            Command::ViewClose { .. } | Command::Tour { .. } => Ok(()),
            Command::ViewOpen { name, .. } | Command::ViewDelete { name } | Command::ViewRead { name, .. } => {
                need(s.views.contains_key(name), &format!("there's no view called {}", clip(name)))
            }
            Command::BudgetSet { dollars } => need(millionths(*dollars) >= STEP_GUESS, "a budget is at least a cent"),
            Command::ThemeSet { name } => {
                need(Theme::NAMES.contains(&name.as_str()), "themes are dark and light")
            }
            Command::Notice { text } => need(!text.trim().is_empty() && text.len() <= MAX_NOTICE, "a notice is one or two short sentences"),
            Command::MessageSend { to, body } => {
                need(!to.trim().is_empty() && to.len() <= 200 && clean(to), "who is it to?")?;
                need(!to.contains('\n'), "who is it to?")?;
                need(!body.is_empty() && clean(body), "that message can't be sent")?;
                self.room(0, s.effect_size(&EffectKind::Send { to: to.clone(), body: body.clone() }))
            }
            Command::Web(w) => {
                let token = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
                need(w.method.len() <= 20 && w.method.bytes().all(|b| b.is_ascii_uppercase()) && !w.method.is_empty(), "that isn't a request method")?;
                need(!w.url.trim().is_empty() && w.url.len() <= 4000 && !w.url.chars().any(char::is_control), "that isn't a web address")?;
                need(w.headers.len() <= 50, "too many headers")?;
                need(w.headers.iter().all(|(n, v)| token(n) && v.len() <= 8000 && !v.chars().any(char::is_control)), "those headers can't be sent")?;
                // What is on its way is kept too, until it's gone.
                self.room(0, s.effect_size(&EffectKind::Web(w.clone())))?;
                w.save.as_deref().map_or(Ok(()), check_name)?;
                need(w.save.is_none() || w.tag.is_none(), "give `save` or `tag`, not both")?;
                need(w.tag.as_ref().is_none_or(|t| t.len() <= MAX_PATH), "that tag is too long")?;
                need(!w.watch || (w.tag.is_some() && w.method == "GET" && w.url.starts_with(T3)), "only an app can watch, with a `tag`, and only an address that starts with t3://")?;
                if let Some(account) = &w.sign_in {
                    need(token(account) && account.len() <= MAX_PATH, "that isn't the name of an account")?;
                    need(w.url.starts_with("https://"), "an account can only be used with an address that starts with https://")?;
                }
                Ok(())
            }
            Command::Power { .. } => {
                let already = s.effects.values().any(|e| matches!(e.kind, EffectKind::Power { .. }));
                need(!already, "already shutting down")
            }
            Command::Resolve { id, .. } => need(
                s.effects.get(id).is_some_and(|e| e.state == EffectState::Unknown),
                "there's nothing to settle",
            ),
            Command::AccountSkip { account } => need(s.wants(account).next().is_some(), "nothing waits for that account"),
        }
    }

    /// Whether there is room for `size` bytes in the place of `was` bytes that are kept now.
    /// All that grows asks this, because what doesn't fit in a snapshot can't be saved.
    fn room(&self, was: usize, size: usize) -> Result<(), String> {
        let fits = (self.state.kept_bytes() - was).saturating_add(size) <= self.budget;
        // Less than before is always fine, or nobody could make room by shortening something.
        if fits || size <= was { Ok(()) } else { Err("storage is full".into()) }
    }

    /// What an app answered, for a turn to read. A long answer goes to a file, so that it can read on.
    fn quote(&mut self, what: String, answer: &Value) -> String {
        let said = format!("{what}: {answer}");
        if self.asker.is_none_or(|t| !self.state.turns.contains_key(&t)) || said.chars().nth(SHOWN).is_none() {
            return said;
        }
        let mut text = answer.as_str().map_or_else(|| answer.to_string(), String::from);
        text.retain(printable);
        let all = text.len();
        text.truncate(text.floor_char_boundary(self.budget.saturating_sub(self.state.kept_bytes() + file_size(MAX_PATH, 0))));
        let path = format!("web/app {}", self.state.events);
        let told = filed(&what, &path, &text, text.len() < all);
        self.emit(&Actor::System, Body::FileWritten { path, content: text, fetched: true });
        told
    }

    /// What stays of a text in the conversation. All of a long one goes to a file. What a person
    /// asks stays there, and what an agent says can make way for something else.
    fn start_of(&mut self, mut text: String, what: &str, fetched: bool) -> String {
        text.retain(printable);
        if text.len() <= MAX_PROMPT {
            return text;
        }
        let (start, all) = (crate::state::cut(&text, MAX_PROMPT / 2), text.chars().count());
        text.truncate(text.floor_char_boundary(self.budget.saturating_sub(self.state.kept_bytes() + file_size(MAX_PATH, 0))));
        let path = format!("{what}/{}", self.state.events);
        let left = if text.chars().count() < all { ", as far as there was room" } else { "" };
        self.emit(&Actor::System, Body::FileWritten { path: path.clone(), content: text, fetched });
        format!("{start}\n(This is only the start. All {all} characters are in {path}{left}.)")
    }

    fn find_timers(&self, text: &str) -> String {
        let wanted = text.to_lowercase();
        let found = self.state.timers.iter().filter(|(_, t)| t.label.to_lowercase().contains(&wanted));
        let mut out = String::new();
        for (n, (id, t)) in found.enumerate() {
            let line = format!("{id}: {} in {} seconds\n", clip(&t.label), t.due.saturating_sub(self.now) / 1000);
            if out.len() + line.len() > SHOWN {
                return out + &format!("(These are the first {n}. Say more of the label to see others.)");
            }
            out += &line;
        }
        if out.is_empty() { format!("no timer is called {text}") } else { out }
    }

    /// Carry out a command that has been checked.
    fn perform(&mut self, by: &Actor, command: Command) -> Outcome {
        let id = self.state.next_id();
        let mut done = command.describe();
        match command {
            Command::Prompt { text } => {
                let prompt = self.start_of(text, "asked", !matches!(by, Actor::User | Actor::Press { .. }));
                let before = self.state.turns.len();
                self.emit(by, Body::TurnStarted { id, prompt });
                if before >= TURNS_AT_ONCE && matches!(by, Actor::User | Actor::Press { .. }) {
                    self.emit(&Actor::System, Body::Noticed { text: format!("That has to wait, because {before} other requests aren't done yet.") });
                }
            }
            Command::TimerFind { text } => return Outcome::Done(self.find_timers(&text)),
            Command::BudgetSet { dollars } => self.emit(by, Body::BudgetChanged { millionths: millionths(dollars) }),
            Command::CancelTurn { turn } => {
                // What an app asked for by itself or for someone else goes on, also if this turn waited for it too.
                let its = |e: &Effect| e.by == Actor::Agent { turn } || (e.turn, e.asker) == (Some(turn), Some(turn));
                let mine = |e: &Effect| its(e) && matches!(e.state, EffectState::Waiting { .. });
                let waiting: Vec<u64> = self.state.effects.iter().filter(|(_, e)| mine(e)).map(|(id, _)| *id).collect();
                for id in waiting {
                    self.emit(by, Body::EffectResolved { id, again: false });
                }
                self.emit(by, Body::TurnEnded { turn, error: Some("Stopped.".into()) })
            }
            Command::FileWrite { path, content } => self.write_file(by, path, &content),
            Command::FileFind { text, path: Some(path), from } => return Outcome::Done(self.find_in(&path, &text, from)),
            Command::FileFind { text, .. } => return Outcome::Done(self.find_files(&text)),
            Command::FileEdit { path, old, new } => {
                let content = self.state.files.get(&path).map_or(String::new(), |f| f.content.replacen(&old, &new, 1));
                self.write_file(by, path, &content);
            }
            Command::FileErase { path } => {
                if self.state.files.contains_key(&path) {
                    self.emit(by, Body::FileDeleted { path: path.clone() });
                }
                self.emit(by, Body::EraseStarted { path });
            }
            Command::HistoryFind { text, before } => return Outcome::Done(self.search_history(&text, before)),
            Command::HistoryRead { point, file, view, part } => {
                return match self.read_history(point, file, view, part) {
                    Ok(text) => Outcome::Done(text),
                    Err(why) => self.reject(by, &done, why),
                }
            }
            Command::Rewind { point, file, view } => match self.rewind(by, point, file, view) {
                Ok(text) => done = text,
                Err(why) => return self.reject(by, &done, why),
            },
            Command::Undo { turn } => match self.undo(by, turn) {
                Ok(text) => done = text,
                Err(why) => return self.reject(by, &done, why),
            },
            Command::FileRead { path, part: which } => {
                let (place, shown) = part(self.state.files.get(&path).map_or("", |f| &*f.content), which);
                return Outcome::Done(format!("{path} contains{place}:\n{shown}"));
            }
            Command::FileDelete { path } => self.emit(by, Body::FileDeleted { path }),
            Command::FileMove { path, to } => {
                // Both events are in one batch, so a crash can't lose or double the file.
                let content = self.state.files.get(&path).map_or(String::new(), |f| f.content.to_string());
                self.emit(by, Body::FileWritten { path: to, content, fetched: false });
                self.emit(by, Body::FileDeleted { path });
            }
            Command::TimerSet { secs, label } => {
                self.emit(by, Body::TimerSet { id, due: self.now + secs * 1000, label })
            }
            Command::TimerCancel { id } => self.emit(by, Body::TimerCancelled { id }),
            Command::ViewSave { name, tree, code } => {
                let code = code.unwrap_or_default();
                if let Some(tree) = tree {
                    self.emit(by, Body::ViewSaved { name, tree, code, vars: Value::Null, data: Value::Null });
                    return Outcome::Done(done);
                }
                // An app's `state` outlives changes to its code, unless they don't work together.
                let old = self.state.views.get(&name).map(|v| v.vars["state"].clone()).filter(|d| !d.is_null());
                let host = Live(&self.state, self.now);
                let old = old.filter(|d| fos_app::try_out(&code, d, &host, &|_| Ok(())).is_ok()).unwrap_or(Value::Null);
                let begun = Program::new(&code, self.now, &host).and_then(|p| p.begin(&old, &host));
                match begun {
                    Ok((vars, did)) => {
                        let was = self.state.kept_view(&name);
                        if let Err(why) = self.room(was, view_size(&code, fos_app::size(&vars))) {
                            return self.reject(by, &done, why);
                        }
                        let tree = fos_ui::Node::Column { children: Vec::new() };
                        self.emit(by, Body::ViewSaved { name: name.clone(), tree, code, vars, data: Value::Null });
                        self.obey(&name, did.commands);
                    }
                    Err(e) => return Outcome::Rejected(e),
                }
            }
            Command::ViewRead { name, part: which } => {
                let (place, shown) = part(&crate::apps::describe(&self.state, &name, self.now, usize::MAX).to_string(), which);
                return Outcome::Done(format!("{name} is{place}:\n{shown}"));
            }
            Command::ViewClose { screen } => self.emit_on(screen, by, Body::ViewClosed),
            Command::AppKey { name, key } => return self.drive(by, &name, Input::Key(key), None),
            Command::AppPress { name, press } => return self.drive(by, &name, Input::Press(press), None),
            Command::AppRun { name, action, with } => return self.drive(by, &name, Input::Run { action, with }, None),
            Command::AppInstall { name } => {
                let code = self.library.iter().find(|a| a.name == name).map(|a| a.code.into());
                if let Outcome::Rejected(why) = self.perform(by, Command::ViewSave { name, tree: None, code }) {
                    return Outcome::Rejected(why);
                }
            }
            Command::AppSet { name, values } => match self.changes(&name, values) {
                Ok(changes) => {
                    let before = self.state.views[&name].vars.clone();
                    self.emit(by, Body::AppChanged { name: name.clone(), changes });
                    done = format!("{done}. {}", crate::apps::explain(&before, &self.state.views[&name].vars));
                }
                Err(e) => return self.reject(by, &done, e),
            },
            Command::AppRestart { name, fresh } => {
                let v = &self.state.views[&name];
                let old = if fresh { Value::Null } else { v.vars["state"].clone() };
                let host = Live(&self.state, self.now);
                match Program::new(&v.code, self.now, &host).and_then(|p| p.begin(&old, &host)) {
                    Ok((vars, did)) => {
                        if let Err(why) = self.room(self.state.kept_view(&name), view_size(&v.code, fos_app::size(&vars))) {
                            return self.reject(by, &done, why);
                        }
                        self.emit(by, Body::AppRestarted { name: name.clone(), vars });
                        self.obey(&name, did.commands);
                    }
                    Err(e) => return self.reject(by, &done, e),
                }
            }
            Command::ViewOpen { name, screen } => self.emit_on(screen, by, Body::ViewOpened { name }),
            Command::ViewDelete { name } => self.emit(by, Body::ViewDeleted { name }),
            Command::MapMove { name, map, center: (lat, lon), zoom } => {
                let maps = match self.maps_on(&name) {
                    Ok(maps) => maps,
                    Err(why) => return self.reject(by, &done, why),
                };
                let Some(m) = maps.iter().find(|m| m.id() == map) else {
                    let known: Vec<&str> = maps.iter().map(|m| m.id()).collect();
                    let why = if known.is_empty() { format!("there's no map on {name}") } else { format!("{name} has no map called {}, only: {}", clip(&map), known.join(", ")) };
                    return self.reject(by, &done, why);
                };
                let home = m.says();
                let now = self.state.views[&name].moved(m).unwrap_or(home);
                let to = Spot { lat, lon, zoom: zoom.unwrap_or(now.zoom) }.tidy();
                if to != now {
                    let more = if self.state.views[&name].maps.contains_key(&map) { 0 } else { map_size(&map) };
                    if let Err(why) = self.room(0, more) {
                        return self.reject(by, &done, why);
                    }
                    self.emit(by, Body::MapMoved { name, map, to: to.into(), home: home.into() });
                }
            }
            Command::Tour { on } => self.emit(by, Body::Tour { on }),
            Command::ThemeSet { name } => self.emit(by, Body::ThemeChanged { name }),
            Command::Notice { text } => self.emit(by, Body::Noticed { text: speakable(&text) }),
            Command::MessageSend { to, body } => self.request(by, EffectKind::Send { to, body }),
            Command::Power { reboot } => self.request(by, EffectKind::Power { reboot }),
            Command::Web(w) => {
                let kind = EffectKind::Web(w.clone());
                // Whoever watches something else now has no use for what it watched before.
                let older = |e: &Effect| w.watch && e.by == *by && e.kind != kind && matches!(&e.kind, EffectKind::Web(o) if o.watch && o.tag == w.tag);
                let older: Vec<u64> = self.state.effects.iter().filter(|(_, e)| older(e)).map(|(id, _)| *id).collect();
                for id in older {
                    self.emit(by, Body::EffectResolved { id, again: false });
                }
                // An app that keeps asking while there's no network gets one answer when it's back.
                let live = |t: &u64| self.state.turns.contains_key(t);
                // No turn waits for what someone watches: it only ends when there is news.
                let turn = self.awaits(by).filter(|_| !w.watch);
                // Only one turn can wait for an effect.
                let taken = |e: &Effect| turn.is_some() && e.turn != turn && e.turn.as_ref().is_some_and(live);
                let same = |e: &Effect| e.by == *by && e.kind == kind && e.state != EffectState::Unknown && !taken(e);
                let sent = self.state.effects.iter().find(|(_, e)| same(e)).map(|(id, e)| (*id, e.clone()));
                if let Some((id, e)) = sent.filter(|_| w.tag.is_some() && w.repeatable()) {
                    // A turn that wants the same waits for it too, instead of asking again and again.
                    let turn = turn.filter(|_| e.turn != turn);
                    let others = e.asker.is_some() && e.asker != self.asker.filter(|_| !self.shared);
                    let wanted = !e.wanted && self.state.personal(turn.or(self.asker), self.cause.unwrap_or(0));
                    if !w.watch && (turn.is_some() || others || wanted) {
                        self.emit(by, Body::EffectShared { id, turn });
                    }
                    return Outcome::Done(format!("{done}, which is on its way already"));
                }
                self.request(by, kind)
            }
            Command::Resolve { id, again } => self.emit(by, Body::EffectResolved { id, again }),
            Command::AccountSkip { account } => self.go_without(by, &account),
        }
        Outcome::Done(done)
    }

    fn request(&mut self, by: &Actor, effect: EffectKind) {
        let id = self.state.next_id();
        if effect.watches() {
            // What is new later is nobody's doing, and no turn waits for it.
            let (asker, cause) = (self.asker.take(), self.cause.take());
            self.emit(by, Body::EffectRequested { id, effect, turn: None });
            (self.asker, self.cause) = (asker, cause);
            return;
        }
        let turn = self.awaits(by);
        self.emit(by, Body::EffectRequested { id, effect, turn });
    }

    /// The turn that waits for what is asked for now, whether that is new or on its way already.
    /// What an app asks for when the turn is over is its own.
    fn awaits(&self, by: &Actor) -> Option<u64> {
        let waits = |t: &u64| self.state.turns.get(t).is_some_and(|t| t.asked < MAX_AWAITED);
        self.asker.filter(|t| matches!(by, Actor::View { .. }) && !self.loose && waits(t))
    }

    /// The machine finished an effect it was given. Late or repeated reports are harmless.
    pub fn effect_done(&mut self, now: u64, id: u64, result: EffectResult) -> Result<(), Fatal> {
        self.tick(now);
        self.finish(id, result);
        self.commit()
    }

    /// This account isn't connected, but the person can be asked for it. What they want from it
    /// doesn't start until that changes, however long they take.
    pub fn missing(&mut self, account: Option<&'static str>) {
        self.missing = account;
    }

    /// Nothing waits for this account any longer. Who wanted something from it hears that.
    fn go_without(&mut self, by: &Actor, account: &str) {
        let waiting: Vec<u64> = self.state.wants(account).collect();
        let screen = self.screen;
        for id in waiting {
            // Hearing of one can end others.
            let Some(effect) = self.state.effects.get(&id).cloned() else { continue };
            let listener = self.state.listener(id).map(String::from);
            self.emit(by, Body::EffectResolved { id, again: false });
            let why = format!("asked to connect {account}, the answer was: not now. Go on without it, and only try again if the person wants to");
            let EffectKind::Web(w) = &effect.kind else { continue };
            if let Some(app) = listener {
                // What the app does now comes from its own request, and isn't something that they want.
                let cause = self.cause.replace(effect.cause);
                self.answer(&effect, |rt| rt.tell(&app, w, EffectResult::Failed(why), &effect));
                (self.cause, self.screen) = (cause, screen);
            } else if let Actor::Agent { turn } = effect.by {
                if self.state.turns.contains_key(&turn) {
                    self.emit(by, Body::TurnFeedback { turn, text: format!("{} failed: {why}", w.describe()) });
                }
            }
        }
    }

    /// The start of an answer has arrived, up to and including `text`.
    pub fn answering(&mut self, id: u64, text: &str) {
        let running = |e: &Effect| matches!((&e.kind, e.state), (EffectKind::Model { .. }, EffectState::Running { .. }));
        // With two at once, the words of the last question stay, instead of taking turns.
        let newer = self.saying().is_some() && self.saying.as_ref().is_some_and(|(of, _)| *of > id);
        if !newer && self.state.effects.get(&id).is_some_and(running) {
            self.saying = said_so_far(text).map(|s| (id, speakable(&s))).filter(|(_, s)| !s.is_empty());
        }
    }

    fn finish(&mut self, id: u64, result: EffectResult) {
        self.saying.take_if(|(of, _)| *of == id);
        let Some(effect) = self.state.effects.get(&id).cloned() else { return };
        if effect.attempts > 0 {
            self.led_by(effect.cause, |rt| rt.take_result(id, effect, result));
        }
    }

    fn take_result(&mut self, id: u64, effect: Effect, result: EffectResult) {
        let retry = match (&effect.kind, &result) {
            (EffectKind::Model { .. }, EffectResult::Failed(why)) => Some(clip(why)),
            (k, EffectResult::Unknown) if k.repeatable() && !k.watches() => Some("no answer".to_string()),
            _ => None,
        };
        // Whoever watches has no use for hearing that it takes longer.
        if let (true, EffectResult::Failed(_) | EffectResult::Unknown) = (effect.kind.watches(), &result) {
            let not_before = self.now + (2000 << effect.attempts.min(5));
            self.emit(&Actor::System, Body::EffectRetry { id, not_before, reason: "no answer".to_string() });
            return;
        }
        let mut result = result;
        if let Some(reason) = retry {
            if let EffectKind::Model { turn } = effect.kind {
                // Nobody knows whether it was paid for.
                self.emit(&Actor::System, Body::Spent { turn, millionths: STEP_GUESS });
            }
            if effect.attempts < MAX_ATTEMPTS {
                let not_before = self.now + (1000 << effect.attempts.min(5));
                self.emit(&Actor::System, Body::EffectRetry { id, not_before, reason });
                return;
            }
            if let EffectKind::Model { turn } = effect.kind {
                self.emit(&Actor::System, Body::EffectFinished { id, result: EffectResult::Failed(reason.clone()) });
                let error = Some(format!("The model couldn't be reached: {reason}"));
                self.emit(&Actor::System, Body::TurnEnded { turn, error });
                return;
            }
            result = EffectResult::Failed(reason);
        }
        let listener = self.state.listener(id).map(String::from);
        // It was told already.
        let known = effect.state == EffectState::Unknown && result == EffectResult::Unknown;
        match (effect.kind.clone(), result) {
            (EffectKind::Model { turn }, EffectResult::Ok(text)) => {
                // The reply's text lives on in the events it causes, so don't store it twice.
                self.emit(&Actor::System, Body::EffectFinished { id, result: EffectResult::Ok(String::new()) });
                self.emit(&Actor::System, Body::Spent { turn, millionths: crate::model::cost(&text) });
                self.take_step(turn, parse_reply(&text));
            }
            (EffectKind::Web(w), EffectResult::Answer { status, body, truncated }) => {
                let mut body: String = body.chars().filter(|c| printable(*c)).collect();
                // Only what the computer can't hold is left out, and then whoever asked hears so.
                let whole = body.len();
                let room = self.budget.saturating_sub(self.state.kept_bytes() + file_size(MAX_PATH, 0));
                let room = match (&listener, &w.save) {
                    (Some(_), _) => self.budget,
                    (_, Some(path)) => room + self.state.kept_file(path),
                    // What is only shown needs no room in storage.
                    _ => room.max(SHOWN),
                };
                body.truncate(body.floor_char_boundary(room));
                let truncated = truncated || body.len() < whole;
                let asked = matches!(effect.by, Actor::Agent { turn } if self.state.turns.contains_key(&turn));
                if let Some(app) = &listener {
                    // The answer lives on in what the app is given, so don't store it twice.
                    self.emit(&Actor::System, Body::EffectFinished { id, result: EffectResult::Ok(format!("answered {status}")) });
                    let result = EffectResult::Answer { status, body, truncated };
                    self.answer(&effect, |rt| rt.tell(app, &w, result, &effect));
                } else if let (Some(path), 200..=299) = (w.save.clone(), status) {
                    let cut = if truncated { ", only the start of it" } else { "" };
                    let note = format!("saved to {path} ({} bytes{cut})", body.len());
                    let write = Command::FileWrite { path, content: body };
                    let result = match self.check(&write) {
                        Ok(()) => {
                            self.answer(&effect, |rt| rt.perform(&effect.by, write));
                            EffectResult::Ok(note)
                        }
                        Err(why) => EffectResult::Failed(format!("it answered, but the file couldn't be saved: {why}")),
                    };
                    self.emit(&Actor::System, Body::EffectFinished { id, result });
                } else if asked && body.chars().nth(SHOWN).is_some() {
                    let path = format!("web/{} {id}", crate::state::cut(w.host(), 60));
                    self.emit(&Actor::System, Body::FileWritten { path: path.clone(), content: body, fetched: true });
                    self.emit(&Actor::System, Body::EffectFinished { id, result: EffectResult::Filed { status, path, truncated } });
                } else {
                    // If the turn is over, nobody reads it any more.
                    if !asked {
                        body.truncate(body.floor_char_boundary(SHOWN));
                    }
                    let result = EffectResult::Answer { status, body, truncated };
                    self.emit(&Actor::System, Body::EffectFinished { id, result });
                }
            }
            (kind, result) => {
                self.emit(&Actor::System, Body::EffectFinished { id, result: result.clone() });
                if let (EffectKind::Web(w), Some(app), false) = (kind, listener, known) {
                    self.answer(&effect, |rt| rt.tell(&app, &w, result, &effect));
                }
            }
        }
    }

    /// Act on the model's answer. The whole step is one batch, so a crash can
    /// never leave it half done.
    fn take_step(&mut self, turn: u64, reply: Result<crate::Reply, String>) {
        let by = Actor::Agent { turn };
        let mut done = false;
        self.screen = self.state.place(self.state.turns.get(&turn).map_or(0, |t| t.screen));
        match reply {
            Err(why) => self.emit(&by, Body::TurnFeedback { turn, text: why }),
            Ok(reply) => {
                let text = self.start_of(reply.say.trim().into(), "said", true);
                if !text.is_empty() {
                    self.emit(&by, Body::AgentSaid { turn, text });
                }
                done = true;
                for c in &reply.commands {
                    // Going round in circles is about what one command sets off.
                    self.runs = 0;
                    let name = c.get("do").and_then(Value::as_str).map(clip).unwrap_or_default();
                    let text = match self.run_raw(&by, c) {
                        Outcome::Done(what) => what,
                        Outcome::Rejected(why) => {
                            // It has to hear this, whatever it thought: it just told
                            // the user that this was done.
                            done = false;
                            format!("{name}: rejected, {why}")
                        }
                    };
                    self.emit(&by, Body::TurnFeedback { turn, text });
                }
                done &= reply.done || reply.commands.is_empty();
            }
        }
        // An agent may also have stopped itself. Otherwise `pump` asks for the next step.
        // While an app is still getting something, nobody knows whether it will work, so then the
        // agent gets to see what came of it.
        if done && self.state.turns.contains_key(&turn) && !self.state.unseen(turn) {
            self.emit(&by, Body::TurnEnded { turn, error: None });
        }
    }

    /// The network came up with an address, or went away.
    pub fn network(&mut self, now: u64, address: Option<String>) -> Result<(), Fatal> {
        if self.state.network != address {
            self.tick(now);
            self.emit(&Actor::System, Body::NetworkChanged { address });
            self.commit()?;
        }
        Ok(())
    }

    /// Someone looks at the machine from this screen, or no longer does. False if there are too many.
    pub fn screen(&mut self, now: u64, screen: u64, there: bool) -> Result<bool, Fatal> {
        let screens = &self.state.screens;
        if screens.contains_key(&screen) == there {
            return Ok(true);
        }
        if there && screens.len() >= MAX_SCREENS {
            return Ok(false);
        }
        self.tick(now);
        self.emit_on(Some(screen), &Actor::System, if there { Body::ScreenOpened } else { Body::ScreenClosed });
        self.commit()?;
        Ok(true)
    }

    /// Do whatever is due, and return the work the machine should now start.
    pub fn pump(&mut self, now: u64) -> Result<Vec<Start>, Fatal> {
        self.tick(now);
        let now = self.now;
        for path in core::mem::take(&mut self.erased) {
            if self.state.erasing.contains_key(&path) {
                self.emit(&Actor::System, Body::Erased { path });
            }
        }
        let due: Vec<u64> = self.state.timers.iter().filter(|(_, t)| t.due <= now).map(|(id, _)| *id).collect();
        for id in due {
            self.emit(&Actor::System, Body::TimerFired { id });
        }
        self.run_apps();
        self.screen = 0;
        let mut overdue = Vec::new();
        let mut ready = Vec::new();
        for (id, e) in &self.state.effects {
            if matches!(e.state, EffectState::Running { since } if now >= since + EFFECT_TIMEOUT_MS) && !e.kind.watches() {
                overdue.push(*id);
            }
        }
        for id in overdue {
            self.finish(id, EffectResult::Unknown);
        }
        // A turn with nothing left in progress is ready for its next step. The first ones go first.
        let first = self.state.turns.iter().take(TURNS_AT_ONCE);
        let idle: Vec<(u64, u64)> = first.filter(|(id, _)| !self.state.busy(**id)).map(|(id, t)| (*id, t.spent)).collect();
        for (turn, spent) in idle {
            if spent >= self.state.budget {
                let all = crate::state::dollars(self.state.budget);
                let error = Some(format!("Stopped: this used its budget of {all}. Ask to go on, and it gets as much again. /budget 5 gives every request 5 dollars."));
                self.emit(&Actor::System, Body::TurnEnded { turn, error });
            } else {
                self.request(&Actor::System, EffectKind::Model { turn });
            }
        }
        // Without a network, whatever needs one waits for it.
        let online = self.state.network.is_some();
        let held: Vec<u64> = self.missing.iter().flat_map(|a| self.state.wants(a)).collect();
        let running = |e: &&Effect| matches!(e.state, EffectState::Running { .. });
        let mut free = EFFECTS_AT_ONCE.saturating_sub(self.state.effects.values().filter(running).count());
        let mut news = Vec::new();
        for (id, e) in &self.state.effects {
            let due = matches!(e.state, EffectState::Waiting { not_before } if now >= not_before);
            if e.kind.watches() {
                if let (EffectState::Waiting { not_before }, true, true) = (e.state, due, online) {
                    news.push((not_before, *id));
                }
                continue;
            }
            // The agent never waits for what others get from the web.
            let place = free > 0 || matches!(e.kind, EffectKind::Model { .. } | EffectKind::Power { .. });
            if due && place && (online || !e.kind.needs_network()) && !held.contains(id) {
                ready.push(*id);
                free = free.saturating_sub(1);
            }
        }
        // Whoever has waited longest for a place to watch from gets it first.
        news.sort_unstable();
        let mut watching: Vec<(u64, u64)> = self.state.effects.iter().filter(|(_, e)| e.kind.watches()).filter_map(|(id, e)| match e.state {
            EffectState::Running { since } => Some((since, *id)),
            _ => None,
        }).collect();
        let places = WATCHES_AT_ONCE.saturating_sub(watching.len());
        let begin = news.len().min(places).min(free);
        ready.extend(news[..begin].iter().map(|(_, id)| *id));
        // Nothing may ever be new for some, so they make way for those that are left.
        watching.sort_unstable();
        if free == 0 {
            // Other requests would get these places, and nobody would watch.
            watching.clear();
        }
        let long = watching.iter().filter(|(since, _)| now >= since.saturating_add(WATCH_TURN_MS));
        for (_, id) in long.take(news.len().saturating_sub(places)) {
            self.emit(&Actor::System, Body::EffectRetry { id: *id, not_before: now + WATCH_TURN_MS, reason: "others wait too".into() });
        }
        for id in &ready {
            self.emit(&Actor::System, Body::EffectStarted { id: *id });
        }
        if self.urgent || self.now >= self.since + TICKS_WAIT_MS {
            self.commit()?;
        }
        // A snapshot must not be ahead of the events that led to it.
        if self.batch.is_empty() {
            self.keep()?;
        }
        if self.loaded.is_some() && now > self.looked + LOOKED_MS {
            self.loaded = None;
        }
        Ok(ready
            .into_iter()
            .filter_map(|id| {
                let kind = self.state.effects.get(&id)?.kind.clone();
                let request = match kind {
                    EffectKind::Model { turn } => model_request(&self.state, self.library, turn),
                    _ => Value::Null,
                };
                Some(Start { id, kind, request })
            })
            .collect())
    }
}

/// What an agent says, as we keep and show it.
fn speakable(said: &str) -> String {
    said.trim().chars().filter(|c| printable(*c)).take(MAX_PROMPT).collect()
}

fn clean(s: &str) -> bool {
    s.chars().all(printable)
}

fn check_name(name: &str) -> Result<(), String> {
    let ok = !name.trim().is_empty() && name.len() <= MAX_PATH && !name.chars().any(char::is_control);
    if ok { Ok(()) } else { Err("names must be 1 to 120 visible characters".into()) }
}

impl<D: BlockDevice> Past for Runtime<D> {
    fn present(&self) -> &State {
        &self.state
    }

    fn past(&mut self, when: Moment) -> Option<State> {
        self.looked = self.now;
        if match when {
            Moment::Event(n) => n >= self.state.events,
            Moment::Time(at) => at >= self.state.now,
        } {
            return Some(self.state.clone());
        }
        let mut s = past::load(&mut self.log, &mut self.loaded, when)?.state(when);
        // Some may not be in the log yet.
        for (n, ev) in (self.log.next_seq()..).zip(&self.batch) {
            if match when {
                Moment::Event(to) => n <= to,
                Moment::Time(to) => ev.at <= to,
            } {
                s.apply(ev);
            }
        }
        // Whoever looks, what is being erased is gone already. Seeing it now would
        // make a copy that nobody erases.
        let next = s.events + 1;
        Erasing::of(&self.state).state(&mut s, next);
        Some(s)
    }

    fn after(&mut self, n: u64) -> Option<u64> {
        if n >= self.state.events {
            return None;
        }
        // Starting one later finds the next stretch when this one ends here.
        let l = past::load(&mut self.log, &mut self.loaded, Moment::Event(n + 1))?;
        l.after(n)
    }

    fn oldest(&mut self) -> Option<(u64, u64)> {
        let key = (self.log.generation(), self.keeper.moved);
        if self.oldest.is_none_or(|(k, _)| k != key) {
            self.oldest = Some((key, past::oldest(&mut self.log)?));
        }
        self.oldest.map(|(_, o)| o)
    }

    fn find(&mut self, text: &str, before: Option<u64>, most: usize) -> (Vec<Hit>, Option<u64>) {
        past::find(&mut self.log, text, before.unwrap_or(u64::MAX), most)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use fos_log::{IoError, BLOCK};

    struct Mem(Vec<u8>);
    impl BlockDevice for Mem {
        fn blocks(&self) -> u64 {
            (self.0.len() / BLOCK) as u64
        }
        fn read(&mut self, b: u64, buf: &mut [u8]) -> Result<(), IoError> {
            let at = b as usize * BLOCK;
            buf.copy_from_slice(&self.0[at..at + buf.len()]);
            Ok(())
        }
        fn write(&mut self, b: u64, buf: &[u8]) -> Result<(), IoError> {
            let at = b as usize * BLOCK;
            self.0[at..at + buf.len()].copy_from_slice(buf);
            Ok(())
        }
        fn flush(&mut self) -> Result<(), IoError> {
            Ok(())
        }
    }

    /// A snapshot from before files knew which event made them has none, while the
    /// events before it say which it was. Such a file can be brought back too.
    #[test]
    fn undo_works_after_an_upgrade() {
        let disk = Runtime::format(Mem(vec![0; 1024 * BLOCK]), 1).unwrap();
        let mut rt = Runtime::open(disk, 1000, &[]).ok().unwrap().0;
        rt.network(1000, Some("10.0.0.7".into())).unwrap();
        rt.submit(1000, Actor::User, Command::FileWrite { path: "a".into(), content: "mine".into() }).unwrap();
        rt.state.files.get_mut("a").unwrap().event = 0;
        rt.submit(1000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
        let id = rt.pump(1000).unwrap()[0].id;
        let reply = r#"{"commands": [{"do": "file.write", "path": "a", "content": "the agent's"}], "done": true}"#;
        rt.effect_done(1000, id, EffectResult::Ok(reply.into())).unwrap();
        assert_eq!(&*rt.state.files["a"].content, "the agent's");
        let done = rt.submit(1000, Actor::User, Command::Undo { turn: None }).unwrap();
        assert!(matches!(done, Outcome::Done(_)), "{done:?}");
        assert_eq!(&*rt.state.files["a"].content, "mine");
    }
}
