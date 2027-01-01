use crate::{asm::{CountedFrom, Need, R}, emit::{go_past_empty_blocks, loops_end_where_they_may_be_left, Code}, regs::*};
use frde_base::*;
use frde_ir::*;

// WHY: what the processor itself calls a register. `R` is what the plan calls it.
type G = u32;
type Condition = u32;
type Label = u32;
type Bits = u32;
type BytesOfIt = u64;
const ZERO: G = 31;
// WHY: instructions call both of them 31, and mean the one or the other. This keeps them apart until they are written.
const SP: G = 32 | 31;
const WHERE_IT_GOES_BACK_TO: G = 30;
// WHY: the plan gives none of these away. Values come into the first two, addresses are made in the next four, and one is for a place that is too far for an instruction.
const A: G = 9;
const B: G = 10;
const FIRST_ADDRESS: [G; 2] = [11, 12];
const SECOND_ADDRESS: [G; 2] = [13, 14];
const FAR: G = 15;
const C: G = 16;
const CALLED: G = 17;
const FA: G = 28;
const FB: G = 29;
const FC: G = 30;
const FD: G = 31;
const B_OF_THE_PLAN: R = 10;
const FB_OF_THE_PLAN: R = 31;

const EQ: Condition = 0;
const NE: Condition = 1;
const CARRY: Condition = 2;
const NO_CARRY: Condition = 3;
const MINUS: Condition = 4;
const OVERFLOW: Condition = 6;
const HIGHER: Condition = 8;
const LOWER_OR_SAME: Condition = 9;
const GE: Condition = 10;
const LT: Condition = 11;
const GT: Condition = 12;
const LE: Condition = 13;

