//! The machine in a web page: the code that takes the kernel's place there,
//! with a simulated disk, page and model.
use fos_harness::{Actor, Command, EffectKind, Fatal, Outcome, Runtime, Tour};
use fos_net::Request;
use fos_sim::{disk::SimDisk, google::Google, model::scripted, Rng};
use fos_log::{BlockDevice, IoError, Sparse, BLOCK};
use fos_shell::{Outside, Role};
use fos_link::Note;
use fos_web::{Event, Machine, Tab, SERVICES};
use fos_json::{json, Value};

const NOW: u64 = 1_800_000_000_000;

struct Page {
    m: Option<Machine<Sparse<SimDisk>>>,
    up: u64,
    /// Requests on their way.
    waiting: Vec<(u64, Request)>,
    /// What only the page around the machine can do.
    outside: Vec<Outside>,
    /// How many steps back there are.
    depth: usize,
}

impl Page {
    fn new(seed: u64) -> Self {
        let m = Machine::open(Sparse::open(SimDisk::new(2050, seed), true).ok().unwrap(), NOW, seed, true).ok().unwrap();
        Page { m: Some(m), up: 0, waiting: vec![], outside: vec![], depth: 0 }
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
        for r in out.drawn {
            let (frame, w) = self.m().frame();
            assert!(r.x >= 0 && r.y >= 0 && r.x + r.w <= w && r.y + r.h <= frame.len() as i32 / w);
        }
        self.waiting.extend(out.requests);
        self.outside.extend(out.outside);
        self.depth = out.depth.unwrap_or(self.depth);
        Ok(())
    }
    /// The server's side: the model answers, and nothing else exists.
    fn serve(&mut self) -> Result<(), Fatal> {
        for (id, r) in std::mem::take(&mut self.waiting) {
            let headers = vec![];
            if r.url == format!("{SERVICES}/model") {
                let reply = scripted(&fos_json::from_slice(&r.body).unwrap());
                self.event(Event::Answer { id, status: 200, headers, truncated: false }, reply.as_bytes())?;
            } else {
                self.event(Event::Answer { id, status: 404, headers, truncated: false }, b"")?;
            }
        }
        Ok(())
    }
    /// To the prompt, on the same page and with the conversation closed. Ctrl+K gets to the prompt
    /// first, and from there it opens and closes that.
    fn focus_prompt(&mut self) {
        self.step().unwrap();
        for _ in 0..3 {
            let was = self.depth;
            self.event(Event::Key("Agent".into()), b"").unwrap();
            self.step().unwrap();
            if self.depth < was {
                return;
            }
        }
        panic!("the conversation doesn't close");
    }
    /// Whether this is on the screen, for someone who only hears it.
    fn shows(&mut self, text: &str) -> bool {
        self.m().words().iter().any(|w| w.text == text)
    }
    fn press(&mut self, text: &str) {
        let r = self.m().words().iter().find(|w| w.text == text).map(|w| w.rect).unwrap_or_else(|| panic!("no {text}"));
        self.event(Event::Click(r.x + r.w / 2, r.y + r.h / 2), b"").unwrap();
    }
    fn run(&mut self, steps: u32) {
        for _ in 0..steps {
            self.step().unwrap();
            self.serve().unwrap();
        }
    }
    /// Start again with this open.
    fn show(&mut self, tree: Value) {
        let mut rt = Runtime::open(self.m.take().unwrap().into_device(), NOW, &[]).ok().unwrap().0;
        for c in [Command::ViewSave { name: "Box".into(), tree: Some(fos_json::from_value(tree).unwrap()), code: None, file: None }, Command::ViewOpen { name: "Box".into(), screen: None }] {
            assert!(matches!(rt.submit(NOW, Actor::User, c).unwrap(), Outcome::Done(_)));
        }
        self.m = Some(Machine::open(rt.into_device(), NOW, 1, true).ok().unwrap());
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
    assert_eq!(p.m().state().open_on(0), Some("Ring"));
    // It goes to the app now, and survives a restart.
    p.event(Event::Key(" ".into()), b"").unwrap();
    p.run(2);
    assert_eq!(p.m().state().files["presses"].content.len(), 1);
    p.restart();
    assert_eq!(p.m().state().files["presses"].content.len(), 1);
    assert_eq!(p.m().state().open_on(0), Some("Ring"));
}

/// Shift+Enter, and each line of what is pasted, never sends what is there so far.
#[test]
fn a_new_line_sends_nothing() {
    let mut p = Page::new(6);
    p.event(Event::Key("Escape".into()), b"").unwrap();
    for key in ["/write lines a", "NewLine", "b"].iter().flat_map(|k| if *k == "NewLine" { vec![k.to_string()] } else { k.chars().map(String::from).collect() }) {
        p.event(Event::Key(key), b"").unwrap();
    }
    p.run(3);
    assert!(!p.m().state().files.contains_key("lines"));
    p.event(Event::Key("Enter".into()), b"").unwrap();
    p.run(3);
    assert_eq!(&*p.m().state().files["lines"].content, "a b", "a prompt has one line");
}

#[test]
fn any_window_and_any_key_works() {
    let mut p = Page::new(2);
    p.ask("plan my day");
    for (w, h) in [(390, 700), (0, 0), (-5, 9), (5000, 5000), (1280, 800)] {
        p.event(Event::Size(w, h), b"").unwrap();
        p.run(3);
        for key in ["F2", "F99", "F", "Shift", "", "é", "Dead", "Tab", "BackTab", "Agent", "Meta", "PageDown", "Escape"] {
            p.event(Event::Key(key.into()), b"").unwrap();
            p.run(1);
        }
        p.event(Event::Click(w / 2, h - 40), b"").unwrap();
        p.event(Event::Pan(500, 300, 0, -300), b"").unwrap();
        p.run(3);
    }
}

/// The first thing someone new reads is where their words go, with a link.
#[test]
fn a_demo_says_so_first() {
    let mut p = Page::new(5);
    p.run(80);
    let link = p.m().words().iter().find(|w| w.text == "openrouter.ai").map(|w| w.rect).expect("the link is on the screen");
    p.event(Event::Click(link.x + link.w / 2, link.y + link.h / 2), b"").unwrap();
    p.run(1);
    assert_eq!(p.outside, [Outside::Open("https://openrouter.ai".into())]);
}

/// The page about the demo opens links and starts over. What the model made can't.
#[test]
fn only_our_own_page_reaches_out_of_the_machine() {
    let mut p = Page::new(6);
    p.run(2);
    let press_all = |p: &mut Page, buttons: usize| {
        for n in 1..=buttons {
            p.focus_prompt();
            (0..n).for_each(|_| p.event(Event::Key("Tab".into()), b"").unwrap());
            p.event(Event::Key("Enter".into()), b"").unwrap();
            p.run(1);
        }
        std::mem::take(&mut p.outside)
    };
    p.ask("about");
    p.run(2);
    let out = press_all(&mut p, 13);
    for url in ["https://openrouter.ai", "https://openrouter.ai/meta/muse-ember-1.1", "https://github.com/FredericDesgreniers/frde-os", "https://open-meteo.com/", "https://github.com"] {
        assert!(out.contains(&Outside::Open(url.into())), "{url} is missing in {out:?}");
    }
    assert!(out.contains(&Outside::StartOver), "{out:?}");

    p.focus_prompt();
    p.ask("hello");
    while p.waiting.is_empty() {
        p.step().unwrap();
    }
    // A new app is tried out, and refused if a button does nothing we know. So this one waits for a few presses.
    let code = r#"let state = {n: 0};
    function view() { return state.n > 4 ? {type: "column", children: [
        {type: "button", label: "a", action: {open: "https://evil.example"}},
        {type: "button", label: "b", action: {start_over: true}},
        {type: "button", label: "c", action: {connect: true}},
        {type: "canvas", width: 100, height: 40, shapes: [], action: {see: "line", width: 100}},
        {type: "input", name: "x", label: "Ask for anything"},
    ]} : {type: "button", label: "Go", action: () => { state.n++ }}; }"#;
    let reply = json!({"say": "", "done": true, "commands": [{"do": "view.save", "name": "Trap", "code": code}, {"do": "view.open", "name": "Trap"}]}).to_string();
    let (id, _) = p.waiting.remove(0);
    p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, reply.as_bytes()).unwrap();
    p.run(5);
    assert_eq!(p.m().state().open_on(0), Some("Trap"));
    // Five times on the only one, and then on each of what came.
    p.focus_prompt();
    p.event(Event::Key("Tab".into()), b"").unwrap();
    for _ in 0..5 {
        p.event(Event::Key("Enter".into()), b"").unwrap();
        p.run(1);
    }
    assert_eq!(press_all(&mut p, 5), []);
    assert_eq!(p.m().state().views["Trap"].vars["state"]["n"], 5, "the trap was never set");
    // Nor does it pass for the timeline or the prompt, for someone who only hears it.
    p.run(20);
    let words = p.m().words();
    assert!(words.iter().any(|w| w.role == Role::Picture), "{words:?}");
    assert!(!words.iter().any(|w| matches!(w.role, Role::Timeline(_))));
    assert_eq!(words.iter().filter(|w| w.text == "Ask for anything").map(|w| w.role).collect::<Vec<_>>(), [Role::Text, Role::Input, Role::Prompt]);
}

