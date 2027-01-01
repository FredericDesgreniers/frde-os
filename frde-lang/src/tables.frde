use crate::{defs::*, infer::*, lives, ty::*, util::*};
use frde_lives::*;

pub struct Tables;

// WHY: whoever uses the impl already shows that these types are allowed, so the contract can count on that.
fn types_that_the_impl_is_for(owner: Owner) -> Vec<Ty> {
    let Owner::Impl(i) = owner else { return vec![] };
    let it = lives::impl_in(i);
    it.of.map_or(vec![it.ty], |o| o.1.to_vec())
}
fn me(owner: Owner) -> Option<Ty> {
    if let Owner::Impl(i) = owner { Some(lives::impl_in(i).ty) } else { None }
}
fn contract(g: &Generics, b: &Bounds, exist: Vec<Ty>) -> Contract {
    let bounds = Bounds { type_count: b.type_count, lives: b.lives.clone(), preds: b.preds.clone(), outlives: b.outlives.clone(), const_params: params_that_are_consts(g) };
    Contract { type_params: g.identity(), bounds, must_exist: exist }
}
fn params_that_are_consts(g: &Generics) -> Vec<u32> {
    (0..g.names.len() as u32).filter(|i| g.names[*i as usize].1).collect()
}
fn func_of(f: u32) -> Func {
    if let Some((a, v)) = as_ctor(f) {
        let it = adt(a);
        return Func { contract: contract(&it.generics, lives::adt_bounds(a), vec![]), span: it.name.span, params: list(&lives::field_types(a)[v as usize]), ret: lives::adt_me(a), self_ty: None, impl_traits: vec![] };
    }
    let (it, s) = (func(f), lives::sig(f));
    let exist = s.params.iter().chain([&s.ret]).copied().chain(types_that_the_impl_is_for(it.owner)).collect();
    let mut c = contract(&sig(f).generics, &s.bounds, exist);
    // WHY: what is said of an `impl Trait` is in `impl_traits` below, and would be asked twice.
    c.bounds.outlives.retain(|o| !matches!(*o.0, Kind::Opaque(..)));
    let impl_traits = s.returned_impl_traits.iter().zip(&s.lives_each_can_hold).enumerate().map(|(n, (preds, held))| {
        let seen_from_outside = |t: Ty| t.fold(&mut |t| match *t {
            Kind::Param(i, name) if i >= FIRST_LIFE_PARAM && i != u32::MAX => held.iter().position(|h| *h == t).map(|k| mk(Kind::Param(FIRST_LIFE_PARAM + k as u32, name))),
            _ => (!t.has(PARAM)).then_some(t),
        });
        ReturnedImplTrait {
            preds: preds.iter().map(|p| p.with_parts(&p.parts().into_iter().map(seen_from_outside).collect::<Vec<_>>())).collect(),
            may_hold: held.clone(),
            outlives: s.bounds.outlives.iter().filter(|o| matches!(*o.0, Kind::Opaque(g, k, _) if g == f && k as usize == n)).map(|o| seen_from_outside(o.1)).collect(),
        }
    }).collect();
    Func { contract: c, span: it.name.span, params: s.params, ret: s.ret, self_ty: me(it.owner), impl_traits }
}
fn const_of(c: u32) -> frde_lives::Const {
    let it = konst(c);
    frde_lives::Const { contract: contract(&it.generics, lives::const_bounds(c), types_that_the_impl_is_for(it.owner)), ty: lives::const_ty(c), self_ty: me(it.owner) }
}
fn adt_of(a: u32) -> frde_lives::Adt {
    let it = adt(a);
    let is = match it.lang.map_or("", |l| l.str()) {
        "box" => Special::Box,
        "unsafe_cell" => Special::UnsafeCell,
        "phantom" => Special::PhantomData,
        "manually_drop" => Special::ManuallyDrop,
        _ => Special::No,
    };
    let drops = match impls_for(t_drop(), Head::Adt(a)).next() {
        None => Drops::OnlyItsFields,
        Some(i) if impl_(i).ast.is_unsafe => Drops::ByOwnCodeThatOnlyDropsItsParams,
        Some(_) => Drops::ByOwnCode,
    };
    frde_lives::Adt { contract: contract(&it.generics, lives::adt_bounds(a), vec![]), span: it.name.span, fields: lives::field_types(a).clone(), is, union: it.shape == Shape::Union, drops }
}
fn impl_of(i: u32) -> frde_lives::Impl {
    let (it, l) = (impl_(i), lives::impl_in(i));
    frde_lives::Impl {
        contract: contract(&it.generics, &l.bounds, types_that_the_impl_is_for(Owner::Impl(i))),
        span: it.span,
        of: l.of,
        types: it.types.iter().filter_map(|x| Some((x.0, lives::impl_type(i, x.0)?))).collect(),
        fns: it.fns.clone(),
        consts: it.consts.clone(),
    }
}
fn trait_of(t: u32) -> frde_lives::Trait {
    let it = trait_(t);
    let is = match it.lang.map_or("", |l| l.str()) {
        "fn" => KnownTrait::Call(FnTrait::Fn),
        "fn_mut" => KnownTrait::Call(FnTrait::FnMut),
        "fn_once" => KnownTrait::Call(FnTrait::FnOnce),
        "copy" | "drop" | "send" | "sync" => KnownTrait::LookedUpWithoutLives,
        _ => KnownTrait::No,
    };
    let types = it.types.iter().map(|a| {
        let b = lives::type_bounds(t, a.name);
        Assoc {
            name: a.name,
            own_lives: lives::own_lives_of_type(t, a.name).len(),
            preds: b.preds.clone(),
            outlives: b.outlives.iter().filter(|o| matches!(*o.0, Kind::Proj(u, n, _) if u == t && n == a.name)).map(|o| o.1).collect(),
            asked_of_its_user: lives::outlives_that_a_type_asks_for(t, a.name).to_vec(),
            default: lives::default_type(t, a.name),
        }
    }).collect();
    frde_lives::Trait { name: it.name.sym, contract: contract(&it.generics, lives::trait_bounds(t), vec![]), supers: lives::supers(t).clone(), types, fns: it.fns.clone(), consts: it.consts.clone(), is }
}

