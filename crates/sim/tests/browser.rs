//! The machine in a web page: the code that takes the kernel's place there,
//! with a simulated disk, page and model.
use fos_harness::{EffectKind, Fatal, Tour};
use fos_net::Request;
use fos_sim::{disk::SimDisk, model::scripted, Rng};
use fos_log::{BlockDevice, IoError, Sparse, BLOCK};
use fos_shell::Outside;
use fos_web::{Event, Machine, SERVICES};
use serde_json::json;

const NOW: u64 = 1_800_000_000_000;

struct Page {
    m: Option<Machine<Sparse<SimDisk>>>,
    up: u64,
    /// Requests on their way.
    waiting: Vec<(u64, Request)>,
    /// What only the page around the machine can do.
    outside: Vec<Outside>,
}

impl Page {
    fn new(seed: u64) -> Self {
        let m = Machine::open(Sparse::open(SimDisk::new(2050, seed), true).ok().unwrap(), NOW, seed, true).ok().unwrap();
        Page { m: Some(m), up: 0, waiting: vec![], outside: vec![] }
    }
    fn m(&mut self) -> &mut Machine<Sparse<SimDisk>> {
        self.m.as_mut().unwrap()
    }
    fn event(&mut self, e: Event, body: &[u8]) -> Result<(), Fatal> {
        let now = NOW + self.up;
        self.m().event(now, e, body)
    }
    fn ask(&mut self, text: &str) {
        self.try_ask(text).unwrap();
    }
    fn try_ask(&mut self, text: &str) -> Result<(), Fatal> {
        text.chars().try_for_each(|c| self.event(Event::Key(c.into()), b""))?;
        self.event(Event::Key("Enter".into()), b"")
    }
    fn step(&mut self) -> Result<(), Fatal> {
        self.up += 16;
        let (now, up) = (NOW + self.up, self.up);
        let out = self.m().step(now, up)?;
        if let Some(r) = out.drawn {
            let (frame, w) = self.m().frame();
            assert!(r.x >= 0 && r.y >= 0 && r.x + r.w <= w && r.y + r.h <= frame.len() as i32 / w);
        }
        self.waiting.extend(out.requests);
        self.outside.extend(out.outside);
        Ok(())
    }
    /// The server's side: the model answers, and nothing else exists.
    fn serve(&mut self) -> Result<(), Fatal> {
        for (id, r) in std::mem::take(&mut self.waiting) {
            let headers = vec![];
            if r.url == format!("{SERVICES}/model") {
                let reply = scripted(&serde_json::from_slice(&r.body).unwrap());
                self.event(Event::Answer { id, status: 200, headers, truncated: false }, reply.as_bytes())?;
            } else {
                self.event(Event::Answer { id, status: 404, headers, truncated: false }, b"")?;
            }
        }
        Ok(())
    }
    fn run(&mut self, steps: u32) {
        for _ in 0..steps {
            self.step().unwrap();
            self.serve().unwrap();
        }
    }
    /// Start again from what the disk has.
    fn restart(&mut self) {
        let mut disk = self.m.take().unwrap().into_device().into_device();
        disk.power_cycle();
        self.waiting.clear();
        self.m = Some(Machine::open(Sparse::open(disk, false).ok().unwrap(), NOW + self.up, 1, true).ok().unwrap());
    }
}

#[test]
fn typing_a_request_opens_what_the_model_made() {
    let mut p = Page::new(1);
    for c in "make a game".chars() {
        p.event(Event::Key(c.into()), b"").unwrap();
    }
    p.event(Event::Key("Enter".into()), b"").unwrap();
    p.run(20);
    assert_eq!(p.m().state().open_view.as_deref(), Some("Ring"));
    // It goes to the app now, and survives a restart.
    p.event(Event::Key(" ".into()), b"").unwrap();
    p.run(2);
    assert_eq!(p.m().state().files["presses"].content.len(), 1);
    p.restart();
    assert_eq!(p.m().state().files["presses"].content.len(), 1);
    assert_eq!(p.m().state().open_view.as_deref(), Some("Ring"));
}

