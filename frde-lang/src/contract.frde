// WHY: a function with a contract becomes three, so that the contract is always kept, whether it could be shown or not.
// The one outside of it has its name and becomes a part of whoever calls it, so what a caller can show about its own numbers
// isn't looked at when it runs. A pointer to the function leads to that one too, and there it does look.
// WHY: to rely on something is `rt::assume`. The other side looked at it with nothing in between, so it's so if looking
// twice gives the same answer. `fast` makes sure of that: it leaves out whatever changes something or asks somebody else.
use crate::{ast::*, lex::*, mac::*, parse::*, util::*};

type Ask = (L<Expr>, String);
type WhatTheResultIsCalled = Option<L<Pat>>;
pub struct InOld {
    pub toks: Vec<Token>,
    name_instead: Name,
}
#[derive(Default)]
pub struct Contract {
    pub asks: Vec<Ask>,
    pub promises: Vec<(WhatTheResultIsCalled, Ask)>,
    pub old: Vec<InOld>,
    pub before: Vec<Ask>,
    pub read: usize,
}

fn name_that_no_source_can_write(s: String, span: Span) -> Name {
    Name { sym: sym(&s), expansion: ONLY_THE_COMPILER_WROTE_IT, span }
}
fn path(names: &[Name], args: Option<L<GArgs>>, span: Span) -> ParsedNode {
    let mut segs: Vec<Seg> = names.iter().map(|n| Seg { name: *n, args: None }).collect();
    segs.last_mut().unwrap().args = args;
    ParsedNode::Path(keep(Path { segs: keep_all(segs), of: None, global: false, span }))
}
fn result(span: Span) -> Name {
    name_that_no_source_can_write("result'".into(), span)
}
pub fn with_names_instead_of_old_and_the_result(toks: &[Token], called: Option<Name>, old: &mut Vec<InOld>) -> Vec<Token> {
    let mut out: Vec<Token> = vec![];
    let mut p = Parser::new(toks, false);
    while p.tok().t != T::Eof {
        if p.is_kw(kw::old) && p.is_ahead(1, P::LParen) {
            let t = p.bump();
            let Ok(inner) = p.inside_brackets() else { break };
            let name = name_that_no_source_can_write(format!("old'{}", old.len()), t.span);
            old.push(InOld { toks: inner.to_vec(), name_instead: name });
            out.push(path(&[name], None, t.span).token(t.span));
        } else {
            let t = p.bump();
            let is = t.t == T::Ident && called.is_some_and(|c| c.sym == t.sym && c.expansion == t.expansion) && !out.last().is_some_and(|t| t.t == T::P(P::Dot));
            out.push(if is { path(&[result(t.span)], None, t.span).token(t.span) } else { t });
        }
    }
    out
}
fn write_stop_unless(w: &mut SourceWithNodes, all: &[Ask], who: &str) {
    for (e, text) in all {
        let e = w.node(ParsedNode::Expr(e));
        let text = format!("{who} `{text}`").replace('{', "{{").replace('}', "}}");
        w.text.push_str(&format!("if !({e}) {{ ::core::panic!({text:?}); }}"));
    }
}
pub fn stop_unless(all: &[Ask], who: &str, span: Span, rust: bool) -> R<Vec<Stmt>> {
    let mut w = SourceWithNodes { text: "{".into(), nodes: vec![] };
    write_stop_unless(&mut w, all, who);
    // WHY: without `()`, the last one would be the value of the block, and not one of its statements.
    w.text.push_str("()}");
    Ok(w.parser(span, rust).block()?.stmts.to_vec())
}