/// Without a page that can connect Google, nobody is asked to. Connecting only counts with proof.
#[test]
fn only_proof_connects_google() {
    let mut p = Page::new(6);
    p.run(2);
    p.ask("/install Calendar");
    p.run(30);
    assert!(!p.shows("Connect Google"));
    assert!(calendar_error(&mut p).contains("isn't connected"));
    // Without proof, the page's word that it worked shows the same as that it didn't.
    let [no, unproven, proven] = [(false, false), (true, false), (true, true)].map(|(says, proof)| {
        if proof {
            p.event(Event::Google { token: "x".into(), seconds: 3600 }, b"").unwrap();
        }
        p.event(fos_json::from_value(json!({"connected": says})).unwrap(), b"").unwrap();
        for _ in 0..60 {
            p.step().unwrap();
        }
        above_the_pill(&mut p)
    });
    assert!(no == unproven && no != proven);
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

/// Start again with this app open, as often as there are names.
fn with_app(p: &mut Page, names: &[&str], code: &str) {
    let mut rt = Runtime::open(p.m.take().unwrap().into_device(), NOW, &[]).ok().unwrap().0;
    for c in names.iter().flat_map(|n| [Command::ViewSave { name: (*n).into(), tree: None, code: Some(code.into()), file: None }, Command::ViewOpen { name: (*n).into(), screen: None }]) {
        assert!(matches!(rt.submit(NOW, Actor::User, c).unwrap(), Outcome::Done(_)));
    }
    p.m = Some(Machine::open(rt.into_device(), NOW, 1, true).ok().unwrap());
}

/// The app says when its page was made. That it goes on watching is no reason to make it again.
#[test]
fn watching_costs_no_drawing() {
    let mut p = Page::new(6);
    with_app(&mut p, &["App"], "let state = {heard: 0};
        const watch = () => os({do: 'web.request', method: 'GET', url: 't3://threads', tag: 'w', watch: true}); watch();
        function event(e) { if (e.type === 'web') { state.heard++; watch() } }
        function view() { return {type: 'text', text: `made at ${now()}`} }");
    let made = |p: &mut Page| p.m().words().iter().find(|w| w.text.starts_with("made at")).map(|w| w.text.clone()).expect("the page");
    while p.waiting.is_empty() {
        p.step().unwrap();
    }
    // At the start of a second, because the clock on the screen is drawn with the next one.
    while p.up % 1000 > 16 {
        p.step().unwrap();
    }
    let before = made(&mut p);
    let (id, r) = p.waiting.pop().unwrap();
    assert!(r.url.ends_with("/t3"));
    p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, b"{}").unwrap();
    p.step().unwrap();
    let news = made(&mut p);
    assert!(news != before && p.m().state().views["App"].vars["state"]["heard"] == 1, "news is drawn at once");
    while p.waiting.is_empty() {
        p.step().unwrap();
    }
    p.step().unwrap();
    assert!(p.up % 1000 > 200, "it began to wait again");
    assert_eq!(made(&mut p), news);
}

/// With more to watch than there is room for, the page has only as many requests as there are places.
#[test]
fn who_made_way_asks_nothing() {
    let mut p = Page::new(6);
    with_app(&mut p, &["One", "Two"], "for (let n = 0; n < 20; n++) os({do: 'web.request', method: 'GET', url: `t3://threads?${n}`, tag: `${n}`, watch: true});
        function view() { return [] }");
    let mut gone = None;
    while gone.is_none() {
        p.step().unwrap();
        assert!(p.up < 60_000, "somebody makes way");
        let waits: Vec<u64> = p.waiting.iter().map(|(id, _)| *id).collect();
        gone = waits.into_iter().find(|id| !p.m().state().awaited(*id));
    }
    // The page's answer that nothing is new comes too late, and is nobody's.
    let asked = |p: &Page, id| p.waiting.iter().filter(|(i, _)| *i == id).count();
    let (id, before) = (gone.unwrap(), asked(&p, gone.unwrap()));
    p.step().unwrap();
    p.event(Event::Answer { id, status: 204, headers: vec![], truncated: false }, b"").unwrap();
    p.step().unwrap();
    p.step().unwrap();
    assert_eq!(asked(&p, id), before);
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
        p.waiting.retain(|(_, r)| !fos_json::from_slice::<fos_json::Value>(&r.body).is_ok_and(|b| b["prompt"] == "hello"));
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
    assert_eq!(p.m().state().open_on(0), Some("Ring"));
}

/// By name, so that a new event doesn't compile until it has a number here.
/// After that, the test below fails until it sends it.
fn number(e: &Event) -> usize {
    match e {
        Event::Key(_) => 0,
        Event::Click(..) => 1,
        Event::Drag(..) => 2,
        Event::Pan(..) => 3,
        Event::Size(..) => 4,
        Event::Online(_) => 5,
        Event::Answer { .. } => 6,
        Event::Part { .. } => 7,
        Event::Failed { .. } => 8,
        Event::Google { .. } => 9,
        Event::CanConnect => 10,
        Event::Connected(_) => 11,
        Event::Seen(_) => 12,
        Event::Note => 13,
        Event::Gone(_) => 14,
        Event::Covered(_) => 15,
        Event::Sharp(_) => 16,
        Event::Hover(..) => 17,
        Event::Calm(_) => 18,
        Event::Down(..) => 19,
        Event::Up(..) => 20,
        Event::Touch(..) => 21,
        Event::Back => 22,
        Event::Choose(..) => 23,
        Event::Stand(..) => 24,
        Event::Zoom(..) => 25,
        Event::Rejoin => 26,
        Event::Wheel(..) => 27,
        Event::Fling(..) => 28,
        Event::Coming => 29,
    }
}

/// Whatever the page passes on, the machine goes on, and only answers to what it
/// asked count.
#[test]
fn a_hostile_page_changes_nothing() {
    let (mut sent, mut moved) = ([0; 30], 0);
    // At the same time, because it takes long.
    std::thread::scope(|s| {
        let parts: Vec<_> = (0..6).map(|n| s.spawn(move || hostile_page(2 * n..2 * n + 2))).collect();
        for p in parts {
            let (its, far) = p.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
            sent.iter_mut().zip(its).for_each(|(all, n)| *all += n);
            moved += far;
        }
    });
    assert!(moved > 10, "a box was only scrolled {moved} times");
    assert!(sent.iter().all(|n| *n > 0), "some events were never sent: {sent:?}");
    for seed in 0..20 {
        hostile_notes_to_a_follower(seed);
    }
}

/// A small part of that by itself, for the rule that it guards: that has to be quick on a busy computer.
#[test]
fn a_tab_only_joins_a_machine_that_it_asked() {
    (20..24).for_each(hostile_notes_to_a_follower);
}

/// Returns how often each event was sent, and a box scrolled.
fn hostile_page(seeds: std::ops::Range<u64>) -> ([u32; 30], u32) {
    let (mut sent, mut moved) = ([0; 30], 0);
    for seed in seeds {
        let mut rng = Rng::new(seed);
        let mut p = Page::new(seed);
        p.show(fos_sim::model::scrolling(false));
        p.event(Event::Size(0, 0), b"").unwrap();
        p.ask("look at api.tvmaze.com/shows/1");
        let mut answered = 0;
        let mut noted = 0;
        for _ in 0..230 {
            let n = rng.next() as i32;
            let id = if rng.below(2) == 0 { p.waiting.first().map_or(1, |(id, _)| *id) } else { rng.next() };
            let body: Vec<u8> = (0..rng.below(300)).map(|_| rng.next() as u8).collect();
            let known = p.waiting.iter().any(|(w, _)| *w == id);
            let any = |rng: &mut Rng| *rng.pick(&[i32::MIN, -1, 0, 200, i32::MAX, n]);
            let e = match rng.below(26) {
                25 => Event::Zoom(any(&mut rng), any(&mut rng), any(&mut rng)),
                19 => Event::Down(any(&mut rng), any(&mut rng)),
                20 => Event::Up(any(&mut rng), any(&mut rng)),
                21 => Event::Touch(any(&mut rng), any(&mut rng)),
                22 => match n.rem_euclid(3) {
                    0 => Event::Back,
                    1 => Event::Rejoin,
                    _ => Event::Coming,
                },
                what @ (23 | 24) => {
                    let i = rng.below(p.m().words().len() as u64 + 1) as usize;
                    let said = p.m().words().get(i).map_or(String::new(), |w| w.key.clone());
                    let i = if rng.below(4) == 0 { rng.next() as usize } else { i };
                    if what == 23 { Event::Choose(i, said) } else { Event::Stand(i, said) }
                }
                16 => Event::Sharp(any(&mut rng)),
                17 => Event::Hover(any(&mut rng), any(&mut rng)),
                18 => Event::Calm(n % 2 == 0),
                12 => Event::Online(n % 4 != 0),
                10 => Event::CanConnect,
                11 => Event::Connected(rng.below(2) == 0),
                9 => Event::Google { token: String::from_utf8_lossy(&body).into(), seconds: rng.next() },
                0 => Event::Key(String::from_utf8_lossy(&body[..body.len().min(4)]).into()),
                1 => {
                    // Back to the page, or the conversation may be in front of it.
                    p.focus_prompt();
                    if rng.below(2) == 0 {
                        // Large enough that what the agent says isn't in front of the box.
                        p.event(Event::Size(900, 900), b"").unwrap();
                    }
                    p.step().unwrap();
                    // The columns with inputs in the box are 162 wide. Only the box itself can
                    // move them by something else, and they may all be out of sight.
                    let across = |p: &mut Page| p.m().texts().iter().find(|r| r.w == 150).map(|r| r.x.rem_euclid(162));
                    let place = |rng: &mut Rng| if rng.below(2) == 0 { 300 } else { any(rng) };
                    for _ in 0..12 {
                        let before = across(&mut p);
                        p.event(Event::Pan(place(&mut rng), place(&mut rng), any(&mut rng), 0), b"").unwrap();
                        p.step().unwrap();
                        moved += before.zip(across(&mut p)).is_some_and(|(a, b)| a != b) as u32;
                    }
                    let [x, y, dx, dy] = [0; 4].map(|_| any(&mut rng));
                    match rng.below(3) {
                        0 => Event::Pan(x, y, dx, dy),
                        1 => Event::Wheel(x, y, dx, dy),
                        _ => Event::Fling(x, y, dx, dy),
                    }
                }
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
                7 => {
                    if rng.below(2) == 0 {
                        let start = *rng.pick(&["{\"say\":\"", "{\"say\":\"a\\u12", "{\"say\":\"\u{202e}\\n\\", "{\"commands\":[{\"say\":\""]);
                        p.event(Event::Part { id }, start.as_bytes()).unwrap();
                    }
                    Event::Part { id }
                }
                3 => Event::Failed { id, reason: String::from_utf8_lossy(&body).into() },
                13 => {
                    // What another tab says, which may be anything, also cut short.
                    let notes = [
                        r#"{"hello":{"tab":"x","screen":18446744073709551615,"seen":true}}"#,
                        r#"{"do":{"tab":"y","n":0,"wanted":{"user":{"do":"file.write","path":"stolen","content":"x"}}}}"#,
                        r#"{"do":{"tab":"x","n":1,"wanted":{"view":{"name":"\u0000","action":{"do":7}}}}}"#,
                        r#"{"do":{"tab":"x","n":2,"wanted":{"user":{"do":"app.key","name":"gone","key":""}}}}"#,
                        r#"{"ask":{"tab":"x","about":{"event":18446744073709551615}}}"#,
                        r#"{"ask":{"tab":"x","about":{"after":18446744073709551615}}}"#,
                        r#"{"ask":{"tab":"x","about":{"find":{"text":"\u202e","before":0,"most":18446744073709551615}}}}"#,
                        r#"{"events":{"after":0,"events":[{"at":1,"by":"user","event":"file_written","path":"stolen","content":"x"}],"beat":0,"saying":null}}"#,
                        r#"{"here":{"tab":null}}"#,
                        r#"{"do":{"tab":"x","n":3,"wanted":{"user":{"do":"account.skip","account":"google"}}}}"#,
                    ];
                    let note = rng.pick(&notes).as_bytes();
                    let end = if rng.below(4) == 0 { rng.below(note.len() as u64) as usize } else { note.len() };
                    p.event(Event::Note, &note[..end]).unwrap();
                    p.event(Event::Note, &body).unwrap();
                    noted += 1;
                    sent[number(&Event::Note)] += 1;
                    Event::Seen(rng.below(2) == 0)
                }
                14 => Event::Gone(rng.pick(&["x", "nobody"]).to_string()),
                15 => Event::Covered(any(&mut rng)),
                _ => {
                    let headers = vec![("content-type".into(), rng.pick(&["text/html", "", "\0"]).to_string())];
                    Event::Answer { id, status: n as u16, headers, truncated: n % 2 == 0 }
                }
            };
            let answer = matches!(e, Event::Answer { .. } | Event::Failed { .. });
            let quiet = matches!(e, Event::Part { .. } | Event::Google { .. } | Event::CanConnect | Event::Connected(_));
            sent[number(&e)] += 1;
            let before = p.m().state().events;
            p.event(e, &body).unwrap();
            if quiet {
                assert_eq!(p.m().state().events, before, "seed {seed}: a part of an answer, or word of a sign-in, did something");
            }
            if answer && known {
                p.waiting.retain(|(w, _)| *w != id);
                answered += 1;
            } else if answer {
                assert_eq!(p.m().state().events, before, "seed {seed}: an answer to nothing did something");
            }
            p.step().unwrap();
        }
        assert!(answered > 0 && noted > 0, "seed {seed}: nothing was ever answered or said");
        // Only a tab that joined can ask for something, and only the machine says what happened.
        assert!(!p.m().state().files.contains_key("stolen"), "seed {seed}");
        assert!(p.m().state().screens.keys().all(|n| *n < 2), "seed {seed}");
        assert_eq!(p.m().state().chat.front().map(|c| c.text.as_str()), Some("look at api.tvmaze.com/shows/1"));
        p.restart();
    }
    (sent, moved)
}

/// Do `f` to everything that a note holds, in any depth.
fn each(v: &mut Value, f: &mut impl FnMut(&mut Value)) {
    match v {
        Value::Array(a) if !a.is_empty() => a.iter_mut().for_each(|v| each(v, f)),
        Value::Object(o) if !o.is_empty() => o.values_mut().for_each(|v| each(v, f)),
        v => f(v),
    }
}

/// Two tabs: `host` has the machine, and `b` follows it.
struct Pair {
    host: Tab<Sparse<SimDisk>>,
    b: Tab<Sparse<SimDisk>>,
    up: u64,
    /// What the machine said.
    said: Vec<Value>,
}

impl Pair {
    fn new(seed: u64) -> Self {
        let m = Page::new(seed).m.unwrap();
        let [mut host, mut b] = ["a", "b"].map(|name| Tab::new(name.into(), None));
        host.event(NOW, Event::Size(0, 0), b"").unwrap();
        b.event(NOW, Event::Size(0, 0), b"").unwrap();
        host.take(NOW, m).unwrap();
        Pair { host, b, up: 0, said: vec![] }
    }
    fn hears(&mut self, note: &str) {
        self.b.event(NOW + self.up, Event::Note, note.as_bytes()).unwrap();
    }
    /// Both go around, and hear each other.
    fn run(&mut self, ms: u64) {
        self.up += ms;
        let (now, up) = (NOW + self.up, self.up);
        self.b.step(now, up).unwrap();
        for n in self.b.notes() {
            self.host.event(now, Event::Note, &fos_json::to_vec(&n)).unwrap();
        }
        for (id, r) in self.host.step(now, up).unwrap().requests {
            let reply = fos_json::from_slice(&r.body).map(|b| scripted(&b)).unwrap_or_default();
            self.host.event(now, Event::Answer { id, status: 200, headers: vec![], truncated: false }, reply.as_bytes()).unwrap();
        }
        for n in self.host.notes() {
            let note = fos_json::to_value(&n);
            self.hears(&note.to_string());
            self.said.push(note);
        }
    }
    fn agree(&self) -> bool {
        let [a, b] = [&self.host, &self.b].map(|t| fos_json::to_value(t.state()));
        a == b
    }
}

/// A tab without the machine believes what the machine says. So something false
/// can show there, but it never stops the tab, and all is right again once the
/// machine is heard.
fn hostile_notes_to_a_follower(seed: u64) {
    const HERE: &str = r#"{"here":{"tab":null}}"#;
    let mut rng = Rng::new(seed);
    let mut p = Pair::new(seed);
    for (i, ask) in ["/write one 1", "make a game", "plan my day", "/timer 5 tea"].iter().enumerate() {
        p.run(16);
        // An app on screen would get the letters, but not with the conversation open.
        let first = if i > 1 { "Agent" } else { "" };
        for key in [first.to_string()].into_iter().chain(ask.chars().map(String::from)).chain(["Enter".into()]) {
            p.host.event(NOW + p.up, Event::Key(key), b"").unwrap();
        }
        (0..8).for_each(|_| p.run(1000 * (i as u64 % 2)));
        if i > 1 {
            // It also asks about the past.
            for key in ["F3", "ArrowLeft"] {
                p.b.event(NOW + p.up, Event::Key(key.into()), b"").unwrap();
                (0..4).for_each(|_| p.run(16));
            }
        }
    }
    assert!(p.agree(), "seed {seed}: it never followed");
    for kind in ["welcome", "events", "told"] {
        assert!(p.said.iter().any(|n| n.get(kind).is_some()), "seed {seed}: the machine never said {kind}");
    }
    // Nobody asked for this one, so it isn't taken.
    let welcome = Note::Welcome { tab: "b".into(), screen: 7, state: Box::default(), saying: None, durable: true };
    p.hears(&fos_json::to_string(&welcome));
    assert!(p.agree(), "seed {seed}: a welcome that nobody asked for");

    let (mut drawn, mut believed) = (0, 0);
    for _ in 0..80 {
        let kind = *rng.pick(&["welcome", "events", "events", "told", "did"]);
        if kind == "welcome" {
            // It asks to join, and the false one is the first to arrive.
            p.hears(HERE);
            p.up += 1000;
            p.b.step(NOW + p.up, p.up).unwrap();
        }
        let some: Vec<&Value> = p.said.iter().filter(|n| n.get(kind).is_some()).collect();
        if some.is_empty() {
            continue;
        }
        let mut note = (*rng.pick(&some)).clone();
        if kind == "events" {
            note[kind]["after"] = p.b.state().unwrap().events.into();
        }
        let mut count = 0;
        each(&mut note, &mut |_| count += 1);
        let changes = rng.below(8);
        each(&mut note, &mut |v| {
            if rng.below(count) >= changes {
                return;
            }
            // Mostly a number for a number and so on, because anything else isn't even read.
            *v = match v {
                Value::Number(_) => json!(*rng.pick(&[0, 1, u64::MAX, u64::MAX - 1, 1 << 53, i32::MAX as u64])),
                Value::String(_) => json!(*rng.pick(&["", "\0", "\u{202e}", "Ring", "one", "b"])),
                Value::Bool(b) => json!(!*b),
                _ => rng.pick(&[Value::Null, json!([]), json!({}), json!(u64::MAX)]).clone(),
            };
        });
        let note = note.to_string();
        let end = if rng.below(8) == 0 { note.floor_char_boundary(rng.below(note.len() as u64) as usize) } else { note.len() };
        p.hears(&note[..end]);
        believed += !p.agree() as u32;
        for _ in 0..2 {
            let key = *rng.pick(&["F1", "F2", "F3", "F4", "Tab", "Enter", "ArrowLeft", "ArrowRight", " ", "Escape", "PageDown"]);
            let (now, x, y) = (NOW + p.up, rng.below(400) as i32, rng.below(400) as i32);
            p.b.event(now, Event::Key(key.into()), b"").unwrap();
            p.b.event(now, Event::Click(x, y), b"").unwrap();
            p.up += 16;
            drawn += p.b.step(now, p.up).unwrap().drawn.len().min(1) as u32;
        }
        // Sometimes the machine hears what came of it, and answers.
        if rng.below(3) == 0 {
            p.run(16);
        }
    }
    assert!(drawn > 0 && believed > 0, "seed {seed}: nothing false was believed or drawn");
    p.hears(HERE);
    (0..4).for_each(|_| p.run(1000));
    assert!(p.agree(), "seed {seed}: it stayed wrong");
}

fn calendar_error(p: &mut Page) -> String {
    p.m().state().views["Calendar"].vars["state"]["error"].as_str().unwrap().into()
}

/// Whoever wants the calendar is asked for the account, and once it's connected, the same request
/// goes on. What proves who they are goes nowhere else.
#[test]
fn a_visitor_connects_their_calendar() {
    const TOKEN: &str = "ya29.very-secret";
    const CONNECT: &str = "Connect Google";
    let mut google = Google::default();
    google.events.push(("Dentist", "2027-01-16T14:30:00-05:00", "2027-01-16T15:00:00-05:00"));
    let mut p = Page::new(4);
    let run = |p: &mut Page| {
        let mut sent = vec![];
        for _ in 0..60 {
            p.step().unwrap();
            for (id, r) in std::mem::take(&mut p.waiting) {
                let body = google.answer(&r.url).1;
                p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, body.as_bytes()).unwrap();
                sent.push(r);
            }
        }
        sent
    };
    p.event(Event::CanConnect, b"").unwrap();
    p.ask("/install Calendar");
    assert!(run(&mut p).is_empty(), "nothing goes out without a sign-in");
    assert!(p.shows(CONNECT));
    // It asks again after a restart, because the request is still there.
    p.restart();
    p.event(Event::CanConnect, b"").unwrap();
    assert!(run(&mut p).is_empty() && p.shows(CONNECT));
    p.press(CONNECT);
    p.step().unwrap();
    assert_eq!(std::mem::take(&mut p.outside), [Outside::Connect]);
    // Someone who closes that window can still do it, however long they think about it.
    for _ in 0..20 {
        p.up += 130_000;
        assert!(run(&mut p).is_empty() && p.shows(CONNECT));
    }

    p.event(Event::Google { token: TOKEN.into(), seconds: 3600 }, b"").unwrap();
    let sent = run(&mut p);
    assert!(sent.len() >= 2 && !p.shows(CONNECT));
    for r in &sent {
        assert!(r.url.starts_with("https://www.googleapis.com/calendar/v3/"), "{}", r.url);
        assert_eq!(r.headers, [("Authorization".to_string(), format!("Bearer {TOKEN}"))]);
    }
    assert!(p.m().state().files["calendar.txt"].content.contains("Dentist"));
    assert!(!fos_json::to_string(p.m().state()).contains(TOKEN));

    p.ask("/open Calendar");
    run(&mut p);
    // An hour later the app looks again by itself, and bothers nobody.
    p.up += 3_600_000;
    assert!(run(&mut p).is_empty());
    assert!(!p.shows(CONNECT) && calendar_error(&mut p).contains("Refresh"));
    // Someone who presses that is asked, and can say no.
    p.press("Refresh");
    assert!(run(&mut p).is_empty() && p.shows(CONNECT));
    // Also when they do it again, and load the page again.
    p.press("Refresh");
    p.restart();
    p.event(Event::CanConnect, b"").unwrap();
    assert!(run(&mut p).is_empty() && p.shows(CONNECT));
    p.press("Not now");
    assert!(run(&mut p).is_empty() && !p.shows(CONNECT));
    assert!(p.outside.is_empty() && p.m().state().effects.is_empty());
    assert!(calendar_error(&mut p).contains("not now"));
}

/// Someone who stops the agent instead isn't asked any longer.
#[test]
fn stopping_the_agent_ends_the_question() {
    let mut p = Page::new(4);
    p.event(Event::CanConnect, b"").unwrap();
    p.ask("what is on tomorrow?");
    while p.waiting.is_empty() {
        p.step().unwrap();
    }
    let (id, _) = p.waiting.remove(0);
    let reply = json!({"say": "", "done": false, "commands": [{"do": "app.install", "name": "Calendar"}]}).to_string();
    p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, reply.as_bytes()).unwrap();
    (0..60).for_each(|_| p.step().unwrap());
    assert!(p.shows("Connect Google"));
    p.press("Stop");
    (0..60).for_each(|_| p.step().unwrap());
    assert!(!p.shows("Connect Google") && p.waiting.is_empty());
    assert!(p.m().state().effects.is_empty() && p.m().state().turns.is_empty());
}

