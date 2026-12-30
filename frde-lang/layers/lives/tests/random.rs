//! Random small programs, for the check of lifetimes and types: random compiler folder [how many] [first seed] [show].
//!
//! Nobody knows of these programs whether they're right. But one that the compiler accepts is run, and may never look at
//! something that is gone: each value notes when it goes away, and `look` sees whether that happened. That would be a hole. So would
//! be something that changes while someone looks at it: `still` sees that.
//! And what is accepted for any type has to be accepted for one of them too.
//!
//! Five kinds: `hand_on` hands something borrowed through functions, traits, constants, closures and pointers that say other
//! things of its lifetime. `keep` puts something of a type that isn't known in a box that lasts longer. `body` does things
//! with variables in a row. `parts` does that too, with things that have parts: what does something of its own when it's dropped,
//! moves out of fields and arrays, patterns for lists, cells that become unsized, pointers, and closures in lists. `trap` ends with something that is mostly wrong: a part of something is
//! kept, that goes away or is given away.
//! Sometimes they write a lifetime inside a body, which is a promise like any other.
//! They're many in a file, because most of the time goes to reading `std`.
use std::{collections::HashMap, fmt::Write, process::Command};

/// What each program starts with.
const START: &str = r#"#![allow(warnings)]
use std::{cell::{Cell, RefCell}, marker::PhantomData, sync::{Mutex, atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst}}};
const MOST: usize = 4096;
static GONE: [AtomicBool; MOST] = [const { AtomicBool::new(false) }; MOST];
static BAD: AtomicBool = AtomicBool::new(false);
static NEXT: AtomicUsize = AtomicUsize::new(1);
pub struct V(usize, usize);
pub static S: V = V(0, !0);
pub static SR: &V = &S;
pub fn new() -> V { let n = NEXT.fetch_add(1, SeqCst) % (MOST - 1) + 1; GONE[n].store(false, SeqCst); V(n, !n) }
impl Drop for V { fn drop(&mut self) { GONE[self.0].store(true, SeqCst); } }
pub trait Look { fn look(&self) {} }
impl Look for V { fn look(&self) { if self.0 >= MOST || self.1 != !self.0 || GONE[self.0].load(SeqCst) { BAD.store(true, SeqCst); } } }
impl<T: Look + ?Sized> Look for &T { fn look(&self) { (**self).look() } }
impl<T: Look + ?Sized> Look for &mut T { fn look(&self) { (**self).look() } }
impl<T: Look + ?Sized> Look for Box<T> { fn look(&self) { (**self).look() } }
impl<T: Look> Look for Option<T> { fn look(&self) { if let Some(x) = self { x.look() } } }
impl<T: Look> Look for Vec<T> { fn look(&self) { for x in self { x.look() } } }
impl<T: Look, U: Look> Look for (T, U) { fn look(&self) { self.0.look(); self.1.look() } }
pub fn id<T>(x: T) -> T { x }
pub fn look<T: Look + ?Sized>(x: &T) { x.look() }
pub fn num(v: &V) -> usize { v.0 }
pub fn still(v: &V, n: usize) { look(v); if v.0 != n { BAD.store(true, SeqCst) } }
pub fn coin() -> bool { static N: AtomicUsize = AtomicUsize::new(0); N.fetch_add(1, SeqCst) % 3 != 1 }
pub struct Pair<'a, 'b>(Option<&'a &'b V>);
pub struct Bound<'a, 'b: 'a>(&'a u8, &'b u8);
pub struct H<T>(PhantomData<T>);
pub trait Wit<'a, 'b> { type O; }
pub struct U;
impl<'a, 'b: 'a> Wit<'a, 'b> for U { type O = Pair<'a, 'b>; }
/// It changes what it leads to when it's dropped.
pub struct D<'a>(&'a mut V);
impl Drop for D<'_> { fn drop(&mut self) { *self.0 = new(); } }
/// Nothing happens when it's dropped.
#[derive(Clone, Copy)]
pub struct C(usize, usize);
impl Look for C { fn look(&self) { if self.1 != !self.0 { BAD.store(true, SeqCst); } } }
/// Use the memory that was given back.
pub fn noise() { let all: Vec<Box<[usize; 4]>> = (0..8).map(|_| Box::new([7; 4])).collect(); look(&C(all.len(), !all.len())); }
pub struct Own<U, T: ?Sized> { c: Cell<U>, t: T }
pub fn put<'a>(c: &RefCell<[&'a V]>, x: &'a V) { c.borrow_mut()[0] = x }
pub fn put_in<'a>(c: &Mutex<[&'a V]>, x: &'a V) { c.lock().unwrap()[0] = x }
pub fn put_own<'a>(c: &Own<&'a V, [u8]>, x: &'a V) { c.c.set(x) }
pub struct P { a: V, b: V }
impl Look for P { fn look(&self) { self.a.look(); self.b.look() } }
"#;
const END: &str = r#"
fn main() {
    let from = std::env::args().nth(1).unwrap().parse().unwrap();
    for (n, f) in ALL.iter().filter(|x| x.0 >= from) { println!("at {n}"); f(); if BAD.swap(false, SeqCst) { println!("hit {n}"); } }
}
"#;

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    fn one<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())]
    }
}

// ---- Handed on ----

