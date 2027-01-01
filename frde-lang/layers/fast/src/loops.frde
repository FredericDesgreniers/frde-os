use crate::*;

struct Twin {
    first: B,
    second: B,
    in_second: Map<V, V>,
}
#[derive(Default)]
struct Twins {
    all: Vec<Twin>,
}
fn can_copy(f: &Func, b: B, most: usize) -> bool {
    let x = &f.blocks[b as usize];
    x.all.len() <= most && x.all.iter().all(|i| !matches!(f.op(*i), Op::Call(_) | Op::Special(..) | Op::SecondResult(_)))
}
impl Twins {
    fn copy(&mut self, f: &mut Func, n: B, args: Option<&[V]>) -> B {
        self.copy_after(f, n, args, Map::default())
    }
    fn copy_after(&mut self, f: &mut Func, n: B, args: Option<&[V]>, mut in_second: Map<V, V>) -> B {
        let old = f.blocks[n as usize].clone();
        let mut x = Block { params: vec![], all: Vec::with_capacity(old.all.len()), end: old.end, cold: old.cold };
        for (i, p) in old.params.iter().enumerate() {
            let v = match args {
                Some(a) => a[i],
                None => {
                    let v = f.add(Op::Param(i as u32), f.t(*p));
                    x.params.push(v);
                    v
                }
            };
            in_second.insert(*p, v);
        }
        for i in &old.all {
            let Ins { mut op, t, of } = f.all[*i as usize];
            if matches!(op, Op::Call(_) | Op::Special(..)) {
                let v = f.add_same_again(*i);
                f.change(v, &mut |v| *v = *in_second.get(v).unwrap_or(v));
                x.all.push(v);
                in_second.insert(*i, v);
                continue;
            }
            each_use(&mut op, &mut [], &mut [], &mut |v| *v = *in_second.get(v).unwrap_or(v));
            let v = f.known_or_made_simpler(&mut op, t);
            if op == Op::Gone {
                continue;
            }
            let v = v.unwrap_or_else(|| {
                let v = f.add(op, t);
                f.all[v as usize].of = of;
                x.all.push(v);
                v
            });
            in_second.insert(*i, v);
        }
        x.end.change(&mut |v| *v = *in_second.get(v).unwrap_or(v));
        f.blocks.push(x);
        let b = f.blocks.len() as B - 1;
        self.all.push(Twin { first: n, second: b, in_second });
        b
    }
    fn send_values_through_the_stack(self, f: &mut Func) {
        let mut home = vec![NONE; f.all.len()];
        for Twin { first, .. } in &self.all {
            let x = &f.blocks[*first as usize];
            x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *first);
        }
        let mut todo: Vec<V> = vec![];
        let mut touched = vec![false; f.blocks.len()];
        for b in 0..f.blocks.len() as B {
            let mut see = |v: V| {
                if home[v as usize] != NONE && home[v as usize] != b {
                    todo.push(v);
                    touched[b as usize] = true;
                }
            };
            f.blocks[b as usize].all.iter().for_each(|i| f.uses(*i, &mut see));
            f.blocks[b as usize].end.uses(&mut see);
        }
        let mut slots: Map<V, u32> = Map::default();
        while let Some(v) = todo.pop() {
            if slots.contains_key(&v) {
                continue;
            }
            let t = f.t(v);
            slots.insert(v, f.slot(t.size(), t.size()));
            for Twin { second, in_second, .. } in self.all.iter().filter(|x| x.first == home[v as usize]) {
                let given = in_second[&v];
                let is_from_a_block_that_has_a_twin = home.get(given as usize).is_some_and(|h| *h != NONE);
                if is_from_a_block_that_has_a_twin {
                    touched[*second as usize] = true;
                    todo.push(given);
                }
            }
        }
        if slots.is_empty() {
            return;
        }
        let mut done: Set<B> = Set::default();
        for Twin { first, second, in_second } in &self.all {
            let x = &f.blocks[*first as usize];
            let mine: Vec<(V, u32)> = x.params.iter().chain(&x.all).filter_map(|v| slots.get(v).map(|s| (*v, *s))).collect();
            let keep = |f: &mut Func, b: B, get: &dyn Fn(V) -> V| {
                for (v, s) in &mine {
                    let v = get(*v);
                    let p = f.add(Op::Slot(*s, 0), T::I64);
                    let i = f.add(Op::Store(p, 0, v), T::No);
                    f.blocks[b as usize].all.push(i);
                }
            };
            if done.insert(*first) {
                keep(f, *first, &|v| v);
            }
            keep(f, *second, &|v| in_second[&v]);
        }
        for b in 0..f.blocks.len() as B {
            if !touched[b as usize] {
                continue;
            }
            let mut here: Map<V, V> = Map::default();
            let mut x = std::mem::replace(&mut f.blocks[b as usize], Block { params: vec![], all: vec![], end: End::Never, cold: false });
            let mut all = Vec::with_capacity(x.all.len() + 2);
            let mut get = |v: V, f: &mut Func, all: &mut Vec<V>| -> V {
                if v as usize >= home.len() || home[v as usize] == NONE || home[v as usize] == b {
                    return v;
                }
                *here.entry(v).or_insert_with(|| {
                    let t = f.t(v);
                    let p = f.add(Op::Slot(slots[&v], 0), T::I64);
                    let l = f.add(Op::Load(p, 0), t);
                    all.push(l);
                    l
                })
            };
            for i in x.all {
                let mut l = vec![];
                f.uses(i, &mut |v| l.push(v));
                let l: Vec<(V, V)> = l.into_iter().map(|v| (v, get(v, f, &mut all))).collect();
                f.change(i, &mut |v| *v = l.iter().find(|x| x.0 == *v).unwrap().1);
                all.push(i);
            }
            let mut l = vec![];
            x.end.uses(&mut |v| l.push(v));
            let l: Vec<(V, V)> = l.into_iter().map(|v| (v, get(v, f, &mut all))).collect();
            x.end.change(&mut |v| *v = l.iter().find(|x| x.0 == *v).unwrap().1);
            x.all = all;
            f.blocks[b as usize] = x;
        }
    }
}

