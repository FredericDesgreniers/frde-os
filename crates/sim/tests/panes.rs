//! Several things beside each other on one screen, for hands, keys, agents and apps.
use fos_harness::*;
use fos_json::{from_value, json, to_value, Value};
use fos_shell::*;
use fos_sim::{disk::SimDisk, Rng};
use fos_ui::*;

const STATUS: Status = Status { durable: true, saying: None, asks: false };

/// A list that is longer than any screen, with a button and an input at its top.
const LONG: &str = r##"
let state = {n: 0, ticks: 0};
let every = 100;
function tick() { state.ticks++ }
function view() {
  const lines = [];
  for (let i = 0; i < 80; i++) lines.push({type: "text", text: `Line ${i}`});
  return [{type: "button", label: "Add", action: () => state.n++}, {type: "button", label: "Other", action: {do: "view.open", name: "Game"}}, {type: "input", name: "what"}, ...lines];
}
"##;
const GAME: &str = r##"
let state = {keys: ""};
function key(k) { state.keys += k[0] }
function view() { return {type: "canvas", width: 200, height: 200, background: "#112233", shapes: [{rect: [state.keys.length * 10, 0, 10, 10], color: "red"}]} }
"##;
const LEADS: &str = r##"
let state = {n: 0};
let every = 1000;
function tick() { state.n++; if (state.n == 3) os({do: "view.open", name: "B"}) }
function view() { return [{type: "text", text: `${state.n}`}] }
"##;

struct Desk {
    rt: Runtime<SimDisk>,
    shell: Shell,
    now: u64,
    size: (i32, i32),
    px: Vec<u32>,
    fonts: Fonts,
}

impl Desk {
    fn new(size: (i32, i32)) -> Desk {
        let disk = Runtime::format(SimDisk::new(1024, 1), 1).unwrap();
        let mut rt = Runtime::open(disk, 1000, &[]).ok().unwrap().0;
        for (name, code) in [("A", LONG), ("B", LONG), ("Game", GAME), ("Leads", LEADS)] {
            let done = rt.submit(1000, Actor::User, Command::ViewSave { name: name.into(), tree: None, code: Some(code.into()), file: None }).unwrap();
            assert!(matches!(done, Outcome::Done(_)), "{done:?}");
        }
        let shell = Shell::new(rt.state());
        let mut d = Desk { rt, shell, now: 1000, size, px: vec![0; (size.0 * size.1) as usize], fonts: Fonts::new() };
        d.draw();
        d
    }
    fn with(size: (i32, i32), layout: Value) -> Desk {
        let mut d = Desk::new(size);
        d.does(json!({"do": "layout.set", "layout": layout}));
        d
    }
    /// As anyone can: a person, an agent or an app.
    fn tries(&mut self, command: Value) -> Outcome {
        let done = self.rt.submit(self.now, Actor::User, from_value(command).unwrap()).unwrap();
        self.pass(0);
        done
    }
    fn does(&mut self, command: Value) {
        let done = self.tries(command);
        assert!(matches!(done, Outcome::Done(_)), "{done:?}");
    }
    fn carry_out(&mut self, intent: Option<Intent>) {
        match intent {
            Some(Intent::User(c)) => drop(self.rt.submit(self.now, Actor::User, c).unwrap()),
            Some(Intent::View { name, action }) => drop(self.rt.submit_raw(0, self.now, &name, &action).unwrap()),
            None => {}
        }
    }
    fn pass(&mut self, ms: u64) {
        for _ in 0..=ms / 10 {
            let left = self.shell.left(self.rt.state());
            self.carry_out(left);
            self.rt.pump(self.now).unwrap();
            self.now += 10;
        }
        self.shell.glide(ms + 10);
        self.draw();
    }
    fn draw(&mut self) {
        let mut c = Canvas::new(&mut self.px, self.size.0, self.size.1, self.size.0 as usize);
        self.shell.draw(self.rt.state(), 1000, STATUS, &mut c, &mut self.fonts);
    }
    fn key(&mut self, k: Key) {
        let i = self.shell.key(k, self.rt.state());
        self.carry_out(i);
        self.pass(20);
    }
    fn typed(&mut self, line: &str) {
        line.chars().for_each(|c| self.key(Key::Char(c)));
        self.key(Key::Enter);
    }
    fn click(&mut self, x: i32, y: i32) {
        let down = self.shell.down(x, y, self.rt.state());
        self.carry_out(down);
        let up = self.shell.up(x, y, self.rt.state());
        self.carry_out(up);
        self.pass(20);
    }
    /// Press what says this, as it was read from the pane with the focus.
    fn press(&mut self, text: &str) {
        let (x, y) = self.at(text);
        self.click(x, y);
    }
    fn at(&self, text: &str) -> (i32, i32) {
        let words = self.shell.read();
        let r = words.iter().find(|w| w.text == text && w.role == Role::Button).unwrap_or_else(|| panic!("no {text} in {words:?}")).rect;
        (r.x + r.w / 2, r.y + r.h / 2)
    }
    fn page(&self) -> String {
        self.shell.read().pop().unwrap().text
    }
    fn layout(&self) -> Value {
        to_value(self.rt.state().layout_on(0))
    }
    fn open(&self) -> Option<&str> {
        self.rt.state().open_on(0)
    }
    fn n(&self, name: &str, what: &str) -> Value {
        self.rt.state().views[name].vars["state"][what].clone()
    }
}

