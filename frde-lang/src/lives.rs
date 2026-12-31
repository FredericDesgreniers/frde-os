// WHY: the rest of the compiler does without lifetimes. Only `tables` asks for these, and gives them to the layer `lives`.
// WHY: a reference is `In(life, Ref(..))` and a `dyn` is `In(life, Dyn(..))`. What is generic over lifetimes has them behind its types.
use crate::{
    ast::{self, TyKind},
    defs::*,
    ty::*,
    util::*,
};
use std::cell::RefCell;

pub fn fixed() -> Ty {
    mk(Kind::At(Life::Static))
}

pub use frde_lives::Bounds;
fn bounds(types: usize, l: Lives, preds: Vec<Pred>) -> Bounds {
    Bounds { type_count: types, lives: l.names.into_inner(), preds, outlives: l.outlives.into_inner(), const_params: vec![] }
}

pub fn adt_lives(a: u32) -> usize {
    adt(a).generics.lives.len() + has_a_life_that_is_not_written(a) as usize
}
// WHY: in frde-lang, references in fields that don't name a lifetime share one more that isn't written.
fn has_a_life_that_is_not_written(a: u32) -> bool {
    static ALL: Memo<u32, bool> = Memo::new();
    if module(adt(a).module).rust {
        return false;
    }
    if let Some(b) = ALL.get(&a) {
        return b;
    }
    let mut seen = vec![a];
    let mut i = 0;
    let mut found = false;
    while i < seen.len() && !found {
        let it = adt(seen[i]);
        for f in it.variants.iter().flat_map(|v| &v.fields) {
            found |= leaves_out_a_life(f.ast, it, &mut seen);
        }
        i += 1;
    }
    ALL.put(a, found)
}
fn leaves_out_a_life(t: &ast::Ty, it: &Adt, may_need_one: &mut Vec<u32>) -> bool {
    let nameless = |l: Option<Sym>| l.is_none_or(|l| l.str() == "'_");
    match t.kind {
        TyKind::Ref(_, l, t) => nameless(l) || leaves_out_a_life(t, it, may_need_one),
        TyKind::Ptr(_, t) | TyKind::Slice(t) | TyKind::Array(t, _) => leaves_out_a_life(t, it, may_need_one),
        TyKind::Tuple(l) => l.iter().any(|t| leaves_out_a_life(t, it, may_need_one)),
        TyKind::Path(p) => {
            let args = p.segs.iter().filter_map(|s| s.args);
            for a in args.clone().flat_map(|a| a.args) {
                if let ast::GArg::Ty(t) = a {
                    if leaves_out_a_life(t, it, may_need_one) {
                        return true;
                    }
                }
            }
            if p.of.is_some() || p.segs.len() == 1 && it.generics.names.iter().any(|n| n.0 == p.segs[0].name.sym) {
                return false;
            }
            if let Ok((Def::Adt(a), _)) = quietly(|| resolve(it.module, p, Space::Types)) {
                let given = args.map(|a| a.lives.len()).sum::<usize>();
                if module(adt(a).module).rust {
                    return adt(a).generics.lives.len() > given;
                }
                if adt(a).generics.lives.len() > given {
                    return true;
                }
                // WHY: all lifetimes that it declares are written here, but it can still have the one that isn't.
                if adt(a).generics.lives.len() == given && !may_need_one.contains(&a) {
                    may_need_one.push(a);
                }
            }
            false
        }
        _ => false,
    }
}
fn adt_scope(a: u32) -> Lives {
    let g = &adt(a).generics;
    let l = Lives::new(&g.lives, Unnamed::No);
    if has_a_life_that_is_not_written(a) {
        let t = l.add();
        l.unnamed.set(Unnamed::Is(t));
    }
    l
}
pub fn adt_me(a: u32) -> Ty {
    let g = &adt(a).generics;
    let lives = (0..adt_lives(a)).map(|i| mk(Kind::Param(FIRST_LIFE_PARAM + i as u32, g.lives.get(i).copied().unwrap_or(kw::Under))));
    mk(Kind::Adt(a, list(&g.identity().iter().copied().chain(lives).collect::<Vec<_>>())))
}
pub fn field_types(a: u32) -> &'static Vec<Vec<Ty>> {
    static ALL: Memo<u32, &'static Vec<Vec<Ty>>> = Memo::new();
    ALL.get(&a).unwrap_or_else(|| {
        let it = adt(a);
        let l = adt_scope(a);
        let mut s = Scope::new(it.module, &it.generics);
        s.me = Some(adt_me(a));
        s.lives = Some(&l);
        ALL.put(a, keep(it.variants.iter().map(|v| v.fields.iter().map(|f| s.ty(f.ast)).collect()).collect()))
    })
}
pub fn adt_bounds(a: u32) -> &'static Bounds {
    static ALL: Memo<u32, &'static Bounds> = Memo::new();
    if let Some(b) = ALL.get(&a) {
        return b;
    }
    // WHY: types can have each other in them, so all that this one leads to are worked out together.
    let mut all = vec![a];
    let mut of: Map<u32, Bounds> = Map::default();
    of.insert(a, adt_bounds_as_written(a));
    loop {
        let mut changed = false;
        let mut i = 0;
        while i < all.len() {
            let b = all[i];
            i += 1;
            let mut new = vec![];
            for t in field_types(b).iter().flatten() {
                t.walk(&mut |t| match *t {
                    Kind::In(l, r) => {
                        if let Kind::Ref(_, x) = *r {
                            new.push((x, l));
                        }
                    }
                    Kind::Adt(c, args) if t.has(LIFE) => {
                        let it = of.entry(c).or_insert_with(|| {
                            all.push(c);
                            changed = true;
                            adt_bounds_as_written(c)
                        });
                        new.extend(it.outlives.iter().map(|(t, l)| (t.put(args, it.type_count), l.put(args, it.type_count))));
                    }
                    _ => {}
                });
            }
            let mine = &mut of.get_mut(&b).unwrap().outlives;
            for (t, l) in new {
                // WHY: this only says something about what the type is generic over: a type like `u8` lasts as long as anything.
                t.walk(&mut |t| {
                    let open = t.is_life() || matches!(*t, Kind::Param(..) | Kind::Proj(..));
                    if open && t != l && l != fixed_or(t, l) && !mine.contains(&(t, l)) {
                        mine.push((t, l));
                        changed = true;
                    }
                });
            }
        }
        if !changed {
            break;
        }
    }
    for (b, v) in of {
        ALL.put(b, keep(v));
    }
    ALL.get(&a).unwrap()
}
// WHY: a lifetime of a `for<..>` can be any, so to compare with one says nothing.
fn fixed_or(t: Ty, l: Ty) -> Ty {
    let any = |t: Ty| t.has(FOR);
    if any(t) || any(l) || t == fixed() { l } else { fixed() }
}
fn adt_bounds_as_written(a: u32) -> Bounds {
    let it = adt(a);
    let l = adt_scope(a);
    let mut out = vec![];
    {
        let mut s = Scope::new(it.module, &it.generics);
        s.lives = Some(&l);
        it.generics.ast.iter().for_each(|g| s.preds(g, &mut out));
    }
    bounds(it.generics.names.len(), l, out)
}