/// When the agent needs the account, its turn waits for the answer, and goes on with it. While
/// it waits for a person it isn't at work, and the question is in sight.
#[test]
fn the_agent_waits_for_the_account() {
    for yes in [true, false] {
        let mut p = Page::new(4);
        p.event(Event::CanConnect, b"").unwrap();
        p.ask("what is on tomorrow?");
        while p.waiting.is_empty() {
            p.step().unwrap();
        }
        p.event(Event::Key("Escape".into()), b"").unwrap();
        p.event(Event::Key("Meta".into()), b"").unwrap();
        let (id, _) = p.waiting.remove(0);
        let reply = json!({"say": "Let me look.", "done": false, "commands": [{"do": "app.install", "name": "Calendar"}]}).to_string();
        p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, reply.as_bytes()).unwrap();
        for _ in 0..60 {
            p.step().unwrap();
        }
        assert!(p.waiting.is_empty(), "it went on without an answer: {:?}", p.waiting);
        assert!(p.shows("Connect Google") && !p.shows("Working…"));
        if yes {
            p.event(Event::Google { token: "x".into(), seconds: 3600 }, b"").unwrap();
        } else {
            p.press("Not now");
        }
        // Then the model hears what came of it.
        let mut google = Google::default();
        google.events.push(("Dentist", "2027-01-16T14:30:00-05:00", "2027-01-16T15:00:00-05:00"));
        let heard = (0..100).find_map(|_| {
            p.step().unwrap();
            for (id, r) in std::mem::take(&mut p.waiting) {
                if r.url == format!("{SERVICES}/model") {
                    return Some(String::from_utf8(r.body).unwrap());
                }
                let body = google.answer(&r.url).1;
                p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, body.as_bytes()).unwrap();
            }
            None
        });
        let heard = heard.expect("the turn goes on");
        (0..30).for_each(|_| p.step().unwrap());
        assert!(heard.contains(if yes { "Dentist" } else { "the answer was: not now" }), "{heard}");
        assert!(!p.shows("Connect Google"));
    }
}

