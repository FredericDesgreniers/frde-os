use crate::{
    archive::{read_state, write_state, Erasing, Keeper},
    library::Extension,
    model::{MAX_TREE, model_request, parse_command, parse_reply, said_so_far},
    past::{self, Hit, Loaded, Past},
    state::{
        about, clip, cut, date, file_size, filed, forget_answer, gone, kept, map_size, part, printable, timer_size, view_size, whole_or_start, Changed, Effect, EffectState,
        Live, State, ANY, APP_ALLOWANCE, APP_REGAIN_MS, BACKGROUND_MS, ERROR_KEPT, STOPPED_KEPT,
    },
    quoted::Quoted,
    tools,
    types::*,
};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    rc::Rc,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use core::cell::{Cell, RefCell};
use fos_app::{Did, Fault, Host, Input, Program};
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
    /// Events that aren't durable yet, and how they are written.
    batch: Vec<(Event, Vec<u8>)>,
    /// The event that leads to what is happening now.
    cause: Option<u64>,
    /// Keeps time moving forward if the hardware clock went back.
    skew: u64,
    now: u64,
    /// Most bytes of user files and apps to keep.
    budget: usize,
    uses: u64,
    /// All that is known of each app from its code, by name.
    learned: BTreeMap<String, Learned>,
    /// Which kind of work of apps goes first: hearing, slow ticks, or fast ones.
    first: usize,
    /// How often in a row something had to wait because apps did so much.
    waited: u8,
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
    /// Memory of commands that apps gave and that wait for others, see `obey`.
    given: usize,
    /// Inputs that apps took during this step, so that they can't go round in circles.
    runs: u32,
    /// A script's commands are being carried out.
    scripting: bool,
    /// Files whose content the current command has seen, so any words of it may be from there.
    quoted: Quoted,
    /// Files that it names.
    named: Quoted,
    /// Work done during this step, counted as steps of code.
    steps: Cell<u64>,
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
    /// Whether we know since we started which version this is.
    heard_versions: bool,
}

/// How long the past stays in memory after someone looked at it.
const LOOKED_MS: u64 = 60_000;
/// How long ticks may wait to be written together. A power cut loses at most
/// this much of an app's own motion, and nothing that anyone did.
const TICKS_WAIT_MS: u64 = 250;
const MAX_RUNS: u32 = 32;
/// What is known of an app from its code. It's one entry, so that nothing of it outlives
/// what it's from.
struct Learned {
    /// The code and the start that it's for.
    code: String,
    born: u64,
    /// It compiled, or `None` to save memory or if that failed.
    program: Option<Rc<Program>>,
    /// Milliseconds between its ticks, if we know them.
    every: Option<u64>,
    /// Whether it has an `event`.
    hears: bool,
    /// Its actions, and what each does.
    actions: Vec<(String, String)>,
    /// The files that its code read, or asked for, as it started. `None` if any may matter.
    read: Option<BTreeSet<String>>,
    /// What it says of itself may quote these, as they were then.
    of: Quoted,
    /// One of them changed since. What it says of itself still counts for whoever can't wait.
    old: bool,
    /// When this was found out, and last of use, counted in `uses`.
    at: u64,
    used: u64,
}
impl Learned {
    fn has_read(&self, path: &str) -> bool {
        self.read.as_ref().is_none_or(|r| r.contains(path))
    }
}

/// What the model is told of apps.
#[derive(Default)]
struct Look {
    /// Those on a screen, as someone would see them.
    apps: BTreeMap<String, Value>,
    /// What each app can be asked to do.
    actions: Value,
    /// The files that all this may quote.
    saw: Vec<String>,
}