const BIG: (i32, i32) = (1280, 800);

#[test]
fn both_are_there_and_go_on() {
    let mut d = Desk::with(BIG, json!({"row": ["A", "B"]}));
    assert_eq!((d.open(), d.page().as_str()), (Some("A"), "A"));
    d.pass(1000);
    assert!(d.n("A", "ticks").as_u64() > Some(5) && d.n("B", "ticks").as_u64() > Some(5), "both can be seen, so both go on");
    // The agent sees what is beside what, and only when there is something.
    let sees = |d: &Desk| model_request(d.rt.state(), &[], 0, None, Value::Null);
    assert_eq!((&sees(&d)["layout"], &sees(&d)["open_view"]), (&json!({"row": ["A", "B"]}), &json!("A")));
    d.does(json!({"do": "layout.set", "layout": "B"}));
    assert_eq!((d.page().as_str(), sees(&d).get("layout")), ("B", None));
    // What makes no sense is refused with a reason.
    for (c, why) in [(json!({"do": "layout.set", "layout": {"row": ["A", "Nope"]}}), "no view called Nope"), (json!({"do": "layout.set", "layout": {"row": ["A", "B"]}, "focus": "Game"}), "in the layout"), (json!({"do": "layout.set", "layout": "A", "screen": 7}), "no screen 7")] {
        assert!(matches!(d.tries(c), Outcome::Rejected(said) if said.contains(why)), "{why}");
    }
    assert_eq!(d.layout(), json!("B"));
}

#[test]
fn a_press_goes_to_the_pane_it_is_in() {
    let mut d = Desk::with(BIG, json!({"row": ["A", "B"]}));
    let (x, y) = d.at("Add");
    // The same place in the other one.
    let there = x + (BIG.0 + 12) / 2;
    d.click(there, y);
    assert_eq!((d.open(), d.n("A", "n"), d.n("B", "n")), (Some("B"), json!(0), json!(1)));
    d.click(x, y);
    d.click(x, y);
    assert_eq!((d.open(), d.n("A", "n"), d.n("B", "n")), (Some("A"), json!(2), json!(1)));
    // What a button there opens takes the place of that one, though the other had the focus a moment ago.
    let (x, y) = d.at("Other");
    d.click(x + (BIG.0 + 12) / 2, y);
    assert_eq!((d.layout(), d.open()), (json!({"row": ["A", "Game"]}), Some("Game")));
    // So does what is chosen on the page of the system there.
    d.does(json!({"do": "layout.set", "layout": {"row": [null, "A"]}, "focus": ""}));
    let (x, y) = d.at("B");
    d.does(json!({"do": "layout.set", "layout": {"row": [null, "A"]}, "focus": "A"}));
    d.click(x, y);
    assert_eq!((d.layout(), d.open()), (json!({"row": ["B", "A"]}), Some("B")));
    d.does(json!({"do": "layout.set", "layout": {"row": ["A", "Game"]}, "focus": "Game"}));
    // A game has the keys as soon as someone goes there, and an input keeps its own.
    d.key(Key::Right);
    assert_eq!(d.n("Game", "keys"), "A");
    d.key(Key::F(6));
    assert_eq!(d.open(), Some("A"));
    d.key(Key::Right);
    assert_eq!(d.n("Game", "keys"), "A");
}

