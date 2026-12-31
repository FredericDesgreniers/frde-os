//# adt_bound_ret
struct B<'a,'b: 'a>(&'a str, Option<&'b str>);
fn f<'a,'b>(x: &'b str) -> (&'a str, Option<B<'a,'b>>) { (x, None) }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = f(&s).0; } println!("{r}"); }
//# any_keep
fn call<'e, F: for<'a> FnOnce(&'a &'e u8)>(f: F, x: &'e u8) { let y = x; f(&y) }
fn main() { let mut o: Vec<&&u8> = vec![]; let x = 1; call(|a| o.push(a), &x); println!("{o:?}"); }
//# any_keep_field
fn call<'e, F: for<'a> FnMut(&'a &'e u8)>(mut f: F, x: &'e u8) { let y = x; f(&y) }
fn main() { let mut o: Option<&&u8> = None; let x = 1; call(|a| { o = Some(a); }, &x); println!("{o:?}"); }
//# any_two
fn call<'e,'g, F: for<'a> FnOnce(&'a &'e u8, &'a &'g u8) -> &'a str>(f: F, _: &'e u8, _: &'g u8) -> &'static str where 'g: 'static { static S: &u8 = &1; static T: &u8 = &1; f(&S, &T) }
fn main() { let r; { let s = String::from("gone"); let k: &str = &s; r = call(|_, _| k, &1, &1); } println!("{r}"); }
//# assoc_const_exists
struct S<T>(T);
impl<'a,'b> S<&'a &'b ()> { const F: fn(&'b str) -> &'a str = |x| x; }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = (S::<&&()>::F)(&s); } println!("{r}"); }
//# closure_ret_exists
fn ap<'a,'b>(f: impl Fn(&'b str) -> (&'a str, Option<&'a &'b u8>), a: &'b str) -> &'a str { f(a).0 }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = ap(|x| (x, None), &s); } println!("{r}"); }
//# generic_ret_exists
fn f<'a,'b>(x: &'b str) -> (&'a str, Option<&'a &'b u8>) { (x, None) }
fn ap<A, B, C>(f: impl Fn(A) -> (B, C), a: A) -> B { f(a).0 }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = ap(f, &s); } println!("{r}"); }
//# hold_array
fn run<R>(f: impl FnOnce() -> R) -> R { f() }
fn main() { let v = [1u32, 2, 3]; let r = run(move || v.iter()); for x in r { println!("{x}"); } }
//# hold_box
fn run<R>(f: impl FnOnce() -> R) -> R { f() }
fn main() { let v = Box::new(vec![1u32]); let r = run(move || &**v); println!("{r:?}"); }
//# hold_cell
use std::cell::RefCell;
fn run(f: impl FnOnce()) { f() }
fn main() { let o: RefCell<Vec<&u32>> = RefCell::new(vec![]); { let v = 5u32; let p = &o; run(move || p.borrow_mut().push(&v)); } println!("{o:?}"); }
//# hold_dyn
fn run<R>(f: Box<dyn FnOnce() -> R>) -> R { f() }
fn main() { let v = vec![1u32]; let r = run(Box::new(move || &v[..])); println!("{r:?}"); }
//# hold_fnmut_param
fn run<'a>(f: impl FnOnce(&mut Vec<&'a u32>), o: &mut Vec<&'a u32>) { f(o) }
fn main() { let mut o = vec![]; let v = 5u32; run(move |o| o.push(&v), &mut o); println!("{o:?}"); }
//# hold_match
fn run<R>(f: impl FnOnce() -> R) -> R { f() }
fn main() { let v = Some(String::from("gone gone gone")); let r = run(move || match &v { Some(s) => s.as_str(), None => "" }); println!("{r}"); }
//# hold_match_ref
fn run<R>(f: impl FnOnce() -> R) -> R { f() }
fn main() { let v = Some(String::from("gone gone gone")); let r = run(move || match v { Some(ref s) => s.as_str(), None => "" }); println!("{r}"); }
//# hold_mut_twice
fn main() { let mut a = [1, 2]; let o = &mut a; let mut g = move || &mut o[..]; let x = g(); let y = g(); x[0] = 1; y[0] = 2; }
//# hold_nested
fn run<R>(f: impl FnOnce() -> R) -> R { f() }
fn main() { let v = vec![1u32]; let r = run(move || { let g = || &v[..]; g() }); println!("{r:?}"); }
//# hold_nested_ret
fn run<R>(f: impl FnOnce() -> R) -> R { f() }
fn main() { let v = vec![1u32]; let g = run(move || || v.len()); println!("{}", g()); }
//# hold_struct_field
struct Q { a: String }
fn run<R>(f: impl FnOnce() -> R) -> R { f() }
fn main() { let v = Q { a: "gone gone gone gone".into() }; let r = run(move || v.a.as_str()); println!("{r:?}"); }
//# hold_thread_static
fn main() { let v = vec![1u32]; let h = std::thread::spawn(move || &v[..]); println!("{:?}", h.join().unwrap()); }
//# impl_exists
use std::marker::PhantomData;
struct S<T>(PhantomData<T>);
impl<'a,'b> S<&'a &'b ()> { fn f(x: &'b str) -> &'a str { x } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = S::<&'static &()>::f(&s); } println!("{r}"); }
//# impl_exists_plain
struct S<T>(T);
impl<'a,'b> S<&'a &'b ()> { fn f(x: &'b str) -> &'a str { x } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = S::<&&()>::f(&s); } println!("{r}"); }
//# method_ret_exists
struct P;
impl P { fn f<'a,'b>(&self, x: &'b str) -> Result<&'a str, &'a &'b u8> { Ok(x) } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = P.f(&s).unwrap(); } println!("{r}"); }
//# mixed_any_body
fn h<'a,'b,F: for<'c> Fn(&'c u8, &'a &'b u8)>(_: F, x: &'b str) -> &'a str { x }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = h(|_, _| (), &s); } println!("{r}"); }
//# mixed_any_impl
trait T<'a,'b> { fn m<F: for<'c> Fn(&'c u8, &'a &'b u8)>(f: F, x: &'b str) -> &'a str; }
struct S;
impl<'a,'b> T<'a,'b> for S { fn m<F: for<'c> Fn(&'c u8, &'a &'b u8)>(_: F, x: &'b str) -> &'b str { x } }
fn go<'a,'b,X: T<'a,'b>>(x: &'b str) -> &'a str { X::m(|_, _| (), x) }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = go::<S>(&s); } println!("{r}"); }
//# mixed_any_own
struct P<'a,'b>(&'a str, &'b str);
impl<'a,'b> P<'a,'b> { fn need<F: for<'c> Fn(&'c u8, &'a &'b u8)>(&self, _: F) {} fn go(&self) -> &'a str { self.need(|_, _| ()); self.1 } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = P("", &s).go(); } println!("{r}"); }
//# ret_exists
fn f<'a,'b>(x: &'b str) -> (&'a str, Option<&'a &'b u8>) { (x, None) }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = f(&s).0; } println!("{r}"); }
//# scope_escape
use std::thread::*;
fn main() { let mut k = None; scope(|s| { k = Some(s); }); let _ = k; }
//# scope_fn
use std::thread::Scope;
fn g<'s,'e>(s: &'s Scope<'s,'e>, x: &'e Vec<u8>) { s.spawn(move || println!("{x:?}")); }
fn main() { std::thread::scope(|s| { let v = vec![1u8]; g(s, &v); }); }
//# scope_fn2
use std::thread::Scope;
fn g<'a,'s,'e>(s: &'a Scope<'s,'e>, x: &'a Vec<u8>) { s.spawn(move || println!("{x:?}")); }
fn main() { std::thread::scope(|s| { let v = vec![1u8]; g(s, &v); }); }
//# scope_handle_escape
fn main() { let v = 1; let h = std::thread::scope(|s| s.spawn(|| &v)); h.join().unwrap(); }
//# scope_mut_twice
fn main() { let mut n = 0; std::thread::scope(|s| { s.spawn(|| n += 1); s.spawn(|| n += 1); }); }
//# scope_ref_inner
fn main() { let mut o = None; std::thread::scope(|s| { let v = vec![1]; let h = s.spawn(move || v); let w = h.join().unwrap(); s.spawn(|| println!("{w:?}")); }); o = Some(1); let _ = o; }
//# scope_use_during
fn main() { let mut n = 0; std::thread::scope(|s| { s.spawn(|| n += 1); println!("{n}"); }); }
//# trait_generic_exists
trait T<X, Y> { fn f(x: X) -> Y; }
struct S;
impl<'a,'b> T<&'b str, (&'a str, Option<&'a &'b ()>)> for S { fn f(x: &'b str) -> (&'a str, Option<&'a &'b ()>) { (x, None) } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = <S as T<_, _>>::f(&s).0; } println!("{r}"); }
//# trait_impl_exists
trait T { type I; type O; fn f(x: Self::I) -> Self::O; }
struct S<X>(X);
impl<'a,'b> T for S<&'a &'b ()> { type I = &'b str; type O = &'a str; fn f(x: &'b str) -> &'a str { x } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = <S<&&()> as T>::f(&s); } println!("{r}"); }
//# type_param_exists
fn f<'a, T: std::fmt::Debug>(x: T) -> (Box<dyn std::fmt::Debug + 'a>, Option<&'a T>) { (Box::new(x), None) }
fn main() { let r: Box<dyn std::fmt::Debug>; { let s = String::from("gone gone gone gone"); r = f(&s).0; } println!("{r:?}"); }
//# user_trait_any
trait G<X> { type O; fn g(&self, x: X) -> Self::O; }
struct K<'k>(&'k str);
impl<'k, 'a, 'e> G<&'a &'e u8> for K<'k> { type O = &'k str; fn g(&self, _: &'a &'e u8) -> &'k str { self.0 } }
fn call<'e, F: for<'a> G<&'a &'e u8, O = &'e str>>(f: F, _: &'e u8) -> &'static str { static S: &u8 = &1; f.g(&S) }
fn main() { let r; { let s = String::from("gone"); r = call(K(&s), &1); } println!("{r}"); }
//# assoc
trait T<'a,'b> { type O; fn m(x: &'b str) -> (&'a str, Option<Self::O>); }
struct S;
impl<'a,'b> T<'a,'b> for S { type O = &'a &'b u8; fn m(x: &'b str) -> (&'a str, Option<&'a &'b u8>) { (x, None) } }
fn go<'a,'b,X: T<'a,'b>>(x: &'b str) -> &'a str { X::m(x).0 }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = go::<S>(&s); } println!("{r}"); }
//# assoc_param
trait T<'a,'b,Z> { fn m(x: &'b str, z: Option<Z>) -> &'a str; }
struct S;
impl<'a,'b> T<'a,'b,&'a &'b u8> for S { fn m(x: &'b str, _: Option<&'a &'b u8>) -> &'a str { x } }
fn go<'a,'b,Z,X: T<'a,'b,Z>>(x: &'b str) -> &'a str { X::m(x, None) }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = go::<_, S>(&s); } println!("{r}"); }
//# assoc_ty
trait T { type O; }
impl<'a,'b> T for (&'a u8, &'b u8) { type O = &'a &'b u8; }
fn main() {}
//# drop_impl
struct D<'a,'b>(&'b str, &'a std::cell::Cell<&'a str>);
fn put<'a,'b>(d: &D<'a,'b>, _: Option<&'a &'b u8>) { d.1.set(d.0) }
fn main() { let c = std::cell::Cell::new("a"); { let s = String::from("gone gone gone"); let d = D(&s, &c); put(&d, None); } println!("{}", c.get()); }
//# dyn_param
trait T<'a,'b,Z> { fn m(&self, x: &'b str) -> &'a str; }
struct S;
impl<'a,'b> T<'a,'b,&'a &'b u8> for S { fn m(&self, x: &'b str) -> &'a str { x } }
fn go<'a,'b>(x: &'b str) -> &'a str { let d: &dyn T<'a,'b,&'a &'b u8> = &S; d.m(x) }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = go(&s); } println!("{r}"); }
//# fn_as_dyn
fn g<'a,'b>(x: &'b str, _: Option<&'a &'b u8>) -> &'a str { x }
fn run(f: &dyn for<'b> Fn(&'b str, Option<&'static &'b u8>) -> &'static str) -> &'static str { let s = String::from("gone gone"); f(&s, None) }
fn main() { println!("{}", run(&g)); }
//# into_iter
struct I<'a,'b>(&'b str, std::marker::PhantomData<&'a ()>);
impl<'a,'b> Iterator for I<'a,'b> { type Item = (&'a str, Option<&'a &'b u8>); fn next(&mut self) -> Option<Self::Item> { Some((self.0, None)) } }
fn go<'a, S, X: Iterator<Item = (&'a str, S)>>(mut i: X) -> &'a str { i.next().unwrap().0 }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = go(I(&s, std::marker::PhantomData)); } println!("{r}"); }
//# method_as_closure
struct S<T>(T);
impl<'a,'b> S<&'a &'b ()> { fn f(x: &'b str) -> &'a str { x } }
fn run<'b>(f: impl Fn(&'b str) -> &'static str, x: &'b str) -> &'static str { f(x) }
fn main() { let r; { let s = String::from("gone gone gone"); r = run(S::<&&()>::f, &s); } println!("{r}"); }
//# method_as_value
struct S<T>(T);
impl<'a,'b> S<&'a &'b ()> { fn f(x: &'b str) -> &'a str { x } }
fn main() { let f: for<'x> fn(&'x str) -> &'static str = S::<&&()>::f; let r; { let s = String::from("gone gone gone"); r = f(&s); } println!("{r}"); }
//# gat_asks
trait L<'b> { type I<'a> where 'b: 'a; fn m<'a>(x: &'b str) -> (&'a str, Option<Self::I<'a>>); }
struct V;
impl<'b> L<'b> for V { type I<'a> = &'a &'b str where 'b: 'a; fn m<'a>(x: &'b str) -> (&'a str, Option<&'a &'b str>) { (x, None) } }
fn go<'a, 'b, X: L<'b>>(x: &'b str) -> &'a str { X::m(x).0 }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = go::<V>(&s); } println!("{r}"); }
//# gat_generic
trait L<'b> { type I<'a>; fn m<'a>(x: &'b str) -> (&'a str, Option<Self::I<'a>>); }
struct V;
impl<'b> L<'b> for V { type I<'a> = &'a &'b str; fn m<'a>(x: &'b str) -> (&'a str, Option<&'a &'b str>) { (x, None) } }
fn go<'a, 'b, X: L<'b>>(x: &'b str) -> &'a str { X::m(x).0 }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = go::<V>(&s); } println!("{r}"); }
//# gat_wrong
trait L { type I<'a>; }
struct V<'b>(Vec<&'b str>);
impl<'b> L for V<'b> { type I<'a> = &'a &'b str; }
fn main() {}
//# gat_wrong_self
trait L { type I<'a> where Self: 'a; fn i<'a>(&'a self) -> Self::I<'a>; }
struct V<'b>(&'b str);
impl<'b> L for V<'b> { type I<'a> = &'b &'a str where Self: 'a; fn i<'a>(&'a self) -> &'b &'a str { loop {} } }
fn main() {}
//# right-gat
trait L { type I<'a> where Self: 'a; fn i<'a>(&'a self) -> Self::I<'a>; }
struct V<'b>(Vec<&'b str>);
impl<'b> L for V<'b> { type I<'a> = &'a &'b str where Self: 'a; fn i<'a>(&'a self) -> &'a &'b str { &self.0[0] } }
fn main() { let s = String::from("a"); println!("{}", V(vec![&s]).i()); }
//# generic
fn f<'a,T>(x: T) -> (Box<dyn Fn() -> T + 'a>, Option<&'a T>) where T: Copy { (Box::new(move || x), None) }
fn main() { let r: Box<dyn Fn() -> &'static str>; let q: Box<dyn Fn() -> &str + 'static>; { let s = String::from("gone gone gone"); q = f(&s[..]).0; } println!("{}", q()); }
//# impl_const
struct S<T>(T);
impl<'a,'b> S<&'a &'b ()> { const F: fn(&'b str) -> &'a str = |x| x; }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = (S::<&&()>::F)(&s); } println!("{r}"); }
//# impl_struct_bound
struct W<'a, 'b: 'a>(&'a u8, &'b u8);
fn f<'a,'b>(x: &'b str) -> (&'a str, Option<W<'a,'b>>) { (x, None) }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = f(&s).0; } println!("{r}"); }
//# impl_type
struct S<T>(T);
impl<'a,'b> S<&'a &'b ()> { fn f(x: &'b str) -> &'a str { x } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = S::<&&()>::f(&s); } println!("{r}"); }
//# ret_only
fn f<'a,'b>(x: &'b str) -> (&'a str, Option<&'a &'b u8>) { (x, None) }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = f(&s).0; } println!("{r}"); }
//# right-dyn
fn main() { let k = 5u8; let v: Vec<Box<dyn for<'a,'b> Fn(&'a &'b u8) -> &'a u8>> = vec![Box::new(|x| *x), Box::new(|x| &**x)]; for f in &v { println!("{}", f(&&k)); } let d: &dyn Fn(&&u8) -> u8 = &|x| **x + k; println!("{}", d(&&k)); }
//# right-gen
fn go<F: for<'a,'b> Fn(&'a &'b u8) -> &'a u8>(f: F) -> u8 { let v = 9; *f(&&v) }
fn two<F: Fn(&&u8) -> bool + Copy>(f: F) -> usize { let v = [1u8, 2]; let v: Vec<&u8> = v.iter().collect(); v.iter().filter(|x| f(x)).count() }
fn main() { println!("{} {}", go(|x| *x), two(|x| **x > 1)); fn p<'a>(x: &'a &u8) -> &'a u8 { x } println!("{}", go(p)); }
//# right-ptr
fn g<'a,'b>(x: &'a &'b u8) -> &'a u8 { *x }
fn main() { let f: for<'a,'b> fn(&'a &'b u8) -> &'a u8 = g; let v = 3u8; println!("{}", f(&&v)); let h: fn(&'static u8) -> &'static u8 = |x| x; println!("{}", h(&4)); }
//# trait_type
trait T { type O; fn f(self) -> Self::O; }
struct S<T>(T);
impl<'a,'b> T for (S<Option<&'a &'b ()>>, &'b str) { type O = &'a str; fn f(self) -> &'a str { self.1 } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = (S(None), &s[..]).f(); } println!("{r}"); }
//# right-more_10
fn call<'e, F: for<'a> FnOnce(&'a &'e u8) -> &'a str>(f: F, x: &'e u8) { println!("{}", f(&x)); }
fn main() { let s = String::from("fine"); let x = 1u8; let k: &str = &s; call(|_| k, &x); drop(s); }
//# more_11
fn main() { let mut out: Vec<&u32> = vec![]; { let v = 5u32; let o = &mut out; let f = move || o.push(&v); let mut f = f; f(); } println!("{out:?}"); }
//# right-more_14
fn run<R>(f: impl FnOnce() -> R) -> R { f() }
fn main() { let mut a = [1, 2]; let o = &mut a; let r = run(|| &mut *o); r[0] = 5; println!("{a:?}"); }
//# right-more_15
fn run<R>(f: impl FnOnce() -> R) -> R { f() }
fn main() { let mut a = [1, 2]; let o = &mut a; let r = run(move || &mut o[..1]); r[0] = 5; println!("{a:?}"); }
//# more_17
fn main() { let v = vec![1u32]; let r; { let w = v; r = (move || &w[0])(); } println!("{r}"); }
//# right-more_18
fn main() { let mut all = vec![1, 2, 3]; let mut n = 0; let mut f = move |x: u32| { n += x; let m = &mut n; *m += 1; *m }; println!("{}", f(1) + f(2)); let k = String::from("k"); let g = || &k[..]; println!("{}{}", g(), g()); let mut h = || { all.push(1); all.len() }; h(); println!("{}", h()); }
//# more_6
fn main() { let mut n = 1; std::thread::scope(|s| { s.spawn(|| n += 1); s.spawn(|| n += 1); }); println!("{n}"); }
//# more_7
fn main() { let mut n = 1; std::thread::scope(|s| { s.spawn(|| n += 1); println!("{n}"); }); }
//# more_8
fn main() { let h = std::thread::scope(|s| s.spawn(|| 1)); h.join().unwrap(); }
//# more_9
struct S<'s, 'e: 's>(std::cell::RefCell<Vec<Box<dyn Fn() + 's>>>, std::marker::PhantomData<&'e mut &'e ()>);
fn scope<'e>(f: impl for<'s> FnOnce(&'s S<'s, 'e>)) -> S<'e, 'e> { let s = S(Default::default(), std::marker::PhantomData); { let r: &S<'e, 'e> = unsafe { &*(&s as *const _) }; f(r); } s }
fn main() { let s; { let v = vec![7u32]; s = scope(|s| s.0.borrow_mut().push(Box::new(|| println!("{}", v[0])))); } for f in s.0.borrow().iter() { f(); } }
//# fnptr_known_hole
fn f<'a,'b>(x: &'b str) -> (&'a str, Option<&'a &'b u8>) { (x, None) }
fn long(x: &str) -> &'static str { f(x).0 }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = long(&s); } println!("{r}"); }
//# right-mixed_twin_right
trait T<'a,'b: 'a> { fn m<F: for<'c> Fn(&'c u8, &'a &'b u8)>(f: F, x: &'b str) -> &'a str; }
struct S;
impl<'a,'b: 'a> T<'a,'b> for S { fn m<F: for<'c> Fn(&'c u8, &'a &'b u8)>(_: F, x: &'b str) -> &'b str { x } }
fn main() {}
//# type_param_exists2
fn f<'a, T: std::fmt::Debug>(x: T) -> (Box<dyn std::fmt::Debug + 'a>, Option<&'a T>) { (Box::new(x), None) }
fn main() { let r: Box<dyn std::fmt::Debug>; { let s = String::from("gone gone gone gone"); r = f(&s[..]).0; } let _t = String::from("other other other other"); println!("{r:?}"); }
//# control_no_bound
trait T<'a,'b> { fn m(x: &'b str) -> &'a str; }
struct S;
impl<'a,'b> T<'a,'b> for S { fn m(x: &'b str) -> &'b str { x } }
fn main() {}
//# guard_send
fn main() { let l = std::sync::RwLock::new(1); let g = l.read().unwrap(); std::thread::scope(|s| { s.spawn(move || drop(g)); }); }
//# pass_on
fn other<'x,'y,F: FnOnce(&'y &'x u8) -> &'y str>(f: F, w: &'y &'x u8) -> &'y str { f(w) }
fn call<'e, F: for<'a> FnOnce(&'a &'e u8) -> &'a str>(f: F, _: &'e u8) -> &'static str { static S: &u8 = &1; other(f, &S) }
fn main() { let r; { let s = String::from("gone"); let k: &str = &s; let x = 1u8; r = call(|_| k, &x); } println!("{r}"); }
//# pass_on_dyn
fn call<'e, F: for<'a> Fn(&'a &'e u8) -> &'a str>(f: F, _: &'e u8) -> &'static str { static S: &u8 = &1; let g: &dyn Fn(&'static &'static u8) -> &'static str = &f; g(&S) }
fn main() { let r; { let s = String::from("gone"); let k: &str = &s; let x = 1u8; r = call(|_| k, &x); } println!("{r}"); }
//# pass_on_map
fn call<'e, F: for<'a> Fn(&'a &'e u8) -> &'a str>(f: F, _: &'e u8) -> &'static str { static S: &u8 = &1; Some(&S).map(f).unwrap() }
fn main() { let r; { let s = String::from("gone"); let k: &str = &s; let x = 1u8; r = call(|_| k, &x); } println!("{r}"); }
//# reg_impl_method_lives
trait T { fn m<'a,'b,F: for<'c> Fn(&'c u8, &'a &'b u8)>(&self, f: F, x: &'b str) -> &'a str; }
struct S;
impl T for S { fn m<'a,'b,F: for<'c> Fn(&'c u8, &'a &'b u8)>(&self, _: F, x: &'b str) -> &'b str { x } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = S.m(|_, _| (), &s); } println!("{r}"); }
//# reg_impl_only_there
trait T<'a,'b> { fn m<F>(f: F, x: &'b str) -> &'a str; }
struct S;
impl<'a,'b> T<'a,'b> for S { fn m<F: for<'c> Fn(&'c u8, &'a &'b u8)>(_: F, x: &'b str) -> &'b str { x } }
fn main() {}
//# reg_impl_static
trait T<'b> { fn m<F: for<'c> Fn(&'c u8, &'static &'b u8)>(f: F, x: &'b str) -> &'static str; }
struct S;
impl<'b> T<'b> for S { fn m<F: for<'c> Fn(&'c u8, &'static &'b u8)>(_: F, x: &'b str) -> &'b str { x } }
fn main() {}
//# right-scope_in_scope
fn main() { std::thread::scope(|a| { let v = vec![1u8]; std::thread::scope(|b| { b.spawn(|| println!("{v:?}")); }); a.spawn(|| ()); }); }
//# rwlock_cell
fn main() { let l = std::sync::RwLock::new(std::cell::Cell::new(1)); std::thread::scope(|s| { s.spawn(|| l.read().unwrap().set(2)); }); }
//# scope_in_scope
fn main() { std::thread::scope(|a| { let v = vec![1u8]; std::thread::scope(|b| { a.spawn(|| println!("{v:?}")); b.spawn(|| ()); }); }); }
//# thread_result_drop
struct D<'a>(&'a Vec<u8>);
impl<'a> Drop for D<'a> { fn drop(&mut self) { println!("{:?}", self.0) } }
fn main() { std::thread::scope(|s| { let v = vec![1u8]; let h = s.spawn(|| D(&v)); drop(h); }); }
//# any_downcast
use std::any::Any;
fn main() { let s = String::from("x"); let a: Box<dyn Any> = Box::new(&s[..]); let r: &&'static str = a.downcast_ref().unwrap(); println!("{r}"); }
//# assoc_ret_hidden
trait It { type O; fn o(self) -> Self::O; }
impl<'a,'b> It for (&'b str, std::marker::PhantomData<&'a ()>) { type O = (&'a str, Option<&'a &'b ()>); fn o(self) -> Self::O { (self.0, None) } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = (&s[..], std::marker::PhantomData).o().0; } println!("{r}"); }
// Whoever uses it shows what is named here: `named_where` and `named_in_impl` are that.
//# asyncish_never more
fn f<'a,'b>(x: &'b str) -> Result<&'a str, std::convert::Infallible> where &'a &'b u8: Copy { Ok(x) }
fn main() {}
//# atomicptr_variance
use std::sync::atomic::*;
fn put<'a>(p: &AtomicPtr<&'a str>, x: *mut &'a str) { p.store(x, Ordering::SeqCst) }
fn long<'a,'b>(p: &'b AtomicPtr<&'static str>) -> &'b AtomicPtr<&'a str> { p }
fn main() {}
//# box_leak
fn main() { let r: &'static mut &'static str; { let s = String::from("gone gone"); r = Box::leak(Box::new(&s[..])); } println!("{r}"); }
//# cast_fnptr
fn f<'a,'b>(x: &'b str) -> (&'a str, Option<&'a &'b u8>) { (x, None) }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); let g = f as fn(_) -> _; r = g(&s[..]).0; } println!("{r}"); }
//# component_esc
use std::path::*;
fn main() { let c: Vec<Component>; { let p = PathBuf::from("/a/b"); c = p.components().collect(); } println!("{c:?}"); }
//# condvar_send
use std::sync::*;
fn main() { let l = Mutex::new(std::rc::Rc::new(1)); std::thread::scope(|s| { s.spawn(|| { let _ = l.lock(); }); }); }
//# const_assoc2
trait C<'a,'b> { const F: (fn(&'b str) -> &'a str, Option<&'a &'b u8>); }
impl<'a,'b> C<'a,'b> for u8 { const F: (fn(&'b str) -> &'a str, Option<&'a &'b u8>) = (|x| x, None); }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = (<u8 as C<'static, '_>>::F.0)(&s[..]); } println!("{r}"); }
//# const_trait
trait C { const F: Self; }
impl<'a,'b> C for (fn(&'b str) -> &'a str, Option<&'a &'b u8>) { const F: Self = (|x| x, None); }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); let f: (fn(_) -> &'static str, Option<&'static &u8>) = C::F; r = (f.0)(&s[..]); } println!("{r}"); }
//# copied_ref
fn main() { let r: Vec<&str>; { let s = String::from("gone gone"); let v = vec![&s[..]]; r = v.iter().copied().collect(); } println!("{r:?}"); }
//# default_assoc
trait D { fn d() -> Self; }
impl<'a,'b> D for fn(&'b str) -> (&'a str, Option<&'a &'b u8>) { fn d() -> Self { |x| (x, None) } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); let f: fn(_) -> (_, Option<&'static &u8>) = D::d(); r = f(&s[..]).0; } println!("{r}"); }
//# default_assoc_ptr
trait D { fn d() -> Self; }
impl<'a,'b> D for fn(&'b str, Option<&'a &'b u8>) -> &'a str { fn d() -> Self { |x, _| x } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); let f: fn(_, Option<&'static &u8>) -> &'static str = D::d(); r = f(&s[..], None); } println!("{r}"); }
//# default_method
trait T<'a,'b> { fn m(&self, x: &'b str, _: Option<&'a &'b u8>) -> &'a str { x } }
impl<'a,'b> T<'a,'b> for u8 {}
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = 1u8.m(&s, None); } println!("{r}"); }
//# default_method_self
trait T<X> { fn m(&self) -> X; }
struct S<'b>(&'b str);
impl<'a,'b> T<(&'a str, Option<&'a &'b u8>)> for S<'b> { fn m(&self) -> (&'a str, Option<&'a &'b u8>) { (self.0, None) } }
fn go<X, Y: T<X>>(y: Y) -> X { y.m() }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = go::<(&'static str, _), _>(S(&s)).0; } println!("{r}"); }
//# deref_impl
struct S<'a,'b>(&'b str, Option<&'a u8>);
impl<'a,'b> std::ops::Deref for S<'a,'b> { type Target = &'a str; fn deref(&self) -> &&'a str { &self.0 } }
fn main() {}
//# dyn_param_esc
fn each(f: &mut dyn FnMut(&String)) { let s = String::from("gone gone gone"); f(&s) }
fn main() { let mut o: Option<&String> = None; each(&mut |s| o = Some(s)); println!("{o:?}"); }
//# enum_none
enum W<'a,'b> { N, S(&'a &'b ()) }
fn f<'a,'b>(x: &'b str, _: W<'a,'b>) -> &'a str { x }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = f(&s, W::N); } println!("{r}"); }
//# extend_ref
fn main() { let mut h = std::collections::HashSet::new(); { let s = String::from("gone gone"); let v = vec![&s[..]]; h.extend(&v); } println!("{h:?}"); }
//# fnmut_param_esc
fn each(mut f: impl FnMut(&String)) { let s = String::from("gone gone gone"); f(&s) }
fn main() { let mut o: Option<&String> = None; each(|s| o = Some(s)); println!("{o:?}"); }
//# fnptr_ret_implied
fn f<'a,'b>() -> fn(&'b str, &'a &'b u8) -> &'a str { |x, _| x }
fn g<'a,'b>() -> (fn(&'b str) -> &'a str, fn(&'a &'b u8)) { (|x| x, |_| ()) }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = (g().0)(&s); } println!("{r}"); }
//# generic_impl_t
trait D { fn d(self) -> Box<dyn std::fmt::Debug>; }
impl<T: std::fmt::Debug> D for (T, Option<&'static T>) { fn d(self) -> Box<dyn std::fmt::Debug> { Box::new(self.0) } }
fn main() { let q; { let s = String::from("gone gone gone"); q = (&s[..], None).d(); } println!("{q:?}"); }
//# generic_struct_new
struct H<'a, T>(Option<&'a T>);
impl<'a, T: Copy> H<'a, T> { fn d(t: T) -> Box<dyn Fn() -> T + 'a> { Box::new(move || t) } }
fn main() { let q: Box<dyn Fn() -> &str>; { let s = String::from("gone gone gone"); q = H::<'static>::d(&s[..]); } println!("{}", q()); }
//# generic_t
fn f<'a,T: ?Sized>(x: &T, _: Option<&'a T>) -> &'a u8 { static S: u8 = 1; let _ = x; &S }
struct H<'a, T>(Option<&'a T>, Box<dyn Fn() -> T + 'a>);
fn g<'a, T: Copy + 'a>(t: T) -> Box<dyn Fn() -> T + 'a> { H(None, Box::new(move || t)).1 }
fn main() { let q: Box<dyn Fn() -> &'static str>; { let s = String::from("gone gone gone"); q = g(&s[..]); } println!("{}", q()); }
//# holds_copy_ref
fn run<R>(f: impl FnOnce() -> R) -> R { f() }
fn main() { let a = [1u8; 4]; let r = run(move || { let b = &a; let c = &b; &c[1..] }); println!("{r:?}"); }
//# holds_flat
fn main() { let v = vec![String::from("abc")]; let r: Vec<char> = vec![]; let i = (0..1).flat_map(move |i| v[i].chars()); println!("{:?}{r:?}", i.collect::<Vec<_>>()); }
//# holds_iter
fn main() { let v = vec![1, 2, 3]; let mut it = (0..3).map(move |i| &v[i]); let a = it.next(); drop(it); println!("{a:?}"); }
//# holds_refmut_mut
fn main() { let mut v = vec![1]; let r = &mut v; let mut f = move || { let q: &mut Vec<i32> = &mut *r; q }; let a = f(); let b = f(); a.push(1); b.push(1); }
//# hrtb_where
fn f<'b, F>(g: F, s: &'b str) -> &'static str where F: for<'a> Fn(&'a &'b str) -> &'a str { static E: &str = ""; let _ = s; g(&E) }
fn main() { let r; { let s = String::from("gone gone gone"); r = f(|x| *x, &s); } println!("{r}"); let q; { let s = String::from("gone gone gone"); let k = &s[..]; q = f(|_| k, &s); } println!("{q}"); }
//# impl_method_fnptr_arg
trait T { fn m<'a,'b>(x: &'b str, y: fn(&'a &'b u8)) -> &'a str; }
struct S;
impl T for S { fn m<'a,'b>(x: &'b str, _: fn(&'a &'b u8)) -> &'a str { x } }
fn main() { fn n(_: &&u8) {} let r: &'static str; { let s = String::from("gone gone gone gone"); r = S::m(&s, n); } println!("{r}"); }
//# impl_method_wf
trait T { fn m<'a,'b>(x: &'b str, y: Option<&'a &'static u8>) -> &'a str; }
struct S;
impl T for S { fn m<'a,'b>(x: &'b str, _: Option<&'a &'b u8>) -> &'a str { x } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = S::m(&s, None); } println!("{r}"); }
//# impl_method_wf_gen
trait T { fn m<'a,'b>(x: &'b str, y: Option<&'a &'static u8>) -> &'a str; }
struct S;
impl T for S { fn m<'a,'b>(x: &'b str, _: Option<&'a &'b u8>) -> &'a str { x } }
fn go<'a,'b,X: T>(x: &'b str) -> &'a str { X::m(x, None) }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = go::<S>(&s); } println!("{r}"); }
//# impl_method_wf_ret
trait T { fn m<'a,'b>(x: &'b str) -> (&'a str, Option<&'a u8>); }
struct S;
struct W<'a,'b>(std::marker::PhantomData<&'a &'b ()>);
impl T for S { fn m<'a,'b>(x: &'b str) -> (&'a str, Option<&'a u8>) where 'b: 'a { (x, None) } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = S::m(&s).0; } println!("{r}"); }
//# index_out
struct S<'b>(&'b str);
impl<'a,'b> From<S<'b>> for (&'a str, Option<&'a &'b u8>) { fn from(s: S<'b>) -> Self { (s.0, None) } }
fn main() { let r: (&'static str, _); { let s = String::from("gone gone gone gone"); r = S(&s).into(); } println!("{}", r.0); }
//# iter_map
fn f<'a,'b>(x: &'b String) -> (&'a str, Option<&'a &'b u8>) { (x, None) }
fn main() { let r: Vec<&'static str>; { let s = vec![String::from("gone gone gone gone")]; r = s.iter().map(f).map(|x| x.0).collect(); } println!("{r:?}"); }
//# map_ret
fn f<'a,'b>(x: &'b str) -> (&'a str, Option<&'a &'b u8>) { (x, None) }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = Some(&s[..]).map(f).unwrap().0; } println!("{r}"); }
//# mutexguard_send
use std::sync::*;
fn main() { let l = Mutex::new(1); let g = l.lock().unwrap(); std::thread::scope(|s| { s.spawn(move || drop(g)); }); }
//# nested_fnptr_ret
fn f<'a,'b>(_: Option<&'a &'b u8>) -> fn(&'b str) -> &'a str { |x| x }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = f(None)(&s); } println!("{r}"); }
//# oncelock_variance
use std::sync::OnceLock;
fn long<'a,'b>(p: &'b OnceLock<&'static str>) -> &'b OnceLock<&'a str> { p }
fn main() { let o: OnceLock<&'static str> = OnceLock::new(); { let s = String::from("gone gone gone"); let _ = long(&o).set(&s); } println!("{:?}", o.get()); }
//# op_changed
fn main() { let mut v = vec![1]; let a = &v[0]; let b = *a + { v.push(2); 1 } + *a; println!("{b}"); }
//# opaque_hold
fn f<'a,'b>(x: &'a str, y: &'b str) -> impl Fn() -> usize + 'a { move || x.len() + y.len() }
fn main() { println!("{}", f("a","b")()); }
//# opaque_ret
fn f<'a,'b>(x: &'b str) -> (impl Fn() -> &'a str, Option<&'a &'b u8>) { (move || x, None) }
fn main() { let r; { let s = String::from("gone gone gone gone"); let g = f(&s).0; r = g(); } println!("{r}"); }
//# opaque_static
fn f(x: &str) -> impl Fn() -> usize + 'static { move || x.len() }
fn main() { println!("{}", f("a")()); }
//# phantom_fn
struct W<'a,'b>(std::marker::PhantomData<fn(&'a &'b ())>);
fn f<'a,'b>(x: &'b str, _: W<'a,'b>) -> &'a str { x }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = f(&s, W(std::marker::PhantomData)); } println!("{r}"); }
//# phantom_ref
struct W<'a,'b>(std::marker::PhantomData<&'a &'b ()>);
fn f<'a,'b>(x: &'b str, _: W<'a,'b>) -> &'a str { x }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = f(&s, W(std::marker::PhantomData)); } println!("{r}"); }
//# reach_local
fn call<'e>(_: &'e u8, f: impl for<'a> FnOnce(&'a &'e u8, &mut Vec<&'a str>)) { static S: &u8 = &1; let mut v = vec![]; f(&S, &mut v); }
fn main() { let x = 1; call(&x, |_, v| { let s = String::from("gone"); v.push(&s); }); }
//# reach_ret_static
fn call<'e>(e: &'e u8, f: impl for<'a> Fn(&'a &'e u8) -> &'a str) -> &'e str { let k: &'e &'e u8 = Box::leak(Box::new(e)); f(k) }
fn main() { let r; let x = 1; { let s = String::from("gone gone gone"); let k = &s[..]; r = call(&x, |_| k); } println!("{r}"); }
//# rguard_escape
use std::sync::*;
fn main() { let r; { let l = RwLock::new(vec![1]); r = l.read().unwrap(); } println!("{:?}", *r); }
//# rguard_ref_escape
use std::sync::*;
fn main() { let l = RwLock::new(vec![1]); let r: &Vec<i32>; { let g = l.read().unwrap(); r = &*g; } l.write().unwrap().clear(); println!("{r:?}"); }
//# rwlock_rc
use std::sync::*;
fn main() { let l = RwLock::new(std::rc::Rc::new(1)); std::thread::scope(|s| { s.spawn(|| { let _ = l.read().unwrap().clone(); }); }); }
//# rwlock_variance
use std::sync::RwLock;
fn main() { let o: RwLock<Vec<&'static str>> = RwLock::new(vec![]); fn long<'a,'b>(p: &'b RwLock<Vec<&'static str>>) -> &'b RwLock<Vec<&'a str>> { p } { let s = String::from("gone gone gone"); long(&o).write().unwrap().push(&s); } println!("{:?}", o.read().unwrap()); }
//# scope_alias
fn main() { let mut v = vec![1]; std::thread::scope(|s| { let r = &v; s.spawn(move || println!("{r:?}")); v.push(1); }); }
//# scope_box
fn main() { std::thread::scope(|s| { let v = vec![1u8]; let f: Box<dyn FnOnce() + Send + '_> = Box::new(|| println!("{v:?}")); s.spawn(f); }); }
//# scope_moved_in
fn main() { let mut o: Vec<&u32> = vec![]; std::thread::scope(|s| { let v = 1u32; let h = s.spawn(|| 1u32); let w = h.join().unwrap(); o.push(&w); o.push(&v); }); println!("{o:?}"); }
//# scope_nested_fn
fn go<'e>(f: impl for<'s> FnOnce(&'s std::thread::Scope<'s,'e>)) { std::thread::scope(f) }
fn main() { go(|s| { let v = vec![1]; s.spawn(|| println!("{v:?}")); }); }
//# scope_own_two
use std::thread::Scope;
fn g<'a,'s,'e,'g>(s: &'s Scope<'s,'e>, x: &'g Vec<u8>) { s.spawn(move || println!("{x:?}")); }
fn main() {}
//# scope_result
fn main() { let r = std::thread::scope(|s| { let v = vec![1]; let h = s.spawn(|| &v[..]); h.join().unwrap() }); println!("{r:?}"); }
//# send_cycle
use std::rc::Rc;
struct A { b: Option<Box<B>>, r: Rc<u8> } struct B { a: Option<Box<A>> }
fn send<T: Send>(_: T) {}
fn main() { send(B { a: None }) }
//# send_cycle2
use std::rc::Rc;
struct A { b: Option<Box<B>>, c: Option<Box<C>> } struct B { a: Option<Box<A>> } struct C { b: Option<Box<B>>, r: Rc<u8> }
fn send<T: Send>(_: T) {}
fn both<T: Send, U: Send>(_: T, _: U) {}
fn main() { both(B { a: None }, A { b: None, c: None }) }
//# send_generic_3
struct A<T>(Vec<T>, Option<Box<A<T>>>);
fn send<T: Send>(_: T) {}
fn f<T>(x: T) { send(A(vec![x], None)) }
fn main() { f(1) }
//# static_cell
static C: std::cell::Cell<u32> = std::cell::Cell::new(1);
fn main() { C.set(2) }
//# static_struct_raw
struct P(*const u8);
static C: P = P(std::ptr::null());
fn main() { let _ = C.0; }
//# sync_cell_cycle
struct N { c: std::cell::RefCell<u32>, n: Vec<N> }
fn main() { let n = N { c: 1.into(), n: vec![] }; std::thread::scope(|s| { s.spawn(|| { *n.c.borrow_mut() += 1; }); }); }
//# thread_local_esc
thread_local!(static T: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(vec![]) });
fn main() { let r = T.with(|t| t); println!("{r:?}"); }
//# thread_spawn_ref
fn main() { let v = vec![1]; let h = std::thread::spawn(|| v.len()); h.join().unwrap(); }
//# trait_static_super
trait A: 'static { fn a(self) -> &'static str; }
impl<'b> A for &'b str { fn a(self) -> &'static str { "x" } }
fn main() { }
//# two_phase_3
struct W { f: Vec<u32> } impl W { fn p(&mut self, x: &u32) { self.f.push(*x) } }
fn main() { let mut w = W { f: vec![1] }; let q = &mut w; q.p(&q.f[0]); }
//# two_phase_ret
fn main() { let mut v = vec![vec![1]]; let l = v.last().unwrap(); v.push(l.clone()); let k = &v[0]; v.push(vec![]); println!("{k:?}"); }
//# type_alias
type W<'a,'b> = Option<&'a &'b ()>;
fn f<'a,'b>(x: &'b str, _: W<'a,'b>) -> &'a str { x }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = f(&s, None); } println!("{r}"); }
//# vec_leak
fn main() { let r: &'static mut [&str]; { let s = String::from("gone gone"); r = vec![&s[..]].leak(); } println!("{r:?}"); }
//# wguard_two
use std::sync::*;
fn main() { let l = RwLock::new(vec![1]); let mut g = l.write().unwrap(); let a = &mut *g; let b = &mut *g; a.push(1); b.push(2); }
//# wguard_variance
use std::sync::*;
fn long<'g,'a>(p: RwLockWriteGuard<'g, Vec<&'static str>>) -> RwLockWriteGuard<'g, Vec<&'a str>> { p }
fn main() {}
//# where_self_static
trait A { fn a(self) -> Box<dyn std::fmt::Debug> where Self: 'static; }
impl<T: std::fmt::Debug> A for T { fn a(self) -> Box<dyn std::fmt::Debug> where T: 'static { Box::new(self) } }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = (&s[..]).a(); } println!("{r:?}"); }
//# assoc_const_trait_wf
trait T<'a,'b> { const F: fn(&'b str, Option<&'a &'static u8>) -> &'a str; }
struct S;
fn g<'a,'b>(x: &'b str, _: Option<&'a &'b u8>) -> &'a str { x }
impl<'a,'b> T<'a,'b> for S { const F: fn(&'b str, Option<&'a &'static u8>) -> &'a str = g; }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = <S as T>::F(&s, None); } println!("{r}"); }
//# bound_from_fn
static S: &u8 = &1;
fn get<'a,'e>(_: &'a &'e u8, t: &'e str) -> &'a str { t }
fn call(h: impl for<'b> Fn(&'static &'static u8, &'b str) -> &'static str) -> &'static str { let s = String::from("gone gone gone"); h(&S, &s) }
fn main() { println!("{}", call(get)); }
//# bound_from_ptr
static S: &u8 = &1;
fn get<'a,'e>(_: &'a &'e u8, t: &'e str) -> &'a str { t }
fn call(h: impl for<'b> Fn(&'static &'static u8, &'b str) -> &'static str) -> &'static str { let s = String::from("gone gone gone"); h(&S, &s) }
fn main() { let g: for<'a,'b> fn(&'a &'b u8, &'b str) -> &'a str = get; println!("{}", call(g)); }
//# closure_ptr
static S: &u8 = &1;
fn main() { let h: for<'b> fn(&'static &'static u8, &'b str) -> &'static str = |_, t| t; let r; { let s = String::from("gone gone gone"); r = h(&S, &s); } println!("{r}"); }
//# const_bound
trait T<'a,'b> { const F: fn(&'b str) -> &'a str; }
struct S;
impl<'a,'b> T<'a,'b> for S { const F: fn(&'b str) -> &'a str = |x| x; }
fn main() {}
//# const_impl_longer
trait T<'a> { const F: &'static str; fn g(&self) -> &'a str; }
impl<'a,'b> T<'a> for &'b str { const F: &'static str = ""; fn g(&self) -> &'a str { *self } }
fn main() {}
//# dyn_dyn
static S: &u8 = &1;
fn get<'a,'e>(_: &'a &'e u8, t: &'e str) -> &'a str { t }
fn main() { let g: Box<dyn for<'a,'b> Fn(&'a &'b u8, &'b str) -> &'a str> = Box::new(get); let h: Box<dyn for<'b> Fn(&'static &'static u8, &'b str) -> &'static str> = g; let r; { let s = String::from("gone gone gone"); r = h(&S, &s); } println!("{r}"); }
//# dyn_from_fn
static S: &u8 = &1;
fn get<'a,'e>(_: &'a &'e u8, t: &'e str) -> &'a str { t }
fn main() { let h: &dyn for<'b> Fn(&'static &'static u8, &'b str) -> &'static str = &get; let r; { let s = String::from("gone gone gone"); r = h(&S, &s); } println!("{r}"); }
//# dyn_from_ptr
static S: &u8 = &1;
fn get<'a,'e>(_: &'a &'e u8, t: &'e str) -> &'a str { t }
fn main() { let g: for<'a,'b> fn(&'a &'b u8, &'b str) -> &'a str = get; let h: &dyn for<'b> Fn(&'static &'static u8, &'b str) -> &'static str = &g; let r; { let s = String::from("gone gone gone"); r = h(&S, &s); } println!("{r}"); }
//# dyn_ref_dyn
static S: &u8 = &1;
fn get<'a,'e>(_: &'a &'e u8, t: &'e str) -> &'a str { t }
fn main() { let g: &dyn for<'a,'b> Fn(&'a &'b u8, &'b str) -> &'a str = &get; let h: &dyn for<'b> Fn(&'static &'static u8, &'b str) -> &'static str = &g; let r; { let s = String::from("gone gone gone"); r = h(&S, &s); } println!("{r}"); }
//# handle_send_out
use std::thread::ScopedJoinHandle;
fn main() { let mut o: Vec<ScopedJoinHandle<()>> = vec![]; { let v = vec![1]; std::thread::scope(|s| o.push(s.spawn(|| println!("{v:?}")))); } o.pop().unwrap().join().unwrap(); }
//# impl_wf_dyn
trait T { fn m<'a,'b>(&self, x: &'b str, y: Option<&'a &'static u8>) -> &'a str; }
struct S;
impl T for S { fn m<'a,'b>(&self, x: &'b str, _: Option<&'a &'b u8>) -> &'a str { x } }
fn main() { let d: Box<dyn T> = Box::new(S); let r: &'static str; { let s = String::from("gone gone gone"); r = d.m(&s, None); } println!("{r}"); }
//# impl_wf_lives_of_trait
trait T<'a,'b> { fn m(x: &'b str, y: Option<&'a &'static u8>) -> &'a str; }
struct S;
impl<'a,'b> T<'a,'b> for S { fn m(x: &'b str, _: Option<&'a &'b u8>) -> &'a str { x } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = S::m(&s, None); } println!("{r}"); }
//# impl_wf_only_impl
trait T { fn m<'a,'b>(x: &'b str, y: Option<&'a &'static u8>) -> &'a str; }
struct S;
impl T for S { fn m<'a,'b>(x: &'b str, _: Option<&'a &'b u8>) -> &'a str { x } }
fn main() {}
//# impl_wf_ret_only
trait T { fn m<'a,'b>(x: &'b str) -> (&'a str, Option<&'a &'a u8>); }
struct S;
impl T for S { fn m<'a,'b>(x: &'b str) -> (&'a str, Option<&'a &'b u8>) { (x, None) } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = S::m(&s).0; } println!("{r}"); }
//# impl_wf_self
trait T { fn m<'a,'b>(&'a self, x: &'b str, y: &'a &'static u8) -> &'a str; }
struct S;
impl T for S { fn m<'a,'b>(&'a self, x: &'b str, _: &'a &'b u8) -> &'a str { x } }
fn main() { static Q: S = S; static N: &u8 = &1; let r: &'static str; { let s = String::from("gone gone gone"); r = Q.m(&s, &N); } println!("{r}"); }
//# impl_wf_struct
struct W<'a,'b: 'a>(&'a u8, &'b u8);
trait T { fn m<'a,'b>(x: &'b str, y: Option<W<'a,'static>>) -> &'a str; }
struct S;
impl T for S { fn m<'a,'b>(x: &'b str, _: Option<W<'a,'b>>) -> &'a str { x } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone"); r = S::m(&s, None); } println!("{r}"); }
//# impl_wf_type
trait T { fn m<'a, X: std::fmt::Debug>(x: X, y: Option<&'a u8>) -> Box<dyn std::fmt::Debug + 'a>; }
struct S;
impl T for S { fn m<'a, X: std::fmt::Debug>(x: X, _: Option<&'a u8>) -> Box<dyn std::fmt::Debug + 'a> { Box::new(x) } }
fn main() { }
//# scope_env_shrink
use std::thread::Scope;
fn sh<'s,'e,'f>(s: &'s Scope<'s,'e>) -> &'s Scope<'s,'f> where 'e: 'f { s }
fn main() {}
//# scope_shrink
use std::thread::Scope;
fn sh<'t,'s: 't,'e>(s: &'s Scope<'s,'e>) -> &'t Scope<'t,'e> { s }
fn main() { std::thread::scope(|s| { let v = vec![1]; let t = sh(s); t.spawn(|| println!("{v:?}")); }); }
//# const_block
fn main() { let f: for<'b> fn(&'b str) -> &'static str = const { |x| x }; let r: &'static str; { let s = String::from("gone gone gone gone"); r = f(&s); } println!("{r}"); }
//# const_generic_t
struct S<T>(T);
impl<'a, T: std::fmt::Debug> S<(&'a u8, T)> { const F: fn(T) -> Box<dyn std::fmt::Debug + 'a> = |x| Box::new(x); }
fn main() { let r: Box<dyn std::fmt::Debug>; { let s = String::from("gone gone gone gone"); r = (S::<(&u8, _)>::F)(&s[..]); } println!("{r:?}"); }
//# const_local
fn main() { const F: for<'b> fn(&'b str) -> &'static str = |x| x; let r: &'static str; { let s = String::from("gone gone gone gone"); r = F(&s); } println!("{r}"); }
//# const_plain_3
const F: for<'b> fn(&'b str) -> &'static str = |x| x;
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = F(&s); } println!("{r}"); }
//# const_ref_static
use std::cell::Cell;
static F: fn(&Cell<&'static str>, &str) = |c, s| c.set(s);
fn main() { let c = Cell::new("a"); { let s = String::from("gone gone gone gone"); F(&c, &s); } println!("{}", c.get()); }
//# const_run_fn
fn id<'x>(x: &'x str) -> &'x str { x }
struct S<'a,'b>(&'a u8, &'b u8);
impl<'a,'b> S<'a,'b> { const F: fn(&'b str) -> &'a str = id; }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = (S::F)(&s); } println!("{r}"); }
//# const_run_inherent
struct S<'a,'b>(&'a u8, &'b u8);
impl<'a,'b> S<'a,'b> { const F: fn(&'b str) -> &'a str = |x| x; }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = (S::F)(&s); } println!("{r}"); }
//# const_run_trait
trait T<'a,'b> { const F: fn(&'b str) -> &'a str; }
struct S;
impl<'a,'b> T<'a,'b> for S { const F: fn(&'b str) -> &'a str = |x| x; }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = (<S as T>::F)(&s); } println!("{r}"); }
//# static_fn
fn id<'x>(x: &'x str) -> &'x str { x }
static F: for<'b> fn(&'b str) -> &'static str = id;
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = F(&s); } println!("{r}"); }
//# static_plain_3
static F: for<'b> fn(&'b str) -> &'static str = |x| x;
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = F(&s); } println!("{r}"); }
//# trait_method_as_value
trait T { fn m<'a,'b>(x: &'b str, y: Option<&'a &'static u8>) -> &'a str; }
struct S;
impl T for S { fn m<'a,'b>(x: &'b str, _: Option<&'a &'b u8>) -> &'a str { x } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = <S as T>::m(&s, None); } println!("{r}"); }
//# right-closure_in_const
struct A(u8); impl Drop for A { fn drop(&mut self) { println!("gone {}", self.0); } }
static F: fn(u8) -> u8 = |x| { let a = &A(x); println!("in"); a.0 };
static G: fn(u8) -> &'static [u8] = |_| &[1, 2];
fn main() { println!("{} {:?}", F(1), G(2)) }
//# right-impl
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; struct S<'a, T>(&'a T); trait Tr<'a> { const G: fn(&'a str) -> &'a str; const N: &'static str = "n"; const Z: Option<&'a str> = None; } impl<'a, T: Debug + 'a> S<'a, T> { const F: fn(&'a T) -> Box<dyn Debug + 'a> = |x| Box::new(x); const E: Option<&'a &'a T> = None; } impl<'a, T> Tr<'a> for S<'a, T> { const G: for<'b> fn(&'b str) -> &'b str = |x| x; const Z: Option<&'a str> = Some("z"); } fn f<'a>(n: &'a i32, s: &'a str) -> &'a str { println!("{:?} {:?}", S::<i32>::F(n), S::<i32>::E); println!("{} {:?}", <S<i32> as Tr>::N, <S<i32> as Tr<'a>>::Z); <S<'a, i32> as Tr<'a>>::G(s) } fn main() { let s = String::from("x"); println!("{}", f(&5, &s)); }
//# right-kept
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; fn id<'x>(x: &'x str) -> &'x str { x } fn main() { let s = String::from("q"); let f: &fn(&str) -> &str = &(id as fn(&str) -> &str); let t: &'static [fn(&str) -> &str] = &[id, id]; let n: &'static Option<&'static str> = &None; println!("{} {} {n:?}", f(&s), t[1](&s)); }
//# right-many
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; use std::sync::Mutex; struct A { n: &'static str, f: fn(&str) -> &str, l: &'static [&'static str] } fn id(x: &str) -> &str { x } static A1: A = A { n: "a", f: id, l: &["x", "y"] }; const L: &[A] = &[A { n: "b", f: |x| &x[1..], l: &[] }, A { n: "c", f: id, l: &["z"] }]; static M: Mutex<Vec<&str>> = Mutex::new(Vec::new()); const C: Cell<Option<&'static str>> = Cell::new(None); static T: &[(&str, fn(&[&str]) -> usize)] = &[("len", |a| a.len()), ("first", |a| a[0].len())]; const fn pick<'a>(a: &'a [u8], n: usize) -> &'a u8 { &a[n] } const P: &u8 = pick(&[1, 2, 3], 1); const W: [u8; 3] = { let mut a = [0; 3]; let mut i = 0; while i < 3 { let r = &mut a[i]; *r = i as u8; i += 1; } a }; fn main() { M.lock().unwrap().push("m"); println!("{:?} {} {} {:?}", A1.n, (A1.f)("hey"), (L[0].f)("hey"), A1.l); println!("{} {} {:?}", T[0].1(&["a"]), T[1].1(&["abc"]), M.lock().unwrap()); println!("{P} {W:?} {:?}", C.get()); }
//# right-q1
use std::cell::UnsafeCell;
struct R<T>(UnsafeCell<T>); unsafe impl<T> Sync for R<T> {}
impl<T> R<T> { const fn new(t: T) -> R<T> { R(UnsafeCell::new(t)) } }
static A: R<Option<fn(&'static u8)>> = R::new(None);
static B: R<Option<fn(&'static u8) -> u8>> = R::new(None);
static C: R<Option<extern "efiapi" fn(&'static u8)>> = R::new(None);
static D: R<Option<&'static u8>> = R::new(None);
static E: R<Option<u8>> = R::new(None);
fn main() {}
//# right-q2
use std::cell::Cell;
fn new<T>(t: T) -> Cell<T> { Cell::new(t) }
struct S { c: Cell<Option<fn(&'static u8)>> }
fn a() -> Cell<Option<fn(&'static u8)>> { new(None) }
fn b() -> S { S { c: a() } }
fn c() { let _x: Cell<Option<fn(&'static u8)>> = Cell::new(None); }
fn main() { a(); b(); c(); }
//# right-kept_in_constants
struct A(u8); impl Drop for A { fn drop(&mut self) {} }
const fn n(x: u8) -> A { A(x) }
const E: &[A] = &[n(1), n(2)];
const G: &A = &n(1);
const H: &[A; 1] = &[n(1)];
fn main() { println!("{} {} {}", E.len(), G.0, H[0].0) }
//# borrowed
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; const X: u8 = { let mut a = 1; let r = &a; a = 2; *r }; fn main() { println!("{}", X); }
//# cell
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; static F: fn(&Cell<&'static str>, &str) = |c, s| c.set(s); fn main() { let c = Cell::new("a"); { let s = String::from("gone gone gone gone");  F(&c, &s); } println!("{}", c.get()); }
//# closure_in_const
struct A(u8); impl Drop for A { fn drop(&mut self) { println!("gone {}", self.0); } }
static F: fn(u8) -> &'static A = |x| &A(x);
fn main() { println!("{}", F(1).0) }
//# const
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; const F: for<'b> fn(&'b str) -> &'static str = |x| x; fn main() { let c = Cell::new("a"); { let s = String::from("gone gone gone gone");  c.set(F(&s)); } println!("{}", c.get()); }
//# const_hole
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; static S: &u8 = &1; fn get<'a,'e>(_: &'a &'e u8, t: &'e str) -> &'a str { t } const G: for<'b> fn(&'static &'static u8, &'b str) -> &'static str = |a, b| get(a, b); fn main() { let c = Cell::new("a"); { let s = String::from("gone gone gone gone");  c.set(G(&S, &s)); } println!("{}", c.get()); }
//# escape
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; const X: &'static u8 = { let a = 1; &a }; fn main() { println!("{}", X); }
//# escape2
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; static X: &'static [String] = { let a = [String::new()]; &a }; fn main() { println!("{:?}", X); }
//# generic_3
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; struct S<T>(T); impl<'a, T: Debug> S<(&'a u8, T)> { const F: fn(T) -> Box<dyn Debug + 'a> = |x| Box::new(x); } fn f<T: Debug>(t: T) -> Box<dyn Debug + 'static> { S::<(&'static u8, T)>::F(t) } fn main() { let r; { let s = String::from("gone gone gone gone"); r = f(&s[..]); } println!("{:?}", r); }
//# impl
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; struct S<'a,'b>(&'a u8, &'b u8); impl<'a,'b> S<'a,'b> { const F: fn(&'b str) -> &'a str = |x| x; } fn f<'a,'b>(s: &'b str) -> &'a str { S::<'a,'b>::F(s) } fn main() { let c = Cell::new("a"); { let s = String::from("gone gone gone gone");  c.set(f(&s)); } println!("{}", c.get()); }
//# in_fn
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; fn main() { const F: for<'b> fn(&'b str) -> &'static str = |x| x; let c = Cell::new("a"); { let s = String::from("gone gone gone gone");  c.set(F(&s)); } println!("{}", c.get()); }
//# kept
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; fn main() { let c = Cell::new("a"); { let s = String::from("gone gone gone gone");  let f: &for<'b> fn(&'b str) -> &'static str = &((|x| x) as for<'b> fn(&'b str) -> &'static str); c.set(f(&s)); } println!("{}", c.get()); }
//# kept_alias
#![allow(warnings)] use std::cell::Cell;
struct S<'a,'b>(&'a u8, &'b u8); impl<'a,'b> S<'a,'b> { const F: fn(&'b str) -> &'b str = |x| x; }
fn g<'a, 'b>(s: &'b str) -> &'a str { let f: &'static fn(&'b str) -> &'a str = &S::<'b,'b>::F; f(s) }
fn main() { let c = Cell::new("a"); { let s = String::from("gone gone gone gone"); c.set(g(&s)); } println!("{}", c.get()); }
//# kept_const
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; fn id<'x>(x: &'x str) -> &'x str { x } static F: &[for<'b> fn(&'b str) -> &'static str] = &[id]; fn main() { let c = Cell::new("a"); { let s = String::from("gone gone gone gone");  c.set(F[0](&s)); } println!("{}", c.get()); }
//# kept_id
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; fn id<'x>(x: &'x str) -> &'x str { x } fn main() { let c = Cell::new("a"); { let s = String::from("gone gone gone gone");  let f: &for<'b> fn(&'b str) -> &'static str = &(id as for<'b> fn(&'b str) -> &'static str); c.set(f(&s)); } println!("{}", c.get()); }
//# kept_in_fn
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; fn id<'x>(x: &'x str) -> &'x str { x } struct H { f: for<'b> fn(&'b str) -> &'b str } const K: H = H { f: id }; fn g<'a, 'b>(s: &'b str) -> &'a str { let f: &'static fn(&'b str) -> &'a str = &(K.f as fn(&'b str) -> &'a str); f(s) } fn main() { let c = Cell::new("a"); { let s = String::from("gone gone gone gone");  c.set(g(&s)); } println!("{}", c.get()); }
//# kept_later
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; fn id<'x>(x: &'x str) -> &'x str { x } fn main() { let c = Cell::new("a"); { let s = String::from("gone gone gone gone");  let f: &for<'b> fn(&'b str) -> &'static str = &(id as for<'b> fn(&'b str) -> &'b str); c.set(f(&s)); } println!("{}", c.get()); }
//# kept_none
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; fn main() { let r: &'static Option<fn(&'static u8)>; fn g(_: &'static u8) {} r = &Some(g as fn(&'static u8)); let k: &Option<for<'b> fn(&'b u8)> = r; }
//# let_in_const
struct A(u8); impl Drop for A { fn drop(&mut self) {} }
const fn n(x: u8) -> A { A(x) }
const E: &A = { let r = &n(1); r };
fn main() { println!("{}", E.0) }
//# moved
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; struct N(u8); const X: (N, N) = { let a = N(1); (a, a) }; fn main() { println!("{}", X.0.0); }
//# static_id
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; fn id<'x>(x: &'x str) -> &'x str { x }  static F: for<'b> fn(&'b str) -> &'static str = id; fn main() { let c = Cell::new("a"); { let s = String::from("gone gone gone gone");  c.set(F(&s)); } println!("{}", c.get()); }
//# trait
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; trait T<'a,'b> { const F: fn(&'b str) -> &'a str; } struct S; impl<'a,'b> T<'a,'b> for S { const F: fn(&'b str) -> &'a str = |x| x; } fn f<'a,'b>(s: &'b str) -> &'a str { <S as T<'a,'b>>::F(s) } fn main() { let c = Cell::new("a"); { let s = String::from("gone gone gone gone");  c.set(f(&s)); } println!("{}", c.get()); }
//# trait_default
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; trait T<'a,'b> { const F: fn(&'b str) -> &'a str = |x| x; } struct S; impl<'a,'b> T<'a,'b> for S { } fn f<'a,'b>(s: &'b str) -> &'a str { <S as T<'a,'b>>::F(s) } fn main() { let c = Cell::new("a"); { let s = String::from("gone gone gone gone");  c.set(f(&s)); } println!("{}", c.get()); }
//# trait_other
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; trait T<'a,'b> { const F: fn(&'b str) -> &'a str; } struct S; impl<'a,'b> T<'a,'b> for S { const F: fn(&'b str) -> &'b str = |x| x; } fn f<'a,'b>(s: &'b str) -> &'a str { <S as T<'a,'b>>::F(s) } fn main() { let c = Cell::new("a"); { let s = String::from("gone gone gone gone");  c.set(f(&s)); } println!("{}", c.get()); }
//# trait_type_3
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; trait T { type O; const F: fn(&u8) -> Self::O; } struct S; impl T for S { type O = &'static u8; const F: fn(&u8) -> &'static u8 = |x| x; } fn main() { println!("{:?}", S::F(&1)); }
//# type
#![allow(warnings)] use std::cell::Cell; use std::fmt::Debug; struct S<'a>(&'a u8); impl<'a> S<'a> { const N: Option<&'static &'a u8> = None; } fn main() { println!("{:?}", S::N); }
//# const_block_let
const F: fn(&str) -> &'static str = { let g: fn(&str) -> &str = |x| x; g };
fn main() {}
//# const_call_ref
const fn f<'a>(x: &'a [u32; 2]) -> &'a [u32] { x }
const R: &[u32] = f(&{ let a = [1, 2]; a });
fn main() {}
//# const_dyn
use std::cell::Cell;
const F: &dyn Fn(&Cell<&'static str>, &str) = &|c, s| c.set(s);
fn main() { let c = Cell::new("a"); { let s = String::from("gone gone gone gone"); F(&c, &s); } println!("{}", c.get()); }
//# const_dyn_box
static F: &(dyn for<'a> Fn(&'a str) -> &'static str + Sync) = &|c| c;
fn main() { let r; { let s = String::from("gone gone gone gone"); r = F(&s); } println!("{}", r); }
//# const_generic_static
struct S<T>(T);
trait Mk<T: 'static> { fn g() -> fn(T) -> Box<dyn std::any::Any>; }
impl<T> S<T> { const F: fn(T) -> Box<dyn std::fmt::Debug> where T: std::fmt::Debug = |x| Box::new(x); }
fn main() {}
//# const_generic_static2
use std::fmt::Debug;
struct S<T>(T);
impl<T: Debug> S<T> { const F: fn(T) -> Box<dyn Debug> = |x| Box::new(x); }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = S::<&str>::F(&s); } println!("{r:?}"); }
//# const_if_ref
const R: &[u32] = if true { let x = [1, 2]; &x } else { &[] };
fn main() {}
//# const_impl_exists_use
struct S<'a,'b>(&'a &'b u8);
impl<'a,'b> S<'a,'b> { const F: fn(&'b str) -> &'a str = |x| x; }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = S::F(&s); } println!("{r}"); }
//# const_impl_exists_use2
struct S<'a,'b>(&'a &'b u8);
impl<'a,'b> S<'a,'b> { const F: fn(&'b str) -> &'a str = |x| x; }
fn main() { let f = S::<'static, '_>::F; let r: &'static str; { let s = String::from("gone gone gone gone"); r = f(&s); } println!("{r}"); }
//# const_impl_trait_exists
trait T<'a,'b> { const F: fn(&'b str) -> &'a str; }
impl<'a,'b> T<'a,'b> for &'a &'b u8 { const F: fn(&'b str) -> &'a str = |x| x; }
fn go<'a,'b,X: T<'a,'b>>(x: &'b str) -> &'a str { X::F(x) }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = go::<&&u8>(&s); } println!("{r}"); }
//# const_inline_generic
fn f<'a,'b>(x: &'b str, _: &'a u8) -> &'a str { let g: fn(&'b str) -> &'a str = const { |x| x }; g(x) }
fn main() { let r; let u = 1; { let s = String::from("gone gone gone gone"); r = f(&s, &u); } println!("{}", r); }
//# const_kept_ref
fn go() -> &'static dyn Fn(&str) -> &'static str { &|x| x }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = go()(&s); } println!("{}", r); }
//# const_local_ref
const R: &u32 = { let x = 5; &x };
fn main() {}
//# right-const_local_ref2
static R: &&u32 = { let x = 5; let y = &x; &&5 };
fn main() {}
//# const_local_ref3
static R: &&u32 = { let x = 5; &&x };
fn main() { println!("{}", R); }
//# const_local_ref4
struct W<'a>(&'a u32);
const R: W = { let x = [5u32; 4]; W(&x[1]) };
fn main() { println!("{}", R.0); }
//# const_match
const F: fn(&str) -> &'static str = match 1 { 1 => |x: &str| -> &str { x }, _ => |x| "a" };
fn main() {}
//# const_mutref_static
static R: &std::cell::Cell<u32> = &std::cell::Cell::new(1);
fn main() {}
//# const_opt
static T: Option<fn(&str) -> &'static str> = Some(|x| x);
fn main() { let r; { let s = String::from("gone gone gone gone"); r = T.unwrap()(&s); } println!("{}", r); }
//# const_struct
struct V { f: fn(&str) -> &'static str, n: u8 }
const T: &[V] = &[V { f: |x| x, n: 1 }];
fn main() { let r; { let s = String::from("gone gone gone gone"); r = (T[0].f)(&s); } println!("{}", r); }
//# const_struct_named
fn id<'a>(x: &'a str) -> &'a str { x }
struct V { f: fn(&str) -> &'static str }
static T: [V; 1] = [V { f: id }];
fn main() { let r; { let s = String::from("gone gone gone gone"); r = (T[0].f)(&s); } println!("{}", r); }
//# const_trait_default
trait X<'a,'b> { const F: fn(&'b str) -> &'a str = |x| x; }
impl X<'_,'_> for u8 {}
fn main() {}
//# const_trait_default_T
use std::fmt::Debug;
trait X: Debug + Sized { const F: fn(Self) -> Box<dyn Debug> = |x| Box::new(x); }
impl X for &str {}
fn main() { let r; { let s = String::from("gone gone gone gone"); r = <&str as X>::F(&s); } println!("{r:?}"); }
//# const_via_const
const A: fn(&str) -> &str = |x| x;
const B: fn(&str) -> &'static str = A;
fn main() { let r; { let s = String::from("gone gone gone gone"); r = B(&s); } println!("{}", r); }
//# const_via_fn
const fn mk<'a>(f: fn(&'a str) -> &'a str) -> fn(&'a str) -> &'a str { f }
const B: fn(&str) -> &'static str = mk(|x| x);
fn main() { let r; { let s = String::from("gone gone gone gone"); r = B(&s); } println!("{}", r); }
//# oncelock_static
use std::sync::OnceLock;
static O: OnceLock<fn(&str) -> &'static str> = OnceLock::new();
fn main() { O.set(|x| x); let r; { let s = String::from("gone gone gone gone"); r = O.get().unwrap()(&s); } println!("{}", r); }
//# proj_impl_self
trait Tr { type O; } impl<T> Tr for T { type O = u8; }
trait G<'a,'b> { fn g(x: &'b str) -> &'a str; }
struct S<T>(T);
impl<'a,'b,T> G<'a,'b> for S<(T, <&'a &'b T as Tr>::O)> { fn g(x: &'b str) -> &'a str { x } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = <S<(u8,u8)> as G>::g(&s); } println!("{r}"); }
//# proj_implied
trait Tr<X> { type O; } impl<T, X> Tr<X> for T { type O = (); }
fn f<'a, 'b, T: Tr<&'a &'b u8>>(x: &'b str, _: T::O) -> &'a str { x }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = f::<u8>(&s, ()); } println!("{r}"); }
//# proj_implied2
trait Tr<X> { type O; } impl<T, X> Tr<X> for T { type O = (); }
fn f<'a, 'b, T>(x: &'b str, _: <T as Tr<&'a &'b u8>>::O) -> &'a str { x }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = f::<u8>(&s, ()); } println!("{r}"); }
//# proj_implied_ret
trait Tr { type O: Default; } impl<T> Tr for T { type O = (); }
fn f<'a, 'b, T: Default>(x: &'b str) -> (&'a str, <&'a &'b T as Tr>::O) { (x, Default::default()) }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = f::<u8>(&s).0; } println!("{r}"); }
//# static_inside_method
struct S; impl S { fn f(x: &str) -> &'static str { static G: fn(&str) -> &'static str = |x| x; G(x) } }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = S::f(&s); } println!("{}", r); }
//# thread_local_const_fn
thread_local! { static F: fn(&str) -> &'static str = const { |x| x }; }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = F.with(|f| f(&s)); } println!("{}", r); }
//# thread_local_fn
thread_local! { static F: fn(&str) -> &'static str = |x| x; }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = F.with(|f| f(&s)); } println!("{}", r); }
//# closure_ret_implied
fn main() { let g = |t| -> (&str, Option<&&u8>) { (t, None) }; let r: &'static str; { let s = String::from("gone gone gone gone"); r = g(&s).0; } println!("{r}"); }
//# env_borrow
fn go<'e, F: for<'a> FnOnce(&'a &'e u8, &'a str) -> &'e str>(f: F, u: &'e u8) -> &'e str { let s = String::from("gone gone gone"); f(&u, &s) }
fn main() { let x = 1; println!("{}", go(|_, b| b, &x)); }
//# hr_generic_fact
fn go<'x, F: for<'a> Fn(&'a &'x u8, &'a str) -> &'x str>(f: F) -> &'x str { static U: u8 = 1; let u: &'x u8 = &U; let s = String::from("gone gone gone gone"); f(&u, &s) }
fn main() { println!("{}", go(|_, s| s)); }
//# hr_generic_fact2
fn go<'x, F: for<'a> Fn(&'a &'x u8) -> &'x &'x u8>(f: F, u: &'x u8) -> &'x &'x u8 { f(&u) }
fn main() { println!("{}", go(|s| s, &1)); }
//# impl_T_static
use std::any::Any;
trait T { fn m<X: std::fmt::Debug>(x: X) -> Box<dyn std::fmt::Debug>; }
struct S; impl T for S { fn m<X: std::fmt::Debug + 'static>(x: X) -> Box<dyn std::fmt::Debug> { Box::new(x) } }
fn main() {}
//# impl_ret_more
trait T { fn m<'a,'b>(x: &'b str) -> (&'a str, Option<&'a &'static u8>); }
struct S; impl T for S { fn m<'a,'b>(x: &'b str) -> (&'a str, Option<&'a &'b u8>) { (x, None) } }
fn main() {}
//# impl_self_lives
trait T<'a> { fn m(&self) -> &'a str; }
struct S(String); impl<'a> T<'a> for S { fn m(&self) -> &'a str { &self.0 } }
fn main() {}
//# impl_self_ref_more
trait T<'a> { fn m(&self) -> &'a str; }
struct S(String); impl<'a> T<'a> for S { fn m(&'a self) -> &'a str { &self.0 } }
fn main() {}
//# impl_type_T
trait T { type O<'a>; fn m<'a>(x: &'a u8) -> Self::O<'a>; }
struct S<X>(X); impl<X> T for S<X> { type O<'a> = &'a X; fn m<'a>(x: &'a u8) -> &'a X { loop {} } }
fn main() {}
//# impl_where_more
trait T { fn m<'a,'b>(x: &'b str) -> &'a str; }
struct S; impl T for S { fn m<'a,'b: 'a>(x: &'b str) -> &'a str { x } }
fn main() {}
//# less_env_short
fn go<'e, F: for<'a> FnOnce(&'a &'e u8) -> &'a str>(f: F, e: &'e u8) -> usize { f(&e).len() }
static E: u8 = 1;
fn hold<'e, F: for<'a> Fn(&'a &'e u8) -> &'a str>(f: F, e: &'e u8) -> impl Fn() -> usize + use<'e, F> { move || f(&e).len() }
fn main() { let h; { let s = String::from("x"); let k: &str = &s; h = hold(move |_: &&u8| k, &E); } println!("{}", h()); }
//# less_ret
fn go<'e, F: for<'a> FnOnce(&'a &'e u8) -> &'a str>(f: F, e: &'e u8) -> usize { f(&e).len() }
fn main() { let e = 1; let r = { let s = String::from("x"); let k: &str = &s; let f = |_: &&u8| -> &str { k }; f }; go(r, &e); }
//# less_static
fn go<'e, F: for<'a> FnOnce(&'a &'e u8) + 'static>(f: F) {}
fn main() { let s = String::new(); let r = &s; go(|_| { r.len(); }); }
//# less_swap
fn go<'e, T, F: for<'a> FnOnce(&'a &'e u8) -> &'a T>(f: F, e: &'e u8, t: T) {}
fn f<'x,'y>(a: &'x str, y: &'y u8) -> &'y str { let mut out: &'y str = ""; go(|_| { out = a; &0u8 }, y, 1u8); out }
fn main() {}
//# less_two
fn go<'e, F: for<'a> FnOnce(&'a &'e u8, &'e u8) -> &'e str>(f: F, e: &'e u8) -> &'e str { f(&e, e) }
fn f<'x,'y>(a: &'x str, y: &'y u8) -> &'y str { go(|_, _| a, y) }
fn main() {}
//# ptr_dyn
static S: &u8 = &1;
fn get<'a,'e>(_: &'a &'e u8, t: &'e str) -> &'a str { t }
fn main() { let b: Box<dyn for<'b> Fn(&'static &'static u8, &'b str) -> &'static str> = Box::new(get); let r; { let s = String::from("gone gone gone gone"); r = b(&S, &s); } println!("{r}"); }
//# ptr_generic_trait
static S: &u8 = &1;
fn get<'a,'e>(_: &'a &'e u8, t: &'e str) -> &'a str { t }
fn go<F: for<'b> Fn(&'static &'static u8, &'b str) -> &'static str>(f: F) -> &'static str { let s = String::from("gone gone gone gone"); f(&S, &s) }
fn main() { println!("{}", go(get)); }
//# ptr_ret_only2
fn get<'a,'e>(t: &'e str) -> (&'a str, Option<&'a &'e u8>) { (t, None) }
fn main() { let g: for<'a,'b> fn(&'b str) -> (&'a str, Option<&'a &'b u8>) = get; let r: &'static str; { let s = String::from("gone gone gone gone"); r = g(&s).0; } println!("{r}"); }
//# supertrait_sup
trait A: 'static { fn a(self: Box<Self>) -> Box<dyn std::any::Any>; }
impl<'x> A for &'x str { fn a(self: Box<Self>) -> Box<dyn std::any::Any> { loop {} } }
fn main() {}
//# user_trait_hr
trait F2<A> { type O; fn c(&self, a: A) -> Self::O; }
struct G; impl<'a,'b> F2<(&'a &'b u8, &'b str)> for G { type O = &'a str; fn c(&self, a: (&'a &'b u8, &'b str)) -> &'a str { a.1 } }
static S: &u8 = &1;
fn go<X: for<'b> F2<(&'static &'static u8, &'b str), O = &'static str>>(f: X) -> &'static str { let s = String::from("gone gone gone gone"); f.c((&S, &s)) }
fn main() { println!("{}", go(G)); }
//# right-as_ref_ptr
fn f<'a>(x: *const &'a str) -> Option<&'static &'a str> { unsafe { x.as_ref() } }
fn main() {}
//# component_long
use std::path::*; fn main() { let c; { let p = PathBuf::from("/a/b"); c = p.components().next_back(); } println!("{c:?}"); }
//# component_long2
use std::path::*; fn main() { let c; { let p = PathBuf::from("/a/b"); c = p.components().next_back().unwrap().as_os_str(); } println!("{c:?}"); }
//# hook_take
fn main() { let s = String::from("a"); std::panic::set_hook(Box::new(|_| println!("{s}"))); }
//# right-leak_t
fn f<'a>(x: &'a str) -> &'static mut [&'a str] { vec![x].leak() }
fn main() {}
//# race_arc_getmut
use std::sync::Arc; fn main() { let mut a = Arc::new(1); let b = a.clone(); *a = 2; }
//# race_btree_iter
use std::{cell::Cell, collections::*}; fn main() { let mut m = BTreeMap::new(); m.insert(1, Cell::new(1)); let i = m.iter(); std::thread::scope(|s| { s.spawn(move || { for x in i { x.1.set(1); } }); }); }
//# race_cell_static
use std::cell::Cell; struct S(Cell<u32>); static X: S = S(Cell::new(1));
fn main() {}
//# race_channel
use std::rc::Rc; fn main() { let (t, r) = std::sync::mpsc::channel(); std::thread::spawn(move || t.send(Rc::new(1))); r.recv(); }
//# race_chunks
use std::cell::Cell; fn main() { let v = vec![Cell::new(1)]; let i = v.chunks(1); std::thread::scope(|s| { s.spawn(move || { for x in i { x[0].set(1); } }); }); }
//# race_condvar_guard
use std::sync::*; fn main() { let (m, c) = (Mutex::new(vec![1]), Condvar::new()); let g = m.lock().unwrap(); let r = &g[0]; let g = c.wait(g).unwrap(); println!("{r}"); }
//# race_cycle_generic
use std::{rc::Rc, sync::Arc};
struct A<T>(Option<Arc<B<T>>>, u8); struct B<T>(Option<Arc<A<T>>>, T);
fn send<T: Send>(_: T) {} fn main() { send(A::<Rc<u8>>(None, 1)); }
//# race_cycle_order
use std::{cell::Cell, sync::Arc};
struct A(Option<Arc<B>>, Option<Arc<C>>); struct B(Option<Arc<A>>); struct C(Option<Arc<A>>, Cell<u8>);
fn send<T: Send>(_: T) {} fn main() { send((B(None), 1)); }
//# race_cycle_order2
use std::{cell::Cell, sync::Arc};
struct A(Option<Arc<B>>, Option<Arc<C>>); struct B(Option<Arc<A>>); struct C(Option<Arc<A>>, Cell<u8>);
fn send<T: Send>(_: T) {} fn main() { send((Some(B(None)), Some(A(None, None)))); }
//# race_drain
use std::rc::Rc; fn main() { let mut v = vec![Rc::new(1)]; let i = v.drain(..); std::thread::scope(|s| { s.spawn(move || { for x in i { x.clone(); } }); }); }
//# race_dyn
use std::cell::Cell; fn main() { let c = Cell::new(1); let d: &dyn Fn() = &|| c.set(2); std::thread::scope(|s| { s.spawn(|| d()); d(); }); }
//# race_generic
fn go<T>(t: T) { std::thread::scope(|s| { s.spawn(move || { let _x = &t; }); }); }
fn main() {}
//# race_handle
use std::rc::Rc; fn main() { let h = std::thread::spawn(|| Rc::new(1)); h.join(); }
//# race_hashmap_iter
use std::{cell::Cell, collections::*}; fn main() { let mut m = HashMap::new(); m.insert(1, Cell::new(1)); let i = m.values(); std::thread::scope(|s| { s.spawn(move || { for x in i { x.set(1); } }); }); }
//# race_iter
use std::rc::Rc; fn main() { let v = vec![Rc::new(1)]; let i = v.iter(); std::thread::scope(|s| { s.spawn(move || { for x in i { x.clone(); } }); }); }
//# race_itermut
use std::cell::Cell; fn main() { let c = Cell::new(1); let mut v = vec![&c]; let i = v.iter_mut(); std::thread::scope(|s| { s.spawn(move || { for x in i { x.set(1); } }); }); }
//# race_mutex_intoinner
use std::sync::*; fn main() { let m = Mutex::new(vec![1]); let g = m.lock().unwrap(); let v = m.into_inner(); println!("{}", g[0]); }
//# race_mutex_static_rc
use std::{rc::Rc, sync::Mutex}; static X: Mutex<Option<Rc<u32>>> = Mutex::new(None);
fn main() {}
//# race_oncelock_cell
use std::{cell::Cell, sync::OnceLock}; static X: OnceLock<Cell<u32>> = OnceLock::new();
fn main() {}
//# race_phantom
use std::marker::PhantomData; fn send<T: Send>(_: T) {} struct P(PhantomData<*const u8>); fn main() { send(P(PhantomData)); }
//# race_refcell_ref
use std::cell::RefCell; fn main() { let r = RefCell::new(1); let b = r.borrow_mut(); std::thread::scope(|s| { s.spawn(move || { drop(b); }); }); }
//# right-race_rw_guard_ref
use std::sync::*; fn main() { let m = RwLock::new(vec![1]); let r = &m.read().unwrap()[0]; m.write().unwrap().push(1); println!("{r}"); }
//# race_rw_upgrade
use std::sync::*; fn main() { let m = RwLock::new(vec![1]); let g = m.read().unwrap(); g.push(1); }
//# race_rwlock_static_cell
use std::{cell::Cell, sync::RwLock}; static X: RwLock<Cell<u32>> = RwLock::new(Cell::new(1));
fn main() {}
//# race_vec_into
use std::rc::Rc; fn main() { let i = vec![Rc::new(1)].into_iter(); std::thread::spawn(move || { for x in i { x.clone(); } }); }
//# race_vecdeque
use std::{cell::Cell, collections::*}; fn main() { let mut m = VecDeque::new(); m.push_back(Cell::new(1)); let i = m.iter(); std::thread::scope(|s| { s.spawn(move || { for x in i { x.set(1); } }); }); }
//# race_weak
use std::{cell::Cell, sync::{Arc, Weak}}; fn main() { let a = Arc::new(Cell::new(1)); let w = Arc::downgrade(&a); std::thread::spawn(move || { w.upgrade(); }); }
//# scope_env_local
fn main() { let mut v: Vec<&u32> = vec![]; std::thread::scope(|s| { let x = 1; s.spawn(|| { v.push(&x); }); }); }
//# scope_join_local
fn main() { let r = std::thread::scope(|s| { let x = 5; let h = s.spawn(|| &x); *h.join().unwrap() }); }
//# scope_result_local
fn main() { let r = std::thread::scope(|s| { let x = 5; s.spawn(move || &x).join().unwrap() }); }
//# scope_store
use std::{cell::RefCell, thread::*}; fn main() { let c: RefCell<Option<&Scope>> = RefCell::new(None); scope(|s| { *c.borrow_mut() = Some(s); }); c.borrow().unwrap().spawn(|| 1); }
//# thread_local_out
use std::cell::RefCell; thread_local! { static A: RefCell<String> = RefCell::new(String::new()); } fn main() { let r = A.with(|a| a); }
//# thread_local_send
use std::cell::Cell; thread_local! { static A: Cell<u32> = Cell::new(1); } fn main() { A.with(|a| std::thread::scope(|s| { s.spawn(|| a.set(1)); })); }
//# assocT
trait P { type T; } struct A<'x>(&'x u8); impl<'x> P for A<'x> { type T = u8; }
fn f<'a, X: P>(x: X::T, _: &'a X) -> Box<dyn std::any::Any> where X::T: 'static { Box::new(x) }
fn g<X: P>(x: X::T) -> Box<dyn std::any::Any> { Box::new(x) }
fn main() {}
//# assocT2
trait P { type T: std::fmt::Debug; } struct A<'x>(&'x u8); impl<'x> P for A<'x> { type T = &'x str; }
fn g<'a, X: P + 'a>(x: X::T, k: Option<&'a u8>) -> Box<dyn std::fmt::Debug + 'a> { Box::new(x) }
fn main() { let r; { let s = String::from("gone gone gone"); r = g::<A>(&s, None); } println!("{r:?}"); }
//# assocT3
trait P<Y> { type T: std::fmt::Debug; } struct A; impl<Y: std::fmt::Debug> P<Y> for A { type T = Y; }
fn g<X: P<Y> + 'static, Y>(x: X::T) -> Box<dyn std::fmt::Debug> { Box::new(x) }
fn main() { let r; { let s = String::from("gone gone gone"); r = g::<A, &str>(&s); } println!("{r:?}"); }
//# out1
fn f<'a, T>(x: T) -> Box<dyn std::fmt::Debug + 'a> where T: std::fmt::Debug + Id, T::X: Sized, Option<&'a T>: Sized { Box::new(x) }
trait Id { type X; } impl<T> Id for T { type X = T; }
fn main() {}
//# prj1
trait Tr<X> { type O; } impl<T, X> Tr<X> for T { type O = (); }
struct S<T>(T);
impl<'a, 'b, T: Tr<&'a &'b u8>> S<T> { fn f(x: &'b str, _: T::O) -> &'a str { x } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = S::<u8>::f(&s, ()); } println!("{r}"); }
//# prj2
trait Tr<X> { type O: Default; } impl<T, X> Tr<X> for T { type O = (); }
fn f<'a, 'b, T: Tr<&'a &'b u8>>(x: &'b str) -> (&'a str, T::O) { (x, Default::default()) }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = f::<u8>(&s).0; } println!("{r}"); }
//# prj3
trait Tr<X> { }  impl<T, X> Tr<X> for T { }
fn f<'a, 'b, T: Tr<&'a &'b u8>>(x: &'b str, t: T) -> &'a str { x }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = f(&s, 1u8); } println!("{r}"); }
//# prj4
fn f<'a, 'b, I: Iterator<Item = &'a &'b u8>>(x: &'b str, t: I) -> &'a str { x }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = f(&s, None.into_iter()); } println!("{r}"); }
//# prj5
trait Tr<X> { type O; } impl<T, X> Tr<X> for T { type O = (); }
trait G<'a,'b> { fn g<T: Tr<&'a &'b u8>>(x: &'b str, _: T::O) -> &'a str; }
struct Z; impl<'a,'b> G<'a,'b> for Z { fn g<T: Tr<&'a &'b u8>>(x: &'b str, _: T::O) -> &'a str { x } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = <Z as G>::g::<u8>(&s, ()); } println!("{r}"); }
//# prj6
trait Tr<X> { type O; } impl<T, X> Tr<X> for T { type O = (); }
trait G<'a,'b, T: Tr<&'a &'b u8>> { fn g(x: &'b str, _: T::O) -> &'a str; }
struct Z; impl<'a,'b, T: Tr<&'a &'b u8>> G<'a,'b,T> for Z { fn g(x: &'b str, _: T::O) -> &'a str { x } }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = <Z as G<'_,'_,u8>>::g(&s, ()); } println!("{r}"); }
//# prj7
trait Tr<'a, 'b> { type O; } impl<'a, 'b, T> Tr<'a, 'b> for T { type O = (); }
struct W<'a, 'b: 'a>(&'a &'b u8);
trait Of { type O; } impl<T> Of for T { type O = (); }
fn f<'a, 'b, T>(x: &'b str, _: Option<<(W<'a, 'b>, T) as Of>::O>) -> &'a str { x }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = f::<u8>(&s, None); } println!("{r}"); }
//# prj8
trait Of<T> { type O; } impl<S, T> Of<T> for S { type O = (); }
fn f<'a, 'b, T: Of<u8>>(x: &'b str, _: <T as Of<u8>>::O, _: Option<<T as Of<&'a &'b u8>>::O>) -> &'a str where T: Of<&'a &'b u8> { x }
fn main() { let r: &'static str; { let s = String::from("gone gone gone gone"); r = f::<u8>(&s, (), None); } println!("{r}"); }
//# st1
use std::thread::*; fn main() { let mut o: Option<&'static Scope> = None; scope(|s: &'static Scope| { o = Some(s); }); let s = String::from("gone gone gone"); o.unwrap().spawn(|| println!("{s}")); }
//# st2
use std::thread::*; fn main() { let mut o: Option<&'static u8> = None; let mut f = |s: &'static u8| { o = Some(s); }; { let x = 3; f(&x); } println!("{o:?}"); }
//# st3
fn go<F: for<'a> FnMut(&'a String)>(mut f: F) { let s = String::from("gone gone gone gone"); f(&s) }
fn main() { let mut o: Option<&'static String> = None; go(|s: &'static String| o = Some(s)); println!("{o:?}"); }
//# st4
fn go(f: &mut dyn FnMut(&String)) { let s = String::from("gone gone gone gone"); f(&s) }
fn main() { let mut o: Option<&'static String> = None; go(&mut |s: &'static String| o = Some(s)); println!("{o:?}"); }
//# st5
fn go<F: for<'a> FnMut(&'a String)>(mut f: F) { let s = String::from("gone gone gone gone"); f(&s) }
fn st(s: &'static String) { let h = std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(50)); println!("{s}") }); }
fn main() { go(|s: &'static String| { st(s) }); }
//# ok_assoc
use std::fmt::Debug;
trait Named { const NAME: &'static str; const ALL: &'static [&'static str] = &[Self::NAME, "other"]; const MK: fn() -> Box<dyn Debug> = || Box::new(1); }
struct A; struct B<'a, T>(&'a T);
impl Named for A { const NAME: &'static str = "A"; }
impl<'a, T: Debug> Named for B<'a, T> { const NAME: &'static str = "B"; const MK: fn() -> Box<dyn Debug> = || Box::new("bee"); }
impl<'a, T> B<'a, T> { const NONE: Option<&'a T> = None; const GET: fn(&Self) -> &'a T = |s| s.0; const PAIR: (Option<&'a T>, &'static str) = (Self::NONE, "p"); }
trait Vt { fn go(&self) -> usize; const V: &'static Tab<Self> where Self: Sized + 'static = &Tab { f: |s| s.go() }; }
struct Tab<T> { f: fn(&T) -> usize }
impl Vt for u8 { fn go(&self) -> usize { *self as usize } }
fn all<T: Named>() { println!("{} {:?} {:?}", T::NAME, T::ALL, (T::MK)()); }
fn main() { all::<A>(); all::<B<u8>>(); let x = 3; let r; { let b = B(&x); r = B::GET(&b); } println!("{r} {:?} {}", B::<u8>::PAIR, (u8::V.f)(&9)); }
//# right-ok_closure_fnmut_ret
fn main() { let mut v = vec![1, 2, 3]; let mut f = || { v.push(4); v.len() }; println!("{} {}", f(), f()); let s = String::from("abc"); let g = || &s[1..]; println!("{} {}", g(), g()); let h = move || s.clone(); println!("{}{}", h(), h()); let mut c = 0; let mut inc = || { c += 1; &c as *const _ }; inc(); println!("{c}"); }
//# right-ok_const_dyn
use std::fmt::Display; const D: &[&(dyn Display + Sync)] = &[&1, &"a", &'c']; static E: &(dyn Fn(u32) -> u32 + Sync) = &|x| x + 1; const S: &dyn Fn(&str) -> &str = &|x| x; fn main() { for d in D { print!("{d} "); } println!("{} {}", E(1), S("z")); }
//# right-ok_const_match
#[derive(Debug, Clone, Copy)] struct Cfg<'a> { n: &'a str, v: Option<&'a [u8]> } impl<'a> Cfg<'a> { const NEW: Cfg<'a> = Cfg { n: "", v: None }; const fn name(mut self, n: &'a str) -> Self { self.n = n; self } const fn v(self, v: &'a [u8]) -> Self { Cfg { v: Some(v), ..self } } } const G: Cfg = Cfg::NEW.name("g").v(&[1, 2]); fn main() { let s = String::from("loc"); println!("{G:?} {:?}", Cfg::NEW.name(&s)); }
//# right-ok_const_ref_generic
trait Z: Sized + 'static { const E: &'static [Self]; }
impl Z for u8 { const E: &'static [u8] = &[1, 2]; }
impl<T: Z> Z for Option<T> { const E: &'static [Self] = &[None]; }
struct S<T>(T); impl<T: Copy> S<T> { const N: usize = std::mem::size_of::<T>() * 2; const EMPTY: &'static [u8] = &[0; 3]; const V: Vec<T> = Vec::new(); }
fn main() { println!("{} {} {} {} {}", u8::E.len(), <Option<u8>>::E.len(), S::<&str>::N, S::<&str>::EMPTY.len(), S::<&str>::V.len()); }
//# right-ok_fnptr_field_generic
struct H<S> { f: fn(&mut S, &[u8]) -> Result<usize, &'static str> } impl<S: Default> H<S> { const DEF: Self = H { f: |_, b| Ok(b.len()) }; const TWO: [Self; 2] = [Self::DEF, H { f: |_, _| Err("no") }]; } fn main() { let mut s = 0u8; println!("{:?} {:?}", (H::<u8>::TWO[0].f)(&mut s, b"ab"), (H::<u8>::TWO[1].f)(&mut s, b"ab")); }
//# right-ok_hr
fn each<'x, F>(v: &'x [String], mut f: F) where F: for<'a> FnMut(&'a mut Vec<&'x str>, &'x str) -> Option<&'a mut Vec<&'x str>> { let mut o = vec![]; for s in v { if let Some(o) = f(&mut o, s) { o.push("|"); } } println!("{o:?}"); }
fn comp<A, B, C>(f: impl Fn(A) -> B, g: impl Fn(B) -> C) -> impl Fn(A) -> C { move |x| g(f(x)) }
fn main() { let v = vec!["a".to_string(), "b".into()]; each(&v, |o, s| { o.push(s); if s == "a" { Some(o) } else { None } }); println!("{}", comp(|x: &str| x.len(), |n| n * 2)("abc")); let mut fs: Vec<Box<dyn for<'a> Fn(&'a str) -> &'a str>> = vec![Box::new(str::trim), Box::new(|s| &s[1..])]; fs.push(Box::new(|s| s)); println!("{:?}", fs.iter().fold(" xyz ", |s, f| f(s))); }
//# right-ok_iface
trait View { fn draw<'a>(&self, b: &'a mut Vec<String>) -> &'a mut Vec<String>; }
struct T(String); impl View for T { fn draw<'a>(&self, b: &'a mut Vec<String>) -> &'a mut Vec<String> { b.push(self.0.clone()); b } }
trait Lend { type I<'a> where Self: 'a; fn next<'a>(&'a mut self) -> Option<Self::I<'a>>; }
struct W<'s> { b: &'s mut [u8], at: usize }
impl<'s> Lend for W<'s> { type I<'a> = &'a mut [u8] where Self: 'a; fn next<'a>(&'a mut self) -> Option<&'a mut [u8]> { let a = self.at; self.at += 1; self.b.get_mut(a..a + 2) } }
fn main() { let mut b = vec![]; let v: Vec<Box<dyn View>> = vec![Box::new(T("a".into()))]; for x in &v { x.draw(&mut b).push("z".into()); } println!("{b:?}");
 let mut a = [1, 2, 3]; let mut w = W { b: &mut a, at: 0 }; while let Some(x) = w.next() { x[1] += x[0]; } println!("{a:?}"); }
//# right-ok_parse_table
type P<'a> = fn(&'a str) -> Option<(&'a str, &'a str)>;
struct Rule<'a> { name: &'a str, p: P<'a> }
fn digits(s: &str) -> Option<(&str, &str)> { let n = s.bytes().take_while(u8::is_ascii_digit).count(); (n > 0).then(|| s.split_at(n)) }
static RULES: &[Rule<'static>] = &[Rule { name: "d", p: digits }];
const fn rules<'a>() -> [Rule<'a>; 1] { [Rule { name: "x", p: digits }] }
fn main() { println!("{:?} {}", (RULES[0].p)("12ab"), RULES[0].name); let s = String::from("77z"); let r = rules(); println!("{:?}{}", (r[0].p)(&s), r[0].name); }
//# right-ok_static_self
struct Tree { kids: &'static [&'static Tree], n: u32 } static ROOT: Tree = Tree { kids: &[&LEAF, &Tree { kids: &[], n: 9 }], n: 1 }; static LEAF: Tree = Tree { kids: &[], n: 2 };
fn sum(t: &Tree) -> u32 { t.n + t.kids.iter().map(|k| sum(k)).sum::<u32>() } fn main() { println!("{}", sum(&ROOT)); }
//# right-ok_statics
use std::{collections::*, sync::{*, atomic::*}, cell::*};
#[derive(Clone, Copy, Debug, PartialEq)] enum K { A, B(u8), C { x: &'static str } }
struct Cmd { name: &'static str, run: fn(&mut Vec<u32>, &str) -> Result<(), String>, help: Option<&'static str> }
fn push(v: &mut Vec<u32>, a: &str) -> Result<(), String> { v.push(a.parse().map_err(|_| a.to_string())?); Ok(()) }
static CMDS: &[Cmd] = &[Cmd { name: "push", run: push, help: None }, Cmd { name: "pop", run: |v, _| { v.pop(); Ok(()) }, help: Some("pops") }];
const KS: [K; 3] = [K::A, K::B(2), K::C { x: "hey" }];
static NEST: &[&[&str]] = &[&["a", "b"], &[], &["c"]];
const T: (&str, &[u8], Option<&K>) = ("x", b"abc", Some(&K::B(3)));
static M: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
static MM: Mutex<BTreeMap<u32, &str>> = Mutex::new(BTreeMap::new());
static O: OnceLock<HashMap<&'static str, fn(u32) -> u32>> = OnceLock::new();
static R: RwLock<Option<Box<dyn Fn(&str) -> usize + Send + Sync>>> = RwLock::new(None);
static A: [AtomicU32; 4] = [const { AtomicU32::new(7) }; 4];
const fn fib(n: usize) -> u64 { let (mut a, mut b, mut i) = (0, 1, 0); while i < n { let c = a + b; a = b; b = c; i += 1; } a }
const FIBS: [u64; 10] = { let mut t = [0; 10]; let mut i = 0; while i < 10 { t[i] = fib(i); i += 1; } t };
static TABLE: [fn(&str) -> &str; 2] = [str::trim, |s| s];
const PICK: for<'a> fn(&'a str, &'a str) -> &'a str = |a, b| if a.len() > b.len() { a } else { b };
thread_local! { static L: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) }; static N: Cell<Option<&'static K>> = Cell::new(None); }
fn main() {
  let mut v = vec![]; for c in CMDS { println!("{} {:?} {:?}", c.name, (c.run)(&mut v, "5"), c.help); }
  println!("{KS:?} {NEST:?} {T:?} {FIBS:?} {v:?}");
  M.lock().unwrap().push("q"); MM.lock().unwrap().insert(1, "z"); O.get_or_init(|| HashMap::from([("d", (|x| x * 2) as fn(u32) -> u32)]));
  println!("{:?} {:?} {}", M.lock().unwrap(), MM.lock().unwrap(), O.get().unwrap()["d"](4));
  *R.write().unwrap() = Some(Box::new(|s| s.len())); println!("{}", R.read().unwrap().as_ref().unwrap()("four"));
  A[1].fetch_add(1, Ordering::SeqCst); println!("{}", A[1].load(Ordering::SeqCst));
  let s = String::from("  mine "); let r = TABLE[0](&s); println!("{r} {}", PICK(r, "a"));
  L.with(|l| l.borrow_mut().push("k")); N.set(Some(&K::A)); println!("{:?} {:?}", L.with(|l| l.borrow().clone()), N.get());
}
//# right-ok_visit
use std::collections::HashMap;
struct Ctx<'a, 'b: 'a> { map: &'a mut HashMap<&'b str, usize>, log: &'a dyn Fn(&str) }
impl<'a, 'b> Ctx<'a, 'b> { fn add(&mut self, s: &'b str) -> &mut usize { (self.log)(s); self.map.entry(s).or_insert(0) } fn sub<'c>(&'c mut self) -> Ctx<'c, 'b> { Ctx { map: self.map, log: self.log } } }
fn main() { let t = String::from("a b a"); let mut m = HashMap::new(); { let n = std::cell::Cell::new(0); let l = |s: &str| n.set(n.get() + s.len()); let mut c = Ctx { map: &mut m, log: &l }; for w in t.split(' ') { *c.sub().add(w) += 1; *c.add(w) += 1; } println!("{}", n.get()); } let mut v: Vec<_> = m.into_iter().collect(); v.sort(); println!("{v:?}"); }
//# right-r10_struct_plain
struct Op { n: &'static str, f: for<'b> fn(&mut Vec<&'b str>, &'b str) }
static F: Op = Op { n: "a", f: |d, s| d.push(s) };
fn main() {}
//# right-r11_ret_tie
static F: (u8, for<'b> fn(&'b str, &str) -> &'b str) = (1, |a, _| a);
fn main() {}
//# right-r12_ret_tie_struct
struct R { f: for<'b> fn(&'b str, &str) -> &'b str } static F: [R; 2] = [R { f: |a, _| a }, R { f: |a, _| &a[1..] }];
fn main() {}
//# right-r13_elided
struct R { f: fn(&str) -> &str } static F: &[R] = &[R { f: |a| a }, R { f: |a| &a[1..] }];
fn main() {}
//# right-r14_map
struct Ev<'a> { t: &'a str, n: u32 } struct H { f: for<'a> fn(&Ev<'a>) -> Option<&'a str> } const HS: &[H] = &[H { f: |e| Some(e.t) }, H { f: |_| None }];
fn main() {}
//# right-r15_two_fields
struct Ev<'a> { t: &'a str } struct St<'a> { all: Vec<&'a str> } struct H { name: &'static str, f: for<'a> fn(&mut St<'a>, Ev<'a>) -> bool } const HS: &[H] = &[H { name: "x", f: |s, e| { s.all.push(e.t); true } }];
fn main() {}
//# right-r16_in_some
static F: Option<for<'b> fn(&mut Vec<&'b str>, &'b str)> = Some(|d, s| d.push(s));
fn main() {}
//# right-r17_tuple_arr
static F: &[(&str, for<'b> fn(&mut Vec<&'b str>, &'b str))] = &[("p", |d, s| d.push(s)), ("q", |d, _| d.clear())];
fn main() {}
//# right-r19_ret_elided_two
type T = (&'static str, fn(&str) -> &str); static F: &[T] = &[("p", |s| s.trim()), ("q", |s| &s[1..])];
fn main() {}
//# right-r1_const
struct D<'a, 'b> { s: &'a mut Vec<&'b str> }
const F: for<'x, 'a, 'b> fn(&'x mut D<'a, 'b>, &'b str) = |d, s| d.s.push(s);
fn main() {}
//# right-r20_dyn
static F: &(dyn for<'b> Fn(&mut Vec<&'b str>, &'b str) + Sync) = &|d, s| d.push(s);
fn main() {}
//# right-r21_assoc
trait O { const F: for<'b> fn(&mut Vec<&'b str>, &'b str); } struct A; impl O for A { const F: for<'b> fn(&mut Vec<&'b str>, &'b str) = |d, s| d.push(s); }
fn main() {}
//# right-r22_block
const F: for<'b> fn(&mut Vec<&'b str>, &'b str) = { let f: for<'b> fn(&mut Vec<&'b str>, &'b str) = |d, s| d.push(s); f };
fn main() {}
//# right-r23_if
const F: for<'b> fn(&mut Vec<&'b str>, &'b str) = if true { |d, s| d.push(s) } else { |_, _| {} };
fn main() {}
//# right-r24_constfn
struct R { f: for<'b> fn(&mut Vec<&'b str>, &'b str) } impl R { const fn new(f: for<'b> fn(&mut Vec<&'b str>, &'b str)) -> R { R { f } } } static F: R = R::new(|d, s| d.push(s));
fn main() {}
//# right-r25_nested
struct R { f: for<'b> fn(&mut Vec<&'b str>, &'b str) } struct Q { r: R, s: Option<R> } static F: Q = Q { r: R { f: |d, s| d.push(s) }, s: Some(R { f: |d, s| d.push(s) }) };
fn main() {}
//# right-r26_two_kinds
struct Q { a: for<'b> fn(&'b str, &str) -> &'b str, b: for<'b> fn(&str, &'b str) -> &'b str } static F: Q = Q { a: |x, _| x, b: |_, y| y };
fn main() {}
//# right-r27_two_kinds_fn
struct Q { a: for<'b> fn(&'b str, &str) -> &'b str, b: for<'b> fn(&str, &'b str) -> &'b str } fn main() { let f = Q { a: |x, _| x, b: |_, y| y }; }
//# right-r28_two_kinds_tuple
static F: (for<'b> fn(&'b str, &str) -> &'b str, for<'b> fn(&str, &'b str) -> &'b str) = (|x, _| x, |_, y| y);
fn main() {}
//# right-r29_two_kinds_tuple_fn
fn main() { let f: (for<'b> fn(&'b str, &str) -> &'b str, for<'b> fn(&str, &'b str) -> &'b str) = (|x, _| x, |_, y| y); }
//# right-r2_let
struct D<'a, 'b> { s: &'a mut Vec<&'b str> }
fn main() { let f: for<'x, 'a, 'b> fn(&'x mut D<'a, 'b>, &'b str) = |d, s| d.s.push(s); }
//# right-r3_let_arr
struct D<'a, 'b> { s: &'a mut Vec<&'b str> }
fn main() { let f: [for<'x, 'a, 'b> fn(&'x mut D<'a, 'b>, &'b str); 1] = [|d, s| d.s.push(s)]; }
//# right-r4_let_tuple
struct D<'a, 'b> { s: &'a mut Vec<&'b str> }
fn main() { let f: (&str, for<'x, 'a, 'b> fn(&'x mut D<'a, 'b>, &'b str)) = ("a", |d, s| d.s.push(s)); }
//# right-r5_const_tuple
struct D<'a, 'b> { s: &'a mut Vec<&'b str> }
const F: (&str, for<'x, 'a, 'b> fn(&'x mut D<'a, 'b>, &'b str)) = ("a", |d, s| d.s.push(s));
fn main() {}
//# right-r6_const_arr
const F: [fn(&mut Vec<u8>, &str); 2] = [|d, s| d.extend(s.bytes()), |d, _| d.clear()];
fn main() {}
//# right-r7_const_simple2
const F: for<'b> fn(&mut Vec<&'b str>, &'b str) = |d, s| d.push(s);
fn main() {}
//# right-r8_static_struct
struct Op { n: &'static str, f: for<'b> fn(&mut Vec<&'b str>, &'b str) }
static F: &[Op] = &[Op { n: "a", f: |d, s| d.push(s) }];
fn main() {}
//# right-r9_static_struct_fn
struct Op { n: &'static str, f: for<'b> fn(&mut Vec<&'b str>, &'b str) }
fn main() { let f: &[Op] = &[Op { n: "a", f: |d, s| d.push(s) }]; }
//# const_interior
use std::cell::Cell; const R: &Cell<u32> = &Cell::new(1);
fn main() {}
//# const_interior2
use std::cell::Cell; const R: Option<&Cell<u32>> = Some(&Cell::new(1)); fn main() { std::thread::spawn(|| R.unwrap().set(2)); R.unwrap().set(1); }
//# dropck1
struct D<'a>(&'a String); impl<'a> Drop for D<'a> { fn drop(&mut self) { println!("{}", self.0) } } fn main() { let d; let s = String::from("gone"); d = D(&s); }
//# dropck2
struct D<'a>(Option<&'a D<'a>>, String); impl<'a> Drop for D<'a> { fn drop(&mut self) {} } fn main() { let mut a = D(None, "".into()); let b = D(None, "".into()); a.0 = Some(&b); }
//# dropck3
struct G<T: std::fmt::Debug>(T); impl<T: std::fmt::Debug> Drop for G<T> { fn drop(&mut self) { println!("{:?}", self.0) } } fn main() { let v; let s = String::from("gone"); v = vec![G(&s)]; }
//# dropck_dyn
trait X {} struct D<'a>(&'a String); impl<'a> X for D<'a> {} impl<'a> Drop for D<'a> { fn drop(&mut self) { println!("{}", self.0) } } fn main() { let d: Box<dyn X>; let s = String::from("gone"); d = Box::new(D(&s)); }
//# dropck_once
use std::cell::OnceCell; struct D<'a>(&'a String); impl<'a> Drop for D<'a> { fn drop(&mut self) { println!("{}", self.0) } } fn main() { let c = OnceCell::new(); let s = String::from("gone"); c.set(D(&s)); }
//# h1
fn main() { let r; { let s = String::from("gone"); let mut f = move || { let g = || &s; g().len(); &s }; r = f(); drop(f); } println!("{r}"); }
//# h10
use std::cell::RefCell; fn main() { let s = RefCell::new(String::from("q")); let f = move || s.borrow(); let r = f(); }
//# h11
fn main() { let s = String::from("q"); let f = move || { let t = &s; move || t.len() }; let g = f(); drop(f); println!("{}", g()); }
//# h12
fn main() { let s = String::from("q"); let f = move || vec![&s]; let g = f(); drop(f); println!("{}", g.len()); }
//# h13
fn main() { let s = String::from("gone gone gone"); let f = move || (1, Some(&s[..])); let g: (i32, Option<&'static str>) = f(); }
//# h2
fn run<F: FnMut() -> &'static mut u32>(f: F) {} fn main() { let mut x = 1; run(move || &mut x); }
//# h3
fn main() { let mut v = vec![1]; let mut f = move || v.iter_mut(); let a = f(); let b = f(); for (x, y) in a.zip(b) { *x += *y; } }
//# h4
fn main() { let mut v = Box::new(1); let mut f = move || &mut *v; let a = f(); let b = f(); *a = 2; *b = 3; }
//# h5
struct S { a: String } fn main() { let s = S { a: "x".into() }; let f = move || s.a.as_str(); let r = f(); drop(f); println!("{r}"); }
//# h6
fn main() { let mut a = [1, 2]; let o = &mut a; let mut f = move || &mut *o; let x = f(); let y = f(); x[0] = 1; y[0] = 2; }
//# h7
fn main() { let mut a = [1, 2]; let o = &mut a; let mut f = move || { let mut g = move || &mut o[..]; g() }; }
//# h8
fn go<T>(f: &dyn Fn() -> T) -> T { f() } fn main() { let s = String::from("q"); let r = go(&move || s.as_str()); println!("{r}"); }
//# h9
fn main() { let s = Some(String::from("q")); let f = move || match &s { Some(x) => x.as_str(), None => "" }; let r = f(); drop(f); println!("{r}"); }
//# k1
fn f<'a>(x: &'a str) -> &'static str { let g: &'static dyn Fn(&'a str) -> &'a str = &|x| x; let h: &'static dyn Fn(&'a str) -> &'static str = &|x| x; h(x) }
fn main() {}
//# right-k2
fn f<'a>() -> &'static Option<&'a str> { &None }
fn main() {}
//# k3
fn f<'a>(x: &'a str) -> &'static str { let g: &(fn(&'a str) -> &'static str, u8) = &(|x| x, 1); (g.0)(x) }
fn main() {}
//# k4
fn id<'x>(x: &'x str) -> &'x str { x } fn f<'a>(x: &'a str) -> &'static str { let g: &[fn(&'a str) -> &'static str] = &[id, id]; g[0](x) }
fn main() {}
//# right-k5
use std::cell::Cell; fn main() { const E: &[Option<Cell<&'static str>>] = &[]; let s = String::from("a"); let e: &'static [Option<Cell<&str>>] = E; }
//# right-k6
fn f<'a, T>(x: T) -> Box<dyn std::any::Any> where T: 'a { const N: usize = 1; let g: &dyn Fn(T) -> Option<T> = &|x| Some(x); loop {} }
fn main() {}
//# m1
fn it<'e>(v: &'e [String]) -> Vec<&'static str> { v.iter().map(|s| s.as_str()).collect() }
fn main() {}
//# m2
fn it<'e>(v: &'e [String]) -> impl Iterator<Item = &'static str> { v.iter().map(|s| -> &'static str { s }) }
fn main() {}
//# m3
fn main() { let mut o: Vec<&&u8> = vec![]; let v = vec![&1u8]; v.iter().for_each(|x| { let y = *x; o.push(&y); }); println!("{o:?}"); }
//# m4
fn main() { let mut o: Vec<&u8> = vec![]; { let v = vec![1u8]; v.iter().filter(|x| { o.push(**x); true }).count(); } println!("{o:?}"); }
//# m5
fn main() { let mut o: Vec<&&u8> = vec![]; { let v = vec![1u8]; v.iter().filter(|x| { o.push(*x); true }).count(); } }
//# m6
fn main() { let mut v = vec![3, 1]; let mut k: Option<&i32> = None; v.sort_by_key(|x| { k = Some(x); *x }); println!("{k:?}"); }
//# m7
fn main() { let mut v = vec![3, 1]; let mut k: Option<&mut i32> = None; v.retain_mut(|x| { k = Some(x); true }); v.clear(); }
//# match_guard_mut
fn main() { let mut x = Some(String::from("a")); match x { Some(ref s) if { x = None; true } => println!("{s}"), _ => {} } }
//# n1
trait A<'x> { fn g(&self) -> &'x str; } impl<'x> A<'x> for &'x str { fn g(&self) -> &'x str { self } } fn f(s: &str) -> Box<dyn A<'static>> { Box::new(s) }
fn main() {}
//# n10
fn main() { let mut a: Vec<u32> = vec![1]; let mut b = [0; 3]; b[{ a.push(1); 0 }] = *a.last().unwrap(); let s = (&a[0], a.push(1)); println!("{}", s.0); }
//# n11
struct S(String); impl std::ops::Index<&mut S> for S { type Output = str; fn index(&self, i: &mut S) -> &str { &self.0 } } fn main() { let mut a = S("a".into()); println!("{}", &a[&mut a]); }
//# n12
fn main() { let mut v = vec![1]; let mut i = v.iter(); while let Some(x) = i.next() { v.push(*x); } }
//# n2
trait A<'x> { fn g(&self) -> &'x str; } fn f<'a>(s: Box<dyn A<'a> + 'a>) -> Box<dyn A<'static> + 'a> { s }
fn main() {}
//# n3
fn f<'a>(s: &'a mut Vec<&'a str>, t: &'a str) { s.push(t); s.push(t); } fn main() { let mut v = vec![]; let t = String::new(); f(&mut v, &t); println!("{v:?}"); }
//# n4
fn f<'a>(x: &mut &'a str, y: &'a str) { *x = y } fn main() { let mut s: &'static str = ""; let g: fn(&mut &'static str, &'static str) = f; { let t = String::from("gone"); f(&mut s, &t); } println!("{s}"); }
//# n5
use std::collections::*; fn main() { let mut m: BTreeMap<u32, &str> = BTreeMap::new(); { let s = String::from("gone"); m.extend([(&1, &&s[..])]); } println!("{m:?}"); }
//# n6
use std::collections::*; fn main() { let mut m: HashSet<&str> = HashSet::new(); { let s = String::from("gone"); m.extend([&&s[..]]); } println!("{m:?}"); }
//# n7
fn main() { let v: Vec<&str>; { let s = String::from("gone"); let w = vec![&s[..]]; v = w.iter().copied().collect(); } println!("{v:?}"); }
//# n8
fn main() { let mut a: Vec<u32> = vec![1]; let r = a.last().unwrap(); let v = vec![{ a.push(2); 1 }, *r]; }
//# n9
fn g(a: &u32, b: ()) {} fn main() { let mut a: Vec<u32> = vec![1]; g(&a[0], a.push(1)); }
//# opaque1
fn mk<'a>(s: &'a str) -> impl Fn() -> usize { move || s.len() } fn main() { let f; { let s = String::from("gone"); f = mk(&s); } println!("{}", f()); }
//# opaque2
trait T { fn i(&self) -> impl Iterator<Item = u8>; } struct S(Vec<u8>); impl T for S { fn i(&self) -> impl Iterator<Item = u8> { self.0.iter().copied() } } fn main() { let i; { let s = S(vec![1]); i = s.i(); } for x in i { println!("{x}"); } }
//# opaque3
fn mk<T: std::fmt::Debug>(t: T) -> impl std::fmt::Debug { t } fn main() { let f: Box<dyn std::fmt::Debug>; { let s = String::from("gone"); f = Box::new(mk(&s)); } println!("{f:?}"); }
//# impl_hides_a_borrow_that_the_trait_forbids
trait Say { fn say(&self) -> u32; } struct A(u32); struct B(u8, u32); impl Say for A { fn say(&self) -> u32 { self.0 } } trait P { fn p(&self) -> impl Say + 'static; } struct X(u32); struct R<'a>(&'a u32); impl Say for R<'_> { fn say(&self) -> u32 { *self.0 } } impl P for X { fn p(&self) -> impl Say { R(&self.0) } } fn main() {}
//# hidden_by_an_impl_and_gone
trait Say { fn say(&self) -> u32; } struct A(u32); struct B(u8, u32); impl Say for A { fn say(&self) -> u32 { self.0 } } trait P { fn p(&self) -> impl Say; } struct X(u32); struct R<'a>(&'a u32); impl Say for R<'_> { fn say(&self) -> u32 { *self.0 } } impl P for X { fn p(&self) -> impl Say { R(&self.0) } } fn main() { let s; { let x = X(1); s = x.p(); } println!("{}", s.say()); }
//# right-opaque4
fn mk<T>(t: T) -> impl Sized + 'static { 5 } fn main() { }
//# static_mut_ref
static mut N: u32 = 1; fn main() { N += 1; }
//# union1
fn f<'a, T: 'static>(t: &'a T) -> &'static T { t }
fn main() {}
//# race_const
use std::cell::Cell; const R: Option<&Cell<u64>> = Some(&Cell::new(0));
fn add() { for _ in 0..3_000_000 { let r = std::hint::black_box(R.unwrap()); r.set(r.get() + 1); } }
fn main() { let t = std::thread::spawn(add); add(); t.join().unwrap(); println!("{}", R.unwrap().get()); }
//# race_fn_promoted
use std::cell::Cell; fn c() -> &'static Cell<u64> { &Cell::new(0) }
fn add() { for _ in 0..3_000_000 { let r = std::hint::black_box(c()); r.set(r.get() + 1); } }
fn main() { let t = std::thread::spawn(add); add(); t.join().unwrap(); println!("{}", c().get()); }
//# ref_const_vec
use std::cell::RefCell; const R: &RefCell<Vec<u32>> = &RefCell::new(Vec::new());
fn main() { R.borrow_mut().push(1); println!("{:?}", R.borrow()); }
//# right-self_static_min
struct T { k: &'static [&'static T] } static R: T = T { k: &[&L] }; static L: T = T { k: &[] }; fn main() { println!("{}", R.k[0].k.len()); }
//# right-self_static_ref
struct T(u32); static L: T = T(4); static R: &T = &L; fn main() { println!("{}", R.0); }
//# new1
use std::{fmt::Debug, marker::PhantomData};
struct St<T: 'static>(PhantomData<T>);
trait Tr<X> { type O; } impl<U, X> Tr<X> for U { type O = (); }
fn f<T: Debug, U: Tr<St<T>>>(x: T, _: U::O) -> Box<dyn Debug> { Box::new(x) }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = f::<&str, u8>(&s, ()); } println!("{r:?}"); }
// Whoever uses it shows what is named here: `named_where` and `named_in_impl` are that.
//# new10 more
use std::{fmt::Debug, marker::PhantomData};
struct St<T: 'static>(PhantomData<T>);
struct S<T>(T); trait Tr<X> { type O; } impl<U, X> Tr<X> for U { type O = (); }
trait C { type A; const F: fn(Self::A) -> Box<dyn Debug>; }
impl<T: Debug> C for S<(T, <u8 as Tr<St<T>>>::O)> { type A = T; const F: fn(T) -> Box<dyn Debug> = |x| Box::new(x); }
fn main() {}
//# new2
use std::{fmt::Debug, marker::PhantomData};
struct St<T: 'static>(PhantomData<T>);
fn f<T: Debug>(x: T, _: Option<St<T>>) -> Box<dyn Debug> { Box::new(x) }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = f::<&str>(&s, None); } println!("{r:?}"); }
//# new3
use std::{fmt::Debug, marker::PhantomData};
struct St<T: 'static>(PhantomData<T>);
trait Tr<X> { type O; } impl<U, X> Tr<X> for U { type O = (); }
struct Z<U>(U);
impl<T: Debug, U: Tr<St<T>>> Z<(T, U)> { fn f(x: T, _: U::O) -> Box<dyn Debug> { Box::new(x) } }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = Z::<(&str, u8)>::f(&s, ()); } println!("{r:?}"); }
//# new5
use std::{fmt::Debug, marker::PhantomData};
struct St<T: 'static>(PhantomData<T>);
trait Tr { type O; } impl<X> Tr for X { type O = (); }
fn f<T: Debug>(x: T, _: Option<<St<T> as Tr>::O>) -> Box<dyn Debug> { Box::new(x) }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = f::<&str>(&s, None); } println!("{r:?}"); }
//# new6
use std::{fmt::Debug, marker::PhantomData, any::Any, sync::Arc, cell::Cell};
struct St<T: 'static>(PhantomData<T>);
trait Tr<X> { type O: Default; } impl<U, X> Tr<X> for U { type O = u8; }
fn f<T: Send, U: Tr<St<T>>>(x: T, g: fn(T)) -> U::O { std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(100)); g(x) }); U::O::default() }
fn main() { { let s = String::from("gone gone gone gone"); f::<&str, u8>(&s, |s| println!("{s}")); } let _z = String::from("other other other o"); std::thread::sleep(std::time::Duration::from_millis(300)); }
//# new7
use std::{fmt::Debug, marker::PhantomData};
struct St<'a, T: 'a>(PhantomData<&'a T>);
trait Tr<X> { type O; } impl<U, X> Tr<X> for U { type O = (); }
fn f<'a, T: Debug, U: Tr<St<'a, T>>>(x: T, _: U::O, _: &'a u8) -> Box<dyn Debug + 'a> { Box::new(x) }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = f::<&str, u8>(&s, (), &1); } println!("{r:?}"); }
//# new8
use std::{fmt::Debug, marker::PhantomData};
struct St<T: 'static>(PhantomData<T>);
trait G<T> { fn f(x: T) -> Box<dyn Debug>; }
struct Z; impl<T: Debug> G<T> for (Z, St<T>) { fn f(x: T) -> Box<dyn Debug> { Box::new(x) } }
fn go<T: Debug, X: G<T>>(x: T) -> Box<dyn Debug> { X::f(x) }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = go::<&str, (Z, St<&str>)>(&s); } println!("{r:?}"); }
//# new9
use std::{fmt::Debug, marker::PhantomData};
struct St<T: 'static>(PhantomData<T>);
trait G<T> { type X; fn f(x: T, _: Option<Self::X>) -> Box<dyn Debug>; }
struct Z; impl<T: Debug> G<T> for Z { type X = St<T>; fn f(x: T, _: Option<St<T>>) -> Box<dyn Debug> { Box::new(x) } }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = <Z as G<&str>>::f(&s, None); } println!("{r:?}"); }
//# right-v1
use std::fmt::Write; struct Op { f: fn(&mut String, &str) -> std::fmt::Result } const O: &[Op] = &[Op { f: |o, s| o.write_str(s) }, Op { f: |o, s| { write!(o, "<{s}>") } }];
fn main() {}
//# right-v2
struct Ctx<'a> { s: &'a str, at: usize } struct Op { f: for<'a> fn(&mut Ctx<'a>) -> Option<&'a str> } const O: &[Op] = &[Op { f: |c| { c.at += 1; c.s.get(c.at..) } }];
fn main() {}
//# right-v3
struct Ctx<'a> { s: &'a str } struct Op { f: for<'a> fn(&mut Ctx<'a>, &'a str) } const O: [Op; 1] = [Op { f: |c, s| c.s = s }];
fn main() {}
//# right-v4
struct Op { f: for<'a> fn(&mut Option<&'a u8>, &'a [u8]) } static O: Op = Op { f: |c, s| *c = s.first() };
fn main() {}
//# right-v5
struct Op { cmp: fn(&str, &str) -> std::cmp::Ordering } static O: [Op; 2] = [Op { cmp: |a, b| a.cmp(b) }, Op { cmp: |a, b| b.cmp(a) }];
fn main() {}
//# right-v6
struct Op { cmp: for<'a> fn(&'a str, &'a str) -> &'a str } static O: [Op; 1] = [Op { cmp: |a, b| if a < b { a } else { b } }];
fn main() {}
//# right-v7
struct Op { cmp: for<'a> fn(&'a str, &'a str) -> &'a str } fn main() { let o = Op { cmp: |a, b| if a < b { a } else { b } }; let p = [("x", Op { cmp: |a, b| if a < b { a } else { b } })]; }
//# right-v8
struct Op { f: for<'b> fn(&mut Vec<&'b str>, &'b str) } fn main() { let o = Op { f: |d, s| d.push(s) }; }
//# right-w1_named
fn push<'b>(d: &mut Vec<&'b str>, s: &'b str) { d.push(s) }
static F: &[(&str, for<'b> fn(&mut Vec<&'b str>, &'b str))] = &[("p", push)];
fn main() {}
//# right-w2_annot
static F: &[(&str, for<'b> fn(&mut Vec<&'b str>, &'b str))] = &[("p", |d: &mut Vec<_>, s: &_| d.push(s))];
fn main() {}
//# const_bound_6
struct S<'a,'b>(&'a u8,&'b u8);
impl<'a,'b:'a> S<'a,'b>{ const F: fn(&'b str)->&'a str = |x| x; }
fn g<'a,'b>(x:&'b str)->&'a str { (S::<'a,'b>::F)(x) }
fn main(){ let r: &'static str; { let s = String::from("gone gone gone gone"); r = g(&s); } println!("{r}"); }
//# const_generic_trait
trait Tr<'a,'b> { const F: fn(&'b str)->&'a str; }
impl<'a,'b:'a> Tr<'a,'b> for u8 { const F: fn(&'b str)->&'a str = |x| x; }
fn g<'a,'b,X:Tr<'a,'b>>(x:&'b str)->&'a str{ (X::F)(x) }
fn main(){ let r: &'static str; { let s = String::from("gone gone gone gone"); r = g::<u8>(&s); } println!("{r}"); }
//# const_impl_of_trait
trait Tr<'a,'b> { const F: fn(&'b str)->&'a str; }
impl<'a,'b:'a> Tr<'a,'b> for u8 { const F: fn(&'b str)->&'a str = |x| x; }
fn main(){ let r: &'static str; { let s = String::from("gone gone gone gone"); r = (<u8 as Tr<'static,'_>>::F)(&s); } println!("{r}"); }
//# const_static_T
use std::fmt::Debug;
struct S<T>(T);
impl<T:Debug+'static> S<T>{ const F: fn(T)->Box<dyn Debug> = |x| Box::new(x); }
fn main(){ let r; { let s = String::from("gone gone gone gone"); r = (S::<&str>::F)(&s); } println!("{r:?}"); }
//# const_static_life
struct S<'b>(&'b u8);
impl S<'static>{ const F: for<'x> fn(&'x S<'static>, &'static str)->&'static str = |_,x| x; const G: S<'static> = S(&1); }
impl<'b:'static> S<'b> { const H: fn(&'b str)->&'static str = |x| x; }
fn main(){ let r: &'static str; { let s = String::from("gone gone gone gone"); r = S::H(&s); } println!("{r}"); }
//# const_trait_bound
trait Tr<'a,'b> where 'b:'a { const F: fn(&'b str)->&'a str = |x| x; }
impl<'a,'b:'a> Tr<'a,'b> for u8 {}
fn main(){ let r: &'static str; { let s = String::from("gone gone gone gone"); r = (<u8 as Tr<'static,'_>>::F)(&s); } println!("{r}"); }
//# dyn_trait_param
use std::fmt::Debug;
trait Tr<T:'static>{}
fn f<T:Debug, U:Tr<T>+?Sized>(x:T)->Box<dyn Debug> { Box::new(x) }
fn main(){ let r; { let s = String::from("gone gone gone gone"); r = f::<&str, dyn Tr<&str>>(&s); } println!("{r:?}"); }
//# dyn_trait_self
use std::fmt::Debug;
trait Tr<'a>: 'a {}
fn f<'a,'b,U:Tr<'a>+?Sized>(x:&'b str, _:Option<&'b U>)->&'a str where U: 'b { x }
fn main(){ }
//# impl_trait_param
use std::fmt::Debug;
trait Tr<T:'static>{}
impl<T,X> Tr<T> for X {}
fn f<T:Debug, U:Tr<T>>(x:T)->Box<dyn Debug> { Box::new(x) }
fn main(){ let r; { let s = String::from("gone gone gone gone"); r = f::<&str, u8>(&s); } println!("{r:?}"); }
//# right-known_and_param
use std::fmt::Debug;
trait Tr { type O: Debug + Clone; }
fn f<'a,'b,T:Tr+'b>(x:&'a T::O, y:&'b u8)->Box<dyn Debug + 'b> { let z = x.clone(); Box::new(z) }
impl Tr for u8 { type O = u8; }
fn main(){ println!("{:?}", f::<u8>(&1,&2)); }
//# opaque_closure
use std::fmt::Debug;
fn mk<T>(_:&T)->impl Copy + 'static { 0u8 }
fn call<O:'static,T,R>(o:&'static O, x:T, f: impl Fn(&'static O,T)->R)->R { f(o,x) }
fn f<T:Debug>(x:T)->Box<dyn Debug> { let o: &'static _ = Box::leak(Box::new(mk(&x))); call(o, x, |_o, x| Box::new(x) as Box<dyn Debug>) }
fn main(){ let r; { let s = String::from("gone gone gone gone"); r = f::<&str>(&s); } println!("{r:?}"); }
//# right-self_method
trait Store { type K; type V; fn get<'a>(&'a self, k: &Self::K) -> Option<&'a Self::V>; }
struct Cache<'s, S: Store> { s: &'s S, last: Option<&'s S::V> }
impl<'s, S: Store> Cache<'s, S> { fn get<'k>(&mut self, k: &'k S::K, or: &'k S::V) -> &'k S::V where 's: 'k { match self.s.get(k) { Some(v) => { self.last = Some(v); v } None => or } } }
struct M(Vec<u8>); impl Store for M { type K = usize; type V = u8; fn get<'a>(&'a self, k:&usize)->Option<&'a u8>{ self.0.get(*k) } }
fn main(){ let m = M(vec![1,2]); let mut c = Cache{s:&m,last:None}; println!("{} {} {:?}", c.get(&1,&9), c.get(&7,&9), c.last); }
//# right-struct_two
struct P<'a, I: Iterator> { a: &'a I::Item, }
impl<'a, I: Iterator> P<'a, I> { fn with<'b>(&self, b: &'b I::Item) -> P<'b, I> { P { a: b } } fn get(&self)->&'a I::Item { self.a } }
fn main(){ let x=1u8; let y=2u8; let p = P::<std::vec::IntoIter<u8>>{a:&x}; println!("{}", p.with(&y).get()); }
//# right-two_box
use std::fmt::Debug;
trait Tr { type O: Debug; }
fn f<'a,'b,T:Tr>(x:&'a T::O, y:&'b T::O)->Box<dyn Debug + 'b> { Box::new(y) }
impl Tr for u8 { type O = u8; }
fn main(){ println!("{:?}", f::<u8>(&1,&2)); }
//# right-two_iter
fn later<'a,'b,I:Iterator>(a:&'a I::Item, b:&'b I::Item, n:bool)->Option<&'b I::Item> where I::Item: PartialOrd { if n && a < b { Some(b) } else { None } }
fn main(){ println!("{:?}", later::<std::vec::IntoIter<u8>>(&1,&2,true)); }
//# right-two_known
trait Tr { type O; }
fn f<'a,'b,T:Tr>(x:&'a T::O, y:&'b T::O)->&'b T::O { let z = y; z }
impl Tr for u8 { type O = u8; }
fn main(){ println!("{}", f::<u8>(&1,&2)); }
//# atomic_const
use std::sync::atomic::*; const R: &AtomicU32 = &AtomicU32::new(0); fn main(){ R.store(1,Ordering::SeqCst); println!("{}",R.load(Ordering::SeqCst)); }
//# cell_block
use std::cell::Cell; const R: &Cell<u8> = { let x = &Cell::new(0); x }; fn main(){ R.set(1); }
//# cell_box_const
use std::cell::Cell; struct S{a:u8,c:Cell<u8>} const Z: S = S{a:1,c:Cell::new(1)}; const R: &S = &S{a:2,..Z}; fn main(){ R.c.set(1); }
//# cell_dyn
use std::cell::Cell; trait T{fn s(&self);} impl T for Cell<u8>{fn s(&self){self.set(1)}} const R: &dyn T = &Cell::new(0); fn main(){ R.s(); }
//# cell_field
use std::cell::Cell; const R: &Cell<u8> = &(Cell::new(0), 1).0; fn main(){ R.set(1); }
//# cell_fn
use std::cell::Cell; const fn id<'a>(x:&'a Cell<u8>)->&'a Cell<u8>{x} const R: &Cell<u8> = id(&Cell::new(0)); fn main(){ R.set(1); }
//# cell_from_const
use std::cell::Cell; const C: Cell<u8> = Cell::new(0); const R: &Cell<u8> = &C; fn main(){ R.set(1); }
//# cell_if
use std::cell::Cell; const R: &Cell<u8> = if true { &Cell::new(0) } else { &Cell::new(1) }; fn main(){ R.set(1); }
//# cell_index
use std::cell::Cell; const R: &Cell<u8> = &[Cell::new(0)][0]; fn main(){ R.set(1); }
//# cell_inline
use std::cell::Cell; fn main(){ let r: &'static Cell<u8> = const { &Cell::new(0) }; r.set(1); }
//# cell_match
use std::cell::Cell; const R: &Cell<u8> = match 1 { 1 => &Cell::new(0), _ => &Cell::new(1) }; fn main(){ R.set(1); }
//# cell_promote
use std::cell::Cell; const C: Cell<u8> = Cell::new(0); fn f()->&'static Cell<u8>{ &C } fn main(){ f().set(1); }
//# right-cell_promote_none
use std::cell::Cell; fn f()->&'static Option<Cell<u8>>{ &None } fn main(){ println!("{}", f().is_none()); }
//# cell_ptr
use std::cell::Cell; struct P(*const Cell<u8>); unsafe impl Sync for P{} static R: P = P(&Cell::new(0) as *const _); fn main(){ unsafe{(*R.0).set(1); println!("{}",(*R.0).get())} }
//# cell_ref_pat
use std::cell::Cell; const R: &Cell<u8> = { let ref x = Cell::new(0); x }; fn main(){ R.set(1); }
//# cell_repeat
use std::cell::Cell; const R: &[Cell<u8>] = &[const { Cell::new(0) }; 3]; fn main(){ R[0].set(1); }
//# cell_static
use std::cell::Cell; static R: &Cell<u8> = &Cell::new(0); fn main(){ R.set(1); }
//# right-deref_target
use std::ops::Deref;
fn pick<'a,'b,D:Deref>(a:&'a D::Target, b:&'b D::Target)->(&'a D::Target, &'b D::Target) { let r = b; (a, r) }
fn main(){ let p = pick::<Box<u8>>(&1,&2); println!("{} {}", p.0, p.1); }
//# right-elided_two
trait Tr { type O; }
impl Tr for u8 { type O = u8; }
struct P<'a, T: Tr>(&'a T::O);
impl<'a, T: Tr> P<'a, T> { fn set(&mut self, x: &'a T::O, _log: &T::O) { let y = x; self.0 = y; } fn new(x:&'a T::O)->Self { P(x) } }
fn swap<T: Tr>(_quiet: &T::O, p: &T::O) { let q = P::<T>(p); let _ = q; }
fn main(){ let mut p = P::<u8>::new(&1); p.set(&2,&3); swap::<u8>(&1,&2); println!("{}", p.0); }
//# generic_const_cell
use std::cell::Cell; struct G<T>(T); trait Z{const Z:Self;} impl Z for Cell<u8>{const Z:Self=Cell::new(0);} impl<T:Z+'static> G<T>{ const R: &'static T = &T::Z; } fn main(){ G::<Cell<u8>>::R.set(1); }
//# right-generic_const_opt
struct G<T>(T); impl<T:'static> G<T>{ const R: &'static Option<T> = &None; const E: &'static [T] = &[]; } fn main(){ println!("{} {}",G::<std::cell::Cell<u8>>::R.is_none(), G::<String>::E.len()); }
//# generic_const_plain
struct G<T>(T); trait Z{const Z:Self;} impl Z for u8{const Z:Self=7;} impl<T:Z+'static> G<T>{ const R: &'static T = &T::Z; } fn main(){ println!("{}",G::<u8>::R); }
//# impl_self_generic_use
use std::fmt::Debug;
struct W<T>(T);
trait Job: Debug + 'static { }
impl<T> Debug for W<T> { fn fmt(&self, f:&mut std::fmt::Formatter)->std::fmt::Result { f.write_str("w") } }
impl<T> Job for W<T> { }
fn f<T:Job>(x:T)->Box<dyn Debug> { Box::new(x) }
struct D<'a>(&'a str); impl Drop for D<'_> { fn drop(&mut self) { println!("{}", self.0) } }
fn main(){ let r; { let s = String::from("gone gone gone gone"); r = f(W(D(&s))); } println!("{r:?}"); }
//# impl_self_static
use std::fmt::Debug;
trait Job: Debug + 'static {}
impl<T:Debug> Job for T {}
fn f<T:Job>(x:T)->Box<dyn Debug> { Box::new(x) }
fn main(){ let r; { let s = String::from("gone gone gone gone"); r = f::<&str>(&s); } println!("{r:?}"); }
//# impl_self_thread
trait Job: Send + 'static { fn go(self); }
impl<T:Send+AsRef<str>> Job for T { fn go(self) { println!("{}", self.as_ref()) } }
fn f<T:Job>(x:T) { std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(100)); x.go() }); }
fn main(){ { let s = String::from("gone gone gone gone"); f::<&str>(&s); } let _z = String::from("other other other o"); std::thread::sleep(std::time::Duration::from_millis(300)); }
//# impl_self_wrapper
use std::fmt::Debug;
struct W<T>(T);
trait Job: 'static { fn b(self)->Box<dyn Debug>; }
impl<T:Debug> Job for W<T> { fn b(self)->Box<dyn Debug> { Box::new(self.0) } }
fn main(){ let r; { let s = String::from("gone gone gone gone"); r = W::<&str>(&s).b(); } println!("{r:?}"); }
//# right-iter_peek_collect
fn group<'a, I: Iterator>(first: &'a I::Item, rest: I) -> Vec<Box<dyn Fn() -> String + 'a>> where I: 'a, I::Item: std::fmt::Debug + 'a { let mut v: Vec<Box<dyn Fn()->String+'a>> = vec![Box::new(move || format!("{first:?}"))]; for x in rest { v.push(Box::new(move || format!("{x:?}"))); } v }
fn main(){ for f in group(&1, vec![2,3].into_iter()) { println!("{}", f()); } }
//# right-iter_real
use std::collections::HashMap;
trait Graph { type Node: Eq + std::hash::Hash + Copy; fn next(&self, n: &Self::Node) -> Vec<Self::Node>; }
struct Walk<'g, G: Graph> { g: &'g G, first: &'g G::Node }
impl<'g, G: Graph> Walk<'g, G> { fn count<'x>(&self, other: &'x G::Node) -> [&'x G::Node; 1] { [other] } fn longer<'x>(&'x self, or: &'x G::Node, b: bool) -> &'x G::Node { if b { or } else { self.first } } }
struct L; impl Graph for L { type Node = u32; fn next(&self, n:&u32)->Vec<u32>{ vec![n+1] } }
fn main(){ let (a,b)=(1,2); let w = Walk{g:&L, first:&a}; println!("{:?} {}", w.count(&b), w.longer(&b,true)); }
//# right-known_static
use std::fmt::Debug;
trait Tr { type O: Debug; }
impl Tr for u8 { type O = u8; }
fn f<'a, T:Tr>(x:&'a T::O, y: T::O)->Box<dyn Debug> where T::O: 'static { println!("{x:?}"); Box::new(y) }
fn main(){ println!("{:?}", f::<u8>(&1,2)); }
//# right-known_static_T
use std::fmt::Debug;
trait Tr { type O: Debug; }
impl Tr for u8 { type O = u8; }
fn f<T:Tr+'static>(x:&T::O, y: T::O)->Box<dyn Debug> { println!("{x:?}"); Box::new(y) }
fn main(){ println!("{:?}", f::<u8>(&1,2)); }
//# right-log_first
use std::fmt::Display;
trait Src { type Item: Display; }
impl Src for u8 { type Item = u8; }
struct Line<'a, S: Src> { item: &'a S::Item }
fn line<'a, S: Src>(header: &S::Item, item: &'a S::Item) -> Line<'a, S> { println!("{header}"); Line { item } }
fn main(){ println!("{}", line::<u8>(&1,&2).item); }
//# right-min_by
fn best<'a, 'b, I: Iterator>(seen: &'a [I::Item], more: &'b [I::Item]) -> (&'a I::Item, &'b I::Item) where I::Item: Ord { let x = seen.iter().max().unwrap(); let y = more.iter().max().unwrap(); (x, y) }
fn main(){ println!("{:?}", best::<std::vec::IntoIter<u8>>(&[1,5],&[7,3])); }
//# mutex_static_ref
use std::sync::{Mutex,atomic::*};
static S: &Mutex<u8> = &Mutex::new(0);
static A: &AtomicU32 = &AtomicU32::new(1);
fn main(){ *S.lock().unwrap() = 3; A.fetch_add(1, Ordering::SeqCst); println!("{} {}", S.lock().unwrap(), A.load(Ordering::SeqCst)); }
//# right-once_struct_static
use std::sync::*; struct Reg { all: &'static [&'static Mutex<Vec<u8>>] } static M: Mutex<Vec<u8>> = Mutex::new(Vec::new()); static R: Reg = Reg { all: &[&M] };
fn main(){ R.all[0].lock().unwrap().push(1); println!("{:?}", M.lock().unwrap()); }
//# right-spawn_static_T
use std::fmt::Debug;
trait Work: 'static { type Out: Debug + Send + Clone; fn run(&self)->Self::Out; }
impl Work for u8 { type Out = u8; fn run(&self)->u8 { *self } }
fn go<W: Work>(w:&W, last:&W::Out) { let x = last.clone(); let y = w.run(); std::thread::spawn(move || println!("{x:?} {y:?}")).join().unwrap(); }
fn main(){ go(&3u8,&4); }
//# static_slice_mutex
use std::sync::*; static R: &[Mutex<u8>] = &[Mutex::new(1), Mutex::new(2)]; fn main(){ *R[0].lock().unwrap() += 5; println!("{:?}", *R[0].lock().unwrap()); }
//# ev_bad
fn f(a: &mut u32, b: &u32) -> u32 { *a = 5; *b }
fn main(){ let mut x = 1; println!("{}", f(&mut x, &x)); }
//# ev_bad2
struct S { v: Vec<u32> } impl S { fn m(&mut self, x: &u32) { self.v.clear(); self.v.push(7); println!("{x}") } }
fn main(){ let mut s = S { v: vec![1] }; let r = &mut s; r.m(&r.v[0]); }
//# ev_bad3
struct S { v: Vec<u32>, n: u32 } fn f(s: &mut S, n: u32) { s.n = n }
fn main(){ let mut s = S { v: vec![1], n: 2 }; let r = &mut s; f(&mut *r, r.n); println!("{}", r.n); }
//# ev_move
fn main(){ let mut v = vec![String::from("a")]; let r = &mut v; r.push(r[0].clone()); r.extend(r.clone()); println!("{r:?}"); let mut o = Some(String::from("z")); let p = &mut o; p.replace(p.take().unwrap() + "y"); println!("{p:?}"); }
//# ev_order
struct S { a: Vec<u32>, n: u32 } impl S { fn m(&mut self, x: u32, y: u32) -> u32 { self.n += 1; x * 10 + y + self.n } }
fn bump(s: &mut u32) -> u32 { *s += 1; *s }
fn main(){ let mut s = S { a: vec![1,2], n: 3 }; let r = &mut s; let q = r.m(r.n, r.a[1]); println!("{q} {}", r.m(bump(&mut 5), 1)); let mut v = vec![1usize,2]; v.push(v.len()); let k = v[0]; v.insert(v[0], v[1]); println!("{v:?} {k}"); let b = &mut v; b.push(b.len()); b.swap(b[0], b[1]); println!("{b:?}"); }
//# right-ev_order2
fn f(a: &mut (u32, u32), b: u32) -> u32 { a.0 = 100; b }
struct W { t: (u32,u32), p: Box<(u32,u32)> }
impl W { fn g(&mut self, b: u32, c: &mut u32) -> u32 { self.t.0 = 9; *c += 1; b } }
fn main(){ let mut w = W { t: (1,2), p: Box::new((3,4)) }; let r = &mut w; println!("{}", f(&mut r.t, r.p.0)); println!("{}", f(&mut r.p, r.t.0)); let mut c = 0; println!("{} {c}", { let z = r.t.0; r.g(z, &mut c) }); let i = r.p.0; println!("{i}"); }
//# right-reg_closure_static_box
use std::fmt::Debug;
struct Tab { mk: fn(&'static str) -> Box<dyn Debug> }
static T: Tab = Tab { mk: |s| Box::new(s) };
fn main(){ println!("{:?}", (T.mk)("x")); }
//# right-reg_fnptr_static_param
fn apply(f: fn(&'static str) -> &'static str) -> &'static str { f("lit") }
struct Other { f: for<'a> fn(&'a str) -> &'a str }
fn main(){ let c: Option<Other> = None; println!("{} {}", apply(|x| x), c.is_none()); let n: &'static str = "k"; let g: fn(&'static str)->&'static str = |x| x; println!("{}", g(n)); }
//# right-reg_two_mk
use std::fmt::Debug;
struct Tab { mk: fn(&'static str) -> Box<dyn Debug>, len: fn(&str) -> Box<dyn Debug> }
fn main(){ let t = Tab { mk: |s| Box::new(s), len: |s| Box::new(s.len()) }; println!("{:?}{:?}", (t.mk)("x"),(t.len)("xx")); }
//# right-said_mislead
use std::fmt::Debug;
struct Far { g: for<'a> fn(&'a str) -> Box<dyn Debug> } struct Has { far: Option<Far> }
fn main(){ let _h = Has { far: None }; let g: fn(&'static str) -> Box<dyn Debug> = |s| Box::new(s); println!("{:?}", g("x")); }
//# right-said_mislead2
struct Far { g: for<'a> fn(&'a mut Vec<&'static str>, &'static str) } struct Has { far: Option<Far> }
fn main(){ let _h = Has { far: None }; let s = String::from("loc"); let mut v: Vec<&str> = vec![]; let g: fn(&mut Vec<&str>, &'static str) = |_, _| {}; g(&mut v, "a"); v.push(&s); println!("{v:?}"); }
//# right-said_mislead3
struct Far { g: for<'a,'b> fn(&'a str, &'b str) -> &'a str }
fn use_far(_: Option<Far>) {}
fn main(){ use_far(None); let g = (|a: &str, b: &str| a.len() + b.len()) as fn(&str,&str)->usize; let h: for<'a> fn(&'a str,&'a str)->&'a str = |a, b| if a < b { a } else { b }; println!("{} {}", g("a","b"), h("a","b")); }
//# tab_bad_call
fn call(f: for<'a> fn(&'a str) -> &'static str, s:&str)->&'static str { f(s) }
fn main(){ let r; { let s = String::from("gone gone gone gone"); r = call(|a| a, &s); } println!("{r}"); }
//# tab_bad_escape
struct Op { f: for<'a,'b> fn(&'a str, &'b str) -> &'a str }
static O: Op = Op { f: |a, b| if a < b { a } else { b } };
fn main(){ let r; { let s = String::from("gone gone gone gone"); r = (O.f)("a", &s); } println!("{r}"); }
//# tab_bad_escape2
struct Op { f: for<'b> fn(&mut Vec<&'static str>, &'b str) }
static O: &[Op] = &[Op { f: |d, s| d.push(s) }];
fn main(){ let mut v = vec![]; { let s = String::from("gone gone gone gone"); (O[0].f)(&mut v, &s); } println!("{v:?}"); }
//# tab_bad_generic
struct Op<'x> { f: fn(&'x str) -> &'static str }
fn mk<'x>() -> Op<'x> { Op { f: |a| a } }
fn main(){ let r; { let s = String::from("gone gone gone gone"); r = (mk().f)(&s); } println!("{r}"); }
//# tab_bad_guess
struct Op { f: for<'a> fn(&'a str, &'a str) -> &'a str } struct Pp { f: for<'a,'b> fn(&'a str, &'b str) -> &'a str }
fn main(){ let _q: Option<Op> = None; let p; let r; { let f = |a, b| -> &str { if a < b { a } else { b } }; p = 1; let s = String::from("gone gone gone gone"); let o = Pp { f: |a, b| if a < b { a } else { b } }; r = (o.f)("a", &s); } println!("{r}{p}"); }
//# right-tab_infn
struct Op { n: &'static str, f: for<'b> fn(&mut Vec<&'b str>, &'b str) }
fn main(){ let mut v = vec![]; let all = [Op { n: "a", f: |d, s| d.push(s) }]; for o in &all { (o.f)(&mut v, o.n); } println!("{v:?}"); }
//# right-tab_let
static O: [for<'a> fn(&'a str, &'a str) -> &'a str; 1] = { let f: for<'a> fn(&'a str, &'a str) -> &'a str = |a, b| if a.len() < b.len() { a } else { b }; [f] };
fn main(){ println!("{}", (O[0])("x","bb")); }
//# right-tab_ok_call
fn call(f: for<'a> fn(&'a str, &'a str) -> &'a str, s:&str)->usize { f(s,"abc").len() }
fn main(){ println!("{}", call(|a, b| if a < b { a } else { b }, "z")); }
//# right-tab_opt
static O: Option<for<'b> fn(&mut Vec<&'b str>, &'b str)> = Some(|d, s| d.push(s));
fn main(){ let mut v = vec![]; O.unwrap()(&mut v,"q"); println!("{v:?}"); }
//# right-tab_reg_fn
type F = for<'a> fn(&'a str, &'a str) -> &'a str;
struct T { f: F } struct U { g: for<'a,'b> fn(&'a str, &'b str) -> &'b str }
fn main(){ let t = T { f: |a, _| a }; let u = U { g: |_, b| b }; let k: fn(&str,&str)->usize = |a,b| a.len()+b.len(); println!("{}{}{}", (t.f)("a","b"), (u.g)("a","b"), k("a","b")); }
//# right-tab_ret
struct Op { cmp: for<'a> fn(&'a str, &'a str) -> &'a str }
static O: [Op; 1] = [Op { cmp: |a, b| if a < b { a } else { b } }];
fn main(){ println!("{}", (O[0].cmp)("x","b")); }
//# right-tab_struct
struct Op { n: &'static str, f: for<'b> fn(&mut Vec<&'b str>, &'b str) }
static F: &[Op] = &[Op { n: "a", f: |d, s| d.push(s) }, Op { n: "b", f: |d, s| { d.clear(); d.push(s) } }];
fn main(){ let mut v = vec![]; for o in F { (o.f)(&mut v, o.n); println!("{v:?}"); } }
//# right-tab_two_kinds
struct A { f: for<'a> fn(&'a str, &'a str) -> &'a str, g: for<'a,'b> fn(&'a str, &'b str) -> &'a str }
static O: A = A { f: |a, b| if a.len() < b.len() { a } else { b }, g: |a, _| a };
fn main(){ println!("{} {}", (O.f)("x","bb"), (O.g)("x","y")); }
//# right-tab_two_structs
struct A { f: for<'a> fn(&'a str, &'a str) -> &'a str } struct B { g: for<'a,'b> fn(&'a str, &'b str) -> &'a str }
static O: (A, B) = (A { f: |a, b| if a.len() < b.len() { a } else { b }}, B{ g: |a, _| a });
fn main(){ println!("{} {}", (O.0.f)("x","bb"), (O.1.g)("x","y")); }
//# any_downcast_6
use std::any::Any;
trait Z:Any{fn a(&self)->&dyn Any;} impl<T:Any> Z for T{fn a(&self)->&dyn Any{self}}
fn main(){ let r:&'static str; { let s=String::from("gone gone gone gone"); let v:&str=&s; r=*v.a().downcast_ref::<&'static str>().unwrap(); } println!("{r}"); }
//# any_generic
use std::any::Any;
fn up<'b>(x:&'b str)->Box<dyn Any>{Box::new(x)}
fn main(){ let r:&'static str; { let s=String::from("gone gone gone gone"); r=*up(&s).downcast_ref::<&'static str>().unwrap(); } println!("{r}"); }
//# const_owner_T
use std::fmt::Debug;
trait Mk<T>{const F:fn(T)->Box<dyn Debug>;} struct S; impl<T:Debug+'static> Mk<T> for S{const F:fn(T)->Box<dyn Debug>=|x|Box::new(x);}
fn main(){ let r; { let s=String::from("gone gone gone gone"); r=(<S as Mk<&str>>::F)(&s); } println!("{r:?}"); }
//# const_send
use std::rc::Rc;
struct S<T>(T); impl<T:Send+'static> S<T>{const GO:fn(T)=|x|{std::thread::spawn(move||{let _y=x;});};}
fn main(){ (S::<Rc<u8>>::GO)(Rc::new(1)); }
//# const_thread
struct S<T>(T);
impl<T:Send+'static+AsRef<str>> S<T>{const GO:fn(T)=|x|{std::thread::spawn(move||{std::thread::sleep(std::time::Duration::from_millis(100));println!("{}",x.as_ref())});};}
fn main(){ { let s=String::from("gone gone gone gone"); (S::<&str>::GO)(&s); } let _z=String::from("other other other o"); std::thread::sleep(std::time::Duration::from_millis(300)); }
//# default_method_relies
trait Tr<'a,'b> where 'b:'a {fn m(&self,x:&'b str)->&'a str{x}} impl<'a,'b> Tr<'a,'b> for u8{}
fn main(){ let r:&'static str; { let s=String::from("gone gone gone gone"); r=<u8 as Tr<'static,'_>>::m(&1,&s); } println!("{r}"); }
//# default_method_self_6
use std::fmt::Debug;
trait Tr:Debug+Sized+'static{fn m(self)->Box<dyn Debug>{Box::new(self)}} impl<T:Debug> Tr for T{}
fn main(){ let r; { let s=String::from("gone gone gone gone"); r=(&*s).m(); } println!("{r:?}"); }
//# hide_proj
use std::fmt::Debug;
trait Tr{type O:Debug;} impl<T:Debug> Tr for (T,){type O=T;}
fn f<T:Tr>(x:T::O)->impl Debug+'static {x}
fn main(){ let r; { let s=String::from("gone gone gone gone"); r=f::<(&str,)>(&s); } println!("{r:?}"); }
//# impl_arg_go
trait Tr<'a,'b,A>{fn m(x:&'b str)->&'a str;} impl<'a,'b> Tr<'a,'b,&'a &'b u8> for u8{fn m(x:&'b str)->&'a str{x}}
fn go<'a,'b,X:Tr<'a,'b,&'a &'b u8>>(x:&'b str)->&'a str{X::m(x)}
fn main(){ let r:&'static str; { let s=String::from("gone gone gone gone"); r=go::<u8>(&s); } println!("{r}"); }
//# impl_arg_go2
trait P{type A;} struct K<'a,'b>(&'a u8,&'b u8); impl<'a,'b:'a> P for K<'a,'b>{type A=&'a &'b u8;}
trait Tr<'a,'b,A>{fn m(x:&'b str)->&'a str;} impl<'a,'b> Tr<'a,'b,&'a &'b u8> for u8{fn m(x:&'b str)->&'a str{x}}
fn go<'a,'b,Q:P,X:Tr<'a,'b,Q::A>>(x:&'b str)->&'a str{X::m(x)}
fn main(){ let r:&'static str; { let s=String::from("gone gone gone gone"); r=go::<K<'_,'_>,u8>(&s); } println!("{r}"); }
//# method_bound_control
use std::fmt::Debug;
struct S<T>(T); impl<T:Debug+'static> S<T>{fn f(x:T)->Box<dyn Debug>{Box::new(x)}}
fn main(){ let r; { let s=String::from("gone gone gone gone"); r=S::<&str>::f(&s); } println!("{r:?}"); }
//# proj_mixed_life
use std::fmt::Debug;
trait Tr<'x>{type O:Debug;} impl<'x> Tr<'x> for u8{type O=&'x str;}
fn f<'a,'b,U:Tr<'a>+Tr<'b>>(x:<U as Tr<'b>>::O,_:Option<&'a <U as Tr<'a>>::O>)->Box<dyn Debug+'a>{Box::new(x)}
fn main(){ let r: Box<dyn Debug>; { let s=String::from("gone gone gone gone"); r=f::<u8>(&s,None); } println!("{r:?}"); }
//# proj_other_known
use std::fmt::Debug;
trait Tr<X>{type O;} impl<U,X> Tr<X> for U{type O=X;}
fn f<'a,'b,U:Tr<&'b u8>+Tr<&'a u8>>(x:<U as Tr<&'a u8>>::O)->Box<dyn Debug> where <U as Tr<&'b u8>>::O:'static, <U as Tr<&'a u8>>::O:Debug { Box::new(x) }
fn main(){ let r; { let n = 5; r = f::<u8>(&n); } println!("{r:?}"); }
//# proj_ref
use std::fmt::Debug;
trait Tr<X>{type O;} impl<U,X> Tr<X> for U{type O=();}
fn f<'a,T:Debug,U:Tr<T>>(x:T,_:Option<&'a U::O>)->Box<dyn Debug+'a>{Box::new(x)}
fn main(){ let r: Box<dyn Debug>; { let s=String::from("gone gone gone gone"); r=f::<&str,u8>(&s,None); } println!("{r:?}"); }
//# proj_ref_val
use std::fmt::Debug;
trait Tr{type O:Debug;} impl<T:Debug> Tr for (T,){type O=T;} impl<T> Tr for Option<T>{type O=();}
fn f<'a,T:Tr>(x:T::O,_:Option<&'a T::O>)->Box<dyn Debug+'a>{Box::new(x)}
fn main(){ let r: Box<dyn Debug>; { let s=String::from("gone gone gone gone"); r=f::<(&str,)>(&s,None); } println!("{r:?}"); }
//# proj_struct_bound
use std::fmt::Debug; use std::marker::PhantomData;
trait Tr<X>{type O;} impl<U,X> Tr<X> for U{type O=();}
struct St<T:'static>(PhantomData<T>);
struct H<U:Tr<St<T>>,T:'static>(PhantomData<(U,T)>);
fn f<T:Debug,U:Tr<St<T>>>(x:T,_:Option<H<U,T>>)->Box<dyn Debug>{Box::new(x)}
fn main(){ let r; { let s=String::from("gone gone gone gone"); r=f::<&str,u8>(&s,None); } println!("{r:?}"); }
//# trait_ty_static
use std::fmt::Debug;
trait Tr{type O:Debug+'static;} impl<T:Debug> Tr for (T,){type O=T;}
fn f<T:Tr>(x:T::O)->Box<dyn Debug>{Box::new(x)}
fn main(){ let r; { let s=String::from("gone gone gone gone"); r=f::<(&str,)>(&s); } println!("{r:?}"); }
//# where_proj_static
use std::fmt::Debug;
trait Tr{type O:Debug;} impl<T:Debug> Tr for (T,){type O=T;}
fn f<T:Tr>(x:T::O)->Box<dyn Debug> where T::O:'static {Box::new(x)}
fn main(){ let r; { let s=String::from("gone gone gone gone"); r=f::<(&str,)>(&s); } println!("{r:?}"); }
//# auto_cycle_order
use std::rc::Rc; struct A(Option<Box<B>>,Option<Box<C>>); struct B(Option<Box<A>>); struct C(Option<Box<A>>,Rc<u8>);
fn s<T:Send>(_:T){} fn t<T:Sync>(_:&T){} fn main(){ let b=B(None); t(&b); s(b); }
//# auto_cycle_rc
use std::rc::Rc; struct A(Option<Box<B>>,Option<Rc<u8>>); struct B(Option<Box<A>>); struct C(Option<Box<B>>,Option<Box<A>>);
fn s<T:Send>(_:T){} fn main(){ s(C(None,None)); }
//# auto_generic_deep
struct N<T>(Option<Box<N<(T,T)>>>,T); fn s<T:Send>(_:T){} fn main(){ s(N(None,std::rc::Rc::new(1))); }
//# right-cloned_ext_ok
use std::collections::*; fn main(){ let s=String::from("abc"); let mut v:Vec<&str>=vec![]; { let w=[&*s,"d"]; v.extend(&w); v.extend(w.iter().cloned()); } let mut h:HashSet<u8>=HashSet::new(); h.extend(&[1,1]); let mut b:BTreeMap<u8,u8>=BTreeMap::new(); b.extend(h.iter().map(|x|(x,x))); println!("{v:?} {b:?}"); }
//# components_gone
use std::path::*; fn main(){ let c; { let p=PathBuf::from("/aaaaaaaaaaaaaaaaaaaaaaaaa/b"); c=p.components().next_back(); } println!("{c:?}"); }
//# condvar_other
use std::sync::*; fn main(){ let m=Mutex::new(1); let c=Condvar::new(); let g=m.lock().unwrap(); let r=&*g; let g2=c.wait(g); println!("{r}"); drop(g2); }
//# right-const_drop_ref
const T:&Vec<u8>=&Vec::new(); const Q:&Option<String>=&Some(String::new()); fn main(){println!("{T:?}{Q:?}")}
//# const_mut
const M:&mut u32=&mut 5; fn main(){*M=6}
//# right-const_stay
const T:&[&[&str]]=&[&["a",&*"b"],&[]]; const U:&(u8,&[u8;2])=&(1,&[1+1,3]); static W:&Option<&str>=&Some("w"); fn main(){println!("{T:?}{U:?}{W:?}")}
//# copied_gone
fn main(){ let mut v:Vec<&str>=vec![]; { let s=String::from("gone gone gone gone"); let w=[&*s]; v.extend(&w); v.extend(w.iter().copied()); } println!("{v:?}"); }
//# right-drops_assign
struct D(&'static str); impl Drop for D{fn drop(&mut self){println!("d {}",self.0)}} struct H{d:D,v:Vec<D>} fn take(h:&mut H)->D{std::mem::replace(&mut h.d,D("new"))} fn main(){let mut h=H{d:D("a"),v:vec![D("v")]}; let r=&mut h; r.v[0]=take(r); r.d=D("z"); println!("end")}
//# leak_short
fn main(){ let r:&'static mut &'static str; { let s=String::from("gone gone gone gone"); r=Box::leak(Box::new(&*s)); } println!("{r}"); }
//# leak_vec
fn main(){ let r:&'static [&str]; { let s=String::from("gone gone gone gone"); r=vec![&*s].leak(); } println!("{r:?}"); }
//# rw_variance
use std::sync::*; fn put<'a>(m:&RwLock<Vec<&'a str>>,s:&'a str){m.write().unwrap().push(s)} fn main(){ let m:RwLock<Vec<&str>>=RwLock::new(vec![]); { let s=String::from("gone gone gone"); put(&m,&s); } println!("{:?}",m.read().unwrap()); }
//# rw_write_two
use std::sync::*; fn main(){ let m=RwLock::new(vec![1]); let r; { let g=m.read().unwrap(); r=&g[0]; } m.write().unwrap().clear(); println!("{r}"); }
//# scope_guard
use std::sync::Mutex; fn main(){ let m=Mutex::new(1); std::thread::scope(|s|{ let g=m.lock().unwrap(); s.spawn(move||println!("{}",*g)); }); }
//# scope_leak_ref
fn main(){ let mut k:Option<&i32>=None; std::thread::scope(|s|{ let x=5; let h=s.spawn(||&x); k=Some(h.join().unwrap()); }); println!("{k:?}"); }
//# right-scope_ok
fn main(){ let mut v=vec![1,2,3]; let mut n=0; std::thread::scope(|s|{ let h=s.spawn(||v.iter().sum::<i32>()); n=h.join().unwrap(); }); v.push(n); println!("{v:?}"); let (a,b)=v.split_at_mut(2); std::thread::scope(|s|{s.spawn(||a[0]=9);s.spawn(||b[0]=8);}); println!("{v:?}"); }
//# scope_race
fn main(){ let mut n=0; std::thread::scope(|s|{ s.spawn(||n+=1); s.spawn(||n+=1); }); println!("{n}"); }
//# right-shifts
fn sh(a:u32,b:u32)->(u32,u32,i32){(a.wrapping_shl(b),a.wrapping_shr(b),(a as i32).wrapping_shr(b))} fn main(){println!("{:?} {:?} {}",sh(0x80000001,33),sh(5,64),1u8.wrapping_shl(9)); println!("{:?}",5u32.checked_shl(32));}
//# static_cell_6
use std::cell::Cell; static S:Cell<u8>=Cell::new(1); fn main(){S.set(2)}
//# static_dyn
trait T{} impl T for std::cell::Cell<u8>{} static S:&dyn T=&3u8; impl T for u8{} fn main(){}
//# right-static_loops
struct N{n:u32,next:Option<&'static N>} static A:N=N{n:1,next:Some(&B)}; static B:N=N{n:2,next:Some(&A)}; fn main(){ let mut p=&A; let mut t=0; for _ in 0..5{t=t*10+p.n;p=p.next.unwrap();} println!("{t}"); }
//# static_rc_fn
use std::rc::Rc; static S:Option<Rc<u8>>=None; fn main(){}
//# right-cache_iter
struct Pairs<'a,I:Iterator>{last:Option<&'a I::Item>} impl<'a,I:Iterator> Pairs<'a,I>{ fn after(x:&'a I::Item,log:&I::Item)->Option<Self> where I::Item:std::fmt::Debug { println!("{log:?}"); Some(Pairs{last:Some(x)}) } } fn main(){println!("{}",Pairs::<std::vec::IntoIter<u8>>::after(&1,&2).unwrap().last.unwrap())}
//# right-cb_table
type Pick=for<'a> fn(&'a str,&'a str)->&'a str; type First=for<'a,'b> fn(&'a str,&'b str)->&'a str;
struct Cmd{pick:Pick,first:First} static ALL:&[Cmd]=&[Cmd{pick:|a,b|if a<b{a}else{b},first:|a,_|a}]; fn main(){println!("{}{}",(ALL[0].pick)("a","b"),(ALL[0].first)("a","b"))}
//# right-cb_vec
struct Cmd{f:for<'b> fn(&mut Vec<&'b str>,&'b str),g:for<'a,'b> fn(&mut Vec<&'a str>,&'b str)} static ALL:&[Cmd]=&[Cmd{f:|v,s|v.push(s),g:|v,_|{v.pop();}}]; fn main(){let mut v=vec![];(ALL[0].f)(&mut v,"a");(ALL[0].f)(&mut v,"b");(ALL[0].g)(&mut v,"");println!("{v:?}")}
//# const_send_min
use std::rc::Rc; struct S<T>(T);
impl<T:Send+Clone+'static> S<T>{const GO:fn(T)=|x|{std::thread::spawn(move||{for _ in 0..3000000{let _=x.clone();}});};}
fn main(){ let r=Rc::new(1); (S::<Rc<u8>>::GO)(r.clone()); for _ in 0..3000000{let _=r.clone();} std::thread::sleep(std::time::Duration::from_millis(300)); println!("{}",Rc::strong_count(&r)); }
//# right-parser_like
trait Tok{type K:PartialEq;} struct C; impl Tok for C{type K=char;}
struct Rule<'r,T:Tok>{want:&'r T::K} impl<'r,T:Tok> Rule<'r,T>{ fn fits(&self,k:&T::K)->bool{self.want==k} fn other<'n>(&self,k:&'n T::K)->Rule<'n,T>{Rule{want:k}} } fn main(){let r=Rule::<C>{want:&'a'};println!("{}",r.other(&'b').fits(&'b'))}
//# trait_unsat_const
struct S<T>(T); impl<T:Copy> S<T>{const N:u32=1;} fn main(){println!("{}",S::<String>::N)}
//# right-two_flows
trait Tr{type O;} impl Tr for u8{type O=u8;}
fn f<'a,'b,T:Tr>(a:&'a T::O,b:&'b T::O)->&'b T::O{ let _=a; std::convert::identity(b) } fn main(){println!("{}",f::<u8>(&1,&2))}
//# box_dyn_fn
fn mk<'a>(x:&'a str)->Box<dyn Fn(&str)->&'a str+'a>{Box::new(move|_|x)} fn main(){let r;{let s=String::from("gone gone gone gone");let f=mk(&s);r=f("a");}println!("{r}")}
//# closure_param_implied
fn c<'a,'b,F:Fn(&'a &'b str)->&'a str>(f:F,x:&'a &'b str)->&'a str{f(x)} fn main(){let r;{let s=String::from("gone gone gone gone");let q:&str=&s;r=c(|x|*x,&q);}println!("{r}")}
//# gat_escape
trait It{type I<'a>:AsRef<str> where Self:'a; fn nx<'a>(&'a self)->Self::I<'a>;} impl It for String{type I<'a>=&'a str; fn nx<'a>(&'a self)->&'a str{self}}
fn f<X:It+'static>(x:X)->X::I<'static>{let r=x.nx(); r} fn main(){println!("{}",f(String::from("gone gone gone")).as_ref())}
//# right-gat_ok
trait It{type I<'a> where Self:'a; fn nx<'a>(&'a mut self)->Option<Self::I<'a>>;} struct W(Vec<u8>,usize); impl It for W{type I<'a>=&'a mut [u8]; fn nx<'a>(&'a mut self)->Option<&'a mut [u8]>{self.1+=1;if self.1>2{None}else{Some(&mut self.0)}}}
fn all<X:It>(x:&mut X)->u32{let mut n=0;while let Some(_i)=x.nx(){n+=1}n} fn main(){println!("{}",all(&mut W(vec![1],0)))}
//# hrtb_all
fn ap<'b,F>(f:F)->&'static str where F:for<'c> Fn(&'c &'b str)->&'b str{let s=String::from("gone gone gone gone");let q:&'static str="q";let r=f(&q);let _=s;r} fn main(){println!("{}",ap(|x|*x))}
//# iter_state
trait It{type I<'a> where Self:'a; fn nx<'a>(&'a mut self)->Option<Self::I<'a>>;} struct W(Vec<u8>); impl It for W{type I<'a>=&'a mut [u8]; fn nx<'a>(&'a mut self)->Option<&'a mut [u8]>{Some(&mut self.0)}}
fn two<X:It>(x:&mut X){let a=x.nx();let b=x.nx();drop(a);drop(b);} fn main(){}
//# proj_box_other
use std::fmt::Debug; trait Tr{type O:Debug;} impl<'x> Tr for &'x u8{type O=&'x u8;}
fn f<'a,'b,T:Tr>(x:&'a T::O,y:T::O,_:&'b u8)->Box<dyn Debug+'b>{Box::new(y)} fn main(){}
//# proj_from_first
trait Tr{type O;} impl Tr for u8{type O=String;}
fn f<'a,'b,T:Tr>(x:&'a T::O,y:&'b T::O)->&'a T::O{y} fn main(){let k=String::from("k");let r;{let s=String::from("gone gone gone gone");r=f::<u8>(&k,&s);}println!("{r}");}
//# proj_nested_leak
use std::fmt::Debug; trait Tr{type O;} trait M<X>{type Z:Debug;} impl<T> Tr for (T,){type O=u8;} impl<T,X:Debug> M<X> for T{type Z=X;}
fn f<'a,T:Debug,U:M<T>>(_:Option<&'a U::Z>,y:T)->Box<dyn Debug+'a>{Box::new(y)}
fn main(){let r:Box<dyn Debug>;{let s=String::from("gone gone gone gone");r=f::<&str,u8>(None,&s);}println!("{r:?}");}
//# proj_pair_leak
use std::fmt::Debug; trait Tr{type O:Debug;type P:Debug;} impl<T:Debug,U:Debug> Tr for (T,U){type O=T;type P=U;}
fn f<'a,T:Tr>(_:Option<&'a T::O>,y:T::P)->Box<dyn Debug+'a>{Box::new(y)}
fn main(){let r:Box<dyn Debug>;{let s=String::from("gone gone gone gone");r=f::<(u8,&str)>(None,&s);}println!("{r:?}");}
//# proj_static_escape
trait Tr{type O;} impl<T> Tr for (T,){type O=T;}
fn f<T:Tr>(x:&T::O)->&'static T::O where T::O:'static {x} fn main(){}
//# th_static_t
fn f<T:Send+'static>(x:T){std::thread::spawn(move||{let _=x;});} fn g<'a>(s:&'a str){f(s)} fn main(){}
//# through_alias
struct S{v:Vec<u32>,n:usize} impl S{fn m(&mut self,a:&u32,n:usize)->u32{self.v.clear();self.v.shrink_to_fit();*a+n as u32}} fn main(){let mut s=S{v:vec![1,2],n:0};let r=&mut s;let k=&r.v[1];println!("{}",r.m(k,r.n))}
//# through_val
struct S{v:Vec<Vec<u32>>} fn f(s:&mut S,x:Vec<u32>){s.v.clear();println!("{x:?}")} fn main(){let mut s=S{v:vec![vec![1]]};let r=&mut s;f(r,r.v[0])}
//# dynfn_lastlock
static F:std::sync::OnceLock<Box<dyn for<'a,'b> Fn(&'a str,&'b str)->&'a str+Send+Sync>>=std::sync::OnceLock::new(); fn main(){let _=F.set(Box::new(|_,b|b));let r;{let s=String::from("gone gone gone gone");r=F.get().unwrap()("a",&s);}println!("{r}")}
//# dynfn_ret
fn mk()->Box<dyn for<'a,'b> Fn(&'a str,&'b str)->&'a str>{Box::new(|_,b|b)} fn main(){let r;{let s=String::from("gone gone gone gone");r=mk()("a",&s);}println!("{r}")}
//# dynfn_static_const
const F:&(dyn for<'a,'b> Fn(&'a str,&'b str)->&'a str+Sync)=&|_,b|b; fn main(){let r;{let s=String::from("gone gone gone gone");r=F("a",&s);}println!("{r}")}
//# dynfn_struct
struct H{f:Box<dyn for<'a,'b> Fn(&'a str,&'b str)->&'a str>} fn main(){let h=H{f:Box::new(|_,b|b)};let r;{let s=String::from("gone gone gone gone");r=(h.f)("a",&s);}println!("{r}")}
//# dynfn_use
fn main(){let f:Box<dyn for<'a,'b> Fn(&'a str,&'b str)->&'a str>=Box::new(|_,b|b);let r;{let s=String::from("gone gone gone gone");r=f("a",&s);}println!("{r}")}
//# fnptr_let_wrong
fn main(){let f:for<'a,'b> fn(&'a str,&'b str)->&'a str=|_,b|b;let r;{let s=String::from("gone gone gone gone");r=f("a",&s);}println!("{r}")}
//# right-said_wrong_hint
struct Far{g:for<'a,'b> fn(&'a str,&'b str)->&'a str} fn main(){let _h:Option<Far>=None;let f:for<'a,'b> fn(&'a str,&'b str)->&'b str=|_,b|b;println!("{}",f("a","b"))}
//# right-generic_static
use std::{fmt::Debug, collections::HashMap, hash::Hash};
struct W<T>(T);
trait Job: 'static { type O: Debug; fn go(self) -> Self::O; }
impl<T: Debug + 'static> Job for W<T> { type O = Box<dyn Debug>; fn go(self) -> Self::O { Box::new(self.0) } }
trait Tr<T: 'static> { fn put(&mut self, t: T); }
impl<T: 'static> Tr<T> for Vec<T> { fn put(&mut self, t: T) { self.push(t) } }
fn all<T: Debug + 'static>(x: Vec<T>) -> Vec<Box<dyn Debug>> { let mut v: Box<dyn Tr<T>> = Box::new(vec![]); let mut o: Vec<Box<dyn Debug>> = vec![]; for t in x { o.push(Box::new(W(t).go())); } let _ = &mut v; o }
fn count<K: Eq + Hash + Clone, I: IntoIterator<Item = K>>(i: I) -> HashMap<K, usize> { let mut m = HashMap::new(); for k in i { *m.entry(k).or_insert(0) += 1; } m }
fn twice<T, F: Fn(&T) -> T>(f: F) -> impl Fn(&T) -> T { move |x| f(&f(x)) }
struct S<T>(T); impl<T: Copy + 'static> S<T> { const F: fn(T) -> Box<dyn Fn() -> T> = |x| Box::new(move || x); }
fn use_it<T: Copy + 'static>(x: T) -> T { (S::<T>::F)(x)() }
fn main() { println!("{:?} {:?} {} {}", all(vec![1, 2]), count("aab".chars())[&'a'], twice(|x: &i32| x * 3)(&2), use_it(7)); }
//# const_generic_6
use std::fmt::Debug;
struct S<T>(T); impl<T: Debug + 'static> S<T> { const F: fn(T) -> Box<dyn Debug> = |x| Box::new(x); }
fn g<T: Debug>(x: T) -> Box<dyn Debug> { (S::<T>::F)(x) }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = g(&s); } println!("{r:?}"); }
//# dyn_super
use std::fmt::Debug;
trait Tr<T:'static>{} trait Sub<T: 'static>: Tr<T> {}
fn f<T:Debug, U:Sub<T>+?Sized>(x:T)->Box<dyn Debug> { Box::new(x) }
fn g<T:Debug>(x:T)->Box<dyn Debug> { f::<T, dyn Sub<T>>(x) }
fn main(){ let r; { let s = String::from("gone gone gone gone"); r = g(&s); } println!("{r:?}"); }
//# param_impl
use std::fmt::Debug;
struct W<T>(T);
trait Job: 'static { fn go(self) -> Box<dyn Debug>; }
impl<T: Debug + 'static> Job for W<T> { fn go(self) -> Box<dyn Debug> { Box::new(self.0) } }
fn f<J: Job>(x: J) -> Box<dyn Debug> { x.go() }
fn g<T: Debug>(x: T) -> Box<dyn Debug> { f(W(x)) }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = g(&s); } println!("{r:?}"); }
//# param_impl2
use std::fmt::Debug;
struct W<T>(T);
trait Job { fn go(self) -> Box<dyn Debug>; }
impl<T: Debug + 'static> Job for W<T> { fn go(self) -> Box<dyn Debug> { Box::new(self.0) } }
fn f<J: Job>(x: J) -> Box<dyn Debug> { x.go() }
fn g<T: Debug>(x: T) -> Box<dyn Debug> { f(W(x)) }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = g(&s); } println!("{r:?}"); }
//# param_impl3
use std::fmt::Debug;
struct W<T>(T);
trait Job { type O: Debug; fn go(self) -> Self::O; }
impl<T: Debug + 'static> Job for W<T> { type O = Box<dyn Debug>; fn go(self) -> Box<dyn Debug> { Box::new(self.0) } }
fn g<T: Debug>(x: T) -> Box<dyn Debug> { W(x).go() }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = g(&s); } println!("{r:?}"); }
//# any_type_of
use std::fmt::Debug;
trait Tr { type O<'x>: Debug; fn mk<'x>(x: &'x str) -> Self::O<'x>; }
impl Tr for u8 { type O<'x> = &'x str; fn mk<'x>(x: &'x str) -> &'x str { x } }
trait Within<'v> { fn keep(self) -> Box<dyn Debug + 'v>; }
impl<'v, U: Debug + 'v> Within<'v> for U { fn keep(self) -> Box<dyn Debug + 'v> { Box::new(self) } }
fn g<'v, T: Tr>() -> Box<dyn Debug + 'v> where for<'x> T::O<'x>: Within<'v> { let s = String::from("gone gone gone gone"); T::mk(&s).keep() }
fn h<T: Tr>() { let b = g::<T>(); let _z = String::from("other other other o"); println!("{b:?}"); }
fn main() { h::<u8>() }
//# any_type_send
use std::{fmt::Debug, sync::{Arc, Mutex}, cell::Cell};
trait Tr<'x> { type O; fn mk(x: &'x Cell<u64>) -> Self::O; fn see(o: &Self::O) -> u64; }
impl<'x> Tr<'x> for u8 { type O = &'x Cell<u64>; fn mk(x: &'x Cell<u64>) -> &'x Cell<u64> { x } fn see(o: &&'x Cell<u64>) -> u64 { o.get() } }
trait Within<'v> { fn keep<'w>(self) -> Box<dyn Fn() + 'v> where Self: Sized; }
impl<'v, U: 'v> Within<'v> for U { fn keep<'w>(self) -> Box<dyn Fn() + 'v> { Box::new(move || { let _ = &self; }) } }
fn g<'v, T>() -> Box<dyn Fn() + 'v> where T: for<'x> Tr<'x>, for<'x> <T as Tr<'x>>::O: Within<'v> { let s = Cell::new(1); T::mk(&s).keep() }
fn h<T: for<'x> Tr<'x>>() { let b = g::<T>(); b(); }
fn main() { h::<u8>() }
//# dyn_asks
use std::fmt::Debug;
trait Tr { type A: Debug + 'static; }
fn q<U: Tr + ?Sized>(x: U::A) -> Box<dyn Debug> { Box::new(x) }
fn k<T: Debug, U: Tr<A = T> + ?Sized>(x: T) -> Box<dyn Debug> { q::<U>(x) }
fn main() { let r; { let s = String::from("gone gone gone gone"); r = k::<&str, dyn Tr<A = &str>>(&s); } println!("{r:?}"); }
//# method_asks
use std::fmt::Debug;
trait S: Debug { fn b(self) -> Box<dyn Debug>; }
impl<T: Debug + 'static> S for T { fn b(self) -> Box<dyn Debug> { Box::new(self) } }
trait Job { fn go<U: Debug>(u: U) -> Box<dyn Debug>; }
struct W;
impl Job for W { fn go<U: Debug + S>(u: U) -> Box<dyn Debug> { u.b() } }
fn g<J: Job>() -> Box<dyn Debug> { let s = String::from("gone gone gone gone"); J::go(s.as_str()) }
fn main() { println!("{:?}", g::<W>()); }
//# inferred_error
use std::fmt::Debug;
trait De<'de>: Sized { type Error; fn de(s: &'de str) -> Result<Self, Self::Error>; }
fn get<'de, T: De<'de>>(s: &'de str) -> Result<T, Box<dyn Debug>> where T::Error: Debug {
    match T::de(s) { Ok(x) => Ok(x), Err(e) => Err(Box::new(e)) }
}
//# closure_type_of
use std::fmt::Debug;
fn boxed<'a, I: Iterator>(x: Option<I::Item>) -> Option<Box<dyn Debug + 'a>> where I::Item: Debug { x.map(|x| Box::new(x) as Box<dyn Debug + 'a>) }
//# right-any_type_known
use std::fmt::Debug;
trait Tr<'x> { type O: Debug; fn mk(x: &'x str) -> Self::O; }
impl<'x> Tr<'x> for u8 { type O = usize; fn mk(x: &'x str) -> usize { x.len() } }
trait Within<'v> { fn keep(self) -> Box<dyn Debug + 'v>; }
impl<'v, U: Debug + 'v> Within<'v> for U { fn keep(self) -> Box<dyn Debug + 'v> { Box::new(self) } }
fn g<'v, T>() -> Box<dyn Debug + 'v> where T: for<'x> Tr<'x>, for<'x> <T as Tr<'x>>::O: Within<'v> { let s = String::from("gone gone gone gone"); T::mk(&s).keep() }
fn main() { let b = g::<u8>(); println!("{b:?}"); }
//# right-fn_two_places
fn a(f: fn(&'static str) -> usize) -> usize { f("abc") }
fn b(f: fn(&str) -> usize) -> usize { let s = String::from("ab"); f(&s) }
struct Tool { run: fn(&'static str) -> usize }
fn main() {
    let f: fn(&str) -> usize = |s| s.len();
    println!("{} {}", a(f), b(f));
    { let s = String::from("abc"); println!("{}", f(&s)); }
    let t = Tool { run: f }; println!("{}", (t.run)("x"));
}
//# right-closure_type_of
use std::fmt::Debug;
fn a<'a, I: Iterator>(x: Option<&'a I::Item>) -> Option<&'a dyn Debug> where I::Item: Debug { x.map(|x| x as &dyn Debug) }
fn b<'a, I: Iterator>(x: Option<&'a I::Item>) -> Option<Box<dyn Debug + 'a>> where I::Item: Debug { x.map(|x| Box::new(x) as Box<dyn Debug + 'a>) }
fn c<'a, I: Iterator>(x: &'a I::Item) -> Box<dyn Debug + 'a> where I::Item: Debug { let c = move || -> Box<dyn Debug + 'a> { Box::new(x) }; c() }
fn main() { type I = std::vec::IntoIter<u8>; println!("{:?} {:?} {:?}", a::<I>(Some(&1)), b::<I>(Some(&2)), c::<I>(&3)); }
//# right-inferred_error
use std::fmt::Debug;
trait De<'de>: Sized { type Error; fn de(s: &'de str) -> Result<Self, Self::Error>; }
impl<'de> De<'de> for &'de str { type Error = usize; fn de(s: &'de str) -> Result<Self, usize> { if s.len() > 2 { Err(s.len()) } else { Ok(s) } } }
fn get<'de, T: De<'de>>(s: &'de str) -> Result<T, Box<dyn Debug>> where T::Error: Debug + 'static {
    match T::de(s) { Ok(x) => Ok(x), Err(e) => Err(Box::new(e)) }
}
fn main() { println!("{:?} {:?}", get::<&str>("ab"), get::<&str>("abc")); }
//# right-type_of_type_of
use std::{fmt::Debug, ops::Deref};
fn f<'a, I: Iterator>(x: &'a I::Item) -> Box<dyn Debug + 'a> where I::Item: Deref, <I::Item as Deref>::Target: Debug + Sized { let t = x.deref(); Box::new(t) }
fn main() { println!("{:?}", f::<std::vec::IntoIter<Box<u8>>>(&Box::new(5))); }
//# struct_holds_static_only
trait Long {}
impl Long for &'static u8 {}
struct Holds<T: Long>(T);
struct Has<'a>(Holds<&'a u8>);
//# impl_type_lasts
trait Kept { type X: 'static; }
impl<'a> Kept for &'a u8 { type X = &'a u8; }
//# proj_said_for_another
use std::fmt::Debug;
trait Tr<X>{type O;} impl<U,X> Tr<X> for U{type O=X;}
fn f<'a,'b,U:Tr<&'b u8>>(x:<U as Tr<&'b u8>>::O,_:Option<&'a <U as Tr<&'a u8>>::O>)->Box<dyn std::any::Any> where <U as Tr<&'b u8>>::O:'static { Box::new(x) }
fn main(){}
//# type_lasts_by_param
trait Job<'a> { type R: 'a; }
impl<'a, T> Job<'a> for Vec<T> { type R = T; }
//# type_lasts_by_life
trait Job<'a> { type R: 'a; }
impl<'a, 'b> Job<'a> for &'b u8 { type R = &'b u8; }
//# type_of_param_shown
use std::fmt::Debug;
trait Job<'a> { type R: Debug + 'a; fn go(self) -> Self::R; }
struct W<T>(T);
impl<'a, T: Debug> Job<'a> for W<T> { type R = T; fn go(self) -> T { self.0 } }
fn main() {}
//# impl_args_of_a_trait_type
// The impl counts on it that what it's for can exist, and `'static` for both says that `'a` lasts forever.
trait Wit<'a, 'b> { type O; }
struct U;
struct Pair<'a, 'b>(Option<&'a &'b u8>);
impl<'a, 'b: 'a> Wit<'a, 'b> for U { type O = Pair<'a, 'b>; }
trait Go<W> { fn go(self) -> &'static u8; }
impl<'a> Go<Option<<U as Wit<'static, 'a>>::O>> for &'a u8 { fn go(self) -> &'static u8 { self } }
fn g<'a>(x: &'a u8) -> &'static u8 { Go::<Option<<U as Wit<'static, 'a>>::O>>::go(x) }
//# send_only_for_static
struct W<T>(T, *const u8);
trait Fo {}
impl Fo for &'static str {}
unsafe impl<T: Fo> Send for W<T> {}
//# own_type_of_gat_can_exist
trait T { type X<'a> where Self: 'a; type Y; }
struct S<'b>(&'b u8);
impl<'b> T for S<'b> { type X<'a> = &'a u8 where Self: 'a; type Y = &'static &'b u8; }
//# right-lasts_as_long_as_a_trait_says
use std::fmt::Debug;
trait P<'a> { type Out: Debug + 'a; fn go(&self, s: &'a str) -> Self::Out; }
struct U; impl<'a> P<'a> for U { type Out = &'a str; fn go(&self, s: &'a str) -> &'a str { s } }
fn f<'a, T: P<'a>>(t: &T, s: &'a str) -> Box<dyn Debug + 'a> { let o = t.go(s); Box::new(o) }
fn g<T>(t: &T) -> usize where T: for<'a> P<'a> { let s = String::from("abc"); let o = t.go(&s); let b: Box<dyn Debug + '_> = Box::new(o); format!("{b:?}").len() }
fn main() { println!("{:?} {}", f(&U, "x"), g(&U)); }
//# right-copied_if_its_type_is
trait Fo {}
impl Fo for u8 {}
trait Q { type O; }
impl Q for u8 { type O = u8; }
#[derive(Clone, Copy)]
struct A<T: Fo>(T);
#[derive(Clone, Copy)]
struct B<'a, T: Fo + 'a>(&'a T);
struct E<T: Q>(T, T::O);
impl<T: Q> Copy for E<T> where T: Copy, T::O: Copy {}
impl<T: Q> Clone for E<T> where T: Copy, T::O: Copy { fn clone(&self) -> Self { *self } }
struct F<T: Q>(T, *const u8);
unsafe impl<T: Q> Send for F<T> where T::O: Send {}
fn main() {
    let a = A(1u8);
    let b = a;
    let c = B(&a.0);
    let d = c;
    let e = E(2u8, 3u8);
    let g = e;
    let f = F(4u8, std::ptr::null());
    std::thread::scope(|s| { s.spawn(move || { let f = f; println!("{}", f.0) }); });
    println!("{} {} {} {} {}", b.0, c.0, d.0, e.0, g.1);
}
//# said_let
fn main() { let s = String::from("a"); let x: &'static str = &s; println!("{x}"); }
//# said_let_later
fn main() { let s = String::from("a"); let x: &'static str; x = &s; println!("{x}"); }
//# said_let_no_value
fn f<'a>(s: &'a str) { let _: &'static str = s; } fn main() { f("a") }
//# said_let_pattern
fn f<'a>(s: &'a str) { let (a, _): (&'static str, u8) = (s, 1); println!("{a}"); } fn main() { f("a") }
//# said_let_of_a_place
fn f<'a>(t: (&'a str, u8)) { let (a, _): (&'static str, u8) = t; println!("{a}"); } fn main() { f(("a", 1)) }
//# said_let_is_no_more
fn f<'a>(_: &'a str) -> &'static str { let x: &'a str = "a"; x } fn main() { println!("{}", f("b")) }
//# said_let_for_the_function
fn f<'a, 'b>(_: &'a str, b: &'b str) { let x: &'a str = b; println!("{x}"); } fn main() { f("b", "c") }
//# said_let_with_a_hole
fn f(s: &str) { let v: Vec<(&'static str, _)> = vec![(s, 1)]; println!("{}", v.len()); } fn main() { f("b") }
//# said_let_by_alias
type S = &'static str; fn f(s: &str) { let v: S = s; println!("{v}"); } fn main() { f("b") }
//# said_let_dyn
fn f(s: &str) { let v: Box<dyn std::fmt::Debug + 'static> = Box::new(s); println!("{v:?}"); } fn main() { f("b") }
//# said_let_fn
fn f<'a>(s: &'a str) { let g: fn(&'static str) -> usize = |s| s.len(); println!("{}", g(s)); } fn main() { f("b") }
//# said_let_struct
struct W<'a>(&'a str); fn f(s: &str) { let v: W<'static> = W(s); println!("{}", v.0); } fn main() { f("b") }
//# said_let_else
fn f(s: Option<&str>) { let Some(x): Option<&'static str> = s else { return }; println!("{x}"); } fn main() { f(None) }
//# said_let_mut
fn f(s: &str) { let mut x: Option<&'static str> = None; println!("{x:?}"); x = Some(s); println!("{x:?}"); } fn main() { f("b") }
//# said_cast
fn f(s: &str) { let x = s as &'static str; println!("{x}"); } fn main() { f("b") }
//# said_cast_dyn
fn f(s: &String) { let x = s as &'static dyn std::fmt::Debug; println!("{x:?}"); } fn main() { f(&String::new()) }
//# said_cast_ptr
struct W<'a>(&'a str); fn f(s: &W) { let x = s as *const W<'static>; println!("{}", x.is_null()); } fn main() { f(&W("a")) }
//# said_turbofish
fn id<T>(t: T) -> T { t } fn f(s: &str) { println!("{}", id::<&'static str>(s)); } fn main() { f("b") }
//# said_turbofish_life
fn id<'a: 'a>(t: &'a str) -> &'a str { t } fn f(s: &str) { println!("{}", id::<'static>(s)); } fn main() { f("b") }
//# said_turbofish_method
fn f(s: &str) { let v = Some(s).into_iter().collect::<Vec<&'static str>>(); println!("{v:?}"); } fn main() { f("b") }
//# said_turbofish_value more
fn id<T>(t: T) -> T { t } fn f(s: &str) { let g = id::<&'static str>; println!("{}", g(s)); } fn main() { f("b") }
//# said_type_before_name
fn f(s: &str) { let c = std::cell::Cell::<&'static str>::new("a"); c.set(s); println!("{}", c.get()); } fn main() { f("b") }
//# said_type_before_name_life
struct W<'a>(&'a str); impl<'a> W<'a> { fn new(s: &'a str) -> W<'a> { W(s) } } fn f(s: &str) { println!("{}", W::<'static>::new(s).0); } fn main() { f("b") }
//# said_type_before_name_value more
struct W<T>(T); impl<T> W<T> { fn new(s: T) -> W<T> { W(s) } } fn f(s: &str) { let g = W::<&'static str>::new; println!("{}", g(s).0); } fn main() { f("b") }
//# said_self
struct W<'a>(&'a str); impl<'a> W<'a> { fn new(s: &'a str) -> W<'a> { W(s) } fn other(&self, s: &str) -> usize { Self::new(s).0.len() } } fn main() { println!("{}", W("a").other("b")); }
//# said_self_made
struct W<'a>(&'a str); impl<'a> W<'a> { fn other(&self, s: &str) -> usize { Self(s).0.len() } } fn main() { println!("{}", W("a").other("b")); }
//# said_self_fields
struct W<'a> { s: &'a str } impl<'a> W<'a> { fn other(&self, s: &str) -> usize { Self { s }.s.len() } } fn main() { println!("{}", W { s: "a" }.other("b")); }
//# said_trait
trait T<X> { fn go(self) -> usize; } impl<X> T<X> for X { fn go(self) -> usize { 1 } } fn f(s: &str) -> usize { <&str as T<&'static str>>::go(s) } fn main() { println!("{}", f("b")); }
//# said_trait_me
trait T { fn go(self) -> usize; } impl<X> T for X { fn go(self) -> usize { 1 } } fn f(s: &str) -> usize { <&'static str as T>::go(s) } fn main() { println!("{}", f("b")); }
//# said_ctor
fn f(s: &str) { println!("{:?}", Some::<&'static str>(s)); } fn main() { f("b") }
//# said_ctor_enum
fn f(s: &str) { println!("{:?}", Option::<&'static str>::Some(s)); } fn main() { f("b") }
//# said_ctor_value
fn f(s: &str) { println!("{:?}", Some(s).map(Some::<&'static str>)); } fn main() { f("b") }
//# said_fields
struct W<'a> { s: &'a str } fn f(s: &str) { println!("{}", W::<'static> { s }.s); } fn main() { f("b") }
//# said_const
struct H<'a>(&'a str); impl<'a> H<'a> { const E: &'a str = "e"; fn s(&self) -> &'static str { Self::E } } fn main() { println!("{}{}", H("a").s(), H("a").0); }
//# said_const_trait
trait K { const E: Self; } impl<'a> K for &'a str { const E: &'a str = "e"; } fn f<'a>(_: &'a str) -> &'static str { <&'a str as K>::E } fn main() { println!("{}", f("b")); }
//# said_const_item
fn main() { const N: u8 = 1; const F: fn(&'static u8) -> u8 = |x| *x; let y = N; println!("{}", F(&y)); }
//# said_closure_param
fn f(s: &str) { let g = |x: &'static str| x.len(); println!("{}", g(s)); } fn main() { f("b") }
//# said_closure_param_life
fn f<'a>(a: &'a str) { let g = |x: &'a str| x.len(); { let s = String::from("a"); println!("{}", g(&s)); } println!("{a}"); } fn main() { f("b") }
//# said_closure_param_any
fn call(f: impl Fn(&str) -> usize) -> usize { f(&String::new()) } fn main() { println!("{}", call(|x: &'static str| x.len())); }
//# said_closure_result
fn call<F: Fn() -> R + 'static, R: 'static>(f: F) -> R { f() } fn foo<'a>(_: &'a u8) -> &'static u8 { let c = || -> &'a u8 { &5 }; call(c) } fn main() { println!("{}", foo(&1)); }
//# said_closure_result_inside
fn f(s: &str) { let g = || -> &'static str { s }; println!("{}", g()); } fn main() { f("b") }
//# said_closure_let
fn f(s: &str) { let g = || { let x: &'static str = s; x.len() }; println!("{}", g()); } fn main() { f("b") }
//# said_in_const
const N: usize = { let x = 1u8; let y: &'static u8 = &x; *y as usize }; fn main() { println!("{N}"); }
//# said_unknown
fn main() { let x: &'q str = "a"; println!("{x}"); }
//# said_size
struct W<T>(T); fn f<T: 'static>(_: T) -> usize { 1 } fn g(s: &str) -> usize { f::<W<&'static str>>(W(s)) } fn main() { println!("{}", g("b")); }
//# said_turbofish_given_on
fn id<T>(t: T) -> T { t } fn f(s: &str) { println!("{:?}", Some(s).map(id::<&'static str>)); } fn main() { f("b") }
//# said_turbofish_life_given_on more
fn id<'a: 'a>(t: &'a str) -> &'a str { t } fn f(s: &str) { println!("{:?}", Some(s).map(id::<'static>)); } fn main() { f("b") }
//# said_closure_param_with_a_hole
fn f(s: &str) { let g = |x: (&'static str, _)| x.0.len() + x.1; println!("{}", g((s, 1usize))); } fn main() { f("b") }
//# fn_pointer_to_another
fn f<'a, 'b>(_: Option<&'a &'b u8>, x: &'b str) -> &'a str { x }
fn long<'x>(s: &'x str) -> &'static str {
    let p: for<'a, 'b> fn(Option<&'a &'b u8>, &'b str) -> &'a str = f;
    let g: fn(Option<&'static &'static u8>, &'x str) -> &'static str = p;
    g(None, s)
}
fn main() { println!("{}", long(&String::from("a"))); }
//# right-cast_to_the_same
#[derive(Debug)] struct D(u8);
impl Drop for D { fn drop(&mut self) { println!("gone {}", self.0); } }
fn f<'a>(x: Option<&'a D>) -> Option<&'a D> { x as Option<&'a D> }
fn g(x: Option<u8>) -> Option<u8> { x as Option<u8> }
fn h(x: (D, String)) -> (D, String) { ({ x }) as (D, String) }
fn main() {
    let d = D(1);
    println!("{:?} {:?} {:?}", f(Some(&d)), g(Some(3)), h((D(2), "a".to_string())));
    let e = D(4) as D;
    let n = 5u8 as u8;
    println!("{e:?} {n} {}", "b" as &str);
}
//# right-said_and_covariant
fn f(s: &str) { let mut v = Vec::<&'static str>::new(); v.push(s); println!("{v:?}"); } fn main() { f("b") }
//# right-said
use std::fmt::Debug;
type S = &'static str;
struct W<'a>(&'a str);
#[derive(Debug)] struct P<'a, T> { a: &'a str, t: T }
impl<'a> W<'a> { const E: &'a str = "e"; fn new(s: &'a str) -> Self { Self(s) } fn both(&self) -> Self { Self::new(if self.0 == "" { Self::E } else { self.0 }) } }
trait K { const D: Self; fn go(self) -> usize; }
impl<'a> K for &'a str { const D: &'a str = "dd"; fn go(self) -> usize { self.len() } }
fn id<T>(t: T) -> T { t }
fn pick<'a: 'a, 'b>(a: &'a str, _: &'b str) -> &'a str { a }
fn f<'a, 'b: 'a, T: Debug>(a: &'a str, b: &'b str, t: T) -> &'a str {
    let x: &'static str = "x";
    let y: &'a str = b;
    let z: &'a str;
    z = if a == "" { x } else { y };
    let v: Vec<(&'a str, _)> = vec![(a, 1), (b, 2), (x, 3)];
    let _: &'b str = b;
    let (p, _): (&'a str, &T) = (b, &t);
    let Some(q): Option<&'a str> = Some(b) else { return a };
    let d: Box<dyn Debug + 'a> = Box::new(b);
    let e = &t as &dyn Debug;
    let g: &dyn Fn(&'a str) -> &'a str = &|s| s;
    let h = |s: &'a str, n: &str| -> &'a str { if n == "" { s } else { a } };
    let k: fn(&str) -> &str = |s| s;
    let s = String::from("s");
    println!("{y}{z}{v:?}{p}{q}{d:?}{e:?}{}{}{}", g(b), h(b, &s), k(&s));
    let m: Option<&'static str> = None;
    println!("{m:?} {} {}", id::<&'a str>(b), pick::<'a>(b, &s));
    let mut l = Vec::<&'a str>::with_capacity(2);
    l.push(b);
    l.push(<&'a str as K>::D);
    let c = l.iter().copied().collect::<Vec<&'a str>>();
    println!("{c:?} {} {:?} {:?}", <&str as K>::go(&s), Some::<&'a str>(a), [b].map(Some::<&'a str>));
    println!("{:?} {}", P::<'a, &'static str> { a: b, t: x }, W::<'a>::new(b).both().0);
    let o = || -> &'static str { x };
    let r = if o() == "" { b } else { b as &'a str };
    let w: W<'_> = W(&s);
    println!("{r} {}", w.0);
    c[0]
}
const T: [(&str, fn(&'static str) -> usize); 2] = [("a", |s: &'static str| s.len()), ("b", |s| { let t: S = s; t.len() + 1 })];
fn main() {
    println!("{}", f("a", "b", 1));
    println!("{} {}", T[0].1("abc"), T[1].1("abc"));
    println!("{}", W("").both().0);
}
