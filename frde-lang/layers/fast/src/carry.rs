use crate::*;

#[derive(Clone, PartialEq, Debug, Default)]
struct Sum {
    times: Vec<(V, i64)>,
    more: i64,
}
const MOST_PARTS: usize = 6;
impl Sum {
    fn of(f: &Func, v: V, instead: &dyn Fn(V) -> Option<V>) -> Option<Sum> {
        let mut s = Sum::default();
        s.add(f, v, 1, instead, 12)?;
        s.times.retain(|x| x.1 != 0);
        s.times.sort_unstable();
        Some(s)
    }
    fn add(&mut self, f: &Func, v: V, times: i64, instead: &dyn Fn(V) -> Option<V>, deep: u32) -> Option<()> {
        if deep == 0 {
            return None;
        }
        let none = |_: V| None;
        if let Some(w) = instead(v) {
            return self.add(f, w, times, &none, deep - 1);
        }
        match f.op(v) {
            Op::Int(n) => self.more = self.more.wrapping_add(n.wrapping_mul(times)),
            Op::Bin(Bin::Add, x, y) if f.t(v) == T::I64 => {
                self.add(f, x, times, instead, deep - 1)?;
                self.add(f, y, times, instead, deep - 1)?;
            }
            Op::Bin(Bin::Sub, x, y) if f.t(v) == T::I64 => {
                self.add(f, x, times, instead, deep - 1)?;
                self.add(f, y, times.wrapping_neg(), instead, deep - 1)?;
            }
            Op::Bin(Bin::Shl, x, n) if f.t(v) == T::I64 && f.as_int(n).is_some_and(|n| (0..64).contains(&n)) => self.add(f, x, times.wrapping_shl(f.as_int(n)? as u32), instead, deep - 1)?,
            Op::Bin(Bin::Mul, x, n) if f.t(v) == T::I64 && f.as_int(n).is_some() => self.add(f, x, times.wrapping_mul(f.as_int(n)?), instead, deep - 1)?,
            _ => match self.times.iter().position(|x| x.0 == v) {
                Some(k) => self.times[k].1 = self.times[k].1.wrapping_add(times),
                None if self.times.len() < MOST_PARTS => self.times.push((v, times)),
                None => return None,
            },
        }
        Some(())
    }
    fn plus(mut self, n: i32) -> Sum {
        self.more = self.more.wrapping_add(n as i64);
        self
    }
}
struct Access {
    at: V,
    block: B,
    address: V,
    sum: Sum,
    t: T,
    value: V,
    is_first: bool,
}
pub fn keep_in_a_register_for_the_next_time_around(f: &mut Watched) -> bool {
    let over = f.over();
    let loops = loops_inner_first(f, &over);
    if loops.is_empty() {
        return false;
    }
    let whose = f.whose();
    let mut home = vec![NONE; f.all.len()];
    for b in &over.order {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *b);
    }
    let mut instead = vec![NONE; f.all.len()];
    let mut some = false;
    'loops: for l in &loops {
        let h = l.head;
        let ([back], false) = (&l.leading_back[..], h == 0 || f.blocks[h as usize].cold) else { continue };
        let mut outside = over.before[h as usize].iter().copied().filter(|b| !l.inside[*b as usize]);
        let (Some(from), None) = (outside.next(), outside.next()) else { continue };
        if f.blocks[*back as usize].end.targets().filter(|t| t.b == h).count() != 1 || f.blocks[from as usize].end.targets().filter(|t| t.b == h).count() != 1 {
            continue;
        }
        let args = |f: &Func, b: B| f.blocks[b as usize].end.targets().find(|t| t.b == h).unwrap().args.clone();
        let (first, next) = (args(f, from), args(f, *back));
        let params = f.blocks[h as usize].params.clone();
        let of_next = |v: V| params.iter().position(|p| *p == v).map(|k| next[k]);
        let of_first = |v: V| params.iter().position(|p| *p == v).map(|k| first[k]);
        let itself = |_: V| None;
        let (mut reads, mut writes, mut others): (Vec<Access>, Vec<Access>, Vec<V>) = (vec![], vec![], vec![]);
        for b in over.order.iter().copied().filter(|b| l.inside[*b as usize]) {
            let mut nothing_could_stop_before = b == h;
            for i in &f.blocks[b as usize].all {
                match f.op(*i) {
                    Op::Load(p, o) => {
                        if let Some(sum) = Sum::of(f, p, &itself) {
                            reads.push(Access { at: *i, block: b, address: p, sum: sum.plus(o), t: f.t(*i), value: *i, is_first: nothing_could_stop_before });
                        }
                    }
                    Op::Store(p, o, v) => match Sum::of(f, p, &itself) {
                        Some(sum) => writes.push(Access { at: *i, block: b, address: p, sum: sum.plus(o), t: f.t(v), value: v, is_first: false }),
                        None => others.push(*i),
                    },
                    Op::CopyApartOrSame(..) | Op::CopyOverlapping(..) | Op::Fill(..) | Op::Call(_) | Op::Atomic(..) | Op::Fence | Op::Special(..) | Op::VolatileStore(..) | Op::SlotDone(_) => others.push(*i),
                    _ => {}
                }
                nothing_could_stop_before &= matches!(f.op(*i), Op::StopIf(_, CANNOT_FAIL, _) | Op::Note(..)) || f.op(*i).can_go_if_unused();
            }
        }
        if reads.is_empty() || reads.len() > 40 || writes.len() > 20 || others.len() > 20 {
            continue;
        }
        for r in &reads {
            if instead[r.at as usize] != NONE {
                continue;
            }
            let Op::Load(p, o) = f.op(r.at) else { unreachable!() };
            let is_made_outside = |v: V| f.op(v).has_no_block() || home.get(v as usize).is_some_and(|h| *h != NONE && !l.inside[*h as usize]);
            let changes = r.sum.times.iter().any(|t| params.contains(&t.0));
            if !changes || !r.sum.times.iter().all(|t| params.contains(&t.0) || is_made_outside(t.0)) {
                continue;
            }
            let Some(where_it_reads_next) = Sum::of(f, p, &of_next).map(|s| s.plus(o)) else { continue };
            let Some(k) = writes.iter().chain(&reads).find(|k| k.sum == where_it_reads_next && k.t == r.t && k.at != r.at && over.dominates(k.block, *back)) else { continue };
            let is_write = matches!(f.op(k.at), Op::Store(..));
            let is_never_written_again_where_it_was_last_time = r.sum.times == k.sum.times && r.sum.more.abs_diff(k.sum.more) >= r.t.size();
            let left_alone = is_never_written_again_where_it_was_last_time
                && writes.iter().filter(|w| !is_write || w.at != k.at).all(|w| whose.never_lead_to_the_same(f, w.address, p))
                && others.iter().all(|i| match f.op(*i) {
                    Op::Store(q, ..) | Op::CopyApartOrSame(q, ..) | Op::CopyOverlapping(q, ..) | Op::Fill(q, ..) => whose.never_lead_to_the_same(f, q, p),
                    _ => !whose.may_be_changed_by(f, *i, p),
                });
            if !left_alone {
                continue;
            }
            let Some(where_it_reads_first) = Sum::of(f, p, &of_first).map(|s| s.plus(o)) else { continue };
            let first_value = match known_at_the_end(f, &over, &whose, from, &where_it_reads_first, r.t, p) {
                Some(v) => v,
                None if r.is_first && matches!(f.blocks[from as usize].end, End::Goto(_)) => {
                    let mut new = vec![];
                    let is_made_inside = |v: V| home.get(v as usize).is_some_and(|b| *b != NONE && l.inside[*b as usize]);
                    let Some(p) = made_before(f.to_change(), p, &|v| params.iter().position(|p| *p == v).map(|k| first[k]), &is_made_inside, &mut new, 6) else { continue };
                    let f = f.to_change();
                    let v = f.add(Op::Load(p, o), r.t);
                    new.push(v);
                    f.blocks[from as usize].all.extend(new);
                    v
                }
                None => continue,
            };
            let f = f.to_change();
            let p = f.add(Op::Param(f.blocks[h as usize].params.len() as u32), r.t);
            f.blocks[h as usize].params.push(p);
            for (b, v) in [(from, first_value), (*back, k.value)] {
                f.blocks[b as usize].end.targets_mut().find(|t| t.b == h).unwrap().args.push(v);
            }
            instead.resize(f.all.len(), NONE);
            instead[r.at as usize] = p;
            some = true;
            continue 'loops;
        }
    }
    if some {
        let f = f.to_change();
        for b in &over.order {
            replace_values(f, *b, &mut |v| *v = look(&instead, *v));
        }
    }
    some
}
fn made_before(f: &mut Func, v: V, instead: &dyn Fn(V) -> Option<V>, is_made_inside: &dyn Fn(V) -> bool, new: &mut Vec<V>, deep: u32) -> Option<V> {
    if let Some(w) = instead(v) {
        return Some(w);
    }
    if !is_made_inside(v) {
        return Some(v);
    }
    let (Op::Bin(b @ (Bin::Add | Bin::Sub | Bin::Shl | Bin::Mul), x, y), 1..) = (f.op(v), deep) else { return None };
    let x = made_before(f, x, instead, is_made_inside, new, deep - 1)?;
    let y = made_before(f, y, instead, is_made_inside, new, deep - 1)?;
    let w = f.add(Op::Bin(b, x, y), f.t(v));
    new.push(w);
    Some(w)
}
fn known_at_the_end(f: &Func, over: &Dominators, whose: &Whose, mut b: B, place: &Sum, t: T, address_in_the_same: V) -> Option<V> {
    let itself = |_: V| None;
    let mut steps = 0;
    loop {
        for i in f.blocks[b as usize].all.iter().rev() {
            steps += 1;
            if steps > 60 {
                return None;
            }
            let (p, o, vt, v) = match f.op(*i) {
                Op::Load(p, o) => (p, o, f.t(*i), *i),
                Op::Store(p, o, v) => (p, o, f.t(v), v),
                Op::CopyApartOrSame(q, ..) | Op::CopyOverlapping(q, ..) | Op::Fill(q, ..) if !whose.never_lead_to_the_same(f, q, address_in_the_same) => return None,
                Op::Call(_) | Op::Atomic(..) | Op::Fence | Op::Special(..) | Op::VolatileStore(..) | Op::SlotDone(_) if whose.may_be_changed_by(f, *i, address_in_the_same) => return None,
                _ => continue,
            };
            let there = Sum::of(f, p, &itself).map(|s| s.plus(o));
            if there.as_ref() == Some(place) && vt == t {
                return Some(v);
            }
            if v != *i && !whose.never_lead_to_the_same(f, p, address_in_the_same) {
                let apart = there.is_some_and(|s| s.times == place.times && (s.more.wrapping_sub(place.more) >= t.size() as i64 || place.more.wrapping_sub(s.more) >= vt.size() as i64));
                if !apart {
                    return None;
                }
            }
        }
        let [before] = over.before[b as usize] else { return None };
        b = before;
    }
}
