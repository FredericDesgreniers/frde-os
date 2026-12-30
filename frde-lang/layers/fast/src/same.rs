use frde_ir::*;
use std::hash::{Hash, Hasher};

pub fn hash_without_whom_it_calls(f: &Func) -> u64 {
    let mut h = frde_base::Fx::default();
    f.all.iter().for_each(|i| i.op.hash(&mut h));
    for b in &f.blocks {
        b.all.len().hash(&mut h);
        b.end.uses(&mut |v| v.hash(&mut h));
    }
    f.calls.iter().for_each(|c| c.args.hash(&mut h));
    h.finish()
}

pub fn same(f: &Func, g: &Func, same_to_call: &dyn Fn(Gid, Gid) -> bool) -> bool {
    // WHY: Everything is named, without `..`, so that whoever adds something has to say here whether it matters.
    let Func { all, blocks, calls, lists, slots, rets, abi, inline, never, careful, numbered, points, only, fixed, does, known: _ } = f;
    let Does { keeps, changes, wild, rare } = *does;
    (*rets, *abi, *inline, *never, *careful, *numbered) == (g.rets, g.abi, g.inline, g.never, g.careful, g.numbered)
        && (*points, *only, *fixed) == (g.points, g.only, g.fixed)
        && (keeps, changes, wild, rare) == (g.does.keeps, g.does.changes, g.does.wild, g.does.rare)
        && *lists == g.lists
        && every(all, &g.all, |Ins { op, t, of }, y| *op == y.op && *t == y.t && *of == y.of)
        && every(slots, &g.slots, |Slot { size, align, used }, y| (*size, *align, *used) == (y.size, y.align, y.used))
        && every(calls, &g.calls, |Call { to, args, rets, abi, never, does: _, at }, y| {
            let there = match (*to, y.to) {
                (Callee::Global(a), Callee::Global(b)) => same_to_call(a, b),
                (a, b) => a == b,
            };
            there && *args == y.args && (*rets, *abi, *never, *at) == (y.rets, y.abi, y.never, y.at)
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
