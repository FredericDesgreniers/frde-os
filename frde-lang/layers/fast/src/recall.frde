use crate::{promote::{Ends, Ssa}, *};

type Key = (V, i32, T);
const ONE_FOR_EACH_BIT: usize = u128::BITS as usize;

struct Places<'a> {
    whose: &'a Whose,
    keys: &'a [Key],
    of_step: Vec<u8>,
}
const NOWHERE: u8 = 255;
impl Places<'_> {
    // WHY: That a loop makes another address each time doesn't matter: on the way to where it's made for the first time
    // nothing is known of it, so nothing is known there at all.
    fn forgotten_after(&self, f: &Func, i: V, among: u128) -> u128 {
        let mut gone = 0;
        let mut drop = |bad: &dyn Fn(&Key) -> bool| {
            let mut left = among & !0 >> (ONE_FOR_EACH_BIT - self.keys.len());
            while left != 0 {
                let n = left.trailing_zeros();
                left &= left - 1;
                if bad(&self.keys[n as usize]) {
                    gone |= 1 << n;
                }
            }
        };
        let mut wrote = |p: V, o: i32, size: u64| drop(&|(q, r, t)| !self.whose.write_leaves_alone(f, (p, o, size), (*q, *r, t.size())));
        match f.op(i) {
            Op::Store(p, o, v) => wrote(p, o, f.t(v).size()),
            Op::CopyApartOrSame(p, _, n) => wrote(p, 0, n as u64),
            Op::Fill(p, _, n) | Op::CopyOverlapping(p, _, n) => wrote(p, 0, f.as_int(n).map_or(1 << 40, |n| n as u64)),
            Op::Call(_) | Op::Atomic(..) | Op::Fence | Op::Special(..) | Op::VolatileStore(..) | Op::SlotDone(_) => drop(&|(q, ..)| self.whose.may_be_changed_by(f, i, *q)),
            _ => {}
        }
        gone
    }
    fn known_after(&self, f: &Func, i: V) -> Option<(usize, V)> {
        let n = self.of_step[i as usize];
        (n != NOWHERE).then(|| (n as usize, if let Op::Store(_, _, v) = f.op(i) { v } else { i }))
    }
}

