use crate::{fmt, cmp::Ordering, ops::*, slice::{self, SliceIndex}, mem};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Utf8Error { valid_up_to: usize, error_len: Option<u8> }
impl Utf8Error { pub fn valid_up_to(&self) -> usize { self.valid_up_to } pub fn error_len(&self) -> Option<usize> { self.error_len.map(|b| b as usize) } }
impl fmt::Display for Utf8Error { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { match self.error_len { Some(n) => write!(f, "invalid utf-8 sequence of {} bytes from index {}", n, self.valid_up_to), None => write!(f, "incomplete utf-8 byte sequence from index {}", self.valid_up_to) } } }
impl crate::error::Error for Utf8Error {}

/// How long the character at `i` is, or how many bytes are wrong. None: it's cut off.
fn char_at(b: &[u8], i: usize) -> Result<usize, Option<u8>> {
    let more = |k: usize| b.get(i + k).copied();
    let tail = |k: usize| match b.get(i + k) { None => Err(None), Some(b) if b & 0xc0 == 0x80 => Ok(()), Some(_) => Err(Some(k as u8)) };
    match b[i] {
        0..=0x7f => Ok(1),
        0xc2..=0xdf => { tail(1)?; Ok(2) }
        a @ 0xe0..=0xef => {
            let ok = match more(1) { None => return Err(None), Some(s) => match a { 0xe0 => matches!(s, 0xa0..=0xbf), 0xed => matches!(s, 0x80..=0x9f), _ => matches!(s, 0x80..=0xbf) } };
            if !ok { return Err(Some(1)) }
            tail(2)?;
            Ok(3)
        }
        a @ 0xf0..=0xf4 => {
            let ok = match more(1) { None => return Err(None), Some(s) => match a { 0xf0 => matches!(s, 0x90..=0xbf), 0xf4 => matches!(s, 0x80..=0x8f), _ => matches!(s, 0x80..=0xbf) } };
            if !ok { return Err(Some(1)) }
            tail(2)?;
            tail(3)?;
            Ok(4)
        }
        _ => Err(Some(1)),
    }
}
pub fn from_utf8(b: &[u8]) -> Result<&str, Utf8Error> {
    let (n, mut i) = (b.len(), 0);
    while i < n {
        if b[i] < 128 {
            i += plain(&b[i..]);
        } else {
            match char_at(b, i) { Ok(k) => i += k, Err(bad) => return Err(Utf8Error { valid_up_to: i, error_len: bad }) }
        }
    }
    Ok(unsafe { from_utf8_unchecked(b) })
}
#[inline] pub const unsafe fn from_utf8_unchecked(b: &[u8]) -> &str { &*(b as *const [u8] as *const str) }
#[inline] pub unsafe fn from_utf8_unchecked_mut(b: &mut [u8]) -> &mut str { &mut *(b as *mut [u8] as *mut str) }

#[cold]
fn not_a_boundary(s: &str, i: usize) -> ! { if i > s.len() { panic!("byte index {i} is out of bounds of a string of length {}", s.len()) } panic!("byte index {i} is not a char boundary") }

