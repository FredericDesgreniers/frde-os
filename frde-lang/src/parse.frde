use crate::{
    unused::{calls_of_macros_in, could_have_items, in_what_was_already_parsed, names_in},
    ast::*,
    contract::{Contract, InOld},
    mac::tokens_text,
    lex::{is_keyword, Token, P, T},
    util::*,
};

pub struct Fail;
pub type R<T> = Result<T, Fail>;

#[derive(Clone, Copy, Debug)]
pub enum ParsedNode {
    Expr(L<Expr>),
    Ty(L<Ty>),
    Pat(L<Pat>),
    Block(L<Block>),
    Path(L<Path>),
    Stmt(Stmt),
    Item(L<Item>),
}
impl ParsedNode {
    pub fn token(self, span: Span) -> Token {
        self.token_with_what_was_written(span, &[])
    }
    pub fn token_with_what_was_written(self, span: Span, written: Ls<Token>) -> Token {
        let p = keep((self, written)) as *const (ParsedNode, Ls<Token>) as u64;
        Token { t: T::AlreadyParsed, sym: Sym(p as u32), expansion: (p >> 32) as u32, span }
    }
}
fn node(t: &Token) -> &'static ParsedNode {
    &given(t).0
}
pub fn given(t: &Token) -> &'static (ParsedNode, Ls<Token>) {
    // SAFETY: `ParsedNode::token_with_what_was_written` is the only one that makes these, out of something that is never freed.
    unsafe { &*((t.sym.0 as u64 | (t.expansion as u64) << 32) as *const (ParsedNode, Ls<Token>)) }
}

pub struct Config {
    pub flags: Vec<Sym>,
    pub values: Vec<(Sym, Sym)>,
}
static CONFIG: std::sync::OnceLock<Config> = std::sync::OnceLock::new();
pub fn configure(flags: &[&str], values: &[(&str, &str)]) {
    let _ = CONFIG.set(Config { flags: flags.iter().map(|f| sym(f)).collect(), values: values.iter().map(|(a, b)| (sym(a), sym(b))).collect() });
}
pub fn is_configured(flag: &str) -> bool {
    CONFIG.get().is_some_and(|c| c.flags.contains(&sym(flag)))
}
const ATTRIBUTES: [&str; 50] = [
    "allow", "automatically_derived", "beside", "cold", "count", "default", "default_allocator", "default_panic", "deny", "deprecated", "derive", "doc", "expect", "export_name", "forbid", "global_allocator", "ignore",
    "inline", "js", "json", "key", "lang", "link", "link_name", "link_section", "macro_export", "macro_use", "may_dangle", "must_use", "no_mangle", "no_std", "non_exhaustive", "panic_handler", "path", "repr", "rustfmt",
    "server", "should_panic", "skip", "target_feature", "test", "track_caller", "used", "warn", "bench", "clippy", "proc_macro",
    "shared", "change", "effect",
];
// WHY: what a page is made of runs long after the function that made it, so a variable stays as long as someone can reach it.
pub fn is_for_a_page() -> bool {
    is_for_scripts() || is_configured("page")
}
pub fn is_for_scripts() -> bool {
    CONFIG.get().is_some_and(|c| c.values.contains(&(sym("target_arch"), sym("js"))))
}
thread_local! {
    static FEATURES_OF_THE_CRATE_BEING_READ: std::cell::Cell<&'static [Sym]> = const { std::cell::Cell::new(&[]) };
}
pub fn with_features(all: &'static [Sym]) {
    FEATURES_OF_THE_CRATE_BEING_READ.set(all);
}

pub struct Parser<'t> {
    toks: &'t [Token],
    at: usize,
    blocks_of_this_body: Vec<(L<Block>, IndexOfTheBlockAround)>,
    names_in_calls_of_macros: Vec<crate::unused::NameInAMacro>,
    indexes_of_the_blocks_around: Vec<usize>,
    pub rust: bool,
    brace_after_a_path_is_a_block: bool,
    in_an_impl: bool,
    is_a_file_as_written: bool,
    pub(crate) tags_so_far: u32,
    bodies_can_wait: bool,
}

const TIGHTER_THAN_AND: u8 = 3;
const END: Token = Token { t: T::Eof, sym: Sym(0), expansion: 0, span: Span(0) };

pub fn keep_toks(toks: &[Token]) -> Ls<Token> {
    keep_all(toks.to_vec())
}

impl Body {
    pub fn expr(&self) -> R<L<Expr>> {
        match self.words {
            ParsedOrNot::Parsed(e) => Ok(e),
            ParsedOrNot::BlockForWhoeverNeedsIt { toks, rust, features_of_its_crate } => {
                let mut p = Parser::new(toks, rust);
                let of_the_one_being_read = FEATURES_OF_THE_CRATE_BEING_READ.replace(features_of_its_crate);
                let b = p.block();
                with_features(of_the_one_being_read);
                let b = b?;
                assert!(p.blocks_of_this_body.iter().all(|b| b.0.items.is_empty()), "nobody knows what is declared here");
                Ok(keep(Expr { kind: ExprKind::Block(b, None), span: toks[0].span }))
            }
        }
    }
}

