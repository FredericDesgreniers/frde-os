use alloc::{collections::BTreeMap, format, string::String, vec::Vec};
use fos_app::{Change, Input, Press};
use fos_ui::{Node, Spot};
use fos_json::{FromJson, Map, ToJson, Value};

pub const MAX_PATH: usize = 120;
pub const MAX_NOTICE: usize = 300;
/// Places to look at the machine, such as tabs of a browser.
pub const MAX_SCREENS: usize = 16;
/// Effects that go on at the same time, because each holds a connection and its answer. The rest wait.
pub const EFFECTS_AT_ONCE: usize = 64;
/// Of those, how many wait for news, which can take forever and would hold up the rest. When there are more, they take turns.
pub const WATCHES_AT_ONCE: usize = 32;
/// How long one of them can count on its place, and is without it after that.
pub const WATCH_TURN_MS: u64 = 10_000;
/// Requests that the agent works on at the same time, because each holds its results. The rest wait.
pub const TURNS_AT_ONCE: usize = 8;
/// Bytes of a text that stay in the conversation. Of a longer one that's the start, and all of it goes to a file.
pub const MAX_PROMPT: usize = 8 * 1024;
/// What one request may cost, until someone changes it. All of these are in millionths of a dollar.
pub const BUDGET: u64 = 1_000_000;
/// What a step counts for if nobody says what it cost, and at least. A model that costs nothing would never stop otherwise.
pub const STEP_GUESS: u64 = 10_000;
pub const STEP_LEAST: u64 = 500;
pub const MAX_ATTEMPTS: u32 = 5;
pub const EFFECT_TIMEOUT_MS: u64 = 120_000;
/// Addresses of the person's threads in T3 Code. Our services know them, and no website is behind them.
pub const T3: &str = "t3://";
/// How long a request that watches waits before it leaves, so that news comes at most this often.
pub const WATCH_GAP_MS: u64 = 250;
/// Bytes of results that the model is shown at once. The oldest are shortened first.
pub const MAX_FEEDBACK: usize = 128 * 1024;
/// Characters of one thing that the model is shown, unless it asks for more, and the most
/// it can ask for. This is about its context. What there is can be as large as the storage.
pub const SHOWN: usize = 32 * 1024;
pub const MOST_SHOWN: usize = 64 * 1024;

/// Who caused something. Recorded on every event. Everyone may do everything.
#[derive(Clone, Debug, PartialEq, Eq, ToJson, FromJson)]
#[json(rename_all = "lowercase")]
pub enum Actor {
    /// The person at the machine, through trusted UI.
    User,
    Agent { turn: u64 },
    /// The person pressed something in a generated view, whose author chose what it does.
    Press { view: String },
    /// An app, by itself or because of an input. In old logs also a press.
    View { name: String },
    System,
}

/// A request to a web address.
#[derive(Clone, Debug, Default, PartialEq, Eq, ToJson, FromJson)]
pub struct Web {
    #[json(default = "get")]
    pub method: String,
    pub url: String,
    #[json(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[json(default, skip_serializing_if = "String::is_empty")]
    pub body: String,
    /// Keep a successful answer in this file.
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub save: Option<String>,
    /// Keep a web page's HTML instead of turning it into text.
    #[json(default)]
    pub raw: bool,
    /// For an app: hand it the answer as an event that carries this word.
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// Sign in with this account. Only its name is ever here, never what proves it.
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub sign_in: Option<String>,
    /// For an app: the answer may take as long as it likes, until there is something new.
    /// It takes the place of an earlier one with the same `tag`.
    #[json(default, skip_serializing_if = "core::ops::Not::not")]
    pub watch: bool,
}
fn get() -> String {
    "GET".into()
}

