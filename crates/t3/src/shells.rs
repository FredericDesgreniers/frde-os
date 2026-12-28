//! Terminals of a thread: what they show, and what someone types in them.
//!
//! T3 Code does most things once because they have a name. What is typed has
//! none there, so we remember here what was typed, and never send it twice.
use crate::{clip, id_text, talk::why, text, vt::Screen, word, Bridge, Ticket, CALL_MS, MAX_WINDOW, UNWATCHED_MS};
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use fos_json::{json, Value};

/// Terminals to follow at once.
const MAX_SHELLS: usize = 4;
/// What someone typed that we remember. Only what was on its way in a power cut is ever asked again.
const MAX_TYPED: usize = 500;
/// How much a terminal says about before we came, in bytes.
const HISTORY: u64 = 96 << 10;
/// The most to read of what arrives at once, in bytes.
const MOST: usize = 256 << 10;
/// When nothing came for this long, a command is probably done.
const QUIET_MS: u64 = 800;
/// The size that T3 Code gives one that nobody has seen yet.
const SIZE: (u64, u64) = (120, 30);

/// The thread, and the name of the terminal in it.
pub(crate) type Key = (String, String);

pub(crate) struct Shell {
    pub machine: usize,
    /// The request that it arrives on. Empty when it isn't followed.
    pub request: String,
    /// It should be opened if it isn't.
    start: bool,
    /// What it shows has arrived.
    ready: bool,
    /// The version in which it arrived over the connection there is now.
    since: Option<u64>,
    /// There may have been more than what arrived.
    cut: bool,
    /// Why it can't be shown.
    pub refused: Option<(u16, String)>,
    pub wanted: u64,
    screen: Screen,
    about: crate::rows::Published,
    /// The last version that someone waited on, and since when it's that.
    still: (u64, u64),
}

/// Something that was typed, and what came of it.
pub(crate) struct Typed {
    pub machine: usize,
    pub request: String,
    pub result: Option<(u16, String)>,
}

/// The end of a text, which is all that anyone would still see, and whether something came before it.
/// Reading it takes time for each letter.
fn last(s: &str) -> (&str, bool) {
    let from = s.ceil_char_boundary(s.len().saturating_sub(MOST));
    (&s[from..], from > 0)
}

fn size(v: &Value) -> Option<(u64, u64)> {
    Some((v["cols"].as_u64()?, v["rows"].as_u64()?))
}

/// What is known about one without looking at it.
pub(crate) fn summary(t: &Value) -> Option<(Key, Value)> {
    let key = (id_text(&t["threadId"])?, id_text(&t["terminalId"])?);
    let v = json!({"name": key.1, "label": clip(text(&t["label"]), 60), "busy": t["hasRunningSubprocess"] == true, "open": matches!(text(&t["status"]), "running" | "starting")});
    Some((key, v))
}

impl Bridge {
    /// Follow a terminal, if we don't already. `again` looks anew at one that couldn't be shown.
    pub(crate) fn follow_shell(&mut self, now: u64, key: &Key, again: bool) {
        if !self.shells.contains_key(key) {
            let Some(machine) = self.home(&key.0) else { return };
            while self.shells.len() >= MAX_SHELLS {
                let Some(oldest) = self.shells.iter().min_by_key(|(_, s)| s.wanted).map(|(k, _)| k.clone()) else { break };
                self.leave(&oldest);
            }
            self.version += 1;
            let screen = Screen::new(SIZE.0, SIZE.1, self.version);
            let shell = Shell { machine, request: String::new(), start: false, ready: false, since: None, cut: false, refused: None, wanted: now, screen, about: Default::default(), still: (0, 0) };
            self.shells.insert(key.clone(), shell);
        }
        let Some(s) = self.shells.get_mut(key) else { return };
        s.wanted = now;
        if again && s.refused.take().is_some() {
            (s.ready, s.still) = (false, (0, 0));
            self.hang_up(key);
        }
        self.look_at(key);
    }

