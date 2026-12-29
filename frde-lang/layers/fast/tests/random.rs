//! Random functions have to do the same before and after they are made fast: random [how many] [first seed].
//! Each is made in a way that it can't do anything that no function may do, whatever it's given.
//! `tests/web/random.rs` of the compiler takes the same ones, and `more`, for what makes instructions of them.
use frde_base::Span;
use frde_fast::*;
use frde_ir::*;

pub struct Dice(pub u64);
impl Dice {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    pub fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    pub fn number(&mut self) -> i64 {
        match self.below(5) {
            0 => self.below(4) as i64 - 1,
            1 => 1 << self.below(64),
            2 => (1i64 << self.below(63)) - 1,
            3 => self.next() as i64,
            _ => self.below(100) as i64,
        }
    }
}
const INTS: [T; 4] = [T::I8, T::I16, T::I32, T::I64];
/// How much is behind each address that a function gets, and in each slot.
pub const ROOM: u32 = 32;

struct Make<'a> {
    d: &'a mut Dice,
    f: Func,
    b: usize,
    /// What is worked out on every way to here.
    has: Vec<V>,
    /// Those that lead to `ROOM` bytes.
    at: Vec<V>,
    /// How many of these functions can be called.
    others: u32,
    left: usize,
    /// Also what `fast` never makes, or what isn't its business.
    more: bool,
    /// Where it read or wrote before. What was there is what others like to remember.
    places: Vec<(V, i32)>,
    /// Numbers that are in it already. Next to those is where things change.
    numbers: Vec<i64>,
}
impl Make<'_> {
    fn put(&mut self, op: Op, t: T) -> V {
        let v = self.f.add(op, t);
        self.f.blocks[self.b].all.push(v);
        if t != T::No {
            self.has.push(v);
        }
        v
    }
    fn block(&mut self) -> usize {
        self.f.blocks.push(Block { params: vec![], all: vec![], end: End::Never, cold: false });
        self.f.blocks.len() - 1
    }
    fn param(&mut self, b: usize, t: T) -> V {
        let v = self.f.add(Op::Param(self.f.blocks[b].params.len() as u32), t);
        self.f.blocks[b].params.push(v);
        v
    }
    fn any(&mut self, t: T) -> V {
        let all: Vec<V> = self.has.iter().copied().filter(|v| self.f.t(*v) == t).collect();
        if all.is_empty() || self.d.chance(20) {
            let mut n = self.d.number();
            if !self.numbers.is_empty() && self.d.chance(50) {
                n = self.numbers[self.d.below(self.numbers.len())].wrapping_add(self.d.below(3) as i64 - 1);
            }
            self.numbers.push(n);
            return self.f.int(t, n);
        }
        // Mostly what was made last, so that things build on each other.
        let near = if self.d.chance(60) { all.len().min(4) } else { all.len() };
        all[all.len() - 1 - self.d.below(near)]
    }
    fn int(&mut self) -> T {
        INTS[self.d.below(4)]
    }
    fn truth(&mut self) -> V {
        let t = self.int();
        let (x, y) = (self.any(t), self.any(t));
        use Cc::*;
        let c = [Eq, Ne, LtS, LeS, GtS, GeS, LtU, LeU, GtU, GeU][self.d.below(10)];
        self.put(Op::Cmp(c, x, y), T::I8)
    }
    /// An address with room for this type, and how far behind it.
    fn place(&mut self, t: T) -> (V, i32) {
        let size = t.size() as i32;
        if !self.places.is_empty() && self.d.chance(60) {
            let (p, o) = self.places[self.places.len() - 1 - self.d.below(self.places.len().min(4))];
            return (p, (o + self.d.below(9) as i32 - 4).clamp(0, ROOM as i32 - size));
        }
        let p = self.at[self.d.below(self.at.len())];
        let n = ROOM / t.size() as u32;
        if self.d.chance(60) {
            let o = self.d.below(n as usize) as i32 * size;
            self.places.push((p, o));
            return (p, o);
        }
        // One of a list, by a number that isn't known.
        let i = self.any(T::I64);
        let most = self.f.int(T::I64, n as i64 - 1);
        let i = self.put(Op::Bin(Bin::And, i, most), T::I64);
        let size = self.f.int(T::I64, t.size() as i64);
        let o = self.put(Op::Bin(Bin::Mul, i, size), T::I64);
        let p = self.f.add(Op::Bin(Bin::Add, p, o), T::I64);
        self.f.blocks[self.b].all.push(p);
        (p, 0)
    }
    /// Fractions only lead to other numbers where all that aren't one are the same.
    fn fraction(&mut self) {
        let t = [T::F32, T::F64][self.d.below(2)];
        let from = self.int();
        let n = self.any(from);
        let x = self.put(Op::Conv(Conv::ToF, n), t);
        let y = self.any(t);
        use Bin::*;
        let k = self.d.below(6);
        let (op, to) = match self.d.below(6) {
            0 | 1 => (Op::Bin([Add, Sub, Mul, DivS, Min, Max][k], x, y), t),
            2 => (Op::Un([Un::Neg, Un::Sqrt, Un::Round(0), Un::Round(1), Un::Round(2), Un::Round(3)][k], y), t),
            3 => (Op::Conv(Conv::ToI, y), [T::I32, T::I64][k % 2]),
            4 => (Op::Conv(Conv::FtoF, y), if t == T::F32 { T::F64 } else { T::F32 }),
            _ => (Op::Cmp([Cc::Eq, Cc::Ne, Cc::LtS, Cc::LeS, Cc::GtS, Cc::GeS][k], x, y), T::I8),
        };
        self.put(op, to);
    }
    fn other(&mut self) {
        let t = self.int();
        let x = self.any(t);
        match self.d.below(12) {
            0 if t != T::I8 => { self.put(Op::Un(Un::Swap, x), t); }
            1 => { self.put(Op::Hide(x), t); }
            2 | 3 => {
                let (p, o) = self.place(t);
                let o = self.f.int(T::I64, o as i64);
                let p = self.f.add(Op::Bin(Bin::Add, p, o), T::I64);
                self.f.blocks[self.b].all.push(p);
                if self.d.chance(50) { self.put(Op::Look(p), t); } else { self.put(Op::Put(p, x), T::No); }
            }
            4 if self.d.chance(20) => {
                let c = self.truth();
                self.put(Op::Check(c, 4, Span(0)), T::No);
            }
            5 => {
                let (p, q) = (self.at[self.d.below(self.at.len())], self.at[self.d.below(self.at.len())]);
                let n = self.d.below(ROOM as usize) as u32 + 1;
                self.put(Op::Copy(p, q, n), T::No);
            }
            6 => {
                // Any numbers, so this often doesn't fit.
                let (b, s, y) = ([Bin::Add, Bin::Sub, Bin::Mul][self.d.below(3)], self.d.chance(50), self.any(t));
                if self.d.chance(20) { self.put(Op::Over(b, s, x, y, Span(0)), t); } else { self.put(Op::Spills(b, s, x, y), T::I8); }
            }
            7 | 8 => {
                // Right next to where a product stops fitting.
                let (n, s) = (sign(self.d.number(), t), self.d.chance(50));
                let by = self.d.below(3) as i64 - 1;
                let most = if !s { (cut(-1, t) / cut(n, t).max(1)) as i64 } else {
                    let end = if self.d.chance(50) { i64::MAX } else { i64::MIN } >> (64 - t.size() * 8);
                    end.wrapping_div(if n == 0 { 1 } else { n })
                };
                let (x, y) = (self.f.int(t, most.wrapping_add(by)), self.f.int(t, n));
                let (mut x, mut y) = if self.d.chance(50) { (x, y) } else { (y, x) };
                if self.d.chance(50) {
                    // Then it isn't known that it's a constant.
                    (x, y) = (self.put(Op::Hide(x), t), self.put(Op::Hide(y), t));
                }
                self.put(Op::Spills(Bin::Mul, s, x, y), T::I8);
            }
            _ => self.fraction(),
        }
    }
    /// Puts what was made since then into one number, so that it matters whether it's right.
    fn mix(&mut self, since: usize) {
        let sum = self.f.add(Op::Slot(0, 0), T::I64);
        let by = self.f.int(T::I64, 31);
        for v in self.has[since.min(self.has.len())..].to_vec() {
            if self.d.chance(40) {
                continue;
            }
            let t = self.f.t(v);
            let n = if t.is_float() {
                // With some of what is behind the point.
                let much = self.f.int(T::I32, 1024);
                let much = self.put(Op::Conv(Conv::ToF, much), t);
                let v = self.put(Op::Bin(Bin::Mul, v, much), t);
                self.put(Op::Conv(Conv::ToI, v), T::I64)
            } else if t == T::I64 { v } else {
                let c = if self.d.chance(50) { Conv::Zero } else { Conv::Sign };
                self.put(Op::Conv(c, v), T::I64)
            };
            let was = self.put(Op::Load(sum, 0), T::I64);
            let was = self.put(Op::Bin(Bin::Mul, was, by), T::I64);
            let now = self.put(Op::Bin(Bin::Xor, was, n), T::I64);
            self.put(Op::Store(sum, 0, now), T::No);
        }
    }
    fn step(&mut self) {
        if self.more && self.d.chance(20) {
            return self.other();
        }
        let t = self.int();
        let (x, y) = (self.any(t), self.any(t));
        use Bin::*;
        match self.d.below(19) {
            0..=3 => {
                let b = [Add, Sub, Mul, And, Or, Xor][self.d.below(6)];
                self.put(Op::Bin(b, x, y), t);
            }
            4 => {
                let b = [Shl, ShrS, ShrU, Rol, HighU, HighS][self.d.below(6)];
                self.put(Op::Bin(b, x, y), t);
            }
            5 => {
                // Not zero, and not -1, with which the smallest number would not fit.
                let one = self.f.int(t, 1);
                let few = self.f.int(t, 63);
                let y = self.put(Op::Bin(And, y, few), t);
                let y = self.put(Op::Bin(Add, y, one), t);
                let known = self.d.below(60) as i64 + 2;
                let y = if self.d.chance(50) { self.f.int(t, known) } else { y };
                let b = [DivS, DivU, RemS, RemU][self.d.below(4)];
                self.put(Op::Bin(b, x, y), t);
            }
            6 => {
                let u = [Un::Neg, Un::Not, Un::Leading, Un::Trailing, Un::Ones][self.d.below(5)];
                self.put(Op::Un(u, x), t);
            }
            7 => {
                let to = self.int();
                let c = if to.size() < t.size() { Conv::Cut } else if self.d.chance(50) { Conv::Zero } else { Conv::Sign };
                if to != t {
                    self.put(Op::Conv(c, x), to);
                }
            }
            8 => {
                let c = self.truth();
                self.put(Op::Select(c, x, y), t);
            }
            9 => {
                let (b, s) = ([Add, Sub, Mul][self.d.below(3)], self.d.chance(50));
                self.put(Op::Spills(b, s, x, y), T::I8);
            }
            10 => {
                // Small numbers, so that it mostly fits.
                let few = self.f.int(t, 15);
                let (x, y) = (self.put(Op::Bin(And, x, few), t), self.put(Op::Bin(And, y, few), t));
                let kinds = if self.d.chance(10) { 3 } else { 2 };
                let (b, s) = ([Add, Mul, Sub][self.d.below(kinds)], self.d.chance(50));
                self.put(Op::Over(b, s, x, y, Span(0)), t);
            }
            11 => {
                let most = self.f.int(T::I64, self.d.0 as i64 & 63 | 16);
                let few = self.f.int(T::I64, 15);
                let i = self.any(T::I64);
                let i = self.put(Op::Bin(And, i, few), T::I64);
                self.put(Op::Bound(i, most, Span(0)), T::No);
            }
            12 | 13 => {
                let (p, o) = self.place(t);
                self.put(Op::Load(p, o), t);
            }
            14 | 15 => {
                let (p, o) = self.place(t);
                self.put(Op::Store(p, o, x), T::No);
            }
            _ if self.others > 0 => {
                let g = self.d.below(self.others as usize) as Gid;
                let (p, q) = (self.at[self.d.below(self.at.len())], self.at[self.d.below(self.at.len())]);
                let args = vec![self.any(T::I64), self.any(T::I32), p, q];
                self.f.calls.push(Call { to: Callee::Global(g), args, rets: (T::I64, T::No), abi: Abi::Own, never: false, does: Does::ALL, at: Span(0) });
                let c = self.put(Op::Call(self.f.calls.len() as u32 - 1), T::I64);
                if self.more {
                    self.f.calls.last_mut().unwrap().rets.1 = SECOND;
                    self.put(Op::Second(c), SECOND);
                }
            }
            _ => {
                let (p, q) = (self.at[self.d.below(self.at.len())], self.at[self.d.below(self.at.len())]);
                // They are apart, or the same.
                self.put(Op::Copy(p, q, ROOM), T::No);
            }
        }
    }
    fn some(&mut self, deep: usize) {
        let had = self.has.len();
        self.all(deep);
        if self.more {
            self.mix(had);
        }
    }
    fn all(&mut self, deep: usize) {
        for _ in 0..self.d.below(6) + 1 {
            if self.left == 0 {
                return;
            }
            self.left -= 1;
            match self.d.below(10) {
                0 if deep > 0 => self.fork(deep - 1),
                1 if deep > 0 => self.around(deep - 1),
                2 if deep > 0 && self.more => if self.d.chance(70) { self.choose(deep - 1) } else { self.tangle(deep - 1) },
                _ => self.step(),
            }
        }
    }
    fn fork(&mut self, deep: usize) {
        let c = self.truth();
        let t = self.int();
        let (a, b, end) = (self.block(), self.block(), self.block());
        self.f.blocks[self.b].end = End::If(c, To::new(a as B), To::new(b as B));
        let n = self.has.len();
        for b in [a, b] {
            self.b = b;
            self.some(deep);
            let v = self.any(t);
            self.f.blocks[self.b].end = End::Goto(To { b: end as B, args: vec![v] });
            self.has.truncate(n);
        }
        let v = self.param(end, t);
        self.has.push(v);
        self.b = end;
    }
    /// One of a few, by a number.
    fn choose(&mut self, deep: usize) {
        let (t, u) = (self.int(), self.int());
        let few = self.f.int(t, 7);
        let v = self.any(t);
        // Sometimes near each other, and sometimes far apart.
        let c = if self.d.chance(70) { self.put(Op::Bin(Bin::And, v, few), t) } else { v };
        let mut keys: Vec<i64> = (0..1 + self.d.below(7)).map(|k| if self.d.chance(80) { k as i64 } else { sign(self.d.number(), t) }).collect();
        keys.sort_unstable();
        keys.dedup();
        let ways: Vec<usize> = (0..keys.len() + 1).map(|_| self.block()).collect();
        let end = self.block();
        let to = |k: usize| To::new(ways[k] as B);
        self.f.blocks[self.b].end = End::Switch(c, keys.iter().enumerate().map(|(k, n)| (*n, to(k))).collect(), to(keys.len()));
        let n = self.has.len();
        for b in ways {
            self.b = b;
            self.some(deep);
            let v = self.any(u);
            self.f.blocks[self.b].end = End::Goto(To { b: end as B, args: vec![v] });
            self.has.truncate(n);
        }
        let v = self.param(end, u);
        self.has.push(v);
        self.b = end;
    }
    /// Two that lead to each other, and both can be the first: that's no loop with a start.
    fn tangle(&mut self, deep: usize) {
        let c = self.truth();
        let (a, b, end) = (self.block(), self.block(), self.block());
        let (zero, one) = (self.f.int(T::I64, 0), self.f.int(T::I64, 1));
        let most = self.d.below(9) as i64;
        let most = self.f.int(T::I64, most);
        self.f.blocks[self.b].end = End::If(c, To { b: a as B, args: vec![zero] }, To { b: b as B, args: vec![zero] });
        let n = self.has.len();
        for (me, next) in [(a, b), (b, a)] {
            let i = self.param(me, T::I64);
            self.b = me;
            self.has.push(i);
            self.some(deep);
            let c = self.put(Op::Cmp(Cc::LtU, i, most), T::I8);
            let i = self.put(Op::Bin(Bin::Add, i, one), T::I64);
            self.f.blocks[self.b].end = End::If(c, To { b: next as B, args: vec![i] }, To::new(end as B));
            self.has.truncate(n);
        }
        self.b = end;
    }
    /// A loop that counts, so that it's over at some time, and has something else that comes around with it.
    fn around(&mut self, deep: usize) {
        let t = self.int();
        let (head, body, end) = (self.block(), self.block(), self.block());
        let (zero, one) = (self.f.int(T::I64, 0), self.f.int(T::I64, 1));
        let most = if self.d.chance(50) { let n = self.d.below(12) as i64; self.f.int(T::I64, n) } else {
            let (v, few) = (self.any(T::I64), self.f.int(T::I64, 15));
            self.put(Op::Bin(Bin::And, v, few), T::I64)
        };
        let start = self.any(t);
        self.f.blocks[self.b].end = End::Goto(To { b: head as B, args: vec![zero, start] });
        let (i, v) = (self.param(head, T::I64), self.param(head, t));
        self.b = head;
        self.has.extend([i, v]);
        let c = self.put(Op::Cmp(Cc::LtU, i, most), T::I8);
        self.f.blocks[head].end = End::If(c, To::new(body as B), To::new(end as B));
        let n = self.has.len();
        self.b = body;
        self.some(deep);
        let next = self.any(t);
        let i = self.put(Op::Bin(Bin::Add, i, one), T::I64);
        self.f.blocks[self.b].end = End::Goto(To { b: head as B, args: vec![i, next] });
        self.has.truncate(n);
        self.b = end;
    }
}
/// The second result of those with `more`.
pub const SECOND: T = T::I16;
pub fn make(d: &mut Dice, others: u32, more: bool) -> Func {
    let mut m = Make { f: Func::new(), b: 0, has: vec![], at: vec![], others, left: 10 + d.below(60), more, places: vec![], numbers: vec![], d };
    m.block();
    for t in [T::I64, T::I32] {
        let v = m.param(0, t);
        m.has.push(v);
    }
    for i in 2..4 {
        let v = m.param(0, T::I64);
        m.at.push(v);
        m.f.points |= 1 << i;
    }
    if more {
        let s = m.f.slot(8, 8);
        let (v, zero) = (m.f.add(Op::Slot(s, 0), T::I64), m.f.int(T::I64, 0));
        m.put(Op::Store(v, 0, zero), T::No);
    }
    for _ in 0..m.d.below(3) {
        let s = m.f.slot(ROOM as u64, 8);
        let v = m.f.add(Op::Slot(s, 0), T::I64);
        // Nothing may read what was never written.
        for o in 0..ROOM as i32 / 8 {
            let x = m.any(T::I64);
            m.put(Op::Store(v, o * 8, x), T::No);
        }
        m.at.push(v);
    }
    m.some(3);
    let v = if more {
        let sum = m.f.add(Op::Slot(0, 0), T::I64);
        m.put(Op::Load(sum, 0), T::I64)
    } else { m.any(T::I64) };
    m.f.blocks[m.b].end = End::Return(vec![v]);
    m.f.rets = (T::I64, T::No);
    if more {
        let w = m.any(SECOND);
        m.f.blocks[m.b].end = End::Return(vec![v, w]);
        m.f.rets.1 = SECOND;
    }
    // Otherwise nearly all of them become a part of whoever calls them.
    if m.d.chance(50) {
        m.f.inline = Inline::Never;
    }
    m.f
}

