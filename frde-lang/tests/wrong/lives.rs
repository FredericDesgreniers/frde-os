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