macro_rules! kept {
    ($n:expr, $t:ty, $make:expr) => {{
        static ALL: MemoOfNow<u32, &'static $t> = MemoOfNow::new();
        ALL.get(&$n).unwrap_or_else(|| ALL.put($n, keep($make($n))))
    }};
}
impl frde_lives::Names for Tables {
    fn func_or_constructor(&self, f: u32) -> &'static Func {
        kept!(f, Func, func_of)
    }
    fn konst(&self, c: u32) -> &'static frde_lives::Const {
        kept!(c, frde_lives::Const, const_of)
    }
    fn adt(&self, a: u32) -> &'static frde_lives::Adt {
        kept!(a, frde_lives::Adt, adt_of)
    }
    fn imp(&self, i: u32) -> &'static frde_lives::Impl {
        kept!(i, frde_lives::Impl, impl_of)
    }
    fn trait_(&self, t: u32) -> &'static frde_lives::Trait {
        kept!(t, frde_lives::Trait, trait_of)
    }
    fn held_by_closure(&self, c: u32) -> &'static [Ty] {
        closure(c).holds.get().map_or(&[], |h| &h[..])
    }
    fn call_once(&self) -> u32 {
        t_fn_once()
    }
    fn boxed(&self) -> u32 {
        a_box()
    }
    fn memory_stays_while_someone_can_reach_it(&self) -> bool {
        crate::parse::is_for_a_page()
    }
    fn drop_can_be_seen(&self, t: Ty) -> bool {
        !crate::parse::is_for_a_page() || crate::js::does_something_when_dropped(t.without_lives())
    }
}

