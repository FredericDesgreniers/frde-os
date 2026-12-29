//! The screen: hostile component trees, random input, and the agent on top.
use fos_harness::*;
use fos_json::json;
use fos_shell::*;
use fos_sim::{disk::SimDisk, model, Rng};
use fos_ui::*;
use std::collections::BTreeMap;

const W: i32 = 1280;
const H: i32 = 800;
const STATUS: Status = Status { durable: true, saying: None, asks: false };

fn runtime() -> Runtime<SimDisk> {
    runtime_on(1024)
}
fn runtime_on(blocks: u64) -> Runtime<SimDisk> {
    let disk = Runtime::format(SimDisk::new(blocks, 1), 1).unwrap();
    let mut rt = Runtime::open(disk, 1000, fos_sim::EXTENSIONS).ok().unwrap().0;
    rt.network(1000, Some("10.0.0.7".into())).unwrap();
    rt
}

/// Trees from a model: whatever passes validation must lay out and draw inside its area.
fn fuzz_trees(seeds: std::ops::Range<u64>) {
    let mut fonts = Fonts::new();
    let state = State::default();
    let area = Rect::new(37, 41, 0, 300);
    let (mut drawn, mut hidden) = (0, 0);
    for seed in seeds {
        let mut rng = Rng::new(seed);
        let Ok(node) = fos_json::from_value::<Node>(model::tree(&mut rng, 0)) else { continue };
        if node.validate(&mut |_| Ok(())).is_err() {
            continue;
        }
        let area = Rect { w: *rng.pick(&[1, 60, 272, 333, 900]), ..area };
        let focus = Some((rng.below(4) as usize, Selection { anchor: rng.below(9) as usize, caret: rng.below(99) as usize }));
        let mut scrolled = BTreeMap::from([(0, (rng.below(300) as i32, rng.below(300) as i32))]);
        let scene = layout_scrolled(&node, (area.w, area.h), &mut fonts, &Theme::DARK, &Live(&state, 0), &BTreeMap::new(), focus, &scrolled);
        // Whatever is on the page is said, also if there is no room for it.
        let plain = |s: &str| s.split_whitespace().collect::<String>();
        let says = plain(&scene.says.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" "));
        // But for what is at its side, which needs room for both.
        let mut said = node.clone();
        if node.beside(9999) && scene.side.is_none() {
            match &mut said {
                Node::Frame(f) => drop(f.children.remove(0)),
                Node::Column { children } => drop(children.remove(0)),
                _ => {}
            }
        }
        said.walk(&mut |n| {
            let all: Vec<&str> = match n {
                Node::Text(t) => t.spans.iter().map(|s| s.text.as_str()).chain([t.text.as_str()]).collect(),
                Node::Heading { text } | Node::Badge { text, .. } => vec![text],
                // Its marks are shown as what they mean, and `markdown.rs` tests that.
                Node::Markdown { .. } => vec![],
                Node::Button { label, .. } => vec![label],
                Node::Input { label, value, placeholder, .. } => vec![label, if value.is_empty() { placeholder } else { value }],
                Node::Icon(i) => vec![&i.name],
                Node::Frame(f) if !f.action.is_null() => vec![&f.label],
                // What is far off its edge isn't on it.
                Node::Map(_) => vec![],
                Node::Picture(p) => vec![p.called()],
                Node::Canvas { shapes, .. } => shapes.iter().filter_map(|s| s.text.as_deref()).collect(),
                Node::Card { title, .. } => vec![title],
                Node::Stat { label, value, detail, .. } => vec![label, value, detail],
                Node::Progress { label, .. } => vec![label],
                Node::Chart { label, points } => points.iter().map(|p| p.label.as_str()).chain([label.as_str()]).collect(),
                Node::List { items } => items.iter().flat_map(|i| [i.title.as_str(), &i.detail, &i.badge]).collect(),
                // A box says what is in it, and the system's own lists come from its state.
                Node::Frame(_) | Node::Column { .. } | Node::Row { .. } | Node::Divider | Node::Files | Node::Timers | Node::File { .. } => vec![],
            };
            all.into_iter().for_each(|text| assert!(says.contains(&plain(text)), "seed {seed}, {} wide: {text:?} isn't in {says}", area.w));
        });
        let mut points = 0;
        for op in &scene.ops {
            if let Op::Group { ops, .. } = op {
                points += ops.iter().map(|o| if let Op::Shape { outlines, .. } = o { outlines.iter().map(Vec::len).sum() } else { 0 }).sum::<usize>();
            }
        }
        assert!(points <= 45 * MAX_POINTS, "seed {seed}: {points} points to draw");
        for (i, h) in scene.hits.iter().enumerate() {
            if let Some((n, r)) = h.inside.filter(|_| h.rect.is_empty()) {
                // It's further on in a box that scrolls, and comes into sight there.
                scrolled.insert(n, (r.x, r.y));
                let there = layout_scrolled(&node, (area.w, area.h), &mut fonts, &Theme::DARK, &Live(&state, 0), &BTreeMap::new(), focus, &scrolled);
                assert!(!there.hits[i].rect.is_empty(), "seed {seed}: can't be scrolled into sight: {:?}", there.hits[i]);
                hidden += 1;
                continue;
            }
            assert!(h.rect.w > 0 && h.rect.h > 0 && h.rect.x >= 0, "seed {seed}: control can't be used");
            assert!(area.w < 60 || h.rect.x + h.rect.w <= area.w, "seed {seed}: control off the side");
            assert!(h.rect.y + h.rect.h <= scene.height, "seed {seed}: control unreachable by scrolling: {:?} of {} in {}", h.rect, scene.height, fos_json::to_string(&node));
        }
        let mut px = vec![0xdead_beefu32; 1000 * 400];
        let mut c = Canvas::new(&mut px, 1000, 400, 1000);
        scene.draw(&mut c, &mut fonts, area, rng.below(500) as i32);
        for (i, p) in px.iter().enumerate() {
            if !area.contains(i as i32 % 1000, i as i32 / 1000) {
                assert_eq!(*p, 0xdead_beef, "seed {seed}: drew outside its area");
            }
        }
        // A picture of the past has nothing to press, whatever is in it.
        let mut picture = node;
        picture.still();
        let scene = layout(&picture, area.w, &mut fonts, &Theme::DARK, &Live(&state, 0), &BTreeMap::new(), None);
        assert!(scene.hits.is_empty(), "seed {seed}: something in a picture can be used");
        drawn += 1;
    }
    assert!(drawn > 500, "only {drawn} trees were valid");
    assert!(hidden > 5, "only {hidden} controls had to be scrolled to");
}
#[test] fn fuzz_trees_a() { fuzz_trees(0..2500) }
#[test] fn fuzz_trees_b() { fuzz_trees(2500..5000) }
#[test] fn fuzz_trees_c() { fuzz_trees(5000..7500) }

/// A small page can't ask for the same large file so often that the memory is full.
#[test]
fn live_data_shares_the_room_of_a_page() {
    let mut rt = runtime();
    let left_out = |rt: &Runtime<SimDisk>, times: usize| {
        let page = fos_json::json!({"type": "column", "children": vec![fos_json::json!({"type": "file", "path": "long"}); times]});
        let node: Node = fos_json::from_value(page).unwrap();
        node.validate(&mut |_| Ok(())).unwrap();
        let scene = layout(&node, 900, &mut Fonts::new(), &Theme::DARK, &Live(rt.state(), 0), &BTreeMap::new(), None);
        scene.says.iter().filter(|s| s.text.contains("There's too much")).count()
    };
    rt.submit(1000, Actor::User, Command::FileWrite { path: "long".into(), content: "word ".repeat(10_000) }).unwrap();
    // Of 50 KB each, 11 are more than 512 KB.
    assert_eq!((left_out(&rt, 5), left_out(&rt, 100)), (0, 89));
}

/// The start of a number still says something, unlike one that is gone or off the side.
#[test]
fn a_long_number_in_a_chart_is_cut() {
    let state = State::default();
    let chart = fos_json::json!({"type": "chart", "label": "Sum", "points": [{"label": "A", "value": 1234567890123456789i64}]});
    let node: Node = fos_json::from_value(chart).unwrap();
    let scene = layout(&node, 130, &mut Fonts::new(), &Theme::DARK, &Live(&state, 0), &BTreeMap::new(), None);
    let number = scene.ops.iter().find_map(|o| match o {
        Op::Text { rect, text, .. } if text.starts_with("12") => Some((rect, text)),
        _ => None,
    });
    let (rect, text) = number.expect("it shows");
    assert!(text.ends_with('…') && rect.x + rect.w <= 130, "{text} in {rect:?}");
}

/// A few letters could otherwise ask for more memory than there is.
#[test]
fn arcs_are_counted() {
    let arcs = |n: usize| fos_json::json!({"type": "canvas", "width": 800, "height": 800, "shapes": vec![fos_json::json!({"arc": [400, 400, 4000, 0, 360], "width": 400}); n]});
    let check = |v: fos_json::Value| fos_json::from_value::<Node>(v).unwrap().validate(&mut |_| Ok(()));
    assert_eq!(check(arcs(100)), Ok(()));
    assert!(check(arcs(4000)).unwrap_err().0.contains("points together"));
    // Also not a few in each of many.
    assert!(check(fos_json::json!({"type": "box", "children": vec![arcs(50); 10]})).is_err());
}

/// Raw junk from a model must be rejected or handled, never crash.
#[test]
fn fuzz_replies() {
    let mut installed = 0;
    for seed in 0..3000 {
        let mut rng = Rng::new(seed);
        let mut text = model::chaotic(&mut rng, 1).into_bytes();
        for _ in 0..rng.below(4) {
            let i = rng.below(text.len() as u64 + 1) as usize;
            if i < text.len() { text[i] = rng.next() as u8 }
        }
        let mut rt = runtime();
        rt.submit(1000, Actor::User, Command::Prompt { text: "x".into() }).unwrap();
        let id = rt.pump(1000).unwrap()[0].id;
        rt.effect_done(1000, id, EffectResult::Ok(String::from_utf8_lossy(&text).into())).unwrap();
        assert!(rt.state().files.len() <= 6);
        installed += fos_sim::EXTENSIONS.iter().filter(|e| rt.state().views.contains_key(e.name)).count();
    }
    assert!(installed > 10, "only {installed} extensions were installed");
}

/// In six parts at once, because it takes long.
fn random_input(seeds: std::ops::Range<u64>, scrolls: bool) {
    let part = (seeds.end - seeds.start).div_ceil(6);
    let (mut partial, mut past, mut moved) = (0, 0, 0);
    std::thread::scope(|s| {
        let from = seeds.clone().step_by(part as usize);
        let parts: Vec<_> = from.map(|n| s.spawn(move || random_inputs(n..(n + part).min(seeds.end), scrolls))).collect();
        for p in parts {
            let (a, b, c) = p.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
            (partial, past, moved) = (partial + a, past + b, moved + c);
        }
    });
    if scrolls {
        assert!(moved > 20, "a box was only scrolled {moved} times");
        return;
    }
    assert!(partial > 500, "only {partial} partial frames");
    assert!(past > 10, "only {past} clicks in the past");
}

/// With `scrolls`, it begins on a page with a box that scrolls, and comes back to it. Returns how many
/// frames were partial, how many clicks were in the past, and how often a box was scrolled.
fn random_inputs(seeds: std::ops::Range<u64>, scrolls: bool) -> (u32, u32, u32) {
    let mut fonts = Fonts::new();
    let mut px = vec![0u32; (W * H) as usize];
    let (mut partial, mut past, mut moved) = (0, 0, 0);
    let (mut w, mut h) = (W, H);
    for seed in seeds {
        let mut rng = Rng::new(seed);
        // With room for the largest extension, and for what happens beside it.
        let mut rt = runtime_on(2048);
        let mut now = 1000;
        // The model seldom gets to install one, so some runs start with it on screen.
        if let Some(e) = fos_sim::EXTENSIONS.get(rng.below(6) as usize) {
            for c in [Command::AppInstall { name: e.name.into() }, Command::ViewOpen { name: e.name.into(), screen: None }] {
                assert!(matches!(rt.submit(now, Actor::User, c).unwrap(), Outcome::Done(_)));
            }
        }
        if scrolls {
            let tree = fos_json::from_value(model::scrolling(seed % 2 == 1)).unwrap();
            for c in [Command::ViewSave { name: "Box".into(), tree: Some(tree), code: None, file: None }, Command::ViewOpen { name: "Box".into(), screen: None }] {
                assert!(matches!(rt.submit(now, Actor::User, c).unwrap(), Outcome::Done(_)));
            }
        }
        let mut shell = Shell::new(rt.state());
        // Some screens have twice as many pixels.
        let n = if seed % 20 == 5 { 2 } else { 1 };
        px = vec![0; (w * h * n * n) as usize];
        for _ in 0..120 {
            now += rng.below(900);
            match rng.below(6) {
                0 => shell.wheel(-1, -1, 0, rng.below(4000) as i32 - 2000),
                1 if !scrolls => shell.pan(rng.below(W as u64) as i32, rng.below(H as u64) as i32, rng.below(400) as i32 - 200, rng.below(4000) as i32 - 2000),
                1 => {
                    // Back to it, as what happens here soon leads elsewhere.
                    shell.key(Key::Esc, rt.state());
                    rt.submit(now, Actor::User, Command::ViewOpen { name: "Box".into(), screen: None }).unwrap();
                    shell.glide(1000);
                    let mut inputs = |s: &mut Shell, px: &mut [u32]| {
                        s.draw(rt.state(), now, STATUS, &mut Canvas::sharp(px, w, h, (w * n) as usize, n), &mut fonts);
                        s.texts().iter().map(|r| r.x).collect::<Vec<_>>()
                    };
                    let before = inputs(&mut shell, &mut px);
                    let mut far = |n: u64| { let n = rng.below(2 * n) as i32 - n as i32; *rng.pick(&[n, n, n, i32::MIN, i32::MAX]) };
                    let (dx, dy) = (far(200), far(2000));
                    shell.pan(rng.below(W as u64) as i32, rng.below(H as u64) as i32, dx, 0);
                    // Only a box takes the inputs along sideways.
                    moved += (before != inputs(&mut shell, &mut px)) as u32;
                    shell.wheel(rng.below(W as u64) as i32, rng.below(H as u64) as i32, dx, dy);
                    shell.fling(rng.below(W as u64) as i32, rng.below(H as u64) as i32, dy, dx);
                }
                _ => {}
            }
            if rng.below(8) == 0 {
                shell.cover(rng.below(400) as i32);
            }
            shell.glide(rng.below(200));
            match shell.left(rt.state()) {
                Some(Intent::User(c)) => drop(rt.submit(now, Actor::User, c).unwrap()),
                Some(Intent::View { name, action }) => drop(rt.submit_raw(0, now, &name, &action).unwrap()),
                None => {}
            }
            // More hands than one, in no order that makes sense.
            let (x, y) = (rng.below(W as u64) as i32, rng.below(H as u64) as i32);
            let handled = match rng.below(24) {
                0 => shell.down(x, y, rt.state()),
                1 => shell.up(x, y, rt.state()),
                2 => { shell.finger(Some((x, y))); None }
                3 => { shell.finger(None); None }
                4 => shell.back(),
                5 => {
                    let words = shell.read();
                    let n = rng.below(words.len() as u64 + 1) as usize;
                    words.get(n).and_then(|w| shell.choose(n, &w.key, rt.state()))
                }
                _ => None,
            };
            match handled {
                Some(Intent::User(c)) => drop(rt.submit(now, Actor::User, c).unwrap()),
                Some(Intent::View { name, action }) => drop(rt.submit_raw(0, now, &name, &action).unwrap()),
                None => {}
            }
            if rng.below(3) == 0 {
                shell.drag(rng.below(W as u64) as i32, rng.below(H as u64) as i32);
            }
            let intent = if rng.below(3) == 0 {
                past += shell.moment().is_some() as u32;
                shell.click(rng.below(W as u64) as i32, rng.below(H as u64) as i32, rt.state())
            } else {
                let key = *rng.pick(&[
                    Key::Char('/'), Key::Char('é'), Key::Char(' '), Key::Enter, Key::Backspace, Key::Tab, Key::Tab,
                    Key::BackTab, Key::Esc, Key::Up, Key::Down, Key::PageDown, Key::F(1), Key::F(2), Key::F(3),
                    Key::F(4), Key::Left, Key::Right, Key::Agent, Key::Edit(Edit::All), Key::Edit(Edit::Cut),
                    Key::Edit(Edit::Copy), Key::Edit(Edit::Paste), Key::Edit(Edit::Select(To::WordLeft)),
                    Key::Edit(Edit::Select(To::Right)), Key::Edit(Edit::Erase(To::WordRight)), Key::Edit(Edit::Move(To::Start)),
                ]);
                shell.key(key, rt.state())
            };
            match intent {
                Some(Intent::User(c)) => drop(rt.submit(now, Actor::User, c).unwrap()),
                Some(Intent::View { name, action }) => drop(rt.submit_raw(0, now, &name, &action).unwrap()),
                None => {}
            }
            for s in rt.pump(now).unwrap() {
                if let EffectKind::Model { turn } = s.kind {
                    rt.effect_done(now, s.id, EffectResult::Ok(model::chaotic(&mut rng, turn))).unwrap();
                }
            }
            shell.recall(&mut rt);
            // Drawing only what is new must look like drawing everything.
            for moving in 0..if rng.below(4) == 0 { 4 } else { 0 } {
                if moving == 0 && rng.below(4) == 0 {
                    // Sometimes a phone.
                    w = if rng.below(2) == 0 { 320 + rng.below(120) as i32 } else { W - rng.below(300) as i32 };
                    h = H - rng.below(300) as i32;
                    px = vec![0; (w * h * n * n) as usize];
                }
                let before = px.clone();
                let mut c = Canvas::sharp(&mut px, w, h, (w * n) as usize, n);
                let r = if moving == 0 {
                    shell.draw(rt.state(), now, STATUS, &mut c, &mut fonts)
                } else if shell.glide(*rng.pick(&[10, 60, 600])) {
                    // Sometimes long enough for a page to have come in, which takes most of the screen until then.
                    shell.draw_moved(rt.state(), &mut c, &mut fonts)
                } else {
                    break;
                };
                partial += (r[0].w * r[0].h < w * h / 2) as u32;
                // By whole rows, because it's millions of pixels.
                let wide = (w * n) as usize;
                let same = |(y, (new, old)): (usize, (&[u32], &[u32]))| {
                    let mut old = old.to_vec();
                    for r in r.iter().filter(|r| (r.y..r.y + r.h).contains(&(y as i32 / n))) {
                        let from = (r.x * n).clamp(0, w * n) as usize;
                        let to = ((r.x + r.w) * n).clamp(from as i32, w * n) as usize;
                        old[from..to].copy_from_slice(&new[from..to]);
                    }
                    new == old
                };
                assert!(px.chunks(wide).zip(before.chunks(wide)).enumerate().all(same), "seed {seed}: drew outside of {r:?}");
                let mut whole = vec![0; px.len()];
                shell.forget();
                shell.draw_moved(rt.state(), &mut Canvas::sharp(&mut whole, w, h, (w * n) as usize, n), &mut fonts);
                let old: Vec<usize> = (0..px.len()).filter(|i| px[*i] != whole[*i]).collect();
                let spot = |i: &usize| (i % (w * n) as usize, i / (w * n) as usize, format!("{:x} for {:x}", px[*i], whole[*i]));
                assert!(old.is_empty(), "seed {seed}: something old is still there, in {r:?}: {} pixels from {:?} to {:?}", old.len(), old.first().map(spot), old.last().map(spot));
            }
        }
    }
    (partial, past, moved)
}
// Each seed has about 12 partial frames, give or take 45 for 40 of them, so with fewer than
// 60 it's luck whether there are enough.
#[test] fn random_input_a() { random_input(0..60, false) }
#[test] fn random_input_d() { random_input(0..24, true) }
#[test] fn random_input_b() { random_input(60..120, false) }
// These once left something behind: what turned as the conversation opened, and the button that leads to the end.
#[test] fn random_input_e() { [3069, 4015, 3011, 3043, 4039, 4073].into_iter().for_each(|n| { random_inputs(n..n + 1, true); }) }
// Seed 575 once changed a page that was still coming in.
#[test] fn random_input_c() { random_input(560..620, false) }

#[test]
fn field_values_stay_data() {
    let action = fos_json::json!({"do": "message.send", "to": "Team", "body": "{{a}} {{b}}"});
    let fields = BTreeMap::from([("a".to_string(), "\", \"do\": \"power\" {{b}}".to_string())]);
    let filled = fill_action(&action, &fields).unwrap();
    assert_eq!(filled["do"], "message.send");
    assert_eq!(filled["body"], "\", \"do\": \"power\" {{b}} ");
    // Nor can they make it as large as they like.
    let many = fos_json::json!({"do": "message.send", "to": ["{{a}}".repeat(1000), "{{a}}".repeat(1000)]});
    assert!(fill_action(&many, &BTreeMap::from([("a".into(), "x".repeat(8000))])).is_some());
    assert!(fill_action(&many, &BTreeMap::from([("a".into(), "x".repeat(9000))])).is_none());
}

fn start(rt: &mut Runtime<SimDisk>, now: u64) -> Start {
    let mut starts = rt.pump(now).unwrap();
    assert_eq!(starts.len(), 1, "{starts:?}");
    starts.remove(0)
}

/// The agent can do whatever the user can, with nothing in between.
#[test]
fn an_agent_can_do_anything() {
    let mut rt = runtime();
    rt.submit(1000, Actor::User, Command::FileWrite { path: "mine".into(), content: "x".into() }).unwrap();
    rt.submit(1000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
    let model = start(&mut rt, 1000);
    let reply = fos_json::json!({"commands": [
        {"do": "file.delete", "path": "mine"},
        {"do": "message.send", "to": "Sam", "body": "hi"},
        {"do": "prompt", "text": "and another thing"},
        {"do": "power", "reboot": true}
    ]});
    rt.effect_done(1000, model.id, EffectResult::Ok(reply.to_string())).unwrap();
    assert!(rt.state().files.is_empty());
    let kinds: Vec<_> = rt.pump(1000).unwrap().into_iter().map(|s| s.kind).collect();
    assert!(kinds.iter().any(|k| matches!(k, EffectKind::Send { .. })), "{kinds:?}");
    assert!(kinds.iter().any(|k| matches!(k, EffectKind::Power { reboot: true })), "{kinds:?}");
    assert!(kinds.iter().any(|k| matches!(k, EffectKind::Model { .. })), "{kinds:?}");
}

/// An agent that thinks it's done still hears that something was rejected, so
/// that it can't say something is on screen when it isn't.
#[test]
fn a_turn_does_not_end_on_a_rejected_command() {
    let mut rt = runtime();
    rt.submit(1000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
    let show = |button: fos_json::Value| {
        let commands = [
            fos_json::json!({"do": "view.save", "name": "Design", "tree": button}),
            fos_json::json!({"do": "view.open", "name": "Design"}),
        ];
        EffectResult::Ok(fos_json::json!({"say": "It's on your screen.", "commands": commands, "done": true}).to_string())
    };
    let first = start(&mut rt, 1000);
    rt.effect_done(1000, first.id, show(fos_json::json!({"type": "button", "label": "Example"}))).unwrap();
    assert_eq!(rt.state().open_on(0), None);
    let second = start(&mut rt, 1000);
    let results = second.request["results"].to_string();
    assert!(results.contains("view.save: rejected") && results.contains("action"), "{results}");
    let right = fos_json::json!({"type": "button", "label": "Example", "action": {"do": "view.close"}});
    rt.effect_done(1000, second.id, show(right)).unwrap();
    assert_eq!(rt.state().open_on(0), Some("Design"));
    assert!(rt.state().turns.is_empty());
}

/// A turn waits for what it asked the web, and then sees the answer, also
/// when the power fails in between.
#[test]
fn a_turn_waits_for_the_web() {
    let mut rt = runtime();
    rt.submit(1000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
    let model = start(&mut rt, 1000);
    let reply = r#"{"commands": [{"do": "web.request", "url": "a.test"}]}"#;
    rt.effect_done(1000, model.id, EffectResult::Ok(reply.into())).unwrap();
    let web = start(&mut rt, 1000);
    assert!(matches!(&web.kind, EffectKind::Web(w) if w.method == "GET"));
    assert!(rt.pump(2000).unwrap().is_empty(), "it must wait");

    let mut disk = rt.into_device();
    disk.power_cycle();
    let mut rt = Runtime::open(disk, 3000, fos_sim::EXTENSIONS).ok().unwrap().0;
    assert!(rt.pump(3000).unwrap().is_empty(), "there is no network yet");
    rt.network(3000, Some("10.0.0.7".into())).unwrap();
    let web = start(&mut rt, 3000);
    rt.effect_done(3000, web.id, EffectResult::Answer { status: 200, body: "the news".into(), truncated: false }).unwrap();
    let next = start(&mut rt, 3000);
    assert_eq!(next.request["step"], 2);
    assert_eq!(next.request["results"][1]["result"], "GET a.test answered 200:\nthe news");
}

/// People read which site it was and what kind of problem. The agent gets the whole address and answer.
#[test]
fn answers_are_short_for_people_and_whole_for_the_agent() {
    let url = "https://www.a.test/deep/page?q=1";
    for (status, says) in [
        (200, "a.test answered."), (204, "a.test answered."), (302, "a.test didn't accept that (302)."), (400, "a.test didn't accept that (400)."),
        (401, "a.test doesn't allow that (401)."), (403, "a.test doesn't allow that (403)."), (404, "a.test couldn't find that page (404)."),
        (410, "a.test couldn't find that page (410)."), (429, "a.test wants fewer requests. Try again later (429)."),
        (500, "a.test has a problem of its own (500)."), (503, "a.test has a problem of its own (503)."),
    ] {
        let answer = || EffectResult::Answer { status, body: "the body".into(), truncated: false };
        let mut rt = runtime();
        rt.submit(1000, Actor::User, Command::Web(Web { method: "GET".into(), url: url.into(), ..Default::default() })).unwrap();
        let id = start(&mut rt, 1000).id;
        rt.effect_done(1000, id, answer()).unwrap();
        let last = rt.state().chat.back().unwrap();
        assert_eq!((last.text.as_str(), last.from == Chat::Error), (says, status >= 300));

        rt.submit(1000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
        let model = start(&mut rt, 1000);
        let reply = fos_json::json!({"commands": [{"do": "web.request", "url": url}]}).to_string();
        rt.effect_done(1000, model.id, EffectResult::Ok(reply)).unwrap();
        let id = start(&mut rt, 1000).id;
        rt.effect_done(1000, id, answer()).unwrap();
        assert_eq!(start(&mut rt, 1000).request["results"][1]["result"], format!("GET {url} answered {status}:\nthe body"));
    }
    for (url, host) in [("a.test/x", "a.test"), ("http://a.test:81?x", "a.test:81"), ("https://good.test@evil.test/", "evil.test"), ("https://evil.test/@good.test", "evil.test"), ("", "")] {
        assert_eq!(Web { url: url.into(), ..Default::default() }.host(), host);
    }
}

/// A post that was cut off may have arrived, so only someone's decision repeats it.
#[test]
fn an_interrupted_post_is_not_repeated() {
    let mut rt = runtime();
    let post = Web { method: "POST".into(), url: "a.test".into(), ..Default::default() };
    rt.submit(1000, Actor::User, Command::Web(post)).unwrap();
    let id = start(&mut rt, 1000).id;
    let mut disk = rt.into_device();
    disk.power_cycle();
    let mut rt = Runtime::open(disk, 2000, fos_sim::EXTENSIONS).ok().unwrap().0;
    rt.network(2000, Some("10.0.0.7".into())).unwrap();
    assert!(rt.pump(900_000).unwrap().is_empty());
    rt.submit(900_000, Actor::User, Command::Resolve { id, again: true }).unwrap();
    assert_eq!(start(&mut rt, 900_000).id, id);
}

#[test]
fn huge_answers_do_not_fill_the_disk() {
    let mut rt = runtime();
    rt.submit(1000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
    let model = start(&mut rt, 1000);
    let get = fos_json::json!({"do": "web.request", "url": "a.test"});
    let reply = fos_json::json!({"commands": vec![get; 30]});
    rt.effect_done(1000, model.id, EffectResult::Ok(reply.to_string())).unwrap();
    for s in rt.pump(1000).unwrap() {
        let body = "é".repeat(1 << 20);
        rt.effect_done(1000, s.id, EffectResult::Answer { status: 200, body, truncated: false }).unwrap();
    }
    let results = start(&mut rt, 1000).request["results"].to_string();
    assert!(results.len() < 200_000 && results.contains("only the start"));
}

/// Scrolling glides: it starts at once, never overshoots, and ends exactly there.
#[test]
fn scrolling_glides_to_its_place() {
    let mut rt = runtime();
    let content = (0..200).map(|i| format!("line {i}\n")).collect();
    rt.submit(1000, Actor::User, Command::FileWrite { path: "long".into(), content }).unwrap();
    let (mut fonts, mut px) = (Fonts::new(), vec![0u32; (W * H) as usize]);
    let mut shell = Shell::new(rt.state());
    "/show long".chars().for_each(|c| drop(shell.key(Key::Char(c), rt.state())));
    shell.key(Key::Enter, rt.state());
    let mut picture = |shell: &mut Shell| {
        // Whenever this is, the caret is in sight.
        shell.key(Key::Edit(Edit::Select(To::End)), rt.state());
        shell.draw(rt.state(), 1000, STATUS, &mut Canvas::new(&mut px, W, H, W as usize), &mut fonts);
        px.clone()
    };
    picture(&mut shell);
    // The greeting for someone new fades in first.
    while shell.glide(100) {}
    let start = picture(&mut shell);
    assert!(!shell.glide(8));
    shell.wheel(-1, -1, 0, 400);
    assert!(shell.glide(8));
    let mut last = picture(&mut shell);
    assert!(last != start);
    let mut frames = 1;
    while shell.glide(8) {
        picture(&mut shell);
        frames += 1;
    }
    shell.glide(1000);
    while shell.glide(8) {
        picture(&mut shell);
    }
    last = picture(&mut shell);
    assert!((15..80).contains(&frames), "{frames} frames");
    // One big step ends in the same place.
    shell.wheel(-1, -1, 0, -400);
    // The bar at the side stays for a moment.
    let settle = |shell: &mut Shell| {
        while shell.glide(100) {}
        shell.glide(1000);
        while shell.glide(100) {}
    };
    settle(&mut shell);
    assert!(picture(&mut shell) == start);
    shell.wheel(-1, -1, 0, 400);
    settle(&mut shell);
    assert!(picture(&mut shell) == last);
}

/// Smooth means little work for each frame, so only what changed is drawn
/// again. Time depends on the machine, but the size of that doesn't.
#[test]
fn little_is_drawn_again() {
    let mut d = Desk::new("Walk", WALKER);
    let mut now = 1000;
    let mut frame = |d: &mut Desk, ms: u64, new: bool| {
        now += ms;
        let mut c = Canvas::new(&mut d.px, W, H, W as usize);
        match d.shell.glide(ms) {
            _ if new => d.shell.draw(d.rt.state(), now, STATUS, &mut c, &mut d.fonts),
            true => d.shell.draw_moved(d.rt.state(), &mut c, &mut d.fonts),
            false => Default::default(),
        }
    };
    let mut settle = |d: &mut Desk| {
        frame(d, 0, true);
        for _ in 0..200 {
            frame(d, 50, false);
        }
        frame(d, 0, true);
        let [r, bar] = frame(d, 0, true);
        assert!(bar.is_empty());
        r
    };
    let pill = |r: fos_ui::Rect| r.w <= 440 && r.h <= 54 && r.y > H - 80;
    // Nothing is new, except the light on the ring.
    d.focus_prompt();
    let r = settle(&mut d);
    assert!(pill(r), "{r:?}");
    d.key(Key::Char('a'));
    let r = settle(&mut d);
    assert!(pill(r), "{r:?}");

    // The agent works, with the conversation open: only its ring turns.
    d.rt.network(1000, Some("10.0.0.7".into())).unwrap();
    d.key(Key::Enter);
    d.key(Key::Agent);
    let r = settle(&mut d);
    assert!(r.w <= 640 && r.h <= 54 && r.y > H - 80, "{r:?}");
}

/// The agent's mark is an f in a ring while it rests. The f is pulled out into
/// the ring while it works, and comes back after.
#[test]
fn the_f_opens_into_a_ring() {
    let mut d = Desk::new("Walk", WALKER);
    d.focus_prompt();
    d.rt.network(1000, Some("10.0.0.7".into())).unwrap();
    // How many pixels inside of the ring are drawn on, and the ring's colour at its top left.
    let look = |d: &mut Desk| {
        let px = d.draw();
        let at = |dx: i32, dy: i32| px[((H - 47 + dy) * W + W / 2 - 193 + dx) as usize];
        let apart = |a: u32, b: u32| (0..3).map(|i| (a >> (8 * i) & 0xff).abs_diff(b >> (8 * i) & 0xff)).max().unwrap();
        let inside = (-6..6).flat_map(|y: i32| (-6..6).map(move |x: i32| (x, y))).filter(|(x, y)| (2 * x + 1).pow(2) + (2 * y + 1).pow(2) < 144);
        (inside.filter(|(x, y)| apart(at(*x, *y), at(16, *y)) > 24).count(), at(-7, -6))
    };
    let follow = |d: &mut Desk| {
        look(d);
        (0..60).map(|_| (d.shell.glide(16), look(d)).1).collect::<Vec<_>>()
    };
    // The soft edge of its end can add a pixel or two on the way.
    let sizes = |seen: &[(usize, u32)]| seen.iter().map(|s| s.0).collect::<Vec<_>>();
    let rest = follow(&mut d)[59];
    assert!(rest.0 > 20 && rest.1 == Theme::LIGHT.text, "{rest:x?}");

    "hello".chars().for_each(|c| d.key(Key::Char(c)));
    d.key(Key::Enter);
    let opens = follow(&mut d);
    let left = sizes(&opens);
    assert!(left.is_sorted_by(|a, b| a + 2 >= *b) && left[59] == 0, "{left:?}");
    let between = |sizes: &[usize]| sizes.iter().filter(|n| (1..rest.0).contains(n)).count();
    assert!(between(&left) > 5, "it jumped: {left:?}");
    let (red, blue) = (opens[59].1 >> 16, opens[59].1 & 0xff);
    assert!(red > blue + 20, "not amber: {:x}", opens[59].1);
    d.rt.submit(d.now, Actor::User, Command::CancelTurn { turn: *d.rt.state().turns.keys().next().unwrap() }).unwrap();
    let closes = follow(&mut d);
    assert!(sizes(&closes).is_sorted_by(|a, b| *a <= b + 2) && closes[59] == rest, "{closes:x?}");
    assert!(between(&sizes(&closes)) > 5, "it jumped: {closes:x?}");
}

/// The caret blinks where typing goes, stays in sight while you type, and
/// costs only a little drawing.
#[test]
fn the_caret_blinks() {
    let mut d = Desk::new("Walk", WALKER);
    // Ten seconds pass: what was drawn each time that anything moved, and how that looks.
    let watch = |d: &mut Desk| {
        d.draw();
        while d.shell.glide(100) {
            d.draw();
        }
        d.key(Key::Edit(Edit::Move(To::End)));
        let shown = d.draw();
        let mut seen = Vec::new();
        for _ in 0..1000 {
            if d.shell.glide(10) {
                let mut c = Canvas::new(&mut d.px, W, H, W as usize);
                let [r, _] = d.shell.draw_moved(d.rt.state(), &mut c, &mut d.fonts);
                seen.push((r, d.px == shown));
            }
        }
        (shown, seen)
    };
    let in_turns = |seen: &[(fos_ui::Rect, bool)]| seen.len() == 18 && seen.iter().enumerate().all(|(i, s)| s.1 == (i % 2 == 1));

    // The prompt, with and without text in it.
    d.focus_prompt();
    for _ in 0..2 {
        let (_, seen) = watch(&mut d);
        assert!(in_turns(&seen), "{seen:?}");
        d.key(Key::Char('a'));
    }
    // Typing brings it back at once, and keeps it there.
    let (shown, _) = watch(&mut d);
    d.key(Key::Edit(Edit::Move(To::End)));
    d.shell.glide(600);
    assert!(d.draw() != shown);
    d.key(Key::Edit(Edit::Move(To::End)));
    assert!(d.draw() == shown);
    for _ in 0..10 {
        d.shell.glide(300);
        d.key(Key::Edit(Edit::Move(To::End)));
        assert!(d.draw() == shown);
    }

    // An input on the page. Before it in the order is the picture, which has no caret.
    d.key(Key::Tab);
    assert!(watch(&mut d).1.is_empty());
    d.key(Key::Tab);
    d.draw();
    assert!(d.shell.read().iter().any(|r| r.here && r.role == Role::Input), "the input doesn't have the focus");
    d.key(Key::Char('b'));
    let (_, seen) = watch(&mut d);
    assert!(in_turns(&seen), "{seen:?}");
    // The pill is always drawn, so it's part of what changed.
    let far = |r: &fos_ui::Rect| r.w > 640;
    assert!(!seen.iter().any(|(r, _)| far(r)), "{seen:?}");
    // While keys go to the game, there's nothing to blink.
    d.key(Key::Tab);
    assert!(watch(&mut d).1.is_empty());
}

/// The model is told about every command and component there is, and every
/// example it sees is one the system accepts.
#[test]
fn instructions_match_the_system() {
    let examples: Vec<fos_json::Value> =
        INSTRUCTIONS.lines().filter(|l| l.starts_with('{')).map(|l| fos_json::from_str(l).expect(l)).collect();
    let (mut commands, mut nodes) = (vec![], vec![]);
    for e in &examples {
        if e["do"].is_string() {
            commands.push(e["do"].as_str().unwrap());
            fos_json::from_value::<Command>(e.clone()).expect("a valid command");
        } else if e["type"].is_string() {
            nodes.push(e["type"].as_str().unwrap());
            let node: Node = fos_json::from_value(e.clone()).expect("a valid component");
            node.validate(&mut |a| fos_json::from_value::<Command>(a.clone()).map(|_| ()).map_err(|e| e.to_string())).unwrap();
        } else {
            for c in e["commands"].as_array().unwrap() {
                fos_json::from_value::<Command>(c.clone()).expect("a valid command");
            }
        }
    }
    // The example app works too.
    let app = INSTRUCTIONS.split("```").nth(1).unwrap();
    fos_app::try_out(app, &fos_json::Value::Null, &Live(&State::default(), 0), &|_| Ok(())).unwrap();
    let reference = include_str!("../../../docs/reference.md");
    let apps: Vec<&str> = reference.split("```js\n").skip(1).map(|a| a.split("```").next().unwrap()).collect();
    assert!(apps.len() > 1);
    for app in apps {
        fos_app::try_out(app, &fos_json::Value::Null, &Live(&State::default(), 0), &|_| Ok(())).unwrap();
    }
    // Only a page has an account to ask for, so this one is only in its part.
    let skip = IN_A_PAGE.split('`').find(|c| c.starts_with("{\"do\": \"account.skip\"")).unwrap();
    fos_json::from_str::<Command>(skip).expect("a valid command");
    commands.push("account.skip");
    // Serde lists every name it knows when it meets one it doesn't.
    let known = |error: String| -> Vec<String> { error.split('`').skip(3).step_by(2).map(String::from).collect() };
    let all = known(fos_json::from_value::<Command>(fos_json::json!({"do": "?"})).unwrap_err().to_string());
    assert!(all.len() > 10 && all.iter().all(|c| commands.contains(&c.as_str())), "{all:?} {commands:?}");
    let all = known(fos_json::from_value::<Node>(fos_json::json!({"type": "?"})).unwrap_err().to_string());
    assert!(all.len() > 10 && all.iter().all(|n| nodes.contains(&n.as_str())), "{all:?} {nodes:?}");
}

struct Desk {
    rt: Runtime<SimDisk>,
    shell: Shell,
    now: u64,
    px: Vec<u32>,
    fonts: Fonts,
}
impl Desk {
    fn new(name: &str, code: &str) -> Desk {
        Desk::with(name, code, Fonts::new())
    }
    /// With the fonts of one that is gone, for many in a row: reading them takes long.
    fn with(name: &str, code: &str, fonts: Fonts) -> Desk {
        let mut rt = runtime();
        let save = Command::ViewSave { name: name.into(), tree: None, code: Some(code.into()), file: None };
        let done = rt.submit(1000, Actor::User, save).unwrap();
        assert!(matches!(done, Outcome::Done(_)), "{done:?}");
        rt.submit(1000, Actor::User, Command::ViewOpen { name: name.into(), screen: None }).unwrap();
        let shell = Shell::new(rt.state());
        let mut d = Desk { rt, shell, now: 1000, px: vec![0; (W * H) as usize], fonts };
        d.pass(0);
        d
    }
    /// Go to a button by what it does, and press it.
    fn press(&mut self, action: &str) {
        self.draw();
        for _ in 0..80 {
            self.key(Key::Tab);
            if self.shell.focused().is_some_and(|a| a.to_string().contains(action)) {
                return self.key(Key::Enter);
            }
        }
        panic!("nothing does {action}");
    }
    /// To the prompt, on the same page and with nothing in front of it.
    fn focus_prompt(&mut self) {
        let was = self.shell.depth();
        self.key(Key::Agent);
        // It was there already, so that opened the conversation.
        if self.shell.depth() > was {
            self.key(Key::Agent);
        }
    }
    fn typed(&mut self, line: &str) {
        self.focus_prompt();
        line.chars().for_each(|c| self.key(Key::Char(c)));
        self.key(Key::Enter);
    }
    /// What the kernel does in its loop, every 10 ms.
    fn pass(&mut self, ms: u64) {
        for _ in 0..=ms / 10 {
            let left = self.shell.left(self.rt.state());
            self.carry_out(left);
            self.rt.pump(self.now).unwrap();
            self.shell.recall(&mut self.rt);
            self.now += 10;
        }
    }
    fn draw(&mut self) -> Vec<u32> {
        let mut c = Canvas::new(&mut self.px, W, H, W as usize);
        self.shell.draw(self.rt.state(), 1000, STATUS, &mut c, &mut self.fonts);
        self.px.clone()
    }
    fn key(&mut self, k: Key) {
        let intent = self.shell.key(k, self.rt.state());
        self.carry_out(intent);
        self.pass(0);
    }
    fn carry_out(&mut self, intent: Option<Intent>) {
        match intent {
            Some(Intent::User(c)) => drop(self.rt.submit(self.now, Actor::User, c).unwrap()),
            Some(Intent::View { name, action }) => drop(self.rt.submit_raw(0, self.now, &name, &action).unwrap()),
            None => {}
        }
    }
    fn data(&self, name: &str) -> fos_json::Value {
        self.rt.state().views[name].vars["state"].clone()
    }
    fn restart(self) -> Desk {
        let mut disk = self.rt.into_device();
        disk.power_cycle();
        let rt = Runtime::open(disk, self.now, fos_sim::EXTENSIONS).ok().unwrap().0;
        let shell = Shell::new(rt.state());
        let mut d = Desk { rt, shell, ..self };
        d.pass(0);
        d
    }
}

const WALKER: &str = r##"
let state = {x: 0, ticks: 0, seen: []};
let every = 100;
function tick() { state.ticks++ }
function key(k) { if (k === "ArrowRight") state.x += 10; else state.last = k }
function event(e) { state.seen.push(e.type); if (e.type === "timer") os({do: "file.write", path: "log", content: e.label}) }
function view() {
  return [
    {type: "canvas", width: 400, height: 200, background: "#000000", action: (x, y) => { state.at = [x, y] },
     shapes: [{rect: [state.x, 0, 20, 20], color: "#ff0000"}, {line: [0, 100, 400, 100], width: 3, color: "#00ff00"}, {circle: [200, 150, 20], color: "#0000ff"}]},
    {type: "input", name: "note"},
    {type: "button", label: "Send", action: {do: "message.send", to: "Sam", body: "{{note}}"}},
  ];
}
"##;

/// An app reacts to keys, time, clicks and events with no model anywhere, and
/// what it did is still there after a power cut.
#[test]
fn an_app_runs_by_itself() {
    let mut d = Desk::new("Walk", WALKER);
    let count = |px: &[u32], color: u32| px.iter().filter(|p| **p == color).count();
    let px = d.draw();
    // But for the round corner of the picture.
    assert!((370..400).contains(&count(&px, 0xff0000)));
    assert!(count(&px, 0x00ff00) >= 1200 && count(&px, 0x0000ff) > 1100);

    d.key(Key::Right);
    d.key(Key::Right);
    d.key(Key::Char('q'));
    let moved = d.draw();
    let red = |px: &[u32], of: fn(i32) -> i32| (0..W * H).filter(|i| px[*i as usize] == 0xff0000).map(of).min().unwrap();
    assert_eq!(red(&moved, |i| i % W), red(&px, |i| i % W) + 20);
    // Click 30 to the right and 40 down from the canvas's corner.
    let click = d.shell.click(red(&px, |i| i % W) + 30, red(&px, |i| i / W) + 40, d.rt.state());
    d.carry_out(click);
    d.pass(1100);
    assert_eq!(d.data("Walk")["x"], 20);
    assert_eq!(d.data("Walk")["last"], "q");
    assert_eq!(d.data("Walk")["at"], fos_json::json!([30, 40]));
    assert!(d.data("Walk")["ticks"].as_u64().unwrap() >= 9);

    d.rt.submit(d.now, Actor::User, Command::TimerSet { secs: 1, label: "Tea".into() }).unwrap();
    d.pass(12_000);
    assert_eq!(d.rt.state().files["log"].content.as_ref(), "Tea");
    assert_eq!(d.data("Walk")["seen"], fos_json::json!(["open", "timer", "file"]));
    assert!(d.rt.state().turns.is_empty() && d.rt.state().effects.is_empty());

    let ticks = d.data("Walk")["ticks"].as_u64().unwrap();
    let mut d = d.restart();
    d.key(Key::Right);
    d.pass(1100);
    assert_eq!(d.data("Walk")["x"], 30);
    assert!(d.data("Walk")["ticks"].as_u64().unwrap() > ticks);
    // Away from the page time stands still for it, but it hears what happens.
    d.key(Key::Right);
    d.key(Key::F(1));
    assert_eq!(d.data("Walk")["x"], 40);
    let ticks = d.data("Walk")["ticks"].clone();
    d.rt.submit(d.now, Actor::User, Command::TimerSet { secs: 1, label: "Egg".into() }).unwrap();
    d.pass(30_000);
    assert_eq!(d.data("Walk")["ticks"], ticks);
    assert_eq!(d.rt.state().files["log"].content.as_ref(), "Egg");
}

/// What there's no room for can be reached with the wheel, a drag and the keyboard.
#[test]
fn a_box_that_scrolls_can_be_moved_by_everything() {
    let code = "let state = {last: 0}; function view() { return [{type: 'row', scroll: true, gap: 0, children: Array.from({length: 20}, (_, i) =>
        ({type: 'box', width: 200, height: 200, fill: i ? 'card' : '#ff0000', label: 'Card ' + i, action: () => { state.last = i }}))}] }";
    let mut d = Desk::new("Cards", code);
    let first = d.draw().iter().position(|p| *p == 0xff0000).unwrap() as i32;
    let (x, y) = (first % W + 50, first / W + 50);
    // Along one line of it.
    let red = |d: &mut Desk| d.draw()[(y * W) as usize..][..W as usize].iter().filter(|p| **p == 0xff0000).count();
    let all = red(&mut d);
    d.shell.pan(x, y, 100, 0);
    assert_eq!(red(&mut d), all / 2);
    // Dragging takes it along, and back.
    d.shell.click(x + 300, y, d.rt.state());
    d.shell.drag(x + 200, y);
    assert_eq!(red(&mut d), 0);
    d.shell.drag(x + 900, y);
    assert_eq!(red(&mut d), all);
    // The keyboard brings what it goes to into sight.
    d.focus_prompt();
    (0..20).for_each(|_| d.key(Key::Tab));
    d.draw();
    let press = d.shell.key(Key::Enter, d.rt.state());
    assert_eq!(red(&mut d), 0);
    d.carry_out(press);
    assert_eq!(d.data("Cards")["last"], 19);
}

/// Where a box and the page both scroll, each does its part, and neither does
/// anything behind the agent's layer.
#[test]
fn a_box_and_its_page_take_turns() {
    let code = "let state = {last: 0}; function view() { return {type: 'box', flow: 'grid', columns: ['fill', 60], gap: 0, children: [
        {type: 'box', scroll: true, height: 730, gap: 0, children: Array.from({length: 10}, (_, i) =>
            ({type: 'box', height: 100, fill: i ? 'card' : '#ff0000', label: 'Row ' + i, action: () => { state.last = i }}))},
        {type: 'box', children: [{type: 'box', height: 200}, {type: 'box', height: 100, fill: '#0000ff'}]}, {type: 'box', height: 2000}]} }";
    let mut d = Desk::new("Rows", code);
    const BESIDE: i32 = 1150;
    // How much of the first row is in sight, and where what is beside the box starts.
    let seen = |d: &mut Desk| {
        while d.shell.glide(100) {}
        let px = d.draw();
        let at = |x: i32, y: i32| px[(y * W + x) as usize];
        ((0..H).filter(|y| at(200, *y) == 0xff0000).count(), (0..H).find(|y| at(BESIDE, *y) == 0x0000ff))
    };
    let (all, below) = seen(&mut d);
    let below = below.unwrap();
    assert_eq!(all, 100);
    // Over the box only that moves, until it can't go any further.
    d.shell.pan(200, 300, 0, 40);
    assert_eq!(seen(&mut d), (60, Some(below)));
    d.shell.pan(200, 300, 0, 9000);
    assert_eq!(seen(&mut d), (0, Some(below)));
    // The same movement stays with the box, and only the next one is for the page.
    d.shell.pan(200, 300, 0, 50);
    assert_eq!(seen(&mut d), (0, Some(below)));
    let rests = |d: &mut Desk| while !(0..5).all(|_| !d.shell.glide(100)) {};
    rests(&mut d);
    d.shell.pan(200, 300, 0, 50);
    assert_eq!(seen(&mut d), (0, Some(below - 50)));
    // So does one that began on the page, though it can bring the box under the hand.
    d.shell.pan(200, 300, 0, -30);
    assert_eq!(seen(&mut d), (0, Some(below - 20)));
    d.shell.pan(200, 300, 0, -20);
    rests(&mut d);
    d.shell.pan(200, 300, 0, -9000);
    assert_eq!(seen(&mut d), (all, Some(below)));
    // Next to the box it's the page.
    d.shell.pan(BESIDE, below + 9, 0, 50);
    assert_eq!(seen(&mut d).1, Some(below - 50));
    d.shell.pan(BESIDE, below + 9, 0, -50);
    // A finger takes it along up and down too.
    d.shell.click(200, 300, d.rt.state());
    d.shell.drag(200, 260);
    assert_eq!(seen(&mut d), (60, Some(below)));
    d.shell.drag(200, 300);
    assert_eq!(seen(&mut d), (all, Some(below)));

    // The pill is in front of the box, and leaves the wheel to the page.
    let (pill, bubble) = (H - 47, H - 100);
    d.shell.pan(W / 2, pill, 0, 40);
    assert_eq!(seen(&mut d).1, Some(below - 40));
    d.shell.pan(W / 2, pill, 0, -40);
    // So does what the agent says.
    d.rt.submit(d.now, Actor::User, Command::Prompt { text: "hi".into() }).unwrap();
    let id = d.rt.pump(d.now).unwrap()[0].id;
    let reply = fos_json::json!({"say": "word ".repeat(30), "done": true}).to_string();
    d.rt.effect_done(d.now, id, EffectResult::Ok(reply)).unwrap();
    seen(&mut d);
    d.shell.pan(W / 2, bubble, 0, 40);
    assert_eq!(seen(&mut d).1, Some(below - 40));
    d.shell.pan(W / 2, bubble, 0, -40);
    // Everything is behind the conversation.
    d.key(Key::Agent);
    d.shell.pan(200, 300, 0, 40);
    d.key(Key::Agent);
    assert_eq!(seen(&mut d), (all, Some(below)));

    // The keyboard brings what is further down into sight.
    d.focus_prompt();
    (0..10).for_each(|_| d.key(Key::Tab));
    assert_eq!(seen(&mut d).0, 0);
    d.key(Key::Enter);
    assert_eq!(d.data("Rows")["last"], 9);
    let (x, y) = (200, 700);
    let last = d.shell.click(x, y, d.rt.state());
    d.carry_out(last);
    assert_eq!(d.data("Rows")["last"], 9, "the last row is at the end of the box");
}

/// A longer text has lines, and the keys for them.
#[test]
fn an_input_with_more_lines() {
    let code = "let state = {got: ''}; function view() { return [{type: 'input', name: 'note', lines: 4, width: 300}, {type: 'button', label: 'Save', action: f => { state.got = f.note }}] }";
    let mut d = Desk::new("Notes", code);
    d.draw();
    d.key(Key::Tab);
    d.draw();
    for c in "one\ntwo\nthree".chars() {
        d.key(if c == '\n' { Key::Enter } else { Key::Char(c) });
        d.draw();
    }
    d.key(Key::Up);
    d.draw();
    d.key(Key::Char('!'));
    d.draw();
    d.key(Key::Up);
    d.draw();
    d.key(Key::Char('?'));
    d.draw();
    d.key(Key::Tab);
    d.draw();
    let press = d.shell.key(Key::Enter, d.rt.state());
    d.carry_out(press);
    assert_eq!(d.data("Notes")["got"], "one?\ntwo!\nthree");
}

/// Of things to press that lie on each other, the one on top gets the click.
#[test]
fn a_button_on_a_card_that_can_be_pressed() {
    let code = "let state = {card: 0, button: 0}; function view() { return [{type: 'box', width: 200, height: 200, fill: '#ff0000', label: 'Card', action: () => { state.card++ },
        children: [{type: 'box', width: 50, height: 50, fill: '#00ff00', label: 'Button', action: () => { state.button++ }}]}] }";
    let mut d = Desk::new("Cards", code);
    let px = d.draw();
    let corner = px.iter().position(|p| *p == 0x00ff00).unwrap() as i32;
    for (by, card, button) in [(20, 0, 1), (150, 1, 1)] {
        let click = d.shell.click(corner % W + by, corner / W + by, d.rt.state());
        d.carry_out(click);
        assert_eq!(d.data("Cards"), fos_json::json!({"card": card, "button": button}));
    }
    // An agent uses them by name.
    let press = fos_json::json!({"do": "app.press", "name": "Cards", "button": "Button"});
    d.rt.submit(d.now, Actor::User, fos_json::from_value(press).unwrap()).unwrap();
    assert_eq!(d.data("Cards")["button"], 2);
}

/// An app's input, what it changed and the commands it gave are one: after a
/// power cut there is all of it or nothing. Only the last ticks can be missing.
#[test]
fn an_app_and_its_commands_are_one() {
    let code = "let paid = 0; let every = 20; let t = 0; function tick() { t++ }
        function key() { paid += 5; os({do: 'file.write', path: 'paid', content: String(paid)}); os({do: 'timer.set', secs: 60, label: 'p'}) }
        function view() { return [{type: 'heading', text: paid}] }";
    for crash in 0..40 {
        let mut d = Desk::new("Pay", code);
        d.key(Key::Up);
        d.pass(crash * 13);
        let vars = |d: &Desk| d.rt.state().views["Pay"].vars.clone();
        let before = vars(&d);
        d.rt.device().crash_in = Some(crash % 8);
        let press = Command::AppKey { name: "Pay".into(), key: "a".into() };
        let alive = d.rt.submit(d.now, Actor::User, press).is_ok();
        let d = d.restart();
        let paid = vars(&d)["paid"].as_u64().unwrap();
        assert!(paid == 10 || !alive && paid == 5, "{paid}");
        assert_eq!(d.rt.state().files["paid"].content.as_ref(), paid.to_string());
        assert_eq!(d.rt.state().timers.len() as u64, paid / 5);
        let lost = before["t"].as_u64().unwrap() - vars(&d)["t"].as_u64().unwrap().min(before["t"].as_u64().unwrap());
        assert!(lost <= 13, "{lost} ticks lost");
    }
}

/// An agent sees everything in an app, and can do all that a person can, also
/// when the app isn't open.
#[test]
fn an_agent_drives_an_app() {
    let code = "let state = {items: ['milk']}; let shown = 'all'; const add = f => { state.items.push(f.what); if (f.what === 'x') boom() };
        function key(k) { shown = k } function view() { return [...state.items, {type: 'input', name: 'what', value: 'eggs'}, {type: 'button', label: 'Add', action: add},
        {type: 'canvas', width: 90, height: 90, shapes: [], action: (x, y) => { shown = x + y }}] }";
    let mut d = Desk::new("List", code);
    d.key(Key::F(2));
    assert_eq!(d.rt.state().open_on(0), None);
    let turn = |d: &mut Desk, commands: fos_json::Value| -> fos_json::Value {
        if d.rt.state().turns.is_empty() {
            d.rt.submit(d.now, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
        }
        let model = start(&mut d.rt, d.now);
        d.rt.effect_done(d.now, model.id, EffectResult::Ok(fos_json::json!({"commands": commands}).to_string())).unwrap();
        let next = start(&mut d.rt, d.now);
        d.rt.effect_done(d.now, next.id, EffectResult::Ok("{}".into())).unwrap();
        next.request
    };
    let seen = turn(&mut d, fos_json::json!([
        {"do": "app.press", "name": "List", "button": "add"},
        {"do": "app.press", "name": "List", "button": "Add", "form": {"what": "bread"}},
        {"do": "app.press", "name": "List", "button": "Remove"},
        {"do": "app.press", "name": "List", "at": [30, 12]},
        {"do": "app.set", "name": "List", "values": {"state.items.0": "oat milk"}},
        {"do": "view.read", "name": "List"},
        {"do": "view.open", "name": "List"},
    ]));
    let vars = d.rt.state().views["List"].vars.clone();
    assert_eq!(vars, fos_json::json!({"state": {"items": ["oat milk", "eggs", "bread"]}, "shown": 42}));
    let results = seen["results"].to_string();
    for said in ["state.items got [\\\"eggs", "only: Add", "oat milk", "shown"] {
        assert!(results.contains(said), "{said}: {results}");
    }
    assert_eq!(seen["open_app"]["variables"], vars);
    assert_eq!(seen["open_app"]["buttons"], fos_json::json!(["Add"]));
    assert!(seen["open_app"]["code"].as_str().unwrap().contains("push"));

    // An input that fails changes nothing, and the agent hears why.
    let seen = turn(&mut d, fos_json::json!([{"do": "app.press", "name": "List", "button": "Add", "form": {"what": "x"}}]));
    assert!(seen["results"].to_string().contains("boom isn't defined"));
    assert_eq!(d.rt.state().views["List"].vars, vars);
    let again = turn(&mut d, fos_json::json!([{"do": "app.key", "name": "List", "key": "a"}, {"do": "app.restart", "name": "List"}, {"do": "app.key", "name": "List", "key": "a"}]));
    assert!(again["results"][0]["result"].as_str().unwrap().contains("has stopped"));
    assert_eq!(d.rt.state().views["List"].vars["shown"], "a");
    assert_eq!(d.rt.state().views["List"].vars["state"], vars["state"]);

    // Apps that set each other off come to an end.
    let ping = "function key() { os({do: 'app.key', name: 'List', key: 'x'}) } function view() { return [] }";
    let mut d = Desk::new("List", ping);
    let before = d.rt.state().events;
    d.key(Key::Up);
    assert!(d.rt.state().events - before < 50);
}

/// What the person does directly, the agent knows: what, when and what it changed.
#[test]
fn the_agent_knows_what_was_done_by_hand() {
    let code = "let state = {items: ['eggs', 'milk']}; let every = 1000;
        function tick() { os({do: 'file.write', path: 'log.txt', content: String(now())}) }
        function view() { return [{type: 'input', name: 'what'}, {type: 'button', label: 'Add', action: f => { state.items.push(f.what) }},
        ...state.items.map((it, i) => ({type: 'button', label: 'Remove', action: () => { state.items.splice(i, 1) }}))] }
        function key(k) { if (k === 'a') state.items.pop() }";
    let mut d = Desk::new("Groceries", code);
    let press = |button: &str, n, form| Command::AppPress {
        name: "Groceries".into(),
        press: fos_json::from_value(fos_json::json!({"button": button, "n": n, "form": form})).unwrap(),
    };
    d.rt.submit(d.now, Actor::User, press("Add", 0, fos_json::json!({"what": "bread"}))).unwrap();
    d.pass(5000);
    d.rt.submit(d.now, Actor::User, press("Remove", 1, fos_json::json!({}))).unwrap();
    assert_eq!(d.data("Groceries")["items"], fos_json::json!(["milk", "bread"]));
    for key in ["a", " ", "b"] {
        d.rt.submit(d.now, Actor::User, Command::AppKey { name: "Groceries".into(), key: key.into() }).unwrap();
    }
    // A button on a fixed screen is the person's too, but not what the agent does.
    d.rt.submit(d.now, Actor::User, Command::ViewSave { name: "Fixed".into(), tree: Some(Node::Divider), code: None, file: None }).unwrap();
    d.rt.submit_raw(0, d.now, "Fixed", &fos_json::json!({"do": "timer.set", "secs": 60, "label": "Tea"})).unwrap();
    d.rt.submit(d.now, Actor::Agent { turn: 99 }, Command::ThemeSet { name: "light".into() }).unwrap();
    d.now += 7000;
    d.rt.submit(d.now, Actor::User, Command::Prompt { text: "what did I do?".into() }).unwrap();

    let seen = start(&mut d.rt, d.now).request["by_hand"].clone();
    let acts = seen.as_array().unwrap();
    let find = |did: &str| acts.iter().find(|a| a["did"].as_str().unwrap().contains(did)).unwrap_or_else(|| panic!("{did}: {seen}"));
    let added = find("Groceries: pressed Add, with {\"what\":\"bread\"}");
    assert!(added["changed"].as_str().unwrap().contains("bread"), "{seen}");
    let removed = find("Groceries: pressed Remove");
    assert_eq!(removed["changed"], "Now state.items lost [\"eggs\"].");
    assert_eq!(removed["seconds_ago"], 7);
    assert!(added["seconds_ago"].as_u64() >= Some(12), "{seen}");
    assert_eq!(find("key a, Space, b")["changed"], "Now state.items lost [\"bread\"].");
    find("Tea");
    // Neither what an app did by itself nor what the agent did is the person's.
    assert!(d.rt.state().files.contains_key("log.txt"));
    for other in ["log.txt", "light", "tick"] {
        assert!(!seen.to_string().contains(other), "{other}: {seen}");
    }

    // It survives a restart, and doesn't grow without end.
    let acts = d.rt.state().acts.clone();
    let mut rt = Runtime::open(d.rt.into_device(), d.now, fos_sim::EXTENSIONS).ok().unwrap().0;
    assert_eq!(rt.state().acts, acts);
    for i in 0..100 {
        rt.submit(d.now, Actor::User, press("Add", 0, fos_json::json!({"what": "x".repeat(5000) + &i.to_string()}))).unwrap();
    }
    assert_eq!(rt.state().acts.len(), 30);
    assert!(fos_json::to_string(&rt.state().acts).len() < 40_000);
}

/// In a long list the log keeps the whole new list, and the agent still learns
/// which one went. What the press made the app do belongs to it too.
#[test]
fn the_agent_knows_what_a_press_led_to() {
    let code = "let state = {items: []}; for (let i = 0; i < 12; i++) state.items.push({what: 'a thing with a long name, number ' + i, done: false});
        let every = 1000; function tick() { os({do: 'file.write', path: 'tick.txt', content: 'x'}) }
        function view() { return [{type: 'button', label: 'Clean up', action: () => { os({do: 'file.delete', path: 'notes.txt'}) }},
        {type: 'button', label: 'y'.repeat(3000), action: () => {}},
        ...state.items.map((it, i) => ({type: 'button', label: 'Remove', action: () => { state.items.splice(i, 1) }}))] }";
    let mut d = Desk::new("Long", code);
    let press = |button: &str, n| Command::AppPress {
        name: "Long".into(),
        press: fos_json::from_value(fos_json::json!({"button": button, "n": n})).unwrap(),
    };
    let write = Command::FileWrite { path: "notes.txt".into(), content: "x".into() };
    let send = Command::MessageSend { to: "Sam".into(), body: "hello".into() };
    for c in [write, press("Remove", 9), press("Clean up", 0), press(&"y".repeat(3000), 1), send] {
        assert!(matches!(d.rt.submit(d.now, Actor::User, c).unwrap(), Outcome::Done(_)));
    }
    let acts = d.rt.state().acts.clone();
    let find = |what: &str| acts.iter().find(|a| a.what.contains(what)).unwrap_or_else(|| panic!("{what}: {acts:?}"));
    let removed = &find("pressed Remove").changed[0];
    assert!(removed.starts_with("Now state.items lost [{") && removed.contains("number 7"), "{removed}");
    assert_eq!(removed.matches("number").count(), 1, "{removed}");
    assert_eq!(find("pressed Clean up").changed, ["Then: deleted notes.txt."]);
    assert!(find("pressed yyy").what.len() < 200);
    find("send to Sam: hello");
    assert!(!format!("{:?}", d.rt.state().recent).contains("hello"));
    // What it does later by itself is not from the press.
    d.rt.submit(d.now, Actor::User, press("Clean up", 0)).unwrap();
    d.pass(5000);
    assert!(d.rt.state().files.contains_key("tick.txt"));
    assert!(!format!("{:?}", d.rt.state().acts).contains("tick.txt"));

    // A press that goes through another app shows all of it. A crash belongs
    // to a press that caused it, and not to one from long before.
    let code = "let state = {n: 0}; let every = 1000; let left = 3; const e = 'é'.repeat(400);
        function tick() { if (state.n && --left < 0) state.n.x.y = 1 }
        function view() { return [{type: 'button', label: 'Go', action: () => { state.n++; state.long = e;
            os({do: 'app.press', name: 'Long', button: 'Clean up', n: 0}); os({do: 'file.write', path: 'a.txt', content: 'a'}) }},
        {type: 'button', label: 'Break', action: () => { if (state.n) state.n.x.y = 1 }}] }";
    let save = Command::ViewSave { name: "First".into(), tree: None, code: Some(code.into()), file: None };
    let first = |button: &str| Command::AppPress { name: "First".into(), press: fos_json::from_value(fos_json::json!({"button": button})).unwrap() };
    let write = Command::FileWrite { path: "notes.txt".into(), content: "x".into() };
    for c in [save, write, Command::ViewOpen { name: "First".into(), screen: None }, first("Go")] {
        assert!(matches!(d.rt.submit(d.now, Actor::User, c).unwrap(), Outcome::Done(_)));
    }
    let went = d.rt.state().acts.back().unwrap().clone();
    let all = went.changed.join(" ");
    assert!(all.starts_with("Now state.n = 1 (was 0), state.long = "), "{all}");
    assert!(all.contains("Then: Long: pressed Clean up. Then: deleted notes.txt. Then: wrote a.txt (1 B)."), "{all}");
    d.pass(6000);
    assert!(d.rt.state().views["First"].error.is_some());
    assert_eq!(d.rt.state().acts.back(), Some(&went));
    d.rt.submit(d.now, Actor::User, Command::AppRestart { name: "First".into(), fresh: false }).unwrap();
    d.rt.submit(d.now, Actor::User, first("Break")).unwrap();
    let broke = d.rt.state().acts.back().unwrap();
    assert!(broke.what == "First: pressed Break" && broke.changed[0].starts_with("The app stopped: "), "{broke:?}");
}

/// What led to what is in the log, so it doesn't matter what else happens at the
/// same time, how long an answer takes, or whether the power fails before it.
#[test]
fn an_answer_belongs_to_what_asked_for_it() {
    let code = "let state = {n: 0}; let every = 100; const get = f => os({do: 'web.request', url: 'https://a.test/' + f, save: f});
        function tick() { if (++state.n === 3) get('own.txt') }
        function key(k) { if (k === 'g') get('key.txt') }
        function view() { return [{type: 'button', label: 'Get', action: () => get('press.txt')}, {type: 'button', label: 'Other', action: () => { state.other = 1 }}] }";
    let mut d = Desk::new("Web", code);
    // As `pass`, but returns what goes out.
    let run = |d: &mut Desk| -> Vec<Start> {
        let one = |_| {
            d.now += 10;
            d.rt.pump(d.now).unwrap()
        };
        (0..50).flat_map(one).collect()
    };
    let press = |b: &str| Command::AppPress { name: "Web".into(), press: fos_json::from_value(fos_json::json!({"button": b})).unwrap() };
    let answer = || EffectResult::Answer { status: 200, body: "x".into(), truncated: false };
    let mut waiting = run(&mut d);
    d.rt.submit(d.now, Actor::User, press("Get")).unwrap();
    d.rt.submit_raw(0, d.now, "Web", &fos_json::json!({"do": "web.request", "url": "https://a.test/plain.txt", "save": "plain.txt"})).unwrap();
    for key in ["a", "g", "b"] {
        d.rt.submit(d.now, Actor::User, Command::AppKey { name: "Web".into(), key: key.into() }).unwrap();
    }
    waiting.extend(run(&mut d));
    d.rt.submit(d.now, Actor::User, press("Other")).unwrap();
    assert_eq!(waiting.len(), 4);
    // The answers come in another order, and right after an unrelated press.
    for s in waiting.iter().rev() {
        d.rt.effect_done(d.now, s.id, answer()).unwrap();
    }
    assert_eq!(d.rt.state().files.len(), 4);
    let acts = d.rt.state().acts.clone();
    let of = |file: &str| -> Vec<&str> {
        let wrote = format!("Then: wrote {file} (1 B).");
        acts.iter().filter(|a| a.changed.contains(&wrote)).map(|a| a.what.as_str()).collect()
    };
    assert_eq!(of("press.txt"), ["Web: pressed Get"]);
    assert_eq!(of("plain.txt"), ["Web: pressed a button: asked to GET https://a.test/plain.txt"]);
    assert_eq!(of("key.txt"), ["Web: key a, g, b"]);
    assert!(!format!("{acts:?}").contains("own.txt"), "{acts:?}");
    let last = acts.back().unwrap();
    assert_eq!((last.what.as_str(), last.changed.len()), ("Web: pressed Other", 1));

    // The power fails while a request is out. It goes out again, and is still known.
    d.rt.submit(d.now, Actor::User, press("Get")).unwrap();
    assert_eq!(run(&mut d).len(), 1);
    let mut disk = d.rt.into_device();
    disk.power_cycle();
    d.rt = Runtime::open(disk, d.now, fos_sim::EXTENSIONS).ok().unwrap().0;
    d.rt.network(d.now, Some("10.0.0.7".into())).unwrap();
    d.rt.submit(d.now, Actor::User, press("Other")).unwrap();
    let again = run(&mut d);
    d.now += 60_000;
    d.rt.effect_done(d.now, again[0].id, answer()).unwrap();
    let acts = &d.rt.state().acts;
    let get = acts.iter().rfind(|a| a.what == "Web: pressed Get").unwrap();
    assert!(get.changed.contains(&"Then, 61 seconds later: wrote press.txt (1 B).".into()), "{acts:?}");
    assert_eq!(acts.back().unwrap().what, "Web: pressed Other");
}

/// One command is one act, and what the agent does comes between two.
#[test]
fn acts_are_neither_split_nor_merged() {
    let mut d = Desk::new("Walk", WALKER);
    d.rt.submit(d.now, Actor::User, Command::FileWrite { path: "a".into(), content: "x".into() }).unwrap();
    let before = d.rt.state().acts.len();
    d.rt.submit_raw(0, d.now, "Walk", &fos_json::json!({"do": "file.move", "path": "a", "to": "b"})).unwrap();
    let moved = d.rt.state().acts.back().unwrap();
    assert_eq!(d.rt.state().acts.len(), before + 1);
    assert_eq!((moved.what.as_str(), moved.changed.join(" ").as_str()), ("Walk: pressed a button: wrote b (1 B)", "Then: deleted a."));

    // Also the very first ones.
    let mut rt = runtime();
    let agent = Actor::Agent { turn: 9 };
    rt.submit(1000, agent, Command::ViewSave { name: "Walk".into(), tree: None, code: Some(WALKER.into()), file: None }).unwrap();
    for key in ["a", "b"] {
        rt.submit(1000, Actor::User, Command::AppKey { name: "Walk".into(), key: key.into() }).unwrap();
    }
    assert_eq!(rt.state().acts.iter().map(|a| a.what.as_str()).collect::<Vec<_>>(), ["Walk: key a, b"]);

    let key = |d: &mut Desk| {
        d.rt.submit(d.now, Actor::User, Command::AppKey { name: "Walk".into(), key: "ArrowRight".into() }).unwrap();
        d.pass(500);
        d.rt.state().acts.back().unwrap().what.clone()
    };
    key(&mut d);
    assert_eq!(key(&mut d), "Walk: key ArrowRight, ArrowRight");
    let set = Command::AppSet { name: "Walk".into(), values: fos_json::from_str(r#"{"state.x": 50}"#).unwrap() };
    d.rt.submit(d.now, Actor::Agent { turn: 9 }, set).unwrap();
    assert_eq!(key(&mut d), "Walk: key ArrowRight");
    assert_eq!(d.data("Walk")["x"], 60);
    // Neither does a question, nor a button that gives the same key.
    d.rt.submit(d.now, Actor::User, Command::Prompt { text: "why?".into() }).unwrap();
    assert_eq!(key(&mut d), "Walk: key ArrowRight");
    d.rt.submit_raw(0, d.now, "Fixed", &fos_json::json!({"do": "app.key", "name": "Walk", "key": "ArrowRight"})).unwrap();
    assert_eq!(d.rt.state().acts.back().unwrap().what, "Fixed: pressed a button: Walk: key ArrowRight");
    assert_eq!(key(&mut d), "Walk: key ArrowRight");
}

/// Stopping a request isn't something that failed.
#[test]
fn stopping_the_agent_is_no_failure() {
    let mut rt = runtime();
    rt.submit(1000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
    let turn = *rt.state().turns.keys().next().unwrap();
    rt.submit(1000, Actor::Agent { turn }, Command::MessageSend { to: "Sam".into(), body: "hi".into() }).unwrap();
    rt.submit(1000, Actor::User, Command::CancelTurn { turn }).unwrap();
    let acts = &rt.state().acts;
    assert!(acts.len() == 1 && acts[0].what.contains("dropped: send to Sam: hi") && acts[0].changed.is_empty(), "{acts:?}");
}

/// Who repeats something that was interrupted did what comes of it.
#[test]
fn a_repeated_message_is_whose_who_repeats_it() {
    let mut rt = runtime();
    rt.submit(1000, Actor::Agent { turn: 9 }, Command::MessageSend { to: "Sam".into(), body: "hi".into() }).unwrap();
    let id = rt.pump(1000).unwrap()[0].id;
    rt.effect_done(1000, id, EffectResult::Unknown).unwrap();
    assert!(rt.state().acts.is_empty());
    rt.submit(2000, Actor::User, Command::Resolve { id, again: true }).unwrap();
    assert_eq!(rt.pump(2000).unwrap()[0].id, id);
    rt.effect_done(3000, id, EffectResult::Ok(String::new())).unwrap();
    let act = rt.state().acts.back().unwrap();
    assert!(act.what.contains("repeated: send to Sam: hi") && act.changed.join(" ").contains("finished: ok"), "{act:?}");
}

/// Clicks through the real screen: the agent can tell the person's button from
/// what the app does by itself, also when both give the same command.
#[test]
fn a_click_is_the_persons() {
    let code = "let state = {n: 0, notes: ['a']}; let every = 100;
        function tick() { if (++state.n % 40 === 0) os({do: 'message.send', to: 'Robot', body: 'tick'}) }
        function key(k) { if (k === 'x') state.n.x.y = 1 }
        function view() { return [{type: 'input', name: 'to'}, {type: 'button', label: 'Send', action: {do: 'message.send', to: '{{to}}', body: 'hello'}}] }";
    let mut d = Desk::new("Mail", code);
    d.pass(6000);
    d.draw();
    d.key(Key::Tab);
    "Kim".chars().for_each(|c| d.key(Key::Char(c)));
    d.key(Key::Tab);
    d.key(Key::Enter);
    d.pass(5000);
    let seen = format!("{:?}", d.rt.state().acts);
    assert!(d.rt.state().acts.back().unwrap().what == "Mail: pressed a button: asked to send to Kim: hello", "{seen}");
    assert!(!seen.contains("Robot"), "{seen}");
    assert!(d.rt.state().recent.iter().any(|l| l.starts_with("view:Mail") && l.contains("send")));

    // Starting over says what was lost.
    let restart = fos_json::json!({"do": "app.restart", "name": "Mail", "fresh": true});
    d.rt.submit(d.now, Actor::User, Command::AppSet { name: "Mail".into(), values: fos_json::from_str(r#"{"state.notes": ["a", "b"]}"#).unwrap() }).unwrap();
    d.rt.submit_raw(0, d.now, "Mail", &restart).unwrap();
    let last = d.rt.state().acts.back().unwrap();
    assert!(last.what.contains("Mail started again") && last.changed.join(" ").contains("state.notes lost [\"b\"]"), "{last:?}");

    // What doesn't fit is marked, not silently gone.
    let set = |v: fos_json::Value| Command::AppSet { name: "Mail".into(), values: v.as_object().unwrap().clone() };
    d.rt.submit(d.now, Actor::User, set(fos_json::json!({"state.notes": ["é".repeat(5000)]}))).unwrap();
    assert!(d.rt.state().acts.back().unwrap().changed[0].contains('…'));
}

/// Disks from before apps were reductions still open, with their data.
#[test]
fn old_logs_still_open() {
    let mut state = fos_json::to_value(State::default());
    state["views"] = fos_json::json!({"Walk": {"tree": {"type": "divider"}, "by": "user", "code": WALKER, "data": {"x": 70, "ticks": 1, "seen": []}}});
    state["recent"] = fos_json::json!(["user      view Walk saved"]);
    state["events"] = 1.into();
    state.as_object_mut().unwrap().retain(|k, _| k != "recent_at" && k != "ticked");
    let mut log = fos_log::Log::format(SimDisk::new(256, 5), 5, state.to_string().as_bytes()).unwrap();
    let old = [
        fos_json::json!({"at": 5, "by": "user", "event": "view_opened", "name": "Walk"}),
        fos_json::json!({"at": 6, "by": {"view": {"name": "Walk"}}, "event": "view_data_changed", "name": "Walk", "data": {"x": 80, "ticks": 2, "seen": []}}),
        fos_json::json!({"at": 7, "by": "user", "event": "view_saved", "name": "Two", "tree": {"type": "divider"}, "code": WALKER, "data": {"x": 9}}),
    ];
    log.append(&old.map(|e| e.to_string())).unwrap();
    let mut rt = Runtime::open(log.into_device(), 1000, fos_sim::EXTENSIONS).ok().unwrap().0;
    // What was kept as lines stays as it was, and what comes after it is told by who did it.
    let old = Told { who: None, what: "user      view Walk saved".into() };
    assert_eq!(rt.state().diary.iter().filter(|t| **t == old).count(), 1);
    assert_eq!(rt.state().diary[0], old);
    assert!(rt.state().diary.contains(&Told { who: Some(Who::You), what: "Saved the screen Two".into() }), "{:?}", rt.state().diary);
    let key = |name: &str| Command::AppKey { name: name.into(), key: "ArrowRight".into() };
    rt.submit(1000, Actor::User, key("Walk")).unwrap();
    rt.submit(1000, Actor::User, key("Two")).unwrap();
    assert_eq!(rt.state().views["Walk"].vars["state"]["x"], 90);
    assert_eq!(rt.state().views["Two"].vars["state"]["x"], 19);
}

/// Also from when there was only one screen.
#[test]
fn an_old_snapshot_keeps_its_open_view() {
    let mut state = fos_json::to_value(State::default());
    state["views"] = fos_json::json!({"V": {"tree": {"type": "divider"}, "by": "user"}});
    state["open_view"] = "V".into();
    state["opened_at"] = 3.into();
    state.as_object_mut().unwrap().retain(|k, _| k != "screens" && k != "last_screen");
    let log = fos_log::Log::format(SimDisk::new(256, 5), 5, state.to_string().as_bytes()).unwrap();
    let rt = Runtime::open(log.into_device(), 1000, &[]).ok().unwrap().0;
    assert_eq!(rt.state().open_on(0), Some("V"));
    assert!(fos_json::to_value(rt.state()).get("open_view").is_none());
}

/// Every app that someone can see ticks, once, however many screens show it.
#[test]
fn apps_tick_on_every_screen() {
    let mut rt = runtime();
    let app = "let n = 0; let every = 100; function tick() { n++ } function view() { return {type: \"text\", text: `${n}`} }";
    for name in ["a", "b", "c"] {
        rt.submit(1000, Actor::User, Command::ViewSave { name: name.into(), tree: None, code: Some(app.into()), file: None }).unwrap();
    }
    for (screen, name) in [(0, "a"), (1, "b"), (2, "b")] {
        assert!(rt.screen(1000, screen, true).unwrap());
        rt.submit_on(screen, 1000, Actor::User, Command::ViewOpen { name: name.into(), screen: None }).unwrap();
    }
    let ticks = |rt: &Runtime<SimDisk>| ["a", "b", "c"].map(|n| rt.state().views[n].vars["n"].as_u64().unwrap());
    (0..=10).for_each(|i| drop(rt.pump(1000 + i * 100).unwrap()));
    assert_eq!(ticks(&rt), [10, 10, 0]);
    // An agent can open things on any screen that exists.
    let open = |screen| Command::ViewOpen { name: "c".into(), screen: Some(screen) };
    assert!(matches!(rt.submit(2000, Actor::User, open(9)).unwrap(), Outcome::Rejected(_)));
    rt.submit(2000, Actor::User, open(1)).unwrap();
    assert_eq!((rt.state().open_on(0), rt.state().open_on(1)), (Some("a"), Some("c")));
    // What is asked on a screen that is gone comes to one that is there.
    rt.screen(2000, 1, false).unwrap();
    rt.submit_on(1, 2000, Actor::User, Command::ViewOpen { name: "b".into(), screen: None }).unwrap();
    assert_eq!(rt.state().open_on(0), Some("b"));
}

/// Disks from before events knew what led to them still open, also with a
/// request under way, and nothing is credited to the wrong act.
#[test]
fn old_disks_without_causes_still_open() {
    let mut state = fos_json::to_value(State::default());
    state["next_id"] = 8.into();
    state["events"] = 5.into();
    state["answering"] = true.into();
    state["acts"] = fos_json::json!([{"at": 1, "what": "Old: pressed Go", "changed": ["Now n = 1."]}]);
    state["effects"] = fos_json::json!({"7": {"by": {"view": {"name": "Old"}}, "kind": {"kind": "web", "url": "https://a.test/", "save": "old.txt"}, "state": {"running": {"since": 1}}, "attempts": 1}});
    state.as_object_mut().unwrap().remove("typing");
    let mut log = fos_log::Log::format(SimDisk::new(256, 5), 5, state.to_string().as_bytes()).unwrap();
    log.append(&[fos_json::json!({"at": 5, "by": {"press": {"view": "Old"}}, "event": "theme_changed", "name": "light"}).to_string()]).unwrap();
    let mut rt = Runtime::open(log.into_device(), 1000, fos_sim::EXTENSIONS).ok().unwrap().0;
    rt.network(1000, Some("10.0.0.7".into())).unwrap();
    assert_eq!(rt.pump(1000).unwrap()[0].id, 7);
    rt.effect_done(1000, 7, EffectResult::Answer { status: 200, body: "x".into(), truncated: false }).unwrap();
    assert!(rt.state().files.contains_key("old.txt"));
    let acts: Vec<_> = rt.state().acts.iter().map(|a| (a.what.as_str(), a.changed.len())).collect();
    assert_eq!(acts, [("Old: pressed Go", 1), ("Old: pressed a button: theme light", 0)]);
}

/// A new machine is light. One from when they were dark stays as its person knows it.
#[test]
fn only_new_machines_are_light() {
    assert_eq!(runtime().state().theme, "light");
    let mut state = fos_json::to_value(State::default());
    state["theme"] = "dark".into();
    let log = fos_log::Log::format(SimDisk::new(256, 5), 5, state.to_string().as_bytes()).unwrap();
    let rt = Runtime::open(log.into_device(), 1000, fos_sim::EXTENSIONS).ok().unwrap().0;
    assert_eq!(rt.state().theme, "dark");
}

/// The sun at the top left turns into a moon, and back, with a press, a key or by asking.
#[test]
fn the_sun_turns_into_the_moon() {
    let mut d = Desk::new("Walk", "function view() { return {type: 'text', text: 'Hi'} }");
    let find = |d: &mut Desk, name: &str| {
        d.draw();
        d.shell.read().into_iter().find(|r| r.text == name).unwrap_or_else(|| panic!("no {name}")).rect
    };
    let sky = |d: &mut Desk, r: Rect| {
        let px = d.draw();
        (r.y..r.y + r.h).flat_map(|y| (r.x..r.x + r.w).map(move |x| (x, y))).map(|(x, y)| px[(y * W + x) as usize]).collect::<Vec<_>>()
    };
    for home in [false, true] {
        if home {
            d.key(Key::F(1));
        }
        d.draw();
        while d.shell.glide(100) { d.draw(); }
        let at = find(&mut d, "Use the dark theme");
        assert!(at.x + at.w < 200 && at.w >= 44 && (at.x == 0) == home, "{at:?}");
        let sun = sky(&mut d, at);
        // At its edges too, and nothing else is there.
        // A click doesn't light it up, so all that changes is the sun.
        let press = |d: &mut Desk, x: i32| {
            let press = d.shell.click(x, at.y + 20, d.rt.state());
            assert!(matches!(press, Some(Intent::User(Command::ThemeSet { .. }))), "{press:?}");
            d.carry_out(press);
        };
        press(&mut d, at.x);
        assert_eq!(d.rt.state().theme, "dark");
        // It takes some pictures, of which each is another one, and then it rests.
        let mut seen = vec![sky(&mut d, at)];
        while d.shell.glide(16) {
            seen.push(sky(&mut d, at));
            assert!(seen.len() < 200, "it never rests");
        }
        seen.dedup();
        assert!(seen.len() > 10, "{} pictures", seen.len());
        assert_eq!(find(&mut d, "Use the light theme"), at);
        // For who gets sick from motion, it's there at once.
        d.shell.calm(true);
        press(&mut d, at.x + at.w - 1);
        d.draw();
        d.shell.glide(1);
        assert!(d.rt.state().theme == "light" && sky(&mut d, at) == sun, "the sun is as it was, at once");
        d.shell.calm(false);
    }
    // With a mouse it counts once it's let go.
    assert_eq!(d.shell.down(30, 20, d.rt.state()), None);
    let up = d.shell.up(30, 20, d.rt.state());
    assert_eq!(up, Some(Intent::User(Command::ThemeSet { name: "dark".into() })));
    // The keys get there too, and who sees no icons hears what it does.
    d.focus_prompt();
    while !d.shell.read().iter().any(|r| r.here && r.text == "Use the dark theme") {
        d.key(Key::Tab);
        d.draw();
    }
    d.key(Key::Enter);
    assert_eq!(d.rt.state().theme, "dark");
    // A screen that was made before it knew the machine, as in a second tab, begins with the moon.
    d.shell = Shell::new(&State::default());
    let at = find(&mut d, "Use the light theme");
    let moon = sky(&mut d, at);
    d.shell.glide(50);
    assert!(sky(&mut d, at) == moon, "it turns, though nobody switched");
}

/// Typing goes to a game while it's in use, and to the prompt otherwise.
#[test]
fn keys_go_where_expected() {
    let mut d = Desk::new("Walk", WALKER);
    d.key(Key::Char('a'));
    d.focus_prompt();
    "/theme light".chars().for_each(|c| d.key(Key::Char(c)));
    let typed = d.shell.key(Key::Enter, d.rt.state());
    assert_eq!(typed, Some(Intent::User(Command::ThemeSet { name: "light".into() })));
    d.pass(1100);
    assert_eq!(d.data("Walk")["last"], "a");
    // An input in the app takes keys once it's focused.
    d.draw();
    d.key(Key::Tab);
    d.key(Key::Tab);
    "hi".chars().for_each(|c| d.key(Key::Char(c)));
    d.key(Key::Tab);
    let sent = d.shell.key(Key::Enter, d.rt.state());
    let Some(Intent::View { action, .. }) = sent else { panic!("{sent:?}") };
    assert_eq!(action["body"], "hi");
}

/// Broken apps are refused with the reason, and one that breaks later says so
/// and offers a way on, without hurting anything else.
#[test]
fn apps_that_break() {
    let mut rt = runtime();
    let save = |code: &str| Command::ViewSave { name: "a".into(), tree: None, code: Some(code.into()), file: None };
    let done = rt.submit(1000, Actor::User, save("function view() {\n return nope }")).unwrap();
    assert!(matches!(&done, Outcome::Rejected(why) if why.contains("line 2: nope isn't defined")), "{done:?}");
    let both = Command::ViewSave { name: "a".into(), tree: Some(Node::Divider), code: Some("x".into()), file: None };
    assert!(matches!(rt.submit(1000, Actor::User, both).unwrap(), Outcome::Rejected(_)));
    // A canvas with nothing on it is a slip, also without code.
    let blank = fos_json::from_value(fos_json::json!({"type": "canvas", "width": 9, "height": 9, "shapes": []})).unwrap();
    let blank = rt.submit(1000, Actor::User, Command::ViewSave { name: "a".into(), tree: Some(blank), code: None, file: None }).unwrap();
    assert!(matches!(&blank, Outcome::Rejected(why) if why.contains("nothing on it")), "{blank:?}");

    // It only breaks after a while, so trying it out finds nothing.
    let later = "let state = {n: 0}; let every = 20;\nfunction tick() { if (++state.n > 200) state.n.x.y = 1 }\nfunction view() { return [] }";
    let mut d = Desk::new("Late", later);
    let fine = d.draw();
    d.pass(6000);
    assert!(d.draw() != fine);
    d.key(Key::Tab);
    let fix = d.shell.key(Key::Enter, d.rt.state());
    let Some(Intent::View { action, .. }) = fix else { panic!("{fix:?}") };
    assert!(action["text"].as_str().unwrap().contains("line 2"), "{action}");

    // One that floods the system with commands is stopped.
    let flood = "let every = 20;\nfunction tick() { os({do: 'file.write', path: 'x', content: String(now())}) }\nfunction view() { return [] }";
    let mut d = Desk::new("Flood", flood);
    let before = d.rt.state().events;
    d.pass(20_000);
    // Each command is two events. It may give 30 at once, which is what a first look at a mailbox takes.
    assert!(d.rt.state().events - before < 75, "{}", d.rt.state().events - before);
    assert!(d.rt.state().views["Flood"].error.as_ref().unwrap().contains("too many commands"));
}

/// The agent, or anyone, can change an app's data or code while it runs.
#[test]
fn an_app_changed_from_outside() {
    let mut d = Desk::new("Walk", WALKER);
    d.key(Key::Right);
    d.pass(1100);
    let set = |values: fos_json::Value| Command::AppSet { name: "Walk".into(), values: values.as_object().unwrap().clone() };
    let done = d.rt.submit(d.now, Actor::User, set(fos_json::json!({"state.x": 100, "every": 50}))).unwrap();
    assert!(matches!(&done, Outcome::Done(why) if why.contains("state.x = 100")), "{done:?}");
    for wrong in [fos_json::json!({"stat.x": 1}), fos_json::json!({"state": 5}), fos_json::json!({"state.x.y": 1})] {
        let vars = d.rt.state().views["Walk"].vars.clone();
        assert!(matches!(d.rt.submit(d.now, Actor::User, set(wrong)).unwrap(), Outcome::Rejected(_)));
        assert_eq!(d.rt.state().views["Walk"].vars, vars);
    }
    d.key(Key::Right);
    d.pass(1100);
    assert_eq!(d.data("Walk")["x"], 110);
    let code = WALKER.replace("+= 10", "+= 1").replace("ticks: 0", "ticks: 0, extra: true");
    let save = Command::ViewSave { name: "Walk".into(), tree: None, code: Some(code), file: None };
    d.rt.submit(d.now, Actor::User, save).unwrap();
    d.key(Key::Right);
    d.pass(1100);
    assert_eq!((&d.data("Walk")["x"], &d.data("Walk")["extra"]), (&111.into(), &true.into()));
}

/// Going back in time on the History page, and bringing things back from there.
#[test]
fn going_back_in_time() {
    let mut d = Desk::new("Walker", WALKER);
    d.typed("/write plan first idea");
    for _ in 0..3 {
        d.key(Key::Right);
    }
    let then = d.rt.state().events;
    let was = d.data("Walker");
    assert_eq!(was["x"], 30);
    d.typed("/write plan second idea");
    d.key(Key::Right);
    d.pass(1500);
    d = d.restart();
    assert!(d.data("Walker")["ticks"].as_u64() > was["ticks"].as_u64());

    // Looking changes nothing.
    d.key(Key::F(3));
    d.draw();
    // Until the page has come in, with the caret in sight.
    while d.shell.glide(100) {}
    d.key(Key::Edit(Edit::Move(To::End)));
    let now = d.draw();
    // While something is typed, the arrows are for that.
    d.key(Key::Char('a'));
    d.key(Key::Left);
    assert_eq!(d.shell.moment(), None);
    d.key(Key::Right);
    d.key(Key::Backspace);
    for _ in 0..100 {
        d.key(Key::Left);
        if d.draw() == now {
            panic!("the past looks like the present at {:?} of {}", d.shell.moment(), d.rt.state().events);
        }
    }
    let files = |d: &Desk| d.rt.state().files.iter().map(|(p, f)| format!("{p}: {}", f.content)).collect::<Vec<_>>();
    assert_eq!(files(&d), ["plan: second idea"]);
    let events = d.rt.state().events;
    d.key(Key::Right);
    d.press(r#""see":"now""#);
    d.focus_prompt();
    // What was pressed is lit for a moment. Then the caret is in sight again.
    while d.shell.glide(100) {}
    d.key(Key::Edit(Edit::Move(To::End)));
    assert!(d.draw() == now && d.rt.state().events == events);

    // Step back to when the file was still the first one.
    let back = When { event: Some(then), ..Default::default() };
    let shown = |d: &mut Desk| {
        d.draw();
        let at = d.shell.moment();
        at.map(|n| d.rt.past(Moment::Event(n)).unwrap())
    };
    while shown(&mut d).is_none_or(|s| s.files.get("plan").is_none_or(|f| &*f.content != "first idea")) {
        d.key(Key::Left);
    }
    d.press(r#""file":"plan""#);
    assert_eq!(files(&d), ["plan: first idea"]);
    assert!(d.shell.moment().is_none(), "back in the present");

    // The app too, from outside.
    let done = d.rt.submit(d.now, Actor::User, Command::Rewind { point: back, file: None, view: Some("Walker".into()) }).unwrap();
    assert!(matches!(done, Outcome::Done(_)), "{done:?}");
    assert_eq!((&d.data("Walker")["x"], &d.data("Walker")["ticks"]), (&was["x"], &was["ticks"]));
    // It goes on from there, and undoing the undoing works as well.
    d.rt.submit(d.now, Actor::User, Command::ViewOpen { name: "Walker".into(), screen: None }).unwrap();
    d.key(Key::Right);
    assert_eq!(d.data("Walker")["x"], 40);
    // Everything, back to the very beginning, and then to before that.
    let full = d.rt.state().events;
    d.typed("/back 100000");
    assert!(d.rt.state().views.is_empty() && d.rt.state().files.is_empty());
    let point = When { event: Some(full), ..Default::default() };
    d.rt.submit(d.now, Actor::User, Command::Rewind { point, file: None, view: None }).unwrap();
    assert_eq!((files(&d), &d.data("Walker")["x"]), (vec!["plan: first idea".to_string()], &fos_json::json!(40)));
    let last = d.rt.state().chat.back().unwrap();
    assert!(last.text.starts_with("Everything is back as it was on"), "{last:?}");
}

/// What an app does by itself happens on the screen that shows it, whatever made it run.
#[test]
fn an_app_acts_where_it_is_seen() {
    let open = "os({do: 'view.open', name: 'other'})";
    let ask = "os({do: 'web.request', url: 'https://a.test/', tag: 'x'})";
    let apps = [
        format!("let every = 100; function tick() {{ {open} }}"),
        format!("let every = 60000; function tick() {{ {open} }}"),
        format!("function event(e) {{ if (e.type === 'theme') {open} }}"),
        format!("function event(e) {{ if (e.type === 'theme') {ask}; if (e.type === 'web') {open} }}"),
    ];
    for code in apps {
        let mut rt = runtime();
        let user = |rt: &mut Runtime<SimDisk>, screen, c| assert!(matches!(rt.submit_on(screen, 1000, Actor::User, c).unwrap(), Outcome::Done(_)));
        for (name, code) in [("app", code.as_str()), ("other", "")] {
            let code = Some(format!("{code} function view() {{ return {{type: 'text', text: 'x'}} }}"));
            user(&mut rt, 0, Command::ViewSave { name: name.into(), tree: None, code, file: None });
        }
        rt.network(1000, Some("here".into())).unwrap();
        assert!(rt.screen(1000, 1, true).unwrap());
        user(&mut rt, 1, Command::ViewOpen { name: "app".into(), screen: None });
        // The person goes on somewhere else.
        user(&mut rt, 0, Command::ThemeSet { name: "light".into() });
        for i in 0..5 {
            // Once it left the screen, it acts where the person is.
            if rt.state().open_on(1) != Some("app") {
                break;
            }
            let now = 1000 + i * 40_000;
            for s in rt.pump(now).unwrap() {
                rt.effect_done(now, s.id, EffectResult::Answer { status: 200, body: "x".into(), truncated: false }).unwrap();
            }
        }
        assert_eq!((rt.state().open_on(0), rt.state().open_on(1)), (None, Some("other")), "{code}");
    }
}

/// Going back brings back what every screen showed, and leaves alone those that weren't there yet.
#[test]
fn going_back_is_for_every_screen() {
    let mut rt = runtime();
    let open = |rt: &mut Runtime<SimDisk>, screen: u64, name: &str| {
        assert!(rt.screen(1000, screen, true).unwrap());
        rt.submit_on(screen, 1000, Actor::User, Command::ViewOpen { name: name.into(), screen: None }).unwrap();
    };
    for name in ["a", "b", "c"] {
        let code = Some("function view() { return {type: 'text', text: 'x'} }".into());
        rt.submit(1000, Actor::User, Command::ViewSave { name: name.into(), tree: None, code, file: None }).unwrap();
    }
    open(&mut rt, 0, "a");
    open(&mut rt, 1, "b");
    let event = Some(rt.state().events);
    for screen in 0..3 {
        open(&mut rt, screen, "c");
    }
    let point = When { event, ..Default::default() };
    let done = rt.submit_on(0, 2000, Actor::User, Command::Rewind { point, file: None, view: None }).unwrap();
    assert!(matches!(done, Outcome::Done(_)), "{done:?}");
    assert_eq!([0, 1, 2].map(|s| rt.state().open_on(s)), [Some("a"), Some("b"), Some("c")]);
    // From a screen that is newer than that, it shows what the person had on the one before.
    let done = rt.submit_on(2, 2000, Actor::User, Command::Rewind { point, file: None, view: None }).unwrap();
    assert!(matches!(done, Outcome::Done(_)), "{done:?}");
    assert_eq!(rt.state().open_on(2), Some("b"));
}

/// What happens on one screen stays there, and what has no place goes where the person was last.
#[test]
fn everything_has_its_screen() {
    let mut rt = runtime();
    let text = || Some("let n = 0; let every = 200; function tick() { n++ } function view() { return {type: 'text', text: 'x'} }".to_string());
    for name in ["a", "b"] {
        rt.submit(1000, Actor::User, Command::ViewSave { name: name.into(), tree: None, code: text(), file: None }).unwrap();
    }
    rt.submit(1000, Actor::User, Command::Prompt { text: "hello".into() }).unwrap();
    let turn = *rt.state().turns.keys().next().unwrap();
    assert!(model_request(rt.state(), &[], turn, None, fos_json::Value::Null).get("screens").is_none(), "one screen needs no list");
    for screen in 1..4 {
        assert!(rt.screen(1000, screen, true).unwrap());
    }
    // A button opens things where it was pressed.
    let open = fos_json::json!({"do": "view.open", "name": "a"});
    rt.submit_raw(2, 1000, "b", &open).unwrap();
    assert_eq!([0, 1, 2, 3].map(|s| rt.state().open_on(s)), [None, None, Some("a"), None]);
    // So that was the last one used, and an app that nobody sees opens things there.
    let code = "let every = 60000; function tick() { os({do: 'view.open', name: 'b'}) } function view() { return {type: 'text', text: 'x'} }";
    rt.submit_on(2, 1000, Actor::User, Command::ViewSave { name: "slow".into(), tree: None, code: Some(code.into()), file: None }).unwrap();
    rt.pump(1000).unwrap();
    rt.pump(70_000).unwrap();
    assert_eq!([0, 1, 2, 3].map(|s| rt.state().open_on(s)), [None, None, Some("b"), None]);
    // Someone whose screen is gone is taken to be there too.
    rt.submit_on(9, 70_000, Actor::User, Command::ViewOpen { name: "a".into(), screen: None }).unwrap();
    assert_eq!([0, 1, 2, 3].map(|s| rt.state().open_on(s)), [None, None, Some("a"), None]);
    // An app that comes back after a while waits for its turn.
    rt.pump(70_000).unwrap();
    rt.submit_on(2, 70_000, Actor::User, Command::ViewClose { screen: None }).unwrap();
    rt.pump(70_100).unwrap();
    rt.submit_on(2, 75_000, Actor::User, Command::ViewOpen { name: "a".into(), screen: None }).unwrap();
    let ticks = |rt: &Runtime<SimDisk>| rt.state().views["a"].vars["n"].as_u64().unwrap();
    let before = ticks(&rt);
    rt.pump(75_000).unwrap();
    assert_eq!(ticks(&rt), before);
    rt.pump(75_200).unwrap();
    assert_eq!(ticks(&rt), before + 1);
    // What is deleted is gone everywhere.
    rt.submit_on(3, 76_000, Actor::User, Command::ViewOpen { name: "a".into(), screen: None }).unwrap();
    rt.submit_on(0, 76_000, Actor::User, Command::ViewDelete { name: "a".into() }).unwrap();
    assert_eq!([0, 1, 2, 3].map(|s| rt.state().open_on(s)), [None; 4]);
}

/// An agent finds what was deleted and brings it back, and its work can be undone.
#[test]
fn an_agent_looks_back() {
    let mut rt = runtime();
    let user = |rt: &mut Runtime<SimDisk>, c| assert!(matches!(rt.submit(2000, Actor::User, c).unwrap(), Outcome::Done(_)));
    let write = |path: &str, content: &str| Command::FileWrite { path: path.into(), content: content.into() };
    user(&mut rt, write("todo", "milk"));
    user(&mut rt, write("poem", "roses are red"));
    user(&mut rt, Command::FileDelete { path: "poem".into() });
    user(&mut rt, Command::Prompt { text: "find my poem".into() });
    let step = |rt: &mut Runtime<SimDisk>, commands: fos_json::Value| -> Vec<String> {
        let s = start(rt, 3000);
        let n = commands.as_array().unwrap().len();
        let reply = fos_json::json!({"commands": commands});
        rt.effect_done(3000, s.id, EffectResult::Ok(reply.to_string())).unwrap();
        rt.state().turns.values().next().map(|t| t.feedback[t.feedback.len() - n..].iter().map(|f| f.text.clone()).collect()).unwrap_or_default()
    };
    let found = step(&mut rt, fos_json::json!([{"do": "history.find", "text": "Poem"}, {"do": "file.find", "text": "MILK"}]));
    let line = found[0].lines().find(|l| l.contains("deleted poem")).unwrap_or_else(|| panic!("{found:?}"));
    let event: u64 = line.split(' ').next().unwrap().parse().unwrap();
    assert!(found[1].contains("todo:1: milk"), "{found:?}");
    let seen = step(&mut rt, fos_json::json!([{"do": "history.read", "event": event - 1, "file": "poem"}, {"do": "history.read", "ago": 1}]));
    assert!(seen[0].contains("roses are red") && seen[1].contains("wrote poem"), "{seen:?}");
    let done = step(&mut rt, fos_json::json!([{"do": "rewind", "event": event - 1, "file": "poem"}, {"do": "file.write", "path": "todo", "content": "nothing"}, {"do": "file.write", "path": "new", "content": "x"}]));
    assert!(done[0].contains("poem is as it was"), "{done:?}");
    step(&mut rt, fos_json::json!([]));
    assert!(rt.state().turns.is_empty());
    // Someone changes one of them again. The rest can be undone.
    user(&mut rt, write("new", "mine now"));
    user(&mut rt, Command::Undo { turn: None });
    let files: Vec<_> = rt.state().files.iter().map(|(p, f)| (p.as_str(), &*f.content)).collect();
    assert_eq!(files, [("new", "mine now"), ("todo", "milk")]);
    // What is being erased isn't offered, and doesn't come back.
    let then = rt.state().clone();
    user(&mut rt, Command::FileErase { path: "todo".into() });
    assert!(then.differs(rt.state()).0.is_empty());
    let point = When { event: Some(then.events), ..Default::default() };
    let back = rt.submit(2000, Actor::User, Command::Rewind { point, file: Some("todo".into()), view: None }).unwrap();
    assert!(matches!(&back, Outcome::Rejected(why) if why.contains("being erased")), "{back:?}");
    let undone = rt.submit(2000, Actor::User, Command::Undo { turn: Some(1) }).unwrap();
    assert!(matches!(undone, Outcome::Rejected(_)), "{undone:?}");
}

/// A reply is saved as a whole, but what it did first is already the past for what it does next.
#[test]
fn an_agent_goes_back_within_its_own_reply() {
    let write = |content: &str| fos_json::json!({"do": "file.write", "path": "a", "content": content});
    let reply = |more: Option<fos_json::Value>| {
        let mut rt = runtime();
        rt.submit(2000, Actor::User, Command::FileWrite { path: "a".into(), content: "before".into() }).unwrap();
        rt.submit(2000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
        let s = start(&mut rt, 3000);
        let commands: Vec<_> = [write("one"), write("two")].into_iter().chain(more).collect();
        rt.effect_done(3000, s.id, EffectResult::Ok(fos_json::json!({"commands": commands}).to_string())).unwrap();
        rt
    };
    let a = |s: &State| s.files.get("a").map(|f| f.content.to_string());
    // Events have the same numbers each time, so look where the first one is.
    let mut rt = reply(None);
    let n = (1..rt.state().events).find(|n| rt.past(Moment::Event(*n)).is_some_and(|s| a(&s).as_deref() == Some("one"))).unwrap();
    let rt = reply(Some(fos_json::json!({"do": "rewind", "event": n, "file": "a"})));
    assert_eq!(a(rt.state()).as_deref(), Some("one"));
}

/// Going back to before a timer went off sets it again only if it's still to come.
#[test]
fn a_timer_never_goes_off_twice() {
    let mut rt = runtime();
    for (secs, label) in [(5, "tea"), (500, "cake")] {
        rt.submit(2000, Actor::User, Command::TimerSet { secs, label: label.into() }).unwrap();
    }
    let point = When { event: Some(rt.state().events), ..Default::default() };
    rt.pump(10_000).unwrap();
    let cake = *rt.state().timers.keys().next().unwrap();
    rt.submit(10_000, Actor::User, Command::TimerCancel { id: cake }).unwrap();
    assert!(rt.state().timers.is_empty());
    rt.submit(11_000, Actor::User, Command::Rewind { point, file: None, view: None }).unwrap();
    let set: Vec<_> = rt.state().timers.values().map(|t| t.label.as_str()).collect();
    assert_eq!(set, ["cake"]);
}

/// Undoing a request leaves a view alone that someone saved after it.
#[test]
fn undo_keeps_a_view_that_changed_since() {
    for changed in [false, true] {
        let mut rt = runtime();
        let save = |code: &str| Command::ViewSave { name: "v".into(), tree: None, code: Some(format!("function view() {{ return {{type: 'text', text: '{code}'}} }}")), file: None };
        let user = |rt: &mut Runtime<SimDisk>, c| assert!(matches!(rt.submit(4000, Actor::User, c).unwrap(), Outcome::Done(_)));
        user(&mut rt, save("first"));
        user(&mut rt, Command::Prompt { text: "go".into() });
        let s = start(&mut rt, 5000);
        let view = fos_json::to_value(save("of the agent"));
        let commands = [view, fos_json::json!({"do": "file.write", "path": "f", "content": "x"})];
        rt.effect_done(5000, s.id, EffectResult::Ok(fos_json::json!({"done": true, "commands": commands}).to_string())).unwrap();
        assert!(rt.state().files.contains_key("f") && rt.state().turns.is_empty(), "{:?}", rt.state().turns);
        if changed {
            user(&mut rt, save("mine"));
        }
        user(&mut rt, Command::Undo { turn: None });
        assert!(!rt.state().files.contains_key("f"));
        let code = rt.state().views["v"].code.clone();
        assert!(code.contains(if changed { "mine" } else { "first" }), "{code}");
    }
}

/// What is offered to undo is what can be undone, whatever came in between.
#[test]
fn undo_is_offered_when_it_works() {
    let names = |rt: &Runtime<SimDisk>| rt.state().files.keys().cloned().collect::<Vec<_>>();
    let undo = |rt: &mut Runtime<SimDisk>| matches!(rt.submit(9000, Actor::User, Command::Undo { turn: Some(1) }).unwrap(), Outcome::Done(_));
    let write = |path: &str| fos_json::json!({"do": "file.write", "path": path, "content": path});
    let ask = |commands: fos_json::Value, done: bool| {
        let mut rt = runtime();
        rt.submit(2000, Actor::User, Command::FileWrite { path: "a".into(), content: "before".into() }).unwrap();
        rt.submit(2000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
        let s = start(&mut rt, 3000);
        assert_eq!(s.kind, EffectKind::Model { turn: 1 });
        rt.effect_done(3000, s.id, EffectResult::Ok(fos_json::json!({"done": done, "commands": commands}).to_string())).unwrap();
        rt
    };

    // A file can arrive when the request is long over, and after someone else changed another.
    let mut rt = ask(fos_json::json!([write("a"), write("b"), {"do": "web.request", "url": "https://a.test/", "save": "late"}]), true);
    let web = start(&mut rt, 4000);
    assert!(rt.state().turns.is_empty());
    assert!(undo(&mut rt) && !rt.state().undoable(1) && !undo(&mut rt));
    rt.submit(5000, Actor::User, Command::FileWrite { path: "a".into(), content: "mine".into() }).unwrap();
    rt.effect_done(6000, web.id, EffectResult::Answer { status: 200, body: "x".into(), truncated: false }).unwrap();
    assert_eq!(names(&rt), ["a", "late"]);
    assert!(rt.state().undoable(1) && undo(&mut rt) && !rt.state().undoable(1));
    assert_eq!(names(&rt), ["a"], "what is mine stays");

    // It arrives over what someone wrote meanwhile. Then that comes back, and not what was there first.
    let mut rt = ask(fos_json::json!([write("late"), {"do": "web.request", "url": "https://a.test/", "save": "late"}]), true);
    let web = start(&mut rt, 4000);
    rt.submit(5000, Actor::User, Command::FileWrite { path: "late".into(), content: "mine".into() }).unwrap();
    rt.effect_done(6000, web.id, EffectResult::Answer { status: 200, body: "x".into(), truncated: false }).unwrap();
    assert_eq!(&*rt.state().files["late"].content, "x");
    assert!(undo(&mut rt));
    assert_eq!(&*rt.state().files["late"].content, "mine");

    // After going back with everything, there is nothing left of it to undo.
    let mut rt = ask(fos_json::json!([write("a")]), true);
    let point = When { event: Some(rt.state().finished[0].first - 1), ..Default::default() };
    rt.submit(7000, Actor::User, Command::Rewind { point, file: None, view: None }).unwrap();
    assert!(!rt.state().undoable(1));

    // But when the agent did that itself, that can be undone.
    let rt = ask(fos_json::json!([write("a"), {"do": "rewind", "event": 1}]), true);
    assert!(names(&rt).is_empty());
    assert!(rt.state().undoable(1), "{:?}", rt.state().did(1));

    // Someone wrote over all that the last request did, so undo is about the one before.
    let more = |rt: &mut Runtime<SimDisk>, command: fos_json::Value| {
        rt.submit(7000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
        let s = start(rt, 7000);
        rt.effect_done(7000, s.id, EffectResult::Ok(fos_json::json!({"done": true, "commands": [command]}).to_string())).unwrap();
        rt.state().finished.back().unwrap().turn
    };
    let user = |rt: &mut Runtime<SimDisk>, c| assert!(matches!(rt.submit(8000, Actor::User, c).unwrap(), Outcome::Done(_)));
    let mut rt = ask(fos_json::json!([write("a")]), true);
    let last = more(&mut rt, write("b"));
    user(&mut rt, Command::FileWrite { path: "b".into(), content: "mine".into() });
    assert!(rt.state().undoable(1) && !rt.state().undoable(last));
    user(&mut rt, Command::Undo { turn: None });
    assert_eq!((&*rt.state().files["a"].content, &*rt.state().files["b"].content), ("before", "mine"));

    // An undo by the agent is a change like any other, and what it undid is there again after it.
    let mut rt = ask(fos_json::json!([write("a")]), true);
    let last = more(&mut rt, fos_json::json!({"do": "undo", "turn": 1}));
    assert!(!rt.state().undoable(1) && rt.state().undoable(last));
    user(&mut rt, Command::Undo { turn: None });
    assert_eq!(&*rt.state().files["a"].content, "a");
    assert!(rt.state().undoable(1) && !rt.state().undone(1) && rt.state().undone(last));
    user(&mut rt, Command::Undo { turn: None });
    assert_eq!(&*rt.state().files["a"].content, "before");
    // It stays undone when life goes on, but not when going back to what it was.
    user(&mut rt, Command::FileWrite { path: "a".into(), content: "mine".into() });
    assert!(rt.state().undone(1) && !rt.state().undoable(1));
    let point = When { event: Some(rt.state().finished[0].last), ..Default::default() };
    user(&mut rt, Command::Rewind { point, file: Some("a".into()), view: None });
    assert!(!rt.state().undone(1) && rt.state().undoable(1));

    // A file that is erased for good doesn't come back, not even empty.
    let mut rt = ask(fos_json::json!([{"do": "file.delete", "path": "a"}]), true);
    assert!(rt.state().undoable(1));
    let last = more(&mut rt, write("a"));
    user(&mut rt, Command::FileErase { path: "a".into() });
    assert!(!rt.state().undoable(1) && !rt.state().undoable(last));

    // What a person does in an app is theirs, but what the app does by itself isn't.
    let code = "let state = {n: 0, items: []}; let every = 100; function tick() { state.n++ }
        function view() { return [{type: 'button', label: 'Add', action: () => state.items.push('milk')}] }";
    let app = fos_json::json!({"do": "view.save", "name": "Todo", "code": code});
    let other = "function view() { return [{type: 'button', label: 'Go', action: () => os({do: 'app.press', name: 'Todo', button: 'Add', n: 0})}] }";
    for by in [None, Some(("Todo", "Add")), Some(("Other", "Go"))] {
        let used = by.is_some();
        let mut rt = ask(fos_json::json!([app, {"do": "view.open", "name": "Todo"}]), true);
        for n in 0..50 {
            rt.pump(5000 + n * 100).unwrap();
        }
        assert!(rt.state().views["Todo"].vars["state"]["n"].as_u64() > Some(5));
        if let Some((name, button)) = by {
            user(&mut rt, Command::ViewSave { name: "Other".into(), tree: None, code: Some(other.into()), file: None });
            let press = fos_json::from_value(fos_json::json!({"button": button})).unwrap();
            user(&mut rt, Command::AppPress { name: name.into(), press });
            assert_eq!(rt.state().views["Todo"].vars["state"]["items"][0], "milk");
        }
        assert_eq!((rt.state().undoable(1), undo(&mut rt)), (!used, !used));
        assert_eq!(rt.state().views.contains_key("Todo"), used);
    }

    // So much happened during the request that its start is in another part of the log.
    let mut rt = ask(fos_json::json!([write("a"), write("late"), {"do": "web.request", "url": "https://a.test/", "save": "late"}]), true);
    let web = start(&mut rt, 4000);
    user(&mut rt, Command::FileWrite { path: "late".into(), content: "mine".into() });
    for n in 0..1500 {
        user(&mut rt, Command::FileWrite { path: "big".into(), content: format!("{n}").repeat(1500) });
        rt.pump(8000).unwrap();
    }
    rt.effect_done(8000, web.id, EffectResult::Answer { status: 200, body: "x".into(), truncated: false }).unwrap();
    assert!(undo(&mut rt));
    assert_eq!((&*rt.state().files["a"].content, &*rt.state().files["late"].content), ("before", "mine"));

    // Bringing back one file by hand isn't the same as undoing all of it.
    let mut rt = ask(fos_json::json!([write("a"), write("b")]), true);
    let point = When { event: Some(rt.state().finished[0].first - 1), ..Default::default() };
    assert!(matches!(rt.submit(4000, Actor::User, Command::Rewind { point, file: Some("a".into()), view: None }).unwrap(), Outcome::Done(_)));
    assert_eq!(names(&rt), ["a", "b"]);
    assert!(rt.state().undoable(1) && undo(&mut rt) && !rt.state().undoable(1));
    assert_eq!(names(&rt), ["a"]);

    // One that is still worked on can be undone, and again if it does more.
    let mut rt = ask(fos_json::json!([write("a")]), false);
    assert!(rt.state().undoable(1) && undo(&mut rt) && !rt.state().undoable(1));
    let s = start(&mut rt, 9000);
    rt.effect_done(9000, s.id, EffectResult::Ok(fos_json::json!({"done": true, "commands": [write("b")]}).to_string())).unwrap();
    assert!(rt.state().turns.is_empty() && rt.state().undoable(1) && undo(&mut rt));
    assert_eq!(&*rt.state().files["a"].content, "before");
    assert!(names(&rt) == ["a"] && !rt.state().undoable(1));
}

/// What requests changed can't fill the memory. Undo says when it doesn't know all of it.
#[test]
fn only_so_much_is_remembered_to_undo() {
    let mut rt = runtime();
    let mut ask = |files: usize| {
        rt.submit(2000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
        for part in (0..files).collect::<Vec<_>>().chunks(20) {
            let id = start(&mut rt, 2000).id;
            let commands: Vec<_> = part.iter().map(|n| fos_json::json!({"do": "file.write", "path": format!("f{n}"), "content": files.to_string()})).collect();
            let reply = fos_json::json!({"done": part.contains(&(files - 1)), "commands": commands});
            rt.effect_done(2000, id, EffectResult::Ok(reply.to_string())).unwrap();
        }
        assert!(rt.state().turns.is_empty());
        rt.state().clone()
    };
    let known = |s: &State| s.finished.iter().map(|f| (f.did.changed.len(), f.did.more)).collect::<Vec<_>>();
    assert_eq!(known(&ask(510)), [(500, true)]);
    assert_eq!(known(&ask(400)), [(500, true), (400, false)]);
    assert_eq!(known(&ask(300)), [(0, true), (400, false), (300, false)]);
}

/// Requests change the same things over and over, and undo each other. Undoing
/// one after the other always ends at the start.
#[test]
fn undoing_everything_ends_at_the_start() {
    let (mut all, mut nested) = (0, 0);
    for seed in 0..400 {
        let mut rng = Rng::new(seed);
        let mut rt = runtime();
        let user = |rt: &mut Runtime<SimDisk>, c| matches!(rt.submit(2000, Actor::User, c).unwrap(), Outcome::Done(_));
        let code = "let state = {n: 0}; function view() { return [{type: 'text', text: String(state.n)}] }";
        let app = |n: u64| fos_json::json!({"do": "view.save", "name": "app", "code": format!("{code} // {n}")});
        if rng.below(2) == 0 {
            user(&mut rt, Command::FileWrite { path: "a".into(), content: "mine".into() });
            user(&mut rt, fos_json::from_value(app(0)).unwrap());
        }
        let look = |s: &State| -> Vec<(String, String)> {
            let views = s.views.iter().map(|(n, v)| (n.clone(), format!("{}{}", v.code, v.vars)));
            s.files.iter().map(|(p, f)| (p.clone(), f.content.to_string())).chain(views).collect()
        };
        let start_of = look(rt.state());
        for _ in 0..1 + rng.below(6) {
            let mut commands = vec![];
            for _ in 0..1 + rng.below(4) {
                let path = *rng.pick(&["a", "b"]);
                commands.push(match rng.below(7) {
                    0..=2 => fos_json::json!({"do": "file.write", "path": path, "content": rng.below(3).to_string()}),
                    3 => fos_json::json!({"do": "file.delete", "path": path}),
                    4 => app(rng.below(3)),
                    5 => fos_json::json!({"do": "app.set", "name": "app", "values": {"state.n": rng.below(3)}}),
                    _ => fos_json::json!({"do": "undo"}),
                });
            }
            nested += commands.iter().any(|c| c["do"] == "undo") as u32;
            rt.submit(2000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
            let s = start(&mut rt, 2000);
            rt.effect_done(2000, s.id, EffectResult::Ok(fos_json::json!({"done": true, "commands": commands}).to_string())).unwrap();
            // If something didn't work, it gets to see that.
            if !rt.state().turns.is_empty() {
                let s = start(&mut rt, 2000);
                rt.effect_done(2000, s.id, EffectResult::Ok(fos_json::json!({"done": true}).to_string())).unwrap();
            }
        }
        let mut times = 0;
        // From last to first, or in any order.
        let last_first = rng.below(2) == 0;
        loop {
            let offered: Vec<u64> = rt.state().finished.iter().map(|f| f.turn).filter(|t| rt.state().undoable(*t)).collect();
            if offered.is_empty() {
                break;
            }
            let turn = (!last_first).then(|| *rng.pick(&offered));
            assert!(user(&mut rt, Command::Undo { turn }), "seed {seed}");
            times += 1;
            assert!(times < 100, "seed {seed}: it never ends");
        }
        all += times;
        assert_eq!(look(rt.state()), start_of, "seed {seed}");
    }
    assert!(all > 400 && nested > 100, "{all} {nested}");
}

/// Bringing files back counts as storage too.
#[test]
fn going_back_stops_when_storage_is_full() {
    let mut rt = runtime();
    let done = |o: Outcome| matches!(o, Outcome::Done(_));
    let content = "x".repeat(10_000);
    let write = |rt: &mut Runtime<SimDisk>, path: String| rt.submit(2000, Actor::User, Command::FileWrite { path, content: content.clone() }).unwrap();
    let fits = (0..1000).take_while(|n| done(write(&mut rt, format!("a{n:03}")))).count();
    let (most, then) = (rt.state().stored_bytes(), rt.state().events);
    assert!((3..1000).contains(&fits));
    for n in 0..fits {
        assert!(done(rt.submit(2000, Actor::User, Command::FileDelete { path: format!("a{n:03}") }).unwrap()));
    }
    for n in 0..fits - 1 {
        assert!(done(write(&mut rt, format!("b{n:03}"))));
    }
    // There is room for one.
    for n in 0..fits {
        let point = When { event: Some(then), ..Default::default() };
        let back = rt.submit(2000, Actor::User, Command::Rewind { point, file: Some(format!("a{n:03}")), view: None }).unwrap();
        assert!(if n == 0 { done(back) } else { matches!(&back, Outcome::Rejected(why) if why.contains("full")) }, "file {n}");
        assert!(rt.state().stored_bytes() <= most);
    }

    // Where someone moved the maps of a view stays when it goes back, so that makes no room.
    let mut rt = runtime();
    let budget = fos_log::Log::open(runtime().into_device()).ok().unwrap().log.capacity_bytes() as usize / 4;
    let run = |rt: &mut Runtime<SimDisk>, what: fos_json::Value| rt.submit(2000, Actor::User, fos_json::from_value(what).unwrap()).unwrap();
    let long = json!({"type": "text", "text": "x".repeat(2000)});
    let fits = (0..1000).take_while(|n| done(run(&mut rt, json!({"do": "view.save", "name": format!("v{n:03}"), "tree": long})))).count();
    let then = rt.state().events;
    let maps: Vec<_> = (0..4).map(|m| json!({"type": "map", "name": format!("m{m}"), "center": [48, 2]})).collect();
    for n in 0..fits {
        let name = format!("v{n:03}");
        assert!(done(run(&mut rt, json!({"do": "view.save", "name": name, "tree": {"type": "column", "children": maps}}))));
        for m in 0..4 {
            assert!(done(run(&mut rt, json!({"do": "map.move", "name": name, "map": format!("m{m}"), "center": [50, 2]}))));
        }
    }
    let all = run(&mut rt, json!({"do": "rewind", "event": then}));
    assert!(matches!(&all, Outcome::Rejected(why) if why.contains("full")), "{} of {budget}", rt.state().stored_bytes());
    let mut back = 0;
    while done(run(&mut rt, json!({"do": "rewind", "event": then, "view": format!("v{back:03}")}))) {
        assert!(rt.state().stored_bytes() <= budget);
        back += 1;
    }
    assert!(back > 0 && back < fits, "{back} of {fits}");
}

/// The pill opens into the conversation, which leads to every page.
#[test]
fn the_pill_opens_and_leads_everywhere() {
    let mut d = Desk::new("Walk", WALKER);
    let settle = |d: &mut Desk| {
        d.draw();
        while d.shell.glide(100) {}
        d.draw()
    };
    let closed = settle(&mut d);
    // The app has the keys, so the first press only takes them back.
    d.key(Key::Agent);
    d.key(Key::Agent);
    let open = settle(&mut d);
    assert!(open != closed);
    // Arrows now scroll the conversation instead of moving the app.
    d.key(Key::Right);
    assert_eq!(d.data("Walk")["x"], 0);
    // A click beside it closes it, and does nothing else.
    let click = d.shell.click(300, 200, d.rt.state());
    assert_eq!(click, None);
    settle(&mut d);
    // A click on the pill is only for typing. The button at its end opens it
    // again, and its first button is Home.
    assert_eq!(d.shell.click(W / 2, H - 40, d.rt.state()), None);
    assert!(settle(&mut d) != open);
    assert_eq!(d.shell.click(W / 2 + 193, H - 40, d.rt.state()), None);
    assert!(settle(&mut d) == open);
    let mut home = None;
    for y in (0..H).step_by(10) {
        if home.is_none() && d.rt.state().open_on(0).is_some() {
            d.shell.click(W / 2 - 280, y, d.rt.state());
            d.pass(0);
            home = d.rt.state().open_on(0).is_none().then_some(y);
            if home.is_none() && settle(&mut d) != open {
                d.shell.click(W / 2 + 193, H - 40, d.rt.state());
                settle(&mut d);
            }
        }
    }
    assert!(home.is_some(), "no way home");
    // The name of a page is enough to get there, without a model.
    "walk".chars().for_each(|c| d.key(Key::Char(c)));
    d.key(Key::Enter);
    assert_eq!(d.rt.state().open_on(0), Some("Walk"));
    assert!(d.rt.state().turns.is_empty());
}

/// Asking for something shows the screen again, and asking for nothing doesn't.
#[test]
fn asking_closes_the_conversation() {
    let mut d = Desk::new("Walk", WALKER);
    let look = |d: &mut Desk| {
        d.draw();
        while d.shell.glide(100) {}
        // Whenever this is, the caret is in sight.
        d.key(Key::Edit(Edit::Move(To::End)));
        d.draw()
    };
    d.focus_prompt();
    let closed = look(&mut d);
    d.key(Key::Agent);
    let open = look(&mut d);
    d.key(Key::Enter);
    assert!(look(&mut d) == open && open != closed);
    "/theme light".chars().for_each(|c| d.key(Key::Char(c)));
    d.key(Key::Enter);
    assert!(look(&mut d) == closed);
    for (typed, millionths) in [("/budget 2", 2_000_000), ("/budget $0.5", 500_000), ("/budget much", 500_000), ("/budget 0", 500_000)] {
        d.key(Key::Agent);
        typed.chars().for_each(|c| d.key(Key::Char(c)));
        d.key(Key::Enter);
        assert_eq!(d.rt.state().budget, millionths, "{typed}");
        d.focus_prompt();
    }
}

/// The prompt and an app's input behave like text anywhere else.
#[test]
fn typing_is_like_anywhere_else() {
    let mut d = Desk::new("Walk", WALKER);
    let word = |d: &mut Desk, s: &str| s.chars().for_each(|c| d.key(Key::Char(c)));
    let edit = |d: &mut Desk, all: &[Edit]| all.iter().for_each(|e| d.key(Key::Edit(*e)));
    // What pressing Enter sends, from the prompt.
    let asked = |d: &mut Desk| match d.shell.key(Key::Enter, d.rt.state()) {
        Some(Intent::User(Command::Prompt { text })) => text,
        other => panic!("{other:?}"),
    };
    d.focus_prompt();

    word(&mut d, "buy some lémons");
    edit(&mut d, &[Edit::Erase(To::WordLeft)]);
    word(&mut d, "milk");
    edit(&mut d, &[Edit::Move(To::Start), Edit::Erase(To::WordRight)]);
    word(&mut d, "drink");
    assert_eq!(asked(&mut d), "drink some milk");

    // The arrows are for the text now, and not for the app.
    word(&mut d, "né");
    (0..3).for_each(|_| d.key(Key::Left));
    word(&mut d, "o");
    d.key(Key::Right);
    d.key(Key::Right);
    d.key(Key::Backspace);
    assert_eq!(d.data("Walk")["x"], 0);
    assert_eq!(asked(&mut d), "on");

    // Typing replaces what is selected, and an arrow goes to its edge.
    word(&mut d, "one two");
    edit(&mut d, &[Edit::Select(To::WordLeft), Edit::Cut, Edit::Move(To::Start), Edit::Paste, Edit::Paste]);
    edit(&mut d, &[Edit::Select(To::Left)]);
    d.key(Key::Left);
    word(&mut d, "-");
    assert_eq!(asked(&mut d), "twotw-oone");
    word(&mut d, "gone");
    edit(&mut d, &[Edit::All, Edit::Copy]);
    word(&mut d, "x");
    edit(&mut d, &[Edit::Paste]);
    assert_eq!(asked(&mut d), "xgone");
    word(&mut d, "gone");
    edit(&mut d, &[Edit::Select(To::Start), Edit::Erase(To::Left)]);
    assert_eq!(d.shell.key(Key::Enter, d.rt.state()), None);

    // With the mouse: a click places the caret, a drag selects, and two clicks take a word.
    let left = W / 2 - 220 + 52;
    word(&mut d, "abc def");
    d.draw();
    d.shell.click(left - 9, H - 47, d.rt.state());
    word(&mut d, "1");
    d.draw();
    d.shell.click(W / 2 + 100, H - 47, d.rt.state());
    d.shell.drag(-50, H - 47);
    d.shell.drag(left, 0);
    word(&mut d, "2");
    assert_eq!(asked(&mut d), "2");
    word(&mut d, "abc def");
    d.draw();
    for wait in [0, 5000, 100] {
        d.shell.glide(wait);
        d.shell.click(left + 5, H - 47, d.rt.state());
        d.shell.drag(left + 6, H - 47);
    }
    word(&mut d, "x");
    assert_eq!(asked(&mut d), "x def");

    // The same in an input of the app. Tab selects what is in it.
    d.draw();
    d.key(Key::Tab);
    d.key(Key::Tab);
    word(&mut d, "hello you");
    d.draw();
    edit(&mut d, &[Edit::Erase(To::WordLeft)]);
    word(&mut d, "me");
    d.draw();
    d.key(Key::BackTab);
    d.key(Key::Tab);
    edit(&mut d, &[Edit::Copy]);
    word(&mut d, "oh, ");
    edit(&mut d, &[Edit::Paste]);
    d.draw();
    d.key(Key::Tab);
    let sent = d.shell.key(Key::Enter, d.rt.state());
    let Some(Intent::View { action, .. }) = sent else { panic!("{sent:?}") };
    assert_eq!(action["body"], "oh, hello me");

    // However long it is, the caret can be seen and everything keeps to its limit.
    d.focus_prompt();
    "wide words ".repeat(400).chars().for_each(|c| drop(d.shell.key(Key::Char(c), d.rt.state())));
    let end = d.draw();
    edit(&mut d, &[Edit::Move(To::Start)]);
    assert!(d.draw() != end);
    d.key(Key::Char('!'));
    assert!(asked(&mut d).len() <= 2000);
}

/// A small game sits in the middle, and a wide one still fits.
#[test]
fn pictures_sit_in_the_middle() {
    for (width, left, right) in [(300, W / 2 - 200, W / 2 + 100), (600, W / 2 - 300, W / 2 + 300), (3000, 100, W - 100)] {
        let code = format!(
            "function view() {{ return [{{type: 'heading', text: 'A'}}, {{type: 'canvas', width: {width}, height: 300, background: '#ff0000', shapes: []}}, {{type: 'button', label: 'Go', action: () => 0}}] }}"
        );
        let px = Desk::new("Pic", &code).draw();
        let red: Vec<i32> = (0..px.len()).filter(|i| px[*i] == 0xff0000).map(|i| i as i32 % W).collect();
        assert_eq!((*red.iter().min().unwrap(), *red.iter().max().unwrap() + 1), (left, right), "{width}");
    }
}

/// Whatever a view draws, the agent and the status line are on top of it.
#[test]
fn nothing_covers_the_agent() {
    let code = "function view() { return [{type: 'canvas', width: 4000, height: 4000, background: '#ff0000', shapes: []}] }";
    let mut d = Desk::new("Red", code);
    let px = d.draw();
    let red = |x: i32, y: i32| px[(y * W + x) as usize] == 0xff0000;
    assert!(red(W / 2, H / 2));
    assert!((0..40).all(|y| (0..W).all(|x| !red(x, y))));
    assert!((W / 2 - 200..W / 2 + 200).all(|x| !red(x, H - 40)));
}

/// Cards light up when an agent changed them, and only those.
#[test]
fn what_the_agent_changed_glows() {
    let mut rt = runtime();
    let (mut fonts, mut px) = (Fonts::new(), vec![0u32; (W * H) as usize]);
    let mut shell = Shell::new(rt.state());
    let tree = |a: &str, b: &str| {
        let stat = |v: &str| fos_json::json!({"type": "stat", "label": "x", "value": v});
        fos_json::json!({"type": "column", "children": [{"type": "row", "children": [stat(a), stat(b)]}]})
    };
    // How much of the left and the right half is in the colour of the glow's edge.
    let mut glowing = |rt: &Runtime<SimDisk>, shell: &mut Shell| {
        shell.draw(rt.state(), 1000, STATUS, &mut Canvas::new(&mut px, W, H, W as usize), &mut fonts);
        let lit = |i: &usize| px[*i] == Theme::LIGHT.fills[0] && (*i as i32 / W) < 300;
        let (left, right): (Vec<_>, Vec<_>) = (0..px.len()).filter(lit).partition(|i| (*i as i32 % W) < W / 2);
        (left.len() > 100, right.len() > 100)
    };
    let save = |tree: fos_json::Value| Command::ViewSave { name: "a".into(), tree: fos_json::from_value(tree).unwrap(), code: None, file: None };
    rt.submit(1000, Actor::User, save(tree("1", "2"))).unwrap();
    rt.submit(1000, Actor::User, Command::ViewOpen { name: "a".into(), screen: None }).unwrap();
    assert_eq!(glowing(&rt, &mut shell), (false, false));
    while shell.glide(100) {}
    rt.submit(1000, Actor::User, save(tree("3", "2"))).unwrap();
    assert_eq!(glowing(&rt, &mut shell), (false, false), "a person did that");

    rt.submit(1000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
    let model = start(&mut rt, 1000);
    let reply = fos_json::json!({"commands": [{"do": "view.save", "name": "a", "tree": tree("3", "4")}], "done": true});
    rt.effect_done(1000, model.id, EffectResult::Ok(reply.to_string())).unwrap();
    assert_eq!(glowing(&rt, &mut shell), (false, true));
    while shell.glide(100) {}
    assert_eq!(glowing(&rt, &mut shell), (false, false), "it fades");
}

/// After asking, the words stay in sight until there is an answer. Then the new
/// page comes in from below, glowing, instead of being there all at once.
#[test]
fn it_shows_what_happens_after_asking() {
    let mut rt = runtime();
    let mut shell = Shell::new(rt.state());
    let (mut fonts, mut px) = (Fonts::new(), vec![0u32; (W * H) as usize]);
    let mut look = |rt: &Runtime<SimDisk>, shell: &mut Shell, saying: Option<&str>| {
        shell.draw(rt.state(), 1000, Status { saying, ..STATUS }, &mut Canvas::new(&mut px, W, H, W as usize), &mut fonts);
        px.clone()
    };
    rt.submit(1000, Actor::User, Command::Tour { on: false }).unwrap();
    look(&rt, &mut shell, None);
    let bubble = |px: &[u32]| px[((H - 110) * W) as usize..((H - 90) * W) as usize].to_vec();
    // The f in the pill and the light in the room move too, so compare two requests.
    let asked = ["one", "another"].map(|text| {
        let mut rt = runtime();
        rt.submit(1000, Actor::User, Command::Tour { on: false }).unwrap();
        let mut shell = Shell::new(rt.state());
        rt.submit(1000, Actor::User, Command::Prompt { text: text.into() }).unwrap();
        for _ in 0..40 {
            look(&rt, &mut shell, None);
            shell.glide(50);
        }
        let waiting = bubble(&look(&rt, &mut shell, None));
        look(&rt, &mut shell, Some("Here"));
        for _ in 0..40 {
            shell.glide(50);
        }
        let answering = bubble(&look(&rt, &mut shell, Some("Here")));
        (waiting, answering)
    });
    assert!(asked[0].0 != asked[1].0, "the request isn't there");
    assert!(asked[0].1 == asked[1].1, "it's still there next to the answer");

    rt.submit(1000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
    look(&rt, &mut shell, None);
    let model = start(&mut rt, 1000);
    let reply = r#"{"commands": [{"do": "view.save", "name": "a", "tree": {"type": "card", "title": "A", "children": []}}, {"do": "view.open", "name": "a"}], "done": true}"#;
    rt.effect_done(1000, model.id, EffectResult::Ok(reply.into())).unwrap();
    let top = |px: &[u32]| px.iter().position(|p| *p == Theme::LIGHT.fills[0]).map(|i| i as i32 / W);
    assert_eq!(top(&look(&rt, &mut shell, None)), None, "it was there at once");
    // The upper edge of the card is the most amber line up there.
    let edge = |px: &[u32]| {
        let amber = |y: &i32| px[(y * W + W / 2) as usize] as i32;
        (0..100).rev().max_by_key(|y| (amber(y) >> 16 & 0xff) - (amber(y) & 0xff)).unwrap()
    };
    let (mut tops, mut lit) = (vec![], false);
    // Once it's there, it glows at its brightest.
    while !lit && shell.glide(16) {
        let px = look(&rt, &mut shell, None);
        lit = top(&px).is_some();
        tops.push(edge(&px));
    }
    assert!(lit, "it doesn't glow");
    while shell.glide(100) {
        look(&rt, &mut shell, None);
    }
    tops.dedup();
    assert!(tops.len() > 2 && tops.is_sorted_by(|a, b| a > b), "it doesn't come up: {tops:?}");

    // Opened again later, it isn't new.
    shell.key(Key::F(1), rt.state());
    look(&rt, &mut shell, None);
    rt.submit(1000, Actor::User, Command::ViewClose { screen: None }).unwrap();
    look(&rt, &mut shell, None);
    rt.submit(1000, Actor::User, Command::ViewOpen { name: "a".into(), screen: None }).unwrap();
    while shell.glide(16) {
        assert_eq!(top(&look(&rt, &mut shell, None)), None);
    }
}

/// On the narrowest phone, what goes wrong stays in the status line, and the time makes room for it.
#[test]
fn the_status_line_keeps_what_matters() {
    const PHONE: i32 = 320;
    let mut rt = runtime();
    rt.network(1000, None).unwrap();
    for n in 0..3 {
        rt.submit(1000, Actor::User, Command::MessageSend { to: "Sam".into(), body: format!("{n}") }).unwrap();
    }
    let line = |durable: bool, now: u64| {
        let mut px = vec![0u32; (PHONE * H) as usize];
        Shell::new(rt.state()).draw(rt.state(), now, Status { durable, saying: None, asks: false }, &mut Canvas::new(&mut px, PHONE, H, PHONE as usize), &mut Fonts::new());
        px.truncate((PHONE * 40) as usize);
        px
    };
    let bad = |px: &[u32]| px.contains(&Theme::LIGHT.bad);
    assert!(bad(&line(false, 1000)) && !bad(&line(true, 1000)));
    assert!(line(false, 1000) == line(false, 9_000_000), "the time is still there");
}

/// On a phone, a long answer leaves room for Undo beside it.
#[test]
fn undo_fits_on_a_phone() {
    const PHONE: i32 = 412;
    let mut rt = runtime();
    let mut shell = Shell::new(rt.state());
    rt.submit(1000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
    let model = start(&mut rt, 1000);
    let reply = fos_json::json!({"say": "word ".repeat(30), "commands": [{"do": "file.write", "path": "a", "content": "b"}], "done": true});
    rt.effect_done(1000, model.id, EffectResult::Ok(reply.to_string())).unwrap();
    let (mut fonts, mut px) = (Fonts::new(), vec![0u32; (PHONE * H) as usize]);
    shell.draw(rt.state(), 1000, STATUS, &mut Canvas::new(&mut px, PHONE, H, PHONE as usize), &mut fonts);
    let mut undo = |x: i32| (H / 2..H - 80).step_by(8).any(|y| matches!(shell.click(x, y, rt.state()), Some(Intent::User(Command::Undo { .. }))));
    // Right to left, because a click beside it opens the conversation.
    let found = (0..PHONE).rev().step_by(4).find(|x| undo(*x));
    assert!(found.is_some_and(|x| x < PHONE - 16), "{found:?}");
}

/// An app that can't start because of what is in a file is fine again once that is, and
/// what it said is gone with the file.
#[test]
fn a_file_mends_an_app() {
    let mut d = Desk::new("R", "const w = read('w'); if (w) throw new Error(w); function view() { return [{type: 'button', label: 'Go', action: {do: 'prompt', text: 'fine'}}] }");
    // What the first button in it asks for.
    let asks = |d: &mut Desk| {
        d.draw();
        d.focus_prompt();
        (0..20).find_map(|_| {
            d.key(Key::Tab);
            d.shell.focused().map(|a| a.to_string()).filter(|a| a.contains("prompt"))
        })
    };
    assert!(asks(&mut d).unwrap().contains("fine"));
    d.rt.submit(d.now, Actor::User, Command::FileWrite { path: "w".into(), content: "secret".into() }).unwrap();
    // Someone who opens it now sees it stopped.
    d.shell = Shell::new(d.rt.state());
    assert!(asks(&mut d).unwrap().contains("secret"));
    d.rt.submit(d.now, Actor::User, Command::FileErase { path: "w".into() }).unwrap();
    assert!(asks(&mut d).unwrap().contains("fine"));
}

/// Of very many files, lists show the ones that changed last.
#[test]
fn long_lists_of_files_end() {
    let mut s = State::default();
    for n in 0..500u64 {
        // The last ones by name are the oldest.
        let body = Body::FileWritten { path: format!("{:03}", 499 - n), content: "x".into(), fetched: false, of: vec![] };
        s.apply(&Event { at: n, by: Actor::User, cause: None, asker: None, screen: 0, body });
    }
    let name = |n: usize| format!("{n:03}");
    let listed: Vec<String> = Data::files(&Live(&s, 500)).into_iter().map(|f| f.path).collect();
    assert_eq!(listed, (0..FILES_LISTED).map(name).collect::<Vec<_>>());
    let request = model_request(&s, &[], 1, None, fos_json::Value::Null);
    let told = request["files"].as_array().unwrap();
    assert_eq!(told.len(), 60);
    assert!((0..60).all(|n| told.iter().any(|f| f["path"] == name(n))));
}

/// Each request lists what it changed, and a press puts that back. Its cards
/// glow too, when all it did was to change what's in an app.
#[test]
fn a_request_is_undone_with_a_press() {
    let code = "let state = {n: 1, m: 1}; let every = 100; let t = 0; function tick() { t++ }
        function view() { return [{type: 'stat', label: 'n', value: String(state.n)}, {type: 'stat', label: 'm', value: String(state.m)}] }";
    let mut d = Desk::new("Count", code);
    d.draw();
    let turn = |d: &mut Desk, commands: fos_json::Value| {
        d.rt.submit(d.now, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
        let model = start(&mut d.rt, d.now);
        let reply = fos_json::json!({"say": "Done.", "commands": commands, "done": true}).to_string();
        d.rt.effect_done(d.now, model.id, EffectResult::Ok(reply)).unwrap();
    };
    let glows = |px: &[u32]| px.iter().filter(|p| **p == Theme::LIGHT.fills[0]).count() > 500;
    d.pass(1100);
    assert!(!glows(&d.draw()), "it only ticked");
    turn(&mut d, fos_json::json!([{"do": "app.set", "name": "Count", "values": {"state.n": 5}}, {"do": "file.write", "path": "a", "content": "b"}]));
    assert!(glows(&d.draw()));
    let did = d.rt.state().finished.back().unwrap().did.clone();
    assert_eq!((did.what, did.changed.len()), (vec!["changed Count".to_string(), "wrote a".into()], 2));

    // Undo is beside what it said, above what the tour says. Find it by pressing there.
    while d.shell.glide(100) {}
    d.draw();
    let places = (H - 260..H - 90).step_by(8).flat_map(|y| (W / 2..W / 2 + 300).step_by(8).map(move |x| (x, y)));
    let undo = places.into_iter().find_map(|(x, y)| match d.shell.click(x, y, d.rt.state()) {
        Some(Intent::User(c @ Command::Undo { .. })) => Some(c),
        _ => None,
    });
    let undo = undo.expect("nothing to press");
    d.carry_out(Some(Intent::User(undo.clone())));
    assert!(d.rt.state().files.is_empty());
    assert_eq!(d.data("Count")["n"], 1);
    let first = d.rt.state().finished.back().unwrap().turn;
    assert!(d.rt.state().undone(first) && !d.rt.state().undoable(first));

    // It can't be undone twice, so it isn't offered in the conversation either.
    let offered = |d: &mut Desk| {
        d.key(Key::Agent);
        d.draw();
        while d.shell.glide(100) {
            d.draw();
        }
        let mut found = 0;
        // From below, as a press above the conversation closes it.
        for y in (H / 3..H - 80).rev().step_by(12) {
            for x in (W / 2 - 300..W / 2 + 300).step_by(12) {
                found += matches!(d.shell.click(x, y, d.rt.state()), Some(Intent::User(Command::Undo { .. }))) as usize;
            }
        }
        d.focus_prompt();
        found
    };
    assert_eq!(offered(&mut d), 0);
    turn(&mut d, fos_json::json!([{"do": "file.write", "path": "c", "content": "d"}]));
    assert!(offered(&mut d) > 0);
    // What it did is still known after a restart.
    let mut d = d.restart();
    assert!(offered(&mut d) > 0);
}

/// What the agent did by pressing buttons can be undone too, without losing the app.
#[test]
fn undo_takes_back_what_the_agent_pressed() {
    let mut d = Desk::new("Count", "let state = {n: 0}; function view() { return {type: \"button\", label: \"More\", action: () => state.n++} }");
    d.press("call");
    d.rt.submit(d.now, Actor::User, Command::Prompt { text: "one more".into() }).unwrap();
    let id = d.rt.pump(d.now).unwrap()[0].id;
    let reply = r#"{"commands": [{"do": "app.press", "name": "Count", "button": "More"}], "done": true}"#;
    d.rt.effect_done(d.now, id, EffectResult::Ok(reply.into())).unwrap();
    assert_eq!(d.data("Count")["n"], 2);
    d.rt.submit(d.now, Actor::User, Command::Undo { turn: None }).unwrap();
    assert_eq!(d.data("Count")["n"], 1);

    // To only ask an app something changes nothing, so there's nothing to undo.
    let code = "let state = {n: 0}; let every = 100; function tick() { state.n++ }
        function view() { return [{type: 'button', label: 'Look', action: () => {}}] }";
    let mut d = Desk::new("Asked", code);
    d.rt.submit(d.now, Actor::User, Command::Prompt { text: "how many?".into() }).unwrap();
    let id = d.rt.pump(d.now).unwrap()[0].id;
    let reply = r#"{"commands": [{"do": "app.press", "name": "Asked", "button": "Look"}], "done": true}"#;
    d.rt.effect_done(d.now, id, EffectResult::Ok(reply.into())).unwrap();
    let f = d.rt.state().finished.back().unwrap();
    assert_eq!((f.did.what.as_slice(), d.rt.state().undoable(f.turn)), (["used Asked".to_string()].as_slice(), false));
}

/// What an app does for the agent is the agent's doing: it's listed and can be undone. What
/// it does for a person is theirs, also when that arrives later.
#[test]
fn what_an_app_does_belongs_to_whoever_asked() {
    let code = "let state = {waiting: false, by: 'nobody', got: []};
        function ask(tag) { state.waiting = true; os({do: 'web.request', url: 'https://a.test/', tag}) }
        function event(e) { if (e.type === 'web') { state.waiting = false; if (e.tag !== 'look') state.got.push(e.body); if (e.tag === 'chain') ask('keep') } }
        function view() { return [
            {type: 'button', label: 'Look', action: () => ask('look')},
            {type: 'button', label: 'Keep', action: () => ask('keep')},
            {type: 'button', label: 'Chain', action: () => ask('chain')},
            {type: 'button', label: 'Nothing', action: () => {}},
            {type: 'button', label: 'Save', action: () => os({do: 'web.request', url: 'https://a.test/', save: 'note'})},
            {type: 'button', label: 'Note', action: () => os({do: 'file.write', path: 'note', content: 'from the app'})},
            {type: 'button', label: 'Twice', action: () => { state.waiting = !state.waiting }}] }";
    let press = |button: &str| fos_json::json!({"do": "app.press", "name": "App", "button": button});
    let new = || {
        let mut rt = runtime();
        for c in [
            Command::ViewSave { name: "App".into(), tree: None, code: Some(code.into()), file: None },
            Command::FileWrite { path: "note".into(), content: "mine".into() },
        ] {
            assert!(matches!(rt.submit(2000, Actor::User, c).unwrap(), Outcome::Done(_)));
        }
        rt
    };
    let ask = |rt: &mut Runtime<SimDisk>, commands: fos_json::Value| {
        rt.submit(3000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
        let turn = *rt.state().turns.keys().last().unwrap();
        let id = rt.pump(3000).unwrap().into_iter().find(|s| s.kind == EffectKind::Model { turn }).unwrap().id;
        rt.effect_done(3000, id, EffectResult::Ok(fos_json::json!({"done": true, "commands": commands}).to_string())).unwrap();
        turn
    };
    let answer = |rt: &mut Runtime<SimDisk>, id: u64, body: &str| {
        rt.effect_done(5000, id, EffectResult::Answer { status: 200, body: body.into(), truncated: false }).unwrap();
    };
    let undo = |rt: &mut Runtime<SimDisk>, turn: u64| {
        let offered = rt.state().undoable(turn);
        let done = matches!(rt.submit(6000, Actor::User, Command::Undo { turn: Some(turn) }).unwrap(), Outcome::Done(_));
        assert_eq!(offered, done);
        done
    };
    let app = |rt: &Runtime<SimDisk>| rt.state().views["App"].vars["state"].clone();

    // A file that the app wrote because the agent pressed something.
    let mut rt = new();
    let turn = ask(&mut rt, fos_json::json!([press("Note")]));
    assert_eq!(rt.state().did(turn).unwrap().what, ["used App", "wrote note"]);
    assert_eq!(&*rt.state().files["note"].content, "from the app");
    assert!(undo(&mut rt, turn));
    assert_eq!(&*rt.state().files["note"].content, "mine");

    // Only looking something up leaves nothing to undo, and neither does changing it back.
    let mut rt = new();
    let turn = ask(&mut rt, fos_json::json!([press("Look")]));
    let web = start(&mut rt, 4000).id;
    assert!(rt.state().undoable(turn));
    answer(&mut rt, web, "x");
    assert!(!undo(&mut rt, turn) && !rt.state().undone(turn));
    let turn = ask(&mut rt, fos_json::json!([press("Twice"), press("Twice")]));
    assert!(!undo(&mut rt, turn));

    // An answer that the app keeps is a change, and what was there before stays.
    let turn = ask(&mut rt, fos_json::json!([{"do": "app.set", "name": "App", "values": {"state.by": "first"}}]));
    let later = ask(&mut rt, fos_json::json!([press("Keep")]));
    let web = start(&mut rt, 4000).id;
    answer(&mut rt, web, "for the agent");
    assert_eq!(app(&rt)["got"][0], "for the agent");
    assert!(undo(&mut rt, later));
    assert_eq!(app(&rt), fos_json::json!({"waiting": false, "by": "first", "got": []}));
    assert!(undo(&mut rt, turn));
    assert_eq!(app(&rt)["by"], "nobody");

    // A person asked, and the answer comes after the agent changed the app.
    let mut rt = new();
    let button = fos_json::from_value(fos_json::json!({"button": "Keep"})).unwrap();
    rt.submit(2500, Actor::User, Command::AppPress { name: "App".into(), press: button }).unwrap();
    let web = start(&mut rt, 2500).id;
    let turn = ask(&mut rt, fos_json::json!([{"do": "app.set", "name": "App", "values": {"state.by": "agent"}}]));
    assert!(rt.state().undoable(turn));
    answer(&mut rt, web, "for the person");
    assert!(!undo(&mut rt, turn));
    assert_eq!(app(&rt)["got"][0], "for the person");

    // Both asked for the same, which is sent once. Then it's the person's too, also when the
    // agent changes something after that.
    for more in [false, true] {
        let mut rt = new();
        let turn = ask(&mut rt, fos_json::json!([press("Keep")]));
        let web = start(&mut rt, 3500).id;
        let button = fos_json::from_value(fos_json::json!({"button": "Keep"})).unwrap();
        rt.submit(4000, Actor::User, Command::AppPress { name: "App".into(), press: button }).unwrap();
        assert_eq!(rt.state().effects.len(), 1);
        if more {
            let set = Command::AppSet { name: "App".into(), values: [("state.by".to_string(), "agent".into())].into_iter().collect() };
            rt.submit(4000, Actor::Agent { turn }, set).unwrap();
            assert!(rt.state().undoable(turn));
        }
        answer(&mut rt, web, "for both");
        assert!(!undo(&mut rt, turn));
        assert_eq!(app(&rt)["got"][0], "for both");
    }

    // That is still so when the app went back to before both.
    let mut rt = new();
    let before = rt.state().events;
    let turn = ask(&mut rt, fos_json::json!([press("Keep")]));
    let web = start(&mut rt, 3500).id;
    let button = fos_json::from_value(fos_json::json!({"button": "Keep"})).unwrap();
    rt.submit(4000, Actor::User, Command::AppPress { name: "App".into(), press: button }).unwrap();
    ask(&mut rt, fos_json::json!([{"do": "rewind", "view": "App", "event": before}]));
    assert_eq!(app(&rt)["waiting"], false);
    answer(&mut rt, web, "for both");
    assert!(!undo(&mut rt, turn));
    assert_eq!(app(&rt)["got"][0], "for both");

    // A file that the app gets for the agent is the agent's, whatever else happens in the app.
    let mut rt = new();
    let turn = ask(&mut rt, fos_json::json!([press("Save")]));
    let web = start(&mut rt, 3500).id;
    let button = fos_json::from_value(fos_json::json!({"button": "Nothing"})).unwrap();
    rt.submit(4000, Actor::User, Command::AppPress { name: "App".into(), press: button }).unwrap();
    answer(&mut rt, web, "from the web");
    assert_eq!(&*rt.state().files["note"].content, "from the web");
    assert!(undo(&mut rt, turn));
    assert_eq!(&*rt.state().files["note"].content, "mine");

    // An answer that makes the app ask for more is still part of the request, though that is over.
    let mut rt = new();
    let turn = ask(&mut rt, fos_json::json!([press("Chain")]));
    for body in ["one", "two"] {
        let web = start(&mut rt, 4000).id;
        // It waits to see what comes of it, until someone stops it.
        if body == "one" {
            rt.submit(4000, Actor::User, Command::CancelTurn { turn }).unwrap();
        }
        assert!(rt.state().turns.is_empty());
        answer(&mut rt, web, body);
    }
    assert_eq!(app(&rt)["got"], fos_json::json!(["one", "two"]));
    assert!(undo(&mut rt, turn));
    assert_eq!(app(&rt)["got"], fos_json::json!([]));

    // A request that goes on doesn't give an app back to who made it, after someone else changed it.
    let mut rt = runtime();
    let save = fos_json::json!({"do": "view.save", "name": "App", "code": code});
    let made = ask(&mut rt, fos_json::json!([save]));
    rt.submit(3000, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
    let step = |rt: &mut Runtime<SimDisk>, commands: fos_json::Value, done: bool| {
        let id = rt.pump(3000).unwrap()[0].id;
        rt.effect_done(3000, id, EffectResult::Ok(fos_json::json!({"done": done, "commands": commands}).to_string())).unwrap();
    };
    step(&mut rt, fos_json::json!([press("Twice"), press("Twice")]), false);
    let mine = format!("{code} // mine");
    rt.submit(3000, Actor::User, Command::ViewSave { name: "App".into(), tree: None, code: Some(mine.clone()), file: None }).unwrap();
    step(&mut rt, fos_json::json!([press("Nothing")]), true);
    assert!(!undo(&mut rt, made));
    assert_eq!(rt.state().views["App"].code, mine);
}

/// An idea on Home goes to the prompt, and only Enter sends it.
#[test]
fn an_idea_goes_to_the_prompt_first() {
    let rt = runtime();
    let (mut fonts, mut px) = (Fonts::new(), vec![0u32; (W * H) as usize]);
    let mut shell = Shell::new(rt.state());
    shell.draw(rt.state(), 1000, STATUS, &mut Canvas::new(&mut px, W, H, W as usize), &mut fonts);
    assert_eq!(shell.key(Key::Tab, rt.state()), None);
    assert_eq!(shell.key(Key::Enter, rt.state()), None);
    assert_eq!(shell.key(Key::Char('!'), rt.state()), None);
    let Some(Intent::User(Command::Prompt { text })) = shell.key(Key::Enter, rt.state()) else { panic!("nothing was asked") };
    assert!(text.starts_with("Make a grocery list") && text.ends_with('!'), "{text}");
}

/// What the tour suggests is where it's drawn, and goes to the prompt too.
#[test]
fn a_click_on_what_the_tour_suggests() {
    let mut rt = runtime();
    let saved = r#"{"commands": [{"do": "view.save", "name": "Groceries", "code": "let state = {n: 0}; function view() { return {type: \"button\", label: \"Milk\", action: () => state.n++} }"}, {"do": "view.open", "name": "Groceries"}], "done": true}"#;
    rt.submit(1000, Actor::User, Command::Prompt { text: "x".into() }).unwrap();
    let id = rt.pump(1000).unwrap()[0].id;
    rt.effect_done(1000, id, EffectResult::Ok(saved.into())).unwrap();
    let press = Press { button: Some("Milk".into()), n: Some(0), ..Default::default() };
    rt.submit(1000, Actor::User, Command::AppPress { name: "Groceries".into(), press }).unwrap();
    assert_eq!(rt.state().tour, Some(Tour::Share));
    let (mut fonts, mut px) = (Fonts::new(), vec![0u32; (W * H) as usize]);
    let mut shell = Shell::new(rt.state());
    for _ in 0..2 {
        shell.draw(rt.state(), 1000, STATUS, &mut Canvas::new(&mut px, W, H, W as usize), &mut fonts);
        while shell.glide(50) {}
    }
    shell.click(580, 685, rt.state());
    let asked = shell.key(Key::Enter, rt.state());
    assert_eq!(asked, Some(Intent::User(Command::Prompt { text: "Add what's missing for pancakes".into() })));
    // And beside it is the way out.
    shell.draw(rt.state(), 1000, STATUS, &mut Canvas::new(&mut px, W, H, W as usize), &mut fonts);
    assert_eq!(shell.click(770, 685, rt.state()), Some(Intent::User(Command::Tour { on: false })));
}

/// There is always a way back in sight, and going back leaves things as they were.
#[test]
fn the_way_back_is_at_the_top() {
    let mut d = Desk::new("Long", "let state = {}; function view() { return [{type: 'heading', text: 'Long'}, {type: 'box', height: 3000}] }");
    d.draw();
    let click = d.shell.click(40, 24, d.rt.state());
    d.carry_out(click);
    d.pass(20);
    assert_eq!(d.rt.state().open_on(0), None, "it didn't leave the screen");
    // A file is one deeper.
    d.typed("/write a x");
    d.typed("/show a");
    let shown = d.draw();
    d.shell.click(40, 24, d.rt.state());
    let files = d.draw();
    assert!(files != shown);
    d.shell.click(40, 24, d.rt.state());
    let home = d.draw();
    assert!(home != files);
    // From Home there is nowhere to go.
    d.shell.click(40, 24, d.rt.state());
    d.key(Key::Esc);
    assert_eq!(d.shell.depth(), 0);
}

/// Esc goes Home from anywhere, once nothing lies on top and nobody types on the page.
#[test]
fn esc_goes_home() {
    let mut d = Desk::new("Walk", WALKER);
    // From a game that has the keys, which doesn't get this one. What is open is the system's to know.
    assert_eq!(d.shell.depth(), 1);
    d.key(Key::Esc);
    d.pass(20);
    assert_eq!((d.shell.depth(), d.rt.state().open_on(0)), (0, None));
    // From the system's own pages, and from a file at once.
    d.typed("/write a x");
    d.pass(20);
    for n in 2..=4 {
        d.key(Key::F(n));
        assert_eq!(d.shell.depth(), 1);
        d.key(Key::Esc);
        assert_eq!(d.shell.depth(), 0, "F{n}");
    }
    d.typed("/show a");
    assert_eq!(d.shell.depth(), 2);
    d.key(Key::Esc);
    assert_eq!(d.shell.depth(), 0);
    // First the conversation closes, and then what the system says goes.
    d.key(Key::F(2));
    d.key(Key::Agent);
    d.key(Key::Esc);
    assert_eq!(d.shell.depth(), 1, "it left the page behind the conversation");
    d.shell.notify("Look out".into());
    d.key(Key::Esc);
    d.draw();
    assert!(d.shell.depth() == 1 && !d.shell.read().iter().any(|r| r.text == "Look out"));
    // What is half typed in the pill comes along.
    d.key(Key::Char('h'));
    d.key(Key::Esc);
    d.draw();
    assert_eq!(d.shell.depth(), 0);
    assert!(d.shell.read().iter().any(|r| r.role == Role::Prompt && r.text.ends_with(": h")), "{:?}", d.shell.read());
}

/// The first Esc only leaves an input, as what is typed there goes with its page.
#[test]
fn esc_leaves_an_input_first() {
    let mut d = Desk::new("Note", "let state = {}; function view() { return [{type: 'input', name: 'note'}] }");
    d.draw();
    d.key(Key::Tab);
    d.key(Key::Char('h'));
    let typed = |d: &mut Desk| {
        d.draw();
        d.shell.read().into_iter().find(|r| r.role == Role::Input).map(|r| r.text)
    };
    let was = typed(&mut d);
    d.key(Key::Esc);
    assert_eq!((d.shell.depth(), typed(&mut d)), (1, was));
    d.key(Key::Esc);
    d.pass(20);
    assert_eq!((d.shell.depth(), d.rt.state().open_on(0)), (0, None));
}

/// Where this is on the screen, once everything stands still.
fn place(d: &mut Desk, text: &str) -> Option<Rect> {
    for _ in 0..3 {
        d.draw();
        while d.shell.glide(100) {}
    }
    d.shell.read().into_iter().find(|r| r.text == text).map(|r| r.rect)
}

fn page(d: &Desk) -> String {
    d.shell.read().pop().unwrap().text
}

/// Going back, a page is where someone left it, and one that is opened begins at its top.
#[test]
fn a_page_remembers_how_far_it_was_scrolled() {
    let mut d = Desk::new("Any", "let state = {}; function view() { return [] }");
    for n in 0..60 {
        d.rt.submit(d.now, Actor::User, fos_json::from_value(fos_json::json!({"do": "file.write", "path": format!("{n}.md"), "content": "line\n".repeat(200)})).unwrap()).unwrap();
    }
    d.key(Key::F(2));
    d.pass(20);
    let top = place(&mut d, "Files").unwrap();
    d.shell.wheel(-1, -1, 0, 300);
    let left = place(&mut d, "Files").unwrap();
    assert_eq!(top.y - left.y, 300);
    d.typed("/show 7.md");
    d.pass(20);
    d.draw();
    assert_eq!((page(&d).as_str(), d.shell.ends().0), ("7.md", true));
    d.shell.wheel(-1, -1, 0, 500);
    let back = d.shell.back();
    d.carry_out(back);
    d.pass(20);
    assert_eq!(place(&mut d, "Files"), Some(left));
    // From Home it's opened anew.
    d.key(Key::F(1));
    d.pass(20);
    d.key(Key::F(2));
    d.pass(20);
    assert_eq!(place(&mut d, "Files"), Some(top));
}

/// Back in a browser is one step at a time: out of the conversation, then a file, then its list.
#[test]
fn back_goes_one_step() {
    let mut d = Desk::new("Any", "let state = {}; function view() { return [] }");
    d.typed("/write a.md x");
    d.typed("/show a.md");
    d.pass(20);
    d.key(Key::Agent);
    d.draw();
    let mut steps = vec![];
    while d.shell.depth() > 0 {
        steps.push((page(&d), d.shell.depth()));
        let back = d.shell.back();
        d.carry_out(back);
        d.pass(20);
        d.draw();
    }
    assert_eq!(steps, [("a.md".to_string(), 3), ("a.md".to_string(), 2), ("Files".to_string(), 1)]);
    assert_eq!(page(&d), "Home");
    // There is nowhere to go from there. And from a screen it's Home, also for the system.
    assert_eq!(d.shell.back(), None);
    d.typed("any");
    d.pass(20);
    d.draw();
    assert_eq!((page(&d).as_str(), d.rt.state().open_on(0)), ("Any", Some("Any")));
    let back = d.shell.back();
    d.carry_out(back);
    d.pass(20);
    d.draw();
    assert_eq!((page(&d).as_str(), d.rt.state().open_on(0)), ("Home", None));
}

/// What may or may not have happened before a crash is asked at Home, and the line at the top leads there.
#[test]
fn what_needs_an_answer_is_one_press_away() {
    let mut d = Desk::new("Any", "let state = {}; function view() { return [] }");
    d.rt.submit(d.now, Actor::User, Command::Web(Web { method: "POST".into(), url: "https://a.test/".into(), body: "x".into(), ..Default::default() })).unwrap();
    assert_eq!(d.rt.pump(d.now).unwrap().len(), 1);
    let mut d = d.restart();
    d.rt.network(d.now, Some("10.0.0.7".into())).unwrap();
    for by in ["mouse", "keyboard"] {
        d.key(Key::F(2));
        d.pass(20);
        let at = place(&mut d, "Something needs an answer").expect("it says so");
        assert_eq!(page(&d), "Files");
        if by == "mouse" {
            let press = d.shell.click(at.x + at.w / 2, at.y + at.h / 2, d.rt.state());
            d.carry_out(press);
        } else {
            assert!((0..20).any(|_| {
                d.key(Key::Tab);
                d.shell.read().iter().any(|r| r.here && r.text == "Something needs an answer")
            }));
            d.key(Key::Enter);
        }
        d.pass(20);
        d.draw();
        assert_eq!(page(&d), "Home", "by {by}");
    }
}

/// An app that the build has a newer version of: Home says so, and one press installs it.
#[test]
fn a_newer_app_is_one_press_away() {
    let mut d = Desk::new("Threads", "// Threads: from long ago\nlet state = {}; function view() { return [] }").restart();
    d.key(Key::F(1));
    d.pass(20);
    place(&mut d, "There's a new version of Threads").expect("it says so");
    let at = place(&mut d, "Update").expect("the button");
    let press = d.shell.click(at.x + at.w / 2, at.y + at.h / 2, d.rt.state());
    d.carry_out(press);
    d.pass(20);
    assert!(place(&mut d, "There's a new version of Threads").is_none());
    let new = fos_sim::EXTENSIONS.iter().find(|e| e.name == "Threads").unwrap();
    assert_eq!(d.rt.state().views["Threads"].code, new.code);
}

/// There can be more screens than fit above the conversation, and then their names scroll.
#[test]
fn the_names_above_the_conversation_scroll() {
    let mut d = Desk::new("Any", "let state = {}; function view() { return [] }");
    for n in 0..40 {
        let save = Command::ViewSave { name: format!("Screen {n:02}"), tree: None, code: Some("let state = {}; function view() { return [] }".into()), file: None };
        d.rt.submit(d.now, Actor::User, save).unwrap();
    }
    d.key(Key::Agent);
    place(&mut d, "Home").expect("the names are there");
    // One in the middle, because those at the ends are cut.
    let name = d.shell.read().into_iter().filter(|r| r.text.starts_with("Screen")).nth(2).unwrap().text;
    let first = place(&mut d, &name).unwrap();
    let (x, y) = (first.x + first.w / 2, first.y + first.h / 2);
    d.shell.pan(x, y, 40, 0);
    assert_eq!(first.x - place(&mut d, &name).unwrap().x, 40);
    // Not beyond where they begin, and not from elsewhere.
    d.shell.pan(x, y, -9000, 0);
    assert_eq!(place(&mut d, &name), Some(first));
    d.shell.pan(x, y + 200, 200, 0);
    assert_eq!(place(&mut d, &name), Some(first));
}

/// While it works, its button stops it, unless there is something to send.
#[test]
fn the_round_button_stops_the_agent() {
    let mut d = Desk::new("A", "let state = {}; function view() { return [{type: 'text', text: 'a'}] }");
    d.typed("make a game");
    d.draw();
    let round = (W / 2 + 220 - 27, H - 47);
    let stop = d.shell.click(round.0, round.1, d.rt.state());
    let turn = *d.rt.state().turns.keys().next().unwrap();
    assert_eq!(stop, Some(Intent::User(Command::CancelTurn { turn })));
    d.key(Key::Char('b'));
    d.draw();
    let send = d.shell.click(round.0, round.1, d.rt.state());
    assert_eq!(send, Some(Intent::User(Command::Prompt { text: "b".into() })));
    // The keyboard gets there too.
    d.draw();
    d.key(Key::BackTab);
    assert_eq!(d.shell.key(Key::Enter, d.rt.state()), Some(Intent::User(Command::CancelTurn { turn })));
}

/// Whatever an app does to its page, Enter presses what had the focus, or nothing. The buttons
/// all look alike, but the app knows which one it was.
#[test]
fn enter_never_presses_another_one() {
    let kept: u32 = std::thread::scope(|all| {
        let some = (0..4).map(|n| all.spawn(move || {
            let mut fonts = None;
            (n..1200).step_by(4).map(|seed| enter_after_changes(seed, &mut fonts)).sum::<u32>()
        })).collect::<Vec<_>>();
        some.into_iter().map(|one| one.join().unwrap()).sum()
    });
    assert!(kept > 100, "the focus stayed only {kept} times");
}

/// Whether the focus stayed.
fn enter_after_changes(seed: u64, fonts: &mut Option<Fonts>) -> u32 {
    let mut rng = Rng::new(seed);
    let look = *rng.pick(&["row", "card", "column", "status", "loose", "headed", "items", "shared", "grouped", "above", "box", "icons", "slots"]);
    let mut next = 4;
    let mut rows: Vec<(u64, u64)> = (0..4).map(|id| (id, rng.below(6))).collect();
    let now = |rows: &[(u64, u64)]| fos_json::to_string(rows);
    let code = format!("let state = {{rows: {}, look: '{look}', pressed: []}}; let words = ['Open', 'Paid', 'Sent', 'Lost', 'Late', 'Here'], names = ['Tea', 'Milk', 'Rice', 'Salt', 'Corn', 'Beans', 'Figs', 'Plums'], icons = ['sun', 'moon', 'star', 'x', 'plus', 'minus', 'square', 'circle'];
        const actions = {{set: {{about: 'change the rows. with: {{rows}}', run(w) {{ state.rows = w.rows }}}}}};
        function view() {{
            const row = ([id, s]) => {{
                const press = {{type: 'button', label: state.look === 'items' ? names[id] : 'Cancel', action: () => {{ state.pressed.push(id) }}}};
                const t = (text) => ({{type: 'text', text}});
                if (state.look === 'items') return press;
                if (state.look === 'row' || state.look === 'shared') return {{type: 'row', children: [t(names[id]), t(words[s]), press]}};
                if (state.look === 'status' || state.look === 'loose') return {{type: state.look === 'loose' ? 'column' : 'card', children: [t(names[id]), {{type: 'row', children: [t(words[s]), press]}}]}};
                if (state.look === 'headed') return {{type: 'column', children: [{{type: 'heading', text: names[id]}}, {{type: 'card', children: [t(words[s]), press]}}]}};
                return {{type: state.look, children: [t(names[id]), t(words[s]), press]}};
            }};
            // The names of the rows are all the same, and only the group's is not.
            if (state.look === 'grouped') return state.rows.map(([id, s]) => ({{type: 'column', children: [{{type: 'heading', text: names[id]}}, ...[0, 1].map(n =>
                ({{type: 'row', children: [{{type: 'text', text: ['Early', 'Late'][n]}}, {{type: 'button', label: 'Cancel', action: () => {{ state.pressed.push(id * 2 + n) }}}}]}}))]}}));
            // All names come first, and then all buttons.
            if (state.look === 'above') return [{{type: 'row', children: state.rows.map(([id]) => ({{type: 'text', text: names[id]}}))}},
                {{type: 'row', children: state.rows.map(([id]) => ({{type: 'button', label: 'Go', action: () => {{ state.pressed.push(id) }}}}))}}, {{type: 'text', text: 'All of them'}}];
            if (state.look === 'icons') return state.rows.map(([id]) => ({{type: 'row', children: [{{type: 'icon', name: icons[id]}}, {{type: 'button', label: 'Go', action: () => {{ state.pressed.push(id) }}}}]}}));
            // Buttons that stay, under names that all move by one with the first one's number.
            if (state.look === 'slots') {{
                const of = [0, 1, 2, 3, 4, 5, 6, 7, 8].map(i => state.rows[i - state.rows[0][1] % 2]);
                return {{type: 'box', flow: 'grid', columns: of.map(() => 90), children: [...of.map(r => r ? {{type: 'text', text: names[r[0]]}} : {{type: 'box', height: 20}}),
                    ...of.map(r => ({{type: 'button', label: 'Go', action: () => {{ state.pressed.push(r ? r[0] : -1) }}}}))]}};
            }}
            const all = state.rows.map(row);
            if (state.look === 'box') return {{type: 'box', scroll: true, height: 90, children: all}};
            return state.look === 'shared' ? {{type: 'card', children: all}} : {{type: 'column', children: all}};
        }}", now(&rows));
    let mut d = Desk::with("Rows", &code, fonts.take().unwrap_or_default());
    d.draw();
    let on = rng.below(if look == "grouped" { 8 } else { 4 }) as usize;
    let moved = if look == "slots" { rows[0].1 as usize % 2 } else { 0 };
    (0..=on + moved).for_each(|_| d.key(Key::Tab));
    let (was, before) = (if look == "grouped" { rows[on / 2].0 * 2 + on as u64 % 2 } else { rows[on].0 }, rows.clone());
    if look == "box" {
        // What has the focus can be out of sight by now.
        d.draw();
        let at = d.shell.read().into_iter().find(|r| r.here).expect("a row has the focus").rect;
        d.shell.pan(at.x + 1, at.y + at.h / 2, 0, *rng.pick(&[-900, 0, 900]));
    }
    // One change, or some at once. Of buttons that are the items, a single other one in the
    // same place can't be told from a switch.
    let many = rng.below(3);
    for _ in 0..=many {
        let at = rng.below(rows.len() as u64) as usize;
        match rng.below(7) {
            0 if next < 8 => { rows.insert(at, (next, rng.below(6))); next += 1 }
            1 if rows.len() > 2 => drop(rows.remove(at)),
            2 => rows.reverse(),
            3 => rows.rotate_left(1),
            4 => { let first = rows[0].1; let last = rows.len() - 1; (0..last).for_each(|i| rows[i].1 = rows[i + 1].1); rows[last].1 = first }
            5 => rows[at].1 = rng.below(6),
            6 if next < 8 => {
                rows.remove(at);
                let to = if look == "items" { (at + 1) % (rows.len() + 1) } else { rng.below(rows.len() as u64 + 1) as usize };
                rows.insert(to, (next, rng.below(6)));
                next += 1;
            }
            _ => {}
        }
    }
    let set = fos_json::from_value(fos_json::json!({"do": "app.run", "name": "Rows", "action": "set", "with": {"rows": rows}})).unwrap();
    assert!(matches!(d.rt.submit(d.now, Actor::User, set).unwrap(), Outcome::Done(_)), "seed {seed}");
    d.pass(50);
    assert_eq!(d.data("Rows")["rows"], fos_json::json!(rows), "seed {seed}");
    // As the machine does, before it takes the next key.
    d.draw();
    let heard = d.shell.read().into_iter().any(|r| r.here);
    d.key(Key::Enter);
    let pressed = d.data("Rows")["pressed"].clone();
    assert!(pressed == fos_json::json!([]) || pressed == fos_json::json!([was]), "seed {seed}, {look}: {was} had the focus, and it pressed {pressed}, after {before:?} became {rows:?}");
    assert_eq!(heard, pressed != fos_json::json!([]), "seed {seed}, {look}");
    *fonts = Some(d.fonts);
    heard as u32
}

/// What was undone is what had the focus or was read, and not what came in its place.
#[test]
fn the_agents_buttons_are_who_they_are() {
    let mut d = Desk::new("A", "let state = {}; function view() { return [{type: 'text', text: 'a'}] }");
    let does = |d: &mut Desk, path: &str| {
        d.rt.submit(d.now, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
        let id = d.rt.pump(d.now).unwrap()[0].id;
        let reply = fos_json::json!({"say": "Done.", "commands": [{"do": "file.write", "path": path, "content": "x"}], "done": true}).to_string();
        d.rt.effect_done(d.now, id, EffectResult::Ok(reply)).unwrap();
        for _ in 0..3 {
            d.draw();
            while d.shell.glide(100) {}
        }
    };
    let undo = |d: &Desk| d.shell.read().into_iter().enumerate().find(|(_, r)| r.text == "Undo").map(|(n, r)| (n, r.key));
    d.draw();
    d.key(Key::BackTab);
    assert!(d.shell.read().iter().any(|r| r.here && r.text == "Open the conversation"));
    // The answer, with Undo before that button.
    does(&mut d, "one");
    let (n, heard) = undo(&d).expect("there is something to undo");
    let pressed = d.shell.key(Key::Enter, d.rt.state());
    assert_eq!(pressed, None, "it undid that");
    d.key(Key::Esc);
    // Someone heard this one, and then another answer came.
    does(&mut d, "two");
    let (m, new) = undo(&d).expect("there is something to undo");
    assert_ne!(heard, new);
    assert_eq!(d.shell.choose(n, &heard, d.rt.state()), None);
    assert_eq!(d.shell.choose(m, &heard, d.rt.state()), None);
    assert!(matches!(d.shell.choose(m, &new, d.rt.state()), Some(Intent::User(Command::Undo { .. }))));

    // Another problem took the place of the one that someone heard.
    let shown = |d: &mut Desk, site: &str| {
        d.rt.submit(d.now, Actor::User, Command::Web(Web { method: "GET".into(), url: format!("https://{site}/"), ..Default::default() })).unwrap();
        let id = d.rt.pump(d.now).unwrap()[0].id;
        d.rt.effect_done(d.now, id, EffectResult::Answer { status: 500, body: String::new(), truncated: false }).unwrap();
        for _ in 0..3 {
            d.draw();
            while d.shell.glide(100) {}
        }
        d.shell.read().into_iter().enumerate().find(|(_, r)| r.text == "Dismiss").map(|(n, r)| (n, r.key)).expect("it can be dismissed")
    };
    let (_, first) = shown(&mut d, "one.test");
    let (n, second) = shown(&mut d, "two.test");
    assert_eq!(d.shell.choose(n, &first, d.rt.state()), None);
    d.draw();
    assert!(d.shell.read().iter().any(|r| r.key == second));
    d.shell.choose(n, &second, d.rt.state());
    d.draw();
    assert!(!d.shell.read().iter().any(|r| r.role == Role::Button && r.text == "Dismiss"));

    // A notice goes with a press on it, and one that came during the press stays.
    for (then, stays) in [("Two", true), ("One", false)] {
        d.shell.notify("One".into());
        for _ in 0..3 {
            d.draw();
            while d.shell.glide(100) {}
        }
        let at = d.shell.read().into_iter().find(|r| r.text == "One").unwrap().rect;
        let (x, y) = (at.x + at.w / 2, at.y + at.h / 2);
        assert_eq!(d.shell.down(x, y, d.rt.state()), None);
        d.shell.notify(then.into());
        d.draw();
        d.shell.up(x, y, d.rt.state());
        for _ in 0..3 {
            d.draw();
            while d.shell.glide(100) {}
        }
        assert_eq!(d.shell.read().iter().any(|r| r.text == then), stays, "{then}");
        d.shell.quiet();
    }
}

/// Another question has other answers, and a second Enter isn't for one of those.
#[test]
fn all_new_buttons_have_no_focus() {
    let code = "let state = {n: 0, said: []}; const all = [['Paris', 'Rome', 'Oslo'], ['Nile', 'Amazon', 'Congo']];
        function view() { return [{type: 'text', text: 'Question ' + state.n}, ...all[state.n % 2].map(a => ({type: 'button', label: a, action: () => { state.said.push(a); state.n++ }}))] }";
    let mut d = Desk::new("Quiz", code);
    d.draw();
    (0..2).for_each(|_| d.key(Key::Tab));
    for _ in 0..2 {
        d.key(Key::Enter);
        d.draw();
    }
    assert_eq!(d.data("Quiz")["said"], fos_json::json!(["Rome"]));
}

/// Enter for a button that is gone doesn't send what is still being written.
#[test]
fn a_draft_is_only_sent_from_the_prompt() {
    let code = "let state = {there: true}; const actions = {hide: {about: 'hide it', run() { state.there = false }}};
        function view() { return state.there ? {type: 'button', label: 'Go', action: () => {}} : {type: 'text', text: 'None'} }";
    for change in [fos_json::json!({"do": "app.run", "name": "A", "action": "hide"}), fos_json::json!({"do": "view.close"})] {
        let mut d = Desk::new("A", code);
        "not yet".chars().for_each(|c| d.key(Key::Char(c)));
        d.draw();
        d.key(Key::Tab);
        d.draw();
        assert!(d.shell.read().iter().any(|r| r.here && r.text == "Go"));
        d.rt.submit(d.now, Actor::User, fos_json::from_value(change).unwrap()).unwrap();
        d.draw();
        assert_eq!(d.shell.key(Key::Enter, d.rt.state()), None);
        assert_eq!(d.shell.key(Key::Char(' '), d.rt.state()), None);
        // Whoever writes on is in the prompt again.
        d.key(Key::Char('!'));
        assert_eq!(d.shell.key(Key::Enter, d.rt.state()), Some(Intent::User(Command::Prompt { text: "not yet!".into() })));
    }
    // Enter twice on what leads to another page: one of ours, a screen, a file, and the way back.
    for (from, to) in [(Key::F(1), "Files"), (Key::F(1), "History"), (Key::F(1), "A"), (Key::F(2), "a.md"), (Key::F(3), "Back to Home")] {
        let mut d = Desk::new("A", code);
        d.rt.submit(d.now, Actor::User, fos_json::from_value(fos_json::json!({"do": "file.write", "path": "a.md", "content": "x"})).unwrap()).unwrap();
        d.key(from);
        d.pass(50);
        "not yet".chars().for_each(|c| d.key(Key::Char(c)));
        d.draw();
        let was = d.shell.read().pop().unwrap().text;
        let there = (0..40).any(|_| {
            d.key(Key::Tab);
            d.draw();
            d.shell.read().iter().any(|r| r.here && r.text.starts_with(to))
        });
        assert!(there, "no {to} in {:?}", d.shell.read());
        d.key(Key::Enter);
        // Also before the new page is there.
        for _ in 0..2 {
            assert_eq!(d.shell.key(Key::Enter, d.rt.state()), None, "{to}");
            d.pass(50);
            d.draw();
        }
        assert_ne!(d.shell.read().pop().unwrap().text, was, "{to} led nowhere");
        d.key(Key::Char('!'));
        assert_eq!(d.shell.key(Key::Enter, d.rt.state()), Some(Intent::User(Command::Prompt { text: "not yet!".into() })), "{to}");
    }
    // Enter twice on one of the agent's own, which is gone after the first.
    for name in ["Undo", "Dismiss"] {
        let mut d = Desk::new("A", code);
        let (ask, answer) = if name == "Undo" {
            let reply = fos_json::json!({"say": "Done.", "commands": [{"do": "file.write", "path": "one", "content": "x"}], "done": true}).to_string();
            (Command::Prompt { text: "go".into() }, EffectResult::Ok(reply))
        } else {
            (Command::Web(Web { method: "GET".into(), url: "https://a.test/".into(), ..Default::default() }), EffectResult::Answer { status: 500, body: String::new(), truncated: false })
        };
        d.rt.submit(d.now, Actor::User, ask).unwrap();
        let id = d.rt.pump(d.now).unwrap()[0].id;
        d.rt.effect_done(d.now, id, answer).unwrap();
        let settle = |d: &mut Desk| for _ in 0..3 {
            d.draw();
            while d.shell.glide(100) {}
        };
        "not yet".chars().for_each(|c| drop(d.shell.key(Key::Char(c), d.rt.state())));
        settle(&mut d);
        let there = (0..20).any(|_| {
            assert!(d.shell.key(Key::Tab, d.rt.state()).is_none());
            d.shell.read().iter().any(|r| r.here && r.text == name)
        });
        assert!(there, "no {name} in {:?}", d.shell.read());
        d.key(Key::Enter);
        settle(&mut d);
        assert!(!d.shell.read().iter().any(|r| r.text == name), "{name} did nothing");
        for _ in 0..2 {
            assert_eq!(d.shell.key(Key::Enter, d.rt.state()), None, "{name}");
        }
    }
}

/// Whoever moves on just as the page changes isn't left on what they came from.
#[test]
fn an_old_key_leaves_nothing_with_the_focus() {
    let code = "let state = {rows: ['a', 'b', 'c'], gone: []}; const actions = {add: {about: 'add one', run() { state.rows = ['new', ...state.rows] }}};
        function view() { return state.rows.map(r => ({type: 'row', children: [{type: 'text', text: r}, {type: 'button', label: 'Remove', action: () => { state.gone.push(r) }}]})) }";
    for to in ["Remove", "Ask for anything: not yet"] {
        for choose in [false, true] {
            let mut d = Desk::new("Rows", code);
            "not yet".chars().for_each(|c| d.key(Key::Char(c)));
            d.draw();
            d.key(Key::Tab);
            d.draw();
            let (n, one) = d.shell.read().into_iter().enumerate().rfind(|(_, r)| r.text == to).unwrap();
            d.rt.submit(d.now, Actor::User, fos_json::from_value(fos_json::json!({"do": "app.run", "name": "Rows", "action": "add"})).unwrap()).unwrap();
            d.draw();
            if choose {
                assert_eq!(d.shell.choose(n, &one.key, d.rt.state()), None);
            } else {
                d.shell.stand(n, &one.key, d.rt.state());
            }
            let sent = d.shell.key(Key::Enter, d.rt.state());
            // The prompt is always the same one.
            let draft = Some(Intent::User(Command::Prompt { text: "not yet".into() }));
            assert_eq!(sent, draft.filter(|_| to != "Remove"), "{to}");
        }
    }
    // Nor does the same name in another app count.
    let clear = |name: &str| format!("let state = {{n: 0}}; function view() {{ return [{{type: 'text', text: '{name}'}}, {{type: 'button', label: 'Clear', action: () => {{ state.n++ }}}}] }}");
    let mut d = Desk::new("One", &clear("same"));
    d.draw();
    let (n, one) = d.shell.read().into_iter().enumerate().find(|(_, r)| r.text == "Clear").unwrap();
    d.rt.submit(d.now, Actor::User, Command::ViewSave { name: "Two".into(), tree: None, code: Some(clear("same")), file: None }).unwrap();
    d.rt.submit(d.now, Actor::User, Command::ViewOpen { name: "Two".into(), screen: None }).unwrap();
    d.draw();
    assert_eq!(d.shell.choose(n, &one.key, d.rt.state()), None);
}

/// Enter goes from one input to the next, and then does what they are for. It never guesses.
#[test]
fn enter_in_an_input_goes_on() {
    let form = |rest: &str| format!("let state = {{got: ''}}; function view() {{ return [{rest}] }}");
    let (a, b) = ("{type: 'input', name: 'a'}", "{type: 'input', name: 'b'}");
    let button = |label: &str, main: bool| format!("{{type: 'button', label: '{label}', primary: {main}, action: f => {{ state.got = '{label}' + (f.a || '') + (f.b || '') }}}}");
    let all = [
        // Both, and then the main button, wherever it is after them.
        (form(&format!("{a}, {b}, {}, {}", button("No", false), button("Yes", true))), "Yesxy"),
        // Only one button could be meant.
        (form(&format!("{{type: 'row', children: [{a}, {}]}}", button("Add", false))), "Addx"),
        // Not sure enough.
        (form(&format!("{a}, {}", button("Delete", false))), ""),
    ];
    for (code, got) in all {
        let mut d = Desk::new("Form", &code);
        d.draw();
        d.key(Key::Tab);
        for c in ['x', 'y'].into_iter().take(if code.contains("'b'") { 2 } else { 1 }) {
            d.draw();
            d.key(Key::Char(c));
            d.draw();
            d.key(Key::Enter);
        }
        assert_eq!(d.data("Form")["got"], got, "{code}");
    }
}

/// What the pointer is on lights up, and a press beside a small button still means it.
#[test]
fn a_pointer_and_a_finger_find_buttons() {
    let code = "let state = {n: 0}; function view() { return [{type: 'box', width: 200, height: 24, fill: '#0000ff', label: 'More', action: () => state.n++}, {type: 'box', height: 100}] }";
    let mut d = Desk::new("Small", code);
    let px = d.draw();
    let blue = |of: fn(i32) -> i32| (0..W * H).filter(|i| px[*i as usize] == 0x0000ff).map(of);
    let (x, top, bottom) = (blue(|i| i % W).min().unwrap() + 50, blue(|i| i / W).min().unwrap(), blue(|i| i / W).max().unwrap());
    let settle = |d: &mut Desk| {
        while d.shell.glide(100) {}
        d.draw()[((top + 5) * W + x) as usize]
    };
    d.shell.hover(Some((x, top + 5)));
    assert_ne!(settle(&mut d), 0x0000ff);
    d.shell.hover(None);
    assert_eq!(settle(&mut d), 0x0000ff);
    for (y, n) in [(top + 5, 1), (bottom + 6, 2), (bottom + 30, 2)] {
        let press = d.shell.click(x, y, d.rt.state());
        d.carry_out(press);
        assert_eq!(d.data("Small")["n"], n, "at {y}, from {top} to {bottom}");
    }
}

/// Who gets sick from motion sees things where they go, at once.
#[test]
fn it_can_be_calm() {
    let mut d = Desk::new("Long", "let state = {}; function view() { return [{type: 'box', height: 3000, fill: ['#ff0000', '#0000ff']}] }");
    while d.shell.glide(100) {}
    d.shell.calm(true);
    d.shell.wheel(-1, -1, 0, 400);
    d.shell.glide(1);
    let at = d.draw();
    let column = |px: &[u32]| (60..H - 200).map(|y| px[(y * W + W / 2) as usize]).collect::<Vec<_>>();
    while d.shell.glide(100) {}
    assert!(column(&at) == column(&d.draw()), "it still moved");
    d.shell.wheel(-1, -1, 0, -4000);
    d.shell.glide(1);
    // And never past the end.
    d.shell.pan(300, 300, 0, -40);
    let at = d.draw();
    d.shell.glide(50);
    assert!(column(&at) == column(&d.draw()));
}

/// History after a few things happened, how high its timeline is, and the first and last place of its knob.
fn timeline() -> (Desk, i32, (i32, i32)) {
    let mut d = Desk::new("A", "let state = {}; function view() { return [{type: 'text', text: 'a'}] }");
    (0..20).for_each(|i| d.typed(&format!("/write file{i} x")));
    d.key(Key::F(3));
    d.draw();
    d.pass(20);
    // The page comes in from the side.
    for _ in 0..50 {
        d.shell.glide(100);
        d.draw();
    }
    let line = d.shell.read().into_iter().find(|w| matches!(w.role, Role::Timeline(_))).expect("no timeline").rect;
    (d, line.y + line.h / 2, (line.x + 9, line.x + line.w - 9))
}

/// Where the middle of the knob is, which is the only white on its line.
fn knob(d: &mut Desk, y: i32) -> i32 {
    d.draw();
    d.pass(20);
    let px = d.draw();
    let white: Vec<i32> = (0..W).filter(|x| px[(y * W + x) as usize] == 0xffffff).collect();
    assert!(white.len() > 9, "the knob isn't at this height");
    (white[0] + white[white.len() - 1]) / 2
}

/// The knob of the timeline stays under the hand, and the page shows what the knob says.
#[test]
fn the_timeline_can_be_dragged() {
    let (mut d, y, (first, last)) = timeline();
    let near = |a: i32, b: i32| (a - b).abs() <= 1;
    assert!(near(knob(&mut d, y), last));
    // Pressed anywhere, it comes to the pointer.
    d.shell.down(W / 2, y, d.rt.state());
    let at = knob(&mut d, y);
    assert!(near(at, W / 2), "{at}");
    let middle = d.shell.moment().unwrap();
    // A slow hand moves it as far as a fast one, though there are fewer moments than pixels.
    for x in (W / 2 - 150..W / 2).rev() {
        d.shell.drag(x, y + 90);
        let at = knob(&mut d, y);
        assert!(near(at, x), "{at} and not {x}");
    }
    let earlier = d.shell.moment().unwrap();
    assert!(earlier < middle, "{earlier} {middle}");
    // Beyond an end it waits there until the hand is back.
    for (x, stays) in [(first - 200, first), (first - 60, first), (first + 40, first + 40), (last + 200, last), (last + 50, last)] {
        d.shell.drag(x, y);
        let at = knob(&mut d, y);
        assert!(near(at, stays), "{at} and not {stays} for {x}");
    }
    assert_eq!(d.shell.moment(), None);
    // Let go, it goes to the moment that it chose, and the pointer no longer moves it.
    d.shell.drag(first + 200, y);
    let held = knob(&mut d, y);
    let chosen = d.shell.moment();
    d.shell.up(first + 200, y, d.rt.state());
    let rests = knob(&mut d, y);
    assert!((rests - held).abs() < 20, "{rests} {held}");
    d.shell.drag(last, y);
    assert_eq!((knob(&mut d, y), d.shell.moment()), (rests, chosen));
    // Taken at its edge, it doesn't jump, and neither does a click change the moment.
    d.shell.down(rests + 6, y, d.rt.state());
    assert_eq!((knob(&mut d, y), d.shell.moment()), (rests, chosen));
    d.shell.drag(rests + 106, y);
    assert_eq!(knob(&mut d, y), rests + 100);
}

/// A finger moves the timeline like a pointer does, and only while it's on the glass.
#[test]
fn a_finger_drags_the_timeline() {
    let (mut d, y, (first, last)) = timeline();
    d.shell.finger(Some((last, y)));
    // The browser says where a finger was once it moved some way.
    for i in 1..=100 {
        d.shell.pan(last - 8, y, 3, 0);
        assert!((knob(&mut d, y) - (last - 3 * i)).abs() <= 1);
    }
    d.shell.pan(last - 8, y, 9000, 0);
    assert!((knob(&mut d, y) - first).abs() <= 1);
    d.shell.pan(last - 8, y, -9000, 0);
    assert!((knob(&mut d, y) - (last - 300)).abs() <= 1);
    d.shell.finger(None);
    let rests = (knob(&mut d, y), d.shell.moment());
    assert!(rests.1.is_some());
    // What it set in motion goes on elsewhere, but not here.
    d.shell.pan(last - 8, y, 40, 0);
    assert_eq!((knob(&mut d, y), d.shell.moment()), rests);
    // A tap brings the knob there.
    d.shell.finger(Some((W / 2, y)));
    d.shell.finger(None);
    d.shell.click(W / 2, y, d.rt.state());
    assert!((knob(&mut d, y) - W / 2).abs() < 20);
    assert_ne!(d.shell.moment(), rests.1);
    // However far something says that it moved, the knob stays on the line.
    d.shell.finger(Some((W / 2, y)));
    for (by, end) in [(i32::MIN, last), (i32::MIN, last), (i32::MAX, first), (i32::MAX, first), (i32::MAX, first), (i32::MIN, last)] {
        (0..2).for_each(|_| d.shell.pan(W / 2, y, by, 0));
        assert!((knob(&mut d, y) - end).abs() <= 1);
        assert_eq!(d.shell.moment().is_none(), end == last);
    }
}

/// Someone who changes their mind lets go somewhere else. Until then, what is pressed is lit.
#[test]
fn a_press_counts_where_it_ends() {
    let code = "let state = {n: 0}; function view() { return [{type: 'box', width: 200, height: 60, fill: '#0000ff', label: 'More', action: () => state.n++}, {type: 'box', height: 100}] }";
    let mut d = Desk::new("Press", code);
    let first = d.draw().iter().position(|p| *p == 0x0000ff).unwrap() as i32;
    let (x, y) = (first % W + 50, first / W + 9);
    let blue = |d: &mut Desk| {
        while d.shell.glide(100) {}
        d.draw()[(y * W + x) as usize] == 0x0000ff
    };
    let press = |d: &mut Desk, from: (i32, i32), to: (i32, i32)| {
        let down = d.shell.down(from.0, from.1, d.rt.state());
        assert_eq!(down, None, "it didn't wait");
        assert!(!blue(d), "nothing shows that it's held");
        d.shell.drag(to.0, to.1);
        assert_eq!(blue(d), from != to);
        let up = d.shell.up(to.0, to.1, d.rt.state());
        d.carry_out(up);
        assert!(blue(d));
    };
    press(&mut d, (x, y), (x + 600, y));
    assert_eq!(d.data("Press")["n"], 0);
    press(&mut d, (x, y), (x, y));
    assert_eq!(d.data("Press")["n"], 1);
    // From one thing to another is neither.
    for (from, to) in [((x, y), (40, 24)), ((40, 24), (x, y))] {
        d.shell.down(from.0, from.1, d.rt.state());
        d.shell.drag(to.0, to.1);
        let up = d.shell.up(to.0, to.1, d.rt.state());
        assert!(up.is_none() && d.shell.depth() == 1, "it pressed where it came up");
    }
    // The agent's own buttons and the way back wait too.
    for at in [(W / 2 + 193, H - 47), (40, 24)] {
        assert_eq!(d.shell.down(at.0, at.1, d.rt.state()), None);
        d.shell.up(x + 600, y, d.rt.state());
        assert_eq!(d.shell.depth(), 1, "{at:?} didn't wait");
        d.shell.down(at.0, at.1, d.rt.state());
        d.shell.up(at.0, at.1, d.rt.state());
        assert_ne!(d.shell.depth(), 1, "{at:?} did nothing");
        d.key(Key::Esc);
    }
}

/// A page gives way past its end as long as a finger holds it there, and comes back once
/// it lets go. What still arrives of a push after that doesn't keep it there.
#[test]
fn the_end_of_a_page_gives_way() {
    let mut d = Desk::new("Long", "let state = {}; function view() { return [{type: 'box', height: 3000, fill: '#0000ff'}] }");
    while d.shell.glide(100) {}
    let top = |d: &mut Desk| (d.draw().iter().skip((W / 2) as usize).step_by(W as usize).position(|p| *p == 0x0000ff).unwrap()) as i32;
    let rests = top(&mut d);
    d.shell.finger(Some((600, 300)));
    (0..20).for_each(|_| d.shell.pan(600, 300, 0, -10));
    while d.shell.glide(100) {}
    let held = top(&mut d);
    assert!((60..150).contains(&(held - rests)), "held {held}, at rest {rests}");
    // Back by as much, and it's where it was.
    (0..20).for_each(|_| d.shell.pan(600, 300, 0, 10));
    assert_eq!(top(&mut d), rests);
    (0..20).for_each(|_| d.shell.pan(600, 300, 0, -10));
    d.shell.finger(None);
    let mut most = 0;
    for ms in (0..1500).step_by(16) {
        // It was thrown, and that goes on for a while.
        d.shell.pan(600, 300, 0, -12);
        d.shell.glide(16);
        most = most.max(top(&mut d) - rests);
        assert!(ms < 700 || top(&mut d) == rests, "still {} past its end after {ms} ms", top(&mut d) - rests);
    }
    assert!(most > 20, "only {most}");
}

/// Everything that is on the screen can be heard, and pressed by who only hears it.
#[test]
fn the_screen_can_be_heard() {
    let code = "let state = {n: 0}; function view() { return [{type: 'heading', text: 'Counter'}, {type: 'text', text: 'Pressed ' + state.n}, {type: 'button', label: 'Again', action: () => state.n++}, {type: 'input', name: 'note'}] }";
    let mut d = Desk::new("Count", code);
    let heard = |d: &mut Desk| {
        d.draw();
        d.shell.read()
    };
    let has = |all: &[Read], role: Role, text: &str| all.iter().position(|r| (r.role, r.text.as_str()) == (role, text)).unwrap_or_else(|| panic!("no {text} in {all:?}"));
    let all = heard(&mut d);
    let (back, title, says, button) = (has(&all, Role::Button, "Back to Home"), has(&all, Role::Heading, "Counter"), has(&all, Role::Text, "Pressed 0"), has(&all, Role::Button, "Again"));
    assert!(back < title && title < says && says < button);
    has(&all, Role::Input, "note");
    has(&all, Role::Button, "Open the conversation");
    let press = d.shell.choose(button, &all[button].key, d.rt.state());
    d.carry_out(press);
    has(&heard(&mut d), Role::Text, "Pressed 1");
    // Whoever pressed it is on it.
    assert!(heard(&mut d)[button].here);
    // What has changed since isn't what someone meant, and nor is what they came from.
    assert_eq!(d.shell.choose(button, &all[button].key.replace("Again", "Delete"), d.rt.state()), None);
    assert!(!heard(&mut d).iter().any(|r| r.here));
    d.focus_prompt();
    // What Tab gets to is said too, also the way back.
    let mut reached = vec![];
    for _ in 0..6 {
        d.key(Key::Tab);
        reached.extend(heard(&mut d).iter().find(|r| r.here).map(|r| r.text.clone()));
    }
    assert_eq!(reached, ["Again", "note", "Back to Home", "Use the dark theme", "Show something beside this", "Open the conversation"]);
    d.focus_prompt();
    (0..3).for_each(|_| d.key(Key::Tab));
    d.key(Key::Enter);
    has(&heard(&mut d), Role::Heading, "Home");
}

/// What the tour says stays, so the end of the page has to come out from under it. And on a
/// narrow screen, an empty conversation says all of what it says.
#[test]
fn nothing_stays_hidden_on_a_phone() {
    let mut rt = runtime();
    // Words are the brightest there.
    rt.submit(1000, Actor::User, Command::ThemeSet { name: "dark".into() }).unwrap();
    let (w, h) = (390, 640);
    let (mut fonts, mut px) = (Fonts::new(), vec![0u32; (w * h) as usize]);
    let mut shell = Shell::new(rt.state());
    let mut settle = |shell: &mut Shell, px: &mut Vec<u32>| for _ in 0..3 {
        shell.draw(rt.state(), 1000, STATUS, &mut Canvas::new(px, w, h, w as usize), &mut fonts);
        while shell.glide(50) {}
    };
    settle(&mut shell, &mut px);
    shell.wheel(-1, -1, 0, 9000);
    settle(&mut shell, &mut px);
    let all = shell.read();
    let said = all.iter().find(|r| r.role == Role::Said).expect("the tour says nothing").rect;
    let last = all.iter().find(|r| r.text.starts_with("Help")).unwrap().rect;
    assert!(last.y > 48 && last.y + last.h <= said.y, "{last:?} is behind {said:?}");
    shell.key(Key::Agent, rt.state());
    settle(&mut shell, &mut px);
    // The words are 20 from the side of the panel, which is 16 from that of the screen.
    let bright = |p: u32| p >> 8 & 0xff > 0x90;
    let (right, words) = (w - 16 - 18, h - 190..h - 90);
    let beyond = words.clone().flat_map(|y| (right..w - 17).map(move |x| (x, y))).filter(|(x, y)| bright(px[(y * w + x) as usize])).count();
    let inside = words.flat_map(|y| (36..right).map(move |x| (x, y))).filter(|(x, y)| bright(px[(y * w + x) as usize])).count();
    assert!(beyond == 0 && inside > 500, "{beyond} beyond, {inside} inside");
}

/// A touchpad and a finger have the page at once, however far they go. A wheel only says how far,
/// so the page glides there, and turning on makes it faster without a jolt.
#[test]
fn a_wheel_glides_and_a_hand_holds() {
    let mut d = Desk::new("Long", "let state = {}; function view() { return [{type: 'box', height: 700}, {type: 'box', height: 3000, fill: '#0000ff'}] }");
    d.draw();
    while d.shell.glide(100) {}
    // Only what moved is drawn, as in every picture of a scroll.
    let top = |d: &mut Desk| {
        d.shell.draw_moved(d.rt.state(), &mut Canvas::new(&mut d.px, W, H, W as usize), &mut d.fonts);
        d.px.iter().skip((W / 2) as usize).step_by(W as usize).position(|p| *p == 0x0000ff).map_or(H, |y| y as i32)
    };
    d.shell.pan(600, 300, 0, 200);
    assert!(d.shell.glide(16));
    let first = top(&mut d);
    d.shell.pan(600, 300, 0, 150);
    d.shell.glide(16);
    assert_eq!(top(&mut d), first - 150);
    d.shell.pan(600, 300, 0, -150);
    d.shell.glide(16);
    assert_eq!(top(&mut d), first);
    let mut at = vec![first];
    for i in 0..40 {
        if i == 0 || i == 5 {
            d.shell.wheel(600, 300, 0, 100);
        }
        d.shell.glide(8);
        at.push(top(&mut d));
    }
    assert_eq!(at[40], first - 200);
    let steps: Vec<i32> = at.windows(2).map(|w| w[0] - w[1]).collect();
    assert!(steps.iter().all(|s| (0..20).contains(s)) && steps.windows(2).all(|w| (w[0] - w[1]).abs() < 6), "{steps:?}");
    // A hand that goes back doesn't have to wait for the wheel.
    d.shell.wheel(600, 300, 0, 100);
    d.shell.pan(600, 300, 0, -10);
    while d.shell.glide(100) {}
    assert_eq!(top(&mut d), first - 190);
}

/// What a finger threw goes on ever slower, as far however often it's drawn, and until a finger catches it.
#[test]
fn a_fling_runs_out() {
    let code = "let state = {}; function view() { return [{type: 'box', height: 2500}, {type: 'box', height: 9000, fill: '#0000ff'}] }";
    let far = |ms: u64, caught: bool| {
        let mut d = Desk::new("Long", code);
        d.draw();
        while d.shell.glide(100) {}
        let top = |d: &mut Desk| d.draw().iter().skip((W / 2) as usize).step_by(W as usize).position(|p| *p == 0x0000ff);
        d.shell.finger(Some((600, 300)));
        d.shell.pan(600, 300, 0, 1900);
        d.shell.finger(None);
        let from = top(&mut d).unwrap() as i32;
        d.shell.fling(600, 300, 0, 1000);
        let mut at = vec![from];
        for _ in 0..4000 / ms {
            d.shell.glide(ms);
            at.push(top(&mut d).unwrap() as i32);
            if caught && at.len() == 10 {
                d.shell.finger(Some((600, 300)));
                d.shell.finger(None);
            }
        }
        at.iter().map(|y| from - y).collect::<Vec<_>>()
    };
    let fast = far(8, false);
    // 1000 pixels in a second, a five hundredth less with every millisecond.
    assert!((470..=500).contains(fast.last().unwrap()), "{fast:?}");
    assert!(fast[1] >= 7 && fast.windows(2).all(|w| w[1] >= w[0]), "{fast:?}");
    assert!((fast.last().unwrap() - far(33, false).last().unwrap()).abs() < 3);
    let caught = far(8, true);
    assert_eq!(caught[9], *caught.last().unwrap());
}

/// In a box, a fling is over where the box ends, and nothing is drawn for it after that.
#[test]
fn a_fling_ends_with_its_box() {
    let mut d = Desk::new("Box", "let state = {}; function view() { return [{type: 'box', scroll: true, height: 400, children: [{type: 'box', height: 700}, {type: 'box', height: 100, fill: '#0000ff'}]}, {type: 'box', height: 3000}] }");
    let settle = |d: &mut Desk| (0..200).filter(|_| { let moves = d.shell.glide(16); d.draw(); moves }).count();
    d.draw();
    settle(&mut d);
    let blue = |d: &mut Desk| d.draw().iter().filter(|p| **p == 0x0000ff).count();
    assert_eq!(blue(&mut d), 0);
    d.shell.finger(Some((600, 200)));
    d.shell.pan(600, 200, 0, 10);
    d.shell.finger(None);
    d.shell.fling(600, 200, 0, 20_000);
    let moves = settle(&mut d);
    assert!(blue(&mut d) > 1000, "it didn't get there");
    assert!((2..30).contains(&moves), "it moved in {moves} pictures");
}

/// Whoever reads further up keeps the same words in sight, also when something above them comes or goes.
#[test]
fn what_someone_reads_stays() {
    reads_on("", 1000, "Message 40");
    // A list at the side stays where it is, and says nothing about where the page went.
    reads_on("{type: 'box', side: true, gap: 0, children: Array.from({length: 30}, (_, i) => ({type: 'text', text: 'Beside ' + i}))},", 400, "Message 29");
}

fn reads_on(side: &str, down: i32, word: &str) {
    let code = "let state = {from: 20, tall: 40}; function view() { return {type: 'box', follow: 'talk', gap: 0, children: [SIDE
        {type: 'button', label: 'Shorter', action: () => { state.from = 25 }}, {type: 'button', label: 'Taller', action: () => { state.tall = 300 }}, {type: 'box', height: state.tall},
        ...Array.from({length: 60 - state.from}, (_, i) => ({type: 'box', height: 60, children: [{type: 'text', text: 'Message ' + (i + state.from)}]}))]} }".replace("SIDE", side);
    let mut d = Desk::new("Talk", &code);
    d.draw();
    while d.shell.glide(100) {}
    let (shorter, taller) = {
        d.shell.wheel(600, 300, 0, -9000);
        while d.shell.glide(100) {}
        d.draw();
        let all = d.shell.read();
        let at = |name: &str| all.iter().position(|r| r.text == name).map(|n| (n, all[n].key.clone())).unwrap();
        (at("Shorter"), at("Taller"))
    };
    let place = |d: &mut Desk, name: &str| {
        d.draw();
        d.shell.read().iter().find(|r| r.text == name).unwrap_or_else(|| panic!("{name} is out of sight")).rect.y
    };
    let press = |d: &mut Desk, (n, key): &(usize, String)| d.shell.choose(*n, key, d.rt.state());
    // The presses come from elsewhere, such as the agent, so they are carried out once someone reads on.
    let (first, second) = (press(&mut d, &shorter), press(&mut d, &taller));
    d.shell.wheel(600, 300, 0, down);
    while d.shell.glide(100) {}
    let before = place(&mut d, word);
    d.carry_out(first);
    assert_eq!(place(&mut d, word), before, "five went above it");
    d.carry_out(second);
    assert_eq!(place(&mut d, word), before, "something above it grew");
    // At the end, that is what stays in sight.
    d.shell.wheel(600, 300, 0, 9000);
    while d.shell.glide(100) {}
    assert_eq!(d.shell.ends(), (false, true));
}

/// The conversation goes with a finger as a page does: at once, less and less past its end, and
/// back once it's let go.
#[test]
fn a_finger_holds_the_conversation() {
    let mut d = Desk::new("Any", "let state = {}; function view() { return [] }");
    (0..30).for_each(|n| d.typed(&format!("/rm {}", "no".repeat(n))));
    d.key(Key::Agent);
    let settle = |d: &mut Desk| for _ in 0..3 {
        d.draw();
        while d.shell.glide(100) {}
    };
    // How much of each line of the screen is lit by words. No two are as long.
    let lit = |d: &mut Desk| -> Vec<i32> {
        let px = d.draw();
        let row = |y: i32| (W / 2 - 300..W / 2 + 300).filter(|x| px[(y * W + x) as usize] >> 8 & 0xff > 0xb0).count() as i32;
        (0..H).map(row).collect()
    };
    let moved = |from: &[i32], to: &[i32]| (-200i32..200).min_by_key(|by| (300..450).map(|y: i32| (to[y as usize] - from[(y - by) as usize]).abs()).sum::<i32>()).unwrap();
    settle(&mut d);
    let rests = lit(&mut d);
    let drag = |d: &mut Desk, by: i32| (0..by.abs() / 10).for_each(|_| d.shell.pan(W / 2, H / 2, 0, by.signum() * 10));
    d.shell.finger(Some((W / 2, H / 2)));
    drag(&mut d, -40);
    assert_eq!(moved(&rests, &lit(&mut d)), 40, "it comes later than the finger");
    drag(&mut d, 40);
    assert_eq!(moved(&rests, &lit(&mut d)), 0);
    drag(&mut d, 200);
    settle(&mut d);
    let held = moved(&rests, &lit(&mut d));
    assert!((-150..-60).contains(&held), "{held}");
    d.shell.finger(None);
    settle(&mut d);
    assert_eq!(moved(&rests, &lit(&mut d)), 0);
}

/// A finger that comes down on a page that still moves only stops it.
#[test]
fn a_moving_page_is_caught() {
    let code = "let state = {n: 0}; function view() { return [{type: 'box', height: 3000, label: 'More', fill: '#0000ff', action: () => state.n++}] }";
    let mut d = Desk::new("Long", code);
    d.draw();
    let tap = |d: &mut Desk| {
        d.shell.finger(Some((600, 300)));
        d.shell.finger(None);
        let done = d.shell.click(600, 300, d.rt.state());
        d.carry_out(done);
        d.data("Long")["n"].as_i64().unwrap()
    };
    assert_eq!(tap(&mut d), 1);
    d.shell.pan(600, 300, 0, 30);
    d.shell.glide(16);
    assert_eq!(tap(&mut d), 1, "it was pressed");
    d.shell.glide(100);
    assert_eq!(tap(&mut d), 2);
    // At its end nothing moves, however hard it was pushed.
    d.shell.pan(600, 300, 0, i32::MAX);
    while d.shell.glide(100) {}
    d.shell.pan(600, 300, 0, 30);
    assert_eq!(tap(&mut d), 3);
}

/// Space presses what has the focus, and other letters are for the agent, unless it's an input.
#[test]
fn no_letter_is_lost() {
    let mut d = Desk::new("Count", "let state = {n: 0}; function view() { return [{type: 'button', label: 'More', action: () => state.n++}, {type: 'input', name: 'note'}] }");
    d.draw();
    d.key(Key::Tab);
    d.key(Key::Char(' '));
    assert_eq!(d.data("Count")["n"], 1);
    d.key(Key::Char('h'));
    d.key(Key::Char(' '));
    d.key(Key::Char('o'));
    d.draw();
    assert!(d.shell.read().iter().any(|r| r.role == Role::Prompt && r.text == "Ask for anything: h o"), "{:?}", d.shell.read());
    assert_eq!(d.data("Count")["n"], 1);
}

/// What the agent says is put away or opened by a press, and that too can be taken back.
#[test]
fn a_press_on_the_bubble_waits() {
    let mut d = Desk::new("Any", "let state = {}; function view() { return [] }");
    d.typed("/nonsense");
    let said = |d: &mut Desk| {
        d.draw();
        while d.shell.glide(5) {}
        d.shell.read().into_iter().find(|r| r.role == Role::Said).map(|r| (r.rect.x + 9, r.rect.y + 9))
    };
    d.draw();
    d.shell.glide(300);
    d.draw();
    let at = d.shell.read().into_iter().find(|r| r.role == Role::Said).map(|r| (r.rect.x + 9, r.rect.y + 9)).unwrap();
    assert_eq!(d.shell.down(at.0, at.1, d.rt.state()), None);
    d.shell.up(9, 400, d.rt.state());
    d.draw();
    assert!(d.shell.read().iter().any(|r| r.role == Role::Said), "it's gone, though someone thought better of it");
    d.shell.down(at.0, at.1, d.rt.state());
    d.shell.up(at.0, at.1, d.rt.state());
    assert_eq!(said(&mut d), None);
}

/// A finger that goes down takes what is said above the pill along, and puts it away.
#[test]
fn what_is_said_can_be_swiped_away() {
    let mut d = Desk::new("Long", "let state = {}; function view() { return [{type: 'box', height: 3000, fill: 'card'}] }");
    let look = |d: &mut Desk, saying: Option<&str>, asks: bool| {
        for _ in 0..3 {
            let status = Status { saying, asks, ..STATUS };
            d.shell.draw(d.rt.state(), 1000, status, &mut Canvas::new(&mut d.px, W, H, W as usize), &mut d.fonts);
            // Not for so long that it goes by itself.
            (0..40).for_each(|_| { d.shell.glide(16); });
        }
        d.shell.read().into_iter().find(|r| matches!(r.role, Role::Said | Role::Saying)).map(|r| (r.text, (r.rect.x + 9, r.rect.y + 9)))
    };
    // As a page sends it: where it began, and then how far it went, against the way it went.
    let pull = |d: &mut Desk, (x, y): (i32, i32), way: &[i32]| {
        d.shell.finger(Some((x, y)));
        way.iter().for_each(|by| d.shell.pan(x, y, 0, -by));
    };
    let swipe = |d: &mut Desk, at: (i32, i32), way: &[i32]| {
        pull(d, at, way);
        d.shell.finger(None);
    };
    d.shell.wheel(-1, -1, 0, 400);
    // The tour says something about what is in the prompt.
    d.key(Key::Char('h'));
    let (hint, at) = look(&mut d, None, false).expect("the tour says nothing");
    let page = d.shell.ends();
    let still = d.draw();
    pull(&mut d, at, &[10, 5]);
    assert_ne!(d.draw(), still, "it doesn't go along");
    d.shell.finger(None);
    assert_eq!(look(&mut d, None, false).unwrap().0, hint, "a little isn't enough");
    assert_eq!(d.draw(), still, "it isn't back in its place");
    swipe(&mut d, at, &[10, 40, -45]);
    assert_eq!(look(&mut d, None, false).unwrap().0, hint, "someone thought better of it");
    swipe(&mut d, at, &[10, 40]);
    d.shell.fling(at.0, at.1, 0, -4000);
    (0..5).for_each(|_| { d.shell.glide(16); });
    // What is left of a flick isn't for the page.
    (0..20).for_each(|_| { d.shell.pan(at.0, at.1, 0, -60); d.shell.glide(16); });
    assert_eq!(d.shell.ends(), page, "the page went along");
    assert_eq!(look(&mut d, None, false), None);
    // Who starts the tour again wants to see it.
    d.rt.submit(d.now, Actor::User, Command::Tour { on: false }).unwrap();
    assert_eq!(look(&mut d, None, false), None);
    d.rt.submit(d.now, Actor::User, Command::Tour { on: true }).unwrap();
    assert_eq!(look(&mut d, None, false).unwrap().0, hint);
    d.rt.submit(d.now, Actor::User, Command::Tour { on: false }).unwrap();
    d.key(Key::Backspace);

    // What the system says.
    d.typed("/nonsense");
    let (_, at) = look(&mut d, None, false).unwrap();
    swipe(&mut d, at, &[50]);
    assert_eq!(look(&mut d, None, false), None);

    // Up is for the page, and stays so.
    d.typed("/nonsense");
    let (_, at) = look(&mut d, None, false).unwrap();
    d.shell.wheel(-1, -1, 0, -99999);
    look(&mut d, None, false);
    assert!(d.shell.ends().0);
    swipe(&mut d, at, &[-90, 40]);
    assert!(look(&mut d, None, false).is_some() && !d.shell.ends().0);

    // What came while the finger was there hasn't been read.
    d.key(Key::Esc);
    d.rt.submit(d.now, Actor::User, Command::Prompt { text: "x".into() }).unwrap();
    let id = d.rt.pump(d.now).unwrap()[0].id;
    d.rt.effect_done(d.now, id, EffectResult::Failed("no such model".into())).unwrap();
    let (problem, at) = look(&mut d, None, false).unwrap();
    pull(&mut d, at, &[50]);
    d.shell.notify("Something else".into());
    look(&mut d, None, false);
    d.shell.finger(None);
    let (words, at) = look(&mut d, None, false).unwrap();
    assert_eq!(words, "Something else");
    // It's in front of the problem, which still has to be read.
    swipe(&mut d, at, &[50]);
    let (words, at) = look(&mut d, None, false).expect("the problem went with it");
    assert_eq!(words, problem);
    swipe(&mut d, at, &[50]);
    assert_eq!(look(&mut d, None, false), None);

    // Work waits for the answer to a question, so putting it away is one.
    let (_, at) = look(&mut d, None, true).unwrap();
    swipe(&mut d, at, &[10]);
    assert_eq!(d.shell.left(d.rt.state()), None);
    swipe(&mut d, at, &[50]);
    assert_eq!(d.shell.left(d.rt.state()), Some(Intent::User(Command::AccountSkip { account: "google".into() })));
    assert_eq!(d.shell.left(d.rt.state()), None, "it answers twice");
}

/// A finger pushes the conversation back into the pill, also over its words when there is nothing
/// earlier to scroll to.
#[test]
fn the_conversation_can_be_swiped_away() {
    let mut d = Desk::new("Any", "let state = {}; function view() { return [] }");
    let settle = |d: &mut Desk| for _ in 0..3 {
        d.draw();
        while d.shell.glide(16) {}
    };
    let open = |d: &mut Desk| {
        settle(d);
        d.shell.read().iter().any(|r| r.text == "Close the conversation")
    };
    let swipe = |d: &mut Desk, (x, y): (i32, i32), way: &[i32]| {
        d.shell.finger(Some((x, y)));
        for by in way {
            d.shell.pan(x, y, 0, -by);
            d.draw();
            d.shell.glide(16);
        }
        d.shell.finger(None);
    };
    // Short, with nothing to scroll.
    d.key(Key::Agent);
    assert!(open(&mut d));
    let places = |d: &Desk| d.shell.read().into_iter().map(|r| (r.text, r.rect)).collect::<Vec<_>>();
    let still = places(&d);
    let words = (W / 2, H - 100);
    swipe(&mut d, words, &[10, 20, 100, -90]);
    assert!(open(&mut d), "someone thought better of it");
    assert_eq!(places(&d), still, "it isn't back in its place");
    swipe(&mut d, words, &[20, 50]);
    assert!(!open(&mut d));

    (0..30).for_each(|n| d.typed(&format!("/rm {}", "no".repeat(n))));
    d.key(Key::Agent);
    assert!(open(&mut d));
    let words = (W / 2, H / 2);
    swipe(&mut d, words, &[90]);
    assert!(open(&mut d) && d.shell.ends() != (true, true), "its words can't be scrolled");
    let names = d.shell.read().into_iter().find(|r| r.text == "Files").unwrap().rect;
    // From its names, the prompt, and beside it. However far, and with nothing drawn that isn't there.
    for from in [(names.x + 5, names.y + 5), (W / 2, H - 40), (20, 300)] {
        swipe(&mut d, from, &[5, 60, 300, 2000]);
        assert!(!open(&mut d), "{from:?}");
        d.key(Key::Agent);
        assert!(open(&mut d));
        swipe(&mut d, from, &[-90]);
        assert!(open(&mut d), "{from:?} closes it on the way up");
    }
    // At their start, its words push it too.
    d.shell.wheel(W / 2, H / 2, 0, -99999);
    settle(&mut d);
    swipe(&mut d, words, &[90]);
    assert!(!open(&mut d));
}

/// Of an answer that is still coming, the rest goes too, whatever else is said in between. The
/// conversation has it all the same, and something else the agent says shows.
#[test]
fn a_swiped_answer_stays_away() {
    for swiped in [false, true] {
        let mut d = Desk::new("Any", "let state = {}; function view() { return [] }");
        d.rt.submit(d.now, Actor::User, Command::Tour { on: false }).unwrap();
        d.rt.submit(d.now, Actor::User, Command::TimerSet { secs: 1, label: "Tea".into() }).unwrap();
        d.rt.submit(d.now, Actor::User, Command::Prompt { text: "x".into() }).unwrap();
        let id = d.rt.pump(d.now).unwrap()[0].id;
        let look = |d: &mut Desk, saying: Option<&str>| {
            for _ in 0..3 {
                d.shell.draw(d.rt.state(), 1000, Status { saying, ..STATUS }, &mut Canvas::new(&mut d.px, W, H, W as usize), &mut d.fonts);
                (0..40).for_each(|_| { d.shell.glide(16); });
            }
            d.shell.read().into_iter().find(|r| matches!(r.role, Role::Said | Role::Saying)).map(|r| (r.text, r.rect))
        };
        let (_, at) = look(&mut d, Some("All")).unwrap();
        if swiped {
            d.shell.finger(Some((at.x + 9, at.y + 9)));
            d.shell.pan(at.x + 9, at.y + 9, 0, -50);
            look(&mut d, Some("All is"));
            d.shell.finger(None);
        }
        assert_eq!(look(&mut d, Some("All is")).is_none(), swiped);
        d.now += 5000;
        d.rt.pump(d.now).unwrap();
        assert!(d.rt.state().chat.back().unwrap().text.contains("Tea"));
        let (words, _) = look(&mut d, Some("All is we")).unwrap();
        assert_eq!(words.contains("Tea"), swiped, "{words}");
        d.key(Key::Agent);
        let (words, _) = look(&mut d, Some("All is we")).unwrap();
        assert!(words.contains("All is we"), "the conversation leaves it out: {words}");
        d.key(Key::Agent);
        assert_eq!(look(&mut d, Some("Now this")).unwrap().0, "Now this");
        d.rt.effect_done(d.now, id, EffectResult::Ok(r#"{"say": "All is well.", "commands": [], "done": true}"#.into())).unwrap();
        assert!(d.rt.state().chat.back().unwrap().text.contains("All is well."));
        assert_eq!(look(&mut d, None).is_none(), swiped);
    }
}

/// However much apps have to say, the conversation keeps only the latest of each, and the
/// person's own words stay. A press on it leads to the app, from the bubble too.
#[test]
fn news_of_apps_is_one_line_each() {
    const BUSY: &str = "let state = {}; function view() { return [{type: 'text', text: 'All of it'}] }";
    let mut d = Desk::new("Busy", BUSY);
    let tell = |d: &mut Desk, c: Command| assert!(matches!(d.rt.submit(d.now, Actor::User, c).unwrap(), Outcome::Done(_)));
    tell(&mut d, Command::Tour { on: false });
    tell(&mut d, Command::ViewSave { name: "Calm".into(), tree: None, code: Some("let state = {}; function view() { return [] }".into()), file: None });
    let says = |d: &mut Desk, app: &str, text: &str| {
        let action = fos_json::json!({"do": "notice", "text": text});
        d.rt.submit_raw(0, d.now, app, &action).unwrap();
        d.now += 10;
    };
    let open = |d: &Desk| d.rt.state().open_on(0).map(String::from);
    let lines = |d: &Desk| d.rt.state().chat.iter().map(|c| c.text.clone()).collect::<Vec<_>>();
    says(&mut d, "Calm", "Rain at five.");
    tell(&mut d, Command::Prompt { text: "remember me".into() });
    // More than the conversation has room for.
    (0..150).for_each(|n| says(&mut d, "Busy", &format!("Number {n} is done.")));
    assert_eq!(lines(&d), ["Calm: Rain at five.", "remember me", "Busy: Number 149 is done."]);
    let shown = model_request(d.rt.state(), &[], 1, None, fos_json::Value::Null)["chat"].to_string();
    assert!(shown.contains("remember me") && shown.contains("149 earlier from this app"), "{shown}");
    let mut d = d.restart();
    assert_eq!(lines(&d).len(), 3);

    // The bubble leads to it.
    let settle = |d: &mut Desk| (0..4).for_each(|_| {
        d.draw();
        (0..40).for_each(|_| { d.shell.glide(16); });
    });
    tell(&mut d, Command::ViewClose { screen: None });
    says(&mut d, "Busy", "One more.");
    settle(&mut d);
    let at = d.shell.read().into_iter().find(|r| r.text.contains("One more.")).expect("it's said").rect;
    assert_eq!(open(&d), None);
    let go = d.shell.click(at.x + 9, at.y + 9, d.rt.state());
    d.carry_out(go);
    assert_eq!(open(&d).as_deref(), Some("Busy"));

    // So does its line in the conversation, by hand and by keyboard.
    d.key(Key::Agent);
    settle(&mut d);
    let at = d.shell.read().into_iter().find(|r| r.text == "Calm: Rain at five.").expect("it's there").rect;
    let go = d.shell.click(at.x + 2, at.y + 2, d.rt.state());
    d.carry_out(go);
    assert_eq!(open(&d).as_deref(), Some("Calm"));
    d.key(Key::Agent);
    settle(&mut d);
    let there = (0..40).any(|_| {
        d.key(Key::Tab);
        d.shell.read().iter().any(|r| r.here && r.text == "Open Busy")
    });
    assert!(there, "the keyboard can't get there");
    d.key(Key::Enter);
    assert_eq!(open(&d).as_deref(), Some("Busy"));

    // An older version kept all of it. The next news tidies that up.
    let mut old = fos_json::to_value(d.rt.state());
    let line = |n: u64| fos_json::json!({"at": n, "from": "system", "text": format!("Busy: {n}"), "turn": null});
    old["chat"] = fos_json::Value::Array((0..20).map(line).collect());
    let mut s: State = fos_json::from_value(old).unwrap();
    assert_eq!(s.chat.len(), 20);
    s.apply(&Event { at: s.now, by: Actor::View { name: "Busy".into() }, cause: None, asker: None, screen: 0, body: Body::Noticed { text: "new".into() } });
    assert_eq!(s.chat.iter().map(|c| (c.text.as_str(), c.earlier)).collect::<Vec<_>>(), [("Busy: new", 20)]);

    // Without the app, its news leads nowhere, and what was said before isn't said again.
    let hush = |d: &mut Desk| {
        d.shell.glide(60_000);
        settle(d);
    };
    hush(&mut d);
    let before = lines(&d);
    tell(&mut d, Command::ViewDelete { name: "Busy".into() });
    settle(&mut d);
    assert_eq!(lines(&d), before);
    assert!(!d.shell.read().iter().any(|r| r.role == Role::Said), "{:?}", d.shell.read());
    d.key(Key::Agent);
    settle(&mut d);
    let words: Vec<String> = d.shell.read().into_iter().map(|r| r.text).collect();
    assert!(words.contains(&"Open Calm".into()) && !words.contains(&"Open Busy".into()), "{words:?}");
}

/// A finished text has no word alone on its last line, and lines of a title are about as long as
/// each other. It takes no more lines than it has to, and nothing of it is lost.
#[test]
fn lines_break_well() {
    let mut fonts = Fonts::new();
    let mut rng = Rng::new(7);
    let words = ["a", "of", "them", "remind", "conversation", "9:00.", "möglich", "\n", "unbelievablylongwords"];
    let mut better = 0;
    for n in 0..600 {
        let text = (0..rng.below(24)).map(|_| *rng.pick(&words)).collect::<Vec<_>>().join(" ");
        let (width, even) = (60 + rng.below(400) as i32, n % 2 == 0);
        let plain = fos_ui::wrap(&mut fonts, Style::BODY, &text, width);
        let well = fos_ui::wrap_well(&mut fonts, Style::BODY, &text, width, even);
        let bare = |lines: &[String]| lines.concat().replace(' ', "");
        assert_eq!((well.len(), bare(&well)), (plain.len(), bare(&plain)), "{text:?} at {width}");
        assert!(well.iter().all(|l| fonts.width(Style::BODY, l) <= width + 1), "{well:?} at {width}");
        better += (well != plain) as u32;
    }
    assert!(better > 50, "only {better}");
    let said = "Added. I'll remind you on Friday at 9:00.";
    assert_eq!(fos_ui::wrap(&mut fonts, Style::BODY, said, 250).last().unwrap(), "9:00.");
    assert_eq!(fos_ui::wrap_well(&mut fonts, Style::BODY, said, 250, false).last().unwrap(), "at 9:00.");
    assert_eq!(fos_ui::wrap_well(&mut fonts, Style::BODY, said, 250, true)[1], "on Friday at 9:00.");
}

/// What is as round as can be and has only a width is a circle, and a button is as high as the
/// field beside it, however a model wrote them.
#[test]
fn small_things_are_put_right() {
    let mut fonts = Fonts::new();
    let mut panels = |tree: fos_json::Value| -> Vec<Rect> {
        let node: Node = fos_json::from_value(tree).unwrap();
        let scene = layout(&node, 600, &mut fonts, &Theme::DARK, &Live(&State::default(), 0), &BTreeMap::new(), None);
        scene.ops.into_iter().filter_map(|op| if let Op::Panel { rect, .. } = op { Some(rect) } else { None }).collect()
    };
    let round = panels(fos_json::json!({"type": "box", "flow": "row", "children": [{"type": "box", "width": 56, "radius": 999, "pad": 14, "fill": "#ff0000", "children": [{"type": "text", "text": "AM"}]}]}));
    assert!(round.iter().any(|r| (r.w, r.h) == (56, 56)), "{round:?}");
    let row = panels(fos_json::json!({"type": "box", "flow": "row", "children": [{"type": "input", "name": "card"}, {"type": "box", "pad": [8, 16], "radius": 12, "fill": "accent", "action": {"do": "undo"}, "children": [{"type": "text", "text": "Add"}]}]}));
    assert!(row.len() == 2 && (row[0].y, row[0].h) == (row[1].y, row[1].h), "{row:?}");
}

/// Without motion, the conversation is there without growing, and one picture fades into the other.
#[test]
fn calm_things_fade() {
    let mut d = Desk::new("Any", "let state = {}; function view() { return [] }");
    d.shell.calm(true);
    let settle = |d: &mut Desk| for _ in 0..3 {
        d.draw();
        while d.shell.glide(100) {}
    };
    settle(&mut d);
    let closed = d.draw();
    d.key(Key::Agent);
    let mut on_the_way = vec![];
    for _ in 0..6 {
        on_the_way.push(d.draw());
        d.shell.glide(16);
    }
    settle(&mut d);
    let open = d.draw();
    let green = |px: &[u32], i: usize| (px[i] >> 8 & 0xff) as i32;
    // Nothing is anywhere on the way that isn't between where it was and where it will be.
    for px in &on_the_way {
        let far = (0..px.len()).filter(|&i| green(px, i) < green(&closed, i).min(green(&open, i)) - 3 || green(px, i) > green(&closed, i).max(green(&open, i)) + 3).count();
        // Only the caret and the light in the round button.
        assert!(far < 1500, "{far} pixels are elsewhere");
    }
    assert!(on_the_way[3] != closed && on_the_way[3] != open, "it only cuts");
}

/// What is said stays while someone points at it, and a moment longer.
#[test]
fn nothing_goes_while_you_point_at_it() {
    let mut d = Desk::new("Any", "let state = {}; function view() { return [] }");
    d.typed("/nonsense");
    let said = |d: &mut Desk| {
        d.draw();
        d.shell.read().into_iter().find(|r| r.role == Role::Said && r.text.contains("nonsense")).map(|r| (r.rect.x + 9, r.rect.y + 9))
    };
    said(&mut d);
    d.shell.glide(300);
    let at = said(&mut d);
    d.shell.hover(at);
    for _ in 0..600 {
        d.shell.glide(100);
    }
    assert!(said(&mut d).is_some(), "it went away under the pointer");
    d.shell.hover(None);
    d.shell.glide(1500);
    assert!(said(&mut d).is_some(), "it went away at once");
    for _ in 0..80 {
        d.shell.glide(100);
    }
    assert_eq!(said(&mut d), None);
}

/// With nothing to edit, the keys that lead to an end lead to that of the page.
#[test]
fn a_page_has_a_start_and_an_end() {
    let mut d = Desk::new("Long", "let state = {}; function view() { return [{type: 'heading', text: 'Top'}, {type: 'box', height: 3000, fill: '#0000ff'}] }");
    let at = |d: &mut Desk| {
        d.draw();
        while d.shell.glide(100) {}
        d.shell.read().iter().find(|r| r.text == "Top").unwrap().rect.y
    };
    let top = at(&mut d);
    d.key(Key::PageDown);
    assert!((300..H - 48).contains(&(top - at(&mut d))));
    d.key(Key::Edit(Edit::Move(To::End)));
    assert!(top - at(&mut d) > 2300);
    d.key(Key::Edit(Edit::Move(To::Start)));
    assert_eq!(at(&mut d), top);
    // While someone types, they are for the text.
    d.key(Key::Char('x'));
    d.key(Key::Edit(Edit::Move(To::End)));
    assert_eq!(at(&mut d), top);
}

/// In the conversation, each thing that was said is heard where it is, and the prompt where that is.
#[test]
fn a_conversation_is_heard_where_it_is() {
    let mut d = Desk::new("Any", "let state = {}; function view() { return [] }");
    ["one", "two", "three"].iter().for_each(|n| d.typed(&format!("/rm {n}")));
    d.key(Key::Agent);
    for _ in 0..3 {
        d.draw();
        while d.shell.glide(100) {}
    }
    let all = d.shell.read();
    let of = |text: &str| all.iter().find(|r| r.text.contains(text)).unwrap_or_else(|| panic!("no {text} in {all:?}")).rect;
    let places = [of("one"), of("two"), of("three"), of("Ask for anything")];
    assert!(places.windows(2).all(|w| w[0].h > 0 && w[0].y + w[0].h <= w[1].y), "{places:?}");
}

/// The focus stays on the same button when others come or go. If it's gone, Enter presses nothing
/// else, and Tab goes on from where it was.
#[test]
fn the_focus_follows_what_it_is_on() {
    let code = "let state = {rows: ['a', 'b', 'c'], done: false};
        function view() { return [...state.rows.map(r => ({type: 'row', children: [{type: 'text', text: r, width: 90}, {type: 'button', label: 'Remove', action: () => { state.rows = state.rows.filter(o => o !== r) }}]})),
            {type: 'button', label: state.done ? 'Done' : 'Do it', action: () => { state.done = !state.done }},
            {type: 'button', label: 'New', action: () => { state.rows = ['new', ...state.rows] }}] }";
    let mut d = Desk::new("Rows", code);
    let on = |d: &mut Desk| {
        d.draw();
        let all = d.shell.read();
        let at = all.iter().position(|r| r.here)?;
        Some(if all[at].text == "Remove" { all[at - 1].text.clone() } else { all[at].text.clone() })
    };
    let tab = |d: &mut Desk| {
        d.key(Key::Tab);
        on(d)
    };
    assert_eq!(on(&mut d), None);
    assert_eq!((tab(&mut d).as_deref(), tab(&mut d).as_deref()), (Some("a"), Some("b")));
    // Something comes above it. As one of several with this name it could be any of them now, so
    // nothing has the focus, and Tab goes on where it was.
    d.rt.submit(d.now, Actor::User, Command::AppPress { name: "Rows".into(), press: fos_json::from_value(fos_json::json!({"button": "New"})).unwrap() }).unwrap();
    d.pass(50);
    assert_eq!(on(&mut d), None);
    assert_eq!(tab(&mut d).as_deref(), Some("b"));
    // It goes away itself.
    d.key(Key::Enter);
    assert_eq!(d.data("Rows")["rows"], fos_json::json!(["new", "a", "c"]));
    assert_eq!(on(&mut d), None);
    d.key(Key::Enter);
    assert_eq!(d.data("Rows")["rows"], fos_json::json!(["new", "a", "c"]));
    assert_eq!(tab(&mut d).as_deref(), Some("c"));
    // It says something else.
    assert_eq!(tab(&mut d).as_deref(), Some("Do it"));
    d.key(Key::Enter);
    assert_eq!(on(&mut d).as_deref(), Some("Done"));

    // The same in one card, where all of them share the words around them.
    let mut d = Desk::new("Rows", &code.replace("return [", "return {type: 'card', children: [").replace("}] }", "}]} }"));
    d.draw();
    assert_eq!((tab(&mut d).as_deref(), tab(&mut d).as_deref()), (Some("a"), Some("b")));
    d.rt.submit(d.now, Actor::User, Command::AppPress { name: "Rows".into(), press: fos_json::from_value(fos_json::json!({"button": "New"})).unwrap() }).unwrap();
    d.pass(50);
    assert_eq!(on(&mut d), None);
    assert_eq!(tab(&mut d).as_deref(), Some("b"));

    // Another one is in its place, of the same name, whether the others stayed or not.
    for rows in ["['a', 'c', 'z']", "['a', 'e', 'c']"] {
        let mut d = Desk::new("Rows", &code.replace("['new', ...state.rows]", rows));
        d.draw();
        assert_eq!((tab(&mut d).as_deref(), tab(&mut d).as_deref()), (Some("a"), Some("b")));
        d.rt.submit(d.now, Actor::User, Command::AppPress { name: "Rows".into(), press: fos_json::from_value(fos_json::json!({"button": "New"})).unwrap() }).unwrap();
        d.pass(50);
        assert_eq!(on(&mut d), None, "{rows}");
    }

    // What says which one it is can be far from it: the name of a group, or names above all of them.
    let groups = "let state = {all: ['Tea', 'Milk'], gone: []}; const actions = {set: {about: 'set it. with: {all}', run(w) { state.all = w.all }}};
        function view() { return state.all.map(g => ({type: 'column', children: [{type: 'heading', text: g}, ...['Monday', 'Tuesday'].map(t =>
            ({type: 'row', children: [{type: 'text', text: t}, {type: 'button', label: 'Remove', action: () => { state.gone.push(g + t) }}]}))]})) }";
    let days = "let state = {all: ['Mon', 'Tue', 'Wed'], gone: []}; const actions = {set: {about: 'set it. with: {all}', run(w) { state.all = w.all }}};
        function view() { return [{type: 'row', children: state.all.map(t => ({type: 'text', text: t}))},
            {type: 'row', children: state.all.map(t => ({type: 'button', label: 'Book', action: () => { state.gone.push(t) }}))}, {type: 'text', text: 'Times are local'}] }";
    // A row can lose its button, or there is nothing but icons.
    let some = "let state = {all: ['Tea', 'Milk'], gone: []}; const actions = {set: {about: 'set it. with: {all}', run(w) { state.all = w.all }}};
        function view() { return state.all.map(t => ({type: 'row', children: [{type: 'text', text: t.replace('!', '')}, ...(t.includes('!') ? [] : [{type: 'button', label: 'Remove', action: () => { state.gone.push(t) }}])]})) }";
    let icons = "let state = {all: ['a', 'b', 'c'], gone: []}; const actions = {set: {about: 'set it. with: {all}', run(w) { state.all = w.all }}};
        function view() { return state.all.map(t => ({type: 'box', pad: 12, children: [{type: 'icon', name: 'x'}], action: () => { state.gone.push(t) }})) }";
    let beside = "let state = {all: ['sun', 'moon'], gone: []}; const actions = {set: {about: 'set it. with: {all}', run(w) { state.all = w.all }}};
        function view() { return state.all.map(t => ({type: 'row', children: [{type: 'icon', name: t}, {type: 'button', label: 'Choose', action: () => { state.gone.push(t) }}]})) }";
    // A day that is taken has an empty place.
    let week = "let state = {all: ['Mon', 'Wed'], gone: []}; const days = ['Mon', 'Tue', 'Wed'], actions = {set: {about: 'set it. with: {all}', run(w) { state.all = w.all }}};
        function view() { return {type: 'box', flow: 'grid', columns: [200, 200, 200], children: [...days.map(t => ({type: 'text', text: t})),
            ...days.map(t => state.all.includes(t) ? {type: 'button', label: 'Book', action: () => { state.gone.push(t) }} : {type: 'box', height: 40})]} }";
    // Only names move to other places, above buttons that stay.
    let names = "let state = {all: ['Tea', 'Milk', ''], gone: []}; const actions = {set: {about: 'set it. with: {all}', run(w) { state.all = w.all }}};
        function view() { return {type: 'box', flow: 'grid', columns: [200, 200, 200], children: [...state.all.map(t => t ? {type: 'text', text: t} : {type: 'box', height: 20}),
            ...state.all.map(t => ({type: 'button', label: 'Go', action: () => { state.gone.push(t) }}))]} }";
    // The same in columns that are narrower than how much wider a number can get.
    let narrow = names.replace("200, 200, 200], children: [", "40, 40, 40], gap: 0, children: [").replace("['Tea', 'Milk', '']", "['A', 'B', '']");
    // Names that only move up or down, beside a button that stays.
    let down = "let state = {all: ['Tea', ''], gone: []}; const actions = {set: {about: 'set it. with: {all}', run(w) { state.all = w.all }}};
        function view() { return {type: 'row', align: 'start', children: [{type: 'column', children: state.all.map(t => t ? {type: 'text', text: t} : {type: 'box', height: 20})},
            ...[0, 1].map(i => ({type: 'button', label: 'Go', action: () => { state.gone.push(state.all[i]) }}))]} }".to_string();
    // What it's called isn't drawn: a colour, an icon that all have, and a name that is cut.
    let called = |row: &str| "let state = {all: ['Pick red', 'Pick blue', 'Pick green'], gone: []}; const actions = {set: {about: 'set it. with: {all}', run(w) { state.all = w.all }}};
        function view() { return state.all.map(t => (ROW)) }".replace("ROW", row);
    let colours = called("{type: 'box', height: 40, fill: t.split(' ')[1], label: t, action: () => { state.gone.push(t) }, children: []}").replace("t.split(' ')[1]", "{red: '#ff0000', blue: '#0000ff', green: '#00ff00', gold: '#ffcc00'}[t.split(' ')[1]]");
    let icons_called = called("{type: 'box', pad: 12, label: t, action: () => { state.gone.push(t) }, children: [{type: 'icon', name: 'x'}]}");
    let cut = called("{type: 'row', children: [{type: 'box', height: 20, children: [{type: 'text', lines: 1, width: 90, text: 'An appointment to ' + t}]}, {type: 'button', label: 'Go', action: () => { state.gone.push(t) }}]}");
    let (other, same) = (vec!["Pick red", "Pick green", "Pick gold"], vec!["Pick red", "Pick blue", "Pick green"]);
    let inputs = called("{type: 'row', children: [{type: 'input', name: 'f' + state.all.indexOf(t), placeholder: 'How much of ' + t, value: '1'}, {type: 'button', label: 'Save', action: () => { state.gone.push(t) }}]}");
    // Rows that are too low for the second text.
    let hidden = called("{type: 'box', gap: 8, action: () => { state.gone.push(t) }, children: [{type: 'text', text: 'Meeting'}, {type: 'text', text: t}]}")
        .replace("return ", "return {type: 'box', flow: 'grid', columns: 1, rows: {count: 3, size: 28}, children: ").replace("})) }", "}))} }");
    for (code, tabs, then, pressed) in [
        (inputs.as_str(), 4, other.clone(), None),
        (&inputs, 4, same.clone(), Some("Pick blue")),
        (&hidden, 2, other.clone(), None),
        (&hidden, 2, same.clone(), Some("Pick blue")),
        (colours.as_str(), 2, other.clone(), None),
        (&colours, 2, same.clone(), Some("Pick blue")),
        (&icons_called, 2, other.clone(), None),
        (&icons_called, 2, same.clone(), Some("Pick blue")),
        (&cut, 2, other, None),
        (&cut, 2, same, Some("Pick blue")),
        (names, 1, vec!["", "Tea", "Milk"], None),
        (&narrow, 2, vec!["", "A", "B"], None),
        (&narrow, 2, vec!["A", "B", ""], Some("B")),
        (&down, 1, vec!["", "Tea"], None),
        (&down, 1, vec!["Tea", ""], Some("Tea")),
        (names, 2, vec!["Tea", "Milk", ""], Some("Milk")),
        (some, 1, vec!["Tea!", "Eggs", "Milk"], None),
        (some, 1, vec!["Tea", "Milk"], Some("Tea")),
        (icons, 2, vec!["c"], None),
        (beside, 2, vec!["sun", "star"], None),
        (beside, 1, vec!["moon", "sun"], None),
        (beside, 2, vec!["sun", "moon"], Some("moon")),
        (week, 1, vec!["Tue", "Wed"], None),
        (week, 2, vec!["Mon", "Wed"], Some("Wed")),
        (groups, 2, vec!["Tea", "Eggs", "Milk"], None),
        (groups, 2, vec!["Eggs", "Tea", "Milk"], None),
        (groups, 2, vec!["Milk"], None),
        (days, 3, vec!["Tue", "Wed", "Thu"], None),
        (days, 3, vec!["Mon", "Tue", "Wed"], Some("Wed")),
    ] {
        // The same goes with a clock on the page, and for every way to press it.
        let clock = code.replace("state.all = w.all", "state.all = w.all; state.at++").replace("let state = {", "let state = {at: 1, ").replace("function view()", "function rest()")
            + " function view() { return {type: 'box', children: [{type: 'text', text: 'Updated ' + (state.at === 1 ? 0 : 1048576) + ' times'}].concat(rest())} }";
        for (code, how) in [code, &clock].into_iter().flat_map(|c| ["key", "choose", "press", "tap"].map(|how| (c, how))) {
            let mut d = Desk::new("All", code);
            d.draw();
            (0..tabs).for_each(|_| d.key(Key::Tab));
            d.draw();
            while d.shell.glide(100) {}
            let (n, heard) = d.shell.read().into_iter().enumerate().find(|(_, r)| r.here).unwrap();
            if code.contains("label: t,") {
                assert_eq!(heard.text, "Pick blue");
            }
            let (x, y) = (heard.rect.x + 9, heard.rect.y + 9);
            match how {
                "press" => assert_eq!(d.shell.down(x, y, d.rt.state()), None),
                "tap" => d.shell.finger(Some((x, y))),
                _ => {}
            }
            d.rt.submit(d.now, Actor::User, fos_json::from_value(fos_json::json!({"do": "app.run", "name": "All", "action": "set", "with": {"all": then}})).unwrap()).unwrap();
            d.pass(50);
            d.draw();
            let does = match how {
                "key" => d.shell.key(Key::Enter, d.rt.state()),
                "choose" => d.shell.choose(n, &heard.key, d.rt.state()),
                "press" => d.shell.up(x, y, d.rt.state()),
                _ => {
                    d.shell.finger(None);
                    d.shell.click(x, y, d.rt.state())
                }
            };
            d.carry_out(does);
            assert_eq!(d.data("All")["gone"], fos_json::json!(pressed.into_iter().collect::<Vec<_>>()), "{then:?}, by {how}: {code}");
        }
    }

    // It says something else, as a switch does, but the names above moved too.
    let switch = "let state = {all: ['Tea', 'Milk', ''], on: ['Switched on', 'Off', 'Switched on', 'Off'], gone: []}; const actions = {set: {about: 'set it. with: {all}', run(w) { state.all = w.all; state.on[1] = 'Switched on' }}};
        function view() { return {type: 'box', flow: 'grid', columns: [60, 60, 60, 60], gap: 0, children: [...[...state.all, 'All'].map(t => t ? {type: 'text', text: t} : {type: 'box', height: 20}),
            ...state.on.map((s, i) => ({type: 'button', label: s, action: () => { state.gone.push(i) }}))]} }";
    for (then, pressed) in [(["", "Tea", "Milk"], vec![]), (["Tea", "Milk", ""], vec![1])] {
        let mut d = Desk::new("All", switch);
        d.draw();
        (0..2).for_each(|_| d.key(Key::Tab));
        d.draw();
        d.rt.submit(d.now, Actor::User, fos_json::from_value(fos_json::json!({"do": "app.run", "name": "All", "action": "set", "with": {"all": then}})).unwrap()).unwrap();
        d.pass(50);
        d.draw();
        d.key(Key::Enter);
        assert_eq!(d.data("All")["gone"], fos_json::json!(pressed), "{then:?}");
    }

    // One that is scrolled out of sight in a box has its name too, so it's still one of several.
    let list = "let state = {all: ['a', 'b', 'c', 'd', 'e'], gone: []}; const actions = {next: {about: 'go on', run() { state.all = ['b', 'c', 'd', 'e', 'f'] }}};
        function view() { return {type: 'box', scroll: true, height: 172, children: state.all.map(t => ({type: 'box', flow: 'row', height: 44, children: [{type: 'text', text: t}, {type: 'button', label: 'Remove', action: () => { state.gone.push(t) }}]}))} }";
    for choose in [false, true] {
        let mut d = Desk::new("List", list);
        d.draw();
        d.key(Key::Tab);
        d.draw();
        let first = |d: &Desk| d.shell.read().into_iter().enumerate().find(|(_, r)| r.text == "Remove").expect("it has its name");
        let at = first(&d).1.rect;
        d.shell.pan(at.x + 1, at.y + at.h / 2, 0, 900);
        d.draw();
        let (n, heard) = first(&d);
        assert!(heard.here && heard.rect.is_empty(), "it's still in sight: {heard:?}");
        assert_eq!(d.shell.read().iter().filter(|r| r.text == "Remove").count(), 5);
        d.rt.submit(d.now, Actor::User, fos_json::from_value(fos_json::json!({"do": "app.run", "name": "List", "action": "next"})).unwrap()).unwrap();
        d.pass(50);
        d.draw();
        if choose {
            assert_eq!(d.shell.choose(n, &heard.key, d.rt.state()), None);
        } else {
            d.key(Key::Enter);
        }
        assert_eq!(d.data("List")["gone"], fos_json::json!([]));
    }

    // A number that goes on keeps it, also to one that is on the page already.
    let counts = "let state = {n: [3, 4]}; function view() { return state.n.map((n, i) => ({type: 'row', children: [{type: 'text', text: 'Some'}, {type: 'text', text: '' + n}, {type: 'button', label: 'More', action: () => { state.n[i]++ }}]})) }";
    let mut d = Desk::new("Counts", counts);
    d.draw();
    d.key(Key::Tab);
    for _ in 0..3 {
        d.key(Key::Enter);
        d.draw();
    }
    assert_eq!(d.data("Counts")["n"], fos_json::json!([6, 4]));

    // All around it changes, but there is only one.
    let quiz = "let state = {n: 0}; let asked = ['Is it far?', 'Is it cold?', 'Is it late?'];
        function view() { return {type: 'card', children: [{type: 'text', text: asked[state.n]}, {type: 'button', label: 'Next', action: () => { state.n = (state.n + 1) % 3 }}]} }";
    let mut d = Desk::new("Quiz", quiz);
    d.draw();
    d.key(Key::Tab);
    for n in 1..3 {
        d.key(Key::Enter);
        assert_eq!(d.data("Quiz")["n"], n);
        d.draw();
    }
}

/// In the past, going back to now takes away the button that did it. And the timeline is heard
/// above what it's for, where pressing it doesn't go to a time that nobody chose.
#[test]
fn history_is_walked_with_the_keyboard() {
    let mut d = Desk::new("Any", "let state = {}; function view() { return [] }");
    ["one", "two", "three"].iter().for_each(|n| d.typed(&format!("/rm {n}")));
    d.key(Key::F(3));
    d.draw();
    let at = |d: &Desk, text: &str| d.shell.read().iter().position(|r| r.text.starts_with(text));
    let (line, search) = (at(&d, "Timeline").unwrap(), at(&d, "Search").unwrap());
    assert!(0 < line && line < search, "{:?}", d.shell.read());
    let said = d.shell.read()[line].key.clone();
    assert!(d.shell.choose(line, &said, d.rt.state()).is_none());
    d.draw();
    assert!(d.shell.read()[line].here && d.shell.moment().is_none());
    assert_eq!(d.shell.read()[line].role, Role::Timeline(100));
    d.key(Key::Left);
    d.draw();
    assert!(d.shell.moment().is_some());
    assert!(matches!(d.shell.read()[line].role, Role::Timeline(1..100)));
    let back = at(&d, "Back to now").unwrap();
    let press = d.shell.choose(back, &d.shell.read()[back].key, d.rt.state());
    d.carry_out(press);
    d.pass(50);
    d.draw();
    assert!(d.shell.moment().is_none());
    assert!(at(&d, "Search").is_some_and(|i| !d.shell.read()[i].here));

    // Whoever hears it and then uses the keyboard goes on from what was heard.
    let earlier = at(&d, "Earlier").unwrap();
    d.shell.stand(earlier, &d.shell.read()[earlier].key, d.rt.state());
    d.draw();
    assert!(d.shell.read()[earlier].here && d.shell.moment().is_none());

    // By keyboard, Tab goes on where the button was, and what a search finds is said.
    let press = |d: &mut Desk, wanted: &str| {
        for _ in 0..20 {
            d.key(Key::Tab);
            d.draw();
            if d.shell.read().iter().any(|r| r.here && r.text == wanted) {
                d.key(Key::Enter);
                d.pass(50);
                return drop(d.draw());
            }
        }
        panic!("no {wanted}");
    };
    d.focus_prompt();
    press(&mut d, "Earlier");
    assert!(d.shell.read().iter().any(|r| r.role == Role::News && r.text.starts_with("How it was on")));
    press(&mut d, "Back to now");
    assert!(!d.shell.read().iter().any(|r| r.here || r.role == Role::News));
    d.key(Key::Tab);
    d.draw();
    assert!(d.shell.read().iter().any(|r| r.here && r.text == "Search what happened"), "{:?}", d.shell.read());
    "zzz".chars().for_each(|c| d.key(Key::Char(c)));
    press(&mut d, "Search");
    assert!(d.shell.read().iter().any(|r| r.role == Role::News && r.text == "Nothing found for zzz"));
}

/// Undo sits beside what the agent said, however long that is and however narrow the screen.
#[test]
fn undo_has_room_beside_every_answer() {
    let mut shown = 0;
    for words in 4..16 {
        let mut rt = runtime();
        let mut shells = [320, 340, 360, 390, 430, 700, W].map(|w| (w, Shell::new(rt.state())));
        rt.submit(1000, Actor::User, Command::Prompt { text: "write it down".into() }).unwrap();
        for s in rt.pump(1000).unwrap() {
            let done = fos_json::json!({"say": "Wrote it down. ".repeat(words), "commands": [{"do": "file.write", "path": "a.md", "content": "x"}], "done": true});
            rt.effect_done(1000, s.id, EffectResult::Ok(done.to_string())).unwrap();
        }
        for (w, shell) in &mut shells {
            let w = *w;
            let (mut px, mut fonts) = (vec![0; (w * H) as usize], Fonts::new());
            for _ in 0..3 {
                // This is where the layer itself looks whether something sticks out.
                shell.draw(rt.state(), 1000, STATUS, &mut Canvas::new(&mut px, w, H, w as usize), &mut fonts);
                while shell.glide(40) {}
            }
            let undo = shell.read().into_iter().find(|r| r.text.starts_with("Undo")).map(|r| r.rect);
            shown += undo.is_some_and(|r| r.x > 16 && r.x + r.w < w - 16) as u32;
        }
    }
    assert_eq!(shown, 12 * 7);
}

/// Every row has the same button. If the rows move while one is held, or after it was heard, the
/// press isn't for the one that is there now. A clock that goes on beside it changes nothing.
#[test]
fn a_press_is_for_the_button_that_was_there() {
    let code = "let state = {rows: ['a', 'b', 'c', 'd', 'e', 'f'], secs: 10, gone: []};
        function view() { return [...state.rows.map(r => ({type: 'row', children: [{type: 'text', text: r + ' ' + state.secs, width: 90}, {type: 'button', label: 'Remove', action: () => { state.gone.push(r) }}]})),
            {type: 'button', label: 'New', action: () => { state.rows = ['new', ...state.rows] }},
            {type: 'button', label: 'Swap', action: () => { state.rows = [...state.rows].reverse() }},
            {type: 'button', label: 'Tick', action: () => { state.secs++ }}] }";
    // Rows that only differ in an icon.
    let icons = code.replace("'a', 'b', 'c', 'd', 'e', 'f'", "'sun', 'moon', 'star', 'plus', 'minus', 'circle'").replace("'new'", "'square'").replace("{type: 'text', text: r + ' ' + state.secs, width: 90}", "{type: 'icon', name: r}, {type: 'text', text: 'At ' + state.secs}");
    assert!(icons.contains("name: r"));
    // Cards that only differ in a number, and whose button is on a line of its own.
    let cards = code.replace("'a', 'b', 'c', 'd', 'e', 'f'", "'1', '2', '3', '4', '5', '6'").replace("'new'", "'0'").replace("{type: 'row', children", "{type: 'card', children").replace("', width: 90}", "'}");
    assert_ne!(cards, code);
    let columns = cards.replace("{type: 'card', children", "{type: 'column', children");
    for (code, (between, gone)) in [code, &cards, &columns, &icons].into_iter().flat_map(|c| [("Tick", 1), ("New", 0), ("Swap", 0)].map(|b| (c, b))) {
        let find = |d: &mut Desk| {
            d.draw();
            while d.shell.glide(100) {}
            d.draw();
            d.shell.read().into_iter().enumerate().filter(|(_, r)| r.text == "Remove").nth(1).unwrap()
        };
        let change = |d: &mut Desk| {
            let press = fos_json::from_value(fos_json::json!({"button": between})).unwrap();
            d.rt.submit(d.now, Actor::User, Command::AppPress { name: "Rows".into(), press }).unwrap();
            d.pass(50);
            d.draw();
        };
        let mut d = Desk::new("Rows", code);
        let (_, heard) = find(&mut d);
        let (x, y) = (heard.rect.x + 9, heard.rect.y + 9);
        assert_eq!(d.shell.down(x, y, d.rt.state()), None);
        change(&mut d);
        let up = d.shell.up(x, y, d.rt.state());
        d.carry_out(up);
        assert_eq!(d.data("Rows")["gone"].as_array().unwrap().len(), gone, "{between}, with a mouse");

        let mut d = Desk::new("Rows", code);
        let (n, heard) = find(&mut d);
        change(&mut d);
        let chosen = d.shell.choose(n, &heard.key, d.rt.state());
        // A clock doesn't count, unless its lines differ in nothing else.
        assert_eq!(chosen.is_some(), between == "Tick" && code.contains("'a'"), "{between}, by someone who hears it");

        let mut d = Desk::new("Rows", code);
        find(&mut d);
        d.shell.finger(Some((x, y)));
        change(&mut d);
        d.shell.finger(None);
        let tap = d.shell.click(x, y, d.rt.state());
        d.carry_out(tap);
        assert_eq!(d.data("Rows")["gone"].as_array().unwrap().len(), gone, "{between}, with a finger");

        let (n, heard) = find(&mut d);
        let chosen = d.shell.choose(n, &heard.key, d.rt.state());
        assert!(chosen.is_some());

        // With the keyboard, it's the one that had the focus, or none.
        let mut d = Desk::new("Rows", code);
        d.draw();
        (0..2).for_each(|_| d.key(Key::Tab));
        assert_eq!(d.shell.read().iter().find(|r| r.here).map(|r| r.text.as_str()), Some("Remove"));
        change(&mut d);
        d.key(Key::Enter);
        let gone = d.data("Rows")["gone"].clone();
        let was = if code.contains("'a'") { "b" } else if code.contains("'sun'") { "moon" } else { "2" };
        assert!(gone == fos_json::json!([]) || gone == fos_json::json!([was]), "{between}, with the keyboard: {gone}");
        assert!(between != "Tick" || gone != fos_json::json!([]), "a clock took the focus away");
    }

    // A picture and the text it was are not the same, and neither is another picture.
    let art = "let state = {on: 'two', n: 0}; function view() { return [state.on === 'text' ? {type: 'text', text: 'Soon', height: 200} : {type: 'canvas', width: 200, height: 200, shapes: [], action: state.on === 'one' ? () => { state.n++ } : {do: 'file.write', path: 'two', content: 'x'}}, {type: 'button', label: 'text', action: () => { state.on = 'text' }}, {type: 'button', label: 'one', action: () => { state.on = 'one' }}, {type: 'button', label: 'Score ' + state.n, action: () => { state.n++ }}] }";
    for (first, then, count) in [("text", "one", 0), ("two", "one", 0), ("one", "one", 1)] {
        let mut d = Desk::new("Art", &art.replace("on: 'two'", &format!("on: '{first}'")));
        d.draw();
        while d.shell.glide(100) {}
        let top = d.shell.read().into_iter().find(|r| r.text == "text").unwrap().rect;
        let (x, y) = (top.x + 9, top.y - 60);
        d.shell.finger(Some((x, y)));
        d.rt.submit(d.now, Actor::User, Command::AppPress { name: "Art".into(), press: fos_json::from_value(fos_json::json!({"button": then})).unwrap() }).unwrap();
        d.pass(50);
        d.draw();
        d.shell.finger(None);
        let tap = d.shell.click(x, y, d.rt.state());
        d.carry_out(tap);
        assert_eq!(d.data("Art")["n"], count, "{first}, then {then}");
    }

    // Two beside each other share all that is on their line.
    let mut d = Desk::new("Ask", "let state = {said: []}; function view() { return {type: 'row', children: [{type: 'button', label: 'Yes', action: () => { state.said.push('yes') }}, {type: 'button', label: 'No', action: () => { state.said.push('no') }}]} }");
    d.draw();
    let at = |d: &Desk, text: &str| d.shell.read().into_iter().find(|r| r.text == text).map(|r| (r.rect.x + 9, r.rect.y + 9)).unwrap();
    for (from, to, said) in [("Yes", "No", 0), ("No", "Yes", 0), ("No", "No", 1)] {
        let (from, to) = (at(&d, from), at(&d, to));
        assert_eq!(d.shell.down(from.0, from.1, d.rt.state()), None);
        d.shell.drag(to.0, to.1);
        let up = d.shell.up(to.0, to.1, d.rt.state());
        d.carry_out(up);
        assert_eq!(d.data("Ask")["said"].as_array().unwrap().len(), said);
    }
}

/// Tiles from a server that is broken or hostile. Reading and drawing them never
/// crashes, takes long or leaves the map.
fn hostile_tiles(seeds: std::ops::Range<u64>) {
    let good = include_bytes!("../../../assets/map/world.pbf");
    let state = State::default();
    let area = Rect::new(20, 30, 260, 200);
    let mut fonts = Fonts::new();
    let mut taken = 0;
    for seed in seeds {
        let mut rng = Rng::new(seed);
        let center = [rng.below(180) as f64 - 90.0, rng.below(360) as f64 - 180.0];
        let map = fos_json::json!({"type": "map", "height": 200, "center": center, "zoom": rng.below(2000) as f64 / 100.0});
        let node: Node = fos_json::from_value(map).unwrap();
        for _ in 0..3 {
            let scene = layout(&node, area.w, &mut fonts, &Theme::DARK, &Live(&state, 0), &BTreeMap::new(), None);
            let mut px = vec![0xdead_beefu32; 300 * 260];
            scene.draw(&mut Canvas::new(&mut px, 300, 260, 300), &mut fonts, area, 0);
            for (i, p) in px.iter().enumerate() {
                assert!(area.contains(i as i32 % 300, i as i32 / 300) || *p == 0xdead_beef, "seed {seed}: drew outside of the map");
            }
            while let Some(id) = fonts.maps().wanted() {
                let from = rng.below(good.len() as u64 - 900) as usize;
                let mut tile = match rng.below(4) {
                    // A lot of what a tile is made of, and little of it in order.
                    0 => (0..rng.below(3000)).map(|_| *rng.pick(&[0x1a, 0x0a, 0x12, 0x22, 0x08, 0x78, 0x18, 0x01, 0x09, 0x0f, 0xff, 0x7f, 0x80, 0x00])).collect(),
                    1 => good[from..from + 900].to_vec(),
                    _ => good.to_vec(),
                };
                for _ in 0..rng.below(40) {
                    if !tile.is_empty() {
                        let i = rng.below(tile.len() as u64) as usize;
                        tile[i] = rng.next() as u8;
                    }
                }
                let cut = rng.below(tile.len() as u64 * 4 + 1) as usize;
                tile.truncate(cut);
                fonts.maps().put(id, (rng.below(9) > 0).then_some(&tile));
                taken += fonts.maps().is_news() as u32;
            }
            fonts.maps().pass(rng.below(3000));
        }
    }
    assert!(taken > 100, "only {taken} made a difference");
}
#[test] fn hostile_tiles_a() { hostile_tiles(0..250) }
#[test] fn hostile_tiles_b() { hostile_tiles(250..500) }

/// A map can fill the height of something very high. Drawing it still ends, wherever one scrolls to.
#[test]
fn a_map_as_high_as_a_tower() {
    let tower = vec![fos_json::json!({"type": "box", "height": 4000}); 40];
    let node: Node = fos_json::from_value(fos_json::json!({"type": "box", "flow": "row", "children": [
        {"type": "map", "height": "fill", "center": [48, 8], "zoom": 6}, {"type": "box", "width": 40, "children": tower}]})).unwrap();
    node.validate(&mut |_| Ok(())).unwrap();
    let (mut fonts, state) = (Fonts::new(), State::default());
    let scene = layout(&node, 600, &mut fonts, &Theme::DARK, &Live(&state, 0), &BTreeMap::new(), None);
    let map = scene.hits.iter().find(|h| matches!(h.target, Target::Map { .. })).unwrap().rect;
    assert!((1000..=4000).contains(&map.h), "{map:?}");
    for scale in [1, 2] {
        let mut px = vec![0u32; 600 * 400 * scale * scale];
        for scroll in [0, 200, 1900, 3700, 150_000] {
            let mut c = Canvas::sharp(&mut px, 600, 400, 600 * scale, scale as i32);
            scene.draw(&mut c, &mut fonts, Rect::new(0, 0, 600, 400), scroll);
        }
    }
}

const ATLAS: &str = "
let state = {}; let center = [48.86, 2.35], zoom = 5;
function event(e) { if (e.type === 'map') state.heard = e }
function view() { return [{type: 'map', center, zoom, action: (lat, lon) => { state.at = [lat, lon] },
    markers: [{at: [48.86, 2.35], label: 'Paris', action: () => { state.on = 'Paris' }}, {at: [45.76, 4.84], label: 'Lyon'}]},
    {type: 'button', label: 'Go', action: () => { center = [35.7, 139.7]; zoom = 11 }}] }";

impl Desk {
    /// Like `pass`, and what is on the screen moves too.
    fn live(&mut self, ms: u64) {
        for _ in 0..ms / 20 {
            self.shell.glide(20);
            self.draw();
            self.pass(10);
        }
    }
    fn moved(&self, name: &str) -> Option<((f64, f64), f64)> {
        self.rt.state().views[name].maps.get("map").map(|(to, _)| (to.center, to.zoom))
    }
    fn map(&mut self) -> Rect {
        self.live(400);
        self.shell.maps()[0]
    }
}

/// Where a hand leaves a map is where it is from then on: for the agent, for the app, on
/// other screens and after a power cut.
#[test]
fn a_map_stays_where_a_hand_left_it() {
    let mut d = Desk::new("Trip", ATLAS);
    let r = d.map();
    assert_eq!(d.moved("Trip"), None);
    let (x, y) = (r.x + r.w / 4, r.y + r.h / 4);
    let before = d.draw();
    let events = d.rt.state().events;
    d.shell.down(x, y, d.rt.state());
    for i in 0..=20 {
        d.shell.drag(x + 10 * i, y);
        d.live(20);
    }
    assert!(d.draw() != before, "it moves with the hand");
    // As long as someone holds it, nothing is written down.
    d.live(1000);
    assert_eq!(d.rt.state().events, events);
    let up = d.shell.up(x + 200, y, d.rt.state());
    assert_eq!(up, None, "pulling isn't pressing");
    d.live(1000);
    let ((lat, lon), zoom) = d.moved("Trip").expect("the system knows");
    // 200 pixels to the west, where all around the world is 256 times 2 to the 5th.
    assert!((lat - 48.86).abs() < 0.01 && (lon - (2.35 - 200.0 * 360.0 / 8192.0)).abs() < 0.05 && zoom == 5.0, "{lat} {lon} {zoom}");
    assert_eq!(d.rt.state().events, events + 2, "once, and the app hears it");
    assert_eq!(d.data("Trip")["heard"]["center"], fos_json::json!([lat, lon]));
    let there = d.draw();
    d.live(1000);
    assert!(d.draw() == there, "it stays");
    let mut d = d.restart();
    d.live(100);
    let now = d.draw();
    // What is around the map says how the machine is, and that may differ.
    assert!((0..W * H).filter(|i| r.contains(i % W, i / W)).all(|i| now[i as usize] == there[i as usize]), "also after a power cut");
    // What the app says about it goes first, once that changes.
    let go = Command::AppPress { name: "Trip".into(), press: Press { button: Some("Go".into()), ..Default::default() } };
    assert!(matches!(d.rt.submit(d.now, Actor::User, go).unwrap(), Outcome::Done(_)));
    d.live(100);
    assert!(d.draw() != there);
    let to = Command::MapMove { name: "Trip".into(), map: "map".into(), center: (35.7, 139.7), zoom: Some(11.0) };
    let events = d.rt.state().events;
    d.rt.submit(d.now, Actor::User, to).unwrap();
    assert_eq!(d.rt.state().events, events, "it's there already");
}

/// Fingers, a wheel, keys, buttons and two clicks.
#[test]
fn a_map_is_moved_by_everything() {
    let near = |d: &mut Desk, zoom: f64| {
        d.live(1500);
        let z = d.moved("Trip").expect("it moved").1;
        assert!((z - zoom).abs() < 0.03, "{z} instead of {zoom}");
    };
    let mut d = Desk::new("Trip", ATLAS);
    let r = d.map();
    let (x, y) = (r.x + r.w / 4, r.y + r.h / 4);
    d.shell.zoom(x, y, 100);
    near(&mut d, 6.0);
    // The page has nothing to scroll, so a wheel zooms.
    d.shell.pan(x, y, 0, -240);
    near(&mut d, 7.0);
    // A finger goes both ways at once.
    let was = d.moved("Trip").unwrap().0;
    d.shell.finger(Some((x, y)));
    d.shell.pan(x, y, 40, 40);
    d.shell.pan(x, y, 40, 40);
    d.shell.finger(None);
    d.live(1500);
    let now = d.moved("Trip").unwrap().0;
    assert!(now.0 < was.0 - 0.3 && now.1 > was.1 + 0.3, "{was:?} {now:?}");
    let press = |d: &mut Desk, name: &str| {
        d.live(20);
        let on = d.shell.read().into_iter().find(|w| w.text == name).unwrap_or_else(|| panic!("no {name}")).rect;
        let intent = d.shell.click(on.x + on.w / 2, on.y + on.h / 2, d.rt.state());
        d.carry_out(intent);
    };
    press(&mut d, "Closer");
    near(&mut d, 8.0);
    press(&mut d, "Farther away");
    press(&mut d, "Farther away");
    near(&mut d, 6.0);
    // The map has the focus after a key goes to it.
    let was = d.moved("Trip").unwrap().0;
    while !d.shell.read().iter().any(|w| w.here && w.text.starts_with("Map")) {
        d.key(Key::Tab);
        d.draw();
    }
    d.key(Key::Right);
    d.key(Key::Char('+'));
    near(&mut d, 7.0);
    assert!(d.moved("Trip").unwrap().0.1 > was.1 + 0.5);
    // With nothing to press on it, two clicks come closer.
    let tree = fos_json::from_value(fos_json::json!({"type": "map", "center": [10, 10], "zoom": 4})).unwrap();
    d.rt.submit(d.now, Actor::User, Command::ViewSave { name: "Trip".into(), tree: Some(tree), code: None, file: None }).unwrap();
    d.map();
    for _ in 0..2 {
        d.shell.down(x, y, d.rt.state());
        d.shell.up(x, y, d.rt.state());
    }
    near(&mut d, 5.0);
}

/// An app hears which place was pressed, whether by a hand or by the agent.
#[test]
fn pressing_a_map_gives_the_place() {
    let mut d = Desk::new("Trip", ATLAS);
    let r = d.map();
    let intent = d.shell.click(r.x + r.w / 4, r.y + r.h / 2, d.rt.state());
    d.carry_out(intent);
    let at = d.data("Trip")["at"].clone();
    let west = r.w as f64 / 4.0 * 360.0 / 8192.0;
    assert!((at[0].as_f64().unwrap() - 48.86).abs() < 0.05 && (at[1].as_f64().unwrap() - (2.35 - west)).abs() < 0.1, "{at}");
    let intent = d.shell.click(r.x + r.w / 2, r.y + r.h / 2, d.rt.state());
    d.carry_out(intent);
    assert_eq!(d.data("Trip")["on"], "Paris");
    let by = |d: &mut Desk, press: fos_json::Value| {
        let mut c = fos_json::json!({"do": "app.press", "name": "Trip"});
        c.as_object_mut().unwrap().extend(press.as_object().unwrap().clone());
        d.rt.submit(d.now, Actor::User, fos_json::from_value(c).unwrap()).unwrap()
    };
    assert!(matches!(by(&mut d, fos_json::json!({"place": [1.25, -7.5]})), Outcome::Done(_)));
    assert_eq!(d.data("Trip")["at"], fos_json::json!([1.25, -7.5]));
    d.rt.submit(d.now, Actor::User, Command::AppSet { name: "Trip".into(), values: fos_json::json!({"state.on": null}).as_object().unwrap().clone() }).unwrap();
    assert!(matches!(by(&mut d, fos_json::json!({"button": "Paris"})), Outcome::Done(_)));
    assert_eq!(d.data("Trip")["on"], "Paris");
}

#[test]
fn a_map_can_be_moved_by_command() {
    let mut d = Desk::new("Trip", ATLAS);
    let mut go = |c: fos_json::Value| match fos_json::from_value::<Command>(c) {
        Ok(c) => match d.rt.submit(1000, Actor::User, c).unwrap() {
            Outcome::Done(_) => String::new(),
            Outcome::Rejected(why) => why,
        },
        Err(e) => e.to_string(),
    };
    assert_eq!(go(fos_json::json!({"do": "map.move", "name": "Trip", "center": [40.7, -74]})), "");
    for (c, why) in [
        (fos_json::json!({"do": "map.move", "name": "Trip", "center": [100, 0]}), "from -90 to 90"),
        (fos_json::json!({"do": "map.move", "name": "Trip", "center": [1, 0], "zoom": 21}), "from 0 to 20"),
        (fos_json::json!({"do": "map.move", "name": "Trip", "center": [1, 0], "map": "other"}), "no map called other, only: map"),
        (fos_json::json!({"do": "map.move", "name": "Nothing", "center": [1, 0]}), "no view called Nothing"),
    ] {
        let said = go(c);
        assert!(said.contains(why), "{said}");
    }
    // It keeps how close it was.
    assert_eq!(d.moved("Trip"), Some(((40.7, -74.0), 5.0)));
    // Moving it is nothing that someone did to the app, so undo and code don't mind it.
    let same = Command::ViewSave { name: "Trip".into(), tree: None, code: Some(format!("{ATLAS} // again")), file: None };
    d.rt.submit(1000, Actor::User, same).unwrap();
    assert_eq!(d.moved("Trip"), Some(((40.7, -74.0), 5.0)));
}

/// Whoever asks what is on a map that was moved is told by an agent that knows how far everything is from there.
#[test]
fn an_agent_knows_how_far_the_markers_are() {
    let mut rt = runtime();
    let mut run = |what: fos_json::Value| {
        let out = rt.submit(2000, Actor::User, fos_json::from_value(what).unwrap()).unwrap();
        assert!(matches!(out, Outcome::Done(_)), "{out:?}");
        model_request(rt.state(), &[], 0, None, fos_json::Value::Null)["open_view_maps"].clone()
    };
    let save = |tree: fos_json::Value| fos_json::json!({"do": "view.save", "name": "Montreal", "tree": tree});
    let pins = fos_json::json!([{"at": [45.5032, -73.5711]}, {"at": [45.5075, -73.554], "label": "Old Port"}]);
    run(save(fos_json::json!({"type": "map", "markers": pins})));
    let seen = run(fos_json::json!({"do": "view.open", "name": "Montreal"}))["map"].clone();
    assert_eq!(seen["markers_from_center"], fos_json::json!(["Old Port: 708 m", "45.5032, -73.5711: 708 m"]));
    let seen = run(fos_json::json!({"do": "map.move", "name": "Montreal", "center": [45.462357, -73.470736], "zoom": 13}))["map"].clone();
    assert_eq!(seen["markers_from_center"], fos_json::json!(["Old Port: 8.2 km", "45.5032, -73.5711: 9.0 km"]));

    // However many there are, and whatever they are called, this stays short.
    for pin in [fos_json::json!({"at": [1e-300, 1e-300]}), fos_json::json!({"at": [89.9, -1e-300], "label": "\u{1}".repeat(40)}), fos_json::json!({"at": [1, 1], "label": "x".repeat(200)})] {
        let maps: Vec<_> = (0..4).map(|n| fos_json::json!({"type": "map", "name": format!("m{n}"), "center": [0, 0], "markers": vec![pin.clone(); 70]})).collect();
        let seen = run(save(fos_json::json!({"type": "column", "children": maps}))).to_string();
        assert!(seen.len() < 4 * 20 * 6 * 60 && seen.matches(" km").count() + seen.matches(" m\"").count() == 4 * 20, "{} bytes", seen.len());
        assert_eq!(seen.matches("50 more, none of them closer: view.read shows them").count(), 4, "it says what it left out");
    }
    // And all of it can be read, in a view and in an app.
    let name = "x".repeat(200);
    let map = fos_json::json!({"type": "map", "center": [0, 0], "markers": (0..70).map(|n| fos_json::json!({"at": [0, n], "label": format!("{name}{n}")})).collect::<Vec<_>>()});
    for what in [save(map.clone()), fos_json::json!({"do": "view.save", "name": "Montreal", "code": format!("function view() {{ return {map}; }}")})] {
        let read = fos_json::json!({"do": "view.read", "name": "Montreal", "length": 100_000});
        let [_, Outcome::Done(all)] = [what, read].map(|c| rt.submit(2000, Actor::User, fos_json::from_value(c).unwrap()).unwrap()) else { panic!("it can be read") };
        assert!(all.contains(&format!("{name}69: 7672 km")) && !all.contains("markers_left_out"), "{all}");
    }
}

/// What is at the side of a page stays while the rest scrolls, and the other way around. A press,
/// the wheel and a finger go to the one that they're on.
#[test]
fn the_side_of_a_page_stays() {
    let code = "let state = {got: []}; const row = (n, fill) => ({type: 'box', height: 40, fill, label: n, action: () => { state.got.push(n) }});
        function view() { return {type: 'box', gap: 0, children: [{type: 'box', side: true, gap: 0, children: Array.from({length: 60}, (_, i) => row('side ' + i, i ? '#0000ff' : '#ffff00'))},
            ...Array.from({length: 60}, (_, i) => row('page ' + i, i ? '#00ff00' : '#ff0000')), {type: 'box', foot: true, height: 60, fill: '#ff00ff', children: []}]} }";
    let mut d = Desk::new("List", code);
    let still = |d: &mut Desk| {
        d.draw();
        let mut n = 0; while d.shell.glide(100) { d.draw(); n += 1; assert!(n < 300, "it never stands still") }
        let px = d.draw();
        let at = |color: u32| (0..W * H).filter(|i| px[*i as usize] == color).map(|i| (i % W, i / W)).fold(None, |a: Option<(i32, i32, i32, i32)>, (x, y)| Some(a.map_or((x, x, y, y), |a| (a.0.min(x), a.1.max(x), a.2.min(y), a.3.max(y)))));
        [0xffff00, 0x0000ff, 0xff0000, 0x00ff00, 0xff00ff].map(at)
    };
    let start = still(&mut d);
    let [Some(first), Some(side), Some(top), Some(page), Some(foot)] = start else { panic!("{start:?}") };
    assert!(side.1 < 320 && page.0 > side.1 && foot.0 > side.1 && first.0 < 40, "{start:?}");
    assert!(side.3 > foot.3, "the side goes on beside the foot");
    // Only the page moves.
    d.shell.pan(W / 2, H / 2, 0, 300);
    let now = still(&mut d);
    assert!(now[0] == start[0] && now[1] == start[1] && now[2].is_none() && now[4] == start[4], "{start:?} {now:?}");
    let press = |d: &mut Desk, x: i32, y: i32| {
        let press = d.shell.click(x, y, d.rt.state());
        d.carry_out(press);
        d.data("List")["got"].as_array().unwrap().last().unwrap().as_str().unwrap().to_string()
    };
    assert_eq!(press(&mut d, first.0 + 60, first.2 + 10), "side 0");
    assert_ne!(press(&mut d, top.0 + 60, top.2 + 10), "page 0");
    // Also beside the foot, where the page has something else.
    assert!(press(&mut d, first.0 + 60, foot.2 + 10).starts_with("side "));
    // Only the side moves.
    d.shell.pan(first.0 + 60, H / 2, 0, 400);
    let then = still(&mut d);
    assert!(then[0].is_none() && then[3] == now[3], "{then:?}");
    assert_eq!(press(&mut d, first.0 + 60, first.2 + 10), "side 10");
    d.shell.pan(first.0 + 60, H / 2, 0, -400);
    d.shell.pan(W / 2, H / 2, 0, -300);
    assert_eq!(still(&mut d), start);
    // Going through it with keys brings what is far down into sight.
    for _ in 0..40 {
        d.key(Key::Tab);
    }
    let there = still(&mut d);
    assert!(there[0].is_none() && there[2] == start[2], "{there:?}");
}

/// What turns moves by itself, and takes little work. For someone who wants it calm, it stands still.
#[test]
fn what_turns() {
    let code = "function view() { return {type: 'box', children: [{type: 'box', side: true, children: [{type: 'icon', name: 'refresh-cw', size: 20, spin: true}]}, {type: 'icon', name: 'refresh-cw', size: 20, spin: true}, {type: 'box', height: 3000}, {type: 'icon', name: 'refresh-cw', size: 20, spin: true}]} }";
    let mut d = Desk::new("Works", code);
    d.draw();
    for _ in 0..100 {
        d.shell.glide(100);
        d.draw();
    }
    let mut frames = vec![d.draw()];
    let mut again = 0;
    for _ in 0..120 {
        if d.shell.glide(10) {
            again += 1;
            let mut c = Canvas::new(&mut d.px, W, H, W as usize);
            d.shell.draw_moved(d.rt.state(), &mut c, &mut d.fonts);
        }
        // Drawn in parts, it's the same as drawn whole.
        let part = d.px.clone();
        d.shell.forget();
        assert!(d.draw() == part);
        frames.push(part);
    }
    // The caret blinks too.
    assert!((24..=26).contains(&again), "one turn takes {again} pictures");
    let moved = (0..(W * H) as usize).filter(|i| frames.iter().any(|f| f[*i] != frames[0][*i])).count();
    assert!((100..2 * 22 * 22).contains(&moved), "{moved} pixels");
    // Also while the conversation opens, behind which the page is out of focus.
    d.key(Key::Agent);
    for _ in 0..12 {
        d.draw();
        d.shell.glide(50);
        d.shell.draw_moved(d.rt.state(), &mut Canvas::new(&mut d.px, W, H, W as usize), &mut d.fonts);
        let part = d.px.clone();
        d.shell.forget();
        assert!(d.draw() == part);
    }
    d.key(Key::Esc);
    d.shell.calm(true);
    for _ in 0..100 {
        d.shell.glide(100);
        d.draw();
    }
    assert!((0..200).filter(|_| d.shell.glide(10)).count() <= 4, "but for the caret");
}

/// The foot of a page is drawn after the rest of it, and maps show in both.
#[test]
fn maps_show_in_all_parts_of_a_page() {
    let mut d = Desk::new("Trip", "function view() { return {type: 'box', children: [{type: 'map', name: 'a', center: [30, -40], zoom: 3, height: 200},
        {type: 'box', foot: true, children: [{type: 'map', name: 'b', center: [30, -40], zoom: 3, height: 150}]}]} }");
    d.map();
    let (maps, px) = (d.shell.maps(), d.draw());
    let sea = |r: &Rect| px[((r.y + r.h / 2) * W + r.x + r.w / 2) as usize];
    let [a, b] = &maps[..] else { panic!("{maps:?}") };
    assert_eq!([sea(a), sea(b)], [0xabd4ea; 2], "the colour of water, and not of land");
}

/// Leaving right after moving one doesn't lose that, and the past shows it where it was then.
#[test]
fn a_map_is_where_it_was() {
    let mut d = Desk::new("Trip", ATLAS);
    let r = d.map();
    let at = |d: &mut Desk, lon: f64| {
        let to = Command::MapMove { name: "Trip".into(), map: "map".into(), center: (10.0, lon), zoom: Some(5.0) };
        d.rt.submit(d.now, Actor::User, to).unwrap();
        d.live(100);
    };
    at(&mut d, 20.0);
    let (x, y) = (r.x + r.w / 4, r.y + r.h / 4);
    d.shell.down(x, y, d.rt.state());
    (0..=20).for_each(|i| d.shell.drag(x + 10 * i, y));
    d.shell.up(x + 200, y, d.rt.state());
    d.draw();
    d.key(Key::F(3));
    d.live(100);
    let ((_, lon), _) = d.moved("Trip").unwrap();
    assert!((lon - (20.0 - 200.0 * 360.0 / 8192.0)).abs() < 0.05, "{lon}");

    // The view was saved with its map in one place, and hands had it in two others.
    while d.shell.glide(100) {}
    let mut seen = vec![];
    for _ in 0..40 {
        d.key(Key::Left);
        d.draw();
        seen.extend(d.fonts.maps().shown().first().map(|v| v.spot().lon as i32));
    }
    seen.dedup();
    assert_eq!(seen, [11, 20, 2], "from its newest place back to its first");
}

/// What a model may get wrong about a map is refused with words that help.
#[test]
fn slips_in_a_map_are_explained() {
    let check = |v: fos_json::Value| match fos_json::from_value::<Node>(v) {
        Ok(n) => n.validate(&mut |_| Ok(())).err().map_or(String::new(), |e| e.0),
        Err(e) => e.to_string(),
    };
    for (extra, why) in [
        (fos_json::json!({"center": [139.7, 35.7]}), "The latitude comes first"),
        (fos_json::json!({"zoom": 25}), "goes from 0"),
        (fos_json::json!({"markers": [{"at": [1, 2], "action": {"do": "undo"}}]}), "needs a `label`"),
        (fos_json::json!({"markers": [{"at": [1, 2], "icon": "nothing"}]}), "there is no icon"),
        (fos_json::json!({"markers": vec![fos_json::json!({"at": [1, 2]}); 301]}), "at most 300 markers"),
        (fos_json::json!({"shapes": [{"path": [[1, 2]]}]}), "at least two places"),
        (fos_json::json!({"tiles": "x"}), "tiles"),
    ] {
        let mut m = fos_json::json!({"type": "map"});
        m.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let said = check(m);
        assert!(said.contains(why), "{said} instead of {why}");
    }
    assert_eq!(check(fos_json::json!({"type": "map"})), "");
    // Two that nobody can tell apart.
    let two = |names: [&str; 2]| check(fos_json::json!({"type": "column", "children": names.map(|n| fos_json::json!({"type": "map", "name": n}))}));
    assert_ne!(two(["", ""]), "");
    assert_eq!(two(["a", "b"]), "");
}

/// A conversation is read from its end, and stays there while more comes. Whoever reads further
/// up, or just opened something there, isn't taken away from it.
#[test]
fn a_page_can_follow_its_end() {
    let code = "let state = {on: '', n: 30, open: false}; const row = (n, fill) => ({type: 'box', height: 40, fill, label: 'Row ' + n, action: () => { state.open = !state.open }});
        function view() { return {type: 'box', follow: state.on, children: [...Array.from({length: state.n}, (_, i) => row(i, i === 32 ? '#00ff00' : i ? 'card' : '#ff0000')), state.open && {type: 'box', height: 200, fill: 'card'}, row('last', '#0000ff')]} }";
    let mut d = Desk::new("Talk", code);
    // Whether its start and its end are in sight, and where the end is.
    let seen = |d: &mut Desk| {
        d.draw();
        while d.shell.glide(100) {}
        let px = d.draw();
        let at = |color: u32| (0..H).find(|y| px[(y * W + W / 2) as usize] == color);
        (at(0xff0000).is_some(), at(0x0000ff))
    };
    let set = |d: &mut Desk, values: fos_json::Value| {
        let values = fos_json::from_value(values).unwrap();
        d.rt.submit(d.now, Actor::User, Command::AppSet { name: "Talk".into(), values }).unwrap();
    };
    assert_eq!(seen(&mut d), (true, None));
    d.shell.wheel(-1, -1, 0, 100);
    assert_eq!(seen(&mut d), (false, None));
    set(&mut d, fos_json::json!({"state.on": "one"}));
    let (_, end) = seen(&mut d);
    assert!(end.is_some());
    set(&mut d, fos_json::json!({"state.n": 40}));
    assert_eq!(seen(&mut d), (false, end), "it stays at the end");
    // What is pressed further up opens there.
    let y = end.unwrap() - 100;
    let press = d.shell.click(W / 2, y, d.rt.state());
    d.carry_out(press);
    assert_eq!(d.data("Talk")["open"], true);
    assert_eq!(seen(&mut d), (false, Some(end.unwrap() + 200)).min((false, None)), "it's below what was opened");
    // Further up, nothing moves.
    d.shell.wheel(-1, -1, 0, -300);
    let green = |d: &mut Desk| {
        seen(d);
        let px = d.draw();
        (0..H).find(|y| px[(y * W + W / 2) as usize] == 0x00ff00)
    };
    let before = green(&mut d);
    assert!(before.is_some());
    set(&mut d, fos_json::json!({"state.n": 60}));
    assert_eq!(green(&mut d), before);
    // Another one begins at its end, and the list is as it was left.
    set(&mut d, fos_json::json!({"state.on": "two", "state.open": false}));
    assert_eq!(seen(&mut d).1, end);
    set(&mut d, fos_json::json!({"state.on": "", "state.n": 30}));
    let (first, _) = seen(&mut d);
    assert!(!first);
    d.shell.wheel(-1, -1, 0, -100);
    assert!(seen(&mut d).0, "100 pixels down, as before");
}

/// What someone writes in stays in sight at the bottom of a conversation, also of a short one, and
/// what is behind it can't be seen or pressed.
#[test]
fn the_foot_of_a_page_stays() {
    let code = "let state = {n: 40, high: 60, got: []}; const row = (n, fill) => ({type: 'box', height: 40, fill, label: 'Row ' + n, action: () => { state.got.push(n) }});
        function view() { return {type: 'box', follow: 'one', children: [...Array.from({length: state.n}, (_, i) => row(i, i ? '#00ff00' : '#ff0000')),
            {type: 'box', foot: true, height: state.high, pad: 10, fill: '#0000ff', children: [{type: 'input', name: 'text', lines: 1, send: true}, {type: 'button', label: 'Send', primary: true, action: f => { state.got.push(f.text); state.n += 1 }}]}]} }";
    let mut d = Desk::new("Talk", code);
    let find = |d: &mut Desk, color: u32| {
        d.draw();
        let mut n = 0; while d.shell.glide(100) { d.draw(); n += 1; assert!(n < 300, "it never stands still") }
        let px = d.draw();
        // At the left, where nothing is on it.
        let there = |y: &i32| (0..W).filter(|x| px[(y * W + x) as usize] == color).count() > 15;
        ((0..H).find(there), (0..H).rev().find(there))
    };
    let set = |d: &mut Desk, values: fos_json::Value| {
        let values = fos_json::from_value(values).unwrap();
        d.rt.submit(d.now, Actor::User, Command::AppSet { name: "Talk".into(), values }).unwrap();
    };
    set(&mut d, fos_json::json!({"state.high": 120}));
    let foot = find(&mut d, 0x0000ff);
    let (top, bottom) = (foot.0.unwrap(), foot.1.unwrap());
    assert_eq!(bottom - top, 119);
    assert!(bottom > H - 120, "it stands above the pill: {bottom}");
    assert!(find(&mut d, 0x00ff00).1.unwrap() < top);
    // However far the page is scrolled.
    for by in [-300, -7, -99999] {
        d.shell.wheel(-1, -1, 0, by);
        assert_eq!(find(&mut d, 0x0000ff), foot, "{by}");
        assert!(find(&mut d, 0x00ff00).1.unwrap() < top, "nothing shows behind it or below it");
    }
    assert!(find(&mut d, 0xff0000).0.is_some(), "the start can be reached");
    // A press goes to what is seen there.
    let press = d.shell.click(W / 4, top - 45, d.rt.state());
    d.carry_out(press);
    let near = d.data("Talk")["got"][0].as_i64().unwrap();
    assert!((5..39).contains(&near), "{near}");
    let texts = d.shell.texts();
    assert!(texts.iter().any(|r| r.y >= top && r.y + r.h <= bottom + 1), "{texts:?} is in {top}..{bottom}");
    // Who writes from further up sees what they sent.
    let input = *texts.iter().find(|r| r.y >= top && r.y < bottom).unwrap();
    let press = d.shell.click(input.x + 5, input.y + 15, d.rt.state());
    d.carry_out(press);
    "hi".chars().for_each(|c| d.key(Key::Char(c)));
    d.key(Key::Enter);
    assert_eq!(d.data("Talk")["got"][1], "hi");
    find(&mut d, 0x0000ff);
    assert!(d.shell.ends().1);
    // A keyboard on the screen moves it up.
    d.shell.cover(200);
    let (up, low) = find(&mut d, 0x0000ff);
    assert!((150..=200).contains(&(top - up.unwrap())) && low.unwrap() - up.unwrap() == 119, "{up:?} {low:?}");
    d.shell.cover(0);
    // What the agent says comes above it. Nothing moves away from under a hand that is about to press it.
    let end = find(&mut d, 0x00ff00).1.unwrap();
    d.shell.notify("Something to know".into());
    assert_eq!(find(&mut d, 0x0000ff), foot);
    let said = d.shell.read().into_iter().find(|r| r.text.contains("Something to know")).unwrap().rect;
    assert!(said.y + said.h <= top && said.y + said.h > top - 40, "{said:?} stands on {top}");
    let before = find(&mut d, 0x00ff00).1.unwrap();
    assert!(before < said.y, "two texts would be read through each other: {before}, {said:?}, {top}");
    let sent = d.data("Talk")["got"].as_array().unwrap().len();
    let send = d.shell.read().into_iter().find(|r| r.text == "Send").unwrap().rect;
    let press = d.shell.click(send.x + 5, send.y + 5, d.rt.state());
    d.carry_out(press);
    assert_eq!(d.data("Talk")["got"].as_array().unwrap().len(), sent + 1);
    // Once it's read, it's gone.
    for _ in 0..80 {
        d.shell.glide(100);
    }
    assert_eq!(find(&mut d, 0x00ff00).1.unwrap(), end);
    // The end of the page can come out from under words that stay.
    d.rt.submit(d.now, Actor::User, Command::Tour { on: true }).unwrap();
    d.focus_prompt();
    d.key(Key::Char('x'));
    assert_eq!(find(&mut d, 0x0000ff), foot);
    d.shell.wheel(-1, -1, 0, 99999);
    let below = find(&mut d, 0x00ff00).1.unwrap();
    let last = d.shell.read().into_iter().rfind(|r| r.text.starts_with("Row ")).unwrap().rect;
    assert!(below < end - 40 && last.y + last.h <= below + 25, "{last:?} is seen down to {below}");
    d.key(Key::Backspace);
    d.rt.submit(d.now, Actor::User, Command::Tour { on: false }).unwrap();
    find(&mut d, 0x0000ff);
    // It's as low when there is little above it, and in between nothing can be pressed.
    set(&mut d, fos_json::json!({"state.n": 2, "state.got": []}));
    assert_eq!(find(&mut d, 0x0000ff), foot);
    let press = d.shell.click(W / 2, top - 40, d.rt.state());
    d.carry_out(press);
    assert_eq!(d.data("Talk")["got"], fos_json::json!([]));
    // One that would hide the page is a part of it.
    set(&mut d, fos_json::json!({"state.n": 40, "state.high": H - 150}));
    assert!(find(&mut d, 0x0000ff).0.is_some());
    d.shell.wheel(-1, -1, 0, -99999);
    assert_eq!(find(&mut d, 0x0000ff), (None, None));
}

/// Whoever reads further up in a conversation is one press away from its end, with a mouse and with keys.
#[test]
fn the_end_of_a_conversation_is_one_press_away() {
    let code = "let state = {n: 40, got: 0}; function view() { return {type: 'box', follow: 'one', children: [...Array.from({length: state.n}, (_, i) => ({type: 'box', height: 40, label: 'Row ' + i, action: () => { state.got += 1 }})),
        {type: 'box', foot: true, height: 60, children: [{type: 'input', name: 'text'}]}]} }";
    let mut d = Desk::new("Talk", code);
    let still = |d: &mut Desk| { d.draw(); while d.shell.glide(100) { d.draw(); } };
    let way = |d: &Desk| d.shell.read().into_iter().find(|r| r.text == "To the end").map(|r| r.rect);
    still(&mut d);
    assert_eq!(way(&d), None, "it's there already");
    d.shell.wheel(-1, -1, 0, -100);
    still(&mut d);
    assert_eq!(way(&d), None, "only a glance away");
    d.shell.wheel(-1, -1, 0, -500);
    still(&mut d);
    let r = way(&d).unwrap();
    let before = d.draw();
    assert!((r.y..r.y + r.h).any(|y| before[(y * W + W / 2) as usize] != before[(y * W + W / 2 - 40) as usize]), "it can be seen");
    // It's in front of what is on the page there.
    let press = d.shell.click(r.x + 10, r.y + 10, d.rt.state());
    d.carry_out(press);
    still(&mut d);
    assert!(d.shell.ends().1 && way(&d).is_none());
    assert_eq!(d.data("Talk")["got"], 0);
    d.shell.wheel(-1, -1, 0, -900);
    still(&mut d);
    let n = d.shell.read().iter().position(|r| r.text == "To the end").unwrap();
    let key = d.shell.read()[n].key.clone();
    let press = d.shell.choose(n, &key, d.rt.state());
    d.carry_out(press);
    still(&mut d);
    assert!(d.shell.ends().1);
}

/// An app can say what a button is, and then a press on it counts, whatever else changes meanwhile.
/// It never counts for another one.
#[test]
fn a_press_counts_for_what_an_app_named() {
    for named in [true, false] {
        let code = "let state = {n: 3, on: 'a', got: []}; function view() { return {type: 'box', follow: 'one', children: [...Array.from({length: state.n}, (_, i) => ({type: 'text', text: 'Line ' + i, height: 30})),
            {type: 'box', foot: true, height: 60, children: [{type: 'button', label: 'Stop', KEY action: () => { state.got = [...state.got, state.on] }}]}]} }".replace("KEY", if named { "key: `stop ${state.on}`," } else { "" });
        let mut d = Desk::new("Talk", &code);
        // What is lit is brighter there.
        d.rt.submit(d.now, Actor::User, Command::ThemeSet { name: "dark".into() }).unwrap();
        d.draw();
        let set = |d: &mut Desk, what: fos_json::Value| {
            let press = Command::AppSet { name: "Talk".into(), values: fos_json::from_value(what).unwrap() };
            d.rt.submit(d.now, Actor::User, press).unwrap();
            d.pass(20);
            d.draw();
            while d.shell.glide(100) { d.draw(); }
        };
        let stop = d.shell.read().into_iter().find(|r| r.text == "Stop").unwrap().rect;
        let (x, y) = (stop.x + 9, stop.y + 9);
        let bright = |px: &[u32]| (px[((stop.y + 4) * W + stop.x + stop.w / 2) as usize] >> 8) & 0xff;
        let rests = bright(&d.draw());
        for (what, counts) in [(fos_json::json!({"state.n": 60}), named), (fos_json::json!({"state.on": "b"}), !named)] {
            let before = d.data("Talk")["got"].as_array().unwrap().len();
            assert_eq!(d.shell.down(x, y, d.rt.state()), None);
            set(&mut d, what.clone());
            if counts && named {
                assert!(bright(&d.draw()) > rests, "it stays lit where it is now");
            }
            let up = d.shell.up(x, y, d.rt.state());
            d.carry_out(up);
            d.pass(20);
            assert_eq!(d.data("Talk")["got"].as_array().unwrap().len() > before, counts, "named: {named}, {what}");
        }
    }
}

/// The clock of a screen elsewhere is never quite that of the computer, so what a button says about
/// the time can be another thing there. What its app named is still pressed, and only that.
#[test]
fn a_press_counts_when_the_clocks_differ() {
    for key in ["open ${i}", "open", ""] {
        let code = "let state = {on: [0, 1], got: []}; function view() { return state.on.map(i => ({type: 'button', label: `Row ${state.same ? '' : i}, ${state.same ? 0 : Math.floor(now() / 1000)} s ago`, KEY action: () => { state.got = [...state.got, i] }})) }"
            .replace("KEY", &if key.is_empty() { String::new() } else { format!("key: `{key}`,") });
        let mut d = Desk::new("Rows", &code);
        let press = |d: &mut Desk, set: fos_json::Value| {
            d.draw();
            let r = d.shell.read().into_iter().find(|r| r.text.starts_with("Row 1") || r.text.starts_with("Row ,")).unwrap().rect;
            let press = d.shell.click(r.x + 9, r.y + 9, d.rt.state());
            // It's on its way while the app goes on.
            d.rt.submit(d.now, Actor::User, Command::AppSet { name: "Rows".into(), values: fos_json::from_value(set).unwrap() }).unwrap();
            d.carry_out(press);
            d.data("Rows")["got"].clone()
        };
        // This is drawn as it was at one second.
        d.now = 60_000;
        let named = key == "open ${i}";
        assert_eq!(press(&mut d, fos_json::json!({"state.on": [0, 1]})), if named { fos_json::json!([1]) } else { fos_json::json!([]) }, "{key}");
        if named {
            assert_eq!(press(&mut d, fos_json::json!({"state.on": [5, 1]})), fos_json::json!([1, 1]), "beside another one");
            // Now all say the same, the time too, and another one is where it was.
            d.rt.submit(d.now, Actor::User, Command::AppSet { name: "Rows".into(), values: fos_json::from_value(fos_json::json!({"state.same": true, "state.on": [1, 2]})).unwrap() }).unwrap();
            assert_eq!(press(&mut d, fos_json::json!({"state.on": [3, 2]})), fos_json::json!([1, 1]), "it's gone, so nothing is pressed");
        }
    }
}

/// A look at something else doesn't lose the place in a conversation, and a page opens at the words that someone searched for.
#[test]
fn a_page_opens_where_someone_reads() {
    let code = "let state = {page: 'one', find: -1}; function view() { return state.page === 'other' ? [{type: 'text', text: 'What changed'}] : {type: 'box', follow: state.page, children: [
        ...Array.from({length: 60}, (_, i) => ({type: 'box', height: 40, label: 'Row ' + i, action: () => {}, children: i === state.find ? [{type: 'markdown', text: 'Row ' + i + ' is a **Light**house', mark: 'LIGHT'}] : []})), {type: 'box', foot: true, height: 60, children: [{type: 'input', name: 'text'}]}]} }";
    let mut d = Desk::new("Talk", code);
    let set = |d: &mut Desk, what: fos_json::Value| {
        d.rt.submit(d.now, Actor::User, Command::AppSet { name: "Talk".into(), values: fos_json::from_value(what).unwrap() }).unwrap();
        d.pass(20);
        d.draw();
        while d.shell.glide(100) { d.draw(); }
    };
    let first = |d: &Desk| d.shell.read().into_iter().filter(|r| r.text.starts_with("Row ")).min_by_key(|r| (r.rect.y - 80).abs()).map(|r| r.text);
    d.draw();
    d.shell.wheel(-1, -1, 0, -700);
    while d.shell.glide(100) { d.draw(); }
    let there = first(&d);
    set(&mut d, fos_json::json!({"state.page": "other"}));
    set(&mut d, fos_json::json!({"state.page": "one"}));
    assert_eq!(first(&d), there);
    // Another one begins at its end, and so does this one if that's where someone was.
    set(&mut d, fos_json::json!({"state.page": "two"}));
    assert!(d.shell.ends().1);
    set(&mut d, fos_json::json!({"state.page": "other"}));
    set(&mut d, fos_json::json!({"state.page": "two"}));
    assert!(d.shell.ends().1);
    set(&mut d, fos_json::json!({"state.find": 20}));
    let row = d.shell.read().into_iter().find(|r| r.text.starts_with("Row 20")).unwrap().rect;
    assert!((150..300).contains(&row.y), "{row:?}");
    // From there on, it's a page like any other.
    d.shell.wheel(-1, -1, 0, 300);
    while d.shell.glide(100) { d.draw(); }
    assert!(d.shell.read().into_iter().find(|r| r.text.starts_with("Row 20")).is_none_or(|r| r.rect.y < 0 || r.rect.is_empty()));
}

/// What an app puts into an input is written on from its end, wherever the caret was.
#[test]
fn a_new_text_is_written_on_at_its_end() {
    let code = "let state = {text: ''}; function view() { return [{type: 'input', name: 'text', value: state.text, focus: true}, {type: 'button', label: 'Fill', action: () => { state.text = 'something longer' }}] }";
    let mut d = Desk::new("Post", code);
    d.draw();
    let input = d.shell.read().into_iter().find(|r| r.role == Role::Input).unwrap().rect;
    d.shell.click(input.x + 20, input.y + 20, d.rt.state());
    d.draw();
    "abcd".chars().for_each(|c| d.key(Key::Char(c)));
    d.draw();
    d.rt.submit(d.now, Actor::User, Command::AppSet { name: "Post".into(), values: fos_json::from_value(fos_json::json!({"state.text": "from an agent"})).unwrap() }).unwrap();
    d.pass(20);
    d.draw();
    // Half-typed text is its writer's.
    assert!(d.shell.read().iter().any(|r| r.value == "abcd"));
    let fill = d.shell.read().into_iter().find(|r| r.text == "Fill").unwrap().rect;
    let pressed = d.shell.click(fill.x + 5, fill.y + 5, d.rt.state());
    d.carry_out(pressed);
    d.pass(20);
    d.draw();
    d.key(Key::Char('!'));
    d.draw();
    assert!(d.shell.read().iter().any(|r| r.value == "something longer!"), "{:?}", d.shell.read().iter().map(|r| &r.value).collect::<Vec<_>>());
}

/// Who presses "New" can type at once. Who is typing somewhere else isn't interrupted.
#[test]
fn an_input_can_ask_for_the_focus() {
    let code = "let state = {on: false, text: ''}; function view() { return [{type: 'button', label: 'New', action: f => { state.on = !state.on; state.text = f.text }}, ...(state.on ? [{type: 'input', name: 'text', value: 'so ', focus: true}] : [])] }";
    let mut d = Desk::new("Post", code);
    d.draw();
    let set = |d: &mut Desk, on: bool| {
        d.rt.submit(d.now, Actor::User, Command::AppSet { name: "Post".into(), values: fos_json::from_value(fos_json::json!({"state.on": on})).unwrap() }).unwrap();
        d.draw();
    };
    // By itself, an app gets nothing.
    set(&mut d, true);
    d.key(Key::Char('a'));
    set(&mut d, false);
    let press = |d: &mut Desk| {
        let r = d.shell.read().into_iter().find(|r| r.text == "New").unwrap().rect;
        let press = d.shell.click(r.x + 5, r.y + 5, d.rt.state());
        d.carry_out(press);
    };
    press(&mut d);
    d.draw();
    "far".chars().for_each(|c| d.key(Key::Char(c)));
    press(&mut d);
    assert_eq!(d.data("Post")["text"], "so far");
    // It took a while to come, and by then they went on with something else.
    d.draw();
    d.key(Key::Char('b'));
    set(&mut d, true);
    d.key(Key::Char('c'));
    press(&mut d);
    assert_eq!(d.data("Post")["text"], "so ");
}

/// In a message, Enter sends and Shift+Enter starts a line, and it has room for much.
#[test]
fn a_message_can_have_lines() {
    let code = "let state = {got: []}; const act = f => { state.got.push(f.text) }; function view() { return [{type: 'input', name: 'text', lines: 3, send: true}, {type: 'button', label: 'Send', primary: true, action: act}] }";
    let mut d = Desk::new("Post", code);
    d.draw();
    d.key(Key::Tab);
    let line = Key::Edit(fos_shell::Edit::Insert('\n'));
    "one".chars().for_each(|c| d.key(Key::Char(c)));
    d.key(line);
    (0..5000).for_each(|_| d.key(Key::Char('x')));
    d.key(Key::Enter);
    assert_eq!(d.data("Post")["got"], fos_json::json!([format!("one\n{}", "x".repeat(5000))]));
    // In the prompt, a line that was pasted sends nothing.
    d.focus_prompt();
    for k in [Key::Char('/'), Key::Char('a'), line, Key::Char('b')] {
        assert!(d.shell.key(k, d.rt.state()).is_none());
    }
}

fn picture(more: fos_json::Value) -> Result<Node, String> {
    let mut p = json!({"type": "picture", "src": "https://a.test/x.png"});
    p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let n: Node = fos_json::from_value(p).map_err(|e| e.to_string())?;
    n.validate(&mut |_| Ok(())).map_err(|e| e.0)?;
    Ok(n)
}
/// Red on the left, and nothing on the right.
fn half(w: usize, h: usize) -> Vec<u8> {
    let row: Vec<u8> = std::iter::once(0).chain((0..w).flat_map(|x| [0xff, 0, 0, if x < w / 2 { 255 } else { 0 }])).collect();
    fos_sim::photo::png(w as i32, h as i32, (8, 6, false), &row.repeat(h))
}

/// It has its place before it comes, says what it is until then, and is as large as it is or as fits.
#[test]
fn a_picture_on_a_page() {
    for bad in [json!({"src": "http://a.test/x"}), json!({"src": ""}), json!({"src": "https://"}), json!({"src": "file:///x"}), json!({"src": "https://a.test/a b"}), json!({"src": "https://a.test/é"}), json!({"src": format!("https://a.test/{}", "x".repeat(2000))}), json!({"action": {"do": "view.close"}})] {
        assert!(picture(bad.clone()).is_err(), "{bad}");
    }
    let state = State::default();
    let mut fonts = Fonts::new();
    let see = |node: &Node, fonts: &mut Fonts, scale: i32| {
        let scene = layout(node, 400, fonts, &Theme::DARK, &Live(&state, 0), &BTreeMap::new(), None);
        let mut px = vec![0u32; (400 * 300 * scale * scale) as usize];
        scene.draw(&mut Canvas::sharp(&mut px, 400, 300, (400 * scale) as usize, scale), fonts, Rect::new(0, 0, 400, 300), 0);
        (scene, px)
    };
    let cat = picture(json!({"label": "A cat", "height": 100, "action": {"do": "view.close"}})).unwrap();
    let (scene, waits) = see(&cat, &mut fonts, 1);
    let place = scene.pictures()[0].1;
    assert_eq!(place.h, 100);
    assert!(scene.says.iter().any(|s| s.text == "A cat") && scene.hits.len() == 1);
    assert!(waits.iter().any(|p| *p != 0), "something stands in its place");
    assert_eq!(fonts.pictures().wanted().as_deref(), Some("https://a.test/x.png"));
    assert_eq!(fonts.pictures().wanted(), None);

    fonts.pictures().put("https://a.test/x.png", None);
    assert!(fonts.pictures().is_news());
    let (scene, missing) = see(&cat, &mut fonts, 1);
    assert_eq!(scene.pictures()[0].1, place, "nothing jumps");
    assert!(missing != waits, "it says that it isn't there");
    fonts.pictures().pass(100_000);
    see(&cat, &mut fonts, 1);
    assert!(fonts.pictures().wanted().is_some(), "it tries again");
    fonts.pictures().put("https://a.test/x.png", Some(&half(60, 40)));

    for scale in [1, 2] {
        let (scene, px) = see(&cat, &mut fonts, scale);
        let r = scene.pictures()[0].1;
        assert_eq!((r.w, r.h), (60, 40), "never larger than it is");
        assert_eq!(scene.height, 40, "nor is its place");
        let at = |x: i32, y: i32| px[(((r.y + y) * 400 * scale + r.x + x) * scale) as usize];
        assert_eq!((at(20, 20), at(45, 20), at(0, 0)), (0xff0000, 0, 0), "the half that isn't there shows what is behind, and its corners are round");
    }
    // A narrow place makes it smaller, in its shape, and a sharp screen asks for a sharper one only if there is one.
    let (scene, _) = see(&fos_json::from_value(json!({"type": "column", "children": [{"type": "picture", "src": "https://a.test/x.png", "width": 30}]})).unwrap(), &mut fonts, 2);
    let r = scene.pictures()[0].1;
    assert_eq!((r.w, r.h), (30, 20));
    assert_eq!(fonts.pictures().wanted(), None);
    let far = json!({"type": "column", "children": [{"type": "box", "height": 700}, {"type": "picture", "src": "https://a.test/far.png"}]});
    see(&fos_json::from_value(far).unwrap(), &mut fonts, 1);
    assert_eq!(fonts.pictures().wanted(), None, "nobody gets what is far away");
}

/// A file from elsewhere can have anything in it. It stays in its place on the page.
#[test]
fn hostile_pictures() {
    let files: [&[u8]; 8] = [
        include_bytes!("../../picture/tests/files/rgb8.png"), include_bytes!("../../picture/tests/files/rgb-clear.png"), include_bytes!("../../picture/tests/files/list4-woven.png"), include_bytes!("../../picture/tests/files/graya16.png"),
        include_bytes!("../../picture/tests/files/photo.jpg"), include_bytes!("../../picture/tests/files/photo-steps.jpg"), include_bytes!("../../picture/tests/files/held6.jpg"), include_bytes!("../../picture/tests/files/woven.gif"),
    ];
    let (state, mut fonts, mut rng, mut came) = (State::default(), Fonts::new(), Rng::new(5), 0);
    let area = Rect::new(20, 30, 260, 200);
    for round in 0..1500 {
        let src = format!("https://a.test/{round}");
        let size = |rng: &mut Rng| rng.pick(&[json!(null), json!(1), json!(90), json!(3000), json!("fill"), json!("50%")]).clone();
        let mut p = json!({"type": "picture", "src": src, "label": "x"});
        for side in ["width", "height"] {
            let v = size(&mut rng);
            if !v.is_null() {
                p[side] = v;
            }
        }
        let node: Node = fos_json::from_value(json!({"type": "column", "children": [p, {"type": "text", "text": "after"}]})).unwrap();
        for _ in 0..3 {
            let scale = 1 + rng.below(2) as i32;
            let scene = layout(&node, area.w, &mut fonts, &Theme::DARK, &Live(&state, 0), &BTreeMap::new(), None);
            assert!(scene.pictures().iter().all(|(_, r)| r.x >= 0 && r.w >= 1 && r.x + r.w <= area.w));
            let mut px = vec![0xdead_beefu32; (300 * 260 * scale * scale) as usize];
            scene.draw(&mut Canvas::sharp(&mut px, 300, 260, (300 * scale) as usize, scale), &mut fonts, area, rng.below(200) as i32);
            for (i, p) in px.iter().enumerate() {
                assert!(area.contains(i as i32 % (300 * scale) / scale, i as i32 / (300 * scale) / scale) || *p == 0xdead_beef, "round {round}: drew outside");
            }
            while let Some(from) = fonts.pictures().wanted() {
                let mut file = rng.pick(&files).to_vec();
                for _ in 0..rng.below(5) {
                    let at = rng.below(file.len() as u64) as usize;
                    file[at] = rng.next() as u8;
                }
                if rng.below(4) == 0 {
                    file.truncate(rng.below(file.len() as u64) as usize);
                }
                fonts.pictures().put(&from, (rng.below(9) > 0).then_some(&file));
                came += i32::from(fonts.pictures().size(&from).is_some());
            }
            fonts.pictures().pass(rng.below(3000));
        }
    }
    assert!(came > 500, "only {came} were read");
}

/// Whoever reads further up stays where they are when a picture above them turns out to be lower than its place.
#[test]
fn a_page_holds_still_when_a_picture_comes() {
    let words: Vec<_> = (0..60).map(|n| json!({"type": "text", "text": format!("Line {n}")})).collect();
    let code = format!("function view() {{ return [{{type: 'picture', src: 'https://a.test/x.png', label: 'x'}}, ...{}] }}", fos_json::Value::from(words));
    let mut d = Desk::new("Album", &code);
    d.draw();
    d.shell.wheel(400, 400, 0, 300);
    while d.shell.glide(20) {}
    d.draw();
    let line = |d: &Desk| d.shell.read().into_iter().find(|r| r.text == "Line 20").unwrap().rect.y;
    let before = line(&d);
    let from = d.fonts.pictures().wanted().unwrap();
    d.fonts.pictures().put(&from, Some(&half(60, 40)));
    d.draw();
    while d.shell.glide(20) {}
    d.draw();
    assert_eq!(line(&d), before);
}

/// A newer version of the system is on Home and in one line, and a press or `/update` asks for it.
#[test]
fn an_update_of_the_system() {
    let mut d = Desk::new("Calm", "function view() { return [] }");
    let tell = |d: &mut Desk, c: Command| assert!(matches!(d.rt.submit(d.now, Actor::User, c).unwrap(), Outcome::Done(_)));
    tell(&mut d, Command::Tour { on: false });
    let Outcome::Rejected(why) = d.rt.submit(d.now, Actor::User, Command::Update).unwrap() else { panic!() };
    assert!(why.contains("can't update itself"), "{why}");
    let release = |name: &str, news: &[&str]| Release { name: name.into(), news: news.iter().map(|n| n.to_string()).collect(), more: 0 };
    let said = |d: &Desk| d.rt.state().chat.iter().filter(|c| c.app.as_deref() == Some(THE_SYSTEM)).map(|c| c.text.clone()).collect::<Vec<_>>();
    let hear = |d: &mut Desk, v: &Versions| {
        d.now += 10;
        d.rt.versions(d.now, Some(v.clone())).unwrap();
    };
    let settle = |d: &mut Desk| (0..4).for_each(|_| {
        d.draw();
        (0..40).for_each(|_| { d.shell.glide(16); });
    });
    let find = |d: &Desk, words: &str| d.shell.read().into_iter().find(|r| r.text.contains(words)).map(|r| r.rect);

    let mut v = Versions { now: release("one", &["Old news"]), ..Default::default() };
    hear(&mut d, &v);
    assert!(said(&d).is_empty(), "nothing is new");
    v.ready = Some(release("two", &["Maps show ferries", "B", "C", "D", "E", "F", "G", "H"]));
    hear(&mut d, &v);
    hear(&mut d, &v);
    assert_eq!(said(&d), ["An update is ready. Home says what's new."]);

    // One that turned out to be bad is gone everywhere.
    let good = v.ready.take();
    hear(&mut d, &v);
    assert!(said(&d).is_empty());
    v.ready = good;
    hear(&mut d, &v);

    // The line leads Home, where the button is.
    settle(&mut d);
    let at = find(&d, "An update is ready. Home").expect("it's said");
    let go = d.shell.click(at.x + 9, at.y + 9, d.rt.state());
    d.carry_out(go);
    let left = d.shell.left(d.rt.state());
    assert!(matches!(left, Some(Intent::User(Command::ViewClose { .. }))), "{left:?}");
    let Some(Intent::User(left)) = left else { unreachable!() };
    tell(&mut d, left);
    settle(&mut d);
    assert!(find(&d, "• Maps show ferries").is_some() && find(&d, "And 2 more.").is_some());
    let at = find(&d, "Update").filter(|r| r.w > 0).expect("a button");
    assert!(at.h > 0);
    d.shell.key(Key::Agent, d.rt.state());
    "/update".chars().for_each(|k| drop(d.shell.key(Key::Char(k), d.rt.state())));
    let go = d.shell.key(Key::Enter, d.rt.state());
    assert_eq!(go, Some(Intent::User(Command::Update)));
    d.carry_out(go);
    assert!(d.rt.state().updating);
    // Asked for once, and with the version that it's from.
    tell(&mut d, Command::Update);
    let asks: Vec<_> = d.rt.state().effects.values().map(|e| e.kind.clone()).collect();
    assert_eq!(asks, [EffectKind::Update { from: "one".into() }]);

    // It never got to say that it was asked. After the restart the new version is there, and it's not asked again.
    let mut d = d.restart();
    assert!(d.rt.state().updating);
    v = Versions { now: release("two", &["Maps show ferries", "B", "C", "D", "E"]), ..Default::default() };
    hear(&mut d, &v);
    assert_eq!(said(&d), ["The system was updated. New: Maps show ferries; B; C; and 2 more."]);
    assert!(!d.rt.state().updating && d.rt.state().effects.is_empty());

    // Nothing is newer, and then something goes wrong.
    let ask = |d: &mut Desk| {
        assert!(matches!(d.rt.submit(d.now, Actor::User, Command::Update).unwrap(), Outcome::Done(_)));
        d.rt.network(d.now, Some("here".into())).unwrap();
        for s in d.rt.pump(d.now).unwrap() {
            d.rt.effect_done(d.now, s.id, EffectResult::Ok("Asked.".into())).unwrap();
        }
        assert!(d.rt.state().updating && d.rt.state().effects.is_empty());
    };
    ask(&mut d);
    v.last = Some(Attempt { at: 1, failed: None });
    hear(&mut d, &v);
    assert_eq!(said(&d), ["This is the newest version."]);
    ask(&mut d);
    v.last = Some(Attempt { at: 2, failed: Some("It doesn't start".into()) });
    hear(&mut d, &v);
    assert_eq!(said(&d), ["The update didn't work, so everything stayed as it was. It doesn't start."]);
    assert!(!d.rt.state().updating);

    // History says each of these, and nothing twice.
    let diary: Vec<_> = d.rt.state().diary.iter().map(|t| t.what.clone()).filter(|w| w.contains("pdate") && !w.contains("itself")).collect();
    assert_eq!(diary, ["An update was ready", "An update was ready", "Updated to version two", "Looked for an update. There was none", "Couldn't update: It doesn't start"]);

    // The answer came while it was off, before it knew that it had asked. So it doesn't ask again.
    assert!(matches!(d.rt.submit(d.now, Actor::User, Command::Update).unwrap(), Outcome::Done(_)));
    d.rt.pump(d.now).unwrap();
    let mut d = d.restart();
    d.rt.network(d.now, Some("here".into())).unwrap();
    assert!(d.rt.pump(d.now).unwrap().is_empty(), "it first has to hear which version this is");
    v.last = Some(Attempt { at: 3, failed: None });
    hear(&mut d, &v);
    assert!(!d.rt.state().updating && d.rt.state().effects.is_empty());

    // Searching finds what happened, without the state before it.
    for words in ["update failed", "newest"] {
        let Outcome::Done(found) = d.rt.submit(d.now, Actor::User, fos_json::from_value(fos_json::json!({"do": "history.find", "text": words})).unwrap()).unwrap() else { panic!() };
        assert!(found.contains(words), "{words}: {found}");
    }

    // One that is withdrawn takes only its own line along.
    v.ready = Some(release("three", &["Ice"]));
    hear(&mut d, &v);
    v.last = Some(Attempt { at: 4, failed: Some("GitHub can't be reached".into()) });
    hear(&mut d, &v);
    v.ready = None;
    hear(&mut d, &v);
    assert_eq!(said(&d), ["The update didn't work, so everything stayed as it was. GitHub can't be reached."]);

    // Nobody updates it any more.
    ask(&mut d);
    d.rt.versions(d.now, None).unwrap();
    assert!(!d.rt.state().updating && d.rt.state().versions.is_none());
}
