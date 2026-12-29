//! What is worth showing of T3 Code's threads and of what is in them, and since
//! which version it's like that.
use crate::{clip, id_text, text, word};
use alloc::{
    string::{String, ToString},
    vec::Vec,
};
use fos_json::{json, Map, Value};

/// Most of a message to show. The rest can be asked for.
const MAX_SAYS: usize = 24 << 10;
const MAX_USER: usize = 6 << 10;
const MAX_THOUGHT: usize = 1500;
/// How often a text can grow before all of it is sent again to whoever is that far behind.
const GROWTHS: usize = 200;

/// A value, and the version in which it last changed.
#[derive(Default)]
pub struct Published {
    pub version: u64,
    pub value: Value,
}

impl Published {
    /// True if this changed it.
    pub fn set(&mut self, value: Value, version: u64) -> bool {
        let new = self.version == 0 || self.value != value;
        if new {
            (self.value, self.version) = (value, version);
        }
        new
    }
}

/// The fields of a thread in the list that anything here reads.
const FIELDS: [&str; 25] = [
    "id", "projectId", "title", "status", "modelSelection", "runtimeMode", "interactionMode", "branch", "worktreePath",
    "lineage", "activeRunId", "pendingRuntimeRequest", "activityRunStartedAt", "latestUserMessageAt", "latestRunCompletedAt",
    "hasActionableProposedPlan", "createdAt", "archivedAt", "deletedAt", "settledOverride", "snoozedUntil", "pinnedAt",
    "lastVisitedAt", "lastError", "pendingBackgroundTasks",
];

/// Take over the fields that we read. What isn't in `from` stays.
pub fn merge(into: &mut Map, from: &Value) {
    for field in FIELDS {
        let Some(v) = from.get(field) else { continue };
        let v = match field {
            "pendingBackgroundTasks" => json!(v.as_array().map_or(0, Vec::len)),
            "modelSelection" => model(v),
            "title" | "branch" | "worktreePath" | "lastError" if v.is_string() => json!(clip(text(v), 400)),
            _ => v.clone(),
        };
        into.insert(field.into(), v);
    }
}

/// The model that a thread uses, with at most a few options.
pub fn model(v: &Value) -> Value {
    let options: Vec<Value> = v["options"].as_array().into_iter().flatten().take(8).map(|o| {
        let value = if o["value"].as_bool().is_some() { o["value"].clone() } else { word(&o["value"]) };
        json!({"id": word(&o["id"]), "value": value})
    }).collect();
    json!({"instance": word(&v["instanceId"]), "model": word(&v["model"]), "options": options})
}

/// What people call the model of a thread, and how hard it thinks, from what its server offers.
pub fn called(config: &Value, model: &Value) -> Value {
    let all = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let agent = all(&config["agents"]).into_iter().find(|a| a["instance"] == model["instance"]).unwrap_or_default();
    let found = all(&agent["models"]).into_iter().find(|m| m["model"] == model["model"]).unwrap_or_default();
    let effort = all(&found["options"]).into_iter().find(|o| text(&o["id"]).to_ascii_lowercase().contains("effort"));
    let effort = effort.and_then(|o| {
        let chosen = all(&model["options"]).into_iter().find(|c| c["id"] == o["id"]).map_or(o["usual"].clone(), |c| c["value"].clone());
        all(&o["choices"]).into_iter().find(|c| c["id"] == chosen).map(|c| c["label"].clone())
    });
    json!({"agent": agent["name"].as_str().or(model["instance"].as_str()), "model": found["name"].as_str().or(model["model"].as_str()), "effort": effort})
}

/// Milliseconds since 1970, from a time such as "2026-12-28T12:13:35.642Z".
pub fn time(v: &Value) -> Option<u64> {
    let s = v.as_str()?;
    let part = |from: usize, to: usize| s.get(from..to)?.parse::<u64>().ok();
    let (y, m, d) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    let (hour, min, sec) = (part(11, 13)?, part(14, 16)?, part(17, 19)?);
    if !(1970..3000).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Days since 1970, counting years from March so that a leap day comes last.
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = y * 365 + y / 4 - y / 100 + y / 400 + (m * 153 + 2) / 5 + d - 1 - 719_468;
    Some((((days * 24 + hour) * 60 + min) * 60 + sec) * 1000 + part(20, 23).unwrap_or(0))
}

