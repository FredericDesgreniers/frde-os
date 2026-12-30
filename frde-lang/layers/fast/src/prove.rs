//! Shows that something is always so. What is shown to be so doesn't have to be looked at while the
//! program runs: checks for overflow, for the end of a list and for what a function asks for go away.
//!
//! Everything is about sums of whole numbers without an end: `3 + a - b >= 0`. What is known at a
//! place comes from the tests that every way to it went through, and from how each number was made.
//! For what comes around in a loop, it's shown for the first time, and for each next time if it was
//! so the time before. Whatever isn't found in a few steps counts as unknown, which is never wrong.
use crate::{spans::*, *};

/// A value, read as a number that may be below zero or as one that isn't.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Atom(V, bool);
impl Atom {
    /// They come in this order, which is the same as the one of both parts.
    fn place(self) -> u64 {
        (self.0 as u64) << 1 | self.1 as u64
    }
}
/// A sum of numbers, each some times over, and a constant. As a fact: it's not below zero.
/// It's made so often that all of it is in one place, and a sum that has no room here counts as unknown.
#[derive(Clone, Copy)]
struct Sum {
    parts: [(Atom, i64); MOST],
    n: usize,
    k: i128,
}
const MOST: usize = 8;
impl PartialEq for Sum {
    fn eq(&self, o: &Sum) -> bool {
        self.k == o.k && self.all() == o.all()
    }
}
impl std::fmt::Debug for Sum {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.all().iter().try_for_each(|(a, n)| write!(f, "{n:+}{}{} ", if a.1 { "s" } else { "v" }, a.0))?;
        write!(f, "{:+}", self.k)
    }
}
impl Sum {
    fn int(k: i128) -> Sum {
        Sum { parts: [(Atom(0, false), 0); MOST], n: 0, k }
    }
    fn one(a: Atom) -> Sum {
        let mut s = Sum::int(0);
        s.parts[0] = (a, 1);
        s.n = 1;
        s
    }
    fn all(&self) -> &[(Atom, i64)] {
        &self.parts[..self.n]
    }
    /// `self + o * n`, unless it gets out of hand.
    fn plus(&self, o: &Sum, n: i128) -> Option<Sum> {
        let by = i64::try_from(n).ok()?;
        let mut out = Sum::int(self.k.checked_add(if n == 1 { o.k } else { o.k.checked_mul(n)? })?);
        let (mut a, mut b) = (self.all(), o.all());
        loop {
            let x = match (a, b) {
                ([], []) => return Some(out),
                ([x, more @ ..], []) => {
                    a = more;
                    *x
                }
                ([x, more @ ..], [y, ..]) if x.0.place() < y.0.place() => {
                    a = more;
                    *x
                }
                (_, [y, more @ ..]) => {
                    b = more;
                    let m = if by == 1 { y.1 } else { y.1.checked_mul(by)? };
                    match a {
                        [x, more @ ..] if x.0 == y.0 => {
                            a = more;
                            (y.0, x.1.checked_add(m)?)
                        }
                        _ => (y.0, m),
                    }
                }
            };
            if x.1 != 0 {
                *out.parts.get_mut(out.n)? = x;
                out.n += 1;
            }
        }
    }
    /// How often this is in it.
    fn count(&self, a: Atom) -> i128 {
        self.all().iter().find(|x| x.0 == a).map_or(0, |x| x.1 as i128)
    }
    fn times(&self, n: i128) -> Option<Sum> {
        Sum::int(0).plus(self, n)
    }
    fn less(&self, n: i128) -> Sum {
        Sum { k: self.k - n, ..*self }
    }
}
fn limits(t: T, signed: bool) -> (i128, i128) {
    let bits = t.size() * 8;
    if signed { (-(1 << (bits - 1)), (1 << (bits - 1)) - 1) } else { (0, (1 << bits) - 1) }
}

struct Fact {
    /// After which step of the block.
    at: u32,
    what: What,
    near: u64,
}
#[derive(Clone, Copy)]
enum What {
    /// This test came out like this.
    Is(V, bool),
    /// The first is less than the second.
    Below(V, V),
    /// This was worked out, and fits.
    Fits(V),
}
/// One bit for each value that this one comes from, or a few more: what has none of the bits of a question has
/// nothing to do with it.
fn near(f: &Func, v: V, deep: u32) -> u64 {
    let mut all = 1 << (v & 63);
    if deep > 0 {
        match f.op(v) {
            Op::Bin(_, x, y) | Op::Over(_, _, x, y, _) => all |= near(f, x, deep - 1) | near(f, y, deep - 1),
            Op::Conv(_, x) => all |= near(f, x, deep - 1),
            _ => {}
        }
    }
    all
}
fn near_what(f: &Func, w: What) -> u64 {
    match w {
        What::Is(c, _) => match f.op(c) {
            Op::Cmp(_, x, y) => near(f, x, LOOK) | near(f, y, LOOK),
            _ => 0,
        },
        What::Below(x, y) => near(f, x, LOOK) | near(f, y, LOOK),
        What::Fits(v) => match f.op(v) {
            Op::Over(_, _, x, y, _) => near(f, x, LOOK) | near(f, y, LOOK),
            _ => 0,
        },
    }
}
/// How far to look for what a value comes from.
const LOOK: u32 = 3;
struct Prover<'a> {
    f: &'a Func,
    over: &'a Over,
    home: Vec<B>,
    facts: &'a [Vec<Fact>],
    /// How many steps are left for this question.
    left: u32,
    /// What is taken to have been so the time before.
    taken: Vec<(B, Sum)>,
    /// What is so on the way that is being looked at, but not for everything that comes from there.
    extra: Vec<What>,
    cut: Map<(V, bool), Option<Sum>>,
    /// The least and the most that each value can be, for each way to read it, if that was asked before.
    spans: Vec<u32>,
    found: Vec<(i128, i128)>,
    /// What is known of each value anyway, if somebody looked at the whole program.
    known: Vec<Span>,
    /// Whether somebody wants to read along.
    told: bool,
}
/// Where in the program something is asked: in which block, and after how many steps.
#[derive(Clone, Copy, PartialEq)]
struct Here(B, u32);

