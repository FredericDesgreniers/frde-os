use crate::ty::*;
use frde_base::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinOp {
    Add, Sub, Mul, Div, Rem, And, Or, Xor, Shl, Shr, Eq, Ne, Lt, Le, Gt, Ge,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum FnTrait {
    Fn,
    FnMut,
    FnOnce,
}

pub type Blk = u32;
pub type Loc = u32;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Pj {
    Deref,
    Field(u32),
    AsVariant(u32),
    CheckedIndex(Loc),
    Nth { at: u64, len_at_least: u64 },
    NthLastOfSlice { at_from_1: u64, len_at_least: u64 },
    Rest { without_first: u64, without_last: u64 },
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Overlap {
    Never,
    Same,
    Maybe,
}
impl Pj {
    pub fn overlap_in_one_list(self, o: Pj, array_len: Option<u64>) -> Overlap {
        let never = |is: bool| if is { Overlap::Never } else { Overlap::Maybe };
        let same = |is: bool| if is { Overlap::Same } else { Overlap::Never };
        match (self, o) {
            (Pj::Nth { at: a, .. }, Pj::Nth { at: b, .. }) | (Pj::NthLastOfSlice { at_from_1: a, .. }, Pj::NthLastOfSlice { at_from_1: b, .. }) => same(a == b),
            (Pj::Nth { at: a, len_at_least: n }, Pj::NthLastOfSlice { at_from_1: b, len_at_least: m }) | (Pj::NthLastOfSlice { at_from_1: b, len_at_least: m }, Pj::Nth { at: a, len_at_least: n }) => never(a + b < n.max(m)),
            (Pj::Nth { at: n, .. }, Pj::Rest { without_first: from, without_last: to }) | (Pj::Rest { without_first: from, without_last: to }, Pj::Nth { at: n, .. }) => never(n < from || array_len.is_some_and(|l| n + to >= l)),
            (Pj::NthLastOfSlice { at_from_1: n, .. }, Pj::Rest { without_last: to, .. }) | (Pj::Rest { without_last: to, .. }, Pj::NthLastOfSlice { at_from_1: n, .. }) => never(n <= to),
            (Pj::Rest { without_first: a, without_last: x }, Pj::Rest { without_first: b, without_last: y }) => {
                if (a, x) == (b, y) { Overlap::Same } else { never(array_len.is_some_and(|l| a + y >= l || b + x >= l)) }
            }
            (Pj::CheckedIndex(_), _) | (_, Pj::CheckedIndex(_)) => Overlap::Maybe,
            (Pj::Deref | Pj::Field(_) | Pj::AsVariant(_), _) | (_, Pj::Deref | Pj::Field(_) | Pj::AsVariant(_)) => Overlap::Maybe,
        }
    }
}
pub fn array_len(t: Ty) -> Option<u64> {
    let Kind::Array(_, n) = *t else { return None };
    if let Kind::Const(n) = *n { Some(n as u64) } else { None }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Place {
    pub local: Loc,
    pub path: &'static [(Pj, Ty)],
}
impl Place {
    pub fn of(local: Loc) -> Place {
        Place { local, path: &[] }
    }
    pub fn to(self, p: Pj, leads_to: Ty) -> Place {
        let mut path = Vec::with_capacity(self.path.len() + 1);
        path.extend_from_slice(self.path);
        path.push((p, leads_to));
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
#[derive(Debug, PartialEq)]
pub struct WrittenArgs {
    pub type_before_name: Option<Ty>,
    pub types_or_error: Tys,
    pub lives_or_to_find: Tys,
}
#[derive(Clone, Copy, Debug)]
pub struct Int128AlignedTo8(u64, u64);
const _: () = assert!(align_of::<Step>() == 8);
impl Int128AlignedTo8 {
    pub fn get(self) -> i128 {
        (self.1 as i128) << 64 | self.0 as i128
    }
}
#[derive(Clone, Copy, Debug)]
pub enum Con {
    Int(Int128AlignedTo8),
    Float(f64),
    Str(Sym),
    Bytes(Sym),
    NamedConst(u32, &'static (Tys, Option<&'static WrittenArgs>)),
    ConstParam(Ty),
    AllInItsType,
    FnWithWritten(&'static WrittenArgs),
    AddressOfUnnamedConst(&'static Body),
    AddressOfStatic(u32),
}
impl Con {
    pub fn int(n: i128) -> Con {
        Con::Int(Int128AlignedTo8(n as u64, (n >> 64) as u64))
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
type LeftTy = Ty;
type RightTy = Ty;
#[derive(Clone, Copy, Debug)]
pub enum Rv {
    Use(Val),
    Ref(bool, Place),
    Raw(bool, Place),
    Bin(BinOp, &'static [Val; 2], LeftTy, RightTy),
    Neg(Val, Ty),
    Not(Val, Ty),
    Cast(Val, Ty, Ty),
    Unsize(Val, Ty, Ty),
    FnPtr(Ty, Ty),
    Agg(Agg, Ty, &'static [Val]),
    Repeat(Val, Ty),
    Len(Place),
    VariantIndex(Place),
}
#[derive(Clone, Copy, Debug)]
pub enum Callee {
    Fn(u32, Tys, Option<&'static WrittenArgs>),
    Ptr(Val, Ty),
    ByTraitOfFirstArg(FnTrait, Ty),
}
#[derive(Clone, Copy, Debug)]
pub enum Step {
    Set(Place, Rv),
    Call(Place, Callee, &'static [Val]),
    Drop(Place),
    FreeEmptiedBox(Place),
    Dead(Loc),
    CheckIndex { index: Loc, list: Place },
    KeepFixed { place: Place, while_used: Loc },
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
#[derive(Debug)]
pub struct Body {
    pub vars: Vec<Var>,
    pub params: usize,
    pub blocks: Vec<Block>,
    pub outlive_the_const: Vec<Loc>,
    pub lent_forever: Vec<Loc>,
    pub written_types_with_lives: Vec<(Loc, Ty)>,
    pub written_types_of_patterns: Vec<(Place, Ty)>,
    pub span: Span,
}
impl Body {
    pub const RETURNED: Loc = 0;
    pub fn param_locals(&self) -> std::ops::RangeInclusive<Loc> {
        1..=self.params as Loc
    }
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

pub fn each_value_used(s: &Step, f: &mut dyn FnMut(&Val)) {
    match s {
        Step::Set(_, r) => match r {
            Rv::Use(v) | Rv::Neg(v, _) | Rv::Not(v, _) | Rv::Cast(v, ..) | Rv::Unsize(v, ..) | Rv::Repeat(v, _) => f(v),
            Rv::Bin(_, [a, b], ..) => {
                f(a);
                f(b);
            }
            Rv::Agg(_, _, l) => l.iter().for_each(f),
            Rv::Ref(..) | Rv::Raw(..) | Rv::FnPtr(..) | Rv::Len(_) | Rv::VariantIndex(_) => {}
        },
        Step::Call(_, c, l) => {
            if let Callee::Ptr(v, _) = c {
                f(v);
            }
            l.iter().for_each(f);
        }
        Step::Drop(_) | Step::FreeEmptiedBox(_) | Step::Dead(_) | Step::CheckIndex { .. } | Step::KeepFixed { .. } => {}
    }
}