/// A lifetime by its number. 0 is `'static`, and the others have a letter.
type L = usize;
fn life(l: L) -> String {
    if l == 0 { "'static".into() } else { format!("'{}", (b'a' + l as u8 - 1) as char) }
}
/// What is there only to say that the second lifetime is at least as long as the first one. There is never a value of it.
#[derive(Clone, Copy, PartialEq)]
enum Says {
    Refs,
    Pair,
    Bound,
    Phantom,
    Pointer,
    Type,
}
#[derive(Clone, Copy)]
struct Wit(Says, L, L);
impl Wit {
    fn text(&self) -> String {
        let (a, b) = (life(self.1), life(self.2));
        match self.0 {
            Says::Refs => format!("Option<&{a} &{b} V>"),
            Says::Pair => format!("Option<Pair<{a}, {b}>>"),
            Says::Bound => format!("Option<Bound<{a}, {b}>>"),
            Says::Phantom => format!("Option<PhantomData<&{a} &{b} V>>"),
            Says::Pointer => format!("Option<fn(&{a} &{b} V)>"),
            Says::Type => format!("Option<<U as Wit<{a}, {b}>>::O>"),
        }
    }
}
/// What is handed on. All of these can be made from a `&V`.
#[derive(Clone, Copy, PartialEq)]
enum What {
    Ref,
    Some,
    /// `Box<dyn Look>`
    Any,
}
fn text(w: What, l: L) -> String {
    let l = life(l);
    match w {
        What::Ref => format!("&{l} V"),
        What::Some => format!("Option<&{l} V>"),
        What::Any => format!("Box<dyn Look + {l}>"),
    }
}
/// `x`, by way of a place in a body where someone wrote that it's of this type.
fn written(d: &mut Dice, x: &str, ty: &str) -> String {
    match d.below(7) {
        0 | 1 => format!("{{ let y: {ty} = {x}; y }}"),
        2 => format!("({{ {x} }} as {ty})"),
        3 => format!("id::<{ty}>({x})"),
        4 => format!("(|y: {ty}| y)({x})"),
        5 => format!("Some::<{ty}>({x}).unwrap()"),
        _ => format!("{{ let (y, _): ({ty}, u8) = ({x}, 1); y }}"),
    }
}
/// Something that takes a thing for a lifetime, and returns it for another one.
#[derive(Clone)]
struct Sig {
    what: What,
    takes: L,
    gives: L,
    /// What it takes too, and what it returns too.
    with: Vec<Wit>,
    back: Vec<Wit>,
    /// The first lasts at least as long as the second.
    said: Vec<(L, L)>,
}
impl Sig {
    fn lives(&self) -> Vec<L> {
        let mut all = vec![self.takes, self.gives];
        all.extend(self.with.iter().chain(&self.back).flat_map(|w| [w.1, w.2]));
        all.extend(self.said.iter().flat_map(|s| [s.0, s.1]));
        all.sort();
        all.dedup();
        all.retain(|l| *l != 0);
        all
    }
    /// `<'a, 'b>`, or with `types` behind them.
    fn generics(&self, types: &str) -> String {
        let all: Vec<String> = self.lives().into_iter().map(life).chain((!types.is_empty()).then(|| types.to_string())).collect();
        if all.is_empty() { String::new() } else { format!("<{}>", all.join(", ")) }
    }
    fn params(&self) -> String {
        let mut s = format!("x: {}", text(self.what, self.takes));
        for (i, w) in self.with.iter().enumerate() {
            let _ = write!(s, ", w{i}: {}", w.text());
        }
        s
    }
    fn types(&self) -> String {
        let mut s = text(self.what, self.takes);
        self.with.iter().for_each(|w| s += &format!(", {}", w.text()));
        s
    }
    fn ret(&self) -> String {
        let r = text(self.what, self.gives);
        if self.back.is_empty() { r } else { format!("({r}, {})", self.back.iter().map(Wit::text).collect::<Vec<_>>().join(", ")) }
    }
    fn wheres(&self) -> String {
        if self.said.is_empty() { String::new() } else { format!(" where {}", self.said.iter().map(|(a, b)| format!("{}: {}", life(*a), life(*b))).collect::<Vec<_>>().join(", ")) }
    }
    /// Call something of this form, and take what it hands on.
    fn call(&self, f: &str, x: &str) -> String {
        format!("({f})({x}{}){}", ", None".repeat(self.with.len()), if self.back.is_empty() { "" } else { ".0" })
    }
    /// What a function of this form returns, from what it hands on.
    fn give(&self, x: &str) -> String {
        if self.back.is_empty() { x.into() } else { format!("({x}{})", ", None".repeat(self.back.len())) }
    }
    /// As the type of something that can be called, for any of the lifetimes that aren't in `known`.
    fn callable(&self, how: &str, known: &[L]) -> String {
        let any: Vec<String> = self.lives().into_iter().filter(|l| !known.contains(l)).map(life).collect();
        let any = if any.is_empty() { String::new() } else { format!("for<{}> ", any.join(", ")) };
        format!("{any}{how}({}) -> {}", self.types(), self.ret())
    }
}
/// Whether they're the same but for their lifetimes.
fn alike(a: &Sig, b: &Sig) -> bool {
    let same = |a: &[Wit], b: &[Wit]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.0 == b.0);
    same(&a.with, &b.with) && same(&a.back, &b.back)
}
struct Hand<'a> {
    d: &'a mut Dice,
    /// How often, in percent, something says another thing than what it's made of.
    odd: usize,
    out: String,
    n: usize,
}
impl Hand<'_> {
    fn wit(&mut self, a: L, b: L) -> Wit {
        Wit(self.d.one(&[Says::Refs, Says::Refs, Says::Pair, Says::Bound, Says::Phantom, Says::Pointer, Says::Type]), a, b)
    }
    /// The same signature, or one that says a little more or less of its lifetimes.
    fn other(&mut self, s: &Sig) -> Sig {
        let mut s = s.clone();
        for _ in 0..2 {
            if !self.d.chance(self.odd) {
                continue;
            }
            let l = self.d.below(4);
            match self.d.below(12) {
                0 => s.takes = l,
                1 => s.gives = l,
                2 => s.gives = s.takes,
                3 => s.gives = 0,
                4 => s.with.clear(),
                5 => s.back.clear(),
                6 => s.said.clear(),
                7 => std::mem::swap(&mut s.with, &mut s.back),
                8 => {
                    let w = self.wit(s.gives, s.takes);
                    if self.d.chance(50) { s.with.push(w) } else { s.back.push(w) }
                }
                9 => s.said.push((s.takes, s.gives)),
                10 => s.with.iter_mut().chain(&mut s.back).for_each(|w| if self.d.chance(50) { w.2 = l }),
                _ => s.with.iter_mut().chain(&mut s.back).for_each(|w| if self.d.chance(50) { w.1 = l }),
            }
        }
        s
    }
    /// A way to call `f`, which has this form, that may forget something on the way.
    fn passed(&mut self, f: &str, s: &Sig, x: &str) -> String {
        let t = self.other(s);
        let known = if self.d.chance(50) { vec![] } else { vec![s.takes, s.gives] };
        // In a type there can't be more lifetimes than where it is.
        let known: Vec<L> = known.into_iter().filter(|l| s.lives().contains(l)).collect();
        let f = if self.d.chance(40) {
            let names: Vec<String> = (0..s.with.len()).map(|i| format!("w{i}")).collect();
            format!("|x{}| {f}(x{})", names.iter().map(|n| format!(", {n}")).collect::<String>(), names.iter().map(|n| format!(", {n}")).collect::<String>())
        } else {
            f.to_string()
        };
        let t = if alike(&t, s) { t } else { s.clone() };
        match self.d.below(6) {
            0 => format!("{{ let g: {} = {f}; {} }}", t.callable("fn", &known), t.call("g", x)),
            1 => format!("{{ let g: &dyn {} = &{f}; {} }}", t.callable("Fn", &known).replacen("for<", "for<", 1), t.call("g", x)),
            2 => format!("{{ let g: Box<dyn {}> = Box::new({f}); {} }}", t.callable("Fn", &known), t.call("g", x)),
            3 => {
                self.n += 1;
                let n = self.n;
                let u = self.other(&t);
                let u = if alike(&u, &t) { u } else { t.clone() };
                let known = u.lives();
                let _ = writeln!(self.out, "fn run{n}{}(f: impl {}, x: {}) -> {}{} {{ {} }}", u.generics(""), t.callable("Fn", &known), text(u.what, u.takes), text(u.what, u.gives), u.wheres(), u.call("f", "x"));
                format!("run{n}({f}, {x})")
            }
            4 if s.with.is_empty() => format!("Some({x}).map({f}).unwrap(){}", if s.back.is_empty() { "" } else { ".0" }),
            _ => s.call(&f, x),
        }
    }
    /// `x`, and sometimes someone wrote its lifetime there, mostly the one that it should have.
    fn says(&mut self, t: &Sig, l: L, x: &str) -> String {
        if !self.d.chance(12) {
            return x.into();
        }
        let mut all = t.lives();
        all.push(0);
        let l = if self.d.chance(self.odd) { self.d.one(&all) } else { l };
        written(self.d, x, &text(t.what, l))
    }
    /// One more step around `f`. Returns how to call it, and its form.
    fn step(&mut self, f: &str, s: &Sig) -> (String, Sig) {
        self.n += 1;
        let n = self.n;
        let t = self.other(s);
        let x = self.says(&t, t.takes, "x");
        let inside = self.passed(f, s, &x);
        let inside = self.says(&t, t.gives, &inside);
        let (g, p, r, w, give) = (t.generics(""), t.params(), t.ret(), t.wheres(), t.give(&inside));
        let lives: Vec<String> = t.lives().into_iter().map(life).collect();
        let args = if lives.is_empty() { String::new() } else { format!("<{}>", lives.join(", ")) };
        let some = t.with.first().or(t.back.first()).copied();
        match self.d.below(11) {
            // A trait that says one thing, an impl that says another, and a function that only knows the trait.
            0 | 1 => {
                let u = self.other(&t);
                let v = if alike(&u, &t) && u.lives().iter().all(|l| t.lives().contains(l)) { u } else { t.clone() };
                // The lifetimes belong to the trait, or to the function in it.
                let dynamic = self.d.chance(30);
                let me = if dynamic { "&self, " } else { "" };
                let (of, own) = if self.d.chance(60) { (g.clone(), String::new()) } else { (String::new(), g.clone()) };
                let with = if of.is_empty() { "" } else { &args };
                let vg = if own.is_empty() { String::new() } else { own.clone() };
                let (tw, iw) = if own.is_empty() { (w.clone(), v.wheres()) } else { (String::new(), String::new()) };
                let (mw, vw) = if own.is_empty() { (String::new(), String::new()) } else { (w.clone(), v.wheres()) };
                let usual = self.d.chance(15);
                let body = v.give(&inside);
                if usual {
                    let _ = writeln!(self.out, "trait T{n}{of}{tw} {{ fn m{own}({me}{p}) -> {r}{mw} {{ {give} }} }}\nimpl{of} T{n}{with} for U{tw} {{}}");
                } else {
                    let _ = writeln!(self.out, "trait T{n}{of}{tw} {{ fn m{own}({me}{p}) -> {r}{mw}; }}\nimpl{of} T{n}{with} for U{iw} {{ fn m{vg}({me}{}) -> {}{vw} {{ {body} }} }}", v.params(), v.ret());
                }
                let c = self.other(&t);
                let c = if t.lives().iter().all(|l| c.lives().contains(l)) { c } else { t.clone() };
                if dynamic {
                    let call = t.call("d.m", "x").replacen("(d.m)", "d.m", 1);
                    let _ = writeln!(self.out, "fn f{n}{}({}) -> {}{} {{ let d: &dyn T{n}{with} = &U; {} }}", c.generics(""), c.params(), c.ret(), c.wheres(), c.give(&call));
                    return (format!("f{n}"), c);
                }
                let call = t.call("X::m", "x").replacen("(X::m)", "X::m", 1);
                let _ = writeln!(self.out, "fn g{n}{}({}) -> {}{} {{ {} }}", c.generics(&format!("X: T{n}{with}")), c.params(), c.ret(), c.wheres(), c.give(&call));
                (format!("g{n}::<U>"), c)
            }
            // The same with types that the trait knows nothing of.
            2 => {
                let wit = some.map_or("()".into(), |w| w.text());
                let from = text(t.what, t.takes);
                let _ = writeln!(self.out, "trait T{n}<X, Y, Z> {{ fn m(x: X, z: Option<Z>) -> Y; }}\nimpl{g} T{n}<{from}, {}, {wit}> for U{w} {{ fn m(x: {from}, _: Option<{wit}>) -> {} {{ {inside} }} }}", text(t.what, t.gives), text(t.what, t.gives));
                let _ = writeln!(self.out, "fn g{n}<X, Y, Z, W: T{n}<X, Y, Z>>(x: X) -> Y {{ W::m(x, None) }}");
                (format!("g{n}::<_, _, _, U>"), Sig { with: vec![], back: vec![], said: vec![], ..t })
            }
            // Types of a trait.
            3 => {
                let wit = some.unwrap_or(Wit(Says::Refs, t.gives, t.takes)).text();
                let (from, to) = (text(t.what, t.takes), text(t.what, t.gives));
                let me = if self.d.chance(50) { format!("H<{wit}>") } else { format!("H<({from}, {to})>") };
                let _ = writeln!(self.out, "trait T{n} {{ type I; type O; type W; fn m(x: Self::I, w: Option<Self::W>) -> Self::O; }}\nimpl{g} T{n} for {me}{w} {{ type I = {from}; type O = {to}; type W = {wit}; fn m(x: {from}, _: Option<{wit}>) -> {to} {{ {inside} }} }}");
                let _ = writeln!(self.out, "fn g{n}<X: T{n}>(x: X::I) -> X::O {{ X::m(x, None) }}");
                let any = me.replace("'static", "'_");
                let any = t.lives().into_iter().fold(any, |m, l| m.replace(&format!("{} ", life(l)), "'_ ").replace(&format!("{},", life(l)), "'_,").replace(&format!("{}>", life(l)), "'_>"));
                (format!("g{n}::<{any}>"), Sig { with: vec![], back: vec![], said: vec![], ..t })
            }
            // Constants that can be called.
            4 | 5 => {
                let all = t.lives();
                let known: Vec<L> = all.iter().copied().filter(|_| self.d.chance(70)).collect();
                let kind = self.d.below(4);
                let known = if kind == 0 { vec![] } else { known };
                let ty = t.callable("fn", &known);
                let value = if self.d.chance(60) && !f.contains('|') { let ws = ", _".repeat(t.with.len()); let _ = &ws; format!("|x{ws}| {}", t.give(&s.call(f, "x"))) } else { f.to_string() };
                let gen = if known.is_empty() { String::new() } else { format!("<{}>", known.iter().map(|l| life(*l)).collect::<Vec<_>>().join(", ")) };
                let u = if value.starts_with('|') { t } else { Sig { with: s.with.clone(), back: s.back.clone(), ..t } };
                let ty = if value.starts_with('|') { ty } else { u.callable("fn", &known) };
                match kind {
                    0 => { let _ = writeln!(self.out, "{} C{n}: {ty} = {value};", self.d.one(&["const", "static"])); }
                    1 => { let _ = writeln!(self.out, "struct S{n}{gen}(PhantomData<({})>);\nimpl{gen} S{n}{gen} {{ const C: {ty} = {value}; }}", known.iter().map(|l| format!("&{} u8,", life(*l))).collect::<String>()); }
                    2 => { let _ = writeln!(self.out, "trait T{n}{gen} {{ const C: {ty}; }}\nimpl{gen} T{n}{gen} for U {{ const C: {ty} = {value}; }}"); }
                    _ => { let _ = writeln!(self.out, "trait T{n}{gen} {{ const C: {ty} = {value}; }}\nimpl{gen} T{n}{gen} for U {{}}"); }
                }
                let f = match kind { 0 => format!("C{n}"), 1 => format!("S{n}::C"), _ => format!("<U as T{n}>::C") };
                (f, Sig { said: vec![], ..u })
            }
            // A method of something that says it.
            6 | 7 if some.is_some() => {
                let me = some.unwrap().text();
                let _ = writeln!(self.out, "trait N{n} {{}}\nstruct Q{n}<T>(PhantomData<T>);\nimpl{g} Q{n}<{me}>{w} {{ fn m({p}) -> {r} {{ {give} }} }}");
                let any = t.lives().into_iter().fold(me, |m, l| m.replace(&format!("{} ", life(l)), "'_ ").replace(&format!("{},", life(l)), "'_,").replace(&format!("{}>", life(l)), "'_>"));
                (format!("Q{n}::<{any}>::m"), t)
            }
            // A function that returns the function.
            8 => {
                let known: Vec<L> = t.lives().into_iter().filter(|_| self.d.chance(70)).collect();
                let gen: Vec<String> = known.iter().map(|l| life(*l)).collect();
                let ty = t.callable("fn", &known);
                let wit = some.filter(|w| [w.1, w.2].iter().all(|l| *l == 0 || known.contains(l))).map_or("()".into(), |w| w.text());
                let _ = writeln!(self.out, "fn k{n}<{}>(_: Option<{wit}>) -> {ty} {{ |x{}| {} }}", gen.join(", "), ", _".repeat(t.with.len()), t.give(&s.call(f, "x")));
                (format!("k{n}(None)"), Sig { said: vec![], ..t })
            }
            _ => {
                let _ = writeln!(self.out, "fn f{n}{g}({p}) -> {r}{w} {{ {give} }}");
                (format!("f{n}"), t)
            }
        }
    }
}
fn hand_on(d: &mut Dice) -> String {
    let mut h = Hand { odd: d.one(&[0, 8, 25, 50]), d, out: String::new(), n: 0 };
    let what = h.d.one(&[What::Ref, What::Ref, What::Some, What::Any]);
    // The first one gives back what it's given, and may say why it can.
    let (takes, gives) = (h.d.one(&[2, 2, 2, 1]), 1);
    let mut s = Sig { what, takes, gives, with: vec![], back: vec![], said: vec![] };
    match h.d.below(4) {
        0 => s.said.push((takes, gives)),
        1 | 2 => { let w = h.wit(gives, takes); s.with.push(w) }
        _ => { let w = h.wit(gives, takes); s.back.push(w) }
    }
    let _ = writeln!(h.out, "fn f0{}({}) -> {}{} {{ {} }}", s.generics(""), s.params(), s.ret(), s.wheres(), s.give("x"));
    let mut f = "f0".to_string();
    for _ in 0..h.d.below(4) {
        (f, s) = h.step(&f, &s);
    }
    let made = |v: &str| match what { What::Ref => format!("&{v}"), What::Some => format!("Some(&{v})"), What::Any => format!("(Box::new(&{v}) as Box<dyn Look>)") };
    let x = made("v");
    let e = if h.d.chance(60) { s.call(&f, &x) } else { h.passed(&f, &s, &x).replace("'a", "'_").replace("'b", "'_").replace("'c", "'_").replace("for<'_>", "").replace("for<'_, '_>", "").replace("for<'_, '_, '_>", "") };
    let e = e.replace("fn(x)", "fn(x)");
    let run = if h.d.chance(50) {
        format!("let r; {{ let v = new(); r = {e}; look(&r); }} let _o = new(); look(&r);")
    } else {
        format!("let v = new(); let r = {e}; look(&r); let _o = new(); look(&r);")
    };
    let _ = writeln!(h.out, "pub fn run() {{ {run} }}");
    h.out
}

