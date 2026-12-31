//! Writes WebAssembly instead of instructions of x86-64.
//!
//! Addresses have 64 bits here too, so that everything is as long as elsewhere, and are cut to the 32 that the
//! memory has right where they are used. What small numbers have above their own bits doesn't mean anything, as in the
//! registers of x86-64. What is used once is made where it's used, and values that aren't needed at the same time share a
//! local (`homes`), so that nothing else has to look for something better.
use crate::{outer, regs::{needed, places}};
use frde_base::*;
use frde_ir::*;

/// Offsets up to here are left to the instruction that uses the address. Nothing is ever this close to the start.
const NEAR: i64 = 1 << 16;

pub type Wants = (Vec<u8>, Vec<u8>);
#[derive(Clone, PartialEq, Debug)]
pub enum Need {
    /// The number of a function, of an import, or of one of our own.
    Fn(Gid),
    Own(Help),
    Type(Wants),
    /// An address, or where a function is in the table: with 64 bits.
    At(Gid, i64),
    /// The number of a check of this function.
    Site(u32),
    /// Where this block of the function notes that it ran.
    Ran(B),
}
/// What takes more than a few instructions.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Help {
    HighU,
    HighS,
    SpillsU,
    SpillsS,
    Swap,
    Fail,
    FailIndex,
    /// What the page gets as 32 bits: one with more stops the program.
    Outside,
}
pub const HELP: [Help; 8] = [Help::HighU, Help::HighS, Help::SpillsU, Help::SpillsS, Help::Swap, Help::Fail, Help::FailIndex, Help::Outside];
pub struct Code {
    pub sig: Wants,
    pub locals: Vec<u8>,
    pub bytes: Vec<u8>,
    pub needs: Vec<(u32, Need)>,
    pub sites: Vec<(u8, Span)>,
    pub imports: Vec<(Gid, Wants)>,
    pub blocks: u32,
}
impl Code {
    /// About how much of the browser's own stack it takes, which nobody says.
    pub fn stack(&self) -> u32 {
        128 + 8 * (self.sig.0.len() + self.locals.len()) as u32
    }
    pub fn leads(&self) -> impl Iterator<Item = Gid> + '_ {
        self.needs.iter().filter_map(|n| match n.1 { Need::Fn(g) | Need::At(g, _) => Some(g), _ => None })
    }
}

pub const I32: u8 = 0x7f;
pub const I64: u8 = 0x7e;
pub const F32: u8 = 0x7d;
pub const F64: u8 = 0x7c;
const VOID: u8 = 0x40;
fn kind(t: T) -> u8 {
    match t {
        T::I64 => I64,
        T::F32 => F32,
        T::F64 => F64,
        _ => I32,
    }
}
fn kinds(l: impl Iterator<Item = T>) -> Vec<u8> {
    l.filter(|t| *t != T::No).map(kind).collect()
}
pub fn leb(o: &mut Vec<u8>, mut n: u64) {
    while n > 127 {
        o.push(n as u8 | 128);
        n >>= 7;
    }
    o.push(n as u8);
}
pub fn sleb(o: &mut Vec<u8>, mut n: i64) {
    while !(-64..64).contains(&n) {
        o.push(n as u8 | 128);
        n >>= 7;
    }
    o.push(n as u8 & 127);
}
/// Instructions with their names, as far as they are more than a number here.
#[derive(Default)]
pub struct Asm {
    pub b: Vec<u8>,
    /// Which numbers are missing, and where.
    pub needs: Vec<(u32, Need)>,
    /// From where to where the last instruction that keeps something in a local is, and which local.
    kept: (usize, usize, u32),
}
impl Asm {
    pub fn op(&mut self, o: u8) {
        self.b.push(o);
    }
    pub fn get(&mut self, l: u32) {
        if self.kept.1 == self.b.len() && self.kept.2 == l && self.kept.0 < self.kept.1 {
            // It's still there.
            self.b[self.kept.0] = 0x22;
            return self.kept = (0, 0, 0);
        }
        self.op(0x20);
        leb(&mut self.b, l as u64);
    }
    pub fn set(&mut self, l: u32) {
        let at = self.b.len();
        self.op(0x21);
        leb(&mut self.b, l as u64);
        self.kept = (at, self.b.len(), l);
    }
    pub fn tee(&mut self, l: u32) {
        self.op(0x22);
        leb(&mut self.b, l as u64);
    }
    pub fn i32(&mut self, n: i32) {
        self.op(0x41);
        sleb(&mut self.b, n as i64);
    }
    pub fn i64(&mut self, n: i64) {
        self.op(0x42);
        sleb(&mut self.b, n);
    }
    pub fn int(&mut self, wide: bool, n: i64) {
        if wide { self.i64(n) } else { self.i32(n as i32) }
    }
    pub fn need(&mut self, n: Need) {
        self.needs.push((self.b.len() as u32, n));
    }
    pub fn call(&mut self, n: Need) {
        self.op(0x10);
        self.need(n);
    }
    pub fn mem(&mut self, o: u8, align: u8, off: u32) {
        self.op(o);
        self.op(align);
        leb(&mut self.b, off as u64);
    }
    /// Those of 16 bytes at once.
    pub fn simd(&mut self, n: u32) {
        self.op(0xfd);
        leb(&mut self.b, n as u64);
    }
    pub fn vload(&mut self, off: u32) {
        self.simd(0);
        self.op(0);
        leb(&mut self.b, off as u64);
    }
    pub fn vstore(&mut self, off: u32) {
        self.simd(11);
        self.op(0);
        leb(&mut self.b, off as u64);
    }
}

