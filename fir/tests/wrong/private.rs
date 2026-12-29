//# field
mod m { pub struct S { a: i32 } impl S { pub fn new() -> S { S { a: 1 } } } }
fn f() -> i32 { m::S::new().a }
//# make
mod m { pub struct S { a: i32 } }
fn f() -> m::S { m::S { a: 1 } }
//# tuple_make
mod m { pub struct S(i32); }
fn f() -> m::S { m::S(1) }
//# tuple_match
mod m { pub struct S(i32); }
fn f(s: m::S) -> i32 { let m::S(a) = s; a }
//# struct_match
mod m { pub struct S { a: i32 } }
fn f(s: m::S) -> i32 { let m::S { a } = s; a }
//# fun
mod m { fn g() {} }
fn f() { m::g() }
//# method
mod m { pub struct S; impl S { fn g(&self) {} } }
fn f(s: m::S) { s.g() }
//# assoc
mod m { pub struct S; impl S { fn g() {} } }
fn f() { m::S::g() }
//# inner_mod
mod m { mod n { pub fn g() {} } }
fn f() { m::n::g() }
//# use_it
mod m { fn g() {} }
use m::g;
//# konst
mod m { const A: i32 = 1; }
fn f() -> i32 { m::A }
//# restricted
mod m { pub mod n { pub(super) fn g() {} } }
fn f() { m::n::g() }
//# restricted_field
mod m { pub mod n { #[derive(Default)] pub struct S { pub(super) a: i32 } } }
fn f(s: m::n::S) -> i32 { s.a }
//# std_field
fn f(v: Vec<i32>) -> usize { v.len }
//# rest
mod m { #[derive(Default)] pub struct S { pub b: i32, a: i32 } }
fn f() -> m::S { m::S { b: 1, ..Default::default() } }
