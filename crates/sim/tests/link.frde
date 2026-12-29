//! A machine and the screens elsewhere that follow it over one wire. The wire can break
//! at any byte, the machine can lose power, and the screens say whatever they like.
use fos_harness::{Actor, Command, EffectResult, Outcome, Runtime, State};
use fos_link::{clean, close, say, Door, Line, Lines, Note, Wanted, MOST, START};
use fos_shell::Read;
use fos_sim::{disk::SimDisk, Rng, EXTENSIONS};
use fos_net::Request;
use fos_web::{Event, Tab};
use std::collections::{BTreeMap, VecDeque};

const NOW: u64 = 1_800_000_000_000;

struct Screen {
    tab: Tab<SimDisk>,
    /// Its number on the wire, while it's connected.
    who: Option<u32>,
    inbox: VecDeque<String>,
    /// What it wanted from the page.
    asked: Vec<Request>,
    words: Vec<Read>,
    trouble: Option<&'static str>,
    /// Its connection brings nothing anymore, either way, and nobody was told.
    asleep: bool,
    /// How often it gave up a connection by itself.
    again: u32,
}

struct World {
    rt: Option<Runtime<SimDisk>>,
    door: Door,
    screens: BTreeMap<String, Screen>,
    /// On its way to the machine, and from it.
    there: VecDeque<u8>,
    back: Lines,
    last: u32,
    up: u64,
    rng: Rng,
    /// How much moves at once.
    most: u64,
    started: bool,
}

