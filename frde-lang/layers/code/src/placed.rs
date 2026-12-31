//! Looks over what `regs.rs` decided, without knowing how it did: goes through the whole function and
//! follows which values are in each register and in each place on the stack. Whatever is read has to be
//! there still, on every way that leads to it.
//!
//! This is part of the compiler when it tests itself (`check.sh`), and it's right for this function
//! whatever `regs.rs` does wrong: it's about the result.
use crate::regs::*;
use frde_base::*;
use frde_ir::*;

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
    let holds = |s: &State, v: V, at: u32| key(p.at(f, v, at)).is_some_and(|k| s.get(&k).is_some_and(|l| l.contains(&v)));
    // What is in a register from here on, next to where it is on the stack.
    let fetch = |s: &mut State, at: u32| -> Result<(), String> {
        for q in p.pieces.iter().filter(|q| q.from == at && !q.made) {
            let home = s.get(&key(p.loc[q.v as usize]).unwrap()).cloned().unwrap_or_default();
            if !home.contains(&q.v) {
                return Err(format!("v{} isn't on the stack at {at}", q.v));
            }
            s.insert(q.r as u32, home);
        }
        Ok(())
    };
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
        for (k, i) in x.all.iter().copied().enumerate().filter(|i| !p.fold[i.1 as usize]) {
            let at = p.start[b as usize] + 2 + k as u32 * 2;
            fetch(&mut s, at)?;
            let rule = rule(f, &p.fold, i);
            let mut wrong = None;
            reads(f, &p.fold, i, &mut |v, n| {
                if !holds(&s, v, at) {
                    wrong = Some(format!("v{i} in block {b} reads v{v}, which isn't in {:?}", p.loc[v as usize]));
                }
                if let Loc::R(r) = p.at(f, v, at) {
                    if rule.late >> n.min(31) & 1 == 1 && !rule.after && (p.loc[i as usize] == Loc::R(r) || p.made(i) == Some(r)) {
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
            let saved = p.saves.get(&i).map_or(0, |l| l.iter().fold(0, |a, r| a | 1u32 << r));
            (0..32).filter(|r| (rule.takes & !saved) >> r & 1 == 1).for_each(|r| drop(s.remove(&r)));
            if let Op::SecondResult(c) = f.op(i) {
                // The call writes both of its results at the same time.
                let places = |v: V| [key(p.loc[v as usize]), p.made(v).map(|r| r as u32)];
                if places(i).iter().any(|k| k.is_some() && places(c).contains(k)) {
                    return Err(format!("both results of v{c} in block {b} are written to one place"));
                }
            }
            if f.t(i) != T::No {
                put(&mut s, key(p.loc[i as usize]), i);
                if let Some(r) = p.made(i) {
                    s.insert(r as u32, vec![i]);
                }
            }
        }
        let at = p.start[b as usize] + 2 + x.all.len() as u32 * 2;
        fetch(&mut s, at)?;
        let mut wrong = None;
        end_reads(f, &p.fold, &x.end, &mut |v| {
            if !holds(&s, v, at) {
                wrong = Some(format!("the end of block {b} reads v{v}, which isn't in {:?}", p.loc[v as usize]));
            }
        });
        if let Some(w) = wrong {
            return Err(w);
        }
        for t in x.end.targets() {
            // All of them move at the same time.
            let params = &f.blocks[t.b as usize].params;
            let from: Vec<Vec<V>> = t.args.iter().map(|a| key(p.at(f, *a, at)).and_then(|k| s.get(&k)).filter(|_| !f.op(*a).has_no_block()).cloned().unwrap_or_default()).collect();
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
