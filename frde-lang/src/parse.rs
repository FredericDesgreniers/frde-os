//! Tokens to a tree.
use crate::{
    ast::*,
    contract::Contract,
    mac::tokens_text,
    lex::{is_keyword, Token, P, T},
    util::*,
};

pub struct Fail;
pub type R<T> = Result<T, Fail>;

/// Something that a macro was given, and that was parsed before.
#[derive(Clone, Copy, Debug)]
pub enum Node {
    Expr(L<Expr>),
    Ty(L<Ty>),
    Pat(L<Pat>),
    Block(L<Block>),
    Path(L<Path>),
    Stmt(Stmt),
    Item(L<Item>),
}
impl Node {
    pub fn token(self, span: Span) -> Token {
        self.token_of(span, &[])
    }
    /// With what it was made from, for whoever asks how it was written.
    pub fn token_of(self, span: Span, from: Ls<Token>) -> Token {
        let p = keep((self, from)) as *const (Node, Ls<Token>) as u64;
        Token { t: T::Done, sym: Sym(p as u32), ctx: (p >> 32) as u32, span }
    }
}
fn node(t: &Token) -> &'static Node {
    &given(t).0
}
pub fn given(t: &Token) -> &'static (Node, Ls<Token>) {
    // SAFETY: `Node::token` is the only one that makes these, out of something that is never freed.
    unsafe { &*((t.sym.0 as u64 | (t.ctx as u64) << 32) as *const (Node, Ls<Token>)) }
}

pub struct Config {
    pub flags: Vec<Sym>,
    pub values: Vec<(Sym, Sym)>,
}
static CONFIG: std::sync::OnceLock<Config> = std::sync::OnceLock::new();
pub fn configure(flags: &[&str], values: &[(&str, &str)]) {
    let _ = CONFIG.set(Config { flags: flags.iter().map(|f| sym(f)).collect(), values: values.iter().map(|(a, b)| (sym(a), sym(b))).collect() });
}
thread_local! {
    /// The features of the crate that is being read.
    static FEATURES: std::cell::Cell<&'static [Sym]> = const { std::cell::Cell::new(&[]) };
}
pub fn with_features(all: &'static [Sym]) {
    FEATURES.set(all);
}

pub struct Parser<'t> {
    /// Those of a file are gone once it's read, so what has to stay of them is copied with `keep_toks`.
    toks: &'t [Token],
    at: usize,
    /// The blocks that declare items in the body that is being parsed.
    blocks: Vec<(L<Block>, Option<usize>)>,
    /// Which one we're in, by the place it will get.
    inside: Vec<usize>,
    /// frde-lang has no lifetimes. They're skipped in what comes from Rust.
    pub rust: bool,
    /// A `{` after a path begins a block here.
    no_struct: bool,
    /// The functions here belong to a type.
    member: bool,
    /// It's a file, just as it was written.
    plain: bool,
}

const END: Token = Token { t: T::Eof, sym: Sym(0), ctx: 0, span: Span(0) };

/// Tokens that something needs after they were read.
pub fn keep_toks(toks: &[Token]) -> Ls<Token> {
    keep_all(toks.to_vec())
}

