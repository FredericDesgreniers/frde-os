use frde_lives::Whole;
use crate::{
    ast::{self, BinOp, Expr, ExprKind, GArg, Lit, Name, PatKind, Stmt, L},
    defs::*,
    noted,
    infer::{as_ctor, ctor, needs_unsafe_to_be_called, show_pred, From, Has, Infer, Var, CLOSURES},
    lives, mac,
    mir::WrittenArgs,
    mono::with_unknowns_for_impl_traits,
    parse::Parser,
    tree::*,
    ty::*,
    util::*,
};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug)]
pub enum Want {
    Nothing,
    Is(Ty),
    // WHY: a value of another type can still become this one, so nobody may count on it.
    Like(Ty),
}
use Want::*;
impl Want {
    fn ty(self) -> Option<Ty> {
        match self {
            Nothing => None,
            Is(t) | Like(t) => Some(t),
        }
    }
    fn like(self) -> Want {
        self.ty().map_or(Nothing, Like)
    }
}

struct Label {
    name: Option<(Sym, u32)>,
    id: u32,
    ty: Option<Ty>,
    want: Want,
    broken: bool,
    is_loop: bool,
}

pub struct Check<'a> {
    nodes: &'a Nodes,
    pub cx: Infer,
    module: u32,
    generics: &'a Generics,
    owner: Owner,
    me: Option<Ty>,
    lives: &'static [Sym],
    locals: Vec<Local>,
    names: Vec<(Sym, u32, u32)>,
    labels: Vec<Label>,
    next_label: u32,
    closures: Vec<ClosureBody<'a>>,
    in_closure: u32,
    ret: Ty,
    is_never_reached: bool,
    args: Tys,
    casts: Vec<(Ty, Ty, Span)>,
    types_that_what_never_ends_may_have: Vec<Ty>,
    in_unsafe: bool,
    still_unknown: Vec<(Ty, Span)>,
    numbers_that_have_to_fit: Vec<(i128, Ty, Span)>,
    generics_that_need_sizes: Vec<(&'static Generics, Tys, Span)>,
    place_of_all_that_is_checked: Span,
    names_from_another_side_of_or: Vec<(Sym, u32, u32)>,
    given_once: Vec<(*const Expr, Sym)>,
    is_given_once: Option<(Sym, ClosureOr0)>,
}
type ClosureOr0 = u32;

fn names_life(t: Ty) -> bool {
    let mut named = false;
    t.walk(&mut |t| named |= t.is_life() && t != life_to_find());
    named
}
fn life_to_find() -> Ty {
    mk(Kind::At(Life::ToFind(0)))
}
fn said_as(me: Option<Ty>, types: &[Ty], lives: &[Ty]) -> Option<&'static WrittenArgs> {
    let named = me.iter().chain(types).chain(lives).any(|t| names_life(*t));
    named.then(|| keep(WrittenArgs { type_before_name: me, types_or_error: list(types), lives_or_to_find: list(lives) }))
}
fn written_args_of(t: Ty) -> Option<&'static WrittenArgs> {
    let Kind::Adt(a, l) = *t else { return None };
    let (types, lives) = l.split_at(adt(a).generics.names.len().min(l.len()));
    said_as(None, types, lives)
}
fn with_written_args<'a>(nodes: &'a Nodes, e: E<'a>, said: Option<&'static WrittenArgs>) -> E<'a> {
    let Some(s) = said else { return e };
    match (e.kind, *e.ty) {
        (EK::Fn(_), _) => ex(nodes, EK::Fn(said), e.ty, e.span),
        (EK::Const(c, args, _), _) => ex(nodes, EK::Const(c, args, said), e.ty, e.span),
        (EK::Adt(..) | EK::Call(..), Kind::Adt(a, _)) => {
            let (n, k) = (adt(a).generics.names.len(), lives::adt_lives(a));
            let types = (0..n).map(|i| s.types_or_error.get(i).copied().unwrap_or(Ty::error()));
            let all: Vec<Ty> = types.chain((0..k).map(|i| s.lives_or_to_find.get(i).copied().unwrap_or(life_to_find()))).collect();
            ex(nodes, EK::OfWrittenType(e, mk(Kind::Adt(a, list(&all)))), e.ty, e.span)
        }
        _ => e,
    }
}
fn ex<'a>(nodes: &'a Nodes, kind: EK<'a>, ty: Ty, span: Span) -> E<'a> {
    nodes.keep(Ex { kind, ty, span })
}

pub static HIDDEN: MemoOfNow<u32, &'static [Ty]> = MemoOfNow::new();

pub fn check_fn(f: u32, nodes: &Nodes) -> Option<Checked<'_>> {
    noted::while_checking(Whole::Fn(f), || check_fn_(f, nodes))
}
fn check_fn_(f: u32, nodes: &Nodes) -> Option<Checked<'_>> {
    let it = func(f);
    let s = sig(f);
    let body = it.ast.body?;
    let mut c = Check::new(nodes, it.module, &s.generics, it.owner, s.preds.clone(), &lives::sig(f).bounds.lives);
    let at = it.name.span;
    let (ret, hidden, preds_of_hidden) = with_unknowns_for_impl_traits(&mut c.cx, f);
    preds_of_hidden.into_iter().for_each(|p| c.cx.need(p, at));
    c.ret = c.cx.normal(ret, at);
    c.in_unsafe = it.ast.is_unsafe;
    c.place_of_all_that_is_checked = at;
    let mut params = vec![];
    for (p, t) in it.ast.params.iter().zip(s.params) {
        let t = c.cx.normal(*t, at);
        params.push(c.pattern(p.pat, t));
    }
    c.no_name_twice(0);
    let ret = c.ret;
    let body = c.coerce_to(body.expr().ok()?, ret);
    c.finish(at);
    if !hidden.is_empty() {
        if !failed() && hidden.iter().any(|t| c.cx.full(*t).has(INFER)) {
            error(at, "nothing says yet what type is behind the `impl Trait` that this returns");
        }
        HIDDEN.put(f, keep_all(hidden.iter().map(|t| c.cx.full(*t)).collect()));
    }
    Some(c.done(params, ret, body))
}
pub fn check_const(n: u32, nodes: &Nodes) -> Option<Checked<'_>> {
    noted::while_checking(Whole::ConstOrStatic(n), || check_const_(n, nodes))
}
fn check_const_(n: u32, nodes: &Nodes) -> Option<Checked<'_>> {
    let it = konst(n);
    let env = match it.owner {
        Owner::Impl(i) => impl_preds(i).clone(),
        Owner::Trait(t) => trait_preds(t).clone(),
        Owner::None => vec![],
    };
    let mut c = Check::new(nodes, it.module, &it.generics, it.owner, env, lives::owner_lives(it.owner));
    let ty = c.cx.normal(const_ty(n), it.name.span);
    c.ret = ty;
    let body = c.coerce_to(it.ast.value?.expr().ok()?, ty);
    c.finish(it.name.span);
    Some(c.done(vec![], ty, body))
}

