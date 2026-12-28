//! How an agent works on what doesn't fit in front of it: parts of a text,
//! searches, edits in place, and trying code out. Nothing here changes
//! anything; `runtime` does that with what it returns.
//!
//! Whatever quotes a file adds it to `Quoted`, so that erasing the file takes
//! the quote along.
use crate::{
    apps::{describe, explain},
    model::parse_command,
    state::{clip, cut, mark, Live, State, ANY},
    types::*,
};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::cell::{Cell, OnceCell, RefCell};
use core::fmt::Write;
use fos_app::{App, Did, Host, Input, Start};
use serde_json::{json, Value};

/// Bytes of a text to give at once.
pub const PAGE: usize = 16 << 10;
pub const TOO_LARGE: &str = "files can be at most 256 KiB";
const FOUND: usize = 100;
const LISTED: usize = 200;
/// Most to tell about all of that. The result keeps less of it.
const TOLD: usize = 300_000;
const MAX_TICKS: u32 = 2000;
/// Steps that trying an app out may take in all.
const TRIAL_COST: u64 = 40_000_000;

/// Part of a text, and where it's from if it isn't all of it.
pub fn page(text: &str, part: &Part) -> Result<(String, String), String> {
    if text.len() <= PAGE && *part == Part::default() {
        return Ok((text.into(), String::new()));
    }
    let total = text.lines().count();
    let first = part.from.unwrap_or(1).max(1);
    if first > total.max(1) {
        return Err(format!("it has only {total} lines"));
    }
    let (mut out, mut skip, mut next) = (String::new(), part.skip.unwrap_or(0), None);
    let mut last = first;
    for (n, line) in (1..).zip(text.lines()).skip(first - 1) {
        if n - first >= part.lines.map_or(usize::MAX, |n| n.max(1)) {
            next = Some(format!("\"from\": {n}"));
            break;
        }
        let rest = line.char_indices().nth(skip).map_or("", |(at, _)| &line[at..]);
        if out.len() + rest.len() >= PAGE {
            // Only a line that never fits is cut.
            if n == first {
                out += &rest[..rest.floor_char_boundary(PAGE)];
                next = Some(format!("\"from\": {n}, \"skip\": {}", skip + out.chars().count()));
            } else {
                next = Some(format!("\"from\": {n}"));
            }
            break;
        }
        out += rest;
        out.push('\n');
        (last, skip) = (n, 0);
    }
    let more = next.map_or(String::new(), |n| format!(", go on with {n}"));
    Ok((out, format!(" (lines {first} to {last} of {total}{more})")))
}

pub fn read_file(s: &State, path: &str, part: &Part) -> Result<String, String> {
    let content = s.files.get(path).map_or("", |f| &*f.content);
    let (text, place) = page(content, part)?;
    Ok(format!("{path}{place} contains:\n{text}"))
}

/// Part of an earlier result, or its lines with some text.
pub fn read_result(t: &crate::Turn, quoted: &Quoted, n: u64, text: Option<&str>, part: &Part) -> Result<String, String> {
    let have = || format!("there are results {} to {}", t.gone + 1, t.gone + t.feedback.len() as u64);
    let i = n.checked_sub(t.gone + 1).ok_or_else(have)? as usize;
    let from = t.feedback.get(i).ok_or_else(have)?;
    quoted.borrow_mut().extend(from.of.iter().cloned());
    let all = &from.text;
    if let Some(text) = text {
        let (lines, count) = grep(all, text);
        return Ok(format!("Result {n} has {count} lines with \"{}\":\n{}", clip(text), lines.join("\n")));
    }
    let (text, place) = page(all, part)?;
    Ok(format!("Result {n}{place}:\n{text}"))
}

