use crate::{borrow::Borrow, intrinsics as i, marker::PhantomData, cmp::Ordering::{self, Less, Greater, Equal}, fmt, hash::Hash, ops::*, mem};
#[inline]
pub const unsafe fn from_raw_parts<T>(p: *const T, n: usize) -> &static [T] { &*i::slice_parts(p, n) }
#[inline]
pub const unsafe fn from_raw_parts_mut<T>(p: *mut T, n: usize) -> &static mut [T] { &mut *(i::slice_parts(p, n) as *mut [T]) }
#[inline]
pub fn from_ref<T>(v: &T) -> &[T] { unsafe { from_raw_parts(v, 1) } }
#[inline]
pub fn from_mut<T>(v: &mut T) -> &mut [T] { unsafe { from_raw_parts_mut(v, 1) } }

#[cold]
fn past_end(i: usize, n: usize) -> ! { panic!("range end index {i} out of range for slice of length {n}") }
#[cold]
fn backwards(a: usize, b: usize) -> ! { panic!("slice index starts at {a} but ends at {b}") }

/// What can pick something out of a slice: a number or a range.
pub trait SliceIndex<S: ?Sized> { type Output: ?Sized; fn get(self, s: &S) -> Option<&Self::Output>; fn get_mut(self, s: &mut S) -> Option<&mut Self::Output>; fn index(self, s: &S) -> &Self::Output; fn index_mut(self, s: &mut S) -> &mut Self::Output; }
impl<T> SliceIndex<[T]> for usize {
    type Output = T;
    #[inline] fn get(self, s: &[T]) -> Option<&T> { if self < s.len() { Some(unsafe { &*s.as_ptr().add(self) }) } else { None } }
    #[inline] fn get_mut(self, s: &mut [T]) -> Option<&mut T> { if self < s.len() { Some(unsafe { &mut *s.as_mut_ptr().add(self) }) } else { None } }
    #[inline] fn index(self, s: &[T]) -> &T { &s[self] }
    #[inline] fn index_mut(self, s: &mut [T]) -> &mut T { &mut s[self] }
}
impl<T> SliceIndex<[T]> for Range<usize> {
    type Output = [T];
    #[inline] fn get(self, s: &[T]) -> Option<&[T]> { if self.start <= self.end && self.end <= s.len() { Some(unsafe { from_raw_parts(s.as_ptr().add(self.start), i::sub_wrap(self.end, self.start)) }) } else { None } }
    #[inline] fn get_mut(self, s: &mut [T]) -> Option<&mut [T]> { if self.start <= self.end && self.end <= s.len() { Some(unsafe { from_raw_parts_mut(s.as_mut_ptr().add(self.start), i::sub_wrap(self.end, self.start)) }) } else { None } }
    #[inline] fn index(self, s: &[T]) -> &[T] {
        if self.start > self.end { backwards(self.start, self.end) }
        if self.end > s.len() { past_end(self.end, s.len()) }
        unsafe { from_raw_parts(s.as_ptr().add(self.start), i::sub_wrap(self.end, self.start)) }
    }
    #[inline] fn index_mut(self, s: &mut [T]) -> &mut [T] {
        if self.start > self.end { backwards(self.start, self.end) }
        if self.end > s.len() { past_end(self.end, s.len()) }
        unsafe { from_raw_parts_mut(s.as_mut_ptr().add(self.start), i::sub_wrap(self.end, self.start)) }
    }
}
macro_rules! as_range {
    ($s:ty, $out:ty, $($t:ty: $me:ident $s2:ident => $r:expr, $ok:expr, $why:expr;)*) => { $(
        impl<T> SliceIndex<$s> for $t {
            type Output = $out;
            #[inline] fn get($me, $s2: &$s) -> Option<&$out> { if $ok { ($r).get($s2) } else { None } }
            #[inline] fn get_mut($me, $s2: &mut $s) -> Option<&mut $out> { if $ok { ($r).get_mut($s2) } else { None } }
            #[inline] fn index($me, $s2: &$s) -> &$out { if !$ok { $why } ($r).index($s2) }
            #[inline] fn index_mut($me, $s2: &mut $s) -> &mut $out { if !$ok { $why } ($r).index_mut($s2) }
        }
    )* };
}
as_range! { [T], [T],
    RangeTo<usize>: self s => 0..self.end, true, ();
    RangeFrom<usize>: self s => self.start..s.len(), self.start <= s.len(), backwards(self.start, s.len());
    RangeFull: self s => 0..s.len(), true, ();
    RangeInclusive<usize>: self s => self.start..self.end + !self.done as usize, self.end != usize::MAX, past_end(self.end, s.len());
    RangeToInclusive<usize>: self s => 0..self.end + 1, self.end != usize::MAX, past_end(self.end, s.len());
}
impl<T, I: SliceIndex<[T]>> Index<I> for [T] { type Output = I::Output; #[inline] fn index(&self, i: I) -> &I::Output { i.index(self) } }
impl<T, I: SliceIndex<[T]>> IndexMut<I> for [T] { #[inline] fn index_mut(&mut self, i: I) -> &mut I::Output { i.index_mut(self) } }

fn limits(r: impl RangeBounds<usize>, n: usize) -> Range<usize> {
    let a = match r.start_bound() { Bound::Included(a) => *a, Bound::Excluded(a) => *a + 1, Bound::Unbounded => 0 };
    let b = match r.end_bound() { Bound::Included(b) => *b + 1, Bound::Excluded(b) => *b, Bound::Unbounded => n };
    if a > b { backwards(a, b) }
    if b > n { past_end(b, n) }
    a..b
}
pub(crate) fn range(r: impl RangeBounds<usize>, n: usize) -> Range<usize> { limits(r, n) }

impl<T> [T] {
    #[inline] pub const fn len(&self) -> usize { unsafe { i::slice_len(self) } }
    #[inline] pub const fn is_empty(&self) -> bool { self.len() == 0 }
    #[inline] pub const fn as_ptr(&self) -> *const T { self as *const [T] as *const T }
    #[inline] pub fn as_mut_ptr(&mut self) -> *mut T { self as *mut [T] as *mut T }
    #[inline] pub fn as_ptr_range(&self) -> Range<*const T> { let p = self.as_ptr(); p..unsafe { p.add(self.len()) } }
    #[inline] pub fn get<I: SliceIndex<[T]>>(&self, i: I) -> Option<&I::Output> { i.get(self) }
    #[inline] pub fn get_mut<I: SliceIndex<[T]>>(&mut self, i: I) -> Option<&mut I::Output> { i.get_mut(self) }
    #[inline] pub unsafe fn get_unchecked(&self, i: usize) -> &T { &*self.as_ptr().add(i) }
    #[inline] pub unsafe fn get_unchecked_mut(&mut self, i: usize) -> &mut T { &mut *self.as_mut_ptr().add(i) }
    #[inline] pub const fn first(&self) -> Option<&T> { if self.len() == 0 { None } else { Some(&self[0]) } }
    #[inline] pub fn first_mut(&mut self) -> Option<&mut T> { self.get_mut(0) }
    #[inline] pub const fn last(&self) -> Option<&T> { if self.len() == 0 { None } else { Some(&self[self.len() - 1]) } }
    #[inline] pub fn last_mut(&mut self) -> Option<&mut T> { let n = self.len(); if n == 0 { None } else { Some(&mut self[n - 1]) } }
    #[inline] pub fn split_first(&self) -> Option<(&T, &[T])> { if self.is_empty() { None } else { Some((&self[0], &self[1..])) } }
    #[inline] pub fn split_last(&self) -> Option<(&T, &[T])> { let n = self.len(); if n == 0 { None } else { Some((&self[n - 1], &self[..n - 1])) } }
    #[inline] pub fn split_first_mut(&mut self) -> Option<(&mut T, &mut [T])> { if self.is_empty() { None } else { let (a, b) = self.split_at_mut(1); Some((&mut a[0], b)) } }
    #[inline] pub fn split_last_mut(&mut self) -> Option<(&mut T, &mut [T])> { let n = self.len(); if n == 0 { None } else { let (a, b) = self.split_at_mut(n - 1); Some((&mut b[0], a)) } }
    pub fn first_chunk<const N: usize>(&self) -> Option<&[T; N]> { if self.len() < N { None } else { Some(unsafe { &*(self.as_ptr() as *const [T; N]) }) } }
    pub fn last_chunk<const N: usize>(&self) -> Option<&[T; N]> { if self.len() < N { None } else { Some(unsafe { &*(self.as_ptr().add(self.len() - N) as *const [T; N]) }) } }
    pub fn split_first_chunk<const N: usize>(&self) -> Option<(&[T; N], &[T])> { Some((self.first_chunk::<N>()?, &self[N..])) }
    #[inline] pub fn iter(&self) -> Iter<T> { Iter { p: self.as_ptr(), n: self.len(), of: PhantomData } }
    #[inline] pub fn iter_mut(&mut self) -> IterMut<T> { IterMut { p: self.as_mut_ptr(), n: self.len(), of: PhantomData } }
    #[inline] pub fn swap(&mut self, a: usize, b: usize) { let (x, y): (*mut T, *mut T) = (&mut self[a], &mut self[b]); unsafe { crate::ptr::swap(x, y) } }
    pub fn reverse(&mut self) { let n = self.len(); let mut i = 0; while i < n / 2 { self.swap(i, n - 1 - i); i += 1; } }
    #[inline] pub fn split_at(&self, m: usize) -> (&[T], &[T]) { (&self[..m], &self[m..]) }
    #[inline] pub fn split_at_checked(&self, m: usize) -> Option<(&[T], &[T])> { if m <= self.len() { Some(self.split_at(m)) } else { None } }
    #[inline] pub fn split_at_mut(&mut self, m: usize) -> (&mut [T], &mut [T]) { let n = self.len(); if m > n { past_end(m, n) } let p = self.as_mut_ptr(); unsafe { (from_raw_parts_mut(p, m), from_raw_parts_mut(p.add(m), n - m)) } }
    #[inline] pub fn windows(&self, n: usize) -> Windows<T> { assert!(n != 0); Windows { s: self, n } }
    #[inline] pub fn chunks(&self, n: usize) -> Chunks<T> { assert!(n != 0); Chunks { s: self, n } }
    #[inline] pub fn chunks_mut(&mut self, n: usize) -> ChunksMut<T> { assert!(n != 0); ChunksMut { p: self.as_mut_ptr(), left: self.len(), n, of: PhantomData } }
    #[inline] pub fn chunks_exact(&self, n: usize) -> ChunksExact<T> { assert!(n != 0); let whole = self.len() - self.len() % n; ChunksExact { s: &self[..whole], rest: &self[whole..], n } }
    #[inline] pub fn chunks_exact_mut(&mut self, n: usize) -> ChunksMut<T> { assert!(n != 0); let whole = self.len() - self.len() % n; self[..whole].chunks_mut(n) }
    #[inline] pub fn as_chunks<const N: usize>(&self) -> (&[[T; N]], &[T]) { let n = self.len() / N; (unsafe { from_raw_parts(self.as_ptr() as *const [T; N], n) }, &self[n * N..]) }
    #[inline] pub fn as_chunks_mut<const N: usize>(&mut self) -> (&mut [[T; N]], &mut [T]) { let n = self.len() / N; let p = self.as_mut_ptr() as *mut [T; N]; (unsafe { from_raw_parts_mut(p, n) }, &mut self[n * N..]) }
    #[inline] pub fn array_windows<const N: usize>(&self) -> ArrayWindows<T, N> { ArrayWindows { s: self } }
    pub fn rchunks(&self, n: usize) -> RChunks<T> { assert!(n != 0); RChunks { s: self, n } }
    pub fn rchunks_exact(&self, n: usize) -> RChunks<T> { assert!(n != 0); self[self.len() % n..].rchunks(n) }
    pub fn rchunks_mut(&mut self, n: usize) -> RChunksMut<T> { assert!(n != 0); RChunksMut { s: self, n } }
    pub fn rchunks_exact_mut(&mut self, n: usize) -> RChunksMut<T> { assert!(n != 0); let rest = self.len() % n; self[rest..].rchunks_mut(n) }
    pub fn chunk_by<F: FnMut(&T, &T) -> bool>(&self, f: F) -> ChunkBy<T, F> { ChunkBy { s: self, f } }
    pub fn split<F: FnMut(&T) -> bool>(&self, f: F) -> Split<T, F> { Split { s: Some(self), f } }
    pub fn split_inclusive<F: FnMut(&T) -> bool>(&self, f: F) -> SplitInclusive<T, F> { SplitInclusive { s: self, f } }
    pub fn splitn<F: FnMut(&T) -> bool>(&self, n: usize, f: F) -> SplitN<T, F> { SplitN { of: self.split(f), n } }
    #[inline] pub fn contains(&self, v: &T) -> bool where T: PartialEq { self.iter().any(|x| x == v) }
    #[inline] pub fn starts_with(&self, o: &[T]) -> bool where T: PartialEq { self.len() >= o.len() && self[..o.len()] == *o }
    #[inline] pub fn ends_with(&self, o: &[T]) -> bool where T: PartialEq { self.len() >= o.len() && self[self.len() - o.len()..] == *o }
    pub fn strip_prefix(&self, o: &[T]) -> Option<&[T]> where T: PartialEq { if self.starts_with(o) { Some(&self[o.len()..]) } else { None } }
    pub fn strip_suffix(&self, o: &[T]) -> Option<&[T]> where T: PartialEq { if self.ends_with(o) { Some(&self[..self.len() - o.len()]) } else { None } }
    #[inline]
    pub fn binary_search_by<F: FnMut(&T) -> Ordering>(&self, mut f: F) -> Result<usize, usize> {
        let mut n = self.len();
        if n == 0 { return Err(0) }
        let mut at = 0usize;
        // Which half it is can't be guessed, so nothing jumps here.
        while n > 1 {
            let half = n / 2;
            let m = at.wrapping_add(half);
            // SAFETY: `at + n` is never more than there are.
            at = if f(unsafe { self.get_unchecked(m) }) == Greater { at } else { m };
            n = n.wrapping_sub(half);
        }
        match f(unsafe { self.get_unchecked(at) }) { Equal => Ok(at), Less => Err(at.wrapping_add(1)), Greater => Err(at) }
    }
    #[inline] pub fn binary_search(&self, v: &T) -> Result<usize, usize> where T: Ord { self.binary_search_by(|x| x.cmp(v)) }
    #[inline] pub fn binary_search_by_key<B: Ord, F: FnMut(&T) -> B>(&self, k: &B, mut f: F) -> Result<usize, usize> { self.binary_search_by(|x| f(x).cmp(k)) }
    #[inline] pub fn partition_point<F: FnMut(&T) -> bool>(&self, mut f: F) -> usize { self.binary_search_by(|x| if f(x) { Less } else { Greater }).unwrap_or_else(|i| i) }
    pub fn fill(&mut self, v: T) where T: Clone {
        if unsafe { i::is_plain::<T>() } { unsafe { mem::fill_same(self.as_mut_ptr(), &v, self.len()); } } else { for x in self { *x = v.clone(); } }
    }
    pub fn fill_with(&mut self, mut f: impl FnMut() -> T) { for x in self { *x = f(); } }
    #[inline] pub fn copy_from_slice(&mut self, o: &[T]) where T: Copy { if self.len() != o.len() { panic!("copy_from_slice: source slice length ({}) does not match destination slice length ({})", o.len(), self.len()) } unsafe { i::copy_apart(o.as_ptr(), self.as_mut_ptr(), o.len()) } }
    pub fn clone_from_slice(&mut self, o: &[T]) where T: Clone { assert!(self.len() == o.len()); for (a, b) in self.iter_mut().zip(o) { *a = b.clone(); } }
    pub fn swap_with_slice(&mut self, o: &mut [T]) { assert!(self.len() == o.len()); for (a, b) in self.iter_mut().zip(o) { mem::swap(a, b); } }
    pub fn copy_within(&mut self, r: impl RangeBounds<usize>, to: usize) where T: Copy { let r = limits(r, self.len()); let n = r.end - r.start; assert!(to <= self.len() - n, "dest is out of bounds"); let p = self.as_mut_ptr(); unsafe { i::copy(p.add(r.start) as *const T, p.add(to), n) } }
    pub fn rotate_left(&mut self, k: usize) { assert!(k <= self.len()); self[..k].reverse(); self[k..].reverse(); self.reverse(); }
    pub fn rotate_right(&mut self, k: usize) { let n = self.len(); assert!(k <= n); self.rotate_left(n - k); }
    pub fn to_vec(&self) -> Vec<T> where T: Clone { let mut v = Vec::with_capacity(self.len()); v.extend_from_slice(self); v }
    pub fn into_vec(self: Box<[T]>) -> Vec<T> { let n = self.len(); let p = Box::into_raw(self) as *mut T; unsafe { Vec::from_raw_parts(p, n, n) } }
    pub fn repeat(&self, n: usize) -> Vec<T> where T: Copy {
        let all = self.len() * n;
        let mut v = Vec::with_capacity(all);
        if all == 0 { return v }
        v.extend_from_slice(self);
        // Twice as much each time.
        // SAFETY: there is room for all, and what is copied was written before.
        while v.len() < all { let had = v.len(); let more = had.min(all - had); unsafe { crate::ptr::copy_nonoverlapping(v.as_ptr(), v.as_mut_ptr().add(had), more); v.set_len(had + more); } }
        v
    }
    pub fn concat<Item: ?Sized>(&self) -> <[T] as Concat<Item>>::Output where [T]: Concat<Item> { Concat::concat(self) }
    pub fn join<S>(&self, by: S) -> <[T] as Join<S>>::Output where [T]: Join<S> { Join::join(self, by) }
    pub fn is_sorted(&self) -> bool where T: PartialOrd { self.windows(2).all(|w| w[0] <= w[1]) }
    pub fn is_sorted_by(&self, mut f: impl FnMut(&T, &T) -> bool) -> bool { self.windows(2).all(|w| f(&w[0], &w[1])) }
    pub fn is_sorted_by_key<K: PartialOrd>(&self, mut f: impl FnMut(&T) -> K) -> bool { self.windows(2).all(|w| f(&w[0]) <= f(&w[1])) }
    pub fn sort(&mut self) where T: Ord { sort(self, &mut |a, b| a < b) }
    pub fn sort_by<F: FnMut(&T, &T) -> Ordering>(&mut self, mut f: F) { sort(self, &mut |a, b| f(a, b) == Less) }
    pub fn sort_by_key<K: Ord, F: FnMut(&T) -> K>(&mut self, mut f: F) { sort(self, &mut |a, b| f(a) < f(b)) }
    pub fn sort_by_cached_key<K: Ord, F: FnMut(&T) -> K>(&mut self, mut f: F) { sort(self, &mut |a, b| f(a) < f(b)) }
    pub fn sort_unstable(&mut self) where T: Ord { sort(self, &mut |a, b| a < b) }
    pub fn sort_unstable_by<F: FnMut(&T, &T) -> Ordering>(&mut self, mut f: F) { sort(self, &mut |a, b| f(a, b) == Less) }
    pub fn sort_unstable_by_key<K: Ord, F: FnMut(&T) -> K>(&mut self, mut f: F) { sort(self, &mut |a, b| f(a) < f(b)) }
    pub fn select_nth_unstable(&mut self, n: usize) -> (&mut [T], &mut T, &mut [T]) where T: Ord { self.sort(); let (a, b) = self.split_at_mut(n); let (m, b) = b.split_first_mut().unwrap(); (a, m, b) }
}
impl [u8] {
    pub fn is_ascii(&self) -> bool { crate::str::plain(self) == self.len() }
    pub fn eq_ignore_ascii_case(&self, o: &[u8]) -> bool { self.len() == o.len() && self.iter().zip(o).all(|(a, b)| a.eq_ignore_ascii_case(b)) }
    pub fn to_ascii_lowercase(&self) -> Vec<u8> { let mut v = self.to_vec(); v.make_ascii_lowercase(); v }
    pub fn to_ascii_uppercase(&self) -> Vec<u8> { let mut v = self.to_vec(); v.make_ascii_uppercase(); v }
    pub fn make_ascii_lowercase(&mut self) { crate::str::turn_case(self, b'A') }
    pub fn make_ascii_uppercase(&mut self) { crate::str::turn_case(self, b'a') }
    pub fn trim_ascii_start(&self) -> &[u8] { let mut s = self; while let Some((b, r)) = s.split_first() { if !b.is_ascii_whitespace() { break } s = r; } s }
    pub fn trim_ascii_end(&self) -> &[u8] { let mut s = self; while let Some((b, r)) = s.split_last() { if !b.is_ascii_whitespace() { break } s = r; } s }
    pub fn trim_ascii(&self) -> &[u8] { self.trim_ascii_start().trim_ascii_end() }
}

/// Each one goes down to its place. What moves is held in a hole: if `less` panics, nothing runs after it.
unsafe fn insert<T, F: FnMut(&T, &T) -> bool>(p: *mut T, n: usize, from: usize, less: &mut F) {
    let mut i = from;
    while i < n {
        if less(&*p.add(i), &*p.add(i - 1)) {
            let v = mem::ManuallyDrop::new(p.add(i).read());
            let mut j = i;
            while j > 0 && less(&*v, &*p.add(j - 1)) { i::copy_apart(p.add(j - 1) as *const T, p.add(j), 1); j -= 1; }
            i::copy_apart(&*v as *const T, p.add(j), 1);
        }
        i += 1;
    }
}
/// Four of them, sorted from one place to another without a jump.
#[inline]
unsafe fn four<T, F: FnMut(&T, &T) -> bool>(p: *const T, q: *mut T, less: &mut F) {
    let x = less(&*p.add(1), &*p) as usize;
    let y = less(&*p.add(3), &*p.add(2)) as usize;
    let (a, b, c, d) = (p.add(x), p.add(x ^ 1), p.add(2 + y), p.add(2 + (y ^ 1)));
    let (x, y) = (less(&*c, &*a), less(&*d, &*b));
    let (least, most) = (if x { c } else { a }, if y { b } else { d });
    let (l, r) = (if x { a } else if y { c } else { b }, if y { d } else if x { b } else { c });
    let z = less(&*r, &*l);
    let (l, r) = (if z { r } else { l }, if z { l } else { r });
    i::copy_apart(least, q, 1);
    i::copy_apart(l, q.add(1), 1);
    i::copy_apart(r, q.add(2), 1);
    i::copy_apart(most, q.add(3), 1);
}
/// Puts two sorted runs that follow each other together somewhere else.
#[inline]
unsafe fn merge<T, F: FnMut(&T, &T) -> bool>(p: *const T, w: usize, n: usize, q: *mut T, less: &mut F) {
    let (mut l, mut r) = (p, p.add(w));
    let (m, e) = (r, p.add(n));
    if !less(&*r, &*r.sub(1)) { return i::copy_apart(p, q, n) }
    let mut k = q;
    if n == 2 * w {
        // From both ends at once, each half of the way. So it's known how long it takes, and neither can run out.
        let (mut a, mut b, mut z) = (m.sub(1), e.sub(1), q.add(n - 1));
        let mut i = 0;
        while i < w {
            let x = less(&*r, &*l);
            i::copy_apart(if x { r } else { l }, k, 1);
            r = r.add(x as usize);
            l = l.add(!x as usize);
            k = k.add(1);
            let y = less(&*b, &*a);
            i::copy_apart(if y { a } else { b }, z, 1);
            a = a.wrapping_sub(y as usize);
            b = b.wrapping_sub(!y as usize);
            z = z.wrapping_sub(1);
            i += 1;
        }
        // They meet, unless `less` doesn't know what it wants. Then nothing may be there twice.
        if l != a.wrapping_add(1) || r != b.wrapping_add(1) { i::copy_apart(p, q, n) }
        return;
    }
    while l < m && r < e {
        let x = less(&*r, &*l);
        i::copy_apart(if x { r } else { l }, k, 1);
        r = r.add(x as usize);
        l = l.add(!x as usize);
        k = k.add(1);
    }
    let left = i::sub_wrap(m as usize, l as usize) / mem::size_of::<T>();
    i::copy_apart(l, k, left);
    i::copy_apart(r, k.add(left), i::sub_wrap(e as usize, r as usize) / mem::size_of::<T>());
}
/// Puts what isn't sorted in order, and keeps things that are equal in the order that they had.
fn sort<T, F: FnMut(&T, &T) -> bool>(s: &mut [T], less: &mut F) {
    let n = s.len();
    if n < 2 || mem::size_of::<T>() == 0 { return }
    let p = s.as_mut_ptr();
    if n <= 20 { return unsafe { insert(p, n, 1, less) } }
    unsafe {
        // What is there already.
        let mut i = 1;
        while i < n && !less(&*p.add(i), &*p.add(i - 1)) { i += 1; }
        if i == n { return }
        if i == 1 {
            while i < n && less(&*p.add(i), &*p.add(i - 1)) { i += 1; }
            if i == n { return s.reverse() }
        }
        let mut buf: Vec<T> = Vec::with_capacity(n);
        quick(p, n, buf.as_mut_ptr(), less, 2 * n.ilog2());
    }
}
/// Those of which this is so first, both sides in the order that they had. Says how many they are.
#[inline]
unsafe fn part<T>(p: *mut T, n: usize, q: *mut T, mut first: impl FnMut(&T) -> bool) -> usize {
    // The others are written from the end down, so that there is no jump to guess.
    let (mut i, mut l) = (0, 0);
    let mut far = q.add(n - 1);
    let mut one = |i: usize, far: *mut T| {
        let x = p.add(i) as *const T;
        let yes = first(&*x);
        i::copy_apart(x, if yes { q } else { far }.add(l), 1);
        l = i::add_wrap(l, yes as usize);
    };
    while i < n & !3 {
        one(i, far); one(i + 1, far.wrapping_sub(1)); one(i + 2, far.wrapping_sub(2)); one(i + 3, far.wrapping_sub(3));
        far = far.wrapping_sub(4);
        i += 4;
    }
    while i < n { one(i, far); far = far.wrapping_sub(1); i += 1; }
    i::copy_apart(q as *const T, p, l);
    let (mut k, mut from) = (l, q.add(n - 1));
    while k + 4 <= n {
        from = from.wrapping_sub(4);
        let (a, b, c, d) = (from.wrapping_add(4) as *const T, from.wrapping_add(3) as *const T, from.wrapping_add(2) as *const T, from.wrapping_add(1) as *const T);
        i::copy_apart(a, p.add(k), 1); i::copy_apart(b, p.add(k + 1), 1); i::copy_apart(c, p.add(k + 2), 1); i::copy_apart(d, p.add(k + 3), 1);
        k += 4;
    }
    while k < n { i::copy_apart(from as *const T, p.add(k), 1); from = from.wrapping_sub(1); k += 1; }
    l
}
unsafe fn quick<T, F: FnMut(&T, &T) -> bool>(mut p: *mut T, mut n: usize, q: *mut T, less: &mut F, mut deep: u32) {
    while n > 32 && deep > 0 {
        deep -= 1;
        let mut mid = |a: usize, b: usize, c: usize| {
            let (x, y, z) = (&*p.add(a), &*p.add(b), &*p.add(c));
            let (s, t) = (less(x, y), less(x, z));
            if s != t { a } else if less(y, z) == s { b } else { c }
        };
        let e = n / 8;
        let m = if n < 128 { mid(e, 4 * e, 7 * e) } else {
            let (a, b, c) = (mid(0, e, 2 * e), mid(3 * e, 4 * e, 5 * e), mid(6 * e, 7 * e, n - 1));
            mid(a, b, c)
        };
        let v = mem::ManuallyDrop::new(p.add(m).read());
        let l = part(p, n, q, |x| less(x, &*v));
        if l == 0 {
            // Nothing is less, so what is the same is where it belongs.
            let l = part(p, n, q, |x| !less(&*v, x));
            p = p.add(l);
            n -= l;
        } else {
            quick(p.add(l), n - l, q, less, deep);
            n = l;
        }
    }
    if n <= 20 { if n > 1 { insert(p, n, 1, less); } } else { runs(p, n, q, less) }
}
/// Fours, and then ever longer runs, from one place to the other and back.
unsafe fn runs<T, F: FnMut(&T, &T) -> bool>(p: *mut T, n: usize, q: *mut T, less: &mut F) {
    let mut k = 0;
    while k + 4 <= n { four(p.add(k) as *const T, q.add(k), less); k += 4; }
    i::copy_apart(p.add(k) as *const T, q.add(k), n - k);
    if k < n { insert(q.add(k), n - k, 1, less); }
    let (mut a, mut b) = (q, p);
    let mut w = 4;
    while w < n {
        let mut k = 0;
        while k < n {
            let here = (n - k).min(2 * w);
            if here > w { merge(a.add(k) as *const T, w, here, b.add(k), less); } else { i::copy_apart(a.add(k) as *const T, b.add(k), here); }
            k += here;
        }
        (a, b) = (b, a);
        w *= 2;
    }
    if a != p { i::copy_apart(a as *const T, p, n); }
}

impl<A: PartialEq<B>, B> PartialEq<[B]> for [A] {
    #[inline]
    fn eq(&self, o: &[B]) -> bool {
        let n = self.len();
        if n != o.len() { return false }
        // Numbers can only be compared with their own kind.
        if unsafe { i::is_number::<A>() } { return unsafe { i::compare_bytes(self.as_ptr() as *const u8, o.as_ptr() as *const u8, n * mem::size_of::<A>()) } == 0 }
        let mut i = 0;
        while i < n { if !(self[i] == o[i]) { return false } i += 1; }
        true
    }
}
impl<T: Eq> Eq for [T] {}
impl<T: PartialOrd> PartialOrd for [T] { fn partial_cmp(&self, o: &[T]) -> Option<Ordering> { let n = self.len().min(o.len()); for i in 0..n { match self[i].partial_cmp(&o[i]) { Some(Equal) => {} r => return r } } Some(self.len().cmp(&o.len())) } }
impl<T: Ord> Ord for [T] { #[inline] fn cmp(&self, o: &[T]) -> Ordering { let n = self.len().min(o.len()); for i in 0..n { match self[i].cmp(&o[i]) { Equal => {} r => return r } } self.len().cmp(&o.len()) } }
impl<T: fmt::Debug> fmt::Debug for [T] { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.debug_list().entries(self).finish() } }

pub struct Iter<T> { p: *const T, n: usize, of: PhantomData<&T> }
pub struct IterMut<T> { p: *mut T, n: usize, of: PhantomData<&mut T> }
unsafe impl<T: Sync> Send for Iter<T> {}
unsafe impl<T: Sync> Sync for Iter<T> {}
unsafe impl<T: Send> Send for IterMut<T> {}
unsafe impl<T: Sync> Sync for IterMut<T> {}
impl<T> Clone for Iter<T> { #[inline] fn clone(&self) -> Self { Iter { p: self.p, n: self.n, of: PhantomData } } }
impl<T> Default for Iter<T> { fn default() -> Self { [].iter() } }
impl<'a, T> Iter<'a, T> { #[inline] pub fn as_slice(&self) -> &'a [T] { unsafe { from_raw_parts(self.p, self.n) } } }
macro_rules! iter {
    ($it:ident, $r:ty, $v:ident => $e:expr) => {
        impl<T> Iterator for $it<T> {
            type Item = $r;
            #[inline]
            fn next(&mut self) -> Option<$r> { if self.n == 0 { return None } let $v = self.p; unsafe { self.p = $v.add(1); self.n = i::sub_wrap(self.n, 1); Some($e) } }
            #[inline]
            fn size_hint(&self) -> (usize, Option<usize>) { (self.n, Some(self.n)) }
            #[inline]
            fn nth(&mut self, k: usize) -> Option<$r> { if k >= self.n { self.n = 0; return None } let $v = unsafe { self.p.add(k) }; unsafe { self.p = $v.add(1); self.n -= k + 1; Some($e) } }
            #[inline]
            fn count(self) -> usize { self.n }
        }
        impl<T> DoubleEndedIterator for $it<T> {
            #[inline]
            fn next_back(&mut self) -> Option<$r> { if self.n == 0 { return None } unsafe { self.n = i::sub_wrap(self.n, 1); let $v = self.p.add(self.n); Some($e) } }
            #[inline]
            fn nth_back(&mut self, k: usize) -> Option<$r> { if k >= self.n { self.n = 0; return None } self.n -= k + 1; unsafe { let $v = self.p.add(self.n); Some($e) } }
        }
        impl<T> ExactSizeIterator for $it<T> {}
    };
}
iter!(Iter, &T, v => &*v);
iter!(IterMut, &mut T, v => &mut *v);
impl<T> IntoIterator for &[T] { type Item = &T; type IntoIter = Iter<T>; #[inline] fn into_iter(self) -> Iter<T> { self.iter() } }
impl<T> IntoIterator for &mut [T] { type Item = &mut T; type IntoIter = IterMut<T>; #[inline] fn into_iter(self) -> IterMut<T> { self.iter_mut() } }

pub struct Windows<T> { s: &[T], n: usize }
impl<T> Clone for Windows<T> { fn clone(&self) -> Self { Windows { s: self.s, n: self.n } } }
impl<T> Iterator for Windows<T> { type Item = &[T]; #[inline] fn nth(&mut self, k: usize) -> Option<&[T]> { self.s = &self.s[k.min(self.s.len())..]; self.next() } #[inline] fn next(&mut self) -> Option<&[T]> { if self.s.len() < self.n { return None } let w = &self.s[..self.n]; self.s = &self.s[1..]; Some(w) } fn size_hint(&self) -> (usize, Option<usize>) { let n = (self.s.len() + 1).saturating_sub(self.n); (n, Some(n)) } }
impl<T> DoubleEndedIterator for Windows<T> { fn next_back(&mut self) -> Option<&[T]> { let n = self.s.len(); if n < self.n { return None } let w = &self.s[n - self.n..]; self.s = &self.s[..n - 1]; Some(w) } }
impl<T> ExactSizeIterator for Windows<T> {}
pub struct ArrayWindows<T, const N: usize> { s: &[T] }
impl<T, const N: usize> Iterator for ArrayWindows<T, N> { type Item = &[T; N]; #[inline] fn next(&mut self) -> Option<&[T; N]> { let w = self.s.first_chunk::<N>()?; self.s = &self.s[1..]; Some(w) } }
pub struct Chunks<T> { s: &[T], n: usize }
impl<T> Clone for Chunks<T> { fn clone(&self) -> Self { Chunks { s: self.s, n: self.n } } }
impl<T> Iterator for Chunks<T> { type Item = &[T]; #[inline] fn nth(&mut self, k: usize) -> Option<&[T]> { let n = k.saturating_mul(self.n).min(self.s.len()); self.s = &self.s[n..]; self.next() } #[inline] fn next(&mut self) -> Option<&[T]> { if self.s.is_empty() { return None } let (a, b) = self.s.split_at(self.n.min(self.s.len())); self.s = b; Some(a) } fn size_hint(&self) -> (usize, Option<usize>) { let n = self.s.len().div_ceil(self.n); (n, Some(n)) } }
impl<T> DoubleEndedIterator for Chunks<T> { fn next_back(&mut self) -> Option<&[T]> { let n = self.s.len(); if n == 0 { return None } let r = n % self.n; let (a, b) = self.s.split_at(n - if r == 0 { self.n } else { r }); self.s = a; Some(b) } }
impl<T> ExactSizeIterator for Chunks<T> {}
pub struct RChunks<T> { s: &[T], n: usize }
impl<T> Iterator for RChunks<T> { type Item = &[T]; fn next(&mut self) -> Option<&[T]> { if self.s.is_empty() { return None } let (a, b) = self.s.split_at(self.s.len().saturating_sub(self.n)); self.s = a; Some(b) } }
pub struct RChunksMut<T> { s: &mut [T], n: usize }
impl<T> Iterator for RChunksMut<T> { type Item = &mut [T]; fn next(&mut self) -> Option<&mut [T]> { let s = crate::mem::take(&mut self.s); if s.is_empty() { return None } let at = s.len().saturating_sub(self.n); let (a, b) = s.split_at_mut(at); self.s = a; Some(b) } }
pub struct ChunksExact<T> { s: &[T], rest: &[T], n: usize }
impl<'a, T> ChunksExact<'a, T> { pub fn remainder(&self) -> &'a [T] { self.rest } }
impl<T> Iterator for ChunksExact<T> { type Item = &[T]; #[inline] fn nth(&mut self, k: usize) -> Option<&[T]> { let n = k.saturating_mul(self.n).min(self.s.len()); self.s = &self.s[n..]; self.next() } #[inline] fn next(&mut self) -> Option<&[T]> { if self.s.len() < self.n { return None } let (a, b) = self.s.split_at(self.n); self.s = b; Some(a) } fn size_hint(&self) -> (usize, Option<usize>) { let n = self.s.len() / self.n; (n, Some(n)) } }
impl<T> DoubleEndedIterator for ChunksExact<T> { fn next_back(&mut self) -> Option<&[T]> { if self.s.len() < self.n { return None } let (a, b) = self.s.split_at(self.s.len() - self.n); self.s = a; Some(b) } }
impl<T> ExactSizeIterator for ChunksExact<T> {}
pub struct ChunksMut<T> { p: *mut T, left: usize, n: usize, of: PhantomData<&mut T> }
impl<T> ChunksMut<T> { pub fn into_remainder(self) -> &mut [T] { &mut [] } }
impl<T> Iterator for ChunksMut<T> { type Item = &mut [T]; #[inline] fn nth(&mut self, k: usize) -> Option<&mut [T]> { let n = k.saturating_mul(self.n).min(self.left); self.left -= n; self.p = unsafe { self.p.add(n) }; self.next() } #[inline] fn next(&mut self) -> Option<&mut [T]> { if self.left == 0 { return None } let n = self.n.min(self.left); let p = self.p; self.left -= n; unsafe { self.p = p.add(n); Some(from_raw_parts_mut(p, n)) } } fn size_hint(&self) -> (usize, Option<usize>) { let n = self.left.div_ceil(self.n); (n, Some(n)) } }
impl<T> DoubleEndedIterator for ChunksMut<T> { fn next_back(&mut self) -> Option<&mut [T]> { if self.left == 0 { return None } let r = self.left % self.n; let n = if r == 0 { self.n } else { r }; self.left -= n; unsafe { Some(from_raw_parts_mut(self.p.add(self.left), n)) } } }
impl<T> ExactSizeIterator for ChunksMut<T> {}
pub struct ChunkBy<T, F> { s: &[T], f: F }
impl<T, F: FnMut(&T, &T) -> bool> Iterator for ChunkBy<T, F> { type Item = &[T]; fn next(&mut self) -> Option<&[T]> { if self.s.is_empty() { return None } let mut n = 1; while n < self.s.len() && (self.f)(&self.s[n - 1], &self.s[n]) { n += 1; } let (a, b) = self.s.split_at(n); self.s = b; Some(a) } }
pub struct Split<T, F> { s: Option<&[T]>, f: F }
impl<T, F: FnMut(&T) -> bool> Iterator for Split<T, F> { type Item = &[T]; fn next(&mut self) -> Option<&[T]> { let s = self.s?; let f = &mut self.f; match s.iter().position(|v| f(v)) { Some(i) => { self.s = Some(&s[i + 1..]); Some(&s[..i]) } None => { self.s = None; Some(s) } } } }
impl<T, F: FnMut(&T) -> bool> DoubleEndedIterator for Split<T, F> { fn next_back(&mut self) -> Option<&[T]> { let s = self.s?; let f = &mut self.f; match s.iter().rposition(|v| f(v)) { Some(i) => { self.s = Some(&s[..i]); Some(&s[i + 1..]) } None => { self.s = None; Some(s) } } } }
pub struct SplitInclusive<T, F> { s: &[T], f: F }
impl<T, F: FnMut(&T) -> bool> Iterator for SplitInclusive<T, F> {
    type Item = &[T];
    fn next(&mut self) -> Option<&[T]> { if self.s.is_empty() { return None } let n = match self.s.iter().position(|x| (self.f)(x)) { Some(i) => i + 1, None => self.s.len() }; let (a, b) = self.s.split_at(n); self.s = b; Some(a) }
}
pub struct SplitN<T, F> { of: Split<T, F>, n: usize }
impl<T, F: FnMut(&T) -> bool> Iterator for SplitN<T, F> { type Item = &[T]; fn next(&mut self) -> Option<&[T]> { if self.n == 0 { return None } self.n -= 1; if self.n == 0 { self.of.s.take() } else { self.of.next() } } }

/// What `join` makes: a string from strings, a list from lists.
pub trait Concat<Item: ?Sized> { type Output; fn concat(of: &Self) -> Self::Output; }
impl<T: Clone, V: Borrow<[T]>> Concat<T> for [V] { type Output = Vec<T>; fn concat(of: &[V]) -> Vec<T> { let mut v = Vec::new(); for s in of { v.extend_from_slice(s.borrow()); } v } }
impl<S: Borrow<str>> Concat<str> for [S] { type Output = String; fn concat(of: &[S]) -> String { let mut v = String::new(); for s in of { v.push_str(s.borrow()); } v } }
pub trait Join<S> { type Output; fn join(me: &Self, by: S) -> Self::Output; }
impl<T: AsRef<str>> Join<&str> for [T] {
    type Output = String;
    fn join(me: &[T], by: &str) -> String { let mut s = String::new(); for (i, x) in me.iter().enumerate() { if i > 0 { s.push_str(by); } s.push_str(x.as_ref()); } s }
}
impl<U: Clone> Join<&U> for [Vec<U>] {
    type Output = Vec<U>;
    fn join(me: &[Vec<U>], by: &U) -> Vec<U> { let mut s = Vec::new(); for (i, x) in me.iter().enumerate() { if i > 0 { s.push(by.clone()); } s.extend_from_slice(x); } s }
}
impl<U: Clone> Join<&[U]> for [Vec<U>] {
    type Output = Vec<U>;
    fn join(me: &[Vec<U>], by: &[U]) -> Vec<U> { let mut s = Vec::new(); for (i, x) in me.iter().enumerate() { if i > 0 { s.extend_from_slice(by); } s.extend_from_slice(x); } s }
}
