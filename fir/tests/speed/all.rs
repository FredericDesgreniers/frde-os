// How fast compiled programs run. Each prints what it worked out and how long it took.
use std::{collections::{BTreeMap, HashMap}, hint::black_box, time::Instant};
fn time(name: &str, f: impl Fn() -> u64) {
    let mut best = u128::MAX;
    let mut r = 0;
    for _ in 0..5 { let t = Instant::now(); r = f(); best = best.min(t.elapsed().as_micros()); }
    println!("{name:10} {best:8} {r}");
}
fn fib(n: u32) -> u64 { if n < 2 { n as u64 } else { fib(n - 1) + fib(n - 2) } }
#[derive(Clone, Copy)]
struct Body { p: [f64; 3], v: [f64; 3], m: f64 }
fn nbody() -> u64 {
    let mut b = [
        Body { p: [0.0; 3], v: [0.0; 3], m: 39.47 }, Body { p: [4.84, -1.16, -0.10], v: [0.60, 2.81, -0.02], m: 0.037 }, Body { p: [8.34, 4.12, -0.4], v: [-1.01, 1.82, 0.008], m: 0.011 },
        Body { p: [12.89, -15.11, -0.22], v: [1.08, 0.86, -0.01], m: 0.0017 }, Body { p: [15.37, -25.9, 0.179], v: [0.979, 0.594, -0.034], m: 0.002 }];
    for _ in 0..200_000 {
        for i in 0..5 {
            for j in i + 1..5 {
                let mut d = [0.0; 3];
                for k in 0..3 { d[k] = b[i].p[k] - b[j].p[k]; }
                let q = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                let m = 0.001 / (q * q.sqrt());
                for k in 0..3 { let (mi, mj) = (b[i].m, b[j].m); b[i].v[k] -= d[k] * mj * m; b[j].v[k] += d[k] * mi * m; }
            }
        }
        for x in &mut b { for k in 0..3 { x.p[k] += 0.001 * x.v[k]; } }
    }
    b[0].p[0].to_bits()
}
fn sieve() -> u64 {
    let n = 4_000_000;
    let mut s = vec![true; n];
    let mut i = 2;
    while i * i < n { if s[i] { let mut j = i * i; while j < n { s[j] = false; j += i; } } i += 1; }
    s.iter().skip(2).filter(|x| **x).count() as u64
}
fn random(s: &mut u64) -> u64 { *s ^= *s << 13; *s ^= *s >> 7; *s ^= *s << 17; *s }
fn sorting() -> u64 {
    let mut s = 1; let mut v: Vec<u64> = (0..300_000).map(|_| random(&mut s)).collect();
    v.sort(); let mut w: Vec<(u32, u32)> = v.iter().map(|x| (*x as u32, 1)).collect(); w.sort_unstable_by_key(|x| x.0);
    v[1000] ^ w[1000].0 as u64
}
fn maps() -> u64 {
    let mut s = 1; let mut m = HashMap::new(); let mut t = 0;
    for _ in 0..200_000 { *m.entry(random(&mut s) % 50_000).or_insert(0u64) += 1; }
    for i in 0..100_000 { t += m.get(&i).copied().unwrap_or(0) * i; }
    t
}
fn trees() -> u64 {
    let mut s = 1; let mut m = BTreeMap::new(); let mut t = 0;
    for i in 0..100_000 { m.insert(random(&mut s) % 100_000, i); }
    for (k, v) in &m { t ^= k * v; }
    for i in 0..100_000 { if let Some(v) = m.get(&i) { t += v; } }
    for i in 0..50_000 { m.remove(&i); }
    t + m.len() as u64
}
fn text() -> u64 {
    let mut s = String::new();
    for i in 0..100_000 { s.push_str(&i.to_string()); s.push(if i % 7 == 0 { '\n' } else { ' ' }); }
    let words = s.lines().flat_map(|l| l.split(' ')).filter_map(|w| w.parse::<u64>().ok()).sum::<u64>();
    words + s.chars().filter(|c| c.is_ascii_digit()).count() as u64 + format!("{:?}", s.find("99999")).len() as u64
}
fn matrix() -> u64 {
    let n = 200; let a: Vec<Vec<f32>> = (0..n).map(|i| (0..n).map(|j| (i * j % 7) as f32).collect()).collect();
    let mut c = vec![vec![0f32; n]; n];
    for i in 0..n { for j in 0..n { let mut t = 0.0; for k in 0..n { t += a[i][k] * a[k][j]; } c[i][j] = t; } }
    c.iter().flatten().map(|x| *x as u64).sum()
}
fn hash() -> u64 {
    let d: Vec<u8> = (0..1_000_000u32).map(|i| (i * 7) as u8).collect();
    let mut h = 0xcbf29ce484222325u64; for b in &d { h = (h ^ *b as u64).wrapping_mul(0x100000001b3); }
    let mut a = [1u32, 2, 3, 4]; for c in d.chunks_exact(16) { for (x, w) in a.iter_mut().zip(c.chunks_exact(4)) { *x = x.wrapping_add(u32::from_le_bytes(w.try_into().unwrap())).rotate_left(7) ^ 0x9e3779b9; } }
    h ^ a[0] as u64 ^ a[3] as u64
}
fn blend() -> u64 {
    let mut p = vec![0xff203040u32; 1280 * 800]; 
    for y in 0..800usize { let row = &mut p[y * 1280..][..1280]; for (x, d) in row.iter_mut().enumerate() { let a = (x as u32 * 255 / 1280) as u32; let s = 0xffc08040u32;
        let mix = |sh: u32| { let (s, d) = (s >> sh & 255, *d >> sh & 255); (s * a + d * (255 - a) + 127) / 255 }; *d = 0xff000000 | mix(16) << 16 | mix(8) << 8 | mix(0); } }
    p.iter().fold(0u64, |a, b| a.wrapping_mul(31).wrapping_add(*b as u64))
}
trait Shape { fn area(&self) -> f64; }
struct Sq(f64); struct Ci(f64);
impl Shape for Sq { fn area(&self) -> f64 { self.0 * self.0 } }
impl Shape for Ci { fn area(&self) -> f64 { self.0 * 3.0 } }
fn virt() -> u64 { let v: Vec<Box<dyn Shape>> = (0..100_000).map(|i| if i % 3 == 0 { Box::new(Sq(i as f64)) as Box<dyn Shape> } else { Box::new(Ci(i as f64)) }).collect(); let mut t = 0.0; for _ in 0..10 { t += v.iter().map(|s| s.area()).sum::<f64>(); } t as u64 }
fn main() {
    time("fib", || fib(black_box(32))); time("nbody", nbody); time("sieve", sieve); time("sort", sorting); time("hashmap", maps); time("btree", trees);
    time("text", text); time("matrix", matrix); time("hash", hash); time("blend", blend); time("dyn", virt);
}
