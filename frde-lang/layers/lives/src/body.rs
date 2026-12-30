//! A body: which types with lifetimes its locals have, and what each of its steps asks for.
use crate::{declared::start, loans::*, relate::*, solve::{Is, Wrong}, *};
use std::cell::RefCell;

pub struct Check<'a, 'b> {
    pub look: &'b mut Look<'a>,
    around: Around<'a, 'b>,
    pub b: &'b Body,
    /// The types of the locals, with lifetimes.
    pub tys: Vec<Ty>,
    pub loans: Vec<Loan>,
    /// How long what a closure holds itself is there, if this is one that is called through a reference.
    holds: Option<Ty>,
    /// How often each local is used, and whether that is only as an argument.
    pub once: Vec<u8>,
}
#[derive(Clone, Copy)]
struct Around<'a, 'b> {
    it: Whole,
    inner: &'b [(u32, Body)],
    names: &'a dyn Names,
    whys: Whys<'a>,
    /// The closures that are being looked at, but of which nothing is known yet.
    begun: &'b RefCell<Vec<u32>>,
}
/// What a body is of.
enum Of<'a> {
    Whole,
    /// A closure, with the types of what it holds as they are around it, and what is said where it goes of what it takes and,
    /// last, returns.
    Closure(u32, &'a [Ty], Option<Vec<Ty>>),
}
/// What of a closure those have to see to who make it and call it.
struct Outside {
    id: u32,
    /// Its own lifetimes, by which it's generic for them.
    ours: Vec<Ty>,
    /// How long it's borrowed for the call, and how long what it holds is there.
    itself: Option<Ty>,
    holds: Option<Ty>,
}

