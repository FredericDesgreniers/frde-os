//! Random functions have to do the same before and after they are made fast: random [how many] [first seed].
//! Each is made in a way that it can't do anything that no function may do, whatever it's given.
//! `tests/web/random.rs` of the compiler takes the same ones, for what makes instructions of them.
use frde_base::{Set, Span};
use frde_fast::{Span as Reach, *};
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
    /// Also fractions, choices between many and more, and with all of it in the result.
    more: bool,
    /// Where it read or wrote before. What was there is what others like to remember. For one of a list, with the
    /// only type that surely fits there.
    places: Vec<(V, i32, T)>,
    /// A place on the stack that always has an address in it, and that nothing else may look at.
    kept: V,
    look: bool,
    /// Numbers that are in it already. Next to those is where things change.
    numbers: Vec<i64>,
    /// Whether there are fields that all functions know. Whoever writes one says so.
    fields: bool,
}
/// How many fields there are, and where they are.
const FIELDS: usize = 8;
const FIELDS_AT: i64 = 3 * AREA;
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
        // One of a list again. In a loop it's another one each time.
        if let Some(x) = self.places.iter().rev().take(6).find(|x| x.2 == t).filter(|_| self.d.0 & 1 != 0) {
            return (x.0, x.1);
        }
        if !self.places.is_empty() && self.d.chance(60) {
            let (p, o, only) = self.places[self.places.len() - 1 - self.d.below(self.places.len().min(4))];
            if only == T::No {
                return (p, (o + self.d.below(9) as i32 - 4).clamp(0, ROOM as i32 - size));
            }
        }
        let p = self.address();
        let n = ROOM / t.size() as u32;
        if self.d.chance(60) {
            let o = self.d.below(n as usize) as i32 * size;
            self.places.push((p, o, T::No));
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
        self.places.push((p, 0, t));
        (p, 0)
    }
    fn address(&mut self) -> V {
        self.at[self.d.below(self.at.len())]
    }
    /// One more address, of which it isn't clear any more where it leads.
    fn lead(&mut self) {
        let (p, q) = (self.address(), self.address());
        let how = self.d.below(4);
        if how < 2 {
            self.put(Op::Store(self.kept, 0, p), T::No);
        }
        let op = match how {
            0 => return,
            1 | 2 if self.look => Op::Look(self.kept),
            1 | 2 => Op::Load(self.kept, 0),
            _ => Op::Select(self.truth(), p, q),
        };
        let v = self.f.add(op, T::I64);
        self.f.blocks[self.b].all.push(v);
        self.at.push(v);
        // The same places as behind the one that it could be, so that they get in each other's way.
        if let Some(x) = self.places.iter().rev().find(|x| x.0 == p && x.2 == T::No).copied() {
            self.places.push((v, x.1, T::No));
        }
    }
    /// A step that is there already, or nearly.
    fn again(&mut self) {
        let all: Vec<V> = self.has.iter().rev().copied().filter(|v| !matches!(self.f.op(*v), Op::Load(..) | Op::Call(_) | Op::Param(_))).take(8).collect();
        if all.is_empty() {
            return;
        }
        // Those that only differ in how they read a number are the easiest to mix up.
        let odd = all.iter().copied().find(|v| matches!(self.f.op(*v), Op::Conv(Conv::Zero | Conv::Sign, _) | Op::Spills(..)));
        let v = odd.filter(|_| self.d.chance(50)).unwrap_or(all[self.d.below(all.len())]);
        let other = self.d.chance(60);
        let op = match self.f.op(v) {
            Op::Conv(c @ (Conv::Zero | Conv::Sign), x) => Op::Conv(if other == (c == Conv::Zero) { Conv::Sign } else { Conv::Zero }, x),
            Op::Spills(b, s, x, y) => Op::Spills(b, s ^ other, x, y),
            Op::Over(b, s, x, y, at) => Op::Over(b, s ^ other, x, y, at),
            Op::Cmp(c, x, y) => Op::Cmp(if other { c.not() } else { c }, x, y),
            op @ (Op::Bin(..) | Op::Un(..) | Op::Select(..)) => op,
            _ => return,
        };
        self.put(op, self.f.t(v));
    }
    /// What was made since then may not be there on every way to what comes next.
    fn forget(&mut self, (has, at): (usize, usize)) {
        self.has.truncate(has);
        self.at.truncate(at);
        let at = &self.at;
        self.places.retain(|p| p.2 == T::No && at.contains(&p.0));
    }
    fn there(&self) -> (usize, usize) {
        (self.has.len(), self.at.len())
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
    /// Reads a field, or writes it.
    fn field(&mut self) {
        let k = self.d.below(FIELDS);
        let (p, o, t) = (self.f.int(T::I64, FIELDS_AT), k as i32 * 8, INTS[k % 4]);
        let name = Of::new(k as u32 + 1);
        if self.d.chance(60) {
            let v = self.put(Op::Load(p, o), t);
            self.f.all[v as usize].of = name;
            return;
        }
        // Mostly a small number, or what was there before with a little more.
        let few = self.d.number() & 63;
        let few = self.f.int(t, few);
        let x = match self.d.below(4) {
            0 => self.any(t),
            1 => {
                let was = self.put(Op::Load(p, o), t);
                self.f.all[was as usize].of = name;
                self.put(Op::Bin(Bin::Add, was, few), t)
            }
            2 => few,
            _ => {
                let x = self.any(t);
                self.put(Op::Bin(Bin::And, x, few), t)
            }
        };
        self.put(Op::Note(name, x), T::No);
        self.put(Op::Store(p, o, x), T::No);
    }
    fn step(&mut self) {
        if self.fields && self.d.chance(25) {
            return self.field();
        }
        if self.more && self.d.chance(20) {
            return self.other();
        }
        let t = self.int();
        let (x, y) = (self.any(t), self.any(t));
        use Bin::*;
        match self.d.below(25) {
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
            // What others could see happen. It has an address, but no place after it.
            20 | 21 => {
                let (mut p, o) = self.place(t);
                if o != 0 {
                    let o = self.f.int(T::I64, o as i64);
                    p = self.f.add(Op::Bin(Bin::Add, p, o), T::I64);
                    self.f.blocks[self.b].all.push(p);
                }
                match self.d.below(8) {
                    0 => self.put(Op::Look(p), t),
                    1 | 7 => self.put(Op::Put(p, x), T::No),
                    2 => self.put(Op::Atomic(At::Load, p, NONE, NONE), t),
                    3 => self.put(Op::Atomic(At::Store, p, x, NONE), T::No),
                    4 => self.put(Op::Atomic(At::Swap, p, x, NONE), t),
                    5 => self.put(Op::Atomic(At::Add, p, x, NONE), t),
                    _ => self.put(Op::Atomic(At::Cas, p, x, y), t),
                };
            }
            16 | 17 => self.lead(),
            18 | 19 => self.again(),
            _ if self.others > 0 => {
                let g = self.d.below(self.others as usize) as Gid;
                let (p, q) = (self.address(), self.address());
                let args = vec![self.any(T::I64), self.any(T::I32), p, q];
                self.f.calls.push(Call { to: Callee::Global(g), args, rets: (T::I64, T::No), abi: Abi::Own, never: false, does: Does::ALL, at: Span(0) });
                // Whether what was there still is, is what a caller has to know about a function.
                let o = self.d.below(ROOM as usize / 8) as i32 * 8;
                self.put(Op::Load(p, o), T::I64);
                let c = self.put(Op::Call(self.f.calls.len() as u32 - 1), T::I64);
                if self.more {
                    self.f.calls.last_mut().unwrap().rets.1 = SECOND;
                    self.put(Op::Second(c), SECOND);
                }
                self.put(Op::Load(p, o), T::I64);
            }
            _ => {
                let (p, q) = (self.address(), self.address());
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
        let n = self.there();
        for b in [a, b] {
            self.b = b;
            self.some(deep);
            let v = self.any(t);
            self.f.blocks[self.b].end = End::Goto(To { b: end as B, args: vec![v] });
            self.forget(n);
        }
        let v = self.param(end, t);
        self.has.push(v);
        self.b = end;
    }
    /// One more slot.
    fn room(&mut self) -> u32 {
        let s = self.f.slot(ROOM as u64, 8);
        let v = self.f.add(Op::Slot(s, 0), T::I64);
        // Nothing may read what was never written.
        for o in 0..ROOM as i32 / 8 {
            let x = self.any(T::I64);
            self.put(Op::Store(v, o * 8, x), T::No);
        }
        self.at.push(v);
        s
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
        let n = self.there();
        for b in ways {
            self.b = b;
            self.some(deep);
            let v = self.any(u);
            self.f.blocks[self.b].end = End::Goto(To { b: end as B, args: vec![v] });
            self.forget(n);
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
        let n = self.there();
        for (me, next) in [(a, b), (b, a)] {
            let i = self.param(me, T::I64);
            self.b = me;
            self.has.push(i);
            self.some(deep);
            let c = self.put(Op::Cmp(Cc::LtU, i, most), T::I8);
            let i = self.put(Op::Bin(Bin::Add, i, one), T::I64);
            self.f.blocks[self.b].end = End::If(c, To { b: next as B, args: vec![i] }, To::new(end as B));
            self.forget(n);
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
        let (start, first) = (self.any(t), self.address());
        self.f.blocks[self.b].end = End::Goto(To { b: head as B, args: vec![zero, start, first] });
        let (i, v, p) = (self.param(head, T::I64), self.param(head, t), self.param(head, T::I64));
        self.at.push(p);
        self.b = head;
        self.has.extend([i, v]);
        let c = self.put(Op::Cmp(Cc::LtU, i, most), T::I8);
        self.f.blocks[head].end = End::If(c, To::new(body as B), To::new(end as B));
        let n = self.there();
        self.b = body;
        // Something on the stack that is there anew each time.
        let own = self.d.chance(50).then(|| self.room());
        self.some(deep);
        let next = self.any(t);
        if let Some(s) = own {
            // Nothing leads there afterwards.
            self.at.truncate(n.1);
            self.put(Op::Store(self.kept, 0, self.at[0]), T::No);
            self.put(Op::Done(s), T::No);
        }
        let then = self.address();
        let i = self.put(Op::Bin(Bin::Add, i, one), T::I64);
        self.f.blocks[self.b].end = End::Goto(To { b: head as B, args: vec![i, next, then] });
        self.forget(n);
        self.b = end;
    }
}
/// The second result of those with `more`.
pub const SECOND: T = T::I16;
pub fn make(d: &mut Dice, others: u32, more: bool) -> Func {
    make_with(d, others, more, false)
}
fn make_with(d: &mut Dice, others: u32, more: bool, fields: bool) -> Func {
    // In a short one, what a single step does to memory is all that whoever calls it gets to know.
    let left = if d.chance(30) { 1 + d.below(3) } else { 10 + d.below(60) };
    let mut m = Make { f: Func::new(), b: 0, has: vec![], at: vec![], others, left, more, places: vec![], kept: NONE, look: false, numbers: vec![], fields, d };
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
    let s = m.f.slot(8, 8);
    m.kept = m.f.add(Op::Slot(s, 0), T::I64);
    m.put(Op::Store(m.kept, 0, m.at[0]), T::No);
    // What is looked at in this way stays on the stack, and others could know of it.
    m.look = m.d.chance(50);
    for _ in 0..m.d.below(3) {
        m.room();
    }
    m.some(3);
    let mut v = if more {
        let sum = m.f.add(Op::Slot(0, 0), T::I64);
        m.put(Op::Load(sum, 0), T::I64)
    } else { m.any(T::I64) };
    // Mostly a mistake is only seen if what it's in matters in the end.
    if !more && m.d.chance(50) {
        let few = m.f.int(T::I64, 7);
        for x in m.has.clone().into_iter().rev().take(16) {
            let x = if m.f.t(x) == T::I64 { x } else { m.put(Op::Conv(Conv::Sign, x), T::I64) };
            v = m.put(Op::Bin(Bin::Rol, v, few), T::I64);
            v = m.put(Op::Bin(Bin::Xor, v, x), T::I64);
        }
    }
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

/// The same function, except for one thing.
fn alter(d: &mut Dice, f: &Func) -> Func {
    let mut g = f.clone();
    let (v, b) = (d.below(g.all.len()), d.below(g.blocks.len()));
    match d.below(13) {
        0 if !g.calls.is_empty() => {
            let c = d.below(g.calls.len());
            match d.below(3) {
                0 => g.calls[c].args.swap(2, 3),
                1 => g.calls[c].to = Callee::Global(99),
                _ => g.calls[c].at = Span(7),
            }
            // Both could have been the same address.
            if g.calls[c].args == f.calls[c].args {
                g.calls[c].never ^= true;
            }
        }
        1 => g.slots[0].size += 1,
        2 => g.points ^= 1,
        3 => g.only ^= 1,
        4 => g.fixed ^= 1,
        5 => g.inline = if g.inline == Inline::Never { Inline::May } else { Inline::Never },
        6 => g.careful ^= true,
        7 => g.does.rare ^= true,
        8 => g.blocks[b].cold ^= true,
        9 => g.all[v].t = if g.all[v].t == T::I8 { T::I16 } else { T::I8 },
        10 => g.blocks[b].end = match g.blocks[b].end.clone() {
            End::Goto(mut t) => { t.b += 1; End::Goto(t) }
            End::If(c, x, y) => End::If(c, y, x),
            _ => End::Never,
        },
        11 => drop(g.blocks[b].all.push(v as V)),
        _ => g.all[v].op = match g.all[v].op {
            Op::Int(n) => Op::Int(n ^ 1),
            Op::Bin(b, x, y) => Op::Bin(if b == Bin::Add { Bin::Sub } else { Bin::Add }, x, y),
            Op::Over(b, s, x, y, _) => Op::Over(b, s, x, y, Span(9)),
            Op::Load(p, o) => Op::Load(p, o + 1),
            _ => Op::Gone,
        },
    }
    g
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

/// What random functions only come across after a very long time, or never yet: two parameters, and it's written by hand.
fn by_hand(make: impl Fn(&mut Func, &mut dyn FnMut(&mut Func, Op, T) -> V, V, V) -> V) -> Func {
    let mut f = Func::new();
    f.blocks.push(Block { params: vec![], all: vec![], end: End::Never, cold: false });
    let (x, y) = (f.add(Op::Param(0), T::I64), f.add(Op::Param(1), T::I32));
    f.blocks[0].params = vec![x, y];
    let mut put = |f: &mut Func, op, t| { let v = f.add(op, t); f.blocks[0].all.push(v); v };
    let r = make(&mut f, &mut put, x, y);
    f.blocks[0].end = End::Return(vec![r]);
    f.rets = (T::I64, T::No);
    sound(&f).unwrap();
    f
}
fn rare() {
    let check = |f: &Func, x: i64| {
        let g = optimise(f.clone(), &Others(&[], 0));
        let (want, is) = (try_out(&[], f, [x, 5], false), try_out(&[], &g, [x, 5], false));
        assert!(want == is, "with {x}: {want:?} became {is:?}\n{f}\nbecame\n{g}");
        want.0
    };
    // `(x & 3) - 4` never fits, so nothing is known of what comes after it. Working out its range went wrong once.
    let f = by_hand(|f, put, x, _| {
        let (three, four, seven, most) = (f.int(T::I64, 3), f.int(T::I64, 4), f.int(T::I64, 7), f.int(T::I64, 100));
        let a = put(f, Op::Bin(Bin::And, x, three), T::I64);
        let a = put(f, Op::Over(Bin::Sub, false, a, four, Span(0)), T::I64);
        let b = put(f, Op::Bin(Bin::And, x, seven), T::I64);
        let c = put(f, Op::Bin(Bin::Or, a, b), T::I64);
        put(f, Op::Bound(c, most, Span(0)), T::No);
        c
    });
    assert_eq!(check(&f, 5), Err(Stop::Check));
    // What is left after dividing by three can be two, so this is written over what is read after it.
    let f = by_hand(|f, put, x, _| {
        let s = f.slot(24, 8);
        let (p, three, eight, six) = (f.add(Op::Slot(s, 0), T::I64), f.int(T::I64, 3), f.int(T::I64, 8), f.int(T::I64, 6));
        (0..3).for_each(|k| drop(put(f, Op::Store(p, k * 8, six), T::No)));
        let k = put(f, Op::Bin(Bin::RemU, x, three), T::I64);
        let k = put(f, Op::Bin(Bin::Mul, k, eight), T::I64);
        let q = put(f, Op::Bin(Bin::Add, p, k), T::I64);
        put(f, Op::Store(q, 0, x), T::No);
        put(f, Op::Load(p, 16), T::I64)
    });
    assert_eq!(check(&f, 20), Ok([20, 0]));
    // It's copied from the one or the other, and then one of them is over: it can't be read there any more.
    let f = by_hand(|f, put, x, _| {
        let slots: Vec<V> = (0..3).map(|_| { let s = f.slot(32, 8); f.add(Op::Slot(s, 0), T::I64) }).collect();
        for k in 0..8 {
            put(f, Op::Store(slots[k / 4], k as i32 % 4 * 8, x), T::No);
        }
        let ten = f.int(T::I64, 10);
        let c = put(f, Op::Cmp(Cc::LtU, x, ten), T::I8);
        let p = put(f, Op::Select(c, slots[0], slots[1]), T::I64);
        put(f, Op::Copy(slots[2], p, 32), T::No);
        put(f, Op::Done(0), T::No);
        let v = put(f, Op::Load(slots[2], 16), T::I64);
        // Without this, it would be taken out of memory altogether.
        let (three, eight) = (f.int(T::I64, 3), f.int(T::I64, 8));
        let k = put(f, Op::Bin(Bin::And, x, three), T::I64);
        let k = put(f, Op::Bin(Bin::Mul, k, eight), T::I64);
        let q = put(f, Op::Bin(Bin::Add, slots[2], k), T::I64);
        let w = put(f, Op::Load(q, 0), T::I64);
        put(f, Op::Bin(Bin::Xor, v, w), T::I64)
    });
    assert_eq!(check(&f, 5), Ok([0, 0]));
    // Two places that are only copied to each other are read, but not by anything that matters.
    let f = by_hand(|f, put, x, _| {
        let [p, q] = [(); 2].map(|_| { let s = f.slot(400, 8); f.add(Op::Slot(s, 0), T::I64) });
        put(f, Op::Store(p, 8, x), T::No);
        put(f, Op::Copy(q, p, 400), T::No);
        put(f, Op::Copy(p, q, 400), T::No);
        x
    });
    assert_eq!(check(&f, 5), Ok([5, 0]));
    assert_eq!(optimise(f, &Others(&[], 0)).steps(), 1);
    // A table that never changes is read where it is. Not so if something else is written to the copy, or could be.
    for (k, copies) in [0, 1, 1, 1].into_iter().enumerate() {
        let f = by_hand(|f, put, x, y| {
            let s = f.slot(400, 8);
            let (p, table, most, size) = (f.add(Op::Slot(s, 0), T::I64), f.add(Op::Global(3, 0), T::I64), f.int(T::I64, 31), f.int(T::I64, 8));
            put(f, Op::Copy(p, table, 400), T::No);
            let i = put(f, Op::Bin(Bin::And, x, most), T::I64);
            let o = put(f, Op::Bin(Bin::Mul, i, size), T::I64);
            let q = put(f, Op::Bin(Bin::Add, p, o), T::I64);
            match k {
                1 => drop(put(f, Op::Store(q, 0, y), T::No)),
                2 => drop(put(f, Op::Store(x, 0, q), T::No)),
                3 => return put(f, Op::Bin(Bin::Xor, q, x), T::I64),
                _ => {}
            }
            put(f, Op::Load(q, 8), T::I64)
        });
        let g = optimise(f, &Table);
        let left = g.blocks.iter().flat_map(|b| &b.all).filter(|i| matches!(g.op(**i), Op::Copy(..))).count();
        assert_eq!(left, copies, "{k}: {g}");
    }
}
/// The third thing outside is a table.
struct Table;
impl World for Table {
    fn data(&self, g: Gid) -> Option<&'static Blob> {
        (g == 3).then(|| &*Box::leak(Box::new(Blob { bytes: vec![1; 400], links: vec![], align: 8 })))
    }
    fn means(&self, _: Gid) -> Means { Means::Other }
    fn helper(&self, _: Help) -> Gid { unreachable!() }
    fn once(&self, _: Gid) -> bool { false }
    fn done(&self, _: Gid) -> Option<&'static Func> { None }
}

/// With what the whole program says about its fields, its parameters and its results.
struct Knows<'a>(Others<'a>, From<'a>);
impl World for Knows<'_> {
    fn data(&self, g: Gid) -> Option<&'static Blob> { self.0.data(g) }
    fn means(&self, g: Gid) -> Means { self.0.means(g) }
    fn helper(&self, h: Help) -> Gid { self.0.helper(h) }
    fn once(&self, _: Gid) -> bool { false }
    fn done(&self, g: Gid) -> Option<&'static Func> { self.0.done(g) }
    fn facts(&self) -> Option<&dyn Facts> { Some(&self.1) }
}
/// Whole programs: nobody calls the others but the last one. How many checks were left out because of the others.
fn whole(seed: u64) -> (usize, usize, usize) {
    let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    (0..4).for_each(|_| { d.next(); });
    let (n, more) = (2 + d.below(3) as u32, d.chance(50));
    let (mut raw, mut fast): (Vec<&'static Func>, Vec<&'static Func>) = (vec![], vec![]);
    for k in 0..n {
        let mut f = make_with(&mut d, k, more, true);
        // Otherwise there is little to know from elsewhere.
        if d.chance(70) {
            f.inline = Inline::Never;
        }
        sound(&f).unwrap_or_else(|e| panic!("seed {seed}: the test itself made something wrong: {e}\n{f}"));
        let g = optimise(f.clone(), &Others(&fast, 0));
        raw.push(Box::leak(Box::new(f)));
        fast.push(Box::leak(Box::new(g)));
    }
    let all: Vec<(Gid, &'static Func)> = fast.iter().enumerate().map(|(i, f)| (i as Gid, *f)).collect();
    let open: Set<Gid> = [n - 1].into_iter().collect();
    // Some have something in them already, and of some nothing can be said.
    let first: Vec<Option<i64>> = (0..FIELDS).map(|k| match d.below(6) { 0 => None, 1 | 2 => Some(sign(d.number(), INTS[k % 4])), _ => Some(0) }).collect();
    let start = |o: Of| first[o.n() as usize - 1].map(|n| Reach::one(n, INTS[(o.n() as usize - 1) % 4]));
    let known = Whole::new(&Start { all: &all, open: &open, always: &|_| None, before: &start });
    let last: Vec<&'static Func> = all.iter().map(|(g, f)| {
        let w = Knows(Others(&fast, 0), From { whole: &known, me: *g, always: &|_| None });
        let mut h = again(f, &w);
        settle(&mut h, &w);
        sound(&h).unwrap_or_else(|e| panic!("seed {seed}: {e}\n{f}\nbecame\n{h}"));
        &*Box::leak(Box::new(h))
    }).collect();
    // The same as at first, but each number is looked at.
    let looks: Vec<&'static Func> = all.iter().map(|(g, f)| {
        let mut h = (*f).clone();
        doubt_spans(&mut h, &From { whole: &known, me: *g, always: &|_| None });
        &*Box::leak(Box::new(h))
    }).collect();
    let mut out = (0, 0, 0);
    for _ in 0..6 {
        let (args, same, other) = ([d.number(), d.number()], d.chance(30), d.next() as i64);
        let run = |all: &[&'static Func]| {
            let mut areas = before(args[0]);
            areas.push(first.iter().flat_map(|n| n.unwrap_or(other).to_le_bytes()).collect());
            let code = |g: Gid| all[g as usize];
            let mut e = Eval { code: &code, areas, steps: 200_000 };
            let r = e.run(all[n as usize - 1], &[args[0], sign(args[1], T::I32), AREA, if same { AREA } else { 2 * AREA }]);
            e.areas.truncate(3);
            (r, e.areas)
        };
        let (want, is, looked) = (run(&raw), run(&last), run(&looks));
        let right = looked.0 == want.0 || matches!(want.0, Err(Stop::Long)) || looked.0 == Err(Stop::Long);
        let right = right && match &want.0 {
            Err(Stop::Long) => true,
            Err(Stop::Wrong(why)) => panic!("seed {seed}: the test itself made something wrong: {why}"),
            Err(_) => is.0 == Err(Stop::Check),
            Ok(_) => { out.0 += 1; want == is }
        };
        if !right {
            for k in 0..n as usize {
                eprintln!("{k}: {}\nbecame\n{}\nand to look at each number\n{}", fast[k], last[k], looks[k]);
            }
            eprintln!("seed {seed}, a whole program with {args:?}: {:?} became {:?}, and {:?} when looking at each number", want.0, is.0, looked.0);
            std::process::exit(1);
        }
    }
    let steps = |l: &[&'static Func]| l.iter().map(|f| f.steps()).sum::<usize>();
    // Without what the others say, to compare with.
    let alone: Vec<&'static Func> = fast.iter().map(|f| {
        let mut h = again(f, &Others(&fast, 0));
        settle(&mut h, &Others(&fast, 0));
        &*Box::leak(Box::new(h))
    }).collect();
    (out.1, out.2) = (steps(&alone), steps(&last));
    out
}
/// Two numbers that are between what is said, and nothing else.
struct Two([Reach; 2]);
impl Facts for Two {
    fn of(&self, _: Of, t: T) -> Reach { Reach::all(t) }
    fn param(&self, i: usize, _: T) -> Reach { self.0[i] }
    fn ret(&self, _: &Call, _: bool, t: T) -> Reach { Reach::all(t) }
}
struct Given<'a>(Others<'a>, Two);
impl World for Given<'_> {
    fn data(&self, _: Gid) -> Option<&'static Blob> { None }
    fn means(&self, _: Gid) -> Means { Means::Other }
    fn helper(&self, _: Help) -> Gid { unreachable!() }
    fn once(&self, _: Gid) -> bool { false }
    fn done(&self, g: Gid) -> Option<&'static Func> { self.0.done(g) }
    fn facts(&self) -> Option<&dyn Facts> { Some(&self.1) }
}
/// One step, or one choice, with two numbers near the ends of what they can be: all that is said of it has to be so.
/// How many came out.
fn near_ends(seed: u64) -> usize {
    let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    (0..4).for_each(|_| { d.next(); });
    let t = INTS[if d.chance(50) { 3 } else { d.below(4) }];
    let half = i64::MAX >> (64 - t.size() * 8);
    // 2^62 and half more is where numbers end that only grow slowly.
    let starts = [0, 0, half, -half - 1, if t == T::I64 { [1 << 62, 3 << 61][d.below(2)] } else { half / 2 }];
    let mut one = || {
        let (at, signed) = (starts[d.below(5)], d.chance(50));
        let mut n = || sign(at.wrapping_add(d.below(13) as i64 - 4), t);
        let read = |n: i64| if signed { n as i128 } else { cut(n, t) as i128 };
        let (a, b) = (n(), if n() & 1 != 0 { sign(starts[at as usize % 5], t) } else { n() });
        let (a, b) = (read(a).min(read(b)), read(a).max(read(b)));
        // All that is near the ends, and that lies between them.
        let all: Vec<i64> = (0..3).flat_map(|k| [a + k, b - k]).filter(|n| (a..=b).contains(n)).map(|n| sign(n as i64, t)).collect();
        (Reach::from(a, b, signed, t), all)
    };
    let ((p, xs), (q, ys)) = (one(), one());
    let mut f = Func::new();
    f.blocks.extend((0..3).map(|_| Block { params: vec![], all: vec![], end: End::Never, cold: false }));
    let (x, mut y) = (f.add(Op::Param(0), t), f.add(Op::Param(1), t));
    f.blocks[0].params = vec![x, y];
    if let Some(n) = q.just() {
        y = f.int(t, n);
    }
    let put = |f: &mut Func, b: usize, op, t| { let v = f.add(op, t); f.blocks[b].all.push(v); v };
    let (b, signed) = ([Bin::Add, Bin::Sub, Bin::Mul][d.below(3)], d.chance(50));
    let cc = [Cc::Eq, Cc::Ne, Cc::LtS, Cc::LeS, Cc::GtS, Cc::GeS, Cc::LtU, Cc::LeU, Cc::GtU, Cc::GeU][d.below(10)];
    let z = match d.below(8) {
        0 | 1 => put(&mut f, 0, Op::Over(b, signed, x, y, Span(0)), t),
        2 => {
            put(&mut f, 0, Op::Bound(x, y, Span(0)), T::No);
            x
        }
        3 => put(&mut f, 0, Op::Un([Un::Not, Un::Leading, Un::Trailing, Un::Ones][d.below(4)], x), t),
        4 => {
            let c = put(&mut f, 0, Op::Cmp(cc, x, y), T::I8);
            put(&mut f, 0, if d.chance(50) { Op::Select(c, x, y) } else { Op::Select(c, y, x) }, t)
        }
        5 => {
            let to = INTS[d.below(4)];
            let c = [Conv::Zero, Conv::Sign][d.below(2)];
            let v = if to.size() < t.size() { put(&mut f, 0, Op::Conv(Conv::Cut, x), to) } else { x };
            let v = if to.size() > t.size() { put(&mut f, 0, Op::Conv(c, v), to) } else { v };
            if to.size() < t.size() { put(&mut f, 0, Op::Conv(c, v), t) } else if to.size() > t.size() { put(&mut f, 0, Op::Conv(Conv::Cut, v), t) } else { v }
        }
        _ => {
            use Bin::*;
            let b = [Add, Sub, Mul, DivS, DivU, RemS, RemU, And, Or, Xor, Shl, ShrS, ShrU, HighU, HighS][d.below(if t == T::I64 { 15 } else { 13 })];
            put(&mut f, 0, Op::Bin(b, x, y), t)
        }
    };
    let w = [x, y][d.below(2)];
    let c = put(&mut f, 0, Op::Cmp(cc, z, w), T::I8);
    f.blocks[0].end = End::If(c, To { b: 1, args: vec![] }, To { b: 2, args: vec![] });
    for b in 1..3 {
        let all: Vec<V> = [x, y, z].into_iter().map(|v| put(&mut f, b, Op::Hide(v), t)).collect();
        let v = put(&mut f, b, Op::Bin(Bin::Xor, all[0], all[1]), t);
        let c = put(&mut f, b, Op::Cmp(cc, z, w), T::I8);
        let c = put(&mut f, b, Op::Select(c, v, all[2]), t);
        f.blocks[b].end = End::Return(vec![c, all[2]]);
    }
    f.rets = (t, t);
    sound(&f).unwrap_or_else(|e| panic!("seed {seed}: the test itself made something wrong: {e}\n{f}"));
    let world = Given(Others(&[], 0), Two([p, q]));
    let mut looks = f.clone();
    doubt_spans(&mut looks, &world.1);
    let known = again(&f, &world);
    sound(&known).unwrap_or_else(|e| panic!("seed {seed}: {e}\n{f}\nbecame\n{known}"));
    let mut out = 0;
    for x in &xs {
        for y in &ys {
            let run = |f: &Func| Eval { code: &|_| unreachable!(), areas: vec![], steps: 1000 }.run(f, &[*x, *y]);
            let want = run(&f);
            // Nobody divides by zero without a check.
            if matches!(want, Err(Stop::Wrong(_))) {
                continue;
            }
            let (is, looked) = (run(&known), run(&looks));
            assert!(want == is && want == looked, "seed {seed}, with {x} and {y} of {p:?} and {q:?}: {want:?} became {is:?}, and {looked:?} when looking at each number\n{f}\nbecame\n{known}\nand to look\n{looks}");
            out += want.is_ok() as usize;
        }
    }
    out
}
/// Only what starts small grows slowly. One here starts close to where that would end, and is over it a few times later.
fn not_slow() {
    for start in (0..40).map(|k| (3i64 << 61) - k) {
        let mut f = Func::new();
        f.blocks.extend((0..4).map(|_| Block { params: vec![], all: vec![], end: End::Never, cold: false }));
        let mut param = |b: usize, k| { let v = f.add(Op::Param(k), T::I64); f.blocks[b].params.push(v); v };
        let (x, n, i, j, k) = (param(0, 0), param(0, 1), param(1, 0), param(1, 1), param(1, 2));
        let (zero, one, eight) = (f.int(T::I64, 0), f.int(T::I64, 1), f.int(T::I64, 8));
        let mut put = |b: usize, op, t| { let v = f.add(op, t); f.blocks[b].all.push(v); v };
        let more = put(1, Op::Cmp(Cc::LtU, k, n), T::I8);
        let next = [(i, eight), (j, eight), (k, one)].map(|(a, by)| put(2, Op::Bin(Bin::Add, a, by), T::I64));
        let c = put(3, Op::Cmp(Cc::Eq, n, one), T::I8);
        // One that did grow slowly, or one that didn't.
        let s = put(3, Op::Select(c, j, x), T::I64);
        let s = put(3, Op::Bin(Bin::Add, s, eight), T::I64);
        let (s, i) = (put(3, Op::Hide(s), T::I64), put(3, Op::Hide(i), T::I64));
        f.blocks[0].end = End::Goto(To { b: 1, args: vec![x, zero, zero] });
        f.blocks[1].end = End::If(more, To { b: 2, args: vec![] }, To { b: 3, args: vec![] });
        f.blocks[2].end = End::Goto(To { b: 1, args: next.to_vec() });
        f.blocks[3].end = End::Return(vec![s, i]);
        f.rets = (T::I64, T::I64);
        sound(&f).unwrap();
        let mut looks = f.clone();
        doubt_spans(&mut looks, &Two([Reach::from(0, start as i128, false, T::I64), Reach::all(T::I64)]));
        for n in [0, 1, 6] {
            let run = |f: &Func| Eval { code: &|_| unreachable!(), areas: vec![], steps: 1000 }.run(f, &[start, n]);
            assert!(run(&f) == run(&looks), "from {start}, {n} times: {:?} became {:?}\n{looks}", run(&f), run(&looks));
        }
    }
}
/// Loops that go through rows of numbers, of the kind that `four` can do four times at once, and some that are almost of
/// that kind. Says whether it did it with this one, and whether that made a difference to what was done.
fn rows(seed: u64) -> (bool, bool) {
    let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    (0..4).for_each(|_| { d.next(); });
    let mut f = Func::new();
    f.rets = (T::I64, T::I32);
    let new = |f: &mut Func| {
        f.blocks.push(Block { params: vec![], all: vec![], end: End::Never, cold: false });
        f.blocks.len() - 1
    };
    let param = |f: &mut Func, b: usize, t: T| {
        let v = f.add(Op::Param(f.blocks[b].params.len() as u32), t);
        f.blocks[b].params.push(v);
        v
    };
    let put = |f: &mut Func, b: usize, op: Op, t: T| {
        let v = f.add(op, t);
        f.blocks[b].all.push(v);
        v
    };
    let [start, head, rare, body, end] = [(); 5].map(|_| new(&mut f));
    f.blocks[rare].cold = true;
    let [many, colour, to, from] = [T::I64, T::I32, T::I64, T::I64].map(|t| param(&mut f, start, t));
    // Which numbers go on: places in the rows, with or without the next one next to them, and what counts them.
    let t = if d.chance(30) { T::I32 } else { T::I64 };
    let (up, first) = (d.chance(50), d.below(3) as i64);
    let (one, size, less) = (f.int(t, 1), f.int(T::I64, 4), f.int(t, -1));
    let limit = if t == T::I32 { put(&mut f, start, Op::Conv(Conv::Cut, many), t) } else { many };
    let (counts, stop) = if up { (f.int(t, first), limit) } else { (limit, f.int(t, first)) };
    let mut args = vec![counts, to, from];
    let ahead = d.chance(40);
    if ahead {
        let next = put(&mut f, start, Op::Bin(Bin::Add, from, size), T::I64);
        // Sometimes it isn't the next one.
        args.push(if d.chance(10) { from } else { next });
    }
    // One of another size, which only matters afterwards.
    let tiny = d.chance(15).then(|| f.int(T::I8, 120));
    args.extend(tiny);
    let entry = To { b: head as B, args: args.clone() };
    f.blocks[start].end = End::Goto(entry.clone());
    if d.chance(20) {
        // Another way there, from what hardly ever happens.
        let (odd, never) = (new(&mut f), f.int(T::I64, 7));
        f.blocks[odd].cold = true;
        f.blocks[odd].end = End::Goto(entry.clone());
        let c = put(&mut f, start, Op::Cmp(Cc::Eq, many, never), T::I8);
        f.blocks[start].end = End::If(c, To::new(odd as B), entry);
    }
    let i = param(&mut f, head, t);
    let (p, q) = (param(&mut f, head, T::I64), param(&mut f, head, T::I64));
    let next = ahead.then(|| param(&mut f, head, T::I64));
    let tiny = tiny.map(|_| param(&mut f, head, T::I8));
    let by_number = t == T::I64 && up && d.chance(40);
    let place = |f: &mut Func, b: usize, base: V| if by_number {
        let two = f.int(T::I64, 2);
        let o = put(f, b, Op::Bin(Bin::Shl, i, two), T::I64);
        put(f, b, Op::Bin(Bin::Add, base, o), T::I64)
    } else if base == to { p } else { q };
    let mut has = vec![colour];
    let check = |f: &mut Func, d: &mut Dice, b: usize| if d.chance(25) {
        let k = f.int(t, d.below(50) as i64);
        let sort = [Cc::Eq, Cc::GeU, Cc::GeS, Cc::GtU, Cc::GtS, Cc::LtU, Cc::LeS, Cc::Ne][d.below(8)];
        let c = put(f, b, Op::Cmp(sort, i, k), T::I8);
        put(f, b, Op::Check(c, 3, Span(0)), T::No);
    } else if d.chance(20) && t == T::I64 {
        put(f, b, Op::Bound(i, many, Span(0)), T::No);
    } else if d.chance(10) {
        let k = f.int(T::I64, 9);
        let c = put(f, b, Op::Cmp(Cc::Eq, many, k), T::I8);
        put(f, b, Op::Check(c, 3, Span(0)), T::No);
    };
    // Sometimes there is something on the way that is hardly ever done.
    let mut here = head;
    let detour = d.chance(40).then(|| d.below(50) as i64);
    let work = |f: &mut Func, d: &mut Dice, b: usize, has: &mut Vec<V>| {
        for _ in 0..1 + d.below(5) {
            let any = |f: &mut Func, d: &mut Dice, has: &[V]| if d.chance(20) { let n = d.number(); f.int(T::I32, n) } else { has[has.len() - 1 - d.below(has.len().min(4))] };
            let v = match d.below(10) {
                0..4 => {
                    let base = if d.chance(70) { from } else { to };
                    let p = place(f, b, base);
                    let o = d.below(4) as i32 * 4 - 4;
                    put(f, b, Op::Load(p, o), T::I32)
                }
                4 => put(f, b, Op::Load(if d.chance(50) { from } else { to }, d.below(40) as i32), T::I32),
                5 => {
                    let (x, n) = (any(f, d, has), f.int(T::I32, d.below(32) as i64));
                    put(f, b, Op::Bin([Bin::Shl, Bin::ShrU, Bin::ShrS][d.below(3)], x, n), T::I32)
                }
                6 if d.chance(10) => {
                    // This can't be done four times at once.
                    let (x, y) = (any(f, d, has), any(f, d, has));
                    put(f, b, Op::Bin(Bin::Rol, x, y), T::I32)
                }
                _ => {
                    let (x, y) = (any(f, d, has), any(f, d, has));
                    put(f, b, Op::Bin([Bin::Add, Bin::Sub, Bin::Mul, Bin::And, Bin::Or, Bin::Xor][d.below(6)], x, y), T::I32)
                }
            };
            has.push(v);
            if d.chance(40) {
                let p = place(f, b, if d.chance(85) { to } else { from });
                put(f, b, Op::Store(p, d.below(3) as i32 * 4 - 4, v), T::No);
            }
        }
    };
    check(&mut f, &mut d, here);
    work(&mut f, &mut d, here, &mut has);
    if let Some(k) = detour {
        let k = f.int(t, k);
        let c = put(&mut f, here, Op::Cmp(Cc::Eq, i, k), T::I8);
        let (v, other) = (param(&mut f, body, T::I32), f.int(T::I32, 77));
        f.blocks[rare].end = End::Goto(To { b: body as B, args: vec![other] });
        f.blocks[here].end = End::If(c, To::new(rare as B), To { b: body as B, args: vec![has[has.len() - 1]] });
        has.push(v);
        here = body;
        check(&mut f, &mut d, here);
        work(&mut f, &mut d, here, &mut has);
    }
    let (last, at) = (has[has.len() - 1], place(&mut f, here, to));
    put(&mut f, here, Op::Store(at, 0, last), T::No);
    let j = put(&mut f, here, Op::Bin(Bin::Add, i, if up { one } else { less }), t);
    let on = |f: &mut Func, v: V| put(f, here, Op::Bin(Bin::Add, v, size), T::I64);
    let mut back = vec![j, on(&mut f, p)];
    match next {
        Some(n) => { let m = on(&mut f, n); back.extend([n, m]) }
        None => back.push(on(&mut f, q)),
    }
    if let Some(v) = tiny {
        let some = f.int(T::I8, d.below(2) as i64);
        back.push(put(&mut f, here, Op::Bin(Bin::Add, v, some), T::I8));
    }
    // It ends when it has come as far as this, said in any way.
    let (sort, leaves) = match (d.below(4), up) {
        (0, _) => (Cc::Eq, true),
        (1, _) => (Cc::Ne, false),
        (2, true) => (Cc::GeU, true),
        (2, false) => (Cc::LeU, true),
        (_, true) => (Cc::LtS, false),
        (_, false) => (Cc::GtS, false),
    };
    let turned = d.chance(30);
    let c = if turned { put(&mut f, here, Op::Cmp(sort.swap(), stop, j), T::I8) } else { put(&mut f, here, Op::Cmp(sort, j, stop), T::I8) };
    let (again, out) = (To { b: head as B, args: back }, To { b: end as B, args: vec![p, last] });
    let (x, y) = (param(&mut f, end, T::I64), param(&mut f, end, T::I32));
    f.blocks[here].end = if leaves { End::If(c, out, again) } else { End::If(c, again, out) };
    let x = match tiny {
        Some(v) => {
            let v = put(&mut f, end, Op::Conv(Conv::Zero, v), T::I64);
            put(&mut f, end, Op::Bin(Bin::Xor, x, v), T::I64)
        }
        None => x,
    };
    f.blocks[end].end = End::Return(vec![x, y]);
    sound(&f).unwrap_or_else(|e| panic!("seed {seed}: the test itself made something wrong: {e}\n{f}"));

    let mut g = f.clone();
    four(&mut g);
    sound(&g).unwrap_or_else(|e| panic!("seed {seed}: {e}\n{f}\nbecame\n{g}"));
    let (did, mut used) = (g.all.iter().any(|i| i.t == T::Four), false);
    for _ in 0..if did { 12 } else { 0 } {
        // Rows that are apart, the same, or a little behind each other, in the middle of an area.
        let near = match d.below(4) { 0 => 0, 1 => d.below(25) as i64 * 4 - 48, 2 => d.below(50) as i64 - 25, _ => 2 * AREA };
        let to = AREA + 64 + d.below(4) as i64;
        let most = if d.chance(50) { 50 } else { 14 };
        let args = [d.below(most) as i64, sign(d.number(), T::I32), to, if near > AREA { near + 64 } else { to + near }];
        let run = |f: &Func| {
            let areas = (0..2).map(|k| (0..384u64).map(|i| (seed ^ i << 8).wrapping_mul(i * 31 + k * 7 + 1).to_le_bytes()[2]).collect()).collect();
            let mut e = Eval { code: &|_| unreachable!(), areas, steps: 20_000 };
            let r = e.run(f, &args);
            e.areas.truncate(2);
            (r, e.areas, e.steps)
        };
        let (want, is) = (run(&f), run(&g));
        if matches!(want.0, Err(Stop::Long | Stop::Wrong(_))) {
            continue;
        }
        // Also what it wrote before it stopped.
        if (&want.0, &want.1) != (&is.0, &is.1) {
            eprintln!("seed {seed} with {args:?}: {:?} became {:?}\n{f}\nbecame\n{g}", want.0, is.0);
            std::process::exit(1);
        }
        used |= is.2 > want.2;
    }
    (did, used)
}
fn main() {
    rare();
    not_slow();
    let mut args = std::env::args().skip(1).map(|a| a.parse::<u64>().unwrap());
    let (n, first) = (args.next().unwrap_or(2000), args.next().unwrap_or(1));
    let (mut returned, mut stopped, mut long, mut before, mut after, mut calls) = (0, 0, 0, 0, 0, 0);
    for seed in first..first + n {
        let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        (0..4).for_each(|_| { d.next(); });
        // Some that call those before them.
        let more = d.chance(50);
        let (mut raw, mut fast): (Vec<&'static Func>, Vec<&'static Func>) = (vec![], vec![]);
        for k in 0..1 + d.below(3) as u32 {
            let f = make(&mut d, k, more);
            sound(&f).unwrap_or_else(|e| panic!("seed {seed}: the test itself made something wrong: {e}\n{f}"));
            let (twin, other, call) = (f.clone(), alter(&mut d, &f), |a, b| a == b);
            assert!(mark(&f) == mark(&twin) && same(&f, &twin, &call), "seed {seed}: it isn't the same as itself");
            assert!(!same(&f, &other, &call), "seed {seed}: these aren't the same\n{f}\n{other}");
            let g = optimise(f.clone(), &Others(&fast, d.next() & d.next()));
            sound(&g).unwrap_or_else(|e| panic!("seed {seed}: {e}\n{f}\nbecame\n{g}"));
            // And what is done last, when nothing else is put into it any more.
            let mut last = g.clone();
            settle(&mut last, &Others(&fast, 0));
            four(&mut last);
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
    let (mut right, mut alone, mut known) = (0, 0, 0);
    for seed in first..first + n / 2 {
        let x = whole(seed);
        (right, alone, known) = (right + x.0, alone + x.1, known + x.2);
    }
    println!("{} whole programs: {right} returned. {alone} steps became {known} with what the others say.", n / 2);
    assert!(right > n as usize && known * 100 < alone * 99 || n < 100);
    let ends: usize = (first..first + n * 2).map(near_ends).sum();
    println!("{} steps near the ends: {ends} came out.", n * 2);
    assert!(ends > n as usize * 4);
    let (mut did, mut used) = (0, 0);
    for x in (first..first + n).map(rows) {
        (did, used) = (did + x.0 as u64, used + x.1 as u64);
    }
    println!("{n} loops through rows: {did} go four at a time, and {used} of them did.");
    assert!(did * 6 > n && used * 2 > did || n < 100);
    println!("{n} seeds: {returned} returned, {stopped} stopped and {long} took too long. {before} steps became {after}, with {calls} calls.");
    // Otherwise it looks at nothing.
    assert!(returned > stopped && stopped > 0 && after * 10 < before * 9 && calls * 4 > n as usize || n < 100);
}