pub fn alias_ty(a: u32) -> Ty {
    static ALL: Memo<u32, Ty> = Memo::new();
    ALL.get(&a).unwrap_or_else(|| {
        let it = alias(a);
        let l = Lives::new(&it.generics.lives, Unnamed::No);
        let mut s = Scope::new(it.module, &it.generics);
        s.lives = Some(&l);
        ALL.put(a, s.ty(it.ast.ty.unwrap()))
    })
}
pub fn supers(t: u32) -> &'static Vec<Pred> {
    static ALL: Memo<u32, &'static Vec<Pred>> = Memo::new();
    ALL.get(&t).unwrap_or_else(|| {
        let it = trait_(t);
        let l = Lives::new(&it.generics.lives, Unnamed::No);
        let mut s = Scope::of(it.module, &it.generics, Owner::Trait(t));
        s.lives = Some(&l);
        let mut out = vec![];
        let me = s.me.unwrap();
        it.ast.supers.iter().for_each(|b| s.bound(b, me, &mut out));
        ALL.put(t, keep(out))
    })
}
pub fn trait_bounds(t: u32) -> &'static Bounds {
    static ALL: Memo<u32, &'static Bounds> = Memo::new();
    ALL.get(&t).unwrap_or_else(|| {
        let it = trait_(t);
        let l = Lives::new(&it.generics.lives, Unnamed::No);
        let mut out = vec![Pred::Trait(t, it.generics.identity_with_lives())];
        {
            let mut s = Scope::of(it.module, &it.generics, Owner::Trait(t));
            s.lives = Some(&l);
            s.preds(&it.ast.generics, &mut out);
            for n in it.ast.outlived {
                let life = s.ty(&ast::Ty { kind: TyKind::Ref(false, Some(*n), keep(ast::Ty { kind: TyKind::Tuple(&[]), span: it.name.span })), span: it.name.span });
                if let Kind::In(life, _) = *life {
                    l.outlives.borrow_mut().push((s.me.unwrap(), life));
                }
            }
        }
        ALL.put(t, keep(bounds(it.generics.names.len(), l, out)))
    })
}
pub fn own_lives_of_type(t: u32, name: Sym) -> &'static [Sym] {
    trait_(t).types.iter().find(|x| x.name == name).map_or(&[], |x| x.ast.generics.lives)
}
fn with_own(t: u32, name: Sym) -> Lives {
    Lives::new(&[&trait_(t).generics.lives, own_lives_of_type(t, name)].concat(), Unnamed::No)
}
pub fn type_bounds(t: u32, name: Sym) -> &'static Bounds {
    static ALL: Memo<(u32, Sym), &'static Bounds> = Memo::new();
    ALL.get(&(t, name)).unwrap_or_else(|| {
        let it = trait_(t);
        let l = with_own(t, name);
        let mut out = vec![];
        if let Some(a) = it.types.iter().find(|a| a.name == name) {
            let mut s = Scope::of(it.module, &it.generics, Owner::Trait(t));
            s.lives = Some(&l);
            let lives = l.names.borrow().iter().enumerate().map(|(i, n)| mk(Kind::Param(FIRST_LIFE_PARAM + i as u32, *n))).collect::<Vec<_>>();
            let me = mk(Kind::Proj(t, name, list(&[it.generics.identity(), &lives[..]].concat())));
            a.ast.bounds.iter().for_each(|b| s.bound(b, me, &mut out));
            a.ast.outlived.iter().for_each(|n| l.outlives.borrow_mut().push((me, l.life(Some(*n), it.name.span))));
        }
        ALL.put((t, name), keep(bounds(it.generics.names.len(), l, out)))
    })
}
pub fn outlives_that_a_type_asks_for(t: u32, name: Sym) -> &'static [(Ty, Ty)] {
    static ALL: Memo<(u32, Sym), &'static [(Ty, Ty)]> = Memo::new();
    ALL.get(&(t, name)).unwrap_or_else(|| {
        let it = trait_(t);
        let l = with_own(t, name);
        let mut s = Scope::of(it.module, &it.generics, Owner::Trait(t));
        s.lives = Some(&l);
        let all = it.types.iter().find(|a| a.name == name).map_or(&[][..], |a| a.ast.generics.outlives).iter().map(|(what, life)| {
            let what = match what {
                crate::ast::Outliver::Life(n) => l.life(Some(*n), it.name.span),
                crate::ast::Outliver::Ty(t) => s.ty(t),
            };
            (what, l.life(Some(*life), it.name.span))
        }).collect();
        ALL.put((t, name), keep_all(all))
    })
}
pub struct ImplIn {
    pub ty: Ty,
    pub of: Option<(u32, Tys)>,
    pub bounds: Bounds,
}
pub fn impl_in(i: u32) -> &'static ImplIn {
    static ALL: Memo<u32, &'static ImplIn> = Memo::new();
    ALL.get(&i).unwrap_or_else(|| {
        let it = impl_(i);
        let l = Lives::new(&it.generics.lives, Unnamed::OneMoreParam);
        let mut out = vec![];
        let (ty, of) = {
            let mut s = Scope::new(it.module, &it.generics);
            s.lives = Some(&l);
            let me = match it.ast.ty.kind {
                // WHY: in frde-lang, an impl for `dyn A` is for one with any lifetime, unless `A` says how long it lasts.
                TyKind::Dyn(b, None) if !module(it.module).rust => dyn_lasts_as_its_trait_says_or(s.dynamic(b, it.ast.ty.span), || l.add()),
                _ => s.ty(it.ast.ty),
            };
            s.me = Some(me);
            let of = impl_head(i).1.map(|(t, _)| {
                let p = it.ast.of.unwrap();
                (t, s.trait_args(t, Some(me), p.segs.last().unwrap().args, p.span))
            });
            s.preds(&it.ast.generics, &mut out);
            (me, of)
        };
        ALL.put(i, keep(ImplIn { ty, of, bounds: bounds(it.generics.names.len(), l, out) }))
    })
}
fn owner_scope<'a>(module: u32, g: &'a Generics, owner: Owner, l: &'a Lives) -> Scope<'a> {
    let mut s = Scope::of(module, g, owner);
    s.lives = Some(l);
    if let Owner::Impl(i) = owner {
        s.me = Some(impl_in(i).ty);
    }
    s
}
pub fn owner_lives(owner: Owner) -> &'static [Sym] {
    match owner {
        Owner::Impl(i) => &impl_in(i).bounds.lives,
        Owner::Trait(t) => &trait_(t).generics.lives,
        Owner::None => &[],
    }
}
fn the_one_around(n: usize) -> Unnamed {
    if n == 1 { Unnamed::Is(mk(Kind::Param(FIRST_LIFE_PARAM, kw::Under))) } else { Unnamed::No }
}
pub fn impl_type(i: u32, name: Sym) -> Option<Ty> {
    static ALL: Memo<(u32, Sym), Ty> = Memo::new();
    let it = impl_(i);
    let (_, a, _) = it.types.iter().find(|t| t.0 == name)?;
    Some(ALL.get(&(i, name)).unwrap_or_else(|| {
        let names = owner_lives(Owner::Impl(i));
        let l = Lives::new(&[names, a.generics.lives].concat(), the_one_around(names.len()));
        ALL.put((i, name), owner_scope(it.module, &it.generics, Owner::Impl(i), &l).ty(a.ty.unwrap()))
    }))
}
pub fn default_type(t: u32, name: Sym) -> Option<Ty> {
    let it = trait_(t);
    let d = it.types.iter().find(|x| x.name == name)?.ast.ty?;
    let l = with_own(t, name);
    Some(owner_scope(it.module, &it.generics, Owner::Trait(t), &l).ty(d))
}
pub fn const_ty(c: u32) -> Ty {
    static ALL: Memo<u32, Ty> = Memo::new();
    ALL.get(&c).unwrap_or_else(|| {
        let it = konst(c);
        let l = Lives::new(owner_lives(it.owner), Unnamed::Is(fixed()));
        ALL.put(c, owner_scope(it.module, &it.generics, it.owner, &l).ty(it.ast.ty))
    })
}