impl Contract {
    pub fn outside_with_the_two_inside(&self, f: Fn, member: bool, rust: bool) -> R<Fn> {
        let at = f.name.span;
        let wrong = |what: &str| {
            error(at, format!("a function with a contract {what}"));
            Err(Fail)
        };
        let Some(body) = f.body else { return wrong("has to have a body") };
        if f.abi.is_some() {
            return wrong("can't be called from other languages");
        }
        let mut names = vec![];
        for p in f.params {
            match p.pat.kind {
                PatKind::Bind { by_ref: None, name, sub: None, .. } => names.push(name),
                _ => return wrong("needs a name for everything that it's given"),
            }
        }
        let plain = |mutable: bool| {
            let bind = |(p, name): (&Param, &Name)| Param { pat: keep(Pat { kind: PatKind::Bind { by_ref: None, mutable, name: *name, sub: None }, span: p.pat.span }), ..*p };
            keep_all(f.params.iter().zip(&names).map(bind).collect::<Vec<_>>())
        };
        let some_type_has_no_name = f.params.iter().any(|p| has_no_name(p.ty));
        let args: Vec<GArg> = f
            .generics
            .params
            .iter()
            .map(|p| {
                let path = keep(Path { segs: keep_all(vec![Seg { name: p.name, args: None }]), of: None, global: false, span: at });
                if p.type_if_const.is_some() { GArg::Const(keep(Expr { kind: ExprKind::Path(path), span: at })) } else { GArg::Ty(keep(Ty { kind: TyKind::Path(path), span: at })) }
            })
            .collect();
        let args = if some_type_has_no_name || args.is_empty() { None } else { Some(&*keep(GArgs { lives: &[], args: keep_all(args), binds: &[] })) };
        let inside = Name { sym: sym(&format!("{}'", f.name.sym)), ..f.name };
        let as_written = Name { sym: sym(&format!("{}''", f.name.sym)), ..f.name };
        let result = result(at);

        let make = |outside: bool| -> R<L<Body>> {
            let mut w = SourceWithNodes { text: "{".into(), nodes: vec![] };
            if outside {
                write_stop_unless(&mut w, &self.asks, &format!("`{}` needs", f.name.sym));
            } else {
                for (e, _) in &self.asks {
                    let e = w.node(ParsedNode::Expr(e));
                    w.text.push_str(&format!("::core::rt::assume(|| {e});"));
                }
            }
            for ((e, _), InOld { name_instead: name, .. }) in self.before.iter().zip(&self.old) {
                let e = w.node(ParsedNode::Expr(e));
                let p = w.node(ParsedNode::Pat(keep(Pat { kind: PatKind::Bind { by_ref: None, mutable: false, name: *name, sub: None }, span: at })));
                w.text.push_str(&format!("let {p} = ::core::rt::old(|| {e});"));
            }
            let to = if outside { inside } else { as_written };
            let call = if member { vec![Name { sym: kw::Self_, expansion: 0, span: at }, to] } else { vec![to] };
            let call = w.node(path(&call, args, at));
            let given: Vec<String> = names.iter().map(|n| w.node(path(&[*n], None, at))).collect();
            let r = w.node(ParsedNode::Pat(keep(Pat { kind: PatKind::Bind { by_ref: None, mutable: false, name: result, sub: None }, span: at })));
            w.text.push_str(&format!("let {r} = {call}({});", given.join(",")));
            for (name, (e, text)) in &self.promises {
                let mut e: L<Expr> = e;
                if let Some(p) = name {
                    let mut x = SourceWithNodes { text: String::new(), nodes: vec![] };
                    let (p, res, inner) = (x.node(ParsedNode::Pat(p)), x.node(path(&[result], None, at)), x.node(ParsedNode::Expr(e)));
                    x.text = format!("{{ let {p} = {res}; {inner} }}");
                    e = keep(x.parser(e.span, rust).expr()?);
                }
                if outside {
                    let e = w.node(ParsedNode::Expr(e));
                    w.text.push_str(&format!("::core::rt::assume(|| {e});"));
                } else {
                    write_stop_unless(&mut w, &[(e, text.clone())], &format!("`{}` promised", f.name.sym));
                }
            }
            let r = w.node(path(&[result], None, at));
            w.text.push_str(&format!("{r} }}"));
            let mut p = w.parser(at, rust);
            p.body(|p| {
                let b = p.block()?;
                Ok(Expr { kind: ExprKind::Block(b, None), span: at })
            })
        };
        let about_size = |a: &&Attr| a.name == kw::inline || a.name == kw::cold;
        let inner: Attrs = keep_all(f.attrs.iter().filter(about_size).copied().collect());
        let outer: Attrs = keep_all(f.attrs.iter().filter(|a| !about_size(a)).copied().collect());
        let as_written = Fn { attrs: &[], name: as_written, role: Role::AsWritten, must_never_fail: false, body: Some(body), ..f };
        let inside = Fn { attrs: inner, name: inside, role: Role::InsideOfContract, params: plain(false), body: Some(make(false)?), ..f };
        Ok(Fn { attrs: outer, role: Role::OutsideOfContract, must_never_fail: false, params: plain(false), body: Some(make(true)?), made_for_its_contract: keep_all(vec![inside, as_written]), ..f })
    }
}
fn has_no_name(t: L<Ty>) -> bool {
    match t.kind {
        TyKind::Impl(..) => true,
        TyKind::Ref(_, _, t) | TyKind::Ptr(_, t) | TyKind::Slice(t) | TyKind::Array(t, _) => has_no_name(t),
        TyKind::Tuple(l) => l.iter().any(has_no_name),
        _ => false,
    }
}
