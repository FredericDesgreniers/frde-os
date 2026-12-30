//! Four times around a loop at once, for loops that go through lists of 32-bit numbers.
//!
//! Nothing is changed in the loop itself. In front of it comes one that does four times of it together, for as long
//! as it's sure that none of them would leave the loop, and the old one does what is left. So however it ends, it ends
//! as before, and what comes after it still gets everything from there.
use crate::*;

/// How a value changes from one time to the next.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Goes {
    /// By this much. Nothing if it's always the same.
    By(i64),
    /// It's another number each time, which can be worked out for four of them together.
    Any,
    /// Nothing is known.
    No,
}
struct Row<'a> {
    f: &'a Func,
    /// The blocks, in the order in which they are gone through.
    way: Vec<B>,
    /// What is worked out in the loop, and how it goes on. All else stays the same.
    goes: Map<V, Goes>,
    /// What goes into the other blocks is just another name.
    names: Map<V, V>,
}
/// Something that leaves the loop or stops the program, when it's so or when it isn't.
#[derive(Clone, Copy)]
struct Test(V, bool);
/// What has to be worked out before it: how often it surely goes on, and what can't be in the same place.
struct Plan {
    way: Vec<B>,
    goes: Map<V, Goes>,
    names: Map<V, V>,
    tests: Vec<(Cc, V, V, i64)>,
    fixed: Vec<Test>,
    near: Vec<((V, i32), (V, i32))>,
    /// What is written, and what is read from the same place each time.
    under: Vec<((V, i32), (V, i32))>,
}

