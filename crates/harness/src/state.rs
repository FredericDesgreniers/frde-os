use crate::{diary::{self, Told}, tour::Tour, types::*};
use alloc::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    format,
    rc::Rc,
    string::{String, ToString},
    vec::Vec,
};
use fos_app::Input;
use fos_ui::{Data, FileRow, Map, Node, Spot, TimerRow};
use fos_json::{json, FromJson, ToJson, Value};
use fos_layout::Layout;

const CHAT_KEPT: usize = 100;
/// Files whose first words are shown.
pub(crate) const PREVIEWED: usize = 20;
const RECENT_KEPT: usize = 200;
pub(crate) const DIARY_KEPT: usize = 40;
const SIGNALS_KEPT: usize = 50;
const FINISHED_KEPT: usize = 50;
const ACTS_KEPT: usize = 30;
/// Bytes of one thing that an act changed.
const ACT_SIZE: usize = 600;
/// Keys this soon after each other are one act.
const TYPING_MS: u64 = 60_000;
const DID_KEPT: usize = 20;
/// Maps of one view.
const MAPS_KEPT: usize = 16;
/// Files and views that can be brought back, of one request and of all that are over.
const UNDO_KEPT: usize = 500;
const UNDO_KEPT_OVER: usize = 1000;

#[derive(Clone, Debug, PartialEq, Eq, ToJson, FromJson)]
pub struct File {
    pub content: Rc<str>,
    pub changed: u64,
    /// The event that made it what it is. When it's brought back, that is an old one.
    #[json(default)]
    pub event: u64,
    /// A long answer from the web, which nobody asked to keep. It goes when something else needs the room.
    #[json(default, skip_serializing_if = "core::ops::Not::not")]
    pub fetched: bool,
    /// Files that such an answer may quote.
    #[json(default, skip_serializing_if = "Vec::is_empty")]
    pub of: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, ToJson, FromJson)]
pub struct Timer {
    pub due: u64,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, ToJson, FromJson)]
pub struct View {
    pub tree: Node,
    pub by: Actor,
    /// An app's code. Empty for a fixed screen.
    #[json(default)]
    pub code: String,
    /// The file the code is from. It may have changed since.
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Everything the app is at this moment: its variables, by name.
    #[json(default)]
    pub vars: Value,
    /// When this code was started.
    #[json(default)]
    pub born: u64,
    /// Why the app stopped.
    #[json(default)]
    pub error: Option<String>,
    /// The last signal the app has heard.
    #[json(default)]
    pub heard: u64,
    /// Until when the commands it may give by itself are used up.
    #[json(default)]
    pub busy_until: u64,
    /// The event in which an agent last changed it, or 0.
    #[json(default)]
    pub touched: u64,
    /// As for a file. What an app does by itself doesn't count.
    #[json(default)]
    pub event: u64,
    /// When it last ticked.
    #[json(default)]
    pub ticked: u64,
    /// The version that the build offered last, if this came with one. Changes to its code don't change it.
    #[json(default)]
    pub offered: u64,
    /// That one is newer than this, and nobody has installed it yet.
    #[json(default)]
    pub newer: bool,
    /// Bytes it takes to keep. Only `kept_view` says how many of them make way for something else.
    #[json(default)]
    size: usize,
    /// Where its maps were moved to, and where each looked by itself.
    #[json(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub maps: BTreeMap<String, (Look, Look)>,
    /// Only in old snapshots: what became `vars`.
    #[json(default, skip_serializing_if = "Value::is_null")]
    pub data: Value,
}

/// An app that ticks this slowly or slower also does so while it isn't on screen.
pub const BACKGROUND_MS: u64 = 60_000;

/// Commands an app may give by itself in a row, and how long it takes to regain one.
pub const APP_ALLOWANCE: u64 = 30;
pub const APP_REGAIN_MS: u64 = 5000;

impl View {
    pub fn is_app(&self) -> bool {
        !self.code.is_empty()
    }

    /// Where someone moved this map of it to. That holds until the view itself looks elsewhere.
    pub fn moved(&self, map: &Map) -> Option<Spot> {
        let (to, home) = self.maps.get(map.id())?;
        (*home == Look::from(map.says())).then(|| Spot::from(*to))
    }
    fn measure(&mut self) {
        let shown = if self.is_app() { 0 } else { fos_json::to_string(&self.tree).len() };
        self.size = view_size(&self.code, shown + fos_app::size(&self.vars)) + self.maps_size();
    }
    fn maps_size(&self) -> usize {
        self.maps.keys().map(|name| map_size(name)).sum()
    }
}

// All that is kept goes into every snapshot, and a snapshot has to fit in a part of the disk.
// So whatever can grow is counted here as it's written there. The rest has a limit of its own.

/// What a snapshot holds around each file and each view, and the longest name of a view and reason why it stopped.
/// Without it, very many tiny ones would seem to take almost nothing.
const AROUND_FILE: usize = 128;
const AROUND_VIEW: usize = 640 + 2 * STOPPED_KEPT;
/// The same for each map on a view that was moved: two places.
const AROUND_MAP: usize = 200;
/// The same for a file that is being erased, with its name.
const ERASING: usize = 160;
/// This much of each request and this many files to erase are always possible, also when storage is full.
const SMALL_REQUEST: usize = 4096;
const FEW_TO_ERASE: usize = 100;
/// The same for a request to the agent that waits for others, with a prompt of nothing but quotes.
const WAITING_TURN: usize = 1024 + 2 * MAX_PROMPT;
/// The same for each timer.
const AROUND_TIMER: usize = 80;
/// How much of a timer's label apps hear when it goes off.
const LABEL_TOLD: usize = 2000;
/// How much is kept of why an app stopped.
pub(crate) const STOPPED_KEPT: usize = 300;
/// How much is kept of anything else that went wrong.
pub(crate) const ERROR_KEPT: usize = 1000;

/// Bytes it takes to keep a file with a name and a content of so many bytes, made from these.
pub(crate) fn file_size(name: usize, content: usize, of: &[String]) -> usize {
    list_size(of) + AROUND_FILE + name + content
}
/// The same for a list of files.
fn list_size(of: &[String]) -> usize {
    of.iter().map(|p| written(p) + 3).sum()
}
/// The same for a view, with so much code and so much of anything else.
pub(crate) fn view_size(code: &str, data: usize) -> usize {
    AROUND_VIEW + written(code) + data
}
/// The same for where a map on a view was moved to.
pub(crate) fn map_size(name: &str) -> usize {
    AROUND_MAP + written(name)
}
pub(crate) fn timer_size(label: &str) -> usize {
    AROUND_TIMER + written(label)
}
/// The same for something that is on its way, as far as it's more than a small request.
fn request_size(kind: &EffectKind, of: &[String]) -> usize {
    (fos_json::to_string(kind).len() + list_size(of)).saturating_sub(SMALL_REQUEST)
}
/// A sum for people and models, of millionths.
pub fn dollars(millionths: u64) -> String {
    let cents = millionths.saturating_add(9999) / 10_000;
    format!("${}.{:02}", cents / 100, cents % 100)
}
/// What is kept of a text that an app or a site can say anything in.
pub(crate) fn kept(text: &str, most: usize) -> String {
    cut(&text.chars().filter(|c| printable(*c)).take(most + 1).collect::<String>(), most)
}
pub(crate) fn printable(c: char) -> bool {
    !c.is_control() || c == '\n' || c == '\t'
}

/// Every test looks here whether a file or a view takes more than it counts for. Quotes and new lines take twice as much.
fn counted(what: &impl ToJson, size: usize) {
    debug_assert!(fos_json::to_string(what).len() <= 2 * size, "more than the {size} bytes that it counts for");
}

/// Bytes of a text as it's written down, where some characters take six.
fn written(text: &str) -> usize {
    text.bytes().map(|b| match b { b'"' | b'\\' | b'\n' | b'\t' | b'\r' => 2, _ if b < 32 => 6, _ => 1 }).sum()
}

/// Tells variables apart without keeping them (FNV-1a).
fn fingerprint(vars: &Value) -> u64 {
    vars.to_string().bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

fn made_in(files: &BTreeMap<String, File>, views: &BTreeMap<String, Rc<View>>, view: bool, name: &str) -> Option<u64> {
    if view { views.get(name).map(|v| v.event) } else { files.get(name).map(|f| f.event) }
}

fn old_data(data: &Value) -> Value {
    if data.is_null() { Value::Null } else { json!({"state": data}) }
}

/// Something apps may react to, in the form they see it.
#[derive(Clone, Debug, PartialEq, ToJson, FromJson)]
pub struct Signal {
    /// Counts up, so that nobody reacts twice.
    pub n: u64,
    pub event: Value,
}

#[derive(Clone, Debug, PartialEq, Eq, ToJson, FromJson)]
pub struct Turn {
    pub prompt: String,
    /// Model calls requested so far.
    pub steps: u32,
    /// What it did and what came of it, oldest first.
    pub feedback: Vec<Feedback>,
    /// How many of the oldest had to go.
    #[json(default)]
    pub gone: u64,
    /// The agent's own plan.
    #[json(default, skip_serializing_if = "String::is_empty")]
    pub plan: String,
    /// Where it was asked, so that the answer opens there.
    #[json(default)]
    pub screen: u64,
    /// The event that started it.
    #[json(default)]
    pub first: u64,
    #[json(default)]
    pub did: Did,
    /// Requests that apps made for it in this step.
    #[json(default)]
    pub asked: u32,
    /// Files that were erased since the model was last asked. It may still have read
    /// them, so what it answers can quote them.
    #[json(default, skip_serializing_if = "Vec::is_empty")]
    pub forgot: Vec<String>,
    /// Files that its results may quote, and those that were deleted since it began. Code
    /// that it writes can have words of any of them, whether it says so or not.
    #[json(default, skip_serializing_if = "Vec::is_empty")]
    pub seen: Vec<String>,
    /// What its steps cost so far, in millionths of a dollar, together with those of all that it
    /// started and that started it. Or an agent could go on forever by asking itself to.
    #[json(default)]
    pub spent: u64,
    /// The first of these.
    #[json(default)]
    pub root: u64,
    /// The person started it, and not an app by itself, and they didn't say since that it should go on without an account.
    #[json(default = "yes")]
    pub wanted: bool,
}

/// Add a name to one of these lists.
fn remember(list: &mut Vec<String>, path: &str) {
    if list.len() >= MAX_REMEMBERED {
        *list = Vec::from([ANY.into()]);
    } else if !list.iter().any(|p| p == path || p == ANY) {
        list.push(path.into());
    }
}

impl Turn {
    fn forget(&mut self, path: &str) {
        self.feedback.iter_mut().for_each(|f| _ = f.forget(path));
        remember(&mut self.forgot, path);
    }

    /// Whether a new result about these files may quote one of those.
    pub(crate) fn stale(&self, of: &[String]) -> bool {
        self.forgot.iter().any(|p| if p == ANY { !of.is_empty() } else { about(of, p) })
    }
}

/// What came of one command, or of something it started.
#[derive(Clone, Debug, Default, PartialEq, Eq, ToJson, FromJson)]
#[json(first = "from_text")]
pub struct Feedback {
    /// The command, in short. Empty for what arrives later.
    pub did: String,
    pub text: String,
    /// Files that these may quote. If there are too many to name, `ANY`.
    #[json(default, skip_serializing_if = "Vec::is_empty")]
    pub of: Vec<String>,
}
pub const ANY: &str = "*";

/// Names of files in each list that a turn remembers. After more, it's as if it had all.
const MAX_REMEMBERED: usize = 100;

/// Stands for a name that isn't a file's. It says next to nothing of it, but is the same
/// again when a file with that name is erased.
pub(crate) fn mark(name: &str) -> String {
    let n = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |n, b| (n ^ b as u64).wrapping_mul(0x100_0000_01b3));
    format!("#{:04x}", (n >> 32) as u16)
}

