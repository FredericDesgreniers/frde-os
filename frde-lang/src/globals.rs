pub use crate::ir::Blob;
use frde_lives::Whole;
use crate::{ast, defs::*, ir::{EffectOnMemory, Func, Gid}, mir, mono::*, opt::{MemoryHelper, Means}, ty::{Kind, mk}, util::*};
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Global {
    Code(Inst),
    Foreign(Sym),
    // WHY: data that looks the same is only there once, which is right because it never changes.
    Data(&'static Blob),
    Static(u32),
    PartOfAFunction(Gid, u32),
    LeftByAPartOfAFunction,
}
static ALL: Table<Global> = Table::new();
static IDS: Memo<Global, Gid> = Memo::new();
pub fn global(g: Global) -> Gid {
    IDS.get_or_make(g, || {
        if ALL.is_nearly_full() {
            crate::ends::stop_because_there_is_no_room_for_all_it_needs();
        }
        ALL.add(g)
    })
}
pub fn get(g: Gid) -> Global {
    *ALL.get(g)
}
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
        Global::LeftByAPartOfAFunction => "what a part left".into(),
        Global::PartOfAFunction(g, k) => format!("part {k} of {}", name(g)),
        Global::Static(c) => konst(c).name.sym.str().into(),
        Global::Data(b) => match std::str::from_utf8(&b.bytes) {
            Ok(s) if b.links.is_empty() && b.align == 1 => format!("{s:?}"),
            _ => format!("data{g}"),
        },
    }
}

static FNS: Memo<u32, Option<Arc<mir::Body>>> = Memo::new();
static CONSTS: Memo<u32, Option<Arc<mir::Body>>> = Memo::new();
static CLOSED: Memo<u32, Arc<mir::Body>> = Memo::new();
// WHY: it's only called once everything is lowered, to give back the memory. What is asked for after that is built again.
pub fn forget_bodies() {
    FNS.clear();
    CONSTS.clear();
    CLOSED.clear();
}
fn built(c: crate::tree::Checked, of: Whole) -> Arc<mir::Body> {
    let ids: Vec<u32> = c.closures.iter().map(|c| c.id).collect();
    let (b, inner) = crate::noted::build_with_closures(&ids, || crate::build::build(c, of));
    // WHY: these stay until everything is lowered, so the room that they have left over is given back.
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
// WHY: what goes on with a body that isn't right would say more that is wrong, of what is. The others go on, so which mistakes are said is
// no luck.
fn none_if_it_is_wrong<X>(check: impl FnOnce() -> Option<X>) -> Option<X> {
    let before = mistakes_of_this_thread();
    check().filter(|_| mistakes_of_this_thread() == before)
}
pub fn fn_body(f: u32) -> Option<Arc<mir::Body>> {
    FNS.get(&f).unwrap_or_else(|| {
        let nodes = Nodes::new();
        let b = none_if_it_is_wrong(|| Some(built(none_if_it_is_wrong(|| crate::check::check_fn(f, &nodes))?, Whole::Fn(f))));
        FNS.put(f, b)
    })
}
pub fn was_checked(f: u32) -> bool {
    FNS.get(&f).is_some()
}
pub fn was_const_checked(c: u32) -> bool {
    CONSTS.get(&c).is_some()
}
pub fn const_body(c: u32) -> Option<Arc<mir::Body>> {
    CONSTS.get(&c).unwrap_or_else(|| {
        let nodes = Nodes::new();
        let b = none_if_it_is_wrong(|| Some(built(none_if_it_is_wrong(|| crate::check::check_const(c, &nodes))?, Whole::ConstOrStatic(c))));
        CONSTS.put(c, b)
    })
}
pub fn check(it: Whole, nodes: &Nodes) -> Option<crate::tree::Checked<'_>> {
    let there = match it { Whole::Fn(f) => FNS.get(&f).is_some(), Whole::ConstOrStatic(c) => CONSTS.get(&c).is_some() };
    if there {
        return None;
    }
    match it { Whole::Fn(f) => crate::check::check_fn(f, nodes), Whole::ConstOrStatic(c) => crate::check::check_const(c, nodes) }
}
pub fn finish(it: Whole, c: crate::tree::Checked) {
    match it {
        Whole::Fn(f) if FNS.get(&f).is_none() => drop(FNS.put(f, Some(built(c, it)))),
        Whole::ConstOrStatic(k) if CONSTS.get(&k).is_none() => drop(CONSTS.put(k, Some(built(c, it)))),
        _ => {}
    }
}
pub fn closure_body(c: u32) -> Arc<mir::Body> {
    CLOSED.get(&c).unwrap_or_else(|| {
        // WHY: a closure is built together with the function that it's in, which nobody may have needed until now.
        match crate::infer::closure(c).of {
            Some((Whole::Fn(f), _)) => drop(fn_body(f)),
            Some((Whole::ConstOrStatic(k), _)) => drop(const_body(k)),
            None => {}
        }
        CLOSED.get(&c).expect("a closure is in the body that it says")
    })
}

