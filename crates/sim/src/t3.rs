//! A stand-in for T3 Code: enough of its server for a few threads that work,
//! ask and answer. What it sends has the form that the real one sends.
use fos_json::{json, Value};
use std::collections::BTreeMap;

pub const PROJECT: &str = "54789a2a-3146-4a6e-b0e0-6392bda4f522";

#[derive(Clone)]
pub struct Thread {
    pub id: String,
    pub title: String,
    pub status: String,
    pub items: Vec<Value>,
    /// What it has from the thread that it was forked from.
    pub inherited: Vec<Value>,
    pub runs: Vec<Value>,
    /// Messages of the person that wait for their turn. They become items only when it comes.
    pub early: Vec<Value>,
    pub request: Value,
    pub settled: bool,
    pub visited: bool,
    /// How many items at the start are only in the history.
    pub hidden: usize,
    /// How each turn left things.
    pub points: Vec<Value>,
    /// It works in a folder of its own.
    pub copy: bool,
    /// The thread that it's a side chat of.
    pub side: Option<String>,
}

pub struct T3 {
    pub threads: BTreeMap<String, Thread>,
    /// What each command came to, so that none happens twice.
    seen: BTreeMap<String, Value>,
    /// Every message that was taken on: the thread and the text.
    pub messages: Vec<(String, String)>,
    /// Files that have a place, by their address there, and whether they arrived.
    pub places: Vec<(String, Value, bool)>,
    /// What was answered to questions.
    pub answers: Vec<Value>,
    /// Every other command, by what it does.
    pub done: Vec<Value>,
    /// Projects that were added: the id, the title and the folder.
    pub projects: Vec<(String, String, String)>,
    /// Whether the one that is always there isn't, as on a new computer.
    pub empty: bool,
    /// By thread and name: what each terminal showed so far, and whether its shell runs.
    pub terminals: BTreeMap<(String, String), (String, bool)>,
    /// Every line that a shell was told to run.
    pub ran: Vec<String>,
    /// What programs were told about the terminal itself.
    pub replies: Vec<String>,
    /// Who sees which terminal, and who hears which there are.
    viewers: BTreeMap<String, (String, String)>,
    watched: Option<String>,
    list: Option<String>,
    subscribed: BTreeMap<String, String>,
    out: Vec<Value>,
    clock: u64,
}

impl Default for T3 {
    fn default() -> Self {
        let mut t = T3 { threads: BTreeMap::new(), seen: BTreeMap::new(), messages: vec![], places: vec![], answers: vec![], done: vec![], projects: vec![], empty: false, terminals: BTreeMap::new(), ran: vec![], replies: vec![], viewers: BTreeMap::new(), watched: None, list: None, subscribed: BTreeMap::new(), out: vec![], clock: 0 };
        t.add("a1f00000-0000-4000-8000-000000000001", "Fix the login page");
        t
    }
}

fn at(clock: u64) -> String {
    format!("2026-12-27T{:02}:{:02}:{:02}.{:03}Z", 10 + clock / 3_600_000 % 14, clock / 60_000 % 60, clock / 1000 % 60, clock % 1000)
}

impl T3 {
    fn time(&mut self) -> String {
        self.clock += 1000;
        at(self.clock)
    }

    pub fn add(&mut self, id: &str, title: &str) {
        let t = Thread { id: id.into(), title: title.into(), status: "idle".into(), items: vec![], runs: vec![], early: vec![], request: Value::Null, settled: false, visited: false, inherited: Vec::new(), hidden: 0, points: vec![], copy: false, side: None };
        self.threads.insert(id.into(), t);
        self.show(id);
    }

    /// Someone connected, and the one before is gone.
    pub fn connect(&mut self) {
        self.list = None;
        self.subscribed.clear();
        self.viewers.clear();
        self.watched = None;
        self.out.clear();
    }

    pub fn say(&mut self) -> Vec<String> {
        core::mem::take(&mut self.out).into_iter().map(|v| v.to_string()).collect()
    }

