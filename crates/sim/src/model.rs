//! Stand-ins for a language model. No network, no key, same answer every time.
use crate::Rng;
use fos_json::{json, Value};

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
/// it may not all fit in the log. With less than ten large files it always does.
fn regret(rng: &mut Rng) -> String {
    // A name of its own: in a long life the others are nearly always being erased.
    let path = format!("secret {:x}", rng.next());
    let mut commands: Vec<Value> = (0..10 + rng.below(18)).map(|n| json!({"do": "file.write", "path": format!("f{}", n % 2), "content": format!("{n}").repeat(2000)})).collect();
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
    match rng.below(71) {
        48 | 49 => json!({"do": "file.edit", "path": secret(rng), "new": format!("{} more", word(rng))}),
        50 => json!({"do": "file.edit", "path": secret(rng), "old": "x", "new": format!("{} ", word(rng))}),
        51 => json!({"do": "file.edit", "path": path, "old": "x", "new": "yz", "all": rng.below(2) == 0}),
        52 => json!({"do": "file.list", "path": *rng.pick(&["", "apps"])}),
        53 => json!({"do": "result.read", "n": rng.below(30), "from": rng.below(3) * 9}),
        54 => json!({"do": "result.read", "n": rng.below(30), "text": "s"}),
        55 | 56 => {
            let end = *rng.pick(&["", "nope()"]);
            json!({"do": "run", "code": format!("print(read('{}')); os({{do: 'file.write', path: '{path}', content: 'run'}}); os({{do: 'run', code: ''}}); {end}", secret(rng))})
        }
        57 => json!({"do": "app.try", "code": format!("let n = 0; function key(k) {{ print(read(\"{}\")); n++ }} function view() {{ return n }}", secret(rng)), "inputs": [{"key": "a"}, {"ticks": 2}]}),
        58 => json!({"do": "plan", "text": "go on"}),
        59 => json!({"do": "view.read", "name": "app", "save": "apps/app.js"}),
        60 => json!({"do": "view.save", "name": "app", "file": "apps/app.js"}),
        69 | 70 => json!({"do": "map.move", "name": *rng.pick(&["v", "app"]), "center": [rng.below(95), rng.below(180)], "zoom": rng.below(21)}),
        63 => match rng.below(9) {
            8 => json!({"do": "system.update"}),
            6 => json!({"do": "timer.find", "text": "T"}),
            7 => json!({"do": "budget.set", "dollars": rng.below(4) as f64 / 10.0}),
            0 => json!({"do": "account.skip", "account": "google"}),
            1 => json!({"do": "notice", "text": format!("Look at {path}")}),
            n => json!({"do": "tour", "on": n % 3 > 0}),
        },
        // What was sent stays on the disk, so it's not all of the word. The site gives back the rest.
        67 | 68 => json!({"do": "run", "code": format!("const w = (read('{}') || '').split(' ')[0]; os({{do: 'web.request', url: 'd.test/' + (w[0] == 's' ? w.slice(1) : 'nothing')}})", secret(rng))}),
        64 => json!({"do": "file.edit", "path": secret(rng), "old": " ", "new": format!(" {} ", rng.below(9))}),
        65 => json!({"do": "file.find", "path": secret(rng), "text": "s"}),
        66 => json!({"do": "file.read", "path": secret(rng), "from": rng.below(9), "length": 900}),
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
        29 => json!({"do": "view.read", "name": *rng.pick(&["v", "app"]), "from": rng.below(2) * 40}),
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
        13 if rng.below(2) == 0 => json!({"do": "layout.set", "layout": {(*rng.pick(&["row", "column"])): [*rng.pick(&["v", "app"]), *rng.pick(&[None, Some("v")])]}, "focus": *rng.pick(&["v", "", "app"])}),
        13 => json!({"do": "view.open", "name": "v"}),
        14 => json!({"do": "format.disk"}),
        15 | 16 => json!({"do": "web.request", "url": "a.test", "save": (*rng.pick(&[None, Some(&path)]))}),
        20 | 21 => {
            let bad = *rng.pick(&["", "", "nope()", "while (1) {}", "("]);
            let code = format!("let state = {{n: 0}}; let every = 300; function tick() {{ state.n++; {bad} }} function key(k) {{ state.k = k }} function event(e) {{ if (e.type == 'timer') os({{do: 'file.write', path: 'f1', content: 'x'}}) }} function view() {{ return [{{type: 'button', label: 'go', action: () => {{ state.n = 0 }}}}, {{type: 'canvas', width: 9999 - {}, height: 90, shapes: [{{line: [-5, 1, 999999, state.n], color: 'red'}}, {{circle: [5, 5, 99999]}}], action: (x, y) => {{ state.x = x }}}}, {{type: 'map', center: [48.86, 2.35 + state.n % 2], action: (lat, lon) => {{ state.x = lat }}}}] }}", rng.below(2) * 9000);
            json!({"do": "view.save", "name": *rng.pick(&["v", "app"]), "code": code})
        }
        22 => json!({"do": "view.open", "name": "app"}),
        19 => json!({"do": "file.move", "path": path, "to": format!("f{}", rng.below(6))}),
        17 | 18 => json!({"do": "web.request", "method": "POST", "url": "a.test", "body": format!("agent {turn} {}", rng.next())}),
        _ => json!([1, null, {"do": 7}]),
    }
}

