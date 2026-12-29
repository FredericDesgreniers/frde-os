use crate::{alloc::{self, Layout}, ptr::{self, NonNull}, mem, fmt, ops::*, slice::{self, SliceIndex}, cmp::Ordering, hash::{Hash, Hasher}, marker::PhantomData, borrow::Cow};
/// A list that grows. Only the first `len` values are there.
#[lang = "vec"]
pub struct Vec<T> { p: NonNull<T>, cap: usize, len: usize, of: PhantomData<T> }
unsafe impl<T: Send> Send for Vec<T> {}
unsafe impl<T: Sync> Sync for Vec<T> {}

/// Room for `new` values instead of `old`, with what was there still there.
unsafe fn resize(p: *mut u8, size: usize, align: usize, old: usize, new: usize) -> *mut u8 {
    let l = match size.checked_mul(new) { Some(s) if s <= isize::MAX as usize - 15 => Layout::from_size_align_unchecked(s, align), _ => alloc::no_room() };
    // It fit when it was asked for.
    let had = Layout::from_size_align_unchecked(size.wrapping_mul(old), align);
    if l.size() == 0 { alloc::free(p, had); return align as *mut u8 }
    if had.size() == 0 { return alloc::must(l) }
    let q = alloc::realloc(p, had, l.size());
    if q.is_null() { alloc::handle_alloc_error(l) }
    q
}
impl<T> Vec<T> {
    #[inline] pub const fn new() -> Vec<T> { Vec { p: NonNull::dangling(), cap: 0, len: 0, of: PhantomData } }
    #[inline] pub fn with_capacity(n: usize) -> Vec<T> { let mut v = Vec::new(); if n > 0 { v.set_room(n); } v }
    #[inline] pub unsafe fn from_raw_parts(p: *mut T, len: usize, cap: usize) -> Vec<T> { Vec { p: NonNull::new_unchecked(p), cap, len, of: PhantomData } }
    fn set_room(&mut self, n: usize) { unsafe { self.p = NonNull::new_unchecked(resize(self.p.as_ptr() as *mut u8, mem::size_of::<T>(), mem::align_of::<T>(), self.cap, n) as *mut T); } self.cap = n; }
    #[cold]
    fn grow(&mut self, more: usize) {
        if mem::size_of::<T>() == 0 { self.cap = usize::MAX; return }
        let need = match self.len.checked_add(more) { Some(n) => n, None => alloc::no_room() };
        let least = if mem::size_of::<T>() == 1 { 8 } else if mem::size_of::<T>() <= 1024 { 4 } else { 1 };
        self.set_room(need.max(self.cap.saturating_mul(2)).max(least));
    }
    #[inline] pub fn reserve(&mut self, more: usize) { if more > self.cap.wrapping_sub(self.len) { self.grow(more) } }
    pub fn reserve_exact(&mut self, more: usize) { if more > self.cap - self.len { if mem::size_of::<T>() == 0 { return self.grow(more) } self.set_room(self.len + more) } }
    pub fn try_reserve(&mut self, more: usize) -> Result<(), TryReserveError> {
        if more <= self.cap - self.len { return Ok(()) }
        if mem::size_of::<T>() == 0 { self.cap = usize::MAX; return Ok(()) }
        let Some(need) = self.len.checked_add(more) else { return Err(TryReserveError) };
        let Ok(l) = Layout::array::<T>(need) else { return Err(TryReserveError) };
        unsafe {
            let p = if self.cap == 0 { alloc::alloc(l) } else { alloc::realloc(self.p.as_ptr() as *mut u8, Layout::from_size_align_unchecked(self.cap.wrapping_mul(mem::size_of::<T>()), mem::align_of::<T>()), l.size()) };
            if p.is_null() { return Err(TryReserveError) }
            self.p = NonNull::new_unchecked(p as *mut T);
        }
        self.cap = need;
        Ok(())
    }
    pub fn try_reserve_exact(&mut self, more: usize) -> Result<(), TryReserveError> { self.try_reserve(more) }
    pub fn shrink_to_fit(&mut self) { if self.cap > self.len && mem::size_of::<T>() != 0 { self.set_room(self.len) } }
    pub fn shrink_to(&mut self, n: usize) { if self.cap > n.max(self.len) && mem::size_of::<T>() != 0 { self.set_room(n.max(self.len)) } }
    #[inline] pub const fn len(&self) -> usize { self.len }
    #[inline] pub const fn is_empty(&self) -> bool { self.len == 0 }
    #[inline] pub fn capacity(&self) -> usize { if mem::size_of::<T>() == 0 { usize::MAX } else { self.cap } }
    #[inline] pub unsafe fn set_len(&mut self, n: usize) { self.len = n; }
    #[inline] pub fn as_ptr(&self) -> *const T { self.p.as_ptr() as *const T }
    #[inline] pub fn as_mut_ptr(&mut self) -> *mut T { self.p.as_ptr() }
    #[inline] pub fn as_slice(&self) -> &[T] { unsafe { slice::from_raw_parts(self.p.as_ptr() as *const T, self.len) } }
    #[inline] pub fn as_mut_slice(&mut self) -> &mut [T] { unsafe { slice::from_raw_parts_mut(self.p.as_ptr(), self.len) } }
    #[inline]
    pub fn push(&mut self, v: T) { if self.len == self.cap { self.grow(1) } unsafe { self.p.as_ptr().add(self.len).write(v); self.len = crate::intrinsics::add_wrap(self.len, 1); } }
    #[inline] pub fn push_mut(&mut self, v: T) -> &mut T { self.push(v); let n = self.len - 1; &mut self.as_mut_slice()[n] }
    #[inline] pub fn pop(&mut self) -> Option<T> { if self.len == 0 { return None } unsafe { self.len = crate::intrinsics::sub_wrap(self.len, 1); Some(self.p.as_ptr().add(self.len).read()) } }
    pub fn pop_if(&mut self, f: impl FnOnce(&mut T) -> bool) -> Option<T> { if f(self.last_mut()?) { self.pop() } else { None } }
    pub fn insert(&mut self, i: usize, v: T) {
        let n = self.len;
        if i > n { panic!("insertion index (is {i}) should be <= len (is {n})") }
        self.reserve(1);
        unsafe { let p = self.p.as_ptr().add(i); ptr::copy(p as *const T, p.add(1), n - i); p.write(v); }
        self.len = n + 1;
    }
    pub fn remove(&mut self, i: usize) -> T {
        let n = self.len;
        if i >= n { panic!("removal index (is {i}) should be < len (is {n})") }
        unsafe { let p = self.p.as_ptr().add(i); let v = p.read(); ptr::copy(p.add(1) as *const T, p, n - i - 1); self.len = n - 1; v }
    }
    pub fn swap_remove(&mut self, i: usize) -> T { let n = self.len; if i >= n { panic!("swap_remove index (is {i}) should be < len (is {n})") } self.swap(i, n - 1); self.pop().unwrap() }
    pub fn truncate(&mut self, n: usize) { while self.len > n { self.len -= 1; unsafe { self.p.as_ptr().add(self.len).drop_in_place() } } }
    #[inline] pub fn clear(&mut self) { if mem::needs_drop::<T>() { self.truncate(0) } else { self.len = 0 } }
    pub fn append(&mut self, o: &mut Vec<T>) { self.reserve(o.len); unsafe { ptr::copy_nonoverlapping(o.as_ptr(), self.p.as_ptr().add(self.len), o.len); } self.len = self.len.wrapping_add(o.len); o.len = 0; }
    pub fn split_off(&mut self, i: usize) -> Vec<T> { let n = self.len; if i > n { panic!("`at` split index (is {i}) should be <= len (is {n})") } let mut v = Vec::with_capacity(n - i); unsafe { ptr::copy_nonoverlapping(self.as_ptr().add(i), v.p.as_ptr(), n - i); } v.len = n - i; self.len = i; v }
    pub fn extend_from_slice(&mut self, s: &[T]) where T: Clone {
        self.reserve(s.len());
        if unsafe { crate::intrinsics::is_plain::<T>() } { unsafe { ptr::copy_nonoverlapping(s.as_ptr(), self.p.as_ptr().add(self.len), s.len()); } self.len = self.len.wrapping_add(s.len()); return }
        // Counted at the end, because nothing runs after a `clone` that panics.
        let mut p = unsafe { self.p.as_ptr().add(self.len) };
        for v in s { unsafe { p.write(v.clone()); p = p.add(1); } }
        self.len = self.len.wrapping_add(s.len());
    }
    pub fn extend_from_within(&mut self, r: impl RangeBounds<usize>) where T: Clone { let r = slice::range(r, self.len); self.reserve(r.len()); for i in r { let v = self[i].clone(); self.push(v); } }
    /// There has to be room for them.
    #[inline]
    fn add_same(&mut self, v: T, n: usize) where T: Clone {
        if unsafe { crate::intrinsics::is_plain::<T>() } {
            unsafe { mem::fill_same(self.p.as_ptr().add(self.len), &v, n); }
            self.len += n;
        } else if n > 0 {
            for _ in 1..n { self.push(v.clone()); }
            self.push(v);
        }
    }
    pub fn resize(&mut self, n: usize, v: T) where T: Clone { if n <= self.len { return self.truncate(n) } let more = n - self.len; self.reserve(more); self.add_same(v, more); }
    pub fn resize_with(&mut self, n: usize, mut f: impl FnMut() -> T) { if n <= self.len { return self.truncate(n) } self.reserve(n - self.len); while self.len < n { self.push(f()); } }
    pub fn retain(&mut self, mut f: impl FnMut(&T) -> bool) { self.retain_mut(|v| f(v)) }
    pub fn retain_mut(&mut self, mut f: impl FnMut(&mut T) -> bool) {
        let n = self.len;
        let p = self.p.as_ptr();
        self.len = 0;
        let mut kept = 0;
        for i in 0..n { unsafe { let v = p.add(i); if f(&mut *v) { if kept != i { ptr::copy_nonoverlapping(v as *const T, p.add(kept), 1); } kept += 1; } else { v.drop_in_place(); } } }
        self.len = kept;
    }
    pub fn dedup(&mut self) where T: PartialEq { self.dedup_by(|a, b| a == b) }
    pub fn dedup_by_key<K: PartialEq>(&mut self, mut f: impl FnMut(&mut T) -> K) { self.dedup_by(|a, b| f(a) == f(b)) }
    pub fn dedup_by(&mut self, mut same: impl FnMut(&mut T, &mut T) -> bool) {
        if self.len < 2 { return }
        let n = self.len;
        let p = self.p.as_ptr();
        self.len = 0;
        let mut kept = 1;
        for i in 1..n { unsafe { let v = p.add(i); if same(&mut *v, &mut *p.add(kept - 1)) { v.drop_in_place(); } else { if kept != i { ptr::copy_nonoverlapping(v as *const T, p.add(kept), 1); } kept += 1; } } }
        self.len = kept;
    }
    pub fn drain(&mut self, r: impl RangeBounds<usize>) -> Drain<T> {
        let r = slice::range(r, self.len);
        let after = self.len - r.end;
        // If the drain is forgotten, what it took is lost but never seen twice.
        self.len = r.start;
        Drain { at: r.start, end: r.end, stop: r.end, from: r.start, after, v: self }
    }
    pub fn splice<I: IntoIterator<Item = T>>(&mut self, r: impl RangeBounds<usize>, with: I) -> IntoIter<T> {
        let r = slice::range(r, self.len);
        let mut rest = self.split_off(r.end);
        let out = self.split_off(r.start);
        self.extend(with);
        self.append(&mut rest);
        out.into_iter()
    }
    pub fn extract_if<F: FnMut(&mut T) -> bool>(&mut self, r: impl RangeBounds<usize>, mut f: F) -> IntoIter<T> {
        let r = slice::range(r, self.len);
        let mut rest = self.split_off(r.end);
        let some = self.split_off(r.start);
        let mut out = Vec::new();
        for mut v in some { if f(&mut v) { out.push(v) } else { self.push(v) } }
        self.append(&mut rest);
        out.into_iter()
    }
    pub fn into_boxed_slice(mut self) -> Box<[T]> { self.shrink_to_fit(); let me = mem::ManuallyDrop::new(self); unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(me.p.as_ptr(), me.len)) } }
    pub fn leak(self) -> &static mut [T] { let me = mem::ManuallyDrop::new(self); unsafe { slice::from_raw_parts_mut(me.p.as_ptr(), me.len) } }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TryReserveError;
