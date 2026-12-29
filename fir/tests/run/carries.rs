// One more or less by what a comparison says, in every direction and size, and at the edges.
use std::hint::black_box;
macro_rules! all { ($t:ty, $s:ty) => {{
    let l: [$t; 6] = [0, 1, 2, <$t>::MAX, <$t>::MAX - 1, <$t>::MAX / 2];
    let mut h = 0u64;
    for &a in &black_box(l) { for &b in &black_box(l) { for &c in &black_box([0u64, 5, u64::MAX, 1 << 63, (1 << 63) - 1]) {
        let r = [c.wrapping_add((a < b) as u64), c.wrapping_add((a > b) as u64), c.wrapping_add((a <= b) as u64), c.wrapping_add((a >= b) as u64), c.wrapping_add((a == b) as u64), c.wrapping_add((a != b) as u64), c.wrapping_add((a == 0) as u64), c.wrapping_add((a != 0) as u64),
            c.wrapping_sub((a < b) as u64), c.wrapping_sub((a > b) as u64), c.wrapping_sub((a <= b) as u64), c.wrapping_sub((a >= b) as u64), c.wrapping_sub((a == 0) as u64), c.wrapping_sub((a != 0) as u64),
            ((a as $s) < (b as $s)) as u64 + 3, ((a < b) as u64).wrapping_add(c), ((a < 7) as u64).wrapping_add(c), ((a > 7) as u64).wrapping_add(c), ((7 < a) as u64).wrapping_add(c)];
        let d = c as u32;
        let q = [d.wrapping_add((a < b) as u32), d.wrapping_sub((a > b) as u32), d.wrapping_add((a >= b) as u32), d.wrapping_sub((a <= b) as u32)];
        for x in r { h = h.rotate_left(7).wrapping_mul(31) ^ x; }
        for x in q { h = h.rotate_left(7).wrapping_mul(31) ^ x as u64; }
        // The same question for more than one thing.
        let (x, y) = (if a < b { c } else { d as u64 }, if b > a { d as u64 } else { 9 });
        let z = x.wrapping_add((a < b) as u64).wrapping_add(if a >= b { y } else { 3 });
        let w = if a <= b { z } else { x ^ y };
        let v = if a == b { w } else { z.rotate_left(3) };
        h = h.rotate_left(7).wrapping_mul(31) ^ v ^ w ^ z ^ y;
    } } }
    println!("{} {h:x}", stringify!($t));
}} }
fn count(l: &[u32], n: u32) -> (usize, usize, u32) {
    let (mut a, mut b, mut c) = (0, 0, 100);
    for x in l { a += (*x < n) as usize; b += (*x == 0) as usize; c -= (*x > n) as u32; }
    (a, b, c)
}
/// What doesn't fit is still seen.
fn full(a: u8, b: u8, n: u32) -> u32 { n + (a < b) as u32 }
fn empty(a: u8, b: u8, n: u32) -> u32 { n - (a < b) as u32 }
fn full_signed(a: u8, b: u8, n: i32) -> i32 { n + (a > b) as i32 }
fn main() {
    all!(u8, i8); all!(u16, i16); all!(u32, i32); all!(u64, i64); all!(usize, isize);
    println!("{:?}", count(&black_box([0, 1, 5, 0, 7, u32::MAX, 5]), black_box(5)));
    println!("{} {}", full(black_box(1), black_box(1), u32::MAX), full(black_box(1), 2, u32::MAX - 1));
    println!("{} {}", empty(black_box(1), black_box(1), 0), empty(black_box(1), 2, 1));
    println!("{}", full_signed(black_box(3), black_box(2), i32::MAX - 1));
    println!("{}", full(black_box(1), black_box(2), black_box(u32::MAX)));
}