/// Whether one of these is this file.
pub(crate) fn about(of: &[String], path: &str) -> bool {
    of.iter().any(|p| p == path || p == ANY) || of.contains(&mark(path))
}

/// Old snapshots have only the text.
fn from_text(v: Value) -> Value {
    if v.is_string() { json!({"did": "", "text": v}) } else { v }
}

/// What a turn changed.
#[derive(Clone, Debug, Default, PartialEq, Eq, ToJson, FromJson)]
pub struct Did {
    /// For people to read.
    pub what: Vec<String>,
    pub changed: Vec<Changed>,
    /// There were too many to know them all.
    #[json(default)]
    pub more: bool,
}

/// A file or a view that a turn changed.
#[derive(Clone, Debug, PartialEq, Eq, ToJson, FromJson)]
pub struct Changed {
    pub name: String,
    pub view: bool,
    /// The last moment when it was as the turn found it, and the event that had made
    /// it so, or `None` if it didn't exist.
    pub before: u64,
    pub was: Option<u64>,
    /// The event that made it what the turn left, or `None` if it's gone. Whatever
    /// has another one by now was changed by someone else, or brought back.
    pub event: Option<u64>,
    /// It was undone.
    #[json(default)]
    pub over: bool,
    /// A fingerprint of the variables that the turn found, while it only used the app.
    #[json(default)]
    pub vars: Option<u64>,
}

/// A turn that is over, and the events in which it happened. What it asked for
/// can still arrive after that.
#[derive(Clone, Debug, PartialEq, Eq, ToJson, FromJson)]
pub struct Finished {
    pub turn: u64,
    pub first: u64,
    pub last: u64,
    #[json(default)]
    pub did: Did,
    /// As in the turn, for what it still starts. An app that it asked something can go on after it.
    #[json(default)]
    spent: u64,
    #[json(default)]
    root: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ToJson, FromJson)]
#[json(rename_all = "lowercase")]
pub enum EffectState {
    Waiting { not_before: u64 },
    Running { since: u64 },
    /// Interrupted partway. Only the user can say what to do next.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, ToJson, FromJson)]
pub struct Effect {
    #[json(default = "system")]
    pub by: Actor,
    /// The event that led to it.
    #[json(default)]
    pub cause: u64,
    pub kind: EffectKind,
    pub state: EffectState,
    pub attempts: u32,
    /// The turn that waits for it, though an app asked for it.
    #[json(default)]
    pub turn: Option<u64>,
    /// The turn that it's part of, also when that is over.
    #[json(default)]
    pub asker: Option<u64>,
    /// Files that it may quote. When one is erased, nobody hears any more what it said.
    #[json(default, skip_serializing_if = "Vec::is_empty")]
    pub of: Vec<String>,
    #[json(default)]
    pub hidden: bool,
    /// The person did something in an app that led to it, or a turn of theirs did that is over. An app that works by itself never bothers anyone.
    #[json(default)]
    pub wanted: bool,
    /// Bytes it takes to keep.
    #[json(skip)]
    pub(crate) size: usize,
}
impl Effect {
    /// What it's for, in words, as far as that is still known.
    pub fn what(&self) -> String {
        match &self.kind {
            EffectKind::Web(_) if self.hidden => "A request to the web".into(),
            EffectKind::Web(w) => w.describe(),
            EffectKind::Send { .. } if self.hidden => "A message".into(),
            EffectKind::Send { to, .. } => format!("The message to {to}"),
            EffectKind::Model { .. } => "A question to the model".into(),
            EffectKind::Power { .. } => "Turning off".into(),
            EffectKind::Update { .. } => "Asking for an update".into(),
        }
    }
}

impl Effect {
    /// The turn that waits for it.
    fn waiter(&self) -> Option<u64> {
        match self.by {
            Actor::Agent { turn } => Some(turn),
            _ => self.turn,
        }
    }
}

fn yes() -> bool {
    true
}

fn budget() -> u64 {
    BUDGET
}

fn system() -> Actor {
    Actor::System
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ToJson, FromJson)]
#[json(rename_all = "lowercase")]
pub enum Chat {
    User,
    Agent,
    System,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, ToJson, FromJson)]
pub struct ChatItem {
    pub at: u64,
    pub from: Chat,
    pub text: String,
    /// The request that this is about, if it's one.
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<u64>,
    /// The app whose news this is, or `THE_SYSTEM`. Each has only its latest here.
    #[json(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// How much news of that app this took the place of.
    #[json(default)]
    pub earlier: u64,
}

/// Something the person did directly, not by asking the agent.
#[derive(Clone, Debug, PartialEq, Eq, ToJson, FromJson)]
pub struct Act {
    pub at: u64,
    /// The events in which they did it. Whatever has one of these as its cause belongs to it.
    #[json(default)]
    events: Vec<u64>,
    pub what: String,
    /// What it changed in an app, and what the app then did.
    #[json(default, skip_serializing_if = "Vec::is_empty")]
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
#[derive(Clone, Debug, Default, PartialEq, Eq, ToJson, FromJson)]
pub struct Screen {
    pub open: Option<String>,
    /// Event count when a view was last opened, so the screen notices a reopen.
    pub opened_at: u64,
    /// When there is more than one thing on it. `open` is the one with the focus, and always in it.
    #[json(default, skip_serializing_if = "Option::is_none")]
    layout: Option<Layout>,
}

impl Screen {
    pub fn layout(&self) -> Layout {
        self.layout.clone().unwrap_or_else(|| Layout::one(self.open.clone()))
    }

    /// Whether this view is on it, with the focus or not.
    pub fn shows(&self, name: &str) -> bool {
        self.open.as_deref() == Some(name) || self.layout.as_ref().is_some_and(|l| l.has(Some(name)))
    }

    /// All views on it.
    pub fn views(&self) -> Vec<String> {
        self.layout().views().map(String::from).collect()
    }

    fn lay_out(&mut self, layout: Layout, open: Option<String>, events: u64) {
        if self.open != open {
            self.opened_at = events;
        }
        self.layout = Some(layout).filter(|l| l.is_split() && l.has(open.as_deref()));
        self.open = open;
    }

    /// Something opens or closes. For an app that does that by itself, it's in the pane of that app,
    /// and what has the focus keeps it.
    fn put(&mut self, new: Option<String>, by: &Actor, events: u64) {
        let its = match by {
            Actor::View { name } | Actor::Press { view: name } if self.shows(name) => Some(name.clone()),
            _ => self.open.clone(),
        };
        let layout = self.layout().put(its.as_deref(), new.clone());
        if its == self.open || matches!(by, Actor::Press { .. }) {
            self.lay_out(layout, new, events);
            // Also if it was open already.
            self.opened_at = events;
        } else {
            self.lay_out(layout, self.open.clone(), events);
        }
    }
}

#[derive(Clone, Debug, PartialEq, ToJson, FromJson)]
#[json(default)]
pub struct State {
    pub boots: u32,
    /// Time of the last event.
    pub now: u64,
    pub events: u64,
    /// The last event that may change what a screen shows. That an app goes on watching for news doesn't.
    pub showed: u64,
    next_id: u64,
    pub files: BTreeMap<String, File>,
    pub timers: BTreeMap<u64, Timer>,
    /// Shared, so that a copy of the state costs little.
    pub views: BTreeMap<String, Rc<View>>,
    pub screens: BTreeMap<u64, Screen>,
    /// Where the person last did something.
    pub last_screen: u64,
    /// The event with which they last did something. It's the cause of all that this led to.
    pressed: u64,
    /// Only in old snapshots: what the only screen showed.
    #[json(skip_serializing_if = "Option::is_none")]
    open_view: Option<String>,
    pub theme: String,
    /// What each request may cost, in millionths of a dollar.
    #[json(default = "budget")]
    pub budget: u64,
    /// While someone new is shown around: what comes next.
    pub tour: Option<Tour>,
    /// Our address, while there is a network.
    pub network: Option<String>,
    /// What is known about versions of the system, if the computer that runs this one can update it.
    pub versions: Option<Versions>,
    /// Someone asked for the newest one, and it isn't clear yet what comes of that.
    pub updating: bool,
    pub turns: BTreeMap<u64, Turn>,
    pub effects: BTreeMap<u64, Effect>,
    pub chat: VecDeque<ChatItem>,
    /// Summaries of the latest events, for the on-screen log.
    pub recent: VecDeque<String>,
    /// Which event each of them was.
    #[json(default)]
    pub recent_at: VecDeque<u64>,
    /// The latest of what is worth telling people.
    #[json(default)]
    pub diary: VecDeque<Told>,
    /// How often each app has ticked since anything else happened.
    #[json(default)]
    ticks: BTreeMap<String, u64>,
    #[json(default)]
    pub signals: VecDeque<Signal>,
    /// The latest turns that are over.
    #[json(default)]
    pub finished: VecDeque<Finished>,
    /// Files that are being erased from history, and since which event.
    #[json(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub erasing: BTreeMap<String, u64>,
    /// The latest things the person did directly, for the agent to know about.
    #[json(default)]
    pub acts: VecDeque<Act>,
    /// The app that the last act was a key in, while the agent did nothing since.
    #[json(default)]
    typing: Option<String>,
    /// Bytes of files and views.
    #[json(skip)]
    bytes: usize,
    /// The same for timers.
    #[json(skip)]
    pub(crate) timer_bytes: usize,
    /// Of the first, what can make way.
    #[json(skip)]
    fetched_bytes: usize,
}

impl Default for State {
    fn default() -> Self {
        State {
            boots: 0,
            now: 0,
            events: 0,
            showed: 0,
            next_id: 1,
            files: BTreeMap::new(),
            timers: BTreeMap::new(),
            views: BTreeMap::new(),
            screens: BTreeMap::from([(0, Screen::default())]),
            last_screen: 0,
            pressed: 0,
            open_view: None,
            // Every disk says which theme it has, so this is only for new machines.
            theme: "light".into(),
            budget: BUDGET,
            tour: None,
            network: None,
            versions: None,
            updating: false,
            turns: BTreeMap::new(),
            effects: BTreeMap::new(),
            chat: VecDeque::new(),
            recent: VecDeque::new(),
            recent_at: VecDeque::new(),
            diary: VecDeque::new(),
            ticks: BTreeMap::new(),
            signals: VecDeque::new(),
            finished: VecDeque::new(),
            erasing: BTreeMap::new(),
            acts: VecDeque::new(),
            typing: None,
            bytes: 0,
            timer_bytes: 0,
            fetched_bytes: 0,
        }
    }
}

impl State {
    pub fn next_id(&self) -> u64 {
        self.next_id
    }

