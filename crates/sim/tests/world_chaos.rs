//! Whole-system runs in the simulated world. See `World` for the rules checked.
//! Replay one failure with: SEED=123 cargo test -p fos-sim --test world_chaos replay
use fos_sim::world::{Stats, World};

/// Runs per test; raise it for a soak: CHAOS_RUNS=2000 cargo test -p fos-sim --test world_chaos
fn runs(first: u64) {
    let count = std::env::var("CHAOS_RUNS").ok().and_then(|n| n.parse().ok()).unwrap_or(60);
    let mut t = Stats::default();
    for seed in first..first + count {
        let mut w = World::new(seed);
        w.run(300);
        let s = &w.stats;
        t.crashes += s.crashes;
        t.disk_failures += s.disk_failures;
        t.delivered += s.delivered;
        t.uncertain += s.uncertain;
        t.turns += s.turns;
        t.fetched += s.fetched;
        t.outages += s.outages;
        t.compactions += s.compactions;
        t.unwritten += s.unwritten;
        t.app_inputs += s.app_inputs;
    }
    println!("{t:?}");
    // If any of these is zero, the run proved nothing about it.
    assert!([t.crashes, t.disk_failures, t.delivered, t.uncertain, t.turns, t.fetched, t.outages, t.compactions, t.unwritten, t.app_inputs].iter().all(|&n| n > 0));
}

#[test] fn chaos_a() { runs(0) }
#[test] fn chaos_b() { runs(1_000_000) }
#[test] fn chaos_c() { runs(2_000_000) }
#[test] fn chaos_d() { runs(3_000_000) }

#[test]
fn replay() {
    if let Ok(seed) = std::env::var("SEED") {
        World::new(seed.parse().unwrap()).run(300);
    }
}

/// Renaming keeps the content, never overwrites, and is whole after a restart.
#[test]
fn renaming_a_file() {
    use fos_harness::*;
    let disk = Runtime::format(fos_sim::disk::SimDisk::new(1024, 1), 1).unwrap();
    let mut rt = Runtime::open(disk, 1).ok().unwrap().0;
    let mut run = |c| matches!(rt.submit(1, Actor::User, c).unwrap(), Outcome::Done(_));
    let write = |path: &str| Command::FileWrite { path: path.into(), content: path.into() };
    let mv = |path: &str, to: &str| Command::FileMove { path: path.into(), to: to.into() };
    assert!(run(write("a")) && run(write("b")));
    assert!(!run(mv("a", "b")) && !run(mv("a", "a")) && !run(mv("missing", "c")) && !run(mv("a", "")));
    assert!(run(mv("a", "c")));
    let rt = Runtime::open(rt.into_device(), 1).ok().unwrap().0;
    let files: Vec<_> = rt.state().files.iter().map(|(p, f)| (p.as_str(), f.content.as_str())).collect();
    assert_eq!(files, [("b", "b"), ("c", "a")]);
}