/// A value as another one and what is added to it.
fn apart(f: &Func, names: &Map<V, V>, mut v: V) -> (V, i64) {
    let mut by = 0i64;
    loop {
        v = *names.get(&v).unwrap_or(&v);
        match f.op(v) {
            Op::Bin(Bin::Add, a, n) if f.as_int(n).is_some() => (v, by) = (a, by.wrapping_add(f.as_int(n).unwrap())),
            _ => return (v, sign(by, f.t(v))),
        }
    }
}
impl Row<'_> {
    fn name(&self, v: V) -> V {
        *self.names.get(&v).unwrap_or(&v)
    }
    fn how(&self, v: V) -> Goes {
        self.goes.get(&self.name(v)).copied().unwrap_or(Goes::By(0))
    }
    /// The numbers that go into the loop each go on by as much every time.
    fn params(&mut self, first: &[V], back: &[V]) -> Option<()> {
        let params = &self.f.blocks[self.way[0] as usize].params;
        params.iter().for_each(|p| drop(self.goes.insert(*p, Goes::No)));
        let from: Vec<(V, i64)> = back.iter().map(|v| apart(self.f, &self.names, *v)).collect();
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
                    // It's what another one was the time before. That's as good if it also begins one step behind it.
                    let Goes::By(step) = self.goes[&q] else { continue };
                    let ((a, m), (b, n)) = (apart(self.f, &Map::default(), first[k]), apart(self.f, &Map::default(), first[i]));
                    let (a, m) = if let Some(c) = self.f.as_int(a) { (NONE, m.wrapping_add(c)) } else { (a, m) };
                    let (b, n) = if let Some(c) = self.f.as_int(b) { (NONE, n.wrapping_add(c)) } else { (b, n) };
                    if a != b || sign(m.wrapping_add(step), self.f.t(*p)) != sign(n.wrapping_add(by), self.f.t(*p)) {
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
                let four = t == T::I32 && self.how(x) != No && self.how(y) != No;
                let by = |n: i64| By(sign(n, t));
                match (b, self.how(x), self.how(y), f.as_int(y)) {
                    (Bin::Add, By(a), By(b), _) => by(a.wrapping_add(b)),
                    (Bin::Sub, By(a), By(b), _) => by(a.wrapping_sub(b)),
                    (Bin::Mul, By(a), By(_), Some(n)) => by(a.wrapping_mul(n)),
                    (Bin::Shl, By(a), By(_), Some(n @ 0..32)) => by(a << n),
                    (Bin::Mul | Bin::And | Bin::Or | Bin::Xor | Bin::Shl | Bin::ShrU | Bin::ShrS, By(0), By(0), _) => By(0),
                    (Bin::Shl | Bin::ShrU | Bin::ShrS, Any, _, Some(0..32)) if four => Any,
                    (Bin::Add | Bin::Sub | Bin::Mul | Bin::And | Bin::Or | Bin::Xor, Any, Any | By(0), _) if four => Any,
                    (Bin::Add | Bin::Sub | Bin::Mul | Bin::And | Bin::Or | Bin::Xor, By(0), Any, _) if four => Any,
                    _ => No,
                }
            }
            Op::Conv(Conv::Zero | Conv::Sign | Conv::Cut, x) if self.how(x) == By(0) => By(0),
            Op::Cmp(_, x, y) if self.how(x) == By(0) && self.how(y) == By(0) && !f.t(x).is_float() => By(0),
            Op::Load(p, _) if t == T::I32 && matches!(self.how(p), By(0 | 4)) => Any,
            _ => No,
        }
    }
    fn plan(mut self, first: &[V], back: &[V]) -> Option<Plan> {
        self.params(first, back)?;
        let (mut reads, mut same, mut writes, mut asked) = (vec![], vec![], vec![], vec![]);
        for (k, b) in self.way.iter().enumerate() {
            let x = &self.f.blocks[*b as usize];
            for i in &x.all {
                match self.f.op(*i) {
                    Op::Note(..) | Op::Done(_) | Op::Check(_, SURE, _) => {}
                    Op::Check(c, ..) => asked.push(Test(c, true)),
                    Op::Bound(..) => asked.push(Test(*i, false)),
                    Op::Store(p, o, v) if self.f.t(v) == T::I32 && self.how(p) == Goes::By(4) && matches!(self.how(v), Goes::Any | Goes::By(0)) => writes.push((p, o)),
                    op if op.pure() => {
                        let how = self.step(*i);
                        self.goes.insert(*i, how);
                        if let (Op::Load(p, o), Goes::Any) = (op, how) {
                            if self.how(p) == Goes::By(4) { reads.push((p, o)) } else { same.push((p, o)) }
                        }
                    }
                    _ => return None,
                }
            }
            if let End::If(c, a, _) = &x.end {
                let next = self.way.get(k + 1).unwrap_or(&self.way[0]);
                asked.push(Test(*c, a.b != *next));
            }
        }
        if writes.is_empty() {
            return None;
        }
        let (mut tests, mut fixed) = (vec![], vec![]);
        for Test(c, so) in asked {
            let c = self.name(c);
            let (cc, x, y) = match self.f.op(c) {
                Op::Bound(x, y, _) => (Cc::GeU, x, y),
                _ if self.how(c) == Goes::By(0) => {
                    fixed.push(Test(c, so));
                    continue;
                }
                Op::Cmp(cc, x, y) if matches!(self.f.t(x), T::I32 | T::I64) => (if so { cc } else { cc.not() }, x, y),
                _ => return None,
            };
            let (cc, x, y, by) = match (self.how(x), self.how(y)) {
                (Goes::By(by), Goes::By(0)) => (cc, x, y, by),
                (Goes::By(0), Goes::By(by)) => (cc.swap(), y, x, by),
                _ => return None,
            };
            let fine = match cc {
                Cc::Eq => by != 0,
                Cc::GeU | Cc::GtU | Cc::GeS | Cc::GtS => by > 0,
                Cc::LeU | Cc::LtU | Cc::LeS | Cc::LtS => by < 0,
                Cc::Ne => false,
            };
            if !fine || !by.unsigned_abs().is_power_of_two() {
                return None;
            }
            tests.push((cc, x, y, by));
        }
        if tests.is_empty() || tests.len() > 4 {
            return None;
        }
        // Four are read before four are written. That's only the same if nothing that is written is read or written
        // by one of the other three.
        let head = &self.f.blocks[self.way[0] as usize].params;
        let start = |(p, o): (V, i32)| {
            let (v, n) = apart(self.f, &self.names, p);
            let (v, m) = head.iter().position(|q| *q == v).map_or((v, 0), |k| apart(self.f, &Map::default(), first[k]));
            (v, n.wrapping_add(m).wrapping_add(o as i64))
        };
        let mut near = vec![];
        for (k, w) in writes.iter().enumerate() {
            for r in reads.iter().chain(&writes[k + 1..]) {
                let ((a, m), (b, n)) = (start(*w), start(*r));
                if a != b {
                    if !near.contains(&(*w, *r)) {
                        near.push((*w, *r));
                    }
                } else if m != n && m.wrapping_sub(n).unsigned_abs() < 16 {
                    return None;
                }
            }
        }
        let under: Vec<_> = writes.iter().flat_map(|w| same.iter().map(|r| (*w, *r))).collect();
        let Row { way, goes, names, .. } = self;
        (near.len() + under.len() <= 8).then_some(Plan { way, goes, names, tests, fixed, near, under })
    }
}

