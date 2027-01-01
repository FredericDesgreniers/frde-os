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
    IntCharOrBool(i128),
    Float(f64),
    Str(Sym),
    Bytes(Sym),
    Local(u32),
    Static(u32),
    Const(u32, Tys, Option<&'static WrittenArgs>),
    ConstParam(Ty),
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
    DerefByTrait(bool, E<'t>),
    Index(E<'t>, E<'t>),
    IndexByTrait(bool, E<'t>, E<'t>),
    Field(E<'t>, u32),
    Call(E<'t>, &'t [E<'t>]),
    CallByTrait(E<'t>, &'t [E<'t>]),
    Tuple(&'t [E<'t>]),
    Array(&'t [E<'t>]),
    Repeat(E<'t>, Ty),
    Adt(u32, u32, &'t [(u32, E<'t>)], Option<E<'t>>),
    Block(&'t [St<'t>], Option<E<'t>>),
    If(E<'t>, E<'t>, Option<E<'t>>),
    Let(Pt<'t>, E<'t>),
    Match(E<'t>, &'t [Arm<'t>]),
    Loop(u32, E<'t>),
    LabeledBlock(u32, E<'t>),
    Break(u32, Option<E<'t>>),
    Continue(u32),
    Return(Option<E<'t>>),
    Closure(u32),
    Cast(E<'t>),
    OfWrittenType(E<'t>, Ty),
    NeverEnds(E<'t>),
    Unsize(E<'t>),
    AddressOfFn(E<'t>),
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
    Bind { local: u32, by_ref: Option<bool>, sub: Option<Pt<'t>> },
    Is(E<'t>),
    Range { from: Option<i128>, to: Option<i128>, with_end: bool },
    FloatRange { from: Option<f64>, to: Option<f64>, with_end: bool },
    Deref(Pt<'t>),
    Fields(u32, &'t [(u32, Pt<'t>)]),
    Slice(&'t [Pat<'t>], Option<Option<Pt<'t>>>, &'t [Pat<'t>]),
    Or(&'t [Pat<'t>]),
}

pub struct Local {
    pub name: Sym,
    pub expansion: u32,
    pub ty: Ty,
    pub mutable: bool,
    pub span: Span,
    pub in_closure_or_0: u32,
}
pub struct ClosureBody<'t> {
    pub id: u32,
    pub params: Vec<Pt<'t>>,
    pub ret: Ty,
    pub written_types_with_lives: Vec<Option<Ty>>,
    pub body: E<'t>,
    pub moves: bool,
    pub closure_around_or_0: u32,
    pub span: Span,
}
pub struct Checked<'t> {
    pub nodes: &'t Nodes,
    pub locals: Vec<Local>,
    pub params: Vec<Pt<'t>>,
    pub ret: Ty,
    pub body: E<'t>,
    pub closures: Vec<ClosureBody<'t>>,
    // WHY: what a closure holds can still say what these are, and is only known once its body is built.
    pub still_unknown: Vec<(Ty, Span)>,
    pub cx: Infer,
    pub generics: Tys,
    pub module: u32,
}
