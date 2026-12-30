use crate::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Span {
    pub u: (u64, u64),
    pub s: (i64, i64),
    pub slow: bool,
}
// WHY: This is taken for granted, and nothing else is. Each time that something grows by a little takes the processor a step,
// and even if it did nothing else, it would take years to come this far.
pub const FARTHEST_IF_SLOW: u64 = MOST_TO_GROW_SLOWLY_FROM + MOST_TO_GROW_SLOWLY_FROM / 2;
pub const MOST_TO_GROW_SLOWLY_FROM: u64 = 1 << 62;
const MOST_AT_A_TIME_IF_SLOW: u64 = 8;

fn most(t: T) -> (u64, i64) {
    match t.size() {
        1 => (u8::MAX as u64, i8::MAX as i64),
        2 => (u16::MAX as u64, i16::MAX as i64),
        4 => (u32::MAX as u64, i32::MAX as i64),
        _ => (u64::MAX, i64::MAX),
    }
}
const STEPS_IF_IT_KEEPS_GROWING: [u64; 7] = [255, 0xffff, 1 << 24, i32::MAX as u64, u32::MAX as u64, 1 << 47, FARTHEST_IF_SLOW];

impl Span {
    pub const NONE: Span = Span { u: (1, 0), s: (1, 0), slow: false };
    const SLOWLY: Span = Span { u: (0, FARTHEST_IF_SLOW), s: (0, FARTHEST_IF_SLOW as i64), slow: true };
    pub fn all(t: T) -> Span {
        let (u, s) = most(t);
        Span { u: (0, u), s: (-s - 1, s), slow: false }
    }
    pub fn is_none(&self) -> bool {
        self.u.0 > self.u.1 || self.s.0 > self.s.1
    }
    pub fn one(n: i64, t: T) -> Span {
        Span { u: (cut(n, t), cut(n, t)), s: (sign(n, t), sign(n, t)), slow: false }
    }
    pub fn from(lo: i128, hi: i128, signed: bool, t: T) -> Span {
        let mut r = Span::all(t);
        if signed {
            r.s = (lo.max(r.s.0 as i128) as i64, hi.min(r.s.1 as i128) as i64);
        } else {
            r.u = (lo.max(0) as u64, hi.min(r.u.1 as i128) as u64);
        }
        if lo > hi { Span::NONE } else { r.tell_each_other(t) }
    }
    fn tell_each_other(mut self, t: T) -> Span {
        if self.is_none() {
            return Span::NONE;
        }
        let (all, half) = most(t);
        let read_without_a_sign = |n: i64| n as u64 & all;
        if self.u.1 <= half as u64 {
            self.s = (self.s.0.max(self.u.0 as i64), self.s.1.min(self.u.1 as i64));
        } else if self.u.0 > half as u64 {
            self.s = (self.s.0.max(sign(self.u.0 as i64, t)), self.s.1.min(sign(self.u.1 as i64, t)));
        }
        if self.s.0 > self.s.1 {
            return Span::NONE;
        }
        if self.s.0 >= 0 {
            self.u = (self.u.0.max(self.s.0 as u64), self.u.1.min(self.s.1 as u64));
        } else if self.s.1 < 0 {
            self.u = (self.u.0.max(read_without_a_sign(self.s.0)), self.u.1.min(read_without_a_sign(self.s.1)));
        }
        self.slow &= self.s.1 == FARTHEST_IF_SLOW as i64;
        if self.is_none() { Span::NONE } else { self }
    }
    pub fn join(self, o: Span) -> Span {
        if self.is_none() {
            return o;
        }
        if o.is_none() {
            return self;
        }
        let s = (self.s.0.min(o.s.0), self.s.1.max(o.s.1));
        let slow = s.1 == FARTHEST_IF_SLOW as i64 && [self, o].iter().all(|x| x.slow || x.s.1 <= MOST_TO_GROW_SLOWLY_FROM as i64);
        Span { u: (self.u.0.min(o.u.0), self.u.1.max(o.u.1)), s, slow }
    }
    pub fn meet(self, o: Span, t: T) -> Span {
        Span { u: (self.u.0.max(o.u.0), self.u.1.min(o.u.1)), s: (self.s.0.max(o.s.0), self.s.1.min(o.s.1)), slow: self.slow || o.slow }.tell_each_other(t)
    }
    pub fn move_on_what_grew_since(self, was: Span, t: T) -> Span {
        if was.is_none() || self == was {
            return self;
        }
        let (all, half) = most(t);
        let up = |n: u64, end: u64| STEPS_IF_IT_KEEPS_GROWING.into_iter().find(|s| *s >= n && *s <= end).unwrap_or(end);
        let mut r = self;
        if r.u.1 > was.u.1 {
            r.u.1 = up(r.u.1, all);
        }
        if r.u.0 < was.u.0 {
            r.u.0 = 0;
        }
        if r.s.1 > was.s.1 {
            let n = up(r.s.1.max(0) as u64, half as u64);
            r.slow = n == FARTHEST_IF_SLOW && (r.slow || r.s.1 <= MOST_TO_GROW_SLOWLY_FROM as i64);
            r.s.1 = n as i64;
        }
        if r.s.0 < was.s.0 {
            r.s.0 = if r.s.0 >= 0 { 0 } else { STEPS_IF_IT_KEEPS_GROWING.into_iter().map(|s| -(s as i64)).find(|s| *s <= r.s.0 && *s > -half).unwrap_or(-half - 1) };
        }
        r
    }
    pub fn ends(&self, signed: bool) -> (i128, i128) {
        if signed { (self.s.0 as i128, self.s.1 as i128) } else { (self.u.0 as i128, self.u.1 as i128) }
    }
    pub fn just(&self) -> Option<i64> {
        (self.s.0 == self.s.1).then_some(self.s.0)
    }
}

