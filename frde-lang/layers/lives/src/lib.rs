//! How long things last. For now only what is declared of that; the check itself comes next.
use frde_base::*;
use frde_form::ty::*;

/// What is generic, with its lifetimes and what is said of them.
pub struct Bounds {
    /// How many types it's generic over. In a list of arguments, the lifetimes are behind those.
    pub types: usize,
    pub lives: Vec<Sym>,
    pub preds: Vec<Pred>,
    /// The first, a type or a lifetime, lasts at least as long as the second.
    pub outlives: Vec<(Ty, Ty)>,
}