#[test]
fn splits_and_closes_by_hand() {
    let mut d = Desk::new(BIG);
    d.typed("A");
    assert_eq!(d.shell.depth(), 1);
    d.press("Show something beside this");
    assert_eq!((d.layout(), d.open(), d.page().as_str()), (json!({"row": ["A", null]}), None, "Home"));
    assert!(d.shell.read().iter().all(|w| w.text != "Show something beside this"), "there is one empty pane already");
    // The system's own pages are in there, and leave the rest alone.
    d.key(Key::F(2));
    assert_eq!((d.layout(), d.page().as_str()), (json!({"row": ["A", null]}), "Files"));
    d.key(Key::F(6));
    d.key(Key::F(4));
    assert_eq!((d.layout(), d.page().as_str()), (json!({"row": ["A", null]}), "Help"));
    d.typed("B");
    assert_eq!((d.layout(), d.open()), (json!({"row": ["A", "B"]}), Some("B")));
    d.typed("/split Game");
    assert_eq!((d.layout(), d.open()), (json!({"row": ["A", {"column": ["B", "Game"]}]}), Some("Game")));
    // One that is there already gets the focus.
    d.key(Key::Agent);
    d.typed("A");
    assert_eq!((d.layout(), d.open()), (json!({"row": ["A", {"column": ["B", "Game"]}]}), Some("A")));
    d.typed("/split Nope");
    assert_eq!(d.layout(), json!({"row": ["A", {"column": ["B", "Game"]}]}));
    // The way back is a step at a time, as many as the browser was told, until nothing is left.
    let mut steps = d.shell.depth();
    assert_eq!(steps, 5);
    while steps > 0 {
        let i = d.shell.back();
        d.carry_out(i);
        d.pass(20);
        steps -= 1;
        assert_eq!(d.shell.depth(), steps, "{}", d.layout());
    }
    assert_eq!((d.layout(), d.page().as_str()), (json!(null), "Home"));
}

#[test]
fn an_edge_can_be_pulled() {
    let mut d = Desk::with(BIG, json!({"row": ["A", "B"]}));
    let events = d.rt.state().events;
    let width = |d: &Desk| d.shell.read().iter().find(|w| w.text.starts_with("Go to B")).unwrap().rect.w;
    assert_eq!(width(&d), 634);
    d.shell.down(640, 300, d.rt.state());
    for x in [600, 500, 440] {
        d.shell.drag(x, 310);
        d.pass(10);
    }
    assert!((833..=835).contains(&width(&d)), "it follows the hand");
    assert_eq!(d.layout(), json!({"row": ["A", "B"]}), "and the system hears of it once it lets go");
    d.shell.up(440, 310, d.rt.state());
    d.pass(10);
    let sizes = d.layout()["sizes"].clone();
    assert!(sizes[1].as_f64().unwrap() / sizes[0].as_f64().unwrap() > 1.9, "{sizes}");
    let set = d.rt.state().news(events).filter(|(_, l)| l.contains("laid out")).count();
    assert_eq!((set, d.open()), (1, Some("A")));
    // A finger does the same, and so do the arrows.
    d.shell.finger(Some((440, 300)));
    d.shell.pan(440, 300, -200, 0);
    d.shell.finger(None);
    d.pass(10);
    assert!((632..=636).contains(&width(&d)), "{}", width(&d));
    while !d.shell.read().iter().any(|w| w.here && w.text.starts_with("Edge 1")) {
        d.key(Key::Tab);
    }
    d.key(Key::Left);
    assert!((672..=676).contains(&width(&d)), "{}", width(&d));
    // No further than what is of use.
    d.shell.down(600, 300, d.rt.state());
    d.shell.drag(-9000, 300);
    d.shell.up(-9000, 300, d.rt.state());
    d.pass(10);
    assert_eq!(width(&d), BIG.0 - 12 - 320);
}

