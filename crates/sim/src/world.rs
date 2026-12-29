//! The whole machine and its surroundings: disk, clock, power, model and an
//! outbox for messages. Things fail at any point, and the rules are checked throughout.
use crate::{disk::SimDisk, model, Rng};
use fos_harness::*;
use std::collections::{BTreeMap, BTreeSet};

/// Small, so that history fills up. The smaller ones have to thin it out and drop some.
fn blocks(seed: u64) -> u64 {
    if seed.is_multiple_of(3) { 640 } else { 1024 }
}

struct Work {
    due: u64,
    start: Start,
}

#[derive(Default, Debug, Clone)]
pub struct Stats {
    /// Blocks that rotted, and those that couldn't because the other copy may be broken.
    pub rotted: u64,
    pub spared_rot: u64,
    pub crashes: u64,
    pub disk_failures: u64,
    pub delivered: u64,
    pub uncertain: u64,
    pub turns: u64,
    pub fetched: u64,
    pub outages: u64,
    /// How often a request was undone, and how many files of the user were there then.
    pub undone: u64,
    pub spared: u64,
    /// Answers too long to show at once, and those that made way for something else.
    pub filed: u64,
    pub evicted: u64,
    pub compactions: u64,
    /// How often a batch didn't fit while the other area still had to go to history.
    pub squeezed: u64,
    pub unwritten: u64,
    pub app_inputs: u64,
    /// How often an app heard an answer from the web.
    pub told: u64,
    pub looks_back: u64,
    pub rewinds: u64,
    /// How often the machine asked for a newer version of the system and got one.
    pub updated: u64,
    pub thinned: u64,
    pub erased: u64,
    /// How often text was added at the start of a file that was erased later.
    pub fronted: u64,
    /// How often an agent erased one.
    pub regretted: u64,
    /// How often it wrote it in the same batch, and that didn't fit in the live area.
    pub spilled: u64,
    /// How often an agent wrote such a file.
    pub confided: u64,
    /// How often an agent read something that was erased later.
    pub quoted: u64,
    /// How often code that it ran did.
    pub printed: u64,
    /// How often one tried to while it was being erased.
    pub peeked: u64,
    /// Which commands agents gave. They can do all that a user can, so they must try it.
    pub commands: BTreeSet<usize>,
}

/// How many commands there are. Raise it with every number that you add below.
pub const COMMANDS: usize = 44;
/// By name, so that a new command doesn't compile until it has a number here.
/// After that, the chaos tests fail until they use it.
fn number(c: &Command) -> usize {
    match c {
        Command::Prompt { .. } => 0,
        Command::CancelTurn { .. } => 1,
        Command::FileWrite { .. } => 2,
        Command::FileRead { .. } => 3,
        Command::FileDelete { .. } => 4,
        Command::FileMove { .. } => 5,
        Command::FileFind { .. } => 6,
        Command::FileErase { .. } => 7,
        Command::HistoryRead { .. } => 8,
        Command::HistoryFind { .. } => 9,
        Command::Rewind { .. } => 10,
        Command::Undo { .. } => 11,
        Command::TimerSet { .. } => 12,
        Command::TimerCancel { .. } => 13,
        Command::ViewSave { .. } => 14,
        Command::ViewRead { .. } => 15,
        Command::ViewOpen { .. } => 16,
        Command::ViewClose { .. } => 17,
        Command::ViewDelete { .. } => 18,
        Command::AppKey { .. } => 19,
        Command::AppPress { .. } => 20,
        Command::AppSet { .. } => 21,
        Command::AppRestart { .. } => 22,
        Command::ThemeSet { .. } => 23,
        Command::MessageSend { .. } => 24,
        Command::Web { .. } => 25,
        Command::Power { .. } => 26,
        Command::Resolve { .. } => 27,
        Command::FileEdit { .. } => 28,
        Command::FileList { .. } => 29,
        Command::ResultRead { .. } => 30,
        Command::Plan { .. } => 31,
        Command::Run { .. } => 32,
        Command::AppTry { .. } => 33,
        Command::AppRun { .. } => 34,
        Command::AppInstall { .. } => 35,
        Command::Tour { .. } => 36,
        Command::AccountSkip { .. } => 37,
        Command::MapMove { .. } => 38,
        Command::Notice { .. } => 39,
        Command::TimerFind { .. } => 40,
        Command::BudgetSet { .. } => 41,
        Command::Update => 42,
        Command::LayoutSet { .. } => 43,
    }
}