impl World {
    fn new(seed: u64) -> World {
        World::with(2050, seed)
    }
    /// With this many blocks on its disk.
    fn with(blocks: u64, seed: u64) -> World {
        let disk = Runtime::format(SimDisk::new(blocks, seed), 1).unwrap();
        let mut rt = Runtime::open(disk, NOW, EXTENSIONS).ok().unwrap().0;
        rt.submit(NOW, Actor::User, Command::Tour { on: false }).unwrap();
        let mut w = World { rt: Some(rt), door: Door::new(0, true), screens: BTreeMap::new(), there: VecDeque::new(), back: Lines::new(64 << 20), last: 0, up: 0, rng: Rng::new(seed), most: 1 << 20, started: false };
        // Before that, nobody can connect.
        while !w.started {
            w.machine();
        }
        w
    }
    fn open(&mut self, name: &str, screen: Option<u64>) {
        let mut tab = Tab::linked(name.into(), screen);
        tab.event(NOW, Event::Size(0, 0), b"").unwrap();
        self.screens.insert(name.into(), Screen { tab, who: None, inbox: VecDeque::new(), asked: vec![], words: vec![], trouble: None, asleep: false, again: 0 });
        self.connect(name);
    }
    fn connect(&mut self, name: &str) {
        self.last += 1;
        let s = self.screens.get_mut(name).unwrap();
        (s.who, s.inbox, s.asleep) = (Some(self.last), VecDeque::new(), false);
        // As the page does when its connection opens.
        s.tab.event(NOW + self.up, Event::Rejoin, b"").unwrap();
    }
    /// Its connection ends. The machine hears of it, unless it's `dead` without a word.
    fn cut(&mut self, name: &str, dead: bool) {
        let s = self.screens.get_mut(name).unwrap();
        if let (Some(who), false) = (s.who.take(), dead) {
            self.there.extend(close(who));
        }
        s.tab.event(NOW + self.up, Event::Rejoin, b"").unwrap();
    }
    fn power_cut(&mut self) {
        let mut disk = self.rt.take().unwrap().into_device();
        disk.power_cycle();
        self.rt = Some(Runtime::open(disk, NOW + self.up, EXTENSIONS).ok().unwrap().0);
        self.door = Door::new(0, true);
        // What was halfway through the wire is lost.
        let lost = self.rng.below(self.there.len() as u64 + 1) as usize;
        self.there.drain(..lost);
    }
    fn state(&self) -> &State {
        self.rt.as_ref().unwrap().state()
    }
    fn send(&mut self, who: u32, note: &str) {
        self.there.extend(say(who, note.as_bytes()));
    }
    fn machine(&mut self) {
        let (now, rt) = (NOW + self.up, self.rt.as_mut().unwrap());
        let n = (self.there.len() as u64).min(1 + self.rng.below(self.most)) as usize;
        let came: Vec<u8> = if self.door.listens() { self.there.drain(..n).collect() } else { vec![] };
        self.door.hear(rt, now, &came).unwrap();
        for start in rt.pump(now).unwrap() {
            rt.effect_done(now, start.id, EffectResult::Failed("not here".into())).unwrap();
        }
        self.door.step(rt, now, self.up).unwrap();
        let bytes = self.door.send(1 + self.rng.below(self.most) as usize);
        for line in self.back.read(&bytes) {
            match line {
                Line::Start => {
                    self.started = true;
                    for name in self.screens.keys().cloned().collect::<Vec<_>>() {
                        self.cut(&name, false);
                    }
                }
                Line::Said(who, note) => {
                    if let Some(s) = self.screens.values_mut().find(|s| s.who == Some(who) && !s.asleep) {
                        s.inbox.push_back(String::from_utf8(note).unwrap());
                    }
                }
                Line::Gone(who) => {
                    let name = self.screens.iter().find(|(_, s)| s.who == Some(who)).map(|(n, _)| n.clone());
                    if let Some(name) = name {
                        self.cut(&name, false);
                    }
                }
                Line::TooLong(_) => panic!("the machine said too much"),
            }
        }
    }
    fn step(&mut self, name: &str) {
        let (now, up) = (NOW + self.up, self.up);
        let s = self.screens.get_mut(name).unwrap();
        while let Some(note) = s.inbox.pop_front() {
            s.tab.event(now, Event::Note, note.as_bytes()).unwrap();
        }
        let out = s.tab.step(now, up).unwrap();
        s.asked.extend(out.requests.into_iter().map(|(_, r)| r));
        s.trouble = out.trouble;
        s.words = out.words.unwrap_or(std::mem::take(&mut s.words));
        for note in s.tab.notes() {
            let note = fos_json::to_string(&note);
            assert!(clean(note.as_bytes()));
            if let (Some(who), false) = (s.who, s.asleep) {
                self.there.extend(say(who, note.as_bytes()));
            }
        }
        if out.reconnect {
            s.again += 1;
            self.connect(name);
        }
    }
    /// The connection dies in silence.
    fn sleep(&mut self, name: &str) {
        let s = self.screens.get_mut(name).unwrap();
        s.asleep = true;
        s.inbox.clear();
    }
    fn event(&mut self, name: &str, event: Event) {
        self.screens.get_mut(name).unwrap().tab.event(NOW + self.up, event, b"").unwrap();
    }
    fn run(&mut self, steps: u32) {
        for _ in 0..steps {
            self.up += 16;
            self.machine();
            for name in self.screens.keys().cloned().collect::<Vec<_>>() {
                self.step(&name);
            }
        }
    }
    fn ask(&mut self, name: &str, text: &str) {
        let now = NOW + self.up;
        let tab = &mut self.screens.get_mut(name).unwrap().tab;
        text.chars().map(String::from).chain(["Enter".into()]).for_each(|k| tab.event(now, Event::Key(k), b"").unwrap());
    }
    /// Everyone who is here sees what the machine has.
    fn agree(&self) {
        let theirs = fos_json::to_value(self.state());
        for (name, s) in &self.screens {
            let mine = fos_json::to_value(s.tab.state().unwrap_or_else(|| panic!("{name} never joined")));
            for (k, v) in mine.as_object().unwrap() {
                assert_eq!(*v, theirs[k], "{k} in {name}");
            }
        }
    }
}

fn two() -> World {
    let mut w = World::new(1);
    w.open("a", None);
    w.open("b", None);
    w.run(5);
    w
}

