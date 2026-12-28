//! The past must be exactly what happened: through snapshots, archiving,
//! thinning, restarts and power cuts. And it must stay quick and small.
use fos_harness::*;
use fos_log::{history::{self, Kind, Rewrite}, old, BlockDevice, IoError, Log, Packed, BLOCK};
use fos_sim::{disk::SimDisk, world::only_ticks_since, Rng};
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

const GAME: &str = "let state = {best: 0, seen: []}; let every = 100, x = 0, n = 0, trail = [];
function tick() { x = (x * 7 + 3) % 1000; trail.push(x); if (trail.length > 12) trail.shift(); if (++n % 80 === 0) os({do: 'theme.set', name: n % 160 ? 'light' : 'dark'}) }
function key(k) { state.best++; if (state.best % 5 === 0) os({do: 'file.write', path: 'best', content: `${state.best}`}) }
function event(e) { state.seen.push(e.type); if (state.seen.length > 5) state.seen.shift() }
function view() { return {type: 'text', text: `${x}`} }";

type Seen = BTreeMap<u64, String>;

fn text(s: &State) -> String {
    fos_json::to_string(s)
}

fn open(disk: Mem, now: u64) -> Runtime<Mem> {
    Runtime::open(disk, now, fos_sim::EXTENSIONS).ok().unwrap().0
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
            10 if rng.below(8) == 0 => drop(rt.submit(*now, Actor::User, Command::ViewClose { screen: None }).unwrap()),
            11 => drop(rt.submit(*now, Actor::User, Command::ViewOpen { name: "game".into(), screen: None }).unwrap()),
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
    let save = Command::ViewSave { name: "game".into(), tree: None, code: Some(GAME.into()), file: None };
    assert!(matches!(rt.submit(now, Actor::User, save).unwrap(), Outcome::Done(_)));
    rt.submit(now, Actor::User, Command::ViewOpen { name: "game".into(), screen: None }).unwrap();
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
            assert!(only_ticks_since(past.events, was), "{what}: asked for event {n}, got {}, and something happened in between", past.events);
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
            let rings = history::blocks(blocks as u64).unwrap();
            for _ in 0..10 + rng.below(30) {
                let b = (rings.start + rng.below(rings.end - rings.start)) as usize;
                let byte = rng.below(BLOCK as u64) as usize;
                for copy in [b, b + blocks / 2] {
                    disk.bytes[copy * BLOCK + byte] ^= 1 << rng.below(8);
                }
            }
            rt = open(disk, now);
            let is = rt.state().clone();
            assert_eq!(is.files, fos_json::from_str::<State>(&state).unwrap().files, "seed {seed}: the present changed");
            let mut shown = false;
            for (n, right) in asked.iter().zip(right) {
                // Where something is lost, the closest moment before it is shown.
                let past = rt.past(Moment::Event(*n));
                let at = past.as_ref().map(|s| s.events);
                assert!(at <= right, "seed {seed}: asked for {n}, got {at:?}, was {right:?}");
                assert!(at.is_some() || !shown, "seed {seed}: nothing for {n}, though an earlier moment is there");
                shown |= at.is_some();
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

/// Undo brings back exactly what was there, or says that it's gone. The closest
/// moment before it isn't good enough to put in someone's file.
#[test]
fn undo_never_guesses_from_a_damaged_past() {
    let (mut right, mut refused) = (0, 0);
    for seed in 300..304 {
        let (mut rng, mut now, blocks) = (Rng::new(seed), 1_800_000_000_000, 1200);
        let mut rt = start(blocks, now);
        rt.network(now, Some("10.0.0.7".into())).unwrap();
        let mut asked = vec![];
        for n in 0..20 {
            let path = format!("plan {n}");
            for content in ["first", "mine"] {
                rt.submit(now, Actor::User, Command::FileWrite { path: path.clone(), content: content.into() }).unwrap();
                live(&mut rt, &mut rng, &mut now, 300, &mut Seen::new());
            }
            // An app that goes on by itself, so that any other moment looks different.
            let clock = format!("clock {n}");
            let code = "let state = {n: 0, by: 'nobody'}; let every = 100; function tick() { state.n++ } function view() { return [{type: 'text', text: 'x'}] }";
            rt.submit(now, Actor::User, Command::ViewSave { name: clock.clone(), tree: None, code: Some(code.into()), file: None }).unwrap();
            rt.submit(now, Actor::User, Command::ViewOpen { name: clock.clone(), screen: None }).unwrap();
            for _ in 0..100 {
                live(&mut rt, &mut rng, &mut now, 1, &mut Seen::new());
            }
            rt.submit(now, Actor::User, Command::Prompt { text: "go".into() }).unwrap();
            let turn = *rt.state().turns.keys().last().unwrap();
            let step = rt.pump(now).unwrap().into_iter().find(|s| s.kind == EffectKind::Model { turn }).unwrap();
            let reply = fos_json::json!({"done": true, "commands": [
                {"do": "file.write", "path": path, "content": "the agent's"},
                {"do": "app.set", "name": clock, "values": {"state.by": "the agent"}},
            ]});
            let was = rt.state().views[&clock].vars.clone();
            rt.effect_done(now, step.id, EffectResult::Ok(reply.to_string())).unwrap();
            asked.push((turn, path, clock, was));
        }
        live(&mut rt, &mut rng, &mut now, 6_000, &mut Seen::new());
        let mut disk = rt.into_device();
        for b in history::blocks(blocks as u64).unwrap().filter(|_| rng.below(12) == 0) {
            for copy in [b as usize, b as usize + blocks / 2] {
                disk.bytes[copy * BLOCK + 300] ^= 1;
            }
        }
        rt = open(disk, now);
        for (turn, path, clock, was) in asked.into_iter().filter(|(t, ..)| rt.state().undoable(*t)).collect::<Vec<_>>() {
            let changed = rt.state().views[&clock].vars.clone();
            let done = rt.submit(now, Actor::User, Command::Undo { turn: Some(turn) }).unwrap();
            let is = (&*rt.state().files[&path].content, &rt.state().views[&clock].vars);
            if matches!(done, Outcome::Done(_)) {
                assert_eq!(is, ("mine", &was), "seed {seed}: {done:?}");
                right += 1;
            } else {
                assert_eq!(is, ("the agent's", &changed), "seed {seed}: {done:?}");
                refused += 1;
                // It isn't offered for that again. Something may be left that can be undone.
                if rt.state().undoable(turn) {
                    let rest = rt.submit(now, Actor::User, Command::Undo { turn: Some(turn) }).unwrap();
                    let is = (&*rt.state().files[&path].content, &rt.state().views[&clock].vars);
                    assert!(matches!(rest, Outcome::Done(_)) && (is == ("mine", &changed) || is == ("the agent's", &was)), "seed {seed}: {rest:?}");
                }
            }
            assert!(!rt.state().undoable(turn));
        }
    }
    println!("{right} right, {refused} refused");
    assert!(right > 5 && refused > 5, "{right} right, {refused} refused");
}

/// Erasing empties a record if what's left of it doesn't fit there. The events
/// after it keep their numbers, so that is where the past ends.
#[test]
fn an_emptied_record_shifts_no_numbers() {
    let mut rt = Runtime::open(Runtime::format(Mem::new(1024), 1).unwrap(), 1000, &[]).ok().unwrap().0;
    let mut was = BTreeMap::new();
    for n in 0..6000 {
        let content = format!("{n} {}", n * 7919 % 1_000_003);
        rt.submit(1000 + n, Actor::User, Command::FileWrite { path: "a".into(), content: content.clone() }).unwrap();
        was.insert(rt.state().events, content);
        rt.pump(1000 + n).unwrap();
    }
    let mut log = Log::open(rt.into_device()).ok().unwrap().log;
    let mut records = vec![];
    for tier in 0..history::TIERS {
        let mut at = log.history_start(tier);
        while let Some(e) = at {
            records.extend((e.kind == Kind::Events).then_some(e));
            at = log.history_from(tier, e.end());
        }
    }
    let e = records[records.len() / 2];
    assert!(log.rewrite_history(&[(e, Packed::default())]).unwrap() == Rewrite::Done);
    let mut rt = open(log.into_device(), 9000);
    let (mut right, mut earlier) = (0, 0);
    for n in was.keys().copied().filter(|n| *n >= e.first).step_by(50) {
        let s = rt.past(Moment::Event(n)).unwrap();
        assert_eq!(s.files["a"].content.to_string(), was[&s.events], "event {}", s.events);
        if s.events == n { right += 1 } else { earlier += 1 }
    }
    assert!(right > 0 && earlier > 0, "{right} right, {earlier} earlier");
}

/// A record in the middle is gone, header and all. What came after it means
/// nothing without it, now and also after more thinning.
#[test]
fn a_hole_is_never_bridged() {
    let (mut lost, mut later) = (0, 0);
    for seed in 200..202 {
        let (mut rng, mut now, blocks) = (Rng::new(seed), 1_800_000_000_000, 1200);
        let mut rt = start(blocks, now);
        let mut seen = Seen::new();
        live(&mut rt, &mut rng, &mut now, 20_000, &mut seen);
        let asked: Vec<u64> = seen.keys().copied().filter(|_| rng.below(6) == 0).collect();
        let right: Vec<_> = asked.iter().map(|n| rt.past(Moment::Event(*n)).map(|s| s.events)).collect();
        let mut disk = rt.into_device();
        for b in history::blocks(blocks as u64).unwrap() {
            let b = b as usize;
            if history::content_at(&disk.bytes[b * BLOCK..]).is_some() && rng.below(12) == 0 {
                let byte = 16 + rng.below(100) as usize;
                for copy in [b, b + blocks / 2] {
                    disk.bytes[copy * BLOCK + byte] ^= 1;
                }
            }
        }
        rt = open(disk, now);
        let look = |rt: &mut Runtime<Mem>, when: &str| {
            let mut gone = 0;
            for (n, right) in asked.iter().zip(&right) {
                let Some(past) = rt.past(Moment::Event(*n)) else { continue };
                assert!(past.events <= *n);
                gone += (Some(past.events) < *right) as u32;
                assert!(seen.get(&past.events).is_none_or(|w| *w == text(&past)), "seed {seed}, {when}: event {} never was like this", past.events);
            }
            gone
        };
        lost += look(&mut rt, "at once");
        for _ in 0..4 {
            live(&mut rt, &mut rng, &mut now, 4_000, &mut Seen::new());
            later += look(&mut rt, "later");
        }
    }
    println!("{lost} lost, {later} later");
    assert!(lost > 50 && later > 50, "{lost} lost, {later} later");
}

/// One copy of old records rots, and later the other. In between, it was repaired.
#[test]
fn slow_rot_is_repaired_in_time() {
    let (mut rng, mut now, blocks) = (Rng::new(7), 1_800_000_000_000, 1200);
    let mut rt = start(blocks, now);
    let mut seen = Seen::new();
    live(&mut rt, &mut rng, &mut now, 20_000, &mut seen);
    rt.submit(now, Actor::User, Command::ViewClose { screen: None }).unwrap();
    for copy in [0, blocks / 2] {
        let mut disk = rt.into_device();
        for b in history::blocks(blocks as u64).unwrap().step_by(3) {
            disk.bytes[(b as usize + copy) * BLOCK + 300] ^= 1;
        }
        rt = open(disk, now);
        // Some hours pass, with nothing to do.
        for _ in 0..2000 {
            now += 10_000;
            rt.pump(now).unwrap();
        }
    }
    let (exact, _) = check(&mut rt, &seen, "slow rot");
    assert!(exact > 100, "{exact}");
}

/// Search finds everything that ever happened, however far it has moved.
#[test]
fn search_goes_through_all_of_history() {
    let (mut rng, mut now) = (Rng::new(8), 1_800_000_000_000);
    let mut rt = start(1200, now);
    let mut wrote = vec![];
    for n in 0..300 {
        rt.submit(now, Actor::User, Command::FileWrite { path: "letter".into(), content: format!("{n}") }).unwrap();
        wrote.push(rt.state().events);
        live(&mut rt, &mut rng, &mut now, 100, &mut Seen::new());
    }
    let (mut found, mut before, mut calls) = (vec![], None, 0);
    loop {
        let (hits, more) = rt.find("wrote letter", before, 7);
        found.extend(hits.iter().map(|h| h.event));
        (before, calls) = (more, calls + 1);
        if more.is_none() {
            break;
        }
    }
    let (first, _) = rt.oldest().unwrap();
    wrote.retain(|n| *n > first);
    wrote.reverse();
    assert_eq!(found, wrote);
    let (base, used) = (rt.log().base(), rt.log().history().used());
    let old = wrote.iter().filter(|n| **n < base).count();
    println!("{calls} calls, {old} of {} from history, which is {used:?}", wrote.len());
    assert!(calls > 5 && old > 100 && used[1] > 0);
}

#[test] fn damaged_history_b() { damaged_history(102..104) }
// Several of these lose the beginning of a chapter, which has to stay so for its rule.
#[test] fn damaged_history_c() { damaged_history(104..107) }

/// A disk from before there was history is converted, with the power cut at every
/// point. The old disk stays as it was, so trying again always works.
fn old_event(n: u64) -> Event {
    Event { at: 1000 * n, by: Actor::User, cause: None, asker: None, screen: 0, body: Body::FileWritten { path: format!("f{}", n % 7), content: format!("content {n}"), fetched: false, of: vec![] } }
}

/// The state after 900 events, a disk from before there was history that holds
/// it, and which blocks of that are in use.
fn old_disk() -> (State, SimDisk, Vec<u64>) {
    let mut state = State::default();
    (1..=300).for_each(|n| state.apply(&old_event(n)));
    let snapshot = fos_json::to_vec(&state);
    let raw: Vec<_> = (301..=900).map(|n| fos_json::to_vec(&old_event(n))).collect();
    (301..=900).for_each(|n| state.apply(&old_event(n)));
    let (mut old, mut used) = (SimDisk::new(4096, 1), vec![]);
    for (at, block) in old::write(4096, &snapshot, 301, &raw) {
        old.write(at, &block).unwrap();
        used.extend(at..at + (block.len() / BLOCK) as u64);
    }
    old.flush().unwrap();
    (state, old, used)
}

#[test]
fn converting_an_old_disk_survives_anything() {
    let (state, mut old, _) = old_disk();
    let before = old.ops;
    let (mut cut, mut half, mut whole) = (0, 0, false);
    for at in 0.. {
        let mut new = SimDisk::new(4096, at);
        new.crash_in = Some(at);
        // `convert` keeps the disk when it fails, so lend it.
        let done = convert(&mut old, Loan(&mut new), 5).is_ok();
        let crashed = new.crashed;
        assert!(!(done && crashed), "cut {at}: said yes without power");
        new.power_cycle();
        match Runtime::open(new, 2_000_000, fos_sim::EXTENSIONS) {
            Ok((mut rt, _)) if done => {
                assert_eq!((rt.state().events, &rt.state().files), (901, &state.files));
                let past = rt.past(Moment::Event(400)).unwrap();
                assert_eq!(&*past.files["f1"].content, "content 400");
                whole = true;
            }
            // Only a part of it. That's why the old disk is still needed.
            Ok((rt, _)) => half += (rt.state().files != state.files) as u32,
            Err(_) => assert!(!done, "cut {at}: done, but it doesn't open"),
        }
        cut += crashed as u32;
        if !crashed {
            break;
        }
    }
    assert!(whole && cut > 5 && half > 0, "{cut} cuts, {half} left a part, whole: {whole}");
    assert_eq!(old.ops, before, "the old disk was written to");
}

struct Loan<'a>(&'a mut SimDisk);
impl BlockDevice for Loan<'_> {
    fn blocks(&self) -> u64 {
        self.0.blocks()
    }
    fn read(&mut self, b: u64, buf: &mut [u8]) -> Result<(), IoError> {
        self.0.read(b, buf)
    }
    fn write(&mut self, b: u64, buf: &[u8]) -> Result<(), IoError> {
        self.0.write(b, buf)
    }
    fn flush(&mut self) -> Result<(), IoError> {
        self.0.flush()
    }
}

