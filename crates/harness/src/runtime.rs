use crate::{
    model::{model_request, parse_command, parse_reply},
    state::{clip, Effect, EffectState, Live, State, APP_ALLOWANCE, APP_REGAIN_MS},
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
use fos_log::{AppendError, BlockDevice, Log, OpenError, Report};
use fos_ui::Theme;
use serde_json::Value;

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
    /// The apps on a screen, how often each ticks, and when it last did.
    ticking: BTreeMap<String, (u64, u64)>,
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
}

/// How long ticks may wait to be written together. A power cut loses at most
/// this much of an app's own motion, and nothing that anyone did.
const TICKS_WAIT_MS: u64 = 250;
const MAX_RUNS: u32 = 32;

impl<D: BlockDevice> Runtime<D> {
    /// Set up an empty system on a blank device.
    pub fn format(dev: D, salt: u64) -> Result<D, Fatal> {
        let snapshot = serde_json::to_vec(&State::default()).map_err(|_| Fatal::Disk)?;
        Log::format(dev, salt, &snapshot).map(Log::into_device).map_err(|_| Fatal::Disk)
    }

    /// Replay the log and record this boot.
    pub fn open(dev: D, now: u64) -> Result<(Self, OpenReport), (Fatal, Option<D>)> {
        let opened = Log::open(dev).map_err(|(e, d)| (Fatal::Open(e), Some(d)))?;
        let first = opened.log.next_seq() - opened.events.len() as u64;
        let unreadable = |seq| (Fatal::Unreadable { seq }, None);
        let mut state: State = serde_json::from_slice(&opened.snapshot).map_err(|_| unreadable(first))?;
        state.modernize();
        for (i, raw) in opened.events.iter().enumerate() {
            let ev: Event = serde_json::from_slice(raw).map_err(|_| unreadable(first + i as u64))?;
            state.apply(&ev);
        }
        state.modernize();
        let report = OpenReport { log: opened.report, replayed: opened.events.len() };
        let budget = (opened_area_bytes(&opened.log) / 8).min(2 << 20);
        let skew = state.now.saturating_sub(now);
        let mut rt = Runtime { log: opened.log, state, batch: Vec::new(), cause: None, skew, now, budget, programs: BTreeMap::new(), ticking: BTreeMap::new(), screen: 0, news: None, beat: 0, runs: 0, urgent: false, since: 0 };
        rt.tick(now);
        rt.emit(&Actor::System, Body::Booted);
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
        let ev = Event { at: self.now, by: by.clone(), cause, screen: self.screen, body };
        self.state.apply(&ev);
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
        if self.batch.is_empty() {
            return Ok(());
        }
        self.urgent = false;
        let raw: Vec<Vec<u8>> = self
            .batch
            .drain(..)
            .map(|e| serde_json::to_vec(&e))
            .collect::<Result<_, _>>()
            .map_err(|_| Fatal::Disk)?;
        match self.log.append(&raw) {
            Ok(_) => Ok(()),
            // The state already includes this batch, so a snapshot of it is the commit.
            Err(AppendError::Full) => {
                self.log.skip(raw.len() as u64);
                self.compact()
            }
            Err(AppendError::Failed) => Err(Fatal::Disk),
        }
    }

