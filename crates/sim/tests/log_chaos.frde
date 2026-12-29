//! The log against a hostile disk: crash at every operation, bit rot, I/O errors.
use fos_log::{history::*, *};
use fos_sim::{disk::SimDisk, Rng};

const BLOCKS: u64 = 128; // 15-block areas, so checkpoints happen constantly

/// An event of this size alone is more than an area holds, and is the same byte again and again.
const LARGE: usize = 70_000;
/// Reference state: the full list of events. The snapshot is that list. It says
/// in short what a large event is, as real state is smaller than what led to it.
fn encode(events: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![];
    for e in events {
        out.extend((e.len() as u32).to_le_bytes());
        out.extend(if e.len() == LARGE { &e[..1] } else { e });
    }
    out
}
fn decode(mut b: &[u8]) -> Vec<Vec<u8>> {
    let mut out = vec![];
    while !b.is_empty() {
        let n = u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
        let kept = if n == LARGE { 1 } else { n };
        out.push(if n == LARGE { vec![b[4]; n] } else { b[4..4 + n].to_vec() });
        b = &b[4 + kept..];
    }
    out
}

struct Run {
    disk: SimDisk,
    acked: Vec<Vec<u8>>,
    /// The batch being written when power failed, if any.
    in_flight: Vec<Vec<u8>>,
    formatted: bool,
    /// How much was in history for certain.
    archived: u64,
    /// An area was overwritten before it was in history, so there may be gaps.
    gaps: bool,
}

fn random_event(rng: &mut Rng) -> Vec<u8> {
    let len = if rng.below(8) == 0 { rng.below(5000) } else { rng.below(60) };
    (0..len).map(|_| rng.next() as u8).collect()
}

/// Move the area that was left to history. In every record, `first` is the
/// number of its first event and the content is the events.
fn archive(log: &mut Log<SimDisk>, rng: &mut Rng) -> Result<(), AppendError> {
    let Some(mut at) = log.unarchived() else { return Ok(()) };
    let mut chapter = None;
    let mut damaged = false;
    while let Some(piece) = log.read(&mut at)? {
        let Piece::Events { first, events } = piece else {
            if piece == Piece::Damaged {
                damaged = true;
            }
            continue;
        };
        let last = first + events.len() as u64 - 1;
        if last <= log.history().through() {
            continue; // From before an interruption.
        }
        let content = Packed::of(&encode(&events));
        let mut marks = [0; MARKS];
        for n in first..=last {
            mark(&mut marks, &n.to_string());
        }
        let note = Note { kind: Kind::Events, first, last, from: first * 10, to: last * 10, chapter, ends: true, marks };
        let pos = loop {
            if let Some(pos) = log.put_history(0, note, &content)? {
                break pos;
            }
            // Out of room: the oldest goes. That must count before it is reused.
            let Some(old) = log.history_start(0) else { break 0 };
            log.drop_history(0, old.end());
            if log.commit_history() == Err(AppendError::Full) {
                return Ok(());
            }
        };
        log.archived(last);
        if rng.below(4) > 0 {
            chapter = chapter.or(Some(pos));
        }
    }
    if damaged {
        log.archived(log.base() - 1);
    }
    match log.commit_history() {
        Err(AppendError::Full) if rng.below(2) == 0 => {
            log.revert_history();
            Ok(())
        }
        Err(AppendError::Full) => Ok(()),
        r => r,
    }
}

/// Run a workload until it finishes or the disk fails.
fn workload(disk: SimDisk, seed: u64, steps: u64) -> Run {
    let mut rng = Rng::new(seed);
    let mut run = Run { disk: SimDisk::new(BLOCKS, 0), acked: vec![], in_flight: vec![], formatted: false, archived: 0, gaps: false };
    let mut log = match Log::format(disk.clone(), seed | 1, &[]) {
        Ok(l) => l,
        Err(_) => {
            // `format` consumes the device; replay the same operations to get it back.
            let mut d = disk;
            let _ = Log::format(&mut Borrowed(&mut d), seed | 1, &[]);
            run.disk = d;
            return run;
        }
    };
    run.formatted = true;
    let mut frozen: Vec<u8> = vec![];
    for _ in 0..steps {
        let mut batch: Vec<_> = (0..1 + rng.below(3)).map(|_| random_event(&mut rng)).collect();
        let large = seed % 5 == 4 && rng.below(20) == 0;
        if large {
            batch[0] = vec![rng.next() as u8; LARGE];
        }
        let mut r = log.append(&batch);
        if r == Err(AppendError::Full) {
            // Keep the reference state small enough to fit in one area.
            if encode(&run.acked).len() > 20_000 {
                break;
            }
            if rng.below(8) > 0 {
                log.abandon_checkpoint();
                if archive(&mut log, &mut rng) == Err(AppendError::Failed) {
                    run.in_flight = batch;
                    break;
                }
            }
            run.gaps |= large || log.unarchived().is_some() || log.history().pending();
            r = if large || rng.below(2) == 0 {
                // What didn't fit goes along with the snapshot, or is only in its state.
                let mut all = run.acked.clone();
                all.extend(batch.iter().cloned());
                log.checkpoint(&encode(&all), &batch).map(|_| 0)
            } else {
                log.checkpoint(&encode(&run.acked), &[]).and_then(|_| log.append(&batch))
            };
        }
        match r {
            Ok(_) => run.acked.extend(batch),
            Err(_) => {
                run.in_flight = batch;
                break;
            }
        }
        // Sometimes a checkpoint is written bit by bit while events keep coming.
        let r = if log.checkpointing() {
            let n = frozen.len().min(1 + rng.below(9000) as usize);
            match log.write_checkpoint(&frozen[..n]) {
                Ok(()) => {
                    frozen.drain(..n);
                    if frozen.is_empty() { log.finish_checkpoint() } else { Ok(()) }
                }
                r => r,
            }
        } else if rng.below(6) == 0 && (rng.below(9) == 0 || log.unarchived().is_none()) {
            frozen = encode(&run.acked);
            run.gaps |= log.unarchived().is_some() || log.history().pending();
            log.begin_checkpoint()
        } else if rng.below(3) == 0 {
            archive(&mut log, &mut rng)
        } else {
            Ok(())
        };
        if r.is_ok() && !log.history().pending() {
            run.archived = log.history().through();
        }
        if r == Err(AppendError::Failed) {
            break;
        }
    }
    run.disk = log.into_device();
    run
}