    /// Bytes of all that can grow, for enforcing the storage budget.
    pub fn stored_bytes(&self) -> usize {
        let moving = self.effects.values().map(|e| e.size).sum::<usize>() + self.effects.len().saturating_sub(EFFECTS_AT_ONCE) * SMALL_REQUEST;
        let turns = self.turns.len().saturating_sub(TURNS_AT_ONCE) * WAITING_TURN;
        self.bytes + self.timer_bytes + moving + turns + self.erasing.len().saturating_sub(FEW_TO_ERASE) * ERASING
    }

    /// What one more effect adds to that, and one more request to the agent.
    pub(crate) fn effect_size(&self, kind: &EffectKind, of: &[String]) -> usize {
        request_size(kind, of) + if self.effects.len() < EFFECTS_AT_ONCE { 0 } else { SMALL_REQUEST }
    }
    pub(crate) fn turn_size(&self) -> usize {
        if self.turns.len() < TURNS_AT_ONCE { 0 } else { WAITING_TURN }
    }

    /// What one more file to erase adds to that.
    pub(crate) fn erase_size(&self) -> usize {
        if self.erasing.len() < FEW_TO_ERASE { 0 } else { ERASING }
    }

    /// Those that can't make way for something else.
    pub(crate) fn kept_bytes(&self) -> usize {
        self.stored_bytes() - self.fetched_bytes
    }

    /// Bytes of a file that can't make way for something else.
    pub(crate) fn kept_file(&self, path: &str) -> usize {
        self.files.get(path).filter(|f| !f.fetched).map_or(0, |f| file_size(path.len(), f.content.len(), &f.of))
    }

    /// Bytes of a view that make way for a new version of it. Where its maps are stays.
    pub(crate) fn kept_view(&self, name: &str) -> usize {
        self.views.get(name).map_or(0, |v| v.size - v.maps_size())
    }

    /// Long answers from the web that nobody asked to keep.
    pub(crate) fn fetched(&self) -> impl Iterator<Item = (&String, &File)> {
        self.files.iter().filter(|(_, f)| matches!(f, File { fetched: true, .. }))
    }

    fn set_file(&mut self, path: &str, file: Option<File>) {
        let size = |f: &File| file_size(path.len(), f.content.len(), &f.of);
        let can_go = |f: &File| if f.fetched { size(f) } else { 0 };
        file.iter().for_each(|f| counted(&(path, f), size(f)));
        self.bytes += file.as_ref().map_or(0, size);
        self.fetched_bytes += file.as_ref().map_or(0, can_go);
        let old = match file {
            Some(f) => self.files.insert(path.into(), f),
            None => self.files.remove(path),
        };
        self.bytes -= old.as_ref().map_or(0, size);
        self.fetched_bytes -= old.as_ref().map_or(0, can_go);
    }

    /// Requests that the agent began to work on. The others have seen nothing yet.
    fn asked(&mut self) -> impl Iterator<Item = &mut Turn> {
        self.turns.values_mut().filter(|t| t.steps > 0)
    }

    /// Gives back the one that was there.
    fn set_timer(&mut self, id: u64, timer: Option<Timer>) -> Option<Timer> {
        self.timer_bytes += timer.as_ref().map_or(0, |t| timer_size(&t.label));
        let old = match timer {
            Some(t) => self.timers.insert(id, t),
            None => self.timers.remove(&id),
        };
        self.timer_bytes -= old.as_ref().map_or(0, |t| timer_size(&t.label));
        old
    }

    fn set_view(&mut self, name: &str, view: Option<View>) {
        view.iter().for_each(|v| counted(&(name, v), v.size));
        self.bytes += view.as_ref().map_or(0, |v| v.size);
        let old = match view {
            Some(v) => self.views.insert(name.into(), Rc::new(v)),
            None => self.views.remove(name),
        };
        self.bytes -= old.map_or(0, |v| v.size);
    }

    fn change_view(&mut self, name: &str, change: impl FnOnce(&mut View)) {
        if let Some(v) = self.views.get_mut(name) {
            let v = Rc::make_mut(v);
            self.bytes -= v.size;
            change(v);
            counted(&(name, &*v), v.size);
            self.bytes += v.size;
        }
    }

    /// Bring a snapshot from an older version up to date, or a copy that came from elsewhere.
    pub fn modernize(&mut self) {
        if let Some(name) = self.open_view.take() {
            self.screens.insert(0, Screen { open: Some(name), opened_at: self.events, layout: None });
        }
        for s in self.screens.values_mut() {
            let holds = |l: &Layout| l.is_split() && l.has(s.open.as_deref());
            s.layout = s.layout.take().filter(holds);
        }
        for v in self.views.values_mut() {
            let v = Rc::make_mut(v);
            if !v.data.is_null() {
                v.vars = old_data(&core::mem::take(&mut v.data));
            }
            v.measure();
        }
        self.effects.values_mut().for_each(|e| e.size = request_size(&e.kind, &e.of));
        // One from before they had a root is its own.
        self.turns.iter_mut().filter(|(_, t)| t.root == 0).for_each(|(id, t)| t.root = *id);
        self.timer_bytes = self.timers.values().map(|t| timer_size(&t.label)).sum();
        let size = |(p, f): (&String, &File)| file_size(p.len(), f.content.len(), &f.of);
        self.fetched_bytes = self.fetched().map(size).sum();
        self.bytes = self.files.iter().map(size).sum::<usize>() + self.views.values().map(|v| v.size).sum::<usize>();
        let first = self.events.saturating_add(1) - (self.recent.len() as u64).min(self.events);
        if self.recent_at.len() != self.recent.len() {
            self.recent_at = (0..self.recent.len() as u64).map(|i| first.saturating_add(i)).collect();
        }
        if self.diary.is_empty() {
            self.diary = diary::from_lines(self);
        }
    }

    /// The files, with those that changed last first when there are many. The model sees how
    /// the first `PREVIEWED` of them begin.
    pub(crate) fn latest_files(&self) -> Vec<(&String, &File)> {
        let mut files: Vec<_> = self.files.iter().collect();
        if files.len() > PREVIEWED {
            files.sort_by_key(|(_, f)| core::cmp::Reverse(f.changed));
        }
        files
    }

    /// The view that is open on a screen.
    pub fn open_on(&self, screen: u64) -> Option<&str> {
        self.screens.get(&screen)?.open.as_deref()
    }

    /// What is beside what on a screen.
    pub fn layout_on(&self, screen: u64) -> Layout {
        self.screens.get(&screen).map_or(Layout::one(None), Screen::layout)
    }

    /// This screen if it's still there, or else the one that the person used last.
    pub fn place(&self, screen: u64) -> u64 {
        let there = |s: &u64| self.screens.contains_key(s);
        [screen, self.last_screen].into_iter().find(there).or(self.screens.keys().next().copied()).unwrap_or(0)
    }

    /// The files and views that would change if everything went from how it is
    /// `now` to this. What is being erased doesn't come back.
    pub fn differs(&self, now: &State) -> (Vec<String>, Vec<String>) {
        let content = |s: &State, p: &String| s.files.get(p).map(|f| f.content.clone());
        let files: BTreeSet<&String> = self.files.keys().chain(now.files.keys()).collect();
        let files = files.into_iter().filter(|p| !now.erasing.contains_key(*p) && content(self, p) != content(now, p));
        let views: BTreeSet<&String> = self.views.keys().chain(now.views.keys()).collect();
        let views = views.into_iter().filter(|n| match (self.views.get(*n), now.views.get(*n)) {
            (Some(a), Some(b)) => a.code != b.code || a.vars != b.vars || a.tree != b.tree,
            _ => true,
        });
        (files.cloned().collect(), views.cloned().collect())
    }

    /// Summaries of what happened after event number `since`. Ticks in a row are one.
    pub fn news(&self, since: u64) -> impl Iterator<Item = (u64, &str)> {
        self.recent_at.iter().copied().zip(self.recent.iter().map(String::as_str)).filter(move |(n, _)| *n > since)
    }