    fn row(&self, t: &Thread) -> Value {
        let last = t.runs.last();
        let ended = last.filter(|_| matches!(t.status.as_str(), "completed" | "failed")).map(|r| r["completedAt"].clone());
        json!({
            "id": t.id, "projectId": PROJECT, "title": t.title, "status": t.status, "providerInstanceId": "claudeAgent",
            "modelSelection": {"instanceId": "claudeAgent", "model": "claude-test"}, "runtimeMode": "full-access", "interactionMode": "default",
            "branch": "main", "worktreePath": if t.copy { json!("/home/sam/copy") } else { Value::Null }, "lineage": {"parentThreadId": t.side, "relationshipToParent": t.side.as_ref().map(|_| "fork"), "sideChat": t.side.is_some()},
            "activeRunId": last.filter(|r| r["status"] == "running").map(|r| r["id"].clone()), "pendingRuntimeRequest": t.request,
            "latestVisibleMessage": null, "activityRunStartedAt": last.map(|r| r["startedAt"].clone()), "latestUserMessageAt": last.map(|r| r["requestedAt"].clone()),
            "latestRunCompletedAt": ended, "createdAt": "2026-12-27T09:00:00.000Z", "updatedAt": at(self.clock), "archivedAt": null, "deletedAt": null,
            "settledOverride": if t.settled { json!("settled") } else { Value::Null }, "lastVisitedAt": if t.visited { json!(at(self.clock)) } else { Value::Null },
            "hasActionableProposedPlan": false, "itemCount": t.items.len(), "pendingBackgroundTasks": [], "pinnedAt": null,
        })
    }

    fn chunk(&mut self, request: &str, value: Value) {
        self.out.push(json!({"_tag": "Chunk", "requestId": request, "values": [value]}));
    }

    /// Tell whoever sees the list how this thread is now.
    pub fn show(&mut self, id: &str) {
        let (Some(list), Some(t)) = (self.list.clone(), self.threads.get(id)) else { return };
        let row = self.row(t);
        self.chunk(&list, json!({"kind": "thread.updated", "sequence": 1, "location": "active", "thread": row}));
    }

    fn tell(&mut self, id: &str, value: Value) {
        let to: Vec<String> = self.subscribed.iter().filter(|(_, t)| *t == id).map(|(r, _)| r.clone()).collect();
        to.iter().for_each(|r| self.chunk(r, value.clone()));
    }

    fn event(&mut self, id: &str, kind: &str, payload: &Value) {
        self.tell(id, json!({"kind": "event", "sequence": 1, "event": {"type": kind, "threadId": id, "payload": payload}}));
    }

    fn snapshot(&self, id: &str) -> Value {
        let t = &self.threads[id];
        let own = t.items.iter().enumerate().skip(t.hidden).map(|(n, i)| json!({"position": n, "visibility": "local", "item": i}));
        let items: Vec<Value> = t.inherited.iter().cloned().chain(own).collect();
        json!({
            "kind": "snapshot", "snapshotSequence": 1, "hasMoreHistory": t.hidden > 0, "historyCursor": if t.hidden > 0 { json!("before") } else { Value::Null },
            "projection": {"thread": self.row(t), "runs": t.runs, "runtimeRequests": self.requests(t), "checkpoints": t.points, "checkpointScopes": [{"id": "scope:root"}, {"id": "scope:beside", "repositoryPath": "lib"}], "messages": t.early, "visibleTurnItems": items},
        })
    }

    fn requests(&self, t: &Thread) -> Vec<Value> {
        let live = |r: &Value| json!({"id": r["id"], "status": "pending", "responseCapability": {"type": "live", "supportsFeedback": r["kind"] != "user_input"}});
        t.request.is_object().then(|| live(&t.request)).into_iter().collect()
    }

    /// Note how things are after this turn, and also in a folder beside its own.
    fn point(&mut self, id: &str, turn: usize) {
        for (scope, name) in [("scope:root", "root"), ("scope:beside", "beside")] {
            let p = json!({"id": format!("checkpoint:{name}:{turn}"), "scopeId": scope, "ordinalWithinScope": turn, "appRunOrdinal": if turn == 0 { Value::Null } else { json!(turn) }, "status": "ready", "files": []});
            self.threads.get_mut(id).unwrap().points.push(p.clone());
            self.event(id, "checkpoint.captured", &p);
        }
    }

    /// The page that comes before what a snapshot holds.
    pub fn history(&self, path: &str) -> String {
        let t = &self.threads[path.split('/').nth(4).unwrap()];
        let items: Vec<Value> = t.items[..t.hidden].iter().map(|i| json!({"position": 0, "visibility": "local", "item": i})).collect();
        json!({"snapshotSequence": 1, "items": items, "nextCursor": null, "hasMoreHistory": false}).to_string()
    }