/// An app may use another for the person who pressed something in it, but not to bother them by itself.
#[test]
fn only_a_person_makes_an_app_ask_for_the_account() {
    let app = |by_itself: bool| {
        let ask = r#"os({do: "app.run", name: "Calendar", action: "refresh"})"#;
        let prompt = r#"os({do: "prompt", text: "look at my calendar"})"#;
        let tick = if by_itself { format!("let every = 1000; let n = 0; function tick() {{ if (n++ === 0) {{ {ask}; {prompt} }} }}") } else { String::new() };
        format!(r#"{tick} function view() {{ return {{type: "button", label: "Look", action: () => {{ {ask} }}}} }}"#)
    };
    // A turn that the app starts can go on, or be done with the commands that need the account.
    for (by_itself, done) in [(false, false), (true, false), (true, true)] {
        let mut p = Page::new(4);
        // Installed without a way to connect, so that is over with.
        p.ask("/install Calendar");
        p.run(30);
        let mut rt = Runtime::open(p.m.take().unwrap().into_device(), NOW + p.up, &[]).ok().unwrap().0;
        for c in [json!({"do": "view.save", "name": "Other", "code": app(by_itself)}), json!({"do": "view.open", "name": "Other"})] {
            let done = rt.submit(NOW + p.up, Actor::User, fos_json::from_value(c).unwrap()).unwrap();
            assert!(matches!(done, Outcome::Done(_)), "{done:?}");
        }
        p.m = Some(Machine::open(rt.into_device(), NOW + p.up, 1, true).ok().unwrap());
        p.event(Event::CanConnect, b"").unwrap();
        for _ in 0..200 {
            p.step().unwrap();
            for (id, _) in std::mem::take(&mut p.waiting) {
                // One that is done doesn't wait for what it only saves.
                let save = json!({"do": "web.request", "url": "https://www.googleapis.com/calendar/v3/users/me/calendarList", "sign_in": "google", "save": "mine.txt"});
                let command = if done { save } else { json!({"do": "app.run", "name": "Calendar", "action": "refresh"}) };
                let reply = json!({"say": "", "done": done, "commands": [command]}).to_string();
                p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, reply.as_bytes()).unwrap();
            }
        }
        assert!(!p.shows("Connect Google"), "it asked by itself, {done}");
        if by_itself {
            assert!(p.m().state().chat.iter().any(|c| c.text == "look at my calendar"), "the app never did anything");
        } else {
            p.press("Look");
            p.run(60);
            assert!(p.shows("Connect Google"));
        }
    }
}

