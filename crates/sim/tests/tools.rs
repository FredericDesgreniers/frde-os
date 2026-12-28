//! How an agent works on things larger than what it can see at once.
#[path = "../../app/tests/cost/mod.rs"]
mod cost;
use cost::{used, worked};
use fos_harness::*;
use fos_sim::disk::SimDisk;
use fos_json::{json, Value};

/// What a large file and many apps are here. Nothing but storage limits either.
const LARGE: usize = 256 * 1024;
const MANY: usize = 64;

struct Desk {
    rt: Runtime<SimDisk>,
    call: Start,
    /// Milliseconds of work and megabytes that the slowest call of the last step took.
    cost: (u64, isize),
    /// The most counted steps of one.
    counted: u64,
}

impl Desk {
    /// A machine with these files, and an agent that has just been asked something.
    fn new(files: &[(&str, &str)]) -> Desk {
        Desk::with(files, 16384)
    }
    fn with(files: &[(&str, &str)], blocks: u64) -> Desk {
        let disk = Runtime::format(SimDisk::new(blocks, 1), 1).unwrap();
        let mut rt = Runtime::open(disk, 1000, &[]).ok().unwrap().0;
        rt.network(1000, Some("10.0.0.7".into())).unwrap();
        for (path, content) in files {
            let done = rt.submit(1000, Actor::User, Command::FileWrite { path: path.to_string(), content: content.to_string() }).unwrap();
            assert!(matches!(done, Outcome::Done(_)), "{done:?}");
        }
        rt.submit(1000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
        let call = rt.pump(1000).unwrap().pop().unwrap();
        Desk { rt, call, cost: (0, 0), counted: 0 }
    }
    /// The same, with so many others that the model isn't shown how these begin.
    fn among_many(files: &[(&str, &str)], blocks: u64) -> Desk {
        let others: Vec<String> = (0..20).map(|n| format!("0{n:02}")).collect();
        let all: Vec<_> = others.iter().map(|n| (n.as_str(), "-")).chain(files.iter().copied()).collect();
        let d = Desk::with(&all, blocks);
        let shown = d.call.request["files"].to_string();
        assert!(files.iter().all(|(_, content)| !shown.contains(content)), "{shown}");
        d
    }
    /// Every call that the kernel makes has to end long before it gives up, and to count
    /// what it does. Clearing away and saving take a little that isn't counted.
    fn timed<T>(&mut self, what: impl FnOnce(&mut Runtime<SimDisk>) -> T) -> T {
        let start = worked();
        let mut out = None;
        let most = used(|| out = Some(what(&mut self.rt)));
        let (took, counted) = ((worked() - start) / 1_000_000, self.rt.worked());
        assert!(counted < MAX_WORK + LAST_WORK, "{counted} steps in one call");
        assert!(took < 1000 + counted * cost::STEP / 1_000_000, "{took} ms for {counted} steps");
        self.cost = (self.cost.0.max(took), self.cost.1.max(most));
        self.counted = self.counted.max(counted);
        out.unwrap()
    }
    /// The agent gives these commands. Returns what it sees next about each.
    fn step(&mut self, commands: Value) -> Vec<Value> {
        let n = commands.as_array().unwrap().len();
        let reply = EffectResult::Ok(json!({"commands": commands}).to_string());
        let id = self.call.id;
        (self.cost, self.counted) = ((0, 0), 0);
        self.timed(|rt| rt.effect_done(1000, id, reply).map(|_| ()).unwrap());
        // What apps ask of the web comes to nothing, until it's the model's turn.
        let mut idle = 0;
        self.call = loop {
            let (mut asked, others): (Vec<_>, Vec<_>) = self.timed(|rt| rt.pump(1000).unwrap()).into_iter().partition(|s| matches!(s.kind, EffectKind::Model { .. }));
            for other in &others {
                let id = other.id;
                self.timed(|rt| rt.effect_done(1000, id, EffectResult::Failed("offline".into())).map(|_| ()).unwrap());
            }
            match asked.pop() {
                Some(call) => break call,
                // Apps that do a lot at once can make it wait.
                None => idle += others.is_empty() as u32,
            }
            assert!(idle < 20, "nobody asks the model");
        };
        let results = self.call.request["results"].as_array().unwrap();
        results[results.len().saturating_sub(n)..].to_vec()
    }
    /// Save `a.js` under this many names. It's too slow to do that in one step.
    fn save_many(&mut self, name: &str, many: usize) {
        for n in (0..many).step_by(4) {
            self.step(json!((n..many.min(n + 4)).map(|n| json!({"do": "view.save", "name": format!("{name}{n:02}"), "file": "a.js"})).collect::<Vec<_>>()));
        }
        assert_eq!(self.rt.state().views.len(), many);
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
        Runtime::open(disk, 2000, &[]).ok().unwrap().0
    }
}

#[test]
fn a_long_file_is_read_in_parts() {
    let long: String = (1..=5000).map(|n| format!("line {n} é\n")).collect();
    let wide = "é".repeat(20_000);
    let mut d = Desk::new(&[("long", &long), ("wide", &wide), ("short", "a\nb\nc"), ("empty", "")]);
    // Go on where each part ends, and nothing is missing.
    for (path, whole) in [("long", &long), ("wide", &wide)] {
        let (mut got, all) = (String::new(), whole.chars().count());
        while got.chars().count() < all {
            let from = got.chars().count();
            let said = d.give(json!({"do": "file.read", "path": path, "from": from}));
            let (head, text) = said.split_once('\n').unwrap();
            let to = from + text.chars().count();
            assert!(to > from && said.len() < 70_000, "{head}");
            let place = if text == whole { String::new() } else { format!(" characters {from} to {to} of {all}") };
            assert_eq!(head, format!("{path} contains{place}:"));
            got += text;
        }
        assert!(got == *whole, "{path}: {} of {}", got.len(), whole.len());
    }
    assert_eq!(d.give(json!({"do": "file.read", "path": "short"})), "short contains:\na\nb\nc");
    assert_eq!(d.give(json!({"do": "file.read", "path": "empty"})), "empty contains:\n");
    // Errors name lines, so a part can start at one.
    let line = d.give(json!({"do": "file.read", "path": "long", "line": 4321, "length": 12}));
    assert!(line.starts_with("long contains characters ") && line.ends_with(":\nline 4321 é\n"), "{line}");
    assert_eq!(d.give(json!({"do": "file.read", "path": "short", "line": 1, "length": 1})), "short contains characters 0 to 1 of 5:\na");
    for past in [json!({"do": "file.read", "path": "short", "from": 9}), json!({"do": "file.read", "path": "short", "line": 9})] {
        assert!(d.give(past).ends_with(" of 5:\n"));
    }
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
    let again = d.give(json!({"do": "result.read", "n": n, "line": 2, "length": 6}));
    assert!(again.starts_with("Result 2 characters ") && again.ends_with(":\nfirst\n"), "{again}");
    assert!(d.give(json!({"do": "result.read", "n": n, "text": "FIRST"})).contains("2: first"));
    assert!(d.give(json!({"do": "result.read", "n": 99})).contains("there are results 1 to"));

    // Very many of them are counted, not shown. The oldest go when it's too much.
    for _ in 0..12 {
        d.step(json!([read, read, read, read, read]));
    }
    assert!(d.call.request.to_string().len() < 90_000);
    let t = d.rt.state().turns.values().next().unwrap();
    assert!(t.feedback.iter().map(|f| f.text.len()).sum::<usize>() < 200_000 && t.feedback.iter().any(|f| f.text.contains("made way")));
    assert!(d.call.request["results"].as_array().unwrap().last().unwrap()["n"] == t.gone + t.feedback.len() as u64);
    // However many commands there are, all of them are run.
    d.step(json!((0..500).map(|n| json!({"do": "file.write", "path": "last", "content": n.to_string()})).collect::<Vec<_>>()));
    assert_eq!(d.file("last"), "499");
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

    // Code that isn't in a file finds the same ones as when it's saved.
    let code = "import {step} from './up/step'; const n = step(1); function view() { return [`${n}`] }";
    for command in [json!({"do": "app.try", "code": code}), json!({"do": "app.try", "name": "Up", "code": code}), json!({"do": "view.save", "name": "Up2", "code": code})] {
        assert!(!d.give(command).contains("failed"));
    }

    // The files are a draft: the app goes on as it was, also after a restart,
    // until they are saved into it. Trying them out changes nothing.
    d.give(json!({"do": "file.edit", "path": "apps/up/step.js", "old": "1", "new": "10"}));
    let tried = d.give(json!({"do": "app.try", "name": "Up", "file": "apps/up/main.js", "inputs": [{"key": "a"}, {"key": "b"}, {"button": "Back"}, {"button": "Gone"}]}));
    assert!(tried.contains("state.n") && tried.contains("It prints: now 11") && tried.contains("now 21") && tried.contains("it failed.\nthere's no such button"), "{tried}");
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
    // What is there already stays, unless it's an earlier draft of this request.
    for code in ["nope", "neither"] {
        assert!(d.give(json!({"do": "view.save", "name": "Hi", "code": code})).contains("apps/Hi (draft).js"));
        assert_eq!(d.file("apps/Hi (draft).js"), code);
    }
    d.rt.submit(1000, Actor::User, Command::FileWrite { path: "apps/Hi (draft).js".into(), content: "mine".into() }).unwrap();
    assert!(d.give(json!({"do": "view.save", "name": "Hi", "code": "nope"})).contains("apps/Hi (draft 2).js"));
    assert_eq!(d.file("apps/Hi (draft).js"), "mine");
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
    assert!(said.contains("sum 6") && said.contains("Its 3 commands:"), "{said}");
    assert_eq!(d.file("out/2"), "2");
    // One that fails does nothing at all.
    let said = d.give(json!({"do": "run", "code": "print('hello'); os({do: 'file.delete', path: 'a.csv'});\nnope()"}));
    assert!(said.contains("line 2: nope isn't defined") && said.contains("hello"), "{said}");
    assert_eq!(d.file("a.csv"), "1\n2\n3");
    // What is refused is told, and scripts don't start each other.
    let said = d.give(json!({"do": "run", "code": "os({do: 'run', code: ''}); os({do: 'file.delete', path: 'no'}); os({do: 'theme.set', name: 'dark'})"}));
    assert!(said.contains("can't start another") && said.contains("2 of them were rejected"), "{said}");
    assert_eq!(d.rt.state().theme, "dark");
    // Nor do many of them keep everything else waiting.
    let many = d.step(json!(vec![json!({"do": "run", "code": "print(1); while (true) {}"}); 32]));
    assert!(many[0]["result"].as_str().unwrap().contains("It printed:\n1") && many[31]["result"].as_str().unwrap().contains("too much at once"));
}

/// An edit, what a script did and an app from files are undone like everything else.
#[test]
fn all_of_this_can_be_undone() {
    let long = "a line\n".repeat(2000);
    let mut d = Desk::new(&[("long", &long), ("b", "mine")]);
    let app = "function view() { return [{type: \"text\", text: \"hi\"}] }";
    d.step(json!([
        {"do": "file.edit", "path": "long", "old": "", "new": "another line"},
        {"do": "run", "code": "os({do: 'file.write', path: 'b', content: 'its'}); os({do: 'file.write', path: 'c', content: 'its'})"},
        {"do": "file.write", "path": "apps/hi.js", "content": app},
        {"do": "view.save", "name": "Hi", "file": "apps/hi.js"},
        {"do": "view.save", "name": "Bad", "code": "nope"},
    ]));
    assert!(d.file("long").contains("another line") && d.file("b") == "its" && d.rt.state().views.contains_key("Hi"));
    assert!(d.rt.state().files.contains_key("apps/Bad.js"));
    let mut rt = d.restart();
    let turn = *rt.state().turns.keys().next().unwrap();
    let done = rt.submit(2000, Actor::User, Command::Undo { turn: Some(turn) }).unwrap();
    assert!(matches!(done, Outcome::Done(_)), "{done:?}");
    let s = rt.state();
    assert_eq!(s.files.keys().collect::<Vec<_>>(), ["b", "long"]);
    assert!(*s.files["long"].content == *long && &*s.files["b"].content == "mine" && s.views.is_empty());
}

/// Names can have slashes around them, and be gone by the time that a command has them.
#[test]
fn erasing_knows_every_name() {
    let long = " ".repeat(300);
    let gives = |command: &str| format!("const t = 'xyzzy m';{long} os({command}); function view() {{ return ['x'] }}");
    for path in ["diary", "/diary", "diary/", "my/diary"] {
        for (command, gone) in [("file.edit', new: '', old: t, path", false), ("file.find', text: t, in", false), ("file.edit', new: '', old: t, path", true), ("file.write', content: t, path", true)] {
            for way in ["app.try", "run"] {
                let mut d = Desk::new(&[(path, "dear xyzzy\nmore")]);
                if gone {
                    // Not by the agent, so its request knows nothing of that.
                    d.rt.submit(1000, Actor::User, Command::FileDelete { path: path.into() }).unwrap();
                }
                d.step(json!([{"do": way, "code": gives(&format!("{{do: '{command}: '{path}'}}"))}]));
                assert!(d.call.request["results"].to_string().contains("xyzzy") || way == "run", "{command} {path}: {}", d.call.request["results"]);
                d.step(json!([{"do": "file.erase", "path": path}]));
                assert!(!d.call.request.to_string().contains("xyzzy"), "{way} {command} {path}: {}", d.call.request["results"]);
            }
        }
    }
}

/// Erasing a file takes nothing else along: the agent still has to know what it did.
#[test]
fn erasing_a_file_leaves_other_results() {
    let mut d = Desk::new(&[("diary", "dear xyzzy"), ("b", "x"), ("c", "x"), ("d", "x")]);
    let ways = json!([
        {"do": "file.delete", "path": "b"}, {"do": "message.send", "to": "Bob", "body": "hi"}, {"do": "file.move", "path": "c", "to": "e"},
        {"do": "file.write", "path": "new", "content": "1"}, {"do": "file.read", "path": "nothing"},
        {"do": "run", "code": "os({do: 'file.write', path: 'more', content: '1'}); os({do: 'file.delete', path: 'more'})"},
        {"do": "app.try", "code": "os({do: 'file.write', path: 'most', content: '1'}); function view() { return ['x'] }"},
        {"do": "web.request", "url": "https://a.b/?q=1"}, {"do": "file.find", "text": "x", "in": "d"},
        // What was refused or written before it has nothing to do with the web.
        {"do": "run", "code": "os({do: 'theme.set', name: 'nope'})\nos({do: 'file.write', path: 'f', content: '1'})\nos({do: 'web.request', url: 'https://a.b/?q=2'})"},
        {"do": "file.erase", "path": "d"},
    ]);
    d.step(ways.clone());
    let before = d.call.request["results"].as_array().unwrap().clone();
    assert!(before.len() >= ways.as_array().unwrap().len());
    d.step(json!([{"do": "file.erase", "path": "diary"}]));
    let after = &d.call.request["results"].as_array().unwrap()[..before.len()];
    assert!(after.iter().any(|r| r.to_string().contains("https://a.b/?q=2 didn't go")), "{after:?}");
    // With `d` went what was found in it, and what code said, because the agent was shown
    // how `d` begins.
    let gone = |l: &[Value]| l.iter().filter(|r| r.to_string().contains("(erased)") || r.to_string().contains("(this quoted")).count();
    assert_eq!(gone(&before), 4, "{before:?}");
    assert_eq!(gone(after), 4, "{after:?}");
}

/// A script can make an address from a file. What comes back says which it was, until
/// the file is erased, whether that is before or after.
#[test]
fn the_web_keeps_no_words_of_a_file() {
    let web = "os({do: 'web.request', url: 'https://a.b/?q=' + word})";
    let send = "os({do: 'message.send', to: word, body: word})";
    let read = "const word = read('diary').slice(5, 10);";
    let erase = "os({do: 'file.erase', path: 'diary'})";
    let ways = |ask: &str| [(format!("{read} {ask}"), true), (format!("{read} {ask}; {erase}"), false), (format!("{read} {erase}; {ask}"), false)];
    for (code, known) in ways(web).into_iter().chain(ways(send)) {
        let mut d = Desk::new(&[("diary", "dear xyzzy")]);
        d.step(json!([{"do": "run", "code": code}]));
        let told = d.call.request["results"].to_string();
        assert!(told.contains("didn't go through") && told.contains("xyzzy") == known, "{told}");
        if known {
            d.step(json!([{"do": "file.erase", "path": "diary"}]));
        }
        for mut left in [d.call.request.clone(), fos_json::to_value(d.rt.state())] {
            // The chat keeps whom a message was for.
            left["chat"] = json!(null);
            assert!(!left.to_string().contains("xyzzy"), "{code}: {left}");
        }
    }
}

/// An answer that can't be read may quote a file too, and be as long as it likes.
#[test]
fn a_wrong_reply_is_not_quoted() {
    let words = "xyzzy".repeat(100_000);
    for reply in [json!({"commands": words}), json!({"done": words}), json!({"say": [words]}), json!({"say": "", "commands": {"xyzzy": words}})] {
        let mut d = Desk::new(&[("diary", "xyzzy")]);
        d.rt.effect_done(1000, d.call.id, EffectResult::Ok(reply.to_string())).unwrap();
        d.call = d.rt.pump(1000).unwrap().pop().unwrap();
        let told = d.call.request["results"].to_string();
        assert!(told.contains("the reply ") && told.len() < 300 && !told.contains("xyzzy"), "{told:.300}");
        d.step(json!([{"do": "file.erase", "path": "diary"}]));
        assert!(!fos_json::to_string(d.rt.state()).contains("xyzzy"), "{reply:.60}");
    }
}

/// Whatever quoted a file goes when the file is erased.
#[test]
fn erasing_a_file_takes_every_quote_along() {
    // No name here may be in every command, such as `code`, or that would hide a miss too.
    // Every way to quote one, by itself, so that no other hides a miss.
    let long = " ".repeat(300);
    let ways = json!([
        [{"do": "file.read", "path": "diary", "line": 1, "length": 10}, {"do": "result.read", "n": 1}],
        [{"do": "file.find", "text": "dear"}, {"do": "result.read", "n": 1, "text": "dear"}, {"do": "result.read", "n": 1, "from": 9}],
        [{"do": "file.edit", "path": "diary", "old": "nope", "new": "xyzzy2"}],
        [{"do": "file.write", "path": "diary", "content": "xyzzy3"}, {"do": "file.move", "path": "diary", "to": "diary"}],
        [{"do": "run", "code": "print(read('diary'))"}],
        [{"do": "run", "code": "print(read('diary')); nope()"}],
        [{"do": "run", "code": "throw read('diary')"}],
        // The file is itself the code, or a part of it.
        [{"do": "run", "file": "diary"}],
        [{"do": "run", "code": "import {a} from './part'; print(a)"}],
        [{"do": "app.try", "code": "import {a} from './part'; function view() { return a }"}],
        // Commands of a script, which a script may also refuse.
        [{"do": "run", "code": "os({do: 'app.try', code: \"print(read('diary')); function view() { return 'x' }\"}); os({do: 'file.edit', path: 'diary', old: 'zz', new: 'xyzzy4'})"}],
        [{"do": "run", "code": format!("const t = 'xyzzy5';{long} os({{do: 'file.write', path: 'diary', content: t}})")}],
        [{"do": "run", "code": format!("const t = 'xyzzy6';{long} nope('diary')")}],
        [{"do": "app.try", "code": "let s = read(\"diary\"); function view() { return s }"}],
        [{"do": "view.save", "name": "A", "code": "throw read('diary')"}],
        [{"do": "view.save", "name": "A", "file": "diary"}],
        [{"do": "history.read", "ago": 0, "file": "diary"}],
        // Looking for its words.
        [{"do": "file.find", "text": "xyzzy"}, {"do": "result.read", "n": 1, "text": "xyzzy"}],
        // The script erases it itself.
        [{"do": "run", "code": "print(read('diary')); os({do: 'file.erase', path: 'diary'})"}],
        // Refused commands that were made from it.
        [{"do": "run", "code": "for (const w of read('diary').split(' ')) os({do: 'file.delete', path: w})"}],
        [{"do": "run", "code": "os({do: read('diary')}); os({do: 'theme.set', name: read('diary')}); os({do: 'timer.set', secs: read('diary')})"}],
        [{"do": "view.save", "name": "S", "code": "const s = 1; function view() { return [{type: 'button', label: read('diary') || '', action: () => os({do: 'file.delete', path: read('diary')})}] }"},
         {"do": "view.read", "name": "S"}, {"do": "app.press", "name": "S", "button": "nope"}, {"do": "app.press", "name": "S", "n": 0}],
        [{"do": "view.save", "name": "T", "code": "let state = {n: 0}; function view() { if (state.n) throw read('diary'); return ['x'] }"}, {"do": "app.set", "name": "T", "values": {"state.n": 1}}],
        // An app answers with it, which `app.run` hands on.
        [{"do": "view.save", "name": "R", "code": "const actions = {look: {about: 'look', run() { return read('diary') }}}"}, {"do": "app.run", "name": "R", "action": "look"}],
        // The agent says it in its own words, in something that isn't right.
        [{"do": "file.read", "path": "diary"}, {"do": "file.edit", "path": "diary", "old": "dear xyzzy"}, {"do": "file.edit", "path": "diary", "old": 1, "xyzzy": 2}],
        // Commands that are wrong or too much, from code that is too long to keep.
        [{"do": "run", "code": format!("const t = 'xyzzy7';{long} os({{do: 'file.edit', path: 'diary', old: t}})")}],
        [{"do": "run", "code": format!("const t = 'xyzzy8';{long} os({{do: 'file.write', path: 'diary', content: [t]}})")}],
        [{"do": "run", "code": format!("const t = 'xyzzy9';{long} os({{do: 'file.edit', name: 'diary', old: t}})")}],
        [{"do": "run", "code": format!("const t = 'xyzzya';{long} for (let i = 0; i < 6; i++) os({{do: 'history.find', text: 'q'}}); os({{do: 'file.edit', path: 'diary', old: t, new: ''}})")}],
        [{"do": "run", "code": format!("const t = 'xyzzyb';{long} os({{do: 'file.delete', path: 'diary'}}); os({{do: 'file.edit', path: 'diary', old: t, new: ''}})")}],
        [{"do": "app.try", "code": format!("const t = 'xyzzyc';{long} os({{do: 'file.edit', path: 'diary', old: t}}); function view() {{ return ['x'] }}")}],
        [{"do": "app.try", "code": format!("const t = 'xyzzyd';{long} os({{do: 'file.edit', path: 'diary', old: t, new: ''}}); function view() {{ return ['x'] }}")}],
        // It names the file in a way that nobody else understands.
        [{"do": "run", "code": format!("const t = 'xyzzyh';{long} os({{do: 'file.edit', name: 'my diary', old: t}})")}],
        // Looking in it for its words finds nothing across lines, but says what they were.
        [{"do": "run", "code": format!("const t = 'xyzzy m';{long} os({{do: 'file.find', in: 'diary', text: t}})")}],
        [{"do": "run", "code": format!("const t = 'xyzzy m';{long} os({{do: 'file.find', in: 'diary', text: t.repeat(200)}})")}],
        [{"do": "app.try", "code": format!("const t = 'xyzzy m';{long} os({{do: 'file.find', in: 'diary', text: t}}); function view() {{ return ['x'] }}")}],
        // It was gone before it was erased.
        [{"do": "file.delete", "path": "diary"}, {"do": "app.try", "code": format!("const t = 'xyzzye';{long} os({{do: 'file.edit', path: 'diary', old: t, new: ''}}); function view() {{ return ['x'] }}")}],
        // It's gone, and named where no name should be.
        [{"do": "file.delete", "path": "diary"}, {"do": "run", "code": format!("const t = 'xyzzyg';{long} os({{do: 'file.edit', name: 'diary', old: t}})")}],
        // A button has a command of its own.
        [{"do": "app.try", "code": format!("const t = 'xyzzyf';{long} os({{do: 'view.save', name: 'B', tree: {{type: 'button', label: 'b', action: {{do: 'file.edit', path: 'diary', old: t, new: ''}}}}}}); function view() {{ return ['x'] }}")}],
        // Code that failed was kept in a file, and that's the one to erase.
        [{"do": "view.save", "name": "Hi", "code": "throw 'xyzzy'"}],
    ]);
    // A file may also look as if it was erased already.
    let diaries = ["dear xyzzy\nmore", "(this quoted a file that was erased)\ndear xyzzy"];
    for (way, diary) in ways.as_array().unwrap().iter().flat_map(|w| diaries.map(|d| (w, d))) {
        let mut d = Desk::among_many(&[("diary", diary), ("part", "export const a = 'xyzzy'")], 16384);
        d.step(way.clone());
        if !way.to_string().contains("file.erase") {
            d.step(json!([{"do": "file.erase", "path": "diary"}]));
        }
        d.step(json!([{"do": "file.erase", "path": "part"}, {"do": "file.erase", "path": "apps/Hi.js"}]));
        assert!(!d.call.request.to_string().contains("xyzzy"), "{way}");
        let left = fos_json::to_string(d.rt.state());
        assert!(!left.contains("xyzzy"), "{way}: {left}");
        for n in 0..4000 {
            d.rt.pump(1000 + n * 100).unwrap();
        }
        assert!(d.rt.state().erasing.is_empty());
        assert!(!d.rt.into_device().holds("xyzzy"), "{way}: it's still on the disk");
    }
}

/// Something is often on its way when a file is erased: the model still thinks about what
/// it read, or a site is about to repeat what it was asked. That may not come back either.
#[test]
fn what_arrives_after_an_erase_brings_nothing_back() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Erased {
        BeforeTheModel,
        LongBeforeTheModel,
        BeforeTheAnswer,
        LongBeforeTheAnswer,
        After,
    }
    use Erased::*;
    // The address has other words of the file, because what was sent stays known.
    let ask = |what: &str| json!([{"do": "run", "code": format!("const word = read('diary').slice(0, 4); os({{do: {what}}})")}]);
    let (web, send) = (ask("'web.request', url: 'https://a.b/?q=' + word"), ask("'message.send', to: word, body: word"));
    let save = ask("'web.request', save: 'page.html', url: 'https://a.b/?q=' + word");
    let page = |status| EffectResult::Answer { status, body: "Nothing at dear xyzzy".into(), truncated: false };
    let failed = || EffectResult::Failed("dear xyzzy wasn't found".into());
    let long = " ".repeat(300);
    let own = [
        json!([{"do": "file.edit", "path": "diary", "old": "dear xyzzy", "new": "hi"}]),
        json!([{"do": "file.edit", "path": "diary", "old": "no xyzzy", "new": "hi"}]),
        json!([{"do": "file.find", "in": "diary", "text": "xyzzy"}]),
        json!([{"do": "run", "code": "const t = 'xyzzy'; print(read('diary'))"}]),
        json!([{"do": "run", "code": "const t = 'xyzzy'; if (t == 'x') read('diary')"}]),
        json!([{"do": "run", "code": "const t = 'xyzzy'; read('dia' + 'ry')"}]),
        json!([{"do": "file.find", "text": "xyzzy m"}]),
        // An import means a file in the folder of the code, but this can't be read that far.
        json!([{"do": "app.try", "code": "import {a} from './SHORT'; let b = 1 xyzzy"}]),
        json!([{"do": "app.try", "code": "import {a} from 'WHOLE'; let b = 1 xyzzy"}]),
        json!([{"do": "app.try", "code": "import '/WHOLE'; let b = 1 xyzzy"}]),
        // It doesn't say at all where it has this from.
        json!([{"do": "run", "code": "print('xyzzy')"}]),
        json!([{"do": "file.delete", "path": "diary"}, {"do": "run", "code": format!("const name = 'di' + 'ary', t = 'xyzzy';{long} print(t)")}]),
        // Names where no command has one, in what an app would be given.
        json!([{"do": "app.run", "name": "none", "action": "a", "with": {"name": "diary", "text": "dear xyzzy"}}]),
        json!([{"do": "app.run", "name": "none", "action": "a", "with": {"diary": "dear xyzzy"}}]),
        json!([{"do": "nothing", "name": "diary", "text": "dear xyzzy"}]),
        json!([{"do": "theme.set", "name": "diary", "text": "dear xyzzy"}]),
        // Most code is too long to be repeated, and that must not hide what it names.
        json!([{"do": "run", "code": format!("const t = 'xyzzy'; print(t);{long} if (t == 'x') read('diary')")}]),
        json!([{"do": "run", "code": format!("const t = 'xyzzy';{long} if (t) throw t; read(`diary`)")}]),
        json!([{"do": "run", "code": format!("print(read('diary'));{long} let a = 1 xyzzy")}]),
        json!([{"do": "app.try", "code": format!("function view() {{ return ['xyzzy'] }}{long} function key() {{ read(\"diary\") }}")}]),
        json!([{"do": "view.save", "name": "A", "code": format!("function view() {{ throw 'xyzzy' }}{long} function key() {{ read('diary') }}")}, {"do": "file.erase", "path": "apps/A.js"}]),
        json!([{"do": "run", "code": format!("os({{do: 'run', code: \"const t = 'xyzzy'; print(t);{long} if (t == 'x') read('diary')\"}})")}]),
        // It reads, erases, and stops itself.
        json!([{"do": "file.erase", "path": "diary"}, {"do": "run", "code": "os({do: 'turn.cancel', turn: TURN})"}, {"do": "run", "code": "const t = 'xyzzy', from = 'diary'; if (t == 'x') read(from)"}]),
        json!([{"do": "run", "code": "print(read('diary')); os({do: 'file.erase', path: 'diary'}); os({do: 'turn.cancel', turn: TURN})"}]),
    ];
    let mut ways: Vec<(Value, Option<EffectResult>)> = own.into_iter().map(|c| (c, None)).collect();
    ways.extend([page(404), page(200), failed()].map(|r| (web.clone(), Some(r))));
    ways.extend([EffectResult::Ok("dear xyzzy got it".into()), failed()].map(|r| (send.clone(), Some(r))));
    // An app that asks for itself, and keeps nothing of the answer.
    let app = "let state = {n: 0}; function view() { return ['x'] } function event(e) { if (e.type == 'web') state.n++ } const actions = {go: {about: 'go', run() { os({do: 'web.request', tag: 't', url: 'https://a.b/?q=' + read('diary').slice(0, 4)}) }}}";
    let app = json!([{"do": "view.save", "name": "W", "code": app}, {"do": "app.run", "name": "W", "action": "go"}]);
    ways.extend([page(404), failed()].map(|r| (app.clone(), Some(r))));
    ways.push((save.clone(), Some(page(200))));
    // These make commands of the answer, which are refused or ask again.
    for makes in ["os({do: 'file.delete', path: e.body})", "os({do: e.body})", "if (e.tag == 't') os({do: 'web.request', tag: 'u', url: 'https://a.b/?q=' + e.body.slice(0, 7)})"] {
        let app = fos_json::from_str(&app.to_string().replace("state.n++", makes)).unwrap();
        ways.push((app, Some(page(404))));
    }
    // This one keeps the answer, so what came before the erase stays in it.
    let keeps = fos_json::from_str::<Value>(&app.to_string().replace("state.n++", "state.n = e.body + e.error")).unwrap();
    ways.extend([page(404), failed()].map(|r| (keeps.clone(), Some(r))));
    // Names that look different where they're used, in code between single quotes too.
    let names = ["diary", "mum's diary", "/home/diary", "apps/diary", "apps/mine/diary.js", "apps/mum's.js", "apps/mum's/diary.js"];
    let rename = |v: &Value, name: &str| {
        let text = v.to_string().replace("'diary'", "'NAME'").replace("diary", name);
        text.replace("NAME", &name.replace('\'', "\\\\'"))
    };
    // Each on a machine of its own, so they can go at the same time.
    let cases: Vec<_> = ways.iter().flat_map(|w| names.map(|n| (w, n))).collect();
    std::thread::scope(|threads| {
        for part in 0..4 {
            let (cases, rename, keeps, save, send) = (&cases, &rename, &keeps, &save, &send);
            threads.spawn(move || {
                for &((commands, answer), name) in cases.iter().skip(part).step_by(4) {
                    if name != "diary" && commands.to_string().contains("'dia'") {
                        continue;
                    }
                    // Nobody has to write the ending, or where the folder is.
                    let whole = name.trim_matches('/').trim_end_matches(".js");
                    let quoted = |n: &str| n.replace('\'', "\\\\'");
                    let given = rename(commands, name).replace("SHORT", &quoted(whole.rsplit('/').next().unwrap())).replace("WHOLE", &quoted(whole));
                    for when in [BeforeTheModel, LongBeforeTheModel, BeforeTheAnswer, LongBeforeTheAnswer, After] {
                        // A name is found or not, whenever it was erased.
                        if name != "diary" && !matches!(when, LongBeforeTheModel | After) {
                            continue;
                        }
                        // What was saved or kept before is a copy, and stays.
                        if when == After && (commands == keeps || commands == save) {
                            continue;
                        }
                        let what = format!("{given}, {answer:?}, {name} erased {when:?}");
                        let mut d = Desk::new(&[(name, "dear xyzzy")]);
                        d.give(json!({"do": "file.read", "path": name}));
                        let turn = d.rt.state().turns.keys().next().unwrap().to_string();
                        let mut now = 1000;
                        let mut answered = false;
                        let mut asked = vec![];
                        let mut erased = false;
                        let mut erase = |d: &mut Desk, asked: &mut Vec<Start>, long: bool| {
                            // Only once, because another would clean what the first one missed.
                            if !std::mem::replace(&mut erased, true) {
                                _ = d.rt.submit(now, Actor::User, Command::FileErase { path: name.into() }).unwrap();
                            }
                            while long && !(d.rt.state().erasing.is_empty() && d.rt.tidy()) {
                                now += 1;
                                assert!(now < 20_000, "erasing never ends");
                                asked.extend(d.rt.pump(now).unwrap());
                            }
                            assert!(!long || d.rt.state().erasing.is_empty());
                        };
                        if matches!(when, BeforeTheModel | LongBeforeTheModel) {
                            erase(&mut d, &mut asked, when == LongBeforeTheModel);
                        }
                        d.rt.effect_done(6000, d.call.id, EffectResult::Ok(format!("{{\"commands\":{}}}", given.replace("TURN", &turn)))).unwrap();
                        asked.extend(d.rt.pump(6000).unwrap());
                        if matches!(when, BeforeTheAnswer | LongBeforeTheAnswer) {
                            erase(&mut d, &mut asked, when == LongBeforeTheAnswer);
                        }
                        while let Some(other) = asked.iter().position(|s| !matches!(s.kind, EffectKind::Model { .. })) {
                            d.rt.effect_done(6000, asked.remove(other).id, answer.clone().unwrap()).unwrap();
                            asked.extend(d.rt.pump(6000).unwrap());
                            answered = true;
                        }
                        assert!(answered || answer.is_none() || matches!(when, BeforeTheModel | LongBeforeTheModel), "{what}: nothing was asked");
                        if when == After {
                            erase(&mut d, &mut asked, false);
                        }
                        // The model hears of it once more.
                        // If it was stopped, nobody asks it any more.
                        d.call.request = json!(null);
                        if let Some(call) = asked.pop() {
                            d.call = call;
                            d.give(json!({"do": "file.list"}));
                        }
                        // Now it only has to end.
                        erase(&mut d, &mut asked, true);
                        // The chat is kept, with why a message didn't get there.
                        let chat = matches!((answer, commands == send), (Some(EffectResult::Failed(_)), true));
                        let mut left = [json!([d.call.request, asked.iter().map(|s| &s.request).collect::<Vec<_>>()]), fos_json::to_value(d.rt.state())];
                        left[0][0]["chat"].take();
                        left[1]["chat"].take();
                        assert!(!left.iter().any(|l| l.to_string().contains("xyzzy")), "{what}: {left:?}");
                        assert!(chat || !d.rt.into_device().holds("xyzzy"), "{what}: it's still on the disk");
                    }
                }
            });
        }
    });
}