pub struct World {
    pub seed: u64,
    rng: Rng,
    now: u64,
    rt: Option<Runtime<SimDisk>>,
    /// State after the last call that returned success.
    acked: State,
    work: Vec<Work>,
    /// Messages and posts that really went out, by effect id.
    outbox: BTreeMap<u64, u64>,
    /// Extra deliveries that the user or an agent explicitly asked for.
    repeats: BTreeMap<u64, u64>,
    faults: bool,
    /// States that were certainly durable, by the number of their last event.
    seen: BTreeMap<u64, String>,
    /// Files that will be erased, each with a word that only it has.
    hidden: Vec<(String, String)>,
    /// The words of those that were.
    secrets: Vec<String>,
    /// Files that the user wrote, and in which event.
    mine: BTreeMap<String, u64>,
    /// Requests that brought something back themselves, maybe to what the user wrote.
    went_back: BTreeSet<u64>,
    /// The computer that runs the machine: which version it put there, and which update it was asked to do.
    version: u64,
    wanted: bool,
    /// What it says about that. It outlives the machine.
    says: Versions,
    pub stats: Stats,
}

fn release(n: u64) -> Release {
    Release { name: format!("version {n}"), news: vec![format!("Change {n}")], more: 0 }
}

fn print(s: &State) -> String {
    // What erased files held is the one thing that may go from the past, with the files made from them.
    let mut s = s.clone();
    let about = |of: &[String]| of.iter().any(|p| p.starts_with("secret") || p.starts_with('#') || p == ANY);
    s.files.iter_mut().filter(|(p, f)| p.starts_with("secret") || about(&f.of)).for_each(|(_, f)| f.content = "".into());
    let sizeless = |l: &mut String| {
        if l.contains("wrote secret") || l.contains("wrote web/") {
            l.truncate(l.find(" (").unwrap_or(l.len()));
        }
    };
    s.recent.iter_mut().chain(s.acts.iter_mut().flat_map(|a| core::iter::once(&mut a.what).chain(&mut a.changed))).for_each(sizeless);
    // Nor may why a request that was made from them failed.
    for c in s.chat.iter_mut() {
        const WHY: &str = "didn't go through: ";
        c.text.truncate(c.text.find(WHY).map_or(c.text.len(), |at| at + WHY.len()));
    }
    // Neither may what an agent read in them.
    let quote = |l: &String| (l.contains("secret ") || l.contains("(this quoted ") || l == "(erased)" || l == "-") && !l.contains("wrote secret") || l.contains(" files have ") || l.contains("Found \"");
    for f in s.turns.values_mut().flat_map(|t| &mut t.feedback).filter(|f| about(&f.of)) {
        (f.did, f.text) = (String::new(), String::new());
    }
    s.recent.iter_mut().filter(|l| quote(l)).for_each(|l| *l = "about a secret".into());
    // A command that names one goes with all that came of it.
    for f in s.turns.values_mut().flat_map(|t| &mut t.feedback).filter(|f| quote(&f.did) || quote(&f.text)) {
        (f.did, f.text) = (String::new(), "about a secret".into());
    }
    fos_json::to_string(&s)
}

/// Whether only ticks happened after event `shown`, up to the moment that this
/// state is from. Those may be joined. If anything else did, history has lost it.
pub fn only_ticks_since(shown: u64, state: &str) -> bool {
    let s: fos_json::Value = fos_json::from_str(state).expect("a state");
    let last = s["recent_at"].as_array().expect("a list").last().map_or(0, |n| n.as_u64().expect("a number"));
    // Ticks in a row have the number of the first.
    let ticks = !s["ticks"].as_object().expect("a map").is_empty();
    shown + ticks as u64 >= last
}

