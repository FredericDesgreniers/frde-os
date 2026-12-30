// What the classes of mistakes have in common that a review found: drops, one type made into another, what is given away in
// part, closures that are known later, and parts of lists. The answers are those of rustc.

// What a drop does: with something of its own, and with all that is in it.
//# right-drop_plain_reborrow
struct D<'a>(&'a mut Vec<u8>); fn main() { let mut v = vec![7u8; 99]; let q; { let d = D(&mut v); q = &mut d.0[0]; } *q = 1; println!("{q}"); }
//# drop_own
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn main() { let mut v = vec![7u8; 99]; let q; { let d = D(&mut v); q = &d.0[0]; } println!("{q}"); }
//# drop_own_in_struct
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } struct E<'a> { d: D<'a>, n: u8 } fn main() { let mut v = vec![7u8; 99]; let q; { let d = E { d: D(&mut v), n: 1 }; q = &d.d.0[0]; } println!("{q}"); }
//# drop_own_in_tuple
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn main() { let mut v = vec![7u8; 99]; let q; { let d = (1, D(&mut v)); q = &d.1.0[0]; } println!("{q}"); }
//# drop_own_in_array
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn main() { let mut v = vec![7u8; 99]; let q; { let d = [D(&mut v)]; q = &d[0].0[0]; } println!("{q}"); }
//# drop_own_in_box
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn main() { let mut v = vec![7u8; 99]; let q; { let d = Box::new(D(&mut v)); q = &d.0[0]; } println!("{q}"); }
//# drop_own_in_option
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn main() { let mut v = vec![7u8; 99]; let mut q: &u8 = &0; { let d = Some(D(&mut v)); if let Some(D(x)) = &d { q = &x[0]; } } println!("{q}"); }
//# drop_own_enum
enum D<'a> { A(&'a mut Vec<u8>), B } impl Drop for D<'_> { fn drop(&mut self) { if let D::A(x) = self { **x = vec![]; } } } fn main() { let mut v = vec![7u8; 99]; let mut q: &u8 = &0; { let mut d = D::B; d = D::A(&mut v); if let D::A(x) = &d { q = &x[0]; } } println!("{q}"); }
//# drop_own_enum_mut
enum D<'a> { A(&'a mut Vec<u8>), B } impl Drop for D<'_> { fn drop(&mut self) { if let D::A(x) = self { **x = vec![]; } } } fn main() { let mut v = vec![7u8; 99]; let mut w = vec![1]; let mut q = &mut w; { let mut d = D::A(&mut v); if let D::A(x) = &mut d { q = &mut **x; } } println!("{q:?}"); }
//# drop_own_assigned
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn main() { let (mut v, mut w) = (vec![7u8; 99], vec![1]); let mut d = D(&mut v); let q = &mut *d.0; d = D(&mut w); println!("{q:?}"); }
//# right-drop_plain_assigned
struct D<'a>(&'a mut Vec<u8>); fn main() { let (mut v, mut w) = (vec![7u8; 99], vec![1]); let mut d = D(&mut v); let q = &mut *d.0; d = D(&mut w); println!("{q:?} {:?}", d.0); }
//# drop_own_field_assigned
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } struct E<'a> { d: D<'a> } fn main() { let (mut v, mut w) = (vec![7u8; 99], vec![1]); let mut e = E { d: D(&mut v) }; let q = &mut *e.d.0; e.d = D(&mut w); println!("{q:?}"); }
//# drop_function
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn main() { let mut v = vec![7u8; 99]; let d = D(&mut v); let q = &d.0[0]; drop(d); println!("{q}"); }
//# right-drop_blind_box_deref
fn main() { let mut v = vec![7u8; 99]; let q; { let d = Box::new(&mut v); q = &mut **d; } q.push(1); println!("{}", q.len()); }
//# drop_vec_of_mut
fn main() { let mut v = vec![7u8; 99]; let q; { let d = vec![&mut v]; q = &d[0][0]; } println!("{q}"); }
//# drop_closure_holds
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn f<'a>(v: &'a mut Vec<u8>) -> &'a u8 { let d = D(v); let c = move || { let e = &d; e.0.len() }; c(); &d.0[0] } fn main() { let mut v = vec![7]; println!("{}", f(&mut v)); }
//# drop_own_returned
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn f<'a>(d: D<'a>) -> &'a u8 { &d.0[0] } fn main() { let mut v = vec![7]; println!("{}", f(D(&mut v))); }
//# right-drop_plain_returned
struct D<'a>(&'a mut Vec<u8>); fn f<'a>(d: D<'a>) -> &'a mut u8 { &mut d.0[0] } fn main() { let mut v = vec![7]; println!("{}", f(D(&mut v))); }
//# right-drop_closure_plain
fn main() { let mut v = vec![7u8]; let r = { let x = &mut v; let mut c = move || x.push(1); c(); 3 }; v.push(r); println!("{v:?}"); }
//# drop_partly
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn main() { let mut v = vec![7u8; 99]; let q; { let t = (D(&mut v), String::new()); let s = t.1; q = &t.0.0[0]; drop(s); } println!("{q}"); }
//# right-drop_partly_moved_on
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn main() { let mut v = vec![7u8; 99]; let d; let mut w = vec![1u8]; let q; { let t = (D(&mut v), &mut w); d = t.0; q = &mut *t.1; } q.push(d.0[0]); println!("{q:?}"); }
//# box_partly_moved_number
fn main() { let r; { let b = Box::new((String::from("a"), 1u8)); r = &b.1; let x = b.0; drop(x); } println!("{r}"); }
//# right-box_partly_moved_mut
fn main() { let mut n = 5; let r; { let b = Box::new((String::from("a"), &mut n)); r = &mut *b.1; let x = b.0; drop(x); } *r += 1; println!("{r}"); }
//# right-box_partly_moved_inside
fn main() { let b = Box::new((String::from("a"), 1u8)); let r = &b.1; let x = b.0; println!("{r}{x}"); }
//# box_in_box
fn main() { let r; { let b = Box::new((Box::new(1), String::new())); r = &*b.0; drop(b.1); } println!("{r}"); }
//# right-drop_generic
fn f<T: std::ops::DerefMut<Target = Vec<u8>>>(t: T) -> u8 { let mut t = t; let q = &mut t[0]; let r = *q; drop(t); r } fn main() { println!("{}", f(Box::new(vec![1]))); }
//# drop_generic_used
fn f<T: std::ops::Deref<Target = Vec<u8>>>(t: T) -> u8 { let q = &t[0]; drop(t); *q } fn main() { println!("{}", f(Box::new(vec![1]))); }
//# drop_dyn
trait T<'a> { fn get(&mut self) -> &mut &'a mut Vec<u8>; } fn f<'a>(mut b: Box<dyn T<'a> + 'a>) -> &'a u8 { &b.get()[0] } fn main() {}
//# drop_dyn_holds
fn main() { let d: Box<dyn std::fmt::Debug>; { let s = String::new(); d = Box::new(&s); } }
//# right-drop_blind_vec_holds
fn main() { let d; { let s = String::new(); d = vec![&s]; } }
//# right-drop_dyn_ref_blind
fn main() { let mut d = vec![]; { let s = String::new(); d.push(Some(Box::new(&s))); } }
//# drop_vec_of_own
struct D<'a>(&'a str); impl Drop for D<'_> { fn drop(&mut self) { println!("{}", self.0); } } fn main() { let d; { let s = String::from("a"); d = vec![D(&s)]; } }
//# drop_array_of_own
struct D<'a>(&'a str); impl Drop for D<'_> { fn drop(&mut self) { println!("{}", self.0); } } fn main() { let d; { let s = String::from("a"); d = [Some(D(&s)), None]; } }
//# drop_rc_of_own
struct D<'a>(&'a str); impl Drop for D<'_> { fn drop(&mut self) { println!("{}", self.0); } } fn main() { let d; { let s = String::from("a"); d = std::rc::Rc::new(D(&s)); } }
//# drop_map_of_own
use std::collections::*; struct D<'a>(&'a str); impl Drop for D<'_> { fn drop(&mut self) { println!("{}", self.0); } } fn main() { let mut d = HashMap::new(); { let s = String::from("a"); d.insert(1, D(&s)); } }
//# drop_deque_of_own
use std::collections::*; struct D<'a>(&'a str); impl Drop for D<'_> { fn drop(&mut self) { println!("{}", self.0); } } fn main() { let mut d = VecDeque::new(); { let s = String::from("a"); d.push_back(D(&s)); } }
//# drop_btree_of_own
use std::collections::*; struct D<'a>(&'a str); impl Drop for D<'_> { fn drop(&mut self) { println!("{}", self.0); } } fn main() { let mut d = BTreeMap::new(); { let s = String::from("a"); d.insert(1, D(&s)); } }
//# drop_refcell_of_own
struct D<'a>(&'a str); impl Drop for D<'_> { fn drop(&mut self) { println!("{}", self.0); } } fn main() { let d = std::cell::RefCell::new(None); { let s = String::from("a"); *d.borrow_mut() = Some(D(&s)); } }
//# drop_into_iter_of_own
struct D<'a>(&'a str); impl Drop for D<'_> { fn drop(&mut self) { println!("{}", self.0); } } fn main() { let d; { let s = String::from("a"); d = vec![D(&s)].into_iter(); } }
//# drop_closure_of_own
struct D<'a>(&'a str); impl Drop for D<'_> { fn drop(&mut self) { println!("{}", self.0); } } fn main() { let d; { let s = String::from("a"); let e = D(&s); d = move || { let _ = &e; }; } }
//# right-drop_closure_of_ref
fn main() { let d; { let s = String::from("a"); let e = &s; d = move || { let _ = e.len(); }; } }
//# right-drop_manually
struct D<'a>(&'a str); impl Drop for D<'_> { fn drop(&mut self) { println!("{}", self.0); } } fn main() { let d; { let s = String::from("a"); d = std::mem::ManuallyDrop::new(D(&s)); } }
//# right-drop_two_same_scope
struct D<'a>(Option<&'a D<'a>>); impl Drop for D<'_> { fn drop(&mut self) {} } fn main() { let (a, mut b); a = D(None); b = D(None); b.0 = Some(&a); }
//# drop_two_cyclic
use std::cell::Cell; struct D<'a>(Cell<Option<&'a D<'a>>>); impl Drop for D<'_> { fn drop(&mut self) {} } fn main() { let (a, b); a = D(Cell::new(None)); b = D(Cell::new(None)); a.0.set(Some(&b)); }
//# right-plain_two_cyclic
use std::cell::Cell; struct D<'a>(Cell<Option<&'a D<'a>>>); fn main() { let (a, b); a = D(Cell::new(None)); b = D(Cell::new(None)); a.0.set(Some(&b)); b.0.set(Some(&a)); }
//# drop_in_loop
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn main() { let mut v = vec![7u8; 99]; let mut q: &u8 = &1; for _ in 0..2 { println!("{q}"); let d = D(&mut v); q = &d.0[0]; } }
//# drop_guard
use std::cell::RefCell; fn main() { let c = RefCell::new(vec![1]); let q; { let g = c.borrow_mut(); q = &g[0]; } println!("{q}"); }
//# drop_mutex_guard
use std::sync::Mutex; fn main() { let c = Mutex::new(vec![1]); let q; { let mut g = c.lock().unwrap(); q = &mut g[0]; } println!("{q}"); }
//# right-drop_behind_two
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn main() { let mut v = vec![7u8; 99]; { let mut d = D(&mut v); let q; { let e = &mut d; q = &e.0[0]; } println!("{q}"); } }
//# drop_generic_struct
struct D<T: Default>(T); impl<T: Default> Drop for D<T> { fn drop(&mut self) { self.0 = T::default(); } } fn main() { let r; { let d = D(Box::new(3)); r = &*d.0; } println!("{r}"); }
//# union_fields
union U<'a> { a: &'a u8, b: usize } fn main() { let r; { let n = 3u8; let u = U { a: &n }; r = unsafe { u.a }; } println!("{r}"); }
//# replace_in_place
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn main() { let mut v = vec![7u8]; let mut w = vec![8u8]; let mut t = (D(&mut v), 1); let q = &t.0.0[0]; t = (D(&mut w), 2); println!("{q}{}", t.1); }

// One type made into another: unsized, borrowed, cast or pointed to.
//# un_refcell
use std::cell::RefCell; fn put<'a>(c: &RefCell<[&'a str]>, s: &'a str) { c.borrow_mut()[0] = s } fn main() { let c: RefCell<[&'static str; 1]> = RefCell::new(["a"]); { let s = String::from("gone gone"); put(&c, &s); } println!("{}", c.borrow()[0]); }
//# un_cell
use std::cell::Cell; fn main() { let c: Cell<[&'static str; 1]> = Cell::new(["a"]); { let s = String::from("a"); let d: &Cell<[&str]> = &c; d.as_slice_of_cells()[0].set(&s); } println!("{}", c.get()[0]); }
//# un_mutex
use std::sync::Mutex; fn put<'a>(c: &Mutex<[&'a str]>, s: &'a str) { c.lock().unwrap()[0] = s } fn main() { let c: Mutex<[&'static str; 1]> = Mutex::new(["a"]); { let s = String::from("a"); put(&c, &s); } println!("{}", c.lock().unwrap()[0]); }
//# un_rwlock
use std::sync::RwLock; fn put<'a>(c: &RwLock<[&'a str]>, s: &'a str) { c.write().unwrap()[0] = s } fn main() { let c: RwLock<[&'static str; 1]> = RwLock::new(["a"]); { let s = String::from("a"); put(&c, &s); } println!("{}", c.read().unwrap()[0]); }
//# un_rc_refcell
use std::{cell::RefCell, rc::Rc}; fn put<'a>(c: Rc<RefCell<[&'a str]>>, s: &'a str) { c.borrow_mut()[0] = s } fn main() { let c: Rc<RefCell<[&'static str; 1]>> = Rc::new(RefCell::new(["a"])); { let s = String::from("a"); put(c.clone(), &s); } println!("{}", c.borrow()[0]); }
//# un_own
use std::cell::Cell; struct S<U, T: ?Sized> { c: Cell<U>, t: T } fn put<'a>(c: &S<&'a str, [u8]>, s: &'a str) { c.c.set(s); let _ = c.t.len(); } fn main() { let c: S<&'static str, [u8; 1]> = S { c: Cell::new("a"), t: [1] }; { let s = String::from("a"); put(&c, &s); } println!("{}", c.c.get()); }
//# un_own_dyn
use std::{cell::Cell, fmt::Debug}; struct S<U, T: ?Sized> { c: Cell<U>, t: T } fn put<'a>(c: &S<&'a str, dyn Debug>, s: &'a str) { c.c.set(s); let _ = &c.t; } fn main() { let c: S<&'static str, u8> = S { c: Cell::new("a"), t: 1 }; { let s = String::from("a"); put(&c, &s); } println!("{}", c.c.get()); }
//# un_own_life
use std::cell::Cell; struct S<'x, T: ?Sized> { c: Cell<&'x str>, t: T } fn put<'a>(c: &S<'a, [u8]>, s: &'a str) { c.c.set(s); let _ = c.t.len(); } fn main() { let c: S<'static, [u8; 1]> = S { c: Cell::new("a"), t: [1] }; { let s = String::from("a"); put(&c, &s); } println!("{}", c.c.get()); }
//# un_mut
fn put<'a>(c: &mut [&'a str], s: &'a str) { c[0] = s } fn main() { let mut c: [&'static str; 1] = ["a"]; { let s = String::from("a"); put(&mut c, &s); } println!("{}", c[0]); }
//# un_slice_contra
fn f<'a>(c: &[fn(&'a str)], s: &'a str) { c[0](s) } fn main() { let mut k = vec![]; let c: [fn(&'static str); 1] = [|s| println!("{s}")]; { let s = String::from("a"); f(&c, &s); } k.push(1); }
//# un_dyn_lasts
use std::fmt::Debug; fn f<'a>(s: &'a String) -> Box<dyn Debug + 'static> { Box::new(s) } fn main() { println!("{:?}", f(&String::new())); }
//# un_dyn_assoc
trait T { type O; fn get(&self) -> Self::O; } impl<'a> T for &'a str { type O = &'a str; fn get(&self) -> &'a str { self } } fn f<'a>(s: &'a str) -> &'static str { let d: &dyn T<O = &'static str> = &s; d.get() } fn main() { println!("{}", f("a")); }
//# un_dyn_arg
trait T<X> { fn put(&self, x: X); } impl<'a> T<&'a str> for std::cell::Cell<&'a str> { fn put(&self, x: &'a str) { self.set(x) } } fn f(c: &std::cell::Cell<&'static str>, s: &str) { let d: &dyn T<&str> = c; d.put(s) } fn main() { f(&std::cell::Cell::new("a"), "b"); }
//# un_dyn_to_dyn
trait A<'x> { fn get(&self) -> &'x str; } trait B<'x>: A<'x> {} struct S<'x>(&'x str); impl<'x> A<'x> for S<'x> { fn get(&self) -> &'x str { self.0 } } impl<'x> B<'x> for S<'x> {} fn f<'a>(d: &dyn B<'a>) -> &'static str { let e: &dyn A<'static> = d; e.get() } fn main() { println!("{}", f(&S("a"))); }
//# un_dyn_to_dyn_longer
trait A {} trait B: A {} fn f<'a>(d: Box<dyn B + 'a>) -> Box<dyn A + 'static> { d } fn main() {}
//# right-un_mut_dyn_shorter
use std::fmt::Debug; fn f<'a>(d: &'a mut (dyn Debug + 'static)) -> &'a mut (dyn Debug + 'a) { d } fn main() { println!("{:?}", f(&mut 1)); }
//# un_mut_mut_dyn
use std::fmt::Debug; fn f<'a, 'b>(d: &'b mut &'a mut (dyn Debug + 'static)) -> &'b mut &'a mut (dyn Debug + 'a) { d } fn main() {}
//# un_refcell_box_dyn
use std::{cell::RefCell, fmt::Debug}; fn f<'a>(d: &RefCell<Box<dyn Debug + 'static>>, s: &'a str) { let e: &RefCell<Box<dyn Debug + 'a>> = d; *e.borrow_mut() = Box::new(s); } fn main() { f(&RefCell::new(Box::new(1)), "a") }
//# cast_unsafe_fn
fn main() { let p: fn(&'static str) -> &'static str = |x| x; let q: unsafe fn(&str) -> &'static str = p; let r; { let s = String::from("gone gone gone gone"); r = unsafe { q(&s) }; } println!("{r}"); }
//# cast_unsafe_fn_as
fn main() { let p: fn(&'static str) -> &'static str = |x| x; let q = p as unsafe fn(&str) -> &'static str; println!("{}", unsafe { q("a") }); }
//# cast_unsafe_fn_item
fn id<'a>(s: &'a str) -> &'a str { s } fn main() { let q: unsafe fn(&str) -> &'static str = id; println!("{}", unsafe { q("a") }); }
//# cast_unsafe_closure
fn main() { let q: unsafe fn(&str) -> &'static str = |x| x; println!("{}", unsafe { q("a") }); }
//# cast_fn_ptr
fn main() { let p: fn(&'static str) = |_| {}; let q = p as fn(&str); q("a"); }
//# cast_ptr_mut_const
struct W<'a>(&'a str); fn f<'a>(p: *mut W<'a>) -> *const W<'static> { p } fn main() {}
//# right-cast_ptr_same
fn f<'a>(p: *const &'a str) -> *const &'static str { p as *const &'static str } fn main() {}
//# right-cast_ptr_same_mut
fn f<'a>(p: *mut &'static str) -> *mut &'a str { p as *mut &'a str } fn main() {}
//# cast_ref_mut_ptr
fn f<'a>(p: &mut &'static str) -> *mut &'a str { p as *mut &'a str } fn main() {}
//# cast_ref_ptr_longer
fn f<'a>(p: &&'a str) -> *const &'static str { p as *const &'static str } fn main() {}
//# cast_array_ptr
fn f<'a>(p: &[&'a str; 2]) -> *const &'static str { p as *const &'static str } fn main() {}
//# cast_ref_slice_ptr
fn f<'a>(p: &[&'a str; 2]) -> *const [&'static str] { p } fn main() {}
//# cast_ref_slice_mut_ptr
fn f<'a>(p: &mut [&'static str; 2]) -> *mut [&'a str] { p } fn main() {}
//# cast_ptr_dyn
use std::fmt::Debug; fn f<'a>(p: *const (dyn Debug + 'a)) -> *const (dyn Debug + 'static) { p as *const (dyn Debug + 'static) } fn main() {}
//# reborrow_mut
fn f<'a>(p: &'a mut &'static str) -> &'a mut &'a str { &mut *p } fn main() {}
//# reborrow_mut_through_shared
fn f<'a, 'b>(p: &'a &'b mut u8) -> &'b u8 { &**p } fn main() {}
//# raw_mut
fn f<'a>(mut p: &'static str) -> *mut &'a str { &raw mut p } fn main() {}
//# point_fn_item
fn f<'a, 'b>(a: &'a str, _: &'b str) -> &'a str { a } fn main() { let g: for<'a> fn(&'a str, &'static str) -> &'a str = f; let h: for<'a, 'b> fn(&'a str, &'b str) -> &'b str = f; println!("{}{}", g("a", "b"), h("a", "b")); }
//# point_closure
fn main() { let g: fn(&str) -> &'static str = |x| x; println!("{}", g("a")); }
//# un_box_closure
fn f<'a>(s: &'a str) -> Box<dyn Fn() -> &'static str + 'a> { Box::new(move || s) } fn main() { println!("{}", f("a")()); }
//# un_nested_cells
use std::cell::*; struct S<T: ?Sized>(u8, RefCell<T>); fn put<'a>(c: &S<[&'a str]>, s: &'a str) { c.1.borrow_mut()[0] = s } fn main() { let c: S<[&'static str; 1]> = S(1, RefCell::new(["a"])); { let s = String::from("a"); put(&c, &s); } println!("{}", c.1.borrow()[0]); }

