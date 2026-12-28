//! Reads the app language, a subset of JavaScript, into a tree.
use crate::run::{Machine, Res};
use alloc::{
    boxed::Box,
    collections::BTreeMap,
    format,
    rc::Rc,
    string::{String, ToString},
    vec,
    vec::Vec,
};

/// Several parts of the code. It may be very many, and this runs again and again,
/// so whoever goes over them has to pay for how many there are: there is no other
/// way to get at them. Every list in the tree below is one of these.
#[derive(Debug)]
pub struct Many<T>(Box<[T]>);
impl<T> Many<T> {
    pub fn paid(&self, m: &mut Machine) -> Res<&[T]> {
        // A few cost next to nothing, so that everyday code stays as cheap as it was.
        m.work(if self.0.len() > 8 { self.0.len() / 2 } else { 0 })?;
        Ok(&self.0)
    }
}

/// Without the room that a list keeps to grow, which can be most of it.
fn many<T>(all: Vec<T>) -> Many<T> {
    Many(all.into())
}

/// Interned variable name.
pub type Sym = u32;
/// How deeply code may nest, which bounds the stack that parsing, running and
/// dropping it can need.
const MAX_NESTING: u32 = 120;
const MAX_DEPTH: u32 = 300;

/// Memory that reading an app's code may take, and roughly what each word or sign takes for as
/// long as the app is there. This is far more code than anyone writes, but the memory has to hold it.
pub const MAX_MEMORY: usize = 64 << 20;
pub const PER_TOKEN: usize = 250;

pub type Result<T> = core::result::Result<T, (u32, String)>;

#[derive(Debug)]
pub struct Expr {
    pub line: u32,
    depth: u32,
    pub kind: Kind,
}

