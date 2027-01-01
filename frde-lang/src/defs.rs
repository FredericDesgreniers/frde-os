use crate::{
    ast::{self, Attrs, Body, GArg, ItemKind, Ls, Name, Path, TyKind, UseKind, L},
    lex::{Token, P, T},
    mac::{self, Macro},
    parse::Parser,
    ty::*,
    util::*,
};
use std::{
    cell::RefCell,
    sync::{
        atomic::{AtomicPtr, AtomicU32, Ordering::*},
        OnceLock, RwLock,
    },
};

pub struct Table<T: 'static> {
    slots: [AtomicPtr<T>; MOST],
    len: AtomicU32,
}
const MOST: usize = 1 << 18;
impl<T> Table<T> {
    pub const fn new() -> Table<T> {
        Table { slots: [const { AtomicPtr::new(std::ptr::null_mut()) }; MOST], len: AtomicU32::new(0) }
    }
    pub fn add(&self, v: T) -> u32 {
        let n = self.len.fetch_add(1, Relaxed);
        if n as usize >= MOST {
            crate::ends::stop_because_there_is_no_room_for_all_it_needs();
        }
        self.slots[n as usize].store(Box::leak(Box::new(v)), Release);
        n
    }
    #[inline]
    pub fn get(&self, n: u32) -> &'static T {
        // SAFETY: a number is only known once its thing is there, and nothing is taken out again.
        unsafe { &*self.slots[n as usize].load(Acquire) }
    }
    pub fn len(&self) -> u32 {
        self.len.load(Relaxed)
    }
}

static MODS: Table<Module> = Table::new();
static ADTS: Table<Adt> = Table::new();
static TRAITS: Table<Trait> = Table::new();
static IMPLS: Table<Impl> = Table::new();
static FNS: Table<Fn> = Table::new();
static CONSTS: Table<Const> = Table::new();
static ALIASES: Table<Alias> = Table::new();

macro_rules! get {
    ($($f:ident $n:ident $table:ident $t:ty;)*) => { $(
        #[inline]
        pub fn $f(n: u32) -> &'static $t { $table.get(n) }
        pub fn $n() -> u32 { $table.len() }
    )* };
}
get! {
    module modules MODS Module;
    adt adts ADTS Adt;
    trait_ traits TRAITS Trait;
    impl_ impls IMPLS Impl;
    func funcs FNS Fn;
    konst konsts CONSTS Const;
}
pub fn alias(n: u32) -> &'static Alias {
    ALIASES.get(n)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Def {
    Mod(u32),
    Adt(u32),
    Trait(u32),
    Alias(u32),
    Prim(Sym),
    Fn(u32),
    Const(u32),
    Ctor(u32, u32),
    Variant(u32, u32),
}

#[derive(Default)]
pub struct Names {
    pub types: Map<Sym, (Def, u32)>,
    pub values: Map<Sym, (Def, u32)>,
    pub macros: Map<Sym, &'static Macro>,
    pub globs: Vec<(Def, u32)>,
    pub imported_without_a_name: Vec<u32>,
}

