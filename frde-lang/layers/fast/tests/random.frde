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
pub const BYTES_BEHIND_ADDRESS: u32 = 32;

#[derive(Clone, Copy)]
struct UsedPlace {
    address: V,
    offset: i32,
    only_type_that_fits: Option<T>,
}
struct Make<'a> {
    d: &'a mut Dice,
    f: Func,
    b: usize,
    made_on_every_way: Vec<V>,
    addresses: Vec<V>,
    functions_to_call: u32,
    left: usize,
    with_everything: bool,
    places: Vec<UsedPlace>,
    slot_for_an_address: V,
    look_at_that_slot: bool,
    numbers_in_it: Vec<i64>,
    with_shared_fields: bool,
}
const FIELDS: usize = 8;
const FIRST_AREA: i64 = start_of_area(0);
const SECOND_AREA: i64 = start_of_area(1);
const FIELDS_AT: i64 = start_of_area(2);
impl Make<'_> {
    fn put(&mut self, op: Op, t: T) -> V {
        let v = self.f.add(op, t);
        self.f.blocks[self.b].all.push(v);
        if t != T::No {
            self.made_on_every_way.push(v);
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
        let all: Vec<V> = self.made_on_every_way.iter().copied().filter(|v| self.f.t(*v) == t).collect();
        if all.is_empty() || self.d.chance(20) {
            let mut n = self.d.number();
            let near_where_things_change = !self.numbers_in_it.is_empty() && self.d.chance(50);
            if near_where_things_change {
                n = self.numbers_in_it[self.d.below(self.numbers_in_it.len())].wrapping_add(self.d.below(3) as i64 - 1);
            }
            self.numbers_in_it.push(n);
            return self.f.int(t, n);
        }
        let build_on_what_was_made_last = self.d.chance(60);
        let near = if build_on_what_was_made_last { all.len().min(4) } else { all.len() };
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
    fn address_and_offset_for(&mut self, t: T) -> (V, i32) {
        let size = t.size() as i32;
        let one_of_a_list_again = self.places.iter().rev().take(6).find(|x| x.only_type_that_fits == Some(t)).filter(|_| self.d.0 & 1 != 0);
        if let Some(x) = one_of_a_list_again {
            return (x.address, x.offset);
        }
        if !self.places.is_empty() && self.d.chance(60) {
            let UsedPlace { address: p, offset: o, only_type_that_fits } = self.places[self.places.len() - 1 - self.d.below(self.places.len().min(4))];
            if only_type_that_fits.is_none() {
                return (p, (o + self.d.below(9) as i32 - 4).clamp(0, BYTES_BEHIND_ADDRESS as i32 - size));
            }
        }
        let p = self.address();
        let n = BYTES_BEHIND_ADDRESS / t.size() as u32;
        if self.d.chance(60) {
            let o = self.d.below(n as usize) as i32 * size;
            self.places.push(UsedPlace { address: p, offset: o, only_type_that_fits: None });
            return (p, o);
        }
        let unknown_index = self.any(T::I64);
        let most = self.f.int(T::I64, n as i64 - 1);
        let i = self.put(Op::Bin(Bin::And, unknown_index, most), T::I64);
        let size = self.f.int(T::I64, t.size() as i64);
        let o = self.put(Op::Bin(Bin::Mul, i, size), T::I64);
        let p = self.f.add(Op::Bin(Bin::Add, p, o), T::I64);
        self.f.blocks[self.b].all.push(p);
        self.places.push(UsedPlace { address: p, offset: 0, only_type_that_fits: Some(t) });
        (p, 0)
    }
    fn address(&mut self) -> V {
        self.addresses[self.d.below(self.addresses.len())]
    }
    fn one_more_address(&mut self) {
        let (p, q) = (self.address(), self.address());
        let how = self.d.below(4);
        if how < 2 {
            self.put(Op::Store(self.slot_for_an_address, 0, p), T::No);
        }
        let op = match how {
            0 => return,
            1 | 2 if self.look_at_that_slot => Op::VolatileLoad(self.slot_for_an_address),
            1 | 2 => Op::Load(self.slot_for_an_address, 0),
            _ => Op::Select(self.truth(), p, q),
        };
        let v = self.f.add(op, T::I64);
        self.f.blocks[self.b].all.push(v);
        self.addresses.push(v);
        let could_be_the_same_place = self.places.iter().rev().find(|x| x.address == p && x.only_type_that_fits.is_none()).copied();
        if let Some(x) = could_be_the_same_place {
            self.places.push(UsedPlace { address: v, ..x });
        }
    }
    fn repeat_a_step(&mut self) {
        let all: Vec<V> = self.made_on_every_way.iter().rev().copied().filter(|v| !matches!(self.f.op(*v), Op::Load(..) | Op::Call(_) | Op::Param(_))).take(8).collect();
        if all.is_empty() {
            return;
        }
        let easy_to_mix_up = all.iter().copied().find(|v| matches!(self.f.op(*v), Op::Conv(Conv::ZeroExtend | Conv::SignExtend, _) | Op::Overflows(..)));
        let v = easy_to_mix_up.filter(|_| self.d.chance(50)).unwrap_or(all[self.d.below(all.len())]);
        let differs_in_one_thing = self.d.chance(60);
        let op = match self.f.op(v) {
            Op::Conv(c @ (Conv::ZeroExtend | Conv::SignExtend), x) => Op::Conv(if differs_in_one_thing == (c == Conv::ZeroExtend) { Conv::SignExtend } else { Conv::ZeroExtend }, x),
            Op::Overflows(b, s, x, y) => Op::Overflows(b, s ^ differs_in_one_thing, x, y),
            Op::CheckedBin(b, s, x, y, at) => Op::CheckedBin(b, s ^ differs_in_one_thing, x, y, at),
            Op::Cmp(c, x, y) => Op::Cmp(if differs_in_one_thing { c.not() } else { c }, x, y),
            op @ (Op::Bin(..) | Op::Un(..) | Op::Select(..)) => op,
            _ => return,
        };
        self.put(op, self.f.t(v));
    }
    fn forget_what_was_made_since(&mut self, (has, at): (usize, usize)) {
        self.made_on_every_way.truncate(has);
        self.addresses.truncate(at);
        let at = &self.addresses;
        self.places.retain(|p| p.only_type_that_fits.is_none() && at.contains(&p.address));
    }
    fn there(&self) -> (usize, usize) {
        (self.made_on_every_way.len(), self.addresses.len())
    }
    // WHY: what isn't a number only leads to other numbers where all of its kind are the same, because its bits can differ.
    fn step_with_fractions(&mut self) {
        let t = [T::F32, T::F64][self.d.below(2)];
        let from = self.int();
        let n = self.any(from);
        let x = self.put(Op::Conv(Conv::SignedToFloat, n), t);
        let y = self.any(t);
        use Bin::*;
        let k = self.d.below(6);
        let (op, to) = match self.d.below(6) {
            0 | 1 => (Op::Bin([Add, Sub, Mul, DivS, MinOrSecond, MaxOrSecond][k], x, y), t),
            2 => (Op::Un([Un::Neg, Un::Sqrt, Un::Round(0), Un::Round(1), Un::Round(2), Un::Round(3)][k], y), t),
            3 => (Op::Conv(Conv::FloatToSigned, y), [T::I32, T::I64][k % 2]),
            4 => (Op::Conv(Conv::FloatToFloat, y), if t == T::F32 { T::F64 } else { T::F32 }),
            _ => (Op::Cmp([Cc::Eq, Cc::Ne, Cc::LtS, Cc::LeS, Cc::GtS, Cc::GeS][k], x, y), T::I8),
        };
        self.put(op, to);
    }
    fn rarer_step(&mut self) {
        let t = self.int();
        let x = self.any(t);
        match self.d.below(12) {
            0 if t != T::I8 => { self.put(Op::Un(Un::Swap, x), t); }
            1 => { self.put(Op::HideWhatIsKnown(x), t); }
            2 | 3 => {
                let (p, o) = self.address_and_offset_for(t);
                let o = self.f.int(T::I64, o as i64);
                let p = self.f.add(Op::Bin(Bin::Add, p, o), T::I64);
                self.f.blocks[self.b].all.push(p);
                if self.d.chance(50) { self.put(Op::VolatileLoad(p), t); } else { self.put(Op::VolatileStore(p, x), T::No); }
            }
            4 if self.d.chance(20) => {
                let c = self.truth();
                self.put(Op::StopIf(c, 4, Span(0)), T::No);
            }
            5 => {
                let (p, q) = (self.addresses[self.d.below(self.addresses.len())], self.addresses[self.d.below(self.addresses.len())]);
                let n = self.d.below(BYTES_BEHIND_ADDRESS as usize) as u32 + 1;
                self.put(Op::CopyApartOrSame(p, q, n), T::No);
            }
            6 => {
                let (b, s, y_that_often_does_not_fit) = ([Bin::Add, Bin::Sub, Bin::Mul][self.d.below(3)], self.d.chance(50), self.any(t));
                if self.d.chance(20) { self.put(Op::CheckedBin(b, s, x, y_that_often_does_not_fit, Span(0)), t); } else { self.put(Op::Overflows(b, s, x, y_that_often_does_not_fit), T::I8); }
            }
            7 | 8 => {
                let (n, s) = (sign(self.d.number(), t), self.d.chance(50));
                let by = self.d.below(3) as i64 - 1;
                let most_that_fits = if !s { (cut(-1, t) / cut(n, t).max(1)) as i64 } else {
                    let end = if self.d.chance(50) { i64::MAX } else { i64::MIN } >> (64 - t.size() * 8);
                    end.wrapping_div(if n == 0 { 1 } else { n })
                };
                let (x, y) = (self.f.int(t, most_that_fits.wrapping_add(by)), self.f.int(t, n));
                let (mut x, mut y) = if self.d.chance(50) { (x, y) } else { (y, x) };
                let hide_that_they_are_constant = self.d.chance(50);
                if hide_that_they_are_constant {
                    (x, y) = (self.put(Op::HideWhatIsKnown(x), t), self.put(Op::HideWhatIsKnown(y), t));
                }
                self.put(Op::Overflows(Bin::Mul, s, x, y), T::I8);
            }
            _ => self.step_with_fractions(),
        }
    }
    fn make_it_matter(&mut self, since: usize) {
        let sum = self.f.add(Op::Slot(0, 0), T::I64);
        let by = self.f.int(T::I64, 31);
        for v in self.made_on_every_way[since.min(self.made_on_every_way.len())..].to_vec() {
            if self.d.chance(40) {
                continue;
            }
            let t = self.f.t(v);
            let n = if t.is_float() {
                let much = self.f.int(T::I32, 1024);
                let much = self.put(Op::Conv(Conv::SignedToFloat, much), t);
                let with_some_of_what_is_behind_the_point = self.put(Op::Bin(Bin::Mul, v, much), t);
                self.put(Op::Conv(Conv::FloatToSigned, with_some_of_what_is_behind_the_point), T::I64)
            } else if t == T::I64 { v } else {
                let c = if self.d.chance(50) { Conv::ZeroExtend } else { Conv::SignExtend };
                self.put(Op::Conv(c, v), T::I64)
            };
            let was = self.put(Op::Load(sum, 0), T::I64);
            let was = self.put(Op::Bin(Bin::Mul, was, by), T::I64);
            let now = self.put(Op::Bin(Bin::Xor, was, n), T::I64);
            self.put(Op::Store(sum, 0, now), T::No);
        }
    }
    fn read_or_write_field(&mut self) {
        let k = self.d.below(FIELDS);
        let (p, o, t) = (self.f.int(T::I64, FIELDS_AT), k as i32 * 8, INTS[k % 4]);
        let name = SaidOfNumber::new(k as u32 + 1);
        if self.d.chance(60) {
            let v = self.put(Op::Load(p, o), t);
            self.f.all[v as usize].of = name;
            return;
        }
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
        if self.with_shared_fields && self.d.chance(25) {
            return self.read_or_write_field();
        }
        if self.with_everything && self.d.chance(20) {
            return self.rarer_step();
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
                let one = self.f.int(t, 1);
                let few = self.f.int(t, 63);
                let y = self.put(Op::Bin(And, y, few), t);
                let neither_0_nor_minus_1 = self.put(Op::Bin(Add, y, one), t);
                let known = self.d.below(60) as i64 + 2;
                let y = if self.d.chance(50) { self.f.int(t, known) } else { neither_0_nor_minus_1 };
                let b = [DivS, DivU, RemS, RemU][self.d.below(4)];
                self.put(Op::Bin(b, x, y), t);
            }
            6 => {
                let u = [Un::Neg, Un::Not, Un::Leading, Un::Trailing, Un::Ones][self.d.below(5)];
                self.put(Op::Un(u, x), t);
            }
            7 => {
                let to = self.int();
                let c = if to.size() < t.size() { Conv::Cut } else if self.d.chance(50) { Conv::ZeroExtend } else { Conv::SignExtend };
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
                self.put(Op::Overflows(b, s, x, y), T::I8);
            }
            10 => {
                let small_enough_to_mostly_fit = self.f.int(t, 15);
                let (x, y) = (self.put(Op::Bin(And, x, small_enough_to_mostly_fit), t), self.put(Op::Bin(And, y, small_enough_to_mostly_fit), t));
                let kinds = if self.d.chance(10) { 3 } else { 2 };
                let (b, s) = ([Add, Mul, Sub][self.d.below(kinds)], self.d.chance(50));
                self.put(Op::CheckedBin(b, s, x, y, Span(0)), t);
            }
            11 => {
                let most = self.f.int(T::I64, self.d.0 as i64 & 63 | 16);
                let few = self.f.int(T::I64, 15);
                let i = self.any(T::I64);
                let i = self.put(Op::Bin(And, i, few), T::I64);
                self.put(Op::StopUnlessLess(i, most, Span(0)), T::No);
            }
            12 | 13 => {
                let (p, o) = self.address_and_offset_for(t);
                self.put(Op::Load(p, o), t);
            }
            14 | 15 => {
                let (p, o) = self.address_and_offset_for(t);
                self.put(Op::Store(p, o, x), T::No);
            }
            20 | 21 => {
                let (mut p, o) = self.address_and_offset_for(t);
                // WHY: nobody can have a reference to an atomic number that isn't aligned, and not every processor can read one.
                let o = o - o % t.size() as i32;
                if o != 0 {
                    let o = self.f.int(T::I64, o as i64);
                    p = self.f.add(Op::Bin(Bin::Add, p, o), T::I64);
                    self.f.blocks[self.b].all.push(p);
                }
                match self.d.below(8) {
                    0 => self.put(Op::VolatileLoad(p), t),
                    1 | 7 => self.put(Op::VolatileStore(p, x), T::No),
                    2 => self.put(Op::Atomic(At::Load, p, NONE, NONE), t),
                    3 => self.put(Op::Atomic(At::Store, p, x, NONE), T::No),
                    4 => self.put(Op::Atomic(At::Swap, p, x, NONE), t),
                    5 => self.put(Op::Atomic(At::Add, p, x, NONE), t),
                    _ => self.put(Op::Atomic(At::Cas, p, x, y), t),
                };
            }
            16 | 17 => self.one_more_address(),
            18 | 19 => self.repeat_a_step(),
            _ if self.functions_to_call > 0 => {
                let g = self.d.below(self.functions_to_call as usize) as Gid;
                let (p, q) = (self.address(), self.address());
                let args = vec![self.any(T::I64), self.any(T::I32), p, q];
                self.f.calls.push(Call { to: Callee::Global(g), args, rets: (T::I64, T::No), abi: Abi::Own, never_returns: false, effect: EffectOnMemory::ALL, at: Span(0) });
                let o_that_it_may_change = self.d.below(BYTES_BEHIND_ADDRESS as usize / 8) as i32 * 8;
                self.put(Op::Load(p, o_that_it_may_change), T::I64);
                let c = self.put(Op::Call(self.f.calls.len() as u32 - 1), T::I64);
                if self.with_everything {
                    self.f.calls.last_mut().unwrap().rets.1 = SECOND;
                    self.put(Op::SecondResult(c), SECOND);
                }
                self.put(Op::Load(p, o_that_it_may_change), T::I64);
            }
            _ => {
                let (p, apart_or_the_same) = (self.address(), self.address());
                self.put(Op::CopyApartOrSame(p, apart_or_the_same, BYTES_BEHIND_ADDRESS), T::No);
            }
        }
    }
    fn some(&mut self, deep: usize) {
        let had = self.made_on_every_way.len();
        self.all(deep);
        if self.with_everything {
            self.make_it_matter(had);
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
                1 if deep > 0 => self.loop_that_counts(deep - 1),
                2 if deep > 0 && self.with_everything => if self.d.chance(70) { self.one_of_a_few(deep - 1) } else { self.loop_with_two_starts(deep - 1) },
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
            self.forget_what_was_made_since(n);
        }
        let v = self.param(end, t);
        self.made_on_every_way.push(v);
        self.b = end;
    }
    fn one_more_slot(&mut self) -> u32 {
        let s = self.f.slot(BYTES_BEHIND_ADDRESS as u64, 8);
        let v = self.f.add(Op::Slot(s, 0), T::I64);
        // WHY: No function may read what was never written.
        for o in 0..BYTES_BEHIND_ADDRESS as i32 / 8 {
            let x = self.any(T::I64);
            self.put(Op::Store(v, o * 8, x), T::No);
        }
        self.addresses.push(v);
        s
    }
    fn one_of_a_few(&mut self, deep: usize) {
        let (t, u) = (self.int(), self.int());
        let few = self.f.int(t, 7);
        let v = self.any(t);
        let c = if self.d.chance(70) { self.put(Op::Bin(Bin::And, v, few), t) } else { v };
        let mut keys: Vec<i64> = (0..1 + self.d.below(7)).map(|k| {
            let near_the_others = self.d.chance(80);
            if near_the_others { k as i64 } else { sign(self.d.number(), t) }
        }).collect();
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
            self.forget_what_was_made_since(n);
        }
        let v = self.param(end, u);
        self.made_on_every_way.push(v);
        self.b = end;
    }
    fn loop_with_two_starts(&mut self, deep: usize) {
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
            self.made_on_every_way.push(i);
            self.some(deep);
            let c = self.put(Op::Cmp(Cc::LtU, i, most), T::I8);
            let i = self.put(Op::Bin(Bin::Add, i, one), T::I64);
            self.f.blocks[self.b].end = End::If(c, To { b: next as B, args: vec![i] }, To::new(end as B));
            self.forget_what_was_made_since(n);
        }
        self.b = end;
    }
    fn loop_that_counts(&mut self, deep: usize) {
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
        self.addresses.push(p);
        self.b = head;
        self.made_on_every_way.extend([i, v]);
        let c = self.put(Op::Cmp(Cc::LtU, i, most), T::I8);
        self.f.blocks[head].end = End::If(c, To::new(body as B), To::new(end as B));
        let n = self.there();
        self.b = body;
        let slot_that_is_new_each_time = self.d.chance(50).then(|| self.one_more_slot());
        self.some(deep);
        let next = self.any(t);
        if let Some(s) = slot_that_is_new_each_time {
            let leads_elsewhere = self.addresses[0];
            self.addresses.truncate(n.1);
            self.put(Op::Store(self.slot_for_an_address, 0, leads_elsewhere), T::No);
            self.put(Op::SlotDone(s), T::No);
        }
        let then = self.address();
        let i = self.put(Op::Bin(Bin::Add, i, one), T::I64);
        self.f.blocks[self.b].end = End::Goto(To { b: head as B, args: vec![i, next, then] });
        self.forget_what_was_made_since(n);
        self.b = end;
    }
}
pub const SECOND: T = T::I16;
pub fn make(d: &mut Dice, functions_to_call: u32, with_everything: bool) -> Func {
    make_with(d, functions_to_call, with_everything, false)
}
fn make_with(d: &mut Dice, functions_to_call: u32, with_everything: bool, with_shared_fields: bool) -> Func {
    let short_enough_that_a_single_step_shows_to_callers = d.chance(30);
    let left = if short_enough_that_a_single_step_shows_to_callers { 1 + d.below(3) } else { 10 + d.below(60) };
    let mut m = Make { f: Func::new(), b: 0, made_on_every_way: vec![], addresses: vec![], functions_to_call, left, with_everything, places: vec![], slot_for_an_address: NONE, look_at_that_slot: false, numbers_in_it: vec![], with_shared_fields, d };
    m.block();
    for t in [T::I64, T::I32] {
        let v = m.param(0, t);
        m.made_on_every_way.push(v);
    }
    for i in 2..4 {
        let v = m.param(0, T::I64);
        m.addresses.push(v);
        m.f.address_params |= 1 << i;
    }
    if with_everything {
        let s = m.f.slot(8, 8);
        let (v, zero) = (m.f.add(Op::Slot(s, 0), T::I64), m.f.int(T::I64, 0));
        m.put(Op::Store(v, 0, zero), T::No);
    }
    let s = m.f.slot(8, 8);
    m.slot_for_an_address = m.f.add(Op::Slot(s, 0), T::I64);
    m.put(Op::Store(m.slot_for_an_address, 0, m.addresses[0]), T::No);
    // WHY: What is looked at stays on the stack, and others could know of it.
    m.look_at_that_slot = m.d.chance(50);
    for _ in 0..m.d.below(3) {
        m.one_more_slot();
    }
    m.some(3);
    let mut v = if with_everything {
        let sum = m.f.add(Op::Slot(0, 0), T::I64);
        m.put(Op::Load(sum, 0), T::I64)
    } else { m.any(T::I64) };
    let let_more_of_it_matter_in_the_end = !with_everything && m.d.chance(50);
    if let_more_of_it_matter_in_the_end {
        let few = m.f.int(T::I64, 7);
        for x in m.made_on_every_way.clone().into_iter().rev().take(16) {
            let x = if m.f.t(x) == T::I64 { x } else { m.put(Op::Conv(Conv::SignExtend, x), T::I64) };
            v = m.put(Op::Bin(Bin::Rol, v, few), T::I64);
            v = m.put(Op::Bin(Bin::Xor, v, x), T::I64);
        }
    }
    m.f.blocks[m.b].end = End::Return(vec![v]);
    m.f.rets = (T::I64, T::No);
    if with_everything {
        let w = m.any(SECOND);
        m.f.blocks[m.b].end = End::Return(vec![v, w]);
        m.f.rets.1 = SECOND;
    }
    let stays_on_its_own = m.d.chance(50);
    if stays_on_its_own {
        m.f.inline = Inline::Never;
    }
    m.f
}

