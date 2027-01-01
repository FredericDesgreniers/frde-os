use crate::{
    ast::*,
    lex::{lex, Token, P, T},
    parse::{given, ParsedNode, Parser, R},
    util::*,
};
use std::{
    fmt::Write,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    sync::RwLock,
};

#[derive(Debug, Clone)]
enum Tree {
    Tok(Token),
    Group(P, Vec<Tree>, Token),
    Var(Sym, Sym),
    Repeat(Vec<Tree>, Option<Token>, P),
}

pub struct Macro {
    rules: Vec<(Vec<Tree>, Vec<Tree>)>,
    pub dollar_crate: u32,
    pub rust: bool,
}

struct Expansion {
    dollar_crate: u32,
    of_the_words_before: u32,
}
static EXPANSIONS: RwLock<Vec<Expansion>> = RwLock::new(Vec::new());
pub fn dollar_crate_in(expansion: u32) -> u32 {
    EXPANSIONS.read().unwrap()[expansion as usize].dollar_crate
}
pub fn expansion_of_the_words_before(expansion: u32) -> u32 {
    EXPANSIONS.read().unwrap()[expansion as usize].of_the_words_before
}
fn new_expansion(dollar_crate: u32, of_the_words_before: u32) -> u32 {
    let mut all = EXPANSIONS.write().unwrap();
    if all.is_empty() {
        let outside_of_any = Expansion { dollar_crate: 0, of_the_words_before: 0 };
        all.push(outside_of_any);
    }
    all.push(Expansion { dollar_crate, of_the_words_before });
    all.len() as u32 - 1
}

fn closing(p: P) -> P {
    match p {
        P::LParen => P::RParen,
        P::LBrack => P::RBrack,
        _ => P::RBrace,
    }
}
fn name_in_a_macro(p: &mut Parser) -> R<Token> {
    if p.tok().t == T::Ident { Ok(p.bump()) } else { p.fail("a name") }
}
fn trees(p: &mut Parser, end: Option<P>, pattern: bool) -> R<Vec<Tree>> {
    let mut out = vec![];
    loop {
        if p.done() || end.is_some_and(|e| p.is(e)) {
            return Ok(out);
        }
        let t = p.bump();
        match t.t {
            T::P(open @ (P::LParen | P::LBrack | P::LBrace)) => {
                let inside = trees(p, Some(closing(open)), pattern)?;
                p.expect(closing(open))?;
                out.push(Tree::Group(open, inside, t));
            }
            T::P(P::Dollar) => {
                if p.eat(P::LParen) {
                    let inside = trees(p, Some(P::RParen), pattern)?;
                    p.expect(P::RParen)?;
                    let mut sep = None;
                    if !matches!(p.tok().t, T::P(P::Star | P::Plus | P::Question) | T::AlreadyParsed) {
                        sep = Some(p.bump());
                    }
                    let T::P(op @ (P::Star | P::Plus | P::Question)) = p.tok().t else { return p.fail("`*`, `+` or `?`") };
                    p.bump();
                    out.push(Tree::Repeat(inside, sep, op));
                } else {
                    let name = name_in_a_macro(p)?;
                    if name.sym == kw::crate_ {
                        out.push(Tree::Tok(Token { sym: kw::Dollar, ..name }));
                    } else if pattern {
                        p.expect(P::Colon)?;
                        out.push(Tree::Var(name.sym, name_in_a_macro(p)?.sym));
                    } else {
                        out.push(Tree::Var(name.sym, kw::Empty));
                    }
                }
            }
            _ => out.push(Tree::Tok(t)),
        }
    }
}

pub fn declare(toks: Ls<Token>, dollar_crate: u32, rust: bool) -> R<Macro> {
    let mut p = Parser::new(toks, rust);
    let mut rules = vec![];
    while !p.done() {
        let pattern = trees(&mut Parser::new(p.inside_brackets()?, rust), None, true)?;
        p.expect(P::FatArrow)?;
        let body = trees(&mut Parser::new(p.inside_brackets()?, rust), None, false)?;
        rules.push((pattern, body));
        if !p.eat(P::Semi) {
            break;
        }
    }
    Ok(Macro { rules, dollar_crate, rust })
}

#[derive(Clone, Debug)]
enum Bound {
    Toks(Vec<Token>),
    Each(Vec<Binds>),
}
type Binds = Vec<(Sym, Bound)>;

