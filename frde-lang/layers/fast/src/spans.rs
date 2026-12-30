//! Between which two numbers each value always is, from how it's made, from the tests on the way there, and from what is
//! known of the rest of the program: `whole.rs` works that out with the same functions.
//!
//! It starts from nothing and goes around loops until nothing new comes in. What keeps growing goes up in a few large
//! steps. After that it goes around again to take back what was too much, which is right however often it's done.
//!
//! One thing is taken for granted, and nowhere else: a number of 64 bits that starts small and only ever grows by a few at
//! a time doesn't come far past 2^62. Each time takes the processor a step, and even if it did nothing else, that would take it
//! years.
use crate::*;

/// The least and the most, read without a sign and read with one. Both are so.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Span {
    pub u: (u64, u64),
    pub s: (i64, i64),
    /// It grew here from at most `START`, and only a little at a time. `s` ends with `SLOW` then.
    pub slow: bool,
}
/// Nothing that grows a little at a time comes from `START` to here.
const SLOW: u64 = START + START / 2;
const START: u64 = 1 << 62;
/// How much counts as a little.
const LITTLE: u64 = 8;

fn most(t: T) -> (u64, i64) {
    match t.size() {
        1 => (u8::MAX as u64, i8::MAX as i64),
        2 => (u16::MAX as u64, i16::MAX as i64),
        4 => (u32::MAX as u64, i32::MAX as i64),
        _ => (u64::MAX, i64::MAX),
    }
}
/// The steps that something goes up by if it doesn't stop growing.
const STEPS: [u64; 7] = [255, 0xffff, 1 << 24, i32::MAX as u64, u32::MAX as u64, 1 << 47, SLOW];

impl Span {
    /// No number at all: nothing gets here, as far as is known.
    pub const NONE: Span = Span { u: (1, 0), s: (1, 0), slow: false };
    const SLOWLY: Span = Span { u: (0, SLOW), s: (0, SLOW as i64), slow: true };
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
    /// All between these two, in one of the readings.
    pub fn from(lo: i128, hi: i128, signed: bool, t: T) -> Span {
        let mut r = Span::all(t);
        if signed {
            r.s = (lo.max(r.s.0 as i128) as i64, hi.min(r.s.1 as i128) as i64);
        } else {
            r.u = (lo.max(0) as u64, hi.min(r.u.1 as i128) as u64);
        }
        if lo > hi { Span::NONE } else { r.both(t) }
    }
    /// What the one reading says about the other.
    fn both(mut self, t: T) -> Span {
        if self.is_none() {
            return Span::NONE;
        }
        let (all, half) = most(t);
        // Cut to its size, this is what a number below zero looks like.
        let wrap = |n: i64| n as u64 & all;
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
            self.u = (self.u.0.max(wrap(self.s.0)), self.u.1.min(wrap(self.s.1)));
        }
        self.slow &= self.s.1 == SLOW as i64;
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
        let slow = s.1 == SLOW as i64 && [self, o].iter().all(|x| x.slow || x.s.1 <= START as i64);
        Span { u: (self.u.0.min(o.u.0), self.u.1.max(o.u.1)), s, slow }
    }
    pub fn meet(self, o: Span, t: T) -> Span {
        Span { u: (self.u.0.max(o.u.0), self.u.1.min(o.u.1)), s: (self.s.0.max(o.s.0), self.s.1.min(o.s.1)), slow: self.slow || o.slow }.both(t)
    }
    /// `self` came out of `was` and more. Whatever moved goes on to the next step.
    pub fn grow(self, was: Span, t: T) -> Span {
        if was.is_none() || self == was {
            return self;
        }
        let (all, half) = most(t);
        let up = |n: u64, end: u64| STEPS.into_iter().find(|s| *s >= n && *s <= end).unwrap_or(end);
        let mut r = self;
        if r.u.1 > was.u.1 {
            r.u.1 = up(r.u.1, all);
        }
        if r.u.0 < was.u.0 {
            r.u.0 = 0;
        }
        if r.s.1 > was.s.1 {
            let n = up(r.s.1.max(0) as u64, half as u64);
            r.slow = n == SLOW && (r.slow || r.s.1 <= START as i64);
            r.s.1 = n as i64;
        }
        if r.s.0 < was.s.0 {
            r.s.0 = if r.s.0 >= 0 { 0 } else { STEPS.into_iter().map(|s| -(s as i64)).find(|s| *s <= r.s.0 && *s > -half).unwrap_or(-half - 1) };
        }
        r
    }
    /// The two ends in one of the readings, to count with.
    pub fn ends(&self, signed: bool) -> (i128, i128) {
        if signed { (self.s.0 as i128, self.s.1 as i128) } else { (self.u.0 as i128, self.u.1 as i128) }
    }
    /// The only number that it can be.
    pub fn just(&self) -> Option<i64> {
        (self.s.0 == self.s.1).then_some(self.s.0)
    }
}