impl World {
    pub fn new(seed: u64) -> Self {
        let disk = Runtime::format(SimDisk::new(blocks(seed), seed), seed | 1).expect("format");
        let mut w = World {
            seed,
            rng: Rng::new(seed ^ 0x77),
            now: 1_800_000_000_000,
            rt: None,
            acked: State::default(),
            work: vec![],
            outbox: BTreeMap::new(),
            repeats: BTreeMap::new(),
            faults: true,
            seen: BTreeMap::new(),
            hidden: vec![],
            secrets: vec![],
            mine: BTreeMap::new(),
            went_back: BTreeSet::new(),
            version: 1,
            wanted: false,
            says: Versions { now: release(1), ..Default::default() },
            stats: Stats::default(),
        };
        w.boot(disk, State::default());
        w
    }

    fn rt(&mut self) -> &mut Runtime<SimDisk> {
        self.rt.as_mut().expect("machine is on")
    }

    /// Power back on. `memory` is what the machine had in memory when it died.
    fn boot(&mut self, mut disk: SimDisk, memory: State) {
        let mut tried = vec![];
        loop {
            disk.power_cycle();
            self.now += self.rng.below(20_000);
            // Sometimes the hardware clock comes back wrong.
            let clock = if self.rng.below(10) == 0 { self.now - 9_000_000 } else { self.now };
            tried.push(clock);
            if self.faults && self.rng.below(5) == 0 {
                disk.crash_in = Some(self.rng.below(6));
            }
            match Runtime::open(disk, clock, crate::EXTENSIONS) {
                Ok((mut rt, _)) => {
                    self.now = clock;
                    let got = rt.state().clone();
                    // Any earlier boot attempt that lost power may or may not have been recorded.
                    let boots = |base: &State, recorded: u32| {
                        let mut s = base.clone();
                        for (i, &at) in tried.iter().enumerate() {
                            if recorded >> i & 1 == 1 || i + 1 == tried.len() {
                                let at = at.max(s.now);
                                let new = s.events == 0;
                                s.apply(&Event { at, by: Actor::System, cause: None, asker: None, screen: 0, body: Body::Booted });
                                // Never one without the other.
                                if new {
                                    s.apply(&Event { at, by: Actor::System, cause: None, asker: None, screen: 0, body: Body::Tour { on: true } });
                                }
                                // Nor without what this build offers instead of what is there. It's only said once.
                                for (name, v) in &got.views {
                                    if s.views.get(name).is_some_and(|b| (b.offered, b.newer) != (v.offered, v.newer)) {
                                        s.apply(&Event { at, by: Actor::System, cause: None, asker: None, screen: 0, body: Body::AppOffered { name: name.clone(), version: v.offered, newer: v.newer } });
                                    }
                                }
                            }
                        }
                        s
                    };
                    let ok = (0..1u32 << (tried.len() - 1))
                        .any(|r| boots(&self.acked, r) == got || boots(&memory, r) == got);
                    assert!(ok, "seed {}: recovered state is neither the last acknowledged nor the in-flight one", self.seed);
                    rt.device().crash_in = None;
                    self.acknowledge(got);
                    self.rt = Some(rt);
                    return;
                }
                Err((Fatal::Open(fos_log::OpenError::Io) , Some(d))) => disk = d,
                Err((Fatal::Disk, Some(d))) => disk = d,
                Err((e, _)) => panic!("seed {}: could not recover: {e:?}", self.seed),
            }
        }
    }

    /// Pull the plug, whatever is going on.
    fn crash(&mut self) {
        self.stats.crashes += 1;
        // Messages already handed over may still go out after we die.
        for w in std::mem::take(&mut self.work) {
            if !w.start.kind.repeatable() && self.rng.below(2) == 0 {
                self.deliver(&w.start);
            }
        }
        let rt = self.rt.take().expect("machine is on");
        let memory = rt.state().clone();
        self.boot(rt.into_device(), memory);
    }

    fn acknowledge(&mut self, new: State) {
        for (id, e) in &self.acked.effects {
            // Only a decision to repeat it takes an effect out of doubt and keeps it.
            if e.state == EffectState::Unknown && new.effects.get(id).is_some_and(|n| n.state != EffectState::Unknown) {
                *self.repeats.entry(*id).or_default() += 1;
            }
        }
        self.seen.insert(new.events, print(&new));
        self.acked = new;
    }

