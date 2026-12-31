use crate::{defs, infer::{closure, Closure, CLOSURES, OPEN}, ir::sum, mono::Inst, util::*};
pub use frde_lives::Whole;
use std::{cell::RefCell, collections::BTreeMap, sync::Mutex};

// WHY: what checking a body leaves for others is told by whose body it was and the how manieth there, so it's found again when that is
// checked another time, now or when the program is compiled the next time.
struct Now {
    whole: Option<Whole>,
    closures: u32,
    lates: u32,
}
thread_local! {
    static NOW: RefCell<Now> = const { RefCell::new(Now { whole: None, closures: 0, lates: 0 }) };
}
// WHY: checking a body can need another one in the middle of it, so what was noted for the first is put aside.
pub fn while_checking<R>(whole: Whole, f: impl FnOnce() -> R) -> R {
    let was = NOW.replace(Now { whole: Some(whole), closures: 0, lates: 0 });
    let open = OPEN.take();
    let r = f();
    OPEN.set(open);
    NOW.set(was);
    r
}
fn whose_and_the_how_manieth(which: impl FnOnce(&mut Now) -> &mut u32) -> Option<(Whole, u32)> {
    NOW.with_borrow_mut(|n| {
        let whole = n.whole;
        let nth = which(n);
        *nth += 1;
        whole.map(|w| (w, *nth - 1))
    })
}

static IDS: Memo<(Whole, u32), u32> = Memo::new();
pub fn closure_of(whole: Whole, nth: u32, at: Span) -> u32 {
    IDS.get_or_make((whole, nth), || CLOSURES.add(Closure::new(at, Some((whole, nth)))))
}
fn open(id: u32) {
    let it = CLOSURES.get(id);
    OPEN.with_borrow_mut(|l| l.insert(id, keep(Closure::new(it.at, it.of))));
}
pub fn next_closure(at: Span) -> u32 {
    let id = match whose_and_the_how_manieth(|n| &mut n.closures) {
        Some((whole, nth)) => closure_of(whole, nth, at),
        None => CLOSURES.add(Closure::new(at, None)),
    };
    open(id);
    id
}
// WHY: until these are built, only this thread knows what they hold. See `OPEN`.
pub fn build_with_closures<R>(ids: &[u32], build: impl FnOnce() -> R) -> R {
    let was = OPEN.take();
    ids.iter().for_each(|id| open(*id));
    let r = build();
    for (id, now) in OPEN.replace(was) {
        let it = CLOSURES.get(id);
        // WHY: another thread may have been first, and found the same.
        let _ = (now.sig.get().map(|s| it.sig.set(*s)), now.holds.get().map(|h| it.holds.set(h.clone())), now.kind.get().map(|k| it.kind.set(*k)));
    }
    r
}

#[derive(Clone, Copy)]
pub struct DeclaredInABody {
    pub by: Option<(Whole, u32)>,
    pub from: [u32; 4],
    pub to: [u32; 4],
    module: u32,
    in_how_many_others: u32,
}
const MOST_IN_EACH_OTHER: u32 = 500;
const MOST_IN_ANOTHER: usize = 10_000;
static DECLARED_IN_BODIES: Mutex<Vec<DeclaredInABody>> = Mutex::new(vec![]);
fn kind_and_number(w: Whole) -> (usize, u32) {
    match w { Whole::Fn(f) => (0, f), Whole::ConstOrStatic(c) => (1, c) }
}
fn made_in(w: Whole, all: &[DeclaredInABody]) -> Option<DeclaredInABody> {
    let (k, n) = kind_and_number(w);
    all.iter().find(|l| (l.from[k]..l.to[k]).contains(&n)).copied()
}
// WHY: nobody else declares anything in the meantime, so the numbers of all that this declares are next to each other.
pub fn declare_in_this_body(make: impl FnOnce() -> u32) -> u32 {
    let by = whose_and_the_how_manieth(|n| &mut n.lates);
    let mut all = DECLARED_IN_BODIES.lock().unwrap();
    if let Some(l) = all.iter().find(|l| by.is_some() && l.by == by) {
        return l.module;
    }
    let made_this = by.and_then(|(w, _)| made_in(w, &all));
    let in_how_many_others = made_this.map_or(0, |l| l.in_how_many_others + 1);
    if let (Some((w, _)), true) = (by, in_how_many_others > MOST_IN_EACH_OTHER || in_how_many_others > 0 && all.iter().filter(|l| l.in_how_many_others > 0).count() > MOST_IN_ANOTHER) {
        let name = match w { Whole::Fn(f) => defs::func(f).name, Whole::ConstOrStatic(c) => defs::konst(c).name };
        stop_with_error(name.span, format!("a macro makes `{}`, which calls a macro that makes another, over and over", name.sym));
    }
    let (from, impls) = (defs::counts(), defs::impls());
    let module = make();
    let only_names = (from, impls) == (defs::counts(), defs::impls());
    assert!(only_names || by.is_none_or(|(w, _)| crate::unused::a_macro_in_it_could_declare_something(w)), "nobody would check what a macro declares here if nothing used it");
    all.push(DeclaredInABody { by, from, to: defs::counts(), module, in_how_many_others });
    module
}
pub fn declared_in_bodies() -> Vec<DeclaredInABody> {
    DECLARED_IN_BODIES.lock().unwrap().clone()
}

// WHY: which number something got that a macro declared in a body is luck, so its words are made of whose body that was.
pub fn words(w: Whole) -> String {
    let (k, n) = kind_and_number(w);
    if n < defs::early()[k] {
        return format!("{k} {n}");
    }
    let l = made_in(w, &DECLARED_IN_BODIES.lock().unwrap());
    l.and_then(|l| l.by.map(|(by, nth)| format!("{} {nth} {k} {}", words(by), n - l.from[k]))).unwrap_or_default()
}

pub static ASKED_IN_WHICH_LINE_IT_IS: Mutex<Vec<(Option<Whole>, Span)>> = Mutex::new(vec![]);
pub fn asked_in_which_line_it_is(at: Span) {
    let whole = NOW.with_borrow(|n| n.whole);
    ASKED_IN_WHICH_LINE_IT_IS.lock().unwrap().push((whole, at));
}
type IsSource = bool;
pub static INCLUDED_WITH_SUM: Mutex<BTreeMap<String, (u128, IsSource)>> = Mutex::new(BTreeMap::new());
pub fn included(path: &std::path::Path, bytes: &[u8], source: bool) {
    INCLUDED_WITH_SUM.lock().unwrap().insert(path.display().to_string(), (sum(bytes), source));
}
pub static ASKED_OF_THE_ENVIRONMENT: Mutex<BTreeMap<String, u128>> = Mutex::new(BTreeMap::new());
pub fn answer(value: Option<&str>) -> u128 {
    value.map_or(0, |v| sum(v.as_bytes()))
}
pub fn asked_of_the_environment(key: &str, value: Option<&str>) {
    ASKED_OF_THE_ENVIRONMENT.lock().unwrap().insert(key.into(), answer(value));
}
// WHY: if one of these changes, more than what calls it can come out in another way, so `front` keeps nothing then.
pub static RAN_WHILE_COMPILING: Mutex<Option<Set<Whole>>> = Mutex::new(None);
pub fn ran_while_compiling(i: Inst) {
    if let Some(w) = i.whole() {
        RAN_WHILE_COMPILING.lock().unwrap().get_or_insert_default().insert(w);
    }
}
