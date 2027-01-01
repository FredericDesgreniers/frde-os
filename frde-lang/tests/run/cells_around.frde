//! A `Cell` put around what is already there, and one that nobody gave a name.
use std::cell::Cell;
#[derive(Debug, Clone, Copy, PartialEq)]
struct P { x: u32, y: u32 }
struct Holds { inside: String, other: u32 }
const NEW: Cell<u32> = Cell::new(3);
fn adds(c: &Cell<u32>, n: u32) -> u32 { c.set(c.get() + n); c.get() }
fn main() {
    let mut p = P { x: 1, y: 2 };
    let c = Cell::from_mut(&mut p);
    let d = c;
    c.set(P { x: 8, y: 9 });
    println!("{:?}", d.get());
    d.set(P { y: 7, ..c.get() });
    println!("{p:?}");
    let mut n = 5u32;
    println!("{} {}", adds(Cell::from_mut(&mut n), 2), adds(Cell::from_mut(&mut n), 2));
    println!("{n}");
    let mut all = [1u32, 2, 3];
    adds(Cell::from_mut(&mut all[1]), 10);
    Cell::from_mut(&mut all).update(|mut l| { l[0] = 5; l });
    println!("{all:?}");
    let mut h = Holds { inside: "in".to_string(), other: 1 };
    let i = Cell::from_mut(&mut h.inside);
    let was = i.take();
    i.set(format!("{was}side"));
    Cell::from_mut(&mut h.other).set(4);
    println!("{} {}", h.inside, h.other);
    let mut inner = Cell::new(1u32);
    let twice = Cell::from_mut(&mut inner);
    twice.set(Cell::new(6));
    println!("{}", inner.get());
    let mut maybe = Some(3u32);
    let m = Cell::from_mut(&mut maybe);
    println!("{:?} {:?}", m.replace(None), m.get());
    println!("{maybe:?}");
    unsafe { *inner.as_ptr() += 1; *(&inner as *const Cell<u32> as *mut u32) += 1; }
    println!("{}", inner.get());
    Cell::new(3).set(9);
    NEW.set(9);
    let c = Cell::new(P { x: 3, y: 4 });
    let q = c.get();
    c.set(P { x: 5, ..q });
    println!("{q:?} {:?}", c.get());
    let f = || Cell::new(P { x: 3, y: 4 }).get().y;
    println!("{} {}", NEW.get(), f());
}