/// A map with anything on it, at places that may not be there.
fn map(rng: &mut Rng, w: &dyn Fn(&mut Rng) -> String) -> Value {
    fn at(rng: &mut Rng) -> [f64; 2] {
        // Some are at the edges of the world, and few are outside of it.
        let odd = if rng.below(20) == 0 { 91.0 } else { 1e-300 };
        [*rng.pick(&[0.0, 48.85, 48.86, -33.9, 90.0, -90.0, 85.06, odd]), *rng.pick(&[0.0, 2.35, 2.36, 151.2, 180.0, -180.0, 179.9999])]
    }
    let action = json!({"do": "timer.set", "secs": 5, "label": "x"});
    let markers: Vec<_> = (0..rng.below(6)).map(|_| json!({"at": at(rng), "label": format!("{}!", w(rng)), "icon": *rng.pick(&["", "house"]), "color": *rng.pick(&["", "red", "blue/20"]), "action": if rng.below(2) == 0 { action.clone() } else { Value::Null }})).collect();
    let shapes: Vec<_> = (0..rng.below(4)).map(|_| match rng.below(2) {
        0 => json!({"path": (0..2 + rng.below(9)).map(|_| at(rng)).collect::<Vec<_>>(), "color": "blue/50", "width": *rng.pick(&[None, Some(0.0), Some(4.5), Some(100.0)])}),
        _ => { let [lat, lon] = at(rng); json!({"circle": [lat, lon, *rng.pick(&[0.0, 500.0, 2e7])], "color": "good/30"}) }
    }).collect();
    let mut m = json!({"type": "map", "markers": markers, "shapes": shapes});
    if rng.below(2) == 0 {
        m["center"] = json!(at(rng));
    }
    if rng.below(2) == 0 {
        m["zoom"] = json!(*rng.pick(&[0.0, 1.5, 14.0, 20.0]));
    }
    if rng.below(2) == 0 {
        m["action"] = action;
    }
    m
}

