//! How the system holds up over years of use, in a few minutes:
//!   cargo run --release -p fos-sim --example scale [million events] [GB of disk]
use fos_harness::*;
use fos_log::{BlockDevice, IoError, BLOCK};
use fos_sim::Rng;
use std::{fs::File, os::unix::fs::{FileExt, MetadataExt}, time::{Duration, Instant}};

/// A sparse file. It's not flushed, since this measures our own work.
struct Sparse {
    file: File,
    blocks: u64,
    written: u64,
    reads: u64,
}
impl BlockDevice for Sparse {
    fn blocks(&self) -> u64 {
        self.blocks
    }
    fn read(&mut self, b: u64, buf: &mut [u8]) -> Result<(), IoError> {
        self.reads += 1;
        self.file.read_exact_at(buf, b * BLOCK as u64).map_err(|_| IoError)
    }
    fn write(&mut self, b: u64, buf: &[u8]) -> Result<(), IoError> {
        self.written += buf.len() as u64;
        self.file.write_all_at(buf, b * BLOCK as u64).map_err(|_| IoError)
    }
    fn flush(&mut self) -> Result<(), IoError> {
        Ok(())
    }
}

const SNAKE: &str = include_str!("snake.js");

fn timed<T>(f: impl FnOnce() -> T) -> (T, Duration) {
    let t = Instant::now();
    (f(), t.elapsed())
}

/// How long this thread has really run, since other programs may take the processor.
fn on_cpu() -> Option<Duration> {
    let stat = std::fs::read_to_string("/proc/thread-self/schedstat").ok()?;
    stat.split(' ').next()?.parse().ok().map(Duration::from_nanos)
}

#[derive(Default)]
struct Times(Vec<u32>);
impl Times {
    fn add(&mut self, d: Duration) {
        self.0.push(d.as_nanos().min(u32::MAX as u128) as u32);
    }
    fn show(&mut self, what: &str) {
        self.0.sort_unstable();
        let at = |p: f64| self.0[((self.0.len() - 1) as f64 * p) as usize] as f64 / 1e6;
        println!("  {what}: median {:.3} ms, 99.9% {:.3} ms, worst {:.2} ms", at(0.5), at(0.999), at(1.0));
    }
}

