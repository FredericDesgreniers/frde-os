//! What was read or written before isn't read again, whichever way led here.
use crate::{ir::*, layout::T, loops::apart, opt::Over, promote::Ssa, util::*};

type Key = (V, i32, T);
/// As many places in memory as there are bits to keep track of them.
const MOST: usize = 128;

/// What a step does to what is known: calls `gone` with what isn't sure any more, and then says what is new.
fn step(f: &Func, lone: &[bool], keys: &[Key], at: &Map<V, u128>, i: V, known: &mut u128) -> Option<(usize, V)> {
    let index = |k: Key| keys.iter().position(|x| *x == k);
    let wrote = |known: &mut u128, w: (V, i32, u64)| {
        for (n, (q, o, t)) in keys.iter().enumerate() {
            if *known >> n & 1 != 0 && !apart(f, lone, w, (*q, *o, t.size())) {
                *known &= !(1 << n);
            }
        }
    };
    let mut new = None;
    match f.op(i) {
        Op::Load(p, o) => new = index((p, o, f.t(i))).map(|n| (n, i)),
        Op::Store(p, o, v) => {
            wrote(known, (p, o, f.t(v).size()));
            new = index((p, o, f.t(v))).map(|n| (n, v));
        }
        Op::Copy(p, _, n) => wrote(known, (p, 0, n as u64)),
        Op::Fill(p, _, n) | Op::Move(p, _, n) => wrote(known, (p, 0, f.as_int(n).map_or(1 << 40, |n| n as u64))),
        Op::Call(_) | Op::Atomic(..) | Op::Fence | Op::Special(..) | Op::Put(..) => {
            for (n, (q, ..)) in keys.iter().enumerate() {
                if !matches!(f.op(crate::opt::base(f, *q)), Op::Slot(s, _) if lone[s as usize]) {
                    *known &= !(1 << n);
                }
            }
        }
        // What was on this part of the stack is gone.
        Op::Done(s) => {
            for (n, (q, ..)) in keys.iter().enumerate() {
                if matches!(f.op(crate::opt::base(f, *q)), Op::Slot(r, _) if r == s) {
                    *known &= !(1 << n);
                }
            }
        }
        _ => {}
    }
    // Another round of a loop makes another address.
    if let Some(m) = at.get(&i) {
        *known &= !m;
    }
    if let Some((n, _)) = new {
        *known |= 1 << n;
    }
    new
}

