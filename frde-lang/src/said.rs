//! What is said of numbers beyond their type: which field one was in, or between what it always is.
//!
//! A field of a struct, a variant or a tuple that is a whole number gets a name here if only code that names the field can
//! write it. Then what is put there anywhere in the program is all that can ever be read from it.
//!
//! What else could write it is looked for: whoever has the address of just this number, whoever makes something of one
//! type look like another, whoever isn't compiled with it, and types with a form that others know too, such as devices.
//! Such a field can be anything.
//! Memory can be zero at first, so everything can be that.
//!
//! Every way in which memory gets another type comes here: `looks_like`, `leaves` and `is_a` for a cast, `loses_size`,
//! `becomes` for `transmute`, `overlaps` for a union, `foreign`, and `any` for bytes that are written over it.
use crate::{defs::*, ir::{Of, T}, opt::Span as Reach, layout::*, lower::sig_of, mono::{Inst, methods}, ty::*, util::*};
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Said {
    Between(i64, i64),
    /// Of this type, this variant and this field.
    Field(Ty, u32, u32),
}
static ALL: Table<Said> = Table::new();
static IDS: Memo<Said, u32> = Memo::new();
/// Those that can be anything.
static OPEN: Mutex<Option<Set<u32>>> = Mutex::new(None);
/// What was put there by what ran while compiling.
static RAN: Mutex<Option<Map<u32, Reach>>> = Mutex::new(None);
/// Which types got behind a `dyn`, and whether that one can be anything. Then they can be too, also those that come later.
static BEHIND: Mutex<Option<Map<Ty, Behind>>> = Mutex::new(None);
#[derive(Default)]
struct Behind {
    all: Vec<Ty>,
    open: bool,
}