/// Where a jump can go from here.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// After it comes this block.
    To(B),
    /// It starts with this one.
    Again(B),
    Other,
}
/// Where the values are: right where they're used, or in locals.
struct Homes {
    /// Used just once, further on in the same block, and nothing in between changes them: made where that is.
    fold: Vec<bool>,
    /// Looked at just once, so if that is right after it was made, it never has to go to its local.
    lone: Vec<bool>,
    /// Numbers of 64 bits of which nobody needs more than the lowest 32, such as most addresses.
    slim: Vec<bool>,
    /// The other way around: numbers of 32 bits that are mostly needed with their sign in 64, as all that is added up and
    /// looked at is. Never in what is made where it's used.
    long: Vec<bool>,
    local: Vec<u32>,
    locals: Vec<u8>,
}
/// Which of the numbers that go into this step have to be there with all of their bits. `slim` is whether that isn't so for what it makes.
fn wide_uses(f: &Func, v: V, slim: bool, to: &mut dyn FnMut(V)) {
    let small = f.t(v) != T::I64;
    match f.op(v) {
        Op::Load(..) | Op::VolatileLoad(_) | Op::CopyApartOrSame(..) | Op::Special(..) | Op::SecondResult(_) | Op::Conv(Conv::Cut, _) => {}
        Op::Store(_, _, x) | Op::VolatileStore(_, x) => to(x),
        Op::Atomic(_, _, x, y) => [x, y].into_iter().filter(|v| *v != NONE).for_each(to),
        Op::Bin(..) if small => {}
        Op::Bin(b, _x, y) if slim && narrows(f, b, y) => {}
        Op::Select(c, x, y) => {
            to(c);
            if !small && !slim {
                to(x);
                to(y);
            }
        }
        Op::HideWhatIsKnown(x) => {
            if !small && !slim {
                to(x);
            }
        }
        Op::Cmp(_, x, y) | Op::CheckedBin(_, _, x, y, _) | Op::Overflows(_, _, x, y) if f.t(together(f, x, y)) != T::I64 => {}
        _ => f.uses(v, to),
    }
}
/// Whether the lowest 32 bits of the result only depend on those of what goes in.
fn narrows(f: &Func, b: Bin, y: V) -> bool {
    matches!(b, Bin::Add | Bin::Sub | Bin::Mul | Bin::And | Bin::Or | Bin::Xor) || b == Bin::Shl && f.as_int(y).is_some_and(|n| (0..32).contains(&n))
}
/// What two numbers are compared or added as: a constant follows the other one.
fn together(f: &Func, x: V, y: V) -> V {
    if f.as_int(x).is_some() { y } else { x }
}
fn foreign(c: &Call) -> bool {
    matches!(c.to, Callee::Global(g) if outer().is_some_and(|o| (o.foreign)(g)))
}
/// Whether this step looks at what goes into it no more than once.
fn once(f: &Func, v: V) -> bool {
    match f.op(v) {
        Op::Bin(b, ..) => !matches!(b, Bin::MinOrSecond | Bin::MaxOrSecond) && (b != Bin::Rol || f.t(v).size() >= 4),
        Op::Un(u, x) => u != Un::Swap || f.t(x) == T::I64,
        Op::Conv(c, _) => c != Conv::FloatToSigned,
        Op::Cmp(..) | Op::Select(..) | Op::StopIf(..) | Op::Load(..) | Op::VolatileLoad(_) | Op::Store(..) | Op::VolatileStore(..) | Op::Call(_) | Op::HideWhatIsKnown(_) => true,
        Op::CopyApartOrSame(_, _, n) => n > 128 || matches!(n, 1 | 2 | 4 | 8 | 16),
        Op::Special(x, _) => matches!(x, X86::WhichOf16AreSame | X86::RepMovs | X86::RepStos | X86::GrowWebMemory),
        _ => false,
    }
}
fn homes(f: &Func, order: &[B], second: &Map<V, V>) -> Homes {
    let n = f.all.len();
    let mut uses = vec![0u32; n];
    for b in order {
        let x = &f.blocks[*b as usize];
        for i in &x.all {
            f.uses(*i, &mut |v| uses[v as usize] += 1);
        }
        x.end.uses(&mut |v| uses[v as usize] += 1);
    }
    let (mut fold, mut lone) = (vec![false; n], vec![false; n]);
    // Which step made it, the first one in it that reads memory, and how much is in it.
    let mut made = vec![(NONE, NONE, 0u32); n];
    for b in order {
        let x = &f.blocks[*b as usize];
        // From here on, nothing changed the memory yet.
        let mut still = 0;
        for (at, i) in x.all.iter().enumerate() {
            let mut mine = (at as u32, if matches!(f.op(*i), Op::Load(..)) { at as u32 } else { NONE }, 1);
            if once(f, *i) {
                f.uses(*i, &mut |v| {
                    lone[v as usize] = uses[v as usize] == 1;
                    let (m, reads, much) = made[v as usize];
                    if m != NONE && uses[v as usize] == 1 && reads >= still && much + mine.2 < 200 {
                        fold[v as usize] = true;
                        mine = (mine.0, mine.1.min(reads), mine.2 + much);
                    }
                });
            }
            match f.op(*i) {
                Op::Bin(..) | Op::Un(..) | Op::Conv(..) | Op::Cmp(..) | Op::Select(..) | Op::Load(..) | Op::HideWhatIsKnown(_) => made[*i as usize] = mine,
                Op::CheckedBin(..) | Op::Overflows(..) | Op::StopIf(..) | Op::StopUnlessLess(..) | Op::SecondResult(_) => {}
                _ => still = at as u32 + 1,
            }
        }
        if !matches!(x.end, End::Switch(..)) {
            x.end.uses(&mut |v| lone[v as usize] = uses[v as usize] == 1);
            x.end.uses(&mut |v| fold[v as usize] |= made[v as usize].0 != NONE && uses[v as usize] == 1 && made[v as usize].1 >= still);
        }
        // Only for what is in this block.
        x.all.iter().for_each(|i| made[*i as usize].0 = NONE);
    }

    // What each parameter can be.
    let mut brings: Map<V, Vec<V>> = Map::default();
    for b in order {
        for t in f.blocks[*b as usize].end.targets() {
            for (p, a) in f.blocks[t.b as usize].params.iter().zip(&t.args) {
                brings.entry(*p).or_default().push(*a);
            }
        }
    }
    let mut slim: Vec<bool> = (0..n as V).map(|v| f.t(v) == T::I64 && !matches!(f.op(v), Op::Int(_) | Op::Undef | Op::CheckedBin(..))).collect();
    f.blocks[0].params.iter().for_each(|p| slim[*p as usize] = false);
    let mut wide: Vec<V> = vec![];
    for b in order {
        let x = &f.blocks[*b as usize];
        x.all.iter().for_each(|i| wide_uses(f, *i, slim[*i as usize], &mut |v| wide.push(v)));
        match &x.end {
            End::If(c, ..) | End::Switch(c, ..) => wide.push(*c),
            End::Return(l) => wide.extend(l),
            _ => {}
        }
    }
    wide.extend(f.blocks[0].params.iter().filter_map(|p| brings.get(p)).flatten());
    while let Some(v) = wide.pop() {
        if std::mem::replace(&mut slim[v as usize], false) {
            match f.op(v) {
                Op::Param(_) => wide.extend(brings.get(&v).into_iter().flatten()),
                _ => wide_uses(f, v, false, &mut |x| wide.push(x)),
            }
        }
    }

    // For each number of 32 bits, how often it's wanted with 64.
    let mut signs = vec![0u32; n];
    for b in order {
        for i in &f.blocks[*b as usize].all {
            match f.op(*i) {
                Op::CheckedBin(_, true, x, y, _) | Op::Overflows(_, true, x, y) => [x, y].iter().for_each(|v| signs[*v as usize] += 1),
                Op::Conv(Conv::SignExtend, x) if !slim[*i as usize] && f.t(*i) == T::I64 => signs[x as usize] += 1,
                _ => {}
            }
        }
    }
    let mut long: Vec<bool> = (0..n).map(|v| f.t(v as V) == T::I32 && !fold[v] && !f.op(v as V).has_no_block() && signs[v] > 0 && signs[v] * 2 >= uses[v]).collect();
    f.blocks[0].params.iter().for_each(|p| long[*p as usize] = false);

    // From where to where each value is needed, in one piece.
    let mut names = vec![NONE; n];
    let mut all: Vec<V> = vec![];
    let mut range: Vec<(u32, u32)> = vec![(u32::MAX, 0); n];
    let mut home: Vec<B> = vec![NONE; n];
    let mut spots = vec![(0, 0); f.blocks.len()];
    let mut at = 0;
    fn read(f: &Func, fold: &[bool], v: V, to: &mut dyn FnMut(V)) {
        match f.op(v) {
            Op::Int(_) | Op::Undef | Op::Global(..) | Op::Slot(..) => {}
            _ if fold[v as usize] => f.uses(v, &mut |x| read(f, fold, x, to)),
            _ => to(v),
        }
    }
    let grow = |r: &mut (u32, u32), at: u32| *r = (r.0.min(at), r.1.max(at));
    for b in order {
        let x = &f.blocks[*b as usize];
        spots[*b as usize].0 = at;
        for p in &x.params {
            home[*p as usize] = *b;
            grow(&mut range[*p as usize], at);
        }
        at += 1;
        for i in &x.all {
            at += 2;
            if let Some(s) = second.get(i) {
                home[*s as usize] = *b;
                grow(&mut range[*s as usize], at + 1);
            }
            if fold[*i as usize] || f.t(*i) == T::No || matches!(f.op(*i), Op::SecondResult(_)) {
                continue;
            }
            home[*i as usize] = *b;
            // Some look at what went in again after their result is there.
            grow(&mut range[*i as usize], if matches!(f.op(*i), Op::CheckedBin(..)) { at } else { at + 1 });
        }
        at += 2;
        spots[*b as usize].1 = at;
        at += 1;
    }
    let mut cross = |v: V, b: B| {
        if home[v as usize] != b && names[v as usize] == NONE {
            names[v as usize] = all.len() as u32;
            all.push(v);
        }
    };
    for b in order {
        let x = &f.blocks[*b as usize];
        let mut at = spots[*b as usize].0 + 1;
        for i in &x.all {
            at += 2;
            if fold[*i as usize] || matches!(f.op(*i), Op::SecondResult(_)) {
                continue;
            }
            f.uses(*i, &mut |v| read(f, &fold, v, &mut |v| {
                grow(&mut range[v as usize], at);
                cross(v, *b);
            }));
        }
        x.end.uses(&mut |v| read(f, &fold, v, &mut |v| {
            grow(&mut range[v as usize], at + 2);
            cross(v, *b);
        }));
    }
    let mut wants = vec![];
    for b in order {
        let x = &f.blocks[*b as usize];
        let mut need = |v: V| read(f, &fold, v, &mut |v| {
            if home[v as usize] != *b {
                wants.push((names[v as usize], *b));
            }
        });
        for i in x.all.iter().filter(|i| !fold[**i as usize] && !matches!(f.op(**i), Op::SecondResult(_))) {
            f.uses(*i, &mut need);
        }
        x.end.uses(&mut need);
    }
    let before = LeadingTo::new(f, order);
    needed(&before, wants, |k| home[all[k as usize] as usize], |k, b| {
        let range = &mut range[all[k as usize] as usize];
        grow(range, spots[b as usize].0);
        before[b as usize].iter().for_each(|q| grow(range, spots[*q as usize].1));
    });

    // One after the other gets a local that nobody needs any more, and best the one it comes from or goes to.
    let mut todo: Vec<V> = (0..n as V).filter(|v| range[*v as usize].0 != u32::MAX && f.t(*v) != T::No).collect();
    let mut goes: Map<V, V> = Map::default();
    brings.iter().for_each(|(p, l)| l.iter().for_each(|a| { goes.insert(*a, *p); }));
    let (mut local, mut locals) = (vec![NONE; n], vec![]);
    let mut free: Map<u8, std::collections::BTreeSet<u32>> = Map::default();
    let mut busy = std::collections::BinaryHeap::new();
    let kind_of = |v: V| if slim[v as usize] { I32 } else if long[v as usize] { I64 } else { kind(f.t(v)) };
    for v in &f.blocks[0].params {
        // Those that come from outside are in order.
        local[*v as usize] = locals.len() as u32;
        busy.push(std::cmp::Reverse((range[*v as usize].1, locals.len() as u32)));
        locals.push(kind_of(*v));
    }
    let params = locals.len();
    todo.retain(|v| local[*v as usize] == NONE);
    todo.sort_unstable_by_key(|v| (range[*v as usize], *v));
    for v in &todo {
        let v = *v;
        while let Some(std::cmp::Reverse((end, l))) = busy.peek().copied() {
            if end >= range[v as usize].0 {
                break;
            }
            busy.pop();
            free.entry(locals[l as usize]).or_default().insert(l);
        }
        let k = kind_of(v);
        let free = free.entry(k).or_default();
        let near = brings.get(&v).into_iter().flatten().chain(goes.get(&v)).map(|x| local[*x as usize]).find(|l| free.contains(l));
        let l = near.or(free.first().copied()).unwrap_or_else(|| {
            locals.push(k);
            locals.len() as u32 - 1
        });
        free.remove(&l);
        local[v as usize] = l;
        busy.push(std::cmp::Reverse((range[v as usize].1, l)));
    }
    // Those that are used most get the shortest numbers.
    let mut often = vec![0u32; locals.len()];
    todo.iter().for_each(|v| often[local[*v as usize] as usize] += uses[*v as usize] + 1);
    let mut sorted: Vec<usize> = (params..locals.len()).collect();
    sorted.sort_by_key(|l| std::cmp::Reverse(often[*l]));
    let short = sorted.len().min(120usize.saturating_sub(params));
    let (a, b) = sorted.split_at_mut(short);
    a.sort_by_key(|l| locals[*l]);
    b.sort_by_key(|l| locals[*l]);
    let mut new: Vec<u32> = (0..locals.len() as u32).collect();
    sorted.iter().enumerate().for_each(|(i, l)| new[*l] = (params + i) as u32);
    local.iter_mut().filter(|l| **l != NONE).for_each(|l| *l = new[*l as usize]);
    let old = std::mem::take(&mut locals);
    locals.extend(&old[..params]);
    locals.extend(sorted.iter().map(|l| old[*l]));
    Homes { fold, lone, slim, long, local, locals }
}
/// What is still to do after a block, the last of these first.
enum Left<'a> {
    Tree(B),
    /// The other side of an `if`.
    Else(B, &'a To),
    /// The end of what is around it, and what comes next without going anywhere then.
    Close(Option<B>),
}
struct Emit<'a> {
    tells: bool,
    a: Asm,
    f: &'a Func,
    slots: &'a [u32],
    fold: Vec<bool>,
    lone: Vec<bool>,
    slim: Vec<bool>,
    long: Vec<bool>,
    /// The block that comes next without going anywhere.
    falls: Option<B>,
    local: Vec<u32>,
    locals: Vec<u8>,
    params: usize,
    /// The local with the start of what this function has on the stack, and how much that is.
    base: u32,
    room: u32,
    sites: Vec<(u8, Span)>,
    imports: Vec<(Gid, Wants)>,
    ways: Vec<Way>,
    left: Vec<Left<'a>>,
    over: &'a Dominators,
    /// The place of each block in `over.order`, where many ways meet, and which blocks are the start of a loop.
    at: Vec<u32>,
    meets: Vec<bool>,
    heads: Vec<bool>,
    kids: Vec<Vec<B>>,
    /// The local that says which block comes next, if the ways are too tangled for loops.
    next: Option<u32>,
    /// The second result of each call.
    second: Map<V, V>,
    spare: Map<(u8, u8), u32>,
}

