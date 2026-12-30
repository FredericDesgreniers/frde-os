//! What was copied is read from where it came from, as long as both are still the same. Mostly nobody needs
//! the copy any more then, and `sweep` takes it away.
use crate::*;

/// As many copies as there are bits to keep track of them.
const MOST: usize = 128;

struct Known<'a> {
    f: &'a Func,
    whose: Whose,
    /// To, from, how many bytes.
    all: Vec<(V, V, u32)>,
    /// Which of them this is.
    of: Vec<u128>,
}
impl Known<'_> {
    /// Which of these aren't so any more after this step. Addresses that a loop makes anew are as in `recall`.
    fn gone(&self, i: V, among: u128) -> u128 {
        let f = self.f;
        let mut gone = 0;
        let mut drop = |bad: &dyn Fn(&(V, V, u32)) -> bool| {
            let mut left = among;
            while left != 0 {
                let k = left.trailing_zeros();
                left &= left - 1;
                if bad(&self.all[k as usize]) {
                    gone |= 1 << k;
                }
            }
        };
        let mut wrote = |w: (V, i32, u64)| drop(&|(p, q, n)| !self.whose.apart(f, w, (*p, 0, *n as u64)) || !self.whose.apart(f, w, (*q, 0, *n as u64)));
        match f.op(i) {
            Op::Store(p, o, v) => wrote((p, o, f.t(v).size())),
            Op::Copy(p, _, n) => wrote((p, 0, n as u64)),
            Op::Fill(p, _, n) | Op::Move(p, _, n) => wrote((p, 0, f.as_int(n).map_or(1 << 40, |n| n as u64))),
            Op::Call(_) | Op::Atomic(..) | Op::Fence | Op::Special(..) | Op::Put(..) | Op::Done(_) => drop(&|(p, q, _)| self.whose.hits(f, i, *p) || self.whose.hits(f, i, *q)),
            _ => {}
        }
        gone
    }
    fn step(&self, i: V, now: &mut u128) {
        *now = *now & !self.gone(i, *now) | self.of[i as usize];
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
    let mut k = Known { f, whose: Whose::new(f, &over.order), all: vec![], of: vec![0; f.all.len()] };
    for i in over.order.iter().flat_map(|b| &f.blocks[*b as usize].all) {
        if let (Some(c), true) = (copy(f, *i), k.all.len() < MOST) {
            k.of[*i as usize] = 1 << k.all.len();
            k.all.push(c);
        }
    }
    let every = if k.all.len() == MOST { !0 } else { (1 << k.all.len()) - 1 };
    let n = f.blocks.len();
    let (mut makes, mut keeps) = (vec![0u128; n], vec![0u128; n]);
    for b in &over.order {
        let (mut none, mut all) = (0, every);
        for i in &f.blocks[*b as usize].all {
            let gone = k.gone(*i, none | all);
            (none, all) = (none & !gone | k.of[*i as usize], all & !gone | k.of[*i as usize]);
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
        let mut now = into(&out, *b);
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
                        let own = matches!(r, Op::Slot(s, _) if k.whose.alone(s));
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

/// A table that never changes is read right where it is, also at a place that only shows when the program runs. For that
/// nothing else may be written to the copy, and its address may not go anywhere but to what reads there.
pub fn tables(f: &mut Func, w: &dyn World) -> bool {
    let order = f.order();
    // Which slot is a copy of what, or can't be one.
    let mut from: Map<u32, Option<(Gid, i32)>> = Map::default();
    for i in order.iter().flat_map(|b| &f.blocks[*b as usize].all) {
        if let Op::Copy(p, q, n) = f.op(*i) {
            if let (Op::Slot(s, 0), Op::Global(g, o)) = (f.op(p), f.op(q)) {
                let all = f.slots[s as usize].size == n && w.data(g).is_some();
                from.entry(s).and_modify(|x| *x = None).or_insert(all.then_some((g, o)));
            }
        }
    }
    from.retain(|_, x| x.is_some());
    if from.is_empty() {
        return false;
    }
    // What leads to each slot, also after something was added.
    let mut leads: Map<V, u32> = Map::default();
    let of = |leads: &Map<V, u32>, v: V| if let Op::Slot(s, _) = f.op(v) { Some(s) } else { leads.get(&v).copied() };
    for b in &order {
        let x = &f.blocks[*b as usize];
        for i in &x.all {
            let reads = match f.op(*i) {
                Op::Load(p, _) => p,
                Op::Copy(_, q, _) => q,
                Op::Bin(Bin::Add, p, y) if of(&leads, y).is_none() => {
                    if let Some(s) = of(&leads, p) {
                        leads.insert(*i, s);
                    }
                    p
                }
                _ => NONE,
            };
            let made = matches!(f.op(*i), Op::Copy(p, q, _) if matches!((f.op(p), f.op(q)), (Op::Slot(_, 0), Op::Global(..))));
            f.uses(*i, &mut |v| if let (Some(s), false) = (of(&leads, v), v == reads || made) { from.remove(&s); });
        }
        x.end.uses(&mut |v| if let Some(s) = of(&leads, v) { from.remove(&s); });
    }
    if from.is_empty() {
        return false;
    }
    let slot = |f: &Func, v: V| if let Op::Slot(s, o) = f.op(v) { from.get(&s).map(|x| (x.unwrap(), o)) } else { None };
    for b in order {
        let mut all = std::mem::take(&mut f.blocks[b as usize].all);
        all.retain(|i| match f.op(*i) {
            Op::Done(s) => !from.contains_key(&s),
            Op::Copy(p, ..) => slot(f, p).is_none(),
            _ => true,
        });
        for i in &all {
            let mut l = vec![];
            f.uses(*i, &mut |v| if let Some(((g, at), o)) = slot(f, v) { l.push((v, Op::Global(g, at + o))) });
            let l: Vec<(V, V)> = l.into_iter().map(|(v, op)| (v, f.add(op, T::I64))).collect();
            f.change(*i, &mut |v| if let Some(n) = l.iter().find(|x| x.0 == *v) { *v = n.1 });
        }
        f.blocks[b as usize].all = all;
    }
    true
}
