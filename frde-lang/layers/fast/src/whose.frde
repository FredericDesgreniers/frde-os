use crate::*;

fn bit(i: usize) -> u64 {
    1 << i.min(63)
}

const NO_ADDRESS_SO_FAR: u32 = u32::MAX;
const FROM_ELSEWHERE: u32 = u32::MAX - 1;
const ANYTHING: u32 = u32::MAX - 2;

pub fn start_and_distance(f: &Func, v: V) -> (Op, i64) {
    match f.op(v) {
        Op::Slot(s, o) => (Op::Slot(s, 0), o as i64),
        Op::Bin(Bin::Add, a, n) if f.as_int(n).is_some() && !f.op(a).has_no_block() => (Op::HideWhatIsKnown(a), f.as_int(n).unwrap()),
        _ => (Op::HideWhatIsKnown(v), 0),
    }
}

pub struct Whose {
    slot_or_param: Vec<u32>,
    others_may_know: Vec<bool>,
    first_param: u32,
    only: u64,
    fixed: u64,
}
fn uses_what_is_there_or_makes_an_address_that_is_followed(op: Op) -> bool {
    matches!(op, Op::Load(..) | Op::VolatileLoad(_) | Op::CopyApartOrSame(..) | Op::Cmp(..) | Op::Overflows(..) | Op::StopUnlessLess(..) | Op::StopIf(..) | Op::Note(..) | Op::Bin(Bin::Add | Bin::Sub, ..) | Op::Select(..))
}
impl Whose {
    pub fn if_nobody_asks() -> Whose {
        Whose { slot_or_param: vec![], others_may_know: vec![], first_param: 0, only: 0, fixed: 0 }
    }
    pub fn new(f: &Func, order: &[B]) -> Whose {
        let slots = f.slots.len() as u32;
        let mut w = Whose { slot_or_param: vec![NO_ADDRESS_SO_FAR; f.all.len()], others_may_know: vec![false; f.slots.len() + f.blocks[0].params.len()], first_param: slots, only: f.params_nobody_else_uses, fixed: f.params_nobody_writes };
        for (i, x) in f.all.iter().enumerate() {
            match x.op {
                Op::Slot(s, _) => w.slot_or_param[i] = s,
                Op::Global(..) => w.slot_or_param[i] = FROM_ELSEWHERE,
                _ => {}
            }
        }
        let mut already_passed = vec![false; f.blocks.len()];
        let mut more = true;
        while more {
            more = false;
            already_passed.fill(false);
            for b in order {
                let x = &f.blocks[*b as usize];
                already_passed[*b as usize] = true;
                if *b == 0 {
                    for (i, p) in x.params.iter().enumerate() {
                        let r = if i < 63 && f.address_params >> i & 1 != 0 { slots + i as u32 } else { FROM_ELSEWHERE };
                        let r = w.either(r, w.slot_or_param[*p as usize]);
                        w.set(*p, r);
                    }
                }
                for i in &x.all {
                    let r = w.made(f, f.op(*i));
                    w.set(*i, r);
                }
                for t in x.end.targets() {
                    for (p, a) in f.blocks[t.b as usize].params.iter().zip(&t.args) {
                        let r = w.either(w.slot_or_param[*p as usize], w.root(f, *a));
                        let way_back_brings_something_new = w.set(*p, r) && already_passed[t.b as usize];
                        more |= way_back_brings_something_new;
                    }
                }
            }
        }
        for b in order {
            let x = &f.blocks[*b as usize];
            for i in &x.all {
                match f.op(*i) {
                    op if uses_what_is_there_or_makes_an_address_that_is_followed(op) => {}
                    Op::Store(_, _, v) | Op::VolatileStore(_, v) | Op::Fill(_, v, _) => w.keep(f, v),
                    Op::CopyOverlapping(_, _, n) | Op::Compare(_, _, n) => w.keep(f, n),
                    Op::Atomic(_, _, a, b) => [a, b].into_iter().filter(|v| *v != NONE).for_each(|v| w.keep(f, v)),
                    Op::Call(c) => {
                        let c = &f.calls[c as usize];
                        if let Callee::Ptr(p) = c.to {
                            w.keep(f, p)
                        }
                        c.args.iter().enumerate().filter(|a| c.effect.keeps_args & bit(a.0) != 0).for_each(|a| w.keep(f, *a.1))
                    }
                    _ => f.uses(*i, &mut |v| w.keep(f, v)),
                }
            }
            if let End::Return(l) = &x.end {
                l.iter().for_each(|v| w.keep(f, *v))
            }
        }
        w
    }
    fn set(&mut self, v: V, r: u32) -> bool {
        std::mem::replace(&mut self.slot_or_param[v as usize], r) != r
    }
    fn keep(&mut self, f: &Func, v: V) {
        let r = self.root(f, v);
        if let Some(k) = self.others_may_know.get_mut(r as usize) {
            *k = true
        }
    }
    fn either(&mut self, a: u32, b: u32) -> u32 {
        match (a, b) {
            (NO_ADDRESS_SO_FAR, x) | (x, NO_ADDRESS_SO_FAR) => x,
            (a, b) if a == b => a,
            (a, b) => {
                // WHY: Whoever gets `ANYTHING` isn't noticed any more as someone who knows of these.
                for r in [a, b] {
                    if let Some(k) = self.others_may_know.get_mut(r as usize) {
                        *k = true
                    }
                }
                ANYTHING
            }
        }
    }
    fn made(&mut self, f: &Func, op: Op) -> u32 {
        match op {
            Op::Bin(Bin::Add, a, b) => match (self.root(f, a), self.root(f, b)) {
                (FROM_ELSEWHERE | NO_ADDRESS_SO_FAR, x) | (x, FROM_ELSEWHERE | NO_ADDRESS_SO_FAR) => x,
                (a, b) => self.either(a, b),
            },
            Op::Bin(Bin::Sub, a, b) => match (self.root(f, a), self.root(f, b)) {
                (x, FROM_ELSEWHERE | NO_ADDRESS_SO_FAR) => x,
                (ANYTHING, _) | (_, ANYTHING) => ANYTHING,
                (a, b) if a == b => FROM_ELSEWHERE,
                (a, b) => self.either(a, b),
            },
            Op::Select(_, a, b) => {
                let (a, b) = (self.root(f, a), self.root(f, b));
                self.either(a, b)
            }
            _ => FROM_ELSEWHERE,
        }
    }
    pub fn root(&self, f: &Func, v: V) -> u32 {
        self.slot_or_param.get(v as usize).copied().unwrap_or_else(|| self.root_if_made_since(f, v))
    }
    fn root_if_made_since(&self, f: &Func, v: V) -> u32 {
        match f.op(v) {
            Op::Slot(s, _) => s,
            Op::Int(_) | Op::Undef => NO_ADDRESS_SO_FAR,
            Op::Global(..) => FROM_ELSEWHERE,
            Op::Bin(Bin::Add, a, b) => match (self.root(f, a), self.root(f, b)) {
                (FROM_ELSEWHERE | NO_ADDRESS_SO_FAR, x) | (x, FROM_ELSEWHERE | NO_ADDRESS_SO_FAR) => x,
                _ => ANYTHING,
            },
            _ => ANYTHING,
        }
    }
    pub fn param(&self, r: u32) -> Option<usize> {
        (r >= self.first_param && r < ANYTHING).then(|| (r - self.first_param) as usize)
    }
    pub fn only_this_function_can_use(&self, r: u32) -> bool {
        self.others_may_know.get(r as usize) == Some(&false) && self.param(r).is_none_or(|p| p < 63 && self.only >> p & 1 != 0)
    }
    pub fn is_unknown_to_others(&self, s: u32) -> bool {
        !self.others_may_know[s as usize]
    }
    fn never_changes(&self, r: u32) -> bool {
        self.param(r).is_some_and(|p| p < 63 && self.fixed >> p & 1 != 0)
    }
    pub fn never_lead_to_the_same(&self, f: &Func, p: V, q: V) -> bool {
        let (a, b) = (self.root(f, p), self.root(f, q));
        if a == b && a < ANYTHING || a == ANYTHING || b == ANYTHING {
            return false;
        }
        let slot = |r: u32| r < self.first_param;
        let global = |v: V, r: u32| match r {
            FROM_ELSEWHERE => match f.op(start_of_address(f, v)) {
                Op::Global(g, _) => Some(g),
                _ => None,
            },
            _ => None,
        };
        match (global(p, a), global(q, b)) {
            (Some(a), Some(b)) => return a != b,
            (Some(_), None) if slot(b) => return true,
            (None, Some(_)) if slot(a) => return true,
            _ => {}
        }
        self.only_this_function_can_use(a) || self.only_this_function_can_use(b) || self.never_changes(a) || self.never_changes(b) || (slot(a) || self.param(a).is_some()) && slot(b) || slot(a) && self.param(b).is_some()
    }
    pub fn write_leaves_alone(&self, f: &Func, (p, written, write_size): (V, i32, u64), (q, read, read_size): (V, i32, u64)) -> bool {
        let ((write_start, write_at), (read_start, read_at)) = (start_and_distance(f, p), start_and_distance(f, q));
        if write_start == read_start {
            let (written, read) = (write_at + written as i64, read_at + read as i64);
            return read + read_size as i64 <= written || written + write_size as i64 <= read;
        }
        self.never_lead_to_the_same(f, p, q)
    }
    pub fn may_be_changed_by(&self, f: &Func, i: V, q: V) -> bool {
        let r = self.root(f, q);
        if self.never_changes(r) {
            return false;
        }
        if let Op::SlotDone(s) = f.op(i) {
            let others_may_know = self.others_may_know.get(s as usize) != Some(&false);
            return r == s || others_may_know && r >= ANYTHING && !matches!(f.op(start_of_address(f, q)), Op::Global(..));
        }
        let Op::Call(c) = f.op(i) else {
            let is_about_it = matches!(f.op(i), Op::Atomic(_, p, ..) | Op::VolatileStore(p, _) if !self.never_lead_to_the_same(f, p, q));
            return !self.only_this_function_can_use(r) || is_about_it;
        };
        let c = &f.calls[c as usize];
        c.effect.writes_elsewhere && !self.only_this_function_can_use(r) || c.args.iter().enumerate().any(|(k, a)| c.effect.writes_behind_args & bit(k) != 0 && !matches!(f.op(*a), Op::Int(_)) && !self.never_lead_to_the_same(f, *a, q))
    }
    pub fn effects(&self, f: &Func, order: &[B]) -> EffectOnMemory {
        let mut d = EffectOnMemory { keeps_args: 0, writes_behind_args: 0, writes_elsewhere: false, said_to_be_rare: f.effect.said_to_be_rare };
        for (i, k) in self.others_may_know[self.first_param as usize..].iter().enumerate() {
            let was_not_looked_at_as_it_is_a_number = i < 63 && f.address_params >> i & 1 == 0;
            if *k || was_not_looked_at_as_it_is_a_number {
                d.keeps_args |= bit(i)
            }
        }
        for b in order {
            let x = &f.blocks[*b as usize];
            let nobody_looks_after_it = matches!(x.end, End::Never);
            if nobody_looks_after_it {
                continue;
            }
            for i in &x.all {
                let mut write = |v: V| match self.root(f, v) {
                    r if r < self.first_param => {}
                    r => match self.param(r) {
                        Some(p) => d.writes_behind_args |= bit(p),
                        None => d.writes_elsewhere = true,
                    },
                };
                match f.op(*i) {
                    Op::Store(p, ..) | Op::CopyApartOrSame(p, ..) | Op::CopyOverlapping(p, ..) | Op::Fill(p, ..) => write(p),
                    Op::Call(c) => {
                        let c = &f.calls[c as usize];
                        c.args.iter().enumerate().filter(|a| c.effect.writes_behind_args & bit(a.0) != 0 && !matches!(f.op(*a.1), Op::Int(_))).for_each(|a| write(*a.1));
                        d.writes_elsewhere |= c.effect.writes_elsewhere;
                    }
                    // WHY: others see this happen, so it's more than a write behind an address that only this was given.
                    Op::Atomic(_, p, ..) | Op::VolatileStore(p, _) => {
                        write(p);
                        d.writes_elsewhere = true;
                    }
                    Op::Fence | Op::Special(..) => d.writes_elsewhere = true,
                    _ => {}
                }
            }
        }
        let whoever_kept_it_may_write_it = d.writes_elsewhere;
        if whoever_kept_it_may_write_it {
            d.writes_behind_args |= d.keeps_args
        }
        d
    }
}
pub fn effects(f: &Func) -> EffectOnMemory {
    let order = f.reachable_in_order();
    Whose::new(f, &order).effects(f, &order)
}
