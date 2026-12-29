//! Changes the shape of the code: goes past tests that come out the same every time on some way,
//! tests loops at their end instead of their start, and does once what a loop would do each time.
use crate::{ir::*, layout::T, opt::Over, util::*};

/// Blocks that are there twice now, and what each value of the first is in the second.
#[derive(Default)]
struct Twins {
    all: Vec<(B, B, Map<V, V>)>,
}
fn can_copy(f: &Func, b: B, most: usize) -> bool {
    let x = &f.blocks[b as usize];
    x.all.len() <= most && x.all.iter().all(|i| !matches!(f.op(*i), Op::Call(_) | Op::Special(..) | Op::Second(_)))
}
impl Twins {
    /// The same block once more. Given what goes in, it doesn't have to ask for it.
    fn copy(&mut self, f: &mut Func, n: B, args: Option<&[V]>) -> B {
        self.copy_after(f, n, args, Map::default())
    }
    /// The same, after others that were copied: `map` says what their values are now.
    fn copy_after(&mut self, f: &mut Func, n: B, args: Option<&[V]>, mut map: Map<V, V>) -> B {
        let old = f.blocks[n as usize].clone();
        let mut x = Block { params: vec![], all: Vec::with_capacity(old.all.len()), end: old.end, cold: old.cold };
        for (i, p) in old.params.iter().enumerate() {
            let v = match args {
                Some(a) => a[i],
                None => {
                    let v = f.add(Op::Param(i as u32), f.t(*p));
                    x.params.push(v);
                    v
                }
            };
            map.insert(*p, v);
        }
        for i in &old.all {
            let Ins { mut op, t } = f.all[*i as usize];
            each_use(&mut op, &mut [], &mut [], &mut |v| *v = *map.get(v).unwrap_or(v));
            let v = f.simple(&mut op, t);
            if op == Op::Gone {
                continue;
            }
            let v = v.unwrap_or_else(|| {
                let v = f.add(op, t);
                x.all.push(v);
                v
            });
            map.insert(*i, v);
        }
        x.end.change(&mut |v| *v = *map.get(v).unwrap_or(v));
        f.blocks.push(x);
        let b = f.blocks.len() as B - 1;
        self.all.push((n, b, map));
        b
    }
    /// What comes after both doesn't know which of the two it was. So the values go through the
    /// stack, and `promote` finds out where they meet.
    fn mend(self, f: &mut Func) {
        let mut home = vec![NONE; f.all.len()];
        for (n, ..) in &self.all {
            let x = &f.blocks[*n as usize];
            x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *n);
        }
        let mut todo: Vec<V> = vec![];
        let mut touched = vec![false; f.blocks.len()];
        for b in 0..f.blocks.len() as B {
            let mut see = |v: V| {
                if home[v as usize] != NONE && home[v as usize] != b {
                    todo.push(v);
                    touched[b as usize] = true;
                }
            };
            f.blocks[b as usize].all.iter().for_each(|i| f.uses(*i, &mut see));
            f.blocks[b as usize].end.uses(&mut see);
        }
        let mut slots: Map<V, u32> = Map::default();
        while let Some(v) = todo.pop() {
            if slots.contains_key(&v) {
                continue;
            }
            let t = f.t(v);
            slots.insert(v, f.slot(t.size(), t.size()));
            // What goes into a copy may be from one that is there twice as well.
            for (_, b, map) in self.all.iter().filter(|x| x.0 == home[v as usize]) {
                let w = map[&v];
                if home.get(w as usize).is_some_and(|h| *h != NONE) {
                    touched[*b as usize] = true;
                    todo.push(w);
                }
            }
        }
        if slots.is_empty() {
            return;
        }
        let mut done: Set<B> = Set::default();
        for (n, b, map) in &self.all {
            let x = &f.blocks[*n as usize];
            let mine: Vec<(V, u32)> = x.params.iter().chain(&x.all).filter_map(|v| slots.get(v).map(|s| (*v, *s))).collect();
            let keep = |f: &mut Func, b: B, get: &dyn Fn(V) -> V| {
                for (v, s) in &mine {
                    let v = get(*v);
                    let p = f.add(Op::Slot(*s, 0), T::I64);
                    let i = f.add(Op::Store(p, 0, v), T::No);
                    f.blocks[b as usize].all.push(i);
                }
            };
            if done.insert(*n) {
                keep(f, *n, &|v| v);
            }
            keep(f, *b, &|v| map[&v]);
        }
        for b in 0..f.blocks.len() as B {
            if !touched[b as usize] {
                continue;
            }
            let mut here: Map<V, V> = Map::default();
            let mut x = std::mem::replace(&mut f.blocks[b as usize], Block { params: vec![], all: vec![], end: End::Never, cold: false });
            let mut all = Vec::with_capacity(x.all.len() + 2);
            let mut get = |v: V, f: &mut Func, all: &mut Vec<V>| -> V {
                if v as usize >= home.len() || home[v as usize] == NONE || home[v as usize] == b {
                    return v;
                }
                *here.entry(v).or_insert_with(|| {
                    let t = f.t(v);
                    let p = f.add(Op::Slot(slots[&v], 0), T::I64);
                    let l = f.add(Op::Load(p, 0), t);
                    all.push(l);
                    l
                })
            };
            for i in x.all {
                let mut l = vec![];
                f.uses(i, &mut |v| l.push(v));
                let l: Vec<(V, V)> = l.into_iter().map(|v| (v, get(v, f, &mut all))).collect();
                f.change(i, &mut |v| *v = l.iter().find(|x| x.0 == *v).unwrap().1);
                all.push(i);
            }
            let mut l = vec![];
            x.end.uses(&mut |v| l.push(v));
            let l: Vec<(V, V)> = l.into_iter().map(|v| (v, get(v, f, &mut all))).collect();
            x.end.change(&mut |v| *v = l.iter().find(|x| x.0 == *v).unwrap().1);
            x.all = all;
            f.blocks[b as usize] = x;
        }
    }
}