impl Prover<'_> {
    fn whole(&self, v: V) -> bool {
        !matches!(self.f.t(v), T::F32 | T::F64 | T::No)
    }
    /// What a value is made of, as a sum. `deep` is how often something may be looked up for it.
    fn sum(&mut self, v: V, signed: bool, at: Here, deep: u32) -> Sum {
        let me = Sum::one(Atom(v, signed));
        let t = self.f.t(v);
        if deep == 0 || self.left == 0 {
            return self.f.as_int(v).map_or(me, |n| Sum::int(if signed { sign(n, t) as i128 } else { cut(n, t) as i128 }));
        }
        match self.f.op(v) {
            Op::Int(n) => Sum::int(if signed { sign(n, t) as i128 } else { cut(n, t) as i128 }),
            Op::Over(b, s, x, y, _) if s == signed => {
                let (x, y) = (self.sum(x, s, at, deep - 1), self.sum(y, s, at, deep - 1));
                made(b, &x, &y).unwrap_or(me)
            }
            Op::Conv(Conv::Zero, x) if t != self.f.t(x) => self.sum(x, false, at, deep - 1),
            Op::Conv(Conv::Sign, x) if signed => self.sum(x, true, at, deep - 1),
            Op::Bin(Bin::Add | Bin::Sub | Bin::Shl | Bin::Mul | Bin::And, ..) | Op::Conv(Conv::Cut, _) => {
                if let Some(r) = self.never_cut(v, signed) {
                    return r;
                }
                let Some(r) = self.worked(v, signed, at, deep) else { return me };
                let (low, high) = self.room(v, signed);
                if self.fits(&r, low, high, at, deep - 1) { r } else { me }
            }
            _ => me,
        }
    }
    /// What a number has to be between for nothing to be cut off.
    fn room(&self, v: V, signed: bool) -> (i128, i128) {
        match self.f.op(v) {
            Op::Bin(Bin::And, _, y) => (0, self.f.as_int(y).unwrap_or(0) as i128),
            _ => limits(self.f.t(v), signed),
        }
    }
    /// What a number is if nothing is cut off.
    fn worked(&mut self, v: V, signed: bool, at: Here, deep: u32) -> Option<Sum> {
        match self.f.op(v) {
            Op::Bin(b @ (Bin::Add | Bin::Sub), x, y) => {
                let p = self.sum(x, signed, at, deep - 1);
                // Taking away is written as adding a number that is below zero.
                let q = match self.f.as_int(y) {
                    Some(n) => Sum::int(sign(n, self.f.t(v)) as i128),
                    None => self.sum(y, signed, at, deep - 1),
                };
                made(b, &p, &q)
            }
            Op::Bin(b @ (Bin::Shl | Bin::Mul), x, y) => {
                let (n, t) = (self.f.as_int(y)?, self.f.t(v));
                let n = if b == Bin::Shl { 1i128 << (n as u64 & (t.size() * 8 - 1)) } else { sign(n, t) as i128 };
                self.sum(x, signed, at, deep - 1).times(n)
            }
            Op::Conv(Conv::Cut, x) if self.whole(x) => Some(self.sum(x, signed, at, deep - 1)),
            // The lowest bits are all of it if it's small enough.
            Op::Bin(Bin::And, x, y) if self.f.as_int(y).is_some_and(|n| n > 0 && n & n.wrapping_add(1) == 0) => Some(self.sum(x, signed, at, deep - 1)),
            _ => None,
        }
    }
    /// What this number is wherever it's used, if nothing is ever cut off. It's found out once, right where the
    /// number is made.
    fn never_cut(&mut self, v: V, signed: bool) -> Option<Sum> {
        if let Some(known) = self.cut.get(&(v, signed)) {
            return *known;
        }
        let b = self.home[v as usize];
        if b == NONE {
            return None;
        }
        // Not known, for as long as that is being found out.
        self.cut.insert((v, signed), None);
        let (low, high) = self.room(v, signed);
        let at = Here(b, self.f.blocks[b as usize].all.iter().position(|x| *x == v).unwrap_or(0) as u32);
        // Nothing may be taken for granted here that is only so for the question that led here.
        let was = (std::mem::replace(&mut self.left, 60), std::mem::take(&mut self.taken), std::mem::take(&mut self.extra));
        let r = self.worked(v, signed, at, 3).filter(|r| self.fits(r, low, high, at, 6));
        (self.left, self.taken, self.extra) = was;
        self.cut.insert((v, signed), r);
        r
    }
    fn fits(&mut self, s: &Sum, low: i128, high: i128, at: Here, deep: u32) -> bool {
        let Some(top) = Sum::int(high).plus(s, -1) else { return false };
        self.never_below(&s.less(low), at, deep) && self.never_below(&top, at, deep)
    }
    /// The least and the most that a value can be, from how it's made alone.
    fn range(&mut self, v: V, signed: bool, at: Here, deep: u32) -> (i128, i128) {
        let t = self.f.t(v);
        let all = match self.known.get(v as usize) {
            Some(s) if !s.is_none() && !t.is_float() && t != T::No => s.ends(signed),
            _ => limits(t, signed),
        };
        if deep == 0 || !self.whole(v) {
            return all;
        }
        let r = match self.f.op(v) {
            Op::Int(n) => {
                let n = if signed { sign(n, t) as i128 } else { cut(n, t) as i128 };
                (n, n)
            }
            _ if self.f.is_truth(v) => (0, 1),
            Op::Bin(Bin::And, x, y) => {
                let (x, y) = (self.range(x, false, at, deep - 1), self.range(y, false, at, deep - 1));
                (0, x.1.min(y.1))
            }
            Op::Bin(Bin::Or | Bin::Xor, x, y) => {
                let (x, y) = (self.range(x, false, at, deep - 1), self.range(y, false, at, deep - 1));
                (0, ((x.1 | y.1) as u128 + 1).next_power_of_two() as i128 - 1)
            }
            Op::Bin(Bin::ShrU, x, y) => match self.f.as_int(y) {
                Some(n) => (0, self.range(x, false, at, deep - 1).1 >> (n as u64 & (t.size() * 8 - 1))),
                None => (0, self.range(x, false, at, deep - 1).1),
            },
            Op::Bin(Bin::DivU, x, y) => (0, self.range(x, false, at, deep - 1).1 / self.range(y, false, at, deep - 1).0.max(1)),
            Op::Bin(Bin::RemU, x, y) => (0, (self.range(y, false, at, deep - 1).1 - 1).max(0).min(self.range(x, false, at, deep - 1).1)),
            Op::Bin(b @ (Bin::Add | Bin::Sub | Bin::Mul), x, y) => {
                let (x, y) = (self.range(x, signed, at, deep - 1), self.range(y, signed, at, deep - 1));
                let r = outcomes(b, x, y);
                if r.0 >= all.0 && r.1 <= all.1 { r } else { all }
            }
            Op::Over(b, s, x, y, _) if s == signed => {
                let (x, y) = (self.range(x, signed, at, deep - 1), self.range(y, signed, at, deep - 1));
                let r = outcomes(b, x, y);
                (r.0.max(all.0), r.1.min(all.1))
            }
            Op::Conv(Conv::Zero, x) if self.f.t(x) != t => self.range(x, false, at, deep - 1),
            Op::Conv(Conv::Sign, x) => self.range(x, true, at, deep - 1),
            Op::Conv(Conv::Cut, x) if self.whole(x) => self.range(x, signed, at, deep - 1),
            Op::Un(Un::Leading, x) => {
                let zeros = |n: i128| self.f.t(x).size() as i128 * 8 - (128 - n.leading_zeros() as i128);
                let r = self.range(x, false, at, deep - 1);
                (zeros(r.1), zeros(r.0))
            }
            Op::Un(Un::Trailing, x) => (0, self.f.t(x).size() as i128 * 8 - (self.range(x, false, at, deep - 1).0 > 0) as i128),
            Op::Un(Un::Ones, x) => (0, self.f.t(x).size() as i128 * 8),
            Op::Select(c, x, y) => {
                let (p, q) = (self.range(x, signed, at, deep - 1), self.range(y, signed, at, deep - 1));
                match self.f.op(c) {
                    // The larger or the smaller one of both.
                    Op::Cmp(cc, a, b) if (a, b) == (x, y) && cc == (if signed { Cc::GtS } else { Cc::GtU }) || (a, b) == (y, x) && cc == (if signed { Cc::LtS } else { Cc::LtU }) => (p.0.max(q.0), p.1.max(q.1)),
                    Op::Cmp(cc, a, b) if (a, b) == (x, y) && cc == (if signed { Cc::LtS } else { Cc::LtU }) || (a, b) == (y, x) && cc == (if signed { Cc::GtS } else { Cc::GtU }) => (p.0.min(q.0), p.1.min(q.1)),
                    _ => (p.0.min(q.0), p.1.max(q.1)),
                }
            }
            _ => all,
        };
        // In one reading it fits and in the other it doesn't, or it was cut off. Or it's never made, as the program always stops there.
        if r.0 < all.0 || r.1 > all.1 || r.0 > r.1 { all } else { r }
    }
    /// The same, looking as far as that is worth it.
    fn span(&mut self, a: Atom, at: Here) -> (i128, i128) {
        let k = a.0 as usize * 2 + a.1 as usize;
        if self.spans[k] == NONE {
            let r = self.range(a.0, a.1, at, 4);
            self.spans[k] = self.found.len() as u32;
            self.found.push(r);
        }
        self.found[self.spans[k] as usize]
    }
    /// Whether this can be shown to be zero or more.
    fn never_below(&mut self, goal: &Sum, at: Here, deep: u32) -> bool {
        if goal.all().is_empty() {
            return goal.k >= 0;
        }
        let part = if goal.all().iter().any(|x| matches!(x.1, 1 | -1)) { 1 } else { goal.all().iter().fold(0, |a, x| common(a, (x.1 as i128).abs())) };
        let less;
        let goal = if part > 1 {
            let mut l = Sum { k: goal.k.div_euclid(part), ..*goal };
            // Divided by more than one, they still fit.
            l.parts[..l.n].iter_mut().for_each(|x| x.1 = (x.1 as i128 / part) as i64);
            less = l;
            &less
        } else {
            goal
        };
        if self.left == 0 {
            return false;
        }
        self.left -= 1;
        // From what each number can be at all.
        let mut least = Some(goal.k);
        for (a, n) in goal.all() {
            let r = self.span(*a, at);
            least = least.and_then(|l| l.checked_add(match n {
                1 => r.0,
                -1 => r.1.checked_neg()?,
                _ => (*n as i128).checked_mul(if *n > 0 { r.0 } else { r.1 })?,
            }));
        }
        if least.is_some_and(|l| l >= 0) {
            return true;
        }
        if deep == 0 {
            return false;
        }
        for (b, s) in &self.taken {
            if *b == NONE - 1 && s.all() == goal.all() && s.k >= goal.k {
                return false;
            }
        }
        // The same question further down would only go around in circles.
        self.taken.push((NONE - 1, *goal));
        if self.told {
            eprintln!("{:1$}{goal:?} >= 0 in {2} after {3}?", "", 20 - deep.min(20) as usize, at.0, at.1);
        }
        let r = self.search(goal, at, deep);
        if self.told {
            eprintln!("{:1$}{r}, {2} left", "", 20 - deep.min(20) as usize, self.left);
        }
        self.taken.pop();
        r
    }
    /// Whether it's so because of this test: that's if the rest without a known part is so.
    fn follows(&mut self, goal: &Sum, w: What, at: Here, deep: u32) -> bool {
        let touches = |p: &Self, v: V| p.touches(goal, v);
        match w {
            What::Is(c, yes) => {
                let Op::Cmp(cc, x, y) = self.f.op(c) else { return false };
                if !self.whole(x) || !(touches(self, x) || touches(self, y)) {
                    return false;
                }
                let cc = if yes { cc } else { cc.not() };
                let signs: &[bool] = match cc {
                    Cc::Eq | Cc::Ne => &[false, true],
                    Cc::LtS | Cc::LeS | Cc::GtS | Cc::GeS => &[true],
                    _ => &[false],
                };
                for s in signs {
                    let (p, q) = (self.sum(x, *s, at, 2.min(deep)), self.sum(y, *s, at, 2.min(deep)));
                    let ok = match cc {
                        Cc::Eq => self.apart(goal, &q, &p, 0, at, deep) || self.apart(goal, &p, &q, 0, at, deep),
                        Cc::LtS | Cc::LtU => self.apart(goal, &q, &p, 1, at, deep),
                        Cc::LeS | Cc::LeU => self.apart(goal, &q, &p, 0, at, deep),
                        Cc::GtS | Cc::GtU => self.apart(goal, &p, &q, 1, at, deep),
                        Cc::GeS | Cc::GeU => self.apart(goal, &p, &q, 0, at, deep),
                        Cc::Ne => {
                            // Not the same, and not below, so it's above.
                            [(&q, &p), (&p, &q)].into_iter().any(|(x, y)| {
                                goal.all().iter().all(|a| x.count(a.0) - y.count(a.0) == a.1 as i128)
                                    && x.plus(y, -1).is_some_and(|d| d.less(1) == *goal && self.never_below(&d, at, deep - 1))
                            })
                        }
                    };
                    if ok {
                        return true;
                    }
                }
            }
            What::Below(x, y) => {
                if touches(self, x) || touches(self, y) {
                    let (p, q) = (self.sum(x, false, at, 2.min(deep)), self.sum(y, false, at, 2.min(deep)));
                    return self.apart(goal, &q, &p, 1, at, deep);
                }
            }
            What::Fits(v) => {
                let Op::Over(b, s, x, y, _) = self.f.op(v) else { return false };
                if b == Bin::Mul && self.f.as_int(y).is_none() || !(touches(self, x) || touches(self, y)) {
                    return false;
                }
                let (p, q) = (self.sum(x, s, at, 2.min(deep)), self.sum(y, s, at, 2.min(deep)));
                let Some(r) = made(b, &p, &q) else { return false };
                let (low, high) = limits(self.f.t(v), s);
                return self.apart(goal, &r, &Sum::int(low), 0, at, deep) || self.apart(goal, &Sum::int(high), &r, 0, at, deep);
            }
        }
        false
    }
    /// Whether it's so because `x` is at least `y` and `by` more.
    fn apart(&mut self, goal: &Sum, x: &Sum, y: &Sum, by: i128, at: Here, deep: u32) -> bool {
        // Most have nothing in them that could be taken out of the question, so that comes first.
        let some = goal.all().iter().any(|(a, n)| {
            let m = x.count(*a) - y.count(*a);
            m != 0 && (*n > 0) == (m > 0)
        });
        some && x.plus(y, -1).is_some_and(|s| self.without(goal, &s.less(by), at, deep))
    }
    fn search(&mut self, goal: &Sum, at: Here, deep: u32) -> bool {
        // From the tests that every way to this place went through, the nearest ones first.
        let bits = goal.all().iter().fold(0, |b, a| b | 1 << (a.0 .0 & 63));
        for k in 0..self.extra.len() {
            if self.left == 0 {
                return false;
            }
            if self.follows(goal, self.extra[k], at, deep) {
                return true;
            }
        }
        let (facts, mut seen) = (self.facts, self.extra.len());
        let (mut b, mut to) = (at.0, at.1);
        loop {
            for x in facts[b as usize].iter().rev().filter(|x| x.at <= to) {
                if self.left == 0 {
                    return false;
                }
                seen += 1;
                if x.near & bits != 0 && self.follows(goal, x.what, at, deep) {
                    return true;
                }
            }
            if b == 0 || seen > 60 {
                break;
            }
            b = self.over.parent[b as usize];
            to = u32::MAX;
        }
        // How many zeros a number starts or ends with is about how large it is.
        if let [(a, n)] = *goal.all() {
            let n = n as i128;
            if let Op::Un(u @ (Un::Leading | Un::Trailing), x) = self.f.op(a.0) {
                let bits = self.f.t(x).size() as i128 * 8;
                let x = self.sum(x, false, at, 2);
                let ask = match (u, n > 0) {
                    // At least so many: it's less than this.
                    (Un::Leading, true) => {
                        let m = (-goal.k + n - 1).div_euclid(n);
                        if (1..=bits).contains(&m) { Sum::int((1 << (bits - m)) - 1).plus(&x, -1) } else { None }
                    }
                    (_, false) => {
                        let m = goal.k.div_euclid(-n);
                        if !(0..bits).contains(&m) || u == Un::Trailing && m != bits - 1 {
                            None
                        } else {
                            Some(x.less(if u == Un::Leading { 1 << (bits - 1 - m) } else { 1 }))
                        }
                    }
                    _ => None,
                };
                return ask.is_some_and(|g| self.never_below(&g, at, deep - 1));
            }
        }
        // From how a number was made.
        for (a, n) in goal.all() {
            let (a, n) = (*a, *n as i128);
            let mine = Sum::one(a);
            let ways: Vec<Sum> = match self.f.op(a.0) {
                Op::Bin(Bin::And, x, y) if !a.1 => [x, y].into_iter().filter_map(|x| self.sum(x, false, at, 2).plus(&mine, -1)).collect(),
                Op::Bin(b @ (Bin::ShrU | Bin::DivU), x, y) if !a.1 => {
                    let Some(d) = self.f.as_int(y) else { continue };
                    let d = if b == Bin::ShrU { 1i128 << (d as u64 & (self.f.t(a.0).size() * 8 - 1)) } else { cut(d, self.f.t(a.0)) as i128 };
                    let x = self.sum(x, false, at, 2);
                    let Some(low) = x.plus(&mine, -d) else { continue };
                    let Some(high) = mine.times(d).and_then(|m| m.plus(&x, -1)) else { continue };
                    let round = Sum { k: high.k + d - 1, ..high };
                    vec![low, round]
                }
                Op::Bin(Bin::RemU, x, y) if !a.1 => {
                    let (x, y) = (self.sum(x, false, at, 2), self.sum(y, false, at, 2));
                    // The rest is less than what it was divided by, or the program had stopped.
                    [x.plus(&mine, -1), y.plus(&mine, -1).map(|y| y.less(1))].into_iter().flatten().collect()
                }
                Op::Conv(Conv::Cut, x) if !a.1 && self.whole(x) => self.sum(x, false, at, 2).plus(&mine, -1).into_iter().collect(),
                Op::Select(c, x, y) => {
                    // One of both, so it's so if it's so for both.
                    let mut both = true;
                    for (v, yes) in [(x, true), (y, false)] {
                        let s = self.sum(v, a.1, at, 2);
                        let Some(g) = goal.plus(&mine, -n).and_then(|g| g.plus(&s, n)) else { both = false; break };
                        self.extra.push(What::Is(c, yes));
                        let ok = self.never_below(&g, at, deep - 1);
                        self.extra.pop();
                        if !ok {
                            both = false;
                            break;
                        }
                    }
                    if both {
                        return true;
                    }
                    continue;
                }
                _ => continue,
            };
            for s in ways {
                if self.without(goal, &s, at, deep) {
                    return true;
                }
            }
        }
        // What can't be much is as large as it gets.
        for (a, n) in goal.all() {
            if goal.all().len() > 1 && !matches!(self.f.op(a.0), Op::Param(_)) {
                let (r, all) = (self.span(*a, at), limits(self.f.t(a.0), a.1));
                let most = if *n > 0 { r.0 } else { r.1 };
                if r != all || self.f.t(a.0).size() < 4 {
                    let rest = goal.plus(&Sum::one(*a), -(*n as i128)).and_then(|g| g.plus(&Sum::int(most), *n as i128));
                    if rest.is_some_and(|g| self.never_below(&g, at, deep - 1)) {
                        return true;
                    }
                }
            }
        }
        self.around(goal, deep)
    }
    /// Whether a value has anything to do with the question.
    fn touches(&self, goal: &Sum, v: V) -> bool {
        self.comes_from(goal, v, LOOK)
    }
    fn comes_from(&self, goal: &Sum, v: V, deep: u32) -> bool {
        goal.all().iter().any(|a| a.0 .0 == v)
            || deep > 0
                && match self.f.op(v) {
                    Op::Bin(_, x, y) | Op::Over(_, _, x, y, _) => self.comes_from(goal, x, deep - 1) || self.comes_from(goal, y, deep - 1),
                    Op::Conv(_, x) => self.comes_from(goal, x, deep - 1),
                    _ => false,
                }
    }
    /// The question, less something that is known not to be below zero.
    fn without(&mut self, goal: &Sum, fact: &Sum, at: Here, deep: u32) -> bool {
        for (a, n) in goal.all() {
            let Some((_, m)) = fact.all().iter().find(|x| x.0 == *a) else { continue };
            let (n, m) = (*n as i128, *m as i128);
            if (n > 0) != (m > 0) {
                continue;
            }
            // So many times the question is no less a question, and these are whole numbers.
            let times = if n % m == 0 { 1 } else { m.abs() };
            let Some(goal) = goal.times(times).map(|g| Sum { k: g.k + times - 1, ..g }) else { continue };
            if let Some(rest) = goal.plus(fact, -(n * times / m)) {
                return self.never_below(&rest, at, deep - 1);
            }
        }
        false
    }
    /// For what goes into a block: it's so if it's so on every way that leads there.
    fn around(&mut self, goal: &Sum, deep: u32) -> bool {
        // The last block that gives any of these a value. Everything else has to be there before it.
        let mut at = NONE;
        for (a, _) in goal.all() {
            let h = self.home[a.0 as usize];
            if h == NONE || h == 0 {
                continue;
            }
            if at == NONE || self.over.over(at, h) {
                at = h;
            }
        }
        if at == NONE || !goal.all().iter().any(|a| self.home[a.0 .0 as usize] == at && matches!(self.f.op(a.0 .0), Op::Param(_))) {
            return false;
        }
        if goal.all().iter().any(|a| self.home[a.0 .0 as usize] == at && !matches!(self.f.op(a.0 .0), Op::Param(_))) {
            return false;
        }
        // It was so the time before, if this is that time.
        if self.taken.iter().any(|t| t.0 == at && t.1.all() == goal.all() && t.1.k <= goal.k) {
            return true;
        }
        if self.taken.iter().filter(|t| t.0 != NONE - 1).count() > 3 {
            return false;
        }
        self.taken.push((at, *goal));
        let hidden: Vec<(B, Sum)> = self.taken.iter().filter(|t| t.0 == NONE - 1).copied().collect();
        self.taken.retain(|t| t.0 != NONE - 1);
        // That was another time, when other tests may have come out differently.
        let extra = std::mem::take(&mut self.extra);
        let (f, over) = (self.f, self.over);
        let (mut ok, mut before) = (true, NONE);
        'all: for q in over.before[at as usize].iter().filter(|q| std::mem::replace(&mut before, **q) != **q) {
            let end = Here(*q, u32::MAX);
            let e = &f.blocks[*q as usize].end;
            for (k, t) in e.targets().enumerate().filter(|t| t.1.b == at) {
                if let End::If(c, ..) = e {
                    self.extra.push(What::Is(*c, k == 0));
                }
                let mut g = Some(Sum::int(goal.k));
                for (a, n) in goal.all() {
                    let s = match f.op(a.0) {
                        Op::Param(i) if self.home[a.0 as usize] == at => self.sum(t.args[i as usize], a.1, end, 3),
                        _ => self.sum(a.0, a.1, end, 1),
                    };
                    g = g.and_then(|g| g.plus(&s, *n as i128));
                }
                ok = g.is_some_and(|g| self.never_below(&g, end, deep - 1));
                self.extra.clear();
                if !ok {
                    break 'all;
                }
            }
        }
        self.extra = extra;
        self.taken.pop();
        self.taken.extend(hidden);
        ok
    }
    /// Whether a comparison always comes out the same.
    fn test(&mut self, c: Cc, x: V, y: V, at: Here) -> Option<bool> {
        if !self.whole(x) {
            return None;
        }
        let signed = matches!(c, Cc::LtS | Cc::LeS | Cc::GtS | Cc::GeS);
        let (p, q) = (self.sum(x, signed, at, 3), self.sum(y, signed, at, 3));
        let up = q.plus(&p, -1)?;
        let down = p.plus(&q, -1)?;
        // Less, less or the same, and the other way around.
        let mut ask = |s: Sum| {
            self.left = 120;
            self.never_below(&s, at, 9)
        };
        match c {
            Cc::LtS | Cc::LtU => if ask(up.less(1)) { Some(true) } else if ask(down) { Some(false) } else { None },
            Cc::GeS | Cc::GeU => if ask(up.less(1)) { Some(false) } else if ask(down) { Some(true) } else { None },
            Cc::GtS | Cc::GtU => if ask(down.less(1)) { Some(true) } else if ask(up) { Some(false) } else { None },
            Cc::LeS | Cc::LeU => if ask(down.less(1)) { Some(false) } else if ask(up) { Some(true) } else { None },
            Cc::Eq | Cc::Ne => if ask(up.less(1)) || ask(down.less(1)) { Some(c == Cc::Ne) } else { None },
        }
    }
    fn exact(&mut self, b: Bin, signed: bool, v: V, x: V, y: V, at: Here) -> bool {
        let t = self.f.t(v);
        let (low, high) = limits(t, signed);
        self.left = 160;
        let (rx, ry) = (self.range(x, signed, at, 6), self.range(y, signed, at, 6));
        let r = outcomes(b, rx, ry);
        if r.0 >= low && r.1 <= high {
            return true;
        }
        let (p, q) = (self.sum(x, signed, at, 3), self.sum(y, signed, at, 3));
        if let Some(r) = made(b, &p, &q) {
            return self.fits(&r, low, high, at, 6);
        }
        // Two numbers times each other: from the most that each can be.
        let (rx, ry) = (self.most(x, rx, at), self.most(y, ry, at));
        let r = outcomes(b, rx, ry);
        r.0 >= low && r.1 <= high
    }
    /// A better limit for a number that isn't below zero, from the tests before.
    fn most(&mut self, v: V, r: (i128, i128), at: Here) -> (i128, i128) {
        if r.0 < 0 {
            return r;
        }
        let s = self.sum(v, false, at, 3);
        for bits in [8, 12, 16, 24, 32, 40, 48] {
            if 1 << bits > r.1 {
                break;
            }
            self.left = 40;
            if let Some(g) = Sum::int((1 << bits) - 1).plus(&s, -1) {
                if self.never_below(&g, at, 5) {
                    return (r.0, (1 << bits) - 1);
                }
            }
        }
        r
    }
}
/// The largest number that both are a multiple of.
fn common(a: i128, b: i128) -> i128 {
    if b == 0 { a } else { common(b, a % b) }
}
fn made(b: Bin, x: &Sum, y: &Sum) -> Option<Sum> {
    match b {
        Bin::Add => x.plus(y, 1),
        Bin::Sub => x.plus(y, -1),
        Bin::Mul if y.all().is_empty() => x.times(y.k),
        Bin::Mul if x.all().is_empty() => y.times(x.k),
        _ => None,
    }
}
/// Leaves out every check that can be shown never to fail, and every choice that is always the same.
pub fn prove(f: &mut Func, outside: Option<&dyn Facts>) -> bool {
    if !f.careful && outside.is_none() && !f.blocks.iter().flat_map(|b| &b.all).any(|i| matches!(f.op(*i), Op::Check(..) | Op::Bound(..) | Op::Over(..))) {
        return false;
    }
    let over = Over::new(f);
    let mut home = vec![NONE; f.all.len()];
    let known = |at: u32, what: What| Fact { at, what, near: near_what(f, what) };
    let mut facts: Vec<Vec<Fact>> = (0..f.blocks.len()).map(|_| vec![]).collect();
    for b in &over.order {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *b);
        let l = &mut facts[*b as usize];
        if let [q] = over.before[*b as usize][..] {
            if let End::If(c, x, y) = &f.blocks[q as usize].end {
                if x.b != y.b {
                    l.push(known(0, What::Is(*c, x.b == *b)));
                }
            }
        }
        for (k, i) in x.all.iter().enumerate() {
            let at = k as u32 + 1;
            match f.op(*i) {
                Op::Check(c, ..) => l.push(known(at, What::Is(c, false))),
                Op::Bound(x, y, _) => l.push(known(at, What::Below(x, y))),
                Op::Over(..) => l.push(known(at, What::Fits(*i))),
                _ => {}
            }
        }
    }
    let mut found: Vec<(V, Op)> = vec![];
    let mut ends: Vec<(B, V, bool)> = vec![];
    // What can be told from how far each number goes doesn't need a search.
    let mut sure: Set<V> = Set::default();
    let mut always: Map<B, bool> = Map::default();
    let known = outside.map_or(vec![], |k| spans(f, &over, k, &mut |x| match x {
        See::Sure(v) => drop(sure.insert(v)),
        See::Always(b, _, r) => drop(always.insert(b, r)),
        _ => {}
    }));
    let mut p = Prover { f, over: &over, home, facts: &facts, left: 0, taken: vec![], extra: vec![], cut: Map::default(), spans: vec![NONE; f.all.len() * 2], found: vec![], known, told: TRACE.get() };
    for b in &over.order {
        let (b, x) = (*b, &f.blocks[*b as usize]);
        if x.cold {
            continue;
        }
        for (k, i) in x.all.iter().enumerate() {
            let at = Here(b, k as u32);
            if sure.contains(i) {
                found.push((*i, if let Op::Over(b, _, x, y, _) = f.op(*i) { Op::Bin(b, x, y) } else { Op::Gone }));
                continue;
            }
            match f.op(*i) {
                Op::Bound(x, y, _) => {
                    if p.test(Cc::LtU, x, y, at) == Some(true) {
                        found.push((*i, Op::Gone));
                    }
                }
                Op::Check(c, what, _) if what != SURE => {
                    if let Op::Cmp(cc, x, y) = f.op(c) {
                        if p.test(cc, x, y, at) == Some(false) {
                            found.push((*i, Op::Gone));
                        }
                    }
                }
                Op::Over(b, s, x, y, _) => {
                    if p.exact(b, s, *i, x, y, at) {
                        found.push((*i, Op::Bin(b, x, y)));
                    }
                }
                _ => {}
            }
        }
        if let End::If(c, ..) = &x.end {
            if let Some(r) = always.get(&b) {
                ends.push((b, *c, *r));
                continue;
            }
            if let Op::Cmp(cc, x, y) = f.op(*c) {
                // That two numbers can't be the same is asked often, and nearly never found.
                if !f.careful && matches!(cc, Cc::Eq | Cc::Ne) && f.as_int(y).is_none() {
                    continue;
                }
                if let Some(r) = p.test(cc, x, y, Here(b, u32::MAX)) {
                    ends.push((b, *c, r));
                }
            }
        }
    }
    let more = !found.is_empty() || !ends.is_empty();
    if cfg!(feature = "doubt") {
        doubt(f, &found, &ends);
        return false;
    }
    if f.careful {
        // What was shown helps to show the rest.
        for (b, c, r) in &ends {
            let c = if *r {
                let one = f.int(T::I8, 1);
                let n = f.add(Op::Bin(Bin::Xor, *c, one), T::I8);
                f.blocks[*b as usize].all.push(n);
                n
            } else {
                *c
            };
            let k = f.add(Op::Check(c, SURE, Span(0)), T::No);
            f.blocks[*b as usize].all.push(k);
        }
        for (v, op) in &mut found {
            if let Op::Check(c, _, at) = f.op(*v) {
                *op = Op::Check(c, SURE, at);
            }
        }
    }
    for (v, op) in found {
        f.all[v as usize].op = op;
    }
    for (b, _, r) in ends {
        let n = f.int(T::I8, r as i64);
        if let End::If(c, ..) = &mut f.blocks[b as usize].end {
            *c = n;
        }
    }
    for b in &mut f.blocks {
        b.all.retain(|v| f.all[*v as usize].op != Op::Gone);
    }
    more
}

