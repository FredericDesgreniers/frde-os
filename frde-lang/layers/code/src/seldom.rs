//! Takes what a list says doesn't run at first out of a function, in parts: blocks that lead to each other. Each becomes a function of its
//! own, which is called where the first one had it. It says where that goes on, and leaves what that needs in memory. Together they do
//! what the function did.
use crate::regs::places;
use frde_base::*;
use frde_ir::*;

pub const ROOM_FOR_ONE: u32 = 16;
const BYTES_OF_A_STEP: usize = 3;
const BYTES_OF_A_FUNCTION_ELSEWHERE: usize = 40;
const BYTES_OF_A_CALL: usize = 8;
const BYTES_TO_PASS_ONE: usize = 2;
const BYTES_TO_GET_ONE_BACK: usize = 6;
const MOST_TO_PASS: usize = 200;

/// The block where the function goes on after a part, or `NONE` if it returns.
type Exit = B;
/// What a parameter of the block at an exit gets there, or what is returned.
#[derive(Clone, Copy, PartialEq)]
enum Brought {
    AlwaysThis(V),
    Differs,
}
pub struct Part {
    blocks: Vec<B>,
    doors: Vec<Door>,
    /// What it needs that was made before it.
    needs: Vec<V>,
    exits: Vec<(Exit, Vec<Brought>)>,
}
struct Door {
    to: B,
    needs: Set<V>,
    exits: Vec<Exit>,
}

pub fn parts(f: &Func, ran: &Set<B>) -> Vec<Part> {
    let order = f.reachable_in_order();
    let starts_again = order.iter().any(|b| f.blocks[*b as usize].end.targets().any(|t| t.b == 0));
    if starts_again {
        return vec![];
    }
    let mut home = vec![NONE; f.all.len()];
    for b in &order {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *b);
    }
    let ran = with_a_way_there(f, ran);
    let seldom: Set<B> = order.iter().copied().filter(|b| !ran.contains(b)).collect();
    connected(f, &order, &seldom).into_iter().map(|blocks| Part::new(f, &order, &home, blocks)).filter(|p| p.is_worth_it(f)).collect()
}
/// Those that lead to each other from the start on. A list can have others too, and then a part would make what they need. What only goes on
/// elsewhere isn't in a list, as no code is made for it.
fn with_a_way_there(f: &Func, ran: &Set<B>) -> Set<B> {
    let only_goes_on = |b: B| f.blocks[b as usize].all.is_empty() && matches!(f.blocks[b as usize].end, End::Goto(_));
    let (mut seen, mut todo) = (Set::default(), vec![0]);
    while let Some(b) = todo.pop() {
        if seen.insert(b) {
            todo.extend(f.blocks[b as usize].end.targets().map(|t| t.b).filter(|b| ran.contains(b) || only_goes_on(*b)));
        }
    }
    seen
}
fn connected(f: &Func, order: &[B], among: &Set<B>) -> Vec<Vec<B>> {
    let mut next_to: Vec<Vec<B>> = vec![vec![]; f.blocks.len()];
    for b in order.iter().filter(|b| among.contains(b)) {
        for t in f.blocks[*b as usize].end.targets().filter(|t| among.contains(&t.b)) {
            next_to[*b as usize].push(t.b);
            next_to[t.b as usize].push(*b);
        }
    }
    let mut left = among.clone();
    let mut all = vec![];
    for b in order {
        let (mut one, mut todo) = (vec![], vec![*b]);
        while let Some(b) = todo.pop() {
            if left.remove(&b) {
                one.push(b);
                todo.extend(&next_to[b as usize]);
            }
        }
        if !one.is_empty() {
            all.push(one);
        }
    }
    all
}
fn sorted(all: impl Iterator<Item = u32>) -> Vec<u32> {
    let mut all: Vec<u32> = all.collect();
    all.sort_unstable();
    all.dedup();
    all
}