fn same(a: &Token, b: &Token) -> bool {
    a.t == b.t && a.sym == b.sym
}
fn vars(of: &[Tree], out: &mut Vec<Sym>) {
    for t in of {
        match t {
            Tree::Var(n, _) => out.push(*n),
            Tree::Group(_, inside, _) | Tree::Repeat(inside, ..) => vars(inside, out),
            Tree::Tok(_) => {}
        }
    }
}
fn fits(of: &[Tree], p: &mut Parser, binds: &mut Binds) -> R<()> {
    let fail = || Err(crate::parse::Fail);
    for t in of {
        match t {
            Tree::Tok(want) => {
                if !same(want, &p.tok()) {
                    return fail();
                }
                p.bump();
            }
            Tree::Group(open, inside, _) => {
                if !p.is(*open) {
                    return fail();
                }
                let mut q = Parser::new(p.inside_brackets()?, p.rust);
                fits(inside, &mut q, binds)?;
                if !q.done() {
                    return fail();
                }
            }
            Tree::Var(name, kind) => {
                let toks = fragment(p, *kind)?;
                binds.push((*name, Bound::Toks(toks)));
            }
            Tree::Repeat(inside, sep, op) => {
                let mut all = vec![];
                loop {
                    if p.done() && !inside.is_empty() || *op == P::Question && all.len() == 1 {
                        break;
                    }
                    let from = p.place();
                    if !all.is_empty() {
                        if let Some(s) = sep {
                            if !same(s, &p.tok()) {
                                break;
                            }
                            p.bump();
                        }
                    }
                    let mut one = vec![];
                    let mut q = Parser::new(p.rest(), p.rust);
                    let before = q.rest().len();
                    if fits(inside, &mut q, &mut one).is_err() || q.rest().len() == before {
                        p.back(from);
                        break;
                    }
                    p.go_on_where_it_is(q);
                    all.push(one);
                }
                if *op == P::Plus && all.is_empty() {
                    return fail();
                }
                let mut names = vec![];
                vars(inside, &mut names);
                for name in names {
                    let each = all.iter().map(|o| o.iter().filter(|(k, _)| *k == name).cloned().collect()).collect();
                    binds.push((name, Bound::Each(each)));
                }
            }
        }
    }
    Ok(())
}
fn fragment(p: &mut Parser, kind: Sym) -> R<Vec<Token>> {
    let t = p.tok();
    let span = t.span;
    let fail = || Err(crate::parse::Fail);
    if t.t == T::Eof && kind.str() != "vis" {
        return fail();
    }
    let from = p.place();
    let node = match kind.str() {
        "tt" => {
            let rest = p.rest();
            p.skip_tree()?;
            return Ok(rest[..rest.len() - p.rest().len()].to_vec());
        }
        "ident" => {
            if t.t != T::Ident || t.sym == kw::Under {
                return fail();
            }
            return Ok(vec![p.bump()]);
        }
        "lifetime" => {
            if t.t != T::Life {
                return fail();
            }
            return Ok(vec![p.bump()]);
        }
        "literal" => {
            let minus = p.is(P::Minus);
            let mut out = vec![];
            if minus {
                out.push(p.bump());
            }
            let t = p.bump();
            if !matches!(t.t, T::Int | T::Float | T::Str | T::ByteStr | T::CStr | T::Char | T::Byte) && !(t.t == T::Ident && matches!(t.sym, kw::true_ | kw::false_)) {
                return fail();
            }
            out.push(t);
            return Ok(out);
        }
        "vis" => {
            if p.eat_kw(kw::pub_) && p.is(P::LParen) {
                p.inside_brackets()?;
            }
            return Ok(p.since(from).to_vec());
        }
        "meta" => {
            p.path(false)?;
            if p.is(P::LParen) || p.is(P::LBrack) || p.is(P::LBrace) {
                p.inside_brackets()?;
            } else if p.eat(P::Eq) {
                p.expr()?;
            }
            return Ok(p.since(from).to_vec());
        }
        "expr" | "expr_2021" => {
            if matches!(t.t, T::Int | T::Str | T::Char) {
                let mut q = Parser::new(&p.rest()[1..], p.rust);
                if q.done() || q.eat(P::Comma) || q.eat(P::Semi) {
                    return Ok(vec![p.bump()]);
                }
            }
            ParsedNode::Expr(keep(p.expr()?))
        }
        "ty" => ParsedNode::Ty(p.ty()?),
        "pat" => ParsedNode::Pat(keep(p.pat()?)),
        "pat_param" => ParsedNode::Pat(keep(p.pat_without_or()?)),
        "path" => ParsedNode::Path(p.path(false)?),
        "block" => ParsedNode::Block(p.block()?),
        "stmt" => ParsedNode::Stmt(Stmt::Expr(keep(p.expr()?), false)),
        "item" => {
            let mut one = p.one_item()?;
            let Some(i) = one.pop() else { return fail() };
            ParsedNode::Item(keep(i))
        }
        _ => return fail(),
    };
    Ok(vec![node.token_with_what_was_written(span, crate::parse::keep_toks(p.since(from)))])
}

struct WordsOfOneExpansion {
    dollar_crate: u32,
    now_by_before: Vec<(u32, u32)>,
}
impl WordsOfOneExpansion {
    fn now(&mut self, before: u32) -> u32 {
        if before == ONLY_THE_COMPILER_WROTE_IT {
            return before;
        }
        if let Some((_, now)) = self.now_by_before.iter().find(|c| c.0 == before) {
            return *now;
        }
        let now = new_expansion(self.dollar_crate, before);
        self.now_by_before.push((before, now));
        now
    }
    fn token(&mut self, of: &Token, span: Span) -> Token {
        // WHY: the expansion of what was parsed is half of its address.
        let expansion = if of.t == T::AlreadyParsed { of.expansion } else { self.now(of.expansion) };
        Token { expansion, span, ..*of }
    }
}
fn write_out(of: &[Tree], binds: &[&Binds], words: &mut WordsOfOneExpansion, span: Span, out: &mut Vec<Token>) -> Result<(), String> {
    let find = |name: Sym| binds.iter().rev().find_map(|b| b.iter().find(|(k, _)| *k == name).map(|(_, v)| v));
    for t in of {
        match t {
            Tree::Tok(t) => out.push(words.token(t, span)),
            Tree::Group(open, inside, _) => {
                out.push(Token { t: T::P(*open), sym: Sym::default(), expansion: 0, span });
                write_out(inside, binds, words, span, out)?;
                out.push(Token { t: T::P(closing(*open)), sym: Sym::default(), expansion: 0, span });
            }
            Tree::Var(name, _) => match find(*name) {
                Some(Bound::Toks(t)) => out.extend(t),
                Some(Bound::Each(_)) => return Err(format!("`${name}` repeats, but isn't in a repetition here")),
                None => {
                    out.push(Token { t: T::P(P::Dollar), sym: Sym::default(), expansion: 0, span });
                    out.push(Token { t: T::Ident, sym: *name, expansion: words.now(0), span });
                }
            },
            Tree::Repeat(inside, sep, _) => {
                let mut names = vec![];
                vars(inside, &mut names);
                let lists: Vec<&Vec<Binds>> = names.iter().filter_map(|n| if let Some(Bound::Each(e)) = find(*n) { Some(e) } else { None }).collect();
                let Some(n) = lists.iter().map(|l| l.len()).max() else { return Err("nothing in this repetition repeats".into()) };
                if lists.iter().any(|l| l.len() != n) {
                    return Err("these don't repeat equally often".into());
                }
                for i in 0..n {
                    if let (true, Some(s)) = (i > 0, sep) {
                        out.push(words.token(s, span));
                    }
                    let mut now = binds.to_vec();
                    now.extend(lists.iter().map(|l| &l[i]));
                    write_out(inside, &now, words, span, out)?;
                }
            }
        }
    }
    Ok(())
}

pub fn expand(m: &Macro, toks: &[Token], span: Span) -> R<Vec<Token>> {
    let binds = quietly(|| {
        m.rules.iter().find_map(|(pattern, body)| {
            let mut p = Parser::new(toks, m.rust);
            let mut binds = vec![];
            (fits(pattern, &mut p, &mut binds).is_ok() && p.done()).then_some((binds, body))
        })
    });
    let Some((binds, body)) = binds else {
        error(span, "no rule of this macro fits what it's given");
        return Err(crate::parse::Fail);
    };
    let mut out = Vec::with_capacity(64);
    if let Err(e) = write_out(body, &[&binds], &mut WordsOfOneExpansion { dollar_crate: m.dollar_crate, now_by_before: vec![] }, span, &mut out) {
        error(span, e);
        return Err(crate::parse::Fail);
    }
    Ok(out)
}

