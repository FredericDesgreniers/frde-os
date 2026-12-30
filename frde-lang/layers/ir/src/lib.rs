//! Code for a machine that isn't chosen yet. Every value is made once and fits in a register;
//! where paths meet, a block has parameters. What doesn't fit is in a slot of the stack.
//!
//! Owns: the form of this code, its text, how it's kept as bytes, what each step means when all that goes into it is known, and what is wrong in a function.
//! Never: knows a type of the language, or where a function came from. It has names for what only one kind of machine can do (`X86`), but no meaning for them.
//! Instead: `lower` makes it, `fast` changes it, and what comes after that turns it into instructions.
//! Distrusts: whoever made or changed a function: `sound` looks it over. And bytes, which can be anything: `read` makes a function of them or nothing.
mod bytes;
mod eval;
mod graph;
mod simple;
mod wrong;
use frde_base::*;
pub use {bytes::*, eval::*, graph::*, simple::*, wrong::*};


pub type V = u32;
pub type B = u32;
/// Something with an address that is known when the program starts.
pub type Gid = u32;
pub const NONE: V = u32::MAX;
/// What people call something with an address. Whoever hands out the numbers knows.
pub static NAMES: std::sync::OnceLock<fn(Gid) -> String> = std::sync::OnceLock::new();
pub fn called(g: Gid) -> String {
    NAMES.get().map_or(format!("{g}"), |f| f(g))
}