impl fmt::Display for TryReserveError { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("memory allocation failed") } }
#[may_dangle]
unsafe impl<T> Drop for Vec<T> {
    #[inline]
    fn drop(&mut self) {
        if mem::needs_drop::<T>() { let p = self.p.as_ptr(); let mut i = 0; while i < self.len { unsafe { p.add(i).drop_in_place(); } i += 1; } }
        if mem::size_of::<T>() != 0 && self.cap != 0 { unsafe { alloc::dealloc(self.p.as_ptr() as *mut u8, Layout::from_size_align_unchecked(self.cap.wrapping_mul(mem::size_of::<T>()), mem::align_of::<T>())) } }
    }
}
pub fn from_elem<T: Clone>(v: T, n: usize) -> Vec<T> {
    // Memory that is new from the system is empty already.
    if unsafe { crate::intrinsics::is_plain::<T>() } && mem::size_of::<T>() > 0 && n >= 65536 / mem::size_of::<T>() && mem::size_of::<T>() <= 32 && unsafe { mem::is_zero(&v) } {
        if let Ok(l) = Layout::array::<T>(n) {
            unsafe { let p = alloc::alloc_zeroed(l); if p.is_null() { alloc::handle_alloc_error(l) } return Vec::from_raw_parts(p as *mut T, n, n); }
        }
    }
    let mut out = Vec::with_capacity(n); out.add_same(v, n); out }
