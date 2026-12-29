use crate::{fmt, unicode};
impl char {
    pub const MAX: char = '\u{10ffff}';
    pub const REPLACEMENT_CHARACTER: char = '\u{fffd}';
    #[inline] pub const fn from_u32(n: u32) -> Option<char> { if n < 0xd800 || (n >= 0xe000 && n < 0x110000) { Some(unsafe { crate::intrinsics::transmute::<u32, char>(n) }) } else { None } }
    #[inline] pub unsafe fn from_u32_unchecked(n: u32) -> char { crate::intrinsics::transmute::<u32, char>(n) }
    pub const fn from_digit(n: u32, radix: u32) -> Option<char> { if n >= radix || radix > 36 { None } else if n < 10 { Some((b'0' + n as u8) as char) } else { Some((b'a' + (n as u8 - 10)) as char) } }
    #[inline]
    pub const fn to_digit(self, radix: u32) -> Option<u32> {
        let n = match self { '0'..='9' => self as u32 - 48, 'a'..='z' => self as u32 - 87, 'A'..='Z' => self as u32 - 55, _ => return None };
        if n < radix { Some(n) } else { None }
    }
    #[inline] pub const fn is_digit(self, radix: u32) -> bool { self.to_digit(radix).is_some() }
    #[inline] pub const fn len_utf8(self) -> usize { let c = self as u32; if c < 0x80 { 1 } else if c < 0x800 { 2 } else if c < 0x10000 { 3 } else { 4 } }
    #[inline] pub const fn len_utf16(self) -> usize { if (self as u32) < 0x10000 { 1 } else { 2 } }
    pub fn encode_utf8(self, to: &mut [u8]) -> &mut str {
        let (c, n) = (self as u32, self.len_utf8());
        match n {
            1 => to[0] = c as u8,
            2 => { to[0] = (c >> 6) as u8 | 0xc0; to[1] = (c & 63) as u8 | 0x80; }
            3 => { to[0] = (c >> 12) as u8 | 0xe0; to[1] = (c >> 6 & 63) as u8 | 0x80; to[2] = (c & 63) as u8 | 0x80; }
            _ => { to[0] = (c >> 18) as u8 | 0xf0; to[1] = (c >> 12 & 63) as u8 | 0x80; to[2] = (c >> 6 & 63) as u8 | 0x80; to[3] = (c & 63) as u8 | 0x80; }
        }
        unsafe { crate::str::from_utf8_unchecked_mut(&mut to[..n]) }
    }
    pub fn encode_utf16(self, to: &mut [u16]) -> &mut [u16] { let c = self as u32; if c < 0x10000 { to[0] = c as u16; &mut to[..1] } else { let c = c - 0x10000; to[0] = 0xd800 | (c >> 10) as u16; to[1] = 0xdc00 | (c & 0x3ff) as u16; &mut to[..2] } }
    #[inline] pub const fn is_ascii(&self) -> bool { (*self as u32) < 128 }
    #[inline] pub const fn is_ascii_digit(&self) -> bool { matches!(*self, '0'..='9') }
    #[inline] pub const fn is_ascii_hexdigit(&self) -> bool { matches!(*self, '0'..='9' | 'a'..='f' | 'A'..='F') }
    #[inline] pub const fn is_ascii_alphabetic(&self) -> bool { matches!(*self, 'a'..='z' | 'A'..='Z') }
    #[inline] pub const fn is_ascii_alphanumeric(&self) -> bool { matches!(*self, 'a'..='z' | 'A'..='Z' | '0'..='9') }
    #[inline] pub const fn is_ascii_lowercase(&self) -> bool { matches!(*self, 'a'..='z') }
    #[inline] pub const fn is_ascii_uppercase(&self) -> bool { matches!(*self, 'A'..='Z') }
    #[inline] pub const fn is_ascii_whitespace(&self) -> bool { matches!(*self, ' ' | '\t' | '\n' | '\r' | '\x0c') }
    #[inline] pub const fn is_ascii_punctuation(&self) -> bool { matches!(*self, '!'..='/' | ':'..='@' | '['..='`' | '{'..='~') }
    #[inline] pub const fn is_ascii_graphic(&self) -> bool { matches!(*self, '!'..='~') }
    #[inline] pub const fn is_ascii_control(&self) -> bool { matches!(*self, '\0'..='\x1f' | '\x7f') }
    #[inline] pub const fn to_ascii_lowercase(&self) -> char { if self.is_ascii_uppercase() { (*self as u8 + 32) as char } else { *self } }
    #[inline] pub const fn to_ascii_uppercase(&self) -> char { if self.is_ascii_lowercase() { (*self as u8 - 32) as char } else { *self } }
    #[inline] pub const fn eq_ignore_ascii_case(&self, o: &char) -> bool { self.to_ascii_lowercase() == o.to_ascii_lowercase() }
    pub fn is_whitespace(self) -> bool { matches!(self, ' ' | '\t'..='\r' | '\u{85}' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}') }
    pub fn is_control(self) -> bool { matches!(self, '\0'..='\x1f' | '\x7f'..='\u{9f}') }
    pub fn is_alphabetic(self) -> bool { if self.is_ascii() { self.is_ascii_alphabetic() } else { unicode::has(&unicode::ALPHABETIC, self) } }
    pub fn is_numeric(self) -> bool { if self.is_ascii() { self.is_ascii_digit() } else { unicode::has(&unicode::NUMERIC, self) } }
    pub fn is_alphanumeric(self) -> bool { self.is_alphabetic() || self.is_numeric() }
    pub fn is_lowercase(self) -> bool { if self.is_ascii() { self.is_ascii_lowercase() } else { unicode::has(&unicode::LOWERCASE, self) } }
    pub fn is_uppercase(self) -> bool { if self.is_ascii() { self.is_ascii_uppercase() } else { unicode::has(&unicode::UPPERCASE, self) } }
    pub fn to_lowercase(self) -> Cased { if self.is_ascii() { Cased { c: [self.to_ascii_lowercase(), '\0', '\0'], at: 0, n: 1 } } else { unicode::cased(&unicode::TO_LOWER, &unicode::TO_LOWER_MANY, self) } }
    pub fn to_uppercase(self) -> Cased { if self.is_ascii() { Cased { c: [self.to_ascii_uppercase(), '\0', '\0'], at: 0, n: 1 } } else { unicode::cased(&unicode::TO_UPPER, &unicode::TO_UPPER_MANY, self) } }
    pub fn escape_debug(self) -> crate::string::IntoChars { let mut s = String::new(); fmt::escape(self, '\0', &mut s).ok(); s.into_chars() }
    pub fn escape_default(self) -> crate::string::IntoChars { let mut s = String::new(); if self.is_ascii_graphic() || self == ' ' { fmt::escape(self, '\0', &mut s).ok(); } else { fmt::Write::write_fmt(&mut s, format_args!("\\u{{{:x}}}", self as u32)).ok(); } s.into_chars() }
}
pub use self::from_u32_ as from_u32;
pub fn from_u32_(n: u32) -> Option<char> { char::from_u32(n) }
pub fn from_digit(n: u32, radix: u32) -> Option<char> { char::from_digit(n, radix) }
pub const REPLACEMENT_CHARACTER: char = '\u{fffd}';
/// A letter in the other case can be up to three letters.
#[derive(Clone)]
pub struct Cased { pub(crate) c: [char; 3], pub(crate) at: usize, pub(crate) n: usize }
pub type ToLowercase = Cased;
pub type ToUppercase = Cased;
impl Iterator for Cased { type Item = char; fn next(&mut self) -> Option<char> { if self.at == self.n { return None } self.at += 1; Some(self.c[self.at - 1]) } fn size_hint(&self) -> (usize, Option<usize>) { (self.n - self.at, Some(self.n - self.at)) } }
impl ExactSizeIterator for Cased {}
impl fmt::Display for Cased { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { for c in &self.c[self.at..self.n] { f.write_char(*c)?; } Ok(()) } }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharTryFromError;
impl TryFrom<u32> for char { type Error = CharTryFromError; #[inline] fn try_from(n: u32) -> Result<char, CharTryFromError> { char::from_u32(n).ok_or(CharTryFromError) } }
impl From<u8> for char { #[inline] fn from(b: u8) -> char { b as char } }
impl From<char> for u32 { #[inline] fn from(c: char) -> u32 { c as u32 } }
impl From<char> for u64 { #[inline] fn from(c: char) -> u64 { c as u64 } }
impl TryFrom<char> for u8 { type Error = CharTryFromError; fn try_from(c: char) -> Result<u8, CharTryFromError> { if (c as u32) < 256 { Ok(c as u32 as u8) } else { Err(CharTryFromError) } } }
impl crate::str::FromStr for char { type Err = CharTryFromError; fn from_str(s: &str) -> Result<char, CharTryFromError> { let mut c = s.chars(); match (c.next(), c.next()) { (Some(c), None) => Ok(c), _ => Err(CharTryFromError) } } }
/// Reads UTF-16 and says where it's broken.
pub fn decode_utf16<I: IntoIterator<Item = u16>>(i: I) -> DecodeUtf16<I::IntoIter> { DecodeUtf16 { of: i.into_iter(), seen: None } }
pub struct DecodeUtf16<I> { of: I, seen: Option<u16> }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecodeUtf16Error { code: u16 }
impl DecodeUtf16Error { pub fn unpaired_surrogate(&self) -> u16 { self.code } }
impl<I: Iterator<Item = u16>> Iterator for DecodeUtf16<I> {
    type Item = Result<char, DecodeUtf16Error>;
    fn next(&mut self) -> Option<Result<char, DecodeUtf16Error>> {
        let a = match self.seen.take() { Some(a) => a, None => self.of.next()? };
        if a & 0xf800 != 0xd800 { return Some(Ok(char::from_u32(a as u32).unwrap())) }
        if a >= 0xdc00 { return Some(Err(DecodeUtf16Error { code: a })) }
        let Some(b) = self.of.next() else { return Some(Err(DecodeUtf16Error { code: a })) };
        if b & 0xfc00 != 0xdc00 { self.seen = Some(b); return Some(Err(DecodeUtf16Error { code: a })) }
        Some(Ok(char::from_u32(0x10000 + ((a as u32 & 0x3ff) << 10 | b as u32 & 0x3ff)).unwrap()))
    }
}

pub const unsafe fn from_u32_unchecked(n: u32) -> char { unsafe { crate::mem::transmute(n) } }
