use crate::{asm::*, for_arm};
use frde_base::*;
use frde_ir::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Loc {
    // WHY: it's worked out where it's used, or not at all.
    No,
    R(R),
    S(u32),
}
pub const S1: R = 11;
pub const S2: R = 10;
pub const F1: R = X + 15;
pub const F2: R = X + 14;
pub const MAY_BE_CHANGED_BY_A_CALL: u32 = 1 << RAX | 1 << RCX | 1 << RDX | 1 << RSI | 1 << RDI | 1 << 8 | 1 << 9 | 1 << 10 | 1 << 11 | 0xffff << 16;
pub const MAY_BE_CHANGED_BY_AN_EFI_CALL: u32 = 1 << RAX | 1 << RCX | 1 << RDX | 1 << 8 | 1 << 9 | 1 << 10 | 1 << 11 | 0x3f << 16;
const INTS: [R; 13] = [RAX, RCX, RDX, RSI, RDI, 8, 9, RBX, RBP, 14, 15, 12, 13];
// WHY: on ARM these are only numbers, and `arm.rs` says which register each of them is. The first eight are what a call is given and may change.
const INTS_OF_ARM: [R; 14] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 12, 13, 14, 15];
const MAY_BE_CHANGED_BY_A_CALL_ON_ARM: u32 = 0xff | 0xffff << 16;
fn ints() -> &'static [R] {
    if for_arm() { &INTS_OF_ARM } else { &INTS }
}
pub fn may_be_changed_by_a_call() -> u32 {
    if for_arm() { MAY_BE_CHANGED_BY_A_CALL_ON_ARM } else { MAY_BE_CHANGED_BY_A_CALL }
}

pub struct Plan {
    pub order: Vec<B>,
    pub loc: Vec<Loc>,
    pub fold: Vec<bool>,
    pub spills: u32,
    pub used: u32,
    pub slots: Vec<u32>,
    pub room: u32,
    // WHY: after this number, each step of a block has two: at the first it reads, and at the second it writes. What is only written at its very end is there from the next one on.
    pub start: Vec<u32>,
    pub often: Vec<f32>,
    pub pieces_by_value_and_place: Vec<Piece>,
    // WHY: a call that hardly ever happens puts these aside itself, so that the rest can use the registers.
    pub saves: Map<V, Vec<R>>,
    pub spare: u32,
    pub frames_start: Vec<B>,
    pub before_the_frame: Vec<bool>,
    pub lends_its_frame: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub v: V,
    pub r: R,
    pub from: u32,
    pub to: u32,
    // WHY: a piece that doesn't start where the value is made reads it from the stack there.
    pub made: bool,
}
impl Plan {
    fn pieces(&self, v: V) -> &[Piece] {
        let a = self.pieces_by_value_and_place.partition_point(|p| p.v < v);
        &self.pieces_by_value_and_place[a..][..self.pieces_by_value_and_place[a..].partition_point(|p| p.v == v)]
    }
    pub fn at(&self, f: &Func, v: V, at: u32) -> Loc {
        let v = in_whose_register(f, &self.fold, v);
        let l = self.loc[v as usize];
        if let (Loc::S(_), false) = (l, self.pieces_by_value_and_place.is_empty()) {
            if let Some(p) = self.pieces(v).iter().find(|p| p.from <= at && at < p.to) {
                return Loc::R(p.r);
            }
        }
        l
    }
    pub fn made(&self, v: V) -> Option<R> {
        self.pieces(v).iter().find(|p| p.made).map(|p| p.r)
    }
}

#[derive(Default, Clone, Copy)]
pub struct Rule {
    pub also_writes: u32,
    pub read_after_the_first_write: u32,
    pub result_only_at_the_end: bool,
}
const fn m(r: R) -> u32 {
    1 << r
}
// WHY: there every step writes its result last, or has registers of its own for what comes before.
fn rule_on_arm(f: &Func, v: V) -> Rule {
    match f.op(v) {
        Op::Call(_) => Rule { also_writes: may_be_changed_by_a_call(), read_after_the_first_write: 0, result_only_at_the_end: true },
        Op::Special(X86::Switch, _) => Rule { also_writes: may_be_changed_by_a_call(), read_after_the_first_write: !0, result_only_at_the_end: true },
        _ => Rule::default(),
    }
}
pub fn rule(f: &Func, fold: &[bool], v: V) -> Rule {
    if for_arm() {
        return rule_on_arm(f, v);
    }
    let t = f.t(v);
    if let Op::Bin(_, _, y) | Op::CheckedBin(_, _, _, y, _) = f.op(v) {
        if fold[y as usize] && carry(f, v).is_some() {
            // WHY: all of the comparison is done before anything is written.
            return Rule { also_writes: 0, read_after_the_first_write: 0, result_only_at_the_end: false };
        }
        if fold[y as usize] && is_one_lea(f, v) && !matches!(f.op(v), Op::CheckedBin(..)) {
            return Rule::default();
        }
        if fold[in_whose_register(f, fold, y) as usize] {
            // WHY: the first one is moved to where the result goes, and only then the second one is read from memory.
            return Rule { also_writes: 0, read_after_the_first_write: 2, result_only_at_the_end: matches!(f.op(v), Op::CheckedBin(Bin::Mul, ..)) };
        }
    }
    let all = |also_writes| Rule { also_writes, read_after_the_first_write: !0, result_only_at_the_end: true };
    match f.op(v) {
        Op::Call(c) => Rule { also_writes: if f.calls[c as usize].abi == Abi::Efi { MAY_BE_CHANGED_BY_AN_EFI_CALL } else { MAY_BE_CHANGED_BY_A_CALL }, read_after_the_first_write: 0, result_only_at_the_end: true },
        Op::Bin(Bin::DivS | Bin::DivU | Bin::RemS | Bin::RemU, ..) if !t.is_float() => Rule { also_writes: m(RAX) | m(RDX), read_after_the_first_write: 2, result_only_at_the_end: true },
        Op::Bin(Bin::HighS | Bin::HighU, ..) => Rule { also_writes: m(RAX) | m(RDX), read_after_the_first_write: 2, result_only_at_the_end: true },
        Op::CheckedBin(Bin::Mul, false, a, ..) | Op::Overflows(Bin::Mul, false, a, _) if f.t(a) == T::I64 => Rule { also_writes: m(RAX) | m(RDX), read_after_the_first_write: 2, result_only_at_the_end: true },
        Op::CheckedBin(Bin::Mul, ..) | Op::Overflows(..) => Rule { also_writes: 0, read_after_the_first_write: !0, result_only_at_the_end: true },
        Op::Bin(Bin::Shl | Bin::ShrS | Bin::ShrU | Bin::Rol, _, n) if f.as_int(n).is_none() => Rule { also_writes: m(RCX), read_after_the_first_write: 0, result_only_at_the_end: false },
        Op::CopyApartOrSame(_, _, n) if n > LARGEST_COPY_WITHOUT_A_LOOP => Rule { also_writes: m(RDI) | m(RSI) | m(RCX), read_after_the_first_write: 0, result_only_at_the_end: false },
        Op::Atomic(At::Cas, ..) => all(m(RAX)),
        Op::Atomic(..) => all(0),
        // WHY: it's asked before anything is written, and either one can be where the result goes.
        Op::Select(..) => Rule { also_writes: 0, read_after_the_first_write: 0, result_only_at_the_end: false },
        Op::Special(x, _) => all(match x {
            X86::Rdtsc | X86::In(_) | X86::Out(_) => m(RAX) | m(RDX),
            X86::Rdmsr | X86::Wrmsr => m(RAX) | m(RDX) | m(RCX),
            X86::Cpuid => m(RAX) | m(RBX) | m(RCX) | m(RDX),
            X86::Are64Same => m(X + 13),
            X86::Syscall | X86::Clone => m(RAX) | m(RDI) | m(RSI) | m(RDX) | m(10) | m(8) | m(9) | m(RCX) | m(11),
            // WHY: someone else goes on, who only gives back what every function has to.
            X86::Switch => MAY_BE_CHANGED_BY_A_CALL,
            X86::Outer => m(RDI) | m(RSI) | m(RDX) | m(RCX),
            X86::RepMovs => m(RDI) | m(RSI) | m(RCX),
            X86::RepStos => m(RDI) | m(RAX) | m(RCX),
            _ => 0,
        }),
        _ => Rule::default(),
    }
}
pub const LARGEST_COPY_WITHOUT_A_LOOP: u32 = 192;
fn written_at(f: &Func, r: Rule, v: V, at: u32) -> u32 {
    match f.op(v) {
        // WHY: the call right before it writes both results.
        Op::SecondResult(_) => at,
        _ if r.result_only_at_the_end => at + 2,
        _ => at + 1,
    }
}