impl<'a> Check<'a> {
    fn new(nodes: &'a Nodes, module: u32, generics: &'a Generics, owner: Owner, env: Vec<Pred>, lives: &'static [Sym]) -> Check<'a> {
        let mut cx = Infer::new(env);
        cx.may_be_unsized = generics.unsized_.clone();
        cx.work_out_types_of_traits_in_env();
        let me = Scope::of(module, generics, owner).me;
        Check {
            nodes, cx, module, generics, owner, me, lives,
            locals: vec![], names: vec![], labels: vec![], next_label: 0, closures: vec![], in_closure: 0,
            ret: Ty::unit(), is_never_reached: false, args: generics.identity(), casts: vec![], types_that_what_never_ends_may_have: vec![], in_unsafe: false, still_unknown: vec![], names_from_another_side_of_or: vec![], given_once: vec![], is_given_once: None, place_of_all_that_is_checked: Span(0), generics_that_need_sizes: vec![], numbers_that_have_to_fit: vec![],
        }
    }
    fn done(self, params: Vec<Pt<'a>>, ret: Ty, body: E<'a>) -> Checked<'a> {
        Checked { nodes: self.nodes, locals: self.locals, params, ret, body, closures: self.closures, still_unknown: self.still_unknown, cx: self.cx, generics: self.args, module: self.module }
    }
    fn settle(&mut self) {
        for (p, at) in self.cx.settle() {
            let at = if at.0 == 0 { self.place_of_all_that_is_checked } else { at };
            let p = match p {
                Pred::Trait(t, a) => Pred::Trait(t, self.cx.full_all(a)),
                Pred::Proj(t, n, a, ty) => Pred::Proj(t, n, self.cx.full_all(a), self.cx.full(ty)),
            };
            error(at, show_pred(&p));
        }
    }
    fn finish(&mut self, at: Span) {
        self.settle();
        for _ in 0..3 {
            for n in 0..self.cx.vars.len() {
                let t = mk(Kind::Infer(n as u32));
                match self.cx.vars[n] {
                    Var::Int => drop(self.cx.unify(t, Ty::int(Int::I32))),
                    Var::Float => drop(self.cx.unify(t, mk(Kind::Float(64)))),
                    _ => {}
                }
            }
            for t in std::mem::take(&mut self.types_that_what_never_ends_may_have) {
                if self.cx.unknown(t) {
                    self.cx.unify(t, Ty::never());
                }
            }
            self.settle();
        }
        for (from, to, span) in std::mem::take(&mut self.casts) {
            let (from, to) = (self.cx.full(from), self.cx.full(to));
            if !castable(from, to) {
                error(span, format!("`{from}` can't be made into `{to}` with `as`"));
            }
        }
        let _ = at;
        for (g, args, span) in std::mem::take(&mut self.generics_that_need_sizes) {
            for (t, free) in args.iter().zip(&g.unsized_) {
                if !free && !self.cx.is_sized(*t) {
                    error(span, format!("this doesn't work with a `{}`, because its size isn't known", self.cx.full(*t)));
                }
                if self.cx.full(*t).has(INFER) {
                    self.still_unknown.push((*t, span));
                }
            }
        }
        for (v, t, span) in std::mem::take(&mut self.numbers_that_have_to_fit) {
            if let Kind::Int(i) = *self.cx.look(t) {
                let (low, high) = i.range_within_i128();
                if i != Int::U128 && !(low..=high).contains(&v) {
                    let t = self.cx.full(t);
                    error(span, if v == -1 { format!("a `{t}` can't be negative") } else { format!("{v} doesn't fit in a `{t}`, which goes from {low} to {high}") });
                }
            }
        }
        for l in &self.locals {
            if !self.cx.is_sized(l.ty) {
                error(l.span, format!("a variable can't have the type `{}`, because its size isn't known: take a reference to it", self.cx.full(l.ty)));
            }
            if self.cx.full(l.ty).has(INFER) {
                self.still_unknown.push((l.ty, l.span));
            }
        }
        if !failed() {
            for p in &self.cx.pending {
                if let Pred::Trait(t, a) = p.pred {
                    let me = self.cx.full(a[0]);
                    // WHY: what a closure holds is only known once its body is built, so what has one in it is asked again there.
                    let mut waits = false;
                    me.walk(&mut |t| waits |= matches!(*t, Kind::Closure(..)));
                    if !waits && !is_marker(t) {
                        error(p.at, format!("more has to be known of `{me}` to see whether it is `{}`", trait_(t).name.sym));
                    }
                }
            }
        }
    }
    fn scope(&self) -> Scope<'a> {
        Scope::of(self.module, self.generics, self.owner)
    }
    fn with_the_lives_written<T>(&self, none: T, f: impl FnOnce(&Scope) -> T) -> T {
        if failed() {
            return none;
        }
        let l = Lives::new(self.lives, Unnamed::FoundOutLater);
        let hole = || Ty::error();
        let mut s = self.scope();
        s.lives = Some(&l);
        s.make_unknown = Some(&hole);
        if let Owner::Impl(i) = self.owner {
            s.me = Some(lives::impl_in(i).ty);
        }
        f(&s)
    }
    fn said_ty(&self, t: &ast::Ty) -> Ty {
        self.with_the_lives_written(Ty::error(), |s| s.ty(t))
    }
    fn written_if_it_names_a_life(&self, t: &ast::Ty) -> Option<Ty> {
        Some(self.said_ty(t)).filter(|t| names_life(*t))
    }
    fn said_args(&self, g: &Generics, me: Option<Ty>, mut types: Vec<Ty>, mut lives: Vec<Ty>, given: Option<&ast::GArgs>, at: Span) -> Option<&'static WrittenArgs> {
        let own = |i: usize| g.names.get(i).is_some_and(|n| !n.1);
        if let Some(given) = given {
            for t in given.args {
                types.push(match t {
                    GArg::Ty(t) if own(types.len()) => self.said_ty(t),
                    _ => Ty::error(),
                });
            }
            lives.extend(given.lives.iter().map(|n| self.with_the_lives_written(life_to_find(), |s| s.lives.unwrap().life(Some(*n), at))));
        }
        said_as(me, &types, &lives)
    }
    fn written_type(&mut self, t: &ast::Ty) -> Ty {
        let out = {
            let holes = std::cell::RefCell::new((self.cx.vars.len() as u32, 0u32));
            let fresh = || {
                let mut h = holes.borrow_mut();
                h.1 += 1;
                mk(Kind::Infer(h.0 + h.1 - 1))
            };
            let mut s = self.scope();
            s.make_unknown = Some(&fresh);
            let t = s.ty(t);
            let n = holes.borrow().1;
            (t, n)
        };
        self.cx.fresh_args(out.1 as usize);
        self.cx.normal(out.0, t.span)
    }
    fn written_args(&mut self, g: &Generics, me: Option<Ty>, given: Option<&ast::GArgs>, span: Span) -> Tys {
        if me.is_none() && says_nothing(given) {
            return list(&self.cx.fresh_args(g.names.len()));
        }
        let (args, n) = {
            let holes = std::cell::RefCell::new((self.cx.vars.len() as u32, 0u32));
            let fresh = || {
                let mut h = holes.borrow_mut();
                h.1 += 1;
                mk(Kind::Infer(h.0 + h.1 - 1))
            };
            let mut s = self.scope();
            s.make_unknown = Some(&fresh);
            let a = s.args(g, me, given, span);
            let n = holes.borrow().1;
            (a, n)
        };
        self.cx.fresh_args(n as usize);
        list(&args.iter().map(|t| self.cx.normal(*t, span)).collect::<Vec<_>>())
    }
    fn mismatch(&mut self, at: Span, found: Ty, wanted: Ty) {
        let (found, wanted) = (self.cx.full(found), self.cx.full(wanted));
        if !found.has(ERROR) && !wanted.has(ERROR) {
            error(at, format!("this is `{found}`, but `{wanted}` belongs here"));
        }
    }
    fn same(&mut self, at: Span, found: Ty, wanted: Ty) {
        if !self.cx.unify(found, wanted) {
            self.settle();
            if !self.cx.unify(found, wanted) {
                self.mismatch(at, found, wanted);
            }
        }
    }
    fn known(&mut self, t: Ty) -> Ty {
        let u = self.cx.look(t);
        if let Kind::Infer(_) = *u {
            self.settle();
            return self.cx.look(u);
        }
        u
    }

    fn coerce_to(&mut self, e: L<Expr>, ty: Ty) -> E<'a> {
        let x = self.expr(e, Is(ty));
        self.coerce(x, ty)
    }
    fn coerce(&mut self, x: E<'a>, to: Ty) -> E<'a> {
        match self.try_coerce(x, to) {
            Some(x) => x,
            None => {
                self.settle();
                self.try_coerce(x, to).unwrap_or_else(|| {
                    self.mismatch(x.span, x.ty, to);
                    ex(self.nodes, EK::Error, to, x.span)
                })
            }
        }
    }
    fn unsizes(&mut self, a: Ty, b: Ty, at: Span) -> Option<bool> {
        match (*self.cx.look(a), *self.cx.look(b)) {
            (Kind::Array(a, _), Kind::Slice(b)) => Some(self.cx.unify(a, b)),
            (Kind::Dyn(a), Kind::Dyn(b)) => {
                // WHY: `dyn A + Send` can become `dyn A`.
                let fewer = a.len() > b.len() && a[0].of == b[0].of && b.iter().all(|b| a.iter().any(|a| a.of == b.of));
                fewer.then(|| self.cx.unify_all(a[0].args, b[0].args) && a[0].binds.iter().zip(b[0].binds).all(|(a, b)| self.cx.unify(a.1, b.1)))
            }
            (Kind::Infer(_), Kind::Dyn(_)) if self.cx.unknown(a) => None,
            // WHY: a struct can only lose its size with its last field, as when `S<[u8; 4]>` becomes `S<[u8]>`.
            (Kind::Adt(d, x), Kind::Adt(e, y)) if d == e && x != y && adt(d).shape == Shape::Struct => {
                let mut k = None;
                field_types(d)[0].last()?.walk(&mut |t| if let Kind::Param(n, _) = *t { k = Some(n as usize) });
                let k = k?;
                let mut another_field_has_it = false;
                field_types(d)[0].split_last()?.1.iter().for_each(|t| t.walk(&mut |t| another_field_has_it |= matches!(*t, Kind::Param(n, _) if n as usize == k)));
                if another_field_has_it {
                    return None;
                }
                let to = self.cx.look(y[k]);
                if !matches!(*to, Kind::Slice(_) | Kind::Dyn(_)) || *self.cx.look(x[k]) == *to {
                    return None;
                }
                let ok = self.unsizes(x[k], to, at)?;
                Some(ok && (0..x.len()).all(|i| i == k || self.cx.unify(x[i], y[i])))
            }
            (_, Kind::Dyn(bounds)) => {
                for b in bounds {
                    let args = list(&[&[a], b.args].concat());
                    self.cx.need(Pred::Trait(b.of, args), at);
                    for (n, ty) in b.binds {
                        if let Some((owner, args)) = owner_of_type(b.of, args, *n) {
                            self.cx.need(Pred::Proj(owner, *n, args, *ty), at);
                        }
                    }
                }
                Some(true)
            }
            _ => None,
        }
    }
    fn try_coerce(&mut self, x: E<'a>, to: Ty) -> Option<E<'a>> {
        let (from, to) = (self.known(x.ty), self.known(to));
        let at = x.span;
        if from == to {
            // WHY: a `&mut` is lent on and not moved, so that it can be used again afterwards.
            if let Kind::Ref(true, t) = *from {
                return Some(ex(self.nodes, EK::Ref(true, ex(self.nodes, EK::Deref(x), t, at)), from, at));
            }
            return Some(x);
        }
        if from.is_never() {
            return Some(self.never_ends(x, to, at));
        }
        if self.cx.unknown(from) || self.cx.unknown(to) {
            return self.cx.unify(from, to).then_some(x);
        }
        match (*from, *to) {
            (Kind::Ref(m, a), Kind::Ref(n, b)) => {
                if n && !m {
                    return None;
                }
                let a = self.known(a);
                if let Some(ok) = self.unsizes(a, b, at) {
                    let x = if m { ex(self.nodes, EK::Ref(n, ex(self.nodes, EK::Deref(x), a, at)), a.refer(n), at) } else { x };
                    return ok.then(|| ex(self.nodes, EK::Unsize(x), to, at));
                }
                let direct = self.cx.try_and_undo_if_it_fails(|c| c.unify(a, b).then_some(())).is_some();
                if direct {
                    return Some(if m { ex(self.nodes, EK::Ref(n, ex(self.nodes, EK::Deref(x), a, at)), to, at) } else { x });
                }
                let mut place = ex(self.nodes, EK::Deref(x), a, at);
                for _ in 0..10 {
                    place = self.what_it_leads_to(place)?;
                    if self.cx.try_and_undo_if_it_fails(|c| c.unify(place.ty, b).then_some(())).is_some() {
                        let place = if n { self.reached_to_change_it(place) } else { place };
                        return Some(ex(self.nodes, EK::Ref(n, place), to, at));
                    }
                    if let (Kind::Array(..), Kind::Slice(_)) = (*self.cx.look(place.ty), *self.cx.look(b)) {
                        if self.unsizes(place.ty, b, at) == Some(true) {
                            let place = if n { self.reached_to_change_it(place) } else { place };
                            return Some(ex(self.nodes, EK::Unsize(ex(self.nodes, EK::Ref(n, place), place.ty.refer(n), at)), to, at));
                        }
                    }
                }
                None
            }
            (Kind::Ref(m, a), Kind::Ptr(n, b)) => {
                if n && !m {
                    return None;
                }
                if let Some(ok) = self.unsizes(a, b, at) {
                    let r = ex(self.nodes, EK::Unsize(x), b.refer(m), at);
                    return ok.then(|| ex(self.nodes, EK::RawRef(n, ex(self.nodes, EK::Deref(r), b, at)), to, at));
                }
                self.cx.unify(a, b).then(|| ex(self.nodes, EK::RawRef(n, ex(self.nodes, EK::Deref(x), a, at)), to, at))
            }
            (Kind::Ptr(m, a), Kind::Ptr(n, b)) if m && !n => self.cx.unify(a, b).then(|| ex(self.nodes, EK::RawRef(false, ex(self.nodes, EK::Deref(x), a, at)), to, at)),
            (Kind::Adt(d, a), Kind::Adt(e, b)) if d == e && !a.is_empty() && adt(d).lang.is_some_and(|l| matches!(l.str(), "box" | "rc" | "arc")) => {
                if let Some(ok) = self.unsizes(a[0], b[0], at) {
                    return ok.then(|| ex(self.nodes, EK::Unsize(x), to, at));
                }
                self.cx.unify(from, to).then_some(x)
            }
            (Kind::Fn(h, l, r), Kind::Fn(k, m, s)) if h.abi == k.abi && !h.risky && k.risky => (self.cx.unify_all(l, m) && self.cx.unify(r, s)).then(|| ex(self.nodes, EK::Cast(x), to, at)),
            (Kind::FnDef(..) | Kind::Closure(..), Kind::Fn(how, params, ret)) => {
                let abi = if let Kind::FnDef(f, _) = *from {
                    if needs_unsafe_to_be_called(f) && !how.risky {
                        return None;
                    }
                    if as_ctor(f).is_none() { func(f).abi } else { Abi::Own }
                } else {
                    Abi::Own
                };
                if abi != how.abi {
                    return None;
                }
                let (p, r) = self.cx.call_sig(from)?;
                (self.cx.unify_all(p, params) && self.cx.unify(r, ret)).then(|| ex(self.nodes, EK::AddressOfFn(x), to, at))
            }
            _ => self.cx.unify(from, to).then_some(x),
        }
    }
    fn into_one_type_for_branches(&mut self, into: &mut Option<Ty>, all: &mut [E<'a>], x: E<'a>) -> E<'a> {
        let Some(ty) = *into else {
            if self.cx.look(x.ty).is_never() {
                return x;
            }
            *into = Some(x.ty);
            return x;
        };
        if let Some(x) = self.cx_try(x, ty) {
            return x;
        }
        // WHY: each function has a type of its own, so branches with two of them become a pointer to a function.
        let (a, b) = (self.cx.look(ty), self.cx.look(x.ty));
        if let (Kind::FnDef(..) | Kind::Closure(..), Kind::FnDef(..) | Kind::Closure(..)) = (*a, *b) {
            if let Some((p, r)) = self.cx.call_sig(a) {
                let risky = |t: Ty| matches!(*t, Kind::FnDef(f, _) if needs_unsafe_to_be_called(f));
                let abi = if let Kind::FnDef(f, _) = *a { if as_ctor(f).is_none() { func(f).abi } else { Abi::Own } } else { Abi::Own };
                let ptr = mk(Kind::Fn(How { abi, risky: risky(a) || risky(b) }, p, r));
                for e in all.iter_mut() {
                    if !self.cx.look(e.ty).is_never() {
                        *e = self.coerce(e, ptr);
                    }
                }
                *into = Some(ptr);
                return self.coerce(x, ptr);
            }
        }
        let made: Option<Vec<E<'a>>> = all.iter().map(|e| self.try_coerce(e, b)).collect();
        if let (Some(made), false) = (made, all.is_empty()) {
            all.copy_from_slice(&made);
            *into = Some(b);
            return x;
        }
        self.mismatch(x.span, x.ty, ty);
        x
    }
    fn cx_try(&mut self, x: E<'a>, ty: Ty) -> Option<E<'a>> {
        self.try_coerce(x, ty).or_else(|| {
            self.settle();
            self.try_coerce(x, ty)
        })
    }
    fn never_ends(&mut self, x: E<'a>, ty: Ty, at: Span) -> E<'a> {
        if self.cx.unknown(ty) {
            self.types_that_what_never_ends_may_have.push(ty);
        }
        ex(self.nodes, EK::NeverEnds(x), ty, at)
    }
    fn give_type_to_branches_that_never_end(&mut self, ty: Option<Ty>, all: &mut [E<'a>]) -> Ty {
        let ty = ty.unwrap_or(Ty::never());
        for e in all {
            if self.cx.look(e.ty).is_never() && !ty.is_never() {
                *e = self.never_ends(e, ty, e.span);
            }
        }
        ty
    }

    fn what_it_leads_to(&mut self, x: E<'a>) -> Option<E<'a>> {
        let t = self.known(x.ty);
        match *t {
            Kind::Ref(_, u) => Some(ex(self.nodes, EK::Deref(x), u, x.span)),
            Kind::Adt(d, args) if d == a_box() => Some(ex(self.nodes, EK::Deref(x), args[0], x.span)),
            Kind::Adt(..) | Kind::Param(..) | Kind::Opaque(..) | Kind::Proj(..) => {
                let of = list(&[t]);
                if !matches!(self.cx.has(t_deref(), of), Has::Yes(_)) {
                    return None;
                }
                let to = self.cx.project(t_deref(), kw::Target, of, x.span)?;
                Some(ex(self.nodes, EK::DerefByTrait(false, x), to, x.span))
            }
            _ => None,
        }
    }
    fn reached_to_change_it(&mut self, x: E<'a>) -> E<'a> {
        let kind = match x.kind {
            EK::DerefByTrait(false, y) => {
                self.cx.need(Pred::Trait(t_deref_mut(), list(&[y.ty])), x.span);
                EK::DerefByTrait(true, self.reached_to_change_it(y))
            }
            EK::IndexByTrait(false, y, i) => {
                self.cx.need(Pred::Trait(t_index_mut(), list(&[y.ty, i.ty])), x.span);
                // WHY: this is how `index` sees an array as a slice, so it goes back to the array and makes the slice from that.
                if let EK::Deref(Ex { kind: EK::Unsize(Ex { kind: EK::Ref(false, a), .. }), span, .. }) = y.kind {
                    if *span == x.span {
                        let r = ex(self.nodes, EK::Ref(true, self.reached_to_change_it(a)), a.ty.refer(true), x.span);
                        let r = ex(self.nodes, EK::Unsize(r), y.ty.refer(true), x.span);
                        return ex(self.nodes, EK::IndexByTrait(true, ex(self.nodes, EK::Deref(r), y.ty, x.span), i), x.ty, x.span);
                    }
                }
                EK::IndexByTrait(true, self.reached_to_change_it(y), i)
            }
            EK::Deref(y) => EK::Deref(self.reached_to_change_it(y)),
            EK::Field(y, i) => EK::Field(self.reached_to_change_it(y), i),
            EK::Index(y, i) => EK::Index(self.reached_to_change_it(y), i),
            _ => return x,
        };
        ex(self.nodes, kind, x.ty, x.span)
    }

    fn declare(&mut self, name: Name, ty: Ty, mutable: bool) -> u32 {
        let n = self.locals.len() as u32;
        self.locals.push(Local { name: name.sym, expansion: name.expansion, ty, mutable, span: name.span, in_closure_or_0: self.in_closure });
        self.names.push((name.sym, name.expansion, n));
        n
    }
    fn local(&self, name: Name) -> Option<u32> {
        let find = |expansion| self.names.iter().rev().find(|n| n.0 == name.sym && n.1 == expansion).map(|n| n.2);
        let mut expansion = name.expansion;
        loop {
            match find(expansion) {
                None if expansion != 0 && expansion != ast::ONLY_THE_COMPILER_WROTE_IT => expansion = mac::expansion_of_the_words_before(expansion),
                found => return found,
            }
        }
    }
    fn const_or_variant(&self, name: Name) -> Option<Def> {
        match lexical(self.module, name.sym, Space::Values) {
            Some(d @ (Def::Const(_) | Def::Ctor(..))) => Some(d),
            _ => None,
        }
    }
    fn fn_item(&mut self, f: u32, args: Tys, at: Span) -> E<'a> {
        match as_ctor(f) {
            None => {
                if func(f).owner == Owner::Trait(t_drop()) {
                    error(at, "this happens by itself when a value isn't needed any more: `drop(it)` does it now");
                }
                for p in &sig(f).preds {
                    self.cx.need(p.subst(args), at);
                }
                self.generics_that_need_sizes.push((&sig(f).generics, args, at));
            }
            Some((a, _)) => self.needs_what_the_type_asks_for(a, args, at),
        }
        ex(self.nodes, EK::Fn(None), mk(Kind::FnDef(f, args)), at)
    }
    fn needs_what_the_type_asks_for(&mut self, a: u32, args: Tys, at: Span) {
        for p in adt_preds(a) {
            self.cx.need(p.subst(args), at);
        }
        self.generics_that_need_sizes.push((&adt(a).generics, args, at));
    }
    fn const_item(&mut self, c: u32, args: Tys, at: Span) -> E<'a> {
        let ty = self.cx.normal(const_ty(c).subst(args), at);
        if konst(c).is_static {
            if konst(c).ast.mutable || konst(c).foreign {
                self.risky(at, "a static that can change");
            }
            return ex(self.nodes, EK::Static(c), ty, at);
        }
        self.still_unknown.extend(args.iter().map(|t| (*t, at)));
        ex(self.nodes, EK::Const(c, args, None), ty, at)
    }
    fn risky(&self, at: Span, what: &str) {
        if !self.in_unsafe {
            error(at, format!("{what} can only be used in `unsafe`"));
        }
    }
    fn path(&mut self, p: &ast::Path, want: Want) -> E<'a> {
        let at = p.span;
        let segs = p.segs;
        if let Some(ast::TypeAsTrait { ty: t, segs_of_the_trait: n }) = p.of {
            let (me, said) = (self.written_type(t), self.said_ty(t));
            if n == 0 {
                return self.from_type(me, said, segs, at);
            }
            let of = ast::Path { segs: &segs[..n], of: None, global: p.global, span: at };
            let Ok((Def::Trait(tr), _)) = resolve(self.module, &of, Space::Types) else {
                error(at, "there is no such trait here");
                return ex(self.nodes, EK::Error, Ty::error(), at);
            };
            let args = self.written_args(&trait_(tr).generics, Some(me), segs[n - 1].args, at);
            if segs.len() > n + 1 {
                let of = ast::Path { segs: &segs[..segs.len() - 1], ..*p };
                let ty = self.scope().path(&of);
                let ty = self.cx.normal(ty, at);
                let said = self.with_the_lives_written(Ty::error(), |s| s.path(&of));
                return self.from_type(ty, said, &segs[segs.len() - 1..], at);
            }
            let said = self.said_trait(tr, said, segs[n - 1].args, at);
            return self.from_trait(tr, args, said, &segs[n], at);
        }
        let first = segs[0].name;
        if segs.len() == 1 && !p.global {
            if let Some(n) = self.local(first) {
                return ex(self.nodes, EK::Local(n), self.locals[n as usize].ty, at);
            }
            if first.sym == kw::Self_ {
                if let Some(Kind::Adt(a, args)) = self.me.map(|t| *t) {
                    let x = self.ctor(a, 0, args, at);
                    return with_written_args(self.nodes, x, written_args_of(self.said_me()));
                }
            }
            if let Some(t) = self.scope().param(first.sym) {
                let i = self.generics.names.iter().rposition(|n| n.0 == first.sym).unwrap();
                if self.generics.names[i].1 {
                    return ex(self.nodes, EK::ConstParam(t), self.const_param_ty(first.sym), at);
                }
            }
        }
        if segs.len() > 1 && !p.global && (first.sym == kw::Self_ || self.scope().param(first.sym).is_some()) {
            let me = if first.sym == kw::Self_ { self.me } else { self.scope().param(first.sym) };
            let Some(me) = me else {
                error(at, "there is no `Self` here");
                return ex(self.nodes, EK::Error, Ty::error(), at);
            };
            let said = if first.sym == kw::Self_ { self.said_me() } else { me };
            return self.from_type(me, said, &segs[1..], at);
        }
        let _ = want;
        match resolve(self.module, p, Space::Values) {
            Ok((d, n)) if n == segs.len() => match d {
                Def::Fn(f) => {
                    let args = self.written_args(fn_generics(f), None, segs[n - 1].args, at);
                    let said = self.said_args(fn_generics(f), None, vec![], vec![], segs[n - 1].args, at);
                    with_written_args(self.nodes, self.fn_item(f, args, at), said)
                }
                Def::Const(c) => self.const_item(c, &[], at),
                Def::Ctor(a, v) => {
                    let given = segs[n - 1].args.or(if n > 1 { segs[n - 2].args } else { None });
                    let args = self.written_args(&adt(a).generics, None, given, at);
                    let said = self.said_args(&adt(a).generics, None, vec![], vec![], given, at);
                    with_written_args(self.nodes, self.ctor(a, v, args, at), said)
                }
                _ => {
                    error(at, format!("`{}` isn't a value", segs[n - 1].name.sym));
                    ex(self.nodes, EK::Error, Ty::error(), at)
                }
            },
            Ok((Def::Trait(tr), n)) => {
                let me = self.cx.fresh();
                let args = self.written_args(&trait_(tr).generics, Some(me), segs[n - 1].args, at);
                let said = self.said_trait(tr, Ty::error(), segs[n - 1].args, at);
                self.from_trait(tr, args, said, &segs[n], at)
            }
            Ok((_, n)) => {
                let (ty, said) = self.type_prefix(p, n);
                self.from_type(ty, said, &segs[n..], at)
            }
            Err(why) => {
                error(at, why);
                ex(self.nodes, EK::Error, Ty::error(), at)
            }
        }
    }
    fn said_me(&self) -> Ty {
        self.with_the_lives_written(Ty::error(), |s| s.me.unwrap_or(Ty::error()))
    }
    fn said_trait(&self, tr: u32, me: Ty, given: Option<&ast::GArgs>, at: Span) -> (Vec<Ty>, Vec<Ty>) {
        self.said_args(&trait_(tr).generics, None, vec![me], vec![], given, at).map_or((vec![], vec![]), |s| (s.types_or_error.to_vec(), s.lives_or_to_find.to_vec()))
    }
    fn type_prefix(&mut self, p: &ast::Path, n: usize) -> (Ty, Ty) {
        let mut segs = p.segs[..n].to_vec();
        if says_nothing(segs[n - 1].args) {
            let generics = match resolve(self.module, &ast::Path { segs: &p.segs[..n], ..*p }, Space::Types) {
                Ok((Def::Adt(a), all)) if all == n => adt(a).generics.names.len(),
                Ok((Def::Alias(a), all)) if all == n => alias(a).generics.names.len(),
                _ => 0,
            };
            if generics > 0 {
                let to_find = GArg::Ty(keep(ast::Ty { kind: ast::TyKind::Infer, span: p.span }));
                let lives = segs[n - 1].args.map_or(&[][..], |a| a.lives);
                segs[n - 1].args = Some(keep(ast::GArgs { lives, args: keep_all(vec![to_find; generics]), binds: &[] }));
            }
        }
        let path = keep(ast::Path { segs: keep_all(segs), ..*p });
        let t = ast::Ty { kind: ast::TyKind::Path(path), span: p.span };
        (self.written_type(&t), self.said_ty(&t))
    }
    fn const_param_ty(&self, name: Sym) -> Ty {
        for g in &self.generics.ast {
            if let Some(t) = g.params.iter().find(|p| p.name.sym == name).and_then(|p| p.type_if_const) {
                return self.scope().ty(t);
            }
        }
        Ty::usize()
    }
    fn ctor(&mut self, a: u32, v: u32, args: Tys, at: Span) -> E<'a> {
        self.needs_what_the_type_asks_for(a, args, at);
        match adt(a).variants[v as usize].ast {
            ast::Fields::Unit => ex(self.nodes, EK::Adt(a, v, &[], None), mk(Kind::Adt(a, args)), at),
            _ => ex(self.nodes, EK::Fn(None), mk(Kind::FnDef(ctor(a, v), args)), at),
        }
    }
    fn from_type(&mut self, t: Ty, said: Ty, segs: &'static [ast::Seg], at: Span) -> E<'a> {
        let t = self.cx.normal(t, at);
        let t = self.known(t);
        if segs.len() > 1 {
            let mut s = self.scope();
            s.me = Some(t);
            let me = ast::Seg { name: Name { sym: kw::Self_, expansion: 0, span: at }, args: None };
            let path = ast::Path { segs: keep_all([&[me], &segs[..segs.len() - 1]].concat()), of: None, global: false, span: at };
            let u = s.path(&path);
            let said = self.with_the_lives_written(Ty::error(), |l| {
                let mut s = Scope { me: Some(said), ..Scope::new(self.module, self.generics) };
                (s.lives, s.make_unknown) = (l.lives, l.make_unknown);
                s.path(&path)
            });
            return self.from_type(u, said, &segs[segs.len() - 1..], at);
        }
        let seg = &segs[0];
        let name = seg.name.sym;
        if let Kind::Adt(a, args) = *t {
            if adt(a).shape == Shape::Enum {
                if let Some(v) = adt(a).variants.iter().position(|v| v.name.sym == name) {
                    return with_written_args(self.nodes, self.ctor(a, v as u32, args, at), written_args_of(said));
                }
            }
        }
        let head = match self.cx.var_of(t) {
            Some(Var::Int) => Head::Int(Int::I32),
            Some(Var::Float) => Head::Float(64),
            _ => head_of(t),
        };
        for (i, f) in inherent(head, name) {
            let made = self.cx.fresh_args(impl_(*i).generics.names.len());
            let of = impl_ty(*i).subst(&made);
            let of = self.cx.normal(of, at);
            if self.cx.try_and_undo_if_it_fails(|c| c.unify(of, t).then_some(())).is_some() {
                self.visible(func(*f).public, name, at);
                let args = self.own_args(*f, &made, seg);
                let said = self.said_own(*f, Some(said), made.len(), seg);
                return with_written_args(self.nodes, self.fn_item(*f, args, at), said);
            }
        }
        for (i, c) in inherent_consts(head, name) {
            let made = self.cx.fresh_args(impl_(*i).generics.names.len());
            let of = impl_ty(*i).subst(&made);
            if self.cx.try_and_undo_if_it_fails(|c| c.unify(of, t).then_some(())).is_some() {
                for p in impl_preds(*i) {
                    self.cx.need(p.subst(&made), at);
                }
                return with_written_args(self.nodes, self.const_item(*c, list(&made), at), said_as(Some(said), &[], &[]));
            }
        }
        let mut found: Vec<(u32, bool)> = vec![];
        let scope = traits_with_methods_that_can_be_called_in(self.module);
        let konst = |tr: u32| trait_(tr).consts.iter().any(|c| c.0 == name);
        let mut all: Vec<u32> = traits_with(name).iter().map(|x| x.0).collect();
        all.extend((0..traits()).filter(|t| konst(*t)));
        for tr in all {
            let given = self.cx.env.iter().any(|p| matches!(p, Pred::Trait(u, _) if *u == tr));
            if !scope.contains(&tr) && !given && !matches!(*t, Kind::Param(..) | Kind::Opaque(..) | Kind::Dyn(_)) {
                continue;
            }
            let n = trait_(tr).generics.names.len();
            let h = self.cx.try_and_undo(|c| {
                let mut args = vec![t];
                args.extend(c.fresh_args(n - 1));
                c.has(tr, list(&args))
            });
            match h {
                Has::Yes(_) => found.push((tr, true)),
                Has::Maybe => found.push((tr, false)),
                Has::No => {}
            }
        }
        if found.len() > 1 {
            found.retain(|f| f.1);
        }
        match found[..] {
            [] => {
                let t = self.cx.full(t);
                if !t.has(ERROR) {
                    error(at, format!("`{t}` has no `{name}`"));
                }
                ex(self.nodes, EK::Error, Ty::error(), at)
            }
            [(tr, _), ..] => {
                let mut args = vec![t];
                args.extend(self.cx.fresh_args(trait_(tr).generics.names.len() - 1));
                self.from_trait(tr, list(&args), (vec![said], vec![]), seg, at)
            }
        }
    }
    fn own_args(&mut self, f: u32, outer: &[Ty], seg: &ast::Seg) -> Tys {
        let g = fn_generics(f);
        let mut out = outer.to_vec();
        let given = seg.args.map_or(&[][..], |a| a.args);
        for i in outer.len()..g.names.len() {
            let t = match given.get(i - outer.len()) {
                Some(GArg::Ty(t)) if g.names[i].1 => match t.kind {
                    ast::TyKind::Path(p) => self.scope().number(keep(Expr { kind: ExprKind::Path(p), span: t.span })),
                    _ => self.cx.fresh(),
                },
                Some(GArg::Ty(t)) => self.written_type(t),
                Some(GArg::Const(e)) => self.scope().number(e),
                None => self.cx.fresh(),
            };
            out.push(t);
        }
        list(&out)
    }
    // WHY: `me` is all that is known of what it's in, so what that is generic over stands as an error.
    fn said_own(&self, f: u32, me: Option<Ty>, outer: usize, seg: &ast::Seg) -> Option<&'static WrittenArgs> {
        let around = lives::owner_lives(func(f).owner).len();
        self.said_args(fn_generics(f), me, vec![Ty::error(); outer], vec![life_to_find(); around], seg.args, seg.name.span)
    }
    fn from_trait(&mut self, tr: u32, args: Tys, (mut types, mut lives): (Vec<Ty>, Vec<Ty>), seg: &ast::Seg, at: Span) -> E<'a> {
        let name = seg.name.sym;
        if let Some((_, f)) = trait_(tr).fns.iter().find(|f| f.0 == name) {
            types.resize(args.len(), Ty::error());
            lives.resize(trait_(tr).generics.lives.len(), life_to_find());
            let args = self.own_args(*f, args, seg);
            let said = self.said_args(fn_generics(*f), None, types, lives, seg.args, at);
            return with_written_args(self.nodes, self.fn_item(*f, args, at), said);
        }
        if let Some((_, c)) = trait_(tr).consts.iter().find(|c| c.0 == name) {
            self.cx.need(Pred::Trait(tr, args), at);
            return with_written_args(self.nodes, self.const_item(*c, args, at), said_as(None, &types, &lives));
        }
        for p in supers(tr) {
            if let Pred::Trait(s, a) = p.subst(args) {
                if trait_(s).fns.iter().any(|f| f.0 == name) || trait_(s).consts.iter().any(|c| c.0 == name) {
                    types.truncate(1);
                    return self.from_trait(s, a, (types, vec![]), seg, at);
                }
            }
        }
        error(at, format!("the trait `{}` has no `{name}`", trait_(tr).name.sym));
        ex(self.nodes, EK::Error, Ty::error(), at)
    }
    fn visible(&self, by: u32, name: Sym, at: Span) {
        if !can_see(by, self.module) {
            error(at, format!("`{name}` is private"));
        }
    }

    fn block(&mut self, b: L<ast::Block>, want: Want) -> E<'a> {
        let (names, module) = (self.names.len(), self.module);
        if !b.items.is_empty() {
            self.module = block_module(b).unwrap_or_else(|| declare_block_that_a_macro_made(self.module, b));
        }
        let was_dead = std::mem::replace(&mut self.is_never_reached, false);
        let mut out = vec![];
        let (stmts, last) = self.with_macros_in_place(b);
        for s in stmts.iter() {
            match *s {
                Stmt::Let { pat, ty, init, els, span } => {
                    let said = ty.and_then(|t| self.written_if_it_names_a_life(t));
                    let declared = match ty {
                        Some(t) => self.written_type(t),
                        None => self.cx.fresh(),
                    };
                    let init = init.map(|e| {
                        if ty.is_some() {
                            self.coerce_to(e, declared)
                        } else {
                            let x = self.expr(e, Nothing);
                            if self.cx.look(x.ty).is_never() {
                                self.types_that_what_never_ends_may_have.push(declared);
                                return x;
                            }
                            self.same(x.span, x.ty, declared);
                            x
                        }
                    });
                    let els = els.map(|b| {
                        let dead = self.is_never_reached;
                        let x = self.block(b, Nothing);
                        if !self.cx.look(x.ty).is_never() {
                            error(b.span, "this has to leave the block, with `return` for example");
                        }
                        self.is_never_reached = dead;
                        x
                    });
                    let p = self.pattern(pat, declared);
                    let init = init.map(|x| if binds_to_change(p) { self.reached_to_change_it(x) } else { x });
                    out.push(St::Let(p, init, els, said, span));
                }
                Stmt::Expr(e, semi) => {
                    let x = self.expr(e, if semi { Nothing } else { Is(Ty::unit()) });
                    if !semi {
                        let t = self.cx.look(x.ty);
                        if !t.is_never() {
                            self.same(x.span, t, Ty::unit());
                        }
                    }
                    out.push(St::Expr(x));
                }
            }
            if crate::util::failed() && out.len() > 100_000 {
                break;
            }
        }
        let last = last.map(|e| {
            let x = self.expr(e, want);
            match want {
                Is(t) => self.coerce(x, t),
                _ => x,
            }
        });
        let ty = match last {
            Some(x) => x.ty,
            None if self.is_never_reached => Ty::never(),
            None => Ty::unit(),
        };
        self.is_never_reached |= was_dead;
        self.names.truncate(names);
        self.module = module;
        ex(self.nodes, EK::Block(self.nodes.all(&out), last), ty, b.span)
    }
    fn with_macros_in_place(&mut self, b: L<ast::Block>) -> (std::borrow::Cow<'static, [Stmt]>, Option<L<Expr>>) {
        let calls = |e: L<Expr>| matches!(e.kind, ExprKind::Macro(..));
        if !b.value.is_some_and(calls) && !b.stmts.iter().any(|s| matches!(s, Stmt::Expr(e, _) if calls(e))) {
            return (b.stmts.into(), b.value);
        }
        let mut out: Vec<Stmt> = vec![];
        let mut last = None;
        let mut todo: Vec<(Stmt, bool)> = b.value.iter().map(|e| (Stmt::Expr(*e, false), true)).collect();
        todo.extend(b.stmts.iter().rev().map(|s| (*s, false)));
        while let Some((s, is_last)) = todo.pop() {
            let Stmt::Expr(e, semi) = s else {
                out.push(s);
                continue;
            };
            let ExprKind::Macro(p, toks) = e.kind else {
                if is_last { last = Some(e) } else { out.push(s) }
                continue;
            };
            let Some(m) = find_macro(self.module, p) else {
                if is_last { last = Some(e) } else { out.push(s) }
                continue;
            };
            let Ok(made) = mac::expand(m, toks, e.span) else { continue };
            let mut q = Parser::new(&made, m.rust);
            let Ok(b) = q.stmts_to_a_brace_or_the_end(e.span) else { continue };
            if !q.done() {
                error(e.span, "this macro makes something that can't be here");
                continue;
            }
            if !b.items.is_empty() {
                self.module = declare_block_that_a_macro_made(self.module, b);
            }
            match b.value {
                Some(e) => todo.push((Stmt::Expr(e, semi), is_last)),
                // WHY: a macro that gives nothing, at the end of a block, leaves the expression before it as the value of the block.
                None if is_last && b.stmts.is_empty() => {
                    if let Some(Stmt::Expr(e, false)) = out.last() {
                        last = Some(*e);
                        out.pop();
                    }
                }
                None => {}
            }
            todo.extend(b.stmts.iter().rev().map(|s| (*s, false)));
        }
        (out.into(), last)
    }
    fn unit(&self, at: Span) -> E<'a> {
        ex(self.nodes, EK::Tuple(&[]), Ty::unit(), at)
    }
    pub fn expr(&mut self, e: L<Expr>, want: Want) -> E<'a> {
        let once = self.given_once.iter().find(|o| std::ptr::eq(o.0, e)).map(|o| (o.1, self.in_closure));
        let before = self.is_given_once;
        self.is_given_once = once.or(before);
        let x = self.expr_inner(e, want);
        self.is_given_once = before;
        if self.cx.look(x.ty).is_never() {
            self.is_never_reached = true;
        }
        x
    }
    fn expr_inner(&mut self, e: L<Expr>, want: Want) -> E<'a> {
        let at = e.span;
        match e.kind {
            ExprKind::Paren(e) => self.expr(e, want),
            ExprKind::Lit(l) => self.literal(l, want, at),
            ExprKind::Path(p) => self.path(p, want),
            ExprKind::Neg(a) => {
                let x = self.expr(a, want.like());
                if let (EK::IntCharOrBool(v), true) = (x.kind, matches!(a.kind, ExprKind::Lit(_))) {
                    if let Some(l) = self.numbers_that_have_to_fit.last_mut() {
                        l.0 = v.wrapping_neg();
                    }
                    return ex(self.nodes, EK::IntCharOrBool(v.wrapping_neg()), x.ty, at);
                }
                // WHY: -1 fits in every number that has negatives, and in no other.
                self.numbers_that_have_to_fit.push((-1, x.ty, at));
                self.unary(t_neg(), EK::Neg(x), x, at)
            }
            ExprKind::Not(a) => {
                let x = self.expr(a, want.like());
                self.unary(t_not(), EK::Not(x), x, at)
            }
            ExprKind::Deref(a) => {
                let x = self.expr(a, Nothing);
                let t = self.known(x.ty);
                if let Kind::Ptr(_, u) = *t {
                    self.risky(at, "a raw pointer");
                    return ex(self.nodes, EK::Deref(x), u, at);
                }
                self.what_it_leads_to(x).map(|y| ex(self.nodes, y.kind, y.ty, at)).unwrap_or_else(|| {
                    let t = self.cx.full(t);
                    if !t.has(ERROR) {
                        error(at, format!("`{t}` doesn't lead to anything"));
                    }
                    ex(self.nodes, EK::Error, Ty::error(), at)
                })
            }
            ExprKind::Ref(m, a) => {
                let inner = match want.ty().map(|t| *self.cx.look(t)) {
                    Some(Kind::Ref(_, t) | Kind::Ptr(_, t)) => Like(t),
                    _ => Nothing,
                };
                let x = self.expr(a, inner);
                let x = if m { self.reached_to_change_it(x) } else { x };
                ex(self.nodes, EK::Ref(m, x), x.ty.refer(m), at)
            }
            ExprKind::RawRef(m, a) => {
                let x = self.expr(a, Nothing);
                let x = if m { self.reached_to_change_it(x) } else { x };
                ex(self.nodes, EK::RawRef(m, x), x.ty.ptr(m), at)
            }
            ExprKind::Bin(op, a, b) => self.binary(op, a, b, want, at),
            ExprKind::And(a, b) | ExprKind::Or(a, b) => {
                let names = self.names.len();
                let x = self.condition(a);
                let dead = self.is_never_reached;
                let y = self.condition(b);
                self.is_never_reached = dead;
                if !matches!(e.kind, ExprKind::And(..)) {
                    self.names.truncate(names);
                }
                ex(self.nodes, if matches!(e.kind, ExprKind::And(..)) { EK::And(x, y) } else { EK::Or(x, y) }, Ty::bool(), at)
            }
            ExprKind::Let(p, a) => {
                let x = self.expr(a, Nothing);
                let p = self.pattern(p, x.ty);
                let x = if binds_to_change(p) { self.reached_to_change_it(x) } else { x };
                ex(self.nodes, EK::Let(p, x), Ty::bool(), at)
            }
            ExprKind::Assign(a, b) => self.assign(a, b, at),
            ExprKind::AssignOp(op, a, b) => {
                let x = self.expr(a, Nothing);
                let x = self.reached_to_change_it(x);
                self.place(x);
                let t = self.known(x.ty);
                if self.is_number(t) || t == Ty::bool() {
                    let shift = matches!(op, BinOp::Shl | BinOp::Shr);
                    let y = self.expr(b, if shift { Nothing } else { Like(t) });
                    let u = self.known(y.ty);
                    let (y, u) = self.number_behind(y, u);
                    if self.is_number(u) || u == Ty::bool() || self.cx.unknown(u) {
                        if !shift {
                            self.same(y.span, u, t);
                        }
                        return ex(self.nodes, EK::AssignOp(op, x, y), Ty::unit(), at);
                    }
                    self.cx.need(Pred::Trait(op_trait(op, true), list(&[t, u])), at);
                    return ex(self.nodes, EK::AssignOp(op, x, y), Ty::unit(), at);
                }
                let r = self.cx.fresh();
                self.cx.need(Pred::Trait(op_trait(op, true), list(&[t, r])), at);
                self.settle();
                let y = self.coerce_to(b, r);
                ex(self.nodes, EK::AssignOp(op, x, y), Ty::unit(), at)
            }
            ExprKind::Call(f, args) => self.call(f, args, want, at),
            ExprKind::CallByName(f, args) => self.call_by_name(f, args, want, at),
            ExprKind::Method(a, seg, args) => {
                let x = self.expr(a, Nothing);
                self.method(x, seg, args, want, at)
            }
            ExprKind::Field(a, name) => {
                let x = self.expr(a, Nothing);
                self.field_of_live(x, name, at).unwrap_or_else(|| self.field(x, name, at))
            }
            ExprKind::Index(a, i) => self.index(a, i, at),
            ExprKind::Range(a, b, closed) => {
                let of = want.ty().and_then(|t| if let Kind::Adt(_, [t]) = *self.cx.look(t) { Some(*t) } else { None });
                let want = of.map_or(Nothing, Like);
                let mut x = a.map(|a| self.expr(a, want));
                let hint = x.map_or(want, |x| Like(x.ty));
                let y = b.map(|b| self.expr(b, hint));
                if let (Some(p), Some(q)) = (x, y) {
                    if self.cx_try(q, p.ty).is_none() {
                        x = Some(self.coerce(p, q.ty));
                    }
                }
                let (d, fields): (u32, Vec<E<'a>>) = match (x, y, closed) {
                    (Some(x), Some(y), false) => (a_range(), vec![x, y]),
                    (Some(x), Some(y), true) => {
                        let no = ex(self.nodes, EK::IntCharOrBool(0), Ty::bool(), at);
                        (a_range_incl(), vec![x, y, no])
                    }
                    (Some(x), None, _) => (a_range_from(), vec![x]),
                    (None, Some(y), false) => (a_range_to(), vec![y]),
                    (None, Some(y), true) => (a_range_to_incl(), vec![y]),
                    (None, None, _) => (a_range_full(), vec![]),
                };
                let args: Vec<Ty> = fields.first().map(|x| x.ty).into_iter().collect();
                let fields = fields.into_iter().enumerate().map(|(i, x)| (i as u32, x)).collect::<Vec<_>>();
                ex(self.nodes, EK::Adt(d, 0, self.nodes.all(&fields), None), mk(Kind::Adt(d, list(&args))), at)
            }
            ExprKind::Tuple(all) => {
                let wants = match want.ty().map(|t| *self.cx.look(t)) {
                    Some(Kind::Tuple(l)) if l.len() == all.len() => Some(l),
                    _ => None,
                };
                let xs: Vec<E<'a>> = all
                    .iter()
                    .enumerate()
                    .map(|(i, e)| match (wants, want) {
                        (Some(l), Is(_)) => {
                            let x = self.expr(e, Is(l[i]));
                            self.cx_try(x, l[i]).unwrap_or(x)
                        }
                        (Some(l), _) => self.expr(e, Like(l[i])),
                        _ => self.expr(e, Nothing),
                    })
                    .collect();
                let tys: Vec<Ty> = xs.iter().map(|x| x.ty).collect();
                ex(self.nodes, EK::Tuple(self.nodes.all(&xs)), Ty::tuple(&tys), at)
            }
            ExprKind::Array(all) => {
                let of = match want.ty().map(|t| *self.cx.look(t)) {
                    Some(Kind::Array(t, _) | Kind::Slice(t)) => Some(t),
                    _ => None,
                };
                let mut ty = of;
                let mut xs: Vec<E<'a>> = vec![];
                for e in all {
                    let x = self.expr(e, ty.map_or(Nothing, Is));
                    let x = self.into_one_type_for_branches(&mut ty, &mut xs, x);
                    xs.push(x);
                }
                let ty = ty.unwrap_or_else(|| {
                    let ty = self.cx.fresh();
                    if xs.is_empty() { self.still_unknown.push((ty, at)) } else { self.types_that_what_never_ends_may_have.push(ty) }
                    ty
                });
                let n = xs.len() as u64;
                ex(self.nodes, EK::Array(self.nodes.all(&xs)), ty.array(n), at)
            }
            ExprKind::Repeat(a, n) => {
                let of = match want.ty().map(|t| *self.cx.look(t)) {
                    Some(Kind::Array(t, _) | Kind::Slice(t)) => Like(t),
                    _ => Nothing,
                };
                let x = self.expr(a, of);
                let x = of.ty().and_then(|t| self.cx_try(x, t)).unwrap_or(x);
                let n = if let ExprKind::Underscore = n.kind { self.cx.fresh() } else { self.scope().number(n) };
                if !matches!(a.kind, ExprKind::Const(_) | ExprKind::Path(_)) && *n != Kind::Const(1) && *n != Kind::Const(0) {
                    self.cx.need(Pred::Trait(t_copy(), list(&[x.ty])), at);
                }
                ex(self.nodes, EK::Repeat(x, n), mk(Kind::Array(x.ty, n)), at)
            }
            ExprKind::Struct(p, fields, base) => self.structure(p, fields, base, want, at),
            ExprKind::Block(b, None) => self.block(b, want),
            ExprKind::Block(b, Some(label)) => {
                let id = self.label(Some(label), want, false);
                let x = self.block(b, want);
                let l = self.labels.pop().unwrap();
                let mut ty = l.ty;
                let x = if l.broken { self.into_one_type_for_branches(&mut ty, &mut [], x) } else { x };
                let ty = if l.broken { ty.unwrap_or(Ty::unit()) } else { x.ty };
                self.is_never_reached &= !l.broken;
                let x = if self.cx.look(x.ty).is_never() && !ty.is_never() { self.never_ends(x, ty, at) } else { x };
                ex(self.nodes, EK::LabeledBlock(id, x), ty, at)
            }
            ExprKind::Unsafe(b) => {
                let was = std::mem::replace(&mut self.in_unsafe, true);
                let x = self.block(b, want);
                self.in_unsafe = was;
                x
            }
            ExprKind::Const(b) => self.block(b, want),
            ExprKind::If(c, then, els) => {
                let names = self.names.len();
                let c = self.condition(c);
                let dead = self.is_never_reached;
                let mut ty = match want {
                    Is(t) if els.is_some() => Some(t),
                    _ => None,
                };
                let mut all: Vec<E<'a>> = vec![];
                let x = self.block(then, if els.is_some() { want } else { Is(Ty::unit()) });
                self.names.truncate(names);
                let dead_then = std::mem::replace(&mut self.is_never_reached, dead);
                let Some(els) = els else {
                    let x = self.coerce(x, Ty::unit());
                    return ex(self.nodes, EK::If(c, x, None), Ty::unit(), at);
                };
                let x = self.into_one_type_for_branches(&mut ty, &mut all, x);
                all.push(x);
                let hint = if let (Nothing | Like(_), Some(t)) = (want, ty) { Like(t) } else { want };
                let y = self.expr(els, hint);
                self.is_never_reached = dead || dead_then && self.is_never_reached;
                let y = self.into_one_type_for_branches(&mut ty, &mut all, y);
                all.push(y);
                let ty = if self.cx.look(all[0].ty).is_never() && self.cx.look(all[1].ty).is_never() { Ty::never() } else { ty.unwrap_or(Ty::never()) };
                let ty = self.give_type_to_branches_that_never_end(Some(ty), &mut all);
                ex(self.nodes, EK::If(c, all[0], Some(all[1])), ty, at)
            }
            ExprKind::Match(a, arms) => {
                let mut x = self.expr(a, Nothing);
                let dead = self.is_never_reached;
                let mut ty = if let Is(t) = want { Some(t) } else { None };
                let (mut pats, mut bodies, mut guards): (Vec<Pt<'a>>, Vec<E<'a>>, Vec<Option<E<'a>>>) = (vec![], vec![], vec![]);
                let mut all_dead = true;
                let mut writes = false;
                // WHY: the patterns of all arms come before the first body, because they can say more about the type of `x`.
                let mut names = vec![];
                for arm in arms {
                    let from = self.names.len();
                    let p = self.pattern(arm.pat, x.ty);
                    writes |= binds_to_change(p);
                    pats.push(p);
                    names.push(self.names.split_off(from));
                }
                for (arm, own) in arms.iter().zip(names) {
                    let from = self.names.len();
                    self.names.extend(own);
                    self.is_never_reached = dead;
                    guards.push(arm.guard.map(|g| self.condition(g)));
                    let hint = if let (Nothing | Like(_), Some(t)) = (want, ty) { Like(t) } else { want };
                    let y = self.expr(arm.body, hint);
                    all_dead &= self.is_never_reached;
                    let y = self.into_one_type_for_branches(&mut ty, &mut bodies, y);
                    bodies.push(y);
                    self.names.truncate(from);
                }
                if writes {
                    x = self.reached_to_change_it(x);
                }
                self.is_never_reached = dead || all_dead;
                let never = bodies.iter().all(|b| self.cx.look(b.ty).is_never());
                let ty = if never { Ty::never() } else { self.give_type_to_branches_that_never_end(ty, &mut bodies) };
                let arms = (0..arms.len()).map(|i| Arm { pat: pats[i], guard: guards[i], body: bodies[i] }).collect::<Vec<_>>();
                ex(self.nodes, EK::Match(x, self.nodes.all(&arms)), ty, at)
            }
            ExprKind::Loop(b, label) => {
                let id = self.label(label, want, true);
                let dead = self.is_never_reached;
                let x = self.block(b, Is(Ty::unit()));
                let x = self.coerce(x, Ty::unit());
                let l = self.labels.pop().unwrap();
                self.is_never_reached = dead || !l.broken;
                let ty = if l.broken { l.ty.unwrap_or(Ty::unit()) } else { Ty::never() };
                ex(self.nodes, EK::Loop(id, x), ty, at)
            }
            ExprKind::While(c, b, label) => {
                let id = self.label(label, Nothing, true);
                self.labels.last_mut().unwrap().ty = Some(Ty::unit());
                let names = self.names.len();
                let dead = self.is_never_reached;
                let c = self.condition(c);
                let x = self.block(b, Is(Ty::unit()));
                let x = self.coerce(x, Ty::unit());
                self.names.truncate(names);
                self.labels.pop();
                self.is_never_reached = dead;
                let out = ex(self.nodes, EK::Break(id, None), Ty::never(), at);
                let body = ex(self.nodes, EK::If(c, x, Some(ex(self.nodes, EK::NeverEnds(out), Ty::unit(), at))), Ty::unit(), at);
                ex(self.nodes, EK::Loop(id, body), Ty::unit(), at)
            }
            ExprKind::For(p, of, b, label) => {
                let of = self.expr(of, Nothing);
                let all = self.for_loop(p, of, b, label, at);
                // WHY: in Rust, what `for` goes through is dropped when it ends, but the last expression of a block would keep it for
                // longer. So it's no last expression.
                ex(self.nodes, EK::Block(self.nodes.all(&vec![St::Expr(all)]), None), all.ty, at)
            }
            ExprKind::Break(label, value) => {
                let Some(i) = self.find_label(label, value.is_some(), at) else { return ex(self.nodes, EK::Error, Ty::never(), at) };
                self.labels[i].broken = true;
                let want = self.labels[i].want;
                let id = self.labels[i].id;
                let x = value.map(|e| self.expr(e, want));
                let given = x.unwrap_or_else(|| self.unit(at));
                let mut ty = self.labels[i].ty;
                let y = self.into_one_type_for_branches(&mut ty, &mut [], given);
                self.labels[i].ty = ty;
                ex(self.nodes, EK::Break(id, x.map(|_| y)), Ty::never(), at)
            }
            ExprKind::Continue(label) => {
                let Some(i) = self.find_label(label, false, at) else { return ex(self.nodes, EK::Error, Ty::never(), at) };
                ex(self.nodes, EK::Continue(self.labels[i].id), Ty::never(), at)
            }
            ExprKind::Return(value) => {
                let ret = self.ret;
                let x = value.map(|e| self.coerce_to(e, ret));
                if x.is_none() {
                    self.same(at, Ty::unit(), ret);
                }
                ex(self.nodes, EK::Return(x), Ty::never(), at)
            }
            ExprKind::Closure(c) => self.closure(c, want, at),
            ExprKind::Cast(a, t) => {
                let (to, said) = (self.written_type(t), self.written_if_it_names_a_life(t));
                let as_said = |x: E<'a>| said.map_or(x, |t| ex(self.nodes, EK::OfWrittenType(x, t), to, at));
                let hint = match *self.cx.look(to) {
                    Kind::Int(_) | Kind::Float(_) => if is_literal(a) { Like(to) } else { Nothing },
                    Kind::Char => Like(Ty::int(Int::U8)),
                    _ => Like(to),
                };
                let x = self.expr(a, hint);
                let from = self.known(x.ty);
                let could_happen_by_itself = !(self.is_number(from) && (self.is_number(to) || self.cx.unknown(to)));
                // WHY: `as` from one raw pointer to another can also change a lifetime in it, which can't happen by itself.
                let pointers = matches!((*from, *self.cx.look(to)), (Kind::Ptr(..), Kind::Ptr(..)));
                if could_happen_by_itself && from != to && !pointers && !(self.cx.unknown(from) && self.is_number(to)) {
                    let y = self.cx.try_and_undo_if_it_fails(|_| Some(())).and_then(|_| self.quiet_coerce(x, to));
                    if let Some(y) = y {
                        return as_said(ex(self.nodes, y.kind, to, at));
                    }
                }
                if let (Kind::Ptr(m, a), Kind::Ptr(n, b)) = (*from, *self.cx.look(to)) {
                    let could_happen_by_itself = m || !n;
                    if self.cx.unknown(b) || self.cx.unknown(a) && could_happen_by_itself {
                        self.cx.unify(a, b);
                    }
                }
                self.casts.push((from, to, at));
                as_said(ex(self.nodes, EK::Cast(x), to, at))
            }
            ExprKind::Try(a) => self.question(a, at),
            ExprKind::Macro(p, toks) => {
                let rust = module(self.module).rust;
                if let Some(e) = self.expand(p, toks, rust, at) {
                    let x = self.expr(e, want);
                    return ex(self.nodes, x.kind, x.ty, x.span);
                }
                ex(self.nodes, EK::Error, Ty::error(), at)
            }
            ExprKind::Format(pieces, args) => self.format(pieces, args, at),
            ExprKind::Underscore => {
                error(at, "`_` has no value");
                ex(self.nodes, EK::Error, Ty::error(), at)
            }
        }
    }
    fn quiet_coerce(&mut self, x: E<'a>, to: Ty) -> Option<E<'a>> {
        self.cx.try_and_undo_if_it_fails(|_| Some(()))?;
        let needed_before = self.cx.pending.len();
        let r = self.try_coerce(x, to);
        if r.is_none() {
            self.cx.pending.truncate(needed_before);
        }
        r
    }
    fn expand(&mut self, p: L<ast::Path>, toks: ast::Ls<crate::lex::Token>, rust: bool, at: Span) -> Option<L<Expr>> {
        crate::defs::read_with_the_features_of(self.module);
        let name = p.segs.last().unwrap().name.sym;
        if let Some(m) = find_macro(self.module, p) {
            let toks = mac::expand(m, toks, at).ok()?;
            let mut q = Parser::new(&toks, m.rust);
            let b = q.stmts_to_a_brace_or_the_end(at).ok()?;
            if !q.done() {
                error(at, "this macro makes something that can't be here");
                return None;
            }
            // WHY: in `&mut m!()`, what the macro gives has to stay a place, and a block around it would move the value out.
            return Some(match (b.stmts, b.value, b.items) {
                ([], Some(e), []) => e,
                _ => keep(Expr { kind: ExprKind::Block(b, None), span: at }),
            });
        }
        match mac::builtin(name, toks, at, rust) {
            Some(r) => r.ok().map(|e| &*keep(e)),
            None => {
                error(at, format!("there is no macro `{name}`"));
                None
            }
        }
    }
    fn is_number(&self, t: Ty) -> bool {
        matches!(*self.cx.look(t), Kind::Int(_) | Kind::Float(_)) || matches!(self.cx.var_of(t), Some(Var::Int | Var::Float))
    }
    fn is_plain(&self, t: Ty) -> bool {
        self.is_number(t) || matches!(*self.cx.look(t), Kind::Bool | Kind::Char)
    }
    fn literal(&mut self, l: Lit, want: Want, at: Span) -> E<'a> {
        let hint = want.ty().map(|t| self.cx.look(t));
        match l {
            Lit::Int(v, k) => {
                let ty = match (k, hint) {
                    (kw::Empty, Some(t)) if matches!(*t, Kind::Int(_)) || self.cx.var_of(t) == Some(Var::Int) => t,
                    (kw::Empty, _) => self.cx.var(Var::Int),
                    (k, _) => Ty::int(Int::of(k).unwrap()),
                };
                self.numbers_that_have_to_fit.push((v as i128, ty, at));
                ex(self.nodes, EK::IntCharOrBool(v as i128), ty, at)
            }
            Lit::Float(s, k) => {
                let ty = match (k.str(), hint) {
                    ("f32", _) => mk(Kind::Float(32)),
                    ("f64", _) => mk(Kind::Float(64)),
                    (_, Some(t)) if matches!(*t, Kind::Float(_)) => t,
                    _ => self.cx.var(Var::Float),
                };
                ex(self.nodes, EK::Float(s.str().parse().unwrap_or(0.0)), ty, at)
            }
            Lit::Str(s) => ex(self.nodes, EK::Str(s), Ty::str().refer(false), at),
            Lit::ByteStr(s) => ex(self.nodes, EK::Bytes(s), Ty::int(Int::U8).array(s.str().chars().count() as u64).refer(false), at),
            Lit::CStr(s) => ex(self.nodes, EK::Bytes(sym(&format!("{s}\0"))), Ty::int(Int::U8).array(s.str().len() as u64 + 1).refer(false), at),
            Lit::Char(c) => ex(self.nodes, EK::IntCharOrBool(c as i128), mk(Kind::Char), at),
            Lit::Byte(b) => ex(self.nodes, EK::IntCharOrBool(b as i128), Ty::int(Int::U8), at),
            Lit::Bool(b) => ex(self.nodes, EK::IntCharOrBool(b as i128), Ty::bool(), at),
        }
    }
    fn condition(&mut self, e: L<Expr>) -> E<'a> {
        self.coerce_to(e, Ty::bool())
    }
    fn unary(&mut self, tr: u32, kind: EK<'a>, x: E<'a>, at: Span) -> E<'a> {
        let t = self.known(x.ty);
        if self.is_number(t) || t == Ty::bool() || t.is_never() {
            return ex(self.nodes, kind, t, at);
        }
        let args = list(&[t]);
        self.cx.need(Pred::Trait(tr, args), at);
        let out = self.cx.normal(mk(Kind::Proj(tr, kw::Output, args)), at);
        ex(self.nodes, kind, out, at)
    }
    fn binary(&mut self, op: BinOp, a: L<Expr>, b: L<Expr>, want: Want, at: Span) -> E<'a> {
        let compares = matches!(op, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge);
        let shift = matches!(op, BinOp::Shl | BinOp::Shr);
        let hint = match want.ty() {
            Some(t) if !compares && self.is_number(t) => Like(t),
            _ => Nothing,
        };
        let x = self.expr(a, hint);
        let t = self.known(x.ty);
        if compares {
            let mut wanted = Like(t);
            if !self.is_plain(t) && !self.cx.unknown(t) && !matches!(*t, Kind::Ptr(..)) {
                // WHY: if this type can only be compared with one other, the other side can be made into that.
                let r = self.cx.fresh();
                self.cx.need(Pred::Trait(op_trait(op, false), list(&[t, r])), at);
                self.settle();
                if !self.cx.unknown(r) {
                    let y = self.coerce_to(b, r);
                    return ex(self.nodes, EK::Bin(op, x, y), Ty::bool(), at);
                }
                let y = self.expr(b, wanted);
                self.same(y.span, y.ty, r);
                return ex(self.nodes, EK::Bin(op, x, y), Ty::bool(), at);
            }
            if self.cx.unknown(t) {
                wanted = Nothing;
            }
            let y = self.expr(b, wanted);
            let u = self.known(y.ty);
            if self.is_plain(t) && self.is_plain(u) || self.cx.unknown(u) && self.is_plain(t) || matches!((*t, *u), (Kind::Ptr(..), Kind::Ptr(..))) {
                self.same(y.span, u, t);
            } else {
                let tr = op_trait(op, false);
                if self.cx.unknown(t) || self.cx.unknown(u) {
                    self.cx.unify(t, u);
                }
                self.cx.need(Pred::Trait(tr, list(&[t, u])), at);
            }
            return ex(self.nodes, EK::Bin(op, x, y), Ty::bool(), at);
        }
        let (x, t) = self.number_behind(x, t);
        if self.is_number(t) || t == Ty::bool() {
            let y = self.expr(b, if shift { Nothing } else { Like(t) });
            let u = self.known(y.ty);
            let (y, u) = self.number_behind(y, u);
            if shift && self.is_number(u) {
                return ex(self.nodes, EK::Bin(op, x, y), t, at);
            }
            if self.is_number(u) || u == Ty::bool() || self.cx.unknown(u) {
                self.same(y.span, u, t);
                return ex(self.nodes, EK::Bin(op, x, y), t, at);
            }
            // WHY: if nobody knows yet what `x` is in `1 + &x`, the `1` is still of the same type.
            if let (Kind::Ref(_, v), Some(Var::Int | Var::Float)) = (*u, self.cx.var_of(t)) {
                self.cx.unify(t, v);
            }
            let out = self.op_result(op, t, u, at);
            return ex(self.nodes, EK::Bin(op, x, y), out, at);
        }
        let r = self.cx.fresh();
        let tr = op_trait(op, false);
        self.cx.need(Pred::Trait(tr, list(&[t, r])), at);
        self.settle();
        let known = !self.cx.unknown(r);
        let y = if known { self.coerce_to(b, r) } else { self.expr(b, Like(t)) };
        if !known {
            self.same(y.span, y.ty, r);
            let u = self.known(y.ty);
            if self.cx.unknown(t) && self.is_number(u) {
                self.cx.unify(t, u);
                return ex(self.nodes, EK::Bin(op, x, y), t, at);
            }
        }
        let out = self.cx.normal(mk(Kind::Proj(tr, kw::Output, list(&[t, r]))), at);
        ex(self.nodes, EK::Bin(op, x, y), out, at)
    }
    // WHY: `&a + &b` with numbers becomes the instruction itself, and not a call of `Add`.
    fn number_behind(&mut self, x: E<'a>, t: Ty) -> (E<'a>, Ty) {
        if let Kind::Ref(_, u) = *t {
            let u = self.known(u);
            if self.is_number(u) || u == Ty::bool() {
                return (ex(self.nodes, EK::Deref(x), u, x.span), u);
            }
        }
        (x, t)
    }
    fn op_result(&mut self, op: BinOp, t: Ty, u: Ty, at: Span) -> Ty {
        let tr = op_trait(op, false);
        let args = list(&[t, u]);
        self.cx.need(Pred::Trait(tr, args), at);
        self.cx.normal(mk(Kind::Proj(tr, kw::Output, args)), at)
    }
    fn place(&self, x: E<'a>) {
        if !crate::build::is_place(x) && !x.ty.has(ERROR) {
            error(x.span, "this isn't a place that something can be put in");
        }
    }
    fn assign(&mut self, a: L<Expr>, b: L<Expr>, at: Span) -> E<'a> {
        if let ExprKind::Tuple(_) | ExprKind::Array(_) | ExprKind::Underscore | ExprKind::Struct(..) = a.kind {
            let x = self.expr(b, Nothing);
            if let ExprKind::Underscore = a.kind {
                let p = self.nodes.keep(Pat { kind: PK::Wild, ty: x.ty, span: at });
                return ex(self.nodes, EK::Block(self.nodes.all(&vec![St::Let(p, Some(x), None, None, at)]), None), Ty::unit(), at);
            }
            let mut later = vec![];
            let names = self.names.len();
            let p = self.taken_apart(a, x.ty, &mut later);
            self.names.truncate(names);
            let mut stmts = vec![St::Let(p, Some(x), None, None, at)];
            stmts.extend(later.into_iter().map(St::Expr));
            return ex(self.nodes, EK::Block(self.nodes.all(&stmts), None), Ty::unit(), at);
        }
        let x = self.expr(a, Nothing);
        let x = self.reached_to_change_it(x);
        self.place(x);
        let y = self.coerce_to(b, x.ty);
        ex(self.nodes, EK::Assign(x, y), Ty::unit(), at)
    }
    fn taken_apart(&mut self, a: L<Expr>, ty: Ty, later: &mut Vec<E<'a>>) -> Pt<'a> {
        let at = a.span;
        let mut ty = self.known(ty);
        if let (ExprKind::Tuple(all), true) = (a.kind, self.cx.unknown(ty)) {
            let t = Ty::tuple(&self.cx.fresh_args(all.len()));
            self.cx.unify(ty, t);
            ty = t;
        }
        match (a.kind, *ty) {
            (ExprKind::Paren(a), _) => self.taken_apart(a, ty, later),
            (ExprKind::Underscore, _) => self.nodes.keep(Pat { kind: PK::Wild, ty, span: at }),
            (ExprKind::Tuple(all), Kind::Tuple(l)) if all.len() == l.len() => {
                let f = all.iter().zip(l).enumerate().map(|(i, (a, t))| (i as u32, self.taken_apart(a, *t, later))).collect::<Vec<_>>();
                self.nodes.keep(Pat { kind: PK::Fields(0, self.nodes.all(&f)), ty, span: at })
            }
            (ExprKind::Array(all), Kind::Array(t, _)) => {
                let f = all.iter().map(|a| *self.taken_apart(a, t, later)).collect::<Vec<_>>();
                self.nodes.keep(Pat { kind: PK::Slice(self.nodes.all(&f), None, &[]), ty, span: at })
            }
            _ => {
                let x = self.expr(a, Nothing);
                let x = self.reached_to_change_it(x);
                self.place(x);
                let n = self.declare(Name { sym: sym("part"), expansion: ast::ONLY_THE_COMPILER_WROTE_IT, span: at }, ty, false);
                let y = ex(self.nodes, EK::Local(n), ty, at);
                let y = self.coerce(y, x.ty);
                later.push(ex(self.nodes, EK::Assign(x, y), Ty::unit(), at));
                self.nodes.keep(Pat { kind: PK::Bind { local: n, by_ref: None, sub: None }, ty, span: at })
            }
        }
    }
    fn label(&mut self, name: Option<Name>, want: Want, is_loop: bool) -> u32 {
        let id = self.next_label;
        self.next_label += 1;
        let ty = if let Is(t) = want { Some(t) } else { None };
        self.labels.push(Label { name: name.map(|n| (n.sym, n.expansion)), id, ty, want, broken: false, is_loop });
        id
    }
    fn find_label(&mut self, name: Option<Name>, value: bool, at: Span) -> Option<usize> {
        let found = match name {
            Some(n) => self.labels.iter().rposition(|l| l.name == Some((n.sym, n.expansion))),
            None => self.labels.iter().rposition(|l| l.is_loop),
        };
        let _ = value;
        if found.is_none() {
            error(at, "there is no loop here to leave");
        }
        found
    }
    fn for_loop(&mut self, p: L<ast::Pat>, of: E<'a>, b: L<ast::Block>, label: Option<Name>, at: Span) -> E<'a> {
        let (into, iter) = (t_into_iterator(), t_iterator());
        let t = self.known(of.ty);
        let args = list(&[t]);
        self.cx.need(Pred::Trait(into, args), of.span);
        let it = self.cx.normal(mk(Kind::Proj(into, kw::IntoIter, args)), of.span);
        let item = self.cx.normal(mk(Kind::Proj(iter, kw::Item, list(&[it]))), of.span);
        self.settle();
        let names = self.names.len();
        let n = self.declare(Name { sym: sym("iter"), expansion: ast::ONLY_THE_COMPILER_WROTE_IT, span: at }, it, true);
        let start = trait_(into).fns.iter().find(|f| f.0 == kw::into_iter).unwrap().1;
        let next = trait_(iter).fns.iter().find(|f| f.0 == kw::next).unwrap().1;
        let made = ex(self.nodes, EK::Call(ex(self.nodes, EK::Fn(None), mk(Kind::FnDef(start, args)), at), self.nodes.all(&vec![of])), it, at);
        let me = ex(self.nodes, EK::Ref(true, ex(self.nodes, EK::Local(n), it, at)), it.refer(true), at);
        let some = mk(Kind::Adt(a_option(), list(&[item])));
        let call = ex(self.nodes, EK::Call(ex(self.nodes, EK::Fn(None), mk(Kind::FnDef(next, list(&[it]))), at), self.nodes.all(&vec![me])), some, at);
        let id = self.label(label, Nothing, true);
        self.labels.last_mut().unwrap().ty = Some(Ty::unit());
        let dead = self.is_never_reached;
        let pat = self.pattern(p, item);
        let x = self.block(b, Is(Ty::unit()));
        let x = self.coerce(x, Ty::unit());
        self.labels.pop();
        self.is_never_reached = dead;
        self.names.truncate(names);
        let (no, yes) = self.option_variants();
        let end = ex(self.nodes, EK::NeverEnds(ex(self.nodes, EK::Break(id, None), Ty::never(), at)), Ty::unit(), at);
        let arms = vec![
            Arm { pat: self.nodes.keep(Pat { kind: PK::Fields(no, &[]), ty: some, span: at }), guard: None, body: end },
            Arm { pat: self.nodes.keep(Pat { kind: PK::Fields(yes, self.nodes.all(&vec![(0, pat)])), ty: some, span: at }), guard: None, body: x },
        ];
        let body = ex(self.nodes, EK::Match(call, self.nodes.all(&arms)), Ty::unit(), at);
        let bind = self.nodes.keep(Pat { kind: PK::Bind { local: n, by_ref: None, sub: None }, ty: it, span: at });
        // WHY: in `for x in f().iter()`, what `f` returns has to last until the end. It does in a `match`, and wouldn't in a `let`.
        ex(self.nodes, EK::Match(made, self.nodes.all(&vec![Arm { pat: bind, guard: None, body: ex(self.nodes, EK::Loop(id, body), Ty::unit(), at) }])), Ty::unit(), at)
    }
    fn option_variants(&self) -> (u32, u32) {
        let find = |n| adt(a_option()).variants.iter().position(|v| v.name.sym == n).unwrap() as u32;
        (find(kw::None_), find(kw::Some_))
    }
    fn question(&mut self, a: L<Expr>, at: Span) -> E<'a> {
        let x = self.expr(a, Nothing);
        let t = self.known(x.ty);
        let ret = self.known(self.ret);
        let bind = |c: &mut Self, ty: Ty| {
            let n = c.declare(Name { sym: sym("value"), expansion: ast::ONLY_THE_COMPILER_WROTE_IT, span: at }, ty, false);
            c.names.pop();
            (self.nodes.keep(Pat { kind: PK::Bind { local: n, by_ref: None, sub: None }, ty, span: at }), ex(self.nodes, EK::Local(n), ty, at))
        };
        let Kind::Adt(d, args) = *t else {
            if !t.has(ERROR) {
                let t = self.cx.full(t);
                error(at, format!("`?` needs an `Option` or a `Result`, but this is `{t}`"));
            }
            return ex(self.nodes, EK::Error, Ty::error(), at);
        };
        if d == a_option() {
            let u = self.cx.fresh();
            let of = mk(Kind::Adt(d, list(&[u])));
            self.same(at, of, ret);
            let (no, yes) = self.option_variants();
            let (p, v) = bind(self, args[0]);
            let out = ex(self.nodes, EK::Return(Some(ex(self.nodes, EK::Adt(d, no, &[], None), ret, at))), Ty::never(), at);
            let arms = vec![
                Arm { pat: self.nodes.keep(Pat { kind: PK::Fields(yes, self.nodes.all(&vec![(0, &*p)])), ty: t, span: at }), guard: None, body: v },
                Arm { pat: self.nodes.keep(Pat { kind: PK::Fields(no, &[]), ty: t, span: at }), guard: None, body: self.never_ends(out, args[0], at) },
            ];
            return ex(self.nodes, EK::Match(x, self.nodes.all(&arms)), args[0], at);
        }
        if d == a_result() {
            let (u, e) = (self.cx.fresh(), self.cx.fresh());
            let of = mk(Kind::Adt(d, list(&[u, e])));
            self.same(at, of, ret);
            let from = trait_(t_from()).fns[0].1;
            let given = list(&[e, args[1]]);
            self.cx.need(Pred::Trait(t_from(), given), at);
            let find = |n| adt(d).variants.iter().position(|v| v.name.sym == n).unwrap() as u32;
            let (ok, err) = (find(kw::Ok_), find(kw::Err_));
            let (p, v) = bind(self, args[0]);
            let (q, w) = bind(self, args[1]);
            let made = ex(self.nodes, EK::Call(ex(self.nodes, EK::Fn(None), mk(Kind::FnDef(from, given)), at), self.nodes.all(&vec![w])), e, at);
            let out = ex(self.nodes, EK::Return(Some(ex(self.nodes, EK::Adt(d, err, self.nodes.all(&vec![(0, made)]), None), ret, at))), Ty::never(), at);
            let arms = vec![
                Arm { pat: self.nodes.keep(Pat { kind: PK::Fields(ok, self.nodes.all(&vec![(0, &*p)])), ty: t, span: at }), guard: None, body: v },
                Arm { pat: self.nodes.keep(Pat { kind: PK::Fields(err, self.nodes.all(&vec![(0, &*q)])), ty: t, span: at }), guard: None, body: self.never_ends(out, args[0], at) },
            ];
            return ex(self.nodes, EK::Match(x, self.nodes.all(&arms)), args[0], at);
        }
        let t = self.cx.full(t);
        error(at, format!("`?` needs an `Option` or a `Result`, but this is `{t}`"));
        ex(self.nodes, EK::Error, Ty::error(), at)
    }

    fn call(&mut self, f: L<Expr>, args: ast::Ls<Expr>, want: Want, at: Span) -> E<'a> {
        let mut x = self.expr(f, Nothing);
        for _ in 0..10 {
            let t = self.known(x.ty);
            match *t {
                Kind::FnDef(..) | Kind::Fn(..) => {
                    let (params, ret) = self.cx.call_sig(t).unwrap();
                    if matches!(*t, Kind::FnDef(f, _) if needs_unsafe_to_be_called(f)) || matches!(*t, Kind::Fn(h, ..) if h.risky) {
                        self.risky(at, "an unsafe function");
                    }
                    if let (Kind::FnDef(f, _), [one], true) = (*t, args, crate::parse::is_for_scripts()) {
                        let instead = if as_ctor(f).is_none() { crate::js::shared_instead(f) } else { None };
                        if let (Some("format" | "told"), ExprKind::Format(pieces, all)) = (instead, &one.kind) {
                            if let Some(made) = self.joined(pieces, all, ret, at) {
                                return made;
                            }
                        }
                    }
                    let xs = self.arguments(params, ret, args, want, at);
                    let made = ex(self.nodes, EK::Call(x, self.nodes.all(&xs)), ret, at);
                    return match (x.kind, *t) {
                        (EK::Fn(said), Kind::FnDef(f, _)) if as_ctor(f).is_some() => with_written_args(self.nodes, ex(self.nodes, made.kind, self.known(ret), at), said),
                        _ => made,
                    };
                }
                Kind::Closure(..) => {
                    let (params, ret) = self.cx.call_sig(t).unwrap();
                    let xs = self.arguments(params, ret, args, want, at);
                    return ex(self.nodes, EK::CallByTrait(x, self.nodes.all(&xs)), ret, at);
                }
                Kind::Error => {
                    args.iter().for_each(|a| { self.expr(a, Nothing); });
                    return ex(self.nodes, EK::Error, Ty::error(), at);
                }
                Kind::Param(..) | Kind::Opaque(..) | Kind::Proj(..) | Kind::Dyn(_) | Kind::Infer(_) => {
                    let given = self.cx.fresh();
                    let of = list(&[t, given]);
                    let once = t_fn_once();
                    if let Has::Yes(how) = self.cx.has(once, of) {
                        self.cx.confirm(once, of, how, at);
                        let ret = self.cx.normal(mk(Kind::Proj(once, kw::Output, of)), at);
                        let Kind::Tuple(params) = *self.known(given) else { break };
                        let xs = self.arguments(params, ret, args, want, at);
                        let mut has = |t: u32| matches!(self.cx.has(t, of), Has::Yes(_));
                        if has(t_fn_mut()) && !has(t_fn()) {
                            x = self.reached_to_change_it(x);
                        }
                        return ex(self.nodes, EK::CallByTrait(x, self.nodes.all(&xs)), ret, at);
                    }
                }
                _ => {}
            }
            match self.what_it_leads_to(x) {
                Some(y) => x = y,
                None => break,
            }
        }
        let t = self.cx.full(x.ty);
        error(at, format!("`{t}` can't be called"));
        ex(self.nodes, EK::Error, Ty::error(), at)
    }
    fn field_of_live(&mut self, x: E<'a>, name: Name, at: Span) -> Option<E<'a>> {
        let (live, args) = match *self.known(x.ty) {
            Kind::Adt(a, args) => (a, args),
            _ => return None,
        };
        if adt(live).lang.is_none_or(|l| l.str() != "live") {
            return None;
        }
        let of = self.known(args[0]);
        let has = match *of {
            Kind::Tuple(l) => name.sym.str().parse::<usize>().is_ok_and(|i| i < l.len()),
            Kind::Adt(a, _) if adt(a).shape == Shape::Struct => adt(a).variants[0].fields.iter().any(|f| f.name == name.sym && can_see(f.public, self.module)),
            _ => false,
        };
        let part = has.then(|| (written(at, &format!("::web::literal({:?})", name.sym.str()), vec![]), written(at, &format!("|v| &v.{}", name.sym), vec![])))?;
        let seg = keep(ast::Seg { name: Name { sym: sym("part"), ..name }, args: None });
        let was = std::mem::replace(&mut self.in_unsafe, true);
        let x = self.method(x, seg, keep_all(vec![part.0, part.1]), Nothing, at);
        self.in_unsafe = was;
        Some(x)
    }
    fn call_by_name(&mut self, p: L<ast::Path>, given: ast::Ls<(Name, L<Expr>)>, want: Want, at: Span) -> E<'a> {
        let name = p.segs.last().unwrap().name.sym;
        let Ok((Def::Fn(f), _)) = resolve(self.module, p, Space::Values) else {
            error(at, format!("there is no function `{name}` that makes this tag"));
            return ex(self.nodes, EK::Error, Ty::error(), at);
        };
        let params: Vec<Sym> = func(f).ast.params.iter().map(|p| if let ast::PatKind::Bind { name, .. } = p.pat.kind { name.sym } else { kw::Empty }).collect();
        if let Some((n, _)) = given.iter().find(|g| !params.contains(&g.0.sym)) {
            error(n.span, format!("`{name}` isn't given a `{}`", n.sym));
            return ex(self.nodes, EK::Error, Ty::error(), at);
        }
        let mut args = vec![];
        for n in params {
            let of = func(f).ast.params.iter().find(|p| matches!(p.pat.kind, ast::PatKind::Bind { name, .. } if name.sym == n)).unwrap();
            match given.iter().find(|g| g.0.sym == n) {
                Some(g) => {
                    let around = if held_live(&of.ty).is_some_and(|t| is_named(t, "Option")) { "::web::live_or_none_from(|| $0)" } else if is_live(&of.ty) { "::web::live_from(|| $0)" } else if is_named(&of.ty, "Children") && n.str() != "children" { "::web::children(|| ::web::made($0))" } else { "" };
                    args.push(if around.is_empty() { *g.1 } else { written(g.1.span, around, vec![crate::parse::ParsedNode::Expr(g.1)]) })
                }
                None if can_be_left_out(&of.ty) => args.push(written(at, "::web::LeftOut::left_out()", vec![])),
                None => {
                    error(at, format!("`{name}` also needs `{n}`"));
                    return ex(self.nodes, EK::Error, Ty::error(), at);
                }
            }
        }
        let args = keep_all(args);
        let before = self.given_once.len();
        self.given_once.extend(args.iter().zip(func(f).ast.params).filter(|(_, p)| !is_live(&p.ty)).map(|(a, p)| (a as *const Expr, if let ast::PatKind::Bind { name, .. } = p.pat.kind { name.sym } else { kw::Empty })));
        let x = self.call(keep(Expr { kind: ExprKind::Path(p), span: at }), args, want, at);
        self.given_once.truncate(before);
        x
    }
    fn arguments(&mut self, params: Tys, ret: Ty, args: ast::Ls<Expr>, want: Want, at: Span) -> Vec<E<'a>> {
        if params.len() != args.len() {
            error(at, format!("this takes {} arguments, and not {}", params.len(), args.len()));
            args.iter().for_each(|a| { self.expr(a, Nothing); });
            return vec![];
        }
        let mut hints: Vec<Ty> = params.to_vec();
        if let Is(w) = want {
            let w = self.cx.look(w);
            // WHY: `&T` that has to become `&str` is likely a `&&str` or `&String`, because a `T` has a size.
            let reached = match (*w, *self.cx.look(ret)) {
                (Kind::Ref(_, w), Kind::Ref(_, r)) => {
                    self.cx.unknown(r) && matches!(*self.cx.look(w), Kind::Str | Kind::Slice(_))
                }
                _ => false,
            };
            if !reached && !self.cx.unknown(w) && ret.has(INFER) && self.cx.full(ret).has(INFER) {
                self.settle();
                let first = self.cx.vars.len() as u32;
                let found = self.cx.try_and_undo(|c| {
                    if !c.unify(ret, w) {
                        return None;
                    }
                    Some(params.iter().map(|p| c.full(*p)).collect::<Vec<_>>())
                });
                if let Some(found) = found {
                    // WHY: unknown types that were made during the attempt are gone with it, so each gets a new one.
                    let mut new: Vec<(u32, Ty)> = vec![];
                    hints = found
                        .iter()
                        .map(|t| {
                            t.fold(&mut |t| match *t {
                                Kind::Infer(n) if n >= first => Some(match new.iter().find(|x| x.0 == n) {
                                    Some(x) => x.1,
                                    None => {
                                        let v = self.cx.fresh();
                                        new.push((n, v));
                                        v
                                    }
                                }),
                                _ => None,
                            })
                        })
                        .collect();
                }
            }
        }
        let mut out: Vec<Option<E<'a>>> = vec![None; args.len()];
        // WHY: closures come last, because the others can say what they are given.
        for closures in [false, true] {
            if closures {
                if !args.iter().any(is_closure) {
                    break;
                }
            }
            if params.iter().any(|p| self.cx.full(*p).has(INFER)) {
                self.settle();
            }
            for (i, a) in args.iter().enumerate() {
                if is_closure(a) != closures {
                    continue;
                }
                let (hint, formal) = (hints[i], params[i]);
                if hint == formal {
                    out[i] = Some(self.coerce_to(a, formal));
                    continue;
                }
                let x = self.expr(a, Is(hint));
                let x = self.try_coerce(x, hint).unwrap_or(x);
                out[i] = Some(self.coerce(x, formal));
            }
        }
        out.into_iter().map(|x| x.unwrap()).collect()
    }
    fn method(&mut self, x: E<'a>, seg: &'static ast::Seg, args: ast::Ls<Expr>, want: Want, at: Span) -> E<'a> {
        let name = seg.name.sym;
        let mut steps = vec![x];
        while steps.len() < 12 {
            match self.what_it_leads_to(steps.last().unwrap()) {
                Some(y) => steps.push(y),
                None => break,
            }
        }
        let last = *steps.last().unwrap();
        let end = self.known(last.ty);
        if self.cx.unknown(end) {
            error(at, format!("the type before `.{name}` has to be known here"));
            args.iter().for_each(|a| { self.expr(a, Nothing); });
            return ex(self.nodes, EK::Error, Ty::error(), at);
        }
        let mut tries: Vec<(E<'a>, Ty, bool)> = steps.iter().map(|s| (*s, self.cx.look(s.ty), false)).collect();
        if let Kind::Array(t, _) = *end {
            tries.push((last, t.slice(), true));
        }
        for (place, t, unsize) in tries {
            if t.has(ERROR) {
                args.iter().for_each(|a| { self.expr(a, Nothing); });
                return ex(self.nodes, EK::Error, Ty::error(), at);
            }
            for how in [None, Some(false), Some(true)] {
                let target = match how {
                    None if unsize => continue,
                    None => t,
                    Some(m) => t.refer(m),
                };
                let Some((f, outer)) = self.method_that_takes_exactly(target, t, name, at) else { continue };
                let me = match how {
                    None => match *t {
                        Kind::Ref(true, u) => {
                            let p = self.reached_to_change_it(place);
                            ex(self.nodes, EK::Ref(true, ex(self.nodes, EK::Deref(p), u, at)), t, at)
                        }
                        _ => place,
                    },
                    Some(m) => {
                        let p = if m { self.reached_to_change_it(place) } else { place };
                        let r = ex(self.nodes, EK::Ref(m, p), p.ty.refer(m), at);
                        if unsize { ex(self.nodes, EK::Unsize(r), t.refer(m), at) } else { r }
                    }
                };
                self.visible(func(f).public, name, at);
                if let (Some((param, around)), Kind::Adt(a, _)) = (self.is_given_once, *t) {
                    if around == self.in_closure && adt(a).lang.is_some_and(|l| l.str() == "live") && matches!(name.str(), "get" | "with" | "is_changing") {
                        error(at, format!("`{param}` is given only once, so it would stay what it is now. Make it a `Live<..>` in the component, or say that it may stay with `quietly(|| ..)`"));
                    }
                }
                let of = self.own_args(f, &outer, seg);
                let item = with_written_args(self.nodes, self.fn_item(f, of, at), self.said_own(f, None, outer.len(), seg));
                if func(f).ast.is_unsafe {
                    self.risky(at, "an unsafe function");
                }
                let (params, ret) = self.cx.call_sig(item.ty).unwrap();
                self.same(at, me.ty, params[0]);
                let xs = self.arguments(&params[1..], ret, args, want, at);
                let mut all = vec![me];
                all.extend(xs);
                return ex(self.nodes, EK::Call(item, self.nodes.all(&all)), ret, at);
            }
        }
        let t = self.cx.full(x.ty);
        error(at, format!("`{t}` has no method `{name}`"));
        args.iter().for_each(|a| { self.expr(a, Nothing); });
        ex(self.nodes, EK::Error, Ty::error(), at)
    }
    fn method_that_takes_exactly(&mut self, target: Ty, bare: Ty, name: Sym, at: Span) -> Option<(u32, Vec<Ty>)> {
        let mut heads: Vec<Head> = vec![];
        let mut add = |c: &Self, t: Ty| {
            let t = c.cx.look(t);
            match c.cx.var_of(t) {
                Some(Var::Int) => heads.push(Head::Int(Int::I32)),
                Some(Var::Float) => heads.push(Head::Float(64)),
                _ => heads.push(head_of(t)),
            }
        };
        add(self, target);
        match *target {
            Kind::Ref(_, t) => add(self, t),
            Kind::Adt(_, [t, ..]) => add(self, *t),
            _ => {}
        }
        for h in heads {
            if h == Head::Any {
                continue;
            }
            for (i, f) in inherent(h, name) {
                if !func(*f).ast.first_param_is_self {
                    continue;
                }
                let made = self.cx.try_and_undo_if_it_fails(|c| {
                    let made = c.fresh_args(impl_(*i).generics.names.len());
                    let own = c.fresh_args(fn_generics(*f).names.len() - made.len());
                    let all = [&made[..], &own].concat();
                    let me = c.normal(sig(*f).params[0].subst(&all), at);
                    if !c.unify(me, target) {
                        return None;
                    }
                    let fits = impl_preds(*i).iter().all(|p| c.try_and_undo(|c| c.holds(p.subst(&made))) != Has::No);
                    fits.then_some(made)
                });
                if made.is_some() {
                    return made.map(|m| (*f, m));
                }
            }
        }
        let scope = traits_with_methods_that_can_be_called_in(self.module);
        // WHY: as in Rust, inside an impl the methods of its trait can be called without a `use` for it.
        let here = match self.owner {
            Owner::Impl(i) => impl_trait(i).map(|t| t.0),
            _ => None,
        };
        let mut found: Vec<(u32, u32, bool, bool)> = vec![];
        for (tr, f) in traits_with(name) {
            if !func(*f).ast.first_param_is_self {
                continue;
            }
            let own = matches!(*bare, Kind::Param(..) | Kind::Dyn(_) | Kind::Opaque(..) | Kind::Proj(..));
            if !scope.contains(tr) && !own && here != Some(*tr) {
                continue;
            }
            let n = trait_(*tr).generics.names.len();
            let more = fn_generics(*f).names.len() - n;
            let h = self.cx.try_and_undo(|c| {
                let args = c.fresh_args(n);
                let own = c.fresh_args(more);
                let me = sig(*f).params[0].subst(&[&args[..], &own].concat());
                if !c.unify(me, target) {
                    return Has::No;
                }
                c.has(*tr, list(&args))
            });
            let given = matches!(h, Has::Yes(From::Given(_)));
            match h {
                Has::Yes(_) => found.push((*tr, *f, true, given)),
                Has::Maybe => found.push((*tr, *f, false, false)),
                Has::No => {}
            }
        }
        if found.len() > 1 && found.iter().any(|f| f.3) {
            found.retain(|f| f.3);
        }
        if found.len() > 1 && found.iter().any(|f| f.2) {
            found.retain(|f| f.2);
        }
        if found.len() > 1 {
            let inside: Vec<_> = found.iter().filter(|f| scope.contains(&f.0)).copied().collect();
            if !inside.is_empty() {
                found = inside;
            }
        }
        if found.len() > 1 && found.iter().any(|f| here == Some(f.0)) {
            found.retain(|f| here == Some(f.0));
        }
        if found.len() > 1 {
            let names: Vec<&str> = found.iter().map(|f| trait_(f.0).name.sym.str()).collect();
            error(at, format!("`{name}` can be of any of these traits: {}", names.join(", ")));
        }
        let (tr, f, ..) = *found.first()?;
        let n = trait_(tr).generics.names.len();
        let args = self.cx.fresh_args(n);
        let own = self.cx.fresh_args(fn_generics(f).names.len() - n);
        let me = sig(f).params[0].subst(&[&args[..], &own].concat());
        self.cx.unify(me, target);
        Some((f, args))
    }
    fn field(&mut self, x: E<'a>, name: Name, at: Span) -> E<'a> {
        let mut place = x;
        for _ in 0..12 {
            let t = self.known(place.ty);
            match *t {
                Kind::Tuple(l) => {
                    if let Some(i) = name.sym.str().parse::<usize>().ok().filter(|i| *i < l.len()) {
                        return ex(self.nodes, EK::Field(place, i as u32), l[i], at);
                    }
                }
                Kind::Adt(a, args) if adt(a).shape != Shape::Enum => {
                    let fields = &adt(a).variants[0].fields;
                    if let Some(i) = fields.iter().position(|f| f.name == name.sym) {
                        if can_see(fields[i].public, self.module) {
                            if adt(a).shape == Shape::Union {
                                self.risky(at, "a field of a union");
                            }
                            let ty = self.cx.normal(field_types(a)[0][i].subst(args), at);
                            return ex(self.nodes, EK::Field(place, i as u32), ty, at);
                        }
                    }
                }
                _ => {}
            }
            match self.what_it_leads_to(place) {
                Some(y) => place = y,
                None => break,
            }
        }
        let t = self.cx.full(x.ty);
        if !t.has(ERROR) {
            error(at, format!("`{t}` has no field `{}` that can be used here", name.sym));
        }
        ex(self.nodes, EK::Error, Ty::error(), at)
    }
    fn index(&mut self, a: L<Expr>, i: L<Expr>, at: Span) -> E<'a> {
        let x = self.expr(a, Nothing);
        let y = self.expr(i, Nothing);
        let it = self.known(y.ty);
        let whole = *it == Kind::Int(Int::Usize) || self.cx.var_of(it) == Some(Var::Int);
        let mut place = x;
        for _ in 0..12 {
            let t = self.known(place.ty);
            match *t {
                Kind::Array(e, _) | Kind::Slice(e) if whole => {
                    self.cx.unify(it, Ty::usize());
                    return ex(self.nodes, EK::Index(place, y), e, at);
                }
                Kind::Array(e, _) => {
                    // WHY: an array has no impl of `Index` itself, so it's seen as a slice.
                    let r = ex(self.nodes, EK::Unsize(ex(self.nodes, EK::Ref(false, place), t.refer(false), at)), e.slice().refer(false), at);
                    let s = ex(self.nodes, EK::Deref(r), e.slice(), at);
                    let args = list(&[e.slice(), it]);
                    self.cx.need(Pred::Trait(t_index(), args), at);
                    let out = self.cx.normal(mk(Kind::Proj(t_index(), kw::Output, args)), at);
                    return ex(self.nodes, EK::IndexByTrait(false, s, y), out, at);
                }
                Kind::Error => return ex(self.nodes, EK::Error, t, at),
                _ => {
                    let args = list(&[t, it]);
                    let has = self.cx.try_and_undo(|c| c.has(t_index(), args));
                    if has != Has::No && !self.cx.unknown(t) {
                        self.cx.need(Pred::Trait(t_index(), args), at);
                        let out = self.cx.normal(mk(Kind::Proj(t_index(), kw::Output, args)), at);
                        self.settle();
                        return ex(self.nodes, EK::IndexByTrait(false, place, y), out, at);
                    }
                }
            }
            match self.what_it_leads_to(place) {
                Some(y) => place = y,
                None => break,
            }
        }
        let (t, it) = (self.cx.full(x.ty), self.cx.full(it));
        if !t.has(ERROR) {
            error(at, format!("`{t}` has nothing at a `{it}`"));
        }
        ex(self.nodes, EK::Error, Ty::error(), at)
    }
    fn struct_or_variant(&mut self, p: &ast::Path, space: Space) -> Option<(u32, u32, Tys, Option<&'static WrittenArgs>)> {
        let found = self.find_struct_or_variant(p, space);
        if found.is_none() && !failed() {
            error(p.span, "this isn't something with fields");
        }
        found
    }
    fn find_struct_or_variant(&mut self, p: &ast::Path, space: Space) -> Option<(u32, u32, Tys, Option<&'static WrittenArgs>)> {
        let at = p.span;
        let segs = p.segs;
        let from_ty = |c: &mut Self, (t, said): (Ty, Ty), rest: &[ast::Seg]| {
            let t = c.cx.normal(t, at);
            let Kind::Adt(a, args) = *c.known(t) else { return None };
            match rest {
                [] if adt(a).shape != Shape::Enum => Some((a, 0, args, written_args_of(said))),
                [s] => adt(a).variants.iter().position(|v| v.name.sym == s.name.sym).map(|v| (a, v as u32, args, written_args_of(said))),
                _ => None,
            }
        };
        if p.of.is_some() {
            let t = self.type_prefix(p, segs.len());
            return from_ty(self, t, &[]);
        }
        if segs[0].name.sym == kw::Self_ {
            let me = (self.me?, self.said_me());
            if segs.len() == 1 {
                return from_ty(self, me, &[]);
            }
            if let Some(found) = from_ty(self, me, &segs[1..]) {
                return Some(found);
            }
            let t = self.type_prefix(p, segs.len());
            return from_ty(self, t, &[]);
        }
        match resolve(self.module, p, space) {
            Ok((Def::Variant(a, v) | Def::Ctor(a, v), n)) if n == segs.len() => {
                let is_enum = adt(a).shape == Shape::Enum;
                let given = segs[n - 1].args.or(if n > 1 && is_enum { segs[n - 2].args } else { None });
                let args = self.written_args(&adt(a).generics, None, given, at);
                let said = self.said_args(&adt(a).generics, None, vec![], vec![], given, at);
                Some((a, v, args, said))
            }
            Ok((_, n)) => {
                let t = self.type_prefix(p, n);
                from_ty(self, t, &segs[n..])
            }
            Err(why) => {
                error(at, why);
                None
            }
        }
    }
    fn structure(&mut self, p: L<ast::Path>, fields: ast::Ls<(Name, L<Expr>)>, base: Option<L<Expr>>, want: Want, at: Span) -> E<'a> {
        let Some((a, v, args, said)) = self.struct_or_variant(p, Space::Types) else {
            fields.iter().for_each(|f| { self.expr(f.1, Nothing); });
            return ex(self.nodes, EK::Error, Ty::error(), at);
        };
        let ty = mk(Kind::Adt(a, args));
        if let Some(w) = want.ty() {
            if let Kind::Adt(b, _) = *self.cx.look(w) {
                if a == b && !args.is_empty() && self.cx.is_sized(w) {
                    self.cx.try_and_undo_if_it_fails(|c| c.unify(ty, w).then_some(()));
                }
            }
        }
        let it = &adt(a).variants[v as usize];
        let mut out: Vec<(u32, E<'a>)> = vec![];
        for (name, e) in fields {
            let Some(i) = it.fields.iter().position(|f| f.name == name.sym) else {
                error(name.span, format!("`{}` has no field `{}`", it.name.sym, name.sym));
                self.expr(e, Nothing);
                continue;
            };
            if adt(a).shape != Shape::Enum {
                self.visible(it.fields[i].public, name.sym, name.span);
            }
            if out.iter().any(|x| x.0 == i as u32) {
                error(name.span, "this field is here twice");
            }
            let t = self.cx.normal(field_types(a)[v as usize][i].subst(args), at);
            out.push((i as u32, self.coerce_to(e, t)));
        }
        let base = base.map(|b| self.coerce_to(b, ty));
        if base.is_some() && adt(a).shape != Shape::Enum {
            it.fields.iter().filter(|f| !out.iter().any(|x| it.fields[x.0 as usize].name == f.name)).for_each(|f| self.visible(f.public, f.name, at));
        }
        if adt(a).shape == Shape::Union && out.len() != 1 {
            error(at, "a union has a value for one of its fields");
        }
        if base.is_none() && adt(a).shape != Shape::Union {
            let missing: Vec<&str> = (0..it.fields.len()).filter(|i| !out.iter().any(|x| x.0 == *i as u32)).map(|i| it.fields[i].name.str()).collect();
            if !missing.is_empty() {
                error(at, format!("this needs a value for {}", missing.join(", ")));
            }
        }
        self.needs_what_the_type_asks_for(a, args, at);
        with_written_args(self.nodes, ex(self.nodes, EK::Adt(a, v, self.nodes.all(&out), base), ty, at), said)
    }
    fn closure(&mut self, c: L<ast::Closure>, want: Want, at: Span) -> E<'a> {
        let (mut params, mut ret): (Option<Vec<Ty>>, Option<Ty>) = (None, None);
        if let Some(w) = want.ty() {
            let w = self.cx.look(w);
            let mut say = |cx: &Infer, p: &Pred| match p {
                Pred::Trait(t, a) if [t_fn(), t_fn_mut(), t_fn_once()].contains(t) => {
                    if let Kind::Tuple(l) = *cx.look(a[1]) {
                        if params.is_none() {
                            params = Some(l.to_vec());
                        }
                    }
                }
                Pred::Proj(t, _, a, r) if *t == t_fn_once() => {
                    if let Kind::Tuple(l) = *cx.look(a[1]) {
                        params = Some(l.to_vec());
                    }
                    ret = Some(*r);
                }
                _ => {}
            };
            match *w {
                Kind::Infer(_) => {
                    for p in &self.cx.pending {
                        let me = match p.pred {
                            Pred::Trait(_, a) | Pred::Proj(_, _, a, _) => a[0],
                        };
                        if self.cx.look(me) == w {
                            say(&self.cx, &p.pred);
                        }
                    }
                }
                Kind::Dyn(b) => {
                    for b in b {
                        let args = list(&[&[w], b.args].concat());
                        say(&self.cx, &Pred::Trait(b.of, args));
                        for (n, t) in b.binds {
                            if let Some((o, args)) = owner_of_type(b.of, args, *n) {
                                say(&self.cx, &Pred::Proj(o, *n, args, *t));
                            }
                        }
                    }
                }
                Kind::Fn(_, l, r) => {
                    params = Some(l.to_vec());
                    ret = Some(r);
                }
                _ => {}
            }
        }
        let params = params.filter(|p| p.len() == c.params.len());
        let id = noted::next_closure(at);
        self.closures.push(ClosureBody { id, params: vec![], ret: Ty::unit(), written_types_with_lives: vec![], body: self.unit(at), moves: c.moves, closure_around_or_0: self.in_closure, span: at });
        let n = self.closures.len();
        let around = std::mem::replace(&mut self.in_closure, n as u32);
        let (names, dead) = (self.names.len(), self.is_never_reached);
        let labels = std::mem::take(&mut self.labels);
        let mut tys = vec![];
        let mut pats = vec![];
        for (i, (p, t)) in c.params.iter().enumerate() {
            let known = params.as_ref().map(|l| self.cx.normal(l[i], at));
            let ty = match (t, known) {
                (Some(t), k) => {
                    let t = self.written_type(t);
                    if let Some(k) = k {
                        self.same(p.span, k, t);
                    }
                    t
                }
                (None, Some(k)) => k,
                (None, None) => self.cx.fresh(),
            };
            tys.push(ty);
            pats.push(self.pattern(p, ty));
        }
        self.closures[n - 1].written_types_with_lives = std::iter::once(&c.ret).chain(c.params.iter().map(|p| &p.1)).map(|t| t.and_then(|t| self.written_if_it_names_a_life(t))).collect();
        let ret = match (c.ret, ret) {
            (Some(t), _) => self.written_type(t),
            (None, Some(r)) => self.cx.normal(r, at),
            (None, None) => self.cx.fresh(),
        };
        let was = std::mem::replace(&mut self.ret, ret);
        let of = list(&tys);
        self.cx.sigs_of_open_closures.push((id, of, ret));
        let body = self.expr(c.body, Is(ret));
        let body = if self.cx.look(body.ty).is_never() && self.cx.unknown(ret) { self.never_ends(body, ret, at) } else { self.coerce(body, ret) };
        self.ret = was;
        self.names.truncate(names);
        self.labels = labels;
        self.is_never_reached = dead;
        self.in_closure = around;
        self.still_unknown.extend(tys.into_iter().chain([ret]).map(|t| (t, at)));
        let it = &mut self.closures[n - 1];
        (it.params, it.ret, it.body) = (pats, ret, body);
        ex(self.nodes, EK::Closure(n as u32 - 1), mk(Kind::Closure(id, self.args)), at)
    }
    // WHY: a script can put texts together by itself, so one that says nothing of how each value is written needs no form that is read while it runs.
    fn joined(&mut self, pieces: ast::Ls<ast::FormatPiece>, args: ast::Ls<Expr>, ret: Ty, at: Span) -> Option<E<'a>> {
        let mut form = String::new();
        let mut which = vec![];
        for p in pieces {
            match *p {
                ast::FormatPiece::Text(t) if !t.str().contains('\0') => form.push_str(t.str()),
                ast::FormatPiece::Arg { arg, how, flags: 0, fill: ' ', align: 0, width: ast::Count::None, precision: ast::Count::None } if how.str() == "Display" => {
                    form.push('\0');
                    which.push(arg);
                }
                _ => return None,
            }
        }
        // WHY: each is asked for once and in the order in which it's written, so it can only go there in that order too.
        if !which.iter().copied().eq(0..args.len()) {
            return None;
        }
        let std = crate_named(kw::std).unwrap();
        let Some((Def::Mod(fmt), _)) = find_in(std, sym("fmt"), Space::Types) else { panic!("no fmt") };
        let Some((Def::Fn(join), _)) = find_in(fmt, sym("joined"), Space::Values) else { panic!("no fmt::joined") };
        let Some((Def::Trait(display), _)) = find_in(fmt, sym("Display"), Space::Types) else { panic!("no fmt::Display") };
        let mut all: Vec<E<'a>> = vec![];
        for a in args {
            let mut x = self.expr(a, Nothing);
            if matches!(*self.known(x.ty), Kind::Str | Kind::Slice(_) | Kind::Dyn(_)) {
                x = ex(self.nodes, EK::Ref(false, x), x.ty.refer(false), at);
            }
            all.push(ex(self.nodes, EK::Ref(false, x), x.ty.refer(false), x.span));
            let write = self.fn_item(trait_(display).fns[0].1, list(&[x.ty]), x.span);
            all.push(write);
        }
        let tys: Vec<Ty> = all.iter().map(|x| x.ty).collect();
        let all = ex(self.nodes, EK::Tuple(self.nodes.all(&all)), Ty::tuple(&tys), at);
        let form = ex(self.nodes, EK::Str(sym(&form)), Ty::str().refer(false), at);
        let item = self.fn_item(join, list(&[all.ty, ret]), at);
        Some(ex(self.nodes, EK::Call(item, self.nodes.all(&vec![form, all])), ret, at))
    }
    fn format(&mut self, pieces: ast::Ls<ast::FormatPiece>, args: ast::Ls<Expr>, at: Span) -> E<'a> {
        let std = crate_named(kw::std).unwrap();
        let Some((Def::Mod(fmt), _)) = find_in(std, sym("fmt"), Space::Types) else { panic!("no fmt") };
        let Some((Def::Fn(make), _)) = find_in(fmt, sym("argument"), Space::Values) else { panic!("no fmt::argument") };
        let mut xs: Vec<E<'a>> = vec![];
        for a in args {
            let mut x = self.expr(a, Nothing);
            if matches!(*self.known(x.ty), Kind::Str | Kind::Slice(_) | Kind::Dyn(_)) {
                x = ex(self.nodes, EK::Ref(false, x), x.ty.refer(false), at);
            }
            xs.push(x);
        }
        let mut entries: Vec<(usize, Sym)> = vec![];
        let mut template: Vec<u8> = vec![];
        let mut entry = |arg: usize, how: Sym| match entries.iter().position(|e| *e == (arg, how)) {
            Some(i) => i as u8,
            None => {
                entries.push((arg, how));
                entries.len() as u8 - 1
            }
        };
        for p in pieces {
            match *p {
                ast::FormatPiece::Text(t) => {
                    for part in t.str().as_bytes().chunks(65535) {
                        template.push(0);
                        template.extend((part.len() as u16).to_le_bytes());
                        template.extend(part);
                    }
                }
                ast::FormatPiece::Arg { arg, how, flags: 0, fill: ' ', align: 0, width: ast::Count::None, precision: ast::Count::None } => {
                    template.extend([1, entry(arg, how)]);
                }
                ast::FormatPiece::Arg { arg, how, flags, fill, align, width, precision } => {
                    template.extend([2, entry(arg, how), flags as u8, align]);
                    template.extend((fill as u32).to_le_bytes());
                    for c in [width, precision] {
                        let (kind, n) = match c {
                            ast::Count::None => (0, 0),
                            ast::Count::Is(n) => (1, n),
                            ast::Count::Arg(a) => (2, entry(a, sym("count")) as usize),
                        };
                        template.push(kind);
                        template.extend((n as u32).to_le_bytes());
                    }
                }
            }
        }
        if entries.len() > 255 {
            error(at, "this is too much to format at once");
        }
        let mut made = vec![];
        for (arg, how) in entries {
            let x = xs[arg];
            let r = ex(self.nodes, EK::Ref(false, x), x.ty.refer(false), x.span);
            let write = if how.str() == "count" {
                self.same(x.span, x.ty, Ty::usize());
                let Some((Def::Fn(f), _)) = find_in(fmt, sym("no_format"), Space::Values) else { panic!("no fmt::no_format") };
                self.fn_item(f, &[], at)
            } else {
                let Some((Def::Trait(tr), _)) = find_in(fmt, how, Space::Types) else {
                    error(at, format!("there is no `{how}`"));
                    continue;
                };
                self.fn_item(trait_(tr).fns[0].1, list(&[x.ty]), x.span)
            };
            let item = self.fn_item(make, list(&[x.ty]), at);
            let (params, ret) = self.cx.call_sig(item.ty).unwrap();
            let write = self.coerce(write, params[1]);
            made.push(ex(self.nodes, EK::Call(item, self.nodes.all(&vec![r, write])), ret, at));
        }
        let one = mk(Kind::Adt(a_arg(), &[]));
        let n = made.len() as u64;
        let all = ex(self.nodes, EK::Array(self.nodes.all(&made)), one.array(n), at);
        let all = ex(self.nodes, EK::Unsize(ex(self.nodes, EK::Ref(false, all), all.ty.refer(false), at)), one.slice().refer(false), at);
        let u8s = Ty::int(Int::U8);
        let n = template.len() as u64;
        let t = sym(&template.iter().map(|b| *b as char).collect::<String>());
        let t = ex(self.nodes, EK::Unsize(ex(self.nodes, EK::Bytes(t), u8s.array(n).refer(false), at)), u8s.slice().refer(false), at);
        ex(self.nodes, EK::Adt(a_arguments(), 0, self.nodes.all(&vec![(0, t), (1, all)]), None), mk(Kind::Adt(a_arguments(), &[])), at)
    }

    fn pattern(&mut self, p: L<ast::Pat>, ty: Ty) -> Pt<'a> {
        let from = self.names.len();
        let p = self.pat(p, ty, None);
        self.no_name_twice(from);
        p
    }
    fn no_name_twice(&self, from: usize) {
        for (i, n) in self.names.iter().enumerate().skip(from) {
            if n.1 != u32::MAX && self.names[from..i].iter().any(|m| m.0 == n.0 && m.1 == n.1) {
                error(self.locals[n.2 as usize].span, format!("`{}` is already the name of something here", n.0));
            }
        }
    }
    fn pat(&mut self, p: L<ast::Pat>, ty: Ty, by_ref_because_behind_one: Option<bool>) -> Pt<'a> {
        let at = p.span;
        let make = |kind, ty| -> Pt<'a> { self.nodes.keep(Pat { kind, ty, span: at }) };
        let looks_through_refs = match p.kind {
            PatKind::Tuple(_) | PatKind::TupleStruct(..) | PatKind::Struct(..) | PatKind::Slice(_) => true,
            // WHY: a constant that is a reference itself is compared as one, so the pattern doesn't go through the reference.
            PatKind::Path(ref p) => !matches!(resolve(self.module, p, Space::Values), Ok((Def::Const(c), _)) if matches!(*const_ty(c), Kind::Ref(..))),
            PatKind::Bind { name, by_ref: None, mutable: false, sub: None } => match self.const_or_variant(name) {
                Some(Def::Const(c)) => !matches!(*const_ty(c), Kind::Ref(..)),
                d => d.is_some(),
            },
            PatKind::Lit(e) => !matches!(e.kind, ExprKind::Lit(Lit::Str(_) | Lit::ByteStr(_))),
            PatKind::Range(..) => true,
            _ => false,
        };
        if looks_through_refs {
            let t = self.known(ty);
            if let Kind::Ref(m, inner) = *t {
                let by_ref_because_behind_one = Some(by_ref_because_behind_one.unwrap_or(true) && m);
                let q = self.pat(p, inner, by_ref_because_behind_one);
                return make(PK::Deref(q), t);
            }
        }
        match p.kind {
            PatKind::Wild | PatKind::Rest => make(PK::Wild, ty),
            PatKind::Bind { by_ref, mutable, name, sub } => {
                if by_ref.is_none() && !mutable && sub.is_none() {
                    if let Some(d) = self.const_or_variant(name) {
                        return self.pat_def(d, ty, at);
                    }
                }
                let how = by_ref.or(if mutable { None } else { by_ref_because_behind_one });
                let t = how.map_or(ty, |m| ty.refer(m));
                let n = match self.names_from_another_side_of_or.iter().find(|x| x.0 == name.sym && x.1 == name.expansion) {
                    Some(x) => {
                        let n = x.2;
                        let old = self.locals[n as usize].ty;
                        self.same(at, t, old);
                        n
                    }
                    None => self.declare(name, t, mutable),
                };
                let sub = sub.map(|s| self.pat(s, ty, by_ref_because_behind_one));
                make(PK::Bind { local: n, by_ref: how, sub }, ty)
            }
            PatKind::Lit(e) => {
                let t = self.known(ty);
                let x = self.expr(e, Like(t));
                if let (EK::Bytes(s), Kind::Slice(_) | Kind::Array(..)) = (x.kind, self.behind(t)) {
                    let u8s = Ty::int(Int::U8);
                    let each = s.str().chars().map(|c| Pat { kind: PK::Is(ex(self.nodes, EK::IntCharOrBool(c as i128), u8s, at)), ty: u8s, span: at }).collect::<Vec<_>>();
                    let Kind::Ref(_, inner) = *t else {
                        self.same(at, x.ty, ty);
                        return make(PK::Wild, ty);
                    };
                    self.same(at, if matches!(*self.cx.look(inner), Kind::Slice(_)) { u8s.slice() } else { u8s.array(s.str().chars().count() as u64) }, inner);
                    return make(PK::Deref(make(PK::Slice(self.nodes.all(&each), None, &[]), inner)), t);
                }
                if let (EK::Str(_), Kind::Str) = (x.kind, *t) {
                    // WHY: the `str` itself is matched here, without the reference to it, so `x`, which is a `&str`, isn't of the same
                    // type.
                    return make(PK::Is(x), ty);
                }
                self.same(at, x.ty, ty);
                make(PK::Is(x), ty)
            }
            PatKind::Range(a, b, closed) => {
                let end = |c: &mut Self, e: Option<L<Expr>>| {
                    e.map(|e| {
                        let x = c.expr(e, Like(ty));
                        c.same(at, x.ty, ty);
                        x
                    })
                };
                let (x, y) = (end(self, a), end(self, b));
                let float = |x: E<'a>| match x.kind {
                    EK::Float(v) => Some(v),
                    EK::Neg(Ex { kind: EK::Float(v), .. }) => Some(-v),
                    _ => None,
                };
                if let Some(v) = x.or(y).and_then(float) {
                    let _ = v;
                    return make(PK::FloatRange { from: x.and_then(float), to: y.and_then(float), with_end: closed }, ty);
                }
                let number = |c: &Self, e: Option<L<Expr>>| {
                    e.map(|e| {
                        crate::konst::number(&c.scope(), e).unwrap_or_else(|at| {
                            error(at, "this has to be known when it's compiled");
                            0
                        })
                    })
                };
                make(PK::Range { from: number(self, a), to: number(self, b), with_end: closed }, ty)
            }
            PatKind::Ref(q, _) => {
                let t = self.known(ty);
                match *t {
                    Kind::Ref(_, inner) => {
                        let q = self.pat(q, inner, None);
                        make(PK::Deref(q), t)
                    }
                    // WHY: the pattern `&x` already went through a reference here, and that is the one that it names.
                    _ if by_ref_because_behind_one.is_some() => {
                        let q = self.pat(q, t, None);
                        make(q.kind, t)
                    }
                    _ => {
                        let inner = self.cx.fresh();
                        self.same(at, inner.refer(false), t);
                        let q = self.pat(q, inner, None);
                        make(PK::Deref(q), t)
                    }
                }
            }
            PatKind::Tuple(all) => {
                let rest = all.iter().position(|p| matches!(p.kind, PatKind::Rest));
                let t = self.known(ty);
                let l = match *t {
                    Kind::Tuple(l) if l.len() == all.len() || rest.is_some() && l.len() + 1 >= all.len() => l,
                    Kind::Infer(_) if rest.is_none() => {
                        let l = list(&self.cx.fresh_args(all.len()));
                        self.same(at, Ty::tuple(l), t);
                        l
                    }
                    _ => {
                        let l = list(&self.cx.fresh_args(all.len()));
                        self.same(at, Ty::tuple(l), t);
                        l
                    }
                };
                let f = self.pat_list(all, rest, l, by_ref_because_behind_one);
                make(PK::Fields(0, f), t)
            }
            PatKind::Path(path) => {
                if path.segs.len() == 1 && path.of.is_none() {
                    if let Some(d) = self.const_or_variant(path.segs[0].name) {
                        return self.pat_def(d, ty, at);
                    }
                }
                if let Ok((d @ (Def::Const(_) | Def::Ctor(..)), n)) = resolve(self.module, path, Space::Values) {
                    if n == path.segs.len() && path.of.is_none() && path.segs[0].name.sym != kw::Self_ {
                        return self.pat_def(d, ty, at);
                    }
                }
                let x = self.path(path, Nothing);
                self.same(at, x.ty, ty);
                match if let EK::OfWrittenType(x, _) = x.kind { x.kind } else { x.kind } {
                    EK::Adt(_, v, ..) => make(PK::Fields(v, &[]), ty),
                    _ => make(PK::Is(x), ty),
                }
            }
            PatKind::TupleStruct(path, all) => {
                let Some((a, v, args, _)) = self.struct_or_variant(path, Space::Values) else {
                    all.iter().for_each(|p| { self.pat(p, Ty::error(), by_ref_because_behind_one); });
                    return make(PK::Wild, ty);
                };
                self.same(at, mk(Kind::Adt(a, args)), ty);
                let it = &adt(a).variants[v as usize];
                if it.fields.first().is_some_and(|f| f.name != unnamed_field(0)) {
                    error(at, format!("the fields of `{}` have names, so it's `{} {{ .. }}`", it.name.sym, it.name.sym));
                    all.iter().for_each(|p| { self.pat(p, Ty::error(), by_ref_because_behind_one); });
                    return make(PK::Wild, ty);
                }
                let rest = all.iter().position(|p| matches!(p.kind, PatKind::Rest));
                let l: Vec<Ty> = field_types(a)[v as usize].iter().map(|t| self.cx.normal(t.subst(args), at)).collect();
                if rest.is_none() && l.len() != all.len() || rest.is_some() && l.len() + 1 < all.len() {
                    error(at, format!("`{}` has {} fields", it.name.sym, l.len()));
                    return make(PK::Wild, ty);
                }
                let f = self.pat_list(all, rest, list(&l), by_ref_because_behind_one);
                make(PK::Fields(v, f), ty)
            }
            PatKind::Struct(path, fields, rest) => {
                let Some((a, v, args, _)) = self.struct_or_variant(path, Space::Types) else {
                    fields.iter().for_each(|p| { self.pat(&p.1, Ty::error(), by_ref_because_behind_one); });
                    return make(PK::Wild, ty);
                };
                self.same(at, mk(Kind::Adt(a, args)), ty);
                let it = &adt(a).variants[v as usize];
                let mut out = vec![];
                for (name, p) in fields {
                    let Some(i) = it.fields.iter().position(|f| f.name == name.sym) else {
                        error(name.span, format!("`{}` has no field `{}`", it.name.sym, name.sym));
                        self.pat(p, Ty::error(), by_ref_because_behind_one);
                        continue;
                    };
                    if adt(a).shape != Shape::Enum {
                        self.visible(it.fields[i].public, name.sym, name.span);
                    }
                    if adt(a).shape == Shape::Union {
                        self.risky(name.span, "a field of a union");
                    }
                    let t = self.cx.normal(field_types(a)[v as usize][i].subst(args), at);
                    out.push((i as u32, self.pat(p, t, by_ref_because_behind_one)));
                }
                if !rest && out.len() < it.fields.len() {
                    error(at, "this leaves out fields, which needs `..`");
                }
                make(PK::Fields(v, self.nodes.all(&out)), ty)
            }
            PatKind::Slice(all) => {
                let t = self.known(ty);
                let of = match *t {
                    Kind::Slice(t) | Kind::Array(t, _) => t,
                    _ => {
                        self.mismatch(at, t, Ty::unit().slice());
                        Ty::error()
                    }
                };
                if let Kind::Array(_, n) = *t {
                    let open = all.iter().any(|p| matches!(p.kind, PatKind::Rest) || matches!(p.kind, PatKind::Bind { sub: Some(ast::Pat { kind: PatKind::Rest, .. }), .. }));
                    let count = all.len() as i128 - open as i128;
                    match *self.cx.look(n) {
                        Kind::Const(n) if n == count || open && n > count => {}
                        Kind::Infer(_) if !open => drop(self.cx.unify(n, Ty::konst(count))),
                        Kind::Error => {}
                        k => error(at, format!("this pattern is for {count} values, but there are {k:?}")),
                    }
                }
                let is_rest = |p: &ast::Pat| matches!(p.kind, PatKind::Rest) || matches!(p.kind, PatKind::Bind { sub: Some(ast::Pat { kind: PatKind::Rest, .. }), .. });
                let middle = all.iter().position(is_rest);
                let (before, after) = match middle {
                    Some(i) => (&all[..i], &all[i + 1..]),
                    None => (all, &[][..]),
                };
                let each = |c: &mut Self, l: &'static [ast::Pat]| self.nodes.all(&l.iter().map(|p| *c.pat(p, of, by_ref_because_behind_one)).collect::<Vec<_>>());
                let first = each(self, before);
                let rest = middle.map(|i| match all[i].kind {
                    PatKind::Bind { by_ref, mutable, name, .. } => {
                        let whole = match *t {
                            Kind::Array(e, n) => match *self.cx.look(n) {
                                Kind::Const(n) => e.array((n as u64).saturating_sub(all.len() as u64 - 1)),
                                _ => e.slice(),
                            },
                            _ => of.slice(),
                        };
                        let how = by_ref.or(by_ref_because_behind_one);
                        let n = self.declare(name, how.map_or(whole, |m| whole.refer(m)), mutable);
                        Some(&*self.nodes.keep(Pat { kind: PK::Bind { local: n, by_ref: how, sub: None }, ty: whole, span: at }))
                    }
                    _ => None,
                });
                let last = each(self, after);
                make(PK::Slice(first, rest, last), t)
            }
            PatKind::Or(all) => {
                let from = self.names.len();
                let mut out: Vec<Pat<'a>> = vec![*self.pat(&all[0], ty, by_ref_because_behind_one)];
                let outer = self.names_from_another_side_of_or.len();
                let own = self.names[from..].to_vec();
                self.names_from_another_side_of_or.extend(own);
                let names = |p: &Pat| {
                    let mut l = vec![];
                    crate::build::each_binding(p, &mut |n, _| l.push(n));
                    l.sort();
                    l.dedup();
                    l
                };
                let first = names(&out[0]);
                for p in &all[1..] {
                    let q = self.pat(p, ty, by_ref_because_behind_one);
                    if names(q) != first {
                        error(p.span, "each side of `|` has to have the same names");
                    }
                    out.push(*q);
                }
                self.names_from_another_side_of_or.truncate(outer);
                make(PK::Or(self.nodes.all(&out)), ty)
            }
        }
    }
    fn behind(&self, t: Ty) -> Kind {
        match *self.cx.look(t) {
            Kind::Ref(_, t) => *self.cx.look(t),
            k => k,
        }
    }
    fn pat_def(&mut self, d: Def, ty: Ty, at: Span) -> Pt<'a> {
        let kind = match d {
            Def::Ctor(a, v) => {
                let args = list(&self.cx.fresh_args(adt(a).generics.names.len()));
                self.same(at, mk(Kind::Adt(a, args)), ty);
                PK::Fields(v, &[])
            }
            Def::Const(c) => {
                let x = self.const_item(c, &[], at);
                self.same(at, x.ty, ty);
                PK::Is(x)
            }
            _ => PK::Wild,
        };
        self.nodes.keep(Pat { kind, ty, span: at })
    }
    fn pat_list(&mut self, all: ast::Ls<ast::Pat>, rest: Option<usize>, l: Tys, by_ref_because_behind_one: Option<bool>) -> &'a [(u32, Pt<'a>)] {
        let mut out = vec![];
        for (i, p) in all.iter().enumerate() {
            let at = match rest {
                Some(r) if i == r => continue,
                Some(r) if i > r => l.len() - (all.len() - i),
                _ => i,
            };
            out.push((at as u32, self.pat(p, l[at], by_ref_because_behind_one)));
        }
        self.nodes.all(&out)
    }
}

