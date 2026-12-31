pub use crate::mir::BinOp;
use crate::{lex::Token, util::*};

pub type L<T> = &'static T;
pub type Ls<T> = &'static [T];

pub const ONLY_THE_COMPILER_WROTE_IT: u32 = u32::MAX;
#[derive(Clone, Copy, Debug)]
pub struct Name {
    pub sym: Sym,
    pub expansion: u32,
    pub span: Span,
}

#[derive(Clone, Copy, Debug)]
pub struct Attr {
    pub name: Sym,
    pub toks: Ls<Token>,
}
pub type Attrs = Ls<Attr>;
pub fn has(attrs: Attrs, name: Sym) -> bool {
    attrs.iter().any(|a| a.name == name)
}
pub fn attr(attrs: Attrs, name: Sym) -> Option<&'static Attr> {
    attrs.iter().find(|a| a.name == name)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Visibility {
    All,
    InThisModule,
    InTheModuleAbove,
    InTheCrate,
}
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub attrs: Attrs,
    pub visibility: Visibility,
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
    Mod { items_if_in_this_file: Option<Ls<Item>> },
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
    pub first_param_is_self: bool,
    pub ret: Option<L<Ty>>,
    pub body: Option<L<Body>>,
    pub is_unsafe: bool,
    pub abi: Option<Sym>,
    pub made_for_its_contract: Ls<Fn>,
    pub role: Role,
    pub must_never_fail: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    Plain,
    OutsideOfContract,
    InsideOfContract,
    AsWritten,
}
#[derive(Clone, Copy, Debug)]
pub struct Param {
    pub pat: L<Pat>,
    pub ty: L<Ty>,
}
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub words: ParsedOrNot,
    pub blocks: Ls<(L<Block>, IndexOfTheBlockAround)>,
    pub names_in_calls_of_macros: Ls<crate::unused::NameInAMacro>,
}
#[derive(Clone, Copy, Debug)]
pub enum ParsedOrNot {
    Parsed(L<Expr>),
    BlockForWhoeverNeedsIt { toks: Ls<Token>, rust: bool, features_of_its_crate: Ls<Sym> },
}
pub type IndexOfTheBlockAround = Option<usize>;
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
    pub visibility: Visibility,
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
    pub outlived: Ls<Sym>,
    pub items: Ls<Item>,
}
#[derive(Clone, Copy, Debug)]
pub struct Impl {
    pub generics: Generics,
    pub of: Option<L<Path>>,
    pub negative: bool,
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
    pub outlived: Ls<Sym>,
    pub ty: Option<L<Ty>>,
}
#[derive(Clone, Copy, Debug)]
pub struct UseTree {
    pub path: Ls<Name>,
    pub kind: UseKind,
}
#[derive(Clone, Copy, Debug)]
pub enum UseKind {
    As(Name),
    All,
    Several(Ls<UseTree>),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Generics {
    pub params: Ls<GParam>,
    pub wheres: Ls<Where>,
    pub lives: Ls<Sym>,
    pub outlives: Ls<(Outliver, Sym)>,
}
#[derive(Clone, Copy, Debug)]
pub enum Outliver {
    Life(Sym),
    Ty(L<Ty>),
}
#[derive(Clone, Copy, Debug)]
pub struct GParam {
    pub name: Name,
    pub type_if_const: Option<L<Ty>>,
    pub bounds: Ls<Bound>,
    pub default: Option<GArg>,
}
#[derive(Clone, Copy, Debug)]
pub struct Where {
    pub for_any: Ls<Sym>,
    pub ty: L<Ty>,
    pub bounds: Ls<Bound>,
}
#[derive(Clone, Copy, Debug)]
pub struct Bound {
    pub path: L<Path>,
    pub has_question_mark: bool,
    pub for_any: Ls<Sym>,
}

#[derive(Clone, Copy, Debug)]
pub struct Path {
    pub segs: Ls<Seg>,
    pub of: Option<TypeAsTrait>,
    pub global: bool,
    pub span: Span,
}
#[derive(Clone, Copy, Debug)]
pub struct TypeAsTrait {
    pub ty: L<Ty>,
    pub segs_of_the_trait: usize,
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
    Ref(bool, Option<Sym>, L<Ty>),
    Ptr(bool, L<Ty>),
    Slice(L<Ty>),
    Array(L<Ty>, L<Expr>),
    Tuple(Ls<Ty>),
    Fn { abi: Option<Sym>, params: Ls<Ty>, ret: Option<L<Ty>>, for_any: Ls<Sym>, is_unsafe: bool },
    Never,
    Infer,
    Dyn(Ls<Bound>, Option<Sym>),
    Impl(Ls<Bound>, Option<Sym>),
    OfSelfWithoutAType,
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
    pub value: Option<L<Expr>>,
    pub items: Ls<Item>,
    pub span: Span,
    pub end: Span,
}
pub type EndsInASemicolon = bool;
#[derive(Clone, Copy, Debug)]
pub enum Stmt {
    Let { pat: L<Pat>, ty: Option<L<Ty>>, init: Option<L<Expr>>, els: Option<L<Block>>, span: Span },
    Expr(L<Expr>, EndsInASemicolon),
}

#[derive(Clone, Copy, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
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
#[derive(Clone, Copy, Debug)]
pub enum FormatPiece {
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
    CallByName(L<Path>, Ls<(Name, L<Expr>)>),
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
    Const(L<Block>),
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
    Format(Ls<FormatPiece>, Ls<Expr>),
    Underscore,
    Paren(L<Expr>),
}
