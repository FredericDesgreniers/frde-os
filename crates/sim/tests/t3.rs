//! Threads of T3 Code, from its server to whoever looks at them: with
//! connections that break, power cuts, and servers that send nonsense.
use fos_effects::{Carrier, To, Wire};
use fos_harness::{Actor, EffectKind, EffectResult, Live, Outcome, Runtime};
use fos_sim::{disk::SimDisk, t3::T3, Rng, EXTENSIONS};
use fos_t3::{trust, Ask, Bridge};
use fos_net::{Failure, Request, Response};
use fos_ui::Node;
use fos_json::{json, Value};

const THREAD: &str = "a1f00000-0000-4000-8000-000000000001";

fn get(url: &str) -> Ask {
    Ask { method: "GET".into(), url: url.into(), ..Default::default() }
}
fn put(url: &str, body: Value) -> Ask {
    Ask { method: "PUT".into(), url: url.into(), body: body.to_string(), watch: false }
}

/// The one that asks, the bridge, and a T3 server, with a cable between the last two.
struct World {
    t3: T3,
    bridge: Bridge,
    up: bool,
    now: u64,
    /// What the machine asked and has no answer to yet. Without a ticket, its connection broke.
    waits: Vec<(u64, Ask, Option<u64>)>,
    /// Nobody has paired this computer yet.
    unpaired: bool,
    /// Whether the person can be asked for a pairing link, and how often they were.
    asked: Option<u32>,
    /// No file reaches T3 Code.
    loses: bool,
}

/// The way from the machine to the program next to it, as `xtask` answers there.
impl Wire for World {
    fn start(&mut self, now: u64, id: u64, _: To, request: Request) {
        assert!(request.method == "POST" && request.url.ends_with("/t3"), "{request:?}");
        let ask = Ask::from(&fos_json::from_slice(&request.body).unwrap());
        let ticket = self.bridge.ask(now, &ask);
        self.waits.push((id, ask, Some(ticket)));
    }
    fn keep(&mut self, _: u64, wanted: impl Fn(u64) -> bool) {
        for (_, _, ticket) in self.waits.extract_if(.., |w| !wanted(w.0)) {
            ticket.into_iter().for_each(|t| self.bridge.forget(t));
        }
    }
    fn finished(&mut self) -> Vec<(u64, Result<Response, Failure>)> {
        let mut out = vec![];
        for (id, ask, ticket) in core::mem::take(&mut self.waits) {
            let answer = match ticket {
                None => Err(Failure { reason: "the connection broke".into(), maybe: true }),
                // Whoever watches waits until someone pairs.
                Some(_) if ask.wants_files() => Ok((409, "nobody has this screen open in a browser".into())),
                Some(_) if ask.wants_pairing() => Ok(match &mut self.asked {
                    Some(n) => { *n += 1; (200, "{}".into()) }
                    None => (409, "nobody has this screen open in a browser".into()),
                }),
                Some(_) if self.unpaired && !ask.can_wait() => Ok(ask.unpaired()),
                Some(t) => match if self.unpaired { None } else { self.bridge.answer(self.now, t) } {
                    Some(answer) => Ok(answer),
                    None => {
                        self.waits.push((id, ask, ticket));
                        continue;
                    }
                },
            };
            out.push((id, answer.map(|(status, body)| Response { status, headers: vec![], body: body.into_bytes(), truncated: false })));
        }
        out
    }
}

impl World {
    fn new() -> World {
        let mut w = World { t3: T3::default(), bridge: Bridge::new("one", &["laptop".into()]), up: false, now: 0, waits: vec![], unpaired: false, asked: None, loses: false };
        w.connect();
        w
    }
    fn connect(&mut self) {
        self.t3.connect();
        self.bridge.up(0);
        self.up = true;
    }
    fn cut(&mut self) {
        self.bridge.down(0, "the cable is out");
        self.up = false;
    }
    /// Move what is on its way. True if there was anything.
    fn step(&mut self) -> bool {
        if !self.up {
            return false;
        }
        let there = self.bridge.say(0);
        there.iter().for_each(|f| self.t3.hear(f));
        let back = self.t3.say();
        back.iter().for_each(|f| self.bridge.heard(0, f).unwrap());
        let pages = self.bridge.fetches(0);
        for p in &pages {
            let page = self.t3.history(&p.path);
            self.bridge.fetched(p.ticket, Ok(&page));
        }
        let files = self.bridge.uploads(0);
        for f in &files {
            let size = self.t3.places.iter().find(|p| p.0 == f.path).unwrap().1["sizeBytes"].as_u64().unwrap();
            assert!(self.t3.uploaded(&f.path, size as usize));
            self.bridge.uploaded(&f.file, if self.loses { Err("the connection was lost on the way") } else { Ok(()) });
        }
        !(there.is_empty() && back.is_empty() && pages.is_empty() && files.is_empty())
    }
    fn settle(&mut self) {
        while self.step() {}
    }
    fn ask(&mut self, ask: &Ask) -> (u16, Value) {
        let ticket = self.bridge.ask(self.now, ask);
        for _ in 0..100 {
            self.settle();
            if let Some((status, text)) = self.bridge.answer(self.now, ticket) {
                return (status, fos_json::from_str(&text).unwrap_or(json!(text)));
            }
            self.now += 1000;
        }
        panic!("no answer to {ask:?}");
    }
    fn good(&mut self, ask: &Ask) -> Value {
        let (status, v) = self.ask(ask);
        assert_eq!(status, 200, "{ask:?}: {v}");
        v
    }
}

/// What an app keeps of a thread or of the list, and how it takes in the news.
#[derive(Clone, Default, Debug, PartialEq)]
struct Kept {
    cursor: String,
    head: Value,
    items: Vec<Value>,
}

impl Kept {
    fn take(&mut self, v: &Value) {
        assert!(v["all"] == true || v["from"] == *self.cursor);
        if v["all"] == true {
            self.items.clear();
        }
        self.cursor = v["cursor"].as_str().unwrap().into();
        for key in ["head", "about"] {
            if !v[key].is_null() {
                self.head = v[key].clone();
            }
        }
        for gone in v["gone"].as_array().unwrap() {
            self.items.retain(|i| i["id"] != *gone);
        }
        for new in v.get("items").unwrap_or(&v["threads"]).as_array().unwrap() {
            let mut new = new.clone();
            let (more, after) = (new["add"].take(), new["after"].take());
            new.as_object_mut().unwrap().retain(|_, v| !v.is_null());
            match self.items.iter().position(|i| i["id"] == new["id"]) {
                Some(at) => {
                    let old = &mut self.items[at];
                    let text = old["text"].as_str().unwrap_or("").to_string() + more.as_str().unwrap_or("");
                    if new["k"].is_null() && new["title"].is_null() {
                        if new["text"].is_null() { old["text"] = json!(text) } else { old["text"] = new["text"].clone() }
                    } else {
                        if new["text"].is_null() && !text.is_empty() {
                            new["text"] = json!(text);
                        }
                        *old = new;
                    }
                }
                None => {
                    let at = after.as_str().map_or(if v["all"] == true { self.items.len() } else { 0 }, |a| self.items.iter().position(|i| i["id"] == a).unwrap() + 1);
                    self.items.insert(at, new);
                }
            }
        }
    }
}

fn sorted(mut k: Kept) -> Kept {
    k.cursor.clear();
    k.items.sort_by_key(|i| i["id"].to_string());
    // Texts that are empty may be there or not.
    for i in &mut k.items {
        if i["text"] == "" {
            i.as_object_mut().unwrap().remove("text");
        }
    }
    k
}

/// Whatever happens to connections, to the bridge and to the one who looks:
/// it ends up seeing what is there, and every message arrives exactly once.
fn chaos(seed: u64, count: &mut [u32; 6]) {
    let mut rng = Rng::new(seed);
    let mut w = World::new();
    let (mut list, mut thread) = (Kept::default(), Kept::default());
    let address = format!("t3://threads/{THREAD}");
    let mut watching: Vec<(u64, bool)> = vec![];
    let mut sent: Vec<String> = vec![];
    let mut waiting: Vec<(u64, Ask)> = vec![];
    let mut live: Option<String> = None;
    let mut older = thread.clone();
    let mut started = 0;
    for step in 0..300 {
        w.now += rng.below(3000);
        match rng.below(24) {
            0 if w.up => {
                count[0] += 1;
                w.cut();
            }
            1..=3 if !w.up => w.connect(),
            4 => w.t3.begin(THREAD, "running"),
            5 => {
                w.t3.end(THREAD, rng.pick(&["completed", "failed"]));
                live = None;
            }
            6..=9 => {
                let words = *rng.pick(&["Hello ", "**naïve** ", "😀 ", "x\n\n", ""]);
                live = Some(w.t3.says(THREAD, live.as_deref(), words));
            }
            10 => {
                let name = w.t3.item(THREAD, json!({"type": "command_execution", "input": format!("ls {step}"), "status": "running"}));
                if rng.below(2) == 0 {
                    w.t3.item(THREAD, json!({"id": name, "type": "command_execution", "input": format!("ls {step}"), "exitCode": rng.below(2), "output": "x"}));
                }
            }
            11 => w.t3.asks(THREAD, rng.below(2) == 0),
            12 => {
                started += 1;
                w.t3.add(&format!("b2f00000-0000-4000-8000-{started:012}"), &format!("Thread {started}"));
            }
            13 => {
                let text = format!("message {step}");
                let how = *rng.pick(&["auto", "queue"]);
                let ask = put(&format!("{address}/send"), json!({"id": format!("send-{seed}-{step}"), "text": text, "how": how}));
                waiting.push((w.bridge.ask(w.now, &ask), ask));
                sent.push(text);
            }
            14 => {
                // The computer that runs the bridge starts again, and with it the connection.
                count[1] += 1;
                w.bridge = Bridge::new(&format!("word{step}"), &["laptop".into()]);
                watching.clear();
                w.connect();
                // Whoever waited for an answer asks again.
                for (ticket, ask) in &mut waiting {
                    *ticket = w.bridge.ask(w.now, ask);
                }
            }
            15 => {
                // The one who looks goes back to an older state.
                count[2] += 1;
                thread = older.clone();
                watching.retain(|(_, l)| *l);
            }
            16 => older = thread.clone(),
            17 => w.bridge.tidy(w.now),
            _ => {}
        }
        if rng.below(3) > 0 {
            w.step();
        }
        for is_list in [true, false] {
            if !watching.iter().any(|(_, l)| *l == is_list) {
                let (url, kept) = if is_list { ("t3://threads", &list) } else { (address.as_str(), &thread) };
                let ask = Ask { watch: true, ..get(&format!("{url}?after={}", kept.cursor)) };
                watching.push((w.bridge.ask(w.now, &ask), is_list));
            }
        }
        watching.retain(|(ticket, is_list)| {
            let Some((status, text)) = w.bridge.answer(w.now, *ticket) else { return true };
            if status == 200 {
                let v: Value = fos_json::from_str(&text).unwrap();
                count[if v["all"] == true { 3 } else { 4 }] += 1;
                assert!(text.len() < 60_000, "seed {seed}");
                if *is_list { &mut list } else { &mut thread }.take(&v);
            }
            false
        });
        waiting = waiting.into_iter().filter_map(|(ticket, ask)| match w.bridge.answer(w.now, ticket) {
            None => Some((ticket, ask)),
            Some((200, _)) => None,
            Some((status, why)) => {
                assert!(status == 504, "seed {seed}: {status} {why}");
                count[5] += 1;
                Some((w.bridge.ask(w.now, &ask), ask))
            }
        }).collect();
    }
    // In the end all is well again.
    if !w.up {
        w.connect();
    }
    w.settle();
    for (ticket, _) in waiting {
        assert_eq!(w.bridge.answer(w.now, ticket).map(|a| a.0), Some(200), "seed {seed}");
    }
    for (url, kept) in [("t3://threads".to_string(), &mut list), (address, &mut thread)] {
        if let (200, v) = w.ask(&get(&format!("{url}?after={}", kept.cursor))) {
            kept.take(&v);
        }
        let mut fresh = Kept::default();
        fresh.take(&w.good(&get(&url)));
        if !fresh.items.first().is_some_and(|f| f["k"] == "user") || kept.items.len() == fresh.items.len() {
            assert_eq!(sorted(kept.clone()), sorted(fresh), "seed {seed}: {url}");
        }
    }
    let mut arrived: Vec<String> = w.t3.messages.iter().map(|(_, m)| m.clone()).collect();
    arrived.sort();
    sent.sort();
    assert_eq!(arrived, sent, "seed {seed}");
}

fn runs(first: u64) {
    let n = std::env::var("CHAOS_RUNS").ok().and_then(|n| n.parse().ok()).unwrap_or(300);
    let mut count = [0; 6];
    let seeds = std::env::var("SEED").ok().and_then(|s| s.parse().ok()).map_or(first..first + n, |s: u64| s..s + 1);
    seeds.for_each(|seed| chaos(seed, &mut count));
    println!("{count:?}");
    assert!(n < 100 || count.iter().all(|c| *c > 0), "{count:?}");
}
#[test] fn chaos_a() { runs(0) }
#[test] fn chaos_b() { runs(1_000_000) }

#[test]
fn a_thread_from_start_to_end() {
    let mut w = World::new();
    let l = w.good(&get("t3://threads"));
    assert_eq!((&l["threads"][0]["title"], &l["threads"][0]["state"], &l["all"]), (&json!("Fix the login page"), &json!("idle"), &json!(true)));
    assert_eq!((&l["about"]["machines"][0], &l["about"]["projects"][0]["title"]), (&json!({"name": "laptop", "there": true}), &json!("shop")));
    let agents = w.good(&get("t3://agents"));
    assert_eq!((agents["agents"].as_array().unwrap().len(), &agents["agents"][0]["models"][0]["options"][0]["usual"]), (1, &json!("high")));

    // A new thread, asked for twice.
    let new = put("t3://threads", json!({"id": "new-1234", "project": fos_sim::t3::PROJECT, "text": "Make a cart\nwith a total", "model": {"instance": "claudeAgent", "model": "claude-test", "options": [{"id": "effort", "value": "low"}]}, "access": "full-access", "where": "worktree", "branch": "next"}));
    let id = w.good(&new)["thread"].as_str().unwrap().to_string();
    assert_eq!(w.good(&new)["thread"], id.as_str());
    assert_eq!(w.t3.messages, [(id.clone(), "Make a cart\nwith a total".to_string())]);
    let sent = w.t3.done.last().unwrap();
    assert_eq!((&sent["title"], &sent["workspaceStrategy"], &sent["modelSelection"]["options"][0]["value"]), (&json!("Make a cart"), &json!({"type": "worktree", "baseRef": "next"}), &json!("low")));

    let address = format!("t3://threads/{id}");
    let mut kept = Kept::default();
    kept.take(&w.good(&get(&address)));
    assert!(kept.head["run"]["id"].is_string() && kept.items[0]["k"] == "user", "{kept:?}");
    // It asks, and is answered.
    w.t3.asks(&id, true);
    w.settle();
    kept.take(&w.good(&get(&format!("{address}?after={}", kept.cursor))));
    let ask = kept.items.last().unwrap().clone();
    assert_eq!((&ask["open"], &ask["questions"][0]["options"][1]["label"]), (&json!(true), &json!("Blue")));
    let l = w.good(&get("t3://threads"));
    assert!(l["threads"].as_array().unwrap().iter().any(|t| t["id"] == id.as_str() && t["state"] == "asks"), "{l}");
    w.good(&put(&format!("{address}/answer"), json!({"id": "answer-1", "item": ask["id"], "answers": {"Which color?": "Blue"}})));
    assert_eq!(w.t3.answers[0]["answers"]["Which color?"], "Blue");
    // Why something was refused reaches the one who asked.
    let (status, why) = w.ask(&put(&format!("{address}/answer"), json!({"id": "answer-2", "item": ask["id"], "decision": "accept"})));
    assert_eq!((status, why), (422, json!("That was answered already.")));

    // One message waits, and is what comes next.
    w.good(&put(&format!("{address}/send"), json!({"id": "send-1", "text": "And tests", "how": "queue"})));
    kept.take(&w.good(&get(&format!("{address}?after={}", kept.cursor))));
    assert_eq!((&kept.items.last().unwrap()["text"], &kept.items.last().unwrap()["waits"]), (&json!("And tests"), &json!(true)));
    w.good(&put(&format!("{address}/stop"), json!({"id": "stop-1"})));
    w.good(&put(&format!("{address}/release"), json!({"id": "release-1"})));
    kept.take(&w.good(&get(&format!("{address}?after={}", kept.cursor))));
    assert!(kept.items.last().unwrap()["waits"].is_null() && kept.head["run"]["id"].as_str().unwrap().ends_with(":2"), "{kept:?}");

    let changes = w.good(&get(&format!("{address}/changes")));
    assert!(changes["changes"].as_array().unwrap().len() == 1 && changes["changes"][0]["files"][0]["diff"].as_str().unwrap().contains("+new"));
    assert_eq!(changes["changes"][0]["files"][0]["path"], "login.ts");
    let one = w.good(&get(&format!("{address}/changes?file=other.ts")));
    assert_eq!(one["changes"][0]["files"], json!([]));
    let found = w.good(&get("t3://search?q=cart"));
    assert_eq!((&found["found"][0]["id"], &found["found"][0]["title"]), (&json!(id), &json!("Make a cart")));
    let tool = w.t3.item(&id, json!({"type": "command_execution", "input": "cargo test", "output": "ok ".repeat(40_000), "exitCode": 0}));
    w.settle();
    kept.take(&w.good(&get(&format!("{address}?after={}", kept.cursor))));
    let shown = kept.items.last().unwrap();
    assert!(shown["name"] == "cargo test" && shown.to_string().len() < 200 && tool.len() > 40);
    // All of a long output, a page at a time.
    let (mut all, mut from) = (String::new(), json!(0));
    while !from.is_null() {
        let page = w.good(&get(&format!("{address}/items/{}?from={from}", shown["id"].as_str().unwrap())));
        all += page["text"].as_str().unwrap();
        from = page["next"].clone();
    }
    assert!(all.starts_with("$ cargo test\nok ok") && all.len() > 120_000);
}

