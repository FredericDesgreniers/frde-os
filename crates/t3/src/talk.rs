//! T3 Code's protocol: frames of JSON over a WebSocket. Requests have a number.
//! An answer is an `Exit`, and what goes on arrives in `Chunk`s before that.
use crate::{ask::sort_out, clip, id_text, rows::{self, Item}, text, word, Bridge, Fetch, Machine, Open, Point, Reading, Ticket, CALL_MS};
use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};
use fos_json::{json, Map, Value};

impl Machine {
    pub(crate) fn request(&mut self, tag: &str, payload: &Value) -> String {
        self.next += 1;
        let id = self.next.to_string();
        self.out.push(json!({"_tag": "Request", "id": id, "tag": tag, "payload": payload, "headers": []}).to_string());
        id
    }

    pub(crate) fn subscribe(&mut self, thread: &str) -> String {
        self.request("orchestration.subscribeThread", &json!({
            "threadId": thread, "requestCompletionMarker": true, "acceptBoundedSnapshot": true, "acceptTextDeltas": true,
            "acceptCompactItemBodies": true, "acceptHistoryGap": true, "acceptPrunedOffWindowMessages": true,
        }))
    }
}

impl Bridge {
    /// There is a connection to this computer now.
    pub fn up(&mut self, machine: usize) {
        let m = &mut self.machines[machine];
        (m.connected, m.synced, m.next) = (true, false, 0);
        m.out.clear();
        m.list = m.request("orchestration.subscribeShell", &json!({
            "requestCompletionMarker": true, "acceptShellDeltas": true, "omitIdleSubagents": true, "omitOlderSettled": true,
        }));
        m.about = m.request("server.getConfig", &json!({}));
        for (id, open) in self.open.iter_mut().filter(|(_, o)| o.machine == machine) {
            open.refused = None;
            open.request = self.machines[machine].subscribe(id);
        }
        self.shells_up(machine);
        self.stale = true;
        self.send_calls();
    }

    /// The connection is gone, or couldn't be made. What we know stays, and questions wait for the next one.
    pub fn down(&mut self, machine: usize, why: &str) {
        let m = &mut self.machines[machine];
        (m.connected, m.synced, m.why) = (false, false, clip(why, 300));
        m.out.clear();
        for open in self.open.values_mut().filter(|o| o.machine == machine) {
            (open.synced, open.request) = (false, String::new());
        }
        for t in self.tickets.values_mut() {
            if let Ticket::Call { call, .. } = t {
                if call.machine == machine {
                    call.request.clear();
                }
            }
        }
        self.shells_down(machine);
        self.stale = true;
    }

    /// What to send to this computer.
    pub fn say(&mut self, machine: usize) -> Vec<String> {
        core::mem::take(&mut self.machines[machine].out)
    }

    /// Pages to fetch from this computer, each once.
    pub fn fetches(&mut self, machine: usize) -> Vec<Fetch> {
        let mut out = Vec::new();
        for (ticket, t) in &mut self.tickets {
            let Ticket::Call { call, .. } = t else { continue };
            if let (Reading::History { .. } | Reading::Seek { .. }, true, None) = (&call.kind, call.machine == machine && call.request.is_empty(), &call.result) {
                call.request = "fetch".into();
                out.push(Fetch { ticket: *ticket, path: text(&call.payload).into() });
            }
        }
        out
    }

    pub fn fetched(&mut self, ticket: u64, page: Result<&str, &str>) {
        let Some(Ticket::Call { call, .. }) = self.tickets.get(&ticket) else { return };
        let kind = call.kind.clone();
        let read = page.map_err(String::from).and_then(|p| fos_json::from_str::<Value>(p).map_err(|_| "that page made no sense".into()));
        let result = match (kind, read) {
            (_, Err(why)) => (502, why),
            (Reading::History { thread, before }, Ok(page)) => self.older(&thread, &before, &page),
            (Reading::Seek { thread, words, pages }, Ok(page)) => {
                self.add_older(&thread, &page);
                match self.seek(&thread, &words, pages + 1) {
                    Ok(found) => found,
                    // Not there either, so look further back.
                    Err((path, kind)) => {
                        if let Some(Ticket::Call { call, .. }) = self.tickets.get_mut(&ticket) {
                            (call.request, call.payload, call.kind) = (String::new(), json!(path), kind);
                        }
                        return;
                    }
                }
            }
            _ => return,
        };
        if let Some(Ticket::Call { call, .. }) = self.tickets.get_mut(&ticket) {
            call.result = Some(result);
        }
    }