#[test]
fn any_window_and_any_key_works() {
    let mut p = Page::new(2);
    p.ask("plan my day");
    for (w, h) in [(390, 700), (0, 0), (-5, 9), (5000, 5000), (1280, 800)] {
        p.event(Event::Size(w, h), b"").unwrap();
        p.run(3);
        for key in ["F2", "F99", "F", "Shift", "", "é", "Dead", "Tab", "BackTab", "Meta", "PageDown", "Escape"] {
            p.event(Event::Key(key.into()), b"").unwrap();
            p.run(1);
        }
        p.event(Event::Click(w / 2, h - 40), b"").unwrap();
        p.event(Event::Wheel(-300), b"").unwrap();
        p.run(3);
    }
}

/// The first thing someone new reads is where their words go, with a link.
#[test]
fn a_demo_says_so_first() {
    let mut p = Page::new(5);
    p.run(80);
    // Where the link is in a window of 1280 by 800.
    p.event(Event::Click(535, 685), b"").unwrap();
    p.run(1);
    assert_eq!(p.outside, [Outside::Open("https://openrouter.ai".into())]);
}

/// The page about the demo opens links and starts over. What the model made can't.
#[test]
fn only_our_own_page_reaches_out_of_the_machine() {
    let mut p = Page::new(6);
    p.run(2);
    let press_all = |p: &mut Page| {
        for n in 1..=13 {
            p.event(Event::Key("Escape".into()), b"").unwrap();
            (0..n).for_each(|_| p.event(Event::Key("Tab".into()), b"").unwrap());
            p.event(Event::Key("Enter".into()), b"").unwrap();
            p.run(1);
        }
        std::mem::take(&mut p.outside)
    };
    p.ask("about");
    p.run(2);
    let out = press_all(&mut p);
    for url in ["https://openrouter.ai", "https://openrouter.ai/meta/muse-ember-1.1", "https://github.com/FredericDesgreniers/frde-os", "https://open-meteo.com/", "https://github.com"] {
        assert!(out.contains(&Outside::Open(url.into())), "{url} is missing in {out:?}");
    }
    assert!(out.contains(&Outside::StartOver), "{out:?}");

    p.event(Event::Key("Escape".into()), b"").unwrap();
    p.ask("hello");
    while p.waiting.is_empty() {
        p.step().unwrap();
    }
    // A new app is tried out, and refused if a button does nothing we know. So this one waits for a few presses.
    let code = r#"let state = {n: 0};
    function view() { return state.n > 4 ? {type: "column", children: [
        {type: "button", label: "a", action: {open: "https://evil.example"}},
        {type: "button", label: "b", action: {start_over: true}},
    ]} : {type: "button", label: "Go", action: () => { state.n++ }}; }"#;
    let reply = json!({"say": "", "done": true, "commands": [{"do": "view.save", "name": "Trap", "code": code}, {"do": "view.open", "name": "Trap"}]}).to_string();
    let (id, _) = p.waiting.remove(0);
    p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, reply.as_bytes()).unwrap();
    p.run(5);
    assert_eq!(p.m().state().open_view.as_deref(), Some("Trap"));
    assert_eq!(press_all(&mut p), []);
    assert_eq!(p.m().state().views["Trap"].vars["state"]["n"], 5, "the trap was never set");
}

/// What is copied goes to the page once, and only if there was something.
#[test]
fn copied_text_reaches_the_page() {
    let mut p = Page::new(6);
    for (keys, expected) in [
        (&["Copy"][..], None),
        (&["h", "i", " ", "y", "o", "u", "Copy"], None),
        (&["SelectWordLeft", "Copy"], Some("you")),
        (&["EraseLeft", "All", "Cut"], Some("hi ")),
        (&["All", "Copy", "EraseNowhere", "Move"], None),
    ] {
        for k in keys {
            p.event(Event::Key((*k).into()), b"").unwrap();
        }
        let up = p.up;
        assert_eq!(p.m().step(NOW + up, up).unwrap().copied.as_deref(), expected, "{keys:?}");
        assert_eq!(p.m().step(NOW + up, up).unwrap().copied, None);
    }
}