/// What came before is there page by page, from memory and from the server.
#[test]
fn older_messages() {
    let mut w = World::new();
    w.t3.begin(THREAD, "running");
    for n in 0..400 {
        w.t3.item(THREAD, json!({"type": "assistant_message", "text": format!("{n:03} {}", "word ".repeat(100))}));
    }
    w.t3.threads.get_mut(THREAD).unwrap().hidden = 150;
    let v = w.good(&get(&format!("t3://threads/{THREAD}")));
    let mut seen: Vec<String> = v["items"].as_array().unwrap().iter().map(|i| i["text"].as_str().unwrap()[..3].into()).collect();
    let (mut first, mut earlier) = (v["items"][0]["id"].clone(), v["earlier"].clone());
    let mut pages = 0;
    while earlier == true {
        let v = w.good(&get(&format!("t3://threads/{THREAD}/before/{}", first.as_str().unwrap())));
        seen.splice(..0, v["items"].as_array().unwrap().iter().map(|i| i["text"].as_str().unwrap()[..3].into()));
        (first, earlier) = (v["items"][0]["id"].clone(), v["earlier"].clone());
        pages += 1;
    }
    assert!(pages > 2);
    assert_eq!(seen, (0..400).map(|n| format!("{n:03}")).collect::<Vec<_>>());
    // Nobody is told about them as if they were new.
    let c = w.good(&get(&format!("t3://threads/{THREAD}")))["cursor"].clone();
    assert_eq!(w.ask(&get(&format!("t3://threads/{THREAD}?after={}", c.as_str().unwrap()))).0, 204);
}

/// Without a change there is no news, also when the connection was made again.
#[test]
fn quiet_when_nothing_changes() {
    let mut w = World::new();
    w.t3.begin(THREAD, "running");
    w.t3.says(THREAD, None, "Working on it");
    let address = format!("t3://threads/{THREAD}");
    let (l, t) = (w.good(&get("t3://threads")), w.good(&get(&address)));
    w.cut();
    w.connect();
    w.settle();
    let cursor = |v: &Value| v["cursor"].as_str().unwrap().to_string();
    assert_eq!(w.ask(&get(&format!("{address}?after={}", cursor(&t)))).0, 204);
    // Words don't change the list. Only the watcher of the thread hears of them.
    let l = w.ask(&get(&format!("t3://threads?after={}", cursor(&l)))).1;
    assert!(l == "" || l["threads"] == json!([]), "{l}");
    // A change is told to who waits, and only what is new.
    let name = w.t3.threads[THREAD].items[0]["id"].as_str().unwrap().to_string();
    let ask = Ask { watch: true, ..get(&format!("{address}?after={}", cursor(&t))) };
    let ticket = w.bridge.ask(w.now, &ask);
    w.settle();
    assert_eq!(w.bridge.answer(w.now + 1000, ticket), None);
    w.t3.says(THREAD, Some(&name), ", nearly done");
    w.settle();
    let v: Value = fos_json::from_str(&w.bridge.answer(w.now + 2000, ticket).unwrap().1).unwrap();
    assert_eq!(v["items"], json!([{"id": t["items"][0]["id"], "add": ", nearly done"}]));
}

#[test]
fn what_is_not_encrypted_stays_private() {
    for (ip, private) in [
        ("127.0.0.1", true), ("::1", true), ("100.64.0.1", true), ("100.127.255.255", true), ("100.128.0.1", false), ("100.63.0.1", false),
        ("192.168.1.5", false), ("10.0.0.1", false), ("8.8.8.8", false), ("2001:db8::1", false),
    ] {
        let ip = ip.parse().unwrap();
        assert_eq!((trust::may_reach(false, ip), trust::may_reach(true, ip)), (private, true), "{ip}");
        assert_eq!(trust::may_name(false, &ip.to_string()), private, "{ip}");
    }
    for (name, private) in [("localhost", true), ("laptop.tail1.ts.net", true), ("evilts.net", false), ("ts.net.box.example", false), ("localhost.box.example", false), ("box.example", false), ("", false)] {
        assert_eq!((trust::may_name(false, name), trust::may_name(true, name)), (private, true), "{name}");
    }
}

#[test]
fn a_token_that_works_for_everyone_is_refused() {
    let token = |kind: Value| json!({"access_token": "it", "token_type": kind});
    assert_eq!([json!("DPoP"), json!("dpop")].map(|k| trust::bound(&token(k)).map(String::from)), [Some("it".to_string()), Some("it".to_string())]);
    for bad in [token(json!("Bearer")), token(json!(null)), json!({"access_token": "it"}), json!({"token_type": "DPoP"}), json!(null)] {
        assert_eq!(trust::bound(&bad), None, "{bad}");
    }
}

#[test]
fn asks_that_make_no_sense() {
    let mut w = World::new();
    w.settle();
    let send = format!("t3://threads/{THREAD}/send");
    for (ask, status) in [
        (get("https://a.test"), 400), (get("t3://"), 404), (get("t3://threads/none"), 404), (get("t3://%zz"), 400), (get("t3://search?q=a"), 400),
        (get("t3://agents?on=other"), 404), (get("t3://branches?project=none"), 404), (get(&format!("t3://threads/{THREAD}/items/none")), 409),
        (put(&send, json!({"text": "no id"})), 400), (put(&send, json!({"id": "a b c d e f", "text": "x"})), 400), (put(&send, json!({"id": "send-1", "text": " "})), 400),
        (put(&send, json!({"id": "send-1", "text": "x", "how": "now"})), 400), (put(&format!("t3://threads/{THREAD}/explode"), json!({"id": "explode-1"})), 404), (put(&format!("t3://threads/{THREAD}/resume"), json!({"id": "resume-1"})), 409), (put(&format!("t3://threads/{THREAD}/back"), json!({"id": "back-12", "item": "none"})), 409),
        (put("t3://threads", json!({"id": "new-1234", "text": "x", "project": "none"})), 404), (put(&format!("t3://threads/{THREAD}/access"), json!({"id": "access-1", "access": "root"})), 400),
        (put("t3://files/none", json!({"id": "file-12", "to": THREAD})), 404), (put(&send, json!({"id": "send-1", "text": "x", "files": "all"})), 400),
        (put(&send, json!({"id": "send-1", "text": "x", "files": [{"name": "a", "size": 5, "place": "../a"}]})), 400), (put(&send, json!({"id": "send-1", "text": "x", "files": [{"name": "a", "size": 0, "place": "a"}]})), 400),
        (Ask { method: "POST".into(), ..put(&send, json!({"id": "send-1", "text": "x"})) }, 404),
    ] {
        assert_eq!(w.ask(&ask).0, status, "{ask:?}");
    }
    assert!(w.t3.messages.is_empty() && w.t3.done.is_empty());
    // While nobody is there, it says so.
    w.cut();
    let (status, why) = w.ask(&put(&send, json!({"id": "send-1", "text": "x"})));
    assert_eq!((status, why), (504, json!("laptop isn't connected: the cable is out")));
}

/// A server that sends nonsense can't break anything, or make an answer too large to handle.
#[test]
fn hostile_servers() {
    // Everything that a server says in a busy moment.
    let mut w = World::new();
    let mut frames: Vec<String> = vec![];
    w.t3.begin(THREAD, "running");
    w.t3.asks(THREAD, true);
    w.t3.asks(THREAD, false);
    w.t3.item(THREAD, json!({"type": "checkpoint", "files": [{"path": "a.ts", "additions": 1, "deletions": 2}]}));
    w.t3.item(THREAD, json!({"type": "todo_list", "steps": [{"text": "One", "status": "running"}]}));
    w.t3.item(THREAD, json!({"type": "subagent", "title": "Look", "prompt": "Look at it", "result": null}));
    w.bridge.ask(0, &get(&format!("t3://threads/{THREAD}")));
    for _ in 0..4 {
        w.bridge.say(0).iter().for_each(|f| w.t3.hear(f));
        let name = w.t3.says(THREAD, None, "Hello");
        w.t3.says(THREAD, Some(&name), " world");
        for f in w.t3.say() {
            w.bridge.heard(0, &f).unwrap();
            frames.push(f);
        }
    }
    let mut rng = Rng::new(5);
    let huge = "é".repeat(200_000);
    let mut taken = 0;
    for round in 0..4000 {
        let mut b = Bridge::new("w", &["laptop".into()]);
        b.up(0);
        let ticket = [b.ask(0, &get("t3://threads")), b.ask(0, &get(&format!("t3://threads/{THREAD}")))];
        for f in &frames {
            let mut v: Value = fos_json::from_str(f).unwrap();
            for _ in 0..rng.below(3) {
                spoil(&mut v, &mut rng, &huge);
            }
            let mut text = v.to_string();
            if rng.below(40) == 0 {
                text.truncate(text.floor_char_boundary(rng.below(text.len() as u64) as usize));
            }
            taken += u32::from(b.heard(0, &text).is_ok());
            b.say(0);
        }
        for t in ticket {
            if let Some((_, text)) = b.answer(20_000, t) {
                assert!(text.len() < 200_000, "round {round}: {} bytes", text.len());
            }
        }
    }
    assert!(taken > 10_000);
}

/// What programs in a terminal write reaches us too, and anyone can write a program.
#[test]
fn hostile_terminals() {
    let address = format!("t3://threads/{THREAD}/terminal/term-1");
    let snapshot = json!({"type": "snapshot", "snapshot": {"status": "running", "cols": 80, "rows": 10, "history": "$ ls\r\nCargo.toml\r\n$ ", "exitCode": null, "label": "bash"}});
    let events = [
        snapshot.clone(), json!({"type": "output", "data": "\u{1b}[2;5H\u{1b}[31mred\u{1b}[?1049h\u{1b}[6n日本\r\n"}),
        json!({"type": "activity", "hasRunningSubprocess": true, "label": "cargo", "cols": 60, "rows": 20}), json!({"type": "output", "data": "\u{1b}[?1049l\u{1b}[5;2r\u{1b}[3L\u{1b}["}),
        json!({"type": "error", "message": "no"}), json!({"type": "cleared"}), json!({"type": "exited", "exitCode": 3}), json!({"type": "restarted", "snapshot": snapshot["snapshot"]}),
    ];
    let mut rng = Rng::new(8);
    let huge = "é\u{1b}[9999;9999H\u{1b}[9999L\u{1b}[31mx\u{1b}[c\n".repeat(5_000);
    let mut shown = 0;
    for round in 0..1500 {
        let mut b = Bridge::new("w", &["laptop".into()]);
        b.up(0);
        let asked = [get(&address), get(&format!("{address}?words=1"))].map(|a| b.ask(0, &a));
        let said: Vec<Value> = b.say(0).iter().map(|f| fos_json::from_str(f).unwrap()).collect();
        let request = |tag: &str| said.iter().find(|f| f["tag"] == tag).unwrap()["id"].clone();
        let mut told = json!({"_tag": "Chunk", "requestId": request("subscribeTerminalMetadata"), "values": [{"type": "snapshot", "terminals": [{"threadId": THREAD, "terminalId": "term-1", "status": "running", "label": "bash", "hasRunningSubprocess": false}]}]});
        spoil(&mut told["values"], &mut rng, &huge);
        b.heard(0, &told.to_string()).unwrap();
        for _ in 0..12 {
            let mut v = json!([rng.pick(&events).clone()]);
            for _ in 0..rng.below(3) {
                spoil(&mut v, &mut rng, &huge);
            }
            b.heard(0, &json!({"_tag": "Chunk", "requestId": request("terminal.attach"), "values": v}).to_string()).unwrap();
            assert!(b.say(0).iter().map(String::len).sum::<usize>() < 2000, "a program can't make us say much");
        }
        for t in asked {
            let Some((status, text)) = b.answer(20_000, t) else { continue };
            assert!(text.len() < 60_000, "round {round}: {} bytes", text.len());
            shown += u32::from(status == 200);
        }
    }
    assert!(shown > 1000, "{shown}");
}

/// What an app keeps of a terminal.
#[derive(Default, Debug, PartialEq)]
struct Lines(String, std::collections::BTreeMap<u64, Value>, Value);

impl Lines {
    fn take(&mut self, v: &Value) {
        if v["all"] == true {
            self.1.clear();
        }
        assert!(v["all"] == true || v["from"] == *self.0);
        for l in v["lines"].as_array().unwrap() {
            self.1.insert(l["n"].as_u64().unwrap(), l.clone());
        }
        let within = v["first"].as_u64().unwrap()..v["end"].as_u64().unwrap();
        self.1.retain(|n, l| within.contains(n) && l["text"] != "");
        (self.0, self.2) = (v["cursor"].as_str().unwrap().into(), v["pen"].clone());
    }
}

/// What a machine hears stays in its history, so a program that never stops printing mustn't fill that.
#[test]
fn a_terminal_that_never_stops() {
    let mut w = World::new();
    let address = format!("t3://threads/{THREAD}/terminal/term-1");
    w.good(&put(&format!("{address}/open"), json!({"id": "open-1"})));
    let mut cursor = w.good(&get(&address))["cursor"].as_str().unwrap().to_string();
    let (began, mut heard, mut slowest) = (w.now, 0, 0);
    while w.now < began + 60_000 {
        let since = w.now;
        let ticket = w.bridge.ask(w.now, &Ask { watch: true, ..get(&format!("{address}?after={cursor}")) });
        loop {
            w.t3.prints(THREAD, "term-1", &format!("{} {}\r\n", w.now, "x".repeat(90)).repeat(200));
            w.settle();
            w.now += 250;
            let Some((status, text)) = w.bridge.answer(w.now, ticket) else { continue };
            assert_eq!(status, 200, "{text}");
            heard += text.len();
            cursor = fos_json::from_str::<Value>(&text).unwrap()["cursor"].as_str().unwrap().into();
            break;
        }
        slowest = slowest.max(w.now - since);
    }
    assert!(heard < (64 + 8 * 60 + 64) << 10, "{heard} bytes in a minute");
    assert!(heard > 300 << 10 && slowest < 6000, "it still shows what happens: {heard} bytes, {slowest} ms");
    // Someone who types a little hears back at once, also after that.
    w.now += 20_000;
    let ticket = w.bridge.ask(w.now, &Ask { watch: true, ..get(&format!("{address}?after={cursor}")) });
    w.t3.prints(THREAD, "term-1", "ok");
    w.settle();
    assert!(w.bridge.answer(w.now, ticket).is_some());
}

