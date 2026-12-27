use crate::types::*;
use alloc::{
    collections::{BTreeMap, VecDeque},
    format,
    string::{String, ToString},
    vec::Vec,
};
use fos_app::Input;
use fos_ui::{Data, FileRow, Node, TimerRow};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const CHAT_KEPT: usize = 100;
const RECENT_KEPT: usize = 200;
const SIGNALS_KEPT: usize = 50;
const ACTS_KEPT: usize = 30;
/// Bytes of one thing that an act changed.
const ACT_SIZE: usize = 600;
/// Keys this soon after each other are one act.
const TYPING_MS: u64 = 60_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct File {
    pub content: String,
    pub changed: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timer {
    pub due: u64,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub tree: Node,
    pub by: Actor,
    /// An app's code. Empty for a fixed screen.
    #[serde(default)]
    pub code: String,
    /// Everything the app is at this moment: its variables, by name.
    #[serde(default)]
    pub vars: Value,
    /// When this code was started.
    #[serde(default)]
    pub born: u64,
    /// Why the app stopped.
    #[serde(default)]
    pub error: Option<String>,
    /// The last signal the app has heard.
    #[serde(default)]
    pub heard: u64,
    /// Until when the commands it may give by itself are used up.
    #[serde(default)]
    pub busy_until: u64,
    /// Bytes it takes to keep.
    #[serde(default)]
    pub size: usize,
    /// Only in old snapshots: what became `vars`.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub data: Value,
}

/// Commands an app may give by itself in a row, and how long it takes to regain one.
pub const APP_ALLOWANCE: u64 = 10;
pub const APP_REGAIN_MS: u64 = 5000;

impl View {
    pub fn is_app(&self) -> bool {
        !self.code.is_empty()
    }
    fn measure(&mut self) {
        self.size = self.code.len() + self.vars.to_string().len();
    }
}

fn old_data(data: &Value) -> Value {
    if data.is_null() { Value::Null } else { json!({"state": data}) }
}

/// Something apps may react to, in the form they see it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Signal {
    /// Counts up, so that nobody reacts twice.
    pub n: u64,
    pub event: Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turn {
    pub prompt: String,
    /// Model calls requested so far.
    pub steps: u32,
    /// Outcomes since the model last answered.
    pub feedback: Vec<String>,
    /// Where it was asked, so that the answer opens there.
    #[serde(default)]
    pub screen: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EffectState {
    Waiting { not_before: u64 },
    Running { since: u64 },
    /// Interrupted partway. Only the user can say what to do next.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Effect {
    #[serde(default = "system")]
    pub by: Actor,
    /// The event that led to it.
    #[serde(default)]
    pub cause: u64,
    pub kind: EffectKind,
    pub state: EffectState,
    pub attempts: u32,
}

fn system() -> Actor {
    Actor::System
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Chat {
    User,
    Agent,
    System,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatItem {
    pub at: u64,
    pub from: Chat,
    pub text: String,
}

/// Something the person did directly, not by asking the agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Act {
    pub at: u64,
    /// The events in which they did it. Whatever has one of these as its cause belongs to it.
    #[serde(default)]
    events: Vec<u64>,
    pub what: String,
    /// What it changed in an app, and what the app then did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<String>,
}

impl Act {
    /// Add something it changed. When that's too much, the first and the latest stay.
    fn add(&mut self, text: String) {
        const MORE: &str = "(more, left out here)";
        if text.is_empty() {
            return;
        }
        self.changed.push(cut(&text, ACT_SIZE));
        while self.changed.len() > 3 && self.changed.iter().map(String::len).sum::<usize>() > 2 * ACT_SIZE {
            if self.changed[1] == MORE {
                self.changed.remove(2);
            } else {
                self.changed[1] = MORE.into();
            }
        }
    }
}

/// One of the places where the machine is looked at.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screen {
    pub open: Option<String>,
    /// Event count when a view was last opened, so the screen notices a reopen.
    pub opened_at: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub boots: u32,
    /// Time of the last event.
    pub now: u64,
    pub events: u64,
    next_id: u64,
    pub files: BTreeMap<String, File>,
    pub timers: BTreeMap<u64, Timer>,
    pub views: BTreeMap<String, View>,
    pub screens: BTreeMap<u64, Screen>,
    /// Where the person last did something.
    pub last_screen: u64,
    /// Only in old snapshots: what the only screen showed.
    #[serde(skip_serializing_if = "Option::is_none")]
    open_view: Option<String>,
    pub theme: String,
    /// Our address, while there is a network.
    pub network: Option<String>,
    pub turns: BTreeMap<u64, Turn>,
    pub effects: BTreeMap<u64, Effect>,
    pub chat: VecDeque<ChatItem>,
    /// Summaries of the latest events, for the on-screen log.
    pub recent: VecDeque<String>,
    /// Which event each of them was.
    #[serde(default)]
    pub recent_at: VecDeque<u64>,
    /// How often the app in the last summary has ticked in a row.
    #[serde(default)]
    ticked: u64,
    #[serde(default)]
    pub signals: VecDeque<Signal>,
    /// The latest things the person did directly, for the agent to know about.
    #[serde(default)]
    pub acts: VecDeque<Act>,
    /// The app that the last act was a key in, while the agent did nothing since.
    #[serde(default)]
    typing: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        State {
            boots: 0,
            now: 0,
            events: 0,
            next_id: 1,
            files: BTreeMap::new(),
            timers: BTreeMap::new(),
            views: BTreeMap::new(),
            screens: BTreeMap::from([(0, Screen::default())]),
            last_screen: 0,
            open_view: None,
            theme: "dark".into(),
            network: None,
            turns: BTreeMap::new(),
            effects: BTreeMap::new(),
            chat: VecDeque::new(),
            recent: VecDeque::new(),
            recent_at: VecDeque::new(),
            ticked: 0,
            signals: VecDeque::new(),
            acts: VecDeque::new(),
            typing: None,
        }
    }
}

impl State {
    pub fn next_id(&self) -> u64 {
        self.next_id
    }

    /// Bytes of user data held, for enforcing the storage budget.
    pub fn stored_bytes(&self) -> usize {
        self.files.iter().map(|(p, f)| p.len() + f.content.len()).sum::<usize>() + self.views.values().map(|v| v.size).sum::<usize>()
    }

    /// Bring a snapshot from an older version up to date.
    pub(crate) fn modernize(&mut self) {
        if let Some(name) = self.open_view.take() {
            self.screens.insert(0, Screen { open: Some(name), opened_at: self.events });
        }
        for v in self.views.values_mut().filter(|v| !v.data.is_null()) {
            v.vars = old_data(&core::mem::take(&mut v.data));
            v.measure();
        }
        let first = self.events + 1 - (self.recent.len() as u64).min(self.events);
        if self.recent_at.len() != self.recent.len() {
            self.recent_at = (0..self.recent.len() as u64).map(|i| first + i).collect();
        }
    }

    /// The view that is open on a screen.
    pub fn open_on(&self, screen: u64) -> Option<&str> {
        self.screens.get(&screen)?.open.as_deref()
    }

    /// This screen if it's still there, or else the one that the person used last.
    pub fn place(&self, screen: u64) -> u64 {
        let there = |s: &u64| self.screens.contains_key(s);
        [screen, self.last_screen].into_iter().find(there).or(self.screens.keys().next().copied()).unwrap_or(0)
    }

    /// Summaries of what happened after event number `since`. Ticks in a row are one.
    pub fn news(&self, since: u64) -> impl Iterator<Item = (u64, &str)> {
        self.recent_at.iter().copied().zip(self.recent.iter().map(String::as_str)).filter(move |(n, _)| *n > since)
    }

    fn note(&mut self, ev: &Event) {
        let mut line = summary(ev);
        if matches!(ev.body, Body::AppRan { input: Input::Tick, .. }) {
            let again = self.ticked > 0 && self.recent.back().is_some_and(|l| l.starts_with(&line));
            self.ticked = if again { self.ticked + 1 } else { 1 };
            if again {
                let times = format!(" {} times", self.ticked);
                line.push_str(&times);
                if let Some(l) = self.recent.back_mut() {
                    *l = line;
                }
                return;
            }
        } else {
            self.ticked = 0;
        }
        self.recent.push_back(line);
        self.recent_at.push_back(self.events);
        while self.recent.len() > RECENT_KEPT {
            self.recent.pop_front();
            self.recent_at.pop_front();
        }
    }

    /// Keep what the person did, in words. Comes before the event is folded in,
    /// because afterwards nobody can tell what was removed.
    fn witness(&mut self, ev: &Event) {
        if matches!(ev.by, Actor::Agent { .. }) {
            self.typing = None;
        }
        if let Some(cause) = ev.cause {
            // The chat has how a request ended.
            let own = self.acts.iter().position(|a| a.events.contains(&cause) && !matches!(ev.body, Body::TurnEnded { .. }));
            if let Some(i) = own {
                let what = self.tell(&ev.body);
                let then = match ev.at.saturating_sub(self.acts[i].at) / 1000 {
                    0 => format!("Then: {what}."),
                    secs => format!("Then, {secs} seconds later: {what}."),
                };
                self.acts[i].add(then);
            }
            return;
        }
        if !matches!(ev.by, Actor::User | Actor::Press { .. }) {
            return;
        }
        let typing = self.typing.take();
        let changed = match &ev.body {
            Body::AppRan { name, changes, .. } | Body::AppChanged { name, changes } if !changes.is_empty() => {
                self.views.get(name).map_or(String::new(), |v| {
                    let mut after = v.vars.clone();
                    fos_app::apply(&mut after, changes);
                    crate::apps::explain(&v.vars, &after)
                })
            }
            Body::AppFailed { error, .. } => format!("The app stopped: {error}"),
            Body::AppRestarted { name, vars } => self.views.get(name).map_or(String::new(), |v| crate::apps::explain(&v.vars, vars)),
            _ => String::new(),
        };
        let what = match &ev.body {
            // The chat has these.
            Body::TurnStarted { .. } | Body::TurnEnded { .. } | Body::CommandRejected { .. } => return,
            Body::AppRan { name, input, .. } | Body::AppFailed { name, input, .. } => {
                let typed = matches!((input, &ev.by), (Input::Key(_), Actor::User));
                self.typing = typed.then(|| name.clone());
                if let (true, Some(last)) = (typed, self.acts.back_mut()) {
                    let typing = typing.as_ref() == Some(name) && ev.at.saturating_sub(last.at) < TYPING_MS;
                    if typing && last.what.len() < 300 {
                        last.what += &format!(", {}", clip(input.describe().trim_start_matches("key ")));
                        last.at = ev.at;
                        last.events.push(self.events);
                        last.add(changed);
                        return;
                    }
                }
                let form = match input {
                    Input::Press(p) if !p.form.is_empty() => format!(", with {}", json!(p.form)),
                    _ => String::new(),
                };
                format!("{name}: {}{}", clip(&input.describe()), cut(&form, 400))
            }
            body => self.tell(body),
        };
        let what = match &ev.by {
            Actor::Press { view } => format!("{view}: pressed a button: {what}"),
            _ => what,
        };
        let mut act = Act { at: ev.at, events: [self.events].into(), what, changed: Vec::new() };
        act.add(changed);
        self.acts.push_back(act);
        while self.acts.len() > ACTS_KEPT {
            self.acts.pop_front();
        }
    }

    /// An event for the agent, which wants to know more than the activity on
    /// screen shows. Comes before the event is folded in.
    fn tell(&self, body: &Body) -> String {
        match body {
            Body::TimerCancelled { id } => {
                format!("timer {id} cancelled: {}", self.timers.get(id).map_or(String::new(), |t| clip(&t.label)))
            }
            Body::EffectRequested { effect, .. } => format!("asked to {}", wanted(effect)),
            Body::EffectFinished { id, .. } | Body::EffectResolved { id, .. } => {
                format!("{}: {}", describe(body), self.effects.get(id).map_or(String::new(), |e| wanted(&e.kind)))
            }
            body => describe(body),
        }
    }

    fn signal(&mut self, event: Value) {
        self.signals.push_back(Signal { n: self.events, event });
        while self.signals.len() > SIGNALS_KEPT {
            self.signals.pop_front();
        }
    }

    fn say(&mut self, from: Chat, text: String) {
        if from == Chat::Error {
            self.signal(json!({"type": "failed", "text": text}));
        }
        self.chat.push_back(ChatItem { at: self.now, from, text });
        while self.chat.len() > CHAT_KEPT {
            self.chat.pop_front();
        }
    }

    /// Fold one event in. Never fails: whatever is in the log already happened.
    pub fn apply(&mut self, ev: &Event) {
        self.now = self.now.max(ev.at);
        self.events += 1;
        self.note(ev);
        self.witness(ev);
        if matches!(ev.by, Actor::User | Actor::Press { .. }) {
            self.last_screen = ev.screen;
        }
        let mut used = |id: u64| self.next_id = self.next_id.max(id + 1);
        match &ev.body {
            Body::Booted => {
                self.boots += 1;
                self.network = None;
                self.recover_effects();
            }
            Body::TurnStarted { id, prompt } => {
                used(*id);
                let turn = Turn { prompt: prompt.clone(), steps: 0, feedback: Vec::new(), screen: ev.screen };
                self.turns.insert(*id, turn);
                self.say(Chat::User, prompt.clone());
            }
            Body::AgentSaid { text, .. } => self.say(Chat::Agent, text.clone()),
            Body::TurnFeedback { turn, text } => self.feed(*turn, text.clone()),
            Body::TurnEnded { turn, error } => {
                self.turns.remove(turn);
                self.effects.retain(|_, e| e.kind != EffectKind::Model { turn: *turn });
                if let Some(e) = error {
                    self.say(Chat::Error, e.clone());
                }
            }
            Body::FileWritten { path, content } => {
                self.files.insert(path.clone(), File { content: content.clone(), changed: ev.at });
                self.signal(json!({"type": "file", "path": path}));
            }
            Body::FileDeleted { path } => {
                self.files.remove(path);
                self.signal(json!({"type": "file", "path": path}));
            }
            Body::TimerSet { id, due, label } => {
                used(*id);
                self.timers.insert(*id, Timer { due: *due, label: label.clone() });
            }
            Body::TimerCancelled { id } => {
                self.timers.remove(id);
            }
            Body::TimerFired { id } => {
                if let Some(t) = self.timers.remove(id) {
                    self.signal(json!({"type": "timer", "label": t.label}));
                    self.say(Chat::System, format!("Timer finished: {}", t.label));
                }
            }
            Body::ViewSaved { name, tree, code, vars, data } => {
                let mut view = View {
                    tree: tree.clone(),
                    by: ev.by.clone(),
                    code: code.clone(),
                    vars: if vars.is_null() { old_data(data) } else { vars.clone() },
                    born: ev.at,
                    error: None,
                    heard: self.events,
                    busy_until: 0,
                    size: 0,
                    data: Value::Null,
                };
                view.measure();
                self.views.insert(name.clone(), view);
            }
            Body::ViewDataChanged { name, data } => {
                if let Some(v) = self.views.get_mut(name) {
                    v.vars = old_data(data);
                    v.measure();
                }
            }
            Body::AppRan { name, changes, heard, gave, .. } => {
                if let Some(v) = self.views.get_mut(name) {
                    if !changes.is_empty() {
                        fos_app::apply(&mut v.vars, changes);
                        v.measure();
                    }
                    v.heard = heard.unwrap_or(v.heard);
                    if *gave > 0 {
                        v.busy_until = v.busy_until.max(ev.at) + APP_REGAIN_MS * gave;
                    }
                }
            }
            Body::AppChanged { name, changes } => {
                if let Some(v) = self.views.get_mut(name) {
                    fos_app::apply(&mut v.vars, changes);
                    v.measure();
                }
            }
            Body::AppFailed { name, error, .. } => {
                if let Some(v) = self.views.get_mut(name) {
                    v.error = Some(error.clone());
                }
            }
            Body::AppRestarted { name, vars } => {
                let events = self.events;
                if let Some(v) = self.views.get_mut(name) {
                    (v.vars, v.born, v.error, v.heard, v.busy_until) = (vars.clone(), ev.at, None, events, 0);
                    v.measure();
                }
            }
            Body::ViewOpened { name } => {
                self.screens.insert(ev.screen, Screen { open: Some(name.clone()), opened_at: self.events });
                self.signal(json!({"type": "open", "name": name}));
            }
            Body::ViewClosed => {
                self.screens.insert(ev.screen, Screen { open: None, opened_at: self.events });
            }
            Body::ScreenOpened => {
                self.screens.entry(ev.screen).or_default();
            }
            Body::ScreenClosed => {
                self.screens.remove(&ev.screen);
            }
            Body::ViewDeleted { name } => {
                self.views.remove(name);
                for s in self.screens.values_mut().filter(|s| s.open.as_ref() == Some(name)) {
                    s.open = None;
                }
            }
            Body::ThemeChanged { name } => {
                self.theme = name.clone();
                self.signal(json!({"type": "theme", "name": name}));
            }
            Body::NetworkChanged { address } => {
                self.network = address.clone();
                self.signal(json!({"type": "network", "online": address.is_some()}));
            }
            Body::CommandRejected { reason, .. } => {
                if matches!(ev.by, Actor::User | Actor::Press { .. } | Actor::View { .. }) {
                    self.say(Chat::Error, reason.clone());
                }
            }
            Body::EffectRequested { id, effect } => {
                used(*id);
                if let EffectKind::Model { turn } = effect {
                    if let Some(t) = self.turns.get_mut(turn) {
                        t.steps += 1;
                    }
                }
                let state = EffectState::Waiting { not_before: ev.at };
                self.effects.insert(*id, Effect { by: ev.by.clone(), cause: ev.cause.unwrap_or(self.events), kind: effect.clone(), state, attempts: 0 });
            }
            Body::EffectStarted { id } => {
                if let Some(e) = self.effects.get_mut(id) {
                    e.state = EffectState::Running { since: ev.at };
                    e.attempts += 1;
                }
            }
            Body::EffectRetry { id, not_before, .. } => {
                if let Some(e) = self.effects.get_mut(id) {
                    e.state = EffectState::Waiting { not_before: *not_before };
                }
            }
            Body::EffectFinished { id, result } => self.finish(*id, result),
            Body::EffectResolved { id, again } => {
                if *again {
                    if let Some(e) = self.effects.get_mut(id) {
                        // What comes of it now is because of this.
                        e.cause = ev.cause.unwrap_or(self.events);
                        e.state = EffectState::Waiting { not_before: ev.at };
                    }
                } else {
                    self.effects.remove(id);
                }
            }
        }
    }

    /// Tell a turn how something it did turned out.
    fn feed(&mut self, turn: u64, text: String) {
        if let Some(t) = self.turns.get_mut(&turn) {
            t.feedback.push(text);
            let mut size: usize = t.feedback.iter().map(String::len).sum();
            while size > MAX_FEEDBACK && t.feedback.len() > 1 {
                size -= t.feedback.remove(0).len();
            }
        }
    }

    /// The machine restarted, so nothing that was running still is.
    fn recover_effects(&mut self) {
        let mut lost = Vec::new();
        let mut restarted = Vec::new();
        self.effects.retain(|id, e| {
            if matches!(e.state, EffectState::Running { .. }) {
                // The restart is the proof that it happened.
                if matches!(e.kind, EffectKind::Power { .. }) {
                    restarted.push(e.by.clone());
                    return false;
                }
                if e.kind.repeatable() {
                    e.state = EffectState::Waiting { not_before: 0 };
                } else {
                    lost.push(*id);
                }
            }
            true
        });
        for by in restarted {
            if let Actor::Agent { turn } = by {
                self.feed(turn, "The computer restarted.".into());
            }
        }
        for id in lost {
            self.finish(id, &EffectResult::Unknown);
        }
    }

    fn finish(&mut self, id: u64, result: &EffectResult) {
        let Some(e) = self.effects.get_mut(&id) else { return };
        let what = match &e.kind {
            EffectKind::Send { to, .. } => format!("The message to {to}"),
            EffectKind::Web(w) => w.describe(),
            _ => {
                self.effects.remove(&id);
                return;
            }
        };
        let (by, kind) = (e.by.clone(), e.kind.clone());
        let sending = matches!(kind, EffectKind::Send { .. });
        let (from, short, full) = match result {
            EffectResult::Unknown if e.state == EffectState::Unknown => return,
            EffectResult::Unknown => {
                e.state = EffectState::Unknown;
                let text = format!("{what} was interrupted. It may or may not have gone through.");
                (Chat::Error, text.clone(), text)
            }
            EffectResult::Failed(why) => {
                let text = format!("{what} didn't go through: {why}");
                (Chat::Error, text.clone(), text)
            }
            EffectResult::Ok(text) if sending => (Chat::System, format!("{what} was sent"), format!("{what} was sent. {text}")),
            EffectResult::Ok(text) => (Chat::System, format!("{what}: {text}"), format!("{what}: {text}")),
            EffectResult::Answer { status, body, truncated } => {
                let cut = if *truncated { " (only the start)" } else { "" };
                let from = if (200..300).contains(status) { Chat::System } else { Chat::Error };
                (from, format!("{what} answered {status}"), format!("{what} answered {status}{cut}:\n{body}"))
            }
        };
        if *result != EffectResult::Unknown {
            self.effects.remove(&id);
        }
        match by {
            // The agent hears about its own requests and can speak for itself.
            Actor::Agent { turn } if self.turns.contains_key(&turn) => {
                self.feed(turn, full);
                if sending || *result == EffectResult::Unknown {
                    self.say(from, short);
                }
            }
            _ => self.say(from, short),
        }
    }

    /// Whether a turn is still waiting for something it started.
    pub fn busy(&self, id: u64) -> bool {
        self.effects.values().any(|e| match &e.kind {
            EffectKind::Model { turn } => *turn == id,
            _ => e.by == Actor::Agent { turn: id } && e.state != EffectState::Unknown,
        })
    }
}

fn summary(ev: &Event) -> String {
    let by = match &ev.by {
        Actor::User => "user".to_string(),
        Actor::Agent { turn } => format!("agent#{turn}"),
        Actor::Press { view } => format!("press:{view}"),
        Actor::View { name } => format!("view:{name}"),
        Actor::System => "system".to_string(),
    };
    let place = if ev.screen > 0 { format!(" on screen {}", ev.screen) } else { String::new() };
    format!("{by:<9} {}{place}", describe(&ev.body))
}

/// What an effect is for.
fn wanted(effect: &EffectKind) -> String {
    match effect {
        EffectKind::Model { .. } => "call the model".to_string(),
        EffectKind::Send { to, body } => clip(&format!("send to {to}: {body}")),
        EffectKind::Web(w) => clip(&w.describe()),
        EffectKind::Power { reboot } => if *reboot { "restart" } else { "shut down" }.to_string(),
    }
}

fn describe(body: &Body) -> String {
    match body {
        Body::Booted => "booted".to_string(),
        Body::TurnStarted { id, .. } => format!("turn {id} started"),
        Body::AgentSaid { .. } => "agent said something".to_string(),
        Body::TurnFeedback { text, .. } => format!("result: {}", clip(text)),
        Body::TurnEnded { turn, error: None } => format!("turn {turn} ended"),
        Body::TurnEnded { turn, error: Some(e) } => format!("turn {turn} failed: {}", clip(e)),
        Body::FileWritten { path, content } => format!("wrote {path} ({} B)", content.len()),
        Body::FileDeleted { path } => format!("deleted {path}"),
        Body::TimerSet { id, label, .. } => format!("timer {id} set: {}", clip(label)),
        Body::TimerCancelled { id } => format!("timer {id} cancelled"),
        Body::TimerFired { id } => format!("timer {id} fired"),
        Body::ViewSaved { name, .. } => format!("view {name} saved"),
        Body::ViewDataChanged { name, .. } => format!("view {name} kept its data"),
        Body::AppRan { name, input: Input::Tick, .. } => format!("{name} ticked"),
        Body::AppRan { name, input, changes, .. } => format!("{name}: {}{}", clip(&input.describe()), changed(changes)),
        Body::AppChanged { name, changes } => format!("{name} was set{}", changed(changes)),
        Body::AppFailed { name, error, .. } => format!("{name} stopped: {}", clip(error)),
        Body::AppRestarted { name, .. } => format!("{name} started again"),
        Body::ViewClosed => "view closed".to_string(),
        Body::ScreenOpened => "screen opened".to_string(),
        Body::ScreenClosed => "screen closed".to_string(),
        Body::ViewOpened { name } => format!("view {name} opened"),
        Body::ViewDeleted { name } => format!("view {name} deleted"),
        Body::ThemeChanged { name } => format!("theme {name}"),
        Body::NetworkChanged { address: Some(a) } => format!("network up, address {a}"),
        Body::NetworkChanged { address: None } => "network down".to_string(),
        Body::CommandRejected { reason, .. } => format!("rejected: {}", clip(reason)),
        Body::EffectRequested { id, effect } => {
            let kind = match effect {
                EffectKind::Model { .. } => "model".to_string(),
                EffectKind::Send { .. } => "send".to_string(),
                EffectKind::Web(w) => clip(&w.describe()),
                EffectKind::Power { .. } => "power".to_string(),
            };
            format!("effect {id} requested: {kind}")
        }
        Body::EffectStarted { id } => format!("effect {id} started"),
        Body::EffectRetry { id, reason, .. } => format!("effect {id} will retry: {}", clip(reason)),
        Body::EffectFinished { id, result } => {
            let r = match result {
                EffectResult::Ok(_) => "ok".to_string(),
                EffectResult::Answer { status, .. } => format!("answered {status}"),
                EffectResult::Failed(why) => format!("failed, {}", clip(why)),
                EffectResult::Unknown => "outcome unknown".to_string(),
            };
            format!("effect {id} finished: {r}")
        }
        Body::EffectResolved { id, again } => {
            format!("effect {id} {}", if *again { "repeated" } else { "dropped" })
        }
    }
}

/// The names of the variables that changed.
fn changed(changes: &[fos_app::Change]) -> String {
    let mut names: Vec<&str> = changes.iter().filter_map(|c| c.at.first()?.as_str()).collect();
    names.dedup();
    if names.is_empty() { String::new() } else { clip(&format!(", changed {}", names.join(", "))) }
}

/// The start of a text, and a sign when there was more.
pub(crate) fn cut(s: &str, most: usize) -> String {
    if s.len() <= most { s.into() } else { format!("{}…", &s[..s.floor_char_boundary(most)]) }
}

pub(crate) fn clip(s: &str) -> String {
    let line = s.lines().next().unwrap_or("");
    match line.char_indices().nth(80) {
        Some((i, _)) => format!("{}…", &line[..i]),
        None => line.to_string(),
    }
}

/// Live data for views, as of a moment.
pub struct Live<'a>(pub &'a State, pub u64);
impl fos_app::Host for Live<'_> {
    fn now(&self) -> u64 {
        self.1
    }
    fn read(&self, path: &str) -> Option<String> {
        self.file(path)
    }
    fn files(&self) -> Vec<String> {
        self.0.files.keys().cloned().collect()
    }
}
impl Data for Live<'_> {
    fn files(&self) -> Vec<FileRow> {
        self.0.files.iter().map(|(p, f)| FileRow { path: p.clone(), bytes: f.content.len() }).collect()
    }
    fn timers(&self) -> Vec<TimerRow> {
        let mut rows: Vec<_> = self
            .0
            .timers
            .iter()
            .map(|(id, t)| TimerRow {
                id: *id,
                label: t.label.clone(),
                secs_left: t.due.saturating_sub(self.1).div_ceil(1000),
            })
            .collect();
        rows.sort_by_key(|r| r.secs_left);
        rows
    }
    fn file(&self, path: &str) -> Option<String> {
        self.0.files.get(path).map(|f| f.content.clone())
    }
}
