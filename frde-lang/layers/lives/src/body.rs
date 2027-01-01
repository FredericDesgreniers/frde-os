use crate::{declared::start_with_params_given, loans::*, relate::*, solve::{Is, Wrong}, *};
use std::cell::RefCell;

pub struct Check<'a, 'b> {
    pub look: &'b mut Look<'a>,
    around: Around<'a, 'b>,
    pub b: &'b Body,
    pub types_with_lives: Vec<Ty>,
    pub loans: Vec<Loan>,
    life_of_what_is_held: Option<Ty>,
    uses: Vec<u8>,
}
const AS_ARGUMENT: u8 = 1;
const ANY_OTHER_USE: u8 = 2;
#[derive(Clone, Copy)]
struct Around<'a, 'b> {
    it: Whole,
    inner: ClosuresInIt<'b>,
    names: &'a dyn Names,
    whys: Whys<'a>,
    begun: &'b RefCell<Vec<ClosureId>>,
    lent_forever: &'b RefCell<Vec<LentForever>>,
}
enum Of<'a> {
    Whole,
    Closure { id: ClosureId, held: &'a [Ty], params_and_ret_wanted: Option<Vec<Ty>> },
}
struct OwnOfClosure {
    id: ClosureId,
    lives: Vec<Ty>,
    borrowed_for_the_call: Option<Ty>,
    held: Option<Ty>,
}