pub fn emit(f: Func) -> Code {
    emit_and_tell(f, false)
}
/// A place in a table can't bring any values along.
pub fn ways_of_switches_bring_nothing(f: &mut Func) {
    for b in 0..f.blocks.len() {
        if let End::Switch(..) = f.blocks[b].end {
            let mut end = std::mem::replace(&mut f.blocks[b].end, End::Never);
            for t in end.targets_mut() {
                let new = f.blocks.len() as B;
                f.blocks.push(Block { params: vec![], all: vec![], end: End::Goto(t.clone()), cold: false });
                *t = To::new(new);
            }
            f.blocks[b].end = end;
        }
    }
}
/// With `tells`, each block first notes that it ran.
pub fn emit_and_tell(mut f: Func, tells: bool) -> Code {
    ways_of_switches_bring_nothing(&mut f);
    let over = Dominators::new(&f);
    let n = f.blocks.len();
    let mut at = vec![NONE; n];
    over.order.iter().enumerate().for_each(|(i, b)| at[*b as usize] = i as u32);
    let (mut meets, mut heads, mut kids, mut tangled) = (vec![false; n], vec![false; n], vec![vec![]; n], false);
    let mut second = Map::default();
    for b in &over.order {
        let back = |p: &B| at[*p as usize] >= at[*b as usize];
        let before = &over.before[*b as usize];
        heads[*b as usize] = before.iter().any(back);
        tangled |= before.iter().any(|p| back(p) && !over.dominates(*b, *p));
        meets[*b as usize] = before.iter().filter(|p| !back(p)).count() > 1;
        if *b != 0 {
            kids[over.nearest[*b as usize] as usize].push(*b);
        }
        for i in &f.blocks[*b as usize].all {
            if let Op::SecondResult(c) = f.op(*i) {
                second.insert(c, *i);
            }
        }
    }
    for b in &over.order {
        if let End::Switch(..) = f.blocks[*b as usize].end {
            f.blocks[*b as usize].end.targets().for_each(|t| meets[t.b as usize] = true);
        }
    }
    let (slots, room) = places(&f, &over.order);
    let sig = (kinds(f.blocks[0].params.iter().map(|v| f.t(*v))), kinds([f.rets.0, f.rets.1].into_iter()));
    let Homes { fold, lone, slim, long, local, locals } = homes(&f, &over.order, &second);
    let mut e = Emit {
        tells,
        a: Asm::default(), f: &f, slots: &slots, fold, lone, slim, long, falls: None, local, locals, params: f.blocks[0].params.len(), base: NONE, room: (room + 15) & !15, sites: vec![], imports: vec![], ways: vec![], left: vec![],
        over: &over, at, meets, heads, kids, next: None, second, spare: Map::default(),
    };
    if e.room > 0 {
        e.base = e.new_local(I32);
        e.global(0x23);
        e.a.i32(e.room as i32);
        e.a.op(0x6b);
        e.a.tee(e.base);
        e.global(0x24);
    }
    if tangled { e.by_number() } else { e.tree(0) }
    e.finish();
    e.a.op(0);
    e.a.op(0x0b);
    Code { sig, locals: e.locals.split_off(e.params), bytes: e.a.b, needs: e.a.needs, sites: e.sites, imports: e.imports, blocks: n as u32 }
}

impl<'a> Emit<'a> {
    fn new_local(&mut self, k: u8) -> u32 {
        self.locals.push(k);
        self.locals.len() as u32 - 1
    }
    /// One for in between, of which there are a few of each kind.
    fn spare(&mut self, k: u8, n: u8) -> u32 {
        if let Some(l) = self.spare.get(&(k, n)) {
            return *l;
        }
        let l = self.new_local(k);
        self.spare.insert((k, n), l);
        l
    }
    fn home(&self, v: V) -> u32 {
        self.local[v as usize]
    }
    /// The only global: where the stack is.
    fn global(&mut self, o: u8) {
        self.a.op(o);
        self.a.op(0);
    }
    fn t(&self, v: V) -> T {
        self.f.t(v)
    }

    // ---- Blocks ----

