use super::hash_map::{self, HashMap, RandomState};
use crate::{fmt, borrow::Borrow, hash::{Hash, BuildHasher}};
pub struct HashSet<T, S = RandomState> { m: HashMap<T, (), S> }
impl<T> HashSet<T> { pub fn new() -> Self { HashSet { m: HashMap::new() } } pub fn with_capacity(n: usize) -> Self { HashSet { m: HashMap::with_capacity(n) } } }
impl<T, S> HashSet<T, S> {
    pub const fn with_hasher(s: S) -> Self { HashSet { m: HashMap::with_hasher(s) } }
    pub fn len(&self) -> usize { self.m.len() }
    pub fn is_empty(&self) -> bool { self.m.is_empty() }
    pub fn clear(&mut self) { self.m.clear() }
    pub fn iter(&self) -> hash_map::Keys<T, ()> { self.m.keys() }
    pub fn retain(&mut self, mut f: impl FnMut(&T) -> bool) { self.m.retain(|k, _| f(k)) }
    pub fn drain(&mut self) -> IntoIter<T> { IntoIter { of: self.m.drain() } }
}
impl<T: Eq + Hash, S: BuildHasher> HashSet<T, S> {
    pub fn insert(&mut self, v: T) -> bool { self.m.insert(v, ()).is_none() }
    pub fn remove<Q: Hash + Eq + ?Sized>(&mut self, v: &Q) -> bool where T: Borrow<Q> { self.m.remove(v).is_some() }
    pub fn take<Q: Hash + Eq + ?Sized>(&mut self, v: &Q) -> Option<T> where T: Borrow<Q> { self.m.remove_entry(v).map(|e| e.0) }
    pub fn contains<Q: Hash + Eq + ?Sized>(&self, v: &Q) -> bool where T: Borrow<Q> { self.m.contains_key(v) }
    pub fn get<Q: Hash + Eq + ?Sized>(&self, v: &Q) -> Option<&T> where T: Borrow<Q> { self.m.get_key_value(v).map(|e| e.0) }
    pub fn is_subset(&self, o: &Self) -> bool { self.iter().all(|v| o.contains(v)) }
    pub fn difference(&self, o: &Self) -> crate::vec::IntoIter<&T> { self.iter().filter(|v| !o.contains(*v)).collect::<Vec<&T>>().into_iter() }
    pub fn intersection(&self, o: &Self) -> crate::vec::IntoIter<&T> { self.iter().filter(|v| o.contains(*v)).collect::<Vec<&T>>().into_iter() }
}
pub struct IntoIter<T> { of: hash_map::IntoIter<T, ()> }
impl<T> Iterator for IntoIter<T> { type Item = T; fn next(&mut self) -> Option<T> { self.of.next().map(|e| e.0) } fn size_hint(&self) -> (usize, Option<usize>) { self.of.size_hint() } }
impl<T, S> IntoIterator for HashSet<T, S> { type Item = T; type IntoIter = IntoIter<T>; fn into_iter(self) -> IntoIter<T> { IntoIter { of: self.m.into_iter() } } }
impl<T, S> IntoIterator for &HashSet<T, S> { type Item = &T; type IntoIter = hash_map::Keys<T, ()>; fn into_iter(self) -> hash_map::Keys<T, ()> { self.iter() } }
impl<T: Clone, S: Clone> Clone for HashSet<T, S> { fn clone(&self) -> Self { HashSet { m: self.m.clone() } } }
impl<T, S: Default> Default for HashSet<T, S> { fn default() -> Self { HashSet { m: HashMap::default() } } }
impl<T: Eq + Hash, S: BuildHasher> PartialEq for HashSet<T, S> { fn eq(&self, o: &Self) -> bool { self.m == o.m } }
impl<T: Eq + Hash, S: BuildHasher> Eq for HashSet<T, S> {}
impl<T: fmt::Debug, S> fmt::Debug for HashSet<T, S> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.debug_set().entries(self.iter()).finish() } }
impl<T: Eq + Hash, S: BuildHasher> Extend<T> for HashSet<T, S> { fn extend<I: IntoIterator<Item = T>>(&mut self, i: I) { for v in i { self.insert(v); } } }
impl<T: Eq + Hash, S: BuildHasher + Default> FromIterator<T> for HashSet<T, S> { fn from_iter<I: IntoIterator<Item = T>>(i: I) -> Self { let mut s = HashSet { m: HashMap::with_hasher(S::default()) }; s.extend(i); s } }
impl<T: Eq + Hash, const N: usize> From<[T; N]> for HashSet<T> { fn from(a: [T; N]) -> Self { a.into_iter().collect() } }
