//# nll_branches
fn f<'a>(v: &'a mut Vec<i32>, b: bool) -> &'a mut i32 { if b { v.push(1); return &mut v[0]; } v.clear(); v.push(2); &mut v[0] }
fn main() { f(&mut vec![1], true); }
//# two_phase
fn main() { let mut v = vec![1]; v.push(v.len()); let n = v[0]; v[n] = 1; }
//# disjoint_fields
struct P { a: String, b: String }
fn main() { let mut p = P { a: String::new(), b: String::new() }; let a = &mut p.a; let b = &mut p.b; a.push('x'); b.push('y'); }
//# const_places
fn main() { let mut a = [1, 2, 3]; let x = &mut a[0]; *x = 1; a[1] = 2; }
//# list_walk
struct N { next: Option<Box<N>>, v: i32 }
fn last(mut n: &mut N) -> &mut i32 { while n.next.is_some() { n = n.next.as_mut().unwrap(); } &mut n.v }
fn main() { last(&mut N { next: None, v: 1 }); }
//# reborrow_shared
fn f<'a, 'b>(x: &'a &'b i32) -> &'b i32 { *x }
fn main() { f(&&1); }
//# const_promoted
fn f() -> &'static [i32] { &[1, 2] }
fn main() { f(); }
//# dangle_vec
fn main() { let v; let s = String::from("a"); v = vec![&s]; let _ = &v; }
//# closure_hr
fn call(f: impl Fn(&str) -> &str) -> usize { f(&String::from("ab")).len() }
fn main() { call(|s| &s[1..]); }
//# match_guard
fn main() { let mut o = Some(1); match o { Some(ref mut x) if *x > 0 => *x += 1, _ => o = None } println!("{o:?}"); }
//# implied
struct R<'a, 'b>(&'a &'b str);
fn f<'a, 'b>(r: R<'a, 'b>) -> &'a str { *r.0 }
fn main() { f(R(&"a")); }
//# swap
fn main() { let mut a = vec![1]; let mut b = vec![2]; std::mem::swap(&mut a, &mut b); let r = &mut a; r.push(1); b.push(r[0]); }
//# cond_move
fn main() { let s = String::new(); let r = &s; if r.is_empty() { drop(s); } }
//# assign_after
fn main() { let mut x = 1; let mut r = &x; println!("{r}"); let y = 2; r = &y; x = 3; println!("{r}{x}"); }
//# option_take
fn f(o: &mut Option<String>) -> Option<&mut String> { if let Some(s) = o { return Some(s) } None }
fn main() { f(&mut None); }
//# scope_threads
fn main() { let mut v = vec![1]; std::thread::scope(|s| { s.spawn(|| v.push(2)); }); println!("{}", v.len()); }
//# iter_mut_split
fn main() { let mut v = vec![1, 2]; let mut i = v.iter_mut(); let a = i.next().unwrap(); let b = i.next().unwrap(); std::mem::swap(a, b); println!("{v:?}"); }
//# generic_dyn_life
trait T { fn a(&self) {} }
fn f<'a, X: T + 'a>(x: X) -> Box<dyn T + 'a> { Box::new(x) }
struct X; impl T for X {}
fn main() { f(X).a(); }
//# guards
fn main() {
    let mut o = Some(String::from("a"));
    match o { Some(s) if s.len() > 3 => { drop(s); o = None } Some(mut s) if (|| s.len() == 1)() => { s.push('b'); o = Some(s); } _ => {} }
    match &mut o { Some(s) if s.is_empty() => s.push('c'), Some(s) if s.len() == 2 => s.push('d'), _ => {} }
    let (mut n, k) = (3, 4);
    match n { x if x > 3 => n = 1, mut x if x == k - 1 => { x += 1; n = x } _ => {} }
    println!("{o:?} {n}");
}
//# captures
fn main() {
    let mut x = 1; let r = &mut x;
    let mut f = || *r += 1; f(); f();
    let mut v = vec![1]; let mut g = move || { v.push(2); v.len() }; g();
    let s = String::from("a"); let h = move || s; println!("{}", h());
}
//# dangle_all
use std::{collections::*, rc::Rc, sync::Arc};
fn main() {
    let (a, b, c, d, e, f); let s = String::from("a");
    a = vec![Some(&s)]; b = Box::new(&s); c = Rc::new(&s); d = Arc::new(vec![&s]);
    e = { let mut m = HashMap::new(); m.insert(&s, &s); m };
    f = { let mut m = BTreeMap::new(); m.insert(&s, &s); m };
    let _ = (&a, &b, &c, &d, &e, &f);
}
//# dyn_marks
use std::any::Any;
fn send<T: Send>(_: &T) {}
fn main() {
    let b: Box<dyn Fn() -> i32 + Send + Sync> = Box::new(|| 1); send(&b);
    std::thread::spawn(move || b()).join().unwrap();
    let a: Box<dyn Any + Send> = Box::new(5); send(&a); let r: &dyn Any = &*a; println!("{:?} {:?}", r.downcast_ref::<i32>(), a.downcast_ref::<i32>());
}
//# unsafe_pointers
unsafe fn g(a: i32) -> i32 { a }
fn h(a: i32) -> i32 { a }
extern "C" fn c(a: i32) -> i32 { a }
fn main() { let p: unsafe fn(i32) -> i32 = g; let q: unsafe fn(i32) -> i32 = h; let r: extern "C" fn(i32) -> i32 = c; println!("{}", unsafe { p(1) + q(2) } + r(3)); }
//# numbers
fn main() { let a: i8 = -128; let b = -(5i32); let c = u64::MAX - 18446744073709551615; let d: u128 = 340282366920938463463374607431768211455; println!("{a}{b}{c}{d}{}", -a.wrapping_add(1) as i32); }
//# seen
mod m { pub(crate) fn a() {} pub mod n { pub(super) fn b() {} pub(in crate::m) fn c() {} pub struct S(pub(crate) i32); } pub fn d() { n::b(); n::c(); } }
fn main() { m::a(); m::d(); let m::n::S(x) = m::n::S(1); println!("{x}"); }
//# wheres
trait T { fn only(self) -> Self where Self: Sized; fn all(&self) -> i32; }
impl T for i32 { fn only(self) -> Self { self } fn all(&self) -> i32 { *self } }
struct S<X: ?Sized>(X);
fn f(x: &S<[i32]>, t: &dyn T) -> i32 { x.0.len() as i32 + t.all() }
fn main() { println!("{}", f(&S([1, 2]), &1.only())); }
//# impls
use std::fmt::{Debug, Display};
trait Shape { type Out: Debug; const N: usize; fn make<A: Display>(&self, a: A, b: impl Debug) -> Self::Out; }
struct Q<'a>(&'a str);
impl<'x> Shape for Q<'x> { type Out = (&'x str, String); const N: usize = 1; fn make<B: Display>(&self, b: B, c: impl Debug) -> (&'x str, String) { (self.0, format!("{b}{c:?}")) } }
impl<S: Shape + ?Sized> Shape for &S { type Out = S::Out; const N: usize = S::N; fn make<A: Display>(&self, a: A, b: impl Debug) -> S::Out { (**self).make(a, b) } }
fn main() { println!("{:?}", (&Q("a")).make(1, 2)); }
//# shared_unsized
use std::{rc::Rc, cell::RefCell, sync::{Arc, Mutex}, fmt::Display};
fn main() {
    let a: Rc<RefCell<dyn Display>> = Rc::new(RefCell::new(5)); let b: Arc<Mutex<[i32]>> = Arc::new(Mutex::new([1, 2]));
    b.lock().unwrap()[1] = 7; println!("{} {:?}", a.borrow(), &*b.lock().unwrap());
}
//# unsized_last
use std::{rc::Rc, cell::RefCell, fmt::Display};
struct W<T: ?Sized> { n: usize, t: T }
fn main() {
    let w: &W<dyn Display> = &W { n: 7, t: 5u8 }; println!("{} {}", w.n, &w.t);
    let w: &W<[u8]> = &W { n: 7, t: [5u8, 6] }; println!("{} {:?}", w.n, &w.t);
    let r: Rc<W<dyn Display>> = Rc::new(W { n: 7, t: 5u8 }); println!("{} {}", r.n, &r.t);
    let r: Box<RefCell<dyn Display>> = Box::new(RefCell::new(5)); println!("{}", r.borrow());
}
//# returned_closures
fn counts(v: &mut Vec<String>) -> impl FnMut(&String) -> usize + '_ { |w: &String| { v.push(w.clone()); v.len() } }
fn part() -> impl Fn(&String) -> &str { |w| &w[1..] }
struct D<'a>(&'a usize);
impl Drop for D<'_> { fn drop(&mut self) { println!("gone {}", self.0); } }
fn lent(v: &usize) -> D<'_> { D(v) }
fn more<'a>(v: &'a usize) -> impl Fn(usize) -> usize + 'a { move |w| w + *v }
fn pick<'a, T>(l: &'a [T]) -> &'a T { &l[0] }
fn say(s: &str) { println!("{s}") }
fn main() {
    let mut v = vec![];
    { let mut f = counts(&mut v); f(&"x".to_string()); println!("{}", f(&"y".to_string())); }
    println!("{v:?} {}", part()(&"abc".to_string()));
    lent(&vec![1, 2][0]);
    println!("{}", more(&vec![1][0])(1));
    say(pick(&["a", "b"]));
    let s: &str = pick(&["c"]);
    say(s);
}
//# right-promised
#![forbid(unsafe_code)]
thread_local! { static A: std::cell::Cell<u32> = const { std::cell::Cell::new(3) }; }
fn main() { A.with(|a| println!("{} {:?}", a.get(), vec![1, 2])); }
//# right-read_before_written
struct W { from: Vec<u32>, n: u32 }
impl W { fn both(&mut self, a: u32, b: u32) -> u32 { self.n += 1; a + b } }
fn go(f: &mut dyn FnMut(&mut u32)) { let mut x = 1; f(&mut x); println!("{x}"); }
fn main() {
    let map = std::collections::HashMap::from([(1u32, 5u32)]);
    go(&mut |v| *v = *map.get(v).unwrap_or(v));
    go(&mut |v| *v += *Some(&*v).unwrap());
    let mut x = W { from: vec![1, 2], n: 0 };
    let w = &mut x;
    for p in [0u32, 1].iter() { println!("{}", w.both(1, w.from[*p as usize])); }
    println!("{}", w.n);
}
//# right-static_inside
use std::sync::atomic::{AtomicBool, AtomicPtr};
struct Table<T: 'static>([AtomicPtr<T>; 4], Option<&'static T>);
impl<T> Table<T> { const fn new() -> Table<T> { Table([const { AtomicPtr::new(std::ptr::null_mut()) }; 4], None) } }
static T: Table<u32> = Table::new();
static A: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(true)];
fn main() { println!("{} {} {}", T.0.len(), T.1.is_some(), A.len()); }
//# right-lent_through
fn call<'e, F: for<'a> FnOnce(&'a &'e u8) -> &'a str>(f: F, x: &'e u8) { println!("{}", f(&x)); }
fn run<R>(f: impl FnOnce() -> R) -> R { f() }
fn main() {
    let (s, x) = (String::from("fine"), 1u8);
    let k: &str = &s;
    call(|_| k, &x);
    drop(s);
    let mut a = [1, 2];
    let o = &mut a;
    run(|| &mut *o)[0] = 5;
    run(move || &mut o[1..])[0] = 6;
    println!("{a:?}");
    let (mut n, v) = (0, vec![1, 2]);
    let r = std::thread::scope(|s| {
        let a = s.spawn(|| v.len());
        std::thread::Builder::new().spawn_scoped(s, || n += 1).unwrap();
        a.join().unwrap()
    });
    println!("{r} {n} {}", v.len());
    drop(v);
}
//# read_before_the_call
struct S { k: Vec<(u8, u32)>, e: Vec<u32> }
impl S {
    fn add(&mut self, a: u32) { self.e.push(a) }
    fn one(&mut self) { if let Some(k) = self.k.iter().find(|k| k.0 == 1) { self.add(k.1); } }
    fn two(&mut self) { if let Some(k) = self.k.first() { self.add(k.1); } }
    fn three(&mut self, p: u8) { if let Some(k) = self.k.iter().find(|k| k.0 == p) { let n = k.1; self.add(n); } }
    fn four(&mut self) { let k = &self.k[0]; self.add(k.1); }
}
fn main() { let mut s = S { k: vec![(1, 2)], e: vec![] }; s.one(); s.two(); s.three(1); s.four(); println!("{:?}", s.e) }
//# expression_in_a_macro_from_a_macro
macro_rules! a { ($e:expr, $t:ty) => { macro_rules! b { ($n:expr) => { $n * $e as $t } } } }
a!(1 + 2, u8);
fn main() { println!("{} {}", b!(2 + 2), b!(1)); }
//# type_as_text_in_a_macro_from_a_macro
macro_rules! a { ($t:ty) => { macro_rules! b { () => { stringify!($t x) } } } }
a!(Vec<u8>);
fn main() { println!("{}", b!()); }