// ---- Kept in a box ----

/// What is said of a type here. `v` is the lifetime that it's kept for.
#[derive(Clone, Copy, PartialEq)]
struct Of {
    lasts: bool,
    forever: bool,
    ask: bool,
    keep: bool,
}
struct Keep<'a> {
    d: &'a mut Dice,
    /// Whether `Ask` and `Keep` say that what they are for has to last.
    asks: bool,
    keeps: bool,
    /// Whether what was made last asks for that.
    last_asks: bool,
}
impl Keep<'_> {
    fn of(&mut self) -> Of {
        Of { lasts: self.d.chance(40), forever: self.d.chance(12), ask: self.d.chance(25), keep: self.d.chance(30) }
    }
    fn said(&self, o: Of, v: &str) -> String {
        let mut s = "Look".to_string();
        if o.lasts { s += &format!(" + {v}") }
        if o.forever { s += " + 'static" }
        if o.ask { s += " + Ask" }
        if o.keep { s += &format!(" + Keep<{v}>") }
        s
    }
    /// Whether a type that has this has to last forever, or as long as `v`.
    fn needs(&self, o: Of) -> (bool, bool) {
        (o.forever || o.ask && self.asks, o.lasts || o.keep && self.keeps)
    }
    /// Mostly what is needed there.
    fn enough(&mut self) -> Of {
        let o = self.of();
        if self.d.chance(60) { Of { lasts: true, forever: self.asks && self.last_asks, ..o } } else { o }
    }
    /// From something of a type that isn't known to a `Box<dyn Look + 'v>`.
    fn put(&mut self, x: &str) -> String {
        let b = "Box<dyn Look + 'v>";
        let how = self.d.below(9);
        self.last_asks = how == 2;
        let x = &if self.d.chance(4) { format!("{{ let y: Box<dyn Look + 'v> = Box::new({x}); y }}") } else { x.to_string() };
        match how {
            0 | 1 => format!("Box::new({x})"),
            2 => format!("{x}.ask()"),
            3 => format!("{x}.keep()"),
            4 => format!("{{ let y = {x}; let c = move || -> {b} {{ Box::new(y) }}; c() }}"),
            5 => format!("Some({x}).map(|y| Box::new(y) as {b}).unwrap()"),
            6 => format!("{{ fn put<'v, T: Look + 'v>(y: T) -> {b} {{ Box::new(y) }} put({x}) }}"),
            7 => format!("{{ let f: &dyn Fn(_) -> {b} = &|y| Box::new(y) as {b}; f({x}) }}"),
            _ => format!("Box::new(Some({x}))"),
        }
    }
}
/// The program, and the same with the types filled in, if that has to be right as well.
fn keep(d: &mut Dice) -> (String, Option<String>) {
    let mut k = Keep { asks: d.chance(96), keeps: d.chance(96), last_asks: false, d };
    let mut out = String::new();
    let (asks, keeps) = (if k.asks { " + 'static" } else { "" }, if k.keeps { " + 'v" } else { "" });
    let _ = writeln!(out, "trait Ask {{ fn ask(self) -> Box<dyn Look>; }} impl<T: Look{asks}> Ask for T {{ fn ask(self) -> Box<dyn Look> {{ Box::new(self) }} }}");
    let _ = writeln!(out, "trait Keep<'v> {{ fn keep(self) -> Box<dyn Look + 'v>; }} impl<'v, T: Look{keeps}> Keep<'v> for T {{ fn keep(self) -> Box<dyn Look + 'v> {{ Box::new(self) }} }}");
    // The type that is filled in, for as long as it has to last.
    let of = |forever: bool| if forever { "&'static V" } else { "&'b V" };
    let or = |l: bool| if l { "'b: 'v" } else { "'b" };
    let long = |forever: bool, what: &str| if forever { what.replace("&v", "&S") } else { what.to_string() };
    let (g, filled, call) = match k.d.below(8) {
        0 => {
            let b = k.put("x");
            let o = k.enough();
            let (forever, lasts) = k.needs(o);
            (format!("fn g<'v, T: {}>(x: T) -> Box<dyn Look + 'v> {{ {b} }}", k.said(o, "'v")), format!("fn g<'v, {}>(x: {}) -> Box<dyn Look + 'v> {{ {b} }}", or(lasts), of(forever)), "g(&v)".to_string())
        }
        // Behind a reference, which says that it lasts.
        1 => {
            let b = k.put("x");
            let o = k.enough();
            let (forever, lasts) = k.needs(o);
            (format!("fn g<'v, T: {}>(x: &'v T) -> Box<dyn Look + 'v> {{ {b} }}", k.said(o, "'v")), format!("fn g<'v, {}>(x: &'v {}) -> Box<dyn Look + 'v> {{ {b} }}", or(lasts), of(forever)), "g(&&v)".to_string())
        }
        // The type of a trait.
        2 | 3 => {
            let b = k.put("x.get()");
            let o = k.enough();
            let (forever, lasts) = k.needs(o);
            let t = k.of();
            let me = if t.forever || t.ask && k.asks { "&'static V" } else { "&'b V" };
            let head = format!("trait It {{ type O: {}; fn get(self) -> Self::O; }} impl<'b> It for {me} {{ type O = {me}; fn get(self) -> {me} {{ self }} }}", k.said(Of { keep: false, lasts: false, ..t }, "'v"));
            let more = if k.d.chance(50) { format!(" where T::O: {}", k.said(o, "'v")) } else { String::new() };
            let bound = k.d.one(&["", " + 'v"]);
            (format!("{head}\nfn g<'v, T: It{bound}>(x: T) -> Box<dyn Look + 'v>{more} {{ {b} }}"), format!("{head}\nfn g<'v, {}>(x: {}) -> Box<dyn Look + 'v> {{ {b} }}", or(!more.is_empty() && lasts || !bound.is_empty()), if me == "&'static V" || !more.is_empty() && forever { "&'static V" } else { me }), "g(&v)".to_string())
        }
        // One with a lifetime of its own.
        4 => {
            let b = k.put("T::mk(x)");
            let o = k.enough();
            let ty = k.d.one(&["&'x V", "Option<&'x V>", "&'static V"]);
            let t = k.of();
            let value = match ty { "&'x V" => "x", "Option<&'x V>" => "Some(x)", _ => "&S" };
            let head = format!("trait Tr<'x> {{ type O: {}; fn mk(x: &'x V) -> Self::O; }} impl<'x> Tr<'x> for U {{ type O = {ty}; fn mk(x: &'x V) -> {ty} {{ {value} }} }}", k.said(t, "'x"));
            let more = if k.d.chance(60) { format!(" where T::O: {}", k.said(o, "'v")) } else { String::new() };
            let l = k.d.one(&["'v", "'b"]);
            (format!("{head}\nfn g<'v, 'b, T: Tr<{l}>>(x: &{l} V) -> Box<dyn Look + 'v>{more} {{ {b} }}"), String::new(), "g::<U>(&v)".to_string())
        }
        // For any lifetime.
        5 => {
            let b = k.put("T::mk(&s)");
            let o = k.enough();
            let ty = k.d.one(&["&'x V", "&'static V"]);
            let value = if ty == "&'x V" { "x" } else { "&S" };
            let t = k.of();
            let head = format!("trait Tr<'x> {{ type O: {}; fn mk(x: &'x V) -> Self::O; }} impl<'x> Tr<'x> for U {{ type O = {ty}; fn mk(x: &'x V) -> {ty} {{ {value} }} }}", k.said(t, "'x"));
            let more = if k.d.chance(70) { format!(", for<'x> <T as Tr<'x>>::O: {}", k.said(Of { lasts: false, ..o }, "'v")) } else { String::new() };
            (format!("{head}\nfn g<'v, T>(_: &'v V) -> Box<dyn Look + 'v> where T: for<'x> Tr<'x>{more} {{ let s = new(); {b} }}"), String::new(), "g::<U>(&v)".to_string())
        }
        // Known by a `dyn` that says what its type is.
        6 => {
            let b = k.put("x");
            let o = k.enough();
            let t = k.of();
            let head = format!("trait Ty {{ type A: {}; }}", k.said(Of { keep: false, lasts: false, ..t }, "'v"));
            let q = format!("fn q<'v, X: Ty + ?Sized>(x: X::A) -> Box<dyn Look + 'v> {{ {b} }}");
            (format!("{head}\n{q}\nfn g<'v, T: {}, X: Ty<A = T> + ?Sized>(x: T) -> Box<dyn Look + 'v> {{ q::<X>(x) }}", k.said(o, "'v")), String::new(), "g::<&V, dyn Ty<A = &V>>(&v)".to_string())
        }
        // A trait whose function promises less than the one of its impl asks for.
        _ => {
            let b = k.put("x");
            let (t, i, o) = (k.enough(), k.enough(), k.enough());
            let i = if k.d.chance(50) { t } else { i };
            let o = if k.d.chance(60) { t } else { o };
            (format!("trait Job<'v> {{ fn go<T: {}>(x: T) -> Box<dyn Look + 'v>; }} impl<'v> Job<'v> for U {{ fn go<T: {}>(x: T) -> Box<dyn Look + 'v> {{ {b} }} }}\nfn g<'v, J: Job<'v>, T: {}>(x: T) -> Box<dyn Look + 'v> {{ J::go(x) }}", k.said(t, "'v"), k.said(i, "'v"), k.said(o, "'v")), String::new(), "g::<U, _>(&v)".to_string())
        }
    };
    let call = long(k.d.chance(25), &call);
    let run = if k.d.chance(40) { format!("let r; {{ let v = new(); r = {call}; look(&r); }} let _o = new(); look(&r);") } else { format!("let v = new(); let r = {call}; look(&r); let _o = new(); look(&r);") };
    let all = format!("{out}{g}\npub fn run() {{ {run} }}\n");
    let filled = (!filled.is_empty()).then(|| format!("{out}{filled}\npub fn run() {{}}\n"));
    (all, filled)
}