/// Checks a function or constant, and the closures in it.
pub fn check(it: Whole, b: &Body, inner: &[(u32, Body)], names: &dyn Names, whys: Whys) {
    alone(|| look(b, Of::Whole, Around { it, inner, names, whys, begun: &RefCell::default() }));
}
fn look(b: &Body, of: Of, around: Around) {
    let mut look = Look::new(around.names, around.whys, b.span);
    let mut tys = vec![];
    // What it returns, where that can only be seen from its body.
    let mut ret = None;
    let mut closure = None;
    // Which lifetime of what a closure takes is which one of what is said where it goes.
    let mut is: Vec<(Ty, Ty)> = vec![];
    let (contract, said) = match around.it {
        Whole::Fn(f) => {
            let f = around.names.func(f);
            (&f.contract, [&[f.ret], f.params].concat())
        }
        Whole::Const(c) => {
            let c = around.names.konst(c);
            (&c.contract, vec![c.ty])
        }
    };
    let all = start(&mut look, contract);
    match of {
        Of::Whole => {
            match around.it {
                Whole::Fn(f) => look.hides = (!around.names.func(f).hides.is_empty()).then_some(f),
                // Nobody shows that the type of a constant can exist but who writes it.
                Whole::Const(_) => look.exists(said[0].put(&all, contract.bounds.types)),
            }
            for (i, t) in said.into_iter().enumerate() {
                let t = look.norm(t.put(&all, contract.bounds.types));
                let plain = b.vars[i].ty;
                if look.erased(t) == plain && !(i == 0 && look.hides.is_some()) {
                    tys.push(t);
                } else if i == 0 && look.can_call(plain) {
                    ret = Some(t);
                    tys.push(Ty::error());
                } else {
                    let mine = look.fill(plain);
                    let (from, to) = if i == 0 { (mine, t) } else { (t, mine) };
                    look.relate(from, to, 1);
                    tys.push(mine);
                }
            }
        }
        Of::Closure(c, held, ref want) => {
            let mut ours = vec![];
            look.guess = true;
            let held: Vec<Ty> = held.iter().map(|t| t.fold(&mut |t| if t.is_life() && !t.has(FOR) {
                ours.push(look.given());
                Some(ours[ours.len() - 1])
            } else {
                (!t.has(LIFE)).then_some(t)
            })).collect();
            let lives = ours.len();
            // It can be given other closures.
            b.vars[2..=b.params].iter().for_each(|v| ensure(&mut look, around, v.ty));
            let mut params: Vec<Ty> = (2..=b.params).map(|l| {
                let mut new = |s: &mut Look| {
                    ours.push(s.given());
                    ours[ours.len() - 1]
                };
                let plain = b.vars[l].ty;
                let said = said_of(b, l).map(|t| look.written(t, &mut new));
                match said {
                    Some(t) if !t.has(ERROR) && look.erased(t) == plain => t,
                    _ => {
                        let mut mine = look.filled(plain, 0, &mut |s, _| new(s));
                        if let Some(w) = want.as_ref().and_then(|w| w.get(l - 2)) {
                            mine = look.as_said(mine, *w);
                        }
                        said.iter().for_each(|t| look.relate(mine, *t, SAME));
                        mine
                    }
                }
            }).collect();
            look.guess = false;
            // Lifetimes that are the same where it goes are the same here.
            if let Some(want) = want {
                want.iter().zip(&params).for_each(|(w, t)| pair(*w, *t, 0, &mut |w, t| if ours.contains(&t) { is.push((w, t)) }));
                let one = |l: Ty| {
                    let w = is.iter().find(|x| x.1 == l)?.0;
                    if *w == Kind::At(Life::Static) { Some(w) } else { is.iter().find(|x| x.0 == w).map(|x| x.1) }
                };
                params.iter_mut().for_each(|t| *t = t.fold(&mut |t| one(t)));
            }
            // What has to be so for these to exist is for those to show who call it.
            held.iter().chain(&params).for_each(|t| look.assume_exists(*t, true));
            let name = |t: &Ty| named(*t, &ours);
            put_closed(c, Closed { types: contract.bounds.types, lives, held: held.iter().map(name).collect(), params: params.iter().map(name).collect(), found: Default::default() });
            let (by, me) = match *b.vars[1].ty {
                Kind::Ref(m, t) => (Some(m), t),
                _ => (None, b.vars[1].ty),
            };
            let Kind::Closure(_, args) = *me else { unreachable!() };
            let mut me = mk(Kind::Closure(c, list(&[args, &ours[..lives]].concat())));
            let mut out = Outside { id: c, ours, itself: None, holds: None };
            if let Some(m) = by {
                let l = look.given();
                me = mk(Kind::In(l, me.refer(m)));
                (out.itself, out.holds) = (Some(l), Some(look.given()));
            }
            tys.push(local(&mut look, b, 0));
            tys.push(me);
            tys.extend(params);
            closure = Some(out);
        }
    }
    look.made = tys.first().copied();
    let first = tys.len();
    for (l, v) in b.vars.iter().enumerate().skip(first) {
        look.at = v.span;
        tys.push(local(&mut look, b, l));
    }
    let holds = closure.as_ref().and_then(|c| c.holds);
    let mut c = Check { look: &mut look, around, b, tys, loans: vec![], holds, once: vec![0; b.vars.len()] };
    c.count();
    c.callable(first);
    if let Some(out) = &mut closure {
        // That what it returns exists is for those to show who call it too. A lifetime that someone wrote there stays.
        let mut told: Vec<(Ty, Ty)> = vec![];
        if let Of::Closure(.., Some(want)) = &of {
            // One that is also in what it takes is that one.
            pair(want[want.len() - 1], c.tys[0], 0, &mut |w, t| told.extend(if *w == Kind::At(Life::Static) { Some((t, w)) } else { is.iter().find(|x| x.0 == w).map(|x| (t, x.1)) }));
        }
        let t = c.tys[0].fold(&mut |t| if let Some(l) = told.iter().find(|x| x.0 == t) {
            Some(l.1)
        } else if matches!(*t, Kind::At(Life::ToFind(_))) {
            out.ours.push(c.look.given());
            Some(out.ours[out.ours.len() - 1])
        } else {
            (!t.has(LIFE)).then_some(t)
        });
        c.look.assume_exists(t, true);
        c.look.relate(c.tys[0], t, 1);
        c.tys[0] = t;
    }
    if let Some(t) = ret {
        c.look.relate(c.tys[0], t, 1);
    }
    if let (Of::Whole, Some(f)) = (of, c.look.hides) {
        c.look.show_hidden(f);
    }
    c.types();
    let drops = if c.loans.is_empty() { vec![] } else { c.tys.clone().into_iter().map(|t| dropped(c.look, t)).collect() };
    if c.fits(closure) {
        borrows(&mut c, drops);
    }
}
/// What someone wrote as the type of a local, if there's a lifetime in it.
fn said_of(b: &Body, l: usize) -> Option<Ty> {
    b.written_types_with_lives.iter().find(|s| s.0 as usize == l).map(|s| s.1)
}
/// The type of a local. Those that can be called are looked at in `callable`, if nobody wrote all of what they are.
fn local(look: &mut Look, b: &Body, l: usize) -> Ty {
    let t = b.vars[l].ty;
    match said_of(b, l) {
        Some(_) if unknown(t) => Ty::error(),
        Some(said) => look.as_written(said, t),
        None if look.can_call(t) => Ty::error(),
        None => look.fill(t),
    }
}
/// Whether there is a closure in a type that nobody looked at yet, so that nothing can be asked about that type.
fn unknown(t: Ty) -> bool {
    let mut is = false;
    t.walk(&mut |t| is |= matches!(*t, Kind::Closure(c, _) if !seen(c)));
    is
}
/// The types that a step has to know besides those of its places.
fn mentions(s: &Step) -> Vec<Ty> {
    match s {
        Step::Set(_, Rv::Cast(_, a, b) | Rv::Unsize(_, a, b) | Rv::FnPtr(a, b)) => vec![*a, *b],
        Step::Call(_, Callee::Fn(_, l, _), _) => l.to_vec(),
        Step::Call(_, Callee::Ptr(_, t) | Callee::ByTraitOfFirstArg(_, t), _) => vec![*t],
        _ => vec![],
    }
}
/// Look at the closures in a type without knowing where they come from.
fn ensure(look: &mut Look, around: Around, t: Ty) {
    let mut all = vec![];
    t.walk(&mut |t| if let Kind::Closure(c, _) = *t { all.push(c) });
    for c in all.into_iter().filter(|c| !seen(*c)) {
        let holds = around.names.holds(c);
        if around.begun.borrow().contains(&c) {
            // To know what it takes, one has to know that already.
            error(look.at, "a closure can't be given to itself, or be in what it holds");
            put_closed(c, Closed { types: 0, lives: 0, held: holds.to_vec(), params: vec![], found: Default::default() });
            continue;
        }
        holds.iter().for_each(|t| ensure(look, around, *t));
        let held: Vec<Ty> = holds.iter().map(|t| look.fill(*t)).collect();
        closure(around, c, &held, None);
    }
}
/// Look at a closure once what it holds is known.
fn closure(around: Around, c: u32, held: &[Ty], want: Option<Vec<Ty>>) {
    if !seen(c) {
        let Some((_, b)) = around.inner.iter().find(|x| x.0 == c) else { unreachable!("a closure belongs to the body that it's in") };
        around.begun.borrow_mut().push(c);
        look(b, Of::Closure(c, held, want), around);
        around.begun.borrow_mut().retain(|x| *x != c);
    }
}
/// The lifetimes of two types that are at the same place in both. Those of the first are the ones of the `for<..>` around it, and
/// what lasts forever.
fn pair(w: Ty, t: Ty, depth: u16, f: &mut dyn FnMut(Ty, Ty)) {
    match *w {
        Kind::At(Life::OfFor { fors_between: d, nth: n }) if d == depth && t.is_life() => f(mk(Kind::At(Life::OfFor { fors_between: 0, nth: n })), t),
        Kind::At(Life::Static) if t.is_life() => f(w, t),
        _ => {
            let (x, y) = (w.parts(), t.parts());
            if x.len() == y.len() && w.with_parts(&y) == t {
                let depth = depth + matches!(*w, Kind::Fn(..) | Kind::Dyn(_)) as u16;
                x.iter().zip(y).for_each(|(w, t)| pair(*w, t, depth, f));
            }
        }
    }
}
/// A type of a closure as others see it.
fn named(t: Ty, ours: &[Ty]) -> Ty {
    t.fold(&mut |t| ours.iter().position(|o| *o == t).map(|i| mk(Kind::Param(FIRST_LIFE_PARAM + i as u32, kw::Under))))
}