    /// Add an item, or put another in the place of the one with its id.
    pub fn item(&mut self, id: &str, mut item: Value) -> String {
        let now = self.time();
        let t = self.threads.get_mut(id).unwrap();
        let run = t.runs.iter().rfind(|r| !["queued", "cancelled"].contains(&r["status"].as_str().unwrap())).map(|r| r["id"].clone());
        let ordinal = run.as_ref().map_or(0, |_| t.runs.iter().rposition(|r| !["queued", "cancelled"].contains(&r["status"].as_str().unwrap())).map_or(1, |n| n + 1)) * 1_000_000 + t.items.len() + 1;
        if item["id"].is_null() {
            item["id"] = json!(format!("turn-item:provider:claudeAgent:native-item:item_{:08}", t.inherited.len() + t.items.len()));
        }
        for (k, v) in [("threadId", json!(id)), ("runId", json!(run)), ("ordinal", json!(ordinal)), ("status", json!("completed")), ("updatedAt", json!(now))] {
            if item[k].is_null() {
                item[k] = v;
            }
        }
        let name = item["id"].as_str().unwrap().to_string();
        match t.items.iter_mut().find(|i| i["id"] == item["id"]) {
            Some(i) => *i = item.clone(),
            None => t.items.push(item.clone()),
        }
        self.event(id, "turn-item.updated", &item);
        name
    }

    /// The agent says more, a few words at a time. Returns the item.
    pub fn says(&mut self, id: &str, name: Option<&str>, more: &str) -> String {
        let Some(name) = name else {
            return self.item(id, json!({"type": "assistant_message", "text": more, "streaming": true, "status": "running"}));
        };
        let t = self.threads.get_mut(id).unwrap();
        let i = t.items.iter_mut().find(|i| i["id"] == name).unwrap();
        let old = i["text"].as_str().unwrap().to_string();
        i["text"] = json!(format!("{old}{more}"));
        self.tell(id, json!({"kind": "text-delta", "sequence": 1, "target": "message", "id": "message", "mirrorItemId": name, "offset": old.encode_utf16().count(), "chunk": more}));
        name.into()
    }

    pub fn begin(&mut self, id: &str, status: &str) {
        let now = self.time();
        let t = self.threads.get_mut(id).unwrap();
        let n = t.runs.iter().filter_map(|r| r["ordinal"].as_u64()).max().unwrap_or(0) as usize + 1;
        if n == 1 {
            self.point(id, 0);
        }
        let t = self.threads.get_mut(id).unwrap();
        let run = json!({"id": format!("run:thread:{id}:ordinal:{n}"), "ordinal": n, "status": status, "requestedAt": now, "startedAt": if status == "running" { json!(now) } else { Value::Null }, "completedAt": null});
        t.runs.push(run.clone());
        if status == "running" {
            t.status = "running".into();
        }
        self.event(id, "run.created", &run);
        self.show(id);
    }

    /// The run that is going on ends like this.
    pub fn end(&mut self, id: &str, status: &str) {
        let now = self.time();
        let t = self.threads.get_mut(id).unwrap();
        let Some(run) = t.runs.iter_mut().find(|r| r["status"] == "running") else { return };
        (run["status"], run["completedAt"]) = (json!(status), json!(now));
        (t.status, t.visited, t.request) = (status.into(), false, Value::Null);
        let run = run.clone();
        self.event(id, "run.updated", &run);
        self.point(id, run["ordinal"].as_u64().unwrap() as usize);
        self.show(id);
        self.next(id);
    }

    /// What waited is next. First its message becomes an item, and then its run begins.
    fn next(&mut self, id: &str) {
        let now = self.time();
        let runs = &mut self.threads.get_mut(id).unwrap().runs;
        let last = runs.iter().filter(|r| r["status"] != "queued").filter_map(|r| r["ordinal"].as_u64()).max();
        let next = runs.iter_mut().find(|r| r["status"] == "queued" && r["queueHeld"] != true).map(|r| {
            (r["status"], r["startedAt"]) = (json!("running"), json!(now));
            // Something else can have come before it, and then it gets another number.
            r["ordinal"] = json!(r["ordinal"].as_u64().max(last.map(|n| n + 1)));
            r.clone()
        });
        if let Some(run) = next {
            let t = self.threads.get_mut(id).unwrap();
            if let Some(at) = t.early.iter().position(|m| m["id"] == run["userMessageId"]) {
                let m = t.early.remove(at);
                self.item(id, json!({"id": format!("turn-item:message:{}", m["id"].as_str().unwrap()), "messageId": m["id"], "runId": run["id"], "ordinal": run["ordinal"].as_u64().unwrap() * 1_000_000 + 1, "type": "user_message", "createdBy": "user", "text": m["text"], "attachments": m["attachments"]}));
            }
            self.threads.get_mut(id).unwrap().status = "running".into();
            self.event(id, "run.updated", &run);
            self.show(id);
        }
    }