fn g(r: R) -> G {
    match r {
        0..=7 => r as G,
        8 | 9 => r as G + 11,
        B_OF_THE_PLAN => B,
        12..=15 => r as G + 9,
        FB_OF_THE_PLAN => FB,
        16..=23 => r as G - 16,
        24..=29 => r as G - 8,
        _ => unreachable!("nobody gives {r} away"),
    }
}
fn condition(c: Cc) -> Condition {
    match c {
        Cc::Eq => EQ,
        Cc::Ne => NE,
        Cc::LtS => LT,
        Cc::LeS => LE,
        Cc::GtS => GT,
        Cc::GeS => GE,
        Cc::LtU => NO_CARRY,
        Cc::LeU => LOWER_OR_SAME,
        Cc::GtU => HIGHER,
        Cc::GeU => CARRY,
    }
}
// WHY: what isn't a number is never less, more or the same, and these say so of it.
fn condition_of_fractions(c: Cc) -> Condition {
    match c {
        Cc::Eq => EQ,
        Cc::Ne => NE,
        Cc::LtS | Cc::LtU => MINUS,
        Cc::LeS | Cc::LeU => LOWER_OR_SAME,
        Cc::GtS | Cc::GtU => GT,
        Cc::GeS | Cc::GeU => GE,
    }
}
fn other_way(c: Condition) -> Condition {
    c ^ 1
}
// WHY: bits that an instruction can name itself are ones in a row, turned around, and that again and again.
fn bits_an_instruction_can_name(n: u64, size: BytesOfIt) -> Option<u32> {
    let n = if size == 8 { n } else { n & 0xffff_ffff | n << 32 };
    if n == 0 || n == !0 {
        return None;
    }
    let mut e = 64u32;
    while e > 2 {
        let half = e / 2;
        let mask = (1u64 << half) - 1;
        if n & mask != n >> half & mask {
            break;
        }
        e = half;
    }
    let mask = if e == 64 { !0 } else { (1u64 << e) - 1 };
    let x = n & mask;
    let ones = x.count_ones();
    let in_a_row = (1u64 << ones) - 1;
    let turned = |r: u32| if r == 0 { in_a_row } else { (in_a_row >> r | in_a_row << (e - r)) & mask };
    let r = (0..e).find(|r| turned(*r) == x)?;
    let named = if e == 64 { 1 << 22 } else { 0 } | r << 16 | ((!(e * 2 - 1) & 0x3f) | (ones - 1)) << 10;
    Some(named)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum M {
    At(G, i64),
    With(G, G, u32),
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Logic {
    And = 0,
    Or = 1,
    Xor = 2,
    AndAndTell = 3,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Int,
    Fraction,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Reach {
    Jump,
    If,
    Table,
}

#[derive(Default)]
struct Asm {
    code: Vec<u32>,
    labels: Vec<u32>,
    jumps: Vec<(u32, Label, Reach)>,
    tables: Vec<(u32, Vec<Label>)>,
    needs: Vec<(u32, Need)>,
}
fn wide(size: BytesOfIt) -> Bits {
    ((size == 8) as u32) << 31
}
fn double(size: BytesOfIt) -> Bits {
    ((size == 8) as u32) << 22
}
impl Asm {
    fn i(&mut self, n: u32) {
        self.code.push(n)
    }
    fn three(&mut self, op: u32, d: G, n: G, m: G) {
        self.i(op | (m & 31) << 16 | (n & 31) << 5 | d & 31)
    }
    fn two(&mut self, op: u32, d: G, n: G) {
        self.i(op | (n & 31) << 5 | d & 31)
    }
    fn mov(&mut self, size: BytesOfIt, d: G, n: G) {
        if d != n || size < 8 {
            self.three(0x2a0003e0 | wide(size), d, 0, n);
        }
    }
    fn set(&mut self, d: G, n: i64) {
        let n = n as u64;
        if let Some(b) = bits_an_instruction_can_name(n, 8).filter(|_| n > 0xffff && !n > 0xffff) {
            return self.two(0xb2000000 | b, d, ZERO);
        }
        let parts = |n: u64| (0..4).filter(|k| n >> (k * 16) & 0xffff != 0).count();
        let most_are_ones = parts(!n) < parts(n);
        let x = if most_are_ones { !n } else { n };
        let first = (0..4).find(|k| x >> (k * 16) & 0xffff != 0).unwrap_or(0);
        self.i(if most_are_ones { 0x92800000 } else { 0xd2800000 } | first << 21 | (x >> (first * 16) & 0xffff) as u32 * 32 | d);
        for k in first + 1..4 {
            if x >> (k * 16) & 0xffff != 0 {
                self.i(0xf2800000 | k << 21 | (n >> (k * 16) & 0xffff) as u32 * 32 | d);
            }
        }
    }
    fn add(&mut self, size: BytesOfIt, tell: bool, d: G, n: G, m: G) {
        self.three(0x0b000000 | wide(size) | (tell as u32) << 29, d, n, m)
    }
    fn sub(&mut self, size: BytesOfIt, tell: bool, d: G, n: G, m: G) {
        self.three(0x4b000000 | wide(size) | (tell as u32) << 29, d, n, m)
    }
    fn add_moved_up(&mut self, size: BytesOfIt, d: G, n: G, m: G, by: u32) {
        if n == SP {
            return self.three(0x8b206000 | by << 10, d, n, m);
        }
        self.three(0x0b000000 | wide(size) | by << 10, d, n, m)
    }
    // WHY: `FAR` is only asked for if an instruction can't name the number.
    fn add_int(&mut self, size: BytesOfIt, tell: bool, d: G, n: G, by: i64) {
        let (by, less) = (by.unsigned_abs(), by < 0);
        let op = 0x11000000 | wide(size) | (less as u32) << 30 | (tell as u32) << 29;
        if by < 4096 && n != ZERO {
            self.two(op | (by as u32) << 10, d, n)
        } else if by & 4095 == 0 && by < 4096 << 12 && n != ZERO {
            self.two(op | 1 << 22 | (by >> 12) as u32 * 1024, d, n)
        } else {
            self.set(FAR, by as i64);
            if n == SP || d == SP {
                return self.three(0x8b206000 | (less as u32) << 30, d, n, FAR);
            }
            if less { self.sub(size, tell, d, n, FAR) } else { self.add(size, tell, d, n, FAR) }
        }
    }
    fn compare_int(&mut self, size: BytesOfIt, n: G, with: i64) {
        let (op, by) = if with < 0 { (0x31000000, with.unsigned_abs()) } else { (0x71000000, with as u64) };
        if by < 4096 && n != ZERO {
            return self.two(op | wide(size) | (by as u32) << 10, ZERO, n);
        }
        self.set(FAR, with);
        self.sub(size, true, ZERO, n, FAR)
    }
    fn logic(&mut self, l: Logic, size: BytesOfIt, d: G, n: G, m: G) {
        self.three(0x0a000000 | wide(size) | (l as u32) << 29, d, n, m)
    }
    fn logic_int(&mut self, l: Logic, size: BytesOfIt, d: G, n: G, with: i64) {
        match bits_an_instruction_can_name(with as u64, size) {
            Some(b) => self.two(0x12000000 | wide(size) | (l as u32) << 29 | b, d, n),
            None => {
                self.set(FAR, if size == 8 { with } else { with as u32 as i64 });
                self.logic(l, size, d, n, FAR)
            }
        }
    }
    // WHY: what a shift, an extension and taking bits out have in common.
    fn field(&mut self, signed: bool, size: BytesOfIt, d: G, n: G, from: u32, to: u32) {
        let op = if size == 8 { 0x93400000 } else { 0x13000000 };
        self.two(op | (!signed as u32) << 30 | from << 16 | to << 10, d, n)
    }
    fn extend(&mut self, signed: bool, from: BytesOfIt, d: G, n: G) {
        match (signed, from) {
            (_, 8) => self.mov(8, d, n),
            (false, 4) => self.mov(4, d, n),
            (false, _) => self.field(false, 4, d, n, 0, from as u32 * 8 - 1),
            _ => self.field(true, 8, d, n, 0, from as u32 * 8 - 1),
        }
    }
    fn shift_left(&mut self, size: BytesOfIt, d: G, n: G, by: u32) {
        let all = size as u32 * 8;
        self.field(false, size, d, n, (all - by) % all, all - 1 - by)
    }
    fn shift_right(&mut self, signed: bool, size: BytesOfIt, d: G, n: G, by: u32) {
        self.field(signed, size, d, n, by, size as u32 * 8 - 1)
    }
    fn take_if(&mut self, size: BytesOfIt, c: Condition, d: G, yes: G, no: G) {
        self.three(0x1a800000 | wide(size) | c << 12, d, yes, no)
    }
    fn one_if(&mut self, c: Condition, d: G) {
        self.three(0x1a800400 | other_way(c) << 12, d, ZERO, ZERO)
    }
    fn page_and_place(&mut self, d: G, thing: Gid, off: i32) {
        self.needs.push((self.code.len() as u32 * 4, Need::Near(thing, off, CountedFrom::PageAndPlaceOnArm)));
        self.i(0x90000000 | d);
        self.two(0x91000000, d, d);
    }
    fn to_near(&mut self, to_call: bool, thing: Gid) {
        self.needs.push((self.code.len() as u32 * 4, Need::Near(thing, 0, CountedFrom::JumpOnArm)));
        self.i(if to_call { 0x94000000 } else { 0x14000000 });
    }
    fn new_label(&mut self) -> Label {
        self.labels.push(NONE);
        self.labels.len() as u32 - 1
    }
    fn label(&mut self, l: Label) {
        self.labels[l as usize] = self.code.len() as u32;
    }
    fn jump(&mut self, l: Label) {
        self.jumps.push((self.code.len() as u32, l, Reach::Jump));
        self.i(0x14000000);
    }
    fn jump_if(&mut self, c: Condition, l: Label) {
        self.jumps.push((self.code.len() as u32, l, Reach::If));
        self.i(0x54000000 | c);
    }
    // WHY: with a jump over it, this reaches as far as any other.
    fn jump_far_if(&mut self, c: Condition, l: Label) {
        let over = self.new_label();
        self.jump_if(other_way(c), over);
        self.jump(l);
        self.label(over);
    }
    fn ends_here(&mut self) {
        self.i(0xd4200020)
    }
    fn memory(&mut self, load: bool, kind: Kind, size: BytesOfIt, r: G, m: M) {
        let (size_of_it, how) = if size == 16 { (0, 2 | load as u32) } else { (size.trailing_zeros(), load as u32) };
        let op = size_of_it << 30 | (kind == Kind::Fraction) as u32 * (1 << 26) | how << 22;
        match m {
            M::At(b, off) if off >= 0 && off as u64 % size == 0 && off as u64 / size < 4096 => self.two(op | 0x39000000 | (off as u64 / size) as u32 * 1024, r, b),
            M::At(b, off) if (-256..256).contains(&off) => self.two(op | 0x38000000 | (off as u32 & 511) << 12, r, b),
            M::At(b, off) => {
                self.set(FAR, off);
                self.three(op | 0x38206800, r, b, FAR)
            }
            M::With(b, i, 0) => self.three(op | 0x38206800, r, b, i),
            M::With(b, i, k) if 1 << k == size => self.three(op | 0x38207800, r, b, i),
            M::With(b, i, k) => {
                self.add_moved_up(8, FAR, b, i, k);
                self.two(op | 0x39000000, r, FAR)
            }
        }
    }
    fn finish(mut self) -> (Vec<u8>, Vec<(u32, Need)>) {
        for (at, to) in std::mem::take(&mut self.tables) {
            let start = self.code.len() as u32;
            let l = self.new_label();
            self.labels[l as usize] = start;
            self.jumps.push((at, l, Reach::Table));
            for b in to {
                let far = (self.labels[b as usize] as i32 - start as i32) * 4;
                self.code.push(far as u32);
            }
        }
        for (at, l, reach) in &self.jumps {
            let to = self.labels[*l as usize];
            assert!(to != NONE, "a jump leads nowhere");
            let by = to as i32 - *at as i32;
            self.code[*at as usize] |= match reach {
                Reach::Jump => by as u32 & 0x3ff_ffff,
                Reach::If => {
                    assert!((-(1 << 18)..1 << 18).contains(&by), "a function is too long for its jumps");
                    (by as u32 & 0x7_ffff) << 5
                }
                Reach::Table => {
                    assert!((-(1 << 18)..1 << 18).contains(&by), "a function is too long for its tables");
                    (by as u32 & 0x7_ffff) << 5
                }
            };
        }
        (self.code.iter().flat_map(|i| i.to_le_bytes()).collect(), self.needs)
    }
}

type WhichCheck = u8;
type NumberOfTheCheck = u32;
type Step = u32;
#[derive(Clone, Copy, Debug)]
enum From {
    V(V),
    R(R),
    FrameOfTheCaller(i64),
}
struct Emit<'a> {
    a: Asm,
    f: &'a Func,
    p: &'a Plan,
    // WHY: from the bottom of the frame, there is what goes to others, then these places, then the slots, and at the top what has to be given back.
    spill_at: i64,
    slot_at: i64,
    frame: i64,
    saved: Vec<G>,
    sites: Vec<(WhichCheck, Span)>,
    ends_of_failed_checks: Vec<(Label, NumberOfTheCheck, Option<(V, V)>, Step)>,
    at: u32,
    has_frame: bool,
    goes_on_there: bool,
}

pub fn emit(mut f: Func) -> Code {
    let mut p = plan(&mut f);
    go_past_empty_blocks(&mut f, &mut p);
    loops_end_where_they_may_be_left(&f, &mut p);
    let last_calls: Vec<Option<V>> = f.blocks.iter().map(|x| match &x.end {
        End::Return(l) if !p.lends_its_frame => call_that_is_last(&f, &x.all, l).map(|n| x.all[n]),
        _ => None,
    }).collect();
    let (mut calls, mut out) = (false, 0);
    for b in &p.order {
        for i in &f.blocks[*b as usize].all {
            calls |= matches!(f.op(*i), Op::Call(_) | Op::Special(X86::Switch, _)) && last_calls[*b as usize] != Some(*i);
            if let Op::Call(c) = f.op(*i) {
                let c = &f.calls[c as usize];
                let n = args(c.abi, c.args.iter().map(|a| f.t(*a))).iter().filter_map(|l| if let Loc::S(s) = l { Some(*s as i64 + 1) } else { None }).max().unwrap_or(0);
                out = out.max(n * 8);
            }
        }
    }
    let kept = (0..16).filter(|r| p.used >> r & 1 == 1 && may_be_changed_by_a_call() >> r & 1 == 0 && *r as R != B_OF_THE_PLAN).map(|r| g(r as R));
    let saved: Vec<G> = kept.chain(calls.then_some(WHERE_IT_GOES_BACK_TO)).collect();
    let spill_at = out;
    let slot_at = (spill_at + (p.spills + p.spare) as i64 * 8 + 15) & !15;
    let frame = (slot_at + p.room as i64 + saved.len() as i64 * 8 + 15) & !15;
    let mut e = Emit { a: Asm::default(), f: &f, p: &p, spill_at, slot_at, frame, saved, sites: vec![], ends_of_failed_checks: vec![], at: 0, has_frame: true, goes_on_there: false };
    e.a.labels = vec![NONE; f.blocks.len()];
    if p.frames_start.is_empty() {
        e.start_frame();
    }
    let params = &f.blocks[0].params;
    let above = if p.frames_start.is_empty() { e.frame } else { 0 };
    let moves = params.iter().zip(args(f.abi, params.iter().map(|v| f.t(*v)))).map(|(v, l)| {
        let from = match l {
            Loc::R(r) => From::R(r),
            Loc::S(s) => From::FrameOfTheCaller(above + s as i64 * 8),
            Loc::No => unreachable!("every parameter has a place"),
        };
        (p.loc[*v as usize], from, f.t(*v))
    }).collect();
    e.move_as_if_at_the_same_time(moves);
    let mut fetch: Vec<Piece> = p.pieces_by_value_and_place.iter().filter(|p| !p.made).copied().collect();
    fetch.sort_by_key(|p| p.from);
    for (n, b) in p.order.iter().enumerate() {
        e.a.label(*b);
        let next = p.order.get(n + 1).copied().unwrap_or(NONE);
        let x = &f.blocks[*b as usize];
        if p.frames_start.contains(b) {
            e.start_frame();
        }
        e.has_frame = !p.before_the_frame[*b as usize];
        let start = p.start[*b as usize] + 2;
        let mut never_returns = false;
        for (k, i) in x.all.iter().enumerate() {
            e.at = start + k as u32 * 2;
            if p.fold[*i as usize] {
                continue;
            }
            e.load_what_has_a_register_from_here(&fetch);
            e.goes_on_there = last_calls[*b as usize] == Some(*i);
            e.step(*i, x.all.get(k + 1).copied());
            if e.goes_on_there {
                break;
            }
            if let Op::Call(c) = f.op(*i) {
                never_returns = f.calls[c as usize].never_returns;
            }
        }
        e.at = start + x.all.len() as u32 * 2;
        if last_calls[*b as usize].is_some() {
        } else if never_returns {
            // WHY: something has to be after the call, or it looks like it came from what is next.
            e.a.ends_here();
        } else {
            e.load_what_has_a_register_from_here(&fetch);
            e.end(&x.end, next);
        }
    }
    e.fails();
    let stack = e.frame as u32;
    let sites = e.sites;
    let (bytes, needs) = e.a.finish();
    Code { bytes, needs, sites, stack }
}

impl Emit<'_> {
    fn t(&self, v: V) -> T {
        self.f.t(v)
    }
    fn size(&self, v: V) -> BytesOfIt {
        self.t(v).size()
    }
    fn int(&self, v: V) -> Option<i64> {
        self.f.as_int(v)
    }
    fn loc(&self, v: V) -> Loc {
        self.p.at(self.f, v, self.at)
    }
    fn place_when_made(&self, v: V) -> Loc {
        self.p.made(v).map_or(self.p.loc[v as usize], Loc::R)
    }
    fn all_places_when_made(&self, v: V, from: From, t: T) -> impl Iterator<Item = (Loc, From, T)> {
        [Some(self.p.loc[v as usize]), self.p.made(v).map(Loc::R)].into_iter().flatten().map(move |l| (l, from, t))
    }
    fn spill(&self, s: u32) -> M {
        M::At(SP, self.spill_at + s as i64 * 8)
    }
    fn load_what_has_a_register_from_here(&mut self, all: &[Piece]) {
        for p in all[all.partition_point(|p| p.from < self.at)..].iter().take_while(|p| p.from == self.at) {
            let Loc::S(s) = self.p.loc[p.v as usize] else { unreachable!("only what is on the stack is lent a register") };
            self.a.memory(true, kind(self.t(p.v)), 8, g(p.r), self.spill(s));
        }
    }

    fn slot(&mut self, s: u32, off: i32, r: G) -> M {
        let it = self.f.slots[s as usize];
        let at = self.slot_at + self.p.slots[s as usize] as i64;
        if it.align > 16 {
            self.a.add_int(8, false, r, SP, at + it.align as i64 - 1);
            self.a.logic_int(Logic::And, 8, r, r, -(it.align as i64));
            return M::At(r, off as i64);
        }
        M::At(SP, at + off as i64)
    }
    fn address_into(&mut self, d: G, m: M) {
        match m {
            M::At(b, 0) if b != SP => self.a.mov(8, d, b),
            M::At(b, off) => self.a.add_int(8, false, d, b, off),
            M::With(b, i, k) => self.a.add_moved_up(8, d, b, i, k),
        }
    }
    fn mem(&mut self, v: V, off: i32, free: [G; 2]) -> M {
        let Addr { base, index } = addr(self.f, &self.p.fold, v);
        let m = match self.f.op(base) {
            Op::Slot(s, o) => self.slot(s, o + off, free[0]),
            Op::Global(thing, o) => {
                self.a.page_and_place(free[0], thing, o + off);
                M::At(free[0], 0)
            }
            _ => M::At(self.reg(base, free[0]), off as i64),
        };
        let Some((i, k)) = index else { return m };
        let i = self.reg(i, free[1]);
        match m {
            M::At(b, 0) => M::With(b, i, k as u32),
            M::At(b, off) => {
                self.a.add_moved_up(8, free[0], b, i, k as u32);
                M::At(free[0], off)
            }
            M::With(..) => unreachable!("there is one index"),
        }
    }
    fn into(&mut self, d: G, v: V) {
        let float = self.t(v).is_float();
        match self.f.op(v) {
            Op::Undef => {}
            Op::Int(0) if float => self.a.two(0x9e670000, d, ZERO),
            Op::Int(n) if float => {
                self.a.set(FAR, cut(n, self.t(v)) as i64);
                self.bits_to_fraction(8, d, FAR);
            }
            Op::Int(n) => self.a.set(d, if self.size(v) <= 4 { n as u32 as i64 } else { n }),
            Op::Global(thing, o) => self.a.page_and_place(d, thing, o),
            Op::Slot(s, o) => {
                let m = self.slot(s, o, d);
                self.address_into(d, m);
            }
            _ => match self.loc(v) {
                Loc::R(q) if float => self.move_fraction(d, g(q)),
                Loc::R(q) => {
                    if g(q) != d {
                        self.a.mov(self.size(v), d, g(q));
                    }
                }
                Loc::S(s) => self.a.memory(true, kind(self.t(v)), 8, d, self.spill(s)),
                Loc::No => {
                    let (p, o) = read_by_the_step_that_uses_it(self.f, &self.p.fold, v).unwrap_or_else(|| unreachable!("v{v} {:?}", self.f.op(v)));
                    let m = self.mem(p, o, FIRST_ADDRESS);
                    self.a.memory(true, kind(self.t(v)), self.size(v), d, m);
                }
            },
        }
    }
    fn reg(&mut self, v: V, other: G) -> G {
        if let (Loc::R(r), false) = (self.loc(v), self.f.op(v).has_no_block()) {
            return g(r);
        }
        if self.int(v) == Some(0) && !self.t(v).is_float() && other != FIRST_ADDRESS[0] && other != SECOND_ADDRESS[0] {
            return ZERO;
        }
        self.into(other, v);
        other
    }
    fn to(&self, v: V) -> G {
        match self.place_when_made(v) {
            Loc::R(r) => g(r),
            _ if self.t(v).is_float() => FA,
            _ => A,
        }
    }
    fn done(&mut self, v: V, r: G) {
        let t = self.t(v);
        if let (Some(_), Loc::S(s)) = (self.p.made(v), self.p.loc[v as usize]) {
            self.keep(s, r, t);
        }
        match self.place_when_made(v) {
            Loc::R(q) if t.is_float() => self.move_fraction(g(q), r),
            Loc::R(q) => {
                if g(q) != r {
                    self.a.mov(t.size(), g(q), r)
                }
            }
            Loc::S(s) => self.keep(s, r, t),
            Loc::No => {}
        }
    }
    fn keep(&mut self, s: u32, r: G, t: T) {
        self.a.memory(false, kind(t), 8, r, self.spill(s))
    }
    fn move_fraction(&mut self, d: G, n: G) {
        if d != n {
            self.a.two(0x1e604000, d, n);
        }
    }
    fn bits_to_fraction(&mut self, size: BytesOfIt, d: G, n: G) {
        self.a.two(if size == 8 { 0x9e670000 } else { 0x1e270000 }, d, n)
    }
    fn bits_of_fraction(&mut self, size: BytesOfIt, d: G, n: G) {
        self.a.two(if size == 8 { 0x9e660000 } else { 0x1e260000 }, d, n)
    }
    // WHY: small numbers can have anything above them in their register.
    fn extended(&mut self, v: V, signed: bool, other: G) -> G {
        let size = self.size(v);
        if let Some(n) = self.int(v) {
            let n = if signed { sign(n, self.t(v)) } else { cut(n, self.t(v)) as i64 };
            if n == 0 {
                return ZERO;
            }
            self.a.set(other, n);
            return other;
        }
        let r = self.reg(v, other);
        if size == 8 || !signed && has_zeros_in_front(self.f, in_whose_register(self.f, &self.p.fold, v)) && self.t(v).size() == self.t(in_whose_register(self.f, &self.p.fold, v)).size() {
            return r;
        }
        self.a.extend(signed, size, other, r);
        other
    }

    fn move_as_if_at_the_same_time(&mut self, mut all: Vec<(Loc, From, T)>) {
        let same = |e: &Emit, to: Loc, from: From| match from {
            From::R(r) => to == Loc::R(r),
            From::V(v) => !e.f.op(v).has_no_block() && e.loc(v) == to,
            From::FrameOfTheCaller(_) => false,
        };
        all.retain(|m| m.0 != Loc::No && !same(self, m.0, m.1) && !matches!(m.1, From::V(v) if self.f.op(v) == Op::Undef));
        while !all.is_empty() {
            let free = (0..all.len()).find(|i| !all.iter().enumerate().any(|(j, m)| j != *i && self.reads(m.1, all[*i].0)));
            if let Some(i) = free {
                let (to, from, t) = all.swap_remove(i);
                self.one(to, from, t);
                continue;
            }
            // WHY: they go around in a circle. With one taken out, it's a line.
            let (at, _, t) = all[0];
            let r = if t.is_float() { FB_OF_THE_PLAN } else { B_OF_THE_PLAN };
            let Loc::R(kept) = at else {
                let (_, from, t) = all[0];
                self.one(Loc::R(r), from, t);
                all[0].1 = From::R(r);
                continue;
            };
            if kept >= 16 { self.move_fraction(g(r), g(kept)) } else { self.a.mov(8, g(r), g(kept)) }
            let (to, from, t) = all.swap_remove(0);
            for m in &mut all {
                if same(self, at, m.1) {
                    m.1 = From::R(r);
                }
            }
            self.one(to, from, t);
        }
    }
    fn reads(&self, from: From, place: Loc) -> bool {
        match from {
            From::R(r) => place == Loc::R(r),
            From::FrameOfTheCaller(_) => false,
            From::V(v) => {
                if self.f.op(v).has_no_block() {
                    return false;
                }
                let l = self.loc(v);
                if l != Loc::No {
                    return l == place;
                }
                let mut any = false;
                reads(self.f, &self.p.fold, v, &mut |u, _| any |= self.loc(u) == place);
                any
            }
        }
    }
    fn one(&mut self, to: Loc, from: From, t: T) {
        let float = t.is_float();
        let other = if float { FD } else { A };
        let r = match (to, from) {
            (Loc::R(r), _) => g(r),
            (_, From::R(r)) => g(r),
            (_, From::V(v)) => self.reg(v, other),
            _ => other,
        };
        match (to, from) {
            (Loc::R(_), From::V(v)) => self.into(r, v),
            (_, From::V(_)) => {}
            (_, From::R(q)) if float => self.move_fraction(r, g(q)),
            (_, From::R(q)) => {
                if g(q) != r {
                    self.a.mov(8, r, g(q))
                }
            }
            (_, From::FrameOfTheCaller(o)) => self.a.memory(true, kind(t), 8, r, M::At(SP, o)),
        }
        if let Loc::S(s) = to {
            self.keep(s, r, t);
        }
    }

    fn saved_at(&self, k: usize) -> M {
        M::At(SP, self.frame - (self.saved.len() - k) as i64 * 8)
    }
    fn start_frame(&mut self) {
        let mut left = self.frame;
        // WHY: a page that is there to catch overflows must never be jumped over.
        while left > 4096 {
            self.a.add_int(8, false, SP, SP, -4096);
            self.a.memory(false, Kind::Int, 8, ZERO, M::At(SP, 0));
            left -= 4096;
        }
        if left > 0 {
            self.a.add_int(8, false, SP, SP, -left);
        }
        for (k, r) in self.saved.clone().into_iter().enumerate() {
            self.a.memory(false, Kind::Int, 8, r, self.saved_at(k));
        }
    }
    fn leave_frame(&mut self) {
        if self.has_frame && self.frame > 0 {
            for (k, r) in self.saved.clone().into_iter().enumerate() {
                self.a.memory(true, Kind::Int, 8, r, self.saved_at(k));
            }
            self.a.add_int(8, false, SP, SP, self.frame);
        }
    }
    fn fail_if(&mut self, c: Condition, what: WhichCheck, at: Span, more: Option<(V, V)>) {
        let l = self.a.new_label();
        self.sites.push((what, at));
        self.ends_of_failed_checks.push((l, self.sites.len() as u32 - 1, more, self.at));
        self.a.jump_if(c, l);
    }
    // WHY: `start_and_end_of_failed_checks_on_arm` in `link.rs` finds the two numbers in `A` and `B`, and the number of the check in the next one.
    fn fails(&mut self) {
        for (l, site, more, at) in std::mem::take(&mut self.ends_of_failed_checks) {
            self.at = at;
            self.a.label(l);
            if let Some((x, y)) = more {
                // WHY: making one of them only needs registers that are for addresses.
                self.into(A, x);
                self.into(B, y);
            }
            let at = self.a.code.len() as u32 * 4;
            self.a.needs.push((at, Need::NumberOfACheck(site)));
            self.a.i(0x52800000 | FIRST_ADDRESS[0]);
            self.a.i(0x72a00000 | FIRST_ADDRESS[0]);
            self.a.needs.push((at + 8, Need::WhereChecksFail { with_two_numbers: more.is_some() }));
            self.a.i(0x14000000);
        }
    }

    fn compare(&mut self, c: Cc, x: V, y: V) -> Condition {
        let (t, size) = (self.t(x), self.size(x));
        if t.is_float() {
            let p = self.reg(x, FA);
            let op = 0x1e202000 | double(size);
            if self.int(y) == Some(0) {
                self.a.two(op | 8, 0, p);
            } else {
                let q = self.reg(y, FB);
                self.a.three(op, 0, p, q);
            }
            return condition_of_fractions(c);
        }
        if let (Op::Bin(Bin::And, ..), true, Some(0), Cc::Eq | Cc::Ne) = (self.f.op(x), self.p.fold[x as usize], self.int(y), c) {
            self.ask_for_bits_in_common(x);
            return condition(c);
        }
        let signed = matches!(c, Cc::LtS | Cc::LeS | Cc::GtS | Cc::GeS);
        let p = if size < 4 { self.maybe_folded(x, signed, A) } else if self.is_folded_and(x) { self.bits_in_common(x, A) } else { self.reg(x, A) };
        if let Some(n) = self.int(y) {
            let n = if signed || size >= 4 { sign(n, self.t(y)) } else { cut(n, self.t(y)) as i64 };
            self.a.compare_int(size.max(4), p, n);
        } else {
            let q = if size < 4 { self.extended(y, signed, B) } else { self.reg(y, B) };
            self.a.sub(size.max(4), true, ZERO, p, q);
        }
        condition(c)
    }
    fn is_folded_and(&self, x: V) -> bool {
        self.p.fold[x as usize] && matches!(self.f.op(x), Op::Bin(Bin::And, ..))
    }
    fn maybe_folded(&mut self, x: V, signed: bool, other: G) -> G {
        if self.is_folded_and(x) {
            let r = self.bits_in_common(x, other);
            self.a.extend(signed, self.size(x), other, r);
            return other;
        }
        self.extended(x, signed, other)
    }
    fn bits_in_common(&mut self, v: V, d: G) -> G {
        let Op::Bin(_, x, y) = self.f.op(v) else { unreachable!("only asked of `and`") };
        let size = self.size(v).max(4);
        let p = self.reg(x, d);
        match self.int(y) {
            Some(n) => self.a.logic_int(Logic::And, size, d, p, n),
            None => {
                let q = self.reg(y, B);
                self.a.logic(Logic::And, size, d, p, q);
            }
        }
        d
    }
    fn ask_for_bits_in_common(&mut self, v: V) {
        let Op::Bin(_, x, y) = self.f.op(v) else { unreachable!("only asked of `and`") };
        let size = self.size(v);
        match self.int(y) {
            Some(n) => {
                let p = self.reg(x, A);
                self.a.logic_int(Logic::AndAndTell, size.max(4), ZERO, p, if size < 4 { cut(n, self.t(v)) as i64 } else { n });
            }
            None if size < 4 => {
                self.bits_in_common(v, A);
                self.a.logic_int(Logic::AndAndTell, 4, ZERO, A, (1 << (size * 8)) - 1);
            }
            None => {
                let (p, q) = (self.reg(x, A), self.reg(y, B));
                self.a.logic(Logic::AndAndTell, size, ZERO, p, q);
            }
        }
    }
    fn condition_for(&mut self, v: V) -> Condition {
        if self.p.fold[v as usize] && in_whose_register(self.f, &self.p.fold, v) == v {
            if let Op::Cmp(c, x, y) = self.f.op(v) {
                return self.compare(c, x, y);
            }
            if let Op::Bin(Bin::And, ..) = self.f.op(v) {
                self.ask_for_bits_in_common(v);
                return NE;
            }
        }
        let r = self.reg(v, A);
        self.a.logic_int(Logic::AndAndTell, 4, ZERO, r, 0xff);
        NE
    }

    fn step(&mut self, v: V, next: Option<V>) {
        let t = self.t(v);
        let size = t.size();
        match self.f.op(v) {
            Op::Int(_) | Op::Undef | Op::Global(..) | Op::Slot(..) | Op::Param(_) | Op::Gone | Op::SlotDone(_) | Op::Note(..) | Op::SecondResult(_) => {}
            Op::Bin(b, x, y) if t.is_float() => self.fractions(v, b, x, y),
            Op::Bin(b, x, y) if self.p.fold[y as usize] && carry(self.f, v).is_some() => {
                self.a_comparison_as_a_number(y);
                let (d, p) = (self.to(v), self.reg(x, A));
                if b == Bin::Add { self.a.add(size, false, d, p, B) } else { self.a.sub(size, false, d, p, B) }
                self.done(v, d);
            }
            Op::Bin(Bin::Add, x, y) if self.p.fold[y as usize] && is_one_lea(self.f, v) => {
                let Op::Bin(_, i, n) = self.f.op(y) else { unreachable!("`is_one_lea` looked") };
                let (d, p, q) = (self.to(v), self.reg(x, A), self.reg(i, B));
                self.a.add_moved_up(size, d, p, q, self.int(n).unwrap() as u32);
                self.done(v, d);
            }
            Op::Bin(b, x, y) => self.bin(v, b, x, y),
            Op::Un(u, x) => self.un(v, u, x),
            Op::Conv(c, x) => self.conv(v, c, x),
            Op::Cmp(c, x, y) => {
                let k = self.compare(c, x, y);
                let d = self.to(v);
                self.a.one_if(k, d);
                self.done(v, d);
            }
            Op::Select(c, x, y) => {
                let k = self.condition_for(c);
                let d = self.to(v);
                if t.is_float() {
                    let (p, q) = (self.reg(x, FA), self.reg(y, FB));
                    self.a.three(0x1e200c00 | double(size) | k << 12, d, p, q);
                } else {
                    let (p, q) = (self.reg(x, A), self.reg(y, B));
                    self.a.take_if(size, k, d, p, q);
                }
                self.done(v, d);
            }
            Op::CheckedBin(b, signed, x, y, at) => {
                let what = match b {
                    Bin::Add => 1,
                    Bin::Sub => 2,
                    _ => 3,
                };
                let y = if self.p.fold[y as usize] && carry(self.f, v).is_some() {
                    self.a_comparison_as_a_number(y);
                    None
                } else {
                    Some(y)
                };
                let d = self.to(v);
                let (r, k) = self.and_whether_it_fits(d, b, signed, x, y);
                self.fail_if(k, what, at, None);
                self.done(v, r);
            }
            Op::Overflows(b, signed, x, y) => {
                let (_, k) = self.and_whether_it_fits(C, b, signed, x, Some(y));
                let d = self.to(v);
                self.a.one_if(k, d);
                self.done(v, d);
            }
            Op::StopIf(c, what, at) => {
                if let Some(n) = self.int(c) {
                    if n != 0 {
                        self.a.sub(8, true, ZERO, ZERO, ZERO);
                        self.fail_if(EQ, what, at, None);
                    }
                    return;
                }
                let k = self.condition_for(c);
                self.fail_if(k, what, at, None);
            }
            Op::StopUnlessLess(x, y, at) => {
                let k = self.compare(Cc::GeU, x, y);
                self.fail_if(k, 0, at, Some((x, y)));
            }
            Op::Load(p, o) => self.load(v, p, o),
            Op::VolatileLoad(p) => self.load(v, p, 0),
            Op::Store(p, o, x) => self.put(p, o, x),
            Op::VolatileStore(p, x) => self.put(p, 0, x),
            Op::CopyApartOrSame(to, from, n) => self.copy(to, from, n as i64),
            Op::CopyOverlapping(..) | Op::Fill(..) | Op::Compare(..) => unreachable!("these became calls"),
            Op::Atomic(a, p, x, y) => self.atomic(v, a, p, x, y),
            Op::Fence => self.a.i(0xd5033bbf),
            Op::HideWhatIsKnown(x) => {
                let d = self.to(v);
                self.into(d, x);
                self.done(v, d);
            }
            Op::Call(c) => self.call(v, c, next),
            Op::Special(x, l) => self.special(v, x, l),
            Op::SpecialThatStays(X86SameAllThroughAFunction::FirstWordOfThisThread) => {
                let d = self.to(v);
                self.a.i(0xd53bd060 | d);
                self.done(v, d);
            }
        }
    }
    fn a_comparison_as_a_number(&mut self, y: V) {
        let Op::Conv(_, c) = self.f.op(y) else { unreachable!("`carry` looked") };
        let Op::Cmp(c, p, q) = self.f.op(c) else { unreachable!("`carry` looked") };
        let k = self.compare(c, p, q);
        self.a.one_if(k, B);
    }
    fn load(&mut self, v: V, p: V, o: i32) {
        let m = self.mem(p, o, FIRST_ADDRESS);
        let d = self.to(v);
        self.a.memory(true, kind(self.t(v)), self.size(v), d, m);
        self.done(v, d);
    }
    fn fractions(&mut self, v: V, b: Bin, x: V, y: V) {
        let size = self.size(v);
        let (d, p, q) = (self.to(v), self.reg(x, FA), self.reg(y, FB));
        let op = match b {
            Bin::Mul => 0x1e200800,
            Bin::DivS | Bin::DivU => 0x1e201800,
            Bin::Add => 0x1e202800,
            Bin::Sub => 0x1e203800,
            Bin::MinOrSecond | Bin::MaxOrSecond => {
                self.a.three(0x1e202000 | double(size), 0, p, q);
                let k = if b == Bin::MinOrSecond { MINUS } else { GT };
                self.a.three(0x1e200c00 | double(size) | k << 12, d, p, q);
                return self.done(v, d);
            }
            Bin::And | Bin::Or | Bin::Xor => {
                self.a.three(match b { Bin::And => 0x4e201c00, Bin::Or => 0x4ea01c00, _ => 0x6e201c00 }, d, p, q);
                return self.done(v, d);
            }
            _ => unreachable!("{b:?} of fractions"),
        };
        self.a.three(op | double(size), d, p, q);
        self.done(v, d);
    }
    fn bin(&mut self, v: V, b: Bin, x: V, y: V) {
        let size = self.size(v);
        let wide_enough = size.max(4);
        let d = self.to(v);
        match b {
            Bin::Add | Bin::Sub => {
                let p = self.reg(x, A);
                match self.int(y) {
                    // WHY: with a number, 31 means the stack and not zero.
                    Some(n) if p != ZERO && n != i64::MIN => self.a.add_int(wide_enough, false, d, p, if b == Bin::Add { sign(n, self.t(y)) } else { -sign(n, self.t(y)) }),
                    _ => {
                        let q = self.reg(y, B);
                        if b == Bin::Add { self.a.add(wide_enough, false, d, p, q) } else { self.a.sub(wide_enough, false, d, p, q) }
                    }
                }
            }
            Bin::And | Bin::Or | Bin::Xor => {
                let l = match b { Bin::And => Logic::And, Bin::Or => Logic::Or, _ => Logic::Xor };
                let p = self.reg(x, A);
                match self.int(y) {
                    Some(n) => self.a.logic_int(l, wide_enough, d, p, n),
                    None => {
                        let q = self.reg(y, B);
                        self.a.logic(l, wide_enough, d, p, q);
                    }
                }
            }
            Bin::Mul => {
                let (p, q) = (self.reg(x, A), self.reg(y, B));
                self.a.three(0x1b007c00 | wide(size), d, p, q);
            }
            Bin::Shl | Bin::ShrS | Bin::ShrU => {
                let p = if b == Bin::Shl { self.reg(x, A) } else if size == 4 { self.reg(x, A) } else { self.extended(x, b == Bin::ShrS, A) };
                let bits = size as u32 * 8;
                if let Some(n) = self.int(y) {
                    let n = n as u32 & (bits - 1);
                    if b == Bin::Shl { self.a.shift_left(wide_enough, d, p, n) } else { self.a.shift_right(b == Bin::ShrS, wide_enough, d, p, n) }
                } else {
                    let mut q = self.reg(y, B);
                    if size < 4 {
                        self.a.logic_int(Logic::And, 4, B, q, bits as i64 - 1);
                        q = B;
                    }
                    self.a.three(match b { Bin::Shl => 0x1ac02000, Bin::ShrU => 0x1ac02400, _ => 0x1ac02800 } | wide(size), d, p, q);
                }
            }
            Bin::Rol => {
                let bits = size as u32 * 8;
                if size < 4 {
                    let p = self.extended(x, false, A);
                    // WHY: twice behind each other, turning it is only a shift.
                    self.a.three(0x2a000000 | bits << 10, A, p, p);
                    if let Some(n) = self.int(y) {
                        self.a.shift_right(false, 4, d, A, (bits - (n as u32 & (bits - 1))) % bits);
                    } else {
                        let q = self.reg(y, B);
                        self.a.sub(4, false, B, ZERO, q);
                        self.a.logic_int(Logic::And, 4, B, B, bits as i64 - 1);
                        self.a.three(0x1ac02400, d, A, B);
                    }
                } else if let Some(n) = self.int(y) {
                    let p = self.reg(x, A);
                    let by = (bits - (n as u32 & (bits - 1))) % bits;
                    self.a.three(if size == 8 { 0x93c00000 } else { 0x13800000 } | by << 10, d, p, p);
                } else {
                    let (p, q) = (self.reg(x, A), self.reg(y, B));
                    self.a.sub(4, false, B, ZERO, q);
                    self.a.three(0x1ac02c00 | wide(size), d, p, B);
                }
            }
            Bin::DivS | Bin::DivU | Bin::RemS | Bin::RemU => {
                let signed = matches!(b, Bin::DivS | Bin::RemS);
                let (p, q) = if size < 4 { (self.extended(x, signed, A), self.extended(y, signed, B)) } else { (self.reg(x, A), self.reg(y, B)) };
                let op = if signed { 0x1ac00c00 } else { 0x1ac00800 } | wide(size);
                if matches!(b, Bin::DivS | Bin::DivU) {
                    self.a.three(op, d, p, q);
                } else {
                    self.a.three(op, C, p, q);
                    self.a.three(0x1b008000 | wide(size) | p << 10, d, C, q);
                }
            }
            Bin::HighS | Bin::HighU => {
                let signed = b == Bin::HighS;
                if size == 8 {
                    let (p, q) = (self.reg(x, A), self.reg(y, B));
                    self.a.three(if signed { 0x9b407c00 } else { 0x9bc07c00 }, d, p, q);
                } else {
                    let (p, q) = (self.extended(x, signed, A), self.extended(y, signed, B));
                    self.a.three(0x9b007c00, C, p, q);
                    self.a.shift_right(signed, 8, d, C, size as u32 * 8);
                }
            }
            Bin::MinOrSecond | Bin::MaxOrSecond | Bin::LeastU | Bin::MostU | Bin::LeastS | Bin::MostS | Bin::MulHalvesU | Bin::MulHalvesS | Bin::AllOnesIfSame | Bin::AllOnesIfMoreS => unreachable!("only for fractions, or for many at once"),
        }
        self.done(v, d);
    }
    // WHY: without `y`, the second one is already in `B`. What comes back says when it does NOT fit.
    fn and_whether_it_fits(&mut self, d: G, b: Bin, signed: bool, x: V, y: Option<V>) -> (G, Condition) {
        let size = self.size(x);
        if size < 4 {
            let p = self.extended(x, signed, A);
            let q = y.map_or(B, |y| self.extended(y, signed, B));
            match b {
                Bin::Add => self.a.add(4, false, C, p, q),
                Bin::Sub => self.a.sub(4, false, C, p, q),
                _ => self.a.three(0x1b007c00, C, p, q),
            }
            self.a.extend(signed, size, FAR, C);
            self.a.sub(4, true, ZERO, FAR, C);
            return (C, NE);
        }
        if b != Bin::Mul {
            let p = self.reg(x, A);
            match y.and_then(|y| self.int(y)).map(|n| sign(n, self.t(x))) {
                // WHY: taking away one that is turned around tells something else about what was carried.
                Some(n) if p != ZERO && n >= 0 => self.a.add_int(size, true, d, p, if b == Bin::Add { n } else { -n }),
                _ => {
                    let q = y.map_or(B, |y| self.reg(y, B));
                    if b == Bin::Add { self.a.add(size, true, d, p, q) } else { self.a.sub(size, true, d, p, q) }
                }
            }
            // WHY: taking away zero is written as adding it, and that never carries.
            let takes_away_zero = b == Bin::Sub && p != ZERO && y.and_then(|y| self.int(y)) == Some(0);
            return (d, match (signed, b) {
                (true, _) => OVERFLOW,
                _ if takes_away_zero => CARRY,
                (_, Bin::Add) => CARRY,
                _ => NO_CARRY,
            });
        }
        let (p, q) = (self.reg(x, A), y.map_or(B, |y| self.reg(y, B)));
        if size == 8 {
            self.a.three(0x9b007c00, C, p, q);
            self.a.three(if signed { 0x9b407c00 } else { 0x9bc07c00 }, FAR, p, q);
            if signed {
                self.a.three(0xeb000000 | 2 << 22 | 63 << 10, ZERO, FAR, C);
            } else {
                self.a.sub(8, true, ZERO, FAR, ZERO);
            }
        } else {
            self.a.three(if signed { 0x9b207c00 } else { 0x9ba07c00 }, C, p, q);
            self.a.extend(signed, 4, FAR, C);
            self.a.sub(8, true, ZERO, FAR, C);
        }
        (C, NE)
    }
    fn un(&mut self, v: V, u: Un, x: V) {
        let size = self.size(v);
        let d = self.to(v);
        if self.t(v).is_float() {
            let p = self.reg(x, FA);
            self.a.two(double(size) | match u {
                Un::Neg => 0x1e214000,
                Un::Sqrt => 0x1e21c000,
                Un::Round(how) => [0x1e244000, 0x1e254000, 0x1e24c000, 0x1e25c000][how as usize & 3],
                _ => unreachable!("{u:?} of fractions"),
            }, d, p);
            return self.done(v, d);
        }
        match u {
            Un::Neg | Un::Not => {
                let p = self.reg(x, A);
                if u == Un::Neg { self.a.sub(size, false, d, ZERO, p) } else { self.a.three(0x2a200000 | wide(size), d, ZERO, p) }
            }
            Un::Swap => {
                let p = self.reg(x, A);
                self.a.two(if size == 8 { 0xdac00c00 } else { 0x5ac00800 }, d, p);
                if size == 2 {
                    self.a.shift_right(false, 4, d, d, 16);
                }
            }
            Un::Ones => {
                let p = self.extended(x, false, A);
                self.a.two(0x9e670000, FA, p);
                self.a.two(0x0e205800, FA, FA);
                self.a.two(0x0e31b800, FA, FA);
                self.a.two(0x1e260000, d, FA);
            }
            Un::Leading => {
                let p = self.extended(x, false, A);
                self.a.two(0x5ac01000 | wide(size), C, p);
                self.a.add_int(4, false, d, C, size as i64 * 8 - size.max(4) as i64 * 8);
            }
            Un::Trailing => {
                let mut p = self.reg(x, A);
                if size < 4 {
                    self.a.logic_int(Logic::Or, 4, A, p, 1 << (size * 8));
                    p = A;
                }
                self.a.two(0x5ac00000 | wide(size), C, p);
                self.a.two(0x5ac01000 | wide(size), d, C);
            }
            Un::Sqrt | Un::Round(_) => unreachable!("only for fractions"),
        }
        self.done(v, d);
    }
    fn conv(&mut self, v: V, c: Conv, x: V) {
        let (from, to) = (self.t(x), self.t(v));
        let d = self.to(v);
        match c {
            Conv::ZeroExtend | Conv::SignExtend => {
                let r = self.extended(x, c == Conv::SignExtend, d);
                if r != d {
                    self.a.mov(to.size(), d, r);
                }
            }
            Conv::Cut => {
                let r = self.reg(x, d);
                if r != d {
                    self.a.mov(to.size(), d, r);
                }
            }
            Conv::SignedToFloat => {
                let r = if from.size() < 4 { self.extended(x, true, A) } else { self.reg(x, A) };
                self.a.two(0x1e220000 | wide(from.size()) | double(to.size()), d, r);
            }
            Conv::FloatToSigned => {
                let p = self.reg(x, FA);
                let wide_enough = to.size().max(4);
                let end = if wide_enough == 8 { 9223372036854775808.0f64 } else { 2147483648.0 };
                self.a.set(FAR, if from.size() == 8 { end.to_bits() as i64 } else { (end as f32).to_bits() as i64 });
                self.bits_to_fraction(from.size(), FB, FAR);
                self.a.three(0x1e202000 | double(from.size()), 0, p, FB);
                self.a.two(0x1e380000 | wide(wide_enough) | double(from.size()), A, p);
                self.a.set(B, if wide_enough == 8 { i64::MIN } else { 1 << 31 });
                // WHY: whoever asks for this expects the smallest number for all that is too large, and for what is none.
                self.a.take_if(wide_enough, MINUS, d, A, B);
            }
            Conv::FloatToFloat => {
                let p = self.reg(x, FA);
                self.a.two(if from.size() == 8 { 0x1e624000 } else { 0x1e22c000 }, d, p);
            }
            Conv::InEach => unreachable!("nothing is made of many at once here"),
            Conv::SameBits => match (from.is_float(), to.is_float()) {
                (true, false) => {
                    let p = self.reg(x, FA);
                    self.bits_of_fraction(from.size(), d, p);
                }
                (false, true) => {
                    let p = self.reg(x, A);
                    self.bits_to_fraction(from.size(), d, p);
                }
                _ => self.into(d, x),
            },
        }
        self.done(v, d);
    }
    fn put(&mut self, p: V, o: i32, x: V) {
        let (t, size) = (self.t(x), self.size(x));
        if self.f.op(x) == Op::Undef {
            return;
        }
        if let (true, Op::Bin(b, had, y)) = (self.p.fold[x as usize], self.f.op(x)) {
            let m = self.mem(p, o, SECOND_ADDRESS);
            self.a.memory(true, Kind::Int, size, A, m);
            debug_assert!(self.p.fold[had as usize]);
            let q = self.reg(y, B);
            match b {
                Bin::Add => self.a.add(size, false, A, A, q),
                Bin::Sub => self.a.sub(size, false, A, A, q),
                Bin::And => self.a.logic(Logic::And, size, A, A, q),
                Bin::Or => self.a.logic(Logic::Or, size, A, A, q),
                _ => self.a.logic(Logic::Xor, size, A, A, q),
            }
            return self.a.memory(false, Kind::Int, size, A, m);
        }
        let m = self.mem(p, o, SECOND_ADDRESS);
        if self.int(x) == Some(0) {
            return self.a.memory(false, Kind::Int, size, ZERO, m);
        }
        let r = self.reg(x, if t.is_float() { FA } else { A });
        self.a.memory(false, kind(t), size, r, m);
    }
    fn copy(&mut self, to: V, from: V, n: i64) {
        let simple = |e: &mut Emit, m: M, d: G| match m {
            M::At(b, off) if off >= 0 && off + n < 4096 => (b, off),
            m => {
                e.address_into(d, m);
                (d, 0)
            }
        };
        let m = self.mem(from, 0, FIRST_ADDRESS);
        let (p, p_off) = simple(self, m, FIRST_ADDRESS[0]);
        let m = self.mem(to, 0, SECOND_ADDRESS);
        let (q, q_off) = simple(self, m, SECOND_ADDRESS[0]);
        let mut at = 0;
        let (mut p, mut p_off, mut q, mut q_off) = (p, p_off, q, q_off);
        if n > LARGEST_COPY_WITHOUT_A_LOOP as i64 {
            self.address_into(FIRST_ADDRESS[0], M::At(p, p_off));
            self.address_into(SECOND_ADDRESS[0], M::At(q, q_off));
            (p, p_off, q, q_off) = (FIRST_ADDRESS[0], 0, SECOND_ADDRESS[0], 0);
            self.a.set(C, n / 32);
            let l = self.a.new_label();
            self.a.label(l);
            // WHY: two at once, and the address goes on by both.
            self.a.i(0xacc00000 | 2 << 15 | FB << 10 | p << 5 | FA);
            self.a.i(0xac800000 | 2 << 15 | FB << 10 | q << 5 | FA);
            self.a.add_int(8, true, C, C, -1);
            self.a.jump_if(NE, l);
            at = n / 32 * 32;
            p_off = -at;
            q_off = -at;
        }
        while at < n {
            let left = n - at;
            // WHY: what is on the stack was mostly put there just now, a field at a time. Asking for more than one of them at once would have to wait until all of them have arrived in memory.
            let parts = n <= 64 && matches!(self.f.op(from), Op::Slot(..));
            let (size, o) = match left {
                _ if parts => (1 << left.min(8).ilog2(), at),
                16.. => (16, at),
                9.. if n >= 16 => (16, n - 16),
                8.. => (8, at),
                5.. if n >= 8 => (8, n - 8),
                4.. => (4, at),
                2.. => (2, at),
                _ => (1, at),
            };
            let (kind, r) = if size == 16 { (Kind::Fraction, FA) } else { (Kind::Int, A) };
            self.a.memory(true, kind, size as u64, r, M::At(p, p_off + o));
            self.a.memory(false, kind, size as u64, r, M::At(q, q_off + o));
            at = o + size;
        }
    }
    fn atomic(&mut self, v: V, a: At, p: V, x: V, y: V) {
        let size = if a == At::Store { self.size(x) } else { self.size(v) };
        let how_large = size.trailing_zeros() << 30;
        let at = match self.mem(p, 0, FIRST_ADDRESS) {
            M::At(b, 0) => b,
            m => {
                self.address_into(FIRST_ADDRESS[0], m);
                FIRST_ADDRESS[0]
            }
        };
        match a {
            At::Load => {
                let d = self.to(v);
                self.a.two(0x08dffc00 | how_large, d, at);
                self.done(v, d);
            }
            At::Store => {
                let r = self.another(x, A);
                self.a.two(0x089ffc00 | how_large, r, at);
            }
            At::Swap | At::Add => {
                let r = self.another(x, A);
                let d = self.to(v);
                self.a.three(if a == At::Swap { 0x38e08000 } else { 0x38e00000 } | how_large, d, at, r);
                self.done(v, d);
            }
            At::Cas => {
                let new = self.another(y, B);
                self.another_into(x, A);
                self.a.three(0x08e0fc00 | how_large, new, at, A);
                self.done(v, A);
            }
        }
    }
    // WHY: reading it from memory would need the register with the address that waits for this.
    fn another(&mut self, v: V, other: G) -> G {
        if let (Loc::R(r), false) = (self.loc(v), self.f.op(v).has_no_block()) {
            return g(r);
        }
        self.another_into(v, other);
        other
    }
    fn another_into(&mut self, v: V, d: G) {
        debug_assert!(self.loc(v) != Loc::No || self.f.op(v).has_no_block(), "only some steps read from memory themselves, and this is none of them");
        self.into(d, v)
    }
    fn call(&mut self, v: V, c: u32, next: Option<V>) {
        let c = &self.f.calls[c as usize];
        assert!(!matches!(c.abi, Abi::Interrupt), "only x86 has this way to call");
        let places = args(c.abi, c.args.iter().map(|a| self.t(*a)));
        let aside: Vec<(R, M)> = self.p.saves.get(&v).into_iter().flatten().enumerate().map(|(k, r)| (*r, self.spill(self.p.spills + k as u32))).collect();
        let kind_of = |r: R| if r >= 16 { Kind::Fraction } else { Kind::Int };
        for (r, m) in &aside {
            self.a.memory(false, kind_of(*r), 8, g(*r), *m);
        }
        // WHY: first what goes on the stack, while everything is still where it was.
        for (a, l) in c.args.iter().zip(&places) {
            if let Loc::S(s) = l {
                let t = self.t(*a);
                let r = if c.abi != Abi::Own && t.size() < 4 { self.extended(*a, false, A) } else { self.reg(*a, if t.is_float() { FA } else { A }) };
                self.a.memory(false, kind(t), 8, r, M::At(SP, *s as i64 * 8));
            }
        }
        if let Callee::Ptr(p) = c.to {
            self.into(CALLED, p);
        }
        let moves = c.args.iter().zip(&places).filter(|x| matches!(x.1, Loc::R(_))).map(|(a, l)| (*l, From::V(*a), self.t(*a))).collect();
        self.move_as_if_at_the_same_time(moves);
        // WHY: others expect small numbers to fill at least 32 bits.
        for (a, l) in c.args.iter().zip(&places).filter(|_| c.abi != Abi::Own) {
            if let (Loc::R(r), 1 | 2, false) = (l, self.size(*a), self.t(*a).is_float()) {
                self.a.extend(false, self.size(*a), g(*r), g(*r));
            }
        }
        if self.goes_on_there {
            self.leave_frame();
            return match c.to {
                Callee::Global(thing) => self.a.to_near(false, thing),
                Callee::Ptr(_) => self.a.i(0xd61f0000 | CALLED << 5),
            };
        }
        match c.to {
            Callee::Global(thing) => self.a.to_near(true, thing),
            Callee::Ptr(_) => self.a.i(0xd63f0000 | CALLED << 5),
        }
        if c.rets.0 != T::No {
            let r = rets(c.rets);
            let mut back: Vec<(Loc, From, T)> = self.all_places_when_made(v, From::R(r[0]), c.rets.0).collect();
            if let Some(n) = next.filter(|n| self.f.op(*n) == Op::SecondResult(v)) {
                back.extend(self.all_places_when_made(n, From::R(r[1]), c.rets.1));
            }
            self.move_as_if_at_the_same_time(back);
        }
        for (r, m) in &aside {
            self.a.memory(true, kind_of(*r), 8, g(*r), *m);
        }
    }
    fn special(&mut self, v: V, x: X86, l: u32) {
        let l = self.f.args_of_special[l as usize].clone();
        match x {
            X86::Trap => self.a.ends_here(),
            X86::Pause => self.a.i(0xd503203f),
            X86::Rdtsc => {
                let d = self.to(v);
                self.a.i(0xd53be040 | d);
                self.done(v, d);
            }
            X86::RepMovs => {
                self.into(SECOND_ADDRESS[0], l[0]);
                self.into(C, l[2]);
                self.into(FIRST_ADDRESS[0], l[1]);
                let (from, to) = (FIRST_ADDRESS[0], SECOND_ADDRESS[0]);
                let (large, small, over) = (self.a.new_label(), self.a.new_label(), self.a.new_label());
                self.a.label(large);
                self.a.add_int(8, true, C, C, -32);
                self.a.jump_if(NO_CARRY, small);
                self.a.i(0xacc00000 | 2 << 15 | FB << 10 | from << 5 | FA);
                self.a.i(0xac800000 | 2 << 15 | FB << 10 | to << 5 | FA);
                self.a.jump(large);
                self.a.label(small);
                self.a.add_int(8, false, C, C, 32);
                let one = self.a.new_label();
                self.a.label(one);
                self.a.add_int(8, true, C, C, -1);
                self.a.jump_if(NO_CARRY, over);
                self.a.i(0x38401400 | from << 5 | A);
                self.a.i(0x38001400 | to << 5 | A);
                self.a.jump(one);
                self.a.label(over);
            }
            X86::RepStos => {
                self.into(SECOND_ADDRESS[0], l[0]);
                self.into(C, l[2]);
                self.into(A, l[1]);
                let to = SECOND_ADDRESS[0];
                let (two, last, over) = (self.a.new_label(), self.a.new_label(), self.a.new_label());
                self.a.label(two);
                self.a.add_int(8, true, C, C, -2);
                self.a.jump_if(NO_CARRY, last);
                self.a.i(0xa8800000 | 2 << 15 | A << 10 | to << 5 | A);
                self.a.jump(two);
                self.a.label(last);
                self.a.add_int(8, true, C, C, 2);
                self.a.jump_if(EQ, over);
                self.a.memory(false, Kind::Int, 8, A, M::At(to, 0));
                self.a.label(over);
            }
            X86::AnyHighBitOf64 => {
                let p = self.reg(l[0], FIRST_ADDRESS[0]);
                self.a.memory(true, Kind::Fraction, 16, FA, M::At(p, 0));
                for k in 1..4 {
                    self.a.memory(true, Kind::Fraction, 16, FB, M::At(p, k * 16));
                    self.a.three(0x4ea01c00, FA, FA, FB);
                }
                self.a.two(0x6e30a800, FA, FA);
                self.a.two(0x1e260000, A, FA);
                self.a.logic_int(Logic::AndAndTell, 4, ZERO, A, 0x80);
                self.answer(v, NE);
            }
            X86::WhichOf16AreSame => {
                let (p, q) = (self.reg(l[0], FIRST_ADDRESS[0]), self.reg(l[1], SECOND_ADDRESS[0]));
                self.a.memory(true, Kind::Fraction, 16, FA, M::At(p, 0));
                self.a.memory(true, Kind::Fraction, 16, FB, M::At(q, 0));
                self.a.three(0x6e208c00, FA, FA, FB);
                // WHY: each byte keeps the bit of its own place, and adding neighbours three times puts eight of them together.
                self.a.set(A, 0x8040_2010_0804_0201u64 as i64);
                self.a.two(0x4e080c00, FB, A);
                self.a.three(0x4e201c00, FA, FA, FB);
                (0..3).for_each(|_| self.a.three(0x4e20bc00, FA, FA, FA));
                self.a.two(0x1e260000, A, FA);
                let d = self.to(v);
                self.a.extend(false, 2, d, A);
                self.done(v, d);
            }
            X86::Are64Same => {
                let (p, q) = (self.reg(l[0], FIRST_ADDRESS[0]), self.reg(l[1], SECOND_ADDRESS[0]));
                for k in 0..4 {
                    let d = if k == 0 { FA } else { FB };
                    self.a.memory(true, Kind::Fraction, 16, d, M::At(p, k * 16));
                    self.a.memory(true, Kind::Fraction, 16, FC, M::At(q, k * 16));
                    self.a.three(0x6e201c00, d, d, FC);
                    if k > 0 {
                        self.a.three(0x4ea01c00, FA, FA, FB);
                    }
                }
                self.a.two(0x6e30a800, FA, FA);
                self.a.two(0x1e260000, A, FA);
                self.a.sub(4, true, ZERO, A, ZERO);
                self.answer(v, EQ);
            }
            X86::Switch => {
                self.into(A, l[0]);
                self.into(B, l[1]);
                // WHY: all that a function has to give back as it was, with where this goes on at the lowest end.
                const ROOM: i64 = 160;
                let keeps: Vec<G> = (19..=30).collect();
                self.a.add_int(8, false, SP, SP, -ROOM);
                keeps.iter().zip(1..).for_each(|(r, k)| self.a.memory(false, Kind::Int, 8, *r, M::At(SP, k * 8)));
                let here = self.a.new_label();
                self.a.jumps.push((self.a.code.len() as u32, here, Reach::Table));
                self.a.i(0x10000000 | C);
                self.a.memory(false, Kind::Int, 8, C, M::At(SP, 0));
                self.address_into(C, M::At(SP, 0));
                self.a.memory(false, Kind::Int, 8, C, M::At(A, 0));
                self.a.memory(true, Kind::Int, 8, C, M::At(B, 0));
                // WHY: a new stack has one word at its end, and only multiples of 16 can be a stack here.
                self.a.add_int(8, false, SP, B, 16);
                self.a.i(0xd61f0000 | C << 5);
                self.a.label(here);
                keeps.iter().zip(1..).for_each(|(r, k)| self.a.memory(true, Kind::Int, 8, *r, M::At(SP, k * 8 - 16)));
                self.a.add_int(8, false, SP, SP, ROOM - 16);
            }
            _ => panic!("{x:?} is only there on x86"),
        }
    }
    fn answer(&mut self, v: V, c: Condition) {
        let d = self.to(v);
        self.a.one_if(c, d);
        self.done(v, d);
    }

    fn end(&mut self, e: &End, next: frde_ir::B) {
        match e {
            End::Never => self.a.ends_here(),
            End::Goto(t) => {
                let moves = self.f.blocks[t.b as usize].params.iter().zip(&t.args).map(|(p, a)| (self.p.loc[*p as usize], From::V(*a), self.t(*p))).collect();
                self.move_as_if_at_the_same_time(moves);
                if t.b != next {
                    self.a.jump(t.b);
                }
            }
            End::If(c, x, y) => {
                let k = self.condition_for(*c);
                if x.b == next {
                    self.a.jump_if(other_way(k), y.b);
                } else if y.b != next && self.p.often[y.b as usize] > self.p.often[x.b as usize] {
                    self.a.jump_if(other_way(k), y.b);
                    self.a.jump(x.b);
                } else {
                    self.a.jump_if(k, x.b);
                    if y.b != next {
                        self.a.jump(y.b);
                    }
                }
            }
            End::Switch(c, l, d) => {
                let t = self.t(*c);
                let mut l: Vec<(i64, frde_ir::B)> = l.iter().map(|x| (sign(x.0, t), x.1.b)).collect();
                l.sort_unstable();
                let r = if t.size() == 8 { self.reg(*c, A) } else { self.extended(*c, true, A) };
                if !self.table(r, &l, d.b) {
                    self.find_the_case_by_halves(r, &l, d.b);
                    if d.b != next || l.len() > 3 {
                        self.a.jump(d.b);
                    }
                }
            }
            End::Return(l) => {
                let to = rets(self.f.rets);
                let moves = l.iter().zip(to).map(|(v, r)| (Loc::R(r), From::V(*v), self.t(*v))).collect();
                self.move_as_if_at_the_same_time(moves);
                self.leave_frame();
                self.a.i(0xd65f03c0);
            }
        }
    }
    fn table(&mut self, r: G, l: &[(i64, frde_ir::B)], other: frde_ir::B) -> bool {
        let (Some(first), Some(last)) = (l.first(), l.last()) else { return false };
        let n = last.0.wrapping_sub(first.0) as u64;
        if l.len() < 5 || n > l.len() as u64 * 4 || i32::try_from(first.0).is_err() {
            return false;
        }
        let mut to = vec![other; n as usize + 1];
        l.iter().for_each(|(k, b)| to[k.wrapping_sub(first.0) as usize] = *b);
        self.a.add_int(8, false, B, r, -first.0);
        self.a.compare_int(8, B, n as i64);
        self.a.jump_far_if(HIGHER, other);
        self.a.tables.push((self.a.code.len() as u32, to));
        self.a.i(0x10000000 | C);
        // WHY: the table says how far each block is from its own start, in 4 bytes with their sign.
        self.a.three(0xb8a07800, B, C, B);
        self.a.add(8, false, C, C, B);
        self.a.i(0xd61f0000 | C << 5);
        true
    }
    // WHY: if it's none of the cases, it goes on after this.
    fn find_the_case_by_halves(&mut self, r: G, l: &[(i64, frde_ir::B)], other: frde_ir::B) {
        if l.len() <= 3 {
            for (n, b) in l {
                self.a.compare_int(8, r, *n);
                self.a.jump_if(EQ, *b);
            }
            return;
        }
        let mid = l.len() / 2;
        self.a.compare_int(8, r, l[mid].0);
        self.a.jump_if(EQ, l[mid].1);
        let right = self.a.new_label();
        self.a.jump_if(GT, right);
        self.find_the_case_by_halves(r, &l[..mid], other);
        self.a.jump(other);
        self.a.label(right);
        self.find_the_case_by_halves(r, &l[mid + 1..], other);
    }
}
fn kind(t: T) -> Kind {
    if t.is_float() { Kind::Fraction } else { Kind::Int }
}

pub struct Ends {
    pub bytes: Vec<u8>,
    pub needs: Vec<(u32, Need)>,
    pub start: u32,
    pub fail: u32,
    pub fail_index: u32,
}
pub const NUMBER_FOR_THE_TABLE_OF_CHECKS: Gid = u32::MAX;
const CHECKS: i32 = 0;
const NAMES_OF_FILES: i32 = 1;
// WHY: the system calls the start as C does, with how many words there are and where they are. Our own code expects the number right before them, where the system has it too.
pub fn start_and_end_of_failed_checks(begin: Gid, main: Option<Gid>, end: Gid, check: Gid) -> Ends {
    let mut a = Asm::default();
    a.add_int(8, false, SP, SP, -16);
    a.memory(false, Kind::Int, 8, 0, M::At(1, -8));
    a.add_int(8, false, 0, 1, -8);
    [Some(begin), main, Some(end)].into_iter().flatten().for_each(|f| a.to_near(true, f));
    a.ends_here();
    let mut ends = [0; 2];
    for (with_two_numbers, at) in [false, true].into_iter().zip(&mut ends) {
        *at = a.code.len() as u32 * 4;
        let [number, names] = FIRST_ADDRESS;
        // WHY: these are what it was, a, b, the name of the file, how long that is, and the line.
        a.page_and_place(names, NUMBER_FOR_THE_TABLE_OF_CHECKS, CHECKS);
        a.add_moved_up(8, number, names, number, 4);
        a.page_and_place(names, NUMBER_FOR_THE_TABLE_OF_CHECKS, NAMES_OF_FILES);
        for (r, off) in [(0, 0), (3, 4), (4, 8), (5, 12)] {
            a.memory(true, Kind::Int, 4, r, M::At(number, off));
        }
        a.add(8, false, 3, 3, names);
        for (r, n) in [(1, A), (2, B)] {
            if with_two_numbers { a.mov(8, r, n) } else { a.set(r, 0) }
        }
        a.to_near(true, check);
        a.ends_here();
    }
    let (bytes, needs) = a.finish();
    Ends { bytes, needs, start: 0, fail: ends[0], fail_index: ends[1] }
}
pub const SIZE_OF_A_WAY_OUT: u64 = 12;
// WHY: what the libraries of the system have can be anywhere, so the system writes into a table where, and this jumps there.
pub fn way_out(at: u64, its_place_in_the_table: u64) -> Vec<u8> {
    let mut a = Asm::default();
    a.i(0x90000000 | C);
    a.two(0xf9400000, C, C);
    a.i(0xd61f0000 | C << 5);
    a.code[0] |= pages_between(at, its_place_in_the_table);
    a.code[1] |= (its_place_in_the_table as u32 & 4095) / 8 * 1024;
    a.finish().0
}
fn pages_between(from: u64, to: u64) -> Bits {
    let by = (to >> 12) as i64 - (from >> 12) as i64;
    assert!((-(1 << 20)..1 << 20).contains(&by), "the program is too large to reach all of it");
    (by as u32 & 3) << 29 | (by >> 2) as u32 % (1 << 19) << 5
}
fn change(code: &mut [u8], at: u64, bits: Bits) {
    let at = at as usize;
    let had = u32::from_le_bytes([code[at], code[at + 1], code[at + 2], code[at + 3]]);
    code[at..at + 4].copy_from_slice(&(had | bits).to_le_bytes());
}
pub fn put_jump(code: &mut [u8], at: u64, to: u64) {
    let by = (to as i64 - at as i64) / 4;
    assert!((-(1 << 25)..1 << 25).contains(&by), "the program is too large to jump through all of it");
    change(code, at, by as u32 & 0x3ff_ffff);
}
pub fn put_page_and_place(code: &mut [u8], at: u64, to: u64) {
    change(code, at, pages_between(at, to));
    change(code, at + 4, (to as u32 & 4095) << 10);
}
pub fn put_number(code: &mut [u8], at: u64, n: u32) {
    change(code, at, (n & 0xffff) << 5);
    change(code, at + 4, (n >> 16) << 5);
}
