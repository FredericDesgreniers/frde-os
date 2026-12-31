use crate::*;

const BYTES: i64 = 16;
const MOST_ADDED: i64 = 1 << 28;
const MOST_TO_DO_TWICE: usize = 12;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Goes {
    By(i64),
    Together,
    AllOnesIfSo,
    Collects(usize),
    No,
}
struct Collected {
    param: V,
    how: Option<(Bin, Checked)>,
    adds_little: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Checked {
    No,
    Unsigned,
    Signed,
}
struct LoopInOneWay<'a> {
    f: &'a Func,
    blocks_in_order: Vec<B>,
    goes: Map<V, Goes>,
    name_outside: Map<V, V>,
    each: i64,
    collected: Vec<Collected>,
}
#[derive(Clone, Copy)]
struct EndsLoopIf {
    test: V,
    is: bool,
}
type Place = (V, i32);
#[derive(Clone, Copy, PartialEq)]
struct Touched {
    at: Place,
    size: i64,
    moves: bool,
    writes: bool,
}
struct Plan {
    blocks_in_order: Vec<B>,
    goes: Map<V, Goes>,
    name_outside: Map<V, V>,
    each: i64,
    collected: Vec<Collected>,
    needed: Set<V>,
    tests: Vec<(Cc, V, V, i64)>,
    same_each_time: Vec<EndsLoopIf>,
    not_a_bit_behind: Vec<(Place, Place)>,
    must_not_be_written: Vec<(Place, Touched)>,
    back: Vec<V>,
    rounds: i64,
}
impl Plan {
    fn lanes(&self) -> i64 {
        BYTES / self.each
    }
    fn at_a_time(&self) -> i64 {
        self.lanes() * self.rounds
    }
    fn whole(&self) -> T {
        T::int(self.each as u64)
    }
    fn type_of(&self, f: &Func, v: V) -> T {
        if f.t(v).is_float() { f.t(v).as_many_as_fit() } else { self.whole().as_many_as_fit() }
    }
    fn name(&self, v: V) -> V {
        *self.name_outside.get(&v).unwrap_or(&v)
    }
    fn goes_on(&self, v: V) -> Goes {
        self.goes.get(&self.name(v)).copied().unwrap_or(Goes::By(0))
    }
}