    /// What we can still see of the past is what happened then.
    fn look_back(&mut self, times: u64) {
        let seen = std::mem::take(&mut self.seen);
        // A disk that can't be read right now shows less, so look without that.
        let disk = self.rt().device();
        let faults = (disk.io_error_permille, disk.crash_in.take());
        disk.io_error_permille = 0;
        let numbers: Vec<u64> = seen.keys().copied().collect();
        for _ in 0..times {
            let n = *self.rng.pick(&numbers);
            let Some(past) = self.rt().past(Moment::Event(n)) else { continue };
            assert!(past.events <= n, "seed {}: asked for event {n}, got {}", self.seed, past.events);
            assert!(only_ticks_since(past.events, &seen[&n]), "seed {}: asked for event {n}, got {}, and something happened in between", self.seed, past.events);
            if let Some(was) = seen.get(&past.events) {
                let is = print(&past);
                let at = is.bytes().zip(was.bytes()).take_while(|(a, b)| a == b).count().saturating_sub(100);
                let near = |s: &str| s.chars().skip(at).take(300).collect::<String>();
                assert!(is == *was, "seed {}: event {} isn't as it was:\n{}\n{}", self.seed, past.events, near(&is), near(was));
                self.stats.looks_back += 1;
            }
        }
        let disk = self.rt().device();
        (disk.io_error_permille, disk.crash_in) = faults;
        self.seen = seen;
    }

    /// Unwrap a harness call; a disk failure means a restart.
    fn settle<T>(&mut self, r: Result<T, Fatal>) -> Option<T> {
        match r {
            Ok(v) => {
                // Until ticks are written, a power cut may take them back.
                if self.rt().settled() {
                    // Most of the time nothing happened, and then this has been acknowledged before.
                    if self.rt.as_ref().is_some_and(|rt| *rt.state() == self.acked) {
                        return Some(v);
                    }
                    let state = self.rt().state().clone();
                    let long = |s: &State| s.files.values().filter(|f| f.fetched).count();
                    self.stats.filed += (long(&state) > long(&self.acked)) as u64;
                    self.stats.evicted += (long(&state) < long(&self.acked)) as u64;
                    self.acknowledge(state);
                } else {
                    self.stats.unwritten += 1;
                }
                Some(v)
            }
            Err(Fatal::Disk) => {
                self.stats.disk_failures += 1;
                self.crash();
                None
            }
            Err(e) => panic!("seed {}: {e:?}", self.seed),
        }
    }

    fn deliver(&mut self, s: &Start) {
        self.stats.delivered += 1;
        let sent = self.outbox.entry(s.id).or_default();
        *sent += 1;
        let allowed = 1 + self.repeats.get(&s.id).copied().unwrap_or(0);
        assert!(*sent <= allowed, "seed {}: message {} sent {sent} times", self.seed, s.id);
    }

    fn submit(&mut self, c: Command) -> Option<Outcome> {
        let now = self.now;
        let r = self.rt().submit(now, Actor::User, c);
        self.settle(r)
    }