/// Where the outcome of a test is known from the way that leads to it, the test is left out there.
pub fn thread(f: &mut Func) -> bool {
    let order = f.order();
    let mut at = vec![NONE; f.blocks.len()];
    order.iter().enumerate().for_each(|(i, b)| at[*b as usize] = i as u32);
    // Going into the middle of a loop would make it something else than a loop.
    let mut head = vec![false; f.blocks.len()];
    for b in &order {
        for t in f.blocks[*b as usize].end.targets() {
            head[t.b as usize] |= at[t.b as usize] <= at[*b as usize];
        }
    }
    // The only way to a block, if there is just one.
    let mut from = vec![NONE; f.blocks.len()];
    let mut ways = vec![0; f.blocks.len()];
    for b in &order {
        for t in f.blocks[*b as usize].end.targets() {
            from[t.b as usize] = *b;
            ways[t.b as usize] += 1;
        }
    }
    let mut twins = Twins::default();
    let most = 16 + order.len() / 2;
    for b in &order {
        if f.blocks[*b as usize].cold {
            continue;
        }
        let count = f.blocks[*b as usize].end.targets().count();
        for k in 0..count {
            let t = f.blocks[*b as usize].end.targets().nth(k).unwrap();
            let n = t.b;
            if n == *b || head[n as usize] || twins.all.len() >= most {
                continue;
            }
            let (End::If(c, ..) | End::Switch(c, ..)) = f.blocks[n as usize].end else { continue };
            // The same test may have been done on the way here.
            let mut tested = None;
            let (mut a, mut to) = (*b, n);
            for up in 0..8 {
                match &f.blocks[a as usize].end {
                    End::If(d, x, y) if *d == c && x.b != y.b => {
                        tested = Some((x.b == to) as i64);
                        break;
                    }
                    _ => {}
                }
                if ways.get(a as usize) != Some(&1) || up == 7 {
                    break;
                }
                (to, a) = (a, from[a as usize]);
            }
            let args = t.args.clone();
            if tested.is_none() && !args.iter().any(|v| f.op(*v).floats()) || !can_copy(f, n, 8) || f.op(c).floats() {
                continue;
            }
            let Some(r) = tested.or_else(|| known(f, n, c, &args, 6)) else { continue };
            let m = twins.copy(f, n, Some(&args));
            let to = match &f.blocks[m as usize].end {
                End::If(_, x, y) => if r != 0 { x } else { y },
                End::Switch(_, l, d) => l.iter().find(|x| x.0 == r).map_or(d, |x| &x.1),
                _ => unreachable!(),
            }.clone();
            f.blocks[m as usize].end = End::Goto(to);
            *f.blocks[*b as usize].end.targets_mut().nth(k).unwrap() = To::new(m);
        }
    }
    if twins.all.is_empty() {
        return false;
    }
    twins.mend(f);
    true
}
/// What a value in a block is, given what goes into the block.
fn known(f: &mut Func, b: B, v: V, args: &[V], deep: u32) -> Option<i64> {
    let get = |f: &mut Func, v: V| -> Option<V> {
        if f.op(v).floats() {
            return Some(v);
        }
        if let Some(i) = f.blocks[b as usize].params.iter().position(|p| *p == v) {
            return Some(args[i]).filter(|v| f.op(*v).floats());
        }
        if deep == 0 || !f.blocks[b as usize].all.contains(&v) {
            return None;
        }
        let n = known(f, b, v, args, deep - 1)?;
        Some(f.int(f.t(v), n))
    };
    let Ins { mut op, t } = f.all[v as usize];
    match &mut op {
        Op::Param(_) => return get(f, v).and_then(|v| f.as_int(v)),
        Op::Int(n) => return Some(*n),
        Op::Cmp(_, x, y) | Op::Bin(_, x, y) => (*x, *y) = (get(f, *x)?, get(f, *y)?),
        Op::Conv(_, x) => *x = get(f, *x)?,
        Op::Select(c, x, y) => {
            let c = get(f, *c)?;
            let v = if f.as_int(c)? != 0 { *x } else { *y };
            return get(f, v).and_then(|v| f.as_int(v));
        }
        _ => return None,
    }
    let v = f.simple(&mut op, t)?;
    f.as_int(v)
}