#[test]
fn a_screen_elsewhere_shows_the_same_machine() {
    let mut w = two();
    w.ask("a", "/write one 1\u{e9}");
    w.ask("b", "/write two 2");
    // What someone does at the machine itself gets there too.
    let c = Command::Tour { on: false };
    w.rt.as_mut().unwrap().submit(NOW, Actor::User, c).unwrap();
    w.run(3);
    w.agree();
    assert_eq!((w.state().files["one"].content.as_ref(), w.state().files.len()), ("1\u{e9}", 2));
    // Each has a screen of its own, and the first stays the machine's.
    let screens = ["a", "b"].map(|n| w.screens[n].tab.screen().unwrap());
    assert_eq!(screens, [1, 2]);
    assert!(w.screens.get_mut("a").unwrap().tab.machine().is_none(), "the machine isn't here");
    assert!(w.screens["a"].trouble.is_none());
    // One that leaves takes its screen along.
    w.cut("b", false);
    w.screens.remove("b");
    w.run(700);
    assert_eq!(w.state().screens.keys().copied().collect::<Vec<_>>(), [0, 1]);
}

/// The website says that it's a demo, and which model it has. A machine of someone's own is neither.
#[test]
fn it_is_no_demo() {
    let mut w = two();
    w.ask("a", "about");
    w.run(60);
    assert!(!w.screens["a"].words.is_empty());
    assert!(w.screens["a"].words.iter().all(|r| !r.text.contains("demo")), "{:?}", w.screens["a"].words);
}

#[test]
fn a_lost_connection_is_said_and_found_again() {
    let mut w = two();
    let screen = w.screens["b"].tab.screen();
    // It dies without a word, with something on its way that never arrives.
    w.cut("b", true);
    w.run(5);
    w.ask("b", "/write late x");
    w.run(250);
    assert_eq!(w.screens["b"].trouble, Some("Connecting…"));
    // The machine still thinks that the old one is there. The same screen comes back all the same.
    w.connect("b");
    w.run(5);
    assert_eq!((w.screens["b"].trouble, w.screens["b"].tab.screen()), (None, screen));
    assert_eq!(w.state().files["late"].content.as_ref(), "x", "what was asked in between was forgotten");
    w.agree();
    assert_eq!(w.state().screens.len(), 3);
}

/// A phone slept, and its connection is gone without a word. Whoever comes back doesn't have to do anything
/// for that to be found out, and what they do right away happens, once and without a warning.
#[test]
fn who_comes_back_gets_a_new_connection() {
    for back in [|| Event::Seen(true), || Event::Online(true)] {
        let mut w = two();
        let screen = w.screens["b"].tab.screen();
        w.sleep("b");
        w.ask("a", "/write new x");
        // Much longer than anything waits, but nobody looks.
        w.run(2000);
        assert_eq!((w.screens["b"].again, w.screens["b"].trouble), (0, None));
        w.event("b", back());
        w.ask("b", "/timer 9999 once");
        w.run(140);
        let b = &w.screens["b"];
        assert_eq!((b.again, b.trouble, b.tab.screen()), (1, None, screen));
        assert!(b.words.iter().all(|r| !r.text.contains("connection broke")), "{:?}", b.words);
        assert_eq!(w.state().timers.len(), 1);
        w.agree();
    }
}

/// One that still works stays, also when it's slow.
#[test]
fn a_connection_that_works_is_kept() {
    let mut w = two();
    for _ in 0..5 {
        w.event("b", Event::Seen(false));
        w.run(300);
        w.event("b", Event::Seen(true));
        w.ask("b", "/timer 9999 more");
        w.run(300);
    }
    assert_eq!((w.state().timers.len(), w.screens["b"].again), (5, 0));
    // A new page has nothing to check yet.
    w.open("c", None);
    w.event("c", Event::Seen(true));
    for _ in 0..180 {
        w.up += 16;
        w.step("c");
    }
    assert_eq!(w.screens["c"].again, 0);
}

/// Only after a new connection didn't help either.
#[test]
fn a_computer_that_is_off_is_said() {
    let mut w = two();
    w.sleep("b");
    w.event("b", Event::Seen(true));
    let (mut said, mut last) = (vec![], None);
    for _ in 0..2000 {
        w.up += 16;
        w.step("b");
        let b = w.screens.get_mut("b").unwrap();
        // Nothing gets through on a new one either.
        b.asleep = true;
        if b.trouble != last {
            last = b.trouble;
            said.push((last.unwrap(), b.again));
        }
    }
    assert!(matches!(said[..], [("Connecting…", 1), (off, 2)] if off.contains("may be off")), "{said:?}");
    // It keeps trying, and says nothing more once it works.
    w.screens.get_mut("b").unwrap().asleep = false;
    w.run(700);
    assert_eq!(w.screens["b"].trouble, None);
    w.agree();
}