    /// Send the questions that no server has seen yet, or not since we connected again.
    pub(crate) fn send_calls(&mut self) {
        for t in self.tickets.values_mut() {
            let Ticket::Call { call, .. } = t else { continue };
            let m = &mut self.machines[call.machine];
            if m.connected && call.request.is_empty() && call.result.is_none() && !matches!(call.kind, Reading::History { .. } | Reading::Seek { .. }) {
                call.request = m.request(call.tag, &call.payload);
            }
        }
    }

    /// A frame arrived. What isn't in the protocol is an error, and then the connection should be dropped.
    pub fn heard(&mut self, machine: usize, frame: &str) -> Result<(), String> {
        let v: Value = fos_json::from_str(frame).map_err(|_| "it didn't answer in T3 Code's protocol")?;
        match v {
            Value::Array(all) => all.iter().try_for_each(|v| self.message(machine, v)),
            v => self.message(machine, &v),
        }
    }

    fn message(&mut self, machine: usize, v: &Value) -> Result<(), String> {
        let request = text(&v["requestId"]);
        match text(&v["_tag"]) {
            "Ping" => self.machines[machine].out.push(json!({"_tag": "Pong"}).to_string()),
            "Chunk" => {
                self.machines[machine].out.push(json!({"_tag": "Ack", "requestId": request}).to_string());
                let values = v["values"].as_array().map_or(&[][..], Vec::as_slice);
                if request == self.machines[machine].list {
                    values.iter().for_each(|v| self.on_list(machine, v));
                } else if let Some(id) = self.open.iter().find(|(_, o)| o.machine == machine && o.request == request).map(|(id, _)| id.clone()) {
                    values.iter().for_each(|v| self.on_thread(&id, v));
                } else if request == self.machines[machine].shells {
                    values.iter().for_each(|v| self.on_shells(machine, v));
                } else if let Some(key) = self.shells.iter().find(|(_, s)| s.machine == machine && s.request == request).map(|(k, _)| k.clone()) {
                    values.iter().for_each(|v| self.on_shell(&key, v));
                }
            }
            "Exit" => return self.ended(machine, request, &v["exit"]),
            "Defect" | "ClientProtocolError" => return Err("it didn't understand us, so it may be too old or too new".into()),
            _ => {}
        }
        Ok(())
    }

    fn ended(&mut self, machine: usize, request: &str, exit: &Value) -> Result<(), String> {
        let ok = exit["_tag"] == "Success";
        if request == self.machines[machine].list {
            return Err(format!("it stopped showing its threads: {}", why(exit)));
        }
        if request == self.machines[machine].about {
            if ok {
                self.machines[machine].config = models(&exit["value"]);
                // Models have names from now on.
                self.stale = true;
                self.version += 1;
                for o in self.open.values_mut().filter(|o| o.machine == machine && o.synced) {
                    o.make_head(&self.machines[machine].config, self.version);
                }
            }
            return Ok(());
        }
        if let Some(open) = self.open.values_mut().find(|o| o.machine == machine && o.request == request) {
            open.request.clear();
            if !ok {
                open.refused = Some(why(exit));
            }
            return Ok(());
        }
        if request == self.machines[machine].shells {
            // An older one can't tell which there are. The one that is open works without.
            return Ok(());
        }
        if let Some(key) = self.shells.iter().find(|(_, s)| s.machine == machine && s.request == request).map(|(k, _)| k.clone()) {
            self.shell_ended(&key, exit);
            return Ok(());
        }
        if let Some(t) = self.typed.values_mut().find(|t| t.machine == machine && t.request == request && t.result.is_none()) {
            t.result = Some(if ok { (200, "{}".into()) } else { (422, why(exit)) });
            return Ok(());
        }
        let asked = |t: &Ticket| matches!(t, Ticket::Call { call, .. } if call.machine == machine && call.request == request);
        let Some((ticket, _)) = self.tickets.iter().find(|(_, t)| asked(t)) else { return Ok(()) };
        let ticket = *ticket;
        let Some(Ticket::Call { call, .. }) = self.tickets.get(&ticket) else { return Ok(()) };
        let result = if ok { self.sort_answer(machine, &call.kind.clone(), &exit["value"]) } else if let Reading::Upload { file } = &call.kind.clone() { self.placed(machine, file, Err(why(exit))) } else { (422, why(exit)) };
        if let Some(Ticket::Call { call, .. }) = self.tickets.get_mut(&ticket) {
            call.result = Some(result);
        }
        Ok(())
    }

