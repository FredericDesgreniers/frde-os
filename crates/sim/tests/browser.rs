//! The machine in a web page: the code that takes the kernel's place there,
//! with a simulated disk, page and model.
use fos_harness::{EffectKind, Fatal};
use fos_net::Request;
use fos_sim::{disk::SimDisk, model::scripted, Rng};
use fos_log::{BlockDevice, IoError, BLOCK};
use fos_web::{Event, Machine, Sparse, SERVICES};
use serde_json::json;

const NOW: u64 = 1_800_000_000_000;

struct Page {
    m: Option<Machine<Sparse<SimDisk>>>,
    up: u64,
    /// Requests on their way.
    waiting: Vec<(u64, Request)>,
}

impl Page {
    fn new(seed: u64) -> Self {
        let m = Machine::open(Sparse::open(SimDisk::new(2049, seed), true), NOW, seed, true).ok().unwrap();
        Page { m: Some(m), up: 0, waiting: vec![] }
    }
    fn m(&mut self) -> &mut Machine<Sparse<SimDisk>> {
        self.m.as_mut().unwrap()
    }
    fn event(&mut self, e: Event, body: &[u8]) -> Result<(), Fatal> {
        let now = NOW + self.up;
        self.m().event(now, e, body)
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
        self.m = Some(Machine::open(Sparse::open(disk, false), NOW + self.up, 1, true).ok().unwrap());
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
    p.event(Event::Ask("plan my day".into()), b"").unwrap();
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

/// A suggestion does and shows exactly what typing it does, also when there was a notice.
#[test]
fn a_suggestion_is_like_typing_it() {
    let [typed, suggested] = [true, false].map(|typing| {
        let mut p = Page::new(5);
        p.m().notify("Nothing will be saved.".into());
        p.run(1);
        if typing {
            for c in "make a game".chars() {
                p.event(Event::Key(c.into()), b"").unwrap();
            }
            p.event(Event::Key("Enter".into()), b"").unwrap();
        } else {
            p.event(Event::Ask("make a game".into()), b"").unwrap();
        }
        p.run(30);
        assert_eq!(p.m().state().open_view.as_deref(), Some("Ring"));
        p.m().frame().0.to_vec()
    });
    assert!(typed == suggested);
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
        p.event(Event::Ask("send a message".into()), b"").unwrap();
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
    p.event(Event::Ask("/get localhost".into()), b"").unwrap();
    p.event(Event::Ask("/get api.tvmaze.com/shows/1 show".into()), b"").unwrap();
    for _ in 0..5 {
        p.step().unwrap();
    }
    let urls: Vec<_> = p.waiting.iter().map(|(_, r)| r.url.as_str()).collect();
    assert_eq!(urls, ["https://api.tvmaze.com/shows/1"]);
    let id = p.waiting.pop().unwrap().0;
    p.event(Event::Answer { id, status: 200, headers: vec![], truncated: false }, b"Under the Dome").unwrap();
    p.run(3);
    assert_eq!(p.m().state().files["show"].content.as_str(), "Under the Dome");
    let chat: String = p.m().state().chat.iter().map(|c| c.text.as_str()).collect();
    assert!(chat.contains("only uses services that allow it"), "{chat}");
}

/// The way to the model can't be used by writing its address.
#[test]
fn an_address_never_passes_for_one_of_ours() {
    let mut p = Page::new(7);
    let bad = ["/model", "/send", "/../../admin", "", "x"].map(|end| format!("{SERVICES}{end}"));
    for url in &bad {
        p.event(Event::Ask(format!("/get {url}")), b"").unwrap();
    }
    p.event(Event::Ask("hello".into()), b"").unwrap();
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
    p.event(Event::Ask("make a game".into()), b"").unwrap();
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
        p.event(Event::Ask("look at api.tvmaze.com/shows/1".into()), b"").unwrap();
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
        let mut disk = SimDisk::new(2049, seed);
        disk.crash_in = Some(4 + rng.below(40));
        let Ok(m) = Machine::open(Sparse::open(disk, true), NOW, seed, true) else {
            continue; // Cut during setup, which `log_chaos` is for.
        };
        let mut p = Page { m: Some(m), up: 0, waiting: vec![] };
        // Drawing isn't what this is about, and a small screen is quick.
        p.event(Event::Size(0, 0), b"").unwrap();
        let mut asked = false;
        for _ in 0..200 {
            let before = p.m().state().events;
            let went = p.step().and_then(|_| {
                if !asked {
                    p.event(Event::Ask("plan my day".into()), b"")?;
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
        let m = Machine::open(Sparse::open(Counted(disk, 0), new), NOW, 1, true).ok().unwrap();
        let Counted(disk, read) = m.into_device().into_device();
        (disk, read)
    };
    let (disk, first) = start(SimDisk::new(ALL + 1, 1), true);
    let (mut disk, second) = start(disk, false);
    assert!(first < ALL / 50 && second < ALL / 20, "{first} and {second} blocks of {ALL}");
    // Without its map it looks at everything, but only once.
    disk.rot(0);
    let mut bad = [0; BLOCK];
    disk.read(0, &mut bad).unwrap();
    bad[..600].fill(7);
    disk.write(0, &bad).unwrap();
    let (disk, third) = start(disk, false);
    let (_, fourth) = start(disk, false);
    assert!(third > ALL && fourth < ALL / 20, "{third} and {fourth} blocks of {ALL}");
}

/// The disk that remembers what was written holds the same as one that doesn't,
/// whenever the power goes, and also when its map is damaged. Saying that saved
/// data was never written is what it must not do.
#[test]
fn a_map_never_hides_what_was_saved() {
    let (mut cuts, mut rotten, mut kept) = (0, 0, 0);
    for seed in 0..400 {
        let mut rng = Rng::new(seed);
        // Not a whole number of parts.
        let mut inner = SimDisk::new(1 + 64 * 5 + 7, seed);
        inner.io_error_permille = rng.below(2) * 30;
        let mut disk = Sparse::open(inner, true);
        let blocks = disk.blocks();
        // For each block, what it may hold. One value once it's saved.
        let mut may: Vec<Vec<u8>> = vec![vec![0]; blocks as usize];
        for _ in 0..6 {
            for _ in 0..rng.below(12) {
                let at = rng.below(blocks);
                let n = 1 + rng.below((blocks - at).min(100));
                let fill = rng.below(4) as u8 * 50;
                // A write that failed may still land, in part.
                let went = disk.write(at, &vec![fill; n as usize * BLOCK]);
                let flushed = rng.below(2) == 0 && disk.flush().is_ok();
                for m in &mut may[at as usize..(at + n) as usize] {
                    m.push(fill);
                    if went.is_ok() && flushed {
                        *m = vec![fill];
                    }
                }
            }
            let mut inner = disk.into_device();
            if rng.below(2) == 0 {
                // The power goes while it finds its map, or writes.
                inner.crash_in = Some(rng.below(4));
                let mut d = Sparse::open(inner, false);
                let at = rng.below(blocks);
                if d.write(at, &vec![99; BLOCK]).and_then(|()| d.flush()).is_ok() {
                    may[at as usize] = vec![99];
                } else {
                    may[at as usize].push(99);
                }
                inner = d.into_device();
            }
            inner.crash_in = None;
            inner.power_cycle();
            cuts += 1;
            if rng.below(4) == 0 {
                inner.rot(0);
                rotten += 1;
            }
            disk = Sparse::open(inner, false);
            let mut b = vec![0; blocks as usize * BLOCK];
            while disk.read(0, &mut b).is_err() {}
            for (i, b) in b.chunks(BLOCK).enumerate() {
                // What wasn't saved may be anything after the power went, and stays that.
                if let [saved] = may[i][..] {
                    assert!(b.iter().all(|x| *x == saved), "seed {seed}: block {i} lost {saved}");
                    kept += (saved != 0) as u32;
                } else {
                    may[i] = if b.iter().all(|x| *x == b[0]) { vec![b[0]] } else { vec![1, 2] };
                }
            }
        }
    }
    assert!(cuts > 1000 && rotten > 300 && kept > 10_000, "{cuts} {rotten} {kept}");
}