    fn compact(&mut self) -> Result<(), Fatal> {
        let snapshot = serde_json::to_vec(&self.state).map_err(|_| Fatal::Disk)?;
        self.log.compact(&snapshot).map_err(|_| Fatal::Disk)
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
                self.emit(actor, Body::CommandRejected { command, reason: reason.clone() });
                Outcome::Rejected(reason)
            }
        }
    }

    fn run(&mut self, actor: &Actor, command: Command) -> Outcome {
        if let Err(reason) = self.check(&command) {
            return self.reject(actor, &command.describe(), reason);
        }
        // The first event of a command leads to all others.
        self.led_by(self.state.events + 1, |rt| rt.perform(actor, command))
    }

    fn reject(&mut self, actor: &Actor, what: &str, reason: String) -> Outcome {
        let command = Value::String(clip(what));
        self.emit(actor, Body::CommandRejected { command, reason: reason.clone() });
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

    /// Commands that an app gave, in the same batch as the input that made it give them.
    fn obey(&mut self, name: &str, commands: Vec<Value>) {
        let actor = Actor::View { name: name.into() };
        for c in commands {
            self.run_raw(&actor, &c);
        }
    }

    /// Give an app one input. This is the only way an app ever runs.
    fn drive(&mut self, by: &Actor, name: &str, input: Input, heard: Option<u64>) -> Outcome {
        let what = format!("{name}: {}", input.describe());
        self.runs += 1;
        if self.runs > MAX_RUNS {
            return self.reject(by, &what, "apps are setting each other off in circles".into());
        }
        let alone = matches!(input, Input::Tick | Input::Event(_));
        let program = self.program(name);
        let v = &self.state.views[name];
        let ran = program.map_err(Fault::Broke).and_then(|p| p.run(&v.vars, &input, &Live(&self.state, self.now)));
        let ran = ran.and_then(|did: Did| {
            let wait = v.busy_until.max(self.now) + APP_REGAIN_MS * did.commands.len() as u64;
            if alone && !did.commands.is_empty() && wait > self.now + APP_REGAIN_MS * APP_ALLOWANCE {
                return Err(Fault::Broke("it gave too many commands by itself".into()));
            }
            let grown = did.vars.as_ref().map_or(0, |n| v.code.len() + n.to_string().len()).saturating_sub(v.size);
            if grown > 0 && self.state.stored_bytes() + grown > self.budget {
                return Err(Fault::Broke("storage is full".into()));
            }
            Ok(did)
        });
        match ran {
            Ok(did) => {
                if let Some((every, _)) = self.ticking.get_mut(name) {
                    *every = did.every.unwrap_or(u64::MAX);
                }
                let changes = did.vars.as_ref().map(|new| fos_app::diff(&v.vars, new)).unwrap_or_default();
                if input == Input::Tick && changes.is_empty() && did.commands.is_empty() {
                    // Nothing happened, but a clock may show another time.
                    self.beat += 1;
                    return Outcome::Done(what);
                }
                // Nobody reads what a tick or an event did.
                let done = match &did.vars {
                    _ if alone => what,
                    Some(new) => format!("{what}. {}", crate::apps::explain(&v.vars, new)),
                    None => format!("{what}. Nothing changed."),
                };
                let gave = if alone { did.commands.len() as u64 } else { 0 };
                self.emit(by, Body::AppRan { name: name.into(), input, changes, heard, gave });
                self.led_by(self.state.events, |rt| rt.obey(name, did.commands));
                Outcome::Done(done)
            }
            Err(Fault::Refused(why)) => self.reject(by, &what, why),
            Err(Fault::Broke(error)) => {
                self.emit(by, Body::AppFailed { name: name.into(), input, error: error.clone() });
                Outcome::Rejected(format!("{name} stopped: {error}"))
            }
        }
    }

    /// New values for an app's variables, if it works with them.
    fn changes(&mut self, name: &str, values: serde_json::Map<String, Value>) -> Result<Vec<fos_app::Change>, String> {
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
            fos_app::apply(&mut new, &[fos_app::Change { at, to, gone: false }]);
        }
        if new.to_string().len() > fos_app::MAX_DATA {
            return Err("that's too much for an app to keep".into());
        }
        program.view(&new, &Live(&self.state, self.now)).map_err(|e| format!("the app doesn't work with that: {e}"))?;
        Ok(fos_app::diff(old, &new))
    }

    /// Let apps hear what happened, and those on a screen tick.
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

        let runs = |n: &String| self.state.views.get(n).is_some_and(|v| v.is_app() && v.error.is_none());
        let open: BTreeSet<String> = self.state.screens.values().filter_map(|s| s.open.clone()).filter(runs).collect();
        self.ticking.retain(|n, _| open.contains(n));
        for name in open {
            if !self.ticking.contains_key(&name) {
                let every = self.program(&name).ok().and_then(|p| p.every(&self.state.views.get(&name)?.vars, &Live(&self.state, self.now)));
                self.ticking.insert(name.clone(), (every.unwrap_or(u64::MAX), self.now));
            }
            let Some((every, last)) = self.ticking.get_mut(&name) else { continue };
            // One that ticked just now may have stopped or deleted this one.
            let runs = self.state.views.get(&name).is_some_and(|v| v.is_app() && v.error.is_none());
            if runs && self.now >= last.saturating_add(*every) {
                // Don't try to catch up on ticks that were missed.
                *last = self.now;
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
                need(text.len() <= MAX_PROMPT, "that prompt is too long")?;
                need(s.turns.len() < 8, "too many requests are running already")
            }
            Command::CancelTurn { turn } => need(s.turns.contains_key(turn), "that request isn't running"),
            Command::FileWrite { path, content } => {
                check_name(path)?;
                need(content.len() <= MAX_FILE, "files can be at most 64 KiB")?;
                need(clean(content), "files can only hold text")?;
                let old = s.files.get(path).map(|f| f.content.len());
                need(old.is_some() || s.files.len() < MAX_FILES, "too many files")?;
                let after = s.stored_bytes() - old.unwrap_or(0) + content.len() + path.len();
                need(after <= self.budget, "storage is full")
            }
            Command::FileRead { path } | Command::FileDelete { path } => {
                need(s.files.contains_key(path), &format!("{} doesn't exist", clip(path)))
            }
            Command::FileMove { path, to } => {
                need(s.files.contains_key(path), &format!("{} doesn't exist", clip(path)))?;
                check_name(to)?;
                need(!s.files.contains_key(to), &format!("{} already exists", clip(to)))?;
                need(s.stored_bytes() - path.len() + to.len() <= self.budget, "storage is full")
            }
            Command::TimerSet { secs, label } => {
                need((1..=31_536_000).contains(secs), "timers run from 1 second to 1 year")?;
                need(label.len() <= 200 && clean(label), "that label can't be used")?;
                need(s.timers.len() < MAX_TIMERS, "too many timers")
            }
            Command::TimerCancel { id } => need(s.timers.contains_key(id), "that timer doesn't exist"),
            Command::ViewSave { name, tree, code } => {
                check_name(name)?;
                need(s.views.contains_key(name) || s.views.len() < MAX_VIEWS, "too many views")?;
                let tree = match (tree, code) {
                    (Some(tree), None) => tree,
                    (None, Some(code)) => {
                        let old = s.views.get(name).map_or(0, |v| v.size);
                        need(s.stored_bytes() - old + code.len() <= self.budget, "storage is full")?;
                        let command = |c: &Value| parse_command(c).map(|_| ());
                        return fos_app::try_out(code, &Value::Null, &Live(s, self.now), &command)
                            .map_err(|e| format!("the app was tried out and doesn't work yet: {e}"));
                    }
                    _ => return Err("a view needs either a tree or code".into()),
                };
                let size = serde_json::to_vec(tree).map_or(usize::MAX, |v| v.len());
                need(size <= MAX_FILE, "that view is too large")?;
                tree.validate(&mut |a| parse_command(a).map(|_| ())).map_err(|e| e.0)
            }
            Command::AppKey { name, .. } | Command::AppPress { name, .. } | Command::AppSet { name, .. } => {
                let app = s.views.get(name).filter(|v| v.is_app());
                let app = app.ok_or_else(|| format!("there's no app called {}", clip(name)))?;
                need(app.error.is_none(), "that app has stopped: fix its code, or restart it")
            }
            Command::AppRestart { name, .. } => {
                need(s.views.get(name).is_some_and(|v| v.is_app()), &format!("there's no app called {}", clip(name)))
            }
            Command::ViewClose { screen: Some(n) } | Command::ViewOpen { screen: Some(n), .. } if !s.screens.contains_key(n) => {
                Err(format!("there's no screen {n}"))
            }
            Command::ViewClose { .. } => Ok(()),
            Command::ViewOpen { name, .. } | Command::ViewDelete { name } | Command::ViewRead { name } => {
                need(s.views.contains_key(name), &format!("there's no view called {}", clip(name)))
            }
            Command::ThemeSet { name } => {
                need(Theme::NAMES.contains(&name.as_str()), "themes are dark and light")
            }
            Command::MessageSend { to, body } => {
                need(!to.trim().is_empty() && to.len() <= 200 && clean(to), "who is it to?")?;
                need(!to.contains('\n'), "who is it to?")?;
                need(!body.is_empty() && body.len() <= MAX_PROMPT && clean(body), "that message can't be sent")?;
                need(s.effects.len() < MAX_EFFECTS, "too much is in progress")
            }
            Command::Web(w) => {
                let token = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
                need(w.method.len() <= 20 && w.method.bytes().all(|b| b.is_ascii_uppercase()) && !w.method.is_empty(), "that isn't a request method")?;
                need(!w.url.trim().is_empty() && w.url.len() <= 4000 && !w.url.chars().any(char::is_control), "that isn't a web address")?;
                need(w.headers.len() <= 50, "too many headers")?;
                need(w.headers.iter().all(|(n, v)| token(n) && v.len() <= 8000 && !v.chars().any(char::is_control)), "those headers can't be sent")?;
                need(w.body.len() <= MAX_FILE, "that's too much to send at once")?;
                w.save.as_deref().map_or(Ok(()), check_name)?;
                need(s.effects.len() < MAX_EFFECTS, "too much is in progress")
            }
            Command::Power { .. } => {
                let already = s.effects.values().any(|e| matches!(e.kind, EffectKind::Power { .. }));
                need(!already, "already shutting down")
            }
            Command::Resolve { id, .. } => need(
                s.effects.get(id).is_some_and(|e| e.state == EffectState::Unknown),
                "there's nothing to settle",
            ),
        }
    }

    /// Carry out a command that has been checked.
    fn perform(&mut self, by: &Actor, command: Command) -> Outcome {
        let id = self.state.next_id();
        let mut done = command.describe();
        match command {
            Command::Prompt { text } => self.emit(by, Body::TurnStarted { id, prompt: text }),
            Command::CancelTurn { turn } => {
                let mine = |e: &Effect| e.by == Actor::Agent { turn } && matches!(e.state, EffectState::Waiting { .. });
                let waiting: Vec<u64> = self.state.effects.iter().filter(|(_, e)| mine(e)).map(|(id, _)| *id).collect();
                for id in waiting {
                    self.emit(by, Body::EffectResolved { id, again: false });
                }
                self.emit(by, Body::TurnEnded { turn, error: Some("Stopped.".into()) })
            }
            Command::FileWrite { path, content } => self.emit(by, Body::FileWritten { path, content }),
            Command::FileRead { path } => {
                let content = self.state.files.get(&path).map_or("", |f| f.content.as_str());
                return Outcome::Done(format!("{path} contains:\n{content}"));
            }
            Command::FileDelete { path } => self.emit(by, Body::FileDeleted { path }),
            Command::FileMove { path, to } => {
                // Both events are in one batch, so a crash can't lose or double the file.
                let content = self.state.files.get(&path).map(|f| f.content.clone()).unwrap_or_default();
                self.emit(by, Body::FileWritten { path: to, content });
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
                        let tree = fos_ui::Node::Column { children: Vec::new() };
                        self.emit(by, Body::ViewSaved { name: name.clone(), tree, code, vars, data: Value::Null });
                        self.obey(&name, did.commands);
                    }
                    Err(e) => return Outcome::Rejected(e),
                }
            }
            Command::ViewRead { name } => {
                let shown = crate::apps::describe(&self.state, &name, self.now, usize::MAX);
                return Outcome::Done(format!("{name} is:\n{shown}"));
            }
            Command::ViewClose { screen } => self.emit_on(screen, by, Body::ViewClosed),
            Command::AppKey { name, key } => return self.drive(by, &name, Input::Key(key), None),
            Command::AppPress { name, press } => return self.drive(by, &name, Input::Press(press), None),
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
                        self.emit(by, Body::AppRestarted { name: name.clone(), vars });
                        self.obey(&name, did.commands);
                    }
                    Err(e) => return self.reject(by, &done, e),
                }
            }
            Command::ViewOpen { name, screen } => self.emit_on(screen, by, Body::ViewOpened { name }),
            Command::ViewDelete { name } => self.emit(by, Body::ViewDeleted { name }),
            Command::ThemeSet { name } => self.emit(by, Body::ThemeChanged { name }),
            Command::MessageSend { to, body } => self.request(by, EffectKind::Send { to, body }),
            Command::Power { reboot } => self.request(by, EffectKind::Power { reboot }),
            Command::Web(w) => self.request(by, EffectKind::Web(w)),
            Command::Resolve { id, again } => self.emit(by, Body::EffectResolved { id, again }),
        }
        Outcome::Done(done)
    }

    fn request(&mut self, by: &Actor, effect: EffectKind) {
        let id = self.state.next_id();
        self.emit(by, Body::EffectRequested { id, effect });
    }

    /// The machine finished an effect it was given. Late or repeated reports are harmless.
    pub fn effect_done(&mut self, now: u64, id: u64, result: EffectResult) -> Result<(), Fatal> {
        self.tick(now);
        self.finish(id, result);
        self.commit()
    }

    fn finish(&mut self, id: u64, result: EffectResult) {
        let Some(effect) = self.state.effects.get(&id).cloned() else { return };
        if effect.attempts > 0 {
            self.led_by(effect.cause, |rt| rt.take_result(id, effect, result));
        }
    }

    fn take_result(&mut self, id: u64, effect: Effect, result: EffectResult) {
        let retry = match (&effect.kind, &result) {
            (EffectKind::Model { .. }, EffectResult::Failed(why)) => Some(clip(why)),
            (k, EffectResult::Unknown) if k.repeatable() => Some("no answer".to_string()),
            _ => None,
        };
        if let Some(reason) = retry {
            if effect.attempts < MAX_ATTEMPTS {
                let not_before = self.now + (1000 << effect.attempts.min(5));
                self.emit(&Actor::System, Body::EffectRetry { id, not_before, reason });
                return;
            }
            self.emit(&Actor::System, Body::EffectFinished { id, result: EffectResult::Failed(reason.clone()) });
            if let EffectKind::Model { turn } = effect.kind {
                let error = Some(format!("The model couldn't be reached: {reason}"));
                self.emit(&Actor::System, Body::TurnEnded { turn, error });
            }
            return;
        }
        match (effect.kind, result) {
            (EffectKind::Model { turn }, EffectResult::Ok(text)) => {
                // The reply's text lives on in the events it causes, so don't store it twice.
                self.emit(&Actor::System, Body::EffectFinished { id, result: EffectResult::Ok(String::new()) });
                self.take_step(turn, parse_reply(&text));
            }
            (EffectKind::Web(w), EffectResult::Answer { status, body, truncated }) => {
                let mut body: String = body.chars().filter(|c| printable(*c)).collect();
                let whole = body.len();
                body.truncate(body.floor_char_boundary(MAX_FILE));
                let truncated = truncated || body.len() < whole;
                if let (Some(path), 200..=299) = (w.save, status) {
                    let cut = if truncated { ", only the start of it" } else { "" };
                    let note = format!("saved to {path} ({} bytes{cut})", body.len());
                    let write = Command::FileWrite { path, content: body };
                    let result = match self.check(&write) {
                        Ok(()) => {
                            self.perform(&effect.by, write);
                            EffectResult::Ok(note)
                        }
                        Err(why) => EffectResult::Failed(format!("it answered, but the file couldn't be saved: {why}")),
                    };
                    self.emit(&Actor::System, Body::EffectFinished { id, result });
                } else {
                    let result = EffectResult::Answer { status, body, truncated };
                    self.emit(&Actor::System, Body::EffectFinished { id, result });
                }
            }
            (_, result) => self.emit(&Actor::System, Body::EffectFinished { id, result }),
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
                let said = reply.say.trim();
                if !said.is_empty() {
                    let text = said.chars().filter(|c| printable(*c)).take(MAX_PROMPT).collect();
                    self.emit(&by, Body::AgentSaid { turn, text });
                }
                done = true;
                for c in reply.commands.iter().take(32) {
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
        if done && self.state.turns.contains_key(&turn) {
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
        let due: Vec<u64> = self.state.timers.iter().filter(|(_, t)| t.due <= now).map(|(id, _)| *id).collect();
        for id in due {
            self.emit(&Actor::System, Body::TimerFired { id });
        }
        self.run_apps();
        self.screen = 0;
        let mut overdue = Vec::new();
        let mut ready = Vec::new();
        for (id, e) in &self.state.effects {
            if matches!(e.state, EffectState::Running { since } if now >= since + EFFECT_TIMEOUT_MS) {
                overdue.push(*id);
            }
        }
        for id in overdue {
            self.finish(id, EffectResult::Unknown);
        }
        // A turn with nothing left in progress is ready for its next step.
        let idle: Vec<(u64, u32)> =
            self.state.turns.iter().filter(|(id, _)| !self.state.busy(**id)).map(|(id, t)| (*id, t.steps)).collect();
        for (turn, steps) in idle {
            if steps >= MAX_STEPS {
                let error = Some("Stopped: this was taking too many steps.".to_string());
                self.emit(&Actor::System, Body::TurnEnded { turn, error });
            } else {
                self.request(&Actor::System, EffectKind::Model { turn });
            }
        }
        // Without a network, whatever needs one waits for it.
        let online = self.state.network.is_some();
        for (id, e) in &self.state.effects {
            let due = matches!(e.state, EffectState::Waiting { not_before } if now >= not_before);
            if due && (online || !e.kind.needs_network()) {
                ready.push(*id);
            }
        }
        for id in &ready {
            self.emit(&Actor::System, Body::EffectStarted { id: *id });
        }
        if self.urgent || self.now >= self.since + TICKS_WAIT_MS {
            self.commit()?;
        }
        if self.batch.is_empty() && self.log.used_percent() >= 60 && self.log.used_percent() > 2 * self.compacted_percent() {
            self.compact()?;
        }
        Ok(ready
            .into_iter()
            .filter_map(|id| {
                let kind = self.state.effects.get(&id)?.kind.clone();
                let request = match kind {
                    EffectKind::Model { turn } => model_request(&self.state, turn),
                    _ => Value::Null,
                };
                Some(Start { id, kind, request })
            })
            .collect())
    }

    /// Roughly how full the log would be right after compacting.
    fn compacted_percent(&self) -> u64 {
        (self.state.stored_bytes() * 100 / opened_area_bytes(&self.log)) as u64
    }
}

fn opened_area_bytes<D: BlockDevice>(log: &Log<D>) -> usize {
    log.capacity_bytes() as usize
}

fn printable(c: char) -> bool {
    !c.is_control() || c == '\n' || c == '\t'
}

fn clean(s: &str) -> bool {
    s.chars().all(printable)
}

fn check_name(name: &str) -> Result<(), String> {
    let ok = !name.trim().is_empty() && name.len() <= MAX_PATH && !name.chars().any(char::is_control);
    if ok { Ok(()) } else { Err("names must be 1 to 120 visible characters".into()) }
}