    fn user_action(&mut self) {
        let path = format!("f{}", self.rng.below(6));
        match self.rng.below(19) {
            0..=2 => {
                self.stats.turns += 1;
                self.submit(Command::Prompt { text: "do things".into() });
            }
            3 => {
                let content = "u".repeat(self.rng.below(6000) as usize);
                if let Some(Outcome::Done(_)) = self.submit(Command::FileWrite { path: path.clone(), content }) {
                    let event = self.rt().state().files[&path].event;
                    self.mine.insert(path, event);
                }
            }
            4 => {
                self.submit(Command::FileDelete { path });
            }
            5 => {
                let body = format!("user {}", self.rng.next());
                self.submit(Command::MessageSend { to: "amy".into(), body });
            }
            6 => {
                let method = self.rng.pick(&["GET", "POST"]).to_string();
                let save = (self.rng.below(2) == 0).then_some(path);
                self.submit(Command::Web(Web { method, url: "b.test".into(), save, ..Default::default() }));
            }
            7 => {
                let reboot = self.rng.below(4) > 0;
                if self.rng.below(5) == 0 {
                    self.submit(Command::Power { reboot });
                }
            }
            8 if self.rng.below(4) == 0 => drop(self.submit(Command::Update)),
            8 => self.toggle_network(),
            9 => self.settle_unknown(),
            10 => {
                let turn = self.rt().state().turns.keys().next().copied();
                if let Some(turn) = turn {
                    self.submit(Command::CancelTurn { turn });
                }
            }
            16 => {
                let now = self.rt().state().events;
                let event = now.saturating_sub(self.rng.below(400));
                let point = When { event: Some(event), ..Default::default() };
                let (file, view) = match self.rng.below(3) {
                    0 => (Some(path), None),
                    1 => (None, Some("app".to_string())),
                    _ => (None, None),
                };
                let was = self.rt().past(Moment::Event(event));
                let all = file.is_none() && view.is_none();
                let had = self.rt().state().timers.clone();
                if let Some(Outcome::Done(_)) = self.submit(Command::Rewind { point, file, view }) {
                    self.stats.rewinds += 1;
                    let (was, is) = (was.expect("it was there"), &self.acked);
                    if all {
                        // What is being erased doesn't come back.
                        let files = |s: &State| -> Vec<_> {
                            let kept = s.files.iter().filter(|(p, f)| !p.starts_with("secret") && !f.fetched);
                            kept.map(|(p, f)| (p.clone(), f.content.clone())).collect()
                        };
                        assert_eq!(files(&was), files(is), "seed {}: files", self.seed);
                        assert!(was.views.iter().map(|(n, v)| (n, &v.vars)).eq(is.views.iter().map(|(n, v)| (n, &v.vars))), "seed {}: apps", self.seed);
                        // One that is due already may go off, or has. The clock outside can
                        // jump back, but time inside doesn't.
                        let coming = |s: &State| -> Vec<_> { s.timers.iter().filter(|(_, t)| t.due > is.now).map(|(id, t)| (*id, t.due)).collect() };
                        assert_eq!(coming(&was), coming(is), "seed {}: timers", self.seed);
                        assert!(is.timers.iter().all(|(id, t)| t.due > is.now || had.contains_key(id)), "seed {}: a timer from the past goes off again", self.seed);
                        assert!((&was.theme, was.open_on(0), was.layout_on(0)) == (&is.theme, is.open_on(0), is.layout_on(0)), "seed {}: screen", self.seed);
                    }
                }
            }
            17 => self.undo(),
            18 => {
                let path = model::secret(&mut self.rng);
                if self.rng.below(2) == 0 {
                    let word = model::word(&mut self.rng);
                    let rest = "x".repeat(1 + self.rng.below(3000) as usize);
                    let front = self.rng.below(2) == 0;
                    let (before, after) = if front { (rest.clone(), format!("{word} {rest}")) } else { (format!("{word} {rest}"), format!("{word} {rest}{word}")) };
                    self.hidden.push((path.clone(), word.clone()));
                    self.submit(Command::FileWrite { path: path.clone(), content: before });
                    let done = matches!(self.submit(Command::FileWrite { path, content: after }), Some(Outcome::Done(_)));
                    self.stats.fronted += (front && done) as u64;
                } else if let Some(Outcome::Done(_)) = self.submit(Command::FileErase { path: path.clone() }) {
                    self.stats.erased += 1;
                    let (gone, left) = std::mem::take(&mut self.hidden).into_iter().partition::<Vec<_>, _>(|(p, _)| *p == path);
                    self.hidden = left;
                    self.secrets.extend(gone.into_iter().map(|(_, word)| word));
                }
            }
            11..=14 => {
                self.stats.app_inputs += 1;
                let name = self.rng.pick(&["v", "app"]).to_string();
                let command = match self.rng.below(9) {
                    7 => {
                        let layout = fos_json::json!({(*self.rng.pick(&["row", "column"])): [name, *self.rng.pick(&[None, Some("v")])], "sizes": [1 + self.rng.below(3), 1]});
                        // Twice the same one is refused already when it's read.
                        let Ok(layout) = fos_json::from_value(layout) else { return };
                        Command::LayoutSet { layout, focus: self.rng.pick(&[None, Some("v"), Some("")]).map(String::from), screen: None }
                    }
                    6 => Command::MapMove { name, map: "map".into(), center: (self.rng.below(90) as f64, 2.35), zoom: Some(self.rng.below(20) as f64) },
                    0 => Command::ViewOpen { name, screen: None },
                    5 => Command::ViewClose { screen: None },
                    1 => Command::AppKey { name, key: "a".into() },
                    2 => Command::AppPress { name, press: Press { button: Some("go".into()), ..Default::default() } },
                    3 => Command::AppPress { name, press: Press { at: Some((3, 4)), ..Default::default() } },
                    4 => {
                        let values = fos_json::json!({"state.n": self.rng.below(9)});
                        Command::AppSet { name, values: values.as_object().cloned().unwrap_or_default() }
                    }
                    _ => Command::AppRestart { name, fresh: self.rng.below(2) == 0 },
                };
                self.submit(command);
            }
            _ => {
                let action = fos_json::json!({"do": "message.send", "to": "x", "body": "agent button"});
                let now = self.now;
                let r = self.rt().submit_raw(0, now, "v", &action);
                self.settle(r);
            }
        }
    }

