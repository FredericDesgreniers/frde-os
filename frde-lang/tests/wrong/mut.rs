//# assign_twice
fn main() { let x = 1; x = 2; println!("{x}"); }
//# assign_loop
fn main() { let x; for i in 0..2 { x = i; } }
//# ref_mut_plain
fn main() { let x = 1; let y = &mut x; *y = 1; }
//# method_mut
fn main() { let v = vec![1]; v.push(2); }
//# param
fn f(v: Vec<i32>) { v.push(1) }
//# through_ref
fn f(v: &Vec<i32>) { v.push(1) }
//# through_ref_assign
fn f(v: &i32) { *v = 1 }
//# field_ref
struct S { a: i32 }
fn f(s: &S) { s.a = 1 }
//# self_ref
struct S { a: i32 }
impl S { fn f(&self) { self.a = 1 } }
//# self_value
struct S { a: i32 }
impl S { fn f(self) { self.a = 1 } }
//# field_plain
struct S { a: i32 }
fn main() { let s = S { a: 1 }; s.a = 2; }
//# index
fn main() { let a = [1]; a[0] = 2; }
//# index_vec
fn main() { let a = vec![1]; a[0] = 2; }
//# index_ref
fn f(a: &[i32]) { a[0] = 1 }
//# in_ref_mut
fn f(a: &&mut i32) { **a = 1 }
//# closure_plain
fn main() { let x = 1; let mut f = || x += 1; f(); }
//# closure_call
fn main() { let mut x = 1; let f = || x += 1; f(); }
//# closure_move
fn main() { let x = 1; let mut f = move || x += 1; f(); }
//# closure_fn
fn call(f: impl Fn()) { f() }
fn main() { let mut x = 1; call(|| x += 1); }
//# closure_param
fn main() { let f = |v: Vec<i32>| v.push(1); f(vec![]); }
//# pattern
fn main() { let (a, mut b) = (1, 2); a = 3; b = 3; }
//# match_pattern
fn main() { if let Some(x) = Some(1) { x += 1; } }
//# ref_pattern
fn main() { let o = Some(1); if let Some(x) = &o { *x += 1; } }
//# ref_mut_pattern
fn main() { let o = Some(1); if let Some(ref mut x) = o { *x += 1; } }
//# rc
use std::rc::Rc;
fn main() { let mut r = Rc::new(1); *r = 2; }
//# rc_vec
use std::rc::Rc;
fn main() { let mut r = Rc::new(vec![1]); r.push(2); }
//# box_plain
fn main() { let r = Box::new(1); *r = 2; }
//# static_plain
static X: i32 = 1;
fn main() { X = 2; }
//# const_plain
const X: i32 = 1;
fn main() { X = 2; }
//# raw_const
fn main() { let mut x = 1; let p = &raw const x; unsafe { *p = 2 } }
//# iter_plain
fn main() { let i = vec![1].into_iter(); i.next(); }
//# for_ref
fn main() { let mut v = vec![1]; for x in &v { *x = 1; } }
//# deref_mut_in_shared
fn f(v: &Box<i32>) { **v = 1 }
//# string_index
fn f(s: &mut str) { s[0] = 'a'; }
//# as_mut
fn f(o: &Option<i32>) { o.as_mut(); }
