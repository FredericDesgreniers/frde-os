use crate::{ast::{self, Body, L}, defs::*, globals::Global, lex::{Token, P, T}, noted::Whole, parse::{given, ParsedNode}, pieces, util::*};
use std::sync::{atomic::{AtomicBool, Ordering::Relaxed}, Mutex};

pub static ALSO_LOOK_AT_WHAT_NOTHING_USES: AtomicBool = AtomicBool::new(false);

const FOUND_WITHOUT_ITS_NAME: [Sym; 4] = [kw::impl_, kw::trait_, kw::derive, kw::mod_];
const FOUND_BY_ITS_NAME: [Sym; 9] = [kw::fn_, kw::struct_, kw::enum_, kw::union_, kw::static_, kw::const_, kw::type_, kw::extern_, kw::macro_rules];
const GIVES_A_MACRO_ANOTHER_NAME: [Sym; 2] = [kw::use_, kw::macro_rules];
const COULD_BE_ANYTHING: Sym = kw::impl_;

// WHY: what a macro declares in a body can matter to others who don't name it, such as an impl. Only checking the body tells what that is,
// so which ones could is told from the words alone. A macro can put a call together from pieces, so any name in it could be called. It can't
// make up a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct NameInAMacro {
    name: Sym,
    is_called_or_declares: bool,
}
pub fn called(name: Sym) -> NameInAMacro {
    NameInAMacro { name, is_called_or_declares: true }
}
pub fn names_in(toks: &[Token]) -> Vec<NameInAMacro> {
    let mut all = in_what_was_already_parsed(toks);
    for (i, t) in toks.iter().enumerate().filter(|(_, t)| t.t == T::Ident) {
        let before_a_not = toks.get(i + 1).is_some_and(|t| t.t == T::P(P::Not));
        let is_called_or_declares = before_a_not || FOUND_WITHOUT_ITS_NAME.contains(&t.sym) || FOUND_BY_ITS_NAME.contains(&t.sym);
        let was_given_to_the_macro = i > 0 && toks[i - 1].t == T::P(P::Dollar);
        all.push(if before_a_not && was_given_to_the_macro { called(COULD_BE_ANYTHING) } else { NameInAMacro { name: t.sym, is_called_or_declares } });
    }
    all.sort_unstable();
    all.dedup();
    all
}
pub fn in_what_was_already_parsed(toks: &[Token]) -> Vec<NameInAMacro> {
    let mut all = vec![];
    for (node, written) in toks.iter().filter(|t| t.t == T::AlreadyParsed).map(given) {
        let nobody_knows_its_words = written.is_empty() && matches!(node, ParsedNode::Expr(_) | ParsedNode::Block(_) | ParsedNode::Stmt(_) | ParsedNode::Item(_));
        if nobody_knows_its_words { all.push(called(COULD_BE_ANYTHING)) } else { all.extend(names_in(written)) }
    }
    all
}
pub fn calls_of_macros_in(toks: &[Token]) -> Vec<NameInAMacro> {
    let (mut all, mut i) = (vec![], 0);
    while i + 2 < toks.len() {
        let is_a_call = toks[i].t == T::Ident && toks[i + 1].t == T::P(P::Not) && matches!(toks[i + 2].t, T::P(P::LParen | P::LBrack | P::LBrace));
        if !is_a_call {
            i += 1;
            continue;
        }
        let (given, mut depth) = (i + 2, 0);
        let to = toks[given..].iter().position(|t| {
            match t.t { T::P(P::LParen | P::LBrack | P::LBrace) => depth += 1, T::P(P::RParen | P::RBrack | P::RBrace) => depth -= 1, _ => {} }
            depth == 0
        });
        let to = to.map_or(toks.len(), |n| given + n);
        all.push(called(toks[i].sym));
        all.extend(names_in(&toks[given..to]));
        i = to;
    }
    all
}
pub fn could_have_items(toks: &[Token]) -> bool {
    let is = |i: usize, p: P| toks.get(i).is_some_and(|t| t.t == T::P(p));
    toks.iter().enumerate().any(|(i, t)| match t.sym {
        _ if t.t == T::AlreadyParsed => true,
        _ if t.t != T::Ident => false,
        kw::fn_ => !is(i + 1, P::LParen),
        kw::const_ => !(i > 0 && is(i - 1, P::Star)) || is(i + 2, P::Colon),
        kw::use_ | kw::mod_ => true,
        s if s.str() == "thread_local" => true,
        s => FOUND_WITHOUT_ITS_NAME.contains(&s) || FOUND_BY_ITS_NAME.contains(&s),
    })
}
static IN_EACH_MACRO: Mutex<Vec<(Sym, Vec<NameInAMacro>)>> = Mutex::new(vec![]);
pub fn a_macro(name: Sym, rules: &[Token]) {
    IN_EACH_MACRO.lock().unwrap().push((name, names_in(rules)));
}
pub fn another_name(new: Sym, old: Sym) {
    IN_EACH_MACRO.lock().unwrap().push((new, vec![called(old)]));
}
#[derive(Clone, Copy, PartialEq)]
enum Counts {
    AnyName,
    OnlyWhatIsCalledOrDeclares,
}
struct LeadsTo {
    all: Set<Sym>,
    counts: Counts,
    macros_looked_at: usize,
}
impl LeadsTo {
    fn new(items: &[Sym], counts: Counts) -> LeadsTo {
        let mut out = LeadsTo { all: items.iter().copied().chain([sym("include"), sym("thread_local")]).collect(), counts, macros_looked_at: 0 };
        out.look_at_new_macros();
        out
    }
    // WHY: a macro in a body can make another macro, which is only known from then on.
    fn look_at_new_macros(&mut self) {
        let macros = IN_EACH_MACRO.lock().unwrap();
        let mut from = std::mem::replace(&mut self.macros_looked_at, macros.len());
        loop {
            let before = self.all.len();
            for (name, inside) in &macros[from..] {
                if self.one_of(inside) {
                    self.all.insert(*name);
                }
            }
            if self.all.len() == before {
                return;
            }
            from = 0;
        }
    }
    fn one_of(&self, names: &[NameInAMacro]) -> bool {
        names.iter().any(|n| (n.is_called_or_declares || self.counts == Counts::AnyName) && self.all.contains(&n.name))
    }
}

