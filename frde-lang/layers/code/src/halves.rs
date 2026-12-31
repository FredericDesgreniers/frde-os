//! A function in two: one that only has some of its blocks, and one that goes on from any other. Together they do what it did.
//!
//! The first keeps its stack while the second runs, which gets the address of that and every number that is still needed.
use crate::regs::places;
use frde_base::*;
use frde_ir::*;

pub struct Halves {
    pub short: Func,
    pub goes_on: Func,
}

const BYTES_OF_A_STEP: usize = 3;
const BYTES_TO_GO_ON_ELSEWHERE: usize = 8;
const BYTES_TO_PASS_A_NUMBER: usize = 2;

pub fn halves(f: &Func, ran: &Set<B>, second: Gid) -> Option<Halves> {
    let order = f.reachable_in_order();
    let starts_again = order.iter().any(|b| f.blocks[*b as usize].end.targets().any(|t| t.b == 0));
    if starts_again {
        return None;
    }
    let homes = homes(f, &order);
    let live = live(f, &order, &homes);
    let ran = |b: B| b == 0 || ran.contains(&b);
    let is_shorter_than_leaving = |b: B| f.blocks[b as usize].all.len() * BYTES_OF_A_STEP <= BYTES_TO_GO_ON_ELSEWHERE + live[b as usize].len() * BYTES_TO_PASS_A_NUMBER;
    let stays = |b: B| ran(b) || is_shorter_than_leaving(b) && f.blocks[b as usize].end.targets().all(|t| ran(t.b));
    let mut doors: Vec<B> = order.iter().filter(|b| stays(**b)).flat_map(|b| f.blocks[*b as usize].end.targets()).map(|t| t.b).filter(|b| !stays(*b)).collect();
    doors.sort_unstable();
    doors.dedup();
    if doors.is_empty() {
        return None;
    }
    let passed: Vec<Vec<V>> = doors.iter().map(|b| {
        let mut all: Vec<V> = f.blocks[*b as usize].params.iter().chain(&live[*b as usize]).copied().filter(|v| f.t(*v) != T::No).collect();
        all.sort_unstable();
        all
    }).collect();
    let kinds: Vec<T> = KINDS.iter().flat_map(|k| {
        let most = passed.iter().map(|all| all.iter().filter(|v| kind(f.t(**v)) == *k).count()).max().unwrap_or(0);
        vec![*k; most]
    }).collect();
    let (at, room) = places(f, &order);
    Some(Halves { short: short(f, &doors, &passed, &kinds, &at, room, second), goes_on: goes_on(f, &order, &homes, &doors, &passed, &kinds, &at) })
}

const KINDS: [T; 5] = [T::I32, T::I64, T::F32, T::F64, T::SixteenTimes8];
fn kind(t: T) -> T {
    match t {
        T::I8 | T::I16 => T::I32,
        t if t.is_many() => T::SixteenTimes8,
        t => t,
    }
}
/// For each place of `kinds`, which of these is passed there.
fn by_kind(f: &Func, passed: &[V], kinds: &[T]) -> Vec<Option<V>> {
    let mut left: Vec<V> = passed.to_vec();
    kinds.iter().map(|k| left.iter().position(|v| kind(f.t(*v)) == *k).map(|i| left.remove(i))).collect()
}

fn homes(f: &Func, order: &[B]) -> Vec<B> {
    let mut homes = vec![NONE; f.all.len()];
    for b in order {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| homes[*v as usize] = *b);
    }
    homes
}
/// What each block needs from before it, besides its own parameters.
fn live(f: &Func, order: &[B], homes: &[B]) -> Vec<Set<V>> {
    let before = LeadingTo::new(f, order);
    let mut live: Vec<Set<V>> = vec![Set::default(); f.blocks.len()];
    let mut todo: Vec<(B, V)> = vec![];
    for b in order {
        let x = &f.blocks[*b as usize];
        x.all.iter().for_each(|i| f.uses(*i, &mut |v| todo.push((*b, v))));
        x.end.uses(&mut |v| todo.push((*b, v)));
    }
    while let Some((b, v)) = todo.pop() {
        if !f.op(v).has_no_block() && homes[v as usize] != b && live[b as usize].insert(v) {
            todo.extend(before[b as usize].iter().map(|p| (*p, v)));
        }
    }
    live
}

