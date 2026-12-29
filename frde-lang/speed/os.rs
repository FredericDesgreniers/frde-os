//! How fast the system's own code is: whole simulated machines, the screen, JSON, the log and the app language.
//! `os.sh` builds it with both compilers.
use fos_harness::{Actor, Command, Live, Runtime, State};
use fos_log::Log;
use fos_shell::{Shell, Status};
use fos_sim::{disk::SimDisk, model, world::World, Rng};
use fos_ui::{layout, Canvas, Fonts, Node, Rect, Theme};
use std::{collections::BTreeMap, time::Instant};

fn time<T>(name: &str, mut before: impl FnMut() -> T, mut f: impl FnMut(T) -> u64) {
    let only: Vec<String> = std::env::args().skip(1).collect();
    if !only.is_empty() && !only.iter().any(|o| name.contains(o.as_str())) { return }
    let mut best = u128::MAX;
    let mut r = 0;
    // One by itself is there to be looked at, so it goes on for a while.
    let (start, mut n) = (Instant::now(), 0);
    while if only.is_empty() { n < 7 } else { n < 40 || start.elapsed().as_secs() < 3 } { n += 1; let x = before(); let t = Instant::now(); r = f(x); best = best.min(t.elapsed().as_nanos()); }
    println!("{name:12} {:9} {r}", best / 1000);
    if !only.is_empty() { eprintln!("rounds {n}"); }
}
fn sum(px: &[u32]) -> u64 { px.iter().fold(0u64, |a, p| a.rotate_left(5) ^ *p as u64) }
struct Files;
impl fos_app::Host for Files {
    fn now(&self) -> u64 { 1_798_365_600_000 }
    fn read(&self, _: &str) -> Option<String> { None }
    fn spent(&self, _: u64) {}
    fn files(&self) -> Vec<String> { vec![] }
}
fn main() {
    const W: i32 = 1280;
    const H: i32 = 800;
    const STATUS: Status = Status { durable: true, saying: None, asks: false };
    for (name, seed) in [("life a", 3), ("life b", 1_000_004), ("life c", 2_000_007)] {
        time(name, || World::new(seed), |mut w| { w.run(300); w.stats.turns as u64 });
    }
    let disk = Runtime::format(SimDisk::new(1024, 1), 1).unwrap();
    let mut rt = Runtime::open(disk, 1000, fos_sim::EXTENSIONS).ok().unwrap().0;
    for n in 0..6 {
        let content = format!("# A title {n}\n\nSome **bold** text with a [link](https://a.b) and `code`.\n\n- one\n- two\n").repeat(30);
        let _ = rt.submit(1000, Actor::User, Command::FileWrite { path: format!("notes/{n}.md"), content });
    }
    let mut px = vec![0u32; (W * H) as usize];
    let mut fonts = Fonts::new();
    time("screen", || Shell::new(rt.state()), |mut s| {
        for n in 0..4 { s.draw(rt.state(), 1000 + n * 60_000, STATUS, &mut Canvas::new(&mut px, W, H, W as usize), &mut fonts); s.forget(); }
        sum(&px)
    });
    time("letters", || (), |_| { let mut f = Fonts::new(); while f.warm(1) {} f.width(fos_ui::Style { font: fos_ui::Font::Regular, size: 15, even: false }, "How are you?") as u64 });
    let state = State::default();
    let nodes: Vec<Node> = (0..1500).filter_map(|n| fos_json::from_value::<Node>(model::tree(&mut Rng::new(n), 0)).ok()).filter(|n| n.validate(&mut |_| Ok(())).is_ok()).collect();
    let area = Rect::new(0, 0, 900, 700);
    time("layout", || (), |_| nodes.iter().map(|n| layout(n, area.w, &mut fonts, &Theme::DARK, &Live(&state, 0), &BTreeMap::new(), None).ops.len() as u64).sum());
    let scenes: Vec<_> = nodes.iter().take(300).map(|n| layout(n, area.w, &mut fonts, &Theme::DARK, &Live(&state, 0), &BTreeMap::new(), None)).collect();
    time("drawing", || (), |_| { let mut c = Canvas::new(&mut px, W, H, W as usize); scenes.iter().for_each(|s| s.draw(&mut c, &mut fonts, area, 0)); sum(&px) });
    let text = fos_json::to_string(&fos_json::Value::Array((0..3000).map(|n| model::tree(&mut Rng::new(n), 0)).collect()));
    time("read JSON", || (), |_| match fos_json::from_str::<fos_json::Value>(&text).unwrap() { fos_json::Value::Array(a) => a.len() as u64, _ => 0 });
    let value: fos_json::Value = fos_json::from_str(&text).unwrap();
    time("write JSON", || (), |_| fos_json::to_string(&value).len() as u64);
    let events: Vec<String> = (0..300).map(|n| format!("{{\"n\":{n},\"text\":\"{}\"}}", "some words ".repeat(n % 90))).collect();
    let fill = || { let mut l = Log::format(SimDisk::new(4096, 1), 1, b"start").unwrap(); for e in events.chunks(3) { l.append(e).unwrap(); } l };
    time("append", || (), |_| fill().next_seq());
    time("open a log", || fill().into_device(), |d| Log::open(d).ok().unwrap().log.next_seq());
    let bytes: Vec<u8> = (0..8_000_000u32).map(|n| (n * 7 >> 3) as u8).collect();
    time("checksum", || (), |_| fos_log::crc32c(0, &bytes) as u64);
    let code = "const all = []; for (let i = 0; i < 4000; i++) { const o = {id: i, name: 'n' + i % 50, tags: [i % 3, i % 7]}; all.push(o) }
        const by = {}; for (const o of all) { by[o.name] = (by[o.name] || 0) + o.tags[0] * 2 + o.id % 5 }
        const top = Object.keys(by).map(k => ({k, v: by[k]})).filter(x => x.v > 3).sort((a, b) => b.v - a.v).slice(0, 10);
        function fib(n) { return n < 2 ? n : fib(n - 1) + fib(n - 2) } let s = ''; for (const t of top) s += `${t.k}: ${t.v}, `; print(s, fib(18))";
    time("an app", || (), |_| { let r = fos_app::script(code, &Files); assert!(r.error.is_none(), "{:?}", r.error); fos_json::to_string(&r.commands).len() as u64 });
}