/// A name in code counts if there is such a file, or was. The start of each is in what the
/// model gets, so the agent can know a file that it never read.
#[test]
fn code_may_have_words_of_deleted_files() {
    let long = " ".repeat(300);
    for name in ["diary", "mum's", "apps/mine/words.js"] {
        let says = name.replace('\'', "\\'");
        let whole = says.trim_end_matches(".js");
        let short = name.trim_start_matches("apps/mine/").trim_end_matches(".js").replace('\'', "\\'");
        for code in [
            format!("const name = '{says}', t = 'xyzzy';{long} print(t); if (t == name) print(read(name))"),
            format!("import {{a}} from './{short}'; let b = 1 xyzzy"),
            format!("import {{a}} from /* the words */ './{short}/x/..'; let b = 1 xyzzy"),
            format!("import {{a}} from '{whole}'; let b = 1 xyzzy"),
            format!("const t = 'xyzzy'; read('{}' + '{}')", &name[..2], says.strip_prefix(&name[..2]).unwrap()),
        ] {
            for deleted in ["no", "now", "long ago"] {
                // Then only a whole name says something, where code reads or imports it.
                if deleted == "long ago" && (code.starts_with("const name") || name != "diary") {
                    continue;
                }
                let mut d = Desk::among_many(&[(name, "dear xyzzy")], 16384);
                let user = |d: &mut Desk, c| assert!(matches!(d.rt.submit(1000, Actor::User, c).unwrap(), Outcome::Done(_)));
                if deleted != "no" {
                    user(&mut d, Command::FileDelete { path: name.into() });
                }
                if deleted == "long ago" {
                    let turn = *d.rt.state().turns.keys().next().unwrap();
                    user(&mut d, Command::CancelTurn { turn });
                    user(&mut d, Command::Prompt { text: "go".into() });
                    d.call = d.rt.pump(1000).unwrap().pop().unwrap();
                }
                d.step(json!([{"do": "app.try", "code": code}, {"do": "run", "code": code}]));
                user(&mut d, Command::FileErase { path: name.into() });
                d.step(json!([{"do": "file.list"}]));
                let left = [d.call.request.to_string(), fos_json::to_string(d.rt.state())];
                assert!(!left.iter().any(|l| l.contains("xyzzy")), "{code}, {deleted}: {left:?}");
            }
        }
    }
}

