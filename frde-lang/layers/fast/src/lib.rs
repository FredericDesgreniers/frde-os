//! Makes code faster without changing what it does: works things out once, forgets what nobody
//! needs, and puts small functions where they are called.
//!
//! Owns: every way to make a function do the same in less time, and what is proven of it on the way.
//! Never: knows where a function came from or what it's called. A function that does something else afterwards is a mistake here.
//! Instead: what it has to know of others is asked through `World`.
//! Distrusts: itself: with `sound`, every step is looked over.
mod bits;
mod carry;
mod copies;
mod fractions;
mod frames;
mod lanes;
mod moved;
mod offsets;
mod together;
mod loops;
mod merge;
mod promote;
mod prove;
mod recall;
mod same;
mod spans;
mod watched;
mod whole;
mod whose;
use frde_base::*;
use frde_ir::*;
use std::rc::Rc;
pub use {frames::{blocks_before, may_return_from, split_off_what_needs_no_frame}, lanes::many_at_a_time, prove::check_spans_when_it_runs, same::{hash_without_whom_it_calls, same}, spans::{Facts, Span, FARTHEST_IF_SLOW, MOST_TO_GROW_SLOWLY_FROM}, whole::{PutIn, WhatOneDoes, WholeSeenFrom, Start, Told, Whole}};
use {watched::Watched, whose::Whose};

#[derive(Clone, Copy)]
pub enum Means<'a> {
    AlwaysTrue,
    ValueBefore,
    OutsideOfContract(&'a Func),
    Other,
}
#[derive(Clone, Copy, Debug)]
pub enum MemoryHelper {
    Move,
    Fill,
    Compare,
}
pub trait World {
    fn constant_data(&self, g: Gid) -> Option<&'static Blob>;
    fn means(&self, g: Gid) -> Means<'_>;
    fn helper(&self, h: MemoryHelper) -> Gid;
    fn called_only_once(&self, g: Gid) -> bool;
    fn body_to_inline(&self, g: Gid) -> Option<&Func>;
    fn does(&self, g: Gid) -> Option<EffectOnMemory> {
        self.body_to_inline(g).map(|f| f.effect)
    }
    fn whole_program_facts(&self) -> Option<&dyn Facts> {
        None
    }
    fn is_optimised_again_with_facts_later(&self) -> bool {
        false
    }
}

fn look(instead: &[V], mut v: V) -> V {
    while instead[v as usize] != NONE {
        v = instead[v as usize];
    }
    v
}
fn easy_upper_bound(f: &Func, below: &dyn Fn(V) -> Option<i64>, v: V, deep: u32) -> Option<i64> {
    if deep == 0 {
        return None;
    }
    let most = |v: V| easy_upper_bound(f, below, v, deep - 1);
    let r = match f.op(v) {
        Op::Int(n) => Some(n),
        Op::Bin(Bin::And, x, y) => match (most(x), most(y)) {
            (Some(x), Some(y)) => Some(x.min(y)),
            (x, y) => x.or(y),
        },
        Op::Bin(Bin::Add, x, y) => most(x)?.checked_add(most(y)?),
        Op::Bin(Bin::Mul, x, y) => most(x)?.checked_mul(most(y)?),
        Op::Bin(Bin::Shl, x, y) => most(x)?.checked_mul(1 << f.as_int(y)?.clamp(0, 40)),
        Op::Bin(Bin::ShrU, x, _) => most(x),
        Op::Bin(Bin::RemU, _, y) => f.as_int(y).map(|n| n - 1),
        Op::Conv(Conv::ZeroExtend, x) if f.t(x) != f.t(v) => most(x).or(Some((1i64 << (f.t(x).size() * 8)) - 1)),
        _ => None,
    };
    let r = match (r, below(v)) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    r.filter(|r| (0..1 << 40).contains(r))
}
#[derive(Clone, Copy)]
struct PlaceAfter {
    base: V,
    least: i64,
    most: i64,
}
fn place_after(f: &Func, below: &dyn Fn(V) -> Option<i64>, mut v: V) -> PlaceAfter {
    let (mut least, mut most) = (0, 0);
    while let Op::Bin(Bin::Add, a, x) = f.op(v) {
        if let Some(n) = f.as_int(x) {
            (least, most) = (least + n, most + n);
        } else if let Some(n) = easy_upper_bound(f, below, x, 5) {
            most += n;
        } else {
            break;
        }
        v = a;
    }
    PlaceAfter { base: v, least, most }
}
struct Mem {
    all: Vec<(V, i32, T, V)>,
}
const MOST_KNOWN: usize = 32;
impl Mem {
    fn forget_overwritten(&mut self, f: &Func, whose: &Whose, below: &dyn Fn(V) -> Option<i64>, p: V, off: i32, size: u64) {
        let mine = std::cell::OnceCell::new();
        self.all.retain(|(q, o, t, _)| {
            if *q == p {
                return *o as i64 + t.size() as i64 <= off as i64 || off as i64 + size as i64 <= *o as i64;
            }
            let another_part_of_the_same = || {
                let mine: PlaceAfter = *mine.get_or_init(|| place_after(f, below, p));
                let other = place_after(f, below, *q);
                mine.base == other.base && (mine.most + off as i64 + size as i64 <= other.least + *o as i64 || other.most + *o as i64 + t.size() as i64 <= mine.least + off as i64)
            };
            whose.never_lead_to_the_same(f, p, *q) || another_part_of_the_same()
        });
    }
    fn forget_what_this_may_change(&mut self, f: &Func, whose: &Whose, i: V) {
        self.all.retain(|(q, ..)| !whose.may_be_changed_by(f, i, *q));
    }
}

