//# asks stops `pick` needs `i < 3`
fn pick(a: [u8; 3], i: usize) -> u8 requires i < 3 { a[i] }
fn main() { println!("{}", pick([1, 2, 3], std::hint::black_box(3))); }
//# pointer stops `pick` needs `i < 3`
fn pick(a: [u8; 3], i: usize) -> u8 requires i < 3 { a[i] }
fn main() { let f: fn([u8; 3], usize) -> u8 = pick; println!("{}", std::hint::black_box(f)([1, 2, 3], 3)); }
//# promise stops `up` promised `r > x`
fn up(x: u8) -> u8 ensures |r| r > x { x.wrapping_add(1) }
fn main() { println!("{}", up(std::hint::black_box(255))); }
//# before stops `add` promised `*x == old(*x) + 1`
fn add(x: &mut u8, n: u8) ensures *x == old(*x) + 1 { *x += n; }
fn main() { let mut x = 1; add(&mut x, 1); add(&mut x, std::hint::black_box(2)); }
//# loop stops this loop needs `n < 5`
fn main() { let mut n = 0; while n < std::hint::black_box(9) invariant n < 5 { n += 1; } }
//# loop_for stops this loop needs `n < 5`
fn main() { let mut n = 0; for i in 0..std::hint::black_box(9) invariant n < 5 { n += i; } }
//# early stops `f` promised `r != 3`
fn f(x: u8) -> u8 ensures |r| r != 3 { if x == 3 { return x } 0 }
fn main() { f(std::hint::black_box(3)); }
//# question stops `f` promised `r.is_some()`
fn f(x: Option<u8>) -> Option<u8> ensures |r| r.is_some() { let y = x?; Some(y + 1) }
fn main() { f(std::hint::black_box(None)); }

//# counts stops 6
// A condition that changes something each time can't be relied on.
use std::cell::Cell;
fn next(c: &Cell<u32>) -> u32 { c.set(c.get() + 1); c.get() }
fn f(c: &Cell<u32>) requires next(c) == 1 { if next(c) != 99 { panic!("{}", c.get() + 4); } }
fn main() { let c = Cell::new(0); f(&c); }
//# counts_after stops just one
use std::cell::Cell;
fn next(c: &Cell<u32>) -> u32 { c.set(c.get() + 1); c.get() }
fn f(c: &Cell<u32>) ensures next(c) == 1 {}
fn main() { let c = Cell::new(0); f(&c); if c.get() == 1 { panic!("just one") } else { panic!("saw {}", c.get()) } }
//# old_counts stops it is 2
use std::cell::Cell;
fn next(c: &Cell<u32>) -> u32 { c.set(c.get() + 1); c.get() }
fn f(c: &Cell<u32>) -> u32 ensures |r| r == old(next(c)) { c.get() }
fn main() { let c = Cell::new(0); let r = f(&c); if r == 1 { println!("one") } else { panic!("it is {r}") } }
//# atomic stops just one
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
fn f(c: &AtomicU32) requires c.fetch_add(1, Relaxed) == 0 { if c.load(Relaxed) == 1 { panic!("just one") } }
fn main() { f(&AtomicU32::new(0)); }
//# long stops not in order
// What takes a while to look at is looked at once more by nobody.
fn sorted(a: &[u8]) -> bool { let mut i = 1; while i < a.len() { if a[i - 1] > a[i] { return false } i += 1; } true }
fn f(a: &[u8]) requires sorted(a) { println!("{}", a.len()) }
fn main() { f(&[1, 2, 3]); let a = std::hint::black_box([3, 2]); if !sorted(&a) { panic!("not in order") } f(&a); }

//# proof_add refused `add` has to be proven
prove fn add(a: u32, b: u32) -> u32 { a + b }
fn main() {}
//# proof_index refused `get` has to be proven
prove fn get(a: &[u8], i: usize) -> u8 requires i <= a.len() { a[i] }
fn main() {}
//# proof_promise refused `f` has to be proven
prove fn f(x: i32) -> i32 ensures |r| r > 0 { if x > 0 { x } else { 0 } }
fn main() {}
//# proof_calls refused `f` has to be proven
fn g(x: u8) -> u8 { x + 1 }
prove fn f(x: u8) -> u8 { std::hint::black_box(0); g(x) }
fn main() {}
//# proof_asks refused `f` has to be proven
fn g(x: u8) -> u8 requires x < 9 { x + 1 }
prove fn f(x: u8) -> u8 requires x < 10 { g(x) }
fn main() {}
//# proof_loop refused `f` has to be proven
prove fn f(a: &[u8]) -> u8 { let mut n = 0; for x in a { n += *x; } n }
fn main() {}
//# proof_invariant refused `f` has to be proven
prove fn f(k: usize) -> usize { let mut n = 0; while n < k invariant n < 100 { n += 1; } n }
fn main() {}
//# proof_divide refused `f` has to be proven
prove fn f(a: i32, b: i32) -> i32 requires b != 0 { a / b }
fn main() {}
//# proof_unwrap refused `f` has to be proven
prove fn f(a: Option<u8>) -> u8 { a.unwrap() }
fn main() {}
//# proof_pointer refused `f` has to be proven
prove fn f(g: fn(u8) -> u8) -> u8 { g(1) }
fn main() {}
//# proof_dyn refused `f` has to be proven
prove fn f(g: &dyn Fn(u8) -> u8) -> u8 { g(1) }
fn main() {}
//# proof_impl refused `twice` has to be proven
prove fn twice(by: impl Fn(u32) -> u32) -> u32 { by(by(u32::MAX - 1)) }
fn main() { twice(|x| x + 1); }
//# proof_itself refused `f` has to be proven
prove fn f(n: u64) -> u64 requires n <= 20 { if n == 0 { 1 } else { n * f(n - 1) } }
fn main() {}
//# proof_impure refused `f` has to be proven
use std::cell::Cell;
fn next(c: &Cell<u32>) -> u32 { c.set(c.get() + 1); c.get() }
prove fn f(c: &Cell<u32>) requires next(c) == 1 { if c.get() != 1 { panic!() } }
fn main() {}
//# proof_trailing refused `f` has to be proven
prove fn f(x: &mut u32) ensures *x > old(*x) { *x = x.wrapping_add(1); }
fn main() {}

//# old_moves refused
fn f(s: String) -> usize ensures |r| r == s.len() { s.len() }
fn main() {}
//# old_big refused
fn f(s: &mut String) ensures *s == old(*s) {}
fn main() {}
//# not_a_truth refused
fn f(s: u8) requires s {}
fn main() {}
//# in_trait refused
trait T { fn f(&self) requires true; }
fn main() {}
//# foreign refused
extern "C" fn f(x: u8) requires x > 1 {}
fn main() {}
//# hides refused
fn f((a, b): (u8, u8)) requires a > 1 {}
fn main() {}