    fn toggle_network(&mut self) {
        let up = self.rt().state().network.is_some();
        let address = (!up || !self.faults).then(|| "10.0.0.7".to_string());
        self.stats.outages += address.is_none() as u64;
        let now = self.now;
        let r = self.rt().network(now, address);
        self.settle(r);
    }

    /// What is offered to undo is what can be undone, and it leaves alone what the user wrote.
    fn undo(&mut self) {
        let s = self.rt().state();
        let mut turns: Vec<u64> = s.finished.iter().map(|f| f.turn).chain(s.turns.keys().copied()).collect();
        turns.sort();
        let turn = (!turns.is_empty()).then(|| *self.rng.pick(&turns));
        let s = self.rt().state().clone();
        let offered = turn.is_some_and(|t| s.undoable(t));
        match self.submit(Command::Undo { turn }) {
            Some(Outcome::Done(_)) => {
                assert!(offered, "seed {}: undid request {turn:?}, which wasn't offered", self.seed);
                self.stats.undone += 1;
                let now = self.acked.clone();
                assert!(!turn.is_some_and(|t| now.undoable(t)), "seed {}: still offered", self.seed);
                let went_back = turn.is_some_and(|t| self.went_back.contains(&t));
                for (path, _) in self.mine.iter().filter(|(p, event)| !went_back && s.files.get(*p).is_some_and(|f| f.event == **event)) {
                    let content = |s: &State| s.files.get(path).map(|f| f.content.clone());
                    assert_eq!(content(&s), content(&now), "seed {}: undo changed {path}, which the user wrote", self.seed);
                    self.stats.spared += 1;
                }
            }
            Some(Outcome::Rejected(why)) => {
                let reason = ["too full", "isn't kept"].iter().any(|r| why.contains(r));
                assert!(!offered || reason, "seed {}: offered to undo {turn:?}, but {why}", self.seed);
            }
            None => {}
        }
    }

    fn settle_unknown(&mut self) {
        let id = self.rt().state().effects.iter().find(|(_, e)| e.state == EffectState::Unknown).map(|(id, _)| *id);
        if let Some(id) = id {
            self.stats.uncertain += 1;
            let again = self.rng.below(2) == 0;
            self.submit(Command::Resolve { id, again });
        }
    }

    /// Note which commands an agent is about to give. The result is the files that
    /// it will erase, if the reply counts, with the words that are in them by then.
    fn watch(&mut self, reply: &str) -> BTreeMap<String, Vec<String>> {
        let mut erases = BTreeMap::new();
        let reply: fos_json::Value = fos_json::from_str(reply).unwrap_or_default();
        for c in reply["commands"].as_array().into_iter().flatten() {
            let Ok(c) = fos_json::from_value::<Command>(c.clone()) else { continue };
            self.stats.commands.insert(number(&c));
            let state = self.rt().state();
            match &c {
                Command::FileRead { path, .. } if state.files.contains_key(path) && path.starts_with("secret") => self.stats.quoted += 1,
                Command::FileWrite { path, content } if path.starts_with("secret") => {
                    let word = content.split(' ').next().unwrap_or_default();
                    self.hidden.push((path.clone(), word.into()));
                    self.stats.confided += 1;
                }
                Command::FileEdit { path, new, .. } if path.starts_with("secret") && new.starts_with('s') => {
                    self.hidden.push((path.clone(), new.split(' ').next().unwrap_or_default().into()));
                }
                Command::Run { code: Some(code), .. } | Command::AppTry { code: Some(code), .. } => {
                    self.stats.printed += state.files.keys().any(|p| p.starts_with("secret") && code.contains(p)) as u64;
                }
                Command::HistoryRead { file: Some(path), .. } if state.erasing.contains_key(path) => self.stats.peeked += 1,
                Command::FileErase { path } if !state.erasing.contains_key(path) && !erases.contains_key(path) => {
                    let words = self.hidden.iter().filter(|(p, _)| p == path).map(|(_, word)| word.clone()).collect();
                    erases.insert(path.clone(), words);
                }
                _ => {}
            }
        }
        erases
    }

