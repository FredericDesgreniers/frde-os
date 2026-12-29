use super::btree_map::{self, BTreeMap};
use crate::{fmt, ops::RangeBounds, borrow::Borrow, cmp::Ordering, hash::{Hash, Hasher}};
pub struct BTreeSet<T> { m: BTreeMap<T, ()> }
impl<T> BTreeSet<T> {
    pub const fn new() -> Self { BTreeSet { m: BTreeMap::new() } }
    pub const fn len(&self) -> usize { self.m.len() }
    pub const fn is_empty(&self) -> bool { self.m.is_empty() }
    pub fn clear(&mut self) { self.m.clear() }
    pub fn insert(&mut self, v: T) -> bool where T: Ord { self.m.insert(v, ()).is_none() }
    pub fn replace(&mut self, v: T) -> Option<T> where T: Ord { let old = self.take(&v); self.insert(v); old }
    pub fn remove<Q: Ord + ?Sized>(&mut self, v: &Q) -> bool where T: Borrow<Q> { self.m.remove(v).is_some() }
    pub fn take<Q: Ord + ?Sized>(&mut self, v: &Q) -> Option<T> where T: Borrow<Q> { self.m.remove_entry(v).map(|e| e.0) }
    pub fn contains<Q: Ord + ?Sized>(&self, v: &Q) -> bool where T: Borrow<Q> { self.m.contains_key(v) }
    pub fn get<Q: Ord + ?Sized>(&self, v: &Q) -> Option<&T> where T: Borrow<Q> { self.m.get_key_value(v).map(|e| e.0) }
    pub fn first(&self) -> Option<&T> { self.iter().next() }
    pub fn last(&self) -> Option<&T> { self.iter().next_back() }
    pub fn pop_first(&mut self) -> Option<T> { self.m.pop_first().map(|e| e.0) }
    pub fn pop_last(&mut self) -> Option<T> { self.m.pop_last().map(|e| e.0) }
    pub fn retain(&mut self, mut f: impl FnMut(&T) -> bool) { self.m.retain(|k, _| f(k)) }
    pub fn append(&mut self, o: &mut Self) where T: Ord { self.m.append(&mut o.m) }
    pub fn split_off<Q: Ord + ?Sized>(&mut self, v: &Q) -> Self where T: Borrow<Q> { BTreeSet { m: self.m.split_off(v) } }
    pub fn iter(&self) -> btree_map::Keys<T, ()> { self.m.keys() }
    pub fn range<Q: Ord + ?Sized>(&self, r: impl RangeBounds<Q>) -> Range<T> where T: Borrow<Q> { Range { of: self.m.range(r) } }
    pub fn is_subset(&self, o: &Self) -> bool where T: Ord { self.iter().all(|v| o.contains(v)) }
    pub fn is_superset(&self, o: &Self) -> bool where T: Ord { o.is_subset(self) }
    pub fn is_disjoint(&self, o: &Self) -> bool where T: Ord { !self.iter().any(|v| o.contains(v)) }
    pub fn difference(&self, o: &Self) -> crate::vec::IntoIter<&T> where T: Ord { self.iter().filter(|v| !o.contains(*v)).collect::<Vec<&T>>().into_iter() }
    pub fn intersection(&self, o: &Self) -> crate::vec::IntoIter<&T> where T: Ord { self.iter().filter(|v| o.contains(*v)).collect::<Vec<&T>>().into_iter() }
    pub fn union<'a>(&'a self, o: &'a Self) -> crate::vec::IntoIter<&'a T> where T: Ord { let mut v: Vec<&T> = self.iter().chain(o.difference(self)).collect(); v.sort(); v.into_iter() }
    pub fn symmetric_difference<'a>(&'a self, o: &'a Self) -> crate::vec::IntoIter<&'a T> where T: Ord { let mut v: Vec<&T> = self.difference(o).chain(o.difference(self)).collect(); v.sort(); v.into_iter() }
}
pub struct Range<T> { of: btree_map::Range<T, ()> }
impl<T> Iterator for Range<T> { type Item = &T; fn next(&mut self) -> Option<&T> { self.of.next().map(|e| e.0) } }
impl<T> DoubleEndedIterator for Range<T> { fn next_back(&mut self) -> Option<&T> { self.of.next_back().map(|e| e.0) } }
pub struct IntoIter<T> { of: btree_map::IntoIter<T, ()> }
impl<T> Iterator for IntoIter<T> { type Item = T; fn next(&mut self) -> Option<T> { self.of.next().map(|e| e.0) } fn size_hint(&self) -> (usize, Option<usize>) { self.of.size_hint() } }
impl<T> DoubleEndedIterator for IntoIter<T> { fn next_back(&mut self) -> Option<T> { self.of.next_back().map(|e| e.0) } }
impl<T> ExactSizeIterator for IntoIter<T> {}
impl<T> IntoIterator for BTreeSet<T> { type Item = T; type IntoIter = IntoIter<T>; fn into_iter(self) -> IntoIter<T> { IntoIter { of: self.m.into_iter() } } }
impl<T> IntoIterator for &BTreeSet<T> { type Item = &T; type IntoIter = btree_map::Keys<T, ()>; fn into_iter(self) -> btree_map::Keys<T, ()> { self.iter() } }
impl<T: Clone> Clone for BTreeSet<T> { fn clone(&self) -> Self { BTreeSet { m: self.m.clone() } } }
impl<T> Default for BTreeSet<T> { fn default() -> Self { BTreeSet::new() } }
impl<T: PartialEq> PartialEq for BTreeSet<T> { fn eq(&self, o: &Self) -> bool { self.m == o.m } }
impl<T: Eq> Eq for BTreeSet<T> {}
impl<T: PartialOrd> PartialOrd for BTreeSet<T> { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { self.m.partial_cmp(&o.m) } }
impl<T: Ord> Ord for BTreeSet<T> { fn cmp(&self, o: &Self) -> Ordering { self.m.cmp(&o.m) } }
impl<T: Hash> Hash for BTreeSet<T> { fn hash<H: Hasher>(&self, h: &mut H) { self.m.hash(h) } }
impl<T: fmt::Debug> fmt::Debug for BTreeSet<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.debug_set().entries(self.iter()).finish() } }
impl<T: Ord> Extend<T> for BTreeSet<T> { fn extend<I: IntoIterator<Item = T>>(&mut self, i: I) { for v in i { self.insert(v); } } }
impl<T: Ord + Copy> Extend<&T> for BTreeSet<T> { fn extend<I: IntoIterator<Item = &T>>(&mut self, i: I) { for v in i { self.insert(*v); } } }
impl<T: Ord> FromIterator<T> for BTreeSet<T> { fn from_iter<I: IntoIterator<Item = T>>(i: I) -> Self { let mut s = BTreeSet::new(); s.extend(i); s } }
impl<T: Ord, const N: usize> From<[T; N]> for BTreeSet<T> { fn from(a: [T; N]) -> Self { a.into_iter().collect() } }