    fn sort_answer(&mut self, machine: usize, kind: &Reading, value: &Value) -> (u16, String) {
        if let Reading::Upload { file } = kind {
            return self.placed(machine, file, Ok(value));
        }
        if let Reading::Picture = kind {
            return crate::pictures::placed(machine, value);
        }
        if let Reading::Found = kind {
            for m in value["matches"].as_array().into_iter().flatten() {
                if let Some(id) = id_text(&m["threadId"]) {
                    self.found.insert(id, machine);
                }
            }
            while self.found.len() > 1000 {
                self.found.pop_first();
            }
        }
        let title = |id: &str| self.machines[machine].threads.get(id).and_then(|t| t["title"].as_str()).map(String::from);
        sort_out(kind, value, title)
    }

    /// News for the list of threads.
    fn on_list(&mut self, machine: usize, v: &Value) {
        let m = &mut self.machines[machine];
        let put = |threads: &mut BTreeMap<String, Map>, t: &Value| {
            if let Some(id) = id_text(&t["id"]) {
                rows::merge(threads.entry(id).or_default(), t);
            }
        };
        match text(&v["kind"]) {
            // One that follows, about the repositories, has no threads in it.
            "snapshot" if !v["resolvedRepositoryIdentityRoots"].is_null() => return,
            "snapshot" => {
                let s = &v["snapshot"];
                m.threads.clear();
                m.projects.clear();
                s["threads"].as_array().into_iter().flatten().for_each(|t| put(&mut m.threads, t));
                for p in s["projects"].as_array().into_iter().flatten() {
                    if let Some(id) = id_text(&p["id"]) {
                        m.projects.insert(id, project(p));
                    }
                }
                m.synced = true;
                self.shells_synced();
            }
            "synchronized" => m.synced = true,
            "project.updated" => {
                if let Some(id) = id_text(&v["project"]["id"]) {
                    m.projects.insert(id, project(&v["project"]));
                }
            }
            "project.removed" => drop(m.projects.remove(text(&v["projectId"]))),
            "thread.updated" => put(&mut m.threads, &v["thread"]),
            "thread.patched" => {
                let Some(t) = m.threads.get_mut(text(&v["threadId"])) else { return };
                rows::merge(t, &v["patch"]);
            }
            "thread.removed" => drop(m.threads.remove(text(&v["threadId"]))),
            _ => return,
        }
        self.stale = true;
    }

