//! Code with its types: what `check` makes of a body, and `build` turns into steps.
use crate::{ast::BinOp, infer::Infer, mir::Said, ty::*, util::*};

pub type E = &'static Ex;
#[derive(Clone, Copy, Debug)]
pub struct Ex {
    pub kind: EK,
    pub ty: Ty,
    pub span: Span,
}
#[derive(Clone, Copy, Debug)]
pub enum EK {
    /// Also characters and truth.
    Int(i128),
    Float(f64),
    Str(Sym),
    /// Without a zero at its end.
    Bytes(Sym),
    Local(u32),
    Static(u32),
    Const(u32, Tys, Option<&'static Said>),
    /// What a parameter that is a constant stands for.
    Param(Ty),
    /// A function by its name, which is all in its type but the lifetimes that someone wrote.
    Fn(Option<&'static Said>),
    Neg(E),
    Not(E),
    Bin(BinOp, E, E),
    And(E, E),
    Or(E, E),
    Assign(E, E),
    AssignOp(BinOp, E, E),
    Ref(bool, E),
    RawRef(bool, E),
    Deref(E),
    /// Through `Deref` or `DerefMut`.
    DerefBy(bool, E),
    Index(E, E),
    /// Through `Index` or `IndexMut`.
    IndexBy(bool, E, E),
    Field(E, u32),
    Call(E, &'static [E]),
    /// Something that has one of the `Fn` traits.
    CallBy(E, &'static [E]),
    Tuple(&'static [E]),
    Array(&'static [E]),
    Repeat(E, Ty),
    Adt(u32, u32, &'static [(u32, E)], Option<E>),
    Block(&'static [St], Option<E>),
    If(E, E, Option<E>),
    Let(Pt, E),
    Match(E, &'static [Arm]),
    Loop(u32, E),
    /// A block that `break` can leave.
    Label(u32, E),
    Break(u32, Option<E>),
    Continue(u32),
    Return(Option<E>),
    Closure(u32),
    Cast(E),
    /// The same value, of a type that someone wrote with a lifetime in it.
    Said(E, Ty),
    /// Something that never ends, where a value of any type may be.
    Never(E),
    /// A pointer to something of which the size is no longer known.
    Unsize(E),
    /// A function by its address.
    FnPtr(E),
    Contract(Contract, E),
    Error,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contract {
    Invariant,
    Proves,
}
#[derive(Clone, Copy, Debug)]
pub struct Arm {
    pub pat: Pt,
    pub guard: Option<E>,
    pub body: E,
}
#[derive(Clone, Copy, Debug)]
pub enum St {
    Let(Pt, Option<E>, Option<E>, Option<Ty>, Span),
    Expr(E),
}
pub type Pt = &'static Pat;
#[derive(Clone, Copy, Debug)]
pub struct Pat {
    pub kind: PK,
    pub ty: Ty,
    pub span: Span,
}
#[derive(Clone, Copy, Debug)]
pub enum PK {
    Wild,
    /// By value, or by reference that can or can't change it.
    Bind(u32, Option<bool>, Option<Pt>),
    Is(E),
    /// From, to, and whether that is included.
    Range(Option<i128>, Option<i128>, bool),
    FloatRange(Option<f64>, Option<f64>, bool),
    Deref(Pt),
    /// The variant and its fields. Also for tuples.
    Fields(u32, &'static [(u32, Pt)]),
    Slice(&'static [Pat], Option<Option<Pt>>, &'static [Pat]),
    Or(&'static [Pat]),
}

pub struct Local {
    pub name: Sym,
    pub ctx: u32,
    pub ty: Ty,
    pub mutable: bool,
    pub span: Span,
    /// The closure it belongs to, from 1.
    pub owner: u32,
}
pub struct ClosureBody {
    pub id: u32,
    pub params: Vec<Pt>,
    pub ret: Ty,
    /// The types that someone wrote for its result and its parameters, if they name a lifetime.
    pub said: Vec<Option<Ty>>,
    pub body: E,
    pub moves: bool,
    /// The closure around it, from 1.
    pub around: u32,
    pub span: Span,
}
pub struct Checked {
    pub locals: Vec<Local>,
    pub params: Vec<Pt>,
    pub ret: Ty,
    pub body: E,
    pub closures: Vec<ClosureBody>,
    pub cx: Infer,
    pub generics: Tys,
    pub module: u32,
}