pub struct Loop {
    pub head: B,
    /// Those that lead back.
    pub ends: Vec<B>,
    pub inside: Vec<bool>,
    pub size: usize,
}
/// The loops, the inner ones first.
pub fn loops(f: &Func, over: &Over) -> Vec<Loop> {
    let mut out: Vec<Loop> = vec![];
    for h in &over.order {
        let ends: Vec<B> = over.before[*h as usize].iter().copied().filter(|b| over.over(*h, *b)).collect();
        if ends.is_empty() {
            continue;
        }
        let mut inside = vec![false; f.blocks.len()];
        inside[*h as usize] = true;
        let mut size = 1;
        let mut todo = ends.clone();
        while let Some(b) = todo.pop() {
            if !std::mem::replace(&mut inside[b as usize], true) {
                size += 1;
                todo.extend(&over.before[b as usize]);
            }
        }
        out.push(Loop { head: *h, ends, inside, size });
    }
    out.sort_by_key(|l| l.size);
    out
}

/// A loop that starts with a test does the test once before, and then at its end.
pub fn turn(f: &mut Func) -> bool {
    let over = Over::new(f);
    let mut all = loops(f, &over);
    let mut twins = Twins::default();
    for i in 0..all.len() {
        let (inner, rest) = all.split_at_mut(i + 1);
        let l = &inner[i];
        let h = l.head;
        let within = |b: B| l.inside.get(b as usize).copied().unwrap_or(false);
        let End::If(_, x, y) = &f.blocks[h as usize].end else { continue };
        if h == 0 || within(x.b) == within(y.b) || l.ends.contains(&h) || !can_copy(f, h, 12) || f.blocks[h as usize].cold {
            continue;
        }
        let from: Vec<B> = (0..f.blocks.len() as B).filter(|b| !within(*b) && f.blocks[*b as usize].end.targets().any(|t| t.b == h)).collect();
        let n = twins.copy(f, h, None);
        for b in from {
            f.blocks[b as usize].end.targets_mut().filter(|t| t.b == h).for_each(|t| t.b = n);
        }
        for o in rest {
            if o.inside[h as usize] {
                o.inside.resize(f.blocks.len(), false);
                o.inside[n as usize] = true;
            }
        }
    }
    if twins.all.is_empty() {
        return false;
    }
    twins.mend(f);
    true
}

/// A short loop that goes around a few times, always as often, becomes that many copies one after the other.
/// Then it's known which part of an array each of them is about.
pub fn unroll(f: &mut Func) -> bool {
    // Only those that can be reached: what a loop was before it was turned may still be there.
    let mut before = vec![vec![]; f.blocks.len()];
    for b in f.order() {
        f.blocks[b as usize].end.targets().for_each(|t| before[t.b as usize].push(b));
    }
    let mut twins = Twins::default();
    for h in 1..f.blocks.len() as B {
        let x = &f.blocks[h as usize];
        let End::If(c, a, b) = &x.end else { continue };
        if (a.b == h) == (b.b == h) || x.cold || !can_copy(f, h, 40) {
            continue;
        }
        let stays = a.b == h;
        let (back, out) = if stays { (a.clone(), b.clone()) } else { (b.clone(), a.clone()) };
        let from: Vec<B> = before[h as usize].iter().copied().filter(|b| *b != h).collect();
        let [from] = from[..] else { continue };
        let first: Vec<To> = f.blocks[from as usize].end.targets().filter(|t| t.b == h).cloned().collect();
        // One that comes right after another one has to wait for the next time.
        let ([first], false) = (&first[..], twins.all.iter().any(|x| x.0 == from)) else { continue };
        // The test has to be about a number that is counted on from one that is known.
        let Op::Cmp(cc, i, n) = f.op(*c) else { continue };
        let Some(n) = f.as_int(n) else { continue };
        let (p, ahead) = match f.op(i) {
            Op::Bin(Bin::Add, p, k) if f.as_int(k).is_some() => (p, f.as_int(k).unwrap()),
            _ => (i, 0),
        };
        let Some(k) = x.params.iter().position(|q| *q == p) else { continue };
        let Some(mut now) = f.as_int(first.args[k]) else { continue };
        let step = match f.op(back.args[k]) {
            Op::Bin(Bin::Add, q, s) if q == p && f.as_int(s).is_some() => f.as_int(s).unwrap(),
            _ => continue,
        };
        let t = f.t(p);
        let mut times = 1;
        while crate::simple::compare(cc, sign(now.wrapping_add(ahead), t), n, t) == stays && times < 17 {
            now = sign(now.wrapping_add(step), t);
            times += 1;
        }
        if times > 16 || times * x.all.len() > 250 {
            continue;
        }
        let mut args = first.args.clone();
        let mut last = NONE;
        for _ in 0..times {
            let b = twins.copy(f, h, Some(&args));
            let map = &twins.all.last().unwrap().2;
            let to = |v: &V| *map.get(v).unwrap_or(v);
            args = back.args.iter().map(to).collect();
            f.blocks[b as usize].end = End::Goto(To { b: out.b, args: out.args.iter().map(to).collect() });
            if last == NONE {
                f.blocks[from as usize].end.targets_mut().filter(|t| t.b == h).for_each(|t| *t = To::new(b));
            } else {
                f.blocks[last as usize].end = End::Goto(To::new(b));
            }
            last = b;
        }
    }
    if twins.all.is_empty() {
        return false;
    }
    twins.mend(f);
    true
}

