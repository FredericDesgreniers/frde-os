//! Where everything in a value is, and how small values travel in registers.
use crate::{defs::*, infer::CLOSURES, mono::*, ty::*, util::*};

/// What a register holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum T {
    I8,
    I16,
    I32,
    I64,
    F32,
    F64,
    /// Nothing at all.
    No,
}
impl T {
    pub fn size(self) -> u64 {
        match self {
            T::I8 => 1,
            T::I16 => 2,
            T::I32 | T::F32 => 4,
            T::I64 | T::F64 => 8,
            T::No => 0,
        }
    }
    pub fn int(size: u64) -> T {
        match size {
            1 => T::I8,
            2 => T::I16,
            4 => T::I32,
            8 => T::I64,
            _ => T::No,
        }
    }
    pub fn is_float(self) -> bool {
        matches!(self, T::F32 | T::F64)
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape_ {
    Nothing,
    One(T),
    /// With the place of the second one.
    Two(T, T, u64),
    Memory,
}
/// Bits that no value has, so that something else can be told by them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Gap {
    pub at: u64,
    pub t: T,
    /// The first and the last that a value can have. They can go around the end.
    pub lo: u64,
    pub hi: u64,
}
impl Gap {
    fn mask(t: T) -> u64 {
        if t.size() == 8 { !0 } else { (1 << (t.size() * 8)) - 1 }
    }
    fn room(&self) -> u64 {
        let used = self.hi.wrapping_sub(self.lo) & Gap::mask(self.t);
        Gap::mask(self.t) - used
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tag {
    /// There is only this one.
    Only(u32),
    /// A number for each variant, at this place.
    Number { at: u64, t: T },
    /// Numbers from `first` on, less `from`, are the variants. Anything else is `main`.
    Gap { at: u64, t: T, main: u32, from: u32, to: u32, first: u64 },
}
#[derive(Clone, Debug)]
pub struct Layout {
    pub size: u64,
    pub align: u64,
    pub shape: Shape_,
    /// Where the fields of each variant are.
    pub at: Vec<Vec<u64>>,
    pub tag: Tag,
    pub gap: Option<Gap>,
    /// No value of it can exist.
    pub never: bool,
    /// Which of the first bytes can mean something. The others are only between fields.
    pub used: u128,
    /// The few numbers that it's made of, if it's in memory but goes to a function as those.
    pub few: Vec<(u64, T)>,
}
pub type La = &'static Layout;

fn up(n: u64, a: u64) -> u64 {
    n.next_multiple_of(a.max(1))
}
static ALL: Memo<Ty, La> = Memo::new();
pub fn layout(t: Ty) -> La {
    if let Some(l) = ALL.get(&t) {
        return l;
    }
    let mut l = make(t);
    l.used = used(t, &l);
    l.few = few(t, &l).unwrap_or_default();
    ALL.put(t, keep(l))
}
const MOST_PARTS: usize = 3;
fn few(t: Ty, l: &Layout) -> Option<Vec<(u64, T)>> {
    let fine = match *t {
        Kind::Adt(a, _) => adt(a).shape != Shape::Union,
        Kind::Tuple(_) | Kind::Closure(..) => true,
        _ => false,
    };
    if l.shape != Shape_::Memory || l.size > 8 * MOST_PARTS as u64 || l.never || !fine {
        return None;
    }
    let mut all: Vec<(u64, T)> = vec![];
    if let Tag::Number { at, t } | Tag::Gap { at, t, .. } = l.tag {
        all.push((at, t));
    }
    for v in 0..l.at.len() {
        for (f, o) in fields_of(t, v as u32).into_iter().zip(&l.at[v]) {
            let f = layout(f);
            let parts = match f.shape {
                Shape_::Nothing => vec![],
                Shape_::One(t) => vec![(0, t)],
                Shape_::Two(t, u, p) => vec![(0, t), (p, u)],
                Shape_::Memory if f.few.is_empty() => return None,
                Shape_::Memory => f.few.clone(),
            };
            for (p, t) in parts {
                let (at, end) = (o + p, o + p + t.size());
                match all.iter_mut().find(|x| x.0 < end && at < x.0 + x.1.size()) {
                    None => all.push((at, t)),
                    Some(x) if x.0 == at && x.1.size() == t.size() => if x.1 != t { x.1 = T::int(t.size()) },
                    _ => return None,
                }
            }
        }
    }
    all.sort_by_key(|x| x.0);
    (all.len() <= MOST_PARTS).then_some(all)
}
fn bytes(n: u64) -> u128 {
    if n >= 128 { !0 } else { (1 << n) - 1 }
}
fn used(t: Ty, l: &Layout) -> u128 {
    let whole = bytes(l.size);
    if l.size > 128 || l.shape == Shape_::Nothing {
        return whole;
    }
    match *t {
        Kind::Adt(a, _) if adt(a).shape == Shape::Union => return whole,
        Kind::Adt(..) | Kind::Tuple(_) | Kind::Closure(..) => {}
        Kind::Array(e, n) => {
            let (Kind::Const(n), e) = (*n, layout(e)) else { return whole };
            return (0..n as u64).fold(0, |u, i| u | e.used << (i * e.size));
        }
        _ => return whole,
    }
    let mut u = 0;
    if let Tag::Number { at, t } | Tag::Gap { at, t, .. } = l.tag {
        u |= bytes(t.size()) << at;
    }
    for v in 0..l.at.len() {
        for (f, o) in fields_of(t, v as u32).into_iter().zip(&l.at[v]) {
            let f = layout(f);
            if f.size > 0 {
                u |= f.used << o;
            }
        }
    }
    u & whole
}
/// Whether how large it is can only be seen from a pointer to it, and what comes along for that.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tail {
    None,
    /// How many of this type there are.
    Count(Ty),
    Table,
}
pub fn tail(t: Ty) -> Tail {
    match *t {
        Kind::Str => Tail::Count(Ty::int(Int::U8)),
        Kind::Slice(e) => Tail::Count(e),
        Kind::Dyn(_) => Tail::Table,
        Kind::Adt(a, args) if adt(a).shape == Shape::Struct && !args.is_empty() => match field_types(a)[0].last() {
            Some(f) => tail(put(*f, args)),
            None => Tail::None,
        },
        Kind::Tuple(l) => l.last().map_or(Tail::None, |t| tail(*t)),
        _ => Tail::None,
    }
}
fn one(t: T, gap: Option<(u64, u64)>) -> Layout {
    let size = t.size();
    Layout { size, align: size, shape: Shape_::One(t), at: vec![], tag: Tag::Only(0), gap: gap.map(|(lo, hi)| Gap { at: 0, t, lo, hi }), never: false, used: 0, few: vec![] }
}
fn pointer(to: Ty, never_null: bool) -> Layout {
    let gap = never_null.then_some(Gap { at: 0, t: T::I64, lo: 1, hi: !0 });
    match tail(to) {
        Tail::None => Layout { gap, ..one(T::I64, None) },
        _ => Layout { size: 16, align: 8, shape: Shape_::Two(T::I64, T::I64, 8), at: vec![vec![0, 8]], tag: Tag::Only(0), gap, never: false, used: 0, few: vec![] },
    }
}
pub fn holds(c: u32, args: Tys) -> Vec<Ty> {
    CLOSURES.get(c).holds.get().unwrap().iter().map(|t| put(*t, args)).collect()
}
/// The types of the fields of a variant, or of anything else that has fields.
pub fn fields_of(t: Ty, v: u32) -> Vec<Ty> {
    match *t {
        Kind::Tuple(l) => l.to_vec(),
        Kind::Closure(c, args) => holds(c, args),
        Kind::Adt(a, args) => field_types(a)[v as usize].iter().map(|f| put(*f, args)).collect(),
        _ => vec![],
    }
}
fn make(t: Ty) -> Layout {
    match *t {
        Kind::Int(i) if i.size() == 16 => Layout { size: 16, align: 16, shape: Shape_::Two(T::I64, T::I64, 8), at: vec![], tag: Tag::Only(0), gap: None, never: false, used: 0, few: vec![] },
        Kind::Int(i) => one(T::int(i.size() as u64), None),
        Kind::Float(32) => one(T::F32, None),
        Kind::Float(_) => one(T::F64, None),
        Kind::Bool => one(T::I8, Some((0, 1))),
        Kind::Char => one(T::I32, Some((0, 0x10ffff))),
        Kind::Ref(_, u) => pointer(u, true),
        Kind::Ptr(_, u) => pointer(u, false),
        Kind::Fn(..) => one(T::I64, Some((1, !0))),
        Kind::Never => Layout { never: true, ..together(&[], Way::Free, 0) },
        Kind::Str | Kind::Dyn(_) => Layout { shape: Shape_::Memory, ..together(&[], Way::Free, 0) },
        Kind::Slice(e) => Layout { align: layout(e).align, shape: Shape_::Memory, ..together(&[], Way::Free, 0) },
        Kind::Array(e, n) => {
            let l = layout(e);
            let Kind::Const(n) = *n else { panic!("the length of `{t}` got lost") };
            let size = l.size.checked_mul(n as u64).filter(|s| *s < 1 << 47).unwrap_or_else(|| {
                error(Span(0), format!("`{t}` is too large"));
                0
            });
            let shape = match (n, l.shape) {
                (0, _) | (_, Shape_::Nothing) => Shape_::Nothing,
                (1, s) => s,
                _ => Shape_::Memory,
            };
            Layout { size, align: l.align, shape, at: vec![], tag: Tag::Only(0), gap: if n > 0 { l.gap } else { None }, never: false, used: 0, few: vec![] }
        }
        Kind::Tuple(l) => together(&l.iter().map(|t| layout(*t)).collect::<Vec<_>>(), Way::Free, 0),
        Kind::Closure(c, args) => together(&holds(c, args).iter().map(|t| layout(*t)).collect::<Vec<_>>(), Way::Free, 0),
        Kind::Adt(a, _) => of_adt(t, a),
        Kind::FnDef(..) => together(&[], Way::Free, 0),
        _ => {
            if !failed() {
                error(Span(0), format!("the size of `{t}` isn't known"));
            }
            one(T::I64, None)
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// In the order that takes the least room.
    Free,
    /// As they are written, because someone else relies on it.
    Written,
    /// The last one stays there, because it has no size that is known.
    Tail,
    Packed,
}
/// Places fields next to each other, after so many bytes for something else.
fn together(all: &[La], way: Way, skip: u64) -> Layout {
    let mut order: Vec<usize> = (0..all.len()).collect();
    let sorted = match way {
        Way::Free => all.len(),
        Way::Tail => all.len() - 1,
        _ => 0,
    };
    // After a tag small ones fill the hole behind it. Otherwise large ones come first.
    if skip > 0 {
        order[..sorted].sort_by_key(|i| all[*i].align);
    } else {
        order[..sorted].sort_by_key(|i| (std::cmp::Reverse(all[*i].align), all[*i].gap.is_none()));
    }
    let mut at = vec![0; all.len()];
    let (mut size, mut align) = (skip, 1);
    let mut never = false;
    for i in order {
        let l = all[i];
        let a = if way == Way::Packed { 1 } else { l.align };
        size = up(size, a);
        at[i] = size;
        size += l.size;
        align = align.max(a);
        never |= l.never;
    }
    size = up(size, align);
    let mut gap: Option<Gap> = None;
    for (l, o) in all.iter().zip(&at) {
        if let Some(g) = l.gap {
            if gap.is_none_or(|h| h.room() < g.room()) {
                gap = Some(Gap { at: g.at + o, ..g });
            }
        }
    }
    let mut out = Layout { size, align, shape: Shape_::Memory, at: vec![at], tag: Tag::Only(0), gap, never, used: 0, few: vec![] };
    out.shape = shape_of(&out, all);
    out
}
/// Whether these fields are together one or two registers.
fn shape_of(l: &Layout, all: &[La]) -> Shape_ {
    if l.size == 0 {
        return Shape_::Nothing;
    }
    let mut parts: Vec<(u64, T)> = vec![];
    for (f, o) in all.iter().zip(&l.at[0]) {
        match f.shape {
            Shape_::Nothing if f.size == 0 => {}
            Shape_::One(t) => parts.push((*o, t)),
            Shape_::Two(t, u, p) => parts.extend([(*o, t), (o + p, u)]),
            _ => return Shape_::Memory,
        }
    }
    parts.sort_by_key(|p| p.0);
    shape(&parts, l.size)
}
fn shape(parts: &[(u64, T)], size: u64) -> Shape_ {
    match *parts {
        [(0, t)] if t.size() == size => Shape_::One(t),
        [(0, t), (o, u)] if o + u.size() <= size => Shape_::Two(t, u, o),
        _ => Shape_::Memory,
    }
}
/// Whether a pointer to one of these can become a pointer to one without a size that is known. Then
/// the last field has to be last in both.
fn loses_size(a: u32) -> bool {
    let free = &adt(a).generics.unsized_;
    let mut found = false;
    if free.iter().any(|f| *f) {
        if let Some(t) = field_types(a)[0].last() {
            t.walk(&mut |t| if let Kind::Param(i, _) = *t { found |= free[i as usize] });
        }
    }
    found
}
fn of_adt(t: Ty, a: u32) -> Layout {
    let it = adt(a);
    let r = it.repr;
    let all: Vec<Vec<La>> = (0..it.variants.len() as u32).map(|v| fields_of(t, v).iter().map(|f| layout(*f)).collect()).collect();
    if it.shape == Shape::Union {
        let size = all[0].iter().map(|l| l.size).max().unwrap_or(0);
        let align = all[0].iter().map(|l| l.align).max().unwrap_or(1).max(r.align);
        let size = up(size, align);
        // With one thing that is as large as all of it, it travels like that.
        let shape = match all[0].iter().find(|l| l.size == size).map(|l| l.shape) {
            _ if size == 0 => Shape_::Nothing,
            Some(s @ Shape_::One(_)) => s,
            _ => Shape_::Memory,
        };
        return Layout { size, align, shape, at: vec![vec![0; all[0].len()]], tag: Tag::Only(0), gap: None, never: false, used: 0, few: vec![] };
    }
    if it.shape == Shape::Struct {
        let way = if r.packed { Way::Packed } else if r.c || r.transparent { Way::Written } else if tail(t) != Tail::None || loses_size(a) { Way::Tail } else { Way::Free };
        let mut l = together(&all[0], way, 0);
        if r.align > l.align {
            l.align = r.align;
            l.size = up(l.size, r.align);
            l.shape = if l.size == 0 { Shape_::Nothing } else { Shape_::Memory };
        }
        if way == Way::Packed && l.shape != Shape_::Nothing {
            l.shape = match l.shape {
                s @ Shape_::One(_) => s,
                _ => Shape_::Memory,
            };
        }
        if tail(t) != Tail::None {
            l.shape = Shape_::Memory;
        }
        match it.lang.map_or("", |l| l.str()) {
            "non_null" | "non_zero" if matches!(l.shape, Shape_::One(_) | Shape_::Two(..)) => {
                let t = match l.shape {
                    Shape_::One(t) | Shape_::Two(t, ..) => t,
                    _ => unreachable!(),
                };
                if !(it.lang.unwrap().str() == "non_zero" && matches!(l.shape, Shape_::Two(..))) {
                    l.gap = Some(Gap { at: 0, t, lo: 1, hi: Gap::mask(t) });
                }
            }
            // What is changed while others look can't tell them anything.
            "unsafe_cell" => l.gap = None,
            _ => {}
        }
        return l;
    }
    let real: Vec<bool> = all.iter().map(|v| !v.iter().any(|l| l.never)).collect();
    let n = all.len();
    if n == 0 {
        return Layout { never: true, ..together(&[], Way::Free, 0) };
    }
    if n == 1 && r.int.is_none() && !r.c {
        let l = together(&all[0], Way::Free, 0);
        return l;
    }
    // Only what can exist needs to be told apart.
    let exist: Vec<usize> = (0..n).filter(|v| real[*v]).collect();
    if exist.len() <= 1 && r.int.is_none() && !r.c {
        let main = exist.first().copied().unwrap_or(0);
        let mut l = together(&all[main], Way::Free, 0);
        let at = std::mem::take(&mut l.at[0]);
        l.at = all.iter().map(|v| vec![0; v.len()]).collect();
        l.at[main] = at;
        l.tag = Tag::Only(main as u32);
        l.never = exist.is_empty();
        return l;
    }
    let numbered = with_number(a, &all, r);
    if r.int.is_none() && !r.c {
        if let Some(l) = with_gap(&all, &numbered) {
            return l;
        }
    }
    numbered
}
/// Every variant after a number that says which one it is.
fn with_number(a: u32, all: &[Vec<La>], r: Repr) -> Layout {
    let nums = numbers(a);
    let (lo, hi) = (*nums.iter().min().unwrap(), *nums.iter().max().unwrap());
    let t = match r.int {
        Some(i) => T::int(i.size() as u64),
        None if r.c => T::I32,
        None => [T::I8, T::I16, T::I32, T::I64].into_iter().find(|t| {
            let bits = t.size() * 8;
            if lo < 0 { lo >= -(1 << (bits - 1)) && hi < 1 << (bits - 1) } else { hi < 1 << bits }
        }).unwrap(),
    };
    let first = t.size();
    // In C, everything after the number starts at the same place.
    let skip = if r.c || r.int.is_some() { up(first, all.iter().flatten().map(|l| l.align).max().unwrap_or(1)) } else { first };
    let way = if r.c || r.int.is_some() { Way::Written } else { Way::Free };
    let parts: Vec<Layout> = all.iter().map(|v| together(v, way, if v.iter().all(|l| l.size == 0) { first } else { skip })).collect();
    let align = parts.iter().map(|l| l.align).max().unwrap_or(1).max(first).max(r.align);
    let size = up(parts.iter().map(|l| l.size).max().unwrap_or(0).max(first), align);
    // If at most one more register is in any of them, always at the same place, it travels as two.
    let mut second: Option<(u64, T)> = None;
    let mut small = true;
    for (l, v) in parts.iter().zip(all) {
        let mut found = 0;
        for (f, o) in v.iter().zip(&l.at[0]) {
            let t = match f.shape {
                Shape_::Nothing if f.size == 0 => continue,
                Shape_::One(t) => t,
                _ => {
                    small = false;
                    continue;
                }
            };
            found += 1;
            match second {
                None => second = Some((*o, t)),
                // A number and a pointer can share it, and so can a fraction if it goes as a number.
                Some((p, u)) if p == *o && u.size() == t.size() => {
                    if u != t {
                        second = Some((p, T::int(t.size())));
                    }
                }
                _ => small = false,
            }
        }
        small &= found <= 1;
    }
    let shape = match second {
        None if size == first => Shape_::One(t),
        Some((o, u)) if small => Shape_::Two(t, u, o),
        _ => Shape_::Memory,
    };
    let mask = Gap::mask(t);
    let gap = Gap { at: 0, t, lo: lo as u64 & mask, hi: hi as u64 & mask };
    Layout {
        size, align, shape,
        at: parts.into_iter().map(|mut l| l.at.remove(0)).collect(),
        tag: Tag::Number { at: 0, t },
        gap: (gap.room() > 0).then_some(gap), never: false, used: 0, few: vec![],
    }
}
/// The largest variant as it is, and the others told by bits that it never has.
fn with_gap(all: &[Vec<La>], numbered: &Layout) -> Option<Layout> {
    let parts: Vec<Layout> = all.iter().map(|v| together(v, Way::Free, 0)).collect();
    let main = (0..parts.len()).max_by_key(|i| (parts[*i].size, std::cmp::Reverse(*i)))?;
    let g = parts[main].gap?;
    let real = |i: usize| !all[i].iter().any(|l| l.never);
    let others: Vec<usize> = (0..all.len()).filter(|i| *i != main && real(*i)).collect();
    let (from, to) = (*others.first()?, *others.last()?);
    let need = (to - from + 1) as u64;
    if g.room() < need {
        return None;
    }
    let size = parts[main].size;
    let mut at = vec![];
    let mut align = parts[main].align;
    for (i, p) in parts.iter().enumerate() {
        if i == main {
            at.push(p.at[0].clone());
            continue;
        }
        if p.size == 0 || !real(i) {
            at.push(vec![0; all[i].len()]);
            continue;
        }
        // The others have to leave those bits alone.
        let before = together(&all[i], Way::Free, 0);
        let end = g.at + g.t.size();
        let after = together(&all[i], Way::Free, end);
        align = align.max(p.align);
        if last(&before, &all[i]) <= g.at {
            at.push(before.at[0].clone());
        } else if last(&after, &all[i]) <= size {
            at.push(after.at[0].clone());
        } else {
            return None;
        }
    }
    let size = up(size, align);
    if size > numbered.size {
        return None;
    }
    let first = g.hi.wrapping_add(1) & Gap::mask(g.t);
    let left = Gap { hi: g.hi.wrapping_add(need) & Gap::mask(g.t), ..g };
    // It travels like the main one if the others are no more than the bits.
    let shape = if parts.iter().enumerate().all(|(i, p)| i == main || p.size == 0 || !real(i)) { parts[main].shape } else {
        let mut both: Vec<(u64, T)> = vec![(g.at, g.t)];
        let mut fits = true;
        for (i, v) in all.iter().enumerate() {
            for (f, o) in v.iter().zip(&at[i]) {
                let parts = match f.shape {
                    Shape_::Nothing if f.size == 0 => vec![],
                    Shape_::One(t) => vec![(*o, t)],
                    Shape_::Two(t, u, p) => vec![(*o, t), (o + p, u)],
                    _ => {
                        fits = false;
                        vec![]
                    }
                };
                for (o, t) in parts {
                    match both.iter().position(|b| b.0 == o) {
                        Some(k) if both[k].1.size() == t.size() => {
                            if both[k].1 != t {
                                both[k].1 = T::int(t.size());
                            }
                        }
                        None => both.push((o, t)),
                        _ => fits = false,
                    }
                }
            }
        }
        both.sort_by_key(|b| b.0);
        let apart = both.windows(2).all(|w| w[0].0 + w[0].1.size() <= w[1].0);
        if fits && apart && both.len() <= 2 { self::shape(&both, size) } else { Shape_::Memory }
    };
    Some(Layout {
        size, align, shape, at,
        tag: Tag::Gap { at: g.at, t: g.t, main: main as u32, from: from as u32, to: to as u32, first },
        gap: (left.room() > 0).then_some(left), never: false, used: 0, few: vec![],
    })
}
/// Where the last field ends, without what fills up the end.
fn last(l: &Layout, v: &[La]) -> u64 {
    l.at[0].iter().zip(v).map(|(o, f)| o + f.size).max().unwrap_or(0)
}
