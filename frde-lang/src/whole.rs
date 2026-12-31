//! From the bodies of functions to a program: finds what is needed, makes it fast, and puts it together.
use crate::{ast, keep::Kept, opt, said, defs::*, globals::*, ir::*, lower, mono::*, noted::Whole, run, ty::Ty, util::*};
use std::sync::{atomic::{AtomicBool, Ordering::*}, Arc, Mutex};

/// What this is that something leads to.
pub fn leads(g: Gid, f: &mut dyn FnMut(Gid)) {
    match get(g) {
        Global::Code(i) => {
            let c = lower::lowered(i);
            c.names.iter().chain(c.calls.iter()).for_each(|g| f(*g))
        }
        Global::Data(b) => b.links.iter().for_each(|l| f(l.1)),
        Global::Static(s) => {
            if let Some(b) = static_value(s) {
                b.links.iter().for_each(|l| f(l.1))
            }
        }
        Global::Foreign(_) => {}
    }
}
pub fn static_value(s: u32) -> Option<&'static Blob> {
    run::value(Inst::Const(s, &[]), konst(s).name.span).map(|v| &v.blob)
}
fn is_only_a_check(c: u32) -> bool {
    let it = konst(c);
    !it.is_static && matches!(it.owner, Owner::None) && (it.name.sym == kw::Empty || const_ty(c) == Ty::unit())
}
pub fn stop_if_a_check_fails(is_new: impl std::ops::Fn(Whole) -> bool) {
    let mut checks: Vec<u32> = (0..konsts()).filter(|c| is_new(Whole::ConstOrStatic(*c)) && is_only_a_check(*c)).collect();
    // WHY: those that macros declare in bodies get their numbers by luck, and the first mistake is the one that's shown.
    checks.sort_by_cached_key(|c| konst(*c).name.span.place());
    for c in checks {
        run::value(Inst::Const(c, &[]), konst(c).name.span);
        stop_if_failed();
    }
}
/// What is known of numbers with a name in a program of these.
pub fn known(all: &[Gid]) -> said::Known {
    let code: Vec<Arc<lower::Packed>> = all.iter().filter_map(|g| if let Global::Code(i) = get(*g) { Some(lower::lowered(i)) } else { None }).collect();
    let statics = all.iter().filter_map(|g| if let Global::Static(s) = get(*g) { run::value(Inst::Const(s, &[]), konst(s).name.span).map(|v| &v.heard) } else { None });
    said::Known::new(code.iter().map(|l| &l.heard).chain(statics))
}
/// These and what they lead to, always in the same order, whoever found something first.
fn in_order(roots: &[Gid], leads: impl std::ops::Fn(Gid, &mut dyn FnMut(Gid))) -> Vec<Gid> {
    let mut seen: Set<Gid> = Set::default();
    let mut out: Vec<Gid> = roots.iter().copied().filter(|g| seen.insert(*g)).collect();
    let mut i = 0;
    while i < out.len() {
        leads(out[i], &mut |h| {
            if seen.insert(h) {
                out.push(h)
            }
        });
        i += 1;
    }
    out
}
/// Everything that these need, with themselves.
pub fn needed(roots: &[Gid]) -> Vec<Gid> {
    const MOST: usize = 1 << 18;
    static SEEN: [AtomicBool; MOST] = [const { AtomicBool::new(false) }; MOST];
    let start = roots.iter().copied().filter(|g| !SEEN[*g as usize].swap(true, Relaxed)).collect();
    spread(start, |g, more| {
        leads(g, &mut |h| {
            if !SEEN[h as usize].swap(true, Relaxed) {
                more.push(h)
            }
        });
    });
    in_order(roots, leads)
}
/// What a program starts with: `main`, or what is marked to be found by its name.
pub fn roots() -> Vec<Gid> {
    let mut out = vec![];
    // What the standard library offers to others is only there if somebody asks for it.
    out.extend(exports().into_iter().map(|(f, _)| code(Inst::Fn(f, &[]))));
    if let Some(m) = main_fn() {
        out.push(code(Inst::Fn(m, &[])));
    }
    for l in ["check_failed", "begin", "end", "mem_move", "mem_fill", "mem_compare"] {
        out.push(code(Inst::Fn(lang_fn(l), &[])));
    }
    out
}
/// What the program itself offers to others, with the names for that.
pub fn exports() -> Vec<(u32, Sym)> {
    let own = |f: &u32| !func(*f).foreign && fn_generics(*f).names.is_empty() && module(module(func(*f).module).root).name.str() != "std";
    (0..funcs()).filter(own).filter_map(|f| Some((f, exported(f)?))).collect()
}
/// The name under which other languages find it.
pub fn exported(f: u32) -> Option<Sym> {
    let it = func(f);
    if ast::has(it.ast.attrs, kw::no_mangle) {
        return Some(it.name.sym);
    }
    ast::attr(it.ast.attrs, sym("export_name")).and_then(|a| a.toks.iter().find(|t| t.t == crate::lex::T::Str)).map(|t| t.sym)
}
/// What has this name for other languages, if it's here.
pub fn named(name: Sym) -> Gid {
    static ALL: std::sync::OnceLock<Map<Sym, u32>> = std::sync::OnceLock::new();
    let all = ALL.get_or_init(|| (0..funcs()).filter(|f| !func(*f).foreign).filter_map(|f| Some((exported(f)?, f))).collect());
    match all.get(&name) {
        Some(f) => code(Inst::Fn(*f, &[])),
        None => global(Global::Foreign(name)),
    }
}
/// What is marked as a test, with whether it's meant to panic.
pub fn tests() -> Vec<(u32, bool)> {
    (0..funcs()).filter(|f| ast::has(func(*f).ast.attrs, sym("test")) && crate::defs::is_tested(func(*f).module) && !ast::has(func(*f).ast.attrs, sym("ignore"))).map(|f| (f, ast::has(func(f).ast.attrs, sym("should_panic")))).collect()
}
pub static TESTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn main_fn() -> Option<u32> {
    if TESTING.load(std::sync::atomic::Ordering::Relaxed) {
        return Some(lang_fn("run_tests"));
    }
    (0..funcs()).rev().find(|f| {
        let it = func(*f);
        it.name.sym == kw::main && matches!(it.owner, Owner::None) && fn_generics(*f).names.is_empty()
    })
}
pub fn sorts(all: &[Gid]) -> String {
    let mut n = [0; 4];
    let mut steps = 0;
    for g in all {
        n[match get(*g) {
            Global::Code(i) => {
                steps += made(*g).map_or_else(|| lower::lowered(i).steps, |f| f.steps());
                0
            }
            Global::Data(_) => 1,
            Global::Static(_) => 2,
            _ => 3,
        }] += 1;
    }
    format!("{} functions of {steps} steps, {} data, {} statics, {} from elsewhere", n[0], n[1], n[2], n[3])
}