/// Text that hardly gets smaller.
fn noise(rng: &mut Rng, n: usize) -> String {
    (0..n).map(|_| char::from(b'!' + 2 + rng.below(80) as u8)).collect::<String>().replace('\\', "/")
}

/// A machine with these files, and then this many changes to `other`: when, and what it had.
fn with_past(blocks: u64, files: &[(&str, String)], many: u64, rng: &mut Rng) -> (Runtime<SimDisk>, Vec<(u64, std::rc::Rc<str>)>) {
    let mut rt = Runtime::open(Runtime::format(SimDisk::new(blocks, 1), 1).unwrap(), 1000, &[]).ok().unwrap().0;
    let write = |rt: &mut Runtime<SimDisk>, path: &str, content: String| {
        assert!(matches!(rt.submit(1000, Actor::User, Command::FileWrite { path: path.into(), content }).unwrap(), Outcome::Done(_)));
    };
    for (name, content) in files {
        write(&mut rt, name, content.clone());
    }
    let mut seen = vec![];
    for n in 0..many {
        write(&mut rt, "other", format!("{n} {}", noise(rng, 3000)));
        seen.push((rt.state().events, rt.state().files["other"].content.clone()));
        rt.pump(1000 + n).unwrap();
    }
    seen = seen.into_iter().step_by(25).collect();
    let before = known(&mut rt, &seen);
    assert!(before * 25 > many as usize / 2 && rt.log().history().used()[0] > 0, "{before}, {:?}", rt.log().history().used());
    (rt, seen)
}