// What was given away, or only a part of it.
//# mv_write_through
fn main() { let mut x = vec![1u8; 99]; let s = (&mut x,); let t = s.0; let p = &t[0]; *s.0 = vec![]; println!("{p}"); }
//# mv_write_through_struct
struct S<'a> { a: &'a mut Vec<u8>, b: u8 } fn main() { let mut x = vec![1u8; 99]; let s = S { a: &mut x, b: 1 }; let t = S { b: 2, ..s }; let p = &t.a[0]; *s.a = vec![]; println!("{p}"); }
//# mv_write_through_field
struct V { v: Vec<u8> } fn main() { let mut x = V { v: vec![1u8; 99] }; let s = (&mut x,); let t = s.0; let p = &t.v[0]; s.0.v = vec![]; println!("{p}"); }
//# mv_write_through_branch
fn main() { let mut x = vec![1u8; 99]; let s = (&mut x,); let mut k = None; if std::env::args().count() == 1 { k = Some(s.0); } *s.0 = vec![]; println!("{k:?}"); }
//# mv_write_through_closure
fn main() { let mut x = vec![1u8; 99]; let s = (&mut x,); let c = move || s.0.len(); *s.0 = vec![]; println!("{}", c()); }
//# mv_write_through_box
fn main() { let s = (Box::new(1),); let t = s.0; let mut s = s; *s.0 = 2; println!("{t}"); }
//# mv_write_through_box2
fn main() { let mut s = (Box::new(1), 2); let t = s.0; *s.0 = 2; println!("{t}{}", s.1); }
//# mv_write_field_of_moved
struct S { a: (String, u8), b: u8 } fn main() { let mut s = S { a: (String::new(), 1), b: 2 }; let t = s.a; s.a.0 = String::from("b"); println!("{t:?}{}", s.b); }
//# mv_write_part_of_moved
fn main() { let mut s = ((String::new(), 1), 2); if s.1 == 2 { drop(s.0); } else { drop(s.0.0); } s.0.0 = String::from("b"); }
//# mv_write_field_of_whole
fn main() { let mut s = (String::new(), 1); let t = s; s.0 = String::from("b"); println!("{t:?}"); }
//# mv_write_field_of_nothing
fn main() { let mut s: (String, u8); s.0 = String::from("b"); }
//# mv_read_through
fn main() { let mut x = vec![1u8; 99]; let s = (&mut x,); let t = s.0; println!("{}{}", s.0.len(), t.len()); }
//# mv_borrow_through
fn main() { let mut x = vec![1u8; 99]; let s = (&mut x,); let t = s.0; let r = &mut *s.0; r.push(1); t.push(1); }
//# mv_borrow_through_shared
fn main() { let mut x = vec![1u8; 99]; let s = (&mut x,); let t = s.0; let r = &**&s.0; println!("{}", r.len()); t.push(1); }
//# mv_borrow_whole
fn main() { let s = (String::new(), 1); let t = s.0; let r = &s; println!("{t}{}", r.1); }
//# mv_pattern
fn main() { let mut x = 1; let s = (&mut x, 2); let (a, b) = s; *s.0 = b; *a = 3; }
//# mv_pattern_enum
fn main() { let mut x = 1; let mut s = Some(&mut x); if let Some(a) = s { *a = 2; } if let Some(b) = &mut s { **b = 3; } }
//# mv_pattern_enum_write
enum E<'a> { A(&'a mut u8, u8), B } fn main() { let mut x = 1; let s = E::A(&mut x, 2); match s { E::A(a, _) => { *a = 1; } E::B => {} } match s { E::A(_, n) => println!("{n}"), E::B => {} } }
//# mv_loop
fn main() { let mut x = 1; let s = (&mut x,); for _ in 0..2 { let t = s.0; *t += 1; } }
//# mv_loop_write
fn main() { let mut x = 1; let s = (&mut x,); let mut k = vec![]; loop { *s.0 = 1; if k.len() > 1 { break; } k.push(s.0); } }
//# mv_array_index
fn main() { let a = [String::from("a"), String::from("b")]; let [x, _] = a; let i = 0; println!("{x}{}", a[i]); }
//# mv_array_index_const
fn main() { let a = [String::from("a"), String::from("b")]; let [x, _] = a; println!("{x}{}", a[1]); }
//# mv_array_index_write
fn main() { let mut a = [String::from("a"), String::from("b")]; let [x, _] = a; let i = 0; a[i] = String::new(); println!("{x}"); }
//# mv_array_rest
fn main() { let a = [String::from("a"), String::from("b"), String::from("c")]; let [x, ..] = a; let [_, r @ ..] = &a; println!("{x}{r:?}"); }
//# mv_array_rest_gone
fn main() { let a = [String::from("a"), String::from("b"), String::from("c")]; let [.., x] = a; let [_, r @ ..] = &a; println!("{x}{r:?}"); }
//# mv_array_last_first
fn main() { let a = [String::from("a"), String::from("b")]; let [.., x] = a; let [_, y] = a; println!("{x}{y}"); }
//# mv_array_whole
fn main() { let a = [String::from("a"), String::from("b")]; let [.., x] = a; println!("{x}{a:?}"); }
//# mv_array_loop
fn main() { let a = [String::from("a"), String::from("b")]; let [x, _] = a; for s in &a { println!("{s}{x}"); } }
//# mv_array_len
fn main() { let a = [String::from("a"), String::from("b")]; let [x, _] = a; println!("{x}{}", a.len()); }
//# mv_array_mut_refs
fn main() { let (mut x, mut y) = (1, 2); let a = [&mut x, &mut y]; let [p, _] = a; let i = 0; *a[i] = 3; *p = 4; }
//# mv_array_mut_refs_const
fn main() { let (mut x, mut y) = (1, 2); let a = [&mut x, &mut y]; let [p, _] = a; *a[0] = 3; *p = 4; }
//# mv_array_mut_refs_other
fn main() { let (mut x, mut y) = (1, 2); let a = [&mut x, &mut y]; let [p, _] = a; *a[1] = 3; *p = 4; println!("{x}{y}"); }
//# mv_drop_field_twice
fn main() { let s = (Box::new(1), 2); drop(s.0); drop(s.0); }
//# mv_drop_whole_after
fn main() { let s = (Box::new(1), 2); drop(s.0); drop(s); }
//# mv_out_of_drop
struct D(String); impl Drop for D { fn drop(&mut self) {} } fn main() { let d = D(String::new()); let s = d.0; }
//# mv_out_of_ref
fn main() { let s = (String::new(), 1); let r = &s; let t = r.0; }
//# mv_out_of_mut
fn f(r: &mut (String, u8)) -> String { r.0 } fn main() {}
//# mv_box_deref_mut_ref
fn main() { let mut x = 1; let b = Box::new((&mut x, 2)); let t = b.0; *b.0 = 5; *t = 1; }
//# mv_whole_box_then
fn main() { let mut b = Box::new(1); let c = b; *b = 2; println!("{c}"); }
//# mv_deref_field_of_box
fn main() { let mut b = Box::new((Box::new(1), 1)); let c = b.0; *b.0 = 2; println!("{c}{}", b.1); }
//# mv_mut_plain
fn main() { let mut x = 1; let a = &mut x; let b = a; *a = 2; *b = 1; }
//# mv_then_reborrow_struct
fn main() { let mut x = 1; let s = (&mut x,); let t = &mut *s.0; *s.0 = 2; *t = 3; }
//# mv_uninit_through
fn main() { let s: (&mut u8,); *s.0 = 1; }
//# mv_uninit_maybe
fn main() { let mut x = 1; let s: (&mut u8,); if std::env::args().count() == 1 { s = (&mut x,); } *s.0 = 1; }
//# mv_add_assign
fn main() { let mut x = 1; let s = (&mut x,); let t = s.0; *s.0 += 1; *t = 1; }
//# mv_index_assign
fn main() { let mut x = vec![1]; let s = (&mut x,); let t = s.0; s.0[0] = 1; t.push(1); }
//# mv_index_assign_array
fn main() { let mut x = [1, 2]; let s = (&mut x,); let t = s.0; s.0[0] = 1; t[1] = 1; }
//# mv_index_by_moved
fn main() { let mut x = [1, 2]; let s = (&mut x,); let t = s.0; let i = 1; s.0[i] = 1; t[1] = 1; }