pub fn check(it: Whole, b: &Body, inner: ClosuresInIt, names: &dyn Names, whys: Whys) -> Vec<LentForever> {
    let lent_forever = RefCell::default();
    with_no_closures_seen(|| look(b, Of::Whole, Around { it, inner, names, whys, begun: &RefCell::default(), lent_forever: &lent_forever }));
    lent_forever.into_inner()
}
fn look(b: &Body, of: Of, around: Around) {
    let mut look = Look::new(around.names, around.whys, b.span);
    let mut tys = vec![];
    let mut ret_said_but_known_from_body = None;
    let mut closure = None;
    let mut wanted_and_own: Vec<(Ty, Ty)> = vec![];
    let (contract, said) = match around.it {
        Whole::Fn(f) => {
            let f = around.names.func_or_constructor(f);
            (&f.contract, [&[f.ret], f.params].concat())
        }
        Whole::ConstOrStatic(c) => {
            let c = around.names.konst(c);
            (&c.contract, vec![c.ty])
        }
    };
    let all = start_with_params_given(&mut look, contract);
    match of {
        Of::Whole => {
            match around.it {
                Whole::Fn(f) => look.returns_impl_traits_of = (!around.names.func_or_constructor(f).impl_traits.is_empty()).then_some(f),
                // WHY: nobody but who writes a constant shows that its type can exist.
                Whole::ConstOrStatic(_) => look.show_exists(said[0].put(&all, contract.bounds.type_count)),
            }
            for (i, t) in said.into_iter().enumerate() {
                let t = look.norm(t.put(&all, contract.bounds.type_count));
                let plain = b.vars[i].ty;
                if look.erased(t) == plain && !(i == 0 && look.returns_impl_traits_of.is_some()) {
                    tys.push(t);
                } else if i == 0 && look.may_be_for_any_life(plain) {
                    ret_said_but_known_from_body = Some(t);
                    tys.push(Ty::error());
                } else {
                    let mine = look.fill(plain);
                    let (from, to) = if i == 0 { (mine, t) } else { (t, mine) };
                    look.relate(from, to, LONGER_FITS);
                    tys.push(mine);
                }
            }
        }
        Of::Closure { id: c, held, params_and_ret_wanted: ref want } => {
            let mut ours = vec![];
            look.callables_take_any_life = true;
            let held: Vec<Ty> = held.iter().map(|t| t.fold(&mut |t| if t.is_life() && !t.has(FOR) {
                ours.push(look.given());
                Some(ours[ours.len() - 1])
            } else {
                (!t.has(LIFE)).then_some(t)
            })).collect();
            let lives = ours.len();
            b.vars[2..=b.params].iter().for_each(|v| see_closures_in(&mut look, around, v.ty));
            let mut params: Vec<Ty> = (2..=b.params).map(|l| {
                let mut new = |s: &mut Look| {
                    ours.push(s.given());
                    ours[ours.len() - 1]
                };
                let plain = b.vars[l].ty;
                let said = written_type_with_lives(b, l).map(|t| look.written(t, &mut new));
                match said {
                    Some(t) if !t.has(ERROR) && look.erased(t) == plain => t,
                    _ => {
                        let mut mine = look.filled(plain, 0, &mut |s, _| new(s));
                        if let Some(w) = want.as_ref().and_then(|w| w.get(l - 2)) {
                            mine = look.with_dyns_for_any_life_of(mine, *w);
                        }
                        said.iter().for_each(|t| look.relate(mine, *t, SAME));
                        mine
                    }
                }
            }).collect();
            look.callables_take_any_life = false;
            if let Some(want) = want {
                want.iter().zip(&params).for_each(|(w, t)| for_lives_where_any_or_static_is_wanted(*w, *t, 0, &mut |w, t| if ours.contains(&t) { wanted_and_own.push((w, t)) }));
                let first_for_the_same_wanted = |l: Ty| {
                    let w = wanted_and_own.iter().find(|x| x.1 == l)?.0;
                    if *w == Kind::At(Life::Static) { Some(w) } else { wanted_and_own.iter().find(|x| x.0 == w).map(|x| x.1) }
                };
                params.iter_mut().for_each(|t| *t = t.fold(&mut |t| first_for_the_same_wanted(t)));
            }
            // WHY: whoever makes the closure shows it of what it holds, and whoever calls it of what it takes and returns.
            held.iter().chain(&params).for_each(|t| look.assume_exists(*t));
            let name = |t: &Ty| as_seen_from_outside(*t, &ours);
            put_closed(c, ClosureFromOutside { type_count: contract.bounds.type_count, held_lives: lives, held: held.iter().map(name).collect(), params: params.iter().map(name).collect(), found: Default::default() });
            let (by, me) = match *b.vars[1].ty {
                Kind::Ref(m, t) => (Some(m), t),
                _ => (None, b.vars[1].ty),
            };
            let Kind::Closure(_, args) = *me else { unreachable!() };
            let mut me = mk(Kind::Closure(c, list(&[args, &ours[..lives]].concat())));
            let mut out = OwnOfClosure { id: c, lives: ours, borrowed_for_the_call: None, held: None };
            if let Some(m) = by {
                let l = look.given();
                me = mk(Kind::In(l, me.refer(m)));
                (out.borrowed_for_the_call, out.held) = (Some(l), Some(look.given()));
            }
            tys.push(type_of_local(&mut look, b, 0));
            tys.push(me);
            tys.extend(params);
            closure = Some(out);
        }
    }
    look.made_in_the_end = tys.first().copied();
    let first = tys.len();
    for (l, v) in b.vars.iter().enumerate().skip(first) {
        look.at = v.span;
        tys.push(type_of_local(&mut look, b, l));
    }
    let life_of_what_is_held = closure.as_ref().and_then(|c| c.held);
    let mut c = Check { look: &mut look, around, b, types_with_lives: tys, loans: vec![], life_of_what_is_held, uses: vec![0; b.vars.len()] };
    c.count_uses();
    c.find_types_of_callables(first);
    if let Some(out) = &mut closure {
        let mut really_is: Vec<(Ty, Ty)> = vec![];
        if let Of::Closure { params_and_ret_wanted: Some(want), .. } = &of {
            for_lives_where_any_or_static_is_wanted(want[want.len() - 1], c.types_with_lives[0], 0, &mut |w, t| really_is.extend(if *w == Kind::At(Life::Static) { Some((t, w)) } else { wanted_and_own.iter().find(|x| x.0 == w).map(|x| (t, x.1)) }));
        }
        let t = c.types_with_lives[0].fold(&mut |t| if let Some(l) = really_is.iter().find(|x| x.0 == t) {
            Some(l.1)
        } else if matches!(*t, Kind::At(Life::ToFind(_))) {
            out.lives.push(c.look.given());
            Some(out.lives[out.lives.len() - 1])
        } else {
            (!t.has(LIFE)).then_some(t)
        });
        // WHY: whoever calls the closure shows it.
        c.look.assume_exists(t);
        c.look.relate(c.types_with_lives[0], t, LONGER_FITS);
        c.types_with_lives[0] = t;
    }
    if let Some(t) = ret_said_but_known_from_body {
        c.look.relate(c.types_with_lives[0], t, LONGER_FITS);
    }
    if let (Of::Whole, Some(f)) = (of, c.look.returns_impl_traits_of) {
        c.look.show_hidden(f);
    }
    c.check_types();
    let drops = if c.loans.is_empty() { vec![] } else { c.types_with_lives.clone().into_iter().map(|t| lives_looked_at_when_dropped(c.look, t)).collect() };
    if c.all_holds(closure) {
        check_borrows(&mut c, drops);
    }
}
impl Check<'_, '_> {
    pub fn is_lent_forever(&self, l: Loc) {
        let closure = self.around.inner.iter().find(|c| std::ptr::eq(&c.1, self.b)).map(|c| c.0);
        self.around.lent_forever.borrow_mut().push((closure, l));
    }
}
fn written_type_with_lives(b: &Body, l: usize) -> Option<Ty> {
    b.written_types_with_lives.iter().find(|s| s.0 as usize == l).map(|s| s.1)
}
fn type_of_local(look: &mut Look, b: &Body, l: usize) -> Ty {
    let t = b.vars[l].ty;
    match written_type_with_lives(b, l) {
        Some(_) if has_closure_not_seen(t) => Ty::error(),
        Some(said) => look.as_written(said, t),
        None if look.may_be_for_any_life(t) => Ty::error(),
        None => look.fill(t),
    }
}
fn has_closure_not_seen(t: Ty) -> bool {
    let mut is = false;
    t.walk(&mut |t| is |= matches!(*t, Kind::Closure(c, _) if !seen(c)));
    is
}
fn types_besides_places(s: &Step) -> Vec<Ty> {
    match s {
        Step::Set(_, Rv::Cast(_, a, b) | Rv::Unsize(_, a, b) | Rv::FnPtr(a, b)) => vec![*a, *b],
        Step::Call(_, Callee::Fn(_, l, _), _) => l.to_vec(),
        Step::Call(_, Callee::Ptr(_, t) | Callee::ByTraitOfFirstArg(_, t), _) => vec![*t],
        _ => vec![],
    }
}
fn see_closures_in(look: &mut Look, around: Around, t: Ty) {
    let mut all = vec![];
    t.walk(&mut |t| if let Kind::Closure(c, _) = *t { all.push(c) });
    for c in all.into_iter().filter(|c| !seen(*c)) {
        let holds = around.names.held_by_closure(c);
        if around.begun.borrow().contains(&c) {
            error(look.at, "a closure can't be given to itself, or be in what it holds");
            put_closed(c, ClosureFromOutside { type_count: 0, held_lives: 0, held: holds.to_vec(), params: vec![], found: Default::default() });
            continue;
        }
        holds.iter().for_each(|t| see_closures_in(look, around, *t));
        let held: Vec<Ty> = holds.iter().map(|t| look.fill(*t)).collect();
        see_closure(around, c, &held, None);
    }
}
fn see_closure(around: Around, c: u32, held: &[Ty], want: Option<Vec<Ty>>) {
    if !seen(c) {
        let Some((_, b)) = around.inner.iter().find(|x| x.0 == c) else { unreachable!("a closure belongs to the body that it's in") };
        around.begun.borrow_mut().push(c);
        look(b, Of::Closure { id: c, held, params_and_ret_wanted: want }, around);
        around.begun.borrow_mut().retain(|x| *x != c);
    }
}
fn for_lives_where_any_or_static_is_wanted(w: Ty, t: Ty, depth: u16, f: &mut dyn FnMut(Ty, Ty)) {
    match *w {
        Kind::At(Life::OfFor { fors_between: d, nth: n }) if d == depth && t.is_life() => f(mk(Kind::At(Life::OfFor { fors_between: 0, nth: n })), t),
        Kind::At(Life::Static) if t.is_life() => f(w, t),
        _ => {
            let (x, y) = (w.parts(), t.parts());
            if x.len() == y.len() && w.with_parts(&y) == t {
                let depth = depth + matches!(*w, Kind::Fn(..) | Kind::Dyn(_)) as u16;
                x.iter().zip(y).for_each(|(w, t)| for_lives_where_any_or_static_is_wanted(*w, t, depth, f));
            }
        }
    }
}
fn as_seen_from_outside(t: Ty, ours: &[Ty]) -> Ty {
    t.fold(&mut |t| ours.iter().position(|o| *o == t).map(|i| mk(Kind::Param(FIRST_LIFE_PARAM + i as u32, kw::Under))))
}