struct Borrowed<'a>(&'a mut SimDisk);
impl BlockDevice for &mut Borrowed<'_> {
    fn blocks(&self) -> u64 { self.0.blocks() }
    fn read(&mut self, b: u64, buf: &mut [u8]) -> Result<(), IoError> { self.0.read(b, buf) }
    fn write(&mut self, b: u64, buf: &[u8]) -> Result<(), IoError> { self.0.write(b, buf) }
    fn flush(&mut self) -> Result<(), IoError> { self.0.flush() }
}

fn recovered(o: &Opened<SimDisk>) -> Vec<Vec<u8>> {
    let mut all = decode(&o.snapshot);
    all.extend(o.events.iter().cloned());
    all
}

/// Everything acknowledged is there, in order, and at most the in-flight batch follows.
fn check(got: &[Vec<u8>], run: &Run, what: &str) {
    assert!(got.len() >= run.acked.len(), "{what}: lost {} acknowledged events", run.acked.len() - got.len());
    assert!(got[..run.acked.len()] == run.acked[..], "{what}: acknowledged events changed");
    let extra = &got[run.acked.len()..];
    assert!(extra.is_empty() || extra == &run.in_flight[..], "{what}: partial or invented batch");
}

/// What is in history is exactly what happened, and what is not in it yet is
/// still in the area before. With `whole`, nothing may be missing.
fn check_history(log: &mut Log<SimDisk>, all: &[Vec<u8>], whole: bool, what: &str) {
    let through = log.history().through();
    let mut at = log.history_start(0);
    let mut next = at.map_or(through + 1, |e| e.first);
    while let Some(e) = at {
        let content = log.content(&e);
        assert!(content.is_some() || !whole, "{what}: unreadable history");
        if let Some(c) = content {
            assert!(decode(&c) == all[e.first as usize - 1..e.last as usize], "{what}: history changed");
        }
        assert!(e.first == next || !whole, "{what}: gap in history at {next}");
        if whole {
            for n in [e.first, (e.first + e.last) / 2, e.last] {
                assert!(marked(&e.marks, &n.to_string()));
                assert_eq!(log.find_history(Moment::Event(n)), Some(e), "{what}: finding event {n}");
                assert_eq!(log.find_history(Moment::Time(n * 10 + 1)), Some(e), "{what}: finding time {n}");
            }
        }
        next = e.last + 1;
        at = log.history_from(0, e.end());
    }
    if whole {
        assert_eq!(next, through + 1, "{what}: end of history");
        let mut seen = through + 1;
        for mut at in log.unarchived().into_iter().chain([log.live()]) {
            while let Some(p) = log.read(&mut at).unwrap() {
                match p {
                    Piece::Snapshot { seq, bytes } => {
                        assert!(seq <= seen, "{what}: gap before event {seq}");
                        assert!(decode(&bytes) == all[..seq as usize - 1], "{what}: snapshot");
                    }
                    Piece::Events { first, events } => {
                        assert!(events[..] == all[first as usize - 1..][..events.len()], "{what}: area");
                        seen = first + events.len() as u64;
                    }
                    Piece::Damaged => panic!("{what}: damaged area"),
                }
            }
        }
        assert_eq!(seen, all.len() as u64 + 1, "{what}: areas");
    }
}

/// What the areas hold is what happened, and what is missing between them is said.
fn check_areas(log: &mut Log<SimDisk>, all: &[Vec<u8>], what: &str) -> bool {
    let (mut seen, mut gap, mut gaps) = (None, false, false);
    for mut at in log.unarchived().into_iter().chain([log.live()]) {
        while let Some(p) = log.read(&mut at).unwrap() {
            match p {
                Piece::Snapshot { seq, bytes } => {
                    assert!(gap || seen.is_none_or(|n| seq <= n), "{what}: a gap before event {seq} that nobody hears of");
                    assert!(decode(&bytes) == all[..seq as usize - 1], "{what}: snapshot");
                    seen = Some(seq);
                }
                Piece::Events { first, events } => {
                    assert!(events[..] == all[first as usize - 1..][..events.len()], "{what}: area");
                    seen = Some(first + events.len() as u64);
                }
                Piece::Damaged => (gap, gaps) = (true, true),
            }
        }
    }
    assert_eq!((seen, log.next_seq()), (Some(all.len() as u64 + 1), all.len() as u64 + 1), "{what}: numbers go on");
    gaps
}