/// A function that is as good as it gets on its own.
#[derive(Clone)]
enum Done {
    /// It can become a part of others, so it's looked at often.
    Open(Arc<Func>),
    /// Others only ask what calling it does.
    Shut(Arc<lower::Packed>, EffectOnMemory),
}
impl Done {
    fn new(f: Func) -> Done {
        if opt::may_be_inlined(&f) {
            return Done::Open(Arc::new(f));
        }
        let does = f.effect;
        Done::Shut(Arc::new(lower::Packed::new(lower::Lowered { f, heard: Default::default() })), does)
    }
    fn f(self) -> Arc<Func> {
        match self {
            Done::Open(f) => f,
            Done::Shut(p, _) => Arc::new(p.f()),
        }
    }
    fn does(&self) -> EffectOnMemory {
        match self {
            Done::Open(f) => f.effect,
            Done::Shut(_, does) => *does,
        }
    }
}
static OPTIMISED: Memo<Gid, Done> = Memo::new();
fn optimised(g: Gid) -> Option<Done> {
    OPTIMISED.get(&g)
}
static AGAIN: Memo<Gid, Arc<Func>> = Memo::new();
/// How it's in the program.
pub fn made(g: Gid) -> Option<Arc<Func>> {
    AGAIN.get(&g).or_else(|| Some(optimised(g)?.f()))
}
/// Looks at the whole program at once, and then at each function again with what that says. `asked` are those that have to
/// be right whoever calls them.
pub fn narrow(all: &[Gid], roots: &[Gid], asked: &[Gid], said: &said::Known, kept: &Kept) -> Vec<Gid> {
    let code = |g: &Gid| matches!(get(*g), Global::Code(_));
    let every: Vec<Gid> = in_program(&[all, asked].concat(), &|g| optimised(g).unwrap());
    let fns: Vec<(Gid, Done)> = every.iter().filter(|g| code(g)).map(|g| (*g, optimised(*g).unwrap())).collect();
    // The rest is a part of others by now, or was never called.
    OPTIMISED.clear();
    let fns: Vec<(Gid, Arc<Func>)> = fns.into_iter().map(|(g, f)| (g, f.f())).collect();
    // What has an address can be called by anyone, and so can what the last steps put in.
    let mut open: Set<Gid> = roots.iter().chain(asked).copied().filter(code).collect();
    let w = World::default();
    for h in [opt::MemoryHelper::Move, opt::MemoryHelper::Fill, opt::MemoryHelper::Compare] {
        open.insert(opt::World::helper(&w, h));
    }
    for (g, f) in &fns {
        open.extend(f.all.iter().filter_map(|i| if let Op::Global(g, _) = i.op { Some(g) } else { None }).filter(code));
        if f.abi != Abi::Own {
            open.insert(*g);
        }
    }
    every.iter().filter(|g| !code(g)).for_each(|g| leads(*g, &mut |h| if code(&h) { drop(open.insert(h)) }));
    let known = opt::Whole::new(&opt::Start { all: &fns.iter().map(|(g, f)| (*g, &**f)).collect::<Vec<_>>(), called_by_anybody: &open, always: &said::always, before_it_runs: &|o| said.before(o) });
    if std::env::var("FRDE_SAID").is_ok() {
        let mut l: Vec<_> = known.what_names_stand_for().into_iter().filter(|x| said::always(x.0).is_none()).map(|(o, s, t)| format!("{} {t:?} {:?} {:?}", said::name(o), s.u, s.s)).collect();
        l.sort();
        l.iter().for_each(|l| eprintln!("{l}"));
    }
    // How each was is gone once it's made again, or there would be two of all of them.
    let fns: Vec<(Gid, Mutex<Option<Arc<Func>>>)> = fns.into_iter().map(|(g, f)| (g, Mutex::new(Some(f)))).collect();
    let new = each(&fns, |(g, f)| {
        let f = &f.lock().unwrap().take().unwrap();
        let facts = opt::Told::new(f, &opt::WholeSeenFrom { whole: &known, me: *g, always: &said::always });
        kept.or(|k| k.again(*g, &facts.every_answer), || opt::optimise_again_with_facts(f, &World { facts: Some(&facts), ..World::default() })).0
    });
    // Some were only different in which fields their numbers are from.
    let ids: Vec<Gid> = fns.into_iter().map(|x| x.0).collect();
    let new: Map<Gid, Arc<Func>> = ids.iter().copied().zip(new.into_iter().map(Arc::new)).collect();
    let firsts = alike(&opt::bottom_up(&ids, |g, to| all_calls(&new[&g], to)), &|g| new[&g].clone());
    for (g, f) in new {
        let mut f = Arc::unwrap_or_clone(f);
        for c in &mut f.calls {
            if let Callee::Global(h) = &mut c.to {
                *h = firsts.get(*h as usize).copied().unwrap_or(*h);
            }
        }
        AGAIN.put(g, Arc::new(f));
    }
    in_program(roots, &|g| Done::Open(made(g).unwrap()))
}
fn is_code(g: Gid) -> bool {
    matches!(get(g), Global::Code(_))
}
fn all_calls(f: &Func, to: &mut dyn FnMut(Gid)) {
    for c in &f.calls {
        if let Callee::Global(g) = c.to {
            if is_code(g) {
                to(g)
            }
        }
    }
}
/// For each function, the first one that is the same. That one is called instead, and is there only once.
/// `order` has what a function calls before it.
fn alike(order: &[Gid], how: &(dyn std::ops::Fn(Gid) -> Arc<Func> + Sync)) -> Vec<Gid> {
    let mut firsts: Vec<Gid> = (0..order.iter().max().map_or(0, |g| *g + 1)).collect();
    let mut found: Map<u64, Vec<Gid>> = Map::default();
    for (g, m) in order.iter().zip(each(order, |g| opt::hash_without_whom_it_calls(&how(*g)))) {
        // What the compiler knows by its name stays what it is.
        if matches!(get(*g), Global::Code(Inst::Fn(f, _)) if func(f).lang.is_some() || func(f).ast.role != ast::Role::Plain) {
            continue;
        }
        let mut m = m;
        all_calls(&how(*g), &mut |h| m = hash_of(&(m, firsts.get(h as usize).copied().unwrap_or(h))));
        let call = |a: Gid, b: Gid| a == b || firsts.get(a as usize).is_some_and(|a| firsts.get(b as usize) == Some(a));
        let like = found.entry(m).or_default();
        match like.iter().find(|h| opt::same(&how(*g), &how(**h), &call)) {
            Some(h) => firsts[*g as usize] = *h,
            None => like.push(*g),
        }
    }
    firsts
}
/// All that `f` can hear of others while it's made: of those that it calls, and of what those call that can become a part of it.
/// `ready` has those that it waited for. Of the rest nobody knows whether they are done, which is only luck, so what one of
/// those calls is heard of only if it knew that one itself: `knew` has which those are.
fn around(f: &Func, once: &dyn std::ops::Fn(Gid) -> bool, ready: &dyn std::ops::Fn(Gid) -> Option<Done>, knew: &dyn std::ops::Fn(Gid, Gid) -> Option<Done>) -> Map<Gid, Near> {
    let mut out: Map<Gid, Near> = Map::default();
    // With whose it is, if it's one that is done.
    let mut todo: Vec<(Arc<Func>, Option<Gid>)> = vec![];
    let mut now: Option<(Arc<Func>, Option<Gid>)> = None;
    loop {
        let first = now.is_none();
        let (f, of) = now.as_ref().map_or((f, None), |(f, of)| (&**f, *of));
        for c in &f.calls {
            let Callee::Global(g) = c.to else { continue };
            let made = if first { ready(g) } else { of.and_then(|h| knew(h, g)) };
            // More can be known of it through another one.
            if out.get(&g).is_some_and(|n| n.does.is_some() || made.is_none()) {
                continue;
            }
            let means = means(g);
            // One of these is looked into however it is.
            let does = made.as_ref().map(|f| f.does());
            let done = made.filter(|f| matches!(means, Meaning::Assume | Meaning::Old) || matches!(f, Done::Open(_))).map(|f| f.f());
            // Until it's made, all there is of one with a contract is its outside.
            let means = if matches!(means, Meaning::Door(_)) && does.is_some() { Meaning::Other } else { means };
            todo.extend(done.clone().map(|f| (f, Some(g))));
            if let Meaning::Door(f) = &means {
                todo.push((f.clone(), None));
            }
            out.insert(g, Near { once: done.is_some() && once(g), means, does, done });
        }
        now = todo.pop();
        if now.is_none() {
            return out;
        }
    }
}
/// All functions as good as they get, and what is still needed of everything.
pub fn optimise(all: &[Gid], roots: &[Gid], kept: &Kept) -> Vec<Gid> {
    use std::sync::atomic::AtomicU32;
    let raw = |g: Gid| {
        let Global::Code(i) = get(g) else { unreachable!() };
        lower::lowered(i)
    };
    let code: Vec<Gid> = all.iter().copied().filter(|g| matches!(get(*g), Global::Code(_))).collect();
    let order = opt::bottom_up(&code, |g, f| raw(g).calls.iter().filter(|g| is_code(**g)).for_each(|g| f(*g)));
    let most = order.iter().max().map_or(0, |g| *g as usize + 1);
    let firsts = alike(&order, &|g| Arc::new(raw(g).f()));
    let first = |g: Gid| firsts.get(g as usize).copied().unwrap_or(g);
    let (order, others): (Vec<Gid>, Vec<Gid>) = order.into_iter().partition(|g| first(*g) == *g);
    for g in &others {
        if let Global::Code(i) = get(*g) {
            lower::forget(i);
        }
    }
    // Where each comes in the order, how many call it, and how many of those that it calls aren't done.
    let mut at = vec![u32::MAX; most];
    order.iter().enumerate().for_each(|(i, g)| at[*g as usize] = i as u32);
    let mut called = vec![0u32; most];
    let mut waits: Vec<AtomicU32> = (0..most).map(|_| AtomicU32::new(0)).collect();
    let mut callers: Vec<Vec<Gid>> = vec![vec![]; most];
    for g in &order {
        let f = raw(*g);
        for h in f.calls.iter().filter(|h| is_code(**h)).map(|h| first(*h)) {
            called[h as usize] += 1;
            if at[h as usize] < at[*g as usize] {
                callers[h as usize].push(*g);
                *waits[*g as usize].get_mut() += 1;
            }
        }
        f.names.iter().filter(|h| is_code(**h)).for_each(|h| called[*h as usize] += 2);
    }
    for g in all {
        if !is_code(*g) {
            leads(*g, &mut |h| if is_code(h) { called[h as usize] += 2 });
        }
    }
    roots.iter().for_each(|g| called[*g as usize] += 2);
    // Which of those that it still calls were done before each.
    let known: Vec<std::sync::OnceLock<Vec<Gid>>> = (0..most).map(|_| std::sync::OnceLock::new()).collect();
    let start = order.iter().copied().filter(|g| waits[*g as usize].load(Relaxed) == 0).collect();
    spread(start, |g, more| {
        if let Ok(n) = std::env::var("FRDE_STEPS") {
            opt::SHOW_EVERY_STEP.set(name(g).strip_prefix(&n).is_some_and(|r| r.is_empty() || r.starts_with('<')));
        }
        // What comes from elsewhere has no place here, and its number can be higher than all that have.
        let once = |h: Gid| called.get(first(h) as usize) == Some(&1);
        let ready = |h: Gid| Some(first(h)).and_then(|h| at.get(h as usize).filter(|x| **x < at[g as usize]).and_then(|_| optimised(h)));
        let mut f = raw(g).f();
        // Others only ask how the outside of a contract was written.
        match get(g) {
            Global::Code(i) if !is_outside_of_contract(i) => lower::forget(i),
            _ => {}
        }
        for c in &mut f.calls {
            if let Callee::Global(h) = &mut c.to {
                *h = first(*h);
            }
        }
        let knew = |h: Gid, k: Gid| known[first(h) as usize].get().filter(|l| l.contains(&first(k))).and_then(|_| optimised(first(k)));
        let w = World { near: around(&f, &once, &ready, &knew), facts: None };
        let (f, sum) = kept.one(f, |k, f| k.first(f, &w.near), |f| {
            let mut f = opt::optimise(f, &w);
            f.give_back_spare_room();
            f
        });
        kept.is(g, sum);
        let mut here = vec![];
        all_calls(&f, &mut |h| if w.near.get(&h).is_some_and(|n| n.does.is_some()) { here.push(first(h)) });
        let _ = known[g as usize].set(here);
        OPTIMISED.put(g, Done::new(f));
        for h in &callers[g as usize] {
            if waits[*h as usize].fetch_sub(1, AcqRel) == 1 {
                more.push(*h);
            }
        }
    });
    others.iter().for_each(|g| drop(OPTIMISED.put(*g, optimised(first(*g)).unwrap())));
    // From the roots again: much is part of others now. This is also the order in the program.
    in_program(roots, &|g| optimised(g).unwrap())
}
/// All that these lead to.
fn in_program(from: &[Gid], how: &dyn std::ops::Fn(Gid) -> Done) -> Vec<Gid> {
    in_order(from, |g, add| match get(g) {
        Global::Code(_) => match how(g) {
            Done::Shut(p, _) => p.names.iter().chain(p.calls.iter()).for_each(|g| add(*g)),
            Done::Open(f) => {
                for i in &f.all {
                    if let Op::Global(g, _) = i.op {
                        add(g)
                    }
                }
                for c in &f.calls {
                    if let Callee::Global(g) = c.to {
                        add(g)
                    }
                }
            }
        },
        _ => leads(g, add),
    })
}