fn marked_static(mark: &str) -> Option<u32> {
    let m = sym(mark);
    (0..konsts()).rev().find(|c| konst(*c).is_static && ast::has(konst(*c).attrs, m))
}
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

#[derive(Clone)]
pub struct HeardOfAnother {
    pub called_only_once: bool,
    pub means: Meaning,
    pub effect_if_made: Option<EffectOnMemory>,
    pub code_if_it_matters: Option<Arc<Func>>,
}
#[derive(Clone)]
pub enum Meaning {
    Assume,
    Old,
    OutsideOfContract(Arc<Func>),
    Other,
}
pub fn is_outside_of_contract(i: Inst) -> bool {
    matches!(i, Inst::Fn(f, _) if func(f).ast.role == ast::Role::OutsideOfContract)
}
pub fn means(g: Gid) -> Meaning {
    static KNOWN: OnceLock<[u32; 2]> = OnceLock::new();
    let [assume, old] = *KNOWN.get_or_init(|| ["assume", "old"].map(lang_fn));
    match get(g) {
        Global::Code(Inst::Fn(f, _)) if f == assume => Meaning::Assume,
        Global::Code(Inst::Fn(f, _)) if f == old => Meaning::Old,
        Global::Code(i) if is_outside_of_contract(i) => Meaning::OutsideOfContract(Arc::new(crate::lower::lowered(i).f())),
        _ => Meaning::Other,
    }
}
// WHY: `keep` makes its keys from this. If `fast` heard of the program around a function in another way, old code would stay when that
// changes.
#[derive(Default)]
pub struct World<'a> {
    pub near: Map<Gid, HeardOfAnother>,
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
            Some(Meaning::OutsideOfContract(f)) => Means::OutsideOfContract(f),
            Some(Meaning::Other) | None => Means::Other,
        }
    }
    fn helper(&self, h: MemoryHelper) -> Gid {
        code(Inst::Fn(lang_fn(match h { MemoryHelper::Move => "mem_move", MemoryHelper::Fill => "mem_fill", MemoryHelper::Compare => "mem_compare" }), &[]))
    }
    fn called_only_once(&self, g: Gid) -> bool {
        self.near.get(&g).is_some_and(|n| n.called_only_once)
    }
    fn body_to_inline(&self, g: Gid) -> Option<&Func> {
        self.near.get(&g).and_then(|n| n.code_if_it_matters.as_deref())
    }
    fn does(&self, g: Gid) -> Option<EffectOnMemory> {
        self.near.get(&g).and_then(|n| n.effect_if_made)
    }
    fn whole_program_facts(&self) -> Option<&dyn crate::opt::Facts> {
        self.facts
    }
    fn is_optimised_again_with_facts_later(&self) -> bool {
        self.facts.is_none()
    }
}