struct NumberFromBlockOn {
    from: B,
    n: i64,
    one_before_of_same_value: u32,
}
#[derive(Default)]
struct NumbersFromBlockOn {
    newest_of_value: Vec<u32>,
    all: Vec<NumberFromBlockOn>,
}
impl NumbersFromBlockOn {
    fn add(&mut self, v: V, from: B, n: i64) {
        if self.newest_of_value.len() <= v as usize {
            self.newest_of_value.resize(v as usize + 1, NONE);
        }
        let one_before_of_same_value = std::mem::replace(&mut self.newest_of_value[v as usize], self.all.len() as u32);
        self.all.push(NumberFromBlockOn { from, n, one_before_of_same_value });
    }
    fn newest_first<'a>(&'a self, over: &'a Dominators, v: V, b: B) -> impl Iterator<Item = i64> + 'a {
        let mut at = self.newest_of_value.get(v as usize).copied().unwrap_or(NONE);
        std::iter::from_fn(move || {
            while let Some(NumberFromBlockOn { from, n, one_before_of_same_value }) = self.all.get(at as usize) {
                at = *one_before_of_same_value;
                if over.dominates(*from, b) {
                    return Some(*n);
                }
            }
            None
        })
    }
}
fn key_of_result(op: Op, t: T) -> (u64, u64) {
    let two = |x: u32, y: u32| (x as u64) << 32 | y as u64;
    let (kind, how, c, rest) = match op {
        Op::Int(n) => (0, 0, 0, n as u64),
        Op::Undef => (1, 0, 0, 0),
        Op::Global(g, o) => (2, 0, 0, two(g, o as u32)),
        Op::Slot(s, o) => (3, 0, 0, two(s, o as u32)),
        Op::Bin(b, x, y) => (4, b as u8, 0, two(x, y)),
        Op::Un(Un::Round(n), x) => (5, n, 0, two(x, 0)),
        Op::Un(u, x) => {
            let u = match u { Un::Neg => 0, Un::Not => 1, Un::Leading => 2, Un::Trailing => 3, Un::Ones => 4, Un::Swap => 5, Un::Sqrt => 6, Un::Round(_) => unreachable!() };
            (6, u, 0, two(x, 0))
        }
        Op::Conv(c, x) => (7, c as u8, 0, two(x, 0)),
        Op::Cmp(c, x, y) => (8, c as u8, 0, two(x, y)),
        Op::Select(c, x, y) => (9, 0, c, two(x, y)),
        Op::CheckedBin(b, s, x, y, _place_in_source) => (10 + s as u8, b as u8, 0, two(x, y)),
        Op::Overflows(b, s, x, y) => (12 + s as u8, b as u8, 0, two(x, y)),
        Op::StopUnlessLess(x, y, _place_in_source) => (14, 0, 0, two(x, y)),
        Op::SpecialThatStays(x) => (15, x as u8, 0, 0),
        _ => unreachable!(),
    };
    ((kind as u64) << 48 | (how as u64) << 40 | (t as u64) << 32 | c as u64, rest)
}
struct Seen(Vec<((u64, u64), V, B)>);
impl Seen {
    fn with_room_for(most: usize) -> Seen {
        Seen(vec![((0, 0), NONE, 0); (most * 2 + 1).next_power_of_two()])
    }
    fn where_it_is_or_would_be(&self, k: (u64, u64)) -> usize {
        let most = self.0.len() - 1;
        let h = (k.0 ^ k.0 >> 29 ^ k.1.wrapping_mul(0x517c_c1b7_2722_0a95)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut i = (h >> 32) as usize & most;
        while self.0[i].1 != NONE && self.0[i].0 != k {
            i = (i + 1) & most;
        }
        i
    }
    fn place(&mut self, k: (u64, u64)) -> &mut ((u64, u64), V, B) {
        let i = self.where_it_is_or_would_be(k);
        &mut self.0[i]
    }
    fn get(&self, op: Op, t: T) -> Option<(V, B)> {
        let x = self.0[self.where_it_is_or_would_be(key_of_result(op, t))];
        (x.1 != NONE).then_some((x.1, x.2))
    }
}
fn replace_values(f: &mut Func, b: B, to: &mut dyn FnMut(&mut V)) {
    let all = std::mem::take(&mut f.blocks[b as usize].all);
    all.iter().for_each(|i| f.change(*i, to));
    f.blocks[b as usize].all = all;
    f.blocks[b as usize].end.change(to);
}

fn choose_of_three_by_comparing(f: &mut Func) {
    for b in 0..f.blocks.len() {
        let End::Switch(c, l, d) = &f.blocks[b].end else { continue };
        let Some((p, q, signed)) = f.as_minus_1_0_or_1_for_order_of(*c) else { continue };
        let to = |n: i64| l.iter().find(|x| x.0 == n).map_or(d, |x| &x.1).clone();
        let (less, same, greater) = (to(-1), to(0), to(1));
        let x = f.add(Op::Cmp(if signed { Cc::LtS } else { Cc::LtU }, p, q), T::I8);
        let y = f.add(Op::Cmp(Cc::Eq, p, q), T::I8);
        let n = f.blocks.len() as B;
        let cold = f.blocks[b].cold;
        f.blocks.push(Block { params: vec![], all: vec![y], end: End::If(y, same, greater), cold });
        f.blocks[b].all.push(x);
        f.blocks[b].end = End::If(x, less, To::new(n));
    }
}
fn load_and_store_what_fits_in_a_number(f: &mut Func) {
    for b in 0..f.blocks.len() {
        let whole = |f: &Func, i: V| match f.op(i) {
            Op::CopyApartOrSame(p, q, n @ (1 | 2 | 4 | 8)) => Some((p, q, n)),
            Op::CopyOverlapping(p, q, n) => f.as_int(n).filter(|n| matches!(n, 1 | 2 | 4 | 8)).map(|n| (p, q, n as u32)),
            _ => None,
        };
        if f.blocks[b].all.iter().any(|i| whole(f, *i).is_some()) {
            let mut new = vec![];
            for i in std::mem::take(&mut f.blocks[b].all) {
                if let Some((p, q, n)) = whole(f, i) {
                    let v = f.add(Op::Load(q, 0), T::int(n as u64));
                    f.all[i as usize].op = Op::Store(p, 0, v);
                    new.push(v);
                }
                new.push(i);
            }
            f.blocks[b].all = new;
        }
    }
}
fn steps_and_whether_known_memory_is_written(f: &Func, over: &Dominators) -> (usize, bool) {
    let (mut steps, mut writes, mut known) = (0, false, vec![false; f.blocks.len()]);
    for b in &over.order {
        let mut some = matches!(over.before[*b as usize][..], [q] if known[q as usize]);
        let all = &f.blocks[*b as usize].all;
        steps += all.len();
        for i in all {
            match f.op(*i) {
                Op::Load(..) => some = true,
                Op::Store(..) => {
                    writes |= some;
                    some = true;
                }
                Op::CopyApartOrSame(..) | Op::Fill(..) | Op::CopyOverlapping(..) | Op::Call(_) | Op::Atomic(..) | Op::Fence | Op::Special(..) | Op::VolatileStore(..) | Op::SlotDone(_) => writes |= some,
                _ => {}
            }
        }
        known[*b as usize] = some;
    }
    (steps, writes)
}

fn round(f: &mut Watched, w: &dyn World) -> bool {
    choose_of_three_by_comparing(f.to_change());
    load_and_store_what_fits_in_a_number(f.to_change());
    let over = f.over();
    let n = f.blocks.len();
    let (steps, asks) = steps_and_whether_known_memory_is_written(f, &over);
    let mut ways_changed = false;
    let whose = if asks { f.whose() } else { Rc::new(Whose::if_nobody_asks()) };
    let f = f.to_change();
    let mut is_at_most = NumbersFromBlockOn::default();
    let mut new: Vec<V> = vec![NONE; f.all.len()];
    f.ints.clear();
    let mut floats = Seen::with_room_for(f.all.iter().filter(|i| i.op.has_no_block()).count());
    for v in 0..f.all.len() {
        let Ins { op, t, .. } = f.all[v];
        if op.has_no_block() {
            let k = key_of_result(op, t);
            let x = floats.place(k);
            if x.1 != NONE {
                new[v] = x.1;
                continue;
            }
            *x = (k, v as V, 0);
            if let Op::Int(n) = op {
                f.ints.insert((t, n), v as V);
            }
        }
    }
    let mut seen = Seen::with_room_for(steps);
    let mut facts = NumbersFromBlockOn::default();
    let mut mem: Vec<Option<Mem>> = (0..n).map(|_| None).collect();
    let mut more = false;
    let fact = |facts: &NumbersFromBlockOn, v: V, b: B| facts.newest_first(&over, v, b).next();
    for b in &over.order {
        let b = *b;
        let before = &over.before[b as usize];
        // WHY: A loop that nothing leads into any more would only be told about itself.
        let from_outside = || before.iter().any(|q| !over.dominates(b, *q) && f.blocks[*q as usize].end.targets().any(|t| t.b == b));
        if b != 0 && !f.blocks[b as usize].params.is_empty() && from_outside() {
            let params = f.blocks[b as usize].params.clone();
            for (k, p) in params.iter().enumerate() {
                let mut same_on_every_way = NONE;
                let mut several = false;
                for q in before {
                    for t in f.blocks[*q as usize].end.targets().filter(|t| t.b == b) {
                        let v = look(&new, t.args[k]);
                        let same_int = |a: V, b: V| f.all[a as usize].t == f.all[b as usize].t && f.op(a).has_no_block() && f.op(a) == f.op(b);
                        if v == *p || v == same_on_every_way || same_on_every_way != NONE && same_int(v, same_on_every_way) {
                            continue;
                        }
                        several |= same_on_every_way != NONE;
                        same_on_every_way = v;
                    }
                }
                if !several && same_on_every_way != NONE {
                    new[*p as usize] = same_on_every_way;
                    more = true;
                }
            }
        }
        if let [only_way_here] = before[..] {
            let mut learn = |v: V, n: i64| facts.add(v, b, n);
            match &f.blocks[only_way_here as usize].end {
                End::If(c, x, y) if x.b != y.b => {
                    let yes = x.b == b;
                    learn(*c, yes as i64);
                    if let Op::Cmp(cc, p, q) = f.op(*c) {
                        if let (Some(n), true) = (f.as_int(q), cc == if yes { Cc::Eq } else { Cc::Ne }) {
                            if !f.t(p).is_float() {
                                learn(p, n);
                            }
                        }
                    }
                }
                End::Switch(c, l, d) => {
                    let mut ways = l.iter().filter(|x| x.1.b == b);
                    if let (Some((n, _)), None, true) = (ways.next(), ways.next(), d.b != b) {
                        learn(*c, *n);
                    }
                }
                _ => {}
            }
            mem[b as usize] = mem[only_way_here as usize].as_ref().filter(|m| !m.all.is_empty()).map(|m| Mem { all: m.all.clone() });
        }
        let mut m = mem[b as usize].take().unwrap_or(Mem { all: vec![] });
        let old = std::mem::take(&mut f.blocks[b as usize].all);
        let mut out = Vec::with_capacity(old.len());
        for i in old {
            f.change(i, &mut |v| *v = look(&new, *v));
            let t = f.t(i);
            let mut op = f.op(i);
            match &mut op {
                Op::StopIf(c, ..) | Op::Select(c, ..) => {
                    if let Some(n) = fact(&facts, *c, b) {
                        *c = f.int(T::I8, n);
                    }
                }
                Op::Compare(_, _, n) | Op::CopyOverlapping(_, _, n) | Op::Fill(_, _, n) => {
                    if let Some(k) = fact(&facts, *n, b) {
                        *n = f.int(T::I64, k);
                    }
                }
                _ => {}
            }
            let same = f.known_or_made_simpler(&mut op, t);
            new.resize(f.all.len(), NONE);
            if let Some(v) = same {
                new[i as usize] = v;
                more = true;
                continue;
            }
            f.all[i as usize].op = op;
            match op {
                Op::Gone => continue,
                Op::Load(p, o) => {
                    if let Some(k) = m.all.iter().find(|k| (k.0, k.1) == (p, o) && k.2 == t) {
                        new[i as usize] = k.3;
                        more = true;
                        continue;
                    }
                    if let Op::Select(k, a, b) = f.op(p) {
                        let read_before = |p: V| m.all.iter().find(|k| (k.0, k.1) == (p, o) && k.2 == t).map(|k| look(&new, k.3));
                        if let (Some(a), Some(b)) = (read_before(a), read_before(b)) {
                            if !t.is_float() {
                                f.all[i as usize].op = Op::Select(k, a, b);
                                more = true;
                                out.push(i);
                                continue;
                            }
                        }
                    }
                    if let Op::Global(g, go) = f.op(p) {
                        if let Some(v) = read_constant(f, w, g, go as i64 + o as i64, t) {
                            new.resize(f.all.len(), NONE);
                            new[i as usize] = v;
                            more = true;
                            continue;
                        }
                    }
                    if m.all.len() < MOST_KNOWN {
                        m.all.push((p, o, t, i));
                    }
                }
                Op::Store(p, o, v) => {
                    let vt = f.t(v);
                    if m.all.contains(&(p, o, vt, v)) {
                        continue;
                    }
                    m.forget_overwritten(f, &whose, &|v| is_at_most.newest_first(&over, v, b).min(), p, o, vt.size());
                    if m.all.len() < MOST_KNOWN {
                        m.all.push((p, o, vt, v));
                    }
                }
                Op::CopyApartOrSame(p, _, n) => m.forget_overwritten(f, &whose, &|v| is_at_most.newest_first(&over, v, b).min(), p, 0, n as u64),
                Op::Fill(p, _, n) | Op::CopyOverlapping(p, _, n) => {
                    let n = f.as_int(n).map_or(1 << 40, |n| n as u64);
                    m.forget_overwritten(f, &whose, &|v| is_at_most.newest_first(&over, v, b).min(), p, 0, n)
                }
                Op::Call(_) | Op::Atomic(..) | Op::Fence | Op::Special(..) | Op::VolatileStore(..) | Op::SlotDone(_) => m.forget_what_this_may_change(f, &whose, i),
                Op::StopUnlessLess(x, y, _) => {
                    if let Some(n @ 1..) = f.as_int(y) {
                        is_at_most.add(x, b, n - 1);
                    }
                    let same_test = seen.get(Op::Cmp(Cc::LtU, x, y), T::I8);
                    if same_test.is_some_and(|(v, d)| over.dominates(d, b) && fact(&facts, v, b) == Some(1)) {
                        continue;
                    }
                    let k = key_of_result(op, T::No);
                    let x = seen.place(k);
                    if x.1 != NONE && over.dominates(x.2, b) {
                        continue;
                    }
                    *x = (k, i, b);
                }
                Op::StopIf(fails_if, ..) => facts.add(fails_if, b, 0),
                Op::Bin(..) | Op::Un(..) | Op::SpecialThatStays(_) | Op::Conv(..) | Op::Cmp(..) | Op::Select(..) | Op::Overflows(..) | Op::CheckedBin(..) => {
                    if let Op::Cmp(c, x, y) = op {
                        if !f.t(x).is_float() {
                            let opposite = seen.get(Op::Cmp(c.not(), x, y), T::I8).filter(|k| over.dominates(k.1, b)).and_then(|k| fact(&facts, k.0, b));
                            if let Some(n) = opposite {
                                let v = f.int(T::I8, (n == 0) as i64);
                                new.resize(f.all.len(), NONE);
                                new[i as usize] = v;
                                more = true;
                                continue;
                            }
                        }
                    }
                    let k = key_of_result(op, t);
                    let x = seen.place(k);
                    if x.1 != NONE && over.dominates(x.2, b) {
                        new[i as usize] = x.1;
                        more = true;
                        continue;
                    }
                    *x = (k, i, b);
                }
                _ => {}
            }
            out.push(i);
        }
        mem[b as usize] = Some(m);
        let mut end = std::mem::replace(&mut f.blocks[b as usize].end, End::Never);
        end.change(&mut |v| *v = look(&new, *v));
        if let End::If(c, x, y) = &mut end {
            if let Some(n) = fact(&facts, *c, b) {
                *c = f.int(T::I8, n);
            }
            loop {
                if let Some(n) = f.as_int(*c) {
                    end = End::Goto(if n != 0 { x.clone() } else { y.clone() });
                    ways_changed = true;
                    break;
                }
                match f.op(*c) {
                    Op::Bin(Bin::Xor, opposite, one) if f.as_int(one) == Some(1) => {
                        *c = opposite;
                        std::mem::swap(x, y);
                    }
                    Op::Cmp(cc @ (Cc::Eq | Cc::Ne), v, z) if f.as_int(z) == Some(0) && f.is_0_or_1(v) => {
                        *c = v;
                        if cc == Cc::Eq {
                            std::mem::swap(x, y);
                        }
                    }
                    _ => break,
                }
            }
        }
        if let End::Switch(c, l, _) = &mut end {
            while let Some((y, g)) = f.made_reversibly_from(*c) {
                *l = std::mem::take(l).into_iter().filter_map(|(n, t)| Some((g(n)?, t))).collect();
                *c = y;
                ways_changed = true;
            }
        }
        if let End::Switch(c, l, d) = &mut end {
            let known = f.as_int(*c).or_else(|| fact(&facts, *c, b));
            if let Some(n) = known {
                let to = l.iter().find(|x| x.0 == n).map_or(&*d, |x| &x.1);
                end = End::Goto(to.clone());
                ways_changed = true;
            } else if let Op::Select(k, x, y) = f.op(*c) {
                if let (Some(x), Some(y)) = (f.as_int(x), f.as_int(y)) {
                    let to = |n: i64| l.iter().find(|x| x.0 == n).map_or(&*d, |x| &x.1).clone();
                    end = End::If(k, to(x), to(y));
                    ways_changed = true;
                }
            } else {
                l.retain(|x| !same_way(&x.1, d));
                if l.is_empty() {
                    end = End::Goto(d.clone());
                }
            }
        }
        if let End::Switch(c, l, d) = &end {
            if let Some(better) = switch_on_what_it_is_chosen_by(f, *c, l, d) {
                end = better;
                ways_changed = true;
            }
        }
        if let End::Switch(c, l, d) = &end {
            if let [(n, to)] = &l[..] {
                let n = f.int(f.t(*c), *n);
                let v = f.add(Op::Cmp(Cc::Eq, *c, n), T::I8);
                out.push(v);
                end = End::If(v, to.clone(), d.clone());
                ways_changed = true;
            }
        }
        if let End::If(c, x, y) = &end {
            if x.b == y.b {
                if same_way(x, y) {
                    end = End::Goto(x.clone());
                    ways_changed = true;
                } else if let Some((k, op, t)) = min_or_max_of_fractions(f, *c, x, y) {
                    let v = f.add(op, t);
                    out.push(v);
                    let mut to = x.clone();
                    to.args[k] = v;
                    end = End::Goto(to);
                    ways_changed = true;
                } else if x.args.iter().zip(&y.args).filter(|(a, b)| a != b).count() <= 2 && !x.args.iter().any(|v| f.t(*v).is_float()) {
                    let mut args = vec![];
                    for (p, q) in x.args.iter().zip(&y.args) {
                        let t = f.t(*p);
                        let mut op = Op::Select(*c, *p, *q);
                        args.push(match f.known_or_made_simpler(&mut op, t) {
                            Some(v) => v,
                            None => {
                                let v = f.add(op, t);
                                out.push(v);
                                v
                            }
                        });
                    }
                    end = End::Goto(To { b: x.b, args });
                    ways_changed = true;
                }
            }
        }
        new.resize(f.all.len(), NONE);
        f.blocks[b as usize].all = out;
        f.blocks[b as usize].end = end;
    }
    // WHY: Loops lead back to what was looked at before everything was known. If one has two starts, of which one just
    // went away, what comes around is now what was only made after it was asked for.
    if over.has_loop {
        over.order.iter().for_each(|b| replace_values(f, *b, &mut |v| *v = look(&new, *v)));
    }
    // WHY: Without a way back, new values are known to all that need them in the same round. Then another one can only find
    // more if the ways changed.
    shorten_ways(f) | ways_changed | more && over.has_loop
}
fn switch_on_what_it_is_chosen_by(f: &Func, c: V, l: &[(i64, To)], d: &To) -> Option<End> {
    let Chosen { from, is, limit, back, otherwise } = f.as_number_or_another_beyond_a_limit(c)?;
    let t = f.t(from);
    let to = |n: i64| l.iter().find(|x| x.0 == n).map_or(d, |x| &x.1);
    let beyond = to(otherwise);
    let mut new: Vec<(i64, To)> = l.iter().filter_map(|(n, to)| Some((back(*n)?, to.clone()))).filter(|x| is.of(x.0, limit, t)).collect();
    let never = |to: &To| f.blocks[to.b as usize].all.is_empty() && matches!(f.blocks[to.b as usize].end, End::Never);
    if !never(d) && !same_way(d, beyond) {
        const MOST_WITHOUT_A_CASE: usize = 8;
        let last = match is {
            Cc::LtU => cut(limit, t).checked_sub(1)?,
            Cc::LeU => cut(limit, t),
            _ => return None,
        };
        if last >= 256 {
            return None;
        }
        let without: Vec<i64> = (0..=last as i64).map(|n| sign(n, t)).filter(|n| !new.iter().any(|x| x.0 == *n)).collect();
        if without.len() > MOST_WITHOUT_A_CASE {
            return None;
        }
        new.extend(without.into_iter().map(|n| (n, d.clone())));
    }
    Some(End::Switch(from, new, beyond.clone()))
}
fn min_or_max_of_fractions(f: &Func, c: V, x: &To, y: &To) -> Option<(usize, Op, T)> {
    let mut differ = (0..x.args.len()).filter(|k| x.args[*k] != y.args[*k]);
    let (Some(k), None) = (differ.next(), differ.next()) else { return None };
    let (Op::Cmp(cc @ (Cc::LtS | Cc::GtS), p, q), a, b) = (f.op(c), x.args[k], y.args[k]) else { return None };
    let less = (cc == Cc::LtS) == ((a, b) == (p, q));
    (f.t(p).is_float() && ((a, b) == (p, q) || (a, b) == (q, p))).then(|| (k, Op::Bin(if less { Bin::MinOrSecond } else { Bin::MaxOrSecond }, a, b), f.t(p)))
}
pub fn mask_fractions_in_place(f: &mut Watched) -> bool {
    let mut more = false;
    fn make(f: &mut Func, x: V, t: T, deep: u32, new: &mut Vec<V>) -> Option<(V, bool)> {
        match f.op(x) {
            Op::Int(n) => Some((f.int(t, n), false)),
            Op::Conv(Conv::SameBits, y) if f.t(y) == t => Some((y, true)),
            Op::Bin(b @ (Bin::And | Bin::Or | Bin::Xor), p, q) if deep > 0 => {
                let (p, m) = make(f, p, t, deep - 1, new)?;
                let (q, n) = make(f, q, t, deep - 1, new)?;
                let v = f.add(Op::Bin(b, p, q), t);
                new.push(v);
                Some((v, m | n))
            }
            _ => None,
        }
    }
    if !f.blocks.iter().any(|b| b.all.iter().any(|i| matches!(f.op(*i), Op::Conv(Conv::SameBits, _)))) {
        return false;
    }
    let over = f.over();
    let f = f.to_change();
    for b in over.order.iter().copied() {
        let mut k = 0;
        while let Some(i) = f.blocks[b as usize].all.get(k).copied() {
            if let (Op::Conv(Conv::SameBits, x), true) = (f.op(i), f.t(i).is_float()) {
                let mut new = vec![];
                if let (Op::Bin(..), Some((v, true))) = (f.op(x), make(f, x, f.t(i), 3, &mut new)) {
                    more = true;
                    f.all[i as usize].op = f.op(v);
                    new.pop();
                    let n = new.len();
                    f.blocks[b as usize].all.splice(k..k, new);
                    k += n;
                }
            }
            k += 1;
        }
    }
    more
}
fn same_way(a: &To, b: &To) -> bool {
    a.b == b.b && a.args == b.args
}
fn read_constant(f: &mut Func, w: &dyn World, g: Gid, at: i64, t: T) -> Option<V> {
    let b = w.constant_data(g)?;
    if at < 0 || at as u64 + t.size() > b.bytes.len() as u64 {
        return None;
    }
    let at = at as usize;
    if let Some(l) = b.links.iter().find(|l| (l.0 as usize) < at + t.size() as usize && at < l.0 as usize + 8) {
        return (l.0 as usize == at && t == T::I64).then(|| f.add(Op::Global(l.1, l.2 as i32), T::I64));
    }
    let mut n = [0; 8];
    n[..t.size() as usize].copy_from_slice(&b.bytes[at..at + t.size() as usize]);
    Some(f.int(t, i64::from_le_bytes(n)))
}

fn go_past_blocks_that_only_decide(f: &mut Func, order: &[B]) -> bool {
    let mut more = false;
    let only_decides = |f: &Func, n: B| match &f.blocks[n as usize].all[..] {
        [] => !matches!(f.blocks[n as usize].end, End::Return(_) | End::Never),
        [i] => matches!(f.op(*i), Op::Cmp(..)) && matches!(f.blocks[n as usize].end, End::If(c, ..) if c == *i),
        _ => false,
    };
    let mut used_at_most = vec![];
    let some = order.iter().any(|b| *b != 0 && only_decides(f, *b));
    if some {
        used_at_most = vec![0u32; f.all.len()];
        for b in order {
            for i in &f.blocks[*b as usize].all {
                f.uses(*i, &mut |v| used_at_most[v as usize] += 1);
            }
            f.blocks[*b as usize].end.uses(&mut |v| used_at_most[v as usize] += 1);
        }
    }
    let params_are_only_used_in_it = |f: &Func, b: B, used_at_most: &[u32]| {
        let x = &f.blocks[b as usize];
        if x.params.len() > 8 {
            return false;
        }
        let mut count = [0u32; 8];
        let mut add = |v: V| {
            if let Some(i) = x.params.iter().position(|p| *p == v) {
                count[i] += 1;
            }
        };
        x.all.iter().for_each(|i| f.uses(*i, &mut add));
        x.end.uses(&mut add);
        x.params.iter().zip(count).all(|(p, n)| used_at_most[*p as usize] == n)
    };
    for b in order.iter().filter(|_| some) {
        let mut end = std::mem::replace(&mut f.blocks[*b as usize].end, End::Never);
        for t in end.targets_mut() {
            for _ in 0..8 {
                let n = t.b;
                if n == *b || !only_decides(f, n) {
                    break;
                }
                let x = &f.blocks[n as usize];
                let put = |v: V, t: &To| x.params.iter().position(|p| *p == v).map_or(v, |i| t.args[i]);
                let next = match (&x.end, x.all.first()) {
                    (End::Goto(u), None) => u,
                    (End::If(c, p, q), test) => {
                        let v = match test {
                            None => f.as_int(put(*c, t)),
                            Some(i) if i == c && used_at_most[*i as usize] == 1 => {
                                let Op::Cmp(cc, p, q) = f.op(*i) else { unreachable!() };
                                match (f.as_int(put(p, t)), f.as_int(put(q, t))) {
                                    (Some(m), Some(n)) => Some(compare(cc, m, n, f.t(p)) as i64),
                                    _ => None,
                                }
                            }
                            _ => None,
                        };
                        match v {
                            Some(0) => q,
                            Some(_) => p,
                            None => break,
                        }
                    }
                    (End::Switch(c, l, d), None) => match f.as_int(put(*c, t)) {
                        Some(n) => l.iter().find(|x| x.0 == n).map_or(d, |x| &x.1),
                        None => break,
                    },
                    _ => break,
                };
                if next.b == n || !params_are_only_used_in_it(f, n, &used_at_most) {
                    break;
                }
                let new = To { b: next.b, args: next.args.iter().map(|v| put(*v, t)).collect() };
                for v in &new.args {
                    if *v as usize >= used_at_most.len() {
                        used_at_most.resize(f.all.len(), 0);
                    }
                    used_at_most[*v as usize] += 1;
                }
                *t = new;
                more = true;
            }
        }
        f.blocks[*b as usize].end = end;
    }
    more
}
fn join_blocks_that_only_follow_each_other(f: &mut Func, order: Vec<B>) -> bool {
    let mut more = false;
    let mut new: Map<V, V> = Map::default();
    let mut ways_in = vec![0u32; f.blocks.len()];
    ways_in[0] = 1;
    for b in &order {
        f.blocks[*b as usize].end.targets().for_each(|t| ways_in[t.b as usize] += 1);
    }
    for b in order {
        while let End::Goto(t) = &f.blocks[b as usize].end {
            let n = t.b;
            if n == b || ways_in[n as usize] != 1 {
                break;
            }
            let args = t.args.clone();
            let next = std::mem::replace(&mut f.blocks[n as usize], Block { params: vec![], all: vec![], end: End::Never, cold: false });
            for (p, a) in next.params.iter().zip(args) {
                new.insert(*p, a);
            }
            let x = &mut f.blocks[b as usize];
            x.all.extend(next.all);
            x.end = next.end;
            more = true;
        }
    }
    if !new.is_empty() {
        let look = |v: &mut V| {
            while let Some(w) = new.get(v) {
                *v = *w;
            }
        };
        f.reachable_in_order().into_iter().for_each(|b| replace_values(f, b, &mut |v| look(v)));
    }
    more
}
fn shorten_ways(f: &mut Func) -> bool {
    let order = f.reachable_in_order();
    let more = go_past_blocks_that_only_decide(f, &order);
    let order = if more { f.reachable_in_order() } else { order };
    join_blocks_that_only_follow_each_other(f, order) | more
}

fn drop_unused(f: &mut Watched) {
    let over = f.over();
    let live = what_is_used(f, &over.order, &over.before);
    let is_as_it_should_be = |b: &B| {
        let x = &f.blocks[*b as usize];
        x.all.iter().all(|i| live[*i as usize]) && (*b == 0 || x.params.iter().enumerate().all(|(i, p)| live[*p as usize] && f.op(*p) == Op::Param(i as u32)))
    };
    if !over.order.iter().all(is_as_it_should_be) {
        keep_only(f.to_change(), &over.order, &live);
    }
}
fn drop_unused_once(f: &mut Func) {
    let order = f.reachable_in_order();
    let live = what_is_used(f, &order, &LeadingTo::new(f, &order));
    keep_only(f, &order, &live);
}
fn what_is_used(f: &Func, order: &[B], before: &LeadingTo) -> Vec<bool> {
    let mut live = vec![false; f.all.len()];
    let mut home: Vec<(B, u32)> = vec![(NONE, 0); f.all.len()];
    let mut todo: Vec<V> = vec![];
    let slot_written_to = |i: V| match f.op(i) {
        Op::Store(p, ..) | Op::CopyApartOrSame(p, ..) | Op::Fill(p, ..) => match f.op(p) {
            Op::Slot(s, _) => Some(s as usize),
            _ => None,
        },
        _ => None,
    };
    let mut writes_that_matter_once_it_is_looked_at: Vec<Vec<V>> = vec![vec![]; f.slots.len()];
    let mut mark = |v: V, todo: &mut Vec<V>| {
        if !std::mem::replace(&mut live[v as usize], true) {
            todo.push(v);
        }
    };
    for b in order {
        let x = &f.blocks[*b as usize];
        for (i, p) in x.params.iter().enumerate() {
            home[*p as usize] = (*b, i as u32);
        }
        for i in &x.all {
            if let Some(s) = slot_written_to(*i) {
                writes_that_matter_once_it_is_looked_at[s].push(*i);
            } else if !f.op(*i).can_go_if_unused() {
                mark(*i, &mut todo);
            }
        }
        match &x.end {
            End::If(v, ..) | End::Switch(v, ..) => mark(*v, &mut todo),
            End::Return(l) => l.iter().for_each(|v| mark(*v, &mut todo)),
            _ => {}
        }
    }
    while let Some(v) = todo.pop() {
        let (b, i) = home[v as usize];
        if b != NONE {
            for p in &before[b as usize] {
                f.blocks[*p as usize].end.targets().filter(|t| t.b == b).for_each(|t| mark(t.args[i as usize], &mut todo));
            }
        }
        if let Op::Slot(s, _) = f.op(v) {
            std::mem::take(&mut writes_that_matter_once_it_is_looked_at[s as usize]).into_iter().for_each(|w| mark(w, &mut todo));
        }
        let mut is_address_written_to = slot_written_to(v).is_some();
        f.uses(v, &mut |u| if !std::mem::take(&mut is_address_written_to) { mark(u, &mut todo) });
    }
    live
}
fn keep_only(f: &mut Func, order: &[B], live: &[bool]) {
    for b in order {
        let mut x = std::mem::replace(&mut f.blocks[*b as usize], Block { params: vec![], all: vec![], end: End::Never, cold: false });
        x.all.retain(|i| live[*i as usize]);
        for t in x.end.targets_mut() {
            if t.b == 0 {
                continue;
            }
            let params = if t.b == *b { &x.params } else { &f.blocks[t.b as usize].params };
            if params.iter().any(|p| !live[*p as usize]) {
                let mut i = 0;
                t.args.retain(|_| {
                    i += 1;
                    live[params[i - 1] as usize]
                });
            }
        }
        f.blocks[*b as usize] = x;
    }
    for b in order {
        if *b != 0 {
            let x = &mut f.blocks[*b as usize];
            x.params.retain(|p| live[*p as usize]);
            for (i, p) in x.params.iter().enumerate() {
                f.all[*p as usize].op = Op::Param(i as u32);
            }
        }
    }
}
fn mark_cold(f: &mut Func, also_what_is_rare: bool) {
    let order = f.reachable_in_order();
    let mut rare = vec![false; f.blocks.len()];
    if also_what_is_rare {
        for b in &order {
            rare[*b as usize] = f.blocks[*b as usize].all.iter().any(|i| matches!(f.op(*i), Op::Call(c) if f.calls[c as usize].effect.said_to_be_rare));
        }
    }
    mark_cold_what_only_leads_to(f, &order, &rare);
    if !rare.contains(&true) {
        return;
    }
    for b in rare_but_on_every_way_to_an_end(f, &order, &rare) {
        rare[b as usize] = false;
    }
    mark_cold_what_only_leads_to(f, &order, &rare);
}
fn mark_cold_what_only_leads_to(f: &mut Func, order: &[B], rare: &[bool]) {
    for b in order.iter().rev() {
        let cold = rare[*b as usize] || match &f.blocks[*b as usize].end {
            End::Never => true,
            e => e.targets().count() > 0 && e.targets().all(|t| f.blocks[t.b as usize].cold),
        };
        f.blocks[*b as usize].cold = cold && *b != 0;
    }
}
fn rare_but_on_every_way_to_an_end(f: &Func, order: &[B], rare: &[bool]) -> Vec<B> {
    let mut on_every_way = vec![];
    let mut seen = vec![false; f.blocks.len()];
    let mut todo = vec![0];
    while let Some(b) = todo.pop() {
        if !std::mem::replace(&mut seen[b as usize], true) {
            match &f.blocks[b as usize].end {
                End::Return(_) => return on_every_way,
                e => todo.extend(e.targets().map(|t| t.b).filter(|t| !rare[*t as usize] || seen[*t as usize])),
            }
        }
        if todo.is_empty() {
            let next = order.iter().copied().find(|b| rare[*b as usize] && !seen[*b as usize] && order.iter().any(|q| seen[*q as usize] && f.blocks[*q as usize].end.targets().any(|t| t.b == *b)));
            if let Some(b) = next {
                on_every_way.push(b);
                todo.push(b);
            }
        }
    }
    on_every_way
}

const SMALL: usize = 40;
const SAVED_BY_NO_ARG_TO_PASS: usize = 2;
const SAVED_BY_A_KNOWN_ARG: usize = 6;
const LARGEST_IF_WANTED: usize = 120;
const LARGE_CALLER: usize = 12_000;
const HARDLY_LONGER_THAN_THE_CALL: usize = 6;
const TOO_LARGE_ALSO_IF_CALLED_ONCE: usize = 400;

struct Position {
    in_block: u32,
    writes_before: u32,
}
#[derive(Clone, Copy)]
struct ReadToCompare {
    address: V,
    offset: i32,
    size: u64,
    with: V,
    comparison: V,
}
fn compare_neighbours_as_one(f: &mut Watched) -> bool {
    let mut uses = vec![0u32; f.all.len()];
    let mut home = vec![NONE; f.all.len()];
    let over = f.over();
    let order = &over.order;
    for b in order {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *b);
        x.all.iter().for_each(|i| f.uses(*i, &mut |v| uses[v as usize] += 1));
        x.end.uses(&mut |v| uses[v as usize] += 1);
    }
    let mut more = false;
    let mut at: Vec<Position> = f.all.iter().map(|_| Position { in_block: 0, writes_before: 0 }).collect();
    for b in order {
        let mut writes_before = 0;
        for (k, i) in f.blocks[*b as usize].all.iter().enumerate() {
            at[*i as usize] = Position { in_block: k as u32, writes_before };
            writes_before += matches!(f.op(*i), Op::Store(..) | Op::VolatileStore(..) | Op::CopyApartOrSame(..) | Op::CopyOverlapping(..) | Op::Fill(..) | Op::Atomic(..) | Op::Fence | Op::Call(_) | Op::Special(..) | Op::SlotDone(_) | Op::VolatileLoad(_)) as u32;
        }
        let ands: Vec<V> = f.blocks[*b as usize].all.iter().rev().copied().filter(|i| matches!(f.op(*i), Op::Bin(Bin::And, x, _) if matches!(f.op(x), Op::Bin(Bin::And, ..) | Op::Cmp(..)))).collect();
        let mut seen: Set<V> = Set::default();
        for top in ands {
            if seen.contains(&top) {
                continue;
            }
            let (mut todo, mut all_have_to_be_so) = (vec![top], vec![]);
            while let Some(v) = todo.pop() {
                if let Op::Bin(Bin::And, x, y) = f.op(v) {
                    if v == top || uses[v as usize] == 1 && home[v as usize] == *b {
                        seen.insert(v);
                        todo.extend([x, y]);
                        continue;
                    }
                }
                all_have_to_be_so.push(v);
            }
            let read = |f: &Func, v: V| match f.op(v) {
                Op::Load(p, o) if home[v as usize] == *b && uses[v as usize] == 1 && !f.t(v).is_float() => Some((p, o)),
                _ => None,
            };
            let mut parts: Vec<ReadToCompare> = vec![];
            for v in &all_have_to_be_so {
                if let Op::Cmp(Cc::Eq, x, y) = f.op(*v) {
                    if home[*v as usize] == *b && uses[*v as usize] == 1 {
                        let (x, y) = if read(f, x).is_some() { (x, y) } else { (y, x) };
                        if let Some((address, offset)) = read(f, x) {
                            parts.push(ReadToCompare { address, offset, size: f.t(x).size(), with: y, comparison: *v });
                        }
                    }
                }
            }
            parts.sort_by_key(|p| (p.address, p.offset));
            let Some([low, high]) = parts.windows(2).map(|w| [w[0], w[1]]).find(|[low, high]| {
                let writes_before_read = |v: V| at[if let Op::Cmp(_, x, y) = f.op(v) { if read(f, x).is_some() { x } else { y } } else { v } as usize].writes_before;
                let known_before = |v: V| f.as_int(v).is_some() || home[v as usize] != *b && home[v as usize] != NONE;
                let size = low.size as i64;
                let writes = writes_before_read(low.comparison);
                low.address == high.address && low.size == high.size && size < 8 && low.offset as i64 + size == high.offset as i64 && writes == writes_before_read(high.comparison)
                    && match (read(f, low.with), read(f, high.with)) {
                        (Some((p, o)), Some((q, r))) => p == q && o as i64 + size == r as i64 && at[low.with as usize].writes_before == writes && at[high.with as usize].writes_before == writes,
                        _ => known_before(low.with) && known_before(high.with),
                    }
            }) else { continue };
            let (x, y, c, d) = (low.with, high.with, low.comparison, high.comparison);
            let t = T::int(low.size * 2);
            let f = f.to_change();
            let mut new = vec![];
            let mut put = |f: &mut Func, mut op: Op, t: T| f.known_or_made_simpler(&mut op, t).unwrap_or_else(|| {
                let v = f.add(op, t);
                new.push(v);
                v
            });
            let one = put(f, Op::Load(low.address, low.offset), t);
            let other = if let Some((q, r)) = read(f, x) { put(f, Op::Load(q, r), t) } else {
                let (x, y) = (put(f, Op::Conv(Conv::ZeroExtend, x), t), put(f, Op::Conv(Conv::ZeroExtend, y), t));
                let by = f.int(t, low.size as i64 * 8);
                let y = put(f, Op::Bin(Bin::Shl, y, by), t);
                put(f, Op::Bin(Bin::Or, x, y), t)
            };
            let after_which_all_of_it_is_there = [c, d].into_iter().flat_map(|c| if let Op::Cmp(_, x, y) = f.op(c) { [x, y] } else { [c, c] }).filter(|v| home[*v as usize] == *b).max_by_key(|v| at[*v as usize].in_block).unwrap();
            let l = std::mem::take(&mut f.blocks[*b as usize].all);
            let user = |f: &Func, c: V| l.iter().position(|i| matches!(f.op(*i), Op::Bin(Bin::And, x, y) if x == c || y == c)).unwrap();
            let (asked_first, asked_last) = if user(f, c) > user(f, d) { (d, c) } else { (c, d) };
            let sure = f.int(T::I8, 1);
            f.change(l[user(f, asked_first)], &mut |v| if *v == asked_first { *v = sure });
            f.all[asked_last as usize].op = Op::Cmp(Cc::Eq, one, other);
            let mut l: Vec<V> = l.into_iter().filter(|v| *v != c && *v != d).collect();
            let k = l.iter().position(|v| *v == after_which_all_of_it_is_there).unwrap() + 1;
            new.push(asked_last);
            l.splice(k..k, new);
            f.blocks[*b as usize].all = l;
            more = true;
            // WHY: `at` isn't right for this block any more.
            break;
        }
    }
    more
}

