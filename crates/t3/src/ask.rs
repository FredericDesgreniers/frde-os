//! What an app can ask, as addresses, and which of T3 Code's requests that becomes.
//!
//! Everything that changes something carries an `id` that the app chose, and T3
//! Code ignores one that it has seen. So asking again never does it twice.
use crate::{clip, files::attached, id_text, rows, text, window, word, Bridge, Reading, Ticket, OURS, WATCH_MS};
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use fos_json::{json, Value};

/// Most of one long text in an answer.
const PAGE: usize = 24 << 10;
/// Files in one list of changes.
const MAX_FILES: usize = 100;
/// Places in a thread that a search shows.
const MAX_FOUND: usize = 30;
/// How many pages back one search looks.
const MAX_PAGES: usize = 60;
/// How long the words of a terminal wait for the end of a command.
const SETTLE_MS: u64 = 10_000;
/// How long the first answer waits until there is something to show.
const FIRST_MS: u64 = 15_000;
pub(crate) const MAX_TEXT: usize = 60 << 10;

/// One question: `GET` to know something, `PUT` to make it so.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    pub method: String,
    /// Such as `t3://threads`.
    pub url: String,
    pub body: String,
    /// Wait until there is something new.
    pub watch: bool,
}

impl From<&Value> for Ask {
    /// As the machine sends it. What isn't there is empty, and refused later.
    fn from(v: &Value) -> Ask {
        let text = |name: &str| v[name].as_str().unwrap_or("").into();
        Ask { method: text("method"), url: text("url"), body: text("body"), watch: v["watch"] == true }
    }
}

impl Ask {
    /// Whether it can wait until someone pairs. Whoever knows threads already has to hear that they're gone.
    pub fn can_wait(&self) -> bool {
        self.watch && !self.url.contains("after=")
    }

    /// The answer when there is no computer to ask. Whoever waits has only seen nothing new.
    pub fn unpaired(&self) -> (u16, String) {
        if self.can_wait() { (204, String::new()) } else { (424, "this computer isn't paired with T3 Code yet".into()) }
    }

    /// Whether it wants the person to be asked for a pairing link. What they answer is a key, so it's
    /// asked for outside of the machine and never told here.
    pub fn wants_pairing(&self) -> bool {
        self.method == "PUT" && self.url == "t3://pairing"
    }

    /// Whether it wants the person to choose files, which the page that shows the machine does.
    pub fn wants_files(&self) -> bool {
        self.method == "PUT" && self.url == "t3://files"
    }
}

pub(crate) type No = (u16, String);

fn no<T>(status: u16, why: &str) -> Result<T, No> {
    Err((status, why.into()))
}

pub(crate) fn decode(s: &str) -> Option<String> {
    let mut out = Vec::new();
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'%' => (char::from(bytes.next()?).to_digit(16)? * 16 + char::from(bytes.next()?).to_digit(16)?) as u8,
            b'+' => b' ',
            b => b,
        });
    }
    String::from_utf8(out).ok()
}

/// An id in the form that T3 Code gives threads, that is always the same for the same word.
fn uuid(word: &str) -> String {
    let hash = |start: u64| word.bytes().fold(start, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(5));
    let (a, b) = (hash(0xcbf2_9ce4_8422_2325), hash(0x8422_2325_cbf2_9ce4));
    format!("{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}", a >> 32, (a >> 16) & 0xffff, a & 0xfff, 0x8000 | (b >> 50), b & 0xffff_ffff_ffff)
}