/// The model sees how files begin without reading them, and its code can use that. Whatever
/// runs code counts.
#[test]
fn code_may_have_words_of_files_that_were_shown() {
    let app = "let state = {t: ''}; function view() { if (state.t) throw 'xyz' + 'zy'; return [{type: 'button', label: 'b', action: () => print('xyz' + 'zy')}] } function key(k) { if (k == 'a') throw 'xyz' + 'zy' }";
    for command in [
        json!({"do": "run", "code": "print('xyzzy')"}),
        json!({"do": "app.try", "code": "print('xyzzy'); function view() { return ['x'] }"}),
        json!({"do": "app.key", "name": "A", "key": "a"}),
        json!({"do": "app.set", "name": "A", "values": {"state.t": "xyzzy"}}),
        json!({"do": "app.press", "name": "A", "button": "xyzzy"}),
    ] {
        let mut d = Desk::new(&[("diary", "dear xyzzy")]);
        d.step(json!([{"do": "view.save", "name": "A", "code": app}]));
        assert!(d.give(command.clone()).contains("xyzzy") || command["do"] != "run", "{command}");
        d.step(json!([{"do": "file.erase", "path": "diary"}]));
        let mut state = fos_json::to_value(d.rt.state());
        // An app keeps what it stopped with.
        state["views"].take();
        for l in [d.call.request["results"].to_string(), state["turns"].to_string()] {
            assert!(!l.contains("xyzzy"), "{command}: {l}");
        }
    }
}

/// Apps show it words of files too, on the screen and in what they can be asked to do.
#[test]
fn code_may_have_words_that_apps_showed() {
    let screen = json!([{"do": "view.save", "name": "A", "code": "function view() { return read('diary').split(' ').map(w => ({type: 'button', label: w, action: {do: 'theme.set', name: 'dark'}})) }"}, {"do": "view.open", "name": "A"}]);
    let about = json!([{"do": "view.save", "name": "A", "code": "const actions = {a: {about: read('diary'), run() { return 1 }}}; function view() { return ['x'] }"}]);
    for shows in [screen, about] {
        let mut d = Desk::among_many(&[("diary", "dear xyzzy")], 16384);
        d.step(shows.clone());
        // Another request hasn't seen the code, only what comes of it.
        d.rt.effect_done(1000, d.call.id, EffectResult::Ok(json!({"say": "ok", "commands": []}).to_string())).unwrap();
        d.rt.submit(1000, Actor::User, Command::Prompt { text: "go on".into() }).unwrap();
        d.call = d.rt.pump(1000).unwrap().pop().unwrap();
        assert_eq!(d.rt.state().turns.len(), 1);
        assert!(d.call.request.to_string().contains("xyzzy"), "{shows}");
        assert!(d.give(json!({"do": "run", "code": "print('xyzzy')"})).contains("xyzzy"));
        d.step(json!([{"do": "file.erase", "path": "diary"}]));
        let turns = fos_json::to_string(&d.rt.state().turns);
        assert!(!turns.contains("xyzzy") && !d.call.request["results"].to_string().contains("xyzzy"), "{shows}: {turns}");
    }
}

/// A request that nobody knows the end of is shown to the agent, with all that was sent.
#[test]
fn code_may_have_words_of_requests_in_doubt() {
    let mut d = Desk::among_many(&[("diary", "dear xyzzy")], 16384);
    let post = json!({"do": "run", "code": "os({do: 'web.request', method: 'POST', url: 'https://a.b', body: read('diary')})"});
    d.rt.effect_done(1000, d.call.id, EffectResult::Ok(json!({"commands": [post], "done": true}).to_string())).unwrap();
    let asked = d.rt.pump(1000).unwrap().pop().unwrap();
    assert!(matches!(asked.kind, EffectKind::Web { .. }), "{:?}", asked.kind);
    d.rt.effect_done(1000, asked.id, EffectResult::Unknown).unwrap();
    let mut ready = d.rt.pump(1000).unwrap();
    if let Some(call) = ready.pop() {
        d.rt.effect_done(1000, call.id, EffectResult::Ok(json!({"commands": []}).to_string())).unwrap();
    }
    assert!(d.rt.state().turns.is_empty());
    d.rt.submit(1000, Actor::User, Command::Prompt { text: "go on".into() }).unwrap();
    d.call = d.rt.pump(1000).unwrap().pop().unwrap();
    assert!(d.call.request["unsettled"].to_string().contains("xyzzy"), "{}", d.call.request);
    assert!(d.give(json!({"do": "run", "code": "print('xyzzy')"})).contains("xyzzy"));
    d.step(json!([{"do": "file.erase", "path": "diary"}]));
    let turns = fos_json::to_string(&d.rt.state().turns);
    assert!(!turns.contains("xyzzy") && !d.call.request["results"].to_string().contains("xyzzy"), "{turns}");
}

/// What an app says comes from its code, however the agent gets to hear it.
#[test]
fn what_apps_say_may_have_words_of_files() {
    let app = "const w = 'xyz' + 'zy'; const actions = {go: {about: 'go', run() { os({do: 'web.request', tag: 't', url: 'https://a.b'}) }}}; function view() { return [{type: 'button', label: w, action: {do: 'theme.set', name: 'dark'}}] } function event(e) { if (e.type == 'web') return w }";
    for command in [json!({"do": "app.run", "name": "A", "action": "go"}), json!({"do": "view.read", "name": "A"}), json!({"do": "history.read", "ago": 0, "view": "A"})] {
        let mut d = Desk::among_many(&[("diary", "dear xyzzy")], 16384);
        d.step(json!([{"do": "view.save", "name": "A", "code": app}, {"do": "file.read", "path": "diary", "from": 9}]));
        d.step(json!([command]));
        assert!(d.call.request["results"].to_string().contains("xyzzy"), "{command}: {}", d.call.request["results"]);
        d.step(json!([{"do": "file.erase", "path": "diary"}]));
        let turns = fos_json::to_string(&d.rt.state().turns);
        assert!(!turns.contains("xyzzy") && !d.call.request["results"].to_string().contains("xyzzy"), "{command}: {turns}");
    }
}

