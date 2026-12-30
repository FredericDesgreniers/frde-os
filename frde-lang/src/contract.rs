//! What a function asks for (`requires`) and what it promises (`ensures`), and what is so each time that
//! a loop comes around (`invariant`).
//!
//! Such a function becomes three. The door, which has its name, looks at what is asked for, goes inside
//! and relies on what was promised. Inside relies on what was asked for, does what was written, and looks at
//! what was promised. The door is always made part of whoever calls it: what the caller can show about its own
//! numbers doesn't get looked at. A pointer to the function leads to a door that does look.
//!
//! So a contract is always kept, whether it could be shown or not. `prove fn` asks for it to be shown.
//!
//! To rely on something is `rt::assume`. Everything relied on was looked at by the other side with nothing
//! in between, so it's so if looking twice gives the same answer. `opt.rs` makes sure of that: it leaves out
//! whatever changes something or asks somebody else.
use crate::{ast::*, lex::*, mac::*, parse::*, util::*};

type Ask = (L<Expr>, String);
#[derive(Default)]
pub struct Contract {
    pub asks: Vec<Ask>,
    /// Each with what the result is called there.
    pub promises: Vec<(Option<L<Pat>>, Ask)>,
    /// What stood in `old( )`, and the name that stands there now.
    pub old: Vec<(Vec<Token>, Name)>,
    pub before: Vec<Ask>,
    pub read: usize,
}

fn hidden(s: String, span: Span) -> Name {
    // No source can write this.
    Name { sym: sym(&s), ctx: u32::MAX, span }
}
fn path(names: &[Name], args: Option<L<GArgs>>, span: Span) -> Node {
    let mut segs: Vec<Seg> = names.iter().map(|n| Seg { name: *n, args: None }).collect();
    segs.last_mut().unwrap().args = args;
    Node::Path(keep(Path { segs: keep_all(segs), of: None, global: false, span }))
}
fn result(span: Span) -> Name {
    hidden("result'".into(), span)
}
/// Puts a name in place of each `old( )`, and in place of what the result is called.
pub fn before(toks: &[Token], called: Option<Name>, old: &mut Vec<(Vec<Token>, Name)>) -> Vec<Token> {
    let mut out: Vec<Token> = vec![];
    let mut p = Parser::new(toks, false);
    while p.tok().t != T::Eof {
        if p.is_kw(kw::old) && p.is_ahead(1, P::LParen) {
            let t = p.bump();
            let Ok(inner) = p.group() else { break };
            let name = hidden(format!("old'{}", old.len()), t.span);
            old.push((inner.to_vec(), name));
            out.push(path(&[name], None, t.span).token(t.span));
        } else {
            let t = p.bump();
            let is = t.t == T::Ident && called.is_some_and(|c| c.sym == t.sym && c.ctx == t.ctx) && !out.last().is_some_and(|t| t.t == T::P(P::Dot));
            out.push(if is { path(&[result(t.span)], None, t.span).token(t.span) } else { t });
        }
    }
    out
}
/// Code that looks whether these are so, and stops the program if not.
fn look(w: &mut Written, all: &[Ask], who: &str) {
    for (e, text) in all {
        let e = w.node(Node::Expr(e));
        let text = format!("{who} `{text}`").replace('{', "{{").replace('}', "}}");
        w.text.push_str(&format!("if !({e}) {{ ::core::panic!({text:?}); }}"));
    }
}
pub fn looks(all: &[Ask], who: &str, span: Span, rust: bool) -> R<Vec<Stmt>> {
    let mut w = Written { text: "{".into(), nodes: vec![] };
    look(&mut w, all, who);
    // Not the last one, which would be the value of the block.
    w.text.push_str("()}");
    Ok(w.parser(span, rust).block()?.stmts.to_vec())
}

