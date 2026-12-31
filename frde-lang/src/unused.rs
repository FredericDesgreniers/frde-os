use crate::{ast::{self, Body, L}, defs::*, globals::Global, lex::{Token, P, T}, noted::Whole, parse::{given, ParsedNode}, pieces, util::*};
use std::sync::{atomic::{AtomicBool, Ordering::Relaxed}, Mutex, OnceLock};

pub static ALSO_LOOK_AT_WHAT_NOTHING_USES: AtomicBool = AtomicBool::new(false);

const FOUND_WITHOUT_ITS_NAME: [Sym; 3] = [kw::impl_, kw::trait_, kw::derive];
const FOUND_BY_ITS_NAME: [Sym; 9] = [kw::fn_, kw::struct_, kw::enum_, kw::union_, kw::static_, kw::const_, kw::type_, kw::extern_, kw::macro_rules];
const COULD_BE_ANYTHING: Sym = kw::impl_;

// WHY: what a macro declares in a body can matter to others who don't name it, such as an impl. Only checking the body tells what that is,
// so which ones could is told from the words alone.
pub fn macros_and_items_in(toks: &[Token]) -> Vec<Sym> {
    let mut all = in_what_was_already_parsed(toks);
    for (i, t) in toks.iter().enumerate().filter(|(_, t)| t.t == T::Ident) {
        let is_called = toks.get(i + 1).is_some_and(|t| t.t == T::P(P::Not));
        if is_called && i > 0 && toks[i - 1].t == T::P(P::Dollar) {
            all.push(COULD_BE_ANYTHING);
        } else if is_called || FOUND_WITHOUT_ITS_NAME.contains(&t.sym) || FOUND_BY_ITS_NAME.contains(&t.sym) {
            all.push(t.sym);
        }
    }
    all
}
pub fn in_what_was_already_parsed(toks: &[Token]) -> Vec<Sym> {
    let mut all = vec![];
    for (node, written) in toks.iter().filter(|t| t.t == T::AlreadyParsed).map(given) {
        let nobody_knows_its_words = written.is_empty() && matches!(node, ParsedNode::Expr(_) | ParsedNode::Block(_) | ParsedNode::Stmt(_) | ParsedNode::Item(_));
        if nobody_knows_its_words { all.push(COULD_BE_ANYTHING) } else { all.extend(macros_and_items_in(written)) }
    }
    all
}
pub fn calls_of_macros_in(toks: &[Token]) -> Vec<Sym> {
    toks.windows(2).filter(|t| t[0].t == T::Ident && t[1].t == T::P(P::Not)).map(|t| t[0].sym).collect()
}
pub fn could_have_items(toks: &[Token]) -> bool {
    let is = |i: usize, p: P| toks.get(i).is_some_and(|t| t.t == T::P(p));
    toks.iter().enumerate().any(|(i, t)| match t.sym {
        _ if t.t == T::AlreadyParsed => true,
        _ if t.t != T::Ident => false,
        kw::fn_ => !is(i + 1, P::LParen),
        kw::const_ => !(i > 0 && is(i - 1, P::Star)) || is(i + 2, P::Colon),
        kw::use_ | kw::mod_ => true,
        s => FOUND_WITHOUT_ITS_NAME.contains(&s) || FOUND_BY_ITS_NAME.contains(&s),
    })
}
static IN_EACH_MACRO: Mutex<Vec<(Sym, Vec<Sym>)>> = Mutex::new(vec![]);
pub fn a_macro(name: Sym, rules: &[Token]) {
    IN_EACH_MACRO.lock().unwrap().push((name, macros_and_items_in(rules)));
}
pub fn another_name(new: Sym, old: Sym) {
    IN_EACH_MACRO.lock().unwrap().push((new, vec![old]));
}
fn with_all_macros_that_lead_to(items: &[Sym]) -> Set<Sym> {
    let all = IN_EACH_MACRO.lock().unwrap();
    let mut out: Set<Sym> = items.iter().copied().chain([sym("include"), sym("thread_local")]).collect();
    loop {
        let before = out.len();
        for (name, inside) in all.iter() {
            if inside.iter().any(|c| out.contains(c)) {
                out.insert(*name);
            }
        }
        if out.len() == before {
            return out;
        }
    }
}

fn body(w: Whole) -> Option<L<Body>> {
    match w { Whole::Fn(f) => func(f).ast.body, Whole::ConstOrStatic(c) => konst(c).ast.value }
}
fn a_macro_made_it(w: Whole) -> bool {
    match w { Whole::Fn(f) => f >= early()[0], Whole::ConstOrStatic(c) => c >= early()[1] }
}
pub fn a_macro_in_it_could_declare_something(w: Whole) -> bool {
    static ALL: OnceLock<Set<Sym>> = OnceLock::new();
    let all = ALL.get_or_init(|| with_all_macros_that_lead_to(&[&FOUND_WITHOUT_ITS_NAME[..], &FOUND_BY_ITS_NAME].concat()));
    a_macro_made_it(w) || body(w).is_some_and(|b| b.macros_and_items_in_their_words.iter().any(|m| all.contains(m)))
}
pub fn others_could_find_what_a_macro_in_it_declares(w: Whole) -> bool {
    static ALL: OnceLock<Set<Sym>> = OnceLock::new();
    let all = ALL.get_or_init(|| with_all_macros_that_lead_to(&FOUND_WITHOUT_ITS_NAME));
    body(w).is_some_and(|b| b.macros_and_items_in_their_words.iter().any(|m| all.contains(m)))
}
pub fn has_to_be_right_even_if_nothing_uses_it(w: Whole) -> bool {
    let (module_of_it, hides_a_type) = match w { Whole::Fn(f) => (func(f).module, !sig(f).returned_impl_traits.is_empty()), Whole::ConstOrStatic(c) => (konst(c).module, false) };
    ALSO_LOOK_AT_WHAT_NOTHING_USES.load(Relaxed) || hides_a_type || module(module_of_it).root == root_of_the_program() || a_macro_in_it_could_declare_something(w)
}

// WHY: one line for each function with a body: whether something uses it, whether it was checked, whether a trait wants it, where it
// is, and its name.
pub fn list(used: &Set<u32>) -> String {
    let mut all = vec![];
    for f in 0..funcs() {
        let it = func(f);
        let Some(body) = it.ast.body.filter(|_| it.ast.role == ast::Role::Plain && !ast::has(it.ast.attrs, kw::test)) else { continue };
        let of_a_trait = match it.owner { Owner::None => false, Owner::Trait(_) => true, Owner::Impl(i) => impl_trait(i).is_some() };
        let (file, first, _) = it.name.span.place();
        let last = pieces::end_of(body).map(|s| s.place()).filter(|p| p.0 == file).map_or(first, |p| p.1);
        let [used, checked, of_a_trait] = [used.contains(&f), crate::globals::was_checked(f), of_a_trait].map(|b| b as u8);
        all.push(format!("{used}\t{checked}\t{of_a_trait}\t{file}\t{first}\t{last}\t{}\n", it.name.sym));
    }
    all.sort();
    all.concat()
}
pub fn used(all: &[crate::ir::Gid]) -> Set<u32> {
    let ran = crate::noted::RAN_WHILE_COMPILING.lock().unwrap();
    let ran = ran.iter().flatten().filter_map(|w| if let Whole::Fn(f) = w { Some(*f) } else { None });
    let in_the_program = all.iter().filter_map(|g| match crate::globals::get(*g) {
        Global::Code(crate::mono::Inst::Fn(f, _)) => Some(f),
        _ => None,
    });
    in_the_program.chain(ran).collect()
}
