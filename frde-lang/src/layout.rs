pub use crate::ir::T;
use crate::{defs::*, infer::closure, mono::*, ty::*, util::*};

type SecondIsAt = u64;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape_ {
    Nothing,
    One(T),
    Two(T, T, SecondIsAt),
    Memory,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Gap {
    pub at: u64,
    pub t: T,
    // WHY: `last_used` is smaller if they go around the end.
    pub first_used: u64,
    pub last_used: u64,
}
impl Gap {
    fn mask(t: T) -> u64 {
        if t.size() == 8 { !0 } else { (1 << (t.size() * 8)) - 1 }
    }
    fn room(&self) -> u64 {
        let used = self.last_used.wrapping_sub(self.first_used) & Gap::mask(self.t);
        Gap::mask(self.t) - used
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tag {
    OnlyVariant(u32),
    Number { at: u64, t: T },
    Gap { at: u64, t: T, any_other: u32, first_variant: u32, last_variant: u32, number_of_first: u64 },
}
#[derive(Clone, Debug)]
pub struct Layout {
    pub size: u64,
    pub align: u64,
    pub shape: Shape_,
    pub fields_at: Vec<Vec<u64>>,
    pub tag: Tag,
    pub gap: Option<Gap>,
    pub impossible: bool,
    pub bytes_with_meaning: u128,
    pub passed_as: Vec<(u64, T)>,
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
    l.bytes_with_meaning = bytes_with_meaning(t, &l);
    l.passed_as = passed_as(t, &l).unwrap_or_default();
    ALL.put(t, keep(l))
}
const MOST_PARTS: usize = 3;
fn passed_as(t: Ty, l: &Layout) -> Option<Vec<(u64, T)>> {
    let fine = match *t {
        Kind::Adt(a, _) => adt(a).shape != Shape::Union,
        Kind::Tuple(_) | Kind::Closure(..) => true,
        _ => false,
    };
    if l.shape != Shape_::Memory || l.size > 8 * MOST_PARTS as u64 || l.impossible || !fine {
        return None;
    }
    let mut all: Vec<(u64, T)> = vec![];
    if let Tag::Number { at, t } | Tag::Gap { at, t, .. } = l.tag {
        all.push((at, t));
    }
    for v in 0..l.fields_at.len() {
        for (f, o) in field_types_of(t, v as u32).into_iter().zip(&l.fields_at[v]) {
            let f = layout(f);
            let parts = match f.shape {
                Shape_::Nothing => vec![],
                Shape_::One(t) => vec![(0, t)],
                Shape_::Two(t, u, p) => vec![(0, t), (p, u)],
                Shape_::Memory if f.passed_as.is_empty() => return None,
                Shape_::Memory => f.passed_as.clone(),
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
fn bytes_with_meaning(t: Ty, l: &Layout) -> u128 {
    let whole = bytes(l.size);
    if l.size > 128 || l.shape == Shape_::Nothing {
        return whole;
    }
    match *t {
        Kind::Adt(a, _) if adt(a).shape == Shape::Union => return whole,
        Kind::Adt(..) | Kind::Tuple(_) | Kind::Closure(..) => {}
        Kind::Array(e, n) => {
            let (Kind::Const(n), e) = (*n, layout(e)) else { return whole };
            return (0..n as u64).fold(0, |u, i| u | e.bytes_with_meaning << (i * e.size));
        }
        _ => return whole,
    }
    let mut u = 0;
    if let Tag::Number { at, t } | Tag::Gap { at, t, .. } = l.tag {
        u |= bytes(t.size()) << at;
    }
    for v in 0..l.fields_at.len() {
        for (f, o) in field_types_of(t, v as u32).into_iter().zip(&l.fields_at[v]) {
            let f = layout(f);
            if f.size > 0 {
                u |= f.bytes_with_meaning << o;
            }
        }
    }
    u & whole
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PointerCarries {
    Nothing,
    CountOf(Ty),
    Table,
}
pub fn pointer_carries(t: Ty) -> PointerCarries {
    match *t {
        Kind::Str => PointerCarries::CountOf(Ty::int(Int::U8)),
        Kind::Slice(e) => PointerCarries::CountOf(e),
        Kind::Dyn(_) => PointerCarries::Table,
        Kind::Adt(a, args) if adt(a).shape == Shape::Struct => match field_types(a)[0].last() {
            Some(f) => pointer_carries(put(*f, args)),
            None => PointerCarries::Nothing,
        },
        Kind::Tuple(l) => l.last().map_or(PointerCarries::Nothing, |t| pointer_carries(*t)),
        _ => PointerCarries::Nothing,
    }
}
fn one(t: T, gap: Option<(u64, u64)>) -> Layout {
    let size = t.size();
    Layout { size, align: size, shape: Shape_::One(t), fields_at: vec![], tag: Tag::OnlyVariant(0), gap: gap.map(|(first_used, last_used)| Gap { at: 0, t, first_used, last_used }), impossible: false, bytes_with_meaning: 0, passed_as: vec![] }
}
fn pointer(to: Ty, never_null: bool) -> Layout {
    let gap = never_null.then_some(Gap { at: 0, t: T::I64, first_used: 1, last_used: !0 });
    match pointer_carries(to) {
        PointerCarries::Nothing => Layout { gap, ..one(T::I64, None) },
        _ => Layout { size: 16, align: 8, shape: Shape_::Two(T::I64, T::I64, 8), fields_at: vec![vec![0, 8]], tag: Tag::OnlyVariant(0), gap, impossible: false, bytes_with_meaning: 0, passed_as: vec![] },
    }
}
pub fn holds(c: u32, args: Tys) -> Vec<Ty> {
    closure(c).holds.get().unwrap().iter().map(|t| put(*t, args)).collect()
}
pub fn field_types_of(t: Ty, variant: u32) -> Vec<Ty> {
    match *t {
        Kind::Tuple(l) => l.to_vec(),
        Kind::Closure(c, args) => holds(c, args),
        Kind::Adt(a, args) => field_types(a)[variant as usize].iter().map(|f| put(*f, args)).collect(),
        _ => vec![],
    }
}
fn make(t: Ty) -> Layout {
    match *t {
        Kind::Int(i) if i.size() == 16 => Layout { size: 16, align: 16, shape: Shape_::Two(T::I64, T::I64, 8), fields_at: vec![], tag: Tag::OnlyVariant(0), gap: None, impossible: false, bytes_with_meaning: 0, passed_as: vec![] },
        Kind::Int(i) => one(T::int(i.size() as u64), None),
        Kind::Float(32) => one(T::F32, None),
        Kind::Float(_) => one(T::F64, None),
        Kind::Bool => one(T::I8, Some((0, 1))),
        Kind::Char => one(T::I32, Some((0, 0x10ffff))),
        Kind::Ref(_, u) => pointer(u, true),
        Kind::Ptr(_, u) => pointer(u, false),
        Kind::Fn(..) => one(T::I64, Some((1, !0))),
        Kind::Never => Layout { impossible: true, ..together(&[], Order::LeastRoom, 0) },
        Kind::Str | Kind::Dyn(_) => Layout { shape: Shape_::Memory, ..together(&[], Order::LeastRoom, 0) },
        Kind::Slice(e) => Layout { align: layout(e).align, shape: Shape_::Memory, ..together(&[], Order::LeastRoom, 0) },
        Kind::Array(e, n) => {
            let l = layout(e);
            let Kind::Const(n) = *n else { panic!("the length of `{t}` got lost") };
            let size = l.size.checked_mul(n as u64).filter(|s| *s < 1 << 47).unwrap_or_else(|| {
                stop_with_error(Span(0), format!("`{}..` is too large", t.to_string().chars().take(100).collect::<String>()))
            });
            let shape = match (n, l.shape) {
                (0, _) | (_, Shape_::Nothing) => Shape_::Nothing,
                (1, s) => s,
                _ => Shape_::Memory,
            };
            Layout { size, align: l.align, shape, fields_at: vec![], tag: Tag::OnlyVariant(0), gap: if n > 0 { l.gap } else { None }, impossible: false, bytes_with_meaning: 0, passed_as: vec![] }
        }
        Kind::Tuple(l) => together(&l.iter().map(|t| layout(*t)).collect::<Vec<_>>(), Order::LeastRoom, 0),
        Kind::Closure(c, args) => together(&holds(c, args).iter().map(|t| layout(*t)).collect::<Vec<_>>(), Order::LeastRoom, 0),
        Kind::Adt(a, _) => of_adt(t, a),
        Kind::FnDef(..) => together(&[], Order::LeastRoom, 0),
        _ => {
            if !failed() {
                error(Span(0), format!("the size of `{t}` isn't known"));
            }
            one(T::I64, None)
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Order {
    LeastRoom,
    AsWritten,
    LastStaysLast,
    Packed,
}
fn together(all: &[La], way: Order, bytes_before: u64) -> Layout {
    let mut order: Vec<usize> = (0..all.len()).collect();
    let sorted = match way {
        Order::LeastRoom => all.len(),
        Order::LastStaysLast => all.len() - 1,
        _ => 0,
    };
    // WHY: after a tag, small ones fill the hole behind it. Otherwise large ones come first.
    if bytes_before > 0 {
        order[..sorted].sort_by_key(|i| all[*i].align);
    } else {
        order[..sorted].sort_by_key(|i| (std::cmp::Reverse(all[*i].align), all[*i].gap.is_none()));
    }
    let mut at = vec![0; all.len()];
    let (mut size, mut align) = (bytes_before, 1);
    let mut impossible = false;
    for i in order {
        let l = all[i];
        let a = if way == Order::Packed { 1 } else { l.align };
        size = up(size, a);
        at[i] = size;
        size += l.size;
        align = align.max(a);
        impossible |= l.impossible;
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
    let mut out = Layout { size, align, shape: Shape_::Memory, fields_at: vec![at], tag: Tag::OnlyVariant(0), gap, impossible, bytes_with_meaning: 0, passed_as: vec![] };
    out.shape = shape_of(&out, all);
    out
}
fn shape_of(l: &Layout, all: &[La]) -> Shape_ {
    if l.size == 0 {
        return Shape_::Nothing;
    }
    let mut parts: Vec<(u64, T)> = vec![];
    for (f, o) in all.iter().zip(&l.fields_at[0]) {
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
// WHY: a pointer to one of these can become a pointer to one without a size that is known, and the last field has to be
// last in both.
fn can_lose_its_size(a: u32) -> bool {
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
    let all: Vec<Vec<La>> = (0..it.variants.len() as u32).map(|v| field_types_of(t, v).iter().map(|f| layout(*f)).collect()).collect();
    if it.shape == Shape::Union {
        let size = all[0].iter().map(|l| l.size).max().unwrap_or(0);
        let align = all[0].iter().map(|l| l.align).max().unwrap_or(1).max(r.align);
        let size = up(size, align);
        let shape = match all[0].iter().find(|l| l.size == size).map(|l| l.shape) {
            _ if size == 0 => Shape_::Nothing,
            Some(s @ Shape_::One(_)) => s,
            _ => Shape_::Memory,
        };
        return Layout { size, align, shape, fields_at: vec![vec![0; all[0].len()]], tag: Tag::OnlyVariant(0), gap: None, impossible: false, bytes_with_meaning: 0, passed_as: vec![] };
    }
    if it.shape == Shape::Struct {
        let way = if r.packed { Order::Packed } else if r.c || r.transparent { Order::AsWritten } else if pointer_carries(t) != PointerCarries::Nothing || can_lose_its_size(a) { Order::LastStaysLast } else { Order::LeastRoom };
        let mut l = together(&all[0], way, 0);
        if r.align > l.align {
            l.align = r.align;
            l.size = up(l.size, r.align);
            l.shape = if l.size == 0 { Shape_::Nothing } else { Shape_::Memory };
        }
        if way == Order::Packed && l.shape != Shape_::Nothing {
            l.shape = match l.shape {
                s @ Shape_::One(_) => s,
                _ => Shape_::Memory,
            };
        }
        if pointer_carries(t) != PointerCarries::Nothing {
            l.shape = Shape_::Memory;
        }
        match it.lang.map_or("", |l| l.str()) {
            "non_null" | "non_zero" if matches!(l.shape, Shape_::One(_) | Shape_::Two(..)) => {
                let t = match l.shape {
                    Shape_::One(t) | Shape_::Two(t, ..) => t,
                    _ => unreachable!(),
                };
                if !(it.lang.unwrap().str() == "non_zero" && matches!(l.shape, Shape_::Two(..))) {
                    l.gap = Some(Gap { at: 0, t, first_used: 1, last_used: Gap::mask(t) });
                }
            }
            // WHY: what is in a cell can change while others look, so a value that it can't have mustn't stand for another variant.
            "unsafe_cell" => l.gap = None,
            _ => {}
        }
        return l;
    }
    let possible: Vec<bool> = all.iter().map(|v| !v.iter().any(|l| l.impossible)).collect();
    let n = all.len();
    if n == 0 {
        return Layout { impossible: true, ..together(&[], Order::LeastRoom, 0) };
    }
    if n == 1 && r.int.is_none() && !r.c {
        let l = together(&all[0], Order::LeastRoom, 0);
        return l;
    }
    let possible_ones: Vec<usize> = (0..n).filter(|v| possible[*v]).collect();
    if possible_ones.len() <= 1 && r.int.is_none() && !r.c {
        let main = possible_ones.first().copied().unwrap_or(0);
        let mut l = together(&all[main], Order::LeastRoom, 0);
        let at = std::mem::take(&mut l.fields_at[0]);
        l.fields_at = all.iter().map(|v| vec![0; v.len()]).collect();
        l.fields_at[main] = at;
        l.tag = Tag::OnlyVariant(main as u32);
        l.impossible = possible_ones.is_empty();
        return l;
    }
    let numbered = with_number_before_each(a, &all, r);
    if r.int.is_none() && !r.c {
        if let Some(l) = others_told_by_gap_of_largest(&all, &numbered) {
            return l;
        }
    }
    numbered
}
fn with_number_before_each(a: u32, all: &[Vec<La>], r: Repr) -> Layout {
    let nums = number_of_each_variant(a);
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
    // WHY: in C, everything after the number starts at the same place.
    let skip = if r.c || r.int.is_some() { up(first, all.iter().flatten().map(|l| l.align).max().unwrap_or(1)) } else { first };
    let way = if r.c || r.int.is_some() { Order::AsWritten } else { Order::LeastRoom };
    let parts: Vec<Layout> = all.iter().map(|v| together(v, way, if v.iter().all(|l| l.size == 0) { first } else { skip })).collect();
    let align = parts.iter().map(|l| l.align).max().unwrap_or(1).max(first).max(r.align);
    let size = up(parts.iter().map(|l| l.size).max().unwrap_or(0).max(first), align);
    let mut only_other_register: Option<(u64, T)> = None;
    let mut fits_in_two = true;
    for (l, v) in parts.iter().zip(all) {
        let mut found = 0;
        for (f, o) in v.iter().zip(&l.fields_at[0]) {
            let t = match f.shape {
                Shape_::Nothing if f.size == 0 => continue,
                Shape_::One(t) => t,
                _ => {
                    fits_in_two = false;
                    continue;
                }
            };
            found += 1;
            match only_other_register {
                None => only_other_register = Some((*o, t)),
                // WHY: a number and a pointer can share it, and so can a fraction if it goes as a number.
                Some((p, u)) if p == *o && u.size() == t.size() => {
                    if u != t {
                        only_other_register = Some((p, T::int(t.size())));
                    }
                }
                _ => fits_in_two = false,
            }
        }
        fits_in_two &= found <= 1;
    }
    let shape = match only_other_register {
        None if size == first => Shape_::One(t),
        Some((o, u)) if fits_in_two => Shape_::Two(t, u, o),
        _ => Shape_::Memory,
    };
    let mask = Gap::mask(t);
    let gap = Gap { at: 0, t, first_used: lo as u64 & mask, last_used: hi as u64 & mask };
    Layout {
        size, align, shape,
        fields_at: parts.into_iter().map(|mut l| l.fields_at.remove(0)).collect(),
        tag: Tag::Number { at: 0, t },
        gap: (gap.room() > 0).then_some(gap), impossible: false, bytes_with_meaning: 0, passed_as: vec![],
    }
}
fn others_told_by_gap_of_largest(all: &[Vec<La>], numbered: &Layout) -> Option<Layout> {
    let parts: Vec<Layout> = all.iter().map(|v| together(v, Order::LeastRoom, 0)).collect();
    let main = (0..parts.len()).max_by_key(|i| (parts[*i].size, std::cmp::Reverse(*i)))?;
    let g = parts[main].gap?;
    let possible = |i: usize| !all[i].iter().any(|l| l.impossible);
    let others: Vec<usize> = (0..all.len()).filter(|i| *i != main && possible(*i)).collect();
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
            at.push(p.fields_at[0].clone());
            continue;
        }
        if p.size == 0 || !possible(i) {
            at.push(vec![0; all[i].len()]);
            continue;
        }
        let before_gap = together(&all[i], Order::LeastRoom, 0);
        let end = g.at + g.t.size();
        let after_gap = together(&all[i], Order::LeastRoom, end);
        align = align.max(p.align);
        if end_of_last_field(&before_gap, &all[i]) <= g.at {
            at.push(before_gap.fields_at[0].clone());
        } else if end_of_last_field(&after_gap, &all[i]) <= size {
            at.push(after_gap.fields_at[0].clone());
        } else {
            return None;
        }
    }
    let size = up(size, align);
    if size > numbered.size {
        return None;
    }
    let first = g.last_used.wrapping_add(1) & Gap::mask(g.t);
    let left = Gap { last_used: g.last_used.wrapping_add(need) & Gap::mask(g.t), ..g };
    let others_are_only_the_gap = parts.iter().enumerate().all(|(i, p)| i == main || p.size == 0 || !possible(i));
    let shape = if others_are_only_the_gap { parts[main].shape } else {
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
        size, align, shape, fields_at: at,
        tag: Tag::Gap { at: g.at, t: g.t, any_other: main as u32, first_variant: from as u32, last_variant: to as u32, number_of_first: first },
        gap: (left.room() > 0).then_some(left), impossible: false, bytes_with_meaning: 0, passed_as: vec![],
    })
}
fn end_of_last_field(l: &Layout, v: &[La]) -> u64 {
    l.fields_at[0].iter().zip(v).map(|(o, f)| o + f.size).max().unwrap_or(0)
}
