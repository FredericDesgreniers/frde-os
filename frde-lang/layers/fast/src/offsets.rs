use crate::*;

struct Indexed {
    address: V,
    scaled: Option<V>,
    index: V,
    by: i64,
}
fn moved_up(f: &Func, v: V) -> Option<(V, i64)> {
    match f.op(v) {
        Op::Bin(Bin::Add, x, n) if f.t(v) == T::I64 && !f.op(x).has_no_block() => f.as_int(n).map(|n| (x, n)),
        _ => None,
    }
}
fn indexed(f: &Func, address: V) -> Option<Indexed> {
    let Op::Bin(Bin::Add, _, x) = f.op(address) else { return None };
    let (scaled, index, scale) = match f.op(x) {
        Op::Bin(Bin::Shl, i, n) if f.as_int(n).is_some_and(|n| (1..4).contains(&n)) => (Some(x), i, f.as_int(n)?),
        _ => (None, x, 0),
    };
    let by = moved_up(f, index)?.1.checked_mul(1 << scale)?;
    (by.unsigned_abs() < 1 << 30).then_some(Indexed { address, scaled, index, by })
}
pub fn move_from_the_index_to_the_address(f: &mut Func) {
    let order = f.reachable_in_order();
    let (mut used, mut read_or_written) = (vec![0u32; f.all.len()], vec![0u32; f.all.len()]);
    let mut farthest = vec![0i64; f.all.len()];
    for b in &order {
        for i in &f.blocks[*b as usize].all {
            f.uses(*i, &mut |v| used[v as usize] += 1);
            if let Op::Load(p, o) | Op::Store(p, o, _) = f.op(*i) {
                read_or_written[p as usize] += 1;
                farthest[p as usize] = farthest[p as usize].max((o as i64).abs());
            }
        }
        f.blocks[*b as usize].end.uses(&mut |v| used[v as usize] += 1);
    }
    let all: Vec<Indexed> = order.iter().flat_map(|b| &f.blocks[*b as usize].all).filter(|i| used[**i as usize] > 0 && used[**i as usize] == read_or_written[**i as usize] && farthest[**i as usize] < 1 << 30).filter_map(|i| indexed(f, *i)).collect();
    let mut only_here = vec![0u32; f.all.len()];
    for x in &all {
        only_here[x.scaled.unwrap_or(x.index) as usize] += 1;
    }
    let mut scaled: Vec<(V, V)> = all.iter().filter_map(|x| x.scaled.map(|s| (s, x.index))).collect();
    scaled.sort_unstable();
    scaled.dedup();
    for (s, i) in scaled {
        let is_nothing_else = only_here[s as usize] == used[s as usize];
        only_here[i as usize] += is_nothing_else as u32;
    }
    let mut by: Map<V, i32> = Map::default();
    let mut above: Map<V, V> = Map::default();
    for x in all {
        if only_here[x.index as usize] != used[x.index as usize] || x.scaled.is_some_and(|s| only_here[s as usize] != used[s as usize]) {
            continue;
        }
        let Some((from, _)) = moved_up(f, x.index).or_else(|| above.get(&x.index).map(|v| (*v, 0))) else { continue };
        above.insert(x.index, from);
        match (x.scaled, &mut f.all[x.address as usize].op) {
            (None, Op::Bin(_, _, i)) => *i = from,
            (Some(s), _) => if let Op::Bin(_, i, _) = &mut f.all[s as usize].op { *i = from },
            _ => unreachable!(),
        }
        by.insert(x.address, x.by as i32);
    }
    if by.is_empty() {
        return;
    }
    for b in order {
        for i in &f.blocks[b as usize].all {
            if let Op::Load(p, o) | Op::Store(p, o, _) = &mut f.all[*i as usize].op {
                *o += by.get(p).copied().unwrap_or(0);
            }
        }
    }
    drop_unused_once(f);
}
