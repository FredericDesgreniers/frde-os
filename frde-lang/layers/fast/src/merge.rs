use crate::*;

struct Text {
    params: Vec<T>,
    steps: Vec<(Op, T)>,
    calls: Vec<Call>,
    lists: Vec<Vec<V>>,
    end: End,
}
const FROM_HERE: V = 1 << 31;
impl Text {
    fn of(f: &Func, b: B, same_as: &[B]) -> Text {
        let x = &f.blocks[b as usize];
        let mut here: Map<V, V> = Map::default();
        for v in x.params.iter().chain(&x.all) {
            let n = here.len() as V;
            here.insert(*v, FROM_HERE | n);
        }
        let (mut calls, mut lists) = (vec![], vec![]);
        let mut name = |v: &mut V| *v = *here.get(v).unwrap_or(v);
        let steps = x.all.iter().map(|i| {
            let Ins { mut op, t, .. } = f.all[*i as usize];
            match &mut op {
                Op::Call(c) => {
                    calls.push(f.calls[*c as usize].clone());
                    *c = calls.len() as u32 - 1;
                }
                Op::Special(_, l) => {
                    lists.push(f.args_of_special[*l as usize].clone());
                    *l = lists.len() as u32 - 1;
                }
                _ => {}
            }
            each_use(&mut op, &mut calls, &mut lists, &mut name);
            (op, t)
        }).collect();
        let mut end = x.end.clone();
        end.change(&mut name);
        end.targets_mut().for_each(|t| t.b = same_as[t.b as usize]);
        Text { params: x.params.iter().map(|p| f.t(*p)).collect(), steps, calls, lists, end }
    }
    fn hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::BuildHasher::build_hasher(&Map::<u32, u32>::default().hasher().clone());
        (self.params.len(), &self.steps).hash(&mut h);
        self.end.targets().for_each(|t| (t.b, &t.args).hash(&mut h));
        h.finish()
    }
    fn is(&self, o: &Text) -> bool {
        fn what_counts(Call { to, args, rets, abi, never_returns, effect: _, at: _ }: &Call) -> impl PartialEq + '_ {
            (*to, args, *rets, *abi, *never_returns)
        }
        let same_call = |(a, b): (&Call, &Call)| what_counts(a) == what_counts(b);
        let same_end = match (&self.end, &o.end) {
            (End::Goto(_), End::Goto(_)) | (End::Never, End::Never) => true,
            (End::If(a, ..), End::If(b, ..)) => a == b,
            (End::Switch(a, l, _), End::Switch(b, m, _)) => a == b && l.len() == m.len() && l.iter().zip(m).all(|(x, y)| x.0 == y.0),
            (End::Return(a), End::Return(b)) => a == b,
            _ => false,
        };
        same_end && self.params == o.params && self.steps == o.steps && self.lists == o.lists && self.calls.len() == o.calls.len() && self.calls.iter().zip(&o.calls).all(same_call)
            && self.end.targets().zip(o.end.targets()).all(|(a, b)| same_way(a, b))
    }
}

pub fn blocks_that_do_the_same(f: &mut Func) -> bool {
    let order = f.reachable_in_order();
    let mut home = vec![NONE; f.all.len()];
    for b in &order {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *b);
    }
    let mut is_asked_from_outside = vec![false; f.blocks.len()];
    for b in &order {
        let x = &f.blocks[*b as usize];
        let mut see = |v: V| if home[v as usize] != NONE && home[v as usize] != *b { is_asked_from_outside[home[v as usize] as usize] = true };
        x.all.iter().for_each(|i| f.uses(*i, &mut see));
        x.end.uses(&mut see);
    }
    let mut same_as: Vec<B> = (0..f.blocks.len() as B).collect();
    let mut seen: Map<u64, Vec<(B, Text)>> = Map::default();
    let mut more = false;
    for b in order.iter().rev().copied().filter(|b| *b != 0 && !is_asked_from_outside[*b as usize]) {
        let text = Text::of(f, b, &same_as);
        let there = seen.entry(text.hash()).or_default();
        if let Some((first, _)) = there.iter().find(|x| x.1.is(&text)) {
            same_as[b as usize] = *first;
            f.blocks[*first as usize].cold &= f.blocks[b as usize].cold;
            more = true;
        } else {
            there.push((b, text));
        }
    }
    if more {
        for b in order {
            f.blocks[b as usize].end.targets_mut().for_each(|t| t.b = same_as[t.b as usize]);
        }
    }
    more
}