#[derive(Clone, Debug, PartialEq, ToJson, FromJson)]
#[json(tag = "do")]
pub enum Command {
    #[json(rename = "prompt")]
    Prompt { text: String },
    #[json(rename = "turn.cancel")]
    CancelTurn { turn: u64 },
    #[json(rename = "file.write")]
    FileWrite { path: String, content: String },
    #[json(rename = "file.read")]
    FileRead {
        path: String,
        #[json(flatten)]
        part: Part,
    },
    /// Put something else in the place of a text that is in the file once.
    #[json(rename = "file.edit")]
    FileEdit { path: String, old: String, new: String },
    #[json(rename = "file.delete")]
    FileDelete { path: String },
    #[json(rename = "file.move")]
    FileMove { path: String, to: String },
    /// Search the names and contents of files, or all of one file.
    #[json(rename = "file.find")]
    FileFind {
        text: String,
        #[json(default)]
        path: Option<String>,
        /// In one file, only look from this character on.
        #[json(default)]
        from: usize,
    },
    /// Delete a file, if it's still there, and everything it ever held from history.
    #[json(rename = "file.erase")]
    FileErase { path: String },
    /// See how things were.
    #[json(rename = "history.read")]
    HistoryRead {
        #[json(flatten)]
        point: When,
        #[json(default)]
        file: Option<String>,
        #[json(default)]
        view: Option<String>,
        /// Of the file or view.
        #[json(flatten)]
        part: Part,
    },
    /// Search what happened, newest first.
    #[json(rename = "history.find")]
    HistoryFind {
        text: String,
        /// Only look before this event.
        #[json(default)]
        before: Option<u64>,
    },
    /// Bring a file, a view or everything back as it was. What happened since stays in history.
    #[json(rename = "rewind")]
    Rewind {
        #[json(flatten)]
        point: When,
        #[json(default)]
        file: Option<String>,
        #[json(default)]
        view: Option<String>,
    },
    /// Undo what an agent changed in a request, by default the last one.
    #[json(rename = "undo")]
    Undo {
        #[json(default)]
        turn: Option<u64>,
    },
    #[json(rename = "timer.set")]
    TimerSet { secs: u64, label: String },
    /// Search the labels of timers.
    #[json(rename = "timer.find")]
    TimerFind { text: String },
    #[json(rename = "timer.cancel")]
    TimerCancel { id: u64 },
    #[json(rename = "view.save")]
    /// A screen: either a fixed `tree`, or the `code` of an app.
    ViewSave {
        name: String,
        #[json(default)]
        tree: Option<Node>,
        #[json(default)]
        code: Option<String>,
    },
    /// See a view's tree, or an app's code and variables.
    #[json(rename = "view.read")]
    ViewRead {
        name: String,
        #[json(flatten)]
        part: Part,
    },
    #[json(rename = "view.open")]
    ViewOpen {
        name: String,
        /// Where. If not said, on the screen that this came from.
        #[json(default, skip_serializing_if = "Option::is_none")]
        screen: Option<u64>,
    },
    /// Go back to the system's own pages.
    #[json(rename = "view.close")]
    ViewClose {
        #[json(default, skip_serializing_if = "Option::is_none")]
        screen: Option<u64>,
    },
    /// Move a map that is on a view. Without a `zoom` it stays as close as it is.
    #[json(rename = "map.move")]
    MapMove {
        name: String,
        #[json(default = "map", skip_serializing_if = "is_map")]
        map: String,
        center: (f64, f64),
        #[json(default, skip_serializing_if = "Option::is_none")]
        zoom: Option<f64>,
    },
    #[json(rename = "view.delete")]
    ViewDelete { name: String },
    /// Press a key in an app.
    #[json(rename = "app.key")]
    AppKey { name: String, key: String },
    /// Press a button in an app, or a place on its canvas.
    #[json(rename = "app.press")]
    AppPress {
        name: String,
        #[json(flatten)]
        press: Press,
    },
    /// Change an app's variables. The keys are paths, such as `state.items.0`.
    #[json(rename = "app.set")]
    AppSet { name: String, values: Map },
    /// Start an app again, with its `state` or without.
    #[json(rename = "app.restart")]
    AppRestart {
        name: String,
        #[json(default)]
        fresh: bool,
    },
    /// Ask an app to do one of its actions.
    #[json(rename = "app.run")]
    AppRun {
        name: String,
        action: String,
        #[json(default)]
        with: Value,
    },
    /// Add an extension that this build offers, or put its own code back.
    #[json(rename = "app.install")]
    AppInstall { name: String },
    /// What each request may cost, also those that are running.
    #[json(rename = "budget.set")]
    BudgetSet { dollars: f64 },
    #[json(rename = "theme.set")]
    ThemeSet { name: String },
    /// Show the person around, from the start, or stop that.
    #[json(rename = "tour")]
    Tour { on: bool },
    /// Hand a message to the outside world. Can't be undone or safely repeated.
    #[json(rename = "message.send")]
    MessageSend { to: String, body: String },
    /// Tell the person about something, wherever they are.
    #[json(rename = "notice")]
    Notice { text: String },
    #[json(rename = "web.request")]
    Web(Web),
    #[json(rename = "power")]
    Power { reboot: bool },
    /// Settle an effect whose outcome was lost in a crash.
    #[json(rename = "effect.resolve")]
    Resolve { id: u64, again: bool },
    /// Go on without this account, for all that waits until someone connects it.
    #[json(rename = "account.skip")]
    AccountSkip { account: String },
}