fn main() {
    let mut args = std::env::args().skip(1).map(|a| a.parse::<f64>().expect("a number"));
    let events = (args.next().unwrap_or(1.0) * 1e6) as u64;
    let gb = args.next().unwrap_or(4.0);
    let path = std::path::PathBuf::from(std::env::var("HOME").unwrap()).join(".cache/fos-scale.img");
    let file = File::options().read(true).write(true).create(true).truncate(true).open(&path).unwrap();
    std::fs::remove_file(&path).unwrap(); // It goes when we end.
    let blocks = (gb * (1u64 << 30) as f64) as u64 / BLOCK as u64;
    file.set_len(blocks * BLOCK as u64).unwrap();
    let size = file.try_clone().unwrap();
    let disk = Sparse { file, blocks, written: 0, reads: 0 };

    let mut now = 1_800_000_000_000;
    let disk = Runtime::format(disk, 1).ok().unwrap();
    let mut rt = Runtime::open(disk, now, fos_sim::EXTENSIONS).ok().unwrap().0;
    let mut rng = Rng::new(1);
    let user = |c, now, rt: &mut Runtime<Sparse>| match rt.submit(now, Actor::User, c).unwrap() {
        Outcome::Done(_) => {}
        Outcome::Rejected(why) => panic!("{why}"),
    };
    for i in 0..2000 {
        let content = format!("Note {i}\n{}", "Some words that someone wrote down. ".repeat(rng.below(60) as usize));
        user(Command::FileWrite { path: format!("notes/{i}.md"), content }, now, &mut rt);
    }
    user(Command::ViewSave { name: "Snake".into(), tree: None, code: Some(SNAKE.into()), file: None }, now, &mut rt);
    user(Command::ViewOpen { name: "Snake".into(), screen: None }, now, &mut rt);

    let (mut idle, mut commit) = (Times::default(), Times::default());
    let start = Instant::now();
    let mut said = 0;
    while rt.state().events < events {
        now += 30;
        if rng.below(60) == 0 {
            let key = rng.pick(&["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", " "]).to_string();
            let (_, d) = timed(|| user(Command::AppKey { name: "Snake".into(), key }, now, &mut rt));
            commit.add(d);
        }
        if rng.below(3000) == 0 {
            let path = format!("notes/{}.md", rng.below(2000));
            let old = rt.state().files[&path].content.to_string();
            let content = if old.len() > 3000 { "Short again".into() } else { old + "\nAnd one more line." };
            user(Command::FileWrite { path, content }, now, &mut rt);
        }
        let cpu = on_cpu();
        let (_, d) = timed(|| rt.pump(now).unwrap());
        idle.add(on_cpu().map(|c| c - cpu.unwrap()).map_or(d, |c| d.min(c)));
        let m = rt.state().events / 1_000_000;
        if m > said {
            said = m;
            println!("{m} million events after {:.0} s", start.elapsed().as_secs_f32());
        }
    }
    while !rt.tidy() {
        rt.pump(now).unwrap();
    }
    let took = start.elapsed();
    let n = rt.state().events;
    let used = rt.log().history().used().map(|b| b as f64 * BLOCK as f64 / 1e6);
    println!("{n} events in {:.1} s: {:.1} µs each. The clock moved {:.1} days", took.as_secs_f32(), took.as_secs_f64() * 1e6 / n as f64, (now - 1_800_000_000_000) as f64 / 864e5);
    println!("  history: {used:.1?} MB per copy, {:.1} bytes per event", used.iter().sum::<f64>() * 1e6 / n as f64);
    println!("  disk used: {:.0} MB, written: {:.0} MB", size.metadata().unwrap().blocks() as f64 * 512.0 / 1e6, rt.device().written as f64 / 1e6);
    idle.show("one turn of the loop");
    commit.show("a key press, saved");

    let state = serde_json::to_string(rt.state()).unwrap();
    let mut disk = rt.into_device();
    disk.reads = 0;
    let ((mut rt, report), d) = timed(|| Runtime::open(disk, now, fos_sim::EXTENSIONS).ok().unwrap());
    println!("  start: {:.0} ms, {} events replayed, {} reads", d.as_secs_f64() * 1e3, report.replayed, rt.device().reads);
    drop(state);

    let (oldest, d) = timed(|| rt.oldest());
    println!("  oldest moment: {oldest:?}, found in {:.1} ms", d.as_secs_f64() * 1e3);
    let first = oldest.unwrap().0;
    let (mut far, mut near) = (Times::default(), Times::default());
    for _ in 0..60 {
        let n = first + rng.below(n - first);
        far.add(timed(|| rt.past(Moment::Event(n)).unwrap()).1);
        near.add(timed(|| rt.past(Moment::Event(n + 1)).unwrap()).1);
    }
    far.show("any moment in the past");
    near.show("the moment next to it");
    for text in ["notes 77 md", "nothing like this"] {
        let (mut before, mut calls, mut found) = (None, Times::default(), 0);
        loop {
            let ((hits, more), d) = timed(|| rt.find(text, before, 20));
            calls.add(d);
            found += hits.len();
            before = more;
            if more.is_none() || calls.0.len() == 200 {
                break;
            }
        }
        calls.show(&format!("search for \"{text}\": {found} found in {} calls", calls.0.len()));
    }
    let then = When { event: Some(first + (n - first) / 2), ..Default::default() };
    let (_, d) = timed(|| user(Command::Rewind { point: then, file: None, view: None }, now, &mut rt));
    println!("  rewind everything by half: {:.0} ms", d.as_secs_f64() * 1e3);
}