/// What is known of a function from outside of it.
pub trait Facts {
    fn of(&self, o: Of, t: T) -> Span;
    fn param(&self, i: usize, t: T) -> Span;
    fn ret(&self, c: &Call, second: bool, t: T) -> Span;
}
/// What someone who goes through a function gets to see, each once and at the end.
pub enum See<'a> {
    Note(Of, Span, T),
    Call(&'a Call, Vec<Span>),
    Return(Vec<Span>),
    /// This check can't fail.
    Sure(V),
    /// The choice at the end of this block always comes out like this.
    Always(B, V, bool),
}

struct Go<'a> {
    f: &'a Func,
    over: &'a Over,
    k: &'a dyn Facts,
    /// What each value is where we are now, and what it was before a test said more, to go back to.
    now: Vec<Span>,
    was: Vec<(V, Span)>,
    /// Every way out of every block: whether it's ever taken, and where what comes along on it starts in `along`.
    ways: Vec<(bool, u32)>,
    along: Vec<Span>,
    /// Where the ways of each block start.
    first: Vec<u32>,
    /// Whether what comes into each block changed since somebody looked.
    fresh: Vec<bool>,
}
/// A block on the way to the one where we are.
struct Step {
    b: B,
    /// Whether anything in it is different from the round before.
    news: bool,
    /// How much was in `was` before its tests, or `NONE` if they weren't looked at in this round.
    back: u32,
}
/// Between which numbers each value is, where it's made.
pub fn spans(f: &Func, over: &Over, k: &dyn Facts, see: &mut dyn FnMut(See)) -> Vec<Span> {
    let n = f.blocks.len();
    let (mut ways, mut first, mut many) = (vec![], Vec::with_capacity(n), 0);
    for b in &f.blocks {
        first.push(ways.len() as u32);
        for t in b.end.targets() {
            ways.push((false, many));
            many += t.args.len() as u32;
        }
    }
    let now = f.all.iter().map(|i| match i.op {
        Op::Int(n) if !i.t.is_float() => Span::one(n, i.t),
        _ if i.op.floats() => Span::all(i.t),
        _ => Span::NONE,
    });
    let mut g = Go { f, over, k, now: now.collect(), was: vec![], ways, along: vec![Span::NONE; many as usize], first, fresh: vec![true; n] };
    // Those right below each: the last one, and for each the one before it.
    let (mut below, mut beside) = (vec![NONE; n], vec![NONE; n]);
    for b in over.order.iter().skip(1) {
        beside[*b as usize] = std::mem::replace(&mut below[over.parent[*b as usize] as usize], *b);
    }
    for (i, p) in f.blocks[0].params.iter().enumerate() {
        g.now[*p as usize] = k.param(i, f.t(*p)).meet(k.of(f.all[*p as usize].of, f.t(*p)), f.t(*p));
    }
    // Whether each was gone through the last time that we came by. If nothing came in that's new and all above it is
    // what it was, then so is all in it, and only its tests are looked at, once something below it needs them.
    let mut done = vec![false; n];
    let (mut todo, mut path, mut new): (Vec<B>, Vec<Step>, Vec<Span>) = Default::default();
    // Up until nothing changes, then twice down again, and the last one is for whoever wants to see it.
    let (mut round, mut down) = (0, 0);
    loop {
        let last = !over.around || down == 2;
        let mut more = false;
        // A block, or `NONE` to go back when all below it is done.
        todo.push(0);
        while let Some(b) = todo.pop() {
            if b == NONE {
                let s = path.pop().unwrap();
                if s.back != NONE {
                    g.back(s.back as usize);
                }
                continue;
            }
            let x = &f.blocks[b as usize];
            let mut news = !done[b as usize] || path.last().is_some_and(|s: &Step| s.news);
            if b != 0 && !std::mem::replace(&mut g.fresh[b as usize], false) {
                if !done[b as usize] {
                    continue;
                }
            } else if b != 0 {
                // What comes in on all ways.
                new.clear();
                new.resize(x.params.len(), Span::NONE);
                let (mut here, mut before) = (false, NONE);
                for q in over.before[b as usize].iter().filter(|q| std::mem::replace(&mut before, **q) != **q) {
                    let from = g.first[*q as usize] as usize;
                    for (t, w) in f.blocks[*q as usize].end.targets().zip(&g.ways[from..]) {
                        if t.b == b && w.0 {
                            here = true;
                            new.iter_mut().zip(&g.along[w.1 as usize..]).for_each(|(n, w)| *n = n.join(*w));
                        }
                    }
                }
                for (n, p) in new.iter_mut().zip(&x.params) {
                    let old = g.now[*p as usize];
                    let t = f.t(*p);
                    if down == 0 {
                        *n = n.join(old);
                        if round > 2 {
                            *n = if round > 40 && *n != old { Span::all(t) } else { n.grow(old, t) };
                        }
                    }
                    if *n != old {
                        g.now[*p as usize] = *n;
                        (more, news) = (true, true);
                    }
                }
                done[b as usize] = here;
                if !here {
                    continue;
                }
            }
            done[b as usize] = true;
            path.push(Step { b, news, back: NONE });
            todo.push(NONE);
            if news || last {
                let from = path.iter().rposition(|s| s.back != NONE).map_or(0, |i| i + 1);
                for s in &mut path[from..] {
                    s.back = g.was.len() as u32;
                    if let [q] = over.before[s.b as usize][..] {
                        g.came(q, s.b);
                    }
                    if s.b != b {
                        for i in &f.blocks[s.b as usize].all {
                            if matches!(f.op(*i), Op::Bound(..) | Op::Check(..)) {
                                g.step(*i, None);
                            }
                        }
                    }
                }
                for i in &x.all {
                    if news || matches!(f.op(*i), Op::Bound(..) | Op::Check(..) | Op::Over(..) | Op::Call(_) | Op::Note(..)) {
                        g.now[*i as usize] = g.step(*i, if last { Some(&mut *see) } else { None });
                    }
                }
                if last {
                    g.tell(b, see);
                }
                if news {
                    more |= g.leave(b);
                }
            }
            let mut c = below[b as usize];
            while c != NONE {
                todo.push(c);
                c = beside[c as usize];
            }
        }
        if last {
            return g.now;
        }
        round += 1;
        if down > 0 || !more {
            down += 1;
        }
        if down == 1 {
            // From now on only what comes in counts, and not what was there before.
            g.fresh.fill(true);
        }
    }
}
type Seen<'a> = Option<&'a mut dyn FnMut(See)>;
impl Go<'_> {
    fn at(&self, v: V) -> Span {
        self.now[v as usize]
    }
    /// Forgets what was learned after this.
    fn back(&mut self, to: usize) {
        while self.was.len() > to {
            let (v, s) = self.was.pop().unwrap();
            self.now[v as usize] = s;
        }
    }
    /// From here on it's also between these.
    fn learn(&mut self, v: V, s: Span, deep: u32) {
        let t = self.f.t(v);
        if t.is_float() || t == T::No {
            return;
        }
        let old = self.at(v);
        let new = old.meet(s, t);
        if new == old || self.f.op(v).floats() {
            return;
        }
        self.was.push((v, old));
        self.now[v as usize] = new;
        if deep == 0 || new.is_none() {
            return;
        }
        // The same for what it was made of.
        match self.f.op(v) {
            Op::Conv(Conv::Zero, x) if !self.f.t(x).is_float() => self.learn(x, Span::from(new.u.0 as i128, new.u.1 as i128, false, self.f.t(x)), deep - 1),
            Op::Conv(Conv::Sign, x) => self.learn(x, Span::from(new.s.0 as i128, new.s.1 as i128, true, self.f.t(x)), deep - 1),
            Op::Over(b @ (Bin::Add | Bin::Sub), signed, x, y, _) => {
                if let Some(n) = self.at(y).just() {
                    let n = if signed { n as i128 } else { cut(n, t) as i128 };
                    let n = if b == Bin::Add { n } else { -n };
                    let (lo, hi) = new.ends(signed);
                    // What gets larger here and is slow then was slow before.
                    let r = if new.slow && new.s.0 >= 0 && n >= 0 { Span { slow: true, ..Span::from(lo - n, hi, signed, t) } } else { Span::from(lo - n, hi - n, signed, t) };
                    self.learn(x, r, deep - 1);
                }
            }
            _ => {}
        }
    }
    /// This test came out like this.
    fn tested(&mut self, c: V, yes: bool, deep: u32) {
        self.learn(c, Span::one(yes as i64, self.f.t(c)), 0);
        let truth = |g: &Self, v: V| g.f.is_truth(v);
        match self.f.op(c) {
            Op::Cmp(cc, x, y) if !self.f.t(x).is_float() => self.compared(if yes { cc } else { cc.not() }, x, y),
            Op::Bin(Bin::And, x, y) if yes && deep > 0 && truth(self, x) && truth(self, y) => {
                self.tested(x, true, deep - 1);
                self.tested(y, true, deep - 1);
            }
            Op::Bin(Bin::Or, x, y) if !yes && deep > 0 && truth(self, x) && truth(self, y) => {
                self.tested(x, false, deep - 1);
                self.tested(y, false, deep - 1);
            }
            Op::Bin(Bin::Xor, x, y) if deep > 0 && self.f.as_int(y) == Some(1) && truth(self, x) => self.tested(x, !yes, deep - 1),
            _ => {}
        }
    }
    fn compared(&mut self, c: Cc, x: V, y: V) {
        let t = self.f.t(x);
        let (a, b) = (self.at(x), self.at(y));
        if a.is_none() || b.is_none() {
            return;
        }
        let signed = matches!(c, Cc::LtS | Cc::LeS | Cc::GtS | Cc::GeS);
        let (low, high) = Span::all(t).ends(signed);
        // What is less than something slow is slow too.
        let less = |s: Span, by: i128| {
            let h = s.ends(signed).1;
            if s.slow && h == SLOW as i128 { Span { slow: true, ..Span::from(low, h, signed, t) } } else { Span::from(low, h - by, signed, t) }
        };
        let more = |s: Span, by: i128| Span::from(s.ends(signed).0 + by, high, signed, t);
        let (p, q) = match c {
            Cc::Eq => (b, a),
            Cc::Ne => {
                // Only an end can go away.
                let mut off = |v: V, s: Span, n: Option<i64>| {
                    let Some(n) = n else { return };
                    let (u, mut r) = (cut(n, t), s);
                    if r.u.0 == u { r.u.0 = u.saturating_add(1) }
                    if r.u.1 == u { r.u.1 = u.saturating_sub(1) }
                    if r.s.0 == n { r.s.0 = n.saturating_add(1) }
                    if r.s.1 == n { r.s.1 = n.saturating_sub(1) }
                    let r = if s.just() == Some(n) { Span::NONE } else { r };
                    self.learn(v, r, 2);
                };
                off(x, a, b.just());
                off(y, b, a.just());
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
    /// What the only way into a block says.
    fn came(&mut self, q: B, b: B) {
        let f = self.f;
        match &f.blocks[q as usize].end {
            End::If(c, x, y) if x.b != y.b => self.tested(*c, x.b == b, 4),
            End::Switch(c, l, d) => {
                let t = f.t(*c);
                if d.b != b {
                    let s = l.iter().filter(|x| x.1.b == b).fold(Span::NONE, |s, x| s.join(Span::one(x.0, t)));
                    self.learn(*c, s, 2);
                } else if !l.iter().any(|x| x.1.b == b) {
                    // None of these, so the ends that are among them go away.
                    let mut s = self.at(*c);
                    let has = |n: i64| l.iter().any(|x| sign(x.0, t) == sign(n, t));
                    while !s.is_none() && has(s.u.0 as i64) {
                        s = if s.u.0 == s.u.1 { Span::NONE } else { Span { u: (s.u.0 + 1, s.u.1), ..s } };
                    }
                    while !s.is_none() && has(s.u.1 as i64) {
                        s = if s.u.0 == s.u.1 { Span::NONE } else { Span { u: (s.u.0, s.u.1 - 1), ..s } };
                    }
                    self.learn(*c, s, 2);
                }
            }
            _ => {}
        }
    }
    /// What there is to see at the end of a block.
    fn tell(&self, b: B, see: &mut dyn FnMut(See)) {
        match &self.f.blocks[b as usize].end {
            End::If(c, ..) => {
                if let (Some(n), None) = (self.at(*c).just(), self.f.as_int(*c)) {
                    see(See::Always(b, *c, n != 0));
                }
            }
            End::Return(l) => see(See::Return(l.iter().map(|v| self.at(*v)).collect())),
            _ => {}
        }
    }
    /// Says on every way out what comes along. Whether that's news.
    fn leave(&mut self, b: B) -> bool {
        let f = self.f;
        let end = &f.blocks[b as usize].end;
        // Nothing changes that until all ways are done.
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
            let way = &mut self.ways[self.first[b as usize] as usize + k];
            let from = way.1 as usize;
            let mut news = std::mem::replace(&mut way.0, open) != open;
            if !open || t.args.is_empty() {
                self.fresh[t.b as usize] |= news;
                more |= news;
                continue;
            }
            // What a choice says is known on the way too.
            let back = self.was.len();
            match end {
                End::If(c, x, y) if x.b != y.b => self.tested(*c, k == 0, 4),
                End::Switch(c, l, _) if k < l.len() => self.learn(*c, Span::one(l[k].0, f.t(*c)), 2),
                _ => {}
            }
            for (i, v) in t.args.iter().enumerate() {
                let s = self.at(*v);
                news |= std::mem::replace(&mut self.along[from + i], s) != s;
            }
            self.fresh[t.b as usize] |= news;
            more |= news;
            self.back(back);
        }
        // Only what goes back to a block that was done matters for another round.
        more && self.over.around
    }
    fn step(&mut self, i: V, see: Seen) -> Span {
        let f = self.f;
        let t = f.t(i);
        let seen = see.is_some();
        let mut tell = |s: See| if let Some(see) = see { see(s) };
        match f.op(i) {
            Op::Load(..) => self.k.of(f.all[i as usize].of, t),
            Op::Call(c) => {
                let c = &f.calls[c as usize];
                if seen {
                    tell(See::Call(c, c.args.iter().map(|v| self.at(*v)).collect()));
                }
                if t == T::No { Span::NONE } else { self.k.ret(c, false, t).meet(self.k.of(f.all[i as usize].of, t), t) }
            }
            Op::Second(c) => {
                let Op::Call(n) = f.op(c) else { return Span::all(t) };
                self.k.ret(&f.calls[n as usize], true, t).meet(self.k.of(f.all[i as usize].of, t), t)
            }
            Op::Note(o, v) => {
                tell(See::Note(o, self.at(v), f.t(v)));
                Span::NONE
            }
            Op::Bound(x, y, _) => {
                let (a, b) = (self.at(x), self.at(y));
                if !a.is_none() && !b.is_none() && a.ends(false).1 < b.ends(false).0 {
                    tell(See::Sure(i));
                }
                self.compared(Cc::LtU, x, y);
                Span::NONE
            }
            Op::Check(c, what, _) => {
                if what != SURE && self.at(c).just() == Some(0) && f.as_int(c).is_none() {
                    tell(See::Sure(i));
                }
                self.tested(c, false, 4);
                Span::NONE
            }
            Op::Over(b, signed, x, y, _) => {
                let (p, q) = (self.at(x), self.at(y));
                if p.is_none() || q.is_none() {
                    return Span::NONE;
                }
                let r = outcomes(b, p.ends(signed), q.ends(signed));
                let l = Span::all(t).ends(signed);
                if r.0 >= l.0 && r.1 <= l.1 {
                    tell(See::Sure(i));
                }
                self.slowly(b, p, q, t, Span::from(r.0.max(l.0), r.1.min(l.1), signed, t))
            }
            _ if t == T::No => Span::NONE,
            _ if t.is_float() => Span::all(t),
            op => self.made(i, op, t),
        }
    }
    /// A number that grows a little stays one that grows slowly, and one that gets smaller does too.
    fn slowly(&self, b: Bin, p: Span, q: Span, t: T, r: Span) -> Span {
        if t != T::I64 || r.is_none() {
            return r;
        }
        let little = |s: Span| s.s.0 >= 0 && s.u.1 <= LITTLE;
        let slow = |s: Span| s.slow && s.s.0 >= 0;
        let slow = match b {
            Bin::Add => slow(p) && little(q) || slow(q) && little(p),
            Bin::Sub => slow(p) && q.s.0 >= 0 && r.s.0 >= 0,
            _ => false,
        };
        if slow { r.meet(Span::SLOWLY, t) } else { r }
    }
    fn made(&self, i: V, op: Op, t: T) -> Span {
        let f = self.f;
        let whole = |v: V| !f.t(v).is_float();
        // Something that was never made leads to nothing.
        let never = |v: V| self.at(v).is_none() && whole(v) && f.t(v) != T::No;
        let none = match op {
            Op::Atomic(..) | Op::Special(..) => false,
            Op::Bin(_, x, y) | Op::Cmp(_, x, y) => never(x) || never(y),
            Op::Conv(_, x) | Op::Un(_, x) => never(x),
            _ => {
                let mut none = false;
                f.uses(i, &mut |v| none |= never(v));
                none
            }
        };
        if none {
            return Span::NONE;
        }
        let u = |v: V| self.at(v).ends(false);
        let no = |lo: i128, hi: i128| Span::from(lo, hi, false, t);
        let bits = t.size() as i128 * 8;
        match op {
            Op::Cmp(c, x, y) if whole(x) => match self.compare(c, x, y) {
                Some(b) => Span::one(b as i64, t),
                None => no(0, 1),
            },
            Op::Cmp(..) | Op::Spills(..) => no(0, 1),
            Op::Bin(b @ (Bin::Add | Bin::Sub | Bin::Mul), x, y) => {
                let (p, q) = (self.at(x), self.at(y));
                let one = |signed: bool| {
                    let l = Span::all(t).ends(signed);
                    // Taking away is written as adding a number that is below zero.
                    let q = match f.as_int(y) {
                        Some(n) if b == Bin::Add => (n as i128, n as i128),
                        _ => q.ends(signed),
                    };
                    let r = outcomes(b, p.ends(signed), q);
                    if r.0 >= l.0 && r.1 <= l.1 { Span::from(r.0, r.1, signed, t) } else { Span::all(t) }
                };
                let r = one(true).meet(one(false), t);
                let r = if r.is_none() { Span::all(t) } else { r };
                let less = b == Bin::Add && p.slow && p.s.0 >= 0 && f.as_int(y).is_some_and(|n| n < 0) && r.s.0 >= 0;
                if less { r.meet(Span::SLOWLY, t) } else { self.slowly(b, p, q, t, r) }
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
                    // As far as it's known how far.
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
            Op::Conv(Conv::Zero, x) => no(u(x).0, u(x).1),
            Op::Conv(Conv::Sign, x) => {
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
                        // The larger or the smaller one of both.
                        let cc = if (a, b) == (x, y) { cc } else { cc.swap() };
                        let signed = matches!(cc, Cc::LtS | Cc::LeS | Cc::GtS | Cc::GeS);
                        let (a, b) = (p.ends(signed), q.ends(signed));
                        let r = match cc {
                            Cc::LtS | Cc::LeS | Cc::LtU | Cc::LeU => {
                                let end = a.1.min(b.1);
                                // The smaller one isn't larger than one that is slow.
                                let slow = end == SLOW as i128 && (p.slow && a.1 == end || q.slow && b.1 == end);
                                Some(Span { slow, ..Span::from(a.0.min(b.0), end, signed, t) })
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
            Op::Hide(x) => self.at(x),
            _ => Span::all(t),
        }
    }
    /// Whether a comparison always comes out the same.
    fn compare(&self, c: Cc, x: V, y: V) -> Option<bool> {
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
/// Between what the result is of two that are between these.
pub fn outcomes(b: Bin, x: (i128, i128), y: (i128, i128)) -> (i128, i128) {
    match b {
        Bin::Add => (x.0 + y.0, x.1 + y.1),
        Bin::Sub => (x.0 - y.1, x.1 - y.0),
        _ => {
            let all = [x.0.saturating_mul(y.0), x.0.saturating_mul(y.1), x.1.saturating_mul(y.0), x.1.saturating_mul(y.1)];
            (*all.iter().min().unwrap(), *all.iter().max().unwrap())
        }
    }
}