#[test]
fn a_wheel_scrolls_what_is_under_it() {
    let mut d = Desk::with(BIG, json!({"row": ["A", "B"]}));
    let left = |d: &Desk| d.px.chunks(BIG.0 as usize).skip(60).take(600).flat_map(|r| r[20..600].to_vec()).collect::<Vec<_>>();
    let right = |d: &Desk| d.px.chunks(BIG.0 as usize).skip(60).take(600).flat_map(|r| r[670..1260].to_vec()).collect::<Vec<_>>();
    // Until the pages have come in.
    (0..30).for_each(|_| d.pass(100));
    let before = (left(&d), right(&d));
    d.shell.wheel(900, 400, 0, 300);
    d.pass(2000);
    let now = left(&d);
    let other: Vec<_> = (0..now.len()).filter(|i| now[*i] != before.0[*i]).map(|i| (20 + i % 580, 60 + i / 580)).collect();
    assert!(other.is_empty(), "only the other one moves: {} {:?} {:?}", other.len(), other.first(), other.last());
    assert!(before.1 != right(&d));
    assert_eq!(d.open(), Some("A"));
}

#[test]
fn a_small_screen_shows_one_at_a_time() {
    let all = json!({"row": ["A", {"column": ["B", "Game"]}]});
    let mut d = Desk::with((390, 844), all.clone());
    assert_eq!(d.page(), "A");
    for (was, next) in [(1, "B"), (2, "Game"), (3, "A")] {
        d.press(&format!("Next pane. This is {was} of 3"));
        assert_eq!((d.page().as_str(), d.open()), (next, Some(next)));
    }
    assert_eq!(d.layout(), all, "on a larger screen, it's as it was");
    // There is no room for more.
    d.typed("/split");
    assert_eq!(d.layout(), all);
    // Below each other, two are as wide as they need to be.
    let mut d = Desk::with((390, 844), json!("A"));
    d.press("Show something beside this");
    assert_eq!((d.layout(), d.page().as_str()), (json!({"column": ["A", null]}), "Home"));
    let d = Desk::with((390, 480), json!("A"));
    assert!(d.shell.read().iter().all(|w| w.text != "Show something beside this"));
}

#[test]
fn apps_keep_to_their_own_pane() {
    // One that opens another by itself gives up its own place, and never the one that someone is using.
    let mut d = Desk::with(BIG, json!({"row": ["Leads", "A"]}));
    d.does(json!({"do": "layout.set", "layout": {"row": ["Leads", "A"]}, "focus": "A"}));
    d.pass(5000);
    assert_eq!((d.layout(), d.open(), d.page().as_str()), (json!({"row": ["B", "A"]}), Some("A"), "A"));
    // What is deleted leaves its room to the others.
    d.does(json!({"do": "view.delete", "name": "A"}));
    assert_eq!((d.layout(), d.open(), d.page().as_str()), (json!("B"), Some("B"), "B"));
    d.does(json!({"do": "view.delete", "name": "B"}));
    assert_eq!((d.layout(), d.page().as_str()), (json!(null), "Home"));
}

#[test]
fn it_is_kept_and_comes_back() {
    let all = json!({"column": ["A", "B"], "sizes": [600, 400]});
    let mut d = Desk::with(BIG, all.clone());
    d.key(Key::F(6));
    d.pass(3000);
    d.does(json!({"do": "layout.set", "layout": "Game"}));
    d.pass(2000);
    d.does(json!({"do": "rewind", "ago": 3}));
    assert_eq!((d.layout(), d.open(), d.page().as_str()), (all.clone(), Some("B"), "B"));
    let mut disk = d.rt.into_device();
    disk.power_cycle();
    let rt = Runtime::open(disk, d.now, &[]).ok().unwrap().0;
    assert_eq!((to_value(rt.state().layout_on(0)), rt.state().open_on(0)), (all, Some("B")));
    // A snapshot has it too, and one from before there were layouts is still a machine.
    let state = to_value(rt.state());
    assert_eq!(from_value::<State>(state).unwrap().layout_on(0), rt.state().layout_on(0));
}