/// From an empty terminal to one that is closed again.
#[test]
fn a_terminal() {
    let mut w = World::new();
    let address = format!("t3://threads/{THREAD}/terminal/term-1");
    assert_eq!(w.ask(&get(&address)).0, 404, "looking doesn't open one");
    assert!(w.t3.terminals.is_empty());
    let write = |id: &str, seen: &Value, more: Value| {
        let mut body = json!({"id": id, "seen": seen});
        more.as_object().unwrap().iter().for_each(|(k, v)| body[k.as_str()] = v.clone());
        put(&format!("{address}/write"), body)
    };
    for _ in 0..2 {
        w.good(&put(&format!("{address}/open"), json!({"id": "open-1"})));
    }
    let first = w.good(&get(&address));
    assert_eq!((&first["lines"], &first["pen"], &first["about"]["state"]), (&json!([{"n": 0, "text": "$"}]), &json!([0, 2]), &json!("running")));
    assert_eq!(first["about"]["all"][0]["name"], "term-1");
    let mut kept = Lines::default();
    kept.take(&first);
    // Typed twice, run once.
    let ls = write("type-1", &first["cursor"], json!({"text": "ls", "key": "enter"}));
    for _ in 0..2 {
        w.good(&ls);
    }
    assert_eq!(w.t3.ran, ["ls"]);
    let news = w.good(&get(&format!("{address}?after={}", kept.0)));
    assert_eq!(news["lines"], json!([{"n": 0, "text": "$ ls"}, {"n": 1, "spans": [{"text": "ran ", "color": "good"}, {"text": "ls"}]}, {"n": 2, "text": "$"}]));
    kept.take(&news);
    // Nobody asked us anything until now.
    w.t3.prints(THREAD, "term-1", "\u{1b}[c");
    w.settle();
    assert_eq!(w.t3.replies, ["\u{1b}[?1;2c"]);
    // As words, once it's quiet.
    let began = w.now;
    let words = w.good(&get(&format!("{address}?words=1")));
    assert_eq!((&words["text"], &words["busy"]), (&json!("$ ls\nran ls\n$"), &json!(false)));
    assert!(w.now >= began + 800);
    // What makes no sense is refused, and does nothing.
    for (body, status) in [(json!({}), 400), (json!({"text": "\u{1b}\u{3}"}), 400), (json!({"key": "any"}), 400), (json!({"seen": "other.3", "text": "rm"}), 409), (json!({"seen": null, "text": "rm"}), 409)] {
        assert_eq!(w.ask(&write("type-2", &words["cursor"], body.clone())).0, status, "{body}");
    }
    assert_eq!(w.ask(&get(&format!("t3://threads/{THREAD}/terminal/a%2Fb"))).0, 400);
    // While the connection was gone, something else may have begun to run there.
    let ran = w.t3.ran.len();
    w.cut();
    w.connect();
    let early = w.bridge.ask(w.now, &write("type-3", &words["cursor"], json!({"text": "rm", "key": "enter"})));
    assert_eq!(w.bridge.answer(w.now, early).unwrap().0, 409, "nothing of it has arrived yet");
    w.settle();
    assert_eq!(w.ask(&write("type-4", &words["cursor"], json!({"text": "rm", "key": "enter"}))).0, 409);
    let anew = w.good(&get(&address));
    assert_eq!(w.t3.ran.len(), ran);
    w.good(&write("type-5", &anew["cursor"], json!({"text": "pwd", "key": "enter"})));
    // The program next to the machine starts again, and no longer knows what was typed.
    w.bridge = Bridge::new("two", &["laptop".into()]);
    w.connect();
    w.good(&get(&address));
    assert_eq!(w.ask(&ls).0, 409);
    assert_eq!(w.t3.ran, ["ls", "pwd"]);
    // Its shell ends, and it can begin again.
    w.t3.exits(THREAD, "term-1", 1);
    w.settle();
    let over = w.good(&get(&address));
    assert_eq!((&over["about"]["state"], &over["about"]["code"]), (&json!("exited"), &json!(1)));
    assert_eq!(w.ask(&write("type-3", &over["cursor"], json!({"text": "ls"}))).0, 409);
    w.good(&put(&format!("{address}/open"), json!({"id": "open-2"})));
    assert_eq!(w.good(&get(&address))["about"]["state"], "running");
    // Closed is closed, also for whoever watches.
    let cursor = w.good(&get(&address))["cursor"].as_str().unwrap().to_string();
    let watch = w.bridge.ask(w.now, &Ask { watch: true, ..get(&format!("{address}?after={cursor}")) });
    w.good(&put(&format!("{address}/close"), json!({"id": "close-1"})));
    assert_eq!(w.bridge.answer(w.now, watch).unwrap().0, 404);
    assert_eq!(w.ask(&get(&address)).0, 404);
}

/// Whatever breaks, what is typed in a terminal never runs twice, and when we say that it ran, it did.
#[test]
fn typed_once() {
    let address = format!("t3://threads/{THREAD}/terminal/term-1");
    let (mut unsure, mut fine, mut refused) = (0, 0, 0);
    for seed in 0..400 {
        let mut rng = Rng::new(seed);
        let mut w = World::new();
        w.good(&put(&format!("{address}/open"), json!({"id": "open-1"})));
        let mut kept = Lines::default();
        let mut waiting: Vec<(u64, Ask, String)> = vec![];
        let mut watch = None;
        for step in 0..80 {
            w.now += rng.below(1000);
            match rng.below(12) {
                0 if w.up => w.cut(),
                1 | 2 if !w.up => w.connect(),
                3..=5 if !kept.0.is_empty() => {
                    let line = format!("line {step}");
                    let ask = put(&format!("{address}/write"), json!({"id": format!("type-{step}"), "seen": kept.0, "text": line, "key": "enter"}));
                    waiting.push((w.bridge.ask(w.now, &ask), ask, line));
                }
                6 => {
                    w.bridge = Bridge::new(&format!("w{step}"), &["laptop".into()]);
                    (w.up, watch) = (false, None);
                }
                // The machine starts again, and asks the same once more.
                7 => waiting.iter_mut().for_each(|(t, ask, _)| {
                    w.bridge.forget(*t);
                    *t = w.bridge.ask(w.now, ask);
                }),
                8 => w.t3.prints(THREAD, "term-1", rng.pick(&["\u{1b}[H\u{1b}[2J", "a\r\nb\r\nc\r\nd\r\n", "\u{1b}[?1049h", "\u{1b}[?1049l", "\u{1b}[31mx"])),
                _ => {}
            }
            if rng.below(3) > 0 {
                w.step();
            }
            if step % 2 == 0 {
                // Whoever lost the connection to the bridge asks it again.
                waiting.iter_mut().for_each(|(t, ask, _)| {
                    if w.bridge.answer(w.now, *t).is_none() {
                        *t = w.bridge.ask(w.now, ask);
                    }
                });
            }
            waiting.retain(|(t, _, line)| {
                let Some((status, _)) = w.bridge.answer(w.now, *t) else { return true };
                let ran = w.t3.ran.iter().filter(|l| *l == line).count();
                match status {
                    200 => { fine += 1; assert_eq!(ran, 1, "seed {seed}: {line}") }
                    502 | 504 => { unsure += 1; assert!(ran < 2, "seed {seed}: {line}") }
                    409 | 503 => { refused += 1; assert!(ran < 2, "seed {seed}: {line}") }
                    _ => panic!("seed {seed}: {status}"),
                }
                false
            });
            let t = *watch.get_or_insert_with(|| w.bridge.ask(w.now, &Ask { watch: true, ..get(&format!("{address}?after={}", kept.0)) }));
            if let Some((status, text)) = w.bridge.answer(w.now, t) {
                watch = None;
                if status == 200 {
                    kept.take(&fos_json::from_str(&text).unwrap());
                }
            }
        }
        if !w.up {
            w.connect();
        }
        w.settle();
        if let (200, v) = w.ask(&get(&format!("{address}?after={}", kept.0))) {
            kept.take(&v);
        }
        let mut fresh = Lines::default();
        fresh.take(&w.good(&get(&address)));
        assert_eq!((kept.1, kept.2), (fresh.1, fresh.2), "seed {seed}");
        let mut ran = w.t3.ran.clone();
        ran.sort();
        ran.dedup();
        assert_eq!(ran.len(), w.t3.ran.len(), "seed {seed}: something ran twice");
    }
    assert!(unsure > 20 && fine > 500 && refused > 20, "{unsure} {fine} {refused}");
}

#[test]
fn adding_a_project() {
    let mut w = World::new();
    let inside = w.good(&get("t3://folders?path=~/s"));
    assert_eq!(inside, json!({"in": "/home/sam", "folders": [{"name": "shop", "path": "/home/sam/shop"}, {"name": "site", "path": "/home/sam/site"}], "more": false}));
    let many = w.good(&get("t3://folders?path=~/many/"));
    assert_eq!((many["folders"].as_array().unwrap().len(), &many["more"]), (200, &json!(true)));
    let add = put("t3://projects", json!({"id": "add-123", "folder": "/home/sam/site/", "create": true}));
    let id = w.good(&add)["project"].clone();
    assert_eq!(w.good(&add)["project"], id);
    assert_eq!(w.t3.projects, [(id.as_str().unwrap().to_string(), "site".to_string(), "/home/sam/site/".to_string())]);
    assert!(w.good(&get("t3://threads"))["about"]["projects"].as_array().unwrap().iter().any(|p| p["id"] == id));
    assert_eq!(w.ask(&put("t3://projects", json!({"id": "add-124", "folder": "/home/sam/site/"}))), (422, json!("There's a project in that folder already.")));
    assert_eq!(w.ask(&put("t3://projects", json!({"id": "add-125", "folder": " "}))).0, 400);
}

/// Words are found wherever they are in a conversation, also in what was never fetched.
#[test]
fn finding_words_in_a_thread() {
    let mut w = World::new();
    w.t3.begin(THREAD, "running");
    for n in 0..30 {
        w.t3.item(THREAD, json!({"type": "assistant_message", "text": format!("Step {n}. {}", if n % 10 == 3 { "The BASKET is empty here." } else { "Nothing." })}));
    }
    w.t3.item(THREAD, json!({"type": "command_execution", "input": "cat basket", "exitCode": 0}));
    w.t3.threads.get_mut(THREAD).unwrap().hidden = 20;
    let find = |words: &str| get(&format!("t3://threads/{THREAD}/find?q={words}"));
    w.good(&get(&format!("t3://threads/{THREAD}")));
    let found = w.good(&find("Basket"));
    assert_eq!((found["found"].as_array().unwrap().len(), &found["more"], &found["found"][0]["text"]), (1, &json!(true), &json!("Step 23. The BASKET is empty here.")));
    assert_eq!(found["found"][0]["by"], "assistant");
    // Only further back, so it looks there.
    let found = w.good(&find("step%203."));
    assert_eq!((found["found"].as_array().unwrap().len(), &found["more"]), (1, &json!(false)));
    let next = found["found"][0]["next"].as_str().unwrap();
    let there = w.good(&get(&format!("t3://threads/{THREAD}/before/{next}")));
    assert!(there["items"].as_array().unwrap().iter().any(|i| i["id"] == found["found"][0]["item"]));
    assert_eq!(w.good(&find("basket"))["found"].as_array().unwrap().len(), 3);
    assert_eq!(w.good(&find("nowhere")), json!({"found": [], "more": false}));
    assert_eq!(w.ask(&find("x")).0, 400);
    for _ in 0..45 {
        w.t3.item(THREAD, json!({"type": "assistant_message", "text": "One more basket."}));
    }
    w.settle();
    let found = w.good(&find("one%20more"));
    assert_eq!((found["found"].as_array().unwrap().len(), &found["more"]), (30, &json!(true)));
}

/// Neither can what it answers to a question, of any kind that there is.
#[test]
fn hostile_answers() {
    // A file only goes to where T3 Code takes files, whatever its server says, or it could be sent anywhere.
    for (id, path, fine) in [
        ("pending-1", "/api/attachments/upload/a_B-1.x", true), ("../a", "/api/attachments/upload/a.x", false), ("", "/api/attachments/upload/a.x", false), ("a", "", false),
        ("a", "@elsewhere.test/x", false), ("a", ".elsewhere.test/api/attachments/upload/a.x", false), ("a", "https://elsewhere.test/api/attachments/upload/a.x", false),
        ("a", "/api/attachments/upload/../../auth/x", false), ("a", "/api/attachments/upload/..", false), ("a", "/api/attachments/upload/", false),
        ("a", "/api/attachments/upload/a?x=1", false), ("a", "/api/attachments/upload/a\r\nx: y", false), ("a", "/api/attachments/upload/a b", false),
    ] {
        let mut w = World::new();
        w.good(&get("t3://threads"));
        let file = w.bridge.offer(w.now, "a.png", "image/png", 9).unwrap();
        w.bridge.ask(w.now, &put(&format!("t3://files/{file}"), json!({"id": "file-12", "to": THREAD})));
        let asked: Value = fos_json::from_str(&w.bridge.say(0)[0]).unwrap();
        w.bridge.heard(0, &json!({"_tag": "Exit", "requestId": asked["id"], "exit": {"_tag": "Success", "value": {"attachmentId": id, "relativeUrl": path}}}).to_string()).unwrap();
        assert_eq!(w.bridge.uploads(0).len(), fine as usize, "{id} {path:?}");
        assert_eq!(w.bridge.waits(&file), fine);
    }
    // So can the page say anything about a file.
    let mut b = Bridge::new("w", &["laptop".into()]);
    assert!(b.offer(0, "a", "b", 0).is_err() && b.offer(0, "a", "b", u64::MAX).is_err());
    for n in 0..100 {
        let odd = ["", "..", "/", "\u{0}\n", "a\"b", &"é".repeat(5000), &format!("{}.png", "x".repeat(5000))][n % 7].to_string();
        let before = b.offer(0, &odd, &odd, 1).is_ok();
        assert_eq!(before, n < 24, "only so many wait at once");
    }

    let mut rng = Rng::new(6);
    let huge = "é".repeat(200_000);
    let project = World::new().good(&get("t3://threads"))["about"]["projects"][0]["id"].as_str().unwrap().to_string();
    let mut good = std::collections::BTreeMap::new();
    for round in 0..3000 {
        let mut w = World::new();
        w.t3.begin(THREAD, "running");
        for n in 0..6 {
            w.t3.item(THREAD, json!({"type": "command_execution", "input": "ls", "output": format!("a file {n}"), "exitCode": 0}));
        }
        w.t3.end(THREAD, "completed");
        w.t3.threads.get_mut(THREAD).unwrap().hidden = 3;
        w.t3.messages.push((THREAD.into(), "the login".into()));
        // Spaces and letters of several bytes, also around what is looked for.
        w.t3.says(THREAD, None, &format!("{}\u{3000}{} basket", "日本".repeat(12), "語".repeat(1 + round as usize % 24)));
        let t = w.good(&get(&format!("t3://threads/{THREAD}")));
        let (first, last) = (t["items"][0]["id"].as_str().unwrap(), t["items"].as_array().unwrap().last().unwrap()["id"].as_str().unwrap());
        let file = w.bridge.offer(w.now, "a.png", "image/png", 9).unwrap();
        // Each way to read an answer, and a question that leads to it.
        let all = [
            ("Done", put(&format!("t3://threads/{THREAD}/send"), json!({"id": "send-1", "text": "x"}))),
            ("Item", get(&format!("t3://threads/{THREAD}/items/{last}?from=3"))),
            ("Changes", get(&format!("t3://threads/{THREAD}/changes"))),
            ("Changes", get(&format!("t3://threads/{THREAD}/changes?file=login.ts"))),
            ("Turn", get(&format!("t3://threads/{THREAD}/changes?item={last}"))),
            ("Found", get("t3://search?q=login")),
            ("Seek", get(&format!("t3://threads/{THREAD}/find?q=basket"))),
            ("Folders", get("t3://folders?path=~/")),
            ("Upload", put(&format!("t3://files/{file}"), json!({"id": "file-12", "to": THREAD}))),
            ("Branches", get(&format!("t3://branches?project={project}"))),
            ("History", get(&format!("t3://threads/{THREAD}/before/{first}"))),
        ];
        let mut asked: Vec<_> = all.iter().map(|(kind, ask)| (*kind, w.bridge.ask(w.now, ask))).collect();
        asked.push(("Picture", w.bridge.picture(w.now, &format!("t3://threads/{THREAD}/pictures/a"))));
        w.bridge.say(0).iter().for_each(|f| w.t3.hear(f));
        // The first round is friendly, so that it's known to reach all of them.
        let mut spoiled = |text: &str| {
            let mut v: Value = fos_json::from_str(text).unwrap();
            for _ in 0..if round == 0 { 0 } else { rng.below(4) } {
                // What it's an answer to stays, or nobody would read the rest.
                match v.get_mut("exit").and_then(|e| e.get_mut("value")) {
                    Some(value) => spoil(value, &mut rng, &huge),
                    None => spoil(&mut v, &mut rng, &huge),
                }
            }
            v.to_string()
        };
        for p in w.bridge.fetches(0) {
            let page = spoiled(&w.t3.history(&p.path));
            w.bridge.fetched(p.ticket, Ok(&page));
        }
        for f in w.t3.say() {
            let _ = w.bridge.heard(0, &spoiled(&f));
        }
        for (kind, ticket) in asked {
            let Some((status, text)) = w.bridge.answer(w.now, ticket) else { continue };
            assert!(text.len() < 200_000, "round {round}, {kind}: {} bytes", text.len());
            assert!(round > 0 || kind != "Seek" || text.contains("basket"), "{text}");
            if status == 200 {
                *good.entry(kind).or_insert(0) += 1;
            }
        }
        if round == 0 {
            // A new way to read an answer has to be attacked here too.
            let source = include_str!("../../t3/src/lib.rs").split("enum Reading {").nth(1).unwrap().split("\n}").next().unwrap();
            let kinds = source.lines().map(str::trim).filter(|l| l.starts_with(char::is_uppercase)).map(|l| l.split([' ', '(', ',']).next().unwrap());
            assert_eq!(good.keys().copied().collect::<Vec<_>>(), kinds.collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>());
        }
    }
    assert!(good.values().all(|n| *n > 1000), "{good:?}");
}

/// Change one thing somewhere in a value.
fn spoil(v: &mut Value, rng: &mut Rng, huge: &str) {
    match v {
        Value::Object(o) if !o.is_empty() && rng.below(8) > 0 => {
            let n = rng.below(o.len() as u64) as usize;
            spoil(o.values_mut().nth(n).unwrap(), rng, huge);
        }
        Value::Array(a) if !a.is_empty() && rng.below(8) > 0 => {
            let n = rng.below(a.len() as u64) as usize;
            spoil(&mut a[n], rng, huge);
        }
        v => *v = match rng.below(9) {
            0 => Value::Null,
            1 => json!(-1),
            2 => json!(u64::MAX),
            3 => json!(huge),
            4 => json!([]),
            5 => json!({"id": "x"}),
            6 => json!("9999-99-99T99:99:99.999Z"),
            7 => json!(["x", {"type": "user_message"}, 5]),
            _ => json!(""),
        },
    }
}

