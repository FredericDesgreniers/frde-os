use crate::{whose::start_and_distance, *};
use std::rc::Rc;

const ONE_FOR_EACH_BIT: usize = u128::BITS as usize;
#[derive(Clone, Copy)]
struct Copied {
    to: V,
    from: V,
    size: u32,
}

struct Known<'a> {
    f: &'a Func,
    whose: Rc<Whose>,
    all: Vec<Copied>,
    bit_of_step: Vec<u128>,
}
impl Known<'_> {
    // WHY: for an address that a loop makes anew, the reason at `Places::forgotten_after` in `recall.rs` holds here too.
    fn forgotten_after(&self, i: V, among: u128) -> u128 {
        let f = self.f;
        let mut gone = 0;
        let mut drop = |bad: &dyn Fn(&Copied) -> bool| {
            let mut left = among;
            while left != 0 {
                let k = left.trailing_zeros();
                left &= left - 1;
                if bad(&self.all[k as usize]) {
                    gone |= 1 << k;
                }
            }
        };
        let mut wrote = |w: (V, i32, u64)| drop(&|c| !self.whose.write_leaves_alone(f, w, (c.to, 0, c.size as u64)) || !self.whose.write_leaves_alone(f, w, (c.from, 0, c.size as u64)));
        match f.op(i) {
            Op::Store(p, o, v) => wrote((p, o, f.t(v).size())),
            Op::CopyApartOrSame(p, _, n) => wrote((p, 0, n as u64)),
            Op::Fill(p, _, n) | Op::CopyOverlapping(p, _, n) => wrote((p, 0, f.as_int(n).map_or(1 << 40, |n| n as u64))),
            Op::Call(_) | Op::Atomic(..) | Op::Fence | Op::Special(..) | Op::VolatileStore(..) | Op::SlotDone(_) => drop(&|c| self.whose.may_be_changed_by(f, i, c.to) || self.whose.may_be_changed_by(f, i, c.from)),
            _ => {}
        }
        gone
    }
    fn step(&self, i: V, now: &mut u128) {
        *now = *now & !self.forgotten_after(i, *now) | self.bit_of_step[i as usize];
    }
}

