//! What the source says, before anyone asks what it means. Everything lives as long as the compiler.
use crate::{lex::Token, util::*};

pub type L<T> = &'static T;
pub type Ls<T> = &'static [T];

#[derive(Clone, Copy, Debug)]
pub struct Name {
    pub sym: Sym,
    pub ctx: u32,
    pub span: Span,
}

#[derive(Clone, Copy, Debug)]
pub struct Attr {
    pub name: Sym,
    /// Between its brackets or after its `=`.
    pub toks: Ls<Token>,
}
pub type Attrs = Ls<Attr>;
pub fn has(attrs: Attrs, name: Sym) -> bool {
    attrs.iter().any(|a| a.name == name)
}
pub fn attr(attrs: Attrs, name: Sym) -> Option<&'static Attr> {
    attrs.iter().find(|a| a.name == name)
}

/// Who can use something: `pub`, or only a module and what is in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seen {
    All,
    Here,
    /// `pub(super)`
    Above,
    /// `pub(crate)`
    Crate,
}
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub attrs: Attrs,
    pub seen: Seen,
    pub name: Name,
    pub kind: ItemKind,
}

#[derive(Clone, Copy, Debug)]
pub enum ItemKind {
    Fn(L<Fn>),
    Struct(L<Struct>),
    Enum(L<Enum>),
    Trait(L<Trait>),
    Impl(L<Impl>),
    Const(L<Const>),
    Static(L<Const>),
    Alias(L<Alias>),
    /// Its items, unless they're in a file of their own.
    Mod(Option<Ls<Item>>),
    Use(L<UseTree>),
    MacroRules(Ls<Token>),
    MacroCall(L<Path>, Ls<Token>),
    Extern(Ls<Item>),
    ExternCrate(Sym),
}