#[derive(Debug)]
pub enum Kind {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(Rc<str>),
    /// Text and the values between it, alternating, starting with text.
    Template(Many<Rc<str>>, Many<Expr>),
    Var(Sym),
    Array(Many<Arg>),
    Object(Many<Prop>),
    Function(Rc<Function>),
    Unary(&'static str, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    /// `&&`, `||` and `??`.
    Logic(&'static str, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    /// The operator is empty for a plain `=`.
    Assign(Box<Pattern>, &'static str, Box<Expr>),
    Update { target: Box<Pattern>, add: f64, prefix: bool },
    Member(Box<Expr>, Rc<str>, bool),
    Index(Box<Expr>, Box<Expr>, bool),
    Call(Box<Expr>, Many<Arg>, bool),
    New(Rc<str>, Many<Arg>),
    /// Where a chain with `?.` ends when it's cut short.
    Chain(Box<Expr>),
    Sequence(Many<Expr>),
}

#[derive(Debug)]
pub struct Arg {
    pub spread: bool,
    pub value: Expr,
}

#[derive(Debug)]
pub enum Key {
    Name(Rc<str>),
    Computed(Expr),
}

#[derive(Debug)]
pub enum Prop {
    Value(Key, Expr),
    Spread(Expr),
}

#[derive(Debug)]
pub enum Pattern {
    Name(Sym),
    /// A property or element to assign to.
    Place(Expr),
    Array(Many<Option<Slot>>, Option<Box<Pattern>>),
    Object(Many<(Key, Slot)>, Option<Sym>),
}

impl Key {
    fn depth(&self) -> u32 {
        if let Key::Computed(e) = self { e.depth } else { 0 }
    }
}

impl Pattern {
    fn names(&self, out: &mut Vec<Sym>) {
        match self {
            Pattern::Name(n) => out.push(*n),
            Pattern::Place(_) => {}
            Pattern::Array(slots, rest) => {
                slots.0.iter().flatten().for_each(|s| s.to.names(out));
                rest.iter().for_each(|r| r.names(out));
            }
            Pattern::Object(slots, rest) => {
                slots.0.iter().for_each(|(_, s)| s.to.names(out));
                out.extend(rest);
            }
        }
    }
    fn depth(&self) -> u32 {
        let slot = |s: &Slot| s.to.depth().max(s.default.as_ref().map_or(0, |e| e.depth));
        1 + match self {
            Pattern::Name(_) => 0,
            Pattern::Place(e) => e.depth,
            Pattern::Array(slots, rest) => {
                slots.0.iter().flatten().map(slot).max().unwrap_or(0).max(rest.as_ref().map_or(0, |r| r.depth()))
            }
            Pattern::Object(slots, _) => slots.0.iter().map(|(k, s)| k.depth().max(slot(s))).max().unwrap_or(0),
        }
    }
}

#[derive(Debug)]
pub struct Slot {
    pub to: Pattern,
    pub default: Option<Expr>,
}

#[derive(Debug)]
pub struct Function {
    pub name: Option<Sym>,
    pub params: Many<Slot>,
    pub rest: Option<Pattern>,
    pub body: Many<Stmt>,
    pub arrow: bool,
    depth: u32,
}

#[derive(Debug)]
pub struct Stmt {
    pub line: u32,
    pub kind: StmtKind,
}

#[derive(Debug)]
pub struct Block {
    pub body: Many<Stmt>,
    /// It declares names, so it needs a scope.
    pub scoped: bool,
}

#[derive(Debug)]
pub enum StmtKind {
    Expr(Expr),
    Declare { constant: bool, items: Many<(Pattern, Option<Expr>)> },
    Function(Sym, Rc<Function>),
    Return(Option<Expr>),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    Block(Block),
    For {
        init: Option<Box<Stmt>>,
        test: Option<Expr>,
        step: Option<Expr>,
        body: Box<Stmt>,
        label: Option<Sym>,
        /// The body makes functions, so each round needs its own variables.
        captures: bool,
    },
    /// `for (x of y)`, or `in` if `keys`.
    ForEach { to: Pattern, constant: bool, keys: bool, list: Expr, body: Box<Stmt>, label: Option<Sym> },
    While { test: Expr, body: Box<Stmt>, first: bool, label: Option<Sym> },
    Break(Option<Sym>),
    Continue(Option<Sym>),
    Switch(Expr, Many<(Option<Expr>, Many<Stmt>)>),
    Try { body: Block, catch: Option<(Option<Pattern>, Block)>, finally: Option<Block> },
    Throw(Expr),
    Empty,
}

/// All names in some code. There may be very many and the code runs very often,
/// so runs share them: this can't be cloned.
#[derive(Default, Debug)]
pub struct Names {
    /// How many words and signs the code has.
    pub size: usize,
    pub list: Vec<Rc<str>>,
    index: BTreeMap<Rc<str>, Sym>,
    /// What the code takes from other files, in the order it says so.
    pub imports: Vec<Import>,
    /// What it declares at the top, and whether it exports it.
    pub declares: Vec<(Rc<str>, bool)>,
    /// Where each file starts, if the code is made of several.
    pub files: Vec<(u32, Rc<str>)>,
}

#[derive(Clone, Debug)]
pub struct Import {
    pub line: u32,
    pub from: Rc<str>,
    pub names: Vec<Rc<str>>,
}

impl Names {
    pub fn find(&self, name: &str) -> Option<Sym> {
        self.index.get(name).copied()
    }
    pub fn get(&mut self, name: &str) -> Sym {
        if let Some(s) = self.index.get(name) {
            return *s;
        }
        let name: Rc<str> = name.into();
        self.list.push(name.clone());
        self.index.insert(name, self.list.len() as Sym - 1);
        self.list.len() as Sym - 1
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(Rc<str>),
    /// A text with `, or its start if there is a `${` after it. What is in that comes
    /// next, like any other code, so that nothing is read twice.
    Template(Rc<str>, bool),
    /// The text after a `}`, and whether there is another `${` after it.
    After(Rc<str>, bool),
    Word(Rc<str>),
    Punct(&'static str),
    End,
}

struct Token {
    tok: Tok,
    line: u32,
    /// First on its line, which can end the statement before it.
    fresh: bool,
}

mod ahead {
    use super::{Tok, Token};
    use alloc::vec::Vec;

    /// The code that hasn't been read yet. It can only go forward: reading a part
    /// again, with parts in it that are read again, takes twice as long for each
    /// level, so a few hundred bytes could take forever.
    pub struct Ahead {
        toks: Vec<Token>,
        at: usize,
    }
    impl Ahead {
        pub fn new(toks: Vec<Token>) -> Self {
            Ahead { toks, at: 0 }
        }
        pub fn next(&mut self) -> Tok {
            let t = self.look(0).tok.clone();
            self.at = (self.at + 1).min(self.toks.len() - 1);
            t
        }
        /// What comes after this many others, or the end.
        pub fn look(&self, n: usize) -> &Token {
            &self.toks[(self.at + n).min(self.toks.len() - 1)]
        }
        pub fn rest(&self) -> &[Token] {
            &self.toks[self.at..]
        }
    }
}
use ahead::Ahead;

const PUNCT: [&str; 57] = [
    ">>>=", "...", "===", "!==", "**=", "<<=", ">>=", ">>>", "&&=", "||=", "??=", "=>", "==", "!=", "<=", ">=", "&&",
    "||", "??", "?.", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<", ">>", "**", "{", "}", "(",
    ")", "[", "]", ";", ",", "<", ">", "+", "-", "*", "/", "%", "&", "|", "^", "!", "~", "?", ":", "=", ".",
];

const RESERVED: [&str; 31] = [
    "break", "case", "catch", "class", "const", "continue", "default", "delete", "do", "else", "export", "false",
    "finally", "for", "function", "if", "import", "in", "instanceof", "let", "new", "null", "return", "switch", "throw",
    "true", "try", "typeof", "var", "void", "while",
];

fn escape(chars: &[char], i: &mut usize, line: u32, out: &mut String) -> Result<()> {
    let c = *chars.get(*i).ok_or((line, "the text never ends".to_string()))?;
    *i += 1;
    let hex = |i: &mut usize, n: usize| -> Result<char> {
        let digits: String = chars[*i..].iter().take(n).collect();
        *i += digits.chars().count();
        Ok(u32::from_str_radix(&digits, 16).ok().and_then(char::from_u32).unwrap_or('\u{fffd}'))
    };
    out.push(match c {
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        '0' => '\0',
        '\n' => return Ok(()),
        'x' => hex(i, 2)?,
        'u' if chars.get(*i) == Some(&'{') => {
            let len = chars[*i..].iter().position(|c| *c == '}').ok_or((line, "bad \\u{…}".to_string()))?;
            *i += 1;
            let c = hex(i, len - 1)?;
            *i += 1;
            c
        }
        'u' => {
            let digits = |at: usize| -> Option<u32> {
                let s: String = chars.get(at..at + 4)?.iter().collect();
                u32::from_str_radix(&s, 16).ok()
            };
            // Characters outside the basic plane are written as two halves.
            match (digits(*i), chars.get(*i + 4..*i + 6), digits(*i + 6)) {
                (Some(a @ 0xd800..=0xdbff), Some(['\\', 'u']), Some(b @ 0xdc00..=0xdfff)) => {
                    *i += 10;
                    char::from_u32(0x10000 + ((a - 0xd800) << 10) + (b - 0xdc00)).unwrap_or('\u{fffd}')
                }
                _ => hex(i, 4)?,
            }
        }
        c => c,
    });
    Ok(())
}

fn tokens(src: &str, mut line: u32, room: &mut usize) -> Result<Vec<Token>> {
    let mut take = |bytes: usize, line: u32| {
        *room = room.checked_sub(bytes).ok_or((line, "this is too much code for one app: keep data in files, and the rest in more apps".to_string()))?;
        Ok::<(), (u32, String)>(())
    };
    // As characters, and once more in the tokens.
    take(src.len() * 5, line)?;
    let chars: Vec<char> = src.chars().collect();
    let (mut out, mut i, mut fresh) = (Vec::<Token>::new(), 0, true);
    // For each `${` that we're in: how many braces are open in it, and its line.
    let mut inside: Vec<(u32, u32)> = vec![];
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            fresh = true;
            i += 1;
            continue;
        }
        if c.is_whitespace() || c == '\u{feff}' {
            i += 1;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                line += (chars[i] == '\n') as u32;
                i += 1;
            }
            i += 2;
            continue;
        }
        take(PER_TOKEN, line)?;
        let at = line;
        let tok = if c.is_ascii_digit() || c == '.' && chars.get(i + 1).is_some_and(char::is_ascii_digit) {
            let radix = match chars.get(i + 1) {
                Some('x' | 'X') if c == '0' => 16,
                Some('b' | 'B') if c == '0' => 2,
                Some('o' | 'O') if c == '0' => 8,
                _ => 10,
            };
            let mut s = String::new();
            if radix != 10 {
                i += 2;
                while i < chars.len() && (chars[i].is_digit(radix) || chars[i] == '_') {
                    s.extend((chars[i] != '_').then_some(chars[i]));
                    i += 1;
                }
                Tok::Num(u64::from_str_radix(&s, radix).map_err(|_| (line, "that number can't be read".to_string()))? as f64)
            } else {
                while i < chars.len() {
                    let c = chars[i];
                    let sign = matches!(c, '+' | '-') && s.ends_with(['e', 'E']);
                    if !(c.is_ascii_digit() || matches!(c, '.' | '_' | 'e' | 'E') || sign) {
                        break;
                    }
                    s.extend((c != '_').then_some(c));
                    i += 1;
                }
                Tok::Num(s.parse().map_err(|_| (line, format!("{s} isn't a number")))?)
            }
        } else if c.is_alphabetic() || c == '_' || c == '$' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '$') {
                i += 1;
            }
            Tok::Word(chars[start..i].iter().collect::<String>().into())
        } else if c == '"' || c == '\'' {
            let mut s = String::new();
            i += 1;
            loop {
                match chars.get(i) {
                    None | Some('\n') => return Err((at, "a text is missing its closing quote".into())),
                    Some('\\') => {
                        i += 1;
                        escape(&chars, &mut i, line, &mut s)?;
                    }
                    Some(q) if *q == c => break,
                    Some(o) => {
                        s.push(*o);
                        i += 1;
                    }
                }
            }
            i += 1;
            Tok::Str(s.into())
        } else if c == '`' {
            i += 1;
            let (text, more) = piece(&chars, &mut i, &mut line)?;
            if more {
                inside.push((0, at));
            }
            Tok::Template(text, more)
        } else if let ('}', Some((0, _))) = (c, inside.last()) {
            i += 1;
            let (text, more) = piece(&chars, &mut i, &mut line)?;
            if !more {
                inside.pop();
            }
            Tok::After(text, more)
        } else {
            let rest: String = chars[i..].iter().take(4).collect();
            let p = PUNCT.iter().find(|p| rest.starts_with(**p)).ok_or((line, format!("unexpected {c}")))?;
            // `a?.5:b` is a condition, not a chain.
            let p = if *p == "?." && chars.get(i + 2).is_some_and(char::is_ascii_digit) { "?" } else { p };
            if p == "/" {
                let value = matches!(out.last().map(|t| &t.tok), Some(Tok::Num(_) | Tok::Str(_) | Tok::Template(_, false) | Tok::After(_, false) | Tok::Punct(")" | "]" | "}")));
                let word = matches!(out.last().map(|t| &t.tok), Some(Tok::Word(w)) if !RESERVED.contains(&&**w));
                if !value && !word {
                    return Err((line, "regular expressions aren't supported: use includes, split or indexOf".into()));
                }
            }
            i += p.len();
            if let Some((open, _)) = inside.last_mut() {
                *open = *open + (p == "{") as u32 - (p == "}") as u32;
            }
            Tok::Punct(p)
        };
        out.push(Token { tok, line: at, fresh });
        fresh = false;
    }
    if let Some((_, line)) = inside.last() {
        return Err((*line, "a ${ is missing its }".into()));
    }
    out.push(Token { tok: Tok::End, line, fresh: true });
    Ok(out)
}

/// The text up to the next `${` or the closing `, and whether it's a `${`.
fn piece(chars: &[char], i: &mut usize, line: &mut u32) -> Result<(Rc<str>, bool)> {
    let (at, mut s) = (*line, String::new());
    loop {
        match chars.get(*i) {
            None => return Err((at, "a text is missing its closing `".into())),
            Some('`') => {
                *i += 1;
                return Ok((s.into(), false));
            }
            Some('\\') => {
                *i += 1;
                *line += (chars.get(*i) == Some(&'\n')) as u32;
                escape(chars, i, *line, &mut s)?;
            }
            Some('$') if chars.get(*i + 1) == Some(&'{') => {
                *i += 2;
                return Ok((s.into(), true));
            }
            Some(o) => {
                *line += (*o == '\n') as u32;
                s.push(*o);
                *i += 1;
            }
        }
    }
}

pub fn parse(src: &str, names: &mut Names) -> Result<Vec<Stmt>> {
    let toks = tokens(src, 1, &mut MAX_MEMORY.clone())?;
    names.size = toks.len();
    let mut p = Parser { ahead: Ahead::new(toks), names, nesting: 0, deepest: 0, functions: 0 };
    let mut out = vec![];
    while !p.is_end() {
        if p.is("import") {
            p.import()?;
            continue;
        }
        let exported = p.eat("export");
        if exported && !["function", "let", "const", "var"].iter().any(|w| p.is(w)) {
            return p.fail("only `export function`, `export let` and `export const` work");
        }
        let s = p.statement()?;
        p.declared(&s, exported);
        out.push(s);
    }
    Ok(out)
}

struct Parser<'a> {
    ahead: Ahead,
    names: &'a mut Names,
    nesting: u32,
    deepest: u32,
    /// How many functions have been read, to see which loops make some.
    functions: u32,
}