/// A snapshot can come from another version, so what it says is only used if it fits together.
#[test]
fn an_odd_snapshot_shows_what_is_open() {
    let d = Desk::with((1280, 800), json!({"row": ["A", "B"]}));
    let read = |layout: Value| {
        let mut all = to_value(d.rt.state());
        all["screens"]["0"]["layout"] = layout;
        let mut state: State = from_value(all).unwrap();
        state.modernize();
        state.screens[&0].clone()
    };
    let good = read(json!({"row": ["A", "B"]}));
    assert_eq!(good, d.rt.state().screens[&0], "a good one stays");
    assert!(good.layout().is_split());
    for odd in [json!("A"), json!({"row": ["Game", null]})] {
        let screen = read(odd);
        assert_eq!(screen.layout(), Layout::one(good.open.clone()));
    }
}

/// Over a slow connection, what someone did shows at once, and the answers to it that come later change nothing.
#[test]
fn far_from_the_machine() {
    let mut d = Desk::with(BIG, json!({"row": ["A", "B"]}));
    let mut states = vec![];
    let mut said = vec![];
    // The machine hears everything, and this screen sees none of it yet.
    let old = d.rt.state().clone();
    for (n, page) in ["B", "A", "B"].into_iter().enumerate() {
        d.shell.key(Key::F(6), &old);
        while let Some(i) = d.shell.left(&old) {
            said.push(i.clone());
            d.carry_out(Some(i));
        }
        assert_eq!((said.len(), d.page().as_str()), (n + 1, page));
        states.push(d.rt.state().clone());
    }
    for s in states {
        assert_eq!(d.shell.left(&s), None);
        assert_eq!(d.page(), "B");
    }
    assert_eq!(d.open(), Some("B"));
}