fn steps(f: &Func) -> impl Iterator<Item = V> + '_ {
    f.blocks.iter().flat_map(|b| b.all.iter().copied())
}
pub fn read_from_the_original(f: &mut Watched) -> bool {
    let copy = |f: &Func, i: V| match f.op(i) {
        Op::CopyApartOrSame(to, from, size) if !matches!(size, 1 | 2 | 4 | 8) && to != from => Some(Copied { to, from, size }),
        _ => None,
    };
    let copied_to: Vec<(Op, i64, i64)> = steps(f).filter_map(|i| copy(f, i)).map(|c| {
        let (root, at) = start_and_distance(f, c.to);
        (root, at, at + c.size as i64)
    }).collect();
    let is_read_from_a_copy = |p: V, o: i64, size: i64| {
        let (root, at) = start_and_distance(f, p);
        copied_to.iter().any(|(r, from, to)| *r == root && at + o >= *from && at + o + size <= *to)
    };
    let any_is_read = !copied_to.is_empty() && steps(f).any(|i| match f.op(i) {
        Op::Load(p, o) => is_read_from_a_copy(p, o as i64, f.t(i).size() as i64),
        Op::CopyApartOrSame(_, q, n) => is_read_from_a_copy(q, 0, n as i64),
        _ => false,
    });
    if !any_is_read {
        return false;
    }
    let (over, whose) = (f.over(), f.whose());
    let mut k = Known { f, whose, all: vec![], bit_of_step: vec![0; f.all.len()] };
    for i in over.order.iter().flat_map(|b| &f.blocks[*b as usize].all) {
        if let (Some(c), true) = (copy(f, *i), k.all.len() < ONE_FOR_EACH_BIT) {
            k.bit_of_step[*i as usize] = 1 << k.all.len();
            k.all.push(c);
        }
    }
    let every = if k.all.len() == ONE_FOR_EACH_BIT { !0 } else { (1 << k.all.len()) - 1 };
    let n = f.blocks.len();
    let (mut makes, mut keeps) = (vec![0u128; n], vec![0u128; n]);
    for b in &over.order {
        let (mut none, mut all) = (0, every);
        for i in &f.blocks[*b as usize].all {
            let gone = k.forgotten_after(*i, none | all);
            (none, all) = (none & !gone | k.bit_of_step[*i as usize], all & !gone | k.bit_of_step[*i as usize]);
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
    let mut address_from_now_on: Map<V, (Op, i64)> = Map::default();
    for b in &over.order {
        let mut now = into(&out, *b);
        for i in &f.blocks[*b as usize].all {
            let read = match f.op(*i) {
                Op::Load(p, o) => Some((p, o as i64, f.t(*i).size() as i64)),
                Op::CopyApartOrSame(_, q, n) => Some((q, 0, n as i64)),
                _ => None,
            };
            if let (Some((p, o, size)), true) = (read, now != 0) {
                let (mut root, mut at) = start_and_distance(f, p);
                at += o;
                let mut some = false;
                for _ in 0..16 {
                    let next = k.all.iter().enumerate().find_map(|(j, c)| {
                        if now >> j & 1 == 0 {
                            return None;
                        }
                        let (r, s) = start_and_distance(f, c.to);
                        let is_single_value = matches!(f.op(*i), Op::Load(..));
                        let may_spare_all_of_the_copy = matches!(r, Op::Slot(s, _) if k.whose.is_unknown_to_others(s));
                        if r != root || at < s || at + size > s + c.size as i64 || is_single_value && !may_spare_all_of_the_copy {
                            return None;
                        }
                        let (q, d) = match f.op(c.from) {
                            Op::Global(g, o) => (Op::Global(g, 0), o as i64),
                            _ => start_and_distance(f, c.from),
                        };
                        Some((q, d + at - s))
                    });
                    let Some(next) = next else { break };
                    (root, at) = next;
                    some = true;
                }
                if some {
                    address_from_now_on.insert(*i, (root, at));
                }
            }
            k.step(*i, &mut now);
        }
    }
    if address_from_now_on.is_empty() {
        return false;
    }
    let f = f.to_change();
    for b in &over.order {
        if !f.blocks[*b as usize].all.iter().any(|i| address_from_now_on.contains_key(i)) {
            continue;
        }
        for i in std::mem::take(&mut f.blocks[*b as usize].all) {
            if let Some((root, at)) = address_from_now_on.remove(&i) {
                let near = |at: i64| i32::try_from(at).unwrap();
                let from = match root {
                    Op::Slot(s, _) => f.add(Op::Slot(s, near(at)), T::I64),
                    Op::Global(g, _) => f.add(Op::Global(g, near(at)), T::I64),
                    Op::HideWhatIsKnown(v) if at == 0 => v,
                    Op::HideWhatIsKnown(v) => {
                        let n = f.int(T::I64, at);
                        let v = f.add(Op::Bin(Bin::Add, v, n), T::I64);
                        f.blocks[*b as usize].all.push(v);
                        v
                    }
                    _ => unreachable!(),
                };
                f.all[i as usize].op = match f.op(i) {
                    Op::Load(..) => Op::Load(from, 0),
                    Op::CopyApartOrSame(p, _, n) => Op::CopyApartOrSame(p, from, n),
                    o => o,
                };
                if let Op::CopyApartOrSame(p, q, _) = f.op(i) {
                    if f.op(p).has_no_block() && f.op(p) == f.op(q) || p == q {
                        continue;
                    }
                }
            }
            f.blocks[*b as usize].all.push(i);
        }
    }
    true
}

pub fn read_constant_tables_in_place(f: &mut Watched, w: &dyn World) -> bool {
    let over = f.over();
    let mut copy_of: Map<u32, Option<(Gid, i32)>> = Map::default();
    for i in over.order.iter().flat_map(|b| &f.blocks[*b as usize].all) {
        if let Op::CopyApartOrSame(p, q, n) = f.op(*i) {
            if let (Op::Slot(s, 0), Op::Global(g, o)) = (f.op(p), f.op(q)) {
                let all = f.slots[s as usize].size == n && w.constant_data(g).is_some();
                copy_of.entry(s).and_modify(|x| *x = None).or_insert(all.then_some((g, o)));
            }
        }
    }
    copy_of.retain(|_, x| x.is_some());
    if copy_of.is_empty() {
        return false;
    }
    let mut slot_of_sum: Map<V, u32> = Map::default();
    let of = |slot_of_sum: &Map<V, u32>, v: V| if let Op::Slot(s, _) = f.op(v) { Some(s) } else { slot_of_sum.get(&v).copied() };
    for b in &over.order {
        let x = &f.blocks[*b as usize];
        for i in &x.all {
            let only_reads_there = match f.op(*i) {
                Op::Load(p, _) => p,
                Op::CopyApartOrSame(_, q, _) => q,
                Op::Bin(Bin::Add, p, y) if of(&slot_of_sum, y).is_none() => {
                    if let Some(s) = of(&slot_of_sum, p) {
                        slot_of_sum.insert(*i, s);
                    }
                    p
                }
                _ => NONE,
            };
            let makes_the_copy = matches!(f.op(*i), Op::CopyApartOrSame(p, q, _) if matches!((f.op(p), f.op(q)), (Op::Slot(_, 0), Op::Global(..))));
            f.uses(*i, &mut |v| if let (Some(s), false) = (of(&slot_of_sum, v), v == only_reads_there || makes_the_copy) { copy_of.remove(&s); });
        }
        x.end.uses(&mut |v| if let Some(s) = of(&slot_of_sum, v) { copy_of.remove(&s); });
    }
    if copy_of.is_empty() {
        return false;
    }
    let slot = |f: &Func, v: V| if let Op::Slot(s, o) = f.op(v) { copy_of.get(&s).map(|x| (x.unwrap(), o)) } else { None };
    let f = f.to_change();
    for b in over.order.iter().copied() {
        let mut all = std::mem::take(&mut f.blocks[b as usize].all);
        all.retain(|i| match f.op(*i) {
            Op::SlotDone(s) => !copy_of.contains_key(&s),
            Op::CopyApartOrSame(p, ..) => slot(f, p).is_none(),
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