fn of(s: Said) -> Of {
    // 0 says nothing.
    Of::new(IDS.or(s, || ALL.add(s)) + 1)
}
fn between(lo: i64, hi: i64) -> Of {
    of(Said::Between(lo, hi))
}
fn number(t: Ty) -> bool {
    matches!(*t, Kind::Int(i) if i.size() < 16)
}
/// Whether someone outside of the program can know how it's laid out, or its parts lie on top of each other.
fn fixed(a: u32) -> bool {
    let it = adt(a);
    // What is in a cell can be written by whoever sees it, without a word.
    it.lang.is_some_and(|l| l.str() == "unsafe_cell") || it.shape == Shape::Union || it.repr.c || it.repr.packed || it.repr.transparent
}
/// The name of a number in a field, if that's what it is.
pub fn field(parent: Ty, v: u32, i: u32, t: Ty) -> Of {
    if !number(t) {
        return Of::NO;
    }
    match *parent {
        Kind::Adt(a, _) if fixed(a) => Of::NO,
        // How many of something are in memory.
        Kind::Adt(a, l) if adt(a).variants[v as usize].fields[i as usize].count && layout(l[0]).size > 0 => most(layout(l[0]).size),
        Kind::Adt(..) | Kind::Tuple(_) | Kind::Closure(..) => of(Said::Field(parent, v, i)),
        _ => Of::NO,
    }
}
/// How long a list of these can be at most. All of it is in memory, and addresses have 47 bits.
pub fn length(t: Ty) -> Of {
    let size = match *t {
        Kind::Str => 1,
        Kind::Slice(e) => layout(e).size,
        _ => 0,
    };
    if size == 0 { Of::NO } else { most(size) }
}
fn most(size: u64) -> Of {
    between(0, ((1u64 << 47) / size) as i64)
}
/// What is said of the part of a value that is at this place in it, by its type alone.
pub fn part(t: Ty, at: u64) -> Of {
    match *t {
        Kind::Bool => between(0, 1),
        Kind::Char => between(0, 0x10ffff),
        Kind::Ref(_, u) if at == 8 => length(u),
        Kind::Adt(..) | Kind::Tuple(_) | Kind::Closure(..) => {
            let l = layout(t);
            if let Tag::Number { at: o, .. } = l.tag {
                let Kind::Adt(a, _) = *t else { return Of::NO };
                let n = numbers(a);
                let (lo, hi) = (n.iter().min().copied().unwrap_or(0), n.iter().max().copied().unwrap_or(0));
                return if o == at && lo >= 0 && hi < 128 { between(lo as i64, hi as i64) } else { Of::NO };
            }
            if l.at.len() != 1 || matches!(*t, Kind::Adt(a, _) if adt(a).shape == Shape::Union) {
                return Of::NO;
            }
            for (i, (f, o)) in fields_of(t, 0).into_iter().zip(&l.at[0]).enumerate() {
                if at >= *o && at < o + layout(f).size {
                    return if number(f) { field(t, 0, i as u32, f) } else { part(f, at - o) };
                }
            }
            Of::NO
        }
        _ => Of::NO,
    }
}
/// The address of just this number is known to someone, who can write anything there.
pub fn open(o: Of) {
    if o != Of::NO {
        OPEN.lock().unwrap().get_or_insert_default().insert(o.n());
    }
}
/// All numbers with a name in a value of this type, and behind the addresses in it.
fn names(t: Ty, seen: &mut Set<Ty>, to: &mut Set<u32>) {
    if !seen.insert(t) {
        return;
    }
    match *t {
        Kind::Array(e, _) | Kind::Slice(e) | Kind::Ref(_, e) | Kind::Ptr(_, e) => names(e, seen, to),
        Kind::Adt(..) | Kind::Tuple(_) | Kind::Closure(..) => {
            for v in 0..layout(t).at.len() as u32 {
                for (i, f) in fields_of(t, v).into_iter().enumerate() {
                    let o = field(t, v, i as u32, f);
                    if o != Of::NO { drop(to.insert(o.n())) } else { names(f, seen, to) }
                }
            }
            if let Kind::Closure(c, args) = *t {
                called(sig_of(Inst::Plain(c, args)), seen, to);
            }
        }
        Kind::Dyn(_) => {
            let all = {
                let mut l = BEHIND.lock().unwrap();
                let it = l.get_or_insert_default().entry(t).or_default();
                it.open = true;
                it.all.clone()
            };
            all.into_iter().for_each(|t| names(t, seen, to));
            // Its functions can now be taken for those of another one.
            methods(t).iter().for_each(|(f, args)| called(sig_of(Inst::Fn(*f, args)), seen, to));
        }
        Kind::Fn(_, all, ret) => called((all.to_vec(), ret), seen, to),
        Kind::FnDef(f, args) => called(sig_of(Inst::Fn(f, args)), seen, to),
        k => nothing_in(k),
    }
}
/// What a function is given and what it returns: who has its address can take it for one with other types.
fn called((all, ret): (Vec<Ty>, Ty), seen: &mut Set<Ty>, to: &mut Set<u32>) {
    all.into_iter().chain([ret]).for_each(|t| names(t, seen, to));
}
/// Every kind of type is named somewhere here, so that a new one can't be forgotten: these have no fields in them, or
/// nobody knows them.
fn nothing_in(k: Kind) {
    match k {
        Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Str | Kind::Never | Kind::Const(_) | Kind::Error => {}
        Kind::Ref(..) | Kind::Ptr(..) | Kind::Slice(_) | Kind::Array(..) | Kind::Tuple(_) | Kind::Adt(..) | Kind::Fn(..) | Kind::FnDef(..) | Kind::Dyn(_) | Kind::Closure(..) => unreachable!("this has something in it"),
        Kind::Param(..) | Kind::Proj(..) | Kind::Opaque(..) | Kind::Infer(_) | Kind::At(_) | Kind::In(..) => unreachable!("by now it's known what this is"),
    }
}
/// What matters of how a type looks: where in it is a number with a name, an address, or something that can look in
/// more than one way. Types that are the same in this can be taken for each other.
#[derive(PartialEq, Eq, Hash)]
enum Look {
    Number(u32),
    To(Ty),
    Whole(Ty),
}
fn looks(t: Ty, at: u64, to: &mut Set<(u64, Look)>) {
    match *t {
        Kind::Ref(_, u) | Kind::Ptr(_, u) => drop(to.insert((at, Look::To(u)))),
        Kind::Array(..) | Kind::Slice(_) | Kind::Fn(..) | Kind::FnDef(..) | Kind::Dyn(_) => drop(to.insert((at, Look::Whole(t)))),
        Kind::Adt(a, _) if adt(a).variants.len() > 1 => drop(to.insert((at, Look::Whole(t)))),
        Kind::Adt(..) | Kind::Tuple(_) | Kind::Closure(..) => {
            for (i, (f, o)) in layout(t).at.first().into_iter().flat_map(|l| fields_of(t, 0).into_iter().zip(l)).enumerate() {
                let n = field(t, 0, i as u32, f);
                if n != Of::NO { drop(to.insert((at + o, Look::Number(n.n())))) } else { looks(f, at + o, to) }
            }
        }
        k => nothing_in(k),
    }
}
/// Whether nobody says what memory of this type is: a single byte, or nothing.
fn bytes(t: Ty) -> bool {
    match *t {
        Kind::Dyn(_) | Kind::Str | Kind::Fn(..) => true,
        Kind::Slice(e) => layout(e).size <= 1,
        _ => layout(t).size <= 1,
    }
}
/// The same memory is looked at as two types from here on.
pub fn looks_like(a: Ty, b: Ty, at: Span) {
    // An address of one is one of many too.
    let one = |mut t: Ty| {
        while let Kind::Array(e, _) | Kind::Slice(e) = *t {
            t = e;
        }
        t
    };
    let (p, q) = (one(a), one(b));
    if p == q {
        return;
    }
    if bytes(a) || bytes(b) {
        leaves(p, at);
        return is_a(q, at);
    }
    let (mut x, mut y) = (Set::default(), Set::default());
    looks(p, 0, &mut x);
    looks(q, 0, &mut y);
    if x != y || layout(p).size != layout(q).size {
        becomes(p, q);
    }
}
/// An address of the one becomes one of the other, which doesn't say how large its last field is. That stays the same
/// memory with the same types in it, but the numbers before it are fields of another type now.
pub fn loses_size(a: Ty, b: Ty) {
    static DONE: Mutex<Option<Set<(Ty, Ty)>>> = Mutex::new(None);
    if a == b || !DONE.lock().unwrap().get_or_insert_default().insert((a, b)) {
        return;
    }
    match (*a, *b) {
        (Kind::Ref(_, a) | Kind::Ptr(_, a), Kind::Ref(_, b) | Kind::Ptr(_, b)) => loses_size(a, b),
        // This is all that changes: the last field, which has the same in it.
        (_, Kind::Dyn(_)) => {
            let open = {
                let mut l = BEHIND.lock().unwrap();
                let it = l.get_or_insert_default().entry(b).or_default();
                it.all.push(a);
                it.open
            };
            if open { any(a) }
        }
        (Kind::Array(e, _), Kind::Slice(f)) if e == f => {}
        (Kind::Adt(x, _), Kind::Adt(y, _)) if x == y => {
            for v in 0..adt(x).variants.len() as u32 {
                for (i, (p, q)) in fields_of(a, v).into_iter().zip(fields_of(b, v)).enumerate() {
                    let i = i as u32;
                    open(field(a, v, i, p));
                    open(field(b, v, i, q));
                    loses_size(p, q);
                }
            }
        }
        _ => becomes(a, b),
    }
}
/// A value of one type is taken for one of the other, with everything behind it.
pub fn becomes(a: Ty, b: Ty) {
    if a != b {
        any(a);
        any(b);
    }
}
/// The parts of a union lie on top of each other, so what is put in one is read from another.
pub fn overlaps(t: Ty) {
    if matches!(*t, Kind::Adt(a, _) if adt(a).shape == Shape::Union) && fields_of(t, 0).into_iter().filter(|f| layout(*f).size > 0).count() > 1 {
        any(t);
    }
}
/// An address of this type, or of this function, is taken for a number or for one of bytes. From there it can become one of anything.
pub fn leaves(t: Ty, at: Span) {
    is_a(t, at)
}
/// Someone else gets or gives these, who can read and write what they like, also behind the addresses in them.
pub fn foreign(all: &[Ty], ret: Ty) {
    all.iter().chain([&ret]).for_each(|t| any(*t));
}
/// Bytes, or an address that was a number, are taken for this type. Whoever does that knows what is there, and we don't.
/// Only the standard library is believed that it's a place for a new one, except for `cast`, which others call.
pub fn is_a(t: Ty, at: Span) {
    if !in_library(at) || at.place().0.ends_with("/ptr.frde") {
        any(t)
    }
}
/// The same for an address that is this very number. Where the library takes 0, or one that is only as far from it as it
/// has to be, nothing is there. Others can go on from it to something that is.
pub fn is_at(t: Ty, n: i64, at: Span) {
    if !in_library(at) || n != 0 && n != layout(t).align as i64 {
        is_a(t, at)
    }
}
/// What is in this type, and behind the addresses in it, comes from somewhere else.
pub fn any(t: Ty) {
    static DONE: Mutex<Option<Set<Ty>>> = Mutex::new(None);
    if !DONE.lock().unwrap().get_or_insert_default().insert(t) {
        return;
    }
    let mut p = Set::default();
    names(t, &mut Set::default(), &mut p);
    OPEN.lock().unwrap().get_or_insert_default().extend(p);
}
/// Something that ran while compiling put this there.
pub fn ran(o: Of, n: i64, t: T) {
    let s = Reach::one(n, t);
    RAN.lock().unwrap().get_or_insert_default().entry(o.n()).and_modify(|x| *x = x.join(s)).or_insert(s);
}
pub fn always(o: Of) -> Option<Reach> {
    match *ALL.get(o.n() - 1) {
        Said::Between(lo, hi) => Some(Reach { u: (lo as u64, hi as u64), s: (lo, hi), slow: false }),
        Said::Field(..) => None,
    }
}
/// What was there before the program starts, or `None` if it can be anything.
pub fn before(o: Of) -> Option<Reach> {
    if OPEN.lock().unwrap().as_ref().is_some_and(|l| l.contains(&o.n())) {
        return None;
    }
    // Memory that nobody has written yet is often zero.
    let zero = Reach { u: (0, 0), s: (0, 0), slow: false };
    Some(RAN.lock().unwrap().as_ref().and_then(|l| l.get(&o.n()).copied()).map_or(zero, |s| s.join(zero)))
}
/// How many names there are.
pub fn said() -> u32 {
    ALL.len()
}
/// What it stands for: between two numbers, or a field of a type.
pub fn stands_for(o: Of) -> Result<(i64, i64), (Ty, u32, u32)> {
    match *ALL.get(o.n() - 1) {
        Said::Between(lo, hi) => Ok((lo, hi)),
        Said::Field(t, v, i) => Err((t, v, i)),
    }
}
pub fn name(o: Of) -> String {
    match *ALL.get(o.n() - 1) {
        Said::Between(lo, hi) => format!("{lo} to {hi}"),
        Said::Field(t, v, i) => match *t {
            Kind::Adt(a, _) => {
                let it = &adt(a).variants[v as usize];
                let f = it.fields.get(i as usize).map_or(i.to_string(), |f| f.name.str().to_string());
                if adt(a).shape == Shape::Enum { format!("{t}::{}.{f}", it.name.sym.str()) } else { format!("{t}.{f}") }
            }
            _ => format!("{t}.{i}"),
        },
    }
}