impl Check<'_, '_> {
    fn all_holds(&mut self, closure: Option<OwnOfClosure>) -> bool {
        let wrong = self.look.all_wrong();
        if prints_what_it_knows() {
            if !wrong.is_empty() || !self.look.rules.impossible.is_empty() {
                self.types_with_lives.iter().enumerate().for_each(|(i, t)| eprintln!("  _{i} {}: {t}", self.b.vars[i].name.map_or("", |n| n.str())));
            }
            self.look.print(&wrong);
        }
        let mut bad = !self.look.rules.impossible.is_empty();
        self.look.rules.impossible.iter().for_each(|(at, why)| error(*at, why));
        let Some(out) = closure else {
            wrong.iter().for_each(|w| error(w.at, self.why(w)));
            return !bad && wrong.is_empty();
        };
        let mut found = Found { ret: as_seen_from_outside(self.types_with_lives[0], &out.lives), life_count: out.lives.len(), outlives: vec![], returns_borrow_of_itself: false, same_for_each_call: vec![], really_from_params: vec![] };
        for w in wrong {
            let (a, b) = (self.look.rules.ty(w.what), self.look.rules.ty(w.should_outlive));
            let is_seen_by_who_calls_it = |t: Ty| {
                let mut seen = true;
                t.walk(&mut |t| seen &= !t.is_life() || t.has(FOR) || out.lives.contains(&t) || *t == Kind::At(Life::Static) || matches!(*t, Kind::At(Life::Given(n)) if self.look.is_own_life(n)));
                seen
            };
            if is_seen_by_who_calls_it(a) && is_seen_by_who_calls_it(b) {
                found.outlives.push((as_seen_from_outside(a, &out.lives), as_seen_from_outside(b, &out.lives)));
            } else if Some(a) == out.borrowed_for_the_call && is_seen_by_who_calls_it(b) {
                found.returns_borrow_of_itself = true;
            } else {
                error(w.at, if Some(a) == out.held { "this is borrowed from what the closure holds, and that is gone after it" } else { "this has to work for any lifetime, but it doesn't" });
                bad = true;
            }
        }
        closed(out.id).set_found(found);
        !bad
    }
    fn why(&self, w: &Wrong) -> String {
        let name = |n: u32| match self.look.rules.is(n) {
            Is::Forever => "`'static`".to_string(),
            Is::NamedType => format!("`{}`", self.look.rules.ty(n).without_lives()),
            _ => "a lifetime".to_string(),
        };
        match (self.look.rules.is(w.what), self.look.rules.is(w.should_outlive)) {
            (Is::NamedType, Is::Forever) => format!("what is in `{}` may not last forever, but it has to here: say `+ 'static` where it's declared", self.look.rules.ty(w.what).without_lives()),
            (Is::NamedType, _) => format!("what is in `{}` may not last as long as it has to here", self.look.rules.ty(w.what).without_lives()),
            (_, Is::Forever) => "this has to last forever, but it's only borrowed".into(),
            _ => format!("this may not last as long as it has to here: nothing says that {} lasts longer than {}", name(w.what), name(w.should_outlive)),
        }
    }
    fn count_uses(&mut self) {
        let add = |uses: &mut Vec<u8>, l: Loc, n: u8| uses[l as usize] = uses[l as usize].saturating_add(n);
        for b in &self.b.blocks {
            for (s, _) in &b.steps {
                let call = matches!(s, Step::Call(..));
                each_value_used(s, &mut |v| match v {
                    Val::Move(p) if call && p.path.is_empty() => add(&mut self.uses, p.local, AS_ARGUMENT),
                    Val::Copy(p) | Val::Move(p) => add(&mut self.uses, p.local, ANY_OTHER_USE),
                    _ => {}
                });
                match s {
                    Step::Set(p, r) => {
                        if !p.path.is_empty() {
                            add(&mut self.uses, p.local, ANY_OTHER_USE);
                        }
                        if let Rv::Ref(_, q) | Rv::Raw(_, q) | Rv::Len(q) | Rv::VariantIndex(q) = r {
                            add(&mut self.uses, q.local, ANY_OTHER_USE);
                        }
                    }
                    Step::Call(p, ..) if !p.path.is_empty() => add(&mut self.uses, p.local, ANY_OTHER_USE),
                    Step::CheckIndex { list: p, .. } | Step::KeepFixed { place: p, .. } => add(&mut self.uses, p.local, ANY_OTHER_USE),
                    _ => {}
                }
            }
        }
    }
    pub fn waits_for_its_call(&self, p: Place, mutable: bool) -> bool {
        mutable && p.path.is_empty() && self.b.vars[p.local as usize].name.is_none() && self.uses[p.local as usize] == AS_ARGUMENT
    }