/// How many of these moments can still be seen.
fn known(rt: &mut Runtime<SimDisk>, seen: &[(u64, std::rc::Rc<str>)]) -> usize {
    seen.iter().filter(|(n, was)| rt.past(Moment::Event(*n)).is_some_and(|s| s.events == *n && s.files["other"].content == *was)).count()
}

/// Until nothing is left to erase. False if the power fails, or if it has to wait for a disk
/// that is broken.
fn erase(rt: &mut Runtime<SimDisk>) -> bool {
    let mut idle = 0;
    for n in 0..20_000 {
        if rt.pump(5000 + n).is_err() {
            return false;
        }
        if n % 7 == 3 {
            // Somebody looks at the past meanwhile.
            rt.past(Moment::Event(100 + n * 5));
        }
        if rt.state().erasing.is_empty() && rt.tidy() {
            return true;
        }
        idle = if rt.tidy() { idle + 1 } else { 0 };
        if idle > 10 {
            return false;
        }
    }
    panic!("erasing never ends")
}

/// Erasing a large file leaves the past of all others, however well it was packed.
#[test]
fn erasing_leaves_the_past_of_others() {
    let mut rng = Rng::new(1);
    let table = (0..12_000).map(|n| format!("2026-{:02}-{:02}, {}\n", n % 12, n % 28, n * 7)).collect::<String>();
    let others: Vec<_> = (0..8).map(|n| (["n0", "n1", "n2", "n3", "n4", "n5", "n6", "n7"][n], noise(&mut rng, 50_000))).collect();
    // Three times nearly the same, so that each is packed by what it shares with the one before.
    // With more in between, the last one is too far from the first for the packer to see.
    let mut alike = |n: usize, between: usize| {
        let text = noise(&mut rng, n);
        let mut others = others.clone();
        others.extend([("a-before", format!("1{text}")), ("b", noise(&mut rng, between)), ("a-diary", format!("2{text}"))]);
        others.extend([("c", noise(&mut rng, between)), ("a-later", format!("3{text}"))]);
        others.rotate_left(8);
        others
    };
    let (near, far) = (alike(20_000, 1), alike(16_000, 14_000));
    let alone = |diary: String| [vec![("a-diary", diary)], others.clone()].concat();
    for files in [alone("a".repeat(200_000)), alone(table), near, far] {
        let (mut rt, seen) = with_past(8192, &files, 1500, &mut Rng::new(2));
        let before = known(&mut rt, &seen);
        println!("{before} moments, {:?}", rt.log().history().used());
        assert!(matches!(rt.submit(2000, Actor::User, Command::FileErase { path: "a-diary".into() }).unwrap(), Outcome::Done(_)));
        assert!(erase(&mut rt));
        assert_eq!(known(&mut rt, &seen), before);
        let diary = &files.iter().find(|f| f.0 == "a-diary").unwrap().1;
        assert!(!rt.device().holds(&diary[..60]));
    }
}