/// On a slow connection the state takes long, and asking for it again would only make that worse.
#[test]
fn the_state_is_asked_for_once() {
    let mut w = World::new(1);
    w.open("a", None);
    let mut hellos = 0;
    for _ in 0..1000 {
        w.up += 16;
        w.event("a", Event::Coming);
        w.step("a");
        hellos += Lines::new(MOST).read(&w.there.drain(..).collect::<Vec<_>>()).len();
    }
    assert_eq!((hellos, w.screens["a"].trouble), (1, Some("Connecting…")));
    // Without room it asks once more, a while after each time that it hears so.
    for _ in 0..3 {
        w.screens.get_mut("a").unwrap().inbox.push_back(fos_json::to_string(&Note::Full { tab: "a".into() }));
        for _ in 0..200 {
            w.up += 16;
            w.step("a");
        }
        assert!(w.screens["a"].trouble.unwrap().contains("too many places"));
    }
    assert_eq!(Lines::new(MOST).read(&w.there.drain(..).collect::<Vec<_>>()).len(), 3);
    w.connect("a");
    for _ in 0..1000 {
        w.up += 16;
        w.event("a", Event::Coming);
        w.step("a");
    }
    assert_eq!(Lines::new(MOST).read(&w.there.drain(..).collect::<Vec<_>>()).len(), 1, "on a new connection it asks once");
}

/// Everyone comes back at once after a restart, and all their states together are more than can wait.
#[test]
fn a_full_house_with_much_data_gets_in() {
    let mut w = World::with(1 << 16, 1);
    let rt = w.rt.as_mut().unwrap();
    for n in 0..200 {
        let write = fos_json::json!({"do": "file.write", "path": format!("f{n}"), "content": format!("{n}\"").repeat(32_000 / (n.to_string().len() + 1))});
        rt.submit(NOW, Actor::User, fos_json::from_value(write).unwrap()).unwrap();
    }
    let size = fos_json::to_string(rt.state()).len();
    assert!(size * 15 > 70 << 20, "only {size} bytes each");
    for n in 0..15 {
        w.open(&format!("s{n}"), None);
    }
    (w.most, w.last) = (8 << 20, 1000);
    w.run(100);
    let got: Vec<_> = w.screens.values().map(|s| (s.who, s.tab.state().map(|s| s.files.len()))).collect();
    assert!(got.iter().all(|(who, files)| who.is_some() && *files == Some(w.state().files.len())), "someone was sent away: {got:?}");
}