pub fn statics_to_values_for_each_thread(toks: Ls<Token>) -> R<Ls<Token>> {
    let text = |s: &str| keep_all(File0::lex(s.into()).into_iter().filter(|t| t.t != T::Eof).collect::<Vec<_>>());
    let mut out = vec![];
    let mut rest = toks;
    while !rest.is_empty() {
        let is = |t: &Token, p: P| t.t == T::P(p);
        let mut deep = 0;
        let mut find_outside_of_brackets = |from: usize, p: P| {
            (from..rest.len()).find(|i| {
                let t = &rest[*i];
                if deep == 0 && is(t, p) {
                    return true;
                }
                match t.t {
                    T::P(P::LParen | P::LBrack | P::LBrace) => deep += 1,
                    T::P(P::RParen | P::RBrack | P::RBrace) => deep -= 1,
                    _ => {}
                }
                false
            })
        };
        let colon = find_outside_of_brackets(0, P::Colon).ok_or(crate::parse::Fail)?;
        let eq = find_outside_of_brackets(colon, P::Eq).ok_or(crate::parse::Fail)?;
        let end = find_outside_of_brackets(eq, P::Semi).unwrap_or(rest.len());
        out.extend_from_slice(&rest[..=colon]);
        out.extend_from_slice(text("::core::thread::LocalKey<"));
        let ty = &rest[colon + 1..eq];
        out.extend_from_slice(ty);
        out.extend_from_slice(text("> = { fn make() -> "));
        out.extend_from_slice(ty);
        out.extend_from_slice(text("{"));
        let v = &rest[eq + 1..end];
        let v = if v.first().is_some_and(|t| t.t == T::Ident && t.sym == kw::const_) { &v[1..] } else { v };
        out.extend_from_slice(v);
        out.extend_from_slice(text("} ::core::thread::LocalKey::new(make) };"));
        rest = &rest[(end + 1).min(rest.len())..];
    }
    Ok(keep_all(out))
}

fn expr(kind: ExprKind, span: Span) -> L<Expr> {
    keep(Expr { kind, span })
}
pub fn path_in_std_as_expr(names: &[&str], span: Span) -> L<Expr> {
    expr(ExprKind::Path(path_in_std(names, span)), span)
}
pub fn path_in_std(names: &[&str], span: Span) -> L<Path> {
    let segs = std::iter::once(&"core").chain(names).map(|n| Seg { name: Name { sym: sym(n), expansion: 0, span }, args: None }).collect();
    keep(Path { segs: keep_all(segs), of: None, global: true, span })
}
fn call(names: &[&str], args: Vec<Expr>, span: Span) -> Expr {
    Expr { kind: ExprKind::Call(path_in_std_as_expr(names, span), keep_all(args)), span }
}
fn local(name: &str, span: Span) -> Name {
    Name { sym: sym(name), expansion: ONLY_THE_COMPILER_WROTE_IT, span }
}
fn local_expr(name: &str, span: Span) -> L<Expr> {
    let seg = Seg { name: local(name, span), args: None };
    expr(ExprKind::Path(keep(Path { segs: keep_all(vec![seg]), of: None, global: false, span })), span)
}
fn text(s: &str, span: Span) -> Expr {
    Expr { kind: ExprKind::Lit(Lit::Str(sym(s))), span }
}
fn int(n: u128, span: Span) -> Expr {
    Expr { kind: ExprKind::Lit(Lit::Int(n, kw::Empty)), span }
}
fn block(e: L<Expr>) -> L<Block> {
    keep(Block { stmts: &[], value: Some(e), items: &[], span: e.span, end: e.span })
}

fn text_known_while_compiling(e: &Expr) -> Option<Sym> {
    match e.kind {
        ExprKind::Lit(Lit::Str(s)) => Some(s),
        ExprKind::Lit(Lit::Int(n, _)) => Some(sym(&n.to_string())),
        ExprKind::Lit(Lit::Char(c)) => Some(sym(&char::from_u32(c)?.to_string())),
        ExprKind::Lit(Lit::Bool(b)) => Some(sym(if b { "true" } else { "false" })),
        ExprKind::Lit(Lit::Float(d, _)) => Some(d),
        ExprKind::Paren(e) => text_known_while_compiling(e),
        ExprKind::Macro(p, toks) => text_known_while_compiling(&builtin(p.segs.last()?.name.sym, toks, e.span, true)?.ok()?),
        _ => None,
    }
}
fn beside(span: Span, path: &str) -> std::path::PathBuf {
    let here = file_of(span).map_or("", |f| &f.path);
    std::path::Path::new(here).parent().unwrap_or(std::path::Path::new("")).join(path)
}

pub static ENV: RwLock<Vec<(String, String)>> = RwLock::new(Vec::new());