pub struct Module {
    pub name: Sym,
    pub parent: Option<u32>,
    pub around: Option<u32>,
    pub root: u32,
    pub rust: bool,
    macros_are_in_the_parent_too: bool,
    pub names: RwLock<Names>,
    frozen: OnceLock<Names>,
    traits: OnceLock<Set<u32>>,
}
impl Module {
    fn read<R>(&self, f: impl FnOnce(&Names) -> R) -> R {
        match self.frozen.get() {
            Some(n) => f(n),
            None => f(&self.names.read().unwrap()),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Owner {
    None,
    Impl(u32),
    Trait(u32),
}

type IsConst = bool;
#[derive(Clone, Default)]
pub struct Generics {
    pub names: Vec<(Sym, IsConst)>,
    pub ast: Vec<ast::Generics>,
    pub of_trait: Option<u32>,
    pub module: u32,
    pub unsized_: Vec<bool>,
    pub lives: Vec<Sym>,
}
impl Generics {
    pub fn identity(&self) -> Tys {
        list(&self.names.iter().enumerate().map(|(i, (n, _))| mk(Kind::Param(i as u32, *n))).collect::<Vec<_>>())
    }
    pub fn identity_with_lives(&self) -> Tys {
        let lives = self.lives.iter().enumerate().map(|(i, n)| mk(Kind::Param(FIRST_LIFE_PARAM + i as u32, *n)));
        list(&self.identity().iter().copied().chain(lives).collect::<Vec<_>>())
    }
    fn with(&self, g: ast::Generics, module: u32) -> Generics {
        let mut out = self.clone();
        out.module = module;
        out.names.extend(g.params.iter().map(|p| (p.name.sym, p.type_if_const.is_some())));
        out.unsized_.extend(g.params.iter().map(|p| {
            let named = |w: &ast::Where| matches!(w.ty.kind, TyKind::Path(q) if q.of.is_none() && q.segs.len() == 1 && q.segs[0].name.sym == p.name.sym);
            p.bounds.iter().any(|b| b.has_question_mark) || g.wheres.iter().any(|w| named(w) && w.bounds.iter().any(|b| b.has_question_mark))
        }));
        for w in g.wheres.iter().filter(|w| w.bounds.iter().any(|b| !b.has_question_mark && b.path.segs.last().is_some_and(|s| s.name.sym.str() == "Sized"))) {
            if let TyKind::Path(q) = w.ty.kind {
                if let (None, [s]) = (q.of, q.segs) {
                    out.names.iter().zip(&mut out.unsized_).filter(|(n, _)| n.0 == s.name.sym).for_each(|(_, u)| *u = false);
                }
            }
        }
        out.lives.extend(g.lives);
        out.ast.push(g);
        out
    }
}

pub struct Field {
    pub name: Sym,
    pub public: u32,
    pub ast: L<ast::Ty>,
    // WHY: what is counted are values of the type's first parameter that are in memory. The library says so with `#[count]`, and it's up to its `unsafe` code that it stays so.
    pub is_how_many_or_a_place_among_them: bool,
    pub is_beside_what_it_holds: bool,
}
pub struct Variant {
    pub name: Name,
    pub fields: Vec<Field>,
    pub ast: ast::Fields,
    pub value: Option<L<Body>>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Struct,
    Enum,
    Union,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Repr {
    pub c: bool,
    pub packed: bool,
    pub transparent: bool,
    pub align: u64,
    pub int: Option<Int>,
}
pub struct Adt {
    pub name: Name,
    pub module: u32,
    pub shape: Shape,
    pub generics: Generics,
    pub variants: Vec<Variant>,
    pub repr: Repr,
    pub attrs: Attrs,
    pub lang: Option<Sym>,
    fields: OnceLock<Vec<Vec<Ty>>>,
    numbers: OnceLock<Vec<i128>>,
    preds: OnceLock<Vec<Pred>>,
}
pub struct AssocTy {
    pub name: Sym,
    pub ast: L<ast::Alias>,
    bounds: OnceLock<Vec<Pred>>,
}
pub struct Trait {
    pub name: Name,
    pub module: u32,
    pub generics: Generics,
    pub ast: L<ast::Trait>,
    pub lang: Option<Sym>,
    pub fns: Vec<(Sym, u32)>,
    pub types: Vec<AssocTy>,
    pub consts: Vec<(Sym, u32)>,
    supers: OnceLock<Vec<Pred>>,
    preds: OnceLock<Vec<Pred>>,
}
pub struct Impl {
    pub module: u32,
    pub generics: Generics,
    pub ast: L<ast::Impl>,
    pub span: Span,
    pub fns: Vec<(Sym, u32)>,
    pub types: Vec<(Sym, L<ast::Alias>, OnceLock<Ty>)>,
    pub consts: Vec<(Sym, u32)>,
    type_and_trait: OnceLock<(Ty, Option<(u32, Tys)>)>,
    preds: OnceLock<Vec<Pred>>,
}
pub struct Fn {
    pub name: Name,
    pub module: u32,
    pub owner: Owner,
    pub public: u32,
    pub ast: L<ast::Fn>,
    pub generics_without_impl_traits: Generics,
    pub foreign: bool,
    pub abi: Abi,
    pub lang: Option<Sym>,
    sig: OnceLock<Sig>,
}
pub struct Sig {
    pub generics: Generics,
    pub params: Tys,
    pub ret: Ty,
    pub preds: Vec<Pred>,
    pub returned_impl_traits: Vec<Vec<Pred>>,
}
pub struct Const {
    pub name: Name,
    pub module: u32,
    pub owner: Owner,
    pub ast: L<ast::Const>,
    pub is_static: bool,
    pub foreign: bool,
    pub attrs: Attrs,
    pub generics: Generics,
    ty: OnceLock<Ty>,
}
pub struct Alias {
    pub name: Name,
    pub module: u32,
    pub generics: Generics,
    pub ast: L<ast::Alias>,
    ty: OnceLock<Ty>,
}

pub fn called(n: Named) -> String {
    match n {
        Named::Adt(a) => adt(a).name.sym.str().into(),
        Named::Trait(t) => trait_(t).name.sym.str().into(),
        Named::Fn(f) => fn_name(f),
    }
}
pub fn endless(t: Ty) {
    let (home, name, why) = match *t {
        Kind::Adt(a, _) => (adt(a).module, adt(a).name, "in it is always another one, with a bigger type each time"),
        Kind::FnDef(f, _) | Kind::Opaque(f, ..) if as_ctor(f).is_none() => (func(f).module, func(f).name, "it leads to itself with a bigger type each time"),
        _ => return,
    };
    if crate_named(kw::std) != Some(module(home).root) {
        stop_with_error(name.span, format!("`{}` never ends: {why}", name.sym));
    }
}
pub fn fn_name(n: u32) -> String {
    let f = func(n);
    match f.owner {
        Owner::None => f.name.sym.str().into(),
        Owner::Impl(i) => match impl_(i).type_and_trait.get() {
            Some((t, None)) => format!("{t}::{}", f.name.sym),
            Some((t, Some((tr, _)))) => format!("<{t} as {}>::{}", trait_(*tr).name.sym, f.name.sym),
            None => f.name.sym.str().into(),
        },
        Owner::Trait(t) => format!("{}::{}", trait_(t).name.sym, f.name.sym),
    }
}

static LANG: RwLock<Vec<(Sym, Def)>> = RwLock::new(Vec::new());
static LANG_DONE: OnceLock<Map<Sym, Def>> = OnceLock::new();
pub fn lang(name: &str) -> Def {
    match LANG_DONE.get().unwrap().get(&sym(name)) {
        Some(d) => *d,
        None => {
            eprintln!("the standard library has no `{name}`");
            std::process::exit(1);
        }
    }
}
macro_rules! langs {
    ($($f:ident $kind:ident $name:literal;)*) => { $(
        pub fn $f() -> u32 {
            static N: OnceLock<u32> = OnceLock::new();
            *N.get_or_init(|| match lang($name) { Def::$kind(n) => n, _ => panic!("{}", $name) })
        }
    )* };
}
langs! {
    t_copy Trait "copy"; t_clone Trait "clone"; t_drop Trait "drop"; t_fn Trait "fn"; t_fn_mut Trait "fn_mut"; t_fn_once Trait "fn_once";
    t_deref Trait "deref"; t_deref_mut Trait "deref_mut"; t_index Trait "index"; t_index_mut Trait "index_mut"; t_iterator Trait "iterator";
    t_into_iterator Trait "into_iterator"; t_eq Trait "eq"; t_ord Trait "partial_ord"; t_from Trait "from";
    t_neg Trait "neg"; t_not Trait "not"; t_send Trait "send"; t_sync Trait "sync";
    a_box Adt "box"; a_option Adt "option"; a_result Adt "result"; a_range Adt "range"; a_range_from Adt "range_from"; a_range_to Adt "range_to";
    a_range_full Adt "range_full"; a_range_incl Adt "range_inclusive"; a_range_to_incl Adt "range_to_inclusive"; a_arguments Adt "arguments"; a_arg Adt "argument";
    f_box_free Fn "box_free"; f_room_that_stays Fn "room_that_stays";
}
pub fn op_trait(op: ast::BinOp, assign: bool) -> u32 {
    use ast::BinOp::*;
    static ALL: OnceLock<Vec<u32>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        let names = ["add", "sub", "mul", "div", "rem", "bitand", "bitor", "bitxor", "shl", "shr"];
        let t = |n: String| match lang(&n) {
            Def::Trait(t) => t,
            _ => panic!("{n}"),
        };
        names.iter().map(|n| t(n.to_string())).chain(names.iter().map(|n| t(format!("{n}_assign")))).collect()
    });
    let n = match op {
        Add => 0, Sub => 1, Mul => 2, Div => 3, Rem => 4, And => 5, Or => 6, Xor => 7, Shl => 8, Shr => 9,
        Eq | Ne => return t_eq(),
        _ => return t_ord(),
    };
    all[n + if assign { 10 } else { 0 }]
}

static CRATES: RwLock<Vec<(Sym, u32)>> = RwLock::new(Vec::new());
static CRATES_DONE: OnceLock<Map<Sym, u32>> = OnceLock::new();
static PRELUDE: OnceLock<u32> = OnceLock::new();
static MODULE_OF_EACH_BLOCK_WITH_ITEMS: RwLock<Vec<(usize, u32)>> = RwLock::new(Vec::new());
static MODULE_OF_EACH_EARLY_BLOCK_WITH_ITEMS: OnceLock<Map<usize, u32>> = OnceLock::new();
pub fn block_module(b: L<ast::Block>) -> Option<u32> {
    let at = b as *const _ as usize;
    MODULE_OF_EACH_EARLY_BLOCK_WITH_ITEMS.get().unwrap().get(&at).copied().or_else(|| MODULE_OF_EACH_BLOCK_WITH_ITEMS.read().unwrap().iter().find(|x| x.0 == at).map(|x| x.1))
}
pub fn declare_block_that_a_macro_made(m: u32, b: L<ast::Block>) -> u32 {
    crate::noted::declare_in_this_body(|| declare_late(m, b))
}
fn declare_late(m: u32, b: L<ast::Block>) -> u32 {
    let mut c = Collect::default();
    let it = module(m);
    let new = new_module(kw::Empty, Some(nearest_that_is_no_block(m)), Some(m), Some(it.root), it.rust, false);
    let (before, before_traits) = (impls(), traits());
    c.items(new, b.items, std::path::Path::new(""));
    loop {
        for (m, b) in std::mem::take(&mut c.bodies) {
            c.declare_in_blocks(m, b);
        }
        for (m, i, what) in std::mem::take(&mut c.derives) {
            c.items(m, &mac::derive(what, i.name, i.attrs, &i.kind, module(m).rust).unwrap_or_default(), std::path::Path::new(""));
        }
        for call in std::mem::take(&mut c.calls) {
            let made = find_macro(call.module, call.path).ok_or(()).and_then(|m| mac::expand(m, call.toks, call.path.span).map_err(|_| ()).and_then(|t| Parser::new(&t, m.rust).items().map_err(|_| ())));
            match made {
                Ok(items) => c.items(call.module, &items, &call.dir),
                Err(()) => error(call.path.span, "there is no such macro here"),
            }
        }
        for file in std::mem::take(&mut c.modules_in_files) {
            error(file.name.span, "a macro in a function can't bring in a module that is in a file");
        }
        if c.bodies.is_empty() {
            break;
        }
    }
    c.resolve_uses_until_nothing_changes(true);
    late_impls(before..impls(), before_traits..traits());
    new
}

struct Use {
    module: u32,
    path: Vec<Name>,
    name: Option<Name>,
    public: u32,
}
struct ModuleInAFile {
    module: u32,
    look_in: std::path::PathBuf,
    name: Name,
    path: Option<Sym>,
    rust: bool,
}
struct Call {
    module: u32,
    path: L<Path>,
    toks: Ls<Token>,
    dir: std::path::PathBuf,
}
#[derive(Default)]
struct Collect {
    uses: Vec<Use>,
    calls: Vec<Call>,
    derives: Vec<(u32, ast::Item, Sym)>,
    modules_in_files: Vec<ModuleInAFile>,
    modules_inside_files: Set<u32>,
    bodies: Vec<(u32, L<Body>)>,
}

fn new_module(name: Sym, parent: Option<u32>, around: Option<u32>, root: Option<u32>, rust: bool, macros_are_in_the_parent_too: bool) -> u32 {
    let n = MODS.len();
    MODS.add(Module { name, parent, around, root: root.unwrap_or(n), rust, macros_are_in_the_parent_too, names: RwLock::default(), frozen: OnceLock::new(), traits: OnceLock::new() })
}

pub struct Source {
    pub name: &'static str,
    pub root: std::path::PathBuf,
    pub features: Vec<String>,
    pub may_only_name: Option<Vec<String>>,
}
static PART_OF_THE_PAGE_OF_EACH_IMPORT: std::sync::Mutex<Option<Map<Sym, Sym>>> = std::sync::Mutex::new(None);
type IsAFramework = bool;
static LIBRARY_OF_EACH: std::sync::Mutex<Option<Map<Sym, (Sym, IsAFramework)>>> = std::sync::Mutex::new(None);
pub fn library_that_has(name: Sym) -> Option<String> {
    let (l, is_a_framework) = *LIBRARY_OF_EACH.lock().unwrap().as_ref()?.get(&name)?;
    Some(if is_a_framework { format!("/System/Library/Frameworks/{l}.framework/{l}") } else { format!("/usr/lib/lib{l}.dylib") })
}
pub fn import_from(name: Sym) -> Option<Sym> {
    PART_OF_THE_PAGE_OF_EACH_IMPORT.lock().unwrap().as_ref()?.get(&name).copied()
}
static CRATES_WITHOUT_UNSAFE: RwLock<Vec<u32>> = RwLock::new(vec![]);
static FEATURES_BY_ROOT: RwLock<Vec<(u32, Ls<Sym>)>> = RwLock::new(Vec::new());
static ALL_THAT_A_CRATE_MAY_NAME: OnceLock<Map<u32, Vec<Sym>>> = OnceLock::new();
static CRATES_THAT_ONLY_HAVE_STD_IF_THEY_ASK: RwLock<Vec<u32>> = RwLock::new(Vec::new());
pub fn read_with_the_features_of(m: u32) {
    let root = module(m).root;
    crate::parse::with_features(FEATURES_BY_ROOT.read().unwrap().iter().find(|f| f.0 == root).map_or(&[], |f| f.1));
}

pub fn is_tested(m: u32) -> bool {
    let root = module(m).root;
    FEATURES_BY_ROOT.read().unwrap().iter().any(|f| f.0 == root && f.1.contains(&sym("test")))
}
pub fn path_without_the_crate(m: u32, name: Sym) -> String {
    match module(m).parent {
        Some(up) if module(m).name != kw::Empty => format!("{}::{name}", path_without_the_crate(up, module(m).name)),
        Some(up) => path_without_the_crate(up, name),
        None => name.to_string(),
    }
}

pub fn counts() -> [u32; 4] {
    [FNS.len(), CONSTS.len(), ADTS.len(), TRAITS.len()]
}
static COUNTS_AND_FILES_ONCE_ALL_WAS_READ: OnceLock<([u32; 4], u32, Set<u32>)> = OnceLock::new();
pub fn early() -> [u32; 4] {
    COUNTS_AND_FILES_ONCE_ALL_WAS_READ.get().unwrap().0
}
pub fn early_impls() -> u32 {
    COUNTS_AND_FILES_ONCE_ALL_WAS_READ.get().unwrap().1
}
pub fn places_of_all_early_by_number() -> impl Iterator<Item = Span> {
    let &([fns, consts, adts, traits], impls, _) = COUNTS_AND_FILES_ONCE_ALL_WAS_READ.get().unwrap();
    let names = (0..fns).map(|f| func(f).name.span).chain((0..consts).map(|c| konst(c).name.span)).chain((0..adts).map(|a| adt(a).name.span));
    names.chain((0..traits).map(|t| trait_(t).name.span)).chain((0..impls).map(|i| impl_(i).span))
}
pub fn is_source(f: &File) -> bool {
    COUNTS_AND_FILES_ONCE_ALL_WAS_READ.get().unwrap().2.contains(&f.start)
}
pub fn is_in_std(m: u32) -> bool {
    Some(module(m).root) == crate_named(kw::std)
}
pub fn root_of_the_program() -> u32 {
    static ROOT: OnceLock<u32> = OnceLock::new();
    *ROOT.get_or_init(|| CRATES.read().unwrap().last().unwrap().1)
}
pub fn read_all(sources: &[Source]) {
    let mut c = Collect::default();
    let mut wave = vec![];
    let mut uses = Map::default();
    for s in sources {
        let rust = s.root.extension().is_some_and(|e| e == "rs");
        let m = new_module(sym(s.name), None, None, None, rust, false);
        FEATURES_BY_ROOT.write().unwrap().push((m, keep_all(s.features.iter().map(|f| sym(f)).collect())));
        if let Some(all) = &s.may_only_name {
            uses.insert(m, all.iter().map(|u| sym(u)).chain([sym(s.name), kw::std, kw::core, kw::alloc]).collect());
        }
        let mut crates = CRATES.write().unwrap();
        crates.push((sym(s.name), m));
        if s.name == "std" {
            crates.push((kw::core, m));
            crates.push((kw::alloc, m));
        }
        wave.push((m, s.root.clone(), s.root.parent().unwrap().to_path_buf(), rust));
    }
    let _ = ALL_THAT_A_CRATE_MAY_NAME.set(uses);
    while !wave.is_empty() || !c.modules_in_files.is_empty() || !c.bodies.is_empty() || !c.calls.is_empty() || !c.derives.is_empty() {
        let parsed = each(&wave, |(m, path, dir, rust)| {
            let text = match std::fs::read_to_string(path) {
                Ok(t) => t,
                Err(e) => {
                    error(Span(0), format!("{}: {e}", path.display()));
                    return (*m, vec![], dir.clone());
                }
            };
            let f = add_file(&path.display().to_string(), text);
            let toks = crate::lex::lex(f);
            let root = module(*m).root;
            let forbids_unsafe_code = *m == root && toks.windows(5).any(|t| t[0].t == T::P(P::Not) && t[1].t == T::P(P::LBrack) && t[2].sym == sym("forbid") && t[3].t == T::P(P::LParen) && t[4].sym == sym("unsafe_code"));
            if forbids_unsafe_code {
                CRATES_WITHOUT_UNSAFE.write().unwrap().push(root);
            }
            let needs_no_system = *m == root && toks.windows(4).any(|t| t[0].t == T::P(P::Not) && t[1].t == T::P(P::LBrack) && t[2].sym == sym("no_std") && t[3].t == T::P(P::RBrack));
            if needs_no_system {
                CRATES_THAT_ONLY_HAVE_STD_IF_THEY_ASK.write().unwrap().push(root);
            }
            if CRATES_WITHOUT_UNSAFE.read().unwrap().contains(&root) {
                for t in toks.iter().filter(|t| t.t == T::Ident && t.sym == kw::unsafe_) {
                    error(t.span, "this crate forbids `unsafe`");
                }
            }
            read_with_the_features_of(*m);
            let all_that_nothing_uses_is_wanted_too = crate::unused::ALSO_LOOK_AT_WHAT_NOTHING_USES.load(std::sync::atomic::Ordering::Relaxed);
            let p = Parser::new(&toks, *rust);
            let mut p = if root == root_of_the_program() || all_that_nothing_uses_is_wanted_too { p } else { p.whose_bodies_can_wait() };
            let items = p.file().map(|f| f.1).unwrap_or_default();
            (*m, items, dir.clone())
        });
        stop_if_failed();
        for (m, items, dir) in parsed {
            c.items(m, &items, &dir);
        }
        for (m, b) in std::mem::take(&mut c.bodies) {
            c.declare_in_blocks(m, b);
        }
        let derived = each(&std::mem::take(&mut c.derives), |(m, i, what)| (*m, mac::derive(*what, i.name, i.attrs, &i.kind, module(*m).rust).unwrap_or_default()));
        for (m, items) in derived {
            c.items(m, &items, std::path::Path::new(""));
        }
        wave.clear();
        for ModuleInAFile { module: m, look_in: dir, name, path, rust } in std::mem::take(&mut c.modules_in_files) {
            let plain = name.sym.str().trim_start_matches("r#");
            let tries = match path {
                Some(p) => {
                    // WHY: `#[path]` in an inline `mod x { .. }` starts in the folder that `x` would have. That doesn't have to be there,
                    // so `..` is taken off by name.
                    let mut to = dir.clone();
                    for part in std::path::Path::new(&*p.str()).components() {
                        match part { std::path::Component::ParentDir if to.file_name().is_some() => drop(to.pop()), part => to.push(part) }
                    }
                    let its_folder = to.parent().unwrap_or(&dir).to_path_buf();
                    vec![(to, its_folder)]
                }
                None => {
                    let inside = dir.join(plain);
                    let mut t = vec![(dir.join(format!("{plain}.frde")), inside.clone()), (inside.join("mod.frde"), inside.clone())];
                    t.extend([(dir.join(format!("{plain}.rs")), inside.clone()), (inside.join("mod.rs"), inside.clone())]);
                    t
                }
            };
            match tries.into_iter().find(|t| t.0.exists()) {
                Some((path, inside)) => {
                    let rust = path.extension().map_or(rust, |e| e == "rs");
                    wave.push((m, path, inside, rust));
                }
                None => error(name.span, format!("there is no file for the module `{plain}` in {}", dir.display())),
            }
        }
        if wave.is_empty() && c.bodies.is_empty() && c.derives.is_empty() {
            let calls_that_make_items = std::mem::take(&mut c.calls);
            let before = calls_that_make_items.len();
            let mut left = vec![];
            for call in calls_that_make_items {
                match find_macro(call.module, call.path) {
                    Some(m) => {
                        read_with_the_features_of(call.module);
                        if let Ok(toks) = mac::expand(m, call.toks, call.path.span) {
                            if let Ok(items) = Parser::new(&toks, m.rust).items() {
                                c.items(call.module, &items, &call.dir);
                            }
                        }
                    }
                    None => left.push(call),
                }
            }
            if left.len() == before {
                // WHY: a macro can come through a `use`, so those are resolved before the rest is looked for once more.
                c.resolve_uses_until_nothing_changes(false);
                left.retain(|call| {
                    let known = find_macro(call.module, call.path).is_some();
                    if !known {
                        error(call.path.span, format!("there is no macro `{}`", call.path.segs.last().unwrap().name.sym));
                    }
                    known
                });
            }
            c.calls.extend(left);
        }
        stop_if_failed();
    }
    let _ = CRATES_DONE.set(CRATES.read().unwrap().iter().copied().collect());
    c.resolve_uses_until_nothing_changes(true);
    let _ = LANG_DONE.set(LANG.read().unwrap().iter().copied().collect());
    let _ = MODULE_OF_EACH_EARLY_BLOCK_WITH_ITEMS.set(MODULE_OF_EACH_BLOCK_WITH_ITEMS.read().unwrap().iter().copied().collect());
    for m in 0..modules() {
        let m = module(m);
        let _ = m.frozen.set(std::mem::take(&mut *m.names.write().unwrap()));
    }
    let std = crate_named(kw::std).unwrap();
    let prelude = find_in(std, sym("prelude"), Space::Types);
    if let Some((Def::Mod(m), _)) = prelude {
        let _ = PRELUDE.set(m);
    }
    stop_if_failed();
    refuse_traits_that_need_themselves();
    index_impls();
    stop_if_failed();
    let _ = COUNTS_AND_FILES_ONCE_ALL_WAS_READ.set((counts(), impls(), files().iter().map(|f| f.start).collect()));
}

// WHY: whoever goes through all that a trait needs would never stop.
fn refuse_traits_that_need_themselves() {
    fn go(t: u32, on: &mut Vec<u32>, done: &mut Vec<bool>) {
        if on.contains(&t) {
            error(trait_(t).name.span, format!("`{}` needs itself", trait_(t).name.sym));
        }
        if std::mem::replace(&mut done[t as usize], true) {
            return;
        }
        on.push(t);
        for b in trait_(t).ast.supers.iter() {
            if let Ok((Def::Trait(s), _)) = resolve(trait_(t).module, b.path, Space::Types) {
                go(s, on, done);
            }
        }
        on.pop();
    }
    let mut done = vec![false; TRAITS.len() as usize];
    (0..TRAITS.len()).for_each(|t| go(t as u32, &mut vec![], &mut done));
    stop_if_failed();
}

fn crate_from(m: u32, name: Sym) -> Option<u32> {
    let root = module(m).root;
    let known = ALL_THAT_A_CRATE_MAY_NAME.get().and_then(|u| u.get(&root)).is_none_or(|u| u.contains(&name));
    crate_named(name).filter(|_| known && !(name == kw::std && CRATES_THAT_ONLY_HAVE_STD_IF_THEY_ASK.read().unwrap().contains(&root)))
}
pub fn crate_named(name: Sym) -> Option<u32> {
    match CRATES_DONE.get() {
        Some(c) => c.get(&name).copied(),
        None => CRATES.read().unwrap().iter().find(|c| c.0 == name).map(|c| c.1),
    }
}

pub fn find_macro(from: u32, path: L<Path>) -> Option<&'static Macro> {
    let last = path.segs.last()?.name;
    if path.segs.len() > 1 {
        let (first, expansion) = (path.segs[0].name.sym, path.segs[0].name.expansion);
        let start = match first {
            kw::Dollar => mac::dollar_crate_in(expansion),
            kw::crate_ => module(from).root,
            kw::super_ => module(from).parent?,
            kw::self_ => from,
            f => match find_in(from, f, Space::Types) {
                Some((Def::Mod(m), _)) => m,
                _ => crate_from(from, f)?,
            },
        };
        let mut m = start;
        for s in &path.segs[1..path.segs.len() - 1] {
            match find_in(m, s.name.sym, Space::Types) {
                Some((Def::Mod(n), _)) => m = n,
                _ => return None,
            }
        }
        return macro_in(m, last.sym, 0).or_else(|| macro_in(module(m).root, last.sym, 0));
    }
    find_plain_macro(from, last.sym)
}
fn find_plain_macro(from: u32, name: Sym) -> Option<&'static Macro> {
    let mut m = Some(from);
    while let Some(n) = m {
        if let Some(found) = macro_in(n, name, 0) {
            return Some(found);
        }
        let it = module(n);
        m = it.around.or(it.parent);
    }
    macro_in(crate_named(kw::std)?, name, 0)
}
fn macro_in(m: u32, name: Sym, depth: u32) -> Option<&'static Macro> {
    let (own, globs) = module(m).read(|n| (n.macros.get(&name).copied(), n.globs.clone()));
    own.or_else(|| {
        if depth > 4 {
            return None;
        }
        globs.iter().find_map(|(g, _)| if let Def::Mod(g) = g { macro_in(*g, name, depth + 1) } else { None })
    })
}