fn crash_at_every_op(seeds: std::ops::Range<u64>) {
    let (mut crashes, mut whole) = (0, 0);
    // Crashes while more was saved than an area holds: it's gone, it's there, and it was there before with its gap in sight.
    let mut large = [0; 3];
    for seed in seeds {
        let total = workload(SimDisk::new(BLOCKS, seed), seed, 60).disk.ops;
        for at in 0..total {
            let mut disk = SimDisk::new(BLOCKS, seed ^ (at << 20));
            disk.crash_in = Some(at);
            let mut run = workload(disk, seed, 60);
            let what = format!("seed {seed} op {at}");
            run.disk.power_cycle();
            // Crash again during recovery itself, sometimes.
            if at % 3 == 0 && run.formatted {
                run.disk.crash_in = Some(at % 4);
                run.disk = match Log::open(run.disk) {
                    Ok(o) => o.log.into_device(),
                    Err((_, d)) => d,
                };
                run.disk.power_cycle();
            }
            match Log::open(std::mem::replace(&mut run.disk, SimDisk::new(1, 0))) {
                Ok(mut o) => {
                    let mut got = recovered(&o);
                    check(&got, &run, &what);
                    assert!(o.log.history().through() >= run.archived, "{what}: history went back");
                    check_history(&mut o.log, &got, !run.gaps, &what);
                    let gap = check_areas(&mut o.log, &got, &what);
                    if run.in_flight.iter().any(|e| e.len() == LARGE) {
                        large[(got.len() > run.acked.len()) as usize] += 1;
                    }
                    large[2] += (gap && got.iter().any(|e| e.len() == LARGE)) as u64;
                    // It must still be usable, and what it recovered must be stable.
                    archive(&mut o.log, &mut Rng::new(at)).unwrap();
                    got.push(b"after".to_vec());
                    if o.log.append(&[b"after"]) == Err(AppendError::Full) {
                        run.gaps |= o.log.unarchived().is_some() || o.log.history().pending();
                        o.log.checkpoint(&encode(&got), &[b"after".to_vec()]).unwrap();
                    }
                    let mut again = Log::open(o.log.into_device()).unwrap();
                    assert!(recovered(&again) == got, "{what}: unstable");
                    check_history(&mut again.log, &got, !run.gaps, &what);
                    check_areas(&mut again.log, &got, &what);
                }
                Err((OpenError::Blank, _)) if !run.formatted => {}
                // A garbage sector can land on the header of a device being formatted.
                Err((OpenError::Foreign, _)) if !run.formatted => {}
                Err((e, _)) => panic!("{what}: {e:?}"),
            }
            crashes += 1;
            whole += !run.gaps as u64;
        }
    }
    println!("{crashes} crashes, {whole} of them without gaps, {large:?} around a large batch");
    assert!(large.iter().all(|n| *n > 0), "{large:?}");
    assert!(crashes > 500 && whole > crashes / 2);
}
#[test] fn crash_at_every_op_a() { crash_at_every_op(0..25) }
#[test] fn crash_at_every_op_b() { crash_at_every_op(25..50) }
#[test] fn crash_at_every_op_c() { crash_at_every_op(50..75) }
#[test] fn crash_at_every_op_d() { crash_at_every_op(75..100) }

#[test]
fn single_mirror_rot_is_always_repaired() {
    for seed in 0..300 {
        let mut run = workload(SimDisk::new(BLOCKS, seed), seed, 50);
        let mut rng = Rng::new(seed ^ 0xabc);
        let mirror = rng.below(2) * (BLOCKS / 2);
        for b in 0..BLOCKS / 2 {
            if rng.below(3) == 0 {
                run.disk.rot(mirror + b);
            }
        }
        let mut o = Log::open(run.disk.clone()).unwrap_or_else(|e| panic!("seed {seed}: {:?}", e.0));
        check(&recovered(&o), &run, "rot");
        check_history(&mut o.log, &run.acked, !run.gaps, &format!("rot {seed}"));
        let o = Log::open(o.log.into_device()).unwrap();
        assert_eq!(o.report.repaired, 0, "repairs should have stuck");
    }
}

/// Damage both copies of one block. The log may refuse to open, or open with
/// everything intact. The only undetectable loss is the very last batch, which
/// looks exactly like a torn write. Damaged history never stops it, and is
/// never mistaken for the truth.
#[test]
fn double_rot_is_never_silent() {
    let (mut refused, mut intact, mut tail) = (0, 0, 0);
    for seed in 0..900 {
        let mut run = workload(SimDisk::new(BLOCKS, seed), seed, 40);
        let mut rng = Rng::new(seed ^ 0xdef);
        let (block, byte) = (rng.below(BLOCKS / 2), rng.below(200) as usize);
        run.disk.rot_at(block, byte);
        run.disk.rot_at(block + BLOCKS / 2, byte);
        match Log::open(run.disk.clone()) {
            Err(_) => {
                assert!(!history::blocks(BLOCKS).unwrap().contains(&block), "seed {seed}: refused because of history");
                refused += 1
            }
            Ok(mut o) => {
                let got = recovered(&o);
                assert!(run.acked.starts_with(&got), "seed {seed}: invented data");
                let lost = run.acked.len() - got.len();
                assert!(lost <= 3, "seed {seed}: silently lost {lost} events");
                check_history(&mut o.log, &run.acked, false, "double rot");
                for n in 0..got.len() as u64 {
                    let _ = o.log.find_history(Moment::Event(n));
                }
                if lost > 0 { tail += 1 } else { intact += 1 }
            }
        }
    }
    println!("refused {refused}, intact {intact}, lost only the last batch {tail}");
    assert!(refused > 0 && intact > 0);
}

#[test]
fn transient_io_errors_never_lose_acknowledged_events() {
    for seed in 0..400 {
        let mut disk = SimDisk::new(BLOCKS, seed);
        disk.io_error_permille = 30;
        let mut run = workload(disk, seed, 40);
        run.disk.io_error_permille = 0;
        run.disk.power_cycle();
        match Log::open(run.disk.clone()) {
            Ok(mut o) => {
                let got = recovered(&o);
                check(&got, &run, &format!("seed {seed}"));
                check_history(&mut o.log, &got, false, &format!("seed {seed}"));
            }
            Err((OpenError::Blank | OpenError::Foreign, _)) if !run.formatted => {}
            Err((e, _)) => panic!("seed {seed}: {e:?}"),
        }
    }
}

