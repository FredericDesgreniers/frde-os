//! Code with its types: what `check` makes of a body, and `build` turns into steps. All of it is gone after that, with the
//! `Nodes` that it's in.
use crate::{ast::BinOp, infer::Infer, mir::WrittenArgs, ty::*, util::*};

pub type E<'t> = &'t Ex<'t>;
#[derive(Clone, Copy, Debug)]
pub struct Ex<'t> {
    pub kind: EK<'t>,
    pub ty: Ty,
    pub span: Span,
}
#[derive(Clone, Copy, Debug)]
pub enum EK<'t> {
    /// Also characters and truth.
    Int(i128),
    Float(f64),
    Str(Sym),
    /// Without a zero at its end.
    Bytes(Sym),
    Local(u32),
    Static(u32),
    Const(u32, Tys, Option<&'static WrittenArgs>),
    /// What a parameter that is a constant stands for.
    Param(Ty),
    /// A function by its name, which is all in its type but the lifetimes that someone wrote.
    Fn(Option<&'static WrittenArgs>),
    Neg(E<'t>),
    Not(E<'t>),
    Bin(BinOp, E<'t>, E<'t>),
    And(E<'t>, E<'t>),
    Or(E<'t>, E<'t>),
    Assign(E<'t>, E<'t>),
    AssignOp(BinOp, E<'t>, E<'t>),
    Ref(bool, E<'t>),
    RawRef(bool, E<'t>),
    Deref(E<'t>),
    /// Through `Deref` or `DerefMut`.
    DerefBy(bool, E<'t>),
    Index(E<'t>, E<'t>),
    /// Through `Index` or `IndexMut`.
    IndexBy(bool, E<'t>, E<'t>),
    Field(E<'t>, u32),
    Call(E<'t>, &'t [E<'t>]),
    /// Something that has one of the `Fn` traits.
    CallBy(E<'t>, &'t [E<'t>]),
    Tuple(&'t [E<'t>]),
    Array(&'t [E<'t>]),
    Repeat(E<'t>, Ty),
    Adt(u32, u32, &'t [(u32, E<'t>)], Option<E<'t>>),
    Block(&'t [St<'t>], Option<E<'t>>),
    If(E<'t>, E<'t>, Option<E<'t>>),
    Let(Pt<'t>, E<'t>),
    Match(E<'t>, &'t [Arm<'t>]),
    Loop(u32, E<'t>),
    /// A block that `break` can leave.
    Label(u32, E<'t>),
    Break(u32, Option<E<'t>>),
    Continue(u32),
    Return(Option<E<'t>>),
    Closure(u32),
    Cast(E<'t>),
    /// The same value, of a type that someone wrote with a lifetime in it.
    Said(E<'t>, Ty),
    /// Something that never ends, where a value of any type may be.
    Never(E<'t>),
    /// A pointer to something of which the size is no longer known.
    Unsize(E<'t>),
    /// A function by its address.
    FnPtr(E<'t>),
    Contract(Contract, E<'t>),
    Error,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contract {
    Invariant,
    Proves,
}
#[derive(Clone, Copy, Debug)]
pub struct Arm<'t> {
    pub pat: Pt<'t>,
    pub guard: Option<E<'t>>,
    pub body: E<'t>,
}
#[derive(Clone, Copy, Debug)]
pub enum St<'t> {
    Let(Pt<'t>, Option<E<'t>>, Option<E<'t>>, Option<Ty>, Span),
    Expr(E<'t>),
}
pub type Pt<'t> = &'t Pat<'t>;
#[derive(Clone, Copy, Debug)]
pub struct Pat<'t> {
    pub kind: PK<'t>,
    pub ty: Ty,
    pub span: Span,
}
#[derive(Clone, Copy, Debug)]
pub enum PK<'t> {
    Wild,
    /// By value, or by reference that can or can't change it.
    Bind(u32, Option<bool>, Option<Pt<'t>>),
    Is(E<'t>),
    /// From, to, and whether that is included.
    Range(Option<i128>, Option<i128>, bool),
    FloatRange(Option<f64>, Option<f64>, bool),
    Deref(Pt<'t>),
    /// The variant and its fields. Also for tuples.
    Fields(u32, &'t [(u32, Pt<'t>)]),
    Slice(&'t [Pat<'t>], Option<Option<Pt<'t>>>, &'t [Pat<'t>]),
    Or(&'t [Pat<'t>]),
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
pub struct ClosureBody<'t> {
    pub id: u32,
    pub params: Vec<Pt<'t>>,
    pub ret: Ty,
    /// The types that someone wrote for its result and its parameters, if they name a lifetime.
    pub said: Vec<Option<Ty>>,
    pub body: E<'t>,
    pub moves: bool,
    /// The closure around it, from 1.
    pub around: u32,
    pub span: Span,
}
pub struct Checked<'t> {
    /// Where all of it is.
    pub nodes: &'t Nodes,
    pub locals: Vec<Local>,
    pub params: Vec<Pt<'t>>,
    pub ret: Ty,
    pub body: E<'t>,
    pub closures: Vec<ClosureBody<'t>>,
    pub cx: Infer,
    pub generics: Tys,
    pub module: u32,
}
