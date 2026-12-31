use crate::{spans::*, *};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Atom {
    v: V,
    signed: bool,
}
impl Atom {
    fn order(self) -> u64 {
        (self.v as u64) << 1 | self.signed as u64
    }
}
// WHY: It's made so often that all of it is in one place.
#[derive(Clone, Copy)]
struct Sum {
    parts: [(Atom, i64); MOST_PARTS],
    n: usize,
    k: i128,
}
const MOST_PARTS: usize = 8;
impl PartialEq for Sum {
    fn eq(&self, o: &Sum) -> bool {
        self.k == o.k && self.all() == o.all()
    }
}
impl std::fmt::Debug for Sum {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.all().iter().try_for_each(|(a, n)| write!(f, "{n:+}{}{} ", if a.signed { "s" } else { "v" }, a.v))?;
        write!(f, "{:+}", self.k)
    }
}
impl Sum {
    fn int(k: i128) -> Sum {
        Sum { parts: [(Atom { v: 0, signed: false }, 0); MOST_PARTS], n: 0, k }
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
    fn plus_times(&self, o: &Sum, n: i128) -> Option<Sum> {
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
                ([x, more @ ..], [y, ..]) if x.0.order() < y.0.order() => {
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
    fn count(&self, a: Atom) -> i128 {
        self.all().iter().find(|x| x.0 == a).map_or(0, |x| x.1 as i128)
    }
    fn times(&self, n: i128) -> Option<Sum> {
        Sum::int(0).plus_times(self, n)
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
    after_steps: u32,
    what: What,
    bits: u64,
}
#[derive(Clone, Copy)]
enum What {
    CameOut(V, bool),
    FirstIsLess(V, V),
    Fits(V),
}
fn bits_of_what_it_comes_from(f: &Func, v: V, deep: u32) -> u64 {
    let mut all = 1 << (v & 63);
    if deep > 0 {
        match f.op(v) {
            Op::Bin(_, x, y) | Op::CheckedBin(_, _, x, y, _) => all |= bits_of_what_it_comes_from(f, x, deep - 1) | bits_of_what_it_comes_from(f, y, deep - 1),
            Op::Conv(_, x) => all |= bits_of_what_it_comes_from(f, x, deep - 1),
            _ => {}
        }
    }
    all
}
fn bits_of_fact(f: &Func, w: What) -> u64 {
    match w {
        What::CameOut(c, _) => match f.op(c) {
            Op::Cmp(_, x, y) => bits_of_what_it_comes_from(f, x, STEPS_TO_LOOK_BACK) | bits_of_what_it_comes_from(f, y, STEPS_TO_LOOK_BACK),
            _ => 0,
        },
        What::FirstIsLess(x, y) => bits_of_what_it_comes_from(f, x, STEPS_TO_LOOK_BACK) | bits_of_what_it_comes_from(f, y, STEPS_TO_LOOK_BACK),
        What::Fits(v) => match f.op(v) {
            Op::CheckedBin(_, _, x, y, _) => bits_of_what_it_comes_from(f, x, STEPS_TO_LOOK_BACK) | bits_of_what_it_comes_from(f, y, STEPS_TO_LOOK_BACK),
            _ => 0,
        },
    }
}
const STEPS_TO_LOOK_BACK: u32 = 3;
const BEING_ASKED: B = NONE - 1;
// WHY: What comes around in a loop is shown for the first time, and for each next time if it was so the time before.
// Whatever isn't found in a few steps counts as unknown, which is never wrong.
struct Prover<'a> {
    f: &'a Func,
    over: &'a Dominators,
    home: Vec<B>,
    facts: &'a [Vec<Fact>],
    steps_left: u32,
    taken_as_so: Vec<(B, Sum)>,
    so_on_this_way: Vec<What>,
    if_never_cut: Map<(V, bool), Option<Sum>>,
    index_of_range: Vec<u32>,
    ranges: Vec<(i128, i128)>,
    known_of_program: Vec<Span>,
    shows_every_step: bool,
}
#[derive(Clone, Copy, PartialEq)]
struct Here {
    block: B,
    after_steps: u32,
}

fn keeps_the_lowest_bits(mask: i64) -> bool {
    mask > 0 && mask & mask.wrapping_add(1) == 0
}
impl Prover<'_> {
    fn whole(&self, v: V) -> bool {
        !matches!(self.f.t(v), T::F32 | T::F64 | T::No)
    }
    fn sum(&mut self, v: V, signed: bool, at: Here, most_lookups: u32) -> Sum {
        let me = Sum::one(Atom { v, signed });
        let t = self.f.t(v);
        if most_lookups == 0 || self.steps_left == 0 {
            return self.f.as_int(v).map_or(me, |n| Sum::int(if signed { sign(n, t) as i128 } else { cut(n, t) as i128 }));
        }
        match self.f.op(v) {
            Op::Int(n) => Sum::int(if signed { sign(n, t) as i128 } else { cut(n, t) as i128 }),
            Op::CheckedBin(b, s, x, y, _) if s == signed => {
                let (x, y) = (self.sum(x, s, at, most_lookups - 1), self.sum(y, s, at, most_lookups - 1));
                sum_of_step(b, &x, &y).unwrap_or(me)
            }
            Op::Conv(Conv::ZeroExtend, x) if t != self.f.t(x) => self.sum(x, false, at, most_lookups - 1),
            Op::Conv(Conv::SignExtend, x) if signed => self.sum(x, true, at, most_lookups - 1),
            Op::Bin(Bin::Add | Bin::Sub | Bin::Shl | Bin::Mul | Bin::And, ..) | Op::Conv(Conv::Cut, _) => {
                if let Some(r) = self.sum_if_never_cut(v, signed) {
                    return r;
                }
                let Some(r) = self.sum_if_nothing_is_cut(v, signed, at, most_lookups) else { return me };
                let (low, high) = self.between_what_nothing_is_cut(v, signed);
                if self.fits(&r, low, high, at, most_lookups - 1) { r } else { me }
            }
            _ => me,
        }
    }
    fn between_what_nothing_is_cut(&self, v: V, signed: bool) -> (i128, i128) {
        match self.f.op(v) {
            Op::Bin(Bin::And, _, y) => (0, self.f.as_int(y).unwrap_or(0) as i128),
            _ => limits(self.f.t(v), signed),
        }
    }
    fn sum_if_nothing_is_cut(&mut self, v: V, signed: bool, at: Here, deep: u32) -> Option<Sum> {
        match self.f.op(v) {
            Op::Bin(b @ (Bin::Add | Bin::Sub), x, y) => {
                let p = self.sum(x, signed, at, deep - 1);
                let q = match self.f.as_int(y) {
                    Some(maybe_below_zero_to_take_away) => Sum::int(sign(maybe_below_zero_to_take_away, self.f.t(v)) as i128),
                    None => self.sum(y, signed, at, deep - 1),
                };
                sum_of_step(b, &p, &q)
            }
            Op::Bin(b @ (Bin::Shl | Bin::Mul), x, y) => {
                let (n, t) = (self.f.as_int(y)?, self.f.t(v));
                let n = if b == Bin::Shl { 1i128 << (n as u64 & (t.size() * 8 - 1)) } else { sign(n, t) as i128 };
                self.sum(x, signed, at, deep - 1).times(n)
            }
            Op::Conv(Conv::Cut, x) if self.whole(x) => Some(self.sum(x, signed, at, deep - 1)),
            Op::Bin(Bin::And, x, y) if self.f.as_int(y).is_some_and(keeps_the_lowest_bits) => Some(self.sum(x, signed, at, deep - 1)),
            _ => None,
        }
    }
    fn sum_if_never_cut(&mut self, v: V, signed: bool) -> Option<Sum> {
        if let Some(known) = self.if_never_cut.get(&(v, signed)) {
            return *known;
        }
        let b = self.home[v as usize];
        if b == NONE {
            return None;
        }
        let unknown_while_being_found_out = None;
        self.if_never_cut.insert((v, signed), unknown_while_being_found_out);
        let (low, high) = self.between_what_nothing_is_cut(v, signed);
        let where_it_is_made = Here { block: b, after_steps: self.f.blocks[b as usize].all.iter().position(|x| *x == v).unwrap_or(0) as u32 };
        let only_so_for_the_question_that_led_here = (std::mem::replace(&mut self.steps_left, 60), std::mem::take(&mut self.taken_as_so), std::mem::take(&mut self.so_on_this_way));
        let r = self.sum_if_nothing_is_cut(v, signed, where_it_is_made, 3).filter(|r| self.fits(r, low, high, where_it_is_made, 6));
        (self.steps_left, self.taken_as_so, self.so_on_this_way) = only_so_for_the_question_that_led_here;
        self.if_never_cut.insert((v, signed), r);
        r
    }
    fn fits(&mut self, s: &Sum, low: i128, high: i128, at: Here, deep: u32) -> bool {
        let Some(top) = Sum::int(high).plus_times(s, -1) else { return false };
        self.is_never_below_zero(&s.less(low), at, deep) && self.is_never_below_zero(&top, at, deep)
    }
    fn range_from_how_it_is_made(&mut self, v: V, signed: bool, at: Here, deep: u32) -> (i128, i128) {
        let t = self.f.t(v);
        let all = match self.known_of_program.get(v as usize) {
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
            _ if self.f.is_0_or_1(v) => (0, 1),
            Op::Bin(Bin::And, x, y) => {
                let (x, y) = (self.range_from_how_it_is_made(x, false, at, deep - 1), self.range_from_how_it_is_made(y, false, at, deep - 1));
                (0, x.1.min(y.1))
            }
            Op::Bin(Bin::Or | Bin::Xor, x, y) => {
                let (x, y) = (self.range_from_how_it_is_made(x, false, at, deep - 1), self.range_from_how_it_is_made(y, false, at, deep - 1));
                (0, ((x.1 | y.1) as u128 + 1).next_power_of_two() as i128 - 1)
            }
            Op::Bin(Bin::ShrU, x, y) => match self.f.as_int(y) {
                Some(n) => (0, self.range_from_how_it_is_made(x, false, at, deep - 1).1 >> (n as u64 & (t.size() * 8 - 1))),
                None => (0, self.range_from_how_it_is_made(x, false, at, deep - 1).1),
            },
            Op::Bin(Bin::DivU, x, y) => (0, self.range_from_how_it_is_made(x, false, at, deep - 1).1 / self.range_from_how_it_is_made(y, false, at, deep - 1).0.max(1)),
            Op::Bin(Bin::RemU, x, y) => (0, (self.range_from_how_it_is_made(y, false, at, deep - 1).1 - 1).max(0).min(self.range_from_how_it_is_made(x, false, at, deep - 1).1)),
            Op::Bin(b @ (Bin::Add | Bin::Sub | Bin::Mul), x, y) => {
                let (x, y) = (self.range_from_how_it_is_made(x, signed, at, deep - 1), self.range_from_how_it_is_made(y, signed, at, deep - 1));
                let r = ends_of_result(b, x, y);
                if r.0 >= all.0 && r.1 <= all.1 { r } else { all }
            }
            Op::CheckedBin(b, s, x, y, _) if s == signed => {
                let (x, y) = (self.range_from_how_it_is_made(x, signed, at, deep - 1), self.range_from_how_it_is_made(y, signed, at, deep - 1));
                let r = ends_of_result(b, x, y);
                (r.0.max(all.0), r.1.min(all.1))
            }
            Op::Conv(Conv::ZeroExtend, x) if self.f.t(x) != t => self.range_from_how_it_is_made(x, false, at, deep - 1),
            Op::Conv(Conv::SignExtend, x) => self.range_from_how_it_is_made(x, true, at, deep - 1),
            Op::Conv(Conv::Cut, x) if self.whole(x) => self.range_from_how_it_is_made(x, signed, at, deep - 1),
            Op::Un(Un::Leading, x) => {
                let zeros = |n: i128| self.f.t(x).size() as i128 * 8 - (128 - n.leading_zeros() as i128);
                let r = self.range_from_how_it_is_made(x, false, at, deep - 1);
                (zeros(r.1), zeros(r.0))
            }
            Op::Un(Un::Trailing, x) => (0, self.f.t(x).size() as i128 * 8 - (self.range_from_how_it_is_made(x, false, at, deep - 1).0 > 0) as i128),
            Op::Un(Un::Ones, x) => (0, self.f.t(x).size() as i128 * 8),
            Op::Select(c, x, y) => {
                let (p, q) = (self.range_from_how_it_is_made(x, signed, at, deep - 1), self.range_from_how_it_is_made(y, signed, at, deep - 1));
                match self.f.op(c) {
                    Op::Cmp(cc, a, b) if (a, b) == (x, y) && cc == (if signed { Cc::GtS } else { Cc::GtU }) || (a, b) == (y, x) && cc == (if signed { Cc::LtS } else { Cc::LtU }) => (p.0.max(q.0), p.1.max(q.1)),
                    Op::Cmp(cc, a, b) if (a, b) == (x, y) && cc == (if signed { Cc::LtS } else { Cc::LtU }) || (a, b) == (y, x) && cc == (if signed { Cc::GtS } else { Cc::GtU }) => (p.0.min(q.0), p.1.min(q.1)),
                    _ => (p.0.min(q.0), p.1.max(q.1)),
                }
            }
            _ => all,
        };
        let only_fits_if_read_the_other_way_or_cut = r.0 < all.0 || r.1 > all.1;
        let is_never_made_as_the_program_stops = r.0 > r.1;
        if only_fits_if_read_the_other_way_or_cut || is_never_made_as_the_program_stops { all } else { r }
    }
    fn remembered_range(&mut self, a: Atom, at: Here) -> (i128, i128) {
        let k = a.v as usize * 2 + a.signed as usize;
        if self.index_of_range[k] == NONE {
            let r = self.range_from_how_it_is_made(a.v, a.signed, at, 4);
            self.index_of_range[k] = self.ranges.len() as u32;
            self.ranges.push(r);
        }
        self.ranges[self.index_of_range[k] as usize]
    }
    fn is_never_below_zero(&mut self, goal: &Sum, at: Here, deep: u32) -> bool {
        if goal.all().is_empty() {
            return goal.k >= 0;
        }
        let part = if goal.all().iter().any(|x| matches!(x.1, 1 | -1)) { 1 } else { goal.all().iter().fold(0, |a, x| greatest_common_divisor(a, (x.1 as i128).abs())) };
        let less;
        let goal = if part > 1 {
            let mut l = Sum { k: goal.k.div_euclid(part), ..*goal };
            l.parts[..l.n].iter_mut().for_each(|x| x.1 = (x.1 as i128 / part) as i64);
            less = l;
            &less
        } else {
            goal
        };
        if self.steps_left == 0 {
            return false;
        }
        self.steps_left -= 1;
        let mut least_from_ranges = Some(goal.k);
        for (a, n) in goal.all() {
            let r = self.remembered_range(*a, at);
            least_from_ranges = least_from_ranges.and_then(|l| l.checked_add(match n {
                1 => r.0,
                -1 => r.1.checked_neg()?,
                _ => (*n as i128).checked_mul(if *n > 0 { r.0 } else { r.1 })?,
            }));
        }
        if least_from_ranges.is_some_and(|l| l >= 0) {
            return true;
        }
        if deep == 0 {
            return false;
        }
        let goes_around_in_circles = self.taken_as_so.iter().any(|(b, s)| *b == BEING_ASKED && s.all() == goal.all() && s.k >= goal.k);
        if goes_around_in_circles {
            return false;
        }
        self.taken_as_so.push((BEING_ASKED, *goal));
        if self.shows_every_step {
            eprintln!("{:1$}{goal:?} >= 0 in {2} after {3}?", "", 20 - deep.min(20) as usize, at.block, at.after_steps);
        }
        let r = self.search(goal, at, deep);
        if self.shows_every_step {
            eprintln!("{:1$}{r}, {2} left", "", 20 - deep.min(20) as usize, self.steps_left);
        }
        self.taken_as_so.pop();
        r
    }
    fn follows(&mut self, goal: &Sum, w: What, at: Here, deep: u32) -> bool {
        let touches = |p: &Self, v: V| p.has_to_do_with(goal, v);
        match w {
            What::CameOut(c, yes) => {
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
                        Cc::Eq => self.follows_as_first_is_larger(goal, &q, &p, 0, at, deep) || self.follows_as_first_is_larger(goal, &p, &q, 0, at, deep),
                        Cc::LtS | Cc::LtU => self.follows_as_first_is_larger(goal, &q, &p, 1, at, deep),
                        Cc::LeS | Cc::LeU => self.follows_as_first_is_larger(goal, &q, &p, 0, at, deep),
                        Cc::GtS | Cc::GtU => self.follows_as_first_is_larger(goal, &p, &q, 1, at, deep),
                        Cc::GeS | Cc::GeU => self.follows_as_first_is_larger(goal, &p, &q, 0, at, deep),
                        Cc::Ne => {
                            [(&q, &p), (&p, &q)].into_iter().any(|(x, y)| {
                                let mut is_not_below = |d: &Sum| self.is_never_below_zero(d, at, deep - 1);
                                goal.all().iter().all(|a| x.count(a.0) - y.count(a.0) == a.1 as i128)
                                    && x.plus_times(y, -1).is_some_and(|d| d.less(1) == *goal && is_not_below(&d))
                            })
                        }
                    };
                    if ok {
                        return true;
                    }
                }
            }
            What::FirstIsLess(x, y) => {
                if touches(self, x) || touches(self, y) {
                    let (p, q) = (self.sum(x, false, at, 2.min(deep)), self.sum(y, false, at, 2.min(deep)));
                    return self.follows_as_first_is_larger(goal, &q, &p, 1, at, deep);
                }
            }
            What::Fits(v) => {
                let Op::CheckedBin(b, s, x, y, _) = self.f.op(v) else { return false };
                if b == Bin::Mul && self.f.as_int(y).is_none() || !(touches(self, x) || touches(self, y)) {
                    return false;
                }
                let (p, q) = (self.sum(x, s, at, 2.min(deep)), self.sum(y, s, at, 2.min(deep)));
                let Some(r) = sum_of_step(b, &p, &q) else { return false };
                let (low, high) = limits(self.f.t(v), s);
                return self.follows_as_first_is_larger(goal, &r, &Sum::int(low), 0, at, deep) || self.follows_as_first_is_larger(goal, &Sum::int(high), &r, 0, at, deep);
            }
        }
        false
    }
    fn follows_as_first_is_larger(&mut self, goal: &Sum, x: &Sum, y: &Sum, by: i128, at: Here, deep: u32) -> bool {
        let could_take_something_out = goal.all().iter().any(|(a, n)| {
            let m = x.count(*a) - y.count(*a);
            m != 0 && (*n > 0) == (m > 0)
        });
        could_take_something_out && x.plus_times(y, -1).is_some_and(|s| self.is_so_without(goal, &s.less(by), at, deep))
    }
    fn search(&mut self, goal: &Sum, at: Here, deep: u32) -> bool {
        if let Some(answer) = self.answer_from_tests_on_every_way_here(goal, at, deep) {
            return answer;
        }
        if let Some(ask) = self.zeros_as_how_large(goal, at) {
            return ask.is_some_and(|g| self.is_never_below_zero(&g, at, deep - 1));
        }
        self.is_so_from_how_a_number_is_made(goal, at, deep) || self.is_so_if_what_has_limits_is_at_its_limit(goal, at, deep) || self.is_so_on_every_way_in(goal, deep)
    }
    fn answer_from_tests_on_every_way_here(&mut self, goal: &Sum, at: Here, deep: u32) -> Option<bool> {
        let bits = goal.all().iter().fold(0, |b, a| b | 1 << (a.0.v & 63));
        for k in 0..self.so_on_this_way.len() {
            if self.steps_left == 0 {
                return Some(false);
            }
            if self.follows(goal, self.so_on_this_way[k], at, deep) {
                return Some(true);
            }
        }
        let (facts, mut seen) = (self.facts, self.so_on_this_way.len());
        let (mut b, mut to) = (at.block, at.after_steps);
        loop {
            for x in facts[b as usize].iter().rev().filter(|x| x.after_steps <= to) {
                if self.steps_left == 0 {
                    return Some(false);
                }
                seen += 1;
                if x.bits & bits != 0 && self.follows(goal, x.what, at, deep) {
                    return Some(true);
                }
            }
            if b == 0 || seen > 60 {
                break;
            }
            b = self.over.nearest[b as usize];
            to = u32::MAX;
        }
        None
    }
    fn zeros_as_how_large(&mut self, goal: &Sum, at: Here) -> Option<Option<Sum>> {
        let [(a, n)] = *goal.all() else { return None };
        let n = n as i128;
        let Op::Un(u @ (Un::Leading | Un::Trailing), x) = self.f.op(a.v) else { return None };
        let bits = self.f.t(x).size() as i128 * 8;
        let x = self.sum(x, false, at, 2);
        Some(match (u, n > 0) {
            (Un::Leading, true) => {
                let at_least = (-goal.k + n - 1).div_euclid(n);
                if (1..=bits).contains(&at_least) { Sum::int((1 << (bits - at_least)) - 1).plus_times(&x, -1) } else { None }
            }
            (_, false) => {
                let at_most = goal.k.div_euclid(-n);
                if !(0..bits).contains(&at_most) || u == Un::Trailing && at_most != bits - 1 {
                    None
                } else {
                    Some(x.less(if u == Un::Leading { 1 << (bits - 1 - at_most) } else { 1 }))
                }
            }
            _ => None,
        })
    }
    fn is_so_from_how_a_number_is_made(&mut self, goal: &Sum, at: Here, deep: u32) -> bool {
        for (a, n) in goal.all() {
            let (a, n) = (*a, *n as i128);
            let mine = Sum::one(a);
            let known: Vec<Sum> = match self.f.op(a.v) {
                Op::Bin(Bin::And, x, y) if !a.signed => [x, y].into_iter().filter_map(|x| self.sum(x, false, at, 2).plus_times(&mine, -1)).collect(),
                Op::Bin(b @ (Bin::ShrU | Bin::DivU), x, y) if !a.signed => {
                    let Some(d) = self.f.as_int(y) else { continue };
                    let d = if b == Bin::ShrU { 1i128 << (d as u64 & (self.f.t(a.v).size() * 8 - 1)) } else { cut(d, self.f.t(a.v)) as i128 };
                    let x = self.sum(x, false, at, 2);
                    let Some(low) = x.plus_times(&mine, -d) else { continue };
                    let Some(high) = mine.times(d).and_then(|m| m.plus_times(&x, -1)) else { continue };
                    let round = Sum { k: high.k + d - 1, ..high };
                    vec![low, round]
                }
                Op::Bin(Bin::RemU, x, y) if !a.signed => {
                    let (x, y) = (self.sum(x, false, at, 2), self.sum(y, false, at, 2));
                    let less_than_what_it_is_divided_by = y.plus_times(&mine, -1).map(|y| y.less(1));
                    [x.plus_times(&mine, -1), less_than_what_it_is_divided_by].into_iter().flatten().collect()
                }
                Op::Conv(Conv::Cut, x) if !a.signed && self.whole(x) => self.sum(x, false, at, 2).plus_times(&mine, -1).into_iter().collect(),
                Op::Select(c, x, y) => {
                    let mut is_so_for_both = true;
                    for (v, yes) in [(x, true), (y, false)] {
                        let s = self.sum(v, a.signed, at, 2);
                        let Some(g) = goal.plus_times(&mine, -n).and_then(|g| g.plus_times(&s, n)) else { is_so_for_both = false; break };
                        self.so_on_this_way.push(What::CameOut(c, yes));
                        let ok = self.is_never_below_zero(&g, at, deep - 1);
                        self.so_on_this_way.pop();
                        if !ok {
                            is_so_for_both = false;
                            break;
                        }
                    }
                    if is_so_for_both {
                        return true;
                    }
                    continue;
                }
                _ => continue,
            };
            for s in known {
                if self.is_so_without(goal, &s, at, deep) {
                    return true;
                }
            }
        }
        false
    }
    fn is_so_if_what_has_limits_is_at_its_limit(&mut self, goal: &Sum, at: Here, deep: u32) -> bool {
        for (a, n) in goal.all() {
            if goal.all().len() > 1 && !matches!(self.f.op(a.v), Op::Param(_)) {
                let (r, all) = (self.remembered_range(*a, at), limits(self.f.t(a.v), a.signed));
                let limit = if *n > 0 { r.0 } else { r.1 };
                if r != all || self.f.t(a.v).size() < 4 {
                    let rest = goal.plus_times(&Sum::one(*a), -(*n as i128)).and_then(|g| g.plus_times(&Sum::int(limit), *n as i128));
                    if rest.is_some_and(|g| self.is_never_below_zero(&g, at, deep - 1)) {
                        return true;
                    }
                }
            }
        }
        false
    }
    fn has_to_do_with(&self, goal: &Sum, v: V) -> bool {
        self.comes_from(goal, v, STEPS_TO_LOOK_BACK)
    }
    fn comes_from(&self, goal: &Sum, v: V, deep: u32) -> bool {
        goal.all().iter().any(|a| a.0.v == v)
            || deep > 0
                && match self.f.op(v) {
                    Op::Bin(_, x, y) | Op::CheckedBin(_, _, x, y, _) => self.comes_from(goal, x, deep - 1) || self.comes_from(goal, y, deep - 1),
                    Op::Conv(_, x) => self.comes_from(goal, x, deep - 1),
                    _ => false,
                }
    }
    fn is_so_without(&mut self, goal: &Sum, known: &Sum, at: Here, deep: u32) -> bool {
        for (a, n) in goal.all() {
            let Some((_, m)) = known.all().iter().find(|x| x.0 == *a) else { continue };
            let (n, m) = (*n as i128, *m as i128);
            if (n > 0) != (m > 0) {
                continue;
            }
            let times = if n % m == 0 { 1 } else { m.abs() };
            let as_the_numbers_are_whole = times - 1;
            let Some(same_goal) = goal.times(times).map(|g| Sum { k: g.k + as_the_numbers_are_whole, ..g }) else { continue };
            if let Some(rest) = same_goal.plus_times(known, -(n * times / m)) {
                return self.is_never_below_zero(&rest, at, deep - 1);
            }
        }
        false
    }
    fn is_so_on_every_way_in(&mut self, goal: &Sum, deep: u32) -> bool {
        let mut last_that_gives_a_value = NONE;
        for (a, _) in goal.all() {
            let h = self.home[a.v as usize];
            if h == NONE || h == 0 {
                continue;
            }
            if last_that_gives_a_value == NONE || self.over.dominates(last_that_gives_a_value, h) {
                last_that_gives_a_value = h;
            }
        }
        let at = last_that_gives_a_value;
        if at == NONE || !goal.all().iter().any(|a| self.home[a.0.v as usize] == at && matches!(self.f.op(a.0.v), Op::Param(_))) {
            return false;
        }
        if goal.all().iter().any(|a| self.home[a.0.v as usize] == at && !matches!(self.f.op(a.0.v), Op::Param(_))) {
            return false;
        }
        let was_so_the_time_before = self.taken_as_so.iter().any(|t| t.0 == at && t.1.all() == goal.all() && t.1.k <= goal.k);
        if was_so_the_time_before {
            return true;
        }
        if self.taken_as_so.iter().filter(|t| t.0 != BEING_ASKED).count() > 3 {
            return false;
        }
        self.taken_as_so.push((at, *goal));
        let hidden: Vec<(B, Sum)> = self.taken_as_so.iter().filter(|t| t.0 == BEING_ASKED).copied().collect();
        self.taken_as_so.retain(|t| t.0 != BEING_ASKED);
        let so_another_time = std::mem::take(&mut self.so_on_this_way);
        let (f, over) = (self.f, self.over);
        let (mut ok, mut before) = (true, NONE);
        'all: for q in over.before[at as usize].iter().filter(|q| std::mem::replace(&mut before, **q) != **q) {
            let end = Here { block: *q, after_steps: u32::MAX };
            let e = &f.blocks[*q as usize].end;
            for (k, t) in e.targets().enumerate().filter(|t| t.1.b == at) {
                if let End::If(c, ..) = e {
                    self.so_on_this_way.push(What::CameOut(*c, k == 0));
                }
                let mut g = Some(Sum::int(goal.k));
                for (a, n) in goal.all() {
                    let s = match f.op(a.v) {
                        Op::Param(i) if self.home[a.v as usize] == at => self.sum(t.args[i as usize], a.signed, end, 3),
                        _ => self.sum(a.v, a.signed, end, 1),
                    };
                    g = g.and_then(|g| g.plus_times(&s, *n as i128));
                }
                ok = g.is_some_and(|g| self.is_never_below_zero(&g, end, deep - 1));
                self.so_on_this_way.clear();
                if !ok {
                    break 'all;
                }
            }
        }
        self.so_on_this_way = so_another_time;
        self.taken_as_so.pop();
        self.taken_as_so.extend(hidden);
        ok
    }
    fn always_comes_out(&mut self, c: Cc, x: V, y: V, at: Here) -> Option<bool> {
        if !self.whole(x) {
            return None;
        }
        let signed = matches!(c, Cc::LtS | Cc::LeS | Cc::GtS | Cc::GeS);
        let (p, q) = (self.sum(x, signed, at, 3), self.sum(y, signed, at, 3));
        let up = q.plus_times(&p, -1)?;
        let down = p.plus_times(&q, -1)?;
        let mut ask = |s: Sum| {
            self.steps_left = 120;
            self.is_never_below_zero(&s, at, 9)
        };
        match c {
            Cc::LtS | Cc::LtU => if ask(up.less(1)) { Some(true) } else if ask(down) { Some(false) } else { None },
            Cc::GeS | Cc::GeU => if ask(up.less(1)) { Some(false) } else if ask(down) { Some(true) } else { None },
            Cc::GtS | Cc::GtU => if ask(down.less(1)) { Some(true) } else if ask(up) { Some(false) } else { None },
            Cc::LeS | Cc::LeU => if ask(down.less(1)) { Some(false) } else if ask(up) { Some(true) } else { None },
            Cc::Eq | Cc::Ne => if ask(up.less(1)) || ask(down.less(1)) { Some(c == Cc::Ne) } else { None },
        }
    }
    fn always_fits(&mut self, b: Bin, signed: bool, v: V, x: V, y: V, at: Here) -> bool {
        let t = self.f.t(v);
        let (low, high) = limits(t, signed);
        self.steps_left = 160;
        let (rx, ry) = (self.range_from_how_it_is_made(x, signed, at, 6), self.range_from_how_it_is_made(y, signed, at, 6));
        let r = ends_of_result(b, rx, ry);
        if r.0 >= low && r.1 <= high {
            return true;
        }
        let (p, q) = (self.sum(x, signed, at, 3), self.sum(y, signed, at, 3));
        if let Some(r) = sum_of_step(b, &p, &q) {
            return self.fits(&r, low, high, at, 6);
        }
        let (lower_x, lower_y) = (self.lower_most_by_tests(x, rx, at), self.lower_most_by_tests(y, ry, at));
        let r = ends_of_result(b, lower_x, lower_y);
        r.0 >= low && r.1 <= high
    }
    fn lower_most_by_tests(&mut self, v: V, r: (i128, i128), at: Here) -> (i128, i128) {
        if r.0 < 0 {
            return r;
        }
        let s = self.sum(v, false, at, 3);
        for bits in [8, 12, 16, 24, 32, 40, 48] {
            if 1 << bits > r.1 {
                break;
            }
            self.steps_left = 40;
            if let Some(g) = Sum::int((1 << bits) - 1).plus_times(&s, -1) {
                if self.is_never_below_zero(&g, at, 5) {
                    return (r.0, (1 << bits) - 1);
                }
            }
        }
        r
    }
}
fn greatest_common_divisor(a: i128, b: i128) -> i128 {
    if b == 0 { a } else { greatest_common_divisor(b, a % b) }
}
fn sum_of_step(b: Bin, x: &Sum, y: &Sum) -> Option<Sum> {
    match b {
        Bin::Add => x.plus_times(y, 1),
        Bin::Sub => x.plus_times(y, -1),
        Bin::Mul if y.all().is_empty() => x.times(y.k),
        Bin::Mul if x.all().is_empty() => y.times(x.k),
        _ => None,
    }
}
pub fn leave_out_what_never_fails(f: &mut Watched, outside: Option<&dyn Facts>) -> bool {
    if !f.has_contract_or_proof && outside.is_none() && !f.blocks.iter().flat_map(|b| &b.all).any(|i| matches!(f.op(*i), Op::StopIf(..) | Op::StopUnlessLess(..) | Op::CheckedBin(..))) {
        return false;
    }
    let over = f.over();
    let mut home = vec![NONE; f.all.len()];
    let known = |after_steps: u32, what: What| Fact { after_steps, what, bits: bits_of_fact(f, what) };
    let mut facts: Vec<Vec<Fact>> = (0..f.blocks.len()).map(|_| vec![]).collect();
    for b in &over.order {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *b);
        let l = &mut facts[*b as usize];
        if let [q] = over.before[*b as usize][..] {
            if let End::If(c, x, y) = &f.blocks[q as usize].end {
                if x.b != y.b {
                    l.push(known(0, What::CameOut(*c, x.b == *b)));
                }
            }
        }
        for (k, i) in x.all.iter().enumerate() {
            let at = k as u32 + 1;
            match f.op(*i) {
                Op::StopIf(c, ..) => l.push(known(at, What::CameOut(c, false))),
                Op::StopUnlessLess(x, y, _) => l.push(known(at, What::FirstIsLess(x, y))),
                Op::CheckedBin(..) => l.push(known(at, What::Fits(*i))),
                _ => {}
            }
        }
    }
    let mut found: Vec<(V, Op)> = vec![];
    let mut ends: Vec<(B, V, bool)> = vec![];
    let mut cannot_fail: Set<V> = Set::default();
    let mut always: Map<B, bool> = Map::default();
    let known = outside.map_or(vec![], |k| spans(f, &over, k, &mut |x| match x {
        See::Sure(v) => drop(cannot_fail.insert(v)),
        See::Always(b, r) => drop(always.insert(b, r)),
        _ => {}
    }));
    let mut p = Prover { f, over: &over, home, facts: &facts, steps_left: 0, taken_as_so: vec![], so_on_this_way: vec![], if_never_cut: Map::default(), index_of_range: vec![NONE; f.all.len() * 2], ranges: vec![], known_of_program: known, shows_every_step: SHOW_EVERY_STEP.get() };
    for b in &over.order {
        let (b, x) = (*b, &f.blocks[*b as usize]);
        if x.cold {
            continue;
        }
        for (k, i) in x.all.iter().enumerate() {
            let at = Here { block: b, after_steps: k as u32 };
            if cannot_fail.contains(i) {
                found.push((*i, if let Op::CheckedBin(b, _, x, y, _) = f.op(*i) { Op::Bin(b, x, y) } else { Op::Gone }));
                continue;
            }
            match f.op(*i) {
                Op::StopUnlessLess(x, y, _) => {
                    if p.always_comes_out(Cc::LtU, x, y, at) == Some(true) {
                        found.push((*i, Op::Gone));
                    }
                }
                Op::StopIf(c, what, _) if what != CANNOT_FAIL => {
                    if let Op::Cmp(cc, x, y) = f.op(c) {
                        if p.always_comes_out(cc, x, y, at) == Some(false) {
                            found.push((*i, Op::Gone));
                        }
                    }
                }
                Op::CheckedBin(b, s, x, y, _) => {
                    if p.always_fits(b, s, *i, x, y, at) {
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
                let is_nearly_never_found = matches!(cc, Cc::Eq | Cc::Ne) && f.as_int(y).is_none();
                if !f.has_contract_or_proof && is_nearly_never_found {
                    continue;
                }
                if let Some(r) = p.always_comes_out(cc, x, y, Here { block: b, after_steps: u32::MAX }) {
                    ends.push((b, *c, r));
                }
            }
        }
    }
    let more = !found.is_empty() || !ends.is_empty();
    if cfg!(feature = "doubt") {
        check_when_it_runs(f.to_change(), &found, &ends);
        return false;
    }
    if !more && !f.blocks.iter().any(|b| b.all.iter().any(|v| f.op(*v) == Op::Gone)) {
        return false;
    }
    let f = f.to_change();
    if f.has_contract_or_proof {
        keep_as_sure_to_show_the_rest(f, &mut found, &ends);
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

fn keep_as_sure_to_show_the_rest(f: &mut Func, found: &mut [(V, Op)], ends: &[(B, V, bool)]) {
    for (b, c, r) in ends {
        let c = if *r {
            let one = f.int(T::I8, 1);
            let n = f.add(Op::Bin(Bin::Xor, *c, one), T::I8);
            f.blocks[*b as usize].all.push(n);
            n
        } else {
            *c
        };
        let k = f.add(Op::StopIf(c, CANNOT_FAIL, Span(0)), T::No);
        f.blocks[*b as usize].all.push(k);
    }
    for (v, op) in found {
        if let Op::StopIf(c, _, at) = f.op(*v) {
            *op = Op::StopIf(c, CANNOT_FAIL, at);
        }
    }
}

pub fn check_spans_when_it_runs(f: &mut Func, k: &dyn Facts) {
    let known = spans(f, &Dominators::new(f), k, &mut |_| {});
    let mut place_in_source_nearby = Span(0);
    for b in 0..f.blocks.len() {
        let old = std::mem::take(&mut f.blocks[b].all);
        let (mut new, mut todo) = (vec![], f.blocks[b].params.clone());
        for i in old {
            place_in_source_nearby = match f.op(i) {
                Op::StopIf(_, _, at) | Op::StopUnlessLess(_, _, at) | Op::CheckedBin(_, _, _, _, at) if at != Span(0) => at,
                Op::Call(c) => f.calls[c as usize].at,
                _ => place_in_source_nearby,
            };
            let has_to_come_right_after_the_call = matches!(f.op(i), Op::SecondResult(_));
            if !has_to_come_right_after_the_call {
                todo.drain(..).for_each(|v| check_span_when_it_runs(f, v, known[v as usize], place_in_source_nearby, &mut new));
            }
            new.push(i);
            todo.push(i);
        }
        todo.drain(..).for_each(|v| check_span_when_it_runs(f, v, known[v as usize], place_in_source_nearby, &mut new));
        f.blocks[b].all = new;
    }
}
fn check_span_when_it_runs(f: &mut Func, v: V, s: Span, at: frde_base::Span, new: &mut Vec<V>) {
    let t = f.t(v);
    if t.is_float() || t == T::No {
        return;
    }
    let all = Span::all(t);
    for (c, n, any) in [(Cc::LtU, s.u.0 as i64, all.u.0 as i64), (Cc::GtU, s.u.1 as i64, all.u.1 as i64), (Cc::LtS, s.s.0, all.s.0), (Cc::GtS, s.s.1, all.s.1)] {
        if n != any {
            let n = f.int(t, n);
            let c = f.add(Op::Cmp(c, v, n), T::I8);
            let k = f.add(Op::StopIf(c, 12, at), T::No);
            new.extend([c, k]);
        }
    }
}
fn check_when_it_runs(f: &mut Func, found: &[(V, Op)], ends: &[(B, V, bool)]) {
    let found: Map<V, Op> = found.iter().copied().collect();
    for b in 0..f.blocks.len() {
        let old = std::mem::take(&mut f.blocks[b].all);
        let mut new = vec![];
        for i in old {
            if found.contains_key(&i) {
                let (c, at) = match f.op(i) {
                    Op::CheckedBin(b, s, x, y, at) => (Some(Op::Overflows(b, s, x, y)), at),
                    Op::StopUnlessLess(x, y, at) => (Some(Op::Cmp(Cc::GeU, x, y)), at),
                    Op::StopIf(c, _, at) => {
                        f.all[i as usize].op = Op::StopIf(c, 12, at);
                        (None, at)
                    }
                    _ => unreachable!(),
                };
                if let Some(c) = c {
                    let c = f.add(c, T::I8);
                    let k = f.add(Op::StopIf(c, 12, at), T::No);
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
        let k = f.add(Op::StopIf(c, 12, Span(0)), T::No);
        f.blocks[*b as usize].all.push(k);
    }
}
