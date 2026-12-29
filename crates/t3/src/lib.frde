//! Threads of T3 Code, as this system sees them. It speaks T3 Code's protocol
//! with each of the person's computers, keeps a small copy of what they show,
//! and tells whoever asks only what changed since they last did.
//!
//! ```text
//! T3 Code <- frames -> Bridge (a copy, with versions) <- questions and answers -> an app
//! ```
//!
//! There is no I/O here: `xtask` holds the connections and the sign-in, and the
//! simulator can take their place. Only the fields that are shown are read, and
//! what isn't known is skipped, so that a newer T3 Code keeps working.
//!
//! Owns: T3 Code's protocol, what of it is worth showing, how a terminal looks, which changes someone hasn't seen, and when a connection is safe enough.
//! Never: opens a connection, holds what proves who we are, or decides what to do.
//! Instead: connections and signing in go in `xtask`, and what is shown and asked for goes in the app.
//! Distrusts: what a T3 server sends, and the addresses and text that apps ask with.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod ask;
mod files;
mod pictures;
mod rows;
mod shells;
mod talk;
pub mod trust;
mod vt;

pub use ask::Ask;
pub use files::{Upload, MAX_FILE};
pub use pictures::Shown;

use alloc::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    format,
    string::{String, ToString},
    vec::Vec,
};
use rows::{Item, Published};
use fos_json::{json, Map, Value};

/// A question that watches gets an answer by now, also when nothing changed.
const WATCH_MS: u64 = 25_000;
/// Longest that a question waits for a T3 server.
const CALL_MS: u64 = 40_000;
/// A conversation that nobody asked about for this long is no longer followed.
const UNWATCHED_MS: u64 = 90_000;
/// All news that a machine hears stays in its history, which pushes out the oldest of it. So a terminal that
/// never stops printing is heard less often: at most this many bytes a second, after a first burst.
const NEWS_RATE: u64 = 8 << 10;
const NEWS_BURST_MS: u64 = 8_000;
/// How the names begin of what we send, so that we know it when it comes back.
const OURS: &str = "frde-";
/// Conversations to follow at once.
const MAX_OPEN: usize = 4;
/// Most of a conversation that one answer holds, in bytes. An app can keep
/// 128 KiB: this and what it grows by, the list, one page more, and what someone types.
const MAX_WINDOW: usize = 36 << 10;
/// Threads in the list. The rest can be searched for.
const MAX_ROWS: usize = 80;
/// Settled threads in the list.
const MAX_SETTLED: usize = 30;
/// Side chats that come along with them.
const MAX_SIDES: usize = 20;

/// One computer that runs T3 Code.
struct Machine {
    name: String,
    /// The list of threads has arrived since we last connected.
    synced: bool,
    /// Why it isn't there.
    why: String,
    connected: bool,
    next: u64,
    out: Vec<String>,
    /// The request that the list of threads arrives on.
    list: String,
    /// The request that what follows arrives on.
    about: String,
    /// What the server said about itself.
    config: Value,
    projects: BTreeMap<String, Value>,
    threads: BTreeMap<String, Map>,
    /// The request that tells which terminals there are, and what it told.
    shells: String,
    terminals: BTreeMap<shells::Key, Value>,
}

/// A conversation that someone is looking at.
struct Open {
    machine: usize,
    /// The request that it arrives on. Empty when it isn't followed.
    request: String,
    synced: bool,
    /// Why it can't be shown.
    refused: Option<String>,
    wanted: u64,
    thread: Value,
    runs: BTreeMap<String, Value>,
    /// Messages of the person whose turn hasn't come, by their id.
    early: BTreeMap<String, Value>,
    /// What was decided about what the agent asked, by the id of the request.
    decided: BTreeMap<String, Value>,
    /// Requests whose refusal can say what to do instead.
    advised: BTreeSet<String>,
    /// How each turn left things, by its number, and before the first by 0: what to go back to.
    points: BTreeMap<u64, Point>,
    /// What only follows a folder that the thread also reaches. Nobody goes back to that.
    beside: BTreeSet<String>,
    items: Vec<Item>,
    /// Items that are no longer there, and since when.
    gone: Vec<(String, u64)>,
    head: Published,
    /// Before this version, nothing is known about what has gone.
    since: u64,
    /// Where the part of it that we don't have starts.
    history: Option<String>,
}