pub fn thread_jumps(f: &mut Watched) -> bool {
    let over = f.over();
    let order = &over.order;
    let mut at = vec![NONE; f.blocks.len()];
    order.iter().enumerate().for_each(|(i, b)| at[*b as usize] = i as u32);
    let mut head_of_loop = vec![false; f.blocks.len()];
    for b in order {
        for t in f.blocks[*b as usize].end.targets() {
            head_of_loop[t.b as usize] |= at[t.b as usize] <= at[*b as usize];
        }
    }
    let mut last_way_in = vec![NONE; f.blocks.len()];
    let mut ways_in = vec![0; f.blocks.len()];
    for b in order {
        for t in f.blocks[*b as usize].end.targets() {
            last_way_in[t.b as usize] = *b;
            ways_in[t.b as usize] += 1;
        }
    }
    let mut twins = Twins::default();
    let most = 16 + order.len() / 2;
    for b in order {
        if f.blocks[*b as usize].cold {
            continue;
        }
        let count = f.blocks[*b as usize].end.targets().count();
        for k in 0..count {
            let t = f.blocks[*b as usize].end.targets().nth(k).unwrap();
            let n = t.b;
            // WHY: a way into a loop that goes past its head would make it something else than a loop.
            if n == *b || head_of_loop[n as usize] || twins.all.len() >= most {
                continue;
            }
            let (End::If(c, ..) | End::Switch(c, ..)) = f.blocks[n as usize].end else { continue };
            let mut tested_on_the_way_here = None;
            let (mut a, mut to) = (*b, n);
            for up in 0..8 {
                match &f.blocks[a as usize].end {
                    End::If(_, x, y) if x.b != to && y.b != to => break,
                    End::If(d, x, y) if x.b != y.b => {
                        let given = |v: V| f.blocks[n as usize].params.iter().position(|p| *p == v).map_or(v, |k| t.args[k]);
                        let is_so = if *d == c { Some(x.b == to) } else { follows_from_another(f, (*d, x.b == to), c, given) };
                        tested_on_the_way_here = is_so.map(|x| x as i64);
                        if is_so.is_some() {
                            break;
                        }
                    }
                    _ => {}
                }
                if ways_in.get(a as usize) != Some(&1) || up == 7 {
                    break;
                }
                (to, a) = (a, last_way_in[a as usize]);
            }
            let args = t.args.clone();
            if tested_on_the_way_here.is_none() && !args.iter().any(|v| f.op(*v).has_no_block()) || !can_copy(f, n, 8) || f.op(c).has_no_block() {
                continue;
            }
            let Some(r) = tested_on_the_way_here.or_else(|| known_if_given(&args, f.to_change(), n, c, 6)) else { continue };
            let f = f.to_change();
            let m = twins.copy(f, n, Some(&args));
            let to = match &f.blocks[m as usize].end {
                End::If(_, x, y) => if r != 0 { x } else { y },
                End::Switch(_, l, d) => l.iter().find(|x| x.0 == r).map_or(d, |x| &x.1),
                _ => unreachable!(),
            }.clone();
            f.blocks[m as usize].end = End::Goto(to);
            *f.blocks[*b as usize].end.targets_mut().nth(k).unwrap() = To::new(m);
        }
    }
    if twins.all.is_empty() {
        return false;
    }
    twins.send_values_through_the_stack(f.to_change());
    true
}
fn follows_from_another(f: &Func, (known, is_so): (V, bool), asked: V, given: impl Fn(V) -> V) -> Option<bool> {
    let (Op::Cmp(k, x, y), Op::Cmp(c, p, q)) = (f.op(known), f.op(asked)) else { return None };
    let (p, q) = (given(p), given(q));
    let t = f.t(x);
    if x != p || t.is_float() || t.is_many() {
        return None;
    }
    let k = if is_so { k } else { k.not() };
    const LESS: u8 = 1;
    const SAME: u8 = 2;
    const MORE: u8 = 4;
    let kind = |c| match c {
        Cc::Eq => (SAME, None),
        Cc::Ne => (LESS | MORE, None),
        Cc::LtS => (LESS, Some(true)),
        Cc::LeS => (LESS | SAME, Some(true)),
        Cc::GtS => (MORE, Some(true)),
        Cc::GeS => (MORE | SAME, Some(true)),
        Cc::LtU => (LESS, Some(false)),
        Cc::LeU => (LESS | SAME, Some(false)),
        Cc::GtU => (MORE, Some(false)),
        Cc::GeU => (MORE | SAME, Some(false)),
    };
    let ((can_be, signed), (asks, asks_signed)) = (kind(k), kind(c));
    let signed = match (signed, asks_signed) {
        (Some(a), Some(b)) if a != b => return None,
        (a, b) => a.or(b).unwrap_or(false),
    };
    let answer = |can_be: u8| if can_be & !asks == 0 { Some(true) } else if can_be & asks == 0 { Some(false) } else { None };
    if y == q {
        return answer(can_be);
    }
    let (a, b) = (f.as_int(y)?, f.as_int(q)?);
    let whole = |n: i64| if signed { sign(n, t) as i128 } else { cut(n, t) as u64 as i128 };
    let (a, b) = (whole(a), whole(b));
    if a == b {
        return answer(can_be);
    }
    let from_here = if b < a { MORE } else { LESS };
    let next_to_it = a.abs_diff(b) == 1;
    match can_be {
        SAME => answer(from_here),
        LESS if a < b => answer(LESS),
        MORE if a > b => answer(MORE),
        LESS if next_to_it => answer(LESS | SAME),
        MORE if next_to_it => answer(MORE | SAME),
        3 if a < b => answer(LESS),
        6 if a > b => answer(MORE),
        _ => None,
    }
}
fn known_if_given(args: &[V], f: &mut Func, b: B, v: V, deep: u32) -> Option<i64> {
    let get = |f: &mut Func, v: V| -> Option<V> {
        if f.op(v).has_no_block() {
            return Some(v);
        }
        if let Some(i) = f.blocks[b as usize].params.iter().position(|p| *p == v) {
            return Some(args[i]).filter(|v| f.op(*v).has_no_block());
        }
        if deep == 0 || !f.blocks[b as usize].all.contains(&v) {
            return None;
        }
        let n = known_if_given(args, f, b, v, deep - 1)?;
        Some(f.int(f.t(v), n))
    };
    let Ins { mut op, t, .. } = f.all[v as usize];
    match &mut op {
        Op::Param(_) => return get(f, v).and_then(|v| f.as_int(v)),
        Op::Int(n) => return Some(*n),
        Op::Cmp(_, x, y) | Op::Bin(_, x, y) => (*x, *y) = (get(f, *x)?, get(f, *y)?),
        Op::Conv(_, x) => *x = get(f, *x)?,
        Op::Select(c, x, y) => {
            let c = get(f, *c)?;
            let v = if f.as_int(c)? != 0 { *x } else { *y };
            return get(f, v).and_then(|v| f.as_int(v));
        }
        _ => return None,
    }
    let v = f.known_or_made_simpler(&mut op, t)?;
    f.as_int(v)
}
pub fn test_at_their_end(f: &mut Watched) -> bool {
    let over = f.over();
    let mut all = loops_inner_first(f, &over);
    let mut twins = Twins::default();
    for i in 0..all.len() {
        let (inner, rest) = all.split_at_mut(i + 1);
        let l = &inner[i];
        let h = l.head;
        let within = |b: B| l.inside.get(b as usize).copied().unwrap_or(false);
        let End::If(_, x, y) = &f.blocks[h as usize].end else { continue };
        if h == 0 || within(x.b) == within(y.b) || l.leading_back.contains(&h) || !can_copy(f, h, 12) || f.blocks[h as usize].cold {
            continue;
        }
        let from: Vec<B> = (0..f.blocks.len() as B).filter(|b| !within(*b) && f.blocks[*b as usize].end.targets().any(|t| t.b == h)).collect();
        let f = f.to_change();
        let n = twins.copy(f, h, None);
        for b in from {
            f.blocks[b as usize].end.targets_mut().filter(|t| t.b == h).for_each(|t| t.b = n);
        }
        for o in rest {
            if o.inside[h as usize] {
                o.inside.resize(f.blocks.len(), false);
                o.inside[n as usize] = true;
            }
        }
    }
    if twins.all.is_empty() {
        return false;
    }
    twins.send_values_through_the_stack(f.to_change());
    true
}