impl<'t> Parser<'t> {
    pub fn new(toks: &'t [Token], rust: bool) -> Parser<'t> {
        Parser { toks, at: 0, blocks: vec![], inside: vec![], rust, no_struct: false, member: false, plain: false }
    }
    /// For what stands in an `impl`.
    pub fn member(toks: &'t [Token], rust: bool) -> Parser<'t> {
        Parser { member: true, ..Parser::new(toks, rust) }
    }
    pub fn tok(&self) -> Token {
        self.toks.get(self.at).copied().unwrap_or(Token { span: self.span(), ..END })
    }
    fn ahead(&self, n: usize) -> Token {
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
            T::Done => "something that a macro was given".into(),
            _ => format!("`{}`", t.sym),
        };
        error(self.span(), format!("expected {what}, but found {found}"));
        Err(Fail)
    }
    pub fn expect(&mut self, p: P) -> R<()> {
        if self.eat(p) { Ok(()) } else { self.fail(&format!("`{}`", p.text())) }
    }
    /// Take the first character of a token like `>>`.
    fn split(&mut self, first: P, whole: P, rest: P) -> bool {
        if self.is(first) {
            self.at += 1;
            return true;
        }
        if !self.is(whole) {
            return false;
        }
        let mut t = self.toks[self.at..].to_vec();
        t[0].t = T::P(rest);
        t[0].span.0 += 1;
        self.toks = keep_all(t);
        self.at = 0;
        true
    }
    fn close(&mut self) -> R<()> {
        if self.split(P::Gt, P::Ge, P::Eq) { Ok(()) } else { self.expect(P::Gt) }
    }
    pub fn name(&mut self) -> R<Name> {
        let t = self.tok();
        if t.t == T::Ident && (!is_keyword(t.sym)) {
            self.at += 1;
            return Ok(Name { sym: t.sym, ctx: t.ctx, span: t.span });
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

    /// What is between the brackets that begin here, without them.
    pub fn group(&mut self) -> R<&'t [Token]> {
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
    /// The tokens since a place.
    pub fn since(&self, from: usize) -> &'t [Token] {
        &self.toks[from..self.at]
    }

    // ---- Attributes ----

    /// Attributes, and whether what follows them is there at all.
    fn attrs(&mut self) -> R<(Attrs, bool)> {
        let (mut out, mut there) = (vec![], true);
        while self.is(P::Pound) {
            self.at += 1;
            self.eat(P::Not);
            if !self.is(P::LBrack) {
                return self.fail("`[`");
            }
            let inside = self.group()?;
            self.attr(inside, &mut out, &mut there)?;
        }
        Ok((keep_all(out), there))
    }
    fn attr(&self, toks: &[Token], out: &mut Vec<Attr>, there: &mut bool) -> R<()> {
        let mut p = Parser::new(toks, self.rust);
        let mut name = p.bump().sym;
        while p.eat(P::PathSep) {
            name = p.bump().sym;
        }
        let rest = if p.is(P::LParen) {
            p.group()?
        } else {
            p.eat(P::Eq);
            &toks[p.at.min(toks.len())..]
        };
        if name == kw::cfg {
            *there &= Parser::new(rest, self.rust).condition()?;
        } else if name == kw::cfg_attr {
            let mut p = Parser::new(rest, self.rust);
            if p.condition()? && p.eat(P::Comma) {
                self.attr(&rest[p.at..], out, there)?;
            }
        } else {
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
                return Ok(FEATURES.get().contains(&v));
            }
            return Ok(c.values.contains(&(t.sym, v)));
        }
        // Only the crate that is tested has its tests in it.
        Ok(c.flags.contains(&t.sym) || t.sym == kw::true_ || t.sym.str() == "test" && FEATURES.get().contains(&t.sym))
    }

    // ---- Items ----

    pub fn file(&mut self) -> R<(Attrs, Vec<Item>)> {
        self.plain = true;
        let mut head = vec![];
        let mut there = true;
        while self.is(P::Pound) && self.is_ahead(1, P::Not) {
            self.at += 2;
            let g = self.group()?;
            self.attr(g, &mut head, &mut there)?;
        }
        // A file can leave itself out. Then its module is still there, with nothing in it.
        let items = self.items()?;
        if !self.done() {
            return self.fail("an item");
        }
        Ok((keep_all(head), if there { items } else { vec![] }))
    }
    pub fn items(&mut self) -> R<Vec<Item>> {
        let mut out = vec![];
        while !self.done() && !self.is(P::RBrace) {
            if self.eat(P::Semi) {
                continue;
            }
            let from = self.at;
            let (attrs, there) = self.attrs()?;
            match self.whole_item(from, attrs)? {
                Some(i) if there => out.push(i),
                Some(_) => {}
                None => return self.fail("an item"),
            }
        }
        Ok(out)
    }
    fn seen(&mut self) -> R<Seen> {
        if !self.eat_kw(kw::pub_) {
            return Ok(Seen::Here);
        }
        let by = |p: &Self, k| p.is(P::LParen) && p.is_kw_ahead(1, k);
        let seen = if by(self, kw::super_) { Seen::Above } else if by(self, kw::self_) { Seen::Here } else if by(self, kw::crate_) || by(self, kw::in_) { Seen::Crate } else { Seen::All };
        if self.is(P::LParen) && (self.is_kw_ahead(1, kw::crate_) || self.is_kw_ahead(1, kw::super_) || self.is_kw_ahead(1, kw::self_) || self.is_kw_ahead(1, kw::in_)) {
            self.group()?;
        }
        Ok(seen)
    }
    /// The name of the ABI after `extern`.
    fn abi(&mut self) -> Sym {
        if self.tok().t == T::Str { self.bump().sym } else { kw::C }
    }
    /// An item that keeps its tokens, if a derive wants to see them.
    fn whole_item(&mut self, from: usize, attrs: Attrs) -> R<Option<Item>> {
        let mut i = self.item(attrs)?;
        if let Some(i) = i.as_mut().filter(|_| attrs.iter().any(|a| a.name == kw::derive && a.toks.iter().any(|t| matches!(t.sym.str(), "FromJson" | "ToJson")))) {
            let mut all = attrs.to_vec();
            all.push(Attr { name: kw::Item, toks: keep_toks(self.since(from)) });
            i.attrs = keep_all(all);
        }
        Ok(i)
    }
    fn item(&mut self, attrs: Attrs) -> R<Option<Item>> {
        if let T::Done = self.tok().t {
            if let Node::Item(i) = node(&self.tok()) {
                self.at += 1;
                return Ok(Some(**i));
            }
        }
        let start = self.span();
        let from = self.at;
        let seen = self.seen()?;
        let t = self.tok();
        let nothing = Name { sym: kw::Empty, ctx: 0, span: start };
        let item = |name, kind| Ok(Some(Item { attrs, seen, name, kind }));
        if t.t != T::Ident {
            self.at = from;
            return Ok(None);
        }
        // What comes before `fn`.
        let mut n = 0;
        loop {
            let t = self.ahead(n);
            if t.t == T::Ident && (t.sym == kw::const_ || t.sym == kw::unsafe_ || t.sym == kw::extern_ || t.sym == kw::safe || t.sym == kw::prove) || n > 0 && t.t == T::Str {
                n += 1;
            } else {
                break;
            }
        }
        if self.is_kw_ahead(n, kw::fn_) {
            return self.function(attrs).map(|f| Some(Item { attrs, seen, name: f.name, kind: ItemKind::Fn(f) }));
        }
        match t.sym {
            kw::mod_ => {
                self.at += 1;
                let name = self.name()?;
                if self.eat(P::Semi) {
                    return item(name, ItemKind::Mod(None));
                }
                self.expect(P::LBrace)?;
                let items = self.items()?;
                self.expect(P::RBrace)?;
                item(name, ItemKind::Mod(Some(keep_all(items))))
            }
            kw::use_ => {
                self.at += 1;
                let tree = self.use_tree()?;
                self.expect(P::Semi)?;
                item(nothing, ItemKind::Use(keep(tree)))
            }
            kw::struct_ => {
                self.at += 1;
                self.structure(attrs, seen, false)
            }
            kw::union_ if self.ahead(1).t == T::Ident => {
                self.at += 1;
                self.structure(attrs, seen, true)
            }
            kw::enum_ => {
                self.at += 1;
                let name = self.name()?;
                let mut generics = self.generics()?;
                self.wheres(&mut generics)?;
                self.expect(P::LBrace)?;
                let mut variants = vec![];
                while !self.eat(P::RBrace) {
                    let (attrs, there) = self.attrs()?;
                    let name = self.name()?;
                    let fields = self.fields()?;
                    let value = if self.eat(P::Eq) { Some(self.body(|p| p.expr())?) } else { None };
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
                self.traits(attrs, seen)
            }
            kw::unsafe_ if self.is_kw_ahead(1, kw::trait_) => {
                self.at += 2;
                self.traits(attrs, seen)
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
                let was = std::mem::replace(&mut self.member, true);
                let items = self.members();
                self.member = was;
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
                let (bounds, lasts) = if self.eat(P::Colon) { self.bounds()? } else { Default::default() };
                self.wheres(&mut generics)?;
                let ty = if self.eat(P::Eq) { Some(self.ty()?) } else { None };
                self.wheres(&mut generics)?;
                self.expect(P::Semi)?;
                item(name, ItemKind::Alias(keep(Alias { generics, bounds, lasts, ty })))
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
                let abi = self.abi();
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
                let rules = self.group()?;
                if !braces {
                    self.expect(P::Semi)?;
                }
                item(name, ItemKind::MacroRules(keep_toks(rules)))
            }
            _ => {
                // A macro that makes items.
                if !is_keyword(t.sym) || t.sym == kw::crate_ {
                    let path = self.path(false)?;
                    if self.eat(P::Not) {
                        let braces = self.is(P::LBrace);
                        let toks = self.group()?;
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
    fn traits(&mut self, attrs: Attrs, seen: Seen) -> R<Option<Item>> {
        let is_unsafe = self.at > 1 && self.toks[self.at - 2].t == T::Ident && self.toks[self.at - 2].sym == kw::unsafe_;
        let name = self.name()?;
        let mut generics = self.generics()?;
        let (supers, lasts) = if self.eat(P::Colon) { self.bounds()? } else { Default::default() };
        self.wheres(&mut generics)?;
        let items = self.members()?;
        Ok(Some(Item { attrs, seen, name, kind: ItemKind::Trait(keep(Trait { is_unsafe, generics, supers, lasts, items })) }))
    }
    fn members(&mut self) -> R<Ls<Item>> {
        self.expect(P::LBrace)?;
        let items = self.items()?;
        self.expect(P::RBrace)?;
        Ok(keep_all(items))
    }
    fn structure(&mut self, attrs: Attrs, seen: Seen, is_union: bool) -> R<Option<Item>> {
        let name = self.name()?;
        let mut generics = self.generics()?;
        self.wheres(&mut generics)?;
        let fields = self.fields()?;
        self.wheres(&mut generics)?;
        if !matches!(fields, Fields::Named(_)) {
            self.expect(P::Semi)?;
        }
        Ok(Some(Item { attrs, seen, name, kind: ItemKind::Struct(keep(Struct { generics, fields, is_union })) }))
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
            let (attrs, there) = self.attrs()?;
            let seen = self.seen()?;
            let name = if named {
                let n = self.name()?;
                self.expect(P::Colon)?;
                n
            } else {
                Name { sym: unnamed_field(out.len()), ctx: 0, span: self.span() }
            };
            let ty = self.ty()?;
            if there {
                out.push(Field { attrs, seen, name, ty });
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
        let (mut is_unsafe, mut abi, mut prove) = (false, None, false);
        loop {
            match self.bump().sym {
                kw::prove => prove = true,
                kw::unsafe_ => is_unsafe = true,
                kw::extern_ => abi = Some(self.abi()),
                kw::fn_ => break,
                _ => {}
            }
        }
        let name = self.name()?;
        let mut generics = self.generics()?;
        self.expect(P::LParen)?;
        let mut params: Vec<Param> = vec![];
        let mut has_self = false;
        while !self.eat(P::RParen) {
            let (_, there) = self.attrs()?;
            let p = if params.is_empty() { self.self_param()? } else { None };
            has_self |= p.is_some();
            let p = match p {
                Some(p) => p,
                None => {
                    let pat = keep(self.pat_one()?);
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
            let (from, mut to) = (self.span(), Span(0));
            let b = self.body(|p| {
                let b = p.block()?;
                to = p.toks[p.at - 1].span;
                Ok(Expr { kind: ExprKind::Block(b, None), span: from })
            })?;
            if self.plain {
                crate::pieces::body(from, to, b);
            }
            Some(b)
        };
        let f = Fn { attrs, name, generics, params: keep_all(params), has_self, ret, body, is_unsafe, abi, parts: &[], role: Role::Plain, prove };
        Ok(keep(if contract.asks.is_empty() && contract.promises.is_empty() { f } else { contract.split(f, self.member, self.rust)? }))
    }
    fn contract(&mut self) -> R<Contract> {
        let mut c = Contract::default();
        loop {
            if self.eat_kw(kw::requires) {
                c.asks.extend(self.conditions()?);
            } else if self.eat_kw(kw::ensures) {
                let mut name = None;
                if self.eat(P::Or) {
                    name = Some(&*keep(self.pat_one()?));
                    self.expect(P::Or)?;
                }
                let from = self.at;
                self.conditions()?;
                // What was so before is worked out on its own.
                let toks = self.since(from);
                let mut called = None;
                if let Some(Pat { kind: PatKind::Bind { by_ref: None, name: n, sub: None, .. }, .. }) = name {
                    (called, name) = (Some(*n), None);
                }
                let inner = crate::contract::before(toks, called, &mut c.old);
                for (toks, _) in &c.old[c.read..] {
                    let mut p = Parser::new(toks, self.rust);
                    c.before.push((keep(p.expr()?), tokens_text(toks)));
                    if p.tok().t != T::Eof {
                        return p.fail("the end of `old`");
                    }
                }
                c.read = c.old.len();
                let mut p = Parser::new(&inner, self.rust);
                let all = p.conditions()?;
                // The parts of the result get their names once, for all of it.
                let all = if name.is_none() {
                    all
                } else {
                    let text = tokens_text(toks);
                    all.into_iter().reduce(|(a, _), (b, t)| (&*keep(Expr { kind: ExprKind::And(a, b), span: a.span }), t)).into_iter().map(|a| (a.0, text.clone())).collect()
                };
                c.promises.extend(all.into_iter().map(|w| (name, w)));
            } else {
                return Ok(c);
            }
        }
    }
    /// What has to be so, up to the body. What is joined with `&&` is looked at one by one.
    fn conditions(&mut self) -> R<Vec<(L<Expr>, String)>> {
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
    /// What is so each time that a loop comes around, as code that looks.
    fn invariant(&mut self) -> R<Vec<Stmt>> {
        let span = self.span();
        if !self.eat_kw(kw::invariant) {
            return Ok(vec![]);
        }
        crate::contract::looks(&self.conditions()?, "this loop needs", span, self.rust)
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
        let name = Name { sym: kw::self_, ctx: 0, span: t.span };
        let me = keep(Ty { kind: TyKind::SelfTy, span });
        let ty = match reference {
            Some((m, life)) => keep(Ty { kind: TyKind::Ref(m, life, me), span }),
            None if self.eat(P::Colon) => self.ty()?,
            None => me,
        };
        Ok(Some(Param { pat: keep(Pat { kind: PatKind::Bind { by_ref: None, mutable, name, sub: None }, span }), ty }))
    }
    /// Code of its own, which can declare items.
    pub fn body(&mut self, f: impl FnOnce(&mut Self) -> R<Expr>) -> R<L<Body>> {
        let outer = (std::mem::take(&mut self.blocks), std::mem::take(&mut self.inside));
        let no_struct = std::mem::replace(&mut self.no_struct, false);
        let member = std::mem::replace(&mut self.member, false);
        let expr = f(self);
        self.member = member;
        self.no_struct = no_struct;
        let blocks = std::mem::replace(&mut self.blocks, outer.0);
        self.inside = outer.1;
        Ok(keep(Body { expr: keep(expr?), blocks: keep_all(blocks) }))
    }
    /// The blocks with items in what was parsed on its own.
    pub fn take_blocks(&mut self) -> Vec<(L<Block>, Option<usize>)> {
        std::mem::take(&mut self.blocks)
    }
    fn use_tree(&mut self) -> R<UseTree> {
        let mut path = vec![];
        if self.eat(P::PathSep) {
            // Nothing before the first name: it's of a crate.
            path.push(Name { sym: kw::Empty, ctx: 0, span: self.span() });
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
            path.push(Name { sym: t.sym, ctx: t.ctx, span: t.span });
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
            name = Name { sym: t.sym, ctx: t.ctx, span: t.span };
        }
        Ok(UseTree { path: keep_all(path), kind: UseKind::One(name) })
    }

    // ---- Generics ----

    fn lifetime(&mut self) -> Option<Sym> {
        let t = self.tok();
        (t.t == T::Life).then(|| {
            self.at += 1;
            t.sym
        })
    }
    /// What each of the lifetimes that follow is shorter than.
    fn outlives(&mut self, what: Lived, out: &mut Vec<(Lived, Sym)>) {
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
                        self.outlives(Lived::Life(l), &mut outlives);
                    }
                } else if self.eat_kw(kw::const_) {
                    let name = self.name()?;
                    self.expect(P::Colon)?;
                    let ty = self.ty()?;
                    let default = if self.eat(P::Eq) { Some(self.garg()?) } else { None };
                    params.push(GParam { name, konst: Some(ty), bounds: &[], default });
                } else {
                    let name = self.name()?;
                    let (bounds, lasts) = if self.eat(P::Colon) { self.bounds()? } else { Default::default() };
                    if !lasts.is_empty() {
                        let path = keep(Path { segs: keep_all(vec![Seg { name, args: None }]), of: None, global: false, span: name.span });
                        let me = keep(Ty { kind: TyKind::Path(path), span: name.span });
                        outlives.extend(lasts.iter().map(|l| (Lived::Ty(me), *l)));
                    }
                    let default = if self.eat(P::Eq) { Some(self.garg()?) } else { None };
                    params.push(GParam { name, konst: None, bounds, default });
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
                self.outlives(Lived::Life(l), &mut outlives);
            } else {
                let lives = self.for_lifetimes()?;
                let ty = self.ty()?;
                self.expect(P::Colon)?;
                let (bounds, lasts) = self.bounds()?;
                outlives.extend(lasts.iter().map(|l| (Lived::Ty(ty), *l)));
                out.push(Where { lives, ty, bounds });
            }
            if !self.eat(P::Comma) {
                break;
            }
        }
        g.wheres = keep_all(out);
        g.outlives = keep_all(outlives);
        Ok(())
    }
    /// `for<'a>`: what follows holds for any.
    fn for_lifetimes(&mut self) -> R<Ls<Sym>> {
        if self.is_kw(kw::for_) && self.is_ahead(1, P::Lt) {
            self.at += 1;
            return Ok(self.generics()?.lives);
        }
        Ok(&[])
    }
    /// Traits, and the lifetimes among them.
    fn bounds(&mut self) -> R<(Ls<Bound>, Ls<Sym>)> {
        let (mut out, mut lasts) = (vec![], vec![]);
        loop {
            if let Some(l) = self.lifetime() {
                lasts.push(l);
            } else {
                let paren = self.eat(P::LParen);
                let maybe = self.eat(P::Question);
                let lives = self.for_lifetimes()?;
                if !(self.tok().t == T::Ident && (!is_keyword(self.tok().sym) || matches!(self.tok().sym, kw::crate_ | kw::self_ | kw::super_)) || self.is(P::PathSep) || matches!(self.tok().t, T::Done)) {
                    break;
                }
                out.push(Bound { path: self.path(false)?, maybe, lives });
                if paren {
                    self.expect(P::RParen)?;
                }
            }
            if !self.eat(P::Plus) {
                break;
            }
        }
        Ok((keep_all(out), keep_all(lasts)))
    }
    fn garg(&mut self) -> R<GArg> {
        let t = self.tok();
        let literal = matches!(t.t, T::Int | T::Char | T::Byte) || t.t == T::Ident && matches!(t.sym, kw::true_ | kw::false_) || self.is(P::Minus);
        if self.is(P::LBrace) {
            let b = self.body(|p| {
                let span = p.span();
                Ok(Expr { kind: ExprKind::Block(p.block()?, None), span })
            })?;
            return Ok(GArg::Const(b.expr));
        }
        if literal {
            return Ok(GArg::Const(keep(self.unary()?)));
        }
        if t.t == T::Done {
            if let Node::Expr(e) = node(&t) {
                self.at += 1;
                return Ok(GArg::Const(e));
            }
        }
        Ok(GArg::Ty(self.ty()?))
    }
    /// After the `<`.
    fn gargs(&mut self) -> R<L<GArgs>> {
        let (mut lives, mut args, mut binds) = (vec![], vec![], vec![]);
        while !matches!(self.tok().t, T::P(P::Gt | P::Ge)) {
            if let Some(l) = self.lifetime() {
                lives.push(l);
            } else if self.tok().t == T::Ident && (self.is_ahead(1, P::Eq) || self.is_ahead(1, P::Colon)) {
                let name = self.name()?;
                let bind = if self.eat(P::Eq) { Bind::Is(self.ty()?) } else { self.bump(); Bind::Bounds(self.bounds()?.0) };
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
    /// In an expression, arguments need `::` before them.
    pub fn path(&mut self, expr: bool) -> R<L<Path>> {
        let span = self.span();
        if let T::Done = self.tok().t {
            let of = match node(&self.tok()) {
                Node::Path(p) => {
                    self.at += 1;
                    if !self.is(P::PathSep) {
                        return Ok(p);
                    }
                    let mut segs = p.segs.to_vec();
                    while self.eat(P::PathSep) {
                        segs.push(self.seg(expr)?);
                    }
                    return Ok(keep(Path { segs: keep_all(segs), ..**p }));
                }
                Node::Ty(Ty { kind: TyKind::Path(p), .. }) => {
                    self.at += 1;
                    let mut segs = p.segs.to_vec();
                    while self.eat(P::PathSep) {
                        segs.push(self.seg(expr)?);
                    }
                    return Ok(keep(Path { segs: keep_all(segs), ..**p }));
                }
                Node::Ty(t) => t,
                _ => return self.fail("a path"),
            };
            self.at += 1;
            let mut segs = vec![];
            while self.eat(P::PathSep) {
                segs.push(self.seg(expr)?);
            }
            return Ok(keep(Path { segs: keep_all(segs), of: Some((of, 0)), global: false, span }));
        }
        let (mut segs, mut of) = (vec![], None);
        let global = self.eat(P::PathSep);
        if self.is(P::Lt) || self.is(P::Shl) {
            self.split(P::Lt, P::Shl, P::Lt);
            let ty = self.ty()?;
            if self.eat_kw(kw::as_) {
                segs = self.path(false)?.segs.to_vec();
            }
            of = Some((ty, segs.len()));
            self.close()?;
            self.expect(P::PathSep)?;
        }
        loop {
            segs.push(self.seg(expr)?);
            if !(self.is(P::PathSep) && !self.is_ahead(1, P::LBrace) && !self.is_ahead(1, P::Star)) {
                break;
            }
            self.at += 1;
        }
        Ok(keep(Path { segs: keep_all(segs), of, global, span }))
    }
    fn seg(&mut self, expr: bool) -> R<Seg> {
        let t = self.tok();
        if t.t != T::Ident || is_keyword(t.sym) && !matches!(t.sym, kw::self_ | kw::Self_ | kw::super_ | kw::crate_) {
            return self.fail("a name");
        }
        self.at += 1;
        let name = Name { sym: t.sym, ctx: t.ctx, span: t.span };
        let mut args = None;
        if expr {
            if self.is(P::PathSep) && (self.is_ahead(1, P::Lt) || self.is_ahead(1, P::Shl)) {
                self.at += 1;
                self.split(P::Lt, P::Shl, P::Lt);
                args = Some(self.gargs()?);
            }
        } else if self.is(P::Lt) || self.is(P::Shl) || self.is(P::PathSep) && (self.is_ahead(1, P::Lt) || self.is_ahead(1, P::Shl)) {
            self.eat(P::PathSep);
            self.split(P::Lt, P::Shl, P::Lt);
            args = Some(self.gargs()?);
        } else if self.is(P::LParen) && matches!(t.sym, kw::Fn | kw::FnMut | kw::FnOnce) {
            // `Fn(A) -> B` is `Fn<(A,), Output = B>`.
            let span = self.span();
            self.at += 1;
            let inputs = self.comma_until(P::RParen, |p| p.ty().map(|t| *t))?;
            let ret = if self.eat(P::Arrow) { self.ty_no_plus()? } else { keep(Ty { kind: TyKind::Tuple(&[]), span }) };
            let inputs = Ty { kind: TyKind::Tuple(keep_all(inputs)), span };
            args = Some(keep(GArgs { lives: &[], args: keep_all(vec![GArg::Ty(keep(inputs))]), binds: keep_all(vec![(Name { sym: kw::Output, ctx: 0, span }, Bind::Is(ret))]) }));
        }
        Ok(Seg { name, args })
    }

    // ---- Types ----

    pub fn ty(&mut self) -> R<L<Ty>> {
        self.ty_no_plus()
    }
    fn ty_no_plus(&mut self) -> R<L<Ty>> {
        let span = self.span();
        let t = self.tok();
        let kind = match t.t {
            T::Done => {
                if let Node::Ty(ty) = node(&t) {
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
                    let n = self.body(|p| p.expr())?.expr;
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
                let (b, l) = self.bounds()?;
                TyKind::Dyn(b, l.first().copied())
            }
            T::Ident if t.sym == kw::impl_ => {
                self.at += 1;
                let (b, l) = self.bounds()?;
                TyKind::Impl(b, l.first().copied())
            }
            T::Ident if matches!(t.sym, kw::fn_ | kw::unsafe_ | kw::extern_) || t.sym == kw::for_ => {
                let lives = self.for_lifetimes()?;
                let risky = self.eat_kw(kw::unsafe_);
                let abi = if self.eat_kw(kw::extern_) { Some(self.abi()) } else { None };
                if !self.eat_kw(kw::fn_) {
                    return self.fail("`fn`");
                }
                self.expect(P::LParen)?;
                let params = self.comma_until(P::RParen, |p| {
                    // Names are only for people.
                    if p.tok().t == T::Ident && p.is_ahead(1, P::Colon) {
                        p.at += 2;
                    }
                    p.ty().map(|t| *t)
                })?;
                let ret = if self.eat(P::Arrow) { Some(self.ty_no_plus()?) } else { None };
                TyKind::Fn(abi, keep_all(params), ret, lives, risky)
            }
            _ => TyKind::Path(self.path(false)?),
        };
        Ok(keep(Ty { kind, span }))
    }

    // ---- Patterns ----

    pub fn pat(&mut self) -> R<Pat> {
        let span = self.span();
        self.eat(P::Or);
        let first = self.pat_one()?;
        if !self.is(P::Or) {
            return Ok(first);
        }
        let mut all = vec![first];
        while self.eat(P::Or) {
            all.push(self.pat_one()?);
        }
        Ok(Pat { kind: PatKind::Or(keep_all(all)), span })
    }
    fn pat_end(&mut self) -> R<Option<L<Expr>>> {
        let t = self.tok();
        let there = matches!(t.t, T::Int | T::Float | T::Char | T::Byte | T::Done | T::P(P::Minus | P::PathSep)) || t.t == T::Ident && (!is_keyword(t.sym) || matches!(t.sym, kw::Self_ | kw::crate_ | kw::super_ | kw::self_));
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
    /// Without `|`.
    pub fn pat_one(&mut self) -> R<Pat> {
        let span = self.span();
        let t = self.tok();
        let kind = match t.t {
            T::Done => match node(&t) {
                Node::Pat(p) => {
                    self.at += 1;
                    return Ok(**p);
                }
                Node::Path(_) | Node::Ty(_) => return self.pat_path(),
                _ => return self.pat_literal(),
            },
            T::P(P::And | P::AndAnd) => {
                self.at += 1;
                let m = self.eat_kw(kw::mut_);
                let inner = Pat { kind: PatKind::Ref(keep(self.pat_one()?), m), span };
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
                let name = if self.is_kw(kw::self_) { let t = self.bump(); Name { sym: t.sym, ctx: 0, span: t.span } } else { self.name()? };
                let sub = if self.eat(P::At) { Some(keep(self.pat_one()?)) } else { None };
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
            let sub = if self.eat(P::At) { Some(keep(self.pat_one()?)) } else { None };
            // Whether it's a constant is known once names are.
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
                    let (_, there) = self.attrs()?;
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
                                fields.push((Name { sym: t.sym, ctx: t.ctx, span }, p));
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

    // ---- Statements ----

    pub fn block(&mut self) -> R<L<Block>> {
        if let T::Done = self.tok().t {
            match node(&self.tok()) {
                Node::Block(b) | Node::Expr(Expr { kind: ExprKind::Block(b, None), .. }) => {
                    self.at += 1;
                    return Ok(b);
                }
                _ => {}
            }
        }
        let span = self.span();
        self.expect(P::LBrace)?;
        let b = self.stmts(span)?;
        self.expect(P::RBrace)?;
        Ok(b)
    }
    /// Everything up to a closing brace or the end.
    pub fn stmts(&mut self, span: Span) -> R<L<Block>> {
        let no_struct = std::mem::replace(&mut self.no_struct, false);
        let (mut stmts, mut items, mut last): (Vec<Stmt>, Vec<Item>, Option<L<Expr>>) = (vec![], vec![], None);
        // Its place is only taken if it declares something.
        let place = self.blocks.len();
        self.blocks.push((keep(Block { stmts: &[], last: None, items: &[], span, end: span }), self.inside.last().copied()));
        self.inside.push(place);
        // What was left out declares nothing either.
        let mut gone = None;
        while !self.is(P::RBrace) && !self.done() {
            self.blocks.truncate(gone.unwrap_or(usize::MAX));
            let from = self.at;
            let (attrs, there) = self.attrs()?;
            gone = (!there).then_some(self.blocks.len());
            // What was left out leaves the expression before it as the last one.
            if there {
                stmts.extend(last.take().map(|e| Stmt::Expr(e, false)));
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
            if let T::Done = self.tok().t {
                if let Node::Stmt(s) = node(&self.tok()) {
                    self.at += 1;
                    match *s {
                        _ if !there => {
                            self.eat(P::Semi);
                        }
                        Stmt::Expr(e, false) if !self.eat(P::Semi) => last = Some(e),
                        Stmt::Expr(e, false) => stmts.push(Stmt::Expr(e, true)),
                        s => stmts.push(s),
                    }
                    continue;
                }
            }
            let t = self.tok();
            // A call of a macro is an expression here, and so is `unsafe {`.
            let mac = t.t == T::Ident && self.is_ahead(1, P::Not) && t.sym != kw::macro_rules;
            let block = t.t == T::Ident && matches!(t.sym, kw::unsafe_ | kw::const_) && self.is_ahead(1, P::LBrace);
            if t.t == T::Ident && !mac && !block && (is_keyword(t.sym) && !matches!(t.sym, kw::crate_ | kw::self_ | kw::Self_ | kw::super_) || t.sym == kw::macro_rules) || matches!(t.t, T::Done) {
                if let Some(i) = self.whole_item(from, attrs)? {
                    if there {
                        items.push(i);
                    }
                    continue;
                }
            }
            let e = self.stmt_expr()?;
            let e = keep(e);
            // This one declares something.
            if let ExprKind::Macro(path, toks) = e.kind {
                if path.segs.last().is_some_and(|s| s.name.sym.str() == "thread_local") {
                    let toks = crate::mac::thread_locals(toks)?;
                    let was = (std::mem::replace(&mut self.toks, toks), std::mem::replace(&mut self.at, 0), std::mem::replace(&mut self.plain, false));
                    let more = self.items();
                    (self.toks, self.at, self.plain) = was;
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
            } else if self.is(P::RBrace) || self.done() || ends_itself(e) {
                if there {
                    last = Some(e);
                }
            } else {
                return self.fail("`;` or `}`");
            }
        }
        self.blocks.truncate(gone.unwrap_or(usize::MAX));
        let end = self.span();
        self.inside.pop();
        self.no_struct = no_struct;
        let b = keep(Block { stmts: keep_all(stmts), last, items: keep_all(items), span, end });
        self.blocks[place].0 = b;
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

    // ---- Expressions ----

    pub fn expr(&mut self) -> R<Expr> {
        self.assign()
    }
    fn cond(&mut self) -> R<Expr> {
        let was = std::mem::replace(&mut self.no_struct, true);
        let e = self.expr();
        self.no_struct = was;
        e
    }
    fn free<X>(&mut self, f: impl FnOnce(&mut Self) -> R<X>) -> R<X> {
        let was = std::mem::replace(&mut self.no_struct, false);
        let e = f(self);
        self.no_struct = was;
        e
    }
    fn assign(&mut self) -> R<Expr> {
        let span = self.span();
        let left = self.range()?;
        let op_span = self.span();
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
            // `>>` comes as two, because it also ends types.
            T::P(P::Gt) if self.is_ahead(1, P::Ge) => {
                self.at += 1;
                BinOp::Shr
            }
            _ => return Ok(left),
        };
        let _ = op_span;
        self.at += 1;
        let right = self.assign()?;
        Ok(Expr { kind: ExprKind::AssignOp(op, keep(left), keep(right)), span })
    }
    /// Whether an expression can begin here.
    fn begins(&self) -> bool {
        match self.tok().t {
            T::P(P::LBrace) => !self.no_struct,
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
        let to = if self.begins() { Some(keep(self.binary(0)?)) } else { None };
        Ok(Expr { kind: ExprKind::Range(from.map(|e| &*keep(e)), to, closed), span })
    }
    fn binary(&mut self, least: u8) -> R<Expr> {
        let left = self.unary()?;
        self.binary_from(left, least)
    }
    fn binary_from(&mut self, mut left: Expr, least: u8) -> R<Expr> {
        loop {
            let span = self.span();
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
                P::AndAnd => (2, None),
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
            // The place of the operator, because that is where an overflow is.
            let _ = span;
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
            T::Ident if self.tok().sym == kw::move_ || self.is_kw(kw::static_) => return self.closure(),
            T::Ident => match self.tok().sym {
                kw::return_ => {
                    self.at += 1;
                    let e = if self.begins() { Some(keep(self.expr()?)) } else { None };
                    ExprKind::Return(e)
                }
                kw::break_ => {
                    self.at += 1;
                    let label = self.label();
                    let e = if self.begins() { Some(keep(self.expr()?)) } else { None };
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
                    // It ends before `&&`.
                    let was = std::mem::replace(&mut self.no_struct, true);
                    let e = self.binary(3)?;
                    self.no_struct = was;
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
            Name { sym: t.sym, ctx: t.ctx, span: t.span }
        })
    }
    fn closure(&mut self) -> R<Expr> {
        let span = self.span();
        let moves = self.eat_kw(kw::move_);
        let mut params = vec![];
        if !self.eat(P::OrOr) {
            self.expect(P::Or)?;
            while !self.eat(P::Or) {
                let pat = keep(self.pat_one()?);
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
                        // `x.0.1` can come as one number.
                        for part in t.sym.str().split('.') {
                            e = Expr { kind: ExprKind::Field(keep(e), Name { sym: sym(part), ctx: 0, span }), span: e.span };
                        }
                        continue;
                    }
                    let s = self.seg(true)?;
                    if self.eat(P::LParen) {
                        let args = self.free(|p| p.comma_until(P::RParen, |p| p.expr()))?;
                        // The place of a call is that of its name.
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
            T::Done => match node(&t) {
                Node::Expr(e) => {
                    self.at += 1;
                    ExprKind::Paren(e)
                }
                Node::Block(b) => {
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
                        let n = p.expr()?;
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
                self.attrs()?;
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
                            let (_, there) = p.attrs()?;
                            let pat = keep(p.pat()?);
                            let guard = if p.eat_kw(kw::if_) { Some(keep(p.expr()?)) } else { None };
                            p.expect(P::FatArrow)?;
                            let body = p.stmt_expr()?;
                            let body = keep(body);
                            if there {
                                arms.push(Arm { pat, guard: guard.map(|g| &*g), body });
                            }
                            if !p.eat(P::Comma) && !p.is(P::RBrace) && !ends_itself(body) {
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
                    ExprKind::Const(self.body(|p| {
                        let span = p.span();
                        Ok(Expr { kind: ExprKind::Block(p.block()?, None), span })
                    })?)
                }
                kw::loop_ | kw::while_ | kw::for_ => return self.labelled(None),
                kw::Under => {
                    self.at += 1;
                    ExprKind::Under
                }
                kw::move_ | kw::return_ | kw::break_ | kw::continue_ => return self.unary(),
                _ => return self.path_expr(),
            },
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
                let looks = self.invariant()?;
                ExprKind::Loop(before(looks, self.block()?), label)
            }
            kw::while_ => {
                self.at += 1;
                let mut c = self.cond()?;
                let looks = self.invariant()?;
                if !looks.is_empty() {
                    let yes = keep(Expr { kind: ExprKind::Lit(Lit::Bool(true)), span });
                    let looks = keep(Block { stmts: keep_all(looks), last: Some(yes), items: &[], span, end: span });
                    c = Expr { kind: ExprKind::And(keep(Expr { kind: ExprKind::Block(looks, None), span }), keep(c)), span };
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
                let looks = self.invariant()?;
                ExprKind::For(keep(pat), keep(of), before(looks, self.block()?), label)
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
            let toks = self.group()?;
            return Ok(Expr { kind: ExprKind::Macro(path, keep_toks(toks)), span });
        }
        if self.is(P::LBrace) && !self.no_struct && self.is_struct() {
            self.at += 1;
            let (mut fields, mut base) = (vec![], None);
            while !self.eat(P::RBrace) {
                let (_, there) = self.attrs()?;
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
                let name = Name { sym: t.sym, ctx: t.ctx, span: t.span };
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
    /// Whether the brace here belongs to the path before it.
    fn is_struct(&self) -> bool {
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
    /// Go on where another parser of the same tokens is.
    pub fn take_rest(&mut self, other: Parser<'t>) {
        self.toks = other.rest();
        self.at = 0;
        self.blocks.extend(other.blocks);
    }
    pub fn one_item(&mut self) -> R<Vec<Item>> {
        let from = self.at;
        let (attrs, there) = self.attrs()?;
        Ok(self.whole_item(from, attrs)?.filter(|_| there).into_iter().collect())
    }
}

/// Whether no semicolon has to follow it.
pub fn ends_itself(e: &Expr) -> bool {
    match e.kind {
        ExprKind::Block(..) | ExprKind::Unsafe(_) | ExprKind::Const(_) | ExprKind::If(..) | ExprKind::Match(..) | ExprKind::Loop(..) | ExprKind::While(..) | ExprKind::For(..) => true,
        ExprKind::Macro(..) => true,
        _ => false,
    }
}

fn has_let(e: &Expr) -> bool {
    match e.kind {
        ExprKind::Let(..) => true,
        ExprKind::And(a, b) => has_let(a) || has_let(b),
        _ => false,
    }
}
/// A block that does these first.
fn before(first: Vec<Stmt>, b: L<Block>) -> L<Block> {
    if first.is_empty() { b } else { keep(Block { stmts: keep_all(first.into_iter().chain(b.stmts.iter().copied()).collect()), ..*b }) }
}