/// The first lines with some text, by number, and how many there are.
fn grep(content: &str, text: &str) -> (Vec<String>, usize) {
    let low = text.to_lowercase();
    let mut count = 0;
    let mut out = Vec::new();
    for (n, line) in (1..).zip(content.lines()) {
        let lower = line.to_lowercase();
        // Getting ready to look costs as much as the text is long, also in an empty line.
        if lower.len() < low.len() {
            continue;
        }
        let Some(at) = lower.find(&low) else { continue };
        count += 1;
        if out.len() < FOUND {
            // In a very long line, what was looked for may be far along.
            let start = line.floor_char_boundary(at.saturating_sub(60).min(line.len()));
            let start = if line.len() <= 200 { 0 } else { start };
            out.push(format!("{n}: {}{}", if start > 0 { "…" } else { "" }, cut(&line[start..], 200)));
        }
    }
    (out, count)
}

/// Whether a file is what `within` names, or in that folder.
fn inside(path: &str, within: &str) -> bool {
    let within = within.trim_matches('/');
    within.is_empty() || path == within || path.strip_prefix(within).is_some_and(|rest| rest.starts_with('/'))
}

pub fn find_files(s: &State, quoted: &Quoted, text: &str, within: &str) -> String {
    let low = text.to_lowercase();
    let (mut hits, mut lines, mut files) = (Vec::new(), 0, 0);
    let mut look = |name: String, named: bool, content: &str| {
        let (found, count) = grep(content, text);
        files += (named || count > 0) as usize;
        lines += count;
        if count > 0 && hits.len() < FOUND {
            quoted.borrow_mut().insert(name.clone());
        }
        let line = named.then(|| format!("{name} ({} bytes)", content.len()));
        let lines = found.into_iter().map(|l| format!("{name}:{l}"));
        // One more than are shown says that there are more.
        hits.extend(line.into_iter().chain(lines).take((FOUND + 1).saturating_sub(hits.len())));
    };
    for (path, f) in s.files.iter().filter(|(p, _)| inside(p, within)) {
        look(path.clone(), path.to_lowercase().contains(&low), &f.content);
    }
    if within.is_empty() {
        s.views.iter().filter(|(_, v)| v.is_app()).for_each(|(name, v)| look(format!("the app {name}"), false, &v.code));
    }
    let more = if hits.len() > FOUND { format!(" The first {FOUND}, so look for something longer or in one folder:") } else { String::new() };
    hits.truncate(FOUND);
    format!("Found \"{}\" in {lines} lines of {files} files{}{more}\n{}", clip(text), if hits.is_empty() { "." } else { ":" }, hits.join("\n"))
}

/// What is directly in a folder. Folders are only the `/` in names.
pub fn list_files(s: &State, within: &str) -> String {
    let folder = within.trim_matches('/');
    let prefix = if folder.is_empty() { String::new() } else { format!("{folder}/") };
    let mut rows: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (path, f) in &s.files {
        let Some(rest) = path.strip_prefix(&prefix) else { continue };
        // A folder keeps its slash, so that it isn't taken for a file.
        let name = rest.find('/').map_or(rest, |i| &rest[..=i]);
        let row = rows.entry(name).or_default();
        *row = (row.0 + 1, row.1 + f.content.len());
    }
    let total = rows.len();
    let mut out = format!("{} has {total} files and folders:", if folder.is_empty() { "The top" } else { folder });
    for (name, (files, bytes)) in rows.into_iter().take(LISTED) {
        out += &if name.ends_with('/') { format!("\n{name} ({files} files, {bytes} bytes)") } else { format!("\n{name} ({bytes} bytes)") };
    }
    if total > LISTED {
        out += &format!("\nand {} more", total - LISTED);
    }
    out
}

