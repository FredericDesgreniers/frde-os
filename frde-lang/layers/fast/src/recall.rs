//! What was read or written before isn't read again, whichever way led here.
use crate::{promote::Ssa, *};

type Key = (V, i32, T);
/// As many places in memory as there are bits to keep track of them.
const MOST: usize = 128;

struct Places<'a> {
    whose: &'a Whose,
    keys: &'a [Key],
    /// The place that each step reads or writes, if it's one of them.
    of: Vec<u8>,
    /// Those with an address that is worked out by this.
    at: Vec<u128>,
}
const NOWHERE: u8 = 255;
impl Places<'_> {
    /// Which of these aren't sure any more after this step.
    fn gone(&self, f: &Func, i: V, among: u128) -> u128 {
        // Another round of a loop makes another address.
        let mut gone = self.at[i as usize];
        let mut drop = |bad: &dyn Fn(&Key) -> bool| {
            let mut left = among & !0 >> (MOST - self.keys.len());
            while left != 0 {
                let n = left.trailing_zeros();
                left &= left - 1;
                if bad(&self.keys[n as usize]) {
                    gone |= 1 << n;
                }
            }
        };
        let mut wrote = |p: V, o: i32, size: u64| drop(&|(q, r, t)| !self.whose.apart(f, (p, o, size), (*q, *r, t.size())));
        match f.op(i) {
            Op::Store(p, o, v) => wrote(p, o, f.t(v).size()),
            Op::Copy(p, _, n) => wrote(p, 0, n as u64),
            Op::Fill(p, _, n) | Op::Move(p, _, n) => wrote(p, 0, f.as_int(n).map_or(1 << 40, |n| n as u64)),
            Op::Call(_) | Op::Atomic(..) | Op::Fence | Op::Special(..) | Op::Put(..) => drop(&|(q, ..)| self.whose.hits(f, i, *q)),
            // What was on this part of the stack is gone.
            Op::Done(s) => drop(&|(q, ..)| matches!(f.op(base(f, *q)), Op::Slot(r, _) if r == s)),
            _ => {}
        }
        gone
    }
    /// What is known after it for sure: which place, and what is there.
    fn new(&self, f: &Func, i: V) -> Option<(usize, V)> {
        let n = self.of[i as usize];
        (n != NOWHERE).then(|| (n as usize, if let Op::Store(_, _, v) = f.op(i) { v } else { i }))
    }
}

pub fn recall(f: &mut Func) -> bool {
    if f.blocks.len() < 3 {
        return false;
    }
    let over = Over::new(f);
    if over.order.len() < 3 {
        return false;
    }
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
    let whose = Whose::new(f, &over.order);
    let mut places = Places { whose: &whose, keys: &keys, of: vec![NOWHERE; f.all.len()], at: vec![0; f.all.len()] };
    let which: Map<Key, u8> = keys.iter().enumerate().map(|(n, k)| (*k, n as u8)).collect();
    let mut home = vec![NONE; f.all.len()];
    for b in &over.order {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *b);
        for i in &x.all {
            if let Some(k) = match f.op(*i) { Op::Load(p, o) => Some((p, o, f.t(*i))), Op::Store(p, o, v) => Some((p, o, f.t(v))), _ => None } {
                places.of[*i as usize] = which.get(&k).copied().unwrap_or(NOWHERE);
            }
        }
    }
    for (n, k) in keys.iter().enumerate() {
        if !f.op(k.0).floats() {
            places.at[k.0 as usize] |= 1 << n;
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
        let start = x.params.iter().fold(0, |a, p| a | places.at[*p as usize]);
        let (mut all, mut none) = (!start, 0);
        let mut first = true;
        for i in &x.all {
            let new = places.new(f, *i);
            if let (Op::Load(..), Some((k, _))) = (f.op(*i), new) {
                asks[*b as usize] |= all & !none & 1 << k;
                if first {
                    sure[*b as usize] |= all & !none & 1 << k;
                }
            }
            first &= matches!(f.op(*i), Op::Check(_, SURE, _) | Op::Store(..)) || f.op(*i).pure();
            let gone = places.gone(f, *i, all | none);
            let new = new.map_or(0, |n| 1 << n.0);
            (all, none) = (all & !gone | new, none & !gone | new);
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
                    places.of.resize(f.all.len(), NOWHERE);
                    places.at.resize(f.all.len(), 0);
                    places.of[v as usize] = k as u8;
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
    let mut left = over.before.counts();
    let vars = keys.len();
    let mut s = Ssa { f, now: vec![NONE; n * vars], vars, types: keys.iter().map(|k| k.2).collect(), before: &over.before, sealed: vec![false; n], waiting: vec![vec![]; n] };
    s.sealed[0] = left[0] == 0;
    let mut new: Map<V, V> = Map::default();
    for b in &over.order {
        if left[*b as usize] == 0 && !s.sealed[*b as usize] {
            s.seal(*b);
        }
        // The blocks have more parameters now, which no address comes from.
        let start = s.f.blocks[*b as usize].params.iter().fold(0, |a, p| a | places.at.get(*p as usize).unwrap_or(&0));
        let mut known = into[b] & !start;
        let old = std::mem::take(&mut s.f.blocks[*b as usize].all);
        let mut all = Vec::with_capacity(old.len());
        for i in old {
            if let Op::Load(..) = s.f.op(i) {
                if let Some(k) = places.new(s.f, i).map(|n| n.0) {
                    if known >> k & 1 != 0 {
                        let v = s.read(k as u32, *b);
                        new.insert(i, v);
                        // Whoever's address this is has another one now.
                        known &= !places.at[i as usize];
                        continue;
                    }
                }
            }
            known &= !places.gone(s.f, i, known);
            if let Some((k, v)) = places.new(s.f, i) {
                known |= 1 << k;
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
        rename(f, *b, &mut |v| *v = look(*v));
    }
    true
}
