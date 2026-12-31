//! Types that aren't known yet, and which traits a type has.
pub use crate::{mir::FnTrait, ty::{as_ctor, ctor}};
use crate::{defs::*, ty::*, util::*};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Var {
    Any,
    Int,
    Float,
    Is(Ty),
}

/// How a type comes to have a trait.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum From {
    Impl(u32, Tys),
    /// It's assumed here.
    Given(Pred),
    /// The compiler knows how.
    Known,
    /// For a closure or function: what it's called with, and what it returns.
    Call(Ty, Ty),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Has {
    Yes(From),
    No,
    Maybe,
}

/// What is known of a closure from the outside.
pub struct Closure {
    pub at: Span,
    /// The body that it's in, and the how manieth it is there. With a macro, many can be at the same place.
    pub of: Option<(frde_lives::Whole, u32)>,
    pub sig: OnceLock<(Tys, Ty)>,
    pub kind: OnceLock<FnTrait>,
    /// The types of what it holds.
    pub holds: OnceLock<Vec<Ty>>,
}
impl Closure {
    pub fn new(at: Span, of: Option<(frde_lives::Whole, u32)>) -> Closure {
        Closure { at, of, sig: OnceLock::new(), kind: OnceLock::new(), holds: OnceLock::new() }
    }
}
pub static CLOSURES: Table<Closure> = Table::new();
thread_local! {
    /// Those of the body that is worked on here. Another thread can be at the same one, or be done with it. What is still open
    /// here mustn't be known too early, or something else could come out.
    pub static OPEN: std::cell::RefCell<Map<u32, &'static Closure>> = std::cell::RefCell::default();
}
pub fn closure(c: u32) -> &'static Closure {
    OPEN.with_borrow(|l| l.get(&c).copied()).unwrap_or_else(|| CLOSURES.get(c))
}

#[derive(Clone)]
pub struct Pending {
    pub pred: Pred,
    pub at: Span,
    pub depth: u32,
    /// What needs it.
    pub from: u32,
}

#[derive(Default)]
pub struct Infer {
    pub vars: Vec<Var>,
    trail: Vec<(u32, Var)>,
    /// How many attempts we're inside of.
    trying: u32,
    pub env: Vec<Pred>,
    /// Which of the parameters can be a type without a size that is known.
    pub free: Vec<bool>,
    pub pending: Vec<Pending>,
    /// The signatures of the closures in this function, while they aren't known yet.
    pub closures: Vec<(u32, Tys, Ty)>,
    /// What a closure has to be able to do.
    pub needs: Vec<(u32, FnTrait, Span)>,
    pub depth: u32,
    /// What `auto` found for the question that is being answered.
    autos: Map<(u32, Ty), Has>,
    /// The questions that are being answered, of those with something unknown in them.
    asking: Vec<(u32, Tys)>,
    /// The impls that were found. Each thing around an iterator asks more than once about all that is in it, so without this
    /// a longer chain takes twice as long for each. Nobody may look at it again, so it's remembered with whether it
    /// is a guess.
    found: Map<(u32, Tys), (u32, bool)>,
    /// Whether what was answered last with yes is only a guess: it has an impl, but nobody knows yet whether all is so that this
    /// asks for. That's enough to go on with, but not to copy or send something.
    pub guess: bool,
    /// Whether what was found since this was last set to false rests on taking a type to have what is still being looked at.
    /// That is no guess, so nobody could tell later. A guess can be remembered: nobody takes it for more, and each thing
    /// that it asks for is written down and looked at by itself.
    unsure: bool,
    /// What was needed and is so, and the types of traits that were worked out. All that those need was written down too, so
    /// this is undone with it.
    done: Map<(u32, Option<Sym>, Tys), (Ty, u32)>,
    kept: Vec<(u32, Option<Sym>, Tys)>,
    /// Which of those each of them needs, by number, and the one that is looked at now. Nothing is so only because of itself.
    needs_too: Vec<Vec<u32>>,
    led: Vec<u32>,
    on: u32,
    /// Look behind `impl Trait`, which only code that is made for a machine may do.
    pub reveal: bool,
}

const DEEPEST: u32 = 64;
/// So many types in one that isn't known to end, because each has another one in it.
const MOST_IN_ONE: usize = 20_000;
/// Whether a type is made of at most so many.
fn fits_in(t: Ty, most: &mut u32) -> bool {
    *most = most.saturating_sub(1);
    *most > 0 && t.parts().iter().all(|t| fits_in(*t, most))
}