/// Where a conversation can go back to.
struct Point {
    id: String,
    scope: String,
    /// The files can go back too.
    files: bool,
}

/// Something that a T3 server was asked.
struct Call {
    machine: usize,
    /// The request on this connection. Empty when it still has to be sent.
    request: String,
    tag: &'static str,
    payload: Value,
    kind: Reading,
    result: Option<(u16, String)>,
}

/// How to read what a T3 server answers.
#[derive(Clone, Debug)]
enum Reading {
    Done(Value),
    Item { from: usize },
    /// What isn't committed, or what one turn did: of all files, or of one.
    Changes { file: Option<String> },
    Turn { file: Option<String> },
    Found,
    Branches,
    /// Not a call, but a page that has to be fetched: what came before this item.
    History { thread: String, before: String },
    /// The same, to look for words, on until some are found.
    Seek { thread: String, words: String, pages: usize },
    Folders,
    /// Where this file can go.
    Upload { file: String },
    /// Where a picture is.
    Picture,
}

enum Ticket {
    List { after: Option<String>, watch: bool, until: u64 },
    Thread { id: String, after: Option<String>, watch: bool, until: u64 },
    /// What a terminal shows, or its words once it's quiet, asked for at this time.
    Shell { key: shells::Key, after: Option<String>, watch: bool, words: Option<u64>, until: u64 },
    /// Something that was typed in one.
    Typed { id: String, until: u64 },
    Call { call: Call, until: u64 },
    Answer(u16, String),
}

/// A page to fetch with a plain request, because the socket doesn't offer it.
#[derive(Clone, Debug, PartialEq)]
pub struct Fetch {
    pub ticket: u64,
    pub path: String,
}

pub struct Bridge {
    /// A different word each time, so that nobody mistakes the versions of another one for ours.
    word: String,
    version: u64,
    machines: Vec<Machine>,
    open: BTreeMap<String, Open>,
    tickets: BTreeMap<u64, Ticket>,
    next: u64,
    rows: BTreeMap<String, Published>,
    gone: Vec<(String, u64)>,
    since: u64,
    about: Published,
    /// The list has to be made again before anyone sees it.
    stale: bool,
    /// Threads that a search found, which may not be in the list.
    found: BTreeMap<String, usize>,
    shells: BTreeMap<shells::Key, shells::Shell>,
    /// What was typed in terminals, by its name, and in which order.
    typed: BTreeMap<String, shells::Typed>,
    typed_order: VecDeque<String>,
    /// Files that someone adds to a message.
    files: Vec<files::File>,
    /// When the news so far would have been told, at `NEWS_RATE`.
    told: u64,
}

impl Bridge {
    /// `word` must differ each time that one is made.
    pub fn new(word: &str, names: &[String]) -> Self {
        let machine = |name: &String| Machine {
            name: name.clone(),
            synced: false,
            why: "connecting".into(),
            connected: false,
            next: 0,
            out: Vec::new(),
            list: String::new(),
            about: String::new(),
            config: Value::Null,
            projects: BTreeMap::new(),
            threads: BTreeMap::new(),
            shells: String::new(),
            terminals: BTreeMap::new(),
        };
        Bridge {
            word: word.into(),
            version: 1,
            machines: names.iter().map(machine).collect(),
            open: BTreeMap::new(),
            tickets: BTreeMap::new(),
            next: 0,
            rows: BTreeMap::new(),
            gone: Vec::new(),
            since: 1,
            about: Published::default(),
            stale: true,
            found: BTreeMap::new(),
            shells: BTreeMap::new(),
            typed: BTreeMap::new(),
            typed_order: VecDeque::new(),
            files: Vec::new(),
            told: 0,
        }
    }

