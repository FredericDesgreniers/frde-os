//! Makes code faster without changing what it does: works things out once, forgets what nobody
//! needs, and puts small functions where they are called.
//!
//! Owns: every way to make a function do the same in less time, and what is proven of it on the way.
//! Never: knows where a function came from or what it's called. A function that does something else afterwards is a mistake here.
//! Instead: what it has to know of others is asked through `World`.
//! Distrusts: itself: with `sound`, every step is looked over.
mod copies;
mod lanes;
mod loops;
mod promote;
mod prove;
mod recall;
mod same;
mod spans;
mod whole;
mod whose;
use frde_base::*;
use frde_ir::*;
pub use {lanes::four, prove::doubt_spans, same::{mark, same}, spans::{Facts, Span}, whole::{From, Start, Told, Whole}};
use whose::Whose;

/// What a function is besides its code, for those who change others that call it.
#[derive(Clone, Copy)]
pub enum Means {
    /// What it's asked is so. Nobody has to look.
    Assume,
    /// What something was before.
    Old,
    /// The outside of a function with a contract, as it was written.
    Door(&'static Func),
    Other,
}
/// What a program has functions for when there is no instruction for it.
#[derive(Clone, Copy, Debug)]
pub enum Help {
    Move,
    Fill,
    Compare,
}
/// What is outside of the function that is looked at.
pub trait World {
    /// What is at an address that never changes.
    fn data(&self, g: Gid) -> Option<&'static Blob>;
    fn means(&self, g: Gid) -> Means;
    /// The function that does this.
    fn helper(&self, h: Help) -> Gid;
    /// Whether this is only called once.
    fn once(&self, g: Gid) -> bool;
    /// How it became, if it was made before. Those that don't pass `could_go_in` can be left out.
    fn done(&self, g: Gid) -> Option<&'static Func>;
    /// What calling it does, if it was made before.
    fn does(&self, g: Gid) -> Option<Does> {
        self.done(g).map(|f| f.does)
    }
    /// What the numbers of this function can be, if someone looked at the whole program.
    fn facts(&self) -> Option<&dyn Facts> {
        None
    }
}

fn look(new: &[V], mut v: V) -> V {
    while new[v as usize] != NONE {
        v = new[v as usize];
    }
    v
}
/// What a number can be at most, if that's easy to see.
fn at_most(f: &Func, below: &dyn Fn(V) -> Option<i64>, v: V, deep: u32) -> Option<i64> {
    if deep == 0 {
        return None;
    }
    let most = |v: V| at_most(f, below, v, deep - 1);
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
        Op::Conv(Conv::Zero, x) if f.t(x) != f.t(v) => most(x).or(Some((1i64 << (f.t(x).size() * 8)) - 1)),
        _ => None,
    };
    let r = match (r, below(v)) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    r.filter(|r| (0..1 << 40).contains(r))
}
/// An address as a place after another one: which one, and how far at least and at most.
fn reach(f: &Func, below: &dyn Fn(V) -> Option<i64>, mut v: V) -> (V, i64, i64) {
    let (mut low, mut high) = (0, 0);
    while let Op::Bin(Bin::Add, a, x) = f.op(v) {
        if let Some(n) = f.as_int(x) {
            (low, high) = (low + n, high + n);
        } else if let Some(n) = at_most(f, below, x, 5) {
            high += n;
        } else {
            break;
        }
        v = a;
    }
    (v, low, high)
}
struct Mem {
    all: Vec<(V, i32, T, V)>,
}
const MOST_KNOWN: usize = 32;
impl Mem {
    /// Forget what can be different after this was written.
    fn wrote(&mut self, f: &Func, whose: &Whose, below: &dyn Fn(V) -> Option<i64>, p: V, off: i32, size: u64) {
        let mine = std::cell::OnceCell::new();
        self.all.retain(|(q, o, t, _)| {
            if *q == p {
                return *o as i64 + t.size() as i64 <= off as i64 || off as i64 + size as i64 <= *o as i64;
            }
            whose.strangers(f, p, *q) || {
                // Another part of the same thing.
                let (a, from, to) = *mine.get_or_init(|| reach(f, below, p));
                let (b, start, end) = reach(f, below, *q);
                a == b && (to + off as i64 + size as i64 <= start + *o as i64 || end + *o as i64 + t.size() as i64 <= from + off as i64)
            }
        });
    }
    fn called(&mut self, f: &Func, whose: &Whose, i: V) {
        self.all.retain(|(q, ..)| !whose.hits(f, i, *q));
    }
}

