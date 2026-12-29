//! One machine in many tabs of a browser. The tabs share a disk that only one of
//! them can have, hear each other's notes, and are closed at the worst moments.
use fos_harness::{Command, State, Tour};
use fos_log::Sparse;
use fos_net::Request;
use fos_shell::{Outside, Read};
use fos_ui::Rect;
use fos_sim::{disk::SimDisk, model::scripted, Rng};
use fos_link::{Note, Wanted};
use fos_web::{Event, Machine, Tab};
use std::collections::{BTreeMap, VecDeque};

const NOW: u64 = 1_800_000_000_000;
const TOKEN: &str = "ya29.very-secret";
type Disk = Sparse<SimDisk>;

/// A browser with one place for the machine, like its locks and channels.
struct Browser {
    tabs: BTreeMap<String, (Tab<Disk>, VecDeque<String>)>,
    /// Those that the machine wants to hear about.
    watched: Vec<String>,
    disk: Option<SimDisk>,
    /// Who has the disk.
    host: Option<String>,
    up: u64,
    new: bool,
    /// Whether there is a disk that outlasts the tabs.
    durable: bool,
    /// Whether the pages can connect an account.
    connects: bool,
    trouble: BTreeMap<String, &'static str>,
    moves: u32,
    /// The model takes its time.
    slow: bool,
    late: Vec<(String, u64, String)>,
    /// What went out to the internet.
    sent: Vec<Request>,
    /// Every note there was.
    said: Vec<String>,
    /// What tabs wanted from their page.
    copied: Vec<(String, String)>,
    outside: Vec<(String, Outside)>,
    texts: BTreeMap<String, Vec<Rect>>,
    words: BTreeMap<String, Vec<Read>>,
}

impl Browser {
    fn new(seed: u64) -> Self {
        Browser {
            tabs: BTreeMap::new(), watched: vec![], disk: Some(SimDisk::new(2050, seed)), host: None, up: 0, new: true, durable: true, connects: false,
            trouble: BTreeMap::new(), moves: 0, slow: false, late: vec![], sent: vec![],
            said: vec![], copied: vec![], outside: vec![], texts: BTreeMap::new(), words: BTreeMap::new(),
        }
    }
    fn open(&mut self, name: &str, screen: Option<u64>) {
        let mut t = Tab::new(name.into(), screen);
        // Drawing isn't what this is about, and a small screen is quick.
        t.event(NOW, Event::Size(0, 0), b"").unwrap();
        if self.connects {
            t.event(NOW, Event::CanConnect, b"").unwrap();
        }
        self.tabs.insert(name.into(), (t, VecDeque::new()));
        self.host();
    }
    /// The machine stops where it is, and goes on in this tab.
    fn move_to(&mut self, name: &str) {
        let from = self.host.take().unwrap();
        let mut disk = self.tabs.get_mut(&from).unwrap().0.give().unwrap().into_device();
        disk.power_cycle();
        self.disk = Some(disk);
        self.watched.clear();
        self.host_in(name);
    }
    /// Give the disk to a tab, if nobody has it.
    fn host(&mut self) {
        let Some(name) = self.tabs.keys().next().cloned() else { return };
        self.host_in(&name);
    }
    fn host_in(&mut self, name: &str) {
        let Some(disk) = self.disk.take() else { return };
        let disk = Sparse::open(disk, std::mem::take(&mut self.new)).ok().unwrap();
        let now = NOW + self.up;
        let m = Machine::open(disk, now, 1, self.durable).unwrap_or_else(|e| panic!("{e:?} for {name}, after {} moves", self.moves));
        self.tabs.get_mut(name).unwrap().0.take(now, m).unwrap();
        (self.host, self.moves) = (Some(name.into()), self.moves + 1);
        self.pass(name);
    }
    /// Close a tab. If it had the machine, that is a power cut.
    fn close(&mut self, name: &str) {
        let (mut tab, _) = self.tabs.remove(name).unwrap();
        if self.host.as_deref() == Some(name) {
            let mut disk = tab.give().unwrap().into_device();
            disk.power_cycle();
            (self.disk, self.host) = (Some(disk), None);
            self.watched.clear();
            self.host();
        } else if self.watched.contains(&name.to_string()) {
            self.watched.retain(|n| n != name);
            let host = self.host.clone().unwrap();
            self.event(&host, Event::Gone(name.into()));
        }
    }
    /// Deliver what a tab said to all the others.
    fn pass(&mut self, from: &str) {
        let tab = &mut self.tabs.get_mut(from).unwrap().0;
        let joined = tab.joined();
        for note in tab.notes() {
            let note = fos_json::to_string(&note);
            assert!(!note.contains(TOKEN), "a sign-in went to other tabs");
            for (_, (_, inbox)) in self.tabs.iter_mut().filter(|(n, _)| *n != from) {
                inbox.push_back(note.clone());
            }
            self.said.push(note);
        }
        for name in joined {
            if self.tabs.contains_key(&name) {
                self.watched.push(name);
            } else {
                // It was closed while what it said was on its way.
                self.event(from, Event::Gone(name));
            }
        }
    }
    fn event(&mut self, name: &str, e: Event) {
        self.tabs.get_mut(name).unwrap().0.event(NOW + self.up, e, b"").unwrap();
        self.pass(name);
    }
    /// One tab hears what it was told.
    fn hear(&mut self, name: &str) {
        let now = NOW + self.up;
        while let Some(note) = self.tabs.get_mut(name).unwrap().1.pop_front() {
            self.tabs.get_mut(name).unwrap().0.event(now, Event::Note, note.as_bytes()).unwrap();
            self.pass(name);
        }
    }
    /// It hears that, and goes once around.
    fn step(&mut self, name: &str) {
        let now = NOW + self.up;
        self.hear(name);
        let out = self.tabs.get_mut(name).unwrap().0.step(now, self.up).unwrap();
        self.pass(name);
        match out.trouble {
            Some(t) => drop(self.trouble.insert(name.into(), t)),
            None => drop(self.trouble.remove(name)),
        }
        self.copied.extend(out.copied.map(|c| (name.into(), c)));
        self.outside.extend(out.outside.map(|o| (name.into(), o)));
        if let Some(texts) = out.texts {
            self.texts.insert(name.into(), texts);
        }
        if let Some(words) = out.words {
            self.words.insert(name.into(), words);
        }
        for (id, r) in out.requests {
            let reply = fos_json::from_slice(&r.body).map(|b| scripted(&b)).unwrap_or_default();
            self.late.push((name.into(), id, reply));
            self.sent.push(r);
        }
        if !self.slow {
            for (name, id, reply) in std::mem::take(&mut self.late) {
                // What was asked by a tab that is gone is answered to nobody.
                let Some((tab, _)) = self.tabs.get_mut(&name) else { continue };
                tab.event(now, Event::Answer { id, status: 200, headers: vec![], truncated: false }, reply.as_bytes()).unwrap();
                self.pass(&name);
            }
        }
        if let Some(to) = out.give {
            let disk = self.tabs.get_mut(name).unwrap().0.give().unwrap().into_device();
            self.pass(name);
            (self.disk, self.host) = (Some(disk), None);
            self.watched.clear();
            // When that one was just closed, another gets it.
            if self.tabs.contains_key(&to) { self.host_in(&to) } else { self.host() }
        }
    }
    fn run(&mut self, steps: u32) {
        for _ in 0..steps {
            self.up += 16;
            for name in self.tabs.keys().cloned().collect::<Vec<_>>() {
                self.step(&name);
            }
        }
    }
    fn keys(&mut self, name: &str, keys: &[&str]) {
        keys.iter().for_each(|k| self.event(name, Event::Key((*k).into())));
    }
    /// A note from no tab in particular, for one.
    fn slip(&mut self, name: &str, note: Note) {
        self.tabs.get_mut(name).unwrap().1.push_back(fos_json::to_string(&note));
    }
    fn command(&mut self, tab: &str, c: fos_json::Value) {
        let wanted = Wanted::User(fos_json::from_value(c).unwrap());
        let host = self.host.clone().unwrap();
        self.slip(&host, Note::Do { tab: tab.into(), n: 1000, wanted });
        self.run(2);
    }
    /// How many requests went out with the sign-in since the last time.
    fn signed(&mut self) -> usize {
        std::mem::take(&mut self.sent).iter().filter(|r| r.headers.iter().any(|(_, v)| v.contains(TOKEN))).count()
    }
    /// Where a tab shows this, for someone who only hears it.
    fn at(&self, name: &str, text: &str) -> Option<Rect> {
        self.words.get(name)?.iter().find(|w| w.text == text).map(|w| w.rect)
    }
    fn picture(&self, name: &str) -> Vec<u32> {
        self.tabs[name].0.frame().0.to_vec()
    }
    fn state(&self, name: &str) -> &State {
        self.tabs[name].0.state().unwrap()
    }
    fn shown(&self, name: &str) -> Option<&str> {
        let (tab, _) = &self.tabs[name];
        tab.state().unwrap().open_on(tab.screen().unwrap())
    }
    fn ask(&mut self, name: &str, text: &str) {
        // An app on screen would get the letters, but not with the conversation open.
        if self.tabs[name].0.state().is_some() && self.shown(name).is_some() {
            self.keys(name, &["BackTab", "Agent", "Agent"]);
        }
        text.chars().for_each(|c| self.event(name, Event::Key(c.into())));
        self.event(name, Event::Key("Enter".into()));
    }
    fn agree(&mut self) {
        // What was just said may still be on its way.
        while self.tabs.values().any(|(_, inbox)| !inbox.is_empty()) {
            for name in self.tabs.keys().cloned().collect::<Vec<_>>() {
                self.hear(&name);
            }
        }
        let host = self.state(self.host.as_ref().unwrap());
        for name in self.tabs.keys() {
            let [mine, theirs] = [self.state(name), host].map(fos_json::to_value);
            for (k, v) in mine.as_object().unwrap() {
                assert_eq!(*v, theirs[k], "{k} in {name}, with the machine in {:?}", self.host);
            }
        }
    }
}