pub fn const_bounds(c: u32) -> &'static Bounds {
    static NONE: Bounds = Bounds { type_count: 0, lives: vec![], preds: vec![], outlives: vec![], const_params: vec![] };
    match konst(c).owner {
        Owner::Impl(i) => &impl_in(i).bounds,
        Owner::Trait(t) => trait_bounds(t),
        Owner::None => &NONE,
    }
}

pub struct SigIn {
    pub bounds: Bounds,
    pub params: Tys,
    pub ret: Ty,
    pub returned_impl_traits: Vec<Vec<Pred>>,
    pub lives_each_can_hold: Vec<Vec<Ty>>,
}
pub fn sig(f: u32) -> &'static SigIn {
    static ALL: Memo<u32, &'static SigIn> = Memo::new();
    ALL.get(&f).unwrap_or_else(|| {
        let s = make_sig(f);
        ALL.put(f, keep(s))
    })
}
fn make_sig(f: u32) -> SigIn {
    let it = func(f);
    let plain = crate::defs::sig(f);
    let own = !module(it.module).rust;
    let around = owner_lives(it.owner);
    let l = Lives::new(&[around, it.ast.generics.lives].concat(), Unnamed::OneMoreParam);
    let made = RefCell::new((vec![], vec![], vec![]));
    let mut lives_of_each_param = vec![];
    let params: Vec<Ty> = {
        let mut s = owner_scope(it.module, &it.generics_without_impl_traits, it.owner, &l);
        s.impl_trait = ImplTrait::AddsAParam(&made);
        it.ast.params.iter().map(|p| {
            l.written_or_left_out.borrow_mut().clear();
            let t = s.ty(p.ty);
            lives_of_each_param.push(std::mem::take(&mut *l.written_or_left_out.borrow_mut()));
            t
        }).collect()
    };
    let g = &it.generics_without_impl_traits;
    let s = owner_scope(it.module, g, it.owner, &l);
    let mut preds = vec![];
    let around = match it.owner {
        Owner::Impl(i) => Some(&impl_in(i).bounds),
        Owner::Trait(t) => Some(trait_bounds(t)),
        Owner::None => None,
    };
    if let Some(b) = around {
        preds.extend(&b.preds);
        l.outlives.borrow_mut().extend(&b.outlives);
    }
    s.preds(&it.ast.generics, &mut preds);
    preds.extend(made.into_inner().1);

    let mut from = vec![];
    if it.ast.first_param_is_self {
        from.extend(&lives_of_each_param[0]);
    }
    if from.is_empty() {
        lives_of_each_param.iter().flatten().for_each(|t| if !from.contains(t) { from.push(*t) });
    }
    if from.is_empty() && own && it.ast.first_param_is_self {
        params[0].walk(&mut |t| if t.is_life() && !from.contains(&t) { from.push(t) });
    }
    l.written_or_left_out.borrow_mut().clear();
    l.unnamed.set(match from[..] {
        [one] => Unnamed::Is(one),
        _ if !own => Unnamed::No,
        // WHY: without a parameter that it could come from, the result lasts forever, but whoever calls an `unsafe fn` chooses how long.
        [] if it.ast.is_unsafe => Unnamed::OneMoreParam,
        [] => Unnamed::Is(fixed()),
        _ => {
            let all = l.add();
            from.iter().for_each(|t| l.outlives.borrow_mut().push((*t, all)));
            Unnamed::Is(all)
        }
    });
    let opaque = RefCell::new(vec![]);
    if own {
        l.written_or_left_out.borrow_mut().extend(from);
    }
    let mut ret = {
        let mut s = owner_scope(it.module, g, it.owner, &l);
        s.impl_trait = ImplTrait::Returned(f, plain.generics.identity(), &opaque);
        it.ast.ret.map_or(Ty::unit(), |t| s.ty(t))
    };
    // WHY: what an impl returns without saying how long it lasts is what its trait says.
    if let (Owner::Impl(i), true) = (it.owner, own && it.ast.generics.lives.is_empty()) {
        if let Some((t, args)) = impl_in(i).of {
            if let Some((_, g)) = trait_(t).fns.iter().find(|x| x.0 == it.name.sym) {
                if let Some(r) = result_as_the_trait_says(sig(*g), &params, t, args, f) {
                    ret = r;
                }
            }
        }
    }
    let opaque = opaque.into_inner();
    let mut lives_each_can_hold = vec![vec![]; opaque.len()];
    let n = plain.generics.names.len();
    ret.walk(&mut |t| if let Kind::Opaque(g, k, args) = *t { if g == f { lives_each_can_hold[k as usize] = args[n..].to_vec() } });
    SigIn { bounds: bounds(n, l, preds), params: list(&params), ret, returned_impl_traits: opaque, lives_each_can_hold }
}
fn result_as_the_trait_says(said: &SigIn, params: &[Ty], t: u32, args: Tys, f: u32) -> Option<Ty> {
    let g = &trait_(t).generics;
    if said.ret.has(OPAQUE) || !said.ret.has(LIFE | PROJ | PARAM) {
        return None;
    }
    let mut lives = vec![None; said.bounds.lives.len()];
    args[g.names.len()..].iter().enumerate().for_each(|(i, a)| lives[i] = Some(*a));
    for (a, b) in said.params.iter().zip(params) {
        if let (Kind::In(x, _), Kind::In(y, _)) = (**a, **b) {
            if let Kind::Param(i, _) = *x {
                lives[(i - FIRST_LIFE_PARAM) as usize] = Some(y);
            }
        }
    }
    let mut sure = true;
    said.ret.walk(&mut |t| if let Kind::Param(i, _) = *t { sure &= i < FIRST_LIFE_PARAM || lives[(i - FIRST_LIFE_PARAM) as usize].is_some() });
    if !sure {
        return None;
    }
    let lives: Vec<Ty> = lives.into_iter().map(|l| l.unwrap_or(fixed())).collect();
    // WHY: the method's own types are the same ones, behind those of the impl.
    let own = said.bounds.type_count - g.names.len();
    let plain = crate::defs::sig(f);
    let at = plain.generics.names.len().checked_sub(own)?;
    let mine = &plain.generics.identity()[at..];
    let all = [&args[..g.names.len()], mine, &lives].concat();
    Some(said.ret.put(&all, said.bounds.type_count))
}