impl Infer {
    pub fn new(env: Vec<Pred>) -> Infer {
        let mut me = Infer::default();
        for p in env {
            me.assume(p);
        }
        me
    }
    /// Types of traits in what is given can say more themselves.
    pub fn take_apart(&mut self) {
        for i in 0..self.env.len() {
            let p = self.env[i];
            let q = self.normal_pred(p, Span(0));
            if p != q {
                // Both would be two answers to the same question.
                self.env[i] = q;
            }
        }
    }
    /// Whether it's known how much room a value of this type takes.
    pub fn is_sized(&self, t: Ty) -> bool {
        let t = self.look(t);
        match *t {
            Kind::Str | Kind::Slice(_) | Kind::Dyn(_) => false,
            Kind::Param(i, _) => {
                let small = |p: &Pred| matches!(p, Pred::Trait(u, a) if a[0] == t && !trait_(*u).generics.unsized_[0]);
                !self.free.get(i as usize).is_some_and(|f| *f) || self.env.iter().any(small)
            }
            Kind::Proj(t, n, _) => !trait_(t).types.iter().any(|x| x.name == n && x.ast.bounds.iter().any(|b| b.has_question_mark)),
            Kind::Adt(a, args) if adt(a).shape == Shape::Struct && adt(a).lang.is_none_or(|l| l.str() != "phantom") => match adt(a).variants[0].fields.last().map(|_| field_types(a)[0].last().unwrap()) {
                None => true,
                Some(t) => match **t {
                    // Most are something that is known right away.
                    Kind::Param(i, _) => self.is_sized(args[i as usize]),
                    Kind::Adt(b, _) if b == a => true,
                    Kind::Adt(..) | Kind::Str | Kind::Slice(_) | Kind::Dyn(_) => self.is_sized(t.subst(args)),
                    _ => true,
                },
            },
            _ => true,
        }
    }
    /// Take something as given, with what follows from it.
    fn assume(&mut self, p: Pred) {
        if self.env.contains(&p) {
            return;
        }
        self.env.push(p);
        self.forget();
        if let Pred::Trait(t, args) = p {
            for s in supers(t) {
                self.assume(s.subst(args));
            }
        }
    }
    pub fn var(&mut self, v: Var) -> Ty {
        self.vars.push(v);
        mk(Kind::Infer(self.vars.len() as u32 - 1))
    }
    pub fn fresh(&mut self) -> Ty {
        self.var(Var::Any)
    }
    pub fn fresh_args(&mut self, n: usize) -> Vec<Ty> {
        (0..n).map(|_| self.fresh()).collect()
    }
    /// What is known of the outside of a type.
    #[inline]
    pub fn look(&self, mut t: Ty) -> Ty {
        loop {
            match *t {
                Kind::Infer(n) => match self.vars[n as usize] {
                    Var::Is(u) => t = u,
                    _ => return t,
                },
                Kind::Opaque(f, n, args) if self.reveal => match crate::mono::behind(f, n) {
                    Some(u) => t = u.subst(args),
                    None => return t,
                },
                _ => return t,
            }
        }
    }
    pub fn full(&self, t: Ty) -> Ty {
        if !t.has(INFER) {
            return t;
        }
        t.fold(&mut |t| match *t {
            Kind::Infer(_) => {
                let u = self.look(t);
                Some(if matches!(*u, Kind::Infer(_)) { u } else { self.full(u) })
            }
            _ => (!t.has(INFER)).then_some(t),
        })
    }
    pub fn full_all(&self, l: Tys) -> Tys {
        if l.iter().any(|t| t.has(INFER)) { list(&l.iter().map(|t| self.full(*t)).collect::<Vec<_>>()) } else { l }
    }
    pub fn var_of(&self, t: Ty) -> Option<Var> {
        match *self.look(t) {
            Kind::Infer(n) => Some(self.vars[n as usize]),
            _ => None,
        }
    }
    /// Nothing at all is known of it.
    pub fn unknown(&self, t: Ty) -> bool {
        self.var_of(t) == Some(Var::Any)
    }
    fn set(&mut self, n: u32, v: Var) {
        if self.trying > 0 {
            self.trail.push((n, self.vars[n as usize]));
        }
        self.vars[n as usize] = v;
    }
    /// Do something, and undo what it found out about types.
    pub fn attempt<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let (at, n, p, c, k) = (self.trail.len(), self.vars.len(), self.pending.len(), self.needs.len(), (self.kept.len(), self.led.len()));
        self.trying += 1;
        let r = f(self);
        self.trying -= 1;
        self.undo(at, n, p, c, k);
        r
    }
    /// The same, with all that can be worked out by now of what is still needed. An answer that nobody looks at again needs that.
    pub fn settled<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let needed = self.pending.clone();
        let r = self.attempt(|s| {
            s.settle();
            f(s)
        });
        self.pending = needed;
        r
    }
    fn undo(&mut self, at: usize, n: usize, p: usize, c: usize, k: (usize, usize)) {
        for q in self.kept.split_off(k.0) {
            self.done.remove(&q);
        }
        for n in self.led.split_off(k.1).into_iter().rev() {
            self.needs_too[n as usize].pop();
        }
        for (i, v) in self.trail.split_off(at).into_iter().rev() {
            self.vars[i as usize] = v;
        }
        self.vars.truncate(n);
        self.pending.truncate(p);
        self.needs.truncate(c);
    }
    /// Do something, and undo it only if it fails.
    pub fn commit<R>(&mut self, f: impl FnOnce(&mut Self) -> Option<R>) -> Option<R> {
        let (at, n, p, c, k) = (self.trail.len(), self.vars.len(), self.pending.len(), self.needs.len(), (self.kept.len(), self.led.len()));
        self.trying += 1;
        let r = f(self);
        self.trying -= 1;
        if r.is_none() {
            self.undo(at, n, p, c, k);
        } else if self.trying == 0 {
            self.kept.clear();
            self.led.clear();
            self.trail.clear();
        }
        r
    }

    fn inside(&self, n: u32, t: Ty) -> bool {
        let mut found = false;
        if t.has(INFER) {
            self.full(t).walk(&mut |t| found |= *t == Kind::Infer(n));
        }
        found
    }
    pub fn unify(&mut self, a: Ty, b: Ty) -> bool {
        let (a, b) = (self.look(a), self.look(b));
        if a == b {
            return true;
        }
        match (*a, *b) {
            (Kind::Infer(n), Kind::Infer(m)) => {
                let (va, vb) = (self.vars[n as usize], self.vars[m as usize]);
                match (va, vb) {
                    (Var::Any, _) => self.set(n, Var::Is(b)),
                    (_, Var::Any) => self.set(m, Var::Is(a)),
                    _ if va == vb => self.set(n, Var::Is(b)),
                    _ => return false,
                }
                true
            }
            (Kind::Infer(n), _) => self.bind(n, b),
            (_, Kind::Infer(n)) => self.bind(n, a),
            (Kind::Error, _) | (_, Kind::Error) => true,
            (Kind::Ref(m, a), Kind::Ref(n, b)) | (Kind::Ptr(m, a), Kind::Ptr(n, b)) => m == n && self.unify(a, b),
            (Kind::Slice(a), Kind::Slice(b)) => self.unify(a, b),
            (Kind::Array(a, n), Kind::Array(b, m)) => self.unify(a, b) && self.unify(n, m),
            (Kind::Tuple(a), Kind::Tuple(b)) => self.unify_all(a, b),
            (Kind::Adt(x, a), Kind::Adt(y, b)) | (Kind::FnDef(x, a), Kind::FnDef(y, b)) | (Kind::Closure(x, a), Kind::Closure(y, b)) => x == y && self.unify_all(a, b),
            (Kind::Proj(x, n, a), Kind::Proj(y, m, b)) => x == y && n == m && self.unify_all(a, b),
            (Kind::Opaque(x, n, a), Kind::Opaque(y, m, b)) => x == y && n == m && self.unify_all(a, b),
            (Kind::Fn(x, a, r), Kind::Fn(y, b, s)) => x == y && self.unify_all(a, b) && self.unify(r, s),
            (Kind::Dyn(a), Kind::Dyn(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.of == b.of && self.unify_all(a.args, b.args) && a.binds.len() == b.binds.len() && a.binds.iter().zip(b.binds).all(|(a, b)| a.0 == b.0 && self.unify(a.1, b.1)))
            }
            _ => false,
        }
    }
    pub fn unify_all(&mut self, a: Tys, b: Tys) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| self.unify(*a, *b))
    }
    fn bind(&mut self, n: u32, t: Ty) -> bool {
        let fits = match self.vars[n as usize] {
            Var::Any => !self.inside(n, t),
            Var::Int => matches!(*t, Kind::Int(_) | Kind::Error),
            Var::Float => matches!(*t, Kind::Float(_) | Kind::Error),
            Var::Is(_) => unreachable!(),
        };
        if fits {
            self.set(n, Var::Is(t));
        }
        fits
    }

    // ---- Traits ----

    pub fn need(&mut self, pred: Pred, at: Span) {
        let depth = self.depth;
        self.pending.push(Pending { pred, at, depth, from: self.on });
    }
    fn keep(&mut self, q: (u32, Option<Sym>, Tys), ty: Ty, n: u32) {
        if self.done.insert(q, (ty, n)).is_none() && self.trying > 0 {
            self.kept.push(q);
        }
    }
    /// Something new that is needed by what is looked at now, and which that was.
    fn begin(&mut self) -> (u32, u32) {
        if self.needs_too.is_empty() {
            self.needs_too.push(vec![]);
        }
        let n = self.needs_too.len() as u32;
        self.needs_too.push(vec![]);
        self.needs_too[self.on as usize].push(n);
        if self.trying > 0 {
            self.led.push(self.on);
        }
        (n, std::mem::replace(&mut self.on, n))
    }
    /// What is looked at now needs this one, that was asked for before.
    fn leads_to(&mut self, n: u32, pred: Pred, at: Span) {
        // Nothing needs what is written in a body.
        if self.on == 0 {
            return;
        }
        let mut all = vec![n];
        let mut i = 0;
        while i < all.len() {
            if all[i] == self.on {
                return self.pending.push(Pending { pred, at, depth: DEEPEST + 1, from: 0 });
            }
            for m in &self.needs_too[all[i] as usize] {
                if !all.contains(m) {
                    all.push(*m);
                }
            }
            i += 1;
        }
        self.needs_too[self.on as usize].push(n);
        if self.trying > 0 {
            self.led.push(self.on);
        }
    }
    fn unify_pred(&mut self, args: Tys, with: Tys) -> bool {
        self.unify_all(args, with)
    }

    /// What is known of a type because of what it is: what its trait or function says of it.
    fn said_of(&self, t: Ty) -> Vec<Pred> {
        match *t {
            Kind::Proj(tr, n, args) => type_bounds(tr, n).iter().map(|p| p.subst(args)).collect(),
            Kind::Opaque(f, n, args) => sig(f).returned_impl_traits[n as usize].iter().map(|p| p.subst(args)).collect(),
            Kind::Dyn(b) => {
                let mut out = vec![];
                for b in b {
                    let args = list(&[&[t], b.args].concat());
                    out.push(Pred::Trait(b.of, args));
                    for (n, ty) in b.binds {
                        if let Some((owner, args)) = owner_of_type(b.of, args, *n) {
                            out.push(Pred::Proj(owner, *n, args, *ty));
                        }
                    }
                }
                out
            }
            _ => vec![],
        }
    }
    fn with_supers(&self, all: Vec<Pred>) -> Vec<Pred> {
        let mut out = all;
        let mut i = 0;
        while i < out.len() {
            if let Pred::Trait(t, args) = out[i] {
                for s in supers(t) {
                    let s = s.subst(args);
                    if !out.contains(&s) {
                        out.push(s);
                    }
                }
            }
            i += 1;
        }
        out
    }

    /// The parameters, together, and the result of something that can be called.
    pub fn call_sig(&mut self, t: Ty) -> Option<(Tys, Ty)> {
        match *t {
            Kind::Fn(_, params, ret) => Some((params, ret)),
            Kind::FnDef(f, args) => {
                let (params, ret) = def_sig(f, args);
                let params: Vec<Ty> = params.iter().map(|t| self.normal(*t, Span(0))).collect();
                Some((list(&params), self.normal(ret, Span(0))))
            }
            Kind::Closure(c, args) => {
                if let Some((_, params, ret)) = self.closures.iter().find(|x| x.0 == c) {
                    return Some((params, *ret));
                }
                let (params, ret) = closure(c).sig.get()?;
                let params: Vec<Ty> = params.iter().map(|t| self.normal(t.subst(args), Span(0))).collect();
                Some((list(&params), self.normal(ret.subst(args), Span(0))))
            }
            Kind::Ref(_, f) => {
                let f = self.look(f);
                self.call_sig(f)
            }
            _ => None,
        }
    }

    /// Forget what was found out: something is known now that wasn't, such as what a closure holds.
    pub fn forget(&mut self) {
        self.found.clear();
        self.done.clear();
    }
    pub fn has(&mut self, t: u32, args: Tys) -> Has {
        if self.depth > DEEPEST {
            return Has::Maybe;
        }
        self.depth += 1;
        // The same question can come back while it's answered, and then it would have no end.
        // What is unknown can be made of something unknown again, so there it only has to look the same.
        let args = self.full_all(args);
        let open = args.iter().any(|a| a.has(INFER));
        let q = (t, if open { self.alike(args) } else { args });
        // A type that has itself in it can be sent if all else in it can, and `auto` sees to that.
        if (open || !is_marker(t)) && self.asking.contains(&q) {
            self.depth -= 1;
            return Has::Maybe;
        }
        if let Some((i, guess)) = self.found.get(&q) {
            self.guess = *guess;
            self.depth -= 1;
            return Has::Yes(From::Impl(*i, &[]));
        }
        self.asking.push(q);
        let was = std::mem::take(&mut self.unsure);
        let h = self.has_inner(t, args);
        self.asking.pop();
        self.guess &= matches!(h, Has::Yes(From::Impl(..)));
        if let (Has::Yes(From::Impl(i, _)), false) = (h, self.unsure) {
            self.found.insert(q, (i, self.guess));
        }
        self.unsure |= was;
        self.depth -= 1;
        h
    }
    /// The same for all that only differ in which unknown types are in them.
    fn alike(&self, l: Tys) -> Tys {
        let mut seen = vec![];
        list(&self.full_all(l).iter().map(|t| t.fold(&mut |t| match *t {
            Kind::Infer(n) => {
                let i = seen.iter().position(|s| *s == n).unwrap_or_else(|| {
                    seen.push(n);
                    seen.len() - 1
                });
                let kind = match self.vars[n as usize] { Var::Int => 1, Var::Float => 2, _ => 0 };
                Some(mk(Kind::Infer(i as u32 * 3 + kind)))
            }
            _ => (!t.has(INFER)).then_some(t),
        })).collect::<Vec<_>>())
    }
    /// The same, but a guess isn't a yes.
    pub fn proven(&mut self, t: u32, args: Tys) -> Has {
        match self.has(t, args) {
            Has::Yes(_) if self.guess => Has::Maybe,
            h => h,
        }
    }
    fn has_inner(&mut self, t: u32, args: Tys) -> Has {
        self.guess = false;
        let me = self.look(args[0]);
        if me.has(ERROR) {
            return Has::Yes(From::Known);
        }
        // What is given comes first.
        let mut fits: Vec<Pred> = vec![];
        for i in 0..self.env.len() {
            if let p @ Pred::Trait(u, with) = self.env[i] {
                if u == t && self.attempt(|s| s.unify_pred(args, with)) {
                    if self.full_all(args) == with {
                        return Has::Yes(From::Given(p));
                    }
                    fits.push(p);
                }
            }
        }
        if fits.is_empty() && matches!(*me, Kind::Proj(..) | Kind::Opaque(..) | Kind::Dyn(_)) {
            let me = self.full(me);
            for p in self.with_supers(self.said_of(me)) {
                if let Pred::Trait(u, with) = p {
                    if u == t && !fits.contains(&p) && self.attempt(|s| s.unify_pred(args, with)) {
                        fits.push(p);
                    }
                }
            }
        }
        if fits.len() == 1 && !self.unknown(me) {
            return Has::Yes(From::Given(fits[0]));
        }
        if fits.len() > 1 {
            return Has::Maybe;
        }
        let lang = trait_(t).lang.map_or("", |l| l.str());
        if self.unknown(me) {
            return Has::Maybe;
        }
        match lang {
            "copy" | "clone" => match *me {
                Kind::Tuple(l) => return self.all_have(t, l),
                Kind::Array(e, _) if lang == "copy" => return self.all_have(t, list(&[e])),
                Kind::Closure(c, a) => {
                    let Some(holds) = closure(c).holds.get() else { return Has::Maybe };
                    let holds: Vec<Ty> = holds.iter().map(|t| t.subst(a)).collect();
                    return self.all_have(t, list(&holds));
                }
                Kind::Fn(..) | Kind::FnDef(..) | Kind::Ptr(..) | Kind::Ref(false, _) | Kind::Never => return Has::Yes(From::Known),
                Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char => return Has::Yes(From::Known),
                Kind::Infer(_) => return Has::Yes(From::Known),
                Kind::Ref(true, _) | Kind::Str | Kind::Slice(_) | Kind::Dyn(_) => return Has::No,
                _ => {}
            },
            "send" | "sync" => {
                if int_or_float(self.var_of(me)) {
                    return Has::Yes(From::Known);
                }
                if impls_for(t, head_of(me)).next().is_none() {
                    return self.auto(t, me, lang == "sync");
                }
            }
            "unpin" => return Has::Yes(From::Known),
            "sized" => return if self.is_sized(me) { Has::Yes(From::Known) } else { Has::No },
            "fn" | "fn_mut" | "fn_once" => {
                if let Kind::Closure(c, _) = *me {
                    let want = match lang {
                        "fn" => FnTrait::Fn,
                        "fn_mut" => FnTrait::FnMut,
                        _ => FnTrait::FnOnce,
                    };
                    match closure(c).kind.get() {
                        Some(k) if *k > want => return Has::No,
                        Some(_) => {}
                        None => self.needs.push((c, want, Span(0))),
                    }
                }
                // What is lent can be called like what it leads to, if that can be called while it's lent.
                if let Kind::Ref(m, f) = *me {
                    let need = if !m { "fn" } else if lang == "fn" { return Has::No } else { "fn_mut" };
                    let need = lang_as_trait(need);
                    return match self.has(need, list(&[f, args[1]])) {
                        Has::Yes(From::Given(Pred::Trait(_, with))) => Has::Yes(From::Call(with[1], with[1])),
                        h => h,
                    };
                }
                if matches!(*me, Kind::FnDef(f, _) if risky_fn(f)) || matches!(*me, Kind::Fn(h, ..) if h.risky) {
                    return Has::No;
                }
                if let Some((params, ret)) = self.call_sig(me) {
                    let given = Ty::tuple(params);
                    if !self.attempt(|s| s.unify(args[1], given)) {
                        return Has::No;
                    }
                    return Has::Yes(From::Call(given, ret));
                }
            }
            _ => {}
        }
        let mut found: Option<(u32, Tys)> = None;
        let mut several = false;
        let mut maybe = false;
        let (known, needed) = (args.iter().all(|a| !self.full(*a).has(INFER)), self.pending.len());
        let int = matches!(self.var_of(me), Some(Var::Int));
        let float = matches!(self.var_of(me), Some(Var::Float));
        let mut one = |s: &mut Self, i: u32| -> bool {
            if impl_(i).ast.negative {
                return false;
            }
            let r = s.attempt(|s| {
                let made = list(&s.fresh_args(impl_(i).generics.names.len()));
                let (_, with) = impl_trait(i).unwrap();
                if !s.unify_impl(args, with, made) {
                    return None;
                }
                let looked: Vec<Ty> = made.iter().map(|t| s.look(*t)).collect();
                if !sizes_fit(&impl_(i).generics, &looked) {
                    return None;
                }
                let mut open: Vec<Pred> = impl_preds(i).iter().map(|p| p.subst(made)).collect();
                loop {
                    let mut left = vec![];
                    let mut asked = vec![];
                    for p in open {
                        // One at a time: what was found for one makes the next one easy.
                        let p = s.normal_pred(p, Span(0));
                        asked.push(s.full_pred(p));
                        match s.holds(p) {
                            Has::No => return None,
                            Has::Yes(_) if !s.guess => {}
                            _ => left.push(p),
                        }
                    }
                    if left.is_empty() || !known {
                        return Some(left.is_empty());
                    }
                    // What was asked has nothing unknown in it, so what is unknown now can follow from what else is needed.
                    if left.iter().any(|p| s.open(*p)) {
                        s.work_out(needed)?;
                    }
                    open = left.iter().map(|p| s.full_pred(*p)).collect();
                    if open.iter().all(|p| asked.contains(p)) {
                        return Some(false);
                    }
                }
            });
            if let Some(sure) = r {
                if found.is_some() {
                    several = true;
                } else {
                    found = Some((i, &[]));
                }
                maybe |= !sure;
            }
            several
        };
        if int || float {
            let kinds: Vec<Head> = if int { Int::ALL.iter().map(|i| Head::Int(*i)).collect() } else { vec![Head::Float(32), Head::Float(64)] };
            let mut seen = vec![];
            for h in kinds {
                for i in impls_for(t, h) {
                    if !seen.contains(&i) {
                        seen.push(i);
                        if one(self, i) {
                            return Has::Maybe;
                        }
                    }
                }
            }
        } else {
            for i in impls_for(t, head_of(me)) {
                if one(self, i) {
                    // Without anything unknown, the first is as good as any.
                    if args.iter().all(|a| !self.full(*a).has(INFER)) {
                        break;
                    }
                    return Has::Maybe;
                }
            }
        }
        match found {
            None => {
                let open = matches!(*me, Kind::Proj(..)) && me.has(INFER);
                if open { Has::Maybe } else { Has::No }
            }
            Some((i, _)) => {
                self.guess = maybe;
                Has::Yes(From::Impl(i, &[]))
            }
        }
    }
    /// Work out what was needed since then, if nothing of it is wrong.
    fn work_out(&mut self, from: usize) -> Option<()> {
        let new = self.pending.split_off(from);
        let around = std::mem::replace(&mut self.pending, new);
        let on = self.on;
        let wrong = self.settle();
        self.on = on;
        let new = std::mem::replace(&mut self.pending, around);
        self.pending.extend(new);
        wrong.is_empty().then_some(())
    }
    /// Whether something in it is unknown.
    fn open(&self, p: Pred) -> bool {
        let has = |a: &[Ty]| a.iter().any(|t| self.full(*t).has(INFER));
        match p {
            Pred::Trait(_, a) => has(a),
            Pred::Proj(_, _, a, ty) => has(a) || has(&[ty]),
        }
    }
    fn full_pred(&self, p: Pred) -> Pred {
        match p {
            Pred::Trait(t, a) => Pred::Trait(t, self.full_all(a)),
            Pred::Proj(t, n, a, ty) => Pred::Proj(t, n, self.full_all(a), self.full(ty)),
        }
    }
    /// The head of an impl can have types of traits in it, which have to be worked out first.
    fn unify_impl(&mut self, args: Tys, with: Tys, made: Tys) -> bool {
        args.iter().zip(with).all(|(a, w)| {
            let w = w.subst(made);
            let w = if w.has(PROJ) { self.normal(w, Span(0)) } else { w };
            self.unify(*a, w)
        })
    }
    fn all_have(&mut self, t: u32, l: Tys) -> Has {
        let mut out = Has::Yes(From::Known);
        for e in l {
            match self.proven(t, list(&[*e])) {
                Has::No => return Has::No,
                Has::Maybe => out = Has::Maybe,
                Has::Yes(_) => {}
            }
        }
        out
    }
    /// `Send` and `Sync`, which a type has if everything in it does. Types that have each other in them are looked at once:
    /// one that we're still busy with doesn't keep the others from having it.
    fn auto(&mut self, t: u32, me: Ty, sync: bool) -> Has {
        let me = self.full(me);
        if let Some(h) = self.autos.get(&(t, me)) {
            self.unsure = true;
            return *h;
        }
        let first = self.autos.is_empty();
        // One that has a larger one of itself in it never ends.
        if self.autos.len() > MOST_IN_ONE || !fits_in(me, &mut 10_000) {
            return Has::No;
        }
        self.autos.insert((t, me), Has::Yes(From::Known));
        // How deep they are in each other says nothing about whether this ends.
        let depth = std::mem::take(&mut self.depth);
        // How something inside has it isn't how this does.
        let h = match self.auto_inner(t, me, sync) { Has::Yes(_) => Has::Yes(From::Known), h => h };
        self.depth = depth;
        if !matches!(h, Has::Yes(_)) {
            // Others may have it only because we thought that this one does.
            self.autos.retain(|_, h| *h == Has::No);
            self.autos.insert((t, me), h);
        }
        if first {
            self.autos.clear();
        }
        h
    }
    fn auto_inner(&mut self, t: u32, me: Ty, sync: bool) -> Has {
        match *me {
            Kind::Ptr(..) => Has::No,
            Kind::Ref(m, inner) => {
                let need = if m && !sync { t_send() } else { t_sync() };
                self.proven(need, list(&[inner]))
            }
            Kind::Tuple(l) => self.all_have(t, l),
            Kind::Array(e, _) | Kind::Slice(e) => self.proven(t, list(&[e])),
            Kind::Adt(a, args) => {
                if adt(a).lang.is_some_and(|l| l.str() == "phantom") {
                    return self.all_have(t, args);
                }
                let needed = self.pending.len();
                let all: Vec<Ty> = field_types(a).iter().flatten().map(|f| self.normal(f.subst(args), Span(0))).collect();
                if self.pending.len() > needed && self.work_out(needed).is_none() {
                    return Has::No;
                }
                self.all_have(t, list(&all))
            }
            Kind::Closure(c, args) => match closure(c).holds.get() {
                Some(h) => {
                    let h: Vec<Ty> = h.iter().map(|t| t.subst(args)).collect();
                    self.all_have(t, list(&h))
                }
                None => Has::Maybe,
            },
            Kind::Dyn(_) | Kind::Param(..) | Kind::Proj(..) => Has::No,
            // What it really is counts, once that is known.
            Kind::Opaque(f, n, args) => match crate::mono::behind(f, n) {
                Some(u) => self.proven(t, list(&[u.subst(args)])),
                None => Has::Maybe,
            },
            Kind::Infer(_) => Has::Maybe,
            _ => Has::Yes(From::Known),
        }
    }
    pub fn holds(&mut self, p: Pred) -> Has {
        match self.normal_pred(p, Span(0)) {
            Pred::Trait(t, args) => {
                let h = self.has(t, args);
                let guess = self.guess;
                // To see whether the rest fits, take over what this one says.
                if let Has::Yes(f) = h {
                    if args.iter().any(|a| a.has(INFER)) && self.confirm(t, args, f, Span(0)).is_none() {
                        return Has::No;
                    }
                }
                self.guess = guess;
                h
            }
            Pred::Proj(t, n, args, ty) => match self.project(t, n, args, Span(0)) {
                Some(found) => {
                    let ty = self.normal(ty, Span(0));
                    self.guess = false;
                    if self.unify(found, ty) { Has::Yes(From::Known) } else { Has::No }
                }
                None => Has::Maybe,
            },
        }
    }
    /// Take over what follows from how a type has a trait.
    pub fn confirm(&mut self, t: u32, args: Tys, f: From, at: Span) -> Option<From> {
        match f {
            From::Impl(i, _) => {
                let made = list(&self.fresh_args(impl_(i).generics.names.len()));
                let (_, with) = impl_trait(i).unwrap();
                if !self.unify_impl(args, with, made) {
                    return None;
                }
                for p in impl_preds(i) {
                    self.need(p.subst(made), at);
                }
                Some(From::Impl(i, made))
            }
            From::Given(Pred::Trait(_, with)) => {
                let ok = self.unify_pred(args, with);
                ok.then_some(f)
            }
            From::Call(given, _) => self.unify(args[1], given).then_some(f),
            _ => {
                let _ = t;
                Some(f)
            }
        }
    }

    /// The type of this name that a trait has here. `None` if that isn't known yet.
    pub fn project(&mut self, t: u32, name: Sym, args: Tys, at: Span) -> Option<Ty> {
        if self.depth > DEEPEST {
            self.unsure = true;
            return None;
        }
        let q = (t, Some(name), self.full_all(args));
        if let Some((ty, n)) = self.done.get(&q).copied() {
            self.leads_to(n, Pred::Proj(t, name, args, ty), at);
            return Some(self.full(ty));
        }
        self.depth += 1;
        let (n, was) = self.begin();
        let unsure = std::mem::take(&mut self.unsure);
        let r = self.project_inner(t, name, args, at);
        self.on = was;
        self.depth -= 1;
        if let (Some(ty), false) = (r, self.unsure) {
            self.keep(q, ty, n);
        }
        self.unsure |= unsure;
        r
    }
    fn project_inner(&mut self, t: u32, name: Sym, args: Tys, at: Span) -> Option<Ty> {
        let me = self.look(args[0]);
        if me.has(ERROR) {
            return Some(Ty::error());
        }
        if self.unknown(me) {
            return None;
        }
        for i in 0..self.env.len() {
            if let Pred::Proj(u, n, with, ty) = self.env[i] {
                if u == t && n == name && self.commit(|s| s.unify_pred(args, with).then_some(())).is_some() {
                    let same = matches!(*ty, Kind::Proj(x, m, w) if x == t && m == name && w == with);
                    return Some(if same { ty } else { self.normal(ty, at) });
                }
            }
        }
        if matches!(*me, Kind::Proj(..) | Kind::Opaque(..) | Kind::Dyn(_)) {
            let me = self.full(me);
            for p in self.with_supers(self.said_of(me)) {
                if let Pred::Proj(u, n, with, ty) = p {
                    if u == t && n == name && self.commit(|s| s.unify_pred(args, with).then_some(())).is_some() {
                        return Some(self.normal(ty, at));
                    }
                }
            }
        }
        if t == t_fn_once() {
            if let Kind::Ref(_, f) = *me {
                return self.project(t, name, list(&[f, args[1]]), at);
            }
            if let Some((params, ret)) = self.call_sig(me) {
                let given = Ty::tuple(params);
                self.unify(args[1], given);
                return Some(ret);
            }
        }
        match self.has(t, args) {
            Has::Yes(From::Impl(i, _)) => {
                let made = list(&self.fresh_args(impl_(i).generics.names.len()));
                let (_, with) = impl_trait(i).unwrap();
                if !self.unify_impl(args, with, made) {
                    return None;
                }
                // They say more about the types in the impl.
                for p in impl_preds(i) {
                    if made.iter().any(|t| self.unknown(*t)) || matches!(p, Pred::Proj(..)) {
                        self.need(p.subst(made), at);
                    }
                }
                let ty = match impl_type(i, name) {
                    Some(t) => t.subst(made),
                    None => {
                        let d = trait_(t).types.iter().find(|x| x.name == name).and_then(|x| x.ast.ty);
                        match d {
                            Some(d) => Scope::of(trait_(t).module, &trait_(t).generics, Owner::Trait(t)).ty(d).subst(with).subst(made),
                            None => Ty::error(),
                        }
                    }
                };
                Some(self.normal(ty, at))
            }
            Has::Yes(_) => Some(mk(Kind::Proj(t, name, self.full_all(args)))),
            Has::No => {
                // It stays as it is. Whether the trait is there is checked elsewhere.
                let full = self.full_all(args);
                if full.iter().any(|t| t.has(INFER)) { None } else { Some(mk(Kind::Proj(t, name, full))) }
            }
            Has::Maybe => None,
        }
    }
    /// The type with all types of traits in it worked out, as far as they are known.
    pub fn normal(&mut self, t: Ty, at: Span) -> Ty {
        if !t.has(PROJ) {
            return t;
        }
        match *t {
            Kind::Proj(tr, name, args) => {
                let args: Vec<Ty> = args.iter().map(|a| self.normal(*a, at)).collect();
                let args = list(&args);
                match self.project(tr, name, args, at) {
                    Some(t) => t,
                    None => {
                        let v = self.fresh();
                        self.need(Pred::Proj(tr, name, args, v), at);
                        v
                    }
                }
            }
            _ => {
                let mut first = true;
                t.fold(&mut |t| {
                    if std::mem::take(&mut first) {
                        return None;
                    }
                    Some(self.normal(t, at))
                })
            }
        }
    }
    pub fn normal_pred(&mut self, p: Pred, at: Span) -> Pred {
        match p {
            Pred::Trait(t, a) => Pred::Trait(t, list(&a.iter().map(|t| self.normal(*t, at)).collect::<Vec<_>>())),
            Pred::Proj(t, n, a, ty) => Pred::Proj(t, n, list(&a.iter().map(|t| self.normal(*t, at)).collect::<Vec<_>>()), self.normal(ty, at)),
        }
    }

    /// Work on what is still needed, until nothing more comes of it. Returns what is wrong.
    pub fn settle(&mut self) -> Vec<(Pred, Span)> {
        let mut wrong = vec![];
        loop {
            let mut progress = false;
            let all = std::mem::take(&mut self.pending);
            for p in all {
                if p.depth > DEEPEST {
                    wrong.push((p.pred, p.at));
                    continue;
                }
                let was = std::mem::replace(&mut self.depth, p.depth + 1);
                self.on = p.from;
                match p.pred {
                    Pred::Trait(t, args) => {
                        let args = if args.iter().any(|a| a.has(PROJ)) { list(&args.iter().map(|t| self.normal(*t, p.at)).collect::<Vec<_>>()) } else { args };
                        let q = (t, None, self.full_all(args));
                        if let Some((_, n)) = self.done.get(&q).copied() {
                            self.leads_to(n, p.pred, p.at);
                            self.depth = was;
                            continue;
                        }
                        let unsure = std::mem::take(&mut self.unsure);
                        match self.has(t, args) {
                            Has::Yes(f) => {
                                progress = true;
                                let (n, _) = self.begin();
                                if self.confirm(t, args, f, p.at).is_none() {
                                    wrong.push((p.pred, p.at));
                                } else if !self.unsure {
                                    self.keep(q, args[0], n);
                                }
                            }
                            Has::No => wrong.push((p.pred, p.at)),
                            Has::Maybe => self.pending.push(Pending { pred: Pred::Trait(t, args), ..p }),
                        }
                        self.unsure |= unsure;
                    }
                    Pred::Proj(t, n, args, ty) => {
                        let args = if args.iter().any(|a| a.has(PROJ)) { list(&args.iter().map(|t| self.normal(*t, p.at)).collect::<Vec<_>>()) } else { args };
                        match self.project(t, n, args, p.at) {
                            Some(found) => {
                                progress = true;
                                let ty = self.normal(ty, p.at);
                                if !self.unify(found, ty) {
                                    wrong.push((Pred::Proj(t, n, args, ty), p.at));
                                }
                            }
                            None => self.pending.push(Pending { pred: Pred::Proj(t, n, args, ty), ..p }),
                        }
                    }
                }
                self.depth = was;
            }
            self.on = 0;
            if !progress {
                return wrong;
            }
        }
    }
}