/// The power fails at every point while a file is erased that is in two parts of a state.
/// It's erased all the same, and the past of others stays.
#[test]
fn erasing_a_large_file_survives_anything() {
    let mut rng = Rng::new(1);
    let mut files: Vec<_> = ["a", "b", "c", "d"].map(|n| (n, noise(&mut rng, 55_000))).to_vec();
    let diary = noise(&mut rng, 60_000);
    files.push(("diary", diary.clone()));
    let (mut rt, seen) = with_past(8192, &files, 700, &mut rng);
    let before = known(&mut rt, &seen);
    rt.submit(5000, Actor::User, Command::FileErase { path: "diary".into() }).unwrap();
    let disk = rt.into_device();
    let mut cuts = 0;
    for at in 0.. {
        let mut rt = Runtime::open(disk.clone(), 5000, &[]).ok().unwrap().0;
        rt.device().crash_in = Some(at);
        let done = erase(&mut rt);
        let mut disk = rt.into_device();
        disk.power_cycle();
        let mut rt = Runtime::open(disk, 5000, &[]).ok().unwrap().0;
        assert!(erase(&mut rt));
        for part in [&diary[..60], &diary[30_000..30_060], &diary[59_900..59_960]] {
            assert!(!rt.device().holds(part), "cut {at}: it can still be found");
        }
        assert_eq!(known(&mut rt, &seen), before, "cut {at}");
        if done {
            break;
        }
        cuts += 1;
    }
    println!("{cuts} cuts, {before} moments");
    assert!(cuts > 30);
}

/// What is stored can be damaged, or left half done by an older version. Then nobody knows
/// what is in there, and it may be what has to go.
#[test]
fn erasing_empties_what_nobody_can_read() {
    let mut rng = Rng::new(1);
    let (mut rt, _) = with_past(8192, &[("diary", "dear diary".into()), ("a", noise(&mut rng, 50_000))], 1500, &mut rng);
    rt.submit(5000, Actor::User, Command::FileErase { path: "diary".into() }).unwrap();
    let mut log = Log::open(rt.into_device()).ok().unwrap().log;
    let mut key = log.history_start(0).unwrap();
    assert_eq!(key.kind, Kind::Key);
    // Its end is missing, but not the file.
    let half = |b: Vec<u8>| b[..b.len() - 9].to_vec();
    let mut cut = 0;
    loop {
        if let Some(mut parts) = log.key(&key) {
            let last = parts.last_mut().unwrap();
            let content = half(last.1.open().unwrap());
            cut += content.windows(10).any(|w| w == b"dear diary") as u32;
            last.1 = Packed::of(&content);
            assert!(log.rewrite_history(&parts).unwrap() == Rewrite::Done);
        }
        let Some(next) = log.history_from(0, key.end()) else { break };
        key = next;
    }
    assert!(cut > 0);
    let mut rt = Runtime::open(log.into_device(), 5000, &[]).ok().unwrap().0;
    assert!(rt.device().holds("dear diary") && erase(&mut rt));
    assert!(!rt.device().holds("dear diary"));
}