/// Which characters of a text to show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ToJson, FromJson)]
pub struct Part {
    #[json(default)]
    pub from: usize,
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<usize>,
}

/// A moment in the past, in one of these ways.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ToJson, FromJson)]
pub struct When {
    /// Right after this event.
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<u64>,
    /// Seconds ago.
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub ago: Option<u64>,
    /// Milliseconds since 1970.
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<u64>,
}

impl When {
    fn describe(&self) -> String {
        match (self.event, self.ago, self.time) {
            (Some(n), ..) => format!("event {n}"),
            (_, Some(secs), _) => format!("{secs} seconds ago"),
            (.., Some(at)) => crate::state::date(at),
            _ => "an unknown moment".into(),
        }
    }
}

impl Command {
    /// What this does, in words.
    pub fn describe(&self) -> String {
        use Command::*;
        match self {
            Prompt { text } => format!("Ask the agent: {text}"),
            CancelTurn { turn } => format!("Stop request {turn}"),
            FileWrite { path, content } => format!("Write {} bytes to {path}", content.len()),
            FileRead { path, .. } => format!("Read {path}"),
            FileEdit { path, .. } => format!("Edit {path}"),
            FileDelete { path } => format!("Delete the file {path}"),
            FileMove { path, to } => format!("Rename {path} to {to}"),
            FileFind { text, path: Some(path), .. } => format!("Search {path} for {text}"),
            FileFind { text, .. } => format!("Search the files for {text}"),
            FileErase { path } => format!("Erase the file {path} for good"),
            HistoryRead { point, file, view, .. } => {
                let what = file.as_ref().or(view.as_ref()).map_or("things", String::as_str);
                format!("Look at how {what} was at {}", point.describe())
            }
            HistoryFind { text, .. } => format!("Search history for {text}"),
            Rewind { point, file, view } => {
                let what = file.as_ref().or(view.as_ref()).map_or("everything", String::as_str);
                format!("Bring back {what} as of {}", point.describe())
            }
            Undo { turn: Some(t) } => format!("Undo what request {t} changed"),
            Undo { turn: None } => "Undo what the last request changed".into(),
            TimerSet { secs, label } => format!("Set a {secs} second timer: {label}"),
            TimerFind { text } => format!("Search the timers for {text}"),
            TimerCancel { id } => format!("Cancel timer {id}"),
            ViewSave { name, .. } => format!("Save the view {name}"),
            ViewRead { name, .. } => format!("Read the view {name}"),
            ViewClose { .. } => "Go to the home screen".into(),
            AppKey { name, key } => format!("{name}: {}", Input::Key(key.clone()).describe()),
            AppPress { name, press } => format!("{name}: {}", Input::Press(press.clone()).describe()),
            AppSet { name, values } => format!("{name}: set {}", values.keys().cloned().collect::<Vec<_>>().join(", ")),
            AppRestart { name, .. } => format!("Start {name} again"),
            AppRun { name, action, .. } => format!("Ask {name} to {action}"),
            AppInstall { name } => format!("Install {name}"),
            ViewOpen { name, .. } => format!("Open the view {name}"),
            ViewDelete { name } => format!("Delete the view {name}"),
            MapMove { name, center, .. } => format!("{name}: move the map to {}, {}", center.0, center.1),
            BudgetSet { dollars } => format!("Let each request cost up to {}", crate::state::dollars(millionths(*dollars))),
            ThemeSet { name } => format!("Use the {name} theme"),
            Tour { on: true } => "Start the tour".into(),
            Tour { on: false } => "End the tour".into(),
            MessageSend { to, body } => format!("Send a message to {to}: {body}"),
            Notice { text } => format!("Say: {text}"),
            Web(w) => w.describe(),
            Power { reboot: true } => "Restart the computer".into(),
            Power { reboot: false } => "Shut the computer down".into(),
            AccountSkip { account } => format!("Go on without {account}"),
            Resolve { id, again } => format!("{} effect {id}", if *again { "Repeat" } else { "Drop" }),
        }
    }
}

/// Dollars as they are counted. What isn't a sum is nothing.
pub(crate) fn millionths(dollars: f64) -> u64 {
    (dollars * 1e6) as u64
}