impl Bridge {
    pub(crate) fn read(&mut self, now: u64, ask: &Ask) -> Result<Ticket, No> {
        let path = ask.url.strip_prefix("t3://").ok_or((400, "that isn't an address of T3 Code".to_string()))?;
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let steps: Option<Vec<String>> = path.trim_end_matches('/').split('/').map(decode).collect();
        let steps = steps.ok_or((400, "that address is garbled".to_string()))?;
        let given = |name: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|(n, _)| *n == name).and_then(|(_, v)| decode(v));
        let steps: Vec<&str> = steps.iter().map(String::as_str).collect();
        // Only questions with a version to compare with can wait for something new.
        let after = given("after");
        let watch = ask.watch && after.is_some();
        let until = now + if watch { WATCH_MS } else { FIRST_MS };
        match (ask.method.as_str(), &steps[..]) {
            ("GET", ["threads"]) => Ok(Ticket::List { after, watch, until }),
            ("GET", ["threads", id]) => {
                if self.home(id).is_none() && self.machines.iter().all(|m| m.synced) {
                    return no(404, "there's no such thread");
                }
                self.follow(now, id);
                Ok(Ticket::Thread { id: id.to_string(), after, watch, until })
            }
            ("GET", ["threads", id, "before", item]) => self.before(now, id, item),
            ("GET", ["threads", id, "items", item]) => {
                let from = given("from").and_then(|f| f.parse().ok()).unwrap_or(0);
                let (machine, item) = (self.place(id)?, self.item(id, item)?);
                let (home, real) = (item.from.clone().unwrap_or(id.to_string()), item.real.clone());
                Ok(self.wait(now, machine, "orchestration.getTurnItem", json!({"threadId": home, "itemId": real}), Reading::Item { from }))
            }
            ("GET", ["threads", id, "changes"]) => {
                let (machine, file) = (self.place(id)?, given("file"));
                if let Some(item) = given("item") {
                    let item = self.item(id, &item)?;
                    let own = || item.run.as_ref().and_then(|r| self.open.get(*id)?.runs.get(r)?["ordinal"].as_u64());
                    let turn = if item.from.is_some() { Some(item.ordinal / rows::TURN) } else { own() }.filter(|t| *t > 0);
                    let home = item.from.clone().unwrap_or(id.to_string());
                    let turn = turn.ok_or((404, "T3 Code didn't keep what that turn changed".to_string()))?;
                    let payload = json!({"threadId": home, "fromTurnCount": turn - 1, "toTurnCount": turn});
                    return Ok(self.wait(now, machine, "orchestration.getTurnDiff", payload, Reading::Turn { file }));
                }
                let folder = self.folder(machine, id).ok_or((404, "its folder isn't known".to_string()))?;
                Ok(self.wait(now, machine, "review.getDiffPreview", json!({"cwd": folder}), Reading::Changes { file }))
            }
            ("GET", ["threads", id, "find"]) => {
                self.follow(now, id);
                if self.open.get(*id).is_none_or(|o| !o.synced) {
                    return no(503, "that thread isn't open yet");
                }
                let words = given("q").unwrap_or_default().trim().to_lowercase();
                if words.len() < 2 {
                    return no(400, "search for at least two letters");
                }
                let machine = self.place(id)?;
                Ok(match self.seek(id, &words, 0) {
                    Ok((status, text)) => Ticket::Answer(status, text),
                    Err((path, kind)) => self.wait(now, machine, "", json!(path), kind),
                })
            }
            ("GET", ["threads", id, "terminal", name]) => {
                self.place(id)?;
                let (key, words) = ((id.to_string(), terminal(name)?), given("words").is_some());
                self.follow_shell(now, &key, after.is_none());
                Ok(Ticket::Shell { key, after, watch, words: words.then_some(now), until: if words { now + SETTLE_MS } else { until } })
            }
            ("GET", ["folders"]) => {
                let machine = self.named(given("on").as_deref())?;
                // With a slash at the end it's what is in there, and without one what begins like that.
                let path = given("path").filter(|p| !p.trim().is_empty()).unwrap_or("~/".into());
                Ok(self.wait(now, machine, "filesystem.browse", json!({"partialPath": clip(path.trim(), 1000)}), Reading::Folders))
            }
            ("GET", ["search"]) => {
                let words = given("q").unwrap_or_default();
                if words.trim().len() < 2 {
                    return no(400, "search for at least two letters");
                }
                let machine = self.named(given("on").as_deref())?;
                Ok(self.wait(now, machine, "orchestration.searchThreads", json!({"query": clip(words.trim(), 150), "limit": 20}), Reading::Found))
            }
            ("GET", ["agents"]) => {
                let machine = self.named(given("on").as_deref())?;
                let m = &self.machines[machine];
                if m.config.is_null() {
                    return no(503, &self.missing(machine));
                }
                Ok(Ticket::Answer(200, m.config.to_string()))
            }
            ("GET", ["branches"]) => {
                let id = given("project").unwrap_or_default();
                let (machine, project) = self.project(&id)?;
                Ok(self.wait(now, machine, "vcs.listRefs", json!({"cwd": project["workspaceRoot"], "limit": 40}), Reading::Branches))
            }
            ("PUT", _) => {
                let body: Value = fos_json::from_str(&ask.body).ok().filter(Value::is_object).ok_or((400, "say what to do in JSON".to_string()))?;
                self.change(now, &steps, &body)
            }
            _ => no(404, "there's nothing at that address"),
        }
    }

    fn change(&mut self, now: u64, steps: &[&str], body: &Value) -> Result<Ticket, No> {
        // Without it, asking again could do something twice.
        let plain = |s: &&str| (6..=80).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        let id = body["id"].as_str().filter(plain).ok_or((400, "give this an `id` of its own: 6 to 80 letters and digits".to_string()))?;
        let command = format!("{OURS}{id}");
        let words = |name: &str| -> Result<String, No> {
            let s = text(&body[name]).trim();
            if s.is_empty() || s.len() > MAX_TEXT { no(400, &format!("`{name}` is missing or too long")) } else { Ok(s.into()) }
        };
        // A picture can say it all.
        let message = |files: &[Value]| if files.is_empty() || !text(&body["text"]).trim().is_empty() { words("text") } else { Ok(String::new()) };
        if let ["threads"] = steps {
            let files = attached(body)?;
            return self.launch(now, body, &command, &message(&files)?, files);
        }
        if let ["files", file] = steps {
            return self.take(now, file, body);
        }
        if let ["threads", thread, "terminal", name, what] = steps {
            return self.change_shell(now, (thread.to_string(), terminal(name)?), what, id, body);
        }
        if let ["projects"] = steps {
            let machine = self.named(body["on"].as_str())?;
            let (folder, project) = (clip(&words("folder")?, 1000), uuid(&command));
            let last = folder.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or("").to_string();
            let title = words("title").unwrap_or(last);
            let payload = json!({
                "type": "project.create", "commandId": command, "projectId": project, "title": clip(if title.is_empty() { &folder } else { &title }, 100),
                "workspaceRoot": folder, "createWorkspaceRootIfMissing": body["create"] == true,
            });
            return Ok(self.wait(now, machine, "projects.mutate", payload, Reading::Done(json!({"project": project}))));
        }
        let ["threads", thread, what] = steps else { return no(404, "there's nothing at that address") };
        let machine = self.place(thread)?;
        let known = &self.machines[machine].threads.get(*thread);
        let running = self.open.get(*thread).and_then(|o| o.active().map(|(id, _)| id.clone()));
        let running = running.or_else(|| id_text(known.as_ref()?.get("activeRunId")?));
        let item = || self.item(thread, text(&body["item"]));
        let run = || item()?.run.clone().ok_or((400, "that isn't a message that waits".to_string()));
        let more = match *what {
            "send" => {
                let files = attached(body)?;
                let mut v = json!({
                    "type": "message.dispatch", "creationSource": "web", "createdBy": "user", "messageId": command, "text": message(&files)?,
                    "attachments": files, "dispatchMode": {"type": "start_immediately"},
                });
                match body["how"].as_str().unwrap_or("auto") {
                    "queue" => v["dispatchMode"] = json!({"type": "queue_after_active"}),
                    how @ ("auto" | "steer" | "restart") => v["deliveryIntent"] = json!(how),
                    _ => return no(400, "`how` is auto, queue, steer or restart"),
                }
                // The first words of a side chat give it its name.
                if body["names"] == true {
                    v["titleSeed"] = json!(clip(text(&v["text"]).trim().lines().next().filter(|l| !l.is_empty()).unwrap_or("Side chat"), 80));
                }
                v
            }
            "stop" => match running {
                // What waits would begin at once otherwise, and whoever stops it wants quiet first.
                Some(run) => json!({"type": "run.interrupt", "runId": run, "holdQueue": true}),
                None => json!({"type": "thread.stop"}),
            },
            "answer" => {
                let request = item()?.request.clone().ok_or((400, "that isn't a question".to_string()))?;
                let mut v = json!({"type": "runtime-request.respond", "requestId": request});
                match (body["decision"].as_str(), body["answers"].is_object()) {
                    (Some("decline"), _) if request_says(body) => {
                        (v["decision"], v["feedback"]) = (json!("decline"), json!(words("text")?));
                    }
                    (Some(d @ ("accept" | "acceptForSession" | "acceptAlways" | "decline" | "cancel")), _) => v["decision"] = json!(d),
                    (None, true) => v["answers"] = body["answers"].clone(),
                    _ => return no(400, "give a `decision` or `answers`"),
                }
                v
            }
            // The turn that was stopped goes on.
            "resume" => {
                let stopped = self.open.get(*thread).and_then(|o| o.stopped().0.cloned());
                let run = stopped.ok_or((409, "nothing in that thread was stopped".to_string()))?;
                json!({
                    "type": "message.dispatch", "creationSource": "web", "createdBy": "user", "messageId": command, "text": "Continue where you left off.",
                    "attachments": [], "dispatchMode": {"type": "start_immediately"}, "manualContinuationOfRunId": run,
                })
            }
            // So does what waits behind it.
            "release" => json!({"type": "queue.resume"}),
            "edit" => json!({"type": "queued-run.edit", "runId": run()?, "text": words("text")?}),
            "back" => {
                let point = self.open.get(*thread).and_then(|o| o.before(o.items.iter().find(|i| body["item"] == *i.id)?));
                let point = point.ok_or((409, "T3 Code can't go back to before that".to_string()))?;
                json!({"type": "checkpoint.rollback", "scopeId": point.scope, "checkpointId": point.id, "restoreFiles": body["files"] == true})
            }
            "delete" => json!({"type": "thread.delete"}),
            "retitle" => json!({"type": "thread.metadata.update", "regenerateTitle": true}),
            "fork" | "side" => {
                let new = uuid(&command);
                let mut payload = json!({
                    "type": "thread.fork", "commandId": command, "createdBy": "user", "creationSource": "web", "sourceThreadId": thread, "targetThreadId": new,
                });
                if *what == "side" {
                    // It knows what was said so far, also while the thread works.
                    (payload["sourcePoint"], payload["sideChat"], payload["title"]) = (json!({"type": "latest_stable"}), json!(true), json!("Side chat"));
                } else {
                    let run = item()?.run.clone().ok_or((400, "that isn't an answer".to_string()))?;
                    let title = self.open.get(*thread).map_or("", |o| text(&o.thread["title"]));
                    (payload["sourcePoint"], payload["title"]) = (json!({"type": "run", "runId": run}), json!(format!("{} fork", clip(title, 190)).trim()));
                }
                self.found.insert(new.clone(), machine);
                return Ok(self.wait(now, machine, "orchestration.dispatchCommand", payload, Reading::Done(json!({"thread": new}))));
            }
            "unsettle" | "unsnooze" => json!({"type": format!("thread.{what}"), "reason": "user"}),
            "settle" | "archive" | "unarchive" | "pin" | "unpin" | "mark-unread" => json!({"type": format!("thread.{what}")}),
            "snooze" => json!({"type": "thread.snooze", "snoozedUntil": words("until")?}),
            "visit" => json!({"type": "thread.visit", "visitedAt": words("at")?, "opened": true}),
            "rename" => json!({"type": "thread.metadata.update", "title": clip(&words("title")?, 200)}),
            "model" => json!({"type": "thread.model-selection.set", "modelSelection": model(&body["model"])?}),
            "access" => json!({"type": "thread.runtime-mode.set", "runtimeMode": access(&body["access"])?}),
            "plan" => json!({"type": "thread.interaction-mode.set", "interactionMode": if body["on"] == true { "plan" } else { "default" }}),
            "unqueue" => json!({"type": "queued-run.cancel", "runId": run()?}),
            "hurry" => match running {
                Some(target) => json!({"type": "queued-message.promote-to-steer", "queuedRunId": run()?, "targetRunId": target}),
                None => json!({"type": "queued-run.start", "runId": run()?}),
            },
            _ => return no(404, "a thread can't do that"),
        };
        let mut payload = json!({"commandId": command, "threadId": thread});
        if let (Some(p), Value::Object(more)) = (payload.as_object_mut(), more) {
            p.extend(more);
        }
        Ok(self.wait(now, machine, "orchestration.dispatchCommand", payload, Reading::Done(json!({"thread": thread}))))
    }

    /// Begin a new thread.
    fn launch(&mut self, now: u64, body: &Value, command: &str, words: &str, files: Vec<Value>) -> Result<Ticket, No> {
        let (machine, project) = self.project(text(&body["project"]))?;
        let place = match body["where"].as_str().unwrap_or("folder") {
            "folder" => json!({"type": "root"}),
            // T3 Code wants to know from where. Without a branch, that's what the project is at now.
            "worktree" => json!({"type": "worktree", "baseRef": id_text(&body["branch"]).unwrap_or_else(|| "HEAD".into())}),
            _ => return no(400, "`where` is folder or worktree"),
        };
        let thread = uuid(command);
        let payload = json!({
            "commandId": command, "creationSource": "web", "threadId": thread, "projectId": project["id"],
            "title": clip(words.lines().next().or(files.first().and_then(|f| f["name"].as_str())).unwrap_or("New thread"), 80), "generateTitle": true, "modelSelection": model(&body["model"])?,
            "runtimeMode": access(&body["access"])?, "interactionMode": if body["plan"] == true { "plan" } else { "default" },
            "workspaceStrategy": place, "initialMessage": {"messageId": format!("{command}-1"), "text": words, "attachments": files},
        });
        self.found.insert(thread.clone(), machine);
        Ok(self.wait(now, machine, "orchestration.launchThread", payload, Reading::Done(json!({"thread": thread}))))
    }

    pub(crate) fn place(&self, thread: &str) -> Result<usize, No> {
        self.home(thread).ok_or((404, "there's no such thread".into()))
    }

    /// Something in a thread that is open.
    fn item(&self, thread: &str, id: &str) -> Result<&rows::Item, No> {
        let Some(open) = self.open.get(thread) else { return no(409, "open that thread first") };
        open.items.iter().find(|i| i.id == id).ok_or((404, "that isn't in this thread any more".into()))
    }

    fn named(&self, name: Option<&str>) -> Result<usize, No> {
        let at = name.map_or(Some(0), |n| self.machines.iter().position(|m| m.name == n));
        at.filter(|n| *n < self.machines.len()).ok_or((404, "there's no such computer".into()))
    }

    pub(crate) fn project(&self, id: &str) -> Result<(usize, &Value), No> {
        let found = self.machines.iter().enumerate().find_map(|(n, m)| Some((n, m.projects.get(id)?)));
        found.ok_or((404, "there's no such project".into()))
    }

    /// The folder that a thread works in.
    pub(crate) fn folder(&self, machine: usize, id: &str) -> Option<String> {
        let open = self.open.get(id).map(|o| &o.thread);
        let listed = self.machines[machine].threads.get(id);
        let field = |name: &str| open.and_then(|t| id_text(&t[name])).or_else(|| id_text(listed?.get(name)?));
        field("worktreePath").or_else(|| id_text(&self.machines[machine].projects.get(&field("projectId")?)?["workspaceRoot"]))
    }

    /// The folder that only this thread works in, if it has one.
    pub(crate) fn own_folder(&self, machine: usize, id: &str) -> Option<String> {
        let open = self.open.get(id).and_then(|o| id_text(&o.thread["worktreePath"]));
        open.or_else(|| id_text(self.machines[machine].threads.get(id)?.get("worktreePath")?))
    }

    /// Where in a conversation someone said these words. Without any, the page to look in next.
    pub(crate) fn seek(&self, id: &str, words: &str, pages: usize) -> Result<(u16, String), (String, Reading)> {
        let Some(open) = self.open.get(id) else { return Ok((503, "that thread isn't open any more".into())) };
        let said = |i: &&rows::Item| matches!(i.kind(), "user" | "says" | "plan") && i.text().to_lowercase().contains(words);
        let (found, more) = few(open.items.iter().enumerate().rev().filter(|(_, i)| said(i)), MAX_FOUND);
        let found: Vec<Value> = found.into_iter().map(|(n, i)| {
            // What comes a little after it, so that whoever goes there sees how it went on.
            let next = open.items.get(n + 4).map(|i| &i.id);
            json!({"item": i.id, "by": if i.kind() == "user" { "user" } else { "assistant" }, "text": around(i.text(), words), "turn": i.ordinal / rows::TURN, "next": next})
        }).collect();
        if let (Some(cursor), true, true) = (&open.history, found.is_empty(), pages < MAX_PAGES) {
            return Err((history(id, cursor), Reading::Seek { thread: id.into(), words: words.into(), pages }));
        }
        Ok((200, json!({"found": found, "more": more || open.history.is_some()}).to_string()))
    }

    /// The part of a conversation before an item.
    fn before(&mut self, now: u64, id: &str, item: &str) -> Result<Ticket, No> {
        self.follow(now, id);
        let Some(open) = self.open.get(id).filter(|o| o.synced) else { return no(503, "that thread isn't open yet") };
        let Some(at) = open.items.iter().position(|i| i.id == item) else { return no(404, "that isn't in this thread any more") };
        if at > 0 || open.history.is_none() {
            return Ok(Ticket::Answer(200, page(&open.items, at, open.history.is_some())));
        }
        let path = history(id, open.history.as_deref().unwrap_or(""));
        let machine = open.machine;
        Ok(self.wait(now, machine, "", json!(path), Reading::History { thread: id.into(), before: item.into() }))
    }

    /// A page of older items arrived. What to answer with.
    pub(crate) fn older(&mut self, thread: &str, before: &str, page_of: &Value) -> (u16, String) {
        self.add_older(thread, page_of);
        let Some(open) = self.open.get(thread) else { return (503, "that thread isn't open any more".into()) };
        match open.items.iter().position(|i| i.id == before) {
            Some(at) => (200, page(&open.items, at, open.history.is_some())),
            None => (404, "that isn't in this thread any more".into()),
        }
    }

    pub(crate) fn add_older(&mut self, thread: &str, page_of: &Value) {
        let Some(open) = self.open.get_mut(thread) else { return };
        // Nobody has to be told about these: they are older than all that was shown.
        let version = open.since;
        let old = page_of["items"].as_array().into_iter().flatten().filter_map(|i| rows::Item::placed(i, version));
        let old: Vec<rows::Item> = old.filter(|o| !open.items.iter().any(|i| i.id == o.id)).collect();
        open.items.splice(..0, old);
        open.history = id_text(&page_of["nextCursor"]).filter(|_| page_of["hasMoreHistory"] == true);
        open.sort_waiting(version);
    }
}