fn extended_from(f: &Func, names: &Map<V, V>, v: V) -> Option<(Conv, V)> {
    match f.op(*names.get(&v).unwrap_or(&v)) {
        Op::Conv(c @ (Conv::ZeroExtend | Conv::SignExtend), x) if f.t(x).size() <= 4 => Some((c, x)),
        _ => None,
    }
}
fn multiplies_halves(f: &Func, names: &Map<V, V>, x: V, y: V) -> Option<Bin> {
    let fits = |v: V, c: Conv| match f.as_int(v) {
        Some(n) => if c == Conv::SignExtend { n == n as i32 as i64 } else { n == n as u32 as i64 },
        None => extended_from(f, names, v).is_some_and(|e| e.0 == c),
    };
    [(Conv::SignExtend, Bin::MulHalvesS), (Conv::ZeroExtend, Bin::MulHalvesU)].into_iter().find(|(c, _)| fits(x, *c) && fits(y, *c)).map(|x| x.1)
}
#[derive(Clone, Copy, PartialEq)]
enum Best {
    Least,
    Most,
}
fn best_of_two(f: &Func, names: &Map<V, V>, select: V) -> Option<(Bin, V, V)> {
    let name = |v: V| *names.get(&v).unwrap_or(&v);
    let Op::Select(c, x, y) = f.op(select) else { return None };
    let Op::Cmp(cc, p, q) = f.op(name(c)) else { return None };
    let (x, y, p, q) = (name(x), name(y), name(p), name(q));
    let takes_the_first_if = if (x, y) == (p, q) { cc } else if (x, y) == (q, p) { cc.swap() } else { return None };
    let how = match takes_the_first_if {
        Cc::LtS | Cc::LeS => (Best::Least, true),
        Cc::LtU | Cc::LeU => (Best::Least, false),
        Cc::GtS | Cc::GeS => (Best::Most, true),
        Cc::GtU | Cc::GeU => (Best::Most, false),
        _ => return None,
    };
    (f.t(x).size() <= 4 && !f.t(x).is_float()).then_some((match how {
        (Best::Least, true) => Bin::LeastS,
        (Best::Least, false) => Bin::LeastU,
        (Best::Most, true) => Bin::MostS,
        (Best::Most, false) => Bin::MostU,
    }, x, y))
}
fn base_and_added(f: &Func, names: &Map<V, V>, mut v: V) -> (V, i64) {
    let mut by = 0i64;
    loop {
        v = *names.get(&v).unwrap_or(&v);
        match f.op(v) {
            Op::Bin(Bin::Add, a, n) if f.as_int(n).is_some() => (v, by) = (a, by.wrapping_add(f.as_int(n).unwrap())),
            _ => return (v, sign(by, f.t(v))),
        }
    }
}
impl LoopInOneWay<'_> {
    fn name(&self, v: V) -> V {
        *self.name_outside.get(&v).unwrap_or(&v)
    }
    fn goes_on(&self, v: V) -> Goes {
        self.goes.get(&self.name(v)).copied().unwrap_or(Goes::By(0))
    }
    fn params_go_on_by_as_much_each_time(&mut self, first: &[V], back: &[V]) -> Option<()> {
        let params = &self.f.blocks[self.blocks_in_order[0] as usize].params;
        for p in params {
            self.goes.insert(*p, Goes::No);
        }
        let from: Vec<(V, i64)> = back.iter().map(|v| base_and_added(self.f, &self.name_outside, *v)).collect();
        let mut more = true;
        while more {
            more = false;
            for (k, p) in params.iter().enumerate() {
                if self.goes[p] != Goes::No || self.f.t(*p).is_float() {
                    continue;
                }
                let (q, by) = from[k];
                let step = if q == *p {
                    by
                } else if let Some(i) = params.iter().position(|x| *x == q) {
                    let Goes::By(step) = self.goes[&q] else { continue };
                    let ((a, m), (b, n)) = (base_and_added(self.f, &Map::default(), first[k]), base_and_added(self.f, &Map::default(), first[i]));
                    let (a, m) = if let Some(c) = self.f.as_int(a) { (NONE, m.wrapping_add(c)) } else { (a, m) };
                    let (b, n) = if let Some(c) = self.f.as_int(b) { (NONE, n.wrapping_add(c)) } else { (b, n) };
                    let begins_a_step_behind = a == b && sign(m.wrapping_add(step), self.f.t(*p)) == sign(n.wrapping_add(by), self.f.t(*p));
                    if !begins_a_step_behind {
                        continue;
                    }
                    step
                } else {
                    continue;
                };
                self.goes.insert(*p, Goes::By(step));
                more = true;
            }
        }
        for p in params {
            if self.goes[p] == Goes::No {
                if self.f.t(*p).is_float() {
                    return None;
                }
                self.goes.insert(*p, Goes::Collects(self.collected.len()));
                self.collected.push(Collected { param: *p, how: None, adds_little: true });
            }
        }
        Some(())
    }
    fn collect(&mut self, k: usize, how: Bin, checked: Checked, x: V) -> Goes {
        let can = match how {
            Bin::Add | Bin::And | Bin::Or | Bin::Xor => true,
            Bin::LeastS | Bin::LeastU | Bin::MostS | Bin::MostU => self.each <= 4,
            _ => false,
        };
        let x_can = matches!(self.goes_on(x), Goes::Together | Goes::By(0));
        let little = self.each == 8 && extended_from(self.f, &self.name_outside, x).is_some_and(|e| checked != Checked::Unsigned || e.0 == Conv::ZeroExtend);
        let c = &mut self.collected[k];
        if !can || !x_can || c.how.is_some_and(|h| h != (how, checked)) {
            return Goes::No;
        }
        c.how = Some((how, checked));
        c.adds_little &= little;
        Goes::Collects(k)
    }
    fn step(&mut self, i: V) -> Goes {
        use Goes::*;
        let (f, t) = (self.f, self.f.t(i));
        let size = t.size() as i64;
        let fits = |t: T| t != T::No && if t.is_float() { t.size() as i64 == self.each } else { t.size() as i64 <= self.each };
        let is_wide = size == self.each;
        let counts = matches!(t, T::I32 | T::I64);
        let goes = |v: V| self.goes_on(v);
        let together = |v: V| matches!(goes(v), Together | By(0)) && fits(f.t(v));
        let both = |x: V, y: V| together(x) && together(y);
        let yes_if = |c: bool| if c { Together } else { No };
        match f.op(i) {
            Op::Bin(b, x, y) if !t.is_float() && matches!((goes(x), goes(y)), (By(_), By(_))) => {
                let by = |n: i64| if counts || n == 0 { By(sign(n, t)) } else { No };
                match (b, goes(x), goes(y), f.as_int(y)) {
                    (Bin::Add, By(a), By(b), _) => by(a.wrapping_add(b)),
                    (Bin::Sub, By(a), By(b), _) => by(a.wrapping_sub(b)),
                    (Bin::Mul, By(a), By(_), Some(n)) => by(a.wrapping_mul(n)),
                    (Bin::Shl, By(a), By(_), Some(n @ 0..32)) => by(a << n),
                    (Bin::Mul | Bin::And | Bin::Or | Bin::Xor | Bin::Shl | Bin::ShrU | Bin::ShrS, By(0), By(0), _) => By(0),
                    _ => No,
                }
            }
            Op::Bin(_, x, y) if goes(x) == By(0) && goes(y) == By(0) => By(0),
            Op::Bin(b, x, y) if matches!((goes(x), goes(y)), (Collects(_), _) | (_, Collects(_))) => {
                let (k, x) = match (goes(x), goes(y)) { (Collects(k), _) => (k, y), (_, Collects(k)) => (k, x), _ => return No };
                self.collect(k, b, Checked::No, x)
            }
            Op::Bin(Bin::And | Bin::Or | Bin::Xor, x, y) if goes(x) == AllOnesIfSo && goes(y) == AllOnesIfSo => AllOnesIfSo,
            Op::Bin(Bin::Xor, x, y) if goes(x) == AllOnesIfSo && f.as_int(y) == Some(1) => AllOnesIfSo,
            Op::Bin(b, x, y) if t.is_float() => yes_if(both(x, y) && matches!(b, Bin::Add | Bin::Sub | Bin::Mul | Bin::DivS | Bin::MinOrSecond | Bin::MaxOrSecond | Bin::And | Bin::Or | Bin::Xor)),
            Op::Bin(b, x, y) => yes_if(both(x, y) && match b {
                Bin::And | Bin::Or | Bin::Xor => true,
                Bin::Add | Bin::Sub => true,
                Bin::Mul if self.each == 8 && is_wide => multiplies_halves(f, &self.name_outside, x, y).is_some(),
                Bin::Mul => self.each != 1 && self.each != 8,
                Bin::Shl | Bin::ShrU => self.each != 1 && f.as_int(y).is_some_and(|n| (0..size * 8).contains(&n)),
                Bin::Rol => self.each != 1 && is_wide && f.as_int(y).is_some_and(|n| (1..size * 8).contains(&n)),
                Bin::ShrS => is_wide && matches!(self.each, 2 | 4) && f.as_int(y).is_some_and(|n| (0..size * 8).contains(&n)),
                _ => false,
            }),
            Op::CheckedBin(b @ (Bin::Add | Bin::Sub), signed, x, y, _) => {
                let checked = if signed { Checked::Signed } else { Checked::Unsigned };
                match (goes(x), goes(y)) {
                    (Collects(k), _) => if b == Bin::Add { self.collect(k, b, checked, y) } else { No },
                    (_, Collects(k)) => if b == Bin::Add { self.collect(k, b, checked, x) } else { No },
                    (By(_), By(_)) => No,
                    _ => yes_if(both(x, y) && is_wide),
                }
            }
            Op::Un(_, x) if goes(x) == By(0) => By(0),
            Op::Un(Un::Neg, x) => yes_if(together(x) && is_wide),
            Op::Un(Un::Not, x) => yes_if(together(x) && is_wide && !t.is_float()),
            Op::Un(Un::Sqrt | Un::Round(_), x) => yes_if(together(x) && is_wide),
            Op::Conv(_, x) if goes(x) == By(0) => By(0),
            Op::Conv(Conv::ZeroExtend, x) => yes_if((goes(x) == AllOnesIfSo || together(x)) && fits(t)),
            Op::Conv(Conv::SignExtend, x) => yes_if(together(x) && is_wide && (self.each != 8 || matches!(f.op(self.name(x)), Op::Load(..)))),
            Op::Conv(Conv::Cut, x) => yes_if(together(x) && fits(t)),
            Op::Conv(Conv::SameBits, x) => yes_if(together(x) && is_wide && f.t(x).size() == t.size()),
            Op::Cmp(_, x, y) if goes(x) == By(0) && goes(y) == By(0) => By(0),
            Op::Cmp(c, x, y) if !f.t(x).is_float() && both(x, y) => {
                let is_wide = f.t(x).size() as i64 == self.each;
                let can = match c {
                    Cc::Eq | Cc::Ne => true,
                    Cc::LtU | Cc::LeU | Cc::GtU | Cc::GeU => !is_wide || self.each != 8,
                    _ => is_wide && self.each != 8,
                };
                if can { AllOnesIfSo } else { No }
            }
            Op::Select(c, x, y) => {
                if let Some((how, x, y)) = best_of_two(f, &self.name_outside, i) {
                    match (goes(x), goes(y)) {
                        (Collects(k), _) => return self.collect(k, how, Checked::No, y),
                        (_, Collects(k)) => return self.collect(k, how, Checked::No, x),
                        _ => {}
                    }
                }
                match (goes(c), goes(x), goes(y)) {
                    (By(0), By(0), By(0)) => By(0),
                    (AllOnesIfSo, Collects(a), Collects(b)) if a == b => Collects(a),
                    (AllOnesIfSo, ..) => yes_if(both(x, y)),
                    _ => No,
                }
            }
            Op::Load(p, _) if fits(t) => match goes(p) {
                By(n) => yes_if(n == 0 || n == size),
                _ => No,
            },
            _ => No,
        }
    }
    fn plan(mut self, first: &[V], back: &[V]) -> Option<Plan> {
        self.params_go_on_by_as_much_each_time(first, back)?;
        let written: Vec<T> = self.blocks_in_order.iter().flat_map(|b| &self.f.blocks[*b as usize].all).filter_map(|i| if let Op::Store(_, _, v) = self.f.op(*i) { Some(self.f.t(v)) } else { None }).collect();
        let size = written.first().map_or_else(|| self.collected.first().map(|c| self.f.t(c.param)), |t| Some(*t))?.size();
        if written.iter().any(|t| t.size() != size) || self.collected.iter().any(|c| self.f.t(c.param).size() != size) || !self.collected.is_empty() && size < 4 {
            return None;
        }
        self.each = size as i64;
        let (mut all, mut asked) = (vec![], vec![]);
        for (k, b) in self.blocks_in_order.clone().iter().enumerate() {
            let f = self.f;
            let x = &f.blocks[*b as usize];
            for i in &x.all {
                all.push(*i);
                match f.op(*i) {
                    Op::Note(..) | Op::SlotDone(_) | Op::StopIf(_, CANNOT_FAIL, _) => {}
                    Op::StopIf(c, ..) => asked.push(EndsLoopIf { test: c, is: true }),
                    Op::StopUnlessLess(..) => asked.push(EndsLoopIf { test: *i, is: false }),
                    Op::Store(p, _, v) if self.goes_on(p) == Goes::By(self.each) && matches!(self.goes_on(v), Goes::Together | Goes::By(0)) => {}
                    op if op.can_go_if_unused() || matches!(op, Op::CheckedBin(..)) => {
                        let how = self.step(*i);
                        if how == Goes::No && !op.can_go_if_unused() {
                            return None;
                        }
                        self.goes.insert(*i, how);
                    }
                    _ => return None,
                }
            }
            if let End::If(c, a, _) = &x.end {
                let next = self.blocks_in_order.get(k + 1).unwrap_or(&self.blocks_in_order[0]);
                asked.push(EndsLoopIf { test: *c, is: a.b != *next });
            }
        }
        let head = self.f.blocks[self.blocks_in_order[0] as usize].params.clone();
        let mut needed: Set<V> = Set::default();
        for (p, b) in head.iter().zip(back) {
            if let Goes::Collects(k) = self.goes[p] {
                if self.goes_on(*b) != Goes::Collects(k) {
                    return None;
                }
                needed.insert(self.name(*b));
            }
        }
        for i in all.iter().rev() {
            let op = self.f.op(*i);
            if needed.contains(i) || matches!(op, Op::Store(..) | Op::CheckedBin(..)) {
                needed.insert(*i);
                if let (Some((_, x, y)), Goes::Collects(_)) = (best_of_two(self.f, &self.name_outside, *i), self.goes_on(*i)) {
                    needed.extend([x, y]);
                    continue;
                }
                self.f.uses(*i, &mut |v| { needed.insert(self.name(v)); });
            }
        }
        let mut touched: Vec<Touched> = vec![];
        let (mut wrote, mut goes_together) = (false, false);
        // WHY: All that is read is read before anything is checked, and what comes after a failed check may not be there.
        let mut checked = false;
        for i in all.iter().filter(|i| needed.contains(i)) {
            let how = self.goes_on(*i);
            match self.f.op(*i) {
                Op::CheckedBin(..) => checked = true,
                Op::Load(..) if checked => return None,
                _ => {}
            }
            let (at, t, writes) = match self.f.op(*i) {
                Op::Load(p, o) if how == Goes::Together => ((p, o), self.f.t(*i), false),
                Op::Store(p, o, v) => ((p, o), self.f.t(v), true),
                Op::CheckedBin(..) if how == Goes::Together && wrote => return None,
                _ => continue,
            };
            wrote |= writes;
            let new = Touched { at, size: t.size() as i64, moves: self.goes_on(at.0) != Goes::By(0), writes };
            goes_together |= new.moves;
            touched.push(new);
        }
        if !goes_together || wrote && self.collected.iter().any(|c| !matches!(c.how, None | Some((_, Checked::No)))) {
            return None;
        }
        let (mut tests, mut same_each_time) = (vec![], vec![]);
        for EndsLoopIf { test, is } in asked {
            let c = self.name(test);
            let (cc, x, y) = match self.f.op(c) {
                Op::StopUnlessLess(x, y, _) => (Cc::GeU, x, y),
                _ if self.goes_on(c) == Goes::By(0) => {
                    same_each_time.push(EndsLoopIf { test: c, is });
                    continue;
                }
                Op::Cmp(cc, x, y) if matches!(self.f.t(x), T::I32 | T::I64) => (if is { cc } else { cc.not() }, x, y),
                _ => return None,
            };
            let (cc, x, y, by) = match (self.goes_on(x), self.goes_on(y)) {
                (Goes::By(by), Goes::By(0)) => (cc, x, y, by),
                (Goes::By(0), Goes::By(by)) => (cc.swap(), y, x, by),
                _ => return None,
            };
            let ends_for_sure = match cc {
                Cc::Eq => by != 0,
                Cc::GeU | Cc::GtU | Cc::GeS | Cc::GtS => by > 0,
                Cc::LeU | Cc::LtU | Cc::LeS | Cc::LtS => by < 0,
                Cc::Ne => false,
            };
            if !ends_for_sure || !by.unsigned_abs().is_power_of_two() {
                return None;
            }
            tests.push((cc, x, y, by));
        }
        if tests.is_empty() || tests.len() > 4 {
            return None;
        }
        let start = |(p, o): Place| {
            let (v, n) = base_and_added(self.f, &self.name_outside, p);
            let (v, m) = head.iter().position(|q| *q == v).map_or((v, 0), |k| base_and_added(self.f, &Map::default(), first[k]));
            (v, n.wrapping_add(m).wrapping_add(o as i64))
        };
        // WHY: What is done first is done for the next few times too, before what comes after it is done once.
        let (mut not_a_bit_behind, mut must_not_be_written) = (vec![], vec![]);
        for (k, x) in touched.iter().enumerate() {
            for y in touched[k + 1..].iter().filter(|y| x.writes || y.writes) {
                if x.moves && y.moves && x.size == y.size {
                    let ((a, m), (b, n)) = (start(x.at), start(y.at));
                    if a != b {
                        if !not_a_bit_behind.contains(&(x.at, y.at)) {
                            not_a_bit_behind.push((x.at, y.at));
                        }
                    } else if (1..BYTES).contains(&n.wrapping_sub(m)) {
                        return None;
                    }
                } else {
                    let new = if x.writes { (x.at, *y) } else { (y.at, *x) };
                    if !must_not_be_written.contains(&new) {
                        must_not_be_written.push(new);
                    }
                }
            }
        }
        let may_leave_in_the_middle = all.iter().any(|i| matches!(self.f.op(*i), Op::CheckedBin(..)) && self.goes_on(*i) == Goes::Together);
        let is_short = needed.iter().filter(|v| self.goes_on(**v) != Goes::By(0)).count() <= MOST_TO_DO_TWICE;
        let rounds = if self.each >= 4 && is_short && !may_leave_in_the_middle { 2 } else { 1 };
        let LoopInOneWay { blocks_in_order, goes, name_outside, each, collected, .. } = self;
        (not_a_bit_behind.len() + must_not_be_written.len() <= 8).then_some(Plan { blocks_in_order, goes, name_outside, each, collected, needed, tests, same_each_time, not_a_bit_behind, must_not_be_written, back: back.to_vec(), rounds })
    }
}