/// The system with Threads on it, whose questions go to the bridge as the host's do.
struct Desk {
    w: World,
    rt: Runtime<SimDisk>,
    /// What the kernel has too.
    carrier: Carrier,
    /// What the system's own agent does, one list of commands per step, and what it was told of them.
    steps: Vec<Value>,
    seen: Vec<Value>,
}

const NOW: u64 = 1_798_380_000_000;

fn runtime(seed: u64) -> Runtime<SimDisk> {
    let disk = Runtime::format(SimDisk::new(8192, seed), seed | 1).unwrap();
    let mut rt = Runtime::open(disk, NOW, EXTENSIONS).ok().unwrap().0;
    rt.network(NOW, Some("10.0.0.7".into())).unwrap();
    rt
}

impl Desk {
    fn new() -> Desk {
        Desk::with(1, false)
    }
    fn with(seed: u64, unpaired: bool) -> Desk {
        let mut d = Desk { w: World::new(), rt: runtime(seed), carrier: Carrier::new("http://host.test"), steps: vec![], seen: vec![] };
        d.w.now = NOW;
        d.w.unpaired = unpaired;
        d.tell(json!({"do": "app.install", "name": "Threads"}));
        d.tell(json!({"do": "view.open", "name": "Threads"}));
        d.pass(1000);
        d
    }
    fn tell(&mut self, c: Value) {
        let done = self.rt.submit(self.w.now, Actor::User, fos_json::from_value(c.clone()).unwrap()).unwrap();
        assert!(matches!(done, Outcome::Done(_)), "{c}: {done:?}");
    }
    fn pass(&mut self, ms: u64) {
        let end = self.w.now + ms;
        while self.w.now < end {
            self.w.settle();
            let now = self.w.now;
            for s in self.rt.pump(now).unwrap() {
                if let EffectKind::Model { .. } = &s.kind {
                    self.seen.push(s.request["results"].clone());
                    let commands = if self.steps.is_empty() { json!([]) } else { self.steps.remove(0) };
                    self.rt.effect_done(self.w.now, s.id, EffectResult::Ok(json!({"say": "ok", "commands": commands}).to_string())).unwrap();
                    continue;
                }
                assert!(self.carrier.start(&mut self.w, now, &s), "{:?}", s.kind);
            }
            let rt = &self.rt;
            self.carrier.keep(&mut self.w, now, |id| rt.state().awaited(id));
            self.w.settle();
            for (id, result) in self.carrier.finished(&mut self.w, now) {
                self.rt.effect_done(now, id, result).unwrap();
            }
            self.w.now += 50;
        }
        assert_eq!(self.rt.state().views["Threads"].error, None);
    }
    /// The machine loses its power, and with it what it hadn't written down.
    fn power_cut(&mut self) {
        let mut disk = std::mem::replace(&mut self.rt, runtime(9)).into_device();
        disk.power_cycle();
        self.rt = Runtime::open(disk, self.w.now, EXTENSIONS).ok().unwrap().0;
        self.rt.network(self.w.now, Some("10.0.0.7".into())).unwrap();
        self.carrier = Carrier::new("http://host.test");
        self.w.keep(self.w.now, |_| false);
    }
    /// The program next to the machine starts again, and knows nothing of before.
    fn host_restarts(&mut self, word: &str) {
        self.w.bridge = Bridge::new(word, &["laptop".into()]);
        self.w.connect();
        // The machine sees its connections break.
        for w in &mut self.w.waits {
            w.2 = None;
        }
    }
    fn tree(&self) -> Node {
        let v = &self.rt.state().views["Threads"];
        let live = Live(self.rt.state(), self.w.now);
        let tree = fos_app::Program::new(&v.code, v.born, &live).unwrap().view(&v.vars, &live).unwrap();
        tree.validate(&mut |_| Ok(())).unwrap();
        tree
    }
    fn shows(&self) -> String {
        fos_json::to_string(&self.tree())
    }
    /// The list beside a page, if it has one.
    fn side(&self) -> Option<Node> {
        let tree = self.tree();
        let Node::Frame(page) = &tree else { return None };
        page.children.first().filter(|_| tree.beside(9999)).cloned()
    }
    /// Press the first button that says this, with what is typed.
    fn press(&mut self, label: &str, form: Value) {
        self.push(label, form);
        self.pass(500);
    }
    /// The same, and T3 Code hasn't heard of it yet.
    fn push(&mut self, label: &str, form: Value) {
        let mut all = fos_app::buttons(&self.tree());
        // The page itself comes before the list beside it.
        let beside = self.side().map_or(0, |s| fos_app::buttons(&s).len());
        all.rotate_left(beside);
        let (name, action) = all.iter().find(|(l, _)| l.contains(label)).unwrap_or_else(|| panic!("no {label} in {all:?}"));
        let n = action["n"].clone();
        self.tell(json!({"do": "app.press", "name": "Threads", "button": name, "n": n, "form": form}));
    }
    fn chat(&self) -> Vec<&str> {
        self.rt.state().chat.iter().map(|c| c.text.as_str()).collect()
    }
    fn state(&self) -> &Value {
        &self.rt.state().views["Threads"].vars["state"]
    }
}

/// All that someone does in a day, from the screen to T3 Code and back.
#[test]
fn a_day_of_work() {
    let mut d = Desk::new();
    assert!(d.shows().contains("New thread"), "{}", d.shows());
    // A new thread, with what is usual.
    d.press("New thread", json!({}));
    d.press("Start", json!({"text": "Fix the login\nand test it"}));
    d.pass(1000);
    let id = d.state()["on"]["id"].as_str().expect("it opened").to_string();
    assert!(d.shows().contains("and test it") && d.w.t3.threads.contains_key(&id), "{}", d.shows());
    // Words arrive as they are said, and only the new ones are kept in the log.
    let item = d.w.t3.item(&id, json!({"type": "assistant_message", "text": "", "streaming": true}));
    for n in 0..20 {
        d.w.t3.says(&id, Some(&item), &format!("part {n} "));
        d.pass(300);
    }
    assert!(d.shows().contains("part 0 part 1") && d.shows().contains("part 19"), "{}", d.shows());
    // Work is one line, and more when someone asks.
    d.w.t3.item(&id, json!({"type": "command_execution", "input": "cargo test", "output": "all ```fine", "exitCode": 0}));
    d.w.t3.item(&id, json!({"type": "assistant_message", "text": "Done with **that**."}));
    d.pass(500);
    assert!(d.shows().contains("Ran 1 command") && !d.shows().contains("cargo test"));
    d.press("Ran 1 command", json!({"text": "half a "}));
    d.press("Ran cargo test", json!({"text": "half a thought"}));
    assert!(d.shows().contains("all '''fine") && d.shows().contains("half a thought"), "{}", d.shows());
    // It asks something.
    d.w.t3.asks(&id, true);
    d.pass(500);
    // One question at a time, and there is nothing else to write in. Nothing is sent that isn't all answered.
    assert!(!d.shows().contains("Which sizes?") && !d.shows().contains("\"name\":\"text\""), "{}", d.shows());
    d.press("Next", json!({"own": " "}));
    assert!(d.shows().contains("Choose or write an answer first."));
    d.press("Red", json!({}));
    d.press("Blue", json!({}));
    d.press("Next", json!({}));
    d.press("Small", json!({}));
    d.press("Huge", json!({"own": "Tiny"}));
    d.press("Back", json!({}));
    d.press("Next", json!({}));
    assert!(d.shows().contains("Tiny") && d.w.t3.answers.is_empty(), "{}", d.shows());
    d.press("Answer", json!({"own": "Tiny"}));
    assert_eq!(d.w.t3.answers[0]["answers"], json!({"Which color?": "Blue", "Which sizes?": ["Small", "Huge", "Tiny"]}));
    // And whether it may do something.
    d.w.t3.asks(&id, false);
    d.pass(500);
    assert!(d.shows().contains("It wants to run a command") && d.shows().contains("rm -rf build"), "{}", d.shows());
    d.press("Allow for this session", json!({}));
    assert_eq!(d.w.t3.answers[1]["decision"], "acceptForSession");
    // More work, and changes to look at.
    d.press("Send", json!({"text": "Also the logout"}));
    assert!(d.w.t3.messages.iter().any(|(_, m)| m == "Also the logout") && d.state()["drafts"] == json!({}), "{}", d.state());
    d.press("What changed", json!({}));
    assert!(d.shows().contains("login.ts") && d.shows().contains("+new"), "{}", d.shows());
    d.press("Back", json!({}));
    // Elsewhere, it's said when it's done. Here it isn't, because it shows.
    let before = d.chat().len();
    d.w.t3.end(&id, "completed");
    d.pass(500);
    assert_eq!(d.chat().len(), before);
    // Of what is over, only what was asked and the last that was said show, until someone wants the rest.
    let (says, asked) = (|d: &Desk, s: &str| d.shows().contains(s), "and test it");
    assert!(says(&d, "Worked for") && says(&d, asked) && says(&d, "Done with **that**.") && !says(&d, "part 0") && !says(&d, "Ran 1"), "{}", d.shows());
    d.press("Worked for", json!({}));
    assert!(says(&d, "part 0") && says(&d, "Ran 1 command") && says(&d, "You answered: Blue") && says(&d, "Allowed for this session to run a command: rm -rf build"), "{}", d.shows());
    d.press("Worked for", json!({}));
    d.press("Send", json!({"text": "One more thing"}));
    d.tell(json!({"do": "view.close"}));
    d.pass(60_000);
    d.w.t3.end(&id, "completed");
    d.pass(500);
    assert!(d.chat().last().unwrap().ends_with("is done."), "{:?}", d.chat());
    assert!(d.w.waits.iter().all(|w| w.1.url.starts_with("t3://threads?")), "nobody looks at the conversation: {:?}", d.w.waits);
}

/// Whatever breaks on the way, every message arrives, none arrives twice, and
/// the screen ends up showing what T3 Code has.
fn rough_day(seed: u64, count: &mut [u32; 5]) {
    let mut rng = Rng::new(seed);
    let mut d = Desk::with(seed, false);
    d.w.t3.add("b2f00000-0000-4000-8000-000000000002", "Another one");
    d.press("Fix the login page", json!({}));
    let mut sent = vec![];
    let mut spoken = None;
    for n in 0..40 {
        match rng.below(12) {
            0..=2 => {
                let words = format!("message {n} of the day");
                let button = if d.shows().contains("\"Queue\"") && rng.below(2) == 0 { "Queue" } else { "Send" };
                let all = fos_app::buttons(&d.tree());
                let (name, action) = all.iter().find(|(l, _)| l == button).unwrap_or_else(|| panic!("seed {seed}: no {button} in {all:?}"));
                let (name, press) = (name.clone(), action["n"].clone());
                d.tell(json!({"do": "app.press", "name": "Threads", "button": name, "n": press, "form": {"text": words}}));
                sent.push(words);
                // Right after, before anything else could happen.
                if rng.below(4) == 0 {
                    count[0] += 1;
                    d.power_cut();
                }
            }
            3 => {
                count[1] += 1;
                d.w.cut();
                // Long enough to give up on what was asked.
                if rng.below(3) == 0 {
                    let words = format!("message {n} into the void");
                    d.press("Send", json!({"text": words}));
                    sent.push(words);
                    d.pass(50_000);
                }
            }
            4 | 5 if !d.w.up => d.w.connect(),
            6 => {
                count[2] += 1;
                d.host_restarts(&format!("host{n}"));
            }
            7 => {
                count[0] += 1;
                d.power_cut();
            }
            8 | 9 => {
                let words = format!("said {n}. ");
                d.w.t3.item(THREAD, json!({"type": "assistant_message", "text": words}));
                spoken = Some(words);
            }
            10 => {
                d.w.t3.end(THREAD, "completed");
            }
            _ => {}
        }
        d.pass(rng.below(4000));
    }
    if !d.w.up {
        d.w.connect();
    }
    d.pass(70_000);
    // What didn't get there says so, and goes when someone tries again.
    for _ in 0..200 {
        if !d.shows().contains("Try again") {
            break;
        }
        count[3] += 1;
        d.press("Try again", json!({}));
    }
    d.pass(2000);
    for words in &sent {
        let arrived = d.w.t3.messages.iter().filter(|(_, m)| m == words).count();
        assert_eq!(arrived, 1, "seed {seed}: {words}");
        count[4] += 1;
    }
    assert_eq!(d.state()["sent"], json!({}), "seed {seed}: {}", d.state()["on"]);
    let shows = d.shows();
    for words in sent.iter().rev().take(1).chain(&spoken) {
        assert!(shows.contains(words.trim()), "seed {seed}: {words} doesn't show in {shows}");
    }
    assert_eq!(d.w.waits.len(), 2, "seed {seed}: it watches the list and the thread, and nothing else: {:?}", d.w.waits);
}

#[test]
fn rough_days() {
    let seeds: Vec<u64> = std::env::var("SEED").map_or((1..=40).collect(), |s| vec![s.parse().unwrap()]);
    let mut count = [0; 5];
    seeds.iter().for_each(|s| rough_day(*s, &mut count));
    println!("power cuts, cables, hosts, tried again, arrived: {count:?}");
    assert!(seeds.len() == 1 || count.iter().all(|n| *n > 0), "{count:?}");
}

/// Watching takes as long as it takes: it never times out, has no end of the day,
/// and nobody hears of what broke on the way.
#[test]
fn watching() {
    let mut rt = runtime(3);
    let code = "let state = {heard: [], tag: 'a'}; const watch = () => os({do: 'web.request', method: 'GET', url: `t3://threads?${state.tag}`, tag: 'w', watch: true});
        watch(); function event(e) { if (e.type === 'web') { state.heard.push(e.body || e.error); watch() } }
        const actions = {other: {about: 'watch something else', run() { state.tag = 'b'; watch() }}, plain: {about: 'x', run() { os({do: 'web.request', method: 'GET', url: 'https://a.test/', tag: 'p', watch: true}) }}};
        function view() { return [{type: 'text', text: state.tag}] }";
    let mut now = NOW;
    let submit = |rt: &mut Runtime<SimDisk>, now: u64, c: Value| rt.submit(now, Actor::User, fos_json::from_value(c).unwrap()).unwrap();
    submit(&mut rt, now, json!({"do": "view.save", "name": "W", "code": code}));
    let begun = |rt: &mut Runtime<SimDisk>, now: &mut u64, ms: u64| {
        let end = *now + ms;
        let mut all = vec![];
        while *now < end {
            *now += 50;
            all.extend(rt.pump(*now).unwrap().into_iter().map(|s| (s.id, format!("{:?}", s.kind).contains("threads?b"))));
        }
        all
    };
    let heard = |rt: &Runtime<SimDisk>| rt.state().views["W"].vars["state"]["heard"].clone();
    let first = begun(&mut rt, &mut now, 1000);
    assert_eq!(first.len(), 1);
    // That it began is nothing to draw the screen again for. That something is new is.
    let state = rt.state();
    assert!(state.showed < state.events, "{} of {}", state.showed, state.events);
    // Hours go by.
    assert_eq!(begun(&mut rt, &mut now, 3 * 3_600_000), []);
    // The connection breaks, again and again. It's tried again, ever slower, and the app hears nothing of it.
    for n in 0..12 {
        let result = if n % 2 == 0 { EffectResult::Unknown } else { EffectResult::Failed("the cable is out".into()) };
        rt.effect_done(now, first[0].0, result).unwrap();
        assert_eq!(begun(&mut rt, &mut now, 70_000), first, "try {n}");
    }
    assert_eq!(heard(&rt), json!([]));
    // The power fails, and it goes on afterwards.
    let mut disk = std::mem::replace(&mut rt, runtime(4)).into_device();
    disk.power_cycle();
    rt = Runtime::open(disk, now, EXTENSIONS).ok().unwrap().0;
    rt.network(now, Some("10.0.0.7".into())).unwrap();
    assert_eq!(begun(&mut rt, &mut now, 70_000), first);
    // It can go on for longer than an app may ask for anything else, but not faster than this.
    let mut id = first[0].0;
    let began = now;
    for n in 0..200 {
        rt.effect_done(now, id, EffectResult::Answer { status: 200, body: n.to_string(), truncated: false }).unwrap();
        let news = rt.state().showed;
        assert_eq!(news, rt.state().events);
        let next = begun(&mut rt, &mut now, 300);
        assert_eq!((next.len(), rt.state().showed), (1, news), "after {n}");
        id = next[0].0;
    }
    assert_eq!((heard(&rt).as_array().unwrap().len(), rt.state().views["W"].error.clone()), (200, None));
    rt.effect_done(now, id, EffectResult::Answer { status: 200, body: "soon".into(), truncated: false }).unwrap();
    assert_eq!(begun(&mut rt, &mut now, 200), [], "news comes at most every 250 ms, {began}");
    // Whoever watches something else gives up what it watched before.
    begun(&mut rt, &mut now, 300);
    submit(&mut rt, now, json!({"do": "app.run", "name": "W", "action": "other"}));
    assert_eq!(rt.state().effects.len(), 1);
    assert!(matches!(begun(&mut rt, &mut now, 1000)[..], [(_, true)]));
    // Only threads can be watched. A website would hold on to us for as long as it likes.
    let said = format!("{:?}", submit(&mut rt, now, json!({"do": "app.run", "name": "W", "action": "plain"})));
    assert!(rt.state().effects.len() == 1, "{said}");
    // Neither can something that changes them, or without a name to tell it by.
    for ask in [json!({"method": "PUT", "tag": "w"}), json!({"method": "GET"})] {
        let mut c = json!({"do": "web.request", "url": "t3://threads", "watch": true});
        ask.as_object().unwrap().iter().for_each(|(k, v)| c[k.as_str()] = v.clone());
        assert!(matches!(submit(&mut rt, now, c), Outcome::Rejected(_)), "{ask}");
    }
    // None of this leaves less room for what the agent should know.
    assert!(!rt.state().recent.iter().any(|r| format!("{r:?}").contains("effect")), "{:?}", rt.state().recent);
}