const MOST_TIMES_TO_COUNT: usize = 1000;
const MOST_STEPS_IN_A_RING: usize = 420;
pub fn unroll_single_blocks(f: &mut Watched) -> bool {
    let mut before_that_can_be_reached = vec![vec![]; f.blocks.len()];
    for b in f.over().order.iter().copied() {
        f.blocks[b as usize].end.targets().for_each(|t| before_that_can_be_reached[t.b as usize].push(b));
    }
    let mut twins = Twins::default();
    for h in 1..f.blocks.len() as B {
        let x = &f.blocks[h as usize];
        let End::If(c, a, b) = &x.end else { continue };
        if (a.b == h) == (b.b == h) || x.cold || !can_copy(f, h, 40) {
            continue;
        }
        let stays = a.b == h;
        let (back, out) = if stays { (a.clone(), b.clone()) } else { (b.clone(), a.clone()) };
        let from: Vec<B> = before_that_can_be_reached[h as usize].iter().copied().filter(|b| *b != h).collect();
        let [from] = from[..] else { continue };
        let first: Vec<To> = f.blocks[from as usize].end.targets().filter(|t| t.b == h).cloned().collect();
        let comes_right_after_one_that_was_unrolled = twins.all.iter().any(|x| x.first == from);
        let ([first], false) = (&first[..], comes_right_after_one_that_was_unrolled) else { continue };
        let Op::Cmp(cc, i, n) = f.op(*c) else { continue };
        let Some(n) = f.as_int(n) else { continue };
        let (p, ahead) = match f.op(i) {
            Op::Bin(Bin::Add, p, k) if f.as_int(k).is_some() => (p, f.as_int(k).unwrap()),
            _ => (i, 0),
        };
        let Some(k) = x.params.iter().position(|q| *q == p) else { continue };
        let Some(mut now) = f.as_int(first.args[k]) else { continue };
        let step = match f.op(back.args[k]) {
            Op::Bin(Bin::Add, q, s) if q == p && f.as_int(s).is_some() => f.as_int(s).unwrap(),
            _ => continue,
        };
        let t = f.t(p);
        let mut times = 1;
        while compare(cc, sign(now.wrapping_add(ahead), t), n, t) == stays && times < 17 {
            now = sign(now.wrapping_add(step), t);
            times += 1;
        }
        if times > 16 || times * x.all.len() > 250 {
            let passed_on = back.args.iter().enumerate().filter(|(k, v)| x.params.iter().position(|q| q == *v).is_some_and(|q| q != *k)).count();
            let size = x.all.len();
            while times <= MOST_TIMES_TO_COUNT && compare(cc, sign(now.wrapping_add(ahead), t), n, t) == stays {
                now = sign(now.wrapping_add(step), t);
                times += 1;
            }
            let together = [8, 4].into_iter().find(|n| times % n == 0 && n * size <= MOST_STEPS_IN_A_RING);
            if let (Some(together), true, true) = (together, passed_on >= 3, times <= MOST_TIMES_TO_COUNT) {
                let end = f.blocks[h as usize].end.clone();
                let (mut args, mut last) = (back.args.clone(), h);
                for _ in 1..together {
                    let f = f.to_change();
                    let b = twins.copy(f, h, None);
                    let in_second = &twins.all.last().unwrap().in_second;
                    let to = |v: &V| *in_second.get(v).unwrap_or(v);
                    let given = std::mem::replace(&mut args, back.args.iter().map(to).collect());
                    let mut end = end.clone();
                    end.change(&mut |v| *v = to(v));
                    f.blocks[b as usize].end = end;
                    f.blocks[last as usize].end = End::Goto(To { b, args: given });
                    last = b;
                }
            }
            continue;
        }
        let mut args = first.args.clone();
        let mut last = NONE;
        for _ in 0..times {
            let f = f.to_change();
            let b = twins.copy(f, h, Some(&args));
            let in_second = &twins.all.last().unwrap().in_second;
            let to = |v: &V| *in_second.get(v).unwrap_or(v);
            args = back.args.iter().map(to).collect();
            f.blocks[b as usize].end = End::Goto(To { b: out.b, args: out.args.iter().map(to).collect() });
            if last == NONE {
                f.blocks[from as usize].end.targets_mut().filter(|t| t.b == h).for_each(|t| *t = To::new(b));
            } else {
                f.blocks[last as usize].end = End::Goto(To::new(b));
            }
            last = b;
        }
    }
    if twins.all.is_empty() {
        return false;
    }
    twins.send_values_through_the_stack(f.to_change());
    true
}