pub fn args(abi: Abi, types: impl Iterator<Item = T>) -> Vec<Loc> {
    let (mut i, mut x, mut s) = (0, 0, 0);
    types.map(|t| {
        if abi == Abi::Efi {
            let n = i;
            i += 1;
            if n >= 4 {
                return Loc::S(n as u32);
            }
            return Loc::R(if t.is_float() { X + n as R } else { [RCX, RDX, 8, 9][n] });
        }
        if t.is_float() && x < 8 {
            x += 1;
            return Loc::R(X + x - 1);
        }
        if !t.is_float() && i < if for_arm() { 8 } else { 6 } {
            i += 1;
            return Loc::R(if for_arm() { i as R - 1 } else { [RDI, RSI, RDX, RCX, 8, 9][i - 1] });
        }
        s += 1;
        Loc::S(s - 1)
    }).collect()
}
pub fn rets(r: (T, T)) -> [R; 2] {
    let a = if r.0.is_float() { X } else { RAX };
    let b = match (r.0.is_float(), r.1.is_float()) {
        (false, false) if for_arm() => 1,
        (false, false) => RDX,
        (true, false) => RAX,
        (false, true) => X,
        _ => X + 1,
    };
    [a, b]
}

pub struct Addr {
    pub base: V,
    pub index: Option<(V, u8)>,
}
pub fn addr(f: &Func, fold: &[bool], v: V) -> Addr {
    if fold[v as usize] {
        if let Op::Bin(Bin::Add, a, b) = f.op(v) {
            if fold[b as usize] {
                if let Op::Bin(Bin::Shl, i, n) = f.op(b) {
                    return Addr { base: a, index: Some((i, f.as_int(n).unwrap() as u8)) };
                }
            }
            return Addr { base: a, index: Some((b, 0)) };
        }
    }
    Addr { base: v, index: None }
}
fn is_already_in_the_register_of(f: &Func, v: V) -> Option<V> {
    let Op::Conv(c, x) = f.op(v) else { return None };
    (!f.op(x).has_no_block() && !f.t(x).is_float() && !f.t(v).is_float() && (c == Conv::Cut || c == Conv::ZeroExtend && has_zeros_in_front(f, x))).then_some(x)
}
pub fn has_zeros_in_front(f: &Func, x: V) -> bool {
    match f.op(x) {
        Op::Load(..) | Op::VolatileLoad(_) => true,
        Op::Bin(Bin::HighS, ..) => false,
        Op::Bin(..) | Op::Un(..) if f.t(x) == T::I32 => true,
        Op::Bin(Bin::ShrU, ..) => true,
        Op::Bin(Bin::And, _, n) => f.as_int(n).is_some_and(|n| n >= 0),
        _ => false,
    }
}
pub fn in_whose_register(f: &Func, fold: &[bool], mut v: V) -> V {
    while let (true, Some(x)) = (fold[v as usize], is_already_in_the_register_of(f, v)) {
        v = x;
    }
    v
}
pub fn read_by_the_step_that_uses_it(f: &Func, fold: &[bool], v: V) -> Option<(V, i32)> {
    match f.op(v) {
        Op::Load(p, o) if fold[v as usize] => Some((p, o)),
        _ => None,
    }
}
pub fn reads(f: &Func, fold: &[bool], v: V, to: &mut dyn FnMut(V, usize)) {
    // WHY: the call itself puts it where it belongs.
    if let Op::SecondResult(_) = f.op(v) {
        return;
    }
    let mut n = 0;
    f.uses(v, &mut |u| {
        read(f, fold, u, n, to);
        n += 1;
    });
}
fn read(f: &Func, fold: &[bool], u: V, n: usize, to: &mut dyn FnMut(V, usize)) {
    if f.op(u).has_no_block() {
        return;
    }
    if fold[u as usize] {
        f.uses(u, &mut |w| read(f, fold, w, n, to));
    } else {
        to(u, n);
    }
}
pub fn end_reads(f: &Func, fold: &[bool], e: &End, to: &mut dyn FnMut(V)) {
    e.uses(&mut |u| read(f, fold, u, 0, &mut |v, _| to(v)));
}

// WHY: the processor can add or take away what a comparison left in its flags, without making a number of it first.
pub fn carry(f: &Func, v: V) -> Option<(V, V)> {
    let (sure, x, y) = match f.op(v) {
        Op::Bin(Bin::Add | Bin::Sub, x, y) => (true, x, y),
        Op::CheckedBin(Bin::Add | Bin::Sub, _, x, y, _) => (false, x, y),
        _ => return None,
    };
    let Op::Conv(Conv::ZeroExtend, c) = f.op(y) else { return None };
    let Op::Cmp(k, a, b) = f.op(c) else { return None };
    let can = match k {
        Cc::LtU | Cc::GtU => true,
        Cc::LeU | Cc::GeU => sure,
        Cc::Eq => f.as_int(b) == Some(0),
        Cc::Ne => sure && f.as_int(b) == Some(0),
        _ => false,
    };
    (can && f.t(v).size() >= 4 && !f.t(v).is_float() && !f.t(a).is_float() && !f.op(x).has_no_block()).then_some((y, c))
}
pub fn is_one_lea(f: &Func, v: V) -> bool {
    matches!(f.op(v), Op::Bin(Bin::Add, x, y) if !f.op(x).has_no_block() && matches!(f.t(v), T::I64 | T::I32) && matches!(f.op(y), Op::Bin(Bin::Shl, i, n) if !f.op(i).has_no_block() && f.as_int(n).is_some_and(|n| (1..4).contains(&n))))
}
fn which_are_part_of_what_uses_them(f: &Func, order: &[B]) -> Vec<bool> {
    let n = f.all.len();
    let mut carries = vec![false; n];
    let mut carried = vec![false; n];
    let mut other = vec![0u32; n];
    for b in order {
        let x = &f.blocks[*b as usize];
        for i in &x.all {
            f.uses(*i, &mut |u| other[u as usize] += 1);
            if let Some((z, c)) = carry(f, *i) {
                carries[z as usize] = true;
                carried[c as usize] = true;
            }
        }
        x.end.uses(&mut |u| other[u as usize] += 1);
    }
    // WHY: one that is needed for something else as well has to be there by itself.
    (0..n).for_each(|v| carries[v] &= other[v] == 1);
    let (mut used, mut used_where_it_could_be_a_part) = (vec![0u32; n], vec![0u32; n]);
    // WHY: the processor can ask whether any of some bits is there without taking them out.
    let mut only_asked_whether_any_is_there = vec![false; n];
    for b in order {
        let x = &f.blocks[*b as usize];
        for i in &x.all {
            f.uses(*i, &mut |u| used[u as usize] += 1);
            match f.op(*i) {
                Op::Load(p, _) | Op::Store(p, ..) | Op::VolatileLoad(p) | Op::VolatileStore(p, _) | Op::Atomic(_, p, ..) => used_where_it_could_be_a_part[p as usize] += 1,
                Op::CopyApartOrSame(p, q, n) if n <= LARGEST_COPY_WITHOUT_A_LOOP => {
                    used_where_it_could_be_a_part[p as usize] += 1;
                    used_where_it_could_be_a_part[q as usize] += 1;
                }
                Op::StopIf(c, ..) | Op::Select(c, ..) => {
                    used_where_it_could_be_a_part[c as usize] += 1;
                    only_asked_whether_any_is_there[c as usize] = true;
                }
                Op::Cmp(_, x, y) if f.as_int(y) == Some(0) && !carried[*i as usize] => only_asked_whether_any_is_there[x as usize] = true,
                Op::Conv(Conv::ZeroExtend, c) if carries[*i as usize] => used_where_it_could_be_a_part[c as usize] += 1,
                _ => {}
            }
            if let Some((z, _)) = carry(f, *i) {
                used_where_it_could_be_a_part[z as usize] += 1;
            }
        }
        x.end.uses(&mut |u| used[u as usize] += 1);
        if let End::If(c, ..) = &x.end {
            used_where_it_could_be_a_part[*c as usize] += 1;
            only_asked_whether_any_is_there[*c as usize] = true;
        }
    }
    let mut fold = vec![false; n];
    for b in order {
        for i in &f.blocks[*b as usize].all {
            let v = *i as usize;
            if let Op::Bin(Bin::And, x, _) = f.op(*i) {
                if used[v] == 1 && only_asked_whether_any_is_there[v] && !f.t(*i).is_float() && !f.op(x).has_no_block() {
                    fold[v] = true;
                    continue;
                }
            }
            if used[v] > 0 && !carries[v] && is_already_in_the_register_of(f, *i).is_some() {
                fold[v] = true;
                continue;
            }
            if used[v] == 0 || used[v] != used_where_it_could_be_a_part[v] {
                continue;
            }
            match f.op(*i) {
                Op::Cmp(..) => fold[v] = used[v] <= 2,
                Op::Conv(Conv::ZeroExtend, c) if carries[v] => fold[v] = used[v] == 1 && fold[c as usize],
                Op::Bin(Bin::Add, _, x) if used[v] <= 4 && f.t(*i) == T::I64 => {
                    fold[v] = f.as_int(x).is_none();
                }
                _ => {}
            }
        }
    }
    let mut used_in_an_index = vec![0u32; n];
    for v in order.iter().flat_map(|b| &f.blocks[*b as usize].all) {
        if let Op::Bin(Bin::Add, _, x) = f.op(*v) {
            used_in_an_index[x as usize] += (fold[*v as usize] || is_one_lea(f, *v)) as u32;
        }
    }
    for v in 0..n {
        if used_in_an_index[v] > 0 && used_in_an_index[v] == used[v] && !f.op(v as V).has_no_block() {
            if let Op::Bin(Bin::Shl, _, n) = f.op(v as V) {
                fold[v] = f.as_int(n).is_some_and(|n| (1..4).contains(&n)) && matches!(f.t(v as V), T::I64 | T::I32);
            }
        }
    }
    fold
}

