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
//# unknown_type more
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