/// Apps that watch more than there is room for all hear their news, and only that room is ever used.
#[test]
fn many_watch_at_once() {
    let mut rt = runtime(6);
    let code = "let state = {heard: {}}; const watch = n => os({do: 'web.request', method: 'GET', url: `t3://threads?${n}`, tag: `${n}`, watch: true});
        function event(e) { if (e.type === 'web') { state.heard[e.tag] = e.body || e.error; watch(e.tag) } }
        const actions = {more: {about: 'watch', run(w) { for (let n = w.from; n < w.from + 20; n++) watch(n) }}};
        function view() { return [] }";
    let submit = |rt: &mut Runtime<SimDisk>, now: u64, c: Value| {
        let done = rt.submit(now, Actor::User, fos_json::from_value(c).unwrap()).unwrap();
        assert!(matches!(done, Outcome::Done(_)), "{done:?}");
    };
    submit(&mut rt, NOW, json!({"do": "view.save", "name": "W", "code": code}));
    let mut now = NOW;
    let mut open: Vec<(u64, String)> = vec![];
    let mut begun = 0;
    // Half of them have news, once each. The other half never does.
    let mut told = std::collections::BTreeSet::new();
    let mut run = |rt: &mut Runtime<SimDisk>, now: &mut u64, ms: u64| {
        let end = *now + ms;
        while *now < end {
            *now += 50;
            for s in rt.pump(*now).unwrap() {
                let EffectKind::Web(w) = s.kind else { panic!("only the web") };
                begun += 1;
                open.push((s.id, w.tag.unwrap()));
            }
            open.retain(|(id, _)| rt.state().awaited(*id));
            assert!(open.len() <= 32, "{}", open.len());
            for (id, tag) in open.clone() {
                if tag.parse::<u32>().unwrap() % 2 == 1 && told.insert(tag.clone()) {
                    open.retain(|(o, _)| *o != id);
                    rt.effect_done(*now, id, EffectResult::Answer { status: 200, body: format!("news of {tag}"), truncated: false }).unwrap();
                }
            }
        }
        std::mem::take(&mut begun)
    };
    submit(&mut rt, now, json!({"do": "app.run", "name": "W", "action": "more", "with": {"from": 0}}));
    run(&mut rt, &mut now, 2000);
    assert_eq!(run(&mut rt, &mut now, 600_000), 0, "with room for all, nobody makes way");
    for from in [20, 40, 60, 80] {
        submit(&mut rt, now, json!({"do": "app.run", "name": "W", "action": "more", "with": {"from": from}}));
    }
    run(&mut rt, &mut now, 60_000);
    let heard = rt.state().views["W"].vars["state"]["heard"].as_object().unwrap().len();
    assert_eq!((heard, rt.state().effects.len(), rt.state().views["W"].error.clone()), (50, 100, None));
    // Those that make way don't do so all the time.
    let often = run(&mut rt, &mut now, 100_000);
    assert!((100..=400).contains(&often), "{often}");
}

/// Nothing is ever new for any of them, so only taking turns gets each a place. Making way isn't a failure,
/// and doesn't happen when other requests would take the place.
#[test]
fn everyone_gets_a_turn_to_watch() {
    let mut rt = runtime(7);
    let code = "const ask = (n, watch) => os({do: 'web.request', method: 'GET', url: watch ? `t3://threads?${n}` : `https://a.test/${n}`, tag: `${n}`, watch});
        const actions = {ask: {about: 'ask', run(w) { for (let n = w.from; n < w.from + 20; n++) ask(n, w.watch) }}};
        function view() { return [] }";
    let submit = |rt: &mut Runtime<SimDisk>, now: u64, c: Value| {
        let done = rt.submit(now, Actor::User, fos_json::from_value(c).unwrap()).unwrap();
        assert!(matches!(done, Outcome::Done(_)), "{done:?}");
    };
    submit(&mut rt, NOW, json!({"do": "view.save", "name": "W", "code": code}));
    let ask = |rt: &mut Runtime<SimDisk>, now: u64, from: u64, watch: bool| submit(rt, now, json!({"do": "app.run", "name": "W", "action": "ask", "with": {"from": from, "watch": watch}}));
    let watching = |rt: &Runtime<SimDisk>| rt.state().effects.values().filter(|e| e.kind.watches() && matches!(e.state, fos_harness::EffectState::Running { .. })).count();
    for from in [0, 20, 40, 60, 80] {
        ask(&mut rt, NOW, from, true);
    }
    let mut now = NOW;
    let mut last = std::collections::BTreeMap::new();
    let mut longest = 0;
    while now < NOW + 300_000 {
        now += 50;
        for s in rt.pump(now).unwrap() {
            let before = last.insert(s.id, now).unwrap_or(NOW);
            longest = longest.max(now - before);
        }
    }
    assert_eq!(last.len(), 100, "each had a turn");
    assert!(last.values().all(|at| now - at < 60_000) && longest < 60_000, "and again soon: {longest}");
    // The connection of one breaks. It's tried again as soon as after a first failure.
    let (id, _) = last.iter().max_by_key(|(_, at)| **at).unwrap();
    rt.effect_done(now, *id, EffectResult::Failed("the cable is out".into())).unwrap();
    let fos_harness::EffectState::Waiting { not_before } = rt.state().effects[id].state else { panic!("it waits") };
    assert!(not_before - now <= 8000, "{}", not_before - now);
    // More ordinary requests than there are places, and none is answered.
    let before = watching(&rt);
    for from in [100, 120, 140, 160, 180] {
        ask(&mut rt, now, from, false);
    }
    for _ in 0..1200 {
        now += 50;
        rt.pump(now).unwrap();
        assert!(watching(&rt) >= before.min(31), "{} watch, and {before} did", watching(&rt));
    }
}

/// A copy of the machine hears of events from elsewhere, and any time may be in them.
#[test]
fn watching_at_the_end_of_time() {
    let mut s = fos_harness::State::default();
    let at = u64::MAX - 5;
    for body in [
        json!({"event": "effect_requested", "id": 1, "effect": {"kind": "web", "method": "GET", "url": "t3://threads", "tag": "w", "watch": true}}),
        json!({"event": "effect_started", "id": 1}),
        json!({"event": "effect_retry", "id": 1, "not_before": u64::MAX, "reason": ""}),
    ] {
        let mut ev = json!({"at": at, "by": {"view": {"name": "W"}}});
        body.as_object().unwrap().iter().for_each(|(k, v)| ev[k.as_str()] = v.clone());
        s.apply(&fos_json::from_value(ev).unwrap());
    }
    assert!(!s.awaited(1) && s.effects[&1].attempts == 1);
}

/// After a power cut, what T3 Code does only once is sent again. What a website may do twice isn't.
#[test]
fn only_threads_are_told_again() {
    let mut rt = runtime(5);
    for url in ["t3://threads/a/send", "https://a.test/order"] {
        let put = json!({"do": "web.request", "method": "PUT", "url": url, "body": "{}"});
        rt.submit(NOW, Actor::User, fos_json::from_value(put).unwrap()).unwrap();
    }
    let ids: Vec<u64> = rt.pump(NOW).unwrap().iter().map(|s| s.id).collect();
    assert_eq!(ids.len(), 2);
    let mut disk = rt.into_device();
    disk.power_cycle();
    let mut rt = Runtime::open(disk, NOW, EXTENSIONS).ok().unwrap().0;
    rt.network(NOW, Some("10.0.0.7".into())).unwrap();
    assert_eq!(rt.pump(NOW + 1000).unwrap().iter().map(|s| s.id).collect::<Vec<_>>(), ids[..1]);
}

/// News can take hours to come, so a turn of the agent doesn't wait for it, also when an app is told to watch again.
#[test]
fn no_turn_waits_for_news() {
    let mut d = Desk::with(1, true);
    let code = "const watch = () => os({do: 'web.request', method: 'GET', url: 't3://threads', tag: 'w', watch: true}); watch(); const actions = {again: {about: 'watch', run() { watch() }}}; function view() { return [] }";
    d.tell(json!({"do": "view.save", "name": "W", "code": code}));
    d.pass(1000);
    for _ in 0..2 {
        d.steps = vec![json!([{"do": "app.run", "name": "W", "action": "again"}])];
        d.tell(json!({"do": "prompt", "text": "go"}));
        d.pass(3000);
        assert!(d.steps.is_empty() && d.rt.state().turns.is_empty());
        assert_eq!(d.w.waits.len(), 2, "each app watches once: {:?}", d.w.waits);
    }
}

/// It says how to pair, and goes on by itself once someone did.
#[test]
fn before_and_after_pairing() {
    let mut d = Desk::with(1, true);
    assert!(d.shows().contains("Connect a computer") && !d.shows().contains("New thread"), "{}", d.shows());
    // It's a key, and only the box knows a code from other words. So this page doesn't ask for one.
    assert!(d.shows().contains("in the box") && !d.shows().contains("code."), "{}", d.shows());
    // Without a browser, it says how to do it by hand.
    d.press("Connect a computer", json!({}));
    assert!(d.shows().contains("t3 pair") && d.shows().contains("nobody has this screen open"), "{}", d.shows());
    d.w.asked = Some(0);
    d.press("Connect a computer", json!({}));
    assert!(d.w.asked == Some(1) && !d.shows().contains("t3 pair"), "{}", d.shows());
    d.pass(60_000);
    assert_eq!(d.w.waits.len(), 1, "one question waits, and nothing is asked again and again");
    d.w.unpaired = false;
    d.pass(1000);
    assert!(d.shows().contains("Fix the login page") && !d.shows().contains("Connect a computer"), "{}", d.shows());
    // One more computer, or one less.
    d.press("Computers", json!({}));
    assert_eq!(d.w.asked, Some(2));
    d.w.unpaired = true;
    d.pass(2000);
    assert!(d.shows().contains("Connect a computer") && !d.shows().contains("Fix the login page"), "{}", d.shows());
}

/// A new thread in a copy of its own starts from the branch that shows as chosen.
#[test]
fn a_thread_in_a_copy_of_its_own() {
    let mut d = Desk::new();
    let strategy = |d: &Desk| d.w.t3.done.last().unwrap()["workspaceStrategy"].clone();
    d.press("New thread", json!({}));
    d.press("Project's folder", json!({"text": "One"}));
    d.press("In a copy of its own", json!({"text": "One"}));
    d.press("Start", json!({"text": "One"}));
    assert_eq!(strategy(&d), json!({"type": "worktree", "baseRef": "main"}));
    // That is usual from now on, and another branch can be chosen.
    d.press("All threads", json!({}));
    d.press("New thread", json!({}));
    d.press("Own copy of main", json!({"text": "Two"}));
    d.press("next", json!({"text": "Two"}));
    d.press("Start", json!({"text": "Two"}));
    assert_eq!(strategy(&d), json!({"type": "worktree", "baseRef": "next"}));
}

/// On a new computer someone may write what to do before there is a project. Pressing Start always says something,
/// and what they chose stays when the project comes.
#[test]
fn the_first_project() {
    let mut d = Desk::new();
    d.w.t3.empty = true;
    d.w.connect();
    d.pass(2000);
    d.press("New thread", json!({}));
    assert!(d.shows().contains("T3 Code has no projects yet."), "{}", d.shows());
    d.press("Full access", json!({"text": "Make a shop"}));
    d.press("Ask first", json!({"text": "Make a shop"}));
    d.press("Plan first", json!({"text": "Make a shop"}));
    d.press("Project's folder", json!({"text": "Make a shop"}));
    d.press("In a copy of its own", json!({"text": "Make a shop"}));
    let asked = d.w.t3.messages.len();
    d.press("Start", json!({"text": "Make a shop"}));
    assert!(d.shows().contains("It needs a project to work in.") && d.w.t3.messages.len() == asked, "{}", d.shows());
    // Someone adds one in T3 Code itself.
    d.w.good(&put("t3://projects", json!({"id": "add-900", "folder": "/home/sam/site", "create": false})));
    d.pass(1000);
    assert!(d.shows().contains("In site") && d.shows().contains("Make a shop") && !d.shows().contains("It needs"), "{}", d.shows());
    d.press("Start", json!({"text": "Make a shop"}));
    d.pass(500);
    assert_eq!(d.w.t3.messages.last().unwrap().1, "Make a shop");
    let sent = d.w.t3.done.last().unwrap();
    assert_eq!((&sent["runtimeMode"], &sent["interactionMode"], &sent["workspaceStrategy"]), (&json!("approval-required"), &json!("plan"), &json!({"type": "worktree", "baseRef": "main"})));
}

/// What someone chose for a thread stays when they add or choose another project. The rest is what is usual there.
#[test]
fn choices_go_along_to_another_project() {
    let mut d = Desk::new();
    let sent = |d: &Desk| { let s = d.w.t3.done.last().unwrap(); (s["runtimeMode"].as_str().unwrap().to_string(), s["interactionMode"].as_str().unwrap().to_string()) };
    let words = json!({"text": "Tidy up"});
    d.press("New thread", json!({}));
    for b in ["Full access", "Ask first", "Plan first", "shop", "Add a project"] {
        d.press(b, words.clone());
    }
    d.press("Add it", json!({"folder": "/home/sam/site"}));
    d.pass(1500);
    d.press("Start", words.clone());
    assert_eq!(sent(&d), ("approval-required".into(), "plan".into()));
    // Usual is one thing in shop, and another in site.
    for b in ["All threads", "New thread", "site", "shop", "Ask first", "Full access", "Start"] {
        d.press(b, words.clone());
    }
    assert_eq!(sent(&d), ("full-access".into(), "default".into()));
    for b in ["All threads", "New thread", "shop", "site", "Start"] {
        d.press(b, words.clone());
    }
    assert_eq!(sent(&d), ("approval-required".into(), "default".into()), "nobody chose more for site");
    // An app from before this was kept has no such choices yet.
    d.press("All threads", json!({}));
    d.press("New thread", json!({}));
    d.tell(json!({"do": "app.set", "name": "Threads", "values": {"fresh": {"access": "", "plan": false, "where": "folder", "branch": "", "model": null}}}));
    for b in ["Plan first", "site", "shop", "Start"] {
        d.press(b, words.clone());
    }
    assert_eq!(sent(&d), ("full-access".into(), "plan".into()));
}

/// The project that was chosen isn't always in the list, as when it was only just added. Nobody else's gets the work.
#[test]
fn a_chosen_project_stays() {
    let mut d = Desk::new();
    d.press("New thread", json!({}));
    d.tell(json!({"do": "app.set", "name": "Threads", "values": {"state.project": "not-listed"}}));
    d.w.t3.add("d4f00000-0000-4000-8000-000000000001", "Something else");
    d.w.connect();
    d.pass(2000);
    assert_eq!(d.state()["project"], "not-listed");
    d.press("Start", json!({"text": "Make a shop"}));
    // The computer says what is wrong with it.
    assert!(d.shows().contains("there's no such project"), "{}", d.shows());
}

/// Without knowing which agents there are, nothing can start. That is said, and asking again helps.
#[test]
fn starting_before_the_agents_are_known() {
    let mut d = Desk::new();
    // The program next to the machine has just started, and doesn't reach the computer yet.
    d.host_restarts("two");
    d.w.cut();
    d.press("New thread", json!({}));
    d.press("Start", json!({"text": "Make a shop"}));
    assert!(d.shows().contains("Ask again"), "{}", d.shows());
    d.w.connect();
    d.pass(1000);
    d.press("Ask again", json!({"text": "Make a shop"}));
    assert!(!d.shows().contains("Ask again"), "{}", d.shows());
    d.press("Start", json!({"text": "Make a shop"}));
    d.pass(500);
    assert_eq!(d.w.t3.messages.last().unwrap().1, "Make a shop");
}

