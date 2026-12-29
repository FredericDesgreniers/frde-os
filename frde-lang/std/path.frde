//! Names of files. Linux takes any bytes for these, so they aren't always text.
use crate::{borrow::Borrow, cmp::Ordering, fmt, ops::Deref};
#[repr(transparent)]
pub struct Path([u8]);
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PathBuf(Vec<u8>);
/// What the system says, such as one part of a path.
#[repr(transparent)]
pub struct OsStr([u8]);
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OsString(Vec<u8>);

fn os(b: &[u8]) -> &OsStr { unsafe { &*(b as *const [u8] as *const OsStr) } }
fn path(b: &[u8]) -> &Path { unsafe { &*(b as *const [u8] as *const Path) } }
fn lossy(b: &[u8]) -> crate::borrow::Cow<str> { String::from_utf8_lossy(b) }

impl OsStr {
    pub fn new<S: AsRef<OsStr> + ?Sized>(s: &S) -> &OsStr { s.as_ref() }
    pub fn to_str(&self) -> Option<&str> { crate::str::from_utf8(&self.0).ok() }
    pub fn to_string_lossy(&self) -> crate::borrow::Cow<str> { lossy(&self.0) }
    pub fn to_os_string(&self) -> OsString { OsString(self.0.to_vec()) }
    pub fn is_empty(&self) -> bool { self.0.is_empty() }
    pub fn len(&self) -> usize { self.0.len() }
    pub fn from_bytes(b: &[u8]) -> &OsStr { os(b) }
    pub fn as_bytes(&self) -> &[u8] { &self.0 }
}
impl OsString { pub fn into_string(self) -> Result<String, OsString> { String::from_utf8(self.0).map_err(|e| OsString(e.into_bytes())) } }
impl PartialEq for OsStr { fn eq(&self, o: &OsStr) -> bool { self.0 == o.0 } }
impl Eq for OsStr {}
impl PartialEq<str> for OsStr { fn eq(&self, o: &str) -> bool { &self.0 == o.as_bytes() } }
impl PartialEq<str> for OsString { fn eq(&self, o: &str) -> bool { self.0 == o.as_bytes() } }
impl PartialEq<&str> for OsString { fn eq(&self, o: &&str) -> bool { self.0 == o.as_bytes() } }

