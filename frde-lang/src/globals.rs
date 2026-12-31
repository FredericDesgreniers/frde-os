//! Everything in the program that has an address: functions, data and tables. Each has a number.
pub use crate::ir::Blob;
use frde_lives::Whole;
use crate::{ast, defs::*, ir::{EffectOnMemory, Func, Gid}, mir, mono::*, opt::{MemoryHelper, Means}, ty::{Kind, mk}, util::*};
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Global {
    Code(Inst),
    /// In another object, by this name.
    Foreign(Sym),
    /// It never changes, so what looks the same is the same.
    Data(&'static Blob),
    Static(u32),
}
static ALL: Table<Global> = Table::new();
static IDS: Memo<Global, Gid> = Memo::new();
pub fn global(g: Global) -> Gid {
    IDS.get_or_make(g, || ALL.add(g))
}
pub fn get(g: Gid) -> Global {
    *ALL.get(g)
}
/// How many there are.
pub fn globals() -> u32 {
    ALL.len()
}
pub fn code(i: Inst) -> Gid {
    if let Inst::Fn(f, args) = i {
        if args.iter().any(|t| t.is_huge()) {
            endless(mk(Kind::FnDef(f, args)));
        }
    }
    global(Global::Code(i))
}
pub fn data(b: Blob) -> Gid {
    if let Some(g) = IDS.get(&Global::Data(keep_near(&b))) {
        return g;
    }
    global(Global::Data(keep(b)))
}
fn keep_near(b: &Blob) -> &'static Blob {
    // SAFETY: it's only compared with, and not kept.
    unsafe { &*(b as *const Blob) }
}
pub fn text(s: &[u8]) -> Gid {
    data(Blob { bytes: s.to_vec(), links: vec![], align: 1 })
}
pub fn name(g: Gid) -> String {
    match get(g) {
        Global::Code(i) => inst_name(i),
        Global::Foreign(s) => s.str().into(),
        Global::Static(c) => konst(c).name.sym.str().into(),
        Global::Data(b) => match std::str::from_utf8(&b.bytes) {
            Ok(s) if b.links.is_empty() && b.align == 1 => format!("{s:?}"),
            _ => format!("data{g}"),
        },
    }
}

// ---- The steps of everything that has them ----

static FNS: Memo<u32, Option<Arc<mir::Body>>> = Memo::new();
static CONSTS: Memo<u32, Option<Arc<mir::Body>>> = Memo::new();
static CLOSED: Memo<u32, Arc<mir::Body>> = Memo::new();
/// Everything is lowered. If someone wants one of these after all, it's made again.
pub fn forget_bodies() {
    FNS.clear();
    CONSTS.clear();
    CLOSED.clear();
}
fn built(c: crate::tree::Checked, of: Whole) -> Arc<mir::Body> {
    let ids: Vec<u32> = c.closures.iter().map(|c| c.id).collect();
    let (b, inner) = crate::noted::closing(&ids, || crate::build::build(c, of));
    // They stay until everything is lowered, and nothing is added to them any more.
    let done = |mut b: mir::Body| {
        b.blocks.shrink_to_fit();
        b.vars.shrink_to_fit();
        b.blocks.iter_mut().for_each(|b| b.steps.shrink_to_fit());
        Arc::new(b)
    };
    for (id, b) in inner {
        CLOSED.put(id, done(b));
    }
    done(b)
}
pub fn fn_body(f: u32) -> Option<Arc<mir::Body>> {
    FNS.get(&f).unwrap_or_else(|| {
        let nodes = Nodes::new();
        let b = crate::check::check_fn(f, &nodes).map(|b| built(b, Whole::Fn(f)));
        FNS.put(f, b)
    })
}
pub fn const_body(c: u32) -> Option<Arc<mir::Body>> {
    CONSTS.get(&c).unwrap_or_else(|| {
        let nodes = Nodes::new();
        let b = crate::check::check_const(c, &nodes).map(|b| built(b, Whole::ConstOrStatic(c)));
        CONSTS.put(c, b)
    })
}
/// The next step for something that nobody needed until now. What was built before stays.
pub fn check(it: Whole, nodes: &Nodes) -> Option<crate::tree::Checked<'_>> {
    let there = match it { Whole::Fn(f) => FNS.get(&f).is_some(), Whole::ConstOrStatic(c) => CONSTS.get(&c).is_some() };
    if there {
        return None;
    }
    match it { Whole::Fn(f) => crate::check::check_fn(f, nodes), Whole::ConstOrStatic(c) => crate::check::check_const(c, nodes) }
}
/// Builds what `check` said of it.
pub fn finish(it: Whole, c: crate::tree::Checked) {
    match it {
        Whole::Fn(f) if FNS.get(&f).is_none() => drop(FNS.put(f, Some(built(c, it)))),
        Whole::ConstOrStatic(k) if CONSTS.get(&k).is_none() => drop(CONSTS.put(k, Some(built(c, it)))),
        _ => {}
    }
}
pub fn closure_body(c: u32) -> Arc<mir::Body> {
    CLOSED.get(&c).unwrap_or_else(|| {
        // It's built with what is around it, which nobody may have needed until now.
        match crate::infer::closure(c).of {
            Some((Whole::Fn(f), _)) => drop(fn_body(f)),
            Some((Whole::ConstOrStatic(k), _)) => drop(const_body(k)),
            None => {}
        }
        CLOSED.get(&c).expect("a closure is in the body that it says")
    })
}

