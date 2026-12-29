//! Types with their lifetimes. The rest of the compiler does without them: only `borrow` asks how
//! long something can be used, and works with the types from here for that.
//!
//! A reference is `In(life, Ref(..))` and a `dyn` is `In(life, Dyn(..))`. What is generic over
//! lifetimes has them behind its types. In a declaration, a lifetime is a parameter with a number
//! from `LIVES` on. In what `borrow` looks at, it's a `Life`, of which 0 is `'static`.
//! From `ANY` on, they stand for any lifetime: `for<'a>`, and what is unnamed in `Fn(&T)`.
use crate::{
    ast::{self, TyKind},
    defs::*,
    ty::*,
    util::*,
};
use std::cell::RefCell;

pub const ANY: u32 = 1 << 30;
pub fn fixed() -> Ty {
    mk(if new() { Kind::At(Life::Forever) } else { Kind::Life(0) })
}
/// Whether the new check looks at lifetimes, or the old one.
pub fn new() -> bool {
    static NEW: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *NEW.get_or_init(|| std::env::var("FRDE_LIVES").is_ok_and(|v| v == "new"))
}

pub use frde_lives::Bounds;
fn bounds(types: usize, l: Lives, preds: Vec<Pred>) -> Bounds {
    Bounds { types, lives: l.names.into_inner(), preds, outlives: l.outlives.into_inner(), numbers: vec![] }
}

// ---- Structs and enums ----