pub struct Others<'a>(pub &'a [&'static Func], pub u64);
impl World for Others<'_> {
    fn data(&self, _: Gid) -> Option<&'static Blob> { None }
    fn means(&self, _: Gid) -> Means { Means::Other }
    fn helper(&self, _: Help) -> Gid { unreachable!() }
    fn once(&self, g: Gid) -> bool { self.1 >> g & 1 != 0 }
    fn done(&self, g: Gid) -> Option<&'static Func> { self.0.get(g as usize).copied() }
}
/// What is behind the addresses at first.
pub fn before(x: i64) -> Vec<Vec<u8>> {
    (0..2).map(|k| (0..ROOM as u64).map(|i| (x as u64).wrapping_mul(i * 31 + k * 7 + 1).to_le_bytes()[2]).collect()).collect()
}
pub type Said = (Result<[i64; 2], Stop>, Vec<Vec<u8>>);
pub fn try_out(all: &[&'static Func], f: &Func, args: [i64; 2], same: bool) -> Said {
    let areas = before(args[0]);
    let code = |g: Gid| all[g as usize];
    let mut e = Eval { code: &code, areas, steps: 200_000 };
    let r = e.run(f, &[args[0], sign(args[1], T::I32), AREA, if same { AREA } else { 2 * AREA }]);
    e.areas.truncate(2);
    (r, e.areas)
}

/// `(x & 3) - 4` never fits, so nothing is known of what comes after it. Working out its range went wrong once.
fn never_fits() {
    let mut f = Func::new();
    f.blocks.push(Block { params: vec![], all: vec![], end: End::Never, cold: false });
    let x = f.add(Op::Param(0), T::I64);
    f.blocks[0].params.push(x);
    let (three, four, seven, most) = (f.int(T::I64, 3), f.int(T::I64, 4), f.int(T::I64, 7), f.int(T::I64, 100));
    let mut put = |op, t| { let v = f.add(op, t); f.blocks[0].all.push(v); v };
    let a = put(Op::Bin(Bin::And, x, three), T::I64);
    let a = put(Op::Over(Bin::Sub, false, a, four, Span(0)), T::I64);
    let b = put(Op::Bin(Bin::And, x, seven), T::I64);
    let c = put(Op::Bin(Bin::Or, a, b), T::I64);
    put(Op::Bound(c, most, Span(0)), T::No);
    f.blocks[0].end = End::Return(vec![c]);
    let g = optimise(&f, &Others(&[], 0));
    assert_eq!(try_out(&[], &g, [5, 5], false).0, Err(Stop::Check));
}

fn main() {
    never_fits();
    let mut args = std::env::args().skip(1).map(|a| a.parse::<u64>().unwrap());
    let (n, first) = (args.next().unwrap_or(2000), args.next().unwrap_or(1));
    let (mut returned, mut stopped, mut long, mut before, mut after, mut calls) = (0, 0, 0, 0, 0, 0);
    for seed in first..first + n {
        let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        (0..4).for_each(|_| { d.next(); });
        // Some that call those before them.
        let (mut raw, mut fast): (Vec<&'static Func>, Vec<&'static Func>) = (vec![], vec![]);
        for k in 0..1 + d.below(3) as u32 {
            let f = make(&mut d, k, false);
            sound(&f).unwrap_or_else(|e| panic!("seed {seed}: the test itself made something wrong: {e}\n{f}"));
            let g = optimise(&f, &Others(&fast, d.next() & d.next()));
            sound(&g).unwrap_or_else(|e| panic!("seed {seed}: {e}\n{f}\nbecame\n{g}"));
            // And what is done last, when nothing else is put into it any more.
            let mut last = g.clone();
            settle(&mut last, &Others(&fast, 0));
            sound(&last).unwrap_or_else(|e| panic!("seed {seed}: {e}\n{g}\nbecame at the end\n{last}"));
            before += f.steps();
            after += g.steps();
            calls += g.blocks.iter().flat_map(|b| &b.all).filter(|i| matches!(g.op(**i), Op::Call(_))).count();
            raw.push(Box::leak(Box::new(f)));
            fast.push(Box::leak(Box::new(g)));
            for _ in 0..6 {
                let (args, same) = ([d.number(), d.number()], d.chance(30));
                let want = try_out(&raw, raw[k as usize], args, same);
                match want.0 {
                    Err(Stop::Long) => long += 1,
                    Err(Stop::Wrong(why)) => panic!("seed {seed}: the test itself made something wrong: {why}\n{}", raw[k as usize]),
                    Err(_) => stopped += 1,
                    Ok(_) => returned += 1,
                }
                for f in [fast[k as usize], &last] {
                    let is = try_out(&fast, f, args, same);
                    // What it wrote before it stopped can be anything: nobody goes on after that.
                    let right = match want.0 {
                        Err(Stop::Long) => true,
                        Err(_) => is.0 == Err(Stop::Check),
                        Ok(_) => want == is,
                    };
                    if !right {
                        eprintln!("seed {seed}, function {k} with {args:?}: {:?} became {:?}\n{}\nbecame\n{f}", want.0, is.0, raw[k as usize]);
                        std::process::exit(1);
                    }
                }
            }
        }
    }
    println!("{n} seeds: {returned} returned, {stopped} stopped and {long} took too long. {before} steps became {after}, with {calls} calls.");
    // Otherwise it looks at nothing.
    assert!(returned > stopped && stopped > 0 && after * 10 < before * 9 && calls * 4 > n as usize || n < 100);
}