macro_rules! index {
    ($($t:ty: $me:ident $s:ident => $r:expr;)*) => { $(
        impl SliceIndex<str> for $t {
            type Output = str;
            #[inline] fn get($me, $s: &str) -> Option<&str> { let r: Range<usize> = $r; if r.start <= r.end && $s.is_char_boundary(r.start) && $s.is_char_boundary(r.end) { Some(unsafe { $s.get_unchecked(r) }) } else { None } }
            #[inline] fn get_mut($me, $s: &mut str) -> Option<&mut str> { let r: Range<usize> = $r; if r.start <= r.end && $s.is_char_boundary(r.start) && $s.is_char_boundary(r.end) { Some(unsafe { from_utf8_unchecked_mut(&mut $s.as_bytes_mut()[r]) }) } else { None } }
            #[inline] fn index($me, $s: &str) -> &str { let r: Range<usize> = $r; if !$s.is_char_boundary(r.start) { not_a_boundary($s, r.start) } if !$s.is_char_boundary(r.end) { not_a_boundary($s, r.end) } if r.start > r.end { panic!("begin <= end ({} <= {}) when slicing a string", r.start, r.end) } unsafe { $s.get_unchecked(r) } }
            #[inline] fn index_mut($me, $s: &mut str) -> &mut str { let r: Range<usize> = $r; if !$s.is_char_boundary(r.start) { not_a_boundary($s, r.start) } if !$s.is_char_boundary(r.end) { not_a_boundary($s, r.end) } unsafe { from_utf8_unchecked_mut(&mut $s.as_bytes_mut()[r]) } }
        }
    )* };
}
index! {
    Range<usize>: self s => self;
    RangeFull: self s => 0..s.len();
    RangeInclusive<usize>: self s => self.start..self.end + 1;
    RangeToInclusive<usize>: self s => 0..self.end + 1;
}
// With only one end there is only one place to look at.
macro_rules! one_end {
    ($($t:ty: $me:ident $s:ident at $i:expr => $r:expr;)*) => { $(
        impl SliceIndex<str> for $t {
            type Output = str;
            #[inline] fn get($me, $s: &str) -> Option<&str> { if $s.is_char_boundary($i) { Some(unsafe { $s.get_unchecked($r) }) } else { None } }
            #[inline] fn get_mut($me, $s: &mut str) -> Option<&mut str> { if $s.is_char_boundary($i) { let r: Range<usize> = $r; Some(unsafe { from_utf8_unchecked_mut(&mut $s.as_bytes_mut()[r]) }) } else { None } }
            #[inline] fn index($me, $s: &str) -> &str { if !$s.is_char_boundary($i) { not_a_boundary($s, $i) } unsafe { $s.get_unchecked($r) } }
            #[inline] fn index_mut($me, $s: &mut str) -> &mut str { if !$s.is_char_boundary($i) { not_a_boundary($s, $i) } let r: Range<usize> = $r; unsafe { from_utf8_unchecked_mut(&mut $s.as_bytes_mut()[r]) } }
        }
    )* };
}
one_end! {
    RangeTo<usize>: self s at self.end => 0..self.end;
    RangeFrom<usize>: self s at self.start => self.start..s.len();
}
impl<I: SliceIndex<str>> Index<I> for str { type Output = I::Output; #[inline] fn index(&self, i: I) -> &I::Output { i.index(self) } }
impl<I: SliceIndex<str>> IndexMut<I> for str { #[inline] fn index_mut(&mut self, i: I) -> &mut I::Output { i.index_mut(self) } }

/// Where this byte is for the first time from there on. Looks at 16 at a time, and at eight when there are no more.
pub(crate) fn find_byte(s: &[u8], from: usize, x: u8) -> Option<usize> {
    const ONES: u64 = 0x0101010101010101;
    let (n, mut i) = (s.len(), from);
    let all = (x as u64).wrapping_mul(ONES);
    if i < n && n - i >= 32 {
        let two = [all, all];
        while n.wrapping_sub(i) >= 16 {
            // SAFETY: there are 16 more.
            let hit = unsafe { crate::intrinsics::x86_same(s.as_ptr().add(i), &raw const two as *const u8) };
            if hit != 0 { return Some(i.wrapping_add(hit.trailing_zeros() as usize)) }
            i = i.wrapping_add(16);
        }
    }
    while i < n && n - i >= 8 {
        // SAFETY: there are eight more.
        let w = unsafe { crate::intrinsics::read(s.as_ptr().add(i) as *const u64) } ^ all;
        // The lowest byte that is zero now is the first that has its highest bit here.
        let hit = w.wrapping_sub(ONES) & !w & 0x8080808080808080;
        if hit != 0 { return Some(i.wrapping_add((hit.trailing_zeros() / 8) as usize)) }
        i = i.wrapping_add(8);
    }
    while i < n { if s[i] == x { return Some(i) } i += 1; }
    None
}
/// The case of ASCII letters turned around: those from `a` or from `A` on.
pub(crate) fn turn_case(b: &mut [u8], first: u8) {
    const ONES: u64 = 0x0101010101010101;
    const HIGH: u64 = 0x8080808080808080;
    let (n, mut i) = (b.len(), 0usize);
    let (low, past) = ((128 - first as u64).wrapping_mul(ONES), (128 - first as u64 - 26).wrapping_mul(ONES));
    while n.wrapping_sub(i) >= 8 {
        // SAFETY: there are eight more.
        unsafe {
            let p = b.as_mut_ptr().add(i) as *mut u64;
            let w = crate::intrinsics::read(p as *const u64);
            // Without its highest bit nothing in a byte reaches the next one.
            let x = w & !HIGH;
            let hit = x.wrapping_add(low) & !x.wrapping_add(past) & !w & HIGH;
            crate::intrinsics::write(p, w ^ hit >> 2);
        }
        i = i.wrapping_add(8);
    }
    while i < n { if b[i].wrapping_sub(first) < 26 { b[i] ^= 32; } i += 1; }
}
/// How many bytes there are before the first that isn't ASCII.
pub(crate) fn plain(b: &[u8]) -> usize {
    let (n, mut i) = (b.len(), 0usize);
    // SAFETY: there are as many more.
    let word = |i: usize| unsafe { crate::intrinsics::read(b.as_ptr().add(i) as *const u64) };
    while n.wrapping_sub(i) >= 64 && !unsafe { crate::intrinsics::x86_high(b.as_ptr().add(i)) } { i = i.wrapping_add(64); }
    while n.wrapping_sub(i) >= 8 && word(i) & 0x8080808080808080 == 0 { i = i.wrapping_add(8); }
    while i < n && b[i] < 128 { i += 1; }
    i
}
/// What a string can be searched for. Both give the bytes where it starts and ends.
pub trait Pattern: Sized {
    fn find_in(&mut self, s: &str, from: usize) -> Option<(usize, usize)>;
    fn rfind_in(&mut self, s: &str, to: usize) -> Option<(usize, usize)>;
    fn prefix(&mut self, s: &str) -> Option<usize> { match self.find_in(s, 0) { Some((0, e)) => Some(e), _ => None } }
    fn suffix(&mut self, s: &str) -> Option<usize> { match self.rfind_in(s, s.len()) { Some((a, e)) if e == s.len() => Some(a), _ => None } }
}
#[inline]
fn find_char<F: FnMut(char) -> bool>(s: &str, from: usize, mut f: F) -> Option<(usize, usize)> { for (i, c) in s[from..].char_indices() { if f(c) { return Some((from + i, from + i + c.len_utf8())) } } None }
#[inline]
fn rfind_char<F: FnMut(char) -> bool>(s: &str, to: usize, mut f: F) -> Option<(usize, usize)> { for (i, c) in s[..to].char_indices().rev() { if f(c) { return Some((i, i + c.len_utf8())) } } None }
macro_rules! chars {
    ($(($($g:tt)*) $t:ty: $me:ident $c:ident => $e:expr;)*) => { $(
        impl $($g)* Pattern for $t {
            #[inline] fn find_in(&mut $me, s: &str, from: usize) -> Option<(usize, usize)> { find_char(s, from, |$c| $e) }
            #[inline] fn rfind_in(&mut $me, s: &str, to: usize) -> Option<(usize, usize)> { rfind_char(s, to, |$c| $e) }
            #[inline] fn prefix(&mut $me, s: &str) -> Option<usize> { let $c = s.chars().next()?; if $e { Some($c.len_utf8()) } else { None } }
            #[inline] fn suffix(&mut $me, s: &str) -> Option<usize> { let $c = s.chars().next_back()?; if $e { Some(s.len() - $c.len_utf8()) } else { None } }
        }
    )* };
}
chars! {
    (<F: FnMut(char) -> bool>) F: self c => self(c);
    (<const N: usize>) [char; N]: self c => self.contains(&c);
    (<const N: usize>) &[char; N]: self c => self.contains(&c);
    () &[char]: self c => self.contains(&c);
}
impl Pattern for char {
    #[inline]
    fn find_in(&mut self, s: &str, from: usize) -> Option<(usize, usize)> {
        let c = *self;
        if c.is_ascii() { return find_byte(s.as_bytes(), from, c as u8).map(|i| (i, i + 1)) }
        let mut b = [0; 4];
        let mut p: &str = c.encode_utf8(&mut b);
        p.find_in(s, from)
    }
    #[inline] fn rfind_in(&mut self, s: &str, to: usize) -> Option<(usize, usize)> {
        let c = *self;
        if c.is_ascii() { return s.as_bytes()[..to].iter().rposition(|b| *b == c as u8).map(|i| (i, i + 1)) }
        rfind_char(s, to, |x| x == c)
    }
    #[inline] fn prefix(&mut self, s: &str) -> Option<usize> { if s.chars().next()? == *self { Some(self.len_utf8()) } else { None } }
    #[inline] fn suffix(&mut self, s: &str) -> Option<usize> { if s.chars().next_back()? == *self { Some(s.len() - self.len_utf8()) } else { None } }
}
impl Pattern for &str {
    fn find_in(&mut self, s: &str, from: usize) -> Option<(usize, usize)> {
        let (p, s) = (self.as_bytes(), s.as_bytes());
        if p.is_empty() { return if from <= s.len() { Some((from, from)) } else { None } }
        let mut i = from;
        loop {
            // Often the next one is right behind the last.
            let k = if i < s.len() && s[i] == p[0] { i } else { find_byte(s, i, p[0])? };
            if s.len() - k < p.len() { return None }
            if p.len() == 1 || s[k + p.len() - 1] == p[p.len() - 1] && s[k..k + p.len()] == *p { return Some((k, k + p.len())) }
            i = k + 1;
        }
    }
    fn rfind_in(&mut self, s: &str, to: usize) -> Option<(usize, usize)> {
        let (p, s) = (self.as_bytes(), s.as_bytes());
        if p.len() > to { return None }
        let mut i = to - p.len();
        loop { if s[i..i + p.len()] == *p { return Some((i, i + p.len())) } if i == 0 { return None } i -= 1; }
    }
    #[inline] fn prefix(&mut self, s: &str) -> Option<usize> { if s.as_bytes().starts_with(self.as_bytes()) { Some(self.len()) } else { None } }
    #[inline] fn suffix(&mut self, s: &str) -> Option<usize> { if s.as_bytes().ends_with(self.as_bytes()) { Some(s.len() - self.len()) } else { None } }
}
macro_rules! like_str { ($($t:ty)*) => { $(impl Pattern for $t {
    #[inline] fn find_in(&mut self, s: &str, from: usize) -> Option<(usize, usize)> { let mut p: &str = &**self; p.find_in(s, from) }
    #[inline] fn rfind_in(&mut self, s: &str, to: usize) -> Option<(usize, usize)> { let mut p: &str = &**self; p.rfind_in(s, to) }
    #[inline] fn prefix(&mut self, s: &str) -> Option<usize> { let mut p: &str = &**self; p.prefix(s) }
    #[inline] fn suffix(&mut self, s: &str) -> Option<usize> { let mut p: &str = &**self; p.suffix(s) }
})* } }
like_str!(&String &&str);

pub trait FromStr: Sized { type Err; fn from_str(s: &str) -> Result<Self, Self::Err>; }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseBoolError;
impl fmt::Display for ParseBoolError { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("provided string was not `true` or `false`") } }
impl FromStr for bool { type Err = ParseBoolError; fn from_str(s: &str) -> Result<bool, ParseBoolError> { match s { "true" => Ok(true), "false" => Ok(false), _ => Err(ParseBoolError) } } }