/// Numbers that are known of values from some block on, in one list. Each says where the one before it is that is
/// about the same value.
#[derive(Default)]
struct Notes {
    last: Vec<u32>,
    all: Vec<(B, i64, u32)>,
}
impl Notes {
    fn add(&mut self, v: V, b: B, n: i64) {
        if self.last.len() <= v as usize {
            self.last.resize(v as usize + 1, NONE);
        }
        let last = std::mem::replace(&mut self.last[v as usize], self.all.len() as u32);
        self.all.push((b, n, last));
    }
    /// Those that are so in this block, the newest first.
    fn of<'a>(&'a self, over: &'a Over, v: V, b: B) -> impl Iterator<Item = i64> + 'a {
        let mut at = self.last.get(v as usize).copied().unwrap_or(NONE);
        std::iter::from_fn(move || {
            while let Some((from, n, next)) = self.all.get(at as usize) {
                at = *next;
                if over.over(*from, b) {
                    return Some(*n);
                }
            }
            None
        })
    }
}
/// All that makes two steps come to the same, as two numbers. Where it is in the source isn't a part of it.
fn key(op: Op, t: T) -> (u64, u64) {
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
        Op::Over(b, s, x, y, _) => (10 + s as u8, b as u8, 0, two(x, y)),
        Op::Spills(b, s, x, y) => (12 + s as u8, b as u8, 0, two(x, y)),
        Op::Bound(x, y, _) => (14, 0, 0, two(x, y)),
        _ => unreachable!(),
    };
    ((kind as u64) << 48 | (how as u64) << 40 | (t as u64) << 32 | c as u64, rest)
}
/// Which step came to the same before, and in which block. It has room for as many as it's made for.
struct Seen(Vec<((u64, u64), V, B)>);
impl Seen {
    fn new(most: usize) -> Seen {
        Seen(vec![((0, 0), NONE, 0); (most * 2 + 1).next_power_of_two()])
    }
    /// Where this is, or would be.
    fn at(&self, k: (u64, u64)) -> usize {
        let most = self.0.len() - 1;
        let h = (k.0 ^ k.0 >> 29 ^ k.1.wrapping_mul(0x517c_c1b7_2722_0a95)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut i = (h >> 32) as usize & most;
        while self.0[i].1 != NONE && self.0[i].0 != k {
            i = (i + 1) & most;
        }
        i
    }
    fn place(&mut self, k: (u64, u64)) -> &mut ((u64, u64), V, B) {
        let i = self.at(k);
        &mut self.0[i]
    }
    fn get(&self, op: Op, t: T) -> Option<(V, B)> {
        let x = self.0[self.at(key(op, t))];
        (x.1 != NONE).then_some((x.1, x.2))
    }
}
/// Gives the values that a block uses other names.
fn rename(f: &mut Func, b: B, to: &mut dyn FnMut(&mut V)) {
    let all = std::mem::take(&mut f.blocks[b as usize].all);
    all.iter().for_each(|i| f.change(*i, to));
    f.blocks[b as usize].all = all;
    f.blocks[b as usize].end.change(to);
}

/// One round over all of it. Says whether another one may find more.
fn round(f: &mut Func, w: &dyn World) -> bool {
    // A choice between less, the same and more is made by comparing.
    for b in 0..f.blocks.len() {
        let End::Switch(c, l, d) = &f.blocks[b].end else { continue };
        let Some((p, q, signed)) = f.three(*c) else { continue };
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
    // What is copied in one go is a number like any other.
    for b in 0..f.blocks.len() {
        let whole = |f: &Func, i: V| match f.op(i) {
            Op::Copy(p, q, n @ (1 | 2 | 4 | 8)) => Some((p, q, n)),
            Op::Move(p, q, n) => f.as_int(n).filter(|n| matches!(n, 1 | 2 | 4 | 8)).map(|n| (p, q, n as u32)),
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
    let over = Over::new(f);
    let n = f.blocks.len();
    // Whether something is written while anything is known of what is in memory.
    let (mut steps, mut asks, mut known) = (0, false, vec![false; n]);
    for b in &over.order {
        let mut some = matches!(over.before[*b as usize][..], [q] if known[q as usize]);
        let all = &f.blocks[*b as usize].all;
        steps += all.len();
        for i in all {
            match f.op(*i) {
                Op::Load(..) => some = true,
                Op::Store(..) => {
                    asks |= some;
                    some = true;
                }
                Op::Copy(..) | Op::Fill(..) | Op::Move(..) | Op::Call(_) | Op::Atomic(..) | Op::Fence | Op::Special(..) | Op::Put(..) | Op::Done(_) => asks |= some,
                _ => {}
            }
        }
        known[*b as usize] = some;
    }
    // Without a way back, new values are known to all that need them in the same round. Another one can
    // only find more if the ways changed.
    let mut turned = false;
    let whose = if asks { Whose::new(f, &over.order) } else { Whose::nobody() };
    // What has been shown to be at most this, and from where on.
    let mut under = Notes::default();
    let mut new: Vec<V> = vec![NONE; f.all.len()];
    // What is the same everywhere only has to be there once.
    f.known.clear();
    let mut floats = Seen::new(f.all.iter().filter(|i| i.op.floats()).count());
    for v in 0..f.all.len() {
        let Ins { op, t, .. } = f.all[v];
        if op.floats() {
            let k = key(op, t);
            let x = floats.place(k);
            if x.1 != NONE {
                new[v] = x.1;
                continue;
            }
            *x = (k, v as V, 0);
            if let Op::Int(n) = op {
                f.known.insert((t, n), v as V);
            }
        }
    }
    let mut seen = Seen::new(steps);
    // What a value is in a block and below it.
    let mut facts = Notes::default();
    let mut mem: Vec<Option<Mem>> = (0..n).map(|_| None).collect();
    let mut more = false;
    let fact = |facts: &Notes, v: V, b: B| facts.of(&over, v, b).next();
    for b in &over.order {
        let b = *b;
        // A parameter that is the same on every way isn't needed.
        let before = &over.before[b as usize];
        // A loop that nothing leads into any more would only be told about itself.
        let from_outside = || before.iter().any(|q| !over.over(b, *q) && f.blocks[*q as usize].end.targets().any(|t| t.b == b));
        if b != 0 && !f.blocks[b as usize].params.is_empty() && from_outside() {
            let params = f.blocks[b as usize].params.clone();
            for (k, p) in params.iter().enumerate() {
                let mut same = NONE;
                let mut several = false;
                for q in before {
                    for t in f.blocks[*q as usize].end.targets().filter(|t| t.b == b) {
                        let v = look(&new, t.args[k]);
                        let same_int = |a: V, b: V| f.all[a as usize].t == f.all[b as usize].t && f.op(a).floats() && f.op(a) == f.op(b);
                        if v == *p || v == same || same != NONE && same_int(v, same) {
                            continue;
                        }
                        several |= same != NONE;
                        same = v;
                    }
                }
                if !several && same != NONE {
                    new[*p as usize] = same;
                    more = true;
                }
            }
        }
        if let [q] = before[..] {
            // What was tested on the only way here is known.
            let mut learn = |v: V, n: i64| facts.add(v, b, n);
            match &f.blocks[q as usize].end {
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
            mem[b as usize] = mem[q as usize].as_ref().filter(|m| !m.all.is_empty()).map(|m| Mem { all: m.all.clone() });
        }
        let mut m = mem[b as usize].take().unwrap_or(Mem { all: vec![] });
        let old = std::mem::take(&mut f.blocks[b as usize].all);
        let mut out = Vec::with_capacity(old.len());
        for i in old {
            f.change(i, &mut |v| *v = look(&new, *v));
            let t = f.t(i);
            let mut op = f.op(i);
            // What a test says is known if the same was tested before.
            match &mut op {
                Op::Check(c, ..) | Op::Select(c, ..) => {
                    if let Some(n) = fact(&facts, *c, b) {
                        *c = f.int(T::I8, n);
                    }
                }
                Op::Compare(_, _, n) | Op::Move(_, _, n) | Op::Fill(_, _, n) => {
                    if let Some(k) = fact(&facts, *n, b) {
                        *n = f.int(T::I64, k);
                    }
                }
                _ => {}
            }
            let same = f.simple(&mut op, t);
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
                    // From one of two places that were both read before.
                    if let Op::Select(k, a, b) = f.op(p) {
                        let there = |p: V| m.all.iter().find(|k| (k.0, k.1) == (p, o) && k.2 == t).map(|k| look(&new, k.3));
                        if let (Some(a), Some(b)) = (there(a), there(b)) {
                            if !t.is_float() {
                                f.all[i as usize].op = Op::Select(k, a, b);
                                more = true;
                                out.push(i);
                                continue;
                            }
                        }
                    }
                    if let Op::Global(g, go) = f.op(p) {
                        if let Some(v) = constant(f, w, g, go as i64 + o as i64, t) {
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
                    m.wrote(f, &whose, &|v| under.of(&over, v, b).min(), p, o, vt.size());
                    if m.all.len() < MOST_KNOWN {
                        m.all.push((p, o, vt, v));
                    }
                }
                Op::Copy(p, _, n) => m.wrote(f, &whose, &|v| under.of(&over, v, b).min(), p, 0, n as u64),
                Op::Fill(p, _, n) | Op::Move(p, _, n) => {
                    let n = f.as_int(n).map_or(1 << 40, |n| n as u64);
                    m.wrote(f, &whose, &|v| under.of(&over, v, b).min(), p, 0, n)
                }
                Op::Call(_) | Op::Atomic(..) | Op::Fence | Op::Special(..) | Op::Put(..) | Op::Done(_) => m.called(f, &whose, i),
                Op::Bound(x, y, _) => {
                    if let Some(n @ 1..) = f.as_int(y) {
                        under.add(x, b, n - 1);
                    }
                    // The same as a test before it.
                    if let Some((v, d)) = seen.get(Op::Cmp(Cc::LtU, x, y), T::I8) {
                        if over.over(d, b) && fact(&facts, v, b) == Some(1) {
                            continue;
                        }
                    }
                    let k = key(op, T::No);
                    let x = seen.place(k);
                    if x.1 != NONE && over.over(x.2, b) {
                        continue;
                    }
                    *x = (k, i, b);
                }
                Op::Check(c, ..) => {
                    // From here on it's not so.
                    facts.add(c, b, 0);
                }
                Op::Bin(..) | Op::Un(..) | Op::Conv(..) | Op::Cmp(..) | Op::Select(..) | Op::Spills(..) | Op::Over(..) => {
                    // The opposite may have been tested.
                    if let Op::Cmp(c, x, y) = op {
                        if !f.t(x).is_float() {
                            let known = seen.get(Op::Cmp(c.not(), x, y), T::I8).filter(|k| over.over(k.1, b)).and_then(|k| fact(&facts, k.0, b));
                            if let Some(n) = known {
                                let v = f.int(T::I8, (n == 0) as i64);
                                new.resize(f.all.len(), NONE);
                                new[i as usize] = v;
                                more = true;
                                continue;
                            }
                        }
                    }
                    let k = key(op, t);
                    let x = seen.place(k);
                    if x.1 != NONE && over.over(x.2, b) {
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
        // A test of which the result is known.
        if let End::If(c, x, y) = &mut end {
            if let Some(n) = fact(&facts, *c, b) {
                *c = f.int(T::I8, n);
            }
            loop {
                if let Some(n) = f.as_int(*c) {
                    end = End::Goto(if n != 0 { x.clone() } else { y.clone() });
                    turned = true;
                    break;
                }
                // Turned around, so that nothing has to be turned around while it runs.
                match f.op(*c) {
                    Op::Bin(Bin::Xor, v, one) if f.as_int(one) == Some(1) => {
                        *c = v;
                        std::mem::swap(x, y);
                    }
                    Op::Cmp(cc @ (Cc::Eq | Cc::Ne), v, z) if f.as_int(z) == Some(0) && f.is_truth(v) => {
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
            while let Some((y, g)) = f.under(*c) {
                *l = std::mem::take(l).into_iter().filter_map(|(n, t)| Some((g(n)?, t))).collect();
                *c = y;
                turned = true;
            }
        }
        if let End::Switch(c, l, d) = &mut end {
            let known = f.as_int(*c).or_else(|| fact(&facts, *c, b));
            if let Some(n) = known {
                let to = l.iter().find(|x| x.0 == n).map_or(&*d, |x| &x.1);
                end = End::Goto(to.clone());
                turned = true;
            } else if let Op::Select(k, x, y) = f.op(*c) {
                if let (Some(x), Some(y)) = (f.as_int(x), f.as_int(y)) {
                    let to = |n: i64| l.iter().find(|x| x.0 == n).map_or(&*d, |x| &x.1).clone();
                    end = End::If(k, to(x), to(y));
                    turned = true;
                }
            } else {
                l.retain(|x| !same_way(&x.1, d));
                if l.is_empty() {
                    end = End::Goto(d.clone());
                }
            }
        }
        if let End::Switch(c, l, d) = &end {
            if let [(n, to)] = &l[..] {
                let n = f.int(f.t(*c), *n);
                let v = f.add(Op::Cmp(Cc::Eq, *c, n), T::I8);
                out.push(v);
                end = End::If(v, to.clone(), d.clone());
                turned = true;
            }
        }
        if let End::If(c, x, y) = &end {
            if x.b == y.b {
                if same_way(x, y) {
                    end = End::Goto(x.clone());
                    turned = true;
                } else if let Some((k, op, t)) = least(f, *c, x, y) {
                    let v = f.add(op, t);
                    out.push(v);
                    let mut to = x.clone();
                    to.args[k] = v;
                    end = End::Goto(to);
                    turned = true;
                } else if x.args.iter().zip(&y.args).filter(|(a, b)| a != b).count() <= 2 && !x.args.iter().any(|v| f.t(*v).is_float()) {
                    // Both ways end at the same place, so only the values differ.
                    let mut args = vec![];
                    for (p, q) in x.args.iter().zip(&y.args) {
                        let t = f.t(*p);
                        let mut op = Op::Select(*c, *p, *q);
                        args.push(match f.simple(&mut op, t) {
                            Some(v) => v,
                            None => {
                                let v = f.add(op, t);
                                out.push(v);
                                v
                            }
                        });
                    }
                    end = End::Goto(To { b: x.b, args });
                    turned = true;
                }
            }
        }
        new.resize(f.all.len(), NONE);
        f.blocks[b as usize].all = out;
        f.blocks[b as usize].end = end;
    }
    // Loops lead back to what was looked at before everything was known. If one has two starts, of which one just went
    // away, what comes around is now what was only made after it was asked for.
    if over.around {
        over.order.iter().for_each(|b| rename(f, *b, &mut |v| *v = look(&new, *v)));
    }
    ways(f) | turned | more && over.around
}
/// The smaller or the larger one of two fractions.
fn least(f: &Func, c: V, x: &To, y: &To) -> Option<(usize, Op, T)> {
    let mut differ = (0..x.args.len()).filter(|k| x.args[*k] != y.args[*k]);
    let (Some(k), None) = (differ.next(), differ.next()) else { return None };
    let (Op::Cmp(cc @ (Cc::LtS | Cc::GtS), p, q), a, b) = (f.op(c), x.args[k], y.args[k]) else { return None };
    let less = (cc == Cc::LtS) == ((a, b) == (p, q));
    (f.t(p).is_float() && ((a, b) == (p, q) || (a, b) == (q, p))).then(|| (k, Op::Bin(if less { Bin::Min } else { Bin::Max }, a, b), f.t(p)))
}
/// Bits of a fraction that are looked at as a whole number, and then as a fraction again, stay where they are.
pub fn masks(f: &mut Func) -> bool {
    let mut more = false;
    fn make(f: &mut Func, x: V, t: T, deep: u32, new: &mut Vec<V>) -> Option<(V, bool)> {
        match f.op(x) {
            Op::Int(n) => Some((f.int(t, n), false)),
            Op::Conv(Conv::Bits, y) if f.t(y) == t => Some((y, true)),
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
    for b in f.order() {
        let mut k = 0;
        while let Some(i) = f.blocks[b as usize].all.get(k).copied() {
            if let (Op::Conv(Conv::Bits, x), true) = (f.op(i), f.t(i).is_float()) {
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
/// A number that never changes.
fn constant(f: &mut Func, w: &dyn World, g: Gid, at: i64, t: T) -> Option<V> {
    let b = w.data(g)?;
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

/// Shorter ways: joins blocks that only follow each other, and goes past those that do nothing.
fn ways(f: &mut Func) -> bool {
    let mut more = false;
    let order = f.order();
    // A block that nothing is done in, except for the test that it ends with.
    let idle = |f: &Func, n: B| match &f.blocks[n as usize].all[..] {
        [] => !matches!(f.blocks[n as usize].end, End::Return(_) | End::Never),
        [i] => matches!(f.op(*i), Op::Cmp(..)) && matches!(f.blocks[n as usize].end, End::If(c, ..) if c == *i),
        _ => false,
    };
    // How often each value is used, to know which only matter in their own block.
    let mut used = vec![];
    let some = order.iter().any(|b| *b != 0 && idle(f, *b));
    if some {
        used = vec![0u32; f.all.len()];
        for b in &order {
            for i in &f.blocks[*b as usize].all {
                f.uses(*i, &mut |v| used[v as usize] += 1);
            }
            f.blocks[*b as usize].end.uses(&mut |v| used[v as usize] += 1);
        }
    }
    // For blocks that only decide: how often their parameters are used in them.
    let own = |f: &Func, b: B, used: &[u32]| {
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
        x.params.iter().zip(count).all(|(p, n)| used[*p as usize] == n)
    };
    for b in order.iter().filter(|_| some) {
        let mut end = std::mem::replace(&mut f.blocks[*b as usize].end, End::Never);
        for t in end.targets_mut() {
            for _ in 0..8 {
                let n = t.b;
                if n == *b || !idle(f, n) {
                    break;
                }
                let x = &f.blocks[n as usize];
                let put = |v: V, t: &To| x.params.iter().position(|p| *p == v).map_or(v, |i| t.args[i]);
                let next = match (&x.end, x.all.first()) {
                    (End::Goto(u), None) => u,
                    (End::If(c, p, q), test) => {
                        let v = match test {
                            None => f.as_int(put(*c, t)),
                            Some(i) if i == c && used[*i as usize] == 1 => {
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
                if next.b == n || !own(f, n, &used) {
                    break;
                }
                let new = To { b: next.b, args: next.args.iter().map(|v| put(*v, t)).collect() };
                // The block may still be used by others, so what goes past it is used once more.
                for v in &new.args {
                    if *v as usize >= used.len() {
                        used.resize(f.all.len(), 0);
                    }
                    used[*v as usize] += 1;
                }
                *t = new;
                more = true;
            }
        }
        f.blocks[*b as usize].end = end;
    }
    // One after the other.
    let order = if more { f.order() } else { order };
    let mut new: Map<V, V> = Map::default();
    let mut ins = vec![0u32; f.blocks.len()];
    ins[0] = 1;
    for b in &order {
        f.blocks[*b as usize].end.targets().for_each(|t| ins[t.b as usize] += 1);
    }
    for b in order {
        while let End::Goto(t) = &f.blocks[b as usize].end {
            let n = t.b;
            if n == b || ins[n as usize] != 1 {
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
        f.order().into_iter().for_each(|b| rename(f, b, &mut |v| look(v)));
    }
    more
}

/// Leaves out what nobody uses.
fn sweep(f: &mut Func) {
    let order = f.order();
    let before = Before::new(f, &order);
    let mut live = vec![false; f.all.len()];
    let mut home: Vec<(B, u32)> = vec![(NONE, 0); f.all.len()];
    let mut todo: Vec<V> = vec![];
    // What is written to a slot only matters if something that matters looks at it.
    let into = |i: V| match f.op(i) {
        Op::Store(p, ..) | Op::Copy(p, ..) | Op::Fill(p, ..) => match f.op(p) {
            Op::Slot(s, _) => Some(s as usize),
            _ => None,
        },
        _ => None,
    };
    let mut writes: Vec<Vec<V>> = vec![vec![]; f.slots.len()];
    let mut mark = |v: V, todo: &mut Vec<V>| {
        if !std::mem::replace(&mut live[v as usize], true) {
            todo.push(v);
        }
    };
    for b in &order {
        let x = &f.blocks[*b as usize];
        for (i, p) in x.params.iter().enumerate() {
            home[*p as usize] = (*b, i as u32);
        }
        for i in &x.all {
            if let Some(s) = into(*i) {
                writes[s].push(*i);
            } else if !f.op(*i).pure() {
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
            std::mem::take(&mut writes[s as usize]).into_iter().for_each(|w| mark(w, &mut todo));
        }
        // Where something is written to isn't looked at.
        let mut to = into(v).is_some();
        f.uses(v, &mut |u| if !std::mem::take(&mut to) { mark(u, &mut todo) });
    }
    for b in &order {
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
    for b in &order {
        if *b != 0 {
            let x = &mut f.blocks[*b as usize];
            x.params.retain(|p| live[*p as usize]);
            for (i, p) in x.params.iter().enumerate() {
                f.all[*p as usize].op = Op::Param(i as u32);
            }
        }
    }
}
/// Blocks that always end in a panic are put aside, and those that hardly ever run if that is wanted too.
fn chill(f: &mut Func, rare: bool) {
    let order = f.order();
    for b in order.iter().rev() {
        let x = &f.blocks[*b as usize];
        let cold = match &x.end {
            End::Never => true,
            e => e.targets().count() > 0 && e.targets().all(|t| f.blocks[t.b as usize].cold),
        } || rare && x.all.iter().any(|i| matches!(f.op(*i), Op::Call(c) if f.calls[c as usize].does.rare));
        f.blocks[*b as usize].cold = cold && *b != 0;
    }
}

const SMALL: usize = 40;
const WANTED: usize = 120;
/// From here on only what is hardly longer than calling it becomes a part of a function.
const LARGEST: usize = 12_000;
const TINY: usize = 6;
/// Shorter than this, and what is only called once goes there.
const ONCE: usize = 400;

/// Numbers that lie next to each other and are compared at the same time are compared as one.
fn beside(f: &mut Func) -> bool {
    let mut uses = vec![0u32; f.all.len()];
    let mut home = vec![NONE; f.all.len()];
    let order = f.order();
    for b in &order {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *b);
        x.all.iter().for_each(|i| f.uses(*i, &mut |v| uses[v as usize] += 1));
        x.end.uses(&mut |v| uses[v as usize] += 1);
    }
    let mut more = false;
    // Where each one is, and how much was written before it.
    let mut at = vec![(0u32, 0u32); f.all.len()];
    for b in &order {
        let mut wrote = 0;
        for (k, i) in f.blocks[*b as usize].all.iter().enumerate() {
            at[*i as usize] = (k as u32, wrote);
            wrote += matches!(f.op(*i), Op::Store(..) | Op::Put(..) | Op::Copy(..) | Op::Move(..) | Op::Fill(..) | Op::Atomic(..) | Op::Fence | Op::Call(_) | Op::Special(..) | Op::Done(_) | Op::Look(_)) as u32;
        }
        let ands: Vec<V> = f.blocks[*b as usize].all.iter().rev().copied().filter(|i| matches!(f.op(*i), Op::Bin(Bin::And, x, _) if matches!(f.op(x), Op::Bin(Bin::And, ..) | Op::Cmp(..)))).collect();
        let mut seen: Set<V> = Set::default();
        for top in ands {
            if seen.contains(&top) {
                continue;
            }
            // Everything that has to be so.
            let (mut todo, mut all) = (vec![top], vec![]);
            while let Some(v) = todo.pop() {
                if let Op::Bin(Bin::And, x, y) = f.op(v) {
                    if v == top || uses[v as usize] == 1 && home[v as usize] == *b {
                        seen.insert(v);
                        todo.extend([x, y]);
                        continue;
                    }
                }
                all.push(v);
            }
            // Where each comparison reads: the address, the place there, how much, and what it's compared with.
            let read = |f: &Func, v: V| match f.op(v) {
                Op::Load(p, o) if home[v as usize] == *b && uses[v as usize] == 1 && !f.t(v).is_float() => Some((p, o)),
                _ => None,
            };
            let mut parts: Vec<(V, i32, u64, V, V)> = vec![];
            for v in &all {
                if let Op::Cmp(Cc::Eq, x, y) = f.op(*v) {
                    if home[*v as usize] == *b && uses[*v as usize] == 1 {
                        let (x, y) = if read(f, x).is_some() { (x, y) } else { (y, x) };
                        if let Some((p, o)) = read(f, x) {
                            parts.push((p, o, f.t(x).size(), y, *v));
                        }
                    }
                }
            }
            parts.sort_by_key(|p| (p.0, p.1));
            let Some(w) = parts.windows(2).find(|w| {
                let ((p, o, s, x, _), (q, r, t, y, _)) = (w[0], w[1]);
                let there = |v: V| at[if let Op::Cmp(_, x, y) = f.op(v) { if read(f, x).is_some() { x } else { y } } else { v } as usize].1;
                let known = |v: V| f.as_int(v).is_some() || home[v as usize] != *b && home[v as usize] != NONE;
                p == q && s == t && s < 8 && o as i64 + s as i64 == r as i64 && there(w[0].4) == there(w[1].4)
                    && match (read(f, x), read(f, y)) {
                        (Some((p, o)), Some((q, r))) => p == q && o as i64 + s as i64 == r as i64 && at[x as usize].1 == there(w[0].4) && at[y as usize].1 == there(w[0].4),
                        _ => known(x) && known(y),
                    }
            }).map(|w| [w[0], w[1]]) else { continue };
            let ((p, o, s, x, c), (_, _, _, y, d)) = (w[0], w[1]);
            let t = T::int(s * 2);
            let mut new = vec![];
            let mut put = |f: &mut Func, mut op: Op, t: T| f.simple(&mut op, t).unwrap_or_else(|| {
                let v = f.add(op, t);
                new.push(v);
                v
            });
            let one = put(f, Op::Load(p, o), t);
            let other = if let Some((q, r)) = read(f, x) { put(f, Op::Load(q, r), t) } else {
                let (x, y) = (put(f, Op::Conv(Conv::Zero, x), t), put(f, Op::Conv(Conv::Zero, y), t));
                let by = f.int(t, s as i64 * 8);
                let y = put(f, Op::Bin(Bin::Shl, y, by), t);
                put(f, Op::Bin(Bin::Or, x, y), t)
            };
            // At the last of what is read, where all of it is known to be there.
            let last = [c, d].into_iter().flat_map(|c| if let Op::Cmp(_, x, y) = f.op(c) { [x, y] } else { [c, c] }).filter(|v| home[*v as usize] == *b).max_by_key(|v| at[*v as usize].0).unwrap();
            // The one that is needed last asks for both, and the other one doesn't ask anything any more.
            let l = std::mem::take(&mut f.blocks[*b as usize].all);
            let user = |f: &Func, c: V| l.iter().position(|i| matches!(f.op(*i), Op::Bin(Bin::And, x, y) if x == c || y == c)).unwrap();
            let (c, d) = if user(f, c) > user(f, d) { (d, c) } else { (c, d) };
            let sure = f.int(T::I8, 1);
            f.change(l[user(f, c)], &mut |v| if *v == c { *v = sure });
            f.all[d as usize].op = Op::Cmp(Cc::Eq, one, other);
            let mut l: Vec<V> = l.into_iter().filter(|v| *v != c && *v != d).collect();
            let k = l.iter().position(|v| *v == last).unwrap() + 1;
            new.push(d);
            l.splice(k..k, new);
            f.blocks[*b as usize].all = l;
            more = true;
            // The places have changed.
            break;
        }
    }
    more
}

/// Comparisons the way the processor does them best. Last of all, because everything before this
/// looks for them the way `simple` puts them.
fn ask(f: &mut Func) -> bool {
    let mut more = false;
    let order = f.order();
    let mut over = None;
    let mut moved: Map<(V, i64), (V, B)> = Map::default();
    for b in order.into_iter().map(|b| b as usize) {
        // What only the end of the block wants to know can wait until then.
        if let End::If(c, ..) = f.blocks[b].end {
            let all = &f.blocks[b].all;
            let at = all.iter().position(|i| *i == c);
            let mut asked = false;
            all.iter().for_each(|i| f.uses(*i, &mut |v| asked |= v == c));
            if let (Some(k), false, Op::Cmp(Cc::Eq | Cc::Ne, ..)) = (at, asked, f.op(c)) {
                f.blocks[b].all.remove(k);
                f.blocks[b].all.push(c);
            }
        }
        for k in 0..f.blocks[b].all.len() {
            let i = f.blocks[b].all[k];
            match f.op(i) {
                Op::Bin(Bin::Add, p, n) if f.t(i).size() >= 4 && !f.t(i).is_float() => {
                    if let Some(n) = f.as_int(n) {
                        moved.entry((p, n)).or_insert((i, b as B));
                    }
                }
                Op::Cmp(c, x, y) => {
                    let t = f.t(x);
                    // Whether that was the last one is known from counting down to nothing, and then the old number isn't needed.
                    if let (Cc::Eq | Cc::Ne, Some(n)) = (c, f.as_int(y)) {
                        if let (true, Some((v, _))) = (n != 0, moved.get(&(x, sign(n.wrapping_neg(), t))).filter(|m| over.get_or_insert_with(|| Over::new(f)).over(m.1, b as B))) {
                            let zero = f.int(t, 0);
                            f.all[i as usize].op = Op::Cmp(c, *v, zero);
                            more = true;
                            continue;
                        }
                    }
                    // Without making both wider first.
                    let Op::Conv(Conv::Zero, p) = f.op(x) else { continue };
                    let u = f.t(p);
                    let q = match (f.op(y), f.as_int(y)) {
                        (Op::Conv(Conv::Zero, q), _) if f.t(q) == u => q,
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
                    f.all[i as usize].op = Op::Cmp(c, p, q);
                    more = true;
                }
                _ => {}
            }
        }
    }
    more
}

thread_local! {
    /// Whether to show every step of what is being optimised, for whoever looks for a mistake here.
    pub static TRACE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
thread_local!(static LAST: std::cell::RefCell<Option<Func>> = const { std::cell::RefCell::new(None) });
fn trace(what: &str, f: &Func) {
    if cfg!(feature = "sound") {
        if let Err(e) = sound(f) {
            panic!("{what}: {e}\n{f}\nBefore that:\n{}", LAST.take().unwrap());
        }
        LAST.set(Some(f.clone()));
    }
    if TRACE.get() {
        eprintln!("---- {what}\n{f}");
    }
}
/// Whether any way leads back to where it was before.
fn goes_around(f: &Func) -> bool {
    let mut seen = vec![false; f.blocks.len()];
    f.order().iter().any(|b| {
        seen[*b as usize] = true;
        f.blocks[*b as usize].end.targets().any(|t| seen[t.b as usize])
    })
}
/// Makes a function as good as it gets. `done` has those that it calls, if they were made before.
pub fn optimise(raw: Func, w: &dyn World) -> Func {
    let mut f = raw;
    for c in &mut f.calls {
        if let Callee::Global(g) = c.to {
            c.does = w.does(g).unwrap_or(Does::ALL);
        }
    }
    trace("raw", &f);
    inline(&mut f, w);
    work(f, w)
}
/// Goes on with a function that was done, now that `facts` can tell more.
pub fn again(f: &Func, w: &dyn World) -> Func {
    let mut f = f.clone();
    for b in 0..f.blocks.len() {
        let mut all = std::mem::take(&mut f.blocks[b].all);
        all.retain(|i| !matches!(f.op(*i), Op::Note(..)));
        f.blocks[b].all = all;
    }
    if let (true, Some(k)) = (cfg!(feature = "doubt"), w.facts()) {
        prove::doubt_spans(&mut f, k);
    }
    prove::prove(&mut f, w.facts());
    f = work(f, w);
    // Nobody asks again.
    f.all.iter_mut().for_each(|i| i.of = Of::NO);
    f
}
fn work(mut f: Func, w: &dyn World) -> Func {
    f.never_ends();
    trace("inlined", &f);
    promote::promote(&mut f);
    trace("promoted", &f);
    // A round that found nothing doesn't have to be there again before something else has changed.
    let mut stale = true;
    for _ in 0..6 {
        f.never_ends();
        let more = round(&mut f, w);
        trace("a round", &f);
        sweep(&mut f);
        // Most tables have a place for each value, also for those that are gone.
        if f.all.len() > 2 * f.steps() {
            f.compact();
        }
        trace("swept", &f);
        // An address that went through something else on the stack is known to be one now.
        let more = more | loops::thread(&mut f);
        trace("threaded", &f);
        let more = more | copies::forward(&mut f) | copies::tables(&mut f, w);
        trace("copied less", &f);
        if !(promote::promote(&mut f) | more) {
            stale = false;
            break;
        }
        trace("promoted again", &f);
    }
    for _ in 0..8 {
        if !beside(&mut f) {
            break;
        }
        stale = round(&mut f, w);
        sweep(&mut f);
        trace("side by side", &f);
    }
    // Nothing after this makes a new loop.
    let around = goes_around(&f);
    if around && loops::turn(&mut f) {
        promote::promote(&mut f);
        stale = true;
        trace("turned", &f);
    }
    for i in 0..3 {
        if std::mem::replace(&mut stale, false) {
            stale = round(&mut f, w);
            sweep(&mut f);
        }
        if around && i < 2 && (loops::unroll(&mut f) | loops::unfold(&mut f)) {
            trace("unrolled", &f);
            promote::promote(&mut f);
            round(&mut f, w);
            sweep(&mut f);
            promote::promote(&mut f);
            stale = round(&mut f, w);
            sweep(&mut f);
            trace("after unrolling", &f);
        }
        let more = recall::recall(&mut f);
        trace("recalled", &f);
        if !(around && loops::before(&mut f) | more) {
            break;
        }
        stale = true;
        trace("before loops", &f);
    }
    for _ in 0..2 {
        if !prove::prove(&mut f, w.facts()) {
            break;
        }
        trace("proven", &f);
        stale = round(&mut f, w);
        sweep(&mut f);
        if around && loops::before(&mut f) || stale {
            stale = round(&mut f, w);
            sweep(&mut f);
        }
        trace("after proofs", &f);
    }
    if loops::choose(&mut f, true) {
        trace("flags", &f);
        stale = true;
        round(&mut f, w);
        sweep(&mut f);
        trace("flags are known", &f);
        if loops::thread(&mut f) {
            trace("threaded once more", &f);
            promote::promote(&mut f);
            trace("promoted once more", &f);
            round(&mut f, w);
            sweep(&mut f);
        }
        if around && loops::turn(&mut f) {
            promote::promote(&mut f);
            round(&mut f, w);
            sweep(&mut f);
            trace("turned again", &f);
        }
        trace("threaded again", &f);
    }
    if masks(&mut f) | loops::ranges(&mut f) | stale {
        round(&mut f, w);
        sweep(&mut f);
        trace("ranges", &f);
    }
    for _ in 0..3 {
        if !loops::choose(&mut f, false) {
            break;
        }
        trace("chosen", &f);
        round(&mut f, w);
        sweep(&mut f);
    }
    if ask(&mut f) {
        sweep(&mut f);
    }
    trace("done", &f);
    f.does = whose::does(&f);
    chill(&mut f, false);
    f.compact();
    f
}
/// Whether asking this twice in a row gives the same answer twice: nothing is changed, and nobody else is asked.
fn steady(f: &Func) -> bool {
    f.blocks.iter().flat_map(|b| &b.all).all(|i| {
        matches!(
            f.op(*i),
            Op::Bin(..) | Op::Un(..) | Op::Conv(..) | Op::Cmp(..) | Op::Select(..) | Op::Over(..) | Op::Spills(..) | Op::Check(..) | Op::Bound(..) | Op::Load(..) | Op::Compare(..) | Op::Note(..) | Op::Gone
        )
    })
}
/// Whether it's always over soon.
fn short(f: &Func) -> bool {
    let over = Over::new(f);
    f.steps() <= 60 && over.order.iter().all(|b| f.blocks[*b as usize].end.targets().all(|t| !over.over(t.b, *b)))
}
/// Whether this is ever put where it's called, whoever does that. If not, it matters little to them how it is.
pub fn could_go_in(f: &Func) -> bool {
    let size = f.steps();
    let most = SMALL + f.blocks[0].params.len() * (2 + 6);
    f.abi == Abi::Own && f.inline != Inline::Never && (f.inline == Inline::Always || size < ONCE || size <= WANTED || size <= most)
}
fn inline(f: &mut Func, w: &dyn World) {
    let mut total = f.steps();
    let mut b = 0;
    let mut first = f.blocks.len();
    // What was so before can't be relied on if it's something else each time.
    let mut odd = false;
    let mut doors = 0;
    while b < first {
        let mut at = b;
        let mut i = 0;
        while i < f.blocks[at].all.len() {
            let c = f.blocks[at].all[i];
            i += 1;
            let Op::Call(n) = f.op(c) else { continue };
            let Callee::Global(g) = f.calls[n as usize].to else { continue };
            if matches!(w.means(g), Means::Assume) {
                match w.done(g).filter(|i| !odd && steady(i) && short(i)) {
                    Some(inner) => {
                        at = splice(f, at, i - 1, c, inner);
                        let one = f.int(T::I8, 1);
                        let no = f.add(Op::Bin(Bin::Xor, c, one), T::I8);
                        let sure = f.add(Op::Check(no, SURE, Span(0)), T::No);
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
            let Some(inner) = w.done(g) else {
                if let Some(inner) = match w.means(g) { Means::Door(f) => Some(f), _ => None }.filter(|_| doors < 8) {
                    doors += 1;
                    at = splice(f, at, i - 1, c, inner);
                    i = 0;
                    first = f.blocks.len();
                }
                continue;
            };
            odd |= matches!(w.means(g), Means::Old) && !steady(inner);
            if !could_go_in(inner) {
                continue;
            }
            let size = inner.steps();
            let args = f.calls[n as usize].args.len();
            // What is known of the arguments makes some of it go away.
            let sure = f.calls[n as usize].args.iter().filter(|a| matches!(f.op(**a), Op::Int(_) | Op::Global(..))).count();
            let ok = match inner.inline {
                Inline::Always => true,
                Inline::Want => size <= WANTED,
                _ => size <= SMALL + args * 2 + sure * 6,
            } || w.once(g) && size < ONCE;
            if !ok || total + size > LARGEST && size > TINY + args && inner.inline != Inline::Always {
                continue;
            }
            total += size;
            at = splice(f, at, i - 1, c, inner);
            i = 0;
        }
        b += 1;
    }
}
/// Puts a function where it's called. Returns the block with what comes after it.
fn splice(f: &mut Func, b: usize, i: usize, c: V, inner: &Func) -> usize {
    let Op::Call(n) = f.op(c) else { unreachable!() };
    let call = f.calls[n as usize].clone();
    let shift = f.all.len() as V;
    let slots = f.slots.len() as u32;
    let calls = f.calls.len() as u32;
    let lists = f.lists.len() as u32;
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
    f.lists.extend(inner.lists.iter().map(|l| l.iter().map(|v| v + shift).collect::<Vec<_>>()));
    for x in &inner.all {
        let mut x = *x;
        match &mut x.op {
            Op::Slot(s, _) | Op::Done(s) => *s += slots,
            Op::Call(c) => *c += calls,
            Op::Special(_, l) => *l += lists,
            op => each_use(op, &mut [], &mut [], &mut |v| *v += shift),
        }
        f.all.push(x);
    }
    // What came after the call is a block of its own now, with the results as parameters.
    let after = f.blocks[b].all.split_off(i + 1);
    f.blocks[b].all.pop();
    let rest = blocks + inner.blocks.len() as B;
    let end = std::mem::replace(&mut f.blocks[b].end, End::Goto(To { b: blocks, args: call.args }));
    let mut params = vec![];
    if call.rets.0 != T::No {
        f.all[c as usize] = Ins { op: Op::Param(0), t: call.rets.0, of: Of::NO };
        params.push(c);
    }
    let mut after = after;
    if call.rets.1 != T::No {
        // The second result is asked for right after the call.
        let s = after.iter().position(|v| f.op(*v) == Op::Second(c));
        let v = match s {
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
            x.end = End::Goto(To { b: rest, args: std::mem::take(l) });
        }
        f.blocks.push(x);
    }
    for (k, s) in inner.slots.iter().enumerate() {
        let _ = s;
        // Its slots are free again once it's done.
        let d = f.add(Op::Done(slots + k as u32), T::No);
        after.insert(0, d);
    }
    f.blocks.push(Block { params, all: after, end, cold: f.blocks[b].cold });
    rest as usize
}

/// Functions in an order where those that are called come first, as far as there is one.
pub fn bottom_up(all: &[Gid], leads: impl Fn(Gid, &mut dyn FnMut(Gid))) -> Vec<Gid> {
    let mut seen: Set<Gid> = Set::default();
    let inside: Set<Gid> = all.iter().copied().collect();
    let mut out = vec![];
    let next = |g: Gid| {
        let mut l = vec![];
        leads(g, &mut |h| {
            if inside.contains(&h) {
                l.push(h)
            }
        });
        l
    };
    for g in all {
        if !seen.insert(*g) {
            continue;
        }
        let mut todo = vec![(*g, next(*g))];
        while let Some((g, l)) = todo.last_mut() {
            match l.pop() {
                Some(h) => {
                    if seen.insert(h) {
                        todo.push((h, next(h)));
                    }
                }
                None => {
                    out.push(*g);
                    todo.pop();
                }
            }
        }
    }
    out
}

/// Work on memory that takes a loop becomes a call.
pub fn settle(f: &mut Func, w: &dyn World) {
    // What was relied on has done its work.
    let mut some = false;
    for b in 0..f.blocks.len() {
        let mut all = std::mem::take(&mut f.blocks[b].all);
        let n = all.len();
        all.retain(|i| match f.op(*i) {
            Op::Note(..) => false,
            Op::Check(c, SURE, _) => cfg!(feature = "doubt") || f.as_int(c).is_some(),
            _ => true,
        });
        some |= all.len() < n;
        f.blocks[b].all = all;
    }
    if some {
        sweep(f);
    }
    // Short pieces of which only matters whether they are the same are read as numbers.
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
    for b in 0..f.blocks.len() {
        count(f, b);
        let old = std::mem::take(&mut f.blocks[b].all);
        let mut new = Vec::with_capacity(old.len());
        for i in old {
            let (name, args, t) = match f.op(i) {
                Op::Bin(b @ (Bin::DivU | Bin::DivS | Bin::RemU | Bin::RemS), x, y) if f.as_int(y).is_some() => {
                    divide(f, i, b, x, f.as_int(y).unwrap(), &mut new);
                    new.push(i);
                    continue;
                }
                // A step that addresses can do by themselves, and one by 3, 5 or 9 that they can do as well.
                Op::Bin(Bin::Mul, x, n) if f.t(i).size() >= 4 && !f.t(i).is_float() && f.as_int(n).is_some_and(|n| n > 0 && n & 1 == 0 && matches!(n >> n.trailing_zeros(), 3 | 5 | 9)) => {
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
                    (Help::Fill, vec![p, v, n], T::No)
                }
                Op::Compare(p, q, n) if asked.contains_key(&i) => {
                    let n = f.as_int(n).unwrap();
                    let t = match n { 8.. => T::I64, 4.. => T::I32, 2.. => T::I16, _ => T::I8 };
                    // The second pair starts so that it ends with the last byte.
                    let mut all = vec![];
                    for o in [0, n - t.size() as i64] {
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
                    for u in &asked[&i] {
                        let Op::Cmp(c, ..) = f.op(*u) else { unreachable!() };
                        f.all[*u as usize].op = Op::Cmp(c, x, y);
                    }
                    continue;
                }
                Op::Move(p, q, n) if f.as_int(n).is_some_and(|n| (1..=32).contains(&n)) => {
                    // All of it is read before any of it is written.
                    let n = f.as_int(n).unwrap();
                    let (mut at, mut puts) = (0, vec![]);
                    while at < n {
                        let t = [T::I64, T::I32, T::I16, T::I8].into_iter().find(|t| t.size() as i64 <= n - at).unwrap();
                        let x = f.add(Op::Load(q, at as i32), t);
                        new.push(x);
                        puts.push(f.add(Op::Store(p, at as i32, x), T::No));
                        at += t.size() as i64;
                    }
                    new.extend(puts);
                    continue;
                }
                Op::Move(p, q, n) => (Help::Move, vec![p, q, n], T::No),
                Op::Compare(p, q, n) => (Help::Compare, vec![p, q, n], T::I32),
                _ => {
                    new.push(i);
                    continue;
                }
            };
            let to = Callee::Global(w.helper(name));
            f.calls.push(Call { to, args, rets: (t, T::No), abi: Abi::Own, never: false, does: Does::ALL, at: Span(0) });
            f.all[i as usize].op = Op::Call(f.calls.len() as u32 - 1);
            new.push(i);
        }
        f.blocks[b].all = new;
    }
    chill(f, true);
    loops::hold(f);
    let depth = depths(f);
    loops::later(f, &depth);
}

/// Dividing by a number that is known takes a multiplication by a part of a power of two, which is much
/// faster. (Granlund and Montgomery, "Division by invariant integers using multiplication".)
fn divide(f: &mut Func, i: V, b: Bin, x: V, by: i64, new: &mut Vec<V>) {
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
    let w = if small { step(f, Op::Conv(if signed { Conv::Sign } else { Conv::Zero }, x), T::I64) } else { x };
    let shift = |f: &mut Func, step: &mut dyn FnMut(&mut Func, Op, T) -> V, how: Bin, v: V, n: u32| {
        if n == 0 {
            return v;
        }
        let n = f.int(T::I64, n as i64);
        step(f, Op::Bin(how, v, n), T::I64)
    };
    let mut q = if signed && d.is_power_of_two() {
        // What is below zero is rounded towards it.
        let k = d.trailing_zeros();
        let below = shift(f, &mut step, Bin::ShrS, w, if k == 1 { 0 } else { 63 });
        let below = shift(f, &mut step, Bin::ShrU, below, 64 - k);
        let sum = step(f, Op::Bin(Bin::Add, w, below), T::I64);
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
        // The shortest one that is near enough for every number of this size.
        let (s, m) = (1..=bits).map(|s| (s, (1u128 << (bits - 1 + s)) / d + 1)).find(|(s, m)| m * d - (1 << (bits - 1 + s)) <= 1 << s).unwrap();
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
    } else if bits == 64 && d > 1 << 63 {
        // It fits once at most.
        let k = f.int(t, by);
        let q = step(f, Op::Cmp(Cc::GeU, x, k), T::I8);
        step(f, Op::Conv(Conv::Zero, q), T::I64)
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
            // One bit too long: the part that doesn't fit is added in halves.
            let k = f.int(T::I64, m as u64 as i64);
            let p = step(f, Op::Bin(Bin::HighU, w, k), T::I64);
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
        // The last step is the result.
        f.op(new.pop().unwrap())
    };
}

/// A test of a counter that is counted on in the same block looks at the new number instead: then the old one
/// isn't needed any more, and the processor has already told whether it's zero.
fn count(f: &mut Func, b: usize) {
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