/// The system's own agent reads threads, works with them and answers what they ask.
#[test]
fn what_the_agent_can_do() {
    let mut d = Desk::new();
    let run = |d: &mut Desk, action: &str, with: Value| {
        d.seen.clear();
        d.steps = vec![json!([{"do": "app.run", "name": "Threads", "action": action, "with": with}])];
        d.tell(json!({"do": "prompt", "text": "go"}));
        d.pass(3000);
        d.seen.last().unwrap().to_string()
    };
    assert!(run(&mut d, "threads", json!({"words": "login"})).contains(THREAD));
    let said = run(&mut d, "send", json!({"id": THREAD, "text": "Please fix it"}));
    assert!(said.contains("done") && d.w.t3.messages == [(THREAD.to_string(), "Please fix it".to_string())], "{said}");
    d.w.t3.item(THREAD, json!({"type": "assistant_message", "text": "It was the cookie."}));
    d.w.t3.asks(THREAD, false);
    d.pass(500);
    assert!(run(&mut d, "threads", json!({"state": "asks"})).contains(THREAD));
    let read = run(&mut d, "read", json!({"id": THREAD}));
    assert!(read.contains("It was the cookie."), "{read}");
    // Nothing is left out without a word, and the rest can be read.
    for n in 0..20 {
        d.w.t3.item(THREAD, json!({"type": "assistant_message", "text": format!("Part {n}. {}", "long ".repeat(8000))}));
    }
    d.pass(1000);
    let long = run(&mut d, "read", json!({"id": THREAD}));
    let after = |what: &str| long.split(what).nth(1).unwrap_or_else(|| panic!("{long}")).trim_start_matches(['\\', '"', ':', ' ']).chars().take_while(|c| !"\\\"".contains(*c)).collect::<String>();
    assert!(long.contains("is only its start"), "{long}");
    let rest = run(&mut d, "read", json!({"id": THREAD, "item": after("item\\"), "from": 15_000}));
    assert!(rest.contains("long long"), "{rest}");
    let before = run(&mut d, "read", json!({"id": THREAD, "before": after("with before")}));
    assert!(before.contains("conversation") && before.contains("Part"), "{before}");
    // It takes the item from what it read.
    let at = read.find("item").unwrap_or_else(|| panic!("{read}"));
    let item: String = read[at + 4..].trim_start_matches(['\\', '"', ':', ' ']).chars().take_while(|c| !"\\\"".contains(*c)).collect();
    run(&mut d, "answer", json!({"id": THREAD, "item": item, "decision": "accept"}));
    assert_eq!(d.w.t3.answers.len(), 1, "{read}");
    let said = run(&mut d, "start", json!({"project": "shop", "text": "Write the docs", "where": "worktree"}));
    assert!(said.contains("thread") && d.w.t3.messages.last().unwrap().1 == "Write the docs", "{said}");
    assert_eq!(d.w.t3.done.last().unwrap()["workspaceStrategy"]["baseRef"], "HEAD");
    assert!(run(&mut d, "send", json!({"id": "nope", "text": "x"})).contains("no such thread"));
    assert!(run(&mut d, "start", json!({"project": "nope", "text": "x"})).contains("no such project"));
    run(&mut d, "change", json!({"id": THREAD, "do": "settle"}));
    assert!(d.w.t3.threads[THREAD].settled);
    // Nobody pressed a thing, so nothing of it is on the way or left over.
    assert_eq!(d.state()["sent"], json!({}));
}

/// What waits for its turn can be seen, and can go first or not at all.
#[test]
fn messages_that_wait() {
    let mut d = Desk::new();
    d.w.t3.begin(THREAD, "running");
    d.press("Fix the login page", json!({}));
    d.press("Queue", json!({"text": "And the first"}));
    d.press("Queue", json!({"text": "And the second"}));
    d.pass(500);
    assert_eq!(d.shows().matches("Waits for its turn").count(), 2, "{}", d.shows());
    assert!(!d.shows().contains("Sending") && d.state()["sent"] == json!({}), "{}", d.state());
    d.press("Don't send", json!({}));
    assert!(!d.shows().contains("And the first") && d.shows().contains("And the second"), "{}", d.shows());
    d.w.t3.end(THREAD, "completed");
    d.pass(500);
    assert!(d.shows().contains("And the second") && !d.shows().contains("Waits for its turn"), "{}", d.shows());
}

/// Stop means quiet: what waits doesn't begin by itself. Then all of it can go on.
#[test]
fn after_a_stop() {
    let mut d = Desk::new();
    d.press("Fix the login page", json!({}));
    d.press("Send", json!({"text": "Begin"}));
    d.press("Queue", json!({"text": "And then this"}));
    d.pass(500);
    d.press("Change it", json!({"text": "half a thought"}));
    // Whoever leaves meanwhile changes nothing.
    d.press("All threads", json!({"text": "And then thi"}));
    d.press("Fix the login page", json!({}));
    d.pass(500);
    assert!(d.shows().contains("\"value\":\"half a thought\"") && !d.shows().contains("Changing a message"), "{}", d.shows());
    d.press("Change it", json!({"text": "half a thought"}));
    assert!(d.shows().contains("Changing a message that waits") && d.shows().contains("\"value\":\"And then this\""), "{}", d.shows());
    d.press("Send", json!({"text": "And then that"}));
    d.pass(500);
    assert!(d.shows().contains("And then that") && !d.shows().contains("And then this"), "{}", d.shows());
    assert!(d.shows().contains("\"value\":\"half a thought\""), "what was being written is there again: {}", d.shows());
    d.press("Stop", json!({}));
    d.pass(500);
    let runs = |d: &Desk| d.w.t3.threads[THREAD].runs.iter().map(|r| r["status"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(runs(&d), ["interrupted", "queued"]);
    assert!(d.shows().contains("You stopped it after") && d.shows().contains("or let it go on"), "{}", d.shows());
    d.press("Go on", json!({"text": ""}));
    d.pass(1000);
    assert_eq!(runs(&d), ["interrupted", "queued", "running"]);
    d.w.t3.end(THREAD, "completed");
    d.pass(500);
    assert_eq!(runs(&d), ["interrupted", "running", "completed"], "what waited came after it");
    let shows = d.shows();
    assert!(shows.find("Continue where you left off.").unwrap() < shows.find("And then that").unwrap(), "and is shown there: {shows}");
}

/// A conversation can go back to before a message, go on in two ways from an answer, and be deleted.
#[test]
fn other_ways_on() {
    let mut d = Desk::new();
    d.w.t3.threads.get_mut(THREAD).unwrap().copy = true;
    d.press("Fix the login page", json!({}));
    for (say, answer) in [("Red please", "It's red"), ("Now blue", "It's blue")] {
        d.press("Send", json!({"text": say}));
        d.pass(200);
        d.w.t3.item(THREAD, json!({"type": "assistant_message", "text": answer, "streaming": false}));
        assert!(!d.shows().contains("Edit from here"), "not while it works");
        d.w.t3.end(THREAD, "completed");
        d.pass(500);
    }
    assert_eq!(d.shows().matches("Edit from here").count(), 2);
    d.press("Reply to this answer", json!({"text": "Because"}));
    assert!(d.shows().contains("> It's red\\n\\nBecause"), "{}", d.shows());
    // The first one there is the first message.
    d.press("Edit from here", json!({"text": ""}));
    assert!(d.shows().contains("Go back to before this message?"));
    d.press("Also take back all changes to files", json!({"text": ""}));
    d.pass(500);
    let back = d.w.t3.done.last().unwrap().clone();
    assert_eq!((&back["checkpointId"], &back["restoreFiles"]), (&json!("checkpoint:root:0"), &json!(true)));
    assert!(d.shows().contains("\"value\":\"Red please\"") && !d.shows().contains("It's red") && !d.shows().contains("It's blue"), "{}", d.shows());

    d.press("Send", json!({"text": "Green please"}));
    d.pass(200);
    d.w.t3.item(THREAD, json!({"type": "assistant_message", "text": "It's green", "streaming": false}));
    d.w.t3.end(THREAD, "completed");
    d.pass(500);
    // A fork counts its turns from 1 again, and so does a fork of that one.
    for (n, (say, answer)) in [("Darker please", "It's dark"), ("Lighter please", "It's light")].into_iter().enumerate() {
        let known: Vec<String> = d.w.t3.threads.keys().cloned().collect();
        d.press("Fork from this answer", json!({}));
        d.pass(1000);
        assert!(d.shows().contains(&"Fix the login page fork fork"[..23 + 5 * n]) && d.shows().contains("It's green"), "{}", d.shows());
        let fork = d.w.t3.threads.keys().find(|k| !known.contains(k)).unwrap().clone();
        d.press("Send", json!({"text": say}));
        d.pass(200);
        d.w.t3.item(&fork, json!({"type": "assistant_message", "text": answer, "streaming": false}));
        d.w.t3.end(&fork, "completed");
        d.pass(500);
    }
    let shows = d.shows();
    let places: Vec<_> = ["Green please", "It's green", "Forked from another thread", "Darker please", "It's dark", "Lighter please", "It's light"].iter().map(|s| shows.find(s)).collect();
    assert!(places.iter().all(Option::is_some) && places.is_sorted(), "{places:?} {shows}");
    d.press("More", json!({}));
    d.press("Delete", json!({}));
    d.press("Delete it", json!({}));
    d.pass(500);
    assert_eq!(d.w.t3.threads.len(), 2);
    assert!(!d.shows().contains("fork fork") && d.shows().contains("Fix the login page fork"), "{}", d.shows());
}

/// A question on the side goes to a chat of its own, that knows the conversation. It's listed
/// with its thread and nowhere else, unless it needs the person, and leads back there.
#[test]
fn a_question_on_the_side() {
    let mut d = Desk::new();
    d.press("Fix the login page", json!({}));
    d.w.t3.begin(THREAD, "running");
    d.pass(500);
    let (sent, many) = (d.w.t3.messages.len(), d.w.t3.threads.len());
    // Without a question, it asks for one, and nothing is made yet.
    d.press("Send", json!({"text": "/side"}));
    assert!(d.shows().contains("Ask something on the side") && d.w.t3.threads.len() == many, "{}", d.shows());
    d.press("Cancel", json!({}));
    // This one is a message like any other.
    d.press("Send", json!({"text": "/sidebar is broken"}));
    assert_eq!(d.w.t3.messages.last().unwrap(), &(THREAD.to_string(), "/sidebar is broken".to_string()));
    d.press("Send", json!({"text": "/btw /btw what is\na token?"}));
    d.pass(1000);
    let fork = d.w.t3.done.iter().find(|c| c["type"] == "thread.fork").unwrap().clone();
    assert_eq!((&fork["sideChat"], &fork["sourcePoint"]), (&json!(true), &json!({"type": "latest_stable"})));
    let side = fork["targetThreadId"].as_str().unwrap().to_string();
    assert_eq!(d.w.t3.messages[sent + 1..], [(side.clone(), "what is\na token?".to_string())]);
    assert_eq!(d.w.t3.done.last().unwrap()["titleSeed"], "what is");
    assert_eq!(d.state()["on"]["id"], side.as_str());
    assert!(d.shows().contains("Side chat of") && d.state()["drafts"] == json!({}), "{}", d.shows());

    // From its thread one gets there and back, and the list has only the thread.
    d.press("Back to its thread", json!({}));
    assert_eq!(d.state()["on"]["id"], THREAD);
    d.w.t3.item(&side, json!({"type": "assistant_message", "text": "A sign that you signed in.", "streaming": false}));
    d.w.t3.end(&side, "completed");
    d.pass(500);
    assert!(d.shows().contains("1 side chat, 1 new"), "{}", d.shows());
    d.press("1 side chat", json!({}));
    assert!(d.shows().contains(&format!("open {side}")), "{}", d.shows());
    d.press("All threads", json!({}));
    assert!(!d.shows().contains(&side), "{}", d.shows());
    // Unless it needs the person.
    d.w.t3.begin(&side, "running");
    d.w.t3.asks(&side, false);
    d.pass(500);
    assert!(d.shows().contains("For you") && d.shows().contains("A side chat needs your approval"), "{}", d.shows());

    // One can't have others, and whoever tries gets their words back.
    d.tell(json!({"do": "app.run", "name": "Threads", "action": "show", "with": {"id": side}}));
    d.pass(500);
    d.press("Allow", json!({}));
    let file = |d: &mut Desk, name: &str| {
        d.w.bridge.offer(d.w.now, name, "image/png", 5000).unwrap();
        d.pass(500);
    };
    file(&mut d, "red.png");
    d.press("Send", json!({"text": "/side and why?"}));
    assert!(d.shows().contains("A side chat cannot start another side chat."), "{}", d.shows());
    // What is being written meanwhile stays, too.
    d.press("Leave it", json!({"text": "something else"}));
    assert!(d.shows().contains("\"value\":\"and why?\"") && d.state()["drafts"][&*side] == "something else", "{}", d.shows());
    // Its file is with it, and with nothing else.
    assert!(d.shows().contains("With red.png") && !d.shows().contains("Take off red.png"), "{}", d.shows());
    d.press("Ask", json!({"aside": "and why?", "text": ""}));
    d.press("Leave it", json!({}));
    assert!(d.shows().contains("With red.png"), "{}", d.shows());
    // Another question doesn't take its place.
    d.press("Send", json!({"text": "/side or not?"}));
    d.press("Leave it", json!({}));
    assert!(d.shows().contains("\"value\":\"and why?\\nor not?\"") && d.shows().contains("With red.png"), "{}", d.shows());
    d.press("Cancel", json!({"text": ""}));
    d.tell(json!({"do": "app.run", "name": "Threads", "action": "show", "with": {"id": THREAD}}));
    d.pass(500);

    // The page goes with the press, so that no half-typed message ends up in the other chat.
    // A file of that message stays too.
    file(&mut d, "blue.png");
    let messages = d.w.t3.messages.len();
    d.press("More", json!({}));
    d.press("Side chat", json!({"text": "the next thing"}));
    d.push("Ask", json!({"aside": "how so?", "text": "the next thing"}));
    assert!(d.shows().contains("Starting a side chat") && d.shows().contains("how so?") && !d.shows().contains("\"type\":\"input\""), "{}", d.shows());
    // Whoever doesn't wait stays where they went.
    d.push("Back to its thread", json!({}));
    d.pass(1000);
    assert_eq!((&d.state()["on"]["id"], &d.state()["drafts"][THREAD]), (&json!(THREAD), &json!("the next thing")));
    assert_eq!(d.w.t3.messages[messages..].iter().map(|m| m.1.as_str()).collect::<Vec<_>>(), ["how so?"]);
    assert_eq!(d.w.t3.done.last().unwrap()["attachments"], json!([]));
    assert!(d.shows().contains("Take off blue.png"), "{}", d.shows());
    d.press("More", json!({}));
    d.press("Delete", json!({}));
    assert!(d.shows().contains("Any side chats of it go too."), "{}", d.shows());
    d.press("Cancel", json!({}));
    d.tell(json!({"do": "app.run", "name": "Threads", "action": "show", "with": {"id": side}}));
    d.pass(500);

    // The system's agent can ask on the side too, and it stays where the person is.
    let ask = json!({"do": "app.run", "name": "Threads", "action": "change", "with": {"id": THREAD, "do": "side", "text": "is it safe?"}});
    d.tell(ask);
    d.pass(1000);
    assert_eq!(d.w.t3.messages.last().unwrap().1, "is it safe?");
    assert_eq!(d.state()["on"]["id"], side.as_str());

    // After it's deleted, its thread is there again.
    d.press("More", json!({}));
    assert!(!d.shows().contains("\"Settle\""), "{}", d.shows());
    d.press("Delete", json!({}));
    d.press("Delete it", json!({}));
    d.pass(500);
    assert!(!d.w.t3.threads.contains_key(&side) && d.state()["on"]["id"] == THREAD, "{}", d.shows());
    // The others go from there.
    for (left, title) in [(2, "is it safe?"), (1, "how so?")] {
        d.press(&format!("{left} side chat"), json!({}));
        d.press(&format!("Delete {title}"), json!({}));
        d.press("Delete it", json!({}));
        d.pass(500);
    }
    assert!(d.w.t3.threads.len() == many && !d.shows().contains(" side chat"), "{}", d.shows());
}

/// Whoever refuses can say what to do instead, in the same breath.
#[test]
fn a_refusal_with_advice() {
    let mut d = Desk::new();
    d.w.t3.begin(THREAD, "running");
    d.press("Fix the login page", json!({}));
    d.w.t3.asks(THREAD, false);
    d.pass(500);
    d.press("Refuse, and say this", json!({"instead": "Move it to old/"}));
    d.pass(500);
    let said = d.w.t3.answers.last().unwrap();
    assert_eq!((&said["decision"], &said["feedback"]), (&json!("decline"), &json!("Move it to old/")));
    assert!(d.shows().contains("Not allowed to"), "{}", d.shows());
}

/// The files that T3 Code compares are those of everyone in that folder, and an agent also
/// writes in others. What it's said to have changed is only what it did change, here.
#[test]
fn only_its_own_changes() {
    let mut d = Desk::new();
    let edit = |file: &str| json!({"type": "file_change", "operation": "edit", "fileName": file, "additions": 3, "deletions": 1});
    d.w.t3.begin(THREAD, "running");
    d.w.t3.item(THREAD, json!({"type": "user_message", "createdBy": "user", "text": "Why?"}));
    d.w.t3.item(THREAD, edit("/home/sam/.notes/plan.md"));
    d.w.t3.item(THREAD, edit("/home/sam/shop-old/x.ts"));
    d.w.t3.item(THREAD, edit("/home/sam/shop/../../../../home/sam/.notes/plan.md"));
    // The server only says how many, and that counts the work of others.
    d.w.t3.item(THREAD, json!({"type": "checkpoint", "files": [], "filesTotal": {"count": 2, "additions": 90, "deletions": 7}}));
    d.press("Fix the login page", json!({}));
    assert!(!d.shows().contains("Changed ") && !d.shows().contains("The folder changed meanwhile"), "{}", d.shows());
    // Nor did a command that nobody let run, or that someone stopped.
    d.w.t3.item(THREAD, json!({"type": "command_execution", "input": "rm -rf build", "status": "failed"}));
    d.w.t3.item(THREAD, json!({"type": "command_execution", "input": "sleep 200", "status": "interrupted"}));
    d.pass(500);
    let shows = d.shows();
    assert!(!shows.contains("meanwhile") && shows.contains("Not run: rm -rf build") && shows.contains("Stopped: sleep 200") && !shows.contains("command\""), "{shows}");
    // One that ran could have changed any of them.
    d.w.t3.item(THREAD, json!({"type": "command_execution", "input": "make"}));
    d.pass(500);
    assert!(!d.shows().contains("Changed ") && d.shows().contains("The folder changed meanwhile"), "{}", d.shows());
    d.w.t3.item(THREAD, edit("/home/sam/shop/a/b.ts"));
    d.w.t3.item(THREAD, edit("a/b.ts"));
    d.pass(500);
    let shows = d.shows();
    assert!(shows.contains("Changed 1 file") && shows.contains("\"b.ts\"") && shows.contains("+6") && !shows.contains("+90"), "{shows}");
    d.w.t3.item(THREAD, edit("c.ts"));
    d.pass(500);
    assert!(d.shows().contains("Changed 2 files") && d.shows().contains("+90"), "{}", d.shows());
    // Of a new file nobody says how long it is, so neither do we.
    d.w.t3.item(THREAD, json!({"type": "file_change", "operation": "create", "fileName": "d.ts"}));
    d.pass(500);
    assert!(d.shows().contains("Changed 3 files") && !d.shows().contains("\"+"), "{}", d.shows());
}

/// The model is chosen right above what someone writes, and that stays.
#[test]
fn another_model() {
    let mut d = Desk::new();
    d.press("Fix the login page", json!({}));
    d.press("Claude Test, High", json!({"text": "half a thought"}));
    d.press("Claude Small", json!({"text": "half a thought"}));
    assert!(d.shows().contains("half a thought") && d.shows().contains("The next message goes to this one."), "{}", d.shows());
    let done = d.w.t3.done.last().unwrap().to_string();
    assert!(done.contains("model") && d.shows().contains("Claude Small"), "{done}");
}

/// The page changes all the time, and a press still counts for the button that it began on.
#[test]
fn everything_to_press_has_a_name() {
    fn all(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(o) => {
                if o.get("action").is_some_and(|a| a["do"] == "app.call") {
                    out.push(o["action"]["key"].as_str().unwrap_or_else(|| panic!("no name: {v}")).into());
                }
                o.values().for_each(|v| all(v, out));
            }
            Value::Array(a) => a.iter().for_each(|v| all(v, out)),
            _ => {}
        }
    }
    let mut d = Desk::new();
    let look = |d: &Desk| {
        let mut names = vec![];
        all(&fos_json::from_str(&d.shows()).unwrap(), &mut names);
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count, "two have the same name: {names:?}");
        assert!(count > 1, "{names:?}");
    };
    look(&d);
    for step in ["New thread", "Claude Test, High", "Cancel", "Fix the login page", "More", "Delete", "What changed", "Back", "Terminal", "More", "Back to the thread", "All threads", "New thread", "shop", "Add a project"] {
        d.press(step, json!({"text": ""}));
        d.pass(200);
        look(&d);
    }
}