/// The same for how far each number goes, with what is said of the rest of the program: it's looked at where it's made.
pub fn doubt_spans(f: &mut Func, k: &dyn Facts) {
    let known = spans(f, &Over::new(f), k, &mut |_| {});
    // Numbers don't know where they are from, so it's said near what.
    let mut at = Span(0);
    for b in 0..f.blocks.len() {
        let old = std::mem::take(&mut f.blocks[b].all);
        let (mut new, mut todo) = (vec![], f.blocks[b].params.clone());
        for i in old {
            at = match f.op(i) {
                Op::Check(_, _, at) | Op::Bound(_, _, at) | Op::Over(_, _, _, _, at) if at != Span(0) => at,
                Op::Call(c) => f.calls[c as usize].at,
                _ => at,
            };
            // Both results of a call come right after it.
            if !matches!(f.op(i), Op::Second(_)) {
                todo.drain(..).for_each(|v| doubt_span(f, v, known[v as usize], at, &mut new));
            }
            new.push(i);
            todo.push(i);
        }
        todo.drain(..).for_each(|v| doubt_span(f, v, known[v as usize], at, &mut new));
        f.blocks[b].all = new;
    }
}
fn doubt_span(f: &mut Func, v: V, s: Span, at: frde_base::Span, new: &mut Vec<V>) {
    let t = f.t(v);
    if t.is_float() || t == T::No {
        return;
    }
    let all = Span::all(t);
    for (c, n, any) in [(Cc::LtU, s.u.0 as i64, all.u.0 as i64), (Cc::GtU, s.u.1 as i64, all.u.1 as i64), (Cc::LtS, s.s.0, all.s.0), (Cc::GtS, s.s.1, all.s.1)] {
        if n != any {
            let n = f.int(t, n);
            let c = f.add(Op::Cmp(c, v, n), T::I8);
            let k = f.add(Op::Check(c, 12, at), T::No);
            new.extend([c, k]);
        }
    }
}
/// Instead of believing what was shown, the program looks for itself, and stops if it isn't so.
fn doubt(f: &mut Func, found: &[(V, Op)], ends: &[(B, V, bool)]) {
    let found: Map<V, Op> = found.iter().copied().collect();
    for b in 0..f.blocks.len() {
        let old = std::mem::take(&mut f.blocks[b].all);
        let mut new = vec![];
        for i in old {
            if found.contains_key(&i) {
                let (c, at) = match f.op(i) {
                    Op::Over(b, s, x, y, at) => (Some(Op::Spills(b, s, x, y)), at),
                    Op::Bound(x, y, at) => (Some(Op::Cmp(Cc::GeU, x, y)), at),
                    Op::Check(c, _, at) => {
                        f.all[i as usize].op = Op::Check(c, 12, at);
                        (None, at)
                    }
                    _ => unreachable!(),
                };
                if let Some(c) = c {
                    let c = f.add(c, T::I8);
                    let k = f.add(Op::Check(c, 12, at), T::No);
                    new.extend([c, k]);
                }
            }
            new.push(i);
        }
        f.blocks[b].all = new;
    }
    for (b, c, r) in ends {
        let c = if *r {
            let one = f.int(T::I8, 1);
            let n = f.add(Op::Bin(Bin::Xor, *c, one), T::I8);
            f.blocks[*b as usize].all.push(n);
            n
        } else {
            *c
        };
        let k = f.add(Op::Check(c, 12, Span(0)), T::No);
        f.blocks[*b as usize].all.push(k);
    }
}
