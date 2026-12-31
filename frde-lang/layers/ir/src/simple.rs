use crate::*;

type Undo = Box<dyn Fn(i64) -> Option<i64>>;

pub struct Chosen {
    pub from: V,
    pub is: Cc,
    pub limit: i64,
    pub back: Undo,
    pub otherwise: i64,
}

pub fn bin(b: Bin, x: i64, y: i64, t: T) -> Option<i64> {
    match b {
        Bin::And if t.is_float() => return Some(x & y),
        Bin::Or if t.is_float() => return Some(x | y),
        Bin::Xor if t.is_float() => return Some(x ^ y),
        _ => {}
    }
    if t == T::F64 {
        let (x, y) = (f64::from_bits(x as u64), f64::from_bits(y as u64));
        return Some(match b {
            Bin::Add => x + y,
            Bin::Sub => x - y,
            Bin::Mul => x * y,
            Bin::DivS => x / y,
            Bin::MinOrSecond => if x < y { x } else { y },
            Bin::MaxOrSecond => if x > y { x } else { y },
            _ => return None,
        }.to_bits() as i64);
    }
    if t == T::F32 {
        let (x, y) = (f32::from_bits(x as u32), f32::from_bits(y as u32));
        return Some(match b {
            Bin::Add => x + y,
            Bin::Sub => x - y,
            Bin::Mul => x * y,
            Bin::DivS => x / y,
            Bin::MinOrSecond => if x < y { x } else { y },
            Bin::MaxOrSecond => if x > y { x } else { y },
            _ => return None,
        }.to_bits() as i32 as i64);
    }
    let bits = t.size() * 8;
    let (sx, sy, ux, uy) = (sign(x, t), sign(y, t), cut(x, t), cut(y, t));
    let by = (uy & (bits - 1)) as u32;
    Some(sign(match b {
        Bin::Add => x.wrapping_add(y),
        Bin::Sub => x.wrapping_sub(y),
        Bin::Mul => x.wrapping_mul(y),
        Bin::DivS => { if sy == 0 { return None } sx.wrapping_div(sy) }
        Bin::DivU => { if uy == 0 { return None } (ux / uy) as i64 }
        Bin::RemS => { if sy == 0 { return None } sx.wrapping_rem(sy) }
        Bin::RemU => { if uy == 0 { return None } (ux % uy) as i64 }
        Bin::And => x & y,
        Bin::Or => x | y,
        Bin::Xor => x ^ y,
        Bin::Shl => x << by,
        Bin::ShrS => sx >> by,
        Bin::ShrU => (ux >> by) as i64,
        Bin::Rol => if by == 0 { x } else { (ux << by | ux >> (bits as u32 - by)) as i64 },
        Bin::HighU => (ux as u128 * uy as u128 >> bits) as i64,
        Bin::HighS => (sx as i128 * sy as i128 >> bits) as i64,
        Bin::LeastU => ux.min(uy) as i64,
        Bin::MostU => ux.max(uy) as i64,
        Bin::LeastS => sx.min(sy),
        Bin::MostS => sx.max(sy),
        Bin::MulHalvesU => cut(x, T::int(t.size() / 2)).wrapping_mul(cut(y, T::int(t.size() / 2))) as i64,
        Bin::MulHalvesS => sign(x, T::int(t.size() / 2)).wrapping_mul(sign(y, T::int(t.size() / 2))),
        Bin::AllOnesIfSame => -((ux == uy) as i64),
        Bin::AllOnesIfMoreS => -((sx > sy) as i64),
        Bin::MinOrSecond | Bin::MaxOrSecond => return None,
    }, t))
}
pub fn result_if_it_fits(b: Bin, signed: bool, x: i64, y: i64, t: T) -> Option<i64> {
    let (x, y) = if signed { (sign(x, t) as i128, sign(y, t) as i128) } else { (cut(x, t) as i128, cut(y, t) as i128) };
    let r = match b {
        Bin::Add => x + y,
        Bin::Sub => x - y,
        _ => x.checked_mul(y)?,
    };
    let bits = t.size() * 8;
    let (lo, hi) = if signed { (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1) } else { (0, (1i128 << bits) - 1) };
    (lo <= r && r <= hi).then_some(sign(r as i64, t))
}
pub fn un(u: Un, x: i64, t: T) -> Option<i64> {
    let bits = (t.size() * 8) as u32;
    let c = cut(x, t);
    Some(match (u, t) {
        (Un::FirstWordOfThisThread, _) => return None,
        (Un::Neg, T::F64) => x ^ i64::MIN,
        (Un::Neg, T::F32) => (x as u32 ^ 1 << 31) as i32 as i64,
        (Un::Neg, _) => sign(x.wrapping_neg(), t),
        (Un::Not, _) => sign(!x, t),
        (Un::Leading, _) => (c.leading_zeros() - (64 - bits)) as i64,
        (Un::Trailing, _) => c.trailing_zeros().min(bits) as i64,
        (Un::Ones, _) => c.count_ones() as i64,
        (Un::Swap, _) => sign((c.swap_bytes() >> (64 - bits)) as i64, t),
        (Un::Sqrt, T::F64) => f64::from_bits(x as u64).sqrt().to_bits() as i64,
        (Un::Sqrt, _) => f32::from_bits(x as u32).sqrt().to_bits() as i32 as i64,
        (Un::Round(h), T::F64) => {
            let x = f64::from_bits(x as u64);
            match h { 0 => x.round_ties_even(), 1 => x.floor(), 2 => x.ceil(), _ => x.trunc() }.to_bits() as i64
        }
        (Un::Round(h), _) => {
            let x = f32::from_bits(x as u32);
            match h { 0 => x.round_ties_even(), 1 => x.floor(), 2 => x.ceil(), _ => x.trunc() }.to_bits() as i32 as i64
        }
    })
}
pub fn conv(c: Conv, x: i64, from: T, to: T) -> i64 {
    match c {
        Conv::ZeroExtend => sign(cut(x, from) as i64, to),
        Conv::SignExtend => sign(sign(x, from), to),
        Conv::Cut => sign(x, to),
        Conv::SameBits | Conv::InEach => sign(x, to),
        Conv::SignedToFloat => {
            let x = sign(x, from);
            if to == T::F64 { (x as f64).to_bits() as i64 } else { (x as f32).to_bits() as i32 as i64 }
        }
        Conv::FloatToSigned => {
            let x = if from == T::F64 { f64::from_bits(x as u64) } else { f32::from_bits(x as u32) as f64 };
            let least_as_the_processor_does_if_it_does_not_fit = if to == T::I64 { i64::MIN } else { i32::MIN as i64 };
            let end = -(least_as_the_processor_does_if_it_does_not_fit as f64);
            if x >= -end && x < end || x > -end - 1.0 && x < end { x as i64 } else { least_as_the_processor_does_if_it_does_not_fit }
        }
        Conv::FloatToFloat => {
            if from == T::F64 { (f64::from_bits(x as u64) as f32).to_bits() as i32 as i64 } else { (f32::from_bits(x as u32) as f64).to_bits() as i64 }
        }
    }
}
pub fn compare(c: Cc, x: i64, y: i64, t: T) -> bool {
    if !t.is_float() {
        return c.of(x, y, t);
    }
    let get = |v: i64| if t == T::F64 { f64::from_bits(v as u64) } else { f32::from_bits(v as u32) as f64 };
    let (x, y) = (get(x), get(y));
    match c {
        Cc::Eq => x == y,
        Cc::Ne => x != y,
        Cc::LtS | Cc::LtU => x < y,
        Cc::LeS | Cc::LeU => x <= y,
        Cc::GtS | Cc::GtU => x > y,
        Cc::GeS | Cc::GeU => x >= y,
    }
}
impl Func {
    fn bits_that_may_be_set(&self, v: V, deep: u32) -> u64 {
        let t = self.t(v);
        let all = cut(-1, t);
        if deep == 0 || t.is_float() {
            return all;
        }
        let may = |v: V| self.bits_that_may_be_set(v, deep - 1);
        // WHY: the second of two is mostly short, and looking far into both could take forever.
        let less = |v: V| self.bits_that_may_be_set(v, (deep - 1).min(3));
        match self.op(v) {
            Op::Int(n) => cut(n, t),
            Op::Bin(Bin::And, x, y) => may(x) & less(y),
            Op::Bin(Bin::Or | Bin::Xor, x, y) => may(x) | less(y),
            Op::Bin(Bin::Shl, x, n) => self.as_int(n).map_or(all, |n| all & may(x) << (n as u64 & (t.size() * 8 - 1))),
            Op::Bin(Bin::ShrU, x, n) => self.as_int(n).map_or(all, |n| may(x) >> (n as u64 & (t.size() * 8 - 1))),
            Op::Conv(Conv::ZeroExtend, x) => may(x),
            Op::Cmp(..) => 1,
            _ => all,
        }
    }
    fn part_of_or_with_all_of(&self, v: V, bits: u64) -> Option<V> {
        let Op::Bin(Bin::Or, x, y) = self.op(v) else { return None };
        if self.bits_that_may_be_set(x, 12) & bits == 0 { Some(y) } else if self.bits_that_may_be_set(y, 12) & bits == 0 { Some(x) } else { None }
    }
    pub fn is_0_or_1(&self, v: V) -> bool {
        match self.op(v) {
            Op::Cmp(..) | Op::Overflows(..) => true,
            Op::Int(n) => n == 0 || n == 1,
            Op::Bin(Bin::And, a, b) => self.is_0_or_1(a) || self.is_0_or_1(b),
            Op::Bin(Bin::Or | Bin::Xor, a, b) => self.is_0_or_1(a) && self.is_0_or_1(b),
            _ => false,
        }
    }
    pub fn as_minus_1_0_or_1_for_order_of(&self, v: V) -> Option<(V, V, Signed)> {
        let Op::Bin(Bin::Sub, g, l) = self.op(v) else { return None };
        let (Op::Cmp(c, p, q), Op::Cmp(d, r, s)) = (self.op(g), self.op(l)) else { return None };
        let signed = c == Cc::GtS;
        let less = if signed { Cc::LtS } else { Cc::LtU };
        ((signed || c == Cc::GtU) && !self.t(p).is_float() && (d, r, s) == (less, p, q)).then_some((p, q, signed))
    }
    pub fn made_reversibly_from(&self, x: V) -> Option<(V, Undo)> {
        let t = self.t(x);
        match self.op(x) {
            Op::Conv(c @ (Conv::SignExtend | Conv::ZeroExtend), y) => {
                let u = self.t(y);
                Some((y, Box::new(move |n| {
                    let m = sign(n, u);
                    let back = if c == Conv::SignExtend { m } else { cut(m, u) as i64 };
                    (sign(back, t) == n).then_some(m)
                })))
            }
            Op::Bin(Bin::Add, y, z) if !t.is_float() => {
                let z = self.as_int(z)?;
                Some((y, Box::new(move |n| Some(sign(n.wrapping_sub(z), t)))))
            }
            _ => None,
        }
    }
    pub fn as_number_or_another_beyond_a_limit(&self, v: V) -> Option<Chosen> {
        let Op::Select(k, x, y) = self.op(v) else { return None };
        let Op::Cmp(cc, from, limit) = self.op(k) else { return None };
        let (limit, t) = (self.as_int(limit).filter(|_| !self.t(from).is_float())?, self.t(from));
        let (is, x, otherwise) = match (self.as_int(x), self.as_int(y)) {
            (None, Some(n)) => (cc, x, n),
            (Some(n), None) => (cc.not(), y, n),
            _ => return None,
        };
        let back: Undo = match self.op(x) {
            _ if x == from => Box::new(Some),
            Op::Conv(..) => {
                let (y, back) = self.made_reversibly_from(x)?;
                if y != from {
                    return None;
                }
                Box::new(move |n| back(n).map(|n| sign(n, t)))
            }
            _ => return None,
        };
        Some(Chosen { from, is, limit, back, otherwise })
    }
    pub fn known_or_made_simpler(&mut self, op: &mut Op, t: T) -> Option<V> {
        loop {
            match *op {
                Op::Bin(b, x, y) => {
                    let (cx, cy) = (self.as_int(x), self.as_int(y));
                    if let (Some(p), Some(q)) = (cx, cy) {
                        if let Some(r) = bin(b, p, q, t) {
                            return Some(self.int(t, r));
                        }
                    }
                    if t.is_float() {
                        let two = if t == T::F64 { 2f64.to_bits() as i64 } else { 2f32.to_bits() as i64 };
                        *op = match (b, cx == Some(two), cy == Some(two)) {
                            (Bin::Mul, true, _) => Op::Bin(Bin::Add, y, y),
                            (Bin::Mul, _, true) => Op::Bin(Bin::Add, x, x),
                            _ => return None,
                        };
                        return None;
                    }
                    let turns = matches!(b, Bin::Add | Bin::Mul | Bin::And | Bin::Or | Bin::Xor | Bin::HighU | Bin::HighS);
                    if turns && cx.is_some() && cy.is_none() {
                        *op = Op::Bin(b, y, x);
                        continue;
                    }
                    if x == y {
                        match b {
                            Bin::Sub | Bin::Xor => return Some(self.int(t, 0)),
                            Bin::And | Bin::Or => return Some(x),
                            _ => {}
                        }
                    }
                    if let Some(n) = cy {
                        // WHY: only the low bits of how far it shifts count, and the rest of the compiler only knows such.
                        let most = t.size() as i64 * 8 - 1;
                        if matches!(b, Bin::Shl | Bin::ShrS | Bin::ShrU) && n != n & most {
                            let n = self.int(t, n & most);
                            *op = Op::Bin(b, x, n);
                            continue;
                        }
                        match (b, n) {
                            (Bin::Add | Bin::Sub | Bin::Or | Bin::Xor | Bin::Shl | Bin::ShrS | Bin::ShrU | Bin::Rol, 0) => return Some(x),
                            (Bin::Mul | Bin::DivU | Bin::DivS, 1) => return Some(x),
                            (Bin::Mul | Bin::And | Bin::HighU, 0) | (Bin::RemU | Bin::RemS, 1) => return Some(self.int(t, 0)),
                            (Bin::And, -1) => return Some(x),
                            (Bin::Or, -1) => return Some(y),
                            _ => {}
                        }
                        if b == Bin::Sub && n != i64::MIN {
                            let m = self.int(t, n.wrapping_neg());
                            *op = Op::Bin(Bin::Add, x, m);
                            continue;
                        }
                        let u = cut(n, t);
                        if u.is_power_of_two() {
                            let by = u.trailing_zeros() as i64;
                            let new = match b {
                                Bin::Mul => Some((Bin::Shl, by)),
                                Bin::DivU => Some((Bin::ShrU, by)),
                                Bin::RemU => Some((Bin::And, (u - 1) as i64)),
                                _ => None,
                            };
                            if let Some((b, by)) = new {
                                let m = self.int(t, by);
                                *op = Op::Bin(b, x, m);
                                continue;
                            }
                        }
                        match (b, self.op(x)) {
                            (Bin::Add, Op::Global(g, o)) if (o as i64 + n) as i32 as i64 == o as i64 + n => return Some(self.add(Op::Global(g, o + n as i32), t)),
                            (Bin::Add, Op::Slot(s, o)) if (o as i64 + n) as i32 as i64 == o as i64 + n => return Some(self.add(Op::Slot(s, o + n as i32), t)),
                            (Bin::Add | Bin::And | Bin::Or | Bin::Xor | Bin::Mul, Op::Bin(c, w, z)) if b == c => {
                                if let Some(m) = self.as_int(z) {
                                    let m = bin(b, m, n, t).unwrap();
                                    let m = self.int(t, m);
                                    *op = Op::Bin(b, w, m);
                                    continue;
                                }
                            }
                            (Bin::And, Op::Undef) => return Some(self.int(t, 0)),
                            (Bin::And, Op::Bin(Bin::Or, ..)) if self.part_of_or_with_all_of(x, u).is_some() => {
                                *op = Op::Bin(b, self.part_of_or_with_all_of(x, u).unwrap(), y);
                                continue;
                            }
                            (Bin::And, Op::Bin(..) | Op::Conv(..)) if self.bits_that_may_be_set(x, 12) & !u == 0 => return Some(x),
                            (Bin::ShrU, Op::Bin(Bin::Or, ..)) if n > 0 && self.part_of_or_with_all_of(x, cut(-1, t) & cut(-1, t) << n).is_some() => {
                                *op = Op::Bin(b, self.part_of_or_with_all_of(x, cut(-1, t) & cut(-1, t) << n).unwrap(), y);
                                continue;
                            }
                            (Bin::ShrU, Op::Bin(Bin::Shl, z, k)) if self.as_int(k) == Some(n) && self.bits_that_may_be_set(z, 12) & cut(-1, t) & !(cut(-1, t) >> n) == 0 => return Some(z),
                            (Bin::And, Op::Conv(Conv::ZeroExtend, w)) if n >= 0 && n as u64 & cut(-1, self.t(w)) == cut(-1, self.t(w)) => return Some(x),
                            (Bin::And, _) if n == 1 && self.is_0_or_1(x) => return Some(x),
                            (Bin::Xor, Op::Cmp(c, p, q)) if n == 1 && !self.t(p).is_float() => {
                                *op = Op::Cmp(c.not(), p, q);
                                continue;
                            }
                            _ => {}
                        }
                    }
                    return None;
                }
                Op::Un(u, x) => {
                    if let (Un::Trailing, Op::Bin(Bin::Shl, one, by)) = (u, self.op(x)) {
                        if self.as_int(one) == Some(1) && self.t(x) == t && self.t(by) == t {
                            let mask = self.int(t, t.size() as i64 * 8 - 1);
                            *op = Op::Bin(Bin::And, by, mask);
                            continue;
                        }
                    }
                    let n = self.as_int(x)?;
                    let r = un(u, n, self.t(x))?;
                    return Some(self.int(t, r));
                }
                Op::Conv(c, x) => {
                    let from = self.t(x);
                    if from == t && c != Conv::SameBits || c == Conv::SameBits && from == t {
                        return Some(x);
                    }
                    if let Some(n) = self.as_int(x) {
                        return Some(self.int(t, conv(c, n, from, t)));
                    }
                    if self.op(x) == Op::Undef {
                        let added_bits_are_known = matches!(c, Conv::ZeroExtend | Conv::SignExtend);
                        return Some(if added_bits_are_known { self.int(t, 0) } else { self.add(Op::Undef, t) });
                    }
                    match (c, self.op(x)) {
                        (Conv::ZeroExtend, Op::Conv(Conv::ZeroExtend, y)) | (Conv::SignExtend, Op::Conv(Conv::SignExtend, y)) | (Conv::Cut, Op::Conv(Conv::Cut, y)) => *op = Op::Conv(c, y),
                        (Conv::SignExtend, Op::Conv(Conv::ZeroExtend, y)) => *op = Op::Conv(Conv::ZeroExtend, y),
                        (Conv::Cut, Op::Conv(d @ (Conv::ZeroExtend | Conv::SignExtend), y)) => {
                            let s = self.t(y);
                            if s == t {
                                return Some(y);
                            }
                            *op = Op::Conv(if s.size() < t.size() { d } else { Conv::Cut }, y);
                        }
                        (Conv::SameBits, Op::Conv(Conv::SameBits, y)) => *op = Op::Conv(Conv::SameBits, y),
                        (Conv::Cut, Op::Bin(Bin::Or, ..)) => *op = Op::Conv(c, self.part_of_or_with_all_of(x, cut(-1, t))?),
                        _ => return None,
                    }
                }
                Op::Cmp(c, x, y) => {
                    let at = self.t(x);
                    let (cx, cy) = (self.as_int(x), self.as_int(y));
                    if let (Some(p), Some(q)) = (cx, cy) {
                        return Some(self.int(T::I8, compare(c, p, q, at) as i64));
                    }
                    if at.is_float() {
                        return None;
                    }
                    if x == y {
                        return Some(self.int(T::I8, matches!(c, Cc::Eq | Cc::LeS | Cc::GeS | Cc::LeU | Cc::GeU) as i64));
                    }
                    if cx.is_some() {
                        *op = Op::Cmp(c.swap(), y, x);
                        continue;
                    }
                    let n = cy?;
                    match (c, n) {
                        (Cc::LtU, 0) => return Some(self.int(T::I8, 0)),
                        (Cc::GeU, 0) => return Some(self.int(T::I8, 1)),
                        (Cc::LeU, 0) => { *op = Op::Cmp(Cc::Eq, x, y); continue; }
                        (Cc::GtU, 0) => { *op = Op::Cmp(Cc::Ne, x, y); continue; }
                        (Cc::LtU, 1) => { let z = self.int(at, 0); *op = Op::Cmp(Cc::Eq, x, z); continue; }
                        (Cc::GeU, 1) => { let z = self.int(at, 0); *op = Op::Cmp(Cc::Ne, x, z); continue; }
                        _ => {}
                    }
                    if matches!(c, Cc::Eq | Cc::Ne) {
                        match self.made_reversibly_from(x) {
                            Some((y, f)) => {
                                match f(n) {
                                    Some(m) => {
                                        let m = self.int(self.t(y), m);
                                        *op = Op::Cmp(c, y, m);
                                        continue;
                                    }
                                    None => return Some(self.int(T::I8, (c == Cc::Ne) as i64)),
                                }
                            }
                            None => {}
                        }
                    }
                    if let Op::Select(k, a, b) = self.op(x) {
                        if let (Some(a), Some(b)) = (self.as_int(a), self.as_int(b)) {
                            match (compare(c, a, n, at), compare(c, b, n, at)) {
                                (true, true) => return Some(self.int(T::I8, 1)),
                                (false, false) => return Some(self.int(T::I8, 0)),
                                (true, false) => return Some(k),
                                (false, true) => {
                                    let one = self.int(T::I8, 1);
                                    *op = Op::Bin(Bin::Xor, k, one);
                                    continue;
                                }
                            }
                        }
                    }
                    let is_never_0 = matches!(self.op(x), Op::Global(..) | Op::Slot(..));
                    if n == 0 && is_never_0 && matches!(c, Cc::Eq | Cc::Ne) {
                        return Some(self.int(T::I8, (c == Cc::Ne) as i64));
                    }
                    if self.is_0_or_1(x) && (n == 0 || n == 1) && matches!(c, Cc::Eq | Cc::Ne) {
                        if (c == Cc::Ne) == (n == 0) && at == T::I8 {
                            return Some(x);
                        }
                        if let Op::Cmp(d, p, q) = self.op(x) {
                            if !self.t(p).is_float() {
                                *op = Op::Cmp(d.not(), p, q);
                                continue;
                            }
                        }
                    }
                    if self.is_0_or_1(x) && !matches!(c, Cc::Eq | Cc::Ne) || self.is_0_or_1(x) && n != 0 && n != 1 {
                        match (compare(c, 0, n, at), compare(c, 1, n, at)) {
                            (true, true) => return Some(self.int(T::I8, 1)),
                            (false, false) => return Some(self.int(T::I8, 0)),
                            _ => {}
                        }
                    }
                    if let Some((p, q, signed)) = self.as_minus_1_0_or_1_for_order_of(x) {
                        let c = match (compare(c, -1, n, at), compare(c, 0, n, at), compare(c, 1, n, at)) {
                            (true, true, true) => return Some(self.int(T::I8, 1)),
                            (false, false, false) => return Some(self.int(T::I8, 0)),
                            (true, false, false) => if signed { Cc::LtS } else { Cc::LtU },
                            (true, true, false) => if signed { Cc::LeS } else { Cc::LeU },
                            (false, false, true) => if signed { Cc::GtS } else { Cc::GtU },
                            (false, true, true) => if signed { Cc::GeS } else { Cc::GeU },
                            (false, true, false) => Cc::Eq,
                            (true, false, true) => Cc::Ne,
                        };
                        *op = Op::Cmp(c, p, q);
                        continue;
                    }
                    match self.op(x) {
                        Op::Select(k, p, q) => {
                            if let (Some(p), Some(q)) = (self.as_int(p), self.as_int(q)) {
                                match (c.of(p, n, at), c.of(q, n, at)) {
                                    (true, true) => return Some(self.int(T::I8, 1)),
                                    (false, false) => return Some(self.int(T::I8, 0)),
                                    (yes, _) => {
                                        if yes && self.t(k) == T::I8 && self.is_0_or_1(k) {
                                            return Some(k);
                                        }
                                        let z = self.int(self.t(k), 0);
                                        *op = Op::Cmp(if yes { Cc::Ne } else { Cc::Eq }, k, z);
                                        continue;
                                    }
                                }
                            }
                            let asks_for_one = matches!(c, Cc::Eq | Cc::Ne);
                            let Chosen { from, is, limit, back, .. } = self.as_number_or_another_beyond_a_limit(x).filter(|x| asks_for_one && x.otherwise != n)?;
                            let from_t = self.t(from);
                            let Some(m) = back(n).filter(|m| is.of(*m, limit, from_t)) else { return Some(self.int(T::I8, (c == Cc::Ne) as i64)) };
                            let m = self.int(from_t, m);
                            *op = Op::Cmp(c, from, m);
                            continue;
                        }
                        Op::Conv(Conv::ZeroExtend, w) if n >= 0 => {
                            let s = self.t(w);
                            if n as u64 <= cut(-1, s) {
                                let m = self.int(s, n);
                                let c = match c { Cc::LtS => Cc::LtU, Cc::LeS => Cc::LeU, Cc::GtS => Cc::GtU, Cc::GeS => Cc::GeU, c => c };
                                *op = Op::Cmp(c, w, m);
                                continue;
                            }
                            return Some(self.int(T::I8, matches!(c, Cc::Ne | Cc::LtS | Cc::LeS | Cc::LtU | Cc::LeU) as i64));
                        }
                        Op::Conv(Conv::SignExtend, w) if sign(n, self.t(w)) == n => {
                            let m = self.int(self.t(w), n);
                            *op = Op::Cmp(c, w, m);
                            continue;
                        }
                        Op::Bin(Bin::Add, p, q) if matches!(c, Cc::Eq | Cc::Ne) => {
                            let m = self.as_int(q)?;
                            let m = self.int(at, n.wrapping_sub(m));
                            *op = Op::Cmp(c, p, m);
                            continue;
                        }
                        _ => return None,
                    }
                }
                Op::Select(c, x, y) => {
                    if x == y {
                        return Some(x);
                    }
                    if let Some(n) = self.as_int(c) {
                        return Some(if n != 0 { x } else { y });
                    }
                    let nobody_looks_at_it = |v: V| self.op(v) == Op::Undef;
                    if nobody_looks_at_it(x) {
                        return Some(y);
                    }
                    if nobody_looks_at_it(y) {
                        return Some(x);
                    }
                    if t == T::I8 && self.t(c) == t && self.is_0_or_1(c) {
                        match (self.as_int(x), self.as_int(y)) {
                            (Some(1), None) if self.is_0_or_1(y) => {
                                *op = Op::Bin(Bin::Or, c, y);
                                continue;
                            }
                            (None, Some(0)) if self.is_0_or_1(x) => {
                                *op = Op::Bin(Bin::And, c, x);
                                continue;
                            }
                            (Some(1), Some(0)) => return Some(c),
                            (Some(0), Some(1)) => {
                                let one = self.int(t, 1);
                                *op = Op::Bin(Bin::Xor, c, one);
                                continue;
                            }
                            _ => {}
                        }
                    }
                    return None;
                }
                Op::CheckedBin(b, s, x, y, _) => {
                    match (self.as_int(x), self.as_int(y)) {
                        (Some(p), Some(q)) => {
                            let r = result_if_it_fits(b, s, p, q, t)?;
                            return Some(self.int(t, r));
                        }
                        (_, Some(0)) if b != Bin::Mul => return Some(x),
                        (_, Some(1)) if b == Bin::Mul => return Some(x),
                        (_, Some(0)) => return Some(y),
                        (Some(0), _) if b == Bin::Add => return Some(y),
                        (Some(1), _) if b == Bin::Mul => return Some(y),
                        (Some(0), _) if b == Bin::Mul => return Some(x),
                        (Some(_), None) if b != Bin::Sub => {
                            let Op::CheckedBin(b, s, x, y, at) = *op else { unreachable!() };
                            *op = Op::CheckedBin(b, s, y, x, at);
                            return None;
                        }
                        _ => return None,
                    }
                }
                Op::Overflows(b, s, x, y) => {
                    if let (Some(p), Some(q)) = (self.as_int(x), self.as_int(y)) {
                        let r = result_if_it_fits(b, s, p, q, self.t(x)).is_none();
                        return Some(self.int(T::I8, r as i64));
                    }
                    if !s && b == Bin::Sub {
                        *op = Op::Cmp(Cc::LtU, x, y);
                        continue;
                    }
                    if b != Bin::Sub && self.as_int(x).is_some() {
                        *op = Op::Overflows(b, s, y, x);
                        continue;
                    }
                    if let (Bin::Mul, false, Some(n)) = (b, s, self.as_int(y)) {
                        let t = self.t(x);
                        let largest_that_fits = cut(-1, t).checked_div(cut(n, t)).unwrap_or(u64::MAX);
                        let largest_that_fits = self.int(t, largest_that_fits as i64);
                        *op = Op::Cmp(Cc::GtU, x, largest_that_fits);
                        continue;
                    }
                    return None;
                }
                Op::StopIf(c, ..) if self.as_int(c) == Some(0) => {
                    *op = Op::Gone;
                    return None;
                }
                Op::StopUnlessLess(x, y, _) => {
                    if let (Some(p), Some(q)) = (self.as_int(x), self.as_int(y)) {
                        if (p as u64) < q as u64 {
                            *op = Op::Gone;
                        }
                    }
                    return None;
                }
                Op::Load(p, o) => {
                    if let Op::Bin(Bin::Add, q, n) = self.op(p) {
                        if let Some(n) = self.as_int(n) {
                            if let Ok(o) = i32::try_from(o as i64 + n) {
                                *op = Op::Load(q, o);
                                continue;
                            }
                        }
                    }
                    return None;
                }
                Op::Store(p, o, v) => {
                    if let Op::Bin(Bin::Add, q, n) = self.op(p) {
                        if let Some(n) = self.as_int(n) {
                            if let Ok(o) = i32::try_from(o as i64 + n) {
                                *op = Op::Store(q, o, v);
                                continue;
                            }
                        }
                    }
                    return None;
                }
                Op::CopyApartOrSame(p, q, n) if n == 0 || p == q => {
                    *op = Op::Gone;
                    return None;
                }
                Op::CopyOverlapping(p, q, n) => {
                    if let Some(n) = self.as_int(n) {
                        if n == 0 {
                            *op = Op::Gone;
                        } else if matches!((self.op(p), self.op(q)), (Op::Slot(a, _), Op::Slot(b, _)) if a != b) && n < 1 << 31 {
                            *op = Op::CopyApartOrSame(p, q, n as u32);
                        }
                    }
                    return None;
                }
                _ => return None,
            }
        }
    }
}
