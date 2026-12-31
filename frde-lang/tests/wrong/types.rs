//# number_for_text
fn f() -> &'static str { 1 }
//# mixed_ints
fn f(a: u32, b: u64) -> u64 { a + b }
//# if_without_else
fn f(b: bool) -> i32 { if b { 1 } }
//# arms_differ
fn f(b: bool) { let _ = match b { true => 1, false => "a" }; }
//# pattern_without_the_names_of_fields
enum E { A { n: u8 } } fn f(e: E) -> u8 { match e { E::A(n) => n } }
//# match_open
fn f(o: Option<i32>) -> i32 { match o { Some(x) => x } }
//# match_open_int
fn f(o: u8) -> i32 { match o { 0..=100 => 1, 102..=255 => 2 } }
//# match_open_enum
enum E { A, B(bool) }
fn f(o: E) -> i32 { match o { E::A => 1, E::B(true) => 2 } }
//# let_open
fn f(o: Option<i32>) { let Some(x) = o; }
//# missing_field
struct S { a: i32, b: i32 }
fn f() -> S { S { a: 1 } }
//# no_field
struct S { a: i32 }
fn f(s: S) -> i32 { s.b }
//# no_method
fn f(s: i32) { s.nothing() }
//# no_name
fn f() { nothing() }
//# no_trait
struct S;
fn f(s: S) -> S { s.clone() }
//# bound_missing
fn show<T: std::fmt::Display>(_: T) {}
struct S;
fn main() { show(S); }
//# bound_missing_generic
fn f<T>(a: T, b: T) -> bool { a == b }
//# many_args
fn g(a: i32) {}
fn f() { g(1, 2) }
//# few_args
fn g(a: i32) {}
fn f() { g() }
//# return_type
fn f() -> i32 { return "a"; }
//# no_return
fn f() -> i32 { }
//# question_type
fn f() -> i32 { let x = Some(1)?; x }
//# deref_int
fn f(a: i32) -> i32 { *a }
//# call_int
fn f(a: i32) -> i32 { a() }
//# index_with_int
fn f(a: Vec<i32>, i: i32) -> i32 { a[i] }
//# cast_struct
struct S;
fn f(a: S) -> i32 { a as i32 }
//# cast_ref
fn f(a: &i32) -> usize { a as usize }
//# compare_types
fn f(a: i32, b: &str) -> bool { a == b }
//# not_a_type
fn f(a: Nothing) {}
//# neg_unsigned
fn f(a: u32) -> u32 { -a }
//# big_number
fn f() -> u8 { 256 }
//# trait_method_missing
trait T { fn f(&self); fn g(&self) {} }
struct S; impl T for S {}
//# trait_type_missing
trait T { type A; }
struct S; impl T for S {}
//# trait_const_missing
trait T { const A: i32; }
struct S; impl T for S {}
//# trait_extra
trait T { }
struct S; impl T for S { fn f(&self) {} }
//# trait_extra_type
trait T { }
struct S; impl T for S { type A = i32; }
//# trait_other_param
trait T { fn f(&self, a: i32); }
struct S; impl T for S { fn f(&self, a: u32) {} }
//# trait_other_ret
trait T { fn f(&self) -> i32; }
struct S; impl T for S { fn f(&self) -> u32 { 1 } }
//# trait_other_self
trait T { fn f(&self); }
struct S; impl T for S { fn f(&mut self) {} }
//# trait_other_count
trait T { fn f(&self, a: i32); }
struct S; impl T for S { fn f(&self) {} }
//# trait_other_generics
trait T { fn f<X>(&self, a: X); }
struct S; impl T for S { fn f(&self, a: i32) {} }
//# trait_other_const
trait T { const A: i32; }
struct S; impl T for S { const A: u32 = 1; }
//# trait_more_bounds
trait T { fn f<X>(&self, a: X); }
struct S; impl T for S { fn f<X: Copy>(&self, a: X) {} }
//# trait_super_missing
trait B {} trait T: B {}
struct S; impl T for S {}
//# trait_super_missing_generic
trait T: Clone {}
struct S<X>(X); impl<X> Clone for S<X> where X: Clone { fn clone(&self) -> Self { S(self.0.clone()) } }
impl<X> T for S<X> {}
//# trait_where
trait T where Self: Sized + Copy {}
struct S; impl T for S {}
//# trait_type_bound
trait T { type A: Copy; }
struct S; impl T for S { type A = String; }
//# trait_unsafe_fn
trait T { fn f(&self); }
struct S; impl T for S { unsafe fn f(&self) {} }
//# trait_twice
trait T {}
struct S; impl T for S {} impl T for S {}
//# trait_overlap
trait T {} impl<X> T for X {} impl T for i32 {}
//# trait_overlap_ref
trait T {} impl<X> T for &X {} impl T for &i32 {}
//# trait_overlap_type
trait T { type A; } impl<X: Copy> T for X { type A = i32; } impl T for u8 { type A = i64; }
//# inherent_twice
struct S; impl S { fn f() {} } impl S { fn f() {} }
//# copy_of_string
#[derive(Clone, Copy)] struct S { a: String }
//# copy_of_string2
#[derive(Clone)] struct S { a: String } impl Copy for S {}
//# copy_and_drop
#[derive(Clone, Copy)] struct S; impl Drop for S { fn drop(&mut self) {} }
//# copy_generic
struct S<T>(T); impl<T> Clone for S<T> { fn clone(&self) -> Self { loop {} } } impl<T> Copy for S<T> {}
//# drop_special
struct S<T>(T); impl Drop for S<i32> { fn drop(&mut self) {} }
//# drop_bound
struct S<T>(T); impl<T: Copy> Drop for S<T> { fn drop(&mut self) {} }
//# same_name
struct S; struct S;
//# same_fn
fn f() {} fn f() {}
//# same_field
struct S { a: i32, a: i32 }
//# same_variant
enum E { A, A }
//# same_param
fn f(a: i32, a: i32) {}
//# same_binding
fn main() { let (a, a) = (1, 2); }
//# infinite
struct S { a: Option<S> }
//# infinite_two
struct A { b: B } struct B { a: [A; 1] }
//# unsized_local
fn f(a: &str) { let b = *a; }
//# unsized_param
fn f(a: [i32]) {}
//# unsized_field
struct S { a: [i32], b: i32 }
//# unsized_generic
fn g<T>(t: &T) {}
fn f(a: &str) { g(a) }
//# unsized_generic_named
fn g<T>() -> usize { std::mem::size_of::<T>() }
fn main() { g::<str>(); }
//# unsized_struct_arg
struct S<T>(T);
fn f(a: &S<str>) {}
//# struct_bound
struct S<T: Copy>(T);
fn f(a: S<String>) {}
//# struct_bound_made
struct S<T: Copy>(T);
fn main() { let s = S(String::new()); }
//# dyn_generic_method
trait T { fn f<X>(&self, x: X); }
fn f(t: &dyn T) {}
//# dyn_self_return
trait T { fn f(&self) -> Self; }
fn f(t: &dyn T) {}
//# dyn_no_self
trait T { fn f() -> i32; }
fn f(t: &dyn T) {}
//# dyn_sized
trait T: Sized { fn f(&self); }
fn f(t: &dyn T) {}
//# dyn_const
trait T { const A: i32; }
fn f(t: &dyn T) {}
//# dyn_type_unsaid
fn f(t: &dyn Iterator) {}
//# dyn_wrong
trait T {} struct S;
fn f(t: &S) -> &dyn T { t }
//# send_rc
use std::rc::Rc;
fn main() { let r = Rc::new(1); std::thread::spawn(move || println!("{r}")); }
//# send_raw
fn main() { let r = &raw const *Box::leak(Box::new(1)); std::thread::spawn(move || println!("{:?}", r)); }
//# sync_cell
use std::cell::Cell;
static C: Cell<i32> = Cell::new(1);
//# sync_refcell
use std::cell::RefCell;
fn main() { let r = RefCell::new(1); std::thread::scope(|s| { s.spawn(|| *r.borrow_mut() = 1); }); }
//# send_guard
use std::sync::Mutex;
fn need<T: Send>(_: T) {}
fn main() { let m = Mutex::new(1); need(m.lock().unwrap()); }
//# send_dyn
fn need<T: Send>(_: T) {}
fn f(b: Box<dyn Fn()>) { need(b) }
//# send_generic
fn need<T: Send>(_: T) {}
fn f<T>(b: T) { need(b) }
//# send_arc_cell
use std::{cell::Cell, sync::Arc};
fn need<T: Send>(_: T) {}
fn main() { need(Arc::new(Cell::new(1))) }
//# send_mutex_rc
use std::{rc::Rc, sync::Mutex};
fn need<T: Sync>(_: T) {}
fn main() { need(Mutex::new(Rc::new(1))) }
//# impl_ret_differs
use std::fmt::Display;
fn f(b: bool) -> impl Display { if b { return 1; } "a" }
//# impl_ret_not
use std::fmt::Display;
struct S;
fn f() -> impl Display { S }
//# impl_ret_opaque
fn f() -> impl std::fmt::Display { 1 }
fn main() { let x: i32 = f(); }
//# array_len
fn f() -> [i32; 3] { [1, 2] }
//# const_generic
fn g<const N: usize>(a: [i32; N]) -> [i32; N] { a }
fn f() -> [i32; 3] { g([1, 2]) }
//# unknown_type
fn main() { let v = Vec::new(); }
//# ambiguous
fn main() { let x = "1".parse().unwrap(); }
//# break_outside
fn f() { break; }
//# break_value
fn f() { for _ in 0..1 { break 1; } }
//# break_in_closure
fn f() { loop { let g = || break; } }
//# const_not_const more
fn g() -> i32 { 1 }
const X: i32 = g();
//# const_panics
const X: i32 = 1 / 0;
fn main() { println!("{X}"); }
//# const_overflow
const X: u8 = 255 + 1;
fn main() { println!("{X}"); }
//# const_index
const A: [i32; 2] = [1, 2]; const X: i32 = A[2];
fn main() { println!("{X}"); }
//# const_loop
const A: i32 = B; const B: i32 = A;
fn main() { println!("{A}"); }
//# or_pattern
fn f(o: Result<i32, i32>) { match o { Ok(a) | Err(b) => {} } }
//# tuple_pattern
fn f(o: (i32, i32)) { let (a, b, c) = o; }
//# method_ambiguous
trait A { fn f(&self) {} } trait B { fn f(&self) {} } impl A for i32 {} impl B for i32 {}
fn main() { 1i32.f(); }
//# generic_unused
struct S<T>;
//# generic_outer
fn f<T>() { fn g(t: T) {} }
//# self_outside
fn f() -> Self {}
//# impl_unbound
struct S; trait T {} impl<X> T for S {}
//# impl_foreign_method more
impl Vec<i32> { fn f(&self) {} }
//# assoc_not_known
fn f<T: Iterator>(mut t: T) -> i32 { t.next().unwrap() }
//# fn_item_unsafe
unsafe fn g() {}
fn f() -> fn() { g }
//# recursion_type
fn f(n: i32) -> impl Fn() { let g = f(n - 1); move || g() }
//# not_send_deep_inside
use std::rc::Rc;
struct A0(Rc<u32>);
struct A1(A0);
struct A2(A1);
struct A3(A2);
struct A4(A3);
struct A5(A4);
struct A6(A5);
struct A7(A6);
struct A8(A7);
struct A9(A8);
struct A10(A9);
struct A11(A10);
struct A12(A11);
struct A13(A12);
struct A14(A13);
struct A15(A14);
struct A16(A15);
struct A17(A16);
struct A18(A17);
struct A19(A18);
struct A20(A19);
struct A21(A20);
struct A22(A21);
struct A23(A22);
struct A24(A23);
struct A25(A24);
struct A26(A25);
struct A27(A26);
struct A28(A27);
struct A29(A28);
struct A30(A29);
fn send<T: Send>(_: T) {}
fn main() { send(A30(A29(A28(A27(A26(A25(A24(A23(A22(A21(A20(A19(A18(A17(A16(A15(A14(A13(A12(A11(A10(A9(A8(A7(A6(A5(A4(A3(A2(A1(A0(Rc::new(1))))))))))))))))))))))))))))))))); }