impl<'t> Parser<'t> {
    pub fn whose_bodies_can_wait(self) -> Parser<'t> {
        Parser { bodies_can_wait: true, ..self }
    }
    pub fn new(toks: &'t [Token], rust: bool) -> Parser<'t> {
        Parser { toks, at: 0, blocks_of_this_body: vec![], names_in_calls_of_macros: vec![], indexes_of_the_blocks_around: vec![], rust, brace_after_a_path_is_a_block: false, in_an_impl: false, is_a_file_as_written: false, tags_so_far: 0, bodies_can_wait: false }
    }
    pub fn in_an_impl(toks: &'t [Token], rust: bool) -> Parser<'t> {
        Parser { in_an_impl: true, ..Parser::new(toks, rust) }
    }
    pub fn tok(&self) -> Token {
        self.toks.get(self.at).copied().unwrap_or(Token { span: self.span(), ..END })
    }
    pub fn ahead(&self, n: usize) -> Token {
        self.toks.get(self.at + n).copied().unwrap_or(END)
    }
    pub fn span(&self) -> Span {
        self.toks.get(self.at).or(self.toks.last()).map_or(Span(0), |t| t.span)
    }
    pub fn done(&self) -> bool {
        self.tok().t == T::Eof
    }
    pub fn place(&self) -> usize {
        self.at
    }
    pub fn bump(&mut self) -> Token {
        let t = self.tok();
        self.at += 1;
        t
    }
    pub fn is(&self, p: P) -> bool {
        self.tok().t == T::P(p)
    }
    pub fn is_ahead(&self, n: usize, p: P) -> bool {
        self.ahead(n).t == T::P(p)
    }
    pub fn is_kw(&self, k: Sym) -> bool {
        let t = self.tok();
        t.t == T::Ident && t.sym == k
    }
    fn is_kw_ahead(&self, n: usize, k: Sym) -> bool {
        let t = self.ahead(n);
        t.t == T::Ident && t.sym == k
    }
    pub fn eat(&mut self, p: P) -> bool {
        let yes = self.is(p);
        self.at += yes as usize;
        yes
    }
    pub fn eat_kw(&mut self, k: Sym) -> bool {
        let yes = self.is_kw(k);
        self.at += yes as usize;
        yes
    }
    pub fn fail<X>(&self, what: &str) -> R<X> {
        let t = self.tok();
        let found = match t.t {
            T::P(p) => format!("`{}`", p.text()),
            T::Eof => "the end".into(),
            T::AlreadyParsed => "something that a macro was given".into(),
            _ => format!("`{}`", t.sym),
        };
        error(self.span(), format!("expected {what}, but found {found}"));
        Err(Fail)
    }
    pub fn expect(&mut self, p: P) -> R<()> {
        if self.eat(p) { Ok(()) } else { self.fail(&format!("`{}`", p.text())) }
    }
    fn eat_first_character_of(&mut self, first: P, whole: P, rest: P) -> bool {
        if self.is(first) {
            self.at += 1;
            return true;
        }
        if !self.is(whole) {
            return false;
        }
        let mut same_places = self.toks.to_vec();
        same_places[self.at].t = T::P(rest);
        same_places[self.at].span.0 += 1;
        self.toks = keep_all(same_places);
        true
    }
    fn close(&mut self) -> R<()> {
        if self.eat_first_character_of(P::Gt, P::Ge, P::Eq) { Ok(()) } else { self.expect(P::Gt) }
    }
    pub fn name(&mut self) -> R<Name> {
        let t = self.tok();
        if t.t == T::Ident && (!is_keyword(t.sym)) {
            self.at += 1;
            return Ok(Name { sym: t.sym, expansion: t.expansion, span: t.span });
        }
        self.fail("a name")
    }
    fn comma_until<X>(&mut self, end: P, mut one: impl FnMut(&mut Self) -> R<X>) -> R<Vec<X>> {
        let mut out = vec![];
        while !self.eat(end) {
            out.push(one(self)?);
            if !self.eat(P::Comma) {
                self.expect(end)?;
                break;
            }
        }
        Ok(out)
    }

    pub fn inside_brackets(&mut self) -> R<&'t [Token]> {
        let from = self.at + 1;
        self.skip_tree()?;
        Ok(&self.toks[from..self.at - 1])
    }
    pub fn skip_tree(&mut self) -> R<()> {
        let mut depth = 0;
        loop {
            match self.tok().t {
                T::P(P::LParen | P::LBrack | P::LBrace) => depth += 1,
                T::P(P::RParen | P::RBrack | P::RBrace) => depth -= 1,
                T::Eof => return self.fail("a closing bracket"),
                _ => {}
            }
            self.at += 1;
            if depth <= 0 {
                return Ok(());
            }
        }
    }
    pub fn since(&self, from: usize) -> &'t [Token] {
        &self.toks[from..self.at]
    }

    fn attrs_and_whether_cfg_keeps_it(&mut self) -> R<(Attrs, bool)> {
        let (mut out, mut there) = (vec![], true);
        while self.is(P::Pound) {
            self.at += 1;
            self.eat(P::Not);
            if !self.is(P::LBrack) {
                return self.fail("`[`");
            }
            let inside = self.inside_brackets()?;
            self.attr(inside, &mut out, &mut there)?;
        }
        let out = keep_all(out);
        if let Some(a) = attr(out, sym("server")) {
            if !a.toks.is_empty() && crate::shared::part_it_is(&a).is_none() {
                error(self.span(), "`#[server]` is given nothing");
            }
            self.what_runs_on_a_server_is_written_right();
        }
        Ok((out, there))
    }
    // WHY: whatever isn't replaced by a call to the server is in the browser's script, with all that the server knows.
    fn what_runs_on_a_server_is_written_right(&self) {
        if self.tok().t == T::AlreadyParsed {
            return error(self.span(), "`#[server]` has to be right at the function, where nothing is put in by a macro");
        }
        let mut p = Parser { at: self.at, ..Parser::new(self.toks, self.rust) };
        let is_async = p.visibility().is_ok() && p.tok().sym.str() == "async" && p.is_kw_ahead(1, kw::fn_);
        while !is_async && p.tok().t == T::Ident && is_keyword(p.tok().sym) && p.tok().sym != kw::fn_ || p.tok().t == T::Str {
            p.at += 1;
        }
        if self.in_an_impl {
            error(self.span(), "a `#[server]` has to be a function of its own, outside of an `impl`");
        } else if !is_async {
            error(self.span(), if p.tok().sym == kw::fn_ { "a `#[server]` has to be `async`, because whoever calls it waits for another computer" } else { "only a function can be `#[server]`" });
        }
    }
    fn attr(&self, toks: &[Token], out: &mut Vec<Attr>, there: &mut bool) -> R<()> {
        let mut p = Parser::new(toks, self.rust);
        let mut name = p.bump().sym;
        while p.eat(P::PathSep) {
            name = p.bump().sym;
        }
        let rest = if p.is(P::LParen) {
            p.inside_brackets()?
        } else {
            p.eat(P::Eq);
            &toks[p.at.min(toks.len())..]
        };
        if name == kw::cfg {
            *there &= Parser::new(rest, self.rust).condition()?;
        } else if name == kw::unsafe_ {
            self.attr(rest, out, there)?;
        } else if name == kw::cfg_attr {
            let mut p = Parser::new(rest, self.rust);
            let is_so = p.condition()?;
            if rest[p.at..].iter().any(|t| t.t == T::Ident && t.sym.str() == "server") {
                error(rest[0].span, "`#[server]` can't depend on anything, because the browser's side would get the function itself");
            }
            while is_so && p.eat(P::Comma) && p.at < rest.len() {
                let from = p.at;
                while p.at < rest.len() && !p.is(P::Comma) {
                    p.skip_tree()?;
                }
                self.attr(&rest[from..p.at], out, there)?;
            }
        } else {
            // WHY: with one wrong letter in `#[server]`, the browser would get what only a server may know.
            if is_for_scripts() && !ATTRIBUTES.contains(&name.str()) {
                error(toks[0].span, format!("nobody knows what `#[{name}]` means here"));
            }
            out.push(Attr { name, toks: keep_toks(rest) });
        }
        Ok(())
    }
    pub fn condition(&mut self) -> R<bool> {
        let c = CONFIG.get().unwrap();
        let t = self.bump();
        if self.is(P::LParen) {
            self.at += 1;
            let all = self.comma_until(P::RParen, |p| p.condition())?;
            return match t.sym.str() {
                "all" => Ok(all.iter().all(|c| *c)),
                "any" => Ok(all.iter().any(|c| *c)),
                "not" => Ok(!all.iter().any(|c| *c)),
                _ => self.fail("`all`, `any` or `not`"),
            };
        }
        if self.eat(P::Eq) {
            let v = self.bump().sym;
            if t.sym.str() == "feature" {
                return Ok(FEATURES_OF_THE_CRATE_BEING_READ.get().contains(&v));
            }
            return Ok(c.values.contains(&(t.sym, v)));
        }
        let is_test_in_the_crate_that_is_tested = t.sym.str() == "test" && FEATURES_OF_THE_CRATE_BEING_READ.get().contains(&t.sym);
        Ok(c.flags.contains(&t.sym) || t.sym == kw::true_ || is_test_in_the_crate_that_is_tested)
    }

    pub fn file(&mut self) -> R<(Attrs, Vec<Item>)> {
        self.is_a_file_as_written = true;
        let mut head = vec![];
        let mut keeps_itself = true;
        while self.is(P::Pound) && self.is_ahead(1, P::Not) {
            self.at += 2;
            let g = self.inside_brackets()?;
            self.attr(g, &mut head, &mut keeps_itself)?;
        }
        let items = self.items()?;
        if !self.done() {
            return self.fail("an item");
        }
        Ok((keep_all(head), if keeps_itself { items } else { vec![] }))
    }
    pub fn items(&mut self) -> R<Vec<Item>> {
        let mut out = vec![];
        while !self.done() && !self.is(P::RBrace) {
            if self.eat(P::Semi) {
                continue;
            }
            let from = self.at;
            let (attrs, there) = self.attrs_and_whether_cfg_keeps_it()?;
            match self.item_with_its_tokens_for_json(from, attrs)? {
                Some(i) if there => match crate::shared::is_one_of_two_halves(i.attrs) {
                    Some(a) => out.extend(crate::shared::both_halves(i, a, self.rust)?),
                    None => out.push(i),
                },
                Some(_) => {}
                None => return self.fail("an item"),
            }
        }
        Ok(out)
    }
    fn visibility(&mut self) -> R<Visibility> {
        if !self.eat_kw(kw::pub_) {
            return Ok(Visibility::InThisModule);
        }
        let by = |p: &Self, k| p.is(P::LParen) && p.is_kw_ahead(1, k);
        let visibility = if by(self, kw::super_) { Visibility::InTheModuleAbove } else if by(self, kw::self_) { Visibility::InThisModule } else if by(self, kw::crate_) || by(self, kw::in_) { Visibility::InTheCrate } else { Visibility::All };
        if self.is(P::LParen) && (self.is_kw_ahead(1, kw::crate_) || self.is_kw_ahead(1, kw::super_) || self.is_kw_ahead(1, kw::self_) || self.is_kw_ahead(1, kw::in_)) {
            self.inside_brackets()?;
        }
        Ok(visibility)
    }
    fn abi_after_extern(&mut self) -> Sym {
        if self.tok().t == T::Str { self.bump().sym } else { kw::C }
    }
    fn item_with_its_tokens_for_json(&mut self, from: usize, attrs: Attrs) -> R<Option<Item>> {
        let mut i = self.item(attrs)?;
        if let Some(i) = i.as_mut().filter(|_| attrs.iter().any(|a| a.name == kw::derive && a.toks.iter().any(|t| matches!(t.sym.str(), "FromJson" | "ToJson")))) {
            let toks = self.since(from);
            if let Some(json) = (0..toks.len()).filter(|at| toks[*at].sym == kw::cfg_attr).find_map(|at| toks[at..].iter().take_while(|t| t.t != T::P(P::RBrack)).find(|t| t.t == T::Ident && t.sym.str() == "json")) {
                error(json.span, "`json` can't depend on anything. Write it by itself: without a derive, it says nothing");
            }
            let mut all = attrs.to_vec();
            all.push(Attr { name: kw::Item, toks: keep_toks(toks) });
            i.attrs = keep_all(all);
        }
        Ok(i)
    }
    fn item(&mut self, attrs: Attrs) -> R<Option<Item>> {
        if let T::AlreadyParsed = self.tok().t {
            if let ParsedNode::Item(i) = node(&self.tok()) {
                self.at += 1;
                return Ok(Some(**i));
            }
        }
        let start = self.span();
        let from = self.at;
        let visibility = self.visibility()?;
        let t = self.tok();
        let nothing = Name { sym: kw::Empty, expansion: 0, span: start };
        let item = |name, kind| Ok(Some(Item { attrs, visibility, name, kind }));
        if t.t != T::Ident {
            self.at = from;
            return Ok(None);
        }
        let mut words_before_fn = 0;
        loop {
            let t = self.ahead(words_before_fn);
            if t.t == T::Ident && (t.sym == kw::const_ || t.sym == kw::unsafe_ || t.sym == kw::extern_ || t.sym == kw::safe || t.sym == kw::prove) || words_before_fn > 0 && t.t == T::Str {
                words_before_fn += 1;
            } else {
                break;
            }
        }
        if self.tok().sym.str() == "async" && self.is_kw_ahead(1, kw::fn_) {
            self.at += 1;
            let f = self.function(attrs)?;
            return Ok(Some(Item { attrs, visibility, name: f.name, kind: ItemKind::Fn(crate::tag::async_fn(f)?) }));
        }
        if self.is_kw_ahead(words_before_fn, kw::fn_) {
            return self.function(attrs).map(|f| Some(Item { attrs, visibility, name: f.name, kind: ItemKind::Fn(f) }));
        }
        match t.sym {
            kw::mod_ => {
                self.at += 1;
                let name = self.name()?;
                if self.eat(P::Semi) {
                    return item(name, ItemKind::Mod { items_if_in_this_file: None });
                }
                self.expect(P::LBrace)?;
                let items = self.items()?;
                self.expect(P::RBrace)?;
                item(name, ItemKind::Mod { items_if_in_this_file: Some(keep_all(items)) })
            }
            kw::use_ => {
                self.at += 1;
                let tree = self.use_tree()?;
                self.expect(P::Semi)?;
                item(nothing, ItemKind::Use(keep(tree)))
            }
            kw::struct_ => {
                self.at += 1;
                self.structure(attrs, visibility, false)
            }
            kw::union_ if self.ahead(1).t == T::Ident => {
                self.at += 1;
                self.structure(attrs, visibility, true)
            }
            kw::enum_ => {
                self.at += 1;
                let name = self.name()?;
                let mut generics = self.generics()?;
                self.wheres(&mut generics)?;
                self.expect(P::LBrace)?;
                let mut variants = vec![];
                while !self.eat(P::RBrace) {
                    let (attrs, there) = self.attrs_and_whether_cfg_keeps_it()?;
                    let name = self.name()?;
                    let fields = self.fields()?;
                    let value = if self.eat(P::Eq) { Some(self.number_that_is_only_read(|p| p.body(|p| p.expr()))?) } else { None };
                    if there {
                        variants.push(Variant { attrs, name, fields, value });
                    }
                    if !self.eat(P::Comma) {
                        self.expect(P::RBrace)?;
                        break;
                    }
                }
                item(name, ItemKind::Enum(keep(Enum { generics, variants: keep_all(variants) })))
            }
            kw::trait_ => {
                self.at += 1;
                self.traits(attrs, visibility)
            }
            kw::unsafe_ if self.is_kw_ahead(1, kw::trait_) => {
                self.at += 2;
                self.traits(attrs, visibility)
            }
            kw::unsafe_ if self.is_kw_ahead(1, kw::extern_) => {
                self.at += 1;
                self.item(attrs)
            }
            kw::unsafe_ if self.is_kw_ahead(1, kw::impl_) => {
                self.at += 1;
                self.item(attrs)
            }
            kw::impl_ => {
                let is_unsafe = self.at > 0 && self.toks[self.at - 1].t == T::Ident && self.toks[self.at - 1].sym == kw::unsafe_;
                self.at += 1;
                let mut generics = if self.is(P::Lt) { self.generics()? } else { Generics::default() };
                self.eat_kw(kw::const_);
                let negative = self.eat(P::Not);
                let first = self.ty()?;
                let (of, ty) = if self.eat_kw(kw::for_) {
                    let TyKind::Path(p) = first.kind else {
                        error(first.span, "expected a trait before `for`");
                        return Err(Fail);
                    };
                    (Some(p), self.ty()?)
                } else {
                    (None, first)
                };
                self.wheres(&mut generics)?;
                let was = std::mem::replace(&mut self.in_an_impl, true);
                let items = self.members();
                self.in_an_impl = was;
                let items = items?;
                item(nothing, ItemKind::Impl(keep(Impl { generics, of, negative, is_unsafe, ty, items })))
            }
            kw::const_ | kw::static_ => {
                self.at += 1;
                let mutable = self.eat_kw(kw::mut_);
                let name = if self.is_kw(kw::Under) {
                    self.bump();
                    nothing
                } else {
                    self.name()?
                };
                let ty = if self.eat(P::Colon) { self.ty()? } else { return self.fail("`:` and a type") };
                let value = if self.eat(P::Eq) { Some(self.body(|p| p.expr())?) } else { None };
                self.expect(P::Semi)?;
                let c = keep(Const { ty, value, mutable });
                item(name, if t.sym == kw::const_ { ItemKind::Const(c) } else { ItemKind::Static(c) })
            }
            kw::type_ => {
                self.at += 1;
                let name = self.name()?;
                let mut generics = self.generics()?;
                let (bounds, outlived) = if self.eat(P::Colon) { self.bounds_and_outlived()? } else { Default::default() };
                self.wheres(&mut generics)?;
                let ty = if self.eat(P::Eq) { Some(self.ty()?) } else { None };
                self.wheres(&mut generics)?;
                self.expect(P::Semi)?;
                item(name, ItemKind::Alias(keep(Alias { generics, bounds, outlived, ty })))
            }
            kw::extern_ if self.is_kw_ahead(1, kw::crate_) => {
                self.at += 2;
                let krate = self.name()?;
                let name = if self.eat_kw(kw::as_) { self.name()? } else { krate };
                self.expect(P::Semi)?;
                item(name, ItemKind::ExternCrate(krate.sym))
            }
            kw::extern_ => {
                self.at += 1;
                let abi = self.abi_after_extern();
                self.expect(P::LBrace)?;
                let mut items = self.items()?;
                self.expect(P::RBrace)?;
                for i in &mut items {
                    if let ItemKind::Fn(f) = i.kind {
                        i.kind = ItemKind::Fn(keep(Fn { abi: Some(abi), ..*f }));
                    }
                }
                item(nothing, ItemKind::Extern(keep_all(items)))
            }
            kw::macro_rules if self.is_ahead(1, P::Not) => {
                self.at += 2;
                let name = self.name()?;
                let braces = self.is(P::LBrace);
                let rules = self.inside_brackets()?;
                if !braces {
                    self.expect(P::Semi)?;
                }
                item(name, ItemKind::MacroRules(keep_toks(rules)))
            }
            _ => {
                if !is_keyword(t.sym) || t.sym == kw::crate_ {
                    let path = self.path(false)?;
                    if self.eat(P::Not) {
                        let braces = self.is(P::LBrace);
                        let toks = self.inside_brackets()?;
                        if !braces {
                            self.expect(P::Semi)?;
                        }
                        return item(nothing, ItemKind::MacroCall(path, keep_toks(toks)));
                    }
                }
                self.at = from;
                Ok(None)
            }
        }
    }
    fn traits(&mut self, attrs: Attrs, visibility: Visibility) -> R<Option<Item>> {
        let is_unsafe = self.at > 1 && self.toks[self.at - 2].t == T::Ident && self.toks[self.at - 2].sym == kw::unsafe_;
        let name = self.name()?;
        let mut generics = self.generics()?;
        let (supers, outlived) = if self.eat(P::Colon) { self.bounds_and_outlived()? } else { Default::default() };
        self.wheres(&mut generics)?;
        let items = self.members()?;
        Ok(Some(Item { attrs, visibility, name, kind: ItemKind::Trait(keep(Trait { is_unsafe, generics, supers, outlived, items })) }))
    }
    fn members(&mut self) -> R<Ls<Item>> {
        self.expect(P::LBrace)?;
        let items = self.items()?;
        self.expect(P::RBrace)?;
        Ok(keep_all(items))
    }
    fn structure(&mut self, attrs: Attrs, visibility: Visibility, is_union: bool) -> R<Option<Item>> {
        let name = self.name()?;
        let mut generics = self.generics()?;
        self.wheres(&mut generics)?;
        let fields = self.fields()?;
        self.wheres(&mut generics)?;
        if !matches!(fields, Fields::Named(_)) {
            self.expect(P::Semi)?;
        }
        Ok(Some(Item { attrs, visibility, name, kind: ItemKind::Struct(keep(Struct { generics, fields, is_union })) }))
    }
    fn fields(&mut self) -> R<Fields> {
        let named = self.is(P::LBrace);
        if !named && !self.is(P::LParen) {
            return Ok(Fields::Unit);
        }
        self.at += 1;
        let mut out = vec![];
        let end = if named { P::RBrace } else { P::RParen };
        while !self.eat(end) {
            let (attrs, there) = self.attrs_and_whether_cfg_keeps_it()?;
            let visibility = self.visibility()?;
            let name = if named {
                let n = self.name()?;
                self.expect(P::Colon)?;
                n
            } else {
                Name { sym: unnamed_field(out.len()), expansion: 0, span: self.span() }
            };
            let ty = self.ty()?;
            if there {
                out.push(Field { attrs, visibility, name, ty });
            }
            if !self.eat(P::Comma) {
                self.expect(end)?;
                break;
            }
        }
        let out = keep_all(out);
        Ok(if named { Fields::Named(out) } else { Fields::Tuple(out) })
    }
    fn function(&mut self, attrs: Attrs) -> R<L<Fn>> {
        let (mut is_unsafe, mut abi, mut must_never_fail) = (false, None, false);
        loop {
            match self.bump().sym {
                kw::prove => must_never_fail = true,
                kw::unsafe_ => is_unsafe = true,
                kw::extern_ => abi = Some(self.abi_after_extern()),
                kw::fn_ => break,
                _ => {}
            }
        }
        let name = self.name()?;
        let mut generics = self.generics()?;
        self.expect(P::LParen)?;
        let mut params: Vec<Param> = vec![];
        let mut first_param_is_self = false;
        while !self.eat(P::RParen) {
            let (_, there) = self.attrs_and_whether_cfg_keeps_it()?;
            let p = if params.is_empty() { self.self_param()? } else { None };
            first_param_is_self |= p.is_some();
            let p = match p {
                Some(p) => p,
                None => {
                    let pat = keep(self.pat_without_or()?);
                    self.expect(P::Colon)?;
                    Param { pat, ty: self.ty()? }
                }
            };
            if there {
                params.push(p);
            }
            if !self.eat(P::Comma) {
                self.expect(P::RParen)?;
                break;
            }
        }
        let ret = if self.eat(P::Arrow) { Some(self.ty()?) } else { None };
        self.wheres(&mut generics)?;
        let contract = self.contract()?;
        let body = if self.eat(P::Semi) {
            None
        } else {
            let (from, mut to, first) = (self.span(), Span(0), self.at);
            let nobody_has_to_see_it_now = self.bodies_can_wait && contract.asks.is_empty() && contract.promises.is_empty();
            let b = match nobody_has_to_see_it_now.then(|| self.body_for_later()).flatten() {
                Some(b) => {
                    to = self.toks[self.at - 1].span;
                    b
                }
                None => self.body(|p| {
                    let b = p.block()?;
                    to = p.toks[p.at - 1].span;
                    Ok(Expr { kind: ExprKind::Block(b, None), span: from })
                })?,
            };
            let has_items = b.blocks.iter().any(|b| !b.0.items.is_empty());
            assert!(!has_items || could_have_items(self.since(first)), "an unused function with this in it would wait to be parsed, and nobody would hear of what it declares");
            if self.is_a_file_as_written {
                crate::pieces::body(from, to, b);
            }
            Some(b)
        };
        let f = Fn { attrs, name, generics, params: keep_all(params), first_param_is_self, ret, body, is_unsafe, abi, made_for_its_contract: &[], role: Role::Plain, must_never_fail };
        Ok(keep(if contract.asks.is_empty() && contract.promises.is_empty() { f } else { contract.outside_with_the_two_inside(f, self.in_an_impl, self.rust)? }))
    }
    fn contract(&mut self) -> R<Contract> {
        let mut c = Contract::default();
        loop {
            if self.eat_kw(kw::requires) {
                c.asks.extend(self.conditions_split_at_and()?);
            } else if self.eat_kw(kw::ensures) {
                let mut name = None;
                if self.eat(P::Or) {
                    name = Some(&*keep(self.pat_without_or()?));
                    self.expect(P::Or)?;
                }
                let from = self.at;
                self.conditions_split_at_and()?;
                let toks = self.since(from);
                let mut called = None;
                if let Some(Pat { kind: PatKind::Bind { by_ref: None, name: n, sub: None, .. }, .. }) = name {
                    (called, name) = (Some(*n), None);
                }
                let inner = crate::contract::with_names_instead_of_old_and_the_result(toks, called, &mut c.old);
                for InOld { toks, .. } in &c.old[c.read..] {
                    let mut p = Parser::new(toks, self.rust);
                    c.before.push((keep(p.expr()?), tokens_text(toks)));
                    if p.tok().t != T::Eof {
                        return p.fail("the end of `old`");
                    }
                }
                c.read = c.old.len();
                let mut p = Parser::new(&inner, self.rust);
                let all = p.conditions_split_at_and()?;
                let joined_if_the_result_is_taken_apart = if name.is_none() {
                    all
                } else {
                    let text = tokens_text(toks);
                    all.into_iter().reduce(|(a, _), (b, t)| (&*keep(Expr { kind: ExprKind::And(a, b), span: a.span }), t)).into_iter().map(|a| (a.0, text.clone())).collect()
                };
                c.promises.extend(joined_if_the_result_is_taken_apart.into_iter().map(|w| (name, w)));
            } else {
                return Ok(c);
            }
        }
    }
    fn conditions_split_at_and(&mut self) -> R<Vec<(L<Expr>, String)>> {
        let mut out = vec![];
        loop {
            let from = self.at;
            let e = self.cond()?;
            let text = tokens_text(self.since(from));
            let mut todo = vec![e];
            while let Some(e) = todo.pop() {
                match e.kind {
                    ExprKind::And(a, b) if !has_let(a) && !has_let(b) => todo.extend([*b, *a]),
                    _ => out.push((&*keep(e), text.clone())),
                }
            }
            if !self.eat(P::Comma) || self.is(P::LBrace) || self.is(P::Semi) || self.is_kw(kw::requires) || self.is_kw(kw::ensures) {
                return Ok(out);
            }
        }
    }
    fn checks_of_each_round(&mut self) -> R<Vec<Stmt>> {
        let span = self.span();
        if !self.eat_kw(kw::invariant) {
            return Ok(vec![]);
        }
        crate::contract::stop_unless(&self.conditions_split_at_and()?, "this loop needs", span, self.rust)
    }
    fn self_param(&mut self) -> R<Option<Param>> {
        let from = self.at;
        let span = self.span();
        let mut reference = None;
        if self.eat(P::And) {
            let life = if self.eat_kw(kw::static_) { Some(kw::static_life) } else { self.lifetime() };
            reference = Some((self.eat_kw(kw::mut_), life));
        }
        let mutable = reference.is_none() && self.eat_kw(kw::mut_);
        if !self.is_kw(kw::self_) {
            self.at = from;
            return Ok(None);
        }
        let t = self.bump();
        let name = Name { sym: kw::self_, expansion: 0, span: t.span };
        let me = keep(Ty { kind: TyKind::OfSelfWithoutAType, span });
        let ty = match reference {
            Some((m, life)) => keep(Ty { kind: TyKind::Ref(m, life, me), span }),
            None if self.eat(P::Colon) => self.ty()?,
            None => me,
        };
        Ok(Some(Param { pat: keep(Pat { kind: PatKind::Bind { by_ref: None, mutable, name, sub: None }, span }), ty }))
    }
    pub fn body(&mut self, f: impl FnOnce(&mut Self) -> R<Expr>) -> R<L<Body>> {
        let outer = (std::mem::take(&mut self.blocks_of_this_body), std::mem::take(&mut self.indexes_of_the_blocks_around));
        let called_around_it = std::mem::take(&mut self.names_in_calls_of_macros);
        let brace_after_a_path_is_a_block = std::mem::replace(&mut self.brace_after_a_path_is_a_block, false);
        let in_an_impl = std::mem::replace(&mut self.in_an_impl, false);
        let (toks, from) = (self.toks, self.at);
        let expr = f(self);
        self.names_in_calls_of_macros.extend(in_what_was_already_parsed(&toks[from..self.at]));
        self.in_an_impl = in_an_impl;
        self.brace_after_a_path_is_a_block = brace_after_a_path_is_a_block;
        let blocks = std::mem::replace(&mut self.blocks_of_this_body, outer.0);
        self.indexes_of_the_blocks_around = outer.1;
        let called = std::mem::replace(&mut self.names_in_calls_of_macros, called_around_it);
        self.names_in_calls_of_macros.extend(&called);
        Ok(keep(Body { words: ParsedOrNot::Parsed(keep(expr?)), blocks: keep_all(blocks), names_in_calls_of_macros: keep_all(called) }))
    }
    fn body_for_later(&mut self) -> Option<L<Body>> {
        let from = self.at;
        let whole = self.is(P::LBrace) && self.skip_tree().is_ok();
        let toks = self.since(from);
        let called = calls_of_macros_in(toks);
        if !whole || could_have_items(toks) {
            self.at = from;
            return None;
        }
        self.names_in_calls_of_macros.extend(&called);
        Some(keep(Body { words: ParsedOrNot::BlockForWhoeverNeedsIt { toks: keep_toks(toks), rust: self.rust, features_of_its_crate: FEATURES_OF_THE_CRATE_BEING_READ.get() }, blocks: &[], names_in_calls_of_macros: keep_all(called) }))
    }
    fn use_tree(&mut self) -> R<UseTree> {
        let mut path = vec![];
        if self.eat(P::PathSep) {
            let first_is_a_crate = Name { sym: kw::Empty, expansion: 0, span: self.span() };
            path.push(first_is_a_crate);
        }
        loop {
            if self.eat(P::Star) {
                return Ok(UseTree { path: keep_all(path), kind: UseKind::All });
            }
            if self.eat(P::LBrace) {
                let all = self.comma_until(P::RBrace, |p| p.use_tree())?;
                return Ok(UseTree { path: keep_all(path), kind: UseKind::Several(keep_all(all)) });
            }
            let t = self.bump();
            if t.t != T::Ident {
                self.at -= 1;
                return self.fail("a name");
            }
            path.push(Name { sym: t.sym, expansion: t.expansion, span: t.span });
            if !self.eat(P::PathSep) {
                break;
            }
        }
        let last = *path.last().unwrap();
        let mut name = last;
        if last.sym == kw::self_ && path.len() > 1 {
            path.pop();
            name = *path.last().unwrap();
        }
        if self.eat_kw(kw::as_) {
            let t = self.bump();
            name = Name { sym: t.sym, expansion: t.expansion, span: t.span };
        }
        Ok(UseTree { path: keep_all(path), kind: UseKind::As(name) })
    }

    fn lifetime(&mut self) -> Option<Sym> {
        let t = self.tok();
        (t.t == T::Life).then(|| {
            self.at += 1;
            t.sym
        })
    }
    fn all_that_it_outlives(&mut self, what: Outliver, out: &mut Vec<(Outliver, Sym)>) {
        while let Some(l) = self.lifetime() {
            out.push((what, l));
            self.eat(P::Plus);
        }
    }
    fn generics(&mut self) -> R<Generics> {
        let (mut params, mut lives, mut outlives) = (vec![], vec![], vec![]);
        if self.eat(P::Lt) {
            while !self.is(P::Gt) {
                if let Some(l) = self.lifetime() {
                    lives.push(l);
                    if self.eat(P::Colon) {
                        self.all_that_it_outlives(Outliver::Life(l), &mut outlives);
                    }
                } else if self.eat_kw(kw::const_) {
                    let name = self.name()?;
                    self.expect(P::Colon)?;
                    let ty = self.ty()?;
                    let default = if self.eat(P::Eq) { Some(self.garg()?) } else { None };
                    params.push(GParam { name, type_if_const: Some(ty), bounds: &[], default });
                } else {
                    let name = self.name()?;
                    let (bounds, outlived) = if self.eat(P::Colon) { self.bounds_and_outlived()? } else { Default::default() };
                    if !outlived.is_empty() {
                        let path = keep(Path { segs: keep_all(vec![Seg { name, args: None }]), of: None, global: false, span: name.span });
                        let me = keep(Ty { kind: TyKind::Path(path), span: name.span });
                        outlives.extend(outlived.iter().map(|l| (Outliver::Ty(me), *l)));
                    }
                    let default = if self.eat(P::Eq) { Some(self.garg()?) } else { None };
                    params.push(GParam { name, type_if_const: None, bounds, default });
                }
                if !self.eat(P::Comma) {
                    break;
                }
            }
            self.close()?;
        }
        Ok(Generics { params: keep_all(params), wheres: &[], lives: keep_all(lives), outlives: keep_all(outlives) })
    }
    fn wheres(&mut self, g: &mut Generics) -> R<()> {
        if !self.eat_kw(kw::where_) {
            return Ok(());
        }
        let mut out = g.wheres.to_vec();
        let mut outlives = g.outlives.to_vec();
        while !self.is(P::LBrace) && !self.is(P::Semi) && !self.is(P::Eq) && !self.done() {
            if let Some(l) = self.lifetime() {
                self.expect(P::Colon)?;
                self.all_that_it_outlives(Outliver::Life(l), &mut outlives);
            } else {
                let for_any = self.for_lifetimes()?;
                let ty = self.ty()?;
                self.expect(P::Colon)?;
                let (bounds, outlived) = self.bounds_and_outlived()?;
                outlives.extend(outlived.iter().map(|l| (Outliver::Ty(ty), *l)));
                out.push(Where { for_any, ty, bounds });
            }
            if !self.eat(P::Comma) {
                break;
            }
        }
        g.wheres = keep_all(out);
        g.outlives = keep_all(outlives);
        Ok(())
    }
    fn for_lifetimes(&mut self) -> R<Ls<Sym>> {
        if self.is_kw(kw::for_) && self.is_ahead(1, P::Lt) {
            self.at += 1;
            return Ok(self.generics()?.lives);
        }
        Ok(&[])
    }
    fn bounds_and_outlived(&mut self) -> R<(Ls<Bound>, Ls<Sym>)> {
        let (mut out, mut outlived) = (vec![], vec![]);
        loop {
            if let Some(l) = self.lifetime() {
                outlived.push(l);
            } else {
                let paren = self.eat(P::LParen);
                let has_question_mark = self.eat(P::Question);
                let for_any = self.for_lifetimes()?;
                if !(self.tok().t == T::Ident && (!is_keyword(self.tok().sym) || matches!(self.tok().sym, kw::crate_ | kw::self_ | kw::super_)) || self.is(P::PathSep) || matches!(self.tok().t, T::AlreadyParsed)) {
                    break;
                }
                out.push(Bound { path: self.path(false)?, has_question_mark, for_any });
                if paren {
                    self.expect(P::RParen)?;
                }
            }
            if !self.eat(P::Plus) {
                break;
            }
        }
        Ok((keep_all(out), keep_all(outlived)))
    }
    fn number_that_is_only_read<X>(&mut self, f: impl FnOnce(&mut Self) -> R<X>) -> R<X> {
        let (toks, from) = (self.toks, self.at);
        let n = f(self)?;
        crate::unused::a_number_that_is_only_read(&toks[from..self.at]);
        Ok(n)
    }
    fn number_in_a_type(&mut self, f: impl FnOnce(&mut Self) -> R<Expr>) -> R<L<Expr>> {
        self.number_that_is_only_read(|p| p.body(f))?.expr()
    }
    fn garg(&mut self) -> R<GArg> {
        let t = self.tok();
        let literal = matches!(t.t, T::Int | T::Char | T::Byte) || t.t == T::Ident && matches!(t.sym, kw::true_ | kw::false_) || self.is(P::Minus);
        if self.is(P::LBrace) {
            return Ok(GArg::Const(self.number_in_a_type(|p| {
                let span = p.span();
                Ok(Expr { kind: ExprKind::Block(p.block()?, None), span })
            })?));
        }
        if literal {
            return Ok(GArg::Const(self.number_in_a_type(|p| p.unary())?));
        }
        if t.t == T::AlreadyParsed {
            if let ParsedNode::Expr(e) = node(&t) {
                self.number_that_is_only_read(|p| Ok(p.bump()))?;
                return Ok(GArg::Const(e));
            }
        }
        Ok(GArg::Ty(self.ty()?))
    }
    fn gargs_after_the_bracket(&mut self) -> R<L<GArgs>> {
        let (mut lives, mut args, mut binds) = (vec![], vec![], vec![]);
        while !matches!(self.tok().t, T::P(P::Gt | P::Ge)) {
            if let Some(l) = self.lifetime() {
                lives.push(l);
            } else if self.tok().t == T::Ident && (self.is_ahead(1, P::Eq) || self.is_ahead(1, P::Colon)) {
                let name = self.name()?;
                let bind = if self.eat(P::Eq) { Bind::Is(self.ty()?) } else { self.bump(); Bind::Bounds(self.bounds_and_outlived()?.0) };
                binds.push((name, bind));
            } else {
                args.push(self.garg()?);
            }
            if !self.eat(P::Comma) {
                break;
            }
        }
        self.close()?;
        Ok(keep(GArgs { lives: keep_all(lives), args: keep_all(args), binds: keep_all(binds) }))
    }
    pub fn path(&mut self, arguments_need_colons: bool) -> R<L<Path>> {
        let span = self.span();
        if let T::AlreadyParsed = self.tok().t {
            let of = match node(&self.tok()) {
                ParsedNode::Path(p) => {
                    self.at += 1;
                    if !self.is(P::PathSep) {
                        return Ok(p);
                    }
                    let mut segs = p.segs.to_vec();
                    while self.eat(P::PathSep) {
                        segs.push(self.seg(arguments_need_colons)?);
                    }
                    return Ok(keep(Path { segs: keep_all(segs), ..**p }));
                }
                ParsedNode::Ty(Ty { kind: TyKind::Path(p), .. }) => {
                    self.at += 1;
                    let mut segs = p.segs.to_vec();
                    while self.eat(P::PathSep) {
                        segs.push(self.seg(arguments_need_colons)?);
                    }
                    return Ok(keep(Path { segs: keep_all(segs), ..**p }));
                }
                ParsedNode::Ty(t) => t,
                _ => return self.fail("a path"),
            };
            self.at += 1;
            let mut segs = vec![];
            while self.eat(P::PathSep) {
                segs.push(self.seg(arguments_need_colons)?);
            }
            return Ok(keep(Path { segs: keep_all(segs), of: Some(TypeAsTrait { ty: of, segs_of_the_trait: 0 }), global: false, span }));
        }
        let (mut segs, mut of) = (vec![], None);
        let global = self.eat(P::PathSep);
        if self.is(P::Lt) || self.is(P::Shl) {
            self.eat_first_character_of(P::Lt, P::Shl, P::Lt);
            let ty = self.ty()?;
            if self.eat_kw(kw::as_) {
                segs = self.path(false)?.segs.to_vec();
            }
            of = Some(TypeAsTrait { ty, segs_of_the_trait: segs.len() });
            self.close()?;
            self.expect(P::PathSep)?;
        }
        loop {
            segs.push(self.seg(arguments_need_colons)?);
            if !(self.is(P::PathSep) && !self.is_ahead(1, P::LBrace) && !self.is_ahead(1, P::Star)) {
                break;
            }
            self.at += 1;
        }
        Ok(keep(Path { segs: keep_all(segs), of, global, span }))
    }
    fn seg(&mut self, arguments_need_colons: bool) -> R<Seg> {
        let t = self.tok();
        if t.t != T::Ident || is_keyword(t.sym) && !matches!(t.sym, kw::self_ | kw::Self_ | kw::super_ | kw::crate_) {
            return self.fail("a name");
        }
        self.at += 1;
        let name = Name { sym: t.sym, expansion: t.expansion, span: t.span };
        let mut args = None;
        if arguments_need_colons {
            if self.is(P::PathSep) && (self.is_ahead(1, P::Lt) || self.is_ahead(1, P::Shl)) {
                self.at += 1;
                self.eat_first_character_of(P::Lt, P::Shl, P::Lt);
                args = Some(self.gargs_after_the_bracket()?);
            }
        } else if self.is(P::Lt) || self.is(P::Shl) || self.is(P::PathSep) && (self.is_ahead(1, P::Lt) || self.is_ahead(1, P::Shl)) {
            self.eat(P::PathSep);
            self.eat_first_character_of(P::Lt, P::Shl, P::Lt);
            args = Some(self.gargs_after_the_bracket()?);
        } else if self.is(P::LParen) && matches!(t.sym, kw::Fn | kw::FnMut | kw::FnOnce) {
            let span = self.span();
            self.at += 1;
            let inputs = self.comma_until(P::RParen, |p| p.ty().map(|t| *t))?;
            let ret = if self.eat(P::Arrow) { self.ty_no_plus()? } else { keep(Ty { kind: TyKind::Tuple(&[]), span }) };
            let inputs = Ty { kind: TyKind::Tuple(keep_all(inputs)), span };
            args = Some(keep(GArgs { lives: &[], args: keep_all(vec![GArg::Ty(keep(inputs))]), binds: keep_all(vec![(Name { sym: kw::Output, expansion: 0, span }, Bind::Is(ret))]) }));
        }
        Ok(Seg { name, args })
    }

    pub fn ty(&mut self) -> R<L<Ty>> {
        self.ty_no_plus()
    }
    fn ty_no_plus(&mut self) -> R<L<Ty>> {
        let span = self.span();
        let t = self.tok();
        let kind = match t.t {
            T::AlreadyParsed => {
                if let ParsedNode::Ty(ty) = node(&t) {
                    if !self.is_ahead(1, P::PathSep) {
                        self.at += 1;
                        return Ok(ty);
                    }
                }
                TyKind::Path(self.path(false)?)
            }
            T::P(P::Not) => {
                self.at += 1;
                TyKind::Never
            }
            T::P(P::And | P::AndAnd) => {
                let twice = self.is(P::AndAnd);
                self.at += 1;
                let life = if self.eat_kw(kw::static_) { Some(kw::static_life) } else { self.lifetime() };
                let m = self.eat_kw(kw::mut_);
                let inner = keep(Ty { kind: TyKind::Ref(m, life, self.ty_no_plus()?), span });
                if twice { TyKind::Ref(false, None, inner) } else { inner.kind }
            }
            T::P(P::Star) => {
                self.at += 1;
                let m = self.eat_kw(kw::mut_);
                if !m && !self.eat_kw(kw::const_) {
                    return self.fail("`const` or `mut`");
                }
                TyKind::Ptr(m, self.ty_no_plus()?)
            }
            T::P(P::LBrack) => {
                self.at += 1;
                let of = self.ty()?;
                if self.eat(P::Semi) {
                    let n = self.number_in_a_type(|p| p.expr())?;
                    self.expect(P::RBrack)?;
                    TyKind::Array(of, n)
                } else {
                    self.expect(P::RBrack)?;
                    TyKind::Slice(of)
                }
            }
            T::P(P::LParen) => {
                self.at += 1;
                let mut all = vec![];
                let mut comma = false;
                while !self.eat(P::RParen) {
                    all.push(*self.ty()?);
                    comma = self.eat(P::Comma);
                    if !comma {
                        self.expect(P::RParen)?;
                        break;
                    }
                }
                if all.len() == 1 && !comma {
                    return Ok(keep(all[0]));
                }
                TyKind::Tuple(keep_all(all))
            }
            T::Ident if t.sym == kw::Under => {
                self.at += 1;
                TyKind::Infer
            }
            T::Ident if t.sym == kw::dyn_ => {
                self.at += 1;
                let (b, l) = self.bounds_and_outlived()?;
                TyKind::Dyn(b, l.first().copied())
            }
            T::Ident if t.sym == kw::impl_ => {
                self.at += 1;
                let (b, l) = self.bounds_and_outlived()?;
                TyKind::Impl(b, l.first().copied())
            }
            T::Ident if matches!(t.sym, kw::fn_ | kw::unsafe_ | kw::extern_) || t.sym == kw::for_ => {
                let for_any = self.for_lifetimes()?;
                let is_unsafe = self.eat_kw(kw::unsafe_);
                let abi = if self.eat_kw(kw::extern_) { Some(self.abi_after_extern()) } else { None };
                if !self.eat_kw(kw::fn_) {
                    return self.fail("`fn`");
                }
                self.expect(P::LParen)?;
                let params = self.comma_until(P::RParen, |p| {
                    let has_a_name_too = p.tok().t == T::Ident && p.is_ahead(1, P::Colon);
                    if has_a_name_too {
                        p.at += 2;
                    }
                    p.ty().map(|t| *t)
                })?;
                let ret = if self.eat(P::Arrow) { Some(self.ty_no_plus()?) } else { None };
                TyKind::Fn { abi, params: keep_all(params), ret, for_any, is_unsafe }
            }
            _ => TyKind::Path(self.path(false)?),
        };
        Ok(keep(Ty { kind, span }))
    }

    pub fn pat(&mut self) -> R<Pat> {
        let span = self.span();
        self.eat(P::Or);
        let first = self.pat_without_or()?;
        if !self.is(P::Or) {
            return Ok(first);
        }
        let mut all = vec![first];
        while self.eat(P::Or) {
            all.push(self.pat_without_or()?);
        }
        Ok(Pat { kind: PatKind::Or(keep_all(all)), span })
    }
    fn pat_end(&mut self) -> R<Option<L<Expr>>> {
        let t = self.tok();
        let there = matches!(t.t, T::Int | T::Float | T::Char | T::Byte | T::AlreadyParsed | T::P(P::Minus | P::PathSep)) || t.t == T::Ident && (!is_keyword(t.sym) || matches!(t.sym, kw::Self_ | kw::crate_ | kw::super_ | kw::self_));
        if there { self.pat_value().map(|e| Some(keep(e))) } else { Ok(None) }
    }
    fn pat_value(&mut self) -> R<Expr> {
        let span = self.span();
        if self.eat(P::Minus) {
            let e = self.pat_value()?;
            return Ok(Expr { kind: ExprKind::Neg(keep(e)), span });
        }
        let t = self.tok();
        if t.t == T::Ident && !matches!(t.sym, kw::true_ | kw::false_) || self.is(P::PathSep) || self.is(P::Lt) {
            return Ok(Expr { kind: ExprKind::Path(self.path(true)?), span });
        }
        self.atom()
    }
    pub fn pat_without_or(&mut self) -> R<Pat> {
        let span = self.span();
        let t = self.tok();
        let kind = match t.t {
            T::AlreadyParsed => match node(&t) {
                ParsedNode::Pat(p) => {
                    self.at += 1;
                    return Ok(**p);
                }
                ParsedNode::Path(_) | ParsedNode::Ty(_) => return self.pat_path(),
                _ => return self.pat_literal(),
            },
            T::P(P::And | P::AndAnd) => {
                self.at += 1;
                let m = self.eat_kw(kw::mut_);
                let inner = Pat { kind: PatKind::Ref(keep(self.pat_without_or()?), m), span };
                if t.t == T::P(P::AndAnd) { PatKind::Ref(keep(inner), false) } else { inner.kind }
            }
            T::P(P::LParen) => {
                self.at += 1;
                let mut all = vec![];
                let mut comma = false;
                while !self.eat(P::RParen) {
                    all.push(self.pat()?);
                    comma = self.eat(P::Comma);
                    if !comma {
                        self.expect(P::RParen)?;
                        break;
                    }
                }
                if all.len() == 1 && !comma && !matches!(all[0].kind, PatKind::Rest) {
                    return Ok(all[0]);
                }
                PatKind::Tuple(keep_all(all))
            }
            T::P(P::LBrack) => {
                self.at += 1;
                PatKind::Slice(keep_all(self.comma_until(P::RBrack, |p| p.pat())?))
            }
            T::P(P::DotDotEq) => {
                self.at += 1;
                PatKind::Range(None, self.pat_end()?, true)
            }
            T::P(P::DotDot) => {
                self.at += 1;
                match self.pat_end()? {
                    Some(e) => PatKind::Range(None, Some(e), false),
                    None => PatKind::Rest,
                }
            }
            T::Ident if t.sym == kw::Under => {
                self.at += 1;
                PatKind::Wild
            }
            T::Ident if matches!(t.sym, kw::true_ | kw::false_) => return self.pat_literal(),
            T::Ident if matches!(t.sym, kw::ref_ | kw::mut_) => {
                let by_ref = if self.eat_kw(kw::ref_) { Some(self.eat_kw(kw::mut_)) } else { None };
                let mutable = self.eat_kw(kw::mut_);
                let name = if self.is_kw(kw::self_) { let t = self.bump(); Name { sym: t.sym, expansion: 0, span: t.span } } else { self.name()? };
                let sub = if self.eat(P::At) { Some(keep(self.pat_without_or()?)) } else { None };
                PatKind::Bind { by_ref, mutable, name, sub }
            }
            T::Ident | T::P(P::Lt | P::PathSep) => return self.pat_path(),
            _ => return self.pat_literal(),
        };
        Ok(Pat { kind, span })
    }
    fn pat_literal(&mut self) -> R<Pat> {
        let span = self.span();
        let e = keep(self.pat_value()?);
        self.pat_after(e, span)
    }
    fn pat_after(&mut self, e: L<Expr>, span: Span) -> R<Pat> {
        let kind = if self.eat(P::DotDotEq) {
            PatKind::Range(Some(e), self.pat_end()?, true)
        } else if self.eat(P::DotDot) {
            PatKind::Range(Some(e), self.pat_end()?, false)
        } else if let ExprKind::Path(p) = e.kind {
            PatKind::Path(p)
        } else {
            PatKind::Lit(e)
        };
        Ok(Pat { kind, span })
    }
    fn pat_path(&mut self) -> R<Pat> {
        let span = self.span();
        let t = self.tok();
        if t.t == T::Ident && !is_keyword(t.sym) && !matches!(self.ahead(1).t, T::P(P::PathSep | P::LParen | P::LBrace | P::DotDot | P::DotDotEq | P::Not)) {
            let name = self.name()?;
            let sub = if self.eat(P::At) { Some(keep(self.pat_without_or()?)) } else { None };
            // WHY: a single name can also be a constant, but that is only known once all names are.
            return Ok(Pat { kind: PatKind::Bind { by_ref: None, mutable: false, name, sub }, span });
        }
        let path = self.path(true)?;
        let kind = match self.tok().t {
            T::P(P::LParen) => {
                self.at += 1;
                PatKind::TupleStruct(path, keep_all(self.comma_until(P::RParen, |p| p.pat())?))
            }
            T::P(P::LBrace) => {
                self.at += 1;
                let (mut fields, mut rest) = (vec![], false);
                while !self.eat(P::RBrace) {
                    let (_, there) = self.attrs_and_whether_cfg_keeps_it()?;
                    if self.eat(P::DotDot) {
                        rest = true;
                    } else {
                        let span = self.span();
                        let numbered = self.tok().t == T::Int;
                        if numbered || self.is_ahead(1, P::Colon) && self.tok().t == T::Ident {
                            let t = self.bump();
                            self.expect(P::Colon)?;
                            let p = self.pat()?;
                            if there {
                                fields.push((Name { sym: t.sym, expansion: t.expansion, span }, p));
                            }
                        } else {
                            let by_ref = if self.eat_kw(kw::ref_) { Some(self.eat_kw(kw::mut_)) } else { None };
                            let mutable = self.eat_kw(kw::mut_);
                            let name = self.name()?;
                            if there {
                                fields.push((name, Pat { kind: PatKind::Bind { by_ref, mutable, name, sub: None }, span }));
                            }
                        }
                    }
                    if !self.eat(P::Comma) {
                        self.expect(P::RBrace)?;
                        break;
                    }
                }
                PatKind::Struct(path, keep_all(fields), rest)
            }
            _ => return self.pat_after(keep(Expr { kind: ExprKind::Path(path), span }), span),
        };
        Ok(Pat { kind, span })
    }

    pub fn block(&mut self) -> R<L<Block>> {
        if let T::AlreadyParsed = self.tok().t {
            match node(&self.tok()) {
                ParsedNode::Block(b) | ParsedNode::Expr(Expr { kind: ExprKind::Block(b, None), .. }) => {
                    self.at += 1;
                    return Ok(b);
                }
                _ => {}
            }
        }
        let span = self.span();
        self.expect(P::LBrace)?;
        let b = self.stmts_to_a_brace_or_the_end(span)?;
        self.expect(P::RBrace)?;
        Ok(b)
    }
    pub fn stmts_to_a_brace_or_the_end(&mut self, span: Span) -> R<L<Block>> {
        let brace_after_a_path_is_a_block = std::mem::replace(&mut self.brace_after_a_path_is_a_block, false);
        let (mut stmts, mut items, mut value): (Vec<Stmt>, Vec<Item>, Option<L<Expr>>) = (vec![], vec![], None);
        let place = self.blocks_of_this_body.len();
        self.blocks_of_this_body.push((keep(Block { stmts: &[], value: None, items: &[], span, end: span }), self.indexes_of_the_blocks_around.last().copied()));
        self.indexes_of_the_blocks_around.push(place);
        let mut blocks_before_what_was_left_out = None;
        while !self.is(P::RBrace) && !self.done() {
            self.blocks_of_this_body.truncate(blocks_before_what_was_left_out.unwrap_or(usize::MAX));
            let from = self.at;
            let (attrs, there) = self.attrs_and_whether_cfg_keeps_it()?;
            blocks_before_what_was_left_out = (!there).then_some(self.blocks_of_this_body.len());
            // WHY: an expression before something that `cfg` leaves out is still the value of the block.
            if there {
                stmts.extend(value.take().map(|e| Stmt::Expr(e, false)));
            }
            if self.eat(P::Semi) {
                continue;
            }
            if self.is_kw(kw::let_) {
                let span = self.span();
                self.at += 1;
                let pat = keep(self.pat()?);
                let ty = if self.eat(P::Colon) { Some(self.ty()?) } else { None };
                let init = if self.eat(P::Eq) { Some(keep(self.expr()?)) } else { None };
                let els = if self.eat_kw(kw::else_) { Some(self.block()?) } else { None };
                self.expect(P::Semi)?;
                if there {
                    stmts.push(Stmt::Let { pat, ty, init, els, span });
                }
                continue;
            }
            if let T::AlreadyParsed = self.tok().t {
                if let ParsedNode::Stmt(s) = node(&self.tok()) {
                    self.at += 1;
                    match *s {
                        _ if !there => {
                            self.eat(P::Semi);
                        }
                        Stmt::Expr(e, false) if !self.eat(P::Semi) => value = Some(e),
                        Stmt::Expr(e, false) => stmts.push(Stmt::Expr(e, true)),
                        s => stmts.push(s),
                    }
                    continue;
                }
            }
            let t = self.tok();
            let calls_a_macro = t.t == T::Ident && self.is_ahead(1, P::Not) && t.sym != kw::macro_rules;
            let begins_a_block = t.t == T::Ident && matches!(t.sym, kw::unsafe_ | kw::const_) && self.is_ahead(1, P::LBrace);
            if t.t == T::Ident && !calls_a_macro && !begins_a_block && (is_keyword(t.sym) && !matches!(t.sym, kw::crate_ | kw::self_ | kw::Self_ | kw::super_) || t.sym == kw::macro_rules || t.sym.str() == "async" && self.is_kw_ahead(1, kw::fn_)) || matches!(t.t, T::AlreadyParsed) {
                if let Some(i) = self.item_with_its_tokens_for_json(from, attrs)? {
                    if there {
                        items.push(i);
                    }
                    continue;
                }
            }
            let e = self.stmt_expr()?;
            let e = keep(e);
            if let ExprKind::Macro(path, toks) = e.kind {
                if path.segs.last().is_some_and(|s| s.name.sym.str() == "thread_local") {
                    let toks = crate::mac::statics_to_values_for_each_thread(toks)?;
                    let was = (std::mem::replace(&mut self.toks, toks), std::mem::replace(&mut self.at, 0), std::mem::replace(&mut self.is_a_file_as_written, false));
                    let more = self.items();
                    (self.toks, self.at, self.is_a_file_as_written) = was;
                    if there {
                        items.extend(more?);
                    }
                    self.eat(P::Semi);
                    continue;
                }
            }
            if self.eat(P::Semi) {
                if there {
                    stmts.push(Stmt::Expr(e, true));
                }
            } else if self.is(P::RBrace) || self.done() || needs_no_semicolon(e) {
                if there {
                    value = Some(e);
                }
            } else {
                return self.fail("`;` or `}`");
            }
        }
        self.blocks_of_this_body.truncate(blocks_before_what_was_left_out.unwrap_or(usize::MAX));
        let end = self.span();
        self.indexes_of_the_blocks_around.pop();
        self.brace_after_a_path_is_a_block = brace_after_a_path_is_a_block;
        let b = keep(Block { stmts: keep_all(stmts), value, items: keep_all(items), span, end });
        self.blocks_of_this_body[place].0 = b;
        Ok(b)
    }
    fn stmt_expr(&mut self) -> R<Expr> {
        let t = self.tok();
        let life = t.t == T::Life && self.is_ahead(1, P::Colon);
        let starts = life || self.is(P::LBrace) || t.t == T::Ident && matches!(t.sym, kw::if_ | kw::match_ | kw::while_ | kw::loop_ | kw::for_ | kw::unsafe_);
        if starts {
            let e = self.atom()?;
            if self.is(P::Dot) || self.is(P::Question) {
                let e = self.postfix(e)?;
                return self.binary_from(e, 0);
            }
            return Ok(e);
        }
        if t.t == T::Ident && self.is_ahead(1, P::Not) && self.is_ahead(2, P::LBrace) {
            let e = self.atom()?;
            if self.is(P::Dot) || self.is(P::Question) {
                let e = self.postfix(e)?;
                return self.binary_from(e, 0);
            }
            return Ok(e);
        }
        self.expr()
    }

    pub fn expr(&mut self) -> R<Expr> {
        self.assign()
    }
    fn cond(&mut self) -> R<Expr> {
        let was = std::mem::replace(&mut self.brace_after_a_path_is_a_block, true);
        let e = self.expr();
        self.brace_after_a_path_is_a_block = was;
        e
    }
    pub fn free<X>(&mut self, f: impl FnOnce(&mut Self) -> R<X>) -> R<X> {
        let was = std::mem::replace(&mut self.brace_after_a_path_is_a_block, false);
        let e = f(self);
        self.brace_after_a_path_is_a_block = was;
        e
    }
    fn assign(&mut self) -> R<Expr> {
        let span = self.span();
        let left = self.range()?;
        let op = match self.tok().t {
            T::P(P::Eq) => {
                self.at += 1;
                let right = self.assign()?;
                return Ok(Expr { kind: ExprKind::Assign(keep(left), keep(right)), span });
            }
            T::P(P::PlusEq) => BinOp::Add,
            T::P(P::MinusEq) => BinOp::Sub,
            T::P(P::StarEq) => BinOp::Mul,
            T::P(P::SlashEq) => BinOp::Div,
            T::P(P::PercentEq) => BinOp::Rem,
            T::P(P::CaretEq) => BinOp::Xor,
            T::P(P::AndEq) => BinOp::And,
            T::P(P::OrEq) => BinOp::Or,
            T::P(P::ShlEq) => BinOp::Shl,
            T::P(P::Gt) if self.is_ahead(1, P::Ge) => {
                self.at += 1;
                BinOp::Shr
            }
            _ => return Ok(left),
        };
        self.at += 1;
        let right = self.assign()?;
        Ok(Expr { kind: ExprKind::AssignOp(op, keep(left), keep(right)), span })
    }
    fn an_expression_can_begin_here(&self) -> bool {
        match self.tok().t {
            T::P(P::LBrace) => !self.brace_after_a_path_is_a_block,
            T::P(p) => matches!(p, P::LParen | P::LBrack | P::Minus | P::Star | P::Not | P::And | P::AndAnd | P::Or | P::OrOr | P::Lt | P::PathSep),
            T::Eof => false,
            T::Ident => !matches!(self.tok().sym, kw::as_ | kw::else_),
            _ => true,
        }
    }
    fn range(&mut self) -> R<Expr> {
        let span = self.span();
        let from = if self.is(P::DotDot) || self.is(P::DotDotEq) { None } else { Some(self.binary(0)?) };
        let closed = self.is(P::DotDotEq);
        if !closed && !self.is(P::DotDot) {
            return Ok(from.unwrap());
        }
        self.at += 1;
        let to = if self.an_expression_can_begin_here() { Some(keep(self.binary(0)?)) } else { None };
        Ok(Expr { kind: ExprKind::Range(from.map(|e| &*keep(e)), to, closed), span })
    }
    fn binary(&mut self, least: u8) -> R<Expr> {
        let left = self.unary()?;
        self.binary_from(left, least)
    }
    fn binary_from(&mut self, mut left: Expr, least: u8) -> R<Expr> {
        loop {
            if self.is_kw(kw::as_) {
                if 11 < least {
                    return Ok(left);
                }
                self.at += 1;
                let ty = self.ty_no_plus()?;
                left = Expr { kind: ExprKind::Cast(keep(left), ty), span: left.span };
                continue;
            }
            let T::P(p) = self.tok().t else { return Ok(left) };
            let shift = p == P::Gt && self.is_ahead(1, P::Gt);
            if p == P::Gt && self.is_ahead(1, P::Ge) {
                return Ok(left);
            }
            let p = if shift { P::Shr } else { p };
            let (level, op) = match p {
                P::OrOr => (1, None),
                P::AndAnd => (TIGHTER_THAN_AND - 1, None),
                P::EqEq => (3, Some(BinOp::Eq)),
                P::Ne => (3, Some(BinOp::Ne)),
                P::Lt => (3, Some(BinOp::Lt)),
                P::Gt => (3, Some(BinOp::Gt)),
                P::Le => (3, Some(BinOp::Le)),
                P::Ge => (3, Some(BinOp::Ge)),
                P::Or => (4, Some(BinOp::Or)),
                P::Caret => (5, Some(BinOp::Xor)),
                P::And => (6, Some(BinOp::And)),
                P::Shl => (7, Some(BinOp::Shl)),
                P::Shr => (7, Some(BinOp::Shr)),
                P::Plus => (8, Some(BinOp::Add)),
                P::Minus => (8, Some(BinOp::Sub)),
                P::Star => (9, Some(BinOp::Mul)),
                P::Slash => (9, Some(BinOp::Div)),
                P::Percent => (9, Some(BinOp::Rem)),
                _ => return Ok(left),
            };
            if level < least {
                return Ok(left);
            }
            self.at += 1 + shift as usize;
            let right = keep(self.binary(level + 1)?);
            let l = keep(left);
            left = Expr {
                kind: match op {
                    Some(op) => ExprKind::Bin(op, l, right),
                    None if p == P::OrOr => ExprKind::Or(l, right),
                    None => ExprKind::And(l, right),
                },
                span: l.span,
            };
        }
    }
    fn unary(&mut self) -> R<Expr> {
        let span = self.span();
        let kind = match self.tok().t {
            T::P(P::Minus) => {
                self.at += 1;
                ExprKind::Neg(keep(self.unary()?))
            }
            T::P(P::Not) => {
                self.at += 1;
                ExprKind::Not(keep(self.unary()?))
            }
            T::P(P::Star) => {
                self.at += 1;
                ExprKind::Deref(keep(self.unary()?))
            }
            T::P(P::And | P::AndAnd) => {
                let twice = self.is(P::AndAnd);
                self.at += 1;
                let inner = if self.is_kw(kw::raw) && (self.is_kw_ahead(1, kw::const_) || self.is_kw_ahead(1, kw::mut_)) {
                    self.at += 1;
                    let m = self.bump().sym == kw::mut_;
                    ExprKind::RawRef(m, keep(self.unary()?))
                } else {
                    let m = self.eat_kw(kw::mut_);
                    ExprKind::Ref(m, keep(self.unary()?))
                };
                if twice { ExprKind::Ref(false, keep(Expr { kind: inner, span })) } else { inner }
            }
            T::P(P::Or | P::OrOr) => return self.closure(),
            T::Ident if self.tok().sym.str() == "async" && (self.is_ahead(1, P::Or) || self.is_ahead(1, P::OrOr) || self.is_ahead(1, P::LBrace) || self.is_kw_ahead(1, kw::move_)) => return self.async_expr(),
            T::Ident if self.tok().sym == kw::move_ || self.is_kw(kw::static_) => return self.closure(),
            T::Ident => match self.tok().sym {
                kw::return_ => {
                    self.at += 1;
                    let e = if self.an_expression_can_begin_here() { Some(keep(self.expr()?)) } else { None };
                    ExprKind::Return(e)
                }
                kw::break_ => {
                    self.at += 1;
                    let label = self.label();
                    let e = if self.an_expression_can_begin_here() { Some(keep(self.expr()?)) } else { None };
                    ExprKind::Break(label, e)
                }
                kw::continue_ => {
                    self.at += 1;
                    ExprKind::Continue(self.label())
                }
                kw::let_ => {
                    self.at += 1;
                    let pat = keep(self.pat()?);
                    self.expect(P::Eq)?;
                    let was = std::mem::replace(&mut self.brace_after_a_path_is_a_block, true);
                    let e = self.binary(TIGHTER_THAN_AND)?;
                    self.brace_after_a_path_is_a_block = was;
                    ExprKind::Let(pat, keep(e))
                }
                _ => {
                    let e = self.atom()?;
                    return self.postfix(e);
                }
            },
            _ => {
                let e = self.atom()?;
                return self.postfix(e);
            }
        };
        Ok(Expr { kind, span })
    }
    fn label(&mut self) -> Option<Name> {
        let t = self.tok();
        (t.t == T::Life).then(|| {
            self.at += 1;
            Name { sym: t.sym, expansion: t.expansion, span: t.span }
        })
    }
    fn closure(&mut self) -> R<Expr> {
        let span = self.span();
        let moves = self.eat_kw(kw::move_);
        let mut params = vec![];
        if !self.eat(P::OrOr) {
            self.expect(P::Or)?;
            while !self.eat(P::Or) {
                let pat = keep(self.pat_without_or()?);
                let ty = if self.eat(P::Colon) { Some(self.ty()?) } else { None };
                params.push((pat, ty));
                if !self.eat(P::Comma) {
                    self.expect(P::Or)?;
                    break;
                }
            }
        }
        let (ret, body) = if self.eat(P::Arrow) {
            let ret = self.ty_no_plus()?;
            let s = self.span();
            (Some(ret), Expr { kind: ExprKind::Block(self.block()?, None), span: s })
        } else {
            (None, self.expr()?)
        };
        Ok(Expr { kind: ExprKind::Closure(keep(Closure { moves, params: keep_all(params), ret, body: keep(body) })), span })
    }
    fn postfix(&mut self, mut e: Expr) -> R<Expr> {
        loop {
            let span = self.span();
            let kind = match self.tok().t {
                T::P(P::Question) => {
                    self.at += 1;
                    ExprKind::Try(keep(e))
                }
                T::P(P::LParen) => {
                    self.at += 1;
                    let args = self.free(|p| p.comma_until(P::RParen, |p| p.expr()))?;
                    ExprKind::Call(keep(e), keep_all(args))
                }
                T::P(P::LBrack) => {
                    self.at += 1;
                    let i = self.free(|p| p.expr())?;
                    self.expect(P::RBrack)?;
                    ExprKind::Index(keep(e), keep(i))
                }
                T::P(P::Dot) => {
                    self.at += 1;
                    let t = self.tok();
                    if matches!(t.t, T::Int | T::Float) {
                        self.at += 1;
                        let fields = t.sym.str().split('.');
                        for field in fields {
                            e = Expr { kind: ExprKind::Field(keep(e), Name { sym: sym(field), expansion: 0, span }), span: e.span };
                        }
                        continue;
                    }
                    let s = self.seg(true)?;
                    if s.name.sym.str() == "await" {
                        let waits = crate::mac::SourceWithNodes { text: "::web::wait_for($0)".into(), nodes: vec![ParsedNode::Expr(keep(e))] };
                        e = waits.parser(s.name.span, self.rust).expr()?;
                        continue;
                    }
                    if self.eat(P::LParen) {
                        let args = self.free(|p| p.comma_until(P::RParen, |p| p.expr()))?;
                        e = Expr { kind: ExprKind::Method(keep(e), keep(s), keep_all(args)), span: s.name.span };
                        continue;
                    }
                    ExprKind::Field(keep(e), s.name)
                }
                _ => return Ok(e),
            };
            e = Expr { kind, span: e.span };
        }
    }
    fn atom(&mut self) -> R<Expr> {
        let span = self.span();
        let t = self.tok();
        let kind = match t.t {
            T::AlreadyParsed => match node(&t) {
                ParsedNode::Expr(e) => {
                    self.at += 1;
                    ExprKind::Paren(e)
                }
                ParsedNode::Block(b) => {
                    self.at += 1;
                    ExprKind::Block(b, None)
                }
                _ => return self.path_expr(),
            },
            T::Int => {
                self.at += 1;
                ExprKind::Lit(self.int(t)?)
            }
            T::Float => {
                self.at += 1;
                let s = t.sym.str().replace('_', "");
                let (digits, kind) = match s.len().checked_sub(3).map(|n| s.split_at(n)) {
                    Some((d, k @ ("f32" | "f64"))) => (d.trim_end_matches('_'), sym(k)),
                    _ => (&s[..], kw::Empty),
                };
                ExprKind::Lit(Lit::Float(sym(digits), kind))
            }
            T::Str => {
                self.at += 1;
                ExprKind::Lit(Lit::Str(t.sym))
            }
            T::ByteStr => {
                self.at += 1;
                ExprKind::Lit(Lit::ByteStr(t.sym))
            }
            T::CStr => {
                self.at += 1;
                ExprKind::Lit(Lit::CStr(t.sym))
            }
            T::Char => {
                self.at += 1;
                ExprKind::Lit(Lit::Char(t.sym.str().parse().unwrap()))
            }
            T::Byte => {
                self.at += 1;
                ExprKind::Lit(Lit::Byte(t.sym.str().parse::<u32>().unwrap() as u8))
            }
            T::Life => {
                let label = self.label();
                self.expect(P::Colon)?;
                return self.labelled(label);
            }
            T::P(P::LParen) => {
                self.at += 1;
                self.free(|p| {
                    let mut all = vec![];
                    let mut comma = false;
                    while !p.eat(P::RParen) {
                        all.push(p.expr()?);
                        comma = p.eat(P::Comma);
                        if !comma {
                            p.expect(P::RParen)?;
                            break;
                        }
                    }
                    Ok(if all.len() == 1 && !comma { ExprKind::Paren(keep(all[0])) } else { ExprKind::Tuple(keep_all(all)) })
                })?
            }
            T::P(P::LBrack) => {
                self.at += 1;
                self.free(|p| {
                    if p.eat(P::RBrack) {
                        return Ok(ExprKind::Array(&[]));
                    }
                    let first = p.expr()?;
                    if p.eat(P::Semi) {
                        let n = p.number_that_is_only_read(|p| p.expr())?;
                        p.expect(P::RBrack)?;
                        return Ok(ExprKind::Repeat(keep(first), keep(n)));
                    }
                    let mut all = vec![first];
                    if p.eat(P::Comma) {
                        all.extend(p.comma_until(P::RBrack, |p| p.expr())?);
                    } else {
                        p.expect(P::RBrack)?;
                    }
                    Ok(ExprKind::Array(keep_all(all)))
                })?
            }
            T::P(P::LBrace) => ExprKind::Block(self.block()?, None),
            T::P(P::Pound) => {
                self.attrs_and_whether_cfg_keeps_it()?;
                return self.expr();
            }
            T::Ident => match t.sym {
                kw::true_ | kw::false_ => {
                    self.at += 1;
                    ExprKind::Lit(Lit::Bool(t.sym == kw::true_))
                }
                kw::if_ => {
                    self.at += 1;
                    let c = self.cond()?;
                    let then = self.block()?;
                    let els = if self.eat_kw(kw::else_) {
                        let s = self.span();
                        Some(keep(if self.is_kw(kw::if_) { self.atom()? } else { Expr { kind: ExprKind::Block(self.block()?, None), span: s } }))
                    } else {
                        None
                    };
                    ExprKind::If(keep(c), then, els.map(|e| &*e))
                }
                kw::match_ => {
                    self.at += 1;
                    let of = self.cond()?;
                    self.expect(P::LBrace)?;
                    let mut arms = vec![];
                    self.free(|p| {
                        while !p.eat(P::RBrace) {
                            let (_, there) = p.attrs_and_whether_cfg_keeps_it()?;
                            let pat = keep(p.pat()?);
                            let guard = if p.eat_kw(kw::if_) { Some(keep(p.expr()?)) } else { None };
                            p.expect(P::FatArrow)?;
                            let body = p.stmt_expr()?;
                            let body = keep(body);
                            if there {
                                arms.push(Arm { pat, guard: guard.map(|g| &*g), body });
                            }
                            if !p.eat(P::Comma) && !p.is(P::RBrace) && !needs_no_semicolon(body) {
                                return p.fail("`,` or `}`");
                            }
                        }
                        Ok(())
                    })?;
                    ExprKind::Match(keep(of), keep_all(arms))
                }
                kw::unsafe_ => {
                    self.at += 1;
                    ExprKind::Unsafe(self.block()?)
                }
                kw::const_ => {
                    self.at += 1;
                    ExprKind::Const(self.block()?)
                }
                kw::loop_ | kw::while_ | kw::for_ => return self.labelled(None),
                kw::Under => {
                    self.at += 1;
                    ExprKind::Underscore
                }
                kw::move_ | kw::return_ | kw::break_ | kw::continue_ => return self.unary(),
                _ => return self.path_expr(),
            },
            T::P(P::Lt) if self.is_a_tag() => return self.tag(),
            T::P(P::Lt | P::Shl | P::PathSep) => return self.path_expr(),
            T::P(P::Or | P::OrOr) => return self.closure(),
            _ => return self.fail("an expression"),
        };
        Ok(Expr { kind, span })
    }
    fn labelled(&mut self, label: Option<Name>) -> R<Expr> {
        let span = self.span();
        let kind = match self.tok().sym {
            _ if self.is(P::LBrace) => ExprKind::Block(self.block()?, label),
            kw::loop_ => {
                self.at += 1;
                let checks = self.checks_of_each_round()?;
                ExprKind::Loop(block_that_begins_with(checks, self.block()?), label)
            }
            kw::while_ => {
                self.at += 1;
                let mut c = self.cond()?;
                let checks = self.checks_of_each_round()?;
                if !checks.is_empty() {
                    let yes = keep(Expr { kind: ExprKind::Lit(Lit::Bool(true)), span });
                    let checks = keep(Block { stmts: keep_all(checks), value: Some(yes), items: &[], span, end: span });
                    c = Expr { kind: ExprKind::And(keep(Expr { kind: ExprKind::Block(checks, None), span }), keep(c)), span };
                }
                ExprKind::While(keep(c), self.block()?, label)
            }
            kw::for_ => {
                self.at += 1;
                let pat = self.pat()?;
                if !self.eat_kw(kw::in_) {
                    return self.fail("`in`");
                }
                let of = self.cond()?;
                let checks = self.checks_of_each_round()?;
                ExprKind::For(keep(pat), keep(of), block_that_begins_with(checks, self.block()?), label)
            }
            _ => return self.fail("a loop or a block"),
        };
        Ok(Expr { kind, span })
    }
    fn path_expr(&mut self) -> R<Expr> {
        let span = self.span();
        let path = self.path(true)?;
        if self.is(P::Not) && matches!(self.ahead(1).t, T::P(P::LParen | P::LBrack | P::LBrace)) {
            self.at += 1;
            let toks = self.inside_brackets()?;
            self.names_in_calls_of_macros.extend(path.segs.last().map(|s| crate::unused::called(s.name.sym)));
            self.names_in_calls_of_macros.extend(names_in(toks));
            return Ok(Expr { kind: ExprKind::Macro(path, keep_toks(toks)), span });
        }
        if self.is(P::LBrace) && !self.brace_after_a_path_is_a_block && self.this_brace_has_fields() {
            self.at += 1;
            let (mut fields, mut base) = (vec![], None);
            while !self.eat(P::RBrace) {
                let (_, there) = self.attrs_and_whether_cfg_keeps_it()?;
                if self.eat(P::DotDot) {
                    base = Some(&*keep(self.expr()?));
                    self.eat(P::Comma);
                    self.expect(P::RBrace)?;
                    break;
                }
                let t = self.bump();
                if !matches!(t.t, T::Ident | T::Int) {
                    self.at -= 1;
                    return self.fail("the name of a field");
                }
                let name = Name { sym: t.sym, expansion: t.expansion, span: t.span };
                let value = if self.eat(P::Colon) {
                    self.expr()?
                } else {
                    let path = Path { segs: keep_all(vec![Seg { name, args: None }]), of: None, global: false, span: t.span };
                    Expr { kind: ExprKind::Path(keep(path)), span: t.span }
                };
                if there {
                    fields.push((name, &*keep(value)));
                }
                if !self.eat(P::Comma) {
                    self.expect(P::RBrace)?;
                    break;
                }
            }
            return Ok(Expr { kind: ExprKind::Struct(path, keep_all(fields), base), span });
        }
        Ok(Expr { kind: ExprKind::Path(path), span })
    }
    fn this_brace_has_fields(&self) -> bool {
        self.is_ahead(1, P::RBrace) || self.is_ahead(1, P::DotDot) || self.is_ahead(1, P::Pound) || matches!(self.ahead(1).t, T::Ident | T::Int) && (self.is_ahead(2, P::Colon) || self.is_ahead(2, P::Comma) || self.is_ahead(2, P::RBrace))
    }
    fn int(&self, t: Token) -> R<Lit> {
        let s = t.sym.str().replace('_', "");
        let (radix, digits) = match s.get(..2) {
            Some("0x") => (16, &s[2..]),
            Some("0b") => (2, &s[2..]),
            Some("0o") => (8, &s[2..]),
            _ => (10, &s[..]),
        };
        let at = digits.find(|c: char| matches!(c, 'u' | 'i')).unwrap_or(digits.len());
        let (digits, kind) = digits.split_at(at);
        match u128::from_str_radix(digits, radix) {
            Ok(v) if kind.is_empty() || matches!(kind, "u8" | "u16" | "u32" | "u64" | "u128" | "usize" | "i8" | "i16" | "i32" | "i64" | "i128" | "isize") => Ok(Lit::Int(v, sym(kind))),
            _ => {
                error(t.span, "this is no number");
                Err(Fail)
            }
        }
    }
    pub fn rest(&self) -> &'t [Token] {
        &self.toks[self.at.min(self.toks.len())..]
    }
    pub fn back(&mut self, to: usize) {
        self.at = to;
    }
    pub fn go_on_where_it_is(&mut self, other: Parser<'t>) {
        self.toks = other.rest();
        self.at = 0;
        self.blocks_of_this_body.extend(other.blocks_of_this_body);
        self.names_in_calls_of_macros.extend(other.names_in_calls_of_macros);
    }
    pub fn one_item(&mut self) -> R<Vec<Item>> {
        let from = self.at;
        let (attrs, there) = self.attrs_and_whether_cfg_keeps_it()?;
        Ok(self.item_with_its_tokens_for_json(from, attrs)?.filter(|_| there).into_iter().collect())
    }
}

pub fn needs_no_semicolon(e: &Expr) -> bool {
    match e.kind {
        ExprKind::Block(..) | ExprKind::Unsafe(_) | ExprKind::Const(_) | ExprKind::If(..) | ExprKind::Match(..) | ExprKind::Loop(..) | ExprKind::While(..) | ExprKind::For(..) => true,
        ExprKind::Macro(..) => true,
        _ => false,
    }
}

pub fn has_let(e: &Expr) -> bool {
    match e.kind {
        ExprKind::Let(..) => true,
        ExprKind::And(a, b) => has_let(a) || has_let(b),
        _ => false,
    }
}
fn block_that_begins_with(first: Vec<Stmt>, b: L<Block>) -> L<Block> {
    if first.is_empty() { b } else { keep(Block { stmts: keep_all(first.into_iter().chain(b.stmts.iter().copied()).collect()), ..*b }) }
}
