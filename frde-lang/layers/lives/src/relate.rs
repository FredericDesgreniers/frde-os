use crate::{solve::*, *};
use frde_form::mir::WrittenArgs;

pub const LONGER_FITS: u8 = 1;
const SHORTER_FITS: u8 = 2;
pub const SAME: u8 = 3;
// WHY: more than any function that is right has needed.
const MOST_STEPS: u32 = 2_000_000;
const MOST_REASONS_IN_EACH_OTHER: u32 = 60;

pub struct Look<'a> {
    pub names: &'a dyn Names,
    whys: Whys<'a>,
    pub rules: Rules,
    facts: Vec<Fact>,
    worlds_with_types_as_written: Vec<u32>,
    pub life_count: u32,
    pub type_count: u32,
    pub types_then_lives: Vec<Ty>,
    pub at: Span,
    world: u32,
    pub callables_take_any_life: bool,
    pub made_in_the_end: Option<Ty>,
    unexplained: Vec<(Ty, bool, u32)>,
    pub returns_impl_traits_of: Option<FnId>,
    pub behind_impl_traits: Vec<Option<(Ty, Tys)>>,
    shown_by_impls: Map<(TraitId, Tys), TypesAndLivesOfImpl>,
    worked_out: Map<Ty, Ty>,
    depth: u32,
    steps: u32,
}

type TypesAndLivesOfImpl = Vec<Ty>;

pub struct ClosureFromOutside {
    pub type_count: usize,
    pub held_lives: usize,
    pub held: Vec<Ty>,
    pub params: Vec<Ty>,
    pub found: std::sync::OnceLock<Found>,
}
pub struct Found {
    pub ret: Ty,
    pub life_count: usize,
    pub outlives: Vec<(Ty, Ty)>,
    pub returns_borrow_of_itself: bool,
    pub same_for_each_call: Vec<usize>,
    pub really_from_params: Vec<ReallyFromParams>,
}
pub struct ReallyFromParams {
    returned: usize,
    taken: usize,
}
impl ClosureFromOutside {
    fn is_of_signature(&self, t: Ty) -> bool {
        matches!(*t, Kind::Param(i, _) if i != u32::MAX && i >= FIRST_LIFE_PARAM + self.held_lives as u32)
    }
    fn life_of_signature(&self, i: usize) -> Ty {
        mk(Kind::Param(FIRST_LIFE_PARAM + (self.held_lives + i) as u32, kw::Under))
    }
    pub fn set_found(&self, mut f: Found) {
        let named = |i: usize| self.life_of_signature(i);
        let takes = |t: Ty| self.params.iter().any(|p| p.determines(&|l| l == t));
        let at = |t: Ty| if let Kind::Param(i, _) = *t { (i - FIRST_LIFE_PARAM) as usize - self.held_lives } else { unreachable!() };
        let mut open = vec![];
        f.ret.each_life_not_determined_by(&self.params, &mut |l| open.push(l));
        for i in (0..f.life_count - self.held_lives).filter(|i| open.contains(&named(*i))) {
            let about: Vec<&(Ty, Ty)> = f.outlives.iter().filter(|e| is_in(named(i), &[e.0, e.1])).collect();
            match about.iter().find(|e| self.is_of_signature(e.0) && takes(e.0)) {
                // WHY: all that is known of it is that others last as long, so it can just as well be one of those that it takes.
                Some(e) if about.iter().all(|e| e.1 == named(i) && e.0 != e.1) => f.really_from_params.push(ReallyFromParams { returned: i, taken: at(e.0) }),
                // WHY: it's part of the closure's type, or someone else could see another one in what it returns.
                _ => f.same_for_each_call.push(i),
            }
        }
        let _ = self.found.set(f);
    }
    fn types_and_lives(&self, args: Tys, mut new_for_this_call: impl FnMut(usize) -> Ty) -> Vec<Ty> {
        let mut all: Vec<Ty> = args.iter().take(self.type_count + self.held_lives).copied().collect();
        let Some(f) = self.found.get() else { return all };
        all.extend((0..f.life_count - self.held_lives).map(|i| match f.same_for_each_call.iter().position(|x| *x == i) {
            Some(n) => args.get(self.type_count + self.held_lives + n).copied().unwrap_or(mk(Kind::At(Life::Static))),
            None => new_for_this_call(i),
        }));
        let signature = self.type_count + self.held_lives;
        f.really_from_params.iter().for_each(|x| all[signature + x.returned] = all[signature + x.taken]);
        all
    }
}
impl Found {
    fn only_says_what_is_from_params(&self, c: &ClosureFromOutside, e: &(Ty, Ty)) -> bool {
        self.really_from_params.iter().any(|x| *e == (c.life_of_signature(x.taken), c.life_of_signature(x.returned)))
    }
    fn is_tied_to_another(&self, c: &ClosureFromOutside, i: usize) -> bool {
        let is: Vec<Ty> = std::iter::once(i).chain(self.really_from_params.iter().filter(|x| x.taken == i).map(|x| x.returned)).map(|i| c.life_of_signature(i)).collect();
        self.outlives.iter().any(|e| is.iter().any(|l| is_in(*l, &[e.0, e.1])) && !self.only_says_what_is_from_params(c, e))
    }
}
thread_local! {
    // WHY: for each thread, because another one can be at the same body, and it mustn't see closures of which not all is known yet.
    static CLOSED: std::cell::RefCell<Map<ClosureId, &'static ClosureFromOutside>> = std::cell::RefCell::default();
}
// WHY: this can be in the middle of the check of another body that needs it, and that still needs its own closures afterwards.
pub fn with_no_closures_seen(check: impl FnOnce()) {
    let was = CLOSED.take();
    check();
    CLOSED.set(was);
}
pub fn put_closed(c: ClosureId, it: ClosureFromOutside) {
    CLOSED.with_borrow_mut(|l| l.insert(c, keep(it)));
}
pub fn seen(c: u32) -> bool {
    CLOSED.with_borrow(|l| l.contains_key(&c))
}
pub fn closed(c: ClosureId) -> &'static ClosureFromOutside {
    CLOSED.with_borrow(|l| l.get(&c).copied()).expect("closures are looked at before what they are in")
}

#[derive(Clone)]
struct Fact {
    is: Pred,
    only_where_outlives: Vec<(Ty, Ty)>,
    written: bool,
}

enum NeededToExist {
    Outlives(Ty, Ty),
    Has(Pred),
}

fn put_all(l: &[Ty], args: &[Ty], n: usize) -> Vec<Ty> {
    l.iter().map(|t| t.put(args, n)).collect()
}
fn put_pred(p: Pred, args: &[Ty], n: usize) -> Pred {
    p.with_parts(&put_all(&p.parts(), args, n))
}
fn pairs(l: &[Ty]) -> impl Iterator<Item = (Ty, Ty)> + '_ {
    l.chunks(2).map(|w| (w[0], w[1]))
}
fn has_in_it(p: Pred, is: &dyn Fn(Ty) -> bool) -> bool {
    let mut found = false;
    p.parts().iter().for_each(|t| t.walk(&mut |t| found |= is(t)));
    found
}
impl Func {
    fn preds_of_impl_trait(&self, n: u32, args: Tys) -> Vec<Pred> {
        self.impl_traits[n as usize].preds.iter().map(|p| put_pred(*p, args, self.contract.bounds.type_count)).collect()
    }
}
fn parts_that_exist(names: &dyn Names, p: Pred) -> usize {
    let (Pred::Trait(t, args) | Pred::Proj(t, _, args, _)) = p;
    let what_a_call_returns = matches!(names.trait_(t).is, KnownTrait::Call(_)) as usize;
    args.len() + what_a_call_returns
}
fn is_dyn(t: Ty) -> bool {
    matches!(*t, Kind::In(_, d) if matches!(*d, Kind::Dyn(_)))
}
// WHY: which type is behind a `dyn` can't change, so even there one that lasts longer fits.
fn variance_behind_pointers(mutable: bool, x: Ty, y: Ty, how: u8) -> u8 {
    if mutable && !(is_dyn(x) && is_dyn(y)) { SAME } else { how }
}
fn variance_of_params(names: &dyn Names, a: u32) -> &'static [u8] {
    static ALL: Memo<u32, &'static [u8]> = Memo::new();
    if let Some(v) = ALL.get(&a) {
        return v;
    }
    fn look(t: Ty, v: u8, n: usize, out: &mut [u8], of: &mut Map<u32, Vec<u8>>, new: &mut Vec<u32>) {
        let both = |w: u8| match w {
            0 => 0,
            SAME => SAME,
            SHORTER_FITS => v >> 1 & 1 | (v & 1) << 1,
            _ => v,
        };
        match *t {
            Kind::Param(u32::MAX, _) => {}
            Kind::Param(i, _) if i >= FIRST_LIFE_PARAM => out[n + (i - FIRST_LIFE_PARAM) as usize] |= v,
            Kind::Param(i, _) => out[i as usize] |= v,
            Kind::In(l, x) => {
                look(l, v, n, out, of, new);
                look(x, v, n, out, of, new);
            }
            Kind::Ref(true, x) | Kind::Ptr(true, x) if !is_dyn(x) => look(x, both(SAME), n, out, of, new),
            Kind::Fn(_, l, r) => {
                l.iter().for_each(|x| look(*x, both(SHORTER_FITS), n, out, of, new));
                look(r, v, n, out, of, new);
            }
            Kind::Adt(b, l) => {
                let how = of.entry(b).or_insert_with(|| {
                    new.push(b);
                    vec![0; l.len()]
                }).clone();
                l.iter().zip(how).for_each(|(x, w)| if w != 0 { look(*x, both(w), n, out, of, new) });
            }
            Kind::Dyn(_) | Kind::Proj(..) | Kind::Opaque(..) | Kind::Closure(..) | Kind::FnDef(..) => t.parts().iter().for_each(|x| look(*x, SAME, n, out, of, new)),
            _ => t.parts().iter().for_each(|x| look(*x, v, n, out, of, new)),
        }
    }
    let count = |a: u32| {
        let b = &names.adt(a).contract.bounds;
        b.type_count + b.lives.len()
    };
    let mut of: Map<u32, Vec<u8>> = Map::default();
    of.insert(a, vec![0; count(a)]);
    let mut all = vec![a];
    loop {
        let mut changed = false;
        let mut i = 0;
        while i < all.len() {
            let b = all[i];
            let it = names.adt(b);
            let mut out = of[&b].clone();
            match it.is {
                Special::UnsafeCell => out[0] = SAME,
                Special::PhantomData => out[0] = LONGER_FITS,
                _ => {
                    let mut new = vec![];
                    for t in it.fields.iter().flatten() {
                        look(*t, LONGER_FITS, it.contract.bounds.type_count, &mut out, &mut of, &mut new);
                    }
                    changed |= !new.is_empty();
                    all.extend(new);
                }
            }
            if of[&b] != out {
                of.insert(b, out);
                changed = true;
            }
            i += 1;
        }
        if !changed {
            break;
        }
    }
    for (b, v) in of {
        ALL.put(b, keep_all(v));
    }
    ALL.get(&a).unwrap()
}

