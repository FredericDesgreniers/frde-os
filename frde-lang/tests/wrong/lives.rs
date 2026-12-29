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
//# asyncish_never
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
