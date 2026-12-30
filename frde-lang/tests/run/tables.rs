// A constant table is read where it is, but a copy of it that is changed or lent stays one of its own.
use std::hint::black_box as hide;
const SQUARES: [u32; 200] = { let mut a = [0; 200]; let mut i = 0; while i < 200 { a[i] = (i * i) as u32; i += 1; } a };
const PAIRS: [(u8, i64); 5] = [(1, -1), (2, i64::MAX), (3, 30), (4, 40), (5, i64::MIN)];
const NAMES: [&str; 4] = ["none", "one", "two", "many"];
#[inline(never)]
fn at(i: usize) -> u32 { SQUARES[i] }
#[inline(never)]
fn changed(i: usize, k: usize) -> u32 { let mut a = SQUARES; a[k] = 7; a[i] + SQUARES[i] }
#[inline(never)]
fn lent(i: usize) -> u32 { let mut a = SQUARES; twice(&mut a[i..]); a[i] + a[199] }
#[inline(never)]
fn twice(l: &mut [u32]) { l.iter_mut().for_each(|n| *n *= 2) }
#[inline(never)]
fn either(first: bool, i: usize) -> u32 { let a = if first { SQUARES } else { [3; 200] }; a[i] }
#[inline(never)]
fn again(n: usize) -> u32 { let mut sum = 0; for i in 0..n { let mut a = SQUARES; sum += a[i]; a[i + 1] = 1000; sum += a[i + 1]; } sum }
fn main() {
    println!("{} {} {}", at(hide(0)), at(hide(14)), at(hide(199)));
    println!("{} {}", changed(hide(5), hide(5)), changed(hide(6), hide(5)));
    println!("{} {} {}", lent(hide(3)), at(hide(3)), at(hide(199)));
    println!("{} {}", either(hide(true), hide(9)), either(hide(false), hide(9)));
    println!("{}", again(hide(20)));
    for i in 0..5 { let p = PAIRS[hide(i)]; print!("{p:?} {} ", PAIRS[hide(4 - i)].1); }
    println!("{}", (0..4).map(|i| NAMES[hide(i)]).collect::<Vec<_>>().join(" "));
    at(hide(200));
}