// Closures whose type is only known later.
//# right-cl_none
fn main() { let x = 3; let mut f = None; f = Some(move |y: i32| y + x); println!("{}", f.unwrap()(4)); }
//# right-cl_vec_push
fn main() { let k = 3; let mut v = Vec::new(); v.push(|y: i32| y + k); println!("{}", v[0](4)); }
//# cl_vec_push_escapes
fn main() { let mut v = Vec::new(); { let k = String::from("a"); v.push(|y: usize| y + k.len()); } println!("{}", v[0](4)); }
//# cl_none_escapes
fn main() { let mut f = None; { let k = String::from("a"); f = Some(|| k.len()); } println!("{}", f.unwrap()()); }
//# cl_none_static
fn f<'a>(k: &'a str) -> Option<Box<dyn Fn() -> usize + 'static>> { let mut f = None; f = Some(move || k.len()); f.map(|f| Box::new(f) as Box<dyn Fn() -> usize>) } fn main() { f("a"); }
//# right-cl_nested
fn main() { let k = 3; let mut v = Vec::new(); let g = |y: i32| y + k; v.push(move |z: i32| g(z) + 1); println!("{}", v[0](4)); }
//# right-cl_nested_both
fn main() { let mut v = Vec::new(); let mut w = Vec::new(); let k = 1; w.push(|y: i32| y + k); v.push(move |z: i32| w[0](z) + 1); println!("{}", v[0](4)); }
//# right-cl_param_is_closure
fn main() { let k = 1; let f = |h| { let _ = &h; 1 }; println!("{}", f(|x: i32| x + k)); }
//# right-cl_param_fn_closure
fn call<F: Fn(i32) -> i32>(f: F) -> i32 { f(1) } fn main() { let k = 1; let f = |h| call(h); println!("{}", f(|x: i32| x + k)); }
//# cl_in_itself
fn main() { let mut f = None; f = Some(|| { let _ = &f; 1 }); }
//# cl_param_holds_itself
fn main() { let g = |h| { let _ = &h; }; g(|| { let _ = &g; }); }
//# right-cl_in_struct
struct S<F> { f: Option<F>, n: u8 } fn main() { let k = 1; let mut s = S { f: None, n: 1 }; s.f = Some(|x: i32| x + k); println!("{}{}", s.f.unwrap()(1), s.n); }
//# right-cl_struct_new
struct S<F> { f: Vec<F> } impl<F: Fn() -> usize> S<F> { fn new() -> S<F> { S { f: vec![] } } fn add(&mut self, f: F) { self.f.push(f) } fn all(&self) -> usize { self.f.iter().map(|f| f()).sum() } } fn main() { let k = String::from("a"); let mut s = S::new(); s.add(|| k.len()); println!("{}", s.all()); }
//# cl_struct_new_escapes
struct S<F> { f: Vec<F> } impl<F: Fn() -> usize> S<F> { fn new() -> S<F> { S { f: vec![] } } fn add(&mut self, f: F) { self.f.push(f) } fn all(&self) -> usize { self.f.iter().map(|f| f()).sum() } } fn main() { let mut s = S::new(); { let k = String::from("a"); s.add(|| k.len()); } println!("{}", s.all()); }
//# right-cl_map
use std::collections::HashMap; fn main() { let k = 1; let mut m = HashMap::new(); m.insert(1, |x: i32| x + k); println!("{}", m[&1](2)); }
//# right-cl_loop
fn main() { let mut v = Vec::new(); for i in 0..3 { v.push(move |x: i32| x + i); } println!("{}", v.iter().map(|f| f(1)).sum::<i32>()); }
//# cl_loop_escapes
fn main() { let mut v = Vec::new(); for i in 0..3 { let s = vec![i]; v.push(|| s.len()); } println!("{}", v.iter().map(|f| f()).sum::<usize>()); }
//# right-cl_inner_vec
fn main() { let c = || { let k = 2; let mut v = Vec::new(); v.push(move |x: i32| x + k); v[0](1) }; println!("{}", c()); }
//# right-cl_inner_vec_returned
fn main() { let k = 2; let c = || { let mut v = Vec::new(); v.push(|x: i32| x + k); v }; println!("{}", c()[0](1)); }
//# cl_inner_vec_returned_gone
fn main() { let c = || { let k = String::new(); let mut v = Vec::new(); v.push(|x: usize| x + k.len()); v }; println!("{}", c()[0](1)); }
//# right-cl_any_life
fn main() { let mut v = Vec::new(); v.push(|x: &str| x.len()); { let s = String::from("a"); println!("{}", v[0](&s)); } println!("{}", v[0]("abc")); }
//# right-cl_any_life_ret
fn main() { let mut f = None; f = Some(|x: &'static str| -> &'static str { x }); println!("{}", f.unwrap()("a")); }
//# right-cl_array
fn main() { let k = 1; let mut a = [None, None]; a[0] = Some(|x: i32| x + k); println!("{}{}", a[0].unwrap()(1), a[1].is_none()); }
//# right-cl_option_take
fn main() { let k = String::from("a"); let mut f = None; for _ in 0..2 { if f.is_none() { f = Some(|| k.len()); } } println!("{}", f.take().unwrap()()); }
//# cl_mut_changes_used
fn main() { let mut n = 0; let mut v = Vec::new(); v.push(|| n += 1); println!("{n}"); v[0](); }
//# right-cl_mem_replace
fn main() { let k = 1; let mut f = None; std::mem::swap(&mut f, &mut Some(|x: i32| x + k)); println!("{}", f.unwrap()(1)); }
//# right-cl_tuple
fn main() { let k = 1; let (mut a, mut b) = (None, Vec::new()); a = Some(|x: i32| x + k); b.push(|x: i32| x - k); println!("{}{}", a.unwrap()(1), b[0](1)); }
//# right-cl_default
fn d<T>() -> Option<T> { None } fn main() { let mut f = d(); if f.is_none() { f = Some(|| 1); } println!("{}", f.unwrap()()); }
//# right-cl_kept_ref
fn main() { let f: &'static dyn Fn(i32) -> i32 = &|x| x + 1; println!("{}", f(1)); }
//# right-cl_phantom
use std::marker::PhantomData; struct P<F>(PhantomData<F>); fn p<F>(_: &F) -> P<F> { P(PhantomData) } fn main() { let mut a = P(PhantomData); let k = 1; a = p(&|x: i32| x + k); let _ = a.0; }
//# right-cl_iter_adapters
fn main() { let k = 1; let mut it = None; it = Some([1, 2].iter().map(|x| x + k).filter(|x| *x > k)); println!("{:?}", it.unwrap().collect::<Vec<_>>()); }
//# cl_iter_escapes
fn main() { let mut it = None; { let k = String::from("a"); it = Some([1usize, 2].iter().map(|x| x + k.len())); } println!("{:?}", it.unwrap().collect::<Vec<_>>()); }
//# right-cl_holds_vec_of
fn main() { let k = 1; let mut v = Vec::new(); let c = |v: &Vec<_>| v.len(); println!("{}", c(&v)); v.push(|x: i32| x + k); println!("{}", v[0](1)); }
//# right-cl_box_dyn_in_held
fn main() { let g: Box<dyn Fn(&str) -> usize> = Box::new(|s| s.len()); let mut v = Vec::new(); v.push(move || { let s = String::from("a"); g(&s) }); println!("{}", v[0]()); }

// Parts of lists.
//# right-sl_ends
fn f(v: &mut [String]) { if let [a, .., b] = v { std::mem::swap(a, b); } } fn main() { let mut v = [String::from("a"), String::from("b")]; f(&mut v); println!("{v:?}"); }
//# right-sl_ends_middle
fn f(v: &mut [String]) { if let [a, m @ .., b] = v { std::mem::swap(a, b); m[0].push('x'); a.push('y'); } } fn main() { let mut v = [String::from("a"), String::from("c"), String::from("b")]; f(&mut v); println!("{v:?}"); }
//# right-sl_two_each
fn f(v: &mut [String]) { if let [a, b, .., c, d] = v { std::mem::swap(a, c); std::mem::swap(b, d); std::mem::swap(a, d); std::mem::swap(b, c); } } fn main() { let mut v = [1, 2, 3, 4].map(|x: i32| x.to_string()); f(&mut v); println!("{v:?}"); }
//# sl_two_patterns
fn f(v: &mut [String]) { if let [a, ..] = v { if let [.., b] = v { std::mem::swap(a, b); } } } fn main() {}
//# right-sl_two_patterns_longer
fn f(v: &mut [String]) { if let [a, _, ..] = v { if let [.., b] = v { std::mem::swap(a, b); } } } fn main() { let mut v = [String::from("a"), String::from("b")]; f(&mut v); println!("{v:?}"); }
//# sl_two_patterns_longer2
fn f(v: &mut [String]) { if let [a, ..] = v { if let [.., b, _] = v { std::mem::swap(a, b); } } } fn main() {}
//# sl_two_patterns_second
fn f(v: &mut [String]) { if let [_, a, ..] = v { if let [.., b, _, _] = v { std::mem::swap(a, b); } } } fn main() {}
//# sl_cut_cut
fn f(v: &mut [String]) { if let [a @ .., _] = v { if let [_, b @ ..] = v { a[0].push('a'); b[0].push('b'); a[0].push('c'); } } } fn main() {}
//# right-sl_cut_first
fn f(v: &mut [String]) { if let [_, r @ ..] = v { if let [a, ..] = v { a.push('a'); r[0].push('a'); } } } fn main() { let mut v = [String::from("a"), String::from("b")]; f(&mut v); println!("{v:?}"); }
//# sl_cut_first_in
fn f(v: &mut [String]) { if let [r @ .., _] = v { if let [a, _, ..] = v { a.push('a'); r[0].push('a'); } } } fn main() {}
//# sl_index
fn f(v: &mut [String], i: usize) { if let [a, ..] = v { let b = &mut v[i]; a.push('a'); b.push('b'); } } fn main() {}
//# sl_same_twice
fn f(v: &mut [String]) { if let [a, ..] = v { if let [b, ..] = v { a.push('a'); b.push('b'); } } } fn main() {}
//# sl_same_twice_last
fn f(v: &mut [String]) { if let [.., a] = v { if let [.., b] = v { a.push('a'); b.push('b'); } } } fn main() {}
//# sl_same_twice_last_other_len
fn f(v: &mut [String]) { if let [.., a] = v { if let [_, .., b] = v { a.push('a'); b.push('b'); } } } fn main() {}
//# right-sl_array_ends
fn main() { let mut v = [1, 2, 3].map(|x: i32| x.to_string()); let [a, .., b] = &mut v; std::mem::swap(a, b); println!("{v:?}"); }
//# sl_array_two_patterns
fn main() { let mut v = [1, 2, 3].map(|x: i32| x.to_string()); let [a, ..] = &mut v; let [.., b] = &mut v; std::mem::swap(a, b); println!("{v:?}"); }
//# sl_array_two_patterns_same
fn main() { let mut v = [1, 2, 3].map(|x: i32| x.to_string()); let [_, a, ..] = &mut v; let [.., b, _] = &mut v; std::mem::swap(a, b); println!("{v:?}"); }
//# sl_array_cuts
fn main() { let mut v = [1, 2, 3, 4].map(|x: i32| x.to_string()); let [a @ .., _, _] = &mut v; let [_, _, b @ ..] = &mut v; std::mem::swap(&mut a[0], &mut b[0]); println!("{v:?}"); }
//# sl_array_cuts_meet
fn main() { let mut v = [1, 2, 3, 4].map(|x: i32| x.to_string()); let [a @ .., _] = &mut v; let [_, _, b @ ..] = &mut v; std::mem::swap(&mut a[0], &mut b[0]); println!("{v:?}"); }
//# sl_array_cut_nth
fn main() { let mut v = [1, 2, 3].map(|x: i32| x.to_string()); let [a @ .., _] = &mut v; let [_, _, b] = &mut v; std::mem::swap(&mut a[0], b); println!("{v:?}"); }
//# sl_array_cut_nth_in
fn main() { let mut v = [1, 2, 3].map(|x: i32| x.to_string()); let [a @ .., _] = &mut v; let [_, b, _] = &mut v; std::mem::swap(&mut a[0], b); println!("{v:?}"); }
//# sl_array_index_const
fn main() { let mut v = [1, 2, 3].map(|x: i32| x.to_string()); let [a, ..] = &mut v; v[1].push('a'); a.push('b'); println!("{v:?}"); }
//# sl_array_ref_then_change
fn main() { let mut v = [1, 2, 3].map(|x: i32| x.to_string()); let [a, .., b] = &v; v[1] = String::new(); println!("{a}{b}"); }
//# right-sl_shared
fn f(v: &[String]) -> usize { if let [a, .., b] = v { a.len() + b.len() } else { 0 } } fn main() { println!("{}", f(&["a".to_string(), "bc".to_string()])); }
//# sl_shared_then_change
fn f(v: &mut Vec<String>) { if let [a, .., b] = &v[..] { v.push(String::new()); println!("{a}{b}"); } } fn main() {}
//# right-sl_ref_mut_binding
fn main() { let mut v = [1, 2, 3].map(|x: i32| x.to_string()); let [ref mut a, .., ref mut b] = v; std::mem::swap(a, b); println!("{v:?}"); }
//# right-sl_nested
fn f(v: &mut [(String, String)]) { if let [(a, b), .., (c, d)] = v { std::mem::swap(a, c); std::mem::swap(b, d); std::mem::swap(a, d); } } fn main() { let mut v = [(String::from("a"), String::from("b")), (String::from("c"), String::from("d"))]; f(&mut v); println!("{v:?}"); }
//# right-sl_nested_two_patterns
fn f(v: &mut [(String, String)]) { if let [(a, _), ..] = v { if let [.., (_, d)] = v { std::mem::swap(a, d); } } } fn main() { let mut v = [(String::from("a"), String::from("b"))]; f(&mut v); println!("{v:?}"); }
//# right-sl_or
fn f(v: &mut [String]) { if let [a, b] | [a, _, b] = v { std::mem::swap(a, b); } } fn main() { let mut v = [1, 2, 3].map(|x: i32| x.to_string()); f(&mut v); println!("{v:?}"); }
//# right-sl_match_arms
fn f(v: &mut [String]) -> &mut String { match v { [a] => a, [a, .., b] => { a.push('a'); b } [] => panic!() } } fn main() { let mut v = [1, 2, 3].map(|x: i32| x.to_string()); f(&mut v).push('c'); println!("{v:?}"); }
//# right-sl_move_array_ends
fn main() { let v = [1, 2, 3].map(|x: i32| x.to_string()); let [a, .., b] = v; println!("{a}{b}"); }
//# right-sl_move_array_middle_drops
struct D(u8); impl Drop for D { fn drop(&mut self) { println!("gone {}", self.0); } } fn main() { let v = [D(1), D(2), D(3)]; let [a, .., b] = v; println!("{}{}", a.0, b.0); }
//# sl_move_out_of_slice
fn f(v: &mut [String]) -> String { if let [a, ..] = v { *a } else { String::new() } } fn main() {}
//# right-sl_box_slice
fn main() { let mut v: Box<[String]> = Box::new([1, 2, 3].map(|x: i32| x.to_string())); if let [a, .., b] = &mut *v { std::mem::swap(a, b); } println!("{v:?}"); }
//# right-sl_vec_kept_past
fn f<'a>(v: &'a mut [String]) -> (&'a mut String, &'a mut String) { let [a, .., b] = v else { panic!() }; (a, b) } fn main() { let mut v = [1, 2, 3].map(|x: i32| x.to_string()); let (a, b) = f(&mut v); std::mem::swap(a, b); println!("{v:?}"); }
//# right-sl_cut_len
fn f(v: &mut [u8]) { let [a, m @ .., b] = v else { return }; let n = m.len() as u8; *a = n; *b = n; m.fill(9); } fn main() { let mut v = [1, 2, 3, 4]; f(&mut v); println!("{v:?}"); }
//# right-sl_copy
fn main() { let mut v = [1u8, 2, 3]; let [a, .., b] = v; v[0] = 5; println!("{a}{b}{v:?}"); let [_, r @ ..] = v; println!("{r:?}"); }