/// Binary operators by how tightly they bind.
fn strength(op: &str) -> Option<u8> {
    Some(match op {
        "??" => 1,
        "||" => 2,
        "&&" => 3,
        "|" => 4,
        "^" => 5,
        "&" => 6,
        "==" | "!=" | "===" | "!==" => 7,
        "<" | ">" | "<=" | ">=" | "in" | "instanceof" => 8,
        "<<" | ">>" | ">>>" => 9,
        "+" | "-" => 10,
        "*" | "/" | "%" => 11,
        "**" => 12,
        _ => return None,
    })
}

impl Parser<'_> {
    fn tok(&self) -> &Tok {
        &self.ahead.look(0).tok
    }
    fn line(&self) -> u32 {
        self.ahead.look(0).line
    }
    fn is_end(&self) -> bool {
        *self.tok() == Tok::End
    }
    fn next(&mut self) -> Tok {
        self.ahead.next()
    }
    fn is(&self, p: &str) -> bool {
        self.is_after(0, p)
    }
    /// Whether this comes after so many others.
    fn is_after(&self, n: usize, p: &str) -> bool {
        match &self.ahead.look(n).tok {
            Tok::Punct(q) => *q == p,
            Tok::Word(w) => **w == *p,
            _ => false,
        }
    }
    fn eat(&mut self, p: &str) -> bool {
        let yes = self.is(p);
        if yes {
            self.next();
        }
        yes
    }
    fn expect(&mut self, p: &str) -> Result<()> {
        if self.eat(p) { Ok(()) } else { self.fail(&format!("expected {p} but found {}", self.found())) }
    }
    fn found(&self) -> String {
        match self.tok() {
            Tok::Num(n) => format!("{n}"),
            Tok::Str(s) => format!("\"{}\"", s.chars().take(20).collect::<String>()),
            Tok::Template(..) => "a `text`".into(),
            Tok::After(..) => "}".into(),
            Tok::Word(w) => w.to_string(),
            Tok::Punct(p) => p.to_string(),
            Tok::End => "the end of the code".into(),
        }
    }
    fn fail<T>(&self, why: &str) -> Result<T> {
        Err((self.line(), why.into()))
    }

    fn deeper<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.nesting >= MAX_NESTING {
            return self.fail("this is nested too deeply");
        }
        self.nesting += 1;
        let out = f(self);
        self.nesting -= 1;
        out
    }

    fn make(&mut self, line: u32, kind: Kind) -> Result<Expr> {
        let of = |a: &Many<Arg>| a.0.iter().map(|a| a.value.depth).max().unwrap_or(0);
        let depth = 1 + match &kind {
            Kind::Template(_, e) | Kind::Sequence(e) => e.0.iter().map(|e| e.depth).max().unwrap_or(0),
            Kind::Array(a) | Kind::New(_, a) => of(a),
            Kind::Object(p) => {
                let deep = |p: &Prop| match p {
                    Prop::Value(k, e) => k.depth().max(e.depth),
                    Prop::Spread(e) => e.depth,
                };
                p.0.iter().map(deep).max().unwrap_or(0)
            }
            Kind::Function(f) => f.depth,
            Kind::Unary(_, a) | Kind::Member(a, ..) | Kind::Chain(a) => a.depth,
            Kind::Assign(to, _, a) => a.depth.max(to.depth()),
            Kind::Update { target, .. } => target.depth(),
            Kind::Binary(_, a, b) | Kind::Logic(_, a, b) | Kind::Index(a, b, _) => a.depth.max(b.depth),
            Kind::Cond(a, b, c) => a.depth.max(b.depth).max(c.depth),
            Kind::Call(a, b, _) => a.depth.max(of(b)),
            _ => 0,
        };
        self.deepest = self.deepest.max(depth);
        if depth > MAX_DEPTH {
            return Err((line, "this expression is too long: split it up".into()));
        }
        Ok(Expr { line, depth, kind })
    }

    fn name(&mut self) -> Result<Rc<str>> {
        match self.tok() {
            Tok::Word(w) if !RESERVED.contains(&&**w) => {
                let w = w.clone();
                self.next();
                Ok(w)
            }
            _ => self.fail(&format!("expected a name but found {}", self.found())),
        }
    }
    fn symbol(&mut self) -> Result<Sym> {
        let n = self.name()?;
        Ok(self.names.get(&n))
    }

    /// `import {a, b} from "./x.js"`, or without names. The file itself is put
    /// in front of this one, so all that's left to do is to remember it.
    fn import(&mut self) -> Result<()> {
        const HOW: &str = "write imports as `import {a, b} from \"./file.js\"`";
        let line = self.line();
        self.next();
        let mut names = vec![];
        if self.eat("{") {
            while !self.eat("}") {
                names.push(self.name()?);
                if !self.eat(",") && !self.is("}") {
                    return self.fail(HOW);
                }
            }
            self.expect("from")?;
        }
        let Tok::Str(from) = self.tok().clone() else { return self.fail(HOW) };
        self.next();
        self.names.imports.push(Import { line, from, names });
        self.end_statement()
    }

    fn declared(&mut self, s: &Stmt, exported: bool) {
        let mut new = vec![];
        match &s.kind {
            StmtKind::Function(name, _) => new.push(*name),
            StmtKind::Declare { items, .. } => items.0.iter().for_each(|(to, _)| to.names(&mut new)),
            _ => {}
        }
        self.names.declares.extend(new.into_iter().map(|n| (self.names.list[n as usize].clone(), exported)));
    }

    fn end_statement(&mut self) -> Result<()> {
        if self.eat(";") || self.is("}") || self.ahead.look(0).fresh {
            Ok(())
        } else {
            self.fail(&format!("unexpected {}", self.found()))
        }
    }

    fn block(&mut self) -> Result<Block> {
        self.expect("{")?;
        let mut body = vec![];
        while !self.eat("}") {
            if self.is_end() {
                return self.fail("a { is missing its }");
            }
            body.push(self.statement()?);
        }
        let scoped = body.iter().any(|s| matches!(s.kind, StmtKind::Declare { .. } | StmtKind::Function(..)));
        Ok(Block { body: many(body), scoped })
    }

    fn statement(&mut self) -> Result<Stmt> {
        self.deeper(|p| {
            let line = p.line();
            Ok(Stmt { line, kind: p.statement_kind(None)? })
        })
    }

    fn statement_kind(&mut self, label: Option<Sym>) -> Result<StmtKind> {
        if self.is("{") {
            return Ok(StmtKind::Block(self.block()?));
        }
        if self.eat(";") {
            return Ok(StmtKind::Empty);
        }
        let Tok::Word(word) = self.tok().clone() else { return self.expression_statement() };
        match &*word {
            "let" | "const" | "var" => {
                let kind = self.declaration()?;
                self.end_statement()?;
                Ok(kind)
            }
            "function" => {
                self.next();
                let name = self.symbol()?;
                Ok(StmtKind::Function(name, self.function(Some(name))?))
            }
            "return" => {
                self.next();
                let none = self.is(";") || self.is("}") || self.ahead.look(0).fresh;
                let value = if none { None } else { Some(self.expression()?) };
                self.end_statement()?;
                Ok(StmtKind::Return(value))
            }
            "if" => {
                self.next();
                self.expect("(")?;
                let test = self.expression()?;
                self.expect(")")?;
                let yes = Box::new(self.statement()?);
                let no = if self.eat("else") { Some(Box::new(self.statement()?)) } else { None };
                Ok(StmtKind::If(test, yes, no))
            }
            "for" => self.for_loop(label),
            "while" => {
                self.next();
                self.expect("(")?;
                let test = self.expression()?;
                self.expect(")")?;
                Ok(StmtKind::While { test, body: Box::new(self.statement()?), first: false, label })
            }
            "do" => {
                self.next();
                let body = Box::new(self.statement()?);
                self.expect("while")?;
                self.expect("(")?;
                let test = self.expression()?;
                self.expect(")")?;
                self.eat(";");
                Ok(StmtKind::While { test, body, first: true, label })
            }
            "break" | "continue" => {
                self.next();
                let named = !self.ahead.look(0).fresh && matches!(self.tok(), Tok::Word(_));
                let label = if named { Some(self.symbol()?) } else { None };
                self.end_statement()?;
                Ok(if &*word == "break" { StmtKind::Break(label) } else { StmtKind::Continue(label) })
            }
            "switch" => self.switch(),
            "try" => {
                self.next();
                let body = self.block()?;
                let catch = if self.eat("catch") {
                    let name = if self.eat("(") {
                        let p = self.pattern()?;
                        self.expect(")")?;
                        Some(p)
                    } else {
                        None
                    };
                    Some((name, self.block()?))
                } else {
                    None
                };
                let finally = if self.eat("finally") { Some(self.block()?) } else { None };
                Ok(StmtKind::Try { body, catch, finally })
            }
            "throw" => {
                self.next();
                let e = self.expression()?;
                self.end_statement()?;
                Ok(StmtKind::Throw(e))
            }
            "class" => self.fail("classes aren't supported: use plain objects and functions"),
            "import" | "export" => self.fail("import and export aren't supported: everything is built in"),
            "async" | "await" => self.fail("async code isn't supported: react to event(e) instead"),
            _ if self.is_after(1, ":") && !RESERVED.contains(&&*word) => {
                let label = self.symbol()?;
                self.next();
                self.deeper(|p| p.statement_kind(Some(label)))
            }
            _ => self.expression_statement(),
        }
    }

    fn expression_statement(&mut self) -> Result<StmtKind> {
        let e = self.expression()?;
        self.end_statement()?;
        Ok(StmtKind::Expr(e))
    }

    fn declaration(&mut self) -> Result<StmtKind> {
        let constant = self.is("const");
        self.next();
        let first = self.pattern()?;
        self.declare(constant, first)
    }

    /// The rest of a declaration, after its first name.
    fn declare(&mut self, constant: bool, mut to: Pattern) -> Result<StmtKind> {
        let mut items = vec![];
        loop {
            let value = if self.eat("=") { Some(self.assignment()?) } else { None };
            items.push((to, value));
            if !self.eat(",") {
                return Ok(StmtKind::Declare { constant, items: many(items) });
            }
            to = self.pattern()?;
        }
    }

    fn for_loop(&mut self, label: Option<Sym>) -> Result<StmtKind> {
        self.next();
        self.expect("(")?;
        let line = self.line();
        let init = if ["let", "const", "var"].iter().any(|w| self.is(w)) {
            let constant = self.is("const");
            self.next();
            let to = self.pattern()?;
            if self.is("of") || self.is("in") {
                let keys = self.is("in");
                self.next();
                let list = self.expression()?;
                self.expect(")")?;
                return Ok(StmtKind::ForEach { to, constant, keys, list, body: Box::new(self.statement()?), label });
            }
            Some(self.declare(constant, to)?)
        } else if self.is(";") {
            None
        } else {
            Some(StmtKind::Expr(self.expression()?))
        };
        let init = init.map(|kind| Box::new(Stmt { line, kind }));
        self.expect(";")?;
        let test = if self.is(";") { None } else { Some(self.expression()?) };
        self.expect(";")?;
        let step = if self.is(")") { None } else { Some(self.expression()?) };
        self.expect(")")?;
        let before = self.functions;
        let body = Box::new(self.statement()?);
        Ok(StmtKind::For { init, test, step, body, label, captures: self.functions > before })
    }

    fn switch(&mut self) -> Result<StmtKind> {
        self.next();
        self.expect("(")?;
        let value = self.expression()?;
        self.expect(")")?;
        self.expect("{")?;
        let mut cases: Vec<(Option<Expr>, Vec<Stmt>)> = vec![];
        while !self.eat("}") {
            if self.eat("case") {
                let e = self.expression()?;
                cases.push((Some(e), vec![]));
                self.expect(":")?;
            } else if self.eat("default") {
                cases.push((None, vec![]));
                self.expect(":")?;
            } else {
                let s = self.statement()?;
                match cases.last_mut() {
                    Some((_, body)) => body.push(s),
                    None => return self.fail("expected case"),
                }
            }
        }
        let cases = cases.into_iter().map(|(test, body)| (test, many(body))).collect();
        Ok(StmtKind::Switch(value, many(cases)))
    }

    /// Parameters and body, from the opening parenthesis.
    fn function(&mut self, name: Option<Sym>) -> Result<Rc<Function>> {
        if self.is("*") {
            return self.fail("generators aren't supported");
        }
        let outer = core::mem::take(&mut self.deepest);
        self.expect("(")?;
        let (params, rest) = self.params()?;
        let body = self.block()?.body;
        self.finish_function(outer, Function { name, params, rest, body, arrow: false, depth: 0 })
    }

    fn finish_function(&mut self, outer: u32, mut f: Function) -> Result<Rc<Function>> {
        self.functions += 1;
        f.depth = self.deepest + 1;
        self.deepest = outer.max(f.depth);
        Ok(Rc::new(f))
    }

    fn params(&mut self) -> Result<(Many<Slot>, Option<Pattern>)> {
        let mut params = vec![];
        while !self.eat(")") {
            if self.eat("...") {
                let rest = self.pattern()?;
                self.expect(")")?;
                return Ok((many(params), Some(rest)));
            }
            params.push(self.slot()?);
            if !self.is(")") {
                self.expect(",")?;
            }
        }
        Ok((many(params), None))
    }

    fn slot(&mut self) -> Result<Slot> {
        let to = self.pattern()?;
        self.default(to)
    }

    fn default(&mut self, to: Pattern) -> Result<Slot> {
        let default = if self.eat("=") { Some(self.assignment()?) } else { None };
        Ok(Slot { to, default })
    }

    fn pattern(&mut self) -> Result<Pattern> {
        self.deeper(|p| {
            if p.eat("[") {
                let mut slots = vec![];
                while !p.eat("]") {
                    if p.eat("...") {
                        let rest = p.pattern()?;
                        p.expect("]")?;
                        return Ok(Pattern::Array(many(slots), Some(Box::new(rest))));
                    }
                    slots.push(if p.is(",") { None } else { Some(p.slot()?) });
                    if !p.is("]") {
                        p.expect(",")?;
                    }
                }
                return Ok(Pattern::Array(many(slots), None));
            }
            if p.eat("{") {
                let mut slots = vec![];
                while !p.eat("}") {
                    if p.eat("...") {
                        let rest = p.symbol()?;
                        p.expect("}")?;
                        return Ok(Pattern::Object(many(slots), Some(rest)));
                    }
                    // `{a}` is short for `{a: a}`.
                    let short = matches!(p.tok(), Tok::Word(w) if !RESERVED.contains(&&**w));
                    let key = p.key()?;
                    let slot = match &key {
                        _ if p.eat(":") => p.slot()?,
                        Key::Name(name) if short => {
                            let to = Pattern::Name(p.names.get(name));
                            p.default(to)?
                        }
                        _ => return p.fail(&format!("expected : but found {}", p.found())),
                    };
                    slots.push((key, slot));
                    if !p.is("}") {
                        p.expect(",")?;
                    }
                }
                return Ok(Pattern::Object(many(slots), None));
            }
            Ok(Pattern::Name(p.symbol()?))
        })
    }

    fn key(&mut self) -> Result<Key> {
        if !matches!(self.tok(), Tok::Word(_) | Tok::Str(_) | Tok::Num(_) | Tok::Punct("[")) {
            return self.fail(&format!("expected a property name but found {}", self.found()));
        }
        match self.next() {
            Tok::Word(w) => Ok(Key::Name(w)),
            Tok::Str(s) => Ok(Key::Name(s)),
            Tok::Num(n) => Ok(Key::Name(crate::run::number(n).into())),
            _ => {
                let e = self.assignment()?;
                self.expect("]")?;
                Ok(Key::Computed(e))
            }
        }
    }

    pub fn expression(&mut self) -> Result<Expr> {
        let line = self.line();
        let first = self.assignment()?;
        if !self.is(",") {
            return Ok(first);
        }
        let mut all = vec![first];
        while self.eat(",") {
            all.push(self.assignment()?);
        }
        self.make(line, Kind::Sequence(many(all)))
    }

    fn assignment(&mut self) -> Result<Expr> {
        self.deeper(Self::assignment_inner)
    }

    fn assignment_inner(&mut self) -> Result<Expr> {
        let line = self.line();
        if self.is("async") && !self.ahead.look(1).fresh && matches!(self.ahead.look(1).tok, Tok::Word(_) | Tok::Punct("(")) {
            return self.fail("async code isn't supported: react to event(e) instead");
        }
        if self.arrow_ahead() {
            let outer = core::mem::take(&mut self.deepest);
            let (params, rest) = if self.eat("(") {
                self.params()?
            } else {
                (many(vec![Slot { to: Pattern::Name(self.symbol()?), default: None }]), None)
            };
            self.expect("=>")?;
            let body = if self.is("{") {
                self.block()?.body
            } else {
                let line = self.line();
                many(vec![Stmt { line, kind: StmtKind::Return(Some(self.assignment()?)) }])
            };
            let f = self.finish_function(outer, Function { name: None, params, rest, body, arrow: true, depth: 0 })?;
            return self.make(line, Kind::Function(f));
        }
        let left = self.binary(0)?;
        if self.eat("?") {
            let yes = self.assignment()?;
            self.expect(":")?;
            let no = self.assignment()?;
            return self.make(line, Kind::Cond(Box::new(left), Box::new(yes), Box::new(no)));
        }
        let op = match self.tok() {
            Tok::Punct("=") => "",
            Tok::Punct(p) if p.ends_with('=') && !matches!(*p, "==" | "===" | "!=" | "!==" | "<=" | ">=") => &p[..p.len() - 1],
            _ => return Ok(left),
        };
        let to = self.target(left, op.is_empty())?;
        self.next();
        let value = self.assignment()?;
        self.make(line, Kind::Assign(Box::new(to), op, Box::new(value)))
    }

    /// Turn what was read as a value into a place to assign to.
    fn target(&self, e: Expr, patterns: bool) -> Result<Pattern> {
        let line = e.line;
        let slot = |e: Expr| -> Result<Slot> {
            match e.kind {
                Kind::Assign(to, "", default) => Ok(Slot { to: *to, default: Some(*default) }),
                _ => Ok(Slot { to: self.target(e, true)?, default: None }),
            }
        };
        match e.kind {
            Kind::Var(s) => Ok(Pattern::Name(s)),
            Kind::Member(_, _, false) | Kind::Index(_, _, false) => Ok(Pattern::Place(e)),
            Kind::Array(items) if patterns => {
                let (mut slots, mut rest) = (vec![], None);
                for a in items.0 {
                    if a.spread {
                        rest = Some(Box::new(self.target(a.value, true)?));
                    } else {
                        slots.push(Some(slot(a.value)?));
                    }
                }
                Ok(Pattern::Array(many(slots), rest))
            }
            Kind::Object(props) if patterns => {
                let mut slots = vec![];
                for p in props.0 {
                    match p {
                        Prop::Value(k, v) => slots.push((k, slot(v)?)),
                        Prop::Spread(_) => return Err((line, "... can't be used here".into())),
                    }
                }
                Ok(Pattern::Object(many(slots), None))
            }
            _ => Err((line, "this can't be assigned to".into())),
        }
    }

    fn arrow_ahead(&self) -> bool {
        if matches!(self.tok(), Tok::Word(w) if !RESERVED.contains(&&**w)) {
            return self.is_after(1, "=>");
        }
        if !self.is("(") {
            return false;
        }
        let mut depth = 0;
        for (i, t) in self.ahead.rest().iter().enumerate() {
            match t.tok {
                Tok::Punct("(" | "[" | "{") => depth += 1,
                Tok::Punct(")" | "]" | "}") => {
                    depth -= 1;
                    if depth == 0 {
                        return self.is_after(i + 1, "=>");
                    }
                }
                _ => {}
            }
        }
        false
    }

    fn binary(&mut self, min: u8) -> Result<Expr> {
        let line = self.line();
        let mut left = self.unary()?;
        loop {
            let op: &'static str = match self.tok() {
                Tok::Punct(p) => p,
                Tok::Word(w) if **w == *"in" => "in",
                Tok::Word(w) if **w == *"instanceof" => "instanceof",
                _ => return Ok(left),
            };
            let Some(s) = strength(op).filter(|s| *s > min) else { return Ok(left) };
            self.next();
            // Powers group from the right.
            let right = Box::new(self.deeper(|p| p.binary(if op == "**" { s - 1 } else { s }))?);
            let l = Box::new(left);
            let kind = if s <= 3 { Kind::Logic(op, l, right) } else { Kind::Binary(op, l, right) };
            left = self.make(line, kind)?;
        }
    }

    fn unary(&mut self) -> Result<Expr> {
        let line = self.line();
        let op = match self.tok() {
            Tok::Punct(p @ ("!" | "-" | "+" | "~" | "++" | "--")) => *p,
            Tok::Word(w) => match &**w {
                "typeof" => "typeof",
                "delete" => "delete",
                "void" => "void",
                "await" => return self.fail("async code isn't supported: react to event(e) instead"),
                _ => return self.postfix(),
            },
            _ => return self.postfix(),
        };
        self.next();
        let value = self.deeper(Self::unary)?;
        if op == "++" || op == "--" {
            let target = Box::new(self.target(value, false)?);
            return self.make(line, Kind::Update { target, add: if op == "++" { 1.0 } else { -1.0 }, prefix: true });
        }
        self.make(line, Kind::Unary(op, Box::new(value)))
    }

    fn postfix(&mut self) -> Result<Expr> {
        let e = self.chain()?;
        let add = match self.tok() {
            Tok::Punct("++") if !self.ahead.look(0).fresh => 1.0,
            Tok::Punct("--") if !self.ahead.look(0).fresh => -1.0,
            _ => return Ok(e),
        };
        let line = self.line();
        self.next();
        let target = Box::new(self.target(e, false)?);
        self.make(line, Kind::Update { target, add, prefix: false })
    }

    fn chain(&mut self) -> Result<Expr> {
        let mut e = self.primary()?;
        let mut optional = false;
        loop {
            let line = self.line();
            let maybe = self.eat("?.");
            optional |= maybe;
            if self.eat("(") {
                let args = self.args(")")?;
                e = self.make(line, Kind::Call(Box::new(e), args, maybe))?;
            } else if self.eat("[") {
                let i = self.expression()?;
                self.expect("]")?;
                e = self.make(line, Kind::Index(Box::new(e), Box::new(i), maybe))?;
            } else if maybe || self.eat(".") {
                let Tok::Word(name) = self.tok().clone() else {
                    return self.fail(&format!("expected a property name but found {}", self.found()));
                };
                self.next();
                e = self.make(line, Kind::Member(Box::new(e), name, maybe))?;
            } else if matches!(self.tok(), Tok::Template(..)) && !self.ahead.look(0).fresh {
                return self.fail("tagged texts aren't supported");
            } else if optional {
                return self.make(line, Kind::Chain(Box::new(e)));
            } else {
                return Ok(e);
            }
        }
    }

    fn args(&mut self, end: &str) -> Result<Many<Arg>> {
        let mut out = vec![];
        while !self.eat(end) {
            let spread = self.eat("...");
            out.push(Arg { spread, value: self.assignment()? });
            if !self.is(end) {
                self.expect(",")?;
            }
        }
        Ok(many(out))
    }

    fn primary(&mut self) -> Result<Expr> {
        let line = self.line();
        if matches!(self.tok(), Tok::End | Tok::After(..)) || matches!(self.tok(), Tok::Punct(p) if !["(", "[", "{"].contains(p)) {
            return self.fail(&format!("unexpected {}", self.found()));
        }
        let kind = match self.next() {
            Tok::Num(n) => Kind::Num(n),
            Tok::Str(s) => Kind::Str(s),
            Tok::Template(text, mut more) => {
                let (mut texts, mut values) = (vec![text], vec![]);
                while more {
                    values.push(self.expression()?);
                    let Tok::After(text, another) = self.tok().clone() else {
                        return self.fail(&format!("unexpected {} inside ${{ }}", self.found()));
                    };
                    self.next();
                    texts.push(text);
                    more = another;
                }
                Kind::Template(many(texts), many(values))
            }
            Tok::Punct("(") => {
                let e = self.expression()?;
                self.expect(")")?;
                return Ok(e);
            }
            Tok::Punct("[") => Kind::Array(self.args("]")?),
            Tok::Punct(_) | Tok::End | Tok::After(..) => self.object()?,
            Tok::Word(w) => match &*w {
                "true" => Kind::Bool(true),
                "false" => Kind::Bool(false),
                "null" => Kind::Null,
                "undefined" => Kind::Undefined,
                "function" => {
                    let name = if self.is("(") || self.is("*") { None } else { Some(self.symbol()?) };
                    Kind::Function(self.function(name)?)
                }
                "new" => {
                    let what = self.name()?;
                    let args = if self.eat("(") { self.args(")")? } else { many(vec![]) };
                    Kind::New(what, args)
                }
                "class" => return Err((line, "classes aren't supported: use plain objects and functions".into())),
                w if RESERVED.contains(&w) => return Err((line, format!("unexpected {w}"))),
                w => Kind::Var(self.names.get(w)),
            },
        };
        self.make(line, kind)
    }

    fn object(&mut self) -> Result<Kind> {
        let mut props = vec![];
        while !self.eat("}") {
            if self.eat("...") {
                props.push(Prop::Spread(self.assignment()?));
            } else {
                let line = self.line();
                if (self.is("get") || self.is("set") || self.is("async")) && matches!(self.ahead.look(1).tok, Tok::Word(_)) {
                    return self.fail("get, set and async aren't supported in objects");
                }
                let shorthand = match self.tok() {
                    Tok::Word(w) if !RESERVED.contains(&&**w) => Some(w.clone()),
                    _ => None,
                };
                let key = self.key()?;
                let value = if self.eat(":") {
                    self.assignment()?
                } else if self.is("(") {
                    let f = self.function(None)?;
                    self.make(line, Kind::Function(f))?
                } else if let Some(w) = shorthand {
                    let s = self.names.get(&w);
                    let e = self.make(line, Kind::Var(s))?;
                    // `{a = 1}` only means something as a pattern.
                    if self.eat("=") {
                        let default = Box::new(self.assignment()?);
                        self.make(line, Kind::Assign(Box::new(Pattern::Name(s)), "", default))?
                    } else {
                        e
                    }
                } else {
                    return self.fail(&format!("expected : but found {}", self.found()));
                };
                props.push(Prop::Value(key, value));
            }
            if !self.is("}") {
                self.expect(",")?;
            }
        }
        Ok(Kind::Object(many(props)))
    }
}
