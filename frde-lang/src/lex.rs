//! Text to tokens.
use crate::util::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum T {
    Eof,
    Ident,
    Life,
    Int,
    Float,
    Str,
    ByteStr,
    CStr,
    Char,
    Byte,
    /// Any punctuation, as its text in `sym`.
    P(P),
    /// Something that a macro was given, and that is parsed already. `sym` is its number.
    Done,
}

/// Whether it's a word of the language, that nothing else can be called.
pub fn is_keyword(s: Sym) -> bool {
    s.0 > 0 && s.0 < kw::LastKeyword.0
}

macro_rules! punct {
    ($($name:ident $text:literal)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
        #[repr(u8)]
        pub enum P { $($name),* }
        impl P {
            pub const TEXT: &'static [&'static str] = &[$($text),*];
            pub fn text(self) -> &'static str { P::TEXT[self as usize] }
        }
    };
}
punct! {
    LParen "(" RParen ")" LBrack "[" RBrack "]" LBrace "{" RBrace "}" Comma "," Semi ";" Colon ":" PathSep "::" Arrow "->" FatArrow "=>" Dot "." DotDot ".." DotDotEq "..=" DotDotDot "..."
    Plus "+" Minus "-" Star "*" Slash "/" Percent "%" Caret "^" Not "!" And "&" Or "|" AndAnd "&&" OrOr "||" Shl "<<" Shr ">>"
    PlusEq "+=" MinusEq "-=" StarEq "*=" SlashEq "/=" PercentEq "%=" CaretEq "^=" AndEq "&=" OrEq "|=" ShlEq "<<=" ShrEq ">>="
    Eq "=" EqEq "==" Ne "!=" Lt "<" Gt ">" Le "<=" Ge ">=" At "@" Question "?" Pound "#" Dollar "$"
}

#[derive(Clone, Copy, Debug)]
pub struct Token {
    pub t: T,
    /// The name, or the text of a literal.
    pub sym: Sym,
    /// Which expansion of a macro it was written in, so that names in there stay apart.
    pub ctx: u32,
    pub span: Span,
}