struct AtEndOf<'a> {
    f: &'a mut Func,
    b: B,
}
impl AtEndOf<'_> {
    fn op(&mut self, op: Op, t: T) -> V {
        let v = self.f.add(op, t);
        self.f.blocks[self.b as usize].all.push(v);
        v
    }
    fn bin(&mut self, b: Bin, x: V, y: V) -> V {
        self.op(Op::Bin(b, x, y), self.f.t(x))
    }
    fn with(&mut self, b: Bin, x: V, n: i64) -> V {
        let y = self.f.int(self.f.t(x), n);
        self.bin(b, x, y)
    }
    fn is(&mut self, c: Cc, x: V, y: V) -> V {
        self.op(Op::Cmp(c, x, y), T::I8)
    }
    fn first_time(&mut self, p: &Plan, had: &mut Map<V, V>, v: V) -> V {
        let v = *p.name_outside.get(&v).unwrap_or(&v);
        if let Some(n) = had.get(&v) {
            return *n;
        }
        if !p.goes.contains_key(&v) {
            return v;
        }
        let Ins { mut op, t, .. } = self.f.all[v as usize];
        each_use(&mut op, &mut [], &mut [], &mut |u| *u = self.first_time(p, had, *u));
        let n = self.op(op, t);
        had.insert(v, n);
        n
    }
}
fn block(f: &mut Func) -> B {
    f.blocks.push(Block { params: vec![], all: vec![], end: End::Never, cold: false });
    f.blocks.len() as B - 1
}
fn is_signed(checked: Checked) -> bool {
    checked == Checked::Signed
}
struct Body<'a> {
    e: AtEndOf<'a>,
    p: &'a Plan,
    ready: B,
    turn: B,
    had: Map<V, V>,
    now: Map<V, V>,
    same_in_all: Map<V, V>,
    round: i64,
    as_loaded: Map<V, V>,
    steps: Vec<(i64, V)>,
    at: Map<V, V>,
    outside_range: Vec<V>,
    too_big: V,
}
impl Body<'_> {
    fn before_it<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let b = std::mem::replace(&mut self.e.b, self.ready);
        let r = f(self);
        self.e.b = b;
        r
    }
    fn outside(&mut self, v: V) -> V {
        self.before_it(|s| s.e.first_time(s.p, &mut s.had, v))
    }
    fn in_each(&mut self, one: V) -> V {
        let t = self.p.type_of(self.e.f, one);
        self.before_it(|s| {
            let one = if s.e.f.t(one).size() < s.p.each as u64 { s.e.op(Op::Conv(Conv::ZeroExtend, one), s.p.whole()) } else { one };
            s.e.op(Op::Conv(Conv::InEach, one), t)
        })
    }
    fn number(&mut self, n: i64) -> V {
        let one = self.e.f.int(self.p.whole(), n);
        self.in_each(one)
    }
    fn not(&mut self, x: V) -> V {
        let ones = self.number(-1);
        self.e.bin(Bin::Xor, x, ones)
    }
    fn shift(&mut self, b: Bin, x: V, by: i64) -> V {
        if by == 0 {
            return x;
        }
        let n = self.e.f.int(T::I32, by);
        self.e.bin(b, x, n)
    }
    fn many(&mut self, v: V) -> V {
        let v = self.p.name(v);
        if let Some(n) = self.now.get(&v) {
            return *n;
        }
        let n = match self.as_loaded.get(&v) {
            Some(loaded) => self.e.op(Op::Conv(Conv::ZeroExtend, *loaded), self.p.whole().as_many_as_fit()),
            None => {
                if let Some(n) = self.same_in_all.get(&v) {
                    return *n;
                }
                let one = self.outside(v);
                let n = self.in_each(one);
                self.same_in_all.insert(v, n);
                return n;
            }
        };
        self.now.insert(v, n);
        n
    }
    fn cut_to(&mut self, x: V, size: i64) -> V {
        if size == self.p.each {
            return x;
        }
        let low = self.number((1i64 << (size * 8)) - 1);
        self.e.bin(Bin::And, x, low)
    }
    fn first_if(&mut self, so: V, x: V, y: V) -> V {
        let differs = self.e.bin(Bin::Xor, x, y);
        let differs = self.e.bin(Bin::And, differs, so);
        self.e.bin(Bin::Xor, y, differs)
    }
    fn place(&mut self, q: V, size: i64) -> V {
        let q = self.p.name(q);
        if let Some(v) = self.at.get(&q) {
            return *v;
        }
        let from = self.outside(q);
        let j = self.steps.iter().find(|s| s.0 == size).unwrap().1;
        let v = self.e.bin(Bin::Add, from, j);
        self.at.insert(q, v);
        v
    }
    fn load(&mut self, i: V, q: V, o: i32) -> V {
        let (t, p) = (self.e.f.t(i), self.p);
        let size = t.size() as i64;
        if p.goes_on(q) == Goes::By(0) {
            let from = self.outside(q);
            if self.round > 0 {
                return self.same_in_all[&i];
            }
            let one = self.before_it(|s| s.e.op(Op::Load(from, o), t));
            let n = self.in_each(one);
            self.same_in_all.insert(i, n);
            return n;
        }
        let at = self.place(q, size);
        let o = o + (self.round * p.lanes() * size) as i32;
        if size == p.each {
            return self.e.op(Op::Load(at, o), t.as_many_as_fit());
        }
        let together = match size * p.lanes() {
            2 => T::I16,
            4 => T::F32,
            _ => T::F64,
        };
        self.e.op(Op::Load(at, o), together)
    }
    fn compare(&mut self, c: Cc, x: V, y: V) -> V {
        let is_wide = self.e.f.t(x).size() as i64 == self.p.each;
        let (x, y) = (self.many(x), self.many(y));
        match c {
            Cc::Eq => self.e.bin(Bin::AllOnesIfSame, x, y),
            Cc::GtU | Cc::LtU if self.p.each == 8 => {
                let d = if c == Cc::GtU { self.e.bin(Bin::Sub, y, x) } else { self.e.bin(Bin::Sub, x, y) };
                let (one_if_so, none) = (self.shift(Bin::ShrU, d, 63), self.number(0));
                self.e.bin(Bin::Sub, none, one_if_so)
            }
            Cc::GtU | Cc::GtS if c == Cc::GtS || !is_wide => self.e.bin(Bin::AllOnesIfMoreS, x, y),
            Cc::LtU | Cc::LtS if c == Cc::LtS || !is_wide => self.e.bin(Bin::AllOnesIfMoreS, y, x),
            Cc::GeU if is_wide => {
                let most = self.e.bin(Bin::MostU, x, y);
                self.e.bin(Bin::AllOnesIfSame, most, x)
            }
            Cc::LeU if is_wide => {
                let least = self.e.bin(Bin::LeastU, x, y);
                self.e.bin(Bin::AllOnesIfSame, least, x)
            }
            _ => unreachable!("this is asked the other way around"),
        }
    }
    fn stop_if_it_does_not_fit(&mut self, b: Bin, signed: bool, x: V, y: V, new: V) {
        let first_bit_says_so = if signed {
            let (p, q) = if b == Bin::Add { (self.e.bin(Bin::Xor, new, x), self.e.bin(Bin::Xor, new, y)) } else { (self.e.bin(Bin::Xor, x, y), self.e.bin(Bin::Xor, x, new)) };
            self.e.bin(Bin::And, p, q)
        } else if self.p.each != 8 {
            let best = if b == Bin::Add { self.e.bin(Bin::MostU, new, x) } else { self.e.bin(Bin::MostU, x, y) };
            let differs = self.e.bin(Bin::Xor, best, if b == Bin::Add { new } else { x });
            self.outside_range.push(differs);
            return;
        } else {
            let (x, new) = if b == Bin::Add { (x, self.not(new)) } else { (self.not(x), new) };
            let (both, one) = (self.e.bin(Bin::And, x, y), self.e.bin(Bin::Or, x, y));
            let one = self.e.bin(Bin::And, one, new);
            self.e.bin(Bin::Or, both, one)
        };
        let first_bits = self.number(sign(1 << (self.p.each * 8 - 1), self.p.whole()));
        let bad = self.e.bin(Bin::And, first_bit_says_so, first_bits);
        self.outside_range.push(bad);
    }
    fn collect(&mut self, how: Bin, checked: Checked, x: V, y: V, adds_little: bool) -> V {
        let (x, y) = (self.many(x), self.many(y));
        let new = self.e.bin(how, x, y);
        if checked != Checked::No && !adds_little {
            let seen = if is_signed(checked) {
                let far = self.number(1 << (self.p.bits_that_add_up() - 1));
                self.e.bin(Bin::Add, new, far)
            } else {
                self.e.bin(Bin::Or, x, y)
            };
            self.too_big = self.e.bin(Bin::Or, self.too_big, seen);
            if !is_signed(checked) {
                self.too_big = self.e.bin(Bin::Or, self.too_big, new);
            }
        }
        new
    }
    fn go(&mut self, i: V) {
        let (p, t, op) = (self.p, self.e.f.t(i), self.e.f.op(i));
        let size = t.size() as i64;
        let new = match (op, p.goes_on(i)) {
            (Op::Store(q, o, v), _) => {
                let (at, v) = (self.place(q, p.each), self.many(v));
                self.e.op(Op::Store(at, o + (self.round * BYTES) as i32, v), T::No);
                return;
            }
            (_, Goes::By(_) | Goes::No) => return,
            (Op::Select(..), Goes::Collects(_)) if best_of_two(self.e.f, &p.name_outside, i).is_some() => {
                let (how, x, y) = best_of_two(self.e.f, &p.name_outside, i).unwrap();
                self.collect(how, Checked::No, x, y, true)
            }
            (Op::Bin(b, x, y), Goes::Collects(k)) => self.collect(b, Checked::No, x, y, p.collected[k].adds_little),
            (Op::CheckedBin(b, signed, x, y, _), Goes::Collects(k)) => self.collect(b, if signed { Checked::Signed } else { Checked::Unsigned }, x, y, p.collected[k].adds_little),
            (Op::CheckedBin(b, signed, x, y, _), _) => {
                let (x, y) = (self.many(x), self.many(y));
                let new = self.e.bin(b, x, y);
                self.stop_if_it_does_not_fit(b, signed, x, y, new);
                new
            }
            (Op::Bin(Bin::Xor, x, one), Goes::AllOnesIfSo) if self.e.f.as_int(one) == Some(1) => {
                let x = self.many(x);
                self.not(x)
            }
            (Op::Bin(b @ (Bin::Shl | Bin::ShrU | Bin::ShrS), x, n), _) => {
                let (x, n) = (self.many(x), self.e.f.as_int(n).unwrap());
                let new = self.shift(b, x, n);
                if b == Bin::Shl { self.cut_to(new, size) } else { new }
            }
            (Op::Bin(Bin::Rol, x, n), _) => {
                let (x, n) = (self.many(x), self.e.f.as_int(n).unwrap());
                let (up, down) = (self.shift(Bin::Shl, x, n), self.shift(Bin::ShrU, x, size * 8 - n));
                self.e.bin(Bin::Or, up, down)
            }
            (Op::Bin(b, x, y), _) => {
                let how = if b == Bin::Mul && p.each == 8 && !t.is_float() { multiplies_halves(self.e.f, &p.name_outside, x, y).unwrap() } else { b };
                let (x, y) = (self.many(x), self.many(y));
                let new = self.e.bin(how, x, y);
                if matches!(b, Bin::Add | Bin::Sub | Bin::Mul) && !t.is_float() { self.cut_to(new, size) } else { new }
            }
            (Op::Un(Un::Not, x), _) => {
                let x = self.many(x);
                self.not(x)
            }
            (Op::Un(Un::Neg, x), _) if !t.is_float() => {
                let (none, x) = (self.number(0), self.many(x));
                self.e.bin(Bin::Sub, none, x)
            }
            (Op::Un(u, x), _) => {
                let x = self.many(x);
                self.e.op(Op::Un(u, x), t.as_many_as_fit())
            }
            (Op::Conv(Conv::ZeroExtend, x), _) => {
                let new = self.many(x);
                if p.goes_on(x) == Goes::AllOnesIfSo {
                    let one = self.number(1);
                    self.e.bin(Bin::And, new, one)
                } else {
                    new
                }
            }
            (Op::Conv(Conv::SignExtend, x), _) => match self.as_loaded.get(&p.name(x)) {
                Some(loaded) => self.e.op(Op::Conv(Conv::SignExtend, *loaded), p.whole().as_many_as_fit()),
                None => {
                    let (new, by) = (self.many(x), (p.each - self.e.f.t(x).size() as i64) * 8);
                    let up = self.shift(Bin::Shl, new, by);
                    self.shift(Bin::ShrS, up, by)
                }
            },
            (Op::Conv(Conv::Cut, x), _) => {
                let new = self.many(x);
                self.cut_to(new, size)
            }
            (Op::Conv(Conv::SameBits, x), _) => {
                let new = self.many(x);
                self.e.op(Op::Conv(Conv::SameBits, new), t.as_many_as_fit())
            }
            (Op::Cmp(c, x, y), _) => {
                let is_wide = self.e.f.t(x).size() as i64 == p.each;
                let direct = match c {
                    Cc::Eq | Cc::GtS | Cc::LtS => true,
                    Cc::Ne | Cc::GeS | Cc::LeS => false,
                    Cc::GtU | Cc::LtU => !is_wide,
                    Cc::GeU | Cc::LeU => is_wide,
                };
                if direct {
                    self.compare(c, x, y)
                } else {
                    let so = self.compare(c.not(), x, y);
                    self.not(so)
                }
            }
            (Op::Select(c, x, y), _) => {
                let (c, x, y) = (self.many(c), self.many(x), self.many(y));
                self.first_if(c, x, y)
            }
            (Op::Load(q, o), _) => {
                let new = self.load(i, q, o);
                if self.e.f.t(new) != p.type_of(self.e.f, i) {
                    self.as_loaded.insert(i, new);
                    return;
                }
                new
            }
            (op, how) => unreachable!("{op:?} goes {how:?}"),
        };
        self.now.insert(i, new);
    }
}
impl Plan {
    fn bits_that_add_up(&self) -> i64 {
        self.each * 8 - 1 - self.lanes().trailing_zeros() as i64
    }
}
// WHY: The loop itself stays as it is and does what is left, so however it ends, it ends as before, and what comes after it
// still gets everything from there.
fn put_many_at_a_time_before_it(f: &mut Func, p: &Plan, from: B) {
    let head = p.blocks_in_order[0];
    let [look, ready, turn, rest] = [(); 4].map(|_| block(f));
    f.blocks[from as usize].end.targets_mut().filter(|t| t.b == head).for_each(|t| t.b = look);
    let params = f.blocks[head as usize].params.clone();
    let mut had: Map<V, V> = Map::default();
    let mut first = vec![];
    for (i, v) in params.iter().enumerate() {
        let n = f.add(Op::Param(i as u32), f.t(*v));
        first.push(n);
        had.insert(*v, n);
    }
    f.blocks[look as usize].params = first.clone();

    let mut e = AtEndOf { f, b: look };
    let mut times_for_sure = NONE;
    let mut at_most = |e: &mut AtEndOf, n: V| {
        times_for_sure = if times_for_sure == NONE { n } else {
            let c = e.is(Cc::LtU, n, times_for_sure);
            e.op(Op::Select(c, n, times_for_sure), T::I64)
        }
    };
    for (cc, x, y, by) in &p.tests {
        let (x, y) = (e.first_time(p, &mut had, *x), e.first_time(p, &mut had, *y));
        let t = e.f.t(x);
        let mut n = if *by > 0 { e.bin(Bin::Sub, y, x) } else { e.bin(Bin::Sub, x, y) };
        if *cc != Cc::Eq {
            let is_past_already = match cc { Cc::GtU => Cc::GeU, Cc::GtS => Cc::GeS, Cc::LtU => Cc::LeU, Cc::LtS => Cc::LeS, c => *c };
            let (c, none) = (e.is(is_past_already, x, y), e.f.int(t, 0));
            n = e.op(Op::Select(c, none, n), t);
        }
        if *by != 1 && *by != -1 {
            n = e.with(Bin::ShrU, n, by.unsigned_abs().trailing_zeros() as i64);
        }
        if t == T::I32 {
            n = e.op(Op::Conv(Conv::ZeroExtend, n), T::I64);
        }
        at_most(&mut e, n);
    }
    let few = e.f.int(T::I64, 8.max(2 * p.at_a_time()));
    let mut ok = e.is(Cc::GeU, times_for_sure, few);
    for EndsLoopIf { test, is } in &p.same_each_time {
        let c = e.first_time(p, &mut had, *test);
        let none = e.f.int(T::I8, 0);
        let c = e.is(if *is { Cc::Eq } else { Cc::Ne }, c, none);
        ok = e.bin(Bin::And, ok, c);
    }
    let mut and_if = |e: &mut AtEndOf, c: V| ok = e.bin(Bin::And, ok, c);
    let too_far = 1i64 << (p.each * 8 - 2);
    for c in &p.collected {
        let start = had[&c.param];
        let t = e.f.t(start);
        match c.how {
            Some((_, Checked::Unsigned)) => {
                let none = e.f.int(t, 0);
                let c = e.is(Cc::GeS, start, none);
                and_if(&mut e, c);
            }
            Some((_, Checked::Signed)) => {
                let (moved, most) = (e.with(Bin::Add, start, too_far), e.f.int(t, sign(too_far << 1, t)));
                let c = e.is(Cc::LtU, moved, most);
                and_if(&mut e, c);
            }
            _ => continue,
        }
        if c.adds_little {
            let most = e.f.int(T::I64, MOST_ADDED);
            let c = e.is(Cc::LtU, times_for_sure, most);
            and_if(&mut e, c);
        }
    }
    let from_first_to = |e: &mut AtEndOf, had: &mut Map<V, V>, a: Place, b: Place, more: i64| {
        let [x, y] = [a, b].map(|x| e.first_time(p, had, x.0));
        let d = e.bin(Bin::Sub, y, x);
        e.with(Bin::Add, d, b.1 as i64 - a.1 as i64 + more)
    };
    for (a, b) in &p.not_a_bit_behind {
        let d = from_first_to(&mut e, &mut had, *a, *b, -1);
        let most = e.f.int(T::I64, BYTES - 1);
        let c = e.is(Cc::GeU, d, most);
        and_if(&mut e, c);
    }
    let times = e.with(Bin::And, times_for_sure, -p.at_a_time());
    let bytes_of = |e: &mut AtEndOf, size: i64| if size == 1 { times } else { e.with(Bin::Shl, times, size.trailing_zeros() as i64) };
    for (a, b) in &p.must_not_be_written {
        let written = bytes_of(&mut e, p.each);
        let read = if b.moves { bytes_of(&mut e, b.size) } else { e.f.int(T::I64, b.size) };
        let read = e.with(Bin::Add, read, -1);
        let d = from_first_to(&mut e, &mut had, *a, b.at, 0);
        let d = e.bin(Bin::Add, d, read);
        let all = e.bin(Bin::Add, written, read);
        let not_even_in_part = e.is(Cc::GeU, d, all);
        and_if(&mut e, not_even_in_part);
    }

    let all: Vec<V> = p.blocks_in_order.iter().flat_map(|b| e.f.blocks[*b as usize].all.clone()).filter(|i| p.needed.contains(i)).collect();
    let mut sizes: Vec<i64> = vec![];
    for i in &all {
        let (q, size) = match e.f.op(*i) {
            Op::Load(q, _) if p.goes_on(*i) == Goes::Together => (q, e.f.t(*i).size() as i64),
            Op::Store(q, ..) => (q, p.each),
            _ => continue,
        };
        if p.goes_on(q) != Goes::By(0) && !sizes.contains(&size) {
            sizes.push(size);
        }
    }
    let until = bytes_of(&mut e, sizes[0]);
    e.f.blocks[look as usize].end = End::If(ok, To::new(ready), To { b: head, args: first.clone() });

    e.b = ready;
    let many = p.whole().as_many_as_fit();
    let none = e.f.int(T::I64, 0);
    let mut now: Map<V, V> = Map::default();
    let (mut starts, mut of_turn) = (vec![], vec![]);
    let mut starts_with = |e: &mut AtEndOf, v: V| {
        starts.push(v);
        let n = e.f.add(Op::Param(of_turn.len() as u32), e.f.t(v));
        of_turn.push(n);
        n
    };
    let steps: Vec<(i64, V)> = sizes.iter().map(|s| (*s, starts_with(&mut e, none))).collect();
    let mut zeros = NONE;
    for c in &p.collected {
        let one = match c.how.map(|h| h.0) {
            Some(Bin::And) => e.f.int(p.whole(), -1),
            Some(Bin::Add | Bin::Or | Bin::Xor) | None => e.f.int(p.whole(), 0),
            _ => had[&c.param],
        };
        let v = e.op(Op::Conv(Conv::InEach, one), many);
        now.insert(c.param, starts_with(&mut e, v));
        zeros = e.f.int(p.whole(), 0);
    }
    let watches = p.collected.iter().any(|c| c.how.is_some_and(|h| h.1 != Checked::No) && !c.adds_little);
    let too_big = if watches {
        let v = e.op(Op::Conv(Conv::InEach, zeros), many);
        starts_with(&mut e, v)
    } else {
        NONE
    };
    e.f.blocks[turn as usize].params = of_turn.clone();
    e.b = turn;
    let mut x = Body { e, p, ready, turn, had, now, same_in_all: Map::default(), round: 0, as_loaded: Map::default(), steps, at: Map::default(), outside_range: vec![], too_big };
    let leave = |x: &mut Body| {
        let Some(bad) = x.outside_range.pop() else { return };
        let bad = std::mem::take(&mut x.outside_range).into_iter().fold(bad, |a, b| x.e.bin(Bin::Or, a, b));
        let none = x.e.f.int(many, 0);
        let c = x.e.is(Cc::Ne, bad, none);
        let go = block(x.e.f);
        x.e.f.blocks[x.turn as usize].end = End::If(c, To { b: rest, args: of_turn.clone() }, To::new(go));
        (x.turn, x.e.b) = (go, go);
    };
    let back = x.e.f.blocks[head as usize].params.clone();
    let of_back: Map<V, V> = p.back.iter().zip(&back).map(|(b, p)| (*p, *b)).collect();
    loop {
        for i in &all {
            if matches!(x.e.f.op(*i), Op::Store(..)) {
                leave(&mut x);
            }
            x.go(*i);
        }
        if x.round + 1 == p.rounds {
            break;
        }
        x.round += 1;
        let so_far: Vec<(V, V)> = p.collected.iter().map(|c| (c.param, x.many(of_back[&c.param]))).collect();
        x.now = so_far.into_iter().collect();
        x.as_loaded = Map::default();
    }
    leave(&mut x);
    let mut again: Vec<V> = vec![];
    for (size, j) in x.steps.clone() {
        again.push(x.e.with(Bin::Add, j, size * p.at_a_time()));
    }
    for c in &p.collected {
        again.push(x.many(of_back[&c.param]));
    }
    if watches {
        again.push(x.too_big);
    }
    let c = x.e.is(Cc::Ne, again[0], until);
    x.e.f.blocks[x.turn as usize].end = End::If(c, To { b: turn, args: again.clone() }, To { b: rest, args: again });
    x.e.f.blocks[ready as usize].end = End::Goto(To { b: turn, args: starts });

    let Body { mut e, mut had, .. } = x;
    e.b = rest;
    let at_rest: Vec<V> = of_turn.iter().enumerate().map(|(i, v)| e.f.add(Op::Param(i as u32), e.f.t(*v))).collect();
    e.f.blocks[rest as usize].params = at_rest.clone();
    if watches {
        let bits = p.bits_that_add_up();
        let too_big = e.f.int(T::I32, bits);
        let seen = e.bin(Bin::ShrU, at_rest[at_rest.len() - 1], too_big);
        let none = e.f.int(many, 0);
        let c = e.is(Cc::Ne, seen, none);
        let fits = block(e.f);
        e.f.blocks[rest as usize].end = End::If(c, To { b: head, args: first.clone() }, To::new(fits));
        e.b = fits;
    }
    let times = if sizes[0] == 1 { at_rest[0] } else { e.with(Bin::ShrU, at_rest[0], sizes[0].trailing_zeros() as i64) };
    let mut args = vec![];
    for (v, from) in params.iter().zip(first) {
        let by = match p.goes[v] {
            Goes::By(by) => by,
            Goes::Collects(k) => {
                let how = p.collected[k].how;
                args.push(match how {
                    None => from,
                    Some((how, _)) => put_together(&mut e, how, from, at_rest[sizes.len() + k], p),
                });
                continue;
            }
            _ => unreachable!(),
        };
        let t = e.f.t(*v);
        let n = if by == 0 || t == T::I64 { times } else { e.op(Op::Conv(Conv::Cut, times), t) };
        args.push(match by {
            0 => from,
            1 => e.bin(Bin::Add, from, n),
            -1 => e.bin(Bin::Sub, from, n),
            _ => {
                let n = if by > 0 && by & (by - 1) == 0 { e.with(Bin::Shl, n, by.trailing_zeros() as i64) } else { e.with(Bin::Mul, n, by) };
                e.bin(Bin::Add, from, n)
            }
        });
    }
    let last = e.b;
    e.f.blocks[last as usize].end = End::Goto(To { b: head, args });
    had.clear();
}
fn put_together(e: &mut AtEndOf, how: Bin, from: V, many: V, p: &Plan) -> V {
    let room = e.f.slot(BYTES as u64, BYTES as u64);
    let at = e.f.add(Op::Slot(room, 0), T::I64);
    e.op(Op::Store(at, 0, many), T::No);
    (0..p.lanes()).fold(from, |all, k| {
        let one = e.op(Op::Load(at, (k * p.each) as i32), p.whole());
        let better = match how {
            Bin::LeastU => Cc::LtU,
            Bin::LeastS => Cc::LtS,
            Bin::MostU => Cc::GtU,
            Bin::MostS => Cc::GtS,
            _ => return e.bin(how, all, one),
        };
        let c = e.is(better, one, all);
        e.op(Op::Select(c, one, all), p.whole())
    })
}