    /// The computer that runs the machine tells it about versions, and updates it when it's asked to.
    fn host(&mut self) {
        if self.rt().state().network.is_none() {
            return;
        }
        let asked = std::mem::take(&mut self.wanted);
        if asked && self.rng.below(3) > 0 {
            // It's the same system on the same disk, and it only hears that it's another version.
            self.version += 1;
            self.says = Versions { now: release(self.version), ..Default::default() };
            self.stats.updated += 1;
            return self.crash();
        }
        if asked {
            let failed = (self.rng.below(2) == 0).then(|| "It doesn't start".to_string());
            self.says = Versions { last: Some(Attempt { at: self.says.last.as_ref().map_or(1, |l| l.at + 1), failed }), ready: None, ..self.says.clone() };
        } else if self.rng.below(100) == 0 {
            self.says.ready = Some(release(self.version + 1));
        }
        let (now, says) = (self.now, self.says.clone());
        let r = self.rt().versions(now, Some(says));
        self.settle(r);
    }

    /// Start new work, and finish whatever is due, not always successfully.
    fn machine(&mut self) {
        // Every start of the machine begins without a network.
        if self.rt().state().network.is_none() && self.rng.below(4) == 0 {
            self.toggle_network();
        }
        self.host();
        let now = self.now;
        let gen = self.rt().log().generation();
        let r = self.rt().pump(now);
        let Some(starts) = self.settle(r) else { return };
        self.stats.compactions += self.rt().log().generation().saturating_sub(gen);
        let online = self.rt().state().network.is_some();
        for start in starts {
            assert!(online || !start.kind.needs_network(), "seed {}: {start:?} without a network", self.seed);
            if matches!(start.kind, EffectKind::Power { .. }) {
                return self.crash();
            }
            let slow = if self.faults && self.rng.below(12) == 0 { 200_000 } else { 0 };
            let due = now + self.rng.below(4000) + slow;
            self.work.push(Work { due, start });
        }
        let mut i = 0;
        while i < self.work.len() {
            if self.work[i].due > now {
                i += 1;
                continue;
            }
            let w = self.work.remove(i);
            let failure = if self.faults { self.rng.below(10) } else { 9 };
            let (mut erases, known) = (BTreeMap::new(), self.hidden.len());
            let result = match (&w.start.kind, failure) {
                (_, 0) => EffectResult::Failed("offline".into()),
                (k, 1) if !k.repeatable() => {
                    if self.rng.below(2) == 0 {
                        self.deliver(&w.start);
                    }
                    EffectResult::Unknown
                }
                (_, 2) => continue, // the answer never arrives
                (EffectKind::Model { turn }, _) => {
                    let reply = model::chaotic(&mut self.rng, *turn);
                    erases = self.watch(&reply);
                    if reply.contains("rewind") || reply.contains("undo") {
                        self.went_back.insert(*turn);
                    }
                    EffectResult::Ok(reply)
                }
                (EffectKind::Update { from }, _) => {
                    // Only the version that is there can be updated. Otherwise it was done already.
                    self.wanted |= *from == self.says.now.name;
                    EffectResult::Ok(String::new())
                }
                (EffectKind::Web(web), _) => {
                    if web.repeatable() {
                        self.stats.fetched += 1;
                    } else {
                        self.deliver(&w.start);
                    }
                    // Now and then too long to show at once.
                    let most = *self.rng.pick(&[9000, 9000, 90_000]);
                    // What was asked may be from a file that is erased later.
                    let body = format!("s{} ", web.url.rsplit('/').next().unwrap_or_default()) + &"p".repeat(self.rng.below(most) as usize);
                    EffectResult::Answer { status: *self.rng.pick(&[200, 404]), body, truncated: false }
                }
                _ => {
                    self.deliver(&w.start);
                    EffectResult::Ok("sent".into())
                }
            };
            // Now and then the user pastes so much first that the reply may not fit.
            let flood = !erases.is_empty() && self.rng.below(4) > 0;
            while flood && self.rt().log().used_percent() < 90 {
                let content = self.rng.next().to_string().repeat(180);
                if self.submit(Command::FileWrite { path: "f1".into(), content }).is_none() {
                    return;
                }
            }
            let (gen, unmoved) = (self.rt().log().generation(), self.rt().log().unarchived().is_some());
            let twice = self.rng.below(20) == 0;
            self.stats.told += self.rt().state().listener(w.start.id).is_some() as u64;
            for _ in 0..1 + twice as u32 {
                let r = self.rt().effect_done(now, w.start.id, result.clone());
                if self.settle(r).is_none() {
                    return;
                }
            }
            let new: Vec<String> = self.hidden[known..].iter().map(|(_, word)| word.clone()).collect();
            let spilled = self.rt().log().generation() > gen;
            self.stats.squeezed += (spilled && unmoved) as u64;
            for (path, words) in erases {
                if self.rt().state().erasing.contains_key(&path) {
                    self.stats.regretted += 1;
                    self.stats.spilled += (spilled && words.iter().any(|w| new.contains(w))) as u64;
                    self.hidden.retain(|(_, word)| !words.contains(word));
                    self.secrets.extend(words);
                }
            }
        }
    }