/// Arbitrary bytes on disk must never panic or hang recovery.
#[test]
fn fuzz_open_garbage() {
    for seed in 0..2000u64 {
        let mut run = workload(SimDisk::new(BLOCKS, seed), seed, 30);
        for _ in 0..1 + run.disk.rng.below(40) {
            let b = run.disk.rng.below(BLOCKS);
            run.disk.rot(b);
        }
        if let Ok(mut o) = Log::open(run.disk) {
            let mut at = o.log.history_start(0);
            while let Some(e) = at {
                let _ = (o.log.content(&e), o.log.find_history(Moment::Time(e.from)));
                at = o.log.history_from(0, e.end());
            }
        }
    }
    // The same with a map in front, which may be damaged too.
    for seed in 0..2000u64 {
        let mut log = Log::format(Sparse::open(SimDisk::new(BLOCKS + 2, seed), true).ok().unwrap(), seed, b"x").unwrap();
        log.append(&[b"y"]).unwrap();
        let mut disk = log.into_device().into_device();
        for _ in 0..1 + disk.rng.below(40) {
            let b = disk.rng.below(BLOCKS + 2);
            disk.rot(b);
        }
        let new = disk.rng.below(2) == 0;
        if let Ok(disk) = Sparse::open(disk, new) {
            assert!(!matches!(Log::open(disk), Err((OpenError::Blank, _))), "seed {seed}: something was saved here");
        }
    }
}

/// Whoever opens a disk may be wrong about what it is. That must not cost anything.
#[test]
fn a_map_goes_by_what_is_on_the_disk() {
    let saved = |r: Result<Opened<Sparse<SimDisk>>, _>| r.map(|o| o.events).map_err(|(e, _): (OpenError, _)| e);
    // It isn't new.
    let mut log = Log::format(Sparse::open(SimDisk::new(BLOCKS + 2, 1), true).ok().unwrap(), 1, b"").unwrap();
    log.append(&[b"kept"]).unwrap();
    let disk = log.into_device().into_device();
    assert_eq!(saved(Log::open(Sparse::open(disk.clone(), true).ok().unwrap())), Ok(vec![b"kept".to_vec()]));
    // One copy of the map stayed as it was before this was saved, although the disk said otherwise.
    for stale in 0..2 {
        let mut empty = Sparse::open(SimDisk::new(BLOCKS + 2, 1), false).ok().unwrap().into_device();
        let mut map = [0; BLOCK];
        empty.read(stale, &mut map).unwrap();
        let mut d = disk.clone();
        d.write(stale, &map).unwrap();
        let mut other = d.clone();
        other.write(1 - stale, &[7; BLOCK]).unwrap();
        assert_eq!(saved(Log::open(reopen(other, false))), Ok(vec![b"kept".to_vec()]), "only copy {stale} is left");
        for seed in 0..50 {
            let mut other = d.clone();
            (other.read_error_permille, other.rng) = (500, Rng::new(seed));
            let mut other = reopen(other, false).into_device();
            other.read_error_permille = 0;
            assert_eq!(saved(Log::open(reopen(other, false))), Ok(vec![b"kept".to_vec()]), "copy {stale}, seed {seed}");
        }
        let mut stuck = d.clone();
        stuck.crash_in = Some(0);
        assert!(matches!(Sparse::open(stuck, false), Err((OpenError::Io, _))), "copy {stale} wasn't repaired");
        assert_eq!(saved(Log::open(Sparse::open(d, false).ok().unwrap())), Ok(vec![b"kept".to_vec()]), "copy {stale}");
    }
    // It has no map.
    let mut log = Log::format(SimDisk::new(BLOCKS, 1), 1, b"").unwrap();
    log.append(&[b"kept"]).unwrap();
    for new in [false, true] {
        let Err((e, disk)) = Sparse::open(log.into_device(), new) else { panic!("took a log for a map") };
        assert_eq!(e, OpenError::Foreign);
        log = Log::open(disk).unwrap().log;
        assert_eq!(log.next_seq(), 2);
    }
    // Nor has one from before there was history.
    let mut old = SimDisk::new(BLOCKS, 1);
    let mut first = [0; BLOCK];
    first[..8].copy_from_slice(b"FRDELOG1");
    old.write(0, &first).unwrap();
    for new in [false, true] {
        let Err((e, mut disk)) = Sparse::open(old, new) else { panic!("took an old log for a map") };
        assert_eq!(e, OpenError::Foreign);
        assert!(disk.block(0) == first, "it was changed");
        old = disk;
    }
}

/// Any moment in a long history is a few reads away.
#[test]
fn finds_any_moment_quickly() {
    let mut log = Log::format(Counted { inner: SimDisk::new(40_000, 1), reads: 0 }, 1, &[]).unwrap();
    let note = |n: u64| Note { kind: Kind::Events, first: n * 5, last: n * 5 + 4, from: n * 100, to: n * 100 + 99, chapter: None, ends: true, marks: [0; MARKS] };
    let mut n = 1;
    while log.put_history(0, note(n), &Packed::of(b"x")).unwrap().is_some() {
        n += 1;
    }
    log.commit_history().unwrap();
    assert!(n > 5000);
    let mut rng = Rng::new(3);
    let mut worst = 0;
    for _ in 0..2000 {
        let k = 1 + rng.below(n - 1);
        log.device().reads = 0;
        assert_eq!(log.find_history(Moment::Event(k * 5 + 3)).unwrap().first, k * 5);
        assert_eq!(log.find_history(Moment::Time(k * 100 + 50)).unwrap().first, k * 5);
        worst = worst.max(log.device().reads);
    }
    println!("{n} records, at most {worst} reads for two searches");
    assert!(worst < 120);
}
struct Counted {
    inner: SimDisk,
    reads: u64,
}
impl BlockDevice for Counted {
    fn blocks(&self) -> u64 { self.inner.blocks() }
    fn read(&mut self, b: u64, buf: &mut [u8]) -> Result<(), IoError> { self.reads += 1; self.inner.read(b, buf) }
    fn write(&mut self, b: u64, buf: &[u8]) -> Result<(), IoError> { self.inner.write(b, buf) }
    fn flush(&mut self) -> Result<(), IoError> { self.inner.flush() }
}