#[derive(Clone, Copy, Debug)]
pub struct Fn {
    pub attrs: Attrs,
    pub name: Name,
    pub generics: Generics,
    pub params: Ls<Param>,
    /// The first parameter is `self`.
    pub has_self: bool,
    pub ret: Option<L<Ty>>,
    pub body: Option<L<Body>>,
    pub is_unsafe: bool,
    pub abi: Option<Sym>,
    /// What it's made of, if it asks for something or promises something.
    pub parts: Ls<Fn>,
    pub role: Role,
    /// Whether it has to be shown that nothing in it can fail.
    pub prove: bool,
}
/// A function with a contract is three: see `contract.rs`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    Plain,
    /// What others call. It looks at what is asked for, and relies on what was promised.
    Door,
    /// It relies on what is asked for, and looks at what was promised.
    Inside,
    /// What was written.
    Core,
}
#[derive(Clone, Copy, Debug)]
pub struct Param {
    pub pat: L<Pat>,
    pub ty: L<Ty>,
}
/// Code, with the blocks in it that declare items, each with the one it's in.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub expr: L<Expr>,
    pub blocks: Ls<(L<Block>, Option<usize>)>,
}
#[derive(Clone, Copy, Debug)]
pub struct Struct {
    pub generics: Generics,
    pub fields: Fields,
    pub is_union: bool,
}
#[derive(Clone, Copy, Debug)]
pub enum Fields {
    Unit,
    Tuple(Ls<Field>),
    Named(Ls<Field>),
}
impl Fields {
    pub fn all(&self) -> Ls<Field> {
        match self {
            Fields::Unit => &[],
            Fields::Tuple(f) | Fields::Named(f) => f,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub attrs: Attrs,
    pub seen: Seen,
    pub name: Name,
    pub ty: L<Ty>,
}
#[derive(Clone, Copy, Debug)]
pub struct Enum {
    pub generics: Generics,
    pub variants: Ls<Variant>,
}
#[derive(Clone, Copy, Debug)]
pub struct Variant {
    pub attrs: Attrs,
    pub name: Name,
    pub fields: Fields,
    pub value: Option<L<Body>>,
}
#[derive(Clone, Copy, Debug)]
pub struct Trait {
    pub is_unsafe: bool,
    pub generics: Generics,
    pub supers: Ls<Bound>,
    /// The lifetimes that it outlives.
    pub lasts: Ls<Sym>,
    pub items: Ls<Item>,
}
#[derive(Clone, Copy, Debug)]
pub struct Impl {
    pub generics: Generics,
    pub of: Option<L<Path>>,
    pub negative: bool,
    /// `unsafe impl`
    pub is_unsafe: bool,
    pub ty: L<Ty>,
    pub items: Ls<Item>,
}
#[derive(Clone, Copy, Debug)]
pub struct Const {
    pub ty: L<Ty>,
    pub value: Option<L<Body>>,
    pub mutable: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct Alias {
    pub generics: Generics,
    pub bounds: Ls<Bound>,
    pub lasts: Ls<Sym>,
    pub ty: Option<L<Ty>>,
}
#[derive(Clone, Copy, Debug)]
pub struct UseTree {
    pub path: Ls<Name>,
    pub kind: UseKind,
}
#[derive(Clone, Copy, Debug)]
pub enum UseKind {
    /// Under this name.
    One(Name),
    All,
    Several(Ls<UseTree>),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Generics {
    pub params: Ls<GParam>,
    pub wheres: Ls<Where>,
    pub lives: Ls<Sym>,
    /// What the first is outlives the second.
    pub outlives: Ls<(Lived, Sym)>,
}
#[derive(Clone, Copy, Debug)]
pub enum Lived {
    Life(Sym),
    Ty(L<Ty>),
}
#[derive(Clone, Copy, Debug)]
pub struct GParam {
    pub name: Name,
    /// The type of a constant.
    pub konst: Option<L<Ty>>,
    pub bounds: Ls<Bound>,
    pub default: Option<GArg>,
}
#[derive(Clone, Copy, Debug)]
pub struct Where {
    pub lives: Ls<Sym>,
    pub ty: L<Ty>,
    pub bounds: Ls<Bound>,
}
/// Lifetimes among bounds are kept elsewhere.
#[derive(Clone, Copy, Debug)]
pub struct Bound {
    pub path: L<Path>,
    /// `?Sized`
    pub maybe: bool,
    /// It holds for any of these.
    pub lives: Ls<Sym>,
}

#[derive(Clone, Copy, Debug)]
pub struct Path {
    pub segs: Ls<Seg>,
    /// `<T as Trait>::...`: the type, and how many segments are the trait.
    pub of: Option<(L<Ty>, usize)>,
    pub global: bool,
    pub span: Span,
}
#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub name: Name,
    pub args: Option<L<GArgs>>,
}
#[derive(Clone, Copy, Debug)]
pub struct GArgs {
    pub lives: Ls<Sym>,
    pub args: Ls<GArg>,
    pub binds: Ls<(Name, Bind)>,
}
#[derive(Clone, Copy, Debug)]
pub enum GArg {
    Ty(L<Ty>),
    Const(L<Expr>),
}
#[derive(Clone, Copy, Debug)]
pub enum Bind {
    Is(L<Ty>),
    Bounds(Ls<Bound>),
}

#[derive(Clone, Copy, Debug)]
pub struct Ty {
    pub kind: TyKind,
    pub span: Span,
}
#[derive(Clone, Copy, Debug)]
pub enum TyKind {
    Path(L<Path>),
    /// Mutable, and its lifetime if it has a name.
    Ref(bool, Option<Sym>, L<Ty>),
    Ptr(bool, L<Ty>),
    Slice(L<Ty>),
    Array(L<Ty>, L<Expr>),
    Tuple(Ls<Ty>),
    /// The last ones can be any.
    Fn(Option<Sym>, Ls<Ty>, Option<L<Ty>>, Ls<Sym>, bool),
    Never,
    Infer,
    Dyn(Ls<Bound>, Option<Sym>),
    Impl(Ls<Bound>, Option<Sym>),
    /// What `self` is without a type.
    SelfTy,
}

#[derive(Clone, Copy, Debug)]
pub struct Pat {
    pub kind: PatKind,
    pub span: Span,
}
#[derive(Clone, Copy, Debug)]
pub enum PatKind {
    Wild,
    Rest,
    Bind { by_ref: Option<bool>, mutable: bool, name: Name, sub: Option<L<Pat>> },
    Lit(L<Expr>),
    Range(Option<L<Expr>>, Option<L<Expr>>, bool),
    Ref(L<Pat>, bool),
    Tuple(Ls<Pat>),
    Path(L<Path>),
    TupleStruct(L<Path>, Ls<Pat>),
    Struct(L<Path>, Ls<(Name, Pat)>, bool),
    Slice(Ls<Pat>),
    Or(Ls<Pat>),
}

#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub stmts: Ls<Stmt>,
    /// The value of the block.
    pub last: Option<L<Expr>>,
    pub items: Ls<Item>,
    pub span: Span,
    pub end: Span,
}
#[derive(Clone, Copy, Debug)]
pub enum Stmt {
    Let { pat: L<Pat>, ty: Option<L<Ty>>, init: Option<L<Expr>>, els: Option<L<Block>>, span: Span },
    /// Whether it ends in a semicolon.
    Expr(L<Expr>, bool),
}

#[derive(Clone, Copy, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinOp {
    Add, Sub, Mul, Div, Rem, And, Or, Xor, Shl, Shr, Eq, Ne, Lt, Le, Gt, Ge,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lit {
    Int(u128, Sym),
    Float(Sym, Sym),
    Str(Sym),
    ByteStr(Sym),
    CStr(Sym),
    Char(u32),
    Byte(u8),
    Bool(bool),
}
#[derive(Clone, Copy, Debug)]
pub struct Arm {
    pub pat: L<Pat>,
    pub guard: Option<L<Expr>>,
    pub body: L<Expr>,
}
#[derive(Clone, Copy, Debug)]
pub struct Closure {
    pub moves: bool,
    pub params: Ls<(L<Pat>, Option<L<Ty>>)>,
    pub ret: Option<L<Ty>>,
    pub body: L<Expr>,
}
/// A piece of what `format_args!` was given.
#[derive(Clone, Copy, Debug)]
pub enum Piece {
    Text(Sym),
    Arg { arg: usize, how: Sym, flags: u32, fill: char, align: u8, width: Count, precision: Count },
}
#[derive(Clone, Copy, Debug)]
pub enum Count {
    None,
    Is(usize),
    Arg(usize),
}
#[derive(Clone, Copy, Debug)]
pub enum ExprKind {
    Lit(Lit),
    Path(L<Path>),
    Neg(L<Expr>),
    Not(L<Expr>),
    Deref(L<Expr>),
    Ref(bool, L<Expr>),
    RawRef(bool, L<Expr>),
    Bin(BinOp, L<Expr>, L<Expr>),
    And(L<Expr>, L<Expr>),
    Or(L<Expr>, L<Expr>),
    Assign(L<Expr>, L<Expr>),
    AssignOp(BinOp, L<Expr>, L<Expr>),
    Call(L<Expr>, Ls<Expr>),
    Method(L<Expr>, L<Seg>, Ls<Expr>),
    Field(L<Expr>, Name),
    Index(L<Expr>, L<Expr>),
    Range(Option<L<Expr>>, Option<L<Expr>>, bool),
    Tuple(Ls<Expr>),
    Array(Ls<Expr>),
    Repeat(L<Expr>, L<Expr>),
    Struct(L<Path>, Ls<(Name, L<Expr>)>, Option<L<Expr>>),
    Block(L<Block>, Option<Name>),
    Unsafe(L<Block>),
    Const(L<Body>),
    If(L<Expr>, L<Block>, Option<L<Expr>>),
    Let(L<Pat>, L<Expr>),
    Match(L<Expr>, Ls<Arm>),
    Loop(L<Block>, Option<Name>),
    While(L<Expr>, L<Block>, Option<Name>),
    For(L<Pat>, L<Expr>, L<Block>, Option<Name>),
    Break(Option<Name>, Option<L<Expr>>),
    Continue(Option<Name>),
    Return(Option<L<Expr>>),
    Closure(L<Closure>),
    Cast(L<Expr>, L<Ty>),
    Try(L<Expr>),
    Macro(L<Path>, Ls<Token>),
    Format(Ls<Piece>, Ls<Expr>),
    /// `_` on the left of an assignment.
    Under,
    Paren(L<Expr>),
}
