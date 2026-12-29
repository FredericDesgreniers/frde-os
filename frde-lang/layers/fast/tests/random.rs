//! Random functions have to do the same before and after they are made fast: random [how many] [first seed].
//! Each is made in a way that it can't do anything that no function may do, whatever it's given.
use frde_base::Span;
use frde_fast::*;
use frde_ir::*;

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    fn number(&mut self) -> i64 {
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
const ROOM: u32 = 32;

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
    /// Where it read or wrote before. What was there is what others like to remember. For one of a list, with the
    /// only type that surely fits there.
    places: Vec<(V, i32, T)>,
    /// A place on the stack that always has an address in it, and that nothing else may look at.
    kept: V,
    look: bool,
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
    fn step(&mut self) {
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
                self.put(Op::Call(self.f.calls.len() as u32 - 1), T::I64);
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
        for _ in 0..self.d.below(6) + 1 {
            if self.left == 0 {
                return;
            }
            self.left -= 1;
            match self.d.below(10) {
                0 if deep > 0 => self.fork(deep - 1),
                1 if deep > 0 => self.around(deep - 1),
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
fn make(d: &mut Dice, others: u32) -> Func {
    // In a short one, what a single step does to memory is all that whoever calls it gets to know.
    let left = if d.chance(30) { 1 + d.below(3) } else { 10 + d.below(60) };
    let mut m = Make { f: Func::new(), b: 0, has: vec![], at: vec![], others, left, places: vec![], kept: NONE, look: false, numbers: vec![], d };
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
    let s = m.f.slot(8, 8);
    m.kept = m.f.add(Op::Slot(s, 0), T::I64);
    m.put(Op::Store(m.kept, 0, m.at[0]), T::No);
    // What is looked at in this way stays on the stack, and others could know of it.
    m.look = m.d.chance(50);
    for _ in 0..m.d.below(3) {
        m.room();
    }
    m.some(3);
    let mut v = m.any(T::I64);
    // Mostly a mistake is only seen if what it's in matters in the end.
    if m.d.chance(50) {
        let few = m.f.int(T::I64, 7);
        for x in m.has.clone().into_iter().rev().take(16) {
            let x = if m.f.t(x) == T::I64 { x } else { m.put(Op::Conv(Conv::Sign, x), T::I64) };
            v = m.put(Op::Bin(Bin::Rol, v, few), T::I64);
            v = m.put(Op::Bin(Bin::Xor, v, x), T::I64);
        }
    }
    m.f.blocks[m.b].end = End::Return(vec![v]);
    m.f.rets = (T::I64, T::No);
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
struct Others<'a>(&'a [&'static Func], u64);
impl World for Others<'_> {
    fn data(&self, _: Gid) -> Option<&'static Blob> { None }
    fn means(&self, _: Gid) -> Means { Means::Other }
    fn helper(&self, _: Help) -> Gid { unreachable!() }
    fn once(&self, g: Gid) -> bool { self.1 >> g & 1 != 0 }
    fn done(&self, g: Gid) -> Option<&'static Func> { self.0.get(g as usize).copied() }
}
type Said = (Result<i64, Stop>, Vec<Vec<u8>>);
fn try_out(all: &[&'static Func], f: &Func, args: [i64; 2], same: bool) -> Said {
    let areas = (0..2).map(|k| (0..ROOM as u64).map(|i| (args[0] as u64).wrapping_mul(i * 31 + k * 7 + 1).to_le_bytes()[2]).collect()).collect();
    let code = |g: Gid| all[g as usize];
    let mut e = Eval { code: &code, areas, steps: 200_000 };
    let r = e.run(f, &[args[0], sign(args[1], T::I32), AREA, if same { AREA } else { 2 * AREA }]);
    e.areas.truncate(2);
    (r.map(|r| r[0]), e.areas)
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
    let g = optimise(f.clone(), &Others(&[], 0));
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
            let f = make(&mut d, k);
            sound(&f).unwrap_or_else(|e| panic!("seed {seed}: the test itself made something wrong: {e}\n{f}"));
            let (twin, other, call) = (f.clone(), alter(&mut d, &f), |a, b| a == b);
            assert!(mark(&f) == mark(&twin) && same(&f, &twin, &call), "seed {seed}: it isn't the same as itself");
            assert!(!same(&f, &other, &call), "seed {seed}: these aren't the same\n{f}\n{other}");
            let g = optimise(f.clone(), &Others(&fast, d.next() & d.next()));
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