#[test]
fn refuses_someone_elses_disk() {
    let mut d = SimDisk::new(BLOCKS, 1);
    d.write(0, &[7u8; BLOCK]).unwrap();
    assert_eq!(Log::open(d).unwrap_err().0, OpenError::Foreign);
    let mut d = SimDisk::new(BLOCKS, 1);
    let mut b = [0u8; BLOCK];
    b[..8].copy_from_slice(b"FRDELOG1");
    d.write(0, &b).unwrap();
    assert_eq!(Log::open(d).unwrap_err().0, OpenError::Old);
    assert_eq!(Log::open(SimDisk::new(BLOCKS, 1)).unwrap_err().0, OpenError::Blank);
}

/// The power fails at every point while a record of history is rewritten. It's
/// always the old or the new one, and doing it again leaves nothing of the old.
#[test]
fn rewriting_history_survives_anything() {
    let (mut old, mut new) = (0, 0);
    for seed in 0..60 {
        for at in 0.. {
            let mut log = Log::format(SimDisk::new(BLOCKS, seed * 100 + at), 1, &[]).unwrap();
            let long = |word: &str| (0..900).map(|n| format!("{word} {n} ")).collect::<String>().into_bytes();
            let note = Note { kind: Kind::Events, first: 1, last: 5, from: 1, to: 5, chapter: None, ends: true, marks: [0; MARKS] };
            let pos = log.put_history(0, note, &Packed::of(&long("secret"))).unwrap().unwrap();
            log.commit_history().unwrap();
            let e = log.entry(0, pos).unwrap();
            log.device().crash_in = Some(at);
            let done = log.rewrite_history(&[(e, Packed::of(b"public"))]).is_ok_and(|done| done == Rewrite::Done);
            let mut disk = log.into_device();
            disk.power_cycle();
            let mut log = Log::open(disk).unwrap().log;
            let e = log.entry(0, pos).expect("a record");
            let mut is = None;
            if seed % 2 == 0 {
                // One copy may not be readable now, and come back later.
                log.device().read_error_permille = 700;
                is = (0..100).find_map(|_| log.content(&e));
                log.device().read_error_permille = 0;
            }
            let is = is.or_else(|| log.content(&e)).unwrap_or_else(|| panic!("seed {seed}, cut {at}: neither the old nor the new one"));
            assert!(is == b"public" || !done && is == long("secret"), "seed {seed}, cut {at}");
            if is == b"public" { new += 1 } else { old += 1 }
            if is != b"public" {
                assert!(log.rewrite_history(&[(e, Packed::of(b"public"))]).unwrap() == Rewrite::Done);
            }
            assert!(!log.device().holds("secret"), "seed {seed}, cut {at}: a copy is out of date");
            // The new content is short, so nothing may be left after the first sector.
            let start = blocks(BLOCKS).unwrap().start;
            let records: Vec<_> = (start..BLOCKS).map(|b| log.device().block(b)).filter(|b| content_at(b).is_some()).collect();
            assert_eq!(records.len(), 2, "one in each mirror");
            assert!(records.iter().all(|b| b[512..].iter().all(|b| *b == 0)), "seed {seed}, cut {at}: old content behind the new");
            if done {
                break;
            }
        }
    }
    println!("{old} old, {new} new");
    assert!(old > 20 && new > 60);
}

/// A log with a state in three records, and where they are.
fn with_state(seed: u64) -> (Log<SimDisk>, Vec<u64>) {
    let mut log = Log::format(SimDisk::new(BLOCKS, seed), 1, &[]).unwrap();
    let mut places = vec![];
    for n in 0..3 {
        let chapter = places.first().copied();
        let note = Note { kind: Kind::Key, first: 1, last: 1, from: 1, to: 1, chapter, ends: n == 2, marks: [0; MARKS] };
        places.push(log.put_history(0, note, &Packed::of(&part("first", n))).unwrap().unwrap());
    }
    log.commit_history().unwrap();
    (log, places)
}
fn part(word: &str, n: usize) -> Vec<u8> {
    (0..500).map(|i| format!("{word} {n} {i} ")).collect::<String>().into_bytes()
}
/// Which of these words the state has. It must be the same in all its parts.
fn word(log: &mut Log<SimDisk>, first: u64, what: &str) -> Option<&'static str> {
    let first = log.entry(0, first)?;
    let parts: Vec<_> = log.key(&first)?.iter().map(|(_, p)| p.open().unwrap()).collect();
    let is = ["first", "second", "third"].into_iter().find(|w| parts.iter().enumerate().all(|(n, p)| *p == part(w, n)));
    assert!(is.is_some() && parts.len() == 3, "{what}: some parts are old and some are new");
    is
}
/// Write another word, after reading what is there, and what an erase does if that can't be.
fn rewrite(log: &mut Log<SimDisk>, places: &[u64], word: &str) -> bool {
    let first = log.entry(0, places[0]);
    let whole = first.and_then(|e| log.key(&e));
    let entries: Vec<Entry> = match whole {
        Some(parts) => parts.into_iter().map(|(e, _)| e).collect(),
        None => places.iter().filter_map(|p| log.entry(0, *p)).collect(),
    };
    let records: Vec<_> = entries.iter().enumerate().map(|(n, e)| (*e, Packed::of(&part(word, n)))).collect();
    log.rewrite_history(&records).is_ok_and(|done| done == Rewrite::Done)
}

