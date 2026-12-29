//! A list with two ends, in a ring.
use crate::{fmt, ops::*, mem, cmp::Ordering, hash::{Hash, Hasher}};
/// What is there starts at `start` and goes around. The slots of `b` outside of that are None.
pub struct VecDeque<T> { b: Vec<Option<T>>, start: usize, len: usize }
impl<T> VecDeque<T> {
    pub const fn new() -> Self { VecDeque { b: Vec::new(), start: 0, len: 0 } }
    pub fn with_capacity(n: usize) -> Self { let mut d = VecDeque::new(); d.room(n); d }
    #[inline] pub fn len(&self) -> usize { self.len }
    #[inline] pub fn is_empty(&self) -> bool { self.len == 0 }
    pub fn capacity(&self) -> usize { self.b.len() }
    #[inline] fn at(&self, i: usize) -> usize { let k = self.start.wrapping_add(i); if k >= self.b.len() { k - self.b.len() } else { k } }
    fn room(&mut self, n: usize) { if n <= self.b.len() { return } let mut b = Vec::with_capacity(n.max(self.b.len() * 2).max(4)); while let Some(v) = self.pop_front() { b.push(Some(v)); } self.len = b.len(); self.start = 0; let cap = b.capacity().min(n.max(self.b.len() * 2).max(4)); while b.len() < cap { b.push(None); } self.b = b; }
    pub fn reserve(&mut self, n: usize) { self.room(self.len + n) }
    pub fn push_back(&mut self, v: T) { self.room(self.len + 1); let i = self.at(self.len); self.b[i] = Some(v); self.len += 1; }
    pub fn push_front(&mut self, v: T) { self.room(self.len + 1); self.start = if self.start == 0 { self.b.len() - 1 } else { self.start - 1 }; let i = self.start; self.b[i] = Some(v); self.len += 1; }
    pub fn pop_front(&mut self) -> Option<T> { if self.len == 0 { return None } let i = self.start; self.start = self.at(1); self.len -= 1; self.b[i].take() }
    pub fn pop_back(&mut self) -> Option<T> { if self.len == 0 { return None } self.len -= 1; let i = self.at(self.len); self.b[i].take() }
    pub fn get(&self, i: usize) -> Option<&T> { if i < self.len { self.b[self.at(i)].as_ref() } else { None } }
    pub fn get_mut(&mut self, i: usize) -> Option<&mut T> { if i < self.len { let i = self.at(i); self.b[i].as_mut() } else { None } }
    pub fn front(&self) -> Option<&T> { self.get(0) }
    pub fn back(&self) -> Option<&T> { if self.len == 0 { None } else { self.get(self.len - 1) } }
    pub fn front_mut(&mut self) -> Option<&mut T> { self.get_mut(0) }
    pub fn back_mut(&mut self) -> Option<&mut T> { if self.len == 0 { None } else { self.get_mut(self.len - 1) } }
    pub fn clear(&mut self) { while self.pop_back().is_some() {} }
    pub fn truncate(&mut self, n: usize) { while self.len > n { self.pop_back(); } }
    pub fn swap(&mut self, a: usize, b: usize) { assert!(a < self.len && b < self.len); let (a, b) = (self.at(a), self.at(b)); self.b.swap(a, b) }
    pub fn insert(&mut self, i: usize, v: T) { assert!(i <= self.len, "index out of bounds"); self.push_back(v); let mut k = self.len - 1; while k > i { self.swap(k, k - 1); k -= 1; } }
    pub fn remove(&mut self, i: usize) -> Option<T> { if i >= self.len { return None } for k in i..self.len - 1 { self.swap(k, k + 1) } self.pop_back() }
    pub fn retain(&mut self, mut f: impl FnMut(&T) -> bool) { for _ in 0..self.len { let v = self.pop_front().unwrap(); if f(&v) { self.push_back(v) } } }
    pub fn contains(&self, v: &T) -> bool where T: PartialEq { self.iter().any(|x| x == v) }
    pub fn append(&mut self, o: &mut Self) { while let Some(v) = o.pop_front() { self.push_back(v) } }
    pub fn drain(&mut self, r: impl RangeBounds<usize>) -> crate::vec::IntoIter<T> { let r = crate::slice::range(r, self.len); let mut all: Vec<T> = mem::take(self).into_iter().collect(); let out: Vec<T> = all.drain(r).collect(); self.extend(all); out.into_iter() }
    pub fn iter(&self) -> Iter<T> { let first = (self.b.len() - self.start).min(self.len); Iter { a: self.b[self.start..self.start + first].iter(), b: self.b[..self.len - first].iter() } }
    pub fn iter_mut(&mut self) -> IterMut<T> { let first = (self.b.len() - self.start).min(self.len); let rest = self.len - first; let start = self.start; let (x, y) = self.b.split_at_mut(start); IterMut { a: y[..first].iter_mut(), b: x[..rest].iter_mut() } }
}
pub struct Iter<T> { a: crate::slice::Iter<Option<T>>, b: crate::slice::Iter<Option<T>> }
pub struct IterMut<T> { a: crate::slice::IterMut<Option<T>>, b: crate::slice::IterMut<Option<T>> }
impl<T> Clone for Iter<T> { fn clone(&self) -> Self { Iter { a: self.a.clone(), b: self.b.clone() } } }
macro_rules! both { ($($n:ident $r:ty, $as:ident;)*) => { $(
    impl<T> Iterator for $n<T> { type Item = $r; fn next(&mut self) -> Option<$r> { match self.a.next() { Some(v) => v.$as(), None => self.b.next()?.$as() } } fn size_hint(&self) -> (usize, Option<usize>) { let n = self.a.len() + self.b.len(); (n, Some(n)) } }
    impl<T> DoubleEndedIterator for $n<T> { fn next_back(&mut self) -> Option<$r> { match self.b.next_back() { Some(v) => v.$as(), None => self.a.next_back()?.$as() } } }
    impl<T> ExactSizeIterator for $n<T> {}
)* } }
both! { Iter &T, as_ref; IterMut &mut T, as_mut; }
pub struct IntoIter<T> { d: VecDeque<T> }
impl<T> Iterator for IntoIter<T> { type Item = T; fn next(&mut self) -> Option<T> { self.d.pop_front() } fn size_hint(&self) -> (usize, Option<usize>) { (self.d.len, Some(self.d.len)) } }
impl<T> DoubleEndedIterator for IntoIter<T> { fn next_back(&mut self) -> Option<T> { self.d.pop_back() } }
impl<T> ExactSizeIterator for IntoIter<T> {}
impl<T> IntoIterator for VecDeque<T> { type Item = T; type IntoIter = IntoIter<T>; fn into_iter(self) -> IntoIter<T> { IntoIter { d: self } } }
impl<T> IntoIterator for &VecDeque<T> { type Item = &T; type IntoIter = Iter<T>; fn into_iter(self) -> Iter<T> { self.iter() } }
impl<T> IntoIterator for &mut VecDeque<T> { type Item = &mut T; type IntoIter = IterMut<T>; fn into_iter(self) -> IterMut<T> { self.iter_mut() } }
impl<T> Index<usize> for VecDeque<T> { type Output = T; fn index(&self, i: usize) -> &T { self.get(i).expect("Out of bounds access") } }
impl<T> IndexMut<usize> for VecDeque<T> { fn index_mut(&mut self, i: usize) -> &mut T { self.get_mut(i).expect("Out of bounds access") } }
impl<T: Clone> Clone for VecDeque<T> { fn clone(&self) -> Self { self.iter().cloned().collect() } }
impl<T> Default for VecDeque<T> { fn default() -> Self { VecDeque::new() } }
impl<T: PartialEq> PartialEq for VecDeque<T> { fn eq(&self, o: &Self) -> bool { self.len == o.len && self.iter().zip(o).all(|(a, b)| a == b) } }
impl<T: PartialEq> PartialEq<Vec<T>> for VecDeque<T> { fn eq(&self, o: &Vec<T>) -> bool { self.len == o.len() && self.iter().zip(o).all(|(a, b)| a == b) } }
impl<T: Eq> Eq for VecDeque<T> {}
impl<T: Hash> Hash for VecDeque<T> { fn hash<H: Hasher>(&self, h: &mut H) { h.write_usize(self.len); for v in self { v.hash(h) } } }
impl<T: fmt::Debug> fmt::Debug for VecDeque<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.debug_list().entries(self.iter()).finish() } }
impl<T> Extend<T> for VecDeque<T> { fn extend<I: IntoIterator<Item = T>>(&mut self, i: I) { for v in i { self.push_back(v) } } }
impl<T: Copy> Extend<&T> for VecDeque<T> { fn extend<I: IntoIterator<Item = &T>>(&mut self, i: I) { for v in i { self.push_back(*v) } } }
impl<T> FromIterator<T> for VecDeque<T> { fn from_iter<I: IntoIterator<Item = T>>(i: I) -> Self { let mut d = VecDeque::new(); d.extend(i); d } }
impl<T> From<Vec<T>> for VecDeque<T> { fn from(v: Vec<T>) -> Self { v.into_iter().collect() } }
impl<T, const N: usize> From<[T; N]> for VecDeque<T> { fn from(v: [T; N]) -> Self { v.into_iter().collect() } }