    fn look_at(&mut self, key: &Key) {
        let Some((machine, start)) = self.shells.get(key).filter(|s| s.request.is_empty() && s.refused.is_none()).map(|s| (s.machine, s.start)) else { return };
        if !self.machines[machine].connected {
            return;
        }
        let folder = self.folder(machine, &key.0).filter(|_| start);
        if start && folder.is_none() {
            // The list of threads says where, and `on_list` comes back here once it's there.
            if let Some(s) = self.shells.get_mut(key).filter(|_| self.machines[machine].synced) {
                (s.start, s.refused) = (false, Some((404, "its folder isn't known".into())));
            }
            return;
        }
        // Its size is for whoever has it on a larger screen to say.
        let mut ask = json!({"threadId": key.0, "terminalId": key.1, "maxHistoryBytes": HISTORY});
        match folder {
            Some(folder) => {
                let own = self.own_folder(machine, &key.0);
                (ask["cwd"], ask["worktreePath"], ask["restartIfNotRunning"]) = (json!(folder), json!(own), json!(true));
            }
            None => ask["resume"] = json!(true),
        }
        let m = &mut self.machines[machine];
        if m.shells.is_empty() {
            m.shells = m.request("subscribeTerminalMetadata", &json!({}));
        }
        let request = m.request("terminal.attach", &ask);
        if let Some(s) = self.shells.get_mut(key) {
            s.request = request;
        }
    }

    fn hang_up(&mut self, key: &Key) {
        let Some(s) = self.shells.get_mut(key) else { return };
        let request = core::mem::take(&mut s.request);
        let m = &mut self.machines[s.machine];
        if m.connected && !request.is_empty() {
            m.out.push(json!({"_tag": "Interrupt", "requestId": request}).to_string());
        }
    }

    /// Stop looking at one. It goes on without us.
    fn leave(&mut self, key: &Key) {
        self.hang_up(key);
        self.shells.remove(key);
    }

    pub(crate) fn tidy_shells(&mut self, now: u64) {
        let old: Vec<Key> = self.shells.iter().filter(|(_, s)| now >= s.wanted + UNWATCHED_MS).map(|(k, _)| k.clone()).collect();
        old.iter().for_each(|k| self.leave(k));
    }

    pub(crate) fn shells_up(&mut self, machine: usize) {
        self.machines[machine].shells.clear();
        let keys: Vec<Key> = self.shells.iter().filter(|(_, s)| s.machine == machine).map(|(k, _)| k.clone()).collect();
        for key in keys {
            if let Some(s) = self.shells.get_mut(&key) {
                (s.request, s.since, s.refused) = (String::new(), None, None);
            }
            self.look_at(&key);
        }
    }

    /// The list of threads arrived, and with it their folders.
    pub(crate) fn shells_synced(&mut self) {
        let keys: Vec<Key> = self.shells.keys().cloned().collect();
        keys.iter().for_each(|k| self.look_at(k));
    }

    pub(crate) fn shells_down(&mut self, machine: usize) {
        self.shells.values_mut().filter(|s| s.machine == machine).for_each(|s| s.request.clear());
        for t in self.typed.values_mut().filter(|t| t.machine == machine && t.result.is_none()) {
            t.result = Some((502, "the connection broke just then, so look whether it arrived".into()));
        }
    }

    /// News about which terminals there are.
    pub(crate) fn on_shells(&mut self, machine: usize, v: &Value) {
        let m = &mut self.machines[machine];
        match text(&v["type"]) {
            "snapshot" => m.terminals = v["terminals"].as_array().into_iter().flatten().take(500).filter_map(summary).collect(),
            "upsert" if m.terminals.len() < 500 => m.terminals.extend(summary(&v["terminal"])),
            "remove" => drop(m.terminals.remove(&(text(&v["threadId"]).into(), text(&v["terminalId"]).into()))),
            _ => return,
        }
        let keys: Vec<Key> = self.shells.iter().filter(|(_, s)| s.machine == machine).map(|(k, _)| k.clone()).collect();
        for key in keys {
            self.tell_about(&key, |_| {});
        }
    }