    fn place(&mut self, p: Place) -> Ty {
        let mut t = self.types_with_lives[p.local as usize];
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
                    Some(if f.has(PARAM | PROJ) { self.look.norm(f.put(args, a.contract.bounds.type_count)) } else { f })
                }
                (Pj::Field(i), Kind::Closure(c, args)) => {
                    let c = closed(c);
                    Some(c.held[i as usize].put(args, c.type_count))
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
                    self.look.impossible(format!("what is in a `{}` isn't a `{plain}`", t.without_lives()));
                    return self.look.fill(p.path[p.path.len() - 1].1);
                }
            };
        }
        t
    }
    fn val(&mut self, v: &Val) -> Option<Ty> {
        match v {
            Val::Copy(p) | Val::Move(p) => Some(self.place(*p)),
            Val::Con(Con::NamedConst(c, (args, said)), _) => {
                let it = self.around.names.konst(*c);
                let types: Vec<Ty> = args.iter().map(|t| self.look.fill(*t)).collect();
                let all = self.look.const_with(it, &types, *said);
                let t = self.look.norm(it.ty.put(&all, it.contract.bounds.type_count));
                self.look.show_exists(t);
                Some(t)
            }
            Val::Con(Con::FnWithWritten(said), t) => {
                let Kind::FnDef(f, args) = **t else { return None };
                let mut all = self.look.types_for(f, args, &[], Some(said));
                all.extend(lives_not_told_by_params(self.around.names.func_or_constructor(f)).map(|_| self.look.fresh()));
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
                if lives_matter(self.around.names, inside) {
                    let mut tys = vec![inside];
                    tys.extend((1..b.vars.len()).map(|l| type_of_local(self.look, b, l)));
                    let (was, made) = (self.look.at, self.look.made_in_the_end.replace(inside));
                    let mut c = Check { look: self.look, around: self.around, b, types_with_lives: tys, loans: vec![], life_of_what_is_held: None, uses: vec![0; b.vars.len()] };
                    c.count_uses();
                    c.find_types_of_callables(1);
                    c.check_types();
                    (self.look.at, self.look.made_in_the_end) = (was, made);
                }
                Some(t)
            }
            _ => None,
        }
    }
    fn into(&mut self, v: &Val, to: Ty) {
        if let Some(t) = self.val(v) {
            self.look.relate(t, to, LONGER_FITS);
        }
    }
    // WHY: the types of what can be called say for which lifetimes, and that can only be seen where they come from.
    fn find_types_of_callables(&mut self, first: usize) {
        let mut open: Vec<Loc> = std::iter::once(0).chain(first..self.types_with_lives.len()).filter(|l| *self.types_with_lives[*l] == Kind::Error).map(|l| l as Loc).collect();
        while !open.is_empty() {
            let n = open.len();
            open.retain(|l| {
                let (l, plain) = (*l as usize, self.b.vars[*l as usize].ty);
                let Some(said) = written_type_with_lives(self.b, l).filter(|_| !has_closure_not_seen(plain)) else { return true };
                self.types_with_lives[l] = self.look.as_written(said, plain);
                false
            });
            self.look.callables_take_any_life = true;
            for b in &self.b.blocks {
                for (s, at) in &b.steps {
                    let (Step::Set(p, _) | Step::Call(p, ..)) = s else { continue };
                    if !p.path.is_empty() || !open.contains(&p.local) {
                        continue;
                    }
                    self.look.at = *at;
                    // WHY: a closure is looked at where it's made, because only there it's known what it holds. All others wait for that.
                    let mut known = match s {
                        Step::Set(_, Rv::Agg(Agg::Closure(c), ..)) => !self.around.names.held_by_closure(*c).iter().any(|t| has_closure_not_seen(*t)),
                        _ => !has_closure_not_seen(self.b.vars[p.local as usize].ty) && !types_besides_places(s).into_iter().any(has_closure_not_seen),
                    };
                    touches(s, &mut |l, t| known &= t == Touch::Def || !open.contains(&l));
                    if !known {
                        continue;
                    }
                    if let Some(t) = self.knowing_where_it_goes(p.local, |c| c.type_made_by(s, c.b.vars[p.local as usize].ty)) {
                        let on_its_way = matches!(s, Step::Set(_, Rv::Use(_))) && self.b.vars[p.local as usize].name.is_none();
                        self.types_with_lives[p.local as usize] = if on_its_way { t } else { self.look.with_new_lives(t) };
                        open.retain(|l| *l != p.local);
                    }
                }
            }
            if open.len() == n {
                let makes = |l: &Loc| self.b.blocks.iter().flat_map(|b| &b.steps).any(|(s, _)| matches!(s, Step::Set(p, Rv::Agg(Agg::Closure(_), ..)) if *p == Place::of(*l)));
                let l = open.remove(open.iter().position(makes).unwrap_or(0)) as usize;
                let plain = self.b.vars[l].ty;
                if prints_what_it_knows() {
                    eprintln!("{}: nothing says what _{l} {plain} is", self.b.vars[l].span);
                }
                see_closures_in(self.look, self.around, plain);
                if written_type_with_lives(self.b, l).is_some() {
                    open.push(l as Loc);
                } else {
                    self.types_with_lives[l] = self.look.guessed(plain);
                }
            }
            self.look.callables_take_any_life = false;
        }
        // WHY: what is left is in something that is never made.
        if !self.around.inner.is_empty() {
            self.b.vars.iter().for_each(|v| see_closures_in(self.look, self.around, v.ty));
            self.b.blocks.iter().flat_map(|b| &b.steps).for_each(|(s, _)| types_besides_places(s).into_iter().for_each(|t| see_closures_in(self.look, self.around, t)));
        }
    }
    fn said_where_it_goes(&self, l: Loc, depth: u32) -> Option<Ty> {
        if l == 0 {
            return self.look.made_in_the_end;
        }
        if written_type_with_lives(self.b, l as usize).is_some() {
            return Some(self.types_with_lives[l as usize]);
        }
        if depth > 20 {
            return None;
        }
        let names = self.around.names;
        let mine = |v: &Val| matches!(v, Val::Copy(p) | Val::Move(p) if p.local == l && p.path.is_empty());
        self.b.blocks.iter().flat_map(|b| &b.steps).find_map(|(s, _)| match s {
            Step::Set(p, r) if p.path.is_empty() => {
                let to = || self.said_where_it_goes(p.local, depth + 1);
                match r {
                    Rv::Use(v) if mine(v) => to(),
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
                                Some(t.put(args, a.contract.bounds.type_count))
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
                let f = names.func_or_constructor(*f);
                let t = *f.params.get(all.iter().position(mine)?)?;
                if !t.has(PARAM) || !to.path.is_empty() {
                    return Some(t);
                }
                let made = self.said_where_it_goes(to.local, depth + 1);
                Some(t.fold(&mut |t| if let Kind::Param(i, _) = *t { found_where_param_is(f.ret, made?, i) } else { None }))
            }
            _ => None,
        })
    }
    fn signature_said_where_it_goes(&mut self, l: Loc, depth: u32) -> Option<Vec<Ty>> {
        let names = self.around.names;
        let call = |t: u32| matches!(names.trait_(t).is, KnownTrait::Call(_));
        let sig = |mut t: Ty| loop {
            t = match *t {
                Kind::In(_, x) | Kind::Ref(_, x) => x,
                Kind::Adt(a, args) if a == names.boxed() => args[0],
                Kind::Fn(..) => return Ok(t.parts()),
                Kind::Dyn([b, ..]) if call(b.of) => return Ok([b.args[0].parts(), b.binds.iter().map(|x| x.1).collect()].concat()),
                _ => return Err(t),
            }
        };
        if let Some(Ok(l)) = self.said_where_it_goes(l, 0).map(sig) {
            return Some(l);
        }
        let mine = |v: &Val| matches!(v, Val::Copy(p) | Val::Move(p) if p.local == l && p.path.is_empty());
        let b = self.b;
        b.blocks.iter().flat_map(|b| &b.steps).find_map(|(s, _)| match s {
            Step::Set(p, Rv::Use(v)) if depth < 20 && p.path.is_empty() && mine(v) => self.signature_said_where_it_goes(p.local, depth + 1),
            Step::Set(p, Rv::Ref(_, q)) if depth < 20 && p.path.is_empty() && *q == Place::of(l) => self.signature_said_where_it_goes(p.local, depth + 1),
            Step::Call(_, Callee::Fn(f, ..), all) => {
                let f = names.func_or_constructor(*f);
                let t = sig(*f.params.get(all.iter().position(mine)?)?).err()?;
                let said = &f.contract.bounds.preds;
                let takes = said.iter().find_map(|p| if let Pred::Trait(u, w) = p { (call(*u) && w[0] == t).then(|| w[1].parts()) } else { None })?;
                let ret = said.iter().find_map(|p| if let Pred::Proj(u, _, w, ret) = p { (call(*u) && w[0] == t).then_some(*ret) } else { None });
                let known: Vec<Option<Ty>> = (0..f.contract.bounds.type_count as u32).map(|i| f.params.iter().zip(all.iter()).find_map(|(p, v)| match v {
                    Val::Copy(q) | Val::Move(q) if *self.types_with_lives[q.local as usize] != Kind::Error => found_where_param_is(*p, self.place(*q), i),
                    _ => None,
                })).collect();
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
    fn knowing_where_it_goes<R>(&mut self, to: Loc, f: impl FnOnce(&mut Self) -> R) -> R {
        let was = self.look.made_in_the_end;
        if !self.b.written_types_with_lives.is_empty() {
            self.look.made_in_the_end = self.said_where_it_goes(to, 0).or(was);
        }
        let r = f(self);
        self.look.made_in_the_end = was;
        r
    }
    fn type_made_by(&mut self, s: &Step, plain: Ty) -> Option<Ty> {
        if let Step::Set(to, Rv::Unsize(..) | Rv::FnPtr(..)) = s {
            if let Some(t) = self.said_where_it_goes(to.local, 0).filter(|t| self.look.erased(*t) == plain && !t.has_life_of_outer_for()) {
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
                    if let (true, Some(t)) = (self.look.ties_params_to_each_other(*from), self.said_where_it_goes(to.local, 0)) {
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
                    for (v, t) in l.iter().zip(self.around.names.held_by_closure(*c)) {
                        held.push(match self.val(v) {
                            Some(t) => t,
                            None => self.look.fill(*t),
                        });
                    }
                    let want = self.signature_said_where_it_goes(to.local, 0);
                    see_closure(self.around, *c, &held, want);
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
    fn check_types(&mut self) {
        let b = self.b;
        for (p, said) in &b.written_types_of_patterns {
            self.look.at = b.vars[p.local as usize].span;
            let t = self.place(*p);
            let said = self.look.written(*said, &mut |s| s.fresh());
            self.look.relate(t, said, LONGER_FITS);
        }
        for (i, bl) in b.blocks.iter().enumerate() {
            for (k, (s, at)) in bl.steps.iter().enumerate() {
                self.look.at = *at;
                match s {
                    Step::Set(p, r) => {
                        let to = self.place(*p);
                        self.knowing_where_it_goes(p.local, |c| c.set(*p, to, r, (i, k), *at));
                    }
                    Step::Call(p, c, args) => {
                        let to = self.place(*p);
                        let (made, skip) = match c {
                            Callee::Fn(f, targs, said) => {
                                let given: Vec<Option<Ty>> = args.iter().map(|v| self.val(v)).collect();
                                let targs = self.knowing_where_it_goes(p.local, |c| c.look.types_for(*f, targs, &given, *said));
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
                            self.look.impossible("nothing says how this can be called".into());
                            continue;
                        };
                        for (v, t) in args[skip..].iter().zip(params) {
                            self.into(v, t);
                        }
                        self.look.relate(ret, to, LONGER_FITS);
                    }
                    // WHY: dropping something calls code that counts on it that its type exists, but values only have types that do.
                    Step::Drop(_) | Step::FreeEmptiedBox(_) | Step::Dead(_) => {}
                    Step::CheckIndex { list: p, .. } if array_len(b.place_ty(*p)).is_some() => {}
                    Step::CheckIndex { index: l, list: p } | Step::KeepFixed { place: p, while_used: l } => self.loans.push(Loan { place: *p, mutable: false, waits_for_call_with: None, until: Until::LastUseOf(*l), at: (i, k), span: *at }),
                }
            }
        }
    }
    fn set(&mut self, p: Place, to: Ty, r: &Rv, at: (usize, usize), span: Span) {
        let not = |s: &mut Self| s.look.impossible(format!("this doesn't make a `{}`", to.without_lives()));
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
                    self.look.unsize(t, to, LONGER_FITS);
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
                        let t = self.look.norm(t.put(args, a.contract.bounds.type_count));
                        self.into(x, t);
                    }
                }
                (Agg::Closure(_), Kind::Closure(c, args)) => {
                    let c = closed(c);
                    vals.iter().zip(&c.held).for_each(|(v, t)| self.into(v, t.put(args, c.type_count)));
                }
                _ => not(self),
            },
            Rv::Repeat(v, _) => match *to {
                Kind::Array(t, _) => self.into(v, t),
                _ => not(self),
            },
            Rv::Bin(..) | Rv::Neg(..) | Rv::Not(..) | Rv::Len(_) | Rv::VariantIndex(_) => {}
        }
    }
    fn borrow(&mut self, p: Place, q: Place, mutable: bool, life: Ty, at: (usize, usize), span: Span) {
        let mut behind = false;
        for i in (0..q.path.len()).rev().filter(|i| q.path[*i].0 == Pj::Deref) {
            match *self.place(Place { local: q.local, path: &q.path[..i] }) {
                Kind::In(l, r) => {
                    self.look.must_outlive(l, life);
                    if let (0, 1, Some(holds), false) = (i, q.local, self.life_of_what_is_held, behind) {
                        self.look.must_outlive(holds, life);
                    }
                    behind = true;
                    // WHY: whatever happens to that reference, what it leads to stays.
                    if matches!(*r, Kind::Ref(false, _)) {
                        return;
                    }
                }
                Kind::Ptr(..) => return,
                _ => {}
            }
        }
        let own = self.look.fresh();
        self.look.must_outlive(own, life);
        let life = self.look.rules.life(own);
        self.loans.push(Loan { place: q, mutable, waits_for_call_with: self.waits_for_its_call(p, mutable).then_some(p.local), until: Until::LifeEnds(life), at, span });
    }
}