/// Whether a run or thread with this status is being worked on.
pub fn busy(status: &str) -> bool {
    matches!(status, "queued" | "preparing" | "starting" | "running" | "waiting")
}

/// The thread that this one is a side chat of, if it's one.
pub fn beside(lineage: &Value) -> Option<String> {
    id_text(&lineage["parentThreadId"]).filter(|_| lineage["sideChat"] == true)
}

/// A thread for the list, whether it's settled, and when something last happened. `None` if it doesn't belong there.
pub fn thread(t: &Map, machine: &str, config: &Value) -> Option<(bool, u64, Value)> {
    let get = |name: &str| t.get(name).unwrap_or(&Value::Null);
    if !get("archivedAt").is_null() || !get("deletedAt").is_null() {
        return None;
    }
    let request = get("pendingRuntimeRequest");
    // Its parent speaks for it, unless it needs something.
    if get("lineage")["relationshipToParent"] == "subagent" && request.is_null() {
        return None;
    }
    let status = text(get("status"));
    let state = match status {
        _ if !request.is_null() => "asks",
        s if busy(s) => "works",
        "failed" => "failed",
        _ if *get("hasActionableProposedPlan") == true => "plan",
        _ => "idle",
    };
    let ended = time(get("latestRunCompletedAt")).unwrap_or(0);
    let at = ended.max(time(get("latestUserMessageAt")).unwrap_or(0)).max(time(get("createdAt")).unwrap_or(0));
    let settled = get("settledOverride") == "settled";
    let mut row = json!({
        "id": id_text(get("id"))?, "title": clip(text(get("title")), 160), "project": word(get("projectId")), "machine": machine,
        "state": state, "at": at, "with": called(config, get("modelSelection"))["model"],
    });
    let mut also = |name: &str, v: Value| drop(row.as_object_mut().map(|o| o.insert(name.into(), v)));
    if !request.is_null() {
        also("asks", word(&request["kind"]));
    }
    if get("branch").is_string() {
        also("branch", get("branch").clone());
    }
    if let Some(of) = beside(get("lineage")) {
        also("side", json!(of));
    }
    if settled {
        also("settled", json!(true));
    }
    if !get("pinnedAt").is_null() {
        also("pinned", json!(true));
    }
    if let Some(until) = time(get("snoozedUntil")) {
        also("snoozed", json!(until));
    }
    // Only an end that nobody saw is news.
    if !settled && ended > time(get("lastVisitedAt")).unwrap_or(0) && matches!(status, "completed" | "failed") {
        also("unread", json!(true));
    }
    if let (true, Some(since)) = (busy(status), time(get("activityRunStartedAt"))) {
        also("since", json!(since));
    }
    if state == "failed" && get("lastError").is_string() {
        also("error", json!(clip(text(get("lastError")), 300)));
    }
    Some((settled, at, row))
}

pub fn project(p: &Value, machine: &str) -> Option<Value> {
    if !p["archivedAt"].is_null() {
        return None;
    }
    Some(json!({"id": id_text(&p["id"])?, "title": clip(text(&p["title"]), 100), "folder": clip(text(&p["workspaceRoot"]), 300), "machine": machine}))
}

/// The same few letters every time for the same id.
pub fn short(id: &str) -> String {
    let hash = id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    alloc::format!("{hash:x}")
}

/// What T3 Code says about an item somewhere else than in it: that it's a message that waits for its
/// turn, what someone decided about what it asks, that a refusal can say what to do instead, and
/// whether the conversation can go back to before it, also with its files.
const MARKS: [&str; 4] = ["waits", "decided", "advice", "back"];

pub const TURN: u64 = 1_000_000;