fn test_last_if_only_the_end_asks(f: &mut Func, b: usize) {
    let End::If(c, ..) = f.blocks[b].end else { return };
    let all = &f.blocks[b].all;
    let at = all.iter().position(|i| *i == c);
    let mut asked = false;
    all.iter().for_each(|i| f.uses(*i, &mut |v| asked |= v == c));
    if let (Some(k), false, Op::Cmp(Cc::Eq | Cc::Ne, ..)) = (at, asked, f.op(c)) {
        f.blocks[b].all.remove(k);
        f.blocks[b].all.push(c);
    }
}
fn compare_as_the_processor_does_best(f: &mut Watched) -> bool {
    let mut more = false;
    let over = f.over();
    let f = f.to_change();
    let mut counted_on: Map<(V, i64), (V, B)> = Map::default();
    for b in over.order.iter().map(|b| *b as usize) {
        test_last_if_only_the_end_asks(f, b);
        for k in 0..f.blocks[b].all.len() {
            let i = f.blocks[b].all[k];
            match f.op(i) {
                Op::Bin(Bin::Add, p, n) if f.t(i).size() >= 4 && !f.t(i).is_float() => {
                    if let Some(n) = f.as_int(n) {
                        counted_on.entry((p, n)).or_insert((i, b as B));
                    }
                }
                Op::Cmp(c, x, y) => {
                    let t = f.t(x);
                    if let (Cc::Eq | Cc::Ne, Some(n)) = (c, f.as_int(y)) {
                        if let (true, Some((counted_down, _))) = (n != 0, counted_on.get(&(x, sign(n.wrapping_neg(), t))).filter(|m| over.dominates(m.1, b as B))) {
                            let zero = f.int(t, 0);
                            f.all[i as usize].op = Op::Cmp(c, *counted_down, zero);
                            more = true;
                            continue;
                        }
                    }
                    let Op::Conv(Conv::ZeroExtend, not_widened) = f.op(x) else { continue };
                    let u = f.t(not_widened);
                    let q = match (f.op(y), f.as_int(y)) {
                        (Op::Conv(Conv::ZeroExtend, q), _) if f.t(q) == u => q,
                        (_, Some(n)) if cut(n, t) == cut(n, u) => f.int(u, sign(n, u)),
                        _ => continue,
                    };
                    let c = match c {
                        Cc::LtS => Cc::LtU,
                        Cc::LeS => Cc::LeU,
                        Cc::GtS => Cc::GtU,
                        Cc::GeS => Cc::GeU,
                        c => c,
                    };
                    f.all[i as usize].op = Op::Cmp(c, not_widened, q);
                    more = true;
                }
                _ => {}
            }
        }
    }
    more
}