// WHY: a step can read from memory itself what is only for it, if nothing was written in between.
fn from_memory(f: &mut Func, order: &[B], fold: &mut [bool]) {
    let mut used = vec![0u32; f.all.len()];
    for b in order {
        let x = &f.blocks[*b as usize];
        x.all.iter().for_each(|i| f.uses(*i, &mut |u| used[u as usize] += 1));
        x.end.uses(&mut |u| used[u as usize] += 1);
    }
    // WHY: `now` counts on with every write and every block, so that this never has to be cleared.
    let mut read = vec![0u32; f.all.len()];
    let mut now = 1;
    for b in order {
        now += 1;
        for k in 0..=f.blocks[*b as usize].all.len() {
            let i = f.blocks[*b as usize].all.get(k).copied();
            let there = |f: &Func, v: V| matches!(f.op(v), Op::Load(..)) && used[v as usize] == 1 && read[v as usize] == now;
            // WHY: a comparison happens where it's asked for.
            let mut asks = NONE;
            match i.map(|i| (i, f.op(i))) {
                Some((i, _)) if fold[i as usize] => {}
                Some((i, op @ (Op::Bin(b, x, y) | Op::CheckedBin(b, _, x, y, _)))) => {
                    let (t, turns) = (f.t(i), matches!(b, Bin::Add | Bin::Mul | Bin::And | Bin::Or | Bin::Xor));
                    let signed = matches!(op, Op::CheckedBin(_, true, ..));
                    let can = match op {
                        Op::CheckedBin(Bin::Mul, ..) => signed && t.size() >= 4,
                        _ => t.is_float() && !t.is_many() && matches!(b, Bin::Add | Bin::Sub | Bin::Mul | Bin::DivS | Bin::DivU | Bin::MinOrSecond | Bin::MaxOrSecond) || !t.is_float() && t.size() >= 4 && (turns || b == Bin::Sub),
                    };
                    if can && there(f, y) && !f.op(x).has_no_block() {
                        fold[y as usize] = true;
                    } else if can && turns && there(f, x) && !f.op(y).has_no_block() && !fold[in_whose_register(f, fold, y) as usize] {
                        fold[x as usize] = true;
                        if let Op::Bin(_, x, y) | Op::CheckedBin(_, _, x, y, _) = &mut f.all[i as usize].op {
                            std::mem::swap(x, y);
                        }
                    }
                }
                Some((i, Op::Conv(Conv::ZeroExtend | Conv::SignExtend | Conv::Cut, x))) if !f.t(i).is_float() && !f.t(x).is_float() && there(f, x) => fold[x as usize] = true,
                Some((_, Op::Call(c))) => {
                    if let Callee::Ptr(p) = f.calls[c as usize].to {
                        let at_an_index = matches!(f.op(p), Op::Load(a, _) if fold[a as usize]);
                        fold[p as usize] |= there(f, p) && !at_an_index;
                    }
                }
                Some((i, Op::Cmp(..) | Op::StopUnlessLess(..))) => asks = i,
                Some((_, Op::StopIf(c, ..) | Op::Select(c, ..))) if fold[c as usize] && used[c as usize] == 1 => asks = c,
                Some((_, Op::Store(p, o, b))) => {
                    if let (Op::Bin(Bin::Add | Bin::Sub | Bin::And | Bin::Or | Bin::Xor, x, y), 1, false) = (f.op(b), used[b as usize], f.t(b).is_float()) {
                        let same = |f: &Func, x: V| there(f, x) && f.op(x) == Op::Load(p, o);
                        let turns = !matches!(f.op(b), Op::Bin(Bin::Sub, ..));
                        // WHY: `which_are_part_of_what_uses_them` may have made it a part already, as the second one.
                        let (x, y) = if turns && same(f, y) && !fold[in_whose_register(f, fold, x) as usize] { (y, x) } else { (x, y) };
                        if read[b as usize] == now && same(f, x) && x != y && !fold[in_whose_register(f, fold, y) as usize] {
                            if let Op::Bin(_, q, r) = &mut f.all[b as usize].op {
                                (*q, *r) = (x, y);
                            }
                            fold[x as usize] = true;
                            fold[b as usize] = true;
                        }
                    }
                }
                None => {
                    if let End::If(c, ..) = f.blocks[*b as usize].end {
                        if fold[c as usize] && used[c as usize] == 1 {
                            asks = c;
                        }
                    }
                }
                _ => {}
            }
            if asks != NONE {
                if let Op::Cmp(_, x, y) | Op::StopUnlessLess(x, y, _) = f.op(asks) {
                    // WHY: of two fractions, the instruction can only read the one that it names last from memory.
                    let (first, last) = if !f.t(x).is_float() { (true, true) } else if matches!(f.op(asks), Op::Cmp(Cc::LtS | Cc::LtU | Cc::LeS | Cc::LeU, ..)) { (true, false) } else { (false, true) };
                    if last && there(f, y) && !(f.op(x).has_no_block() && f.t(x).is_float()) {
                        fold[y as usize] = true;
                    } else if first && there(f, x) {
                        fold[x as usize] = true;
                    }
                }
            }
            if let Some(i) = i {
                match f.op(i) {
                    Op::Store(..) | Op::VolatileStore(..) | Op::CopyApartOrSame(..) | Op::CopyOverlapping(..) | Op::Fill(..) | Op::Atomic(..) | Op::Fence | Op::Call(_) | Op::Special(..) | Op::SlotDone(_) | Op::VolatileLoad(_) => now += 1,
                    _ => read[i as usize] = now,
                }
            }
        }
    }
}

type Ranges = Vec<(u32, u32)>;
fn overlap(a: &[(u32, u32)], b: &[(u32, u32)]) -> bool {
    let (mut i, mut j) = (0, 0);
    if a.len() * 8 < b.len() {
        return a.iter().any(|r| hits(b, *r));
    }
    if b.len() * 8 < a.len() {
        return b.iter().any(|r| hits(a, *r));
    }
    while i < a.len() && j < b.len() {
        if a[i].1 <= b[j].0 {
            i += 1;
        } else if b[j].1 <= a[i].0 {
            j += 1;
        } else {
            return true;
        }
    }
    false
}
fn hits(all: &[(u32, u32)], r: (u32, u32)) -> bool {
    let i = all.partition_point(|x| x.1 <= r.0);
    i < all.len() && all[i].0 < r.1
}
// WHY: a value of a long function can have thousands, so only what comes after the first of the shorter one moves.
fn join(a: &mut Ranges, b: &[(u32, u32)]) {
    let short;
    let b = if a.len() < b.len() {
        short = std::mem::replace(a, b.to_vec());
        &short
    } else {
        b
    };
    if b.is_empty() {
        return;
    }
    let old = a.split_off(a.partition_point(|x| x.1 <= b[0].0));
    let (mut i, mut j) = (0, 0);
    while i < old.len() && j < b.len() {
        if old[i].0 < b[j].0 {
            a.push(old[i]);
            i += 1;
        } else {
            a.push(b[j]);
            j += 1;
        }
    }
    a.extend_from_slice(&old[i..]);
    a.extend_from_slice(&b[j..]);
}

// WHY: what is added can be anywhere and moves all that is after it, so a long function is in parts. What goes from one part to others is in each of them.
#[derive(Default)]
struct Taken {
    first: Ranges,
    more: Vec<Ranges>,
}
const PART: u32 = 12;
impl Taken {
    fn part(&self, at: u32) -> &[(u32, u32)] {
        match at >> PART {
            0 => &self.first,
            k => self.more.get(k as usize - 1).map_or(&[], |p| p),
        }
    }
    fn any_part<'a>(mut l: &'a [(u32, u32)], mut each: impl FnMut(u32, &'a [(u32, u32)]) -> bool) -> bool {
        while let Some(a) = l.first() {
            let k = a.0 >> PART;
            let (here, rest) = l.split_at(l.partition_point(|r| r.0 >> PART == k));
            let last = &here[here.len() - 1..];
            if each(k << PART, here) || (k + 1..=(last[0].1 - 1) >> PART).any(|k| each(k << PART, last)) {
                return true;
            }
            l = rest;
        }
        false
    }
    fn hit(&self, l: &[(u32, u32)]) -> bool {
        Taken::any_part(l, |at, l| overlap(l, self.part(at)))
    }
    fn put(&mut self, l: &[(u32, u32)]) {
        Taken::any_part(l, |at, l| {
            let k = (at >> PART) as usize;
            if k > self.more.len() {
                self.more.resize(k, vec![]);
            }
            join(if k == 0 { &mut self.first } else { &mut self.more[k - 1] }, l);
            false
        });
    }
    fn first_time_taken(&self, a: u32, z: u32) -> Option<u32> {
        (a >> PART..=(z - 1) >> PART).find_map(|k| {
            let l = self.part(k << PART);
            l.get(l.partition_point(|x| x.1 <= a)).filter(|x| x.0 < z).map(|x| x.0.max(a))
        })
    }
}