/// Whatever anyone does, the layout holds what has the focus, the screen and the system agree in the
/// end, and drawing only what changed looks the same as drawing all of it.
fn random(seeds: std::ops::Range<u64>) {
    // `SEED=n` repeats one.
    let one: Option<u64> = std::env::var("SEED").ok().and_then(|s| s.parse().ok());
    let seeds = one.map_or(seeds, |n| n..n + 1);
    let (mut most, mut pulled, mut turned) = (0, 0, 0);
    let mut fonts = Some(Fonts::new());
    for seed in seeds {
        let mut rng = Rng::new(seed);
        let mut d = Desk::new(*rng.pick(&[(1280, 800), (900, 1100), (1500, 600), (390, 700)]));
        d.fonts = fonts.take().unwrap();
        for step in 0..60 {
            let (x, y) = (rng.below(d.size.0 as u64) as i32, rng.below(d.size.1 as u64) as i32);
            let state = d.rt.state().clone();
            let name = *rng.pick(&["A", "B", "Game", "Leads"]);
            let (before, open) = (d.layout(), d.open().map(String::from));
            let what = rng.below(24);
            if one.is_some() {
                eprintln!("{step}: {what} at {x}, {y} on {before}, {}", d.page());
            }
            let asked = match what {
                0 | 1 => d.shell.down(x, y, &state),
                2 | 3 => d.shell.up(x, y, &state),
                4 => {
                    d.shell.drag(x, y);
                    None
                }
                5 => {
                    d.shell.finger(rng.pick(&[None, Some((x, y))]).to_owned());
                    None
                }
                6 | 7 => {
                    d.shell.pan(x, y, rng.below(600) as i32 - 300, rng.below(600) as i32 - 300);
                    None
                }
                8 => {
                    d.shell.wheel(x, y, 0, rng.below(600) as i32 - 300);
                    None
                }
                9 => {
                    d.shell.hover(Some((x, y)));
                    None
                }
                10 => d.shell.back(),
                11 | 12 => d.shell.key(Key::F(*rng.pick(&[1, 2, 3, 6, 6])), &state),
                13 => d.shell.key(*rng.pick(&[Key::Esc, Key::Tab, Key::BackTab, Key::Enter, Key::Left, Key::Down]), &state),
                14 | 15 => {
                    let words = d.shell.read();
                    let n = rng.below(words.len() as u64) as usize;
                    d.shell.choose(n, &words[n].key, &state)
                }
                16 => {
                    d.shell.cover(*rng.pick(&[0, 0, 200]));
                    None
                }
                17 => d.shell.click(x, y, &state),
                18 => Some(Intent::User(Command::ViewOpen { name: name.into(), screen: None })),
                19 => Some(Intent::User(Command::ViewClose { screen: None })),
                20 | 21 => {
                    let all = json!({(*rng.pick(&["row", "column"])): [name, {"column": [*rng.pick(&["A", "B"]), *rng.pick(&[Some("Game"), None])]}], "sizes": [1 + rng.below(4), 1]});
                    from_value(all).ok().map(|layout| Intent::User(Command::LayoutSet { layout, focus: None, screen: None }))
                }
                _ => None,
            };
            d.carry_out(asked);
            d.pass(rng.below(3) * 60);
            let screen = &d.rt.state().screens[&0];
            assert!(screen.layout().has(d.open()), "seed {seed}");
            most = most.max(screen.views().len());
            pulled += (before["sizes"] != d.layout()["sizes"]) as u32;
            turned += (before == d.layout() && open.as_deref() != d.open()) as u32;
            // What the agent says finds its place in one picture and shows in the next.
            d.draw();
            let seen = d.px.clone();
            d.shell.forget();
            d.draw();
            let differs = (0..seen.len()).filter(|i| seen[*i] != d.px[*i]).map(|i| Rect::new(i as i32 % d.size.0, i as i32 / d.size.0, 1, 1));
            if let Some(r) = differs.reduce(|all, r| all.around(&r)) {
                panic!("seed {seed}, step {step}: {r:?} differs on {}, {}", d.layout(), d.page());
            }
        }
        // Let go of everything, and they agree.
        d.shell.finger(None);
        d.shell.up(-1, -1, d.rt.state());
        d.pass(200);
        let events = d.rt.state().events;
        assert_eq!(d.shell.left(d.rt.state()), None, "seed {seed}");
        if let Some(open) = d.open() {
            assert_eq!(d.page(), open, "seed {seed}");
        }
        assert_eq!(d.rt.state().events, events);
        fonts = Some(d.fonts);
    }
    assert!(one.is_some() || most >= 3 && pulled > 10 && turned > 10, "{most} {pulled} {turned}");
}
#[test]
fn random_a() {
    random(0..40);
}
#[test]
fn random_b() {
    random(40..80);
}
#[test]
fn random_c() {
    random(80..120);
}
#[test]
fn random_d() {
    random(120..160);
}

/// Pictures to look at: `SHOTS=folder cargo test -p fos-sim --test panes shots`.
#[test]
fn shots() {
    let Ok(folder) = std::env::var("SHOTS") else { return };
    let layout = json!({"row": ["A", {"column": ["Game", "B"]}], "sizes": [3, 2]});
    for (name, size, layout, theme) in [("split", BIG, layout.clone(), "dark"), ("light", BIG, json!({"row": ["A", null]}), "light"), ("phone", (390, 844), layout, "dark")] {
        let mut d = Desk::with(size, layout);
        d.does(json!({"do": "theme.set", "name": theme}));
        d.shell.hover(Some((size.0 / 2 + 128, 300)));
        let photo = fos_sim::photo::snap(&mut d.shell, d.rt.state(), (size.0, size.1, 1), None, &mut d.fonts);
        std::fs::write(format!("{folder}/{name}.png"), photo.png()).unwrap();
    }
}