    pub fn run(&mut self, steps: u64) {
        for _ in 0..steps {
            let most = *self.rng.pick(&[90, 3000]);
            self.now += self.rng.below(most);
            if self.rng.below(12) == 0 {
                // Fail during one of the next few disk operations.
                let n = self.rng.below(8);
                self.rt().device().crash_in = Some(n);
            }
            if self.rng.below(3) == 0 {
                self.user_action();
            }
            self.machine();
            if self.rng.below(40) == 0 {
                self.crash();
            }
            if self.rng.below(50) == 0 {
                self.look_back(3);
            }
            if self.rng.below(60) == 0 {
                // One mirror slowly rots. No disk survives that where a power cut broke
                // the other one, and this record hasn't been repaired or finished yet.
                let half = blocks(self.seed) / 2;
                // Breaks can stay for long, so look in a few places.
                let places = [0; 4].map(|_| self.rng.below(half));
                match places.into_iter().find(|b| !self.rt().device().torn_near(b + half)) {
                    Some(b) => {
                        self.rt().device().rot(b);
                        self.stats.rotted += 1;
                    }
                    None => self.stats.spared_rot += 1,
                }
            }
        }
        self.heal();
    }

    /// With faults gone, everything in progress must finish by itself.
    fn heal(&mut self) {
        self.faults = false;
        self.crash();
        for i in 0..600 {
            if i == 500 {
                // Some apps never stop asking by themselves.
                let names: Vec<String> = self.rt().state().views.keys().cloned().collect();
                names.into_iter().for_each(|name| drop(self.submit(Command::ViewDelete { name })));
            }
            self.now += 2000;
            self.machine();
            self.settle_unknown();
        }
        self.look_back(60);
        self.stats.thinned += (self.rt().log().history().used()[1] > 0) as u64;
        let s = self.rt.as_ref().expect("machine is on").state();
        assert!(s.erasing.is_empty(), "seed {}: still erasing {:?}", self.seed, s.erasing);
        for secret in self.secrets.clone() {
            assert!(!self.rt().device().holds(&secret), "seed {}: {secret} is still on the disk", self.seed);
        }
        let s = self.rt.as_ref().expect("machine is on").state();
        assert!(s.turns.is_empty(), "stuck turns: {:?}", s.turns);
        assert!(s.effects.is_empty(), "stuck effects: {:?}", s.effects);
        assert!(!s.updating, "stuck update: {:?}", s.versions);
        assert_eq!(s.versions, Some(self.says.clone()), "seed {}: versions", self.seed);
    }
}
