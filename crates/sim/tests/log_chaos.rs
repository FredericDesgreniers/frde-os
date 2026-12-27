//! The log against a hostile disk: crash at every operation, bit rot, I/O errors.
use fos_log::*;
use fos_sim::{disk::SimDisk, Rng};

const BLOCKS: u64 = 64; // 16-block areas, so compaction happens constantly

/// Reference state: the full list of events. The snapshot is that list.
fn encode(events: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![];
    for e in events {
        out.extend((e.len() as u32).to_le_bytes());
        out.extend(e);
    }
    out
}
fn decode(mut b: &[u8]) -> Vec<Vec<u8>> {
    let mut out = vec![];
    while !b.is_empty() {
        let n = u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
        out.push(b[4..4 + n].to_vec());
        b = &b[4 + n..];
    }
    out
}

struct Run {
    disk: SimDisk,
    acked: Vec<Vec<u8>>,
    /// The batch being written when power failed, if any.
    in_flight: Vec<Vec<u8>>,
    formatted: bool,
}

fn random_event(rng: &mut Rng) -> Vec<u8> {
    let len = if rng.below(8) == 0 { rng.below(5000) } else { rng.below(60) };
    (0..len).map(|_| rng.next() as u8).collect()
}

/// Run a workload until it finishes or the disk fails.
fn workload(disk: SimDisk, seed: u64, steps: u64) -> Run {
    let mut rng = Rng::new(seed);
    let mut acked: Vec<Vec<u8>> = vec![];
    let mut log = match Log::format(disk.clone(), seed | 1, &[]) {
        Ok(l) => l,
        Err(_) => {
            // `format` consumes the device; replay the same operations to get it back.
            let mut d = disk;
            let _ = Log::format(&mut Borrowed(&mut d), seed | 1, &[]);
            return Run { disk: d, acked, in_flight: vec![], formatted: false };
        }
    };
    for _ in 0..steps {
        let batch: Vec<_> = (0..1 + rng.below(3)).map(|_| random_event(&mut rng)).collect();
        let mut r = log.append(&batch);
        if r == Err(AppendError::Full) {
            // Keep the reference state small enough to fit in one area.
            if encode(&acked).len() > 20_000 {
                break;
            }
            r = log.compact(&encode(&acked)).and_then(|_| log.append(&batch));
        }
        match r {
            Ok(_) => acked.extend(batch),
            Err(_) => return Run { disk: log.into_device(), acked, in_flight: batch, formatted: true },
        }
    }
    Run { disk: log.into_device(), acked, in_flight: vec![], formatted: true }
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

fn crash_at_every_op(seeds: std::ops::Range<u64>) {
    let mut crashes = 0;
    for seed in seeds {
        let total = workload(SimDisk::new(BLOCKS, seed), seed, 40).disk.ops;
        for at in 0..total {
            let mut disk = SimDisk::new(BLOCKS, seed ^ (at << 20));
            disk.crash_in = Some(at);
            let mut run = workload(disk, seed, 40);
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
            match Log::open(run.disk.clone()) {
                Ok(mut o) => {
                    let got = recovered(&o);
                    check(&got, &run, &what);
                    // It must still be usable, and what it recovered must be stable.
                    if o.log.append(&[b"after"]) == Err(AppendError::Full) {
                        o.log.compact(&encode(&got)).unwrap();
                        o.log.append(&[b"after"]).unwrap();
                    }
                    let again = recovered(&Log::open(o.log.into_device()).unwrap());
                    assert!(again[..got.len()] == got[..] && again.last().unwrap() == b"after", "{what}: unstable");
                }
                Err((OpenError::Blank, _)) if !run.formatted => {}
                // A garbage sector can land on the header of a device being formatted.
                Err((OpenError::Foreign, _)) if !run.formatted => {}
                Err((e, _)) => panic!("{what}: {e:?}"),
            }
            crashes += 1;
        }
    }
    assert!(crashes > 500);
}
#[test] fn crash_at_every_op_a() { crash_at_every_op(0..30) }
#[test] fn crash_at_every_op_b() { crash_at_every_op(30..60) }
#[test] fn crash_at_every_op_c() { crash_at_every_op(60..90) }
#[test] fn crash_at_every_op_d() { crash_at_every_op(90..120) }

#[test]
fn single_mirror_rot_is_always_repaired() {
    for seed in 0..300 {
        let mut run = workload(SimDisk::new(BLOCKS, seed), seed, 25);
        let mut rng = Rng::new(seed ^ 0xabc);
        let mirror = rng.below(2) * (BLOCKS / 2);
        for b in 0..BLOCKS / 2 {
            if rng.below(3) == 0 {
                run.disk.rot(mirror + b);
            }
        }
        let o = Log::open(run.disk.clone()).unwrap_or_else(|e| panic!("seed {seed}: {:?}", e.0));
        check(&recovered(&o), &run, "rot");
        let o = Log::open(o.log.into_device()).unwrap();
        assert_eq!(o.report.repaired, 0, "repairs should have stuck");
    }
}

/// Damage both copies of one block. The log may refuse to open, or open with
/// everything intact. The only undetectable loss is the very last batch, which
/// looks exactly like a torn write.
#[test]
fn double_rot_is_never_silent() {
    let (mut refused, mut intact, mut tail) = (0, 0, 0);
    for seed in 0..600 {
        let mut run = workload(SimDisk::new(BLOCKS, seed), seed, 25);
        let mut rng = Rng::new(seed ^ 0xdef);
        let (block, byte) = (rng.below(BLOCKS / 2), rng.below(200) as usize);
        run.disk.rot_at(block, byte);
        run.disk.rot_at(block + BLOCKS / 2, byte);
        match Log::open(run.disk.clone()) {
            Err(_) => refused += 1,
            Ok(o) => {
                let got = recovered(&o);
                assert!(run.acked.starts_with(&got), "seed {seed}: invented data");
                let lost = run.acked.len() - got.len();
                assert!(lost <= 3, "seed {seed}: silently lost {lost} events");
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
            Ok(o) => check(&recovered(&o), &run, &format!("seed {seed}")),
            Err((OpenError::Blank | OpenError::Foreign, _)) if !run.formatted => {}
            Err((e, _)) => panic!("seed {seed}: {e:?}"),
        }
    }
}

/// Arbitrary bytes on disk must never panic or hang recovery.
#[test]
fn fuzz_open_garbage() {
    for seed in 0..2000u64 {
        let mut run = workload(SimDisk::new(BLOCKS, seed), seed, 6);
        for _ in 0..1 + run.disk.rng.below(40) {
            let b = run.disk.rng.below(BLOCKS);
            run.disk.rot(b);
        }
        let _ = Log::open(run.disk);
    }
}

#[test]
fn refuses_someone_elses_disk() {
    let mut d = SimDisk::new(BLOCKS, 1);
    d.write(0, &[7u8; BLOCK]).unwrap();
    assert_eq!(Log::open(d).unwrap_err().0, OpenError::Foreign);
    assert_eq!(Log::open(SimDisk::new(BLOCKS, 1)).unwrap_err().0, OpenError::Blank);
}