// A constant that nobody can use, or that has no value to use, is there to stop a wrong build.
//# check_that_nobody_uses
const _: () = assert!(size_of::<u8>() == 2, "a byte is {} long", 1);
//# check_with_a_name
const TWO_LONG: () = assert!(size_of::<u8>() == 2);
//# check_in_a_body
fn never_called() { const _: () = assert!(size_of::<u8>() == 2); }
//# expression_between_repetitions_in_a_macro_from_a_macro
macro_rules! a { ($d:tt $e:expr) => { macro_rules! b { ($d($d x:expr),*) => { { $d(let _ = $d x;) $e * } } } } }
a!($ 1 + 2);
fn main() { b!(1, 2); }
//# expression_as_a_kind_in_a_macro_from_a_macro
macro_rules! a { ($d:tt $e:expr) => { macro_rules! b { ($d x : $e) => { $d x } } } }
a!($ 1 + 2);
fn main() { println!("{}", b!(4)); }
//# expression_as_a_name_in_a_macro_from_a_macro
macro_rules! a { ($d:tt $e:expr) => { macro_rules! b { ($d x:expr) => { $d $e } } } }
a!($ 1 + 2);
fn main() { b!(4); }
//# check_from_a_macro_in_a_body
macro_rules! is_long { ($n:literal) => { const _: () = assert!(size_of::<u8>() == $n); } } fn never_called() { is_long!(2); }
//# check_of_a_number
const _: usize = size_of::<u8>() - 2;
//# right-checks_that_hold
fn twice(n: usize) -> usize { n * 2 }
const _: () = assert!(size_of::<u16>() == twice(1)); const A: () = assert!(size_of::<u8>() == 1); const _: usize = 1; const _: &str = "a";
fn main() { const _: () = { let mut i = 0; while i < 5 { assert!(twice(i) < 9); i += 1; } }; println!("held"); }
//# unknown_none
fn main() { let x = None; }
//# unknown_hole
fn main() { let x: Option<_> = None; }
//# unknown_thrown_away
fn main() { let _ = None; }
//# unknown_statement
fn main() { None; }
//# unknown_in_a_closure
fn main() { let f = || None; f(); }
//# unknown_parameter
fn main() { let f = |x| (); }
//# unknown_error
fn main() { let r = Ok(1); if let Ok(n) = r { println!("{n}"); } }
//# unknown_inside
fn main() { let x = (1, [None, None]); }
//# unknown_after_return
fn main() { return; let x = None; }
//# unknown_next_to_never
fn main() { let x = (None, loop {}); }
//# unknown_const
const C: usize = { let x = None; 1 }; fn main() { println!("{C}"); }
//# unknown_of_a_method
struct S; impl S { fn f<T>(&self) {} } fn main() { S.f(); }
//# unknown_of_an_impl
struct S<T>(T); impl<T> S<T> { fn f() {} } fn main() { S::f(); }
//# unknown_function
fn f<T>() {} fn main() { let g = f; }
//# unknown_variable
fn main() { let x; }
//# unknown_given_to_impl_trait
fn f<T>(_: Option<T>) -> impl Fn() { || {} } fn main() { f(None)(); }
//# right-said_later
fn main() { let mut x = None; let v = Vec::new(); let mut v = v; if v.is_empty() { x = Some(1u8); v.push("a"); } println!("{x:?} {v:?}"); }
//# right-unknown_but_never
fn f(c: bool) -> u8 { let x = if c { return 1 } else { panic!() }; }  fn g(c: bool) -> u8 { let mut x = None; if c { x = Some(return 3); } if x.is_none() { 4 } else { 5 } } fn main() { println!("{} {} {}", f(true), g(true), g(false)); }
//# right-unknown_error_passed_on
fn f() -> Result<u8, u8> { Err(3)?; Ok(1) } fn g() -> Option<u8> { let x = None?; Some(1) } fn main() { println!("{:?} {:?}", f(), g()); }
//# right-unknown_but_arms_leave
fn f(x: Option<u8>) -> u8 { let y = match x { Some(n) => return n, None => return 9 }; } fn main() { println!("{}{}", f(Some(1)), f(None)); }
//# right-known_by_what_a_closure_holds
struct W<F>(F); trait How<K> { fn how(&self) -> K; }
impl<F: Copy> How<u8> for W<F> { fn how(&self) -> u8 { 1 } }
impl<F: Fn()> How<u16> for W<F> { fn how(&self) -> u16 { 2 } }
fn main() { let s = String::from("a"); let w = W(move || { let _ = &s; }); let x = w.how(); println!("{}", std::mem::size_of_val(&x)); }
//# right-unknown_in_dead_code
fn f() -> u8 { let x = return 1; let y = x; let z = (y, y); 2 } fn main() { println!("{}", f()); }
//# right-unknown_given_never
fn g<T>(t: T) -> T { t } fn f() -> u8 { let x = g(return 1); 2 } fn main() { println!("{}", f()); }
//# unknown_default_never
fn d<T: Default>() -> Result<T, u8> { Ok(T::default()) } fn m() -> Result<(), u8> { d()?; Ok(()) } fn main() { let _ = m(); }
//# unknown_empty
fn main() { []; }
//# unknown_wild
fn main() { let f = |_| {}; }
//# unknown_ret_hole
fn main() { let f = || -> Option<_> { panic!() }; }
//# unknown_const_of_a_type_with_params
struct S<T>(T); impl<T> S<T> { const N: u8 = 1; } fn main() { println!("{}", S::N); }
//# unknown_hidden_empty
fn f() -> impl Sized { [] } fn send<T: Send>(_: T) {} fn main() { send(f()); }
//# unknown_null
fn main() { let p = std::ptr::null() as usize; }
//# unknown_null_void
fn main() { let p = std::ptr::null() as *const _; }
//# unknown_array_of_empty
fn main() { let a = [[], []]; }
//# unknown_null_to_mut
fn main() { let p = std::ptr::null() as *mut u8; println!("{}", p.is_null()); }
//# right-known_null
fn main() { let p = std::ptr::null() as *const u8; let q = std::ptr::null_mut() as *mut u8; let r = std::ptr::null(); let s = r as *const u8; let t = std::ptr::null_mut() as *const u8; println!("{}{}{}{}", p.is_null(), q.is_null(), s.is_null(), t.is_null()); }
//# right-known_cast_ptr
fn main() { let x = 5u16; let p = &x as *const u16 as *const u8; let q = &x as *const _ as *const u8; println!("{}", p == q); }
//# right-known_array_never
fn f() -> u8 { let v = [return 1]; 2 } fn g() -> u8 { let v = [panic!(), panic!()]; 2 } fn main() { println!("{}", f()); if false { g(); } }
//# right-known_empty_said
fn f(x: &[u8]) -> usize { x.len() } fn main() { let mut a = []; a = [1u8; 0]; println!("{}{}", f(&[]), a.len()); for x in [] { let y: u8 = x; } let e: [u8; 0] = []; println!("{:?}", e); }
//# right-known_closures
fn ap<T>(f: impl Fn(T) -> u8, t: T) -> u8 { f(t) } fn main() { let f = |_| 1; println!("{}{}", ap(f, 2), ap(|_| 3, "a")); let g = |x| x; println!("{}", g(1u8)); let h = |a, _| a; println!("{}", h(1, "b")); }
//# right-known_const_said
struct S<T>(T); impl<T> S<T> { const N: u8 = 1; } impl S<u8> { const M: u8 = 2; } fn main() { println!("{}{}", S::<u8>::N, S::<u8>::M); }
//# unknown_never_with_a_closure
struct W<F>(F); trait M<T> { fn m(&self) -> T; } impl<F: Fn()> M<()> for W<F> { fn m(&self) { println!("unit") } } impl<F: Fn()> M<u8> for W<F> { fn m(&self) -> u8 { 1 } } fn f(c: bool) { let w = W(|| {}); let x = if c { w.m() } else { return }; } fn main() { f(true); }
//# unknown_never_returned
struct W<F>(F); trait M<T> { fn m(&self); } impl<F: Fn() -> ()> M<u8> for W<F> { fn m(&self) { println!("unit") } } impl<F: Fn() -> u8> M<u16> for W<F> { fn m(&self) { println!("u8") } } fn main() { W(|| panic!()).m(); }
//# unknown_never_returned_inside
struct W<F>(F); trait M<T> { fn m(&self); } impl<F: Fn() -> Option<()>> M<u8> for W<F> { fn m(&self) { println!("unit") } } impl<F: Fn() -> Option<u8>> M<u16> for W<F> { fn m(&self) { println!("u8") } } fn main() { W(|| Some(panic!())).m(); }
//# unknown_never_given
struct W<F>(F); trait M<T> { fn m(&self); } impl<F: Fn(())> M<u8> for W<F> { fn m(&self) { println!("unit") } } impl<F: Fn(u8)> M<u16> for W<F> { fn m(&self) { println!("u8") } } fn main() { let f = |x| {}; if false { f(panic!()) } W(f).m(); }
//# right-never_returned
fn k<T, F: Fn() -> T + Copy>(f: F, go: bool) -> F { if go { f(); } f } fn main() { let n = 1; let f = k(|| panic!("{n}"), false); let g = k(move || std::process::exit(n), false); println!("ok"); }
//# right-never
fn d<T>() -> Result<T, u8> { Err(7) } fn m() -> Result<(), u8> { d()?; Ok(()) } fn f(c: bool) -> u8 { let x = if c { return 1 } else { return 2 }; let g = move || { let _ = &x; 1 }; g() }
fn h<T>(f: impl Fn() -> T) -> Option<T> { if false { Some(f()) } else { None } }
fn main() { println!("{:?} {}{}", m(), f(true), f(false)); println!("{}", h(|| panic!()).is_none()); let mut o = None; if std::env::args().count() > 9 { o = Some(loop {}); } println!("{} {}", o.is_none(), std::mem::size_of_val(&o)); let c = o.clone(); println!("{}", c.is_some()); let v = h(|| vec![panic!()]); println!("{}", v.is_none()); let r: Result<u8, _> = (|| { Ok(1) })().or_else(|e| { let _: &() = &e; Err(panic!()) }); println!("{}", r.is_ok()); }
//# unknown_never_cloned
struct W<F, T>(F, Option<T>); impl<F: Clone> Clone for W<F, ()> { fn clone(&self) -> Self { println!("unit"); W(self.0.clone(), None) } } impl<F: Clone> Clone for W<F, u8> { fn clone(&self) -> Self { W(self.0.clone(), None) } } fn main() { let mut o = None; if false { o = Some(return); } let w = W(|| {}, o); let v = w.clone(); }
//# right-default
use std::{marker::PhantomData, mem::size_of}; mod m { #[derive(Debug, Default)] pub struct S<T = u64>(pub [Option<T>; 2]); pub type G<T = u16> = Option<T>; }
use m::{G, S}; #[derive(Debug, PartialEq)] enum E<T = u8> { A, B(T) } struct L<'a, T: ?Sized = str, const N: usize = 3>(&'a T, [u8; N]);
impl<T> S<T> { const N: usize = size_of::<T>(); fn new() -> Self { S([None, None]) } } impl<'a, T: ?Sized, const N: usize> L<'a, T, N> { fn new(t: &'a T) -> Self { L(t, [1; N]) } }
fn sum(l: L) -> usize { l.0.len() + l.1.len() } type Own<T = i8> = S<T>;
fn main() {
    let s: S = S([None, None]); let v: Vec<S> = vec![]; let o: Option<m::S> = None; let e: E = E::A; let g: G = None; let n: S = S::new(); let d: S = Default::default();
    println!("{} {} {} {:?} {:?} {:?} {:?}", s.0.len(), v.len(), o.is_none(), e, g, n, d);
    println!("{} {} {} {}", size_of::<S>() == size_of::<S<u64>>(), size_of::<G>() == size_of::<Option<u16>>(), Vec::<S>::new().len(), size_of::<E>());
    let text = String::from("four"); let l: L = L::new(&text); println!("{}", sum(l) + sum(L::new("a")));
    let open = S([Some('c'), None]); let other = Own::new(); let mut last = other; last.0[0] = Some("text"); println!("{open:?} {last:?} {:?}", E::B(1.5));
    let any = m::S::new(); let any: S<char> = any; println!("{} {} {:?}", S::<u16>::N, <S>::N, any);
    let f = |s: S, e: E| (s.0.len(), e == E::A); println!("{:?} {}", f(S::new(), E::B(7)), &s as *const S == &s as *const _);
}
//# default_is_meant
struct S<T = u8>(Option<T>); fn main() { let s: S = S(Some("a")); }
//# default_is_open_in_a_value
struct S<T = u8>(Option<T>); fn main() { let s = S(None); }
//# default_is_open_for_a_function
struct S<T = u8>(Option<T>); impl<T> S<T> { fn new() -> Self { S(None) } } fn main() { let s = S::new(); }
//# unknown_const_of_a_trait
trait C { const N: usize; } impl<T> C for Vec<T> { const N: usize = size_of::<T>(); } trait G<T> { const M: usize; } impl<T> G<T> for u8 { const M: usize = size_of::<T>(); } use std::mem::size_of; fn main() { println!("{}", <Vec<_>>::N); }
//# unknown_const_of_a_named_trait
trait C { const N: usize; } impl<T> C for Vec<T> { const N: usize = size_of::<T>(); } trait G<T> { const M: usize; } impl<T> G<T> for u8 { const M: usize = size_of::<T>(); } use std::mem::size_of; fn main() { println!("{}", <Vec<_> as C>::N); }
//# unknown_const_in_a_pattern
trait C { const N: usize; } impl<T> C for Vec<T> { const N: usize = size_of::<T>(); } trait G<T> { const M: usize; } impl<T> G<T> for u8 { const M: usize = size_of::<T>(); } use std::mem::size_of; fn main() { match 0 { <Vec<_>>::N => {} _ => {} } }
//# unknown_type_of_the_trait_of_a_const
trait C { const N: usize; } impl<T> C for Vec<T> { const N: usize = size_of::<T>(); } trait G<T> { const M: usize; } impl<T> G<T> for u8 { const M: usize = size_of::<T>(); } use std::mem::size_of; fn main() { println!("{}", <u8 as G<_>>::M); }
//# cast_ref_of_what_never_ends
fn main() { let mut o = None; if std::env::args().count() > 5 { o = Some(panic!()) } if let Some(x) = &o { let n = x as usize; } }
//# pattern_no_such_variant
enum E { A(u32), B(u32) } fn main() { println!("{}", matches!(E::A(1), E::Gone(..) | E::B(..))); }
//# pattern_no_such_variant_with_names
enum E { A { x: u32 }, B } fn main() { println!("{}", matches!(E::B, E::Gone { .. })); }
//# pattern_no_such_variant_of_self
enum E { A(u32), B(u32) } impl E { fn f(&self) -> bool { matches!(self, Self::Gone(..)) } } fn main() { println!("{}", E::A(1).f()); }
//# pattern_no_such_variant_of_an_alias
enum E<T> { A(T), B(T) } type L = E<u8>; fn main() { if let L::Gone(_) = L::A(1) { println!("{}", 1); } }
//# pattern_enum_without_its_variant
enum E { A(u32) } fn main() { let E(..) = E::A(1); }
//# pattern_bytes_for_an_array
fn main() { match [1u8, 2] { b"ab" => println!("ab"), _ => println!("other") } }
//# pattern_bytes_for_an_array_in_something
fn main() { if let (Some(b"ab"), 1) = (Some([1u8, 2]), 1) { println!("ab"); } }
//# impl_hides_what_lacks_the_trait
trait Say { fn say(&self) -> u32; } struct A(u32); struct B(u8, u32); impl Say for A { fn say(&self) -> u32 { self.0 } } trait P { fn p(&self) -> impl Say; } struct X; impl P for X { fn p(&self) -> impl Sized { B(1, 2) } } fn main() { println!("{}", X.p().say()); }
//# impl_names_what_lacks_the_trait
trait Say { fn say(&self) -> u32; } struct A(u32); struct B(u8, u32); impl Say for A { fn say(&self) -> u32 { self.0 } } trait P { fn p(&self) -> impl Say; } struct X; impl P for X { fn p(&self) -> B { B(1, 2) } } fn main() {}
//# impl_hides_what_gives_something_else
trait Say { fn say(&self) -> u32; } struct A(u32); struct B(u8, u32); impl Say for A { fn say(&self) -> u32 { self.0 } } trait P { fn p(&self) -> impl Iterator<Item = u8>; } struct X; impl P for X { fn p(&self) -> impl Iterator<Item = u32> { 0..3u32 } } fn main() { for x in X.p() { println!("{x}"); } }
//# impl_hides_what_gives_what_lacks_the_trait
trait Say { fn say(&self) -> u32; } struct A(u32); struct B(u8, u32); impl Say for A { fn say(&self) -> u32 { self.0 } } trait P { fn p(&self) -> impl Iterator<Item = impl Say>; } struct X; impl P for X { fn p(&self) -> impl Iterator<Item = u32> { 0..3u32 } } fn main() {}
//# impl_hides_what_the_trait_names
trait Say { fn say(&self) -> u32; } struct A(u32); struct B(u8, u32); impl Say for A { fn say(&self) -> u32 { self.0 } } trait P { fn p(&self) -> u32; } struct X; impl P for X { fn p(&self) -> impl Say { A(1) } } fn main() { println!("{}", X.p()); }
//# impl_hides_another_shape
trait Say { fn say(&self) -> u32; } struct A(u32); struct B(u8, u32); impl Say for A { fn say(&self) -> u32 { self.0 } } trait P { fn p(&self) -> (impl Say, u8); } struct X; impl P for X { fn p(&self) -> impl Say { A(1) } } fn main() {}
//# impl_hides_itself
trait Say { fn say(&self) -> u32; } struct A(u32); struct B(u8, u32); impl Say for A { fn say(&self) -> u32 { self.0 } } struct W<T>(T); impl<T: Say> Say for W<T> { fn say(&self) -> u32 { self.0.say() } } trait P { fn p(&self) -> impl Say; } struct X; impl P for X { fn p(&self) -> impl Say { W(X.p()) } } fn main() { println!("{}", X.p().say()); }
//# default_hides_itself
trait Say { fn say(&self) -> u32; } struct A(u32); struct B(u8, u32); impl Say for A { fn say(&self) -> u32 { self.0 } } struct W<T>(T); impl<T: Say> Say for W<T> { fn say(&self) -> u32 { self.0.say() } } trait P { fn p(&self) -> impl Say { W(self.p()) } } struct X; impl P for X {} fn main() {}
//# closure_of_a_default_holds_itself_and_nobody_uses_the_trait
trait P { fn p(&self) -> impl Fn() -> u32 { let f = self.p(); move || f() + 1 } } fn main() {}
//# default_hides_itself_by_a_generic_function
fn w<T: Fn() -> u32>(t: T) -> impl Fn() -> u32 { move || t() + 1 } trait P { fn p(&self) -> impl Fn() -> u32 { w(self.p()) } } fn main() {}
//# defaults_hide_each_other_and_nothing_replaces_one
trait P { fn a(&self) -> impl Fn() -> bool { let f = self.b(); move || !f() } fn b(&self) -> impl Fn() -> bool { let f = self.a(); move || !f() } } struct X; impl P for X {} fn main() { println!("{}", X.a()()); }
//# impl_hides_itself_by_a_type_of_the_trait
trait Say { fn say(&self) -> u32; } struct A(u32); struct B(u8, u32); impl Say for A { fn say(&self) -> u32 { self.0 } } struct W<T>(T); impl<T: Say> Say for W<T> { fn say(&self) -> u32 { self.0.say() } } trait P { type N: P; fn n(&self) -> Self::N; fn p(&self) -> impl Say { { let n = self.n(); let r = Box::leak(Box::new(n)); W(r.p()) } } } struct X; impl P for X { type N = X; fn n(&self) -> X { X } } fn main() { println!("{}", X.p().say()); }
//# impls_hide_each_other
trait Say { fn say(&self) -> u32; } struct A(u32); struct B(u8, u32); impl Say for A { fn say(&self) -> u32 { self.0 } } struct W<T>(T); impl<T: Say> Say for W<T> { fn say(&self) -> u32 { self.0.say() } } trait P { fn p(&self) -> impl Say; } struct X; struct Y; impl P for X { fn p(&self) -> impl Say { W(Y.p()) } } impl P for Y { fn p(&self) -> impl Say { W(X.p()) } } fn main() { println!("{}", X.p().say()); }
//# impl_hides_only_itself
trait Say { fn say(&self) -> u32; } struct A(u32); struct B(u8, u32); impl Say for A { fn say(&self) -> u32 { self.0 } } trait P { fn p(&self) -> impl Say; } struct X; impl P for X { fn p(&self) -> impl Say { X.p() } } fn main() { println!("{}", X.p().say()); }
//# impl_hides_what_grows
trait Say { fn say(&self) -> u32; } struct A(u32); struct B(u8, u32); impl Say for A { fn say(&self) -> u32 { self.0 } } struct W<T>(T); impl<T: Say> Say for W<T> { fn say(&self) -> u32 { self.0.say() } } trait P { fn p(&self) -> impl Say; } struct X<T>(T); impl<T: Copy> P for X<T> { fn p(&self) -> impl Say { W(X((self.0, self.0)).p()) } } fn main() { println!("{}", X(1u8).p().say()); }
//# closure_of_a_default_holds_itself
trait P { type N: P; fn n(&self) -> &Self::N; fn p(&self) -> impl Fn() -> u32 + 'static { let f = self.n().p(); move || f() + 1 } } struct X; impl P for X { type N = X; fn n(&self) -> &X { self } } fn main() { println!("{}", X.p()()); }
//# closure_of_an_impl_holds_itself
trait P { fn p(&self) -> impl Fn() -> u32; } struct X; impl P for X { fn p(&self) -> impl Fn() -> u32 { let f = X.p(); move || f() + 1 } } fn main() { println!("{}", X.p()()); }
//# closures_of_impls_hold_each_other
trait P { fn p(&self) -> impl Fn() -> u32; } struct X; struct Y; impl P for X { fn p(&self) -> impl Fn() -> u32 { let f = Y.p(); move || f() + 1 } } impl P for Y { fn p(&self) -> impl Fn() -> u32 { let f = X.p(); move || f() + 1 } } fn main() { println!("{}", X.p()()); }
//# closure_holds_itself_by_a_generic_function
trait P { fn p(&self) -> impl Fn() -> u32; } struct X; fn f<T: P>(t: T) -> impl Fn() -> u32 { let f = t.p(); move || f() + 1 } impl P for X { fn p(&self) -> impl Fn() -> u32 { f(X) } } fn main() { println!("{}", f(X)()); }
//# closure_holds_itself_and_nobody_calls_it
trait P { fn p(&self) -> impl Fn() -> u32; } struct X; impl P for X { fn p(&self) -> impl Fn() -> u32 { let f = X.p(); move || f() + 1 } } fn main() {}
//# closure_holds_what_grows
trait P { fn p(&self) -> impl Fn() -> u32; } struct X<T>(T); impl<T: Copy> P for X<T> { fn p(&self) -> impl Fn() -> u32 { let f = X((self.0, 1u8)).p(); move || f() + 1 } } fn main() { println!("{}", X(1u8).p()()); }
//# impl_hides_what_grows_on_one_side
trait Say { fn say(&self) -> u32; } struct A(u32); impl Say for A { fn say(&self) -> u32 { self.0 } } struct W<T>(T); impl<T: Say> Say for W<T> { fn say(&self) -> u32 { self.0.say() } } trait P { fn p(&self) -> impl Say; } struct X<T>(T); impl<T: Copy> P for X<T> { fn p(&self) -> impl Say { X((self.0, 1u8)).p() } } fn main() { println!("{}", X(1u8).p().say()); }
//# closure_holds_itself_in_a_box
trait P { fn p(&self) -> impl Fn() -> u32; } struct X; impl P for X { fn p(&self) -> impl Fn() -> u32 { let f = Box::new(X.p()); move || f() + 1 } } fn main() { println!("{}", X.p()()); }
//# closure_gives_itself_to_a_field
trait P { fn p(&self) -> impl Sized; } struct X; struct Y; impl P for X { fn p(&self) -> impl Sized { let mut i = std::iter::once(1u8).map(|_| X.p()).peekable(); i.peek(); i } } fn main() { let _x = X.p(); }
//# function_gives_itself_to_a_field
trait P { fn p(&self) -> impl Sized; } struct X; struct Y; fn again(_: u8) -> impl Sized { X.p() } impl P for X { fn p(&self) -> impl Sized { let mut i = std::iter::once(1u8).map(again).peekable(); i.peek(); i } } fn main() { let _x = X.p(); }
//# closures_give_each_other_to_a_field
trait P { fn p(&self) -> impl Sized; } struct X; struct Y; impl P for X { fn p(&self) -> impl Sized { let mut i = std::iter::once(1u8).map(|_| Y.p()).peekable(); i.peek(); i } } impl P for Y { fn p(&self) -> impl Sized { let mut i = std::iter::once(1u8).map(|_| X.p()).peekable(); i.peek(); i } } fn main() { let _x = X.p(); }
//# own_field_is_what_hides_it
trait G { type O; fn g(&self) -> Self::O; } impl<R, F: Fn() -> R> G for F { type O = R; fn g(&self) -> R { self() } } struct S<T: G>(T, Option<T::O>); trait P { fn p(&self) -> impl Sized; } struct X; struct Y; impl P for X { fn p(&self) -> impl Sized { S(|| X.p(), None) } } fn main() { let _x = X.p(); }
//# closure_of_a_default_gives_itself_to_a_field
trait P { fn p(&self) -> impl Sized { let mut i = std::iter::once(1u8).map(|_| X.p()).peekable(); i.peek(); i } } struct X; impl P for X {} fn main() { let _x = X.p(); }
//# impl_hides_only_what_grows
trait P { fn p(&self) -> impl Sized; } impl<T: Copy> P for (T,) { fn p(&self) -> impl Sized { ((self.0, 1u8),).p() } } fn main() { let _x = (1u8,).p(); }
//# default_hides_what_gets_wider
trait P: Copy { fn p(self) -> impl Sized { (self, self).p() } } impl P for u8 {} impl<T: Copy, U: Copy> P for (T, U) {} fn main() { let _x = 1u8.p(); }
//# impl_hides_what_gets_wider_and_deeper
trait P { fn p(&self) -> impl Sized; } #[derive(Clone, Copy)] struct T<A, B>(A, B); impl<A: Copy, B: Copy> P for T<A, B> { fn p(&self) -> impl Sized { [T(*self, (*self, *self)).p()] } } fn main() { let _x = T(1u8, 2u8).p(); }
//# closure_holds_what_gets_wider
trait P { fn p(&self) -> impl Fn() -> u32; } struct X<T>(T); impl<T: Copy> P for X<T> { fn p(&self) -> impl Fn() -> u32 { let f = X((self.0, self.0)).p(); move || f() + 1 } } fn main() { println!("{}", X(1u8).p()()); }
//# own_field_in_a_tuple_is_what_hides_it
trait G { type O; fn g(&self) -> Self::O; } impl<R, F: Fn() -> R> G for F { type O = R; fn g(&self) -> R { self() } } struct S<T: G>(T, Option<T::O>); trait P { fn p(&self) -> impl Sized; } struct X; impl P for X { fn p(&self) -> impl Sized { (S(|| X.p(), None), 1u8) } } fn main() { let _x = X.p(); }
//# own_field_in_an_array_is_what_hides_it
trait G { type O; fn g(&self) -> Self::O; } impl<R, F: Fn() -> R> G for F { type O = R; fn g(&self) -> R { self() } } struct S<T: G>(T, Option<T::O>); trait P { fn p(&self) -> impl Sized; } struct X; impl P for X { fn p(&self) -> impl Sized { [S(|| X.p(), None)] } } fn main() { let _x = X.p(); }
//# field_of_an_associated_type_is_itself
trait G { type N; } struct S<T: G>(T::N); struct X; impl G for X { type N = Option<S<X>>; } fn main() { let _x: Option<S<X>> = None; }
//# plain_function_gives_itself_to_a_field
fn f() -> impl Sized { let mut i = std::iter::once(1u8).map(|_| f()).peekable(); i.peek(); i } fn main() { let _x = f(); }
//# impl_hides_what_counts
use std::marker::PhantomData; struct O<T>(PhantomData<T>); struct I<T>(PhantomData<T>); struct E; trait Inc { type N: Inc; }
impl Inc for E { type N = I<E>; } impl<T: Inc> Inc for O<T> { type N = I<T>; } impl<T: Inc> Inc for I<T> { type N = O<T::N>; }
trait P { fn p() -> impl Sized; } struct X<T>(T); impl<T: Inc> P for X<T> { fn p() -> impl Sized { X::<T::N>::p() } } fn main() { let _x = X::<E>::p(); }
//# field_counts
use std::marker::PhantomData; struct O<T>(PhantomData<T>); struct I<T>(PhantomData<T>); struct E; trait Inc { type N: Inc; }
impl Inc for E { type N = I<E>; } impl<T: Inc> Inc for O<T> { type N = I<T>; } impl<T: Inc> Inc for I<T> { type N = O<T::N>; }
fn g<T>(t: T) -> Option<T> { Some(t) } struct S<T: Inc>(T, Option<Q<T>>); trait K { type V; } struct Q<T: Inc>(<W<T> as K>::V); struct W<T>(T); impl<T: Inc> K for W<T> { type V = Option<S<T::N>>; } fn main() { let _x: Option<S<E>> = None; }
//# field_of_an_associated_type_grows
trait G { type N; } struct S<T: G>(T::N); struct X<T>(T); impl<T> G for X<T> { type N = Option<S<X<(T, u8)>>>; } fn main() { let _x: Option<S<X<u8>>> = None; }
//# two_structs_in_each_other_by_a_trait
trait G { type N; } struct S<T: G>(T::N); struct X; struct Y; impl G for X { type N = (u8, S<Y>); } impl G for Y { type N = [S<X>; 2]; } fn f(_: S<X>) {} fn main() { let g: fn(S<X>) = f; }
//# last_field_is_itself_behind_a_reference
trait G { type N: ?Sized; } struct S<T: G>(u8, T::N); struct X; impl G for X { type N = S<X>; } fn main() { let x: Option<&S<X>> = None; println!("{}", x.is_none()); }
//# dropped_field_is_itself
trait G { type N; } struct S<T: G>(String, T::N); struct X; impl G for X { type N = Option<S<X>>; } fn f(s: S<X>) { drop(s); } fn main() { let v: Vec<S<X>> = vec![]; for s in v { f(s); } }
//# generic_function_gives_itself_to_a_field
fn f<T: Copy>(t: T) -> impl Sized { let mut i = std::iter::once(t).map(|t| f(t)).peekable(); i.peek(); i } fn main() { let _x = f(1u8); }
//# plain_functions_hide_each_other
fn f() -> impl Fn() -> u32 { let h = g(); move || h() } fn g() -> impl Fn() -> u32 { let h = f(); move || h() } fn main() { println!("{}", f()()); }
//# plain_functions_hide_what_grows
fn f<T: Copy>(t: T) -> impl Sized { g((t, 1u8)) } fn g<T: Copy>(t: T) -> impl Sized { let mut i = std::iter::once(t).map(|t| f(t)).peekable(); i.peek(); i } fn main() { let _x = f(1u8); }
//# plain_function_hides_what_counts
use std::marker::PhantomData; struct O<T>(PhantomData<T>); struct I<T>(PhantomData<T>); struct E; trait Inc { type N: Inc; }
impl Inc for E { type N = I<E>; } impl<T: Inc> Inc for O<T> { type N = I<T>; } impl<T: Inc> Inc for I<T> { type N = O<T::N>; }
fn h<A, B, F: Fn(A) -> B>(_: F) -> Option<B> { None } fn f<T: Inc>(_: PhantomData<T>) -> impl Sized { h(|_: u8| f(PhantomData::<T::N>)) } fn main() { let _x = f(PhantomData::<E>); }
//# too_long_after_a_part_that_is_known
trait Len { type V; } struct K<T: Len>(T::V); trait Then { type V; } struct Nth<const N: u32, D>(std::marker::PhantomData<D>);
macro_rules! chain { ($last:literal) => { impl<D: Then> Len for Nth<$last, D> { type V = (u8, D::V); } }; ($n:literal $next:literal $($rest:literal)*) => { impl<D: Then> Len for Nth<$n, D> { type V = (u8, K<Nth<$next, D>>); } chain!($next $($rest)*); } }
chain!(1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63 64 65 66 67 68 69 70 71 72 73 74 75 76 77 78 79 80 81 82 83 84 85 86 87 88 89 90 91 92 93 94 95 96 97 98 99 100);
macro_rules! then { ($($a:ident $t:ty),*) => { $(struct $a; impl Then for $a { type V = $t; })* } }
then!(A1 K<Nth<1, A2>>, A2 K<Nth<1, A3>>, A3 K<Nth<1, A4>>, A4 K<Nth<1, A5>>, A5 u8, B1 K<Nth<1, B2>>, B2 K<Nth<1, B3>>, B3 K<Nth<1, B4>>, B4 K<Nth<1, B5>>, B5 K<Nth<1, A1>>);
struct Both(K<Nth<1, A1>>, K<Nth<1, B1>>); fn main() { println!("{}", std::mem::size_of::<Both>()); }
//# both_fields_are_itself_in_a_generic_function
trait G { type N; } struct S<T: G>(T::N, T::N); struct X<T>(T); impl<T> G for X<T> { type N = Option<S<X<T>>>; } fn f<T>(s: Option<S<X<T>>>) { drop(s); } fn main() { f::<u8>(None); }
//# own_field_hides_a_plain_function
struct S<F: Fn() -> R, R>(F, Option<R>); fn f() -> impl Sized { S(|| f(), None) } fn main() { let _x = [f(), f()]; }
//# union_in_itself_by_a_trait
union U<T: G> { a: u8, b: std::mem::ManuallyDrop<T::N> } trait G { type N; } struct X; impl G for X { type N = U<X>; } fn main() { let mut u: U<X> = U { a: 1 }; u.a = 2; println!("{}", unsafe { u.a }); }
//# plain_function_hides_what_gets_wider
fn f<T: Copy>(t: T) -> impl Sized { f((t, t)) } fn main() { let _x = f(1u8); }
//# static_of_what_is_in_itself
trait G { type N; } struct S<T: G>(T::N); struct X; impl G for X { type N = Option<S<X>>; } fn f<T: Default>() -> T { T::default() } fn main() { let _x = f::<Option<Option<S<X>>>>(); static A: Option<S<X>> = None; let _y = &A; }
//# hidden_by_an_impl_isnt_known
trait Say { fn say(&self) -> u32; } struct A(u32); struct B(u8, u32); impl Say for A { fn say(&self) -> u32 { self.0 } } trait P { fn p(&self) -> impl Say; } struct X; impl P for X { fn p(&self) -> impl Say { A(1) } } fn f<T: P>(t: T) -> A { t.p() } fn main() { f(X); }
//# hidden_by_two_impls
trait Say { fn say(&self) -> u32; } struct A(u32); struct B(u8, u32); impl Say for A { fn say(&self) -> u32 { self.0 } } trait P { fn p(&self) -> impl Say; } struct X; struct Y; impl P for X { fn p(&self) -> impl Say { A(1) } } impl P for Y { fn p(&self) -> impl Say { A(2) } } fn main() { let mut a = X.p(); a = Y.p(); println!("{}", a.say()); }
//# right-pattern_bytes
fn f(x: &[u8]) -> u8 { match x { b"ab" => 1, b"" => 2, _ => 3 } } fn main() { println!("{}{}{}{}", f(b"ab"), f(&[]), f(b"b"), matches!((&[97u8, 98], 1), (b"ab", 1))); }
//# function_counts
use std::marker::PhantomData; struct O<T>(PhantomData<T>); struct I<T>(PhantomData<T>); struct E; trait Inc { type N: Inc; } impl Inc for E { type N = I<E>; } impl<T: Inc> Inc for O<T> { type N = I<T>; } impl<T: Inc> Inc for I<T> { type N = O<T::N>; } fn f<T: Inc>(n: u32) -> u32 { if n == 0 { 0 } else { f::<T::N>(n - 1) } } fn main() { println!("{}", f::<E>(3)); }
//# function_behind_a_dyn_counts
use std::marker::PhantomData; struct O<T>(PhantomData<T>); struct I<T>(PhantomData<T>); struct E; trait Inc { type N: Inc; } impl Inc for E { type N = I<E>; } impl<T: Inc> Inc for O<T> { type N = I<T>; } impl<T: Inc> Inc for I<T> { type N = O<T::N>; } trait D { fn d(&self, n: u32) -> u32; } struct X<T>(PhantomData<T>); impl<T: Inc + 'static> D for X<T> { fn d(&self, n: u32) -> u32 { if n == 0 { 0 } else { let b: Box<dyn D> = Box::new(X::<T::N>(PhantomData)); b.d(n - 1) } } } fn main() { println!("{}", X::<E>(PhantomData).d(3)); }
//# drop_counts
use std::marker::PhantomData; struct O<T>(PhantomData<T>); struct I<T>(PhantomData<T>); struct E; trait Inc { type N: Inc; } impl Inc for E { type N = I<E>; } impl<T: Inc> Inc for O<T> { type N = I<T>; } impl<T: Inc> Inc for I<T> { type N = O<T::N>; } struct L<T: Inc>(Option<Box<L2<T>>>); struct L2<T: Inc>(L<T::N>, u8); fn main() { let l: L<E> = L(None); println!("{}", l.0.is_none()); }
//# constant_counts
use std::marker::PhantomData; struct O<T>(PhantomData<T>); struct I<T>(PhantomData<T>); struct E; trait Inc { type N: Inc; } impl Inc for E { type N = I<E>; } impl<T: Inc> Inc for O<T> { type N = I<T>; } impl<T: Inc> Inc for I<T> { type N = O<T::N>; } trait C { const V: u32; } struct X<T>(PhantomData<T>); impl<T: Inc> C for X<T> { const V: u32 = 1 + X::<T::N>::V; } fn main() { println!("{}", X::<E>::V); }
//# function_with_much_of_std_counts
use std::marker::PhantomData; struct O<T>(PhantomData<T>); struct I<T>(PhantomData<T>); struct E; trait Inc { type N: Inc; } impl Inc for E { type N = I<E>; } impl<T: Inc> Inc for O<T> { type N = I<T>; } impl<T: Inc> Inc for I<T> { type N = O<T::N>; } struct X<T>(PhantomData<T>, u32);
fn f<T: Inc>(n: u32) -> u32 { let v: Vec<X<T>> = (0..n).map(|i| X(PhantomData, i)).collect(); let s: u32 = v.iter().map(|x| x.1).filter(|x| *x > 1).sum(); if n == 0 { 0 } else { s + f::<T::N>(n - 1) } } fn main() { println!("{}", f::<E>(3)); }
//# function_counts_until_the_tables_are_full
use std::marker::PhantomData; struct O<T>(PhantomData<T>); struct I<T>(PhantomData<T>); struct E; trait Inc { type N: Inc; } impl Inc for E { type N = I<E>; } impl<T: Inc> Inc for O<T> { type N = I<T>; } impl<T: Inc> Inc for I<T> { type N = O<T::N>; }
macro_rules! parts { ($($m:ident)*) => { $(mod $m { pub fn a<T>() {} pub fn b<T>() {} pub fn c<T>() {} pub fn d<T>() {} pub fn e<T>() {} pub fn f<T>() {} pub fn g<T>() {} pub fn h<T>() {} pub fn i<T>() {} pub fn j<T>() {} })* fn all<T>() { $($m::a::<T>(); $m::b::<T>(); $m::c::<T>(); $m::d::<T>(); $m::e::<T>(); $m::f::<T>(); $m::g::<T>(); $m::h::<T>(); $m::i::<T>(); $m::j::<T>();)* } } }
parts!(m0 m1 m2 m3 m4 m5 m6 m7 m8 m9 m10 m11 m12 m13 m14 ); fn f<T: Inc>(n: u32) { all::<T>(); if n > 0 { f::<T::N>(n - 1) } } fn main() { f::<E>(3); }
//# function_with_many_fields_counts
use std::marker::PhantomData; struct O<T>(PhantomData<T>); struct I<T>(PhantomData<T>); struct E; trait Inc { type N: Inc; } impl Inc for E { type N = I<E>; } impl<T: Inc> Inc for O<T> { type N = I<T>; } impl<T: Inc> Inc for I<T> { type N = O<T::N>; }
macro_rules! structs { ($($s:ident)*) => { $(struct $s<T>(u32, u32, u32, u32, u32, u32, u32, u32, PhantomData<T>);)* fn all<T>(n: u32) -> u32 { 0 $(+ { let s = std::hint::black_box($s::<T>(n, n, n, n, n, n, n, n, PhantomData)); s.0 + s.7 })* } } }
structs!(S0 S1 S2 S3 S4 S5 S6 S7 S8 S9 S10 S11 S12 S13 S14 S15 S16 S17 S18 S19); fn f<T: Inc>(n: u32) -> u32 { if n == 0 { 0 } else { all::<T>(n) + f::<T::N>(n - 1) } } fn main() { println!("{}", f::<E>(3)); }