fn loops_in_one_piece_and_what_hardly_ever_runs_last(f: &Func, depth: &[u32]) -> Vec<B> {
    let mut seen = vec![false; f.blocks.len()];
    let mut out = vec![];
    let next = |b: B| {
        let mut l: Vec<B> = f.blocks[b as usize].end.targets().map(|t| t.b).collect();
        // WHY: the list is turned around in the end, so what is taken first comes last. That should be what leaves a loop.
        l.reverse();
        l.sort_by_key(|t| (depth[*t as usize], !f.blocks[*t as usize].cold as u32));
        l.reverse();
        l
    };
    let mut todo = vec![(0 as B, next(0))];
    seen[0] = true;
    while let Some((b, l)) = todo.last_mut() {
        match l.pop() {
            Some(n) => {
                if !std::mem::replace(&mut seen[n as usize], true) {
                    todo.push((n, next(n)));
                }
            }
            None => {
                out.push(*b);
                todo.pop();
            }
        }
    }
    out.reverse();
    out.sort_by_key(|b| f.blocks[*b as usize].cold);
    out
}
fn give_ways_that_move_values_a_block(f: &mut Func) {
    for b in 0..f.blocks.len() {
        let mut end = std::mem::replace(&mut f.blocks[b].end, End::Never);
        if !matches!(end, End::Goto(_)) {
            let mut had: Vec<(To, B)> = vec![];
            for t in end.targets_mut() {
                if let Some((_, b)) = had.iter().find(|h| h.0.b == t.b && h.0.args == t.args) {
                    *t = To::new(*b);
                    continue;
                }
                if !t.args.is_empty() {
                    had.push((t.clone(), f.blocks.len() as B));
                    let cold = f.blocks[t.b as usize].cold;
                    let to = std::mem::replace(t, To::new(f.blocks.len() as B));
                    f.blocks.push(Block { params: vec![], all: vec![], end: End::Goto(to), cold });
                }
            }
        }
        f.blocks[b].end = end;
    }
}

struct Bits {
    words: usize,
    all: Vec<u64>,
}
impl Bits {
    fn new(rows: usize, n: usize) -> Bits {
        let words = n.div_ceil(64);
        Bits { words, all: vec![0; rows * words] }
    }
    fn set(&mut self, r: B, i: u32) {
        self.all[r as usize * self.words + i as usize / 64] |= 1 << (i % 64);
    }
    fn clear(&mut self, r: B, i: u32) {
        self.all[r as usize * self.words + i as usize / 64] &= !(1 << (i % 64));
    }
    fn row(&self, r: B) -> &[u64] {
        &self.all[r as usize * self.words..][..self.words]
    }
    fn each(&self, r: B, mut f: impl FnMut(u32)) {
        for (w, x) in self.row(r).iter().enumerate() {
            let mut x = *x;
            while x != 0 {
                f(w as u32 * 64 + x.trailing_zeros());
                x &= x - 1;
            }
        }
    }
}

// WHY: a long function has too many values and blocks for a table of both, so `each` is told of every pair, once.
pub fn at_the_start_of_which_blocks_each_is_needed(before: &LeadingTo, mut uses: Vec<(u32, B)>, made_in: impl Fn(u32) -> B, mut each: impl FnMut(u32, B)) {
    uses.sort_unstable();
    let mut seen: Vec<u32> = vec![NONE; before.len()];
    let mut todo = vec![];
    for (k, b) in uses {
        todo.push(b);
        while let Some(b) = todo.pop() {
            if b != made_in(k) && std::mem::replace(&mut seen[b as usize], k) != k {
                each(k, b);
                todo.extend_from_slice(&before[b as usize]);
            }
        }
    }
}

// WHY: the old number is needed until its last use, so it can only share a register with the next one if that is made after it.
fn count_up_last(f: &mut Func) {
    let mut last_use = vec![NONE; f.all.len()];
    for b in 0..f.blocks.len() {
        if f.blocks[b].all.len() > 400 {
            continue;
        }
        let all = &f.blocks[b].all;
        for (k, i) in all.iter().enumerate() {
            f.uses(*i, &mut |v| last_use[v as usize] = k as u32);
        }
        let mut goes: Vec<V> = vec![];
        for (k, i) in all.iter().enumerate() {
            if let Op::Bin(Bin::Add | Bin::Sub, x, y) = f.op(*i) {
                if f.as_int(y).is_some() && matches!(f.op(x), Op::Param(_)) && last_use[x as usize] > k as u32 && !f.t(*i).is_float() {
                    goes.push(*i);
                }
            }
        }
        if goes.is_empty() {
            continue;
        }
        let old = std::mem::take(&mut f.blocks[b].all);
        let mut new = Vec::with_capacity(old.len());
        for i in old {
            if goes.contains(&i) {
                continue;
            }
            goes.retain(|g| {
                let mut asks = false;
                f.uses(i, &mut |v| asks |= v == *g);
                if asks {
                    new.push(*g);
                }
                !asks
            });
            new.push(i);
        }
        new.extend(goes);
        f.blocks[b].all = new;
    }
}

fn count_right_before_asking(f: &mut Func) {
    for b in 0..f.blocks.len() {
        let End::If(c, ..) = f.blocks[b].end else { continue };
        let Op::Cmp(Cc::Eq | Cc::Ne, x, n) = f.op(c) else { continue };
        if f.as_int(n) != Some(0) || !matches!(f.op(x), Op::Bin(Bin::Add | Bin::Sub, ..)) {
            continue;
        }
        let all = &f.blocks[b].all;
        let mut asked = 0;
        all.iter().for_each(|i| f.uses(*i, &mut |v| asked += (v == x || v == c) as u32));
        if asked == 1 && all.contains(&x) && all.contains(&c) {
            f.blocks[b].all.retain(|i| *i != x && *i != c);
            f.blocks[b].all.extend([x, c]);
        }
    }
}