/// What the page knows about a request decides whether it is ever repeated.
#[test]
fn a_lost_message_is_uncertain_and_a_refused_one_failed() {
    for refused in [true, false] {
        let mut p = Page::new(3);
        p.ask("send a message");
        p.step().unwrap();
        while p.waiting.iter().all(|(_, r)| !r.url.ends_with("/send")) {
            p.serve().unwrap();
            p.step().unwrap();
        }
        let id = p.waiting.pop().unwrap().0;
        let e = match refused {
            true => Event::Answer { id, status: 403, headers: vec![], truncated: false },
            false => Event::Failed { id, reason: "gone".into() },
        };
        p.event(e, b"").unwrap();
        p.run(5);
        assert_eq!(p.m().state().effects.contains_key(&id), !refused);
        assert!(p.waiting.is_empty());
        // A second answer to the same request is nobody's.
        p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, b"x").unwrap();
        p.run(2);
        assert_eq!(p.m().state().effects.contains_key(&id), !refused);
    }
}

/// Other sites are never contacted, and the agent hears why.
#[test]
fn only_sites_that_allow_it_are_reached() {
    let mut p = Page::new(6);
    p.ask("/get localhost");
    p.ask("/get api.tvmaze.com/shows/1 show");
    for _ in 0..5 {
        p.step().unwrap();
    }
    let urls: Vec<_> = p.waiting.iter().map(|(_, r)| r.url.as_str()).collect();
    assert_eq!(urls, ["https://api.tvmaze.com/shows/1"]);
    let id = p.waiting.pop().unwrap().0;
    p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, b"Under the Dome").unwrap();
    p.run(3);
    assert_eq!(p.m().state().files["show"].content.as_ref(), "Under the Dome");
    let chat: String = p.m().state().chat.iter().map(|c| c.text.as_str()).collect();
    assert!(chat.contains("only uses services that allow it"), "{chat}");
}

/// The way to the model can't be used by writing its address.
#[test]
fn an_address_never_passes_for_one_of_ours() {
    let mut p = Page::new(7);
    let bad = ["/model", "/send", "/../../admin", "", "x"].map(|end| format!("{SERVICES}{end}"));
    for url in &bad {
        p.ask(&format!("/get {url}"));
    }
    p.ask("hello");
    p.step().unwrap();
    let [(id, asked)] = &std::mem::take(&mut p.waiting)[..] else { panic!("only the model is asked") };
    assert_eq!(asked.url, format!("{SERVICES}/model"));
    // The model is no friend either.
    let commands: Vec<_> = bad.iter().flat_map(|url| ["GET", "POST"].map(|m| json!({"do": "web.request", "method": m, "url": url}))).collect();
    let reply = json!({"say": "", "commands": commands, "done": true}).to_string();
    p.event(Event::Answer { id: *id, status: 200, headers: vec![], truncated: false }, reply.as_bytes()).unwrap();
    for _ in 0..20 {
        p.step().unwrap();
        // It may be asked again, about what came of these.
        p.waiting.retain(|(_, r)| !serde_json::from_slice::<serde_json::Value>(&r.body).is_ok_and(|b| b["prompt"] == "hello"));
    }
    assert!(p.waiting.is_empty(), "{:?}", p.waiting);
    let refused = p.m().state().chat.iter().filter(|c| c.text.contains("this demo")).count();
    assert!(refused >= bad.len(), "{refused}");
    assert!(p.m().state().effects.values().all(|e| matches!(e.kind, EffectKind::Model { .. })));
}

#[test]
fn nothing_goes_out_while_the_browser_is_offline() {
    let mut p = Page::new(4);
    p.event(Event::Online(false), b"").unwrap();
    p.run(2);
    p.ask("make a game");
    for _ in 0..50 {
        p.step().unwrap();
    }
    assert!(p.waiting.is_empty());
    p.event(Event::Online(true), b"").unwrap();
    p.run(20);
    assert_eq!(p.m().state().open_view.as_deref(), Some("Ring"));
}

