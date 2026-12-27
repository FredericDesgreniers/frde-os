//! The past must be exactly what happened: through snapshots, archiving,
//! thinning, restarts and power cuts. And it must stay quick and small.
use fos_harness::*;
use fos_log::{BlockDevice, IoError, BLOCK};
use fos_sim::Rng;
use std::collections::BTreeMap;

/// A disk that never fails, for long runs.
struct Mem {
    bytes: Vec<u8>,
    writes: u64,
}
impl Mem {
    fn new(blocks: usize) -> Mem {
        Mem { bytes: vec![0; blocks * BLOCK], writes: 0 }
    }
}
impl BlockDevice for Mem {
    fn blocks(&self) -> u64 {
        (self.bytes.len() / BLOCK) as u64
    }
    fn read(&mut self, b: u64, buf: &mut [u8]) -> Result<(), IoError> {
        let at = b as usize * BLOCK;
        buf.copy_from_slice(&self.bytes[at..at + buf.len()]);
        Ok(())
    }
    fn write(&mut self, b: u64, buf: &[u8]) -> Result<(), IoError> {
        let at = b as usize * BLOCK;
        self.bytes[at..at + buf.len()].copy_from_slice(buf);
        self.writes += buf.len() as u64;
        Ok(())
    }
    fn flush(&mut self) -> Result<(), IoError> {
        Ok(())
    }
}

const GAME: &str = "let state = {best: 0, seen: []}; let every = 100, x = 0, trail = [];
function tick() { x = (x * 7 + 3) % 1000; trail.push(x); if (trail.length > 12) trail.shift(); if (x === 5) os({do: 'theme.set', name: 'light'}) }
function key(k) { state.best++; if (state.best % 5 === 0) os({do: 'file.write', path: 'best', content: `${state.best}`}) }
function event(e) { state.seen.push(e.type); if (state.seen.length > 5) state.seen.shift() }
function view() { return {type: 'text', text: `${x}`} }";

type Seen = BTreeMap<u64, String>;

fn text(s: &State) -> String {
    serde_json::to_string(s).unwrap()
}

fn open(disk: Mem, now: u64) -> Runtime<Mem> {
    Runtime::open(disk, now).ok().unwrap().0
}

/// A day at this computer: mostly a game that ticks, and now and then something else.
fn live(rt: &mut Runtime<Mem>, rng: &mut Rng, now: &mut u64, steps: u64, seen: &mut Seen) {
    for _ in 0..steps {
        *now += 1 + rng.below(110);
        let path = format!("note {}", rng.below(12));
        match rng.below(120) {
            0 => {
                let content = (0..rng.below(400)).map(|_| format!("line {}\n", rng.below(9999))).collect();
                rt.submit(*now, Actor::User, Command::FileWrite { path, content }).unwrap();
            }
            1..=3 => {
                // A small change to a file that may be large.
                let old = rt.state().files.get(&path).map_or(String::new(), |f| f.content.to_string());
                let mut lines: Vec<&str> = old.lines().collect();
                let at = rng.below(lines.len() as u64 + 1) as usize;
                lines.insert(at, "changed é");
                rt.submit(*now, Actor::User, Command::FileWrite { path, content: lines.join("\n") }).unwrap();
            }
            4 => drop(rt.submit(*now, Actor::User, Command::FileDelete { path }).unwrap()),
            5 => drop(rt.submit(*now, Actor::User, Command::TimerSet { secs: 1 + rng.below(90), label: "tea".into() }).unwrap()),
            6..=9 => drop(rt.submit(*now, Actor::User, Command::AppKey { name: "game".into(), key: "a".into() }).unwrap()),
            10 if rng.below(8) == 0 => drop(rt.submit(*now, Actor::User, Command::ViewClose {}).unwrap()),
            11 => drop(rt.submit(*now, Actor::User, Command::ViewOpen { name: "game".into() }).unwrap()),
            _ => {}
        }
        rt.pump(*now).unwrap();
        if rt.settled() && rng.below(6) == 0 {
            seen.insert(rt.state().events, text(rt.state()));
        }
    }
}

fn start(blocks: usize, now: u64) -> Runtime<Mem> {
    let disk = Runtime::format(Mem::new(blocks), 1).unwrap();
    let mut rt = open(disk, now);
    let save = Command::ViewSave { name: "game".into(), tree: None, code: Some(GAME.into()) };
    assert!(matches!(rt.submit(now, Actor::User, save).unwrap(), Outcome::Done(_)));
    rt.submit(now, Actor::User, Command::ViewOpen { name: "game".into() }).unwrap();
    rt
}

/// Every remembered moment is either exactly as it was, or, where ticks were
/// merged, a moment shortly before it that was.
fn check(rt: &mut Runtime<Mem>, seen: &Seen, what: &str) -> (usize, usize) {
    let (first, _) = rt.oldest().expect("some history");
    let (mut exact, mut merged) = (0, 0);
    for (n, was) in seen.range(first..) {
        let past = rt.past(Moment::Event(*n)).unwrap_or_else(|| panic!("{what}: event {n} is missing, history starts at {first}"));
        assert!(past.events <= *n, "{what}: event {n} gave a later one");
        if past.events == *n {
            assert!(text(&past) == *was, "{what}: event {n} isn't as it was:\n{}\n{was}", text(&past));
            exact += 1;
        } else {
            merged += 1;
            if let Some(was) = seen.get(&past.events) {
                assert!(text(&past) == *was, "{what}: event {} isn't as it was", past.events);
            }
        }
    }
    (exact, merged)
}

