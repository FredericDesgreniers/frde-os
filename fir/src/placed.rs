//! Looks over what `regs.rs` decided, without knowing how it did: goes through the whole function and
//! follows which values are in each register and in each place on the stack. Whatever is read has to be
//! there still, on every way that leads to it.
//!
//! This is part of the compiler when it tests itself (`check.sh`), and it's right for this function
//! whatever `regs.rs` does wrong: it's about the result.
use crate::{ir::*, regs::*, util::*};

/// Which values are in each place. More than one if they are the same.
type State = Map<u32, Vec<V>>;
fn key(l: Loc) -> Option<u32> {
    match l {
        Loc::No => None,
        Loc::R(r) => Some(r as u32),
        Loc::S(s) => Some(100 + s),
    }
}
/// The value is a new one now. What it was the time before is nowhere.
fn put(s: &mut State, at: Option<u32>, v: V) {
    s.values_mut().for_each(|l| l.retain(|x| *x != v));
    if let Some(k) = at {
        s.insert(k, vec![v]);
    }
}
pub fn check(f: &Func, p: &Plan) -> Result<(), String> {
    let holds = |s: &State, v: V| key(p.loc[v as usize]).is_some_and(|k| s.get(&k).is_some_and(|l| l.contains(&v)));
    let mut into: Vec<Option<State>> = vec![None; f.blocks.len()];
    let mut start = State::default();
    for v in &f.blocks[0].params {
        if let Some(k) = key(p.loc[*v as usize]) {
            if start.insert(k, vec![*v]).is_some() {
                return Err(format!("two parameters are in the place of v{v}"));
            }
        }
    }
    into[0] = Some(start);
    let mut todo = vec![0 as B];
    while let Some(b) = todo.pop() {
        let mut s = into[b as usize].clone().unwrap();
        let x = &f.blocks[b as usize];
        for i in x.all.iter().copied().filter(|i| !p.fold[*i as usize]) {
            let rule = rule(f, &p.fold, i);
            let mut wrong = None;
            reads(f, &p.fold, i, &mut |v, n| {
                if !holds(&s, v) {
                    wrong = Some(format!("v{i} in block {b} reads v{v}, which isn't in {:?}", p.loc[v as usize]));
                }
                if let Loc::R(r) = p.loc[v as usize] {
                    if rule.late >> n.min(31) & 1 == 1 && !rule.after && p.loc[i as usize] == Loc::R(r) {
                        wrong = Some(format!("v{i} in block {b} is written over v{v} before that is read"));
                    }
                    if rule.late >> n.min(31) & 1 == 1 && rule.takes >> r & 1 == 1 {
                        wrong = Some(format!("v{i} in block {b} writes to {r} before it reads v{v} from there"));
                    }
                }
            });
            if let Some(w) = wrong {
                return Err(w);
            }
            (0..32).filter(|r| rule.takes >> r & 1 == 1).for_each(|r| drop(s.remove(&r)));
            if f.t(i) != crate::layout::T::No {
                put(&mut s, key(p.loc[i as usize]), i);
            }
        }
        let mut wrong = None;
        end_reads(f, &p.fold, &x.end, &mut |v| {
            if !holds(&s, v) {
                wrong = Some(format!("the end of block {b} reads v{v}, which isn't in {:?}", p.loc[v as usize]));
            }
        });
        if let Some(w) = wrong {
            return Err(w);
        }
        for t in x.end.targets() {
            // All of them move at the same time.
            let params = &f.blocks[t.b as usize].params;
            let from: Vec<Vec<V>> = t.args.iter().map(|a| key(p.loc[*a as usize]).and_then(|k| s.get(&k)).filter(|_| !f.op(*a).floats()).cloned().unwrap_or_default()).collect();
            let mut n = s.clone();
            n.values_mut().for_each(|l| l.retain(|x| !params.contains(x)));
            for ((q, _), mut same) in params.iter().zip(&t.args).zip(from) {
                if let Some(k) = key(p.loc[*q as usize]) {
                    same.retain(|x| !params.contains(x));
                    same.push(*q);
                    n.insert(k, same);
                }
            }
            for (a, q) in params.iter().enumerate() {
                if key(p.loc[*q as usize]).is_some() && params[..a].iter().any(|o| p.loc[*o as usize] == p.loc[*q as usize]) {
                    return Err(format!("v{q} shares its place with another parameter of block {}", t.b));
                }
            }
            // Only what is there on every way is there.
            let to = &mut into[t.b as usize];
            let more = match to {
                None => {
                    *to = Some(n);
                    true
                }
                Some(old) => {
                    let before: usize = old.values().map(|l| l.len()).sum();
                    old.iter_mut().for_each(|(k, l)| l.retain(|v| n.get(k).is_some_and(|m| m.contains(v))));
                    old.values().map(|l| l.len()).sum::<usize>() < before
                }
            };
            if more && !todo.contains(&t.b) {
                todo.push(t.b);
            }
        }
    }
    Ok(())
}