/// Something in a conversation.
pub struct Item {
    /// What we call it. T3 Code's own ids are longer than most of what they stand for.
    pub id: String,
    pub real: String,
    /// The question that it asks.
    pub request: Option<String>,
    /// The version in which it came.
    pub born: u64,
    pub ordinal: u64,
    /// The thread that it was forked from with this in it. Turns have their own numbers there.
    pub from: Option<String>,
    pub run: Option<String>,
    /// A message whose turn hasn't come yet. T3 Code has no item for it until then.
    pub early: bool,
    fields: Published,
    text: String,
    /// The version in which its text last changed, other than by growing.
    set: u64,
    /// How long the text was from each version on, starting with `set`.
    grown: Vec<(u64, usize)>,
}

impl Item {
    pub fn new(raw: &Value, version: u64) -> Option<Item> {
        let (real, (mut fields, text)) = (id_text(&raw["id"])?, trim(raw)?);
        // T3 Code counts the items of each turn from a million times its number on.
        if let Some(turn) = raw["ordinal"].as_u64().map(|o| o / TURN).filter(|t| *t > 0) {
            fields["t"] = json!(turn);
        }
        let mut item = Item {
            id: short(&real),
            real,
            request: id_text(&raw["requestId"]),
            born: version,
            ordinal: raw["ordinal"].as_u64().unwrap_or(0),
            from: None,
            run: id_text(&raw["runId"]),
            early: false,
            fields: Published::default(),
            text: String::new(),
            set: version,
            grown: Vec::new(),
        };
        item.update(fields, text, version);
        Some(item)
    }

    /// An item as it stands in a conversation, which can have come along from another thread.
    pub fn placed(row: &Value, version: u64) -> Option<Item> {
        let mut item = Item::new(&row["item"], version)?;
        if row["visibility"] == "inherited" {
            item.from = id_text(&row["item"]["threadId"]);
            let turn = item.run.as_deref().map(short);
            item.fields.value["t"] = json!(turn);
        }
        Some(item)
    }

    /// Take over another state of the same item. True if anything changed.
    pub fn take(&mut self, other: Item, version: u64) -> bool {
        (self.ordinal, self.from, self.run, self.early) = (other.ordinal, other.from, other.run, other.early);
        self.update(other.fields.value, other.text, version)
    }

    fn update(&mut self, mut fields: Value, text: String, version: u64) -> bool {
        let new = self.write(text, version);
        if self.text.len() > self.most(&fields) {
            fields["more"] = json!(true);
        }
        for name in MARKS {
            if let Some(v) = self.fields.value.get(name) {
                fields[name] = v.clone();
            }
        }
        self.fields.set(fields, version) | new
    }

    fn write(&mut self, text: String, version: u64) -> bool {
        if text == self.text && !self.grown.is_empty() {
            return false;
        }
        let grows = !self.grown.is_empty() && text.starts_with(&self.text) && self.grown.len() < GROWTHS;
        if !grows {
            self.set = version;
            self.grown.clear();
        }
        self.grown.push((version, text.len()));
        self.text = text;
        true
    }

    /// More of its text arrived, that starts at this many UTF-16 units. False if something before it is missing.
    pub fn grow(&mut self, offset: usize, chunk: &str, done: bool, version: u64) -> bool {
        let mut units = 0;
        let mut at = 0;
        for c in self.text.chars() {
            if units >= offset {
                break;
            }
            units += c.len_utf16();
            at += c.len_utf8();
        }
        if units != offset {
            return false;
        }
        let mut new = String::from(&self.text[..at]);
        new += chunk;
        let mut fields = self.fields.value.clone();
        if let (true, Some(o)) = (done, fields.as_object_mut()) {
            o.remove("live");
        }
        self.update(fields, new, version);
        true
    }