fn the_past_is_what_happened(seeds: std::ops::Range<u64>) {
    let mut thinned = 0;
    for seed in seeds {
        let mut rng = Rng::new(seed);
        let mut now = 1_800_000_000_000;
        // Small, so that everything moves through all of history.
        let mut rt = start(if seed % 2 == 0 { 1200 } else { 2048 }, now);
        let mut seen = Seen::new();
        for part in 0..5 {
            live(&mut rt, &mut rng, &mut now, 12_000, &mut seen);
            let (exact, merged) = check(&mut rt, &seen, &format!("seed {seed} part {part}"));
            let (used, oldest) = (rt.log().history().used(), rt.oldest());
            println!("seed {seed}: {} events, gen {}, oldest {:?}, exact {exact}, merged {merged}, history {used:?}", rt.state().events, rt.log().generation(), oldest);
            assert!(exact > 100, "seed {seed}: only {exact} exact moments");
            thinned += (merged > 0) as u32;
            now += 1000;
            rt = open(rt.into_device(), now);
        }
        assert!(rt.log().history().used()[1] > 0, "nothing was thinned");
    }
    assert!(thinned > 0);
}
#[test] fn the_past_is_what_happened_a() { the_past_is_what_happened(0..1) }
#[test] fn the_past_is_what_happened_b() { the_past_is_what_happened(1..2) }
#[test] fn the_past_is_what_happened_c() { the_past_is_what_happened(2..3) }
#[test] fn the_past_is_what_happened_d() { the_past_is_what_happened(3..4) }

/// Both copies of some old records rot. That part of the past is gone, but what
/// is still shown is a true moment, and the system goes on.
fn damaged_history(seeds: std::ops::Range<u64>) {
    let (mut lost, mut kept) = (0, 0);
    for seed in seeds {
        let mut rng = Rng::new(seed);
        let mut now = 1_800_000_000_000;
        let blocks = 1200;
        let mut rt = start(blocks, now);
        let mut seen = Seen::new();
        live(&mut rt, &mut rng, &mut now, 20_000, &mut seen);
        for _ in 0..3 {
            let state = text(rt.state());
            let asked: Vec<u64> = seen.keys().copied().filter(|_| rng.below(12) == 0).collect();
            let right: Vec<_> = asked.iter().map(|n| rt.past(Moment::Event(*n)).map(|s| s.events)).collect();
            let mut disk = rt.into_device();
            let mirror = blocks / 2;
            let rings = 1 + (mirror - 1) / 4 * 2;
            for _ in 0..1 + rng.below(12) {
                let b = rings + rng.below((mirror - rings) as u64) as usize;
                let byte = rng.below(BLOCK as u64) as usize;
                for copy in [b, b + mirror] {
                    disk.bytes[copy * BLOCK + byte] ^= 1 << rng.below(8);
                }
            }
            rt = open(disk, now);
            let is = rt.state().clone();
            assert_eq!(is.files, serde_json::from_str::<State>(&state).unwrap().files, "seed {seed}: the present changed");
            for (n, right) in asked.iter().zip(right) {
                // Where something is lost, the closest moment before it is shown.
                let past = rt.past(Moment::Event(*n));
                let at = past.as_ref().map(|s| s.events);
                assert!(at <= right, "seed {seed}: asked for {n}, got {at:?}, was {right:?}");
                if at == right { kept += 1 } else { lost += 1 }
                if let Some((past, was)) = past.as_ref().and_then(|p| Some((p, seen.get(&p.events)?))) {
                    assert!(text(past) == *was, "seed {seed}: event {at:?} isn't as it was");
                }
            }
            let mut before = None;
            for _ in 0..200 {
                before = rt.find("best", before, 20).1;
                if before.is_none() {
                    break;
                }
            }
            rt.submit(now, Actor::User, Command::Rewind { point: When { ago: Some(rng.below(600)), ..Default::default() }, file: None, view: None }).unwrap();
            rt.submit(now, Actor::User, Command::FileErase { path: format!("note {}", rng.below(12)) }).unwrap();
            live(&mut rt, &mut rng, &mut now, 6_000, &mut BTreeMap::new());
            assert!(rt.state().erasing.is_empty(), "seed {seed}: erasing never ends");
            // Erasing changes the past, so remember it from here.
            seen.clear();
            live(&mut rt, &mut rng, &mut now, 6_000, &mut seen);
        }
    }
    println!("{lost} lost, {kept} right");
    assert!(lost > 5 && kept > 100, "{lost} lost, {kept} right");
}
#[test] fn damaged_history_a() { damaged_history(100..102) }
#[test] fn damaged_history_b() { damaged_history(102..104) }