fn with_one_thing_changed(d: &mut Dice, f: &Func) -> Func {
    let mut g = f.clone();
    let (v, b) = (d.below(g.all.len()), d.below(g.blocks.len()));
    match d.below(14) {
        0 if !g.calls.is_empty() => {
            let c = d.below(g.calls.len());
            match d.below(3) {
                0 => g.calls[c].args.swap(2, 3),
                1 => g.calls[c].to = Callee::Global(99),
                _ => g.calls[c].at = Span(7),
            }
            let swapped_the_same_address = g.calls[c].args == f.calls[c].args;
            if swapped_the_same_address {
                g.calls[c].never_returns ^= true;
            }
        }
        1 => g.slots[0].size += 1,
        2 => g.address_params ^= 1,
        3 => g.params_nobody_else_uses ^= 1,
        4 => g.params_nobody_writes ^= 1,
        5 => g.inline = if g.inline == Inline::Never { Inline::May } else { Inline::Never },
        6 => g.has_contract_or_proof ^= true,
        7 => g.effect.said_to_be_rare ^= true,
        8 => g.blocks[b].cold ^= true,
        9 => g.all[v].t = if g.all[v].t == T::I8 { T::I16 } else { T::I8 },
        10 => g.blocks[b].end = match g.blocks[b].end.clone() {
            End::Goto(mut t) => { t.b += 1; End::Goto(t) }
            End::If(c, x, y) => End::If(c, y, x),
            _ => End::Never,
        },
        11 => drop(g.blocks[b].all.push(v as V)),
        12 => g.first_param_is_empty_room_for_the_result ^= true,
        _ => g.all[v].op = match g.all[v].op {
            Op::Int(n) => Op::Int(n ^ 1),
            Op::Bin(b, x, y) => Op::Bin(if b == Bin::Add { Bin::Sub } else { Bin::Add }, x, y),
            Op::CheckedBin(b, s, x, y, _) => Op::CheckedBin(b, s, x, y, Span(9)),
            Op::Load(p, o) => Op::Load(p, o + 1),
            _ => Op::Gone,
        },
    }
    g
}
pub struct Others<'a>(pub &'a [&'static Func], pub u64);
impl World for Others<'_> {
    fn constant_data(&self, _: Gid) -> Option<&'static Blob> { None }
    fn means(&self, _: Gid) -> Means<'_> { Means::Other }
    fn helper(&self, _: MemoryHelper) -> Gid { unreachable!() }
    fn called_only_once(&self, g: Gid) -> bool { self.1 >> g & 1 != 0 }
    fn body_to_inline(&self, g: Gid) -> Option<&Func> { self.0.get(g as usize).copied() }
}
pub fn start_of_areas(x: i64) -> Vec<Vec<u8>> {
    (0..2).map(|k| (0..BYTES_BEHIND_ADDRESS as u64).map(|i| (x as u64).wrapping_mul(i * 31 + k * 7 + 1).to_le_bytes()[2]).collect()).collect()
}
pub type Said = (Result<[i64; 2], Stop>, Vec<Vec<u8>>);
pub fn try_out(all: &[&'static Func], f: &Func, args: [i64; 2], same: bool) -> Said {
    let areas = start_of_areas(args[0]);
    let code = |g: Gid| all[g as usize];
    let mut e = Eval { code: &code, areas, steps_left: 200_000 };
    let r = e.run(f, &[args[0], sign(args[1], T::I32), FIRST_AREA, if same { FIRST_AREA } else { SECOND_AREA }]);
    e.areas.truncate(2);
    (r, e.areas)
}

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
fn does_when_fast_too(f: &Func, x: i64) -> Result<[i64; 2], Stop> {
    let g = optimise(f.clone(), &Others(&[], 0));
    let (want, is) = (try_out(&[], f, [x, 5], false), try_out(&[], &g, [x, 5], false));
    assert!(want == is, "with {x}: {want:?} became {is:?}\n{f}\nbecame\n{g}");
    want.0
}
fn what_uses_something_that_never_fits_can_be_anything() {
    let f = by_hand(|f, put, x, _| {
        let (three, four, seven, most) = (f.int(T::I64, 3), f.int(T::I64, 4), f.int(T::I64, 7), f.int(T::I64, 100));
        let a = put(f, Op::Bin(Bin::And, x, three), T::I64);
        let never_fits = put(f, Op::CheckedBin(Bin::Sub, false, a, four, Span(0)), T::I64);
        let b = put(f, Op::Bin(Bin::And, x, seven), T::I64);
        let c = put(f, Op::Bin(Bin::Or, never_fits, b), T::I64);
        put(f, Op::StopUnlessLess(c, most, Span(0)), T::No);
        c
    });
    assert_eq!(does_when_fast_too(&f, 5), Err(Stop::FailedCheck));
}
fn what_is_written_at_a_remainder_can_be_read_after_it() {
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
    let remainder_is_the_most_it_can_be = 20;
    assert_eq!(does_when_fast_too(&f, remainder_is_the_most_it_can_be), Ok([20, 0]));
}
fn a_copy_of_one_of_two_is_not_read_from_the_original_once_that_is_over() {
    let f = by_hand(|f, put, x, _| {
        let slots: Vec<V> = (0..3).map(|_| { let s = f.slot(32, 8); f.add(Op::Slot(s, 0), T::I64) }).collect();
        for k in 0..8 {
            put(f, Op::Store(slots[k / 4], k as i32 % 4 * 8, x), T::No);
        }
        let ten = f.int(T::I64, 10);
        let c = put(f, Op::Cmp(Cc::LtU, x, ten), T::I8);
        let p = put(f, Op::Select(c, slots[0], slots[1]), T::I64);
        put(f, Op::CopyApartOrSame(slots[2], p, 32), T::No);
        put(f, Op::SlotDone(0), T::No);
        let v = put(f, Op::Load(slots[2], 16), T::I64);
        let (three, eight) = (f.int(T::I64, 3), f.int(T::I64, 8));
        let k = put(f, Op::Bin(Bin::And, x, three), T::I64);
        let k = put(f, Op::Bin(Bin::Mul, k, eight), T::I64);
        let q = put(f, Op::Bin(Bin::Add, slots[2], k), T::I64);
        let keeps_the_copy_in_memory = put(f, Op::Load(q, 0), T::I64);
        put(f, Op::Bin(Bin::Xor, v, keeps_the_copy_in_memory), T::I64)
    });
    assert_eq!(does_when_fast_too(&f, 5), Ok([0, 0]));
}
fn two_places_that_are_only_copied_to_each_other_go_away() {
    let f = by_hand(|f, put, x, _| {
        let [p, q] = [(); 2].map(|_| { let s = f.slot(400, 8); f.add(Op::Slot(s, 0), T::I64) });
        put(f, Op::Store(p, 8, x), T::No);
        put(f, Op::CopyApartOrSame(q, p, 400), T::No);
        put(f, Op::CopyApartOrSame(p, q, 400), T::No);
        x
    });
    assert_eq!(does_when_fast_too(&f, 5), Ok([5, 0]));
    assert_eq!(optimise(f, &Others(&[], 0)).steps(), 1);
}
fn read_from_a_place_filled_elsewhere(then: impl Fn(&mut Func, &mut dyn FnMut(&mut Func, Op, T) -> V, [V; 2], V)) -> (Func, usize) {
    let f = by_hand(|f, put, x, _| {
        let [made, wanted] = [(); 2].map(|_| { let s = f.slot(400, 8); f.add(Op::Slot(s, 0), T::I64) });
        let (most, eight) = (f.int(T::I64, 31), f.int(T::I64, 8));
        let k = put(f, Op::Bin(Bin::And, x, most), T::I64);
        let k = put(f, Op::Bin(Bin::Mul, k, eight), T::I64);
        let q = put(f, Op::Bin(Bin::Add, made, k), T::I64);
        put(f, Op::Store(q, 0, x), T::No);
        put(f, Op::CopyApartOrSame(wanted, made, 400), T::No);
        then(f, put, [made, wanted], x);
        let q = put(f, Op::Bin(Bin::Add, wanted, k), T::I64);
        put(f, Op::Load(q, 0), T::I64)
    });
    let g = optimise(f.clone(), &Others(&[], 0));
    let copies = g.blocks.iter().flat_map(|b| &b.all).filter(|i| matches!(g.op(**i), Op::CopyApartOrSame(..))).count();
    (f, copies)
}
fn what_is_only_made_to_be_copied_is_made_there() {
    let (f, copies) = read_from_a_place_filled_elsewhere(|_, _, _, _| {});
    assert_eq!((does_when_fast_too(&f, 5), copies), (Ok([5, 0]), 0));
}
fn what_is_written_after_it_was_copied_stays_out_of_the_copy() {
    let (f, copies) = read_from_a_place_filled_elsewhere(|f, put, [made, _], x| {
        let (most, eight, other) = (f.int(T::I64, 31), f.int(T::I64, 8), f.int(T::I64, 77));
        let k = put(f, Op::Bin(Bin::And, x, most), T::I64);
        let k = put(f, Op::Bin(Bin::Mul, k, eight), T::I64);
        let q = put(f, Op::Bin(Bin::Add, made, k), T::I64);
        put(f, Op::Store(q, 0, other), T::No);
        let read_again = put(f, Op::Load(q, 0), T::I64);
        put(f, Op::Store(x, 0, read_again), T::No);
    });
    let an_address = FIRST_AREA + 8;
    assert_eq!((does_when_fast_too(&f, an_address), copies), (Ok([an_address, 0]), 1));
}
fn what_a_check_guards_is_not_read_before_it() {
    let mut f = Func::new();
    f.blocks.extend((0..3).map(|_| Block { params: vec![], all: vec![], end: End::Never, cold: false }));
    let (row, guarded) = (f.add(Op::Param(0), T::I64), f.add(Op::Param(1), T::I64));
    f.blocks[0].params = vec![row, guarded];
    let (k, sum) = (f.add(Op::Param(0), T::I64), f.add(Op::Param(1), T::I64));
    f.blocks[1].params = vec![k, sum];
    let (none, one, eight, most) = (f.int(T::I64, 0), f.int(T::I64, 1), f.int(T::I64, 8), f.int(T::I64, 30));
    f.blocks[0].end = End::Goto(To { b: 1, args: vec![none, none] });
    let mut put = |op, t| { let v = f.add(op, t); f.blocks[1].all.push(v); v };
    let at = put(Op::Bin(Bin::Mul, k, eight), T::I64);
    let at = put(Op::Bin(Bin::Add, row, at), T::I64);
    let x = put(Op::Load(at, 0), T::I64);
    let twice = put(Op::CheckedBin(Bin::Add, false, x, x, Span(0)), T::I64);
    let y = put(Op::Load(guarded, 0), T::I64);
    let more = put(Op::Bin(Bin::Add, sum, twice), T::I64);
    let more = put(Op::Bin(Bin::Add, more, y), T::I64);
    let next = put(Op::Bin(Bin::Add, k, one), T::I64);
    let c = put(Op::Cmp(Cc::LtU, next, most), T::I8);
    f.blocks[1].end = End::If(c, To { b: 1, args: vec![next, more] }, To { b: 2, args: vec![more] });
    let r = f.add(Op::Param(0), T::I64);
    f.blocks[2].params = vec![r];
    f.blocks[2].end = End::Return(vec![r]);
    f.rets = (T::I64, T::No);
    sound(&f).unwrap();
    let mut g = f.clone();
    many_at_a_time(&mut g);
    let nothing_is_there = 0;
    let run = |f: &Func| Eval { code: &|_| unreachable!(), areas: vec![vec![0xff; 400]], steps_left: 9999 }.run(f, &[FIRST_AREA, nothing_is_there]);
    assert_eq!([run(&f), run(&g)], [Err(Stop::FailedCheck), Err(Stop::FailedCheck)], "{g}");
}
fn a_constant_table_is_read_in_place_unless_its_copy_could_change() {
    #[derive(Clone, Copy, Debug)]
    enum Copied {
        OnlyRead,
        Written,
        AddressStored,
        AddressReturned,
    }
    for (copied, copies) in [(Copied::OnlyRead, 0), (Copied::Written, 1), (Copied::AddressStored, 1), (Copied::AddressReturned, 1)] {
        let f = by_hand(|f, put, x, y| {
            let s = f.slot(400, 8);
            let (p, table, most, size) = (f.add(Op::Slot(s, 0), T::I64), f.add(Op::Global(TABLE, 0), T::I64), f.int(T::I64, 31), f.int(T::I64, 8));
            put(f, Op::CopyApartOrSame(p, table, 400), T::No);
            let i = put(f, Op::Bin(Bin::And, x, most), T::I64);
            let o = put(f, Op::Bin(Bin::Mul, i, size), T::I64);
            let q = put(f, Op::Bin(Bin::Add, p, o), T::I64);
            match copied {
                Copied::Written => drop(put(f, Op::Store(q, 0, y), T::No)),
                Copied::AddressStored => drop(put(f, Op::Store(x, 0, q), T::No)),
                Copied::AddressReturned => return put(f, Op::Bin(Bin::Xor, q, x), T::I64),
                Copied::OnlyRead => {}
            }
            put(f, Op::Load(q, 8), T::I64)
        });
        let g = optimise(f, &TableOutside);
        let left = g.blocks.iter().flat_map(|b| &b.all).filter(|i| matches!(g.op(**i), Op::CopyApartOrSame(..))).count();
        assert_eq!(left, copies, "{copied:?}: {g}");
    }
}
const TABLE: Gid = 3;
struct TableOutside;
impl World for TableOutside {
    fn constant_data(&self, g: Gid) -> Option<&'static Blob> {
        (g == TABLE).then(|| &*Box::leak(Box::new(Blob { bytes: vec![1; 400], links: vec![], align: 8 })))
    }
    fn means(&self, _: Gid) -> Means<'_> { Means::Other }
    fn helper(&self, _: MemoryHelper) -> Gid { unreachable!() }
    fn called_only_once(&self, _: Gid) -> bool { false }
    fn body_to_inline(&self, _: Gid) -> Option<&Func> { None }
}

