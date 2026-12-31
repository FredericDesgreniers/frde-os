use crate::promote::{Ends, Ssa};
use crate::*;

const MOST_TO_DO_TWICE: usize = 40;
const MOST_WAYS_IN: usize = 16;

fn needs_a_frame(f: &Func, b: B, calls_last: bool) -> bool {
    let x = &f.blocks[b as usize];
    let mut asks_for_slot = false;
    let mut see = |v: V| asks_for_slot |= matches!(f.op(v), Op::Slot(..));
    x.end.uses(&mut see);
    x.all.iter().for_each(|i| f.uses(*i, &mut see));
    let changes_what_others_keep = |x: X86| !matches!(x, X86::Pause | X86::Rdtsc | X86::Syscall | X86::RepMovs | X86::RepStos | X86::WhichOf16AreSame | X86::Are64Same | X86::AnyHighBitOf64);
    let calls = x.all.iter().filter(|i| matches!(f.op(**i), Op::Call(_))).count();
    asks_for_slot || x.cold && !calls_last || calls > calls_last as usize || x.all.iter().any(|i| match f.op(*i) {
        Op::Special(x, _) => changes_what_others_keep(x),
        _ => false,
    })
}
fn reached_from(f: &Func, from: Vec<B>, may_go_on_after: &dyn Fn(B) -> bool) -> Vec<bool> {
    let mut there = vec![false; f.blocks.len()];
    let mut todo = from;
    while let Some(b) = todo.pop() {
        if !std::mem::replace(&mut there[b as usize], true) && may_go_on_after(b) {
            todo.extend(f.blocks[b as usize].end.targets().map(|t| t.b));
        }
    }
    there
}

const FREE_REGISTERS: usize = 7;
fn needs_more_than_the_free_registers(f: &Func, order: &[B], first: &[bool]) -> Vec<bool> {
    let mut home = vec![NONE; f.all.len()];
    for b in order {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *b);
    }
    let has_a_register = |v: V| home[v as usize] != NONE && !f.t(v).is_float() && !f.t(v).is_many() && !matches!(f.op(v), Op::Cmp(..));
    let before = LeadingTo::new(f, order);
    let mut needed_after: Vec<Vec<V>> = vec![vec![]; f.blocks.len()];
    let mut seen = vec![NONE; f.blocks.len()];
    let mut asked: Vec<(V, B)> = vec![];
    for b in order {
        let mut see = |v: V| if has_a_register(v) && home[v as usize] != *b && first[home[v as usize] as usize] { asked.push((v, *b)) };
        f.blocks[*b as usize].all.iter().for_each(|i| f.uses(*i, &mut see));
        f.blocks[*b as usize].end.uses(&mut see);
    }
    asked.sort_unstable();
    asked.dedup();
    for (v, b) in asked {
        let mut todo = vec![b];
        while let Some(b) = todo.pop() {
            if b == home[v as usize] || std::mem::replace(&mut seen[b as usize], v) == v {
                continue;
            }
            for q in &before[b as usize] {
                if first[*q as usize] && !needed_after[*q as usize].contains(&v) {
                    needed_after[*q as usize].push(v);
                }
                todo.push(*q);
            }
        }
    }
    order.iter().map(|b| {
        let x = &f.blocks[*b as usize];
        if !first[*b as usize] {
            return false;
        }
        let mut now = std::mem::take(&mut needed_after[*b as usize]);
        let see = |now: &mut Vec<V>, v: V| if has_a_register(v) && !now.contains(&v) { now.push(v) };
        x.end.uses(&mut |v| see(&mut now, v));
        let mut most = now.len();
        for i in x.all.iter().rev() {
            now.retain(|v| v != i);
            f.uses(*i, &mut |v| see(&mut now, v));
            let apart = match f.op(*i) {
                Op::Bin(Bin::DivS | Bin::DivU | Bin::RemS | Bin::RemU | Bin::HighS | Bin::HighU, ..) => 2,
                Op::Bin(Bin::Shl | Bin::ShrS | Bin::ShrU | Bin::Rol, _, n) if f.as_int(n).is_none() => 1,
                Op::Special(X86::Syscall, _) => FREE_REGISTERS,
                Op::Special(X86::RepMovs | X86::RepStos, _) | Op::CopyApartOrSame(..) => 3,
                Op::Special(..) => 2,
                Op::Atomic(..) => 1,
                _ => 0,
            };
            most = most.max(now.len() + apart);
        }
        most > FREE_REGISTERS
    }).collect()
}
pub fn may_return_from(f: &Func, b: B) -> bool {
    let there = reached_from(f, vec![b], &|_| true);
    (0..f.blocks.len()).any(|b| there[b] && matches!(f.blocks[b].end, End::Return(_)))
}
pub fn blocks_before(f: &Func, frames_start: &[B]) -> Vec<bool> {
    if frames_start.is_empty() {
        return vec![false; f.blocks.len()];
    }
    reached_from(f, vec![0], &|b| !frames_start.contains(&b))
}

