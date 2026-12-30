use crate::*;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Goes {
    By(i64),
    FourTogether,
    No,
}
struct LoopInOneWay<'a> {
    f: &'a Func,
    blocks_in_order: Vec<B>,
    goes: Map<V, Goes>,
    name_outside: Map<V, V>,
}
#[derive(Clone, Copy)]
struct EndsLoopIf {
    test: V,
    is: bool,
}
type Place = (V, i32);
struct Plan {
    blocks_in_order: Vec<B>,
    goes: Map<V, Goes>,
    name_outside: Map<V, V>,
    tests: Vec<(Cc, V, V, i64)>,
    same_each_time: Vec<EndsLoopIf>,
    must_be_apart: Vec<(Place, Place)>,
    must_not_be_written: Vec<(Place, Place)>,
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
        params.iter().all(|p| self.goes[p] != Goes::No).then_some(())
    }
    fn step(&self, i: V) -> Goes {
        use Goes::*;
        let (f, t) = (self.f, self.f.t(i));
        let whole = matches!(t, T::I32 | T::I64);
        match f.op(i) {
            Op::Bin(b, x, y) if whole => {
                let four = t == T::I32 && self.goes_on(x) != No && self.goes_on(y) != No;
                let by = |n: i64| By(sign(n, t));
                match (b, self.goes_on(x), self.goes_on(y), f.as_int(y)) {
                    (Bin::Add, By(a), By(b), _) => by(a.wrapping_add(b)),
                    (Bin::Sub, By(a), By(b), _) => by(a.wrapping_sub(b)),
                    (Bin::Mul, By(a), By(_), Some(n)) => by(a.wrapping_mul(n)),
                    (Bin::Shl, By(a), By(_), Some(n @ 0..32)) => by(a << n),
                    (Bin::Mul | Bin::And | Bin::Or | Bin::Xor | Bin::Shl | Bin::ShrU | Bin::ShrS, By(0), By(0), _) => By(0),
                    (Bin::Shl | Bin::ShrU | Bin::ShrS, FourTogether, _, Some(0..32)) if four => FourTogether,
                    (Bin::Add | Bin::Sub | Bin::Mul | Bin::And | Bin::Or | Bin::Xor, FourTogether, FourTogether | By(0), _) if four => FourTogether,
                    (Bin::Add | Bin::Sub | Bin::Mul | Bin::And | Bin::Or | Bin::Xor, By(0), FourTogether, _) if four => FourTogether,
                    _ => No,
                }
            }
            Op::Conv(Conv::ZeroExtend | Conv::SignExtend | Conv::Cut, x) if self.goes_on(x) == By(0) => By(0),
            Op::Cmp(_, x, y) if self.goes_on(x) == By(0) && self.goes_on(y) == By(0) && !f.t(x).is_float() => By(0),
            Op::Load(p, _) if t == T::I32 && matches!(self.goes_on(p), By(0 | 4)) => FourTogether,
            _ => No,
        }
    }
    fn plan(mut self, first: &[V], back: &[V]) -> Option<Plan> {
        self.params_go_on_by_as_much_each_time(first, back)?;
        let (mut reads, mut reads_from_the_same_place, mut writes, mut asked) = (vec![], vec![], vec![], vec![]);
        for (k, b) in self.blocks_in_order.iter().enumerate() {
            let x = &self.f.blocks[*b as usize];
            for i in &x.all {
                match self.f.op(*i) {
                    Op::Note(..) | Op::SlotDone(_) | Op::StopIf(_, CANNOT_FAIL, _) => {}
                    Op::StopIf(c, ..) => asked.push(EndsLoopIf { test: c, is: true }),
                    Op::StopUnlessLess(..) => asked.push(EndsLoopIf { test: *i, is: false }),
                    Op::Store(p, o, v) if self.f.t(v) == T::I32 && self.goes_on(p) == Goes::By(4) && matches!(self.goes_on(v), Goes::FourTogether | Goes::By(0)) => writes.push((p, o)),
                    op if op.can_go_if_unused() => {
                        let how = self.step(*i);
                        self.goes.insert(*i, how);
                        if let (Op::Load(p, o), Goes::FourTogether) = (op, how) {
                            if self.goes_on(p) == Goes::By(4) { reads.push((p, o)) } else { reads_from_the_same_place.push((p, o)) }
                        }
                    }
                    _ => return None,
                }
            }
            if let End::If(c, a, _) = &x.end {
                let next = self.blocks_in_order.get(k + 1).unwrap_or(&self.blocks_in_order[0]);
                asked.push(EndsLoopIf { test: *c, is: a.b != *next });
            }
        }
        if writes.is_empty() {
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
        // WHY: Four are read before four are written. That's only the same if nothing that is written is read or written
        // by one of the other three.
        let head = &self.f.blocks[self.blocks_in_order[0] as usize].params;
        let start = |(p, o): (V, i32)| {
            let (v, n) = base_and_added(self.f, &self.name_outside, p);
            let (v, m) = head.iter().position(|q| *q == v).map_or((v, 0), |k| base_and_added(self.f, &Map::default(), first[k]));
            (v, n.wrapping_add(m).wrapping_add(o as i64))
        };
        let mut must_be_apart = vec![];
        for (k, w) in writes.iter().enumerate() {
            for r in reads.iter().chain(&writes[k + 1..]) {
                let ((a, m), (b, n)) = (start(*w), start(*r));
                if a != b {
                    if !must_be_apart.contains(&(*w, *r)) {
                        must_be_apart.push((*w, *r));
                    }
                } else if m != n && m.wrapping_sub(n).unsigned_abs() < 16 {
                    return None;
                }
            }
        }
        let must_not_be_written: Vec<_> = writes.iter().flat_map(|w| reads_from_the_same_place.iter().map(|r| (*w, *r))).collect();
        let LoopInOneWay { blocks_in_order, goes, name_outside, .. } = self;
        (must_be_apart.len() + must_not_be_written.len() <= 8).then_some(Plan { blocks_in_order, goes, name_outside, tests, same_each_time, must_be_apart, must_not_be_written })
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
// WHY: The loop itself stays as it is and does what is left, so however it ends, it ends as before, and what comes after it
// still gets everything from there.
fn put_four_at_a_time_before_it(f: &mut Func, p: &Plan, from: B) {
    let head = p.blocks_in_order[0];
    let [look, ready, four, rest] = [(); 4].map(|_| block(f));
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
    let few = e.f.int(T::I64, 8);
    let mut ok = e.is(Cc::GeU, times_for_sure, few);
    for EndsLoopIf { test, is } in &p.same_each_time {
        let c = e.first_time(p, &mut had, *test);
        let none = e.f.int(T::I8, 0);
        let c = e.is(if *is { Cc::Eq } else { Cc::Ne }, c, none);
        ok = e.bin(Bin::And, ok, c);
    }
    for (a, b) in &p.must_be_apart {
        let [x, y] = [a, b].map(|x| e.first_time(p, &mut had, x.0));
        let d = e.bin(Bin::Sub, x, y);
        let d = e.with(Bin::Add, d, a.1 as i64 - b.1 as i64 + 15);
        let most = e.f.int(T::I64, 30);
        let c = e.is(Cc::GtU, d, most);
        ok = e.bin(Bin::And, ok, c);
    }
    let times = e.with(Bin::And, times_for_sure, -4);
    let size = e.with(Bin::Shl, times, 2);
    for (a, b) in &p.must_not_be_written {
        let [x, y] = [a, b].map(|x| e.first_time(p, &mut had, x.0));
        let d = e.bin(Bin::Sub, y, x);
        let d = e.with(Bin::Add, d, b.1 as i64 - a.1 as i64 + 3);
        let all = e.with(Bin::Add, size, 3);
        let not_even_in_part = e.is(Cc::GeU, d, all);
        ok = e.bin(Bin::And, ok, not_even_in_part);
    }
    e.f.blocks[look as usize].end = End::If(ok, To::new(ready), To { b: head, args: first.clone() });

    e.b = ready;
    let j = e.f.add(Op::Param(0), T::I64);
    e.f.blocks[four as usize].params = vec![j];
    let mut at: Map<V, V> = Map::default();
    let mut now: Map<V, V> = Map::default();
    let all: Vec<V> = p.blocks_in_order.iter().flat_map(|b| e.f.blocks[*b as usize].all.clone()).collect();
    for i in all {
        let name = |v: V| *p.name_outside.get(&v).unwrap_or(&v);
        let mut four_of = |e: &mut AtEndOf, v: V| {
            let v = name(v);
            if let Some(n) = now.get(&v) {
                return *n;
            }
            e.b = ready;
            let one = e.first_time(p, &mut had, v);
            let n = e.op(Op::Conv(Conv::FourTimes, one), T::FourTimes32);
            now.insert(v, n);
            n
        };
        let op = match e.f.op(i) {
            Op::Bin(b @ (Bin::Shl | Bin::ShrU | Bin::ShrS), x, n) if p.goes.get(&i) == Some(&Goes::FourTogether) => Op::Bin(b, four_of(&mut e, x), n),
            Op::Bin(b, x, y) if p.goes.get(&i) == Some(&Goes::FourTogether) => Op::Bin(b, four_of(&mut e, x), four_of(&mut e, y)),
            Op::Load(q, o) if p.goes.get(&i) == Some(&Goes::FourTogether) => {
                if p.goes.get(&name(q)).is_none_or(|g| *g == Goes::By(0)) {
                    let where_the_loop_reads_it_for_sure = ready;
                    e.b = where_the_loop_reads_it_for_sure;
                    let from = e.first_time(p, &mut had, q);
                    let one = e.op(Op::Load(from, o), T::I32);
                    let n = e.op(Op::Conv(Conv::FourTimes, one), T::FourTimes32);
                    now.insert(i, n);
                    continue;
                }
                Op::Load(q, o)
            }
            Op::Store(q, o, v) => Op::Store(q, o, four_of(&mut e, v)),
            _ => continue,
        };
        let op = match op {
            Op::Load(q, _) | Op::Store(q, ..) => {
                let q = name(q);
                let q = match at.get(&q) {
                    Some(q) => *q,
                    None => {
                        e.b = ready;
                        let from = e.first_time(p, &mut had, q);
                        e.b = four;
                        let v = e.bin(Bin::Add, from, j);
                        at.insert(q, v);
                        v
                    }
                };
                match op { Op::Load(_, o) => Op::Load(q, o), Op::Store(_, o, v) => Op::Store(q, o, v), _ => unreachable!() }
            }
            op => op,
        };
        e.b = four;
        let v = e.op(op, if matches!(op, Op::Store(..)) { T::No } else { T::FourTimes32 });
        now.insert(i, v);
    }
    e.b = four;
    let next = e.with(Bin::Add, j, 16);
    let c = e.is(Cc::Ne, next, size);
    e.f.blocks[four as usize].end = End::If(c, To { b: four, args: vec![next] }, To::new(rest));
    let none = e.f.int(T::I64, 0);
    e.f.blocks[ready as usize].end = End::Goto(To { b: four, args: vec![none] });

    e.b = rest;
    let mut args = vec![];
    for (v, from) in params.iter().zip(first) {
        let Goes::By(by) = p.goes[v] else { unreachable!() };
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
    e.f.blocks[rest as usize].end = End::Goto(To { b: head, args });
}

// WHY: it comes last, as nothing else here knows of four numbers at once.
pub fn four(f: &mut Func) {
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
        let row = LoopInOneWay { f, blocks_in_order, goes: Map::default(), name_outside };
        if let Some(p) = row.plan(&first.args, &back) {
            put_four_at_a_time_before_it(f, &p, from);
            trace("four at a time", f);
        }
    }
}
