use frde_ir::*;
use std::hash::{Hash, Hasher};

pub fn hash_without_whom_it_calls(f: &Func) -> u64 {
    let mut h = frde_base::Fx::default();
    (f.rets, f.address_params, f.params_nobody_else_uses, f.params_nobody_writes).hash(&mut h);
    f.all.iter().for_each(|i| (i.op, i.t, i.of).hash(&mut h));
    f.slots.iter().for_each(|s| (s.size, s.align, s.used_bytes).hash(&mut h));
    for b in &f.blocks {
        (b.all.len(), b.cold).hash(&mut h);
        b.end.targets().for_each(|t| t.b.hash(&mut h));
        b.end.uses(&mut |v| v.hash(&mut h));
    }
    f.calls.iter().for_each(|c| (&c.args, c.rets, c.at).hash(&mut h));
    h.finish()
}

pub fn same(f: &Func, g: &Func, same_to_call: &dyn Fn(Gid, Gid) -> bool) -> bool {
    // WHY: Everything is named, without `..`, so that whoever adds something has to say here whether it matters.
    let Func { all, blocks, calls, args_of_special: lists, slots, rets, abi, inline, never_returns: never, has_contract_or_proof: careful, has_error_code: numbered, first_param_is_empty_room_for_the_result: room, address_params: points, params_nobody_else_uses: only, params_nobody_writes: fixed, effect: does, ints: _ } = f;
    let EffectOnMemory { keeps_args: keeps, writes_behind_args: changes, writes_elsewhere: wild, said_to_be_rare: rare } = *does;
    (*rets, *abi, *inline, *never, *careful, *numbered, *room) == (g.rets, g.abi, g.inline, g.never_returns, g.has_contract_or_proof, g.has_error_code, g.first_param_is_empty_room_for_the_result)
        && (*points, *only, *fixed) == (g.address_params, g.params_nobody_else_uses, g.params_nobody_writes)
        && (keeps, changes, wild, rare) == (g.effect.keeps_args, g.effect.writes_behind_args, g.effect.writes_elsewhere, g.effect.said_to_be_rare)
        && *lists == g.args_of_special
        && every(all, &g.all, |Ins { op, t, of }, y| *op == y.op && *t == y.t && *of == y.of)
        && every(slots, &g.slots, |Slot { size, align, used_bytes: used }, y| (*size, *align, *used) == (y.size, y.align, y.used_bytes))
        && every(calls, &g.calls, |Call { to, args, rets, abi, never_returns: never, effect: _, at }, y| {
            let there = match (*to, y.to) {
                (Callee::Global(a), Callee::Global(b)) => same_to_call(a, b),
                (a, b) => a == b,
            };
            there && *args == y.args && (*rets, *abi, *never, *at) == (y.rets, y.abi, y.never_returns, y.at)
        })
        && every(blocks, &g.blocks, |Block { params, all, end, cold }, y| *params == y.params && *all == y.all && *cold == y.cold && ends(end, &y.end))
}
fn every<T>(a: &[T], b: &[T], same: impl Fn(&T, &T) -> bool) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
}
fn ends(a: &End, b: &End) -> bool {
    let to = |a: &To, b: &To| a.b == b.b && a.args == b.args;
    match (a, b) {
        (End::Goto(a), End::Goto(b)) => to(a, b),
        (End::If(c, x, y), End::If(d, p, q)) => c == d && to(x, p) && to(y, q),
        (End::Switch(c, l, x), End::Switch(d, m, y)) => c == d && to(x, y) && every(l, m, |x, y| x.0 == y.0 && to(&x.1, &y.1)),
        (End::Return(l), End::Return(m)) => l == m,
        (End::Never, End::Never) => true,
        _ => false,
    }
}