pub static DEBUG_ASSERTS_ARE_ON: AtomicBool = AtomicBool::new(false);
pub fn builtin(name: Sym, toks: Ls<Token>, span: Span, rust: bool) -> Option<R<Expr>> {
    let mut p = Parser::new(toks, rust);
    let args = |p: &mut Parser| -> R<Vec<Expr>> {
        let mut out = vec![];
        while !p.done() {
            out.push(p.expr()?);
            if !p.eat(P::Comma) && !p.done() {
                return p.fail("`,`");
            }
        }
        Ok(out)
    };
    let place = || {
        let (file, line, _) = span.place();
        crate::noted::asked_in_which_line_it_is(span);
        [text(short(file), span), int(line as u128, span)]
    };
    let panic = |message: Expr| call(&["rt", "panic_at"], [vec![message], place().to_vec()].concat(), span);
    let not = |c: Expr| expr(ExprKind::Not(expr(ExprKind::Paren(keep(c)), span)), span);
    let when = |c: L<Expr>, then: Expr| Expr { kind: ExprKind::If(c, keep(Block { stmts: keep_all(vec![Stmt::Expr(keep(then), true)]), value: None, items: &[], span, end: span }), None), span };
    // WHY: a block of its own, so what is only used in there goes away before what is around it goes on.
    let steps = |first: Stmt, value| Expr { kind: ExprKind::Block(keep(Block { stmts: keep_all(vec![first]), value, items: &[], span, end: span }), None), span };
    let dropping_its_temporaries_first = |e: Expr| steps(Stmt::Expr(keep(e), true), None);
    let bind = |n| Pat { kind: PatKind::Bind { by_ref: None, mutable: false, name: local(n, span), sub: None }, span };
    let mut out = || -> R<Option<Expr>> {
        Ok(Some(match name.str() {
            "format_args" => format(&mut p, span, false)?,
            "format" => {
                let f = format(&mut p, span, false)?;
                let made = Stmt::Let { pat: keep(bind("made")), ty: None, init: Some(keep(call(&["fmt", "format"], vec![f], span))), els: None, span };
                steps(made, Some(local_expr("made", span)))
            }
            "print" | "println" | "eprint" | "eprintln" => {
                let f = format(&mut p, span, name.str().ends_with("ln"))?;
                dropping_its_temporaries_first(call(&["io", if name.str().starts_with('e') { "eprint_args" } else { "print_args" }], vec![f], span))
            }
            "dbg" => {
                let from = p.place();
                let e = p.expr()?;
                let said = tokens_text(p.since(from));
                p.eat(P::Comma);
                let [file, line] = place();
                let v = local_expr("value", span);
                let say = call(&["io", "say_value"], vec![file, line, text(&said, span), Expr { kind: ExprKind::Ref(false, v), span }], span);
                let body = keep(steps(Stmt::Expr(keep(say), true), Some(v)));
                Expr { kind: ExprKind::Match(keep(e), keep_all(vec![Arm { pat: keep(bind("value")), guard: None, body }])), span }
            }
            "write" | "writeln" => {
                let to = p.expr()?;
                if !p.eat(P::Comma) && !p.done() {
                    return p.fail("`,`");
                }
                let f = format(&mut p, span, name.str() == "writeln")?;
                let seg = keep(Seg { name: Name { sym: sym("write_fmt"), expansion: 0, span }, args: None });
                Expr { kind: ExprKind::Method(keep(to), seg, keep_all(vec![f])), span }
            }
            "panic" | "todo" | "unimplemented" | "unreachable" => {
                let message = if p.done() {
                    let m = match name.str() {
                        "panic" => "explicit panic",
                        "unreachable" => "internal error: entered unreachable code",
                        _ => "not implemented",
                    };
                    Expr { kind: ExprKind::Format(keep_all(vec![FormatPiece::Text(sym(m))]), &[]), span }
                } else {
                    format(&mut p, span, false)?
                };
                panic(message)
            }
            n if n.starts_with("debug_assert") && !DEBUG_ASSERTS_ARE_ON.load(Relaxed) => Expr { kind: ExprKind::Tuple(&[]), span },
            "assert" | "debug_assert" => {
                let from = p.place();
                let c = p.expr()?;
                let said = p.since(from);
                p.eat(P::Comma);
                let message = if p.done() {
                    Expr { kind: ExprKind::Format(keep_all(vec![FormatPiece::Text(sym(&format!("assertion failed: {}", tokens_text(said))))]), &[]), span }
                } else {
                    format(&mut p, span, false)?
                };
                when(not(c), panic(message))
            }
            "assert_eq" | "assert_ne" | "debug_assert_eq" | "debug_assert_ne" => {
                let a = p.expr()?;
                p.expect(P::Comma)?;
                let b = p.expr()?;
                p.eat(P::Comma);
                let message = if p.done() { None } else { Some(format(&mut p, span, false)?) };
                let equal = name.str().ends_with("eq");
                let (l, r) = (local_expr("left", span), local_expr("right", span));
                let star = |e| expr(ExprKind::Deref(e), span);
                let same = Expr { kind: ExprKind::Bin(BinOp::Eq, star(l), star(r)), span };
                let c = if equal { not(same) } else { keep(same) };
                let mut given = vec![text(if equal { "==" } else { "!=" }, span), *l, *r];
                given.push(match message {
                    Some(m) => Expr { kind: ExprKind::Call(path_in_std_as_expr(&["option", "Option", "Some"], span), keep_all(vec![m])), span },
                    None => *path_in_std_as_expr(&["option", "Option", "None"], span),
                });
                given.extend(place());
                let refer = |e: Expr| Expr { kind: ExprKind::Ref(false, keep(e)), span };
                let arm = Arm { pat: keep(Pat { kind: PatKind::Tuple(keep_all(vec![bind("left"), bind("right")])), span }), guard: None, body: keep(when(c, call(&["rt", "assert_failed"], given, span))) };
                dropping_its_temporaries_first(Expr { kind: ExprKind::Match(expr(ExprKind::Tuple(keep_all(vec![refer(a), refer(b)])), span), keep_all(vec![arm])), span })
            }
            "matches" => {
                let e = p.expr()?;
                p.expect(P::Comma)?;
                let pat = keep(p.pat()?);
                let guard = if p.eat_kw(kw::if_) { Some(&*keep(p.expr()?)) } else { None };
                p.eat(P::Comma);
                let is = |b| expr(ExprKind::Lit(Lit::Bool(b)), span);
                let wild = keep(Pat { kind: PatKind::Wild, span });
                Expr { kind: ExprKind::Match(keep(e), keep_all(vec![Arm { pat, guard, body: is(true) }, Arm { pat: wild, guard: None, body: is(false) }])), span }
            }
            "asm" => {
                let t = p.bump();
                let takes_and_gives_nothing = t.t == T::Str && matches!(t.sym.str(), "cli" | "sti" | "hlt");
                if !takes_and_gives_nothing || !p.done() {
                    return p.fail("`cli`, `sti` or `hlt`");
                }
                call(&["arch", &format!("x86_{}", t.sym)], vec![], span)
            }
            "vec" => {
                if p.done() {
                    call(&["vec", "Vec", "new"], vec![], span)
                } else {
                    let first = p.expr()?;
                    if p.eat(P::Semi) {
                        let n = p.expr()?;
                        call(&["vec", "from_elem"], vec![first, n], span)
                    } else {
                        p.eat(P::Comma);
                        let mut all = vec![first];
                        all.extend(args(&mut p)?);
                        call(&["vec", "from_array"], vec![Expr { kind: ExprKind::Array(keep_all(all)), span }], span)
                    }
                }
            }
            "include" => {
                let e = p.expr()?;
                let Some(path) = text_known_while_compiling(&e) else { return p.fail("the name of a file") };
                let path = beside(span, path.str());
                let Ok(source) = std::fs::read_to_string(&path) else {
                    error(span, format!("can't read {}", path.display()));
                    return Err(crate::parse::Fail);
                };
                crate::noted::included(&path, source.as_bytes(), true);
                let f = add_file(&path.display().to_string(), source);
                Parser::new(keep_all(lex(f)), rust).expr()?
            }
            "include_str" | "include_bytes" => {
                let e = p.expr()?;
                let Some(path) = text_known_while_compiling(&e) else { return p.fail("the name of a file") };
                let path = beside(span, path.str());
                let Ok(bytes) = std::fs::read(&path) else {
                    error(span, format!("can't read {}", path.display()));
                    return Err(crate::parse::Fail);
                };
                crate::noted::included(&path, &bytes, false);
                if name.str() == "include_str" {
                    text(&String::from_utf8_lossy(&bytes), span)
                } else {
                    Expr { kind: ExprKind::Lit(Lit::ByteStr(sym(&bytes.iter().map(|b| *b as char).collect::<String>()))), span }
                }
            }
            "env" | "option_env" => {
                let e = p.expr()?;
                let key = text_known_while_compiling(&e).unwrap_or_default();
                let own = ENV.read().unwrap().iter().find(|(k, _)| k == key.str()).map(|(_, v)| v.clone());
                let value = own.or_else(|| std::env::var(key.str()).ok());
                crate::noted::asked_of_the_environment(key.str(), value.as_deref());
                match value {
                    Some(v) if name.str() == "env" => text(&v, span),
                    Some(v) => call(&["option", "Option", "Some"], vec![text(&v, span)], span),
                    None if name.str() == "env" => {
                        error(span, format!("{key} is not set"));
                        return Err(crate::parse::Fail);
                    }
                    None => *path_in_std_as_expr(&["option", "Option", "None"], span),
                }
            }
            "concat" => {
                let mut out = String::new();
                for e in args(&mut p)? {
                    let Some(t) = text_known_while_compiling(&e) else { return p.fail("text that is known now") };
                    out.push_str(t.str());
                }
                text(&out, span)
            }
            "stringify" => text(&tokens_text(toks), span),
            "cfg" => {
                let yes = p.condition()?;
                Expr { kind: ExprKind::Lit(Lit::Bool(yes)), span }
            }
            "file" => place()[0],
            "line" | "column" => {
                crate::noted::asked_in_which_line_it_is(span);
                let (_, line, column) = span.place();
                int(if name.str() == "line" { line } else { column } as u128, span)
            }
            "module_path" => text("", span),
            "compile_error" => {
                let e = p.expr()?;
                error(span, text_known_while_compiling(&e).unwrap_or_default().str());
                return Err(crate::parse::Fail);
            }
            _ => return Ok(None),
        }))
    };
    out().transpose().map(|r| r.map(|e| if let ExprKind::If(..) = e.kind { Expr { kind: ExprKind::Block(block(keep(e)), None), span } } else { e }))
}

