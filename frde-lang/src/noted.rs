//! What the check of one body leaves for others to find: numbers of closures and of what macros declare in it, and what it
//! looked at outside of the sources. All of it is told by whose body it was and the how manieth there, so it's found again
//! when that is checked another time, now or when the program is compiled the next time.
use crate::{defs, infer::{closure, Closure, CLOSURES, OPEN}, ir::sum, mono::Inst, util::*};
pub use frde_lives::Whole;
use std::{cell::RefCell, collections::BTreeMap, sync::Mutex};

struct Now {
    whole: Option<Whole>,
    closures: u32,
    lates: u32,
}
thread_local! {
    static NOW: RefCell<Now> = const { RefCell::new(Now { whole: None, closures: 0, lates: 0 }) };
}
/// Checks this body. It can be in the middle of another one that needs it.
pub fn during<R>(whole: Option<Whole>, f: impl FnOnce() -> R) -> R {
    let was = NOW.replace(Now { whole, closures: 0, lates: 0 });
    let open = OPEN.take();
    let r = f();
    OPEN.set(open);
    NOW.set(was);
    r
}
/// Whose body is checked, and the how manieth of these it is.
fn next(which: impl FnOnce(&mut Now) -> &mut u32) -> Option<(Whole, u32)> {
    NOW.with_borrow_mut(|n| {
        let whole = n.whole;
        let nth = which(n);
        *nth += 1;
        whole.map(|w| (w, *nth - 1))
    })
}

// ---- Closures ----

static IDS: Memo<(Whole, u32), u32> = Memo::new();
/// The number of a closure of this body.
pub fn closure_of(whole: Whole, nth: u32, at: Span) -> u32 {
    IDS.or((whole, nth), || CLOSURES.add(Closure::new(at, Some((whole, nth)))))
}
fn open(id: u32) {
    let it = CLOSURES.get(id);
    OPEN.with_borrow_mut(|l| l.insert(id, keep(Closure::new(it.at, it.of))));
}
/// The next closure in the body that is checked.
pub fn next_closure(at: Span) -> u32 {
    let id = match next(|n| &mut n.closures) {
        Some((whole, nth)) => closure_of(whole, nth, at),
        None => CLOSURES.add(Closure::new(at, None)),
    };
    open(id);
    id
}
/// Builds a body with these closures in it. When that's done, all is known of them, also for others.
pub fn closing<R>(ids: &[u32], build: impl FnOnce() -> R) -> R {
    let was = OPEN.take();
    ids.iter().for_each(|id| open(*id));
    let r = build();
    for (id, now) in OPEN.replace(was) {
        let it = CLOSURES.get(id);
        // Another thread may have been first, with the same.
        let _ = (now.sig.get().map(|s| it.sig.set(*s)), now.holds.get().map(|h| it.holds.set(h.clone())), now.kind.get().map(|k| it.kind.set(*k)));
    }
    r
}

// ---- What macros declare in a body ----

/// What was declared while a body was checked: how many of each there were before and after.
#[derive(Clone, Copy)]
pub struct Late {
    pub by: Option<(Whole, u32)>,
    pub from: [u32; 4],
    pub to: [u32; 4],
    /// Whether everyone can find something of it without its name: an impl or a trait.
    pub known: bool,
    module: u32,
}
static LATES: Mutex<Vec<Late>> = Mutex::new(vec![]);
/// `make` declares what is in the next block of the body that is checked, unless that was done before. One at a time, so
/// that all that it declares is next to each other.
pub fn late(make: impl FnOnce() -> u32) -> u32 {
    let by = next(|n| &mut n.lates);
    let mut all = LATES.lock().unwrap();
    if let Some(l) = all.iter().find(|l| by.is_some() && l.by == by) {
        return l.module;
    }
    let (from, impls) = (defs::counts(), defs::impls());
    let module = make();
    let to = defs::counts();
    all.push(Late { by, from, to, known: to[3] > from[3] || defs::impls() > impls, module });
    module
}
pub fn lates() -> Vec<Late> {
    LATES.lock().unwrap().clone()
}

/// Words for a function or constant that are its own, also if a macro declared it in a body: which number that got is luck.
pub fn words(w: Whole) -> String {
    let (k, n) = match w { Whole::Fn(f) => (0, f), Whole::Const(c) => (1, c) };
    if n < defs::early()[k] {
        return format!("{k} {n}");
    }
    let l = LATES.lock().unwrap().iter().find(|l| (l.from[k]..l.to[k]).contains(&n)).copied();
    l.and_then(|l| l.by.map(|(by, nth)| format!("{} {nth} {k} {}", words(by), n - l.from[k]))).unwrap_or_default()
}

// ---- What else it looked at ----

/// Whose body asked in which line it is. Without one, it's something that everyone can know.
pub static PLACED: Mutex<Vec<(Option<Whole>, Span)>> = Mutex::new(vec![]);
pub fn placed(at: Span) {
    let whole = NOW.with_borrow(|n| n.whole);
    PLACED.lock().unwrap().push((whole, at));
}
/// Files that something in the program includes, with a sum of each, and whether it's source.
pub static READ: Mutex<BTreeMap<String, (u128, bool)>> = Mutex::new(BTreeMap::new());
pub fn read(path: &std::path::Path, bytes: &[u8], source: bool) {
    READ.lock().unwrap().insert(path.display().to_string(), (sum(bytes), source));
}
/// What it asked about where it's compiled, with a sum of the answer.
pub static ASKED: Mutex<BTreeMap<String, u128>> = Mutex::new(BTreeMap::new());
pub fn answer(value: Option<&str>) -> u128 {
    value.map_or(0, |v| sum(v.as_bytes()))
}
pub fn asked(key: &str, value: Option<&str>) {
    ASKED.lock().unwrap().insert(key.into(), answer(value));
}
/// What ran while compiling, so more depends on it than what calls it.
pub static RAN: Mutex<Option<Set<Whole>>> = Mutex::new(None);
pub fn ran(i: Inst) {
    if let Some(w) = i.whole() {
        RAN.lock().unwrap().get_or_insert_default().insert(w);
    }
}
