//! Everything in the program that has an address: functions, data and tables. Each has a number.
use crate::{ast, defs::*, ir::Gid, mir, mono::*, ty::*, util::*};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Global {
    Code(Inst),
    /// In another object, by this name.
    Foreign(Sym),
    /// It never changes, so what looks the same is the same.
    Data(&'static Blob),
    Static(u32),
}
/// Bytes with addresses in them.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Blob {
    pub bytes: Vec<u8>,
    /// Where, which, and how far into it.
    pub links: Vec<(u32, Gid, i64)>,
    pub align: u32,
}
static ALL: Table<Global> = Table::new();
static IDS: Memo<Global, Gid> = Memo::new();
pub fn global(g: Global) -> Gid {
    IDS.or(g, || ALL.add(g))
}
pub fn get(g: Gid) -> Global {
    *ALL.get(g)
}
pub fn code(i: Inst) -> Gid {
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

static FNS: Memo<u32, Option<&'static mir::Body>> = Memo::new();
static CONSTS: Memo<u32, Option<&'static mir::Body>> = Memo::new();
static CLOSED: Memo<u32, &'static mir::Body> = Memo::new();
fn built(c: crate::tree::Checked, lasting: bool, of: Option<u32>) -> &'static mir::Body {
    let (b, inner) = crate::build::build(c, lasting, of);
    for (id, b) in inner {
        CLOSED.put(id, keep(b));
    }
    keep(b)
}
pub fn fn_body(f: u32) -> Option<&'static mir::Body> {
    FNS.get(&f).unwrap_or_else(|| {
        let b = crate::check::check_fn(f).map(|c| built(c, false, Some(f)));
        FNS.put(f, b)
    })
}
pub fn const_body(c: u32) -> Option<&'static mir::Body> {
    CONSTS.get(&c).unwrap_or_else(|| {
        let b = crate::check::check_const(c).map(|c| built(c, true, None));
        CONSTS.put(c, b)
    })
}
pub fn put_fn(f: u32, c: crate::tree::Checked) {
    if FNS.get(&f).is_none() {
        FNS.put(f, Some(built(c, false, Some(f))));
    }
}
pub fn put_const(k: u32, c: crate::tree::Checked) {
    if CONSTS.get(&k).is_none() {
        CONSTS.put(k, Some(built(c, true, None)));
    }
}
pub fn closure_body(c: u32) -> &'static mir::Body {
    CLOSED.get(&c).expect("a closure is built with what is around it")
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