    /// `first` is the number of the event, or of the first tick in it.
    fn note(&mut self, ev: &Event, first: u64) {
        // What an app watches can change several times a second, and would leave room for nothing else.
        let watches = |id: &u64| self.effects.get(id).is_some_and(|e| e.kind.watches());
        if match &ev.body {
            Body::EffectRequested { effect, .. } => effect.watches(),
            Body::EffectStarted { id, .. } | Body::EffectRetry { id, .. } | Body::EffectFinished { id, .. } | Body::EffectResolved { id, .. } => watches(id),
            Body::AppRan { input: Input::Event(e), .. } => e["watch"] == true,
            _ => false,
        } {
            return;
        }
        self.diary.extend(diary::told(ev));
        while self.diary.len() > DIARY_KEPT {
            self.diary.pop_front();
        }
        let mut line = summary(ev, Some(self));
        if let Body::AppRan { name, input: Input::Tick, times, .. } = &ev.body {
            let apps = self.ticks.len();
            let count = self.ticks.entry(name.clone()).or_default();
            let again = *count > 0;
            *count = count.saturating_add(*times);
            // Of several apps at once, each has its own line.
            let old = self.recent.iter_mut().rev().take(apps).find(|l| again && l.starts_with(&line));
            if *count > 1 {
                line.push_str(&format!(" {count} times"));
            }
            if let Some(l) = old {
                *l = line;
                return;
            }
        } else {
            self.ticks.clear();
        }
        self.recent.push_back(line);
        self.recent_at.push_back(first);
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
            Body::TurnStarted { .. } | Body::TurnEnded { .. } | Body::CommandRejected { .. } | Body::Tour { .. } => return,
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
        // Pulling a map along takes many steps, and only where it ends matters.
        if let (Body::MapMoved { name, map, .. }, Some(last)) = (&ev.body, self.acts.back_mut()) {
            let same = |what: &str| what.split_once(" moved to ").map(|w| w.0) == Some(&*format!("{name}: {}", if map == "map" { "the map" } else { map }));
            if same(&last.what) && last.changed.is_empty() {
                (last.at, last.what) = (ev.at, what);
                last.events = [self.events].into();
                return;
            }
        }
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
            Body::EffectRequested { effect, of, .. } => format!("asked to {}", wanted(effect, of)),
            Body::EffectFinished { id, .. } | Body::EffectResolved { id, .. } => {
                format!("{}: {}", describe(body, Some(self)), self.effects.get(id).map_or(String::new(), |e| wanted(&e.kind, &e.of)))
            }
            body => describe(body, Some(self)),
        }
    }

    fn signal(&mut self, event: Value) {
        self.signals.push_back(Signal { n: self.events, event });
        while self.signals.len() > SIGNALS_KEPT {
            self.signals.pop_front();
        }
    }

    fn say(&mut self, from: Chat, mut text: String) {
        if from == Chat::Error {
            text = kept(&text, ERROR_KEPT);
            self.signal(json!({"type": "failed", "text": text}));
        }
        self.put_in_chat(None, from, text);
    }

    fn put_in_chat(&mut self, turn: Option<u64>, from: Chat, text: String) {
        self.add_to_chat(ChatItem { at: self.now, from, text, turn, app: None, earlier: 0 });
    }

    fn add_to_chat(&mut self, item: ChatItem) {
        self.chat.push_back(item);
        while self.chat.len() > CHAT_KEPT {
            self.chat.pop_front();
        }
    }

    /// An app has news. That takes the place of what it said before, because the app itself shows
    /// all of it. An app that says a lot would otherwise push out what people and agents said.
    fn hear_of(&mut self, app: &str, text: &str) {
        let text = format!("{app}: {text}");
        let whose = app.len() + 2;
        let mut earlier = 0u64;
        self.chat.retain(|c| {
            // Older versions kept all of it, and only its first words say whose it is.
            let theirs = c.app.as_deref() == Some(app) || c.app.is_none() && c.from == Chat::System && c.text.starts_with(&text[..whose]);
            if theirs {
                earlier = earlier.saturating_add(c.earlier).saturating_add(1);
            }
            !theirs
        });
        self.add_to_chat(ChatItem { at: self.now, from: Chat::System, text, turn: None, app: Some(app.into()), earlier });
    }

    /// Say something about the system itself. That takes the place of what it said before, as with an app.
    fn announce(&mut self, text: String) {
        self.chat.retain(|c| c.app.as_deref() != Some(THE_SYSTEM));
        self.add_to_chat(ChatItem { at: self.now, from: Chat::System, text, turn: None, app: Some(THE_SYSTEM.into()), earlier: 0 });
    }

    fn hear_of_versions(&mut self, versions: Option<Versions>, heard: Option<Heard>) {
        const READY: &str = "An update is ready. Home says what's new.";
        let says = match (&versions, heard) {
            (Some(v), Some(Heard::Updated)) => Some(v.now.arrived()),
            (Some(v), Some(Heard::Failed)) => Some(format!("The update didn't work, so everything stayed as it was. {}.", v.trouble())),
            (Some(_), Some(Heard::Newest)) => Some("This is the newest version.".into()),
            _ => None,
        };
        // Whoever asked for one has their answer. If a power cut kept us from hearing that it was asked for, it's not asked again.
        let asked = self.updating;
        if says.is_some() || versions.is_none() {
            self.updating = false;
            let asking: Vec<_> = self.effects.iter().filter(|(_, e)| matches!(e.kind, EffectKind::Update { .. })).map(|(id, e)| (*id, e.by.clone())).collect();
            for (id, by) in asking {
                self.effects.remove(&id);
                if let Actor::Agent { turn } = by {
                    let text = says.clone().unwrap_or_else(|| "The system can't update itself any more.".into());
                    self.feed(turn, Feedback { text, ..Default::default() });
                }
            }
        }
        if versions.is_none() || heard == Some(Heard::Withdrawn) {
            // That isn't true any more.
            self.chat.retain(|c| c.app.as_deref() != Some(THE_SYSTEM) || c.text != READY);
        }
        self.versions = versions;
        match (says, heard) {
            // Nobody has to know that it looked by itself.
            (Some(_), Some(Heard::Newest)) if !asked => {}
            (Some(says), _) => self.announce(says),
            (_, Some(Heard::Ready)) if !asked => self.announce(READY.into()),
            _ => {}
        }
    }

