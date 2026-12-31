// What is made anew from its own parts sees all of them as they were before.
use std::cell::Cell;

#[derive(Clone, Copy)]
struct Pair { a: u32, b: u32 }
#[derive(Clone, Copy)]
struct Three { a: f64, b: f64, c: f64 }
struct Node { n: u32, next: Option<Box<Node>> }

fn fib(n: u32) -> u32 {
    let mut s = (0u32, 1u32);
    for _ in 0..n { s = (s.1, s.0 + s.1); }
    s.0
}
fn gcd(a: u32, b: u32) -> u32 {
    let mut p = Pair { a, b };
    while p.b != 0 { p = Pair { a: p.b, b: p.a % p.b }; }
    p.a
}
fn root(x: f64) -> f64 {
    let mut s = (x, 0.0);
    while s.0 != s.1 { s = ((s.0 + x / s.0) / 2.0, s.0); }
    s.0
}
fn turned(n: u32) -> f64 {
    let mut v = Three { a: 1.0, b: 2.0, c: 3.0 };
    for _ in 0..n { v = Three { a: v.b * 2.0, b: v.c - v.a, c: v.a }; }
    v.a * 100.0 + v.b * 10.0 + v.c
}
fn written_backwards(n: u32) -> u32 {
    let mut p = Pair { a: 1, b: 2 };
    for _ in 0..n { p = Pair { b: p.a, a: p.b }; }
    p.a * 10 + p.b
}
fn places(n: u32) -> u32 {
    let (x, y) = (3, 4);
    let mut s = (&x, &y);
    for _ in 0..n { s = (s.1, s.0); }
    *s.0 * 10 + *s.1
}
fn through_a_closure(n: u32) -> u32 {
    let mut s = (1u32, 2u32);
    for i in 0..n {
        let sum = |k: u32| (s.0 * 3 + s.1 * k) % 1000;
        s = (sum(i), sum(i + 1));
    }
    s.0 * 1000 + s.1
}
fn through_a_reference(n: u32) -> u32 {
    let mut s = (1u32, 2u32);
    for _ in 0..n {
        let (a, b) = (&s.0, &s.1);
        s = (*b, (*a + *b) % 1000);
    }
    s.0 * 1000 + s.1
}
fn of_a_text(s: &str) -> u32 {
    let mut left = (s, 0u32);
    while !left.0.is_empty() { left = (&left.0[1..], left.1 * 10 + left.0.len() as u32); }
    left.1
}
fn along(first: &Node) -> u32 {
    let mut at = (first, 0);
    while let Some(next) = &at.0.next { at = (next, at.1 * 10 + at.0.n); }
    at.1 * 10 + at.0.n
}
fn bump(c: &Cell<u32>, n: u32) -> u32 {
    for i in 0..n { c.set(c.get() * 3 + i); }
    if c.get() > 100000 { println!("much"); }
    c.get()
}
fn with_a_cell(n: u32) -> u32 {
    let c = Cell::new(n);
    let mut s = (1u32, 7u32);
    for _ in 0..3 { s = (s.1, s.0 + bump(&c, 1)); }
    s.0 + s.1 * 7 + c.get()
}
fn main() {
    println!("{} {}", fib(10), fib(30));
    println!("{} {}", gcd(48, 18), gcd(1071, 462));
    println!("{}", root(2.0));
    println!("{} {}", turned(1), turned(5));
    println!("{} {}", written_backwards(1), written_backwards(2));
    println!("{} {}", places(1), places(2));
    println!("{} {}", through_a_closure(1), through_a_closure(7));
    println!("{}", through_a_reference(9));
    println!("{}", of_a_text("abcd"));
    println!("{}", along(&Node { n: 1, next: Some(Box::new(Node { n: 2, next: Some(Box::new(Node { n: 3, next: None })) })) }));
    println!("{}", with_a_cell(6));
}