static NUMBERS_THAT_COULD_DECLARE: Mutex<Vec<(Span, Vec<NameInAMacro>)>> = Mutex::new(vec![]);
fn declares_or_calls(toks: &[Token]) -> Vec<NameInAMacro> {
    let mut all = calls_of_macros_in(toks);
    let declares = |t: &&Token| t.t == T::Ident && (FOUND_WITHOUT_ITS_NAME.contains(&t.sym) || GIVES_A_MACRO_ANOTHER_NAME.contains(&t.sym));
    all.extend(toks.iter().filter(declares).map(|_| called(COULD_BE_ANYTHING)));
    for (i, t) in toks.iter().enumerate().filter(|(_, t)| t.t == T::AlreadyParsed) {
        let written = given(t).1;
        let is_the_name_of_a_macro = toks.get(i + 1).is_some_and(|t| t.t == T::P(P::Not));
        all.extend(if written.is_empty() || is_the_name_of_a_macro { in_what_was_already_parsed(&toks[i..=i]) } else { declares_or_calls(written) });
    }
    all
}
// WHY: such a number is never checked, only the branch of it that is taken is read, and no macro in it is followed. So an impl in it would be
// lost without a word. An error could be too, while a macro tries what fits, so they are collected here.
pub fn a_number_that_is_only_read(toks: &[Token]) {
    let all = declares_or_calls(toks);
    if !all.is_empty() {
        NUMBERS_THAT_COULD_DECLARE.lock().unwrap().push((toks[0].span, all));
    }
}
pub fn refuse_numbers_that_could_declare_something() {
    let all = std::mem::take(&mut *NUMBERS_THAT_COULD_DECLARE.lock().unwrap());
    if !all.is_empty() {
        let could = LeadsTo::new(&FOUND_WITHOUT_ITS_NAME, Counts::AnyName);
        all.iter().filter(|n| could.one_of(&n.1)).for_each(|n| error(n.0, "nothing can be declared in a number that has to be known when it's compiled"));
    }
}