    /// News for a conversation.
    fn on_thread(&mut self, id: &str, v: &Value) {
        let version = self.version + 1;
        let Some(open) = self.open.get_mut(id) else { return };
        let mut new = false;
        match text(&v["kind"]) {
            "snapshot" => {
                let p = &v["projection"];
                open.thread = p["thread"].clone();
                open.runs.clear();
                open.early.clear();
                p["runs"].as_array().into_iter().flatten().for_each(|r| open.run(r));
                p["messages"].as_array().into_iter().flatten().for_each(|m| open.message(m));
                (open.decided, open.advised, open.points, open.beside) = Default::default();
                p["checkpointScopes"].as_array().into_iter().flatten().for_each(|s| open.scope(s));
                p["checkpoints"].as_array().into_iter().flatten().for_each(|c| open.point(c));
                p["runtimeRequests"].as_array().into_iter().flatten().for_each(|r| open.decide(r));
                open.history = id_text(&v["historyCursor"]).filter(|_| v["hasMoreHistory"] == true);
                let raw = p["visibleTurnItems"].as_array().into_iter().flatten();
                let mut items: Vec<Item> = raw.filter_map(|i| Item::placed(i, version)).collect();
                let was = |items: &[Item]| items.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
                let old = core::mem::take(&mut open.items);
                let before = was(&old);
                // Keep what didn't change as it was, so that nobody is told about it again.
                let mut kept: BTreeMap<String, Item> = old.into_iter().map(|i| (i.id.clone(), i)).collect();
                items = items.into_iter().map(|i| match kept.remove(&i.id) {
                    Some(mut old) => {
                        old.take(i, version);
                        old
                    }
                    None => i,
                }).collect();
                for gone in kept.into_keys() {
                    open.gone.push((gone, version));
                }
                let ids = was(&items);
                // In another order, the news alone wouldn't make sense.
                let both = |of: &[String], other: &[String]| of.iter().filter(|id| other.contains(id)).cloned().collect::<Vec<_>>();
                if both(&before, &ids) != both(&ids, &before) {
                    open.since = version;
                }
                open.gone.retain(|(id, _)| !ids.contains(id));
                open.items = items;
                open.synced = true;
                new = true;
            }
            "event" => {
                let (kind, payload) = (text(&v["event"]["type"]), &v["event"]["payload"]);
                match kind {
                    "turn-item.updated" => new = open.item(payload, version),
                    "message.updated" => {
                        open.message(payload);
                        new = open.early.contains_key(text(&payload["id"]));
                    }
                    "run.created" | "run.updated" => {
                        open.run(payload);
                        new = true;
                        // Someone went back to before it.
                        if payload["status"] == "rolled_back" {
                            let run = text(&payload["id"]);
                            let over: Vec<String> = open.items.iter().filter(|i| i.run.as_deref() == Some(run)).map(|i| i.id.clone()).collect();
                            open.items.retain(|i| !over.contains(&i.id));
                            open.gone.extend(over.into_iter().map(|id| (id, version)));
                        }
                    }
                    "checkpoint-scope.created" => open.scope(payload),
                    "checkpoint.captured" => {
                        open.point(payload);
                        new = true;
                    }
                    "runtime-request.updated" => {
                        open.decide(payload);
                        new = true;
                    }
                    "thread.deleted" => open.refused = Some("that thread was deleted".into()),
                    k if k.starts_with("thread.") && payload["id"] == *id => {
                        open.thread = payload.clone();
                        new = true;
                    }
                    _ => {}
                }
            }
            "text-delta" => {
                let item = v["mirrorItemId"].as_str().unwrap_or(text(&v["id"]));
                let offset = v["offset"].as_u64().unwrap_or(u64::MAX) as usize;
                if let Some(i) = open.items.iter_mut().find(|i| i.real == item) {
                    if i.grow(offset, text(&v["chunk"]), v["done"] == true, version) {
                        new = true;
                    } else {
                        // Something was lost on the way, so begin again with all of it.
                        let m = &mut self.machines[open.machine];
                        m.out.push(json!({"_tag": "Interrupt", "requestId": open.request}).to_string());
                        open.request = m.subscribe(id);
                    }
                }
            }
            _ => {}
        }
        if new {
            open.sort_waiting(version);
            open.make_head(&self.machines[open.machine].config, version);
            self.version = version;
        }
    }

    pub(crate) fn wait(&mut self, now: u64, machine: usize, tag: &'static str, payload: Value, kind: Reading) -> Ticket {
        Ticket::Call { call: crate::Call { machine, request: String::new(), tag, payload, kind, result: None }, until: now + CALL_MS }
    }
}

impl Open {
    fn run(&mut self, r: &Value) {
        let Some(id) = id_text(&r["id"]) else { return };
        let kept = json!({"ordinal": r["ordinal"], "status": r["status"], "held": r["queueHeld"] == true, "startedAt": r["workStartedAt"].as_str().or(r["startedAt"].as_str()), "requestedAt": r["requestedAt"], "completedAt": r["completedAt"], "message": r["userMessageId"]});
        self.runs.insert(id, kept);
    }

    /// The run that this message waits for, if it does.
    fn queued(&self, message: &str) -> Option<(&String, &Value)> {
        self.runs.iter().find(|(_, r)| r["status"] == "queued" && r["message"] == *message)
    }