fn abi_of(a: Option<Sym>) -> Abi {
    match a.map(|a| a.str()) {
        None | Some("Rust" | "frde") => Abi::Own,
        // WHY: it follows the target, so for UEFI it's the way of Windows.
        Some("C" | "system") => Abi::C,
        Some("efiapi" | "win64") => Abi::Efi,
        Some("interrupt") => Abi::Interrupt,
        _ => Abi::C,
    }
}
fn repr(attrs: Attrs) -> Repr {
    let mut r = Repr::default();
    for a in attrs.iter().filter(|a| a.name == kw::repr) {
        for (i, t) in a.toks.iter().enumerate() {
            match t.sym.str() {
                "C" => r.c = true,
                "packed" => r.packed = true,
                "transparent" => r.transparent = true,
                "align" => r.align = a.toks.get(i + 2).and_then(|t| t.sym.str().parse().ok()).unwrap_or(1),
                s => r.int = r.int.or(Int::of(sym(s))),
            }
        }
    }
    r
}

impl Collect {
    fn put(&mut self, m: u32, values: bool, name: Name, def: Def, public: u32) {
        let mut n = module(m).names.write().unwrap();
        let space = if values { &mut n.values } else { &mut n.types };
        if let Some((old, _)) = space.insert(name.sym, (def, public)) {
            if old != def && !matches!(old, Def::Mod(_)) {
                error(name.span, format!("`{}` is declared twice", name.sym));
            }
        }
    }
    fn lang(&mut self, attrs: Attrs, def: Def) -> Option<Sym> {
        let l = ast::attr(attrs, kw::lang)?.toks.first()?.sym;
        LANG.write().unwrap().push((l, def));
        Some(l)
    }
    fn items(&mut self, m: u32, items: &[ast::Item], dir: &std::path::Path) {
        for i in items {
            self.item(m, i, dir);
        }
    }
    fn function(&mut self, m: u32, f: L<ast::Fn>, owner: Owner, around: &Generics, public: u32, foreign: bool) -> u32 {
        if let Some(b) = f.body {
            self.bodies.push((m, b));
        }
        let n = FNS.len();
        let lang = self.lang(f.attrs, Def::Fn(n));
        FNS.add(Fn { name: f.name, module: m, owner, public, ast: f, generics_without_impl_traits: around.with(f.generics, m), foreign, abi: abi_of(f.abi), lang, sig: OnceLock::new() })
    }
    fn constant(&mut self, m: u32, i: &ast::Item, c: L<ast::Const>, owner: Owner, around: &Generics, is_static: bool, foreign: bool) -> u32 {
        if let Some(b) = c.value {
            self.bodies.push((m, b));
        }
        CONSTS.add(Const { name: i.name, module: m, owner, ast: c, is_static, foreign, attrs: i.attrs, generics: around.clone(), ty: OnceLock::new() })
    }
    fn declare_in_blocks(&mut self, m: u32, b: L<Body>) {
        let mut made: Vec<Option<u32>> = vec![None; b.blocks.len()];
        for (i, (block, around)) in b.blocks.iter().enumerate() {
            let mut up = *around;
            while let Some(u) = up.filter(|u| made[*u].is_none()) {
                up = b.blocks[u].1;
            }
            if block.items.is_empty() {
                continue;
            }
            let around = up.and_then(|u| made[u]).unwrap_or(m);
            let it = module(m);
            let new = new_module(kw::Empty, Some(nearest_that_is_no_block(m)), Some(around), Some(it.root), it.rust, false);
            made[i] = Some(new);
            MODULE_OF_EACH_BLOCK_WITH_ITEMS.write().unwrap().push((*block as *const _ as usize, new));
            self.items(new, block.items, std::path::Path::new(""));
        }
    }
    fn item(&mut self, m: u32, i: &ast::Item, dir: &std::path::Path) {
        if let ItemKind::Struct(s) = i.kind {
            // WHY: only a page has rows, and a program that serves one has the same types.
            if crate::parse::is_for_scripts() && s.fields.all().iter().any(|f| ast::attr(f.attrs, sym("key")).is_some()) {
                self.derives.push((m, *i, sym("Keyed")));
            }
        }
        let none = Generics::default();
        let public = module_that_sees_it(i.visibility, m);
        for a in i.attrs.iter().filter(|a| a.name == kw::derive) {
            let mut p = Parser::new(a.toks, true);
            while !p.done() {
                let mut last = p.bump().sym;
                while p.eat(crate::lex::P::PathSep) {
                    last = p.bump().sym;
                }
                p.eat(crate::lex::P::Comma);
                self.derives.push((m, *i, last));
            }
        }
        match i.kind {
            ItemKind::Fn(f) => {
                let n = self.function(m, f, Owner::None, &none, public, false);
                self.put(m, true, i.name, Def::Fn(n), public);
                for p in f.made_for_its_contract {
                    let n = self.function(m, p, Owner::None, &none, m, false);
                    self.put(m, true, p.name, Def::Fn(n), m);
                }
            }
            ItemKind::Extern(items) => {
                let said_of_the_link = |what: &str| ast::attr(i.attrs, sym("link")).and_then(|a| a.toks.iter().skip_while(|t| t.sym != sym(what)).nth(2));
                let (wasm_import_module, library) = (said_of_the_link("wasm_import_module"), said_of_the_link("name"));
                let is_a_framework = said_of_the_link("kind").is_some_and(|k| k.sym == sym("framework"));
                for i in items {
                    if let Some(l) = library {
                        LIBRARY_OF_EACH.lock().unwrap().get_or_insert_default().insert(i.name.sym, (l.sym, is_a_framework));
                    }
                    if let Some(from) = wasm_import_module {
                        PART_OF_THE_PAGE_OF_EACH_IMPORT.lock().unwrap().get_or_insert_default().insert(i.name.sym, from.sym);
                    }
                    match i.kind {
                        ItemKind::Fn(f) => {
                            let n = self.function(m, f, Owner::None, &none, module_that_sees_it(i.visibility, m), true);
                            self.put(m, true, i.name, Def::Fn(n), module_that_sees_it(i.visibility, m));
                        }
                        ItemKind::Static(c) => {
                            let n = self.constant(m, i, c, Owner::None, &none, true, true);
                            self.put(m, true, i.name, Def::Const(n), module_that_sees_it(i.visibility, m));
                        }
                        _ => error(i.name.span, "only functions and statics can be foreign"),
                    }
                }
            }
            ItemKind::Struct(s) => {
                let n = ADTS.len();
                let lang = self.lang(i.attrs, Def::Adt(n));
                let v = Variant { name: i.name, fields: fields(m, s.fields), ast: s.fields, value: None };
                let shape = if s.is_union { Shape::Union } else { Shape::Struct };
                ADTS.add(Adt { name: i.name, module: m, shape, generics: none.with(s.generics, m), variants: vec![v], repr: repr(i.attrs), attrs: i.attrs, lang, fields: OnceLock::new(), numbers: OnceLock::new(), preds: OnceLock::new() });
                self.put(m, false, i.name, Def::Adt(n), public);
                if !matches!(s.fields, ast::Fields::Named(_)) {
                    let who_can_see_all_fields = s.fields.all().iter().fold(public, |p, f| allowed_by_both(p, module_that_sees_it(f.visibility, m)));
                    self.put(m, true, i.name, Def::Ctor(n, 0), who_can_see_all_fields);
                }
            }
            ItemKind::Enum(e) => {
                let n = ADTS.len();
                let lang = self.lang(i.attrs, Def::Adt(n));
                let variants = e.variants.iter().map(|v| Variant { name: v.name, fields: fields(m, v.fields), ast: v.fields, value: v.value }).collect();
                ADTS.add(Adt { name: i.name, module: m, shape: Shape::Enum, generics: none.with(e.generics, m), variants, repr: repr(i.attrs), attrs: i.attrs, lang, fields: OnceLock::new(), numbers: OnceLock::new(), preds: OnceLock::new() });
                self.put(m, false, i.name, Def::Adt(n), public);
            }
            ItemKind::Trait(t) => {
                let n = TRAITS.len();
                let mut g = Generics { names: vec![(kw::Self_, false)], ast: vec![], of_trait: Some(n), module: m, unsized_: vec![!t.supers.iter().any(|b| b.path.segs.last().is_some_and(|s| s.name.sym.str() == "Sized"))], lives: vec![] };
                g = g.with(t.generics, m);
                let (mut fns, mut types, mut consts) = (vec![], vec![], vec![]);
                for i in t.items {
                    match i.kind {
                        ItemKind::Fn(f) => {
                            if f.role != ast::Role::Plain {
                                error(i.name.span, "what a function of a trait asks for or promises can't be written yet");
                            }
                            fns.push((i.name.sym, self.function(m, f, Owner::Trait(n), &g, ANYONE, false)))
                        }
                        ItemKind::Alias(a) => types.push(AssocTy { name: i.name.sym, ast: a, bounds: OnceLock::new() }),
                        ItemKind::Const(c) => consts.push((i.name.sym, self.constant(m, i, c, Owner::Trait(n), &g, false, false))),
                        _ => error(i.name.span, "this can't be in a trait"),
                    }
                }
                let lang = self.lang(i.attrs, Def::Trait(n));
                TRAITS.add(Trait { name: i.name, module: m, generics: g, ast: t, lang, fns, types, consts, supers: OnceLock::new(), preds: OnceLock::new() });
                self.put(m, false, i.name, Def::Trait(n), public);
            }
            ItemKind::Impl(im) => {
                let n = IMPLS.len();
                let g = none.with(im.generics, m);
                let (mut fns, mut types, mut consts) = (vec![], vec![], vec![]);
                let member = |me: &mut Self, fns: &mut Vec<(Sym, u32)>, i: &ast::Item, f: L<ast::Fn>| {
                    fns.push((i.name.sym, me.function(m, f, Owner::Impl(n), &g, if im.of.is_some() { ANYONE } else { module_that_sees_it(i.visibility, m) }, false)));
                    if im.of.is_some() && !f.made_for_its_contract.is_empty() {
                        error(i.name.span, "what a function of a trait asks for or promises can't be written yet");
                    }
                    for p in f.made_for_its_contract {
                        fns.push((p.name.sym, me.function(m, p, Owner::Impl(n), &g, m, false)));
                    }
                };
                for i in im.items {
                    match i.kind {
                        ItemKind::Fn(f) => member(self, &mut fns, i, f),
                        ItemKind::Alias(a) => types.push((i.name.sym, a, OnceLock::new())),
                        ItemKind::Const(c) => consts.push((i.name.sym, self.constant(m, i, c, Owner::Impl(n), &g, false, false))),
                        ItemKind::MacroCall(path, toks) => {
                            let Some(mac) = find_macro(m, path) else {
                                error(path.span, "this macro has to be declared before it's used here");
                                continue;
                            };
                            let Ok(items) = mac::expand(mac, toks, path.span).and_then(|t| Parser::in_an_impl(&t, mac.rust).items()) else { continue };
                            for i in items {
                                if let ItemKind::Fn(f) = i.kind {
                                    member(self, &mut fns, &i, f);
                                }
                            }
                        }
                        _ => error(i.name.span, "this can't be in an impl"),
                    }
                }
                IMPLS.add(Impl { module: m, generics: g, ast: im, span: im.ty.span, fns, types, consts, type_and_trait: OnceLock::new(), preds: OnceLock::new() });
            }
            ItemKind::Const(c) | ItemKind::Static(c) => {
                let n = self.constant(m, i, c, Owner::None, &none, matches!(i.kind, ItemKind::Static(_)), false);
                if i.name.sym != kw::Empty {
                    self.put(m, true, i.name, Def::Const(n), public);
                }
            }
            ItemKind::Alias(a) => {
                let n = ALIASES.add(Alias { name: i.name, module: m, generics: none.with(a.generics, m), ast: a, ty: OnceLock::new() });
                self.put(m, false, i.name, Def::Alias(n), public);
            }
            ItemKind::Mod { items_if_in_this_file: items } => {
                let it = module(m);
                let n = new_module(i.name.sym, Some(m), None, Some(it.root), it.rust, ast::has(i.attrs, sym("macro_use")));
                self.put(m, false, i.name, Def::Mod(n), public);
                match items {
                    Some(items) => {
                        self.modules_inside_files.insert(n);
                        self.items(n, items, &dir.join(i.name.sym.str()));
                    }
                    None => {
                        let path = ast::attr(i.attrs, kw::path).and_then(|a| a.toks.first()).map(|t| t.sym);
                        let folder_of_this_file_if_a_path_starts_there = std::path::Path::new(i.name.span.place().0).parent().filter(|_| path.is_some() && !self.modules_inside_files.contains(&m));
                        self.modules_in_files.push(ModuleInAFile { module: n, look_in: folder_of_this_file_if_a_path_starts_there.unwrap_or(dir).to_path_buf(), name: i.name, path, rust: it.rust });
                    }
                }
            }
            ItemKind::Use(t) => self.tree(m, t, &[], public),
            ItemKind::MacroRules(toks) => {
                crate::unused::a_macro(i.name.sym, toks);
                let it = module(m);
                if let Ok(mac) = mac::declare(toks, it.root, it.rust) {
                    let mac = keep(mac);
                    it.names.write().unwrap().macros.insert(i.name.sym, mac);
                    let mut up = it;
                    while up.macros_are_in_the_parent_too {
                        up = module(up.parent.unwrap());
                        up.names.write().unwrap().macros.insert(i.name.sym, mac);
                    }
                    if ast::has(i.attrs, kw::macro_export) {
                        module(it.root).names.write().unwrap().macros.insert(i.name.sym, mac);
                    }
                }
            }
            ItemKind::MacroCall(path, toks) => {
                let name = path.segs.last().unwrap().name.sym;
                if name.str() == "compile_error" {
                    error(path.span, mac::tokens_text(toks));
                } else if name.str() == "thread_local" {
                    match mac::statics_to_values_for_each_thread(toks).and_then(|t| Parser::new(t, module(m).rust).items()) {
                        Ok(items) => self.items(m, &items, dir),
                        Err(_) => error(path.span, "this should be `static NAME: Type = value;`"),
                    }
                } else {
                    self.calls.push(Call { module: m, path, toks, dir: dir.to_path_buf() });
                }
            }
            ItemKind::ExternCrate(krate) => {
                if let Some(c) = crate_from(m, krate).or_else(|| crate_named(krate).filter(|_| krate == kw::std)) {
                    self.put(m, false, i.name, Def::Mod(c), public);
                }
            }
        }
    }
    fn tree(&mut self, m: u32, t: &ast::UseTree, before: &[Name], public: u32) {
        let path = [before, t.path].concat();
        match t.kind {
            UseKind::As(name) => {
                let mut u = Use { module: m, path, name: Some(name), public };
                if u.path.len() > 1 && u.path.last().unwrap().sym == kw::self_ {
                    u.path.pop();
                    if name.sym == kw::self_ {
                        u.name = u.path.last().copied();
                    }
                }
                if let Some(old) = u.path.last().filter(|old| old.sym != name.sym) {
                    crate::unused::another_name(name.sym, old.sym);
                }
                self.uses.push(u);
            }
            UseKind::All => self.uses.push(Use { module: m, path, name: None, public }),
            UseKind::Several(all) => {
                for t in all {
                    self.tree(m, t, &path, public);
                }
            }
        }
    }
    fn resolve_uses_until_nothing_changes(&mut self, last: bool) {
        let mut left = std::mem::take(&mut self.uses);
        let mut found_but_maybe_in_other_namespaces_too: Vec<Use> = vec![];
        loop {
            let before = left.len();
            let mut still = vec![];
            for u in left {
                match resolve_use(&u) {
                    Found::Nothing => still.push(u),
                    Found::All => {}
                    Found::InSome => found_but_maybe_in_other_namespaces_too.push(u),
                }
            }
            left = still;
            if left.len() == before {
                break;
            }
        }
        for u in &found_but_maybe_in_other_namespaces_too {
            resolve_use(u);
        }
        if last {
            for u in &left {
                let p: Vec<&str> = u.path.iter().map(|n| n.sym.str()).collect();
                error(u.path.last().map_or(Span(0), |n| n.span), format!("there is no `{}`", p.join("::")));
            }
        } else {
            left.extend(found_but_maybe_in_other_namespaces_too);
            self.uses = left;
        }
    }
}
fn nearest_that_is_no_block(m: u32) -> u32 {
    match module(m).around {
        Some(_) => module(m).parent.unwrap(),
        None => m,
    }
}
fn fields(m: u32, f: ast::Fields) -> Vec<Field> {
    f.all().iter().map(|f| {
        let says = |what: &str| {
            let is_said = f.attrs.iter().any(|a| a.name.str() == what);
            if is_said && !in_library(f.name.span) {
                error(f.name.span, format!("only the standard library can say `{what}`"));
            }
            is_said
        };
        let (is_how_many_or_a_place_among_them, is_beside_what_it_holds) = (says("count"), says("beside"));
        Field { name: f.name.sym, public: module_that_sees_it(f.visibility, m), ast: f.ty, is_how_many_or_a_place_among_them, is_beside_what_it_holds }
    }).collect()
}

