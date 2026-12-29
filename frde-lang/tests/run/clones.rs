// What is cloned field by field, in one go, or by its own rules, and that all of it goes once.
use std::{cell::Cell, rc::Rc, collections::BTreeMap};
#[derive(Clone, Debug, PartialEq)]
enum V { No, Yes(bool), Num(f64), Text(Rc<str>), Pair(u32, String), Named(&'static str), Many(Vec<V>), Small { a: u8, b: Option<char> }, Plain(P) }
#[derive(Clone, Debug, PartialEq, Default)]
struct P { a: u32, b: [u8; 3], c: Option<u64>, d: (i8, bool) }
/// Its own `clone` does more.
#[derive(Debug)]
struct Odd(u32);
thread_local!(static N: Cell<u32> = const { Cell::new(0) });
impl Clone for Odd { fn clone(&self) -> Odd { N.set(N.get() + 1); Odd(self.0 + 1) } }
#[derive(Clone, Debug)]
struct Has { o: Odd, p: P }
#[derive(Clone, Debug)]
enum Or<T> { A(T), B(T, u8), C }
/// It's the same bytes, but it matters how many there are.
#[derive(Clone)]
struct Gone(u32);
impl Drop for Gone { fn drop(&mut self) { N.set(N.get() + 100 + self.0) } }
#[derive(Clone)]
struct Holds { g: Gone, n: u64 }
fn main() {
    let r: Rc<str> = Rc::from("shared");
    let all = vec![V::No, V::Yes(true), V::Num(1.5), V::Text(r.clone()), V::Pair(7, "seven".into()), V::Named("x"), V::Many(vec![V::Num(2.0), V::Text(r.clone())]), V::Small { a: 3, b: Some('ß') }, V::Plain(P { a: 1, b: [1, 2, 3], c: Some(9), d: (-1, true) })];
    println!("{}", Rc::strong_count(&r));
    let two = all.clone();
    println!("{} {}", Rc::strong_count(&r), two == all);
    println!("{two:?}");
    drop(all);
    println!("{}", Rc::strong_count(&r));
    let pairs: Vec<(V, V)> = two.iter().cloned().zip(two.iter().rev().cloned()).collect();
    let more = pairs.clone();
    println!("{} {}", Rc::strong_count(&r), more == pairs);
    drop((pairs, more, two));
    println!("{}", Rc::strong_count(&r));
    let h = vec![Has { o: Odd(1), p: P::default() }; 3];
    println!("{h:?} {}", N.get());
    let o = [Or::A(Odd(5)), Or::B(Odd(6), 2), Or::C];
    println!("{:?} {}", o.clone(), N.get());
    println!("{:?}", [Or::A(1u8), Or::B(2, 3), Or::C].clone());
    N.set(0);
    { let g = vec![Gone(1); 4]; let mut k = g.clone(); k.extend_from_slice(&g[1..]); println!("{} {}", k.len(), N.get()); }
    println!("{}", N.get());
    { let g = vec![Holds { g: Gone(2), n: 5 }; 2]; let k = g.to_vec(); println!("{} {}", k[1].n, k[1].g.0); }
    println!("{}", N.get());
    let ps = vec![P { a: 9, ..P::default() }; 1000];
    println!("{} {:?}", ps.clone().iter().map(|p| p.a).sum::<u32>(), ps[999]);
    let m: BTreeMap<u32, P> = (0..200).map(|i| (i, P { a: i, ..Default::default() })).collect();
    println!("{}", m.clone().values().map(|p| p.a).sum::<u32>());
    let mut signed = BTreeMap::new();
    for i in -300i32..300 { signed.insert(i * 7919 % 601, i); }
    for i in (-300i32..300).step_by(3) { signed.remove(&i); }
    println!("{:?} {:?} {:?} {}", signed.first_key_value(), signed.last_key_value(), signed.range(-5..5).collect::<Vec<_>>(), signed.len());
    let b: BTreeMap<i8, u8> = (-128i8..=127).rev().map(|i| (i, i as u8)).collect();
    println!("{:?} {:?} {}", b.get(&-128), b.get(&127), b.keys().zip(-128i8..=127).all(|(a, b)| *a == b));
    let mut b2 = b.clone(); let tail = b2.split_off(&0); println!("{:?} {:?} {}", b2.last_key_value(), tail.first_key_value(), tail.get(&5).is_some());
    let mut c = b.clone(); c.retain(|k, _| k % 5 == 0); println!("{} {:?} {:?}", c.len(), c.get(&-125), c.get(&-124));
}