/// Connections break and the machine loses power, also halfway through a note. What was
/// confirmed stays, and in the end everyone agrees.
fn chaos(seeds: std::ops::Range<u64>) {
    let (mut cuts, mut halves, mut again) = (0, 0, 0);
    for seed in seeds {
        let mut w = World::new(seed);
        w.open("s0", None);
        w.run(5);
        let mut sure = vec![];
        for n in 1..60 {
            // Sometimes a note takes many turns.
            w.most = *w.rng.pick(&[50, 3000, 1 << 20]);
            let names: Vec<String> = w.screens.keys().cloned().collect();
            let name = w.rng.pick(&names).clone();
            match w.rng.below(9) {
                0 if names.len() < 5 => {
                    let screen = (w.rng.below(2) == 0).then(|| w.rng.below(5));
                    w.open(&format!("s{n}"), screen);
                }
                1 if names.len() > 1 => {
                    w.cut(&name, false);
                    w.screens.remove(&name);
                }
                2 => {
                    let dead = w.rng.below(2) == 0;
                    w.cut(&name, dead);
                }
                3 => {
                    w.ask(&name, &format!("/write maybe{n} x"));
                    w.step(&name);
                    let some = w.rng.below(3) as u32;
                    w.run(some);
                    halves += !w.there.is_empty() as u32;
                    w.power_cut();
                    cuts += 1;
                }
                4 => w.ask(&name, &format!("/write maybe{n} x")),
                // It dies in silence, and someone comes back to it.
                5 => {
                    w.sleep(&name);
                    w.event(&name, Event::Seen(true));
                    w.most = 1 << 20;
                    w.run(140);
                    again += w.screens[&name].again;
                }
                _ => {
                    w.most = 1 << 20;
                    w.run(20);
                    if w.screens[&name].who.is_none() || w.screens[&name].asleep {
                        w.connect(&name);
                        w.run(10);
                    }
                    w.ask(&name, &format!("/timer 9999 sure{n}"));
                    w.run(10);
                    sure.push(format!("sure{n}"));
                }
            }
            let some = w.rng.below(6) as u32;
            w.run(some);
            for name in names {
                if w.screens.get(&name).is_some_and(|s| s.who.is_none()) && w.rng.below(2) == 0 {
                    w.connect(&name);
                }
            }
        }
        w.most = 1 << 20;
        w.run(40);
        for name in w.screens.keys().cloned().collect::<Vec<_>>() {
            w.connect(&name);
        }
        w.run(40);
        w.agree();
        let mut labels: Vec<_> = w.state().timers.values().map(|t| t.label.clone()).collect();
        labels.sort();
        sure.sort();
        assert_eq!(labels, sure, "seed {seed}");
        assert!(w.screens.values().all(|s| s.trouble.is_none()), "seed {seed}");
    }
    assert!(again > 10, "only {again} connections died in silence");
    assert!(cuts > 30 && halves > 5, "only {cuts} power cuts, {halves} of them halfway through something");
}
#[test]
fn chaos_a() {
    chaos(0..10);
}
#[test]
fn chaos_b() {
    chaos(10..20);
}

fn hello(name: &str) -> String {
    fos_json::to_string(&Note::Hello { tab: name.into(), screen: None, seen: true })
}
fn delete(name: &str) -> String {
    fos_json::to_string(&Note::Do { tab: name.into(), n: 1, wanted: Wanted::User(Command::FileDelete { path: "one".into() }) })
}

