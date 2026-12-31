//! What was read before a call that changes it, and constants that are asked for something. For JavaScript, where both are made shorter.
use std::cell::Cell;
struct Account { money: u32, taken: Vec<u32>, last: (u32, u32) }
impl Account {
    fn take(&mut self, n: u32) -> u32 {
        for _ in 0..n { self.money -= 1; }
        self.taken.push(n);
        self.last = (n, self.last.0);
        self.money
    }
}
fn next(v: &mut Vec<u32>) -> u32 { for i in 0..3 { v.push(i * 2); } if v.len() > 90 { println!("many"); } v[v.len() - 1] + v.len() as u32 }
fn bump(c: &Cell<u32>) -> u32 { for i in 0..3 { c.set(c.get() + i); } if c.get() > 90 { println!("much"); } c.get() }
const LINES: u32 = 40;
const PER_PAGE: u32 = 50;
fn pages(all: u32) -> u32 { all / PER_PAGE + 1 }
fn rows() -> u32 { if LINES < PER_PAGE { if pages(LINES) == 1 { 0 } else { 5 } } else { pages(LINES) } }
fn wraps() -> u32 { if 3u32 < 5 { match 8i64.wrapping_sub(2) { 7 => 1, 6 => 2, _ => 0 } } else { 9 } }
struct Num;
impl Num { fn as_i64(n: u32) -> u32 { if n > 90 { println!("large"); } n + 1 } }
fn main() {
    let mut a = Account { money: 200, taken: vec![], last: (0, 0) };
    for n in [30, 20] {
        let before = a.money;
        let sum = a.take(n) + before;
        let (many, last) = (a.taken.len(), a.last);
        println!("{sum} {:?}", (a.take(1), many, last));
    }
    let mut v = vec![9];
    let n = v.len();
    println!("{:?}", (next(&mut v), n));
    let n = v.len();
    println!("{:?} {}", [next(&mut v) as usize, n, v.len()], next(&mut v) > 3 && n < 5);
    let c = Cell::new(2);
    let was = c.get();
    println!("{} {}", bump(&c) > 3 && was < 5, c.get());
    let was = c.get();
    println!("{}", if bump(&c) > 3 { was } else { 0 });
    println!("{} {}", rows(), wraps());
    println!("{:?} {} {}", vec![-1i8 as u128], -1i64 as u128 / 2, (-1i32 as u128) > 5);
    println!("[0 + {}] as_i64(1) at({}) ? 1 : 2) === 2 \" \\ {{}} </script>", c.get(), Num::as_i64(1));
}
