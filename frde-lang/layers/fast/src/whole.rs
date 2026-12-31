use crate::{spans::*, *};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PutIn {
    Of(SaidOfNumber),
    Param(Gid, u32),
    Ret(Gid, bool),
}
pub struct WhatOneDoes {
    pub puts: Vec<(PutIn, Span, T)>,
    pub calls: Vec<Gid>,
}
#[derive(Default)]
pub struct Whole {
    all: Map<PutIn, (Span, T)>,
    times_grown: Map<PutIn, u32>,
    looked_at: Set<Gid>,
}
pub struct WholeSeenFrom<'a> {
    pub whole: &'a Whole,
    pub me: Gid,
    pub always: &'a dyn Fn(SaidOfNumber) -> Option<Span>,
}
impl Facts for WholeSeenFrom<'_> {
    fn of(&self, o: SaidOfNumber, t: T) -> Span {
        if o == SaidOfNumber::NOTHING || t.is_float() {
            return Span::all(t);
        }
        match (self.always)(o) {
            Some(s) => s,
            None => self.whole.at(PutIn::Of(o)),
        }
    }
    fn param(&self, i: usize, t: T) -> Span {
        if self.whole.looked_at.contains(&self.me) && !t.is_float() { self.whole.at(PutIn::Param(self.me, i as u32)) } else { Span::all(t) }
    }
    fn ret(&self, c: &Call, second: bool, t: T) -> Span {
        match c.to {
            Callee::Global(g) if self.whole.looked_at.contains(&g) && !t.is_float() => self.whole.at(PutIn::Ret(g, second)),
            _ => Span::all(t),
        }
    }
}
#[derive(Default)]
pub struct Told {
    params: Vec<Span>,
    ofs: Map<SaidOfNumber, Span>,
    rets: Map<Gid, [Span; 2]>,
    pub every_answer: Vec<Option<Span>>,
}
impl Told {
    pub fn new(f: &Func, by: &WholeSeenFrom) -> Told {
        let mut to = Told::default();
        for (i, p) in f.blocks[0].params.iter().enumerate() {
            let s = by.param(i, f.t(*p));
            to.params.push(s);
            to.every_answer.push(Some(s));
        }
        for i in f.all.iter().filter(|i| i.of != SaidOfNumber::NOTHING) {
            if let std::collections::hash_map::Entry::Vacant(e) = to.ofs.entry(i.of) {
                let any_type_of_whole_number = T::I64;
                let s = by.of(i.of, any_type_of_whole_number);
                e.insert(s);
                to.every_answer.push(Some(s));
            }
        }
        for c in &f.calls {
            let Callee::Global(g) = c.to else { continue };
            if by.whole.looked_at.contains(&g) {
                if let std::collections::hash_map::Entry::Vacant(e) = to.rets.entry(g) {
                    let l = [false, true].map(|second| by.ret(c, second, T::I64));
                    e.insert(l);
                    to.every_answer.extend(l.map(Some));
                }
            } else {
                to.every_answer.push(None);
            }
        }
        to
    }
}
impl Facts for Told {
    fn of(&self, o: SaidOfNumber, t: T) -> Span {
        self.ofs.get(&o).filter(|_| !t.is_float()).copied().unwrap_or(Span::all(t))
    }
    fn param(&self, i: usize, t: T) -> Span {
        self.params.get(i).copied().unwrap_or(Span::all(t))
    }
    fn ret(&self, c: &Call, second: bool, t: T) -> Span {
        match c.to {
            Callee::Global(g) if !t.is_float() => self.rets.get(&g).map_or(Span::all(t), |l| l[second as usize]),
            _ => Span::all(t),
        }
    }
}
pub struct Start<'a> {
    pub all: &'a [(Gid, &'a Func)],
    pub called_by_anybody: &'a Set<Gid>,
    pub always: &'a (dyn Fn(SaidOfNumber) -> Option<Span> + Sync),
    pub before_it_runs: &'a (dyn Fn(SaidOfNumber) -> Option<Span> + Sync),
    pub from_before: &'a (dyn Fn(Gid, &dyn Fn() -> Vec<Option<Span>>, &dyn Fn() -> WhatOneDoes) -> WhatOneDoes + Sync),
}
impl Whole {
    fn at(&self, s: PutIn) -> Span {
        self.all.get(&s).map_or(Span::NONE, |x| x.0)
    }
    pub fn new(s: &Start) -> Whole {
        let mut w = Whole { looked_at: s.all.iter().map(|x| x.0).collect(), ..Whole::default() };
        let mut who_asks: Map<PutIn, Vec<u32>> = Map::default();
        let mut asks: Vec<Vec<PutIn>> = Vec::with_capacity(s.all.len());
        let ids: Map<Gid, u32> = s.all.iter().enumerate().map(|(i, x)| (x.0, i as u32)).collect();
        for (i, (g, f)) in s.all.iter().enumerate() {
            let mut asked = vec![];
            for (k, p) in f.blocks[0].params.iter().enumerate() {
                let t = f.t(*p);
                asked.push(PutIn::Param(*g, k as u32));
                w.all.insert(PutIn::Param(*g, k as u32), (if s.called_by_anybody.contains(g) && !t.is_float() { Span::all(t) } else { Span::NONE }, t));
            }
            let mut ask = |x: PutIn| {
                let l = who_asks.entry(x).or_default();
                if l.last() != Some(&(i as u32)) {
                    l.push(i as u32);
                    asked.push(x);
                }
            };
            for v in f.blocks[0].params.iter().chain(f.blocks.iter().flat_map(|b| &b.all)) {
                let x = f.all[*v as usize];
                if x.of != SaidOfNumber::NOTHING {
                    ask(PutIn::Of(x.of));
                }
                match x.op {
                    Op::Call(c) => {
                        if let Callee::Global(h) = f.calls[c as usize].to {
                            [false, true].into_iter().for_each(|k| ask(PutIn::Ret(h, k)));
                        }
                    }
                    Op::Note(o, v) if !w.all.contains_key(&PutIn::Of(o)) => {
                        let t = f.t(v);
                        w.all.insert(PutIn::Of(o), ((s.before_it_runs)(o).unwrap_or(Span::all(t)), t));
                    }
                    _ => {}
                }
            }
            asks.push(asked);
        }
        let overs = each(s.all, |x| Dominators::new(x.1));
        let one = |w: &Whole, i: u32| {
            let me = s.all[i as usize].0;
            let answers = || asks[i as usize].iter().map(|x| w.answer(s, *x)).collect();
            (s.from_before)(me, &answers, &|| w.what_one_does(s, i, &overs[i as usize]))
        };
        for (_, f) in s.all {
            for x in f.all.iter().filter(|x| x.of != SaidOfNumber::NOTHING) {
                let also_if_nobody_writes_it = w.all.entry(PutIn::Of(x.of));
                also_if_nobody_writes_it.or_insert_with(|| ((s.before_it_runs)(x.of).unwrap_or(Span::all(x.t)), x.t));
            }
        }
        let mut puts_when_last_gone_through: Vec<Vec<(PutIn, Span, T)>> = vec![vec![]; s.all.len()];
        let mut reached: Vec<bool> = s.all.iter().map(|x| s.called_by_anybody.contains(&x.0)).collect();
        let mut todo: Vec<u32> = (0..s.all.len() as u32).filter(|i| reached[*i as usize]).collect();
        while !todo.is_empty() {
            let news = each(&todo, |i| {
                let WhatOneDoes { puts: got, calls: called } = one(&w, *i);
                let grows: Vec<(PutIn, Span, T)> = got.iter().copied().filter(|(x, n, _)| w.at(*x).join(*n) != w.at(*x)).collect();
                let called_for_the_first_time: Vec<u32> = called.iter().filter_map(|h| ids.get(h).copied()).filter(|i| !reached[*i as usize]).collect();
                (got, grows, called_for_the_first_time)
            });
            let mut next: Set<u32> = Set::default();
            // WHY: What grew only takes a step after all of the round. So it never matters who is first, and a program is always
            // the same one.
            let mut grown: Map<PutIn, Span> = Map::default();
            for (i, (got, grows, called_for_the_first_time)) in todo.iter().zip(news) {
                for (x, n, t) in grows {
                    let old = w.all.entry(x).or_insert((Span::NONE, t)).0;
                    let g = grown.entry(x).or_insert(old);
                    *g = g.join(n);
                }
                puts_when_last_gone_through[*i as usize] = got;
                for i in called_for_the_first_time {
                    reached[i as usize] = true;
                    next.insert(i);
                }
            }
            for (x, new) in grown {
                let n = w.times_grown.entry(x).or_default();
                *n += 1;
                let e = w.all.get_mut(&x).unwrap();
                e.0 = match *n {
                    0..=3 => new,
                    4..=30 => new.move_on_what_grew_since(e.0, e.1),
                    _ => Span::all(e.1),
                };
                match x {
                    PutIn::Param(g, _) => next.extend(ids.get(&g)),
                    _ => next.extend(who_asks.get(&x).into_iter().flatten().filter(|i| reached[**i as usize])),
                }
            }
            todo = next.into_iter().collect();
            todo.sort_unstable();
        }
        // WHY: What is known holds now. So whatever comes out of it holds too, and that can be less.
        let every: Vec<u32> = (0..s.all.len() as u32).filter(|i| reached[*i as usize]).collect();
        let mut asked_for_what_changed: Vec<u32> = vec![];
        for _ in 0..2 {
            for (i, does) in asked_for_what_changed.iter().zip(each(&asked_for_what_changed, |i| one(&w, *i))) {
                puts_when_last_gone_through[*i as usize] = does.puts;
            }
            let mut all: Map<PutIn, (Span, T)> = w
                .all
                .iter()
                .map(|(x, (_, t))| {
                    let first = match x {
                        PutIn::Of(o) => (s.before_it_runs)(*o).unwrap_or(Span::all(*t)),
                        PutIn::Param(g, _) if s.called_by_anybody.contains(g) && !t.is_float() => Span::all(*t),
                        _ => Span::NONE,
                    };
                    (*x, (first, *t))
                })
                .collect();
            for &(x, n, t) in every.iter().flat_map(|i| &puts_when_last_gone_through[*i as usize]) {
                let e = all.entry(x).or_insert((Span::NONE, t));
                e.0 = e.0.join(n);
            }
            let mut again: Set<u32> = Set::default();
            for (x, _) in all.iter().filter(|(x, n)| w.at(**x) != n.0) {
                match x {
                    PutIn::Param(g, _) => again.extend(ids.get(g)),
                    _ => again.extend(who_asks.get(x).into_iter().flatten()),
                }
            }
            asked_for_what_changed = again.into_iter().filter(|i| reached[*i as usize]).collect();
            asked_for_what_changed.sort_unstable();
            w.all = all;
        }
        w
    }
    fn answer(&self, s: &Start, x: PutIn) -> Option<Span> {
        match x {
            PutIn::Of(o) => Some((s.always)(o).unwrap_or_else(|| self.at(x))),
            PutIn::Param(..) => Some(self.at(x)),
            PutIn::Ret(g, _) => self.looked_at.contains(&g).then(|| self.at(x)),
        }
    }
    fn what_one_does(&self, s: &Start, i: u32, over: &Dominators) -> WhatOneDoes {
        let (me, f) = s.all[i as usize];
        let (mut got, mut called): (Map<PutIn, (Span, T)>, Set<Gid>) = Default::default();
        let mut put = |x: PutIn, n: Span, t: T| {
            if !t.is_float() && t != T::No {
                let e = got.entry(x).or_insert((Span::NONE, t));
                e.0 = e.0.join(n);
            }
        };
        spans(f, over, &WholeSeenFrom { whole: self, me, always: s.always }, &mut |x| match x {
            See::Note(o, n, t) => put(PutIn::Of(o), n, t),
            See::Call(c, l) => {
                if let Callee::Global(h) = c.to {
                    called.insert(h);
                    if self.looked_at.contains(&h) {
                        l.iter().zip(&c.args).enumerate().for_each(|(k, (n, v))| put(PutIn::Param(h, k as u32), *n, f.t(*v)));
                    }
                }
            }
            See::Return(l) => l.iter().zip([(false, f.rets.0), (true, f.rets.1)]).for_each(|(n, (k, t))| put(PutIn::Ret(me, k), *n, t)),
            _ => {}
        });
        WhatOneDoes { puts: got.into_iter().map(|(x, (n, t))| (x, n, t)).collect(), calls: called.into_iter().collect() }
    }
    pub fn what_names_stand_for(&self) -> Vec<(SaidOfNumber, Span, T)> {
        self.all.iter().filter_map(|(x, (s, t))| if let PutIn::Of(o) = x { Some((*o, *s, *t)) } else { None }).collect()
    }
}