/// The same for a state in several records. Some old and some new ones are no state at all.
#[test]
fn rewriting_a_state_survives_anything() {
    let mut count = std::collections::BTreeMap::new();
    for seed in 0..60 {
        for at in 0.. {
            let what = format!("seed {seed}, cut {at}");
            let (mut log, places) = with_state(seed * 100 + at);
            assert!(rewrite(&mut log, &places, "second"));
            log.device().crash_in = Some(at);
            let done = rewrite(&mut log, &places, "third");
            let mut disk = log.into_device();
            disk.power_cycle();
            let mut log = Log::open(disk).unwrap().log;
            let is = word(&mut log, places[0], &what).unwrap_or_else(|| panic!("{what}: neither the old nor the new one"));
            assert!(is == "third" || is == "second" && !done, "{what}: {is}");
            *count.entry(is).or_insert(0) += 1;
            assert!(rewrite(&mut log, &places, "third"));
            assert!(!log.device().holds("second"), "{what}: a copy is out of date");
            if done {
                break;
            }
        }
    }
    println!("{count:?}");
    assert!(count.len() == 2 && count.values().all(|n| *n > 60));
}

/// Two rewrites, each with a cut anywhere, and damage to any copy between them, after them,
/// or both. What can be read is one state, or nothing. That is also so when a part is lost.
#[test]
fn a_state_is_whole_or_nothing() {
    let ring = blocks(BLOCKS).unwrap().start;
    let mut count = std::collections::BTreeMap::new();
    // All that was written before the cut has landed, or all but the last write.
    let cut = |log: Log<SimDisk>, lost: bool| {
        let mut disk = log.into_device();
        disk.cut_in_order(lost);
        Log::open(disk).unwrap().log
    };
    for (first, second) in (0..9).flat_map(|a| (0..9).map(move |b| (a, b))) {
        for (damaged, lost) in (0..49).map(|n| (n, (first + second + n) % 2 == 1)) {
            let (mut log, places) = with_state(1);
            let what = format!("cuts {first} and {second}, damage {damaged}");
            let rot = |log: &mut Log<SimDisk>, n: u64| {
                if let Some(pos) = places.get(n as usize / 2) {
                    log.device().rot_at(ring + pos + n % 2 * BLOCKS / 2, [0, 300][(first + second) as usize % 2]);
                }
            };
            log.device().crash_in = Some(first);
            rewrite(&mut log, &places, "second");
            let mut log = cut(log, lost);
            rot(&mut log, damaged % 7);
            log.device().crash_in = Some(second);
            rewrite(&mut log, &places, "third");
            let mut log = cut(log, lost);
            rot(&mut log, damaged / 7);
            let is = word(&mut log, places[0], &what);
            *count.entry(is).or_insert(0) += 1;
            // What was read once stays that way.
            assert!(is.is_none() || is == word(&mut log, places[0], &what), "{what}");
        }
    }
    println!("{count:?}");
    assert!(count.len() == 4);
    for lost in 0..3 {
        let (mut log, places) = with_state(1);
        for m in 0..2 {
            log.device().rot_at(ring + places[lost] + m * BLOCKS / 2, 0);
        }
        assert_eq!(word(&mut log, places[0], "a part is lost"), None);
    }
}

/// A record is whole when its last sector is still the old one, if the record
/// ends before it. What was there must go all the same.
#[test]
fn nothing_old_stays_behind_a_record() {
    let mut whole = 0;
    for seed in 0..300 {
        let mut log = Log::format(SimDisk::new(BLOCKS, seed), 1, &[]).unwrap();
        let old = b"secret ".repeat(BLOCK / 7 + 1);
        let end = blocks(BLOCKS).unwrap().end; // rounding leaves a block or two that nothing uses
        for block in (0..BLOCKS).filter(|b| b % (BLOCKS / 2) < end) {
            if log.device().block(block).iter().all(|b| *b == 0) {
                log.device().write(block, &old[..BLOCK]).unwrap();
            }
        }
        log.device().flush().unwrap();
        log.device().crash_in = Some(2); // both copies are written, but not flushed
        assert!(log.append(&[b"new"]).is_err());
        let mut disk = log.into_device();
        disk.power_cycle();
        let opened = Log::open(disk).unwrap();
        whole += opened.events.len();
        let (mut log, mut wipe) = (opened.log, Wipe::default());
        while !log.wipe_unused(&mut wipe).unwrap() {}
        assert!(!log.device().holds("secret"), "seed {seed}");
    }
    println!("{whole} whole");
    assert!(whole > 100);
}

/// Until a drop is saved, the power can go and bring the dropped records back. So
/// nothing may be written over them before that.
#[test]
fn dropped_history_stays_until_that_is_saved() {
    let mut log = Log::format(SimDisk::new(BLOCKS, 1), 1, &[]).unwrap();
    let note = |n| Note { kind: Kind::Events, first: n, last: n, from: n, to: n, chapter: None, ends: true, marks: [0; MARKS] };
    let mut kept = vec![];
    while let Some(pos) = log.put_history(0, note(1 + kept.len() as u64), &Packed::of(b"old")).unwrap() {
        kept.push(pos);
    }
    log.commit_history().unwrap();
    let old = kept.len();
    assert!(old > 3);
    log.drop_history(0, kept[old - 1]);
    // It's full of what may still come back.
    assert_eq!(log.put_history(0, note(100), &Packed::of(b"new")).unwrap(), None);
    let mut disk = log.into_device();
    disk.power_cycle();
    let mut log = Log::open(disk).unwrap().log;
    for pos in kept {
        let e = log.entry(0, pos).expect("a record that was never given up");
        assert_eq!(log.content(&e).unwrap(), b"old");
    }
    // Once it's saved, there is room.
    log.drop_history(0, u64::MAX);
    log.commit_history().unwrap();
    assert!(log.put_history(0, note(100), &Packed::of(b"new")).unwrap().is_some());
}

