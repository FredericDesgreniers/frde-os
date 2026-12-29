//! Whole-system runs in the simulated world. See `World` for the rules checked.
//! Replay one failure with: SEED=123 cargo test -p fos-sim --test world_chaos replay
use fos_sim::world::{Stats, World, COMMANDS};

const LONG: u64 = 9_000_000;
fn steps(seed: u64) -> u64 {
    if seed >= LONG { 6000 } else { 300 }
}

/// Runs per test; raise it for a soak: CHAOS_RUNS=2000 cargo test -p fos-sim --test world_chaos
/// Long lives take the seeds from 9 million up: only those fill up history, so that it gets thinned.
fn runs(first: u64) {
    let long = first >= LONG;
    let count: u64 = std::env::var("CHAOS_RUNS").ok().and_then(|n| n.parse().ok()).unwrap_or(60);
    let count = if long { count.div_ceil(15) } else { count };
    let mut t = Stats::default();
    for seed in first..first + count {
        let mut w = World::new(seed);
        w.run(steps(seed));
        let s = &w.stats;
        t.crashes += s.crashes;
        t.rotted += s.rotted;
        t.spared_rot += s.spared_rot;
        t.disk_failures += s.disk_failures;
        t.delivered += s.delivered;
        t.uncertain += s.uncertain;
        t.turns += s.turns;
        t.fetched += s.fetched;
        t.outages += s.outages;
        t.compactions += s.compactions;
        t.squeezed += s.squeezed;
        t.unwritten += s.unwritten;
        t.app_inputs += s.app_inputs;
        t.told += s.told;
        t.looks_back += s.looks_back;
        t.rewinds += s.rewinds;
        t.thinned += s.thinned;
        t.updated += s.updated;
        t.erased += s.erased;
        t.fronted += s.fronted;
        t.regretted += s.regretted;
        t.spilled += s.spilled;
        t.confided += s.confided;
        t.quoted += s.quoted;
        t.printed += s.printed;
        t.peeked += s.peeked;
        t.undone += s.undone;
        t.spared += s.spared;
        t.filed += s.filed;
        t.evicted += s.evicted;
        t.commands.extend(&s.commands);
    }
    println!("{t:?}");
    // If any of these is zero, the run proved nothing about it.
    assert!([t.crashes, t.disk_failures, t.delivered, t.uncertain, t.turns, t.fetched, t.outages, t.compactions, t.unwritten, t.app_inputs, t.told, t.looks_back, t.rewinds, t.updated, t.erased, t.fronted, t.regretted, t.spilled, t.confided, t.quoted, t.printed, t.peeked, t.undone, t.spared, t.filed, t.evicted].iter().all(|&n| n > 0));
    assert!(t.rotted > 2 * t.spared_rot, "{} blocks rotted, {} didn't", t.rotted, t.spared_rot);
    assert_eq!(long, t.thinned > 0);
    assert!(long || t.squeezed > 0);
    let missing: Vec<_> = (0..COMMANDS).filter(|n| !t.commands.contains(n)).collect();
    assert!(missing.is_empty(), "no agent gave command {missing:?}, see `number` in world.rs");
}

#[test] fn chaos_a() { runs(0) }
#[test] fn chaos_b() { runs(1_000_000) }
#[test] fn chaos_c() { runs(2_000_000) }
#[test] fn chaos_d() { runs(3_000_000) }
#[test] fn long_a() { runs(LONG) }
#[test] fn long_b() { runs(LONG + 1_000_000) }
#[test] fn long_c() { runs(LONG + 2_000_000) }
#[test] fn long_d() { runs(LONG + 3_000_000) }

#[test]
fn replay() {
    if let Ok(seed) = std::env::var("SEED") {
        let seed = seed.parse().unwrap();
        World::new(seed).run(steps(seed));
    }
}

