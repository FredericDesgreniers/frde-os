//! What every number in the whole program can be: what is ever put in a field, given to a function or returned by it.
//!
//! All functions are gone through with what is known so far, which is nothing at first. What they put somewhere is added,
//! and whoever looks there goes again, until nothing new comes. Everything in one round counts on the same, so it
//! never matters who is first, and a program is always the same one.
use crate::{spans::*, *};

/// Where a number goes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Spot {
    Of(Of),
    Param(Gid, u32),
    Ret(Gid, bool),
}
#[derive(Default)]
pub struct Whole {
    all: Map<Spot, (Span, T)>,
    /// How often each got larger.
    times: Map<Spot, u32>,
    /// Those that others can call too, with anything. Where nothing is known of a function, it's one of them.
    inside: Set<Gid>,
}
/// How one function sees it.
pub struct From<'a> {
    pub whole: &'a Whole,
    pub me: Gid,
    /// What is said of a number wherever it is, if that's all there is to it.
    pub always: &'a dyn Fn(Of) -> Option<Span>,
}
impl Facts for From<'_> {
    fn of(&self, o: Of, t: T) -> Span {
        if o == Of::NO || t.is_float() {
            return Span::all(t);
        }
        match (self.always)(o) {
            Some(s) => s,
            None => self.whole.at(Spot::Of(o)),
        }
    }
    fn param(&self, i: usize, t: T) -> Span {
        if self.whole.inside.contains(&self.me) && !t.is_float() { self.whole.at(Spot::Param(self.me, i as u32)) } else { Span::all(t) }
    }
    fn ret(&self, c: &Call, second: bool, t: T) -> Span {
        match c.to {
            Callee::Global(g) if self.whole.inside.contains(&g) && !t.is_float() => self.whole.at(Spot::Ret(g, second)),
            _ => Span::all(t),
        }
    }
}
/// All that one function can ask, answered beforehand. So whoever knows these answers knows all that it hears.
#[derive(Default)]
pub struct Told {
    params: Vec<Span>,
    ofs: Map<Of, Span>,
    rets: Map<Gid, [Span; 2]>,
    /// The same, one after the other. Nothing where nothing is known.
    pub all: Vec<Option<Span>>,
}
impl Told {
    pub fn new(f: &Func, by: &From) -> Told {
        let mut to = Told::default();
        for (i, p) in f.blocks[0].params.iter().enumerate() {
            let s = by.param(i, f.t(*p));
            to.params.push(s);
            to.all.push(Some(s));
        }
        for i in f.all.iter().filter(|i| i.of != Of::NO) {
            // It's the same for each type, but nothing is known of what isn't a whole number.
            if let std::collections::hash_map::Entry::Vacant(e) = to.ofs.entry(i.of) {
                let s = by.of(i.of, T::I64);
                e.insert(s);
                to.all.push(Some(s));
            }
        }
        for c in &f.calls {
            let Callee::Global(g) = c.to else { continue };
            if by.whole.inside.contains(&g) {
                if let std::collections::hash_map::Entry::Vacant(e) = to.rets.entry(g) {
                    let l = [false, true].map(|second| by.ret(c, second, T::I64));
                    e.insert(l);
                    to.all.extend(l.map(Some));
                }
            } else {
                to.all.push(None);
            }
        }
        to
    }
}
impl Facts for Told {
    fn of(&self, o: Of, t: T) -> Span {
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
/// What has to be known about a program to begin with.
pub struct Start<'a> {
    pub all: &'a [(Gid, &'static Func)],
    /// Those that anybody can call, with anything.
    pub open: &'a Set<Gid>,
    pub always: &'a (dyn Fn(Of) -> Option<Span> + Sync),
    /// What was put somewhere before the program runs, or `None` where that could be anything.
    pub before: &'a (dyn Fn(Of) -> Option<Span> + Sync),
}
impl Whole {
    fn at(&self, s: Spot) -> Span {
        self.all.get(&s).map_or(Span::NONE, |x| x.0)
    }
    pub fn new(s: &Start) -> Whole {
        let mut w = Whole { inside: s.all.iter().map(|x| x.0).collect(), ..Whole::default() };
        // Who asks for what.
        let mut asks: Map<Spot, Vec<u32>> = Map::default();
        let ids: Map<Gid, u32> = s.all.iter().enumerate().map(|(i, x)| (x.0, i as u32)).collect();
        // For those that can be called with anything, that is known from the start.
        for (i, (g, f)) in s.all.iter().enumerate() {
            for (k, p) in f.blocks[0].params.iter().enumerate() {
                let t = f.t(*p);
                w.all.insert(Spot::Param(*g, k as u32), (if s.open.contains(g) && !t.is_float() { Span::all(t) } else { Span::NONE }, t));
            }
            let mut ask = |x: Spot| {
                let l = asks.entry(x).or_default();
                if l.last() != Some(&(i as u32)) {
                    l.push(i as u32);
                }
            };
            for v in f.blocks[0].params.iter().chain(f.blocks.iter().flat_map(|b| &b.all)) {
                let x = f.all[*v as usize];
                if x.of != Of::NO {
                    ask(Spot::Of(x.of));
                }
                match x.op {
                    Op::Call(c) => {
                        if let Callee::Global(h) = f.calls[c as usize].to {
                            [false, true].into_iter().for_each(|k| ask(Spot::Ret(h, k)));
                        }
                    }
                    Op::Note(o, v) if !w.all.contains_key(&Spot::Of(o)) => {
                        // Nothing is known of what can be anything, or it's what was there before.
                        let t = f.t(v);
                        w.all.insert(Spot::Of(o), ((s.before)(o).unwrap_or(Span::all(t)), t));
                    }
                    _ => {}
                }
            }
        }
        // What is read but never written here is what it was before.
        for (_, f) in s.all {
            for x in f.all.iter().filter(|x| x.of != Of::NO) {
                w.all.entry(Spot::Of(x.of)).or_insert_with(|| ((s.before)(x.of).unwrap_or(Span::all(x.t)), x.t));
            }
        }
        // How control can go through each doesn't change.
        let overs = each(s.all, |x| Over::new(x.1));
        // What each put where when it was last gone through. That stays so until what it asks for changes.
        let mut puts: Vec<Vec<(Spot, Span, T)>> = vec![vec![]; s.all.len()];
        let mut reached: Vec<bool> = s.all.iter().map(|x| s.open.contains(&x.0)).collect();
        let mut todo: Vec<u32> = (0..s.all.len() as u32).filter(|i| reached[*i as usize]).collect();
        while !todo.is_empty() {
            let news = each(&todo, |i| w.go(s, *i, &overs[*i as usize]));
            let mut next: Set<u32> = Set::default();
            // All of the round first, and only then what grew takes a step.
            let mut grown: Map<Spot, Span> = Map::default();
            for (i, (got, called)) in todo.iter().zip(news) {
                for &(x, n, t) in &got {
                    let old = w.all.entry(x).or_insert((Span::NONE, t)).0;
                    if old.join(n) != old {
                        let g = grown.entry(x).or_insert(old);
                        *g = g.join(n);
                    }
                }
                puts[*i as usize] = got;
                for h in called {
                    if let Some(i) = ids.get(&h) {
                        if !std::mem::replace(&mut reached[*i as usize], true) {
                            next.insert(*i);
                        }
                    }
                }
            }
            for (x, new) in grown {
                let n = w.times.entry(x).or_default();
                *n += 1;
                let e = w.all.get_mut(&x).unwrap();
                e.0 = match *n {
                    0..=3 => new,
                    4..=30 => new.grow(e.0, e.1),
                    _ => Span::all(e.1),
                };
                match x {
                    Spot::Param(g, _) => drop(next.insert(ids[&g])),
                    _ => next.extend(asks.get(&x).into_iter().flatten().filter(|i| reached[**i as usize])),
                }
            }
            todo = next.into_iter().collect();
            todo.sort_unstable();
        }
        // It holds now. So whatever comes out of it holds too, and that can be less.
        let every: Vec<u32> = (0..s.all.len() as u32).filter(|i| reached[*i as usize]).collect();
        // Nothing that anyone asks for has changed since they were gone through, so what they put is known the first time.
        let mut stale: Vec<u32> = vec![];
        for _ in 0..2 {
            for (i, (got, _)) in stale.iter().zip(each(&stale, |i| w.go(s, *i, &overs[*i as usize]))) {
                puts[*i as usize] = got;
            }
            let mut all: Map<Spot, (Span, T)> = w
                .all
                .iter()
                .map(|(x, (_, t))| {
                    let first = match x {
                        Spot::Of(o) => (s.before)(*o).unwrap_or(Span::all(*t)),
                        Spot::Param(g, _) if s.open.contains(g) && !t.is_float() => Span::all(*t),
                        _ => Span::NONE,
                    };
                    (*x, (first, *t))
                })
                .collect();
            for &(x, n, t) in every.iter().flat_map(|i| &puts[*i as usize]) {
                let e = all.entry(x).or_insert((Span::NONE, t));
                e.0 = e.0.join(n);
            }
            let mut again: Set<u32> = Set::default();
            for (x, _) in all.iter().filter(|(x, n)| w.at(**x) != n.0) {
                match x {
                    Spot::Param(g, _) => drop(again.insert(ids[g])),
                    _ => again.extend(asks.get(x).into_iter().flatten()),
                }
            }
            stale = again.into_iter().filter(|i| reached[*i as usize]).collect();
            stale.sort_unstable();
            w.all = all;
        }
        w
    }
    /// What one function puts where, and what it calls.
    fn go(&self, s: &Start, i: u32, over: &Over) -> (Vec<(Spot, Span, T)>, Vec<Gid>) {
        let (me, f) = s.all[i as usize];
        let (mut got, mut called): (Map<Spot, (Span, T)>, Vec<Gid>) = Default::default();
        let mut put = |x: Spot, n: Span, t: T| {
            if !t.is_float() && t != T::No {
                let e = got.entry(x).or_insert((Span::NONE, t));
                e.0 = e.0.join(n);
            }
        };
        spans(f, over, &From { whole: self, me, always: s.always }, &mut |x| match x {
            See::Note(o, n, t) => put(Spot::Of(o), n, t),
            See::Call(c, l) => {
                if let Callee::Global(h) = c.to {
                    called.push(h);
                    if !s.open.contains(&h) && self.inside.contains(&h) {
                        l.iter().zip(&c.args).enumerate().for_each(|(k, (n, v))| put(Spot::Param(h, k as u32), *n, f.t(*v)));
                    }
                }
            }
            See::Return(l) => l.iter().zip([(false, f.rets.0), (true, f.rets.1)]).for_each(|(n, (k, t))| put(Spot::Ret(me, k), *n, t)),
            _ => {}
        });
        (got.into_iter().map(|(x, (n, t))| (x, n, t)).collect(), called)
    }
    /// How much is known, for whoever wants to look: what each name stands for, and between what it is.
    pub fn said(&self) -> Vec<(Of, Span, T)> {
        self.all.iter().filter_map(|(x, (s, t))| if let Spot::Of(o) = x { Some((*o, *s, *t)) } else { None }).collect()
    }
}