/// What a search finds says where it is and who said it.
#[test]
fn search() {
    let mut d = Desk::new();
    d.press("Fix the login page", json!({}));
    d.press("Send", json!({"text": "The Basket is empty, and a basket shouldn't be"}));
    d.press("All threads", json!({}));
    d.press("Search", json!({"words": "Basket"}));
    d.pass(500);
    let shows = d.shows();
    assert!(shows.contains("You: ") && shows.contains("\"shop\"") && shows.contains("{\"text\":\"Basket\",\"bold\":true") && shows.contains(" is empty, and a "), "{shows}");
    d.press("Fix the login page", json!({}));
    assert!(d.shows().contains("The Basket is empty") && d.shows().contains("\"mark\":\"basket\""), "{}", d.shows());
    // Back goes to what was found, also from one whose title has the word.
    d.press("All threads", json!({}));
    d.pass(500);
    assert!(d.shows().contains("\"Found\"") && d.shows().contains("You: "), "{}", d.shows());
    d.press("Back", json!({}));
    d.press("Search", json!({"words": "login"}));
    d.pass(500);
    d.press("Fix the login page", json!({}));
    d.press("All threads", json!({}));
    d.pass(500);
    assert!(d.shows().contains("\"Found\""), "{}", d.shows());
}

/// A terminal in the app: it opens one, shows it in colour, and sends what is typed once.
#[test]
fn a_terminal_on_the_screen() {
    let mut d = Desk::new();
    d.press("Fix the login page", json!({}));
    d.press("Terminal", json!({}));
    d.pass(1500);
    assert!(d.shows().contains("\"$ █\"") || d.shows().contains("█"), "{}", d.shows());
    assert_eq!(d.w.t3.terminals.len(), 1);
    d.press("Enter", json!({"line": "cargo test"}));
    d.pass(1000);
    assert_eq!(d.w.t3.ran, ["cargo test"]);
    let shows = d.shows();
    assert!(shows.contains("$ cargo test") && shows.contains("{\"text\":\"ran \",\"color\":\"good\"") && shows.contains("bash"), "{shows}");
    // A key sends what was typed so far too, without running it.
    d.press("Tab", json!({"line": "ls sr"}));
    d.pass(500);
    assert_eq!(d.w.t3.ran.len(), 1);
    assert!(d.shows().contains("$ ls sr"), "{}", d.shows());
    // Two at once arrive in their order.
    d.press("Enter", json!({"line": ""}));
    for line in ["one", "two", "three"] {
        d.press("Enter", json!({"line": line}));
    }
    d.pass(3000);
    assert_eq!(d.w.t3.ran[2..], ["one", "two", "three"]);
    // What didn't surely arrive comes back to be looked at, and isn't typed again.
    d.w.cut();
    d.press("Enter", json!({"line": "rm -r build"}));
    d.pass(3000);
    assert!(d.shows().contains("\"value\":\"rm -r build\"") && !d.shows().contains("Try again"), "{}", d.shows());
    d.w.connect();
    d.pass(8000);
    assert!(!d.w.t3.ran.contains(&"rm -r build".to_string()));
    // Another one beside it, and back to the first.
    d.press("Another terminal", json!({}));
    d.pass(1500);
    assert_eq!(d.w.t3.terminals.len(), 2);
    d.press("bash", json!({}));
    d.pass(1500);
    assert!(d.shows().contains("$ cargo test"), "{}", d.shows());
    d.w.t3.exits(THREAD, "term-1", 2);
    d.pass(1000);
    assert!(d.shows().contains("It ended with code 2."), "{}", d.shows());
    d.press("Start again", json!({}));
    d.pass(1500);
    d.press("More", json!({}));
    d.press("Close this terminal", json!({}));
    d.pass(1500);
    assert!(d.shows().contains("This terminal is closed.") && d.w.t3.terminals.len() == 1, "{}", d.shows());
    d.press("Back to the thread", json!({}));
    assert!(d.shows().contains("What should it do next?"));
}

/// Power cuts and broken connections right after a command was typed: it never runs twice.
#[test]
fn rough_days_in_a_terminal() {
    let (mut cuts, mut ran, mut back) = (0, 0, 0);
    for seed in 1..=30 {
        let mut rng = Rng::new(seed);
        let mut d = Desk::with(seed, false);
        d.press("Fix the login page", json!({}));
        d.press("Terminal", json!({}));
        d.pass(1500);
        for n in 0..12 {
            if fos_app::buttons(&d.tree()).iter().any(|(l, _)| l == "Enter") {
                let all = fos_app::buttons(&d.tree());
                let (name, action) = all.iter().find(|(l, _)| l == "Enter").unwrap();
                d.tell(json!({"do": "app.press", "name": "Threads", "button": name, "n": action["n"], "form": {"line": format!("line {n}")}}));
            }
            match rng.below(5) {
                0 => { cuts += 1; d.power_cut() }
                1 => { cuts += 1; d.pass(rng.below(200)); d.power_cut() }
                2 => { cuts += 1; d.host_restarts(&format!("host{n}")) }
                3 => { d.w.cut(); d.pass(rng.below(3000)); d.w.connect() }
                _ => {}
            }
            d.pass(500 + rng.below(6000));
            back += u32::from(d.state()["shell"]["error"] != "");
        }
        d.pass(10_000);
        let mut once = d.w.t3.ran.clone();
        ran += once.len();
        // Two that came back are one text, with the line between them.
        once.sort();
        once.dedup();
        assert_eq!(once.len(), d.w.t3.ran.len(), "seed {seed}: {:?}", d.w.t3.ran);
        assert!(d.shows().contains("█"), "seed {seed}: {}", d.shows());
    }
    println!("{cuts} {ran} {back}");
    assert!(cuts > 50 && ran > 150 && back > 5, "{cuts} {ran} {back}");
}

/// The system's own agent runs something in a terminal, also in one that isn't open yet.
#[test]
fn the_agent_in_a_terminal() {
    let mut d = Desk::new();
    for (with, shows) in [(json!({"id": THREAD, "text": "git status", "key": "enter"}), "ran git status"), (json!({"id": THREAD}), "ran git status"), (json!({"id": THREAD, "text": "x", "key": "any"}), "`key` is enter")] {
        d.steps = vec![json!([{"do": "app.run", "name": "Threads", "action": "terminal", "with": with}])];
        d.seen.clear();
        d.tell(json!({"do": "prompt", "text": "go"}));
        d.pass(6000);
        assert!(d.steps.is_empty() && format!("{:?}", d.seen).contains(shows), "{with}: {:?}", d.seen);
    }
    assert_eq!(d.w.t3.ran, ["git status"]);
    // What it prints comes whole, and what the terminal itself has dropped is said.
    d.w.t3.prints(THREAD, "term-1", &(0..400).map(|n| format!("line {n} {}\r\n", "x".repeat(60))).collect::<String>());
    d.steps = vec![json!([{"do": "app.run", "name": "Threads", "action": "terminal", "with": {"id": THREAD}}])];
    d.seen.clear();
    d.tell(json!({"do": "prompt", "text": "go"}));
    d.pass(6000);
    let read = format!("{:?}", d.seen);
    assert!(read.contains("line 120 ") && read.contains("line 399 ") && read.contains("lines before these are gone"), "{read}");
    // Also when it comes back later, and the start of it was cut on the way.
    d.w.t3.prints(THREAD, "term-1", &format!("a warning\r\n{}done\r\n", "\rstep of the build".repeat(8000)));
    d.w.bridge.tidy(d.w.now + 200_000);
    d.steps = vec![json!([{"do": "app.run", "name": "Threads", "action": "terminal", "with": {"id": THREAD}}])];
    d.seen.clear();
    d.tell(json!({"do": "prompt", "text": "go"}));
    d.pass(6000);
    let read = format!("{:?}", d.seen);
    assert!(read.contains("done") && !read.contains("a warning") && read.contains("at least 0 lines before these are gone, and maybe more"), "{read}");
    d.steps = vec![json!([{"do": "app.run", "name": "Threads", "action": "add_project", "with": {"folder": "/home/sam/notes"}}])];
    d.tell(json!({"do": "prompt", "text": "go"}));
    d.pass(3000);
    assert_eq!(d.w.t3.projects[0].1, "notes");
}

#[test]
fn adding_a_project_on_the_screen() {
    let mut d = Desk::new();
    d.press("New thread", json!({}));
    d.press("shop", json!({}));
    d.press("Add a project", json!({}));
    d.pass(500);
    d.press("site", json!({}));
    d.pass(500);
    assert!(d.shows().contains("\"value\":\"/home/sam/site/\"") && d.shows().contains("No folders in it."), "{}", d.shows());
    d.press("Add it", json!({"folder": "/home/sam/site"}));
    d.pass(1500);
    assert!(d.shows().contains("What should be done in site?"), "{}", d.shows());
    // The same again is refused, and says why.
    d.press("site", json!({}));
    d.press("Add a project", json!({}));
    d.press("Add it", json!({"folder": "/home/sam/site"}));
    d.pass(500);
    assert!(d.shows().contains("There's a project in that folder already."), "{}", d.shows());
    assert_eq!(d.w.t3.projects.len(), 1);
}

#[test]
fn finding_on_the_screen() {
    let mut d = Desk::new();
    d.w.t3.begin(THREAD, "running");
    for n in 0..30 {
        d.w.t3.item(THREAD, json!({"type": "assistant_message", "text": format!("Step {n}. {}", if n % 20 == 3 { "The Basket is empty." } else { "Nothing." })}));
    }
    d.w.t3.threads.get_mut(THREAD).unwrap().hidden = 10;
    d.press("Fix the login page", json!({}));
    d.press("More", json!({}));
    d.press("Find", json!({"words": "Basket"}));
    d.pass(500);
    assert!(d.shows().contains("{\"text\":\"Basket\",\"bold\":true") && d.shows().contains("Step 23"), "{}", d.shows());
    d.press("Step 23", json!({}));
    assert!(d.shows().contains("\"mark\":\"basket\"") && d.shows().contains("What should it do next?") | d.shows().contains("Say something"), "{}", d.shows());
    // One that was never fetched, on a page of what came before.
    d.press("More", json!({}));
    d.press("Find", json!({"words": "step 3."}));
    d.pass(500);
    d.press("Step 3", json!({}));
    d.pass(500);
    let shows = d.shows();
    assert!(shows.contains("Before that") && shows.contains("\"mark\":\"step 3.\"") && shows.contains("Step 5"), "{shows}");
    d.press("Back to now", json!({}));
    assert!(d.shows().contains("Step 29"), "{}", d.shows());
}

/// Threads in every state that there is.
fn all_kinds() -> Desk {
    let mut d = Desk::new();
    let t = &mut d.w.t3;
    for (n, title, status) in [(2, "Totals in the cart", "running"), (3, "Move to the new API", "running"), (4, "Rename the exports", "completed"), (5, "Update the packages", "failed"), (6, "Old idea", "idle"), (7, "Dark mode", "running")] {
        let id = format!("b{n}f00000-0000-4000-8000-000000000001");
        t.add(&id, title);
        if status != "idle" {
            t.begin(&id, "running");
            t.item(&id, json!({"type": "user_message", "createdBy": "user", "text": title, "attachments": []}));
            t.item(&id, json!({"type": "command_execution", "input": "cargo test", "output": "fine", "exitCode": 0}));
            t.item(&id, json!({"type": "assistant_message", "text": "It works, and here is **why**."}));
        }
        if status == "completed" || status == "failed" {
            t.end(&id, status);
        }
    }
    t.asks("b3f00000-0000-4000-8000-000000000001", false);
    d.pass(500);
    d.press("Settle Old idea", json!({}));
    d
}

/// What goes on is said in words, once at a place. Nothing turns, and no mark is at each of them.
#[test]
fn what_works_is_quiet() {
    let mut d = all_kinds();
    let blue = |d: &Desk| {
        let mut out = vec![];
        d.tree().walk(&mut |n| match n {
            Node::Text(t) if t.color == "blue" => out.push(t.text.clone()),
            Node::Icon(i) => assert!(!i.spin && i.name != "refresh-cw" && i.color != "blue", "{i:?}"),
            _ => {}
        });
        out
    };
    assert_eq!(blue(&d), ["Working"], "two of them, and one heading");
    let dark = "b7f00000-0000-4000-8000-000000000001";
    d.w.t3.item(dark, json!({"type": "command_execution", "input": "sleep 100", "status": "running"}));
    d.press("Dark mode", json!({}));
    d.pass(130_000);
    assert!(d.shows().contains("sleep 100"), "{}", d.shows());
    let all = blue(&d);
    assert!(all.len() == 2 && all[0].starts_with("Working (") && all[1].starts_with("Working, "), "{all:?}");
    // One that is listed elsewhere says it itself.
    d.tell(json!({"do": "app.set", "name": "Threads", "values": {"state.threads.b7f00000-0000-4000-8000-000000000001.snoozed": NOW + 1_000_000_000}}));
    d.press("Settled and snoozed", json!({}));
    assert!(blue(&d).iter().any(|t| t.starts_with("Working, ") && t.ends_with("shop")), "{:?}", blue(&d));
}