/// A file's content after an edit, and what that did in words.
pub fn edit(content: Option<&str>, old: &str, new: &str, all: bool) -> Result<(String, String), String> {
    if old.is_empty() {
        return Ok(([content.unwrap_or(""), new].concat(), "added at the end".into()));
    }
    let content = content.ok_or("it doesn't exist")?;
    let (mut places, mut count, mut line, mut done) = (Vec::new(), 0, 1, 0);
    for (at, _) in content.match_indices(old) {
        count += 1;
        if places.len() < 10 {
            line += content[done..at].matches('\n').count();
            done = at;
            places.push(line);
        }
    }
    // Before it's made, because many small places can make a very large text.
    if (count == 1 || all) && (content.len() - count * old.len()) as u64 + count as u64 * new.len() as u64 > MAX_FILE as u64 {
        return Err(TOO_LARGE.into());
    }
    match places[..] {
        [] => {
            // Most often a space or a later line is different.
            let start = old.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
            let near = content.lines().position(|l| !start.is_empty() && l.contains(start));
            Err(match near {
                Some(n) => format!("`old` isn't in it. Its first line is, at line {}, so something after that or the spaces are different", n + 1),
                None => "`old` isn't in it. Read that part of the file first".into(),
            })
        }
        [n] => Ok((content.replacen(old, new, 1), format!("changed at line {n}"))),
        _ if all => Ok((content.replace(old, new), format!("changed in {count} places"))),
        _ => {
            let shown: Vec<String> = places.iter().map(usize::to_string).collect();
            Err(format!("`old` is in it {count} times, at lines {}{}: give more of the text around it, or \"all\": true", shown.join(", "), if count > places.len() { " and more" } else { "" }))
        }
    }
}

/// Finds the files that a command names, so that erasing one takes what was said of it along.
struct Names<'a> {
    host: &'a Noting<'a>,
    /// Erased since the model was asked. It may still have them in mind.
    forgot: BTreeSet<&'a str>,
    /// Names with a quote in them are in pieces in code. The longest end of one stands for
    /// the name, because an import leaves out the start of it. They are looked up once for a command, and each is noted once.
    pieces: OnceCell<RefCell<BTreeMap<&'a str, Vec<&'a str>>>>,
    /// What imports end with. Where they start depends on what the code is for, so it
    /// can be any file that ends like that.
    imports: RefCell<BTreeSet<String>>,
}

/// The parts of a path, without the steps in it that lead nowhere.
fn parts(path: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => _ = parts.pop(),
            part => parts.push(part),
        }
    }
    parts
}

/// The last part of a path, as an import may write it.
fn tail(path: &str) -> &str {
    let last = if path.contains('/') { parts(path).pop().unwrap_or("") } else { path };
    last.strip_suffix(".js").unwrap_or(last)
}

/// Whether what comes of a command can't have been said by code, neither the agent's nor
/// that of an app. The names in code say which files it had in mind, but not always. So any
/// other result counts as about all that the agent has seen.
pub fn is_plain(command: &Value) -> bool {
    let name = command["do"].as_str().unwrap_or("");
    const PLAIN: [&str; 7] = ["message.send", "web.request", "timer.set", "timer.cancel", "theme.set", "plan", "result.read"];
    name.starts_with("file.") || PLAIN.contains(&name)
}

/// What can be around a name in code.
const QUOTES: [char; 4] = ['"', '\'', '`', '\\'];