    /// Change what is known about a terminal, other than what it shows.
    fn tell_about(&mut self, key: &Key, change: impl FnOnce(&mut Value)) {
        let Some(s) = self.shells.get_mut(key) else { return };
        let mut about = s.about.value.clone();
        if !about.is_object() {
            about = json!({"state": "starting"});
        }
        change(&mut about);
        let all = &self.machines[s.machine].terminals;
        let others: Vec<&Value> = all.iter().filter(|(k, _)| k.0 == key.0).map(|(_, v)| v).take(20).collect();
        about["all"] = json!(others);
        if s.about.set(about, self.version + 1) {
            self.version += 1;
        }
    }

    /// News for a terminal.
    pub(crate) fn on_shell(&mut self, key: &Key, v: &Value) {
        let version = self.version + 1;
        let Some(s) = self.shells.get_mut(key) else { return };
        match text(&v["type"]) {
            "snapshot" | "restarted" | "started" => {
                let of = &v["snapshot"];
                let (cols, rows) = size(of).unwrap_or(SIZE);
                s.screen = Screen::new(cols, rows, version);
                let (history, cut) = last(text(&of["history"]));
                s.screen.write(history, version);
                // The server keeps to the length that we ask for without a word, and then less can be left of it.
                s.cut = cut || history.len() as u64 > HISTORY / 2;
                // Whoever asked something in there has its answer by now.
                s.screen.reply();
                (s.ready, s.start, s.refused, s.since) = (true, false, None, Some(version));
                self.version = version;
                self.tell_about(key, |a| {
                    *a = json!({"state": word(&of["status"]), "code": of["exitCode"].as_i64(), "why": of["error"].as_str().map(|e| clip(e, 300)), "label": clip(text(&of["label"]), 60)});
                });
            }
            "output" => {
                let (data, cut) = last(text(&v["data"]));
                s.screen.write(data, version);
                s.cut |= cut;
                self.version = version;
                let reply = s.screen.reply();
                if !reply.is_empty() {
                    self.machines[s.machine].request("terminal.write", &json!({"threadId": key.0, "terminalId": key.1, "data": reply, "reply": true}));
                }
            }
            "cleared" => {
                s.screen = Screen::new(s.screen.cols as u64, s.screen.rows as u64, version);
                self.version = version;
            }
            "activity" => {
                if let Some((cols, rows)) = size(v) {
                    s.screen.resize(cols, rows, version);
                    self.version = version;
                }
                self.tell_about(key, |a| (a["label"], a["busy"]) = (json!(clip(text(&v["label"]), 60)), json!(v["hasRunningSubprocess"] == true)));
            }
            "exited" => self.tell_about(key, |a| (a["state"], a["code"], a["busy"]) = (json!("exited"), json!(v["exitCode"].as_i64()), json!(false))),
            "error" => self.tell_about(key, |a| (a["state"], a["why"]) = (json!("error"), json!(clip(text(&v["message"]), 300)))),
            "closed" => s.refused = Some((404, NONE.into())),
            _ => {}
        }
    }

    /// A terminal isn't followed any more, because of the server.
    pub(crate) fn shell_ended(&mut self, key: &Key, exit: &Value) {
        let Some(s) = self.shells.get_mut(key) else { return };
        (s.request, s.start) = (String::new(), false);
        let error = &exit["cause"][0]["error"];
        s.refused = Some(match text(&error["_tag"]) {
            _ if exit["_tag"] == "Success" => (404, NONE.into()),
            "TerminalSessionLookupError" => (404, NONE.into()),
            "TerminalCwdNotFoundError" => (422, format!("its folder isn't there any more: {}", clip(text(&error["cwd"]), 300))),
            _ => (422, why(exit)),
        });
    }