impl Part {
    fn new(f: &Func, order: &[B], home: &[B], blocks: Vec<B>) -> Part {
        let own: Set<B> = blocks.iter().copied().collect();
        let doors = sorted(order.iter().filter(|b| !own.contains(b)).flat_map(|b| f.blocks[*b as usize].end.targets()).map(|t| t.b).filter(|b| own.contains(b)));
        let comes_from_outside = |v: V| f.t(v) == T::No || f.op(v).has_no_block() || !own.contains(&home[v as usize]);
        let mut exits: Vec<(Exit, Vec<Brought>)> = vec![];
        for b in &blocks {
            for (exit, args) in ways_out(&f.blocks[*b as usize].end, &own) {
                let these = args.iter().map(|v| if comes_from_outside(*v) { Brought::AlwaysThis(*v) } else { Brought::Differs });
                match exits.iter_mut().find(|x| x.0 == exit) {
                    None => exits.push((exit, these.collect())),
                    Some((_, all)) => all.iter_mut().zip(these).for_each(|(x, y)| if *x != y { *x = Brought::Differs }),
                }
            }
        }
        exits.sort_unstable_by_key(|x| x.0);

        let mut from: Map<B, Vec<B>> = Map::default();
        let mut needed: Vec<(B, V)> = vec![];
        let mut reach: Vec<(B, Exit)> = vec![];
        for b in &blocks {
            let x = &f.blocks[*b as usize];
            x.all.iter().for_each(|i| f.uses(*i, &mut |v| needed.push((*b, v))));
            if let End::If(v, ..) | End::Switch(v, ..) = &x.end {
                needed.push((*b, *v));
            }
            for t in x.end.targets().filter(|t| own.contains(&t.b)) {
                from.entry(t.b).or_default().push(*b);
                needed.extend(t.args.iter().map(|v| (*b, *v)));
            }
            for (exit, args) in ways_out(&x.end, &own) {
                reach.push((*b, exit));
                let (_, brought) = exits.iter().find(|x| x.0 == exit).unwrap();
                needed.extend(args.iter().zip(brought).filter(|(_, x)| **x == Brought::Differs).map(|(v, _)| (*b, *v)));
            }
        }
        needed.retain(|(_, v)| f.t(*v) != T::No && !f.op(*v).has_no_block());
        let back = |mut todo: Vec<(B, u32)>, until: &dyn Fn(B, u32) -> bool| {
            let mut seen: Set<(B, u32)> = Set::default();
            while let Some((b, x)) = todo.pop() {
                if !until(b, x) && seen.insert((b, x)) {
                    todo.extend(from.get(&b).into_iter().flatten().map(|p| (*p, x)));
                }
            }
            seen
        };
        let needed = back(needed, &|b, v| home[v as usize] == b);
        let reach = back(reach, &|_, _| false);
        let doors: Vec<Door> = doors.into_iter().map(|to| Door {
            to,
            needs: needed.iter().filter(|x| x.0 == to).map(|x| x.1).collect(),
            exits: sorted(reach.iter().filter(|x| x.0 == to).map(|x| x.1)),
        }).collect();
        Part { needs: sorted(doors.iter().flat_map(|d| d.needs.iter().copied())), blocks, doors, exits }
    }
    fn is_worth_it(&self, f: &Func) -> bool {
        let passes = self.needs.len() + self.types_at_the_doors(f).len();
        let own: usize = self.blocks.iter().map(|b| (f.blocks[*b as usize].all.len() + 1) * BYTES_OF_A_STEP).sum();
        let comes_back: usize = self.exits.iter().map(|(_, all)| BYTES_OF_A_STEP + all.iter().filter(|x| **x == Brought::Differs).count() * BYTES_TO_GET_ONE_BACK).sum();
        passes < MOST_TO_PASS && own > BYTES_OF_A_FUNCTION_ELSEWHERE + self.doors.len() * (BYTES_OF_A_CALL + passes * BYTES_TO_PASS_ONE) + comes_back
    }
    /// How much it leaves in memory, in pieces of `ROOM_FOR_ONE`.
    pub fn leaves(&self) -> u32 {
        self.exits.iter().map(|(_, all)| all.iter().filter(|x| **x == Brought::Differs).count()).max().unwrap_or(0) as u32
    }
    fn number(&self, exit: Exit) -> i64 {
        self.exits.iter().position(|x| x.0 == exit).unwrap() as i64
    }
    fn says_where(&self) -> bool {
        self.doors.iter().any(|d| d.exits.len() > 1)
    }
    fn types_at_the_doors(&self, f: &Func) -> Vec<T> {
        let mut types: Vec<T> = vec![];
        for d in &self.doors {
            let mut free = types.clone();
            for t in params_of(f, d.to).map(|p| f.t(p)) {
                match free.iter().position(|x| *x == t) {
                    Some(i) => drop(free.remove(i)),
                    None => types.push(t),
                }
            }
        }
        types
    }
    fn uses_the_stack(&self, f: &Func) -> bool {
        let mut any = false;
        let mut see = |v: V| any |= matches!(f.op(v), Op::Slot(..));
        for b in &self.blocks {
            f.blocks[*b as usize].all.iter().for_each(|i| f.uses(*i, &mut see));
            f.blocks[*b as usize].end.uses(&mut see);
        }
        any
    }
}
fn params_of(f: &Func, b: B) -> impl Iterator<Item = V> + '_ {
    f.blocks[b as usize].params.iter().copied().filter(|p| f.t(*p) != T::No)
}
fn ways_out<'a>(end: &'a End, own: &Set<B>) -> Vec<(Exit, &'a [V])> {
    match end {
        End::Return(l) => vec![(NONE, l)],
        end => end.targets().filter(|t| !own.contains(&t.b)).map(|t| (t.b, &t.args[..])).collect(),
    }
}
/// For each of `types`, which of the parameters of this block is passed there.
fn by_type(f: &Func, b: B, types: &[T]) -> Vec<Option<V>> {
    let mut left: Vec<V> = params_of(f, b).collect();
    types.iter().map(|t| left.iter().position(|v| f.t(*v) == *t).map(|i| left.remove(i))).collect()
}