    /// Note one of `MARKS`, or that it isn't so any more.
    pub fn mark(&mut self, name: &str, value: Option<Value>, version: u64) -> bool {
        let mut fields = self.fields.value.clone();
        let Some(o) = fields.as_object_mut() else { return false };
        match value {
            Some(v) => drop(o.insert(name.into(), v)),
            None => drop(o.remove(name)),
        }
        self.fields.set(fields, version)
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn kind(&self) -> &str {
        text(&self.fields.value["k"])
    }

    fn most(&self, fields: &Value) -> usize {
        match text(&fields["k"]) {
            "user" => MAX_USER,
            "thought" => MAX_THOUGHT,
            _ => MAX_SAYS,
        }
    }

    /// As much of the text as is shown.
    fn shown(&self) -> &str {
        &self.text[..self.text.floor_char_boundary(self.most(&self.fields.value))]
    }

    pub fn whole(&self) -> Value {
        let mut v = json!({"id": self.id});
        if let (Some(o), Some(fields)) = (v.as_object_mut(), self.fields.value.as_object()) {
            o.extend(fields.clone());
            if !self.text.is_empty() {
                o.insert("text".into(), json!(self.shown()));
            }
        }
        v
    }

    /// What is new after this version. With `k`, it has all fields. `add` goes at the end of the text.
    pub fn since(&self, version: u64) -> Option<Value> {
        if self.born > version {
            return Some(self.whole());
        }
        let mut v = json!({"id": self.id});
        let o = v.as_object_mut()?;
        if self.fields.version > version {
            o.extend(self.fields.value.as_object()?.clone());
        }
        let shown = self.shown();
        if self.set > version {
            o.insert("text".into(), json!(shown));
        } else {
            let had = self.grown.iter().rev().find(|(v, _)| *v <= version).map_or(0, |(_, len)| *len);
            if had < shown.len() {
                o.insert("add".into(), json!(shown[had..]));
            }
        }
        (o.len() > 1).then_some(v)
    }
}

fn state(raw: &Value) -> &'static str {
    match text(&raw["status"]) {
        "failed" if raw["exitCode"] == -1 => "stopped",
        _ if raw["outputIndicatesFailure"] == true || raw["exitCode"].as_i64().is_some_and(|c| c != 0) => "failed",
        // Nobody let it run, or someone stopped it. One that failed by itself says with which number.
        "failed" if raw["type"] == "command_execution" && raw["exitCode"].is_null() => "refused",
        "pending" | "running" => "runs",
        "waiting" => "waits",
        "failed" => "failed",
        "interrupted" | "cancelled" => "stopped",
        _ => "done",
    }
}

/// The first line of a text, for a line in a list.
fn line(s: &str, max: usize) -> String {
    clip(s.trim().lines().next().unwrap_or("").trim(), max)
}

/// The most telling part of what a tool was given.
fn given(input: &Value) -> String {
    let known = ["description", "command", "file_path", "path", "pattern", "query", "url", "title", "name", "prompt", "message"];
    let found = known.iter().find_map(|k| input[*k].as_str()).or(input.as_str());
    found.map_or_else(String::new, |s| line(s, 200))
}

/// A path without its way back up.
fn straight(path: &str) -> String {
    if !path.contains("/..") {
        return path.into();
    }
    let mut out: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            ".." if out.last().is_some_and(|p| !matches!(*p, "" | "..")) => drop(out.pop()),
            ".." if out == [""] => {}
            _ => out.push(part),
        }
    }
    out.join("/")
}

/// The name of a tool as people would say it. Those of other programs begin with `mcp__` and whose they are.
fn called_by(tool: &str) -> String {
    let Some((whose, name)) = tool.strip_prefix("mcp__").and_then(|t| t.split_once("__")) else { return tool.into() };
    alloc::format!("{} of {}", name.replace('_', " "), whose.replace('_', " "))
}