    /// Fold one event in. Never fails: whatever is in the log already happened,
    /// and a copy of the machine hears of events from elsewhere, with any number in them.
    pub fn apply(&mut self, ev: &Event) {
        self.now = self.now.max(ev.at);
        let first = self.events.saturating_add(1);
        self.events = self.events.saturating_add(ev.count());
        let watches = |id: &u64| self.effects.get(id).is_some_and(|e| e.kind.watches());
        if !matches!(&ev.body, Body::EffectStarted { id, .. } | Body::EffectRetry { id, .. } if watches(id)) {
            self.showed = self.events;
        }
        self.note(ev, first);
        self.witness(ev);
        if let Some(turn) = ev.for_turn() {
            self.remember(turn, &ev.body);
        }
        if matches!(ev.by, Actor::User | Actor::Press { .. }) {
            self.last_screen = ev.screen;
            self.pressed = ev.cause.unwrap_or(first);
        }
        let mut used = |id: u64| self.next_id = self.next_id.max(id.saturating_add(1));
        self.tour = self.tour.map(|t| t.after(ev));
        match &ev.body {
            Body::Booted => {
                self.boots = self.boots.saturating_add(1);
                self.network = None;
                self.recover_effects();
            }
            Body::TurnStarted { id, prompt } => {
                used(*id);
                // One that a turn starts is wanted as much as that turn is.
                let by = ev.for_turn().and_then(|t| self.turns.get(&t));
                let wanted = by.map_or(ev.cause.unwrap_or(first) == self.pressed, |t| t.wanted);
                let over = ev.for_turn().and_then(|t| self.finished.iter().find(|f| f.turn == t && f.root > 0));
                let paid = by.map(|t| (t.root, t.spent)).or(over.map(|f| (f.root, f.spent)));
                let (root, spent) = paid.unwrap_or((*id, 0));
                let turn = Turn { prompt: prompt.clone(), steps: 0, feedback: Vec::new(), gone: 0, plan: String::new(), screen: ev.screen, first, did: Did::default(), asked: 0, forgot: Vec::new(), seen: Vec::new(), spent, root, wanted };
                self.turns.insert(*id, turn);
                self.put_in_chat(Some(*id), Chat::User, prompt.clone());
            }
            Body::AgentSaid { turn, text } => self.put_in_chat(Some(*turn), Chat::Agent, text.clone()),
            Body::TurnFeedback { turn, text, did, of } => {
                self.feed(*turn, Feedback { did: did.clone(), text: text.clone(), of: of.clone() })
            }
            Body::TurnPlanned { turn, text } => {
                if let Some(t) = self.turns.get_mut(turn) {
                    t.plan = text.clone();
                }
            }
            Body::TurnEnded { turn, error } => {
                if let Some(t) = self.turns.remove(turn) {
                    if t.wanted && error.is_none() {
                        // It's done, and the person still wants what it asked for last.
                        self.effects.values_mut().filter(|e| e.waiter() == Some(*turn)).for_each(|e| e.wanted = true);
                    }
                    self.finished.push_back(Finished { turn: *turn, first: t.first, last: first, did: t.did, spent: t.spent, root: t.root });
                    while self.finished.len() > FINISHED_KEPT {
                        self.finished.pop_front();
                    }
                    let mut kept = 0;
                    for f in self.finished.iter_mut().rev() {
                        kept += f.did.changed.len();
                        if kept > UNDO_KEPT_OVER {
                            f.did.more |= !f.did.changed.is_empty();
                            f.did.changed.clear();
                        }
                    }
                }
                self.effects.retain(|_, e| e.kind != EffectKind::Model { turn: *turn });
                if let Some(e) = error {
                    // The chat says why. Apps don't hear it, because the model's service may
                    // repeat what it was asked, and that had what the agent read.
                    self.signal(json!({"type": "failed", "text": "A request to the agent failed."}));
                    self.put_in_chat(Some(*turn), Chat::Error, e.clone());
                }
            }
            Body::FileWritten { path, content, fetched, of } => {
                self.set_file(path, Some(File { content: content.as_str().into(), changed: ev.at, event: self.events, fetched: *fetched, of: of.clone() }));
                self.signal(json!({"type": "file", "path": path}));
            }
            Body::FileEdited { path, start, end, text } => {
                let old = self.files.get(path).map_or("", |f| &*f.content);
                let content = match (old.get(..*start), old.get(*end..)) {
                    (Some(a), Some(b)) => [a, text, b].concat(),
                    // While a file is being erased, what was edited can be gone already.
                    _ => old.into(),
                };
                self.set_file(path, Some(File { content: content.into(), changed: ev.at, event: self.events, fetched: false, of: Vec::new() }));
                self.signal(json!({"type": "file", "path": path}));
            }
            Body::FileDeleted { path } => {
                self.set_file(path, None);
                // Nobody can tell from the files that there was one with this name.
                self.asked().for_each(|t| remember(&mut t.seen, path));
                self.signal(json!({"type": "file", "path": path}));
            }
            Body::TimerSet { id, due, label } => {
                used(*id);
                self.set_timer(*id, Some(Timer { due: *due, label: label.clone() }));
            }
            Body::TimerCancelled { id } => {
                self.set_timer(*id, None);
            }
            Body::TimerFired { id } => {
                if let Some(t) = self.set_timer(*id, None) {
                    self.signal(json!({"type": "timer", "label": cut(&t.label, LABEL_TOLD)}));
                    self.say(Chat::System, format!("Timer finished: {}", cut(&t.label, ERROR_KEPT)));
                }
            }
            Body::ViewSaved { name, tree, code, vars, data, source } => {
                let mut view = View {
                    tree: tree.clone(),
                    by: ev.by.clone(),
                    code: code.clone(),
                    source: source.clone(),
                    vars: if vars.is_null() { old_data(data) } else { vars.clone() },
                    born: ev.at,
                    error: None,
                    heard: self.events,
                    busy_until: 0,
                    touched: 0,
                    event: self.events,
                    ticked: ev.at,
                    offered: self.views.get(name).map_or(0, |v| v.offered),
                    newer: self.views.get(name).is_some_and(|v| v.newer),
                    size: 0,
                    maps: self.views.get(name).map(|v| v.maps.clone()).unwrap_or_default(),
                    data: Value::Null,
                };
                view.measure();
                self.set_view(name, Some(view));
            }
            Body::ViewDataChanged { name, data } => {
                let events = self.events;
                self.change_view(name, |v| {
                    v.event = events;
                    v.vars = old_data(data);
                    v.measure();
                });
            }
            Body::AppRan { name, input, changes, heard, gave, .. } => {
                let events = self.events;
                let used = match (ev.for_turn(), input) {
                    // An agent that only asks an app something leaves it as it was.
                    (Some(_), _) => !changes.is_empty(),
                    (None, Input::Tick) => false,
                    (None, Input::Event(_)) => heard.is_none() && !changes.is_empty() && self.asked_before(name, ev.cause),
                    // Also when another app does it, because a person may have pressed something there.
                    _ => true,
                };
                self.change_view(name, |v| {
                    if used {
                        v.event = events;
                    }
                    if *input == Input::Tick {
                        v.ticked = ev.at;
                    }
                    if !changes.is_empty() {
                        fos_app::apply(&mut v.vars, changes);
                        v.measure();
                    }
                    v.heard = heard.unwrap_or(v.heard);
                    if *gave > 0 {
                        v.busy_until = v.busy_until.max(ev.at).saturating_add(APP_REGAIN_MS.saturating_mul(*gave));
                    }
                });
            }
            Body::AppChanged { name, changes } => {
                let events = self.events;
                self.change_view(name, |v| {
                    v.event = events;
                    fos_app::apply(&mut v.vars, changes);
                    v.measure();
                });
            }
            Body::AppFailed { name, error, .. } => {
                self.change_view(name, |v| v.error = Some(kept(error, STOPPED_KEPT)));
            }
            Body::AppRestarted { name, vars } => {
                let events = self.events;
                self.change_view(name, |v| {
                    (v.vars, v.born, v.error, v.heard, v.busy_until) = (vars.clone(), ev.at, None, events, 0);
                    v.event = events;
                    v.ticked = ev.at;
                    v.measure();
                });
            }
            Body::AppOffered { name, version, newer } => self.change_view(name, |v| (v.offered, v.newer) = (*version, *newer)),
            Body::ViewOpened { name } => {
                self.screens.entry(ev.screen).or_default().put(Some(name.clone()), &ev.by, self.events);
                self.signal(json!({"type": "open", "name": name}));
            }
            Body::Noticed { text } => match &ev.by {
                Actor::View { name } | Actor::Press { view: name } => self.hear_of(name, text),
                _ => self.say(Chat::System, text.clone()),
            },
            Body::ViewClosed => {
                self.screens.entry(ev.screen).or_default().put(None, &ev.by, self.events);
            }
            Body::LaidOut { layout, open } => {
                let screen = self.screens.entry(ev.screen).or_default();
                let new: Vec<String> = layout.views().filter(|v| !screen.shows(v)).map(String::from).collect();
                screen.lay_out(layout.clone(), open.clone(), self.events);
                new.into_iter().for_each(|name| self.signal(json!({"type": "open", "name": name})));
            }
            Body::ScreenOpened => {
                self.screens.entry(ev.screen).or_default();
            }
            Body::ScreenClosed => {
                self.screens.remove(&ev.screen);
            }
            Body::ViewDeleted { name } => {
                self.set_view(name, None);
                let events = self.events;
                for s in self.screens.values_mut().filter(|s| s.shows(name)) {
                    // Its pane closes, unless there is no other.
                    let left = s.layout().without(Some(name)).unwrap_or_else(|| Layout::one(None));
                    let open = s.open.clone().filter(|o| o != name || s.layout.is_none());
                    let first = || left.leaves()[0].map(String::from);
                    let open = if left.has(open.as_deref()) { open } else { first() };
                    s.lay_out(left, open, events);
                }
            }
            Body::MapMoved { name, map, to, home } => {
                self.change_view(name, |v| {
                    // The names of maps that are gone don't pile up.
                    if v.maps.len() >= MAPS_KEPT && !v.maps.contains_key(map) {
                        v.maps.clear();
                    }
                    v.maps.insert(map.clone(), (*to, *home));
                    v.measure();
                });
                self.signal(json!({"type": "map", "name": name, "map": map, "center": to.center, "zoom": to.zoom}));
            }
            Body::ThemeChanged { name } => {
                self.theme = name.clone();
                self.signal(json!({"type": "theme", "name": name}));
            }
            Body::BudgetChanged { millionths } => self.budget = *millionths,
            Body::Spent { turn, millionths } => {
                let root = self.turns.get(turn).map(|t| t.root);
                let turns = self.turns.values_mut().map(|t| (t.root, &mut t.spent));
                let all = turns.chain(self.finished.iter_mut().map(|f| (f.root, &mut f.spent)));
                all.filter(|(r, _)| Some(*r) == root).for_each(|(_, spent)| *spent = spent.saturating_add(*millionths));
            }
            Body::Tour { on } => {
                let before = core::mem::replace(&mut self.tour, on.then_some(Tour::Ask));
                if !on && before == Some(Tour::Look) {
                    self.say(Chat::Agent, crate::tour::goodbye());
                }
            }
            Body::NetworkChanged { address } => {
                self.network = address.clone();
                self.signal(json!({"type": "network", "online": address.is_some()}));
            }
            Body::VersionsChanged { versions, heard } => self.hear_of_versions(versions.clone(), *heard),
            Body::CommandRejected { reason, .. } => {
                if matches!(ev.by, Actor::User | Actor::Press { .. } | Actor::View { .. }) {
                    self.say(Chat::Error, reason.clone());
                }
            }
            Body::EffectRequested { id, effect, turn, of } => {
                used(*id);
                if let EffectKind::Model { turn } = effect {
                    if let Some(t) = self.turns.get_mut(turn) {
                        t.steps = t.steps.saturating_add(1);
                        t.forgot.clear();
                        t.asked = 0;
                    }
                }
                self.updating |= matches!(effect, EffectKind::Update { .. });
                let state = EffectState::Waiting { not_before: ev.at.saturating_add(if effect.watches() { WATCH_GAP_MS } else { 0 }) };
                let wanted = self.personal(turn.or(ev.for_turn()), ev.cause.unwrap_or(first));
                let mut e = Effect { by: ev.by.clone(), cause: ev.cause.unwrap_or(self.events), kind: effect.clone(), state, attempts: 0, turn: None, asker: ev.asker, wanted, of: of.clone(), hidden: false, size: request_size(effect, of) };
                // A script can read a file, erase it, and then use what it read.
                e.hidden = self.erasing.keys().any(|p| about(&e.of, p));
                self.effects.insert(*id, e);
                self.wait_for(*id, *turn);
            }
            Body::EffectStarted { id, saw } => {
                if let Some(EffectKind::Model { turn }) = self.effects.get(id).map(|e| &e.kind) {
                    // It gets to see how these begin.
                    let turn = *turn;
                    let shown: Vec<String> = self.latest_files().into_iter().take(PREVIEWED).flat_map(|(p, f)| f.of.iter().chain([p])).cloned().collect();
                    if let Some(t) = self.turns.get_mut(&turn) {
                        shown.iter().for_each(|p| remember(&mut t.seen, p));
                        saw.iter().for_each(|p| remember(&mut t.seen, p));
                    }
                }
                if let Some(e) = self.effects.get_mut(id) {
                    e.state = EffectState::Running { since: ev.at };
                    e.attempts = e.attempts.saturating_add(1);
                }
            }
            Body::EffectRetry { id, not_before, .. } => {
                if let Some(e) = self.effects.get_mut(id) {
                    // Whoever could watch this long wasn't failing, also when it only made way for others.
                    if matches!(e.state, EffectState::Running { since } if e.kind.watches() && ev.at >= since.saturating_add(WATCH_TURN_MS)) {
                        e.attempts = 1;
                    }
                    e.state = EffectState::Waiting { not_before: *not_before };
                }
            }
            Body::EffectFinished { id, result, .. } => self.finish(*id, result),
            Body::Rewound { time, what, back, turn, .. } => {
                for Back { name, view, event } in back {
                    self.bring_back(ev.for_turn(), *view, name, *event);
                }
                self.settle_undone(*turn);
                let what = what.as_deref().unwrap_or("Everything");
                self.say(Chat::System, format!("{what} is back as it was on {}.", date(*time)));
            }
            Body::EffectShared { id, turn } => {
                let wanted = self.personal(turn.or(ev.for_turn()), ev.cause.unwrap_or(first));
                if let Some(e) = self.effects.get_mut(id) {
                    e.asker = None;
                    e.wanted |= wanted;
                }
                self.wait_for(*id, *turn);
            }
            Body::UndoLost { turn, gone } => {
                if let Some(d) = self.did_mut(*turn) {
                    d.changed.retain(|c| !gone.iter().any(|g| (g.view, &g.name) == (c.view, &c.name)));
                    d.more = true;
                }
            }
            Body::EraseStarted { path } => {
                self.erasing.insert(path.clone(), self.events);
                // There will be nothing to bring back.
                let over = self.finished.iter_mut().map(|f| &mut f.did);
                over.chain(self.turns.values_mut().map(|t| &mut t.did)).for_each(|d| d.changed.retain(|c| c.view || c.name != *path));
                self.asked().for_each(|t| t.forget(path));
                // Nor does anyone need an answer that may repeat it.
                for made in self.made_from(path) {
                    self.set_file(&made, None);
                    self.asked().for_each(|t| t.forget(&made));
                }
                self.effects.values_mut().filter(|e| about(&e.of, path)).for_each(|e| e.hidden = true);
            }
            Body::Erased { path } => {
                self.erasing.remove(path);
                self.say(Chat::System, format!("{path} is erased from history too."));
            }
            Body::EffectResolved { id, again } => {
                if *again {
                    if let Some(e) = self.effects.get_mut(id) {
                        // What comes of it now is because of this.
                        e.cause = ev.cause.unwrap_or(self.events);
                        e.state = EffectState::Waiting { not_before: ev.at };
                    }
                } else if let Some(e) = self.effects.remove(id).filter(|e| matches!(e.state, EffectState::Waiting { .. })) {
                    // Whoever wanted it has their answer. If it's tried again, that isn't for them.
                    if let Some(t) = e.waiter().and_then(|t| self.turns.get_mut(&t)) {
                        t.wanted = false;
                    }
                    if self.pressed == e.cause {
                        self.pressed = 0;
                    }
                }
            }
        }
        if let (Some(turn), Body::AppChanged { name, .. } | Body::AppRan { name, .. } | Body::ViewSaved { name, .. }) = (ev.for_turn(), &ev.body) {
            let events = self.events;
            if self.turns.contains_key(&turn) {
                self.change_view(name, |v| v.touched = events);
            }
            self.settle_app(turn, name);
        }
    }