enum Found {
    Nothing,
    InSome,
    All,
}
fn resolve_use(u: &Use) -> Found {
    let (mut is_type_or_macro, mut is_value) = (false, false);
    let end = if u.name.is_some() { u.path.len() - 1 } else { u.path.len() };
    let Some(place) = resolve_place(u.module, &u.path[..end]) else { return Found::Nothing };
    let Some(name) = u.name else {
        let mut n = module(u.module).names.write().unwrap();
        let g = (place.unwrap(), u.public);
        if !n.globs.contains(&g) {
            n.globs.push(g);
        }
        return Found::All;
    };
    let last = u.path[end].sym;
    let look = |space| match place {
        Some(p) => find_at(p, last, space),
        None => match last {
            kw::crate_ => Some((Def::Mod(module(u.module).root), ANYONE)),
            kw::self_ => Some((Def::Mod(nearest_that_is_no_block(u.module)), ANYONE)),
            kw::super_ => module(nearest_that_is_no_block(u.module)).parent.map(|p| (Def::Mod(p), ANYONE)),
            _ => {
                let own = lexical_without_crates_and_prelude(u.module, last, space).filter(|_| name.sym != last || space == Space::Types);
                own.or_else(|| crate_from(u.module, last).filter(|_| space == Space::Types).map(|c| (Def::Mod(c), ANYONE)))
            }
        },
    };
    let (mut t, mut v) = (look(Space::Types), look(Space::Values));
    if place.is_some() && u.path[0].expansion == 0 && u.path[end].expansion == 0 {
        let fine = |x: &(Def, u32)| can_see(x.1, u.module);
        let any = t.is_some() || v.is_some();
        (t, v) = (t.filter(fine), v.filter(fine));
        if any && t.is_none() && v.is_none() {
            error(u.path[end].span, format!("`{last}` is private there"));
            return Found::All;
        }
    }
    let m = match place {
        Some(Def::Mod(p)) => macro_in(p, last, 0),
        Some(_) => None,
        None => find_plain_macro(u.module, last),
    };
    let mut n = module(u.module).names.write().unwrap();
    if let Some((d, _)) = t {
        if name.sym == kw::Under {
            if let Def::Trait(t) = d {
                n.imported_without_a_name.push(t);
            }
        } else {
            n.types.insert(name.sym, (d, u.public));
        }
        is_type_or_macro = true;
    }
    if let Some((d, _)) = v {
        n.values.insert(name.sym, (d, u.public));
        is_value = true;
    }
    if let Some(m) = m {
        n.macros.insert(name.sym, m);
        is_type_or_macro = true;
    }
    match (is_type_or_macro, is_value) {
        (false, false) => Found::Nothing,
        (true, true) => Found::All,
        _ => Found::InSome,
    }
}
type PlaceUnlessPathIsEmpty = Option<Def>;
fn resolve_place(from: u32, path: &[Name]) -> Option<PlaceUnlessPathIsEmpty> {
    let Some(first) = path.first() else { return Some(None) };
    let mut path = path;
    let mut at = match first.sym {
        kw::Empty => {
            path = &path[1..];
            match path.first() {
                Some(n) => Def::Mod(crate_from(from, n.sym)?),
                None => return Some(None),
            }
        }
        kw::crate_ => Def::Mod(module(from).root),
        kw::Dollar => Def::Mod(mac::dollar_crate_in(first.expansion)),
        kw::self_ => Def::Mod(nearest_that_is_no_block(from)),
        kw::super_ => Def::Mod(module(nearest_that_is_no_block(from)).parent?),
        s => match lexical_without_crates_and_prelude(from, s, Space::Types) {
            Some((d, _)) => d,
            None => Def::Mod(crate_from(from, s)?),
        },
    };
    for n in &path[1..] {
        at = match (n.sym, at) {
            (kw::super_, Def::Mod(m)) => Def::Mod(module(m).parent?),
            _ => find_at(at, n.sym, Space::Types)?.0,
        };
    }
    matches!(at, Def::Mod(_) | Def::Adt(_)).then_some(Some(at))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Space {
    Types,
    Values,
}

pub fn find_at(at: Def, name: Sym, space: Space) -> Option<(Def, u32)> {
    match at {
        Def::Mod(m) => find_in(m, name, space),
        Def::Adt(a) if adt(a).shape == Shape::Enum => {
            let i = adt(a).variants.iter().position(|v| v.name.sym == name)? as u32;
            let named = matches!(adt(a).variants[i as usize].ast, ast::Fields::Named(_));
            match space {
                Space::Types => Some((Def::Variant(a, i), ANYONE)),
                Space::Values => (!named).then_some((Def::Ctor(a, i), ANYONE)),
            }
        }
        _ => None,
    }
}
pub fn find_in(m: u32, name: Sym, space: Space) -> Option<(Def, u32)> {
    find_deep(m, name, space, &mut vec![])
}
fn find_deep(m: u32, name: Sym, space: Space, seen: &mut Vec<u32>) -> Option<(Def, u32)> {
    if seen.contains(&m) {
        return None;
    }
    let own = module(m).read(|n| if space == Space::Types { n.types.get(&name).copied() } else { n.values.get(&name).copied() });
    if own.is_some() {
        return own;
    }
    seen.push(m);
    let globs = module(m).read(|n| if n.globs.is_empty() { vec![] } else { n.globs.clone() });
    let found = globs.iter().find_map(|(g, by)| match g {
        Def::Mod(g) => find_deep(*g, name, space, seen).filter(|(_, public)| can_see(*public, m)).map(|(d, public)| (d, allowed_by_both(public, *by))),
        _ => find_at(*g, name, space),
    });
    // WHY: only the way to here can go around in a circle. Another way to the same module can show more.
    seen.pop();
    found
}
fn lexical_without_crates_and_prelude(m: u32, name: Sym, space: Space) -> Option<(Def, u32)> {
    let mut at = Some(m);
    while let Some(m) = at {
        if let Some(d) = find_in(m, name, space) {
            return Some(d);
        }
        at = module(m).around;
    }
    None
}
pub fn lexical(m: u32, name: Sym, space: Space) -> Option<Def> {
    if let Some((d, _)) = lexical_without_crates_and_prelude(m, name, space) {
        return Some(d);
    }
    if space == Space::Types {
        if let Some(c) = crate_from(m, name) {
            return Some(Def::Mod(c));
        }
    }
    if let Some((d, _)) = PRELUDE.get().and_then(|p| find_in(*p, name, space)) {
        return Some(d);
    }
    (space == Space::Types && is_prim(name)).then_some(Def::Prim(name))
}
fn is_prim(name: Sym) -> bool {
    Int::of(name).is_some() || matches!(name, kw::f32_ | kw::f64_ | kw::bool_ | kw::char_ | kw::str_)
}

pub fn resolve(m: u32, path: &Path, space: Space) -> Result<(Def, usize), String> {
    let from = m;
    let segs = path.segs;
    let last = segs.len() - 1;
    let want = |i: usize| if i == last { space } else { Space::Types };
    let first = segs[0].name;
    let mut n = 1;
    let mut at = match first.sym {
        _ if path.global => Def::Mod(crate_from(m, first.sym).ok_or(format!("there is no crate `{}` here", first.sym))?),
        kw::crate_ => Def::Mod(module(m).root),
        kw::Dollar => Def::Mod(mac::dollar_crate_in(first.expansion)),
        kw::self_ if segs.len() > 1 => Def::Mod(nearest_that_is_no_block(m)),
        kw::super_ => Def::Mod(module(nearest_that_is_no_block(m)).parent.ok_or("there is nothing above this")?),
        s => {
            let where_the_macro_is = || if first.expansion > 0 && first.expansion != ast::ONLY_THE_COMPILER_WROTE_IT { lexical(mac::dollar_crate_in(first.expansion), s, want(0)) } else { None };
            let found = lexical(m, s, want(0)).or_else(where_the_macro_is);
            found.or_else(|| if last == 0 && space == Space::Values { None } else { lexical(m, s, Space::Types) }).ok_or(format!("there is no `{s}` here"))?
        }
    };
    // WHY: a module can be called like a type that is built in. `str` is the type, and `str::x` tries both.
    if matches!(at, Def::Mod(_)) && is_prim(first.sym) && last == 0 && space == Space::Types {
        at = Def::Prim(first.sym);
    }
    while n < segs.len() {
        let name = segs[n].name.sym;
        at = match at {
            Def::Mod(m) if n == 1 && is_prim(first.sym) && find_in(m, name, want(n)).is_none() => return Ok((Def::Prim(first.sym), 1)),
            Def::Mod(m) if name == kw::super_ => Def::Mod(module(m).parent.ok_or("there is nothing above this")?),
            Def::Mod(m) => match find_in(m, name, want(n)) {
                Some((_, by)) if first.expansion == 0 && segs[n].name.expansion == 0 && !can_see(by, from) => return Err(format!("`{name}` is private in `{}`", module(m).name)),
                Some((d, _)) => d,
                None => return Err(format!("there is no `{name}` in `{}`", module(m).name)),
            },
            Def::Adt(_) => match find_at(at, name, want(n)) {
                Some((d, _)) => d,
                None => return Ok((at, n)),
            },
            _ => return Ok((at, n)),
        };
        n += 1;
    }
    Ok((at, n))
}

pub fn traits_with_methods_that_can_be_called_in(m: u32) -> &'static Set<u32> {
    module(m).traits.get_or_init(|| {
        let mut out = Set::default();
        let mut at = Some(m);
        while let Some(m) = at {
            traits_of(m, &mut out, &mut vec![]);
            at = module(m).around;
        }
        if let Some(p) = PRELUDE.get() {
            traits_of(*p, &mut out, &mut vec![]);
        }
        out
    })
}
fn traits_of(m: u32, out: &mut Set<u32>, seen: &mut Vec<u32>) {
    if seen.contains(&m) {
        return;
    }
    seen.push(m);
    let globs = module(m).read(|n| {
        out.extend(n.types.values().filter_map(|(d, _)| if let Def::Trait(t) = d { Some(*t) } else { None }));
        out.extend(&n.imported_without_a_name);
        n.globs.clone()
    });
    for (g, _) in globs {
        if let Def::Mod(g) = g {
            traits_of(g, out, seen);
        }
    }
}