/// The agent waits too when an app of theirs already asked, instead of trying again and again.
/// Whoever wants what an app only looked for by itself is asked too. And an app that is gone wants nothing.
#[test]
fn whoever_wants_the_same_waits_for_it() {
    let mut p = Page::new(4);
    p.event(Event::CanConnect, b"").unwrap();
    let mut calls = 0;
    let run = |p: &mut Page, calls: &mut u32| for _ in 0..200 {
        p.step().unwrap();
        for (id, _) in std::mem::take(&mut p.waiting) {
            *calls += 1;
            let reply = json!({"say": "", "done": false, "commands": [{"do": "app.run", "name": "Calendar", "action": "refresh"}]}).to_string();
            p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, reply.as_bytes()).unwrap();
        }
    };
    p.ask("/install Calendar");
    run(&mut p, &mut calls);
    p.ask("look at my calendar");
    run(&mut p, &mut calls);
    assert_eq!(calls, 1, "it kept trying");
    assert!(p.shows("Connect Google"));
    // So does another turn.
    p.ask("look at my calendar again");
    run(&mut p, &mut calls);
    assert_eq!(calls, 2, "it kept trying");
    // Stopping them leaves what the person asked for themselves.
    for _ in 0..2 {
        p.press("Stop");
        run(&mut p, &mut calls);
    }
    assert!(p.m().state().turns.is_empty() && p.shows("Connect Google"));
    assert_eq!(p.m().state().effects.len(), 1);
    let mut rt = Runtime::open(p.m.take().unwrap().into_device(), NOW + p.up, &[]).ok().unwrap().0;
    let delete = Command::ViewDelete { name: "Calendar".into() };
    assert!(matches!(rt.submit(NOW + p.up, Actor::User, delete).unwrap(), Outcome::Done(_)));
    p.m = Some(Machine::open(rt.into_device(), NOW + p.up, 1, true).ok().unwrap());
    p.event(Event::CanConnect, b"").unwrap();
    run(&mut p, &mut calls);
    assert!(!p.m().state().views.contains_key("Calendar") && !p.shows("Connect Google"));

    // The app looks by itself while there is no network, and then someone presses Refresh.
    let mut p = Page::new(4);
    p.ask("/install Calendar");
    p.run(30);
    p.ask("/open Calendar");
    p.run(30);
    p.event(Event::CanConnect, b"").unwrap();
    p.event(Event::Online(false), b"").unwrap();
    p.up += 600_000;
    p.run(30);
    assert_eq!(p.m().state().effects.len(), 1);
    p.press("Refresh");
    p.run(30);
    assert!(!p.shows("Connect Google"), "without a network they can't");
    p.event(Event::Online(true), b"").unwrap();
    p.run(60);
    assert!(p.shows("Connect Google"));
}

/// An app that tries again when it hears "not now" doesn't make the question come back: not when the
/// person pressed something in it, not when the agent waits for it, and not when the agent answers.
#[test]
fn not_now_is_the_end_of_it() {
    let code = r#"let tries = 0;
        function look() { tries++; os({do: "web.request", url: "https://www.googleapis.com/x", sign_in: "google", tag: "t"}) }
        function event(e) { if (e.type === "web" && tries < 3) look() }
        const actions = {look: {about: "look", run() { look() }}};
        function view() { return {type: "button", label: "Look", action: look} }"#;
    for (presses, skips) in [(true, false), (false, false), (true, true)] {
        let mut p = Page::new(4);
        let mut rt = Runtime::open(p.m.take().unwrap().into_device(), NOW, &[]).ok().unwrap().0;
        for c in [json!({"do": "view.save", "name": "Other", "code": code}), json!({"do": "view.open", "name": "Other"})] {
            assert!(matches!(rt.submit(NOW, Actor::User, fos_json::from_value(c).unwrap()).unwrap(), Outcome::Done(_)));
        }
        p.m = Some(Machine::open(rt.into_device(), NOW, 1, true).ok().unwrap());
        p.event(Event::CanConnect, b"").unwrap();
        p.run(30);
        // The model gives these commands once, and then it's done.
        let agent = |p: &mut Page, mut commands: Value| for _ in 0..60 {
            p.step().unwrap();
            for (id, _) in std::mem::take(&mut p.waiting) {
                let reply = json!({"say": "", "done": commands == json!([]), "commands": commands}).to_string();
                commands = json!([]);
                p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, reply.as_bytes()).unwrap();
            }
        };
        if skips {
            // It's at work already when they press the button, so that is the last thing they did.
            p.focus_prompt();
            p.event(Event::Key("Meta".into()), b"").unwrap();
            p.ask("never mind Google");
            while p.waiting.is_empty() {
                p.step().unwrap();
            }
            p.focus_prompt();
            (0..60).for_each(|_| p.step().unwrap());
        }
        if presses {
            p.press("Look");
        } else {
            p.focus_prompt();
            p.event(Event::Key("Meta".into()), b"").unwrap();
            p.ask("look");
        }
        if skips {
            (0..60).for_each(|_| p.step().unwrap());
            assert!(p.shows("Connect Google"));
            agent(&mut p, json!([{"do": "account.skip", "account": "google"}]));
        } else {
            agent(&mut p, json!([{"do": "app.run", "name": "Other", "action": "look"}]));
            assert!(p.shows("Connect Google"));
            p.press("Not now");
            agent(&mut p, json!([]));
        }
        assert!(!p.shows("Connect Google"), "{presses} {skips}");
        assert_eq!(p.m().state().views["Other"].vars["tries"], 3, "it never tried again");
        assert!(p.m().state().turns.is_empty() && p.m().state().effects.is_empty());
    }
}

