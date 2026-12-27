//! How an agent works on what doesn't fit in front of it: parts of a text,
//! searches, edits in place, and trying code out. Nothing here changes
//! anything; `runtime` does that with what it returns.
//!
//! What quotes a file says so in its first line, in a form that `state::forget`
//! knows, so that erasing the file takes the quote along.
use crate::{
    apps::{describe, explain},
    state::{clip, cut, Live, State},
    types::*,
};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::cell::RefCell;
use fos_app::{App, Did, Host, Input};
use serde_json::{json, Value};

/// Bytes of a text to give at once.
pub const PAGE: usize = 16 << 10;
const FOUND: usize = 100;
const LISTED: usize = 200;
const TRIALS: usize = 60;
const MAX_TICKS: u32 = 2000;
/// Steps that trying an app out may take in all.
const TRIAL_COST: u64 = 10_000_000;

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
        if n - first >= part.lines.unwrap_or(usize::MAX) {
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

/// Part of an earlier result, or its lines with some text. It keeps the first
/// line, which says what the result quotes.
pub fn read_result(t: &crate::Turn, n: u64, text: Option<&str>, part: &Part) -> Result<String, String> {
    let have = || format!("there are results {} to {}", t.gone + 1, t.gone + t.feedback.len() as u64);
    let i = n.checked_sub(t.gone + 1).ok_or_else(have)? as usize;
    let all = &t.feedback.get(i).ok_or_else(have)?.text;
    let first = all.lines().next().unwrap_or("");
    if let Some(text) = text {
        let (lines, count) = grep(all, text);
        return Ok(format!("{first}\n(result {n}, the {count} lines with \"{}\")\n{}", clip(text), lines.join("\n")));
    }
    let (text, place) = page(all, part)?;
    Ok(format!("{first}\n(result {n}{place})\n{text}"))
}

/// The first lines with some text, by number, and how many there are.
fn grep(content: &str, text: &str) -> (Vec<String>, usize) {
    let low = text.to_lowercase();
    let mut count = 0;
    let mut out = Vec::new();
    for (n, line) in (1..).zip(content.lines()) {
        let lower = line.to_lowercase();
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

pub fn find_files(s: &State, text: &str, within: &str) -> String {
    let low = text.to_lowercase();
    let (mut hits, mut lines, mut files) = (Vec::new(), 0, 0);
    let mut quoted = BTreeSet::new();
    let mut look = |name: String, named: bool, content: &str| {
        let (found, count) = grep(content, text);
        files += (named || count > 0) as usize;
        lines += count;
        if count > 0 && hits.len() < FOUND {
            quoted.insert(name.clone());
        }
        if named {
            hits.push(format!("{name} ({} bytes)", content.len()));
        }
        hits.extend(found.into_iter().map(|l| format!("{name}:{l}")));
    };
    for (path, f) in s.files.iter().filter(|(p, _)| inside(p, within)) {
        look(path.clone(), path.to_lowercase().contains(&low), &f.content);
    }
    if within.is_empty() {
        s.views.iter().filter(|(_, v)| v.is_app()).for_each(|(name, v)| look(format!("the app {name}"), false, &v.code));
    }
    let more = if hits.len() > FOUND { format!(" The first {FOUND}, so look for something longer or in one folder:") } else { String::new() };
    hits.truncate(FOUND);
    format!("Found \"{}\" in {lines} lines of {files} files. {}{more}\n{}", clip(text), quotes(&quoted), hits.join("\n"))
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
    let line = |at: usize| content[..at].matches('\n').count() + 1;
    let places: Vec<usize> = content.match_indices(old).map(|(at, _)| line(at)).collect();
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
        _ if all => Ok((content.replace(old, new), format!("changed in {} places", places.len()))),
        _ => {
            let shown: Vec<String> = places.iter().take(10).map(usize::to_string).collect();
            Err(format!("`old` is in it {} times, at lines {}: give more of the text around it, or \"all\": true", places.len(), shown.join(", ")))
        }
    }
}

/// A command as the model gave it, without its long parts: those are in files.
pub fn brief(command: &Value) -> String {
    fn short(v: &Value) -> Value {
        match v {
            Value::String(s) if s.len() > 240 => format!("{} ({} bytes)", cut(s, 160), s.len()).into(),
            Value::Array(a) => a.iter().map(short).collect(),
            Value::Object(o) => o.iter().map(|(k, v)| (k.clone(), short(v))).collect::<serde_json::Map<_, _>>().into(),
            v => v.clone(),
        }
    }
    cut(&short(command).to_string(), 1200)
}

/// Remembers which files code reads, because what it says may quote them.
struct Noting<'a> {
    live: Live<'a>,
    read: RefCell<BTreeSet<String>>,
}
impl<'a> Noting<'a> {
    fn new(s: &'a State, now: u64) -> Self {
        Noting { live: Live(s, now), read: RefCell::default() }
    }
    fn note(&self) -> String {
        quotes(&self.read.borrow())
    }
    /// An error for the log, which `forget` doesn't look through. So it may not
    /// repeat what is in a file.
    fn short(&self, e: &str) -> String {
        if self.read.borrow().is_empty() { e.into() } else { "code that read files failed".into() }
    }
}
impl Host for Noting<'_> {
    fn now(&self) -> u64 {
        self.live.now()
    }
    fn read(&self, path: &str) -> Option<String> {
        let text = Host::read(&self.live, path)?;
        self.read.borrow_mut().insert(path.into());
        Some(text)
    }
    fn files(&self) -> Vec<String> {
        Host::files(&self.live)
    }
}