pub const ANYONE: u32 = u32::MAX;
fn module_that_sees_it(by: ast::Visibility, m: u32) -> u32 {
    let here = nearest_that_is_no_block(m);
    match by {
        ast::Visibility::All => ANYONE,
        ast::Visibility::InThisModule => here,
        ast::Visibility::InTheModuleAbove => module(here).parent.unwrap_or(here),
        ast::Visibility::InTheCrate => module(m).root,
    }
}
fn allowed_by_both(a: u32, b: u32) -> u32 {
    if a == ANYONE || b != ANYONE && can_see(a, b) { b } else { a }
}
pub fn can_see(owner: u32, from: u32) -> bool {
    if owner == ANYONE {
        return true;
    }
    let mut at = Some(from);
    let owner = nearest_that_is_no_block(owner);
    while let Some(m) = at {
        if m == owner {
            return true;
        }
        at = module(m).parent;
    }
    false
}

type FirstOfTheseLives = u32;
pub enum ImplTrait<'a> {
    No,
    AddsAParam(&'a RefCell<(Vec<Sym>, Vec<Pred>, Vec<bool>)>),
    Returned(u32, Tys, &'a RefCell<Vec<Vec<Pred>>>),
}
#[derive(Clone, Copy)]
pub enum Unnamed {
    OneMoreParam,
    Is(Ty),
    AnyItIsUsedWith,
    FoundOutLater,
    No,
}
pub struct Lives {
    pub names: RefCell<Vec<Sym>>,
    pub binders: RefCell<Vec<(Sym, Ty)>>,
    pub unnamed: std::cell::Cell<Unnamed>,
    pub written_or_left_out: RefCell<Vec<Ty>>,
    pub outlives: RefCell<Vec<(Ty, Ty)>>,
}
static NEXT_ANY: AtomicU32 = AtomicU32::new(0);
fn any_number() -> u32 {
    NEXT_ANY.load(Relaxed)
}
pub fn any_life() -> Ty {
    mk(Kind::At(Life::OfForNotKnownYet(NEXT_ANY.fetch_add(1, Relaxed))))
}
// WHY: they're counted in the order in which they come, so that two that say the same are the same.
fn parts_of_a_for_with_all_lives_from(all: Vec<Ty>, from: u32) -> Vec<Ty> {
    let mut seen: Vec<Ty> = vec![];
    all.into_iter().map(|t| t.fold_with_fors_around(0, &mut |t, depth| {
        let mine = match *t {
            Kind::At(Life::OfForNotKnownYet(n)) => n >= from,
            Kind::At(Life::OfFor { fors_between: d, nth: _ }) => {
                let of_a_for_right_inside_that_has_nothing_left = d == depth;
                of_a_for_right_inside_that_has_nothing_left
            }
            _ => return (!t.has(LIFE)).then_some(t),
        };
        mine.then(|| {
            let t = if let Kind::At(Life::OfFor { fors_between: _, nth: n }) = *t { mk(Kind::At(Life::OfFor { fors_between: 0, nth: n })) } else { t };
            let n = seen.iter().position(|s| *s == t).unwrap_or_else(|| {
                seen.push(t);
                seen.len() - 1
            });
            mk(Kind::At(Life::OfFor { fors_between: depth, nth: n as u16 }))
        })
    })).collect()
}
impl Lives {
    pub fn new(names: &[Sym], unnamed: Unnamed) -> Lives {
        Lives { names: RefCell::new(names.to_vec()), binders: RefCell::default(), unnamed: std::cell::Cell::new(unnamed), written_or_left_out: RefCell::default(), outlives: RefCell::default() }
    }
    pub fn add(&self) -> Ty {
        let mut names = self.names.borrow_mut();
        names.push(kw::Under);
        mk(Kind::Param(FIRST_LIFE_PARAM + names.len() as u32 - 1, kw::Under))
    }
    pub fn life(&self, name: Option<Sym>, at: Span) -> Ty {
        let t = self.find(name, at);
        let says_how_long_the_rest_lasts = !matches!(*t, Kind::At(Life::OfForNotKnownYet(_)));
        if says_how_long_the_rest_lasts && !self.written_or_left_out.borrow().contains(&t) {
            self.written_or_left_out.borrow_mut().push(t);
        }
        t
    }
    fn find(&self, name: Option<Sym>, at: Span) -> Ty {
        if let Some(n) = name.filter(|n| n.str() != "'_") {
            if n == kw::static_life {
                return crate::lives::fixed();
            }
            if let Some(b) = self.binders.borrow().iter().rev().find(|b| b.0 == n) {
                return b.1;
            }
            return match self.names.borrow().iter().rposition(|m| *m == n) {
                Some(i) => mk(Kind::Param(FIRST_LIFE_PARAM + i as u32, n)),
                None => {
                    error(at, format!("there is no lifetime {n} here"));
                    crate::lives::fixed()
                }
            };
        }
        match self.unnamed.get() {
            Unnamed::OneMoreParam => self.add(),
            Unnamed::Is(t) => t,
            Unnamed::AnyItIsUsedWith => any_life(),
            Unnamed::FoundOutLater => mk(Kind::At(Life::ToFind(0))),
            Unnamed::No => {
                error(at, "how long this can be used has to be said here, with a lifetime");
                crate::lives::fixed()
            }
        }
    }
}
pub struct Scope<'a> {
    pub module: u32,
    pub generics: &'a Generics,
    pub me: Option<Ty>,
    pub impl_trait: ImplTrait<'a>,
    pub make_unknown: Option<&'a dyn std::ops::Fn() -> Ty>,
    pub impl_around: Option<u32>,
    pub lives: Option<&'a Lives>,
}
impl<'a> Scope<'a> {
    pub fn new(module: u32, generics: &'a Generics) -> Scope<'a> {
        Scope { module, generics, me: None, impl_trait: ImplTrait::No, make_unknown: None, impl_around: None, lives: None }
    }
    pub fn of(module: u32, generics: &'a Generics, owner: Owner) -> Scope<'a> {
        let mut s = Scope::new(module, generics);
        match owner {
            Owner::Impl(i) => {
                s.me = Some(impl_ty(i));
                s.impl_around = Some(i);
            }
            Owner::Trait(_) => s.me = Some(mk(Kind::Param(0, kw::Self_))),
            Owner::None => {}
        }
        s
    }
    pub fn param(&self, name: Sym) -> Option<Ty> {
        self.generics.names.iter().rposition(|n| n.0 == name).map(|i| mk(Kind::Param(i as u32, name)))
    }
    fn hole(&self, span: Span) -> Ty {
        match self.make_unknown {
            Some(f) => f(),
            None => {
                error(span, "this type has to be written out here");
                Ty::error()
            }
        }
    }
    pub fn ty(&self, t: &ast::Ty) -> Ty {
        match t.kind {
            TyKind::Path(p) => self.path(p),
            TyKind::Ref(m, life, to) => match self.lives {
                None => self.ty(to).refer(m),
                Some(l) => {
                    let life = l.life(life, t.span);
                    let to = match to.kind {
                        TyKind::Dyn(b, None) => dyn_lasts_as_its_trait_says_or(self.dynamic(b, to.span), || life),
                        _ => self.ty(to),
                    };
                    mk(Kind::In(life, to.refer(m)))
                }
            },
            TyKind::Ptr(m, t) => self.ty(t).ptr(m),
            TyKind::Slice(t) => self.ty(t).slice(),
            TyKind::Array(t, n) => mk(Kind::Array(self.ty(t), self.number(n))),
            TyKind::Tuple(l) => Ty::tuple(&l.iter().map(|t| self.ty(t)).collect::<Vec<_>>()),
            TyKind::Fn { abi, params: l, ret: r, for_any: lives, is_unsafe: risky } => {
                let at = t.span;
                let (t, from) = self.with_any_lives_in(lives, true, || {
                    let l: Vec<Ty> = l.iter().map(|t| self.ty(t)).collect();
                    self.unnamed_is_the_only_one_of(&l);
                    mk(Kind::Fn(How { abi: abi_of(abi), risky }, list(&l), r.map_or(Ty::unit(), |r| self.ty(r))))
                });
                self.refuse_lives_in_the_last_that_the_rest_does_not_say(&t.parts(), from, at);
                t.with_parts(&parts_of_a_for_with_all_lives_from(t.parts(), from))
            }
            TyKind::Never => Ty::never(),
            TyKind::Infer => self.hole(t.span),
            TyKind::OfSelfWithoutAType => self.me.unwrap_or_else(|| {
                error(t.span, "there is no `Self` here");
                Ty::error()
            }),
            TyKind::Dyn(b, life) => {
                let d = self.dynamic(b, t.span);
                self.lives.map_or(d, |l| {
                    let open = matches!(l.unnamed.get(), Unnamed::FoundOutLater);
                    // WHY: a `dyn` without a lifetime lasts forever, also in what a function returns, where the lifetime of a reference
                    // would come from the parameters.
                    mk(Kind::In(if life.is_none() && !open { crate::lives::fixed() } else { l.life(life, t.span) }, d))
                })
            }
            TyKind::Impl(bounds, life) => match &self.impl_trait {
                ImplTrait::No => {
                    error(t.span, "`impl` can't be a type here");
                    Ty::error()
                }
                ImplTrait::AddsAParam(made) => {
                    let n = self.generics.names.len() + made.borrow().0.len();
                    let me = mk(Kind::Param(n as u32, sym(&format!("impl{n}"))));
                    made.borrow_mut().0.push(sym(&format!("impl{n}")));
                    made.borrow_mut().2.push(bounds.iter().any(|b| b.has_question_mark));
                    let mut out = vec![];
                    bounds.iter().for_each(|b| self.bound(b, me, &mut out));
                    made.borrow_mut().1.extend(out);
                    if let (Some(l), Some(_)) = (self.lives, life) {
                        l.outlives.borrow_mut().push((me, l.life(life, t.span)));
                    }
                    me
                }
                ImplTrait::Returned(f, args, made) => {
                    let n = made.borrow().len();
                    made.borrow_mut().push(vec![]);
                    let me = mk(Kind::Opaque(*f, n as u32, args));
                    let mut out = vec![];
                    bounds.iter().for_each(|b| self.bound(b, me, &mut out));
                    let Some(l) = self.lives else {
                        made.borrow_mut()[n] = out;
                        return me;
                    };
                    let life = life.map(|_| l.life(life, t.span));
                    let mut may_hold_borrows_for = life.filter(|l| **l != *crate::lives::fixed()).into_iter().collect::<Vec<_>>();
                    for p in &out {
                        p.each(&mut |t| if matches!(*t, Kind::Param(i, _) if i >= FIRST_LIFE_PARAM && i != u32::MAX) && !may_hold_borrows_for.contains(&t) { may_hold_borrows_for.push(t) });
                    }
                    if !module(self.module).rust {
                        may_hold_borrows_for.extend(l.written_or_left_out.borrow().iter().filter(|t| !may_hold_borrows_for.contains(t)).copied().collect::<Vec<_>>());
                    }
                    let full = mk(Kind::Opaque(*f, n as u32, list(&[args, &may_hold_borrows_for[..]].concat())));
                    made.borrow_mut()[n] = out.iter().map(|p| p.fold(&mut |t| (t == me).then_some(full))).collect();
                    if let Some(life) = life {
                        l.outlives.borrow_mut().push((full, life));
                    }
                    full
                }
            },
        }
    }
    fn with_any_lives_in(&self, lives: &[Sym], also_unnamed: bool, f: impl FnOnce() -> Ty) -> (Ty, FirstOfTheseLives) {
        let Some(l) = self.lives else { return (f(), 0) };
        let from = any_number();
        let n = l.binders.borrow().len();
        l.binders.borrow_mut().extend(lives.iter().map(|s| (*s, any_life())));
        let was = if also_unnamed { l.unnamed.replace(Unnamed::AnyItIsUsedWith) } else { l.unnamed.get() };
        let r = f();
        l.unnamed.set(was);
        l.binders.borrow_mut().truncate(n);
        (r, from)
    }
    fn unnamed_is_the_only_one_of(&self, given: &[Ty]) {
        if let Some(l) = self.lives {
            let mut all = vec![];
            given.iter().for_each(|t| t.walk(&mut |t| {
                let belongs_to_something_in_it_that_is_called = t.has(FOR);
                if t.is_life() && !belongs_to_something_in_it_that_is_called && !all.contains(&t) {
                    all.push(t)
                }
            }));
            l.unnamed.set(if let [one] = all[..] { Unnamed::Is(one) } else { Unnamed::No });
        }
    }
    pub fn dynamic(&self, bounds: &[ast::Bound], span: Span) -> Ty {
        let self_until_it_is_taken_out = mk(Kind::Param(u32::MAX, kw::Self_));
        let mut preds = vec![];
        let before = mistakes_of_this_thread();
        bounds.iter().for_each(|b| self.bound(b, self_until_it_is_taken_out, &mut preds));
        let mut out: Vec<DynBound> = vec![];
        for p in &preds {
            if let Pred::Trait(t, args) = p {
                if !is_marker(*t) {
                    let binds = preds.iter().filter_map(|p| if let Pred::Proj(_, n, _, ty) = p { Some((*n, *ty)) } else { None }).collect();
                    out.push(DynBound { of: *t, args: list(&args[1..]), binds: keep_all(binds) });
                }
            }
        }
        if out.len() > 1 {
            error(span, "a value of any type can only be known by one trait");
            return Ty::error();
        }
        let mut markers: Vec<u32> = preds.iter().filter_map(|p| if let Pred::Trait(t, _) = p { is_marker(*t).then_some(*t) } else { None }).collect();
        markers.sort();
        markers.dedup();
        out.extend(markers.into_iter().map(|of| DynBound { of, args: &[], binds: &[] }));
        if out.is_empty() {
            error(span, "this has to say by which trait it's known");
            return Ty::error();
        }
        if mistakes_of_this_thread() == before {
            WRITTEN_DYNS.lock().unwrap().entry(out[0].of).or_default().push((out[0].binds.iter().map(|b| b.0).collect(), span));
        }
        mk(Kind::Dyn(keep_all(out)))
    }
    pub fn number(&self, e: L<ast::Expr>) -> Ty {
        if let ast::ExprKind::Underscore = e.kind {
            return self.hole(e.span);
        }
        if let ast::ExprKind::Path(p) = e.kind {
            if p.segs.len() == 1 && p.of.is_none() {
                if let Some(t) = self.param(p.segs[0].name.sym) {
                    return t;
                }
            }
        }
        match crate::konst::number(self, e) {
            Ok(v) => Ty::konst(v),
            Err(at) => {
                error(at, "this number has to be known when it's compiled");
                Ty::error()
            }
        }
    }
    pub fn trait_args(&self, t: u32, me: Option<Ty>, given: Option<&ast::GArgs>, span: Span) -> Tys {
        let g = &trait_(t).generics;
        self.args_with_lives(g, || g.lives.len(), me, given, span)
    }
    pub fn args(&self, g: &Generics, me: Option<Ty>, given: Option<&ast::GArgs>, span: Span) -> Tys {
        let mut out: Vec<Ty> = me.into_iter().collect();
        let skip = out.len();
        let given = given.map_or(&[][..], |g| g.args);
        for i in skip..g.names.len() {
            let konst = g.names[i].1;
            let t = match given.get(i - skip) {
                Some(GArg::Ty(t)) if konst => match t.kind {
                    TyKind::Path(p) => self.number(keep(ast::Expr { kind: ast::ExprKind::Path(p), span: t.span })),
                    _ => self.hole(t.span),
                },
                Some(GArg::Ty(t)) => self.ty(t),
                Some(GArg::Const(e)) => self.number(e),
                None => {
                    let own: Vec<&ast::GParam> = g.ast.iter().flat_map(|a| a.params).collect();
                    match own.get(i - skip).and_then(|p| p.default) {
                        Some(GArg::Ty(t)) => {
                            let home = Scope { module: g.module, generics: g, me: None, impl_trait: ImplTrait::No, make_unknown: None, impl_around: None, lives: self.lives };
                            home.ty(t).subst(&out)
                        }
                        Some(GArg::Const(e)) => {
                            let home = Scope { module: g.module, generics: g, me: None, impl_trait: ImplTrait::No, make_unknown: None, impl_around: None, lives: self.lives };
                            home.number(e).subst(&out)
                        }
                        _ if self.make_unknown.is_some() => self.hole(span),
                        _ => {
                            error(span, format!("`{}` needs a type here", g.names[i].0));
                            Ty::error()
                        }
                    }
                }
            };
            out.push(t);
        }
        if given.len() > g.names.len() - skip {
            error(span, "these are more types than it's generic over");
        }
        list(&out)
    }
    pub fn args_with_lives(&self, g: &Generics, lives: impl FnOnce() -> usize, me: Option<Ty>, given: Option<&ast::GArgs>, span: Span) -> Tys {
        let args = self.args(g, me, given, span);
        let Some(l) = self.lives else { return args };
        let n = lives();
        if n == 0 {
            return args;
        }
        let named = given.map_or(&[][..], |g| g.lives);
        if named.len() > n {
            error(span, "these are more lifetimes than it has");
        }
        let lives: Vec<Ty> = (0..n).map(|i| l.life(named.get(i).copied(), span)).collect();
        list(&[args, &lives[..]].concat())
    }
    pub fn def_ty(&self, d: Def, seg: &ast::Seg) -> Option<Ty> {
        Some(match d {
            Def::Adt(a) => mk(Kind::Adt(a, self.args_with_lives(&adt(a).generics, || crate::lives::adt_lives(a), None, seg.args, seg.name.span))),
            Def::Alias(a) => {
                let g = &alias(a).generics;
                let args = self.args_with_lives(g, || g.lives.len(), None, seg.args, seg.name.span);
                if self.lives.is_some() { crate::lives::alias_ty(a).put(args, g.names.len()) } else { alias_ty(a).subst(args) }
            }
            Def::Prim(p) => match p {
                kw::f32_ => mk(Kind::Float(32)),
                kw::f64_ => mk(Kind::Float(64)),
                kw::bool_ => Ty::bool(),
                kw::char_ => mk(Kind::Char),
                kw::str_ => Ty::str(),
                p => Ty::int(Int::of(p)?),
            },
            _ => return None,
        })
    }
    pub fn path(&self, p: &Path) -> Ty {
        let segs = p.segs;
        let span = p.span;
        if let Some(ast::TypeAsTrait { ty: t, segs_of_the_trait: n }) = p.of {
            let me = self.ty(t);
            if n == 0 {
                return self.members_from(me, segs, false);
            }
            let of = Path { segs: &segs[..n], of: None, global: p.global, span };
            let Ok((Def::Trait(tr), _)) = resolve(self.module, &of, Space::Types) else {
                error(span, "there is no such trait here");
                return Ty::error();
            };
            let args = self.trait_args(tr, Some(me), segs[n - 1].args, span);
            return self.members_from(self.assoc(tr, args, &segs[n]), &segs[n + 1..], false);
        }
        let first = segs[0].name.sym;
        if !p.global {
            if let Some(t) = self.param(first).filter(|_| first != kw::Self_) {
                return self.members_from(t, &segs[1..], false);
            }
            if first == kw::Self_ {
                let Some(me) = self.me.or_else(|| self.param(first)) else {
                    error(span, "there is no `Self` here");
                    return Ty::error();
                };
                return self.members_from(me, &segs[1..], true);
            }
        }
        match resolve(self.module, p, Space::Types) {
            Ok((d, n)) => match self.def_ty(d, &segs[n - 1]) {
                Some(t) => self.members_from(t, &segs[n..], false),
                None => {
                    error(span, format!("`{}` isn't a type", segs[n - 1].name.sym));
                    Ty::error()
                }
            },
            Err(why) => {
                error(span, why);
                Ty::error()
            }
        }
    }
    fn lives_of_the_type_itself(&self, n: usize, seg: &ast::Seg) -> Vec<Ty> {
        let Some(l) = self.lives else { return vec![] };
        (0..n).map(|i| l.life(seg.args.and_then(|a| a.lives.get(i).copied()), seg.name.span)).collect()
    }
    fn assoc(&self, tr: u32, args: Tys, seg: &ast::Seg) -> Ty {
        let name = seg.name;
        match owner_of_type_in(tr, args, name.sym, self.lives.is_some()) {
            Some((t, args)) => {
                let own = self.lives_of_the_type_itself(crate::lives::own_lives_of_type(t, name.sym).len(), seg);
                mk(Kind::Proj(t, name.sym, if own.is_empty() { args } else { list(&[args, &own[..]].concat()) }))
            }
            None => {
                error(name.span, format!("`{}` has no type `{}`", trait_(tr).name.sym, name.sym));
                Ty::error()
            }
        }
    }
    fn members_from(&self, mut t: Ty, segs: &[ast::Seg], own: bool) -> Ty {
        for (i, s) in segs.iter().enumerate() {
            t = self.member(t, s, own && i == 0);
        }
        t
    }
    fn member(&self, t: Ty, seg: &ast::Seg, own: bool) -> Ty {
        let name = seg.name;
        if t.has(ERROR) {
            return t;
        }
        if let (Some(i), true) = (self.impl_around, own) {
            if self.lives.is_some() {
                if let Some(ty) = crate::lives::impl_type(i, name.sym) {
                    let it = crate::lives::impl_in(i);
                    let lives = it.bounds.lives.iter().enumerate().map(|(i, n)| mk(Kind::Param(FIRST_LIFE_PARAM + i as u32, *n)));
                    let own = impl_(i).types.iter().find(|x| x.0 == name.sym).map_or(0, |x| x.1.generics.lives.len());
                    let own = self.lives_of_the_type_itself(own, seg);
                    // WHY: if the type asks for something, such as `where Self: 'a`, it isn't replaced by what it stands for, because there
                    // nobody could see that any more.
                    if let Some((t, args)) = it.of.filter(|of| !crate::lives::outlives_that_a_type_asks_for(of.0, name.sym).is_empty()) {
                        return mk(Kind::Proj(t, name.sym, list(&[args, &own[..]].concat())));
                    }
                    let all: Vec<Ty> = impl_(i).generics.identity().iter().copied().chain(lives).chain(own).collect();
                    return ty.put(&all, it.bounds.type_count);
                }
            }
            if let Some((_, a, ty)) = impl_(i).types.iter().find(|x| x.0 == name.sym) {
                return *ty.get_or_init(|| self.ty(a.ty.unwrap()));
            }
            if let Some(p) = impl_(i).ast.of {
                if let Ok((Def::Trait(tr), _)) = resolve(self.module, p, Space::Types) {
                    if type_in_supers(tr, name.sym) {
                        let args = self.trait_args(tr, Some(t), p.segs.last().unwrap().args, p.span);
                        return self.assoc(tr, args, seg);
                    }
                }
            }
        }
        if let Kind::Param(_, n) = *t {
            if n == kw::Self_ {
                if let Some(tr) = self.generics.of_trait {
                    if type_in_supers(tr, name.sym) {
                        let g = &trait_(tr).generics;
                        return self.assoc(tr, if self.lives.is_some() { g.identity_with_lives() } else { g.identity() }, seg);
                    }
                }
            }
        }
        for g in &self.generics.ast {
            let own = g.params.iter().filter(|p| matches!(*t, Kind::Param(_, n) if n == p.name.sym)).flat_map(|p| p.bounds);
            let wheres = g.wheres.iter().filter(|w| self.is_quietly(w.ty, t)).flat_map(|w| w.bounds);
            for b in own.chain(wheres).filter(|b| !b.has_question_mark) {
                if let Ok((Def::Trait(tr), _)) = resolve(self.module, b.path, Space::Types) {
                    if type_in_supers(tr, name.sym) {
                        let args = self.trait_args(tr, Some(t), b.path.segs.last().unwrap().args, b.path.span);
                        return self.assoc(tr, args, seg);
                    }
                }
            }
        }
        if let Kind::Proj(tr, n, args) = *t {
            let bounds = trait_(tr).types.iter().find(|x| x.name == n).map_or(&[][..], |a| a.ast.bounds);
            for b in bounds {
                if let Ok((Def::Trait(of), _)) = resolve(trait_(tr).module, b.path, Space::Types) {
                    if type_in_supers(of, name.sym) {
                        let mut home = Scope::of(trait_(tr).module, &trait_(tr).generics, Owner::Trait(tr));
                        home.lives = self.lives;
                        let made = home.trait_args(of, Some(t), b.path.segs.last().unwrap().args, name.span);
                        return self.assoc(of, put_in(made, args, trait_(tr).generics.names.len()), seg);
                    }
                }
            }
        }
        let mut found = vec![];
        for tr in 0..traits() {
            if trait_(tr).types.iter().any(|x| x.name == name.sym) && traits_with_methods_that_can_be_called_in(self.module).contains(&tr) {
                found.push(tr);
            }
        }
        let fits: Vec<u32> = found.iter().copied().filter(|tr| trait_impls(*tr).iter().any(|i| head_of(impl_ty(*i)) == head_of(t))).collect();
        if let [tr] = fits[..] {
            let g = &trait_(tr).generics;
            let mut args = vec![t];
            for _ in 1..g.names.len() {
                args.push(self.hole(name.span));
            }
            return mk(Kind::Proj(tr, name.sym, list(&args)));
        }
        error(name.span, format!("`{t}` has no type `{}` that is known here", name.sym));
        Ty::error()
    }
    fn is_quietly(&self, w: L<ast::Ty>, t: Ty) -> bool {
        match (&w.kind, *t) {
            (TyKind::Path(p), Kind::Param(_, n)) => p.of.is_none() && p.segs.len() == 1 && p.segs[0].name.sym == n,
            (TyKind::Path(p), Kind::Proj(_, n, _)) => p.segs.len() > 1 && p.segs.last().unwrap().name.sym == n && quietly(|| self.path(p)).without_lives() == t.without_lives(),
            _ => false,
        }
    }
    pub fn bound(&self, b: &ast::Bound, me: Ty, out: &mut Vec<Pred>) {
        if !b.has_question_mark {
            let n = out.len();
            let (_, from) = self.with_any_lives_in(b.for_any, false, || {
                self.bound_inner(b, me, out);
                me
            });
            self.put_each_in_a_for_with_all_lives_from(&mut out[n..], from, b.path.span);
        }
    }
    // WHY: whoever calls it could choose any lifetime for the result otherwise.
    fn refuse_lives_in_the_last_that_the_rest_does_not_say(&self, all: &[Ty], from: u32, at: Span) {
        let Some((last, rest)) = all.split_last() else { return };
        last.each_life_not_determined_by(rest, &mut |l| if matches!(*l, Kind::At(Life::OfForNotKnownYet(n)) if n >= from) {
            error(at, "nothing that it takes says which lifetime this is in what it returns");
        });
    }
    // WHY: a lifetime that is in several of them has the same number in each, so they are numbered together.
    fn put_each_in_a_for_with_all_lives_from(&self, all: &mut [Pred], from: u32, at: Span) {
        if self.lives.is_some() {
            all.iter().filter(|p| matches!(p, Pred::Proj(..))).for_each(|p| self.refuse_lives_in_the_last_that_the_rest_does_not_say(&p.parts(), from, at));
            let mut new = &parts_of_a_for_with_all_lives_from(all.iter().flat_map(|p| p.parts()).collect(), from)[..];
            for p in all {
                let (mine, rest) = new.split_at(p.parts().len());
                (*p, new) = (p.with_parts(mine), rest);
            }
        }
    }
    fn bound_inner(&self, b: &ast::Bound, me: Ty, out: &mut Vec<Pred>) {
        let tr = match resolve(self.module, b.path, Space::Types) {
            Ok((Def::Trait(t), _)) => t,
            Ok(_) => return error(b.path.span, "this isn't a trait"),
            Err(why) => return error(b.path.span, why),
        };
        if trait_(tr).lang == Some(kw::Sized) || trait_(tr).lang.is_some_and(|l| l.str() == "sized") {
            return;
        }
        let last = b.path.segs.last().unwrap();
        let calls = trait_(tr).lang.is_some_and(|l| matches!(l.str(), "fn" | "fn_mut" | "fn_once"));
        let was = self.lives.filter(|_| calls).map(|l| l.unnamed.replace(Unnamed::AnyItIsUsedWith));
        let args = self.trait_args(tr, Some(me), last.args, b.path.span);
        out.push(Pred::Trait(tr, args));
        if calls {
            self.unnamed_is_the_only_one_of(&args[1..]);
        }
        for (name, bind) in last.args.map_or(&[][..], |a| a.binds) {
            let Kind::Proj(t, n, a) = *self.assoc(tr, args, &ast::Seg { name: *name, args: None }) else { continue };
            match bind {
                ast::Bind::Is(ty) => {
                    let ty = self.ty(ty);
                    out.push(Pred::Proj(t, n, a, ty));
                }
                ast::Bind::Bounds(bounds) => {
                    let ty = mk(Kind::Proj(t, n, a));
                    bounds.iter().for_each(|b| self.bound(b, ty, out));
                }
            }
        }
        if let (Some(l), Some(was)) = (self.lives, was) {
            l.unnamed.set(was);
        }
    }
    pub fn preds(&self, g: &ast::Generics, out: &mut Vec<Pred>) {
        for p in g.params {
            if let Some(t) = self.param(p.name.sym) {
                p.bounds.iter().for_each(|b| self.bound(b, t, out));
            }
        }
        for w in g.wheres {
            let n = out.len();
            let (_, from) = self.with_any_lives_in(w.for_any, false, || {
                let was = self.lives.map(|l| l.unnamed.replace(Unnamed::AnyItIsUsedWith));
                let t = self.ty(w.ty);
                self.lives.zip(was).map(|(l, was)| l.unnamed.set(was));
                w.bounds.iter().for_each(|b| self.bound(b, t, out));
                t
            });
            self.put_each_in_a_for_with_all_lives_from(&mut out[n..], from, w.ty.span);
        }
        if let Some(l) = self.lives {
            for (what, life) in g.outlives {
                let at = g.wheres.first().map_or(Span(0), |w| w.ty.span);
                let what = match what {
                    ast::Outliver::Life(n) => l.life(Some(*n), at),
                    ast::Outliver::Ty(t) => self.ty(t),
                };
                l.outlives.borrow_mut().push((what, l.life(Some(*life), at)));
            }
        }
    }
}

pub fn sizes_fit(g: &Generics, args: &[Ty]) -> bool {
    args.iter().zip(&g.unsized_).all(|(a, free)| *free || !matches!(**a, Kind::Str | Kind::Slice(_) | Kind::Dyn(_)))
}
// WHY: the compiler works out for each type whether it has a marker, until there is an impl for it. Then only what that says counts. And what
// does something when it's dropped can't be `Copy`.
pub fn could_take_a_trait_away_from_std(i: u32) -> bool {
    let is_for_a_type_of_its_own = matches!(*impl_ty(i), Kind::Adt(a, _) if !is_in_std(adt(a).module));
    !is_for_a_type_of_its_own && (impl_(i).ast.negative || impl_trait(i).is_some_and(|t| is_marker(t.0) || t.0 == t_drop()))
}
pub fn is_marker(t: u32) -> bool {
    trait_(t).lang.is_some_and(|l| matches!(l.str(), "send" | "sync" | "calculates" | "unpin" | "sized"))
}
pub fn type_in_supers(tr: u32, name: Sym) -> bool {
    let t = trait_(tr);
    t.types.iter().any(|a| a.name == name)
        || t.ast.supers.iter().any(|b| matches!(resolve(t.module, b.path, Space::Types), Ok((Def::Trait(s), _)) if type_in_supers(s, name)))
}
type ForeverOrAsLongAsItsParam = Option<usize>;
fn how_long_all_with_this_trait_last(tr: u32) -> Option<ForeverOrAsLongAsItsParam> {
    let t = trait_(tr);
    let own = |n: Sym| if n == kw::static_life { Some(None) } else { t.generics.lives.iter().position(|l| *l == n).map(Some) };
    let is_me = |t: &ast::Ty| matches!(t.kind, TyKind::Path(p) if p.segs.len() == 1 && p.segs[0].name.sym == kw::Self_);
    let me = t.ast.generics.outlives.iter().filter(|o| matches!(o.0, ast::Outliver::Ty(t) if is_me(t))).map(|o| o.1);
    let supers = t.ast.supers.iter().filter_map(|b| {
        let Ok((Def::Trait(s), _)) = resolve(t.module, b.path, Space::Types) else { return None };
        match how_long_all_with_this_trait_last(s)? {
            None => Some(None),
            Some(i) => own(*b.path.segs.last()?.args?.lives.get(i)?),
        }
    });
    let all: Vec<Option<usize>> = t.ast.outlived.iter().copied().chain(me).filter_map(own).chain(supers).collect();
    all.iter().find(|l| l.is_none()).or(all.first()).copied()
}
// WHY: with `trait A: 'static`, every `dyn A` lasts that long anyway, so this goes before the usual lifetime.
pub fn dyn_lasts_as_its_trait_says_or(d: Ty, usual: impl FnOnce() -> Ty) -> Ty {
    let said = if let Kind::Dyn([b, ..]) = *d {
        how_long_all_with_this_trait_last(b.of).and_then(|l| l.map_or(Some(crate::lives::fixed()), |i| b.args.get(trait_(b.of).generics.names.len() - 1 + i).copied()))
    } else {
        None
    };
    mk(Kind::In(said.unwrap_or_else(usual), d))
}
pub fn owner_of_type(tr: u32, args: Tys, name: Sym) -> Option<(u32, Tys)> {
    owner_of_type_in(tr, args, name, false)
}
pub fn owner_of_type_in(tr: u32, args: Tys, name: Sym, lives: bool) -> Option<(u32, Tys)> {
    let t = trait_(tr);
    if t.types.iter().any(|a| a.name == name) {
        return Some((tr, args));
    }
    if !type_in_supers(tr, name) {
        return None;
    }
    let all = if lives { crate::lives::supers(tr) } else { supers(tr) };
    all.iter().find_map(|p| if let Pred::Trait(s, a) = p { owner_of_type_in(*s, put_in(a, args, t.generics.names.len()), name, lives) } else { None })
}

pub fn alias_ty(a: u32) -> Ty {
    let it = alias(a);
    *it.ty.get_or_init(|| Scope::new(it.module, &it.generics).ty(it.ast.ty.unwrap()))
}
pub fn field_types(a: u32) -> &'static Vec<Vec<Ty>> {
    let it = adt(a);
    it.fields.get_or_init(|| {
        let mut s = Scope::new(it.module, &it.generics);
        s.me = Some(mk(Kind::Adt(a, it.generics.identity())));
        it.variants.iter().map(|v| v.fields.iter().map(|f| s.ty(f.ast)).collect()).collect()
    })
}
pub fn number_of_each_variant(a: u32) -> &'static Vec<i128> {
    let it = adt(a);
    it.numbers.get_or_init(|| {
        let s = Scope::new(it.module, &it.generics);
        let mut next = 0;
        it.variants
            .iter()
            .map(|v| {
                if let Some(e) = v.value {
                    next = e.expr().map_err(|_| v.name.span).and_then(|e| crate::konst::number_as(&s, e, it.repr.int.or(Some(Int::Isize)))).unwrap_or_else(|at| {
                        error(at, "this number has to be known when it's compiled");
                        0
                    });
                }
                next += 1;
                next - 1
            })
            .collect()
    })
}
pub fn supers(t: u32) -> &'static Vec<Pred> {
    let it = trait_(t);
    it.supers.get_or_init(|| {
        let s = Scope::of(it.module, &it.generics, Owner::Trait(t));
        let mut out = vec![];
        let me = s.me.unwrap();
        it.ast.supers.iter().for_each(|b| s.bound(b, me, &mut out));
        out
    })
}
pub fn adt_preds(a: u32) -> &'static Vec<Pred> {
    let it = adt(a);
    it.preds.get_or_init(|| {
        let mut out = vec![];
        Scope::new(it.module, &it.generics).preds(&it.generics.ast[0], &mut out);
        out
    })
}
pub fn trait_preds(t: u32) -> &'static Vec<Pred> {
    let it = trait_(t);
    it.preds.get_or_init(|| {
        let s = Scope::of(it.module, &it.generics, Owner::Trait(t));
        let mut out = vec![Pred::Trait(t, it.generics.identity())];
        s.preds(&it.ast.generics, &mut out);
        out
    })
}
pub fn type_bounds(t: u32, name: Sym) -> &'static [Pred] {
    let it = trait_(t);
    let Some(a) = it.types.iter().find(|a| a.name == name) else { return &[] };
    a.bounds.get_or_init(|| {
        let s = Scope::of(it.module, &it.generics, Owner::Trait(t));
        let me = mk(Kind::Proj(t, name, it.generics.identity()));
        let mut out = vec![];
        a.ast.bounds.iter().for_each(|b| s.bound(b, me, &mut out));
        out
    })
}
pub fn impl_head(i: u32) -> &'static (Ty, Option<(u32, Tys)>) {
    let it = impl_(i);
    it.type_and_trait.get_or_init(|| {
        let mut s = Scope::new(it.module, &it.generics);
        let me = s.ty(it.ast.ty);
        s.me = Some(me);
        let of = it.ast.of.and_then(|p| match resolve(it.module, p, Space::Types) {
            Ok((Def::Trait(t), _)) => Some((t, s.trait_args(t, Some(me), p.segs.last().unwrap().args, p.span))),
            Ok(_) => {
                error(p.span, "this isn't a trait");
                None
            }
            Err(why) => {
                error(p.span, why);
                None
            }
        });
        (me, of)
    })
}
pub fn impl_ty(i: u32) -> Ty {
    impl_head(i).0
}
pub fn impl_trait(i: u32) -> Option<(u32, Tys)> {
    impl_head(i).1
}
pub fn impl_preds(i: u32) -> &'static Vec<Pred> {
    let it = impl_(i);
    it.preds.get_or_init(|| {
        let s = Scope::of(it.module, &it.generics, Owner::Impl(i));
        let mut out = vec![];
        s.preds(&it.ast.generics, &mut out);
        out
    })
}
pub fn impl_type(i: u32, name: Sym) -> Option<Ty> {
    let it = impl_(i);
    let (_, a, ty) = it.types.iter().find(|t| t.0 == name)?;
    Some(*ty.get_or_init(|| Scope::of(it.module, &it.generics, Owner::Impl(i)).ty(a.ty.unwrap())))
}
pub fn const_ty(c: u32) -> Ty {
    let it = konst(c);
    *it.ty.get_or_init(|| Scope::of(it.module, &it.generics, it.owner).ty(it.ast.ty))
}
pub fn sig(f: u32) -> &'static Sig {
    let it = func(f);
    it.sig.get_or_init(|| {
        let made = RefCell::new((vec![], vec![], vec![]));
        let params: Vec<Ty> = {
            let mut s = Scope::of(it.module, &it.generics_without_impl_traits, it.owner);
            s.impl_trait = ImplTrait::AddsAParam(&made);
            it.ast.params.iter().map(|p| s.ty(p.ty)).collect()
        };
        let s = Scope::of(it.module, &it.generics_without_impl_traits, it.owner);
        let mut preds = vec![];
        match it.owner {
            Owner::Impl(i) => preds.extend(impl_preds(i)),
            Owner::Trait(t) => preds.extend(trait_preds(t)),
            Owner::None => {}
        }
        s.preds(&it.ast.generics, &mut preds);
        let (names, more, free) = made.into_inner();
        preds.extend(more);
        let mut generics = it.generics_without_impl_traits.clone();
        generics.unsized_.extend(free);
        generics.names.extend(names.into_iter().map(|n| (n, false)));
        let opaque = RefCell::new(vec![]);
        let ret = {
            let mut s = Scope::of(it.module, &it.generics_without_impl_traits, it.owner);
            s.impl_trait = ImplTrait::Returned(f, generics.identity(), &opaque);
            it.ast.ret.map_or(Ty::unit(), |t| s.ty(t))
        };
        Sig { generics, params: list(&params), ret, preds, returned_impl_traits: opaque.into_inner() }
    })
}
pub fn fn_generics(f: u32) -> &'static Generics {
    &sig(f).generics
}
pub fn how_many_params_are_of_what_it_is_in(f: u32) -> usize {
    match func(f).owner {
        Owner::None => 0,
        Owner::Impl(i) => impl_(i).generics.names.len(),
        Owner::Trait(t) => trait_(t).generics.names.len(),
    }
}