/// The same for records that have lost their beginning in both mirrors.
#[test]
fn erasing_clears_what_nobody_can_find() {
    // With room for more, or what is damaged would soon be dropped anyway.
    const BLOCKS: u64 = 16384;
    let mut rng = Rng::new(1);
    let words = "dear diary";
    let (mut rt, _) = with_past(BLOCKS, &[("diary", words.into()), ("a", noise(&mut rng, 50_000))], 1800, &mut rng);
    rt.submit(5000, Actor::User, Command::FileErase { path: "diary".into() }).unwrap();
    // Each copy of a record with these words can still be unpacked.
    let has = |b: &[u8]| history::content_at(b).is_some_and(|c| c.windows(words.len()).any(|w| w == words.as_bytes()));
    let mut all = vec![0; BLOCKS as usize * BLOCK];
    rt.device().read(0, &mut all).unwrap();
    let places: Vec<usize> = (0..all.len()).step_by(BLOCK).filter(|at| has(&all[*at..])).collect();
    assert!(places.len() >= 2, "{places:?}");
    // What comes after the first block of each is noted, to look for it later.
    let second: Vec<Vec<u8>> = places.iter().map(|at| all[at + BLOCK..at + 2 * BLOCK].to_vec()).collect();
    assert!(second.iter().all(|b| b.iter().any(|b| *b != 0)));
    let mut disk = rt.into_device();
    for at in &places {
        disk.rot_at((at / BLOCK) as u64, 0);
    }
    let mut rt = Runtime::open(disk, 5000, &[]).ok().unwrap().0;
    assert!(erase(&mut rt));
    rt.device().read(0, &mut all).unwrap();
    for (at, was) in places.iter().zip(second) {
        assert!(all[at + BLOCK..at + 2 * BLOCK] != was, "block {} is as it was", at / BLOCK);
    }
}

#[derive(PartialEq)]
enum Wrong {
    /// The power is cut, and then one copy is damaged, or a record loses its beginning.
    Cut,
    /// Some blocks can't be read or written for a while.
    Broken,
    /// The same, where the state is that isn't history yet.
    Live,
    Anything,
}