/// The parts between the slashes, and the slash that it can start with.
fn parts(b: &[u8]) -> impl DoubleEndedIterator<Item = &[u8]> {
    let root = if b.first() == Some(&b'/') { Some(&b[..1]) } else { None };
    // A dot only says something at the start.
    let dot = root.is_none() && (b == b"." || b.starts_with(b"./"));
    root.into_iter().chain(if dot { Some(&b[..1]) } else { None }).chain(b.split(|c| *c == b'/').filter(|p| !p.is_empty() && *p != b"."))
}
/// A name before and after its last dot.
fn split(name: &[u8]) -> (&[u8], Option<&[u8]>) {
    match name.iter().rposition(|c| *c == b'.') { Some(at) if at > 0 && name != b".." => (&name[..at], Some(&name[at + 1..])), _ => (name, None) }
}
impl Path {
    pub fn new<S: AsRef<OsStr> + ?Sized>(s: &S) -> &Path { path(&s.as_ref().0) }
    pub fn as_os_str(&self) -> &OsStr { os(&self.0) }
    pub fn to_str(&self) -> Option<&str> { self.as_os_str().to_str() }
    pub fn to_string_lossy(&self) -> crate::borrow::Cow<str> { lossy(&self.0) }
    pub fn to_path_buf(&self) -> PathBuf { PathBuf(self.0.to_vec()) }
    pub fn display(&self) -> Display { Display(self) }
    pub fn is_absolute(&self) -> bool { self.0.first() == Some(&b'/') }
    pub fn file_name(&self) -> Option<&OsStr> { parts(&self.0).next_back().filter(|p| *p != b"/" && *p != b".." && *p != b".").map(os) }
    pub fn file_stem(&self) -> Option<&OsStr> { self.file_name().map(|n| os(split(&n.0).0)) }
    pub fn extension(&self) -> Option<&OsStr> { split(&self.file_name()?.0).1.map(os) }
    pub fn parent(&self) -> Option<&Path> {
        let last = parts(&self.0).next_back().filter(|p| *p != b"/")?;
        // Without what comes after the part before it.
        let mut n = last.as_ptr() as usize - self.0.as_ptr() as usize;
        loop {
            if n > 1 && self.0[n - 1] == b'/' { n -= 1; } else if n > 2 && self.0[n - 1] == b'.' && self.0[n - 2] == b'/' { n -= 1; } else { break }
        }
        Some(path(&self.0[..n]))
    }
    pub fn join<P: AsRef<Path>>(&self, p: P) -> PathBuf { let mut b = self.to_path_buf(); b.push(p); b }
    pub fn with_file_name<S: AsRef<OsStr>>(&self, s: S) -> PathBuf { let mut b = self.parent().filter(|_| self.file_name().is_some()).unwrap_or(self).to_path_buf(); b.push(path(&s.as_ref().0)); b }
    pub fn with_extension<S: AsRef<OsStr>>(&self, s: S) -> PathBuf {
        let Some(stem) = self.file_stem() else { return self.to_path_buf() };
        let mut name = self.0[..stem.0.as_ptr() as usize - self.0.as_ptr() as usize + stem.len()].to_vec();
        if !s.as_ref().is_empty() { name.push(b'.'); name.extend_from_slice(&s.as_ref().0); }
        PathBuf(name)
    }
    pub fn starts_with<P: AsRef<Path>>(&self, p: P) -> bool { let mut mine = parts(&self.0); parts(&p.as_ref().0).all(|a| mine.next() == Some(a)) }
    pub fn ends_with<P: AsRef<Path>>(&self, p: P) -> bool { let mut mine = parts(&self.0).rev(); parts(&p.as_ref().0).rev().all(|a| mine.next() == Some(a)) }
    pub fn exists(&self) -> bool { crate::fs::metadata(self).is_ok() }
    pub fn is_file(&self) -> bool { crate::fs::metadata(self).is_ok_and(|m| m.is_file()) }
    pub fn is_dir(&self) -> bool { crate::fs::metadata(self).is_ok_and(|m| m.is_dir()) }
}
impl PathBuf {
    pub fn new() -> PathBuf { PathBuf(Vec::new()) }
    pub fn push<P: AsRef<Path>>(&mut self, p: P) {
        let p = p.as_ref();
        if p.is_absolute() { self.0.clear(); } else if !self.0.is_empty() && self.0.last() != Some(&b'/') { self.0.push(b'/'); }
        self.0.extend_from_slice(&p.0);
    }
    pub fn pop(&mut self) -> bool { match self.parent().map(|p| p.0.len()) { Some(n) => { self.0.truncate(n); true } None => false } }
    pub fn as_path(&self) -> &Path { self }
    pub fn into_os_string(self) -> OsString { OsString(self.0) }
}
impl PartialEq for Path { fn eq(&self, o: &Path) -> bool { parts(&self.0).eq(parts(&o.0)) } }
impl Eq for Path {}
impl PartialOrd for Path { fn partial_cmp(&self, o: &Path) -> Option<Ordering> { Some(self.cmp(o)) } }
impl Ord for Path { fn cmp(&self, o: &Path) -> Ordering { parts(&self.0).cmp(parts(&o.0)) } }
impl Deref for PathBuf { type Target = Path; fn deref(&self) -> &Path { path(&self.0) } }
impl Deref for OsString { type Target = OsStr; fn deref(&self) -> &OsStr { os(&self.0) } }
impl Borrow<Path> for PathBuf { fn borrow(&self) -> &Path { self } }
impl crate::borrow::ToOwned for Path { type Owned = PathBuf; fn to_owned(&self) -> PathBuf { self.to_path_buf() } }
impl AsRef<Path> for Path { fn as_ref(&self) -> &Path { self } }
impl AsRef<Path> for PathBuf { fn as_ref(&self) -> &Path { self } }
impl AsRef<Path> for str { fn as_ref(&self) -> &Path { path(self.as_bytes()) } }
impl AsRef<Path> for String { fn as_ref(&self) -> &Path { path(self.as_bytes()) } }
impl AsRef<Path> for OsStr { fn as_ref(&self) -> &Path { path(&self.0) } }
impl AsRef<Path> for OsString { fn as_ref(&self) -> &Path { path(&self.0) } }
impl AsRef<OsStr> for OsStr { fn as_ref(&self) -> &OsStr { self } }
impl AsRef<OsStr> for OsString { fn as_ref(&self) -> &OsStr { self } }
impl AsRef<OsStr> for str { fn as_ref(&self) -> &OsStr { os(self.as_bytes()) } }
impl AsRef<OsStr> for String { fn as_ref(&self) -> &OsStr { os(self.as_bytes()) } }
impl AsRef<OsStr> for Path { fn as_ref(&self) -> &OsStr { os(&self.0) } }
impl AsRef<OsStr> for PathBuf { fn as_ref(&self) -> &OsStr { os(&self.0) } }
impl<S: AsRef<OsStr> + ?Sized> From<&S> for PathBuf { fn from(s: &S) -> PathBuf { PathBuf(s.as_ref().0.to_vec()) } }
impl From<String> for PathBuf { fn from(s: String) -> PathBuf { PathBuf(s.into_bytes()) } }
impl From<OsString> for PathBuf { fn from(s: OsString) -> PathBuf { PathBuf(s.0) } }
impl<P: AsRef<Path>> FromIterator<P> for PathBuf { fn from_iter<I: IntoIterator<Item = P>>(i: I) -> PathBuf { let mut b = PathBuf::new(); for p in i { b.push(p); } b } }
pub struct Display(&Path);
impl fmt::Display for Display { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { fmt::Display::fmt(&*lossy(&self.0.0), f) } }
impl fmt::Debug for Path { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { fmt::Debug::fmt(&*lossy(&self.0), f) } }
impl fmt::Debug for PathBuf { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { fmt::Debug::fmt(&**self, f) } }
impl fmt::Debug for OsStr { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { fmt::Debug::fmt(&*lossy(&self.0), f) } }
impl fmt::Debug for OsString { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { fmt::Debug::fmt(&**self, f) } }