pub fn tokens_text(toks: &[Token]) -> String {
    let mut out = String::new();
    if let (Some(a), Some(b)) = (toks.first(), toks.last()) {
        if let Some(f) = file_of(a.span) {
            let end = b.span.0.wrapping_sub(f.start) as usize + match b.t {
                T::P(p) => p.text().len(),
                T::Ident | T::Int | T::Float | T::Life => b.sym.str().len(),
                T::Str => b.sym.str().len() + 2,
                _ => 0,
            };
            let from = (a.span.0 - f.start) as usize;
            let increasing = toks.windows(2).all(|w| w[0].span < w[1].span);
            if increasing && !matches!(b.t, T::AlreadyParsed | T::Char | T::Byte | T::ByteStr | T::Str) {
                if let Some(t) = f.text.get(from..end) {
                    return t.split_whitespace().collect::<Vec<_>>().join(" ");
                }
            }
        }
    }
    let mut last = T::Eof;
    for t in toks {
        let space = match (last, t.t) {
            (T::Eof, _) => false,
            (T::P(P::LParen | P::LBrack | P::Dot | P::And | P::Not | P::PathSep), _) => false,
            (_, T::P(P::RParen | P::RBrack | P::Comma | P::Dot | P::LParen | P::LBrack | P::Semi | P::PathSep | P::Question)) => false,
            _ => true,
        };
        if space {
            out.push(' ');
        }
        match t.t {
            T::P(p) => out.push_str(p.text()),
            T::Str => write!(out, "{:?}", t.sym.str()).unwrap(),
            T::Char => write!(out, "{:?}", char::from_u32(t.sym.str().parse().unwrap()).unwrap()).unwrap(),
            T::AlreadyParsed => out.push_str(&tokens_text(given(t).1)),
            _ => out.push_str(t.sym.str()),
        }
        last = t.t;
    }
    out
}

fn format(p: &mut Parser, span: Span, line: bool) -> R<Expr> {
    let first = p.tok();
    let mut s = String::new();
    if !p.done() {
        let e = p.expr()?;
        let Some(t) = text_known_while_compiling(&e) else {
            error(e.span, "the first thing here has to be text that is known now");
            return Err(crate::parse::Fail);
        };
        s = t.str().into();
        if !p.eat(P::Comma) && !p.done() {
            return p.fail("`,`");
        }
    }
    if line {
        s.push('\n');
    }
    let (mut args, mut names): (Vec<Expr>, Vec<(Sym, usize)>) = (vec![], vec![]);
    while !p.done() {
        let t = p.tok();
        if t.t == T::Ident && matches!(p.rest().get(1), Some(Token { t: T::P(P::Eq), .. })) {
            p.bump();
            p.bump();
            names.push((t.sym, args.len()));
        }
        args.push(p.expr()?);
        if !p.eat(P::Comma) && !p.done() {
            return p.fail("`,`");
        }
    }
    let given = args.len();
    let mut pieces = vec![];
    let mut plain = String::new();
    let mut next = 0;
    let bad = |what: &str| -> R<Expr> {
        error(span, format!("{what} in the text to format"));
        Err(crate::parse::Fail)
    };
    let mut named = |name: &str, args: &mut Vec<Expr>| {
        if let Ok(n) = name.parse::<usize>() {
            return n;
        }
        let name = sym(name);
        if let Some((_, n)) = names.iter().find(|(k, _)| *k == name) {
            return *n;
        }
        let seg = Seg { name: Name { sym: name, expansion: if first.t == T::Str { first.expansion } else { 0 }, span: first.span }, args: None };
        args.push(Expr { kind: ExprKind::Path(keep(Path { segs: keep_all(vec![seg]), of: None, global: false, span: first.span })), span: first.span });
        names.push((name, args.len() - 1));
        args.len() - 1
    };
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '}' {
            if chars.next().map(|c| c.1) != Some('}') {
                return bad("there is a `}` without a `{`");
            }
            plain.push('}');
            continue;
        }
        if c != '{' {
            plain.push(c);
            continue;
        }
        if chars.peek().map(|c| c.1) == Some('{') {
            chars.next();
            plain.push('{');
            continue;
        }
        let Some(end) = s[i..].find('}').map(|n| i + n) else { return bad("there is a `{` without a `}`") };
        let fills_with_a_brace = s[i..].contains(":}") && s[end + 1..].starts_with(['<', '>', '^']);
        let end = if fills_with_a_brace { end + 1 + s[end + 1..].find('}').unwrap_or(0) } else { end };
        while chars.peek().is_some_and(|c| c.0 <= end) {
            chars.next();
        }
        let inside = &s[i + 1..end];
        let (name, how) = inside.split_once(':').unwrap_or((inside, ""));
        let name = name.trim();
        if !plain.is_empty() {
            pieces.push(FormatPiece::Text(sym(&std::mem::take(&mut plain))));
        }
        let mut how = how.trim_end();
        let (mut fill, mut align, mut flags) = (' ', 0, 0);
        let cs: Vec<char> = how.chars().take(2).collect();
        let side = |c: char| match c {
            '<' => 1,
            '>' => 2,
            '^' => 3,
            _ => 0,
        };
        if cs.len() == 2 && side(cs[1]) > 0 {
            (fill, align) = (cs[0], side(cs[1]));
            how = &how[cs[0].len_utf8() + 1..];
        } else if !cs.is_empty() && side(cs[0]) > 0 {
            align = side(cs[0]);
            how = &how[1..];
        }
        for (c, bit) in [('+', 1), ('-', 0), ('#', 2)] {
            if let Some(r) = how.strip_prefix(c) {
                how = r;
                flags |= bit;
            }
        }
        if how.starts_with('0') && !how.starts_with("0$") {
            how = &how[1..];
            flags |= 4;
        }
        let mut count = |how: &mut &str, args: &mut Vec<Expr>| {
            let n = how.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(how.len());
            if how[n..].starts_with('$') {
                let arg = named(&how[..n], args);
                *how = &how[n + 1..];
                return Count::Arg(arg);
            }
            let digits = how.find(|c: char| !c.is_ascii_digit()).unwrap_or(how.len());
            let Ok(v) = how[..digits].parse() else { return Count::None };
            *how = &how[digits..];
            Count::Is(v)
        };
        let width = count(&mut how, &mut args);
        let mut precision = Count::None;
        if let Some(r) = how.strip_prefix('.') {
            how = r;
            if let Some(r) = how.strip_prefix('*') {
                how = r;
                precision = Count::Arg(next);
                next += 1;
            } else {
                precision = count(&mut how, &mut args);
            }
        }
        let arg = if name.is_empty() {
            next += 1;
            next - 1
        } else {
            named(name, &mut args)
        };
        let how = match how {
            "" => "Display",
            "?" => "Debug",
            "x?" => "Debug",
            "x" => "LowerHex",
            "X" => "UpperHex",
            "b" => "Binary",
            "o" => "Octal",
            "p" => "Pointer",
            "e" => "LowerExp",
            _ => return bad(&format!("`{how}` means nothing")),
        };
        if arg >= args.len() {
            return bad("there is more to fill in than is given");
        }
        pieces.push(FormatPiece::Arg { arg, how: sym(how), flags, fill, align, width, precision });
    }
    if !plain.is_empty() {
        pieces.push(FormatPiece::Text(sym(&plain)));
    }
    if (0..given).any(|a| !pieces.iter().any(|p| matches!(p, FormatPiece::Arg { arg, width, precision, .. } if *arg == a || matches!(width, Count::Arg(n) if *n == a) || matches!(precision, Count::Arg(n) if *n == a)))) {
        return bad("something that is given is not used");
    }
    Ok(Expr { kind: ExprKind::Format(keep_all(pieces), keep_all(args)), span })
}