/// What a register holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum T {
    I8,
    I16,
    I32,
    I64,
    F32,
    F64,
    /// Four numbers of 32 bits, each worked with on its own. Only `lanes` in `fast` makes these, at the very end.
    Four,
    /// Nothing at all.
    No,
}
impl T {
    pub fn size(self) -> u64 {
        match self {
            T::I8 => 1,
            T::I16 => 2,
            T::I32 | T::F32 => 4,
            T::I64 | T::F64 => 8,
            T::Four => 16,
            T::No => 0,
        }
    }
    pub fn int(size: u64) -> T {
        match size {
            1 => T::I8,
            2 => T::I16,
            4 => T::I32,
            8 => T::I64,
            _ => T::No,
        }
    }
    /// Whether it's in one of the registers for fractions.
    pub fn is_float(self) -> bool {
        matches!(self, T::F32 | T::F64 | T::Four)
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Abi {
    Own,
    C,
    Efi,
    Interrupt,
}
/// What a function does with the memory that it's given, as far as that matters to whoever calls it.
#[derive(Clone, Copy, Debug)]
pub struct Does {
    /// The arguments that are still known somewhere when it's done, one bit for each.
    pub keeps: u64,
    /// Those behind which it writes.
    pub changes: u64,
    /// It writes elsewhere too.
    pub wild: bool,
    /// It's hardly ever called, says whoever wrote it.
    pub rare: bool,
}
impl Does {
    pub const ALL: Does = Does { keeps: !0, changes: !0, wild: true, rare: false };
}
/// Bytes with addresses in them.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Blob {
    pub bytes: Vec<u8>,
    /// Where, which, and how far into it.
    pub links: Vec<(u32, Gid, i64)>,
    pub align: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Bin {
    Add, Sub, Mul, DivS, DivU, RemS, RemU, And, Or, Xor, Shl, ShrS, ShrU, Rol, HighU, HighS,
    /// Of fractions: the first if it's the smaller or the larger one, and in all other cases the second.
    Min, Max,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Un {
    Neg, Not, Leading, Trailing, Ones, Swap, Sqrt, Round(u8),
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Conv {
    /// To a larger one, with zeros or with its sign.
    Zero, Sign, Cut,
    /// Between numbers with a sign and fractions.
    ToF, ToI, FtoF,
    /// The same bits as something else.
    Bits,
    /// The same number four times.
    All,
}
/// The ones with a sign are also for fractions.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Cc {
    Eq, Ne, LtS, LeS, GtS, GeS, LtU, LeU, GtU, GeU,
}
impl Cc {
    pub fn not(self) -> Cc {
        use Cc::*;
        match self {
            Eq => Ne, Ne => Eq, LtS => GeS, LeS => GtS, GtS => LeS, GeS => LtS, LtU => GeU, LeU => GtU, GtU => LeU, GeU => LtU,
        }
    }
    pub fn swap(self) -> Cc {
        use Cc::*;
        match self {
            Eq => Eq, Ne => Ne, LtS => GtS, LeS => GeS, GtS => LtS, GeS => LeS, LtU => GtU, LeU => GeU, GtU => LtU, GeU => LeU,
        }
    }
    pub fn of(self, a: i64, b: i64, t: T) -> bool {
        use Cc::*;
        let (x, y) = (cut(a, t), cut(b, t));
        let (a, b) = (sign(a, t), sign(b, t));
        match self {
            Eq => a == b, Ne => a != b, LtS => a < b, LeS => a <= b, GtS => a > b, GeS => a >= b, LtU => x < y, LeU => x <= y, GtU => x > y, GeU => x >= y,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum At {
    Load, Store, Swap, Add, Cas,
}
/// What only this processor has, with what goes in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum X86 {
    Trap, Pause, Rdtsc, In(T), Out(T), Cli, Sti, Hlt, StiHlt, Flags, ReadCr(u8), WriteCr(u8), Rdmsr, Wrmsr, Lgdt, Lidt, Ltr, Invlpg, Wbinvd, Cpuid, Rdrand, Enter, Switch, Outer, Syscall, Clone, Fs, RepMovs, RepStos,
    /// Which of 16 bytes here and there are the same, a bit for each.
    Same,
    /// Whether 64 bytes are the same.
    Same64,
    /// Whether the highest bit is set in any of 64 bytes.
    High,
    /// More memory, on a web page: so many pieces of 64 kB. It says how many there were, or -1.
    Grow,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Op {
    /// These four have no place in a block: they are the same everywhere.
    Int(i64),
    Undef,
    Global(Gid, i32),
    Slot(u32, i32),
    /// Of the block that it's in, at this place.
    Param(u32),
    Bin(Bin, V, V),
    Un(Un, V),
    Conv(Conv, V),
    Cmp(Cc, V, V),
    Select(V, V, V),
    /// Stops the program if the result doesn't fit.
    Over(Bin, bool, V, V, Span),
    /// Whether it wouldn't fit.
    Spills(Bin, bool, V, V),
    /// Stops the program if this is so. The number says what is wrong.
    Check(V, u8, Span),
    /// Stops unless the first is less than the second.
    Bound(V, V, Span),
    Load(V, i32),
    Store(V, i32, V),
    /// The same, but every one of them has to happen, just once.
    Look(V),
    Put(V, V),
    /// To, from, how many bytes. They are apart, or the same.
    Copy(V, V, u32),
    /// To, from, how many bytes. They can overlap.
    Move(V, V, V),
    Fill(V, V, V),
    Compare(V, V, V),
    Atomic(At, V, V, V),
    Fence,
    Call(u32),
    /// The second result of a call.
    Second(V),
    Special(X86, u32),
    /// The same value, but nothing is known of it.
    Hide(V),
    /// What was in this slot isn't needed any more.
    Done(u32),
    /// This number goes where that is said of it. Nothing happens here when the program runs.
    Note(Of, V),
    Gone,
}
/// The number of a check that isn't one: it can't fail, which is there to be known.
pub const SURE: u8 = 255;
#[derive(Clone, Copy, Debug)]
pub struct Ins {
    pub op: Op,
    pub t: T,
    /// What else is known of the number.
    pub of: Of,
}
/// A name for something that is said of a number from elsewhere, such as in which field it was. Whoever hands them
/// out knows what it means. 0 says nothing. It's this small so that a step takes no more room with it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Of([u8; 3]);
impl Of {
    pub const NO: Of = Of([0; 3]);
    pub fn new(n: u32) -> Of {
        let [a, b, c, d] = n.to_le_bytes();
        assert!(d == 0, "more than 16 million things are said of numbers");
        Of([a, b, c])
    }
    pub fn n(self) -> u32 {
        let [a, b, c] = self.0;
        u32::from_le_bytes([a, b, c, 0])
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Callee {
    Global(Gid),
    Ptr(V),
}
#[derive(Clone, Debug)]
pub struct Call {
    pub to: Callee,
    pub args: Vec<V>,
    pub rets: (T, T),
    pub abi: Abi,
    /// It doesn't come back.
    pub never: bool,
    pub does: Does,
    pub at: Span,
}
#[derive(Clone, Debug)]
pub struct To {
    pub b: B,
    pub args: Vec<V>,
}
impl To {
    pub fn new(b: B) -> To {
        To { b, args: vec![] }
    }
}
#[derive(Clone, Debug)]
pub enum End {
    Goto(To),
    If(V, To, To),
    Switch(V, Vec<(i64, To)>, To),
    Return(Vec<V>),
    Never,
}
impl End {
    pub fn targets(&self) -> impl Iterator<Item = &To> {
        let (a, b, l): (Option<&To>, Option<&To>, &[(i64, To)]) = match self {
            End::Goto(a) => (Some(a), None, &[]),
            End::If(_, a, b) => (Some(a), Some(b), &[]),
            End::Switch(_, l, d) => (None, Some(d), l),
            _ => (None, None, &[]),
        };
        a.into_iter().chain(l.iter().map(|x| &x.1)).chain(b)
    }
    pub fn targets_mut(&mut self) -> impl Iterator<Item = &mut To> {
        let (a, b, l): (Option<&mut To>, Option<&mut To>, &mut [(i64, To)]) = match self {
            End::Goto(a) => (Some(a), None, &mut []),
            End::If(_, a, b) => (Some(a), Some(b), &mut []),
            End::Switch(_, l, d) => (None, Some(d), l),
            _ => (None, None, &mut []),
        };
        a.into_iter().chain(l.iter_mut().map(|x| &mut x.1)).chain(b)
    }
    pub fn uses(&self, f: &mut dyn FnMut(V)) {
        match self {
            End::If(v, ..) | End::Switch(v, ..) => f(*v),
            End::Return(l) => l.iter().for_each(|v| f(*v)),
            _ => {}
        }
        for t in self.targets() {
            t.args.iter().for_each(|v| f(*v));
        }
    }
    pub fn change(&mut self, f: &mut dyn FnMut(&mut V)) {
        match self {
            End::If(v, ..) | End::Switch(v, ..) => f(v),
            End::Return(l) => l.iter_mut().for_each(|v| f(v)),
            _ => {}
        }
        for t in self.targets_mut() {
            t.args.iter_mut().for_each(|v| f(v));
        }
    }
}
#[derive(Clone, Debug)]
pub struct Block {
    pub params: Vec<V>,
    pub all: Vec<V>,
    pub end: End,
    /// It ends in a panic, so it matters little how fast it is.
    pub cold: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Inline {
    May,
    Want,
    /// However long it is: the parts of a function with a contract, each of which is there for one place.
    Always,
    Never,
}
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub size: u32,
    pub align: u32,
    /// Which bytes can mean something, if it isn't larger than there are bits here.
    pub used: u128,
}
#[derive(Clone, Debug)]
pub struct Func {
    pub all: Vec<Ins>,
    pub blocks: Vec<Block>,
    pub calls: Vec<Call>,
    /// What goes into the special instructions.
    pub lists: Vec<Vec<V>>,
    pub slots: Vec<Slot>,
    pub rets: (T, T),
    pub abi: Abi,
    pub inline: Inline,
    pub never: bool,
    /// It has a contract or has to be proven, so more is done to know more.
    pub careful: bool,
    /// The processor pushes a number before it calls this.
    pub numbered: bool,
    /// The parameters that are addresses, one bit for each. Behind some of them nobody else reads or writes
    /// meanwhile, and behind others nobody writes at all.
    pub points: u64,
    pub only: u64,
    pub fixed: u64,
    pub does: Does,
    /// Constants that are there already.
    pub known: Map<(T, i64), V>,
}

pub fn cut(v: i64, t: T) -> u64 {
    match t.size() {
        1 => v as u8 as u64,
        2 => v as u16 as u64,
        4 => v as u32 as u64,
        _ => v as u64,
    }
}
pub fn sign(v: i64, t: T) -> i64 {
    match t.size() {
        1 => v as i8 as i64,
        2 => v as i16 as i64,
        4 => v as i32 as i64,
        _ => v,
    }
}
impl Op {
    pub fn floats(&self) -> bool {
        matches!(self, Op::Int(_) | Op::Undef | Op::Global(..) | Op::Slot(..))
    }
    /// Nothing changes if it isn't there when nobody uses it.
    pub fn pure(&self) -> bool {
        matches!(self, Op::Int(_) | Op::Undef | Op::Global(..) | Op::Slot(..) | Op::Bin(..) | Op::Un(..) | Op::Conv(..) | Op::Cmp(..) | Op::Select(..) | Op::Spills(..) | Op::Load(..) | Op::Compare(..) | Op::Second(_) | Op::Gone)
    }
}
impl Func {
    pub fn new() -> Func {
        Func { all: vec![], blocks: vec![], calls: vec![], lists: vec![], slots: vec![], rets: (T::No, T::No), abi: Abi::Own, inline: Inline::May, never: false, careful: false, numbered: false, points: 0, only: 0, fixed: 0, does: Does::ALL, known: Map::default() }
    }
    pub fn t(&self, v: V) -> T {
        self.all[v as usize].t
    }
    pub fn op(&self, v: V) -> Op {
        self.all[v as usize].op
    }
    pub fn int(&mut self, t: T, n: i64) -> V {
        let n = sign(n, t);
        if let Some(v) = self.known.get(&(t, n)) {
            return *v;
        }
        let v = self.add(Op::Int(n), t);
        self.known.insert((t, n), v);
        v
    }
    pub fn add(&mut self, op: Op, t: T) -> V {
        self.all.push(Ins { op, t, of: Of::NO });
        self.all.len() as V - 1
    }
    pub fn as_int(&self, v: V) -> Option<i64> {
        match self.op(v) {
            Op::Int(n) => Some(n),
            _ => None,
        }
    }
    pub fn slot(&mut self, size: u64, align: u64) -> u32 {
        self.slots.push(Slot { size: size as u32, align: align.max(1) as u32, used: !0 });
        self.slots.len() as u32 - 1
    }
    pub fn uses(&self, v: V, f: &mut dyn FnMut(V)) {
        match self.all[v as usize].op {
            Op::Int(_) | Op::Undef | Op::Global(..) | Op::Slot(..) | Op::Param(_) | Op::Fence | Op::Done(_) | Op::Gone => {}
            Op::Bin(_, a, b) | Op::Cmp(_, a, b) | Op::Over(_, _, a, b, _) | Op::Spills(_, _, a, b) | Op::Bound(a, b, _) | Op::Store(a, _, b) | Op::Put(a, b) | Op::Copy(a, b, _) => {
                f(a);
                f(b)
            }
            Op::Un(_, a) | Op::Conv(_, a) | Op::Check(a, ..) | Op::Load(a, _) | Op::Look(a) | Op::Second(a) | Op::Hide(a) | Op::Note(_, a) => f(a),
            Op::Select(a, b, c) | Op::Move(a, b, c) | Op::Fill(a, b, c) | Op::Compare(a, b, c) => {
                f(a);
                f(b);
                f(c)
            }
            Op::Atomic(_, a, b, c) => [a, b, c].into_iter().filter(|v| *v != NONE).for_each(f),
            Op::Call(c) => {
                let c = &self.calls[c as usize];
                if let Callee::Ptr(p) = c.to {
                    f(p)
                }
                c.args.iter().for_each(|v| f(*v))
            }
            Op::Special(_, l) => self.lists[l as usize].iter().for_each(|v| f(*v)),
        }
    }
    pub fn change(&mut self, v: V, f: &mut dyn FnMut(&mut V)) {
        each_use(&mut self.all[v as usize].op, &mut self.calls, &mut self.lists, f)
    }
    /// Its lists have no more room than they need, for one that others wait for.
    pub fn trim(&mut self) {
        self.all.shrink_to_fit();
        self.calls.shrink_to_fit();
        self.slots.shrink_to_fit();
        self.blocks.shrink_to_fit();
        for b in &mut self.blocks {
            b.params.shrink_to_fit();
            b.all.shrink_to_fit();
        }
    }
    /// Leaves out what nothing leads to any more, and gives new numbers to the rest.
    pub fn compact(&mut self) {
        let order = self.order();
        let mut new = vec![NONE; self.all.len()];
        let mut all = Vec::new();
        let mut blocks = Vec::with_capacity(order.len());
        let mut at = vec![0; self.blocks.len()];
        for (i, b) in order.iter().enumerate() {
            at[*b as usize] = i as B;
            let b = std::mem::replace(&mut self.blocks[*b as usize], Block { params: vec![], all: vec![], end: End::Never, cold: false });
            blocks.push(b);
        }
        for b in &mut blocks {
            for v in b.params.iter_mut().chain(&mut b.all) {
                new[*v as usize] = all.len() as V;
                all.push(self.all[*v as usize]);
                *v = all.len() as V - 1;
            }
        }
        let placed = all.len();
        let mut calls = vec![];
        let mut lists = vec![];
        let old = std::mem::take(&mut self.all);
        let mut slots = vec![NONE; self.slots.len()];
        let mut kept = vec![];
        let mut renew = |v: &mut V, all: &mut Vec<Ins>| {
            if new[*v as usize] == NONE {
                let mut i = old[*v as usize];
                debug_assert!(i.op.floats(), "{:?}", i.op);
                if let Op::Slot(s, _) = &mut i.op {
                    if slots[*s as usize] == NONE {
                        slots[*s as usize] = kept.len() as u32;
                        kept.push(self.slots[*s as usize]);
                    }
                    *s = slots[*s as usize];
                }
                new[*v as usize] = all.len() as V;
                all.push(i);
            }
            *v = new[*v as usize];
        };
        let mut me = Func { all, ..Func::new() };
        for i in 0..placed {
            match &mut me.all[i].op {
                Op::Call(c) => {
                    calls.push(self.calls[*c as usize].clone());
                    *c = calls.len() as u32 - 1;
                }
                Op::Special(_, l) => {
                    lists.push(self.lists[*l as usize].clone());
                    *l = lists.len() as u32 - 1;
                }
                _ => {}
            }
        }
        (me.calls, me.lists) = (calls, lists);
        let mut more = std::mem::take(&mut me.all);
        for i in 0..placed {
            let mut one = more[i];
            each_use(&mut one.op, &mut me.calls, &mut me.lists, &mut |v| renew(v, &mut more));
            more[i] = one;
        }
        for b in &mut blocks {
            b.end.change(&mut |v| renew(v, &mut more));
            for t in b.end.targets_mut() {
                t.b = at[t.b as usize];
            }
        }
        for i in 0..placed {
            // Nobody has its address any more.
            if let Op::Done(s) = &mut more[i].op {
                match slots[*s as usize] {
                    NONE => more[i].op = Op::Gone,
                    n => *s = n,
                }
            }
        }
        for b in &mut blocks {
            b.all.retain(|v| more[*v as usize].op != Op::Gone);
        }
        for (i, x) in more.iter().enumerate().skip(placed) {
            if let Op::Int(n) = x.op {
                me.known.insert((x.t, n), i as V);
            }
        }
        (self.all, self.blocks, self.calls, self.lists, self.slots, self.known) = (more, blocks, me.calls, me.lists, kept, me.known);
    }
    /// The blocks that can be reached, each after those that lead to it, except around loops.
    pub fn order(&self) -> Vec<B> {
        const DONE: B = 1 << 31;
        let mut seen = vec![false; self.blocks.len()];
        let mut out = Vec::with_capacity(self.blocks.len());
        // Where else it leads, and under that each block on the way here, marked, for when all of that is done.
        let mut todo: Vec<B> = Vec::with_capacity(self.blocks.len() + 8);
        todo.push(0);
        // The last ones first, so that they come last when it's turned around.
        while let Some(b) = todo.pop() {
            if b & DONE != 0 {
                out.push(b & !DONE);
            } else if !std::mem::replace(&mut seen[b as usize], true) {
                todo.push(b | DONE);
                for t in self.blocks[b as usize].end.targets() {
                    if !seen[t.b as usize] {
                        todo.push(t.b);
                    }
                }
            }
        }
        out.reverse();
        out
    }
}

impl Func {
    /// After a call that doesn't come back there is nothing.
    pub fn never_ends(&mut self) {
        for b in 0..self.blocks.len() {
            let x = &self.blocks[b];
            let end = x.all.iter().position(|i| match self.op(*i) {
                Op::Call(c) => self.calls[c as usize].never,
                Op::Check(c, ..) => self.as_int(c).is_some_and(|n| n != 0),
                _ => false,
            });
            if let Some(i) = end {
                let x = &mut self.blocks[b];
                x.all.truncate(i + 1);
                x.end = End::Never;
            }
        }
    }
    pub fn steps(&self) -> usize {
        self.blocks.iter().map(|b| b.all.iter().filter(|i| !matches!(self.op(**i), Op::Note(..))).count() + 1).sum()
    }
}

pub fn each_use(op: &mut Op, calls: &mut [Call], lists: &mut [Vec<V>], f: &mut dyn FnMut(&mut V)) {
    match op {
        Op::Int(_) | Op::Undef | Op::Global(..) | Op::Slot(..) | Op::Param(_) | Op::Fence | Op::Done(_) | Op::Gone => {}
        Op::Bin(_, a, b) | Op::Cmp(_, a, b) | Op::Over(_, _, a, b, _) | Op::Spills(_, _, a, b) | Op::Bound(a, b, _) | Op::Store(a, _, b) | Op::Put(a, b) | Op::Copy(a, b, _) => {
            f(a);
            f(b)
        }
        Op::Un(_, a) | Op::Conv(_, a) | Op::Check(a, ..) | Op::Load(a, _) | Op::Look(a) | Op::Second(a) | Op::Hide(a) | Op::Note(_, a) => f(a),
        Op::Select(a, b, c) | Op::Move(a, b, c) | Op::Fill(a, b, c) | Op::Compare(a, b, c) => {
            f(a);
            f(b);
            f(c)
        }
        Op::Atomic(_, a, b, c) => [a, b, c].into_iter().filter(|v| **v != NONE).for_each(f),
        Op::Call(c) => {
            let c = &mut calls[*c as usize];
            if let Callee::Ptr(p) = &mut c.to {
                f(p)
            }
            c.args.iter_mut().for_each(|v| f(v))
        }
        Op::Special(_, l) => lists[*l as usize].iter_mut().for_each(|v| f(v)),
    }
}

impl std::fmt::Display for Func {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let v = |v: V| match self.all.get(v as usize).map(|i| i.op) {
            Some(Op::Int(n)) => format!("{n}"),
            Some(Op::Global(g, 0)) => format!("@{}", called(g)),
            Some(Op::Global(g, o)) => format!("@{}+{o}", called(g)),
            Some(Op::Slot(s, 0)) => format!("s{s}"),
            Some(Op::Slot(s, o)) => format!("s{s}+{o}"),
            Some(Op::Undef) => "?".into(),
            _ if v == NONE => "-".into(),
            _ => format!("v{v}"),
        };
        let to = |t: &To| format!("{}({})", t.b, t.args.iter().map(|a| v(*a)).collect::<Vec<_>>().join(", "));
        for (i, s) in self.slots.iter().enumerate() {
            write!(f, " s{i}:{}", s.size)?;
        }
        writeln!(f)?;
        for b in self.order() {
            let x = &self.blocks[b as usize];
            write!(f, " {b}{}:", if x.cold { " (cold)" } else { "" })?;
            for p in &x.params {
                write!(f, " v{p}:{:?}", self.t(*p))?;
            }
            writeln!(f)?;
            for i in &x.all {
                let it = self.all[*i as usize];
                let mut args = vec![];
                self.uses(*i, &mut |u| args.push(v(u)));
                let what = match it.op {
                    Op::Bin(b, ..) => format!("{b:?}"),
                    Op::Un(b, ..) => format!("{b:?}"),
                    Op::Conv(b, ..) => format!("{b:?}"),
                    Op::Cmp(b, a, _) => format!("{b:?} {:?}", self.t(a)),
                    Op::Over(b, s, ..) => format!("{b:?}! {}", if s { "signed" } else { "" }),
                    Op::Spills(b, s, ..) => format!("{b:?}? {}", if s { "signed" } else { "" }),
                    Op::Check(_, n, _) => format!("Check {n}"),
                    Op::Load(_, o) => format!("Load +{o}"),
                    Op::Store(_, o, x) => format!("Store {:?} +{o}", self.t(x)),
                    Op::Copy(_, _, n) => format!("Copy {n}"),
                    Op::Atomic(a, ..) => format!("Atomic {a:?}"),
                    Op::Done(s) => format!("Done s{s}"),
                    Op::Special(x, _) => format!("{x:?}"),
                    Op::Call(c) => match self.calls[c as usize].to {
                        Callee::Global(g) => format!("Call {}", called(g)),
                        _ => "Call".into(),
                    },
                    op => format!("{op:?}").split('(').next().unwrap().to_string(),
                };
                writeln!(f, "  v{i}:{:?} = {what} {}", it.t, args.join(", "))?;
            }
            match &x.end {
                End::Goto(t) => writeln!(f, "  goto {}", to(t))?,
                End::If(c, a, b) => writeln!(f, "  if {} {} else {}", v(*c), to(a), to(b))?,
                End::Switch(c, l, d) => writeln!(f, "  switch {} [{}] else {}", v(*c), l.iter().map(|(n, t)| format!("{n}: {}", to(t))).collect::<Vec<_>>().join(", "), to(d))?,
                End::Return(l) => writeln!(f, "  return {}", l.iter().map(|a| v(*a)).collect::<Vec<_>>().join(", "))?,
                End::Never => writeln!(f, "  never")?,
            }
        }
        Ok(())
    }
}