// WHY: it comes last, as nothing else here knows of many numbers at once.
pub fn many_at_a_time(f: &mut Func) {
    let over = Dominators::new(f);
    let all = loops_inner_first(f, &over);
    for l in &all {
        let within = |b: B| l.inside.get(b as usize) == Some(&true);
        let has_one_in_it = all.iter().any(|o| o.head != l.head && within(o.head));
        if l.head == 0 || f.blocks[l.head as usize].cold || has_one_in_it {
            continue;
        }
        let mut blocks_in_order = vec![l.head];
        let mut name_outside: Map<V, V> = Map::default();
        let mut back = None;
        loop {
            let mut to = match &f.blocks[blocks_in_order[blocks_in_order.len() - 1] as usize].end {
                End::Goto(t) => vec![t],
                End::If(_, a, b) => vec![a, b],
                _ => vec![],
            };
            let is_left_to_the_old_loop = |t: &To| !within(t.b) || f.blocks[t.b as usize].cold;
            to.retain(|t| !is_left_to_the_old_loop(t));
            let ([to], true) = (&to[..], blocks_in_order.len() <= 8) else { break };
            if to.b == l.head {
                back = Some(to.args.clone());
                break;
            }
            for (p, a) in f.blocks[to.b as usize].params.iter().zip(&to.args) {
                let a = *name_outside.get(a).unwrap_or(a);
                name_outside.insert(*p, a);
            }
            blocks_in_order.push(to.b);
        }
        let Some(back) = back else { continue };
        let from_what_is_not_rare: Vec<B> = over.before[l.head as usize].iter().copied().filter(|b| !within(*b) && !f.blocks[*b as usize].cold).collect();
        let [from] = from_what_is_not_rare[..] else { continue };
        let Some(first) = f.blocks[from as usize].end.targets().find(|t| t.b == l.head) else { continue };
        let row = LoopInOneWay { f, blocks_in_order, goes: Map::default(), name_outside, each: 0, collected: vec![] };
        if let Some(p) = row.plan(&first.args, &back) {
            put_many_at_a_time_before_it(f, &p, from);
            trace("many at a time", f);
        }
    }
}