pub fn recall(f: &mut Func) -> bool {
    let over = Over::new(f);
    if over.order.len() < 3 {
        return false;
    }
    let lone = crate::opt::lone(f, &over.order);
    // The places that are read, those that are used most first.
    let mut count: Map<Key, (u32, bool)> = Map::default();
    for i in over.order.iter().flat_map(|b| &f.blocks[*b as usize].all) {
        match f.op(*i) {
            Op::Load(p, o) => {
                let c = count.entry((p, o, f.t(*i))).or_default();
                *c = (c.0 + 1, true);
            }
            Op::Store(p, o, v) => count.entry((p, o, f.t(v))).or_default().0 += 1,
            _ => {}
        }
    }
    let mut keys: Vec<(u32, Key)> = count.into_iter().filter(|(_, c)| c.0 > 1 && c.1).map(|(k, c)| (c.0, k)).collect();
    if keys.is_empty() {
        return false;
    }
    keys.sort_by_key(|(n, k)| (std::cmp::Reverse(*n), k.0, k.1, k.2 as u8));
    keys.truncate(MOST);
    let keys: Vec<Key> = keys.into_iter().map(|k| k.1).collect();
    let mut at: Map<V, u128> = Map::default();
    let mut home = vec![NONE; f.all.len()];
    for b in &over.order {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *b);
    }
    for (n, k) in keys.iter().enumerate() {
        if !f.op(k.0).floats() {
            *at.entry(k.0).or_default() |= 1 << n;
        }
    }
    let n = f.blocks.len();
    // For each block, what it makes known and what it forgets, and what it reads before it forgets it.
    let mut makes = vec![0u128; n];
    let mut keeps = vec![0u128; n];
    let mut asks = vec![0u128; n];
    // Those that it reads for sure, as nothing before could stop the program.
    let mut sure = vec![0u128; n];
    for b in &over.order {
        let x = &f.blocks[*b as usize];
        let start = x.params.iter().filter_map(|p| at.get(p)).fold(0, |a, m| a | m);
        let (mut all, mut none) = (!start, 0);
        let mut first = true;
        for i in &x.all {
            if let Op::Load(p, o) = f.op(*i) {
                if let Some(k) = keys.iter().position(|k| *k == (p, o, f.t(*i))) {
                    asks[*b as usize] |= all & !none & 1 << k;
                    if first {
                        sure[*b as usize] |= all & !none & 1 << k;
                    }
                }
            }
            first &= matches!(f.op(*i), Op::Check(_, SURE, _) | Op::Store(..)) || f.op(*i).pure();
            step(f, &lone, &keys, &at, *i, &mut all);
            step(f, &lone, &keys, &at, *i, &mut none);
        }
        makes[*b as usize] = none;
        keeps[*b as usize] = all;
    }
    // What is known after each block, whichever way led there.
    let solve = |makes: &[u128]| {
        let mut out = vec![!0u128; n];
        let into = |out: &[u128], b: B| if b == 0 { 0 } else { over.before[b as usize].iter().fold(!0, |a, q| a & out[*q as usize]) };
        let mut more = true;
        while more {
            more = false;
            for b in &over.order {
                let i = into(&out, *b) & keeps[*b as usize] | makes[*b as usize];
                more |= out[*b as usize] != i;
                out[*b as usize] = i;
            }
        }
        (over.order.iter().map(|b| (*b, into(&out, *b))).collect::<Map<B, u128>>(), out)
    };
    let (mut into, out) = solve(&makes);
    // Where only some of the ways don't have it, those read it, if they lead nowhere else.
    let mut added = false;
    for b in &over.order {
        let before = &over.before[*b as usize];
        let wants = sure[*b as usize] & !into[b];
        if wants == 0 || before.len() < 2 || *b == 0 || f.blocks[*b as usize].cold {
            continue;
        }
        for (k, key) in keys.iter().enumerate().filter(|(k, _)| wants >> k & 1 != 0) {
            let lack = |q: B| (out[q as usize] | makes[q as usize]) >> k & 1 == 0;
            let there = |q: B| f.op(key.0).floats() || home[key.0 as usize] != NONE && over.over(home[key.0 as usize], q);
            let missing: Vec<B> = before.iter().copied().filter(|q| lack(*q)).collect();
            if missing.len() < before.len() && missing.iter().all(|q| there(*q) && matches!(f.blocks[*q as usize].end, End::Goto(_))) {
                for q in missing {
                    let v = f.add(Op::Load(key.0, key.1), key.2);
                    f.blocks[q as usize].all.push(v);
                    makes[q as usize] |= 1 << k;
                    added = true;
                }
            }
        }
    }
    if added {
        into = solve(&makes).0;
    }
    if !over.order.iter().any(|b| into[b] & asks[*b as usize] != 0) {
        return added;
    }
    let mut left: Vec<usize> = over.before.iter().map(|l| l.len()).collect();
    let vars = keys.len();
    let mut s = Ssa { f, now: vec![NONE; n * vars], vars, types: keys.iter().map(|k| k.2).collect(), before: over.before.clone(), sealed: vec![false; n], waiting: vec![vec![]; n] };
    s.sealed[0] = left[0] == 0;
    let mut new: Map<V, V> = Map::default();
    for b in &over.order {
        if left[*b as usize] == 0 && !s.sealed[*b as usize] {
            s.seal(*b);
        }
        let start = s.f.blocks[*b as usize].params.iter().filter_map(|p| at.get(p)).fold(0, |a, m| a | m);
        let mut known = into[b] & !start;
        let old = std::mem::take(&mut s.f.blocks[*b as usize].all);
        let mut all = Vec::with_capacity(old.len());
        for i in old {
            if let Op::Load(p, o) = s.f.op(i) {
                if let Some(k) = keys.iter().position(|k| *k == (p, o, s.f.t(i))) {
                    if known >> k & 1 != 0 {
                        let v = s.read(k as u32, *b);
                        new.insert(i, v);
                        // Whoever's address this is has another one now.
                        if let Some(m) = at.get(&i) {
                            known &= !m;
                        }
                        continue;
                    }
                }
            }
            if let Some((k, v)) = step(s.f, &lone, &keys, &at, i, &mut known) {
                s.write(k as u32, *b, v);
            }
            all.push(i);
        }
        s.f.blocks[*b as usize].all = all;
        let next: Vec<B> = s.f.blocks[*b as usize].end.targets().map(|t| t.b).collect();
        next.iter().for_each(|n| left[*n as usize] -= 1);
    }
    for b in &over.order {
        if !s.sealed[*b as usize] {
            s.seal(*b);
        }
    }
    let look = |mut v: V| {
        while let Some(n) = new.get(&v) {
            v = *n;
        }
        v
    };
    for b in &over.order {
        for i in std::mem::take(&mut f.blocks[*b as usize].all) {
            f.change(i, &mut |v| *v = look(*v));
            f.blocks[*b as usize].all.push(i);
        }
        let mut end = std::mem::replace(&mut f.blocks[*b as usize].end, End::Never);
        end.change(&mut |v| *v = look(*v));
        f.blocks[*b as usize].end = end;
    }
    true
}