/// A page with a box that scrolls both ways, full of things to press and type in,
/// and with more below it. With a foot, it's also read from its end, and has more at its side.
pub fn scrolling(foot: bool) -> Value {
    let row = |r: usize| json!({"type": "row", "children": (0..12).map(|c| match (r + c) % 3 {
        0 => json!({"type": "input", "name": format!("i{r}-{c}"), "width": 150}),
        _ => json!({"type": "box", "width": 150, "height": 60, "fill": "card", "label": "Go", "action": {"do": "timer.set", "secs": 5, "label": "x"}}),
    }).collect::<Vec<_>>()});
    let mut page = json!({"type": "box", "children": [
        {"type": "box", "scroll": 2000, "height": 500, "children": (0..12).map(row).collect::<Vec<_>>()},
        {"type": "map", "height": 200, "center": [48.86, 2.35], "markers": [{"at": [48.86, 2.35], "label": "Here", "action": {"do": "timer.set", "secs": 5, "label": "x"}}]},
        {"type": "box", "height": 2000, "fill": "card"},
    ]});
    if foot {
        page["follow"] = json!("talk");
        page["children"].as_array_mut().unwrap().insert(0, json!({"type": "box", "side": true, "children": (0..30).map(|n| json!({"type": "row", "children": [
            {"type": "icon", "name": "sun", "spin": n % 9 == 0},
            {"type": "box", "width": 90, "height": 40, "fill": "card", "label": "Go", "action": {"do": "timer.set", "secs": 5, "label": "x"}}, {"type": "input", "name": format!("s{n}"), "width": 90},
        ]})).collect::<Vec<_>>()}));
        page["children"].as_array_mut().unwrap().extend([
            json!({"type": "markdown", "text": "Some `code`:\n\n```diff\n@@ -1 +1 @@\n-old\n+new\n```"}),
            json!({"type": "box", "foot": true, "gap": 8, "pad": 8, "fill": "surface", "children": [
                {"type": "input", "name": "text", "lines": 6, "send": true},
                {"type": "button", "label": "Send", "primary": true, "action": {"do": "timer.set", "secs": 5, "label": "{{text}}"}}
            ]}),
        ]);
    }
    page
}