fn google() -> Event {
    Event::Google { token: TOKEN.into(), seconds: 3600 }
}

fn two() -> Browser {
    let mut b = Browser::new(1);
    b.open("a", None);
    b.open("b", None);
    b.run(5);
    b
}

#[test]
fn every_tab_shows_the_same_machine() {
    let mut b = two();
    b.ask("a", "/write one 1");
    b.ask("b", "/write two 2");
    b.run(3);
    b.agree();
    assert_eq!(b.state("b").files.len(), 2);
    // One that comes later has everything too.
    b.open("c", None);
    b.run(3);
    b.agree();
    assert_eq!(b.state("c").files.len(), 2);
}

#[test]
fn each_tab_has_its_own_screen() {
    let mut b = two();
    b.ask("a", "make a game");
    b.run(20);
    assert_eq!((b.shown("a"), b.shown("b")), (Some("Ring"), None));
    // What you ask for opens where you asked.
    b.ask("b", "plan my day");
    b.run(20);
    assert_eq!((b.shown("a"), b.shown("b")), (Some("Ring"), Some("Today")));
    // Leaving a page in one leaves the other alone.
    b.event("b", Event::Key("F2".into()));
    b.run(5);
    assert_eq!((b.shown("a"), b.shown("b")), (Some("Ring"), None));
    b.agree();
}

/// Keys go to the app on that screen, and the answer comes back to both.
#[test]
fn an_app_works_in_a_tab_without_the_machine() {
    let mut b = two();
    b.ask("b", "make a game");
    b.run(20);
    b.event("b", Event::Key(" ".into()));
    b.run(3);
    assert_eq!(b.state("a").files["presses"].content.len(), 1);
    b.agree();
    // The model is told where it was asked, and about the other screen.
    b.slow = true;
    b.ask("b", "hello");
    b.run(3);
    let turn = *b.state("b").turns.keys().next().unwrap();
    let shown = fos_harness::model_request(b.state("b"), &[], turn, None, fos_json::Value::Null);
    assert_eq!(shown["open_view"], "Ring");
    assert_eq!(shown["screens"][0]["asked_here"], false);
    assert_eq!(shown["screens"][1]["asked_here"], true);
}