/// Everything that can go wrong with a disk, together and at any moment while a file is
/// erased. Once the system says that it's gone, no block on the disk has any of it.
fn erasing_is_for_good(goes_wrong: Wrong, part: u64) {
    let mut rng = Rng::new(1);
    // A state of three parts, and the file is in the last two.
    let mut files: Vec<_> = ["a", "b", "c", "d", "da", "db", "dc", "dd", "de"].map(|n| (n, noise(&mut rng, 55_000))).to_vec();
    let diary = noise(&mut rng, 60_000);
    files.extend([("diary", diary.clone()), ("e", noise(&mut rng, 55_000)), ("f", noise(&mut rng, 55_000))]);
    let pieces: Vec<&str> = (0..59).map(|n| &diary[n * 1000..n * 1000 + 20]).collect();
    // By how each starts, because this looks at whole disks.
    let mut starts = vec![vec![]; 1 << 16];
    pieces.iter().for_each(|p| starts[usize::from(p.as_bytes()[0]) << 8 | usize::from(p.as_bytes()[1])].push(p.as_bytes()));
    let has = |c: &[u8]| c.windows(20).any(|w| starts[usize::from(w[0]) << 8 | usize::from(w[1])].contains(&w));
    let all = |disk: &mut SimDisk| {
        let mut all = vec![0; 8192 * BLOCK];
        disk.read(0, &mut all).unwrap();
        all
    };
    let (mut rt, _) = with_past(8192, &files, 700, &mut rng);
    rt.submit(5000, Actor::User, Command::FileErase { path: "diary".into() }).unwrap();
    let mut before = rt.into_device();
    let live: Vec<usize> = all(&mut before).chunks(BLOCK).enumerate().filter(|(_, b)| has(b)).map(|(at, _)| at).collect();
    let (mut unsure, mut restarted) = (0, 0);
    let mut rt = Runtime::open(before.clone(), 5000, &[]).ok().unwrap().0;
    // Until all that has it is in history, and the rewriting begins.
    let last = rt.state().events;
    while rt.log().live_from() <= last || rt.log().unarchived().is_some() {
        rt.pump(5000).unwrap();
    }
    let mut disk = rt.into_device();
    let was = all(&mut disk);
    // The records that have some of it, and which of their blocks change if nothing goes wrong.
    let places: Vec<usize> = (0..8192).filter(|at| history::content_at(&was[at * BLOCK..]).is_some_and(|c| has(&c))).collect();
    let mut rt = Runtime::open(disk.clone(), 5000, &[]).ok().unwrap().0;
    assert!(erase(&mut rt));
    let ops = rt.device().ops - disk.ops;
    let clean = all(&mut rt.into_device());
    let is: std::collections::HashSet<&[u8]> = clean.chunks(BLOCK).collect();
    let bad: std::collections::HashSet<&[u8]> = places.iter().flat_map(|p| was[p * BLOCK..].chunks(BLOCK).take(70)).filter(|b| !is.contains(b)).collect();
    println!("{} copies, {} blocks, {ops} operations", places.len(), bad.len());
    assert!(places.len() >= 6 && bad.len() > 50);
    let check = |disk: SimDisk, what: &str| {
        let mut rt = Runtime::open(disk, 5000, &[]).ok().unwrap().0;
        assert!(erase(&mut rt));
        let left = all(&mut rt.into_device());
        for (n, b) in left.chunks(BLOCK).enumerate() {
            assert!(!bad.contains(b), "{what}: block {n} is as it was");
            assert!(!history::content_at(&left[n * BLOCK..]).is_some_and(|c| has(&c)), "{what}: record {n} can be read");
        }
    };
    if goes_wrong == Wrong::Cut {
        // A cut while the records are rewritten, and then damage to one copy. Few pairs of these
        // are dangerous, so it's all of them.
        for (cut, at) in (ops / 4..ops * 3 / 5).flat_map(|cut| places.iter().map(move |at| (cut, *at))).skip(part as usize).step_by(4) {
            let mut rt = Runtime::open(disk.clone(), 5000, &[]).ok().unwrap().0;
            rt.device().crash_in = Some(cut);
            assert!(!erase(&mut rt));
            let mut disk = rt.into_device();
            disk.cut_in_order(cut / 2 % 2 == 0);
            disk.rot_at(at as u64, 0);
            check(disk, &format!("cut {cut}, damage at {at}"));
        }
        // The beginning of any record, in both mirrors.
        for pos in (0..8192 / 2).filter(|at| history::content_at(&was[at * BLOCK..]).is_some()).skip(part as usize).step_by(4) {
            let mut disk = disk.clone();
            (0..2).for_each(|m| disk.rot_at((pos + m * 4096) as u64, 0));
            check(disk, &format!("no beginning at {pos}"));
        }
    }
    if goes_wrong == Wrong::Broken {
        // Blocks that fail for as long as that takes, and then work again. Either the system
        // doesn't say that the file is gone, or it is. It never stops because of that.
        let starts = places.iter().flat_map(|at| [*at as u64, *at as u64 + 1]);
        for (n, at) in starts.enumerate().skip(part as usize).step_by(4) {
            for cut in [None, Some(ops * 2 / 5)] {
                let mut disk = disk.clone();
                disk.broken = vec![at, places[(n + 3) % places.len()] as u64];
                disk.crash_in = cut;
                let mut rt = Runtime::open(disk, 5000, &[]).ok().unwrap().0;
                for _ in 0..3 {
                    erase(&mut rt);
                    let mut disk = rt.into_device();
                    disk.cut_in_order(false);
                    rt = Runtime::open(disk, 5000, &[]).ok().unwrap().0;
                }
                rt.device().broken.clear();
                check(rt.into_device(), &format!("{at} is broken, cut {cut:?}"));
            }
        }
    }
    if goes_wrong == Wrong::Live {
        // A few writes fail, or one block still can't be written when the machine starts again.
        let ring = history::blocks(8192).unwrap().start as usize;
        for at in live.iter().filter(|at| **at % 4096 < ring).skip(part as usize).step_by(4) {
            // Only one write fails, or all of them.
            for once in [true, false] {
                let mut rt = Runtime::open(before.clone(), 5000, &[]).ok().unwrap().0;
                rt.device().stuck = vec![*at as u64];
                let mut now = 5000;
                while once && now < 5400 && !rt.state().erasing.is_empty() && rt.device().refused == 0 {
                    now += 1;
                    rt.pump(now).unwrap();
                }
                if once {
                    rt.device().stuck.clear();
                }
                if erase(&mut rt) {
                    assert!(!has(&all(rt.device())), "{at} was broken, and has some of it");
                } else {
                    unsure += 1;
                }
                rt.device().stuck.clear();
                check(rt.into_device(), &format!("{at} was broken"));
            }
            let mut rt = Runtime::open(before.clone(), 5000, &[]).ok().unwrap().0;
            let start = rt.log().generation();
            rt.device().stuck = vec![*at as u64];
            while rt.log().generation() == start {
                rt.pump(5000).unwrap();
            }
            if !rt.log().one_sided() {
                continue; // Nothing was written there.
            }
            restarted += 1;
            let mut rt = Runtime::open(rt.into_device(), 5000, &[]).ok().unwrap().0;
            rt.device().stuck.clear();
            assert!(erase(&mut rt));
            assert!(!has(&all(rt.device())), "{at} was broken at the start, and has some of it");
        }
        assert!(unsure > 0 && restarted > 0);
        // One failed write long ago makes no difference, whichever area it was in.
        for disk in [&before, &disk] {
            let mut rt = Runtime::open(disk.clone(), 5000, &[]).ok().unwrap().0;
            rt.device().broken = (0..ring as u64).collect();
            assert!(matches!(rt.submit(5000, Actor::User, Command::FileWrite { path: "a".into(), content: "x".into() }).unwrap(), Outcome::Done(_)));
            rt.device().broken.clear();
            assert!(rt.device().refused > 0 && rt.log().one_sided() && erase(&mut rt));
        }
    }
    if goes_wrong == Wrong::Broken {
        // It tries again by itself.
        let mut rt = Runtime::open(disk.clone(), 5000, &[]).ok().unwrap().0;
        rt.device().broken = vec![places[part as usize] as u64];
        assert!(!erase(&mut rt) && !rt.device().crashed && rt.pump(100_000).is_ok());
        rt.device().broken.clear();
        let mut now = 700_000;
        while !rt.state().erasing.is_empty() {
            now += 1;
            assert!(rt.pump(now).is_ok() && now < 720_000, "it never tries again");
        }
        check(rt.into_device(), "tried again");
        // Any other block that can't be read may have some of it too: it could be from before
        // the record that should be there. The machine goes on, and only doesn't say it's gone.
        let start = |at: &usize| history::content_at(&was[at * BLOCK..]).is_some_and(|c| !has(&c));
        let others: Vec<usize> = (0..8192).filter(start).skip(part as usize).step_by(9).collect();
        assert!(!others.is_empty());
        for at in others {
            let mut disk = disk.clone();
            disk.broken = vec![at as u64];
            let mut rt = Runtime::open(disk, 5000, &[]).ok().unwrap().0;
            assert!(!erase(&mut rt) && !rt.device().crashed, "nobody knows what {at} has");
            rt.device().broken.clear();
            check(rt.into_device(), &format!("{at} is broken"));
        }
    }
    if goes_wrong != Wrong::Anything {
        return;
    }
    let (mut cuts, mut damaged) = (0, 0);
    for seed in part * 12..part * 12 + 12 {
        let mut rng = Rng::new(seed);
        let mut disk = disk.clone();
        disk.rng = Rng::new(seed);
        for _ in 0..1 + rng.below(3) {
            for _ in 0..rng.below(3) {
                // In the first block of such a record or a later one, in one mirror or in both.
                let at = places[rng.below(places.len() as u64) as usize] as u64 % 4096 + [0, rng.below(60)][rng.below(2) as usize];
                let mirrors = [0..1, 1..2, 0..2][rng.below(3) as usize].clone();
                for m in mirrors.filter(|_| history::blocks(8192).unwrap().contains(&at)) {
                    disk.rot_at(at + m * 4096, rng.below(300) as usize);
                    damaged += 1;
                }
            }
            let mut rt = Runtime::open(disk, 5000, &[]).ok().unwrap().0;
            rt.device().read_error_permille = [0, 100, 600][rng.below(3) as usize];
            rt.device().crash_in = Some(rng.below(ops));
            cuts += !erase(&mut rt) as u32;
            disk = rt.into_device();
            disk.power_cycle();
            disk.read_error_permille = 0;
        }
        check(disk, &format!("seed {seed}"));
    }
    println!("{cuts} cuts, {damaged} damaged");
    assert!(cuts > 5 && damaged > 10);
}
#[test] fn erased_for_good_cut_a() { erasing_is_for_good(Wrong::Cut, 0) }
#[test] fn erased_for_good_cut_b() { erasing_is_for_good(Wrong::Cut, 1) }
#[test] fn erased_for_good_cut_c() { erasing_is_for_good(Wrong::Cut, 2) }
#[test] fn erased_for_good_cut_d() { erasing_is_for_good(Wrong::Cut, 3) }
#[test] fn erased_for_good_broken_a() { erasing_is_for_good(Wrong::Broken, 0) }
#[test] fn erased_for_good_broken_b() { erasing_is_for_good(Wrong::Broken, 1) }
#[test] fn erased_for_good_broken_c() { erasing_is_for_good(Wrong::Broken, 2) }
#[test] fn erased_for_good_broken_d() { erasing_is_for_good(Wrong::Broken, 3) }
#[test] fn erased_for_good_live_a() { erasing_is_for_good(Wrong::Live, 0) }
#[test] fn erased_for_good_live_b() { erasing_is_for_good(Wrong::Live, 1) }
#[test] fn erased_for_good_live_c() { erasing_is_for_good(Wrong::Live, 2) }
#[test] fn erased_for_good_live_d() { erasing_is_for_good(Wrong::Live, 3) }
#[test] fn erased_for_good_anything_a() { erasing_is_for_good(Wrong::Anything, 0) }
#[test] fn erased_for_good_anything_b() { erasing_is_for_good(Wrong::Anything, 1) }
#[test] fn erased_for_good_anything_c() { erasing_is_for_good(Wrong::Anything, 2) }
#[test] fn erased_for_good_anything_d() { erasing_is_for_good(Wrong::Anything, 3) }