pub struct ReasonsOfTraits<'a> {
    cx: std::cell::RefCell<&'a mut Infer>,
    all: std::cell::RefCell<Map<(u32, Tys), Option<Why>>>,
}
impl<'a> ReasonsOfTraits<'a> {
    pub fn new(cx: &'a mut Infer) -> ReasonsOfTraits<'a> {
        ReasonsOfTraits { cx: std::cell::RefCell::new(cx), all: Default::default() }
    }
    pub fn why(&self, t: u32, args: Tys) -> Option<Why> {
        static SAME_EVERYWHERE: MemoOfNow<(u32, Tys), Option<Why>> = MemoOfNow::new();
        let plain = args.iter().all(|t| !t.has(PARAM));
        let known = if plain { SAME_EVERYWHERE.get(&(t, args)) } else { self.all.borrow().get(&(t, args)).copied() };
        known.unwrap_or_else(|| {
            let why = find(&mut self.cx.borrow_mut(), t, args);
            if plain { SAME_EVERYWHERE.put((t, args), why) } else { *self.all.borrow_mut().entry((t, args)).or_insert(why) }
        })
    }
}
fn find(cx: &mut Infer, t: u32, args: Tys) -> Option<Why> {
    cx.try_settled_and_undo(|cx| {
        let Has::Yes(f) = cx.has(t, args) else { return None };
        Some(match cx.confirm(t, args, f, Span(0))? {
            From::Impl(i, made) => {
                // WHY: what the impl asks for can say which types are meant that are still unknown in it.
                cx.settle();
                let made = cx.full_all(made);
                if made.iter().any(|t| t.has(INFER)) {
                    return None;
                }
                Why::ByImpl(i, made)
            }
            From::Given(_) => Why::SaidInSignatureOrByType,
            From::Call { .. } => Why::CanBeCalled,
            From::Known => match *args[0] {
                Kind::Tuple(_) | Kind::Array(..) | Kind::Closure(..) if t == t_copy() || t == t_clone() => Why::AllInItHasIt,
                _ => Why::WhateverTheLives,
            },
        })
    })
}

pub enum Declared {
    Impl(u32),
    Does(u32, u32),
    Adt(u32),
}
pub fn declared(adts: &[u32], impls: &[u32]) -> Vec<Declared> {
    let mut all: Vec<Declared> = adts.iter().copied().map(Declared::Adt).collect();
    for i in impls.iter().copied() {
        if !impl_(i).ast.negative {
            all.push(Declared::Impl(i));
            all.extend(impl_(i).fns.iter().map(|f| Declared::Does(i, f.1)));
        }
    }
    all
}
pub fn check(it: &Declared) {
    let (env, thing) = match *it {
        Declared::Impl(i) => (impl_preds(i).clone(), Thing::Impl(i)),
        Declared::Adt(a) => (adt_preds(a).clone(), Thing::Adt(a)),
        Declared::Does(i, f) => {
            // WHY: whoever calls this through the trait only shows what the impl asks for and what the trait's function does. What this
            // function asks for beyond that can't be counted on.
            let mut env = impl_preds(i).clone();
            let Some((t, args)) = impl_trait(i) else { return };
            let Some((_, g)) = trait_(t).fns.iter().find(|x| x.0 == func(f).name.sym) else { return };
            let types: Vec<Ty> = args.iter().chain(&sig(f).generics.identity()[how_many_params_are_of_what_it_is_in(f)..]).copied().collect();
            env.extend(sig(*g).preds[trait_preds(t).len()..].iter().map(|p| p.subst(&types)));
            (env, Thing::FnOfImpl(i, f))
        }
    };
    let mut cx = Infer::new(env);
    cx.work_out_types_of_traits_in_env();
    let whys = ReasonsOfTraits::new(&mut cx);
    frde_lives::check(thing, &Tables, &|t, args| whys.why(t, args));
}
pub fn check_body(of: Whole, b: &crate::mir::Body, closures: &[(u32, crate::mir::Body)], cx: &mut Infer) -> Vec<frde_lives::LentForever> {
    let whys = ReasonsOfTraits::new(cx);
    frde_lives::check(Thing::Body(of, b, closures), &Tables, &|t, args| whys.why(t, args))
}
