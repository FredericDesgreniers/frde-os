use crate::{intrinsics as i, fmt, ops::*, slice::SliceIndex, str::{self, FromStr, Pattern}, cmp::Ordering, hash::{Hash, Hasher}, borrow::Cow, mem};
/// Text that grows. Its bytes are always whole UTF-8.
#[lang = "string"]
pub struct String { b: Vec<u8> }
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FromUtf8Error { b: Vec<u8>, e: str::Utf8Error }
impl FromUtf8Error { pub fn into_bytes(self) -> Vec<u8> { self.b } pub fn utf8_error(&self) -> str::Utf8Error { self.e } pub fn as_bytes(&self) -> &[u8] { &self.b } }
impl fmt::Display for FromUtf8Error { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { self.e.fmt(f) } }
impl crate::error::Error for FromUtf8Error {}
impl String {
    #[inline] pub const fn new() -> String { String { b: Vec::new() } }
    #[inline] pub fn with_capacity(n: usize) -> String { String { b: Vec::with_capacity(n) } }
    pub fn from_utf8(b: Vec<u8>) -> Result<String, FromUtf8Error> { match str::from_utf8(&b) { Ok(_) => Ok(String { b }), Err(e) => Err(FromUtf8Error { b, e }) } }
    #[inline] pub unsafe fn from_utf8_unchecked(b: Vec<u8>) -> String { String { b } }
    pub fn from_utf8_lossy(b: &[u8]) -> Cow<str> {
        let mut at = match str::from_utf8(b) { Ok(s) => return Cow::Borrowed(s), Err(_) => 0 };
        let mut s = String::with_capacity(b.len());
        loop {
            match str::from_utf8(&b[at..]) {
                Ok(t) => { s.push_str(t); return Cow::Owned(s) }
                Err(e) => { let n = e.valid_up_to(); s.push_str(unsafe { str::from_utf8_unchecked(&b[at..at + n]) }); s.push('\u{fffd}'); match e.error_len() { Some(k) => at += n + k, None => return Cow::Owned(s) } }
            }
        }
    }
    pub fn from_utf16(u: &[u16]) -> Result<String, crate::char::DecodeUtf16Error> { crate::char::decode_utf16(u.iter().copied()).collect() }
    pub fn from_utf16_lossy(u: &[u16]) -> String { crate::char::decode_utf16(u.iter().copied()).map(|c| c.unwrap_or('\u{fffd}')).collect() }
    #[inline] pub fn as_str(&self) -> &str { unsafe { str::from_utf8_unchecked(self.b.as_slice()) } }
    #[inline] pub fn as_mut_str(&mut self) -> &mut str { unsafe { str::from_utf8_unchecked_mut(self.b.as_mut_slice()) } }
    #[inline] pub fn as_bytes(&self) -> &[u8] { self.b.as_slice() }
    #[inline] pub fn into_bytes(self) -> Vec<u8> { self.b }
    #[inline] pub unsafe fn as_mut_vec(&mut self) -> &mut Vec<u8> { &mut self.b }
    #[inline] pub fn len(&self) -> usize { self.b.len() }
    #[inline] pub fn is_empty(&self) -> bool { self.b.len() == 0 }
    #[inline] pub fn capacity(&self) -> usize { self.b.capacity() }
    pub fn reserve(&mut self, n: usize) { self.b.reserve(n) }
    pub fn shrink_to_fit(&mut self) { self.b.shrink_to_fit() }
    #[inline] pub fn push_str(&mut self, s: &str) { self.b.extend_from_slice(s.as_bytes()) }
    #[inline] pub fn push(&mut self, c: char) { if c.is_ascii() { self.b.push(c as u8) } else { let mut t = [0; 4]; self.b.extend_from_slice(c.encode_utf8(&mut t).as_bytes()) } }
    pub fn pop(&mut self) -> Option<char> { let c = self.chars().next_back()?; let n = self.len() - c.len_utf8(); self.b.truncate(n); Some(c) }
    pub fn truncate(&mut self, n: usize) { if n <= self.len() { assert!(self.is_char_boundary(n)); self.b.truncate(n) } }
    pub fn clear(&mut self) { self.b.clear() }
    pub fn remove(&mut self, i: usize) -> char { let c = match self[i..].chars().next() { Some(c) => c, None => panic!("cannot remove a char from the end of a string") }; self.b.drain(i..i + c.len_utf8()); c }
    pub fn insert(&mut self, i: usize, c: char) { let mut t = [0; 4]; self.insert_str(i, c.encode_utf8(&mut t)) }
    pub fn insert_str(&mut self, i: usize, s: &str) { assert!(self.is_char_boundary(i)); let rest = self.b.split_off(i); self.b.extend_from_slice(s.as_bytes()); self.b.extend_from_slice(&rest); }
    pub fn retain(&mut self, mut f: impl FnMut(char) -> bool) { let mut s = String::with_capacity(self.len()); for c in self.chars() { if f(c) { s.push(c) } } *self = s; }
    pub fn split_off(&mut self, i: usize) -> String { assert!(self.is_char_boundary(i)); String { b: self.b.split_off(i) } }
    pub fn drain(&mut self, r: impl RangeBounds<usize>) -> IntoChars { let r = crate::slice::range(r, self.len()); assert!(self.is_char_boundary(r.start) && self.is_char_boundary(r.end)); String { b: self.b.drain(r).collect() }.into_chars() }
    pub fn replace_range(&mut self, r: impl RangeBounds<usize>, s: &str) { let r = crate::slice::range(r, self.len()); assert!(self.is_char_boundary(r.start) && self.is_char_boundary(r.end)); let rest = self.b.split_off(r.end); self.b.truncate(r.start); self.b.extend_from_slice(s.as_bytes()); self.b.extend_from_slice(&rest); }
    pub fn extend_from_within(&mut self, r: impl RangeBounds<usize>) { let r = crate::slice::range(r, self.len()); let s = String::from(&self[r]); self.push_str(&s); }
    pub fn into_boxed_str(self) -> Box<str> { let p = Box::into_raw(self.b.into_boxed_slice()); unsafe { Box::from_raw(p as *mut str) } }
    pub fn leak(self) -> &static mut str { Box::leak(self.into_boxed_str()) }
    pub fn into_chars(self) -> IntoChars { IntoChars { s: self, at: 0 } }
}
/// The characters of a string that was given away.
#[derive(Clone)]
pub struct IntoChars { s: String, at: usize }
impl IntoChars { pub fn as_str(&self) -> &str { &self.s[self.at..] } }
impl Iterator for IntoChars { type Item = char; fn next(&mut self) -> Option<char> { let c = self.s[self.at..].chars().next()?; self.at += c.len_utf8(); Some(c) } fn size_hint(&self) -> (usize, Option<usize>) { self.s[self.at..].chars().size_hint() } }
impl DoubleEndedIterator for IntoChars { fn next_back(&mut self) -> Option<char> { if self.at == self.s.len() { None } else { self.s.pop() } } }
impl fmt::Display for IntoChars { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str(self.as_str()) } }
impl Deref for String { type Target = str; #[inline] fn deref(&self) -> &str { self.as_str() } }
impl DerefMut for String { #[inline] fn deref_mut(&mut self) -> &mut str { self.as_mut_str() } }
impl<I: SliceIndex<str>> Index<I> for String { type Output = I::Output; #[inline] fn index(&self, i: I) -> &I::Output { i.index(self.as_str()) } }
impl<I: SliceIndex<str>> IndexMut<I> for String { #[inline] fn index_mut(&mut self, i: I) -> &mut I::Output { i.index_mut(self.as_mut_str()) } }
impl Clone for String { fn clone(&self) -> Self { String { b: self.b.clone() } } }
impl Default for String { #[inline] fn default() -> Self { String::new() } }
impl fmt::Display for String { #[inline] fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.pad(self.as_str()) } }
impl fmt::Debug for String { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { self.as_str().fmt(f) } }
impl fmt::Write for String { #[inline] fn write_str(&mut self, s: &str) -> fmt::Result { self.push_str(s); Ok(()) } #[inline] fn write_char(&mut self, c: char) -> fmt::Result { self.push(c); Ok(()) } }
impl PartialEq for String { #[inline] fn eq(&self, o: &String) -> bool { self.as_str() == o.as_str() } }
impl PartialEq<str> for String { #[inline] fn eq(&self, o: &str) -> bool { self.as_str() == o } }
impl PartialEq<&str> for String { #[inline] fn eq(&self, o: &&str) -> bool { self.as_str() == *o } }
impl PartialEq<String> for str { #[inline] fn eq(&self, o: &String) -> bool { self == o.as_str() } }
impl PartialEq<String> for &str { #[inline] fn eq(&self, o: &String) -> bool { *self == o.as_str() } }
impl Eq for String {}
impl PartialOrd for String { fn partial_cmp(&self, o: &String) -> Option<Ordering> { Some(self.as_str().cmp(o.as_str())) } }
impl Ord for String { fn cmp(&self, o: &String) -> Ordering { self.as_str().cmp(o.as_str()) } }
impl Hash for String { #[inline] fn hash<H: Hasher>(&self, h: &mut H) { self.as_str().hash(h) } }
impl AsRef<str> for String { #[inline] fn as_ref(&self) -> &str { self.as_str() } }
impl AsRef<[u8]> for String { #[inline] fn as_ref(&self) -> &[u8] { self.as_bytes() } }
impl From<&str> for String { #[inline] fn from(s: &str) -> Self { String { b: s.as_bytes().to_vec() } } }
impl From<&mut str> for String { fn from(s: &mut str) -> Self { String { b: s.as_bytes().to_vec() } } }
impl From<&String> for String { fn from(s: &String) -> Self { s.clone() } }
impl From<char> for String { fn from(c: char) -> Self { let mut s = String::new(); s.push(c); s } }
impl From<Box<str>> for String { fn from(s: Box<str>) -> Self { s.into_string() } }
impl From<Cow<str>> for String { fn from(s: Cow<str>) -> Self { s.into_owned() } }
impl FromStr for String { type Err = crate::convert::Infallible; fn from_str(s: &str) -> Result<String, crate::convert::Infallible> { Ok(String::from(s)) } }
impl Add<&str> for String { type Output = String; fn add(mut self, o: &str) -> String { self.push_str(o); self } }
impl AddAssign<&str> for String { fn add_assign(&mut self, o: &str) { self.push_str(o) } }
macro_rules! from { ($($t:ty: $v:ident $s:ident => $e:expr;)*) => { $(
    impl Extend<$t> for String { fn extend<I: IntoIterator<Item = $t>>(&mut self, i: I) { let $s = self; for $v in i { $e; } } }
    impl FromIterator<$t> for String { fn from_iter<I: IntoIterator<Item = $t>>(i: I) -> Self { let mut s = String::new(); s.extend(i); s } }
)* } }
from! { char: c s => s.push(c); &char: c s => s.push(*c); &str: t s => s.push_str(t); String: t s => s.push_str(&t); &String: t s => s.push_str(t); Cow<str>: t s => s.push_str(&t); Box<str>: t s => s.push_str(&t); }
pub trait ToString { fn to_string(&self) -> String; }
impl<T: fmt::Display + ?Sized> ToString for T { fn to_string(&self) -> String {
    // What needs no choice of how it's written.
    if unsafe { i::type_id::<T>() == i::type_id::<str>() } { return String::from(unsafe { *(&raw const self as *const &str) }) }
    if unsafe { i::type_id::<T>() == i::type_id::<String>() } { return unsafe { *(&raw const self as *const &String) }.clone() }
    if let Some((up, n)) = fmt::whole(self) { return fmt::decimal(up, n) }
    let mut s = String::new(); fmt::write(&mut s, format_args!("{}", self)).expect("a Display implementation returned an error unexpectedly"); s } }