pub struct SourceWithNodes {
    pub text: String,
    pub nodes: Vec<ParsedNode>,
}
impl SourceWithNodes {
    pub fn node(&mut self, n: ParsedNode) -> String {
        self.nodes.push(n);
        format!("${}", self.nodes.len() - 1)
    }
    pub fn items(self, span: Span, rust: bool) -> R<Vec<Item>> {
        self.parser(span, rust).items()
    }
    pub fn parser(self, span: Span, rust: bool) -> Parser<'static> {
        let f = File0::lex(self.text);
        let mut toks = vec![];
        let mut it = f.into_iter();
        while let Some(t) = it.next() {
            if t.t == T::P(P::Dollar) {
                let n: usize = it.next().unwrap().sym.str().parse().unwrap();
                toks.push(self.nodes[n].token(span));
            } else {
                toks.push(Token { span, ..t });
            }
        }
        toks.pop();
        Parser::new(keep_all(toks), rust)
    }
}
pub fn tokens_of(text: String, at: Span) -> Vec<Token> {
    let mut all: Vec<Token> = File0::lex(text).into_iter().map(|t| Token { span: at, ..t }).collect();
    all.pop();
    all
}
struct File0;
impl File0 {
    fn lex(text: String) -> Vec<Token> {
        lex(add_file("derive", text))
    }
}

fn start_of_impl(w: &mut SourceWithNodes, name: Sym, g: &Generics, of: &str, bound: &str) {
    let (mut all, mut names) = (String::new(), String::new());
    for l in g.lives {
        write!(all, "{l},").unwrap();
        write!(names, "{l},").unwrap();
    }
    for p in g.params {
        if let Some(t) = p.type_if_const {
            let t = w.node(ParsedNode::Ty(t));
            write!(all, "const {}: {t},", p.name.sym).unwrap();
        } else {
            write!(all, "{}: ", p.name.sym).unwrap();
            for b in p.bounds {
                let path = w.node(ParsedNode::Path(b.path));
                write!(all, "{}{path} + ", if b.has_question_mark { "?" } else { "" }).unwrap();
            }
            write!(all, "{bound},").unwrap();
        }
        write!(names, "{},", p.name.sym).unwrap();
    }
    write!(w.text, "impl<{all}> {of} for {name}<{names}>").unwrap();
    if !g.wheres.is_empty() {
        w.text.push_str(" where ");
        for c in g.wheres {
            let ty = w.node(ParsedNode::Ty(c.ty));
            write!(w.text, "{ty}: ").unwrap();
            for b in c.bounds {
                let path = w.node(ParsedNode::Path(b.path));
                write!(w.text, "{}{path} + ", if b.has_question_mark { "?" } else { "" }).unwrap();
            }
            w.text.push(',');
        }
    }
}

fn pattern_of_all_fields(path: &str, f: &Fields, prefix: &str) -> String {
    match f {
        Fields::Unit => path.into(),
        Fields::Tuple(all) => format!("{path}({})", all.iter().map(|f| format!("{prefix}{},", f.name.sym)).collect::<String>()),
        Fields::Named(all) => format!("{path}{{{}}}", all.iter().map(|f| format!("{}: {prefix}{},", f.name.sym, plain(f.name.sym))).collect::<String>()),
    }
}
fn plain(s: Sym) -> &'static str {
    s.str().trim_start_matches("r#")
}

