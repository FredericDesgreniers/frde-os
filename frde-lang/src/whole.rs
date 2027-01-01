use crate::{ast, keep::Kept, opt, said, defs::*, globals::*, ir::*, lower, mono::*, noted::Whole, run, ty::*, util::*};
use std::sync::{atomic::{AtomicBool, Ordering::*}, Arc, Mutex};

pub fn each_that_it_leads_to(g: Gid, f: &mut dyn FnMut(Gid)) {
    match get(g) {
        Global::Code(i) => {
            let c = lower::lowered(i);
            c.names.iter().chain(c.calls_as_often_as_made.iter()).for_each(|g| f(*g))
        }
        Global::Data(b) => b.links.iter().for_each(|l| f(l.1)),
        Global::Static(s) => {
            if let Some(b) = static_value(s) {
                b.links.iter().for_each(|l| f(l.1))
            }
        }
        Global::Foreign(_) | Global::PartOfAFunction(..) | Global::LeftByAPartOfAFunction => {}
    }
}
pub fn static_value(s: u32) -> Option<&'static Blob> {
    run::value(Inst::ConstOrStartOfStatic(s, &[]), konst(s).name.span).map(|v| &v.blob)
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
        run::value(Inst::ConstOrStartOfStatic(c, &[]), konst(c).name.span);
        stop_if_failed();
    }
}
pub fn known(all: &[Gid]) -> said::Known {
    let code: Vec<Arc<lower::Packed>> = all.iter().filter_map(|g| if let Global::Code(i) = get(*g) { Some(lower::lowered(i)) } else { None }).collect();
    let statics = all.iter().filter_map(|g| if let Global::Static(s) = get(*g) { run::value(Inst::ConstOrStartOfStatic(s, &[]), konst(s).name.span).map(|v| &v.heard) } else { None });
    said::Known::new(code.iter().map(|l| &l.heard).chain(statics))
}
// WHY: the program is put together in this order, so it has to be the same each time, whoever found something first.
fn with_all_they_lead_to(roots: &[Gid], leads: impl std::ops::Fn(Gid, &mut dyn FnMut(Gid))) -> Vec<Gid> {
    let mut seen = vec![false; globals() as usize];
    let mut is_new = |g: Gid| {
        if g as usize >= seen.len() {
            seen.resize(g as usize + 1, false);
        }
        !std::mem::replace(&mut seen[g as usize], true)
    };
    let mut out: Vec<Gid> = roots.iter().copied().filter(|g| is_new(*g)).collect();
    let mut i = 0;
    while i < out.len() {
        leads(out[i], &mut |h| {
            if is_new(h) {
                out.push(h)
            }
        });
        i += 1;
    }
    out
}
pub fn needed(roots: &[Gid]) -> Vec<Gid> {
    const MOST: usize = 1 << 18;
    static SEEN: [AtomicBool; MOST] = [const { AtomicBool::new(false) }; MOST];
    let start = roots.iter().copied().filter(|g| !SEEN[*g as usize].swap(true, Relaxed)).collect();
    spread(start, |g, more| {
        each_that_it_leads_to(g, &mut |h| {
            if !SEEN[h as usize].swap(true, Relaxed) {
                more.push(h)
            }
        });
    });
    with_all_they_lead_to(roots, each_that_it_leads_to)
}
pub fn roots() -> Vec<Gid> {
    let mut out = vec![];
    out.extend(exports().into_iter().map(|(f, _)| code(Inst::Fn(f, &[]))));
    if let Some(m) = main_fn() {
        out.push(code(Inst::Fn(m, &[])));
    }
    for l in ["check_failed", "begin", "end", "mem_move", "mem_fill", "mem_compare"] {
        out.push(code(Inst::Fn(lang_fn(l), &[])));
    }
    out
}
pub fn exports() -> Vec<(u32, Sym)> {
    let own = |f: &u32| !func(*f).foreign && fn_generics(*f).names.is_empty() && module(module(func(*f).module).root).name.str() != "std";
    (0..funcs()).filter(own).filter_map(|f| Some((f, name_for_other_languages(f)?))).collect()
}
pub fn name_for_other_languages(f: u32) -> Option<Sym> {
    let it = func(f);
    if ast::has(it.ast.attrs, kw::no_mangle) {
        return Some(it.name.sym);
    }
    ast::attr(it.ast.attrs, sym("export_name")).and_then(|a| a.toks.iter().find(|t| t.t == crate::lex::T::Str)).map(|t| t.sym)
}
pub fn by_name_for_other_languages(name: Sym) -> Gid {
    static ALL: std::sync::OnceLock<Map<Sym, u32>> = std::sync::OnceLock::new();
    let all = ALL.get_or_init(|| (0..funcs()).filter(|f| !func(*f).foreign).filter_map(|f| Some((name_for_other_languages(f)?, f))).collect());
    match all.get(&name) {
        Some(f) => code(Inst::Fn(*f, &[])),
        None => global(Global::Foreign(name)),
    }
}
type HasToPanic = bool;
pub fn tests() -> Vec<(u32, HasToPanic)> {
    (0..funcs()).filter(|f| ast::has(func(*f).ast.attrs, sym("test")) && crate::defs::is_tested(func(*f).module) && !ast::has(func(*f).ast.attrs, sym("ignore"))).map(|f| (f, ast::has(func(f).ast.attrs, sym("should_panic")))).collect()
}
pub fn functions_of_the_server() -> impl Iterator<Item = u32> {
    (0..funcs()).filter(|f| ast::attr(func(*f).ast.attrs, sym("server")).is_some())
}
pub fn functions_of_the_server_by_name() -> Vec<(String, u32)> {
    let mut all: Vec<(String, u32)> = vec![];
    for f in functions_of_the_server() {
        let name = crate::tag::name_from_outside(func(f).ast);
        if all.iter().any(|a| a.0 == name) {
            error(func(f).name.span, if name.ends_with("-effect") { "there is another `#[effect]` of this change" } else { "there is another `#[server]` with this name, in a file with the same name" });
        }
        all.push((name, f));
    }
    all
}
pub fn refuse_functions_of_the_server_for_any_type() -> bool {
    let all: Vec<u32> = functions_of_the_server().filter(|f| !sig(*f).generics.names.is_empty()).collect();
    all.iter().for_each(|f| error(func(*f).name.span, "a `#[server]` can't be for any type, because a browser can only ask for one that's there"));
    all.is_empty()
}
fn refuse_effects_of_nothing(all: &[(String, u32)]) {
    for (name, f) in all {
        let Some(of) = name.strip_suffix("-effect") else { continue };
        match all.iter().find(|a| a.0.strip_suffix("-change") == Some(of)) {
            None => error(func(*f).name.span, format!("there is no `#[change]` called `{}` in {}.frde", of.rsplit('.').next().unwrap(), of.split('.').next().unwrap())),
            Some((_, change)) if !sig(*f).params.is_empty() && sig(*f).params[..] != sig(*change).params[1..] => error(func(*f).name.span, "an `#[effect]` is given nothing, or all that its change is given after what it changes"),
            _ => {}
        }
    }
}
pub fn calls_from_outside() -> Vec<(String, Inst, u8)> {
    refuse_effects_of_nothing(&functions_of_the_server_by_name());
    let answers = lang_fn("answer_a_call");
    functions_of_the_server_by_name().into_iter().map(|(name, f)| {
        let Kind::Adt(_, [ret, ..]) = *sig(f).ret else { unreachable!() };
        (name, Inst::Fn(answers, list(&[mk(Kind::FnDef(f, &[])), Ty::tuple(sig(f).params), *ret].map(|t| t.without_lives()))), crate::shared::what_it_is_for(func(f).ast))
    }).collect()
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

#[derive(Clone)]
enum GoodOnItsOwn {
    // WHY: it's looked at each time that a caller is made fast, and to unpack it each time would take long.
    WithItsCode(Arc<Func>),
    IsOnlyCalled(Arc<lower::Packed>, EffectOnMemory),
}
impl GoodOnItsOwn {
    fn new(f: Func) -> GoodOnItsOwn {
        if opt::may_be_inlined(&f) {
            return GoodOnItsOwn::WithItsCode(Arc::new(f));
        }
        let does = f.effect;
        GoodOnItsOwn::IsOnlyCalled(Arc::new(lower::Packed::new(lower::Lowered { f, heard: Default::default() })), does)
    }
    fn f(self) -> Arc<Func> {
        match self {
            GoodOnItsOwn::WithItsCode(f) => f,
            GoodOnItsOwn::IsOnlyCalled(p, _) => Arc::new(p.f()),
        }
    }
    fn does(&self) -> EffectOnMemory {
        match self {
            GoodOnItsOwn::WithItsCode(f) => f.effect,
            GoodOnItsOwn::IsOnlyCalled(_, does) => *does,
        }
    }
}
static OPTIMISED: Memo<Gid, GoodOnItsOwn> = Memo::new();
fn optimised(g: Gid) -> Option<GoodOnItsOwn> {
    OPTIMISED.get(&g)
}
static MADE_AGAIN_WITH_FACTS: Memo<Gid, Arc<Func>> = Memo::new();
pub fn made(g: Gid) -> Option<Arc<Func>> {
    MADE_AGAIN_WITH_FACTS.get(&g).or_else(|| Some(optimised(g)?.f()))
}
pub fn narrow_with_facts_of_the_whole_program(all: &[Gid], roots: &[Gid], right_whoever_calls_them: &[Gid], said: &said::Known, kept: &Kept) -> Vec<Gid> {
    let code = |g: &Gid| matches!(get(*g), Global::Code(_));
    let every: Vec<Gid> = in_program(&[all, right_whoever_calls_them].concat(), &|g| optimised(g).unwrap());
    let fns: Vec<(Gid, GoodOnItsOwn)> = every.iter().filter(|g| code(g)).map(|g| (*g, optimised(*g).unwrap())).collect();
    // WHY: this gives back the memory of those that aren't in `every`: they became a part of others or are never called.
    OPTIMISED.clear();
    let fns: Vec<(Gid, Arc<Func>)> = each_given_away(fns, |(g, f)| (g, f.f()));
    // WHY: what has an address can be called by anyone, and so can what the last steps put in.
    let mut called_by_anybody: Set<Gid> = roots.iter().chain(right_whoever_calls_them).copied().filter(code).collect();
    let w = World::default();
    for h in [opt::MemoryHelper::Move, opt::MemoryHelper::Fill, opt::MemoryHelper::Compare] {
        called_by_anybody.insert(opt::World::helper(&w, h));
    }
    for (g, f) in &fns {
        called_by_anybody.extend(f.all.iter().filter_map(|i| if let Op::Global(g, _) = i.op { Some(g) } else { None }).filter(code));
        if f.abi != Abi::Own {
            called_by_anybody.insert(*g);
        }
    }
    every.iter().filter(|g| !code(g)).for_each(|g| each_that_it_leads_to(*g, &mut |h| if code(&h) { drop(called_by_anybody.insert(h)) }));
    let known = opt::Whole::new(&opt::Start { all: &fns.iter().map(|(g, f)| (*g, &**f)).collect::<Vec<_>>(), called_by_anybody: &called_by_anybody, always: &said::always, before_it_runs: &|o| said.before_the_program_starts(o), from_before: &|g, answers, make| kept.what_it_does_if_told(g, answers, make) });
    if std::env::var("FRDE_SAID").is_ok() {
        let mut l: Vec<_> = known.what_names_stand_for().into_iter().filter(|x| said::always(x.0).is_none()).map(|(o, s, t)| format!("{} {t:?} {:?} {:?}", said::name(o), s.u, s.s)).collect();
        l.sort();
        l.iter().for_each(|l| eprintln!("{l}"));
    }
    // WHY: the old one of each is dropped as soon as the new one is made, so that there are never two of all of them in memory.
    let new: Vec<(Gid, Arc<Func>)> = each_given_away(fns, |(g, f)| {
        let facts = opt::Told::new(&f, &opt::WholeSeenFrom { whole: &known, me: g, always: &said::always });
        (g, Arc::new(kept.or(|k| k.key_with_facts_of_the_program(g, &facts.every_answer), || opt::optimise_again_with_facts(&f, &World { facts: Some(&facts), ..World::default() })).0))
    });
    // WHY: the names of fields are gone from their numbers now, so some that differed only in those are the same.
    let ids: Vec<Gid> = new.iter().map(|x| x.0).collect();
    let new: Map<Gid, Arc<Func>> = new.into_iter().collect();
    let firsts = first_that_is_the_same(&opt::bottom_up(&ids, |g, to| all_calls(&new[&g], to)), &|g| hash_and_calls(&new[&g]), &|g| new[&g].clone());
    for (g, f) in new {
        let mut f = Arc::unwrap_or_clone(f);
        for c in &mut f.calls {
            if let Callee::Global(h) = &mut c.to {
                *h = firsts.get(*h as usize).copied().unwrap_or(*h);
            }
        }
        MADE_AGAIN_WITH_FACTS.put(g, Arc::new(f));
    }
    in_program(roots, &|g| GoodOnItsOwn::WithItsCode(made(g).unwrap()))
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
fn hash_and_calls(f: &Func) -> (u64, Vec<Gid>) {
    let mut calls = vec![];
    all_calls(f, &mut |h| calls.push(h));
    (opt::hash_without_whom_it_calls(f), calls)
}
// WHY: what a function calls has to come before it in `order`.
fn first_that_is_the_same(order: &[Gid], hash_and_calls: &(dyn std::ops::Fn(Gid) -> (u64, Vec<Gid>) + Sync), how: &(dyn std::ops::Fn(Gid) -> Arc<Func> + Sync)) -> Vec<Gid> {
    let hashes = each(order, |g| hash_and_calls(*g));
    let mut only_have_the_same_hash: Set<(Gid, Gid)> = Set::default();
    loop {
        let mut firsts: Vec<Gid> = (0..order.iter().max().map_or(0, |g| *g + 1)).collect();
        let mut found: Map<u64, Vec<Gid>> = Map::default();
        let mut seem_the_same: Vec<(Gid, Gid)> = vec![];
        for (g, (m, calls)) in order.iter().zip(&hashes) {
            // WHY: the compiler looks for just these, by their name or as a part of a contract, so none is replaced by another that does the
            // same.
            if matches!(get(*g), Global::Code(Inst::Fn(f, _)) if func(f).lang.is_some() || func(f).ast.role != ast::Role::Plain) {
                continue;
            }
            let m = calls.iter().fold(*m, |m, h| hash_of(&(m, firsts.get(*h as usize).copied().unwrap_or(*h))));
            let like = found.entry(m).or_default();
            match like.iter().find(|h| !only_have_the_same_hash.contains(&(*g, **h))) {
                Some(h) => {
                    firsts[*g as usize] = *h;
                    seem_the_same.push((*g, *h));
                }
                None => like.push(*g),
            }
        }
        let call = |a: Gid, b: Gid| a == b || firsts.get(a as usize).is_some_and(|a| firsts.get(b as usize) == Some(a));
        let are = each(&seem_the_same, |(g, h)| opt::same(&how(*g), &how(*h), &call));
        let differ = seem_the_same.into_iter().zip(are).filter(|(_, are)| !are).map(|x| x.0);
        let had = only_have_the_same_hash.len();
        only_have_the_same_hash.extend(differ);
        if only_have_the_same_hash.len() == had {
            return firsts;
        }
    }
}
// WHY: what those that it calls call can become a part of it too. `ready` has those that it waited for. Of the rest nobody knows whether
// they are done, which is only luck, so what one of those calls is heard of only if it knew that one itself: `knew` has which those are.
fn heard_of_others(calls: Vec<Gid>, called_only_once: &dyn std::ops::Fn(Gid) -> bool, ready: &dyn std::ops::Fn(Gid) -> Option<GoodOnItsOwn>, knew: &dyn std::ops::Fn(Gid, Gid) -> Option<GoodOnItsOwn>) -> Map<Gid, HeardOfAnother> {
    let mut out: Map<Gid, HeardOfAnother> = Map::default();
    type WhoseIfDone = Option<Gid>;
    let calls_of = |f: &Func| f.calls.iter().filter_map(|c| if let Callee::Global(g) = c.to { Some(g) } else { None }).collect();
    let mut todo: Vec<(Vec<Gid>, WhoseIfDone)> = vec![];
    let (mut calls, mut of, mut first) = (calls, None, true);
    loop {
        for g in calls {
            let made = if first { ready(g) } else { of.and_then(|h| knew(h, g)) };
            // WHY: what is there already stays, unless more is known of it this time.
            if out.get(&g).is_some_and(|n| n.effect_if_made.is_some() || made.is_none()) {
                continue;
            }
            let means = means(g);
            let effect_if_made = made.as_ref().map(|f| f.does());
            // WHY: whoever calls `assume` or `old` needs the code itself, also if it would be too large to be a part of others.
            let code_if_it_matters = made.filter(|f| matches!(means, Meaning::Assume | Meaning::Old) || matches!(f, GoodOnItsOwn::WithItsCode(_))).map(|f| f.f());
            // WHY: until it's made, all there is of one with a contract is its outside.
            let means = if matches!(means, Meaning::OutsideOfContract(_)) && effect_if_made.is_some() { Meaning::Other } else { means };
            todo.extend(code_if_it_matters.iter().map(|f| (calls_of(f), Some(g))));
            if let Meaning::OutsideOfContract(f) = &means {
                todo.push((calls_of(f), None));
            }
            out.insert(g, HeardOfAnother { called_only_once: code_if_it_matters.is_some() && called_only_once(g), means, effect_if_made, code_if_it_matters });
        }
        let Some(next) = todo.pop() else { return out };
        (calls, of) = next;
        first = false;
    }
}
pub fn optimise(all: &[Gid], roots: &[Gid], kept: &Kept) -> Vec<Gid> {
    use std::sync::atomic::AtomicU32;
    let raw = |g: Gid| {
        let Global::Code(i) = get(g) else { unreachable!() };
        lower::lowered(i)
    };
    let code: Vec<Gid> = all.iter().copied().filter(|g| matches!(get(*g), Global::Code(_))).collect();
    let order = opt::bottom_up(&code, |g, f| raw(g).calls_as_often_as_made.iter().filter(|g| is_code(**g)).for_each(|g| f(*g)));
    let most = order.iter().max().map_or(0, |g| *g as usize + 1);
    let raw_hash_and_calls = |g: Gid| {
        let f = raw(g);
        (f.hash_without_whom_it_calls(), f.calls_as_often_as_made.iter().copied().filter(|h| is_code(*h)).collect())
    };
    let firsts = first_that_is_the_same(&order, &raw_hash_and_calls, &|g| Arc::new(raw(g).f()));
    let first = |g: Gid| firsts.get(g as usize).copied().unwrap_or(g);
    let (order, others): (Vec<Gid>, Vec<Gid>) = order.into_iter().partition(|g| first(*g) == *g);
    for g in &others {
        if let Global::Code(i) = get(*g) {
            lower::forget(i);
        }
    }
    let mut place_in_order = vec![u32::MAX; most];
    order.iter().enumerate().for_each(|(i, g)| place_in_order[*g as usize] = i as u32);
    let mut times_called = vec![0u32; most];
    let mut calls_not_done_yet: Vec<AtomicU32> = (0..most).map(|_| AtomicU32::new(0)).collect();
    let mut callers: Vec<Vec<Gid>> = vec![vec![]; most];
    for g in &order {
        let f = raw(*g);
        for h in f.calls_as_often_as_made.iter().filter(|h| is_code(**h)).map(|h| first(*h)) {
            times_called[h as usize] += 1;
            if place_in_order[h as usize] < place_in_order[*g as usize] {
                callers[h as usize].push(*g);
                *calls_not_done_yet[*g as usize].get_mut() += 1;
            }
        }
        f.names.iter().filter(|h| is_code(**h)).for_each(|h| times_called[*h as usize] += 2);
    }
    for g in all {
        if !is_code(*g) {
            each_that_it_leads_to(*g, &mut |h| if is_code(h) { times_called[h as usize] += 2 });
        }
    }
    roots.iter().for_each(|g| times_called[*g as usize] += 2);
    let done_before_it: Vec<std::sync::OnceLock<Vec<Gid>>> = (0..most).map(|_| std::sync::OnceLock::new()).collect();
    let start = order.iter().copied().filter(|g| calls_not_done_yet[*g as usize].load(Relaxed) == 0).collect();
    let mut steps_until_all_who_wait_are_done = vec![0u64; most];
    for g in order.iter().rev() {
        let longest = callers[*g as usize].iter().map(|h| steps_until_all_who_wait_are_done[*h as usize]).max();
        steps_until_all_who_wait_are_done[*g as usize] = longest.unwrap_or(0) + raw(*g).steps as u64;
    }
    spread_highest_first(start, |g| steps_until_all_who_wait_are_done[*g as usize], |g, more| {
        if let Ok(n) = std::env::var("FRDE_STEPS") {
            opt::SHOW_EVERY_STEP.set(name(g).strip_prefix(&n).is_some_and(|r| r.is_empty() || r.starts_with('<')));
        }
        // WHY: what comes from elsewhere has no place here, and its number can be higher than all that have.
        let once = |h: Gid| times_called.get(first(h) as usize) == Some(&1);
        let ready = |h: Gid| Some(first(h)).and_then(|h| place_in_order.get(h as usize).filter(|x| **x < place_in_order[g as usize]).and_then(|_| optimised(h)));
        let f = raw(g);
        // WHY: the outside of a contract stays, because those that call it ask how it was written.
        match get(g) {
            Global::Code(i) if !is_outside_of_contract(i) => lower::forget(i),
            _ => {}
        }
        let knew = |h: Gid, k: Gid| done_before_it[first(h) as usize].get().filter(|l| l.contains(&first(k))).and_then(|_| optimised(first(k)));
        let w = World { near: heard_of_others(f.calls_as_often_as_made.iter().map(|h| first(*h)).collect(), &once, &ready, &knew), facts: None };
        let (f, sum) = kept.or(|k| k.key_as_it_was_written(&f, &first, &w.near), || {
            let mut raw = f.f();
            for c in &mut raw.calls {
                if let Callee::Global(h) = &mut c.to {
                    *h = first(*h);
                }
            }
            let mut f = opt::optimise(raw, &w);
            f.give_back_spare_room();
            f
        });
        kept.say_how_it_became(g, sum);
        let mut here = vec![];
        all_calls(&f, &mut |h| if w.near.get(&h).is_some_and(|n| n.effect_if_made.is_some()) { here.push(first(h)) });
        let _ = done_before_it[g as usize].set(here);
        OPTIMISED.put(g, GoodOnItsOwn::new(f));
        for h in &callers[g as usize] {
            if calls_not_done_yet[*h as usize].fetch_sub(1, AcqRel) == 1 {
                more.push(*h);
            }
        }
    });
    others.iter().for_each(|g| drop(OPTIMISED.put(*g, optimised(first(*g)).unwrap())));
    // WHY: much is part of others now, so it starts from the roots again. This is also the order in the program.
    in_program(roots, &|g| optimised(g).unwrap())
}
fn in_program(from: &[Gid], how: &dyn std::ops::Fn(Gid) -> GoodOnItsOwn) -> Vec<Gid> {
    with_all_they_lead_to(from, |g, add| match get(g) {
        Global::Code(_) => match how(g) {
            GoodOnItsOwn::IsOnlyCalled(p, _) => p.names.iter().chain(p.calls_as_often_as_made.iter()).for_each(|g| add(*g)),
            GoodOnItsOwn::WithItsCode(f) => {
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
        _ => each_that_it_leads_to(g, add),
    })
}

pub fn all_prove_fns() -> Vec<Gid> {
    (0..funcs()).filter(|f| func(*f).ast.must_never_fail && fn_generics(*f).names.is_empty()).map(|f| code(Inst::Fn(f, &[]))).collect()
}
pub fn prove_fns_and_listed(all: &[Gid], names: &str) -> Vec<Gid> {
    let names: Set<&str> = names.lines().map(str::trim).collect();
    all.iter().copied().filter(|g| matches!(get(*g), Global::Code(i @ Inst::Fn(f, _)) if func(f).ast.must_never_fail || !names.is_empty() && names.contains(&inst_name(i)[..]))).collect()
}
// WHY: a function that runs out of memory or stack, or is never done, still counts as one that never fails.
pub fn check_proofs(all: &[Gid]) {
    let asked: Vec<Gid> = all.iter().copied().filter(|g| matches!(get(*g), Global::Code(Inst::Fn(f, _)) if func(f).ast.must_never_fail)).collect();
    let why = why_each_could_fail(&asked);
    for g in asked {
        let Global::Code(Inst::Fn(f, _)) = get(g) else { unreachable!() };
        let it = func(f);
        if let Some((at, what)) = why.get(&g).copied() {
            let name = it.name.sym.str().trim_end_matches('\'');
            error(at, format!("it isn't clear that {what}, which `{name}` has to be proven for"));
        }
    }
}
fn where_name_and_why_it_could_fail(all: &[Gid]) -> Vec<(&'static str, u32, String, Option<Why>)> {
    let code: Vec<Gid> = all.iter().copied().filter(|g| matches!(get(*g), Global::Code(_))).collect();
    let fails = why_each_could_fail(&code);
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
pub fn tell_which_can_never_fail(all: &[Gid]) {
    let list = where_name_and_why_it_could_fail(all);
    for (file, line, name, why) in &list {
        match why {
            None => println!("{file}:{line} {name}: never fails"),
            Some((at, what)) => println!("{file}:{line} {name}: it isn't clear that {what}, {}:{}", at.place().0, at.place().1),
        }
    }
    type InHowManyFunctions = u32;
    let mut places: Map<(Span, &str), InHowManyFunctions> = Map::default();
    for g in all.iter().filter(|g| matches!(get(**g), Global::Code(_))) {
        let mut here = Set::default();
        what_could_go_wrong(*g, &mut |x| if let Ok(w) = x { here.insert(w); });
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
// WHY: so the same can be asked of sources that rustc reads too, which have no `prove fn`.
pub fn check_listed_as_if_prove_fns(all: &[Gid], names: &str) {
    let list = where_name_and_why_it_could_fail(all);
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
// WHY: what a function calls is given back by its number, and nobody looks into it here.
fn what_could_go_wrong(g: Gid, to: &mut dyn FnMut(Result<Why, Gid>)) {
    let Global::Code(i) = get(g) else { return to(Ok((Span(0), "what comes from elsewhere works"))) };
    if out_of_memory(i) {
        return;
    }
    let Some(f) = made(g) else { return to(Ok((Span(0), "this was compiled"))) };
    for i in f.blocks.iter().flat_map(|b| &b.all) {
        match f.op(*i) {
            // WHY: it was shown that this can't fail. Only a compiler with `doubt` still looks when the program runs.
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
                    // WHY: for something that never returns, the mistake is at the call, and not in what is called.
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
// WHY: it starts from what can go wrong and goes on to who calls that, so in a ring of functions that call each other none counts as
// fine because the others weren't done yet.
fn why_each_could_fail(all: &[Gid]) -> Map<Gid, Why> {
    let mut why: Map<Gid, Why> = Map::default();
    let mut callers: Map<Gid, Vec<Gid>> = Map::default();
    let (mut seen, mut todo, mut next) = (Set::default(), all.to_vec(), vec![]);
    while let Some(g) = todo.pop() {
        if !seen.insert(g) {
            continue;
        }
        what_could_go_wrong(g, &mut |x| match x {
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