    /// Goes on until nothing is left to do. A long function has blocks in blocks thousands deep, and a web page has no stack for that.
    fn finish(&mut self) {
        while let Some(left) = self.left.pop() {
            match left {
                Left::Tree(b) => self.tree(b),
                Left::Else(from, to) => {
                    self.a.op(0x05);
                    self.go(from, to);
                }
                Left::Close(falls) => {
                    self.a.op(0x0b);
                    self.ways.pop();
                    self.falls = falls;
                }
            }
        }
    }
    /// A block and all that can only be reached through it.
    fn tree(&mut self, b: B) {
        let outer = self.falls;
        if self.heads[b as usize] {
            self.a.b.extend([0x03, VOID]);
            self.ways.push(Way::Again(b));
            self.left.push(Left::Close(outer));
        }
        let mut after: Vec<B> = self.kids[b as usize].iter().copied().filter(|k| self.meets[*k as usize]).collect();
        after.sort_by_key(|k| std::cmp::Reverse(self.at[*k as usize]));
        self.falls = outer;
        for k in after {
            self.a.b.extend([0x02, VOID]);
            self.ways.push(Way::To(k));
            self.left.extend([Left::Tree(k), Left::Close(self.falls)]);
            self.falls = Some(k);
        }
        self.block(b);
    }
    /// For ways that aren't made of loops: one loop around everything, which goes to a block by its number.
    fn by_number(&mut self) {
        let next = self.new_local(I32);
        self.next = Some(next);
        let order = self.over.order.clone();
        self.a.b.extend([0x03, VOID]);
        self.ways.push(Way::Again(NONE));
        for b in order.iter().rev() {
            self.a.b.extend([0x02, VOID]);
            self.ways.push(Way::To(*b));
        }
        self.a.get(next);
        self.a.op(0x0e);
        leb(&mut self.a.b, order.len() as u64 - 1);
        (0..order.len() as u64).for_each(|i| leb(&mut self.a.b, i));
        for b in order {
            self.a.op(0x0b);
            self.ways.pop();
            self.block(b);
            self.finish();
        }
        self.a.op(0x0b);
        self.ways.pop();
    }
    fn depth(&self, w: Way) -> u64 {
        self.ways.iter().rev().position(|x| *x == w).expect("it's around this") as u64
    }
    fn block(&mut self, b: B) {
        let f = self.f;
        let x = &f.blocks[b as usize];
        if self.tells {
            self.a.op(0x41);
            self.a.need(Need::Ran(b));
            self.a.b.extend([0x41, 1, 0x3a, 0, 0]);
        }
        for i in &x.all {
            self.step(*i);
            if let Op::Call(c) = f.op(*i) {
                if f.calls[c as usize].never_returns {
                    return self.a.op(0);
                }
            }
        }
        match &x.end {
            End::Never => self.a.op(0),
            End::Goto(t) => self.go(b, t),
            End::If(c, x, y) => {
                let (p, q) = (self.straight(b, x), self.straight(b, y));
                let falls = p.is_some() && self.falls.is_some_and(|b| p == Some(Way::To(b)));
                let (first, way) = if falls && q.is_some() { (false, q) } else { (p.is_some() || q.is_none(), p.or(q)) };
                if first { self.test(*c) } else { self.test_not(*c) }
                if let Some(w) = way {
                    self.a.op(0x0d);
                    let d = self.depth(w);
                    leb(&mut self.a.b, d);
                    return self.go(b, if first { y } else { x });
                }
                self.a.b.extend([0x04, VOID]);
                self.ways.push(Way::Other);
                self.left.extend([Left::Close(self.falls), Left::Else(b, y)]);
                self.go(b, x);
            }
            End::Switch(c, l, d) => self.switch(*c, l, d.b),
            End::Return(l) => {
                for v in l.iter().filter(|v| f.t(**v) != T::No) {
                    self.get(*v);
                }
                if self.room > 0 {
                    self.a.get(self.base);
                    self.a.i32(self.room as i32);
                    self.a.op(0x6a);
                    self.global(0x24);
                }
                self.a.op(0x0f);
            }
        }
    }
    /// What has to be put elsewhere on this way.
    fn moves(&self, t: &To) -> Vec<(V, V)> {
        let f = self.f;
        let same = |p: V, a: V| p == a || !self.fold[a as usize] && self.local[a as usize] != NONE && self.local[p as usize] == self.local[a as usize];
        f.blocks[t.b as usize].params.iter().copied().zip(t.args.iter().copied()).filter(|(p, a)| f.t(*p) != T::No && f.op(*a) != Op::Undef && self.local[*p as usize] != NONE && !same(*p, *a)).collect()
    }
    /// Where it goes, if there is nothing to do on the way.
    fn straight(&self, from: B, t: &To) -> Option<Way> {
        if self.next.is_some() || !self.moves(t).is_empty() {
            return None;
        }
        let back = self.at[t.b as usize] <= self.at[from as usize];
        if back || self.meets[t.b as usize] {
            return Some(if back { Way::Again(t.b) } else { Way::To(t.b) });
        }
        match &self.f.blocks[t.b as usize] {
            Block { all, end: End::Goto(next), .. } if all.is_empty() && self.kids[t.b as usize].is_empty() => self.straight(t.b, next),
            _ => None,
        }
    }
    fn go(&mut self, from: B, t: &'a To) {
        let moves = self.moves(t);
        // All of them are read before any is written.
        for (p, a) in &moves {
            if self.slim[*p as usize] { self.narrow(*a) } else if self.long[*p as usize] { self.get_long(*a) } else { self.get_as(*a, self.f.t(*p)) }
        }
        for (p, _) in moves.iter().rev() {
            let l = self.home(*p);
            self.a.set(l);
        }
        if let Some(n) = self.next {
            self.a.i32(self.at[t.b as usize] as i32);
            self.a.set(n);
            self.a.op(0x0c);
            let d = self.depth(Way::Again(NONE));
            return leb(&mut self.a.b, d);
        }
        let back = self.at[t.b as usize] <= self.at[from as usize];
        if !back && !self.meets[t.b as usize] {
            return self.left.push(Left::Tree(t.b));
        }
        if !back && self.falls == Some(t.b) {
            return;
        }
        let d = self.depth(if back { Way::Again(t.b) } else { Way::To(t.b) });
        self.a.op(0x0c);
        leb(&mut self.a.b, d);
    }
    /// The blocks of a switch are all around it, as `emit` saw to.
    fn switch(&mut self, c: V, l: &[(i64, To)], other: B) {
        let t = self.t(c);
        let wide = t == T::I64;
        let way = |e: &Emit, b: B| e.depth(Way::To(b));
        if let Some(n) = self.next {
            // Its blocks can come before it here, so they are gone to by their numbers.
            self.a.i32(self.at[other as usize] as i32);
            self.a.set(n);
            for (k, to) in l {
                self.low(c);
                self.a.int(wide, cut(*k, t) as i64);
                self.a.op(if wide { 0x51 } else { 0x46 });
                self.a.b.extend([0x04, VOID]);
                self.a.i32(self.at[to.b as usize] as i32);
                self.a.set(n);
                self.a.op(0x0b);
            }
            self.a.op(0x0c);
            let d = self.depth(Way::Again(NONE));
            return leb(&mut self.a.b, d);
        }
        let mut l: Vec<(u64, B)> = l.iter().map(|x| (cut(x.0, t), x.1.b)).collect();
        l.sort_unstable();
        let (first, last) = (l.first().map_or(0, |x| x.0), l.last().map_or(0, |x| x.0));
        if l.len() > 3 && last - first <= l.len() as u64 * 4 {
            self.low(c);
            if first > 0 {
                self.a.int(wide, first as i64);
                self.a.op(if wide { 0x7d } else { 0x6b });
            }
            if wide {
                // What is far above mustn't look like it's near.
                let s = self.spare(I64, 0);
                self.a.tee(s);
                self.a.i64((last - first + 1) as i64);
                self.a.get(s);
                self.a.i64((last - first + 1) as i64);
                self.a.op(0x54);
                self.a.op(0x1b);
                self.a.op(0xa7);
            }
            self.a.op(0x0e);
            leb(&mut self.a.b, last - first + 1);
            let mut k = 0;
            for n in first..=last {
                let hit = l[k].0 == n;
                let d = way(self, if hit { l[k].1 } else { other });
                k += hit as usize;
                leb(&mut self.a.b, d);
            }
            let d = way(self, other);
            return leb(&mut self.a.b, d);
        }
        for (n, b) in l {
            self.low(c);
            self.a.int(wide, n as i64);
            self.a.op(if wide { 0x51 } else { 0x46 });
            self.a.op(0x0d);
            let d = way(self, b);
            leb(&mut self.a.b, d);
        }
        self.a.op(0x0c);
        let d = way(self, other);
        leb(&mut self.a.b, d);
    }

    // ---- Values ----