#[test]
fn hostile_screens() {
    let mut w = two();
    w.ask("a", "/write one 1");
    w.run(5);
    let before = w.state().clone();
    let deep = "[".repeat(100_000);
    let state = fos_json::to_string(&Note::Welcome { tab: "a".into(), screen: 1, state: Box::default(), saying: None, durable: true });
    let events = r#"{"events":{"after":0,"events":[],"beat":1,"saying":null}}"#.into();
    let bad = [String::new(), "{}".into(), "\u{0}".into(), deep, state, events, delete("x"), delete("a"), hello(&"n".repeat(65)), r#"{"do":{"tab":"c","n":1,"wanted":{"user":{"do":"format.disk"}}}}"#.into()];
    for (i, note) in bad.iter().enumerate() {
        w.send(100 + i as u32, note);
    }
    let mut rng = Rng::new(3);
    for n in 0..5000 {
        let mut note = rng.pick(&[hello("a"), delete("b"), hello("z")]).clone().into_bytes();
        for _ in 0..1 + rng.below(5) {
            let i = rng.below(note.len() as u64) as usize;
            note[i] = *rng.pick(&[0, b'"', b'{', b' ', b'9', 0x80, 0xff]);
        }
        // Numbers that no one has, or this would be a connection that is someone's own.
        if fos_json::from_slice::<Note>(&note).is_err() {
            w.there.extend(say(1000 + n, &note));
        }
    }
    // More than anyone may say, and a line that never ends.
    let long = "x".repeat(MOST + 100);
    w.send(700, &long);
    w.there.extend(b"99999999999 {}\nstart\n-1 {}\n 5\n");
    w.run(20);
    assert_eq!(w.state(), &before);
    // The one that said too much is sent away, whatever it was.
    let mut long = Lines::new(10);
    long.read(&[&b"7 12345"[..], &[b'x'; 5000]].concat());
    assert!(long.kept() < 30, "it keeps {} bytes", long.kept());
    assert_eq!(long.read(&[&[b'x'; 50][..], b"\n8 fine\n"].concat()), [Line::TooLong(7), Line::Said(8, b"fine".to_vec())]);
    // The others noticed nothing.
    w.ask("b", "/write two 2");
    w.run(5);
    w.agree();
    assert_eq!(w.state().files.len(), 2);
}

/// Not even after saying hello with a name of its own, or as itself with someone else's.
#[test]
fn nobody_speaks_for_another() {
    let mut w = two();
    w.ask("a", "/write one 1");
    w.run(5);
    w.send(50, &hello("c"));
    w.send(50, &delete("a"));
    w.send(50, &hello("a"));
    w.run(5);
    assert_eq!(w.state().files.len(), 1);
    assert_eq!(w.screens["a"].who, Some(1), "someone else took its place");
    // More than one line at once would be in the name of another.
    assert!(!clean(format!("x\n1 {}", delete("a")).as_bytes()));
    w.send(50, &delete("c"));
    w.run(5);
    assert_eq!(w.state().files.len(), 0, "it can still speak for itself");
}

/// What nobody reads can't fill the memory. A crowd can't either.
#[test]
fn a_wire_that_nobody_reads() {
    let mut w = two();
    let rt = w.rt.as_mut().unwrap();
    // Something else each time, or only what changed would be told.
    let write = |n: u64| fos_json::from_value(fos_json::json!({"do": "file.write", "path": "big", "content": n.to_string().repeat(30_000 / n.to_string().len())})).unwrap();
    for n in 0..1500 {
        let done = rt.submit(NOW, Actor::User, write(n)).unwrap();
        assert!(matches!(done, Outcome::Done(_)), "{done:?}");
        w.door.step(rt, NOW, 0).unwrap();
    }
    let waiting = w.door.send(usize::MAX);
    assert!(waiting.len() < 65 << 20, "{} bytes", waiting.len());
    // Whoever reads on hears that everything starts again.
    assert!(waiting.starts_with(START));
    w.door.hear(w.rt.as_mut().unwrap(), NOW, b"").unwrap();
    let crowd: Vec<u8> = (100..300).flat_map(|n| say(n, hello(&format!("c{n}")).as_bytes())).collect();
    w.door.hear(w.rt.as_mut().unwrap(), NOW, &crowd).unwrap();
    let (mut lines, mut out) = (Lines::new(64 << 20), vec![]);
    while !w.door.listens() {
        out.extend(lines.read(&w.door.send(usize::MAX)));
        w.door.hear(w.rt.as_mut().unwrap(), NOW, b"").unwrap();
    }
    out.extend(lines.read(&w.door.send(usize::MAX)));
    assert_eq!(out.iter().filter(|l| matches!(l, Line::Gone(_))).count(), 200 - 64);
    assert_eq!(w.state().screens.len(), 16);
}

/// A screen elsewhere gets pictures from where its page is, whose address is a key, and from nowhere else.
#[test]
fn pictures_come_from_beside_the_page() {
    let mut w = World::new(3);
    w.open("a", None);
    w.run(20);
    let page = fos_json::json!({"type": "picture", "src": "https://pictures.test/a.png", "label": "A"});
    let save = Command::ViewSave { name: "Box".into(), tree: Some(fos_json::from_value(page).unwrap()), code: None, file: None };
    let now = NOW + w.up;
    w.rt.as_mut().unwrap().submit(now, Actor::User, save).unwrap();
    let screen = w.screens["a"].tab.screen();
    w.rt.as_mut().unwrap().submit(now, Actor::User, Command::ViewOpen { name: "Box".into(), screen }).unwrap();
    w.screens.get_mut("a").unwrap().tab.event(now, Event::Size(800, 600), b"").unwrap();
    w.run(60);
    let asked = &w.screens["a"].asked;
    assert_eq!(asked.iter().map(|r| (&*r.method, &*r.url, std::str::from_utf8(&r.body).unwrap())).collect::<Vec<_>>(), [("POST", "./picture", r#"{"from":"https://pictures.test/a.png"}"#)]);
    assert!(asked[0].only_here);
    let known = fos_json::to_string(&fos_json::to_value(w.state()));
    assert!(!known.contains("GIF89a") && w.state().effects.is_empty(), "nothing waits for it, and the log doesn't have it");
}