    /// Ask something. The answer comes from `answer`, with the number that this returns.
    /// `now` counts milliseconds and never jumps.
    pub fn ask(&mut self, now: u64, ask: &Ask) -> u64 {
        self.next += 1;
        let ticket = self.read(now, ask).unwrap_or_else(|(status, why)| Ticket::Answer(status, why));
        self.tickets.insert(self.next, ticket);
        self.send_calls();
        self.next
    }

    /// The answer to a question, once there is one: a status as on the web, and a text.
    pub fn answer(&mut self, now: u64, ticket: u64) -> Option<(u16, String)> {
        let asked = self.tickets.get(&ticket)?;
        let news = match asked {
            Ticket::Thread { watch, until, .. } | Ticket::Shell { watch, until, .. } => *watch && now < *until,
            _ => false,
        };
        if news && self.told > now + NEWS_BURST_MS {
            return None;
        }
        let found = match asked {
            Ticket::Answer(status, text) => Some((*status, text.clone())),
            Ticket::Call { call, until } => match &call.result {
                Some(r) => Some(r.clone()),
                None if now >= *until => Some((504, self.missing(call.machine))),
                None => None,
            },
            Ticket::List { after, watch, until } => {
                let (after, watch, late) = (after.clone(), *watch, now >= *until);
                self.list(after.as_deref(), watch, late)
            }
            Ticket::Thread { id, after, watch, until } => {
                let (id, after, watch, late) = (id.clone(), after.clone(), *watch, now >= *until);
                self.follow(now, &id);
                self.thread(&id, after.as_deref(), watch, late)
            }
            Ticket::Shell { key, after, watch, words, until } => {
                let (key, after, watch, words, late) = (key.clone(), after.clone(), *watch, *words, now >= *until);
                self.follow_shell(now, &key, false);
                self.shell(now, &key, after.as_deref(), words, watch, late)
            }
            Ticket::Typed { id, until } => {
                let late = (now >= *until).then(|| (504, "there was no answer, so look whether it arrived".into()));
                self.typed.get(id).and_then(|t| t.result.clone()).or(late)
            }
        };
        if let Some((_, text)) = &found {
            self.tickets.remove(&ticket);
            if news {
                self.told = self.told.max(now) + text.len() as u64 * 1000 / NEWS_RATE;
            }
        }
        found
    }

    /// Nobody waits for this answer any more.
    pub fn forget(&mut self, ticket: u64) {
        self.tickets.remove(&ticket);
    }

    /// Stop following what nobody looks at.
    pub fn tidy(&mut self, now: u64) {
        let old: Vec<String> = self.open.iter().filter(|(_, o)| now >= o.wanted + UNWATCHED_MS).map(|(id, _)| id.clone()).collect();
        for id in old {
            self.close(&id);
        }
        self.tidy_shells(now);
        self.tidy_files(now);
    }

    fn close(&mut self, id: &str) {
        let Some(open) = self.open.remove(id) else { return };
        let m = &mut self.machines[open.machine];
        if m.connected && !open.request.is_empty() {
            m.out.push(json!({"_tag": "Interrupt", "requestId": open.request}).to_string());
        }
    }

    /// Follow a conversation, if we don't already.
    fn follow(&mut self, now: u64, id: &str) {
        if !self.open.contains_key(id) {
            let Some(machine) = self.home(id) else { return };
            while self.open.len() >= MAX_OPEN {
                let Some(oldest) = self.open.iter().min_by_key(|(_, o)| o.wanted).map(|(id, _)| id.clone()) else { break };
                self.close(&oldest);
            }
            self.version += 1;
            let open = Open {
                machine,
                request: String::new(),
                synced: false,
                refused: None,
                wanted: now,
                thread: Value::Null,
                runs: BTreeMap::new(),
                early: BTreeMap::new(),
                decided: BTreeMap::new(),
                advised: BTreeSet::new(),
                points: BTreeMap::new(),
                beside: BTreeSet::new(),
                items: Vec::new(),
                gone: Vec::new(),
                head: Published::default(),
                since: self.version,
                history: None,
            };
            self.open.insert(id.into(), open);
        }
        let Some(open) = self.open.get_mut(id) else { return };
        open.wanted = now;
        let m = &mut self.machines[open.machine];
        if open.request.is_empty() && m.connected && open.refused.is_none() {
            open.request = m.subscribe(id);
        }
    }