/// Names of terminals are ours to choose, as long as they're plain.
fn terminal(name: &str) -> Result<String, No> {
    let plain = (1..=64).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':' | b'.'));
    if plain { Ok(name.into()) } else { no(400, "that isn't the name of a terminal, such as term-1") }
}

fn history(thread: &str, cursor: &str) -> String {
    format!("/api/orchestration/threads/{}/history?cursor={}", encode(thread), encode(cursor))
}

/// A little of a text, with these words in it. They are in lower case.
fn around(s: &str, words: &str) -> String {
    let low = s.to_lowercase();
    // Some letters get longer in lower case, and then it's only about there.
    let at = s.floor_char_boundary(low.find(words).unwrap_or(0).saturating_sub(60));
    let from = if at == 0 { 0 } else { s[at..].find(char::is_whitespace).map_or(at, |n| if n < 40 { at + n } else { at }) };
    format!("{}{}", if from > 0 { "…" } else { "" }, clip(s[from..].trim_start(), 240))
}

/// The first of these, and whether there were more, which whoever asked has to hear.
fn few<T>(mut all: impl Iterator<Item = T>, most: usize) -> (Vec<T>, bool) {
    let first = all.by_ref().take(most).collect();
    (first, all.next().is_some())
}

/// Whether a refusal says what to do instead.
fn request_says(body: &Value) -> bool {
    body["text"].as_str().is_some_and(|t| !t.trim().is_empty())
}