pub fn reuse_what_was_read_or_written(f: &mut Watched) -> bool {
    if f.blocks.len() < 3 {
        return false;
    }
    let over = f.over();
    if over.order.len() < 3 {
        return false;
    }
    #[derive(Default)]
    struct Count {
        uses: u32,
        is_read: bool,
    }
    let mut count: Map<Key, Count> = Map::default();
    for i in over.order.iter().flat_map(|b| &f.blocks[*b as usize].all) {
        match f.op(*i) {
            Op::Load(p, o) => {
                let c = count.entry((p, o, f.t(*i))).or_default();
                *c = Count { uses: c.uses + 1, is_read: true };
            }
            Op::Store(p, o, v) => count.entry((p, o, f.t(v))).or_default().uses += 1,
            _ => {}
        }
    }
    let mut keys: Vec<(u32, Key)> = count.into_iter().filter(|(_, c)| c.uses > 1 && c.is_read).map(|(k, c)| (c.uses, k)).collect();
    if keys.is_empty() {
        return false;
    }
    keys.sort_by_key(|(n, k)| (std::cmp::Reverse(*n), k.0, k.1, k.2 as u8));
    keys.truncate(ONE_FOR_EACH_BIT);
    let keys: Vec<Key> = keys.into_iter().map(|k| k.1).collect();
    let whose = f.whose();
    let mut places = Places { whose: &whose, keys: &keys, of_step: vec![NOWHERE; f.all.len()] };
    let which: Map<Key, u8> = keys.iter().enumerate().map(|(n, k)| (*k, n as u8)).collect();
    let mut home = vec![NONE; f.all.len()];
    for b in &over.order {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *b);
        for i in &x.all {
            if let Some(k) = match f.op(*i) { Op::Load(p, o) => Some((p, o, f.t(*i))), Op::Store(p, o, v) => Some((p, o, f.t(v))), _ => None } {
                places.of_step[*i as usize] = which.get(&k).copied().unwrap_or(NOWHERE);
            }
        }
    }
    let n = f.blocks.len();
    let mut makes_known = vec![0u128; n];
    let mut keeps_known = vec![0u128; n];
    let mut reads_before_it_forgets = vec![0u128; n];
    let mut reads_for_sure = vec![0u128; n];
    for b in &over.order {
        let x = &f.blocks[*b as usize];
        let (mut all, mut none) = (!0, 0);
        let mut nothing_could_stop_before = true;
        for i in &x.all {
            let new = places.known_after(f, *i);
            if let (Op::Load(..), Some((k, _))) = (f.op(*i), new) {
                reads_before_it_forgets[*b as usize] |= all & !none & 1 << k;
                if nothing_could_stop_before {
                    reads_for_sure[*b as usize] |= all & !none & 1 << k;
                }
            }
            nothing_could_stop_before &= matches!(f.op(*i), Op::StopIf(_, CANNOT_FAIL, _) | Op::Note(..) | Op::Store(..)) || f.op(*i).can_go_if_unused();
            let gone = places.forgotten_after(f, *i, all | none);
            let new = new.map_or(0, |n| 1 << n.0);
            (all, none) = (all & !gone | new, none & !gone | new);
        }
        makes_known[*b as usize] = none;
        keeps_known[*b as usize] = all;
    }
    let solve_known_into_and_after = |makes_known: &[u128]| {
        let mut out = vec![!0u128; n];
        let into = |out: &[u128], b: B| if b == 0 { 0 } else { over.before[b as usize].iter().fold(!0, |a, q| a & out[*q as usize]) };
        let mut more = true;
        while more {
            more = false;
            for b in &over.order {
                let i = into(&out, *b) & keeps_known[*b as usize] | makes_known[*b as usize];
                more |= out[*b as usize] != i;
                out[*b as usize] = i;
            }
        }
        (over.order.iter().map(|b| (*b, into(&out, *b))).collect::<Map<B, u128>>(), out)
    };
    let (mut known_into, known_after) = solve_known_into_and_after(&makes_known);
    let mut added = false;
    for b in &over.order {
        let before = &over.before[*b as usize];
        let wants = reads_for_sure[*b as usize] & !known_into[b];
        if wants == 0 || before.len() < 2 || *b == 0 || f.blocks[*b as usize].cold {
            continue;
        }
        for (k, key) in keys.iter().enumerate().filter(|(k, _)| wants >> k & 1 != 0) {
            let lack = |q: B| (known_after[q as usize] | makes_known[q as usize]) >> k & 1 == 0;
            let there = |q: B| f.op(key.0).has_no_block() || home[key.0 as usize] != NONE && over.dominates(home[key.0 as usize], q);
            let missing: Vec<B> = before.iter().copied().filter(|q| lack(*q)).collect();
            let leads_nowhere_else = |q: B| matches!(f.blocks[q as usize].end, End::Goto(_));
            if missing.len() < before.len() && missing.iter().all(|q| there(*q) && leads_nowhere_else(*q)) {
                for q in missing {
                    let f = f.to_change();
                    let v = f.add(Op::Load(key.0, key.1), key.2);
                    f.blocks[q as usize].all.push(v);
                    places.of_step.resize(f.all.len(), NOWHERE);
                    places.of_step[v as usize] = k as u8;
                    makes_known[q as usize] |= 1 << k;
                    added = true;
                }
            }
        }
    }
    if added {
        known_into = solve_known_into_and_after(&makes_known).0;
    }
    if !over.order.iter().any(|b| known_into[b] & reads_before_it_forgets[*b as usize] != 0) {
        return added;
    }
    let f = f.to_change();
    let mut left = over.before.counts();
    let vars = keys.len();
    let mut s = Ssa { f, now: Ends::new(n, vars), types: keys.iter().map(|k| k.2).collect(), before: &over.before, all_before_are_done: vec![false; n], waiting: vec![vec![]; n] };
    s.all_before_are_done[0] = left[0] == 0;
    let mut new: Map<V, V> = Map::default();
    for b in &over.order {
        if left[*b as usize] == 0 && !s.all_before_are_done[*b as usize] {
            s.seal(*b);
        }
        let mut known = known_into[b];
        let old = std::mem::take(&mut s.f.blocks[*b as usize].all);
        let mut all = Vec::with_capacity(old.len());
        for i in old {
            if let Op::Load(..) = s.f.op(i) {
                if let Some(k) = places.known_after(s.f, i).map(|n| n.0) {
                    if known >> k & 1 != 0 {
                        let v = s.read(k as u32, *b);
                        new.insert(i, v);
                        continue;
                    }
                }
            }
            known &= !places.forgotten_after(s.f, i, known);
            if let Some((k, v)) = places.known_after(s.f, i) {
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
        if !s.all_before_are_done[*b as usize] {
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
        replace_values(f, *b, &mut |v| *v = look(*v));
    }
    true
}