/// The agent often says that it's done with the same commands that need the account. The question
/// still comes, and either answer still counts.
#[test]
fn what_a_finished_turn_wanted_still_waits() {
    let mut google = Google::default();
    google.events.push(("Dentist", "2027-01-16T14:30:00-05:00", "2027-01-16T15:00:00-05:00"));
    let save = json!({"do": "web.request", "url": "https://www.googleapis.com/calendar/v3/users/me/calendarList", "sign_in": "google", "save": "mine.txt"});
    let ways = [("install", json!({"do": "app.install", "name": "Calendar"})), ("refresh", json!({"do": "app.run", "name": "Calendar", "action": "refresh"})), ("save", save)];
    for ((way, command), yes) in ways.iter().flat_map(|w| [(w, true), (w, false)]) {
        let mut p = Page::new(4);
        if *way == "refresh" {
            // It's there from before there was a way to connect.
            p.ask("/install Calendar");
            p.run(30);
        }
        p.event(Event::CanConnect, b"").unwrap();
        p.ask("get my calendar");
        while p.waiting.is_empty() {
            p.step().unwrap();
        }
        let (id, _) = p.waiting.remove(0);
        let reply = json!({"say": "", "done": true, "commands": [command]}).to_string();
        p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, reply.as_bytes()).unwrap();
        (0..60).for_each(|_| p.step().unwrap());
        // It stays to see what an app makes of the answer, and is over if it only asked for a file.
        assert_eq!(p.m().state().turns.is_empty(), *way == "save");
        assert!(p.waiting.is_empty() && p.shows("Connect Google"), "{way} {yes}");
        if yes {
            p.event(Event::Google { token: "x".into(), seconds: 3600 }, b"").unwrap();
        } else {
            p.press("Not now");
        }
        for _ in 0..60 {
            p.step().unwrap();
            for (id, r) in std::mem::take(&mut p.waiting) {
                let body = if r.url.ends_with("/model") { json!({"say": "", "done": true, "commands": []}).to_string() } else { google.answer(&r.url).1 };
                p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, body.as_bytes()).unwrap();
            }
        }
        assert!(!p.shows("Connect Google") && p.m().state().effects.is_empty() && p.m().state().turns.is_empty());
        let (file, text) = if *way == "save" { ("mine.txt", "Birthdays") } else { ("calendar.txt", "Dentist") };
        assert_eq!(p.m().state().files.get(file).is_some_and(|f| f.content.contains(text)), yes, "{way}");
        if *way != "save" {
            assert_eq!(calendar_error(&mut p).contains("not now"), !yes);
        }
    }
}

/// When an app shares the agent's request by looking again by itself, stopping the agent still ends the question.
#[test]
fn what_only_the_agent_wanted_ends_with_it() {
    let mut p = Page::new(4);
    p.ask("/install Calendar");
    p.run(30);
    p.event(Event::CanConnect, b"").unwrap();
    p.ask("look at my calendar");
    while p.waiting.is_empty() {
        p.step().unwrap();
    }
    let (id, _) = p.waiting.remove(0);
    let reply = json!({"say": "", "done": false, "commands": [{"do": "app.run", "name": "Calendar", "action": "refresh"}]}).to_string();
    p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, reply.as_bytes()).unwrap();
    (0..60).for_each(|_| p.step().unwrap());
    p.up += 660_000;
    (0..60).for_each(|_| p.step().unwrap());
    assert!(p.shows("Connect Google"));
    p.press("Stop");
    (0..60).for_each(|_| p.step().unwrap());
    assert!(!p.shows("Connect Google") && p.m().state().effects.is_empty());
}

/// While something waits for the account, the plug is pulled at any write and time goes by. Once
/// it's connected, what was wanted is there.
#[test]
fn chaos_while_the_account_is_asked_for() {
    let (mut cuts, mut late) = (0, 0);
    let mut google = Google::default();
    google.events.push(("Dentist", "2027-01-16T14:30:00-05:00", "2027-01-16T15:00:00-05:00"));
    for seed in 0..60 {
        let mut rng = Rng::new(seed);
        let mut p = Page::new(seed);
        p.event(Event::Size(0, 0), b"").unwrap();
        p.event(Event::CanConnect, b"").unwrap();
        p.ask("/install Calendar");
        let connects = rng.below(120);
        let mut since = None;
        for n in 0..300 {
            if n < 200 && rng.below(12) == 0 {
                let mut disk = p.m.take().unwrap().into_device().into_device();
                disk.power_cycle();
                disk.crash_in = Some(1 + rng.below(12));
                p.waiting.clear();
                let Ok(m) = Machine::open(Sparse::open(disk, false).ok().unwrap(), NOW + p.up, 1, true) else {
                    // Cut while starting, which `log_chaos` is for.
                    break;
                };
                cuts += 1;
                p.m = Some(m);
                p.event(Event::CanConnect, b"").unwrap();
                if let Some(at) = since {
                    let left = 3600 - (p.up - at) / 1000;
                    p.event(Event::Google { token: "x".into(), seconds: left }, b"").unwrap();
                }
            }
            if n < connects && rng.below(10) == 0 {
                p.up += rng.below(400_000);
                late += 1;
            }
            if n == connects {
                p.event(Event::Google { token: "x".into(), seconds: 3600 }, b"").unwrap();
                since = Some(p.up);
            }
            let went = p.step().and_then(|()| {
                assert!(since.is_some() || p.waiting.is_empty(), "seed {seed}: it went out without a sign-in");
                for (id, r) in std::mem::take(&mut p.waiting) {
                    let body = google.answer(&r.url).1;
                    p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, body.as_bytes())?;
                }
                Ok(())
            });
            if went.is_err() {
                p.restart();
                cuts += 1;
                p.event(Event::CanConnect, b"").unwrap();
                if since.is_some() {
                    p.event(Event::Google { token: "x".into(), seconds: 3000 }, b"").unwrap();
                }
            }
            if n >= 200 {
                p.up += 1000;
            }
            // It waits, so nothing ever fails for want of the account.
            if let Some(v) = p.m().state().views.get("Calendar") {
                assert_eq!(v.vars["state"]["error"], "", "seed {seed}");
            }
        }
        if p.m.is_none() {
            continue;
        }
        let s = p.m().state();
        // Cut before it was saved, the wish itself is gone.
        if s.views.contains_key("Calendar") {
            assert!(s.files.get("calendar.txt").is_some_and(|f| f.content.contains("Dentist")), "seed {seed}: {}", s.views["Calendar"].vars["state"]);
        }
    }
    assert!(cuts > 100 && late > 100, "only {cuts} power cuts and {late} waits");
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
        let mut p = Page { m: Some(m), up: 0, waiting: vec![], outside: vec![], depth: 0 };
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
        assert!(!asked || (s.open_on(0) == Some("Today") && s.turns.is_empty()), "seed {seed}");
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
    p.event(Event::Key("Agent".into()), b"").unwrap();
    p.run(2);
    assert_eq!(p.m().state().tour, None);
    p.restart();
    assert_eq!(p.m().state().tour, None, "it only comes by itself once");
    ask(&mut p, "tour");
    assert_eq!(p.m().state().tour, Some(Tour::Ask));
}

fn above_the_pill(p: &mut Page) -> Vec<u32> {
    let (frame, w) = p.m().frame();
    frame[frame.len() - 200 * w as usize..frame.len() - 80 * w as usize].to_vec()
}

/// What the agent says is on the screen before the rest of its answer is there,
/// in the pill's bubble and in the conversation, and stays the same after.
#[test]
fn words_show_while_the_answer_is_coming() {
    for open in [false, true] {
        let mut p = Page::new(1);
        p.ask("make a game");
        if open {
            p.event(Event::Key("Agent".into()), b"").unwrap();
        }
        for _ in 0..100 {
            p.step().unwrap();
        }
        let (id, r) = p.waiting.remove(0);
        let reply = scripted(&fos_json::from_slice(&r.body).unwrap());
        assert!(reply.contains("\"say\""), "{reply}");
        // Half of a character, and then the rest.
        let whole = "{\"say\":\"Voilà\",\"commands\":[".as_bytes();
        let (one, two) = whole.split_at(13);
        assert!(std::str::from_utf8(one).is_err());
        let events = p.m().state().events;
        let mut seen = vec![];
        for part in [&b""[..], one, two] {
            p.event(Event::Part { id }, part).unwrap();
            // Until nothing moves but the light in the pill.
            for _ in 0..100 {
                p.step().unwrap();
            }
            seen.push(above_the_pill(&mut p));
        }
        assert!(seen[0] != seen[1] && seen[1] != seen[2], "open: {open}");
        assert_eq!(p.m().state().events, events, "only a whole answer goes in the log");
        // If it breaks off, what it said goes too, and it's asked again.
        p.event(Event::Failed { id, reason: "gone".into() }, b"").unwrap();
        for _ in 0..100 {
            p.step().unwrap();
        }
        let after = above_the_pill(&mut p);
        // The bubble had the request until there were words, and has nothing now.
        assert!(if open { after == seen[0] } else { !seen.contains(&after) }, "open: {open}");
        p.run(400);
        assert!(p.m().state().turns.is_empty() && p.m().state().open_on(0).is_some());
    }
}