fn short(f: &Func, doors: &[B], passed: &[Vec<V>], kinds: &[T], at: &[u32], room: u32, second: Gid) -> Func {
    let mut f = f.clone();
    // The whole stack becomes one slot, so that everything is where the second half looks for it.
    for i in &mut f.all {
        if let Op::Slot(s, o) = &mut i.op {
            (*s, *o) = (0, at[*s as usize] as i32 + *o);
        }
    }
    let done: Set<V> = (0..f.all.len() as V).filter(|v| matches!(f.op(*v), Op::SlotDone(_))).collect();
    f.blocks.iter_mut().for_each(|b| b.all.retain(|v| !done.contains(v)));
    f.slots.clear();
    let frame = if room > 0 {
        let s = f.slot(room as u64, 16);
        f.add(Op::Slot(s, 0), T::I64)
    } else {
        f.int(T::I64, 0)
    };
    let nothing: Vec<V> = kinds.iter().map(|k| f.add(Op::Undef, *k)).collect();
    for (k, (b, passed)) in doors.iter().zip(passed).enumerate() {
        let which = f.int(T::I32, k as i64);
        let mut args = vec![which, frame];
        args.extend(by_kind(&f, passed, kinds).iter().zip(&nothing).map(|(v, n)| v.unwrap_or(*n)));
        f.calls.push(Call { to: Callee::Global(second), args, rets: f.rets, abi: Abi::Own, never_returns: f.never_returns, effect: EffectOnMemory::ALL, at: Span(0) });
        let call = f.add(Op::Call(f.calls.len() as u32 - 1), f.rets.0);
        let mut all = vec![call];
        if f.rets.1 != T::No {
            all.push(f.add(Op::SecondResult(call), f.rets.1));
        }
        let results = all.iter().copied().filter(|v| f.t(*v) != T::No).collect();
        let end = if f.never_returns { End::Never } else { End::Return(results) };
        let x = &mut f.blocks[*b as usize];
        (x.all, x.end) = (all, end);
    }
    f
}

/// What a block of the second half has already read from the stack.
struct Reads<'a> {
    f: &'a mut Func,
    own: &'a [u32],
    slots_of_the_first: u32,
    at: &'a [u32],
    frame: u32,
    here: Map<V, V>,
    all: Vec<V>,
}
impl Reads<'_> {
    fn load(&mut self, slot: u32, t: T) -> V {
        let from = self.f.add(Op::Slot(slot, 0), T::I64);
        let v = self.f.add(Op::Load(from, 0), t);
        self.all.push(v);
        v
    }
    fn store(&mut self, slot: u32, v: V) {
        let to = self.f.add(Op::Slot(slot, 0), T::I64);
        let s = self.f.add(Op::Store(to, 0, v), T::No);
        self.all.push(s);
    }
    fn read(&mut self, v: V) -> V {
        if let Some(n) = self.here.get(&v) {
            return *n;
        }
        let n = match self.f.op(v) {
            Op::Slot(s, o) if s < self.slots_of_the_first => {
                let frame = self.load(self.frame, T::I64);
                let o = self.f.int(T::I64, self.at[s as usize] as i64 + o as i64);
                let n = self.f.add(Op::Bin(Bin::Add, frame, o), T::I64);
                self.all.push(n);
                n
            }
            op if op.has_no_block() => v,
            _ => self.load(self.own[v as usize], self.f.t(v)),
        };
        self.here.insert(v, n);
        n
    }
}