    /// This turn, if there is one, now waits for an effect. That always counts, or an app could
    /// keep it waiting forever.
    fn wait_for(&mut self, effect: u64, turn: Option<u64>) {
        let (Some(turn), Some(e)) = (turn, self.effects.get_mut(&effect)) else { return };
        e.turn = Some(turn);
        if let Some(t) = self.turns.get_mut(&turn) {
            t.asked = t.asked.saturating_add(1);
        }
    }

    /// Whether what an app now hears was asked for before a turn changed that app. Then it's
    /// someone else's, and undoing the turn would lose it.
    fn asked_before(&self, name: &str, cause: Option<u64>) -> bool {
        let now = self.changed_in(true, name);
        let all = self.finished.iter().map(|f| &f.did).chain(self.turns.values().map(|t| &t.did));
        let mut its = all.flat_map(|d| &d.changed).filter(|c| c.view && c.name == name && c.event == now && c.event != c.was);
        its.any(|c| cause.is_some_and(|n| n <= c.before))
    }

    /// Whether someone else has used an app since event `cause`, in which a turn asked it for
    /// something. Taking back the answer alone could leave what they did waiting for it.
    pub(crate) fn used_since(&self, name: &str, turn: u64, cause: u64) -> bool {
        let now = self.changed_in(true, name);
        let own = self.did(turn).and_then(|d| d.changed.iter().find(|c| c.view && c.name == name && c.event == now));
        // Whoever had it before the turn changed it again counts too.
        own.map_or(now, |c| c.was).is_some_and(|n| n > cause)
    }

    /// If all that a turn did in an app came to nothing, such as a sign that it's waiting
    /// for an answer, it's again what it was, and there's nothing to undo.
    fn settle_app(&mut self, turn: u64, name: &str) {
        let Some((vars, now)) = self.views.get(name).map(|v| (fingerprint(&v.vars), v.event)) else { return };
        let its = self.did_mut(turn).and_then(|d| d.changed.iter_mut().find(|c| c.view && c.name == name));
        if let Some(c) = its.filter(|c| c.vars == Some(vars) && c.event == Some(now) && !c.over) {
            c.event = c.was;
            if let Some(event) = c.was {
                self.change_view(name, |v| v.event = event);
            }
        }
    }

    /// Remember what an agent does, before it's applied.
    fn remember(&mut self, turn: u64, body: &Body) {
        let what = match body {
            Body::FileWritten { path, .. } | Body::FileEdited { path, .. } => format!("wrote {path}"),
            Body::FileDeleted { path } => format!("deleted {path}"),
            Body::ViewSaved { name, .. } if self.views.contains_key(name) => format!("changed {name}"),
            Body::ViewSaved { name, .. } => format!("made {name}"),
            Body::ViewDeleted { name } => format!("deleted {name}"),
            Body::AppChanged { name, .. } => format!("changed {name}"),
            Body::AppRan { name, .. } => format!("used {name}"),
            Body::AppRestarted { name, .. } => format!("restarted {name}"),
            Body::TimerSet { label, .. } => format!("set a timer: {label}"),
            Body::TimerCancelled { id } => match self.timers.get(id) {
                Some(t) => format!("stopped a timer: {}", t.label),
                None => return,
            },
            Body::ThemeChanged { name } => format!("switched to the {name} theme"),
            Body::EffectRequested { effect: EffectKind::Send { .. }, of, .. } if !of.is_empty() => "sent a message".into(),
            Body::EffectRequested { effect: EffectKind::Send { to, .. }, .. } => format!("sent a message to {to}"),
            Body::EraseStarted { path } => format!("erased {path}"),
            _ => return,
        };
        let changed = self.changes(turn, body);
        let Some(did) = self.did_mut(turn) else { return };
        if let Some(new) = changed {
            match did.changed.iter().position(|c| (c.view, &c.name) == (new.view, &new.name)) {
                Some(i) => did.changed[i] = new,
                None if did.changed.len() < UNDO_KEPT => did.changed.push(new),
                None => did.more = true,
            }
        }
        let what: String = what.chars().take(80).collect();
        if did.what.len() < DID_KEPT && !did.what.contains(&what) {
            did.what.push(what);
        }
    }

    /// The file or view that this event of a turn is about to change.
    fn changes(&self, turn: u64, body: &Body) -> Option<Changed> {
        let now = Some(self.events);
        let (view, name, event) = match body {
            Body::FileWritten { path, .. } | Body::FileEdited { path, .. } => (false, path, now),
            Body::FileDeleted { path } => (false, path, None),
            Body::ViewSaved { name, .. } | Body::AppChanged { name, .. } | Body::AppRestarted { name, .. } => (true, name, now),
            Body::AppRan { name, changes, .. } if !changes.is_empty() => (true, name, now),
            Body::ViewDeleted { name } => (true, name, None),
            _ => return None,
        };
        let known = self.did(turn)?.changed.iter().find(|c| (c.view, &c.name) == (view, name));
        let at = self.changed_in(view, name);
        let (before, was, vars) = match known {
            Some(c) if c.event == at && c.event != c.was && !c.over => (c.before, c.was, c.vars),
            _ => (self.events.saturating_sub(1), at, self.views.get(name).filter(|_| view).map(|v| fingerprint(&v.vars))),
        };
        // New code makes it something else, whatever its variables are.
        let vars = vars.filter(|_| matches!(body, Body::AppRan { .. } | Body::AppChanged { .. }));
        Some(Changed { name: name.clone(), view, before, was, event, over: false, vars })
    }

    /// This is what it was after an old event again, so it also belongs to whoever made it so.
    fn bring_back(&mut self, by: Option<u64>, view: bool, name: &str, event: u64) {
        let now = self.changed_in(view, name);
        if view {
            self.change_view(name, |v| v.event = event);
        } else if let Some(f) = self.files.get_mut(name) {
            f.event = event;
        }
        // Whoever brought it back can be undone too.
        let did = by.and_then(|turn| self.did_mut(turn));
        let its = did.and_then(|d| d.changed.iter_mut().find(|c| (c.view, c.name.as_str(), c.event) == (view, name, now)));
        if let Some(c) = its {
            c.event = Some(event);
        }
    }

    /// After an undo of `turn`, or after going back to a moment.
    fn settle_undone(&mut self, turn: Option<u64>) {
        let (files, views) = (&self.files, &self.views);
        let now = |c: &Changed| made_in(files, views, c.view, &c.name);
        let over = self.finished.iter_mut().map(|f| (f.turn, &mut f.did));
        for (id, did) in over.chain(self.turns.iter_mut().map(|(id, t)| (*id, &mut t.did))) {
            for c in &mut did.changed {
                if turn == Some(id) {
                    c.over |= now(c) == c.was;
                } else if turn.is_none_or(|t| id < t) && now(c) == c.event {
                    // It's there again. If that also went for later requests, an undo
                    // and the undo of that could go back and forth forever.
                    c.over = false;
                }
            }
        }
    }

    /// Files that may repeat what this one says. They go when it's erased.
    pub(crate) fn made_from(&self, path: &str) -> Vec<String> {
        self.files.iter().filter(|(_, f)| about(&f.of, path)).map(|(p, _)| p.clone()).collect()
    }

    /// The event that made a file or view what it is, if there is one.
    pub(crate) fn changed_in(&self, view: bool, name: &str) -> Option<u64> {
        made_in(&self.files, &self.views, view, name)
    }

    /// Whether this is still as the request left it, so that it can be undone.
    pub fn as_left(&self, c: &Changed) -> bool {
        !c.over && c.was != c.event && self.changed_in(c.view, &c.name) == c.event && (c.view || !self.erasing.contains_key(&c.name))
    }

    /// What a request has changed, also while it's still being worked on.
    pub fn did(&self, turn: u64) -> Option<&Did> {
        let over = || self.finished.iter().rev().find(|f| f.turn == turn).map(|f| &f.did);
        self.turns.get(&turn).map(|t| &t.did).or_else(over)
    }

    fn did_mut(&mut self, turn: u64) -> Option<&mut Did> {
        let over = self.finished.iter_mut().rev().find(|f| f.turn == turn).map(|f| &mut f.did);
        self.turns.get_mut(&turn).map(|t| &mut t.did).or(over)
    }

    /// Whether all that this request changed was undone, or is as it was before.
    pub fn undone(&self, turn: u64) -> bool {
        let as_before = |c: &Changed| c.over || c.was != c.event && self.changed_in(c.view, &c.name) == c.was;
        self.did(turn).is_some_and(|d| !d.changed.is_empty() && !d.more && d.changed.iter().all(as_before))
    }

    /// Whether there is something to undo in what this request changed.
    pub fn undoable(&self, turn: u64) -> bool {
        self.did(turn).is_some_and(|d| d.changed.iter().any(|c| self.as_left(c)))
    }