pub trait Facts {
    fn of(&self, o: SaidOfNumber, t: T) -> Span;
    fn param(&self, i: usize, t: T) -> Span;
    fn ret(&self, c: &Call, second: bool, t: T) -> Span;
}
pub enum See<'a> {
    Note(SaidOfNumber, Span, T),
    Call(&'a Call, Vec<Span>),
    Return(Vec<Span>),
    Sure(V),
    Always(B, bool),
}

#[derive(Clone, Copy)]
struct Way {
    is_ever_taken: bool,
    from: u32,
}
struct Go<'a> {
    f: &'a Func,
    over: &'a Dominators,
    k: &'a dyn Facts,
    now: Vec<Span>,
    before_tests: Vec<(V, Span)>,
    ways: Vec<Way>,
    along: Vec<Span>,
    first_way_out: Vec<u32>,
    changed_since_looked_at: Vec<bool>,
}
struct BlockAbove {
    b: B,
    differs_from_last_round: bool,
    without_its_tests: Option<u32>,
}
const ROUNDS_DOWN: u32 = 2;
const ALL_BELOW_IS_DONE: B = NONE;
pub fn spans(f: &Func, over: &Dominators, k: &dyn Facts, see: &mut dyn FnMut(See)) -> Vec<Span> {
    let n = f.blocks.len();
    let (mut ways, mut first_way_out, mut many) = (vec![], Vec::with_capacity(n), 0);
    for b in &f.blocks {
        first_way_out.push(ways.len() as u32);
        for t in b.end.targets() {
            ways.push(Way { is_ever_taken: false, from: many });
            many += t.args.len() as u32;
        }
    }
    let now = f.all.iter().map(|i| match i.op {
        Op::Int(n) if !i.t.is_float() => Span::one(n, i.t),
        _ if i.op.has_no_block() => Span::all(i.t),
        _ => Span::NONE,
    });
    let mut g = Go { f, over, k, now: now.collect(), before_tests: vec![], ways, along: vec![Span::NONE; many as usize], first_way_out, changed_since_looked_at: vec![true; n] };
    let (mut last_below, mut one_before) = (vec![NONE; n], vec![NONE; n]);
    for b in over.order.iter().skip(1) {
        one_before[*b as usize] = std::mem::replace(&mut last_below[over.nearest[*b as usize] as usize], *b);
    }
    for (i, p) in f.blocks[0].params.iter().enumerate() {
        g.now[*p as usize] = k.param(i, f.t(*p)).meet(k.of(f.all[*p as usize].of, f.t(*p)), f.t(*p));
    }
    // WHY: If nothing came into a block that's new and all above it is what it was, then so is all in it. So only its tests
    // are looked at then, once something below it needs them.
    let mut gone_through_last_time = vec![false; n];
    let (mut todo, mut path, mut new): (Vec<B>, Vec<BlockAbove>, Vec<Span>) = Default::default();
    // WHY: What keeps growing goes up in large steps, until nothing changes. What was too much is then taken back, which
    // is right however often it's done.
    let (mut round, mut rounds_down) = (0, 0);
    loop {
        let last = !over.has_loop || rounds_down == ROUNDS_DOWN;
        let mut more = false;
        todo.push(0);
        while let Some(b) = todo.pop() {
            if b == ALL_BELOW_IS_DONE {
                if let Some(to) = path.pop().unwrap().without_its_tests {
                    g.forget_tests_after(to as usize);
                }
                continue;
            }
            let x = &f.blocks[b as usize];
            let mut news = !gone_through_last_time[b as usize] || path.last().is_some_and(|s: &BlockAbove| s.differs_from_last_round);
            if b != 0 && !std::mem::replace(&mut g.changed_since_looked_at[b as usize], false) {
                if !gone_through_last_time[b as usize] {
                    continue;
                }
            } else if b != 0 {
                new.clear();
                new.resize(x.params.len(), Span::NONE);
                let (mut here, mut before) = (false, NONE);
                for q in over.before[b as usize].iter().filter(|q| std::mem::replace(&mut before, **q) != **q) {
                    let from = g.first_way_out[*q as usize] as usize;
                    for (t, w) in f.blocks[*q as usize].end.targets().zip(&g.ways[from..]) {
                        if t.b == b && w.is_ever_taken {
                            here = true;
                            new.iter_mut().zip(&g.along[w.from as usize..]).for_each(|(n, w)| *n = n.join(*w));
                        }
                    }
                }
                for (n, p) in new.iter_mut().zip(&x.params) {
                    let old = g.now[*p as usize];
                    let t = f.t(*p);
                    if rounds_down == 0 {
                        *n = n.join(old);
                        if round > 2 {
                            *n = if round > 40 && *n != old { Span::all(t) } else { n.move_on_what_grew_since(old, t) };
                        }
                    }
                    if *n != old {
                        g.now[*p as usize] = *n;
                        (more, news) = (true, true);
                    }
                }
                gone_through_last_time[b as usize] = here;
                if !here {
                    continue;
                }
            }
            gone_through_last_time[b as usize] = true;
            path.push(BlockAbove { b, differs_from_last_round: news, without_its_tests: None });
            todo.push(ALL_BELOW_IS_DONE);
            if news || last {
                let from = path.iter().rposition(|s| s.without_its_tests.is_some()).map_or(0, |i| i + 1);
                for s in &mut path[from..] {
                    s.without_its_tests = Some(g.before_tests.len() as u32);
                    if let [q] = over.before[s.b as usize][..] {
                        g.learn_from_only_way_in(q, s.b);
                    }
                    if s.b != b {
                        for i in &f.blocks[s.b as usize].all {
                            if matches!(f.op(*i), Op::StopUnlessLess(..) | Op::StopIf(..)) {
                                g.step(*i, None);
                            }
                        }
                    }
                }
                for i in &x.all {
                    if news || matches!(f.op(*i), Op::StopUnlessLess(..) | Op::StopIf(..) | Op::CheckedBin(..) | Op::Call(_) | Op::Note(..)) {
                        g.now[*i as usize] = g.step(*i, if last { Some(&mut *see) } else { None });
                    }
                }
                if last {
                    g.show_end(b, see);
                }
                if news {
                    more |= g.pass_on(b);
                }
            }
            let mut c = last_below[b as usize];
            while c != NONE {
                todo.push(c);
                c = one_before[c as usize];
            }
        }
        if last {
            return g.now;
        }
        round += 1;
        if rounds_down > 0 || !more {
            rounds_down += 1;
        }
        let takes_back_from_now_on = rounds_down == 1;
        if takes_back_from_now_on {
            g.changed_since_looked_at.fill(true);
        }
    }
}
type Seen<'a> = Option<&'a mut dyn FnMut(See)>;
impl Go<'_> {
    fn at(&self, v: V) -> Span {
        self.now[v as usize]
    }
    fn forget_tests_after(&mut self, to: usize) {
        while self.before_tests.len() > to {
            let (v, s) = self.before_tests.pop().unwrap();
            self.now[v as usize] = s;
        }
    }
    fn learn(&mut self, v: V, s: Span, deep: u32) {
        let t = self.f.t(v);
        if t.is_float() || t == T::No {
            return;
        }
        let old = self.at(v);
        let new = old.meet(s, t);
        if new == old || self.f.op(v).has_no_block() {
            return;
        }
        self.before_tests.push((v, old));
        self.now[v as usize] = new;
        if deep == 0 || new.is_none() {
            return;
        }
        self.learn_of_what_it_is_made_of(v, new, deep - 1);
    }
    fn learn_of_what_it_is_made_of(&mut self, v: V, new: Span, deep: u32) {
        let t = self.f.t(v);
        match self.f.op(v) {
            Op::Conv(Conv::ZeroExtend, x) if !self.f.t(x).is_float() => self.learn(x, Span::from(new.u.0 as i128, new.u.1 as i128, false, self.f.t(x)), deep),
            Op::Conv(Conv::SignExtend, x) => self.learn(x, Span::from(new.s.0 as i128, new.s.1 as i128, true, self.f.t(x)), deep),
            Op::CheckedBin(b @ (Bin::Add | Bin::Sub), signed, x, y, _) => {
                if let Some(n) = self.at(y).just() {
                    let n = if signed { n as i128 } else { cut(n, t) as i128 };
                    let n = if b == Bin::Add { n } else { -n };
                    let (lo, hi) = new.ends(signed);
                    let was_slow_before_it_got_larger = new.slow && new.s.0 >= 0 && n >= 0;
                    let r = if was_slow_before_it_got_larger { Span { slow: true, ..Span::from(lo - n, hi, signed, t) } } else { Span::from(lo - n, hi - n, signed, t) };
                    self.learn(x, r, deep);
                }
            }
            _ => {}
        }
    }
    fn learn_that_test_came_out(&mut self, c: V, yes: bool, deep: u32) {
        self.learn(c, Span::one(yes as i64, self.f.t(c)), 0);
        let truth = |g: &Self, v: V| g.f.is_0_or_1(v);
        match self.f.op(c) {
            Op::Cmp(cc, x, y) if !self.f.t(x).is_float() => self.learn_that_it_compares(if yes { cc } else { cc.not() }, x, y),
            Op::Bin(Bin::And, x, y) if yes && deep > 0 && truth(self, x) && truth(self, y) => {
                self.learn_that_test_came_out(x, true, deep - 1);
                self.learn_that_test_came_out(y, true, deep - 1);
            }
            Op::Bin(Bin::Or, x, y) if !yes && deep > 0 && truth(self, x) && truth(self, y) => {
                self.learn_that_test_came_out(x, false, deep - 1);
                self.learn_that_test_came_out(y, false, deep - 1);
            }
            Op::Bin(Bin::Xor, x, y) if deep > 0 && self.f.as_int(y) == Some(1) && truth(self, x) => self.learn_that_test_came_out(x, !yes, deep - 1),
            _ => {}
        }
    }
    fn learn_that_it_compares(&mut self, c: Cc, x: V, y: V) {
        let t = self.f.t(x);
        let (a, b) = (self.at(x), self.at(y));
        if a.is_none() || b.is_none() {
            return;
        }
        let signed = matches!(c, Cc::LtS | Cc::LeS | Cc::GtS | Cc::GeS);
        let (low, high) = Span::all(t).ends(signed);
        let less = |s: Span, by: i128| {
            let h = s.ends(signed).1;
            let less_than_slow_is_slow = s.slow && h == FARTHEST_IF_SLOW as i128;
            if less_than_slow_is_slow { Span { slow: true, ..Span::from(low, h, signed, t) } } else { Span::from(low, h - by, signed, t) }
        };
        let more = |s: Span, by: i128| Span::from(s.ends(signed).0 + by, high, signed, t);
        let (p, q) = match c {
            Cc::Eq => (b, a),
            Cc::Ne => {
                let mut take_off_an_end = |v: V, s: Span, n: Option<i64>| {
                    let Some(n) = n else { return };
                    let (u, mut r) = (cut(n, t), s);
                    if r.u.0 == u { r.u.0 = u.saturating_add(1) }
                    if r.u.1 == u { r.u.1 = u.saturating_sub(1) }
                    if r.s.0 == n { r.s.0 = n.saturating_add(1) }
                    if r.s.1 == n { r.s.1 = n.saturating_sub(1) }
                    let r = if s.just() == Some(n) { Span::NONE } else { r };
                    self.learn(v, r, 2);
                };
                take_off_an_end(x, a, b.just());
                take_off_an_end(y, b, a.just());
                return;
            }
            Cc::LtS | Cc::LtU => (less(b, 1), more(a, 1)),
            Cc::LeS | Cc::LeU => (less(b, 0), more(a, 0)),
            Cc::GtS | Cc::GtU => (more(b, 1), less(a, 1)),
            Cc::GeS | Cc::GeU => (more(b, 0), less(a, 0)),
        };
        self.learn(x, p, 2);
        self.learn(y, q, 2);
    }
    fn learn_from_only_way_in(&mut self, q: B, b: B) {
        let f = self.f;
        match &f.blocks[q as usize].end {
            End::If(c, x, y) if x.b != y.b => self.learn_that_test_came_out(*c, x.b == b, 4),
            End::Switch(c, l, d) => {
                let t = f.t(*c);
                if d.b != b {
                    let s = l.iter().filter(|x| x.1.b == b).fold(Span::NONE, |s, x| s.join(Span::one(x.0, t)));
                    self.learn(*c, s, 2);
                } else if !l.iter().any(|x| x.1.b == b) {
                    let mut s = self.at(*c);
                    let goes_elsewhere = |n: i64| l.iter().any(|x| sign(x.0, t) == sign(n, t));
                    while !s.is_none() && goes_elsewhere(s.u.0 as i64) {
                        s = if s.u.0 == s.u.1 { Span::NONE } else { Span { u: (s.u.0 + 1, s.u.1), ..s } };
                    }
                    while !s.is_none() && goes_elsewhere(s.u.1 as i64) {
                        s = if s.u.0 == s.u.1 { Span::NONE } else { Span { u: (s.u.0, s.u.1 - 1), ..s } };
                    }
                    self.learn(*c, s, 2);
                }
            }
            _ => {}
        }
    }
    fn show_end(&self, b: B, see: &mut dyn FnMut(See)) {
        match &self.f.blocks[b as usize].end {
            End::If(c, ..) => {
                if let (Some(n), None) = (self.at(*c).just(), self.f.as_int(*c)) {
                    see(See::Always(b, n != 0));
                }
            }
            End::Return(l) => see(See::Return(l.iter().map(|v| self.at(*v)).collect())),
            _ => {}
        }
    }
    fn pass_on(&mut self, b: B) -> bool {
        let f = self.f;
        let end = &f.blocks[b as usize].end;
        let s = match end {
            End::If(c, ..) | End::Switch(c, ..) => self.at(*c),
            _ => Span::NONE,
        };
        let mut more = false;
        for (k, t) in end.targets().enumerate() {
            let open = match end {
                End::If(..) => !s.is_none() && if k == 0 { s.u.1 != 0 } else { s.u.0 == 0 },
                End::Switch(c, l, _) => match l.get(k) {
                    Some(x) => !s.meet(Span::one(x.0, f.t(*c)), f.t(*c)).is_none(),
                    None => !s.is_none() && !s.just().is_some_and(|n| l.iter().any(|x| sign(x.0, f.t(*c)) == n)),
                },
                _ => true,
            };
            let way = &mut self.ways[self.first_way_out[b as usize] as usize + k];
            let from = way.from as usize;
            let mut news = std::mem::replace(&mut way.is_ever_taken, open) != open;
            if !open || t.args.is_empty() {
                self.changed_since_looked_at[t.b as usize] |= news;
                more |= news;
                continue;
            }
            let without_the_choice = self.before_tests.len();
            match end {
                End::If(c, x, y) if x.b != y.b => self.learn_that_test_came_out(*c, k == 0, 4),
                End::Switch(c, l, _) if k < l.len() => self.learn(*c, Span::one(l[k].0, f.t(*c)), 2),
                _ => {}
            }
            for (i, v) in t.args.iter().enumerate() {
                let s = self.at(*v);
                news |= std::mem::replace(&mut self.along[from + i], s) != s;
            }
            self.changed_since_looked_at[t.b as usize] |= news;
            more |= news;
            self.forget_tests_after(without_the_choice);
        }
        let may_go_back_to_a_block_that_was_done = self.over.has_loop;
        more && may_go_back_to_a_block_that_was_done
    }
    fn step(&mut self, i: V, see: Seen) -> Span {
        let f = self.f;
        let t = f.t(i);
        let seen = see.is_some();
        let tell = |s: See| if let Some(see) = see { see(s) };
        match f.op(i) {
            Op::Load(..) => self.k.of(f.all[i as usize].of, t),
            Op::Call(c) => {
                let c = &f.calls[c as usize];
                if seen {
                    tell(See::Call(c, c.args.iter().map(|v| self.at(*v)).collect()));
                }
                if t == T::No { Span::NONE } else { self.k.ret(c, false, t).meet(self.k.of(f.all[i as usize].of, t), t) }
            }
            Op::SecondResult(c) => {
                let Op::Call(n) = f.op(c) else { return Span::all(t) };
                self.k.ret(&f.calls[n as usize], true, t).meet(self.k.of(f.all[i as usize].of, t), t)
            }
            Op::Note(o, v) => {
                tell(See::Note(o, self.at(v), f.t(v)));
                Span::NONE
            }
            Op::StopUnlessLess(x, y, _) => {
                let (a, b) = (self.at(x), self.at(y));
                if !a.is_none() && !b.is_none() && a.ends(false).1 < b.ends(false).0 {
                    tell(See::Sure(i));
                }
                self.learn_that_it_compares(Cc::LtU, x, y);
                Span::NONE
            }
            Op::StopIf(c, what, _) => {
                if what != CANNOT_FAIL && self.at(c).just() == Some(0) && f.as_int(c).is_none() {
                    tell(See::Sure(i));
                }
                self.learn_that_test_came_out(c, false, 4);
                Span::NONE
            }
            Op::CheckedBin(b, signed, x, y, _) => {
                let (p, q) = (self.at(x), self.at(y));
                if p.is_none() || q.is_none() {
                    return Span::NONE;
                }
                let r = ends_of_result(b, p.ends(signed), q.ends(signed));
                let l = Span::all(t).ends(signed);
                if r.0 >= l.0 && r.1 <= l.1 {
                    tell(See::Sure(i));
                }
                self.slow_if_it_stays_so(b, p, q, t, Span::from(r.0.max(l.0), r.1.min(l.1), signed, t))
            }
            _ if t == T::No => Span::NONE,
            _ if t.is_float() => Span::all(t),
            op => self.made(i, op, t),
        }
    }
    fn slow_if_it_stays_so(&self, b: Bin, p: Span, q: Span, t: T, r: Span) -> Span {
        if t != T::I64 || r.is_none() {
            return r;
        }
        let little = |s: Span| s.s.0 >= 0 && s.u.1 <= MOST_AT_A_TIME_IF_SLOW;
        let slow = |s: Span| s.slow && s.s.0 >= 0;
        let slow = match b {
            Bin::Add => slow(p) && little(q) || slow(q) && little(p),
            Bin::Sub => {
                let gets_smaller = q.s.0 >= 0 && r.s.0 >= 0;
                slow(p) && gets_smaller
            }
            _ => false,
        };
        if slow { r.meet(Span::SLOWLY, t) } else { r }
    }
    fn made(&self, i: V, op: Op, t: T) -> Span {
        let f = self.f;
        let whole = |v: V| !f.t(v).is_float();
        let is_never_made = |v: V| self.at(v).is_none() && whole(v) && f.t(v) != T::No;
        let comes_from_nothing = match op {
            Op::Atomic(..) | Op::Special(..) => false,
            Op::Bin(_, x, y) | Op::Cmp(_, x, y) => is_never_made(x) || is_never_made(y),
            Op::Conv(_, x) | Op::Un(_, x) => is_never_made(x),
            _ => {
                let mut none = false;
                f.uses(i, &mut |v| none |= is_never_made(v));
                none
            }
        };
        if comes_from_nothing {
            return Span::NONE;
        }
        let u = |v: V| self.at(v).ends(false);
        let no = |lo: i128, hi: i128| Span::from(lo, hi, false, t);
        let bits = t.size() as i128 * 8;
        match op {
            Op::Cmp(c, x, y) if whole(x) => match self.always_compares_as(c, x, y) {
                Some(b) => Span::one(b as i64, t),
                None => no(0, 1),
            },
            Op::Cmp(..) | Op::Overflows(..) => no(0, 1),
            Op::Bin(b @ (Bin::Add | Bin::Sub | Bin::Mul), x, y) => {
                let (p, q) = (self.at(x), self.at(y));
                let one = |signed: bool| {
                    let l = Span::all(t).ends(signed);
                    let q = match f.as_int(y) {
                        Some(maybe_below_zero_to_take_away) if b == Bin::Add => (maybe_below_zero_to_take_away as i128, maybe_below_zero_to_take_away as i128),
                        _ => q.ends(signed),
                    };
                    let r = ends_of_result(b, p.ends(signed), q);
                    if r.0 >= l.0 && r.1 <= l.1 { Span::from(r.0, r.1, signed, t) } else { Span::all(t) }
                };
                let r = one(true).meet(one(false), t);
                let r = if r.is_none() { Span::all(t) } else { r };
                let less = b == Bin::Add && p.slow && p.s.0 >= 0 && f.as_int(y).is_some_and(|n| n < 0) && r.s.0 >= 0;
                if less { r.meet(Span::SLOWLY, t) } else { self.slow_if_it_stays_so(b, p, q, t, r) }
            }
            Op::Bin(Bin::And, x, y) => no(0, u(x).1.min(u(y).1)),
            Op::Bin(Bin::Or | Bin::Xor, x, y) => {
                let top = ((u(x).1 | u(y).1) as u128 + 1).next_power_of_two() as i128 - 1;
                no(if matches!(op, Op::Bin(Bin::Or, ..)) { u(x).0.max(u(y).0) } else { 0 }, top)
            }
            Op::Bin(Bin::ShrU, x, y) => match f.as_int(y) {
                Some(n) => {
                    let n = n as u64 & (bits as u64 - 1);
                    if n == 0 { self.at(x) } else { no(u(x).0 >> n, u(x).1 >> n) }
                }
                None => no(0, u(x).1),
            },
            Op::Bin(Bin::ShrS, x, y) => {
                let s = self.at(x).ends(true);
                match f.as_int(y) {
                    Some(n) => {
                        let n = n as u64 & (bits as u64 - 1);
                        Span::from(s.0 >> n, s.1 >> n, true, t)
                    }
                    None => Span::from(s.0.min(0), s.1.max(0), true, t),
                }
            }
            Op::Bin(Bin::Shl, x, y) => match f.as_int(y) {
                Some(n) => {
                    let n = n as u64 & (bits as u64 - 1);
                    let one = |signed: bool| {
                        let (l, s) = (Span::all(t).ends(signed), self.at(x).ends(signed));
                        let r = (s.0 << n, s.1 << n);
                        if r.0 >= l.0 && r.1 <= l.1 { Span::from(r.0, r.1, signed, t) } else { Span::all(t) }
                    };
                    let r = one(true).meet(one(false), t);
                    if r.is_none() { Span::all(t) } else { r }
                }
                None => {
                    let (s, n) = (u(x), u(y));
                    if n.1 < bits && s.1 << n.1 <= most(t).0 as i128 { no(s.0 << n.0, s.1 << n.1) } else { Span::all(t) }
                }
            },
            Op::Bin(Bin::DivU, x, y) => no(u(x).0 / u(y).1.max(1), u(x).1 / u(y).0.max(1)),
            Op::Bin(Bin::RemU, x, y) => no(0, u(x).1.min((u(y).1 - 1).max(0))),
            Op::Bin(Bin::DivS, x, y) => {
                let (s, d) = (self.at(x).ends(true), self.at(y).ends(true));
                if d.0 > 0 { Span::from((s.0 / d.0).min(s.0 / d.1), (s.1 / d.0).max(s.1 / d.1), true, t) } else { Span::all(t) }
            }
            Op::Bin(Bin::RemS, x, y) => {
                let (s, d) = (self.at(x).ends(true), self.at(y).ends(true));
                let m = (d.0.abs().max(d.1.abs()) - 1).max(0);
                Span::from(if s.0 < 0 { (-m).max(s.0) } else { 0 }, if s.1 > 0 { m.min(s.1) } else { 0 }, true, t)
            }
            Op::Bin(Bin::HighU, x, y) if t == T::I64 => {
                let high = |x: i128, y: i128| ((x as u128 * y as u128) >> 64) as i128;
                no(high(u(x).0, u(y).0), high(u(x).1, u(y).1))
            }
            Op::Un(Un::Leading, x) => {
                let zeros = |n: i128| f.t(x).size() as i128 * 8 - (128 - n.leading_zeros() as i128);
                no(zeros(u(x).1), zeros(u(x).0))
            }
            Op::Un(Un::Trailing, x) => no(0, f.t(x).size() as i128 * 8 - (u(x).0 > 0) as i128),
            Op::Un(Un::Ones, x) => no((u(x).0 > 0) as i128, f.t(x).size() as i128 * 8),
            Op::Un(Un::Not, x) => {
                let s = self.at(x).ends(true);
                Span::from(-s.1 - 1, -s.0 - 1, true, t)
            }
            Op::Conv(Conv::ZeroExtend, x) => no(u(x).0, u(x).1),
            Op::Conv(Conv::SignExtend, x) => {
                let s = self.at(x).ends(true);
                Span::from(s.0, s.1, true, t)
            }
            Op::Conv(Conv::Cut, x) if whole(x) => {
                let one = |signed: bool| {
                    let (l, s) = (Span::all(t).ends(signed), self.at(x).ends(signed));
                    if s.0 >= l.0 && s.1 <= l.1 { Span::from(s.0, s.1, signed, t) } else { Span::all(t) }
                };
                one(true).meet(one(false), t)
            }
            Op::Select(c, x, y) => {
                let (p, q) = (self.at(x), self.at(y));
                if let Some(n) = self.at(c).just() {
                    return if n != 0 { p } else { q };
                }
                if let Op::Cmp(cc, a, b) = f.op(c) {
                    if whole(a) && ((a, b) == (x, y) || (a, b) == (y, x)) {
                        let cc = if (a, b) == (x, y) { cc } else { cc.swap() };
                        let signed = matches!(cc, Cc::LtS | Cc::LeS | Cc::GtS | Cc::GeS);
                        let (a, b) = (p.ends(signed), q.ends(signed));
                        let r = match cc {
                            Cc::LtS | Cc::LeS | Cc::LtU | Cc::LeU => {
                                let end = a.1.min(b.1);
                                let is_at_most_one_that_is_slow = end == FARTHEST_IF_SLOW as i128 && (p.slow && a.1 == end || q.slow && b.1 == end);
                                Some(Span { slow: is_at_most_one_that_is_slow, ..Span::from(a.0.min(b.0), end, signed, t) })
                            }
                            Cc::GtS | Cc::GeS | Cc::GtU | Cc::GeU => Some(Span::from(a.0.max(b.0), a.1.max(b.1), signed, t)),
                            _ => None,
                        };
                        if let Some(r) = r {
                            return p.join(q).meet(r, t);
                        }
                    }
                }
                p.join(q)
            }
            Op::HideWhatIsKnown(x) => self.at(x),
            _ => Span::all(t),
        }
    }
    fn always_compares_as(&self, c: Cc, x: V, y: V) -> Option<bool> {
        let signed = matches!(c, Cc::LtS | Cc::LeS | Cc::GtS | Cc::GeS);
        let (a, b) = (self.at(x), self.at(y));
        if a.meet(b, self.f.t(x)).is_none() {
            match c {
                Cc::Eq => return Some(false),
                Cc::Ne => return Some(true),
                _ => {}
            }
        }
        let (p, q) = (a.ends(signed), b.ends(signed));
        let is = |yes: bool, no: bool| if yes { Some(true) } else if no { Some(false) } else { None };
        match c {
            Cc::Eq | Cc::Ne => (a.just().is_some() && a.just() == b.just()).then_some(c == Cc::Eq),
            Cc::LtS | Cc::LtU => is(p.1 < q.0, p.0 >= q.1),
            Cc::LeS | Cc::LeU => is(p.1 <= q.0, p.0 > q.1),
            Cc::GtS | Cc::GtU => is(p.0 > q.1, p.1 <= q.0),
            Cc::GeS | Cc::GeU => is(p.0 >= q.1, p.1 < q.0),
        }
    }
}
pub fn ends_of_result(b: Bin, x: (i128, i128), y: (i128, i128)) -> (i128, i128) {
    match b {
        Bin::Add => (x.0 + y.0, x.1 + y.1),
        Bin::Sub => (x.0 - y.1, x.1 - y.0),
        _ => {
            let all = [x.0.saturating_mul(y.0), x.0.saturating_mul(y.1), x.1.saturating_mul(y.0), x.1.saturating_mul(y.1)];
            (*all.iter().min().unwrap(), *all.iter().max().unwrap())
        }
    }
}