/// Functions that have to be shown not to fail, also those that nobody calls yet.
pub fn to_prove() -> Vec<Gid> {
    (0..funcs()).filter(|f| func(*f).ast.must_never_fail && fn_generics(*f).names.is_empty()).map(|f| code(Inst::Fn(f, &[]))).collect()
}
/// Those of all that are needed that have to be proven: each `prove fn`, and those on the list.
pub fn asked(all: &[Gid], names: &str) -> Vec<Gid> {
    let names: Set<&str> = names.lines().map(str::trim).collect();
    all.iter().copied().filter(|g| matches!(get(*g), Global::Code(i @ Inst::Fn(f, _)) if func(f).ast.must_never_fail || !names.is_empty() && names.contains(&inst_name(i)[..]))).collect()
}
/// Complains about every `prove fn` in which something is left that could fail, given what it asks for.
/// Running out of memory or stack, and never being done, are not looked at.
pub fn check_proofs(all: &[Gid]) {
    let asked: Vec<Gid> = all.iter().copied().filter(|g| matches!(get(*g), Global::Code(Inst::Fn(f, _)) if func(f).ast.must_never_fail)).collect();
    let why = failing(&asked);
    for g in asked {
        let Global::Code(Inst::Fn(f, _)) = get(g) else { unreachable!() };
        let it = func(f);
        if let Some((at, what)) = why.get(&g).copied() {
            let name = it.name.sym.str().trim_end_matches('\'');
            error(at, format!("it isn't clear that {what}, which `{name}` has to be proven for"));
        }
    }
}
/// The functions of the program itself: where they are, their names, and why they could fail, if they could.
fn own(all: &[Gid]) -> Vec<(&'static str, u32, String, Option<Why>)> {
    let code: Vec<Gid> = all.iter().copied().filter(|g| matches!(get(*g), Global::Code(_))).collect();
    let fails = failing(&code);
    let std = crate::std_root().parent().unwrap().to_str().unwrap().to_string();
    let mut list: Vec<_> = all
        .iter()
        .filter_map(|g| {
            let Global::Code(i @ Inst::Fn(f, _)) = get(*g) else { return None };
            let (file, line, _) = func(f).name.span.place();
            (!file.starts_with(&std) && !file.contains("/.cargo/")).then(|| (file, line, crate::mono::inst_name(i), fails.get(g).copied()))
        })
        .collect();
    list.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
    list
}
/// Tells which functions can never fail, and why others could.
pub fn tell_sure(all: &[Gid]) {
    let list = own(all);
    for (file, line, name, why) in &list {
        match why {
            None => println!("{file}:{line} {name}: never fails"),
            Some((at, what)) => println!("{file}:{line} {name}: it isn't clear that {what}, {}:{}", at.place().0, at.place().1),
        }
    }
    // The places themselves, each once, with in how many functions it is.
    let mut places: Map<(Span, &str), u32> = Map::default();
    for g in all.iter().filter(|g| matches!(get(**g), Global::Code(_))) {
        let mut here = Set::default();
        weak(*g, &mut |x| if let Ok(w) = x { here.insert(w); });
        here.into_iter().for_each(|w| *places.entry(w).or_default() += 1);
    }
    let mut places: Vec<_> = places.into_iter().map(|((at, what), n)| (at.place(), what, n)).collect();
    places.sort();
    for ((file, line, column), what, n) in &places {
        println!("place {file}:{line}:{column} {n} {what}");
    }
    println!("{} places can fail", places.len());
    println!("{} of {} functions never fail", list.iter().filter(|x| x.3.is_none()).count(), list.len());
}
/// The functions named in `names`, one on each line, have to be shown to never fail, as if each was a `prove fn`.
/// This is for sources that rustc reads too.
pub fn check_listed(all: &[Gid], names: &str) {
    let list = own(all);
    for n in names.lines().map(str::trim).filter(|n| !n.is_empty() && !n.starts_with('#')) {
        let mut any = false;
        for (.., why) in list.iter().filter(|x| x.2 == n) {
            any = true;
            if let Some((at, what)) = why {
                error(*at, format!("it isn't clear that {what}, which `{n}` has to be proven for"));
            }
        }
        if !any {
            error(Span(0), format!("`{n}` has to be proven, but there is no such function"));
        }
    }
}
type Why = (Span, &'static str);
/// Everything in this function that could still go wrong, and what it calls, without looking in there.
fn weak(g: Gid, to: &mut dyn FnMut(Result<Why, Gid>)) {
    let Global::Code(i) = get(g) else { return to(Ok((Span(0), "what comes from elsewhere works"))) };
    if out_of_memory(i) {
        return;
    }
    let Some(f) = made(g) else { return to(Ok((Span(0), "this was compiled"))) };
    for i in f.blocks.iter().flat_map(|b| &b.all) {
        match f.op(*i) {
            // What was shown is only looked at again to test the one who shows it.
            Op::StopIf(_, CANNOT_FAIL | 12, _) => {}
            Op::StopIf(_, what, at) => to(Ok((
                at,
                match what {
                    0 => "this is in bounds",
                    4 | 5 => "this isn't divided by zero",
                    7 => "this shift fits",
                    _ => "this fits",
                },
            ))),
            Op::StopUnlessLess(.., at) => to(Ok((at, "this is in bounds"))),
            Op::CheckedBin(.., at) => to(Ok((at, "this fits"))),
            Op::Call(n) => {
                let c = &f.calls[n as usize];
                match c.to {
                    // What stops the program is told where it's called.
                    Callee::Global(h) if c.never_returns && !matches!(get(h), Global::Code(i) if out_of_memory(i)) => to(Ok((c.at, "this never happens"))),
                    Callee::Global(h) => to(Err(h)),
                    Callee::Ptr(_) => to(Ok((c.at, "whatever is called here works"))),
                }
            }
            _ => {}
        }
    }
}
fn out_of_memory(i: Inst) -> bool {
    matches!(i, Inst::Fn(f, _) if func(f).lang.is_some_and(|l| matches!(l.str(), "no_memory" | "no_room")))
}
/// Each function that could fail, and why. It starts from what can go wrong and goes on to who calls that, so in a ring of
/// functions that call each other none counts as fine because the others weren't done yet.
fn failing(all: &[Gid]) -> Map<Gid, Why> {
    let mut why: Map<Gid, Why> = Map::default();
    let mut callers: Map<Gid, Vec<Gid>> = Map::default();
    let (mut seen, mut todo, mut next) = (Set::default(), all.to_vec(), vec![]);
    while let Some(g) = todo.pop() {
        if !seen.insert(g) {
            continue;
        }
        weak(g, &mut |x| match x {
            Ok(w) => {
                if !why.contains_key(&g) {
                    why.insert(g, w);
                    next.push(g);
                }
            }
            Err(h) => {
                callers.entry(h).or_default().push(g);
                todo.push(h);
            }
        });
    }
    while let Some(g) = next.pop() {
        for c in callers.get(&g).into_iter().flatten() {
            if !why.contains_key(c) {
                why.insert(*c, why[&g]);
                next.push(*c);
            }
        }
    }
    why
}
