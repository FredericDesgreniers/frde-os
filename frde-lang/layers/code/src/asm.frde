use frde_base::Set;
use frde_ir::{Cc, Gid};

pub type R = u8;
pub const RAX: R = 0;
pub const RCX: R = 1;
pub const RDX: R = 2;
pub const RBX: R = 3;
pub const RSP: R = 4;
pub const RBP: R = 5;
pub const RSI: R = 6;
pub const RDI: R = 7;
// WHY: the registers for fractions have their numbers from here on, after the others.
pub const X: R = 16;

type BitsMovedUp = u8;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct M {
    pub base: Base,
    pub index: Option<(R, BitsMovedUp)>,
    pub off: i32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Base {
    R(R),
    ThingOfTheProgram(Gid),
    OwnFrame,
    AfterTheInstruction,
    None,
}
impl M {
    pub fn at(r: R, off: i32) -> M {
        M { base: Base::R(r), index: None, off }
    }
    pub fn frame(off: i32) -> M {
        M { base: Base::OwnFrame, index: None, off }
    }
    pub fn plus(self, n: i32) -> M {
        M { off: self.off + n, ..self }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Need {
    Near(Gid, i32, CountedFrom),
    NumberOfACheck(u32),
    WhereChecksFail { with_two_numbers: bool },
    MarkOfThisFunction,
    LineOfAPanic,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CountedFrom {
    BytesAfterThese(u8),
    Zero,
    // WHY: on ARM, 26 bits of a jump say how many instructions away it goes, and two instructions together make any address: one the page, the other the place in it.
    JumpOnArm,
    PageAndPlaceOnArm,
}
impl CountedFrom {
    pub fn to_byte(self) -> u8 {
        match self {
            CountedFrom::BytesAfterThese(n) => n,
            CountedFrom::Zero => u8::MAX,
            CountedFrom::JumpOnArm => u8::MAX - 1,
            CountedFrom::PageAndPlaceOnArm => u8::MAX - 2,
        }
    }
    pub fn from_byte(n: u8) -> CountedFrom {
        match n {
            u8::MAX => CountedFrom::Zero,
            254 => CountedFrom::JumpOnArm,
            253 => CountedFrom::PageAndPlaceOnArm,
            n => CountedFrom::BytesAfterThese(n),
        }
    }
}
type PlaceOfTheDistance = u32;
type WhereItIsAskedFor = u32;
#[derive(Clone, Copy, Default, PartialEq)]
pub struct LastResult {
    pub code_ends_at: u32,
    pub size: u64,
    pub in_register: R,
}
#[derive(Clone, Copy, Default, PartialEq)]
pub struct LastComparison {
    pub code_ends_at: u32,
    pub of: (u32, u32),
    pub turned_around: bool,
}
#[derive(Default)]
pub struct Asm {
    pub addresses_fit_in_31_bits: bool,
    pub code: Vec<u8>,
    pub needs: Vec<(u32, Need)>,
    pub jumps: Vec<(PlaceOfTheDistance, u32)>,
    pub labels: Vec<u32>,
    pub tables: Vec<(WhereItIsAskedFor, Vec<u32>)>,
    pub flags_are_of: LastResult,
    pub nothing_was_carried: bool,
    pub flags_compare: LastComparison,
}
pub mod one_operand {
    pub const NOT: u8 = 2;
    pub const NEG: u8 = 3;
    pub const MUL: u8 = 4;
    pub const IMUL: u8 = 5;
    pub const DIV: u8 = 6;
    pub const IDIV: u8 = 7;
}
pub mod shifts {
    pub const AROUND_TO_THE_LEFT: u8 = 0;
    pub const LEFT: u8 = 4;
    pub const RIGHT_WITH_ZEROS: u8 = 5;
    pub const RIGHT_WITH_ITS_SIGN: u8 = 7;
}
pub mod fractions {
    pub const LOAD: u8 = 0x10;
    pub const STORE: u8 = 0x11;
    pub const SQRT: u8 = 0x51;
    pub const ADD: u8 = 0x58;
    pub const MUL: u8 = 0x59;
    pub const TO_THE_OTHER_SIZE: u8 = 0x5a;
    pub const SUB: u8 = 0x5c;
    pub const MIN: u8 = 0x5d;
    pub const DIV: u8 = 0x5e;
    pub const MAX: u8 = 0x5f;
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Alu {
    Add = 0,
    Or = 1,
    Adc = 2,
    Sbb = 3,
    And = 4,
    Sub = 5,
    Xor = 6,
    Cmp = 7,
}
pub const O: u8 = 0;
pub const NO: u8 = 1;
pub const B: u8 = 2;
pub const AE: u8 = 3;
pub const E: u8 = 4;
pub const NE: u8 = 5;
pub const S: u8 = 8;
pub const NS: u8 = 9;
pub const P: u8 = 10;
pub const NP: u8 = 11;
pub fn cond(c: Cc) -> u8 {
    match c {
        Cc::Eq => 4,
        Cc::Ne => 5,
        Cc::LtS => 12,
        Cc::GeS => 13,
        Cc::LeS => 14,
        Cc::GtS => 15,
        Cc::LtU => 2,
        Cc::GeU => 3,
        Cc::LeU => 6,
        Cc::GtU => 7,
    }
}

impl Asm {
    #[inline]
    pub fn b(&mut self, b: u8) {
        self.code.push(b)
    }
    pub fn d(&mut self, d: i32) {
        self.code.extend_from_slice(&d.to_le_bytes())
    }
    // WHY: this byte names the higher registers. Without it, some registers of one byte (`small`) are others.
    pub fn rex(&mut self, wide: bool, reg: R, index: R, base: R, small: bool) {
        let r = 0x40 | (wide as u8) << 3 | (reg >> 3 & 1) << 2 | (index >> 3 & 1) << 1 | (base >> 3 & 1);
        if r != 0x40 || small {
            self.b(r);
        }
    }
    pub fn rr(&mut self, pre: u8, wide: bool, op: &[u8], reg: R, rm: R, small: bool) {
        if pre != 0 {
            self.b(pre);
        }
        self.rex(wide, reg, 0, rm, small);
        self.code.extend_from_slice(op);
        self.b(0xc0 | (reg & 7) << 3 | rm & 7);
    }
    // WHY: an address that counts from the end of the instruction has to know how many bytes come `after` this.
    pub fn rm(&mut self, pre: u8, wide: bool, op: &[u8], reg: R, m: M, small: bool, after: u8) {
        if pre != 0 {
            self.b(pre);
        }
        let index = m.index.map_or(0, |i| i.0);
        let base = match m.base {
            Base::R(r) => r,
            _ => 0,
        };
        self.rex(wide, reg, index, base, small);
        self.code.extend_from_slice(op);
        let reg = (reg & 7) << 3;
        match m.base {
            Base::ThingOfTheProgram(g) if let Some((i, s)) = m.index => {
                assert!(self.addresses_fit_in_31_bits);
                self.b(reg | 4);
                self.b(s << 6 | (i & 7) << 3 | 5);
                self.needs.push((self.code.len() as u32, Need::Near(g, m.off, CountedFrom::Zero)));
                self.d(0);
            }
            Base::ThingOfTheProgram(g) => {
                self.b(reg | 5);
                self.needs.push((self.code.len() as u32, Need::Near(g, m.off, CountedFrom::BytesAfterThese(after))));
                self.d(0);
            }
            Base::AfterTheInstruction => {
                self.b(reg | 5);
                self.d(m.off);
            }
            Base::None => {
                let (i, s) = m.index.unwrap_or((4, 0));
                self.b(reg | 4);
                self.b(s << 6 | (i & 7) << 3 | 5);
                self.d(m.off);
            }
            _ => {
                let base = if m.base == Base::OwnFrame { RSP } else { base };
                let b = base & 7;
                let mode = if m.off == 0 && b != 5 { 0 } else if m.off as i8 as i32 == m.off { 0x40 } else { 0x80 };
                match m.index {
                    None if b != 4 => self.b(mode | reg | b),
                    i => {
                        let (i, s) = i.unwrap_or((4, 0));
                        self.b(mode | reg | 4);
                        self.b(s << 6 | (i & 7) << 3 | b);
                    }
                }
                match mode {
                    0 => {}
                    0x40 => self.b(m.off as u8),
                    _ => self.d(m.off),
                }
            }
        }
    }


    pub fn mov(&mut self, size: u64, to: R, from: R) {
        if to != from || size == 4 {
            self.rr(0, size == 8, &[0x89], from, to, false);
        }
    }
    pub fn set(&mut self, to: R, n: i64) {
        if n == 0 {
            self.rr(0, false, &[0x31], to, to, false);
        } else if n as u32 as i64 == n {
            self.rex(false, 0, 0, to, false);
            self.b(0xb8 | to & 7);
            self.d(n as i32);
        } else if n as i32 as i64 == n {
            self.rr(0, true, &[0xc7], 0, to, false);
            self.d(n as i32);
        } else {
            self.rex(true, 0, 0, to, false);
            self.b(0xb8 | to & 7);
            self.code.extend_from_slice(&n.to_le_bytes());
        }
    }
    pub fn set_without_changing_flags(&mut self, to: R, n: i64) {
        if n == 0 {
            self.rex(false, 0, 0, to, false);
            self.b(0xb8 | to & 7);
            self.d(0);
        } else {
            self.set(to, n)
        }
    }
    pub fn lea(&mut self, to: R, m: M) {
        self.rm(0, true, &[0x8d], to, m, false, 0);
    }
    pub fn load_with_zeros_above(&mut self, size: u64, to: R, m: M) {
        match size {
            1 => self.rm(0, false, &[0x0f, 0xb6], to, m, false, 0),
            2 => self.rm(0, false, &[0x0f, 0xb7], to, m, false, 0),
            _ => self.rm(0, size == 8, &[0x8b], to, m, false, 0),
        }
    }
    pub fn store(&mut self, size: u64, m: M, from: R) {
        match size {
            1 => self.rm(0, false, &[0x88], from, m, from >= 4, 0),
            2 => self.rm(0x66, false, &[0x89], from, m, false, 0),
            _ => self.rm(0, size == 8, &[0x89], from, m, false, 0),
        }
    }
    pub fn store_int(&mut self, size: u64, m: M, n: i32) {
        match size {
            1 => {
                self.rm(0, false, &[0xc6], 0, m, false, 1);
                self.b(n as u8);
            }
            2 => {
                self.rm(0x66, false, &[0xc7], 0, m, false, 2);
                self.code.extend_from_slice(&(n as i16).to_le_bytes());
            }
            _ => {
                self.rm(0, size == 8, &[0xc7], 0, m, false, 4);
                self.d(n);
            }
        }
    }
    pub fn alu(&mut self, a: Alu, size: u64, to: R, from: R) {
        let op = (a as u8) << 3;
        match size {
            1 => self.rr(0, false, &[op], from, to, from >= 4 || to >= 4),
            2 => self.rr(0x66, false, &[op | 1], from, to, false),
            _ => self.rr(0, size == 8, &[op | 1], from, to, false),
        }
        self.told(a, size, to);
    }
    fn told(&mut self, a: Alu, size: u64, r: R) {
        self.flags_are_of = if a == Alu::Cmp { LastResult::default() } else { LastResult { code_ends_at: self.code.len() as u32, size, in_register: r } };
        self.nothing_was_carried = matches!(a, Alu::And | Alu::Or | Alu::Xor);
    }
    pub fn alu_mem(&mut self, a: Alu, size: u64, to: R, m: M) {
        let op = (a as u8) << 3 | 2;
        match size {
            1 => self.rm(0, false, &[op], to, m, to >= 4, 0),
            2 => self.rm(0x66, false, &[op | 1], to, m, false, 0),
            _ => self.rm(0, size == 8, &[op | 1], to, m, false, 0),
        }
        self.told(a, size, to);
    }
    pub fn alu_int(&mut self, a: Alu, size: u64, to: R, n: i32) {
        if size == 1 {
            self.rr(0, false, &[0x80], a as u8, to, to >= 4);
            self.b(n as u8);
        } else if n as i8 as i32 == n {
            self.rr(if size == 2 { 0x66 } else { 0 }, size == 8, &[0x83], a as u8, to, false);
            self.b(n as u8);
        } else if size == 2 {
            self.rr(0x66, false, &[0x81], a as u8, to, false);
            self.code.extend_from_slice(&(n as i16).to_le_bytes());
        } else {
            self.rr(0, size == 8, &[0x81], a as u8, to, false);
            self.d(n);
        }
        self.told(a, size, to);
    }
    pub fn alu_mem_int(&mut self, a: Alu, size: u64, m: M, n: i32) {
        if size == 1 {
            self.rm(0, false, &[0x80], a as u8, m, false, 1);
            self.b(n as u8);
        } else if n as i8 as i32 == n {
            self.rm(if size == 2 { 0x66 } else { 0 }, size == 8, &[0x83], a as u8, m, false, 1);
            self.b(n as u8);
        } else if size == 2 {
            self.rm(0x66, false, &[0x81], a as u8, m, false, 2);
            self.code.extend_from_slice(&(n as i16).to_le_bytes());
        } else {
            self.rm(0, size == 8, &[0x81], a as u8, m, false, 4);
            self.d(n);
        }
    }
    pub fn alu_to_mem(&mut self, a: Alu, size: u64, m: M, from: R) {
        let op = (a as u8) << 3;
        match size {
            1 => self.rm(0, false, &[op], from, m, from >= 4, 0),
            2 => self.rm(0x66, false, &[op | 1], from, m, false, 0),
            _ => self.rm(0, size == 8, &[op | 1], from, m, false, 0),
        }
    }
    pub fn test(&mut self, size: u64, a: R, b: R) {
        match size {
            1 => self.rr(0, false, &[0x84], b, a, a >= 4 || b >= 4),
            2 => self.rr(0x66, false, &[0x85], b, a, false),
            _ => self.rr(0, size == 8, &[0x85], b, a, false),
        }
    }
    pub fn test_int(&mut self, size: u64, a: R, n: i32) {
        match size {
            1 => {
                self.rr(0, false, &[0xf6], 0, a, a >= 4);
                self.b(n as u8);
            }
            2 => {
                self.rr(0, false, &[0xf7], 0, a, false);
                self.d(n as u16 as i32);
            }
            _ => {
                self.rr(0, size == 8 && n < 0, &[0xf7], 0, a, false);
                self.d(n);
            }
        }
    }
    pub fn mul(&mut self, size: u64, to: R, from: R) {
        self.rr(if size == 2 { 0x66 } else { 0 }, size == 8, &[0x0f, 0xaf], to, from, false);
    }
    pub fn mul_mem(&mut self, size: u64, to: R, m: M) {
        self.rm(if size == 2 { 0x66 } else { 0 }, size == 8, &[0x0f, 0xaf], to, m, false, 0);
    }
    pub fn mul_int(&mut self, size: u64, to: R, from: R, n: i32) {
        if n as i8 as i32 == n {
            self.rr(0, size == 8, &[0x6b], to, from, false);
            self.b(n as u8);
        } else {
            self.rr(0, size == 8, &[0x69], to, from, false);
            self.d(n);
        }
    }
    pub fn with_one_operand(&mut self, n: u8, size: u64, r: R) {
        match size {
            1 => self.rr(0, false, &[0xf6], n, r, r >= 4),
            2 => self.rr(0x66, false, &[0xf7], n, r, false),
            _ => self.rr(0, size == 8, &[0xf7], n, r, false),
        }
    }
    pub fn shift(&mut self, n: u8, size: u64, r: R) {
        self.shift_as(0xd3, n, size, r);
    }
    pub fn shift_int(&mut self, n: u8, size: u64, r: R, by: u8) {
        if by == 1 {
            self.shift_as(0xd1, n, size, r);
        } else {
            self.shift_as(0xc1, n, size, r);
            self.b(by);
        }
    }
    fn shift_as(&mut self, op: u8, n: u8, size: u64, r: R) {
        match size {
            1 => self.rr(0, false, &[op - 1], n, r, r >= 4),
            2 => self.rr(0x66, false, &[op], n, r, false),
            _ => self.rr(0, size == 8, &[op], n, r, false),
        }
    }
    pub fn extend(&mut self, signed: bool, from: u64, to: u64, d: R, s: R) {
        match (from, signed) {
            (1, false) => self.rr(0, false, &[0x0f, 0xb6], d, s, s >= 4),
            (2, false) => self.rr(0, false, &[0x0f, 0xb7], d, s, false),
            (4, false) => self.rr(0, false, &[0x89], s, d, false),
            (1, _) => self.rr(0, to == 8, &[0x0f, 0xbe], d, s, s >= 4),
            (2, _) => self.rr(0, to == 8, &[0x0f, 0xbf], d, s, false),
            _ => self.rr(0, true, &[0x63], d, s, false),
        }
    }
    pub fn extend_mem(&mut self, signed: bool, from: u64, to: u64, d: R, m: M) {
        match (from, signed) {
            (_, false) => self.load_with_zeros_above(from, d, m),
            (1, _) => self.rm(0, to == 8, &[0x0f, 0xbe], d, m, false, 0),
            (2, _) => self.rm(0, to == 8, &[0x0f, 0xbf], d, m, false, 0),
            _ => self.rm(0, true, &[0x63], d, m, false, 0),
        }
    }
    pub fn setcc(&mut self, c: u8, r: R) {
        self.rr(0, false, &[0x0f, 0x90 | c], 0, r, r >= 4);
    }
    pub fn cmov(&mut self, c: u8, size: u64, to: R, from: R) {
        self.rr(0, size == 8, &[0x0f, 0x40 | c], to, from, false);
    }
    pub fn push(&mut self, r: R) {
        self.rex(false, 0, 0, r, false);
        self.b(0x50 | r & 7);
    }
    pub fn pop(&mut self, r: R) {
        self.rex(false, 0, 0, r, false);
        self.b(0x58 | r & 7);
    }


    pub fn movf(&mut self, to: R, from: R) {
        if to != from {
            self.rr(0, false, &[0x0f, 0x28], to - X, from - X, false);
        }
    }
    pub fn fractions(&mut self, op: u8, size: u64, to: R, from: R) {
        self.rr(if size == 8 { 0xf2 } else { 0xf3 }, false, &[0x0f, op], to - X, from - X, false);
    }
    // WHY: the instructions for 16 bytes at once that this is asked for (`fractions::LOAD` and `STORE`) take any address, and most others only a multiple of 16.
    pub fn fractions_mem(&mut self, op: u8, size: u64, to: R, m: M) {
        self.rm(match size { 16 => 0, 8 => 0xf2, _ => 0xf3 }, false, &[0x0f, op], to - X, m, false, 0);
    }
    pub fn ucomis(&mut self, size: u64, a: R, b: R) {
        self.rr(if size == 8 { 0x66 } else { 0 }, false, &[0x0f, 0x2e], a - X, b - X, false);
    }
    pub fn ucomis_mem(&mut self, size: u64, a: R, m: M) {
        self.rm(if size == 8 { 0x66 } else { 0 }, false, &[0x0f, 0x2e], a - X, m, false, 0);
    }
    pub fn load16(&mut self, to: R, m: M) {
        self.rm(0, false, &[0x0f, 0x10], to - X, m, false, 0);
    }
    pub fn store16(&mut self, m: M, from: R) {
        self.rm(0, false, &[0x0f, 0x11], from - X, m, false, 0);
    }
    pub fn zerof(&mut self, r: R) {
        self.rr(0, false, &[0x0f, 0x57], r - X, r - X, false);
    }
    pub fn to_float(&mut self, size: u64, to: R, from: R) {
        // WHY: the processor would wait for the old value otherwise.
        self.zerof(to);
        self.rr(if size == 8 { 0xf2 } else { 0xf3 }, true, &[0x0f, 0x2a], to - X, from, false);
    }
    pub fn to_int(&mut self, size: u64, to: R, from: R, wide: bool) {
        self.rr(if size == 8 { 0xf2 } else { 0xf3 }, wide, &[0x0f, 0x2c], to, from - X, false);
    }
    pub fn bits(&mut self, size: u64, to: R, from: R) {
        if to >= X {
            self.rr(0x66, size == 8, &[0x0f, 0x6e], to - X, from, false);
        } else {
            self.rr(0x66, size == 8, &[0x0f, 0x7e], from - X, to, false);
        }
    }


    pub fn label(&mut self, l: u32) {
        self.labels[l as usize] = self.code.len() as u32;
        self.flags_are_of = LastResult::default();
        self.flags_compare = LastComparison::default();
    }
    pub fn new_label(&mut self) -> u32 {
        self.labels.push(0);
        self.labels.len() as u32 - 1
    }
    pub fn jmp(&mut self, l: u32) {
        self.b(0xe9);
        self.jumps.push((self.code.len() as u32, l));
        self.d(0);
    }
    pub fn jcc(&mut self, c: u8, l: u32) {
        self.b(0x0f);
        self.b(0x80 | c);
        self.jumps.push((self.code.len() as u32, l));
        self.d(0);
    }
    // WHY: whoever asks for this has made sure that `n` isn't more than there are.
    pub fn jump_by_table(&mut self, n: R, s: R, to: Vec<u32>) {
        if self.addresses_fit_in_31_bits {
            self.rm(0, false, &[0xff], 4, M { base: Base::None, index: Some((n, 3)), off: 0 }, false, 0);
            self.tables.push((self.code.len() as u32 - 4, to));
            return;
        }
        self.lea(s, M { base: Base::AfterTheInstruction, index: None, off: 0 });
        self.tables.push((self.code.len() as u32 - 4, to));
        const MOVSXD: u8 = 0x63;
        self.rm(0, true, &[MOVSXD], n, M { base: Base::R(s), index: Some((n, 2)), off: 0 }, false, 0);
        self.alu(Alu::Add, 8, n, s);
        self.rr(0, false, &[0xff], 4, n, false);
    }
    pub fn go_on_in(&mut self, g: Gid) {
        self.b(0xe9);
        self.needs.push((self.code.len() as u32, Need::Near(g, 0, CountedFrom::BytesAfterThese(0))));
        self.d(0);
    }
    pub fn call(&mut self, g: Gid) {
        self.b(0xe8);
        self.needs.push((self.code.len() as u32, Need::Near(g, 0, CountedFrom::BytesAfterThese(0))));
        self.d(0);
    }
    fn turn_around_what_jumps_over_a_jump(&mut self, code: &mut [u8]) {
        let mut landed_on: Option<Set<u32>> = None;
        for i in 1..self.jumps.len() {
            let ((at, over), (next, to)) = (self.jumps[i - 1], self.jumps[i]);
            let (first, second) = (code[at as usize - 1], code[next as usize - 1]);
            if first == 0xe9 || second != 0xe9 || next != at + 5 || self.labels[over as usize] != next + 4 {
                continue;
            }
            if !landed_on.get_or_insert_with(|| self.labels.iter().copied().collect()).contains(&(at + 4)) {
                code[at as usize - 1] ^= 1;
                self.jumps[i - 1].1 = to;
                self.jumps[i].1 = over;
            }
        }
    }
    pub fn finish_with_the_shortest_jumps(&mut self, me: Gid) {
        let n = self.jumps.len();
        let mut old = std::mem::take(&mut self.code);
        self.turn_around_what_jumps_over_a_jump(&mut old);
        // WHY: a jump gets shorter by 3 bytes, or by 4 if it's conditional. One to what follows anyway goes, with all of its 5.
        let start = |j: u32| if old[j as usize - 1] == 0xe9 { j - 1 } else { j - 2 };
        let mut shorter_by = vec![0u32; n];
        let mut cut = vec![0u32; n + 1];
        let index = |jumps: &[(u32, u32)], at: u32| jumps.partition_point(|j| j.0 < at);
        let ends: Vec<usize> = self.jumps.iter().map(|j| index(&self.jumps, self.labels[j.1 as usize])).collect();
        loop {
            let mut more = false;
            for i in 0..n {
                cut[i + 1] = cut[i] + shorter_by[i];
            }
            for i in 0..n {
                let (at, l) = self.jumps[i];
                let plain = old[at as usize - 1] == 0xe9;
                if shorter_by[i] > 0 && (shorter_by[i] == 5 || !plain) {
                    continue;
                }
                let from = (at + 4 - cut[i + 1]) as i64;
                let to = (self.labels[l as usize] - cut[ends[i]]) as i64;
                // WHY: a short jump reaches 127 bytes. Some are left, because the jump itself loses some too.
                let new = if plain && to == from {
                    5
                } else if (-120..=120).contains(&(to - from)) {
                    if plain { 3 } else { 4 }
                } else {
                    0
                };
                if new > shorter_by[i] {
                    shorter_by[i] = new;
                    more = true;
                }
            }
            if !more {
                break;
            }
        }
        let place = |at: u32, jumps: &[(u32, u32)]| at - cut[index(jumps, at)];
        let mut code = Vec::with_capacity(old.len());
        let mut done = 0;
        for i in 0..n {
            let (at, l) = self.jumps[i];
            let s = start(at);
            code.extend_from_slice(&old[done as usize..s as usize]);
            done = at + 4;
            let to = place(self.labels[l as usize], &self.jumps) as i64;
            let plain = old[at as usize - 1] == 0xe9;
            if shorter_by[i] == 5 {
            } else if shorter_by[i] > 0 {
                code.push(if plain { 0xeb } else { old[at as usize - 1] & 0xf | 0x70 });
                code.push((to - code.len() as i64 - 1) as i8 as u8);
            } else {
                code.extend_from_slice(&old[s as usize..at as usize]);
                code.extend_from_slice(&((to - code.len() as i64 - 4) as i32).to_le_bytes());
            }
        }
        code.extend_from_slice(&old[done as usize..]);
        for i in 0..self.needs.len() {
            self.needs[i].0 = place(self.needs[i].0, &self.jumps);
        }
        for i in 0..self.labels.len() {
            self.labels[i] = place(self.labels[i], &self.jumps);
        }
        // WHY: where addresses can be longer, a table says how far each block is from its own start.
        for (at, to) in std::mem::take(&mut self.tables) {
            let at = place(at, &self.jumps) as usize;
            if self.addresses_fit_in_31_bits {
                code.resize(code.len().next_multiple_of(8), 0xcc);
                self.needs.push((at as u32, Need::Near(me, code.len() as i32, CountedFrom::Zero)));
                for b in to {
                    self.needs.push((code.len() as u32, Need::Near(me, self.labels[b as usize] as i32, CountedFrom::Zero)));
                    code.extend_from_slice(&[0; 8]);
                }
                continue;
            }
            code.resize(code.len().next_multiple_of(4), 0xcc);
            let start = code.len() as i32;
            code[at..at + 4].copy_from_slice(&(start - at as i32 - 4).to_le_bytes());
            for b in to {
                code.extend_from_slice(&(self.labels[b as usize] as i32 - start).to_le_bytes());
            }
        }
        self.jumps.clear();
        self.code = code;
    }
}