/// Puts steps at the end of a block.
struct Put<'a> {
    f: &'a mut Func,
    b: B,
}
impl Put<'_> {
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
    /// What a value is the first time around.
    fn start(&mut self, p: &Plan, had: &mut Map<V, V>, v: V) -> V {
        let v = *p.names.get(&v).unwrap_or(&v);
        if let Some(n) = had.get(&v) {
            return *n;
        }
        if !p.goes.contains_key(&v) {
            return v;
        }
        let Ins { mut op, t, .. } = self.f.all[v as usize];
        each_use(&mut op, &mut [], &mut [], &mut |u| *u = self.start(p, had, *u));
        let n = self.op(op, t);
        had.insert(v, n);
        n
    }
}
fn block(f: &mut Func) -> B {
    f.blocks.push(Block { params: vec![], all: vec![], end: End::Never, cold: false });
    f.blocks.len() as B - 1
}
fn build(f: &mut Func, p: &Plan, from: B) {
    let head = p.way[0];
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

    // How often it goes around for sure.
    let mut e = Put { f, b: look };
    let mut times = NONE;
    let mut least = |e: &mut Put, n: V| {
        times = if times == NONE { n } else {
            let c = e.is(Cc::LtU, n, times);
            e.op(Op::Select(c, n, times), T::I64)
        }
    };
    for (cc, x, y, by) in &p.tests {
        let (x, y) = (e.start(p, &mut had, *x), e.start(p, &mut had, *y));
        let t = e.f.t(x);
        let mut n = if *by > 0 { e.bin(Bin::Sub, y, x) } else { e.bin(Bin::Sub, x, y) };
        if *cc != Cc::Eq {
            // It may be past that already.
            let past = match cc { Cc::GtU => Cc::GeU, Cc::GtS => Cc::GeS, Cc::LtU => Cc::LeU, Cc::LtS => Cc::LeS, c => *c };
            let (c, none) = (e.is(past, x, y), e.f.int(t, 0));
            n = e.op(Op::Select(c, none, n), t);
        }
        if *by != 1 && *by != -1 {
            n = e.with(Bin::ShrU, n, by.unsigned_abs().trailing_zeros() as i64);
        }
        if t == T::I32 {
            n = e.op(Op::Conv(Conv::Zero, n), T::I64);
        }
        least(&mut e, n);
    }
    let few = e.f.int(T::I64, 8);
    let mut ok = e.is(Cc::GeU, times, few);
    for Test(c, so) in &p.fixed {
        let c = e.start(p, &mut had, *c);
        let none = e.f.int(T::I8, 0);
        let c = e.is(if *so { Cc::Eq } else { Cc::Ne }, c, none);
        ok = e.bin(Bin::And, ok, c);
    }
    for (a, b) in &p.near {
        let [x, y] = [a, b].map(|x| e.start(p, &mut had, x.0));
        let d = e.bin(Bin::Sub, x, y);
        let d = e.with(Bin::Add, d, a.1 as i64 - b.1 as i64 + 15);
        let most = e.f.int(T::I64, 30);
        let c = e.is(Cc::GtU, d, most);
        ok = e.bin(Bin::And, ok, c);
    }
    let round = e.with(Bin::And, times, -4);
    let size = e.with(Bin::Shl, round, 2);
    for (a, b) in &p.under {
        // It isn't in what is written, not even in part.
        let [x, y] = [a, b].map(|x| e.start(p, &mut had, x.0));
        let d = e.bin(Bin::Sub, y, x);
        let d = e.with(Bin::Add, d, b.1 as i64 - a.1 as i64 + 3);
        let all = e.with(Bin::Add, size, 3);
        let c = e.is(Cc::GeU, d, all);
        ok = e.bin(Bin::And, ok, c);
    }
    let times = round;
    e.f.blocks[look as usize].end = End::If(ok, To::new(ready), To { b: head, args: first.clone() });

    // What all four need is there four times.
    e.b = ready;
    let j = e.f.add(Op::Param(0), T::I64);
    e.f.blocks[four as usize].params = vec![j];
    let mut at: Map<V, V> = Map::default();
    let mut now: Map<V, V> = Map::default();
    let all: Vec<V> = p.way.iter().flat_map(|b| e.f.blocks[*b as usize].all.clone()).collect();
    for i in all {
        let name = |v: V| *p.names.get(&v).unwrap_or(&v);
        let mut each = |e: &mut Put, v: V| {
            let v = name(v);
            if let Some(n) = now.get(&v) {
                return *n;
            }
            e.b = ready;
            let one = e.start(p, &mut had, v);
            let n = e.op(Op::Conv(Conv::All, one), T::Four);
            now.insert(v, n);
            n
        };
        let op = match e.f.op(i) {
            Op::Bin(b @ (Bin::Shl | Bin::ShrU | Bin::ShrS), x, n) if p.goes.get(&i) == Some(&Goes::Any) => Op::Bin(b, each(&mut e, x), n),
            Op::Bin(b, x, y) if p.goes.get(&i) == Some(&Goes::Any) => Op::Bin(b, each(&mut e, x), each(&mut e, y)),
            Op::Load(q, o) if p.goes.get(&i) == Some(&Goes::Any) => {
                if p.goes.get(&name(q)).is_none_or(|g| *g == Goes::By(0)) {
                    // Read here, where it's sure that the loop would do it too.
                    e.b = ready;
                    let from = e.start(p, &mut had, q);
                    let one = e.op(Op::Load(from, o), T::I32);
                    let n = e.op(Op::Conv(Conv::All, one), T::Four);
                    now.insert(i, n);
                    continue;
                }
                Op::Load(q, o)
            }
            Op::Store(q, o, v) => Op::Store(q, o, each(&mut e, v)),
            _ => continue,
        };
        let op = match op {
            Op::Load(q, _) | Op::Store(q, ..) => {
                let q = name(q);
                let q = match at.get(&q) {
                    Some(q) => *q,
                    None => {
                        e.b = ready;
                        let from = e.start(p, &mut had, q);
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
        let v = e.op(op, if matches!(op, Op::Store(..)) { T::No } else { T::Four });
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
    let mut short = NONE;
    for (v, from) in params.iter().zip(first) {
        let Goes::By(by) = p.goes[v] else { unreachable!() };
        let mut n = times;
        if by != 0 && e.f.t(*v) == T::I32 {
            if short == NONE {
                short = e.op(Op::Conv(Conv::Cut, times), T::I32);
            }
            n = short;
        }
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

/// Does this to every loop where it's surely the same. It comes last: nothing else here knows of four numbers at once.
pub fn four(f: &mut Func) {
    let over = Over::new(f);
    let all = loops(f, &over);
    for l in &all {
        // Others may have got new blocks already.
        let within = |b: B| l.inside.get(b as usize) == Some(&true);
        // Only the innermost ones, and only if there is one way through them. Another one that is hardly ever taken,
        // such as to get more memory, counts as one that leaves the loop: then it's up to the old one.
        if l.head == 0 || f.blocks[l.head as usize].cold || all.iter().any(|o| o.head != l.head && within(o.head)) {
            continue;
        }
        let mut way = vec![l.head];
        let mut names: Map<V, V> = Map::default();
        let mut back = None;
        loop {
            let mut to = match &f.blocks[way[way.len() - 1] as usize].end {
                End::Goto(t) => vec![t],
                End::If(_, a, b) => vec![a, b],
                _ => vec![],
            };
            to.retain(|t| within(t.b) && !f.blocks[t.b as usize].cold);
            let ([to], true) = (&to[..], way.len() <= 8) else { break };
            if to.b == l.head {
                back = Some(to.args.clone());
                break;
            }
            for (p, a) in f.blocks[to.b as usize].params.iter().zip(&to.args) {
                let a = *names.get(a).unwrap_or(a);
                names.insert(*p, a);
            }
            way.push(to.b);
        }
        let Some(back) = back else { continue };
        // The one way there. One from what is hardly ever done goes on as before.
        let from: Vec<B> = over.before[l.head as usize].iter().copied().filter(|b| !within(*b) && !f.blocks[*b as usize].cold).collect();
        let [from] = from[..] else { continue };
        let Some(first) = f.blocks[from as usize].end.targets().find(|t| t.b == l.head) else { continue };
        let row = Row { f, way, goes: Map::default(), names };
        if let Some(p) = row.plan(&first.args, &back) {
            build(f, &p, from);
            trace("four at a time", f);
        }
    }
}