/// Which files a result quotes. This goes in its first line.
fn quotes(files: &BTreeSet<String>) -> String {
    let list = json!(files).to_string();
    match files.len() {
        0 => String::new(),
        _ if list.len() > 4000 => format!("{READ_MANY}. "),
        _ => format!("{READ}{list}. "),
    }
}
const READ: &str = "It read ";
const READ_MANY: &str = "It read many files";

/// Whether a result with this first line may quote a file.
pub fn quoted(first: &str, path: &str) -> bool {
    let named = |(_, files): (&str, &str)| files.contains(&Value::from(path).to_string());
    first.contains(READ_MANY) || first.split_once(READ).is_some_and(named)
}

/// Run a script: what to say about it, and the commands it gave. When it fails,
/// why in short, and with what it printed.
pub fn script(s: &State, now: u64, code: &str) -> Result<(String, Vec<Value>), (String, String)> {
    let host = Noting::new(s, now);
    let ran = fos_app::script(code, &host);
    let printed = if ran.printed.is_empty() { "It printed nothing.".into() } else { format!("It printed:\n{}", ran.printed) };
    let note = host.note();
    match ran.error {
        Some(e) => Err((host.short(&e), format!("{note}The script failed, so none of its commands ran: {e}\n{printed}"))),
        None => Ok((format!("{note}The script is done. {printed}"), ran.commands)),
    }
}

/// Use an app that isn't part of the system, and tell what happens.
pub fn try_app(s: &State, now: u64, code: &str, saved: &Value, inputs: &[Trial]) -> Result<String, (String, String)> {
    let host = Noting::new(s, now);
    let mut out = String::new();
    let failed = trials(&host, code, saved, inputs, &mut out).err();
    let out = host.note() + &out;
    match failed {
        Some(e) => Err((host.short(&e), format!("{out}\nThen it failed: {e}"))),
        None => Ok(out),
    }
}

fn trials(host: &Noting, code: &str, saved: &Value, inputs: &[Trial], out: &mut String) -> Result<(), String> {
    let (mut app, did) = App::start(code, saved, host)?;
    *out = "It starts.".into();
    tell(&did.commands, &did.printed, out);
    let mut cost = 0;
    for trial in inputs.iter().take(TRIALS) {
        let (input, times) = trial.input()?;
        let before = app.vars.clone();
        let (mut commands, mut printed) = (Vec::new(), String::new());
        let times = times.min(MAX_TICKS);
        *out += &format!("\n- {}{}: ", input.describe(), if times > 1 { format!(", {times} times") } else { String::new() });
        for _ in 0..times {
            let did: Did = app.input(host, input.clone())?;
            cost += did.cost;
            commands.extend(did.commands.into_iter().take(20usize.saturating_sub(commands.len())));
            printed += cut(&did.printed, 2000usize.saturating_sub(printed.len())).as_str();
            if cost > TRIAL_COST {
                return Err("trying this out takes too long: give fewer inputs".into());
            }
        }
        *out += &explain(&before, &app.vars);
        tell(&commands, &printed, out);
    }
    if inputs.len() > TRIALS {
        *out += &format!("\nOnly the first {TRIALS} inputs were tried.");
    }
    let shown = app.view(host)?;
    *out += &format!("\nIts variables then: {}\nWhat it shows then: {}", app.vars, json!(shown));
    Ok(())
}

fn tell(commands: &[Value], printed: &str, out: &mut String) {
    for c in commands {
        let wrong = serde_json::from_value::<Command>(c.clone()).err().map_or(String::new(), |e| format!(", which isn't right: {e}"));
        *out += &format!(" It gives {}{wrong}.", brief(c));
    }
    if !printed.is_empty() {
        *out += &format!(" It prints: {}", printed.trim_end());
    }
}

/// An app's code, or a view's tree, to work on as a file.
pub fn source(s: &State, name: &str) -> String {
    match s.views.get(name) {
        Some(v) if v.is_app() => v.code.clone(),
        _ => describe(s, name, s.now, usize::MAX)["tree"].to_string(),
    }
}

impl Trial {
    fn input(&self) -> Result<(Input, u32), String> {
        Ok(match self {
            Trial { key: Some(k), .. } => (Input::Key(k.clone()), 1),
            Trial { ticks: Some(n), .. } => (Input::Tick, *n),
            Trial { event: Some(e), .. } => (Input::Event(e.clone()), 1),
            Trial { press, .. } if press.button.is_some() || press.at.is_some() => (Input::Press(press.clone()), 1),
            _ => return Err("an input has a key, ticks, an event, a button, or a place to press with at".into()),
        })
    }
}