fn page(items: &[rows::Item], end: usize, more: bool) -> String {
    let (from, items) = window(items, end);
    json!({"items": items, "earlier": from > 0 || more}).to_string()
}

fn encode(s: &str) -> String {
    s.bytes().fold(String::new(), |mut out, b| {
        match b {
            b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'-' | b'_' | b'.' => out.push(char::from(b)),
            _ => out += &format!("%{b:02X}"),
        }
        out
    })
}

fn model(v: &Value) -> Result<Value, No> {
    let (Some(instance), Some(model)) = (id_text(&v["instance"]), id_text(&v["model"])) else { return no(400, "say which `model`: its instance and its model") };
    let mut out = json!({"instanceId": instance, "model": model});
    if let Some(options) = v["options"].as_array().filter(|o| !o.is_empty()) {
        out["options"] = json!(options);
    }
    Ok(out)
}

fn access(v: &Value) -> Result<&str, No> {
    let known = ["approval-required", "auto-accept-edits", "auto", "full-access"];
    v.as_str().filter(|s| known.contains(s)).ok_or((400, format!("`access` is one of {}", known.join(", "))))
}

/// A diff by file. All are listed, and those that there is room for have what changed in them.
fn changes(title: &str, diff: &str, only: &Option<String>, room: &mut usize) -> Value {
    let starts: Vec<usize> = diff.match_indices("diff --git ").map(|(i, _)| i).filter(|i| *i == 0 || diff[..*i].ends_with('\n')).collect();
    let ends = starts.iter().skip(1).copied().chain([diff.len()]);
    let mut files = Vec::new();
    for part in starts.iter().zip(ends).map(|(from, to)| &diff[*from..to]) {
        // Up to the first `@@` it's about the file, and from there it's what is in it.
        let about = part.find("\n@@").map_or(part.len(), |i| i + 1);
        let (head, body) = part.split_at(about);
        let named = |mark: &str| head.lines().find_map(|l| l.strip_prefix(mark)).map(|p| p.trim_matches('"')).filter(|p| *p != "/dev/null");
        let path = named("+++ b/").or(named("--- a/")).or_else(|| head.lines().next()?.rsplit(" b/").next()).unwrap_or("?");
        if only.as_ref().is_some_and(|f| f != path) {
            continue;
        }
        let count = |sign: char| body.lines().filter(|l| l.starts_with(sign)).count();
        let how = if head.contains("\nnew file") { "new" } else if head.contains("\ndeleted file") { "deleted" } else if head.contains("\nrename from") { "renamed" } else { "" };
        let mut v = json!({"path": clip(path, 300), "plus": count('+'), "minus": count('-'), "how": how});
        // Part of a file only helps whoever asked for nothing else.
        if body.len() <= *room || only.is_some() {
            let part = &body[..body.floor_char_boundary(*room)];
            v["diff"] = json!(part.trim_end());
            if part.len() < body.len() {
                v["cut"] = json!(true);
            }
            *room -= part.len();
        }
        files.push(v);
    }
    let all = files.len();
    files.truncate(MAX_FILES);
    json!({"title": title, "files": files, "more": all - files.len()})
}