    fn get(&mut self, v: V) {
        let t = self.t(v);
        match self.f.op(v) {
            Op::Int(n) => match t {
                T::F32 => {
                    self.a.op(0x43);
                    self.a.b.extend((n as u32).to_le_bytes());
                }
                T::F64 => {
                    self.a.op(0x44);
                    self.a.b.extend(n.to_le_bytes());
                }
                _ => self.a.int(t == T::I64, n),
            },
            Op::Undef => match t {
                T::F32 => self.a.b.extend([0x43, 0, 0, 0, 0]),
                T::F64 => self.a.b.extend([0x44, 0, 0, 0, 0, 0, 0, 0, 0]),
                _ => self.a.int(t == T::I64, 0),
            },
            Op::Global(g, o) => {
                self.a.op(0x42);
                self.a.need(Need::At(g, o as i64));
            }
            Op::Slot(..) => {
                let o = self.address(v, 0);
                if o > 0 {
                    self.a.i32(o as i32);
                    self.a.op(0x6a);
                }
                self.a.op(0xad);
            }
            _ if self.fold[v as usize] => self.make(v),
            _ => {
                assert!(!self.slim[v as usize], "half of this number is missing");
                self.held(v);
                if self.long[v as usize] {
                    self.a.op(0xa7);
                }
            }
        }
    }
    /// One of 32 bits as one of 64, with its sign.
    fn get_long(&mut self, v: V) {
        match self.f.as_int(v) {
            Some(n) => self.a.i64(sign(n, T::I32)),
            _ if self.fold[v as usize] => self.make_long(v),
            _ if self.long[v as usize] => self.held(v),
            _ => {
                self.get_as(v, T::I32);
                self.a.op(0xac);
            }
        }
    }
    fn make_long(&mut self, v: V) {
        match self.f.op(v) {
            Op::Load(p, o) => {
                let o = self.address(p, o);
                self.a.mem(0x34, 0, o);
            }
            Op::Select(c, x, y) => {
                self.get_long(x);
                self.get_long(y);
                self.test(c);
                self.a.op(0x1b);
            }
            _ => {
                self.make(v);
                self.a.op(0xac);
            }
        }
    }
    /// Whether there are only zeros above its own bits.
    fn clean(&self, v: V) -> bool {
        match self.f.op(v) {
            Op::Load(..) | Op::VolatileLoad(_) | Op::Cmp(..) | Op::Overflows(..) | Op::Atomic(At::Load, ..) => true,
            Op::Bin(Bin::ShrU, ..) => true,
            Op::Bin(Bin::And, a, b) => [a, b].iter().any(|n| self.f.as_int(*n).is_some_and(|n| n >= 0) || self.f.as_int(*n).is_none() && self.t(*n).size() < 4 && self.short(*n)),
            _ => self.t(v).size() >= 4,
        }
    }
    fn short(&self, v: V) -> bool {
        matches!(self.f.op(v), Op::Load(..) | Op::VolatileLoad(_) | Op::Cmp(..))
    }
    /// From its local, or from right here.
    fn held(&mut self, v: V) {
        let l = self.home(v);
        let (from, to, last) = self.a.kept;
        if self.lone[v as usize] && last == l && from < to && to == self.a.b.len() {
            self.a.b.truncate(from);
            return self.a.kept = (0, 0, 0);
        }
        self.a.get(l);
    }
    /// Its lowest 32 bits, with anything above its own bits if it has less.
    fn narrow(&mut self, v: V) {
        let f = self.f;
        if let Some(n) = f.as_int(v) {
            return self.a.i32(n as i32);
        }
        if self.t(v) != T::I64 {
            return self.get(v);
        }
        match f.op(v) {
            Op::Undef => self.a.i32(0),
            Op::Slot(..) | Op::Global(..) => {
                let o = self.address(v, 0);
                if o > 0 {
                    self.a.i32(o as i32);
                    self.a.op(0x6a);
                }
            }
            _ if self.fold[v as usize] => self.make_narrow(v),
            _ if self.slim[v as usize] => self.held(v),
            _ => {
                self.held(v);
                self.a.op(0xa7);
            }
        }
    }
    fn make_narrow(&mut self, v: V) {
        match self.f.op(v) {
            // Not if it's also needed with all of its bits, because then so is what goes in.
            Op::Bin(b, x, y) if narrows(self.f, b, y) => {
                self.narrow(x);
                self.narrow(y);
                self.a.op(match b { Bin::Add => 0x6a, Bin::Sub => 0x6b, Bin::Mul => 0x6c, Bin::And => 0x71, Bin::Or => 0x72, Bin::Xor => 0x73, _ => 0x74 });
            }
            Op::Conv(c @ (Conv::ZeroExtend | Conv::SignExtend), x) if self.t(x) != T::I64 => if c == Conv::SignExtend { self.signed_as(x, self.t(x)) } else { self.low(x) },
            Op::Load(p, o) => {
                let o = self.address(p, o);
                self.load(T::I32, o);
            }
            Op::Select(c, x, y) => {
                self.narrow(x);
                self.narrow(y);
                self.test(c);
                self.a.op(0x1b);
            }
            Op::HideWhatIsKnown(x) => self.narrow(x),
            _ => {
                self.make(v);
                self.a.op(0xa7);
            }
        }
    }
    /// As a number of this kind, which can be a smaller one than it is.
    fn get_as(&mut self, v: V, t: T) {
        match (self.t(v) == T::I64, t == T::I64) {
            (true, false) if !t.is_float() => self.narrow(v),
            (false, true) if !self.t(v).is_float() => {
                self.low(v);
                self.a.op(0xad);
            }
            _ => self.get(v),
        }
    }
    /// With zeros above its own bits.
    fn low(&mut self, v: V) {
        self.low_as(v, self.t(v))
    }
    fn low_as(&mut self, v: V, t: T) {
        if let (Some(n), false) = (self.f.as_int(v), t.is_float()) {
            return self.a.int(t == T::I64, cut(n, t) as i64);
        }
        self.get_as(v, t);
        if t.size() < 4 && !(self.clean(v) && self.t(v).size() <= t.size()) {
            self.a.i32(if t == T::I8 { 0xff } else { 0xffff });
            self.a.op(0x71);
        }
    }
    /// With its sign above its own bits.
    fn signed_as(&mut self, v: V, t: T) {
        if let (Some(n), false) = (self.f.as_int(v), t.is_float()) {
            return self.a.int(t == T::I64, sign(n, t));
        }
        self.get_as(v, t);
        self.extend(t);
    }
    fn extend(&mut self, t: T) {
        match t {
            T::I8 => self.a.op(0xc0),
            T::I16 => self.a.op(0xc1),
            _ => {}
        }
    }
    /// Its lowest bits as a number of this kind.
    fn count(&mut self, v: V, wide: bool) {
        if !wide {
            return self.narrow(v);
        }
        self.get(v);
        if self.t(v) != T::I64 {
            self.a.op(0xad);
        }
    }
    /// Whether it's so, as a number that isn't 0.
    fn test(&mut self, v: V) {
        match self.f.op(v) {
            Op::Cmp(Cc::Ne, x, y) if self.fold[v as usize] && self.f.as_int(y) == Some(0) && !matches!(self.t(x), T::I64 | T::F32 | T::F64) => self.low(x),
            _ => {
                self.low(v);
                if self.t(v) == T::I64 {
                    self.a.i64(0);
                    self.a.op(0x52);
                }
            }
        }
    }
    fn test_not(&mut self, v: V) {
        match self.f.op(v) {
            Op::Cmp(c, x, y) if self.fold[v as usize] && !self.t(x).is_float() => self.compare(c.not(), x, y),
            _ => {
                self.low(v);
                self.a.op(if self.t(v) == T::I64 { 0x50 } else { 0x45 });
            }
        }
    }
    /// The start of an address with 32 bits, and what has to be added to it.
    fn address(&mut self, v: V, off: i32) -> u32 {
        match self.f.op(v) {
            Op::Slot(s, o) => {
                let it = self.f.slots[s as usize];
                if self.base == NONE {
                    // All of them are empty, so any place is as good.
                    self.a.i32(it.align as i32);
                    return 0;
                }
                self.a.get(self.base);
                let mut n = self.slots[s as usize] as i32;
                if it.align > 16 {
                    self.a.i32(n + it.align as i32 - 1);
                    self.a.op(0x6a);
                    self.a.i32(-(it.align as i32));
                    self.a.op(0x71);
                    n = 0;
                }
                n += o + off;
                if n < 0 {
                    self.a.i32(n);
                    self.a.op(0x6a);
                    n = 0;
                }
                n as u32
            }
            Op::Global(g, o) => {
                self.a.op(0x41);
                self.a.need(Need::At(g, o as i64 + off as i64));
                0
            }
            _ => {
                self.narrow(v);
                if (0..NEAR).contains(&(off as i64)) {
                    return off as u32;
                }
                self.a.i32(off);
                self.a.op(0x6a);
                0
            }
        }
    }
    fn pointer(&mut self, v: V) {
        let o = self.address(v, 0);
        if o > 0 {
            self.a.i32(o as i32);
            self.a.op(0x6a);
        }
    }
    fn load(&mut self, t: T, off: u32) {
        self.a.mem(match t { T::I8 => 0x2d, T::I16 => 0x2f, T::I64 => 0x29, T::F32 => 0x2a, T::F64 => 0x2b, _ => 0x28 }, 0, off);
    }
    fn store(&mut self, t: T, off: u32) {
        self.a.mem(match t { T::I8 => 0x3a, T::I16 => 0x3b, T::I64 => 0x37, T::F32 => 0x38, T::F64 => 0x39, _ => 0x36 }, 0, off);
    }

    // ---- Steps ----