#[inline]
pub fn from_array<T, const N: usize>(v: [T; N]) -> Vec<T> { let v = mem::ManuallyDrop::new(v); let mut out = Vec::with_capacity(N); unsafe { ptr::copy_nonoverlapping(&*v as *const [T; N] as *const T, out.p.as_ptr(), N); } out.len = N; out }
impl<T> Deref for Vec<T> { type Target = [T]; #[inline] fn deref(&self) -> &[T] { self.as_slice() } }
impl<T> DerefMut for Vec<T> { #[inline] fn deref_mut(&mut self) -> &mut [T] { self.as_mut_slice() } }
impl<T, I: SliceIndex<[T]>> Index<I> for Vec<T> { type Output = I::Output; #[inline] fn index(&self, i: I) -> &I::Output { i.index(self.as_slice()) } }
impl<T, I: SliceIndex<[T]>> IndexMut<I> for Vec<T> { #[inline] fn index_mut(&mut self, i: I) -> &mut I::Output { i.index_mut(self.as_mut_slice()) } }
impl<T: Clone> Clone for Vec<T> { fn clone(&self) -> Self { let mut v = Vec::with_capacity(self.len); v.extend_from_slice(self); v } }
impl<T> Default for Vec<T> { #[inline] fn default() -> Self { Vec::new() } }
impl<T: fmt::Debug> fmt::Debug for Vec<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { self.as_slice().fmt(f) } }
impl<A: PartialEq<B>, B> PartialEq<Vec<B>> for Vec<A> { #[inline] fn eq(&self, o: &Vec<B>) -> bool { self[..] == o[..] } }
impl<A: PartialEq<B>, B> PartialEq<[B]> for Vec<A> { fn eq(&self, o: &[B]) -> bool { self[..] == *o } }
impl<A: PartialEq<B>, B> PartialEq<&[B]> for Vec<A> { fn eq(&self, o: &&[B]) -> bool { self[..] == **o } }
impl<A: PartialEq<B>, B, const N: usize> PartialEq<[B; N]> for Vec<A> { fn eq(&self, o: &[B; N]) -> bool { self[..] == o[..] } }
impl<A: PartialEq<B>, B, const N: usize> PartialEq<&[B; N]> for Vec<A> { fn eq(&self, o: &&[B; N]) -> bool { self[..] == o[..] } }
impl<A: PartialEq<B>, B> PartialEq<Vec<B>> for [A] { fn eq(&self, o: &Vec<B>) -> bool { *self == o[..] } }
impl<A: PartialEq<B>, B> PartialEq<Vec<B>> for &[A] { fn eq(&self, o: &Vec<B>) -> bool { **self == o[..] } }
impl<A: PartialEq<B>, B, const N: usize> PartialEq<Vec<B>> for [A; N] { fn eq(&self, o: &Vec<B>) -> bool { self[..] == o[..] } }
impl<T: Eq> Eq for Vec<T> {}
impl<T: PartialOrd> PartialOrd for Vec<T> { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { self[..].partial_cmp(&o[..]) } }
impl<T: Ord> Ord for Vec<T> { fn cmp(&self, o: &Self) -> Ordering { self[..].cmp(&o[..]) } }
impl<T: Hash> Hash for Vec<T> { fn hash<H: Hasher>(&self, h: &mut H) { self[..].hash(h) } }
impl<T> AsRef<[T]> for Vec<T> { fn as_ref(&self) -> &[T] { self } }
impl<T> AsRef<Vec<T>> for Vec<T> { fn as_ref(&self) -> &Vec<T> { self } }
impl<T> AsMut<[T]> for Vec<T> { fn as_mut(&mut self) -> &mut [T] { self } }
impl<T: Clone> From<&[T]> for Vec<T> { fn from(s: &[T]) -> Self { s.to_vec() } }
impl<T: Clone, const N: usize> From<&[T; N]> for Vec<T> { fn from(s: &[T; N]) -> Self { s.to_vec() } }
impl<T, const N: usize> From<[T; N]> for Vec<T> { fn from(v: [T; N]) -> Self { from_array(v) } }
impl From<&str> for Vec<u8> { fn from(s: &str) -> Self { s.as_bytes().to_vec() } }
impl From<String> for Vec<u8> { fn from(s: String) -> Self { s.into_bytes() } }
impl<T> From<Box<[T]>> for Vec<T> { fn from(b: Box<[T]>) -> Self { b.into_vec() } }
impl<T: Clone> From<Cow<[T]>> for Vec<T> { fn from(c: Cow<[T]>) -> Self { c.into_owned() } }
impl<T> From<crate::collections::VecDeque<T>> for Vec<T> { fn from(d: crate::collections::VecDeque<T>) -> Self { d.into_iter().collect() } }
impl<T> Extend<T> for Vec<T> { fn extend<I: IntoIterator<Item = T>>(&mut self, i: I) { 
    let mut i = i.into_iter();
    self.reserve(i.size_hint().0);
    // Counted here, so that it doesn't go through memory each time.
    let (mut p, mut n, mut cap) = (self.p.as_ptr(), self.len, self.cap);
    while let Some(v) = i.next() {
        if n == cap { self.len = n; self.grow(1); p = self.p.as_ptr(); cap = self.cap; }
        unsafe { p.add(n).write(v); n = crate::intrinsics::add_wrap(n, 1); }
    }
    self.len = n;
} #[inline] fn extend_one(&mut self, v: T) { self.push(v) } }
impl<T: Copy> Extend<&T> for Vec<T> { fn extend<I: IntoIterator<Item = &T>>(&mut self, i: I) { for v in i { self.push(*v); } } }
impl<T> FromIterator<T> for Vec<T> { fn from_iter<I: IntoIterator<Item = T>>(i: I) -> Self { let mut v = Vec::new(); v.extend(i); v } }
impl fmt::Write for Vec<u8> { fn write_str(&mut self, s: &str) -> fmt::Result { self.extend_from_slice(s.as_bytes()); Ok(()) } }

pub struct IntoIter<T> { v: Vec<T>, at: usize }
impl<T> IntoIter<T> { pub fn as_slice(&self) -> &[T] { unsafe { slice::from_raw_parts(self.v.as_ptr().add(self.at), self.v.len - self.at) } } }
impl<T> Iterator for IntoIter<T> {
    type Item = T;
    // `at` never passes `len`, and what's before `at` was given away.
    #[inline] fn next(&mut self) -> Option<T> { let i = self.at; if i == self.v.len { return None } unsafe { self.at = crate::intrinsics::add_wrap(i, 1); Some(self.v.p.as_ptr().add(i).read()) } }
    #[inline] fn size_hint(&self) -> (usize, Option<usize>) { let n = self.v.len - self.at; (n, Some(n)) }
    #[inline] fn nth(&mut self, n: usize) -> Option<T> { if !mem::needs_drop::<T>() { self.at += n.min(self.v.len - self.at); } else { for _ in 0..n { self.next()?; } } self.next() }
}
impl<T> DoubleEndedIterator for IntoIter<T> { #[inline] fn next_back(&mut self) -> Option<T> { if self.at == self.v.len { return None } self.v.pop() } }
impl<T> ExactSizeIterator for IntoIter<T> {}
#[may_dangle]
unsafe impl<T> Drop for IntoIter<T> { #[inline] fn drop(&mut self) { if mem::needs_drop::<T>() { while self.at < self.v.len { let p = unsafe { self.v.p.as_ptr().add(self.at) }; self.at += 1; unsafe { p.drop_in_place() } } } self.v.len = 0; } }
impl<T: Clone> Clone for IntoIter<T> { fn clone(&self) -> Self { self.as_slice().to_vec().into_iter() } }
impl<T: fmt::Debug> fmt::Debug for IntoIter<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.debug_tuple("IntoIter").field(&self.as_slice()).finish() } }
impl<T> IntoIterator for Vec<T> { type Item = T; type IntoIter = IntoIter<T>; #[inline] fn into_iter(self) -> IntoIter<T> { IntoIter { v: self, at: 0 } } }
impl<T> IntoIterator for &Vec<T> { type Item = &T; type IntoIter = slice::Iter<T>; #[inline] fn into_iter(self) -> slice::Iter<T> { self.iter() } }
impl<T> IntoIterator for &mut Vec<T> { type Item = &mut T; type IntoIter = slice::IterMut<T>; #[inline] fn into_iter(self) -> slice::IterMut<T> { self.iter_mut() } }
impl<T> IntoIterator for Box<[T]> { type Item = T; type IntoIter = IntoIter<T>; #[inline] fn into_iter(self) -> IntoIter<T> { self.into_vec().into_iter() } }

pub struct Drain<T> { v: &mut Vec<T>, at: usize, end: usize, stop: usize, from: usize, after: usize }
impl<T> Iterator for Drain<T> { type Item = T; #[inline] fn next(&mut self) -> Option<T> { if self.at == self.end { return None } self.at += 1; Some(unsafe { self.v.p.as_ptr().add(self.at - 1).read() }) } fn size_hint(&self) -> (usize, Option<usize>) { (self.end - self.at, Some(self.end - self.at)) } }
impl<T> DoubleEndedIterator for Drain<T> { #[inline] fn next_back(&mut self) -> Option<T> { if self.at == self.end { return None } self.end -= 1; Some(unsafe { self.v.p.as_ptr().add(self.end).read() }) } }
impl<T> ExactSizeIterator for Drain<T> {}
impl<T> Drop for Drain<T> {
    fn drop(&mut self) {
        let (end, p) = (self.end, self.v.p.as_ptr());
        // The end moves when values are taken from the back, but what comes after starts where it always did.
        while self.at < end { let i = self.at; self.at += 1; unsafe { p.add(i).drop_in_place() } }
        unsafe { ptr::copy(p.add(self.stop) as *const T, p.add(self.from), self.after); }
        self.v.len = self.from + self.after;
    }
}