/// What a shell was started for. Some agents start one for each command: `/bin/bash -lc 'npm test'`. If
/// it isn't certain where that ends, it stays as it is.
fn script(command: &str) -> String {
    let known = || {
        let (shell, rest) = command.trim().split_once(' ')?;
        let rest = rest.trim_start();
        let script = ["-lc ", "-c "].iter().find_map(|o| rest.strip_prefix(o))?.trim();
        if !matches!(shell.rsplit('/').next()?, "bash" | "sh" | "zsh" | "dash") {
            return None;
        }
        if let Some(inside) = script.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
            let parts = inside.replace("'\\''", "\0");
            return (!parts.contains('\'')).then(|| parts.replace('\0', "'"));
        }
        if let Some(inside) = script.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
            let (mut out, mut rest) = (String::new(), inside.chars());
            while let Some(c) = rest.next() {
                match c {
                    '"' => return None,
                    '\\' => match rest.next()? {
                        c @ ('"' | '\\' | '$' | '`') => out.push(c),
                        c => out.extend(['\\', c]),
                    },
                    c => out.push(c),
                }
            }
            return Some(out);
        }
        (!script.contains([' ', '\'', '"', '\\'])).then(|| script.into())
    };
    known().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| command.into())
}

#[test]
fn shells_are_left_out() {
    for (command, shows) in [
        ("/bin/bash -lc 'npm test'", "npm test"), ("bash -lc \"echo \\\"a\\\" \\n\"", "echo \"a\" \\n"), ("sh -c ls", "ls"), ("zsh -lc 'it'\\''s'", "it's"),
        ("bash -lc 'a' 'b'", "bash -lc 'a' 'b'"), ("bash -lc \"a\" \"b\"", "bash -lc \"a\" \"b\""), ("bash x.sh", "bash x.sh"), ("bash -lc ''", "bash -lc ''"), ("rg -c x", "rg -c x"),
    ] {
        assert_eq!(script(command), shows);
    }
}

fn note(text: String) -> Option<(Value, String)> {
    (!text.is_empty()).then(|| (json!({"k": "note"}), text))
}