/// An agent whose script asked a site about the diary, and what the file with the long answer is called.
fn answered() -> (Desk, String) {
    answered_beside(false)
}

/// The same, maybe with an older request that has seen nothing of it.
fn answered_beside(other: bool) -> (Desk, String) {
    let web = json!({"do": "run", "code": "os({do: 'web.request', url: 'https://a.b/?q=' + read('diary').slice(5, 8)})"});
    let mut d = Desk::among_many(&[("diary", "dear xyzzy")], 131_072);
    if other {
        d.rt.submit(1000, Actor::User, Command::Prompt { text: "and this".into() }).unwrap();
        d.call = d.rt.pump(1000).unwrap().pop().unwrap();
    }
    d.rt.effect_done(1000, d.call.id, EffectResult::Ok(json!({"commands": [web]}).to_string())).unwrap();
    let asked = d.rt.pump(1000).unwrap().pop().unwrap();
    d.rt.effect_done(1000, asked.id, EffectResult::Answer { status: 200, body: format!("once {}", "xyzzy here. ".repeat(4000)), truncated: false }).unwrap();
    let path = d.rt.state().files.keys().find(|p| p.starts_with("web/")).unwrap().clone();
    d.call = d.rt.pump(1000).unwrap().pop().unwrap();
    (d, path)
}

/// A request that read the file may know only the name of what was made from it, and
/// say words of the file with that name when both are gone.
#[test]
fn what_is_said_with_the_name_of_an_answer_leaves_with_the_file() {
    for late in [false, true] {
        let (mut d, path) = answered();
        d.rt.effect_done(1000, d.call.id, EffectResult::Ok(json!({"done": true}).to_string())).unwrap();
        // So many files that the next request isn't shown how the answer begins.
        for n in 0..20 {
            d.rt.submit(1000, Actor::User, Command::FileWrite { path: format!("0{n:02}"), content: "new".into() }).unwrap();
        }
        d.rt.submit(1000, Actor::User, Command::Prompt { text: "again".into() }).unwrap();
        d.call = d.rt.pump(1000).unwrap().pop().unwrap();
        d.give(json!({"do": "file.read", "path": "diary"}));
        assert!(d.call.request["files"].to_string().contains(&path), "it doesn't know the name");
        let seen = d.rt.state().turns.values().next().unwrap().seen.clone();
        assert!(seen.contains(&"diary".into()) && !seen.contains(&path), "{seen:?}");
        let erase = |d: &mut Desk| assert!(matches!(d.rt.submit(1000, Actor::User, Command::FileErase { path: "diary".into() }).unwrap(), Outcome::Done(_)));
        if late {
            erase(&mut d);
        }
        d.step(json!([{"do": "file.edit", "path": path, "old": "dear xyzzy", "new": "b"}]));
        if !late {
            erase(&mut d);
            d.step(json!([{"do": "plan", "text": "x"}]));
        }
        assert!(!d.call.request["results"].to_string().contains("xyzzy"), "late: {late}");
        let mut now = 1000;
        while !(d.rt.state().erasing.is_empty() && d.rt.tidy()) {
            now += 10;
            assert!(now < 2_000_000, "erasing never ends");
            drop(d.rt.pump(now).unwrap());
        }
        assert!(!fos_json::to_string(&d.rt.state().turns).contains("xyzzy"), "late: {late}");
        assert!(!d.rt.into_device().holds("xyzzy"), "late: {late}: it's still on the disk");
    }
}

/// Whatever is done with such an answer, before or after the erase, brings nothing back.
#[test]
fn what_is_said_of_a_long_answer_leaves_with_the_file() {
    let erase = |d: &mut Desk| assert!(matches!(d.rt.submit(1000, Actor::User, Command::FileErase { path: "diary".into() }).unwrap(), Outcome::Done(_)));
    for late in [false, true] {
        for way in ["read", "find", "folder", "edit", "script", "past"] {
            let (mut d, path) = answered();
            let command = match way {
                "read" => json!({"do": "file.read", "path": path, "from": 5}),
                "find" => json!({"do": "file.find", "path": path, "text": "xyzzy here"}),
                "folder" => json!({"do": "file.find", "path": "web", "text": "xyzzy here"}),
                "edit" => json!({"do": "file.edit", "path": path, "old": "xyzzy here. xyzzy", "new": "b"}),
                "script" => json!({"do": "run", "code": format!("print(read('{path}'))")}),
                _ => {
                    let event = d.rt.state().events;
                    // Another request, which has seen nothing of all this.
                    let reply = json!({"commands": [{"do": "file.delete", "path": path}], "done": true});
                    d.rt.effect_done(1000, d.call.id, EffectResult::Ok(reply.to_string())).unwrap();
                    assert!(d.rt.state().turns.is_empty());
                    d.rt.submit(1000, Actor::User, Command::Prompt { text: "what was there?".into() }).unwrap();
                    d.call = d.rt.pump(1000).unwrap().pop().unwrap();
                    json!({"do": "history.read", "event": event, "file": path})
                }
            };
            if late {
                erase(&mut d);
            }
            let said = d.give(command);
            if !late {
                assert!(said.contains("xyzzy") || way == "edit", "{way}: {said:.300}");
                erase(&mut d);
            }
            let mut now = 1000;
            while !(d.rt.state().erasing.is_empty() && d.rt.tidy()) {
                now += 10;
                assert!(now < 2_000_000, "erasing never ends");
                drop(d.rt.pump(now).unwrap());
            }
            let turns = fos_json::to_string(&d.rt.state().turns);
            assert!(!turns.contains("xyzzy"), "{way}, late: {late}");
            assert!(!d.rt.into_device().holds("xyzzy"), "{way}, late: {late}: it's still on the disk");
        }
    }

    // What an app read as it started, and says of itself.
    let (mut d, path) = answered();
    let app = format!("const w = (read('{path}') || 'nothing').slice(5, 10); const actions = {{look: {{about: 'has ' + w, run() {{}}}}}}; function view() {{ return ['x'] }}");
    d.step(json!([{"do": "view.save", "name": "R", "code": app}]));
    assert_eq!(d.call.request["actions"]["R"]["look"], "has xyzzy");
    erase(&mut d);
    for _ in 0..2 {
        d.step(json!([{"do": "theme.set", "name": "light"}]));
        assert_eq!(d.call.request["actions"]["R"]["look"], "has ng");
    }

    // One that was changed is someone's own. It stays, and so does what it was since then.
    let (mut d, path) = answered();
    d.step(json!([{"do": "file.edit", "path": path, "old": "once ", "new": "twice "}]));
    let event = d.rt.state().events;
    d.step(json!([{"do": "file.write", "path": path, "content": "mine"}]));
    erase(&mut d);
    let mut now = 1000;
    while !(d.rt.state().erasing.is_empty() && d.rt.tidy()) {
        now += 10;
        drop(d.rt.pump(now).unwrap());
    }
    assert_eq!(d.file(&path), "mine");
    // What the agent does before it hears of the erase may still have its words.
    d.step(json!([{"do": "plan", "text": "look back"}]));
    let was = d.give(json!({"do": "history.read", "event": event, "file": path}));
    assert!(was.contains("twice xyzzy"), "{was:.300}");
}

/// Also if nothing else says so: the request hasn't seen the file, or the answer is gone.
#[test]
fn what_was_made_from_a_file_is_known_after_it_is_gone() {
    leaves_with_the_file(&["app", "deleted, then said", "deleted, erased, then said", "beside another, deleted, then said"]);
}

/// An app that has to wait for others is shown as it was before.
#[test]
fn what_an_app_said_before_leaves_with_the_file() {
    leaves_with_the_file(&["app that waits"]);
}

fn leaves_with_the_file(cases: &[&str]) {
    for &case in cases {
        let (mut d, path) = answered_beside(case.starts_with("beside"));
        let erase = |d: &mut Desk| assert!(matches!(d.rt.submit(1000, Actor::User, Command::FileErase { path: "diary".into() }).unwrap(), Outcome::Done(_)));
        if case.starts_with("app") {
            let waits = case == "app that waits";
            if waits {
                // They take so long that others can't be asked again right away.
                let slow = slow_to_start("const k = read('k'); const actions = {go: {about: 'x', run() {}}}; function view() { return ['x'] }");
                d.rt.submit(1000, Actor::User, Command::FileWrite { path: "a.js".into(), content: slow }).unwrap();
                d.save_many("H", 28);
            }
            let app = format!("const actions = {{look: {{about: 'has ' + (read('{path}') || 'nothing').slice(5, 10), run() {{}}}}}}; function view() {{ return ['x'] }}");
            let reply = json!({"commands": [{"do": "view.save", "name": "R", "code": app}], "done": true});
            d.rt.effect_done(1000, d.call.id, EffectResult::Ok(reply.to_string())).unwrap();
            // So many files that the next request isn't shown the answer.
            for n in 0..20 {
                d.rt.submit(1000, Actor::User, Command::FileWrite { path: format!("0{n:02}"), content: "new".into() }).unwrap();
            }
            for _ in 0..4 {
                for call in d.rt.pump(1000).unwrap() {
                    d.rt.effect_done(1000, call.id, EffectResult::Ok(json!({"done": true}).to_string())).unwrap();
                }
            }
            assert!(d.rt.state().turns.is_empty());
            if waits {
                d.rt.submit(1000, Actor::User, Command::FileDelete { path: path.clone() }).unwrap();
                d.rt.submit(1000, Actor::User, Command::FileWrite { path: "k".into(), content: "new".into() }).unwrap();
            }
            d.rt.submit(1000, Actor::User, Command::Prompt { text: "again".into() }).unwrap();
            d.call = (0..4).find_map(|_| d.rt.pump(1000).unwrap().pop()).unwrap();
            assert_eq!(d.call.request["actions"]["R"]["look"], "has xyzzy");
            d.give(json!({"do": "run", "code": "print('it says xyzzy')"}));
            erase(&mut d);
        } else {
            d.rt.submit(1000, Actor::User, Command::FileDelete { path: path.clone() }).unwrap();
            let edit = json!({"do": "file.edit", "path": path, "old": "xyzzy here. xyzzy", "new": "b"});
            if case.ends_with("deleted, then said") {
                d.give(edit);
                erase(&mut d);
            } else {
                erase(&mut d);
                d.give(edit);
            }
        }
        let mut now = 1000;
        while !(d.rt.state().erasing.is_empty() && d.rt.tidy()) {
            now += 10;
            assert!(now < 2_000_000, "erasing never ends");
            drop(d.rt.pump(now).unwrap());
        }
        assert!(!fos_json::to_string(&d.rt.state().turns).contains("xyzzy"), "{case}");
        assert!(!d.rt.into_device().holds("xyzzy"), "{case}: it's still on the disk");
    }
}

/// Of what an agent says or asks, the conversation keeps the start. The rest is in a file.
#[test]
fn long_words_leave_with_the_file() {
    for late in [false, true] {
        for way in ["say", "ask", "ask with a script"] {
            let mut d = Desk::among_many(&[("diary", "dear xyzzy")], 131_072);
            d.give(json!({"do": "file.read", "path": "diary"}));
            let text = format!("{} xyzzy", "well ".repeat(3000));
            let reply = match way {
                "say" => json!({"say": text, "commands": [{"do": "plan", "text": "go on"}]}),
                "ask" => json!({"commands": [{"do": "prompt", "text": text}]}),
                _ => json!({"commands": [{"do": "run", "code": "os({do: 'prompt', text: 'well '.repeat(3000) + read('diary') + 'xyzzy'})"}]}),
            };
            let erase = |d: &mut Desk| assert!(matches!(d.rt.submit(1000, Actor::User, Command::FileErase { path: "diary".into() }).unwrap(), Outcome::Done(_)));
            if late {
                erase(&mut d);
                // It can be gone before the agent answers, which still has it in mind.
                let mut now = 1000;
                while !(d.rt.state().erasing.is_empty() && d.rt.tidy()) {
                    now += 10;
                    assert!(now < 2_000_000, "erasing never ends");
                    drop(d.rt.pump(now).unwrap());
                }
            }
            d.rt.effect_done(1000, d.call.id, EffectResult::Ok(reply.to_string())).unwrap();
            let kept = d.rt.state().files.values().any(|f| f.content.contains("well well"));
            assert_eq!(kept, !late, "{way}");
            let chat = &d.rt.state().chat.back().unwrap().text;
            assert!(chat.contains("well well") && chat.contains(if late { "may repeat a file that was erased" } else { "characters are in" }), "{chat}");
            if !late {
                erase(&mut d);
            }
            let mut now = 1000;
            while !(d.rt.state().erasing.is_empty() && d.rt.tidy()) {
                now += 10;
                assert!(now < 2_000_000, "erasing never ends");
                drop(d.rt.pump(now).unwrap());
            }
            assert!(!d.rt.into_device().holds("xyzzy"), "{way}, late: {late}: it's still on the disk");
        }
    }
}

/// An app can erase what it just read, and there is no request that knows.
#[test]
fn long_words_of_an_app_leave_with_the_file() {
    let app = "function view() { return ['x'] } function key(k) { const d = read('diary'); if (k == 'e') os({do: 'file.erase', path: 'diary'}); os({do: 'prompt', text: 'well '.repeat(3000) + d}) }";
    for key in ["e", "a"] {
        let mut d = Desk::among_many(&[("diary", "dear xyzzy")], 131_072);
        for command in [json!({"do": "view.save", "name": "R", "code": app}), json!({"do": "app.key", "name": "R", "key": key}), json!({"do": "file.erase", "path": "diary"})] {
            if key == "a" || command["do"] != "file.erase" {
                assert!(matches!(d.rt.submit(1000, Actor::User, fos_json::from_value(command).unwrap()).unwrap(), Outcome::Done(_)));
            }
        }
        assert!(d.rt.state().turns.values().any(|t| t.prompt.starts_with("well well")));
        assert!(!d.rt.state().files.values().any(|f| f.content.contains("xyzzy")), "{key}");
        let mut now = 1000;
        while !(d.rt.state().erasing.is_empty() && d.rt.tidy()) {
            now += 10;
            assert!(now < 2_000_000, "erasing never ends");
            drop(d.rt.pump(now).unwrap());
        }
        assert!(!d.rt.into_device().holds("xyzzy"), "{key}: it's still on the disk");
    }
}