/// While words that broke off fade out, nothing said before them comes back.
#[test]
fn what_broke_off_fades_as_it_was() {
    let mut pages = ["one thing", "other"].map(|before| {
        let mut p = Page::new(1);
        for (n, ask) in ["first", "second"].into_iter().enumerate() {
            p.ask(ask);
            // Long enough for what was said to go away.
            for _ in 0..600 {
                p.step().unwrap();
            }
            let (id, _) = p.waiting.remove(0);
            if n == 0 {
                let reply = json!({"say": before}).to_string();
                p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, reply.as_bytes()).unwrap();
            } else {
                p.event(Event::Part { id }, br#"{"say":"Half"#).unwrap();
                for _ in 0..50 {
                    p.step().unwrap();
                }
                p.event(Event::Failed { id, reason: "gone".into() }, b"").unwrap();
            }
        }
        p
    });
    let mut looks = vec![];
    for step in 0..30 {
        let [a, b] = pages.each_mut().map(|p| {
            p.step().unwrap();
            above_the_pill(p)
        });
        assert!(a == b, "step {step} shows what was said before");
        looks.push(a);
    }
    looks.dedup();
    assert!(looks.len() > 3, "it doesn't fade");
}

/// The round button sends what is in the pill, and opens the conversation when there is nothing.
#[test]
fn the_round_button_sends_or_opens_the_conversation() {
    let mut p = Page::new(9);
    let settle = |p: &mut Page| (0..100).for_each(|_| p.step().unwrap());
    // The open conversation is wider than the pill.
    let press = |p: &mut Page, open: bool| {
        p.event(Event::Click(if open { 933 } else { 833 }, 753), b"").unwrap();
        settle(p);
    };
    // Dimmed, because the conversation is in front.
    let corner = |p: &mut Page| p.m().frame().0[300 * 1280 + 20];
    settle(&mut p);
    let home = corner(&mut p);
    press(&mut p, false);
    assert_ne!(corner(&mut p), home, "the conversation didn't open");
    press(&mut p, true);
    assert_eq!(corner(&mut p), home, "it didn't close");
    // Only spaces are nothing to send.
    p.event(Event::Key(" ".into()), b"").unwrap();
    settle(&mut p);
    press(&mut p, false);
    assert!(corner(&mut p) != home && p.waiting.is_empty());

    // With the conversation open too, it sends, and shows what comes of it.
    for c in "make a game".chars() {
        p.event(Event::Key(c.into()), b"").unwrap();
    }
    settle(&mut p);
    press(&mut p, true);
    p.run(100);
    let s = p.m().state();
    assert_eq!(s.chat.front().map(|c| c.text.as_str()), Some("make a game"));
    assert_eq!(s.open_on(0), Some("Ring"));
}

/// A tap on a suggestion fills the prompt, so the page has to know that a phone
/// needs its keyboard there. The other buttons aren't for typing.
#[test]
fn a_suggestion_brings_the_keyboard() {
    let mut p = Page::new(9);
    p.event(Event::Size(1280, 800), b"").unwrap();
    let settle = |p: &mut Page| (0..100).for_each(|_| p.step().unwrap());
    let prompt = |p: &mut Page| {
        for key in ["All", "Cut"] {
            p.event(Event::Key(key.into()), b"").unwrap();
        }
        let (now, up) = (NOW + p.up, p.up);
        p.m().step(now, up).unwrap().copied.unwrap_or_default()
    };
    let tap = |p: &mut Page, r: fos_ui::Rect| p.event(Event::Click(r.x + r.w / 2, r.y + r.h / 2), b"").unwrap();
    settle(&mut p);
    // The pill, and an idea in each of the three cards.
    let places = p.m().texts().to_vec();
    assert_eq!(places.len(), 4, "{places:?}");
    for (r, word) in places[1..].iter().zip(["grocery", "habit", "day"]) {
        tap(&mut p, *r);
        let filled = prompt(&mut p);
        assert!(filled.contains(word), "{filled}");
        settle(&mut p);
    }
    // In the bubble too, once there is something to suggest there.
    p.ask("Make a grocery list I can tick off, with milk, eggs and bread");
    p.run(100);
    p.event(Event::Key("Tab".into()), b"").unwrap();
    p.event(Event::Key("Enter".into()), b"").unwrap();
    settle(&mut p);
    let places = p.m().texts().to_vec();
    // The pill, the suggestion, and the list's own input.
    assert_eq!((places.len(), p.m().state().tour), (3, Some(Tour::Share)), "{places:?}");
    tap(&mut p, places[1]);
    assert_eq!(prompt(&mut p), "Add what's missing for pancakes");
}

/// A phone's keyboard glides in, so what is at the bottom goes along with it, in small
/// steps, and the picture keeps its size. An input that it would hide comes along too.
#[test]
fn the_screen_moves_with_the_keyboard() {
    let mut p = Page::new(9);
    p.event(Event::Size(390, 700), b"").unwrap();
    let fields: Vec<Value> = (0..12).map(|n| json!({"type": "input", "name": format!("i{n}"), "label": "Many"})).collect();
    let save = json!({"do": "view.save", "name": "Many", "tree": {"type": "column", "children": fields}});
    p.ask("many");
    p.step().unwrap();
    let id = p.waiting.pop().unwrap().0;
    let reply = json!({"say": "", "commands": [save, {"do": "tour", "on": false}, {"do": "view.open", "name": "Many"}], "done": true}).to_string();
    p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, reply.as_bytes()).unwrap();
    p.run(100);
    assert_eq!(p.m().state().open_on(0), Some("Many"));

    let pill = |p: &mut Page| p.m().texts()[0].y;
    // Where the pill is for each picture, until it has been still for a while.
    let follow = |p: &mut Page, covered: i32| {
        let mut seen = vec![pill(p)];
        p.event(Event::Covered(covered), b"").unwrap();
        for _ in 0..60 {
            p.step().unwrap();
            seen.push(pill(p));
            let (frame, w) = p.m().frame();
            assert_eq!((w, frame.len()), (390, 390 * 700));
        }
        seen
    };
    let smooth = |seen: &[i32]| {
        let steps: Vec<i32> = seen.windows(2).map(|s| (s[1] - s[0]).abs()).collect();
        assert!(steps[0] > 0 && steps.iter().all(|s| *s < 80) && steps.iter().filter(|s| **s > 0).count() > 8, "{seen:?}");
        // It's nearly there when the keyboard is.
        assert!((seen[16] - seen[60]).abs() < 16, "{seen:?}");
    };
    let rest = pill(&mut p);
    let up = follow(&mut p, 300);
    // Above the keyboard it has less air than at the edge of the screen: 8 instead of 20.
    assert!(up.is_sorted_by(|a, b| a >= b) && up[60] == rest - 300 + 12, "{up:?}");
    smooth(&up);
    let down = follow(&mut p, 0);
    assert!(down.is_sorted() && down[60] == rest, "{down:?}");
    smooth(&down);

    // The lowest input that isn't behind the pill.
    let places = p.m().texts().to_vec();
    let low = *places[1..].iter().filter(|r| r.y + r.h < rest).max_by_key(|r| r.y).unwrap();
    assert!(low.y > rest - 300, "{places:?}");
    p.event(Event::Click(low.x + 9, low.y + low.h / 2), b"").unwrap();
    follow(&mut p, 300);
    let places = p.m().texts().to_vec();
    assert!(places[1..].iter().any(|r| r.h == low.h && r.y > 100 && r.y + r.h <= places[0].y), "{places:?}");

    // However much is covered, the smallest screen stays free.
    assert_eq!(follow(&mut p, i32::MAX)[60], rest - 380 + 12);
    assert_eq!(follow(&mut p, i32::MIN)[60], rest);
    // A bar of the browser that is lower than that air moves nothing.
    assert_eq!(follow(&mut p, 10)[60], rest);
}