fn needs_a_frame(f: &Func, b: B, calls_last: bool) -> bool {
    let x = &f.blocks[b as usize];
    let mut asks_for_slot = false;
    let mut see = |v: V| asks_for_slot |= matches!(f.op(v), Op::Slot(..));
    x.end.uses(&mut see);
    x.all.iter().for_each(|i| f.uses(*i, &mut see));
    let changes_what_others_keep = |x: X86| !matches!(x, X86::Pause | X86::Rdtsc | X86::Syscall | X86::RepMovs | X86::RepStos | X86::WhichOf16AreSame | X86::Are64Same | X86::AnyHighBitOf64);
    let calls = x.all.iter().filter(|i| matches!(f.op(**i), Op::Call(_))).count();
    asks_for_slot || x.cold && !calls_last || calls > calls_last as usize || x.all.iter().any(|i| match f.op(*i) {
        Op::Special(x, _) => changes_what_others_keep(x),
        _ => false,
    })
}
fn needs_more_than_the_free_registers(f: &Func, order: &[B], first: &[bool]) -> Vec<bool> {
    let free = ints().iter().fold(0, |all, r| all | m(*r)) & may_be_changed_by_a_call();
    let none_are_folded = &vec![false; f.all.len()];
    let mut home = vec![NONE; f.all.len()];
    for b in order {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *b);
    }
    let has_a_register = |v: V| home[v as usize] != NONE && !f.t(v).is_float() && !f.t(v).is_many() && !matches!(f.op(v), Op::Cmp(..));
    let before = LeadingTo::new(f, order);
    let mut needed_after: Vec<Vec<V>> = vec![vec![]; f.blocks.len()];
    let mut seen = vec![NONE; f.blocks.len()];
    let mut asked: Vec<(V, B)> = vec![];
    for b in order {
        let mut see = |v: V| if has_a_register(v) && home[v as usize] != *b && first[home[v as usize] as usize] { asked.push((v, *b)) };
        f.blocks[*b as usize].all.iter().for_each(|i| f.uses(*i, &mut see));
        f.blocks[*b as usize].end.uses(&mut see);
    }
    asked.sort_unstable();
    asked.dedup();
    for (v, b) in asked {
        let mut todo = vec![b];
        while let Some(b) = todo.pop() {
            if b == home[v as usize] || std::mem::replace(&mut seen[b as usize], v) == v {
                continue;
            }
            for q in &before[b as usize] {
                if first[*q as usize] && !needed_after[*q as usize].contains(&v) {
                    needed_after[*q as usize].push(v);
                }
                todo.push(*q);
            }
        }
    }
    let mut needs = vec![false; f.blocks.len()];
    for b in order {
        let x = &f.blocks[*b as usize];
        if !first[*b as usize] {
            continue;
        }
        let mut now = std::mem::take(&mut needed_after[*b as usize]);
        let see = |now: &mut Vec<V>, v: V| if has_a_register(v) && !now.contains(&v) { now.push(v) };
        x.end.uses(&mut |v| see(&mut now, v));
        let mut most = now.len();
        for i in x.all.iter().rev() {
            now.retain(|v| v != i);
            f.uses(*i, &mut |v| see(&mut now, v));
            let apart = if matches!(f.op(*i), Op::Call(_)) { 0 } else { (rule(f, none_are_folded, *i).also_writes & free).count_ones() as usize };
            most = most.max(now.len() + apart);
        }
        needs[*b as usize] = most > free.count_ones() as usize;
    }
    needs
}
pub fn plan(f: &mut Func) -> Plan {
    count_up_last(f);
    count_right_before_asking(f);
    let ends_in_another = &blocks_that_end_in_another_function(f);
    if f.abi == Abi::Own {
        let mut needs = vec![false; f.blocks.len()];
        f.reachable_in_order().iter().for_each(|b| needs[*b as usize] = needs_a_frame(f, *b, ends_in_another[*b as usize]));
        if let Some((mut g, starts)) = frde_fast::split_off_what_needs_no_frame(f, needs, &|order, first| needs_more_than_the_free_registers(f, order, first)) {
            let p = place_as_the_processor_likes_it(&mut g, &starts);
            if !needs_its_stack_too_early(&g, &p) {
                *f = g;
                return p;
            }
        }
    }
    place_as_the_processor_likes_it(f, &[])
}
fn blocks_that_end_in_another_function(f: &mut Func) -> Vec<bool> {
    let mut all = vec![false; f.blocks.len()];
    let order = f.reachable_in_order();
    if f.abi != Abi::Own || lends_its_frame(f, &order) {
        return all;
    }
    for b in order {
        let x = &f.blocks[b as usize];
        if let End::Goto(t) = &x.end {
            let to = &f.blocks[t.b as usize];
            if let (End::Return(l), true) = (&to.end, to.all.is_empty() && x.all.iter().rev().take(2).any(|i| matches!(f.op(*i), Op::Call(_)))) {
                let l: Vec<V> = l.iter().map(|v| to.params.iter().position(|p| p == v).map_or(*v, |n| t.args[n])).collect();
                if call_that_is_last(f, &x.all, &l).is_some() {
                    f.blocks[b as usize].end = End::Return(l);
                }
            }
        }
        let x = &f.blocks[b as usize];
        all[b as usize] = matches!(&x.end, End::Return(l) if call_that_is_last(f, &x.all, l).is_some());
    }
    all
}
fn lends_its_frame(f: &Func, order: &[B]) -> bool {
    let is_slot = |v: V| matches!(f.op(v), Op::Slot(..));
    order.iter().any(|b| {
        let x = &f.blocks[*b as usize];
        let mut lent = false;
        x.end.uses(&mut |v| lent |= is_slot(v));
        lent || x.all.iter().any(|i| match f.op(*i) {
            Op::Load(..) => false,
            Op::Store(_, _, v) => is_slot(v),
            _ => {
                let mut lent = false;
                f.uses(*i, &mut |v| lent |= is_slot(v));
                lent
            }
        })
    })
}
pub fn call_that_is_last(f: &Func, all: &[V], given_back: &[V]) -> Option<usize> {
    let n = all.len().checked_sub(1)?;
    let n = if matches!(f.op(all[n]), Op::SecondResult(_)) { n.checked_sub(1)? } else { n };
    let Op::Call(c) = f.op(all[n]) else { return None };
    let c = &f.calls[c as usize];
    let same = given_back.iter().zip(&all[n..]).all(|(a, b)| a == b) && given_back.len() <= all.len() - n;
    let all_in_registers = || args(c.abi, c.args.iter().map(|a| f.t(*a))).iter().all(|l| matches!(l, Loc::R(_)));
    (same && f.abi == Abi::Own && c.abi == Abi::Own && !c.never_returns && all_in_registers()).then_some(n)
}
fn place_as_the_processor_likes_it(f: &mut Func, starts: &[B]) -> Plan {
    give_ways_that_move_values_a_block(f);
    for v in 0..f.all.len() {
        if let Op::Bin(Bin::Add, x, y) | Op::CheckedBin(Bin::Add, _, x, y, _) = f.all[v].op {
            // WHY: `carry` and `is_one_lea` only look at the second one.
            if (matches!(f.op(x), Op::Conv(Conv::ZeroExtend, c) if matches!(f.op(c), Op::Cmp(..))) || matches!(f.op(x), Op::Bin(Bin::Shl, _, n) if f.as_int(n).is_some()) && !matches!(f.op(y), Op::Bin(Bin::Shl, ..))) && !f.op(y).has_no_block() {
                if let Op::Bin(_, x, y) | Op::CheckedBin(_, _, x, y, _) = &mut f.all[v].op {
                    std::mem::swap(x, y);
                }
            }
        }
    }
    place_with_loops_apart(f, starts)
}
fn needs_its_stack_too_early(f: &Func, p: &Plan) -> bool {
    let on_stack = |v: &V| matches!(p.loc[*v as usize], Loc::S(_));
    p.order.iter().filter(|b| p.before_the_frame[**b as usize]).any(|b| f.blocks[*b as usize].params.iter().chain(&f.blocks[*b as usize].all).any(on_stack))
}
fn place_with_loops_apart(f: &mut Func, starts: &[B]) -> Plan {
    let p = place(f, starts);
    let first = f.all.len();
    if p.spills == 0 || !make_values_of_their_own_in_loops(f, &p) {
        return p;
    }
    let p = place(f, starts);
    // WHY: one that got no register after all would only be copied from one place on the stack to another.
    let back: Vec<(V, V)> = (first..f.all.len()).filter(|c| matches!(p.loc[*c], Loc::S(_))).filter_map(|c| if let Op::Conv(Conv::SameBits, v) = f.op(c as V) { Some((c as V, v)) } else { None }).collect();
    if back.is_empty() {
        return p;
    }
    let was = |v: V| {
        let mut v = v;
        while let Ok(i) = back.binary_search_by_key(&v, |b| b.0) {
            v = back[i].1;
        }
        v
    };
    for b in p.order {
        let mut all = std::mem::take(&mut f.blocks[b as usize].all);
        all.retain(|i| was(*i) == *i);
        for i in &all {
            f.change(*i, &mut |u| *u = was(*u));
        }
        f.blocks[b as usize].all = all;
        f.blocks[b as usize].end.change(&mut |u| *u = was(*u));
    }
    place(f, starts)
}
// WHY: what is needed for too long to get a register can still have one for as long as a loop takes, if it's a value of its own there.
fn make_values_of_their_own_in_loops(f: &mut Func, p: &Plan) -> bool {
    let over = Dominators::new(f);
    let all = loops_inner_first(f, &over);
    if all.is_empty() {
        return false;
    }
    let n = f.all.len();
    let mut home = vec![NONE; n];
    for b in &over.order {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *b);
    }
    let away = |v: V| matches!(p.loc.get(v as usize), Some(Loc::S(_)));
    let mut more = false;
    for l in &all {
        let within = |b: B| l.inside[b as usize];
        if f.blocks[l.head as usize].cold {
            continue;
        }
        let blocks: Vec<B> = over.order.iter().copied().filter(|b| within(*b)).collect();
        // WHY: what was already made for a loop further in (from `n` on) doesn't count.
        let mut used: Vec<V> = vec![];
        for b in &blocks {
            let mut see = |v: V| if away(v) && !used.contains(&v) { used.push(v) };
            for i in &f.blocks[*b as usize].all {
                if (*i as usize) < n {
                    f.uses(*i, &mut see);
                }
            }
            f.blocks[*b as usize].end.uses(&mut see);
        }
        let mut before = over.before[l.head as usize].iter().filter(|b| !within(**b));
        let (first, second) = (before.next().copied(), before.next());
        for v in used {
            let h = home[v as usize];
            let mut to: Vec<(B, bool)> = vec![];
            if h != NONE && !within(h) {
                if let (Some(b), None) = (first, second) {
                    to.push((b, true));
                }
            } else if h != NONE {
                // WHY: one that is made in the loop gets another value where the loop is left.
                to.extend(over.order.iter().filter(|b| !within(**b) && matches!(over.before[**b as usize][..], [q] if within(q))).map(|b| (*b, false)));
            }
            for (at, ahead) in to {
                let c = f.add(Op::Conv(Conv::SameBits, v), f.t(v));
                let mut some = false;
                let there: Vec<B> = if ahead { blocks.clone() } else { over.order.iter().copied().filter(|b| over.dominates(at, *b)).collect() };
                for b in there {
                    let mut change = |u: &mut V| if *u == v { *u = c; some = true; };
                    for i in f.blocks[b as usize].all.clone() {
                        f.change(i, &mut change);
                    }
                    f.blocks[b as usize].end.change(&mut change);
                }
                if some {
                    more = true;
                    let all = &mut f.blocks[at as usize].all;
                    if ahead { all.push(c) } else { all.insert(0, c) }
                }
            }
        }
    }
    more
}
fn place(f: &mut Func, starts: &[B]) -> Plan {
    let before_the_frame = frde_fast::blocks_before(f, starts);
    let depth = loops_around_each(f);
    let often = how_often_each_runs(f);
    let order = loops_in_one_piece_and_what_hardly_ever_runs_last(f, &depth);
    let mut fold = which_are_part_of_what_uses_them(f, &order);
    from_memory(f, &order, &mut fold);
    let n = f.all.len();
    let mut start = vec![0u32; f.blocks.len()];
    let mut end = vec![0u32; f.blocks.len()];
    let mut at = 0;
    for b in &order {
        start[*b as usize] = at;
        at += 2 + f.blocks[*b as usize].all.len() as u32 * 2;
        end[*b as usize] = at;
        at += 2;
    }
    let mut home = vec![NONE; n];
    let mut cross = vec![NONE; n];
    let mut names: Vec<V> = vec![];
    for b in &order {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *b);
    }
    {
        let mut see = |v: V, b: B| {
            if home[v as usize] != b && cross[v as usize] == NONE {
                cross[v as usize] = names.len() as u32;
                names.push(v);
            }
        };
        for b in &order {
            let x = &f.blocks[*b as usize];
            for i in &x.all {
                if !fold[*i as usize] {
                    reads(f, &fold, *i, &mut |v, _| see(v, *b));
                }
            }
            end_reads(f, &fold, &x.end, &mut |v| see(v, *b));
        }
    }
    let mut uses = vec![];
    for b in &order {
        let x = &f.blocks[*b as usize];
        let mut need = |v: V| {
            if home[v as usize] != *b {
                uses.push((cross[v as usize], *b));
            }
        };
        for i in &x.all {
            if !fold[*i as usize] {
                reads(f, &fold, *i, &mut |v, _| need(v));
            }
        }
        end_reads(f, &fold, &x.end, &mut need);
    }
    // WHY: these are lists: `out` has the last one that is needed after each block, and `others` with each the one before.
    let mut out = vec![NONE; f.blocks.len()];
    let mut others: Vec<(u32, u32)> = vec![];
    let before = LeadingTo::new(f, &order);
    at_the_start_of_which_blocks_each_is_needed(&before, uses, |k| home[names[k as usize] as usize], |k, b| {
        for q in &before[b as usize] {
            let last = &mut out[*q as usize];
            if *last == NONE || others[*last as usize].0 != k {
                others.push((k, *last));
                *last = others.len() as u32 - 1;
            }
        }
    });
    // WHY: this goes from the end to the start, so the ranges of each value come out backwards.
    let mut ranges: Vec<Ranges> = vec![vec![]; n];
    let mut weight = vec![0f32; n];
    let mut until = vec![0u32; n];
    let mut taken: Vec<Ranges> = vec![vec![]; 32];
    let mut written_by_steps = 0;
    let mut calls: Vec<(u32, f32, V)> = vec![];
    for b in order.iter().rev() {
        let (s, e) = (start[*b as usize], end[*b as usize]);
        let x = &f.blocks[*b as usize];
        let cost = often[*b as usize];
        let mut open: Vec<V> = vec![];
        let mut next = out[*b as usize];
        while next != NONE {
            let (k, before) = others[next as usize];
            let v = names[k as usize];
            until[v as usize] = e + 2;
            open.push(v);
            next = before;
        }
        let mut need = |v: V, to: u32, until: &mut Vec<u32>, open: &mut Vec<V>| {
            weight[v as usize] += cost;
            if until[v as usize] == 0 {
                until[v as usize] = to;
                open.push(v);
            }
        };
        end_reads(f, &fold, &x.end, &mut |v| need(v, e + 1, &mut until, &mut open));
        for (k, i) in x.all.iter().enumerate().rev() {
            if fold[*i as usize] {
                continue;
            }
            let p = s + 2 + k as u32 * 2;
            let r = rule(f, &fold, *i);
            let v = *i as usize;
            if f.t(*i) != T::No {
                let from = written_at(f, r, *i, p);
                let to = std::mem::take(&mut until[v]).max(from + 1);
                ranges[v].push((from, to));
            }
            written_by_steps |= r.also_writes;
            let mut also_writes = r.also_writes;
            if matches!(f.op(*i), Op::Call(c) if f.calls[c as usize].abi == Abi::Own) {
                calls.push((p + 1, cost, *i));
                also_writes = 0;
            }
            while also_writes != 0 {
                let g = also_writes.trailing_zeros();
                also_writes &= also_writes - 1;
                taken[g as usize].push((p + 1, p + 2));
            }
            reads(f, &fold, *i, &mut |v, n| need(v, if r.read_after_the_first_write >> n & 1 == 1 { p + 2 } else { p + 1 }, &mut until, &mut open));
        }
        for p in &x.params {
            let to = std::mem::take(&mut until[*p as usize]).max(s + 1);
            ranges[*p as usize].push((s, to));
        }
        for v in open {
            let to = std::mem::take(&mut until[v as usize]);
            if to != 0 {
                ranges[v as usize].push((s, to));
            }
        }
    }
    for r in ranges.iter_mut().chain(&mut taken) {
        r.reverse();
        let mut k = 0;
        for i in 1..r.len() {
            if r[i].0 <= r[k].1 {
                r[k].1 = r[k].1.max(r[i].1);
            } else {
                k += 1;
                r[k] = r[i];
            }
        }
        r.truncate(k + 1);
    }

    let mut shares_with: Vec<V> = (0..n as V).collect();
    fn root(shares_with: &mut [V], mut v: V) -> V {
        while shares_with[v as usize] != v {
            shares_with[v as usize] = shares_with[shares_with[v as usize] as usize];
            v = shares_with[v as usize];
        }
        v
    }
    let mut pairs: Vec<(u32, V, V)> = vec![];
    for b in &order {
        let x = &f.blocks[*b as usize];
        let d = if x.cold { 0 } else { depth[*b as usize] + 1 };
        if let (End::Goto(t), false) = (&x.end, starts.contains(b)) {
            for (p, a) in f.blocks[t.b as usize].params.iter().zip(&t.args) {
                if !f.op(*a).has_no_block() {
                    pairs.push((d * 2 + 1, *p, in_whose_register(f, &fold, *a)));
                }
            }
        }
        for i in &x.all {
            if fold[*i as usize] {
                continue;
            }
            match f.op(*i) {
                Op::Bin(b, x, y) | Op::CheckedBin(b, _, x, y, _) => {
                    let mut pair = |x: V| {
                        let x = in_whose_register(f, &fold, x);
                        if !f.op(x).has_no_block() && !fold[x as usize] {
                            pairs.push((d * 2, *i, x))
                        }
                    };
                    pair(x);
                    if matches!(b, Bin::Add | Bin::Mul | Bin::And | Bin::Or | Bin::Xor) {
                        pair(y);
                    }
                }
                Op::Conv(Conv::Cut | Conv::ZeroExtend, x) | Op::Un(Un::Not | Un::Neg | Un::Swap, x) | Op::HideWhatIsKnown(x) => {
                    let x = in_whose_register(f, &fold, x);
                    if !f.op(x).has_no_block() && !fold[x as usize] {
                        pairs.push((d * 2, *i, x))
                    }
                }
                Op::Select(_, x, y) => pairs.extend([x, y].map(|x| in_whose_register(f, &fold, x)).iter().filter(|x| !f.op(**x).has_no_block() && !fold[**x as usize]).map(|x| (d * 2, *i, *x))),
                _ => {}
            }
        }
    }
    pairs.sort_by_key(|p| std::cmp::Reverse(p.0));
    let mut alone: Map<V, (Ranges, f32)> = Map::default();
    for (_, a, b) in &pairs {
        let (a, b) = (*a, *b);
        let (a, b) = (root(&mut shares_with, a), root(&mut shares_with, b));
        if a == b || f.t(a).is_float() != f.t(b).is_float() || overlap(&ranges[a as usize], &ranges[b as usize]) {
            continue;
        }
        for v in [a, b] {
            alone.entry(v).or_insert_with(|| (ranges[v as usize].clone(), weight[v as usize]));
        }
        let r = std::mem::take(&mut ranges[b as usize]);
        join(&mut ranges[a as usize], &r);
        weight[a as usize] += weight[b as usize];
        shares_with[b as usize] = a;
    }

    let mut wish: Map<V, Vec<R>> = Map::default();
    {
        let mut ask = |shares_with: &mut [V], v: V, l: Loc| {
            let v = in_whose_register(f, &fold, v);
            if let (Loc::R(r), false) = (l, f.op(v).has_no_block()) {
                let w = wish.entry(root(shares_with, v)).or_default();
                if !w.contains(&r) {
                    w.push(r);
                }
            }
        };
        let p = args(f.abi, f.blocks[0].params.iter().map(|p| f.t(*p)));
        for (v, l) in f.blocks[0].params.clone().iter().zip(p) {
            ask(&mut shares_with, *v, l);
        }
        for b in &order {
            let x = &f.blocks[*b as usize];
            let mut last = NONE;
            for i in &x.all {
                match f.op(*i) {
                    Op::Call(c) => {
                        let c = &f.calls[c as usize];
                        for (v, l) in c.args.iter().zip(args(c.abi, c.args.iter().map(|a| f.t(*a)))) {
                            ask(&mut shares_with, *v, l);
                        }
                        let r = rets(c.rets);
                        if c.rets.0 != T::No {
                            ask(&mut shares_with, *i, Loc::R(r[0]));
                        }
                        last = r[1] as V;
                    }
                    Op::SecondResult(_) => ask(&mut shares_with, *i, Loc::R(last as R)),
                    Op::Bin(..) if for_arm() => {}
                    Op::Bin(Bin::DivS | Bin::DivU, ..) if !f.t(*i).is_float() => ask(&mut shares_with, *i, Loc::R(RAX)),
                    Op::Bin(Bin::RemS | Bin::RemU | Bin::HighS | Bin::HighU, ..) => ask(&mut shares_with, *i, Loc::R(RDX)),
                    Op::Bin(Bin::Shl | Bin::ShrS | Bin::ShrU | Bin::Rol, _, n) => ask(&mut shares_with, n, Loc::R(RCX)),
                    _ => {}
                }
            }
            if let End::Return(l) = &x.end {
                for (v, r) in l.iter().zip(rets(f.rets)) {
                    ask(&mut shares_with, *v, Loc::R(r));
                }
            }
        }
    }
    calls.reverse();
    let mut calls_up_to = vec![0f64];
    calls.iter().for_each(|c| calls_up_to.push(calls_up_to[calls_up_to.len() - 1] + c.1 as f64));
    let calls_within = |l: &Ranges| -> f32 {
        l.iter().map(|r| calls_up_to[calls.partition_point(|c| c.0 < r.1)] - calls_up_to[calls.partition_point(|c| c.0 < r.0)]).sum::<f64>() as f32
    };
    let mut taken: Vec<Taken> = taken.iter().map(|l| {
        let mut t = Taken::default();
        t.put(l);
        t
    }).collect();
    if !starts.is_empty() {
        let early: Ranges = order.iter().filter(|b| before_the_frame[**b as usize]).map(|b| (start[*b as usize], end[*b as usize] + 2)).collect();
        ints().iter().filter(|r| may_be_changed_by_a_call() >> **r & 1 == 0).for_each(|r| taken[*r as usize].put(&early));
    }
    let frames = if starts.is_empty() { 1.0 } else { starts.iter().map(|b| often[*b as usize]).sum() };
    // WHY: the more a value is used for how long it's needed, the more a register is worth to it.
    let mut all: Vec<(f32, V)> = vec![];
    for v in 0..n {
        if shares_with[v] == v as V && !ranges[v].is_empty() {
            let len: u32 = ranges[v].iter().map(|r| r.1 - r.0).sum();
            all.push(((weight[v] + 0.0001) / (len as f32 + 8.0), v as V));
        }
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut loc = vec![Loc::No; n];
    let mut stack: Vec<Taken> = vec![];
    let mut away: Map<V, Ranges> = Map::default();
    let mut used = 0u32;
    let mut groups: Map<V, Vec<V>> = Map::default();
    for v in alone.keys() {
        groups.entry(root(&mut shares_with, *v)).or_default().push(*v);
    }
    let mut within: Map<V, Vec<(V, V)>> = Map::default();
    let mut parted = vec![false; n];
    let mut whole = vec![Loc::No; n];
    let find = |v: V, mine: &Ranges, weight: f32, taken: &[Taken], used: u32| {
        let float = f.t(v).is_float();
        let wishes: &[R] = wish.get(&v).map_or(&[], |w| w);
        let usual: &[R] = if float { &[16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29] } else { ints() };
        let put_aside = 2.0 * calls_within(mine);
        let mut best: Option<(f32, R)> = None;
        for r in wishes.iter().filter(|r| (**r >= X) == float && usual.contains(r)).chain(usual) {
            let costs = if may_be_changed_by_a_call() >> r & 1 == 1 { put_aside } else if used >> r & 1 == 0 { frames } else { 0.0 };
            if best.is_none_or(|b| costs < b.0) && !taken[*r as usize].hit(mine) {
                best = Some((costs, *r));
                if costs == 0.0 {
                    break;
                }
            }
        }
        best.filter(|b| b.0 <= weight).map(|b| b.1)
    };
    for (_, v) in all {
        let mut mine = std::mem::take(&mut ranges[v as usize]);
        let pick = find(v, &mine, weight[v as usize], &taken, used);
        // WHY: if they can't all have the same one, some of them can still have one. The rest is on the stack together.
        if let (None, Some(all)) = (pick, groups.get(&v)) {
            if within.is_empty() {
                for (_, a, b) in &pairs {
                    let r = root(&mut shares_with, *a);
                    if r == root(&mut shares_with, *b) {
                        within.entry(r).or_default().push((*a, *b));
                    }
                }
            }
            // WHY: `within` starts with those that become each other most often, so these stay together if there is a register for them.
            let mut some: Vec<(Ranges, f32, Vec<V>)> = all.iter().map(|u| (alone[u].0.clone(), alone[u].1, vec![*u])).collect();
            for (a, b) in within.get(&v).map_or(&[][..], |l| l) {
                let of = |v: &V| some.iter().position(|s| s.2.contains(v)).unwrap();
                let (a, b) = (of(a), of(b));
                if a == b || overlap(&some[a].0, &some[b].0) {
                    continue;
                }
                let mut both = some[a].0.clone();
                join(&mut both, &some[b].0);
                if find(v, &both, some[a].1 + some[b].1, &taken, used).is_some() {
                    let (a, b) = (a.min(b), a.max(b));
                    let gone = some.remove(b);
                    some[a].0 = both;
                    some[a].1 += gone.1;
                    some[a].2.extend(gone.2);
                }
            }
            some.sort_by(|a, b| {
                let dense = |s: &(Ranges, f32, Vec<V>)| s.1 / (s.0.iter().map(|r| r.1 - r.0).sum::<u32>() as f32 + 8.0);
                dense(b).total_cmp(&dense(a)).then(a.2[0].cmp(&b.2[0]))
            });
            mine.clear();
            // WHY: what comes first may have taken what others would have had together. Then each of those tries by itself.
            let mut k = 0;
            while k < some.len() {
                let own = std::mem::take(&mut some[k].0);
                let us = std::mem::take(&mut some[k].2);
                let asked = some[k].1;
                k += 1;
                if let Some(r) = find(v, &own, asked, &taken, used) {
                    taken[r as usize].put(&own);
                    used |= 1 << r;
                    for u in us {
                        loc[u as usize] = Loc::R(r);
                        parted[u as usize] = true;
                    }
                } else if us.len() > 1 {
                    some.extend(us.iter().map(|u| (alone[u].0.clone(), alone[u].1, vec![*u])));
                } else {
                    join(&mut mine, &own);
                    away.insert(us[0], own);
                }
            }
        }
        if mine.is_empty() {
            continue;
        }
        whole[v as usize] = match pick {
            Some(r) => {
                taken[r as usize].put(&mine);
                used |= 1 << r;
                Loc::R(r)
            }
            None => {
                if !groups.contains_key(&v) {
                    away.insert(v, mine.clone());
                }
                let s = match stack.iter().position(|s| !s.hit(&mine)) {
                    Some(s) => s,
                    None => {
                        stack.push(Taken::default());
                        stack.len() - 1
                    }
                };
                stack[s].put(&mine);
                Loc::S(s as u32)
            }
        };
    }
    for v in 0..n {
        let r = root(&mut shares_with, v as V) as usize;
        if home[v] != NONE && f.t(v as V) != T::No && !fold[v] && !parted[v] {
            loc[v] = whole[r];
        }
    }
    let (slots, room) = frame(f, &order, &start, &end);
    let lends_its_frame = lends_its_frame(f, &order);
    let mut p = Plan { lends_its_frame, order, loc, fold, spills: stack.len() as u32, used: used | written_by_steps, slots, room, start, often, pieces_by_value_and_place: vec![], saves: Map::default(), spare: 0, frames_start: starts.to_vec(), before_the_frame };
    let (rare, calls): (Vec<_>, Vec<_>) = calls.into_iter().partition(|c| c.1 <= RARELY);
    put_aside_for(&calls, &mut p, &taken);
    for (at, ..) in &calls {
        for r in (0..32).filter(|r| may_be_changed_by_a_call() >> r & 1 == 1) {
            if !taken[r].hit(&[(*at, *at + 1)]) {
                taken[r].put(&[(*at, *at + 1)]);
            }
        }
    }
    if !away.is_empty() {
        let often = std::mem::take(&mut p.often);
        lend_registers(f, &mut p, &end, &often, &away, &mut taken);
        p.often = often;
    }
    put_aside_for(&rare, &mut p, &taken);
    p
}
fn put_aside_for(calls: &[(u32, f32, V)], p: &mut Plan, taken: &[Taken]) {
    for (at, _, i) in calls {
        let l: Vec<R> = (0..32).filter(|r| may_be_changed_by_a_call() >> r & 1 == 1 && taken[*r as usize].hit(&[(*at, *at + 1)])).collect();
        if !l.is_empty() {
            p.spare = p.spare.max(l.len() as u32);
            p.saves.insert(*i, l);
        }
    }
}