fn body(w: Whole) -> Option<L<Body>> {
    match w { Whole::Fn(f) => func(f).ast.body, Whole::ConstOrStatic(c) => konst(c).ast.value }
}
fn a_macro_made_it(w: Whole) -> bool {
    match w { Whole::Fn(f) => f >= early()[0], Whole::ConstOrStatic(c) => c >= early()[1] }
}
fn it_calls_a_macro_that_could_declare_something(w: Whole) -> bool {
    static ALL: Mutex<Option<LeadsTo>> = Mutex::new(None);
    let mut all = ALL.lock().unwrap();
    let all = all.get_or_insert_with(|| LeadsTo::new(&[&FOUND_WITHOUT_ITS_NAME[..], &FOUND_BY_ITS_NAME].concat(), Counts::AnyName));
    all.look_at_new_macros();
    body(w).is_some_and(|b| all.one_of(b.names_in_calls_of_macros))
}
pub fn a_macro_in_it_could_declare_something(w: Whole) -> bool {
    a_macro_made_it(w) || it_calls_a_macro_that_could_declare_something(w)
}
// WHY: whoever looks for something has to be checked after who declares it. Names alone would often put both into the same turn, as a method can
// have the name of a macro, so who surely calls one comes before that.
pub const TURNS: usize = 4;
// WHY: those that could make others without an end come one after another too, so that it's always the same one that gets too deep, and soon.
pub const COULD_GO_ON_WITHOUT_AN_END: usize = 2;
pub fn in_which_turn_it_is_checked(w: Whole) -> usize {
    static ALL: Mutex<Option<[LeadsTo; COULD_GO_ON_WITHOUT_AN_END]>> = Mutex::new(None);
    let mut all = ALL.lock().unwrap();
    let all = all.get_or_insert_with(|| [Counts::OnlyWhatIsCalledOrDeclares, Counts::AnyName].map(|c| LeadsTo::new(&FOUND_WITHOUT_ITS_NAME, c)));
    all.iter_mut().for_each(|l| l.look_at_new_macros());
    let could_go_on = || a_macro_made_it(w) && it_calls_a_macro_that_could_declare_something(w);
    let declares_an_impl = body(w).and_then(|b| all.iter().position(|l| l.one_of(b.names_in_calls_of_macros)));
    declares_an_impl.unwrap_or_else(|| if could_go_on() { COULD_GO_ON_WITHOUT_AN_END } else { TURNS - 1 })
}
// WHY: a type only says there that all it's made of can come from a browser, and nobody calls it.
fn promises_what_can_come_from_outside(w: Whole) -> bool {
    let Whole::Fn(f) = w else { return false };
    let Owner::Impl(i) = func(f).owner else { return false };
    impl_trait(i).is_some_and(|(t, _)| trait_(t).lang.is_some_and(|l| l.str() == "crosses"))
}
pub fn has_to_be_right_even_if_nothing_uses_it(w: Whole) -> bool {
    let (module_of_it, hides_a_type) = match w { Whole::Fn(f) => (func(f).module, !sig(f).returned_impl_traits.is_empty()), Whole::ConstOrStatic(c) => (konst(c).module, false) };
    ALSO_LOOK_AT_WHAT_NOTHING_USES.load(Relaxed) || hides_a_type || module(module_of_it).root == root_of_the_program() || promises_what_can_come_from_outside(w) || a_macro_in_it_could_declare_something(w)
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