fn times_if_always_as_many(f: &Func, h: B, within: &dyn Fn(B) -> bool, tests: &[B], first: &[V], back: &[V]) -> Option<usize> {
    tests.iter().find_map(|b| {
        let End::If(c, x, y) = &f.blocks[*b as usize].end else { return None };
        let stays = within(x.b);
        let Op::Cmp(cc, i, n) = f.op(*c) else { return None };
        let n = f.as_int(n).filter(|_| stays != within(y.b))?;
        let (p, ahead) = match f.op(i) {
            Op::Bin(Bin::Add, p, k) if f.as_int(k).is_some() => (p, f.as_int(k)?),
            _ => (i, 0),
        };
        let params = &f.blocks[h as usize].params;
        let k = params.iter().position(|q| *q == p)?;
        let mut params_now: Vec<Option<i64>> = first.iter().map(|v| f.as_int(*v)).collect();
        let next = |params_now: &[Option<i64>], v: V| {
            let (p, by) = match f.op(v) {
                Op::Int(n) => return Some(n),
                Op::Bin(Bin::Add, q, s) | Op::CheckedBin(Bin::Add, _, q, s, _) => (q, f.as_int(s)?),
                _ => (v, 0),
            };
            params_now[params.iter().position(|q| *q == p)?].map(|n| sign(n.wrapping_add(by), f.t(v)))
        };
        for i in 1..17 {
            if compare(cc, sign(params_now[k]?.wrapping_add(ahead), f.t(p)), n, f.t(p)) != stays {
                return Some(i);
            }
            params_now = back.iter().map(|v| next(&params_now, *v)).collect();
        }
        None
    })
}
pub fn unroll_several_blocks(f: &mut Watched) -> bool {
    let over = f.over();
    let all = loops_inner_first(f, &over);
    let mut twins = Twins::default();
    let mut touches_one_that_was_unrolled = vec![false; f.blocks.len()];
    for l in &all {
        let h = l.head;
        let (within, [latch]) = (|b: B| l.inside.get(b as usize).copied().unwrap_or(false), &l.leading_back[..]) else { continue };
        let blocks: Vec<B> = over.order.iter().copied().filter(|b| within(*b)).collect();
        if blocks.len() < 2 || blocks.len() > 12 || h == 0 || all.iter().any(|o| o.head != h && within(o.head)) {
            continue;
        }
        let from: Vec<B> = over.before[h as usize].iter().copied().filter(|b| !within(*b)).collect();
        let [from] = from[..] else { continue };
        if touches_one_that_was_unrolled[from as usize] || blocks.iter().any(|b| touches_one_that_was_unrolled[*b as usize] || f.blocks[*b as usize].cold || f.blocks[*b as usize].all.len() > 40) {
            continue;
        }
        let args = |f: &Func, b: B| -> Vec<Vec<V>> { f.blocks[b as usize].end.targets().filter(|t| t.b == h).map(|t| t.args.clone()).collect() };
        let (first, back) = (args(f, from), args(f, *latch));
        let ([first], [back]) = (&first[..], &back[..]) else { continue };
        let tests: Vec<B> = blocks.iter().copied().filter(|b| over.dominates(*b, *latch)).collect();
        let Some(times) = times_if_always_as_many(f, h, &within, &tests, first, back) else { continue };
        if times * blocks.iter().map(|b| f.blocks[*b as usize].all.len() + 1).sum::<usize>() > 160 {
            continue;
        }
        let (mut args, mut last) = (first.clone(), from);
        let f = f.to_change();
        for _ in 0..times {
            let mut map: Map<V, V> = Map::default();
            let start = f.blocks.len() as B;
            for b in &blocks {
                twins.copy_after(f, *b, (*b == h).then_some(&args), map);
                map = twins.all.last().unwrap().in_second.clone();
            }
            f.blocks[last as usize].end.targets_mut().filter(|t| t.b == h).for_each(|t| *t = To::new(start));
            for k in 0..blocks.len() {
                for t in f.blocks[start as usize + k].end.targets_mut().filter(|t| t.b != h) {
                    if let Some(k) = blocks.iter().position(|b| *b == t.b) {
                        t.b = start + k as B;
                    }
                }
            }
            args = back.iter().map(|v| *map.get(v).unwrap_or(v)).collect();
            last = start + blocks.iter().position(|b| b == latch).unwrap() as B;
        }
        blocks.iter().chain([&from]).for_each(|b| touches_one_that_was_unrolled[*b as usize] = true);
    }
    if twins.all.is_empty() {
        return false;
    }
    twins.send_values_through_the_stack(f.to_change());
    true
}