/// Bytes of the path to a variable of an app.
const MAX_PLACE: usize = 1000;
/// What the model is told of an app that there was no time to look at.
const UNKNOWN: &str = "not known yet, because apps are doing so much";
/// Memory for apps that were read already.
const MAX_PROGRAMS: usize = 48 << 20;
/// What a command costs by itself, and what looking at the past does.
const COMMAND: u64 = 5000;
const LOOKING_BACK: u64 = 10_000_000;
/// Bytes that one step may write before the rest has to wait for the next. It's all in
/// memory until it's durable, some of it twice.
const MAX_BATCH: usize = 32 << 20;
const TOO_MUCH: &str = "that's too much at once: do the rest in the next step";
pub(crate) const FULL: &str = "storage is full";
/// Why something was refused, in words that are never from a file.
const LIMITS: [&str; 2] = [TOO_MUCH, FULL];
/// Memory for commands that apps gave and that wait for others.
const MAX_GIVEN: usize = 48 << 20;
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
            log: opened.log, state, batch: Vec::new(), scripting: false, quoted: Default::default(), named: Default::default(), steps: Cell::new(0), cause: None, skew, now, budget, learned: BTreeMap::new(), first: 0, waited: 0, ticking: BTreeMap::new(), uses: 0, asker: None, shared: false, loose: false, given: 0, screen: 0, news: None, beat: 0, runs: 0,
            urgent: false, since: 0, keeper, erased: Vec::new(), loaded: None, looked: 0, oldest: None, saying: None, library, missing: None, heard_versions: false,
        };
        rt.tick(now);
        let new = rt.state.events == 0;
        rt.emit(&Actor::System, Body::Booted);
        if new {
            rt.emit(&Actor::System, Body::Tour { on: true });
        }
        rt.look_for_newer();
        match rt.commit() {
            Ok(()) => Ok((rt, report)),
            Err(e) => Err((e, Some(rt.into_device()))),
        }
    }

    /// This build may be newer than the one that an app was installed from. The app stays as it is
    /// until someone wants the new one, so this only makes it known, once for each version. Whoever
    /// undoes an update didn't want that one, so it isn't offered again either.
    fn look_for_newer(&mut self) {
        for app in self.library {
            let Some(v) = self.state.views.get(app.name).filter(|v| app.made(v)) else { continue };
            let (version, newer) = (app.version(), v.code != app.code);
            // Also when it's the same code, because one that is changed here later isn't older because of that.
            if v.offered != version {
                self.emit(&Actor::System, Body::AppOffered { name: app.name.into(), version, newer });
            }
        }
        // This build can't give it.
        let gone: Vec<_> = self.state.views.iter().filter(|(n, v)| v.newer && !self.library.iter().any(|a| a.name == **n)).map(|(n, _)| n.clone()).collect();
        for name in gone {
            self.emit(&Actor::System, Body::AppOffered { name, version: 0, newer: false });
        }
    }

    /// People don't type capitals where they need to.
    fn offered(&self, name: &str) -> Option<&'static Extension> {
        self.library.iter().find(|a| a.name.to_lowercase() == name.to_lowercase())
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

    /// How much work the last call was, in steps of code.
    pub fn worked(&self) -> u64 {
        self.steps.get()
    }

    fn tick(&mut self, now: u64) {
        self.now = (now + self.skew).max(self.state.now);
        self.runs = 0;
        self.steps.set(0);
        self.quoted.clear();
        self.named.clear();
        self.screen = 0;
    }

    /// Record an event and fold it in. Nothing outside may see the result until `commit`.
    fn emit(&mut self, by: &Actor, body: Body) {
        let cause = self.cause.filter(|c| *c <= self.state.events);
        let asker = self.asker.filter(|_| matches!(by, Actor::View { .. }) && !self.shared);
        let ev = Event { at: self.now, by: by.clone(), cause, asker, screen: self.screen, body };
        // These go too, and afterwards nobody can tell which they were.
        let gone = if let Body::EraseStarted { path } = &ev.body { self.state.made_from(path) } else { vec![] };
        self.state.apply(&ev);
        if let Body::ViewSaved { name, .. } | Body::AppChanged { name, .. } | Body::AppRestarted { name, .. } | Body::ViewDeleted { name } = &ev.body {
            self.learned.remove(name);
        }
        // An app may read a file before anything else, so all that is known of it may be from
        // there. One command can change thousands of files, so this only looks up a path.
        if let Body::FileWritten { path, .. } | Body::FileEdited { path, .. } | Body::FileDeleted { path } = &ev.body {
            self.learned.values_mut().filter(|l| !l.old).for_each(|l| l.old = l.has_read(path));
        }
        // It may be words of a file. These don't stay for anybody.
        if let Body::EraseStarted { path } = &ev.body {
            self.learned.retain(|_, l| !l.old && !gone.iter().chain([path]).any(|p| l.has_read(p)));
        }
        if let Body::ViewDeleted { name } = &ev.body {
            self.learned.remove(name);
        }
        if self.batch.is_empty() {
            self.since = self.now;
        }
        self.urgent |= !matches!(ev.body, Body::AppRan { input: Input::Tick, .. });
        // Nothing that is written may be missing, so `commit` refuses an empty one.
        let raw = fos_json::to_vec(&ev);
        if let Some(news) = &mut self.news {
            news.push(ev.clone());
        }
        self.batch.push((ev, raw));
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
        let shows = self.state.screens.iter().find(|(_, s)| s.shows(name)).map(|(n, _)| *n);
        self.state.place(shows.unwrap_or(self.state.last_screen))
    }

    /// Make this step's events durable, all or nothing.
    fn commit(&mut self) -> Result<(), Fatal> {
        self.make_room();
        if self.batch.is_empty() {
            return Ok(());
        }
        self.urgent = false;
        let raw: Vec<Vec<u8>> = self.batch.drain(..).map(|(_, raw)| raw).collect();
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
            self.quoted.list(&f.of);
            let (place, shown) = part(&f.content, which);
            return Ok(format!("{path} at {when} contained{place}:\n{shown}"));
        }
        if let Some(name) = view {
            s.views.get(&name).ok_or(format!("there was no view called {name} at {when}"))?;
            let (place, shown) = part(&crate::apps::describe(&s, &name, &self.host_at(&s, s.now), usize::MAX).to_string(), which);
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
                    self.emit(by, Body::FileWritten { path: path.clone(), content: f.content.to_string(), fetched: true, of: f.of.clone() })
                }
                Some(f) => self.write_file(by, path.clone(), &f.content),
                None => self.emit(by, Body::FileDeleted { path: path.clone() }),
            }
        }
        for name in &views {
            match then.views.get(name) {
                Some(v) => {
                    let (tree, code, vars, source) = (v.tree.clone(), v.code.clone(), v.vars.clone(), v.source.clone());
                    self.emit(by, Body::ViewSaved { name: name.clone(), tree, code, vars, data: Value::Null, source })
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
                if !then.screens.contains_key(&was) {
                    continue;
                }
                let (layout, now) = (then.layout_on(was), self.state.layout_on(n));
                if (layout.is_split() || now.is_split()) && (&layout, open.as_deref()) != (&now, self.state.open_on(n)) {
                    self.emit_on(Some(n), by, Body::LaidOut { layout, open });
                } else if self.state.open_on(n) != open.as_deref() {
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
        // One that was made from another keeps nothing of its past when that is erased, so it can't be told as a change to that.
        let own = self.state.files.get(&path).is_none_or(|f| f.of.is_empty());
        let body = if own && text.len() + 100 < content.len() {
            Body::FileEdited { path, start, end, text: text.into() }
        } else {
            Body::FileWritten { path, content: content.into(), fetched: false, of: vec![] }
        };
        self.emit(by, body);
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

    /// Whether this call has done or written as much as it may.
    fn full(&self) -> bool {
        let written: usize = self.batch.iter().map(|(_, raw)| raw.len()).sum();
        let long = written > MAX_BATCH;
        long || self.steps.get() >= MAX_WORK
    }

    fn run_raw(&mut self, actor: &Actor, command: &Value) -> Outcome {
        // Then not even looking at how large it is.
        if self.full() {
            return self.reject(actor, &fos_app::start(command, 400), TOO_MUCH.into());
        }
        // Each kind goes over what it's given in its own way, so all pay for that here.
        self.steps.set(self.steps.get() + fos_app::length(command, usize::MAX).unwrap_or(0) as u64 / 4);
        match parse_command(command) {
            Ok(c) => self.run(actor, c),
            Err(reason) => {
                let reason = format!("invalid command: {reason}");
                // Keep the evidence, but don't let junk fill the log.
                self.reject(actor, &fos_app::start(command, 400), reason)
            }
        }
    }

    fn run(&mut self, actor: &Actor, command: Command) -> Outcome {
        // A name that isn't a file's may be words from one, so it counts only once it's checked.
        command.files().into_iter().filter(|p| self.state.files.contains_key(*p)).for_each(|p| self.named.file(&self.state, p));
        if self.full() {
            return self.reject(actor, &command.describe(), TOO_MUCH.into());
        }
        // Code counts its own.
        let work = match &command {
            Command::HistoryRead { .. } | Command::HistoryFind { .. } | Command::Rewind { .. } | Command::Undo { .. } => LOOKING_BACK,
            Command::FileFind { .. } => COMMAND + self.state.stored_bytes() as u64,
            Command::TimerFind { .. } => COMMAND + self.state.timer_bytes as u64,
            _ => COMMAND,
        };
        self.steps.set(self.steps.get() + work);
        if let Err(mut reason) = self.check(&command) {
            let coded = matches!(command, Command::Run { .. } | Command::AppTry { .. } | Command::ViewSave { tree: None, .. });
            let what = command.describe();
            if let (Actor::Agent { turn }, Command::ViewSave { name, code: Some(content), .. }) = (actor, command) {
                // So that it can fix one line, and doesn't have to send all of it again.
                // A file that is there may be something else, and nobody asked to replace it.
                // Only an earlier draft of this request can go.
                let its = |p: &String| self.state.did(*turn).is_some_and(|d| d.changed.iter().any(|c| !c.view && c.name == *p && self.state.as_left(c)));
                let mut names = [format!("apps/{name}.js"), format!("apps/{name} (draft).js")].into_iter().enumerate().chain((2..100).map(|n| (n, format!("apps/{name} (draft {n}).js"))));
                let free = names.find(|(n, p)| !self.state.files.contains_key(p) || *n > 0 && its(p));
                let draft = free.map(|(_, path)| (path.clone(), Command::FileWrite { path, content }));
                if let Some((path, draft)) = draft.filter(|(_, d)| self.check(d).is_ok()) {
                    self.named.file(&self.state, &path);
                    self.perform(actor, draft);
                    reason += &format!(". The code is in {path}: fix it there with file.edit, then use view.save with that \"file\"");
                }
            }
            return if coded { self.failed(actor, &what, reason) } else { self.reject(actor, &what, reason) };
        }
        command.files().into_iter().for_each(|p| self.named.file(&self.state, p));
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

    fn host(&self) -> tools::Noting<'_> {
        self.host_at(&self.state, self.now)
    }

    fn host_at<'a>(&'a self, state: &'a State, now: u64) -> tools::Noting<'a> {
        tools::Noting { live: Live(state, now), quoted: &self.quoted, named: &self.named, steps: &self.steps }
    }

    /// An app's or a script's code, from the command itself or from a file, with what it imports.
    /// `folder` is where code from the command would be, with a `/` at the end.
    fn code(&self, folder: &str, code: &Option<String>, file: &Option<String>) -> Result<String, String> {
        let host = self.host();
        match (code, file) {
            (Some(code), None) => fos_app::bundle(folder, code, &host),
            (None, Some(path)) => {
                let content = Host::read(&host, path).ok_or_else(|| format!("{} doesn't exist", clip(path)))?;
                fos_app::bundle(path, &content, &host)
            }
            _ => Err("give either code or a file with it".into()),
        }
    }

    fn edited(&self, path: &str, old: &str, new: &str, all: bool) -> Result<(String, String), String> {
        tools::edit(self.state.files.get(path).map(|f| &*f.content), old, new, all, self.budget)
    }

    /// Say why code failed to whoever ran it. The log gets the first line.
    fn failed(&mut self, by: &Actor, what: &str, why: String) -> Outcome {
        self.reject(by, what, why.lines().next().unwrap_or("").into());
        Outcome::Rejected(why)
    }

    /// Run a script, and then the commands it gave, as if whoever ran it had given them.
    fn script(&mut self, by: &Actor, what: &str, code: &str) -> Outcome {
        let (mut text, commands) = match tools::script(&self.host(), code) {
            Ok(ran) => ran,
            Err(e) => return self.failed(by, what, e),
        };
        let mut rejected = 0;
        if !commands.is_empty() {
            text += &format!("\nIts {} commands:", commands.len());
        }
        self.scripting = true;
        for c in &commands {
            // One that stopped its own request gives no more commands: nobody knows any more what that saw.
            if matches!(by, Actor::Agent { turn } if !self.state.turns.contains_key(turn)) {
                break;
            }
            // Scripts read files by themselves, so a line is enough.
            let brief = tools::brief(c, &self.host());
            text += &match self.run_raw(by, c) {
                Outcome::Done(what) => format!("\n- {}", clip(&what)),
                Outcome::Rejected(why) => {
                    rejected += 1;
                    // It may name a file where no name should be, or say why with words from one.
                    // Only the code of the script shows which, and that isn't kept.
                    self.named.any();
                    format!("\n- {}: rejected, {}", clip(&brief), cut(&why, 300))
                }
            };
        }
        self.scripting = false;
        if rejected > 0 {
            return Outcome::Rejected(format!("{text}\n{rejected} of them were rejected. The others are done."));
        }
        Outcome::Done(text)
    }

    /// Refuse something. Whoever asked hears why. The log does too, but nobody can
    /// erase that, so it only gets words that can't be from a file. An agent has
    /// seen files, so any words of it may be. Its result has all of this anyway.
    fn reject(&mut self, actor: &Actor, what: &str, reason: String) -> Outcome {
        let quotes = matches!(actor, Actor::Agent { .. }) || !self.quoted.is_empty();
        let command = if quotes { "a command".into() } else { clip(what) };
        let known = if quotes && !LIMITS.contains(&&*reason) { "that couldn't be done".into() } else { kept(&reason, ERROR_KEPT) };
        self.emit(actor, Body::CommandRejected { command: Value::String(command), reason: known });
        Outcome::Rejected(reason)
    }

    // Apps.

    /// The compiled code of an app.
    fn program(&mut self, name: &str) -> Result<Rc<Program>, String> {
        let v = self.state.views.get(name).ok_or("that app is gone")?;
        self.uses += 1;
        if let Some(known) = self.learned.get_mut(name).filter(|l| !l.old && l.born == v.born && l.code == v.code) {
            known.used = self.uses;
            if let Some(p) = &known.program {
                return Ok(p.clone());
            }
        }
        let host = tools::Reading { host: self.host(), read: RefCell::new(Some(BTreeSet::new())) };
        let made = Program::new(&v.code, v.born, &host).map(Rc::new);
        let read = host.read.into_inner();
        let of = Quoted::default();
        match &read {
            Some(read) => read.iter().for_each(|p| of.file(&self.state, p)),
            None => of.any(),
        }
        let (hears, actions) = made.as_ref().map_or((false, vec![]), |p| (p.hears, p.actions.clone()));
        let program = made.as_ref().ok().cloned();
        let learned = Learned { code: v.code.clone(), born: v.born, program, every: None, hears, actions, read, of, old: false, at: self.uses, used: self.uses };
        self.learned.insert(name.into(), learned);
        let p = made?;
        // Better to read some again than to have no memory left. It's rare: this is
        // enough for dozens of everyday apps. The one in use stays, whatever it takes.
        loop {
            let room: usize = self.learned.values().filter_map(|l| l.program.as_ref()).map(|p| p.room()).sum();
            let others = self.learned.iter_mut().filter(|(n, l)| l.program.is_some() && *n != name);
            let Some((_, oldest)) = others.min_by_key(|(_, l)| l.used).filter(|_| room > MAX_PROGRAMS) else { break };
            oldest.program = None;
        }
        Ok(p)
    }

    /// The maps that a view shows now.
    fn maps_on(&mut self, name: &str) -> Result<Vec<Map>, String> {
        let shown;
        let tree = if self.state.views[name].is_app() {
            let program = self.program(name)?;
            shown = program.view(&self.state.views[name].vars, &self.host())?;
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
    fn obey(&mut self, name: &str, did: Did) {
        let actor = Actor::View { name: name.into() };
        // Each may have another app give commands, which all wait in memory for the last.
        self.given += did.given;
        if self.given > MAX_GIVEN {
            self.reject(&actor, "commands", TOO_MUCH.into());
        } else {
            did.commands.iter().for_each(|c| _ = self.run_raw(&actor, c));
        }
        self.given -= did.given;
    }

    /// What an app is for, or `None` if finding out is too much for now, because it
    /// takes running its code.
    fn learned(&mut self, name: &str) -> Option<&Learned> {
        if self.learned.get(name).is_none_or(|l| l.old) {
            if self.busy() {
                return None;
            }
            // This notes it, also when it fails.
            let _ = self.program(name);
        }
        self.learned.get(name)
    }

    /// These apps as the model sees them, and what each app can be asked to do. `None` if that
    /// is too much for now. If it can't wait any longer, it's as much as there is time for.
    fn look<'a>(&mut self, open: impl Iterator<Item = &'a String>, now: bool) -> Option<Look> {
        self.quoted.clear();
        let mut apps = BTreeMap::new();
        for name in open {
            if !apps.contains_key(name) {
                let app = match self.busy() {
                    false => crate::apps::describe(&self.state, name, &self.host(), MAX_TREE),
                    true if now => UNKNOWN.into(),
                    true => return None,
                };
                apps.insert(name.clone(), app);
            }
        }
        let actions = self.actions(now)?;
        // And what was asked of others, if nobody knows how that went.
        let in_doubt = self.state.effects.values().filter(|e| e.state == EffectState::Unknown);
        in_doubt.for_each(|e| self.quoted.list(&e.of));
        let saw = self.quotes(false);
        self.quoted.clear();
        Some(Look { apps, actions, saw })
    }

    /// What each app can be asked to do, or `None` if finding out is too much for now.
    /// If this can't wait any longer, it's as much as there is time for.
    fn actions(&mut self, now: bool) -> Option<Value> {
        let apps = self.state.views.iter().filter(|(_, v)| v.error.is_none() && v.code.contains("actions"));
        let mut names: Vec<(u64, String)> = apps.map(|(n, _)| (self.learned.get(n).map_or(0, |l| l.at), n.clone())).collect();
        // First those of which nothing is known, so that this ends however often files change.
        names.sort();
        let mut out = fos_json::Map::new();
        for (_, name) in names {
            // If there's no time to look again, something old is better than to wait.
            self.learned(&name);
            let known = self.learned.get(&name);
            let Some(known) = known else {
                if now {
                    out.insert(name, UNKNOWN.into());
                    continue;
                }
                return None;
            };
            if !known.actions.is_empty() {
                self.quoted.add(&known.of);
                let known = known.actions.iter().map(|(action, about)| (action.clone(), Value::from(about.as_str())));
                out.insert(name, Value::Object(known.collect()));
            }
        }
        Some(Value::Object(out))
    }

    /// Milliseconds between the ticks of an app, or `u64::MAX` if it has none.
    fn every(&mut self, name: &str) -> u64 {
        if let Some(every) = self.learned.get(name).filter(|l| !l.old).and_then(|l| l.every) {
            return every;
        }
        let program = self.program(name).ok();
        let every = program.and_then(|p| p.every(&self.state.views[name].vars, &self.host())).unwrap_or(u64::MAX);
        if let Some(l) = self.learned.get_mut(name) {
            l.every = Some(every);
        }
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
    fn tell(&mut self, name: &str, w: &Web, result: EffectResult, effect: &Effect) {
        let turn = effect.turn;
        let mut event = fos_json::json!({"type": "web", "tag": w.tag, "status": 0, "body": ""});
        if effect.kind.watches() {
            event["watch"] = true.into();
        }
        // An answer that may repeat a file isn't written down. What the app made of it is.
        let logged = (!effect.of.is_empty()).then(|| Input::Event(event.clone()));
        let what = effect.what();
        let how;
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
        // What it does with the answer may repeat what the request was made from.
        self.quoted.clear();
        self.quoted.list(&effect.of);
        self.named.clear();
        let (out, answer) = self.give(&app, name, Input::Event(event), logged, None);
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
            self.result(&app, turn, String::new(), text, false);
        }
    }

    fn drive(&mut self, by: &Actor, name: &str, input: Input, heard: Option<u64>) -> Outcome {
        self.give(by, name, input, None, heard).0
    }

    /// Give an app one input. This is the only way an app ever runs. Also
    /// returns what it answered, if it did. `logged` is what to write down instead of the input.
    fn give(&mut self, by: &Actor, name: &str, input: Input, logged: Option<Input>, heard: Option<u64>) -> (Outcome, Option<Value>) {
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
        let ran = program.map_err(Fault::Broke).and_then(|p| p.run(&v.vars, &input, &self.host()));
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
                if let Some(l) = self.learned.get_mut(name) {
                    l.every = Some(did.every.unwrap_or(u64::MAX));
                }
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
                let input = logged.unwrap_or(input);
                self.emit(by, Body::AppRan { name: name.into(), input, changes, heard, gave, times: 1 });
                let mut did = did;
                let answer = did.answer.take();
                self.led_by(self.state.events, |rt| rt.obey(name, did));
                let done = match (asked, &answer) {
                    (Some(what), Some(answer)) => self.quote(what, answer),
                    _ => done,
                };
                (Outcome::Done(done), answer)
            }
            Err(Fault::Refused(why)) => (self.reject(by, &what, why), None),
            Err(Fault::Broke(error)) => {
                let input = logged.unwrap_or(input);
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
            // Every part of it takes far more room than its letters.
            if path.len() > MAX_PLACE {
                return Err(format!("{} is too long for a place in an app's variables", clip(&path)));
            }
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
        program.view(&new, &self.host()).map_err(|e| format!("the app doesn't work with that: {e}"))?;
        Ok(fos_app::diff(old, &new))
    }

    /// Whether apps have done as much as they may at once. The others come next time.
    fn busy(&self) -> bool {
        self.runs >= MAX_RUNS || self.steps.get() > MAX_WORK
    }

    /// Let apps hear what happened, and tick: slow ones always, fast ones on a screen.
    fn run_apps(&mut self) {
        for n in 0..3 {
            match (self.first + n) % 3 {
                0 => self.run_hearing(),
                1 => self.run_slow(),
                _ => self.run_open(),
            }
        }
        // Next time another kind goes first, or it might never be its turn.
        if self.busy() {
            self.first = (self.first + 1) % 3;
        }
    }

    fn run_hearing(&mut self) {
        let last = self.state.signals.back().map_or(0, |s| s.n);
        let behind = |v: &crate::View| v.is_app() && v.error.is_none() && v.heard < last;
        // Whoever has waited longest goes first. After them those that didn't hear anything
        // when they were looked at, though a file may have changed that.
        let order = |n: &String, v: &crate::View| match self.learned.get(n) {
            Some(l) if !l.hears => (true, l.at),
            _ => (false, v.heard),
        };
        let mut names: Vec<((bool, u64), String)> = self.state.views.iter().filter(|(_, v)| behind(v)).map(|(n, v)| (order(n, v), n.clone())).collect();
        names.sort();
        for (_, name) in names {
            let Some(known) = self.learned(&name) else { return };
            if !known.hears {
                continue;
            }
            let heard = self.state.views[&name].heard;
            let news: Vec<_> = self.state.signals.iter().filter(|s| s.n > heard && s.n <= last).cloned().collect();
            for s in news {
                // An earlier one may have stopped or deleted it.
                if self.state.views.get(&name).is_some_and(|v| v.is_app() && v.error.is_none() && v.heard < s.n) && !self.busy() {
                    self.screen = self.home_of(&name);
                    self.drive(&Actor::View { name: name.clone() }, &name, Input::Event(s.event), Some(s.n));
                }
            }
        }
    }

    fn run_slow(&mut self) {
        let runs = |v: &crate::View| v.is_app() && v.error.is_none();
        let mut slow: Vec<(u64, String)> = self.state.views.iter().filter(|(_, v)| runs(v) && self.now >= v.ticked + BACKGROUND_MS).map(|(n, v)| (v.ticked, n.clone())).collect();
        slow.sort();
        for (_, name) in slow {
            if self.busy() {
                return;
            }
            let every = self.every(&name);
            // An earlier one may have stopped or deleted it.
            let due = self.state.views.get(&name).is_some_and(|v| runs(v) && self.now >= v.ticked.saturating_add(every));
            if every >= BACKGROUND_MS && due {
                self.screen = self.home_of(&name);
                self.drive(&Actor::View { name: name.clone() }, &name, Input::Tick, None);
            }
        }
    }

    fn run_open(&mut self) {
        let runs = |v: &crate::View| v.is_app() && v.error.is_none();
        let open: BTreeSet<String> = self.state.screens.values().flat_map(|s| s.views()).collect();
        self.ticking.retain(|n, _| open.contains(n));
        for name in open {
            // One that ticked just now may have stopped or deleted it.
            if !self.state.views.get(&name).is_some_and(|v| runs(v)) {
                self.ticking.remove(&name);
                continue;
            }
            if self.busy() {
                return;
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
                let long = if text.len() > MAX_PROMPT { file_size(MAX_PATH, text.len(), &[]) } else { 0 };
                self.room(0, s.turn_size() + long)
            }
            Command::CancelTurn { turn } => need(s.turns.contains_key(turn), "that request isn't running"),
            Command::FileWrite { path, content } => {
                check_name(path)?;
                need(clean(content), "files can only hold text")?;
                self.room(s.kept_file(path), file_size(path.len(), content.len(), &[]))
            }
            Command::FileEdit { path, old, new, all } => {
                let (content, _) = self.edited(path, old, new, *all).map_err(|e| format!("{}: {e}", clip(path)))?;
                self.check(&Command::FileWrite { path: path.clone(), content })
            }
            Command::FileList { .. } => Ok(()),
            Command::ResultRead { text, .. } => need(text.as_ref().is_none_or(|t| !t.is_empty() && t.len() <= 200), "say what to look for"),
            Command::Plan { text } => need(text.len() <= MAX_PROMPT && clean(text), "that plan is too long"),
            Command::Run { code, file } => {
                need(!self.scripting, "a script can't start another")?;
                self.code("", code, file).map(|_| ())
            }
            Command::AppTry { name, code, file, .. } => {
                if let Some(name) = name {
                    need(s.views.get(name).is_some_and(|v| v.is_app()), &format!("there's no app called {}", clip(name)))?;
                }
                if name.is_some() && code.is_none() && file.is_none() { Ok(()) } else { self.code(&beside(name.as_deref().unwrap_or("")), code, file).map(|_| ()) }
            }
            Command::FileRead { path, .. } | Command::FileDelete { path } => {
                need(s.files.contains_key(path), &format!("{} doesn't exist", clip(path)))
            }
            Command::FileMove { path, to } => {
                need(s.files.contains_key(path), &format!("{} doesn't exist", clip(path)))?;
                check_name(to)?;
                need(!s.files.contains_key(to), &format!("{} already exists", clip(to)))?;
                let size = s.files.get(path).map_or(0, |f| file_size(to.len(), f.content.len(), &f.of));
                self.room(s.kept_file(path), size)
            }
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
            Command::ViewSave { name, tree, code, file } => {
                check_name(name)?;
                let old = s.kept_view(name);
                let tree = match tree {
                    Some(tree) if code.is_none() && file.is_none() => tree,
                    None if code.is_some() || file.is_some() => {
                        let code = &self.code(&beside(name), code, file)?;
                        self.room(old, view_size(code, 0))?;
                        let command = |c: &Value| parse_command(c).map(|_| ());
                        return fos_app::try_out(code, &Value::Null, &self.host(), &command)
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
                let app = self.offered(name).ok_or_else(|| {
                    let (last, others) = known.split_last().unwrap_or((&"nothing", &[]));
                    format!("only {}{}{last} can be installed", others.join(", "), if others.is_empty() { "" } else { " and " })
                })?;
                self.check(&Command::ViewSave { name: app.name.into(), tree: None, code: Some(app.code.into()), file: None })
            }
            Command::MapMove { name, center: (lat, lon), zoom, .. } => {
                need(s.views.contains_key(name), &format!("there's no view called {}", clip(name)))?;
                need((-90.0..=90.0).contains(lat) && (-180.0..=180.0).contains(lon), "the center of a map is its latitude, from -90 to 90, and its longitude, from -180 to 180")?;
                need(zoom.is_none_or(|z| (0.0..=20.0).contains(&z)), "the zoom of a map goes from 0 to 20")
            }
            Command::AppRestart { name, .. } => {
                need(s.views.get(name).is_some_and(|v| v.is_app()), &format!("there's no app called {}", clip(name)))
            }
            Command::ViewClose { screen: Some(n) } | Command::ViewOpen { screen: Some(n), .. } | Command::LayoutSet { screen: Some(n), .. } if !s.screens.contains_key(n) => {
                Err(format!("there's no screen {n}"))
            }
            Command::ViewClose { .. } | Command::Tour { .. } => Ok(()),
            Command::LayoutSet { layout, focus, .. } => {
                if let Some(name) = layout.views().find(|v| !s.views.contains_key(*v)) {
                    return Err(format!("there's no view called {}", clip(name)));
                }
                let there = focus.as_deref().is_none_or(|f| layout.has(Some(f).filter(|f| !f.is_empty())));
                need(there, "the focus has to be on something that is in the layout")
            }
            Command::ViewOpen { name, .. } | Command::ViewDelete { name } => {
                need(s.views.contains_key(name), &format!("there's no view called {}", clip(name)))
            }
            Command::ViewRead { name, save, .. } => {
                need(s.views.contains_key(name), &format!("there's no view called {}", clip(name)))?;
                let write = |path: &String| self.check(&Command::FileWrite { path: path.clone(), content: tools::source(s, name) });
                save.as_ref().map_or(Ok(()), write)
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
                self.room(0, s.effect_size(&EffectKind::Send { to: to.clone(), body: body.clone() }, &self.quotes(false)))
            }
            Command::Web(w) => {
                let token = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
                need(w.method.len() <= 20 && w.method.bytes().all(|b| b.is_ascii_uppercase()) && !w.method.is_empty(), "that isn't a request method")?;
                need(!w.url.trim().is_empty() && w.url.len() <= 4000 && !w.url.chars().any(char::is_control), "that isn't a web address")?;
                need(w.headers.len() <= 50, "too many headers")?;
                need(w.headers.iter().all(|(n, v)| token(n) && v.len() <= 8000 && !v.chars().any(char::is_control)), "those headers can't be sent")?;
                // What is on its way is kept too, until it's gone.
                self.room(0, s.effect_size(&EffectKind::Web(w.clone()), &self.quotes(false)))?;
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
            Command::Update => need(s.versions.is_some(), "this system can't update itself here: whoever runs the computer that it's on does that"),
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
        if fits || size <= was { Ok(()) } else { Err(FULL.into()) }
    }

    /// What an app answered, for a turn to read. A long answer goes to a file, so that it can read on.
    fn quote(&mut self, what: String, answer: &Value) -> String {
        let said = format!("{what}: {answer}");
        let Some(turn) = self.asker.filter(|t| self.state.turns.contains_key(t)) else { return said };
        if said.chars().nth(SHOWN).is_none() {
            return said;
        }
        let mut text = answer.as_str().map_or_else(|| answer.to_string(), String::from);
        text.retain(printable);
        // What may quote a file that was erased isn't told, so it isn't kept either.
        let Some((path, whole)) = self.keep_long("web/app ", &text, false, Some(turn)) else { return said };
        self.quoted.file(&self.state, &path);
        filed(&what, &path, &text, !whole)
    }

    /// What stays of a text in the conversation. All of a long one goes to a file. What a person
    /// asks stays there, and what an agent or an app says can make way for something else.
    fn start_of(&mut self, by: &Actor, mut text: String, what: &str) -> String {
        text.retain(printable);
        if text.len() <= MAX_PROMPT {
            return text;
        }
        let personal = matches!(by, Actor::User | Actor::Press { .. });
        let turn = if let Actor::Agent { turn } = by { Some(*turn) } else { self.asker };
        let (start, all) = (cut(&text, MAX_PROMPT / 2), text.chars().count());
        match self.keep_long(&format!("{what}/"), &text, personal, turn) {
            Some((path, whole)) => {
                let left = if whole { "" } else { ", as far as there was room" };
                format!("{start}\n(This is only the start. All {all} characters are in {path}{left}.)")
            }
            None => format!("{start}\n(This is only the start. The rest isn't kept, because it may repeat a file that was erased.)"),
        }
    }

    /// Keep a long text in a file of its own: where, and whether there was room for all of it.
    /// Unless a person wrote it, it can have words of all that this turn has seen, so it goes
    /// when one of those files is erased, and isn't kept if one was. This is the only way to
    /// keep what an agent or an app came up with, or one of these would be forgotten.
    fn keep_long(&mut self, name: &str, text: &str, personal: bool, turn: Option<u64>) -> Option<(String, bool)> {
        let mut of = vec![];
        if !personal {
            let its = turn.map(|t| self.state.turns.get(&t));
            let saw = match its {
                Some(Some(turn)) => turn.seen.clone(),
                // It's over, so nobody knows what it saw.
                Some(None) => Vec::from([ANY.into()]),
                None => vec![],
            };
            self.named.list(&saw);
            of.extend(self.quotes(true));
            let erased = its.flatten().is_some_and(|t| t.stale(&of)) || self.state.erasing.keys().any(|p| about(&of, p));
            if erased {
                return None;
            }
        }
        let room = self.budget.saturating_sub(self.state.kept_bytes() + file_size(MAX_PATH, 0, &of));
        let content = &text[..text.floor_char_boundary(room)];
        let path = format!("{name}{}", self.state.events);
        self.emit(&Actor::System, Body::FileWritten { path: path.clone(), content: content.into(), fetched: !personal, of });
        Some((path, content.len() == text.len()))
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
                let prompt = self.start_of(by, text, "asked");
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
            Command::FileFind { text, within, from } => return Outcome::Done(tools::find(&self.state, &self.quoted, &text, &within, from)),
            Command::FileList { within } => return Outcome::Done(tools::list_files(&self.state, &within)),
            Command::FileEdit { path, old, new, all } => match self.edited(&path, &old, &new, all) {
                Ok((content, how)) => {
                    done = format!("{done}: {how}");
                    self.write_file(by, path, &content);
                }
                Err(e) => return self.reject(by, &done, e),
            },
            Command::ResultRead { n, text, part } => {
                let turn = if let Actor::Agent { turn } = by { self.state.turns.get(turn) } else { None };
                let read = turn.ok_or("only an agent has results".to_string()).and_then(|t| tools::read_result(t, &self.quoted, n, text.as_deref(), part));
                return match read {
                    Ok(text) => Outcome::Done(text),
                    Err(e) => self.reject(by, &done, e),
                };
            }
            Command::Plan { text } => match by {
                Actor::Agent { turn } => self.emit(by, Body::TurnPlanned { turn: *turn, text }),
                _ => return self.reject(by, &done, "only an agent has a plan".into()),
            },
            Command::Run { code, file } => {
                return match self.code("", &code, &file) {
                    Ok(code) => self.script(by, &done, &code),
                    Err(e) => self.failed(by, &done, e),
                }
            }
            Command::AppTry { name, code, file, inputs } => {
                // Where `view.save` would look too.
                let folder = beside(name.as_deref().unwrap_or(""));
                let there = name.and_then(|n| self.state.views.get(&n));
                let saved = there.map_or(Value::Null, |v| v.vars["state"].clone());
                let code = match there {
                    Some(v) if code.is_none() && file.is_none() => Ok(v.code.clone()),
                    _ => self.code(&folder, &code, &file),
                };
                let tried = code.and_then(|code| tools::try_app(&self.host(), &code, &saved, &inputs));
                return match tried {
                    Ok(text) => Outcome::Done(text),
                    Err(e) => self.failed(by, &done, e),
                };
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
                self.emit(by, Body::FileWritten { path: to, content, fetched: false, of: vec![] });
                self.emit(by, Body::FileDeleted { path });
            }
            Command::TimerSet { secs, label } => {
                self.emit(by, Body::TimerSet { id, due: self.now + secs * 1000, label })
            }
            Command::TimerCancel { id } => self.emit(by, Body::TimerCancelled { id }),
            Command::ViewSave { name, tree, code, file } => {
                if let Some(tree) = tree {
                    self.emit(by, Body::ViewSaved { name, tree, code: String::new(), vars: Value::Null, data: Value::Null, source: None });
                    return Outcome::Done(done);
                }
                let code = match self.code(&beside(&name), &code, &file) {
                    Ok(code) => code,
                    Err(e) => return self.failed(by, &done, e),
                };
                // An app's `state` outlives changes to its code, unless they don't work together.
                let old = self.state.views.get(&name).map(|v| v.vars["state"].clone()).filter(|d| !d.is_null());
                let host = self.host();
                let old = old.filter(|d| fos_app::try_out(&code, d, &host, &|_| Ok(())).is_ok()).unwrap_or(Value::Null);
                let begun = Program::new(&code, self.now, &host).and_then(|p| p.begin(&old, &host));
                match begun {
                    Ok((vars, did)) => {
                        let was = self.state.kept_view(&name);
                        if let Err(why) = self.room(was, view_size(&code, fos_app::size(&vars))) {
                            return self.reject(by, &done, why);
                        }
                        let tree = fos_ui::Node::Column { children: Vec::new() };
                        self.emit(by, Body::ViewSaved { name: name.clone(), tree, code, vars, data: Value::Null, source: file });
                        self.obey(&name, did);
                    }
                    Err(e) => return Outcome::Rejected(e),
                }
            }
            Command::ViewRead { name, save: Some(path), .. } => {
                let content = tools::source(&self.state, &name);
                done = format!("Saved {name} to {path} ({} bytes)", content.len());
                self.write_file(by, path, &content);
            }
            Command::ViewRead { name, save: None, part: which } => {
                let (place, shown) = part(&crate::apps::describe(&self.state, &name, &self.host(), usize::MAX).to_string(), which);
                return Outcome::Done(format!("{name} is{place}:\n{shown}"));
            }
            Command::ViewClose { screen } => self.emit_on(screen, by, Body::ViewClosed),
            Command::AppKey { name, key } => return self.drive(by, &name, Input::Key(key), None),
            Command::AppPress { name, press } => return self.drive(by, &name, Input::Press(press), None),
            Command::AppRun { name, action, with } => return self.drive(by, &name, Input::Run { action, with }, None),
            Command::AppInstall { name } => {
                let Some(app) = self.offered(&name) else { return self.reject(by, &done, "that can't be installed".into()) };
                if let Outcome::Rejected(why) = self.perform(by, Command::ViewSave { name: app.name.into(), tree: None, code: Some(app.code.into()), file: None }) {
                    return Outcome::Rejected(why);
                }
                self.emit(by, Body::AppOffered { name: app.name.into(), version: app.version(), newer: false });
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
                let host = self.host();
                match Program::new(&v.code, self.now, &host).and_then(|p| p.begin(&old, &host)) {
                    Ok((vars, did)) => {
                        if let Err(why) = self.room(self.state.kept_view(&name), view_size(&v.code, fos_app::size(&vars))) {
                            return self.reject(by, &done, why);
                        }
                        self.emit(by, Body::AppRestarted { name: name.clone(), vars });
                        self.obey(&name, did);
                    }
                    Err(e) => return self.reject(by, &done, e),
                }
            }
            Command::ViewOpen { name, screen } => self.emit_on(screen, by, Body::ViewOpened { name }),
            Command::LayoutSet { layout, focus, screen } => {
                let open = self.state.open_on(screen.unwrap_or(self.screen));
                let open = match focus {
                    Some(name) => Some(name).filter(|n| !n.is_empty()),
                    None if layout.has(open) => open.map(String::from),
                    None => layout.views().next().map(String::from),
                };
                self.emit_on(screen, by, Body::LaidOut { layout, open })
            }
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
            Command::Update => {
                let from = self.state.versions.as_ref().map_or(String::new(), |v| v.now.name.clone());
                // One is enough, and asking twice does no harm.
                if !self.state.effects.values().any(|e| matches!(e.kind, EffectKind::Update { .. })) {
                    self.request(by, EffectKind::Update { from });
                }
            }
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
            let of = self.quotes(false);
            self.emit(by, Body::EffectRequested { id, effect, turn: None, of });
            (self.asker, self.cause) = (asker, cause);
            return;
        }
        let turn = self.awaits(by);
        // Where it goes may be from a file that was read, and what comes back says that too.
        let of = match effect {
            EffectKind::Web(_) | EffectKind::Send { .. } => self.quotes(false),
            EffectKind::Model { .. } | EffectKind::Power { .. } | EffectKind::Update { .. } => vec![],
        };
        self.emit(by, Body::EffectRequested { id, effect, turn, of });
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
        // Those who hear of it may quote something else than whoever says so.
        let (quoted, named) = (self.quoted.take(), self.named.take());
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
                    self.quoted.clear();
                    self.quoted.list(&effect.of);
                    self.result(by, turn, String::new(), format!("{} failed: {why}", effect.what()), true);
                }
            }
        }
        (self.quoted, self.named) = (quoted, named);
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

    fn take_result(&mut self, id: u64, effect: Effect, mut result: EffectResult) {
        // What a model answers is cleaned where it's used, because most of it is fine.
        let hidden = self.hidden(&effect) && !matches!((&effect.kind, &result), (EffectKind::Model { .. }, EffectResult::Ok(_)));
        if hidden {
            forget_answer(&mut result);
        }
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
                self.finished(id, EffectResult::Failed(reason.clone()));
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
                self.finished(id, EffectResult::Ok(String::new()));
                self.emit(&Actor::System, Body::Spent { turn, millionths: crate::model::cost(&text) });
                self.take_step(turn, parse_reply(&text));
            }
            (EffectKind::Web(w), EffectResult::Answer { status, body, truncated }) => {
                let mut body: String = body.chars().filter(|c| printable(*c)).collect();
                // Only what the computer can't hold is left out, and then whoever asked hears so.
                let whole = body.len();
                let room = self.budget.saturating_sub(self.state.kept_bytes() + file_size(MAX_PATH, 0, &effect.of));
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
                    self.finished(id, EffectResult::Ok(format!("answered {status}")));
                    let result = EffectResult::Answer { status, body, truncated };
                    self.answer(&effect, |rt| rt.tell(app, &w, result, &effect));
                } else if let (Some(path), 200..=299, false) = (w.save.clone(), status, hidden) {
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
                    self.finished(id, result);
                } else if !hidden && asked && body.chars().nth(SHOWN).is_some() {
                    // What it's called can't be forgotten, so it doesn't say where a request went that was made from a file.
                    let host = if effect.of.is_empty() { cut(w.host(), 60) } else { "answer".into() };
                    let path = format!("web/{host} {id}");
                    self.emit(&Actor::System, Body::FileWritten { path: path.clone(), content: body, fetched: true, of: effect.of.clone() });
                    self.finished(id, EffectResult::Filed { status, path, truncated });
                } else {
                    // If the turn is over, nobody reads it any more.
                    if !asked {
                        body.truncate(body.floor_char_boundary(SHOWN));
                    }
                    let result = EffectResult::Answer { status, body, truncated };
                    self.finished(id, result);
                }
            }
            (kind, result) => {
                self.finished(id, result.clone());
                if let (EffectKind::Web(w), Some(app), false) = (kind, listener, known) {
                    self.answer(&effect, |rt| rt.tell(&app, &w, result, &effect));
                }
            }
        }
    }

    /// Whether what comes of this may repeat a file that was erased while it was on its way.
    fn hidden(&self, e: &Effect) -> bool {
        match e.kind {
            EffectKind::Model { turn } => self.state.turns.get(&turn).is_none_or(|t| !t.forgot.is_empty()),
            _ => e.hidden,
        }
    }

    /// Record how something ended, and which files that may repeat.
    fn finished(&mut self, id: u64, result: EffectResult) {
        let Some(e) = self.state.effects.get(&id) else { return };
        let of = match e.kind {
            // A service may repeat what it was asked, and that had what the agent read.
            EffectKind::Model { .. } if matches!(result, EffectResult::Failed(_)) => vec![ANY.into()],
            _ => e.of.clone(),
        };
        self.emit(&Actor::System, Body::EffectFinished { id, result, of });
    }

    /// Tell a turn something that isn't about one of its commands.
    fn remark(&mut self, by: &Actor, turn: u64, text: String) {
        self.quoted.clear();
        self.named.clear();
        self.result(by, turn, String::new(), text, true);
    }

    /// The files that what is being done may quote.
    fn quotes(&self, named: bool) -> Vec<String> {
        let of = Quoted::default();
        of.add(&self.quoted);
        if named {
            of.add(&self.named);
        }
        of.noted()
    }

    /// Tell a turn what came of something, and which files that may quote. This is the only
    /// way to do so, or it would have no limit, or stay when such a file is erased. If it
    /// isn't `plain`, code may have said it.
    fn result(&mut self, by: &Actor, turn: u64, mut did: String, text: String, plain: bool) {
        if let Some(t) = self.state.turns.get(&turn).filter(|_| !plain) {
            self.named.list(&t.seen);
        }
        let of = self.quotes(true);
        self.quoted.clear();
        self.named.clear();
        let mut text = whole_or_start(text);
        // A file can be erased while the model still thinks about it, or by the script
        // that read it. Erasing only takes out what came before, so this can't have it.
        // Of a turn that was stopped, nobody knows any more what that was.
        if self.state.turns.get(&turn).map_or(!of.is_empty(), |t| t.stale(&of)) {
            gone(&mut did);
            gone(&mut text);
        }
        self.emit(by, Body::TurnFeedback { turn, text, did, of });
    }

    /// Act on the model's answer. The whole step is one batch, so a crash can
    /// never leave it half done.
    fn take_step(&mut self, turn: u64, reply: Result<crate::Reply, String>) {
        let by = Actor::Agent { turn };
        let mut done = false;
        self.screen = self.state.place(self.state.turns.get(&turn).map_or(0, |t| t.screen));
        match reply {
            Err(why) => self.remark(&by, turn, why),
            Ok(reply) => {
                let text = self.start_of(&by, reply.say.trim().into(), "said");
                if !text.is_empty() {
                    self.emit(&by, Body::AgentSaid { turn, text });
                }
                done = true;
                for c in &reply.commands {
                    // Going round in circles is about what one command sets off.
                    self.runs = 0;
                    let name = c.get("do").and_then(Value::as_str).map(clip).unwrap_or_default();
                    self.quoted.clear();
                    self.named.clear();
                    let did = tools::brief(c, &self.host());
                    let done_or_why = self.run_raw(&by, c);
                    let text = match done_or_why {
                        Outcome::Done(what) => what,
                        Outcome::Rejected(why) => {
                            // It has to hear this, whatever it thought: it just told
                            // the user that this was done.
                            done = false;
                            format!("{name}: rejected, {why}")
                        }
                    };
                    self.result(&by, turn, did, text, tools::is_plain(c));
                    // It stopped itself, so nobody hears of the rest, or knows what was erased.
                    if !self.state.turns.contains_key(&turn) {
                        return;
                    }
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

    /// The computer that runs this one said which versions of the system there are, or that it doesn't know of any.
    pub fn versions(&mut self, now: u64, versions: Option<Versions>) -> Result<(), Fatal> {
        self.heard_versions = true;
        let versions = versions.and_then(Versions::tidy);
        if self.state.versions != versions {
            self.tick(now);
            let heard = versions.as_ref().and_then(|v| v.since(self.state.versions.as_ref()));
            self.emit(&Actor::System, Body::VersionsChanged { versions, heard });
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
        // Apps could always have more to do. So if something has to wait for them, it goes
        // before them the next time. If the model still has to wait then, it's asked before
        // anything else the time after, with what is known by then. Then it's their turn again.
        let waited = core::mem::take(&mut self.waited);
        if waited == 0 {
            self.run_apps();
        }
        self.screen = 0;
        let mut overdue = Vec::new();
        let mut ready = Vec::new();
        for (id, e) in &self.state.effects {
            if matches!(e.state, EffectState::Running { since } if now >= since + EFFECT_TIMEOUT_MS) && !e.kind.watches() {
                overdue.push(*id);
            }
        }
        for id in overdue {
            // An app may do much with each.
            if self.busy() || waited == 2 {
                self.waited = (waited + 1) % 3;
                break;
            }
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
            let place = free > 0 || matches!(e.kind, EffectKind::Model { .. } | EffectKind::Power { .. } | EffectKind::Update { .. });
            // One from before a restart may be done already.
            let early = matches!(e.kind, EffectKind::Update { .. }) && !self.heard_versions;
            if due && place && !early && (online || !e.kind.needs_network()) && !held.contains(id) {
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
        // What the model has to see of apps takes running them, so it may have to wait. All
        // requests wait together, or each would wait for those before it.
        let mut asking = BTreeMap::new();
        for id in &ready {
            if let Some(EffectKind::Model { turn }) = self.state.effects.get(id).map(|e| &e.kind) {
                let here = self.state.place(self.state.turns.get(turn).map_or(0, |t| t.screen));
                let open = self.state.open_on(here).filter(|v| self.state.views.get(*v).is_some_and(|v| v.is_app()));
                asking.insert(*id, open.map(String::from));
            }
        }
        let seen = if asking.is_empty() { None } else { self.look(asking.values().flatten(), waited == 2) };
        if seen.is_none() && !asking.is_empty() {
            self.waited = (waited + 1) % 3;
            ready.retain(|id| !asking.contains_key(id));
        }
        let Look { apps, actions, saw } = seen.unwrap_or_default();
        for id in &ready {
            let saw = if asking.contains_key(id) { saw.clone() } else { vec![] };
            self.emit(&Actor::System, Body::EffectStarted { id: *id, saw });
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
                    EffectKind::Model { turn } => {
                        let app = asking.get(&id)?.as_ref().and_then(|name| apps.get(name));
                        model_request(&self.state, self.library, turn, app.cloned(), actions.clone())
                    }
                    _ => Value::Null,
                };
                Some(Start { id, kind, request })
            })
            .collect())
    }
}

/// The folder where code for an app goes that has no file.
fn beside(app: &str) -> String {
    let path = format!("apps/{app}");
    path[..=path.rfind('/').unwrap_or(0)].into()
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
        for (n, (ev, _)) in (self.log.next_seq()..).zip(&self.batch) {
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