/// It keeps every number that more than one block needs on the stack, because then it doesn't matter where it starts. It only runs until
/// what is under way then is over, so it doesn't have to be fast.
fn goes_on(f: &Func, order: &[B], homes: &[B], doors: &[B], passed: &[Vec<V>], kinds: &[T], at: &[u32]) -> Func {
    let mut g = f.clone();
    let slots_of_the_first = g.slots.len() as u32;
    let mut own = vec![NONE; f.all.len()];
    let mut crosses = |v: V, g: &mut Func| {
        if own[v as usize] == NONE && !f.op(v).has_no_block() {
            own[v as usize] = g.slot(16, 16);
        }
    };
    passed.iter().flatten().for_each(|v| crosses(*v, &mut g));
    for b in order {
        let x = &f.blocks[*b as usize];
        let mut look = |v: V| if homes[v as usize] != *b { crosses(v, &mut g) };
        x.all.iter().for_each(|i| f.uses(*i, &mut look));
        x.end.uses(&mut look);
    }
    let frame = g.slot(8, 8);
    for b in order {
        let x = &f.blocks[*b as usize];
        let mut r = Reads { f: &mut g, own: &own, slots_of_the_first, at, frame, here: Map::default(), all: vec![] };
        x.params.iter().chain(&x.all).for_each(|v| { r.here.insert(*v, *v); });
        let mut unwritten: Vec<V> = x.params.clone();
        for i in &x.all {
            let is_a_part_of_the_last = matches!(f.op(*i), Op::SecondResult(_));
            if !is_a_part_of_the_last {
                for v in std::mem::take(&mut unwritten).into_iter().filter(|v| own[*v as usize] != NONE) {
                    r.store(own[v as usize], v);
                }
            }
            if let Op::SlotDone(_) = f.op(*i) {
                continue;
            }
            let mut uses = vec![];
            f.uses(*i, &mut |v| uses.push(v));
            uses.iter().for_each(|v| { r.read(*v); });
            let here = &r.here;
            r.f.change(*i, &mut |v| *v = here[&*v]);
            r.all.push(*i);
            unwritten.push(*i);
        }
        for v in unwritten.into_iter().filter(|v| own[*v as usize] != NONE) {
            r.store(own[v as usize], v);
        }
        let mut uses = vec![];
        x.end.uses(&mut |v| uses.push(v));
        uses.iter().for_each(|v| { r.read(*v); });
        let (here, all) = (r.here, r.all);
        let x = &mut g.blocks[*b as usize];
        x.end.change(&mut |v| *v = here[&*v]);
        x.all = all;
    }

    let params: Vec<V> = [T::I32, T::I64].iter().chain(kinds).enumerate().map(|(i, t)| g.add(Op::Param(i as u32), *t)).collect();
    let to_doors: Vec<B> = doors.iter().zip(passed).map(|(b, passed)| {
        let mut r = Reads { f: &mut g, own: &own, slots_of_the_first, at, frame, here: Map::default(), all: vec![] };
        for (p, v) in params[2..].iter().zip(by_kind(f, passed, kinds)) {
            if let Some(v) = v {
                r.store(own[v as usize], *p);
            }
        }
        let args = f.blocks[*b as usize].params.iter().map(|p| if f.t(*p) == T::No { *p } else { r.load(own[*p as usize], f.t(*p)) }).collect();
        let all = r.all;
        g.blocks.push(Block { params: vec![], all, end: End::Goto(To { b: *b, args }), cold: false });
        g.blocks.len() as B - 1
    }).collect();
    let mut r = Reads { f: &mut g, own: &own, slots_of_the_first, at, frame, here: Map::default(), all: vec![] };
    r.store(frame, params[1]);
    let all = r.all;
    let (last, others) = to_doors.split_last().expect("it has a door");
    let end = if others.is_empty() { End::Goto(To::new(*last)) } else { End::Switch(params[0], others.iter().enumerate().map(|(k, b)| (k as i64, To::new(*b))).collect(), To::new(*last)) };
    g.blocks[0] = Block { params, all, end, cold: false };
    (g.address_params, g.params_nobody_else_uses, g.params_nobody_writes, g.first_param_is_empty_room_for_the_result) = (0, 0, 0, false);
    g
}