impl Web {
    pub fn describe(&self) -> String {
        format!("{} {}", self.method, self.url)
    }
    /// The website, for people.
    pub fn host(&self) -> &str {
        let rest = self.url.split_once("://").map_or(self.url.as_str(), |(_, rest)| rest);
        let site = rest.split(['/', '?', '#']).next().unwrap_or(rest);
        // What is before an @ is a name to sign in with, which can look like another site.
        let site = site.rsplit('@').next().unwrap_or(site);
        site.strip_prefix("www.").unwrap_or(site)
    }
    /// Doing it twice is harmless: it only asks for something, or T3 Code knows
    /// it by its `id` and does it once.
    pub fn repeatable(&self) -> bool {
        matches!(self.method.as_str(), "GET" | "HEAD") || (self.method == "PUT" && self.url.starts_with(T3))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, ToJson, FromJson)]
#[json(tag = "kind", rename_all = "lowercase")]
pub enum EffectKind {
    /// Ask the model for the next step of a turn. Harmless to repeat.
    Model { turn: u64 },
    /// Must never happen twice without the user saying so.
    Send { to: String, body: String },
    /// Like `Send`, unless it only asks for something.
    Web(Web),
    Power { reboot: bool },
}

impl EffectKind {
    pub fn repeatable(&self) -> bool {
        match self {
            EffectKind::Model { .. } => true,
            EffectKind::Web(w) => w.repeatable(),
            _ => false,
        }
    }
    /// Waits for something new, which can take forever.
    pub fn watches(&self) -> bool {
        matches!(self, EffectKind::Web(w) if w.watch)
    }
    pub fn needs_network(&self) -> bool {
        !matches!(self, EffectKind::Power { .. })
    }
}