/// A long answer is in a file of its own, which can be erased too.
#[test]
fn long_words_leave_with_the_answer_that_they_repeat() {
    for from in ["web", "app"] {
        let mut d = Desk::with(&[], 131_072);
        let long = "xyzzy here. ".repeat(5000);
        if from == "web" {
            d.rt.effect_done(1000, d.call.id, EffectResult::Ok(json!({"commands": [{"do": "web.request", "url": "https://a.b/"}]}).to_string())).unwrap();
            let asked = d.rt.pump(1000).unwrap().pop().unwrap();
            d.rt.effect_done(1000, asked.id, EffectResult::Answer { status: 200, body: long, truncated: false }).unwrap();
        } else {
            let app = "const actions = {tell: {about: 'tells', run() { return 'xyzzy here. '.repeat(5000) }}}; function view() { return ['x'] }";
            d.step(json!([{"do": "view.save", "name": "R", "code": app}]));
            d.rt.effect_done(1000, d.call.id, EffectResult::Ok(json!({"commands": [{"do": "app.run", "name": "R", "action": "tell"}]}).to_string())).unwrap();
        }
        let path = d.rt.state().files.keys().find(|p| p.starts_with("web/")).unwrap().clone();
        // Many others are newer, so it isn't shown among the files too.
        for n in 0..20 {
            d.rt.submit(1000, Actor::User, Command::FileWrite { path: format!("{n}"), content: "new".into() }).unwrap();
        }
        d.call = d.rt.pump(1000).unwrap().pop().unwrap();
        let text = format!("{} xyzzy", "well ".repeat(3000));
        d.rt.effect_done(1000, d.call.id, EffectResult::Ok(json!({"say": text, "commands": [{"do": "plan", "text": "go on"}]}).to_string())).unwrap();
        let said = |d: &Desk| d.rt.state().files.keys().any(|p| p.starts_with("said/"));
        assert!(said(&d));
        d.rt.submit(1000, Actor::User, Command::FileErase { path }).unwrap();
        assert!(!said(&d), "{from}");
    }
}

/// An app can also end the request that told it the words.
#[test]
fn what_an_app_was_told_leaves_with_the_file() {
    let app = "const actions = {tell: {about: 'tells', run({word, turn}) { os({do: 'turn.cancel', turn}); os({do: 'prompt', text: 'well '.repeat(3000) + word}) }}}; function view() { return ['x'] }";
    for late in [false, true] {
        let mut d = Desk::among_many(&[("diary", "dear xyzzy")], 131_072);
        d.step(json!([{"do": "view.save", "name": "R", "code": app}, {"do": "file.read", "path": "diary"}]));
        let tell = json!({"do": "app.run", "name": "R", "action": "tell", "with": {"word": "xyzzy", "turn": d.call.request["turn"]}});
        let erase = |d: &mut Desk| assert!(matches!(d.rt.submit(1000, Actor::User, Command::FileErase { path: "diary".into() }).unwrap(), Outcome::Done(_)));
        if late {
            erase(&mut d);
        }
        d.rt.effect_done(1000, d.call.id, EffectResult::Ok(json!({"commands": [tell]}).to_string())).unwrap();
        assert!(d.rt.state().chat.back().unwrap().text.starts_with("well well"));
        assert_eq!(d.rt.state().files.values().any(|f| f.content.contains("xyzzy")), !late);
        if !late {
            erase(&mut d);
        }
        assert!(!d.rt.state().files.values().any(|f| f.content.contains("xyzzy")), "late: {late}");
    }
}

#[test]
fn a_script_that_stops_its_request_is_over() {
    let mut d = Desk::new(&[]);
    let code = format!("const w = c => os({{do: 'file.write', path: c, content: c}}); w('a'); os({{do: 'turn.cancel', turn: {}}}); w('b')", d.call.request["turn"]);
    d.rt.effect_done(1000, d.call.id, EffectResult::Ok(json!({"commands": [{"do": "run", "code": code}]}).to_string())).unwrap();
    assert!(d.rt.state().turns.is_empty() && d.rt.state().files.keys().eq(["a"]));
}

/// There can be any number of requests to others, and each notes which files it's from.
#[test]
fn what_waits_counts_what_it_was_made_from() {
    let names: Vec<String> = (0..90).map(|n| format!("{n:0>110}")).collect();
    let mut d = Desk::new(&names.iter().map(|n| (n.as_str(), "x")).collect::<Vec<_>>());
    let code = "files().forEach(f => read(f)); for (let n = 0; n < 200; n++) os({do: 'message.send', to: 'amy', body: `${n}`})";
    d.rt.effect_done(1000, d.call.id, EffectResult::Ok(json!({"commands": [{"do": "run", "code": code}]}).to_string())).unwrap();
    let s = d.rt.state();
    let takes = fos_json::to_string(&s.effects).len();
    assert!(s.effects.len() == 200 && takes > 1_500_000 && takes < 2 * s.stored_bytes(), "{takes} bytes, and {} counted", s.stored_bytes());
}