impl Check<'_, '_> {
    /// Whether all rules hold. Of a closure, what it needs of its own lifetimes is for those to see to who make it and call it.
    fn fits(&mut self, closure: Option<Outside>) -> bool {
        let wrong = self.look.wrong();
        if odd() {
            if !wrong.is_empty() || !self.look.rules.never.is_empty() {
                self.tys.iter().enumerate().for_each(|(i, t)| eprintln!("  _{i} {}: {t}", self.b.vars[i].name.map_or("", |n| n.str())));
            }
            self.look.tell(&wrong);
        }
        let mut bad = !self.look.rules.never.is_empty();
        self.look.rules.never.iter().for_each(|(at, why)| error(*at, why));
        let Some(out) = closure else {
            wrong.iter().for_each(|w| error(w.at, self.why(w)));
            return !bad && wrong.is_empty();
        };
        let mut found = Found { ret: named(self.tys[0], &out.ours), all: out.ours.len(), needs: vec![], once: false, fixed: vec![], same: vec![] };
        for w in wrong {
            let (a, b) = (self.look.rules.ty(w.a), self.look.rules.ty(w.b));
            // Whoever calls it knows the lifetimes of the function around it, and all of its own.
            let known = |t: Ty| {
                let mut known = true;
                t.walk(&mut |t| known &= !t.is_life() || t.has(FOR) || out.ours.contains(&t) || *t == Kind::At(Life::Static) || matches!(*t, Kind::At(Life::Given(n)) if n <= self.look.lives));
                known
            };
            if known(a) && known(b) {
                found.needs.push((named(a, &out.ours), named(b, &out.ours)));
            } else if Some(a) == out.itself && known(b) {
                found.once = true;
            } else {
                error(w.at, if Some(a) == out.holds { "this is borrowed from what the closure holds, and that is gone after it" } else { "this has to work for any lifetime, but it doesn't" });
                bad = true;
            }
        }
        closed(out.id).set(found);
        !bad
    }
    fn why(&self, w: &Wrong) -> String {
        let name = |n: u32| match self.look.rules.is(n) {
            Is::Forever => "`'static`".to_string(),
            Is::Type => format!("`{}`", self.look.rules.ty(n).without_lives()),
            _ => "a lifetime".to_string(),
        };
        match (self.look.rules.is(w.a), self.look.rules.is(w.b)) {
            (Is::Type, _) => format!("what is in `{}` may not last as long as it has to here", self.look.rules.ty(w.a).without_lives()),
            (_, Is::Forever) => "this has to last forever, but it's only borrowed".into(),
            _ => format!("this may not last as long as it has to here: nothing says that {} lasts longer than {}", name(w.a), name(w.b)),
        }
    }
    fn count(&mut self) {
        let add = |once: &mut Vec<u8>, l: Loc, n: u8| once[l as usize] = once[l as usize].saturating_add(n);
        for b in &self.b.blocks {
            for (s, _) in &b.steps {
                let call = matches!(s, Step::Call(..));
                each_value_used(s, &mut |v| match v {
                    Val::Move(p) if call && p.path.is_empty() => add(&mut self.once, p.local, 1),
                    Val::Copy(p) | Val::Move(p) => add(&mut self.once, p.local, 2),
                    _ => {}
                });
                match s {
                    Step::Set(p, r) => {
                        if !p.path.is_empty() {
                            add(&mut self.once, p.local, 2);
                        }
                        if let Rv::Ref(_, q) | Rv::Raw(_, q) | Rv::Len(q) | Rv::VariantIndex(q) = r {
                            add(&mut self.once, q.local, 2);
                        }
                    }
                    Step::Call(p, ..) if !p.path.is_empty() => add(&mut self.once, p.local, 2),
                    Step::CheckIndex { list: p, .. } | Step::KeepFixed { place: p, .. } => add(&mut self.once, p.local, 2),
                    _ => {}
                }
            }
        }
    }
    /// A borrow for a call only counts once that is made: until then, others can still look.
    pub fn waits(&self, p: Place, mutable: bool) -> bool {
        mutable && p.path.is_empty() && self.b.vars[p.local as usize].name.is_none() && self.once[p.local as usize] == 1
    }