// ---- Things in a row ----

#[derive(Clone, Copy, PartialEq, Debug)]
enum Is {
    Value,
    Boxed,
    Fields,
    Many,
    Ref,
    Mut,
    Refs,
    Maybe,
    /// Something that can be called.
    Does,
    /// A `Vec<&mut V>`
    Muts,
    // The rest is for `parts`.
    /// `D(&mut V)`, in a box or not.
    Drops,
    BoxDrops,
    /// `(D, V)`, `(&mut V, V)` and `(Box<V>, V)`.
    Pair,
    Lent,
    Boxes,
    /// `[V; 3]` and `&mut [V]`.
    Array,
    Slice,
    /// `Box<(V, C)>` and `&C`.
    Half,
    Small,
    /// Each with a list of `&V` in it.
    Cells,
    Locked,
    Owned,
    /// Closures in a list or an `Option`.
    DoesAll,
    DoesMaybe,
}
const PARTS: &[Is] = &[Is::Drops, Is::BoxDrops, Is::Pair, Is::Lent, Is::Lent, Is::Boxes, Is::Array, Is::Slice, Is::Half];
struct Row<'a> {
    d: &'a mut Dice,
    vars: Vec<(String, Is)>,
    n: usize,
    out: String,
    parts: bool,
}
impl Row<'_> {
    fn var(&mut self, of: &[Is]) -> Option<String> {
        let all: Vec<&String> = self.vars.iter().filter(|v| of.contains(&v.1)).map(|v| &v.0).collect();
        if all.is_empty() { None } else { Some(all[self.d.below(all.len())].clone()) }
    }
    /// A place with a `V` in it.
    fn place(&mut self) -> Option<String> {
        let kind = if self.parts && self.d.chance(60) { self.d.one(PARTS) } else { self.d.one(&[Is::Value, Is::Value, Is::Boxed, Is::Fields, Is::Many, Is::Ref, Is::Mut]) };
        self.place_in(kind)
    }
    /// One that can be changed.
    fn open(&mut self) -> Option<String> {
        let kind = if self.parts && self.d.chance(60) { self.d.one(PARTS) } else { self.d.one(&[Is::Value, Is::Value, Is::Boxed, Is::Fields, Is::Many, Is::Mut]) };
        self.place_in(kind)
    }
    fn place_in(&mut self, kind: Is) -> Option<String> {
        let v = self.var(&[kind])?;
        Some(match kind {
            Is::Boxed | Is::Ref | Is::Mut => format!("*{v}"),
            Is::Fields => format!("{v}.{}", self.d.one(&["a", "b"])),
            Is::Many | Is::Slice => format!("{v}[{}]", self.d.below(2)),
            Is::Array => format!("{v}[{}]", self.d.below(3)),
            Is::Drops | Is::BoxDrops => format!("*{v}.0"),
            Is::Pair => self.d.one(&["*#.0.0", "#.1"]).replace('#', &v),
            Is::Lent | Is::Boxes => self.d.one(&["*#.0", "*#.0", "#.1"]).replace('#', &v),
            Is::Half => format!("{v}.0"),
            _ => v,
        })
    }
    fn new(&mut self, is: Is, value: &str) {
        self.n += 1;
        let v = format!("v{}", self.n);
        let ty = match is { Is::Ref => ": &V", Is::Mut => ": &mut V", Is::Refs => ": Vec<&V>", Is::Maybe => ": Option<&V>", Is::Muts => ": Vec<&mut V>", _ => "" };
        // Few things last forever, so this is mostly wrong.
        let ty = if self.d.chance(3) { ty.replace('&', "&'static ") } else { ty.to_string() };
        let _ = writeln!(self.out, "let mut {v}{ty} = {value};");
        self.vars.push((v, is));
    }
    fn block(&mut self, depth: usize) {
        let was = self.vars.clone();
        for _ in 0..1 + self.d.below(4) {
            self.step(depth + 1);
        }
        self.vars.retain(|v| was.contains(v));
    }
    fn step(&mut self, depth: usize) {
        // Often there is nothing yet to do it with.
        for _ in 0..if self.parts { 5 } else { 1 } {
            let done = if self.parts && self.d.chance(70) { self.part_step(depth) } else { self.try_step(depth) };
            if done.is_some() {
                return;
            }
        }
    }
    /// A pattern for a list, that calls one element of it `name`.
    fn list(&mut self, name: &str, array: bool) -> String {
        let mut all: Vec<&str> = vec!["_"; 1 + self.d.below(3)];
        let i = self.d.below(all.len());
        all[i] = name;
        if array || self.d.chance(75) {
            all.insert(self.d.below(all.len() + 1), "..");
        }
        format!("[{}]", all.join(", "))
    }
    /// Two parts of a list. If they're the same, the second one changes the first while someone looks at it.
    fn lists(&mut self, v: &str, array: bool) {
        let array = array && self.d.chance(40);
        let of = if array { format!("&mut {v}") } else { "s".into() };
        let then = "let r = &*a; let n = num(r); *b = new(); still(r, n);";
        let two = [self.list("a", array), self.list("b", array)];
        let one = self.d.one(&["[a, .., b]", "[a, b, ..]", "[_, a, .., b]", "[a, m @ .., b]", "[a, .., b, _]"]);
        let rest = self.d.one(&["[_, m @ ..]", "[m @ .., _]", "[_, m @ .., _]", "[m @ .., _, _]"]);
        let _ = writeln!(self.out, "{{ let s = &mut {v}[..];");
        let _ = match self.d.below(4) {
            0 => writeln!(self.out, "if let {one} = {of} {{ {then} }}"),
            1 => writeln!(self.out, "if let {} = {of} {{ if let {rest} = {of} {{ if let Some(b) = m.{}() {{ {then} }} }} }}", two[0], self.d.one(&["first_mut", "last_mut"])),
            _ => writeln!(self.out, "if let {} = {of} {{ if let {} = {of} {{ {then} }} }}", two[0], two[1]),
        };
        self.out += "}\n";
    }
    fn part_step(&mut self, depth: usize) -> Option<()> {
        match self.d.below(29) {
            0 | 1 => {
                let p = self.open()?;
                let (is, v) = self.d.one(&[(Is::Drops, "D(&mut #)"), (Is::BoxDrops, "Box::new(D(&mut #))"), (Is::Pair, "(D(&mut #), new())")]);
                self.new(is, &v.replace('#', &p));
            }
            2 => {
                let (v, p) = (self.var(&[Is::Drops])?, self.open()?);
                let _ = writeln!(self.out, "{v} = D(&mut {p});");
            }
            3 | 4 => {
                let p = self.open()?;
                self.new(Is::Lent, &format!("(&mut {p}, new())"));
            }
            5 => self.new(Is::Boxes, "(Box::new(new()), new())"),
            6 => self.new(Is::Array, "[new(), new(), new()]"),
            7 => self.new(Is::Half, "Box::new((new(), C(5, !5)))"),
            // Only a part is given away, and the rest is still there.
            8 | 9 => {
                let (is, part) = self.d.one(&[(Is::Lent, Is::Mut), (Is::Boxes, Is::Boxed), (Is::Half, Is::Value)]);
                let v = self.var(&[is])?;
                self.new(part, &format!("{v}.0"));
            }
            10 => {
                let v = self.var(&[Is::Array])?;
                self.n += 1;
                let n = format!("v{}", self.n);
                let i = self.d.below(3);
                let all: Vec<&str> = (0..3).map(|k| if k == i { &n[..] } else { "_" }).collect();
                let _ = writeln!(self.out, "let [{}] = {v};", all.join(", "));
                self.vars.push((n, Is::Value));
            }
            11 => {
                let v = self.var(&[Is::Array])?;
                let i = self.d.below(3);
                let how = self.d.one(&["look(&#[i]);", "#[i] = new();"]).replace('#', &v);
                let _ = writeln!(self.out, "{{ let i = {i}; {how} }}");
            }
            12 => {
                let v = self.var(&[Is::Array, Is::Many])?;
                self.new(Is::Slice, &format!("&mut {v}[..]"));
            }
            13..=15 => {
                let v = self.var(&[Is::Array, Is::Many])?;
                let array = self.vars.iter().any(|x| x.0 == v && x.1 == Is::Array);
                self.lists(&v, array);
            }
            16 => {
                let (is, v) = self.d.one(&[(Is::Cells, "RefCell::new([&S, &S])"), (Is::Locked, "Mutex::new([&S, &S])"), (Is::Owned, "Own { c: Cell::new(&S), t: [1, 2] }")]);
                self.new(is, v);
            }
            17..=19 => {
                let (is, f) = self.d.one(&[(Is::Cells, "put"), (Is::Locked, "put_in"), (Is::Owned, "put_own")]);
                let (v, p) = (self.var(&[is])?, self.place()?);
                let _ = writeln!(self.out, "{f}(&{v}, &{p});");
            }
            20 => {
                let p = self.place()?;
                let from = self.d.one(&["fn(&'static V) -> &'static V", "fn(&V) -> &V"]);
                let to = self.d.one(&["fn(&V) -> &'static V", "fn(&V) -> &V", "fn(&'static V) -> &'static V"]);
                self.new(Is::Ref, &format!("{{ let f: {from} = |x| x; let g: unsafe {to} = f; unsafe {{ g(&{p}) }} }}"));
            }
            21 => {
                let p = self.place()?;
                let l = self.d.one(&["", "", "'static "]);
                let v = if self.d.chance(50) {
                    format!("{{ let l = [&{p}, &S]; unsafe {{ *(&l as *const &{l}V) }} }}")
                } else {
                    format!("{{ let mut l = &{p}; let m: *mut &V = &mut l; let c: *const &{l}V = m; unsafe {{ *c }} }}")
                };
                self.new(Is::Ref, &v);
            }
            22 => {
                let v = self.var(&[Is::Half])?;
                self.new(Is::Small, &format!("&{v}.1"));
            }
            23 | 24 => {
                let p = self.place()?;
                self.n += 1;
                let v = format!("v{}", self.n);
                let make = format!("|| look(&{p})");
                // In each other too.
                let make = if self.d.chance(25) { format!("|| {{ let mut f = None; f = Some({make}); f.unwrap()() }}") } else { make };
                let is = if self.d.chance(50) {
                    let _ = writeln!(self.out, "let mut {v} = Vec::new(); {v}.push({make});");
                    Is::DoesAll
                } else {
                    let _ = writeln!(self.out, "let mut {v} = None; {v} = Some({make});");
                    Is::DoesMaybe
                };
                self.vars.push((v, is));
            }
            25 if depth < 3 => {
                self.out += "{\n";
                self.block(depth);
                self.out += "}\nnoise();\n";
            }
            26 => {
                let v = self.var(&[Is::Drops, Is::BoxDrops, Is::Pair, Is::Boxes, Is::Lent, Is::Half])?;
                let _ = writeln!(self.out, "drop({v});");
                self.vars.retain(|x| x.0 != v);
            }
            _ => {
                let i = self.d.below(self.vars.len());
                let (v, is) = self.vars[i].clone();
                self.see(&v, is);
            }
        }
        Some(())
    }
    /// Something is made, a part of it is kept, and then it goes away or is given away.
    fn trap(&mut self) {
        let p = self.open().unwrap_or_else(|| {
            self.new(Is::Value, "new()");
            format!("v{}", self.n)
        });
        let v = match self.d.below(11) {
            0..=2 => {
                if self.d.chance(30) {
                    self.new(Is::Array, "[new(), new(), new()]");
                    return self.lists(&format!("v{}", self.n), true);
                }
                let (what, then) = ("[new(), new(), new()]", "let r = &*a; let n = num(r); *b = new(); still(r, n);");
                match self.d.below(3) {
                    // One counted from the front and one from the back, in a list of which nobody knows here how long it is.
                    0 => {
                        let (a, b) = (self.d.one(&["a", "_, a", "_, _, a"]), self.d.one(&["b", "b, _", "b, _, _"]));
                        format!("let mut c = {what}; let s = &mut c[..]; if let [{a}, ..] = s {{ if let [.., {b}] = s {{ {then} }} }}")
                    }
                    // One, and the rest that it can be in.
                    1 => {
                        let (a, m, b) = self.d.one(&[("_, a, ..", "_, m @ ..", "first"), ("_, _, a, ..", "_, m @ ..", "last"), ("a, ..", "m @ .., _", "first"), (".., a, _", "m @ .., _", "last"), (".., a", "_, m @ ..", "last")]);
                        format!("let mut c = {what}; let s = &mut c[..]; if let [{a}] = s {{ if let [{m}] = s {{ if let Some(b) = m.{b}_mut() {{ {then} }} }} }}")
                    }
                    // One that was given away, by a number that isn't known.
                    _ => {
                        let (i, a) = self.d.one(&[(0, "n, ..]"), (1, "_, n, _]"), (2, ".., n]")]);
                        let i = if self.d.chance(75) { i } else { self.d.below(3) };
                        format!("let mut c = {what}; let i = {i}; let [{a} = c; let k = num(&n); c[i] = new(); still(&n, k);")
                    }
                }
            }
            // Out of something that is dropped.
            3 | 4 => {
                let make = self.d.one(&["D(&mut #)", "Box::new(D(&mut #))", "(D(&mut #),)", "[D(&mut #)]", "Some(D(&mut #))", "(&mut #,)", "Box::new((&mut #,))", "(new(), D(&mut #))"]);
                let part = match make.as_bytes() {
                    [b'(', b'D', ..] => "c.0.0",
                    [b'(', b'n', ..] => "c.1.0",
                    [b'[', ..] => "c[0].0",
                    [b'S', ..] => "c.as_ref().unwrap().0",
                    _ => "c.0",
                };
                let end = self.d.one(&["", "drop(c);", "let e = c; drop(e);"]);
                format!("let r: &V; let n; {{ let c = {}; r = &*{part}; n = num(r); {end} }} still(r, n);", make.replace('#', &p))
            }
            // Out of a box of which a part was given away.
            5 => {
                let (a, b) = self.d.one(&[("(new(), C(5, !5))", "c.0"), ("((new(), 1), C(5, !5))", "c.0.0"), ("(Box::new(new()), C(5, !5))", "c.0")]);
                let away = self.d.one(&["drop(#);", "let n = #; look(&n);", "let n = move || look(&#); n();"]).replace('#', b);
                format!("let r; {{ let c = Box::new({a}); r = &c.1; {away} }} noise(); look(r);")
            }
            // Into something that lasts longer.
            6 => {
                let (make, put, see) = self.d.one(&[
                    ("RefCell::new([&S, &S])", "put(&c, &t)", "c.borrow()[0]"),
                    ("Mutex::new([&S, &S])", "put_in(&c, &t)", "c.lock().unwrap()[0]"),
                    ("Own { c: Cell::new(&S), t: [1, 2] }", "put_own(&c, &t)", "c.c.get()"),
                    ("std::rc::Rc::new(RefCell::new([&S, &S]))", "{ let d: std::rc::Rc<RefCell<[&V]>> = c.clone(); put(&d, &t) }", "c.borrow()[0]"),
                ]);
                format!("let c = {make}; {{ let t = new(); {put}; }} look({see});")
            }
            // Made into something that says more.
            7 | 8 => {
                let l = self.d.one(&["", "'static ", "'static "]);
                let how = match self.d.below(4) {
                    0 => format!("{{ let l = [&t, &S]; unsafe {{ *(&l as *const &{l}V) }} }}"),
                    1 => format!("{{ let mut l = &t; let m: *mut &V = &mut l; let c: *const &{l}V = m; unsafe {{ *c }} }}"),
                    2 => format!("{{ let l = [&t, &S]; let s: &[&{l}V] = &l; s[0] }}"),
                    _ => {
                        let from = self.d.one(&["fn(&'static V) -> &'static V", "fn(&V) -> &V"]);
                        format!("{{ let f: {from} = |x| x; let g: unsafe fn(&V) -> &{l}V = f; unsafe {{ g(&t) }} }}")
                    }
                };
                format!("let r: &V; {{ let t = new(); r = {how}; }} look(r);")
            }
            // What was given away changes, by way of where it was.
            _ => {
                let i = self.d.below(3);
                let (make, away, write) = self.d.one(&[
                    ("(&mut #, 1)", "let n = c.0;", "*c.0 = new();"),
                    ("(&mut #, 1)", "let (n, _) = c;", "*c.0 = new();"),
                    ("(&mut #, 1)", "let n; if coin() { n = c.0; } else { n = &mut o; }", "*c.0 = new();"),
                    ("((&mut #, 1), 1)", "let n = c.0; let n = n.0;", "*c.0.0 = new();"),
                    ("(Box::new(new()), 1)", "let n = c.0;", "*c.0 = new();"),
                    ("Box::new((&mut #, 1))", "let n = c.0;", "*c.0 = new();"),
                    ("[new(), new(), new()]", "let [n, _, _] = c;", "c[i] = new();"),
                    ("[new(), new(), new()]", "let [.., n] = c;", "c[i] = new();"),
                    ("[new(), new(), new()]", "let [_, n, _] = c;", "let [_, .., x] = &mut c; *x = new();"),
                    ("[Box::new(new()), Box::new(new())]", "let [n, _] = c;", "let [m @ .., _] = &mut c; *m[0] = new();"),
                ]);
                format!("let mut o = new(); let i = {i}; let mut c = {}; {away} let k = num(&n); {write} still(&n, k);", make.replace('#', &p))
            }
        };
        let _ = writeln!(self.out, "{{ {v} }}");
    }
    /// Look at all that can be gone without this.
    fn see(&mut self, v: &str, is: Is) {
        let _ = match is {
            Is::Cells => writeln!(self.out, "look({v}.borrow()[0]);"),
            Is::Locked => writeln!(self.out, "look({v}.lock().unwrap()[0]);"),
            Is::Owned => writeln!(self.out, "look({v}.c.get());"),
            Is::DoesAll => writeln!(self.out, "for f in &{v} {{ f(); }}"),
            Is::DoesMaybe => writeln!(self.out, "if let Some(f) = &{v} {{ f(); }}"),
            Is::Ref | Is::Refs | Is::Maybe | Is::Muts | Is::Mut | Is::Small => writeln!(self.out, "look(&{v});"),
            _ => Ok(()),
        };
    }
    fn try_step(&mut self, depth: usize) -> Option<()> {
        match self.d.below(31) {
            0 | 1 => self.new(Is::Value, "new()"),
            2 => self.new(Is::Boxed, "Box::new(new())"),
            3 => self.new(Is::Fields, "P { a: new(), b: new() }"),
            4 => self.new(Is::Many, "vec![new(), new()]"),
            5 | 6 => {
                let p = self.place()?;
                self.new(Is::Ref, &format!("&{p}"));
            }
            7 => {
                let p = self.open()?;
                self.new(Is::Mut, &format!("&mut {p}"));
            }
            8 | 9 => {
                let (r, p) = (self.var(&[Is::Ref])?, self.place()?);
                let _ = writeln!(self.out, "{r} = &{p};");
            }
            10 => {
                let p = self.open()?;
                let _ = writeln!(self.out, "{p} = new();");
            }
            11 => {
                let v = self.var(&[Is::Value, Is::Boxed, Is::Fields, Is::Many])?;
                let _ = writeln!(self.out, "drop({v});");
                self.vars.retain(|x| x.0 != v);
            }
            12 => {
                let v = self.var(&[Is::Many])?;
                let what = self.d.one(&["push(new())", "clear()", "insert(0, new())", "truncate(1)", "reserve(100)"]);
                let _ = writeln!(self.out, "{v}.{what};");
                if what.starts_with('c') || what.starts_with('t') {
                    let _ = writeln!(self.out, "{v}.push(new()); {v}.push(new());");
                }
            }
            13 => {
                let p = self.place()?;
                self.new(Is::Refs, &format!("vec![&{p}]"));
            }
            14 => {
                let (v, p) = (self.var(&[Is::Refs])?, self.place()?);
                let _ = writeln!(self.out, "{v}.push(&{p});");
            }
            15 => {
                let p = self.place()?;
                self.new(Is::Maybe, &format!("Some(&{p})"));
            }
            16 => {
                let (v, p) = (self.var(&[Is::Maybe])?, self.place()?);
                let _ = writeln!(self.out, "{v} = {};", if self.d.chance(30) { "None".into() } else { format!("Some(&{p})") });
            }
            17 if depth < 3 => {
                self.out += "{\n";
                self.block(depth);
                self.out += "}\n";
            }
            18 if depth < 3 => {
                self.out += "if coin() {\n";
                self.block(depth);
                self.out += "} else {\n";
                self.block(depth);
                self.out += "}\n";
            }
            19 if depth < 3 => {
                self.out += "for _ in 0..3 {\n";
                self.block(depth);
                if self.d.chance(40) {
                    let how = self.d.one(&["break", "continue"]);
                    let _ = writeln!(self.out, "if coin() {{ {how}; }}");
                    self.block(depth);
                }
                self.out += "}\n";
            }
            20 => {
                let p = self.place()?;
                let how = self.d.one(&["", "", "move "]);
                self.new(Is::Does, &format!("{how}|| look(&{p})"));
            }
            21 => {
                let p = self.open()?;
                self.new(Is::Does, &format!("|| {{ {p} = new(); }}"));
            }
            22 => {
                let (v, p) = (self.var(&[Is::Refs])?, self.place()?);
                self.new(Is::Does, &format!("|| {{ {v}.push(&{p}); }}"));
            }
            23 | 24 => {
                let c = self.var(&[Is::Does])?;
                let _ = writeln!(self.out, "{c}();");
            }
            25 => {
                let (a, b) = (self.open()?, self.open()?);
                let _ = writeln!(self.out, "std::mem::swap(&mut {a}, &mut {b});");
            }
            26 => {
                let (v, p) = (self.var(&[Is::Many])?, self.d.below(2));
                let what = self.d.one(&["iter().next().unwrap()", "first().unwrap()", "iter().rev().next().unwrap()", "get(0).unwrap()"]);
                let _ = p;
                self.new(Is::Ref, &format!("{v}.{what}"));
            }
            27 => {
                let p = self.open()?;
                self.new(Is::Muts, &format!("vec![&mut {p}]"));
            }
            28 => {
                let (v, p) = (self.var(&[Is::Muts])?, self.open()?);
                let _ = writeln!(self.out, "{v}.push(&mut {p});");
            }
            29 => {
                let v = self.var(&[Is::Value, Is::Many, Is::Boxed])?;
                let is = self.vars.iter().find(|x| x.0 == v)?.1;
                self.vars.retain(|x| x.0 != v);
                self.new(is, &v);
            }
            _ => {
                let v = self.var(&[Is::Value, Is::Ref, Is::Refs, Is::Maybe, Is::Muts, Is::Mut])?;
                let _ = writeln!(self.out, "look(&{v});");
            }
        }
        Some(())
    }
}
fn body(d: &mut Dice, parts: bool, trap: bool) -> String {
    let mut r = Row { d, vars: vec![], n: 0, out: String::new(), parts };
    r.new(Is::Value, "new()");
    let k = r.d.one(&[Is::Boxed, Is::Fields, Is::Many]);
    r.new(k, match k { Is::Boxed => "Box::new(new())", Is::Fields => "P { a: new(), b: new() }", _ => "vec![new(), new()]" });
    r.new(Is::Ref, "&S");
    if parts {
        let (is, v) = r.d.one(&[(Is::Lent, "(&mut v1, new())"), (Is::Drops, "D(&mut v1)"), (Is::Boxes, "(Box::new(new()), new())"), (Is::Array, "[new(), new(), new()]"), (Is::Half, "Box::new((new(), C(5, !5)))")]);
        r.new(is, v);
    }
    for _ in 0..if trap { r.d.below(4) } else { 4 + r.d.below(12) } {
        r.step(0);
    }
    if trap {
        r.trap();
    }
    // What is still there is looked at once more.
    for (v, is) in r.vars.clone() {
        if r.d.chance(60) {
            r.see(&v, is);
        }
    }
    format!("pub fn run() {{\n{}}}\n", r.out)
}