    pub(crate) fn shell(&mut self, now: u64, key: &Key, after: Option<&str>, words: Option<u64>, watch: bool, late: bool) -> Option<(u16, String)> {
        let from = after;
        let after = self.version_of(after);
        let cursor = self.cursor();
        let Some(s) = self.shells.get_mut(key) else { return late.then(|| (404, "there's no such thread".into())) };
        if let Some(no) = &s.refused {
            return Some(no.clone());
        }
        if !s.ready {
            let (m, machine) = (&self.machines[s.machine], s.machine);
            let hopeless = !m.connected && m.why != "connecting";
            return (late || hopeless).then(|| (503, self.missing(machine)));
        }
        let latest = s.screen.version.max(s.about.version);
        if let Some(asked) = words {
            if s.still.0 != latest {
                s.still = (latest, now);
            }
            let busy = s.about.value["busy"] == true;
            let quiet = now >= s.still.1.max(asked) + QUIET_MS && !busy;
            let (text, before) = s.screen.words();
            let v = json!({"cursor": cursor, "text": text, "before": before, "cut": s.cut, "state": s.about.value["state"], "code": s.about.value["code"], "busy": busy || !quiet});
            return (quiet || late).then(|| (200, v.to_string()));
        }
        let after = after.filter(|v| *v >= s.screen.whole);
        let since = after.unwrap_or(0);
        if latest <= since {
            return (!watch || late).then(|| (204, String::new()));
        }
        let mut v = s.screen.since(since, MAX_WINDOW);
        (v["cursor"], v["from"], v["all"]) = (json!(cursor), json!(from), json!(after.is_none()));
        if s.about.version > since {
            v["about"] = s.about.value.clone();
        }
        Some((200, v.to_string()))
    }

    /// Do something with a terminal.
    pub(crate) fn change_shell(&mut self, now: u64, key: Key, what: &str, id: &str, body: &Value) -> Result<Ticket, (u16, String)> {
        let machine = self.home(&key.0).ok_or((404, "there's no such thread".to_string()))?;
        if what == "write" && self.typed.contains_key(id) {
            return Ok(Ticket::Typed { id: id.into(), until: now + CALL_MS });
        }
        if !self.machines[machine].connected {
            // Nobody wants a command to run when they no longer expect it.
            return Err((503, self.missing(machine)));
        }
        match what {
            // One that is open stays as it is.
            "open" => {
                self.follow_shell(now, &key, true);
                self.hang_up(&key);
                if let Some(s) = self.shells.get_mut(&key) {
                    s.start = true;
                }
                self.look_at(&key);
                Ok(Ticket::Answer(200, "{}".into()))
            }
            "close" => {
                let payload = json!({"threadId": key.0, "terminalId": key.1, "deleteHistory": true});
                Ok(self.wait(now, machine, "terminal.close", payload, crate::Reading::Done(json!({}))))
            }
            "write" => {
                // What we remember is gone when we start again, and then the same could come twice. And while the
                // connection was gone, something else may have begun to run there.
                let since = self.shells.get(&key).and_then(|s| s.since);
                if !self.version_of(body["seen"].as_str()).is_some_and(|seen| since.is_some_and(|since| seen >= since)) {
                    return Err((409, "look at the terminal first, and say as `seen` which cursor that gave".into()));
                }
                let open = self.shells.get(&key).filter(|s| s.ready && s.refused.is_none() && !s.request.is_empty() && s.about.value["state"] == "running");
                let screen = &open.ok_or((409, "that terminal isn't open".to_string()))?.screen;
                let mut data = screen.text(body["text"].as_str().unwrap_or(""));
                if let Some(name) = body["key"].as_str() {
                    data += &screen.key(name).ok_or((400, "`key` is enter, tab, escape, up, down, left, right, home, end, page-up, page-down, backspace, delete, back-tab or ctrl- and a letter".to_string()))?;
                }
                if data.is_empty() || data.len() > crate::ask::MAX_TEXT {
                    return Err((400, "give a `text`, a `key`, or both, and not too long".into()));
                }
                while self.typed.len() >= MAX_TYPED {
                    // What has no answer yet could still be asked again.
                    let Some(at) = self.typed_order.iter().position(|id| self.typed.get(id).is_none_or(|t| t.result.is_some())) else {
                        return Err((503, "too much is on its way to terminals already".into()));
                    };
                    self.typed_order.remove(at).map(|oldest| self.typed.remove(&oldest));
                }
                let request = self.machines[machine].request("terminal.write", &json!({"threadId": key.0, "terminalId": key.1, "data": data}));
                self.typed.insert(id.into(), Typed { machine, request, result: None });
                self.typed_order.push_back(id.into());
                Ok(Ticket::Typed { id: id.into(), until: now + CALL_MS })
            }
            _ => Err((404, "a terminal can't do that".into())),
        }
    }
}

const NONE: &str = "that terminal isn't open";
