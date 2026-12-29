//! When what is only used within a macro goes away, and what a loop goes through.
use std::fmt::Write;
#[derive(Clone, Debug, PartialEq)]
struct L(u8);
impl Drop for L { fn drop(&mut self) { print!("{} ", self.0) } }
impl L { fn n(&self) -> u8 { self.0 } fn me(&self) -> &L { self } }
fn mix(a: &L, b: L, c: &L) -> L { L(100 + a.0 + b.0 + c.0) }
fn two<A, B>(_: A, _: B) { print!("two ") }
fn main() {
    two(format!("{}", L(1).n()), L(2)); println!("format");
    two(vec![L(1).n(), 5], L(2)); println!("vec");
    two(vec![L(1).n(); 2], L(2)); println!("vec of n");
    two(matches!(L(1), L(2)), L(2)); println!("matches");
    two(assert!(L(1).n() == 1), L(2)); println!("assert");
    two(assert_eq!(L(1).n(), 1, "{}", L(9).n()), L(2)); println!("assert_eq");
    two(assert_ne!(L(1), L(3)), L(2)); println!("assert_ne");
    two(debug_assert!(L(1).n() == 1), L(2)); println!("debug_assert");
    two(println!("{}", L(1).n()), L(2)); println!("println");
    let mut s = String::new();
    two(write!(s, "{}", L(1).n()), L(2)); println!("write");
    two(writeln!(s, "{}", L(1).n()).unwrap(), L(2)); println!("writeln {s}");
    two(dbg!(L(1)).n(), L(2)); println!("dbg");
    for i in 0..2 {
        { let l = &L(4); for x in [mix(&L(1), l.me().clone(), &l.me())] { print!("in "); } print!("after "); } println!("for {i}");
        { let l = L(4); for x in [mix(&L(1), L(2), &l)].iter() { print!("in "); } print!("after "); } println!("for iter {i}");
        { let l = L(4); for _ in 0..mix(&L(1), L(2), &l).n() / 100 { print!("in "); } print!("after "); } println!("for range {i}");
        { let l = &L(5); let k = &L(6); let m = L(7); print!("body "); } println!("vars {i}");
        { let l = &L(5); print!("body "); l.n(); } println!("var {i}");
    }
}