// WHY: what is on the stack can still have a register for a while. That only helps if it's used more than once there.
fn lend_registers(f: &Func, p: &mut Plan, end: &[u32], often: &[f32], away: &Map<V, Ranges>, taken: &mut [Taken]) {
    let n = p.order.len();
    let mut index = vec![NONE; f.blocks.len()];
    p.order.iter().enumerate().for_each(|(i, b)| index[*b as usize] = i as u32);
    let mut before = vec![(NONE, 0u32); n];
    for (i, b) in p.order.iter().enumerate() {
        for t in f.blocks[*b as usize].end.targets() {
            let x = &mut before[index[t.b as usize] as usize];
            *x = (x.0.min(i as u32), x.1.max(i as u32));
        }
    }
    struct Use {
        at: u32,
        to: u32,
        cost: f32,
        block: u32,
        made: bool,
    }
    let mut uses: Map<V, Vec<Use>> = Map::default();
    for (k, b) in p.order.iter().enumerate() {
        let x = &f.blocks[*b as usize];
        let cost = often[*b as usize];
        let mut at = p.start[*b as usize] + 2;
        for i in &x.all {
            if !p.fold[*i as usize] {
                let r = rule(f, &p.fold, *i);
                reads(f, &p.fold, *i, &mut |v, n| if away.contains_key(&v) {
                    uses.entry(v).or_default().push(Use { at, to: if r.read_after_the_first_write >> n & 1 == 1 { at + 2 } else { at + 1 }, cost, block: k as u32, made: false });
                });
                if away.contains_key(i) {
                    let at = written_at(f, r, *i, at);
                    uses.entry(*i).or_default().push(Use { at, to: at + 1, cost, block: k as u32, made: true });
                }
            }
            at += 2;
        }
        let e = end[*b as usize];
        end_reads(f, &p.fold, &x.end, &mut |v| if away.contains_key(&v) {
            uses.entry(v).or_default().push(Use { at: e, to: e + 1, cost, block: k as u32, made: false });
        });
    }
    let mut all: Vec<(f32, V)> = uses.iter().map(|(v, l)| (l.iter().map(|u| u.cost).sum(), *v)).collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    // WHY: a register that is needed from one block to another one has to be kept around every loop on the way, and nothing may lead into the middle.
    let whole = |a: u32, z: u32| -> Option<u32> {
        let (mut k, mut last) = (a + 1, z);
        while k <= last {
            let (from, to) = before[k as usize];
            if from < a {
                return None;
            }
            last = last.max(if to >= k { to } else { 0 });
            k += 1;
        }
        // WHY: around a loop it's needed up to its very end.
        let around = (a + 1..=last).map(|k| before[k as usize]).enumerate().filter(|(i, b)| b.1 >= a + 1 + *i as u32).map(|b| b.1.1).max();
        Some(around.map_or(0, |b| end[p.order[b as usize] as usize] + 2))
    };
    let mut new: Vec<Piece> = vec![];
    for (_, v) in all {
        let (l, live) = (&uses[&v], &away[&v]);
        let float = f.t(v).is_float();
        let mut i = 0;
        while i + 1 < l.len() {
            let from = l[i].at;
            let (mut best, mut until) = (NONE as R, 0);
            let range = if float { X..X + 14 } else { 0..16 };
            for r in range.filter(|r| float || ints().contains(r)) {
                let t = &taken[r as usize];
                let mut c = u32::MAX;
                for (a, z) in &live[live.partition_point(|x| x.1 <= from)..] {
                    if let Some(at) = t.first_time_taken((*a).max(from), *z) {
                        c = at;
                        break;
                    }
                }
                // WHY: one that doesn't have to be saved for it is better.
                let costs = p.used >> r & 1 == 0 && may_be_changed_by_a_call() >> r & 1 == 0;
                if c > until || c == until && !costs {
                    (best, until) = (r, c);
                }
            }
            let mut j = l.partition_point(|u| u.to <= until);
            let mut found = None;
            for _ in 0..12 {
                if j <= i + 1 {
                    break;
                }
                j -= 1;
                if let Some(to) = whole(l[i].block, l[j].block) {
                    let to = to.max(l[j].to);
                    if to <= until {
                        found = Some(to);
                        break;
                    }
                }
            }
            let Some(to) = found else {
                i += 1;
                continue;
            };
            let gain: f32 = l[i + 1..=j].iter().map(|u| u.cost).sum();
            let costs = if p.used >> best & 1 == 0 && may_be_changed_by_a_call() >> best & 1 == 0 { 2.0 } else { 0.0 };
            if gain <= costs {
                i += 1;
                continue;
            }
            let mine: Ranges = live.iter().filter(|x| x.1 > from && x.0 < to).map(|x| (x.0.max(from), x.1.min(to))).collect();
            taken[best as usize].put(&mine);
            p.used |= 1 << best;
            if l[i].made && j + 1 == l.len() && mine == *live {
                p.loc[v as usize] = Loc::R(best);
            } else {
                new.push(Piece { v, r: best, from, to, made: l[i].made });
            }
            i = j + 1;
        }
    }
    new.sort_by_key(|p| (p.v, p.from));
    p.pieces_by_value_and_place = new;
}

