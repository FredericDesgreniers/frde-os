//! The system's own screens, in the states that people see them in, to judge how they look.
use crate::{disk::SimDisk, photo::{photo, snap, Photo}};
use fos_harness::*;
use fos_shell::{Key, Shell};
use fos_ui::Fonts;
use serde_json::{json, Value};
use std::thread;

/// A machine with nothing on it but a theme, and the time there.
pub fn machine(theme: &str) -> (Runtime<SimDisk>, u64) {
    let now = 1_798_365_600_000;
    let disk = Runtime::format(SimDisk::new(4096, 1), 1).unwrap();
    let mut rt = Runtime::open(disk, now, crate::EXTENSIONS).ok().unwrap().0;
    rt.network(now, Some("10.0.0.7".into())).unwrap();
    rt.submit(now, Actor::User, Command::Tour { on: false }).unwrap();
    rt.submit(now, Actor::User, Command::ThemeSet { name: theme.into() }).unwrap();
    (rt, now)
}

/// Every component, as a model writes the short forms and as it combines the primitives.
fn kit() -> Value {
    let tones = ["normal", "muted", "accent", "good", "warn", "bad"];
    let sizes = [40, 28, 20, 15, 13, 11].map(|s| json!({"type": "text", "text": "Harbour lights", "size": s}));
    let said = tones.map(|t| json!({"type": "text", "text": format!("This is {t}"), "tone": t}));
    let badges = tones.map(|t| json!({"type": "badge", "text": t, "tone": t}));
    let fills = ["surface", "raised", "control", "accent", "blue/20", "good"].map(|c| json!({"type": "text", "text": c, "width": "fill", "pad": 12, "radius": 12, "fill": c}));
    let quiet = |t: &str| json!({"type": "text", "text": t, "size": 13, "color": "muted"});
    json!({"type": "column", "children": [
        {"type": "heading", "text": "Components"},
        {"type": "row", "children": [
            {"type": "stat", "label": "Steps", "value": "8,412", "detail": "1,588 to go"},
            {"type": "stat", "label": "Sleep", "value": "7 h 20", "detail": "Better than usual", "tone": "good"},
            {"type": "stat", "label": "Spent today", "value": "€46.20", "detail": "Over your limit", "tone": "bad"}]},
        {"type": "row", "children": [
            {"type": "card", "title": "Text", "children": sizes},
            {"type": "card", "title": "Tones", "children": said},
            {"type": "card", "title": "Badges", "children": [{"type": "box", "flow": "wrap", "gap": 8, "children": badges}, quiet("A badge says one thing about what is beside it.")]}]},
        {"type": "row", "children": [
            {"type": "card", "title": "Buttons", "children": [
                {"type": "row", "children": [
                    {"type": "button", "label": "Save", "primary": true, "action": {"do": "view.close"}},
                    {"type": "button", "label": "Share", "action": {"do": "view.close"}},
                    {"type": "button", "label": "Cancel", "action": {"do": "view.close"}}]},
                {"type": "input", "name": "name", "label": "Name", "placeholder": "Sam", "value": ""},
                {"type": "input", "name": "note", "label": "Note", "placeholder": "Anything", "value": "Bring the keys and the big umbrella, and call before noon", "lines": 3}]},
            {"type": "card", "title": "Progress", "children": [
                {"type": "progress", "label": "Reading", "value": 64},
                {"type": "progress", "label": "Garden house", "value": 20},
                {"type": "progress", "label": "Not started", "value": 0},
                {"type": "timers"}]}]},
        {"type": "row", "children": [
            {"type": "chart", "label": "Hours outside", "points": [{"label": "Mon", "value": 5}, {"label": "Tue", "value": 2}, {"label": "Wed", "value": 8}, {"label": "Thu", "value": 0}, {"label": "Friday", "value": 6}]},
            {"type": "card", "title": "Groceries", "children": [{"type": "list", "items": [
                {"title": "Milk", "detail": "2 litres", "badge": "Soon", "tone": "warn"},
                {"title": "Bread", "detail": "From the corner", "badge": "Done", "tone": "good"},
                {"title": "Eggs", "badge": "12"}, {"title": "Coffee"}]}]}]},
        {"type": "row", "children": [
            {"type": "map", "height": 300, "center": [48, 12], "zoom": 3, "markers": [{"at": [48.86, 2.35], "label": "Paris", "icon": "house"}, {"at": [41.9, 12.5], "label": "Rome", "icon": "flag", "color": "red"}, {"at": [59.33, 18.07], "label": "Stockholm", "color": "green"}], "shapes": [{"path": [[48.86, 2.35], [45.76, 4.84], [41.9, 12.5]], "width": 4, "color": "blue"}, {"circle": [59.33, 18.07, 300000], "color": "green/30"}]}]},
        {"type": "divider"},
        {"type": "box", "flow": "row", "gap": 12, "pad": 16, "radius": 16, "fill": "card", "border": "edge", "children": [
            {"type": "icon", "name": "train-front", "size": 20}, {"type": "box", "width": "fill", "children": [{"type": "text", "text": "Train to Lyon", "bold": true}, quiet("Platform 4")]}, {"type": "text", "text": "14:02", "size": 20}]},
        {"type": "box", "flow": "row", "gap": 12, "children": fills},
        {"type": "files"}
    ]})
}

