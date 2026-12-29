//! `#[derive(FromJson, ToJson)]`. The code that a type gets comes from the `json-derive` layer, and
//! this only gives it the tokens.
use crate::{ast::{self, attr, Item}, lex::T, parse::R, util::{error, kw, Span}};
use code::{from_json, parse, to_json};
use stream::{Delimiter, TokenStream, TokenTree};

#[path = "../../crates/json-derive/src/code.rs"]
mod code;
type Tokens = std::iter::Peekable<std::vec::IntoIter<TokenTree>>;

pub fn derive_json(from: bool, span: Span, attrs: ast::Attrs) -> R<Vec<Item>> {
    let toks = attr(attrs, kw::Item).map_or(&[][..], |a| a.toks);
    let make = if from { from_json } else { to_json };
    match parse(TokenStream::of(toks)).and_then(|t| make(&t)) {
        Ok(code) => crate::mac::Written { text: format!("const _: () = {{ {code} }};"), nodes: vec![] }.items(span, true),
        Err(why) => {
            error(span, why);
            Err(crate::parse::Fail)
        }
    }
}

/// What `proc_macro` is in Rust, as far as this file needs it.
mod stream {
    use super::T;
    use crate::lex::{Token, P};
    use std::fmt;

    #[derive(Clone, Copy, PartialEq)]
    pub enum Delimiter { Parenthesis, Bracket, Brace }
    #[derive(Clone, Default)]
    pub struct TokenStream(Vec<TokenTree>);
    #[derive(Clone)]
    pub struct Group(Delimiter, TokenStream);
    #[derive(Clone)]
    pub struct Punct(char);
    #[derive(Clone)]
    pub enum TokenTree { Group(Group), Punct(Punct), Ident(String), Literal(String) }
    impl Group {
        pub fn stream(&self) -> TokenStream { self.1.clone() }
        pub fn delimiter(&self) -> Delimiter { self.0 }
    }
    impl Punct {
        pub fn as_char(&self) -> char { self.0 }
    }
    impl IntoIterator for TokenStream {
        type Item = TokenTree;
        type IntoIter = std::vec::IntoIter<TokenTree>;
        fn into_iter(self) -> Self::IntoIter { self.0.into_iter() }
    }
    impl Extend<TokenTree> for TokenStream {
        fn extend<I: IntoIterator<Item = TokenTree>>(&mut self, i: I) { self.0.extend(i) }
    }
    impl fmt::Display for TokenTree {
        fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
            match self {
                TokenTree::Ident(s) | TokenTree::Literal(s) => f.write_str(s),
                TokenTree::Punct(p) => write!(f, "{}", p.0),
                TokenTree::Group(Group(d, s)) => {
                    let (a, b) = match d { Delimiter::Parenthesis => ('(', ')'), Delimiter::Bracket => ('[', ']'), Delimiter::Brace => ('{', '}') };
                    write!(f, "{a}{s}{b}")
                }
            }
        }
    }
    impl fmt::Display for TokenStream {
        fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
            let mut word = false;
            for t in &self.0 {
                let now = matches!(t, TokenTree::Ident(_) | TokenTree::Literal(_));
                if now && word { f.write_str(" ")?; }
                write!(f, "{t}")?;
                word = now;
            }
            Ok(())
        }
    }
    impl TokenStream {
        pub fn new() -> Self { Self::default() }
        pub fn of(toks: &[Token]) -> Self { Self::until(&mut toks.iter()) }
        fn until(toks: &mut std::slice::Iter<Token>) -> Self {
            let mut out = vec![];
            while let Some(t) = toks.next() {
                match t.t {
                    T::P(P::LParen) => out.push(TokenTree::Group(Group(Delimiter::Parenthesis, Self::until(toks)))),
                    T::P(P::LBrack) => out.push(TokenTree::Group(Group(Delimiter::Bracket, Self::until(toks)))),
                    T::P(P::LBrace) => out.push(TokenTree::Group(Group(Delimiter::Brace, Self::until(toks)))),
                    T::P(P::RParen | P::RBrack | P::RBrace) | T::Eof => break,
                    T::P(p) => out.extend(p.text().chars().map(|c| TokenTree::Punct(Punct(c)))),
                    T::Str => out.push(TokenTree::Literal(format!("{:?}", t.sym.str()))),
                    T::Life => out.push(TokenTree::Ident(t.sym.str().into())),
                    _ => out.push(TokenTree::Ident(t.sym.str().into())),
                }
            }
            TokenStream(out)
        }
    }
}