pub fn slots_without_registers(f: &Func, order: &[B]) -> (Vec<u32>, u32) {
    let (mut start, mut end) = (vec![0; f.blocks.len()], vec![0; f.blocks.len()]);
    let mut at = 0;
    for b in order {
        start[*b as usize] = at;
        at += f.blocks[*b as usize].all.len() as u32 * 2 + 2;
        end[*b as usize] = at;
        at += 2;
    }
    frame(f, order, &start, &end)
}
// WHY: slots that are never needed at the same time can share a place.
fn frame(f: &Func, order: &[B], start: &[u32], end: &[u32]) -> (Vec<u32>, u32) {
    let n = f.slots.len();
    if n == 0 {
        return (vec![], 0);
    }
    let blocks = f.blocks.len();
    let mut ins = Bits::new(blocks, n);
    let mut outs = Bits::new(blocks, n);
    let words = ins.words;
    // WHY: `true` is a use, and `false` is where one is done.
    let mut marks: Vec<Vec<(u32, u32, bool)>> = vec![vec![]; blocks];
    for b in order {
        let x = &f.blocks[*b as usize];
        let l = &mut marks[*b as usize];
        let s = start[*b as usize];
        for (k, i) in x.all.iter().enumerate() {
            let p = s + 2 + k as u32 * 2;
            if let Op::SlotDone(s) = f.op(*i) {
                l.push((p, s, false));
            } else {
                f.uses(*i, &mut |v| {
                    if let Op::Slot(s, _) = f.op(v) {
                        l.push((p, s, true));
                    }
                });
            }
        }
        x.end.uses(&mut |v| {
            if let Op::Slot(s, _) = f.op(v) {
                l.push((end[*b as usize], s, true));
            }
        });
    }
    loop {
        let mut more = false;
        for b in order {
            let mut now = Bits { words, all: ins.row(*b).to_vec() };
            for (_, s, on) in &marks[*b as usize] {
                if *on { now.set(0, *s) } else { now.clear(0, *s) }
            }
            if now.all != outs.row(*b) {
                outs.all[*b as usize * words..][..words].copy_from_slice(&now.all);
            }
            for t in f.blocks[*b as usize].end.targets() {
                for w in 0..words {
                    let i = &mut ins.all[t.b as usize * words + w];
                    if *i | now.all[w] != *i {
                        *i |= now.all[w];
                        more = true;
                    }
                }
            }
        }
        if !more {
            break;
        }
    }
    let mut ranges: Vec<Ranges> = vec![vec![]; n];
    for b in order {
        let (s, e) = (start[*b as usize], end[*b as usize] + 2);
        let mut from = vec![NONE; n];
        ins.each(*b, |i| from[i as usize] = s);
        let close = |ranges: &mut Vec<Ranges>, k: usize, a: u32, z: u32| match ranges[k].last_mut() {
            Some(l) if l.1 >= a => l.1 = l.1.max(z),
            _ => ranges[k].push((a, z)),
        };
        for (p, k, on) in &marks[*b as usize] {
            let k = *k as usize;
            if *on {
                if from[k] == NONE {
                    from[k] = *p;
                }
            } else if from[k] != NONE {
                close(&mut ranges, k, from[k], *p);
                from[k] = NONE;
            }
        }
        for k in 0..n {
            if from[k] != NONE {
                close(&mut ranges, k, from[k], e);
            }
        }
    }
    let mut by: Vec<usize> = (0..n).collect();
    by.sort_by_key(|i| std::cmp::Reverse((f.slots[*i].align.min(16), f.slots[*i].size)));
    let mut at = vec![0u32; n];
    let mut placed: Vec<usize> = vec![];
    let mut room = 0;
    for i in by {
        if ranges[i].is_empty() || f.slots[i].size == 0 {
            continue;
        }
        let s = f.slots[i];
        // WHY: the stack is only aligned to 16 bytes. One that needs more gets room to move up in.
        let size = if s.align > 16 { s.size + s.align } else { s.size };
        let align = s.align.clamp(1, 16);
        let mut near: Vec<(u32, u32)> = placed.iter().filter(|j| overlap(&ranges[i], &ranges[**j])).map(|j| {
            let s = f.slots[*j];
            (at[*j], at[*j] + if s.align > 16 { s.size + s.align } else { s.size })
        }).collect();
        near.sort_unstable();
        let mut o = 0u32;
        for (a, z) in near {
            if o + size <= a {
                break;
            }
            o = o.max(z).next_multiple_of(align);
        }
        at[i] = o;
        room = room.max(o + size);
        placed.push(i);
    }
    (at, room)
}