    fn message(&mut self, m: &Value) {
        let Some(id) = id_text(&m["id"]).filter(|_| m["role"] == "user") else { return };
        if self.queued(&id).is_none() {
            return drop(self.early.remove(&id));
        }
        self.early.insert(id, json!({"text": m["text"], "createdBy": m["createdBy"], "attachments": m["attachments"]}));
    }

    fn decide(&mut self, r: &Value) {
        if let Some(id) = id_text(&r["id"]).filter(|_| r["decision"].is_string() && self.decided.len() < 1000) {
            self.decided.insert(id, word(&r["decision"]));
        }
        if let Some(id) = id_text(&r["id"]).filter(|_| r["responseCapability"]["supportsFeedback"] == true && self.advised.len() < 1000) {
            self.advised.insert(id);
        }
    }

    fn scope(&mut self, s: &Value) {
        if let Some(id) = id_text(&s["id"]).filter(|_| !s["repositoryPath"].is_null() && self.beside.len() < 1000) {
            self.beside.insert(id);
        }
    }

    /// How a turn left things.
    fn point(&mut self, c: &Value) {
        let (Some(id), Some(scope)) = (id_text(&c["id"]), id_text(&c["scopeId"])) else { return };
        let within = c["ordinalWithinScope"].as_u64().filter(|n| *n == 0 || c["conversationOnly"] == true);
        let Some(turn) = c["appRunOrdinal"].as_u64().or(within.filter(|_| c["appRunOrdinal"].is_null())) else { return };
        if self.beside.contains(&scope) {
            return;
        }
        if c["status"] == "stale" {
            if self.points.get(&turn).is_some_and(|p| p.id == id) {
                self.points.remove(&turn);
            }
        } else if self.points.len() < 1000 {
            self.points.insert(turn, Point { id, scope, files: c["status"] == "ready" && c["conversationOnly"] != true });
        }
    }

    /// What to go back to so that this message was never sent, if there is something. A message that
    /// came in during a turn is a part of that turn.
    pub(crate) fn before(&self, item: &Item) -> Option<&Point> {
        let turn = self.runs.get(item.run.as_ref()?)?["ordinal"].as_u64()?;
        let first = self.items.iter().find(|i| i.run == item.run && i.kind() == "user")?;
        self.points.get(&turn.checked_sub(1)?).filter(|_| first.id == item.id && !item.early)
    }

    /// The turn that someone stopped, if it's the last one, and whether messages wait until it goes on.
    pub(crate) fn stopped(&self) -> (Option<&String>, bool) {
        let last = self.runs.iter().filter(|(_, r)| !matches!(text(&r["status"]), "queued" | "cancelled" | "rolled_back")).max_by_key(|(_, r)| r["ordinal"].as_u64());
        let held = self.runs.values().any(|r| r["status"] == "queued" && r["held"] == true);
        (last.filter(|(_, r)| r["status"] == "interrupted").map(|(id, _)| id), held)
    }

    /// An item came or changed. True if that is something to show.
    fn item(&mut self, raw: &Value, version: u64) -> bool {
        let at = self.items.iter().position(|i| raw["id"] == *i.real);
        match (at, Item::new(raw, version)) {
            (Some(at), Some(i)) => {
                let new = self.items[at].take(i, version);
                // What waits gets another number when something else comes first. To whoever has it
                // in its old place, it's gone from there and comes anew.
                let mut i = self.items.remove(at);
                let to = self.items.iter().rposition(|o| o.ordinal <= i.ordinal).map_or(0, |n| n + 1);
                let moves = to != at;
                if moves {
                    i.born = version;
                    self.gone.retain(|(id, _)| *id != i.id);
                    self.gone.push((i.id.clone(), version));
                }
                self.items.insert(to, i);
                new | moves
            }
            (Some(at), None) => {
                let old = self.items.remove(at);
                self.gone.push((old.id, version));
                true
            }
            (None, Some(i)) => {
                self.gone.retain(|(id, _)| *id != i.id);
                let at = self.items.iter().rposition(|o| o.ordinal <= i.ordinal).map_or(0, |n| n + 1);
                self.items.insert(at, i);
                true
            }
            (None, None) => false,
        }
    }

