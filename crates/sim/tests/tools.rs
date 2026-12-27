//! How an agent works on things larger than what it can see at once.
use fos_harness::*;
use fos_sim::disk::SimDisk;
use serde_json::{json, Value};

struct Desk {
    rt: Runtime<SimDisk>,
    call: Start,
}

impl Desk {
    /// A machine with these files, and an agent that has just been asked something.
    fn new(files: &[(&str, &str)]) -> Desk {
        let disk = Runtime::format(SimDisk::new(16384, 1), 1).unwrap();
        let mut rt = Runtime::open(disk, 1000).ok().unwrap().0;
        rt.network(1000, Some("10.0.0.7".into())).unwrap();
        for (path, content) in files {
            let done = rt.submit(1000, Actor::User, Command::FileWrite { path: path.to_string(), content: content.to_string() }).unwrap();
            assert!(matches!(done, Outcome::Done(_)), "{done:?}");
        }
        rt.submit(1000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
        let call = rt.pump(1000).unwrap().pop().unwrap();
        Desk { rt, call }
    }
    /// The agent gives these commands. Returns what it sees next about each.
    fn step(&mut self, commands: Value) -> Vec<Value> {
        let n = commands.as_array().unwrap().len();
        self.rt.effect_done(1000, self.call.id, EffectResult::Ok(json!({"commands": commands}).to_string())).unwrap();
        self.call = self.rt.pump(1000).unwrap().pop().unwrap();
        let results = self.call.request["results"].as_array().unwrap();
        results[results.len() - n..].to_vec()
    }
    /// One command, and what came of it.
    fn give(&mut self, command: Value) -> String {
        self.step(json!([command]))[0]["result"].as_str().unwrap().to_string()
    }
    fn file(&self, path: &str) -> &str {
        &self.rt.state().files[path].content
    }
    fn restart(self) -> Runtime<SimDisk> {
        let mut disk = self.rt.into_device();
        disk.power_cycle();
        Runtime::open(disk, 2000).ok().unwrap().0
    }
}

#[test]
fn a_long_file_is_read_in_parts() {
    let long: String = (1..=5000).map(|n| format!("line {n} é\n")).collect();
    let wide = "é".repeat(20_000);
    let mut d = Desk::new(&[("long", &long), ("wide", &wide), ("short", "a\nb\nc"), ("empty", "")]);
    // Follow what each part says about the next one, and nothing is missing.
    for (path, whole) in [("long", &long), ("wide", &format!("{wide}\n"))] {
        let (mut got, mut next) = (String::new(), json!({}));
        for _ in 0..20 {
            next["do"] = "file.read".into();
            next["path"] = path.into();
            let said = d.give(next.clone());
            let (head, text) = said.split_once('\n').unwrap();
            assert!(head.starts_with(path) && head.ends_with(" contains:") && said.len() < 17 << 10, "{head}");
            // A line that is cut ends where the next part begins.
            let cut = head.contains("\"skip\"");
            got += text;
            let Some((_, more)) = head.split_once("go on with ") else { break };
            assert!(cut == (path == "wide"), "{head}");
            next = serde_json::from_str(&format!("{{{}}}", more.strip_suffix(") contains:").unwrap())).unwrap();
        }
        assert!(got == *whole, "{path}: {} of {}", got.len(), whole.len());
    }
    assert_eq!(d.give(json!({"do": "file.read", "path": "short"})), "short contains:\na\nb\nc");
    assert_eq!(d.give(json!({"do": "file.read", "path": "empty"})), "empty contains:\n");
    let part = d.give(json!({"do": "file.read", "path": "short", "from": 2, "lines": 1}));
    assert_eq!(part, "short (lines 2 to 2 of 3, go on with \"from\": 3) contains:\nb\n");
    assert!(d.give(json!({"do": "file.read", "path": "short", "from": 9})).contains("only 3 lines"));
}

#[test]
fn files_are_searched_listed_and_edited() {
    let mut d = Desk::new(&[("apps/a/main.js", "let x = 1;\nlet y = 2;\nx = 3;"), ("apps/a/b/c.js", "X"), ("apps.txt", "x"), ("n", "none")]);
    let found = d.give(json!({"do": "file.find", "text": "x =", "in": "apps/"}));
    assert!(found.contains("in 2 lines of 1 files") && found.contains("apps/a/main.js:1: let x = 1;") && found.contains("main.js:3: x = 3;"), "{found}");
    assert!(d.give(json!({"do": "file.find", "text": "x", "in": "apps"})).contains("3 lines of 2 files"));
    let top = d.give(json!({"do": "file.list"}));
    assert_eq!(top, "The top has 3 files and folders:\napps.txt (1 bytes)\napps/ (2 files, 29 bytes)\nn (4 bytes)");
    assert!(d.give(json!({"do": "file.list", "in": "/apps/a/"})).contains("\nb/ (1 files, 1 bytes)\nmain.js (28 bytes)"));

    let edit = |old: &str, new: &str| json!({"do": "file.edit", "path": "apps/a/main.js", "old": old, "new": new});
    assert!(d.give(edit("y = 2", "y = 5")).contains("changed at line 2"));
    assert!(d.give(edit("x = ", "z = ")).contains("2 times, at lines 1, 3"));
    assert!(d.give(edit("let x = 1;\n  let", "")).contains("Its first line is, at line 1"));
    assert!(d.give(edit("missing", "")).contains("isn't in it"));
    assert_eq!(d.file("apps/a/main.js"), "let x = 1;\nlet y = 5;\nx = 3;");
    let mut all = edit("x = ", "z = ");
    all["all"] = true.into();
    assert!(d.give(all).contains("2 places"));
    d.step(json!([{"do": "file.edit", "path": "log", "new": "one\n"}, {"do": "file.edit", "path": "log", "new": "two\n"}]));
    let after = d.restart();
    assert_eq!(&*after.state().files["apps/a/main.js"].content, "let z = 1;\nlet y = 5;\nz = 3;");
    assert_eq!(&*after.state().files["log"].content, "one\ntwo\n");
}

/// It always sees what it did last, and can get at everything before that.
#[test]
fn what_it_did_stays_within_reach() {
    let page = "some words\n".repeat(1300);
    let mut d = Desk::new(&[("page", &format!("first\n{page}"))]);
    let read = json!({"do": "file.read", "path": "page"});
    d.step(json!([{"do": "plan", "text": "1. read\n2. write"}, read, read, read, read, read, read]));
    let seen = d.step(json!([{"do": "file.write", "path": "x", "content": "y".repeat(5000)}]));
    // Its own command is there, without what it wrote.
    assert!(seen[0]["did"].as_str().unwrap().contains("(5000 bytes)") && seen[0].to_string().len() < 1000, "{seen:?}");
    let request = &d.call.request;
    assert_eq!(request["plan"], "1. read\n2. write");
    let results = request["results"].as_array().unwrap();
    assert_eq!(results.len(), 8);
    assert!(request.to_string().len() < 80_000, "{}", request.to_string().len());
    let (old, new) = (&results[1], &results[6]);
    assert!(old["more"].is_string() && old["result"].as_str().unwrap().len() < 300, "{old}");
    assert!(new["more"].is_null() && new["result"].as_str().unwrap().contains("some words"));
    let n = old["n"].clone();
    let again = d.give(json!({"do": "result.read", "n": n, "from": 2, "lines": 1}));
    assert!(again.starts_with("page contains:\n(result 2 (lines 2 to 2 of 1302") && again.contains("first"), "{again}");
    assert!(d.give(json!({"do": "result.read", "n": n, "text": "FIRST"})).contains("2: first"));
    assert!(d.give(json!({"do": "result.read", "n": 99})).contains("there are results 1 to"));

    // Very many of them are counted, not shown. The oldest go when it's too much.
    for _ in 0..12 {
        d.step(json!([read, read, read, read, read]));
    }
    assert!(d.call.request.to_string().len() < 90_000);
    let t = d.rt.state().turns.values().next().unwrap();
    assert!(t.gone > 0 && d.call.request["results"].as_array().unwrap().last().unwrap()["n"] == t.gone + t.feedback.len() as u64);
    // More than fits in one answer isn't dropped in silence.
    let many = vec![json!({"do": "file.list"}); MAX_COMMANDS + 1];
    assert!(d.step(json!(many)).last().unwrap()["result"].as_str().unwrap().contains("Only the first"));
}

const MAIN: &str = "import {step} from \"./step.js\";\nlet state = {n: 0};\nfunction key(k) { state.n = step(state.n); print(\"now\", state.n) }\nfunction view() { return [{type: \"text\", text: `At ${state.n}`}, {type: \"button\", label: \"Back\", action: () => { state.n = 0 }}] }";

#[test]
fn an_app_is_built_from_files() {
    let mut d = Desk::new(&[("apps/up/main.js", MAIN), ("apps/up/step.js", "export function step(n) {\n  return n + one;\n}")]);
    let save = json!({"do": "view.save", "name": "Up", "file": "apps/up/main.js"});
    // Errors name the file and its own line, and nothing is saved.
    assert!(d.give(save.clone()).contains("apps/up/step.js line 2: one isn't defined"));
    assert!(d.rt.state().views.is_empty());
    d.give(json!({"do": "file.edit", "path": "apps/up/step.js", "old": "one", "new": "1"}));
    assert!(!d.give(save.clone()).contains("rejected"));
    d.step(json!([{"do": "view.open", "name": "Up"}, {"do": "app.key", "name": "Up", "key": "a"}]));
    assert_eq!(d.rt.state().views["Up"].vars["state"]["n"], 1);
    assert_eq!(d.call.request["open_app"]["source"], "apps/up/main.js");

    // The files are a draft: the app goes on as it was, also after a restart,
    // until they are saved into it. Trying them out changes nothing.
    d.give(json!({"do": "file.edit", "path": "apps/up/step.js", "old": "1", "new": "10"}));
    let tried = d.give(json!({"do": "app.try", "name": "Up", "file": "apps/up/main.js", "inputs": [{"key": "a"}, {"key": "b"}, {"button": "Back"}, {"button": "Gone"}]}));
    assert!(tried.contains("state.n") && tried.contains("It prints: now 11") && tried.contains("now 21") && tried.contains("Then it failed: there's no such button"), "{tried}");
    let tried = d.give(json!({"do": "app.try", "name": "Up", "inputs": [{"key": "a"}]}));
    assert!(tried.contains("now 2") && tried.contains("At 2"), "{tried}");
    d.step(json!([{"do": "app.key", "name": "Up", "key": "a"}]));
    assert_eq!(d.rt.state().views["Up"].vars["state"]["n"], 2);
    d.step(json!([save, {"do": "app.key", "name": "Up", "key": "a"}]));
    let mut after = d.restart();
    assert_eq!(after.state().views["Up"].vars["state"]["n"], 12);
    // It needs none of its files to run.
    after.submit(2000, Actor::User, Command::FileDelete { path: "apps/up/step.js".into() }).unwrap();
    after.submit(2000, Actor::User, Command::AppKey { name: "Up".into(), key: "a".into() }).unwrap();
    assert_eq!(after.state().views["Up"].vars["state"]["n"], 22);
}

/// Code that failed isn't lost, so one edit is enough to get it right.
#[test]
fn code_that_fails_is_kept_as_a_draft() {
    let mut d = Desk::new(&[]);
    let code = "function view() { return [{type: \"text\", text: nme}] }";
    let said = d.give(json!({"do": "view.save", "name": "Hi", "code": code}));
    assert!(said.contains("nme isn't defined") && said.contains("apps/Hi.js"), "{said}");
    assert_eq!(d.file("apps/Hi.js"), code);
    d.step(json!([{"do": "file.edit", "path": "apps/Hi.js", "old": "nme", "new": "\"me\""}, {"do": "view.save", "name": "Hi", "file": "apps/Hi.js"}]));
    assert!(d.rt.state().views["Hi"].is_app());
    // One that has no file gets one, and what is in it can be found.
    d.step(json!([{"do": "view.read", "name": "Hi", "save": "copy.js"}]));
    assert_eq!(d.file("copy.js"), d.file("apps/Hi.js"));
    assert!(d.give(json!({"do": "file.find", "text": "\"me\""})).contains("the app Hi:1:"));
}

#[test]
fn a_script_does_many_things_at_once() {
    let mut d = Desk::new(&[("a.csv", "1\n2\n3"), ("lib.js", "export function sum(l) { return l.reduce((a, b) => a + Number(b), 0) }")]);
    let code = "import {sum} from './lib.js';\nconst rows = read('a.csv').split('\\n');\nprint('sum', sum(rows));\nfor (const r of rows) os({do: 'file.write', path: `out/${r}`, content: r});";
    let said = d.give(json!({"do": "run", "code": code}));
    assert!(said.starts_with("It read [\"a.csv\"]") && said.contains("sum 6") && said.contains("Its 3 commands:"), "{said}");
    assert_eq!(d.file("out/2"), "2");
    // One that fails does nothing at all.
    let said = d.give(json!({"do": "run", "code": "print('hello'); os({do: 'file.delete', path: 'a.csv'});\nnope()"}));
    assert!(said.contains("line 2: nope isn't defined") && said.contains("hello"), "{said}");
    assert_eq!(d.file("a.csv"), "1\n2\n3");
    // What is refused is told, and scripts don't start each other.
    let said = d.give(json!({"do": "run", "code": "os({do: 'run', code: ''}); os({do: 'file.delete', path: 'no'}); os({do: 'theme.set', name: 'light'})"}));
    assert!(said.contains("can't start another") && said.contains("2 of them were rejected"), "{said}");
    assert_eq!(d.rt.state().theme, "light");
    // Nor do many of them keep everything else waiting.
    let many = d.step(json!(vec![json!({"do": "run", "code": "print(1)"}); 20]));
    assert!(many[0]["result"].as_str().unwrap().contains("It printed:\n1") && many[19]["result"].as_str().unwrap().contains("too much at once"));
}

/// Whatever quoted a file goes when the file is erased.
#[test]
fn erasing_a_file_takes_every_quote_along() {
    let mut d = Desk::new(&[("diary", "dear xyzzy\nmore")]);
    d.step(json!([
        {"do": "file.read", "path": "diary", "from": 1, "lines": 1},
        {"do": "file.find", "text": "dear"},
        {"do": "file.edit", "path": "diary", "old": "more", "new": "and xyzzy2"},
        {"do": "result.read", "n": 1},
        {"do": "result.read", "n": 2, "text": "dear"},
        {"do": "run", "code": "print(read('diary'))"},
        {"do": "run", "code": "print(read('diary')); nope()"},
        {"do": "app.try", "code": "let s = read(\"diary\"); function view() { return s }"},
        {"do": "run", "code": "throw read('diary')"},
        {"do": "result.read", "n": 2, "from": 2, "skip": 9},
        {"do": "file.write", "path": "diary", "content": "xyzzy3"},
    ]));
    assert!(d.call.request["results"].to_string().matches("xyzzy").count() > 8);
    d.step(json!([{"do": "file.erase", "path": "diary"}]));
    let left = d.call.request["results"].to_string();
    assert!(!left.contains("xyzzy"), "{left}");
    for n in 0..4000 {
        d.rt.pump(1000 + n * 100).unwrap();
    }
    assert!(d.rt.state().erasing.is_empty());
    let mut disk = d.rt.into_device();
    assert!(!disk.holds("xyzzy"));
}

/// Files may be larger than one record of the log's history, and still come back.
#[test]
fn the_largest_file_has_a_past() {
    let big: String = (0..).map(|n| format!("{n} ")).scan(0, |all, s| { *all += s.len(); (*all <= MAX_FILE).then_some(s) }).collect();
    let mut d = Desk::new(&[("big", &big)]);
    assert!(big.len() > MAX_FILE - 10);
    let event = d.rt.state().events;
    d.give(json!({"do": "file.delete", "path": "big"}));
    for n in 0..300u64 {
        d.rt.submit(2000 + n, Actor::User, Command::FileWrite { path: "f".into(), content: n.to_string().repeat(20_000) }).unwrap();
        (0..20).for_each(|_| drop(d.rt.pump(2000 + n).unwrap()));
    }
    assert!(d.rt.log().generation() > 1);
    d.rt.submit(9000, Actor::User, Command::Rewind { point: When { event: Some(event), ..Default::default() }, file: Some("big".into()), view: None }).unwrap();
    assert!(d.file("big") == big);
}

/// A disk from before there were commands next to results still opens.
#[test]
fn old_results_are_still_read() {
    let old = json!({"prompt": "p", "steps": 1, "feedback": ["a contains:\nx"]});
    let t: Turn = serde_json::from_value(old).unwrap();
    assert_eq!((t.feedback[0].text.as_str(), t.feedback[0].did.as_str(), t.gone), ("a contains:\nx", "", 0));
    let now: Turn = serde_json::from_value(serde_json::to_value(&t).unwrap()).unwrap();
    assert_eq!(now, t);
    let event = r#"{"at": 1, "by": {"agent": {"turn": 1}}, "event": "turn_feedback", "turn": 1, "text": "x"}"#;
    assert!(serde_json::from_str::<Event>(event).is_ok());
}