impl Names<'_> {
    fn of(command: &Value, forgot: BTreeSet<&str>, host: &Noting) {
        let names = Names { host, forgot, pieces: OnceCell::new(), imports: RefCell::default() };
        names.all(command, "");
        let imports = names.imports.take();
        if !imports.is_empty() {
            let files = &host.live.0.files;
            host.spent(files.len() as u64);
            let files = files.keys().map(String::as_str).chain(names.forgot.iter().copied());
            host.named.borrow_mut().extend(files.filter(|f| imports.contains(tail(f))).map(String::from));
        }
    }

    /// Note this if it's a file. A name that isn't a file's now may have been, or be words
    /// from another. So if it stands where a name does, only a mark of it stays, which says nothing.
    fn one(&self, text: &str, place: bool) {
        if text.is_empty() || text.len() > MAX_PATH {
            return;
        }
        let named = &self.host.named;
        let look = |n: &str, place: bool| {
            if self.host.live.0.files.contains_key(n) || self.forgot.contains(n) {
                named.borrow_mut().insert(n.into());
            } else if place {
                named.borrow_mut().insert(mark(n));
            }
        };
        look(text, place);
        // Folders may be given with a slash.
        if text.starts_with('/') || text.ends_with('/') {
            look(text.trim_matches('/'), place);
        }
        if text.starts_with('.') {
            self.import(text);
        }
    }

    fn import(&self, text: &str) {
        if text.len() > MAX_PATH {
            return;
        }
        self.imports.borrow_mut().insert(tail(text).into());
        // It can be gone, and be erased later.
        let name = parts(text).join("/");
        for n in [name.clone(), format!("{name}.js"), format!("apps/{name}"), format!("apps/{name}.js")] {
            self.host.named.borrow_mut().insert(mark(&n));
        }
    }

    /// Wherever in the command it is: a button can have another command.
    fn all(&self, v: &Value, key: &str) {
        match v {
            Value::String(text) => {
                self.one(text, ["path", "to", "file", "save", "in"].contains(&key));
                if key == "code" {
                    self.code(text);
                }
            }
            Value::Array(a) => a.iter().for_each(|v| self.all(v, key)),
            Value::Object(o) => o.iter().for_each(|(k, v)| {
                self.one(k, false);
                self.all(v, k);
            }),
            _ => {}
        }
    }

    /// Also where the code never gets to it: whoever wrote it had it in mind. Code can be
    /// inside a text in code, so every kind of quote counts.
    fn code(&self, code: &str) {
        let pieces = self.pieces.get_or_init(|| {
            let files = &self.host.live.0.files;
            let mut pieces: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
            for name in files.keys().map(String::as_str).chain(self.forgot.iter().copied()).filter(|n| n.contains(QUOTES)) {
                pieces.entry(name.split(QUOTES).map(tail).max_by_key(|p| p.len()).unwrap_or("")).or_default().push(name);
            }
            self.host.spent(files.len() as u64);
            RefCell::new(pieces)
        });
        let (mut before, mut looked) = ("", 0);
        for text in code.split(QUOTES) {
            for name in pieces.borrow_mut().remove(tail(text)).unwrap_or_default() {
                self.host.named.borrow_mut().insert(name.into());
            }
            if !text.is_empty() {
                self.one(text, before.ends_with("read("));
                // There can be a comment between.
                let word = before.trim_end();
                let word = word.strip_suffix("*/").and_then(|w| w.rsplit_once("/*")).map_or(word, |(w, _)| w.trim_end());
                if ["from", "import"].iter().any(|w| word.ends_with(w)) {
                    self.import(text);
                }
                before = text;
                looked += 1;
            }
        }
        self.host.spent(3 * looked);
    }
}