/// Whether a function may only be called in `unsafe`.
pub fn risky_fn(f: u32) -> bool {
    as_ctor(f).is_none() && (func(f).ast.is_unsafe || func(f).foreign)
}
/// What a function takes and returns. Types of traits in it aren't worked out.
pub fn def_sig(f: u32, args: Tys) -> (Tys, Ty) {
    match as_ctor(f) {
        Some((a, v)) => {
            let fields: Vec<Ty> = field_types(a)[v as usize].iter().map(|t| t.subst(args)).collect();
            (list(&fields), mk(Kind::Adt(a, args)))
        }
        None => {
            let s = sig(f);
            (subst_all(s.params, args), s.ret.subst(args))
        }
    }
}

pub fn show_pred(p: &Pred) -> String {
    let with = |a: &[Ty]| if a.len() > 1 { format!("<{}>", a[1..].iter().map(|t| t.to_string()).collect::<Vec<_>>().join(", ")) } else { String::new() };
    match p {
        Pred::Trait(t, a) => format!("`{}` is not `{}{}`", a[0], trait_(*t).name.sym, with(a)),
        Pred::Proj(t, n, a, ty) => format!("`<{} as {}{}>::{n}` is not `{ty}`", a[0], trait_(*t).name.sym, with(a)),
    }
}
fn int_or_float(v: Option<Var>) -> bool {
    matches!(v, Some(Var::Int | Var::Float))
}
fn lang_as_trait(name: &str) -> u32 {
    if name == "fn" { t_fn() } else { t_fn_mut() }
}