    /// If what is on the stack is so, the program stops.
    fn guard(&mut self, what: u8, at: Span, more: Option<(V, V)>) {
        self.a.b.extend([0x04, VOID]);
        self.stop(what, at, more);
        self.a.op(0x0b);
    }
    fn stop(&mut self, what: u8, at: Span, more: Option<(V, V)>) {
        self.sites.push((what, at));
        self.a.op(0x41);
        self.a.need(Need::Site(self.sites.len() as u32 - 1));
        if let Some((x, y)) = more {
            for v in [x, y] {
                self.low(v);
                if self.t(v) != T::I64 {
                    self.a.op(0xad);
                }
            }
        }
        self.a.call(Need::Own(if more.is_some() { Help::FailIndex } else { Help::Fail }));
        self.a.op(0);
    }
    fn compare(&mut self, c: Cc, x: V, y: V) {
        use Cc::*;
        let t = self.t(together(self.f, x, y));
        if t.is_float() {
            self.get(x);
            self.get(y);
            let first = if t == T::F32 { 0x5b } else { 0x61 };
            return self.a.op(first + match c { Eq => 0, Ne => 1, LtS | LtU => 2, GtS | GtU => 3, LeS | LeU => 4, GeS | GeU => 5 });
        }
        // With their signs above them, they are in the same order in both ways.
        let at_hand = |v: V| self.f.as_int(v).is_some() || self.long[v as usize];
        let long = t == T::I32 && at_hand(x) && at_hand(y);
        for v in [x, y] {
            if long { self.get_long(v) } else if matches!(c, LtS | LeS | GtS | GeS) { self.signed_as(v, t) } else { self.low_as(v, t) }
        }
        let first = if t == T::I64 || long { 0x51 } else { 0x46 };
        if c == Eq && self.f.as_int(y) == Some(0) {
            // Is it 0?
            self.a.b.truncate(self.a.b.len() - 2);
            return self.a.op(first - 1);
        }
        self.a.op(first + match c { Eq => 0, Ne => 1, LtS => 2, LtU => 3, GtS => 4, GtU => 5, LeS => 6, LeU => 7, GeS => 8, GeU => 9 });
    }
    fn keep(&mut self, v: V) {
        let l = self.home(v);
        if self.slim[v as usize] {
            self.a.op(0xa7);
        }
        if self.long[v as usize] {
            self.a.op(0xac);
        }
        self.a.set(l);
    }
    /// Puts it on the stack.
    fn make(&mut self, v: V) {
        let t = self.t(v);
        match self.f.op(v) {
            Op::Bin(b, x, y) => self.bin(b, x, y, t),
            Op::Un(u, x) => self.un(u, x, t),
            Op::Conv(c, x) => self.conv(c, x, t),
            Op::Cmp(c, x, y) => self.compare(c, x, y),
            Op::Select(c, x, y) => {
                self.get_as(x, t);
                self.get_as(y, t);
                self.test(c);
                self.a.op(0x1b);
            }
            Op::Load(p, o) => {
                let o = self.address(p, o);
                self.load(t, o);
            }
            Op::HideWhatIsKnown(x) => self.get_as(x, t),
            _ => unreachable!(),
        }
    }
    fn step(&mut self, v: V) {
        let t = self.t(v);
        let wide = t == T::I64;
        match self.f.op(v) {
            Op::Int(_) | Op::Undef | Op::Global(..) | Op::Slot(..) | Op::Param(_) | Op::Gone | Op::SlotDone(_) | Op::Note(..) | Op::SecondResult(_) | Op::Fence => {}
            Op::Bin(..) | Op::Un(..) | Op::Conv(..) | Op::Cmp(..) | Op::Select(..) | Op::Load(..) | Op::HideWhatIsKnown(_) => {
                if self.slim[v as usize] && !self.fold[v as usize] {
                    self.make_narrow(v);
                    self.a.set(self.home(v));
                } else if self.long[v as usize] {
                    self.make_long(v);
                    self.a.set(self.home(v));
                } else if !self.fold[v as usize] {
                    self.make(v);
                    self.keep(v);
                }
            }
            Op::CheckedBin(b, signed, x, y, at) => {
                self.over(b, signed, x, y, Some(v));
                self.guard(match b { Bin::Add => 1, Bin::Sub => 2, _ => 3 }, at, None);
            }
            Op::Overflows(b, signed, x, y) => {
                self.over(b, signed, x, y, None);
                self.keep(v);
            }
            Op::StopIf(c, what, at) => match self.f.as_int(c) {
                Some(0) => {}
                Some(_) => self.stop(what, at, None),
                None => {
                    self.test(c);
                    self.guard(what, at, None);
                }
            },
            Op::StopUnlessLess(x, y, at) => {
                self.compare(Cc::GeU, x, y);
                self.guard(0, at, Some((x, y)));
            }
            Op::VolatileLoad(p) | Op::Atomic(At::Load, p, ..) => {
                let o = self.address(p, 0);
                self.load(t, o);
                self.keep(v);
            }
            Op::Store(p, o, x) => {
                if self.f.op(x) != Op::Undef {
                    let o = self.address(p, o);
                    self.get(x);
                    self.store(self.t(x), o);
                }
            }
            Op::VolatileStore(p, x) | Op::Atomic(At::Store, p, x, _) => {
                let o = self.address(p, 0);
                self.get(x);
                self.store(self.t(x), o);
            }
            // There is only one thread, so nothing comes in between.
            Op::Atomic(a, p, x, y) => {
                let o = self.address(p, 0);
                self.load(t, o);
                let old = self.spare(kind(t), 0);
                self.a.set(old);
                if a == At::Cas {
                    self.a.get(old);
                    self.low_as(x, t);
                    self.a.op(if wide { 0x51 } else { 0x46 });
                    self.a.b.extend([0x04, VOID]);
                }
                let o = self.address(p, 0);
                match a {
                    At::Add => {
                        self.a.get(old);
                        self.get_as(x, t);
                        self.a.op(if wide { 0x7c } else { 0x6a });
                    }
                    At::Cas => self.get_as(y, t),
                    _ => self.get_as(x, t),
                }
                self.store(t, o);
                if a == At::Cas {
                    self.a.op(0x0b);
                }
                self.a.get(old);
                self.keep(v);
            }
            Op::CopyApartOrSame(to, from, n) => self.copy(to, from, n),
            Op::CopyOverlapping(..) | Op::Fill(..) | Op::Compare(..) => unreachable!("these became calls"),
            Op::Call(c) => self.call(v, c),
            Op::Special(x, l) => self.special(v, x, l),
            Op::SpecialThatStays(X86SameAllThroughAFunction::FirstWordOfThisThread) => unreachable!("a web page has only one thread, and its `std` knows it"),
        }
    }
    fn copy(&mut self, to: V, from: V, n: u32) {
        if n > 128 {
            self.pointer(to);
            self.pointer(from);
            self.a.i32(n as i32);
            return self.a.b.extend([0xfc, 10, 0, 0]);
        }
        let mut at = 0;
        while at < n {
            let size = match n - at { 16.. => 16, 8.. => 8, 4.. => 4, 2.. => 2, _ => 1 };
            let q = self.address(to, at as i32);
            let p = self.address(from, at as i32);
            if size == 16 {
                self.a.vload(p);
                self.a.vstore(q);
            } else {
                self.load(T::int(size as u64), p);
                self.store(T::int(size as u64), q);
            }
            at += size;
        }
    }
    fn bin(&mut self, b: Bin, x: V, y: V, t: T) {
        let wide = t == T::I64;
        if t.is_float() {
            let double = t == T::F64;
            if let Bin::And | Bin::Or | Bin::Xor = b {
                let bits = if double { 0xbd } else { 0xbc };
                self.get(x);
                self.a.op(bits);
                self.get(y);
                self.a.op(bits);
                self.a.op(match b { Bin::And => 0x71, Bin::Or => 0x72, _ => 0x73 } + if double { 0x12 } else { 0 });
                return self.a.op(if double { 0xbf } else { 0xbe });
            }
            self.get(x);
            self.get(y);
            let first = if double { 0xa0 } else { 0x92 };
            return match b {
                Bin::Add => self.a.op(first),
                Bin::Sub => self.a.op(first + 1),
                Bin::Mul => self.a.op(first + 2),
                // The second one if either of them isn't a number.
                Bin::MinOrSecond | Bin::MaxOrSecond => {
                    self.get(x);
                    self.get(y);
                    self.a.op(if double { 0x63 } else { 0x5d } + (b == Bin::MaxOrSecond) as u8);
                    self.a.op(0x1b);
                }
                _ => self.a.op(first + 3),
            };
        }
        let more = if wide { 0x12 } else { 0 };
        match b {
            Bin::Add | Bin::Sub | Bin::Mul | Bin::And | Bin::Or | Bin::Xor => {
                self.get_as(x, t);
                self.get_as(y, t);
                self.a.op(match b { Bin::Add => 0x6a, Bin::Sub => 0x6b, Bin::Mul => 0x6c, Bin::And => 0x71, Bin::Or => 0x72, _ => 0x73 } + more);
            }
            Bin::DivS | Bin::RemS => {
                self.signed_as(x, t);
                self.signed_as(y, t);
                self.a.op(if b == Bin::DivS { 0x6d } else { 0x6f } + more);
            }
            Bin::DivU | Bin::RemU => {
                self.low_as(x, t);
                self.low_as(y, t);
                self.a.op(if b == Bin::DivU { 0x6e } else { 0x70 } + more);
            }
            Bin::Shl | Bin::ShrS | Bin::ShrU => {
                match b { Bin::Shl => self.get_as(x, t), Bin::ShrS => self.signed_as(x, t), _ => self.low_as(x, t) }
                self.shift(y, t);
                self.a.op(match b { Bin::Shl => 0x74, Bin::ShrS => 0x75, _ => 0x76 } + more);
            }
            Bin::Rol if t.size() >= 4 => {
                self.get_as(x, t);
                self.count(y, wide);
                self.a.op(0x77 + more);
            }
            Bin::Rol => {
                let bits = t.size() as i32 * 8;
                self.low_as(x, t);
                self.shift(y, t);
                self.a.op(0x74);
                self.low_as(x, t);
                self.a.i32(bits);
                self.shift(y, t);
                self.a.op(0x6b);
                self.a.op(0x76);
                self.a.op(0x72);
            }
            Bin::HighU | Bin::HighS if wide => {
                self.get_as(x, t);
                self.get_as(y, t);
                self.a.call(Need::Own(if b == Bin::HighU { Help::HighU } else { Help::HighS }));
            }
            Bin::HighU | Bin::HighS => {
                let signed = b == Bin::HighS;
                for v in [x, y] {
                    if signed { self.signed_as(v, t) } else { self.low_as(v, t) }
                    self.a.op(if signed { 0xac } else { 0xad });
                }
                self.a.op(0x7e);
                self.a.i64(t.size() as i64 * 8);
                self.a.op(0x88);
                self.a.op(0xa7);
            }
            Bin::MinOrSecond | Bin::MaxOrSecond | Bin::LeastU | Bin::MostU | Bin::LeastS | Bin::MostS | Bin::MulHalvesU | Bin::MulHalvesS | Bin::AllOnesIfSame | Bin::AllOnesIfMoreS => unreachable!("only for fractions, or for many at once"),
        }
    }
    /// By how many bits, which is never more than there are.
    fn shift(&mut self, y: V, t: T) {
        self.count(y, t == T::I64);
        if t.size() < 4 {
            self.a.i32(t.size() as i32 * 8 - 1);
            self.a.op(0x71);
        }
    }
    /// Leaves whether it doesn't fit, and puts the result in its place if there is one.
    fn over(&mut self, b: Bin, signed: bool, x: V, y: V, to: Option<V>) {
        let t = self.t(together(self.f, x, y));
        // What is known comes second.
        let turn = b != Bin::Sub && self.f.as_int(x).is_some() && self.f.as_int(y).is_none();
        let (x, y) = if turn { (y, x) } else { (x, y) };
        let o = match b { Bin::Add => 0x6a, Bin::Sub => 0x6b, _ => 0x6c };
        if t.size() < 4 {
            for v in [x, y] {
                if signed { self.signed_as(v, t) } else { self.low_as(v, t) }
            }
            self.a.op(o);
            let r = self.spare(I32, 1);
            self.a.tee(r);
            self.a.get(r);
            if signed {
                self.extend(t);
            } else {
                self.a.i32(if t == T::I8 { 0xff } else { 0xffff });
                self.a.op(0x71);
            }
            self.a.op(0x47);
            if let Some(v) = to {
                self.a.get(r);
                self.keep(v);
            }
            return;
        }
        let wide = t == T::I64;
        let more = if wide { 0x12 } else { 0 };
        let long = to.is_some_and(|v| self.long[v as usize]);
        let known = self.f.as_int(y).map(|n| sign(n, t));
        if wide || !signed && b != Bin::Mul || !long && known.is_some_and(|n| b != Bin::Mul || n > 0) {
            // What is looked at doesn't need the result with more bits.
            let r = match to { Some(v) if !long => self.home(v), _ => self.spare(kind(t), 1) };
            self.get_as(x, t);
            self.get_as(y, t);
            self.a.op(o + more);
            self.a.set(r);
            if long {
                self.a.get(r);
                self.a.op(0xac);
                self.a.set(self.home(to.unwrap()));
            }
            let less = if wide { 0x53 } else { 0x48 };
            return match (b, signed, known) {
                (Bin::Mul, ..) => self.spills(signed, x, y, t),
                // It has to become more, or less.
                (_, true, Some(n)) => {
                    self.a.get(r);
                    self.get_as(x, t);
                    self.a.op(less + if (n < 0) == (b == Bin::Add) { 2 } else { 0 });
                }
                (_, true, None) => {
                    // It has another sign than the first, which has that of the second when adding, and not when taking away.
                    self.get_as(x, t);
                    self.a.get(r);
                    self.a.op(0x85);
                    self.get_as(y, t);
                    if b == Bin::Add { self.a.get(r) } else { self.get_as(x, t) }
                    self.a.op(0x85);
                    self.a.op(0x83);
                    self.a.i64(0);
                    self.a.op(0x53);
                }
                (_, false, _) => {
                    if b == Bin::Add { self.a.get(r) } else { self.get_as(x, t) }
                    self.get_as(if b == Bin::Add { x } else { y }, t);
                    self.a.op(less + 1);
                }
            };
        }
        for v in [x, y] {
            if signed { self.get_long(v) } else {
                self.get_as(v, t);
                self.a.op(0xad);
            }
        }
        self.a.op(o + 0x12);
        let r = if long && signed { self.home(to.unwrap()) } else { self.spare(I64, 1) };
        self.a.set(r);
        if let (Some(v), false) = (to, long && signed) {
            self.a.get(r);
            self.a.op(0xa7);
            self.keep(v);
        }
        self.a.get(r);
        if signed {
            self.a.get(r);
            self.a.op(0xc4);
            self.a.op(0x52);
        } else {
            self.a.i64(0xffff_ffff);
            self.a.op(0x56);
        }
    }
    /// Whether the product has more bits: two of 64, or one that is known and above zero.
    fn spills(&mut self, signed: bool, x: V, y: V, t: T) {
        let wide = t == T::I64;
        let above = if wide { 0x56 } else { 0x4b };
        self.get_as(x, t);
        match self.f.as_int(y).map(|n| sign(n, t)) {
            Some(n) if n > 0 && signed => {
                let end = i64::MAX >> (64 - t.size() * 8);
                let (least, most) = ((-end - 1) / n, end / n);
                self.a.int(wide, least);
                self.a.op(if wide { 0x7d } else { 0x6b });
                self.a.int(wide, most.wrapping_sub(least));
                self.a.op(above);
            }
            Some(n) if n != 0 && !signed => {
                self.a.int(wide, (cut(-1, t) / cut(n, t)) as i64);
                self.a.op(above);
            }
            _ => {
                // Mostly both have at most 32 bits. A call for that would take the registers from all that is around it.
                if signed {
                    self.a.i64(1 << 31);
                    self.a.op(0x7c);
                }
                self.get_as(y, T::I64);
                if signed {
                    self.a.i64(1 << 31);
                    self.a.op(0x7c);
                }
                self.a.op(0x84);
                self.a.i64(32);
                self.a.op(0x88);
                self.a.i64(0);
                self.a.op(0x52);
                self.a.b.extend([0x04, I32]);
                self.get_as(x, T::I64);
                self.get_as(y, T::I64);
                self.a.call(Need::Own(if signed { Help::SpillsS } else { Help::SpillsU }));
                self.a.op(0x05);
                self.a.i32(0);
                self.a.op(0x0b);
            }
        }
    }
    fn un(&mut self, u: Un, x: V, t: T) {
        let from = self.t(x);
        if t.is_float() {
            let first = if t == T::F64 { 0x99 } else { 0x8b };
            self.get(x);
            return self.a.op(first + match u { Un::Neg => 1, Un::Round(0) => 5, Un::Round(1) => 3, Un::Round(2) => 2, Un::Round(_) => 4, Un::Sqrt => 6, _ => unreachable!() });
        }
        let wide = from == T::I64;
        let bits = from.size() as i32 * 8;
        match u {
            Un::Neg => {
                self.a.int(wide, 0);
                self.get(x);
                self.a.op(if wide { 0x7d } else { 0x6b });
            }
            Un::Not => {
                self.get(x);
                self.a.int(wide, -1);
                self.a.op(if wide { 0x85 } else { 0x73 });
            }
            Un::Swap if wide => {
                self.get(x);
                self.a.call(Need::Own(Help::Swap));
            }
            Un::Swap if bits == 32 => {
                for (by, mask) in [(8, 0x00ff_00ff), (24, 0xff00_ff00u32 as i32)] {
                    self.get(x);
                    self.a.i32(by);
                    self.a.op(0x77);
                    self.a.i32(mask);
                    self.a.op(0x71);
                }
                self.a.op(0x72);
            }
            Un::Swap => {
                self.get(x);
                self.a.i32(8);
                self.a.op(0x74);
                self.low(x);
                self.a.i32(8);
                self.a.op(0x76);
                self.a.op(0x72);
            }
            Un::Ones | Un::Leading => {
                self.low(x);
                self.a.op(if u == Un::Ones { 0x69 } else { 0x67 } + if wide { 0x12 } else { 0 });
                if u == Un::Leading && bits < 32 {
                    self.a.i32(32 - bits);
                    self.a.op(0x6b);
                }
            }
            Un::Trailing => {
                self.get(x);
                if bits < 32 {
                    self.a.i32(1 << bits);
                    self.a.op(0x72);
                }
                self.a.op(if wide { 0x7a } else { 0x68 });
            }
            _ => unreachable!(),
        }
        match (wide, t == T::I64) {
            (true, false) => self.a.op(0xa7),
            (false, true) => self.a.op(0xad),
            _ => {}
        }
    }
    fn conv(&mut self, c: Conv, x: V, t: T) {
        let from = self.t(x);
        match c {
            Conv::ZeroExtend | Conv::SignExtend => {
                let signed = c == Conv::SignExtend;
                if signed && from == T::I32 && t == T::I64 {
                    return self.get_long(x);
                }
                if signed { self.signed_as(x, from) } else { self.low(x) }
                if t == T::I64 && from != T::I64 {
                    self.a.op(if signed { 0xac } else { 0xad });
                }
            }
            Conv::Cut => self.narrow(x),
            Conv::SignedToFloat => {
                self.signed_as(x, from);
                self.a.op(match (from == T::I64, t == T::F64) { (false, false) => 0xb2, (true, false) => 0xb4, (false, true) => 0xb7, (true, true) => 0xb9 });
            }
            // What doesn't fit becomes the smallest number, as on x86-64.
            Conv::FloatToSigned => {
                let (wide, double) = (t == T::I64, from == T::F64);
                self.get(x);
                self.a.b.extend([0xfc, match (double, wide) { (false, false) => 0, (true, false) => 2, (false, true) => 4, (true, true) => 6 }]);
                self.a.int(wide, if wide { i64::MIN } else { i32::MIN as i64 });
                let end = if wide { 9223372036854775808.0f64 } else { 2147483648.0 };
                self.get(x);
                if double {
                    self.a.op(0x44);
                    self.a.b.extend(end.to_le_bytes());
                } else {
                    self.a.op(0x43);
                    self.a.b.extend((end as f32).to_le_bytes());
                }
                self.a.op(if double { 0x63 } else { 0x5d });
                self.a.op(0x1b);
            }
            Conv::FloatToFloat => {
                self.get(x);
                self.a.op(if t == T::F64 { 0xbb } else { 0xb6 });
            }
            Conv::InEach => unreachable!("only made for other machines"),
            Conv::SameBits => {
                self.get(x);
                match (from, t) {
                    (T::F32, T::I32) => self.a.op(0xbc),
                    (T::F64, T::I64) => self.a.op(0xbd),
                    (T::I32, T::F32) => self.a.op(0xbe),
                    (T::I64, T::F64) => self.a.op(0xbf),
                    _ => debug_assert_eq!(kind(from), kind(t)),
                }
            }
        }
    }
    fn call(&mut self, v: V, c: u32) {
        let f = self.f;
        let c = &f.calls[c as usize];
        let args: Vec<V> = c.args.iter().copied().filter(|a| f.t(*a) != T::No).collect();
        let sig = (kinds(args.iter().map(|a| f.t(*a))), kinds([c.rets.0, c.rets.1].into_iter()));
        let border = foreign(c);
        for a in &args {
            self.get(*a);
            if border && f.t(*a) == T::I64 {
                self.a.call(Need::Own(Help::Outside));
            }
        }
        match c.to {
            Callee::Global(g) => {
                if border {
                    self.imports.push((g, outside(&sig)));
                }
                self.a.call(Need::Fn(g));
            }
            Callee::Ptr(p) => {
                self.narrow(p);
                self.a.op(0x11);
                self.a.need(Need::Type(sig));
                self.a.op(0);
            }
        }
        if c.rets.1 != T::No {
            match self.second.get(&v).copied() {
                Some(s) => self.keep(s),
                None => self.a.op(0x1a),
            }
        }
        if c.rets.0 != T::No {
            if border && c.rets.0 == T::I64 {
                self.a.op(0xad);
            }
            self.keep(v);
        }
    }
    fn special(&mut self, v: V, x: X86, l: u32) {
        let l = &self.f.args_of_special[l as usize];
        match x {
            X86::Trap => self.a.op(0),
            X86::Pause => {}
            X86::WhichOf16AreSame => {
                for p in l {
                    let o = self.address(*p, 0);
                    self.a.vload(o);
                }
                self.a.simd(35);
                self.a.simd(100);
                self.keep(v);
            }
            X86::Are64Same => {
                for k in 0..4 {
                    for p in l {
                        let o = self.address(*p, k * 16);
                        self.a.vload(o);
                    }
                    self.a.simd(81);
                    if k > 0 {
                        self.a.simd(80);
                    }
                }
                self.a.simd(83);
                self.a.op(0x45);
                self.keep(v);
            }
            X86::AnyHighBitOf64 => {
                for k in 0..4 {
                    let o = self.address(l[0], k * 16);
                    self.a.vload(o);
                    if k > 0 {
                        self.a.simd(80);
                    }
                }
                self.a.simd(100);
                self.a.i32(0);
                self.a.op(0x47);
                self.keep(v);
            }
            X86::RepMovs => {
                self.pointer(l[0]);
                self.pointer(l[1]);
                self.count(l[2], false);
                self.a.b.extend([0xfc, 10, 0, 0]);
            }
            X86::RepStos => {
                self.pointer(l[0]);
                // The same byte eight times.
                self.count(l[1], false);
                self.count(l[2], false);
                self.a.i32(3);
                self.a.op(0x74);
                self.a.b.extend([0xfc, 11, 0]);
            }
            X86::GrowWebMemory => {
                self.count(l[0], false);
                self.a.op(0x40);
                self.a.op(0);
                self.a.op(0xac);
                self.keep(v);
            }
            _ => panic!("a web page has nothing like {x:?}"),
        }
    }
}