/// How often a loop goes around, if a test in one of these blocks leaves it after a few times, always as many.
fn times(f: &Func, h: B, within: &dyn Fn(B) -> bool, tests: &[B], first: &[V], back: &[V]) -> Option<usize> {
    tests.iter().find_map(|b| {
        let End::If(c, x, y) = &f.blocks[*b as usize].end else { return None };
        let stays = within(x.b);
        let Op::Cmp(cc, i, n) = f.op(*c) else { return None };
        let n = f.as_int(n).filter(|_| stays != within(y.b))?;
        let (p, ahead) = match f.op(i) {
            Op::Bin(Bin::Add, p, k) if f.as_int(k).is_some() => (p, f.as_int(k)?),
            _ => (i, 0),
        };
        let params = &f.blocks[h as usize].params;
        let k = params.iter().position(|q| *q == p)?;
        // One may only be what another was the time before, so all that are known go along.
        let mut now: Vec<Option<i64>> = first.iter().map(|v| f.as_int(*v)).collect();
        let next = |now: &[Option<i64>], v: V| {
            let (p, by) = match f.op(v) {
                Op::Int(n) => return Some(n),
                Op::Bin(Bin::Add, q, s) | Op::Over(Bin::Add, _, q, s, _) => (q, f.as_int(s)?),
                _ => (v, 0),
            };
            now[params.iter().position(|q| *q == p)?].map(|n| sign(n.wrapping_add(by), f.t(v)))
        };
        for i in 1..17 {
            if crate::simple::compare(cc, sign(now[k]?.wrapping_add(ahead), f.t(p)), n, f.t(p)) != stays {
                return Some(i);
            }
            now = back.iter().map(|v| next(&now, *v)).collect();
        }
        None
    })
}
/// The same as `unroll`, for a loop with ways to go in it, and with others that lead out of it.
pub fn unfold(f: &mut Func) -> bool {
    let over = Over::new(f);
    let all = loops(f, &over);
    let mut twins = Twins::default();
    let mut done = vec![false; f.blocks.len()];
    for l in &all {
        let h = l.head;
        let (within, [latch]) = (|b: B| l.inside.get(b as usize).copied().unwrap_or(false), &l.ends[..]) else { continue };
        let blocks: Vec<B> = over.order.iter().copied().filter(|b| within(*b)).collect();
        if blocks.len() < 2 || blocks.len() > 12 || h == 0 || all.iter().any(|o| o.head != h && within(o.head)) {
            continue;
        }
        let from: Vec<B> = over.before[h as usize].iter().copied().filter(|b| !within(*b)).collect();
        let [from] = from[..] else { continue };
        // One that touches another has to wait for the next time.
        if done[from as usize] || blocks.iter().any(|b| done[*b as usize] || f.blocks[*b as usize].cold || !can_copy(f, *b, 40)) {
            continue;
        }
        let args = |f: &Func, b: B| -> Vec<Vec<V>> { f.blocks[b as usize].end.targets().filter(|t| t.b == h).map(|t| t.args.clone()).collect() };
        let (first, back) = (args(f, from), args(f, *latch));
        let ([first], [back]) = (&first[..], &back[..]) else { continue };
        let tests: Vec<B> = blocks.iter().copied().filter(|b| over.over(*b, *latch)).collect();
        let Some(times) = times(f, h, &within, &tests, first, back) else { continue };
        if times * blocks.iter().map(|b| f.blocks[*b as usize].all.len() + 1).sum::<usize>() > 160 {
            continue;
        }
        let (mut args, mut last) = (first.clone(), from);
        for _ in 0..times {
            let mut map: Map<V, V> = Map::default();
            let start = f.blocks.len() as B;
            for b in &blocks {
                twins.copy_after(f, *b, (*b == h).then_some(&args), map);
                map = twins.all.last().unwrap().2.clone();
            }
            f.blocks[last as usize].end.targets_mut().filter(|t| t.b == h).for_each(|t| *t = To::new(start));
            for k in 0..blocks.len() {
                for t in f.blocks[start as usize + k].end.targets_mut().filter(|t| t.b != h) {
                    if let Some(k) = blocks.iter().position(|b| *b == t.b) {
                        t.b = start + k as B;
                    }
                }
            }
            args = back.iter().map(|v| *map.get(v).unwrap_or(v)).collect();
            last = start + blocks.iter().position(|b| b == latch).unwrap() as B;
        }
        blocks.iter().chain([&from]).for_each(|b| done[*b as usize] = true);
    }
    if twins.all.is_empty() {
        return false;
    }
    twins.mend(f);
    true
}

