// WHY: a page and its server each get half of what is written once: what is shared, what may change it, and what follows from a change.
use crate::{ast::*, lex::Token, mac::SourceWithNodes, parse::{is_configured, is_for_scripts, Fail, ParsedNode, R}, util::*};
use std::fmt::Write;

pub const ATTRIBUTES: [&str; 3] = ["shared", "change", "effect"];
pub fn is_one_of_two_halves(attrs: Attrs) -> Option<Attr> {
    attrs.iter().copied().find(|a| ATTRIBUTES.contains(&a.name.str()))
}
pub fn part_it_is(server: &Attr) -> Option<(&'static str, &'static str)> {
    let [what, _, of] = server.toks else { return None };
    Some((what.sym.str(), of.sym.str()))
}
const TEXT: &str = "::alloc::string::String";

pub fn both_halves(i: Item, a: Attr, rust: bool) -> R<Vec<Item>> {
    let at = i.name.span;
    if is_for_scripts() && is_configured("server") {
        error(at, format!("`#[{}]` needs a server that is a program, which `--serve` makes", a.name));
        return Ok(vec![i]);
    }
    match (a.name.str(), i.kind) {
        ("shared", ItemKind::Struct(s)) if is_for_one_type(&s.generics) => shared(i, rust),
        ("shared", _) => { error(at, "only a struct can be `#[shared]`, and not one for any type"); Ok(vec![i]) }
        ("change", ItemKind::Fn(f)) => change(i, f, a, rust),
        ("effect", ItemKind::Fn(f)) => effect(i, f, a, rust),
        _ => { error(at, format!("only a function can be `#[{}]`", a.name)); Ok(vec![i]) }
    }
}
fn shared(mut i: Item, rust: bool) -> R<Vec<Item>> {
    let (name, at) = (i.name.sym, i.name.span);
    let has = |what: &str| i.attrs.iter().any(|a| a.name == kw::derive && a.toks.iter().any(|t| t.sym.str() == what));
    let missing: Vec<&str> = ["Clone", "PartialEq", "Crosses"].into_iter().filter(|w| !has(w)).collect();
    let toks: Vec<Token> = crate::mac::tokens_of(missing.join(", "), at);
    i.attrs = keep_all([i.attrs, &[Attr { name: kw::derive, toks: keep_all(toks) }]].concat());
    let text = if is_for_scripts() {
        format!("impl ::web::Shared for {name} {{ fn name() -> ::web::Js {{ ::web::literal({:?}) }} }}", format!("{}-shared", name_from(at, name)))
    } else {
        format!("impl ::web::Shared for {name} {{
            const NAME: &'static str = \"{name}\";
            fn held() -> &'static ::std::sync::Mutex<::core::option::Option<::web::Held<Self>>> {{ static HELD: ::std::sync::Mutex<::core::option::Option<::web::Held<{name}>>> = ::std::sync::Mutex::new(::core::option::Option::None); &HELD }}
        }}
        #[server(shared, {name})] async fn {name}_for_a_page(seen: u64, page: u64) -> ::core::option::Option<(u64, {name}, ::alloc::vec::Vec<u64>)> {{ ::web::shared::<{name}>().after(seen, page) }}")
    };
    let mut all = SourceWithNodes { text, nodes: vec![] }.items(at, rust)?;
    all.push(i);
    Ok(all)
}
fn is_for_one_type(g: &Generics) -> bool { g.params.is_empty() && g.lives.is_empty() }
struct Given { names: Vec<Sym>, types: Vec<L<Ty>> }
fn given(params: &[Param]) -> R<Given> {
    let mut all = Given { names: vec![], types: vec![] };
    for p in params {
        let PatKind::Bind { name, by_ref: None, .. } = p.pat.kind else {
            error(p.pat.span, "what a page gives to a server needs a name");
            return Err(Fail);
        };
        all.names.push(name.sym);
        all.types.push(keep(p.ty));
    }
    Ok(all)
}
impl Given {
    fn params(&self, w: &mut SourceWithNodes) -> String {
        self.names.iter().zip(&self.types).map(|(n, t)| format!("{n}: {}, ", w.node(ParsedNode::Ty(t)))).collect()
    }
    fn clones(&self) -> String { self.names.iter().map(|n| format!(", ::core::clone::Clone::clone(&{n})")).collect() }
}
fn change(i: Item, f: L<Fn>, a: Attr, rust: bool) -> R<Vec<Item>> {
    let (name, at) = (f.name.sym, f.name.span);
    let waits = match a.toks { [] => false, [t] if t.sym.str() == "wait" => true, _ => { error(at, "a `#[change]` can only be `#[change(wait)]`"); false } };
    let of = f.params.first().and_then(|p| match p.ty.kind { TyKind::Ref(true, _, of) if !f.first_param_is_self => Some(of), _ => None });
    let Some(of) = of.filter(|_| is_for_one_type(&f.generics)) else {
        error(at, "a `#[change]` begins with what it changes, as in `fn add(all: &mut Groceries, name: String)`, and isn't for any type");
        return Ok(vec![i]);
    };
    let given = given(&f.params[1..])?;
    let mut w = SourceWithNodes { text: String::new(), nodes: vec![] };
    let (of, params, clones) = (w.node(ParsedNode::Ty(of)), given.params(&mut w), given.clones());
    let answer = format!("::core::result::Result<(), {TEXT}>");
    let for_a_page = format!("#[server(change, {name})] async fn {name}_for_a_page(id_of_this_change: u64, {params}) -> {answer}");
    if !is_for_scripts() {
        let sent: String = given.names.iter().map(|n| format!(".and(&{n})")).collect();
        write!(w.text, "{for_a_page} {{ let sent = ::web::Given::new(){sent}; ::web::changed_by_a_page::<{of}>(id_of_this_change, move |what_it_changes| ::web::Outcome::wrong({name}(what_it_changes{clones})), {:?}, sent) }}", format!("{}-effect", name_from(at, name))).unwrap();
        let mut all = w.items(at, rust)?;
        all.push(i);
        return Ok(all);
    }
    let copies: String = given.names.iter().map(|n| format!("let {n} = ::core::clone::Clone::clone(&{n}); ")).collect();
    let args: String = given.names.iter().map(|n| format!(", {n}")).collect();
    write!(w.text, "fn {name}({params}) {{ let for_the_server = {{ {copies} move |id_of_this_change: u64| {name}_for_a_page(id_of_this_change{args}) }}; ::web::change::<{of}>({waits}, move |what_it_changes| ::web::Outcome::wrong({name}_as_written(what_it_changes{clones})), for_the_server) }} {for_a_page} {{ loop {{}} }}").unwrap();
    let mut all = w.items(at, rust)?;
    all[0].visibility = i.visibility;
    let as_written = Name { sym: sym(&format!("{name}_as_written")), ..f.name };
    all.push(Item { name: as_written, kind: ItemKind::Fn(keep(Fn { name: as_written, ..*f })), ..i });
    Ok(all)
}
// WHY: what a server does then can be a secret, so a page has nothing of it, not even the name.
fn effect(i: Item, f: L<Fn>, a: Attr, rust: bool) -> R<Vec<Item>> {
    if is_for_scripts() {
        return Ok(vec![]);
    }
    let (name, at) = (f.name.sym, f.name.span);
    let of: Vec<Sym> = a.toks.iter().filter(|t| t.t == crate::lex::T::Ident).map(|t| t.sym).collect();
    let Some(last) = of.last() else {
        error(at, "an `#[effect]` says of which change, as in `#[effect(add)]`");
        return Ok(vec![i]);
    };
    let of = if let [.., file, _] = of[..] { format!("{file}.{last}") } else { name_from(at, *last) };
    let given = given(f.params)?;
    let mut w = SourceWithNodes { text: String::new(), nodes: vec![] };
    let params = given.params(&mut w);
    let (file, _) = of.rsplit_once('.').unwrap();
    write!(w.text, "#[server(effect, \"{file}.{last}\")] async fn {name}_after_it({params}) -> ::core::result::Result<(), {TEXT}> {{ match ::web::Outcome::wrong(::web::wait_for({name}({}))) {{ ::core::option::Option::None => ::core::result::Result::Ok(()), ::core::option::Option::Some(why) => ::core::result::Result::Err(why) }} }}", given.names.iter().map(|n| format!("{n}, ")).collect::<String>()).unwrap();
    let mut all = w.items(at, rust)?;
    all.push(i);
    Ok(all)
}
fn name_from(at: Span, name: Sym) -> String { crate::tag::name_in_its_file(at, name) }
// WHY: `std/serve.frde` has the same ones in the same order, and lets a page only ask for the first two.
pub const WHAT_A_CALL_IS_FOR: [&str; 4] = ["a page", "change", "shared", "effect"];
pub fn what_it_is_for(f: &Fn) -> u8 {
    let part = attr(f.attrs, sym("server")).and_then(|a| part_it_is(&a));
    part.map_or(0, |(what, _)| WHAT_A_CALL_IS_FOR.iter().position(|w| *w == what).unwrap() as u8)
}
pub fn name_from_outside(f: &Fn) -> Option<String> {
    let (what, of) = part_it_is(&attr(f.attrs, sym("server"))?)?;
    Some(if of.contains('.') { format!("{of}-{what}") } else { format!("{}-{what}", name_from(f.name.span, sym(of))) })
}
