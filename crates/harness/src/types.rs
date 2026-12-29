use alloc::{collections::BTreeMap, format, string::String, vec, vec::Vec};
use fos_app::{Change, Input, Press};
use fos_ui::{Node, Spot};
use fos_json::{FromJson, Map, ToJson, Value};
pub use fos_layout::Layout;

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
/// Work that one step may do, in steps of code, so that nothing else waits long.
/// About 3 seconds on a slow machine. Even if each took as long as the tests allow,
/// and `LAST_WORK` came after it, it would be done before the kernel gives up, which
/// is after 15.
pub const MAX_WORK: u64 = 45_000_000;
/// The most that a single command can do. One that starts below `MAX_WORK` is finished.
pub const LAST_WORK: u64 = 28_000_000;
/// What one request may cost, until someone changes it. All of these are in millionths of a dollar.
pub const BUDGET: u64 = 1_000_000;
/// What a step counts for if nobody says what it cost, and at least. A model that costs nothing would never stop otherwise.
pub const STEP_GUESS: u64 = 10_000;
pub const STEP_LEAST: u64 = 500;
pub const MAX_ATTEMPTS: u32 = 5;
pub const EFFECT_TIMEOUT_MS: u64 = 120_000;
/// Addresses of the person's threads in T3 Code. Our services know them, and no website is behind them.
pub const T3: &str = "t3://";
/// In the conversation, whose news it is when that is about the system itself. No app can be called this.
pub const THE_SYSTEM: &str = "";
/// How long a request that watches waits before it leaves, so that news comes at most this often.
pub const WATCH_GAP_MS: u64 = 250;
/// Bytes of results that a request keeps, to show and to read again. The oldest are shortened first.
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
    /// Replace one piece of a file, or add to its end when there is no `old`.
    #[json(rename = "file.edit")]
    FileEdit {
        path: String,
        #[json(default)]
        old: String,
        new: String,
        #[json(default)]
        all: bool,
    },
    /// What is in a folder.
    #[json(rename = "file.list")]
    FileList {
        #[json(rename = "path", alias = "in", default)]
        within: String,
    },
    #[json(rename = "file.delete")]
    FileDelete { path: String },
    #[json(rename = "file.move")]
    FileMove { path: String, to: String },
    /// Search the names and contents of files, or all of one file.
    #[json(rename = "file.find")]
    FileFind {
        text: String,
        /// Only in this file or folder.
        #[json(rename = "path", alias = "in", default)]
        within: String,
        /// In one file the character to look from, and otherwise how many places to leave out.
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
    /// See more of what an earlier command of this request gave.
    #[json(rename = "result.read")]
    ResultRead {
        n: u64,
        /// Only the lines with this.
        #[json(default)]
        text: Option<String>,
        #[json(flatten)]
        part: Part,
    },
    /// Keep a plan in sight for the rest of a request.
    #[json(rename = "plan")]
    Plan { text: String },
    /// Run code once, from here or from a file.
    #[json(rename = "run")]
    Run {
        #[json(default)]
        code: Option<String>,
        #[json(default)]
        file: Option<String>,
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
        /// Where the app's code is, instead of `code`.
        #[json(default)]
        file: Option<String>,
    },
    /// See a view's tree, or an app's code and variables.
    #[json(rename = "view.read")]
    ViewRead {
        name: String,
        #[json(flatten)]
        part: Part,
        /// Put the code or the tree in this file instead.
        #[json(default)]
        save: Option<String>,
    },
    /// Use an app without anything happening: new code, or one that is there.
    #[json(rename = "app.try")]
    AppTry {
        #[json(default)]
        name: Option<String>,
        #[json(default)]
        code: Option<String>,
        #[json(default)]
        file: Option<String>,
        #[json(default)]
        inputs: Vec<Trial>,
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
    /// Show several views beside each other, or change how large they are. This replaces the whole layout.
    #[json(rename = "layout.set")]
    LayoutSet {
        layout: Layout,
        /// The view in it that gets the focus, or "" for the empty pane. If not said, it stays where it is.
        #[json(default, skip_serializing_if = "Option::is_none")]
        focus: Option<String>,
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
    /// Move to the newest version of the system. Which one that is, isn't ours to say.
    #[json(rename = "system.update")]
    Update,
    /// Settle an effect whose outcome was lost in a crash.
    #[json(rename = "effect.resolve")]
    Resolve { id: u64, again: bool },
    /// Go on without this account, for all that waits until someone connects it.
    #[json(rename = "account.skip")]
    AccountSkip { account: String },
}

/// Which part of a text to show, in characters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ToJson, FromJson)]
pub struct Part {
    #[json(default)]
    pub from: usize,
    /// Start at this line instead, from 1.
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<usize>,
}

/// One thing to do to an app that is being tried out.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson)]
pub struct Trial {
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub ticks: Option<u32>,
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<Value>,
    /// One of its actions, with what it takes.
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[json(default, skip_serializing_if = "Value::is_null")]
    pub with: Value,
    #[json(flatten)]
    pub press: Press,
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
    /// The files that it names and may say something about.
    pub fn files(&self) -> Vec<&String> {
        use Command::*;
        match self {
            FileWrite { path, .. } | FileRead { path, .. } | FileEdit { path, .. } | FileDelete { path } => vec![path],
            FileMove { path, to } => vec![path, to],
            HistoryRead { file, .. } | Rewind { file, .. } | Run { file, .. } | ViewSave { file, .. } | AppTry { file, .. } => file.iter().collect(),
            ViewRead { save, .. } => save.iter().collect(),
            FileFind { within, .. } => vec![within],
            Web(w) => w.save.iter().collect(),
            _ => vec![],
        }
    }

    /// What this does, in words.
    pub fn describe(&self) -> String {
        use Command::*;
        match self {
            Prompt { text } => format!("Ask the agent: {text}"),
            CancelTurn { turn } => format!("Stop request {turn}"),
            FileWrite { path, content } => format!("Write {} bytes to {path}", content.len()),
            FileRead { path, .. } => format!("Read {path}"),
            FileEdit { path, .. } => format!("Edit {path}"),
            FileList { within } => format!("List the files in {}", if within.is_empty() { "the top folder" } else { within }),
            FileDelete { path } => format!("Delete the file {path}"),
            FileMove { path, to } => format!("Rename {path} to {to}"),
            ResultRead { n, .. } => format!("Read result {n} again"),
            Plan { .. } => "Make a plan".into(),
            Run { file: Some(f), .. } => format!("Run {f}"),
            Run { .. } => "Run a script".into(),
            AppTry { name, file, .. } => format!("Try out {}", name.as_ref().or(file.as_ref()).map_or("an app", String::as_str)),
            FileFind { text, within, .. } if !within.is_empty() => format!("Search {within} for {text}"),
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
            LayoutSet { layout, .. } => match layout.views().collect::<Vec<_>>()[..] {
                [] => "Go to the home screen".into(),
                [one] => format!("Show {one}"),
                ref all => format!("Show {} beside each other", all.join(", ")),
            },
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
            Update => "Update the system".into(),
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
    /// Ask the computer that runs this one for a newer version than `from`. Once that is there, it
    /// ignores this, so it's harmless to repeat.
    Update { from: String },
}

impl EffectKind {
    pub fn repeatable(&self) -> bool {
        match self {
            EffectKind::Model { .. } | EffectKind::Update { .. } => true,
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

/// What the computer that runs this one says about versions of the system. It gets, tests and
/// installs them, and we only say when.
#[derive(Clone, Debug, Default, PartialEq, Eq, ToJson, FromJson)]
pub struct Versions {
    /// The one that runs here, and what came with it.
    pub now: Release,
    /// A newer one that passed its tests.
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub ready: Option<Release>,
    /// How it ended when it last tried to update, or was asked to.
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<Attempt>,
}

/// One version of the system.
#[derive(Clone, Debug, Default, PartialEq, Eq, ToJson, FromJson)]
pub struct Release {
    /// No other has the same.
    pub name: String,
    /// What is new in it, the latest first.
    #[json(default)]
    pub news: Vec<String>,
    /// How many more things are.
    #[json(default, skip_serializing_if = "is_zero")]
    pub more: u64,
}

/// An update that changed nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq, ToJson, FromJson)]
pub struct Attempt {
    /// Tells it from others, such as when it was.
    pub at: u64,
    /// What went wrong. Without it, there was nothing newer.
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
}

/// What someone learns from hearing about versions again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ToJson, FromJson)]
#[json(rename_all = "lowercase")]
pub enum Heard {
    Updated,
    /// The last attempt went wrong.
    Failed,
    /// It found nothing newer.
    Newest,
    Ready,
    /// What was ready no longer is.
    Withdrawn,
}

impl Versions {
    /// The same, with no more than we keep and show. A name has to come back as it was, so one
    /// that isn't fit to show makes it as if nobody had spoken of that version.
    pub(crate) fn tidy(self) -> Option<Versions> {
        let line = |s: &str, most| crate::state::kept(&s.split_whitespace().collect::<Vec<_>>().join(" "), most);
        let release = |r: Release| {
            let more = r.more.saturating_add(r.news.len().saturating_sub(MAX_NEWS) as u64);
            let news = r.news.iter().take(MAX_NEWS).map(|n| line(n, 200)).collect();
            (!r.name.is_empty() && line(&r.name, 80) == r.name).then_some(Release { name: r.name, news, more })
        };
        let last = self.last.map(|a| Attempt { at: a.at, failed: a.failed.map(|why| line(&why, 300)) });
        Some(Versions { now: release(self.now)?, ready: self.ready.and_then(release), last })
    }

    /// What is new in this for who heard `before`.
    pub(crate) fn since(&self, before: Option<&Versions>) -> Option<Heard> {
        let ready = before.and_then(|b| b.ready.as_ref());
        match (&self.last, &self.ready) {
            _ if before.is_some_and(|b| b.now.name != self.now.name) => Some(Heard::Updated),
            (Some(last), _) if before.is_some_and(|b| b.last.as_ref() != Some(last)) => Some(if last.failed.is_some() { Heard::Failed } else { Heard::Newest }),
            (_, Some(r)) if ready.is_none_or(|b| b.name != r.name) => Some(Heard::Ready),
            (_, None) if ready.is_some() => Some(Heard::Withdrawn),
            _ => None,
        }
    }

    /// Why the last attempt went wrong, if it did.
    pub(crate) fn trouble(&self) -> &str {
        self.last.as_ref().and_then(|l| l.failed.as_deref()).unwrap_or("Nobody knows why").trim_end_matches('.')
    }
}

/// How much of what is new in a version is kept.
const MAX_NEWS: usize = 20;

impl Release {
    /// What people hear once this one runs.
    pub(crate) fn arrived(&self) -> String {
        let shown = self.news.len().min(3);
        let rest = self.more.saturating_add((self.news.len() - shown) as u64);
        let news = self.news[..shown].join("; ");
        match (shown, rest) {
            (0, _) => "The system was updated.".into(),
            (_, 0) => format!("The system was updated. New: {news}."),
            _ => format!("The system was updated. New: {news}; and {rest} more."),
        }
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
    TurnFeedback {
        turn: u64,
        text: String,
        /// The command, in short.
        #[json(default, skip_serializing_if = "String::is_empty")]
        did: String,
        /// Files that these may quote, so that erasing one takes them along.
        #[json(default, skip_serializing_if = "Vec::is_empty")]
        of: Vec<String>,
    },
    TurnPlanned { turn: u64, text: String },
    TurnEnded { turn: u64, error: Option<String> },
    FileWritten {
        path: String,
        content: String,
        /// A long answer from the web, which nobody asked to keep.
        #[json(default, skip_serializing_if = "core::ops::Not::not")]
        fetched: bool,
        /// Files that such an answer may quote.
        #[json(default, skip_serializing_if = "Vec::is_empty")]
        of: Vec<String>,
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
        /// The file its code is from.
        #[json(default, skip_serializing_if = "Option::is_none")]
        source: Option<String>,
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
    /// Which version of an app the build offers, as a number made from its code, and whether that's newer than what is here.
    AppOffered { name: String, version: u64, newer: bool },
    ViewOpened { name: String },
    ViewClosed,
    /// What is beside what on a screen now, and which of them has the focus: a view, or the empty pane.
    LaidOut { layout: Layout, open: Option<String> },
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
    /// The computer that runs this one said something else about versions of the system, or no longer does.
    VersionsChanged {
        versions: Option<Versions>,
        #[json(default, skip_serializing_if = "Option::is_none")]
        heard: Option<Heard>,
    },
    /// The command may have been malformed, so it is kept as raw data.
    CommandRejected { command: Value, reason: String },
    EffectRequested {
        id: u64,
        effect: EffectKind,
        /// The turn that waits for it, if an app asked for it on behalf of an agent.
        #[json(default, skip_serializing_if = "Option::is_none")]
        turn: Option<u64>,
        /// Files that it may quote.
        #[json(default, skip_serializing_if = "Vec::is_empty")]
        of: Vec<String>,
    },
    /// Logged before the machine is told to act.
    EffectStarted {
        id: u64,
        /// For a call of the model: files that apps on the screen or their actions may quote to it.
        #[json(default, skip_serializing_if = "Vec::is_empty")]
        saw: Vec<String>,
    },
    EffectRetry { id: u64, not_before: u64, reason: String },
    EffectFinished {
        id: u64,
        result: EffectResult,
        /// Files that what was sent was made from, so that the answer may quote them.
        #[json(default, skip_serializing_if = "Vec::is_empty")]
        of: Vec<String>,
    },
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