const BEFORE_THE_LOOP: B = NONE - 1;
struct Added {
    block: B,
    before_loop: B,
}
pub fn move_out_what_stays_the_same(f: &mut Watched) -> bool {
    let over = f.over();
    let all = loops_inner_first(f, &over);
    if all.is_empty() {
        return false;
    }
    let whose = f.whose();
    let f = f.to_change();
    let mut home = vec![NONE; f.all.len()];
    for b in &over.order {
        let x = &f.blocks[*b as usize];
        x.params.iter().chain(&x.all).for_each(|v| home[*v as usize] = *b);
    }
    let mut more = false;
    let mut added: Vec<Added> = vec![];
    for l in &all {
        if l.head == 0 || f.blocks[l.head as usize].cold {
            continue;
        }
        let within = |b: B, added: &[Added]| match l.inside.get(b as usize) {
            Some(i) => *i,
            None => added.iter().any(|a| a.block == b && l.inside[a.before_loop as usize] && a.before_loop != l.head),
        };
        let blocks: Vec<B> = over.order.iter().copied().filter(|b| l.inside[*b as usize]).flat_map(|b| added.iter().filter(move |a| a.before_loop == b && b != l.head).map(|a| a.block).chain([b])).collect();
        let mut writes: Vec<(V, i32, u64)> = vec![];
        let mut calls: Vec<V> = vec![];
        for b in &blocks {
            for i in &f.blocks[*b as usize].all {
                match f.op(*i) {
                    Op::Store(p, o, v) => writes.push((p, o, f.t(v).size())),
                    Op::CopyApartOrSame(p, _, n) => writes.push((p, 0, n as u64)),
                    Op::Fill(p, _, n) | Op::CopyOverlapping(p, _, n) => writes.push((p, 0, f.as_int(n).map_or(1 << 40, |n| n as u64))),
                    Op::Call(_) | Op::Atomic(..) | Op::Fence | Op::Special(..) | Op::VolatileStore(..) => calls.push(*i),
                    _ => {}
                }
            }
        }
        let still = |f: &Func, p: V, o: i32, t: T| {
            writes.len() < 40 && writes.iter().all(|w| whose.write_leaves_alone(f, *w, (p, o, t.size()))) && calls.iter().all(|c| !whose.may_be_changed_by(f, *c, p))
        };
        let mut out: Vec<V> = vec![];
        let mut read: Set<(V, i32, T)> = Set::default();
        for b in &blocks {
            let mut nothing_was_done_yet = *b == l.head;
            let old = std::mem::take(&mut f.blocks[*b as usize].all);
            let mut new = Vec::with_capacity(old.len());
            for i in old {
                let mut same = true;
                f.uses(i, &mut |v| same &= f.op(v).has_no_block() || home[v as usize] != NONE && !within(home[v as usize], &added));
                let goes = same && match f.op(i) {
                    Op::Load(p, o) => (nothing_was_done_yet || read.contains(&(p, o, f.t(i)))) && still(f, p, o, f.t(i)),
                    Op::Bin(Bin::DivS | Bin::DivU | Bin::RemS | Bin::RemU, _, d) if !f.t(i).is_float() => f.as_int(d).is_some_and(|d| d != 0 && d != -1),
                    Op::Bin(b, _, y) => {
                        let the_processor_does_it_along_the_way = !f.t(i).is_float() && f.as_int(y).is_some() && matches!(b, Bin::Add | Bin::Sub);
                        !the_processor_does_it_along_the_way
                    }
                    Op::Un(..) | Op::SpecialThatStays(_) => true,
                    Op::Conv(c, x) => c == Conv::SignedToFloat || c == Conv::FloatToFloat || c == Conv::FloatToSigned || f.t(x).is_float() != f.t(i).is_float(),
                    Op::Select(..) => true,
                    Op::StopIf(..) | Op::StopUnlessLess(..) | Op::CheckedBin(..) => nothing_was_done_yet,
                    _ => false,
                };
                if goes {
                    if let Op::Load(p, o) = f.op(i) {
                        read.insert((p, o, f.t(i)));
                    }
                    out.push(i);
                    home[i as usize] = BEFORE_THE_LOOP;
                    more = true;
                    continue;
                }
                nothing_was_done_yet &= matches!(f.op(i), Op::StopIf(_, CANNOT_FAIL, _) | Op::Note(..)) || f.op(i).can_go_if_unused() || f.op(i).has_no_block();
                new.push(i);
            }
            f.blocks[*b as usize].all = new;
        }
        if out.is_empty() {
            continue;
        }
        let n = f.blocks.len() as B;
        out.iter().for_each(|v| home[*v as usize] = n);
        let mut params = vec![];
        for (i, p) in f.blocks[l.head as usize].params.clone().into_iter().enumerate() {
            let v = f.add(Op::Param(i as u32), f.t(p));
            params.push(v);
        }
        home.resize(f.all.len(), n);
        for b in 0..n {
            if !within(b, &added) {
                f.blocks[b as usize].end.targets_mut().filter(|t| t.b == l.head).for_each(|t| t.b = n);
            }
        }
        f.blocks.push(Block { params: params.clone(), all: out, end: End::Goto(To { b: l.head, args: params }), cold: false });
        added.push(Added { block: n, before_loop: l.head });
    }
    more
}