    /// The agent asks something: a command to approve, or a question.
    pub fn asks(&mut self, id: &str, question: bool) {
        let n = self.threads[id].items.len();
        let request = format!("runtime-request:{n}");
        self.threads.get_mut(id).unwrap().request = json!({"id": request, "kind": if question { "user_input" } else { "command" }, "createdAt": at(self.clock)});
        let live = self.requests(&self.threads[id]).remove(0);
        self.event(id, "runtime-request.updated", &live);
        self.item(id, if question {
            json!({"type": "user_input_request", "requestId": request, "status": "waiting", "questions": [{"id": "Which color?", "header": "Color", "question": "Which color?", "multiSelect": false, "options": [{"label": "Red", "description": "Like a rose"}, {"label": "Blue", "description": "Like the sea"}]}, {"id": "Which sizes?", "header": "Sizes", "question": "Which sizes?", "multiSelect": true, "options": [{"label": "Small"}, {"label": "Large"}, {"label": "Huge"}]}]})
        } else {
            json!({"type": "approval_request", "requestId": request, "requestKind": "command", "status": "waiting", "prompt": "rm -rf build"})
        });
        self.show(id);
    }

    pub fn hear(&mut self, frame: &str) {
        let v: Value = fos_json::from_str(frame).unwrap();
        if v["_tag"] == "Interrupt" {
            self.subscribed.remove(v["requestId"].as_str().unwrap());
            self.viewers.remove(v["requestId"].as_str().unwrap());
        }
        if v["_tag"] != "Request" {
            return;
        }
        let (request, p) = (v["id"].as_str().unwrap().to_string(), &v["payload"]);
        let id = p["threadId"].as_str().unwrap_or("").to_string();
        let project = |(id, title, folder): (&str, &str, &str)| json!({"id": id, "title": title, "workspaceRoot": folder, "archivedAt": null});
        let mut projects = if self.empty { vec![] } else { vec![project((PROJECT, "shop", "/home/sam/shop"))] };
        projects.extend(self.projects.iter().map(|(id, title, folder)| project((id, title, folder))));
        let shell = (id.clone(), p["terminalId"].as_str().unwrap_or("").to_string());
        let result = match v["tag"].as_str().unwrap() {
            "orchestration.subscribeShell" => {
                self.list = Some(request.clone());
                let threads: Vec<Value> = self.threads.values().map(|t| self.row(t)).collect();
                self.chunk(&request, json!({"kind": "snapshot", "snapshot": {"threads": threads, "projects": projects, "archivedThreads": []}}));
                // The real one sends this as well, a moment later.
                return self.chunk(&request, json!({"kind": "snapshot", "snapshot": {"threads": [], "projects": projects}, "resolvedRepositoryIdentityRoots": ["/home/sam/shop"]}));
            }
            "orchestration.subscribeThread" if self.threads.contains_key(&id) => {
                self.subscribed.insert(request.clone(), id.clone());
                let s = self.snapshot(&id);
                self.chunk(&request, s);
                return self.chunk(&request, json!({"kind": "synchronized"}));
            }
            "projects.mutate" => self.add_project(p),
            // Only what the thread really has, as the real one does.
            "assets.createUrl" => {
                let r = &p["resource"];
                let name = r["attachmentId"].as_str().or(r["path"].as_str().and_then(|p| p.rsplit('/').next())).unwrap_or("");
                if name.contains("missing") {
                    Err("it isn't there")
                } else {
                    Ok(json!({"relativeUrl": format!("/api/assets/signed.{}/{}", r["_tag"].as_str().unwrap_or(""), name.replace(' ', "%20")), "expiresAt": 1}))
                }
            }
            "attachments.createUploadUrl" => {
                let id = format!("pending-{}", self.places.len());
                let mut file = p.clone();
                file["id"] = json!(id);
                let path = format!("/api/attachments/upload/{id}.signed");
                self.places.push((path.clone(), file, false));
                Ok(json!({"attachmentId": id, "relativeUrl": path, "expiresAt": 1}))
            }
            "filesystem.browse" => {
                let path = p["partialPath"].as_str().unwrap();
                let (parent, start) = path.rsplit_once('/').unwrap();
                let parent = parent.replace('~', "/home/sam");
                let all: Vec<Value> = ["shop", "site", "notes"].iter().filter(|n| parent == "/home/sam" && n.starts_with(start)).map(|n| json!({"name": n, "fullPath": format!("{parent}/{n}")})).collect();
                let many = (0..250).map(|n| json!({"name": format!("{n}"), "fullPath": format!("{parent}/{n}")}));
                Ok(json!({"parentPath": parent, "entries": if parent == "/home/sam/many" { many.collect() } else { all }}))
            }
            "subscribeTerminalMetadata" => {
                self.watched = Some(request.clone());
                let all: Vec<Value> = self.terminals.keys().map(|k| self.terminal(k)).collect();
                return self.chunk(&request, json!({"type": "snapshot", "terminals": all}));
            }
            "terminal.attach" => match self.attach(&request, &shell, p) {
                Ok(()) => return,
                Err(tag) => return self.out.push(json!({"_tag": "Exit", "requestId": request, "exit": {"_tag": "Failure", "cause": [{"_tag": "Fail", "error": {"_tag": tag, "threadId": id, "terminalId": shell.1}}]}})),
            },
            "terminal.write" => self.typed(&shell, p),
            "terminal.close" => {
                self.terminals.remove(&shell);
                self.shell_says(&shell, json!({"type": "closed"}));
                if let Some(w) = self.watched.clone() {
                    self.chunk(&w, json!({"type": "remove", "threadId": shell.0, "terminalId": shell.1}));
                }
                Ok(Value::Null)
            }
            "server.getConfig" => Ok(json!({"settings": {"defaultRuntimeMode": "full-access", "defaultModelSelection": null}, "providers": [
                {"instanceId": "claudeAgent", "displayName": "Claude", "enabled": true, "status": "ready", "models": [
                    {"slug": "claude-test", "name": "Claude Test", "isDefault": true, "capabilities": {"optionDescriptors": [{"id": "effort", "label": "Reasoning", "type": "select", "options": [{"id": "low", "label": "Low"}, {"id": "high", "label": "High", "isDefault": true}]}]}},
                    {"slug": "claude-small", "name": "Claude Small", "capabilities": {"optionDescriptors": []}},
                ]},
                {"instanceId": "codex", "displayName": "Codex", "enabled": false, "status": "disabled", "models": []},
            ]})),
            "orchestration.dispatchCommand" | "orchestration.launchThread" => self.obey(p),
            "orchestration.getTurnItem" => {
                let item = self.threads.get(&id).and_then(|t| t.items.iter().find(|i| i["id"] == p["itemId"]));
                Ok(json!({"item": item}))
            }
            "orchestration.getTurnDiff" => Ok(json!({"diff": "diff --git a/login.ts b/login.ts\n--- a/login.ts\n+++ b/login.ts\n@@ -1 +1 @@\n-old\n+new\n"})),
            "review.getDiffPreview" => Ok(json!({"cwd": p["cwd"], "sources": [{"kind": "working-tree", "diff": "diff --git a/login.ts b/login.ts\n--- a/login.ts\n+++ b/login.ts\n@@ -1,2 +1,2 @@\n same\n-old\n+new\n@@ -40,2 +40,3 @@ export function login\n   return true;\n+  // stays\n", "truncated": false}, {"kind": "branch-range", "diff": ""}]})),
            "orchestration.searchThreads" => {
                let found: Vec<Value> = self.messages.iter().filter(|(_, m)| m.contains(p["query"].as_str().unwrap())).map(|(t, m)| json!({"threadId": t, "projectId": PROJECT, "source": "user", "snippet": m, "messageCreatedAt": at(self.clock)})).collect();
                Ok(json!({"matches": found}))
            }
            "vcs.listRefs" => Ok(json!({"isRepo": true, "refs": [{"name": "main", "isRemote": false, "current": true}, {"name": "next", "isRemote": false, "current": false}]})),
            _ => Err("there's no such thing"),
        };
        let exit = match result {
            Ok(value) => json!({"_tag": "Success", "value": value}),
            Err(why) => json!({"_tag": "Failure", "cause": [{"_tag": "Fail", "error": {"message": why}}]}),
        };
        self.out.push(json!({"_tag": "Exit", "requestId": request, "exit": exit}));
    }

