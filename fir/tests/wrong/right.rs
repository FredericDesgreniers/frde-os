//# nll_branches
fn f<'a>(v: &'a mut Vec<i32>, b: bool) -> &'a mut i32 { if b { v.push(1); return &mut v[0]; } v.clear(); v.push(2); &mut v[0] }
fn main() { f(&mut vec![1], true); }
//# two_phase
fn main() { let mut v = vec![1]; v.push(v.len()); let n = v[0]; v[n] = 1; }
//# disjoint_fields
struct P { a: String, b: String }
fn main() { let mut p = P { a: String::new(), b: String::new() }; let a = &mut p.a; let b = &mut p.b; a.push('x'); b.push('y'); }
//# const_places
fn main() { let mut a = [1, 2, 3]; let x = &mut a[0]; *x = 1; a[1] = 2; }
//# list_walk
struct N { next: Option<Box<N>>, v: i32 }
fn last(mut n: &mut N) -> &mut i32 { while n.next.is_some() { n = n.next.as_mut().unwrap(); } &mut n.v }
fn main() { last(&mut N { next: None, v: 1 }); }
//# reborrow_shared
fn f<'a, 'b>(x: &'a &'b i32) -> &'b i32 { *x }
fn main() { f(&&1); }
//# const_promoted
fn f() -> &'static [i32] { &[1, 2] }
fn main() { f(); }
//# dangle_vec
fn main() { let v; let s = String::from("a"); v = vec![&s]; let _ = &v; }
//# closure_hr
fn call(f: impl Fn(&str) -> &str) -> usize { f(&String::from("ab")).len() }
fn main() { call(|s| &s[1..]); }
//# match_guard
fn main() { let mut o = Some(1); match o { Some(ref mut x) if *x > 0 => *x += 1, _ => o = None } println!("{o:?}"); }
//# implied
struct R<'a, 'b>(&'a &'b str);
fn f<'a, 'b>(r: R<'a, 'b>) -> &'a str { *r.0 }
fn main() { f(R(&"a")); }
//# swap
fn main() { let mut a = vec![1]; let mut b = vec![2]; std::mem::swap(&mut a, &mut b); let r = &mut a; r.push(1); b.push(r[0]); }
//# cond_move
fn main() { let s = String::new(); let r = &s; if r.is_empty() { drop(s); } }
//# assign_after
fn main() { let mut x = 1; let mut r = &x; println!("{r}"); let y = 2; r = &y; x = 3; println!("{r}{x}"); }
//# option_take
fn f(o: &mut Option<String>) -> Option<&mut String> { if let Some(s) = o { return Some(s) } None }
fn main() { f(&mut None); }
//# scope_threads
fn main() { let mut v = vec![1]; std::thread::scope(|s| { s.spawn(|| v.push(2)); }); println!("{}", v.len()); }
//# iter_mut_split
fn main() { let mut v = vec![1, 2]; let mut i = v.iter_mut(); let a = i.next().unwrap(); let b = i.next().unwrap(); std::mem::swap(a, b); println!("{v:?}"); }
//# generic_dyn_life
trait T { fn a(&self) {} }
fn f<'a, X: T + 'a>(x: X) -> Box<dyn T + 'a> { Box::new(x) }
struct X; impl T for X {}
fn main() { f(X).a(); }
//# guards
fn main() {
    let mut o = Some(String::from("a"));
    match o { Some(s) if s.len() > 3 => { drop(s); o = None } Some(mut s) if (|| s.len() == 1)() => { s.push('b'); o = Some(s); } _ => {} }
    match &mut o { Some(s) if s.is_empty() => s.push('c'), Some(s) if s.len() == 2 => s.push('d'), _ => {} }
    let (mut n, k) = (3, 4);
    match n { x if x > 3 => n = 1, mut x if x == k - 1 => { x += 1; n = x } _ => {} }
    println!("{o:?} {n}");
}
//# captures
fn main() {
    let mut x = 1; let r = &mut x;
    let mut f = || *r += 1; f(); f();
    let mut v = vec![1]; let mut g = move || { v.push(2); v.len() }; g();
    let s = String::from("a"); let h = move || s; println!("{}", h());
}