/// Whether what is written can't change what is read.
pub fn apart(f: &Func, lone: &[bool], (p, off, size): (V, i32, u64), (q, o, n): (V, i32, u64)) -> bool {
    if q == p {
        return o as i64 + n as i64 <= off as i64 || off as i64 + size as i64 <= o as i64;
    }
    let (bp, bq) = (f.op(crate::opt::base(f, p)), f.op(crate::opt::base(f, q)));
    let lone = |s: u32| lone.get(s as usize).copied().unwrap_or(false);
    match (bp, bq) {
        (Op::Slot(a, _), Op::Slot(b, _)) => a != b,
        (Op::Global(a, _), Op::Global(b, _)) => a != b,
        (Op::Slot(..), Op::Global(..)) | (Op::Global(..), Op::Slot(..)) => true,
        (Op::Slot(a, _), _) | (_, Op::Slot(a, _)) => lone(a),
        _ => false,
    }
}

/// What comes out the same each time around a loop is done before it.
pub fn before(f: &mut Func) -> bool {
    let over = Over::new(f);
    let all = loops(f, &over);
    if all.is_empty() {
        return false;
    }
    let lone = crate::opt::lone(f, &over.order);
    let mut home = vec![NONE; f.all.len()];
    for b in &over.order {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *b);
    }
    let mut more = false;
    // Blocks that were put before a loop are inside of those around it.
    let mut added: Vec<(B, B)> = vec![];
    for l in &all {
        if l.head == 0 || f.blocks[l.head as usize].cold {
            continue;
        }
        let within = |b: B, added: &[(B, B)]| match l.inside.get(b as usize) {
            Some(i) => *i,
            None => added.iter().any(|a| a.0 == b && l.inside[a.1 as usize] && a.1 != l.head),
        };
        let blocks: Vec<B> = over.order.iter().copied().filter(|b| l.inside[*b as usize]).flat_map(|b| added.iter().filter(move |a| a.1 == b && b != l.head).map(|a| a.0).chain([b])).collect();
        let mut writes: Vec<(V, i32, u64)> = vec![];
        let mut wild = false;
        for b in &blocks {
            for i in &f.blocks[*b as usize].all {
                match f.op(*i) {
                    Op::Store(p, o, v) => writes.push((p, o, f.t(v).size())),
                    Op::Copy(p, _, n) => writes.push((p, 0, n as u64)),
                    Op::Fill(p, _, n) | Op::Move(p, _, n) => writes.push((p, 0, f.as_int(n).map_or(1 << 40, |n| n as u64))),
                    Op::Call(_) | Op::Atomic(..) | Op::Fence | Op::Special(..) | Op::Put(..) => wild = true,
                    _ => {}
                }
            }
        }
        let still = |f: &Func, p: V, o: i32, t: T| {
            let own = matches!(f.op(crate::opt::base(f, p)), Op::Slot(s, _) if lone.get(s as usize) == Some(&true));
            (!wild || own) && writes.len() < 40 && writes.iter().all(|w| apart(f, &lone, *w, (p, o, t.size())))
        };
        let mut out: Vec<V> = vec![];
        let mut read: Set<(V, i32, T)> = Set::default();
        for b in &blocks {
            // In the first block nothing was done yet, so what stops the program may stop it earlier.
            let mut first = *b == l.head;
            let old = std::mem::take(&mut f.blocks[*b as usize].all);
            let mut new = Vec::with_capacity(old.len());
            for i in old {
                let mut same = true;
                f.uses(i, &mut |v| same &= f.op(v).floats() || home[v as usize] != NONE && !within(home[v as usize], &added));
                let goes = same && match f.op(i) {
                    Op::Load(p, o) => (first || read.contains(&(p, o, f.t(i)))) && still(f, p, o, f.t(i)),
                    Op::Bin(Bin::DivS | Bin::DivU | Bin::RemS | Bin::RemU, _, d) if !f.t(i).is_float() => f.as_int(d).is_some_and(|d| d != 0 && d != -1),
                    // What the processor does along the way isn't worth a place of its own.
                    Op::Bin(b, _, y) => f.t(i).is_float() || f.as_int(y).is_none() || !matches!(b, Bin::Add | Bin::Sub),
                    Op::Un(..) => true,
                    Op::Conv(c, x) => c == Conv::ToF || c == Conv::FtoF || c == Conv::ToI || f.t(x).is_float() != f.t(i).is_float(),
                    Op::Select(..) => true,
                    Op::Check(..) | Op::Bound(..) | Op::Over(..) => first,
                    _ => false,
                };
                if goes {
                    if let Op::Load(p, o) = f.op(i) {
                        read.insert((p, o, f.t(i)));
                    }
                    out.push(i);
                    home[i as usize] = NONE - 1;
                    more = true;
                    continue;
                }
                first &= matches!(f.op(i), Op::Check(_, SURE, _)) || f.op(i).pure() || f.op(i).floats();
                new.push(i);
            }
            f.blocks[*b as usize].all = new;
        }
        if out.is_empty() {
            continue;
        }
        // A place of its own, that everything goes through that comes from outside.
        let n = f.blocks.len() as B;
        out.iter().for_each(|v| home[*v as usize] = n);
        let mut params = vec![];
        for (i, p) in f.blocks[l.head as usize].params.clone().into_iter().enumerate() {
            let v = f.add(Op::Param(i as u32), f.t(p));
            params.push(v);
        }
        home.resize(f.all.len(), n);
        for b in 0..n {
            if !within(b, &added) {
                f.blocks[b as usize].end.targets_mut().filter(|t| t.b == l.head).for_each(|t| t.b = n);
            }
        }
        f.blocks.push(Block { params: params.clone(), all: out, end: End::Goto(To { b: l.head, args: params }), cold: false });
        added.push((n, l.head));
    }
    more
}

