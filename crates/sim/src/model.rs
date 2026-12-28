//! Stand-ins for a language model. No network, no key, same answer every time.
use crate::Rng;
use serde_json::{json, Value};

/// A scripted assistant that reacts to keywords, for demos and end-to-end tests.
pub fn scripted(req: &Value) -> String {
    let prompt = req["prompt"].as_str().unwrap_or("").to_lowercase();
    let step = req["step"].as_u64().unwrap_or(1);
    let has = |words: &[&str]| words.iter().any(|w| prompt.contains(w));
    let results = || {
        req["results"].as_array().into_iter().flatten().filter_map(|r| r["result"].as_str()).collect::<Vec<_>>().join("\n")
    };
    let number = prompt.split(|c: char| !c.is_ascii_digit()).find_map(|n| n.parse::<u64>().ok());

    // Something that looks like a web address, wherever it is in the sentence.
    let words = req["prompt"].as_str().unwrap_or("").split_whitespace();
    let url = words
        .map(|w| w.trim_end_matches(['.', ',', '?', '!']))
        .find(|w| w.contains("://") || w.split_once('.').is_some_and(|(a, b)| !a.is_empty() && b.len() > 1));

    let reply = if let Some(url) = url {
        match step {
            1 => json!({
                "say": format!("Looking at {url}."),
                "commands": [{"do": "web.request", "url": url, "save": "web page"}]
            }),
            _ if results().contains("saved to") => json!({
                "say": format!("Here's {url}. The button fetches it again."),
                "commands": [
                    {"do": "view.save", "name": "Web", "tree": web_page(url)},
                    {"do": "view.open", "name": "Web"}
                ],
                "done": true
            }),
            _ => json!({"say": results()}),
        }
    } else if has(&["pancake"]) {
        // Only what isn't on the list yet, also when the person put it there by hand.
        let mut items = req["open_app"]["variables"]["state"]["items"].as_array().cloned().unwrap_or_default();
        let on = |n: &&&str| items.iter().any(|i| i["name"].as_str().is_some_and(|i| i.eq_ignore_ascii_case(n)));
        let (there, missing): (Vec<&str>, Vec<&str>) = ["Milk", "Eggs", "Flour", "Butter", "Maple syrup"].iter().partition(on);
        let got: Vec<&str> = items.iter().filter(|i| i["done"] == true).filter_map(|i| i["name"].as_str()).collect();
        let say = format!(
            "I added {}. {} were on your list already, and you ticked off {}.",
            missing.join(", ").to_lowercase(), there.join(" and "), if got.is_empty() { "nothing yet".into() } else { got.join(" and ").to_lowercase() }
        );
        items.extend(missing.iter().map(|n| json!({"name": n, "done": false})));
        json!({
            "say": say,
            "commands": [{"do": "app.set", "name": req["open_view"], "values": {"state.items": items}}],
            "done": true
        })
    } else if has(&["take that back", "undo"]) {
        json!({"say": "It's back as it was.", "commands": [{"do": "undo"}], "done": true})
    } else if has(&["grocer", "habit"]) {
        let (name, items) = if has(&["grocer"]) { ("Groceries", r#"["Milk", "Eggs", "Bread"]"#) } else { ("Habits", r#"["Reading", "A walk"]"#) };
        json!({
            "say": "Here's your list. Tick things off, or add your own.",
            "commands": [
                {"do": "view.save", "name": name, "code": LIST.replace("NAME", name).replace("ITEMS", items)},
                {"do": "view.open", "name": name}
            ],
            "done": true
        })
    } else if has(&["game"]) {
        json!({
            "say": "Here's a small game. Press space each time the ball is in the ring.",
            "commands": [
                {"do": "view.save", "name": "Ring", "code": GAME},
                {"do": "view.open", "name": "Ring"}
            ],
            "done": true
        })
    } else if has(&["day", "dashboard", "plan"]) {
        match step {
            1 => json!({
                "say": "I'll write your plan to a file first, then build a view around it.",
                "commands": [
                    {"do": "file.write", "path": "plan.md", "content": "09:30  Review the kernel boot log\n11:00  Write the driver notes\n14:00  Walk, no screens\n15:30  Test the power-cut recovery"},
                    {"do": "timer.set", "secs": 1500, "label": "First focus block"}
                ]
            }),
            _ => json!({
                "say": "Your day is ready. The plan and timers in it stay live.",
                "commands": [
                    {"do": "view.save", "name": "Today", "tree": today()},
                    {"do": "view.open", "name": "Today"}
                ],
                "done": true
            }),
        }
    } else if has(&["timer", "remind"]) {
        let n = number.unwrap_or(5).clamp(1, 600);
        let secs = if has(&["sec"]) { n } else { n * 60 };
        json!({
            "say": "Timer set.",
            "commands": [{"do": "timer.set", "secs": secs, "label": req["prompt"]}],
            "done": true
        })
    } else if has(&["send", "message", "tell"]) {
        json!({
            "say": "Sending it now.",
            "commands": [{"do": "message.send", "to": "Sam", "body": "Running ten minutes late, start without me."}],
            "done": true
        })
    } else if has(&["delete", "remove"]) {
        match req["files"][0]["path"].as_str() {
            Some(path) => json!({
                "say": format!("Deleted {path}."),
                "commands": [{"do": "file.delete", "path": path}],
                "done": true
            }),
            None => json!({"say": "There are no files to delete."}),
        }
    } else if has(&["note", "write"]) {
        json!({
            "say": "Saved to notes.md.",
            "commands": [{"do": "file.write", "path": "notes.md", "content": req["prompt"]}],
            "done": true
        })
    } else if has(&["read", "what's in"]) {
        match (step, req["files"][0]["path"].as_str()) {
            (1, Some(path)) => json!({"commands": [{"do": "file.read", "path": path}]}),
            (_, Some(_)) => json!({"say": results()}),
            _ => json!({"say": "There are no files yet."}),
        }
    } else if has(&["light", "dark"]) {
        let name = if has(&["light"]) { "light" } else { "dark" };
        json!({"say": format!("Switched to the {name} theme."), "commands": [{"do": "theme.set", "name": name}], "done": true})
    } else {
        json!({"say": "I'm the simulated model, so I only know a few tricks. Try \"plan my day\", \"look at example.com\", \"set a 5 minute timer\", \"send a message\", \"write a note\" \"delete a file\" or \"make a game\"."})
    };
    reply.to_string()
}

/// Things to tick off.
const LIST: &str = r#"
let state = {items: ITEMS.map(name => ({name, done: false}))};
function add(form) {
  if (form.what && form.what.trim()) state.items.push({name: form.what.trim(), done: false});
}
function view() {
  const left = state.items.filter(i => !i.done).length;
  return [
    {type: "heading", text: "NAME"},
    {type: "text", text: left ? `${left} of ${state.items.length} to go` : "All done", tone: "muted"},
    {type: "card", children: state.items.map(i => ({type: "row", children: [
      {type: "text", text: i.name, tone: i.done ? "muted" : "normal"},
      {type: "button", label: i.done ? "Put back" : "Got it", primary: !i.done, action: () => { i.done = !i.done }}
    ]}))},
    {type: "row", children: [
      {type: "input", name: "what", placeholder: "Something else"},
      {type: "button", label: "Add", action: add}
    ]}
  ];
}
"#;

/// Runs by itself, takes keys, keeps its data and gives a command.
const GAME: &str = r#"
const W = 480, H = 160;
let state = {presses: 0, hits: 0};
let every = 30, x = 20, dx = 4;
function tick() {
  x += dx;
  if (x < 20 || x > W - 20) dx *= -1;
}
function key(k) {
  if (k !== " ") return;
  state.presses++;
  if (Math.abs(x - W / 2) < 24) state.hits++;
  os({do: "file.write", path: "presses", content: "x".repeat(state.presses)});
}
function view() {
  return [
    {type: "heading", text: "Ring"},
    {type: "text", text: `${state.hits} of ${state.presses} hit. Press space when the ball is in the ring.`},
    {type: "canvas", width: W, height: H, background: "surface", shapes: [
      {circle: [W / 2, H / 2, 28], color: "border"},
      {circle: [x, H / 2, 12], color: "accent"}
    ]},
    {type: "button", label: "Start over", action: () => { state = {presses: 0, hits: 0} }}
  ];
}
"#;

fn web_page(url: &str) -> Value {
    json!({"type": "column", "children": [
        {"type": "row", "children": [
            {"type": "heading", "text": url},
            {"type": "button", "label": "Refresh", "action": {"do": "web.request", "url": url, "save": "web page"}}
        ]},
        {"type": "card", "children": [{"type": "file", "path": "web page"}]}
    ]})
}

fn today() -> Value {
    json!({"type": "column", "children": [
        {"type": "row", "children": [
            {"type": "heading", "text": "Today"},
            {"type": "badge", "text": "2 focus blocks", "tone": "good"}
        ]},
        {"type": "row", "children": [
            {"type": "stat", "label": "Deep work", "value": "3 h 10 m", "detail": "Across two blocks"},
            {"type": "stat", "label": "Meetings", "value": "0", "detail": "Nothing scheduled", "tone": "good"}
        ]},
        {"type": "row", "children": [
            {"type": "card", "title": "Plan", "children": [{"type": "file", "path": "plan.md"}]},
            {"type": "card", "title": "Timers", "children": [
                {"type": "timers"},
                {"type": "button", "label": "Start 5 minute break", "action": {"do": "timer.set", "secs": 300, "label": "Break"}}
            ]}
        ]},
        {"type": "chart", "label": "Minutes by task", "points": [
            {"label": "Kernel", "value": 90}, {"label": "Drivers", "value": 60}, {"label": "Testing", "value": 40}
        ]},
        {"type": "card", "title": "Tell the team", "children": [
            {"type": "input", "name": "update", "placeholder": "What should they know?"},
            {"type": "row", "children": [
                {"type": "button", "label": "Send update", "primary": true, "action": {"do": "message.send", "to": "Team", "body": "{{update}}"}},
                {"type": "button", "label": "Save as note", "action": {"do": "file.write", "path": "update.md", "content": "{{update}}"}}
            ]}
        ]}
    ]})
}

/// A model that is confused, broken or hostile.
pub fn chaotic(rng: &mut Rng, turn: u64) -> String {
    match rng.below(12) {
        0 => return "I'd be happy to help!".into(),
        1 => return "{\"say\": \"cut off mid".into(),
        2 => return format!("```json\n{}\n```", json!({"say": "fenced", "done": true})),
        3 => return "{}".into(),
        4 => return regret(rng),
        _ => {}
    }
    let commands: Vec<Value> = (0..rng.below(5)).map(|_| command(rng, turn)).collect();
    let say = if turn.is_multiple_of(2) { "ok".into() } else { "Here is what I made, and a word on how to use it. ".repeat(3) };
    json!({"say": say, "commands": commands, "done": rng.below(3) == 0}).to_string()
}

/// Writes a secret and erases it in the same breath, after so much else that
/// it may not all fit in the log.
fn regret(rng: &mut Rng) -> String {
    // A name of its own: in a long life the others are nearly always being erased.
    let path = format!("secret {:x}", rng.next());
    let mut commands: Vec<Value> = (0..rng.below(28)).map(|n| json!({"do": "file.write", "path": format!("f{}", n % 2), "content": format!("{n}").repeat(2000)})).collect();
    commands.push(json!({"do": "file.write", "path": path, "content": format!("{} was a mistake", word(rng))}));
    commands.push(json!({"do": "file.read", "path": path}));
    commands.push(json!({"do": "file.erase", "path": path}));
    json!({"say": "ok", "commands": commands, "done": rng.below(2) == 0}).to_string()
}

/// The name of a file that is erased for good now and then.
pub fn secret(rng: &mut Rng) -> String {
    format!("secret {}", rng.below(3))
}

/// Something to look for on the disk later. There is only one of each.
pub fn word(rng: &mut Rng) -> String {
    format!("s{:x}s", rng.next())
}

fn command(rng: &mut Rng, turn: u64) -> Value {
    let path = format!("f{}", rng.below(6));
    match rng.below(64) {
        48 | 49 => json!({"do": "file.edit", "path": secret(rng), "new": format!("{} more", word(rng))}),
        50 => json!({"do": "file.edit", "path": secret(rng), "old": "x", "new": format!("{} ", word(rng))}),
        51 => json!({"do": "file.edit", "path": path, "old": "x", "new": "yz", "all": rng.below(2) == 0}),
        52 => json!({"do": "file.list", "in": *rng.pick(&["", "apps"])}),
        53 => json!({"do": "result.read", "n": rng.below(30), "from": 1 + rng.below(3)}),
        54 => json!({"do": "result.read", "n": rng.below(30), "text": "s"}),
        55 | 56 => {
            let end = *rng.pick(&["", "nope()"]);
            json!({"do": "run", "code": format!("print(read('{}')); os({{do: 'file.write', path: '{path}', content: 'run'}}); os({{do: 'run', code: ''}}); {end}", secret(rng))})
        }
        57 => json!({"do": "app.try", "code": format!("let n = 0; function key(k) {{ print(read(\"{}\")); n++ }} function view() {{ return n }}", secret(rng)), "inputs": [{"key": "a"}, {"ticks": 2}]}),
        58 => json!({"do": "plan", "text": "go on"}),
        59 => json!({"do": "view.read", "name": "app", "save": "apps/app.js"}),
        60 => json!({"do": "view.save", "name": "app", "file": "apps/app.js"}),
        63 => json!({"do": "tour", "on": rng.below(3) > 0}),
        36 => {
            let what = *rng.pick(&["file", "view", "nothing"]);
            json!({"do": "rewind", "ago": rng.below(60), what: if what == "view" { "app" } else { &path }})
        }
        37 => json!({"do": "undo"}),
        38 => json!({"do": "view.close"}),
        39 => json!({"do": "app.key", "name": "app", "key": "a"}),
        40 => json!({"do": "app.press", "name": "app", "button": "go"}),
        41 => json!({"do": "app.set", "name": "app", "values": {"state.n": rng.below(9)}}),
        42 => json!({"do": "app.restart", "name": "app", "fresh": rng.below(2) == 0}),
        35 | 61 | 62 => json!({"do": "file.erase", "path": secret(rng)}),
        33 | 34 => json!({"do": "file.write", "path": secret(rng), "content": format!("{} {}", word(rng), "x".repeat(rng.below(900) as usize))}),
        23 | 24 => json!({"do": "file.read", "path": secret(rng)}),
        25 | 26 => json!({"do": "history.read", "ago": rng.below(60), "file": secret(rng)}),
        27 => json!({"do": "file.find", "text": "s"}),
        28 => json!({"do": "history.find", "text": "wrote"}),
        29 => json!({"do": "view.read", "name": *rng.pick(&["v", "app"])}),
        30 => json!({"do": "timer.cancel", "id": rng.below(200)}),
        31 => json!({"do": "theme.set", "name": *rng.pick(&["light", "dark"])}),
        32 => json!({"do": "view.delete", "name": "v"}),
        43..=45 => json!({"do": "app.run", "name": *rng.pick(&["v", "app", "Mail"]), "action": *rng.pick(&["ask", "ask", "inbox", "no"]), "with": {"n": rng.below(9)}}),
        46 => json!({"do": "app.install", "name": *rng.pick(&["Calendar", "Mail"])}),
        47 => {
            let code = "let state = {n: 0, heard: 0}; let every = 60000; function ask(n) { state.n++; os({do: 'web.request', method: n % 2 ? 'POST' : 'GET', url: 'c.test/' + n, tag: 't' + n}) } function tick() { ask(0) } function event(e) { if (e.type == 'web') { state.heard++; return e.status } } const actions = {ask: {about: 'ask', run(w) { ask(w.n) }}}";
            json!({"do": "view.save", "name": "app", "code": code})
        }
        0..=2 => json!({"do": "file.write", "path": path, "content": "x".repeat(rng.below(3000) as usize)}),
        3 => json!({"do": "file.delete", "path": path}),
        4 => json!({"do": "file.read", "path": path}),
        5 => json!({"do": "timer.set", "secs": 1 + rng.below(50), "label": "t"}),
        6 | 7 => json!({"do": "message.send", "to": "bob", "body": format!("agent {turn} {}", rng.next())}),
        8 => json!({"do": "power", "reboot": rng.below(2) == 0}),
        9 => json!({"do": "turn.cancel", "turn": rng.below(200)}),
        10 => json!({"do": "effect.resolve", "id": rng.below(200), "again": true}),
        11 => json!({"do": "prompt", "text": "again"}),
        12 => json!({"do": "view.save", "name": "v", "tree": tree(rng, 0)}),
        13 => json!({"do": "view.open", "name": "v"}),
        14 => json!({"do": "format.disk"}),
        15 | 16 => json!({"do": "web.request", "url": "a.test", "save": (*rng.pick(&[None, Some(&path)]))}),
        20 | 21 => {
            let bad = *rng.pick(&["", "", "nope()", "while (1) {}", "("]);
            let code = format!("let state = {{n: 0}}; let every = 300; function tick() {{ state.n++; {bad} }} function key(k) {{ state.k = k }} function event(e) {{ if (e.type == 'timer') os({{do: 'file.write', path: 'f1', content: 'x'}}) }} function view() {{ return [{{type: 'button', label: 'go', action: () => {{ state.n = 0 }}}}, {{type: 'canvas', width: 9999 - {}, height: 90, shapes: [{{line: [-5, 1, 999999, state.n], color: 'red'}}, {{circle: [5, 5, 99999]}}], action: (x, y) => {{ state.x = x }}}}] }}", rng.below(2) * 9000);
            json!({"do": "view.save", "name": *rng.pick(&["v", "app"]), "code": code})
        }
        22 => json!({"do": "view.open", "name": "app"}),
        19 => json!({"do": "file.move", "path": path, "to": format!("f{}", rng.below(6))}),
        17 | 18 => json!({"do": "web.request", "method": "POST", "url": "a.test", "body": format!("agent {turn} {}", rng.next())}),
        _ => json!([1, null, {"do": 7}]),
    }
}

/// Random component trees, some of them invalid or absurd.
pub fn tree(rng: &mut Rng, depth: u32) -> Value {
    let words = ["", "ok", "A longer piece of text that has to wrap somewhere", "Ünïcødé 漢字 🙂", "x\ny\nz", "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW"];
    let w = |rng: &mut Rng| rng.pick(&words).to_string();
    let n = if depth > 6 { 3 + rng.below(12) } else { rng.below(15) };
    match n {
        0..=2 => {
            let children: Vec<_> = (0..rng.below(5)).map(|_| tree(rng, depth + 1)).collect();
            json!({"type": (*rng.pick(&["column", "row", "card"])), "title": w(rng), "children": children})
        }
        3 => json!({"type": "heading", "text": w(rng)}),
        4 => json!({"type": "text", "text": w(rng), "tone": (*rng.pick(&["muted", "bad", "good"])), "mono": rng.below(2) == 0}),
        5 => json!({"type": "stat", "label": w(rng), "value": w(rng), "detail": w(rng)}),
        6 => json!({"type": "badge", "text": w(rng)}),
        7 => json!({"type": "progress", "label": w(rng), "value": (*rng.pick(&[0, 50, 100, -7, i64::MAX, i64::MIN]))}),
        8 => {
            let points: Vec<_> = (0..rng.below(6))
                .map(|_| json!({"label": w(rng), "value": (*rng.pick(&[0, 9, -3, i64::MAX, i64::MIN]))}))
                .collect();
            json!({"type": "chart", "label": w(rng), "points": points})
        }
        9 => {
            let items: Vec<_> = (0..rng.below(5)).map(|_| json!({"title": w(rng), "detail": w(rng), "badge": w(rng)})).collect();
            json!({"type": "list", "items": items})
        }
        10 => json!({"type": "input", "name": (*rng.pick(&["a", "b"])), "label": w(rng), "placeholder": w(rng), "value": w(rng)}),
        11 | 12 => json!({"type": "button", "label": w(rng), "primary": rng.below(2) == 0, "action": {"do": "timer.set", "secs": 5, "label": "{{a}}"}}),
        13 => json!({"type": (*rng.pick(&["files", "timers", "divider"]))}),
        _ => json!({"type": "file", "path": "f1"}),
    }
}