thread_local! {
    pub static SHOW_EVERY_STEP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
thread_local!(static LAST: std::cell::RefCell<Option<Func>> = const { std::cell::RefCell::new(None) });
fn trace(what: &str, f: &Func) {
    if cfg!(feature = "sound") {
        if let Err(e) = sound(f) {
            panic!("{what}: {e}\n{f}\nBefore that:\n{}", LAST.take().unwrap());
        }
        LAST.set(Some(f.clone()));
    }
    if SHOW_EVERY_STEP.get() {
        eprintln!("---- {what}\n{f}");
    }
}
fn has_loop(f: &Func) -> bool {
    let mut seen = vec![false; f.blocks.len()];
    f.reachable_in_order().iter().any(|b| {
        seen[*b as usize] = true;
        f.blocks[*b as usize].end.targets().any(|t| seen[t.b as usize])
    })
}
pub fn optimise(raw: Func, w: &dyn World) -> Func {
    let mut f = raw;
    for c in &mut f.calls {
        if let Callee::Global(g) = c.to {
            c.effect = w.does(g).unwrap_or(EffectOnMemory::ALL);
        }
    }
    trace("raw", &f);
    inline(&mut f, w);
    work(Watched::new(f), w)
}
fn forget_which_facts_they_are_about(f: &mut Func) {
    f.all.iter_mut().for_each(|i| i.of = SaidOfNumber::NOTHING);
}
pub fn optimise_again_with_facts(f: &Func, w: &dyn World) -> Func {
    let mut f = f.clone();
    for b in 0..f.blocks.len() {
        let mut all = std::mem::take(&mut f.blocks[b].all);
        all.retain(|i| !matches!(f.op(*i), Op::Note(..)));
        f.blocks[b].all = all;
    }
    if let (true, Some(k)) = (cfg!(feature = "doubt"), w.whole_program_facts()) {
        prove::check_spans_when_it_runs(&mut f, k);
    }
    let mut f = work(Watched::new(f), w);
    forget_which_facts_they_are_about(&mut f);
    f
}
fn work(mut f: Watched, w: &dyn World) -> Func {
    f.to_change().end_after_never_returning();
    trace("inlined", &f);
    promote::take_the_stack_apart(&mut f);
    trace("promoted", &f);
    let mut round_may_find_more = true;
    for _ in 0..6 {
        f.to_change().end_after_never_returning();
        let more = round(&mut f, w);
        trace("a round", &f);
        drop_unused(&mut f);
        // WHY: most tables have a place for each value, also for those that are gone.
        let most_values_are_gone = f.all.len() > 2 * f.steps();
        if most_values_are_gone {
            f.to_change().renumber_without_what_is_gone();
        }
        trace("swept", &f);
        let more = more || bits::leave_out_bits_that_nobody_asks_for(&mut f);
        trace("only bits that matter", &f);
        let more = more || together::fewer_steps_for_the_same(&mut f);
        trace("fewer steps", &f);
        let more = more | loops::thread_jumps(&mut f);
        trace("threaded", &f);
        let more = more | copies::read_from_the_original(&mut f) | copies::read_constant_tables_in_place(&mut f, w) | moved::build_in_place(&mut f);
        trace("copied less", &f);
        let known_now_without_going_through_the_stack = promote::take_the_stack_apart(&mut f);
        if !(known_now_without_going_through_the_stack | more) {
            round_may_find_more = false;
            break;
        }
        trace("promoted again", &f);
    }
    let so_far_only_its_callers_wait_for_it = w.is_optimised_again_with_facts_later() && !f.has_contract_or_proof && !may_be_inlined(&f);
    if so_far_only_its_callers_wait_for_it {
        return finished(f);
    }
    for _ in 0..8 {
        if !compare_neighbours_as_one(&mut f) {
            break;
        }
        round_may_find_more = round(&mut f, w);
        drop_unused(&mut f);
        trace("side by side", &f);
    }
    let has_loops = has_loop(&f);
    if has_loops && loops::test_at_their_end(&mut f) {
        promote::take_the_stack_apart(&mut f);
        round_may_find_more = true;
        trace("turned", &f);
    }
    for i in 0..3 {
        if std::mem::replace(&mut round_may_find_more, false) {
            round_may_find_more = round(&mut f, w);
            drop_unused(&mut f);
        }
        if has_loops && i < 2 && (loops::unroll_single_blocks(&mut f) | loops::unroll_several_blocks(&mut f)) {
            trace("unrolled", &f);
            promote::take_the_stack_apart(&mut f);
            round(&mut f, w);
            drop_unused(&mut f);
            promote::take_the_stack_apart(&mut f);
            round_may_find_more = round(&mut f, w);
            drop_unused(&mut f);
            trace("after unrolling", &f);
        }
        let more = recall::reuse_what_was_read_or_written(&mut f);
        trace("recalled", &f);
        let more = more | has_loops && carry::keep_in_a_register_for_the_next_time_around(&mut f);
        trace("carried", &f);
        if !(has_loops && loops::move_out_what_stays_the_same(&mut f) | more) {
            break;
        }
        round_may_find_more = true;
        trace("before loops", &f);
    }
    for _ in 0..2 {
        if !prove::leave_out_what_never_fails(&mut f, w.whole_program_facts()) {
            break;
        }
        trace("proven", &f);
        round_may_find_more = round(&mut f, w);
        drop_unused(&mut f);
        if has_loops && loops::move_out_what_stays_the_same(&mut f) || round_may_find_more {
            round_may_find_more = round(&mut f, w);
            drop_unused(&mut f);
        }
        trace("after proofs", &f);
    }
    if loops::choose_without_jumping(&mut f, loops::Choice::KnownOnEachWay) {
        trace("flags", &f);
        round_may_find_more = true;
        round(&mut f, w);
        drop_unused(&mut f);
        trace("flags are known", &f);
        if loops::thread_jumps(&mut f) {
            trace("threaded once more", &f);
            promote::take_the_stack_apart(&mut f);
            trace("promoted once more", &f);
            round(&mut f, w);
            drop_unused(&mut f);
        }
        if has_loops && loops::test_at_their_end(&mut f) {
            promote::take_the_stack_apart(&mut f);
            round(&mut f, w);
            drop_unused(&mut f);
            trace("turned again", &f);
        }
        trace("threaded again", &f);
    }
    if mask_fractions_in_place(&mut f) | loops::compare_once_with_both_limits(&mut f) | round_may_find_more {
        round(&mut f, w);
        drop_unused(&mut f);
        trace("ranges", &f);
    }
    for _ in 0..3 {
        if !loops::choose_without_jumping(&mut f, loops::Choice::KeptBetweenLimits) {
            break;
        }
        trace("chosen", &f);
        round(&mut f, w);
        drop_unused(&mut f);
    }
    if loops::count_without_jumping(&mut f) {
        trace("counted", &f);
        round(&mut f, w);
        drop_unused(&mut f);
    }
    // WHY: Last of all, because everything before this looks for comparisons the way `simple` puts them.
    if compare_as_the_processor_does_best(&mut f) {
        drop_unused(&mut f);
    }
    trace("done", &f);
    if cfg!(feature = "sound") {
        assert!(has_loops || !has_loop(&f), "a new loop");
    }
    finished(f)
}
fn finished(mut f: Watched) -> Func {
    f.to_change().effect = whose::effects(&f);
    mark_cold(f.to_change(), false);
    f.to_change().renumber_without_what_is_gone();
    f.done()
}
fn gives_the_same_if_asked_twice(f: &Func) -> bool {
    f.blocks.iter().flat_map(|b| &b.all).all(|i| {
        matches!(
            f.op(*i),
            Op::Bin(..) | Op::Un(..) | Op::SpecialThatStays(_) | Op::Conv(..) | Op::Cmp(..) | Op::Select(..) | Op::CheckedBin(..) | Op::Overflows(..) | Op::StopIf(..) | Op::StopUnlessLess(..) | Op::Load(..) | Op::Compare(..) | Op::Note(..) | Op::Gone
        )
    })
}
fn is_over_soon(f: &Func) -> bool {
    let over = Dominators::new(f);
    f.steps() <= 60 && over.order.iter().all(|b| f.blocks[*b as usize].end.targets().all(|t| !over.dominates(t.b, *b)))
}
pub fn may_be_inlined(f: &Func) -> bool {
    let size = f.steps();
    let most = SMALL + f.blocks[0].params.len() * (SAVED_BY_NO_ARG_TO_PASS + SAVED_BY_A_KNOWN_ARG);
    f.abi == Abi::Own && f.inline != Inline::Never && (f.inline == Inline::Always || size < TOO_LARGE_ALSO_IF_CALLED_ONCE || size <= LARGEST_IF_WANTED || size <= most)
}
fn inline(f: &mut Func, w: &dyn World) {
    let mut total = f.steps();
    let mut b = 0;
    let mut first = f.blocks.len();
    let mut an_old_value_is_unsteady = false;
    let mut doors = 0;
    while b < first {
        let mut at = b;
        let mut i = 0;
        while i < f.blocks[at].all.len() {
            let c = f.blocks[at].all[i];
            i += 1;
            let Op::Call(n) = f.op(c) else { continue };
            let Callee::Global(g) = f.calls[n as usize].to else { continue };
            if matches!(w.means(g), Means::AlwaysTrue) {
                match w.body_to_inline(g).filter(|i| !an_old_value_is_unsteady && gives_the_same_if_asked_twice(i) && is_over_soon(i)) {
                    Some(inner) => {
                        at = inline_call(f, at, i - 1, c, inner);
                        let one = f.int(T::I8, 1);
                        let no = f.add(Op::Bin(Bin::Xor, c, one), T::I8);
                        let sure = f.add(Op::StopIf(no, CANNOT_FAIL, Span(0)), T::No);
                        f.blocks[at].all.splice(0..0, [no, sure]);
                        i = 2;
                    }
                    None => {
                        i -= 1;
                        f.blocks[at].all.remove(i);
                        f.all[c as usize].op = Op::Int(1);
                    }
                }
                continue;
            }
            let Some(inner) = w.body_to_inline(g) else {
                if let Some(inner) = match w.means(g) { Means::OutsideOfContract(f) => Some(f), _ => None }.filter(|_| doors < 8) {
                    doors += 1;
                    at = inline_call(f, at, i - 1, c, inner);
                    i = 0;
                    first = f.blocks.len();
                }
                continue;
            };
            an_old_value_is_unsteady |= matches!(w.means(g), Means::ValueBefore) && !gives_the_same_if_asked_twice(inner);
            if !may_be_inlined(inner) {
                continue;
            }
            let size = inner.steps();
            let args = f.calls[n as usize].args.len();
            let known_args = f.calls[n as usize].args.iter().filter(|a| matches!(f.op(**a), Op::Int(_) | Op::Global(..))).count();
            let ok = match inner.inline {
                Inline::Always => true,
                Inline::Want => size <= LARGEST_IF_WANTED,
                _ => size <= SMALL + args * SAVED_BY_NO_ARG_TO_PASS + known_args * SAVED_BY_A_KNOWN_ARG,
            } || w.called_only_once(g) && size < TOO_LARGE_ALSO_IF_CALLED_ONCE;
            if !ok || total + size > LARGE_CALLER && size > HARDLY_LONGER_THAN_THE_CALL + args && inner.inline != Inline::Always {
                continue;
            }
            total += size;
            at = inline_call(f, at, i - 1, c, inner);
            i = 0;
        }
        b += 1;
    }
}
fn inline_call(f: &mut Func, b: usize, i: usize, c: V, inner: &Func) -> usize {
    let Op::Call(n) = f.op(c) else { unreachable!() };
    let call = f.calls[n as usize].clone();
    let shift = f.all.len() as V;
    let slots = f.slots.len() as u32;
    let calls = f.calls.len() as u32;
    let lists = f.args_of_special.len() as u32;
    let blocks = f.blocks.len() as B;
    f.slots.extend_from_slice(&inner.slots);
    for x in &inner.calls {
        let mut x = x.clone();
        if let Callee::Ptr(p) = &mut x.to {
            *p += shift;
        }
        x.args.iter_mut().for_each(|v| *v += shift);
        f.calls.push(x);
    }
    f.args_of_special.extend(inner.args_of_special.iter().map(|l| l.iter().map(|v| v + shift).collect::<Vec<_>>()));
    for x in &inner.all {
        let mut x = *x;
        match &mut x.op {
            Op::Slot(s, _) | Op::SlotDone(s) => *s += slots,
            Op::Call(c) => *c += calls,
            Op::Special(_, l) => *l += lists,
            op => each_use(op, &mut [], &mut [], &mut |v| *v += shift),
        }
        f.all.push(x);
    }
    let mut after = f.blocks[b].all.split_off(i + 1);
    f.blocks[b].all.pop();
    let block_after = blocks + inner.blocks.len() as B;
    let end = std::mem::replace(&mut f.blocks[b].end, End::Goto(To { b: blocks, args: call.args }));
    let mut params = vec![];
    if call.rets.0 != T::No {
        f.all[c as usize] = Ins { op: Op::Param(0), t: call.rets.0, of: SaidOfNumber::NOTHING };
        params.push(c);
    }
    if call.rets.1 != T::No {
        let second_result = after.iter().position(|v| f.op(*v) == Op::SecondResult(c));
        let v = match second_result {
            Some(s) => after.remove(s),
            None => f.add(Op::Undef, call.rets.1),
        };
        f.all[v as usize].op = Op::Param(1);
        params.push(v);
    }
    for x in &inner.blocks {
        let mut x = x.clone();
        x.params.iter_mut().chain(&mut x.all).for_each(|v| *v += shift);
        x.end.change(&mut |v| *v += shift);
        x.end.targets_mut().for_each(|t| t.b += blocks);
        if let End::Return(l) = &mut x.end {
            x.end = End::Goto(To { b: block_after, args: std::mem::take(l) });
        }
        f.blocks.push(x);
    }
    for k in 0..inner.slots.len() {
        let slot_is_free = f.add(Op::SlotDone(slots + k as u32), T::No);
        after.insert(0, slot_is_free);
    }
    f.blocks.push(Block { params, all: after, end, cold: f.blocks[b].cold });
    block_after as usize
}

pub fn bottom_up(all: &[Gid], leads: impl Fn(Gid, &mut dyn FnMut(Gid))) -> Vec<Gid> {
    let mut to_come = vec![false; all.iter().max().map_or(0, |g| *g as usize + 1)];
    all.iter().for_each(|g| to_come[*g as usize] = true);
    let mut comes_now = |g: Gid| to_come.get_mut(g as usize).is_some_and(std::mem::take);
    let mut out = Vec::with_capacity(all.len());
    let mut called: Vec<Gid> = vec![];
    let mut todo: Vec<(Gid, usize)> = vec![];
    for g in all {
        if !comes_now(*g) {
            continue;
        }
        todo.push((*g, called.len()));
        leads(*g, &mut |h| called.push(h));
        while let Some((g, from)) = todo.last().copied() {
            if called.len() == from {
                out.push(g);
                todo.pop();
            } else if let Some(h) = called.pop().filter(|h| comes_now(*h)) {
                todo.push((h, called.len()));
                leads(h, &mut |h| called.push(h));
            }
        }
    }
    out
}

fn drop_what_was_relied_on(f: &mut Func) {
    let mut some = false;
    for b in 0..f.blocks.len() {
        let mut all = std::mem::take(&mut f.blocks[b].all);
        let n = all.len();
        all.retain(|i| match f.op(*i) {
            Op::Note(..) => false,
            Op::StopIf(c, CANNOT_FAIL, _) => cfg!(feature = "doubt") || f.as_int(c).is_some(),
            _ => true,
        });
        some |= all.len() < n;
        f.blocks[b].all = all;
    }
    if some {
        drop_unused_once(f);
    }
}
fn short_compares_only_asked_if_equal(f: &Func) -> Map<V, Vec<V>> {
    let mut asked: Map<V, Vec<V>> = Map::default();
    for b in &f.blocks {
        for i in &b.all {
            if let Op::Compare(_, _, n) = f.op(*i) {
                if f.as_int(n).is_some_and(|n| (1..=16).contains(&n)) {
                    asked.insert(*i, vec![]);
                }
            }
        }
    }
    if !asked.is_empty() {
        for b in &f.blocks {
            for i in &b.all {
                match f.op(*i) {
                    Op::Cmp(Cc::Eq | Cc::Ne, v, z) if f.as_int(z) == Some(0) && asked.contains_key(&v) => asked.get_mut(&v).unwrap().push(*i),
                    _ => f.uses(*i, &mut |v| drop(asked.remove(&v))),
                }
            }
            b.end.uses(&mut |v| drop(asked.remove(&v)));
        }
    }
    asked
}
pub fn settle_well(f: &mut Func, w: &dyn World) {
    drop_what_was_relied_on(f);
    offsets::move_from_the_index_to_the_address(f);
    trace("offsets", f);
    fractions::stay_in_registers_for_fractions(f);
    trace("fractions", f);
    merge::blocks_that_do_the_same(f);
    trace("merge", f);
    settle(f, w);
}
pub fn settle(f: &mut Func, w: &dyn World) {
    drop_what_was_relied_on(f);
    let only_asked_if_equal = short_compares_only_asked_if_equal(f);
    for b in 0..f.blocks.len() {
        test_counter_after_counting(f, b);
        let old = std::mem::take(&mut f.blocks[b].all);
        let mut new = Vec::with_capacity(old.len());
        for i in old {
            let (name, args, t) = match f.op(i) {
                Op::Bin(b @ (Bin::DivU | Bin::DivS | Bin::RemU | Bin::RemS), x, y) if f.as_int(y).is_some() => {
                    divide_by_constant(f, i, b, x, f.as_int(y).unwrap(), &mut new);
                    new.push(i);
                    continue;
                }
                Op::Bin(Bin::Mul, x, n) if f.t(i).size() >= 4 && !f.t(i).is_float() && f.as_int(n).is_some_and(|n| n > 0 && n & 1 == 0 && an_address_can_be_that_many_times_something(n >> n.trailing_zeros())) => {
                    let (n, t) = (f.as_int(n).unwrap(), f.t(i));
                    let (few, by) = (f.int(t, n >> n.trailing_zeros()), f.int(t, n.trailing_zeros() as i64));
                    let v = f.add(Op::Bin(Bin::Mul, x, few), t);
                    f.all[i as usize].op = Op::Bin(Bin::Shl, v, by);
                    new.extend([v, i]);
                    continue;
                }
                Op::Fill(p, v, n) => {
                    if let (Some(size), Some(byte)) = (f.as_int(n).filter(|n| *n <= 64), f.as_int(v)) {
                        let mut at = 0;
                        while at < size {
                            let t = [T::I64, T::I32, T::I16, T::I8].into_iter().find(|t| t.size() as i64 <= size - at).unwrap();
                            let w = f.int(t, i64::from_le_bytes([byte as u8; 8]));
                            new.push(f.add(Op::Store(p, at as i32, w), T::No));
                            at += t.size() as i64;
                        }
                        continue;
                    }
                    (MemoryHelper::Fill, vec![p, v, n], T::No)
                }
                Op::Compare(p, q, n) if only_asked_if_equal.contains_key(&i) => {
                    let n = f.as_int(n).unwrap();
                    let t = match n { 8.. => T::I64, 4.. => T::I32, 2.. => T::I16, _ => T::I8 };
                    let mut all = vec![];
                    let ends_with_last_byte = n - t.size() as i64;
                    for o in [0, ends_with_last_byte] {
                        if o > 0 || all.is_empty() {
                            let x = f.add(Op::Load(p, o as i32), t);
                            let y = f.add(Op::Load(q, o as i32), t);
                            all.push((x, y));
                            new.extend([x, y]);
                        }
                    }
                    let (x, y) = if let [one] = all[..] { one } else {
                        let l: Vec<V> = all.iter().map(|(x, y)| f.add(Op::Bin(Bin::Xor, *x, *y), t)).collect();
                        let o = f.add(Op::Bin(Bin::Or, l[0], l[1]), t);
                        new.extend(l);
                        new.push(o);
                        (o, f.int(t, 0))
                    };
                    for u in &only_asked_if_equal[&i] {
                        let Op::Cmp(c, ..) = f.op(*u) else { unreachable!() };
                        f.all[*u as usize].op = Op::Cmp(c, x, y);
                    }
                    continue;
                }
                Op::CopyOverlapping(p, q, n) if f.as_int(n).is_some_and(|n| (1..=32).contains(&n)) => {
                    let n = f.as_int(n).unwrap();
                    let (mut at, mut writes_after_all_reads) = (0, vec![]);
                    while at < n {
                        let t = [T::I64, T::I32, T::I16, T::I8].into_iter().find(|t| t.size() as i64 <= n - at).unwrap();
                        let x = f.add(Op::Load(q, at as i32), t);
                        new.push(x);
                        writes_after_all_reads.push(f.add(Op::Store(p, at as i32, x), T::No));
                        at += t.size() as i64;
                    }
                    new.extend(writes_after_all_reads);
                    continue;
                }
                Op::CopyOverlapping(p, q, n) => (MemoryHelper::Move, vec![p, q, n], T::No),
                Op::Compare(p, q, n) => (MemoryHelper::Compare, vec![p, q, n], T::I32),
                _ => {
                    new.push(i);
                    continue;
                }
            };
            let to = Callee::Global(w.helper(name));
            f.calls.push(Call { to, args, rets: (t, T::No), abi: Abi::Own, never_returns: false, effect: EffectOnMemory::ALL, at: Span(0) });
            f.all[i as usize].op = Op::Call(f.calls.len() as u32 - 1);
            new.push(i);
        }
        f.blocks[b].all = new;
    }
    mark_cold(f, true);
    loops::keep_large_numbers_in_registers(f);
    let depth = loops_around_each(f);
    loops::work_out_where_it_is_needed(f, &depth);
}

fn an_address_can_be_that_many_times_something(n: i64) -> bool {
    matches!(n, 3 | 5 | 9)
}

// WHY: Granlund and Montgomery, "Division by invariant integers using multiplication".
fn divide_by_constant(f: &mut Func, i: V, b: Bin, x: V, by: i64, new: &mut Vec<V>) {
    let t = f.t(i);
    let bits = t.size() as u32 * 8;
    let signed = matches!(b, Bin::DivS | Bin::RemS);
    let d = if signed { sign(by, t).unsigned_abs() } else { cut(by, t) } as u128;
    if t.is_float() || d < 2 || !signed && d.is_power_of_two() || signed && by == sign(1 << (bits - 1), t) {
        return;
    }
    let mut step = |f: &mut Func, op: Op, t: T| {
        let v = f.add(op, t);
        new.push(v);
        v
    };
    let small = bits < 64;
    let fits_at_most_once = !signed && d > 1 << 63;
    let w = if small { step(f, Op::Conv(if signed { Conv::SignExtend } else { Conv::ZeroExtend }, x), T::I64) } else { x };
    let shift = |f: &mut Func, step: &mut dyn FnMut(&mut Func, Op, T) -> V, how: Bin, v: V, n: u32| {
        if n == 0 {
            return v;
        }
        let n = f.int(T::I64, n as i64);
        step(f, Op::Bin(how, v, n), T::I64)
    };
    let mut q = if signed && d.is_power_of_two() {
        let k = d.trailing_zeros();
        let below_zero = shift(f, &mut step, Bin::ShrS, w, if k == 1 { 0 } else { 63 });
        let to_round_towards_zero = shift(f, &mut step, Bin::ShrU, below_zero, 64 - k);
        let sum = step(f, Op::Bin(Bin::Add, w, to_round_towards_zero), T::I64);
        if matches!(b, Bin::RemS) {
            let n = f.int(T::I64, -(d as i64));
            let mut p = step(f, Op::Bin(Bin::And, sum, n), T::I64);
            if small {
                p = step(f, Op::Conv(Conv::Cut, p), t);
            }
            f.all[i as usize].op = Op::Bin(Bin::Sub, x, p);
            return;
        }
        let q = shift(f, &mut step, Bin::ShrS, sum, k);
        if sign(by, t) < 0 { step(f, Op::Un(Un::Neg, q), T::I64) } else { q }
    } else if signed {
        let near_enough_for_all_numbers = |(s, m): &(u32, u128)| m * d - (1 << (bits - 1 + s)) <= 1 << s;
        let (s, m) = (1..=bits).map(|s| (s, (1u128 << (bits - 1 + s)) / d + 1)).find(near_enough_for_all_numbers).unwrap();
        let k = f.int(T::I64, m as u64 as i64);
        let p = if small {
            let p = step(f, Op::Bin(Bin::Mul, w, k), T::I64);
            shift(f, &mut step, Bin::ShrS, p, bits - 1 + s)
        } else {
            let mut p = step(f, Op::Bin(Bin::HighS, w, k), T::I64);
            if m >> 63 != 0 {
                p = step(f, Op::Bin(Bin::Add, p, w), T::I64);
            }
            shift(f, &mut step, Bin::ShrS, p, s - 1)
        };
        let below = shift(f, &mut step, Bin::ShrU, w, 63);
        let q = step(f, Op::Bin(Bin::Add, p, below), T::I64);
        if sign(by, t) < 0 { step(f, Op::Un(Un::Neg, q), T::I64) } else { q }
    } else if fits_at_most_once {
        let k = f.int(t, by);
        let q = step(f, Op::Cmp(Cc::GeU, x, k), T::I8);
        step(f, Op::Conv(Conv::ZeroExtend, q), T::I64)
    } else {
        let find = |bits: u32| (0..=bits).map(|s| (s, (1u128 << (bits + s)).div_ceil(d))).find(|(s, m)| m * d - (1 << (bits + s)) <= 1 << s).unwrap();
        let (s, m) = if small { find(bits) } else { (0..=63).map(|s| (s, (1u128 << (64 + s)).div_ceil(d))).find(|(s, m)| m * d - (1 << (64 + s)) <= 1 << s).unwrap() };
        if small && m >> bits == 0 {
            let k = f.int(T::I64, m as i64);
            let p = step(f, Op::Bin(Bin::Mul, w, k), T::I64);
            shift(f, &mut step, Bin::ShrU, p, bits + s)
        } else if small {
            let k = f.int(T::I64, ((1u128 << 64) / d + 1) as u64 as i64);
            step(f, Op::Bin(Bin::HighU, w, k), T::I64)
        } else if m >> 64 == 0 {
            let k = f.int(T::I64, m as u64 as i64);
            let p = step(f, Op::Bin(Bin::HighU, w, k), T::I64);
            shift(f, &mut step, Bin::ShrU, p, s)
        } else {
            let without_its_65th_bit = f.int(T::I64, m as u64 as i64);
            let p = step(f, Op::Bin(Bin::HighU, w, without_its_65th_bit), T::I64);
            let rest = step(f, Op::Bin(Bin::Sub, w, p), T::I64);
            let half = shift(f, &mut step, Bin::ShrU, rest, 1);
            let p = step(f, Op::Bin(Bin::Add, half, p), T::I64);
            shift(f, &mut step, Bin::ShrU, p, s - 1)
        }
    };
    if small {
        q = step(f, Op::Conv(Conv::Cut, q), t);
    }
    f.all[i as usize].op = if matches!(b, Bin::RemU | Bin::RemS) {
        let d = f.int(t, by);
        let p = step(f, Op::Bin(Bin::Mul, q, d), t);
        Op::Bin(Bin::Sub, x, p)
    } else {
        let result = new.pop().unwrap();
        f.op(result)
    };
}

// WHY: Then the old number isn't needed any more, and the processor has already told whether the new one is zero.
fn test_counter_after_counting(f: &mut Func, b: usize) {
    let End::If(c, ..) = f.blocks[b].end else { return };
    let Op::Cmp(cc @ (Cc::Eq | Cc::Ne), x, n) = f.op(c) else { return };
    let (Some(n), false) = (f.as_int(n), f.t(x).is_float()) else { return };
    let all = &f.blocks[b].all;
    let (Some(at), Some((y, k))) = (all.iter().position(|v| *v == c), all.iter().find_map(|v| match f.op(*v) {
        Op::Bin(Bin::Add, p, k) if p == x => Some((*v, f.as_int(k)?)),
        _ => None,
    })) else { return };
    let used = all.iter().any(|v| {
        let mut yes = false;
        f.uses(*v, &mut |u| yes |= u == c);
        yes
    });
    if used {
        return;
    }
    let n = f.int(f.t(x), n.wrapping_add(k));
    f.all[c as usize].op = Op::Cmp(cc, y, n);
    let c = f.blocks[b].all.remove(at);
    f.blocks[b].all.push(c);
}
