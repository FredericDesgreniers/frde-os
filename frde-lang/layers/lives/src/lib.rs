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

// ---- What is declared ----

/// What is generic, with its lifetimes and what is said of them.
pub struct Bounds {
    /// How many types it's generic over. In a list of arguments, the lifetimes are behind those.
    pub types: usize,
    pub lives: Vec<Sym>,
    pub preds: Vec<Pred>,
    /// The first, a type or a lifetime, lasts at least as long as the second.
    pub outlives: Vec<(Ty, Ty)>,
    /// Those of the types that are really numbers.
    pub numbers: Vec<u32>,
}
/// What someone who uses something has to show, and what it counts on inside. Both come from here, so nothing can be
/// counted on that nobody shows.
pub struct Contract {
    /// The types that it's generic over, as they're named inside.
    pub names: Tys,
    pub bounds: Bounds,
    /// These types can exist: what is behind a reference lasts longer than that.
    pub exist: Vec<Ty>,
}
pub struct Func {
    pub contract: Contract,
    /// Where its name is.
    pub span: Span,
    pub params: Tys,
    pub ret: Ty,
    /// The type that the impl is for that it's in.
    pub me: Option<Ty>,
    /// For each `impl Trait` that it returns: what it says of that, which lifetimes that can hold, and how long that lasts.
    pub hides: Vec<Hides>,
}
pub struct Hides {
    pub preds: Vec<Pred>,
    pub holds: Vec<Ty>,
    pub lasts: Vec<Ty>,
}
pub struct Const {
    pub contract: Contract,
    pub ty: Ty,
    pub me: Option<Ty>,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Special {
    Plain,
    Box,
    /// What is in it can change while others look at it.
    Cell,
    /// It says what it's generic over, and has nothing in it.
    Phantom,
    /// Nothing in it is dropped.
    Kept,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Drops {
    /// Only what is in it is dropped.
    No,
    /// It does something then, and can look at all that it has.
    Yes,
    /// It promises to do nothing with what it's generic over but drop it.
    Blind,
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
    pub of: Option<(u32, Tys)>,
    /// Its types by their names. The lifetimes that they have themselves are behind all others.
    pub types: Vec<(Sym, Ty)>,
    pub fns: Vec<(Sym, u32)>,
    pub consts: Vec<(Sym, u32)>,
}
pub struct Trait {
    pub name: Sym,
    /// The first of its types is `Self`, and the first thing it says that this has the trait.
    pub contract: Contract,
    pub supers: Vec<Pred>,
    pub types: Vec<Assoc>,
    pub fns: Vec<(Sym, u32)>,
    pub consts: Vec<(Sym, u32)>,
    pub is: Known,
}
impl Trait {
    /// What it asks of all that has it: whoever writes an impl shows this, and whoever uses a `dyn`, for which there is none.
    fn asked(&self) -> Contract {
        let b = &self.contract.bounds;
        let preds = self.supers.iter().chain(&b.preds[1..]).copied().collect();
        Contract { names: &[], bounds: Bounds { types: b.types, lives: vec![], preds, outlives: b.outlives.clone(), numbers: vec![] }, exist: vec![] }
    }
}
/// A type of a trait.
pub struct Assoc {
    pub name: Sym,
    /// How many lifetimes it has itself.
    pub lives: usize,
    /// What the trait says of it: `Self::Item: Copy + 'a`.
    pub preds: Vec<Pred>,
    pub lasts: Vec<Ty>,
    /// What the trait asks of whoever uses it: `where Self: 'a`.
    pub asks: Vec<(Ty, Ty)>,
    /// What it is where an impl doesn't say it.
    pub usual: Option<Ty>,
}
/// Traits that mean something here.
#[derive(Clone, Copy, PartialEq)]
pub enum Known {
    No,
    Call(FnTrait),
    /// `Copy`, `Drop`, `Send` and `Sync`: nobody asks for them with lifetimes when it matters.
    Blind,
}
/// All that is declared.
pub trait Names: Sync {
    /// Also those that make a struct or a variant.
    fn func(&self, f: u32) -> &'static Func;
    fn konst(&self, c: u32) -> &'static Const;
    fn adt(&self, a: u32) -> &'static Adt;
    fn imp(&self, i: u32) -> &'static Impl;
    fn trait_(&self, t: u32) -> &'static Trait;
    /// The types of what a closure holds.
    fn holds(&self, c: u32) -> &'static [Ty];
    fn call_once(&self) -> u32;
    fn boxed(&self) -> u32;
}

// ---- Reasons ----

/// Why a type has a trait. The question is the trait and its arguments, without lifetimes.
#[derive(Clone, Copy, Debug)]
pub enum Why {
    /// This impl, where it's generic over these.
    Impl(u32, Tys),
    /// It's said in the signature around it, or by what the type is.
    Said,
    /// Everything in it has it.
    Parts,
    /// It can be called.
    Calls,
    /// The compiler knows, and lifetimes have nothing to do with it.
    Plain,
}
/// The reasons that `types` wrote down for what is checked.
pub type Whys<'a> = &'a dyn Fn(u32, Tys) -> Option<Why>;

/// Whether lifetimes can have anything to do with a type, so that a question about it needs a reason here.
pub fn matters(names: &dyn Names, t: Ty) -> bool {
    static ALL: Memo<Ty, bool> = Memo::new();
    match *t {
        Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Str | Kind::Never | Kind::Const(_) | Kind::Error => false,
        Kind::Ref(..) | Kind::Dyn(_) | Kind::Param(..) | Kind::Proj(..) | Kind::Opaque(..) | Kind::Closure(..) | Kind::FnDef(..) => true,
        _ if t.has(LIFE | PARAM) => true,
        _ => ALL.get(&t).unwrap_or_else(|| {
            let own = matches!(*t, Kind::Adt(a, _) if !names.adt(a).contract.bounds.lives.is_empty());
            ALL.put(t, own || t.parts().iter().any(|t| matters(names, *t)))
        }),
    }
}

// ---- What is checked ----

/// Everything of which something about lifetimes has to be so. Whoever adds a kind has to say in `check` how it's checked.
/// A trait has nothing to show itself: each impl shows what it says, also of what it has ready for them.
pub enum Thing<'a> {
    /// A function or constant, with the closures in it.
    Body(Whole, &'a Body, &'a [(u32, Body)]),
    Impl(u32),
    /// A function of an impl can do what its trait says. The reasons are for what that says of it.
    Does(u32, u32),
    /// A struct or enum: the types in it have to exist.
    Adt(u32),
}
/// What has a body of its own.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Whole {
    Fn(u32),
    /// Or a static.
    Const(u32),
}
/// Says what is wrong with it.
pub fn check(it: Thing, names: &dyn Names, whys: Whys) {
    match it {
        Thing::Body(of, b, inner) => body::check(of, b, inner, names, whys),
        Thing::Impl(i) => declared::check_impl(i, names, whys),
        Thing::Adt(a) => declared::check_adt(a, names, whys),
        Thing::Does(i, f) => declared::check_does(i, f, names, whys),
    }
}
/// Say more about what is wrong, for whoever changes this.
fn odd() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("FRDE_ODD").is_ok())
}