/// Renaming keeps the content, never overwrites, and is whole after a restart.
#[test]
fn renaming_a_file() {
    use fos_harness::*;
    let disk = Runtime::format(fos_sim::disk::SimDisk::new(1024, 1), 1).unwrap();
    let mut rt = Runtime::open(disk, 1, fos_sim::EXTENSIONS).ok().unwrap().0;
    let mut run = |c| matches!(rt.submit(1, Actor::User, c).unwrap(), Outcome::Done(_));
    let write = |path: &str| Command::FileWrite { path: path.into(), content: path.into() };
    let mv = |path: &str, to: &str| Command::FileMove { path: path.into(), to: to.into() };
    assert!(run(write("a")) && run(write("b")));
    assert!(!run(mv("a", "b")) && !run(mv("a", "a")) && !run(mv("missing", "c")) && !run(mv("a", "")));
    assert!(run(mv("a", "c")));
    let rt = Runtime::open(rt.into_device(), 1, fos_sim::EXTENSIONS).ok().unwrap().0;
    let files: Vec<_> = rt.state().files.iter().map(|(p, f)| (p.as_str(), &*f.content)).collect();
    assert_eq!(files, [("b", "b"), ("c", "a")]);
}

/// An answer can be cut off anywhere, also inside an escape. What it says so
/// far is then the start of what it says in the end, and never part of a command.
#[test]
fn an_unfinished_answer_only_says_what_the_whole_one_will() {
    use fos_harness::{Actor, Command, EffectResult, Runtime};
    let said = "Voilà \u{1f642} \"quoted\" \\ back\nand on";
    let plain = fos_json::json!({"say": said, "commands": [{"do": "file.write", "path": "a", "content": "\"say\": \"no\""}]}).to_string();
    let coded = r#"Sure! {"say" : "Voil\u00e0 \ud83d\ude42 \"quoted\" \\ back\nand on", "done": true}"#.to_string();
    let hidden = r#"{"commands":[{"do":"file.write","path":"a","content":"x"}],"say":"late"}"#.to_string();
    let junk = r#"{"say":"a\qb\u12zz"}"#.to_string();
    for (reply, last) in [(plain, Some(said)), (coded, Some(said)), (hidden, None), (junk, Some("a"))] {
        let disk = Runtime::format(fos_sim::disk::SimDisk::new(1024, 1), 1).unwrap();
        let mut rt = Runtime::open(disk, 1, fos_sim::EXTENSIONS).ok().unwrap().0;
        rt.network(1, Some("x".into())).unwrap();
        rt.submit(1, Actor::User, Command::Prompt { text: "hi".into() }).unwrap();
        let id = rt.pump(1).unwrap()[0].id;
        let events = rt.state().events;
        let mut longest = String::new();
        for end in (0..=reply.len()).filter(|i| reply.is_char_boundary(*i)) {
            rt.answering(id, &reply[..end]);
            rt.answering(id + 1, "{\"say\":\"someone else\"}");
            if let Some(so_far) = rt.saying() {
                assert!(last.is_some_and(|l| l.starts_with(so_far)), "{so_far:?} of {reply}");
                longest = longest.max(so_far.to_string());
            }
        }
        assert_eq!(longest, last.unwrap_or_default());
        assert_eq!(rt.state().events, events);
        rt.effect_done(1, id, EffectResult::Ok(reply)).unwrap();
        assert_eq!(rt.saying(), None);
    }
}

/// Answers to two questions can come at once. The screen shows one of them, and
/// doesn't jump between the two.
#[test]
fn the_last_question_is_the_one_you_hear() {
    use fos_harness::{Actor, Command, EffectResult, Runtime};
    let disk = Runtime::format(fos_sim::disk::SimDisk::new(1024, 1), 1).unwrap();
    let mut rt = Runtime::open(disk, 1, fos_sim::EXTENSIONS).ok().unwrap().0;
    rt.network(1, Some("x".into())).unwrap();
    let ask = |rt: &mut Runtime<_>| {
        rt.submit(1, Actor::User, Command::Prompt { text: "hi".into() }).unwrap();
        rt.pump(1).unwrap()[0].id
    };
    let (one, two) = (ask(&mut rt), ask(&mut rt));
    rt.answering(one, r#"{"say":"one"#);
    assert_eq!(rt.saying(), Some("one"));
    rt.answering(two, r#"{"say":"two"#);
    rt.answering(one, r#"{"say":"one more"#);
    assert_eq!(rt.saying(), Some("two"));
    rt.effect_done(1, two, EffectResult::Ok(r#"{"say":"two"}"#.into())).unwrap();
    rt.answering(one, r#"{"say":"one more"#);
    assert_eq!(rt.saying(), Some("one more"));
}
