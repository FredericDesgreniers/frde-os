//! What was copied is read from where it came from, as long as both are still the same. Mostly nobody needs
//! the copy any more then, and `sweep` takes it away.
use crate::{ir::*, layout::T, loops::apart, opt::Over, util::*};

/// As many copies as there are bits to keep track of them.
const MOST: usize = 128;

struct Known<'a> {
    f: &'a Func,
    lone: Vec<bool>,
    /// To, from, how many bytes.
    all: Vec<(V, V, u32)>,
    /// Which of them are about an address that is worked out here.
    at: Map<V, u128>,
    which: Map<V, usize>,
}
impl Known<'_> {
    /// Forgets those for which this is so.
    fn drop(&self, now: &mut u128, gone: impl Fn(&(V, V, u32)) -> bool) {
        let mut left = *now;
        while left != 0 {
            let k = left.trailing_zeros() as usize;
            left &= left - 1;
            if gone(&self.all[k]) {
                *now &= !(1 << k);
            }
        }
    }
    fn step(&self, i: V, now: &mut u128) {
        let f = self.f;
        let slot = |v: V| match f.op(crate::opt::base(f, v)) {
            Op::Slot(s, _) => Some(s),
            _ => None,
        };
        let wrote = |now: &mut u128, w: (V, i32, u64)| self.drop(now, |(p, q, n)| !apart(f, &self.lone, w, (*p, 0, *n as u64)) || !apart(f, &self.lone, w, (*q, 0, *n as u64)));
        match f.op(i) {
            Op::Store(p, o, v) => wrote(now, (p, o, f.t(v).size())),
            Op::Copy(p, _, n) => wrote(now, (p, 0, n as u64)),
            Op::Fill(p, _, n) | Op::Move(p, _, n) => wrote(now, (p, 0, f.as_int(n).map_or(1 << 40, |n| n as u64))),
            Op::Call(_) | Op::Atomic(..) | Op::Fence | Op::Special(..) | Op::Put(..) => {
                let own = |v: V| slot(v).is_some_and(|s| self.lone[s as usize]);
                self.drop(now, |(p, q, _)| !own(*p) || !own(*q));
            }
            Op::Done(s) => self.drop(now, |(p, q, _)| slot(*p) == Some(s) || slot(*q) == Some(s)),
            _ => {}
        }
        if let Some(m) = self.at.get(&i) {
            *now &= !m;
        }
        if let Some(k) = self.which.get(&i) {
            *now |= 1 << k;
        }
    }
}
/// A place as so many bytes after the start of something.
fn place(f: &Func, v: V) -> (Op, i64) {
    match f.op(v) {
        Op::Slot(s, o) => (Op::Slot(s, 0), o as i64),
        Op::Bin(Bin::Add, a, n) if f.as_int(n).is_some() && !f.op(a).floats() => (Op::Hide(a), f.as_int(n).unwrap()),
        _ => (Op::Hide(v), 0),
    }
}