    /// The computer that has this thread.
    fn home(&self, id: &str) -> Option<usize> {
        let listed = self.machines.iter().position(|m| m.threads.contains_key(id));
        // With only one computer, it can be nowhere else.
        listed.or_else(|| self.found.get(id).copied()).or((self.machines.len() == 1).then_some(0))
    }

    fn missing(&self, machine: usize) -> String {
        let m = &self.machines[machine];
        if m.connected { format!("{} took too long to answer", m.name) } else { format!("{} isn't connected: {}", m.name, m.why) }
    }

    fn cursor(&self) -> String {
        format!("{}.{}", self.word, self.version)
    }

    /// The version that a cursor stands for, if it's one of ours.
    fn version_of(&self, cursor: Option<&str>) -> Option<u64> {
        let (word, version) = cursor?.rsplit_once('.')?;
        let version = version.parse().ok()?;
        (word == self.word && version <= self.version).then_some(version)
    }

    fn list(&mut self, after: Option<&str>, watch: bool, late: bool) -> Option<(u16, String)> {
        self.make_list();
        // What the news adds to, for someone who went back to an older state since they asked.
        let from = after;
        let waiting = self.machines.iter().any(|m| if m.connected { !m.synced } else { m.why == "connecting" });
        let after = self.version_of(after).filter(|v| *v >= self.since);
        if after.is_none() && waiting && !late {
            return None; // Its first answer should be a whole one.
        }
        let since = after.unwrap_or(0);
        let threads: Vec<&Value> = self.rows.values().filter(|r| r.version > since).map(|r| &r.value).collect();
        let gone: Vec<&String> = self.gone.iter().filter(|(_, v)| *v > since && after.is_some()).map(|(id, _)| id).collect();
        let about = self.about.version > since;
        let files: Vec<Value> = self.files.iter().filter(|f| f.version > since).map(files::File::news).collect();
        if threads.is_empty() && gone.is_empty() && !about && files.is_empty() && after.is_some() {
            return (!watch || late).then(|| (204, String::new()));
        }
        let mut out = json!({"cursor": self.cursor(), "from": from, "all": after.is_none(), "threads": threads, "gone": gone});
        if about {
            out["about"] = self.about.value.clone();
        }
        if !files.is_empty() {
            out["files"] = json!(files);
        }
        Some((200, out.to_string()))
    }

    /// Work out what the list shows now, and note what is new about it.
    fn make_list(&mut self) {
        if !core::mem::take(&mut self.stale) {
            return;
        }
        let mut all: Vec<(bool, u64, Value)> = Vec::new();
        for m in &self.machines {
            all.extend(m.threads.values().filter_map(|t| rows::thread(t, &m.name, &m.config)));
        }
        // They belong to their thread, so they take no other's place in the list.
        let (mut sides, mut all): (Vec<_>, Vec<_>) = all.into_iter().partition(|(.., row)| !row["side"].is_null());
        sides.sort_by_key(|(_, at, row)| (row["state"] != "asks", core::cmp::Reverse(*at)));
        sides.truncate(MAX_SIDES);
        // What isn't settled comes first, and then what is newest.
        all.sort_by_key(|(settled, at, _)| (*settled, core::cmp::Reverse(*at)));
        let done = |all: &[(bool, u64, Value)]| all.iter().filter(|(s, ..)| *s).count();
        let (many, many_done, mut settled) = (all.len(), done(&all), 0);
        all.retain(|(s, ..)| {
            settled += usize::from(*s);
            !s || settled <= MAX_SETTLED
        });
        all.truncate(MAX_ROWS);
        let older_done = many_done - done(&all);
        let older = json!({"open": many - all.len() - older_done, "settled": older_done});
        let version = self.version + 1;
        let mut new = false;
        let mut rows = BTreeMap::new();
        for (_, _, row) in all.into_iter().chain(sides) {
            let Some(id) = row["id"].as_str().map(String::from) else { continue };
            let mut kept = self.rows.remove(&id).unwrap_or_default();
            new |= kept.set(row, version);
            rows.insert(id, kept);
        }
        for id in core::mem::replace(&mut self.rows, rows).into_keys() {
            self.gone.push((id, version));
            new = true;
        }
        // One that came back isn't gone.
        self.gone.retain(|(id, _)| !self.rows.contains_key(id));
        while self.gone.len() > 200 {
            self.since = self.gone.remove(0).1;
        }
        let machines: Vec<Value> = self.machines.iter().map(|m| {
            let mut v = json!({"name": m.name, "there": m.connected && m.synced});
            if !m.connected {
                v["why"] = json!(m.why);
            }
            v
        }).collect();
        let projects: Vec<Value> = self.machines.iter().flat_map(|m| m.projects.values().filter_map(|p| rows::project(p, &m.name))).take(100).collect();
        new |= self.about.set(json!({"machines": machines, "projects": projects, "older": older}), version);
        if new {
            self.version = version;
        }
    }