/// What the page sees of a signature: its numbers have at most 32 bits, or are fractions.
pub fn outside(s: &Wants) -> Wants {
    let cut = |l: &Vec<u8>| l.iter().map(|k| if *k == I64 { I32 } else { *k }).collect();
    (cut(&s.0), cut(&s.1))
}

// ---- A program as a whole ----

/// The table of checks, and the names in it.
pub const TABLE: Gid = u32::MAX;
pub const SAID: Gid = u32::MAX - 1;
/// One of our own functions. `failed` is called when a check fails.
pub fn help(h: Help, failed: Gid) -> (Wants, Vec<u8>, Asm) {
    let mut a = Asm::default();
    let (x, y) = (0, 1);
    let two = |r| (vec![I64, I64], vec![r]);
    // x's part above 32 bits, or below.
    let part = |a: &mut Asm, v: u32, high: Option<u8>| {
        a.get(v);
        match high {
            Some(o) => {
                a.i64(32);
                a.op(o);
            }
            None => {
                a.i64(0xffff_ffff);
                a.op(0x83);
            }
        }
    };
    let out = match h {
        // By parts of 32 bits, as on paper.
        Help::HighU | Help::HighS => {
            let up = if h == Help::HighS { 0x87 } else { 0x88 };
            let (t, w) = (2, 3);
            // t = xh * yl + (xl * yl >> 32)
            part(&mut a, x, Some(up));
            part(&mut a, y, None);
            a.op(0x7e);
            part(&mut a, x, None);
            part(&mut a, y, None);
            a.op(0x7e);
            a.i64(32);
            a.op(0x88);
            a.op(0x7c);
            a.set(t);
            // w = xl * yh + low(t)
            part(&mut a, x, None);
            part(&mut a, y, Some(up));
            a.op(0x7e);
            part(&mut a, t, None);
            a.op(0x7c);
            a.set(w);
            // xh * yh + high(t) + high(w)
            part(&mut a, x, Some(up));
            part(&mut a, y, Some(up));
            a.op(0x7e);
            part(&mut a, t, Some(up));
            a.op(0x7c);
            part(&mut a, w, Some(up));
            a.op(0x7c);
            (two(I64), vec![I64, I64])
        }
        Help::SpillsU => {
            a.get(x);
            a.get(y);
            a.call(Need::Own(Help::HighU));
            a.i64(0);
            a.op(0x52);
            (two(I32), vec![])
        }
        Help::SpillsS => {
            // What is above has to be nothing but the sign of what is below.
            a.get(x);
            a.get(y);
            a.call(Need::Own(Help::HighS));
            a.get(x);
            a.get(y);
            a.op(0x7e);
            a.i64(63);
            a.op(0x87);
            a.op(0x52);
            (two(I32), vec![])
        }
        Help::Swap => {
            let half = |a: &mut Asm, mask: i64, by: i64| {
                // x = (x & mask) << by | (x >> by) & mask
                a.get(x);
                a.i64(mask);
                a.op(0x83);
                a.i64(by);
                a.op(0x86);
                a.get(x);
                a.i64(by);
                a.op(0x88);
                a.i64(mask);
                a.op(0x83);
                a.op(0x84);
            };
            half(&mut a, 0x00ff_00ff_00ff_00ff, 8);
            a.set(x);
            half(&mut a, 0x0000_ffff_0000_ffff, 16);
            a.i64(32);
            a.op(0x89);
            ((vec![I64], vec![I64]), vec![])
        }
        // The table of checks: what, where in the text its file's name is, how long that is, and the line.
        Help::Fail | Help::FailIndex => {
            let more = h == Help::FailIndex;
            let field = |a: &mut Asm, o: i64| {
                a.get(0);
                a.i32(4);
                a.op(0x74);
                a.op(0xad);
                a.op(0x42);
                a.need(Need::At(TABLE, o));
                a.op(0x7c);
                a.op(0xa7);
                a.mem(0x28, 0, 0);
            };
            field(&mut a, 0);
            for k in [1, 2] {
                if more { a.get(k) } else { a.i64(0) }
            }
            field(&mut a, 4);
            a.op(0xad);
            a.op(0x42);
            a.need(Need::At(SAID, 0));
            a.op(0x7c);
            field(&mut a, 8);
            a.op(0xad);
            field(&mut a, 12);
            a.call(Need::Fn(failed));
            a.op(0);
            ((if more { vec![I32, I64, I64] } else { vec![I32] }, vec![]), vec![])
        }
        Help::Outside => {
            part(&mut a, 0, Some(0x88));
            a.op(0x50);
            a.op(0x45);
            a.op(0x04);
            a.op(0x40);
            a.op(0);
            a.op(0x0b);
            a.get(0);
            a.op(0xa7);
            ((vec![I64], vec![I32]), vec![])
        }
    };
    a.op(0x0b);
    (out.0, out.1, a)
}
pub fn section(o: &mut Vec<u8>, id: u8, count: Option<usize>, body: Vec<u8>) {
    let mut all = vec![];
    if let Some(n) = count {
        leb(&mut all, n as u64);
    }
    all.extend(body);
    o.push(id);
    leb(o, all.len() as u64);
    o.extend(all);
}
pub fn words(o: &mut Vec<u8>, s: &str) {
    leb(o, s.len() as u64);
    o.extend(s.as_bytes());
}
pub fn signatures(o: &mut Vec<u8>, types: &[Wants]) {
    let mut b = vec![];
    for (p, r) in types {
        b.push(0x60);
        for l in [p, r] {
            leb(&mut b, l.len() as u64);
            b.extend(l);
        }
    }
    section(o, 1, Some(types.len()), b);
}
/// What a function does, after what it keeps.
pub fn body(o: &mut Vec<u8>, locals: &[u8], bytes: Vec<u8>) {
    let mut all = vec![];
    let mut runs: Vec<(u64, u8)> = vec![];
    for k in locals {
        match runs.last_mut() {
            Some(r) if r.1 == *k => r.0 += 1,
            _ => runs.push((1, *k)),
        }
    }
    leb(&mut all, runs.len() as u64);
    for (n, k) in runs {
        leb(&mut all, n);
        all.push(k);
    }
    all.extend(bytes);
    leb(o, all.len() as u64);
    o.extend(all);
}