/// Whether anything was.
pub fn forward(f: &mut Func) -> bool {
    let copy = |f: &Func, i: V| match f.op(i) {
        Op::Copy(p, q, n) if n > 8 && p != q => Some((p, q, n)),
        _ => None,
    };
    if !f.blocks.iter().flat_map(|b| &b.all).any(|i| copy(f, *i).is_some()) {
        return false;
    }
    let over = Over::new(f);
    let mut k = Known { f, lone: crate::opt::lone(f, &over.order), all: vec![], at: Map::default(), which: Map::default() };
    for i in over.order.iter().flat_map(|b| &f.blocks[*b as usize].all) {
        if let (Some(c), true) = (copy(f, *i), k.all.len() < MOST) {
            for v in [c.0, c.1] {
                if !f.op(v).floats() {
                    *k.at.entry(v).or_default() |= 1 << k.all.len();
                }
            }
            k.which.insert(*i, k.all.len());
            k.all.push(c);
        }
    }
    let every = if k.all.len() == MOST { !0 } else { (1 << k.all.len()) - 1 };
    let n = f.blocks.len();
    let start = |b: B| f.blocks[b as usize].params.iter().filter_map(|p| k.at.get(p)).fold(0, |a, m| a | m);
    let (mut makes, mut keeps) = (vec![0u128; n], vec![0u128; n]);
    for b in &over.order {
        let (mut none, mut all) = (0, every & !start(*b));
        for i in &f.blocks[*b as usize].all {
            k.step(*i, &mut none);
            k.step(*i, &mut all);
        }
        (makes[*b as usize], keeps[*b as usize]) = (none, all);
    }
    let mut out = vec![every; n];
    let into = |out: &[u128], b: B| if b == 0 { 0 } else { over.before[b as usize].iter().fold(every, |a, q| a & out[*q as usize]) };
    loop {
        let mut more = false;
        for b in &over.order {
            let o = into(&out, *b) & keeps[*b as usize] | makes[*b as usize];
            more |= o != out[*b as usize];
            out[*b as usize] = o;
        }
        if !more {
            break;
        }
    }
    // Which address is another one from now on: the instruction, whether it's its second one, and what it is.
    let mut found: Vec<(V, V, Op, i64)> = vec![];
    for b in &over.order {
        let mut now = into(&out, *b) & !start(*b);
        for i in &f.blocks[*b as usize].all {
            let read = match f.op(*i) {
                Op::Load(p, o) => Some((p, o as i64, f.t(*i).size() as i64)),
                Op::Copy(_, q, n) => Some((q, 0, n as i64)),
                _ => None,
            };
            if let (Some((p, o, size)), true) = (read, now != 0) {
                let (mut root, mut at) = place(f, p);
                at += o;
                let mut some = false;
                for _ in 0..16 {
                    let next = k.all.iter().enumerate().find_map(|(j, (to, from, n))| {
                        if now >> j & 1 == 0 {
                            return None;
                        }
                        let (r, s) = place(f, *to);
                        // For a single value only if that may spare all of the copy.
                        let own = matches!(r, Op::Slot(s, _) if k.lone[s as usize]);
                        if r != root || at < s || at + size > s + *n as i64 || !own && matches!(f.op(*i), Op::Load(..)) {
                            return None;
                        }
                        let (q, d) = match f.op(*from) {
                            Op::Global(g, o) => (Op::Global(g, 0), o as i64),
                            _ => place(f, *from),
                        };
                        Some((q, d + at - s))
                    });
                    let Some(next) = next else { break };
                    (root, at) = next;
                    some = true;
                }
                if some {
                    found.push((*i, p, root, at));
                }
            }
            k.step(*i, &mut now);
        }
    }
    if found.is_empty() {
        return false;
    }
    let mut new: Map<V, (Op, i64)> = found.into_iter().map(|(i, _, r, a)| (i, (r, a))).collect();
    for b in &over.order {
        if !f.blocks[*b as usize].all.iter().any(|i| new.contains_key(i)) {
            continue;
        }
        for i in std::mem::take(&mut f.blocks[*b as usize].all) {
            if let Some((root, at)) = new.remove(&i) {
                let near = |at: i64| i32::try_from(at).unwrap();
                let from = match root {
                    Op::Slot(s, _) => f.add(Op::Slot(s, near(at)), T::I64),
                    Op::Global(g, _) => f.add(Op::Global(g, near(at)), T::I64),
                    Op::Hide(v) if at == 0 => v,
                    Op::Hide(v) => {
                        let n = f.int(T::I64, at);
                        let v = f.add(Op::Bin(Bin::Add, v, n), T::I64);
                        f.blocks[*b as usize].all.push(v);
                        v
                    }
                    _ => unreachable!(),
                };
                f.all[i as usize].op = match f.op(i) {
                    Op::Load(..) => Op::Load(from, 0),
                    Op::Copy(p, _, n) => Op::Copy(p, from, n),
                    o => o,
                };
                if let Op::Copy(p, q, _) = f.op(i) {
                    if f.op(p).floats() && f.op(p) == f.op(q) || p == q {
                        continue;
                    }
                }
            }
            f.blocks[*b as usize].all.push(i);
        }
    }
    true
}