/// All of them, dark and light, on a computer and on a phone.
pub fn looks() -> Vec<(String, Photo)> {
    let (big, phone) = ((1280, 800, 1), (390, 844, 2));
    let all = [("dark", big, ""), ("light", big, "-light"), ("dark", phone, "-phone"), ("light", phone, "-light-phone")];
    thread::scope(|s| {
        let all = all.map(|(theme, size, ending)| s.spawn(move || walk(theme, size, ending)));
        all.into_iter().flat_map(|t| t.join().unwrap()).collect()
    })
}

fn walk(theme: &str, size: (i32, i32, i32), ending: &str) -> Vec<(String, Photo)> {
    let (mut fonts, mut out) = (Fonts::new(), vec![]);
    let mut save = |name: &str, shell: &mut Shell, state: &State, saying: Option<&str>| {
        out.push((format!("{name}{ending}"), snap(shell, state, size, saying, &mut fonts)));
    };
    let (mut rt, now) = machine(theme);
    save("new", &mut Shell::new(rt.state()), rt.state(), None);
    rt.submit(now, Actor::User, Command::Tour { on: true }).unwrap();
    save("tour", &mut Shell::new(rt.state()), rt.state(), None);
    rt.submit(now, Actor::User, Command::Tour { on: false }).unwrap();

    let answer = |rt: &mut Runtime<SimDisk>, asked: &str, answer: Value| {
        rt.submit(now, Actor::User, Command::Prompt { text: asked.into() }).unwrap();
        for s in rt.pump(now).unwrap() {
            rt.effect_done(now, s.id, EffectResult::Ok(answer.to_string())).unwrap();
        }
    };
    answer(&mut rt, "Keep track of my reading", json!({"say": "Here's your reading list. Type a book and press Save.", "commands": [
        {"do": "file.write", "path": "reading.md", "content": "The Left Hand of Darkness\nPiranesi\nThe Summer Book"},
        {"do": "file.write", "path": "packing.md", "content": "Tent, stove, rain jacket"},
        {"do": "timer.set", "secs": 1500, "label": "Focus"}, {"do": "timer.set", "secs": 240, "label": "Tea"},
        {"do": "view.save", "name": "Components", "tree": kit()},
        {"do": "view.save", "name": "Reading", "tree": {"type": "column", "children": [{"type": "heading", "text": "Reading"}, {"type": "file", "path": "reading.md"}]}},
        {"do": "view.save", "name": "Budget", "tree": {"type": "column", "children": [{"type": "heading", "text": "Budget"}]}},
        {"do": "view.save", "name": "Kyoto trip", "tree": {"type": "column", "children": [{"type": "heading", "text": "Kyoto"}]}}], "done": true}));
    let mut shell = Shell::new(rt.state());
    save("home", &mut shell, rt.state(), None);
    for (key, name) in [(2, "files"), (3, "history"), (4, "help")] {
        shell.key(Key::F(key), rt.state());
        save(name, &mut shell, rt.state(), None);
    }
    shell.key(Key::F(1), rt.state());
    "a plan for the weekend".chars().for_each(|c| {
        shell.key(Key::Char(c), rt.state());
    });
    save("typing", &mut shell, rt.state(), None);
    (0..22).for_each(|_| {
        shell.key(Key::Backspace, rt.state());
    });
    shell.key(Key::Tab, rt.state());
    save("focus", &mut shell, rt.state(), None);
    shell.key(Key::Esc, rt.state());

    rt.submit(now, Actor::User, Command::ViewOpen { name: "Components".into(), screen: None }).unwrap();
    let all = photo(rt.state(), size.0, &mut fonts).unwrap();
    out.push((format!("components{ending}"), all));
    let mut save = |name: &str, shell: &mut Shell, state: &State, saying: Option<&str>| {
        out.push((format!("{name}{ending}"), snap(shell, state, size, saying, &mut fonts)));
    };
    // What it says stays for a moment, so the shell has to be there when it comes.
    let mut shell = Shell::new(rt.state());
    save("view", &mut shell, rt.state(), None);
    rt.submit(now, Actor::User, Command::Prompt { text: "Add The Summer Book, and remind me to return it on Friday".into() }).unwrap();
    save("working", &mut shell, rt.state(), None);
    save("saying", &mut shell, rt.state(), Some("I'm adding it to your list, and looking for a good moment on Friday"));
    for s in rt.pump(now).unwrap() {
        let done = json!({"say": "Added. I'll remind you on Friday at 9:00.", "commands": [{"do": "file.write", "path": "reading.md", "content": "The Summer Book"}], "done": true});
        rt.effect_done(now, s.id, EffectResult::Ok(done.to_string())).unwrap();
    }
    save("said", &mut shell, rt.state(), None);
    shell.key(Key::Agent, rt.state());
    save("conversation", &mut shell, rt.state(), None);
    shell.key(Key::Esc, rt.state());
    rt.network(now, None).unwrap();
    "/nonsense".chars().for_each(|c| {
        shell.key(Key::Char(c), rt.state());
    });
    shell.key(Key::Enter, rt.state());
    save("problem", &mut shell, rt.state(), None);
    out
}