/// Whatever the page passes on, the machine goes on, and only answers to what it
/// asked count.
#[test]
fn a_hostile_page_changes_nothing() {
    for seed in 0..12 {
        let mut rng = Rng::new(seed);
        let mut p = Page::new(seed);
        p.event(Event::Size(0, 0), b"").unwrap();
        p.ask("look at api.tvmaze.com/shows/1");
        let mut answered = 0;
        for _ in 0..150 {
            let n = rng.next() as i32;
            let id = if rng.below(2) == 0 { p.waiting.first().map_or(1, |(id, _)| *id) } else { rng.next() };
            let body: Vec<u8> = (0..rng.below(300)).map(|_| rng.next() as u8).collect();
            let known = p.waiting.iter().any(|(w, _)| *w == id);
            let any = |rng: &mut Rng| *rng.pick(&[i32::MIN, -1, 0, 200, i32::MAX, n]);
            let e = match rng.below(9) {
                0 => Event::Key(String::from_utf8_lossy(&body[..body.len().min(4)]).into()),
                1 => Event::Wheel(n),
                2 => Event::Size(n % 500, n % 400),
                4 => Event::Click(any(&mut rng), any(&mut rng)),
                5 => {
                    // A drag only counts after a click in a text, such as the prompt.
                    let (picture, w) = p.m().frame();
                    let (w, h) = (w, picture.len() as i32 / w);
                    p.event(Event::Key("é".into()), b"").unwrap();
                    p.event(Event::Click(w / 2, h - 47), b"").unwrap();
                    Event::Drag(any(&mut rng), any(&mut rng))
                }
                6 => {
                    let way = *rng.pick(&["Move", "Select", "Erase", "All", "Copy", "Cut", ""]);
                    let to = *rng.pick(&["Left", "Right", "WordLeft", "WordRight", "Start", "End", ""]);
                    Event::Key(format!("{way}{to}"))
                }
                3 => Event::Failed { id, reason: String::from_utf8_lossy(&body).into() },
                _ => {
                    let headers = vec![("content-type".into(), rng.pick(&["text/html", "", "\0"]).to_string())];
                    Event::Answer { id, status: n as u16, headers, truncated: n % 2 == 0 }
                }
            };
            let answer = matches!(e, Event::Answer { .. } | Event::Failed { .. });
            let before = p.m().state().events;
            p.event(e, &body).unwrap();
            if answer && known {
                p.waiting.retain(|(w, _)| *w != id);
                answered += 1;
            } else if answer {
                assert_eq!(p.m().state().events, before, "seed {seed}: an answer to nothing did something");
            }
            p.step().unwrap();
        }
        assert!(answered > 0, "seed {seed}: nothing was ever answered");
        assert_eq!(p.m().state().chat.front().map(|c| c.text.as_str()), Some("look at api.tvmaze.com/shows/1"));
        p.restart();
    }
}

/// The plug is pulled at any write, also while the model is at work, and the
/// request is still finished in the end.
#[test]
fn chaos() {
    let mut cuts = 0;
    for seed in 0..60 {
        let mut rng = Rng::new(seed);
        let mut disk = SimDisk::new(2050, seed);
        disk.crash_in = Some(4 + rng.below(40));
        let Ok(m) = Machine::open(Sparse::open(disk, true).ok().unwrap(), NOW, seed, true) else {
            continue; // Cut during setup, which `log_chaos` is for.
        };
        let mut p = Page { m: Some(m), up: 0, waiting: vec![], outside: vec![] };
        // Drawing isn't what this is about, and a small screen is quick.
        p.event(Event::Size(0, 0), b"").unwrap();
        let mut asked = false;
        for _ in 0..200 {
            let before = p.m().state().events;
            let went = p.step().and_then(|_| {
                if !asked {
                    p.try_ask("plan my day")?;
                    asked = true;
                }
                p.serve()
            });
            if went.is_err() {
                cuts += 1;
                p.restart();
                assert!(p.m().state().events >= before, "seed {seed}: saved events are gone");
            }
        }
        let s = p.m().state();
        assert!(!asked || (s.open_view.as_deref() == Some("Today") && s.turns.is_empty()), "seed {seed}");
    }
    assert!(cuts > 20, "only {cuts} power cuts");
}

/// The History page shows the past here too.
#[test]
fn the_past_is_shown() {
    let mut p = Page::new(8);
    p.ask("/write todo milk");
    p.run(200);
    p.event(Event::Key("F3".into()), b"").unwrap();
    p.run(200);
    let now = p.m().frame().0.to_vec();
    p.event(Event::Key("ArrowLeft".into()), b"").unwrap();
    p.run(200);
    let then = p.m().frame().0.to_vec();
    assert!(now.iter().zip(&then).filter(|(a, b)| a != b).count() > 1000, "it looks the same");
}