pub fn keep_large_numbers_in_registers(f: &mut Func) {
    let large = |f: &Func, v: V| f.t(v) == T::I64 && f.as_int(v).is_some_and(|n| i32::try_from(n).is_err() && u32::try_from(n).is_err());
    let plain = |op: Op| matches!(op, Op::Bin(..) | Op::Cmp(..) | Op::Select(..) | Op::Store(..) | Op::CheckedBin(..) | Op::Overflows(..));
    let mut any = false;
    for i in f.blocks.iter().flat_map(|b| &b.all).filter(|i| plain(f.op(**i))) {
        f.uses(*i, &mut |v| any |= large(f, v));
    }
    if !any {
        return;
    }
    let over = Dominators::new(f);
    let mut registers_left = 6;
    let inner_first = loops_inner_first(f, &over);
    for l in inner_first.iter().rev() {
        let blocks: Vec<B> = over.order.iter().copied().filter(|b| l.inside[*b as usize]).collect();
        let calls = |b: B| f.blocks[b as usize].all.iter().any(|i| matches!(f.op(*i), Op::Call(_)));
        if l.head == 0 || blocks.iter().any(|b| calls(*b) && !f.blocks[*b as usize].cold) {
            continue;
        }
        let mut held: Map<V, V> = Map::default();
        let mut list = vec![];
        for b in &blocks {
            for i in &f.blocks[*b as usize].all {
                if plain(f.op(*i)) {
                    f.uses(*i, &mut |v| if large(f, v) && !list.contains(&v) { list.push(v) });
                }
            }
        }
        list.truncate(registers_left);
        registers_left -= list.len();
        let to = over.nearest[l.head as usize] as usize;
        for v in list {
            let h = f.add(Op::HideWhatIsKnown(v), T::I64);
            f.blocks[to].all.insert(0, h);
            held.insert(v, h);
        }
        for i in blocks.iter().flat_map(|b| f.blocks[*b as usize].all.clone()).collect::<Vec<_>>() {
            if plain(f.op(i)) {
                f.change(i, &mut |v| if let Some(h) = held.get(v) { *v = *h });
            }
        }
    }
}

pub enum Choice {
    // WHY: Doing both takes less time than guessing wrongly which way it goes. Any other choice can mostly be foreseen,
    // and then it costs nothing, but waiting for both sides of it does.
    KeptBetweenLimits,
    KnownOnEachWay,
}
pub fn choose_without_jumping(f: &mut Watched, kind: Choice) -> bool {
    let most_steps = match kind {
        Choice::KeptBetweenLimits => 2,
        Choice::KnownOnEachWay => 3,
    };
    let mut ins = vec![0u32; f.blocks.len()];
    let over = f.over();
    let order = &over.order;
    for b in order {
        f.blocks[*b as usize].end.targets().for_each(|t| ins[t.b as usize] += 1);
    }
    let mut more = false;
    for b in order.iter().copied().rev() {
        let End::If(_, x, y) = &f.blocks[b as usize].end else { continue };
        let (x, y) = (x.clone(), y.clone());
        if x.b == y.b || f.blocks[b as usize].cold {
            continue;
        }
        let steps_and_target = |f: &Func, t: &To| -> Option<(Vec<V>, To)> {
            let n = &f.blocks[t.b as usize];
            let End::Goto(to) = &n.end else { return None };
            let cheap = |i: &V| !f.t(*i).is_float() && match f.op(*i) {
                Op::Bin(b, ..) => !matches!(b, Bin::DivS | Bin::DivU | Bin::RemS | Bin::RemU | Bin::HighS | Bin::HighU),
                Op::Conv(_, x) => !f.t(x).is_float(),
                Op::Cmp(_, x, _) => !f.t(x).is_float(),
                Op::Select(..) => true,
                _ => false,
            };
            (ins[t.b as usize] == 1 && t.b != b && n.params.is_empty() && !n.cold && n.all.len() <= most_steps && n.all.iter().all(cheap)).then(|| (n.all.clone(), to.clone()))
        };
        let (p, q) = (steps_and_target(f, &x), steps_and_target(f, &y));
        let arms = [x.b, y.b];
        let (all, u, w) = match (p, q) {
            (Some((a, u)), Some((c, w))) if u.b == w.b => (a.into_iter().chain(c).collect::<Vec<V>>(), u, w),
            (Some((a, u)), _) if u.b == y.b => (a, u, y),
            (_, Some((c, w))) if w.b == x.b => (c, x, w),
            _ => continue,
        };
        let differ: Vec<V> = u.args.iter().zip(&w.args).filter(|(a, b)| a != b).map(|(a, _)| *a).collect();
        // WHY: the loop has to stay one, whether it's left or goes on.
        let one_way_goes_around_a_loop = u.b == b;
        if one_way_goes_around_a_loop || all.len() > most_steps {
            continue;
        }
        let fits = match kind {
            Choice::KnownOnEachWay => {
                let needs_no_choice = |(a, b): (&V, &V)| {
                    let sure = |v: V| f.t(v) == T::I8 && matches!(f.as_int(v), Some(0 | 1));
                    a == b || f.op(*a) == Op::Undef || f.op(*b) == Op::Undef || sure(*a) && f.is_0_or_1(*b) || sure(*b) && f.is_0_or_1(*a)
                };
                u.args.iter().zip(&w.args).all(needs_no_choice)
            }
            Choice::KeptBetweenLimits => all.iter().any(|i| matches!(f.op(*i), Op::Select(..))) && (1..=2).contains(&differ.len()) && !differ.iter().any(|v| f.t(*v).is_float()),
        };
        if !fits {
            continue;
        }
        for t in arms {
            f.to_change().blocks[t as usize].all.retain(|i| !all.contains(i));
        }
        let n = &mut f.to_change().blocks[b as usize];
        n.all.extend(all);
        let End::If(c, ..) = n.end else { unreachable!() };
        n.end = End::If(c, u, w);
        more = true;
    }
    more
}