fn is_literal(e: L<Expr>) -> bool {
    match e.kind {
        ExprKind::Paren(a) | ExprKind::Neg(a) => is_literal(a),
        ExprKind::Lit(_) => true,
        _ => false,
    }
}
fn is_closure(e: &Expr) -> bool {
    match e.kind {
        ExprKind::Closure(_) => true,
        ExprKind::Paren(e) => is_closure(e),
        _ => false,
    }
}
fn can_be_left_out(t: &ast::Ty) -> bool {
    let of = held_live(t).unwrap_or(t);
    ["bool", "Option", "Children"].iter().any(|n| is_named(of, n))
}
fn held_live(t: &ast::Ty) -> Option<&ast::Ty> {
    let ast::TyKind::Path(p) = t.kind else { return None };
    match p.segs.last().filter(|_| is_live(t))?.args?.args.first() {
        Some(ast::GArg::Ty(t)) => Some(*t),
        _ => None,
    }
}
fn is_live(t: &ast::Ty) -> bool { is_named(t, "Live") }
fn is_named(t: &ast::Ty, name: &str) -> bool { matches!(t.kind, ast::TyKind::Path(p) if p.segs.last().is_some_and(|s| s.name.sym.str() == name)) }
fn written(at: Span, text: &str, nodes: Vec<crate::parse::ParsedNode>) -> Expr {
    crate::mac::SourceWithNodes { text: text.into(), nodes }.parser(at, false).expr().unwrap_or_else(|_| unreachable!("it was written here"))
}
fn binds_to_change(p: Pt) -> bool {
    match p.kind {
        PK::Bind { by_ref: how, sub, .. } => how == Some(true) || sub.is_some_and(binds_to_change),
        PK::Deref(p) => binds_to_change(p),
        PK::Fields(_, f) => f.iter().any(|f| binds_to_change(f.1)),
        PK::Slice(a, r, b) => a.iter().chain(b).any(|p| binds_to_change(p)) || r.flatten().is_some_and(binds_to_change),
        PK::Or(all) => all.iter().any(|p| binds_to_change(p)),
        _ => false,
    }
}
fn says_nothing(given: Option<&ast::GArgs>) -> bool {
    given.is_none_or(|g| g.args.is_empty())
}
fn castable(from: Ty, to: Ty) -> bool {
    if from == to || from.has(ERROR) || to.has(ERROR) || from.is_never() {
        return true;
    }
    match (*from, *to) {
        (Kind::Int(_) | Kind::Float(_), Kind::Int(_) | Kind::Float(_)) => true,
        (Kind::Bool | Kind::Char, Kind::Int(_)) => true,
        (Kind::Int(Int::U8), Kind::Char) => true,
        (Kind::Adt(a, _), Kind::Int(_)) => adt(a).shape == Shape::Enum && adt(a).variants.iter().all(|v| v.fields.is_empty()),
        (Kind::Ptr(..) | Kind::Fn(..) | Kind::FnDef(..), Kind::Int(_)) => true,
        (Kind::Int(_), Kind::Ptr(..)) => true,
        (Kind::Ptr(..) | Kind::Ref(..) | Kind::Fn(..) | Kind::FnDef(..), Kind::Ptr(..)) => true,
        _ => false,
    }
}
