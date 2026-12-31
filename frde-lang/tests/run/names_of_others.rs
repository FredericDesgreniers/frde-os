// Functions, statics and parts with names that mean something to JavaScript or to what we write in it.
use std::cell::Cell;

#[derive(Clone, Debug, PartialEq)]
struct List { all: Vec<u32>, times: u32 }
struct Page { list: List }

fn copy(from: &Page) -> List {
    let mut to = List { all: vec![], times: 1 };
    for n in &from.list.all { to.all.push(n + 1); to.times += n; }
    println!("copied {}", to.times);
    to
}
macro_rules! each_grows { ($($name:ident)*) => { $(
    #[allow(non_snake_case)]
    fn $name(v: &mut Vec<u32>, n: u32) -> u32 {
        for i in 0..n { v.push(i); }
        if v.len() > 900 { println!("{} is long", stringify!($name)); }
        v.len() as u32
    }
)*
    fn all_grow() { $({
        let mut v = vec![7];
        let l = v.len();
        let a = ($name(&mut v, 3), l, v.len());
        let first = v[0];
        println!("{} {a:?} {:?}", stringify!($name), ($name(&mut v, first), first, v[v.len() - 1]));
    })* }
} }
each_grows! {
    add_usize sub_isize add_u1 mul_i7 shr_u20 add_u8 sub_i64 rem_usize neg_i32 low at first offset my_offset index see field put put_in as_i64 as_u64 fail near start small shown P P2
    fetch process console TextEncoder document window location crypto performance setTimeout queueMicrotask globalThis JSON Math Number BigInt Map Set Date Error Request Response URL
    require module exports arguments eval function var with class delete new null undefined NaN Infinity package interface name length constructor then toString
}
#[allow(non_upper_case_globals)]
static history: [u32; 3] = [1, 2, 3];
#[allow(non_upper_case_globals)]
const shape_of_it: f64 = 2.5;

#[derive(Clone)]
struct Parts { __proto__: Vec<u32>, constructor: u32, is: u32, o: u32, k: u32, then: fn(u32) -> u32, length: u32, r#type: u32 }
#[derive(Clone, Debug, PartialEq)]
enum Either { Not { is: u32, n: Vec<u32> }, Both { is: Vec<u32>, __proto__: u32 }, One(u32) }

#[derive(Clone, Debug, PartialEq, Default)]
struct Ours { o: u32, k: u32, w: u32 }
#[derive(Clone, Debug, PartialEq, Default)]
struct Ends { type_: u32, self_: String, has_: Vec<u32>, a_: (u32, u32), key_: Ours, x_y_: u32 }

fn counted(n: u32) -> u32 {
    let mut s = Ours { o: 1, k: 0, w: 2 };
    for i in 0..n { s.k += 1; if i % 2 == 0 { s.o += s.k; } s = Ours { o: s.k, k: s.o, w: s.w }; }
    s.o * 100 + s.k * 10 + s.w
}
fn counted_two(n: u32) -> u32 {
    struct Two { o: u32, k: u32 }
    let mut s = Two { o: 1, k: 0 };
    for _ in 0..n { s.k += 1; }
    s.o * 100 + s.k
}
fn bump(n: &mut u32) { for i in 0..2 { *n += i; } if *n > 900 { println!("much"); } }
fn longer(s: &mut String) { for _ in 0..2 { s.push('e'); } if s.len() > 900 { println!("long"); } }
fn ends() {
    let mut e_ = Ends { a_: (3, 4), ..Ends::default() };
    bump(&mut e_.type_);
    bump(&mut e_.type_);
    bump(&mut e_.a_.1);
    bump(&mut e_.key_.o);
    bump(&mut e_.key_.k);
    longer(&mut e_.self_);
    e_.has_.push(e_.type_);
    e_.x_y_ += e_.key_.k;
    let Ends { type_, self_, .. } = e_.clone();
    println!("{type_} {self_} {e_:?} {}", e_ == Ends::default());
}

fn offset_of(c: &Cell<u32>, by: i64) -> i64 {
    for i in 0..3 { c.set(c.get() + i); }
    by * 2 + c.get() as i64
}
fn main() {
    println!("{:?}", copy(&Page { list: List { all: vec![1, 2], times: 0 } }));
    all_grow();
    println!("{} {}", history[2], shape_of_it);
    let a = Parts { __proto__: vec![1], constructor: 2, is: 3, o: 4, k: 5, then: |n| n + 1, length: 6, r#type: 7 };
    let mut b = a.clone();
    b.__proto__.push(9);
    b.o += b.k;
    println!("{:?} {:?} {} {} {} {} {} {}", a.__proto__, b.__proto__, b.o, b.is, (b.then)(b.length), b.constructor, b.r#type, a.k);
    for e in [Either::Not { is: 4, n: vec![1] }, Either::Both { is: vec![2], __proto__: 5 }, Either::One(3)] {
        let mut c = e.clone();
        if let Either::Not { is, .. } = &mut c { *is += 1; }
        if let Either::Both { is, __proto__ } = &mut c { is.push(*__proto__); }
        println!("{e:?} {c:?} {}", e == c);
    }
    println!("{} {}", counted(5), counted_two(4));
    ends();
    println!("{}", offset_of(&Cell::new(3), 1 << 40));
}