/// The function without its parts, which are called by these numbers. What they leave is in `memory`.
pub fn without(f: &Func, parts: &[Part], numbers: &[Gid], memory: Gid) -> Func {
    let (at, room) = places(f, &f.reachable_in_order());
    let mut g = f.clone();
    // The whole stack becomes one slot, so that everything is where the parts look for it.
    for i in &mut g.all {
        if let Op::Slot(s, o) = &mut i.op {
            (*s, *o) = (0, at[*s as usize] as i32 + *o);
        }
    }
    g.blocks.iter_mut().for_each(|b| b.all.retain(|v| !matches!(f.op(*v), Op::SlotDone(_))));
    if !g.slots.is_empty() {
        g.slots.clear();
        g.slot(room as u64, 16);
    }
    for (part, number) in parts.iter().zip(numbers) {
        let goes_on: Vec<B> = part.exits.iter().map(|(exit, brought)| {
            let types: Vec<T> = if *exit == NONE { vec![f.rets.0, f.rets.1] } else { f.blocks[*exit as usize].params.iter().map(|p| f.t(*p)).collect() };
            let mut all = vec![];
            let args = brought.iter().zip(types).map(|(x, t)| match x {
                Brought::AlwaysThis(v) => *v,
                Brought::Differs => {
                    let from = g.add(Op::Global(memory, (all.len() as u32 * ROOM_FOR_ONE) as i32), T::I64);
                    let v = g.add(Op::Load(from, 0), t);
                    all.push(v);
                    v
                }
            }).collect();
            let end = if *exit == NONE { End::Return(args) } else { End::Goto(To { b: *exit, args }) };
            g.blocks.push(Block { params: vec![], all, end, cold: true });
            g.blocks.len() as B - 1
        }).collect();
        let types = part.types_at_the_doors(f);
        for (k, d) in part.doors.iter().enumerate() {
            let mut args = vec![];
            if part.doors.len() > 1 {
                args.push(g.int(T::I32, k as i64));
            }
            if part.uses_the_stack(f) {
                args.push(g.add(Op::Slot(0, 0), T::I64));
            }
            args.extend(part.needs.iter().map(|v| if d.needs.contains(v) { *v } else { g.add(Op::Undef, f.t(*v)) }));
            args.extend(by_type(f, d.to, &types).into_iter().zip(&types).map(|(v, t)| v.unwrap_or_else(|| g.add(Op::Undef, *t))));
            let rets = (if part.says_where() { T::I32 } else { T::No }, T::No);
            g.calls.push(Call { to: Callee::Global(*number), args, rets, abi: Abi::Own, never_returns: d.exits.is_empty(), effect: EffectOnMemory::ALL, at: Span(0) });
            let where_to = g.add(Op::Call(g.calls.len() as u32 - 1), rets.0);
            let to = |exit: Exit| To::new(goes_on[part.number(exit) as usize]);
            let end = match d.exits.split_last() {
                None => End::Never,
                Some((one, [])) => End::Goto(to(*one)),
                Some((last, others)) => End::Switch(where_to, others.iter().map(|x| (part.number(*x), to(*x))).collect(), to(*last)),
            };
            let x = &mut g.blocks[d.to as usize];
            (x.all, x.end) = (vec![where_to], end);
        }
    }
    g
}