pub fn lex(f: &'static File) -> Vec<Token> {
    let s = f.text;
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len() / 4 + 8);
    let mut i = 0;
    let at = |i: usize| *b.get(i).unwrap_or(&0);
    if s.starts_with("#!") && !s.starts_with("#![") {
        while i < b.len() && b[i] != b'\n' {
            i += 1;
        }
    }
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c >= 128;
    while i < b.len() {
        let c = b[i];
        let from = i;
        let span = Span(f.start + i as u32);
        let mut put = |t: T, sym: Sym| out.push(Token { t, sym, ctx: 0, span });
        match c {
            b' ' | b'\n' | b'\t' | b'\r' => i += 1,
            b'/' if at(i + 1) == b'/' => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if at(i + 1) == b'*' => {
                let mut depth = 0;
                loop {
                    if i >= b.len() {
                        error(span, "this comment never ends");
                        break;
                    } else if b[i..].starts_with(b"/*") {
                        depth += 1;
                        i += 2;
                    } else if b[i..].starts_with(b"*/") {
                        depth -= 1;
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        i += 1;
                    }
                }
            }
            b'r' | b'b' | b'c' if raw_string(b, i).is_some() => {
                let (start, hashes) = raw_string(b, i).unwrap();
                let mut j = start;
                loop {
                    if j >= b.len() {
                        error(span, "this text never ends");
                        break;
                    }
                    if b[j] == b'"' && b[j + 1..].iter().take_while(|c| **c == b'#').count() >= hashes {
                        break;
                    }
                    j += 1;
                }
                put(if c == b'b' { T::ByteStr } else if c == b'c' { T::CStr } else { T::Str }, sym(&s[start..j.min(b.len())]));
                i = j + 1 + hashes;
            }
            b'b' if at(i + 1) == b'"' => {
                let (v, end) = string(f, i + 2, true);
                put(T::ByteStr, latin(&v));
                i = end;
            }
            b'c' if at(i + 1) == b'"' => {
                let (v, end) = string(f, i + 2, false);
                put(T::CStr, sym(std::str::from_utf8(&v).unwrap()));
                i = end;
            }
            b'"' => {
                let (v, end) = string(f, i + 1, false);
                put(T::Str, sym(std::str::from_utf8(&v).unwrap_or("")));
                i = end;
            }
            b'b' if at(i + 1) == b'\'' => {
                let (v, end) = one(f, i + 2, true);
                put(T::Byte, sym(&v.to_string()));
                i = end + 1;
            }
            b'\'' => {
                // A lifetime or label has no quote after it.
                let next = s[i + 1..].chars().next().unwrap_or(' ');
                let after = at(i + 1 + next.len_utf8());
                if next != '\\' && after != b'\'' && word(next.to_string().as_bytes()[0]) {
                    i += 1;
                    while word(at(i)) {
                        i += 1;
                    }
                    put(T::Life, sym(&s[from..i]));
                } else {
                    let (v, end) = one(f, i + 1, false);
                    put(T::Char, sym(&v.to_string()));
                    if at(end) != b'\'' {
                        error(span, "this character never ends");
                    }
                    i = end + 1;
                }
            }
            b'0'..=b'9' => {
                let mut float = false;
                if c == b'0' && matches!(at(i + 1), b'x' | b'b' | b'o') {
                    i += 2;
                    while word(at(i)) {
                        i += 1;
                    }
                } else {
                    // After a dot, as in `x.0.1`, only whole numbers.
                    let field = matches!(out.last(), Some(Token { t: T::P(P::Dot), .. }));
                    while at(i).is_ascii_digit() || at(i) == b'_' {
                        i += 1;
                    }
                    if !field {
                        if at(i) == b'.' && at(i + 1) != b'.' && !(word(at(i + 1)) && !at(i + 1).is_ascii_digit()) {
                            float = true;
                            i += 1;
                            while at(i).is_ascii_digit() || at(i) == b'_' {
                                i += 1;
                            }
                        }
                        if matches!(at(i), b'e' | b'E') && (at(i + 1).is_ascii_digit() || matches!(at(i + 1), b'-' | b'+') && at(i + 2).is_ascii_digit()) {
                            float = true;
                            i += 2;
                            while at(i).is_ascii_digit() || at(i) == b'_' {
                                i += 1;
                            }
                        }
                        while word(at(i)) {
                            i += 1;
                        }
                    }
                }
                let text = &s[from..i];
                let float = float || !text.starts_with("0x") && (text.ends_with("f32") || text.ends_with("f64"));
                out.push(Token { t: if float { T::Float } else { T::Int }, sym: sym(text), ctx: 0, span });
            }
            _ if word(c) => {
                if c == b'r' && at(i + 1) == b'#' && word(at(i + 2)) {
                    i += 2;
                }
                let start = i;
                while word(at(i)) {
                    i += 1;
                }
                // With `r#` before it, it's never a keyword.
                let name = if start > from && is_keyword(sym(&s[start..i])) { sym(&s[from..i]) } else { sym(&s[start..i]) };
                out.push(Token { t: T::Ident, sym: name, ctx: 0, span });
            }
            _ => {
                let p = match (c, at(i + 1), at(i + 2)) {
                    (b'<', b'<', b'=') => P::ShlEq,
                    (b'.', b'.', b'=') => P::DotDotEq,
                    (b'.', b'.', b'.') => P::DotDotDot,
                    (b':', b':', _) => P::PathSep,
                    (b'-', b'>', _) => P::Arrow,
                    (b'=', b'>', _) => P::FatArrow,
                    (b'.', b'.', _) => P::DotDot,
                    (b'&', b'&', _) => P::AndAnd,
                    (b'|', b'|', _) => P::OrOr,
                    (b'<', b'<', _) => P::Shl,
                    (b'+', b'=', _) => P::PlusEq,
                    (b'-', b'=', _) => P::MinusEq,
                    (b'*', b'=', _) => P::StarEq,
                    (b'/', b'=', _) => P::SlashEq,
                    (b'%', b'=', _) => P::PercentEq,
                    (b'^', b'=', _) => P::CaretEq,
                    (b'&', b'=', _) => P::AndEq,
                    (b'|', b'=', _) => P::OrEq,
                    (b'=', b'=', _) => P::EqEq,
                    (b'!', b'=', _) => P::Ne,
                    (b'<', b'=', _) => P::Le,
                    (b'>', b'=', _) => P::Ge,
                    _ => match P::TEXT.iter().position(|t| t.as_bytes() == [c]) {
                        // SAFETY: `TEXT` has one for each.
                        Some(n) => unsafe { std::mem::transmute::<u8, P>(n as u8) },
                        None => {
                            error(span, format!("`{}` means nothing here", c as char));
                            i += 1;
                            continue;
                        }
                    },
                };
                put(T::P(p), Sym::default());
                i += p.text().len();
            }
        }
    }
    out.push(Token { t: T::Eof, sym: Sym::default(), ctx: 0, span: Span(f.start + b.len() as u32) });
    out
}