/// The fields and the text of an item, or `None` if it's nothing to show.
fn trim(raw: &Value) -> Option<(Value, String)> {
    let did = |what: &str, name: String| Some((json!({"k": "did", "what": what, "name": name, "state": state(raw)}), String::new()));
    let live = |mut v: Value| {
        if raw["streaming"] == true {
            v["live"] = json!(true);
        }
        v
    };
    let open = matches!(text(&raw["status"]), "waiting" | "running" | "pending");
    match text(&raw["type"]) {
        "user_message" => {
            let mut v = json!({"k": "user"});
            // Whoever sent it from here knows by this that it arrived.
            if let Some(id) = text(&raw["messageId"]).strip_prefix(crate::OURS) {
                v["sent"] = json!(clip(id, 80));
            }
            if raw["createdBy"] != "user" {
                v["by"] = json!("agent");
            }
            let files: Vec<String> = raw["attachments"].as_array().into_iter().flatten().take(20).map(|a| line(text(&a["name"]), 100)).collect();
            if !files.is_empty() {
                v["files"] = json!(files);
            }
            let pictures = crate::pictures::sent(&raw["attachments"]);
            if !pictures.is_empty() {
                v["pictures"] = json!(pictures);
            }
            Some((v, text(&raw["text"]).into()))
        }
        "assistant_message" => Some((live(json!({"k": "says"})), text(&raw["text"]).into())),
        "reasoning" if text(&raw["text"]).trim().is_empty() => None,
        "reasoning" => Some((live(json!({"k": "thought"})), text(&raw["text"]).into())),
        "proposed_plan" => Some((live(json!({"k": "plan"})), text(&raw["markdown"]).into())),
        "todo_list" => {
            let steps: Vec<Value> = raw["steps"].as_array().into_iter().flatten().take(60).map(|s| {
                let state = match text(&s["status"]) { "completed" => "done", "running" => "runs", _ => "waits" };
                json!({"text": line(text(&s["text"]), 200), "state": state})
            }).collect();
            Some((json!({"k": "todo", "steps": steps}), String::new()))
        }
        "approval_request" => {
            let options: Vec<Value> = raw["options"].as_array().into_iter().flatten().take(8).map(|o| {
                json!({"decision": word(&o["decision"]), "label": line(text(&o["label"]), 100), "warning": line(text(&o["warning"]), 200)})
            }).collect();
            let v = json!({"k": "ask", "ask": "approval", "about": word(&raw["requestKind"]), "why": line(text(&raw["reason"]), 400), "options": options, "open": open});
            Some((v, clip(text(&raw["prompt"]), 4000)))
        }
        "user_input_request" => {
            let questions: Vec<Value> = raw["questions"].as_array().into_iter().flatten().take(8).map(|q| {
                let options: Vec<Value> = q["options"].as_array().into_iter().flatten().take(12).map(|o| {
                    json!({"label": line(text(&o["label"]), 200), "about": clip(text(&o["description"]), 400), "value": clip(text(o.get("value").unwrap_or(&o["label"])), 2000)})
                }).collect();
                json!({"id": clip(text(&q["id"]), 2000), "title": line(text(&q["header"]), 100), "question": clip(text(&q["question"]), 2000), "many": q["multiSelect"] == true, "own": q["allowCustomAnswer"] != false, "options": options})
            }).collect();
            let mut v = json!({"k": "ask", "ask": "question", "questions": questions, "open": open});
            if let Some(answers) = raw["questionAnswer"]["answers"].as_object() {
                let one = |a: &Value| a.as_str().map_or_else(|| a.to_string(), String::from);
                let said = answers.values().map(|a| a.as_array().map_or_else(|| one(a), |all| all.iter().map(one).collect::<Vec<_>>().join(", ")));
                v["answers"] = json!(said.take(8).map(|s| clip(&s, 300)).collect::<Vec<_>>());
            }
            Some((v, String::new()))
        }
        // T3 Code's own doing, and only worth a word while it takes time or when it failed.
        "command_execution" if text(&raw["id"]).contains("workspace-preparation") => match state(raw) {
            "done" => None,
            "failed" => Some((json!({"k": "error"}), "Its folder couldn't be prepared.".into())),
            _ => did("preparing", "its folder".into()),
        },
        "command_execution" => {
            let input = &script(text(&raw["input"]));
            let (mut v, t) = did("ran", line(raw["description"].as_str().filter(|s| !s.is_empty()).unwrap_or(input), 200))?;
            v["detail"] = json!(clip(input.trim(), 300));
            Some((v, t))
        }
        "file_change" => {
            let what = match text(&raw["operation"]) { "create" => "created", "delete" => "deleted", "move" => "moved", _ => "edited" };
            let (mut v, t) = did(what, clip(&straight(text(&raw["fileName"])), 300))?;
            if raw["additions"].as_u64().is_some() || raw["deletions"].as_u64().is_some() {
                (v["plus"], v["minus"]) = (json!(raw["additions"].as_u64().unwrap_or(0)), json!(raw["deletions"].as_u64().unwrap_or(0)));
            }
            Some((v, t))
        }
        "file_search" => did("searched", line(text(&raw["pattern"]), 200)),
        "web_search" => did("looked up", line(text(&raw["patterns"][0]), 200)),
        // What these ask, plan or list is an item of its own.
        "dynamic_tool" if matches!(text(&raw["toolName"]), "AskUserQuestion" | "ExitPlanMode" | "EnterPlanMode" | "TodoWrite") => None,
        "dynamic_tool" => {
            let tool = text(&raw["toolName"]);
            let path = raw["input"]["file_path"].as_str().or(raw["input"]["path"].as_str());
            if let (true, Some(path)) = (matches!(tool.to_ascii_lowercase().as_str(), "read" | "read_file" | "view"), path) {
                return did("read", clip(path, 300));
            }
            let (mut v, t) = did("used", line(&called_by(tool), 100))?;
            v["detail"] = json!(given(&raw["input"]));
            Some((v, t))
        }
        "subagent" => {
            let (mut v, t) = did("delegated", line(raw["title"].as_str().filter(|s| !s.is_empty()).unwrap_or(text(&raw["prompt"])), 200))?;
            if let Some(child) = id_text(&raw["childThreadId"]) {
                v["thread"] = json!(child);
            }
            Some((v, t))
        }
        "checkpoint" => {
            let list = raw["files"].as_array();
            let sum = |name: &str| list.into_iter().flatten().filter_map(|f| f[name].as_u64()).sum::<u64>();
            let total = &raw["filesTotal"];
            let count = total["count"].as_u64().unwrap_or(list.map_or(0, Vec::len) as u64);
            if count == 0 {
                return None;
            }
            let files: Vec<String> = list.into_iter().flatten().take(12).map(|f| clip(text(&f["path"]), 200)).collect();
            let (plus, minus) = (total["additions"].as_u64().unwrap_or_else(|| sum("additions")), total["deletions"].as_u64().unwrap_or_else(|| sum("deletions")));
            Some((json!({"k": "changed", "count": count, "plus": plus, "minus": minus, "files": files}), String::new()))
        }
        "error" => Some((json!({"k": "error"}), clip(text(&raw["failure"]["message"]), 2000))),
        "run_interrupt_result" => note("Stopped.".into()),
        "system_notice" => note(clip(text(&raw["message"]), 1000)),
        "notification" => note(clip(text(&raw["summary"]), 1000)),
        "fork" => note("Forked from another thread.".into()),
        "compaction" => note("The conversation got long, so what came before was summarized for the agent.".into()),
        "handoff" => note(alloc::format!("Handed over to {}.", raw["toModel"].as_str().or(raw["toProviderInstanceId"].as_str()).map_or("another agent".into(), |s| clip(s, 100)))),
        kind @ ("secret_request" | "link_request" | "handoff_request" | "feedback_request") if open => {
            let what = match kind { "secret_request" => "a secret", "link_request" => "to link another computer", "handoff_request" => "to move to another computer", _ => "to send feedback" };
            Some((json!({"k": "note", "open": true}), alloc::format!("It asks for {what}. That can only be answered in T3 Code itself.")))
        }
        _ => None,
    }
}