#[test]
fn what_is_refused_is_said_where_it_was_asked() {
    let mut b = two();
    let before = b.state("a").chat.len();
    b.ask("b", "/rm nothing");
    b.run(3);
    assert_eq!(b.state("b").chat.len(), before + 1);
    b.agree();
}

/// The machine goes on in another tab when its own is closed, with what was half typed there.
#[test]
fn closing_the_tab_with_the_machine_moves_it() {
    let mut b = two();
    b.ask("b", "make a game");
    b.run(20);
    b.event("b", Event::Key("Escape".into()));
    for c in "/write no".chars() {
        b.event("b", Event::Key(c.into()));
    }
    b.close("a");
    b.run(3);
    assert_eq!((b.host.as_deref(), b.shown("b")), (Some("b"), Some("Ring")));
    for c in "te x".chars() {
        b.event("b", Event::Key(c.into()));
    }
    b.event("b", Event::Key("Enter".into()));
    b.run(3);
    assert_eq!(b.state("b").files["note"].content.as_ref(), "x");
    // Nobody looks at the other screen any more.
    assert_eq!(b.state("b").screens.len(), 2);
    b.run(700);
    assert_eq!(b.state("b").screens.len(), 1);
}

/// A tab that is loaded again shows what it did, and one that is closed takes its screen along.
#[test]
fn a_tab_that_is_loaded_again_has_its_screen() {
    let mut b = two();
    b.ask("b", "make a game");
    b.run(20);
    let screen = b.tabs["b"].0.screen();
    b.close("b");
    b.open("b2", screen);
    b.run(5);
    assert_eq!((b.tabs["b2"].0.screen(), b.shown("b2")), (screen, Some("Ring")));
    // A copy of the tab wants the same screen, and gets another.
    b.open("copy", screen);
    b.run(5);
    assert_ne!(b.tabs["copy"].0.screen(), screen);
    b.close("b2");
    b.run(700);
    assert_eq!(b.state("a").screens.len(), 2);
    b.agree();
}

/// Browsers slow down tabs that nobody sees, so the machine goes to one that is seen. Not while it's busy.
#[test]
fn the_machine_moves_to_where_you_look() {
    let mut b = two();
    b.slow = true;
    b.ask("a", "plan my day");
    b.run(3);
    b.event("a", Event::Seen(false));
    b.run(10);
    assert_eq!(b.host.as_deref(), Some("a"));
    b.slow = false;
    b.run(20);
    assert_eq!((b.host.as_deref(), b.shown("a")), (Some("b"), Some("Today")));
    assert_eq!(b.state("b").chat.iter().filter(|c| c.text == "plan my day").count(), 1);
    let moves = b.moves;
    b.event("b", Event::Seen(false));
    b.run(50);
    assert_eq!(b.moves, moves, "nobody looks, so it stays");
    b.event("a", Event::Seen(true));
    b.run(10);
    assert_eq!(b.host.as_deref(), Some("a"));
    b.agree();
}

/// A tab says so when the machine doesn't answer, and does what it was told once it does.
#[test]
fn a_machine_that_sleeps_is_not_waited_for_in_silence() {
    let mut b = two();
    for wait in [100, 200] {
        b.ask("b", "/write late x");
        for _ in 0..wait {
            b.up += 16;
            b.step("b");
        }
        assert_eq!(b.trouble.contains_key("b"), wait == 200);
    }
    b.run(3);
    assert!(b.trouble.is_empty());
    assert_eq!(b.state("b").files["late"].content.as_ref(), "x");
}

/// The past is on the disk, but every tab can look at it and bring it back.
#[test]
fn every_tab_can_look_back() {
    let mut b = two();
    b.ask("a", "/write plan first");
    b.run(3);
    b.ask("a", "/write plan second");
    b.run(3);
    b.ask("b", "history");
    b.run(3);
    let picture = |b: &Browser| b.tabs["b"].0.frame().0.to_vec();
    let mut before = picture(&b);
    for _ in 0..3 {
        b.event("b", Event::Key("ArrowLeft".into()));
        b.run(6);
        let now = picture(&b);
        assert!(now != before, "nothing new to see");
        before = now;
    }
    // A machine that moves while a tab waits for an answer is asked again.
    b.event("b", Event::Key("ArrowLeft".into()));
    b.up += 16;
    b.step("b");
    b.tabs.get_mut("a").unwrap().1.clear();
    b.open("c", None);
    b.run(3);
    b.move_to("c");
    b.run(300);
    assert!(b.trouble.is_empty());
    assert!(picture(&b) != before, "nothing new to see");
    b.ask("b", "/back 100000");
    b.run(3);
    assert!(b.state("c").files.is_empty());
    b.agree();
}

/// A new tab looks back at what was open before it was there, the same as an old one.
#[test]
fn a_new_tab_sees_the_past_as_it_was() {
    let mut b = two();
    b.ask("a", "make a game");
    b.run(20);
    b.open("c", None);
    b.run(5);
    for tab in ["a", "c"] {
        // What was open then is at the bottom.
        b.event(tab, Event::Size(800, 900));
        b.ask(tab, "history");
    }
    b.run(300);
    // While the new screen was there, it was empty, so only before that they are the same.
    let mut same = vec![];
    for _ in 0..12 {
        for tab in ["a", "c"] {
            b.keys(tab, &["ArrowLeft"]);
        }
        b.run(5);
        same.push(b.picture("a") == b.picture("c"));
    }
    assert!(!same[0] && same[2..].iter().all(|s| *s), "{same:?}");
}

/// What was said before a tab opened isn't news there, wherever the machine is.
#[test]
fn a_new_tab_shows_no_old_words() {
    let new = |alone: bool| {
        let mut b = Browser::new(1);
        b.open("a", None);
        b.ask("a", "hello");
        b.run(20);
        b.open("c", Some(0));
        b.run(1);
        if alone {
            b.close("c");
            b.close("a");
            b.open("c", Some(0));
        }
        b.keys("c", &["Escape"]);
        b.run(100);
        b.picture("c")
    };
    assert!(new(true) == new(false));
}