/// While a file is erased, new records go to history, over something older that nobody
/// needed any more. If that fails in one mirror, the older one is still there.
#[test]
fn erasing_notes_what_is_written_meanwhile() {
    const BLOCKS: u64 = 2048;
    let mut rng = Rng::new(1);
    let mut rt = Runtime::open(Runtime::format(SimDisk::new(BLOCKS, 1), 1).unwrap(), 1000, &[]).ok().unwrap().0;
    let mut write = |rt: &mut Runtime<SimDisk>, path: &str, n: usize| {
        let content = noise(&mut rng, n);
        assert!(matches!(rt.submit(1000, Actor::User, Command::FileWrite { path: path.into(), content: content.clone() }).unwrap(), Outcome::Done(_)));
        content
    };
    let diary = write(&mut rt, "diary", 9000);
    (0..20).for_each(|_| _ = write(&mut rt, "other", 9000));
    rt.submit(1000, Actor::User, Command::FileErase { path: "diary".into() }).unwrap();
    let last = rt.state().events;
    while rt.log().live_from() <= last || rt.log().unarchived().is_some() {
        rt.pump(1000).unwrap();
    }
    // An old record with the file is where a new one goes, as if the ring had gone round.
    let mut disk = rt.into_device();
    let mut log = Log::open(disk.clone()).ok().unwrap().log;
    let next = history::blocks(BLOCKS).unwrap().start + log.history_end(0).map_or(0, |e| e.end());
    let has = |b: &[u8]| history::content_at(b).is_some_and(|c| c.windows(60).any(|w| w == &diary.as_bytes()[..60]));
    let mut all = vec![0; BLOCKS as usize * BLOCK];
    disk.read(0, &mut all).unwrap();
    let old = (0..all.len()).step_by(BLOCK).find(|at| has(&all[*at..])).unwrap();
    let whole = (1..100).map(|n| &all[old..old + n * BLOCK]).find(|b| has(b)).unwrap();
    let len = (whole.len() / BLOCK) as u64;
    // After what is moved there once more at the start, and all of it inside the new one.
    let place = next + len + 3;
    (0..2).for_each(|m| disk.write(place + m * BLOCKS / 2, whole).unwrap());
    disk.flush().unwrap();
    let mut late = 0;
    for (steps, m) in (0..40).flat_map(|n| [(n, 0), (n, 1)]) {
        let mut rt = Runtime::open(disk.clone(), 1000, &[]).ok().unwrap().0;
        (0..steps).for_each(|n| _ = rt.pump(1000 + n).unwrap());
        if rt.state().erasing.is_empty() {
            break;
        }
        rt.device().stuck = vec![place + m * BLOCKS / 2];
        // Enough for a checkpoint, which moves what was live to history. One write fails.
        (0..25).for_each(|_| _ = write(&mut rt, "other", 30_000));
        for n in 0..3000 {
            if rt.device().refused > 0 || rt.state().erasing.is_empty() {
                break;
            }
            rt.pump(1100 + n).unwrap();
        }
        rt.device().stuck.clear();
        // Nobody looks at the past meanwhile, because that repairs what it reads.
        let done = (0..300).any(|n| rt.pump(4100 + n).is_ok() && rt.state().erasing.is_empty());
        assert!(!done || !rt.device().holds(&diary[..60]), "{steps} steps, mirror {m}: it's still there");
        late += !done as u32;
        let mut rt = Runtime::open(rt.into_device(), 1000, &[]).ok().unwrap().0;
        assert!(erase(&mut rt) && !rt.device().holds(&diary[..60]));
    }
    println!("noticed {late} times");
    assert!(late > 10);
}