/// A command as it was given, without its long parts: those are in files. What it says
/// may be from the files that it names, so this notes them. That's before it's done,
/// because then one can be gone.
pub fn brief(command: &Value, host: &Noting) -> String {
    // Erasing a file quotes nothing of it.
    if command["do"] != "file.erase" {
        let forgot: BTreeSet<&str> = host.live.0.turns.values().flat_map(|t| &t.forgot).map(String::as_str).collect();
        host.spent(forgot.len() as u64);
        // Looking for words can say what a file held, whether they are found or not.
        let looks = matches!(command["do"].as_str(), Some("file.find" | "history.find"));
        let within = command["in"].as_str().is_some_and(|f| host.live.0.files.contains_key(f) || forgot.contains(f));
        if forgot.contains(ANY) || looks && !within {
            host.named.borrow_mut().insert(ANY.into());
        }
        Names::of(command, forgot, host);
    }
    // Written as it goes, so that how large the rest is doesn't matter.
    fn short(v: &Value, out: &mut Start) -> core::fmt::Result {
        let text = |out: &mut Start, s: &str| match s.len() > 240 {
            true => write!(out, "{}", json!(format!("{} ({} bytes)", cut(s, 160), s.len()))),
            false => write!(out, "{}", json!(s)),
        };
        match v {
            Value::String(s) => text(out, s),
            Value::Array(a) => {
                for (n, v) in a.iter().enumerate() {
                    out.write_str(if n > 0 { "," } else { "[" })?;
                    short(v, out)?;
                }
                out.write_str(if a.is_empty() { "[]" } else { "]" })
            }
            Value::Object(o) => {
                for (n, (k, v)) in o.iter().enumerate() {
                    out.write_str(if n > 0 { "," } else { "{" })?;
                    text(out, k)?;
                    out.write_str(":")?;
                    match v {
                        // Code can name a file far from what it's about to write there.
                        Value::String(c) if k == "code" && c.len() > 240 => write!(out, "\"({} bytes)\"", c.len())?,
                        v => short(v, out)?,
                    }
                }
                out.write_str(if o.is_empty() { "{}" } else { "}" })
            }
            v => write!(out, "{v}"),
        }
    }
    let mut out = Start::new(1200);
    // It only fails when there is no more room, and then it says so.
    let _ = short(command, &mut out);
    out.text()
}

/// Files that what is being done now may quote.
pub type Quoted = RefCell<BTreeSet<String>>;

/// Runs code, and remembers which files it reads and how many steps it takes.
pub struct Noting<'a> {
    pub live: Live<'a>,
    pub quoted: &'a Quoted,
    /// Those that commands name. What they say may be from there, but nobody read it now.
    pub named: &'a Quoted,
    pub steps: &'a Cell<u64>,
}
impl Host for Noting<'_> {
    fn now(&self) -> u64 {
        self.live.now()
    }
    fn read(&self, path: &str) -> Option<String> {
        let Some(text) = Host::read(&self.live, path) else {
            // Whoever wrote this can have seen it, before it was erased.
            if path.len() <= MAX_PATH {
                self.named.borrow_mut().insert(mark(path));
            }
            return None;
        };
        if !self.quoted.borrow().contains(path) {
            self.quoted.borrow_mut().insert(path.into());
        }
        Some(text)
    }
    fn files(&self) -> Vec<String> {
        Host::files(&self.live)
    }
    fn spent(&self, steps: u64) {
        self.steps.set(self.steps.get() + steps);
    }
}

/// Most files to remember of what one app reads as it starts.
const READ: usize = 100;

/// Also remembers which files the code asked for, whether they are there or not.
/// `None` once that's too many, or it wanted to know of all.
pub struct Reading<'a> {
    pub host: Noting<'a>,
    pub read: RefCell<Option<BTreeSet<String>>>,
}
impl Host for Reading<'_> {
    fn now(&self) -> u64 {
        self.host.now()
    }
    fn read(&self, path: &str) -> Option<String> {
        let mut read = self.read.borrow_mut();
        // There can't be a file with a longer name.
        if let Some(r) = read.as_mut().filter(|r| path.len() <= MAX_PATH && !r.contains(path)) {
            r.insert(path.into());
            if r.len() > READ {
                *read = None;
            }
        }
        self.host.read(path)
    }
    fn files(&self) -> Vec<String> {
        *self.read.borrow_mut() = None;
        self.host.files()
    }
    fn spent(&self, steps: u64) {
        self.host.spent(steps);
    }
}

/// Run a script: what to say about it, and the commands it gave. The error is
/// why it failed, with what it printed.
pub fn script(host: &Noting, code: &str) -> Result<(String, Vec<Value>), String> {
    let ran = fos_app::script(code, host);
    let printed = if ran.printed.is_empty() { "It printed nothing.".into() } else { format!("It printed:\n{}", ran.printed) };
    match ran.error {
        Some(e) => Err(format!("the script failed, so none of its commands ran:\n{e}\n{printed}")),
        None => Ok((format!("The script is done. {printed}"), ran.commands)),
    }
}