// WHY: most impls that don't fit are skipped by this alone.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Head {
    Any,
    Adt(u32),
    Int(Int),
    Float(u8),
    Bool,
    Char,
    Str,
    Never,
    Ref(bool),
    Ptr(bool),
    Slice,
    Array,
    Tuple(usize),
    Fn,
    Dyn(u32),
    Other,
}
pub fn head_of(t: Ty) -> Head {
    match *t {
        Kind::Adt(a, _) => Head::Adt(a),
        Kind::Int(i) => Head::Int(i),
        Kind::Float(b) => Head::Float(b),
        Kind::Bool => Head::Bool,
        Kind::Char => Head::Char,
        Kind::Str => Head::Str,
        Kind::Never => Head::Never,
        Kind::Ref(m, _) => Head::Ref(m),
        Kind::Ptr(m, _) => Head::Ptr(m),
        Kind::Slice(_) => Head::Slice,
        Kind::Array(..) => Head::Array,
        Kind::Tuple(l) => Head::Tuple(l.len()),
        Kind::Fn(..) => Head::Fn,
        Kind::Dyn(b) => Head::Dyn(b[0].of),
        Kind::In(_, t) => head_of(t),
        Kind::FnDef(..) | Kind::Closure(..) => Head::Other,
        Kind::Const(_) => Head::Other,
        _ => Head::Any,
    }
}
static INHERENT: OnceLock<Map<(Head, Sym), Vec<(u32, u32)>>> = OnceLock::new();
static INHERENT_CONSTS: OnceLock<Map<(Head, Sym), Vec<(u32, u32)>>> = OnceLock::new();
static TRAIT_IMPLS: OnceLock<Vec<Vec<u32>>> = OnceLock::new();
static BY_HEAD: OnceLock<Vec<Map<Head, Vec<u32>>>> = OnceLock::new();
static TRAITS_BY_THEIR_METHODS: OnceLock<Map<Sym, Vec<(u32, u32)>>> = OnceLock::new();

