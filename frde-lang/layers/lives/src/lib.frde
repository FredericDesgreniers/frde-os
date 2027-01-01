//! Nothing is used after it's gone, and nothing changes while someone looks at it.
//!
//! Owns: how long things last: what that asks of whoever uses something, and whether it's so. First `body` and `declared`
//! write down all rules, with what `relate` knows of types. Only then `solve` looks whether they hold, and `loans` until
//! when each borrow is needed.
//! Never: looks for an impl, or works out why a type has a trait. It has no way to ask.
//! Instead: `types` wrote down the reason for each, and here that is only read. What is declared comes from `names`.
//! Distrusts: every program, and the reasons too: each is gone through like a proof. One that is missing, that doesn't fit
//! or that has no end refuses the program. There are two answers, and no third.
mod body;
mod declared;
mod loans;
mod relate;
mod solve;
use frde_base::*;
use frde_form::{mir::*, ty::*};

type FnId = u32;
type ConstId = u32;
type AdtId = u32;
type ImplId = u32;
type TraitId = u32;
type ClosureId = u32;

pub struct Bounds {
    pub type_count: usize,
    pub lives: Vec<Sym>,
    pub preds: Vec<Pred>,
    pub outlives: Vec<(Ty, Ty)>,
    pub const_params: Vec<u32>,
}
pub struct Contract {
    pub type_params: Tys,
    pub bounds: Bounds,
    pub must_exist: Vec<Ty>,
}
pub struct Func {
    pub contract: Contract,
    pub span: Span,
    pub params: Tys,
    pub ret: Ty,
    pub self_ty: Option<Ty>,
    pub impl_traits: Vec<ReturnedImplTrait>,
}
pub struct ReturnedImplTrait {
    pub preds: Vec<Pred>,
    pub may_hold: Vec<Ty>,
    pub outlives: Vec<Ty>,
}
pub struct Const {
    pub contract: Contract,
    pub ty: Ty,
    pub self_ty: Option<Ty>,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Special {
    No,
    Box,
    UnsafeCell,
    PhantomData,
    ManuallyDrop,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Drops {
    OnlyItsFields,
    ByOwnCode,
    ByOwnCodeThatOnlyDropsItsParams,
}
pub struct Adt {
    pub contract: Contract,
    pub span: Span,
    pub fields: Vec<Vec<Ty>>,
    pub is: Special,
    pub union: bool,
    pub drops: Drops,
}
pub struct Impl {
    pub contract: Contract,
    pub span: Span,
    pub of: Option<(TraitId, Tys)>,
    pub types: Vec<(Sym, Ty)>,
    pub fns: Vec<(Sym, FnId)>,
    pub consts: Vec<(Sym, ConstId)>,
}
const SELF_OF_TRAIT: u32 = 0;
pub struct Trait {
    pub name: Sym,
    pub contract: Contract,
    pub supers: Vec<Pred>,
    pub types: Vec<Assoc>,
    pub fns: Vec<(Sym, FnId)>,
    pub consts: Vec<(Sym, ConstId)>,
    pub is: KnownTrait,
}
impl Trait {
    fn asked_of_all_that_have_it(&self) -> Contract {
        let b = &self.contract.bounds;
        let [_self_has_it, others @ ..] = &b.preds[..] else { unreachable!("a trait says of `Self` that it has it") };
        let preds = self.supers.iter().chain(others).copied().collect();
        Contract { type_params: &[], bounds: Bounds { type_count: b.type_count, lives: vec![], preds, outlives: b.outlives.clone(), const_params: vec![] }, must_exist: vec![] }
    }
}
pub struct Assoc {
    pub name: Sym,
    pub own_lives: usize,
    pub preds: Vec<Pred>,
    pub outlives: Vec<Ty>,
    pub asked_of_its_user: Vec<(Ty, Ty)>,
    pub default: Option<Ty>,
}
#[derive(Clone, Copy, PartialEq)]
pub enum KnownTrait {
    No,
    Call(FnTrait),
    LookedUpWithoutLives,
}
pub trait Names: Sync {
    fn func_or_constructor(&self, f: FnId) -> &'static Func;
    fn konst(&self, c: ConstId) -> &'static Const;
    fn adt(&self, a: AdtId) -> &'static Adt;
    fn imp(&self, i: ImplId) -> &'static Impl;
    fn trait_(&self, t: TraitId) -> &'static Trait;
    fn held_by_closure(&self, c: ClosureId) -> &'static [Ty];
    fn call_once(&self) -> TraitId;
    fn boxed(&self) -> AdtId;
    fn memory_stays_while_someone_can_reach_it(&self) -> bool;
    fn drop_can_be_seen(&self, t: Ty) -> bool;
}

type ArgsWithoutLives = Tys;
type ArgsOfImpl = Tys;

#[derive(Clone, Copy, Debug)]
pub enum Why {
    ByImpl(ImplId, ArgsOfImpl),
    SaidInSignatureOrByType,
    AllInItHasIt,
    CanBeCalled,
    WhateverTheLives,
}
pub type Whys<'a> = &'a dyn Fn(TraitId, ArgsWithoutLives) -> Option<Why>;

pub fn lives_matter(names: &dyn Names, t: Ty) -> bool {
    static ALL: Memo<Ty, bool> = Memo::new();
    match *t {
        Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Str | Kind::Never | Kind::Const(_) | Kind::Error => false,
        Kind::Ref(..) | Kind::Dyn(_) | Kind::Param(..) | Kind::Proj(..) | Kind::Opaque(..) | Kind::Closure(..) | Kind::FnDef(..) => true,
        _ if t.has(LIFE | PARAM) => true,
        _ => ALL.get(&t).unwrap_or_else(|| {
            let own = matches!(*t, Kind::Adt(a, _) if !names.adt(a).contract.bounds.lives.is_empty());
            ALL.put(t, own || t.parts().iter().any(|t| lives_matter(names, *t)))
        }),
    }
}

type ClosuresInIt<'a> = &'a [(ClosureId, Body)];

// WHY: there is no `Trait` here, because each impl shows what its trait says, also of what it takes over from it.
pub enum Thing<'a> {
    Body(Whole, &'a Body, ClosuresInIt<'a>),
    Impl(ImplId),
    FnOfImpl(ImplId, FnId),
    Adt(AdtId),
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Whole {
    Fn(u32),
    ConstOrStatic(u32),
}
pub type LentForever = (Option<ClosureId>, Loc);
pub fn check(it: Thing, names: &dyn Names, whys: Whys) -> Vec<LentForever> {
    match it {
        Thing::Body(of, b, inner) => return body::check(of, b, inner, names, whys),
        Thing::Impl(i) => declared::check_impl(i, names, whys),
        Thing::Adt(a) => declared::check_adt(a, names, whys),
        Thing::FnOfImpl(i, f) => declared::check_fn_of_impl(i, f, names, whys),
    }
    vec![]
}
fn prints_what_it_knows() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("FRDE_ODD").is_ok())
}
