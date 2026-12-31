use crate::*;

const MOST_AT_ONCE: usize = 32;
type Places = u64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Address {
    root: u32,
    at: Option<i64>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Move {
    slot: u32,
    size: i64,
    to: u32,
    at: i64,
}
#[derive(Clone, Copy, Default)]
struct Touches {
    step: usize,
    reads: Places,
    writes: Places,
    overwrites: Places,
    done: Places,
}
struct Moves<'a> {
    f: &'a Func,
    whose: std::rc::Rc<Whose>,
    all: Vec<Move>,
}
fn slot_of(k: usize) -> Places {
    1 << (2 * k)
}
fn other_of(k: usize) -> Places {
    2 << (2 * k)
}
impl Moves<'_> {
    fn address(&self, v: V) -> Address {
        let root = self.whose.root(self.f, v);
        let (mut v, mut at) = (v, 0);
        loop {
            match self.f.op(v) {
                Op::Slot(_, o) => return Address { root, at: Some(at + o as i64) },
                Op::Bin(Bin::Add, x, n) if self.f.as_int(n).is_some() => (v, at) = (x, at + self.f.as_int(n).unwrap()),
                _ => return Address { root, at: (self.whose.param(root).map(|p| self.f.blocks[0].params[p]) == Some(v)).then_some(at) },
            }
        }
    }
    fn is_the_move(&self, i: V, m: &Move) -> bool {
        let Op::CopyApartOrSame(p, q, n) = self.f.op(i) else { return false };
        let ends = [Address { root: m.slot, at: Some(0) }, Address { root: m.to, at: Some(m.at) }];
        let is = [self.address(p), self.address(q)];
        n as i64 == m.size && (is == ends || is == [ends[1], ends[0]])
    }
    fn find(&mut self, order: &[B]) {
        let f = self.f;
        let mut compared: Set<(u32, u32)> = Set::default();
        for i in order.iter().flat_map(|b| &f.blocks[*b as usize].all) {
            if let Op::Cmp(_, x, y) | Op::Overflows(_, _, x, y) | Op::StopUnlessLess(x, y, _) | Op::Bin(Bin::Sub, x, y) = f.op(*i) {
                let (x, y) = (self.whose.root(f, x), self.whose.root(f, y));
                compared.extend([(x, y), (y, x)]);
            }
        }
        for i in order.iter().flat_map(|b| &f.blocks[*b as usize].all) {
            let Op::CopyApartOrSame(p, q, n) = f.op(*i) else { continue };
            let (p, q) = (self.address(p), self.address(q));
            for (from, to) in [(q, p), (p, q)] {
                let (Some(0), Some(at), Some(s)) = (from.at, to.at, f.slots.get(from.root as usize)) else { continue };
                let has_room = at >= 0 && at % s.align as i64 == 0 && f.slots.get(to.root as usize).is_none_or(|t| at + n as i64 <= t.size as i64 && t.align <= 16);
                let only_here = |r: u32| self.whose.only_this_function_can_use(r) && !compared.contains(&(from.root, to.root));
                let m = Move { slot: from.root, size: n as i64, to: to.root, at };
                if s.size == n && s.align <= 16 && from.root != to.root && has_room && only_here(from.root) && only_here(to.root) && !self.all.contains(&m) && self.all.len() < MOST_AT_ONCE {
                    self.all.push(m);
                }
            }
        }
    }
    fn places(&self, a: Address, size: Option<i64>) -> (Places, Places) {
        let (mut some, mut whole) = (0, 0);
        for (k, m) in self.all.iter().enumerate() {
            for (bit, root, at) in [(slot_of(k), m.slot, 0), (other_of(k), m.to, m.at)] {
                if root != a.root {
                    continue;
                }
                match (a.at, size) {
                    (Some(from), Some(n)) => {
                        some |= if from < at + m.size && at < from + n { bit } else { 0 };
                        whole |= if from <= at && at + m.size <= from + n { bit } else { 0 };
                    }
                    _ => some |= bit,
                }
            }
        }
        (some, whole)
    }
    fn touches(&self, i: V) -> Touches {
        let f = self.f;
        let mut t = Touches::default();
        let mut touch = |v: V, size: Option<i64>, reads: bool, writes: bool| {
            let (some, whole) = self.places(self.address(v), size);
            t.reads |= if reads { some } else { 0 };
            t.writes |= if writes { some } else { 0 };
            t.overwrites |= if writes && !reads { whole } else { 0 };
        };
        let own = f.t(i).size() as i64;
        match f.op(i) {
            Op::Load(p, o) => {
                let a = self.address(p);
                t.reads = self.places(Address { at: a.at.map(|at| at + o as i64), ..a }, Some(own)).0;
            }
            Op::Store(p, o, v) => {
                let a = self.address(p);
                (t.writes, t.overwrites) = self.places(Address { at: a.at.map(|at| at + o as i64), ..a }, Some(f.t(v).size() as i64));
            }
            Op::VolatileLoad(p) => touch(p, Some(own), true, false),
            Op::VolatileStore(p, v) => touch(p, Some(f.t(v).size() as i64), true, true),
            Op::CopyApartOrSame(p, q, n) => {
                touch(p, Some(n as i64), false, true);
                touch(q, Some(n as i64), true, false);
            }
            Op::CopyOverlapping(p, q, n) => {
                touch(p, f.as_int(n), false, true);
                touch(q, f.as_int(n), true, false);
            }
            Op::Fill(p, _, n) => touch(p, f.as_int(n), false, true),
            Op::Compare(p, q, n) => {
                touch(p, f.as_int(n), true, false);
                touch(q, f.as_int(n), true, false);
            }
            Op::Atomic(_, p, ..) => touch(p, None, true, true),
            Op::Call(c) => f.calls[c as usize].args.iter().for_each(|a| touch(*a, None, true, true)),
            Op::SlotDone(s) => t.done = self.places(Address { root: s, at: None }, None).0,
            _ => {}
        }
        t
    }
    fn without_conflicts(&self, over: &Dominators) -> (Vec<Move>, Set<V>) {
        let f = self.f;
        let blocks = f.blocks.len();
        let result = |r: u32| f.first_param_is_empty_room_for_the_result && self.whose.param(r) == Some(0);
        let had_something = self.all.iter().enumerate().filter(|(_, m)| self.whose.param(m.to).is_some() && !result(m.to)).fold(0, |a, (k, _)| a | other_of(k));
        let behind_params = self.all.iter().enumerate().filter(|(_, m)| self.whose.param(m.to).is_some()).fold(0, |a, (k, _)| a | other_of(k));
        let steps: Vec<Vec<Touches>> = f.blocks.iter().map(|b| {
            b.all.iter().enumerate().map(|(step, i)| Touches { step, ..self.touches(*i) }).filter(|t| t.reads | t.writes | t.done != 0).collect()
        }).collect();
        let (mut written_by, mut read_after) = (vec![0 as Places; blocks], vec![0 as Places; blocks]);
        let before = |written_by: &[Places], b: B| if b == 0 { had_something } else { over.before[b as usize].iter().fold(0, |a, q| a | written_by[*q as usize]) };
        loop {
            let mut more = false;
            for b in &over.order {
                let now = steps[*b as usize].iter().fold(before(&written_by, *b), |now, t| (now | t.writes) & !t.done);
                more |= std::mem::replace(&mut written_by[*b as usize], now) != now;
            }
            if !more {
                break;
            }
        }
        let asked_before = |read_after: &[Places], b: B| steps[b as usize].iter().rev().fold(read_after[b as usize], |now, t| now & !t.overwrites & !t.done | t.reads);
        loop {
            let mut more = false;
            for b in over.order.iter().rev() {
                let end = &f.blocks[*b as usize].end;
                let now = end.targets().fold(if matches!(end, End::Return(_)) { behind_params } else { 0 }, |a, t| a | asked_before(&read_after, t.b));
                more |= std::mem::replace(&mut read_after[*b as usize], now) != now;
            }
            if !more {
                break;
            }
        }
        let mut conflicts = vec![false; self.all.len()];
        let mut still_needed: Set<(V, usize)> = Set::default();
        for b in &over.order {
            let all = &steps[*b as usize];
            let mut written = before(&written_by, *b);
            let mut asked_after: Vec<Places> = vec![read_after[*b as usize]; all.len()];
            for k in (1..all.len()).rev() {
                asked_after[k - 1] = asked_after[k] & !all[k].overwrites & !all[k].done | all[k].reads;
            }
            for (t, asked) in all.iter().zip(asked_after) {
                written = (written | t.writes) & !t.done;
                let needed = written & asked | t.reads | t.writes;
                for (k, m) in self.all.iter().enumerate() {
                    let (one, other) = (slot_of(k), other_of(k));
                    if t.done & (one | other) != 0 && needed & (one | other) != 0 {
                        still_needed.insert((f.blocks[*b as usize].all[t.step], k));
                    }
                    if t.writes & one != 0 && needed & other != 0 || t.writes & other != 0 && needed & one != 0 {
                        conflicts[k] |= !self.is_the_move(f.blocks[*b as usize].all[t.step], m);
                    }
                }
            }
        }
        let mut taken = Set::default();
        let chosen: Vec<usize> = (0..self.all.len()).filter(|k| {
            let m = &self.all[*k];
            !conflicts[*k] && !taken.contains(&m.slot) && !taken.contains(&m.to) && taken.insert(m.slot) | taken.insert(m.to)
        }).collect();
        (chosen.iter().map(|k| self.all[*k]).collect(), still_needed.into_iter().filter(|(_, k)| chosen.contains(k)).map(|x| x.0).collect())
    }
}

