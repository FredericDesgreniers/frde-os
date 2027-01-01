// Fields next to each other are compared as one number, but never across something that is written in between.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Font { A, B, C }
#[derive(Clone, Copy, PartialEq, Debug)]
struct Style { font: Font, size: u8, even: bool }
#[derive(Clone, Copy, PartialEq, Debug)]
struct Spot { x: i32, y: i32 }
#[derive(Clone, Copy, PartialEq, Debug)]
struct Four { a: u16, b: u16, c: u16, d: u16 }
#[derive(Clone, PartialEq, Debug)]
struct Named { a: u8, b: u8, name: String, c: i64 }
#[derive(Clone, Copy, PartialEq, Debug)]
struct Gaps { a: u8, b: u32, c: u8, f: f32 }

#[inline(never)]
fn find(all: &[(u64, Style)], s: Style) -> Option<usize> { all.iter().position(|(_, t)| *t == s) }
#[inline(never)]
fn same<T: PartialEq>(a: &T, b: &T) -> (bool, bool) { (a == b, a != b) }
#[inline(never)]
fn between(a: &mut [u8; 4], b: &mut [u8; 4]) -> bool {
    let first = a[0] == b[0];
    b[1] = a[1];
    a[1] = 9;
    first & (a[1] == b[1])
}
#[inline(never)]
fn crossed(a: &[u8; 4], b: &[u8; 4]) -> bool { (a[0] == b[1]) & (a[1] == b[0]) }
#[inline(never)]
fn signed(a: &[i8; 4]) -> bool { (a[0] == -1) & (a[1] == -2) & (a[2] == 3) & (a[3] == -128) }
#[inline(never)]
fn given(a: &[i16; 2], n: &[(i16, i16)]) -> usize { n.iter().filter(|n| (a[0] == n.0) & (a[1] == n.1)).count() }

fn main() {
    let fonts = [Font::A, Font::B, Font::C];
    let mut all = vec![];
    for i in 0..60u8 { all.push((i as u64, Style { font: fonts[i as usize % 3], size: i / 6 + 200, even: i % 2 == 1 })); }
    for (i, s) in &all { println!("{i} {:?}", find(&all, *s)); }
    println!("{:?}", find(&all, Style { font: Font::A, size: 1, even: true }));
    for x in [0, -1, 5] { for y in [0, -1, 5] { println!("{:?}", same(&Spot { x: 0, y: -1 }, &Spot { x, y })); } }
    let f = Four { a: 1, b: 2, c: 3, d: 65535 };
    for g in [f, Four { a: 0, ..f }, Four { b: 0, ..f }, Four { c: 0, ..f }, Four { d: 0, ..f }] { println!("{:?}", same(&f, &g)); }
    let n = Named { a: 1, b: 2, name: "x".to_string(), c: -5 };
    for m in [n.clone(), Named { a: 2, ..n.clone() }, Named { b: 1, ..n.clone() }, Named { name: "y".into(), ..n.clone() }, Named { c: 5, ..n.clone() }] { println!("{:?}", same(&n, &m)); }
    let g = Gaps { a: 1, b: 2, c: 3, f: 0.0 };
    println!("{:?} {:?} {:?}", same(&g, &Gaps { f: -0.0, ..g }), same(&g, &Gaps { f: f32::NAN, ..g }), same(&g, &Gaps { c: 4, ..g }));
    let (mut a, mut b) = ([1, 2, 3, 4], [1, 5, 3, 4]);
    println!("{} {a:?} {b:?}", between(&mut a, &mut b));
    println!("{} {}", crossed(&[1, 2, 0, 0], &[2, 1, 0, 0]), crossed(&[1, 2, 0, 0], &[1, 2, 0, 0]));
    println!("{} {}", signed(&[-1, -2, 3, -128]), signed(&[-1, -2, 3, 127]));
    println!("{}", given(&[-3, 4], &[(-3, 4), (4, -3), (-3, 5), (-3, 4)]));
}
