use crate::{outer, regs::{at_the_start_of_which_blocks_each_is_needed, slots_without_registers}};
use frde_base::*;
use frde_ir::*;

// WHY: an instruction adds its own offset without going around at 32 bits, so a start below 0 stops the program. Only an address below this could have one, and only
// the very end of the stack is there.
const OFFSETS_IN_THE_INSTRUCTION_END_AT: i64 = 1 << 16;

pub type Wants = (Vec<u8>, Vec<u8>);
#[derive(Clone, PartialEq, Debug)]
pub enum Need {
    Fn(Gid),
    Own(OwnFunction),
    Type(Wants),
    AddressOrPlaceInTheTable(Gid, i64),
    NumberOfACheck(u32),
    PlaceToNoteThatItRan(B),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum OwnFunction {
    HighU,
    HighS,
    ProductDoesNotFitU,
    ProductDoesNotFitS,
    Swap,
    Fail,
    FailIndex,
    CutTo32BitsOrStop,
}
pub const OWN_FUNCTIONS: [OwnFunction; 8] = [OwnFunction::HighU, OwnFunction::HighS, OwnFunction::ProductDoesNotFitU, OwnFunction::ProductDoesNotFitS, OwnFunction::Swap, OwnFunction::Fail, OwnFunction::FailIndex, OwnFunction::CutTo32BitsOrStop];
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
    pub fn guess_how_much_of_the_browsers_stack_it_takes(&self) -> u32 {
        128 + 8 * (self.sig.0.len() + self.locals.len()) as u32
    }
    pub fn leads(&self) -> impl Iterator<Item = Gid> + '_ {
        self.needs.iter().filter_map(|n| match n.1 { Need::Fn(g) | Need::AddressOrPlaceInTheTable(g, _) => Some(g), _ => None })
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
#[derive(Default)]
pub struct Asm {
    pub b: Vec<u8>,
    pub needs: Vec<(u32, Need)>,
    start_end_and_local_of_the_last_set: (usize, usize, u32),
}
impl Asm {
    pub fn op(&mut self, o: u8) {
        self.b.push(o);
    }
    pub fn get(&mut self, l: u32) {
        if self.start_end_and_local_of_the_last_set.1 == self.b.len() && self.start_end_and_local_of_the_last_set.2 == l && self.start_end_and_local_of_the_last_set.0 < self.start_end_and_local_of_the_last_set.1 {
            self.b[self.start_end_and_local_of_the_last_set.0] = 0x22;
            return self.start_end_and_local_of_the_last_set = (0, 0, 0);
        }
        self.op(0x20);
        leb(&mut self.b, l as u64);
    }
    pub fn set(&mut self, l: u32) {
        let at = self.b.len();
        self.op(0x21);
        leb(&mut self.b, l as u64);
        self.start_end_and_local_of_the_last_set = (at, self.b.len(), l);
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
    pub fn with_16_bytes(&mut self, n: u32) {
        self.op(0xfd);
        leb(&mut self.b, n as u64);
    }
    pub fn vload(&mut self, off: u32) {
        self.with_16_bytes(0);
        self.op(0);
        leb(&mut self.b, off as u64);
    }
    pub fn vstore(&mut self, off: u32) {
        self.with_16_bytes(11);
        self.op(0);
        leb(&mut self.b, off as u64);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    OutTo(B),
    BackTo(B),
    Other,
}
struct WhereValuesAre {
    made_where_used: Vec<bool>,
    looked_at_once: Vec<bool>,
    only_low_32_bits: Vec<bool>,
    kept_in_64_bits_with_its_sign: Vec<bool>,
    local: Vec<u32>,
    locals: Vec<u8>,
}
fn what_it_needs_all_bits_of(f: &Func, v: V, only_low_32_bits: bool, to: &mut dyn FnMut(V)) {
    let small = f.t(v) != T::I64;
    match f.op(v) {
        Op::Load(..) | Op::VolatileLoad(_) | Op::CopyApartOrSame(..) | Op::Special(..) | Op::SecondResult(_) | Op::Conv(Conv::Cut, _) => {}
        Op::Store(_, _, x) | Op::VolatileStore(_, x) => to(x),
        Op::Atomic(_, _, x, y) => [x, y].into_iter().filter(|v| *v != NONE).for_each(to),
        Op::Bin(..) if small => {}
        Op::Bin(b, _x, y) if only_low_32_bits && low_32_bits_only_come_from_low_32_bits(f, b, y) => {}
        Op::Select(c, x, y) => {
            to(c);
            if !small && !only_low_32_bits {
                to(x);
                to(y);
            }
        }
        Op::HideWhatIsKnown(x) => {
            if !small && !only_low_32_bits {
                to(x);
            }
        }
        Op::Cmp(_, x, y) | Op::CheckedBin(_, _, x, y, _) | Op::Overflows(_, _, x, y) if f.t(the_one_that_says_the_type(f, x, y)) != T::I64 => {}
        _ => f.uses(v, to),
    }
}
fn low_32_bits_only_come_from_low_32_bits(f: &Func, b: Bin, y: V) -> bool {
    matches!(b, Bin::Add | Bin::Sub | Bin::Mul | Bin::And | Bin::Or | Bin::Xor) || b == Bin::Shl && f.as_int(y).is_some_and(|n| (0..32).contains(&n))
}
fn the_one_that_says_the_type(f: &Func, x: V, y: V) -> V {
    if f.as_int(x).is_some() { y } else { x }
}
fn is_outside_of_the_program(c: &Call) -> bool {
    matches!(c.to, Callee::Global(g) if outer().is_some_and(|o| (o.is_outside_of_the_program)(g)))
}
fn looks_at_each_no_more_than_once(f: &Func, v: V) -> bool {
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
#[derive(Clone, Copy)]
struct Made {
    at: u32,
    first_that_reads_memory: u32,
    steps_in_it: u32,
}
fn where_values_are(f: &Func, order: &[B], second: &Map<V, V>) -> WhereValuesAre {
    let n = f.all.len();
    let mut uses = vec![0u32; n];
    for b in order {
        let x = &f.blocks[*b as usize];
        for i in &x.all {
            f.uses(*i, &mut |v| uses[v as usize] += 1);
        }
        x.end.uses(&mut |v| uses[v as usize] += 1);
    }
    let (mut made_where_used, mut looked_at_once) = (vec![false; n], vec![false; n]);
    let not_in_this_block = Made { at: NONE, first_that_reads_memory: NONE, steps_in_it: 0 };
    let mut made = vec![not_in_this_block; n];
    for b in order {
        let x = &f.blocks[*b as usize];
        let mut memory_is_the_same_from = 0;
        for (at, i) in x.all.iter().enumerate() {
            let at = at as u32;
            let mut mine = Made { at, first_that_reads_memory: if matches!(f.op(*i), Op::Load(..)) { at } else { NONE }, steps_in_it: 1 };
            if looks_at_each_no_more_than_once(f, *i) {
                f.uses(*i, &mut |v| {
                    looked_at_once[v as usize] = uses[v as usize] == 1;
                    let it = made[v as usize];
                    if it.at != NONE && uses[v as usize] == 1 && it.first_that_reads_memory >= memory_is_the_same_from && it.steps_in_it + mine.steps_in_it < 200 {
                        made_where_used[v as usize] = true;
                        mine.first_that_reads_memory = mine.first_that_reads_memory.min(it.first_that_reads_memory);
                        mine.steps_in_it += it.steps_in_it;
                    }
                });
            }
            match f.op(*i) {
                Op::Bin(..) | Op::Un(..) | Op::Conv(..) | Op::Cmp(..) | Op::Select(..) | Op::Load(..) | Op::HideWhatIsKnown(_) => made[*i as usize] = mine,
                Op::CheckedBin(..) | Op::Overflows(..) | Op::StopIf(..) | Op::StopUnlessLess(..) | Op::SecondResult(_) => {}
                _ => memory_is_the_same_from = at + 1,
            }
        }
        if !matches!(x.end, End::Switch(..)) {
            x.end.uses(&mut |v| looked_at_once[v as usize] = uses[v as usize] == 1);
            x.end.uses(&mut |v| made_where_used[v as usize] |= made[v as usize].at != NONE && uses[v as usize] == 1 && made[v as usize].first_that_reads_memory >= memory_is_the_same_from);
        }
        x.all.iter().for_each(|i| made[*i as usize] = not_in_this_block);
    }

    let mut what_each_param_can_be: Map<V, Vec<V>> = Map::default();
    for b in order {
        for t in f.blocks[*b as usize].end.targets() {
            for (p, a) in f.blocks[t.b as usize].params.iter().zip(&t.args) {
                what_each_param_can_be.entry(*p).or_default().push(*a);
            }
        }
    }
    let mut only_low_32_bits: Vec<bool> = (0..n as V).map(|v| f.t(v) == T::I64 && !matches!(f.op(v), Op::Int(_) | Op::Undef | Op::CheckedBin(..))).collect();
    f.blocks[0].params.iter().for_each(|p| only_low_32_bits[*p as usize] = false);
    let mut wide: Vec<V> = vec![];
    for b in order {
        let x = &f.blocks[*b as usize];
        x.all.iter().for_each(|i| what_it_needs_all_bits_of(f, *i, only_low_32_bits[*i as usize], &mut |v| wide.push(v)));
        match &x.end {
            End::If(c, ..) | End::Switch(c, ..) => wide.push(*c),
            End::Return(l) => wide.extend(l),
            _ => {}
        }
    }
    wide.extend(f.blocks[0].params.iter().filter_map(|p| what_each_param_can_be.get(p)).flatten());
    while let Some(v) = wide.pop() {
        if std::mem::replace(&mut only_low_32_bits[v as usize], false) {
            match f.op(v) {
                Op::Param(_) => wide.extend(what_each_param_can_be.get(&v).into_iter().flatten()),
                _ => what_it_needs_all_bits_of(f, v, false, &mut |x| wide.push(x)),
            }
        }
    }

    let mut wanted_in_64_bits_with_its_sign = vec![0u32; n];
    for b in order {
        for i in &f.blocks[*b as usize].all {
            match f.op(*i) {
                Op::CheckedBin(_, true, x, y, _) | Op::Overflows(_, true, x, y) => [x, y].iter().for_each(|v| wanted_in_64_bits_with_its_sign[*v as usize] += 1),
                Op::Conv(Conv::SignExtend, x) if !only_low_32_bits[*i as usize] && f.t(*i) == T::I64 => wanted_in_64_bits_with_its_sign[x as usize] += 1,
                _ => {}
            }
        }
    }
    let mut kept_in_64_bits_with_its_sign: Vec<bool> = (0..n).map(|v| f.t(v as V) == T::I32 && !made_where_used[v] && !f.op(v as V).has_no_block() && wanted_in_64_bits_with_its_sign[v] > 0 && wanted_in_64_bits_with_its_sign[v] * 2 >= uses[v]).collect();
    f.blocks[0].params.iter().for_each(|p| kept_in_64_bits_with_its_sign[*p as usize] = false);

    let mut number_in_all = vec![NONE; n];
    let mut all: Vec<V> = vec![];
    let mut needed_from_to: Vec<(u32, u32)> = vec![(u32::MAX, 0); n];
    let mut block_it_is_from: Vec<B> = vec![NONE; n];
    let mut start_and_end = vec![(0, 0); f.blocks.len()];
    let mut at = 0;
    fn ask_for_what_is_read(f: &Func, made_where_used: &[bool], v: V, to: &mut dyn FnMut(V)) {
        match f.op(v) {
            Op::Int(_) | Op::Undef | Op::Global(..) | Op::Slot(..) => {}
            _ if made_where_used[v as usize] => f.uses(v, &mut |x| ask_for_what_is_read(f, made_where_used, x, to)),
            _ => to(v),
        }
    }
    let grow = |r: &mut (u32, u32), at: u32| *r = (r.0.min(at), r.1.max(at));
    for b in order {
        let x = &f.blocks[*b as usize];
        start_and_end[*b as usize].0 = at;
        for p in &x.params {
            block_it_is_from[*p as usize] = *b;
            grow(&mut needed_from_to[*p as usize], at);
        }
        at += 1;
        for i in &x.all {
            at += 2;
            if let Some(s) = second.get(i) {
                block_it_is_from[*s as usize] = *b;
                grow(&mut needed_from_to[*s as usize], at + 1);
            }
            if made_where_used[*i as usize] || f.t(*i) == T::No || matches!(f.op(*i), Op::SecondResult(_)) {
                continue;
            }
            block_it_is_from[*i as usize] = *b;
            // WHY: a `CheckedBin` looks at what went in again after its result is there, so that can't go where these are.
            grow(&mut needed_from_to[*i as usize], if matches!(f.op(*i), Op::CheckedBin(..)) { at } else { at + 1 });
        }
        at += 2;
        start_and_end[*b as usize].1 = at;
        at += 1;
    }
    let mut note_if_from_another_block = |v: V, b: B| {
        if block_it_is_from[v as usize] != b && number_in_all[v as usize] == NONE {
            number_in_all[v as usize] = all.len() as u32;
            all.push(v);
        }
    };
    for b in order {
        let x = &f.blocks[*b as usize];
        let mut at = start_and_end[*b as usize].0 + 1;
        for i in &x.all {
            at += 2;
            if made_where_used[*i as usize] || matches!(f.op(*i), Op::SecondResult(_)) {
                continue;
            }
            f.uses(*i, &mut |v| ask_for_what_is_read(f, &made_where_used, v, &mut |v| {
                grow(&mut needed_from_to[v as usize], at);
                note_if_from_another_block(v, *b);
            }));
        }
        x.end.uses(&mut |v| ask_for_what_is_read(f, &made_where_used, v, &mut |v| {
            grow(&mut needed_from_to[v as usize], at + 2);
            note_if_from_another_block(v, *b);
        }));
    }
    let mut wants = vec![];
    for b in order {
        let x = &f.blocks[*b as usize];
        let mut need = |v: V| ask_for_what_is_read(f, &made_where_used, v, &mut |v| {
            if block_it_is_from[v as usize] != *b {
                wants.push((number_in_all[v as usize], *b));
            }
        });
        for i in x.all.iter().filter(|i| !made_where_used[**i as usize] && !matches!(f.op(**i), Op::SecondResult(_))) {
            f.uses(*i, &mut need);
        }
        x.end.uses(&mut need);
    }
    let before = LeadingTo::new(f, order);
    at_the_start_of_which_blocks_each_is_needed(&before, wants, |k| block_it_is_from[all[k as usize] as usize], |k, b| {
        let needed_from_to = &mut needed_from_to[all[k as usize] as usize];
        grow(needed_from_to, start_and_end[b as usize].0);
        before[b as usize].iter().for_each(|q| grow(needed_from_to, start_and_end[*q as usize].1));
    });

    let mut todo: Vec<V> = (0..n as V).filter(|v| needed_from_to[*v as usize].0 != u32::MAX && f.t(*v) != T::No).collect();
    let mut param_it_becomes: Map<V, V> = Map::default();
    what_each_param_can_be.iter().for_each(|(p, l)| l.iter().for_each(|a| { param_it_becomes.insert(*a, *p); }));
    let (mut local, mut locals) = (vec![NONE; n], vec![]);
    let mut free: Map<u8, std::collections::BTreeSet<u32>> = Map::default();
    let mut busy = std::collections::BinaryHeap::new();
    let kind_of = |v: V| if only_low_32_bits[v as usize] { I32 } else if kept_in_64_bits_with_its_sign[v as usize] { I64 } else { kind(f.t(v)) };
    for v in &f.blocks[0].params {
        // WHY: WebAssembly puts what a function is given into its first locals, in order.
        local[*v as usize] = locals.len() as u32;
        busy.push(std::cmp::Reverse((needed_from_to[*v as usize].1, locals.len() as u32)));
        locals.push(kind_of(*v));
    }
    let params = locals.len();
    todo.retain(|v| local[*v as usize] == NONE);
    todo.sort_unstable_by_key(|v| (needed_from_to[*v as usize], *v));
    for v in &todo {
        let v = *v;
        while let Some(std::cmp::Reverse((end, l))) = busy.peek().copied() {
            if end >= needed_from_to[v as usize].0 {
                break;
            }
            busy.pop();
            free.entry(locals[l as usize]).or_default().insert(l);
        }
        let k = kind_of(v);
        let free = free.entry(k).or_default();
        let one_it_comes_from_or_goes_to = what_each_param_can_be.get(&v).into_iter().flatten().chain(param_it_becomes.get(&v)).map(|x| local[*x as usize]).find(|l| free.contains(l));
        let l = one_it_comes_from_or_goes_to.or(free.first().copied()).unwrap_or_else(|| {
            locals.push(k);
            locals.len() as u32 - 1
        });
        free.remove(&l);
        local[v as usize] = l;
        busy.push(std::cmp::Reverse((needed_from_to[v as usize].1, l)));
    }
    // WHY: the number of a local takes one byte below 128 and more above, so those that are used most come first.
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
    WhereValuesAre { made_where_used, looked_at_once, only_low_32_bits, kept_in_64_bits_with_its_sign, local, locals }
}
enum StillToDo<'a> {
    DominatedBy(B),
    OtherSideOfAnIf(B, &'a To),
    EndOfWhatIsAroundIt { comes_next: Option<B> },
}
struct Emit<'a> {
    each_block_notes_that_it_ran: bool,
    a: Asm,
    f: &'a Func,
    slots: &'a [u32],
    made_where_used: Vec<bool>,
    looked_at_once: Vec<bool>,
    only_low_32_bits: Vec<bool>,
    kept_in_64_bits_with_its_sign: Vec<bool>,
    comes_next: Option<B>,
    local: Vec<u32>,
    locals: Vec<u8>,
    params: usize,
    start_of_own_stack: u32,
    size_of_own_stack: u32,
    sites: Vec<(u8, Span)>,
    imports: Vec<(Gid, Wants)>,
    ways: Vec<Way>,
    still_to_do_from_the_last: Vec<StillToDo<'a>>,
    over: &'a Dominators,
    place_in_order: Vec<u32>,
    many_ways_meet_at: Vec<bool>,
    starts_a_loop: Vec<bool>,
    dominated_directly: Vec<Vec<B>>,
    local_that_says_the_next_block: Option<u32>,
    second_results: Map<V, V>,
    for_in_between: Map<(u8, u8), u32>,
}

pub fn emit(f: Func) -> Code {
    emit_and_tell(f, false)
}
// WHY: a jump through a table can't bring any values along.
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
pub fn emit_and_tell(mut f: Func, each_block_notes_that_it_ran: bool) -> Code {
    ways_of_switches_bring_nothing(&mut f);
    let over = Dominators::new(&f);
    let n = f.blocks.len();
    let mut place_in_order = vec![NONE; n];
    over.order.iter().enumerate().for_each(|(i, b)| place_in_order[*b as usize] = i as u32);
    let (mut many_ways_meet_at, mut starts_a_loop, mut dominated_directly, mut tangled) = (vec![false; n], vec![false; n], vec![vec![]; n], false);
    let mut second_results = Map::default();
    for b in &over.order {
        let back = |p: &B| place_in_order[*p as usize] >= place_in_order[*b as usize];
        let before = &over.before[*b as usize];
        starts_a_loop[*b as usize] = before.iter().any(back);
        tangled |= before.iter().any(|p| back(p) && !over.dominates(*b, *p));
        many_ways_meet_at[*b as usize] = before.iter().filter(|p| !back(p)).count() > 1;
        if *b != 0 {
            dominated_directly[over.nearest[*b as usize] as usize].push(*b);
        }
        for i in &f.blocks[*b as usize].all {
            if let Op::SecondResult(c) = f.op(*i) {
                second_results.insert(c, *i);
            }
        }
    }
    for b in &over.order {
        if let End::Switch(..) = f.blocks[*b as usize].end {
            f.blocks[*b as usize].end.targets().for_each(|t| many_ways_meet_at[t.b as usize] = true);
        }
    }
    let (slots, room) = slots_without_registers(&f, &over.order);
    let sig = (kinds(f.blocks[0].params.iter().map(|v| f.t(*v))), kinds([f.rets.0, f.rets.1].into_iter()));
    let WhereValuesAre { made_where_used, looked_at_once, only_low_32_bits, kept_in_64_bits_with_its_sign, local, locals } = where_values_are(&f, &over.order, &second_results);
    let mut e = Emit {
        each_block_notes_that_it_ran,
        a: Asm::default(), f: &f, slots: &slots, made_where_used, looked_at_once, only_low_32_bits, kept_in_64_bits_with_its_sign, comes_next: None, local, locals, params: f.blocks[0].params.len(), start_of_own_stack: NONE, size_of_own_stack: (room + 15) & !15, sites: vec![], imports: vec![], ways: vec![], still_to_do_from_the_last: vec![],
        over: &over, place_in_order, many_ways_meet_at, starts_a_loop, dominated_directly, local_that_says_the_next_block: None, second_results, for_in_between: Map::default(),
    };
    if e.size_of_own_stack > 0 {
        e.start_of_own_stack = e.new_local(I32);
        e.stack_pointer(0x23);
        e.a.i32(e.size_of_own_stack as i32);
        e.a.op(0x6b);
        e.a.tee(e.start_of_own_stack);
        e.stack_pointer(0x24);
    }
    if tangled { e.one_loop_that_goes_to_blocks_by_number() } else { e.all_dominated_by(0) }
    e.do_all_that_is_left();
    e.a.op(0);
    e.a.op(0x0b);
    Code { sig, locals: e.locals.split_off(e.params), bytes: e.a.b, needs: e.a.needs, sites: e.sites, imports: e.imports, blocks: n as u32 }
}

impl<'a> Emit<'a> {
    fn new_local(&mut self, k: u8) -> u32 {
        self.locals.push(k);
        self.locals.len() as u32 - 1
    }
    fn local_for_in_between(&mut self, k: u8, n: u8) -> u32 {
        if let Some(l) = self.for_in_between.get(&(k, n)) {
            return *l;
        }
        let l = self.new_local(k);
        self.for_in_between.insert((k, n), l);
        l
    }
    fn home(&self, v: V) -> u32 {
        self.local[v as usize]
    }
    fn stack_pointer(&mut self, get_or_set: u8) {
        self.a.op(get_or_set);
        self.a.op(0);
    }
    fn t(&self, v: V) -> T {
        self.f.t(v)
    }

    // WHY: a long function has blocks in blocks thousands deep, and a web page has no stack for calls that deep.
    fn do_all_that_is_left(&mut self) {
        while let Some(left) = self.still_to_do_from_the_last.pop() {
            match left {
                StillToDo::DominatedBy(b) => self.all_dominated_by(b),
                StillToDo::OtherSideOfAnIf(from, to) => {
                    self.a.op(0x05);
                    self.go(from, to);
                }
                StillToDo::EndOfWhatIsAroundIt { comes_next } => {
                    self.a.op(0x0b);
                    self.ways.pop();
                    self.comes_next = comes_next;
                }
            }
        }
    }
    fn all_dominated_by(&mut self, b: B) {
        let outer = self.comes_next;
        if self.starts_a_loop[b as usize] {
            self.a.b.extend([0x03, VOID]);
            self.ways.push(Way::BackTo(b));
            self.still_to_do_from_the_last.push(StillToDo::EndOfWhatIsAroundIt { comes_next: outer });
        }
        let mut after: Vec<B> = self.dominated_directly[b as usize].iter().copied().filter(|k| self.many_ways_meet_at[*k as usize]).collect();
        after.sort_by_key(|k| std::cmp::Reverse(self.place_in_order[*k as usize]));
        self.comes_next = outer;
        for k in after {
            self.a.b.extend([0x02, VOID]);
            self.ways.push(Way::OutTo(k));
            self.still_to_do_from_the_last.extend([StillToDo::DominatedBy(k), StillToDo::EndOfWhatIsAroundIt { comes_next: self.comes_next }]);
            self.comes_next = Some(k);
        }
        self.block(b);
    }
    // WHY: some ways can't be written as loops in loops, because one can be entered in more than one place.
    fn one_loop_that_goes_to_blocks_by_number(&mut self) {
        let next = self.new_local(I32);
        self.local_that_says_the_next_block = Some(next);
        let order = self.over.order.clone();
        self.a.b.extend([0x03, VOID]);
        self.ways.push(Way::BackTo(NONE));
        for b in order.iter().rev() {
            self.a.b.extend([0x02, VOID]);
            self.ways.push(Way::OutTo(*b));
        }
        self.a.get(next);
        self.a.op(0x0e);
        leb(&mut self.a.b, order.len() as u64 - 1);
        (0..order.len() as u64).for_each(|i| leb(&mut self.a.b, i));
        for b in order {
            self.a.op(0x0b);
            self.ways.pop();
            self.block(b);
            self.do_all_that_is_left();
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
        if self.each_block_notes_that_it_ran {
            self.a.op(0x41);
            self.a.need(Need::PlaceToNoteThatItRan(b));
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
                let (p, q) = (self.way_if_nothing_has_to_move(b, x), self.way_if_nothing_has_to_move(b, y));
                let first_comes_next = p.is_some() && self.comes_next.is_some_and(|b| p == Some(Way::OutTo(b)));
                let (first, way) = if first_comes_next && q.is_some() { (false, q) } else { (p.is_some() || q.is_none(), p.or(q)) };
                if first { self.get_whether(*c) } else { self.get_whether_not(*c) }
                if let Some(w) = way {
                    self.a.op(0x0d);
                    let d = self.depth(w);
                    leb(&mut self.a.b, d);
                    return self.go(b, if first { y } else { x });
                }
                self.a.b.extend([0x04, VOID]);
                self.ways.push(Way::Other);
                self.still_to_do_from_the_last.extend([StillToDo::EndOfWhatIsAroundIt { comes_next: self.comes_next }, StillToDo::OtherSideOfAnIf(b, y)]);
                self.go(b, x);
            }
            End::Switch(c, l, d) => self.switch(*c, l, d.b),
            End::Return(l) => {
                for v in l.iter().filter(|v| f.t(**v) != T::No) {
                    self.get(*v);
                }
                if self.size_of_own_stack > 0 {
                    self.a.get(self.start_of_own_stack);
                    self.a.i32(self.size_of_own_stack as i32);
                    self.a.op(0x6a);
                    self.stack_pointer(0x24);
                }
                self.a.op(0x0f);
            }
        }
    }
    fn what_has_to_move(&self, t: &To) -> Vec<(V, V)> {
        let f = self.f;
        let same = |p: V, a: V| p == a || !self.made_where_used[a as usize] && self.local[a as usize] != NONE && self.local[p as usize] == self.local[a as usize];
        f.blocks[t.b as usize].params.iter().copied().zip(t.args.iter().copied()).filter(|(p, a)| f.t(*p) != T::No && f.op(*a) != Op::Undef && self.local[*p as usize] != NONE && !same(*p, *a)).collect()
    }
    fn way_if_nothing_has_to_move(&self, from: B, t: &To) -> Option<Way> {
        if self.local_that_says_the_next_block.is_some() || !self.what_has_to_move(t).is_empty() {
            return None;
        }
        let back = self.place_in_order[t.b as usize] <= self.place_in_order[from as usize];
        if back || self.many_ways_meet_at[t.b as usize] {
            return Some(if back { Way::BackTo(t.b) } else { Way::OutTo(t.b) });
        }
        match &self.f.blocks[t.b as usize] {
            Block { all, end: End::Goto(next), .. } if all.is_empty() && self.dominated_directly[t.b as usize].is_empty() => self.way_if_nothing_has_to_move(t.b, next),
            _ => None,
        }
    }
    fn go(&mut self, from: B, t: &'a To) {
        let moves = self.what_has_to_move(t);
        // WHY: all of them are read before any is written, because one can be where another goes.
        for (p, a) in &moves {
            if self.only_low_32_bits[*p as usize] { self.get_low_32_bits(*a) } else if self.kept_in_64_bits_with_its_sign[*p as usize] { self.get_in_64_bits_with_its_sign(*a) } else { self.get_as(*a, self.f.t(*p)) }
        }
        for (p, _) in moves.iter().rev() {
            let l = self.home(*p);
            self.a.set(l);
        }
        if let Some(n) = self.local_that_says_the_next_block {
            self.a.i32(self.place_in_order[t.b as usize] as i32);
            self.a.set(n);
            self.a.op(0x0c);
            let d = self.depth(Way::BackTo(NONE));
            return leb(&mut self.a.b, d);
        }
        let back = self.place_in_order[t.b as usize] <= self.place_in_order[from as usize];
        if !back && !self.many_ways_meet_at[t.b as usize] {
            return self.still_to_do_from_the_last.push(StillToDo::DominatedBy(t.b));
        }
        if !back && self.comes_next == Some(t.b) {
            return;
        }
        let d = self.depth(if back { Way::BackTo(t.b) } else { Way::OutTo(t.b) });
        self.a.op(0x0c);
        leb(&mut self.a.b, d);
    }
    fn switch(&mut self, c: V, l: &[(i64, To)], other: B) {
        let t = self.t(c);
        let wide = t == T::I64;
        // WHY: `emit` says of all blocks that a switch goes to that many ways meet there, so they are around it here.
        let way = |e: &Emit, b: B| e.depth(Way::OutTo(b));
        if let Some(n) = self.local_that_says_the_next_block {
            // WHY: here its blocks can come before it too, so it goes to them by their numbers.
            self.a.i32(self.place_in_order[other as usize] as i32);
            self.a.set(n);
            for (k, to) in l {
                self.get_with_zeros_above_its_bits(c);
                self.a.int(wide, cut(*k, t) as i64);
                self.a.op(if wide { 0x51 } else { 0x46 });
                self.a.b.extend([0x04, VOID]);
                self.a.i32(self.place_in_order[to.b as usize] as i32);
                self.a.set(n);
                self.a.op(0x0b);
            }
            self.a.op(0x0c);
            let d = self.depth(Way::BackTo(NONE));
            return leb(&mut self.a.b, d);
        }
        let mut l: Vec<(u64, B)> = l.iter().map(|x| (cut(x.0, t), x.1.b)).collect();
        l.sort_unstable();
        let (first, last) = (l.first().map_or(0, |x| x.0), l.last().map_or(0, |x| x.0));
        if l.len() > 3 && last - first <= l.len() as u64 * 4 {
            self.get_with_zeros_above_its_bits(c);
            if first > 0 {
                self.a.int(wide, first as i64);
                self.a.op(if wide { 0x7d } else { 0x6b });
            }
            if wide {
                // WHY: the table is asked with 32 bits, and cut to those, a much larger number could look like one that is in it.
                let s = self.local_for_in_between(I64, 0);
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
            self.get_with_zeros_above_its_bits(c);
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
                self.a.need(Need::AddressOrPlaceInTheTable(g, o as i64));
            }
            Op::Slot(..) => {
                let o = self.get_start_of_address_and_say_offset(v, 0);
                if o > 0 {
                    self.a.i32(o as i32);
                    self.a.op(0x6a);
                }
                self.a.op(0xad);
            }
            _ if self.made_where_used[v as usize] => self.make(v),
            _ => {
                assert!(!self.only_low_32_bits[v as usize], "half of this number is missing");
                self.get_from_its_local(v);
                if self.kept_in_64_bits_with_its_sign[v as usize] {
                    self.a.op(0xa7);
                }
            }
        }
    }
    fn get_in_64_bits_with_its_sign(&mut self, v: V) {
        match self.f.as_int(v) {
            Some(n) => self.a.i64(sign(n, T::I32)),
            _ if self.made_where_used[v as usize] => self.make_in_64_bits_with_its_sign(v),
            _ if self.kept_in_64_bits_with_its_sign[v as usize] => self.get_from_its_local(v),
            _ => {
                self.get_as(v, T::I32);
                self.a.op(0xac);
            }
        }
    }
    fn make_in_64_bits_with_its_sign(&mut self, v: V) {
        match self.f.op(v) {
            Op::Load(p, o) => {
                let o = self.get_start_of_address_and_say_offset(p, o);
                self.a.mem(0x34, 0, o);
            }
            Op::Select(c, x, y) => {
                self.get_in_64_bits_with_its_sign(x);
                self.get_in_64_bits_with_its_sign(y);
                self.get_whether(c);
                self.a.op(0x1b);
            }
            _ => {
                self.make(v);
                self.a.op(0xac);
            }
        }
    }
    // WHY: what a small number has above its own bits doesn't mean anything, as in the registers of x86-64.
    fn has_only_zeros_above_its_bits(&self, v: V) -> bool {
        match self.f.op(v) {
            Op::Load(..) | Op::VolatileLoad(_) | Op::Cmp(..) | Op::Overflows(..) | Op::Atomic(At::Load, ..) => true,
            Op::Bin(Bin::ShrU, ..) => true,
            Op::Bin(Bin::And, a, b) => [a, b].iter().any(|n| self.f.as_int(*n).is_some_and(|n| n >= 0) || self.f.as_int(*n).is_none() && self.t(*n).size() < 4 && self.is_always_made_with_zeros_above_its_bits(*n)),
            _ => self.t(v).size() >= 4,
        }
    }
    fn is_always_made_with_zeros_above_its_bits(&self, v: V) -> bool {
        matches!(self.f.op(v), Op::Load(..) | Op::VolatileLoad(_) | Op::Cmp(..))
    }
    fn get_from_its_local(&mut self, v: V) {
        let l = self.home(v);
        let (from, to, last) = self.a.start_end_and_local_of_the_last_set;
        if self.looked_at_once[v as usize] && last == l && from < to && to == self.a.b.len() {
            self.a.b.truncate(from);
            return self.a.start_end_and_local_of_the_last_set = (0, 0, 0);
        }
        self.a.get(l);
    }
    fn get_low_32_bits(&mut self, v: V) {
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
                let o = self.get_start_of_address_and_say_offset(v, 0);
                if o > 0 {
                    self.a.i32(o as i32);
                    self.a.op(0x6a);
                }
            }
            _ if self.made_where_used[v as usize] => self.make_low_32_bits(v),
            _ if self.only_low_32_bits[v as usize] => self.get_from_its_local(v),
            _ => {
                self.get_from_its_local(v);
                self.a.op(0xa7);
            }
        }
    }
    fn make_low_32_bits(&mut self, v: V) {
        match self.f.op(v) {
            Op::Bin(b, x, y) if low_32_bits_only_come_from_low_32_bits(self.f, b, y) => {
                self.get_low_32_bits(x);
                self.get_low_32_bits(y);
                self.a.op(match b { Bin::Add => 0x6a, Bin::Sub => 0x6b, Bin::Mul => 0x6c, Bin::And => 0x71, Bin::Or => 0x72, Bin::Xor => 0x73, _ => 0x74 });
            }
            Op::Conv(c @ (Conv::ZeroExtend | Conv::SignExtend), x) if self.t(x) != T::I64 => if c == Conv::SignExtend { self.get_as_with_its_sign_above_its_bits(x, self.t(x)) } else { self.get_with_zeros_above_its_bits(x) },
            Op::Load(p, o) => {
                let o = self.get_start_of_address_and_say_offset(p, o);
                self.load(T::I32, o);
            }
            Op::Select(c, x, y) => {
                self.get_low_32_bits(x);
                self.get_low_32_bits(y);
                self.get_whether(c);
                self.a.op(0x1b);
            }
            Op::HideWhatIsKnown(x) => self.get_low_32_bits(x),
            _ => {
                self.make(v);
                self.a.op(0xa7);
            }
        }
    }
    fn get_as(&mut self, v: V, t: T) {
        match (self.t(v) == T::I64, t == T::I64) {
            (true, false) if !t.is_float() => self.get_low_32_bits(v),
            (false, true) if !self.t(v).is_float() => {
                self.get_with_zeros_above_its_bits(v);
                self.a.op(0xad);
            }
            _ => self.get(v),
        }
    }
    fn get_with_zeros_above_its_bits(&mut self, v: V) {
        self.get_as_with_zeros_above_its_bits(v, self.t(v))
    }
    fn get_as_with_zeros_above_its_bits(&mut self, v: V, t: T) {
        if let (Some(n), false) = (self.f.as_int(v), t.is_float()) {
            return self.a.int(t == T::I64, cut(n, t) as i64);
        }
        self.get_as(v, t);
        if t.size() < 4 && !(self.has_only_zeros_above_its_bits(v) && self.t(v).size() <= t.size()) {
            self.a.i32(if t == T::I8 { 0xff } else { 0xffff });
            self.a.op(0x71);
        }
    }
    fn get_as_with_its_sign_above_its_bits(&mut self, v: V, t: T) {
        if let (Some(n), false) = (self.f.as_int(v), t.is_float()) {
            return self.a.int(t == T::I64, sign(n, t));
        }
        self.get_as(v, t);
        self.copy_the_sign_above_its_bits(t);
    }
    fn copy_the_sign_above_its_bits(&mut self, t: T) {
        match t {
            T::I8 => self.a.op(0xc0),
            T::I16 => self.a.op(0xc1),
            _ => {}
        }
    }
    fn get_low_32_or_all_64_bits(&mut self, v: V, wide: bool) {
        if !wide {
            return self.get_low_32_bits(v);
        }
        self.get(v);
        if self.t(v) != T::I64 {
            self.a.op(0xad);
        }
    }
    // WHY: this can be any number that isn't 0, not only 1, because `if`, `br_if` and `select` ask for no more.
    fn get_whether(&mut self, v: V) {
        match self.f.op(v) {
            Op::Cmp(Cc::Ne, x, y) if self.made_where_used[v as usize] && self.f.as_int(y) == Some(0) && !matches!(self.t(x), T::I64 | T::F32 | T::F64) => self.get_with_zeros_above_its_bits(x),
            _ => {
                self.get_with_zeros_above_its_bits(v);
                if self.t(v) == T::I64 {
                    self.a.i64(0);
                    self.a.op(0x52);
                }
            }
        }
    }
    fn get_whether_not(&mut self, v: V) {
        match self.f.op(v) {
            Op::Cmp(c, x, y) if self.made_where_used[v as usize] && !self.t(x).is_float() => self.compare(c.not(), x, y),
            _ => {
                self.get_with_zeros_above_its_bits(v);
                self.a.op(if self.t(v) == T::I64 { 0x50 } else { 0x45 });
            }
        }
    }
    // WHY: addresses have 64 bits here too, so that everything is laid out as elsewhere. They are cut to the 32 that the memory has right where they are used.
    fn get_start_of_address_and_say_offset(&mut self, v: V, off: i32) -> u32 {
        match self.f.op(v) {
            Op::Slot(s, o) => {
                let it = self.f.slots[s as usize];
                if self.start_of_own_stack == NONE {
                    // WHY: all that this function has on the stack is empty then, so any place that is aligned will do.
                    self.a.i32(it.align as i32);
                    return 0;
                }
                self.a.get(self.start_of_own_stack);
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
                self.a.need(Need::AddressOrPlaceInTheTable(g, o as i64 + off as i64));
                0
            }
            _ => {
                self.get_low_32_bits(v);
                if (0..OFFSETS_IN_THE_INSTRUCTION_END_AT).contains(&(off as i64)) {
                    return off as u32;
                }
                self.a.i32(off);
                self.a.op(0x6a);
                0
            }
        }
    }
    fn pointer(&mut self, v: V) {
        let o = self.get_start_of_address_and_say_offset(v, 0);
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

    fn fail_if(&mut self, what: u8, at: Span, more: Option<(V, V)>) {
        self.a.b.extend([0x04, VOID]);
        self.fail(what, at, more);
        self.a.op(0x0b);
    }
    fn fail(&mut self, what: u8, at: Span, more: Option<(V, V)>) {
        self.sites.push((what, at));
        self.a.op(0x41);
        self.a.need(Need::NumberOfACheck(self.sites.len() as u32 - 1));
        if let Some((x, y)) = more {
            for v in [x, y] {
                self.get_with_zeros_above_its_bits(v);
                if self.t(v) != T::I64 {
                    self.a.op(0xad);
                }
            }
        }
        self.a.call(Need::Own(if more.is_some() { OwnFunction::FailIndex } else { OwnFunction::Fail }));
        self.a.op(0);
    }
    fn compare(&mut self, c: Cc, x: V, y: V) {
        use Cc::*;
        let t = self.t(the_one_that_says_the_type(self.f, x, y));
        if t.is_float() {
            self.get(x);
            self.get(y);
            let first = if t == T::F32 { 0x5b } else { 0x61 };
            return self.a.op(first + match c { Eq => 0, Ne => 1, LtS | LtU => 2, GtS | GtU => 3, LeS | LeU => 4, GeS | GeU => 5 });
        }
        // WHY: with their signs above them, two numbers are in the same order in 64 bits as in 32, also as numbers without a sign.
        let at_hand = |v: V| self.f.as_int(v).is_some() || self.kept_in_64_bits_with_its_sign[v as usize];
        let long = t == T::I32 && at_hand(x) && at_hand(y);
        for v in [x, y] {
            if long { self.get_in_64_bits_with_its_sign(v) } else if matches!(c, LtS | LeS | GtS | GeS) { self.get_as_with_its_sign_above_its_bits(v, t) } else { self.get_as_with_zeros_above_its_bits(v, t) }
        }
        let first = if t == T::I64 || long { 0x51 } else { 0x46 };
        if c == Eq && self.f.as_int(y) == Some(0) {
            // WHY: the last two bytes put a 0 there, and whether a number is 0 can be asked without that.
            self.a.b.truncate(self.a.b.len() - 2);
            return self.a.op(first - 1);
        }
        self.a.op(first + match c { Eq => 0, Ne => 1, LtS => 2, LtU => 3, GtS => 4, GtU => 5, LeS => 6, LeU => 7, GeS => 8, GeU => 9 });
    }
    fn keep(&mut self, v: V) {
        let l = self.home(v);
        if self.only_low_32_bits[v as usize] {
            self.a.op(0xa7);
        }
        if self.kept_in_64_bits_with_its_sign[v as usize] {
            self.a.op(0xac);
        }
        self.a.set(l);
    }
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
                self.get_whether(c);
                self.a.op(0x1b);
            }
            Op::Load(p, o) => {
                let o = self.get_start_of_address_and_say_offset(p, o);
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
                if self.only_low_32_bits[v as usize] && !self.made_where_used[v as usize] {
                    self.make_low_32_bits(v);
                    self.a.set(self.home(v));
                } else if self.kept_in_64_bits_with_its_sign[v as usize] {
                    self.make_in_64_bits_with_its_sign(v);
                    self.a.set(self.home(v));
                } else if !self.made_where_used[v as usize] {
                    self.make(v);
                    self.keep(v);
                }
            }
            Op::CheckedBin(b, signed, x, y, at) => {
                self.say_whether_it_does_not_fit(b, signed, x, y, Some(v));
                self.fail_if(match b { Bin::Add => 1, Bin::Sub => 2, _ => 3 }, at, None);
            }
            Op::Overflows(b, signed, x, y) => {
                self.say_whether_it_does_not_fit(b, signed, x, y, None);
                self.keep(v);
            }
            Op::StopIf(c, what, at) => match self.f.as_int(c) {
                Some(0) => {}
                Some(_) => self.fail(what, at, None),
                None => {
                    self.get_whether(c);
                    self.fail_if(what, at, None);
                }
            },
            Op::StopUnlessLess(x, y, at) => {
                self.compare(Cc::GeU, x, y);
                self.fail_if(0, at, Some((x, y)));
            }
            Op::VolatileLoad(p) | Op::Atomic(At::Load, p, ..) => {
                let o = self.get_start_of_address_and_say_offset(p, 0);
                self.load(t, o);
                self.keep(v);
            }
            Op::Store(p, o, x) => {
                if self.f.op(x) != Op::Undef {
                    let o = self.get_start_of_address_and_say_offset(p, o);
                    self.get(x);
                    self.store(self.t(x), o);
                }
            }
            Op::VolatileStore(p, x) | Op::Atomic(At::Store, p, x, _) => {
                let o = self.get_start_of_address_and_say_offset(p, 0);
                self.get(x);
                self.store(self.t(x), o);
            }
            // WHY: a page has only one thread, so nothing comes in between.
            Op::Atomic(a, p, x, y) => {
                let o = self.get_start_of_address_and_say_offset(p, 0);
                self.load(t, o);
                let old = self.local_for_in_between(kind(t), 0);
                self.a.set(old);
                if a == At::Cas {
                    self.a.get(old);
                    self.get_as_with_zeros_above_its_bits(x, t);
                    self.a.op(if wide { 0x51 } else { 0x46 });
                    self.a.b.extend([0x04, VOID]);
                }
                let o = self.get_start_of_address_and_say_offset(p, 0);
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
            let q = self.get_start_of_address_and_say_offset(to, at as i32);
            let p = self.get_start_of_address_and_say_offset(from, at as i32);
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
                self.get_as_with_its_sign_above_its_bits(x, t);
                self.get_as_with_its_sign_above_its_bits(y, t);
                self.a.op(if b == Bin::DivS { 0x6d } else { 0x6f } + more);
            }
            Bin::DivU | Bin::RemU => {
                self.get_as_with_zeros_above_its_bits(x, t);
                self.get_as_with_zeros_above_its_bits(y, t);
                self.a.op(if b == Bin::DivU { 0x6e } else { 0x70 } + more);
            }
            Bin::Shl | Bin::ShrS | Bin::ShrU => {
                match b { Bin::Shl => self.get_as(x, t), Bin::ShrS => self.get_as_with_its_sign_above_its_bits(x, t), _ => self.get_as_with_zeros_above_its_bits(x, t) }
                self.get_how_far_to_shift(y, t);
                self.a.op(match b { Bin::Shl => 0x74, Bin::ShrS => 0x75, _ => 0x76 } + more);
            }
            Bin::Rol if t.size() >= 4 => {
                self.get_as(x, t);
                self.get_low_32_or_all_64_bits(y, wide);
                self.a.op(0x77 + more);
            }
            Bin::Rol => {
                let bits = t.size() as i32 * 8;
                self.get_as_with_zeros_above_its_bits(x, t);
                self.get_how_far_to_shift(y, t);
                self.a.op(0x74);
                self.get_as_with_zeros_above_its_bits(x, t);
                self.a.i32(bits);
                self.get_how_far_to_shift(y, t);
                self.a.op(0x6b);
                self.a.op(0x76);
                self.a.op(0x72);
            }
            Bin::HighU | Bin::HighS if wide => {
                self.get_as(x, t);
                self.get_as(y, t);
                self.a.call(Need::Own(if b == Bin::HighU { OwnFunction::HighU } else { OwnFunction::HighS }));
            }
            Bin::HighU | Bin::HighS => {
                let signed = b == Bin::HighS;
                for v in [x, y] {
                    if signed { self.get_as_with_its_sign_above_its_bits(v, t) } else { self.get_as_with_zeros_above_its_bits(v, t) }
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
    fn get_how_far_to_shift(&mut self, y: V, t: T) {
        self.get_low_32_or_all_64_bits(y, t == T::I64);
        if t.size() < 4 {
            self.a.i32(t.size() as i32 * 8 - 1);
            self.a.op(0x71);
        }
    }
    fn say_whether_it_does_not_fit(&mut self, b: Bin, signed: bool, x: V, y: V, to: Option<V>) {
        let t = self.t(the_one_that_says_the_type(self.f, x, y));
        let only_the_first_is_known = b != Bin::Sub && self.f.as_int(x).is_some() && self.f.as_int(y).is_none();
        let (x, y) = if only_the_first_is_known { (y, x) } else { (x, y) };
        let o = match b { Bin::Add => 0x6a, Bin::Sub => 0x6b, _ => 0x6c };
        if t.size() < 4 {
            for v in [x, y] {
                if signed { self.get_as_with_its_sign_above_its_bits(v, t) } else { self.get_as_with_zeros_above_its_bits(v, t) }
            }
            self.a.op(o);
            let r = self.local_for_in_between(I32, 1);
            self.a.tee(r);
            self.a.get(r);
            if signed {
                self.copy_the_sign_above_its_bits(t);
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
        let long = to.is_some_and(|v| self.kept_in_64_bits_with_its_sign[v as usize]);
        let known = self.f.as_int(y).map(|n| sign(n, t));
        if wide || !signed && b != Bin::Mul || !long && known.is_some_and(|n| b != Bin::Mul || n > 0) {
            // WHY: here it can be told without having the result with more bits.
            let r = match to { Some(v) if !long => self.home(v), _ => self.local_for_in_between(kind(t), 1) };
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
                (Bin::Mul, ..) => self.say_whether_the_product_does_not_fit(signed, x, y, t),
                // WHY: adding something that isn't below 0 can't give less than `x`, and so on for the other three.
                (_, true, Some(n)) => {
                    self.a.get(r);
                    self.get_as(x, t);
                    self.a.op(less + if (n < 0) == (b == Bin::Add) { 2 } else { 0 });
                }
                (_, true, None) => {
                    // WHY: it doesn't fit if two numbers with the same sign were added and the result has the other one, or if one with another sign was taken away and the result has that sign.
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
            if signed { self.get_in_64_bits_with_its_sign(v) } else {
                self.get_as(v, t);
                self.a.op(0xad);
            }
        }
        self.a.op(o + 0x12);
        let r = if long && signed { self.home(to.unwrap()) } else { self.local_for_in_between(I64, 1) };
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
    fn say_whether_the_product_does_not_fit(&mut self, signed: bool, x: V, y: V, t: T) {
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
                // WHY: two of 32 bits only come here with a `y` that is known and above 0, so these have 64. Mostly both would fit in 32 bits, and a call for those too would take
                // the registers from all that is around it.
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
                self.a.call(Need::Own(if signed { OwnFunction::ProductDoesNotFitS } else { OwnFunction::ProductDoesNotFitU }));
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
                self.a.call(Need::Own(OwnFunction::Swap));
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
                self.get_with_zeros_above_its_bits(x);
                self.a.i32(8);
                self.a.op(0x76);
                self.a.op(0x72);
            }
            Un::Ones | Un::Leading => {
                self.get_with_zeros_above_its_bits(x);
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
                    return self.get_in_64_bits_with_its_sign(x);
                }
                if signed { self.get_as_with_its_sign_above_its_bits(x, from) } else { self.get_with_zeros_above_its_bits(x) }
                if t == T::I64 && from != T::I64 {
                    self.a.op(if signed { 0xac } else { 0xad });
                }
            }
            Conv::Cut => self.get_low_32_bits(x),
            Conv::SignedToFloat => {
                self.get_as_with_its_sign_above_its_bits(x, from);
                self.a.op(match (from == T::I64, t == T::F64) { (false, false) => 0xb2, (true, false) => 0xb4, (false, true) => 0xb7, (true, true) => 0xb9 });
            }
            // WHY: what doesn't fit becomes the smallest number, as on x86-64.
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
        let border = is_outside_of_the_program(c);
        for a in &args {
            self.get(*a);
            if border && f.t(*a) == T::I64 {
                self.a.call(Need::Own(OwnFunction::CutTo32BitsOrStop));
            }
        }
        match c.to {
            Callee::Global(g) => {
                if border {
                    self.imports.push((g, as_the_page_sees_it(&sig)));
                }
                self.a.call(Need::Fn(g));
            }
            Callee::Ptr(p) => {
                self.get_low_32_bits(p);
                self.a.op(0x11);
                self.a.need(Need::Type(sig));
                self.a.op(0);
            }
        }
        if c.rets.1 != T::No {
            match self.second_results.get(&v).copied() {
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
                    let o = self.get_start_of_address_and_say_offset(*p, 0);
                    self.a.vload(o);
                }
                self.a.with_16_bytes(35);
                self.a.with_16_bytes(100);
                self.keep(v);
            }
            X86::Are64Same => {
                for k in 0..4 {
                    for p in l {
                        let o = self.get_start_of_address_and_say_offset(*p, k * 16);
                        self.a.vload(o);
                    }
                    self.a.with_16_bytes(81);
                    if k > 0 {
                        self.a.with_16_bytes(80);
                    }
                }
                self.a.with_16_bytes(83);
                self.a.op(0x45);
                self.keep(v);
            }
            X86::AnyHighBitOf64 => {
                for k in 0..4 {
                    let o = self.get_start_of_address_and_say_offset(l[0], k * 16);
                    self.a.vload(o);
                    if k > 0 {
                        self.a.with_16_bytes(80);
                    }
                }
                self.a.with_16_bytes(100);
                self.a.i32(0);
                self.a.op(0x47);
                self.keep(v);
            }
            X86::RepMovs => {
                self.pointer(l[0]);
                self.pointer(l[1]);
                self.get_low_32_or_all_64_bits(l[2], false);
                self.a.b.extend([0xfc, 10, 0, 0]);
            }
            X86::RepStos => {
                self.pointer(l[0]);
                // WHY: this is the same byte eight times. WebAssembly takes one byte, and how many of them.
                self.get_low_32_or_all_64_bits(l[1], false);
                self.get_low_32_or_all_64_bits(l[2], false);
                self.a.i32(3);
                self.a.op(0x74);
                self.a.b.extend([0xfc, 11, 0]);
            }
            X86::GrowWebMemory => {
                self.get_low_32_or_all_64_bits(l[0], false);
                self.a.op(0x40);
                self.a.op(0);
                self.a.op(0xac);
                self.keep(v);
            }
            _ => panic!("a web page has nothing like {x:?}"),
        }
    }
}

pub fn as_the_page_sees_it(s: &Wants) -> Wants {
    let cut = |l: &Vec<u8>| l.iter().map(|k| if *k == I64 { I32 } else { *k }).collect();
    (cut(&s.0), cut(&s.1))
}

pub const TABLE_OF_CHECKS: Gid = u32::MAX;
pub const NAMES_IN_THE_TABLE_OF_CHECKS: Gid = u32::MAX - 1;
pub fn own_function(h: OwnFunction, called_when_a_check_fails: Gid) -> (Wants, Vec<u8>, Asm) {
    let mut a = Asm::default();
    let (x, y) = (0, 1);
    let two = |r| (vec![I64, I64], vec![r]);
    let high_or_low_half = |a: &mut Asm, v: u32, how_to_shift_the_high_one: Option<u8>| {
        a.get(v);
        match how_to_shift_the_high_one {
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
        // WHY: this works with halves of 32 bits, as on paper: `t = xh * yl + (xl * yl >> 32)` and `w = xl * yh + low(t)` give `xh * yh + high(t) + high(w)`.
        OwnFunction::HighU | OwnFunction::HighS => {
            let up = if h == OwnFunction::HighS { 0x87 } else { 0x88 };
            let (t, w) = (2, 3);
            high_or_low_half(&mut a, x, Some(up));
            high_or_low_half(&mut a, y, None);
            a.op(0x7e);
            high_or_low_half(&mut a, x, None);
            high_or_low_half(&mut a, y, None);
            a.op(0x7e);
            a.i64(32);
            a.op(0x88);
            a.op(0x7c);
            a.set(t);
            high_or_low_half(&mut a, x, None);
            high_or_low_half(&mut a, y, Some(up));
            a.op(0x7e);
            high_or_low_half(&mut a, t, None);
            a.op(0x7c);
            a.set(w);
            high_or_low_half(&mut a, x, Some(up));
            high_or_low_half(&mut a, y, Some(up));
            a.op(0x7e);
            high_or_low_half(&mut a, t, Some(up));
            a.op(0x7c);
            high_or_low_half(&mut a, w, Some(up));
            a.op(0x7c);
            (two(I64), vec![I64, I64])
        }
        OwnFunction::ProductDoesNotFitU => {
            a.get(x);
            a.get(y);
            a.call(Need::Own(OwnFunction::HighU));
            a.i64(0);
            a.op(0x52);
            (two(I32), vec![])
        }
        OwnFunction::ProductDoesNotFitS => {
            // WHY: it fits if what is above is nothing but the sign of what is below.
            a.get(x);
            a.get(y);
            a.call(Need::Own(OwnFunction::HighS));
            a.get(x);
            a.get(y);
            a.op(0x7e);
            a.i64(63);
            a.op(0x87);
            a.op(0x52);
            (two(I32), vec![])
        }
        OwnFunction::Swap => {
            let swap_neighbours = |a: &mut Asm, mask: i64, by: i64| {
                // WHY: this makes `(x & mask) << by | (x >> by) & mask`.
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
            swap_neighbours(&mut a, 0x00ff_00ff_00ff_00ff, 8);
            a.set(x);
            swap_neighbours(&mut a, 0x0000_ffff_0000_ffff, 16);
            a.i64(32);
            a.op(0x89);
            ((vec![I64], vec![I64]), vec![])
        }
        // WHY: a row of the table has four numbers: what went wrong, where in the text the name of the file is, how long that is, and the line.
        OwnFunction::Fail | OwnFunction::FailIndex => {
            let more = h == OwnFunction::FailIndex;
            let field = |a: &mut Asm, o: i64| {
                a.get(0);
                a.i32(4);
                a.op(0x74);
                a.op(0xad);
                a.op(0x42);
                a.need(Need::AddressOrPlaceInTheTable(TABLE_OF_CHECKS, o));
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
            a.need(Need::AddressOrPlaceInTheTable(NAMES_IN_THE_TABLE_OF_CHECKS, 0));
            a.op(0x7c);
            field(&mut a, 8);
            a.op(0xad);
            field(&mut a, 12);
            a.call(Need::Fn(called_when_a_check_fails));
            a.op(0);
            ((if more { vec![I32, I64, I64] } else { vec![I32] }, vec![]), vec![])
        }
        OwnFunction::CutTo32BitsOrStop => {
            high_or_low_half(&mut a, 0, Some(0x88));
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

pub fn one_function_for_a_program_that_runs_already(c: &Code, where_constants_are: impl Fn(Gid) -> i64) -> Vec<u8> {
    assert!(c.sites.is_empty() && c.imports.is_empty(), "nothing here can stop the program or ask the page");
    let mut types: Vec<Wants> = vec![];
    let mut type_of = |s: &Wants| types.iter().position(|t| t == s).unwrap_or_else(|| {
        types.push(s.clone());
        types.len() - 1
    }) as u64;
    let own = c.needs.iter().any(|n| matches!(n.1, Need::Own(_)));
    let helps: Vec<(Wants, Vec<u8>, Asm)> = OWN_FUNCTIONS.iter().filter(|h| own && !matches!(h, OwnFunction::Fail | OwnFunction::FailIndex)).map(|h| own_function(*h, 0)).collect();
    let (mut bodies, mut sigs) = (vec![], vec![]);
    let all = [(&c.sig, &c.locals, &c.bytes, &c.needs)].into_iter().chain(helps.iter().map(|(s, l, a)| (s, l, &a.b, &a.needs)));
    for (s, locals, bytes, needs) in all {
        sigs.push(type_of(s));
        let (mut b, mut from) = (Vec::with_capacity(bytes.len() + needs.len() * 3), 0);
        for (o, n) in needs {
            b.extend(&bytes[from..*o as usize]);
            from = *o as usize;
            match n {
                Need::Own(h) => leb(&mut b, 1 + OWN_FUNCTIONS.iter().filter(|x| !matches!(x, OwnFunction::Fail | OwnFunction::FailIndex)).position(|x| x == h).unwrap() as u64),
                Need::Type(s) => leb(&mut b, type_of(s)),
                Need::AddressOrPlaceInTheTable(g, o) => sleb(&mut b, where_constants_are(*g) + o),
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