/// Looks whether everything is worked out before it's used, for whoever looks for a mistake here.
pub fn sound(f: &Func) -> Result<(), String> {
    let over = Over::new(f);
    let mut home = vec![(NONE, 0); f.all.len()];
    for b in &over.order {
        let x = &f.blocks[*b as usize];
        for (i, v) in x.params.iter().chain(&x.all).enumerate() {
            if home[*v as usize].0 != NONE {
                return Err(format!("v{v} is there twice"));
            }
            home[*v as usize] = (*b, i);
        }
        for (i, p) in x.params.iter().enumerate() {
            if f.op(*p) != Op::Param(i as u32) {
                return Err(format!("v{p} isn't parameter {i} of {b}"));
            }
        }
    }
    for b in &over.order {
        let x = &f.blocks[*b as usize];
        let mut bad = NONE;
        let mut see = |v: V, at: usize| {
            let h = home[v as usize];
            if !f.op(v).floats() && !(h.0 == *b && h.1 < at || h.0 != *b && h.0 != NONE && over.over(h.0, *b)) {
                bad = v;
            }
        };
        x.all.iter().enumerate().for_each(|(i, v)| f.uses(*v, &mut |v| see(v, x.params.len() + i)));
        x.end.uses(&mut |v| see(v, usize::MAX));
        if bad != NONE {
            return Err(format!("v{bad} isn't known in {b}"));
        }
        for t in x.end.targets() {
            let p = &f.blocks[t.b as usize].params;
            if p.len() != t.args.len() || p.iter().zip(&t.args).any(|(p, a)| f.t(*p) != f.t(*a)) {
                return Err(format!("{b} gives {} the wrong things", t.b));
            }
        }
    }
    Ok(())
}

/// Large numbers take a step of their own each time. Those that a loop needs are put in registers before it.
pub fn hold(f: &mut Func) {
    let large = |f: &Func, v: V| f.t(v) == T::I64 && f.as_int(v).is_some_and(|n| i32::try_from(n).is_err() && u32::try_from(n).is_err());
    let plain = |op: Op| matches!(op, Op::Bin(..) | Op::Cmp(..) | Op::Select(..) | Op::Store(..) | Op::Over(..) | Op::Spills(..));
    let mut any = false;
    for i in f.blocks.iter().flat_map(|b| &b.all).filter(|i| plain(f.op(**i))) {
        f.uses(*i, &mut |v| any |= large(f, v));
    }
    if !any {
        return;
    }
    let over = Over::new(f);
    let mut left = 6;
    for l in loops(f, &over).iter().rev() {
        // The outer ones come first, and then nothing is left for the inner ones.
        let blocks: Vec<B> = over.order.iter().copied().filter(|b| l.inside[*b as usize]).collect();
        let calls = |b: B| f.blocks[b as usize].all.iter().any(|i| matches!(f.op(*i), Op::Call(_)));
        if l.head == 0 || blocks.iter().any(|b| calls(*b) && !f.blocks[*b as usize].cold) {
            continue;
        }
        let mut held: Map<V, V> = Map::default();
        let mut list = vec![];
        for b in &blocks {
            for i in &f.blocks[*b as usize].all {
                if plain(f.op(*i)) {
                    f.uses(*i, &mut |v| if large(f, v) && !list.contains(&v) { list.push(v) });
                }
            }
        }
        list.truncate(left);
        left -= list.len();
        let to = over.parent[l.head as usize] as usize;
        for v in list {
            let h = f.add(Op::Hide(v), T::I64);
            f.blocks[to].all.insert(0, h);
            held.insert(v, h);
        }
        for i in blocks.iter().flat_map(|b| f.blocks[*b as usize].all.clone()).collect::<Vec<_>>() {
            if plain(f.op(i)) {
                f.change(i, &mut |v| if let Some(h) = held.get(v) { *v = *h });
            }
        }
    }
}