/// Bytes are kept as one character each, up to 255.
fn latin(v: &[u8]) -> Sym {
    sym(&v.iter().map(|b| *b as char).collect::<String>())
}
/// The bytes of a `ByteStr`.
pub fn bytes_of(s: Sym) -> Vec<u8> {
    s.str().chars().map(|c| c as u8).collect()
}

fn raw_string(b: &[u8], mut i: usize) -> Option<(usize, usize)> {
    if matches!(b[i], b'b' | b'c') {
        i += 1;
    }
    if b.get(i) != Some(&b'r') {
        return None;
    }
    i += 1;
    let hashes = b[i..].iter().take_while(|c| **c == b'#').count();
    (b.get(i + hashes) == Some(&b'"')).then_some((i + hashes + 1, hashes))
}

/// One character, with what may be escaped, and where it ends.
fn one(f: &File, i: usize, byte: bool) -> (u32, usize) {
    let s = &f.text[i..];
    let bad = |what: &str| error(Span(f.start + i as u32), what);
    let c = s.chars().next().unwrap_or('\0');
    if c != '\\' {
        return (c as u32, i + c.len_utf8());
    }
    let c = s[1..].chars().next().unwrap_or('\0');
    let v = match c {
        'n' => 10,
        't' => 9,
        'r' => 13,
        '0' => 0,
        '\\' | '\'' | '"' => c as u32,
        'x' => {
            let v = u32::from_str_radix(s.get(2..4).unwrap_or(""), 16).unwrap_or_else(|_| {
                bad("two hex digits belong here");
                0
            });
            if v > 127 && !byte {
                bad("this is no character");
            }
            return (v, i + 4);
        }
        'u' => {
            let end = s.find('}').unwrap_or(3);
            let v = u32::from_str_radix(&s.get(3..end).unwrap_or("").replace('_', ""), 16).unwrap_or_else(|_| {
                bad("a code point in braces belongs here");
                0
            });
            return (v, i + end + 1);
        }
        _ => {
            bad("this escape is unknown");
            0
        }
    };
    (v, i + 1 + c.len_utf8())
}

fn string(f: &File, mut i: usize, bytes: bool) -> (Vec<u8>, usize) {
    let b = f.text.as_bytes();
    let from = i;
    let mut out = vec![];
    loop {
        match b.get(i) {
            None => {
                error(Span(f.start + from as u32), "this text never ends");
                return (out, i);
            }
            Some(b'"') => return (out, i + 1),
            Some(b'\\') if matches!(b.get(i + 1), Some(b'\n' | b'\r')) => {
                i += 1;
                while matches!(b.get(i), Some(b' ' | b'\n' | b'\t' | b'\r')) {
                    i += 1;
                }
            }
            Some(b'\\') => {
                let (v, end) = one(f, i, bytes);
                if bytes {
                    out.push(v as u8);
                } else {
                    out.extend_from_slice(char::from_u32(v).unwrap_or('?').encode_utf8(&mut [0; 4]).as_bytes());
                }
                i = end;
            }
            Some(b'\r') if b.get(i + 1) == Some(&b'\n') => i += 1,
            Some(c) => {
                out.push(*c);
                i += 1;
            }
        }
    }
}
