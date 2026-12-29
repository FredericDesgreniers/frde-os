use crate::{mem::{ManuallyDrop, MaybeUninit}, fmt, hash::{Hash, Hasher}, cmp::Ordering, slice};
pub fn from_fn<T, const N: usize, F: FnMut(usize) -> T>(mut f: F) -> [T; N] {
    let mut out = MaybeUninit::<[T; N]>::uninit();
    let p = out.as_mut_ptr() as *mut T;
    let mut i = 0;
    while i < N { unsafe { p.add(i).write(f(i)) }; i += 1; }
    unsafe { out.assume_init() }
}
#[inline]
pub fn from_ref<T>(v: &T) -> &[T; 1] { unsafe { &*(v as *const T as *const [T; 1]) } }
impl<T, const N: usize> [T; N] {
    pub fn map<U, F: FnMut(T) -> U>(self, mut f: F) -> [U; N] {
        let me = ManuallyDrop::new(self);
        let p = &*me as *const [T; N] as *const T;
        from_fn(|i| f(unsafe { p.add(i).read() }))
    }
    #[inline]
    pub const fn as_slice(&self) -> &[T] { self }
    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [T] { self }
    pub fn each_ref(&self) -> [&T; N] { let p = self as *const [T; N] as *const T; from_fn(|i| unsafe { &*p.add(i) }) }
    pub fn each_mut(&mut self) -> [&mut T; N] { let p = self as *mut [T; N] as *mut T; from_fn(|i| unsafe { &mut *p.add(i) }) }
}
/// The values of an array that was given away.
pub struct IntoIter<T, const N: usize> { all: MaybeUninit<[T; N]>, at: usize, end: usize }
impl<T, const N: usize> IntoIter<T, N> { fn ptr(&self) -> *mut T { self.all.as_ptr() as *mut T } pub fn as_slice(&self) -> &[T] { unsafe { slice::from_raw_parts(self.ptr().add(self.at), self.end - self.at) } } }
impl<T, const N: usize> Iterator for IntoIter<T, N> {
    type Item = T;
    #[inline]
    fn next(&mut self) -> Option<T> { if self.at == self.end { return None } let i = self.at; self.at = i.wrapping_add(1); Some(unsafe { self.ptr().add(i).read() }) }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) { let n = self.end - self.at; (n, Some(n)) }
}
impl<T, const N: usize> DoubleEndedIterator for IntoIter<T, N> { #[inline] fn next_back(&mut self) -> Option<T> { if self.at == self.end { return None } self.end -= 1; Some(unsafe { self.ptr().add(self.end).read() }) } }
impl<T, const N: usize> ExactSizeIterator for IntoIter<T, N> {}
impl<T: Clone, const N: usize> Clone for IntoIter<T, N> {
    fn clone(&self) -> Self {
        let mut out = IntoIter { all: MaybeUninit::uninit(), at: self.at, end: self.at };
        for v in self.as_slice() { unsafe { out.ptr().add(out.end).write(v.clone()) }; out.end += 1; }
        out
    }
}
unsafe impl<T, const N: usize> Drop for IntoIter<T, N> { fn drop(&mut self) { while self.at < self.end { unsafe { self.ptr().add(self.at).drop_in_place() }; self.at += 1; } } }
impl<T, const N: usize> IntoIterator for [T; N] { type Item = T; type IntoIter = IntoIter<T, N>; #[inline] fn into_iter(self) -> IntoIter<T, N> { IntoIter { all: MaybeUninit::new(self), at: 0, end: N } } }
impl<T, const N: usize> IntoIterator for &[T; N] { type Item = &T; type IntoIter = slice::Iter<T>; #[inline] fn into_iter(self) -> slice::Iter<T> { self.iter() } }
impl<T, const N: usize> IntoIterator for &mut [T; N] { type Item = &mut T; type IntoIter = slice::IterMut<T>; #[inline] fn into_iter(self) -> slice::IterMut<T> { self.iter_mut() } }
impl<A: PartialEq<B>, B, const N: usize> PartialEq<[B; N]> for [A; N] { #[inline] fn eq(&self, o: &[B; N]) -> bool { self[..] == o[..] } }
impl<A: PartialEq<B>, B, const N: usize> PartialEq<[B]> for [A; N] { fn eq(&self, o: &[B]) -> bool { self[..] == *o } }
impl<A: PartialEq<B>, B, const N: usize> PartialEq<&[B]> for [A; N] { fn eq(&self, o: &&[B]) -> bool { self[..] == **o } }
impl<A: PartialEq<B>, B, const N: usize> PartialEq<[B; N]> for [A] { fn eq(&self, o: &[B; N]) -> bool { *self == o[..] } }
impl<A: PartialEq<B>, B, const N: usize> PartialEq<[B; N]> for &[A] { fn eq(&self, o: &[B; N]) -> bool { **self == o[..] } }
impl<T: Eq, const N: usize> Eq for [T; N] {}
impl<T: PartialOrd, const N: usize> PartialOrd for [T; N] { fn partial_cmp(&self, o: &[T; N]) -> Option<Ordering> { self[..].partial_cmp(&o[..]) } }
impl<T: Ord, const N: usize> Ord for [T; N] { fn cmp(&self, o: &[T; N]) -> Ordering { self[..].cmp(&o[..]) } }
impl<T: Hash, const N: usize> Hash for [T; N] { fn hash<H: Hasher>(&self, h: &mut H) { self[..].hash(h) } }
impl<T: fmt::Debug, const N: usize> fmt::Debug for [T; N] { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { self[..].fmt(f) } }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TryFromSliceError;
impl fmt::Display for TryFromSliceError { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("could not convert slice to array") } }
impl<T: Copy, const N: usize> TryFrom<&[T]> for [T; N] { type Error = TryFromSliceError; #[inline] fn try_from(s: &[T]) -> Result<[T; N], TryFromSliceError> { if s.len() == N { Ok(unsafe { *(s.as_ptr() as *const [T; N]) }) } else { Err(TryFromSliceError) } } }
impl<T, const N: usize> TryFrom<&[T]> for &[T; N] { type Error = TryFromSliceError; #[inline] fn try_from(s: &[T]) -> Result<&[T; N], TryFromSliceError> { if s.len() == N { Ok(unsafe { &*(s.as_ptr() as *const [T; N]) }) } else { Err(TryFromSliceError) } } }
impl<T, const N: usize> TryFrom<&mut [T]> for &mut [T; N] { type Error = TryFromSliceError; #[inline] fn try_from(s: &mut [T]) -> Result<&mut [T; N], TryFromSliceError> { if s.len() == N { Ok(unsafe { &mut *(s.as_mut_ptr() as *mut [T; N]) }) } else { Err(TryFromSliceError) } } }
impl<T, const N: usize> TryFrom<Vec<T>> for [T; N] {
    type Error = Vec<T>;
    fn try_from(v: Vec<T>) -> Result<[T; N], Vec<T>> { if v.len() != N { return Err(v) } let mut i = v.into_iter(); Ok(from_fn(|_| i.next().unwrap())) }
}
impl<T, const N: usize> TryFrom<Box<[T]>> for Box<[T; N]> { type Error = Box<[T]>; fn try_from(b: Box<[T]>) -> Result<Box<[T; N]>, Box<[T]>> { if b.len() == N { Ok(unsafe { Box::from_raw(Box::into_raw(b) as *mut [T; N]) }) } else { Err(b) } } }