/// A search from there finds the same as one in the tab with the disk. These screens are as low as
/// a phone's on its side, where the welcome doesn't hide the page.
#[test]
fn every_tab_can_search_the_past() {
    let mut b = two();
    b.ask("a", "/write plan first");
    b.run(3);
    // To the field for searching, and then to its button.
    let keys = ["Tab", "Tab", "Tab", "w", "r", "o", "t", "e", "Tab", "Enter"];
    for tab in ["a", "b"] {
        b.ask(tab, "history");
    }
    b.run(100);
    let mut before = vec![];
    for key in keys {
        before = b.picture("a");
        for tab in ["a", "b"] {
            b.event(tab, Event::Key(key.into()));
        }
        b.run(100);
    }
    assert!(b.picture("a") != before, "the search showed nothing");
    assert!(b.picture("b") == b.picture("a"));
    // The same search later finds more, further down.
    for tab in ["a", "b"] {
        b.event(tab, Event::Pan(160, 100, 0, 200));
    }
    b.command("b", fos_json::json!({"do": "file.write", "path": "more", "content": "x"}));
    b.run(100);
    before = b.picture("a");
    for tab in ["a", "b"] {
        b.keys(tab, &["Enter"]);
    }
    b.run(100);
    assert!(b.picture("a") != before, "nothing more was found");
    assert!(b.picture("b") == b.picture("a"));
}

/// Leaving a view is said once, however long the machine takes to hear it.
#[test]
fn a_view_is_left_once() {
    let mut b = two();
    b.ask("b", "make a game");
    b.run(20);
    assert_eq!(b.shown("b"), Some("Ring"));
    b.event("b", Event::Key("F2".into()));
    for _ in 0..5 {
        b.up += 16;
        b.step("b");
    }
    let said = b.tabs["a"].1.iter().filter(|n| n.contains("view.close")).count();
    assert_eq!((said, b.shown("b")), (1, Some("Ring")));
    b.run(3);
    assert_eq!(b.shown("b"), None);
    // And again the next time.
    b.ask("b", "/open Ring");
    b.run(3);
    b.event("b", Event::Key("F2".into()));
    b.run(3);
    assert_eq!(b.shown("b"), None);
}

/// What someone asks while there is no machine to hear it is done once there is.
#[test]
fn nothing_asked_between_machines_is_lost() {
    let mut b = two();
    b.open("c", None);
    b.run(3);
    // The machine has left one tab, and isn't in another yet.
    let disk = b.tabs.get_mut("a").unwrap().0.give().unwrap().into_device();
    b.pass("a");
    (b.disk, b.host) = (Some(disk), None);
    b.watched.clear();
    for name in ["b", "c"] {
        b.hear(name);
        b.ask(name, &format!("/write between-{name} x"));
    }
    b.host_in("b");
    b.run(100);
    assert!(b.state("b").files.contains_key("between-b"));
    assert!(b.state("b").files.contains_key("between-c"));
    b.agree();
}

/// Without a disk that lasts, the machine can't go anywhere, and every tab says so.
#[test]
fn a_machine_without_a_disk_stays() {
    let [kept, lost] = [true, false].map(|durable| {
        let mut b = Browser::new(1);
        b.durable = durable;
        b.open("a", None);
        b.open("b", None);
        b.run(100);
        let picture = b.picture("b");
        b.event("a", Event::Seen(false));
        b.run(10);
        (b.host.unwrap(), picture)
    });
    assert_eq!((kept.0.as_str(), lost.0.as_str()), ("b", "a"));
    assert!(kept.1 != lost.1);
}

/// The machine only moves when nothing would be lost, also not the last moves of a game.
#[test]
fn a_game_goes_on_where_it_was() {
    for wait in 0..20 {
        let mut b = two();
        b.ask("a", "make a game");
        b.run(20 + wait);
        b.event("a", Event::Seen(false));
        let mut last = 0;
        while b.host.as_deref() == Some("a") {
            last = b.state("a").events;
            b.up += 16;
            b.step("b");
            b.step("a");
            assert!(b.up < 5000, "it never moved");
        }
        assert!(b.state("b").events > last, "after {wait}: {} is less than {last}", b.state("b").events);
    }
}

/// A tab that nobody sees passes the machine on when it gets it.
#[test]
fn a_hidden_heir_passes_it_on() {
    let mut b = two();
    b.open("c", None);
    b.event("b", Event::Seen(false));
    b.run(3);
    b.close("a");
    assert_eq!(b.host.as_deref(), Some("b"));
    b.run(10);
    assert_eq!(b.host.as_deref(), Some("c"));
}

/// The machine knows from its first step in another tab that there is no network.
#[test]
fn no_network_moves_along() {
    let mut b = two();
    for name in ["a", "b"] {
        b.event(name, Event::Online(false));
    }
    b.run(3);
    b.close("a");
    b.ask("b", "hello");
    b.run(5);
    assert!(b.sent.is_empty());
    b.event("b", Event::Online(true));
    b.run(5);
    assert!(!b.sent.is_empty());
}

/// A machine that doesn't know a tab says so, and then that joins again.
#[test]
fn a_forgotten_tab_comes_back() {
    let mut b = two();
    b.event("a", Event::Gone("b".into()));
    b.ask("b", "/write one x");
    b.run(300);
    assert!(b.trouble.is_empty());
    b.ask("b", "/write two x");
    b.run(3);
    assert!(b.state("a").files.contains_key("two"));
    b.agree();
}

/// What a tab says to the person until they press a key: that something was
/// refused, or that nobody knows whether it was done.
#[test]
fn a_tab_says_what_became_of_it() {
    // Who asked shows nowhere else, because nothing is open.
    let refused = |by: &str| {
        let mut b = two();
        b.ask(by, "/open nothing");
        b.run(100);
        b
    };
    let lost = |ask: bool| {
        let mut b = two();
        b.run(3);
        if ask {
            b.ask("b", "/write maybe x");
            b.tabs.get_mut("a").unwrap().1.clear();
        }
        b.close("a");
        b.run(100);
        b
    };
    for (mut told, mut not) in [(refused("b"), refused("a")), (lost(true), lost(false))] {
        assert!(told.picture("b") != not.picture("b"));
        for b in [&mut told, &mut not] {
            b.event("b", Event::Key("Escape".into()));
            b.run(100);
        }
        assert!(told.picture("b") == not.picture("b"));
    }
}