/// Dropped history is only free once that is committed. Clearing the disk must
/// not skip it, or say that it's done before.
#[test]
fn dropped_history_is_cleared_too() {
    for full in [false, true] {
        let mut log = Log::format(SimDisk::new(BLOCKS, 1), 1, &[]).unwrap();
        let note = Note { kind: Kind::Events, first: 1, last: 5, from: 1, to: 5, chapter: None, ends: true, marks: [0; MARKS] };
        log.put_history(0, note, &Packed::of(b"secret")).unwrap().unwrap();
        log.commit_history().unwrap();
        log.drop_history(0, u64::MAX);
        if full {
            while log.commit_history() != Err(AppendError::Full) {
                // Back and forth, so that there is always something to commit.
                let end = log.put_history(1, note, &Packed::of(b"other")).unwrap();
                log.drop_history(1, end.expect("room"));
            }
            let mut wipe = Wipe::default();
            assert!((0..100).all(|_| !log.wipe_unused(&mut wipe).unwrap()), "it isn't clear yet");
            assert!(log.device().holds("secret"));
            log.checkpoint(&[], &[]).unwrap();
        }
        let mut wipe = Wipe::default();
        while !log.wipe_unused(&mut wipe).unwrap() {}
        assert!(!log.device().holds("secret"), "full: {full}");
    }
}

/// Taking words out can make the rest a little larger, however full its blocks are.
#[test]
fn a_record_has_room_to_be_packed_again() {
    let mut rng = Rng::new(1);
    let note = Note { kind: Kind::Events, first: 1, last: 5, from: 1, to: 5, chapter: None, ends: true, marks: [0; MARKS] };
    // Nothing that gets smaller, up to the end of the first block and past it.
    for len in BLOCK - 400..BLOCK {
        let mut log = Log::format(SimDisk::new(BLOCKS, 1), 1, &[]).unwrap();
        let mut content = (0..len).map(|_| rng.below(256) as u8).collect::<Vec<_>>();
        let pos = log.put_history(0, note, &Packed::of(&content)).unwrap().unwrap();
        let e = log.history_from(0, pos).unwrap();
        content.extend_from_slice(b"a few more");
        assert!(log.rewrite_history(&[(e, Packed::of(&content))]).unwrap() == Rewrite::Done, "{len}");
    }
}

/// A record that doesn't fit before the end of a ring leaves a gap there, which counts
/// as used. What was in it before has to go too.
#[test]
fn gaps_in_history_are_cleared_too() {
    let mut log = Log::format(SimDisk::new(BLOCKS, 1), 1, &[]).unwrap();
    let note = Note { kind: Kind::Events, first: 1, last: 5, from: 1, to: 5, chapter: None, ends: true, marks: [0; MARKS] };
    let mut rng = Rng::new(1);
    // Nothing that gets smaller, so that it takes this many blocks.
    let mut large = |blocks: usize| (0..blocks * BLOCK - 1000).map(|_| rng.below(256) as u8).collect::<Vec<_>>();
    let mut secret = large(3);
    let at = secret.len() - 20;
    secret[at..at + 6].copy_from_slice(b"secret");
    let len = log.history_size(0);
    // Goes on until three blocks before the end, and gives up what is there.
    let near_end = |log: &mut Log<SimDisk>| {
        while log.put_history(0, note, &Packed::of(b"small")).unwrap().unwrap() % len != len - 4 {}
        log.drop_history(0, u64::MAX);
        log.commit_history().unwrap();
    };
    near_end(&mut log);
    assert_eq!(log.put_history(0, note, &Packed::of(&secret)).unwrap(), Some(len - 3));
    log.drop_history(0, u64::MAX);
    log.commit_history().unwrap();
    near_end(&mut log);
    assert!(log.device().holds("secret"));
    assert_eq!(log.put_history(0, note, &Packed::of(&large(4))).unwrap(), Some(2 * len));
    cleared(&mut log, 2 * len);
    // Older versions left what was there. Damage next to it makes no difference.
    for damage in [None, Some(len + len - 4), Some(2 * len)] {
        let mut disk = log.device().clone();
        disk.power_cycle();
        let start = blocks(BLOCKS).unwrap().start;
        for m in 0..2 {
            let ring = start + m * BLOCKS / 2;
            disk.write(ring + len - 2, &b"secret".repeat(BLOCK)[..BLOCK]).unwrap();
            damage.inspect(|pos| disk.rot_at(ring + pos % len, 0));
        }
        disk.flush().unwrap();
        let mut log = Log::open(disk).unwrap().log;
        assert!(log.device().holds("secret"));
        let mut at = 0;
        while let Some(e) = log.clear_history_to(0, at).unwrap() {
            at = e.end();
        }
        // It counts at once, also if the power fails now.
        let mut disk = log.into_device();
        disk.power_cycle();
        assert!(!disk.holds("secret"), "{damage:?}");
    }
    // It may also be a record that never counted, and still looks like one.
    let mut log = Log::format(SimDisk::new(BLOCKS, 1), 1, &[]).unwrap();
    while log.put_history(0, note, &Packed::of(b"small")).unwrap().unwrap() % len != len - 4 {}
    log.commit_history().unwrap();
    log.put_history(0, note, &Packed::of(b"small")).unwrap().unwrap();
    log.put_history(0, note, &Packed::of(b"secret")).unwrap().unwrap();
    log.revert_history();
    let before = log.history_from(0, 4).unwrap().pos;
    log.drop_history(0, before);
    log.commit_history().unwrap();
    assert_eq!(log.put_history(0, note, &Packed::of(&large(4))).unwrap(), Some(len));
    cleared(&mut log, len);
}