/// What the machine reports about an effect it started.
#[derive(Clone, Debug, PartialEq, Eq, ToJson, FromJson)]
#[json(rename_all = "lowercase")]
pub enum EffectResult {
    Ok(String),
    /// A web server answered, whatever it thought of the request.
    Answer { status: u16, body: String, truncated: bool },
    /// The same, with an answer too long to show at once. All of it is in this file.
    Filed { status: u16, path: String, truncated: bool },
    /// It definitely didn't happen.
    Failed(String),
    /// It may or may not have happened.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, ToJson, FromJson)]
pub struct Event {
    /// Milliseconds since 1970. Never goes backwards.
    pub at: u64,
    pub by: Actor,
    /// The screen it came from, or that it's about. The machine's own is 0.
    #[json(default, skip_serializing_if = "is_zero")]
    pub screen: u64,
    /// The number of the event that led to this one, unless it stands by itself:
    /// the press that made an app give a command, or that asked for what a web
    /// server now answers. An app that hears about something acts by itself.
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<u64>,
    /// The turn that this is part of, when an app did it for the agent.
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub asker: Option<u64>,
    #[json(flatten)]
    pub body: Body,
}

#[derive(Clone, Debug, PartialEq, ToJson, FromJson)]
#[json(tag = "event", rename_all = "snake_case")]
pub enum Body {
    Booted,
    TurnStarted { id: u64, prompt: String },
    AgentSaid { turn: u64, text: String },
    /// Outcome of one agent command, shown to the model on its next step.
    TurnFeedback { turn: u64, text: String },
    TurnEnded { turn: u64, error: Option<String> },
    FileWritten {
        path: String,
        content: String,
        /// A long answer from the web, which nobody asked to keep.
        #[json(default, skip_serializing_if = "core::ops::Not::not")]
        fetched: bool,
    },
    /// Only part of a file changed: the bytes from `start` to `end` became `text`.
    FileEdited { path: String, start: usize, end: usize, text: String },
    FileDeleted { path: String },
    TimerSet { id: u64, due: u64, label: String },
    TimerCancelled { id: u64 },
    TimerFired { id: u64 },
    ViewSaved {
        name: String,
        tree: Node,
        #[json(default, skip_serializing_if = "String::is_empty")]
        code: String,
        /// The variables an app starts with.
        #[json(default, skip_serializing_if = "Value::is_null")]
        vars: Value,
        /// Only in old logs: an app's `state`.
        #[json(default, skip_serializing_if = "Value::is_null")]
        data: Value,
    },
    /// Only in old logs.
    ViewDataChanged { name: String, data: Value },
    /// An app took an input, and this is what it changed. The commands it gave
    /// follow in the same batch. In old history, one can stand for many ticks.
    AppRan {
        name: String,
        input: Input,
        #[json(default, skip_serializing_if = "Vec::is_empty")]
        changes: Vec<Change>,
        /// The signal it heard.
        #[json(default, skip_serializing_if = "Option::is_none")]
        heard: Option<u64>,
        /// Commands it gave that nobody asked for.
        #[json(default, skip_serializing_if = "is_zero")]
        gave: u64,
        /// How many ticks this was.
        #[json(default = "one", skip_serializing_if = "is_one")]
        times: u64,
    },
    /// Someone changed an app's variables from outside.
    AppChanged { name: String, changes: Vec<Change> },
    /// An app's code failed on this input, which changed nothing. It waits for new code or a restart.
    AppFailed { name: String, input: Input, error: String },
    AppRestarted { name: String, vars: Value },
    ViewOpened { name: String },
    ViewClosed,
    /// Someone looks at the machine from one more place, or no longer does.
    ScreenOpened,
    ScreenClosed,
    ViewDeleted { name: String },
    /// Where a map on a view looks now, and where it did by itself.
    MapMoved {
        name: String,
        #[json(default = "map", skip_serializing_if = "is_map")]
        map: String,
        to: Look,
        home: Look,
    },
    ThemeChanged { name: String },
    /// What each request may cost, in millionths of a dollar.
    BudgetChanged { millionths: u64 },
    /// What a step of a turn cost.
    Spent { turn: u64, millionths: u64 },
    /// Someone new is shown around from the start, or that is over.
    Tour { on: bool },
    /// We got an address on the network, or lost it.
    NetworkChanged { address: Option<String> },
    /// The command may have been malformed, so it is kept as raw data.
    CommandRejected { command: Value, reason: String },
    EffectRequested {
        id: u64,
        effect: EffectKind,
        /// The turn that waits for it, if an app asked for it on behalf of an agent.
        #[json(default, skip_serializing_if = "Option::is_none")]
        turn: Option<u64>,
    },
    /// Logged before the machine is told to act.
    EffectStarted { id: u64 },
    EffectRetry { id: u64, not_before: u64, reason: String },
    EffectFinished { id: u64, result: EffectResult },
    EffectResolved { id: u64, again: bool },
    /// Something that the person should know, from whoever did this.
    Noticed { text: String },
    /// Everything, or what is named, went back to how it was after event `to`, at
    /// that time. The events before this one, in the same batch, did it.
    /// For what came back, `back` has the event that had made it what it is again.
    Rewound {
        to: u64,
        time: u64,
        what: Option<String>,
        #[json(default, skip_serializing_if = "Vec::is_empty")]
        back: Vec<Back>,
        /// The request that this undid, if it was one.
        #[json(default, skip_serializing_if = "Option::is_none")]
        turn: Option<u64>,
    },
    /// Someone else asked for the same as this effect of a turn, so it's no longer only the turn's.
    EffectShared {
        id: u64,
        /// A turn that waits for it from now on.
        #[json(default, skip_serializing_if = "Option::is_none")]
        turn: Option<u64>,
    },
    /// A request can't be undone for these, because what was there before isn't kept.
    UndoLost { turn: u64, gone: Vec<Back> },
    /// This file is to disappear from history too.
    EraseStarted { path: String },
    Erased { path: String },
}

/// What is in the middle of a map, and how close it is.
#[derive(Clone, Copy, Debug, PartialEq, ToJson, FromJson)]
pub struct Look {
    pub center: (f64, f64),
    pub zoom: f64,
}

impl From<Spot> for Look {
    fn from(s: Spot) -> Look {
        Look { center: (s.lat, s.lon), zoom: s.zoom }
    }
}
impl From<Look> for Spot {
    fn from(l: Look) -> Spot {
        Spot { lat: l.center.0, lon: l.center.1, zoom: l.zoom }.tidy()
    }
}

/// What a map is called that has no name.
fn map() -> String {
    "map".into()
}
fn is_map(name: &str) -> bool {
    name == "map"
}

impl Event {
    /// The turn that did this, by itself or through an app.
    pub fn for_turn(&self) -> Option<u64> {
        if let Actor::Agent { turn } = self.by { Some(turn) } else { self.asker }
    }

    /// How many events this stands for.
    pub fn count(&self) -> u64 {
        match self.body {
            Body::AppRan { times, .. } => times,
            _ => 1,
        }
    }
}

/// A file or view that is again what it was after an event.
#[derive(Clone, Debug, PartialEq, Eq, ToJson, FromJson)]
pub struct Back {
    pub name: String,
    pub view: bool,
    pub event: u64,
}

fn one() -> u64 {
    1
}
fn is_one(n: &u64) -> bool {
    *n == 1
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}