/// All there is to an item, as text to read.
pub fn detail(raw: &Value) -> String {
    let pretty = |v: &Value| v.as_str().map_or_else(|| fos_json::to_string_pretty(v), ToString::to_string);
    let parts: Vec<String> = match text(&raw["type"]) {
        "command_execution" => alloc::vec![alloc::format!("$ {}", script(text(&raw["input"])).trim()), text(&raw["output"]).into()],
        "file_change" if raw["diffStr"].is_string() => alloc::vec![text(&raw["diffStr"]).into()],
        "file_change" => {
            let side = |name: &str, sign: &str| text(&raw[name]).lines().map(|l| alloc::format!("{sign}{l}")).collect::<Vec<_>>().join("\n");
            alloc::vec![text(&raw["fileName"]).into(), side("oldStr", "-"), side("newStr", "+")]
        }
        "file_search" => raw["results"].as_array().into_iter().flatten().map(|r| {
            alloc::format!("{}{} {}", text(&r["fileName"]), r["line"].as_u64().map_or(String::new(), |n| alloc::format!(":{n}")), text(&r["preview"]))
        }).collect(),
        "web_search" => raw["results"].as_array().into_iter().flatten().map(|r| alloc::format!("{}\n{}\n{}\n", text(&r["title"]), text(&r["url"]), text(&r["snippet"]))).collect(),
        "dynamic_tool" => alloc::vec![pretty(&raw["input"]), if raw["output"].is_null() { String::new() } else { pretty(&raw["output"]) }],
        "subagent" => alloc::vec![text(&raw["prompt"]).into(), text(&raw["result"]).into()],
        "checkpoint" => raw["files"].as_array().into_iter().flatten().map(|f| alloc::format!("{} +{} -{}", text(&f["path"]), f["additions"], f["deletions"])).collect(),
        "proposed_plan" => alloc::vec![text(&raw["markdown"]).into()],
        _ => alloc::vec![text(&raw["text"]).into()],
    };
    parts.into_iter().filter(|p| !p.trim().is_empty()).collect::<Vec<_>>().join("\n")
}