    /// Tell a turn how something it did turned out. All that it hears comes through here, so
    /// this also notes what it has seen with that.
    fn feed(&mut self, turn: u64, mut new: Feedback) {
        const MADE_WAY: &str = " (The rest made way for later results. Ask again if you need it.)";
        if let Some(t) = self.turns.get_mut(&turn) {
            new.text = whole_or_start(new.text);
            new.of.iter().for_each(|p| remember(&mut t.seen, p));
            let last = t.feedback.len();
            t.feedback.push(new);
            let size = |f: &Feedback| f.did.len() + f.text.len();
            let mut all: usize = t.feedback.iter().map(size).sum();
            for old in &mut t.feedback[..last] {
                if all > MAX_FEEDBACK && old.text.len() > 500 {
                    all -= old.text.len();
                    old.text = clip(&old.text) + MADE_WAY;
                    all += old.text.len();
                }
            }
            // Many short ones are too much as well. The last one always stays.
            let mut older = all - size(&t.feedback[last]);
            let mut gone = 0;
            while older > MAX_FEEDBACK {
                older -= size(&t.feedback[gone]);
                gone += 1;
            }
            t.feedback.drain(..gone);
            t.gone += gone as u64;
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
                self.feed(turn, Feedback { text: "The computer restarted.".into(), ..Default::default() });
            }
        }
        for id in lost {
            self.finish(id, &EffectResult::Unknown);
        }
    }

    fn finish(&mut self, id: u64, result: &EffectResult) {
        let Some(e) = self.effects.get_mut(&id) else { return };
        let what = match &e.kind {
            EffectKind::Send { .. } | EffectKind::Web(_) => e.what(),
            EffectKind::Update { .. } => {
                let by = e.by.clone();
                self.effects.remove(&id);
                self.updating &= matches!(result, EffectResult::Ok(_));
                let text = match result {
                    EffectResult::Ok(_) => "The computer that runs this one looks for the newest version, tests it if it hasn't yet, and then restarts this one with it. That can take from a few seconds to several minutes. The person hears how it ended.".into(),
                    EffectResult::Failed(why) => format!("The update couldn't be asked for: {why}"),
                    _ => "The update couldn't be asked for.".into(),
                };
                if !self.updating {
                    self.announce(text.clone());
                }
                if let Actor::Agent { turn } = by {
                    self.feed(turn, Feedback { text, ..Default::default() });
                }
                return;
            }
            _ => {
                self.effects.remove(&id);
                return;
            }
        };
        let (by, kind, mut of) = (e.by.clone(), e.kind.clone(), e.of.clone());
        // The app hears of it, and decides what is worth showing.
        if *result != EffectResult::Unknown && self.listener(id).is_some() {
            self.effects.remove(&id);
            return;
        }
        let Some(e) = self.effects.get_mut(&id) else { return };
        let sending = matches!(kind, EffectKind::Send { .. });
        // What people read says which website, and the agent gets the whole address.
        let whose = match &kind {
            EffectKind::Web(w) if !e.hidden => format!("Your request to {}", w.host()),
            _ => what.clone(),
        };
        let site = match &kind {
            EffectKind::Web(w) => w.host(),
            _ => "The other side",
        };
        let (from, short, full) = match result {
            EffectResult::Unknown if e.state == EffectState::Unknown => return,
            EffectResult::Unknown => {
                e.state = EffectState::Unknown;
                let end = "was interrupted. It may or may not have gone through.";
                (Chat::Error, format!("{whose} {end}"), format!("{what} {end}"))
            }
            EffectResult::Failed(why) => {
                (Chat::Error, format!("{whose} didn't go through: {why}"), format!("{what} didn't go through: {why}"))
            }
            EffectResult::Ok(text) if sending => (Chat::System, format!("{what} was sent"), format!("{what} was sent. {text}")),
            EffectResult::Ok(text) => (Chat::System, format!("{what}: {text}"), format!("{what}: {text}")),
            EffectResult::Answer { status, body, truncated } => {
                let (from, short) = answered(site, *status);
                let cut = if *truncated { " (only the start)" } else { "" };
                (from, short, format!("{what} answered {status}{cut}:\n{body}"))
            }
            EffectResult::Filed { status, path, truncated } => {
                let (from, short) = answered(site, *status);
                let content = self.files.get(path).map_or("", |f| &*f.content);
                (from, short, filed(&format!("{what} answered {status}"), path, content, *truncated))
            }
        };
        if *result != EffectResult::Unknown {
            self.effects.remove(&id);
        }
        let made = !of.is_empty();
        if let EffectResult::Filed { path, .. } = result {
            of.push(path.clone());
        }
        if let Actor::Agent { turn } = by {
            // The agent hears about its own requests and can speak for itself.
            if self.turns.contains_key(&turn) {
                self.feed(turn, Feedback { text: full, of, ..Default::default() });
                if !sending && *result != EffectResult::Unknown {
                    return;
                }
            }
        }
        if made && from == Chat::Error {
            // People see where it went. Apps don't, because it was made from a file.
            self.signal(json!({"type": "failed", "text": if sending { "A message didn't go through." } else { "A request to the web didn't go through." }}));
            self.put_in_chat(None, from, short);
        } else {
            self.say(from, short);
        }
    }

    /// Whether an app is still getting something for a turn, so that nobody knows yet what it will show.
    pub(crate) fn unseen(&self, turn: u64) -> bool {
        self.effects.values().any(|e| e.turn == Some(turn) && e.state != EffectState::Unknown)
    }

    /// Whether someone still waits for the answer to what was started. What made way for others asks again later.
    pub fn awaited(&self, id: u64) -> bool {
        self.effects.get(&id).is_some_and(|e| !(e.kind.watches() && matches!(e.state, EffectState::Waiting { .. })))
    }

    /// The app that wants to hear how a request ended.
    pub fn listener(&self, id: u64) -> Option<&str> {
        let e = self.effects.get(&id)?;
        match (&e.by, &e.kind) {
            (Actor::View { name }, EffectKind::Web(Web { tag: Some(_), .. })) => {
                self.views.get(name).filter(|v| v.is_app() && v.error.is_none()).map(|_| name.as_str())
            }
            _ => None,
        }
    }

    /// Whether what this event led to comes from something that the person did, and not from a turn.
    pub(crate) fn personal(&self, turn: Option<u64>, cause: u64) -> bool {
        turn.is_none() && cause == self.pressed
    }

    /// What waits to use this account, because the person or a turn of theirs wants it.
    pub fn wants<'a>(&'a self, account: &'a str) -> impl Iterator<Item = u64> + 'a {
        let its = move |e: &Effect| matches!(&e.kind, EffectKind::Web(w) if w.sign_in.as_deref() == Some(account));
        let there = |e: &Effect| !matches!(&e.by, Actor::View { name } if !self.views.contains_key(name));
        let wanted = |e: &Effect| e.wanted || e.waiter().and_then(|t| self.turns.get(&t)).is_some_and(|t| t.wanted);
        self.effects.iter().filter(move |(_, e)| wanted(e) && its(e) && there(e) && matches!(e.state, EffectState::Waiting { .. })).map(|(id, _)| *id)
    }

    /// Whether a turn is still waiting for something it started.
    pub fn busy(&self, id: u64) -> bool {
        self.effects.values().any(|e| match &e.kind {
            EffectKind::Model { turn } => *turn == id,
            _ => (e.by == Actor::Agent { turn: id } || e.turn == Some(id)) && e.state != EffectState::Unknown,
        })
    }
}

/// What a turn reads about a long answer that went to a file.
pub(crate) fn filed(what: &str, path: &str, content: &str, truncated: bool) -> String {
    let cut = if truncated { ", as far as there was room" } else { "" };
    let (start, all) = (content.chars().take(SHOWN).collect::<String>(), content.chars().count());
    let next = format!("(This is only the start. Read on with file.read from {SHOWN}, search it with file.find and its path, or let an app read it.)");
    format!("{what} with {all} characters. They are{cut} in {path}, which starts with:\n{start}\n{next}")
}

/// What people read about an answer from the web.
fn answered(site: &str, status: u16) -> (Chat, String) {
    let from = if (200..300).contains(&status) { Chat::System } else { Chat::Error };
    let short = match status {
        200..300 => format!("{site} answered."),
        401 | 403 => format!("{site} doesn't allow that ({status})."),
        404 | 410 => format!("{site} couldn't find that page ({status})."),
        429 => format!("{site} wants fewer requests. Try again later ({status})."),
        500.. => format!("{site} has a problem of its own ({status})."),
        _ => format!("{site} didn't accept that ({status})."),
    };
    (from, short)
}

/// An event in a line. The state before it says how large an edited file is now.
pub(crate) fn summary(ev: &Event, before: Option<&State>) -> String {
    let by = match &ev.by {
        Actor::User => "user".to_string(),
        Actor::Agent { turn } => format!("agent#{turn}"),
        Actor::Press { view } => format!("press:{view}"),
        Actor::View { name } => format!("view:{name}"),
        Actor::System => "system".to_string(),
    };
    let place = if ev.screen > 0 { format!(" on screen {}", ev.screen) } else { String::new() };
    format!("{by:<9} {}{place}", describe(&ev.body, before))
}

/// What an effect is for.
/// These lists stay when a file is erased, so they can't have what is made from one.
fn wanted(effect: &EffectKind, of: &[String]) -> String {
    match effect {
        EffectKind::Web(w) if !of.is_empty() => format!("{} something on the web", w.method),
        EffectKind::Send { .. } if !of.is_empty() => "send a message".into(),
        EffectKind::Model { .. } => "call the model".to_string(),
        EffectKind::Send { to, body } => clip(&format!("send to {to}: {body}")),
        EffectKind::Web(w) => clip(&w.describe()),
        EffectKind::Power { reboot } => if *reboot { "restart" } else { "shut down" }.to_string(),
        EffectKind::Update { .. } => "update the system".to_string(),
    }
}