/// A new tab that gets the machine first leaves the others their screens.
#[test]
fn a_new_tab_takes_nobodys_screen() {
    let mut b = two();
    b.ask("a", "make a game");
    b.run(20);
    b.open("0", None);
    // Not one that joined gets it, but the one that just opened.
    let mut disk = b.tabs.get_mut("a").unwrap().0.give().unwrap().into_device();
    disk.power_cycle();
    (b.disk, b.host) = (Some(disk), None);
    b.watched.clear();
    b.host_in("0");
    b.run(100);
    assert_eq!((b.shown("0"), b.shown("a"), b.shown("b")), (None, Some("Ring"), None));
    b.agree();
    // When everyone was gone, the first one goes on with what was there, also when it's no longer new.
    for name in ["b", "0", "a"] {
        b.close(name);
        if b.tabs.is_empty() {
            break;
        }
        b.run(3);
    }
    b.open("x", None);
    assert_eq!(b.shown("x"), Some("Ring"));
    b.run(700);
    b.open("y", b.tabs["x"].0.screen());
    b.run(5);
    assert_eq!((b.shown("x"), b.shown("y")), (Some("Ring"), None));
}

/// What the agent says shows in every tab while its answer is still coming.
#[test]
fn every_tab_hears_the_agent_speak() {
    let mut b = two();
    b.slow = true;
    b.ask("b", "hello");
    b.run(4);
    let id = b.late[0].1;
    // Still, so that only the words can change the picture.
    b.run(80);
    // Above the pill, where the light in it doesn't reach.
    let above = |b: &Browser| {
        let (frame, w) = b.tabs["b"].0.frame();
        frame[..frame.len() - (90 * w) as usize].to_vec()
    };
    let quiet = above(&b);
    b.run(5);
    assert!(above(&b) == quiet);
    b.tabs.get_mut("a").unwrap().0.event(NOW + b.up, Event::Part { id }, br#"{"say": "These are the first words"#).unwrap();
    b.run(20);
    assert!(above(&b) != quiet);
}

/// Two apps that run at once don't push everything else out of what just happened.
#[test]
fn two_games_keep_two_lines() {
    let mut b = two();
    let code = "let n = 0; let every = 20; function tick() { n++ } function view() { return {type: \"text\", text: `${n}`} }";
    for (tab, name) in [("a", "one"), ("b", "two")] {
        b.command("b", fos_json::json!({"do": "view.save", "name": name, "code": code}));
        b.ask(tab, &format!("/open {name}"));
    }
    b.run(3);
    let lines = b.state("a").recent.len();
    b.run(300);
    assert!(b.state("a").recent.len() <= lines + 2, "{:?}", b.state("a").recent);
    assert!(b.state("b").views.values().all(|v| v.vars["n"].as_u64() > Some(100)));
    b.agree();
}

/// What was half typed stays when the machine goes to another tab.
#[test]
fn half_a_request_stays_where_it_was_typed() {
    let mut b = two();
    b.keys("a", &["/", "w", "r", "i", "t", "e", " ", "n"]);
    b.event("a", Event::Seen(false));
    while b.host.as_deref() == Some("a") {
        b.up += 16;
        b.step("a");
        assert!(b.up < 5000, "it never moved");
    }
    b.keys("a", &["o", "w", " ", "x", "Enter"]);
    b.run(5);
    assert_eq!((b.host.as_deref(), b.state("b").files["now"].content.as_ref()), (Some("b"), "x"));
}

/// A tab whose screen went to another one shows its new screen, not the old one.
#[test]
fn a_new_screen_shows_what_is_on_it() {
    let mut b = two();
    b.ask("b", "make a game");
    b.run(20);
    let was = b.tabs["b"].0.screen();
    b.event("a", Event::Gone("b".into()));
    b.open("c", None);
    b.run(3);
    assert_eq!((b.tabs["c"].0.screen(), b.shown("c")), (was, Some("Ring")));
    // Only when it does something does it hear that it was forgotten.
    b.event("b", Event::Key("F1".into()));
    b.ask("b", "/write x x");
    b.run(100);
    assert_eq!((b.tabs["b"].0.screen() == was, b.shown("b")), (false, None));
    // Both are on a screen of their own with the same view.
    b.ask("b", "/open Ring");
    b.run(5);
    assert_eq!((b.shown("b"), b.shown("c")), (Some("Ring"), Some("Ring")));
    b.keys("b", &["Escape", "F2"]);
    b.run(5);
    assert_eq!((b.shown("b"), b.shown("c")), (None, Some("Ring")));
}

/// Of several screens that nobody has, a tab that is loaded again gets its own.
#[test]
fn a_tab_finds_its_own_screen() {
    let mut b = two();
    b.open("c", None);
    b.run(3);
    b.ask("b", "make a game");
    b.ask("c", "plan my day");
    b.run(20);
    let [game, day] = ["b", "c"].map(|n| b.tabs[n].0.screen());
    b.close("b");
    b.close("c");
    b.open("c2", day);
    b.run(3);
    b.open("b2", game);
    b.run(3);
    assert_eq!((b.shown("b2"), b.shown("c2")), (Some("Ring"), Some("Today")));
}

/// A screen that was used again stays as long as one that was left for the first time.
#[test]
fn a_screen_waits_from_when_it_was_last_left() {
    let mut b = two();
    let screen = b.tabs["b"].0.screen();
    b.close("b");
    b.run(300);
    b.open("b2", screen);
    b.run(100);
    b.close("b2");
    b.run(300);
    assert!(b.state("a").screens.contains_key(&screen.unwrap()));
    b.run(400);
    assert!(!b.state("a").screens.contains_key(&screen.unwrap()));
}

/// Joining takes one question, and asking twice changes nothing.
#[test]
fn a_tab_joins_once() {
    let mut b = two();
    b.open("c", None);
    b.run(100);
    let hello = Note::Hello { tab: "c".into(), screen: None, seen: true };
    let hellos = |b: &Browser, tab: &str| b.said.iter().filter(|n| n.starts_with("{\"hello\"") && n.contains(&format!("\"{tab}\""))).count();
    assert_eq!((hellos(&b, "b"), hellos(&b, "c")), (1, 1));
    b.slip("a", hello);
    b.run(3);
    assert_eq!(b.watched, ["b", "c"]);
    assert_eq!(b.state("a").screens.len(), 3);
}

/// A clock on the page moves in every tab, though nothing happens that the log would know.
#[test]
fn a_clock_moves_in_every_tab() {
    let mut b = two();
    let code = "let every = 100; function tick() {} function view() { return {type: \"text\", text: `${Math.floor(Date.now() / 100)}`} }";
    b.command("b", fos_json::json!({"do": "view.save", "name": "clock", "code": code}));
    b.ask("b", "/open clock");
    b.run(500);
    assert_eq!(b.shown("b"), Some("clock"));
    // Within one second, because everything is drawn anew after it.
    while !(NOW + b.up).is_multiple_of(1000) {
        b.up += 8;
    }
    b.run(5);
    // Only the page, because the pill may move by itself.
    let page = |b: &Browser| b.picture("b")[..320 * 160].to_vec();
    let (events, before) = (b.state("a").events, page(&b));
    b.run(30);
    assert_eq!(b.state("a").events, events);
    assert!(page(&b) != before);
}

/// What a tab says while its machine is lost is said again, also that a view was left.
#[test]
fn leaving_a_view_outlasts_the_machine() {
    // Whether it goes to that tab or stays elsewhere.
    for to in ["a", "b"] {
        let mut b = two();
        b.ask("b", "make a game");
        b.run(20);
        b.event("b", Event::Key("F2".into()));
        b.up += 16;
        b.step("b");
        assert!(b.tabs["a"].1.iter().any(|n| n.contains("view.close")));
        b.tabs.get_mut("a").unwrap().1.clear();
        assert_eq!(b.shown("b"), Some("Ring"));
        b.move_to(to);
        b.run(20);
        assert_eq!(b.shown("b"), None);
    }
}

/// Someone who did something in a new tab isn't moved to another screen.
#[test]
fn a_new_tab_keeps_the_screen_it_used() {
    let mut b = two();
    b.ask("a", "make a game");
    b.run(20);
    b.open("0", None);
    let disk = b.tabs.get_mut("a").unwrap().0.give().unwrap().into_device();
    (b.disk, b.host) = (Some(disk), None);
    b.watched.clear();
    b.host_in("0");
    b.ask("0", "/write mine x");
    b.run(20);
    assert_eq!((b.shown("0"), b.shown("a")), (Some("Ring"), None));
    assert_ne!(b.tabs["0"].0.screen(), b.tabs["a"].0.screen());
}

/// What only the page can do is asked of the page in which someone wants it.
#[test]
fn every_tab_reaches_its_own_page() {
    let mut b = two();
    for tab in ["a", "b"] {
        b.keys(tab, &["h", "e", "y", "All", "Cut"]);
        b.run(1);
        assert_eq!(std::mem::take(&mut b.copied), [(tab.to_string(), "hey".to_string())]);
    }
    // It knows where to type, also after a change.
    // What was said on the way there has to be gone.
    b.run(800);
    assert!(!b.texts["b"].is_empty() && b.texts["a"] == b.texts["b"]);
    let tree = fos_json::json!({"type": "input", "name": "who", "label": "Who"});
    b.command("b", fos_json::json!({"do": "view.save", "name": "Form", "tree": tree}));
    b.ask("b", "/open Form");
    b.run(200);
    // Home has wider ones that fill the prompt, but an input is always this high.
    let field = |tab: &str| b.texts[tab].iter().any(|r| r.w > 250 && r.h == 40);
    assert!(!field("a") && field("b"), "{:?}", b.texts);
}

/// Every tab asks for the account that something waits for, and each can answer.
#[test]
fn any_tab_can_answer_for_the_account() {
    for yes in [true, false] {
        let mut b = Browser::new(1);
        // Pages say that they can connect it before their tab knows anything.
        b.connects = true;
        b.open("a", None);
        b.open("b", None);
        b.run(5);
        b.ask("a", "/install Calendar");
        b.run(60);
        assert_eq!(b.signed(), 0);
        // One that never joined answers for nobody.
        b.slip("a", Note::Do { tab: "x".into(), n: 1, wanted: Wanted::User(Command::AccountSkip { account: "google".into() }) });
        b.run(60);
        let label = if yes { "Connect Google" } else { "Not now" };
        assert!(b.at("a", label).is_some());
        let r = b.at("b", label).expect("the other tab asks too");
        b.event("b", Event::Click(r.x + r.w / 2, r.y + r.h / 2));
        b.run(5);
        if yes {
            assert_eq!(std::mem::take(&mut b.outside), [("b".to_string(), Outside::Connect)]);
            // The page tells the others.
            ["b", "a"].iter().for_each(|tab| b.event(tab, google()));
        }
        b.run(60);
        assert_eq!(b.signed() > 0, yes);
        assert!(["a", "b"].iter().all(|tab| b.at(tab, label).is_none()));
        assert!(b.outside.is_empty() && b.state("a").effects.is_empty());
        // The log says whose answer it was.
        assert_eq!(b.said.iter().any(|n| n.contains(r#""by":"user""#) && n.contains("effect_resolved")), !yes);
        b.agree();
    }
}

/// The agent can give the answer too. The app hears it where it is, and what the agent does next is where it was asked.
#[test]
fn an_agent_goes_on_without_the_account_on_its_own_screen() {
    let mut b = Browser::new(1);
    b.connects = true;
    b.open("a", None);
    b.open("b", None);
    b.run(5);
    b.ask("a", "/install Calendar");
    b.run(3);
    b.ask("a", "/open Calendar");
    b.run(60);
    assert!(b.at("a", "Not now").is_some());
    b.slow = true;
    b.ask("b", "never mind my calendar");
    b.run(3);
    let commands = fos_json::json!([{"do": "account.skip", "account": "google"}, {"do": "view.open", "name": "Calendar"}]);
    b.late[0].2 = fos_json::json!({"say": "", "done": true, "commands": commands}).to_string();
    b.slow = false;
    b.run(60);
    assert_eq!((b.shown("a"), b.shown("b")), (Some("Calendar"), Some("Calendar")));
    assert!(b.at("a", "Not now").is_none() && b.state("a").effects.is_empty());
}

/// A tab without the machine has the proof as well, and says no more than that allows.
#[test]
fn every_tab_says_whether_it_connected() {
    let shows = |proof: bool, says: bool| {
        let mut b = two();
        if proof {
            b.event("b", google());
        }
        b.event("b", Event::Connected(says));
        b.run(100);
        b.picture("b")
    };
    let [no, unproven, proven] = [(false, false), (false, true), (true, true)].map(|(p, s)| shows(p, s));
    assert!(no == unproven && no != proven);
}

/// The tour ends once, however long the machine takes to hear it, and again the next time.
#[test]
fn the_tour_ends_once() {
    let mut b = two();
    for _ in 0..2 {
        b.command("b", fos_json::json!({"do": "tour", "on": true}));
        for what in ["Make a grocery list I can tick off, with milk, eggs and bread", "", "Add what's missing for pancakes", "Take that back"] {
            if what.is_empty() {
                b.keys("b", &["Tab", "Enter", "BackTab", "Agent"]);
            } else {
                what.chars().for_each(|c| b.event("b", Event::Key(c.into())));
                b.keys("b", &["Enter"]);
            }
            b.run(20);
        }
        assert_eq!(b.state("b").tour, Some(Tour::Look));
        b.said.clear();
        b.keys("b", &["Agent"]);
        for _ in 0..5 {
            b.up += 16;
            b.step("b");
        }
        assert_eq!(b.said.iter().filter(|n| n.contains("\"tour\"") && n.starts_with("{\"do\"")).count(), 1);
        // The machine stops before it hears that, so it's said again.
        b.tabs.get_mut("a").unwrap().1.clear();
        b.move_to("a");
        b.run(20);
        assert_eq!(b.state("b").tour, None);
        b.keys("b", &["Agent"]);
        b.command("b", fos_json::json!({"do": "view.delete", "name": "Groceries"}));
    }
}

/// However much another tab asks for at once, it gets little.
#[test]
fn a_search_from_a_tab_is_limited() {
    let mut b = two();
    for n in 0..130 {
        let write = fos_json::json!({"do": "file.write", "path": format!("f{}", n % 9), "content": n.to_string()});
        b.slip("a", Note::Do { tab: "b".into(), n: 1000 + n, wanted: Wanted::User(fos_json::from_value(write).unwrap()) });
    }
    b.run(3);
    b.said.clear();
    b.slip("a", fos_json::from_value(fos_json::json!({"ask": {"tab": "b", "about": {"find": {"text": "wrote", "before": null, "most": 1_000_000}}}})).unwrap());
    b.run(3);
    let told: fos_json::Value = b.said.iter().find(|n| n.starts_with("{\"told\"")).map(|n| fos_json::from_str(n).unwrap()).unwrap();
    assert_eq!(told["told"]["answer"]["found"][0].as_array().unwrap().len(), 100);
}

#[test]
fn there_is_a_limit_to_tabs() {
    let mut b = Browser::new(1);
    for n in 0..20 {
        b.open(&format!("{n:02}"), None);
    }
    b.run(300);
    let (host, full) = (b.host.clone().unwrap(), b.trouble.len());
    assert_eq!((b.state(&host).screens.len(), full), (16, 4));
    assert!(b.trouble.values().all(|t| t.contains("too many places")));
    // Closing some makes room.
    for n in 1..5 {
        b.close(&format!("{n:02}"));
    }
    b.run(1000);
    assert!(b.trouble.is_empty());
    b.agree();
    // One that had to wait knows that it no longer does.
    b.ask("19", "/write x x");
    for _ in 0..200 {
        b.up += 16;
        b.step("19");
    }
    assert!(b.trouble["19"].contains("doesn't answer"));
}

/// Tabs come and go, also the one with the machine and also halfway through its
/// work. Nothing that was confirmed is lost, nothing is done twice, and in the
/// end everyone agrees.
fn chaos(seeds: std::ops::Range<u64>) {
    let (mut moves, mut lost) = (0, 0);
    for seed in seeds {
        let mut rng = Rng::new(seed);
        let mut b = Browser::new(seed);
        b.open("t0", None);
        b.event("t0", google());
        b.run(3);
        let mut sure = Vec::new();
        for n in 1..60 {
            let names: Vec<String> = b.tabs.keys().cloned().collect();
            let name = rng.pick(&names).clone();
            match rng.below(8) {
                0 | 1 if names.len() < 6 => {
                    b.open(&format!("t{n}"), (rng.below(2) == 0).then(|| rng.below(5)));
                    b.event(&format!("t{n}"), google());
                }
                2 if names.len() > 1 => b.close(&name),
                3 => b.event(&name, Event::Seen(rng.below(2) == 0)),
                4 => {
                    // Closed before the note is even delivered.
                    b.ask(&name, &format!("/write maybe{n} x"));
                    if names.len() > 1 {
                        let host = b.host.clone().unwrap();
                        b.close(&host);
                        lost += 1;
                    }
                }
                5 => b.ask(&name, "make a game"),
                6 => b.event(&name, Event::Key(rng.pick(&["F1", "F2", " ", "Escape"]).to_string())),
                _ => {
                    b.run(3);
                    if b.tabs[&name].0.state().is_some() {
                        b.ask(&name, &format!("/timer 9999 sure{n}"));
                        b.run(3);
                        sure.push(format!("sure{n}"));
                    }
                }
            }
            b.slow = rng.below(3) == 0;
            for _ in 0..rng.below(4) {
                b.up += rng.below(100);
                // They don't all get the same time.
                for name in b.tabs.keys().cloned().collect::<Vec<_>>() {
                    if rng.below(3) > 0 && b.tabs.contains_key(&name) {
                        b.step(&name);
                    }
                }
            }
        }
        b.slow = false;
        b.run(150);
        b.agree();
        let s = b.state(b.host.as_ref().unwrap());
        let mut labels: Vec<_> = s.timers.values().map(|t| t.label.clone()).collect();
        labels.sort();
        sure.sort();
        assert_eq!(labels, sure, "seed {seed}");
        assert!(s.turns.is_empty(), "seed {seed}");
        let mut screens: Vec<_> = b.tabs.values().map(|(t, _)| t.screen().unwrap()).collect();
        screens.sort();
        screens.dedup();
        assert_eq!(screens.len(), b.tabs.len(), "seed {seed}: two tabs share a screen");
        assert!(b.trouble.is_empty(), "seed {seed}: {:?}", b.trouble);
        moves += b.moves;
        // Wherever it ended up, it's still signed in.
        b.signed();
        let host = b.host.clone().unwrap();
        b.ask(&host, "/install Calendar");
        b.run(3);
        assert!(b.signed() > 0, "seed {seed}: the sign-in got lost");
    }
    assert!(moves > 50 && lost > 10, "only {moves} moves and {lost} lost tabs");
}
#[test]
fn chaos_a() {
    chaos(0..10);
}
#[test]
fn chaos_b() {
    chaos(10..20);
}
#[test]
fn chaos_c() {
    chaos(20..30);
}
#[test]
fn chaos_d() {
    chaos(30..40);
}

/// Every page hands the sign-in to its own tab, and only the machine uses it. It
/// is in no note to another tab, and lasts as long after a move.
#[test]
fn a_sign_in_goes_where_the_machine_goes() {
    let mut b = two();
    // A tab that was open for hours, because its clock doesn't start again.
    b.up += 20_000_000;
    b.run(3);
    b.event("b", google());
    b.event("a", google());
    b.run(1);
    b.ask("b", "/install Calendar");
    b.run(3);
    b.agree();
    assert!(b.signed() > 0);
    // It moves while an app asks, and goes on right away.
    b.slow = true;
    b.ask("b", "/install Mail");
    b.run(3);
    assert!(b.signed() > 0);
    b.close("a");
    assert_eq!(b.host.as_deref(), Some("b"));
    b.run(5);
    assert!(b.signed() > 0, "it wasn't signed in after the move");
    assert!(!fos_json::to_string(b.state("b")).contains(TOKEN));
    // The hour goes on too. The apps look again every 10 minutes.
    b.slow = false;
    b.run(5);
    b.signed();
    let mut minutes = 0;
    loop {
        b.up += 660_000;
        b.run(5);
        if b.signed() == 0 {
            break;
        }
        minutes += 11;
        assert!(minutes < 60, "it's still signed in after an hour");
    }
    assert_eq!(minutes, 55);
}

/// Notes are checked like anything from outside: junk, notes out of order, and
/// ones that only the machine may send change nothing here.
#[test]
fn a_hostile_tab_changes_nothing() {
    let mut b = two();
    b.ask("a", "/write one 1");
    b.run(3);
    let state = fos_json::to_string(b.state("a"));
    let before = b.state("a").clone();
    let fake = Note::Welcome { tab: "a".into(), screen: 7, state: Box::default(), saying: None, durable: true };
    let stranger = Note::Do { tab: "x".into(), n: 1, wanted: Wanted::User(Command::FileDelete { path: "one".into() }) };
    let bad = [
        "".into(), "{}".into(), "[1]".into(), "\0".into(), state,
        fos_json::to_string(&fake),
        fos_json::to_string(&stranger),
        r#"{"events":{"after":0,"events":[],"beat":1,"saying":null}}"#.into(),
        r#"{"seen":{"tab":"x","seen":true}}"#.into(),
        r#"{"did":{"tab":"a","n":1,"refused":"no"}}"#.into(),
        r#"{"do":{"tab":"b","n":1,"wanted":{"user":{"do":"format.disk"}}}}"#.into(),
    ];
    for note in bad {
        b.tabs.get_mut("a").unwrap().1.push_back(note);
    }
    b.run(5);
    assert_eq!(b.state("a"), &before);
    // A made-up screen number isn't kept.
    let hello = fos_json::to_string(&Note::Hello { tab: "y".into(), screen: Some(u64::MAX), seen: false });
    b.tabs.get_mut("a").unwrap().1.push_back(hello);
    b.run(3);
    assert_eq!(b.state("a").screens.keys().copied().collect::<Vec<_>>(), [0, 1, 2]);
    // One that missed something starts from the state again.
    b.ask("a", "/write missed x");
    b.tabs.get_mut("b").unwrap().1.clear();
    b.ask("a", "/write heard x");
    b.run(3);
    b.agree();
}

/// Every tab gets the streets for itself, also one without the machine, and they
/// all show the map where someone moved it.
#[test]
fn a_map_is_the_same_in_every_tab() {
    let mut b = two();
    b.command("b", fos_json::json!({"do": "view.save", "name": "Trip", "tree": {"type": "map", "center": [48.86, 2.35], "zoom": 6}}));
    for tab in ["a", "b"] {
        let screen = b.tabs[tab].0.screen().unwrap();
        b.command("b", fos_json::json!({"do": "view.open", "name": "Trip", "screen": screen}));
    }
    b.slow = true;
    b.event("a", Event::Size(700, 700));
    b.event("b", Event::Size(700, 700));
    // What it asked for before got nothing back, so it waits a while.
    for _ in 0..20 {
        b.up += 1000;
        b.run(1);
    }
    let asks = |tab: &str| b.late.iter().any(|(t, id, _)| t == tab && *id >= 1 << 52);
    assert!(asks("a") && asks("b"));
    b.event("b", Event::Zoom(350, 250, 100));
    b.run(120);
    b.agree();
    for tab in ["a", "b"] {
        assert!((b.state(tab).views["Trip"].maps["map"].0.zoom - 7.0).abs() < 0.001);
    }
}