/// Turn what a T3 server answered into what an app can use.
pub(crate) fn sort_out(kind: &Reading, value: &Value, title: impl Fn(&str) -> Option<String>) -> (u16, String) {
    let cut = |s: &str| s[..s.floor_char_boundary(PAGE)].to_string();
    let out = match kind {
        Reading::Done(v) => v.clone(),
        Reading::Item { from } => {
            if value["item"].is_null() {
                return (404, "that isn't there any more".into());
            }
            let all = rows::detail(&value["item"]);
            let from = all.floor_char_boundary(*from);
            let part = cut(&all[from..]);
            let next = from + part.len();
            let mut v = json!({"text": part});
            if next < all.len() {
                v["next"] = json!(next);
            }
            v
        }
        Reading::Turn { file } => json!({"changes": [changes("In the folder during this turn", text(&value["diff"]), file, &mut PAGE.clone())]}),
        Reading::Changes { file } => {
            let mut room = PAGE;
            let sources: Vec<Value> = value["sources"].as_array().into_iter().flatten().filter(|s| !text(&s["diff"]).is_empty()).take(2).map(|s| {
                let mut v = changes(if s["kind"] == "working-tree" { "Not committed" } else { "On this branch" }, text(&s["diff"]), file, &mut room);
                if s["truncated"] == true {
                    v["cut"] = json!(true);
                }
                v
            }).collect();
            json!({"changes": sources})
        }
        Reading::Found => {
            let mut found: Vec<Value> = Vec::new();
            let (matches, _) = few(value["matches"].as_array().into_iter().flatten(), 20);
            // It was asked for no more than this.
            let more = matches.len() == 20;
            for m in matches {
                let id = text(&m["threadId"]);
                if !found.iter().any(|f| f["id"] == id) {
                    let kept = m["title"].as_str().map(String::from).or_else(|| title(id));
                    found.push(json!({"id": word(&m["threadId"]), "project": word(&m["projectId"]), "title": kept.map(|t| clip(&t, 200)), "by": word(&m["source"]), "text": clip(text(&m["snippet"]), 240), "at": rows::time(&m["messageCreatedAt"])}));
                }
            }
            json!({"found": found, "more": more})
        }
        Reading::Branches => {
            let (refs, more) = few(value["refs"].as_array().into_iter().flatten().filter(|r| r["isRemote"] != true), 40);
            let refs: Vec<Value> = refs.into_iter().map(|r| {
                json!({"name": word(&r["name"]), "current": r["current"] == true})
            }).collect();
            json!({"git": value["isRepo"] == true, "branches": refs, "more": more || value["nextCursor"].as_u64().is_some()})
        }
        Reading::Folders => {
            let (all, more) = few(value["entries"].as_array().into_iter().flatten(), 200);
            let all: Vec<Value> = all.into_iter().map(|e| json!({"name": clip(text(&e["name"]), 200), "path": word(&e["fullPath"])})).collect();
            json!({"in": word(&value["parentPath"]), "folders": all, "more": more})
        }
        Reading::History { .. } | Reading::Seek { .. } | Reading::Upload { .. } | Reading::Picture => Value::Null,
    };
    (200, out.to_string())
}

#[test]
fn ids_are_well_formed_and_differ() {
    let (a, b) = (uuid("frde-abcdef"), uuid("frde-abcdeg"));
    assert!(a.len() == 36 && a != b && a == uuid("frde-abcdef"), "{a} {b}");
    assert_eq!((&a[14..15], a.split('-').map(str::len).collect::<Vec<_>>()), ("4", alloc::vec![8, 4, 4, 4, 12]));
}