impl<'a> Look<'a> {
    pub fn new(names: &'a dyn Names, whys: Whys<'a>, at: Span) -> Look<'a> {
        Look {
            names, whys, rules: Rules::new(), facts: vec![], worlds_with_types_as_written: vec![], life_count: 0, type_count: 0, types_then_lives: vec![], at, world: OUTERMOST, callables_take_any_life: false, made_in_the_end: None, returns_impl_traits_of: None, behind_impl_traits: vec![], unexplained: vec![],
            shown_by_impls: Map::default(), worked_out: Map::default(), depth: 0, steps: 0,
        }
    }
    pub fn impossible(&mut self, why: String) {
        let at = self.at;
        // WHY: a type that wasn't right was said already.
        if !failed() && !self.rules.impossible.iter().any(|n| n.0 == at) {
            self.rules.impossible.push((at, why));
        }
    }
    pub fn is_own_life(&self, n: u32) -> bool {
        n != FOREVER && n <= self.life_count
    }
    fn takes_a_step(&mut self) -> bool {
        self.steps += 1;
        if self.steps == MOST_STEPS || self.depth == MOST_REASONS_IN_EACH_OTHER {
            self.impossible("this is more than can be looked through".into());
        }
        self.steps < MOST_STEPS && self.depth < MOST_REASONS_IN_EACH_OTHER
    }

    pub fn assume(&mut self, c: &Contract, all: &[Ty]) {
        let Contract { type_params: _, bounds, must_exist } = c;
        let Bounds { type_count, lives: _, preds, outlives, const_params } = bounds;
        let mut facts = std::mem::take(&mut self.facts);
        for p in preds {
            let p = put_pred(*p, all, *type_count);
            self.add_with_what_follows(&mut facts, p, self.outlives_it_is_only_said_for(p), true);
        }
        // WHY: what follows from a trait is shown by who wrote the impl or uses the `dyn`, and the rest by who uses this, in `show`.
        let mut named_or_asked_by_a_trait = vec![];
        for p in facts.iter().map(|f| f.is).filter(|p| !p.is_for_any_lives()) {
            named_or_asked_by_a_trait.extend(self.needed_as_written(&p.parts(), parts_that_exist(self.names, p)));
            if let Pred::Trait(t, args) = p {
                let b = &self.names.trait_(t).contract.bounds;
                named_or_asked_by_a_trait.extend(b.outlives.iter().map(|(a, l)| (a.put(args, b.type_count), l.put(args, b.type_count))));
            }
        }
        // WHY: first all as it was said, because working one out looks at the others.
        self.facts = facts.clone();
        for (i, f) in facts.into_iter().enumerate() {
            self.facts[i] = self.with_types_worked_out(f);
        }
        named_or_asked_by_a_trait.into_iter().for_each(|(a, l)| self.know(a, l));
        for (t, l) in outlives {
            self.know_as(t.put(all, *type_count), l.put(all, *type_count), !self.is_only_said_to_be_callable(bounds, *t));
        }
        for t in must_exist {
            self.assume_exists(t.put(all, *type_count));
        }
        for i in const_params {
            self.know(all[*i as usize], mk(Kind::At(Life::Static)));
        }
    }
    pub fn show(&mut self, c: &Contract, all: &[Ty]) {
        let Contract { type_params: _, bounds, must_exist } = c;
        let Bounds { type_count, lives: _, preds, outlives, const_params: _numbers_always_last } = bounds;
        for p in preds {
            let p = put_pred(*p, all, *type_count);
            if !p.is_for_any_lives() {
                self.needed_as_written(&p.parts(), parts_that_exist(self.names, p)).into_iter().for_each(|(a, l)| self.must_outlive(a, l));
            }
            self.prove(p);
        }
        for (t, l) in outlives {
            self.must_outlive_as(t.put(all, *type_count), l.put(all, *type_count), !self.is_only_said_to_be_callable(bounds, *t));
        }
        for t in must_exist {
            self.show_exists(t.put(all, *type_count));
        }
    }
    fn is_only_said_to_be_callable(&self, b: &Bounds, me: Ty) -> bool {
        let is = |t: u32| matches!(self.names.trait_(t).is, KnownTrait::Call(_));
        matches!(*me, Kind::Param(..)) && b.preds.iter().any(|p| matches!(p, Pred::Trait(t, w) if is(*t) && w[0] == me)) && self.all_assocs_are_named(&b.preds, me, false)
    }
    // WHY: `F: Fn() -> T + 'static` says nothing of `T`, because nobody takes how long that lasts from `F`.
    fn all_assocs_are_named(&self, said: &[Pred], me: Ty, by_other_preds: bool) -> bool {
        said.iter().all(|p| match p {
            Pred::Trait(t, w) if has_in_it(*p, &|t| t == me) => self.is_so_for_all_assocs(*t, &mut |u, name| {
                by_other_preds && w[0] == me && w.len() == 1 && said.iter().any(|p| matches!(p, Pred::Proj(v, n, x, _) if *v == u && *n == name && x[0] == me && x.len() == 1))
            }),
            _ => true,
        })
    }
    fn is_so_for_all_assocs(&self, t: u32, is: &mut dyn FnMut(u32, Sym) -> bool) -> bool {
        let tr = self.names.trait_(t);
        matches!(tr.is, KnownTrait::Call(_)) || tr.types.iter().all(|a| is(t, a.name)) && tr.supers.iter().all(|p| if let Pred::Trait(u, _) = p { self.is_so_for_all_assocs(*u, is) } else { true })
    }
    fn add_with_what_follows(&self, all: &mut Vec<Fact>, p: Pred, only_where_outlives: Vec<(Ty, Ty)>, written: bool) {
        let new = Fact { is: p, only_where_outlives, written };
        match all.iter().position(|f| f.is == p) {
            Some(i) => {
                let old = &all[i];
                // WHY: of two that ask for as much, the text decides, so that it doesn't matter which bound comes first.
                let asks_for_more = (!new.written, new.only_where_outlives.len()).cmp(&(!old.written, old.only_where_outlives.len())).then_with(|| format!("{:?}", new.only_where_outlives).cmp(&format!("{:?}", old.only_where_outlives)));
                if asks_for_more.is_ge() {
                    return;
                }
                all[i] = new.clone();
            }
            None => all.push(new.clone()),
        }
        let Pred::Trait(t, args) = p else { return };
        let tr = self.names.trait_(t);
        for s in tr.supers.iter().filter_map(|s| super_of(*s, args, tr)) {
            let mut when = if s.is_for_any_lives() { new.only_where_outlives.clone() } else { vec![] };
            for w in self.outlives_it_is_only_said_for(s) {
                if !when.contains(&w) {
                    when.push(w);
                }
            }
            self.add_with_what_follows(all, s, when, false);
        }
    }
    fn outlives_it_is_only_said_for(&self, p: Pred) -> Vec<(Ty, Ty)> {
        if !p.is_for_any_lives() {
            return vec![];
        }
        // WHY: with names, so that they aren't taken for those of a `for<..>` further in.
        let close = |t: Ty| t.fold_with_fors_around(0, &mut |t, depth| match *t {
            Kind::Param(i, _) if i >= FIRST_NAME_FOR_ANY_LIFE && i != u32::MAX => Some(mk(Kind::At(Life::OfFor { fors_between: depth, nth: (i - FIRST_NAME_FOR_ANY_LIFE) as u16 }))),
            _ => (!t.has(PARAM)).then_some(t),
        });
        self.needed_as_written(&self.opened_as_names(&p.parts()), parts_that_exist(self.names, p)).into_iter().map(|(a, l)| (close(a), close(l))).filter(|(a, l)| a.has_life_of_outer_for() || l.has_life_of_outer_for()).collect()
    }
    fn with_types_worked_out(&mut self, f: Fact) -> Fact {
        let p = f.is;
        if !p.has(PROJ) {
            return f;
        }
        let n = p.parts().len();
        let l: Vec<Ty> = p.parts().into_iter().chain(f.only_where_outlives.iter().flat_map(|w| [w.0, w.1])).collect();
        let l = self.change_inside_for(&l, |s, l| {
            // WHY: `fit` shows it for each real lifetime.
            pairs(&l[n..]).for_each(|(a, l)| s.know(a, l));
            [s.norm_all(&l[..n]), l[n..].to_vec()].concat()
        });
        Fact { is: p.with_parts(&l[..n]), only_where_outlives: pairs(&l[n..]).collect(), written: f.written }
    }
    pub fn assume_exists(&mut self, t: Ty) {
        self.assume_named(&[t], 1, false);
    }
    fn assume_named(&mut self, l: &[Ty], exist: usize, only_of_arbitrary_lives: bool) {
        for (t, l) in self.needed_as_written_and_worked_out(l, exist) {
            if !only_of_arbitrary_lives || self.rules.is(self.rules.life(l)) == Is::Arbitrary || self.lives_a_borrow_can_be_in(t).iter().any(|n| self.rules.is(*n) == Is::Arbitrary) {
                self.know(t, l);
            }
        }
    }
    fn show_named(&mut self, l: &[Ty], exist: usize) {
        self.needed_as_written_and_worked_out(l, exist).into_iter().for_each(|(t, l)| self.must_outlive(t, l));
    }
    pub fn show_exists(&mut self, t: Ty) {
        self.show_named(&[t], 1);
        let t = self.norm(t);
        let mut found = vec![];
        self.needs(t, true, &mut |e| if let NeededToExist::Has(p) = e { found.push(p) });
        found.into_iter().for_each(|p| self.prove(p));
    }
    fn needed_as_written(&self, l: &[Ty], exist: usize) -> Vec<(Ty, Ty)> {
        let mut out = vec![];
        for (i, t) in l.iter().enumerate() {
            self.needs(*t, i < exist, &mut |e| if let NeededToExist::Outlives(t, l) = e {
                if !out.contains(&(t, l)) {
                    out.push((t, l));
                }
            });
        }
        out
    }
    fn needed_as_written_and_worked_out(&mut self, l: &[Ty], exist: usize) -> Vec<(Ty, Ty)> {
        let mut out = self.needed_as_written(l, exist);
        if l.iter().any(|t| t.has(PROJ)) {
            let l = self.norm_all(&l[..exist.min(l.len())]);
            out.extend(self.needed_as_written(&l, exist));
        }
        out
    }
    // WHY: what a type of a trait asks for comes from how it's written, because it can't be seen any more in what it's worked out to.
    fn needs(&self, t: Ty, to_exist: bool, f: &mut dyn FnMut(NeededToExist)) {
        if !t.has(LIFE | PARAM) {
            return;
        }
        let lasts = |a: Ty, l: Ty, f: &mut dyn FnMut(NeededToExist)| if !a.has_life_of_outer_for() && !l.has_life_of_outer_for() { f(NeededToExist::Outlives(a, l)) };
        match *t {
            Kind::In(l, r) if to_exist => match *r {
                Kind::Ref(_, x) => lasts(x, l, f),
                Kind::Dyn([b, ..]) => self.outlives_by_trait(b.of, list(&[&[t], b.args].concat()), &mut |m| lasts(l, m, f)),
                _ => {}
            },
            Kind::Adt(a, args) if to_exist => {
                let b = &self.names.adt(a).contract.bounds;
                for (t, l) in &b.outlives {
                    lasts(t.put(args, b.type_count), l.put(args, b.type_count), f);
                }
                if !args.iter().any(|t| t.has_life_of_outer_for()) {
                    b.preds.iter().for_each(|p| f(NeededToExist::Has(put_pred(*p, args, b.type_count))));
                }
            }
            Kind::Proj(tr, name, args) => {
                self.asked_of_user_of_assoc(tr, name, args).into_iter().for_each(|(a, l)| lasts(a, l, f));
                return args.iter().for_each(|t| self.needs(*t, true, f));
            }
            Kind::Fn(..) | Kind::Dyn(_) => return t.parts().iter().for_each(|t| self.needs(*t, false, f)),
            Kind::Closure(c, args) => {
                let c = closed(c);
                c.held.iter().for_each(|t| self.needs(t.put(args, c.type_count), to_exist, f));
            }
            _ => {}
        }
        t.parts().iter().for_each(|t| self.needs(*t, to_exist, f));
    }
    fn outlives_by_trait(&self, t: u32, args: Tys, f: &mut dyn FnMut(Ty)) {
        let tr = self.names.trait_(t);
        let b = &tr.contract.bounds;
        b.outlives.iter().filter(|o| matches!(*o.0, Kind::Param(SELF_OF_TRAIT, _))).for_each(|o| f(o.1.put(args, b.type_count)));
        tr.supers.iter().filter_map(|s| super_of(*s, args, tr)).for_each(|s| if let Pred::Trait(u, with) = s {
            let says_it_of_the_same_type = with[0] == args[0];
            if says_it_of_the_same_type {
                self.outlives_by_trait(u, with, f);
            }
        });
    }
    fn asked_of_user_of_assoc(&self, t: u32, name: Sym, args: Tys) -> Vec<(Ty, Ty)> {
        let tr = self.names.trait_(t);
        let n = tr.contract.bounds.type_count;
        tr.types.iter().filter(|x| x.name == name).flat_map(|x| &x.asked_of_its_user).map(|(a, l)| (a.put(args, n), l.put(args, n))).collect()
    }
    // WHY: someone else has to show with `must_outlive` what is counted on here, or something wrong gets through.
    pub fn know(&mut self, t: Ty, l: Ty) {
        self.know_as(t, l, true);
    }
    fn know_as(&mut self, t: Ty, l: Ty, with_assocs: bool) {
        let t = self.norm(t);
        let l = self.rules.life(l);
        let t = t.fold_with_fors_around(0, &mut |t, _| (matches!(*t, Kind::Proj(..) | Kind::Opaque(..)) && t.has_life_of_outer_for()).then(Ty::unit));
        for n in self.names_in(t, with_assocs) {
            let world = self.world;
            self.rules.know(n, l, world);
        }
    }
    pub fn must_outlive(&mut self, t: Ty, l: Ty) {
        self.must_outlive_as(t, l, true);
    }
    fn value_must_outlive(&mut self, t: Ty, l: Ty) {
        self.must_outlive_as(t, l, false);
    }
    fn must_outlive_as(&mut self, t: Ty, l: Ty, with_assocs: bool) {
        let l = if l.has(FOR) { FOREVER } else { self.rules.life(l) };
        let t = self.norm(t);
        let at = self.at;
        for (p, with_assocs) in self.parts_that_last(t, with_assocs) {
            match *p {
                Kind::Proj(..) | Kind::Opaque(..) if self.has_life_to_find(p) => {
                    let said = self.outlives_as_declared(p);
                    let from = self.worked_out_from(p);
                    self.rules.must_outlive_once_decided(p, with_assocs, said, from, l, at);
                }
                _ => {
                    let n = self.number(p, with_assocs);
                    self.rules.must_outlive(n, l, at);
                }
            }
        }
    }
    fn parts_that_last(&self, t: Ty, with_assocs: bool) -> Vec<(Ty, bool)> {
        fn look(me: &Look, t: Ty, with_assocs: bool, out: &mut Vec<(Ty, bool)>) {
            let names = me.names;
            if !lives_matter(names, t) && !t.is_life() {
                return;
            }
            match *t {
                Kind::At(Life::OfFor { .. }) | Kind::Param(u32::MAX, _) => {}
                // WHY: inside of a `for<..>` it has no number of its own, so it lasts if all does that it's worked out from.
                Kind::Proj(..) | Kind::Opaque(..) if t.has_life_of_outer_for() => t.parts().iter().for_each(|t| look(me, *t, with_assocs, out)),
                Kind::At(_) | Kind::Param(..) | Kind::Proj(..) | Kind::Opaque(..) => {
                    let with_assocs = with_assocs && !t.is_life();
                    if out.contains(&(t, with_assocs)) {
                        return;
                    }
                    out.push((t, with_assocs));
                    // WHY: what isn't found out yet has no number, so what its traits give is asked for right here.
                    if with_assocs && me.has_life_to_find(t) {
                        me.said_assocs(t).into_iter().for_each(|(_, t)| look(me, t, with_assocs, out));
                    }
                }
                Kind::Array(x, _) => look(me, x, with_assocs, out),
                Kind::Closure(c, args) => {
                    let c = closed(c);
                    c.held.iter().for_each(|h| look(me, h.put(args, c.type_count), with_assocs, out));
                    if let (Some(f), true) = (c.found.get(), with_assocs) {
                        // WHY: only what it returns, because what it takes is for whoever calls it to say.
                        look(me, f.ret.put(&c.types_and_lives(args, |_| mk(Kind::At(Life::Static))), c.type_count), with_assocs, out);
                    }
                }
                Kind::FnDef(..) if !with_assocs => {}
                Kind::Adt(a, args) => {
                    let b = &names.adt(a).contract.bounds;
                    args.iter().enumerate().for_each(|(i, t)| look(me, *t, with_assocs || b.preds.iter().any(|p| has_in_it(*p, &|t| matches!(*t, Kind::Param(n, _) if n as usize == i))), out));
                }
                _ => t.parts().iter().for_each(|t| look(me, *t, with_assocs, out)),
            }
        }
        let mut out = vec![];
        look(self, t, with_assocs, &mut out);
        out
    }
    fn names_in(&mut self, t: Ty, with_assocs: bool) -> Vec<u32> {
        self.parts_that_last(t, with_assocs).into_iter().map(|(t, with_assocs)| self.number(t, with_assocs)).collect()
    }
    fn said_assocs(&self, t: Ty) -> Vec<(Tys, Ty)> {
        let hides = if let Kind::Opaque(f, n, args) = *t { self.names.func_or_constructor(f).preds_of_impl_trait(n, args) } else { vec![] };
        self.facts.iter().map(|f| f.is).chain(hides).filter_map(|p| match p {
            Pred::Proj(_, _, w, ret) if w[0] == t => Some((w, ret)),
            _ => None,
        }).collect()
    }
    fn has_life_to_find(&self, t: Ty) -> bool {
        let mut open = false;
        t.walk(&mut |t| open |= matches!(*t, Kind::At(Life::ToFind(_))));
        open
    }
    fn number(&mut self, t: Ty, with_assocs: bool) -> u32 {
        if t.is_life() {
            return self.rules.life(t);
        }
        let (n, new) = self.rules.named_type(t, with_assocs);
        if new {
            self.unexplained.push((t, with_assocs, n));
        }
        n
    }
    // WHY: only at the end, because one can lead to itself: `T: Deref<Target = T::E>`.
    fn explain(&mut self) {
        while let Some((t, with_assocs, n)) = self.unexplained.pop() {
            let world = self.rules.world_of(n);
            if !matches!(*t, Kind::Param(..)) {
                if let Some(from) = self.worked_out_from(t) {
                    self.rules.lasts_if(n, from);
                }
            }
            if !with_assocs {
                // WHY: shown by who wrote the impl or uses the `dyn`, and for an `impl Trait` by the function that returns it.
                for l in self.outlives_as_declared(t) {
                    self.rules.know(n, l, world);
                }
                continue;
            }
            let value = self.number(t, false);
            self.rules.know(value, n, world);
            let named = self.said_assocs(t);
            // WHY: a value alone is only shown to last where all that its traits give is named, so those and the value are all of it.
            let from = named.iter().flat_map(|(_, t)| self.names_in(*t, true)).chain([value]).collect();
            self.rules.lasts_if(n, from);
            for t in told(&mut vec![t], named.iter().map(|(w, t)| (&w[1..], *t)).collect()) {
                for m in self.names_in(t, true) {
                    self.rules.know(m, n, world);
                }
            }
        }
    }
    // WHY: whoever is called can make what it returns from something that its own type doesn't say.
    fn worked_out_from(&mut self, t: Ty) -> Option<Vec<u32>> {
        match *t {
            Kind::Proj(tr, ..) if matches!(self.names.trait_(tr).is, KnownTrait::Call(_)) => None,
            _ => Some(t.parts().iter().flat_map(|t| self.names_in(*t, true)).collect()),
        }
    }
    fn outlives_as_declared(&mut self, t: Ty) -> Vec<u32> {
        let (lasts, args, n) = match *t {
            Kind::Proj(tr, name, args) => {
                let tr = self.names.trait_(tr);
                (tr.types.iter().find(|a| a.name == name).map_or(&[][..], |a| &a.outlives), args, tr.contract.bounds.type_count)
            }
            Kind::Opaque(f, n, args) => {
                let f = self.names.func_or_constructor(f);
                (&f.impl_traits[n as usize].outlives[..], args, f.contract.bounds.type_count)
            }
            _ => return vec![],
        };
        let mut all: Vec<Ty> = lasts.iter().map(|l| l.put(args, n)).collect();
        for f in self.said_by_type_itself(t) {
            if let Pred::Trait(u, args) = f.is {
                let b = &self.names.trait_(u).contract.bounds;
                all.extend(b.outlives.iter().filter(|o| o.0.put(args, b.type_count) == t).map(|o| o.1.put(args, b.type_count)));
            }
        }
        all.into_iter().filter(|l| !l.has(FOR)).map(|l| self.rules.life(l)).collect()
    }

    pub fn fresh(&mut self) -> Ty {
        self.rules.new_life(Is::ToFind, self.world)
    }
    pub fn given(&mut self) -> Ty {
        self.rules.new_life(Is::Given, OUTERMOST)
    }
    pub fn lives_a_borrow_can_be_in(&self, t: Ty) -> Vec<u32> {
        let mut out = vec![];
        fn look(names: &dyn Names, r: &Rules, t: Ty, out: &mut Vec<u32>) {
            match *t {
                Kind::At(Life::OfFor { .. }) => {}
                Kind::At(_) => {
                    let n = r.life(t);
                    if !out.contains(&n) {
                        out.push(n);
                    }
                }
                Kind::Closure(c, args) => {
                    let c = closed(c);
                    c.held.iter().map(|h| h.put(args, c.type_count)).chain(args[c.type_count..].iter().skip(c.held_lives).copied()).for_each(|h| look(names, r, h, out));
                }
                _ if lives_matter(names, t) => t.parts().iter().for_each(|t| look(names, r, *t, out)),
                _ => {}
            }
        }
        look(self.names, &self.rules, t, &mut out);
        out
    }
    fn with_lives_for_any(&mut self, l: &[Ty], new: &mut dyn FnMut(&mut Self) -> Ty) -> Vec<Ty> {
        let mut with: Vec<Option<Ty>> = vec![];
        l.iter().map(|t| t.with_lives_of_its_for(&mut |n| {
            while with.len() <= n as usize {
                with.push(None);
            }
            *with[n as usize].get_or_insert_with(|| new(self))
        })).collect()
    }
    fn for_some(&mut self, l: &[Ty], exist: usize) -> Vec<Ty> {
        let l = self.with_lives_for_any(l, &mut |s| s.fresh());
        self.show_named(&l, exist);
        self.norm_all(&l)
    }
    fn for_all<R>(&mut self, l: &[Ty], exist: usize, f: impl FnOnce(&mut Self, &[Ty]) -> R) -> R {
        if !l.iter().any(|t| t.has(FOR)) {
            return f(self, l);
        }
        let was = self.world;
        self.world = self.rules.new_world_in(was);
        let world = self.world;
        let l = self.with_lives_for_any(l, &mut |s| s.rules.new_life(Is::Arbitrary, world));
        // WHY: `for_some` and `fit` show it for each real lifetime.
        self.assume_named(&l, exist, true);
        let l = self.norm_all(&l);
        let r = f(self, &l);
        self.world = was;
        r
    }

    pub fn for_arbitrary_lives(&mut self, n: usize, f: impl FnOnce(&mut Self, &[Ty])) {
        let was = self.world;
        self.world = self.rules.new_world_in(was);
        let world = self.world;
        let l: Vec<Ty> = (0..n).map(|_| self.rules.new_life(Is::Arbitrary, world)).collect();
        f(self, &l);
        self.world = was;
    }

    pub fn fill(&mut self, t: Ty) -> Ty {
        let t = self.filled(t, 0, &mut |s, _| s.fresh());
        self.show_exists(t);
        self.norm(t)
    }
    pub fn filled(&mut self, t: Ty, depth: u16, new: &mut dyn FnMut(&mut Self, u16) -> Ty) -> Ty {
        if self.has_no_place_for_a_life(t) {
            return t;
        }
        match *t {
            Kind::Ref(m, x) => {
                let l = new(self, depth);
                let x = self.filled(x, depth, new);
                mk(Kind::In(l, x.refer(m)))
            }
            Kind::Dyn(b) => {
                let b = b.iter().map(|b| {
                    let tr = self.names.trait_(b.of);
                    if let KnownTrait::Call(_) = tr.is {
                        let l = self.filled_callable(&[b.args[0], b.binds.first().map_or(Ty::unit(), |x| x.1)], depth, new);
                        return DynBound { of: b.of, args: list(&l[..1]), binds: keep_all(b.binds.iter().map(|x| (x.0, l[1])).collect()) };
                    }
                    DynBound {
                        of: b.of,
                        args: self.filled_all(b.args, depth + 1, new, tr.contract.bounds.lives.len()),
                        binds: keep_all(b.binds.iter().map(|(n, t)| (*n, self.filled(*t, depth + 1, new))).collect()),
                    }
                }).collect();
                let l = new(self, depth);
                mk(Kind::In(l, mk(Kind::Dyn(keep_all(b)))))
            }
            Kind::Ptr(m, x) => self.filled(x, depth, new).ptr(m),
            Kind::Slice(x) => self.filled(x, depth, new).slice(),
            Kind::Array(x, n) => mk(Kind::Array(self.filled(x, depth, new), n)),
            Kind::Tuple(l) => mk(Kind::Tuple(self.filled_all(l, depth, new, 0))),
            Kind::Adt(_, l) | Kind::FnDef(_, l) | Kind::Closure(_, l) | Kind::Proj(_, _, l) | Kind::Opaque(_, _, l) => {
                let l = self.filled_all(l, depth, new, own_lives(self.names, t));
                mk(match *t {
                    Kind::Adt(a, _) => Kind::Adt(a, l),
                    Kind::FnDef(f, _) => Kind::FnDef(f, l),
                    Kind::Closure(c, _) => Kind::Closure(c, l),
                    Kind::Proj(tr, n, _) => Kind::Proj(tr, n, l),
                    Kind::Opaque(f, n, _) => Kind::Opaque(f, n, l),
                    _ => unreachable!(),
                })
            }
            Kind::Fn(a, l, r) => {
                let l = self.filled_callable(&[l, &[r]].concat(), depth, new);
                mk(Kind::Fn(a, list(&l[..l.len() - 1]), l[l.len() - 1]))
            }
            _ => t,
        }
    }
    fn filled_all(&mut self, l: Tys, depth: u16, new: &mut dyn FnMut(&mut Self, u16) -> Ty, lives: usize) -> Tys {
        let mut out: Vec<Ty> = l.iter().map(|t| self.filled(*t, depth, new)).collect();
        out.extend((0..lives).map(|_| new(self, depth)));
        list(&out)
    }
    fn filled_callable(&mut self, l: &[Ty], depth: u16, new: &mut dyn FnMut(&mut Self, u16) -> Ty) -> Vec<Ty> {
        let depth = depth + 1;
        if !self.callables_take_any_life {
            return l.iter().map(|t| self.filled(*t, depth, new)).collect();
        }
        let (ret, params) = l.split_last().unwrap();
        let mut lives_taken = 0;
        let mut out: Vec<Ty> = params.iter().map(|t| self.filled(*t, depth, &mut |_, d| {
            lives_taken += 1;
            mk(Kind::At(Life::OfFor { fors_between: d - depth, nth: lives_taken - 1 }))
        })).collect();
        out.push(match lives_taken {
            1 => self.filled(*ret, depth, &mut |_, d| mk(Kind::At(Life::OfFor { fors_between: d - depth, nth: 0 }))),
            _ => self.filled(*ret, depth, new),
        });
        out
    }
    fn has_no_place_for_a_life(&self, t: Ty) -> bool {
        static ALL: Memo<Ty, bool> = Memo::new();
        match *t {
            Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Str | Kind::Never | Kind::Param(..) | Kind::Const(_) | Kind::Error => true,
            Kind::Ref(..) | Kind::Dyn(_) => false,
            _ => ALL.get(&t).unwrap_or_else(|| ALL.put(t, own_lives(self.names, t) == 0 && t.parts().iter().all(|t| self.has_no_place_for_a_life(*t)))),
        }
    }

    pub fn written(&mut self, t: Ty, unwritten: &mut dyn FnMut(&mut Self) -> Ty) -> Ty {
        let t = t.fold(&mut |t| match *t {
            Kind::At(Life::ToFind(_)) => Some(unwritten(self)),
            Kind::Proj(..) if t.has(ERROR) => Some(Ty::error()),
            _ => (!t.has(LIFE)).then_some(t),
        });
        let t = t.put(&self.types_then_lives, self.type_count as usize);
        self.norm(t)
    }
    pub fn as_written(&mut self, said: Ty, plain: Ty) -> Ty {
        let t = self.written(said, &mut |s| s.fresh());
        if !t.has(ERROR) && self.erased(t) == plain {
            self.show_exists(t);
            return t;
        }
        let mine = self.guessed(plain);
        self.relate(mine, t, SAME);
        mine
    }
    fn has_to_be_as_written(&mut self, all: &[Ty], types: usize, me: Option<Ty>, said: Option<&WrittenArgs>) {
        let Some(said) = said else { return };
        let (t, l) = all.split_at(types);
        for (mine, t) in t.iter().zip(said.types_or_error).chain(l.iter().zip(said.lives_or_to_find)) {
            let t = self.written(*t, &mut |s| s.fresh());
            self.relate(*mine, t, SAME);
        }
        if let (Some(me), Some(t)) = (me, said.type_before_name) {
            let me = self.norm(me.put(all, types));
            let t = self.written(t, &mut |s| s.fresh());
            self.relate(me, t, SAME);
        }
    }
    pub fn const_with(&mut self, it: &Const, types: &[Ty], said: Option<&WrittenArgs>) -> Vec<Ty> {
        let b = &it.contract.bounds;
        let mut all = types.to_vec();
        all.extend(b.lives.iter().map(|_| self.fresh()));
        self.has_to_be_as_written(&all, b.type_count, it.self_ty, said);
        self.show(&it.contract, &all);
        all
    }

    pub fn relate(&mut self, from: Ty, to: Ty, how: u8) {
        if from == to || !self.takes_a_step() {
            return;
        }
        if how == SHORTER_FITS {
            return self.relate(to, from, LONGER_FITS);
        }
        if from.is_life() && to.is_life() {
            let (x, y, at) = (self.rules.life(from), self.rules.life(to), self.at);
            self.rules.must_outlive(x, y, at);
            if how == SAME {
                self.rules.must_outlive(y, x, at);
            }
            return;
        }
        match (*from, *to) {
            (Kind::Never | Kind::Error, _) | (_, Kind::Error) => {}
            (_, Kind::Opaque(f, n, args)) if self.returns_impl_traits_of == Some(f) && !matches!(*from, Kind::Opaque(g, ..) if g == f) => self.hide(from, n, args),
            (Kind::In(l, x), Kind::In(m, y)) => {
                self.relate(l, m, how);
                self.relate(x, y, how);
            }
            (Kind::Ref(_, x), Kind::Ref(m, y)) | (Kind::Ptr(_, x), Kind::Ptr(m, y)) => self.relate(x, y, variance_behind_pointers(m, x, y, how)),
            (Kind::Slice(x), Kind::Slice(y)) | (Kind::Array(x, _), Kind::Array(y, _)) => self.relate(x, y, how),
            (Kind::Tuple(l), Kind::Tuple(k)) if l.len() == k.len() => l.iter().zip(k).for_each(|(x, y)| self.relate(*x, *y, how)),
            (Kind::Adt(d, l), Kind::Adt(e, k)) if d == e && l.len() == k.len() => {
                for ((x, y), v) in l.iter().zip(k).zip(variance_of_params(self.names, d)) {
                    self.relate(*x, *y, if how == SAME { SAME } else { (*v).max(LONGER_FITS) });
                }
            }
            (Kind::Fn(_, l, _), Kind::Fn(_, k, _)) if l.len() == k.len() => {
                for (from, to) in [(from, to), (to, from)].into_iter().take(if how == SAME { 2 } else { 1 }) {
                    self.for_all(&to.parts(), usize::MAX, |s, to| {
                        let from = s.for_some(&from.parts(), usize::MAX);
                        let n = l.len();
                        to[..n].iter().zip(&from).for_each(|(t, f)| s.relate(*t, *f, LONGER_FITS));
                        s.relate(from[n], to[n], LONGER_FITS);
                    });
                }
            }
            (Kind::Dyn(l), Kind::Dyn(k)) if l.iter().zip(k).all(|(x, y)| x.of == y.of) && l.len() == k.len() => {
                for (from, to) in [(from, to), (to, from)].into_iter().take(if how == SAME { 2 } else { 1 }) {
                    let exist = self.parts_of_dyn_that_exist(k);
                    self.for_all(&to.parts(), exist, |s, to| {
                        // WHY: it can be said for fewer lifetimes now, and then nobody sees any more for which ones it was so.
                        let from = s.for_some(&from.parts(), exist);
                        from.iter().zip(to).for_each(|(x, y)| s.relate(*x, *y, SAME));
                    });
                }
            }
            (Kind::Closure(c, l), Kind::Closure(d, k)) if c == d && l.len() == k.len() => self.relate_all(l, k),
            (Kind::FnDef(c, l), Kind::FnDef(d, k)) if c == d && l.len() == k.len() => self.relate_all(l, k),
            (Kind::Opaque(c, n, l), Kind::Opaque(d, m, k)) if c == d && n == m && l.len() == k.len() => self.relate_all(l, k),
            (Kind::Proj(c, n, l), Kind::Proj(d, m, k)) if c == d && n == m && l.len() == k.len() => self.relate_all(l, k),
            _ if !from.has(LIFE) && !to.has(LIFE) => {}
            _ => self.impossible(format!("a `{}` can't be a `{}` here", from.without_lives(), to.without_lives())),
        }
    }
    fn parts_of_dyn_that_exist(&self, b: &[DynBound]) -> usize {
        if matches!(self.names.trait_(b[0].of).is, KnownTrait::Call(_)) { usize::MAX } else { b[0].args.len() }
    }
    fn relate_all(&mut self, l: Tys, k: Tys) {
        l.iter().zip(k).for_each(|(x, y)| self.relate(*x, *y, SAME));
    }
    fn hide(&mut self, t: Ty, n: u32, args: Tys) {
        while self.behind_impl_traits.len() <= n as usize {
            self.behind_impl_traits.push(None);
        }
        if let Some((was, _)) = self.behind_impl_traits[n as usize] {
            return self.relate(t, was, SAME);
        }
        self.behind_impl_traits[n as usize] = Some((t, args));
        let all = self.given();
        for t in args {
            // WHY: whoever has the hidden type shows it, by `worked_out_from`.
            self.know(*t, all);
        }
        self.must_outlive(t, all);
    }
    pub fn show_hidden(&mut self, f: u32) {
        let f = self.names.func_or_constructor(f);
        let n = f.contract.bounds.type_count;
        for (i, h) in f.impl_traits.iter().enumerate() {
            // WHY: nobody gets one if the function never returns.
            let Some(Some((t, args))) = self.behind_impl_traits.get(i).copied() else { continue };
            for p in &h.preds {
                let p = put_pred(*p, args, n);
                self.prove(p.fold(&mut |u| match *u {
                    Kind::Opaque(g, k, _) if Some(g) == self.returns_impl_traits_of && k as usize == i => Some(t),
                    _ => None,
                }));
            }
            let mut me = None;
            h.preds.iter().for_each(|p| p.parts()[0].walk(&mut |t| if matches!(*t, Kind::Opaque(g, k, _) if Some(g) == self.returns_impl_traits_of && k as usize == i) { me = Some(t) }));
            let named = me.is_some_and(|me| self.all_assocs_are_named(&h.preds, me, true));
            for l in &h.outlives {
                self.must_outlive_as(t, l.put(args, n), !named);
            }
        }
    }

    fn said_by_type_itself(&mut self, t: Ty) -> Vec<Fact> {
        let preds: Vec<Pred> = match *t {
            Kind::Proj(tr, name, args) => {
                let tr = self.names.trait_(tr);
                tr.types.iter().filter(|a| a.name == name).flat_map(|a| &a.preds).map(|p| put_pred(*p, args, tr.contract.bounds.type_count)).collect()
            }
            Kind::Opaque(f, n, args) => {
                self.names.func_or_constructor(f).preds_of_impl_trait(n, args)
            }
            Kind::In(_, d) => {
                let Kind::Dyn(b) = *d else { return vec![] };
                b.iter().flat_map(|b| self.said_by_dyn(b, t)).collect()
            }
            _ => return vec![],
        };
        let mut out = vec![];
        preds.into_iter().for_each(|p| self.add_with_what_follows(&mut out, p, self.outlives_it_is_only_said_for(p), true));
        // WHY: a `dyn` can still have types of traits in it as they were written.
        if is_dyn(t) { out.into_iter().map(|f| self.with_types_worked_out(f)).collect() } else { out }
    }
    fn said_by_dyn(&self, b: &DynBound, me: Ty) -> Vec<Pred> {
        let args = list(&[&[me], b.args].concat());
        let mut out = vec![Pred::Trait(b.of, args)];
        for (n, ty) in b.binds {
            if let Some((owner, args)) = self.trait_with_assoc(b.of, args, *n) {
                out.push(Pred::Proj(owner, *n, args, *ty));
            }
        }
        out
    }
    fn trait_with_assoc(&self, t: u32, args: Tys, name: Sym) -> Option<(u32, Tys)> {
        let tr = self.names.trait_(t);
        if tr.types.iter().any(|a| a.name == name) {
            return Some((t, args));
        }
        tr.supers.iter().find_map(|p| if let Pred::Trait(u, _) = p {
            let Pred::Trait(_, a) = super_of(*p, args, tr)? else { return None };
            self.trait_with_assoc(*u, a, name)
        } else {
            None
        })
    }
    fn find_said(&mut self, args: Tys, want: impl Fn(&Pred) -> Option<Tys>) -> Option<Fact> {
        let plain = self.erased_all(args);
        let fits = |s: &Self, f: &Fact| want(&f.is).is_some_and(|a| a.len() == args.len() && s.erased_all(a) == plain);
        let mut all: Vec<Fact> = self.facts.iter().filter(|f| fits(self, f)).cloned().collect();
        if all.is_empty() {
            all = self.said_by_type_itself(args[0]);
            all.retain(|f| fits(self, f));
        }
        let with_the_same_lives = all.iter().position(|f| want(&f.is) == Some(args)).unwrap_or(0);
        (!all.is_empty()).then(|| all.swap_remove(with_the_same_lives))
    }
    fn bind(&mut self, w: Ty, a: Ty, map: &mut Map<Ty, Ty>, rest: &mut Vec<(Ty, Ty)>) {
        if w == a && !w.has(PARAM) {
            return;
        }
        if matches!(*w, Kind::Param(i, _) if i != u32::MAX) {
            return match map.get(&w) {
                Some(b) => self.relate(*b, a, SAME),
                None => drop(map.insert(w, a)),
            };
        }
        if w.is_life() && a.is_life() {
            return self.relate(w, a, SAME);
        }
        let (x, y) = (w.parts(), a.parts());
        // WHY: what is in a `for<..>` of its own can't be told apart from here.
        if matches!(*w, Kind::Proj(..) | Kind::Fn(..) | Kind::Dyn(_)) || x.len() != y.len() || w.with_parts(&y) != a {
            return rest.push((w, a));
        }
        x.iter().zip(y).for_each(|(w, a)| self.bind(*w, a, map, rest));
    }
    fn fit(&mut self, f: Fact, args: Tys) -> Pred {
        let p = f.is;
        // WHY: whoever said it has only shown it for those that can exist.
        if p.is_for_any_lives() {
            args.iter().for_each(|t| self.show_exists(*t));
        }
        let (mut map, mut rest) = (Map::default(), vec![]);
        let n = p.parts().len();
        let l = self.opened_as_names(&p.parts().into_iter().chain(f.only_where_outlives.iter().flat_map(|w| [w.0, w.1])).collect::<Vec<_>>());
        l.iter().zip(args).for_each(|(w, a)| self.bind(*w, *a, &mut map, &mut rest));
        let mut put = |s: &mut Self, t: Ty| t.fold(&mut |t| match *t {
            Kind::Param(i, _) if i >= FIRST_NAME_FOR_ANY_LIFE && i != u32::MAX => Some(*map.entry(t).or_insert_with(|| s.fresh())),
            _ => (!t.has(PARAM)).then_some(t),
        });
        let l: Vec<Ty> = l.iter().map(|t| put(self, *t)).collect();
        for (w, a) in rest {
            let w = put(self, w);
            let w = self.norm(w);
            self.relate(w, a, SAME);
        }
        pairs(&l[n..]).for_each(|(a, l)| self.must_outlive(a, l));
        p.with_parts(&l[..n])
    }
    fn opened_as_names(&self, l: &[Ty]) -> Vec<Ty> {
        l.iter().map(|t| t.with_lives_of_its_for(&mut |n| mk(Kind::Param(FIRST_NAME_FOR_ANY_LIFE + n as u32, kw::Under)))).collect()
    }
    pub fn prove(&mut self, p: Pred) {
        if !p.parts().iter().any(|t| lives_matter(self.names, *t)) {
            static SHOWN_FOR_ALL: MemoOfNow<Pred, bool> = MemoOfNow::new();
            if SHOWN_FOR_ALL.get(&p).is_some() {
                return;
            }
            SHOWN_FOR_ALL.put(p, true);
        }
        if !self.takes_a_step() {
            return;
        }
        self.depth += 1;
        let exist = parts_that_exist(self.names, p);
        self.for_all(&p.parts(), exist, |s, l| match p {
            Pred::Trait(t, _) => {
                let args = s.norm_all(l);
                s.has(t, list(&args));
            }
            Pred::Proj(t, n, ..) => {
                let (ty, args) = l.split_last().unwrap();
                let found = s.norm(mk(Kind::Proj(t, n, list(args))));
                let ty = s.norm(*ty);
                s.relate(found, ty, SAME);
            }
        });
        self.depth -= 1;
    }
    fn has(&mut self, t: u32, args: Tys) {
        let it = self.names.trait_(t);
        if let KnownTrait::Call(how) = it.is {
            if let Some((params, _)) = self.call(args[0], how != FnTrait::FnOnce) {
                return self.takes(args[1], &params);
            }
        }
        if let Some(p) = self.find_said(args, |p| if let Pred::Trait(u, w) = p { (*u == t).then_some(*w) } else { None }) {
            self.fit(p, args);
            if is_dyn(args[0]) {
                self.show_what_an_impl_would(t, args);
            }
            return;
        }
        match self.why(t, args) {
            Some(Why::ByImpl(i, made)) => drop(self.show_by_impl(i, made, t, args)),
            Some(Why::AllInItHasIt) => {
                let parts = match *args[0] {
                    Kind::Closure(c, with) => {
                        let c = closed(c);
                        put_all(&c.held, with, c.type_count)
                    }
                    Kind::Array(x, _) => vec![x],
                    _ => args[0].parts(),
                };
                parts.into_iter().for_each(|x| self.prove(Pred::Trait(t, list(&[x]))));
            }
            Some(Why::WhateverTheLives) => {}
            Some(Why::SaidInSignatureOrByType | Why::CanBeCalled) | None => self.impossible(format!("nothing here says why `{}` is `{}`", args[0].without_lives(), it.name)),
        }
    }
    fn show_what_an_impl_would(&mut self, t: u32, args: Tys) {
        let tr = self.names.trait_(t);
        let b = &tr.contract.bounds;
        if self.shown_by_impls.contains_key(&(t, args)) || !self.takes_a_step() {
            return;
        }
        if self.is_the_same_everywhere(args) {
            self.count_as_shown_if_the_rest_is(t, args, vec![]);
        }
        self.depth += 1;
        self.show(&tr.asked_of_all_that_have_it(), args);
        for a in tr.types.iter().filter(|a| a.own_lives == 0) {
            a.preds.iter().for_each(|p| self.prove(put_pred(*p, args, b.type_count)));
            let ty = self.norm(mk(Kind::Proj(t, a.name, args)));
            a.outlives.iter().for_each(|l| self.must_outlive(ty, l.put(args, b.type_count)));
        }
        self.depth -= 1;
    }
    fn count_as_shown_if_the_rest_is(&mut self, t: TraitId, args: Tys, of_impl: TypesAndLivesOfImpl) {
        self.shown_by_impls.insert((t, args), of_impl);
    }
    fn why(&self, t: u32, args: Tys) -> Option<Why> {
        (self.whys)(t, self.erased_all(args))
    }
    fn show_by_impl(&mut self, i: u32, made: Tys, t: u32, args: Tys) -> TypesAndLivesOfImpl {
        if let Some(all) = self.shown_by_impls.get(&(t, args)) {
            return all.clone();
        }
        let was = self.world;
        let far = self.is_the_same_everywhere(args);
        if far {
            self.world = OUTERMOST;
        }
        let it = self.names.imp(i);
        let b = &it.contract.bounds;
        let (_, with) = it.of.unwrap();
        let (mut map, mut rest) = (Map::default(), vec![]);
        with.iter().zip(args).for_each(|(w, a)| self.bind(*w, *a, &mut map, &mut rest));
        let mut all = vec![Ty::error(); b.type_count + b.lives.len()];
        for (p, a) in map {
            if let Kind::Param(i, _) = *p {
                all[if i >= FIRST_LIFE_PARAM { b.type_count + (i - FIRST_LIFE_PARAM) as usize } else { i as usize }] = a;
            }
        }
        for n in 0..all.len() {
            if all[n] == Ty::error() {
                all[n] = match made.get(n) {
                    Some(m) if n < b.type_count => self.fill(*m),
                    _ => self.fresh(),
                };
            }
        }
        if far {
            self.count_as_shown_if_the_rest_is(t, args, all.clone());
        }
        for (w, a) in rest {
            let w = self.norm(w.put(&all, b.type_count));
            self.relate(w, a, SAME);
        }
        if self.takes_a_step() {
            self.depth += 1;
            self.show(&it.contract, &all);
            self.depth -= 1;
        }
        self.world = was;
        all
    }
    fn is_the_same_everywhere(&self, l: &[Ty]) -> bool {
        l.iter().all(|t| self.lives_a_borrow_can_be_in(*t).iter().all(|n| self.rules.world_of(*n) == OUTERMOST))
    }
    // WHY: `SAME`, because what the call returns can say the types that it's called with, and not only something that fits.
    fn takes(&mut self, called_with: Ty, params: &[Ty]) {
        match *called_with {
            Kind::Tuple(l) if l.len() == params.len() => l.iter().zip(params).for_each(|(a, p)| self.relate(*a, *p, SAME)),
            _ => self.impossible("this isn't what it can be called with".into()),
        }
    }

    pub fn call(&mut self, t: Ty, more_than_once: bool) -> Option<(Vec<Ty>, Ty)> {
        let (params, ret) = match *t {
            Kind::In(_, r) if matches!(*r, Kind::Ref(..)) => return self.call(r.parts()[0], true),
            Kind::Adt(a, args) if a == self.names.boxed() => return self.call(args[0], more_than_once),
            Kind::Fn(..) => {
                let mut l = self.for_some(&t.parts(), usize::MAX);
                let ret = l.pop()?;
                (l, ret)
            }
            Kind::FnDef(f, args) => return Some(self.call_fn(f, args, None)),
            Kind::Closure(c, args) => {
                let c = closed(c);
                let f = c.found.get()?;
                if more_than_once && f.returns_borrow_of_itself {
                    self.impossible("this closure returns something borrowed from itself, or lends it for longer than one call, so it can only be called once".into());
                }
                let all = c.types_and_lives(args, |_| self.fresh());
                for (a, b) in &f.outlives {
                    self.must_outlive(a.put(&all, c.type_count), b.put(&all, c.type_count));
                }
                (put_all(&c.params, &all, c.type_count), f.ret.put(&all, c.type_count))
            }
            Kind::Param(..) | Kind::Proj(..) | Kind::Opaque(..) | Kind::In(..) => {
                let l = self.said_params_ret_and_outlives(t)?;
                let l = self.with_lives_for_any(&l, &mut |s| s.fresh());
                pairs(&l[2..]).for_each(|(a, l)| self.must_outlive(a, l));
                let Kind::Tuple(params) = *l[0] else { return None };
                (params.to_vec(), l[1])
            }
            _ => return None,
        };
        let params = self.norm_all(&params);
        let ret = self.norm(ret);
        params.iter().for_each(|t| self.show_exists(*t));
        self.show_exists(ret);
        Some((params, ret))
    }
    fn said_params_ret_and_outlives(&mut self, t: Ty) -> Option<Vec<Ty>> {
        let mut all = self.facts.clone();
        all.extend(self.said_by_type_itself(t));
        let plain = self.erased(t);
        let once = self.names.call_once();
        let (with, first) = all.iter().find_map(|f| match f.is {
            Pred::Trait(u, w) if matches!(self.names.trait_(u).is, KnownTrait::Call(_)) && self.erased(w[0]) == plain => Some((w, f)),
            _ => None,
        })?;
        let ret = all.iter().find_map(|f| match f.is {
            Pred::Proj(u, _, w, ret) if u == once && w[1] == with[1] && self.erased(w[0]) == plain => Some((ret, f)),
            _ => None,
        });
        let when = [Some(first), ret.map(|r| r.1)].into_iter().flatten().flat_map(|f| &f.only_where_outlives).flat_map(|w| [w.0, w.1]);
        Some([with[1], ret.map_or_else(|| mk(Kind::Proj(once, kw::Output, with)), |r| r.0)].into_iter().chain(when).collect())
    }
    pub fn call_fn(&mut self, f: u32, args: Tys, said: Option<&WrittenArgs>) -> (Vec<Ty>, Ty) {
        let it = self.names.func_or_constructor(f);
        let b = &it.contract.bounds;
        let (types, kept) = args.split_at(b.type_count);
        let mut all = types.to_vec();
        all.extend((0..b.lives.len()).map(|_| self.fresh()));
        if !kept.is_empty() {
            lives_not_told_by_params(it).zip(kept).for_each(|(n, l)| all[b.type_count + n] = *l);
        }
        self.has_to_be_as_written(&all, b.type_count, it.self_ty, said);
        // WHY: some of its types are only in its body.
        types.iter().for_each(|t| self.show_exists(*t));
        self.call_with(it, &all)
    }
    pub fn call_with(&mut self, it: &Func, all: &[Ty]) -> (Vec<Ty>, Ty) {
        let b = &it.contract.bounds;
        self.show(&it.contract, all);
        let params = put_all(it.params, all, b.type_count);
        (self.norm_all(&params), self.norm(it.ret.put(all, b.type_count)))
    }

    pub fn norm_all(&mut self, l: &[Ty]) -> Vec<Ty> {
        l.iter().map(|t| self.norm(*t)).collect()
    }
    pub fn norm(&mut self, t: Ty) -> Ty {
        if !t.has(PROJ) {
            return t;
        }
        match *t {
            Kind::Proj(tr, name, args) => {
                let args = self.norm_all(args);
                self.project(tr, name, list(&args))
            }
            Kind::Fn(..) | Kind::Dyn(_) => t.with_parts(&self.norm_inside_for(&t.parts())),
            _ => t.with_parts(&self.norm_all(&t.parts())),
        }
    }
    // WHY: what asks for something of a lifetime that can be any stays as it's written, or whoever puts one in couldn't see what to show.
    fn norm_inside_for(&mut self, l: &[Ty]) -> Vec<Ty> {
        if !l.iter().any(|t| t.has(FOR)) {
            return self.norm_all(l);
        }
        self.change_inside_for(l, |s, l| {
            s.worlds_with_types_as_written.push(s.world);
            let l = s.norm_all(l);
            s.worlds_with_types_as_written.pop();
            l
        })
    }
    fn change_inside_for(&mut self, l: &[Ty], f: impl FnOnce(&mut Self, &[Ty]) -> Vec<Ty>) -> Vec<Ty> {
        if !l.iter().any(|t| t.has(FOR)) {
            return f(self, l);
        }
        let mut any = vec![];
        let was = self.world;
        self.world = self.rules.new_world_in(was);
        let world = self.world;
        let l = self.with_lives_for_any(l, &mut |s| {
            any.push(s.rules.new_life(Is::Arbitrary, world));
            any[any.len() - 1]
        });
        let l = f(self, &l);
        self.world = was;
        let mut seen = vec![];
        let l: Vec<Ty> = l.iter().map(|t| t.fold_with_fors_around(0, &mut |t, depth| any.contains(&t).then(|| {
            let n = seen.iter().position(|s| *s == t).unwrap_or_else(|| {
                seen.push(t);
                seen.len() - 1
            });
            mk(Kind::At(Life::OfFor { fors_between: depth, nth: n as u16 }))
        }))).collect();
        if l.iter().any(|t| self.lives_a_borrow_can_be_in(*t).iter().any(|n| self.rules.world_of(*n) == world)) {
            self.impossible("it can't be seen here for which lifetimes this can be called".into());
        }
        l
    }
    fn stays_as_written(&self, t: Ty) -> bool {
        let any = |t: Ty| self.lives_a_borrow_can_be_in(t).iter().any(|n| self.rules.is(*n) == Is::Arbitrary && self.worlds_with_types_as_written.contains(&self.rules.world_of(*n)));
        !self.worlds_with_types_as_written.is_empty() && any(t) && self.needed_as_written(&[t], 0).into_iter().any(|(a, l)| !self.parts_that_last(a, false).is_empty() && (any(a) || any(l)))
    }
    pub fn erased(&self, t: Ty) -> Ty {
        if t.has(FOR) && t.has(PROJ) { self.plain_types(t.without_lives()) } else { t.without_lives() }
    }
    fn plain_types(&self, t: Ty) -> Ty {
        t.fold(&mut |t| match *t {
            Kind::Proj(tr, name, args) => {
                let args = list(&args.iter().map(|t| self.plain_types(*t)).collect::<Vec<_>>());
                let ty = if let Some(Why::ByImpl(i, made)) = (self.whys)(tr, args) {
                    self.names.imp(i).types.iter().find(|x| x.0 == name).map(|x| x.1.without_lives().subst(made))
                } else {
                    self.facts.iter().find_map(|f| match f.is {
                        Pred::Proj(u, n, w, ty) if u == tr && n == name && all_without_lives(w) == args => Some(ty.without_lives()),
                        _ => None,
                    })
                };
                let same = mk(Kind::Proj(tr, name, args));
                Some(match ty {
                    Some(ty) if ty != same => self.plain_types(ty),
                    _ => same,
                })
            }
            _ => (!t.has(PROJ)).then_some(t),
        })
    }
    fn erased_all(&self, l: Tys) -> Tys {
        if l.iter().any(|t| t.has(FOR) && t.has(PROJ)) { list(&l.iter().filter(|t| !t.is_life()).map(|t| self.erased(*t)).collect::<Vec<_>>()) } else { all_without_lives(l) }
    }
    fn project(&mut self, t: u32, name: Sym, args: Tys) -> Ty {
        let same = mk(Kind::Proj(t, name, args));
        if let Some(t) = self.worked_out.get(&same) {
            return *t;
        }
        if !self.takes_a_step() || self.stays_as_written(same) {
            return same;
        }
        let was = self.world;
        let far = self.is_the_same_everywhere(args);
        if far {
            self.world = OUTERMOST;
        }
        self.depth += 1;
        let ty = self.projected(t, name, args, same);
        self.depth -= 1;
        self.world = was;
        if far {
            self.worked_out.insert(same, ty);
        }
        ty
    }
    fn projected(&mut self, t: u32, name: Sym, args: Tys, same: Ty) -> Ty {
        let tr = self.names.trait_(t);
        let (types, lives) = (tr.contract.bounds.type_count, tr.contract.bounds.lives.len());
        let Some(own) = tr.types.iter().find(|a| a.name == name) else { return same };
        if let Some(p) = self.find_said(args, |p| if let Pred::Proj(u, n, w, _) = p { (*u == t && *n == name).then_some(*w) } else { None }) {
            let Pred::Proj(_, _, _, ty) = self.fit(p, args) else { return same };
            let is_said_to_be_itself = matches!(*ty, Kind::Proj(u, n, w) if u == t && n == name && self.erased_all(w) == self.erased_all(args));
            return if is_said_to_be_itself { ty } else { self.norm(ty) };
        }
        if let KnownTrait::Call(_) = tr.is {
            if !self.is_only_known_by_what_is_said(args[0]) {
                if let Some((params, ret)) = self.call(args[0], false) {
                    self.takes(args[1], &params);
                    return ret;
                }
            }
        }
        let (head, inner) = args.split_at((types + lives).min(args.len()));
        let head = list(head);
        if let Some(Why::ByImpl(i, made)) = self.why(t, head) {
            let it = self.names.imp(i);
            let mut all = self.show_by_impl(i, made, t, head);
            all.extend(inner);
            let ty = match (it.types.iter().find(|x| x.0 == name), own.default) {
                (Some((_, ty)), _) => ty.put(&all, it.contract.bounds.type_count),
                (None, Some(ty)) => ty.put(args, types),
                _ => return same,
            };
            return self.norm(ty);
        }
        self.prove(Pred::Trait(t, head));
        same
    }
    fn is_only_known_by_what_is_said(&self, t: Ty) -> bool {
        matches!(*t, Kind::Param(..) | Kind::Proj(..) | Kind::Opaque(..))
    }

    pub fn lend(&mut self, a: Ty, b: Ty, mutable: bool) {
        self.relate(a, b, variance_behind_pointers(mutable, a, b, LONGER_FITS));
    }
    pub fn unsize(&mut self, a: Ty, b: Ty, how: u8) {
        if a.is_life() || self.erased(a) == self.erased(b) {
            return self.relate(a, b, how);
        }
        match (*a, *b) {
            (Kind::In(l, x), Kind::In(m, y)) if matches!((*x, *y), (Kind::Ref(..), Kind::Ref(..)) | (Kind::Dyn(_), Kind::Dyn(_))) => {
                self.relate(l, m, LONGER_FITS);
                match (*x, *y) {
                    (Kind::Ref(_, x), Kind::Ref(mutable, y)) => self.unsize(x, y, if mutable { SAME } else { how }),
                    (Kind::Dyn(l), Kind::Dyn(k)) => self.for_all(&y.parts(), self.parts_of_dyn_that_exist(k), |s, to| {
                        let from = s.for_some(&x.parts(), l[0].args.len());
                        if l[0].of != k[0].of {
                            s.impossible("this can't be made into another `dyn`".into());
                        }
                        from.iter().zip(to).for_each(|(x, y)| s.relate(*x, *y, SAME));
                    }),
                    _ => unreachable!(),
                }
            }
            (Kind::In(_, x), Kind::Ptr(..)) if matches!(*x, Kind::Ref(..)) => self.unsize(x, b, how),
            (Kind::Ref(_, x) | Kind::Ptr(_, x), Kind::Ptr(m, y)) => self.unsize(x, y, if m { SAME } else { how }),
            (Kind::Array(x, _), Kind::Slice(y)) => self.relate(x, y, how),
            (_, Kind::In(l, d)) if matches!(*d, Kind::Dyn(_)) => {
                let Kind::Dyn(bounds) = *d else { return };
                // WHY: just a value of it, because all that its traits give is in the `dyn` too.
                self.value_must_outlive(a, l);
                bounds.iter().flat_map(|b| self.said_by_dyn(b, a)).collect::<Vec<_>>().into_iter().for_each(|p| self.prove(p));
            }
            (Kind::Adt(d, l), Kind::Adt(e, k)) if d == e && l.len() == k.len() => {
                for ((x, y), v) in l.iter().zip(k).zip(variance_of_params(self.names, d)) {
                    self.unsize(*x, *y, if how == SAME { SAME } else { (*v).max(LONGER_FITS) });
                }
            }
            _ => self.impossible(format!("a `{}` can't be made into a `{}`", a.without_lives(), b.without_lives())),
        }
    }
    pub fn cast(&mut self, a: Ty, b: Ty) {
        match (*a, *b) {
            (Kind::Never | Kind::Error, _) | (_, Kind::Error) => {}
            // WHY: what is behind a pointer is for `unsafe` to know, but not how long a `dyn` lasts, because that says what can be called.
            (Kind::Ptr(_, x), Kind::Ptr(_, y)) => self.cast_dyn(x, y),
            (Kind::Fn(..), Kind::Fn(..)) => self.relate(a, b, LONGER_FITS),
            _ if self.erased(a) == self.erased(b) => self.relate(a, b, LONGER_FITS),
            (Kind::In(_, r), Kind::Ptr(m, y)) => match *r {
                Kind::Ref(_, x) => match *x {
                    _ if self.erased(x) == self.erased(y) => self.lend(x, y, m),
                    Kind::Array(x, _) if self.erased(x) == self.erased(y) => self.lend(x, y, m),
                    _ => {}
                },
                _ => self.impossible("this isn't a pointer".into()),
            },
            (Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Adt(..) | Kind::Ptr(..) | Kind::Fn(..) | Kind::FnDef(..) | Kind::In(..), Kind::Int(_) | Kind::Float(_) | Kind::Char) => {}
            (Kind::Int(_) | Kind::Fn(..) | Kind::FnDef(..), Kind::Ptr(..)) => {}
            _ => self.impossible(format!("nobody knows how a `{}` becomes a `{}`", a.without_lives(), b.without_lives())),
        }
    }
    fn cast_dyn(&mut self, x: Ty, y: Ty) {
        match (*x, *y) {
            _ if self.erased(x) != self.erased(y) => {}
            (Kind::In(..), Kind::In(..)) if is_dyn(x) => self.relate(x, y, LONGER_FITS),
            (Kind::Adt(d, l), Kind::Adt(..)) => {
                let last = self.names.adt(d).contract.bounds.type_count.wrapping_sub(1);
                if let (Some(x), Kind::Adt(_, k)) = (l.get(last), *y) {
                    self.cast_dyn(*x, k[last]);
                }
            }
            _ => {}
        }
    }
    pub fn point(&mut self, t: Ty, to: Ty) {
        let Kind::Fn(_, l, _) = *to else { return self.impossible("this isn't a pointer to a function".into()) };
        self.for_all(&to.parts(), usize::MAX, |s, to| match s.call(t, true) {
            Some((params, ret)) => {
                to.iter().zip(params).for_each(|(a, p)| s.relate(*a, p, LONGER_FITS));
                s.relate(ret, to[l.len()], LONGER_FITS);
            }
            None => s.impossible("nothing says how this can be called".into()),
        });
    }
    pub fn with_new_lives(&mut self, t: Ty) -> Ty {
        let mut new: Map<Ty, Ty> = Map::default();
        let t = t.fold(&mut |t| if t.is_life() && !t.has(FOR) { Some(*new.entry(t).or_insert_with(|| self.fresh())) } else { (!t.has(LIFE)).then_some(t) });
        self.show_exists(t);
        t
    }
}
// WHY: these only guess. The rules have to hold for whatever they choose, so a bad choice can only refuse something.
impl Look<'_> {
    pub fn call_as(&mut self, t: Ty) -> Option<(Vec<Ty>, Ty)> {
        let (mut l, ret) = self.call_as_said(t)?;
        l.push(ret);
        let mut l = self.norm_inside_for(&l);
        let ret = l.pop()?;
        Some((l, ret))
    }
    fn call_as_said(&mut self, t: Ty) -> Option<(Vec<Ty>, Ty)> {
        let any = |n: usize| mk(Kind::At(Life::OfFor { fors_between: 0, nth: n as u16 }));
        match *t {
            Kind::In(_, r) if matches!(*r, Kind::Ref(..)) => self.call_as_said(r.parts()[0]),
            Kind::Adt(a, args) if a == self.names.boxed() => self.call_as_said(args[0]),
            Kind::Fn(_, l, r) => Some((l.to_vec(), r)),
            Kind::FnDef(f, args) => {
                let it = self.names.func_or_constructor(f);
                let b = &it.contract.bounds;
                let (types, kept) = args.split_at(b.type_count);
                let mut all = types.to_vec();
                all.extend((0..b.lives.len()).map(any));
                lives_not_told_by_params(it).zip(kept).for_each(|(n, l)| all[b.type_count + n] = *l);
                Some((put_deep(it.params, &all, b.type_count)?, put_deep(&[it.ret], &all, b.type_count)?[0]))
            }
            Kind::Closure(c, args) => {
                let c = closed(c);
                let f = c.found.get()?;
                let mut n = 0;
                let all = c.types_and_lives(args, |i| if f.is_tied_to_another(c, i) { self.fresh() } else {
                    n += 1;
                    any(n - 1)
                });
                Some((put_deep(&c.params, &all, c.type_count)?, put_deep(&[f.ret], &all, c.type_count)?[0]))
            }
            _ => {
                let l = self.said_params_ret_and_outlives(t)?;
                let Kind::Tuple(params) = *l[0] else { return None };
                Some((params.to_vec(), l[1]))
            }
        }
    }
    pub fn ties_params_to_each_other(&self, t: Ty) -> bool {
        let Kind::Closure(c, _) = *t else { return false };
        let c = closed(c);
        c.found.get().is_some_and(|f| f.outlives.iter().any(|e| c.is_of_signature(e.0) && c.is_of_signature(e.1) && !f.only_says_what_is_from_params(c, e)))
    }
    pub fn as_unsized(&mut self, a: Ty, b: Ty) -> Ty {
        if self.erased(a) == b {
            return a;
        }
        match (*a, *b) {
            (Kind::In(l, x), Kind::Ref(m, y)) => {
                let Kind::Ref(_, x) = *x else { return self.fill(b) };
                let x = self.as_unsized(x, y);
                mk(Kind::In(l, x.refer(m)))
            }
            (Kind::Adt(d, l), Kind::Adt(e, k)) if d == e => {
                let mut all: Vec<Ty> = l.iter().zip(k).map(|(x, y)| self.as_unsized(*x, *y)).collect();
                all.extend(&l[k.len()..]);
                mk(Kind::Adt(d, list(&all)))
            }
            (_, Kind::Dyn([one, more @ ..])) if matches!(self.names.trait_(one.of).is, KnownTrait::Call(_)) => {
                let Some((params, ret)) = self.call_as(a) else { return self.fill(b) };
                let of = DynBound { of: one.of, args: list(&[Ty::tuple(&params)]), binds: keep_all(one.binds.iter().map(|x| (x.0, ret)).collect()) };
                let l = self.fresh();
                mk(Kind::In(l, mk(Kind::Dyn(keep_all([&[of], more].concat())))))
            }
            _ => self.fill(b),
        }
    }
    pub fn types_for(&mut self, f: u32, types: Tys, given: &[Option<Ty>], said: Option<&WrittenArgs>) -> Vec<Ty> {
        let params = self.names.func_or_constructor(f).params;
        types.iter().enumerate().map(|(i, t)| {
            if let Some(s) = said.and_then(|s| s.types_or_error.get(i)).filter(|s| **s != Ty::error()) {
                return self.as_written(*s, *t);
            }
            let found = self.may_be_for_any_life(*t).then(|| params.iter().zip(given).find_map(|(p, a)| found_where_param_is(*p, (*a)?, i as u32))).flatten();
            match found.filter(|a| self.erased(*a) == *t && !a.has_life_of_outer_for()) {
                Some(a) => self.with_new_lives(a),
                None => self.guessed(*t),
            }
        }).collect()
    }
    pub fn guessed(&mut self, t: Ty) -> Ty {
        let mut said = vec![];
        if let Some(made) = self.made_in_the_end {
            made.walk(&mut |t| if matches!(*t, Kind::Fn(..)) && !t.has_life_of_outer_for() { said.push(t) });
        }
        let was = std::mem::replace(&mut self.callables_take_any_life, true);
        let new = self.filled(t, 0, &mut |s, _| s.fresh());
        self.callables_take_any_life = was;
        let new = new.fold(&mut |t| match *t {
            Kind::Fn(..) => said.iter().find(|s| self.erased(**s) == self.erased(t)).copied(),
            _ => (!t.has(LIFE)).then_some(t),
        });
        let new = self.with_new_lives(new);
        self.norm(new)
    }
    pub fn with_dyns_for_any_life_of(&mut self, t: Ty, said: Ty) -> Ty {
        if !said.has(FOR) {
            return t;
        }
        match (*t, *said) {
            (Kind::Dyn(_), Kind::Dyn(_)) => if self.erased(t) == self.erased(said) && !said.has_life_of_outer_for() && !has_life_that_is_not_for_any(said) { said } else { t },
            _ => {
                let (x, y) = (t.parts(), said.parts());
                if x.len() != y.len() || said.with_parts(&x) != t {
                    return t;
                }
                let l: Vec<Ty> = x.iter().zip(y).map(|(t, s)| self.with_dyns_for_any_life_of(*t, s)).collect();
                t.with_parts(&l)
            }
        }
    }
    pub fn may_be_for_any_life(&self, t: Ty) -> bool {
        match *t {
            Kind::Fn(..) | Kind::Closure(..) => true,
            Kind::Dyn(b) => b.iter().any(|b| {
                let tr = self.names.trait_(b.of);
                matches!(tr.is, KnownTrait::Call(_)) || !tr.contract.bounds.lives.is_empty() || b.args.iter().any(|t| !self.has_no_place_for_a_life(*t))
            }),
            _ => t.parts().iter().any(|t| self.may_be_for_any_life(*t)),
        }
    }
}
impl Look<'_> {
    pub fn all_wrong(&mut self) -> Vec<Wrong> {
        self.explain();
        let mut rules = std::mem::replace(&mut self.rules, Rules::new());
        let wrong = rules.all_wrong(&mut |r, t, with_assocs| {
            std::mem::swap(r, &mut self.rules);
            let n = self.number(t, with_assocs);
            self.explain();
            std::mem::swap(r, &mut self.rules);
            n
        });
        self.rules = rules;
        wrong
    }
    pub fn print(&self, wrong: &[Wrong]) {
        if wrong.is_empty() && self.rules.impossible.is_empty() {
            return;
        }
        for w in wrong {
            eprintln!("{}: {} doesn't last as long as {}", w.at, self.rules.ty(w.what), self.rules.ty(w.should_outlive));
        }
        self.rules.impossible.iter().for_each(|n| eprintln!("{}: {}", n.0, n.1));
        self.facts.iter().for_each(|f| eprintln!("  known: {:?}, when {:?}", f.is, f.only_where_outlives));
        self.rules.print();
    }
}
const FIRST_NAME_FOR_ANY_LIFE: u32 = 1 << 24;
fn super_of(p: Pred, args: Tys, tr: &Trait) -> Option<Pred> {
    if args.iter().any(|a| a.has_life_of_outer_for()) {
        return Some(p.with_parts(&put_deep(&p.parts(), args, tr.contract.bounds.type_count)?));
    }
    Some(put_pred(p, args, tr.contract.bounds.type_count))
}
fn put_deep(l: &[Ty], args: &[Ty], n: usize) -> Option<Vec<Ty>> {
    let mut none_from_further_out = true;
    let l = l.iter().map(|t| t.fold_with_fors_around(0, &mut |t, depth| match *t {
        Kind::Param(i, _) if i != u32::MAX => {
            let a = args.get(if i >= FIRST_LIFE_PARAM { n + (i - FIRST_LIFE_PARAM) as usize } else { i as usize }).copied()?;
            none_from_further_out &= depth == 0 || !a.has_life_of_outer_for();
            Some(a)
        }
        _ => (!t.has(PARAM)).then_some(t),
    })).collect();
    none_from_further_out.then_some(l)
}
pub fn found_where_param_is(p: Ty, a: Ty, i: u32) -> Option<Ty> {
    if matches!(*p, Kind::Param(n, _) if n == i) {
        return Some(a);
    }
    let (x, y) = (p.parts(), a.parts());
    if x.len() != y.len() {
        return None;
    }
    x.into_iter().zip(y).find_map(|(p, a)| found_where_param_is(p, a, i))
}
fn is_in(l: Ty, all: &[Ty]) -> bool {
    let mut found = false;
    all.iter().for_each(|t| t.walk(&mut |t| found |= t == l));
    found
}
pub fn lives_not_told_by_params(f: &'static Func) -> impl Iterator<Item = usize> {
    let mut all = vec![];
    f.ret.each_life_not_determined_by(f.params, &mut |l| if let Kind::Param(i, _) = *l { all.push((i - FIRST_LIFE_PARAM) as usize) });
    (0..f.contract.bounds.lives.len()).filter(move |n| all.contains(n))
}
fn own_lives(names: &dyn Names, t: Ty) -> usize {
    match *t {
        Kind::Adt(a, _) => names.adt(a).contract.bounds.lives.len(),
        Kind::Closure(c, _) => {
            let c = closed(c);
            c.held_lives + c.found.get().map_or(0, |f| f.same_for_each_call.len())
        }
        Kind::FnDef(f, _) => lives_not_told_by_params(names.func_or_constructor(f)).count(),
        Kind::Proj(tr, n, _) => {
            let tr = names.trait_(tr);
            tr.contract.bounds.lives.len() + tr.types.iter().find(|a| a.name == n).map_or(0, |a| a.own_lives)
        }
        Kind::Opaque(f, n, _) => names.func_or_constructor(f).impl_traits[n as usize].may_hold.len(),
        _ => 0,
    }
}
fn has_life_that_is_not_for_any(t: Ty) -> bool {
    let mut own = false;
    t.walk(&mut |t| own |= t.is_life() && !t.has(FOR));
    own
}
pub fn told(from: &mut Vec<Ty>, mut said: Vec<(&[Ty], Ty)>) -> Vec<Ty> {
    let mut out = vec![];
    while let Some(i) = said.iter().position(|(w, _)| w.iter().all(|t| is_told(*t, from))) {
        let t = said.remove(i).1;
        tells(t, from);
        out.push(t);
    }
    out
}
pub fn tells(t: Ty, told: &mut Vec<Ty>) {
    match *t {
        // WHY: others can have the same type of a trait.
        Kind::Proj(..) => {}
        _ if t.is_life() || matches!(*t, Kind::Param(..)) => told.push(t),
        _ => t.parts().iter().for_each(|t| tells(*t, told)),
    }
}
pub fn is_told(t: Ty, told: &[Ty]) -> bool {
    told.contains(&t) || match *t {
        Kind::Param(..) => false,
        _ if t.is_life() => t.has(FOR) || *t == Kind::At(Life::Static),
        _ => t.parts().iter().all(|t| is_told(*t, told)),
    }
}