/// Use an app that isn't part of the system, and tell what happens.
pub fn try_app(host: &Noting, code: &str, saved: &Value, inputs: &[Trial]) -> Result<String, String> {
    let mut out = Start::new(TOLD);
    match trials(host, code, saved, inputs, &mut out) {
        Ok(()) => Ok(format!("Tried it out:\n{}", out.text())),
        Err(e) => Err(format!("Tried it out, and it failed.\n{e}\nBefore that:\n{}", out.text())),
    }
}

fn trials(host: &Noting, code: &str, saved: &Value, inputs: &[Trial], out: &mut Start) -> Result<(), String> {
    let more = |_| "there is too much to tell about this: give fewer inputs".to_string();
    let (mut app, did) = App::start(code, saved, host)?;
    write!(out, "- it starts.").map_err(more)?;
    tell(host, &did.commands, &did.printed, out).map_err(more)?;
    let start = host.steps.get();
    for trial in inputs {
        let (input, times) = trial.input()?;
        let before = app.vars.clone();
        let (mut commands, mut printed, mut answer) = (Vec::new(), String::new(), None);
        let times = times.min(MAX_TICKS);
        write!(out, "\n- {}{}: ", input.describe(), if times > 1 { format!(", {times} times") } else { String::new() }).map_err(more)?;
        for _ in 0..times {
            let did: Did = app.input(host, input.clone())?;
            answer = did.answer;
            commands.extend(did.commands.into_iter().take(20usize.saturating_sub(commands.len())));
            printed += cut(&did.printed, 2000usize.saturating_sub(printed.len())).as_str();
            if host.steps.get() - start > TRIAL_COST || host.steps.get() > MAX_WORK {
                return Err("trying this out takes too long: give fewer inputs".into());
            }
        }
        write!(out, "{}", explain(&before, &app.vars)).map_err(more)?;
        if let Some(answer) = answer {
            write!(out, " It answers {}.", fos_app::start(&answer, 4000)).map_err(more)?;
        }
        tell(host, &commands, &printed, out).map_err(more)?;
    }
    let shown = app.view(host)?;
    write!(out, "\nIts variables then: {}\nWhat it shows then: {}", app.vars, fos_app::start(&json!(shown), 100_000)).map_err(more)?;
    Ok(())
}

fn tell(host: &Noting, commands: &[Value], printed: &str, out: &mut Start) -> core::fmt::Result {
    for c in commands {
        let wrong = parse_command(c).err().map_or(String::new(), |e| {
            // It may name a file where no name should be.
            host.named.borrow_mut().insert(ANY.into());
            format!(", which isn't right: {e}")
        });
        write!(out, " It gives {}{wrong}.", brief(c, host))?;
    }
    if !printed.is_empty() {
        write!(out, " It prints: {}", printed.trim_end())?;
    }
    Ok(())
}

/// An app's code, or a view's tree, to work on as a file.
pub fn source(s: &State, name: &str) -> String {
    match s.views.get(name) {
        Some(v) if v.is_app() => v.code.clone(),
        _ => describe(s, name, &Live(s, s.now), usize::MAX)["tree"].to_string(),
    }
}

impl Trial {
    fn input(&self) -> Result<(Input, u32), String> {
        Ok(match self {
            Trial { key: Some(k), .. } => (Input::Key(k.clone()), 1),
            Trial { ticks: Some(n), .. } => (Input::Tick, *n),
            Trial { action: Some(a), with, .. } => (Input::Run { action: a.clone(), with: with.clone() }, 1),
            Trial { event: Some(e), .. } => (Input::Event(e.clone()), 1),
            Trial { press, .. } if press.button.is_some() || press.at.is_some() => (Input::Press(press.clone()), 1),
            _ => return Err("an input has a key, ticks, an event, an action, a button, or a place to press with at".into()),
        })
    }
}