pub fn derive(what: Sym, name: Name, attrs: Attrs, kind: &ItemKind, rust: bool) -> R<Vec<Item>> {
    let (generics, variants, is_struct): (Generics, Vec<(String, Variant)>, bool) = match kind {
        ItemKind::Struct(s) => {
            let v = Variant { attrs, name, fields: s.fields, value: None };
            (s.generics, vec![(name.sym.str().into(), v)], true)
        }
        ItemKind::Enum(e) => (e.generics, e.variants.iter().map(|v| (format!("{}::{}", name.sym, v.name.sym), *v)).collect(), false),
        _ => (Generics::default(), vec![], true),
    };
    let mut w = SourceWithNodes { text: String::new(), nodes: vec![] };
    let copy = attrs.iter().any(|a| a.name == kw::derive && a.toks.iter().any(|t| t.sym == kw::Copy));
    let fieldless = !is_struct && variants.iter().all(|(_, v)| v.fields.all().is_empty());
    let o = |w: &mut SourceWithNodes, s: String| w.text.push_str(&s);
    macro_rules! out { ($($t:tt)*) => { o(&mut w, format!($($t)*)) } }
    let which = "::core::intrinsics::discriminant_value";
    match what.str() {
        "Keyed" => {
            let key = variants[0].1.fields.all().iter().find(|f| attr(f.attrs, sym("key")).is_some()).unwrap();
            start_of_impl(&mut w, name.sym, &generics, "::web::Keyed", "::web::Keyed");
            out!("{{ fn key(&self) -> ::web::Js {{ ::web::Value::to_js(&self.{}) }} }}", key.name.sym);
        }
        "Crosses" if !crate::parse::is_for_scripts() => {
            start_of_impl(&mut w, name.sym, &generics, "::web::Crosses", "::web::Crosses");
            out!("{{ const VARIANTS: &'static [&'static [::web::Looks]] = &[");
            for (_, v) in &variants {
                out!("&[");
                for f in v.fields.all() {
                    let t = w.node(ParsedNode::Ty(f.ty));
                    out!("<{t} as ::web::Crosses>::LOOKS, ");
                }
                out!("], ");
            }
            if variants.is_empty() {
                out!("]; fn send(&self, _: &mut ::alloc::string::String) {{ loop {{}} }} fn receive(_: &mut ::web::Received) -> ::core::option::Option<Self> {{ ::core::option::Option::None }}
                    fn keep(&self, _: &mut ::alloc::string::String) {{ loop {{}} }} fn kept(_: &::web::Kept) -> ::core::option::Option<Self> {{ ::core::option::Option::None }} fn empty() -> ::core::option::Option<Self> {{ ::core::option::Option::None }} }}");
                return w.parser(name.span, rust).items();
            }
            out!("]; fn send(&self, to: &mut ::alloc::string::String) {{ match self {{");
            for (i, (path, v)) in variants.iter().enumerate() {
                let all = v.fields.all();
                out!("{path} {{ {} }} => {{ let mut p = ::web::Sending::variant::<Self>(to, {i});", all.iter().enumerate().map(|(n, f)| format!("{}: p{n}", f.name.sym)).collect::<Vec<_>>().join(", "));
                (0..all.len()).for_each(|n| out!("p.part(p{n});"));
                out!("p.end() }}");
            }
            out!("}} }} fn receive(from: &mut ::web::Received) -> ::core::option::Option<Self> {{ let mut p = ::web::Variant::of::<Self>(from)?; let v = match p.nth {{");
            for (i, (path, v)) in variants.iter().enumerate() {
                out!("{i} => {path} {{ {} }},", v.fields.all().iter().map(|f| format!("{}: p.part()?", f.name.sym)).collect::<Vec<_>>().join(", "));
            }
            out!("_ => return ::core::option::Option::None }}; p.end()?; ::core::option::Option::Some(v) }}");
            out!(" fn keep(&self, to: &mut ::alloc::string::String) {{ match self {{");
            for (path, v) in &variants {
                let all = v.fields.all();
                let what = if is_struct { String::new() } else { v.name.sym.to_string() };
                out!("{path} {{ {} }} => {{ let mut p = ::web::Keeping::of({what:?}, {}, to);", all.iter().enumerate().map(|(n, f)| format!("{}: p{n}", f.name.sym)).collect::<Vec<_>>().join(", "), all.is_empty());
                all.iter().enumerate().for_each(|(n, f)| out!("p.part({:?}, p{n});", plain(f.name.sym)));
                out!("p.end() }}");
            }
            out!("}} }} fn kept(from: &::web::Kept) -> ::core::option::Option<Self> {{");
            if is_struct {
                let (path, v) = &variants[0];
                out!("::core::option::Option::Some({path} {{ {} }})", v.fields.all().iter().map(|f| format!("{}: from.part({:?})?", f.name.sym, plain(f.name.sym))).collect::<Vec<_>>().join(", "));
            } else {
                out!("let (is, from) = from.variant()?; ::core::option::Option::Some(match is {{");
                for (path, v) in &variants {
                    out!("{:?} => {path} {{ {} }},", v.name.sym.to_string(), v.fields.all().iter().map(|f| format!("{}: from.part({:?})?", f.name.sym, plain(f.name.sym))).collect::<Vec<_>>().join(", "));
                }
                out!("_ => return ::core::option::Option::None }})");
            }
            out!("}} fn empty() -> ::core::option::Option<Self> {{");
            match &variants[0] {
                (path, v) if is_struct => {
                    let all: String = v.fields.all().iter().map(|f| { let t = w.node(ParsedNode::Ty(f.ty)); format!("{}: <{t} as ::web::Crosses>::empty()?, ", f.name.sym) }).collect();
                    out!("::core::option::Option::Some({path} {{ {all} }})");
                }
                (path, v) if v.fields.all().is_empty() => out!("::core::option::Option::Some({path} {{}})"),
                _ => out!("::core::option::Option::None"),
            }
            out!("}} }}");
        }
        "Crosses" => {
            start_of_impl(&mut w, name.sym, &generics, "::web::Crosses", "::web::Crosses");
            out!("{{ fn all_of_it() {{");
            for (_, v) in &variants {
                for f in v.fields.all() {
                    let t = w.node(ParsedNode::Ty(f.ty));
                    out!("::web::needs::<{t}>();");
                }
            }
            out!("}} }}");
        }
        "Copy" => {
            start_of_impl(&mut w, name.sym, &generics, "::core::marker::Copy", "::core::marker::Copy");
            out!("{{}}");
        }
        "Eq" => {
            start_of_impl(&mut w, name.sym, &generics, "::core::cmp::Eq", "::core::cmp::Eq");
            out!("{{}}");
        }
        "Clone" => {
            start_of_impl(&mut w, name.sym, &generics, "::core::clone::Clone", "::core::clone::Clone");
            out!("{{ #[inline] fn clone(&self) -> Self {{");
            if copy && generics.params.is_empty() {
                out!("*self");
            } else if variants.is_empty() {
                out!("loop {{}}");
            } else {
                // WHY: one copy of all its bytes is quicker than field by field, so only what isn't the same bytes afterwards is cloned.
                out!("match self {{");
                for (path, v) in &variants {
                    let sure = |f: &Field| matches!(f.ty.kind, TyKind::Ref(false, ..) | TyKind::Ptr(..) | TyKind::Fn { .. }) || matches!(f.ty.kind, TyKind::Path(p) if matches!(p.segs, [s] if s.args.is_none() && matches!(s.name.sym.str(), "u8" | "u16" | "u32" | "u64" | "usize" | "i8" | "i16" | "i32" | "i64" | "f32" | "f64" | "bool" | "char")));
                    // WHY: a script only copies all of a value if all its variants can be copied. Of any other one it gets the same value again.
                    let ask = if crate::parse::is_for_scripts() { vec!["!::core::intrinsics::is_cloned_by_copying::<Self>()".to_string()] } else { v.fields.all().iter().filter(|f| !sure(f)).map(|f| { let t = w.node(ParsedNode::Ty(f.ty)); format!("!::core::intrinsics::is_cloned_by_copying::<{t}>()") }).collect() };
                    if ask.is_empty() {
                        continue;
                    }
                    let made = match v.fields {
                        Fields::Unit => path.clone(),
                        Fields::Tuple(all) => format!("{path}({})", all.iter().map(|f| format!("::core::clone::Clone::clone(a_{}),", f.name.sym)).collect::<String>()),
                        Fields::Named(all) => format!("{path}{{{}}}", all.iter().map(|f| format!("{}: ::core::clone::Clone::clone(a_{}),", f.name.sym, plain(f.name.sym))).collect::<String>()),
                    };
                    out!("{} if unsafe {{ {} }} => {made},", pattern_of_all_fields(path, &v.fields, "a_"), ask.join("||"));
                }
                out!("_ => unsafe {{ ::core::intrinsics::copy_of(self) }} }}");
            }
            out!("}} }}");
        }
        "Default" => {
            start_of_impl(&mut w, name.sym, &generics, "::core::default::Default", "::core::default::Default");
            let v = if is_struct { variants.first() } else { variants.iter().find(|(_, v)| has(v.attrs, kw::default)) };
            let Some((path, v)) = v else {
                error(name.span, "one of these has to say `#[default]`");
                return Err(crate::parse::Fail);
            };
            let one = "::core::default::Default::default()";
            let made = match v.fields {
                Fields::Unit => path.clone(),
                Fields::Tuple(all) => format!("{path}({})", format!("{one},").repeat(all.len())),
                Fields::Named(all) => format!("{path}{{{}}}", all.iter().map(|f| format!("{}: {one},", f.name.sym)).collect::<String>()),
            };
            out!("{{ fn default() -> Self {{ {made} }} }}");
        }
        "PartialEq" => {
            start_of_impl(&mut w, name.sym, &generics, "::core::cmp::PartialEq", "::core::cmp::PartialEq");
            out!("{{ #[inline] fn eq(&self, other: &Self) -> bool {{");
            if fieldless {
                out!("{which}(self) == {which}(other)");
            } else {
                out!("match (self, other) {{");
                for (path, v) in &variants {
                    if v.fields.all().is_empty() && !is_struct {
                        continue;
                    }
                    let all = v.fields.all();
                    let mut each: Vec<String> = all.iter().map(|f| format!("*a_{0} == *b_{0}", plain(f.name.sym))).collect();
                    if (2..=6).contains(&all.len()) {
                        // WHY: a branch for each field takes longer than to compare all, when nobody can guess which one differs.
                        let easy: Vec<String> = all.iter().map(|f| { let t = w.node(ParsedNode::Ty(f.ty)); format!("unsafe {{ ::core::intrinsics::is_the_same_if_its_number_is::<{t}>() }}") }).collect();
                        let now: Vec<String> = each.iter().zip(&easy).map(|(e, k)| format!("(!{k} || {e})")).collect();
                        each = std::iter::once(format!("({})", now.join(" & "))).chain(each.iter().zip(&easy).map(|(e, k)| format!("({k} || {e})"))).collect();
                    }
                    out!("({}, {}) => {},", pattern_of_all_fields(path, &v.fields, "a_"), pattern_of_all_fields(path, &v.fields, "b_"), if each.is_empty() { "true".into() } else { each.join(" && ") });
                }
                if !is_struct && variants.len() > 1 {
                    out!("_ => {which}(self) == {which}(other),");
                }
                out!("}}");
            }
            out!("}} }}");
        }
        "PartialOrd" | "Ord" => {
            let part = what.str() == "PartialOrd";
            let of = if part { "::core::cmp::PartialOrd" } else { "::core::cmp::Ord" };
            start_of_impl(&mut w, name.sym, &generics, of, of);
            let cmp = if part { "partial_cmp" } else { "cmp" };
            let ord = "::core::cmp::Ordering";
            let (ret, equal) = if part { (format!("::core::option::Option<{ord}>"), format!("::core::option::Option::Some({ord}::Equal)")) } else { (ord.into(), format!("{ord}::Equal")) };
            let whole = format!("{of}::{cmp}(&{which}(self), &{which}(other))");
            out!("{{ #[inline] fn {cmp}(&self, other: &Self) -> {ret} {{");
            if fieldless {
                out!("{whole}");
            } else {
                out!("match (self, other) {{");
                for (path, v) in &variants {
                    if v.fields.all().is_empty() && !is_struct {
                        continue;
                    }
                    out!("({}, {}) => {{", pattern_of_all_fields(path, &v.fields, "a_"), pattern_of_all_fields(path, &v.fields, "b_"));
                    for f in v.fields.all() {
                        out!("match {of}::{cmp}(a_{0}, b_{0}) {{ {equal} => {{}} o => return o }}", plain(f.name.sym));
                    }
                    out!("{equal} }}");
                }
                if !is_struct && variants.len() > 1 {
                    out!("_ => {whole},");
                }
                out!("}}");
            }
            out!("}} }}");
        }
        "Hash" => {
            start_of_impl(&mut w, name.sym, &generics, "::core::hash::Hash", "::core::hash::Hash");
            out!("{{ fn hash<HH: ::core::hash::Hasher>(&self, h: &mut HH) {{");
            if !is_struct {
                out!("::core::hash::Hash::hash(&{which}(self), h);");
            }
            out!("match self {{");
            for (path, v) in &variants {
                out!("{} => {{", pattern_of_all_fields(path, &v.fields, "a_"));
                for f in v.fields.all() {
                    out!("::core::hash::Hash::hash(a_{}, h);", plain(f.name.sym));
                }
                out!("}}");
            }
            out!("}} }} }}");
        }
        "Debug" => {
            start_of_impl(&mut w, name.sym, &generics, "::core::fmt::Debug", "::core::fmt::Debug");
            out!("{{ fn fmt(&self, f: &mut ::core::fmt::Formatter) -> ::core::fmt::Result {{");
            if variants.is_empty() {
                out!("loop {{}}");
            } else {
                out!("match self {{");
                for (path, v) in &variants {
                    let called = plain(v.name.sym);
                    let made = match v.fields {
                        Fields::Unit => format!("f.write_str({called:?})"),
                        Fields::Tuple(all) => format!("f.debug_tuple({called:?}){}.finish()", all.iter().map(|f| format!(".field(a_{})", f.name.sym)).collect::<String>()),
                        Fields::Named(all) => format!("f.debug_struct({called:?}){}.finish()", all.iter().map(|f| format!(".field({:?}, a_{})", plain(f.name.sym), plain(f.name.sym))).collect::<String>()),
                    };
                    out!("{} => {made},", pattern_of_all_fields(path, &v.fields, "a_"));
                }
                out!("}}");
            }
            out!("}} }}");
        }
        "FromJson" | "ToJson" => {
            return crate::json_derive::derive_json(what.str() == "FromJson", name.span, attrs);
        }
        _ => {
            error(name.span, format!("`{what}` can't be derived"));
            return Err(crate::parse::Fail);
        }
    }
    w.items(name.span, rust)
}