fn index_impls() {
    let mut inherent: Map<(Head, Sym), Vec<(u32, u32)>> = Map::default();
    let mut consts: Map<(Head, Sym), Vec<(u32, u32)>> = Map::default();
    let mut of: Vec<Vec<u32>> = vec![vec![]; traits() as usize];
    let mut by: Vec<Map<Head, Vec<u32>>> = vec![Map::default(); traits() as usize];
    // WHY: to read the types of an impl can need impls of traits, which are only looked for by their trait then. So all traits come before
    // the first type.
    for i in 0..impls() {
        if let Some(p) = impl_(i).ast.of {
            if let Ok((Def::Trait(t), _)) = resolve(impl_(i).module, p, Space::Types) {
                of[t as usize].push(i);
            }
        }
    }
    let _ = TRAIT_IMPLS.set(of);
    let all: Vec<u32> = (0..impls()).collect();
    each(&all, |i| {
        impl_head(*i);
    });
    for i in all {
        let (ty, tr) = impl_head(i);
        let head = head_of(*ty);
        match tr {
            Some((t, _)) => by[*t as usize].entry(head).or_default().push(i),
            None => {
                for (n, f) in &impl_(i).fns {
                    inherent.entry((head, *n)).or_default().push((i, *f));
                }
                for (n, c) in &impl_(i).consts {
                    consts.entry((head, *n)).or_default().push((i, *c));
                }
            }
        }
    }
    let _ = INHERENT.set(inherent);
    let _ = INHERENT_CONSTS.set(consts);
    let _ = BY_HEAD.set(by);
    let mut methods: Map<Sym, Vec<(u32, u32)>> = Map::default();
    for t in 0..traits() {
        for (n, f) in &trait_(t).fns {
            methods.entry(*n).or_default().push((t, *f));
        }
    }
    let _ = TRAITS_BY_THEIR_METHODS.set(methods);
}
// WHY: only the function in which a macro made one can need it, so nothing else has to be looked at again.
static IMPLS_MADE_IN_BODIES: RwLock<Vec<(Option<u32>, Head, u32)>> = RwLock::new(Vec::new());
static LATE_TRAITS: RwLock<Vec<u32>> = RwLock::new(Vec::new());
static ANY_LATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn any_late() -> bool {
    ANY_LATE.load(std::sync::atomic::Ordering::Acquire)
}
fn late_impls(new: std::ops::Range<u32>, traits: std::ops::Range<u32>) {
    if new.is_empty() && traits.is_empty() {
        return;
    }
    LATE_TRAITS.write().unwrap().extend(traits);
    // WHY: a type can need an impl next to it, so all are there before the first head is read.
    let of: Vec<Option<u32>> = new.clone().map(|i| impl_(i).ast.of.and_then(|p| match resolve(impl_(i).module, p, Space::Types) {
        Ok((Def::Trait(t), _)) => Some(t),
        _ => None,
    })).collect();
    let made: Vec<_> = new.zip(of).map(|(i, t)| (t, head_of(impl_head(i).0), i)).collect();
    IMPLS_MADE_IN_BODIES.write().unwrap().extend(made);
    ANY_LATE.store(true, std::sync::atomic::Ordering::Release);
    assert!(crate::globals::nothing_is_built(), "a body was built that doesn't know of an impl");
    answers_can_be_others_from_now_on();
}
fn late(t: u32, h: Head) -> Vec<u32> {
    if !any_late() {
        return vec![];
    }
    IMPLS_MADE_IN_BODIES.read().unwrap().iter().filter(|x| x.0 == Some(t) && (h == Head::Any || x.1 == h || x.1 == Head::Any)).map(|x| x.2).collect()
}
pub static WRITTEN_DYNS: std::sync::Mutex<std::collections::BTreeMap<u32, Vec<(Vec<Sym>, Span)>>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
pub fn trait_impls(t: u32) -> &'static [u32] {
    TRAIT_IMPLS.get().unwrap().get(t as usize).map_or(&[], |v| v)
}
pub fn impls_for(t: u32, h: Head) -> impl Iterator<Item = u32> {
    let by = BY_HEAD.get().unwrap().get(t as usize);
    let some = by.and_then(|b| b.get(&h)).into_iter().chain(by.and_then(|b| b.get(&Head::Any)).filter(|_| h != Head::Any)).flatten().copied();
    let all = (h == Head::Any).then(|| trait_impls(t).iter().copied()).into_iter().flatten();
    all.chain(some.filter(move |_| h != Head::Any)).chain(late(t, h))
}
pub fn inherent_names_that_several_impls_have(all: &[u32]) -> Vec<(Head, Sym)> {
    let names = all.iter().copied().filter(|i| impl_trait(*i).is_none()).flat_map(|i| impl_(i).fns.iter().map(move |f| (head_of(impl_ty(i)), f.0)));
    names.collect::<Set<_>>().into_iter().filter(|(h, n)| inherent(*h, *n).len() > 1).collect()
}
pub fn inherent(h: Head, name: Sym) -> &'static [(u32, u32)] {
    let usual: &'static [(u32, u32)] = INHERENT.get().unwrap().get(&(h, name)).map_or(&[], |v| v);
    if any_late() {
        let more: Vec<(u32, u32)> = IMPLS_MADE_IN_BODIES.read().unwrap().iter().filter(|x| x.0.is_none() && x.1 == h).flat_map(|x| impl_(x.2).fns.iter().filter(|f| f.0 == name).map(|f| (x.2, f.1))).collect();
        if !more.is_empty() {
            return keep_all([usual, &more].concat());
        }
    }
    usual
}
pub fn inherent_consts(h: Head, name: Sym) -> &'static [(u32, u32)] {
    let usual: &'static [(u32, u32)] = INHERENT_CONSTS.get().unwrap().get(&(h, name)).map_or(&[], |v| v);
    if any_late() {
        let more: Vec<(u32, u32)> = IMPLS_MADE_IN_BODIES.read().unwrap().iter().filter(|x| x.0.is_none() && x.1 == h).flat_map(|x| impl_(x.2).consts.iter().filter(|f| f.0 == name).map(|f| (x.2, f.1))).collect();
        if !more.is_empty() {
            return keep_all([usual, &more].concat());
        }
    }
    usual
}
pub fn traits_with(name: Sym) -> &'static [(u32, u32)] {
    let usual: &'static [(u32, u32)] = TRAITS_BY_THEIR_METHODS.get().unwrap().get(&name).map_or(&[], |v| v);
    if any_late() {
        let more: Vec<(u32, u32)> = LATE_TRAITS.read().unwrap().iter().flat_map(|t| trait_(*t).fns.iter().filter(|f| f.0 == name).map(|f| (*t, f.1))).collect();
        if !more.is_empty() {
            return keep_all([usual, &more].concat());
        }
    }
    usual
}