struct IsOptimisedAgain<'a>(Others<'a>);
impl World for IsOptimisedAgain<'_> {
    fn constant_data(&self, g: Gid) -> Option<&'static Blob> { self.0.constant_data(g) }
    fn means(&self, g: Gid) -> Means<'_> { self.0.means(g) }
    fn helper(&self, h: MemoryHelper) -> Gid { self.0.helper(h) }
    fn called_only_once(&self, g: Gid) -> bool { self.0.called_only_once(g) }
    fn body_to_inline(&self, g: Gid) -> Option<&Func> { self.0.body_to_inline(g) }
    fn is_optimised_again_with_facts_later(&self) -> bool { true }
}
struct KnowsWholeProgram<'a>(Others<'a>, WholeSeenFrom<'a>);
impl World for KnowsWholeProgram<'_> {
    fn constant_data(&self, g: Gid) -> Option<&'static Blob> { self.0.constant_data(g) }
    fn means(&self, g: Gid) -> Means<'_> { self.0.means(g) }
    fn helper(&self, h: MemoryHelper) -> Gid { self.0.helper(h) }
    fn called_only_once(&self, _: Gid) -> bool { false }
    fn body_to_inline(&self, g: Gid) -> Option<&Func> { self.0.body_to_inline(g) }
    fn whole_program_facts(&self) -> Option<&dyn Facts> { Some(&self.1) }
}
struct WholeOutcome {
    returned: usize,
    steps_alone: usize,
    steps_with_what_others_say: usize,
}
fn whole_program(seed: u64) -> WholeOutcome {
    let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    (0..4).for_each(|_| { d.next(); });
    let (n, more) = (2 + d.below(3) as u32, d.chance(50));
    let (mut raw, mut fast): (Vec<&'static Func>, Vec<&'static Func>) = (vec![], vec![]);
    for k in 0..n {
        let mut f = make_with(&mut d, k, more, true);
        let leaves_something_to_know_from_elsewhere = d.chance(70);
        if leaves_something_to_know_from_elsewhere {
            f.inline = Inline::Never;
        }
        sound(&f).unwrap_or_else(|e| panic!("seed {seed}: the test itself made something wrong: {e}\n{f}"));
        let g = optimise(f.clone(), &IsOptimisedAgain(Others(&fast, 0)));
        raw.push(Box::leak(Box::new(f)));
        fast.push(Box::leak(Box::new(g)));
    }
    let all: Vec<(Gid, &'static Func)> = fast.iter().enumerate().map(|(i, f)| (i as Gid, *f)).collect();
    let only_the_last_one: Set<Gid> = [n - 1].into_iter().collect();
    let in_fields_if_that_can_be_said: Vec<Option<i64>> = (0..FIELDS).map(|k| match d.below(6) { 0 => None, 1 | 2 => Some(sign(d.number(), INTS[k % 4])), _ => Some(0) }).collect();
    let start = |o: SaidOfNumber| in_fields_if_that_can_be_said[o.n() as usize - 1].map(|n| Reach::one(n, INTS[(o.n() as usize - 1) % 4]));
    let known = Whole::new(&Start { all: &all, called_by_anybody: &only_the_last_one, always: &|_| None, before_it_runs: &start, from_before: &|_, _, make| make() });
    let last: Vec<&'static Func> = all.iter().map(|(g, f)| {
        let w = KnowsWholeProgram(Others(&fast, 0), WholeSeenFrom { whole: &known, me: *g, always: &|_| None });
        let mut h = optimise_again_with_facts(f, &w);
        settle_well(&mut h, &w);
        sound(&h).unwrap_or_else(|e| panic!("seed {seed}: {e}\n{f}\nbecame\n{h}"));
        &*Box::leak(Box::new(h))
    }).collect();
    let looks: Vec<&'static Func> = all.iter().map(|(g, f)| {
        let mut h = (*f).clone();
        check_spans_when_it_runs(&mut h, &WholeSeenFrom { whole: &known, me: *g, always: &|_| None });
        &*Box::leak(Box::new(h))
    }).collect();
    let mut returned = 0;
    for _ in 0..6 {
        let (args, same, other) = ([d.number(), d.number()], d.chance(30), d.next() as i64);
        let run = |all: &[&'static Func]| {
            let mut areas = start_of_areas(args[0]);
            areas.push(in_fields_if_that_can_be_said.iter().flat_map(|n| n.unwrap_or(other).to_le_bytes()).collect());
            let code = |g: Gid| all[g as usize];
            let mut e = Eval { code: &code, areas, steps_left: 200_000 };
            let r = e.run(all[n as usize - 1], &[args[0], sign(args[1], T::I32), FIRST_AREA, if same { FIRST_AREA } else { SECOND_AREA }]);
            e.areas.truncate(3);
            (r, e.areas)
        };
        let (want, is, looked) = (run(&raw), run(&last), run(&looks));
        let right = looked.0 == want.0 || matches!(want.0, Err(Stop::TooManySteps)) || looked.0 == Err(Stop::TooManySteps);
        let right = right && match &want.0 {
            Err(Stop::TooManySteps) => true,
            Err(Stop::MadeWrong(why)) => panic!("seed {seed}: the test itself made something wrong: {why}"),
            Err(_) => is.0 == Err(Stop::FailedCheck),
            Ok(_) => { returned += 1; want == is }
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
    let alone: Vec<&'static Func> = fast.iter().map(|f| {
        let mut h = optimise_again_with_facts(f, &Others(&fast, 0));
        settle_well(&mut h, &Others(&fast, 0));
        &*Box::leak(Box::new(h))
    }).collect();
    WholeOutcome { returned, steps_alone: steps(&alone), steps_with_what_others_say: steps(&last) }
}
struct NumbersBetween([Reach; 2]);
impl Facts for NumbersBetween {
    fn of(&self, _: SaidOfNumber, t: T) -> Reach { Reach::all(t) }
    fn param(&self, i: usize, _: T) -> Reach { self.0[i] }
    fn ret(&self, _: &Call, _: bool, t: T) -> Reach { Reach::all(t) }
}
struct KnowsNumbers<'a>(Others<'a>, NumbersBetween);
impl World for KnowsNumbers<'_> {
    fn constant_data(&self, _: Gid) -> Option<&'static Blob> { None }
    fn means(&self, _: Gid) -> Means<'_> { Means::Other }
    fn helper(&self, _: MemoryHelper) -> Gid { unreachable!() }
    fn called_only_once(&self, _: Gid) -> bool { false }
    fn body_to_inline(&self, g: Gid) -> Option<&Func> { self.0.body_to_inline(g) }
    fn whole_program_facts(&self) -> Option<&dyn Facts> { Some(&self.1) }
}
fn returned_with_numbers_near_the_ends(seed: u64) -> usize {
    let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    (0..4).for_each(|_| { d.next(); });
    let t = INTS[if d.chance(50) { 3 } else { d.below(4) }];
    let half = i64::MAX >> (64 - t.size() * 8);
    let starts = [0, 0, half, -half - 1, if t == T::I64 { [MOST_TO_GROW_SLOWLY_FROM, FARTHEST_IF_SLOW][d.below(2)] as i64 } else { half / 2 }];
    let mut one = || {
        let (at, signed) = (starts[d.below(5)], d.chance(50));
        let mut n = || sign(at.wrapping_add(d.below(13) as i64 - 4), t);
        let read = |n: i64| if signed { n as i128 } else { cut(n, t) as i128 };
        let (a, b) = (n(), if n() & 1 != 0 { sign(starts[at as usize % 5], t) } else { n() });
        let (a, b) = (read(a).min(read(b)), read(a).max(read(b)));
        let near_the_ends: Vec<i64> = (0..3).flat_map(|k| [a + k, b - k]).filter(|n| (a..=b).contains(n)).map(|n| sign(n as i64, t)).collect();
        (Reach::from(a, b, signed, t), near_the_ends)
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
        0 | 1 => put(&mut f, 0, Op::CheckedBin(b, signed, x, y, Span(0)), t),
        2 => {
            put(&mut f, 0, Op::StopUnlessLess(x, y, Span(0)), T::No);
            x
        }
        3 => put(&mut f, 0, Op::Un([Un::Not, Un::Leading, Un::Trailing, Un::Ones][d.below(4)], x), t),
        4 => {
            let c = put(&mut f, 0, Op::Cmp(cc, x, y), T::I8);
            put(&mut f, 0, if d.chance(50) { Op::Select(c, x, y) } else { Op::Select(c, y, x) }, t)
        }
        5 => {
            let to = INTS[d.below(4)];
            let c = [Conv::ZeroExtend, Conv::SignExtend][d.below(2)];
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
        let all: Vec<V> = [x, y, z].into_iter().map(|v| put(&mut f, b, Op::HideWhatIsKnown(v), t)).collect();
        let v = put(&mut f, b, Op::Bin(Bin::Xor, all[0], all[1]), t);
        let c = put(&mut f, b, Op::Cmp(cc, z, w), T::I8);
        let c = put(&mut f, b, Op::Select(c, v, all[2]), t);
        f.blocks[b].end = End::Return(vec![c, all[2]]);
    }
    f.rets = (t, t);
    sound(&f).unwrap_or_else(|e| panic!("seed {seed}: the test itself made something wrong: {e}\n{f}"));
    let world = KnowsNumbers(Others(&[], 0), NumbersBetween([p, q]));
    let mut looks = f.clone();
    check_spans_when_it_runs(&mut looks, &world.1);
    let known = optimise_again_with_facts(&f, &world);
    sound(&known).unwrap_or_else(|e| panic!("seed {seed}: {e}\n{f}\nbecame\n{known}"));
    let mut out = 0;
    for x in &xs {
        for y in &ys {
            let run = |f: &Func| Eval { code: &|_| unreachable!(), areas: vec![], steps_left: 1000 }.run(f, &[*x, *y]);
            let want = run(&f);
            let divides_by_zero_without_a_check = matches!(want, Err(Stop::MadeWrong(_)));
            if divides_by_zero_without_a_check {
                continue;
            }
            let (is, looked) = (run(&known), run(&looks));
            assert!(want == is && want == looked, "seed {seed}, with {x} and {y} of {p:?} and {q:?}: {want:?} became {is:?}, and {looked:?} when looking at each number\n{f}\nbecame\n{known}\nand to look\n{looks}");
            out += want.is_ok() as usize;
        }
    }
    out
}
fn what_starts_near_the_end_of_slow_numbers_goes_past_it() {
    for start in (0..40).map(|k| FARTHEST_IF_SLOW as i64 - k) {
        let mut f = Func::new();
        f.blocks.extend((0..4).map(|_| Block { params: vec![], all: vec![], end: End::Never, cold: false }));
        let mut param = |b: usize, k| { let v = f.add(Op::Param(k), T::I64); f.blocks[b].params.push(v); v };
        let (x, n, i, j, k) = (param(0, 0), param(0, 1), param(1, 0), param(1, 1), param(1, 2));
        let (zero, one, eight) = (f.int(T::I64, 0), f.int(T::I64, 1), f.int(T::I64, 8));
        let mut put = |b: usize, op, t| { let v = f.add(op, t); f.blocks[b].all.push(v); v };
        let more = put(1, Op::Cmp(Cc::LtU, k, n), T::I8);
        let next = [(i, eight), (j, eight), (k, one)].map(|(a, by)| put(2, Op::Bin(Bin::Add, a, by), T::I64));
        let c = put(3, Op::Cmp(Cc::Eq, n, one), T::I8);
        let (grew_slowly, did_not) = (j, x);
        let s = put(3, Op::Select(c, grew_slowly, did_not), T::I64);
        let s = put(3, Op::Bin(Bin::Add, s, eight), T::I64);
        let (s, i) = (put(3, Op::HideWhatIsKnown(s), T::I64), put(3, Op::HideWhatIsKnown(i), T::I64));
        f.blocks[0].end = End::Goto(To { b: 1, args: vec![x, zero, zero] });
        f.blocks[1].end = End::If(more, To { b: 2, args: vec![] }, To { b: 3, args: vec![] });
        f.blocks[2].end = End::Goto(To { b: 1, args: next.to_vec() });
        f.blocks[3].end = End::Return(vec![s, i]);
        f.rets = (T::I64, T::I64);
        sound(&f).unwrap();
        let mut looks = f.clone();
        check_spans_when_it_runs(&mut looks, &NumbersBetween([Reach::from(0, start as i128, false, T::I64), Reach::all(T::I64)]));
        for n in [0, 1, 6] {
            let run = |f: &Func| Eval { code: &|_| unreachable!(), areas: vec![], steps_left: 1000 }.run(f, &[start, n]);
            assert!(run(&f) == run(&looks), "from {start}, {n} times: {:?} became {:?}\n{looks}", run(&f), run(&looks));
        }
    }
}
#[derive(Default)]
pub struct ManyAtATime {
    pub is_there: bool,
    pub was_used: bool,
}
fn is_no_number(e: T, bytes: &[u8]) -> bool {
    match e {
        T::F32 => f32::from_le_bytes(bytes.try_into().unwrap()).is_nan(),
        T::F64 => f64::from_le_bytes(bytes.try_into().unwrap()).is_nan(),
        _ => false,
    }
}
type Seen<'a> = (&'a Result<[i64; 2], Stop>, &'a Vec<Vec<u8>>);
fn same_but_for_the_bits_of_what_is_no_number(e: T, where_rows_start: [i64; 2], a: Seen, b: Seen) -> bool {
    let size = e.size() as usize;
    let same_result = match (a.0, b.0) {
        (Ok(x), Ok(y)) => x[0] == y[0] && (x[1] == y[1] || [x, y].iter().all(|r| is_no_number(e, &r[1].to_le_bytes()[..size]))),
        (x, y) => x == y,
    };
    same_result && a.1.iter().zip(b.1).zip(where_rows_start).all(|((x, y), start)| {
        let before_the_first = start as usize % size;
        let whole = before_the_first + (x.len() - before_the_first) / size * size;
        x[..before_the_first] == y[..before_the_first] && x[whole..] == y[whole..] && (before_the_first..whole).step_by(size).map(|at| at..at + size).all(|at| x[at.clone()] == y[at.clone()] || is_no_number(e, &x[at.clone()]) && is_no_number(e, &y[at]))
    })
}
pub type RunsElsewhere = Box<dyn Fn([i64; 4], &[Vec<u8>]) -> Said>;
pub fn loop_through_rows(seed: u64, elsewhere: impl Fn(&Func) -> Option<RunsElsewhere>) -> ManyAtATime {
    let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    (0..4).for_each(|_| { d.next(); });
    let mut f = Func::new();
    let e = [T::I8, T::I8, T::I16, T::I16, T::I32, T::I32, T::I64, T::I64, T::F32, T::F64][d.below(10)];
    let (e_size, as_int) = (e.size() as i64, T::int(e.size()));
    f.rets = (T::I64, as_int);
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
    let [many, colour, to, from] = [T::I64, as_int, T::I64, T::I64].map(|t| param(&mut f, start, t));
    let colour = if e.is_float() { put(&mut f, start, Op::Conv(Conv::SameBits, colour), e) } else { colour };
    let t = if d.chance(30) { T::I32 } else { T::I64 };
    let (up, first) = (d.chance(50), d.below(3) as i64);
    let (one, size, less) = (f.int(t, 1), f.int(T::I64, e_size), f.int(t, -1));
    let limit = if t == T::I32 { put(&mut f, start, Op::Conv(Conv::Cut, many), t) } else { many };
    let (counts, stop) = if up { (f.int(t, first), limit) } else { (limit, f.int(t, first)) };
    let mut args = vec![counts, to, from];
    let with_the_next_place = d.chance(40);
    if with_the_next_place {
        let next = put(&mut f, start, Op::Bin(Bin::Add, from, size), T::I64);
        let is_not_the_next_one = d.chance(10);
        args.push(if is_not_the_next_one { from } else { next });
    }
    let of_another_size = d.chance(15).then(|| f.int(T::I8, 120));
    args.extend(of_another_size);
    let collects: Vec<(usize, bool, V)> = if !e.is_float() && e_size >= 4 && d.chance(50) { (0..1 + d.below(2)).map(|_| {
        let n = if d.chance(70) { d.below(100) as i64 } else { d.number() };
        (d.below(10), d.chance(50), f.int(e, n))
    }).collect() } else { vec![] };
    args.extend(collects.iter().map(|c| c.2));
    let entry = To { b: head as B, args: args.clone() };
    f.blocks[start].end = End::Goto(entry.clone());
    let with_a_rare_way_in = d.chance(20);
    if with_a_rare_way_in {
        let (rare_way_in, never) = (new(&mut f), f.int(T::I64, 7));
        f.blocks[rare_way_in].cold = true;
        f.blocks[rare_way_in].end = End::Goto(entry.clone());
        let c = put(&mut f, start, Op::Cmp(Cc::Eq, many, never), T::I8);
        f.blocks[start].end = End::If(c, To::new(rare_way_in as B), entry);
    }
    let i = param(&mut f, head, t);
    let (p, q) = (param(&mut f, head, T::I64), param(&mut f, head, T::I64));
    let next = with_the_next_place.then(|| param(&mut f, head, T::I64));
    let of_another_size = of_another_size.map(|_| param(&mut f, head, T::I8));
    let collects: Vec<(usize, bool, V)> = collects.into_iter().map(|(how, signed, _)| (how, signed, param(&mut f, head, e))).collect();
    let by_number = t == T::I64 && up && d.chance(50);
    let stores = collects.is_empty() || d.chance(40);
    let place = |f: &mut Func, b: usize, base: V| if by_number {
        let by = f.int(T::I64, e_size.trailing_zeros() as i64);
        let o = put(f, b, Op::Bin(Bin::Shl, i, by), T::I64);
        put(f, b, Op::Bin(Bin::Add, base, o), T::I64)
    } else if base == to { p } else { q };
    let mut has = vec![colour];
    let check = |f: &mut Func, d: &mut Dice, b: usize| if d.chance(25) {
        let k = f.int(t, d.below(50) as i64);
        let sort = [Cc::Eq, Cc::GeU, Cc::GeS, Cc::GtU, Cc::GtS, Cc::LtU, Cc::LeS, Cc::Ne][d.below(8)];
        let c = put(f, b, Op::Cmp(sort, i, k), T::I8);
        put(f, b, Op::StopIf(c, 3, Span(0)), T::No);
    } else if d.chance(20) && t == T::I64 {
        put(f, b, Op::StopUnlessLess(i, many, Span(0)), T::No);
    } else if d.chance(10) {
        let k = f.int(T::I64, 9);
        let c = put(f, b, Op::Cmp(Cc::Eq, many, k), T::I8);
        put(f, b, Op::StopIf(c, 3, Span(0)), T::No);
    };
    let mut here = head;
    let rare_detour_at = d.chance(40).then(|| d.below(50) as i64);
    let work = |f: &mut Func, d: &mut Dice, b: usize, has: &mut Vec<V>| {
        for _ in 0..1 + d.below(5) {
            let any = |f: &mut Func, d: &mut Dice, has: &[V]| if d.chance(20) { let n = if d.chance(50) { d.below(9) as i64 } else { d.number() }; f.int(e, n) } else { has[has.len() - 1 - d.below(has.len().min(4))] };
            let v = match d.below(18) {
                0..5 => {
                    let base = if d.chance(70) { from } else { to };
                    let p = place(f, b, base);
                    let o = (d.below(4) as i64 * e_size - e_size) as i32;
                    put(f, b, Op::Load(p, o), e)
                }
                5 => {
                    let o = if e.is_float() { d.below(40 / e_size as usize) as i64 * e_size } else { d.below(40) as i64 };
                    put(f, b, Op::Load(if d.chance(50) { from } else { to }, o as i32), e)
                }
                6 | 7 if !e.is_float() => {
                    let (x, n) = (any(f, d, has), f.int(e, d.below(e_size as usize * 8) as i64));
                    put(f, b, Op::Bin([Bin::Shl, Bin::ShrU, Bin::ShrS, Bin::Rol][d.below(4)], x, n), e)
                }
                8 | 9 if by_number && !e.is_float() && e_size > 1 => {
                    let small = T::int(1 << d.below(e_size.trailing_zeros() as usize));
                    let by = f.int(T::I64, small.size().trailing_zeros() as i64);
                    let at = put(f, b, Op::Bin(Bin::Shl, i, by), T::I64);
                    let at = put(f, b, Op::Bin(Bin::Add, from, at), T::I64);
                    let x = put(f, b, Op::Load(at, d.below(5) as i32), small);
                    let x = if d.chance(30) { let n = f.int(small, d.below(300) as i64); put(f, b, Op::Bin([Bin::Add, Bin::Sub, Bin::And, Bin::Xor][d.below(4)], x, n), small) } else { x };
                    let x = put(f, b, Op::Conv(if d.chance(50) { Conv::ZeroExtend } else { Conv::SignExtend }, x), e);
                    if d.chance(40) { put(f, b, Op::Bin(Bin::Mul, x, x), e) } else { x }
                }
                10 | 11 if !e.is_float() => {
                    let (x, y, p, q) = (any(f, d, has), any(f, d, has), any(f, d, has), any(f, d, has));
                    let how = [Cc::Eq, Cc::Ne, Cc::LtU, Cc::LeU, Cc::GtU, Cc::GeU, Cc::LtS, Cc::LeS, Cc::GtS, Cc::GeS][d.below(10)];
                    let c = put(f, b, Op::Cmp(how, x, y), T::I8);
                    let (p, q) = if d.chance(40) { (x, y) } else { (p, q) };
                    if d.chance(30) && e != T::I8 { put(f, b, Op::Conv(Conv::ZeroExtend, c), e) } else { put(f, b, Op::Select(c, p, q), e) }
                }
                12 if !e.is_float() => {
                    let (x, y) = (any(f, d, has), any(f, d, has));
                    let few = f.int(e, 7);
                    let (x, y) = if d.chance(80) { (put(f, b, Op::Bin(Bin::And, x, few), e), put(f, b, Op::Bin(Bin::And, y, few), e)) } else { (x, y) };
                    let (how, signed) = if d.chance(60) { (Bin::Add, d.chance(50)) } else { (Bin::Sub, d.chance(80)) };
                    put(f, b, Op::CheckedBin(how, signed, x, y, Span(0)), e)
                }
                13 => {
                    let x = any(f, d, has);
                    put(f, b, Op::Un(if e.is_float() { [Un::Neg, Un::Sqrt, Un::Round(d.below(4) as u8)][d.below(3)] } else { [Un::Neg, Un::Not][d.below(2)] }, x), e)
                }
                14 if d.chance(10) && !e.is_float() => {
                    let (x, y) = (any(f, d, has), any(f, d, has));
                    let not_possible_many_at_a_time = Bin::Rol;
                    put(f, b, Op::Bin(not_possible_many_at_a_time, x, y), e)
                }
                _ => {
                    let (x, y) = (any(f, d, has), any(f, d, has));
                    let how = if e.is_float() { [Bin::Add, Bin::Sub, Bin::Mul, Bin::DivS, Bin::MinOrSecond, Bin::MaxOrSecond][d.below(6)] } else { [Bin::Add, Bin::Sub, Bin::Mul, Bin::And, Bin::Or, Bin::Xor][d.below(6)] };
                    put(f, b, Op::Bin(how, x, y), e)
                }
            };
            has.push(v);
            if stores && d.chance(40) {
                let p = place(f, b, if d.chance(85) { to } else { from });
                put(f, b, Op::Store(p, (d.below(3) as i64 * e_size - e_size) as i32, v), T::No);
            }
        }
    };
    check(&mut f, &mut d, here);
    work(&mut f, &mut d, here, &mut has);
    if let Some(k) = rare_detour_at {
        let k = f.int(t, k);
        let c = put(&mut f, here, Op::Cmp(Cc::Eq, i, k), T::I8);
        let (v, other) = (param(&mut f, body, e), f.int(e, 77));
        f.blocks[rare].end = End::Goto(To { b: body as B, args: vec![other] });
        f.blocks[here].end = End::If(c, To::new(rare as B), To { b: body as B, args: vec![has[has.len() - 1]] });
        has.push(v);
        here = body;
        check(&mut f, &mut d, here);
        work(&mut f, &mut d, here, &mut has);
    }
    let (last, at) = (has[has.len() - 1], place(&mut f, here, to));
    if stores { put(&mut f, here, Op::Store(at, 0, last), T::No); }
    let j = put(&mut f, here, Op::Bin(Bin::Add, i, if up { one } else { less }), t);
    let on = |f: &mut Func, v: V| put(f, here, Op::Bin(Bin::Add, v, size), T::I64);
    let mut back = vec![j, on(&mut f, p)];
    match next {
        Some(n) => { let m = on(&mut f, n); back.extend([n, m]) }
        None => back.push(on(&mut f, q)),
    }
    if let Some(v) = of_another_size {
        let some = f.int(T::I8, d.below(2) as i64);
        back.push(put(&mut f, here, Op::Bin(Bin::Add, v, some), T::I8));
    }
    let sums: Vec<V> = collects.iter().map(|(how, signed, so_far)| {
        let v = has[has.len() - 1 - d.below(has.len().min(3))];
        match how {
            0..4 => put(&mut f, here, Op::Bin([Bin::Add, Bin::Xor, Bin::Or, Bin::And][*how], *so_far, v), e),
            4 | 5 => {
                let c = put(&mut f, here, Op::Cmp(if *signed { [Cc::LtS, Cc::GtS] } else { [Cc::LeU, Cc::GtU] }[how - 4], v, *so_far), T::I8);
                put(&mut f, here, if d.chance(50) { Op::Select(c, *so_far, v) } else { Op::Select(c, v, *so_far) }, e)
            }
            6 => {
                let few = f.int(e, 3);
                let c = put(&mut f, here, Op::Cmp(Cc::Ne, v, few), T::I8);
                let more = put(&mut f, here, Op::Bin(Bin::Add, *so_far, v), e);
                put(&mut f, here, Op::Select(c, more, *so_far), e)
            }
            _ => {
                let by = f.int(e, d.below(e_size as usize * 8) as i64);
                let v = if d.chance(70) { put(&mut f, here, Op::Bin(Bin::ShrU, v, by), e) } else { v };
                put(&mut f, here, Op::CheckedBin(Bin::Add, *signed, *so_far, v, Span(0)), e)
            }
        }
    }).collect();
    back.extend(&sums);
    let last = if e.is_float() { put(&mut f, here, Op::Conv(Conv::SameBits, last), as_int) } else { sums.iter().fold(last, |a, b| put(&mut f, here, Op::Bin(Bin::Xor, a, *b), e)) };
    let (how_it_compares_at_the_end, leaves_if_so) = match (d.below(4), up) {
        (0, _) => (Cc::Eq, true),
        (1, _) => (Cc::Ne, false),
        (2, true) => (Cc::GeU, true),
        (2, false) => (Cc::LeU, true),
        (_, true) => (Cc::LtS, false),
        (_, false) => (Cc::GtS, false),
    };
    let turned = d.chance(30);
    let c = if turned { put(&mut f, here, Op::Cmp(how_it_compares_at_the_end.swap(), stop, j), T::I8) } else { put(&mut f, here, Op::Cmp(how_it_compares_at_the_end, j, stop), T::I8) };
    let (again, out) = (To { b: head as B, args: back }, To { b: end as B, args: vec![p, last] });
    let (x, y) = (param(&mut f, end, T::I64), param(&mut f, end, as_int));
    f.blocks[here].end = if leaves_if_so { End::If(c, out, again) } else { End::If(c, again, out) };
    let x = match of_another_size {
        Some(v) => {
            let v = put(&mut f, end, Op::Conv(Conv::ZeroExtend, v), T::I64);
            put(&mut f, end, Op::Bin(Bin::Xor, x, v), T::I64)
        }
        None => x,
    };
    f.blocks[end].end = End::Return(vec![x, y]);
    sound(&f).unwrap_or_else(|e| panic!("seed {seed}: the test itself made something wrong: {e}\n{f}"));

    let mut g = f.clone();
    many_at_a_time(&mut g);
    sound(&g).unwrap_or_else(|e| panic!("seed {seed}: {e}\n{f}\nbecame\n{g}"));
    let mut out = ManyAtATime { is_there: g.all.iter().any(|i| i.t.is_many()), was_used: false };
    let elsewhere = if out.is_there { elsewhere(&f) } else { None };
    for _ in 0..if out.is_there { 12 } else { 0 } {
        const APART: i64 = SECOND_AREA;
        let distance = match d.below(4) { 0 => 0, 1 => d.below(25) as i64 * e_size - 12 * e_size, 2 => d.below(50) as i64 - 25, _ => APART };
        let far_from_the_ends = 64;
        let to = FIRST_AREA + far_from_the_ends + d.below(4) as i64;
        let as_many_as_there_is_room_for = 480 / e_size as usize;
        let most = [14, 38, as_many_as_there_is_room_for.min(130)][d.below(3)];
        let args = [d.below(most) as i64, sign(d.number(), as_int), to, if distance == APART { APART + far_from_the_ends } else { to + distance }];
        let only_an_overflow_would_end_it = match how_it_compares_at_the_end {
            Cc::Eq | Cc::Ne => args[0] <= first,
            Cc::LeU => args[0] == 0,
            _ => false,
        };
        if only_an_overflow_would_end_it {
            continue;
        }
        let filled: Vec<Vec<u8>> = (0..2).map(|k| (0..640u64).map(|i| (seed ^ i << 8).wrapping_mul(i * 31 + k * 7 + 1).to_le_bytes()[2]).collect()).collect();
        let run = |f: &Func| {
            let areas = filled.clone();
            let mut e = Eval { code: &|_| unreachable!(), areas, steps_left: 20_000 };
            let r = e.run(f, &args);
            e.areas.truncate(2);
            (r, e.areas, e.steps_left)
        };
        let (want, is) = (run(&f), run(&g));
        if matches!(want.0, Err(Stop::TooManySteps | Stop::MadeWrong(_))) {
            continue;
        }
        let same_result_and_same_memory_even_if_it_stopped = (&want.0, &want.1) == (&is.0, &is.1);
        if !same_result_and_same_memory_even_if_it_stopped {
            eprintln!("seed {seed} with {args:?}: {:?} became {:?}\n{f}\nbecame\n{g}", want.0, is.0);
            std::process::exit(1);
        }
        // WHY: which bits a sum of two that are no number has isn't defined, and part of one, read as another number, can be anything.
        let no_number_is_read_in_parts = !e.is_float() || distance % e_size == 0;
        if let Some(run) = elsewhere.as_ref().filter(|_| no_number_is_read_in_parts) {
            let is = run(args, &filled);
            assert!(same_but_for_the_bits_of_what_is_no_number(e, [to, far_from_the_ends], (&want.0, &want.1), (&is.0, &is.1)), "seed {seed} with {args:?}: {:?} became {:?} elsewhere\n{f}\nmany at a time:\n{g}", want.0, is.0);
        }
        let has_more_steps_left = is.2 > want.2;
        out.was_used |= has_more_steps_left;
    }
    out
}
fn split_where_a_frame_starts(d: &mut Dice, f: &Func) -> Option<Func> {
    let some = |d: &mut Dice, percent| (0..f.blocks.len()).map(|_| d.chance(percent)).collect::<Vec<_>>();
    let mut needs = some(d, 40);
    needs[0] = false;
    let also = some(d, 10);
    split_off_what_needs_no_frame(f, needs, &|_, _| also.clone()).map(|(g, _)| g)
}
fn main() {
    what_uses_something_that_never_fits_can_be_anything();
    what_is_written_at_a_remainder_can_be_read_after_it();
    a_copy_of_one_of_two_is_not_read_from_the_original_once_that_is_over();
    two_places_that_are_only_copied_to_each_other_go_away();
    what_is_only_made_to_be_copied_is_made_there();
    what_is_written_after_it_was_copied_stays_out_of_the_copy();
    what_a_check_guards_is_not_read_before_it();
    a_constant_table_is_read_in_place_unless_its_copy_could_change();
    what_starts_near_the_end_of_slow_numbers_goes_past_it();
    let mut args = std::env::args().skip(1).map(|a| a.parse::<u64>().expect("random [how many] [first seed]"));
    let (n, first) = (args.next().unwrap_or(2000), args.next().unwrap_or(1));
    let (mut returned, mut stopped, mut long, mut before, mut after, mut calls, mut split) = (0, 0, 0, 0, 0, 0, 0);
    for seed in first..first + n {
        let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        (0..4).for_each(|_| { d.next(); });
        let with_everything = d.chance(50);
        let (mut raw, mut fast): (Vec<&'static Func>, Vec<&'static Func>) = (vec![], vec![]);
        for k in 0..1 + d.below(3) as u32 {
            let those_before_it = k;
            let f = make(&mut d, those_before_it, with_everything);
            sound(&f).unwrap_or_else(|e| panic!("seed {seed}: the test itself made something wrong: {e}\n{f}"));
            let (twin, other, call) = (f.clone(), with_one_thing_changed(&mut d, &f), |a, b| a == b);
            assert!(hash_without_whom_it_calls(&f) == hash_without_whom_it_calls(&twin) && same(&f, &twin, &call), "seed {seed}: it isn't the same as itself");
            assert!(!same(&f, &other, &call), "seed {seed}: these aren't the same\n{f}\n{other}");
            let g = optimise(f.clone(), &Others(&fast, d.next() & d.next()));
            sound(&g).unwrap_or_else(|e| panic!("seed {seed}: {e}\n{f}\nbecame\n{g}"));
            let mut last = g.clone();
            settle_well(&mut last, &Others(&fast, 0));
            many_at_a_time(&mut last);
            sound(&last).unwrap_or_else(|e| panic!("seed {seed}: {e}\n{g}\nbecame at the end\n{last}"));
            let with_a_late_frame = split_where_a_frame_starts(&mut Dice((seed * 4 + k as u64).wrapping_mul(0x517c_c1b7_2722_0a95) | 1), &last);
            with_a_late_frame.iter().for_each(|x| sound(x).unwrap_or_else(|e| panic!("seed {seed}: {e}\n{last}\nbecame with a late frame\n{x}")));
            split += with_a_late_frame.is_some() as usize;
            before += f.steps();
            after += g.steps();
            calls += g.blocks.iter().flat_map(|b| &b.all).filter(|i| matches!(g.op(**i), Op::Call(_))).count();
            raw.push(Box::leak(Box::new(f)));
            fast.push(Box::leak(Box::new(g)));
            for _ in 0..6 {
                let (args, same) = ([d.number(), d.number()], d.chance(30));
                let want = try_out(&raw, raw[k as usize], args, same);
                match want.0 {
                    Err(Stop::TooManySteps) => long += 1,
                    Err(Stop::MadeWrong(why)) => panic!("seed {seed}: the test itself made something wrong: {why}\n{}", raw[k as usize]),
                    Err(_) => stopped += 1,
                    Ok(_) => returned += 1,
                }
                for f in [fast[k as usize], &last].into_iter().chain(&with_a_late_frame) {
                    let is = try_out(&fast, f, args, same);
                    // WHY: What it wrote before it stopped can be anything, as nobody goes on after that.
                    let right = match want.0 {
                        Err(Stop::TooManySteps) => true,
                        Err(_) => is.0 == Err(Stop::FailedCheck),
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
        let x = whole_program(seed);
        (right, alone, known) = (right + x.returned, alone + x.steps_alone, known + x.steps_with_what_others_say);
    }
    println!("{} whole programs: {right} returned. {alone} steps became {known} with what the others say.", n / 2);
    assert!(right > n as usize && known * 100 < alone * 99 || n < 100);
    let ends: usize = (first..first + n * 2).map(returned_with_numbers_near_the_ends).sum();
    println!("{} steps near the ends: {ends} came out.", n * 2);
    assert!(ends > n as usize * 4);
    let (mut did, mut used) = (0, 0);
    for seed in first..first + n {
        let x = loop_through_rows(seed, |_| None);
        (did, used) = (did + x.is_there as u64, used + x.was_used as u64);
    }
    println!("{n} loops through rows: {did} go many at a time, and {used} of them did.");
    assert!(did * 8 > n && used * 2 > did || n < 100);
    println!("{split} functions only sometimes need a frame.");
    assert!(split * 20 > n as usize || n < 100);
    println!("{n} seeds: {returned} returned, {stopped} stopped and {long} took too long. {before} steps became {after}, with {calls} calls.");
    let few_seeds = n < 100;
    let looks_at_something = returned > stopped && stopped > 0 && after * 10 < before * 9 && calls * 4 > n as usize;
    assert!(looks_at_something || few_seeds);
}