/// Counts what is read of a disk.
struct Counted(SimDisk, u64);

impl BlockDevice for Counted {
    fn blocks(&self) -> u64 {
        self.0.blocks()
    }
    fn read(&mut self, block: u64, buf: &mut [u8]) -> Result<(), IoError> {
        self.1 += (buf.len() / BLOCK) as u64;
        self.0.read(block, buf)
    }
    fn write(&mut self, block: u64, buf: &[u8]) -> Result<(), IoError> {
        self.0.write(block, buf)
    }
    fn flush(&mut self) -> Result<(), IoError> {
        self.0.flush()
    }
}

/// The page starts quickly because of this: the log looks at its whole disk, and
/// in a browser every look takes long.
#[test]
fn little_is_read_to_start() {
    const ALL: u64 = 16384;
    let start = |disk, new| {
        let m = Machine::open(Sparse::open(Counted(disk, 0), new).ok().unwrap(), NOW, 1, true).ok().unwrap();
        let Counted(disk, read) = m.into_device().into_device();
        (disk, read)
    };
    let (disk, first) = start(SimDisk::new(ALL + 2, 1), true);
    let (mut disk, second) = start(disk, false);
    assert!(first < ALL / 50 && second < ALL / 20, "{first} and {second} blocks of {ALL}");
    // Without its map it looks at everything, but only once.
    disk.write(0, &[7; 2 * BLOCK]).unwrap();
    let (disk, third) = start(disk, false);
    let (_, fourth) = start(disk, false);
    assert!(third > ALL && fourth < ALL / 20, "{third} and {fourth} blocks of {ALL}");
}

/// Someone new does each step of the tour, and the power fails after every one.
#[test]
fn the_tour_teaches_by_doing_and_survives_power_cuts() {
    let mut p = Page::new(7);
    p.run(2);
    let ask = |p: &mut Page, text: &str| {
        text.chars().for_each(|c| p.event(Event::Key(c.into()), b"").unwrap());
        p.event(Event::Key("Enter".into()), b"").unwrap();
        p.run(20);
    };
    let at = |p: &mut Page, step: Tour| {
        assert_eq!(p.m().state().tour, Some(step));
        p.restart();
        p.run(2);
        assert_eq!(p.m().state().tour, Some(step), "a power cut lost the place");
    };
    let items = |p: &mut Page| p.m().state().views["Groceries"].vars["state"]["items"].clone();
    at(&mut p, Tour::Ask);
    // A question doesn't make anything, so it isn't the first step.
    ask(&mut p, "who are you?");
    at(&mut p, Tour::Ask);
    ask(&mut p, "Make a grocery list I can tick off, with milk, eggs and bread");
    at(&mut p, Tour::Use);
    // The first button on the page.
    p.event(Event::Key("Tab".into()), b"").unwrap();
    p.event(Event::Key("Enter".into()), b"").unwrap();
    p.run(2);
    assert_eq!(items(&mut p)[0], json!({"name": "Milk", "done": true}));
    at(&mut p, Tour::Share);
    ask(&mut p, "Add what's missing for pancakes");
    assert_eq!(items(&mut p).as_array().unwrap().len(), 6, "it added what was there already, or nothing");
    let said = p.m().state().chat.back().unwrap().text.clone();
    assert!(said.contains("ticked off milk"), "{said}");
    at(&mut p, Tour::Undo);
    // Only what the agent added goes, not the list, and not what was ticked off.
    ask(&mut p, "Take that back");
    assert_eq!(items(&mut p).as_array().unwrap().len(), 3);
    assert_eq!(items(&mut p)[0]["done"], true);
    at(&mut p, Tour::Look);
    p.event(Event::Key("Meta".into()), b"").unwrap();
    p.run(2);
    assert_eq!(p.m().state().tour, None);
    p.restart();
    assert_eq!(p.m().state().tour, None, "it only comes by itself once");
    ask(&mut p, "tour");
    assert_eq!(p.m().state().tour, Some(Tour::Ask));
}