    // ---- Types ----

    fn place(&mut self, p: Place) -> Ty {
        let mut t = self.tys[p.local as usize];
        let mut variant = 0;
        for (pj, plain) in p.path {
            let u = match (*pj, *t) {
                (Pj::AsVariant(v), _) => {
                    variant = v;
                    continue;
                }
                (Pj::Deref, Kind::In(_, r)) => match *r {
                    Kind::Ref(_, x) => Some(x),
                    _ => None,
                },
                (Pj::Deref, Kind::Ptr(_, x)) => Some(x),
                (Pj::Deref, Kind::Adt(a, args)) if a == self.around.names.boxed() => Some(args[0]),
                (Pj::Field(i), Kind::Tuple(l)) => l.get(i as usize).copied(),
                (Pj::Field(i), Kind::Adt(a, args)) => {
                    let a = self.around.names.adt(a);
                    let f = a.fields[variant as usize][i as usize];
                    Some(if f.has(PARAM | PROJ) { self.look.norm(f.put(args, a.contract.bounds.types)) } else { f })
                }
                (Pj::Field(i), Kind::Closure(c, args)) => {
                    let c = closed(c);
                    Some(c.held[i as usize].put(args, c.types))
                }
                (Pj::CheckedIndex(_) | Pj::Nth { .. } | Pj::NthLastOfSlice { .. }, Kind::Slice(x) | Kind::Array(x, _)) => Some(x),
                (Pj::Rest { .. }, Kind::Slice(x) | Kind::Array(x, _)) => Some(match **plain {
                    Kind::Array(_, n) => mk(Kind::Array(x, n)),
                    _ => x.slice(),
                }),
                _ => None,
            };
            variant = 0;
            t = match u {
                Some(u) if self.look.erased(u) == *plain => u,
                _ => {
                    self.look.never(format!("what is in a `{}` isn't a `{plain}`", t.without_lives()));
                    return self.look.fill(p.path[p.path.len() - 1].1);
                }
            };
        }
        t
    }
    /// The type of a value. What is known when it's compiled lasts forever.
    fn val(&mut self, v: &Val) -> Option<Ty> {
        match v {
            Val::Copy(p) | Val::Move(p) => Some(self.place(*p)),
            Val::Con(Con::NamedConst(c, (args, said)), _) => {
                let it = self.around.names.konst(*c);
                let types: Vec<Ty> = args.iter().map(|t| self.look.fill(*t)).collect();
                let all = self.look.const_with(it, &types, *said);
                let t = self.look.norm(it.ty.put(&all, it.contract.bounds.types));
                self.look.exists(t);
                Some(t)
            }
            Val::Con(Con::FnWithWritten(said), t) => {
                let Kind::FnDef(f, args) = **t else { return None };
                let mut all = self.look.types_for(f, args, &[], Some(said));
                all.extend(fixed(self.around.names.func(f)).map(|_| self.look.fresh()));
                let all = list(&all);
                self.look.call_fn(f, all, Some(said));
                Some(mk(Kind::FnDef(f, all)))
            }
            Val::Con(Con::AddressOfStatic(c), t) => {
                let of = self.around.names.konst(*c).ty;
                Some(match **t {
                    Kind::Ptr(m, _) => of.ptr(m),
                    Kind::Ref(m, _) => mk(Kind::In(mk(Kind::At(Life::Static)), of.refer(m))),
                    _ => return None,
                })
            }
            Val::Con(Con::AddressOfUnnamedConst(b), t) => {
                let t = self.look.guessed(*t);
                let Kind::In(_, r) = *t else { return None };
                let Kind::Ref(_, inside) = *r else { return None };
                if matters(self.around.names, inside) {
                    // What it's made of says for how long that lasts.
                    let mut tys = vec![inside];
                    tys.extend((1..b.vars.len()).map(|l| local(self.look, b, l)));
                    let (was, made) = (self.look.at, self.look.made.replace(inside));
                    let mut c = Check { look: self.look, around: self.around, b, tys, loans: vec![], holds: None, once: vec![0; b.vars.len()] };
                    c.count();
                    c.callable(1);
                    c.types();
                    (self.look.at, self.look.made) = (was, made);
                }
                Some(t)
            }
            _ => None,
        }
    }
    fn into(&mut self, v: &Val, to: Ty) {
        if let Some(t) = self.val(v) {
            self.look.relate(t, to, 1);
        }
    }
    /// The types of what can be called say with which lifetimes. That can only be seen where they come from.
    fn callable(&mut self, first: usize) {
        let mut open: Vec<Loc> = std::iter::once(0).chain(first..self.tys.len()).filter(|l| *self.tys[*l] == Kind::Error).map(|l| l as Loc).collect();
        while !open.is_empty() {
            let n = open.len();
            // Someone wrote a part of these, and now the rest is known.
            open.retain(|l| {
                let (l, plain) = (*l as usize, self.b.vars[*l as usize].ty);
                let Some(said) = said_of(self.b, l).filter(|_| !unknown(plain)) else { return true };
                self.tys[l] = self.look.as_written(said, plain);
                false
            });
            self.look.guess = true;
            for b in &self.b.blocks {
                for (s, at) in &b.steps {
                    let (Step::Set(p, _) | Step::Call(p, ..)) = s else { continue };
                    if !p.path.is_empty() || !open.contains(&p.local) {
                        continue;
                    }
                    self.look.at = *at;
                    // A closure is looked at where it's made, because only there it's known what it holds. All others wait for that.
                    let mut known = match s {
                        Step::Set(_, Rv::Agg(Agg::Closure(c), ..)) => !self.around.names.holds(*c).iter().any(|t| unknown(*t)),
                        _ => !unknown(self.b.vars[p.local as usize].ty) && !mentions(s).into_iter().any(unknown),
                    };
                    touches(s, &mut |l, t| known &= t == Touch::Def || !open.contains(&l));
                    if !known {
                        continue;
                    }
                    if let Some(t) = self.towards(p.local, |c| c.made(s, c.b.vars[p.local as usize].ty)) {
                        // What is only on its way somewhere else is the same.
                        let on_its_way = matches!(s, Step::Set(_, Rv::Use(_))) && self.b.vars[p.local as usize].name.is_none();
                        self.tys[p.local as usize] = if on_its_way { t } else { self.look.again(t) };
                        open.retain(|l| *l != p.local);
                    }
                }
            }
            if open.len() == n {
                let makes = |l: &Loc| self.b.blocks.iter().flat_map(|b| &b.steps).any(|(s, _)| matches!(s, Step::Set(p, Rv::Agg(Agg::Closure(_), ..)) if *p == Place::of(*l)));
                let l = open.remove(open.iter().position(makes).unwrap_or(0)) as usize;
                let plain = self.b.vars[l].ty;
                if odd() {
                    eprintln!("{}: nothing says what _{l} {plain} is", self.b.vars[l].span);
                }
                ensure(self.look, self.around, plain);
                if said_of(self.b, l).is_some() {
                    open.push(l as Loc);
                } else {
                    self.tys[l] = self.look.guessed(plain);
                }
            }
            self.look.guess = false;
        }
        // The rest is in something that is never made.
        if !self.around.inner.is_empty() {
            self.b.vars.iter().for_each(|v| ensure(self.look, self.around, v.ty));
            self.b.blocks.iter().flat_map(|b| &b.steps).for_each(|(s, _)| mentions(s).into_iter().for_each(|t| ensure(self.look, self.around, t)));
        }
    }
    /// What is said of the type of a local where it goes: a field, or what is made in the end.
    fn goes(&self, l: Loc, depth: u32) -> Option<Ty> {
        if l == 0 {
            return self.look.made;
        }
        if said_of(self.b, l as usize).is_some() {
            return Some(self.tys[l as usize]);
        }
        if depth > 20 {
            return None;
        }
        let names = self.around.names;
        let mine = |v: &Val| matches!(v, Val::Copy(p) | Val::Move(p) if p.local == l && p.path.is_empty());
        self.b.blocks.iter().flat_map(|b| &b.steps).find_map(|(s, _)| match s {
            Step::Set(p, r) if p.path.is_empty() => {
                let to = || self.goes(p.local, depth + 1);
                match r {
                    Rv::Use(v) if mine(v) => to(),
                    // It can be a list there.
                    Rv::Unsize(v, ..) if mine(v) => to(),
                    Rv::Ref(_, q) if q.local == l && q.path.is_empty() => match *to()? {
                        Kind::In(_, r) => match *r {
                            Kind::Ref(_, t) => Some(t),
                            _ => None,
                        },
                        _ => None,
                    },
                    Rv::Agg(kind, _, all) => {
                        let i = all.iter().position(mine)?;
                        match kind {
                            Agg::Adt(a, v) => {
                                let a = names.adt(*a);
                                let t = a.fields[*v as usize][i];
                                if !t.has(PARAM) {
                                    return Some(t);
                                }
                                let Kind::Adt(_, args) = *to()? else { return None };
                                Some(t.put(args, a.contract.bounds.types))
                            }
                            Agg::Tuple => match *to()? {
                                Kind::Tuple(l) => l.get(i).copied(),
                                _ => None,
                            },
                            Agg::Array => match *to()? {
                                Kind::Array(t, _) | Kind::Slice(t) => Some(t),
                                _ => None,
                            },
                            _ => None,
                        }
                    }
                    _ => None,
                }
            }
            Step::Call(to, Callee::Fn(f, ..), all) => {
                let f = names.func(*f);
                let t = *f.params.get(all.iter().position(mine)?)?;
                if !t.has(PARAM) || !to.path.is_empty() {
                    return Some(t);
                }
                // What it makes can say what it's generic over.
                let made = self.goes(to.local, depth + 1);
                Some(t.fold(&mut |t| if let Kind::Param(i, _) = *t { found_in(f.ret, made?, i) } else { None }))
            }
            _ => None,
        })
    }
    /// What is said where something that can be called goes, of what it takes and, last, returns.
    fn wants(&mut self, l: Loc, depth: u32) -> Option<Vec<Ty>> {
        let names = self.around.names;
        let call = |t: u32| matches!(names.trait_(t).is, Known::Call(_));
        let sig = |mut t: Ty| loop {
            t = match *t {
                Kind::In(_, x) | Kind::Ref(_, x) => x,
                Kind::Adt(a, args) if a == names.boxed() => args[0],
                Kind::Fn(..) => return Ok(t.parts()),
                Kind::Dyn([b, ..]) if call(b.of) => return Ok([b.args[0].parts(), b.binds.iter().map(|x| x.1).collect()].concat()),
                _ => return Err(t),
            }
        };
        if let Some(Ok(l)) = self.goes(l, 0).map(sig) {
            return Some(l);
        }
        let mine = |v: &Val| matches!(v, Val::Copy(p) | Val::Move(p) if p.local == l && p.path.is_empty());
        let b = self.b;
        b.blocks.iter().flat_map(|b| &b.steps).find_map(|(s, _)| match s {
            Step::Set(p, Rv::Use(v)) if depth < 20 && p.path.is_empty() && mine(v) => self.wants(p.local, depth + 1),
            Step::Set(p, Rv::Ref(_, q)) if depth < 20 && p.path.is_empty() && *q == Place::of(l) => self.wants(p.local, depth + 1),
            Step::Call(_, Callee::Fn(f, ..), all) => {
                let f = names.func(*f);
                let t = sig(*f.params.get(all.iter().position(mine)?)?).err()?;
                let said = &f.contract.bounds.preds;
                let takes = said.iter().find_map(|p| if let Pred::Trait(u, w) = p { (call(*u) && w[0] == t).then(|| w[1].parts()) } else { None })?;
                let ret = said.iter().find_map(|p| if let Pred::Proj(u, _, w, ret) = p { (call(*u) && w[0] == t).then_some(*ret) } else { None });
                // What it's generic over can be seen in the other arguments.
                let known: Vec<Option<Ty>> = (0..f.contract.bounds.types as u32).map(|i| f.params.iter().zip(all.iter()).find_map(|(p, v)| match v {
                    Val::Copy(q) | Val::Move(q) if *self.tys[q.local as usize] != Kind::Error => found_in(*p, self.place(*q), i),
                    _ => None,
                })).collect();
                // Its own lifetimes aren't known here.
                let own: Vec<Ty> = f.contract.bounds.lives.iter().map(|_| self.look.fresh()).collect();
                let takes = takes.into_iter().map(|t| {
                    let mut all = true;
                    let new = t.fold(&mut |t| match *t {
                        Kind::Param(i, _) if i < FIRST_LIFE_PARAM => {
                            all &= known[i as usize].is_some();
                            known[i as usize]
                        }
                        Kind::Param(i, _) if i != u32::MAX => own.get((i - FIRST_LIFE_PARAM) as usize).copied(),
                        _ => None,
                    });
                    if all { self.look.norm(new) } else { t }
                });
                Some(takes.chain([ret.unwrap_or(Ty::error())]).collect())
            }
            _ => None,
        })
    }
    /// Does something about a step that makes this. What someone wrote can say more of what can be called in it than a guess.
    fn towards<R>(&mut self, to: Loc, f: impl FnOnce(&mut Self) -> R) -> R {
        let was = self.look.made;
        if !self.b.written_types_with_lives.is_empty() {
            self.look.made = self.goes(to, 0).or(was);
        }
        let r = f(self);
        self.look.made = was;
        r
    }
    /// The type of what a step makes, if that can be seen from it alone.
    fn made(&mut self, s: &Step, plain: Ty) -> Option<Ty> {
        if let Step::Set(to, Rv::Unsize(..) | Rv::FnPtr(..)) = s {
            // Someone wrote what it becomes in the end.
            if let Some(t) = self.goes(to.local, 0).filter(|t| self.look.erased(*t) == plain && !t.has_life_of_outer_for()) {
                return Some(t);
            }
        }
        let t = match s {
            Step::Set(to, r) => match r {
                Rv::Use(v) => self.val(v)?,
                Rv::Ref(m, q) => {
                    let t = self.place(*q);
                    mk(Kind::In(self.look.fresh(), t.refer(*m)))
                }
                Rv::Raw(m, q) => self.place(*q).ptr(*m),
                Rv::Unsize(v, ..) => {
                    let t = self.val(v)?;
                    self.look.as_unsized(t, plain)
                }
                Rv::FnPtr(from, _) => {
                    let Kind::Fn(abi, ..) = *plain else { return None };
                    if let (true, Some(t)) = (self.look.ties(*from), self.goes(to.local, 0)) {
                        if self.look.erased(t) == plain {
                            return Some(t.fold(&mut |t| match *t {
                                Kind::Param(i, _) if i >= FIRST_LIFE_PARAM => Some(self.look.fresh()),
                                _ => (!t.has(LIFE)).then_some(t),
                            }));
                        }
                    }
                    let t = self.look.fill(*from);
                    let (l, r) = self.look.call_as(t)?;
                    mk(Kind::Fn(abi, list(&l), r))
                }
                Rv::Agg(Agg::Tuple, _, l) => {
                    let mut all = vec![];
                    for (v, t) in l.iter().zip(plain.parts()) {
                        all.push(match self.val(v) {
                            Some(t) => t,
                            None => self.look.fill(t),
                        });
                    }
                    Ty::tuple(&all)
                }
                Rv::Agg(Agg::Closure(c), _, l) => {
                    let mut held = vec![];
                    for (v, t) in l.iter().zip(self.around.names.holds(*c)) {
                        held.push(match self.val(v) {
                            Some(t) => t,
                            None => self.look.fill(*t),
                        });
                    }
                    let want = self.wants(to.local, 0);
                    closure(self.around, *c, &held, want);
                    self.look.fill(plain)
                }
                Rv::Agg(Agg::Array, _, l) => {
                    let t = self.val(l.first()?)?;
                    let Kind::Array(_, n) = *plain else { return None };
                    mk(Kind::Array(t, n))
                }
                Rv::Agg(Agg::Adt(a, v), _, l) => {
                    let fields = &self.around.names.adt(*a).fields[*v as usize];
                    let t = self.look.guessed(plain);
                    let Kind::Adt(_, args) = *t else { return None };
                    // What an argument is can be seen where a field is just that.
                    let mut args = args.to_vec();
                    for (v, f) in l.iter().zip(fields) {
                        if let (Kind::Param(i, _), Some(t)) = (**f, self.val(v)) {
                            args[i as usize] = t;
                        }
                    }
                    mk(Kind::Adt(*a, list(&args)))
                }
                _ => return None,
            },
            Step::Call(_, Callee::Fn(f, targs, said), vals) => {
                let given: Vec<Option<Ty>> = vals.iter().map(|v| self.val(v)).collect();
                let all = self.look.types_for(*f, targs, &given, *said);
                self.look.call_fn(*f, list(&all), *said).1
            }
            Step::Call(_, Callee::Ptr(v, _), _) => {
                let t = self.val(v)?;
                self.look.call(t, false)?.1
            }
            Step::Call(_, Callee::ByTraitOfFirstArg(..), vals) => {
                let t = self.val(&vals[0])?;
                self.look.call(t, false)?.1
            }
            _ => return None,
        };
        (self.look.erased(t) == plain).then_some(t)
    }
    fn types(&mut self) {
        let b = self.b;
        for (p, said) in &b.written_types_of_patterns {
            self.look.at = b.vars[p.local as usize].span;
            let t = self.place(*p);
            let said = self.look.written(*said, &mut |s| s.fresh());
            self.look.relate(t, said, 1);
        }
        for (i, bl) in b.blocks.iter().enumerate() {
            for (k, (s, at)) in bl.steps.iter().enumerate() {
                self.look.at = *at;
                match s {
                    Step::Set(p, r) => {
                        let to = self.place(*p);
                        self.towards(p.local, |c| c.set(*p, to, r, (i, k), *at));
                    }
                    Step::Call(p, c, args) => {
                        let to = self.place(*p);
                        let (made, skip) = match c {
                            Callee::Fn(f, targs, said) => {
                                let given: Vec<Option<Ty>> = args.iter().map(|v| self.val(v)).collect();
                                let targs = self.towards(p.local, |c| c.look.types_for(*f, targs, &given, *said));
                                (Some(self.look.call_fn(*f, list(&targs), *said)), 0)
                            }
                            Callee::Ptr(v, t) => {
                                let t = match self.val(v) {
                                    Some(t) => t,
                                    None => self.look.fill(*t),
                                };
                                (self.look.call(t, false), 0)
                            }
                            Callee::ByTraitOfFirstArg(..) => (self.val(&args[0]).and_then(|t| self.look.call(t, false)), 1),
                        };
                        let Some((params, ret)) = made else {
                            self.look.never("nothing says how this can be called".into());
                            continue;
                        };
                        for (v, t) in args[skip..].iter().zip(params) {
                            self.into(v, t);
                        }
                        self.look.relate(ret, to, 1);
                    }
                    // Dropping something calls code that counts on it that the type exists, and values only have types that do.
                    Step::Drop(_) | Step::FreeEmptiedBox(_) | Step::Dead(_) => {}
                    // An array has always as many.
                    Step::CheckIndex { list: p, .. } if array_len(b.place_ty(*p)).is_some() => {}
                    Step::CheckIndex { index: l, list: p } | Step::KeepFixed { place: p, while_used: l } => self.loans.push(Loan { place: *p, mutable: false, waits: None, until: Until::Used(*l), at: (i, k), span: *at }),
                }
            }
        }
    }
    fn set(&mut self, p: Place, to: Ty, r: &Rv, at: (usize, usize), span: Span) {
        let not = |s: &mut Self| s.look.never(format!("this doesn't make a `{}`", to.without_lives()));
        // Each way in which a value of one type becomes one of another is one of these. What they ask for is next to each other in
        // `relate`: `relate`, `lend`, `unsize`, `cast` and `point`.
        match r {
            Rv::Use(v) => self.into(v, to),
            Rv::Ref(m, q) => {
                let t = self.place(*q);
                let Kind::In(life, r) = *to else { return not(self) };
                let Kind::Ref(_, inner) = *r else { return not(self) };
                self.look.lend(t, inner, *m);
                self.borrow(p, *q, *m, life, at, span);
            }
            Rv::Raw(m, q) => {
                let t = self.place(*q);
                let Kind::Ptr(_, inner) = *to else { return not(self) };
                self.look.lend(t, inner, *m);
            }
            Rv::Cast(v, ..) => {
                if let Some(t) = self.val(v) {
                    self.look.cast(t, to);
                }
            }
            Rv::Unsize(v, ..) => {
                if let Some(t) = self.val(v) {
                    self.look.unsize(t, to, 1);
                }
            }
            Rv::FnPtr(from, _) => {
                let t = self.look.fill(*from);
                self.look.point(t, to);
            }
            Rv::Agg(kind, _, vals) => match (kind, *to) {
                (Agg::Tuple, Kind::Tuple(l)) => vals.iter().zip(l).for_each(|(v, t)| self.into(v, *t)),
                (Agg::Array, Kind::Array(t, _)) => vals.iter().for_each(|v| self.into(v, t)),
                (Agg::Adt(a, v), Kind::Adt(_, args)) => {
                    let a = self.around.names.adt(*a);
                    self.look.show(&a.contract, args);
                    for (x, t) in vals.iter().zip(&a.fields[*v as usize]) {
                        let t = self.look.norm(t.put(args, a.contract.bounds.types));
                        self.into(x, t);
                    }
                }
                (Agg::Closure(_), Kind::Closure(c, args)) => {
                    let c = closed(c);
                    vals.iter().zip(&c.held).for_each(|(v, t)| self.into(v, t.put(args, c.types)));
                }
                _ => not(self),
            },
            Rv::Repeat(v, _) => match *to {
                Kind::Array(t, _) => self.into(v, t),
                _ => not(self),
            },
            // These make numbers.
            Rv::Bin(..) | Rv::Neg(..) | Rv::Not(..) | Rv::Len(_) | Rv::VariantIndex(_) => {}
        }
    }
    /// What is borrowed through a reference can't last longer than that.
    fn borrow(&mut self, p: Place, q: Place, mutable: bool, life: Ty, at: (usize, usize), span: Span) {
        let mut behind = false;
        for i in (0..q.path.len()).rev().filter(|i| q.path[*i].0 == Pj::Deref) {
            match *self.place(Place { local: q.local, path: &q.path[..i] }) {
                Kind::In(l, r) => {
                    self.look.lasts(l, life);
                    // What a closure holds is gone after its only call, unlike what is behind a reference in it.
                    if let (0, 1, Some(holds), false) = (i, q.local, self.holds, behind) {
                        self.look.lasts(holds, life);
                    }
                    behind = true;
                    // Whatever happens to that reference, what it leads to stays.
                    if matches!(*r, Kind::Ref(false, _)) {
                        return;
                    }
                }
                Kind::Ptr(..) => return,
                _ => {}
            }
        }
        // Each borrow has a lifetime of its own.
        let own = self.look.fresh();
        self.look.lasts(own, life);
        let life = self.look.rules.life(own);
        self.loans.push(Loan { place: q, mutable, waits: self.waits(p, mutable).then_some(p.local), until: Until::Lasts(life), at, span });
    }
}
