use alloc::{collections::BTreeMap, format, string::String, vec::Vec};
use fos_app::{Change, Input, Press};
use fos_ui::Node;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const MAX_PATH: usize = 120;
pub const MAX_FILE: usize = 64 * 1024;
pub const MAX_FILES: usize = 256;
pub const MAX_VIEWS: usize = 32;
pub const MAX_TIMERS: usize = 64;
/// Places to look at the machine, such as tabs of a browser.
pub const MAX_SCREENS: usize = 16;
pub const MAX_EFFECTS: usize = 64;
pub const MAX_PROMPT: usize = 8 * 1024;
/// Model calls one prompt may make before the turn is stopped.
pub const MAX_STEPS: u32 = 50;
pub const MAX_ATTEMPTS: u32 = 5;
pub const EFFECT_TIMEOUT_MS: u64 = 120_000;
/// Results a turn may hold for the model. The oldest go first.
pub const MAX_FEEDBACK: usize = 128 * 1024;

/// Who caused something. Recorded on every event. Everyone may do everything.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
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
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Web {
    #[serde(default = "get")]
    pub method: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub body: String,
    /// Keep a successful answer in this file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save: Option<String>,
    /// Keep a web page's HTML instead of turning it into text.
    #[serde(default)]
    pub raw: bool,
}
fn get() -> String {
    "GET".into()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do")]
pub enum Command {
    #[serde(rename = "prompt")]
    Prompt { text: String },
    #[serde(rename = "turn.cancel")]
    CancelTurn { turn: u64 },
    #[serde(rename = "file.write")]
    FileWrite { path: String, content: String },
    #[serde(rename = "file.read")]
    FileRead { path: String },
    #[serde(rename = "file.delete")]
    FileDelete { path: String },
    #[serde(rename = "file.move")]
    FileMove { path: String, to: String },
    #[serde(rename = "timer.set")]
    TimerSet { secs: u64, label: String },
    #[serde(rename = "timer.cancel")]
    TimerCancel { id: u64 },
    #[serde(rename = "view.save")]
    /// A screen: either a fixed `tree`, or the `code` of an app.
    ViewSave {
        name: String,
        #[serde(default)]
        tree: Option<Node>,
        #[serde(default)]
        code: Option<String>,
    },
    /// See a view's tree, or an app's code and variables.
    #[serde(rename = "view.read")]
    ViewRead { name: String },
    #[serde(rename = "view.open")]
    ViewOpen {
        name: String,
        /// Where. If not said, on the screen that this came from.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        screen: Option<u64>,
    },
    /// Go back to the system's own pages.
    #[serde(rename = "view.close")]
    ViewClose {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        screen: Option<u64>,
    },
    #[serde(rename = "view.delete")]
    ViewDelete { name: String },
    /// Press a key in an app.
    #[serde(rename = "app.key")]
    AppKey { name: String, key: String },
    /// Press a button in an app, or a place on its canvas.
    #[serde(rename = "app.press")]
    AppPress {
        name: String,
        #[serde(flatten)]
        press: Press,
    },
    /// Change an app's variables. The keys are paths, such as `state.items.0`.
    #[serde(rename = "app.set")]
    AppSet { name: String, values: Map<String, Value> },
    /// Start an app again, with its `state` or without.
    #[serde(rename = "app.restart")]
    AppRestart {
        name: String,
        #[serde(default)]
        fresh: bool,
    },
    #[serde(rename = "theme.set")]
    ThemeSet { name: String },
    /// Hand a message to the outside world. Can't be undone or safely repeated.
    #[serde(rename = "message.send")]
    MessageSend { to: String, body: String },
    #[serde(rename = "web.request")]
    Web(Web),
    #[serde(rename = "power")]
    Power { reboot: bool },
    /// Settle an effect whose outcome was lost in a crash.
    #[serde(rename = "effect.resolve")]
    Resolve { id: u64, again: bool },
}

impl Command {
    /// What this does, in words.
    pub fn describe(&self) -> String {
        use Command::*;
        match self {
            Prompt { text } => format!("Ask the agent: {text}"),
            CancelTurn { turn } => format!("Stop request {turn}"),
            FileWrite { path, content } => format!("Write {} bytes to {path}", content.len()),
            FileRead { path } => format!("Read {path}"),
            FileDelete { path } => format!("Delete the file {path}"),
            FileMove { path, to } => format!("Rename {path} to {to}"),
            TimerSet { secs, label } => format!("Set a {secs} second timer: {label}"),
            TimerCancel { id } => format!("Cancel timer {id}"),
            ViewSave { name, .. } => format!("Save the view {name}"),
            ViewRead { name } => format!("Read the view {name}"),
            ViewClose { .. } => "Go to the home screen".into(),
            AppKey { name, key } => format!("{name}: {}", Input::Key(key.clone()).describe()),
            AppPress { name, press } => format!("{name}: {}", Input::Press(press.clone()).describe()),
            AppSet { name, values } => format!("{name}: set {}", values.keys().cloned().collect::<Vec<_>>().join(", ")),
            AppRestart { name, .. } => format!("Start {name} again"),
            ViewOpen { name, .. } => format!("Open the view {name}"),
            ViewDelete { name } => format!("Delete the view {name}"),
            ThemeSet { name } => format!("Use the {name} theme"),
            MessageSend { to, body } => format!("Send a message to {to}: {body}"),
            Web(w) => w.describe(),
            Power { reboot: true } => "Restart the computer".into(),
            Power { reboot: false } => "Shut the computer down".into(),
            Resolve { id, again } => format!("{} effect {id}", if *again { "Repeat" } else { "Drop" }),
        }
    }
}

impl Web {
    pub fn describe(&self) -> String {
        format!("{} {}", self.method, self.url)
    }
    /// Only asks for something, so doing it twice is harmless.
    pub fn repeatable(&self) -> bool {
        matches!(self.method.as_str(), "GET" | "HEAD")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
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
    pub fn needs_network(&self) -> bool {
        !matches!(self, EffectKind::Power { .. })
    }
}

/// What the machine reports about an effect it started.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EffectResult {
    Ok(String),
    /// A web server answered, whatever it thought of the request.
    Answer { status: u16, body: String, truncated: bool },
    /// It definitely didn't happen.
    Failed(String),
    /// It may or may not have happened.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// Milliseconds since 1970. Never goes backwards.
    pub at: u64,
    pub by: Actor,
    /// The screen it came from, or that it's about. The machine's own is 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub screen: u64,
    /// The number of the event that led to this one, unless it stands by itself:
    /// the press that made an app give a command, or that asked for what a web
    /// server now answers. An app that hears about something acts by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<u64>,
    #[serde(flatten)]
    pub body: Body,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Body {
    Booted,
    TurnStarted { id: u64, prompt: String },
    AgentSaid { turn: u64, text: String },
    /// Outcome of one agent command, shown to the model on its next step.
    TurnFeedback { turn: u64, text: String },
    TurnEnded { turn: u64, error: Option<String> },
    FileWritten { path: String, content: String },
    FileDeleted { path: String },
    TimerSet { id: u64, due: u64, label: String },
    TimerCancelled { id: u64 },
    TimerFired { id: u64 },
    ViewSaved {
        name: String,
        tree: Node,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        code: String,
        /// The variables an app starts with.
        #[serde(default, skip_serializing_if = "Value::is_null")]
        vars: Value,
        /// Only in old logs: an app's `state`.
        #[serde(default, skip_serializing_if = "Value::is_null")]
        data: Value,
    },
    /// Only in old logs.
    ViewDataChanged { name: String, data: Value },
    /// An app took an input, and this is what it changed. The commands it gave
    /// follow in the same batch.
    AppRan {
        name: String,
        input: Input,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        changes: Vec<Change>,
        /// The signal it heard.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        heard: Option<u64>,
        /// Commands it gave that nobody asked for.
        #[serde(default, skip_serializing_if = "is_zero")]
        gave: u64,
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
    ThemeChanged { name: String },
    /// We got an address on the network, or lost it.
    NetworkChanged { address: Option<String> },
    /// The command may have been malformed, so it is kept as raw data.
    CommandRejected { command: Value, reason: String },
    EffectRequested { id: u64, effect: EffectKind },
    /// Logged before the machine is told to act.
    EffectStarted { id: u64 },
    EffectRetry { id: u64, not_before: u64, reason: String },
    EffectFinished { id: u64, result: EffectResult },
    EffectResolved { id: u64, again: bool },
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}