/// One part as a function.
pub fn alone(f: &Func, part: &Part, memory: Gid) -> Func {
    let (at, _) = places(f, &f.reachable_in_order());
    let mut g = f.clone();
    let mut params = vec![];
    let mut param = |g: &mut Func, params: &mut Vec<V>, t: T| {
        params.push(g.add(Op::Param(params.len() as u32), t));
        params[params.len() - 1]
    };
    let door = if part.doors.len() > 1 { param(&mut g, &mut params, T::I32) } else { NONE };
    let stack = if part.uses_the_stack(f) { param(&mut g, &mut params, T::I64) } else { NONE };
    for v in &part.needs {
        g.all[*v as usize].op = Op::Param(params.len() as u32);
        params.push(*v);
    }
    let types = part.types_at_the_doors(f);
    let at_the_doors: Vec<V> = types.iter().map(|t| param(&mut g, &mut params, *t)).collect();
    let mut to_doors: Vec<To> = part.doors.iter().map(|d| {
        let own: Map<V, V> = by_type(f, d.to, &types).into_iter().zip(&at_the_doors).filter_map(|(v, p)| Some((v?, *p))).collect();
        To { b: d.to, args: f.blocks[d.to as usize].params.iter().map(|p| own.get(p).copied().unwrap_or(*p)).collect() }
    }).collect();
    let last = to_doors.pop().expect("it has a door");
    let end = if to_doors.is_empty() { End::Goto(last) } else { End::Switch(door, to_doors.into_iter().enumerate().map(|(k, t)| (k as i64, t)).collect(), last) };
    g.blocks[0] = Block { params, all: vec![], end, cold: false };
    g.rets = (if part.says_where() { T::I32 } else { T::No }, T::No);
    g.never_returns = part.exits.is_empty();
    g.slots.clear();
    (g.address_params, g.params_nobody_else_uses, g.params_nobody_writes, g.first_param_is_empty_room_for_the_result) = (0, 0, 0, false);

    let own: Set<B> = part.blocks.iter().copied().collect();
    let mut leaves: Map<(Exit, Vec<V>), B> = Map::default();
    for b in &part.blocks {
        let mut end = std::mem::replace(&mut g.blocks[*b as usize].end, End::Never);
        let ways = if let End::Return(l) = end { end = End::Goto(To { b: NONE, args: l }); end.targets_mut() } else { end.targets_mut() };
        for t in ways.filter(|t| !own.contains(&t.b)) {
            let to = (t.b, std::mem::take(&mut t.args));
            t.b = *leaves.entry(to.clone()).or_insert_with(|| {
                let (exit, args) = to;
                let mut all = vec![];
                let brought = &part.exits[part.number(exit) as usize].1;
                for (n, v) in args.into_iter().zip(brought).filter(|(_, x)| **x == Brought::Differs).map(|x| x.0).enumerate() {
                    let to = g.add(Op::Global(memory, (n as u32 * ROOM_FOR_ONE) as i32), T::I64);
                    all.push(g.add(Op::Store(to, 0, v), T::No));
                }
                let end = End::Return(if part.says_where() { vec![g.int(T::I32, part.number(exit))] } else { vec![] });
                g.blocks.push(Block { params: vec![], all, end, cold: false });
                g.blocks.len() as B - 1
            });
        }
        g.blocks[*b as usize].end = end;
    }
    if stack != NONE {
        for b in g.reachable_in_order() {
            find_the_stack(f, &mut g, b, stack, &at);
        }
    }
    let done: Set<V> = (0..f.all.len() as V).filter(|v| matches!(f.op(*v), Op::SlotDone(_))).collect();
    g.blocks.iter_mut().for_each(|b| b.all.retain(|v| !done.contains(v)));
    g
}
/// What had an address on the function's own stack is on that of its caller now.
fn find_the_stack(f: &Func, g: &mut Func, b: B, stack: V, at: &[u32]) {
    let x = std::mem::replace(&mut g.blocks[b as usize], Block { params: vec![], all: vec![], end: End::Never, cold: false });
    let mut here: Map<V, V> = Map::default();
    let mut all = vec![];
    let mut find = |g: &mut Func, all: &mut Vec<V>, v: V| {
        if let (Some(Op::Slot(s, o)), false) = (f.all.get(v as usize).map(|i| i.op), here.contains_key(&v)) {
            let o = g.int(T::I64, at[s as usize] as i64 + o as i64);
            let n = g.add(Op::Bin(Bin::Add, stack, o), T::I64);
            all.push(n);
            here.insert(v, n);
        }
        here.get(&v).copied().unwrap_or(v)
    };
    for i in x.all {
        let mut uses = vec![];
        g.uses(i, &mut |v| uses.push(v));
        let found: Map<V, V> = uses.iter().map(|v| (*v, find(g, &mut all, *v))).collect();
        g.change(i, &mut |v| *v = found[&*v]);
        all.push(i);
    }
    let mut end = x.end;
    let mut uses = vec![];
    end.uses(&mut |v| uses.push(v));
    let found: Map<V, V> = uses.iter().map(|v| (*v, find(g, &mut all, *v))).collect();
    end.change(&mut |v| *v = found[&*v]);
    g.blocks[b as usize] = Block { params: x.params, all, end, cold: x.cold };
}