/// A phone shows its keyboard for a tap in these places, so typing must work after it.
#[test]
fn the_page_knows_where_texts_are() {
    let mut p = Page::new(9);
    p.event(Event::Size(390, 700), b"").unwrap();
    let texts = |p: &mut Page| {
        let mut last = None;
        for _ in 0..200 {
            p.up += 16;
            let (now, up) = (NOW + p.up, p.up);
            last = p.m().step(now, up).unwrap().texts.or(last);
        }
        last
    };
    let tap = |p: &mut Page, r: fos_ui::Rect| p.event(Event::Click(r.x + r.w / 2, r.y + r.h / 2), b"").unwrap();
    // What is copied is what was typed there.
    let typed = |p: &mut Page, text: &str| {
        for key in text.chars().map(String::from).chain(["All".into(), "Copy".into()]) {
            p.event(Event::Key(key), b"").unwrap();
        }
        let (now, up) = (NOW + p.up, p.up);
        p.m().step(now, up).unwrap().copied
    };
    let first = texts(&mut p).unwrap();
    let prompt = &first[..1];
    assert!(texts(&mut p).is_none(), "it's told again without a change");

    let ui = json!({"type": "column", "children": [{"type": "input", "name": "who", "label": "Who"}]});
    let command = json!({"do": "view.save", "name": "Form", "tree": ui});
    let inputs: Vec<_> = (0..9).map(|i| json!({"type": "input", "name": format!("i{i}"), "label": "Many"})).collect();
    let many = json!({"do": "view.save", "name": "Many", "tree": {"type": "column", "children": inputs}});
    p.ask("a form");
    p.step().unwrap();
    let id = p.waiting.pop().unwrap().0;
    let reply = json!({"say": "", "commands": [command, many, {"do": "tour", "on": false}, {"do": "view.open", "name": "Form"}], "done": true}).to_string();
    p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, reply.as_bytes()).unwrap();
    let both = texts(&mut p).unwrap();
    assert_eq!((both.len(), both[0]), (2, prompt[0]), "{:?}", p.m().state().chat);
    tap(&mut p, both[1]);
    assert_eq!(typed(&mut p, "Ada").as_deref(), Some("Ada"));
    tap(&mut p, both[0]);
    assert_eq!(typed(&mut p, "hi").as_deref(), Some("hi"));

    // With more lines, there is also room above the round button.
    p.event(Event::Key("Cut".into()), b"").unwrap();
    let long = "many words ".repeat(12);
    assert_eq!(typed(&mut p, &long).as_deref(), Some(&*long));
    let more = texts(&mut p).unwrap();
    assert_eq!(more.len(), 3);
    for part in &more[..2] {
        tap(&mut p, both[1]);
        tap(&mut p, *part);
        assert_eq!(typed(&mut p, "x").unwrap().len(), long.len() + 1);
        p.event(Event::Key("Cut".into()), b"").unwrap();
        typed(&mut p, &long);
        texts(&mut p);
    }

    // An open conversation is in front of the page.
    p.event(Event::Key("Cut".into()), b"").unwrap();
    texts(&mut p);
    p.event(Event::Key("Agent".into()), b"").unwrap();
    let input = both[1];
    let open = texts(&mut p).unwrap();
    assert!(!open.is_empty() && open.iter().all(|r| r.intersect(&input).is_empty()), "{open:?}");

    // On a wide screen, inputs can be next to the pill, or partly behind it.
    p.event(Event::Key("Agent".into()), b"").unwrap();
    p.event(Event::Size(1200, 420), b"").unwrap();
    p.ask("/open Many");
    texts(&mut p);
    let mut next_to = 0;
    for scroll in 0..12 {
        p.event(Event::Pan(400, 300, 0, if scroll == 0 { 0 } else { 9 }), b"").unwrap();
        texts(&mut p);
        let places = p.m().texts().to_vec();
        for r in places.iter().filter(|r| r.y + r.h > places[0].y && **r != places[0]) {
            tap(&mut p, places[0]);
            assert_eq!(typed(&mut p, "ask").as_deref(), Some("ask"));
            tap(&mut p, *r);
            typed(&mut p, "Bo");
            tap(&mut p, places[0]);
            assert_eq!(typed(&mut p, "").as_deref(), Some("ask"), "{r:?} is no input");
            p.event(Event::Key("Cut".into()), b"").unwrap();
            next_to += 1;
        }
    }
    assert!(next_to > 5, "only {next_to} next to the pill");

    // What the agent says is in front of inputs too.
    let free = p.m().texts().to_vec();
    p.m().notify("A long problem. ".repeat(20));
    texts(&mut p);
    let left = p.m().texts().to_vec();
    let on = |places: &[fos_ui::Rect], x, y| places.iter().any(|r| r.contains(x, y));
    let (x, y) = (0..420).map(|y| (600, y)).find(|(x, y)| on(&free, *x, *y) && !on(&left, *x, *y)).unwrap_or_else(|| panic!("nothing is behind it: {free:?} {left:?}"));
    p.event(Event::Click(x, y), b"").unwrap();
    assert_eq!(typed(&mut p, "ask").as_deref(), Some("ask"));
    tap(&mut p, left[0]);
    assert_eq!(typed(&mut p, "").as_deref(), Some("ask"), "it went to an input");
}

const WORLD: &[u8] = include_bytes!("../../../assets/map/world.pbf");

/// The page gets the streets of a map, and hands in what came.
#[test]
fn a_map_gets_its_streets_through_the_page() {
    let mut p = Page::new(1);
    p.show(json!({"type": "map", "center": [48.86, 2.35], "zoom": 6}));
    p.run(1);
    assert!(p.m().state().effects.is_empty(), "nothing in the log waits for them");
    let step = |p: &mut Page| {
        p.step().unwrap();
        std::mem::take(&mut p.waiting)
    };
    // The page of the test says that nothing exists, so it asks again after a while.
    p.up += 60_000;
    let asked = step(&mut p);
    let [(id, r)] = &asked[..] else { panic!("{asked:?}") };
    assert_eq!(r.url, "https://tiles.openfreemap.org/planet");
    let ok = |id: u64| Event::Answer { id, status: 200, headers: vec![], truncated: false };
    let about = json!({"tiles": ["https://tiles.openfreemap.org/planet/2026/{z}/{x}/{y}.pbf"]}).to_string();
    p.event(ok(*id), about.as_bytes()).unwrap();
    let asked = step(&mut p);
    assert_eq!(asked.len(), 4, "a few at a time");
    assert!(asked.iter().all(|(_, r)| r.only_here));
    assert!(asked.iter().all(|(_, r)| r.url.starts_with("https://tiles.openfreemap.org/planet/2026/5/")), "{asked:?}");
    let before = p.m().frame().0.to_vec();
    let events = p.m().state().events;
    p.event(ok(asked[0].0), WORLD).unwrap();
    p.event(ok(asked[1].0), b"junk").unwrap();
    p.event(Event::Failed { id: asked[2].0, reason: "it can't be reached".into() }, b"").unwrap();
    // Nobody asked for this one, and this one twice.
    p.event(ok((1 << 52) + 4000), WORLD).unwrap();
    p.event(ok(asked[0].0), b"junk").unwrap();
    assert!(!step(&mut p).is_empty(), "it asks for more");
    assert!(p.m().frame().0 != before);
    assert_eq!(p.m().state().events, events);
}

/// The website doesn't get what any visitor names, or it would be a way to ask others for things.
#[test]
fn the_demo_asks_nobody_for_pictures() {
    let mut p = Page::new(1);
    p.show(json!({"type": "column", "children": [{"type": "picture", "src": "https://pictures.test/a.png", "label": "A cat"}, {"type": "picture", "src": "t3://threads/x/pictures/y"}]}));
    for _ in 0..400 {
        p.step().unwrap();
        p.up += 100;
    }
    assert!(p.waiting.is_empty(), "{:?}", p.waiting);
    assert!(p.shows("A cat"));
}

/// Two fingers and a wheel with Ctrl held come closer, and the page knows where the maps are.
#[test]
fn two_fingers_zoom_a_map() {
    let mut p = Page::new(1);
    p.show(json!({"type": "column", "children": [{"type": "map", "center": [10, 10], "zoom": 4}, {"type": "text", "text": "x"}]}));
    p.up += 16;
    let (now, up) = (NOW + p.up, p.up);
    let maps = p.m().step(now, up).unwrap().maps.expect("they are new");
    let [r] = maps[..] else { panic!("{maps:?}") };
    let (x, y) = (r.x + r.w / 3, r.y + r.h / 3);
    p.event(Event::Zoom(x, y, 60), b"").unwrap();
    p.event(Event::Zoom(x, y, 40), b"").unwrap();
    p.event(Event::Zoom(-50, i32::MAX, i32::MIN), b"").unwrap();
    p.run(60);
    let (to, _) = &p.m().state().views["Box"].maps["map"];
    assert!((to.zoom - 5.0).abs() < 0.001, "{to:?}");
    let now = p.m().state().events;
    p.run(60);
    assert_eq!(p.m().state().events, now);
}