// More of each.
//# right-x_call_mut_in_list
fn main() { let mut n = 0; let mut v: Vec<Box<dyn FnMut()>> = vec![]; v.push(Box::new(|| n += 1)); v[0](); for f in v.iter_mut() { f(); } drop(v); println!("{n}"); }
//# right-x_iter_mut_closures
fn main() { let mut n = 0; { let mut v = Vec::new(); v.push(|| n += 1); for f in &mut v { f(); f(); } } println!("{n}"); }
//# right-x_said_part_closure
fn main() { let g: Box<dyn Fn(&str) -> usize> = Box::new(|s| s.len()); let v: Vec<(&'static str, _)> = { let mut v = Vec::new(); v.push(("a", move || { let s = String::from("a"); g(&s) })); v }; println!("{}{}", v[0].0, v[0].1()); }
//# x_said_part_closure_wrong
fn f(s: &str) { let mut v: Vec<(&'static str, _)> = Vec::new(); v.push((s, |x: u8| x)); println!("{}", v[0].1(1)); } fn main() { f("a") }
//# right-x_said_part_closure_right
fn f(s: &'static str) { let mut v: Vec<(&'static str, _)> = Vec::new(); v.push((s, |x: u8| x)); println!("{}", v[0].1(1)); } fn main() { f("a") }
//# right-x_not_made
fn main() { if false { return; } loop { break; let c = |x: u8| x; c(1); } let mut f = None; if f.is_some() { f = Some(|x: u8| x); } println!("{}", f.is_none()); }
//# right-x_param_of_param
fn main() { let k = 2; let a = |f: &dyn Fn(i32) -> i32| f(1); let b = |h| { let _ = &h; a(&|x| x + k) }; println!("{}", b(|y: i32| y)); }
//# x_closure_field_gone
struct S<F: Fn() -> usize> { f: F } fn main() { let s; { let k = String::from("a"); s = S { f: || k.len() }; } println!("{}", (s.f)()); }
//# right-x_deep_nest
fn main() { let k = 1; let mut v = Vec::new(); v.push(move |x: i32| { let mut w = Vec::new(); w.push(move |y: i32| { let mut u = None; u = Some(move |z: i32| x + y + z + k); u.unwrap()(1) }); w[0](2) }); println!("{}", v[0](3)); }
//# x_len_after_borrow
fn f(v: &mut [u8]) { let a = &mut v[0]; let n = v.len(); *a = n as u8; } fn main() { let mut v = [1, 2]; f(&mut v); println!("{v:?}"); }
//# right-x_len_changed
fn main() { let mut v = [1u8, 2, 3]; let mut s = &mut v[..]; if let [a, ..] = s { s = &mut []; if let [.., b] = s { *b = 1; } *a = 5; } println!("{v:?}"); }
//# right-x_len_changed_same
fn main() { let mut v = [1u8, 2, 3]; let mut w = [7u8]; let mut s = &mut v[..]; if let [a, _, ..] = s { s = &mut w[..]; if let [.., b] = s { std::mem::swap(a, b); } } println!("{v:?}{w:?}"); }
//# right-x_lent_slot
fn main() { let mut v = [1u8, 2, 3]; let mut s = &mut v[..]; let p = &mut s; if let [a, ..] = p { *a = 2; } if let [_, .., b] = p { *b = 2; } println!("{v:?}"); }
//# right-x_box_len
fn main() { let mut b: Box<[u8]> = Box::new([1, 2]); let [x, y] = &mut *b else { return }; std::mem::swap(x, y); println!("{b:?}"); }
//# x_drop_box_dyn
trait T { fn go(&mut self) -> &mut Vec<u8>; } struct D<'a>(&'a mut Vec<u8>); impl T for D<'_> { fn go(&mut self) -> &mut Vec<u8> { self.0 } } impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn main() { let mut v = vec![1]; let q; { let mut b: Box<dyn T + '_> = Box::new(D(&mut v)); q = &b.go()[0]; } println!("{q}"); }
//# x_drop_closure_captured
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn f<'a>(d: D<'a>) -> &'a u8 { let c = move || &d.0[0]; c() } fn main() {}
//# x_drop_let_else
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn f<'a>(d: Option<D<'a>>) -> &'a u8 { let Some(e) = &d else { panic!() }; &e.0[0] } fn main() {}
//# right-x_drop_match_moved
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn f<'a>(d: Option<D<'a>>) -> usize { match d { Some(e) => { let q = &e.0[0]; let n = *q as usize; drop(e); n } None => 0 } } fn main() { println!("{}", f(Some(D(&mut vec![1])))); }
//# x_drop_generic_inside
struct G<T>(T); struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn main() { let mut v = vec![7u8; 99]; let q; { let d = G(D(&mut v)); q = &d.0.0[0]; } println!("{q}"); }
//# right-x_drop_manual
struct D<'a>(&'a mut Vec<u8>); impl Drop for D<'_> { fn drop(&mut self) { *self.0 = vec![]; } } fn main() { let mut v = vec![7u8; 99]; let q; { let d = std::mem::ManuallyDrop::new(D(&mut v)); q = &d.0[0]; let _ = q; } }
//# x_unsafe_cell_raw
use std::cell::UnsafeCell; fn f<'a>(c: &UnsafeCell<[&'static u8; 1]>) -> &UnsafeCell<[&'a u8]> { c } fn main() {}
//# x_arc_mutex
use std::sync::*; fn f<'a>(c: Arc<Mutex<[&'static u8; 1]>>) -> Arc<Mutex<[&'a u8]>> { c } fn main() {}
//# x_box_cell
use std::cell::Cell; fn f<'a>(c: Box<Cell<[&'static u8; 1]>>) -> Box<Cell<[&'a u8]>> { c } fn main() {}
//# x_loop_closure_moves
fn main() { let s = (String::from("a"), 1); let mut v = Vec::new(); for _ in 0..2 { v.push(move || s.0.len()); } println!("{}", v.len()); }
//# x_closure_moves_then_write
fn main() { let mut x = vec![1]; let s = (&mut x, 1); let mut v = Vec::new(); v.push(move || s.0.len()); s.0.push(1); println!("{}", v[0]()); }

// Who calls a pointer to a function gives it only what can exist: from that the function knows which lifetime is the longer one.
//# call_pointer_static
fn same<'a, 'b>(_: &'a &'b (), v: &'b String) -> &'a String { v } fn main() { let f: for<'a, 'b> fn(&'a &'b (), &'b String) -> &'a String = same; let r: &'static String; { let s = String::from("gone"); r = f(&&(), &s); } println!("{r}"); }
//# right-call_pointer
fn same<'a, 'b>(_: &'a &'b (), v: &'b String) -> &'a String { v } fn main() { let f: for<'a, 'b> fn(&'a &'b (), &'b String) -> &'a String = same; let s = String::from("here"); let u = (); println!("{}", f(&&u, &s)); }

// What a type of a trait asks of a lifetime, as `where Self: 'a`. For any lifetimes it can be counted on, and whoever puts a real one
// there has to show it, also when the type was worked out to one that doesn't say it any more.
//# right-asks_for_any
trait L { type I<'a> where Self: 'a; } fn f<T: L>(_: impl FnMut(T::I<'_>)) {}
//# right-asks_for_any_pred
trait L { type I<'a> where Self: 'a; } fn f<T: L>(_: T) where for<'a> T::I<'a>: Copy {}
//# right-asks_for_any_map
trait Li { type I<'a> where Self: 'a; fn next(&mut self) -> Option<Self::I<'_>>; fn map<B, F: FnMut(Self::I<'_>) -> B>(self, f: F) -> Map<Self, F> where Self: Sized { Map(self, f) } }
struct Map<S, F>(S, F); impl<S: Li, B, F: FnMut(S::I<'_>) -> B> Iterator for Map<S, F> { type Item = B; fn next(&mut self) -> Option<B> { self.0.next().map(&mut self.1) } }
struct W(Vec<u8>, usize); impl Li for W { type I<'a> = &'a [u8]; fn next(&mut self) -> Option<&[u8]> { self.1 += 1; self.0.get(self.1 - 1..self.1 + 1) } }
fn main() { let v: Vec<u32> = W(vec![1, 2, 3], 0).map(|x| x[0] as u32 + x[1] as u32).collect(); println!("{v:?}"); }
//# right-asks_for_any_pass_on
trait Li { type I<'a> where Self: 'a; fn next(&mut self) -> Option<Self::I<'_>>; fn each<F: FnMut(Self::I<'_>)>(&mut self, mut f: F) { while let Some(x) = self.next() { f(x) } } fn both<F: FnMut(Self::I<'_>)>(&mut self, mut f: F) { self.each(&mut f); self.each(|x| f(x)); } }
struct W(Vec<u8>, bool); impl Li for W { type I<'a> = &'a [u8]; fn next(&mut self) -> Option<&[u8]> { self.1 = !self.1; if self.1 { Some(&self.0) } else { None } } }
fn main() { W(vec![1, 2], false).both(|x| println!("{x:?}")); }
//# right-asks_for_any_used
trait L { type I<'a> where Self: 'a; fn g(&self) -> Self::I<'_>; } fn two<T: L>(t: &T) -> usize where for<'a> T::I<'a>: Copy + Into<usize> { let x = t.g(); let y = x; x.into() + y.into() }
impl L for usize { type I<'a> = usize; fn g(&self) -> usize { *self } } fn main() { println!("{}", two(&4usize)); }
//# right-asks_for_any_pointer
trait L { type I<'a> where Self: 'a; fn g(&self) -> Self::I<'_>; } fn two<T: L>(t: &T, f: fn(T::I<'_>)) { f(t.g()); }
impl L for String { type I<'a> = &'a str; fn g(&self) -> &str { self } } fn main() { two(&String::from("hi"), |x| println!("{x}")); }
//# right-asks_for_any_static
trait L { type I<'a> where Self: 'a; } struct W<T>(T); impl<T> L for W<T> { type I<'a> = &'a T where Self: 'a; } fn f<T: 'static>(_: T) where for<'a> <W<T> as L>::I<'a>: Copy {}
//# right-asks_for_any_struct
trait L { type I<'a> where Self: 'a; } struct S<T: L, F: FnMut(T::I<'_>)>(T, F); impl<T: L, F: FnMut(T::I<'_>)> S<T, F> { fn go(&mut self) where T: Clone {} }
//# right-asks_for_any_ret
trait L { type I<'a> where Self: 'a; fn g(&mut self) -> Self::I<'_>; } fn f<T: L, R>(mut t: T, f: impl for<'a> Fn(T::I<'a>) -> R) -> R { f(t.g()) }
impl L for Vec<u8> { type I<'a> = &'a mut Vec<u8>; fn g(&mut self) -> &mut Vec<u8> { self } } fn main() { println!("{}", f(vec![1], |v| { v.push(2); v.len() })); }
//# right-asks_in_signature
trait L { type I<'a> where Self: 'a; } fn f<'s, T: L>(x: T::I<'s>, g: impl Fn(T::I<'_>)) { g(x) } fn h<'a, T: L>(x: T::I<'a>) -> Option<T::I<'a>> { Some(x) }
//# asks_real_in_bound
trait L { type I<'a> where Self: 'a; } fn need<'s, T: L>() where T::I<'s>: Copy {} fn f<'s, T: L>() where for<'a> T::I<'a>: Copy { need::<'s, T>() }
//# asks_fact_outside
trait L { type I<'a> where Self: 'a; } trait Look { fn l(&self) {} } impl<T> Look for T {} fn f<'s, T: L>(x: T, _: impl FnMut(T::I<'_>)) -> Box<dyn Look + 's> { Box::new(x) }
//# asks_worked_out_call
trait L { type I<'a> where Self: 'a; } struct Q<'t>(&'t u8); impl<'t> L for Q<'t> { type I<'a> = &'a () where Self: 'a; }
trait Ex<'a> { fn ex(self) -> Box<dyn Fn() -> u8 + 'a>; }
impl<'t> Ex<'t> for Q<'t> { fn ex(self) -> Box<dyn Fn() -> u8 + 't> { let r = self.0; Box::new(move || *r) } }
fn call<'t, F: for<'a> Fn(&'a (), <Q<'t> as L>::I<'a>, Q<'t>) -> Box<dyn Fn() -> u8 + 'a>>(f: F, q: Q<'t>) -> Box<dyn Fn() -> u8> { f(&(), &(), q) }
//# asks_worked_out_pointer
trait L { type I<'a> where Self: 'a; } struct Q<'t>(&'t u8); impl<'t> L for Q<'t> { type I<'a> = &'a () where Self: 'a; } trait Get { fn get(&self) -> u8; } impl<'t> Get for Q<'t> { fn get(&self) -> u8 { *self.0 } }
fn h<'a, T: L + Get + 'a>(_: T::I<'a>, x: T) -> Box<dyn Get + 'a> { Box::new(x) }
fn make<T: L + Get>() -> for<'a> fn(T::I<'a>, T) -> Box<dyn Get + 'a> { |a, x| h::<T>(a, x) }
fn main() { let r: Box<dyn Get>; { let n = 7u8; r = make::<Q>()(&(), Q(&n)); } println!("{}", r.get()); }
// Rust takes `asks_super`, `asks_super_dyn` and `asks_super_type` by mistake: what they return can be gone.
//# asks_super
trait Sup<'a> { fn get(&self) -> &'a str; } trait Tr<'a, X>: Sup<'a> {} struct Q<'t>(&'t str); impl<'a, 't: 'a> Sup<'a> for Q<'t> { fn get(&self) -> &'a str { self.0 } } impl<'a, 't> Tr<'a, &'a &'t u8> for Q<'t> {}
fn g<'t, F: for<'a> Tr<'a, &'a &'t u8>>(f: F) -> &'static str { f.get() } fn main() { let r; { let s = String::from("gone gone"); r = g(Q(&s)); } println!("{r}"); }
//# asks_super_asks
trait L { type I<'a> where Self: 'a; } impl L for &u8 { type I<'a> = &'a () where Self: 'a; } trait Sup<'a> { fn get(&self) -> &'a str; } trait Tr<'a, X>: Sup<'a> {} struct Q<'t>(&'t str); impl<'a, 't: 'a> Sup<'a> for Q<'t> { fn get(&self) -> &'a str { self.0 } } impl<'a, 't: 'a> Tr<'a, &'a ()> for Q<'t> {}
fn g<'t, F: for<'a> Tr<'a, <&'t u8 as L>::I<'a>>>(f: F) -> &'static str { f.get() } fn main() { let r; { let s = String::from("gone gone"); r = g(Q(&s)); } println!("{r}"); }
//# asks_no_where
trait J { type K<'a>; } trait L { type I<'a> where Self: 'a; } struct W<T>(T); impl<T: L> J for W<T> { type K<'a> = T::I<'a>; }
//# asks_worked_out_in_other
trait L { type I<'a> where Self: 'a; } trait M { type O; } impl<X> M for X { type O = (); } trait Get<'a> { fn get(&self) -> &'a str; } struct Q<'t>(&'t str); impl L for Q<'_> { type I<'a> = &'a () where Self: 'a; } trait Has<'a, X> { fn get(&self) -> &'a str; } impl<'a, 't: 'a> Has<'a, ()> for Q<'t> { fn get(&self) -> &'a str { self.0 } }
fn g<'t, F: for<'a> Has<'a, <<Q<'t> as L>::I<'a> as M>::O>>(f: F) -> &'static str { f.get() } fn main() { let r; { let s = String::from("gone gone"); r = g(Q(&s)); } println!("{r}"); }
//# asks_super_dyn
trait Sup<'a> { fn get(&self) -> &'a str; } trait Tr<'a, X>: Sup<'a> {} fn g<'t>(f: &dyn for<'a> Tr<'a, &'a &'t u8>) -> &'static str { f.get() }
//# asks_known_of_dyn
trait L { type I<'a>; } impl<X> L for X { type I<'a> = &'a (); } trait Get { fn get(&self) -> u8; } impl Get for &u8 { fn get(&self) -> u8 { **self } }
fn f<'x, T: L + Get>(_: &'x dyn Fn(T::I<'_>), t: T) -> Box<dyn Get + 'x> { Box::new(t) }
fn main() { let r: Box<dyn Get>; { let n = 7u8; r = f::<&u8>(&|_| {}, &n); } println!("{}", r.get()); }
//# asks_signature_shown
trait L { type I<'a> where Self: 'a; } impl L for &u8 { type I<'a> = &'a () where Self: 'a; } trait Get { fn get(&self) -> u8; } impl Get for &u8 { fn get(&self) -> u8 { **self } }
fn f<'x, T: L + Get>(_: T::I<'x>, t: T) -> Box<dyn Get + 'x> { Box::new(t) } fn main() { let r: Box<dyn Get>; { let n = 7u8; r = f::<&u8>(&(), &n); } println!("{}", r.get()); }
//# asks_signature_pointer
trait L { type I<'a> where Self: 'a; } impl L for &u8 { type I<'a> = &'a () where Self: 'a; } trait Get { fn get(&self) -> u8; } impl Get for &u8 { fn get(&self) -> u8 { **self } }
fn f<'x, T: L + Get>(_: T::I<'x>, t: T) -> Box<dyn Get + 'x> { Box::new(t) } fn p<T: L + Get>() -> for<'x> fn(T::I<'x>, T) -> Box<dyn Get + 'x> { f::<T> } fn main() { let r: Box<dyn Get>; { let n = 7u8; r = p::<&u8>()(&(), &n); } println!("{}", r.get()); }
//# asks_super_type
trait Sup<'a> { fn get(&self) -> &'a str; } trait Tr<'a, X>: Sup<'a> {} trait H<'t> { type O: for<'a> Tr<'a, &'a &'t u8>; } fn g<'t, T: H<'t>>(f: T::O) -> &'static str { f.get() }
//# right-asks_super_dyn_short
trait Sup<'a> { fn get(&self) -> &'a str; } trait Tr<'a, X>: Sup<'a> {} fn g<'t>(f: &dyn for<'a> Tr<'a, &'a &'t u8>) -> &'t str { f.get() }
//# right-asks_super_type_short
trait Sup<'a> { fn get(&self) -> &'a str; } trait Tr<'a, X>: Sup<'a> {} trait H<'t> { type O: for<'a> Tr<'a, &'a &'t u8>; } fn g<'t, T: H<'t>>(f: T::O) -> &'t str { f.get() }
//# right-asks_dyn_less
trait Tr<'a, X> { fn n(&self, x: X); } fn g<'t, 'b>(f: &dyn for<'a> Tr<'a, &'a &'t u8>, x: &'b &'t u8) { let h: &dyn Tr<'b, &'b &'t u8> = f; h.n(x); f.n(x) }
//# right-asks_dyn_less_box
trait Tr<'a> { fn n(&self) -> &'a u8; } fn g<'b>(f: Box<dyn for<'a> Tr<'a>>) -> Box<dyn Tr<'b>> { f }
// What a type needs to exist, or a type of a trait to be named, is counted on wherever it's written, and whoever puts a lifetime or type in
// shows it. The first two were accepted by the check that was here before.
//# named_call
trait Get { fn get(&self) -> u8; } impl Get for u8 { fn get(&self) -> u8 { *self } } impl<T: Get> Get for &T { fn get(&self) -> u8 { (**self).get() } } impl<T: Get> Get for Vec<T> { fn get(&self) -> u8 { self[0].get() } } fn f<'s, C: Get>(c: C, f: for<'a> fn(Option<<&'a C as IntoIterator>::Item>, C) -> Box<dyn Get + 'a>) -> Box<dyn Get + 's> where for<'x> &'x C: IntoIterator { f(None, c) } fn main() { let r: Box<dyn Get>; { let b = 5u8; r = f(vec![&b], |_, c| Box::new(c)); } println!("{}", r.get()); }
//# named_fn_given
trait Get { fn get(&self) -> u8; } impl Get for u8 { fn get(&self) -> u8 { *self } } impl<T: Get> Get for &T { fn get(&self) -> u8 { (**self).get() } } impl<T: Get> Get for Vec<T> { fn get(&self) -> u8 { self[0].get() } }
fn mk<'a, C: Get + 'a>(_: Option<&'a C>, c: C) -> Box<dyn Get + 'a> { Box::new(c) } fn h<C: Get>() -> for<'a> fn(Option<&'a C>, C) -> Box<dyn Get + 'a> { mk::<C> } fn u<'a, X, C>(f: fn(Option<X>, C) -> Box<dyn Get + 'a>, c: C) -> Box<dyn Get + 'a> { f(None, c) }
fn main() { let r: Box<dyn Get>; { let b = 5u8; r = u(h::<Vec<&u8>>(), vec![&b]); } println!("{}", r.get()); }
//# named_dyn
trait Get { fn get(&self) -> u8; } impl Get for u8 { fn get(&self) -> u8 { *self } } impl<T: Get> Get for &T { fn get(&self) -> u8 { (**self).get() } } impl<T: Get> Get for Vec<T> { fn get(&self) -> u8 { self[0].get() } } trait Sup<'a, C> { fn mk(&self, c: C) -> Box<dyn Get + 'a>; } trait Tr<'a, X, C>: Sup<'a, C> {} struct K; impl<'a, C: Get + 'a> Sup<'a, C> for K { fn mk(&self, c: C) -> Box<dyn Get + 'a> { Box::new(c) } } impl<'a, C: Get + 'a, X> Tr<'a, X, C> for K {}
fn h<C: Get>() -> Box<dyn for<'a> Tr<'a, &'a C, C>> { Box::new(K) } fn main() { let r: Box<dyn Get>; { let b = 5u8; r = h::<Vec<&u8>>().mk(vec![&b]); } println!("{}", r.get()); }
//# named_where
trait Get { fn get(&self) -> u8; } impl Get for u8 { fn get(&self) -> u8 { *self } } impl<T: Get> Get for &T { fn get(&self) -> u8 { (**self).get() } } impl<T: Get> Get for Vec<T> { fn get(&self) -> u8 { self[0].get() } } fn f<'s, C: Get>(c: C, _: &'s ()) -> Box<dyn Get + 's> where &'s C: Copy { Box::new(c) } fn main() { let r: Box<dyn Get>; { let b = 5u8; r = f(vec![&b], &()); } println!("{}", r.get()); }
//# named_closure
use std::cell::Cell;
struct Pair<'a, 'b>(&'a &'b (), Cell<&'a str>);
fn longer<'y>(v: &'y str) -> &'static str { let p: Pair<'static, 'static> = Pair(&&(), Cell::new("")); let f = |p: &Pair<'_, 'y>, v: &'y str| p.1.set(v); f(&p, v); p.1.get() }
fn main() { let r = { let s = String::from("gone"); longer(&s) }; println!("{r}"); }
//# named_argument
trait Get { fn get(&self) -> u8; } impl Get for u8 { fn get(&self) -> u8 { *self } } impl<T: Get> Get for &T { fn get(&self) -> u8 { (**self).get() } } impl<T: Get> Get for Vec<T> { fn get(&self) -> u8 { self[0].get() } } fn f<'s, C: Get>(_: Option<<&'s C as IntoIterator>::Item>, c: C) -> Box<dyn Get + 's> where for<'x> &'x C: IntoIterator { Box::new(c) } fn main() { let r: Box<dyn Get>; { let b = 5u8; r = f(None, vec![&b]); } println!("{}", r.get()); }
//# named_in_impl
use std::{fmt::Debug, marker::PhantomData};
struct St<T: 'static>(PhantomData<T>);
struct S<T>(T); trait Tr<X> { type O; } impl<U, X> Tr<X> for U { type O = (); }
trait C { type A; const F: fn(Self::A) -> Box<dyn Debug>; fn go(&self, a: Self::A) -> Box<dyn Debug>; }
impl<T: Debug> C for S<(T, <u8 as Tr<St<T>>>::O)> { type A = T; const F: fn(T) -> Box<dyn Debug> = |x| Box::new(x); fn go(&self, x: T) -> Box<dyn Debug> { Box::new(x) } }
fn main() { let r; { let b = 5u8; r = <S<(&u8, ())> as C>::F(&b); } println!("{r:?}"); }
//# right-named_item
fn show<C>(c: &C) where for<'a> &'a C: IntoIterator, for<'a> <&'a C as IntoIterator>::Item: std::fmt::Debug { for x in c { println!("{x:?}") } } fn main() { let b = 5u8; show(&vec![&b, &b]); show(&[1]); }
//# right-named_item_other_order
fn show<C>(c: &C) where for<'a> <&'a C as IntoIterator>::Item: std::fmt::Debug, for<'a> &'a C: IntoIterator { for x in c { println!("{x:?}") } } fn main() { let b = 5u8; show(&vec![&b]); }
//# right-named_item_called
fn each<C>(c: &C, f: impl Fn(<&C as IntoIterator>::Item)) where for<'a> &'a C: IntoIterator { for x in c { f(x) } } fn main() { let b = 5u8; each(&vec![&b], |x| println!("{x}")); }
//# right-named_item_len
fn n<C>(c: &C) -> usize where for<'a> &'a C: IntoIterator, for<'a> <&'a C as IntoIterator>::IntoIter: ExactSizeIterator { c.into_iter().len() } fn main() { let b = 5u8; println!("{}", n(&vec![&b, &b])); }
//# right-named_item_add
use std::ops::Add; fn f<T>(a: &T, b: &T) where for<'a> &'a T: Add<&'a T>, for<'a> <&'a T as Add<&'a T>>::Output: std::fmt::Debug { println!("{:?}", a + b) } fn main() { f(&1, &2); }
//# right-named_item_impl
struct Set<C>(C); impl<C> std::fmt::Debug for Set<C> where for<'a> &'a C: IntoIterator, for<'a> <&'a C as IntoIterator>::Item: std::fmt::Debug { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { for x in &self.0 { write!(f, "{x:?};")? } Ok(()) } } fn main() { let b = 5u8; println!("{:?}", Set(vec![&b, &b])); }
//# named_dyn_borrows more
trait Li { type I<'a> where Self: 'a; fn each(&mut self, f: &mut dyn FnMut(Self::I<'_>)); fn all<F: FnMut(Self::I<'_>)>(&mut self, f: F); }
struct W<'t>(&'t [u8]); impl<'t> Li for W<'t> { type I<'a> = &'a [u8] where Self: 'a; fn each(&mut self, f: &mut dyn FnMut(Self::I<'_>)) { f(self.0) } fn all<F: FnMut(Self::I<'_>)>(&mut self, mut f: F) { f(self.0) } }
fn main() { let b = [1u8, 2]; let mut n = 0; W(&b).each(&mut |x| n += x.len()); W(&b).all(|x| n += x.len()); println!("{n}"); }
// If the impl says instead what the type is, it could be called with any at all, for which the one who calls it hasn't shown it.
//# named_dyn_spelled
trait Get { fn get(&self) -> u8; }
trait Li: Sized { type I<'a> where Self: 'a; fn each(self, f: &dyn for<'a> Fn(Self::I<'a>, Self) -> Box<dyn Get + 'a>) -> Box<dyn Get>; }
struct W<'t>(&'t u8); impl Get for W<'_> { fn get(&self) -> u8 { *self.0 } }
impl<'t> Li for W<'t> { type I<'a> = &'a () where Self: 'a; fn each(self, f: &dyn for<'a> Fn(&'a (), Self) -> Box<dyn Get + 'a>) -> Box<dyn Get> { f(&(), self) } }
fn mk<'a, T: Li + Get + 'a>(_: T::I<'a>, s: T) -> Box<dyn Get + 'a> { Box::new(s) }
fn g<T: Li + Get>(t: T) -> Box<dyn Get> { t.each(&|x, s| mk::<T>(x, s)) }
fn main() { let r; { let b = 5u8; r = g(W(&b)); } println!("{}", r.get()); }
//# named_order more
trait Sup<'a> { fn get(&self) -> &'a str { "s" } } trait Tr<'a, X>: Sup<'a> {} fn f<'t, F: for<'a> Tr<'a, &'a &'t u8> + for<'a> Sup<'a>>(f: F) -> &'static str { f.get() } fn g<'t, F: for<'a> Sup<'a> + for<'a> Tr<'a, &'a &'t u8>>(f: F) -> &'static str { f.get() }
//# asks_real_in_call more
trait L { type I<'a> where Self: 'a; } fn f<'s, T: L>(mut f: impl FnMut(T::I<'_>), x: impl Fn() -> T::I<'s>) { f(x()) }
//# asks_static more
trait L { type I<'a> where Self: 'a; } fn f<T: L>(mut f: impl FnMut(T::I<'static>)) {}
//# asks_real_said more
trait L { type I<'a> where Self: 'a; } fn f<'s, T: L>() where T::I<'s>: Copy {}
// Of a type that someone gives, a `for<..>` in it, such as `fn(&u8)`, doesn't change what has to be shown for it.
//# own_for
use std::fmt::Debug;
fn f<'s, C: Fn(&u8) -> u8, T: Debug>(t: T, _: C, _: &'s u8) -> Box<dyn Debug + 's> where (&'s T, C): Copy { Box::new(t) }
fn main() { let r; { let s = String::from("gone"); let b: fn(&u8) -> u8 = |x| *x; r = f(&s[..], b, &1); } println!("{r:?}"); }
//# own_for_in_tuple
use std::fmt::Debug; struct K(fn(&u8) -> u8); impl Debug for K { fn fmt(&self, _: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) } } struct G<T>(T); impl<T> Debug for G<T> { fn fmt(&self, _: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) } }
fn f<'s, T: Debug>(t: T, _: &'s u8) -> Box<dyn Debug + 's> where &'s G<(T, fn(&u8) -> u8)>: Debug { Box::new(t) }
fn main() { let r; { let s = String::from("gone"); r = f((&s[..], K(|x| *x)), &1); } println!("{:?}", r); }
//# own_for_impl
use std::fmt::Debug;
trait Go<'s> { fn go(self) -> Box<dyn Debug + 's>; } impl<'s, T: Debug, F: Fn(&u8) -> u8> Go<'s> for (T, F) where (&'s T, F): Clone { fn go(self) -> Box<dyn Debug + 's> { Box::new(self.0) } }
fn main() { let r; { let s = String::from("gone"); let b: fn(&u8) -> u8 = |x| *x; r = (&s[..], b).go(); } println!("{r:?}"); }
//# own_for_real more
use std::fmt::Debug;
fn f<'s, C: Fn(&u8) -> u8, T: Debug>(t: T, c: C, _: &'s u8) -> Box<dyn Debug + 's> where (&'s T, C): Copy { println!("{}", c(&2)); Box::new(t) }
trait Has<'a> { type X; } impl<'a, T: 'a> Has<'a> for Vec<T> { type X = &'a [T]; }
fn h<C>() -> impl for<'a> Fn(Option<<C as Has<'a>>::X>, C) where for<'x> C: Has<'x> { |_x: Option<<C as Has<'_>>::X>, _c: C| () }
fn main() { let s = String::from("here"); let b: fn(&u8) -> u8 = |x| *x; let r = f(&s[..], b, &1); println!("{r:?}"); h::<Vec<fn(&u8)>>()(None, vec![]); h::<Vec<(fn(&u8), &u8)>>()(None, vec![]); }
// Nobody writes an impl for a `dyn`, so whoever uses one shows what its trait asks for: of `Self`, and what the traits behind it name.
//# dyn_super_names
trait B<X> {} trait A<'a, T>: B<&'a T> {}
fn g<'a, 'b, D: ?Sized + A<'a, &'b str>>(t: &'b str) -> &'a str { t }
fn main() { let r; { let s = String::from("gone"); r = g::<dyn A<'static, &str>>(&s); } println!("{r:?}"); }
//# dyn_super_names_far
trait B<X> {} trait M<'a, T>: B<&'a T> {} trait A<'a, T>: M<'a, T> {}
fn g<'a, 'b, D: ?Sized + A<'a, &'b str>>(t: &'b str) -> &'a str { t }
fn main() { let r; { let s = String::from("gone"); r = g::<dyn A<'static, &str>>(&s); } println!("{r:?}"); }
//# dyn_super_calls
trait A<'a, T>: Fn(&'a T) -> u8 {}
fn g<'a, 'b, D: ?Sized + A<'a, &'b str>>(t: &'b str) -> &'a str { t }
fn main() { let r; { let s = String::from("gone"); r = g::<dyn A<'static, &str>>(&s); } println!("{r:?}"); }
//# dyn_super_method
trait B<X> {} trait A<'a, T>: B<&'a T> {}
trait Go<'a, T> { fn go(&self, t: T) -> Box<dyn std::fmt::Debug + 'a>; } impl<'a, T: std::fmt::Debug, D: ?Sized + A<'a, T>> Go<'a, T> for Option<Box<D>> { fn go(&self, t: T) -> Box<dyn std::fmt::Debug + 'a> { Box::new(t) } }
fn main() { let r; { let s = String::from("gone"); let o: Option<Box<dyn A<'static, &str>>> = None; r = o.go(&s[..]); } println!("{r:?}"); }
//# dyn_self
use std::fmt::Debug; trait A: 'static { type X; } fn g<D: ?Sized + A>(x: D::X) -> Box<dyn Debug> where D::X: Debug { Box::new(x) }
fn k<'b>(s: &'b str) -> Box<dyn Debug> { g::<dyn A<X = &'b str> + 'b>(s) }
fn main() { let r; { let s = String::from("gone"); r = k(&s); } println!("{r:?}"); }
//# dyn_self_far
use std::fmt::Debug; trait Z: 'static {} trait A: Z { type X; } fn g<D: ?Sized + A>(x: D::X) -> Box<dyn Debug> where D::X: Debug { Box::new(x) }
fn k<'b>(s: &'b str) -> Box<dyn Debug> { g::<dyn A<X = &'b str> + 'b>(s) }
fn main() { let r; { let s = String::from("gone"); r = k(&s); } println!("{r:?}"); }
// If a trait says how long all lasts that has it, a `dyn` of it lasts so long where nobody wrote it.
//# right-dyn_self
trait A: 'static { fn g(&self) -> u8 { 1 } } impl A for u8 {} trait Z: A { fn z(&self) -> u8 { self.g() } } impl Z for u8 {} trait W where Self: 'static { fn w(&self) -> u8 { 2 } } impl W for u8 {}
struct H<'a> { a: &'a dyn A, b: Box<dyn Z> } fn f(a: &dyn A, w: &mut dyn W) -> u8 { a.g() + w.w() } fn h<'x>(a: &'x mut dyn A) -> &'x dyn A { a } impl dyn Z { fn m(&self) -> u8 { self.z() } }
fn e(f: &dyn Fn(&Vec<Box<dyn A>>) -> u8) -> u8 { f(&vec![Box::new(1u8) as Box<dyn A>]) }
trait O<'a>: 'a { fn o(&self) -> &'a str; } trait P<'b>: O<'b> {} impl<'a> O<'a> for &'a str { fn o(&self) -> &'a str { self } } impl<'a> P<'a> for &'a str {} fn o<'a>(a: &dyn O<'a>, b: &mut dyn P<'a>, c: &dyn P<'a>) -> &'a str { println!("{}{}", a.o(), c.o()); b.o() }
fn main() { let mut x = 5u8; { let y: &dyn A = &x; println!("{}", y.g()); } println!("{} {}", f(&6u8, &mut x), h(&mut x).g()); let h = H { a: &x, b: Box::new(x) }; println!("{} {} {}", h.a.g(), h.b.m(), e(&|l| l[0].g())); let s = String::from("abc"); let k = &s[..]; println!("{}", o(&k, &mut { k }, &k)); }
// Rust wants `Self: 'static` for these, or for another reason a `where` that isn't needed.
//# asks_for_any_each more
trait Li { type I<'a> where Self: 'a; fn next(&mut self) -> Option<Self::I<'_>>; fn each<F: FnMut(Self::I<'_>)>(&mut self, mut f: F) { while let Some(x) = self.next() { f(x) } } }
struct W<'t>(&'t mut [u8], usize); impl<'t> Li for W<'t> { type I<'a> = &'a mut [u8] where Self: 'a; fn next(&mut self) -> Option<&mut [u8]> { self.1 += 1; if self.1 < self.0.len() { Some(&mut self.0[self.1 - 1..=self.1]) } else { None } } }
fn main() { let mut b = [1, 2, 3, 4]; let mut n = 0; W(&mut b, 0).each(|x| { x[1] += x[0]; n += 1; }); println!("{b:?} {n}"); }
//# asks_for_any_dyn more
trait L { type I<'a> where Self: 'a; fn g(&self) -> Self::I<'_>; } fn two<T: L>(t: &T, f: &dyn Fn(T::I<'_>)) { f(t.g()); }
impl L for String { type I<'a> = &'a str; fn g(&self) -> &str { self } } fn main() { two(&String::from("hi"), &|x| println!("{x}")); }
//# asks_for_any_debug more
trait L { type I<'a> where Self: 'a; fn g(&self) -> Self::I<'_>; } struct Q<'t>(&'t str); impl<'t> L for Q<'t> { type I<'a> = &'a &'t str where Self: 'a; fn g(&self) -> &&'t str { &self.0 } }
fn show<T: L>(t: T) where for<'a> T::I<'a>: std::fmt::Debug { println!("{:?}", t.g()); } fn main() { let s = String::from("q"); show(Q(&s)); }
//# asks_for_any_of_trait more
trait L<'b> { type I<'a> where 'b: 'a; fn g<'a>(x: &'b str) -> Self::I<'a> where 'b: 'a; } fn f<'b, T: L<'b>>(x: &'b str, mut f: impl FnMut(T::I<'_>)) { f(T::g(x)) }
struct V; impl<'b> L<'b> for V { type I<'a> = &'a str where 'b: 'a; fn g<'a>(x: &'b str) -> &'a str where 'b: 'a { x } } fn main() { let s = String::from("k"); f::<V>(&s, |x| println!("{x}")); }
//# asks_for_any_known more
trait L { type I<'a> where Self: 'a; } struct Q<'t>(&'t u8); impl<'t> L for Q<'t> { type I<'a> = &'a u8 where Self: 'a; } fn f<'t, F: Fn(<Q<'t> as L>::I<'_>)>(g: F, q: Q<'t>) { let l = 5; let _k = &q; g(&l) } fn main() { let n = 3; f(|x| println!("{x}"), Q(&n)); }

// What was found out about a place is counted on until its last use, also through a reference: nothing changes it meanwhile.
//# hold_guard_ref
fn main() { let (mut a, mut b) = (Some(String::from("abc")), None); let mut x = &mut a; match *x { Some(_) if { x = &mut b; false } => {} Some(ref s) => println!("{s}"), None => {} } }
//# hold_guard_mut
fn main() { let mut a = Some(String::from("abc")); let x = &mut a; match *x { Some(_) if { *x = None; false } => {} Some(ref s) => println!("{s}"), None => {} } }
//# hold_guard_ref_mut
fn main() { let mut a = Some(5); let x = &mut a; match *x { Some(5) if { *x = None; true } => {} Some(ref mut s) => *s = 1, None => {} } }
//# hold_guard_box
fn main() { let mut x = Box::new(Some(String::from("abc"))); match *x { Some(_) if { *x = None; false } => {} Some(ref s) => println!("{s}"), None => {} } }
//# hold_guard_deep
fn main() { let mut a = Some(Box::new(Some(5))); let x = &mut a; match *x { Some(_) if { if let Some(b) = x { **b = None; } *x = None; false } => {} _ => {} } }
//# hold_guard_shorter
fn main() { let (mut a, mut b) = ([1, 2, 3], [9]); let mut x: &mut [i32] = &mut a; match *x { [_, _, 4] if { x = &mut b; false } => {} [_, _, ref c] => println!("{c}"), _ => {} } }
//# hold_guard_number
fn main() { let mut a = (5, 6); let x = &mut a; match *x { (5, _) if { x.0 = 6; false } => {} (5, n) => println!("{n}"), _ => {} } }
//# hold_guard_copied
fn main() { let mut a = (Some(5), 6); let x = &mut a; match x.0 { Some(n) if { x.0 = None; n > 1 } => println!("{n}"), _ => {} } }
//# hold_guard_index
fn main() { let mut v = vec![3, 4]; match v[1] { 4 if { v.clear(); true } => println!("4"), _ => {} } }
//# hold_index
fn main() { let (mut a, mut b) = ([1, 2, 3], [9]); let mut x: &mut [i32] = &mut a; x[2] += { x = &mut b; 1 }; let mut y: &mut [&mut [i32]] = &mut [x]; y[0][{ y = &mut []; 0 }] = 1; }
//# hold_index_ref
fn main() { let (mut a, mut b) = ([1, 2, 3], [9]); let mut x: &[i32] = &a; let mut l = [&[1, 2][..], &[3][..]]; let mut y: &mut [&[i32]] = &mut l; println!("{}", y[1][{ y = &mut []; 0 }]); }
//# hold_index_box
fn main() { let mut x: Box<[Vec<u8>]> = vec![vec![1], vec![2]].into(); println!("{}", x[1][..].len() + x[{ x = Box::new([]); 1 }].len()); let y = &x[1]; x = Box::new([]); println!("{y:?}"); }
//# hold_index_list
fn main() { let (mut a, mut b) = ([[1, 2], [3, 4]], [[5, 6]]); let mut x: &mut [[i32; 2]] = &mut a; x[1][{ x = &mut b; 0 }] = 7; }
//# right-hold
struct S<'a> { l: &'a mut [u32], n: u32 }
fn main() {
    let mut a = Some(String::from("abc")); let x = &mut a;
    match *x { Some(ref s) if s.len() > 9 => {} Some(ref mut s) => s.push('d'), None => {} }
    if let Some(s) = &*x && s.len() == 4 { println!("{s}"); }
    let (mut l, mut n) = ([1, 2, 3], 0); let y: &mut [u32] = &mut l;
    y[1] = { y[0] = 5; 6 }; y[0] += { n += 1; n }; let mut i = 0; y[i] = { i = 2; 9 };
    match y { [_, m, ..] if { n += 1; *m == 6 } => println!("{m} {n} {i}"), _ => {} }
    let mut s = S { l: y, n: 1 }; s.l[2] += { s.n = 4; s.n }; let k = s.l[1] as usize - 5; s.l[k] = s.l[0] + s.l[2];
    match s.n { 4 if { s.l[0] = 8; true } => println!("{:?}", s.l), _ => {} }
    let mut g = [[1, 2], [3, 4]]; g[1][{ g[0] = [7, 7]; 0 }] = 5; println!("{g:?}");
    let mut e = (Some(3), 1); let r = &mut e; match r.0 { Some(n) if { r.1 = n; r.1 > 2 } => println!("{r:?}"), _ => {} }
}

// Which lifetime is in what a call returns is told by the type of what is called and by what it takes. Else everyone who looks
// at the same thing could see another one.
//# result_peek
fn main() { let mut q = (0..3).map(|_| "").peekable(); { let s = String::from("a"); *q.peek_mut().unwrap() = &s[..]; } println!("{:?}", q.next()); }
//# result_in_a_part
fn main() { let mut q = (0..3).map(|_| (1, "")).peekable(); { let s = String::from("a"); q.peek_mut().unwrap().1 = &s[..]; } println!("{:?}", q.next()); }
//# result_field
struct S<I: Iterator>(I, I::Item); fn main() { let q; { let s = String::from("a"); q = S((0..3).map(|_| ""), &s[..]); } println!("{}", q.1); }
//# result_name
fn e<'a>(_: u8) -> &'a str { "" } struct S<I: Iterator>(I, I::Item); fn main() { let q; { let s = String::from("a"); q = S((0..3).map(e), &s[..]); } println!("{}", q.1); }
//# result_own_trait
trait A { type P; } impl<R, F: Fn() -> R> A for F { type P = R; } struct S<F: A>(F, F::P); fn put<F: A>(f: F, p: F::P) -> S<F> { S(f, p) } fn get<F: A>(s: S<F>) -> F::P { s.1 }
fn main() { let q; { let s = String::from("a"); q = put(|| "", &s[..]); } println!("{}", get(q)); }
//# result_of_what_it_takes
trait A<X> { type P; } impl<X, R, F: Fn(X) -> R> A<X> for F { type P = R; } struct S<X, F: A<X>>(F, F::P, X); fn put<X, F: A<X>>(f: F, x: X, p: F::P) -> S<X, F> { S(f, p, x) } fn get<X, F: A<X>>(s: S<X, F>) -> F::P { s.1 }
fn main() { let k = String::from("k"); let t; { let s = String::from("a"); t = put(|x| x, &k[..], &s[..]); } println!("{}", get(t)); }
//# result_for_any
fn call(f: &dyn for<'x> Fn() -> &'x str) -> &'static str { f() }
//# result_for_any_where
fn call<F>(f: F) -> &'static str where for<'x> F: Fn() -> &'x str { f() }
//# result_for_any_pointer
fn main() { let f: for<'a> fn() -> &'a str = || ""; println!("{}", f()); }

// `T: 'a` says the same of all that the traits of `T` give. What a closure returns can be that, so it counts too, and Rust
// forgets it.
//# gives_item
use std::fmt::Debug; fn go<I: Iterator + 'static>(_: I, p: I::Item) -> Box<dyn Debug> where I::Item: Debug { Box::new(p) }
fn main() { let r; { let s = String::from("a"); r = go((0..3).map(|_| ""), &s[..]); } println!("{r:?}"); }
//# gives_name
use std::fmt::Debug; fn e<'a>(_: u8) -> &'a str { "" } fn go<I: Iterator + 'static>(_: I, p: I::Item) -> Box<dyn Debug> where I::Item: Debug { Box::new(p) }
fn main() { let r; { let s = String::from("a"); r = go((0..3).map(e), &s[..]); } println!("{r:?}"); }
//# gives_own_trait
use std::fmt::Debug; trait A { type P; } impl<R, F: Fn() -> R> A for F { type P = R; } fn go<F: A + 'static>(_: F, p: F::P) -> Box<dyn Debug> where F::P: Debug { Box::new(p) }
fn main() { let r; { let s = String::from("a"); r = go(|| "", &s[..]); } println!("{r:?}"); }
//# gives_known_only_of_the_call
use std::fmt::Debug; trait A { type P; } impl<R, F: Fn() -> R> A for F { type P = R; } fn go<F: A + 'static>(_: F, p: F::P) -> Box<dyn Debug> where F::P: Debug { Box::new(p) }
fn by<R: Debug, F: Fn() -> R + 'static>(f: F, p: R) -> Box<dyn Debug> { go(f, p) }
//# gives_field
use std::fmt::*; struct S<I: Iterator>(I, I::Item); struct W<T>(T); impl<I: Iterator> Debug for W<S<I>> where I::Item: Debug { fn fmt(&self, f: &mut Formatter) -> Result { self.0.1.fmt(f) } }
fn main() { let r: Box<dyn Debug>; { let s = String::from("a"); r = Box::new(W(S((0..3).map(|_| ""), &s[..]))); } println!("{r:?}"); }
//# gives_opaque
use std::fmt::Debug; fn mk<I: Iterator>(_: I, p: I::Item) -> impl Debug where I::Item: Debug { p } fn main() { let r: Box<dyn Debug>; { let s = String::from("a"); r = Box::new(mk((0..3).map(|_| ""), &s[..])); } println!("{r:?}"); }
//# gives_opaque_call
use std::fmt::Debug; fn mk<'s>(_: &'s str) -> impl Fn() -> &'s str + 'static { || "" } trait A { type P; } impl<R, F: Fn() -> R> A for F { type P = R; } fn go<F: A + 'static>(_: F, p: F::P) -> Box<dyn Debug> where F::P: Debug { Box::new(p) }
fn main() { let r; { let s = String::from("a"); r = go(mk(&s), &s[..]); } println!("{r:?}"); }
//# gives_ref
use std::fmt::Debug; fn go<'a, I: Iterator>(_: &'a I, p: I::Item) -> Box<dyn Debug + 'a> where I::Item: Debug { Box::new(p) }
fn main() { let r; { let s = String::from("a"); let c = Box::leak(Box::new((0..3).map(|_| ""))); r = go(&*c, &s[..]); } println!("{r:?}"); }
//# gives_method
use std::fmt::Debug; trait A<P> { fn go(self, p: P) -> Box<dyn Debug> where Self: 'static; } impl<I: Iterator> A<I::Item> for I where I::Item: Debug { fn go(self, p: I::Item) -> Box<dyn Debug> where Self: 'static { Box::new(p) } }
fn main() { let r; { let s = String::from("a"); r = (0..3).map(|_| "").go(&s[..]); } println!("{r:?}"); }
//# gives_nothing_held more
fn by<T: Default>() -> Box<dyn Fn() -> T> { Box::new(T::default) } fn main() { println!("{:?}", by::<Option<&str>>()()); }
//# right-gives
use std::fmt::Debug;
struct P<T> { f: Box<dyn Fn() -> T> }
impl<T> P<T> { fn of<F: Fn() -> T + 'static>(f: F) -> Self { P { f: Box::new(f) } } fn map<U: 'static, F: Fn(T) -> U + 'static>(self, f: F) -> P<U> where T: 'static { let g = self.f; P { f: Box::new(move || f(g())) } } }
impl<T: Default> P<T> { fn new() -> Self { P { f: Box::new(|| T::default()) } } }
struct Q<'a> { f: Box<dyn Fn(&'a str) -> Option<&'a str>> } impl<'a> Q<'a> { fn new() -> Self { Q { f: Box::new(|x| x.get(1..)) } } }
fn boxed<I: Iterator + 'static>(i: I) -> Box<dyn Iterator<Item = I::Item>> { Box::new(i.peekable()) }
fn all<T: Default>() -> Box<dyn Iterator<Item = T>> { Box::new((0..2).map(|_| T::default())) }
fn mk<T: Default>() -> impl Fn() -> T + 'static { || T::default() } fn bx<T: Default>() -> Box<dyn Fn() -> T> { Box::new(mk::<T>()) }
fn ap<'a, R, F: Fn(&'a str) -> R>(f: F, s: &'a str) -> R { f(s) } fn id<'a>(x: &'a str) -> &'a str { x } fn len(x: &'static str) -> usize { x.len() }
struct C<'n> { b: &'n Vec<u8>, t: Vec<u8> } impl C<'_> { fn with<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R { f(self) } fn add(&mut self, k: &u8, n: u8) -> u8 { self.t.push(*k); n } fn go(&mut self) { for k in self.b { let n = self.with(|c| c.add(k, c.b[0])); self.t.push(n); } } }
fn main() {
    let s = String::from("abc"); let p = P::of(|| None::<&str>); let mut x = (p.f)(); println!("{x:?}"); x = Some(&s);
    println!("{x:?} {} {:?}", (P::of(|| 5).map(|x| x + 1).f)(), (P::<Option<&str>>::new().f)());
    println!("{:?} {:?} {:?} {}", (Q::new().f)(&s), boxed((0..3).map(|_| "x")).collect::<Vec<_>>(), all::<u8>().collect::<Vec<_>>(), bx::<u8>()());
    let mut q = (0..3).map(|_| "").peekable(); *q.peek_mut().unwrap() = &s[..]; let f: fn(&str) -> &str = id;
    println!("{:?} {} {} {} {}", q.next(), ap(id, &s), ap(|x| &x[1..], &s), ap(f, &s), ap(len, "q"));
    let b = vec![1, 2]; let mut c = C { b: &b, t: vec![] }; c.go(); println!("{:?}", c.t);
}

// What a struct asks for in a `for<..>` is shown by who names it, because its `Drop` counts on it.
//# struct_any_drop
trait T<'a> { fn get(&self) -> &'a str; } impl<'a, 'b: 'a> T<'a> for &'b str { fn get(&self) -> &'a str { self } } struct S<F: for<'a> T<'a>>(F); impl<F: for<'a> T<'a>> Drop for S<F> { fn drop(&mut self) { let x: &'static str = self.0.get(); println!("{x}"); } }
fn go<'b>(s: &'b str) { let k: S<&'static str> = S("k"); let mut k: S<&'b str> = k; k.0 = s; }
//# right-struct_any
trait T<'a> { fn get(&'a self) -> &'a str; } impl<'a> T<'a> for String { fn get(&'a self) -> &'a str { self } } struct S<F: for<'a> T<'a>>(F); impl<F: for<'a> T<'a>> Drop for S<F> { fn drop(&mut self) { println!("{}", self.0.get()); } }
struct C<F: Fn(&str) -> usize>(F); fn mk<F: Fn(&str) -> usize>(f: F) -> C<F> { C(f) } fn main() { let _s: S<String> = S("a".into()); let _v = vec![S(String::from("b"))]; println!("{}", (mk(|x| x.len()).0)("abc")); }