pub fn split_off_what_needs_no_frame(f: &Func, ends_in_another: &[bool]) -> Option<(Func, Vec<B>)> {
    let order = f.reachable_in_order();
    let mut needs = vec![false; f.blocks.len()];
    order.iter().for_each(|b| needs[*b as usize] = needs_a_frame(f, *b, ends_in_another[*b as usize]));
    if needs[0] || !needs.contains(&true) {
        return None;
    }
    if order.iter().any(|b| matches!(f.blocks[*b as usize].end, End::Return(_)) && !f.blocks[*b as usize].cold) {
        let first = reached_from(f, vec![0], &|b| !needs[b as usize]);
        order.iter().zip(needs_more_than_the_free_registers(f, &order, &first)).filter(|(_, n)| *n).for_each(|(b, _)| needs[*b as usize] = true);
        if needs[0] {
            return None;
        }
    }
    let often = how_often_each_runs(f);
    let (first, after, both) = loop {
        let mut first = reached_from(f, vec![0], &|b| !needs[b as usize]);
        order.iter().filter(|b| needs[**b as usize]).for_each(|b| first[*b as usize] = false);
        let after = reached_from(f, order.iter().copied().filter(|b| needs[*b as usize]).collect(), &|_| true);
        let both: Vec<B> = order.iter().copied().filter(|b| first[*b as usize] && after[*b as usize]).collect();
        let size = |b: &B| f.blocks[*b as usize].all.len() + 2;
        let mut left = both.iter().map(size).sum::<usize>();
        if left <= MOST_TO_DO_TWICE {
            break (first, after, both);
        }
        let mut rare_first = both;
        rare_first.sort_by(|a, b| often[*a as usize].total_cmp(&often[*b as usize]).then(size(b).cmp(&size(a))));
        for b in rare_first {
            if left > MOST_TO_DO_TWICE {
                needs[b as usize] = true;
                left -= size(&b);
            }
        }
        if needs[0] {
            return None;
        }
    };
    let returns_early = order.iter().any(|b| first[*b as usize] && !f.blocks[*b as usize].cold && matches!(f.blocks[*b as usize].end, End::Return(_)));
    let mut starts: Vec<B> = order.iter().filter(|b| first[**b as usize]).flat_map(|b| f.blocks[*b as usize].end.targets().map(|t| t.b)).filter(|b| needs[*b as usize]).collect();
    starts.sort_unstable();
    starts.dedup();
    let returning = starts.iter().filter(|b| may_return_from(f, **b)).count();
    if after[0] || !returns_early || returning > MOST_WAYS_IN {
        return None;
    }

    let mut home = vec![NONE; f.all.len()];
    for b in order.iter().filter(|b| first[**b as usize]) {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *b);
    }
    let mut vars: Vec<V> = vec![];
    let mut var_of: Map<V, u32> = Map::default();
    let mut asked: Vec<(u32, B)> = vec![];
    for b in order.iter().filter(|b| after[**b as usize]) {
        let mut see = |v: V| {
            if home[v as usize] != NONE && home[v as usize] != *b {
                asked.push((*var_of.entry(v).or_insert_with(|| { vars.push(v); vars.len() as u32 - 1 }), *b));
            }
        };
        f.blocks[*b as usize].all.iter().for_each(|i| f.uses(*i, &mut see));
        f.blocks[*b as usize].end.uses(&mut see);
    }
    asked.sort_unstable();
    asked.dedup();
    let before = LeadingTo::new(f, &order);
    let mut given: Vec<Vec<u32>> = vec![vec![]; starts.len()];
    let mut seen = vec![NONE; f.blocks.len()];
    for (k, b) in &asked {
        let mut todo = vec![*b];
        while let Some(b) = todo.pop() {
            if b == home[vars[*k as usize] as usize] || std::mem::replace(&mut seen[b as usize], *k) == *k {
                continue;
            }
            if let Ok(s) = starts.binary_search(&b) {
                given[s].push(*k);
            }
            todo.extend(before[b as usize].iter().filter(|b| after[**b as usize]));
        }
    }

    let mut g = f.clone();
    let f = &mut g;
    let mut early: Map<V, V> = Map::default();
    let mut early_block: Vec<B> = (0..f.blocks.len() as B).collect();
    for b in &both {
        let old = f.blocks[*b as usize].clone();
        early_block[*b as usize] = f.blocks.len() as B;
        let mut again = |f: &mut Func, v: V| {
            let n = f.add_same_again(v);
            early.insert(v, n);
            n
        };
        let params = old.params.iter().map(|v| again(f, *v)).collect();
        let all = old.all.iter().map(|v| again(f, *v)).collect();
        f.blocks.push(Block { params, all, end: old.end, cold: old.cold });
    }
    let mut frames_start = vec![];
    let mut after_start = vec![];
    for (s, given) in starts.iter().zip(&given) {
        let again = |f: &mut Func, n: usize, v: V| f.add(Op::Param(n as u32), f.t(v));
        let old = f.blocks[*s as usize].params.clone();
        let cold = f.blocks[*s as usize].cold;
        let params: Vec<V> = old.iter().enumerate().map(|(n, v)| again(f, n, *v)).collect();
        let mut args: Vec<V> = given.iter().map(|k| vars[*k as usize]).collect();
        args.iter_mut().for_each(|v| *v = *early.get(v).unwrap_or(v));
        args.extend(&params);
        let inner: Vec<V> = args.iter().enumerate().map(|(n, v)| again(f, n, *v)).collect();
        let start = f.blocks.len() as B;
        f.blocks.push(Block { params, all: vec![], end: End::Goto(To { b: start + 1, args }), cold });
        f.blocks.push(Block { params: inner.clone(), all: vec![], end: End::Goto(To { b: *s, args: inner[given.len()..].to_vec() }), cold });
        frames_start.push(start);
        after_start.push(inner);
    }
    for b in order.iter().filter(|b| first[**b as usize]) {
        let b = early_block[*b as usize];
        let mut change = |v: &mut V| *v = *early.get(v).unwrap_or(v);
        for i in f.blocks[b as usize].all.clone() {
            f.change(i, &mut change);
        }
        let end = &mut f.blocks[b as usize].end;
        end.change(&mut change);
        for t in end.targets_mut() {
            t.b = match starts.binary_search(&t.b) { Ok(s) => frames_start[s], _ => early_block[t.b as usize] };
        }
    }

    let order = f.reachable_in_order();
    let (blocks, had) = (f.blocks.len(), f.blocks.iter().map(|b| b.params.len()).collect::<Vec<_>>());
    let before = LeadingTo::new(f, &order);
    let types = vars.iter().map(|v| f.t(*v)).collect();
    let mut s = Ssa { f, now: Ends::new(blocks, vars.len()), types, before: &before, all_before_are_done: vec![true; blocks], waiting: vec![vec![]; blocks] };
    for (k, v) in vars.iter().enumerate() {
        let h = home[*v as usize];
        if after[h as usize] {
            s.write(k as u32, h, *v);
        }
    }
    for ((start, given), inner) in frames_start.iter().zip(&given).zip(&after_start) {
        given.iter().zip(inner).for_each(|(k, v)| s.write(*k, start + 1, *v));
    }
    for (k, b) in asked {
        let v = s.read(k, b);
        let was = vars[k as usize];
        let mut change = |u: &mut V| if *u == was { *u = v };
        for i in s.f.blocks[b as usize].all.clone() {
            s.f.change(i, &mut change);
        }
        s.f.blocks[b as usize].end.change(&mut change);
    }
    leave_out_params_that_are_always_the_same(f, &order, &before, &had);
    Some((g, frames_start))
}