pub fn count_without_jumping(f: &mut Watched) -> bool {
    let mut ins = vec![0u32; f.blocks.len()];
    let over = f.over();
    let order = &over.order;
    for b in order {
        f.blocks[*b as usize].end.targets().for_each(|t| ins[t.b as usize] += 1);
    }
    let mut more = false;
    for b in order.iter().copied().rev() {
        let End::If(c, x, y) = &f.blocks[b as usize].end else { continue };
        if x.b == y.b || f.blocks[b as usize].cold || !matches!(f.op(*c), Op::Cmp(_, p, _) if !f.t(p).is_float()) {
            continue;
        }
        let (c, x, y) = (*c, x.clone(), y.clone());
        let counts = |one: &To, other: &To| {
            let n = &f.blocks[one.b as usize];
            let (End::Goto(to), [i], 1, false) = (&n.end, &n.all[..], ins[one.b as usize], n.cold) else { return None };
            let Op::Bin(Bin::Add, before, by) = f.op(*i) else { return None };
            let mut differ = to.args.iter().zip(&other.args).filter(|(a, b)| a != b);
            let only_that = differ.next() == Some((i, &before)) && differ.next().is_none();
            (to.b == other.b && to.b != b && only_that && f.t(*i).size() >= 4 && matches!(f.as_int(by), Some(1 | -1))).then(|| (*i, before, f.as_int(by) == Some(1), to.clone()))
        };
        let (i, before, up, to, if_so) = match (counts(&x, &y), counts(&y, &x)) {
            (Some((i, p, up, to)), _) => (i, p, up, to, true),
            (_, Some((i, p, up, to))) => (i, p, up, to, false),
            _ => continue,
        };
        let f = f.to_change();
        let c = if if_so { c } else {
            let Op::Cmp(cc, p, q) = f.op(c) else { unreachable!() };
            let c = f.add(Op::Cmp(cc.not(), p, q), T::I8);
            f.blocks[b as usize].all.push(c);
            c
        };
        let one_or_none = f.add(Op::Conv(Conv::ZeroExtend, c), f.t(i));
        f.all[i as usize].op = Op::Bin(if up { Bin::Add } else { Bin::Sub }, before, one_or_none);
        for t in [x.b, y.b] {
            f.blocks[t as usize].all.retain(|v| *v != i);
        }
        let n = &mut f.blocks[b as usize];
        n.all.extend([one_or_none, i]);
        n.end = End::Goto(to);
        more = true;
    }
    more
}