impl str {
    #[inline] pub const fn len(&self) -> usize { self.as_bytes().len() }
    #[inline] pub const fn is_empty(&self) -> bool { self.len() == 0 }
    #[inline] pub const fn as_bytes(&self) -> &[u8] { unsafe { &*(self as *const str as *const [u8]) } }
    #[inline] pub unsafe fn as_bytes_mut(&mut self) -> &mut [u8] { &mut *(self as *mut str as *mut [u8]) }
    #[inline] pub const fn as_ptr(&self) -> *const u8 { self as *const str as *const u8 }
    #[inline] pub fn as_str(&self) -> &str { self }
    #[inline] pub fn is_char_boundary(&self, i: usize) -> bool { let n = self.len(); if i >= n { i == n } else { i == 0 || self.as_bytes()[i] as i8 >= -64 } }
    pub fn floor_char_boundary(&self, i: usize) -> usize { if i >= self.len() { return self.len() } let mut i = i; while !self.is_char_boundary(i) { i -= 1; } i }
    pub fn ceil_char_boundary(&self, i: usize) -> usize { if i >= self.len() { return self.len() } let mut i = i; while !self.is_char_boundary(i) { i += 1; } i }
    #[inline] pub unsafe fn get_unchecked(&self, r: Range<usize>) -> &str { from_utf8_unchecked(slice::from_raw_parts(self.as_ptr().add(r.start), crate::intrinsics::sub_wrap(r.end, r.start))) }
    #[inline] pub fn get<I: SliceIndex<str>>(&self, i: I) -> Option<&I::Output> { i.get(self) }
    #[inline] pub fn get_mut<I: SliceIndex<str>>(&mut self, i: I) -> Option<&mut I::Output> { i.get_mut(self) }
    #[inline] pub fn split_at(&self, m: usize) -> (&str, &str) { let a = &self[..m]; (a, unsafe { self.get_unchecked(m..self.len()) }) }
    pub fn split_at_checked(&self, m: usize) -> Option<(&str, &str)> { if self.is_char_boundary(m) { Some(self.split_at(m)) } else { None } }
    #[inline] pub fn chars(&self) -> Chars { Chars { b: self.as_bytes().iter() } }
    #[inline] pub fn char_indices(&self) -> CharIndices { CharIndices { of: self.chars(), at: 0 } }
    #[inline] pub fn bytes(&self) -> crate::iter::Copied<slice::Iter<u8>> { self.as_bytes().iter().copied() }
    pub fn encode_utf16(&self) -> EncodeUtf16 { EncodeUtf16 { of: self.chars(), more: 0 } }
    #[inline] pub fn contains<P: Pattern>(&self, mut p: P) -> bool { p.find_in(self, 0).is_some() }
    #[inline] pub fn starts_with<P: Pattern>(&self, mut p: P) -> bool { p.prefix(self).is_some() }
    #[inline] pub fn ends_with<P: Pattern>(&self, mut p: P) -> bool { p.suffix(self).is_some() }
    #[inline] pub fn find<P: Pattern>(&self, mut p: P) -> Option<usize> { p.find_in(self, 0).map(|f| f.0) }
    #[inline] pub fn rfind<P: Pattern>(&self, mut p: P) -> Option<usize> { p.rfind_in(self, self.len()).map(|f| f.0) }
    pub fn split<P: Pattern>(&self, p: P) -> Split<P> { Split { s: self, a: 0, b: self.len(), p, open: true, keep: false, tail: true } }
    pub fn split_inclusive<P: Pattern>(&self, p: P) -> Split<P> { Split { s: self, a: 0, b: self.len(), p, open: true, keep: true, tail: false } }
    pub fn split_terminator<P: Pattern>(&self, p: P) -> Split<P> { Split { s: self, a: 0, b: self.len(), p, open: true, keep: false, tail: false } }
    pub fn rsplit<P: Pattern>(&self, p: P) -> crate::iter::Rev<Split<P>> { self.split(p).rev() }
    pub fn splitn<P: Pattern>(&self, n: usize, p: P) -> SplitN<P> { SplitN { of: self.split(p), n } }
    pub fn rsplitn<P: Pattern>(&self, n: usize, p: P) -> RSplitN<P> { RSplitN { of: self.split(p), n } }
    pub fn split_once<P: Pattern>(&self, mut p: P) -> Option<(&str, &str)> { let (a, b) = p.find_in(self, 0)?; Some((&self[..a], &self[b..])) }
    pub fn rsplit_once<P: Pattern>(&self, mut p: P) -> Option<(&str, &str)> { let (a, b) = p.rfind_in(self, self.len())?; Some((&self[..a], &self[b..])) }
    pub fn split_whitespace(&self) -> SplitWhitespace { SplitWhitespace { s: self } }
    pub fn split_ascii_whitespace(&self) -> SplitWhitespace { SplitWhitespace { s: self } }
    pub fn lines(&self) -> Lines { Lines { of: self.split_terminator('\n') } }
    pub fn matches<P: Pattern>(&self, p: P) -> Matches<P> { Matches { s: self, at: 0, p } }
    pub fn match_indices<P: Pattern>(&self, p: P) -> MatchIndices<P> { MatchIndices { s: self, at: 0, p } }
    pub fn trim(&self) -> &str { self.trim_start().trim_end() }
    pub fn trim_start(&self) -> &str {
        let (b, mut i) = (self.as_bytes(), 0);
        while i < b.len() && matches!(b[i], b' ' | 9..=13) { i += 1; }
        let s = &self[i..];
        if i < b.len() && b[i] >= 128 { s.trim_start_matches(char::is_whitespace) } else { s }
    }
    pub fn trim_end(&self) -> &str {
        let (b, mut i) = (self.as_bytes(), self.len());
        while i > 0 && matches!(b[i - 1], b' ' | 9..=13) { i -= 1; }
        let s = &self[..i];
        if i > 0 && b[i - 1] >= 128 { s.trim_end_matches(char::is_whitespace) } else { s }
    }
    pub fn trim_matches<P: Pattern>(&self, mut p: P) -> &str { let mut s = self; while !s.is_empty() { match p.prefix(s) { Some(n) if n > 0 => s = &s[n..], _ => break } } while !s.is_empty() { match p.suffix(s) { Some(n) if n < s.len() => s = &s[..n], _ => break } } s }
    pub fn trim_start_matches<P: Pattern>(&self, mut p: P) -> &str { let mut s = self; while !s.is_empty() { match p.prefix(s) { Some(n) if n > 0 => s = &s[n..], _ => break } } s }
    pub fn trim_end_matches<P: Pattern>(&self, mut p: P) -> &str { let mut s = self; while !s.is_empty() { match p.suffix(s) { Some(n) if n < s.len() => s = &s[..n], _ => break } } s }
    pub fn strip_prefix<P: Pattern>(&self, mut p: P) -> Option<&str> { let n = p.prefix(self)?; Some(&self[n..]) }
    pub fn strip_suffix<P: Pattern>(&self, mut p: P) -> Option<&str> { let n = p.suffix(self)?; Some(&self[..n]) }
    #[inline] pub fn parse<F: FromStr>(&self) -> Result<F, F::Err> { F::from_str(self) }
    pub fn is_ascii(&self) -> bool { self.as_bytes().is_ascii() }
    pub fn eq_ignore_ascii_case(&self, o: &str) -> bool { self.as_bytes().eq_ignore_ascii_case(o.as_bytes()) }
    pub fn make_ascii_lowercase(&mut self) { unsafe { self.as_bytes_mut().make_ascii_lowercase() } }
    pub fn make_ascii_uppercase(&mut self) { unsafe { self.as_bytes_mut().make_ascii_uppercase() } }
    pub fn to_ascii_lowercase(&self) -> String { let mut s = String::from(self); s.make_ascii_lowercase(); s }
    pub fn to_ascii_uppercase(&self) -> String { let mut s = String::from(self); s.make_ascii_uppercase(); s }
    pub fn to_lowercase(&self) -> String {
        let (mut out, from) = self.cased(b'A');
        for (i, c) in self[from..].char_indices() {
            let i = from + i;
            // A sigma at the end of a word has a shape of its own.
            if c == 'Σ' && self[..i].chars().next_back().is_some_and(char::is_alphabetic) && !self[i + 2..].chars().next().is_some_and(char::is_alphabetic) { out.push('ς') } else { out.extend(c.to_lowercase()) }
        }
        out
    }
    /// What is ASCII at the start, in the other case, and how much that is.
    fn cased(&self, first: u8) -> (String, usize) {
        let n = plain(self.as_bytes());
        let mut out = String::with_capacity(self.len());
        out.push_str(&self[..n]);
        // SAFETY: ASCII stays ASCII.
        turn_case(unsafe { out.as_bytes_mut() }, first);
        (out, n)
    }
    pub fn to_uppercase(&self) -> String { let (mut out, from) = self.cased(b'a'); for c in self[from..].chars() { out.extend(c.to_uppercase()) } out }
    pub fn replace<P: Pattern>(&self, p: P, to: &str) -> String { let mut out = String::new(); let mut at = 0; for (i, m) in self.match_indices(p) { if i > at { out.push_str(&self[at..i]); } out.push_str(to); at = i + m.len(); } out.push_str(&self[at..]); out }
    pub fn replacen<P: Pattern>(&self, p: P, to: &str, n: usize) -> String { let mut out = String::new(); let mut at = 0; for (i, m) in self.match_indices(p).take(n) { if i > at { out.push_str(&self[at..i]); } out.push_str(to); at = i + m.len(); } out.push_str(&self[at..]); out }
    pub fn repeat(&self, n: usize) -> String { unsafe { String::from_utf8_unchecked(self.as_bytes().repeat(n)) } }
    pub fn into_string(self: Box<str>) -> String { let n = self.len(); let p = Box::into_raw(self) as *mut u8; unsafe { String::from_utf8_unchecked(Vec::from_raw_parts(p, n, n)) } }
    pub fn escape_debug(&self) -> String { let mut s = String::new(); for c in self.chars() { fmt::escape(c, '\0', &mut s).ok(); } s }
}
impl PartialEq for str { #[inline] fn eq(&self, o: &str) -> bool { let n = self.len(); n == o.len() && unsafe { crate::intrinsics::compare_bytes(self.as_ptr(), o.as_ptr(), n) } == 0 } }
impl Eq for str {}
impl PartialOrd for str { #[inline] fn partial_cmp(&self, o: &str) -> Option<Ordering> { Some(self.cmp(o)) } }
impl Ord for str { #[inline] fn cmp(&self, o: &str) -> Ordering { let r = unsafe { crate::intrinsics::compare_bytes(self.as_ptr(), o.as_ptr(), self.len().min(o.len())) }; if r != 0 { r.cmp(&0) } else { self.len().cmp(&o.len()) } } }

#[derive(Clone)]
pub struct Chars { b: slice::Iter<u8> }
impl Chars {
    #[inline] pub fn as_str(&self) -> &str { unsafe { from_utf8_unchecked(self.b.as_slice()) } }
    /// The rest of a character that starts with this byte.
    #[inline]
    fn long(&mut self, a: u32) -> char {
        // SAFETY: a `str` is always whole, so the bytes that `a` promises are there.
        unsafe {
            let b = *self.b.next().unwrap_unchecked() as u32 & 63;
            if a < 0xe0 { return char::from_u32_unchecked((a & 31) << 6 | b) }
            let c = *self.b.next().unwrap_unchecked() as u32 & 63;
            if a < 0xf0 { return char::from_u32_unchecked((a & 15) << 12 | b << 6 | c) }
            let d = *self.b.next().unwrap_unchecked() as u32 & 63;
            char::from_u32_unchecked((a & 7) << 18 | b << 12 | c << 6 | d)
        }
    }
}
/// How many of these bytes a character starts with, which is each that isn't `10xxxxxx`. Looks at 32 at a time.
fn starts(b: &[u8]) -> usize {
    const ONES: u64 = 0x0101010101010101;
    let (n, mut i, mut more) = (b.len(), 0usize, 0usize);
    // SAFETY: there are as many more.
    let part = |i: usize| { let w = unsafe { crate::intrinsics::read(b.as_ptr().add(i) as *const u64) }; (w >> 7) & !(w >> 6) & ONES };
    // The product has the sum of all bytes in its highest one.
    let sum = |w: u64| (w.wrapping_mul(ONES) >> 56) as usize;
    while n.wrapping_sub(i) >= 32 {
        // Each byte can count to 255.
        let end = i.wrapping_add((n.wrapping_sub(i) & !31).min(32 * 60));
        let (mut odd, mut even) = (0u64, 0u64);
        while i < end {
            let w = part(i).wrapping_add(part(i.wrapping_add(8))).wrapping_add(part(i.wrapping_add(16))).wrapping_add(part(i.wrapping_add(24)));
            even = even.wrapping_add(w & 0x00ff00ff00ff00ff);
            odd = odd.wrapping_add(w >> 8 & 0x00ff00ff00ff00ff);
            i = i.wrapping_add(32);
        }
        more = more.wrapping_add((even.wrapping_add(odd).wrapping_mul(0x0001000100010001) >> 48) as usize);
    }
    while n.wrapping_sub(i) >= 8 { more = more.wrapping_add(sum(part(i))); i = i.wrapping_add(8); }
    while i < n { if b[i] & 0xc0 == 0x80 { more = more.wrapping_add(1); } i += 1; }
    n.wrapping_sub(more)
}
impl Iterator for Chars {
    type Item = char;
    fn count(self) -> usize { starts(self.b.as_slice()) }
    #[inline]
    fn next(&mut self) -> Option<char> {
        let a = *self.b.next()?;
        Some(if a < 128 { a as char } else { self.long(a as u32) })
    }
    #[inline]
    fn fold<A, F: FnMut(A, char) -> A>(mut self, mut all: A, mut f: F) -> A {
        while let Some(a) = self.b.next() {
            let c = if *a < 128 { *a as char } else { self.long(*a as u32) };
            all = f(all, c);
        }
        all
    }
    fn size_hint(&self) -> (usize, Option<usize>) { let n = self.b.len(); (n.div_ceil(4), Some(n)) }
}
impl DoubleEndedIterator for Chars {
    #[inline]
    fn next_back(&mut self) -> Option<char> {
        let mut b = *self.b.next_back()? as u32;
        if b < 128 { return Some(b as u8 as char) }
        let (mut c, mut by) = (0, 0);
        while b & 0xc0 == 0x80 { c |= (b & 63) << by; by += 6; b = unsafe { *self.b.next_back().unwrap_unchecked() } as u32; }
        let first = match by { 6 => b & 31, 12 => b & 15, _ => b & 7 };
        Some(unsafe { char::from_u32_unchecked(first << by | c) })
    }
}
#[derive(Clone)]
pub struct CharIndices { of: Chars, at: usize }
impl CharIndices { pub fn offset(&self) -> usize { self.at } pub fn as_str(&self) -> &str { self.of.as_str() } }
impl Iterator for CharIndices { type Item = (usize, char); #[inline] fn next(&mut self) -> Option<(usize, char)> { let c = self.of.next()?; let i = self.at; self.at = i.wrapping_add(c.len_utf8()); Some((i, c)) } fn size_hint(&self) -> (usize, Option<usize>) { self.of.size_hint() } }
impl DoubleEndedIterator for CharIndices { #[inline] fn next_back(&mut self) -> Option<(usize, char)> { let c = self.of.next_back()?; Some((self.at.wrapping_add(self.of.b.len()), c)) } }
#[derive(Clone)]
pub struct EncodeUtf16 { of: Chars, more: u16 }
impl Iterator for EncodeUtf16 { type Item = u16; fn next(&mut self) -> Option<u16> { if self.more != 0 { return Some(mem::take(&mut self.more)) } let mut b = [0u16; 2]; let c = self.of.next()?; if c.encode_utf16(&mut b).len() == 2 { self.more = b[1]; } Some(b[0]) } }

#[derive(Clone)]
pub struct Split<P> { s: &str, a: usize, b: usize, p: P, open: bool, keep: bool, tail: bool }
impl<'a, P> Split<'a, P> { pub fn remainder(&self) -> Option<&'a str> { if self.open { Some(&self.s[self.a..self.b]) } else { None } } }
impl<P: Pattern> Iterator for Split<P> {
    type Item = &str;
    #[inline]
    fn next(&mut self) -> Option<&str> {
        if !self.open { return None }
        if let Some((s, e)) = self.p.find_in(&self.s[..self.b], self.a) {
            assert!(e > s, "can't split by nothing");
            let part = &self.s[self.a..if self.keep { e } else { s }];
            self.a = e;
            return Some(part);
        }
        self.open = false;
        if !self.tail && self.a == self.b { return None }
        Some(&self.s[self.a..self.b])
    }
}
impl<P: Pattern> DoubleEndedIterator for Split<P> {
    fn next_back(&mut self) -> Option<&str> {
        if !self.open { return None }
        if !self.tail { self.tail = true; if self.a == self.b { self.open = false; return None } if let Some((s, e)) = self.p.rfind_in(self.s, self.b) { if e == self.b { if self.keep { let start = self.p.rfind_in(self.s, s).filter(|f| f.1 > self.a).map_or(self.a, |f| f.1); let part = &self.s[start..self.b]; self.b = start; if start == self.a { self.open = false; } else { self.tail = false; } return Some(part) } self.b = s; } } }
        if let Some((s, e)) = self.p.rfind_in(self.s, self.b) { if s >= self.a && e > s { let part = &self.s[e..self.b]; self.b = if self.keep { e } else { s }; if self.keep { self.tail = false; } return Some(part) } }
        self.open = false;
        Some(&self.s[self.a..self.b])
    }
}
#[derive(Clone)]
pub struct SplitN<P> { of: Split<P>, n: usize }
impl<P: Pattern> Iterator for SplitN<P> { type Item = &str; fn next(&mut self) -> Option<&str> { if self.n == 0 { return None } self.n -= 1; if self.n == 0 { let r = self.of.remainder(); self.of.open = false; r } else { self.of.next() } } }
#[derive(Clone)]
pub struct RSplitN<P> { of: Split<P>, n: usize }
impl<P: Pattern> Iterator for RSplitN<P> { type Item = &str; fn next(&mut self) -> Option<&str> { if self.n == 0 { return None } self.n -= 1; if self.n == 0 { let r = self.of.remainder(); self.of.open = false; r } else { self.of.next_back() } } }
#[derive(Clone)]
pub struct Lines { of: Split<char> }
impl Iterator for Lines { type Item = &str; fn next(&mut self) -> Option<&str> { let l = self.of.next()?; Some(l.strip_suffix('\r').unwrap_or(l)) } }
impl DoubleEndedIterator for Lines { fn next_back(&mut self) -> Option<&str> { let l = self.of.next_back()?; Some(l.strip_suffix('\r').unwrap_or(l)) } }
#[derive(Clone)]
pub struct SplitWhitespace { s: &str }
impl Iterator for SplitWhitespace { type Item = &str; fn next(&mut self) -> Option<&str> { let s = self.s.trim_start(); if s.is_empty() { self.s = s; return None } let (a, b) = s.split_at(s.find(char::is_whitespace).unwrap_or(s.len())); self.s = b; Some(a) } }
impl DoubleEndedIterator for SplitWhitespace { fn next_back(&mut self) -> Option<&str> { let s = self.s.trim_end(); if s.is_empty() { self.s = s; return None } let i = s.char_indices().rfind(|c| c.1.is_whitespace()).map_or(0, |c| c.0 + c.1.len_utf8()); let (a, b) = s.split_at(i); self.s = a; Some(b) } }
#[derive(Clone)]
pub struct MatchIndices<P> { s: &str, at: usize, p: P }
impl<P: Pattern> Iterator for MatchIndices<P> { type Item = (usize, &str); #[inline] fn next(&mut self) -> Option<(usize, &str)> { if self.at > self.s.len() { return None } let (a, b) = self.p.find_in(self.s, self.at)?; self.at = if a == b { b + self.s[b..].chars().next().map_or(1, char::len_utf8) } else { b }; Some((a, &self.s[a..b])) } }
#[derive(Clone)]
pub struct Matches<P> { s: &str, at: usize, p: P }
impl<P: Pattern> Iterator for Matches<P> { type Item = &str; #[inline] fn next(&mut self) -> Option<&str> { if self.at > self.s.len() { return None } let (a, b) = self.p.find_in(self.s, self.at)?; self.at = if a == b { b + self.s[b..].chars().next().map_or(1, char::len_utf8) } else { b }; Some(&self.s[a..b]) } }
