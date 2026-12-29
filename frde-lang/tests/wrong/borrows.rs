//# return_local
fn f() -> &'static String { let s = String::new(); &s }
//# return_local2
fn f<'a>(x: &'a str) -> &'a str { let s = String::from(x); &s }
//# use_after_scope
fn main() { let r; { let x = 5; r = &x; } println!("{r}"); }
//# push_while_iterating
fn main() { let mut v = vec![1, 2]; for x in &v { if *x == 1 { v.push(3); } } }
//# push_while_first
fn main() { let mut v = vec![1, 2]; let f = &v[0]; v.push(3); println!("{f}"); }
//# two_mut
fn main() { let mut x = 1; let a = &mut x; let b = &mut x; *a += 1; *b += 1; }
//# read_while_mut
fn main() { let mut x = 1; let a = &mut x; println!("{x}"); *a += 1; }
//# assign_while_borrowed
fn main() { let mut x = 1; let a = &x; x = 2; println!("{a}"); }
//# move_while_borrowed
fn main() { let s = String::new(); let a = &s; drop(s); println!("{a}"); }
//# swap_lives
fn f<'a, 'b>(x: &'a str, y: &'b str) -> &'a str { let _ = x; y }
//# store_short
fn f<'a, 'b>(v: &mut Vec<&'a str>, y: &'b str) { v.push(y) }
//# store_local
fn f(v: &mut Vec<&str>) { let s = String::new(); v.push(&s); }
//# elided_params
fn f(v: &mut Vec<&str>, y: &str) { v.push(y) }
//# struct_holds
struct S<'a> { r: &'a str }
fn f() -> S<'static> { let s = String::new(); S { r: &s } }
//# method_result
struct S { v: Vec<i32> }
impl S { fn first(&self) -> &i32 { &self.v[0] } fn add(&mut self) { self.v.push(1) } }
fn main() { let mut s = S { v: vec![1] }; let a = s.first(); s.add(); println!("{a}"); }
//# method_mut_result
struct S { v: Vec<i32> }
impl S { fn first(&mut self) -> &mut i32 { &mut self.v[0] } }
fn main() { let mut s = S { v: vec![1] }; let a = s.first(); let b = s.first(); *a = 1; *b = 2; }
//# closure_captures_local
fn f() -> Box<dyn Fn() -> i32> { let x = 1; Box::new(|| x) }
//# closure_captures_param
fn f<'a>(x: &'a i32) -> Box<dyn Fn() -> i32> { Box::new(move || *x) }
//# closure_impl
fn f(x: &i32) -> impl Fn() -> i32 + 'static { move || *x }
//# closure_mut_conflict
fn main() { let mut x = 1; let mut f = || x += 1; println!("{x}"); f(); }
//# closure_escapes_arg
fn main() { let mut keep: Vec<&String> = vec![]; let mut f = |s: &String| keep.push(s); f(&String::new()); println!("{}", keep.len()); }
//# closure_returns_captured
fn call(mut f: impl FnMut() -> &'static mut i32) { let a = f(); let b = f(); *a = 1; *b = 2; }
fn main() { let mut x = 1; call(|| &mut x); }
//# closure_returns_own
fn two<'a, F: FnMut() -> &'a mut i32>(mut f: F) { let a = f(); let b = f(); *a = 1; *b = 2; }
fn main() { let mut x = 1; two(move || &mut x); }
//# thread_borrow
fn main() { let x = 1; std::thread::spawn(|| println!("{x}")).join().unwrap(); }
//# thread_param
fn f(s: &str) { std::thread::spawn(move || println!("{s}")).join().unwrap(); }
//# static_store
use std::sync::Mutex;
static S: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
fn f(s: &str) { S.lock().unwrap().push(s) }
//# trait_static_impl
trait T { fn get(&self) -> &'static str; }
impl T for &'static str { fn get(&self) -> &'static str { self } }
fn g<X: T>(x: X) -> &'static str { x.get() }
fn f(s: &str) -> &'static str { g(s) }
//# trait_same_impl
trait Same { type Out; fn out(self) -> Self::Out; }
impl<'a> Same for (&'a str, &'a str) { type Out = &'a str; fn out(self) -> &'a str { self.0 } }
fn f<'x, 'y>(a: &'x str, b: &'y str) -> &'y str { (a, b).out() }
//# assoc_flow
fn f<'a>(v: &Vec<String>) -> &'a String { v.iter().next().unwrap() }
//# iter_flow
fn main() { let r: Vec<&String>; { let v = vec![String::new()]; r = v.iter().collect(); } println!("{}", r.len()); }
//# map_flow
fn main() { let r: Vec<&str>; { let v = vec![String::new()]; r = v.iter().map(|s| s.as_str()).collect(); } println!("{}", r.len()); }
//# option_flow
fn main() { let r: Option<&String>; { let v = Some(String::new()); r = v.as_ref(); } println!("{}", r.is_some()); }
//# generic_id
fn id<T>(t: T) -> T { t }
fn main() { let r; { let v = String::new(); r = id(&v); } println!("{r}"); }
//# fn_pointer
fn pick<'a>(a: &'a String) -> &'a String { a }
fn main() { let f: fn(&String) -> &String = pick; let r; { let v = String::new(); r = f(&v); } println!("{r}"); }
//# fn_pointer_static
fn takes(_: &'static str) {}
fn main() { let f = takes; let s = String::new(); f(&s); }
//# fn_pointer_static2
fn takes(_: &'static str) {}
fn main() { let f: fn(&'static str) = takes; let s = String::new(); f(&s); }
//# fn_pointer_any
fn takes(_: &'static str) {}
fn main() { let f: fn(&str) = takes; f(&String::new()); }
//# fn_bound_any
fn takes(_: &'static str) {}
fn call(f: impl Fn(&str)) { f(&String::new()) }
fn main() { call(takes); }
//# fn_bound_return
fn call<R>(f: impl Fn(&String) -> R) -> R { let s = String::new(); f(&s) }
fn main() { println!("{}", call(|s| s)); }
//# dyn_fn_return
fn main() { let f: &dyn Fn(&String) -> &String = &|s| s; let r; { let v = String::new(); r = f(&v); } println!("{r}"); }
//# mut_invariant
fn f<'a>(v: &mut &'a str, s: &'a str) { *v = s }
fn main() { let mut r: &str = "a"; { let s = String::new(); f(&mut r, &s); } println!("{r}"); }
//# mut_invariant2
fn f<'a, 'b>(v: &'b mut &'a str) -> &'b mut &'static str { v }
//# cell_invariant
use std::cell::Cell;
fn f<'a>(c: &Cell<&'a str>, s: &'a str) { c.set(s) }
fn main() { let c = Cell::new("a"); { let s = String::new(); f(&c, &s); } println!("{}", c.get()); }
//# cell_invariant2
use std::cell::Cell;
fn f<'a, 'b>(c: &'b Cell<&'static str>) -> &'b Cell<&'a str> { c }
//# struct_invariant
struct M<'a> { r: &'a mut Vec<&'a str> }
fn f<'a>(m: M<'a>, s: &str) { m.r.push(s) }
//# refcell
use std::cell::RefCell;
fn main() { let c = RefCell::new(vec!["a"]); { let s = String::new(); c.borrow_mut().push(&s); } println!("{}", c.borrow().len()); }
//# loop_mut
fn main() { let mut x = 1; let mut v = vec![]; for _ in 0..2 { v.push(&mut x); } println!("{}", v.len()); }
//# loop_carried
fn main() { let mut s = String::from("a"); let mut r = &s; for _ in 0..2 { s.push('b'); println!("{r}"); r = &s; } println!("{r}"); }
//# match_borrow
fn main() { let mut o = Some(1); match &o { Some(x) => { o = None; println!("{x}"); } None => {} } }
//# match_ref_mut
fn main() { let mut o = Some(String::new()); if let Some(ref mut x) = o { drop(o); x.push('a'); } }
//# field_whole
struct P { a: String, b: String }
fn main() { let mut p = P { a: String::new(), b: String::new() }; let a = &mut p.a; let q = &p; a.push('x'); println!("{}", q.b); }
//# drop_uses
struct D<'a>(&'a str);
impl<'a> Drop for D<'a> { fn drop(&mut self) { println!("{}", self.0) } }
fn main() { let d; let s = String::from("a"); d = D(&s); let _ = &d; }
//# drop_order_box
struct D<'a>(&'a str);
impl<'a> Drop for D<'a> { fn drop(&mut self) { println!("{}", self.0) } }
fn main() { let d: Vec<D>; let s = String::from("a"); d = vec![D(&s)]; let _ = &d; }
//# guard_temp
use std::sync::Mutex;
fn id<T>(t: &T) -> &T { t }
fn main() { let m = Mutex::new(vec![1]); let r = id(&m.lock().unwrap()[0]); println!("{r}"); }
//# guard_used
use std::sync::Mutex;
fn main() { let r; { let m = Mutex::new(vec![1]); let g = m.lock().unwrap(); r = &g[0]; } println!("{r}"); }
//# temp_dropped
fn main() { let s: &str = String::from("a").as_str(); println!("{s}"); }
//# slice_mut_twice
fn main() { let mut a = [1, 2, 3]; let i = 0; let x = &mut a[i]; let y = &mut a[1]; *x = 1; *y = 2; }
//# slice_split
fn main() { let mut v = vec![1, 2]; let (a, b) = v.split_at_mut(1); v[0] = 3; a[0] = 1; b[0] = 2; }
//# reborrow_long
fn f<'a, 'b>(x: &'a mut &'b mut i32) -> &'b mut i32 { &mut **x }
//# reborrow_use
fn main() { let mut x = 1; let a = &mut x; let b = &mut *a; *a = 2; *b = 3; }
//# reborrow_shared_mut
fn f<'a, 'b>(x: &'a &'b mut i32) -> &'b i32 { &***&x }
//# question
fn f<'a>(m: &'a mut Vec<i32>) -> Option<&'a i32> { let a = m.first()?; m.push(1); Some(a) }
//# self_ref
struct S<'a> { s: String, r: Option<&'a str> }
fn main() { let mut s = S { s: String::new(), r: None }; s.r = Some(&s.s); let t = s; println!("{:?}", t.r); }
//# box_dyn
trait T { fn a(&self) {} }
struct X<'a>(&'a i32);
impl T for X<'_> {}
fn f() -> Box<dyn T> { let x = 1; Box::new(X(&x)) }
//# box_dyn2
trait T { fn a(&self) {} }
struct X<'a>(&'a i32);
impl T for X<'_> {}
fn f(x: &i32) -> Box<dyn T> { Box::new(X(x)) }
//# generic_dyn
trait T { fn a(&self) {} }
fn f<X: T>(x: X) -> Box<dyn T> { Box::new(x) }
//# generic_static
fn need<X: 'static>(_: X) {}
fn f<X>(x: X) { need(x) }
//# generic_ref
struct R<'a, X: 'a>(&'a X);
fn f<'a, X>(x: &'a X) -> R<'static, X> { R(x) }
//# impl_method_short
trait T { fn f<'a>(&self, a: &'a str, b: &str) -> &'a str; }
struct X;
impl T for X { fn f<'a>(&self, a: &'a str, b: &'a str) -> &'a str { let _ = a; b } }
//# impl_method_more
trait T { fn f(&self, a: &str); }
struct X;
impl T for X { fn f(&self, a: &'static str) { let _ = a; } }
//# impl_method_ret
trait T { fn f<'a>(&'a self, a: &str) -> &'a str; }
struct X;
impl T for X { fn f<'a>(&self, a: &'a str) -> &'a str { a } }
//# peekable
fn main() { let mut it = vec![1, 2].into_iter().peekable(); let p = it.peek(); it.next(); println!("{p:?}"); }
//# entry
use std::collections::HashMap;
fn main() { let mut m: HashMap<i32, i32> = HashMap::new(); let a = m.entry(1).or_insert(1); m.clear(); *a = 2; }
//# drain
fn main() { let mut v = vec![1]; let d = v.drain(..); v.push(2); drop(d); }
//# string_slice
fn main() { let mut s = String::from("ab"); let w = s.split('a').next().unwrap(); s.clear(); println!("{w}"); }
//# cow
use std::borrow::Cow;
fn f() -> Cow<'static, str> { let s = String::new(); Cow::Borrowed(&s) }
//# two_phase_bad
fn main() { let mut v = vec![vec![1]]; let a = &v; v.push(a[0].clone()); println!("{}", a.len()); }
//# two_phase_arg
fn main() { let mut v: Vec<i32> = vec![1]; v.extend_from_slice(&v); }
//# hrtb_env
fn f<'a, F: Fn(&'a str)>(f: F) { let s = String::new(); f(&s) }
//# extended_not
fn g<'a>(x: &'a String) -> &'a String { x }
fn main() { let r = g(&String::new()); println!("{r}"); }
//# rc_borrow
use std::rc::Rc;
fn main() { let r: &i32; { let a = Rc::new(1); r = &a; } println!("{r}"); }
//# assoc_type
trait Get { type V; fn get(self) -> Self::V; }
impl<'a> Get for &'a String { type V = &'a str; fn get(self) -> &'a str { self } }
fn g<T: Get>(t: T) -> T::V { t.get() }
fn main() { let r; { let s = String::new(); r = g(&s); } println!("{r}"); }
//# impl_trait_result
fn words(s: &str) -> impl Iterator<Item = &str> + '_ { s.split(' ') }
fn main() { let w; { let s = String::new(); w = words(&s); } println!("{}", w.count()); }
//# index_moves
fn main() { let v = vec![String::new()]; let r = &v; let w = v; println!("{}{}", r.len(), w.len()); }
//# scoped_escape
fn main() { let mut out: Vec<&i32> = vec![]; (0..2).for_each(|i| out.push(&i)); println!("{}", out.len()); }
//# mutate_through_shared
fn main() { let mut a = [1, 2]; let r = &a; let m = &mut a; m[0] = r[1]; }
//# replace_borrowed_field
struct S { a: Option<String> }
fn main() { let mut s = S { a: Some(String::new()) }; let r = s.a.as_ref().unwrap(); s.a = None; println!("{r}"); }
//# while_let
fn main() { let mut v = vec![1]; while let Some(x) = v.last() { v.pop(); println!("{x}"); } }
//# return_and_use
fn f<'a>(v: &'a mut Vec<i32>, b: bool) -> &'a mut i32 { let r = &mut v[0]; if b { v.push(1); } r }
//# mut_arg_then_read
fn main() { let mut x = 1; let mut v = vec![]; v.push(&mut x); println!("{x}"); println!("{}", v.len()); }
//# mut_arg_then_write
fn main() { let mut x = 1; let mut v = vec![]; v.push(&mut x); x = 2; println!("{}", v.len()); }
//# array_loop
fn main() { let mut b = [0u8; 4]; let mut all: Vec<&mut [u8]> = vec![]; loop { all.push(&mut b[..]); if all.len() > 2 { break } } }
//# impl_bound_more
trait T { fn f<X>(x: X); }
struct S; impl T for S { fn f<X: 'static>(x: X) { drop(x) } }
//# assoc_bound
trait T { type A: 'static; }
struct S<'a>(&'a str); impl<'a> T for S<'a> { type A = &'a str; }
//# impl_super_static
trait T: 'static {}
struct S<'a>(&'a str); impl<'a> T for S<'a> {}
//# closure_result_too_long
fn a() -> impl Fn(&String) -> &'static str { |w| w.as_str() }
//# closure_keeps_what_it_is_given
fn a<'a>(v: &'a mut Vec<&'a String>) -> impl FnMut(&String) + 'a { |w| v.push(w) }
//# any_lifetime_that_can_exist
static S: &u8 = &1;
fn call<'e, F: for<'a> FnOnce(&'a &'e u8) -> &'a str>(f: F, _: &'e u8) -> &'static str { f(&S) }
fn main() { let r; { let s = String::from("gone"); let x = 1u8; let k: &str = &s; r = call(|_| k, &x); } println!("{r}"); }
//# any_lifetime_given_too
fn call<'e, F: for<'a> FnOnce(&'a &'e u8, &'e str) -> &'a str>(f: F, t: &'e str) -> &'static str { static S: &u8 = &1; f(&S, t) }
fn main() { let r; { let s = String::from("gone"); r = call(|_, t| t, &s); } println!("{r}"); }
//# any_lifetime_behind_dyn
fn call<'e>(f: &dyn for<'a> Fn(&'a &'e u8, &'e str) -> &'a str, t: &'e str) -> &'static str { static S: &u8 = &1; f(&S, t) }
fn main() { let r; { let s = String::from("gone"); r = call(&|_, t| t, &s); } println!("{r}"); }
//# types_that_can_not_exist
static S: &u8 = &1;
fn get<'a, 'e>(_: &'a &'e u8, t: &'e str) -> &'a str { t }
fn long<'e>(t: &'e str) -> &'static str { get(&S, t) }
fn main() { let r; { let s = String::from("gone"); r = long(&s); } println!("{r}"); }
//# closure_gives_what_it_holds
fn run<R>(f: impl FnOnce() -> R) -> R { f() }
fn main() { let v = vec![1u32]; let r = run(move || &v[..]); println!("{r:?}"); }
//# closure_keeps_what_it_holds
fn run(f: impl FnOnce()) { f() }
fn main() { let mut out: Vec<&u32> = vec![]; { let v = 5u32; let o = &mut out; run(move || o.push(&v)); } println!("{out:?}"); }
//# thread_of_what_is_made_inside
fn main() { std::thread::scope(|s| { let v = vec![1u32, 2]; s.spawn(|| { println!("{}", v.len()); }); }); }
//# thread_with_a_stack_of_what_is_made_inside
fn main() { std::thread::scope(|s| { let v = vec![1u32, 2]; std::thread::Builder::new().spawn_scoped(s, || { println!("{}", v.len()); }).unwrap(); }); }
//# thread_keeps_what_it_holds
fn main() { let mut out: Vec<&u32> = vec![]; std::thread::scope(|s| { let v = 5u32; let o = &mut out; s.spawn(move || o.push(&v)); }); println!("{out:?}"); }