// Which lifetimes an impl is for is told by what it's for, or by a type of a trait if all is told that this one is for.
//# impl_told
trait Q<'a> { type Y; } struct Z; impl<'a> Q<'a> for Z { type Y = &'a (); } trait T { type O; } impl<'a, 'b> T for Z where Z: Q<'a, Y = &'b ()> { type O = &'b str; }
//# impl_told_type
trait Q<'a> { type Y; } struct Z; impl<'a> Q<'a> for Z { type Y = &'a (); } trait V { type W; } impl<'b> V for &'b () { type W = &'b str; } trait T { type O; } impl<'a, U: V> T for Z where Z: Q<'a, Y = U> { type O = U::W; }
//# right-impl_told
trait Q<'a> { type Y; } struct Z<'a>(&'a u8); impl<'a> Q<'a> for Z<'a> { type Y = &'a str; } trait T { type O; } impl<'a, 'b> T for Z<'a> where Z<'a>: Q<'a, Y = &'b str> { type O = &'b str; }
trait F { type O; fn fst(self) -> Option<Self::O>; } impl<'a, T: 'a, I: Iterator<Item = &'a T>> F for I { type O = &'a T; fn fst(mut self) -> Option<&'a T> { self.next() } } fn main() { let s = String::from("a"); let r: <Z as T>::O = &s; println!("{r} {:?}", [1, 2].iter().fst()); }

// A type that always has a bigger one in it, or something that always leads to itself with a bigger one, has no end.
//# endless_struct
struct S<T>(T, Option<Box<S<(T, T)>>>); fn main() { let s = S(1, None); println!("{}", s.0); }
//# endless_two
struct A<T>(T, Option<Box<B<T>>>); struct B<T>(Option<Box<A<Vec<T>>>>); fn main() { let s = A(1, None); println!("{}", s.0); }
//# endless_array
enum E<T> { A(T), B(Box<E<[T; 2]>>) } fn n<T>(e: E<T>) -> u8 { match e { E::A(_) => 0, E::B(_) => 1 } } fn main() { println!("{}", n(E::A(5u8))); }
//# endless_fn
fn f<T: Copy>(t: T, n: u32) -> u32 { if n == 0 { 0 } else { f((t, t), n - 1) } } fn main() { println!("{}", f(1u8, 3)); }
//# endless_method
trait T { fn d(self, n: u32) -> u32; } impl<X> T for X { fn d(self, n: u32) -> u32 { if n == 0 { 0 } else { (self, 1u8).d(n - 1) } } } fn main() { println!("{}", 5u8.d(3)); }
//# right-not_endless
struct S<T>(T, Option<Box<S<T>>>); struct L<T>(T, Option<Box<L<u8>>>); fn main() { let s = S(1, Some(Box::new(S(2, None)))); let l = L("a", Some(Box::new(L(3, None)))); println!("{} {} {}", s.0 + s.1.unwrap().0, l.0, l.1.unwrap().0); let t = ((((((((1u8, 2), 3), 4), 5), 6), 7), 8), 9); println!("{t:?}"); }
//# closure_needs
fn main() { let f = |v: &mut Vec<&u8>, x: &u8| v.push(x); let mut v = vec![]; { let y = 1; f(&mut v, &y); } println!("{:?}", v); }
//# closure_needs_forever
fn st(t: &'static str) -> &'static str { t } fn main() { let f = |x: &str| st(x); let r; { let y = String::from("a"); r = f(&y); } println!("{}", r); }
//# closure_needs_cell
use std::cell::RefCell; fn main() { let v: RefCell<Vec<&u8>> = RefCell::new(vec![]); let f = |x| v.borrow_mut().push(x); { let y = 1; f(&y); } println!("{:?}", v); }
//# impl_types_exist
trait T { type O; } impl<'a, 'b> T for (&'a u8, &'b u8) { type O = &'a &'b u8; }
//# impl_types_exist_struct
trait T { type O; } struct S<'a, U: 'a>(&'a U); impl<'a, U> T for (&'a u8, U) { type O = S<'a, U>; }
//# result_named_item
use std::fmt::Debug;
fn bx<T: Debug, I: Iterator<Item = T> + 'static>(i: I, p: T) -> Box<dyn Debug> { go(i, p) } fn go<I: Iterator + 'static>(_: I, p: I::Item) -> Box<dyn Debug> where I::Item: Debug { Box::new(p) }
fn main() { let r; { let s = String::from("some text here"); r = bx((0..3).map(|_| ""), &s[..]); } println!("{r:?}"); }
//# result_named_opaque
use std::fmt::Debug;
fn mk<R>(r: fn() -> R) -> impl Iterator<Item = R> + 'static { (0..3).map(move |_| r()) } fn go<I: Iterator + 'static>(_: I, p: I::Item) -> Box<dyn Debug> where I::Item: Debug { Box::new(p) }
fn main() { let r; { let s = String::from("some text here"); r = go(mk(|| ""), &s[..]); } println!("{r:?}"); }
//# result_opt
use std::fmt::Debug;
fn main() { let mut q = (0..3).filter_map(|n| if n > 0 { Some("") } else { None }).peekable(); { let s = String::from("some text here"); *q.peek_mut().unwrap() = &s[..]; } println!("{:?}", q.next()); }
//# right-result
fn bx<T, I: Iterator<Item = T> + 'static>(i: I) -> Box<dyn Iterator<Item = T>> { Box::new(i.peekable()) }
fn al<'a, T, R>(x: &'a [T], f: impl Fn(&'a T) -> R + 'a) -> impl Iterator<Item = R> + 'a { x.iter().map(f) }
fn it<T: Default + 'static>() -> Box<dyn Iterator<Item = T>> { bx((0..2).map(|_| T::default())) }
fn main() {
    println!("{:?} {:?} {:?}", it::<u8>().collect::<Vec<_>>(), al(&[1, 2], |x| x + 1).collect::<Vec<_>>(), bx((0..2).map(|_| "x")).collect::<Vec<_>>());
    let s = String::from("some"); let mut q = (0..3).map(|_| "").peekable(); *q.peek_mut().unwrap() = &s[..]; println!("{:?} {}", q.next(), [1, 2].iter().map(|_| "x").fold(&s[..], |a, b| if a.len() > b.len() { a } else { b }));
}
//# right-same_question
use std::ops::Add;
#[derive(Debug)] struct Mat<T>(Vec<T>);
impl<'a, T> Add<&'a Mat<T>> for &'a Mat<T> where for<'x> &'x T: Add<&'x T, Output = T> { type Output = Mat<T>; fn add(self, o: &'a Mat<T>) -> Mat<T> { Mat(self.0.iter().zip(&o.0).map(|(a, b)| a + b).collect()) } }
fn twice<T>(a: &Mat<T>) -> Mat<T> where for<'x> &'x T: Add<&'x T, Output = T> { a + a }
fn main() { println!("{:?} {:?}", twice(&Mat(vec![1, 2])), twice(&Mat(vec![Mat(vec![1.5])]))); }
//# right-listeners
use std::collections::BTreeMap; use std::fmt::{Debug, Display};
trait Ev { fn name(&self) -> &str; } struct Key(u8); impl Ev for Key { fn name(&self) -> &str { "key" } }
struct Bus<'h> { on: BTreeMap<String, Vec<Box<dyn FnMut(&dyn Ev) -> bool + 'h>>> }
impl<'h> Bus<'h> {
    fn on(&mut self, n: &str, f: impl FnMut(&dyn Ev) -> bool + 'h) { self.on.entry(n.into()).or_default().push(Box::new(f)); }
    fn emit(&mut self, e: &dyn Ev) -> usize { self.on.get_mut(e.name()).map_or(0, |l| l.iter_mut().filter_map(|f| f(e).then_some(())).count()) }
}
struct Named<'a> { p: Vec<(&'a str, Box<dyn Fn(&dyn Display) -> String + 'a>)> }
impl<'a> Named<'a> { fn go(&self, n: &str, x: &dyn Display) -> Option<String> { self.p.iter().find(|p| p.0 == n).map(|p| (p.1)(x)) } }
trait Sink<T> { fn put(&mut self, t: T) -> usize; } struct Count(usize); impl<'x> Sink<&'x str> for Count { fn put(&mut self, t: &'x str) -> usize { self.0 += t.len(); self.0 } }
fn each(k: &mut dyn for<'x> Sink<&'x str>) -> usize { let s = String::from("ab"); k.put(&s); k.put("c") }
fn main() {
    let mut n = 0; { let mut b = Bus { on: BTreeMap::new() }; b.on("key", |e| { n += e.name().len(); true }); b.on("key", |_| false); println!("{} {}", b.emit(&Key(1)), b.emit(&Key(2))); } println!("{n}");
    let c = String::from(">"); let b = Named { p: vec![("a", Box::new(|x| format!("{c}{x}")))] }; println!("{:?} {:?}", b.go("a", &1), b.go("b", &"x"));
    println!("{}", each(&mut Count(1)));
}
//# listener_keeps
fn go<'a>(o: Option<&Box<dyn Fn(&'a str) + 'a>>) { let s = String::from("some text here"); o.map(|p| p(&s)); }
//# sink_keeps
trait Sink<T> { fn put(&mut self, t: T); } struct Keep<'k>(Vec<&'k str>); impl<'k> Sink<&'k str> for Keep<'k> { fn put(&mut self, t: &'k str) { self.0.push(t); } }
fn each(k: &mut dyn for<'x> Sink<&'x str>) { let s = String::from("some text here"); k.put(&s); }
fn main() { let mut k = Keep(vec![]); each(&mut k); println!("{:?}", k.0); }
//# sink_keeps_one
trait Sink<T> { fn put(&mut self, t: T); } struct Keep<'k>(Vec<&'k str>); impl<'k> Sink<&'k str> for Keep<'k> { fn put(&mut self, t: &'k str) { self.0.push(t); } }
fn each<'k>(k: &mut dyn Sink<&'k str>) { let s = String::from("some text here"); k.put(&s); }
fn main() { let mut k = Keep(vec![]); each(&mut k); println!("{:?}", k.0); }
//# right-generic_iter
use std::fmt::Debug;
fn show<I: IntoIterator>(v: I) -> Vec<String> where I::Item: Debug { v.into_iter().map(|x| format!("{x:?}")).collect() }
fn lent<'v, I>(v: &'v I) -> String where &'v I: IntoIterator, <&'v I as IntoIterator>::Item: Debug { v.into_iter().map(|x| format!("{x:?}")).collect() }
fn dedup<I: Iterator>(i: I) -> impl Iterator<Item = I::Item> where I::Item: PartialEq + Clone { let mut last = None; i.filter(move |x| { let k = last.as_ref() != Some(x); last = Some(x.clone()); k }) }
fn main() { println!("{:?} {} {:?}", show(&vec![1, 2]), lent(&vec![1, 2]), dedup([1, 1, 2, 3, 3].iter()).collect::<Vec<_>>()); }
//# right-dyn_in_box
trait Shape { fn area(&self) -> u8; } struct Sq(u8); impl Shape for Sq { fn area(&self) -> u8 { self.0 } }
fn inner(b: &Box<dyn Shape>) -> &dyn Shape { &**b } fn big(l: &[Box<dyn Shape>]) -> Option<&dyn Shape> { l.iter().map(|b| &**b).max_by_key(|b| b.area()) }
fn main() { let l: Vec<Box<dyn Shape>> = vec![Box::new(Sq(1)), Box::new(Sq(2))]; println!("{} {}", inner(&l[0]).area(), big(&l).unwrap().area()); }
//# dyn_in_box_gone
trait Shape { fn area(&self) -> u8; } struct Sq(u8); impl Shape for Sq { fn area(&self) -> u8 { self.0 } }
fn inner(b: &Box<dyn Shape>) -> &dyn Shape { &**b }
fn main() { let r; { let b: Box<dyn Shape> = Box::new(Sq(1)); r = inner(&b); } println!("{}", r.area()); }
//# trait_needs_itself
trait A: B {} trait B: A {} fn f(_: &dyn A) {} fn main() {}
//# impl_asks_itself
trait A: 'static { type X; } impl<'a> A for &'a str where &'a str: A<X = u8> { type X = u8; } fn g<T: A>(_: T) {} fn main() { g("a"); }
//# told_parser
trait Parser<'i> { type Out; fn parse(&self, i: &'i str) -> Self::Out; } struct Word;
impl<'i> Parser<'i> for Word { type Out = &'i str; fn parse(&self, i: &'i str) -> &'i str { i.split(' ').next().unwrap() } }
fn later<'i, P: Parser<'i, Out = &'i str> + 'static>(p: P, i: &'i str) -> Box<dyn Fn() -> String> { let w = p.parse(i); Box::new(move || w.to_string()) }
fn main() { let l; { let s = String::from("abcabcabcabcabcabc d"); l = later(Word, &s); } println!("{}", l()); }
//# told_add
use std::ops::Add; struct U; impl<'r> Add<&'r str> for U { type Output = &'r str; fn add(self, o: &'r str) -> &'r str { o } }
fn go<'r, F: Add<&'r str, Output = &'r str> + 'static>(f: F, p: &'r str) -> &'static str { f + p } fn main() { let r; { let s = String::from("abcabcabc"); r = go(U, &s); } println!("{r}"); }
//# told_type
use std::{fmt::Debug, ops::Add}; struct U; impl<T> Add<Option<T>> for U { type Output = Option<T>; fn add(self, o: Option<T>) -> Option<T> { o } }
fn go<T: Debug, F: Add<Option<T>, Output = Option<T>> + 'static>(f: F, p: T) -> Box<dyn Debug> { Box::new(f + Some(p)) } fn main() { let r; { let s = String::from("abcabcabc"); r = go(U, &s[..]); } println!("{r:?}"); }
//# told_struct
trait G<'r> { type P; } struct U; impl<'r> G<'r> for U { type P = &'r str; } struct S<F: 'static>(F); impl<F> S<F> { fn go<'r>(self, p: &'r str) -> &'static str where F: G<'r, P = &'r str> { p } }
fn main() { let r; { let s = String::from("abcabcabc"); r = S(U).go(&s); } println!("{r}"); }
//# told_call
trait Tr { type Q; } impl<T> Tr for T { type Q = (); } fn go<'r, F: Fn(&'r str) -> &'r str + Tr + 'static>(f: F, p: &'r str) -> &'static str { f(p) }
fn main() { let r; { let s = String::from("abcabcabc"); r = go(|x| x, &s); } println!("{r}"); }
//# told_value_only
use std::fmt::Debug; trait A { type P; } struct W<F>(F); impl<R, F: for<'a> Fn(&'a str) -> R> A for W<F> { type P = R; } fn go<F: A + 'static>(_: F, p: F::P) -> Box<dyn Debug> where F::P: Debug { Box::new(p) }
fn by<'r, R: Debug, F: Fn(&'r str) -> R + 'static>(f: F, p: <W<F> as A>::P) -> Box<dyn Debug> where W<F>: A, <W<F> as A>::P: Debug { go(W(f), p) }
fn main() { let r; { let s = String::from("abcabcabc"); let q = String::from("q"); r = by::<&str, _>(|_: &str| "", &s[..]); } println!("{r:?}"); }
//# right-told
use std::ops::{Add, Deref, Index}; use std::fmt::Debug;
trait El { type E; } impl El for Vec<u8> { type E = u8; } impl El for Box<u8> { type E = u8; }
fn first<T: El + Index<usize, Output = <T as El>::E>>(t: &T) -> &T::E { &t[0] } fn behind<T: El + Deref<Target = <T as El>::E>>(t: &T) -> &T::E { &**t }
trait Make: Fn() -> <Self as Make>::O { type O; } impl<O, F: Fn() -> O> Make for F { type O = O; } fn make<F: Make>(f: F) -> F::O { f() }
trait Parser<'i> { type Out; fn parse(&self, i: &'i str) -> Self::Out; } struct Word; impl<'i> Parser<'i> for Word { type Out = &'i str; fn parse(&self, i: &'i str) -> &'i str { i.split(' ').next().unwrap() } }
fn keep<T: 'static>(t: T) -> Box<T> { Box::new(t) } fn both<'i, P: Parser<'i, Out = &'i str> + 'static>(p: P, i: &'i str) -> (&'i str, Box<P>) { (p.parse(i), keep(p)) }
fn plus<'r, F: Add<&'r str, Output = String> + 'static>(f: F, p: &'r str) -> Box<dyn Debug> { Box::new(*keep(f) + p) }
fn main() { let s = String::from("ab cd"); println!("{} {} {}", first(&vec![1u8]), behind(&Box::new(2u8)), make(|| 3)); println!("{} {:?}", both(Word, &s).0, plus(String::from(">"), &s)); }
//# right-long_chain
fn main() { let v: i32 = (0..90).map(|x| x + 1).map(|x| x + 2).filter(|x| x % 8 != 1).map(|x| x + 4).map(|x| x + 5).filter(|x| x % 11 != 1).map(|x| x + 7).map(|x| x + 8).filter(|x| x % 14 != 1).map(|x| x + 10).map(|x| x + 11).filter(|x| x % 17 != 1).map(|x| x + 13).map(|x| x + 14).filter(|x| x % 20 != 1).map(|x| x + 16).map(|x| x + 17).filter(|x| x % 23 != 1).map(|x| x + 19).map(|x| x + 20).filter(|x| x % 26 != 1).map(|x| x + 22).map(|x| x + 23).filter(|x| x % 29 != 1).sum(); println!("{v}"); let w: Vec<_> = [1u8, 2].iter().map(|x| x).chain([3u8].iter()).map(|x| x).chain([3u8].iter()).map(|x| x).chain([3u8].iter()).map(|x| x).chain([3u8].iter()).map(|x| x).chain([3u8].iter()).map(|x| x).chain([3u8].iter()).map(|x| x).chain([3u8].iter()).map(|x| x).chain([3u8].iter()).enumerate().skip(1).step_by(2).collect(); println!("{w:?}"); }
//# right-plugins
use std::fmt::Display;
trait Sys: 'static { fn name(&self) -> String; } trait Loud: Sys { fn loud(&self) -> String { self.name() + "!" } } trait To { type S: Loud; fn make(&self) -> Self::S; }
struct Door(u8); impl Sys for Door { fn name(&self) -> String { format!("door {}", self.0) } } impl Loud for Door {} impl To for u8 { type S = Door; fn make(&self) -> Door { Door(*self) } }
fn add<S: To>(l: &mut Vec<Box<dyn Loud>>, s: &S) { l.push(Box::new(s.make())); } trait Of<'a>: 'a { fn get(&self) -> &'a str; } struct Str<'a>(&'a str); impl<'a> Of<'a> for Str<'a> { fn get(&self) -> &'a str { self.0 } }
trait Gives<'a> { type O: Of<'a>; fn give(self) -> Self::O; } impl<'a> Gives<'a> for &'a String { type O = Str<'a>; fn give(self) -> Str<'a> { Str(self) } } fn boxed<'a, G: Gives<'a>>(g: G) -> Box<dyn Of<'a> + 'a> { Box::new(g.give()) }
fn main() { let mut l = vec![]; add(&mut l, &1); add(&mut l, &2); println!("{:?}", l.iter().map(|x| x.loud()).collect::<Vec<_>>()); let s = String::from("some"); println!("{}", boxed(&s).get()); }
//# plugin_borrows
trait Sys { fn n(&self) -> u8; } trait To { type S: Sys; } fn add<S: To>(s: S::S) -> Box<dyn Sys> { Box::new(s) }
//# plugin_of_other
trait Sys<T: 'static> {} trait To { type S: Sys<u8>; } fn add<S: To>(s: S::S) -> Box<dyn Sys<u8>> { Box::new(s) }
//# plugin_impl
trait Sys: 'static {} trait To { type S: Sys; } struct A<'a>(&'a u8); impl<'a> Sys for A<'a> {} impl<'a> To for &'a u8 { type S = A<'a>; }
//# plugin_shorter
trait Sys<'a>: 'a {} trait To<'a> { type S: Sys<'a>; } fn add<'a, S: To<'a>>(s: S::S) -> Box<dyn Sys<'a>> { Box::new(s) }
//# right-many_callables
fn st<T: 'static>(_: T) {}
fn f<A0: Fn() -> (A1, B1) + 'static, B0: Fn() -> (A1, B1) + 'static, A1: Fn() -> (A2, B2) + 'static, B1: Fn() -> (A2, B2) + 'static, A2: Fn() -> (A3, B3) + 'static, B2: Fn() -> (A3, B3) + 'static, A3: Fn() -> (A4, B4) + 'static, B3: Fn() -> (A4, B4) + 'static, A4: Fn() -> (A5, B5) + 'static, B4: Fn() -> (A5, B5) + 'static, A5: Fn() -> (A6, B6) + 'static, B5: Fn() -> (A6, B6) + 'static, A6: Fn() -> (A7, B7) + 'static, B6: Fn() -> (A7, B7) + 'static, A7: Fn() -> (A8, B8) + 'static, B7: Fn() -> (A8, B8) + 'static, A8: Fn() -> (A9, B9) + 'static, B8: Fn() -> (A9, B9) + 'static, A9: Fn() -> (A10, B10) + 'static, B9: Fn() -> (A10, B10) + 'static, A10: Fn() -> (A11, B11) + 'static, B10: Fn() -> (A11, B11) + 'static, A11: Fn() -> (A12, B12) + 'static, B11: Fn() -> (A12, B12) + 'static, A12: Fn() -> (A13, B13) + 'static, B12: Fn() -> (A13, B13) + 'static, A13: Fn() -> (A14, B14) + 'static, B13: Fn() -> (A14, B14) + 'static, A14: Fn() -> (A15, B15) + 'static, B14: Fn() -> (A15, B15) + 'static, A15: Fn() -> (A16, B16) + 'static, B15: Fn() -> (A16, B16) + 'static, A16: Fn() -> (A17, B17) + 'static, B16: Fn() -> (A17, B17) + 'static, A17: Fn() -> (A18, B18) + 'static, B17: Fn() -> (A18, B18) + 'static, A18: Fn() -> (A19, B19) + 'static, B18: Fn() -> (A19, B19) + 'static, A19: Fn() -> (A20, B20) + 'static, B19: Fn() -> (A20, B20) + 'static, A20: Fn() -> (A21, B21) + 'static, B20: Fn() -> (A21, B21) + 'static, A21: Fn() -> u8 + 'static, B21: Fn() -> u8 + 'static>(a: A0, b: B0) { let (x, y) = a(); st(x); st(y); st(b); }
fn main() { println!("ok"); }
// The same is asked twice, the first time when it could still turn out either way.
//# kept_send
use std::rc::Rc; use std::thread; struct Node { kids: Vec<Node>, text: Rc<String> }
trait How<K> { fn how(&self) -> K; } struct W<T>(T); impl<T: Send> How<u8> for W<T> { fn how(&self) -> u8 { 1 } } impl<T> How<u16> for W<T> { fn how(&self) -> u16 { 2 } }
fn main() { let text = Rc::new(String::from("some text here")); W(Node { kids: vec![], text: text.clone() }).how(); let l = vec![Node { kids: vec![], text: text.clone() }]; let t = thread::spawn(move || for _ in 0..1000 { drop(l[0].text.clone()); }); t.join().unwrap(); println!("{}", Rc::strong_count(&text)); }
//# kept_sync
use std::cell::Cell; use std::thread; struct Node { kids: Vec<Node>, n: Cell<u32> }
trait How<K> { fn how(&self) -> K; } struct W<T>(T); impl<T: Sync> How<u8> for W<T> { fn how(&self) -> u8 { 1 } } impl<T> How<u16> for W<T> { fn how(&self) -> u16 { 2 } }
fn main() { W(Node { kids: vec![], n: Cell::new(0) }).how(); let l = vec![Node { kids: vec![], n: Cell::new(0) }]; thread::scope(|s| { s.spawn(|| for _ in 0..1000000 { l[0].n.set(l[0].n.get() + 1) }); for _ in 0..1000000 { l[0].n.set(l[0].n.get() + 1) } }); println!("{}", l[0].n.get()); }
//# kept_send_inside
use std::rc::Rc; struct Node { kids: Vec<Node>, text: Rc<u8> } trait How<K> { fn how(&self) -> K; } struct W<T>(T); impl<T: Send> How<u8> for W<T> { fn how(&self) -> u8 { 1 } } impl<T> How<u16> for W<T> { fn how(&self) -> u16 { 2 } }
struct J<T>(Vec<T>); fn go<T: Send>(_: T) {} fn main() { W(Node { kids: vec![], text: Rc::new(1) }).how(); go(J(vec![Node { kids: vec![], text: Rc::new(1) }])); }
//# kept_sync_inside
use std::cell::Cell; struct Node { kids: Vec<Node>, n: Cell<u8> } trait How<K> { fn how(&self) -> K; } struct W<T>(T); impl<T: Sync> How<u8> for W<T> { fn how(&self) -> u8 { 1 } } impl<T> How<u16> for W<T> { fn how(&self) -> u16 { 2 } }
struct J<T>(Vec<T>); fn go<T: Sync>(_: T) {} fn main() { W(Node { kids: vec![], n: Cell::new(1) }).how(); go(J(vec![Node { kids: vec![], n: Cell::new(1) }])); }
//# kept_send_between
use std::rc::Rc; struct Node { kids: Vec<Mid>, text: Rc<u8> } struct Mid { up: Node } trait How<K> { fn how(&self) -> K; } struct W<T>(T); impl<T: Send> How<u8> for W<T> { fn how(&self) -> u8 { 1 } } impl<T> How<u16> for W<T> { fn how(&self) -> u16 { 2 } }
struct J<T>(Vec<T>); fn go<T: Send>(_: T) {} fn main() { W(Node { kids: vec![], text: Rc::new(1) }).how(); go(J(vec![Mid { up: Node { kids: vec![], text: Rc::new(1) } }])); }
//# kept_sync_between
use std::cell::Cell; struct Node { kids: Vec<Mid>, n: Cell<u8> } struct Mid { up: (Node, u8) } trait How<K> { fn how(&self) -> K; } struct W<T>(T); impl<T: Sync> How<u8> for W<T> { fn how(&self) -> u8 { 1 } } impl<T> How<u16> for W<T> { fn how(&self) -> u16 { 2 } }
struct J<T>(Vec<T>); fn go<T: Sync>(_: T) {} fn main() { W(Node { kids: vec![], n: Cell::new(1) }).how(); go(J::<Mid>(vec![])); }
//# kept_send_closure
use std::rc::Rc; struct J<F>(Vec<F>); fn go<T: Send>(_: T) {} fn main() { let r = Rc::new(1); go(J(vec![move || { let _ = r.clone(); }])); }
//# kept_copy
use std::rc::Rc;
struct S<F>(F); impl<F: Copy> Copy for S<F> {} impl<F: Copy> Clone for S<F> { fn clone(&self) -> S<F> { *self } }
trait How<K> { fn how(&self) -> K; } struct W<T>(T); impl<T: Copy> How<u8> for W<&T> { fn how(&self) -> u8 { 1 } } impl<T> How<u16> for W<&T> { fn how(&self) -> u16 { 2 } }
fn main() { let r = Rc::new(5); let q = r.clone(); let s = S(move || { let _ = &q; }); let k = W(&s).how(); let _: u16 = k; drop(s); drop(s); println!("{}", Rc::strong_count(&r)); }
//# kept_copy_in_tuple
use std::rc::Rc;
struct S<F>(F); impl<F: Copy> Copy for S<F> {} impl<F: Copy> Clone for S<F> { fn clone(&self) -> S<F> { *self } }
trait How<K> { fn how(&self) -> K; } struct W<T>(T); impl<T: Copy> How<u8> for W<&T> { fn how(&self) -> u8 { 1 } } impl<T> How<u16> for W<&T> { fn how(&self) -> u16 { 2 } }
fn main() { let r = Rc::new(5); let q = r.clone(); let s = (S(move || { let _ = &q; }), 1); let k = W(&s).how(); let _: u16 = k; drop(s); drop(s); println!("{}", Rc::strong_count(&r)); }
//# kept_clone_circle
trait B {} struct T; struct V<X>(X); impl<X: Clone> Clone for V<X> { fn clone(&self) -> V<X> { V(self.0.clone()) } } impl Clone for T where V<T>: Clone, T: B { fn clone(&self) -> T { T } }
trait How<K> { fn how(&self) -> K; } struct W<T>(T); impl<T: Clone> How<u8> for W<T> { fn how(&self) -> u8 { 1 } } impl<T> How<u16> for W<T> { fn how(&self) -> u16 { 2 } }
fn go<X: Clone>(x: X) { let _ = x.clone(); } fn main() { let _ = W(T).how(); go((V(T), 1)); }
//# right-kept_copy_is
use std::rc::Rc;
struct S<F>(F); impl<F: Copy> Copy for S<F> {} impl<F: Copy> Clone for S<F> { fn clone(&self) -> S<F> { *self } }
trait How<K> { fn how(&self) -> K; } struct W<T>(T); impl<T: Copy> How<u8> for W<&T> { fn how(&self) -> u8 { 1 } } impl<T> How<u16> for W<&T> { fn how(&self) -> u16 { 2 } }
fn main() { let r = Rc::new(5); let q = r.clone(); let s = S(move || { let _ = &q; }); let k = W(&s).how(); let _: u16 = k; drop(s); println!("{}", Rc::strong_count(&r)); }
//# right-kept_tree
struct Node { kids: Vec<Mid>, text: u8 } struct Mid { up: Node } trait How<K> { fn how(&self) -> K; } struct W<T>(T); impl<T: Send> How<u8> for W<T> { fn how(&self) -> u8 { 1 } }
struct J<T>(Vec<T>); fn go<T: Send>(_: T) {} fn main() { W(Node { kids: vec![], text: 1 }).how(); go(J(vec![Mid { up: Node { kids: vec![], text: 1 } }])); go(vec![Node { kids: vec![], text: 1 }]); println!("ok"); }
// What something may do depends on what a closure returns or holds. As long as that is a guess, nothing is copied or sent.
//# guess_copy
trait I { type O; } impl<F: Fn() -> R, R> I for S<F> { type O = R; }
#[derive(Clone, Copy)] struct S<F>(F); struct P<X: I>(X, Option<X::O>);
impl<X: I + Copy> Copy for P<X> where X::O: Copy {} impl<X: I + Copy> Clone for P<X> where X::O: Copy { fn clone(&self) -> P<X> { *self } }
fn main() { let p = P(S(|| String::new()), Some(String::from("some text"))); let a = p; let b = p; drop(a); let z = String::from("other txt"); println!("{:?} {z}", b.1); }
//# guess_copy_tuple
trait I { type O; } impl<F: Fn() -> R, R> I for S<F> { type O = R; }
#[derive(Clone, Copy)] struct S<F>(F); struct P<X: I>(X, Option<X::O>);
impl<X: I + Copy> Copy for P<X> where X::O: Copy {} impl<X: I + Copy> Clone for P<X> where X::O: Copy { fn clone(&self) -> P<X> { *self } }
fn main() { let p = (P(S(|| String::new()), Some(String::from("some text"))), 1); let a = p; let b = p; drop(a); println!("{:?}", b.0.1); }
//# guess_send
use std::rc::Rc; trait I { type O; } impl<F: Fn() -> R, R> I for S<F> { type O = R; } struct S<F>(F); struct J<T>(T);
struct A<X: I>(X, Option<X::O>, *mut u8); unsafe impl<X: I> Send for A<X> where X::O: Send {} fn go<T: Send>(_: T) {}
fn main() { let v = J(A(S(|| Rc::new(1)), None, std::ptr::null_mut())); go(move || { let _ = &v; }); }
//# guess_send_first
use std::rc::Rc; trait I { type O; } impl<F: Fn() -> R, R> I for S<F> { type O = R; } struct S<F>(F); struct J<T>(T);
struct A<X: I>(*const X, Option<X::O>, *mut u8); unsafe impl<X: I> Send for A<X> where X::O: Send {} fn go<T: Send>(_: T) {}
trait How<K> { fn how(&self) -> K; } struct W<T>(T); impl<T: Send> How<u8> for W<T> { fn how(&self) -> u8 { 1 } } impl<T> How<u16> for W<T> { fn how(&self) -> u16 { 2 } } fn o<X: I>(_: &X) -> Option<X::O> { None }
fn main() { let s = S(|| Default::default()); let _: u16 = W(J(A(&s, None, std::ptr::null_mut()))).how(); let q: Option<Rc<u8>> = o(&s); go(J(A(&s, None, std::ptr::null_mut()))); }
//# guess_clone_circle
trait B {} struct T; struct V<X>(X); impl B for T {} impl<X: Clone> Clone for V<X> { fn clone(&self) -> V<X> { V(self.0.clone()) } } impl Clone for T where V<T>: Clone, T: B { fn clone(&self) -> T { T } }
fn go<X: Clone>(x: X) { let _ = x.clone(); } fn main() { go((V(T), 1)); }
//# right-guess_copy
trait I { type O; } impl<F: Fn() -> R, R> I for S<F> { type O = R; }
#[derive(Clone, Copy)] struct S<F>(F); struct P<X: I>(X, Option<X::O>);
impl<X: I + Copy> Copy for P<X> where X::O: Copy {} impl<X: I + Copy> Clone for P<X> where X::O: Copy { fn clone(&self) -> P<X> { *self } }
fn main() { let p = P(S(|| 1u8), Some(2)); let a = p; let b = p; drop(a); println!("{:?}", b.1); }
//# right-guess_send
trait I { type O; } impl<F: Fn() -> R, R> I for S<F> { type O = R; } struct S<F>(F); struct J<T>(T);
struct A<X: I>(X, Option<X::O>, *mut u8); unsafe impl<X: I> Send for A<X> where X::O: Send {} fn go<T: Send>(_: T) {}
fn main() { let f = || go(J(A(S(|| 1), Some(2), std::ptr::null_mut()))); f(); go(J(A(S(|| 1), Some(2), std::ptr::null_mut()))); println!("ok"); }
//# right-guess_copy_inside
trait I { type O; } impl<F: Fn() -> R, R> I for S<F> { type O = R; }
#[derive(Clone, Copy)] struct S<F>(F); struct P<X: I>(X, Option<X::O>); #[derive(Clone, Copy)] struct E<T>(T);
impl<X: I + Copy> Copy for P<X> where X::O: Copy {} impl<X: I + Copy> Clone for P<X> where X::O: Copy { fn clone(&self) -> P<X> { *self } }
fn cp<T: Copy>(t: T) -> T { t } fn main() { let p = P(S(|| 1u8), None); let v = (p, 1u8); let _ = cp(E(v)); }
//# right-guess_copy_holds
#[derive(Clone, Copy)] struct E<T>(T);
fn cp<T: Copy>(t: T) -> T { t } fn main() { let c = 1u8; let v = (E(move || { let _ = &c; }), 1u8); let _ = cp(E(v)); }
// A circle with more than one way around: asked for each way again, it would have no end.
//# circle_two_ways
trait M {} struct D<X, Y>(X, Y); impl<X: M, Y: M> M for D<X, Y> {} struct A; impl M for A where D<A, A>: M {} fn go<T: M>() {} fn main() { go::<A>(); }
//# circle_fields
trait Show { fn show(&self) -> String; } impl<T: Show> Show for Vec<T> { fn show(&self) -> String { "v".into() } } impl<T: Show> Show for Box<T> { fn show(&self) -> String { (**self).show() } }
struct Expr { a: Box<Expr>, b: Vec<Stmt> } struct Stmt { e: Expr, s: Vec<Stmt> }
impl Show for Expr where Box<Expr>: Show, Vec<Stmt>: Show { fn show(&self) -> String { self.b.show() } } impl Show for Stmt where Expr: Show, Vec<Stmt>: Show { fn show(&self) -> String { self.s.show() } }
fn print<T: Show>(t: &T) { println!("{}", t.show()); } fn main() { let v: Vec<Stmt> = vec![]; print(&v); }
//# circle_node
trait Show { fn show(&self) -> u8 { 1 } } impl Show for i32 {} impl<T: Show> Show for Vec<T> {} impl<T: Show> Show for Box<T> {} impl<T: Show> Show for Option<T> {}
struct Node { l: Option<Box<Node>>, v: i32, k: Vec<Node> } impl Show for Node where Option<Box<Node>>: Show, i32: Show, Vec<Node>: Show {} fn go<T: Show>(_: T) {} fn main() { go(Node { l: None, v: 1, k: vec![] }); }
//# right-long_after_cycle
fn main() { let v = vec![1i32, 2]; let r: Vec<i32> = v.into_iter().map(|x| x + 1).cycle().enumerate().map(|(i, x)| x + i as i32).enumerate().map(|(i, x)| x + i as i32).enumerate().map(|(i, x)| x + i as i32).enumerate().map(|(i, x)| x + i as i32).enumerate().map(|(i, x)| x + i as i32).enumerate().map(|(i, x)| x + i as i32).enumerate().map(|(i, x)| x + i as i32).take(3).collect(); println!("{r:?}"); }
//# more_after_a_stray_brace
fn main() {} }
fn nobody_reads_this() {}
//# super_for_from_further_out
trait Sup<F> { fn get(&self) -> F; } trait Tr<'a>: Sup<for<'b> fn(&'b u8, &'a str) -> &'a str> {}
fn g(f: &dyn for<'a> Tr<'a>) -> for<'b> fn(&'b u8, &'b str) -> &'b str { f.get() }
//# hidden_gives_what_is_not_named
trait A { type P; } impl<R, F: Fn() -> R> A for F { type P = R; }
fn mk<R: Default>(_: &R) -> impl A + 'static { || R::default() }
fn main() { let _ = mk(&"a"); }