    /// Show the messages whose turn hasn't come yet, and mark them.
    pub(crate) fn sort_waiting(&mut self, version: u64) {
        let waiting: Vec<String> = self.early.keys().filter(|id| self.queued(id).is_some()).cloned().collect();
        self.early.retain(|id, _| waiting.contains(id));
        let mut raw = Vec::new();
        for (id, m) in &self.early {
            let Some((run, r)) = self.queued(id) else { continue };
            // It's the same item that T3 Code makes of it later. Until then nobody knows what comes before it.
            raw.push(json!({
                "id": alloc::format!("turn-item:message:{id}"), "type": "user_message", "messageId": id, "runId": run, "text": m["text"], "createdBy": m["createdBy"],
                "attachments": m["attachments"], "ordinal": r["ordinal"].as_u64().unwrap_or(0).saturating_add(LATER).saturating_mul(rows::TURN), "status": "completed",
            }));
        }
        for r in &raw {
            if self.items.iter().any(|i| !i.early && r["id"] == *i.real) {
                continue;
            }
            self.item(r, version);
            self.items.iter_mut().filter(|i| r["id"] == *i.real).for_each(|i| i.early = true);
        }
        // Someone took it back, so it never becomes one.
        let over = |i: &Item| i.early && i.run.as_ref().and_then(|r| self.runs.get(r)).is_none_or(|r| !rows::busy(text(&r["status"])));
        let over: Vec<String> = self.items.iter().filter(|i| over(i)).map(|i| i.id.clone()).collect();
        self.items.retain(|i| !over.contains(&i.id));
        self.gone.extend(over.into_iter().map(|id| (id, version)));
        for i in self.items.iter_mut().filter(|i| i.kind() == "user") {
            let queued = i.run.as_ref().and_then(|r| self.runs.get(r)).is_some_and(|r| r["status"] == "queued");
            i.mark("waits", queued.then(|| json!(true)), version);
        }
        for i in &mut self.items {
            if let Some(d) = i.request.as_ref().and_then(|r| self.decided.get(r)).cloned() {
                i.mark("decided", Some(d), version);
            }
            if i.request.as_ref().is_some_and(|r| self.advised.contains(r)) {
                i.mark("advice", Some(json!(true)), version);
            }
        }
        let back: Vec<Option<Value>> = self.items.iter().map(|i| {
            let point = if i.kind() == "user" { self.before(i) } else { None };
            // T3 Code only takes files back where nobody else works on them.
            point.map(|p| json!(if p.files && self.thread["worktreePath"].is_string() { "files" } else { "talk" }))
        }).collect();
        for (i, back) in self.items.iter_mut().zip(back) {
            i.mark("back", back, version);
        }
        while self.gone.len() > 500 {
            self.since = self.gone.remove(0).1;
        }
    }

    pub(crate) fn active(&self) -> Option<(&String, &Value)> {
        let working = |r: &Value| rows::busy(text(&r["status"])) && r["status"] != "queued";
        self.runs.iter().filter(|(_, r)| working(r)).max_by_key(|(_, r)| r["ordinal"].as_u64())
    }