pub(crate) fn describe(body: &Body, before: Option<&State>) -> String {
    match body {
        Body::Booted => "booted".to_string(),
        Body::TurnStarted { id, .. } => format!("turn {id} started"),
        Body::AgentSaid { .. } => "agent said something".to_string(),
        // This list stays when a file is erased, so it can't have what a result quotes.
        Body::TurnFeedback { of, .. } if !of.is_empty() => {
            let names = of.iter().take(3).map(|p| if p == ANY { "many files" } else if p.starts_with('#') { "something" } else { p }).collect::<Vec<_>>().join(", ");
            format!("result: about {names}{}", if of.len() > 3 { " and more" } else { "" })
        }
        // An agent gives commands in its own words, and it has seen files.
        Body::TurnFeedback { did, .. } if !did.is_empty() => "result of a command".to_string(),
        Body::TurnFeedback { text, .. } => format!("result: {}", clip(text)),
        Body::TurnPlanned { text, .. } => format!("plan: {}", clip(text)),
        Body::TurnEnded { turn, error: None } => format!("turn {turn} ended"),
        // The chat says why. This list stays when a file is erased, and an error may quote one.
        Body::TurnEnded { turn, error: Some(_) } => format!("turn {turn} failed"),
        Body::FileWritten { path, content, .. } => format!("wrote {path} ({} B)", content.len()),
        Body::FileEdited { path, start, end, text } => {
            match before.and_then(|s| s.files.get(path)) {
                Some(f) => format!("wrote {path} ({} B)", (f.content.len() + text.len()).saturating_add(*start).saturating_sub(*end)),
                None => format!("wrote {path}"),
            }
        }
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
        Body::AppOffered { name, newer: true, .. } => format!("there's a newer version of {name}"),
        Body::AppOffered { name, .. } => format!("{name} is the version that comes with the system"),
        Body::Noticed { text } => format!("said: {}", clip(text)),
        Body::ViewClosed => "view closed".to_string(),
        Body::ScreenOpened => "screen opened".to_string(),
        Body::ScreenClosed => "screen closed".to_string(),
        Body::ViewOpened { name } => format!("view {name} opened"),
        Body::LaidOut { layout, .. } => format!("laid out as {}", clip(&json!(layout).to_string())),
        Body::ViewDeleted { name } => format!("view {name} deleted"),
        Body::MapMoved { name, map, to, .. } => format!("{name}: {} moved to {}, {} at zoom {}", if map == "map" { "the map" } else { map }, to.center.0, to.center.1, to.zoom),
        Body::Tour { on: true } => "the tour started".to_string(),
        Body::Tour { on: false } => "the tour ended".to_string(),
        Body::ThemeChanged { name } => format!("theme {name}"),
        Body::BudgetChanged { millionths } => format!("each request may cost {}", dollars(*millionths)),
        Body::Spent { turn, millionths } => format!("a step of turn {turn} cost {millionths} millionths of a dollar"),
        Body::NetworkChanged { address: Some(a) } => format!("network up, address {a}"),
        Body::NetworkChanged { address: None } => "network down".to_string(),
        Body::VersionsChanged { versions: Some(v), heard } => match (heard, &v.ready) {
            (Some(Heard::Failed), _) => format!("the update failed: {}", clip(v.trouble())),
            (Some(Heard::Newest), _) => format!("version {} is the newest", v.now.name),
            (Some(Heard::Ready), Some(r)) => format!("version {} is ready", r.name),
            (Some(Heard::Withdrawn), _) => "no other version is ready any more".to_string(),
            _ => format!("runs version {}", v.now.name),
        },
        Body::VersionsChanged { versions: None, .. } => "versions are unknown".to_string(),
        Body::CommandRejected { reason, .. } => format!("rejected: {}", clip(reason)),
        Body::EffectRequested { id, effect, of, .. } => {
            let kind = match effect {
                EffectKind::Model { .. } => "model".to_string(),
                EffectKind::Send { .. } => "send".to_string(),
                EffectKind::Web(_) => wanted(effect, of),
                EffectKind::Power { .. } => "power".to_string(),
                EffectKind::Update { .. } => "update".to_string(),
            };
            format!("effect {id} requested: {kind}")
        }
        Body::EffectStarted { id, .. } => format!("effect {id} started"),
        Body::EffectRetry { id, .. } => format!("effect {id} will retry"),
        Body::EffectFinished { id, result, of } => {
            let r = match result {
                EffectResult::Ok(_) => "ok".to_string(),
                EffectResult::Answer { status, .. } | EffectResult::Filed { status, .. } => format!("answered {status}"),
                EffectResult::Failed(_) if !of.is_empty() => "failed".to_string(),
                EffectResult::Failed(why) => format!("failed, {}", clip(why)),
                EffectResult::Unknown => "outcome unknown".to_string(),
            };
            format!("effect {id} finished: {r}")
        }
        Body::Rewound { to, what, .. } => format!("{} went back to event {to}", what.as_deref().unwrap_or("everything")),
        Body::EffectShared { id, .. } => format!("effect {id} was asked for again"),
        Body::UndoLost { turn, .. } => format!("what was there before request {turn} isn't kept any more"),
        Body::EraseStarted { path } => format!("erasing {path} from history"),
        Body::Erased { path } => format!("erased {path} from history"),
        Body::EffectResolved { id, again } => {
            format!("effect {id} {}", if *again { "repeated" } else { "dropped" })
        }
    }
}

/// The names of the variables that changed.
pub(crate) fn changed(changes: &[fos_app::Change]) -> String {
    let mut names: Vec<&str> = changes.iter().filter_map(|c| c.at.first()?.as_str()).collect();
    names.dedup();
    if names.is_empty() { String::new() } else { clip(&format!(", changed {}", names.join(", "))) }
}

/// A time in words, such as "27 Dec 2026, 14:03 UTC".
pub fn date(at: u64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mins = at / 60_000;
    // Days since 1 March of the year 0, in eras of 400 years.
    let days = mins / 1440 + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let year = era * 400 + year + (month >= 10) as u64;
    let name = MONTHS[(month as usize + 2) % 12];
    format!("{} {name} {year}, {:02}:{:02} UTC", day - (153 * month + 2) / 5 + 1, mins / 60 % 24, mins % 60)
}

impl Feedback {
    /// Take out what quotes a file.
    pub(crate) fn forget(&mut self, path: &str) -> bool {
        forget_result(&mut self.did, &mut self.text, &self.of, path)
    }
}

/// Never leave anything out in silence. A bit more than a part of a file, because of what is said about it.
pub(crate) fn whole_or_start(mut text: String) -> String {
    text.retain(printable);
    let most = text.char_indices().nth(MOST_SHOWN + 1000).map_or(text.len(), |(at, _)| at).min(MAX_FEEDBACK);
    if text.len() > most {
        let all = text.chars().count();
        text.truncate(text.floor_char_boundary(most));
        text += &format!("\n(This is only the start: {} of {all} characters.)", text.chars().count());
    }
    text
}

/// What is left of a result that quoted a file.
const GONE: &str = "(this quoted a file that was erased)";

/// Say that a text is gone, if it isn't known yet. It never gets longer: history is
/// rewritten in place, and what doesn't fit there any more is lost with all around it.
pub(crate) fn gone(text: &mut String) -> bool {
    let all = [GONE, "(erased)", "-", ""];
    let found = !all.contains(&&**text);
    if found {
        *text = all.into_iter().find(|g| g.len() <= text.len()).unwrap_or("").into();
    }
    found
}

/// Take out what an answer said, since that may repeat what was asked.
pub(crate) fn forget_answer(result: &mut EffectResult) -> bool {
    match result {
        EffectResult::Ok(text) | EffectResult::Failed(text) | EffectResult::Answer { body: text, .. } => gone(text),
        // What it said is in the file, which goes too.
        EffectResult::Filed { .. } | EffectResult::Unknown => false,
    }
}

pub(crate) fn forget_result(did: &mut String, text: &mut String, of: &[String], path: &str) -> bool {
    // Old results don't say what they quote, and code may name a file that it never got to.
    if about(of, path) || names(did, path) {
        // That there was a command stays known, because the list of what happened says so.
        return gone(text) | gone(did);
    }
    forget(text, path)
}

/// Whether a command names a file, since what it wrote may be in it.
fn names(did: &str, path: &str) -> bool {
    // Inside JSON, and inside code inside JSON.
    let name = Value::from(path).to_string();
    let name = &name[1..name.len() - 1];
    let quote = |c: Option<char>| c.is_some_and(|c| "\"'`\\".contains(c));
    did.match_indices(name).any(|(at, _)| quote(did[..at].chars().next_back()) && quote(did[at + name.len()..].chars().next()))
}

/// Take what a file held out of the result of a command that quoted it, which
/// is how `file.read`, `history.read`, `file.find` and long answers from the web say it.
pub(crate) fn forget(text: &mut String, path: &str) -> bool {
    let first = text.lines().next().unwrap_or("");
    let read = first.strip_prefix(path).is_some_and(|l| {
        l.starts_with(" contains") || l.starts_with(" has \"") || l.starts_with(" at ") && l.contains(" contained")
    });
    let read = read || first.ends_with(&format!(" in {path}, which starts with:"));
    let found = first.contains(" files have \"") && text.lines().skip(1).any(|l| l.starts_with(&format!("{path} (")));
    if read || found {
        return gone(text);
    }
    false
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

/// A part of a text, and what to say about where it is. All of it needs no words.
pub(crate) fn part(text: &str, Part { from, line, length }: Part) -> (String, String) {
    let all = text.chars().count();
    let before = |n: usize| text.split_inclusive('\n').take(n.saturating_sub(1)).map(|l| l.chars().count()).sum();
    let from = line.map_or(from, before);
    let shown: String = text.chars().skip(from).take(length.unwrap_or(SHOWN).min(MOST_SHOWN)).collect();
    let to = from + shown.chars().count();
    if from == 0 && to == all { (String::new(), shown) } else { (format!(" characters {from} to {to} of {all}"), shown) }
}

/// Characters of a file that a page shows.
const ON_A_PAGE: usize = 256 * 1024;

/// Of more files than this, a list shows the ones that changed last.
pub const FILES_LISTED: usize = 200;

/// Live data for views, as of a moment.
pub struct Live<'a>(pub &'a State, pub u64);
impl fos_app::Host for Live<'_> {
    fn now(&self) -> u64 {
        self.1
    }
    fn read(&self, path: &str) -> Option<String> {
        self.0.files.get(path).map(|f| f.content.to_string())
    }
    fn files(&self) -> Vec<String> {
        self.0.files.keys().cloned().collect()
    }
    /// For drawing the one app that someone looks at. Where many may run after each
    /// other, the runtime counts it: see `Noting`.
    fn spent(&self, _: u64) {}
}
impl Data for Live<'_> {
    fn files(&self) -> Vec<FileRow> {
        let mut files: Vec<_> = self.0.files.iter().collect();
        if files.len() > FILES_LISTED {
            files.sort_by_key(|(_, f)| core::cmp::Reverse(f.changed));
            files.truncate(FILES_LISTED);
            files.sort_by_key(|(p, _)| *p);
        }
        files.into_iter().map(|(p, f)| FileRow { path: p.clone(), bytes: f.content.len() }).collect()
    }
    fn timers(&self) -> Vec<TimerRow> {
        let mut rows: Vec<_> = self
            .0
            .timers
            .iter()
            .map(|(id, t)| TimerRow {
                id: *id,
                // It has one line on a page.
                label: cut(&t.label, 300),
                secs_left: t.due.saturating_sub(self.1).div_ceil(1000),
            })
            .collect();
        rows.sort_by_key(|r| r.secs_left);
        rows
    }
    fn file(&self, path: &str) -> Option<String> {
        let all = &*self.0.files.get(path)?.content;
        Some(match all.char_indices().nth(ON_A_PAGE) {
            Some((at, _)) => format!("{}…\n\nThis is only the start: {} KB of {} KB.", &all[..at], at / 1024, all.len() / 1024),
            None => all.into(),
        })
    }
}