// ---- All of it ----

const KINDS: [&str; 5] = ["hand_on", "keep", "body", "parts", "trap"];
struct Program {
    seed: u64,
    kind: usize,
    text: String,
    /// The one that has to be right if this is.
    filled: Option<String>,
}
fn make(seed: u64) -> Program {
    let d = &mut Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    (0..8).for_each(|_| { d.next(); });
    let kind = d.one(&[0, 0, 1, 2, 3, 3, 4, 4]);
    let (text, filled) = match kind {
        0 => (hand_on(d), None),
        1 => keep(d),
        _ => (body(d, kind >= 3, kind == 4), None),
    };
    Program { seed, kind, text, filled }
}
/// Which of these the compiler accepts, and the first thing that it says about each of the others. With `out`, they become a program.
fn accepted(frde: &str, dir: &str, all: &[&str], out: bool) -> Result<(Vec<bool>, HashMap<usize, String>), String> {
    let mut fine = vec![true; all.len()];
    let mut said = HashMap::new();
    // One kind of mistake can hide the next.
    for _ in 0..40 {
        let mut text = START.to_string();
        let mut lines = vec![];
        for (n, t) in all.iter().enumerate().filter(|(n, _)| fine[*n]) {
            let from = text.matches('\n').count() + 1;
            let _ = write!(text, "mod m{n} {{ use super::*;\n{t}}}\n");
            lines.push((from, n));
        }
        let _ = write!(text, "static ALL: &[(usize, fn())] = &[{}];", lines.iter().map(|(_, n)| format!("({n}, m{n}::run)")).collect::<Vec<_>>().join(", "));
        text += END;
        let last = text.matches('\n').count();
        let (source, program) = (format!("{dir}/all.rs"), format!("{dir}/all"));
        std::fs::write(&source, &text).map_err(|e| e.to_string())?;
        let mut c = Command::new(frde);
        c.env("FRDE_ERRORS", "100000").env("FRDE_THREADS", "2").arg(format!("all={source}"));
        if out {
            c.arg("-o").arg(&program);
        }
        let end = c.output().map_err(|e| e.to_string())?;
        if end.status.success() {
            return Ok((fine, said));
        }
        let err = String::from_utf8_lossy(&end.stderr).to_string();
        let mut what = "";
        let mut any = false;
        for l in err.lines() {
            if let Some(w) = l.strip_prefix("error: ") {
                what = w;
            } else if let Some(at) = l.strip_prefix(&format!("  --> {source}:")) {
                let line: usize = at.split(':').next().unwrap().parse().unwrap();
                let i = lines.partition_point(|x| x.0 <= line);
                if i == 0 || line >= last {
                    return Err(format!("{what} at line {line}"));
                }
                let n = lines[i - 1].1;
                any |= std::mem::replace(&mut fine[n], false);
                said.entry(n).or_insert_with(|| what.to_string());
            }
        }
        if !any {
            return Err(format!("it stops, and doesn't say where:\n{}", err.lines().take(20).collect::<Vec<_>>().join("\n")));
        }
    }
    Err("there is always one more mistake".into())
}
/// Those that look at something that is gone.
fn hits(program: &str) -> Vec<usize> {
    let mut out = vec![];
    let mut from = 0;
    loop {
        let end = Command::new(program).arg(from.to_string()).output().unwrap();
        let text = String::from_utf8_lossy(&end.stdout).to_string();
        out.extend(text.lines().filter_map(|l| l.strip_prefix("hit ")?.parse::<usize>().ok()));
        if end.status.success() {
            return out;
        }
        // It crashed in this one.
        let Some(n) = text.lines().rev().find_map(|l| l.strip_prefix("at ")?.parse::<usize>().ok()) else { return out };
        out.push(n);
        from = n + 1;
    }
}
fn main() {
    let arg: Vec<String> = std::env::args().collect();
    let number = |n: usize, or: u64| arg.get(n).map_or(or, |a| a.parse().unwrap());
    let (frde, dir, many, first) = (&arg[1], &arg[2], number(3, 2000), number(4, 1));
    if arg.get(5).is_some() {
        let p = make(first);
        return println!("{START}{}\n{}fn main() {{ run(); if BAD.load(SeqCst) {{ println!(\"hit\") }} }}", p.text, p.filled.map_or(String::new(), |f| format!("/* with the types filled in:\n{f}*/\n")));
    }
    std::fs::create_dir_all(dir).unwrap();
    let mut bad = 0;
    let mut count = [[0; 3]; KINDS.len()];
    let mut why: HashMap<String, (usize, u64)> = HashMap::new();
    let mut at = first;
    while at < first + many {
        let all: Vec<Program> = (at..(at + 400).min(first + many)).map(make).collect();
        at += all.len() as u64;
        let texts: Vec<&str> = all.iter().map(|p| &p.text[..]).collect();
        let (fine, said) = match accepted(frde, dir, &texts, true) {
            Ok(x) => x,
            Err(why) => {
                println!("seeds from {}: {why}", all[0].seed);
                bad += 1;
                continue;
            }
        };
        for (p, f) in all.iter().zip(&fine) {
            count[p.kind][0] += 1;
            count[p.kind][1] += *f as usize;
            // To compare two compilers.
            if *f && std::env::var("FINE").is_ok() {
                println!("fine {}", p.seed);
            }
        }
        for (n, w) in said {
            why.entry(w.split(" at /").next().unwrap().split('`').step_by(2).collect::<Vec<_>>().join("..")).or_insert((0, all[n].seed)).0 += 1;
        }
        for n in hits(&format!("{dir}/all")) {
            println!("seed {} is accepted, and looks at what is gone:\n{}", all[n].seed, all[n].text);
            bad += 1;
        }
        let of: Vec<&Program> = all.iter().zip(&fine).filter(|(p, f)| **f && p.filled.is_some()).map(|x| x.0).collect();
        let texts: Vec<&str> = of.iter().map(|p| &p.filled.as_ref().unwrap()[..]).collect();
        match accepted(frde, dir, &texts, false) {
            Ok((fine, said)) => for (n, p) in of.iter().enumerate() {
                count[p.kind][2] += 1;
                if !fine[n] {
                    println!("seed {} is accepted for any type, and not for this one: {}\n{}\n{}", p.seed, said[&n], p.text, texts[n]);
                    bad += 1;
                }
            },
            Err(why) => {
                println!("seeds from {}, filled in: {why}", all[0].seed);
                bad += 1;
            }
        }
    }
    if std::env::var("WHY").is_ok() {
        let mut all: Vec<_> = why.into_iter().collect();
        all.sort_by_key(|x| std::cmp::Reverse(x.1.0));
        all.iter().take(40).for_each(|(w, (n, seed))| println!("{n:6} {w} (seed {seed})"));
    }
    for (k, [n, fine, filled]) in KINDS.iter().zip(count) {
        println!("{k}: {n} programs, {fine} accepted, {filled} with the types filled in");
        // One that looks at nothing finds nothing. But most traps are wrong.
        if *k != "trap" && many >= 1000 && fine * 20 < n {
            println!("{k}: too few of them are accepted to say something");
            bad += 1;
        }
    }
    println!("{many} seeds from {first}, {bad} bad");
    std::process::exit((bad > 0) as i32);
}