/// An agent has read a file in every way there is. Erasing it takes those copies along,
/// whether the agent is still at it or not.
#[test]
fn erasing_takes_what_an_agent_read() {
    for still_working in [false, true] {
        let disk = Runtime::format(SimDisk::new(8192, 1), 1).unwrap();
        let mut rt = Runtime::open(disk, 1000, fos_sim::EXTENSIONS).ok().unwrap().0;
        rt.network(1000, Some("10.0.0.7".into())).unwrap();
        let user = |rt: &mut Runtime<SimDisk>, c| assert!(matches!(rt.submit(2000, Actor::User, c).unwrap(), Outcome::Done(_)));
        let write = |path: &str, content: &str| Command::FileWrite { path: path.into(), content: content.into() };
        user(&mut rt, write("diary", "hunter2 is it"));
        user(&mut rt, write("other", "keep me"));
        user(&mut rt, Command::Prompt { text: "look".into() });
        let s = rt.pump(3000).unwrap().remove(0);
        let reply = fos_json::json!({"done": !still_working, "commands": [
            {"do": "file.read", "path": "diary"}, {"do": "history.read", "ago": 0, "file": "diary"},
            {"do": "file.find", "text": "it"}, {"do": "file.read", "path": "other"}]});
        rt.effect_done(3000, s.id, EffectResult::Ok(reply.to_string())).unwrap();
        assert_eq!(rt.state().turns.is_empty(), !still_working);
        assert!(rt.device().holds("hunter2 is it"));
        // A long answer from the web is a file too, and the agent was shown its start.
        user(&mut rt, Command::Prompt { text: "fetch".into() });
        for n in 0..2 {
            for s in rt.pump(3001 + n).unwrap() {
                let reply = match s.kind {
                    EffectKind::Web(_) => EffectResult::Answer { status: 200, body: format!("hunter2 {}", "page ".repeat(9000)), truncated: false },
                    _ if s.request["prompt"] == "fetch" => EffectResult::Ok(r#"{"commands": [{"do": "web.request", "url": "a.test"}]}"#.into()),
                    _ => continue,
                };
                rt.effect_done(3001 + n, s.id, reply).unwrap();
            }
        }
        let fetched = rt.state().files.iter().find(|(_, f)| f.fetched).unwrap().0.clone();
        assert!(rt.state().turns.values().any(|t| t.feedback.iter().any(|f| f.text.contains("hunter2 page"))));
        // Much happens meanwhile, so that whole states with all this in them move to history.
        let mut rng = Rng::new(1);
        for n in 0..3000 {
            let text = (0..600).map(|_| format!("{} ", rng.below(100_000))).collect::<String>();
            user(&mut rt, write("other", &format!("keep me {text}")));
            rt.pump(3000 + n).unwrap();
        }
        assert!(rt.log().generation() > 5 && rt.log().history().used()[0] > 0, "{} {:?}", rt.log().generation(), rt.log().history().used());
        user(&mut rt, Command::FileErase { path: "diary".into() });
        user(&mut rt, Command::FileErase { path: fetched });
        for n in 0..20_000 {
            rt.pump(4000 + n).unwrap();
            if rt.state().erasing.is_empty() && rt.tidy() {
                break;
            }
        }
        assert!(rt.state().erasing.is_empty());
        assert!(!rt.device().holds("hunter2"), "still working: {still_working}");
        assert!(rt.device().holds("keep me"));
    }
}

/// An old disk that is damaged gives everything it held, or is refused. Only its
/// very last event can be missing, since that looks like a torn write.
#[test]
fn a_damaged_old_disk_is_never_trusted() {
    let (_, old, used) = old_disk();
    let (mut whole, mut refused) = (0, 0);
    for seed in 0..150 {
        let mut rng = Rng::new(seed);
        let mut old = old.clone();
        for _ in 0..1 + rng.below(100) {
            // An event takes about this much of its block.
            old.rot_at(*rng.pick(&used), rng.below(150) as usize);
        }
        match convert(&mut old, SimDisk::new(4096, seed), 5) {
            Ok(new) => {
                let (rt, _) = Runtime::open(new, 2_000_000, fos_sim::EXTENSIONS).ok().unwrap();
                let n = rt.state().events - 1; // this start is one too
                assert!(n >= 899, "seed {seed}: only {n} events");
                let mut state = State::default();
                (1..=n).for_each(|n| state.apply(&old_event(n)));
                assert!(rt.state().files == state.files, "seed {seed}: the files aren't as they were");
                whole += 1;
            }
            Err(_) => refused += 1,
        }
    }
    println!("{whole} whole, {refused} refused");
    assert!(whole > 20 && refused > 20);
}
