//! A body as steps between blocks, still generic. `build` makes it, `own` checks what in it has a
//! value, the layer `lives` checks who borrows what, and `lower` turns it into values for one set of types.
use crate::ty::*;
use frde_base::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinOp {
    Add, Sub, Mul, Div, Rem, And, Or, Xor, Shl, Shr, Eq, Ne, Lt, Le, Gt, Ge,
}
/// How something can be called: while others look at it, while nobody does, or once.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Fns {
    Ref,
    Mut,
    Once,
}

pub type Blk = u32;
pub type Loc = u32;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Pj {
    Deref,
    Field(u32),
    /// The fields of this variant.
    Variant(u32),
    /// Checked before, by `Step::Bound`.
    Index(Loc),
    /// The second number is how many there are at least, as far as someone looked, or 0.
    Nth(u64, u64),
    /// The same counted from the end, where 1 is the last. In an array everything is counted from the start.
    Last(u64, u64),
    /// Without so many at the start and at the end.
    Cut(u64, u64),
}
/// Whether two parts of a list have anything in common.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Meets {
    Never,
    /// They're the same.
    Always,
    /// They can be the same, or one can have the other in it.
    Maybe,
}
impl Pj {
    /// For two parts of the same list, which has `len` elements if it's an array.
    pub fn meets(self, o: Pj, len: Option<u64>) -> Meets {
        let never = |is: bool| if is { Meets::Never } else { Meets::Maybe };
        let same = |is: bool| if is { Meets::Always } else { Meets::Never };
        match (self, o) {
            (Pj::Nth(a, _), Pj::Nth(b, _)) | (Pj::Last(a, _), Pj::Last(b, _)) => same(a == b),
            (Pj::Nth(a, n), Pj::Last(b, m)) | (Pj::Last(b, m), Pj::Nth(a, n)) => never(a + b < n.max(m)),
            (Pj::Nth(n, _), Pj::Cut(from, to)) | (Pj::Cut(from, to), Pj::Nth(n, _)) => never(n < from || len.is_some_and(|l| n + to >= l)),
            (Pj::Last(n, _), Pj::Cut(_, to)) | (Pj::Cut(_, to), Pj::Last(n, _)) => never(n <= to),
            (Pj::Cut(a, x), Pj::Cut(b, y)) => {
                if (a, x) == (b, y) { Meets::Always } else { never(len.is_some_and(|l| a + y >= l || b + x >= l)) }
            }
            // It can be any of them.
            (Pj::Index(_), _) | (_, Pj::Index(_)) => Meets::Maybe,
            // These aren't parts of a list.
            (Pj::Deref | Pj::Field(_) | Pj::Variant(_), _) | (_, Pj::Deref | Pj::Field(_) | Pj::Variant(_)) => Meets::Maybe,
        }
    }
}
/// How many elements an array has.
pub fn length(t: Ty) -> Option<u64> {
    let Kind::Array(_, n) = *t else { return None };
    if let Kind::Const(n) = *n { Some(n as u64) } else { None }
}
/// A local, or something in it or behind it. Each step comes with the type that it leads to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Place {
    pub local: Loc,
    pub path: &'static [(Pj, Ty)],
}
impl Place {
    pub fn of(local: Loc) -> Place {
        Place { local, path: &[] }
    }
    pub fn to(self, p: Pj, ty: Ty) -> Place {
        let mut path = Vec::with_capacity(self.path.len() + 1);
        path.extend_from_slice(self.path);
        path.push((p, ty));
        Place { local: self.local, path: keep_all(path) }
    }
    pub fn deref(self, ty: Ty) -> Place {
        self.to(Pj::Deref, ty)
    }
    pub fn field(self, i: u32, ty: Ty) -> Place {
        self.to(Pj::Field(i), ty)
    }
    pub fn starts_with(self, o: Place) -> bool {
        self.local == o.local && self.path.len() >= o.path.len() && self.path.iter().zip(o.path).all(|(a, b)| a.0 == b.0)
    }
}
/// What someone wrote in a body of what something is generic over, with lifetimes. Those that weren't written are `Open`, and
/// types that weren't are `Error`.
#[derive(Debug, PartialEq)]
pub struct Said {
    /// The type that it's in: `Vec<&'static str>` in `Vec::<&'static str>::new`.
    pub me: Option<Ty>,
    pub types: Tys,
    pub lives: Tys,
}
/// A number of 16 bytes that fits between those of 8, as there are many more steps than numbers this long.
#[derive(Clone, Copy, Debug)]
pub struct Wide(u64, u64);
impl Wide {
    pub fn get(self) -> i128 {
        (self.1 as i128) << 64 | self.0 as i128
    }
}
#[derive(Clone, Copy, Debug)]
pub enum Con {
    Int(Wide),
    Float(f64),
    Str(Sym),
    Bytes(Sym),
    /// The value of a constant by its name.
    Named(u32, &'static (Tys, Option<&'static Said>)),
    /// The number that a parameter stands for.
    Param(Ty),
    /// Everything about it is in its type.
    Nothing,
    /// A function by its name, where someone wrote for which lifetimes.
    Fn(&'static Said),
    /// Where a constant is that has no name.
    Kept(&'static Body),
    /// Where a static is.
    Static(u32),
}
impl Con {
    pub fn int(n: i128) -> Con {
        Con::Int(Wide(n as u64, (n >> 64) as u64))
    }
}
#[derive(Clone, Copy, Debug)]
pub enum Val {
    Copy(Place),
    Move(Place),
    Con(Con, Ty),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agg {
    Tuple,
    Array,
    Adt(u32, u32),
    Closure(u32),
}
#[derive(Clone, Copy, Debug)]
pub enum Rv {
    Use(Val),
    Ref(bool, Place),
    Raw(bool, Place),
    /// The type of both sides comes along, or of the left one for a shift.
    Bin(BinOp, &'static [Val; 2], Ty, Ty),
    Neg(Val, Ty),
    Not(Val, Ty),
    Cast(Val, Ty, Ty),
    Unsize(Val, Ty, Ty),
    FnPtr(Ty, Ty),
    Agg(Agg, Ty, &'static [Val]),
    Repeat(Val, Ty),
    Len(Place),
    /// Which variant it is, by its place in the list.
    Discr(Place),
}
#[derive(Clone, Copy, Debug)]
pub enum Callee {
    Fn(u32, Tys, Option<&'static Said>),
    Ptr(Val, Ty),
    /// Something of this type that has one of the `Fn` traits. It's the first argument.
    By(Fns, Ty),
}
#[derive(Clone, Copy, Debug)]
pub enum Step {
    Set(Place, Rv),
    Call(Place, Callee, &'static [Val]),
    Drop(Place),
    /// Give back a box, of which the value is gone already.
    Free(Place),
    /// Nothing may use this any more.
    Dead(Loc),
    /// Stop unless this number is a place in that. Until the last use of the number, that place holds, as for `Hold`.
    Bound(Loc, Place),
    /// What is in this place was looked at, and until the last use of the local that is counted on. So until then nothing changes
    /// it, or what leads to it. Nothing happens here when the program runs.
    Hold(Loc, Place),
}
#[derive(Clone, Copy, Debug)]
pub enum End {
    Goto(Blk),
    Switch(Val, Ty, &'static [(i128, Blk)], Blk),
    Return,
    Never,
}
#[derive(Clone, Debug)]
pub struct Block {
    pub steps: Vec<(Step, Span)>,
    pub end: End,
    pub span: Span,
}
#[derive(Clone, Copy, Debug)]
pub struct Var {
    pub ty: Ty,
    pub name: Option<Sym>,
    pub mutable: bool,
    pub span: Span,
}
/// The first local is what's returned, and the next ones are the parameters.
#[derive(Debug)]
pub struct Body {
    pub vars: Vec<Var>,
    pub params: usize,
    pub blocks: Vec<Block>,
    /// What a constant refers to, which stays after it's worked out.
    pub stay: Vec<Loc>,
    /// The types that someone wrote for locals, if they name a lifetime.
    pub said: Vec<(Loc, Ty)>,
    /// The same for what a pattern takes apart: that has to fit there.
    pub fits: Vec<(Place, Ty)>,
    pub span: Span,
}
impl Body {
    pub fn place_ty(&self, p: Place) -> Ty {
        p.path.last().map_or(self.vars[p.local as usize].ty, |l| l.1)
    }
}
impl End {
    pub fn each(&self, mut f: impl FnMut(Blk)) {
        match self {
            End::Goto(b) => f(*b),
            End::Switch(_, _, l, d) => {
                l.iter().for_each(|x| f(x.1));
                f(*d)
            }
            _ => {}
        }
    }
}

impl std::fmt::Display for Body {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        for (i, v) in self.vars.iter().enumerate() {
            writeln!(f, "  _{i}: {} {}", v.ty, v.name.map_or("", |n| n.str()))?;
        }
        for (i, b) in self.blocks.iter().enumerate() {
            writeln!(f, " {i}:")?;
            for (s, _) in &b.steps {
                writeln!(f, "  {s:?}")?;
            }
            writeln!(f, "  {:?}", b.end)?;
        }
        Ok(())
    }
}

/// The values that a step uses.
pub fn uses(s: &Step, f: &mut dyn FnMut(&Val)) {
    match s {
        Step::Set(_, r) => match r {
            Rv::Use(v) | Rv::Neg(v, _) | Rv::Not(v, _) | Rv::Cast(v, ..) | Rv::Unsize(v, ..) | Rv::Repeat(v, _) => f(v),
            Rv::Bin(_, [a, b], ..) => {
                f(a);
                f(b);
            }
            Rv::Agg(_, _, l) => l.iter().for_each(f),
            Rv::Ref(..) | Rv::Raw(..) | Rv::FnPtr(..) | Rv::Len(_) | Rv::Discr(_) => {}
        },
        Step::Call(_, c, l) => {
            if let Callee::Ptr(v, _) = c {
                f(v);
            }
            l.iter().for_each(f);
        }
        Step::Drop(_) | Step::Free(_) | Step::Dead(_) | Step::Bound(..) | Step::Hold(..) => {}
    }
}
