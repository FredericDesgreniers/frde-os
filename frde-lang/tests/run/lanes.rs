// Loops that are done four times at once say the same as one that isn't: from every start, for every length, and
// also if what is written is a little before or after what is read.
use std::hint::black_box as hide;

fn numbers(n: usize, seed: u32) -> Vec<u32> {
    (0..n as u32).map(|i| (i ^ seed).wrapping_mul(0x9e37_79b9).rotate_left(i % 32)).collect()
}
#[inline(always)]
fn mix(under: u32, over: u32, a: u32) -> u32 {
    let part = |under: u32, over: u32| (under << 8).wrapping_add(over.wrapping_sub(under).wrapping_mul(a)) >> 8;
    (part(under & 0xff00ff, over & 0xff00ff) & 0xff00ff) | part(under >> 8 & 0xff, over >> 8 & 0xff) << 8
}
// The same, but where nobody can see what goes in, so that it's done one by one.
#[inline(never)]
fn alone(f: impl Fn(u32, u32) -> u32, a: u32, b: u32) -> u32 { f(hide(a), hide(b)) }

#[inline(never)]
fn onto(to: &mut [u32], from: &[u32], a: u32) { to.iter_mut().zip(from).for_each(|(p, q)| *p = mix(*p, *q, a)); }
#[inline(never)]
fn all(to: &mut [u32], c: u32, a: u32) { to.iter_mut().for_each(|p| *p = mix(*p, c, a)); }
#[inline(never)]
fn every(to: &mut [u32], from: &[u32]) {
    for (p, q) in to.iter_mut().zip(from) {
        let (x, y) = (*p, *q);
        *p = (x.wrapping_add(y) ^ x.wrapping_mul(y)).wrapping_sub(x & !y | y << 3) ^ (y >> 7) ^ ((x as i32) >> 5) as u32;
    }
}
#[inline(never)]
fn numbered(to: &mut [u32], a: &[u32], b: &[u32]) {
    for i in 0..to.len() { to[i] = a[i].wrapping_sub(b[i]); }
}
#[inline(never)]
fn pushed(from: &[u32], c: u32) -> Vec<u32> {
    let mut out = Vec::new();
    out.extend(from.iter().zip(&from[from.len() / 2..]).map(|(a, b)| a.wrapping_mul(c) ^ b));
    for a in from { out.push(a ^ c); }
    out
}
// More numbers than there are registers for, also around it.
#[inline(never)]
fn many(to: &mut [u32], k: &[u32; 20], f: f64, g: f64) -> f64 {
    let [a, b, c, d, e, h, i, j, l, m, n, o, p, q, r, s, t, u, v, w] = *k;
    let (x, y) = (f * g, f - g);
    for z in to.iter_mut() {
        let one = (*z ^ a).wrapping_mul(b).wrapping_add(c) ^ d;
        let two = (*z ^ e).wrapping_mul(h).wrapping_add(i) ^ j;
        let three = (one ^ l).wrapping_mul(m).wrapping_add(n) ^ o;
        let four = (two ^ p).wrapping_mul(q).wrapping_add(r) ^ s;
        *z = (three ^ t).wrapping_mul(u).wrapping_add(four ^ v) ^ w ^ one ^ two;
    }
    x + y * f + g
}
// Behind each other in one list: what was written is read again later.
#[inline(never)]
fn within(list: &mut [u32], by: usize, forth: bool, n: usize) {
    assert!(list.len() >= n + by);
    let p = list.as_mut_ptr();
    let (to, from) = if forth { (by, 0) } else { (0, by) };
    for i in 0..n { unsafe { *p.add(to + i) = (*p.add(from + i)).wrapping_mul(5).wrapping_add(1); } }
}
// One that is read each time, which may be one of those that are written.
#[inline(never)]
fn shaded(list: &mut [u32], at: usize, n: usize) {
    assert!(at < list.len() && n <= list.len());
    let p = list.as_mut_ptr();
    for i in 0..n { unsafe { *p.add(i) = (*p.add(i)).wrapping_add(*p.add(at)); } }
}
#[inline(never)]
fn stops(to: &mut [u32], from: &[u32], n: usize) { for i in 0..n { to[i] = from[i] ^ 1; } }

fn main() {
    let mut sum = 0u64;
    let mut add = |l: &[u32]| l.iter().for_each(|n| sum = sum.rotate_left(5) ^ *n as u64);
    for n in 0..40 {
        for skip in 0..5 {
            let (first, from) = (numbers(n + 8, 1), numbers(n + 8, 77));
            let (from, second) = (&from[skip..][..n], numbers(n + 3, 5));
            let mut to = first.clone();
            onto(&mut to[skip / 2..][..n], from, 77);
            all(&mut to[1..n + 1], 0x123456, 200);
            every(&mut to[..n], from);
            let mut want = first.clone();
            for i in 0..n { want[skip / 2 + i] = alone(|a, b| mix(a, b, 77), want[skip / 2 + i], from[i]); }
            for i in 1..n + 1 { want[i] = alone(|a, _| mix(a, 0x123456, 200), want[i], 0); }
            for i in 0..n { want[i] = alone(|x, y| (x.wrapping_add(y) ^ x.wrapping_mul(y)).wrapping_sub(x & !y | y << 3) ^ (y >> 7) ^ ((x as i32) >> 5) as u32, want[i], from[i]); }
            assert_eq!(to, want, "{n} from {skip}");
            add(&to);
            numbered(&mut to[..n], from, &second);
            (0..n).for_each(|i| assert_eq!(to[i], alone(|a, b| a.wrapping_sub(b), from[i], second[i])));
            let out = pushed(from, 9);
            assert_eq!(out.len(), n - n / 2 + n);
            for (i, x) in out.iter().enumerate() {
                let k = n - n / 2;
                assert_eq!(*x, if i < k { alone(|a, b| a.wrapping_mul(9) ^ b, from[i], from[n / 2 + i]) } else { alone(|a, _| a ^ 9, from[i - k], 0) });
            }
            add(&out);
        }
        let k: [u32; 20] = numbers(20, 3).try_into().unwrap();
        let (mut some, one) = (numbers(n, 9), numbers(n, 9));
        let f = many(&mut some, &k, 1.5, 0.25);
        assert_eq!(f, 0.375 + 1.25 * 1.5 + 0.25);
        for i in 0..n {
            let mut a = [hide(one[i])];
            many(&mut a, &k, 1.0, 1.0);
            assert_eq!(some[i], a[0]);
        }
        for by in 0..9 {
            for forth in [false, true] {
                let mut list = numbers(n + 9, 4);
                let mut want = list.clone();
                within(&mut list, by, forth, n);
                for i in 0..n {
                    let (to, from) = if forth { (by + i, i) } else { (i, by + i) };
                    want[to] = alone(|a, _| a.wrapping_mul(5).wrapping_add(1), want[from], 0);
                }
                assert_eq!(list, want, "{n} by {by} {forth}");
                add(&list);
            }
            let mut list = numbers(n + 9, 6);
            let mut want = list.clone();
            shaded(&mut list, n + 8 - by * 2.min(n / 4), n);
            let at = n + 8 - by * 2.min(n / 4);
            for i in 0..n { want[i] = alone(|a, b| a.wrapping_add(b), want[i], want[at]); }
            assert_eq!(list, want);
        }
    }
    println!("{sum:x}");
    // One of them doesn't exist.
    stops(&mut vec![0; 21], &numbers(30, 8), hide(25));
}