fn one_place_for_each_move(f: &mut Watched) -> bool {
    let is_a_move = |f: &Func, i: V| matches!(f.op(i), Op::CopyApartOrSame(p, q, _) if [p, q].iter().any(|v| matches!(f.op(*v), Op::Slot(_, 0))));
    if !f.blocks.iter().flat_map(|b| &b.all).any(|i| is_a_move(f, *i)) {
        return false;
    }
    let (over, whose) = (f.over(), f.whose());
    let mut all = Moves { f, whose, all: vec![] };
    all.find(&over.order);
    if all.all.is_empty() {
        return false;
    }
    let (moves, still_needed) = all.without_conflicts(&over);
    if moves.is_empty() {
        return false;
    }
    let is_not_needed_any_more: Set<V> = over.order.iter().flat_map(|b| &f.blocks[*b as usize].all).copied().filter(|i| match f.op(*i) {
        Op::SlotDone(s) => moves.iter().any(|m| m.to == s && still_needed.contains(i) || m.slot == s && (still_needed.contains(i) || f.slots.get(m.to as usize).is_none_or(|t| t.size as i64 != m.size))),
        _ => moves.iter().any(|m| all.is_the_move(*i, m)),
    }).collect();
    let f = f.to_change();
    let params = f.slots.len() as u32;
    for m in &moves {
        let gone = f.slots[m.slot as usize];
        if let Some(s) = f.slots.get_mut(m.to as usize) {
            s.align = s.align.max(gone.align);
            s.used_bytes = !0;
        }
    }
    for b in over.order.iter().copied() {
        let old = std::mem::take(&mut f.blocks[b as usize].all);
        let mut new = Vec::with_capacity(old.len());
        let mut end = std::mem::replace(&mut f.blocks[b as usize].end, End::Never);
        let renew = |f: &mut Func, new: &mut Vec<V>, v: &mut V| {
            let Op::Slot(s, o) = f.op(*v) else { return };
            let Some(m) = moves.iter().find(|m| m.slot == s) else { return };
            let at = m.at + o as i64;
            *v = if m.to < params {
                f.add(Op::Slot(m.to, at as i32), T::I64)
            } else {
                let p = f.blocks[0].params[(m.to - params) as usize];
                if at == 0 { p } else {
                    let n = f.int(T::I64, at);
                    new.push(f.add(Op::Bin(Bin::Add, p, n), T::I64));
                    new[new.len() - 1]
                }
            };
        };
        for i in old {
            if is_not_needed_any_more.contains(&i) {
                continue;
            }
            if let Op::SlotDone(s) = &mut f.all[i as usize].op {
                *s = moves.iter().find(|m| m.slot == *s).map_or(*s, |m| m.to);
            }
            let mut uses = vec![];
            f.uses(i, &mut |v| uses.push(v));
            let old = uses.clone();
            uses.iter_mut().for_each(|v| renew(f, &mut new, v));
            f.change(i, &mut |v| *v = old.iter().position(|u| u == v).map_or(*v, |k| uses[k]));
            new.push(i);
        }
        let mut uses = vec![];
        end.uses(&mut |v| uses.push(v));
        let old = uses.clone();
        uses.iter_mut().for_each(|v| renew(f, &mut new, v));
        end.change(&mut |v| *v = old.iter().position(|u| u == v).map_or(*v, |k| uses[k]));
        (f.blocks[b as usize].all, f.blocks[b as usize].end) = (new, end);
    }
    true
}
pub fn build_in_place(f: &mut Watched) -> bool {
    let mut more = false;
    while one_place_for_each_move(f) {
        more = true;
    }
    more
}