/// Where two ways meet again soon and only little is done on each, both are done, and then one result is taken.
/// That takes less time than guessing wrongly which way it goes. Only for what is kept between two limits: a choice
/// that can mostly be foreseen costs nothing, and waiting for both sides of it does.
/// With `flags` it's only about what is known to be so or not on each way, together with something that only
/// matters on one of them: that needs no choice at all, and what is tested later can then be known here.
pub fn choose(f: &mut Func, flags: bool) -> bool {
    let mut ins = vec![0u32; f.blocks.len()];
    let order = f.order();
    for b in &order {
        f.blocks[*b as usize].end.targets().for_each(|t| ins[t.b as usize] += 1);
    }
    let mut more = false;
    for b in order.into_iter().rev() {
        let End::If(_, x, y) = &f.blocks[b as usize].end else { continue };
        let (x, y) = (x.clone(), y.clone());
        if x.b == y.b || f.blocks[b as usize].cold {
            continue;
        }
        // What is done on the way, and where it leads with what.
        let way = |f: &Func, t: &To| -> Option<(Vec<V>, To)> {
            let n = &f.blocks[t.b as usize];
            let End::Goto(to) = &n.end else { return None };
            let cheap = |i: &V| !f.t(*i).is_float() && match f.op(*i) {
                Op::Bin(b, ..) => !matches!(b, Bin::DivS | Bin::DivU | Bin::RemS | Bin::RemU | Bin::HighS | Bin::HighU),
                Op::Conv(_, x) => !f.t(x).is_float(),
                Op::Cmp(_, x, _) => !f.t(x).is_float(),
                Op::Select(..) => true,
                _ => false,
            };
            (ins[t.b as usize] == 1 && t.b != b && n.params.is_empty() && !n.cold && n.all.len() <= 2 + flags as usize && n.all.iter().all(cheap)).then(|| (n.all.clone(), to.clone()))
        };
        let (p, q) = (way(f, &x), way(f, &y));
        let arms = [x.b, y.b];
        let (all, u, w) = match (p, q) {
            (Some((a, u)), Some((c, w))) if u.b == w.b => (a.into_iter().chain(c).collect::<Vec<V>>(), u, w),
            (Some((a, u)), _) if u.b == y.b => (a, u, y),
            (_, Some((c, w))) if w.b == x.b => (c, x, w),
            _ => continue,
        };
        let differ: Vec<V> = u.args.iter().zip(&w.args).filter(|(a, b)| a != b).map(|(a, _)| *a).collect();
        if flags {
            let free = |(a, b): (&V, &V)| {
                let sure = |v: V| f.t(v) == T::I8 && matches!(f.as_int(v), Some(0 | 1));
                a == b || f.op(*a) == Op::Undef || f.op(*b) == Op::Undef || sure(*a) && f.is_truth(*b) || sure(*b) && f.is_truth(*a)
            };
            if all.len() > 3 || !u.args.iter().zip(&w.args).all(free) || u.b == b {
                continue;
            }
        } else
        // A loop that is left or goes on stays one.
        if all.len() > 2 || !all.iter().any(|i| matches!(f.op(*i), Op::Select(..))) || differ.is_empty() || differ.len() > 2 || differ.iter().any(|v| f.t(*v).is_float()) || u.b == b {
            continue;
        }
        // They are in only one place.
        for t in arms {
            f.blocks[t as usize].all.retain(|i| !all.contains(i));
        }
        let n = &mut f.blocks[b as usize];
        n.all.extend(all);
        let End::If(c, ..) = n.end else { unreachable!() };
        n.end = End::If(c, u, w);
        more = true;
    }
    more
}