    fn thread(&mut self, id: &str, after: Option<&str>, watch: bool, late: bool) -> Option<(u16, String)> {
        let from = after;
        let after = self.version_of(after);
        let Some(open) = self.open.get(id) else {
            return late.then(|| (404, "there's no such thread".into()));
        };
        if let Some(why) = &open.refused {
            return Some((404, why.clone()));
        }
        let m = &self.machines[open.machine];
        if !open.synced && open.head.version == 0 {
            // Nothing is known about it yet.
            let hopeless = !m.connected && m.why != "connecting";
            return (late || hopeless).then(|| (503, self.missing(open.machine)));
        }
        let after = after.filter(|v| *v >= open.since);
        let since = after.unwrap_or(0);
        let gone: Vec<&String> = open.gone.iter().filter(|(_, v)| *v > since && after.is_some()).map(|(id, _)| id).collect();
        let mut out = json!({"cursor": self.cursor(), "from": from, "id": id, "all": after.is_none(), "gone": gone});
        let mut size = usize::MAX;
        if after.is_some() {
            let mut before: Option<&str> = None;
            let mut items = Vec::new();
            for i in &open.items {
                if let Some(mut v) = i.since(since) {
                    if i.born > since {
                        v["after"] = json!(before);
                    }
                    items.push(v);
                }
                before = Some(&i.id);
            }
            if items.is_empty() && gone.is_empty() && open.head.version <= since {
                return (!watch || late).then(|| (204, String::new()));
            }
            size = items.iter().map(|v| v.to_string().len()).sum();
            out["items"] = json!(items);
        }
        if size > MAX_WINDOW {
            let (from, items) = window(&open.items, open.items.len());
            (out["all"], out["items"], out["gone"]) = (json!(true), json!(items), json!([]));
            out["earlier"] = json!(from > 0 || open.history.is_some());
        }
        if open.head.version > since || out["all"] == true {
            out["head"] = open.head.value.clone();
        }
        Some((200, out.to_string()))
    }
}

/// As many items as fit, that end before `end`. Also where they start.
fn window(items: &[Item], end: usize) -> (usize, Vec<Value>) {
    let mut out: Vec<Value> = Vec::new();
    let (mut from, mut size) = (end, 0);
    for i in items[..end].iter().rev() {
        let v = i.whole();
        size += v.to_string().len();
        if size > MAX_WINDOW && !out.is_empty() {
            break;
        }
        out.push(v);
        from -= 1;
    }
    out.reverse();
    (from, out)
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// A short word, such as an id or the name of a choice. Anything else is nothing.
fn word(v: &Value) -> Value {
    v.as_str().filter(|s| s.len() <= 300).map_or(Value::Null, |_| v.clone())
}

/// The start of a text, with a sign that there is more.
fn clip(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.into();
    }
    format!("{}…", s[..s.floor_char_boundary(max)].trim_end())
}

fn id_text(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty() && s.len() <= 600).map(ToString::to_string)
}
