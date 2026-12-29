//# call
unsafe fn g() {}
fn f() { g() }
//# method
struct S; impl S { unsafe fn g(&self) {} }
fn f(s: S) { s.g() }
//# deref
fn f(p: *const i32) -> i32 { *p }
//# deref_ref
fn f(p: *const i32) -> &'static i32 { &*p }
//# deref_set
fn f(p: *mut i32) { *p = 1 }
//# deref_field
struct S { a: i32 }
fn f(p: *mut S) -> i32 { (*p).a }
//# static_mut
static mut X: i32 = 1;
fn f() -> i32 { X }
//# static_mut_set
static mut X: i32 = 1;
fn f() { X = 1 }
//# union_read
union U { a: i32, b: f32 }
fn f(u: U) -> i32 { u.a }
//# impl_trait
unsafe trait T {} struct S; impl T for S {}
//# impl_send
struct S(*const i32); impl Send for S {}
//# unsafe_not
trait T {} struct S; unsafe impl T for S {}
//# extern_call
extern "C" { fn abs(a: i32) -> i32; }
fn f() -> i32 { abs(1) }
//# closure_inside
unsafe fn g() {}
fn f() { let h = || g(); h() }
//# pointer
fn f(g: unsafe fn()) { g() }
//# pointer_made
unsafe fn g() {}
fn h(f: fn()) {}
fn f() { h(g) }
//# fn_trait
unsafe fn g() {}
fn h(f: impl Fn()) {}
fn f() { h(g) }
//# asm
fn f() { std::arch::asm!("nop") }
//# transmute
fn f(a: u32) -> f32 { std::mem::transmute(a) }
//# transmute_size
fn f(a: u32) -> u64 { unsafe { std::mem::transmute(a) } }
fn main() { f(1); }
//# get_unchecked
fn f(a: &[i32]) -> i32 { *a.get_unchecked(1) }
//# trait_method
trait T { unsafe fn g(&self); } impl T for i32 { unsafe fn g(&self) {} }
fn f() { 1i32.g() }
//# const_unsafe
unsafe fn g() -> i32 { 1 }
static X: i32 = { let p = &raw const X2; *p }; static X2: i32 = 1;
//# promised_block
#![forbid(unsafe_code)]
fn main() { let x = 1; let p = &x as *const i32; println!("{}", unsafe { *p }); }
//# promised_fn
#![forbid(unsafe_code)]
unsafe fn f() {}
//# promised_impl
#![forbid(unsafe_code)]
struct A(*const u8);
unsafe impl Send for A {}
//# promised_inside
#![forbid(unsafe_code)]
mod a { macro_rules! f { () => { unsafe { std::hint::unreachable_unchecked() } } } pub fn g() { f!() } }