impl Contract {
    /// The door, with the other two among its parts.
    pub fn split(&self, f: Fn, member: bool, rust: bool) -> R<Fn> {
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
        // Types can be given on from one to the other, unless some have no name.
        let hides = f.params.iter().any(|p| is_hidden(p.ty));
        let args: Vec<GArg> = f
            .generics
            .params
            .iter()
            .map(|p| {
                let path = keep(Path { segs: keep_all(vec![Seg { name: p.name, args: None }]), of: None, global: false, span: at });
                if p.konst.is_some() { GArg::Const(keep(Expr { kind: ExprKind::Path(path), span: at })) } else { GArg::Ty(keep(Ty { kind: TyKind::Path(path), span: at })) }
            })
            .collect();
        let args = if hides || args.is_empty() { None } else { Some(&*keep(GArgs { lives: &[], args: keep_all(args), binds: &[] })) };
        let inside = Name { sym: sym(&format!("{}'", f.name.sym)), ..f.name };
        let core = Name { sym: sym(&format!("{}''", f.name.sym)), ..f.name };
        let result = result(at);

        // `outer`: whether it's the door.
        let make = |outer: bool| -> R<L<Body>> {
            let mut w = Written { text: "{".into(), nodes: vec![] };
            if outer {
                look(&mut w, &self.asks, &format!("`{}` needs", f.name.sym));
            } else {
                for (e, _) in &self.asks {
                    let e = w.node(Node::Expr(e));
                    w.text.push_str(&format!("::core::rt::assume(|| {e});"));
                }
            }
            for ((e, _), (_, name)) in self.before.iter().zip(&self.old) {
                let e = w.node(Node::Expr(e));
                let p = w.node(Node::Pat(keep(Pat { kind: PatKind::Bind { by_ref: None, mutable: false, name: *name, sub: None }, span: at })));
                w.text.push_str(&format!("let {p} = ::core::rt::old(|| {e});"));
            }
            let to = if outer { inside } else { core };
            let call = if member { vec![Name { sym: kw::Self_, ctx: 0, span: at }, to] } else { vec![to] };
            let call = w.node(path(&call, args, at));
            let given: Vec<String> = names.iter().map(|n| w.node(path(&[*n], None, at))).collect();
            let r = w.node(Node::Pat(keep(Pat { kind: PatKind::Bind { by_ref: None, mutable: false, name: result, sub: None }, span: at })));
            w.text.push_str(&format!("let {r} = {call}({});", given.join(",")));
            for (name, (e, text)) in &self.promises {
                let mut e: L<Expr> = e;
                if let Some(p) = name {
                    let mut x = Written { text: String::new(), nodes: vec![] };
                    let (p, res, inner) = (x.node(Node::Pat(p)), x.node(path(&[result], None, at)), x.node(Node::Expr(e)));
                    x.text = format!("{{ let {p} = {res}; {inner} }}");
                    e = keep(x.parser(e.span, rust).expr()?);
                }
                if outer {
                    let e = w.node(Node::Expr(e));
                    w.text.push_str(&format!("::core::rt::assume(|| {e});"));
                } else {
                    look(&mut w, &[(e, text.clone())], &format!("`{}` promised", f.name.sym));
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
        let core = Fn { attrs: &[], name: core, role: Role::Core, prove: false, body: Some(body), ..f };
        let inside = Fn { attrs: inner, name: inside, role: Role::Inside, params: plain(false), body: Some(make(false)?), ..f };
        Ok(Fn { attrs: outer, role: Role::Door, prove: false, params: plain(false), body: Some(make(true)?), parts: keep_all(vec![inside, core]), ..f })
    }
}
fn is_hidden(t: L<Ty>) -> bool {
    match t.kind {
        TyKind::Impl(..) => true,
        TyKind::Ref(_, _, t) | TyKind::Ptr(_, t) | TyKind::Slice(t) | TyKind::Array(t, _) => is_hidden(t),
        TyKind::Tuple(l) => l.iter().any(is_hidden),
        _ => false,
    }
}