/// The power fails at every point while one mirror of the live area is mended. The other one
/// has all of it until then.
#[test]
fn mending_survives_anything() {
    let event = |n: usize| vec![b'a' + n as u8; 9000 + n];
    let mut log = Log::format(SimDisk::new(2048, 1), 1, b"state").unwrap();
    log.append(&[event(0)]).unwrap();
    let area = log.capacity_bytes() / BLOCK as u64;
    let (mut cuts, mut mended) = (0, 0);
    for m in 0..2 {
        let areas: Vec<u64> = (1..=2 * area).map(|b| b + m * 1024).collect();
        // One event reaches only the other mirror, and what comes later reaches both.
        let mut log = Log::open(log.device().clone()).unwrap().log;
        log.device().stuck = areas.clone();
        log.append(&[event(1)]).unwrap();
        log.device().stuck.clear();
        (2..5).for_each(|n| _ = log.append(&[event(n)]).unwrap());
        for seed in 0..20 {
            for at in 0.. {
                // Opened while it can't be written, or the start would mend it.
                let mut disk = log.device().clone();
                (disk.rng, disk.stuck) = (Rng::new(seed * 100 + at), areas.clone());
                let mut log = Log::open(disk).unwrap().log;
                assert!(log.one_sided());
                log.device().stuck.clear();
                log.device().crash_in = Some(at);
                let done = loop {
                    match log.mend() {
                        // Also if it couldn't write any more.
                        Ok(true) => break !log.one_sided(),
                        Ok(false) => {}
                        Err(_) => break false,
                    }
                };
                let mut disk = log.into_device();
                disk.power_cycle();
                let is = Log::open(disk).map_err(|(e, _)| e).unwrap();
                assert!(is.events == (0..5).map(event).collect::<Vec<_>>(), "mirror {m}, seed {seed}, cut {at}");
                if done {
                    mended += 1;
                    break;
                }
                cuts += 1;
            }
        }
    }
    println!("{cuts} cuts, mended {mended} times");
    assert!(cuts >= 80 && mended == 40);
}

/// The start of a gap can also go wrong in one mirror, and leave what was there before.
#[test]
fn the_start_of_a_gap_is_the_same_in_both_mirrors() {
    let ring = blocks(BLOCKS).unwrap().start;
    let note = Note { kind: Kind::Events, first: 1, last: 5, from: 1, to: 5, chapter: None, ends: true, marks: [0; MARKS] };
    let mut rng = Rng::new(1);
    let large = Packed::of(&(0..4 * BLOCK - 1000).map(|_| rng.below(256) as u8).collect::<Vec<_>>());
    for m in 0..2 {
        let mut log = Log::format(SimDisk::new(BLOCKS, 1), 1, &[]).unwrap();
        let len = log.history_size(0);
        while log.put_history(0, note, &Packed::of(b"small")).unwrap().unwrap() % len != len - 2 {}
        assert_eq!(log.put_history(0, note, &Packed::of(b"secret")).unwrap(), Some(len - 1));
        log.drop_history(0, u64::MAX);
        log.commit_history().unwrap();
        while log.put_history(0, note, &Packed::of(b"small")).unwrap().unwrap() % len != len - 2 {}
        log.drop_history(0, u64::MAX);
        log.commit_history().unwrap();
        let gap = ring + len - 1 + m * BLOCKS / 2;
        log.device().broken = vec![gap];
        assert_eq!(log.put_history(0, note, &large).unwrap(), Some(2 * len));
        let all = |log: &mut Log<SimDisk>| {
            let (mut at, before) = (0, log.history().missed());
            while let Some(e) = log.clear_history_to(0, at).unwrap() {
                at = e.end();
            }
            log.history().missed() == before
        };
        assert!(log.history().missed() == 1 && !all(&mut log), "mirror {m}: nobody was told");
        log.device().broken.clear();
        assert!(log.device().holds("secret") && all(&mut log));
        let mut disk = log.into_device();
        disk.power_cycle();
        assert!(!disk.holds("secret"), "mirror {m}");
    }
}

fn cleared(log: &mut Log<SimDisk>, last: u64) {
    let mut wipe = Wipe::default();
    while !log.wipe_unused(&mut wipe).unwrap() {}
    assert!(!log.device().holds("secret"));
    let mut at = 0;
    while let Some(e) = log.history_from(0, at) {
        assert!(log.content(&e).is_some(), "{e:?}");
        at = e.end();
        assert!(e.pos <= last);
    }
    assert!(at > last);
}

/// Until it works, as a page does.
fn reopen(mut disk: SimDisk, new: bool) -> Sparse<SimDisk> {
    loop {
        match Sparse::open(disk, new) {
            Ok(d) => return d,
            Err((e, d)) => {
                assert_eq!(e, OpenError::Io);
                disk = d;
            }
        }
    }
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
        let mut inner = SimDisk::new(2 + 64 * 5 + 7, seed);
        inner.io_error_permille = rng.below(2) * 30;
        inner.read_error_permille = rng.below(2) * 100;
        let mut disk = reopen(inner, true);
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
                inner = match Sparse::open(inner, false) {
                    Ok(mut d) => {
                        let at = rng.below(blocks);
                        if d.write(at, &[99; BLOCK]).and_then(|()| d.flush()).is_ok() {
                            may[at as usize] = vec![99];
                        } else {
                            may[at as usize].push(99);
                        }
                        d.into_device()
                    }
                    Err((e, d)) => {
                        assert_eq!(e, OpenError::Io);
                        d
                    }
                };
            }
            inner.crash_in = None;
            inner.power_cycle();
            cuts += 1;
            if rng.below(4) == 0 {
                inner.rot(rng.below(2));
                if rng.below(2) == 0 {
                    let _ = inner.write(0, &[7; 2 * BLOCK]); // It lands also when it says that it failed.
                }
                rotten += 1;
            }
            disk = reopen(inner, false);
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