/// All numbers for which a comparison is so, as the first one and how many follow it, all around if need be.
fn those(c: Cc, n: i64, t: T) -> (u128, u128) {
    let all = 1u128 << (t.size() * 8);
    let least = all / 2;
    let n = cut(n, t) as u128;
    // The signed ones are in order if they are counted from the least one on.
    let up = (n + least) % all;
    match c {
        Cc::Eq => (n, 1),
        Cc::Ne => ((n + 1) % all, all - 1),
        Cc::LtU => (0, n),
        Cc::LeU => (0, n + 1),
        Cc::GeU => (n, all - n),
        Cc::GtU => ((n + 1) % all, all - n - 1),
        Cc::LtS => (least, up),
        Cc::LeS => (least, up + 1),
        Cc::GeS => (n, all - up),
        Cc::GtS => ((n + 1) % all, all - up - 1),
    }
}
/// Those that are in both, if they are all in a row.
fn both(a: (u128, u128), b: (u128, u128), all: u128) -> Option<(u128, u128)> {
    let s = (b.0 + all - a.0) % all;
    let end = s + b.1;
    let (from, to) = if end <= all {
        (s, end.min(a.1))
    } else if s >= a.1 {
        (0, (end - all).min(a.1))
    } else if end == all {
        (s, a.1)
    } else {
        return None;
    };
    Some(((a.0 + from) % all, to.saturating_sub(from)))
}
/// Whether a number is between two others takes one comparison.
pub fn ranges(f: &mut Func) -> bool {
    let order = f.order();
    let mut ins = vec![0u32; f.blocks.len()];
    for b in &order {
        f.blocks[*b as usize].end.targets().for_each(|t| ins[t.b as usize] += 1);
    }
    let mut used = vec![0u32; f.all.len()];
    for b in &order {
        let n = &f.blocks[*b as usize];
        n.all.iter().for_each(|i| f.uses(*i, &mut |v| used[v as usize] += 1));
        n.end.uses(&mut |v| used[v as usize] += 1);
    }
    let test = |f: &Func, c: V| match f.op(c) {
        Op::Cmp(k, x, n) if !f.t(x).is_float() && !f.op(x).floats() => f.as_int(n).map(|n| (x, those(k, n, f.t(x)))),
        _ => None,
    };
    let make = |f: &mut Func, x: V, (from, many): (u128, u128), new: &mut Vec<V>| -> V {
        let t = f.t(x);
        let mut step = |f: &mut Func, op: Op, t: T| {
            let v = f.add(op, t);
            new.push(v);
            v
        };
        let mut y = x;
        if from != 0 && many > 1 {
            let n = f.int(t, (from as i64).wrapping_neg());
            y = step(f, Op::Bin(Bin::Add, x, n), t);
        }
        let n = f.int(t, if many == 1 { from as i64 } else { many as i64 });
        step(f, Op::Cmp(if many == 1 { Cc::Eq } else { Cc::LtU }, y, n), T::I8)
    };
    let mut more = false;
    for b in order.into_iter().rev() {
        let b = b as usize;
        // Two answers that are put together.
        let mut k = 0;
        while let Some(i) = f.blocks[b].all.get(k).copied() {
            if let Op::Bin(Bin::And, p, q) = f.op(i) {
                if let (Some((x, r)), Some((y, s))) = (test(f, p), test(f, q)) {
                    let all = 1u128 << (f.t(x).size() * 8);
                    if let Some(r) = both(r, s, all).filter(|r| x == y && r.1 > 0 && r.1 < all) {
                        let mut new = vec![];
                        let v = make(f, x, r, &mut new);
                        f.all[i as usize].op = f.op(v);
                        new.pop();
                        f.blocks[b].all.splice(k..k, new);
                        more = true;
                    }
                }
            }
            k += 1;
        }
        let End::If(c, x, y) = f.blocks[b].end.clone() else { continue };
        for (next, other, yes) in [(&x, &y, true), (&y, &x, false)] {
            let n = &f.blocks[next.b as usize];
            let End::If(d, p, q) = &n.end else { continue };
            if ins[next.b as usize] != 1 || next.b as usize == b || !n.params.is_empty() || n.all.iter().any(|i| i != d) || used[*d as usize] != 1 {
                continue;
            }
            let same = |a: &To| a.b == other.b && a.args == other.args;
            let (to, so) = if same(q) { (p, true) } else if same(p) { (q, false) } else { continue };
            let (Some((v, r)), Some((w, s))) = (test(f, c), test(f, *d)) else { continue };
            let all = 1u128 << (f.t(v).size() * 8);
            let not = |r: (u128, u128)| ((r.0 + r.1) % all, all - r.1);
            let (r, s) = (if yes { r } else { not(r) }, if so { s } else { not(s) });
            let Some(r) = both(r, s, all).filter(|r| v == w && r.1 > 0 && r.1 < all) else { continue };
            let to = to.clone();
            let mut new = vec![];
            let c = make(f, v, r, &mut new);
            let other = other.clone();
            f.blocks[b].all.extend(new);
            f.blocks[b].end = End::If(c, to, other);
            more = true;
            break;
        }
    }
    more
}

/// What is worked out from one value, and only matters later on one of the ways, is worked out there. For a
/// number that counts a loop on this means that the old one isn't needed any more by then, so both can be in
/// the same register.
pub fn later(f: &mut Func, depth: &[u32]) {
    let order = f.order();
    // The one block that uses each, or nothing if there are more.
    const MANY: B = NONE - 1;
    let mut by = vec![NONE; f.all.len()];
    for b in &order {
        let mut see = |v: V| {
            let u = &mut by[v as usize];
            *u = if *u == NONE || *u == *b { *b } else { MANY };
        };
        f.blocks[*b as usize].all.iter().for_each(|i| f.uses(*i, &mut see));
        f.blocks[*b as usize].end.uses(&mut see);
    }
    let mut to: Map<B, Vec<V>> = Map::default();
    for b in order.iter().rev() {
        let goes = |i: &V| {
            let y = by[*i as usize];
            let mut ins = 0;
            f.uses(*i, &mut |v| ins += !f.op(v).floats() as u32);
            y < MANY && y != *b && depth[y as usize] <= depth[*b as usize] && ins == 1 && !f.t(*i).is_float() && matches!(f.op(*i), Op::Bin(Bin::Add | Bin::Sub | Bin::And | Bin::Or | Bin::Xor | Bin::Shl | Bin::ShrU | Bin::ShrS, ..) | Op::Conv(..))
        };
        let all: Vec<V> = f.blocks[*b as usize].all.iter().copied().filter(goes).collect();
        if all.is_empty() {
            continue;
        }
        f.blocks[*b as usize].all.retain(|i| !all.contains(i));
        for i in all {
            to.entry(by[i as usize]).or_default().push(i);
        }
    }
    for (b, l) in to {
        // Right before it's first needed.
        let old = std::mem::take(&mut f.blocks[b as usize].all);
        let mut new = Vec::with_capacity(old.len() + l.len());
        let mut left = l;
        for i in old {
            left.retain(|g| {
                let mut asks = false;
                f.uses(i, &mut |v| asks |= v == *g);
                if asks {
                    new.push(*g);
                }
                !asks
            });
            new.push(i);
        }
        new.extend(left);
        f.blocks[b as usize].all = new;
    }
}