/// Nor do requests that the agent hasn't begun with, of which there can be as many, grow with every file.
#[test]
fn requests_that_wait_have_seen_nothing() {
    let mut d = Desk::new(&[("a", "x"), ("b", "x")]);
    for _ in 0..20 {
        d.rt.submit(1000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
    }
    drop(d.rt.pump(1000).unwrap());
    d.rt.submit(1000, Actor::User, Command::FileDelete { path: "a".into() }).unwrap();
    d.rt.submit(1000, Actor::User, Command::FileErase { path: "b".into() }).unwrap();
    let knows = |t: &Turn| t.seen.contains(&"a".into()) && t.forgot.contains(&"b".into());
    assert!(d.rt.state().turns.values().all(|t| knows(t) == (t.steps > 0) && (t.steps > 0 || t.seen.is_empty() && t.forgot.is_empty())));
    assert_eq!(d.rt.state().turns.values().filter(|t| t.steps > 0).count(), 8);
}

#[test]
fn searching_timers_is_paid_for() {
    let mut d = Desk::with(&[], 131_072);
    for _ in 0..5 {
        d.rt.submit(1000, Actor::User, Command::TimerSet { secs: 9000, label: "tea ".repeat(250_000) }).unwrap();
    }
    d.rt.submit(1000, Actor::User, Command::TimerFind { text: "coffee".into() }).unwrap();
    assert!(d.rt.worked() > 5_000_000, "{}", d.rt.worked());
}

/// An agent would think that its app stops after those that it hears of.
#[test]
fn trying_out_leaves_nothing_out_in_silence() {
    let mut d = Desk::new(&[]);
    let code = "let n = 0; let every = 100; function tick() { n++; os({do: 'message.send', to: 'Sam', body: 'number ' + n}) } function view() { return ['x'] }";
    for (ticks, others) in [(20, None), (30, Some("It gives 10 more after these.")), (500, Some("It gives 480 more after these."))] {
        let said = d.give(json!({"do": "app.try", "code": code, "inputs": [{"ticks": ticks}]}));
        assert!(others.map_or(!said.contains("more after these"), |o| said.contains(o)), "{said}");
    }
}

/// So does what the agent hears when nobody connects the account that it needs for one.
#[test]
fn going_without_an_account_brings_nothing_back() {
    let mut d = Desk::among_many(&[("diary", "dear xyzzy")], 16384);
    let code = "os({do: 'web.request', sign_in: 'google', url: 'https://a.b/?q=' + read('diary').slice(5)})";
    d.rt.missing(Some("google"));
    d.rt.effect_done(1000, d.call.id, EffectResult::Ok(json!({"commands": [{"do": "run", "code": code}]}).to_string())).unwrap();
    assert_eq!(d.rt.pump(1000).unwrap(), [], "it waits for the account");
    let skip = fos_json::from_value(json!({"do": "account.skip", "account": "google"})).unwrap();
    assert!(matches!(d.rt.submit(1000, Actor::User, skip).unwrap(), Outcome::Done(_)));
    d.call = d.rt.pump(1000).unwrap().pop().unwrap();
    let told = d.call.request["results"].to_string();
    assert!(told.contains("q=xyzzy failed: asked to connect google"), "{told}");
    d.step(json!([{"do": "file.erase", "path": "diary"}]));
    let turns = fos_json::to_string(&d.rt.state().turns);
    assert!(!turns.contains("xyzzy") && !d.call.request["results"].to_string().contains("xyzzy"), "{turns}");
}

/// Long answers are kept as files. One that may repeat what a file said goes when that is erased.
#[test]
fn long_answers_leave_with_the_file() {
    let app = "const actions = {say: {about: 'say it', run(w) { return (w.what + 'zy').repeat(10000) }}}; function view() { return ['x'] }";
    let web = json!({"do": "run", "code": "os({do: 'web.request', url: 'https://a.b/?q=' + read('diary').slice(5, 8)})"});
    for (what, command) in [("app", json!({"do": "app.run", "name": "A", "action": "say", "with": {"what": "xyz"}})), ("web", web)] {
        let mut d = Desk::among_many(&[("diary", "dear xyzzy"), ("other", "qqq")], 16384);
        d.step(json!([{"do": "view.save", "name": "A", "code": app}, {"do": "file.read", "path": "diary"}]));
        d.rt.effect_done(1000, d.call.id, EffectResult::Ok(json!({"commands": [command]}).to_string())).unwrap();
        let mut now = 1000;
        for s in d.rt.pump(now).unwrap() {
            match s.kind {
                EffectKind::Web(_) => d.rt.effect_done(now, s.id, EffectResult::Answer { status: 200, body: "no xyzzy here. ".repeat(4000), truncated: false }).unwrap(),
                _ => d.call = s,
            }
        }
        let kept = |d: &Desk| d.rt.state().files.iter().filter(|(p, f)| p.starts_with("web/") && f.content.contains("xyzzy")).count();
        assert_eq!(kept(&d), 1, "{what}: {:?}", d.rt.state().files.keys());
        let erase = |d: &mut Desk, path: &str| assert!(matches!(d.rt.submit(1000, Actor::User, Command::FileErase { path: path.into() }).unwrap(), Outcome::Done(_)));
        erase(&mut d, "other");
        assert_eq!(kept(&d), 1, "{what}: that file had nothing to do with it");
        erase(&mut d, "diary");
        assert_eq!(kept(&d), 0, "{what}");
        while !(d.rt.state().erasing.is_empty() && d.rt.tidy()) {
            now += 10;
            assert!(now < 2_000_000, "erasing never ends");
            drop(d.rt.pump(now).unwrap());
        }
        assert!(!d.rt.into_device().holds("xyzzy"), "{what}: it's still on the disk");
    }
}

/// All places that a search finds can be seen, some at a time.
#[test]
fn a_search_goes_on() {
    let many: String = (0..250).map(|n| format!("needle {n}.\n")).collect();
    let mut d = Desk::new(&[("in/a", &many), ("in/b", &many)]);
    let mut seen = std::collections::BTreeSet::new();
    let mut from = 0;
    for asked in 1.. {
        let said = d.give(json!({"do": "file.find", "text": "needle", "path": "in", "from": from}));
        assert!(said.starts_with("Found \"needle\" in 500 lines of 2 files"), "{said:.200}");
        for line in said.lines().skip(1) {
            assert!(seen.insert(line.to_string()), "twice: {line}");
        }
        let Some((_, rest)) = said.lines().next().unwrap().split_once("the rest is from ") else { break };
        from = rest.split(' ').next().unwrap().parse().unwrap();
        assert!(from == seen.len() && asked < 10, "{said:.200}");
    }
    assert_eq!(seen.len(), 500);
    assert!(seen.contains("in/a:1: needle 0.") && seen.contains("in/b:250: needle 249."));
}

/// Apps can have others give commands too, and all of them wait in memory for the last.
#[test]
fn apps_in_a_row_fit_in_memory() {
    for (row, fits) in [(3, true), (5, false)] {
        let mut d = Desk::new(&[]);
        for n in 1..=row {
            let then = if n == row { "os({do: 'theme.set', name: 'dark'})".into() } else { format!("os({{do: 'app.key', name: 'A{}', key: 'a'}})", n + 1) };
            let code = format!("function key() {{ {then}; os({{do: 'file.list', l: Array(14).fill('x'.repeat(1000000))}}) }} function view() {{ return ['x'] }}");
            let said = d.give(json!({"do": "view.save", "name": format!("A{n}"), "code": code}));
            assert!(!said.contains("rejected"), "{said}");
        }
        let before = d.rt.state().theme.clone();
        d.step(json!([{"do": "app.key", "name": "A1", "key": "a"}]));
        assert_eq!(d.rt.state().theme != before, fits, "{row}");
        println!("{row}: {:?}", d.cost);
        assert!(d.cost.1 < 130, "{row}: {} MB", d.cost.1);
    }
}

/// The service of the model may say what is wrong with what it was asked, in its words.
#[test]
fn errors_of_the_service_leave_with_the_file() {
    for (before, gives_up) in [(true, true), (true, false), (false, true), (false, false)] {
        let mut d = Desk::new(&[("diary", "dear xyzzy")]);
        d.give(json!({"do": "file.read", "path": "diary"}));
        let erase = |d: &mut Desk| assert!(matches!(d.rt.submit(1000, Actor::User, Command::FileErase { path: "diary".into() }).unwrap(), Outcome::Done(_)));
        if before {
            erase(&mut d);
        }
        // It gives up in the end, and says so to people. Apps only hear that it did.
        let mut now = 1000;
        while !d.rt.state().turns.is_empty() {
            for s in d.rt.pump(now).unwrap() {
                d.call = s;
            }
            d.rt.effect_done(now, d.call.id, EffectResult::Failed("dear xyzzy is too long".into())).unwrap();
            now += 100_000;
            if !gives_up {
                break;
            }
        }
        let mut state = fos_json::to_value(d.rt.state());
        assert_eq!(state["chat"].take().to_string().contains("xyzzy"), !before && gives_up);
        assert!(!gives_up || state["signals"].to_string().contains("A request to the agent failed."), "{state}");
        if !before {
            erase(&mut d);
        }
        while !(d.rt.state().erasing.is_empty() && d.rt.tidy()) {
            now += 10;
            assert!(now < 2_000_000, "erasing never ends");
            for s in d.rt.pump(now).unwrap() {
                assert!(!s.request.to_string().contains("xyzzy"));
            }
        }
        let mut state = fos_json::to_value(d.rt.state());
        // The chat is kept.
        state["chat"].take();
        assert!(!state.to_string().contains("xyzzy"), "{before}: {state}");
        assert!(!before && gives_up || !d.rt.into_device().holds("xyzzy"), "{before}: it's still on the disk");
    }
}

/// A step ends in reasonable time and memory, whatever the model asks for.
#[test]
fn no_step_takes_forever() {
    let a = "a".repeat(LARGE);
    let functions: String = (0..12_000).map(|n| format!("function f{n}() {{}}\n")).collect();
    let app = format!("{functions}function tick() {{}}\nfunction view() {{ return [] }}");
    let edit = |new: &str, all: bool| json!({"do": "file.edit", "path": "a", "old": "a", "new": new, "all": all});
    // Slow in every way that an app can be, but never more than one input may take.
    let slow = "let state = {n: 0}; function slow() { for (let i = 0; i < 150000; i++) {} }\nslow(); function key() { state.n++; slow() } function view() { slow(); return ['x'] }";
    let end = "\nfunction tick() {} function view() { return ['x'] }";
    let names = format!("function f() {{ return [{}0] }}{end}", (0..36_000).map(|n| format!("a{n},")).collect::<String>());
    let marks = "//# file a\n".repeat(22_000) + end;
    let script = |command: &str| json!({"do": "run", "code": format!("for (let i = 0; i < 200; i++) os({command})")});
    let work = format!("for (let i = 0; i < 45000; i++) {{ {} }}", "typeof zz;".repeat(7));
    let events = format!("let state = {{n: 0}}; for (let i = 0; i < 20; i++) os({{do: 'web.request', url: 'https://a.b', tag: 't' + i}}); function event(e) {{ {work} state.n++ }} function view() {{ if (state.n) {{ {work} }} return ['x'] }}");
    let paths = "const k = 'x'.repeat(60000); let state = {[k]: Array(20000).fill(0)}; function key() { state[k] = state[k].map((x, i) => i % 3 ? x : x + 1) } function view() { return ['x'] }";
    let steps = [
        ("slow saves", vec![json!({"do": "view.save", "name": "Slow", "file": "slow.js"}); 32]),
        ("restarts", vec![script("{do: 'app.restart', name: 'Slow'}"); 32]),
        ("keys", vec![json!({"do": "app.key", "name": "Slow", "key": "a"}); 32]),
        ("values", vec![script("{do: 'app.set', name: 'Slow', values: {'state.n': i}}"); 32]),
        ("looks", vec![script("{do: 'view.read', name: 'Slow'}"); 32]),
        ("broken code", vec![script("{do: 'view.save', name: 'x', file: 'broken.js'}"); 32]),
        ("small edits", vec![script("{do: 'file.edit', path: 'a', old: i % 2 ? 'b' : 'aa', new: i % 2 ? 'aa' : 'b', all: true}"); 32]),
        ("the past", vec![script("{do: 'history.read', event: 1 + i % 9, file: 'a'}"); 32]),
        ("edits that are refused", vec![edit("b", false); 32]),
        // This would be 64 GB.
        ("edits that grow", vec![edit(&a, true); 32]),
        ("edits everywhere", vec![edit("a", true); 32]),
        ("apps", vec![json!({"do": "app.try", "file": "app.js", "inputs": [{"ticks": 2000}, {"ticks": 2000}]}); 32]),
        ("many names", vec![json!({"do": "app.try", "file": "names.js", "inputs": vec![json!({"ticks": 2000}); 60]}); 32]),
        ("many files", vec![json!({"do": "app.try", "file": "marks.js", "inputs": vec![json!({"ticks": 2000}); 60]}); 32]),
        ("saves", vec![json!({"do": "view.save", "name": "x", "file": "app.js"}); 32]),
        ("scripts", vec![json!({"do": "run", "code": "while (true) {}"}); 32]),
        ("searches", vec![json!({"do": "run", "code": "for (let i = 0; i < 200; i++) os({do: 'file.find', text: 'zz'})"}); 32]),
        ("searches in empty lines", vec![json!({"do": "run", "code": "for (let i = 0; i < 200; i++) os({do: 'file.find', text: 'ab'.repeat(100)})"}); 32]),
        ("deep code", vec![json!({"do": "view.save", "name": "x", "code": format!("{}{}{end}", "for(let[a=()=>{".repeat(24), "}]=[];;)break;".repeat(24))}); 32]),
        ("many events", vec![json!({"do": "view.save", "name": "Slow", "code": events}); 32]),
        ("long names", vec![json!({"do": "app.try", "code": paths, "inputs": vec![json!({"key": "a"}); 20]}); 32]),
        ("long names on screen", [vec![json!({"do": "view.save", "name": "Slow", "code": paths})], vec![json!({"do": "app.key", "name": "Slow", "key": "a"}); 31]].concat()),
        ("long texts", vec![json!({"do": "run", "code": "const c = 'é'.repeat(500000); for (let i = 0; i < 15000; i++) 'a'.localeCompare(c)"}); 32]),
    ];
    let chain = |command: &str| json!({"do": "run", "code": format!("let o = {{a: 0}}; for (let i = 0; i < 30; i++) o = {{a: o}}; const l = Array(1000).fill(o); for (const n of [24, 5, 4, 3, 2, 2, 2]) os({command})")});
    let nest = |deep: usize| (0..deep).fold(json!(vec![0; 60_000]), |a, _| json!({"code": "x".repeat(241), "a": a}));
    let small = format!("{{\"l\": [{}0]}}", "{\"a\": 0}, ".repeat(25_000));
    let nested = format!("{}a{}{}", "`${".repeat(116), ";;".repeat(125_000), "}`".repeat(116));
    let more = [
        ("many objects", vec![chain("{do: 'app.set', name: 'Slow', values: {'state.n': Array(n).fill(l)}}"); 32]),
        ("objects that nobody asked for", vec![chain("{do: 'file.list', l: Array(n).fill(l)}"); 32]),
        ("small objects", vec![json!({"do": "run", "code": "const j = JSON.parse(read('small')); os({do: 'app.run', name: 'Slow', action: 'x', with: j})"}); 32]),
        ("code in texts", vec![script("{do: 'app.try', file: 'nested.js'}"); 32]),
        ("large answers", vec![json!({"do": "app.try", "code": "const k = 'x'.repeat(250000); const actions = {big: {about: 'b', run() { return k }}}", "inputs": vec![json!({"action": "big"}); 60]}); 32]),
        ("large answers to events", vec![json!({"do": "app.try", "code": "const k = 'x'.repeat(1000000); function event() { return Array(20).fill(k) }", "inputs": vec![json!({"event": {}}); 60]}); 32]),
        ("many actions", vec![json!({"do": "app.try", "code": "const a = 'x'.repeat(1000000), f = () => 1, actions = {}; for (let i = 0; i < 2000; i++) actions['a' + i] = {about: a, run: f}"}); 32]),
        ("letters that JSON writes with six", vec![json!({"do": "app.try", "code": "const k = '\\u0001'.repeat(1000000); let state = {l: 0}; function key() { state.l = Array(22).fill(k) } function view() { return ['x'] }", "inputs": [{"key": "a"}]}); 32]),
        ("large data on buttons", vec![json!({"do": "app.try", "code": "const k = '\\u0001'.repeat(1000000); function view() { return [{type: 'button', label: 'b', action: {do: 'file.list', l: Array(40).fill(k)}}] }"}); 32]),
        ("much on the screen", vec![json!({"do": "app.try", "code": "const k = '\\u0001'.repeat(600000); function view() { return [{type: 'button', label: 'b', action: {do: 'file.list', l: k}}] }"}); 32]),
        ("large commands that aren't right", vec![json!({"do": "app.try", "code": "const k = 'x'.repeat(190000); function key() { for (let i = 0; i < 20; i++) os({do: k}) } function view() { return ['x'] }", "inputs": vec![json!({"key": "a"}); 60]}); 32]),
        ("much typed into a button", vec![json!({"do": "app.try", "code": "const t = '{{a}}'.repeat(200000); function view() { return [{type: 'button', label: 'b', action: {do: 'file.read', path: t}}] }", "inputs": [{"button": "b", "form": {"a": "x".repeat(1000)}}]}); 32]),
        ("a button in a script", vec![json!({"do": "view.save", "name": "Slow", "code": "const t = '{{a}}'.repeat(2000); function view() { return [{type: 'button', label: 'b', action: {do: 'file.read', path: t}}] }"}), script("{do: 'app.press', name: 'Slow', button: 'b', form: {a: 'x'.repeat(100000)}}")]),
        ("large commands that wait", vec![json!({"do": "view.save", "name": "Slow", "code": "const k = 'x'.repeat(190000); const actions = {go: {about: 'g', run() { os({do: 'app.run', name: 'Slow', action: 'go'}); for (let i = 0; i < 19; i++) os({do: 'file.list', in: k}) }}}"}), json!({"do": "app.run", "name": "Slow", "action": "go"})]),
        ("much given on and on", vec![json!({"do": "view.save", "name": "Slow", "code": "const k = 'x'.repeat(990000); function view() { return [{type: 'button', label: 'b', action: () => os({do: 'app.press', name: 'Slow', button: 'b', form: {a: k, b: k}})}] }"}), json!({"do": "app.press", "name": "Slow", "button": "b"})]),
        ("long names of files", vec![json!({"do": "app.try", "code": format!("//# file {}a\n{}{end}", "x/".repeat(60_000), "import\"./a\"\n".repeat(9_000))}); 32]),
        ("many names of files", vec![json!({"do": "app.try", "code": format!("//# file a\n{}{}{end}", "import\"./a\"\n".repeat(9_000), "//# file a\n".repeat(12_000))}); 32]),
        ("long code that says it's from files", vec![json!({"do": "run", "code": format!("//# file a\nfunction f() {{ return\n{}}}", ";".repeat(1_900_000))}); 32]),
        ("such code from a script", vec![json!({"do": "run", "code": "os({do: 'app.try', code: '//# file a\\nfunction f() { return\\n' + ';'.repeat(1000000) + '} function view() { return [] }'})"}); 32]),
        ("large commands again and again", vec![json!({"do": "app.try", "code": "const k = '\\u0001'.repeat(345000), c = {do: 'file.list', l: k}; function tick() { for (let i = 0; i < 11; i++) os(c) } function view() { return ['x'] }", "inputs": [{"ticks": 2000}]}); 32]),
        ("large apps from few letters", (0..32).map(|n| json!({"do": "view.save", "name": format!("v{n}"), "code": "const s = 'x'.repeat(1000000); const l = Array(22).fill(s); function event() {} function view() { return ['x'] }"})).collect()),
        ("a nested command", vec![json!({"do": "theme.set", "name": "dark", "l": nest(115)}); 32]),
        ("a nested command in an app", vec![json!({"do": "app.try", "code": "var o = Array(60000).fill(0); for (let i = 0; i < 38; i++) o = {code: 'x'.repeat(241), a: o}; const p = {do: 'x', l: o}; function tick() { os(p) } function view() { return ['x'] }", "inputs": vec![json!({"ticks": 20}); 60]}); 32]),
        ("texts in lists", vec![json!({"do": "app.try", "code": "const c = ['İ'.repeat(500000)]; function tick() { for (let i = 0; i < 40; i++) 'a'.localeCompare(c) } function view() { return ['x'] }", "inputs": [{"ticks": 2000}]}); 32]),
        ("long paths", vec![json!({"do": "run", "code": "const k = '.'.repeat(1000000); const c = {do: 'app.set', name: 'Slow', values: {[k]: 1}}; for (let i = 0; i < 20; i++) os(c)"}); 32]),
        ("a very long path", vec![json!({"do": "app.set", "name": "Slow", "values": {(".".repeat(1_900_000)): 1}})]),
        ("many paths", vec![json!({"do": "run", "code": "const p = '.'.repeat(990), v = {}; for (let i = 0; i < 900; i++) v[i + p] = 1; const c = {do: 'app.set', name: 'Slow', values: v}; for (let i = 0; i < 18; i++) os(c)"}); 32]),
        ("many small lists", vec![json!({"do": "file.list", "l": vec![json!([0]); 450_000]})]),
        ("many inputs", vec![json!({"do": "app.try", "code": "function view() { return ['x'] }", "inputs": vec![json!({}); 600_000]})]),
        ("inputs from a script", vec![script("{do: 'app.try', code: 'x', inputs: Array(20000).fill([])}"); 32]),
        ("many small parts", vec![json!({"do": "file.list", "l": vec![json!({"": 0}); 270_000]})]),
        ("large saves at the end", [vec![json!({"do": "run", "code": "while (true) {}"}); 8], vec![json!({"do": "view.save", "name": "Slow", "file": "app.js"}); 24]].concat()),
        ("long numbers", vec![json!({"do": "run", "code": "const n = '0.' + '0'.repeat(300) + '1234567890'.repeat(9); while (true) n - n"}); 32]),
    ];
    // Even if all of it were as slow as the tests of the language allow, with a last command after it.
    const { assert!((MAX_WORK + LAST_WORK) * cost::STEP < 15_000_000_000) };
    for (what, commands) in steps.into_iter().chain(more) {
        let mut d = Desk::new(&[("a", &a), ("app.js", &app), ("slow.js", slow), ("names.js", &names), ("marks.js", &marks), ("empty", &"\n".repeat(LARGE)), ("broken.js", &format!("{functions}(")), ("small", &small), ("nested.js", &nested)]);
        d.give(json!({"do": "view.save", "name": "Slow", "file": "slow.js"}));
        assert!(d.rt.state().views.contains_key("Slow"), "{}", d.give(json!({"do": "view.save", "name": "Slow", "file": "slow.js"})));
        d.step(json!(commands));
        let (took, most) = d.cost;
        println!("{what}: {took} ms, {most} MB, {} million steps", d.counted / 1_000_000);
        // Without optimization. The kernel gives up after 15 seconds.
        assert!(took < 15_000, "{what}: {took} ms");
        // The smallest machines that we start have 512.
        assert!(most < 200, "{what}: {most} MB");
    }
}

/// What is wrong quotes what was given, and trying something out may tell that many times.
#[test]
fn an_error_is_short() {
    let mut d = Desk::new(&[]);
    let long = "x".repeat(1_000_000);
    let said = d.give(json!({"do": long}));
    assert!(said.contains("unknown variant") && said.len() < 3000, "{} bytes", said.len());
    let gives = "const k = 'x'.repeat(190000); function key() { for (let i = 0; i < 20; i++) os({do: k}) } function view() { return ['x'] }";
    let trial = |n: usize| fos_json::from_value(json!({"do": "app.try", "code": gives, "inputs": vec![json!({"key": "a"}); n]})).unwrap();
    let most = used(|| {
        let Outcome::Rejected(why) = d.rt.submit(2000, Actor::User, trial(60)).unwrap() else { panic!("it told all of it") };
        assert!(why.contains("give fewer inputs") && why.len() < 400_000, "{} bytes", why.len());
    });
    assert!(most < 30, "{most} MB");
    assert!(matches!(d.rt.submit(2000, Actor::User, trial(2)).unwrap(), Outcome::Done(_)));
    // An app that stops says why in the log and in every request.
    d.give(json!({"do": "view.save", "name": "S", "code": "let state = {n: 0}; function key() { state.n = 1 } function view() { return [state.n ? {type: 'x'.repeat(900000)} : 'x'] }"}));
    let before = d.rt.state().events;
    d.step(json!([{"do": "app.key", "name": "S", "key": "a"}, {"do": "view.read", "name": "S"}]));
    assert!(d.rt.state().events > before && d.call.request.to_string().len() < 60_000, "{}", d.call.request.to_string().len());
}

/// A few letters of an answer can take hundreds of bytes, so it's looked at before that.
#[test]
fn crowded_answers_are_small() {
    let nested = (0..115).fold(json!(vec![0; 60_000]), |a, _| json!({"code": "x".repeat(241), "a": a}));
    let empty = json!({"do": "app.try", "code": "function view() { return ['x'] }", "inputs": vec![json!({}); 15_000]});
    for (command, says) in [
        (json!({"do": "file.list", "l": vec![json!({"": 0}); 200_000]}), "too much in it at once"),
        (json!({"do": "file.list", "l": vec![json!([0]); 200_000]}), "The top has 0 files"),
        (json!({"do": "app.set", "name": "S", "values": {(".".repeat(1_900_000)): 1}}), "too long for a place"),
        (empty, "an input has a key"),
        (json!({"do": "theme.set", "name": "dark", "l": nested}), "dark"),
    ] {
        let mut d = Desk::new(&[]);
        d.step(json!([{"do": "view.save", "name": "S", "code": "let n = 0; function view() { return ['x'] }"}]));
        let said = d.step(json!([command]))[0]["result"].as_str().unwrap().to_string();
        assert!(said.contains(says) && said.len() < 2000, "{said}");
        println!("{says}: {} MB", d.cost.1);
        assert!(d.cost.1 < 100, "{says}: {} MB", d.cost.1);
    }
    // Signs inside texts are no parts of it.
    let mut d = Desk::new(&[]);
    d.step(json!([{"do": "file.write", "path": "x", "content": "\\\"{".repeat(50_000)}]));
    assert_eq!(d.file("x").len(), 150_000);
}

/// Whatever a command does with what it's given, that is paid for before it's read.
#[test]
fn large_commands_are_paid_for() {
    let mut d = Desk::new(&[]);
    let mut counted = |command: Value| {
        d.step(json!([command]));
        d.counted
    };
    let small = counted(json!({"do": "nothing"}));
    assert!(counted(json!({"do": "nothing", "l": "x".repeat(1_000_000)})) >= small + 250_000);
}

/// Code is searched for the names of files, and each text in it can be one.
#[test]
fn finding_names_in_code_is_paid_for() {
    let mut d = Desk::new(&[]);
    let make = |from: usize| format!("for (let i = {from}; i < {}; i++) os({{do: 'file.write', path: 'folder/with/a/long/name/' + i, content: ''}})", from + 200);
    for from in (0..2000).step_by(200) {
        d.step(json!([{"do": "run", "code": make(from)}]));
    }
    assert!(d.rt.state().files.len() > 1000);
    for name in ["folder/with/a/long/name/1", "folder/with/a/long/name/x", "read('q", "x", "./x"] {
        // `timed` compares how long it takes with what was counted.
        let mut code = "nope;".to_string();
        for n in 0..180_000 / (name.len() + 6) {
            code += &format!("'{name}{}'", n % 1000);
        }
        d.step(json!((0..32).map(|_| json!({"do": "run", "code": code})).collect::<Vec<_>>()));
        println!("{name}: {} ms, {} steps", d.cost.0, d.counted);
        // Many small ones in one command, which only looks at all files once.
        let many = json!([{"do": "nope", "code": vec![format!("'{name}'"); 100_000]}]);
        d.step(many);
        assert!(d.counted < 5_000_000, "{} steps", d.counted);
    }
}

/// The model hears what every app can do, and sees the one that's open. Finding that
/// out runs them, so with many requests at once some wait a little.
#[test]
fn asking_is_paid_for() {
    // As slow as an app may be, and as large as so many can be on this disk.
    // They only are once there's a file, so that saving them is quick.
    let code = &format!("{}//{}", "const c = 'Σ'.repeat(100000); for (let i = 0; i < (read('slow') ? 14 : 1); i++) 'a'.localeCompare(c); const actions = {a: {about: 'does it', run() { return 1 }}}; function view() { return ['x'] }", "x".repeat(10_000));
    let mut d = Desk::with(&[("a.js", code)], 131_072);
    while d.rt.state().views.len() < MANY {
        let n = d.rt.state().views.len();
        d.step(json!((n..MANY.min(n + 8)).map(|n| json!({"do": "view.save", "name": format!("v{n}"), "file": "a.js"})).collect::<Vec<_>>()));
    }
    d.step(json!([{"do": "view.open", "name": "v1"}, {"do": "file.write", "path": "slow", "content": "yes"}]));
    for _ in 0..7 {
        d.rt.submit(1000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
    }
    // Then nothing is known of any app.
    let Desk { rt, call, .. } = d;
    let mut disk = rt.into_device();
    disk.power_cycle();
    let mut rt = Runtime::open(disk, 2000, &[]).ok().unwrap().0;
    rt.network(2000, Some("10.0.0.7".into())).unwrap();
    let mut d = Desk { rt, call, cost: (0, 0), counted: 0 };
    let mut asked = vec![];
    for _ in 0..16 {
        asked.extend(d.timed(|rt| rt.pump(200_000).unwrap()));
    }
    println!("{} ms, {} steps", d.cost.0, d.counted);
    // One more app may be looked at than there is room for, but not all of them.
    assert!(d.counted > MAX_WORK && d.counted < MAX_WORK + 5_000_000, "{}", d.counted);
    assert!(asked.len() >= 7, "{} requests", asked.len());
    for a in &asked {
        assert_eq!(a.request["actions"].as_object().unwrap().len(), MANY);
        assert_eq!(a.request["actions"]["v3"]["a"], "does it");
        assert!(a.request["open_app"]["code"].is_string());
    }
}

/// However much apps have to do, the model is asked, what apps wait for ends, and each
/// app gets its turn.
#[test]
fn busy_apps_hold_nobody_up() {
    let code = "let state = {n: 0, t: 0}; function burn() { const most = read('slow') ? 150000 : 1; for (let i = 0; i < most; i++) {} }\nburn(); function event() { burn(); state.n++ } let every = 60000; function tick() { burn(); state.t++ } function view() { return ['x'] }";
    let mut d = Desk::new(&[("a.js", code)]);
    while d.rt.state().views.len() < 36 {
        let n = d.rt.state().views.len();
        d.step(json!((n..36.min(n + 8)).map(|n| json!({"do": "view.save", "name": format!("v{n:02}"), "file": "a.js"})).collect::<Vec<_>>()));
    }
    d.rt.submit(1000, Actor::User, Command::FileWrite { path: "slow".into(), content: "yes".into() }).unwrap();
    let ended = || EffectResult::Ok(json!({"say": "ok", "commands": [], "done": true}).to_string());
    d.rt.effect_done(1000, d.call.id, ended()).unwrap();
    let mut now = 200_000;
    let vars = |d: &Desk, k: &str| d.rt.state().views.values().map(|v| v.vars["state"][k].as_u64().unwrap()).collect::<Vec<_>>();
    let before = (vars(&d, "n"), vars(&d, "t"));
    let (mut waits, mut busy, mut asked) = (vec![], 0, None);
    // Nobody answers this one, so it has to be given up, and tried again.
    let web = json!({"do": "web.request", "url": "https://x.test/"});
    d.rt.submit(now, Actor::User, fos_json::from_value(web).unwrap()).unwrap();
    let (mut started, mut ended_after) = (None, None);
    for n in 0..22 {
        now += 12_000;
        // Always something new to hear.
        d.timed(|rt| rt.submit(now, Actor::User, Command::FileWrite { path: "x".into(), content: n.to_string() }).unwrap());
        if n % 8 == 3 {
            d.rt.submit(now, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
            asked = Some(n);
        }
        let starts = d.timed(|rt| rt.pump(now).unwrap());
        busy += (d.rt.worked() > MAX_WORK) as u32;
        if let Some(since) = started.filter(|_| ended_after.is_none()) {
            let over = !d.rt.state().effects.values().any(|e| matches!((&e.kind, &e.state), (EffectKind::Web(_), EffectState::Running { .. })));
            ended_after = over.then_some(now - since);
        }
        for s in starts {
            if matches!(s.kind, EffectKind::Web(_)) {
                started = started.or(Some(now));
                continue;
            }
            if let Some(n0) = asked.take() {
                waits.push(n - n0);
            }
            d.rt.effect_done(now, s.id, ended()).unwrap();
        }
    }
    println!("{waits:?}, {busy} busy, the web gave up after {ended_after:?} ms");
    assert!(ended_after.is_some_and(|ms| ms <= 120_000 + 3 * 12_000), "{ended_after:?}");
    assert!(busy > 15, "only {busy} were busy");
    assert!(waits.len() == 3 && waits.iter().all(|w| *w < 5), "{waits:?}");
    for (what, before) in [("n", before.0), ("t", before.1)] {
        let now = vars(&d, what);
        println!("{what}: {now:?}");
        assert!(now.iter().zip(&before).all(|(now, before)| now > before), "{what}: {now:?} {before:?}");
    }
}

/// An app may read a file as it starts, so what it can do changes with the file.
#[test]
fn files_change_what_apps_can_do() {
    let code = "const w = read('w').split(' '); let state = {n: 0}; const actions = {look: {about: 'has ' + w[0], run() { return w[0] }}}; function event() { state.n++ } function view() { return ['x'] }";
    let mut d = Desk::new(&[("w", "one two")]);
    d.step(json!([{"do": "view.save", "name": "R", "code": code}]));
    assert_eq!(d.call.request["actions"]["R"]["look"], "has one");
    d.step(json!([{"do": "file.write", "path": "w", "content": "three"}]));
    assert_eq!(d.call.request["actions"]["R"]["look"], "has three");
    d.step(json!([{"do": "file.delete", "path": "w"}]));
    assert!(d.call.request["actions"]["R"].is_null());
    // It wasn't there when the machine started, and then it was.
    let mut rt = d.restart();
    rt.pump(2000).unwrap();
    let heard = |rt: &Runtime<SimDisk>| rt.state().views["R"].vars["state"]["n"].as_u64().unwrap();
    let before = heard(&rt);
    rt.submit(2000, Actor::User, Command::FileWrite { path: "w".into(), content: "four".into() }).unwrap();
    rt.pump(2000).unwrap();
    assert!(heard(&rt) > before);
}

/// As slow as an app may be to start, with as much code as fits many times.
fn slow_to_start(rest: &str) -> String {
    format!("const c = 'Σ'.repeat(100000); for (let i = 0; i < 14; i++) 'a'.localeCompare(c); {rest}//{}", "x".repeat(200_000))
}

/// What an app reads before anything else is the same everywhere in it, also if it runs
/// in the step in which the file changes.
#[test]
fn constants_follow_a_file() {
    let code = "const w = read('w'); const k = {v: read('w')}; let state = {n: 0}; const actions = {look: {about: 'looks', run() { state.n++; return w + ' ' + k.v }}}; function view() { return ['x'] }";
    let mut d = Desk::new(&[("w", "one")]);
    d.step(json!([{"do": "view.save", "name": "R", "code": code}]));
    let look = |d: &mut Desk, w: &str| {
        let write = json!({"do": "file.write", "path": "w", "content": w});
        d.step(json!([write, {"do": "app.run", "name": "R", "action": "look"}]))[1]["result"].to_string()
    };
    for w in ["two", "three"] {
        let got = look(&mut d, w);
        assert!(got.contains(&format!("{w} {w}")), "{got}");
    }
    // Also if something else happened to it just before.
    d.step(json!([
        {"do": "app.set", "name": "R", "values": {"state.n": 7}},
        {"do": "file.write", "path": "w", "content": "four"},
        {"do": "app.run", "name": "R", "action": "look"},
    ]));
    let got = look(&mut d, "five");
    assert!(got.contains("five five"), "{got}");
    d.step(json!([{"do": "file.erase", "path": "w"}]));
    assert!(!d.rt.state().views["R"].vars.to_string().contains("four"), "{}", d.rt.state().views["R"].vars);
}

/// How often an app ticks may be in a file.
#[test]
fn ticks_follow_a_file() {
    let code = "const every = Number(read('every')); let state = {n: 0}; function tick() { state.n++ } function view() { return ['x'] }";
    let mut d = Desk::new(&[("every", "86400000")]);
    d.step(json!([{"do": "view.save", "name": "R", "code": code}, {"do": "view.open", "name": "R"}]));
    d.rt.pump(2000).unwrap();
    d.rt.submit(2000, Actor::User, Command::FileWrite { path: "every".into(), content: "1000".into() }).unwrap();
    for n in 0..10 {
        d.rt.pump(4000 + n * 1000).unwrap();
    }
    let ticks = d.rt.state().views["R"].vars["state"]["n"].as_u64().unwrap();
    assert!(ticks >= 8, "{ticks}");
}

/// What an app says of itself is asked for again after words were erased, also when
/// there are too many apps to ask all of them before the model has to know.
#[test]
fn erased_words_leave_what_apps_can_do() {
    let code = slow_to_start("const actions = {look: {about: 'has ' + read('diary') + read('w'), run() { return 1 }}}");
    let mut d = Desk::with(&[("diary", "secret words"), ("a.js", &code)], 131_072);
    d.save_many("R", 32);
    assert_eq!(d.call.request["actions"]["R31"]["look"], "has secret wordsnull");
    d.rt.effect_done(1000, d.call.id, EffectResult::Ok(json!({"say": "ok", "commands": [], "done": true}).to_string())).unwrap();
    // All of them have to be asked again, and nobody did when the words are erased.
    d.rt.submit(2000, Actor::User, Command::FileWrite { path: "w".into(), content: "x".into() }).unwrap();
    d.rt.submit(2000, Actor::User, Command::FileErase { path: "diary".into() }).unwrap();
    d.rt.submit(2000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
    let asked = (0..2).find_map(|_| d.timed(|rt| rt.pump(2000).unwrap()).pop()).unwrap();
    let actions = asked.request["actions"].to_string();
    assert!(actions.contains("has null") && !actions.contains("secret words"), "{actions}");
}

/// Apps that need files to start are looked at again when those change. However often
/// that is, the model is asked, and the others hear what happens.
#[test]
fn changing_files_hold_nobody_up() {
    let code = slow_to_start("const actions = {a: {about: 'does it', run() { return files().length }}}; files(); function view() { return ['x'] }");
    let mut d = Desk::with(&[("a.js", &code)], 131_072);
    d.save_many("v", 28);
    d.step(json!([{"do": "view.save", "name": "z", "code": "let state = {n: 0}; function event() { state.n++ } function view() { return ['x'] }"}]));
    let heard = |d: &Desk| d.rt.state().views["z"].vars["state"]["n"].as_u64().unwrap();
    let ended = || EffectResult::Ok(json!({"say": "ok", "commands": [], "done": true}).to_string());
    d.rt.effect_done(1000, d.call.id, ended()).unwrap();
    let (before, mut asked, mut busy, mut calls) = (heard(&d), 0, 0, 0);
    for n in 0..4 {
        d.rt.submit(2000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
        for i in 0..5 {
            // One that is new each time, and one that changes.
            d.timed(|rt| rt.submit(2000, Actor::User, Command::FileWrite { path: "w".into(), content: format!("{n} {i}") }).unwrap());
            calls += 1;
            let starts = d.timed(|rt| rt.pump(2000).unwrap());
            busy += (d.rt.worked() > MAX_WORK) as u32;
            if let Some(s) = starts.first() {
                // What it says may be old, but it isn't missing.
                let actions = s.request["actions"].as_object().unwrap();
                assert!(actions.len() == 28 && actions.values().all(|a| a["a"] == "does it"), "{actions:?}");
                d.rt.effect_done(2000, s.id, ended()).unwrap();
                asked += 1;
                break;
            }
        }
    }
    println!("asked {asked} times in {calls} calls, {busy} of them busy, z heard {}", heard(&d) - before);
    assert!(asked == 4 && busy >= 4, "asked {asked} times, busy {busy} times");
    assert!(heard(&d) >= before + 2, "{} {before}", heard(&d));
}

/// A box without a label is called by the text in it. That can be megabytes, for each box.
#[test]
fn large_boxes_have_short_names() {
    let code = "const t = 'x'.repeat(3900); function view() { let all = []; for (let i = 0; i < 120; i++) all.push(t); let box = {type: 'box', children: all}; for (let i = 0; i < 10; i++) box = {type: 'box', action: () => 1, children: [box]}; return box }";
    let mut d = Desk::new(&[]);
    let saved = d.step(json!([{"do": "view.save", "name": "R", "code": code}, {"do": "view.open", "name": "R"}]));
    let app = &d.call.request["open_app"];
    assert_eq!(app["buttons"].as_array().map(Vec::len), Some(10), "{saved:?}");
    assert!(app.to_string().len() < 10_000, "{} bytes", app.to_string().len());
    println!("{:?}", d.cost);
    assert!(d.cost.1 < 60, "{:?}", d.cost);
}

/// Whatever happens to apps between two calls, so that nothing is known of them any more,
/// the model is asked, and the app on the screen ticks.
#[test]
fn apps_that_come_back_hold_nobody_up() {
    let code = slow_to_start("let state = {n: 0}; const actions = {a: {about: 'does it', run() { state.n++ }}}; function view() { return ['x'] }");
    let code = code.replace("i < 14", "i < (read('slow') ? 14 : 1)");
    let mut d = Desk::with(&[("a.js", &code)], 131_072);
    d.step(json!([
        {"do": "view.save", "name": "z", "code": "let state = {n: 0}; let every = 1000; function tick() { state.n++ } function view() { return ['x'] }"},
        {"do": "view.open", "name": "z"},
    ]));
    let without = d.rt.state().events;
    for n in (0..28).step_by(4) {
        d.step(json!((n..n + 4).map(|n| json!({"do": "view.save", "name": format!("v{n:02}"), "file": "a.js"})).collect::<Vec<_>>()));
    }
    d.rt.submit(1000, Actor::User, Command::FileWrite { path: "slow".into(), content: "yes".into() }).unwrap();
    let with = d.rt.state().events;
    let ended = || EffectResult::Ok(json!({"say": "ok", "commands": [], "done": true}).to_string());
    d.rt.effect_done(1000, d.call.id, ended()).unwrap();
    let ticks = |d: &Desk| d.rt.state().views["z"].vars["state"]["n"].as_u64().unwrap();
    let (mut now, mut waits, mut unknown, mut ticked) = (10_000, vec![], 0, 0);
    // One request, and as many as there can be.
    for many in [1, 8] {
        for _ in 0..many {
            d.rt.submit(now, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
        }
        for n in 0..5 {
            now += 2000;
            for event in [without, with] {
                let done = d.timed(|rt| rt.submit(now, Actor::User, fos_json::from_value(json!({"do": "rewind", "event": event})).unwrap()).unwrap());
                assert!(matches!(done, Outcome::Done(_)), "{done:?}");
            }
            assert!(d.rt.state().views.len() > 28);
            // Going back undoes its ticks too.
            let before = ticks(&d);
            let starts = d.timed(|rt| rt.pump(now).unwrap());
            ticked += (ticks(&d) > before) as u32;
            for s in starts {
                let actions = s.request["actions"].as_object().unwrap();
                assert_eq!(actions.len(), 28);
                unknown += actions.values().filter(|a| a.is_string()).count();
                waits.push(n);
                d.rt.effect_done(now, s.id, ended()).unwrap();
            }
        }
    }
    println!("waits {waits:?}, {unknown} not known, ticked {ticked} times");
    assert!(waits.len() == 9 && waits.iter().all(|w| *w <= 2), "{waits:?}");
    assert!(unknown > 0 && ticked > 2, "{unknown} not known, ticked {ticked} times");
}

/// One command can change thousands of files. Next to large apps that takes no longer.
#[test]
fn many_files_change_at_once() {
    let large = format!("function view() {{ return ['x'] }} //{}", "x".repeat(200_000));
    let mut d = Desk::with(&[("a.js", &large)], 131_072);
    d.save_many("v", 28);
    let start = d.rt.state().events;
    for n in 0..3000 {
        d.rt.submit(1000, Actor::User, Command::FileWrite { path: format!("f{n}"), content: "x".into() }).unwrap();
    }
    let end = d.rt.state().events;
    let back = |n: u64| json!({"do": "rewind", "event": n});
    d.step(json!([back(start)]));
    assert_eq!(d.rt.state().files.len(), 1);
    let (there, _) = (d.cost, d.step(json!([back(end), back(start), back(end)])));
    println!("{there:?}, then {:?} with {} files", d.cost, d.rt.state().files.len());
    assert!(d.rt.state().files.len() > 3000);
    assert!(there.0.max(d.cost.0) < 1000, "{there:?} {:?}", d.cost);
}

/// When many apps hear of the same thing, they don't all do their work at once.
#[test]
fn apps_take_turns() {
    let code = "let state = {n: 0}; function slow() { for (let i = 0; i < 150000; i++) {} }\nslow(); function event() { slow(); state.n++ } function view() { return ['x'] }";
    let mut d = Desk::new(&[("a.js", code)]);
    for _ in 0..8 {
        let n = d.rt.state().views.len();
        d.step(json!((n..n + 4).map(|n| json!({"do": "view.save", "name": format!("v{n}"), "file": "a.js"})).collect::<Vec<_>>()));
    }
    let mut rt = d.restart();
    rt.pump(2000).unwrap();
    let ran = |rt: &Runtime<SimDisk>| rt.state().views.values().map(|v| v.vars["state"]["n"].as_u64().unwrap()).collect::<Vec<_>>();
    let before = ran(&rt);
    rt.submit(2000, Actor::User, Command::FileWrite { path: "x".into(), content: "x".into() }).unwrap();
    let mut most = rt.worked();
    for _ in 0..20 {
        rt.pump(2000).unwrap();
        most = most.max(rt.worked());
    }
    println!("{most} steps");
    // One more may run than there is room for, but not all of them.
    assert!(most > MAX_WORK && most < MAX_WORK + 5_000_000);
    assert!(ran(&rt).iter().zip(&before).all(|(now, before)| now > before), "{:?} {before:?}", ran(&rt));
}

/// With more large apps than stay in memory, there is still nothing to do when nothing
/// happens. The kernel asks a few hundred times a second.
#[test]
fn large_apps_rest() {
    let code = format!("function f() {{ {} }} function view() {{ return ['x'] }}", "f(1, 'a', 2);".repeat(8_000));
    let mut d = Desk::new(&[("big.js", &code)]);
    for n in 0..4 {
        d.step(json!((0..3).map(|i| json!({"do": "view.save", "name": format!("v{n}{i}"), "file": "big.js"})).collect::<Vec<_>>()));
    }
    assert_eq!(d.rt.state().views.len(), 12);
    let mut rt = d.restart();
    rt.submit(2000, Actor::User, Command::FileWrite { path: "x".into(), content: "x".into() }).unwrap();
    // The first time they are all read.
    rt.pump(2000).unwrap();
    let start = worked();
    (0..100).for_each(|n| drop(rt.pump(2000 + n).unwrap()));
    let each = (worked() - start) / 100_000;
    assert!(each < 1000, "{each} µs");
}

/// Apps stay in memory once they were read, but never too many large ones.
#[test]
fn large_apps_leave_room() {
    // One letter of this takes more room than any other once it's read.
    for (n, dense) in [";", "{let [,,,,,,,,,,,,,,,,,,,,a] = [];}", "0,", "a => a;", "({a});", "f(f);", "`${0}`;", "{;}", "{}"].iter().enumerate() {
        let many = dense.repeat(200_000 / dense.len());
        let many = if *dense == "0," { format!("({many}0)") } else { many };
        let code = format!("function f() {{ return\n{many} }} function event() {{}} function view() {{ return ['x'] }}");
        let mut d = Desk::new(&[("big.js", &code)]);
        let save = |n: usize| json!({"do": "view.save", "name": format!("v{n}"), "file": "big.js"});
        let mut rt = match n {
            0 => {
                d.step(json!([save(1), save(2), save(3), save(4)]));
                d.step(json!([save(5), save(6), save(7), save(8)]));
                d.restart()
            }
            _ => {
                let saved = d.step(json!([save(1), save(2)]));
                assert_eq!(d.rt.state().views.len(), 2, "{dense}: {saved:?}");
                d.rt
            }
        };
        // All of them hear of it.
        let most = used(|| {
            rt.submit(2000, Actor::User, Command::FileWrite { path: "x".into(), content: "x".into() }).unwrap();
            rt.pump(2000).unwrap();
        });
        println!("{dense} {most} MB");
        assert!(most < 130, "{dense} {most} MB");
    }
}

#[test]
fn scripts_in_one_step_are_limited() {
    let said = Desk::new(&[]).step(json!(vec![json!({"do": "run", "code": "while (true) {}"}); 32]));
    let said = |n: usize| said[n]["result"].as_str().unwrap().to_string();
    assert!(said(0).contains("too long"), "{}", said(0));
    assert!(said(31).contains("too much at once"), "{}", said(31));
}

/// Nor does it write more than the log can hold, or a small disk's memory.
#[test]
fn no_step_writes_too_much() {
    let mut d = Desk::new(&[]);
    let code = "const a = 'a'.repeat(1000000), b = 'b'.repeat(1000000); for (let i = 0; i < 14; i++) os({do: 'file.write', path: 'f', content: i % 2 ? a : b})";
    let said = d.step(json!(vec![json!({"do": "run", "code": code}); 4]));
    let refused = |n: usize| said[n]["result"].as_str().unwrap().contains("too much at once");
    assert!(!refused(0) && !refused(1) && refused(2) && refused(3) && d.file("f").len() == 1_000_000, "{said:?}");
    assert!(d.cost.1 < 200, "{} MB", d.cost.1);
    let seen = d.step(json!([{"do": "file.write", "path": "g", "content": "g"}]));
    assert!(!seen[0]["result"].as_str().unwrap().contains("rejected"), "{seen:?}");
    assert_eq!(&*d.restart().state().files["g"].content, "g");
}

/// Code that was put together from files can't quietly miss one.
#[test]
fn a_copy_of_put_together_code_takes_no_new_imports() {
    let mut d = Desk::new(&[("m.js", "import {a} from './l.js'; function view() { return [a] }"), ("l.js", "export const a = 1"), ("n.js", "export const b = 2")]);
    d.step(json!([{"do": "view.save", "name": "X", "file": "m.js"}, {"do": "view.read", "name": "X", "save": "copy.js"}]));
    assert!(!d.give(json!({"do": "view.save", "name": "X", "file": "copy.js"})).contains("rejected"));
    d.give(json!({"do": "file.edit", "path": "copy.js", "old": "import {a}", "new": "import {b} from './n.js'; import {a}"}));
    assert!(d.give(json!({"do": "view.save", "name": "X", "file": "copy.js"})).contains("can't import another"));
}

#[test]
fn actions_can_be_tried_out() {
    let mut d = Desk::new(&[]);
    let code = "let n = 2; const actions = {times: {about: 'n times. with: {by}', run(w) { n *= w.by; return {n} }}}";
    let said = d.give(json!({"do": "app.try", "code": code, "inputs": [{"action": "times", "with": {"by": 3}}, {"action": "no"}]}));
    assert!(said.contains(r#"It answers {"n":6}"#) && said.contains("has no action no"), "{said}");
}

/// Files may be larger than one record of the log's history, and still come back.
#[test]
fn a_large_file_has_a_past() {
    let big: String = (0..).map(|n| format!("{n} ")).scan(0, |all, s| { *all += s.len(); (*all <= LARGE).then_some(s) }).collect();
    let mut d = Desk::new(&[("big", &big)]);
    assert!(big.len() > LARGE - 10);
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

/// A draft finds what the code found, because both are in the same folder.
#[test]
fn a_draft_imports_the_same_files() {
    let mut d = Desk::new(&[("apps/lib.js", "export const a = 1")]);
    d.give(json!({"do": "view.save", "name": "X", "code": "import {a} from './lib.js'; function view() { return [a + b] }"}));
    let said = d.step(json!([{"do": "file.edit", "path": "apps/X.js", "old": " + b", "new": ""}, {"do": "view.save", "name": "X", "file": "apps/X.js"}]));
    assert!(d.rt.state().views.contains_key("X"), "{said:?}");
}

/// A disk from before there were commands next to results still opens.
#[test]
fn old_results_are_still_read() {
    let old = json!({"prompt": "p", "steps": 1, "feedback": ["a contains:\nx"]});
    let t: Turn = fos_json::from_value(old).unwrap();
    assert_eq!((t.feedback[0].text.as_str(), t.feedback[0].did.as_str(), t.gone), ("a contains:\nx", "", 0));
    let now: Turn = fos_json::from_value(fos_json::to_value(&t)).unwrap();
    assert_eq!(now, t);
    let event = r#"{"at": 1, "by": {"agent": {"turn": 1}}, "event": "turn_feedback", "turn": 1, "text": "x"}"#;
    assert!(fos_json::from_str::<Event>(event).is_ok());
}
