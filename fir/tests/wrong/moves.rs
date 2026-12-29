//# twice
fn main() { let s = String::new(); let a = s; let b = s; }
//# loop_move
fn main() { let s = String::new(); for _ in 0..2 { drop(s); } }
//# branch
fn main() { let s = String::new(); if s.is_empty() { drop(s); } println!("{s}"); }
//# from_ref
fn f(s: &String) -> String { *s }
//# from_index
fn f(v: Vec<String>) -> String { v[0] }
//# from_index_array
fn f(v: [String; 2], i: usize) -> String { v[i] }
//# from_field_ref
struct S { a: String }
fn f(s: &S) -> String { s.a }
//# partial
struct S { a: String, b: String }
fn main() { let s = S { a: String::new(), b: String::new() }; drop(s.a); let t = s; }
//# partial_method
struct S { a: String }
impl S { fn f(&self) {} }
fn main() { let s = S { a: String::new() }; drop(s.a); s.f(); }
//# drop_type
struct S { a: String }
impl Drop for S { fn drop(&mut self) {} }
fn main() { let s = S { a: String::new() }; drop(s.a); }
//# closure_gives
fn main() { let s = String::new(); let f = move || s; f(); f(); }
//# closure_took
fn main() { let s = String::new(); let f = move || s.len(); println!("{s}"); f(); }
//# uninit
fn main() { let x: i32; println!("{x}"); }
//# uninit_branch
fn f(b: bool) -> i32 { let x: i32; if b { x = 1; } x }
//# uninit_loop
fn f() -> i32 { let x: i32; while true { x = 1; break; } x }
//# uninit_field
struct S { a: i32 }
fn main() { let s: S; s.a = 1; }
//# match_moves
fn main() { let o = Some(String::new()); match o { Some(s) => drop(s), None => {} } println!("{}", o.is_some()); }
//# mut_ref_twice
fn f(a: &mut i32) { let b = a; let c = a; *b = 1; *c = 1; }
//# generic
fn f<T>(t: T) -> (T, T) { (t, t) }
//# box_out
fn f(b: &Box<String>) -> String { **b }
//# rc_out
use std::rc::Rc;
fn f(b: Rc<String>) -> String { *b }
//# method_self
fn main() { let v = vec![1]; let i = v.into_iter(); println!("{}", v.len()); }
//# for_takes
fn main() { let v = vec![1]; for _ in v {} println!("{}", v.len()); }
//# option_unwrap_ref
fn f(o: &Option<String>) -> String { o.unwrap() }
//# while_moves
fn f(mut v: Vec<i32>) { while v.len() < 3 { let w = v; } }
//# static_out
static S: String = String::new();
fn f() -> String { S }
//# explicit_drop
struct S; impl Drop for S { fn drop(&mut self) {} }
fn main() { let mut s = S; s.drop(); }
//# struct_rest
#[derive(Default)] struct S { a: String, b: String }
fn main() { let s = S::default(); let t = S { a: String::new(), ..s }; println!("{}", s.b); }
//# guard_gives
fn main() { let o = Some(String::new()); match o { Some(s) if { drop(s); false } => {} _ => {} } }
//# guard_changes
fn main() { let o = Some(1); match o { Some(mut s) if { s += 1; false } => {} _ => {} } }
//# guard_changes_ref
fn main() { let mut o = Some(1); match o { Some(ref mut s) if { *s += 1; false } => {} _ => {} } }
//# guard_changes_what
fn main() { let mut o = Some(1); match o { Some(1) if { o = None; false } => {} Some(_) => {} None => {} } }
//# guard_changes_what_bound
fn main() { let mut o = Some(1); match o { Some(ref a) if { o = None; false } => {} _ => {} } }