    pub(crate) fn make_head(&mut self, config: &Value, version: u64) {
        let t = &self.thread;
        let last = self.runs.values().filter(|r| r["status"] != "queued").max_by_key(|r| r["ordinal"].as_u64());
        let turns = self.runs.values().filter(|r| !rows::busy(text(&r["status"]))).filter_map(|r| r["ordinal"].as_u64()).max();
        let run = self.active().map(|(id, r)| json!({"id": id, "since": rows::time(&r["startedAt"]).or(rows::time(&r["requestedAt"]))}));
        // How long each turn took, and how it ended.
        let past = |r: &Value| {
            let took = rows::time(&r["completedAt"])?.saturating_sub(rows::time(&r["startedAt"]).or(rows::time(&r["requestedAt"]))?);
            Some((r["ordinal"].as_u64()?, json!([took, word(&r["status"]), rows::time(&r["completedAt"])])))
        };
        let mut ended: Vec<(u64, Value)> = self.runs.values().filter(|r| !rows::busy(text(&r["status"]))).filter_map(past).collect();
        ended.sort_by_key(|(turn, _)| core::cmp::Reverse(*turn));
        ended.truncate(MAX_TURNS);
        let past: Map = ended.into_iter().map(|(turn, v)| (turn.to_string(), v)).collect();
        let head = json!({
            "past": past, "with": rows::called(config, &rows::model(&t["modelSelection"])),
            "title": clip(text(&t["title"]), 200), "side": rows::beside(&t["lineage"]), "project": word(&t["projectId"]), "model": rows::model(&t["modelSelection"]),
            "access": word(&t["runtimeMode"]), "plan": t["interactionMode"] == "plan", "branch": t["branch"].as_str().map(|s| clip(s, 400)), "folder": t["worktreePath"].as_str().map(|s| clip(s, 400)),
            "settled": t["settledOverride"] == "settled", "pinned": !t["pinnedAt"].is_null(),
            "run": run, "stopped": self.stopped().0.is_some(), "held": self.stopped().1, "last": last.map(|r| word(&r["status"])), "turns": turns,
        });
        self.head.set(head, version);
    }
}

fn project(p: &Value) -> Value {
    json!({"id": p["id"], "title": p["title"], "workspaceRoot": p["workspaceRoot"], "archivedAt": p["archivedAt"]})
}

/// More turns than any thread has.
const LATER: u64 = 1_000_000_000;
/// Turns whose time is told.
const MAX_TURNS: usize = 40;

/// Why something failed, in the server's words.
pub(crate) fn why(exit: &Value) -> String {
    let e = &exit["cause"][0];
    let error = if e["error"].is_null() { &e["defect"] } else { &e["error"] };
    let detail = error["detail"].as_str().or(error["cause"]["message"].as_str()).or(error["message"].as_str()).or(error.as_str());
    clip(detail.filter(|s| !s.trim().is_empty()).unwrap_or("T3 Code said no, without a reason"), 500)
}

/// All models together, in bytes.
const MAX_MODELS: usize = 24 << 10;

/// The models that can be chosen, from everything that a server says about itself.
fn models(config: &Value) -> Value {
    let option = |o: &Value| {
        let choices: Vec<Value> = o["options"].as_array()?.iter().take(12).map(|c| json!({"id": word(&c["id"]), "label": clip(text(&c["label"]), 60)})).collect();
        let usual = o["options"].as_array()?.iter().find(|c| c["isDefault"] == true).map(|c| word(&c["id"]));
        (o["type"] == "select").then(|| json!({"id": word(&o["id"]), "label": clip(text(&o["label"]), 60), "choices": choices, "usual": usual}))
    };
    let ready = |p: &&Value| p["enabled"] == true && matches!(text(&p["status"]), "ready" | "warning");
    let instances: Vec<Value> = config["providers"].as_array().into_iter().flatten().filter(ready).take(12).map(|p| {
        let models: Vec<Value> = p["models"].as_array().into_iter().flatten().take(40).map(|m| {
            let options: Vec<Value> = m["capabilities"]["optionDescriptors"].as_array().into_iter().flatten().filter_map(option).take(4).collect();
            let mut v = json!({"model": word(&m["slug"]), "name": clip(text(&m["name"]), 80), "options": options});
            if m["isDefault"] == true {
                v["usual"] = json!(true);
            }
            v
        }).collect();
        json!({"instance": word(&p["instanceId"]), "name": clip(p["displayName"].as_str().unwrap_or(text(&p["instanceId"])), 60), "models": models})
    }).collect();
    // Some have hundreds of models. The list of who there is matters more than all of those.
    let mut instances: Vec<Value> = instances;
    for most in [20, 10, 4, 0] {
        if instances.iter().map(|i| i.to_string().len()).sum::<usize>() <= MAX_MODELS {
            break;
        }
        instances.iter_mut().filter_map(|i| i["models"].as_array_mut()).for_each(|m| m.truncate(most));
    }
    let usual = &config["settings"]["defaultModelSelection"];
    json!({"access": word(&config["settings"]["defaultRuntimeMode"]), "model": if usual.is_null() { Value::Null } else { rows::model(usual) }, "agents": instances})
}