/// Random component trees, some of them invalid or absurd.
pub fn tree(rng: &mut Rng, depth: u32) -> Value {
    let words = ["", "ok", "A longer piece of text that has to wrap somewhere", "Ünïcødé 漢字 🙂", "x\ny\nz", "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW"];
    let w = |rng: &mut Rng| rng.pick(&words).to_string();
    // What everything is made of comes half of the time.
    if rng.below(2) == 0 {
        return primitive(rng, depth, &w);
    }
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

/// What Markdown is made of.
const MARKS: [&str; 24] = ["*", "**", "_", "`", "```", "```diff\n@@ -1 +1 @@\n", "```rust\n", "\n", "\n\n", " ", "- ", "- [x] ", "9999. ", "> ", "|", "\n|-|-|\n", "[", "](", ")", "\\", "~~", "# ", "\n---\n", "\t"];

/// A primitive with any of its properties, most of which make no sense together.
fn primitive(rng: &mut Rng, depth: u32, w: &dyn Fn(&mut Rng) -> String) -> Value {
    fn any(rng: &mut Rng, of: &[Value]) -> Value {
        rng.pick(of).clone()
    }
    let sizes = [json!(0), json!(1), json!(40), json!(500), json!(1e18), json!("50%"), json!("100%"), json!("fill"), json!("3fr"), json!("fit")];
    let places = [json!(0), json!(30), json!(99999), json!("70%"), json!("start"), json!("center"), json!("end"), json!("stretch")];
    let cells = [json!(1), json!(3), json!([2, 3]), json!([1, 7]), json!([400, 400]), json!(0)];
    let tracks = [json!(1), json!(7), json!(400), json!([40, "fill", "fit"]), json!({"count": 24, "size": 20}), json!({"min": 100}), json!(["20%", "2fr"])];
    let colors = [json!("accent"), json!("card"), json!("blue/20"), json!("#ffffff"), json!("red"), json!("")];
    let mut n = match rng.below(if depth > 9 { 5 } else { 10 }) {
        4 => {
            let text: String = (0..rng.below(20)).map(|_| if rng.below(3) == 0 { w(rng) } else { rng.pick(&MARKS).to_string() }).collect();
            json!({"type": "markdown", "text": text, "mark": (*rng.pick(&["", "a", "piece of", "漢"]))})
        }
        0 | 1 => json!({"type": "text", "text": w(rng), "size": rng.below(80), "align": (*rng.pick(&["start", "center", "end"])), "lines": rng.below(3), "color": any(rng, &colors)}),
        2 => json!({"type": "text", "spans": [w(rng), {"text": w(rng), "bold": true, "color": "red"}, {"text": w(rng), "mono": true}], "strike": true}),
        3 => match rng.below(5) {
            4 => {
                // One bad address spoils the whole page, so there are few.
                let bad = (rng.below(20) == 0).then(|| *rng.pick(&["", "http://a.test/x", "https://a b", "file:///x"]));
                let mut p = json!({"type": "picture", "src": bad.map_or_else(|| format!("https://a.test/{}", rng.below(9)), String::from), "label": w(rng)});
                if rng.below(2) == 0 {
                    p["action"] = json!({"do": "timer.set", "secs": 5, "label": "x"});
                }
                p
            }
            2 => map(rng, w),
            0 => json!({"type": "icon", "name": (*rng.pick(&["check", "sun"])), "size": rng.below(200), "spin": rng.below(2) == 0}),
            1 => json!({"type": "input", "name": "c", "label": w(rng), "value": w(rng), "lines": rng.below(5), "send": rng.below(2) == 0, "focus": rng.below(3) == 0}),
            _ => {
                let mut shapes = vec![
                    json!({"text": w(rng), "at": [rng.below(900), 9]}), json!({"text": w(rng), "at": [rng.below(900), 9]}),
                    json!({"path": [[0, 0], [rng.below(900), 50], [i32::MAX, i32::MIN]], "width": rng.below(9), "color": "blue/50"}),
                    json!({"arc": [50, 50, rng.below(5000), rng.next() as i32, rng.next() as i32], "width": rng.below(30)}),
                ];
                // Sometimes far too many.
                if rng.below(4) == 0 {
                    shapes.resize(rng.below(3000) as usize, json!({"arc": [400, 400, 4000, 0, 360], "width": 400}));
                }
                json!({"type": "canvas", "width": 1 + rng.below(900), "height": 1 + rng.below(300), "stretch": rng.below(2) == 0, "wide": rng.below(3) == 0, "shapes": shapes})
            }
        },
        _ => {
            let children: Vec<_> = (0..rng.below(6)).map(|_| tree(rng, depth + 1)).collect();
            let mut f = json!({"type": "box", "children": children, "flow": (*rng.pick(&["column", "row", "wrap", "grid", "layers"]))});
            for (key, all) in [("columns", &tracks[..]), ("rows", &tracks), ("fill", &colors), ("border", &colors), ("color", &colors), ("gap", &[json!(8), json!(4000), json!([2, 20])]),
                ("pad", &[json!(12), json!(4000), json!([4, 8]), json!([0, 1, 2, 3])]), ("radius", &[json!(8), json!(i32::MAX)]), ("ratio", &[json!([1, 1]), json!([16, 9]), json!([0, -5])]),
                ("align", &[json!("start"), json!("center"), json!("end"), json!("stretch"), json!("baseline")]), ("justify", &[json!("center"), json!("between"), json!("end")]),
                ("action", &[json!({"do": "timer.set", "secs": 5, "label": "x"})]), ("label", &[json!("Go")]), ("scroll", &[json!(true), json!(500), json!(1e18), json!(-1)]), ("foot", &[json!(true)]), ("side", &[json!(true)]), ("follow", &[json!("one"), json!("")])] {
                if rng.below(4) == 0 {
                    f[key] = any(rng, all);
                }
            }
            if rng.below(8) == 0 {
                f["fill"] = json!(["#0000ff", "accent/30"]);
            }
            f
        }
    };
    for (key, all) in [("width", &sizes[..]), ("height", &sizes), ("min", &sizes), ("max", &sizes), ("x", &places), ("y", &places), ("col", &cells), ("row", &cells)] {
        if rng.below(6) == 0 && n["type"] != "canvas" {
            n[key] = any(rng, all);
        }
    }
    n
}