/// One function for a program that runs already, as `run`. It takes the memory, the table and the stack from there, and only calls what
/// is in the table. `at` says where constants are.
pub fn joins(c: &Code, at: impl Fn(Gid) -> i64) -> Vec<u8> {
    assert!(c.sites.is_empty() && c.imports.is_empty(), "nothing here can stop the program or ask the page");
    let mut types: Vec<Wants> = vec![];
    let mut type_of = |s: &Wants| types.iter().position(|t| t == s).unwrap_or_else(|| {
        types.push(s.clone());
        types.len() - 1
    }) as u64;
    let own = c.needs.iter().any(|n| matches!(n.1, Need::Own(_)));
    let helps: Vec<(Wants, Vec<u8>, Asm)> = HELP.iter().filter(|h| own && !matches!(h, Help::Fail | Help::FailIndex)).map(|h| help(*h, 0)).collect();
    let (mut bodies, mut sigs) = (vec![], vec![]);
    let all = [(&c.sig, &c.locals, &c.bytes, &c.needs)].into_iter().chain(helps.iter().map(|(s, l, a)| (s, l, &a.b, &a.needs)));
    for (s, locals, bytes, needs) in all {
        sigs.push(type_of(s));
        let (mut b, mut from) = (Vec::with_capacity(bytes.len() + needs.len() * 3), 0);
        for (o, n) in needs {
            b.extend(&bytes[from..*o as usize]);
            from = *o as usize;
            match n {
                Need::Own(h) => leb(&mut b, 1 + HELP.iter().filter(|x| !matches!(x, Help::Fail | Help::FailIndex)).position(|x| x == h).unwrap() as u64),
                Need::Type(s) => leb(&mut b, type_of(s)),
                Need::At(g, o) => sleb(&mut b, at(*g) + o),
                n => unreachable!("{n:?} is only in a whole program"),
            }
        }
        b.extend(&bytes[from..]);
        body(&mut bodies, locals, b);
    }
    let mut o = b"\0asm\x01\0\0\0".to_vec();
    signatures(&mut o, &types);
    let mut b = vec![];
    for (name, what) in [("memory", &[2, 0, 0][..]), ("table", &[1, 0x70, 0, 0]), ("stack", &[3, I32, 1])] {
        words(&mut b, "program");
        words(&mut b, name);
        b.extend(what);
    }
    section(&mut o, 2, Some(3), b);
    let mut b = vec![];
    sigs.iter().for_each(|s| leb(&mut b, *s));
    section(&mut o, 3, Some(sigs.len()), b);
    let mut b = vec![];
    words(&mut b, "run");
    b.extend([0, 0]);
    section(&mut o, 7, Some(1), b);
    section(&mut o, 10, Some(sigs.len()), bodies);
    o
}