    fn add_project(&mut self, p: &Value) -> Result<Value, &'static str> {
        let command = p["commandId"].as_str().unwrap().to_string();
        if let Some(r) = self.seen.get(&command) {
            return Ok(r.clone());
        }
        let own = |name: &str| p[name].as_str().unwrap().to_string();
        if self.projects.iter().any(|x| x.2 == own("workspaceRoot")) {
            return Err("There's a project in that folder already.");
        }
        let v = json!({"id": p["projectId"], "title": p["title"], "workspaceRoot": p["workspaceRoot"], "archivedAt": null});
        self.projects.push((own("projectId"), own("title"), own("workspaceRoot")));
        self.seen.insert(command, v.clone());
        if let Some(list) = self.list.clone() {
            self.chunk(&list, json!({"kind": "project.updated", "sequence": 1, "project": v}));
        }
        Ok(v)
    }

    fn terminal(&self, key: &(String, String)) -> Value {
        json!({"threadId": key.0, "terminalId": key.1, "cwd": "/home/sam/shop", "worktreePath": null, "status": if self.terminals[key].1 { "running" } else { "exited" }, "pid": 7, "exitCode": null, "exitSignal": null, "hasRunningSubprocess": false, "label": "bash", "updatedAt": at(self.clock)})
    }

    fn attach(&mut self, request: &str, key: &(String, String), p: &Value) -> Result<(), &'static str> {
        if p["cwd"].is_string() && p["resume"] != true && (p["restartIfNotRunning"] == true || !self.terminals.contains_key(key)) && self.terminals.get(key).is_none_or(|t| !t.1) {
            self.terminals.insert(key.clone(), ("$ ".into(), true));
            if let Some(w) = self.watched.clone() {
                let t = self.terminal(key);
                self.chunk(&w, json!({"type": "upsert", "terminal": t}));
            }
        }
        let history = self.terminals.get(key).ok_or("TerminalSessionLookupError")?.0.clone();
        // As the real one: only the end, and without a word about it.
        let most = p["maxHistoryBytes"].as_u64().unwrap() as usize;
        let history = &history[history.ceil_char_boundary(history.len().saturating_sub(most))..];
        self.viewers.insert(request.into(), key.clone());
        let mut s = self.terminal(key);
        for (k, v) in [("history", json!(history)), ("cols", json!(80)), ("rows", json!(10))] {
            s[k] = v;
        }
        self.chunk(request, json!({"type": "snapshot", "snapshot": s}));
        Ok(())
    }

    fn shell_says(&mut self, key: &(String, String), mut v: Value) {
        (v["threadId"], v["terminalId"]) = (json!(key.0), json!(key.1));
        let to: Vec<String> = self.viewers.iter().filter(|(_, k)| *k == key).map(|(r, _)| r.clone()).collect();
        to.iter().for_each(|r| self.chunk(r, v.clone()));
    }

    /// A program in this terminal writes something.
    pub fn prints(&mut self, thread: &str, name: &str, data: &str) {
        let key = (thread.to_string(), name.to_string());
        if let Some(t) = self.terminals.get_mut(&key) {
            t.0 += data;
            self.shell_says(&key, json!({"type": "output", "data": data}));
        }
    }

    /// Its shell ends.
    pub fn exits(&mut self, thread: &str, name: &str, code: i32) {
        let key = (thread.to_string(), name.to_string());
        if let Some(t) = self.terminals.get_mut(&key) {
            t.1 = false;
            self.shell_says(&key, json!({"type": "exited", "exitCode": code, "exitSignal": null}));
        }
    }

    fn typed(&mut self, key: &(String, String), p: &Value) -> Result<Value, &'static str> {
        if !self.terminals.get(key).is_some_and(|t| t.1) {
            return Err("Terminal is not running");
        }
        let data = p["data"].as_str().unwrap();
        if p["reply"] == true {
            self.replies.push(data.into());
            return Ok(Value::Null);
        }
        let mut out = String::new();
        for line in data.split_inclusive('\r') {
            out += line.trim_end();
            if let Some(line) = line.strip_suffix('\r') {
                self.ran.push(line.into());
                out += &format!("\r\n\x1b[32mran\x1b[0m {line}\r\n$ ");
            }
        }
        self.prints(&key.0, &key.1, &out);
        Ok(Value::Null)
    }

    /// Something arrived at the address of a file.
    pub fn uploaded(&mut self, path: &str, size: usize) -> bool {
        let Some(place) = self.places.iter_mut().find(|p| p.0 == path && p.1["sizeBytes"] == size) else { return false };
        place.2 = true;
        true
    }

    fn obey(&mut self, p: &Value) -> Result<Value, &'static str> {
        let command = p["commandId"].as_str().unwrap().to_string();
        if let Some(r) = self.seen.get(&command) {
            return Ok(r.clone());
        }
        let files = p["attachments"].as_array().or(p["initialMessage"]["attachments"].as_array()).cloned().unwrap_or_default();
        if !files.iter().all(|f| self.places.iter().any(|(_, was, here)| *here && was == f)) {
            return Err("attachment must be a pending upload");
        }
        let id = p["threadId"].as_str().unwrap_or("").to_string();
        let mut result = json!({"sequence": self.seen.len()});
        if !p["projectId"].is_null() {
            if p["workspaceStrategy"]["type"] == "worktree" && p["workspaceStrategy"]["baseRef"].is_null() {
                return Err("Select a base branch before sending in New worktree mode.");
            }
            self.add(&id, p["title"].as_str().unwrap());
            self.begin(&id, "running");
            let text = p["initialMessage"]["text"].as_str().unwrap();
            self.item(&id, json!({"type": "user_message", "createdBy": "user", "text": text, "attachments": files}));
            self.messages.push((id.clone(), text.into()));
            self.done.push(p.clone());
            result = json!({"threadId": id, "resumed": false});
        } else if p["type"] == "thread.fork" {
            let (from, to) = (p["sourceThreadId"].as_str().unwrap(), p["targetThreadId"].as_str().unwrap());
            let mut t = self.threads.get(from).ok_or("There's no such thread.")?.clone();
            let side = p["sideChat"] == true;
            if side && t.side.is_some() {
                return Err("A side chat cannot start another side chat.");
            }
            if p["sourcePoint"]["type"] == "latest_stable" {
                t.runs.retain(|r| r["status"] == "completed");
                (t.request, t.early) = (Value::Null, vec![]);
            } else {
                let run = t.runs.iter().position(|r| r["id"] == p["sourcePoint"]["runId"] && r["status"] != "running").ok_or("That turn isn't over.")?;
                t.runs.truncate(run + 1);
            }
            t.side = side.then(|| from.to_string());
            t.items.retain(|i| t.runs.iter().any(|r| r["id"] == i["runId"]));
            // Its own turns and their items count from 1 again.
            let marker = json!({"visibility": "synthetic", "item": {"id": format!("turn-item:fork:{to}"), "threadId": to, "runId": null, "ordinal": 0, "type": "fork", "status": "completed"}});
            t.inherited.extend(t.items.drain(..).map(|i| json!({"visibility": "inherited", "item": i})));
            t.inherited.push(marker);
            t.runs.clear();
            t.points.clear();
            (t.id, t.title, t.status) = (to.into(), p["title"].as_str().unwrap().into(), "completed".into());
            self.threads.insert(to.into(), t);
            self.done.push(p.clone());
            self.show(to);
        } else if !self.threads.contains_key(&id) {
            return Err("There's no such thread.");
        } else {
            match p["type"].as_str().unwrap() {
                "message.dispatch" => {
                    let stopped = self.threads[&id].runs.iter().rfind(|r| r["status"] != "queued").filter(|r| r["status"] == "interrupted");
                    if !p["manualContinuationOfRunId"].is_null() && stopped.is_none_or(|r| r["id"] != p["manualContinuationOfRunId"]) {
                        return Err("That run can't be continued.");
                    }
                    if let Some(title) = p["titleSeed"].as_str() {
                        self.threads.get_mut(&id).unwrap().title = title.into();
                    }
                    let busy = self.threads[&id].status == "running";
                    let queued = busy && p["dispatchMode"]["type"] == "queue_after_active";
                    if queued || !busy {
                        self.begin(&id, if queued { "queued" } else { "running" });
                    }
                    if queued {
                        let t = self.threads.get_mut(&id).unwrap();
                        let run = t.runs.last_mut().unwrap();
                        run["userMessageId"] = p["messageId"].clone();
                        let m = json!({"id": p["messageId"], "runId": run["id"], "role": "user", "createdBy": "user", "text": p["text"], "attachments": files, "streaming": false});
                        t.early.push(m.clone());
                        let run = run.clone();
                        self.event(&id, "run.updated", &run);
                        self.event(&id, "message.updated", &m);
                    } else {
                    self.item(&id, json!({"id": format!("turn-item:message:{}", p["messageId"].as_str().unwrap()), "messageId": p["messageId"], "type": "user_message", "createdBy": "user", "text": p["text"], "attachments": files}));
                    }
                    self.messages.push((id.clone(), p["text"].as_str().unwrap().into()));
                }
                "runtime-request.respond" => {
                    let t = self.threads.get_mut(&id).unwrap();
                    let Some(i) = t.items.iter().find(|i| i["requestId"] == p["requestId"] && i["status"] == "waiting") else { return Err("That was answered already.") };
                    if !p["feedback"].is_null() && (i["type"] != "approval_request" || p["decision"] != "decline") {
                        return Err("Feedback requires a live approval that supports it and a decline decision.");
                    }
                    let mut i = i.clone();
                    i["status"] = json!("completed");
                    i["questionAnswer"] = json!({"answers": p["answers"]});
                    t.request = Value::Null;
                    self.event(&id, "runtime-request.updated", &json!({"id": p["requestId"], "status": "resolved", "decision": p["decision"]}));
                    self.answers.push(p.clone());
                    self.item(&id, i);
                    self.show(&id);
                }
                "queued-run.cancel" => {
                    let t = self.threads.get_mut(&id).unwrap();
                    let Some(run) = t.runs.iter_mut().find(|r| r["id"] == p["runId"] && r["status"] == "queued") else { return Err("That doesn't wait any more.") };
                    run["status"] = json!("cancelled");
                    let run = run.clone();
                    t.early.retain(|m| m["id"] != run["userMessageId"]);
                    self.event(&id, "run.updated", &run);
                }
                "queued-run.edit" => {
                    let t = self.threads.get_mut(&id).unwrap();
                    let Some(m) = t.early.iter_mut().find(|m| m["runId"] == p["runId"]) else { return Err("That doesn't wait any more.") };
                    m["text"] = p["text"].clone();
                    let m = m.clone();
                    self.event(&id, "message.updated", &m);
                }
                "run.interrupt" => {
                    let held: Vec<Value> = self.threads.get_mut(&id).unwrap().runs.iter_mut().filter(|r| r["status"] == "queued" && p["holdQueue"] == true).map(|r| {
                        r["queueHeld"] = json!(true);
                        r.clone()
                    }).collect();
                    held.iter().for_each(|r| self.event(&id, "run.updated", r));
                    self.end(&id, "interrupted");
                }
                "queue.resume" => {
                    self.threads.get_mut(&id).unwrap().runs.iter_mut().for_each(|r| r["queueHeld"] = json!(false));
                    if self.threads[&id].status != "running" {
                        self.next(&id);
                    }
                }
                "checkpoint.rollback" => {
                    let t = self.threads.get_mut(&id).unwrap();
                    let Some(point) = t.points.iter().find(|c| c["id"] == p["checkpointId"] && c["scopeId"] == p["scopeId"] && c["scopeId"] == "scope:root") else { return Err("There's no such checkpoint.") };
                    let turn = point["ordinalWithinScope"].as_u64();
                    if t.status == "running" || p["restoreFiles"] == true && !t.copy {
                        return Err("That can't be taken back.");
                    }
                    let over: Vec<Value> = t.runs.iter_mut().filter(|r| r["ordinal"].as_u64() > turn).map(|r| {
                        r["status"] = json!("rolled_back");
                        r.clone()
                    }).collect();
                    t.items.retain(|i| !over.iter().any(|r| r["id"] == i["runId"]));
                    over.iter().for_each(|r| self.event(&id, "run.updated", r));
                }
                "thread.delete" => {
                    self.threads.remove(&id);
                    self.event(&id, "thread.deleted", &json!({"id": id}));
                    if let Some(list) = self.list.clone() {
                        self.chunk(&list, json!({"kind": "thread.removed", "sequence": 1, "threadId": id}));
                    }
                    self.done.push(p.clone());
                    self.seen.insert(command, result.clone());
                    return Ok(result);
                }
                "thread.settle" => self.threads.get_mut(&id).unwrap().settled = true,
                "thread.unsettle" => self.threads.get_mut(&id).unwrap().settled = false,
                "thread.visit" => self.threads.get_mut(&id).unwrap().visited = true,
                "thread.metadata.update" => self.threads.get_mut(&id).unwrap().title = p["title"].as_str().unwrap_or("A better title").into(),
                _ => {}
            }
            self.done.push(p.clone());
            let row = self.row(&self.threads[&id]);
            self.event(&id, "thread.metadata-updated", &row);
            self.show(&id);
        }
        self.seen.insert(command, result.clone());
        Ok(result)
    }
}