/// A list says how many threads it leaves out, and the one beside a thread leads to the one with more.
#[test]
fn the_list_says_what_it_leaves_out() {
    let mut d = all_kinds();
    let more = |d: &mut Desk, all: usize, settled: bool| {
        for n in 0..all {
            let id = format!("{}{n:03}0000-0000-4000-8000-000000000001", if settled { "c" } else { "d" });
            d.w.t3.add(&id, &format!("Another {n}"));
            d.w.t3.threads.get_mut(&id).unwrap().settled = settled;
            d.w.t3.show(&id);
        }
        d.pass(500);
    };
    more(&mut d, 45, true);
    d.press("Dark mode", json!({}));
    d.press("Settled and snoozed (46)", json!({}));
    d.press("16 more", json!({}));
    assert!(d.side().is_none(), "the page with all threads");
    assert!(d.shows().contains("And 16 older.") && !d.shows().contains("more open."), "{}", d.shows());

    // With many open ones, no settled one is in the list at all, and each kind still has its own number.
    more(&mut d, 95, false);
    assert!(d.shows().contains("And 21 more open.") && d.shows().contains("And 46 older."), "{}", d.shows());
    d.seen.clear();
    d.steps = vec![json!([{"do": "app.run", "name": "Threads", "action": "threads", "with": {}}])];
    d.tell(json!({"do": "prompt", "text": "go"}));
    d.pass(3000);
    let told = d.seen.last().unwrap().to_string().replace('\\', "");
    assert!(told.contains("\"older\":{\"open\":21,\"settled\":46}"), "{told}");

    // Side chats take nobody's place. The newest come along, and any that needs the person.
    let sides = |d: &Desk| d.state()["threads"].as_object().unwrap().values().filter(|t| t["side"] == THREAD).count();
    for n in 0..25 {
        let id = format!("e{n:03}0000-0000-4000-8000-000000000001");
        d.w.t3.add(&id, &format!("Aside {n}"));
        d.w.t3.threads.get_mut(&id).unwrap().side = Some(THREAD.into());
        d.w.t3.begin(&id, "running");
        if n == 0 { d.w.t3.asks(&id, false) } else { d.w.t3.end(&id, "completed") }
        d.pass(100);
    }
    d.pass(500);
    assert_eq!((sides(&d), &d.state()["older"]), (20, &json!({"open": 21, "settled": 46})));
    assert!(d.state()["threads"]["e0000000-0000-4000-8000-000000000001"].is_object(), "the oldest one needs the person");

    // An app that was open before it was updated knows no such number, and learns it with the next news.
    d.tell(json!({"do": "app.set", "name": "Threads", "values": {"state.older": null}}));
    d.w.t3.add("d0000000-0000-4000-8000-000000000001", "Another name");
    d.pass(500);
    assert_eq!(d.state()["older"], json!({"open": 21, "settled": 46}));
}

/// A file goes with the message that was being written when it was added, and what is in it never comes here.
#[test]
fn files_go_with_a_message() {
    let mut d = Desk::new();
    let add = |d: &mut Desk, name: &str, mime: &str| {
        let file = d.w.bridge.offer(d.w.now, name, mime, 5000).unwrap();
        d.pass(500);
        file
    };
    // On the list, it isn't for anything.
    let lost = add(&mut d, "lost.png", "image/png");
    assert_eq!(d.w.bridge.taken(&lost), Some(false));
    assert!(d.w.t3.places.is_empty());

    d.press("Fix the login page", json!({}));
    let file = add(&mut d, "C:\\shots\\Screen\n shot.PNG", "image/png");
    assert_eq!(d.w.bridge.taken(&file), Some(true));
    assert!(d.shows().contains("Screen shot.PNG"), "{}", d.shows());
    add(&mut d, "notes.txt", "text/plain");
    d.press("Take off notes.txt", json!({}));
    // Without words too.
    d.press("Send", json!({"text": ""}));
    let sent = d.w.t3.done.last().unwrap();
    assert_eq!((&sent["text"], &sent["attachments"]), (&json!(""), &json!([{"type": "image", "id": "pending-0", "name": "Screen shot.PNG", "mimeType": "image/png", "sizeBytes": 5000}])));
    assert!(d.shows().contains("\"type\":\"picture\"") && d.shows().contains("Screen shot.PNG") && !d.shows().contains("Take off"), "{}", d.shows());

    // What doesn't get there says so, and isn't left out of a message without a word.
    d.w.loses = true;
    add(&mut d, "plan.pdf", "application/pdf");
    assert!(d.shows().contains("plan.pdf: the connection was lost on the way."), "{}", d.shows());
    let before = d.w.t3.messages.len();
    d.press("Send", json!({"text": "Read this"}));
    assert_eq!(d.w.t3.messages.len(), before);
    assert!(d.shows().contains("Wait until every file is there"));
    d.press("Take off plan.pdf", json!({}));
    d.press("Send", json!({"text": "Read this"}));
    assert_eq!(d.w.t3.messages.len(), before + 1);

    // One for a new thread goes to the computer that it will be on.
    d.w.loses = false;
    d.press("New thread", json!({}));
    add(&mut d, "logo.svg", "image/svg+xml");
    d.press("Start", json!({"text": "Use this logo"}));
    let begun = &d.w.t3.done.last().unwrap()["initialMessage"];
    assert_eq!((&begun["attachments"][0]["type"], &begun["attachments"][0]["name"]), (&json!("file"), &json!("logo.svg")), "{begun}");
    assert!(d.state()["files"].as_object().unwrap().is_empty());
    assert!(!fos_json::to_string(d.state()).contains("upload/"), "the address lets anyone in");
}

/// T3 Code made a place for a file, and then its computer is gone: that it can't go there is said, and it isn't kept.
#[test]
fn a_file_without_a_way() {
    let mut w = World::new();
    w.good(&get("t3://threads"));
    let file = w.bridge.offer(w.now, "a.png", "image/png", 9).unwrap();
    w.bridge.ask(w.now, &put(&format!("t3://files/{file}"), json!({"id": "file-12", "to": THREAD})));
    w.bridge.say(0).iter().for_each(|f| w.t3.hear(f));
    w.t3.say().iter().for_each(|f| w.bridge.heard(0, f).unwrap());
    w.cut();
    w.bridge.tidy(w.now + 30_000);
    assert!(w.bridge.waits(&file), "it may come back");
    w.bridge.tidy(w.now + 60_000);
    assert!(!w.bridge.waits(&file) && w.bridge.uploads(0).is_empty());
    assert_eq!(w.good(&get("t3://threads"))["files"][0]["state"], "failed");
}

/// What T3 Code says about where a picture is, for this address.
fn placed(w: &mut World, from: &str) -> Result<String, String> {
    let ticket = w.bridge.picture(w.now, from);
    w.settle();
    w.bridge.shown(w.now, ticket).expect("an answer").map(|s| s.path)
}

/// Only whoever fetches pictures learns where they are, and that is never anywhere but where T3 Code gives them out.
#[test]
fn a_picture_only_comes_from_its_place() {
    let mut w = World::new();
    w.good(&get("t3://threads"));
    let of = format!("t3://threads/{THREAD}/pictures");
    assert_eq!(placed(&mut w, &format!("{of}/shot-1")).unwrap(), "/api/assets/signed.attachment/shot-1");
    assert_eq!(placed(&mut w, &format!("{of}?path=%2Fhome%2Fsam%2Fshop%2Fmy%20shot.png")).unwrap(), "/api/assets/signed.media-file/my%20shot.png");
    assert!(placed(&mut w, &format!("{of}/missing")).unwrap_err().contains("it isn't there"));
    for bad in ["", "t3://", "t3://threads", "https://a.test/x.png", &of, &format!("{of}/"), &format!("{of}/a/b"), &format!("{of}?path="), &format!("{of}/a?path=b"), &format!("{of}?file=a"), &format!("{of}/%zz"), &format!("{of}?path=%"), &format!("{of}?path={}", "x".repeat(1001))] {
        assert!(placed(&mut w, bad).is_err(), "{bad}");
    }
    // An address there works for everyone, so no app hears of it, and nothing it asks leads to one.
    for ask in [get(&format!("{of}/shot-1")), get(&format!("{of}?path=a.png")), put(&format!("{of}/shot-1"), json!({"id": "picture-1"}))] {
        let (status, said) = w.ask(&ask);
        assert!(status >= 400 && !said.to_string().contains("signed"), "{status} {said}");
    }

    for (path, fine) in [
        ("/api/assets/a.b_c-D/shot.png", true), ("/api/assets/a.b/%E2%82%AC%20.png", true), ("", false), ("/api/assets/", false), ("/api/assets/a", false), ("/api/assets/a/", false), ("/api/assets//a", false),
        ("/api/assets/a/b/c", false), ("/api/assets/../auth", false), ("/api/assets/a/..", false), ("/api/assets/%2e%2E/a", false), ("/api/assets/a/.%2e", false), ("/api/assets/a/b?x=1", false), ("/api/assets/a/b#c", false),
        ("/api/assets/a\\b/c", false), ("/api/assets/a/b c", false), ("/api/assets/a/b\r\nx: y", false), ("https://elsewhere.test/api/assets/a/b", false), ("//elsewhere.test/api/assets/a/b", false),
        (".elsewhere.test/api/assets/a/b", false), ("@elsewhere.test/api/assets/a/b", false), ("/api/auth/a/b", false), (&format!("/api/assets/a/{}", "x".repeat(17 << 10)), false),
    ] {
        let mut w = World::new();
        w.good(&get("t3://threads"));
        let ticket = w.bridge.picture(w.now, &format!("{of}/a"));
        let asked: Value = fos_json::from_str(&w.bridge.say(0)[0]).unwrap();
        w.bridge.heard(0, &json!({"_tag": "Exit", "requestId": asked["id"], "exit": {"_tag": "Success", "value": {"relativeUrl": path, "expiresAt": 1}}}).to_string()).unwrap();
        assert_eq!(w.bridge.shown(w.now, ticket).unwrap().is_ok(), fine, "{path:?}");
    }
}

/// Pictures are where they belong in a conversation, and each one shows by itself once it's pressed.
#[test]
fn pictures_in_a_conversation() {
    let mut d = Desk::new();
    let file = |id: &str, name: &str, mime: &str| json!({"type": if mime.starts_with("image") { "image" } else { "file" }, "id": id, "name": name, "mimeType": mime, "sizeBytes": 9});
    let answer = "Here it is:\n\n![The page](/home/sam/shop/my%20shot.png \"Now\") and more.\n\n- ![](out/(2)/b.JPG)\n\n```md\n![code](c.png)\n```\n`![so](d.png)` ![vector](e.svg) ![web](https://pictures.test/f.png?say=secret) ![](<g h.gif>)";
    d.w.t3.begin(THREAD, "running");
    d.w.t3.item(THREAD, json!({"type": "user_message", "createdBy": "user", "text": "Like this", "attachments": [file("shot+1", "shot.png", "image/png"), file("n", "notes.txt", "text/plain"), file("w", "new.webp", "image/webp"), file("j", "shot.png", "image/jpeg")]}));
    d.w.t3.item(THREAD, json!({"type": "assistant_message", "text": answer}));
    d.w.t3.end(THREAD, "completed");
    d.pass(500);
    d.press("Fix the login page", json!({}));

    let sources = |d: &Desk| {
        let mut out = vec![];
        d.tree().walk(&mut |n| if let Node::Picture(p) = n { out.push((p.src.clone(), p.label.clone())) });
        out
    };
    let own = |s: &str| format!("t3://threads/{THREAD}/pictures{s}");
    let all = sources(&d);
    assert_eq!(all, [
        (own("/shot%2B1"), "shot.png".into()), (own("/j"), "shot.png".into()),
        (own("?path=%2Fhome%2Fsam%2Fshop%2Fmy%20shot.png"), "The page".into()), (own("?path=out%2F(2)%2Fb.JPG"), "Picture".into()), (own("?path=g%20h.gif"), "Picture".into()),
    ]);
    let shows = d.shows();
    assert!(shows.contains("With notes.txt, new.webp\""), "{shows}");
    for text in ["Here it is:", " and more.", "```md\\n![code](c.png)\\n```", "`![so](d.png)` ![vector](e.svg)"] {
        assert!(shows.contains(text), "{text} isn't in {shows}");
    }

    // A site only hears of it if the person wants that.
    d.press("Show the picture from pictures.test", json!({}));
    assert!(sources(&d).contains(&("https://pictures.test/f.png?say=secret".into(), "web".into())));

    d.press("The page", json!({}));
    assert_eq!(sources(&d), [(own("?path=%2Fhome%2Fsam%2Fshop%2Fmy%20shot.png"), "The page".into())]);
    d.press("Back", json!({}));
    assert_eq!(sources(&d).len(), 6);
    // Another thread doesn't begin with it.
    d.w.t3.add("b2f00000-0000-4000-8000-000000000001", "Another");
    d.pass(500);
    d.press("The page", json!({}));
    d.press("Another", json!({}));
    assert!(sources(&d).is_empty() && d.shows().contains("Say something") | d.shows().contains("What should it do"), "{}", d.shows());
    // What is in a picture, and where T3 Code has it, never came here.
    assert!(!fos_json::to_string(d.state()).contains("api/assets"));
}

/// The program next to the machine starts again while a file is on its way: nobody waits for it forever.
#[test]
fn a_file_that_was_interrupted() {
    let mut d = Desk::new();
    d.press("Fix the login page", json!({}));
    d.w.cut();
    d.w.bridge.offer(d.w.now, "a.png", "image/png", 5000).unwrap();
    d.pass(500);
    assert_eq!(d.state()["files"][THREAD][0]["state"], "coming");
    d.host_restarts("two");
    d.pass(30_000);
    assert_eq!(d.state()["files"][THREAD][0]["state"], "failed", "{}", d.state()["files"]);
    // Without T3 Code, it ends as well.
    d.press("Take off a.png", json!({}));
    d.w.cut();
    let file = d.w.bridge.offer(d.w.now, "b.png", "image/png", 5000).unwrap();
    d.pass(1000);
    assert!(d.w.bridge.waits(&file));
    for _ in 0..50 {
        let now = d.w.now;
        d.w.bridge.tidy(now);
        d.pass(1000);
    }
    assert_eq!(d.state()["files"][THREAD][0]["state"], "failed", "{}", d.state()["files"]);
}

/// Next to a thread are all the others: first those that wait for someone, then what is settled as one
/// line, and what goes on by itself last. What can be done with one can be done from there.
#[test]
fn the_others_are_beside_a_thread() {
    let mut d = all_kinds();
    assert!(d.side().is_none(), "the list is the page itself");
    d.press("Dark mode", json!({}));
    let names = |d: &Desk| fos_app::buttons(&d.side().unwrap()).into_iter().map(|(l, _)| l).filter(|l| !l.starts_with("Settle ") && !l.starts_with("What to do")).collect::<Vec<_>>();
    let order = |d: &Desk, all: &[&str]| {
        let names = names(d);
        let at: Vec<_> = all.iter().map(|t| names.iter().position(|n| n.contains(t)).unwrap_or_else(|| panic!("no {t} in {names:?}"))).collect();
        assert!(at.is_sorted(), "{names:?}");
    };
    order(&d, &["Move to the new API", "Update the packages", "Rename the exports", "Fix the login page", "Settled and snoozed (1)", "Totals in the cart"]);
    order(&d, &["Settled and snoozed (1)", "Dark mode"]);
    assert!(!names(&d).iter().any(|n| n.contains("Old idea")), "collapsed until someone wants them");
    d.press("Settled and snoozed", json!({}));
    order(&d, &["Settled and snoozed (1)", "Old idea", "Totals in the cart"]);
    d.press("Settled and snoozed", json!({}));

    // It's the one that is open, whatever happens to another.
    let open = d.state()["on"]["id"].clone();
    d.press("Settle Rename the exports", json!({}));
    assert!(d.w.t3.threads["b4f00000-0000-4000-8000-000000000001"].settled);
    order(&d, &["Fix the login page", "Settled and snoozed (2)"]);
    d.press("What to do with Update the packages", json!({}));
    d.press("A day", json!({}));
    let snoozed = d.w.t3.done.last().unwrap();
    assert!(snoozed["type"] == "thread.snooze" && snoozed["threadId"] == "b5f00000-0000-4000-8000-000000000001", "{snoozed}");
    assert_eq!(d.state()["on"]["id"], open);
    // One that works or waits isn't settled by one press.
    assert!(!fos_app::buttons(&d.side().unwrap()).iter().any(|(l, _)| l == "Settle Dark mode" || l == "Settle Move to the new API"));
    // To another one, and back to all of them.
    d.press("Move to the new API", json!({}));
    assert_eq!(d.state()["on"]["id"], "b3f00000-0000-4000-8000-000000000001");
    // Also from the list itself.
    d.press("All threads", json!({}));
    assert!(d.side().is_none());
    d.press("What to do with Fix the login page", json!({}));
    d.press("Pin", json!({}));
    let pinned = d.w.t3.done.last().unwrap();
    assert!(pinned["type"] == "thread.pin" && pinned["threadId"] == THREAD, "{pinned}");
    d.press("Settle Fix the login page", json!({}));
    assert!(d.w.t3.threads[THREAD].settled);
}