fn leave_out_params_that_are_always_the_same(f: &mut Func, order: &[B], before: &LeadingTo, had: &[usize]) {
    let mut instead: Map<V, V> = Map::default();
    let look = |instead: &Map<V, V>, mut v: V| {
        while let Some(n) = instead.get(&v) {
            v = *n;
        }
        v
    };
    loop {
        let mut more = false;
        for b in order {
            for (n, p) in f.blocks[*b as usize].params.iter().enumerate().skip(had[*b as usize]) {
                if instead.contains_key(p) {
                    continue;
                }
                let mut others = before[*b as usize].iter().flat_map(|q| f.blocks[*q as usize].end.targets()).filter(|t| t.b == *b).map(|t| look(&instead, t.args[n])).filter(|a| a != p);
                let Some(one) = others.next() else { continue };
                if others.all(|a| a == one) {
                    drop(others);
                    instead.insert(*p, one);
                    more = true;
                }
            }
        }
        if !more {
            break;
        }
    }
    if instead.is_empty() {
        return;
    }
    for b in order {
        let mut end = std::mem::replace(&mut f.blocks[*b as usize].end, End::Never);
        for t in end.targets_mut() {
            let mut n = 0;
            t.args.retain(|_| { n += 1; !f.blocks[t.b as usize].params.get(n - 1).is_some_and(|p| instead.contains_key(p)) });
        }
        end.change(&mut |v| *v = look(&instead, *v));
        f.blocks[*b as usize].end = end;
        for i in f.blocks[*b as usize].all.clone() {
            f.change(i, &mut |v| *v = look(&instead, *v));
        }
    }
    for b in order {
        let mut params = std::mem::take(&mut f.blocks[*b as usize].params);
        params.retain(|p| !instead.contains_key(p));
        params.iter().enumerate().for_each(|(n, p)| if let Op::Param(k) = &mut f.all[*p as usize].op { *k = n as u32 });
        f.blocks[*b as usize].params = params;
    }
}
