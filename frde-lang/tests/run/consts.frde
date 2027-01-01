// Numbers that have to be known early, and numbers in patterns that can't be.
const A: u8 = !0;
const B: u8 = !0 >> 4;
const C: usize = if A > 200 { 3 } else { 5 };
const D: i32 = (1i32 << 31) >> 30;
const E: u128 = u128::MAX;
const fn slow(n: u32) -> u32 { let mut i = 0; let mut s = 0; while i < n { i += 1; s += i; } s }
const F: u32 = slow(10);
const G: bool = !(A == 255);
struct S; impl S { const LOW: i64 = i64::MIN + 1; }
#[repr(u8)] #[derive(Clone, Copy)] enum X { P = !1 & 0xf, Q, R = B + 200 }
fn f(x: u8) -> u8 { match x { B => 1, A => 2, 0..=C2 => 3, _ => 4 } }
const C2: u8 = !0xf0 - 5;
fn g(x: u32) -> u32 { match x { 0 => 1, F => 2, 1..=9 => 3, _ => 4 } }
fn h(x: i64) -> u32 { match x { i64::MIN => 1, S::LOW => 2, i64::MAX => 3, -5..=5 => 4, _ => 5 } }
fn k(x: u128) -> u32 { match x { E => 1, 0 => 2, 170141183460469231731687303715884105728 => 3, 5..=9 => 4, _ => 5 } }
fn l(x: u128) -> u32 { match x { 0..=9 => 1, 10..=0xffff_ffff_ffff_ffff_ffff_ffff_ffff_fff0 => 2, _ => 3 } }
fn m(x: bool) -> u32 { match x { G => 1, true => 2, _ => 3 } }
fn main() {
    println!("{A} {B} {} {D} {F} {G}", [0u8; C].len());
    println!("{} {} {}", X::P as u8, X::Q as u8, X::R as u8);
    for x in [0, 5, 10, 11, 15, 16, 255] { print!("{} ", f(x)); }
    for x in [0, 1, 55, 9, 10] { print!("{} ", g(x)); }
    for x in [i64::MIN, i64::MIN + 1, i64::MIN + 2, i64::MAX, 0, 5, 6] { print!("{} ", h(x)); }
    for x in [0, 1, 7, u128::MAX, 1 << 127, (1 << 127) + 1] { print!("{} {} ", k(x), l(x)); }
    println!("{} {}", m(true), m(false));
}