/// How many lifetimes a type is generic over. In frde-lang, references in fields that don't name one
/// share one more that isn't written.
pub fn adt_lives(a: u32) -> usize {
    adt(a).generics.lives.len() + unnamed(a) as usize
}
fn unnamed(a: u32) -> bool {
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
            found |= leaves_out(f.ast, it, &mut seen);
        }
        i += 1;
    }
    ALL.put(a, found)
}
/// Whether something in this type needs a lifetime that isn't named. Types that may are added to `seen`.
fn leaves_out(t: &ast::Ty, it: &Adt, seen: &mut Vec<u32>) -> bool {
    let nameless = |l: Option<Sym>| l.is_none_or(|l| l.str() == "'_");
    match t.kind {
        TyKind::Ref(_, l, t) => nameless(l) || leaves_out(t, it, seen),
        TyKind::Ptr(_, t) | TyKind::Slice(t) | TyKind::Array(t, _) => leaves_out(t, it, seen),
        TyKind::Tuple(l) => l.iter().any(|t| leaves_out(t, it, seen)),
        TyKind::Path(p) => {
            let args = p.segs.iter().filter_map(|s| s.args);
            for a in args.clone().flat_map(|a| a.args) {
                if let ast::GArg::Ty(t) = a {
                    if leaves_out(t, it, seen) {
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
                // One more than it says is the name of the one that isn't written there.
                if adt(a).generics.lives.len() == given && !seen.contains(&a) {
                    seen.push(a);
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
    if unnamed(a) {
        let t = l.add();
        l.unnamed.set(Unnamed::Is(t));
    }
    l
}
pub fn adt_me(a: u32) -> Ty {
    let g = &adt(a).generics;
    let lives = (0..adt_lives(a)).map(|i| mk(Kind::Param(LIVES + i as u32, g.lives.get(i).copied().unwrap_or(kw::Under))));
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
/// What has to outlive what in a type like this: what is said of it, and what its fields need.
pub fn adt_bounds(a: u32) -> &'static Bounds {
    static ALL: Memo<u32, &'static Bounds> = Memo::new();
    if let Some(b) = ALL.get(&a) {
        return b;
    }
    // Types can have each other in them, so all that this one leads to are worked out together.
    let mut all = vec![a];
    let mut of: Map<u32, Bounds> = Map::default();
    of.insert(a, adt_said(a));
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
                            adt_said(c)
                        });
                        new.extend(it.outlives.iter().map(|(t, l)| (t.put(args, it.types), l.put(args, it.types))));
                    }
                    _ => {}
                });
            }
            let mine = &mut of.get_mut(&b).unwrap().outlives;
            for (t, l) in new {
                // Only what is generic about it says something. What can be any lifetime isn't the type's own.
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
/// Nothing is learned from two lifetimes where one can be any.
fn fixed_or(t: Ty, l: Ty) -> Ty {
    let any = |t: Ty| t.has(FOR) || matches!(*t, Kind::Life(n) if n >= ANY);
    if any(t) || any(l) || t == fixed() { l } else { fixed() }
}
fn adt_said(a: u32) -> Bounds {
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

// ---- What else is declared ----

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
        let mut out = vec![Pred::Trait(t, it.generics.full_identity())];
        {
            let mut s = Scope::of(it.module, &it.generics, Owner::Trait(t));
            s.lives = Some(&l);
            s.preds(&it.ast.generics, &mut out);
            for n in it.ast.lasts {
                let life = s.ty(&ast::Ty { kind: TyKind::Ref(false, Some(*n), keep(ast::Ty { kind: TyKind::Tuple(&[]), span: it.name.span })), span: it.name.span });
                if let Kind::In(life, _) = *life {
                    l.outlives.borrow_mut().push((s.me.unwrap(), life));
                }
            }
        }
        ALL.put(t, keep(bounds(it.generics.names.len(), l, out)))
    })
}
/// The lifetimes that a type of a trait is generic over itself.
pub fn type_lives(t: u32, name: Sym) -> &'static [Sym] {
    trait_(t).types.iter().find(|x| x.name == name).map_or(&[], |x| x.ast.generics.lives)
}
fn with_own(t: u32, name: Sym) -> Lives {
    Lives::new(&[&trait_(t).generics.lives, type_lives(t, name)].concat(), Unnamed::No)
}
/// What a trait says of one of its types: the traits that it has, and what it outlives.
pub fn type_bounds(t: u32, name: Sym) -> &'static Bounds {
    static ALL: Memo<(u32, Sym), &'static Bounds> = Memo::new();
    ALL.get(&(t, name)).unwrap_or_else(|| {
        let it = trait_(t);
        let l = with_own(t, name);
        let mut out = vec![];
        if let Some(a) = it.types.iter().find(|a| a.name == name) {
            let mut s = Scope::of(it.module, &it.generics, Owner::Trait(t));
            s.lives = Some(&l);
            let lives = l.names.borrow().iter().enumerate().map(|(i, n)| mk(Kind::Param(LIVES + i as u32, *n))).collect::<Vec<_>>();
            let me = mk(Kind::Proj(t, name, list(&[it.generics.identity(), &lives[..]].concat())));
            a.ast.bounds.iter().for_each(|b| s.bound(b, me, &mut out));
            if new() {
                a.ast.lasts.iter().for_each(|n| l.outlives.borrow_mut().push((me, l.life(Some(*n), it.name.span))));
            } else if a.ast.lasts.contains(&kw::static_life) {
                l.outlives.borrow_mut().push((me, fixed()));
            }
        }
        ALL.put((t, name), keep(bounds(it.generics.names.len(), l, out)))
    })
}
/// What a trait asks of the lifetimes of one of its types, such as `where Self: 'a`: what the first is outlives the second.
pub fn type_asks(t: u32, name: Sym) -> &'static [(Ty, Ty)] {
    static ALL: Memo<(u32, Sym), &'static [(Ty, Ty)]> = Memo::new();
    ALL.get(&(t, name)).unwrap_or_else(|| {
        let it = trait_(t);
        let l = with_own(t, name);
        let mut s = Scope::of(it.module, &it.generics, Owner::Trait(t));
        s.lives = Some(&l);
        let all = it.types.iter().find(|a| a.name == name).map_or(&[][..], |a| a.ast.generics.outlives).iter().map(|(what, life)| {
            let what = match what {
                crate::ast::Lived::Life(n) => l.life(Some(*n), it.name.span),
                crate::ast::Lived::Ty(t) => s.ty(t),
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
        let l = Lives::new(&it.generics.lives, Unnamed::New);
        let mut out = vec![];
        let (ty, of) = {
            let mut s = Scope::new(it.module, &it.generics);
            s.lives = Some(&l);
            let me = match it.ast.ty.kind {
                // What a trait's values can do, they can for as long as they last.
                TyKind::Dyn(b, None) if !module(it.module).rust => mk(Kind::In(l.add(), s.dynamic(b, it.ast.ty.span))),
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
fn owner_lives(owner: Owner) -> &'static [Sym] {
    match owner {
        Owner::Impl(i) => &impl_in(i).bounds.lives,
        Owner::Trait(t) => &trait_(t).generics.lives,
        Owner::None => &[],
    }
}
/// If there's only one lifetime around something, it's what is meant.
fn only(n: usize) -> Unnamed {
    if n == 1 { Unnamed::Is(mk(Kind::Param(LIVES, kw::Under))) } else { Unnamed::No }
}
pub fn impl_type(i: u32, name: Sym) -> Option<Ty> {
    static ALL: Memo<(u32, Sym), Ty> = Memo::new();
    let it = impl_(i);
    let (_, a, _) = it.types.iter().find(|t| t.0 == name)?;
    Some(ALL.get(&(i, name)).unwrap_or_else(|| {
        let names = owner_lives(Owner::Impl(i));
        let l = Lives::new(&[names, a.generics.lives].concat(), only(names.len()));
        ALL.put((i, name), owner_scope(it.module, &it.generics, Owner::Impl(i), &l).ty(a.ty.unwrap()))
    }))
}
/// What a type of a trait is where an impl doesn't say it.
pub fn usual_type(t: u32, name: Sym) -> Option<Ty> {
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

/// What is said of what is around a constant.
pub fn const_bounds(c: u32) -> &'static Bounds {
    static NONE: Bounds = Bounds { types: 0, lives: vec![], preds: vec![], outlives: vec![], numbers: vec![] };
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
    pub opaque: Vec<Vec<Pred>>,
    /// Which of the lifetimes each `impl Trait` that it returns can hold.
    pub held: Vec<Vec<Ty>>,
}
/// The types that a function can count on to exist: what it takes and returns, and what its impl is for. So whatever
/// follows from that holds inside of it, and whoever uses it has to show it.
pub fn relies(f: u32) -> Vec<Ty> {
    let s = sig(f);
    s.params.iter().chain([&s.ret]).copied().chain(relies_impl(func(f).owner)).collect()
}
pub fn relies_impl(owner: Owner) -> Vec<Ty> {
    let Owner::Impl(i) = owner else { return vec![] };
    let it = impl_in(i);
    it.of.map_or(&[][..], |o| o.1).iter().chain([&it.ty]).copied().collect()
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
    let l = Lives::new(&[around, it.ast.generics.lives].concat(), Unnamed::New);
    let made = RefCell::new((vec![], vec![], vec![]));
    // For how long it lasts what comes of each parameter.
    let mut each = vec![];
    let params: Vec<Ty> = {
        let mut s = owner_scope(it.module, &it.generics, it.owner, &l);
        s.impl_trait = ImplTrait::Param(&made);
        it.ast.params.iter().map(|p| {
            l.seen.borrow_mut().clear();
            let t = s.ty(p.ty);
            each.push(std::mem::take(&mut *l.seen.borrow_mut()));
            t
        }).collect()
    };
    let g = &it.generics;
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

    // What the result borrows from, where that isn't written.
    let mut from = vec![];
    if it.ast.has_self {
        from.extend(&each[0]);
    }
    if from.is_empty() {
        each.iter().flatten().for_each(|t| if !from.contains(t) { from.push(*t) });
    }
    if from.is_empty() && own && it.ast.has_self {
        params[0].walk(&mut |t| if t.is_life() && !from.contains(&t) { from.push(t) });
    }
    l.seen.borrow_mut().clear();
    l.unnamed.set(match from[..] {
        [one] => Unnamed::Is(one),
        _ if !own => Unnamed::No,
        // Nobody knows for how long, which only `unsafe` can get away with.
        [] if it.ast.is_unsafe => Unnamed::New,
        [] => Unnamed::Is(fixed()),
        _ => {
            let all = l.add();
            from.iter().for_each(|t| l.outlives.borrow_mut().push((*t, all)));
            Unnamed::Is(all)
        }
    });
    let opaque = RefCell::new(vec![]);
    if own {
        l.seen.borrow_mut().extend(from);
    }
    let mut ret = {
        let mut s = owner_scope(it.module, g, it.owner, &l);
        s.impl_trait = ImplTrait::Returned(f, plain.generics.identity(), &opaque);
        it.ast.ret.map_or(Ty::unit(), |t| s.ty(t))
    };
    // What an impl returns without saying how long it lasts is what its trait says.
    if let (Owner::Impl(i), true) = (it.owner, own && it.ast.generics.lives.is_empty()) {
        if let Some((t, args)) = impl_in(i).of {
            if let Some((_, g)) = trait_(t).fns.iter().find(|x| x.0 == it.name.sym) {
                if let Some(r) = as_said(sig(*g), &params, t, args, f) {
                    ret = r;
                }
            }
        }
    }
    let opaque = opaque.into_inner();
    let mut held = vec![vec![]; opaque.len()];
    let n = plain.generics.names.len();
    ret.walk(&mut |t| if let Kind::Opaque(g, k, args) = *t { if g == f { held[k as usize] = args[n..].to_vec() } });
    SigIn { bounds: bounds(n, l, preds), params: list(&params), ret, opaque, held }
}
/// The result of a method of a trait, for the impl that this function is in.
fn as_said(said: &SigIn, params: &[Ty], t: u32, args: Tys, f: u32) -> Option<Ty> {
    let g = &trait_(t).generics;
    if said.ret.has(OPAQUE) || !said.ret.has(LIFE | PROJ | PARAM) {
        return None;
    }
    // The lifetimes that the trait gives the method are those at the same places here.
    let mut lives = vec![None; said.bounds.lives.len()];
    args[g.names.len()..].iter().enumerate().for_each(|(i, a)| lives[i] = Some(*a));
    for (a, b) in said.params.iter().zip(params) {
        if let (Kind::In(x, _), Kind::In(y, _)) = (**a, **b) {
            if let Kind::Param(i, _) = *x {
                lives[(i - LIVES) as usize] = Some(y);
            }
        }
    }
    let mut sure = true;
    said.ret.walk(&mut |t| if let Kind::Param(i, _) = *t { sure &= i < LIVES || lives[(i - LIVES) as usize].is_some() });
    if !sure {
        return None;
    }
    let lives: Vec<Ty> = lives.into_iter().map(|l| l.unwrap_or(fixed())).collect();
    // The method's own types are the same ones, behind those of the impl.
    let own = said.bounds.types - g.names.len();
    let plain = crate::defs::sig(f);
    let at = plain.generics.names.len().checked_sub(own)?;
    let mine = &plain.generics.identity()[at..];
    let all = [&args[..g.names.len()], mine, &lives].concat();
    Some(said.ret.put(&all, said.bounds.types))
}