#[derive(Clone, Copy)]
struct InARowAllAround {
    first: u128,
    count: u128,
}
fn count_of_all(t: T) -> u128 {
    1 << (t.size() * 8)
}
fn those_for_which(c: Cc, n: i64, t: T) -> InARowAllAround {
    let all = count_of_all(t);
    let least = all / 2;
    let n = cut(n, t) as u128;
    let above_least = (n + least) % all;
    let (first, count) = match c {
        Cc::Eq => (n, 1),
        Cc::Ne => ((n + 1) % all, all - 1),
        Cc::LtU => (0, n),
        Cc::LeU => (0, n + 1),
        Cc::GeU => (n, all - n),
        Cc::GtU => ((n + 1) % all, all - n - 1),
        Cc::LtS => (least, above_least),
        Cc::LeS => (least, above_least + 1),
        Cc::GeS => (n, all - above_least),
        Cc::GtS => ((n + 1) % all, all - above_least - 1),
    };
    InARowAllAround { first, count }
}
fn in_both_if_in_a_row(a: InARowAllAround, b: InARowAllAround, all: u128) -> Option<InARowAllAround> {
    let start = (b.first + all - a.first) % all;
    let end = start + b.count;
    let (from, to) = if end <= all {
        (start, end.min(a.count))
    } else if start >= a.count {
        (0, (end - all).min(a.count))
    } else if end == all {
        (start, a.count)
    } else {
        return None;
    };
    Some(InARowAllAround { first: (a.first + from) % all, count: to.saturating_sub(from) })
}
const MOST_TESTS_BETWEEN_BOTH_LIMITS: usize = 6;
fn can_be_left_out(op: Op) -> bool {
    matches!(op, Op::Bin(..) | Op::Un(..) | Op::SpecialThatStays(_) | Op::Conv(..) | Op::Cmp(..) | Op::Select(..) | Op::Overflows(..) | Op::Note(..))
}
pub fn compare_once_with_both_limits(f: &mut Watched) -> bool {
    let over = f.over();
    let order = &over.order;
    let mut ins = vec![0u32; f.blocks.len()];
    for b in order {
        f.blocks[*b as usize].end.targets().for_each(|t| ins[t.b as usize] += 1);
    }
    let mut used = vec![0u32; f.all.len()];
    for b in order {
        let n = &f.blocks[*b as usize];
        n.all.iter().for_each(|i| f.uses(*i, &mut |v| used[v as usize] += 1));
        n.end.uses(&mut |v| used[v as usize] += 1);
    }
    let test = |f: &Func, c: V| match f.op(c) {
        Op::Cmp(k, x, n) if !f.t(x).is_float() && !f.op(x).has_no_block() => f.as_int(n).map(|n| (x, those_for_which(k, n, f.t(x)))),
        _ => None,
    };
    let make = |f: &mut Func, x: V, InARowAllAround { first, count }: InARowAllAround, new: &mut Vec<V>| -> V {
        let t = f.t(x);
        let mut step = |f: &mut Func, op: Op, t: T| {
            let v = f.add(op, t);
            new.push(v);
            v
        };
        let mut y = x;
        if first != 0 && count > 1 {
            let n = f.int(t, (first as i64).wrapping_neg());
            y = step(f, Op::Bin(Bin::Add, x, n), t);
        }
        let n = f.int(t, if count == 1 { first as i64 } else { count as i64 });
        step(f, Op::Cmp(if count == 1 { Cc::Eq } else { Cc::LtU }, y, n), T::I8)
    };
    let mut more = false;
    for b in order.iter().copied().rev() {
        let b = b as usize;
        const ONCE_IN_A_LATER_BLOCK: u32 = 1;
        used.resize(f.all.len(), ONCE_IN_A_LATER_BLOCK);
        let mut k = 0;
        while let Some(i) = f.blocks[b].all.get(k).copied() {
            if let Op::Bin(Bin::And, p, q) = f.op(i) {
                if let (Some((x, r)), Some((y, s))) = (test(f, p), test(f, q)) {
                    let all = count_of_all(f.t(x));
                    if let Some(r) = in_both_if_in_a_row(r, s, all).filter(|r| x == y && r.count > 0 && r.count < all) {
                        let mut new = vec![];
                        let f = f.to_change();
                        let v = make(f, x, r, &mut new);
                        f.all[i as usize].op = f.op(v);
                        new.pop();
                        f.blocks[b].all.splice(k..k, new);
                        more = true;
                    }
                }
            }
            k += 1;
        }
        let End::If(c, x, y) = f.blocks[b].end.clone() else { continue };
        let Some((v, first)) = test(f, c) else { continue };
        for (next, other, yes) in [(&x, &y, true), (&y, &x, false)] {
            let same = |a: &To| a.b == other.b && a.args == other.args;
            let (mut at, mut found) = (next.b, None);
            for _ in 0..MOST_TESTS_BETWEEN_BOTH_LIMITS {
                let n = &f.blocks[at as usize];
                let End::If(d, p, q) = &n.end else { break };
                if ins[at as usize] != 1 || at as usize == b || !n.params.is_empty() || !n.all.iter().all(|i| can_be_left_out(f.op(*i))) {
                    break;
                }
                let (to, so) = if same(q) { (p, true) } else if same(p) { (q, false) } else { break };
                if let Some((_, s)) = test(f, *d).filter(|(w, _)| *w == v && used[*d as usize] == 1 && n.all.contains(d)) {
                    found = Some((at, *d, to.clone(), s, so));
                    break;
                }
                at = to.b;
            }
            let Some((at, d, to, s, so)) = found else { continue };
            let r = first;
            let all = count_of_all(f.t(v));
            let not = |r: InARowAllAround| InARowAllAround { first: (r.first + r.count) % all, count: all - r.count };
            let (r, s) = (if yes { r } else { not(r) }, if so { s } else { not(s) });
            let Some(r) = in_both_if_in_a_row(r, s, all).filter(|r| r.count > 0 && r.count < all) else { continue };
            let mut new = vec![];
            let f = f.to_change();
            let c = make(f, v, r, &mut new);
            f.blocks[b].all.extend(new);
            let (next, other) = (next.clone(), other.clone());
            f.blocks[b].end = End::If(c, next, other);
            let n = &mut f.blocks[at as usize];
            n.all.retain(|i| *i != d);
            n.end = End::Goto(to);
            more = true;
            break;
        }
    }
    more
}

// WHY: The number that counts a loop on is then worked out when the old one isn't needed any more, so both can be in the
// same register.
pub fn work_out_where_it_is_needed(f: &mut Func, depth: &[u32]) {
    let order = f.reachable_in_order();
    const SEVERAL: B = NONE - 1;
    let mut used_in = vec![NONE; f.all.len()];
    for b in &order {
        let mut see = |v: V| {
            let u = &mut used_in[v as usize];
            *u = if *u == NONE || *u == *b { *b } else { SEVERAL };
        };
        f.blocks[*b as usize].all.iter().for_each(|i| f.uses(*i, &mut see));
        f.blocks[*b as usize].end.uses(&mut see);
    }
    let mut to: Map<B, Vec<V>> = Map::default();
    for b in order.iter().rev() {
        let goes = |i: &V| {
            let y = used_in[*i as usize];
            let mut ins = 0;
            f.uses(*i, &mut |v| ins += !f.op(v).has_no_block() as u32);
            y < SEVERAL && y != *b && depth[y as usize] <= depth[*b as usize] && ins == 1 && !f.t(*i).is_float() && matches!(f.op(*i), Op::Bin(Bin::Add | Bin::Sub | Bin::And | Bin::Or | Bin::Xor | Bin::Shl | Bin::ShrU | Bin::ShrS, ..) | Op::Conv(..))
        };
        let all: Vec<V> = f.blocks[*b as usize].all.iter().copied().filter(goes).collect();
        if all.is_empty() {
            continue;
        }
        f.blocks[*b as usize].all.retain(|i| !all.contains(i));
        for i in all {
            to.entry(used_in[i as usize]).or_default().push(i);
        }
    }
    for (b, l) in to {
        let old = std::mem::take(&mut f.blocks[b as usize].all);
        let mut new = Vec::with_capacity(old.len() + l.len());
        let mut not_needed_yet = l;
        for i in old {
            not_needed_yet.retain(|g| {
                let mut asks = false;
                f.uses(i, &mut |v| asks |= v == *g);
                if asks {
                    new.push(*g);
                }
                !asks
            });
            new.push(i);
        }
        new.extend(not_needed_yet);
        f.blocks[b as usize].all = new;
    }
}