// ---- What a program brings along ----

fn marked_static(mark: &str) -> Option<u32> {
    let m = sym(mark);
    (0..konsts()).rev().find(|c| konst(*c).is_static && ast::has(konst(*c).attrs, m))
}
/// Where memory comes from.
pub fn allocator() -> u32 {
    static A: OnceLock<u32> = OnceLock::new();
    *A.get_or_init(|| marked_static("global_allocator").or_else(|| marked_static("default_allocator")).unwrap())
}
pub fn panic_fn() -> u32 {
    static A: OnceLock<u32> = OnceLock::new();
    *A.get_or_init(|| {
        let marked = |m: &str| {
            let m = sym(m);
            (0..funcs()).rev().find(|f| ast::has(func(*f).ast.attrs, m))
        };
        marked("panic_handler").or_else(|| marked("default_panic")).unwrap()
    })
}
pub fn lang_fn(n: &str) -> u32 {
    match lang(n) {
        Def::Fn(f) => f,
        _ => panic!("std has no `{n}`"),
    }
}

/// What a function that is made hears of another one.
#[derive(Clone)]
pub struct Near {
    pub once: bool,
    pub means: Meaning,
    /// If it was made before.
    pub does: Option<EffectOnMemory>,
    /// The same, but only if what it's made of matters.
    pub done: Option<Arc<Func>>,
}
/// The same as `Means`, for as long as someone has it.
#[derive(Clone)]
pub enum Meaning {
    Assume,
    Old,
    Door(Arc<Func>),
    Other,
}
/// Whether this is the outside of a function with a contract.
pub fn is_outside_of_contract(i: Inst) -> bool {
    matches!(i, Inst::Fn(f, _) if func(f).ast.role == ast::Role::OutsideOfContract)
}
/// What this is besides its code.
pub fn means(g: Gid) -> Meaning {
    static KNOWN: OnceLock<[u32; 2]> = OnceLock::new();
    let [assume, old] = *KNOWN.get_or_init(|| ["assume", "old"].map(lang_fn));
    match get(g) {
        Global::Code(Inst::Fn(f, _)) if f == assume => Meaning::Assume,
        Global::Code(Inst::Fn(f, _)) if f == old => Meaning::Old,
        Global::Code(i) if is_outside_of_contract(i) => Meaning::Door(Arc::new(crate::lower::lowered(i).f())),
        _ => Meaning::Other,
    }
}
/// What `fast` has to know of the program around a function: all of it is here, so that `keep` can look whether anything changed.
#[derive(Default)]
pub struct World<'a> {
    pub near: Map<Gid, Near>,
    pub facts: Option<&'a dyn crate::opt::Facts>,
}
impl crate::opt::World for World<'_> {
    fn constant_data(&self, g: Gid) -> Option<&'static Blob> {
        if let Global::Data(b) = get(g) { Some(b) } else { None }
    }
    fn means(&self, g: Gid) -> Means<'_> {
        match self.near.get(&g).map(|n| &n.means) {
            Some(Meaning::Assume) => Means::AlwaysTrue,
            Some(Meaning::Old) => Means::ValueBefore,
            Some(Meaning::Door(f)) => Means::OutsideOfContract(f),
            Some(Meaning::Other) | None => Means::Other,
        }
    }
    fn helper(&self, h: MemoryHelper) -> Gid {
        code(Inst::Fn(lang_fn(match h { MemoryHelper::Move => "mem_move", MemoryHelper::Fill => "mem_fill", MemoryHelper::Compare => "mem_compare" }), &[]))
    }
    fn called_only_once(&self, g: Gid) -> bool {
        self.near.get(&g).is_some_and(|n| n.once)
    }
    fn body_to_inline(&self, g: Gid) -> Option<&Func> {
        self.near.get(&g).and_then(|n| n.done.as_deref())
    }
    fn does(&self, g: Gid) -> Option<EffectOnMemory> {
        self.near.get(&g).and_then(|n| n.does)
    }
    fn whole_program_facts(&self) -> Option<&dyn crate::opt::Facts> {
        self.facts
    }
}
