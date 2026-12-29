//! A map without an order. The entries are in one list, and a table of numbers says where each is.
use crate::{fmt, ops::Index, borrow::Borrow, hash::{Hash, BuildHasher}, mem, slice, vec};
pub use crate::hash::DefaultHasher;
pub use super::State as RandomState;
struct Slot<K, V> { hash: u64, k: K, v: V }
/// A table holds the number of the entry and, in the bits that this doesn't need, some of the hash. Or `NONE`, which
/// at least half of it is, so that a search is mostly over at the first one.
pub struct HashMap<K, V, S = RandomState> { all: Vec<Slot<K, V>>, table: Vec<u32>, s: S }
const NONE: u32 = u32::MAX;
/// There are never more entries than half of the table, so `mask` covers their numbers, and this is never `NONE`.
#[inline] fn place(hash: u64, i: usize, mask: usize) -> u32 { (hash >> 32) as u32 & !(mask as u32) | i as u32 }
impl<K, V> HashMap<K, V> { pub fn new() -> Self { Self::with_hasher(RandomState::new()) } pub fn with_capacity(n: usize) -> Self { Self::with_capacity_and_hasher(n, RandomState::new()) } }
impl<K, V, S> HashMap<K, V, S> {
    pub const fn with_hasher(s: S) -> Self { HashMap { all: Vec::new(), table: Vec::new(), s } }
    pub fn with_capacity_and_hasher(n: usize, s: S) -> Self { let mut m = Self::with_hasher(s); m.reserve(n); m }
    pub fn hasher(&self) -> &S { &self.s }
    pub fn len(&self) -> usize { self.all.len() }
    pub fn is_empty(&self) -> bool { self.all.is_empty() }
    pub fn clear(&mut self) { self.all.clear(); self.table.fill(NONE); }
    pub fn reserve(&mut self, more: usize) { let need = (self.all.len() + more) * 2; if need > self.table.len() { self.all.reserve(more); self.rebuild(need.next_power_of_two().max(8)); } }
    fn rebuild(&mut self, n: usize) { assert!(n < u32::MAX as usize); let mask = n - 1; self.table.clear(); self.table.resize(n, NONE); for i in 0..self.all.len() { let at = self.free(self.all[i].hash); self.table[at] = place(self.all[i].hash, i, mask); } }
    /// The first empty place for this hash.
    fn free(&self, hash: u64) -> usize { let mask = self.table.len() - 1; let mut at = hash as usize & mask; while self.table[at] != NONE { at = (at + 1) & mask; } at }
    pub fn iter(&self) -> Iter<K, V> { Iter { of: self.all.iter() } }
    pub fn iter_mut(&mut self) -> IterMut<K, V> { IterMut { of: self.all.iter_mut() } }
    pub fn keys(&self) -> Keys<K, V> { Keys { of: self.iter() } }
    pub fn values(&self) -> Values<K, V> { Values { of: self.iter() } }
    pub fn values_mut(&mut self) -> ValuesMut<K, V> { ValuesMut { of: self.iter_mut() } }
    pub fn into_keys(self) -> crate::iter::Map<IntoIter<K, V>, fn((K, V)) -> K> { self.into_iter().map(|e| e.0) }
    pub fn into_values(self) -> crate::iter::Map<IntoIter<K, V>, fn((K, V)) -> V> { self.into_iter().map(|e| e.1) }
    pub fn drain(&mut self) -> IntoIter<K, V> { self.table.fill(NONE); IntoIter { of: mem::take(&mut self.all).into_iter() } }
    pub fn retain(&mut self, mut f: impl FnMut(&K, &mut V) -> bool) { self.all.retain_mut(|e| f(&e.k, &mut e.v)); let n = self.table.len(); if n > 0 { self.rebuild(n); } }
    /// Takes the entry at this place of the table out, and closes the gaps that it leaves.
    fn cut(&mut self, at: usize) -> Slot<K, V> {
        let mask = self.table.len() - 1;
        let i = self.table[at] as usize & mask;
        let mut hole = at;
        let mut next = (at + 1) & mask;
        while self.table[next] != NONE {
            // It may move back unless that puts it before the place where the search for it starts.
            let home = self.all[self.table[next] as usize & mask].hash as usize & mask;
            if (next.wrapping_sub(home) & mask) >= (next.wrapping_sub(hole) & mask) { self.table[hole] = self.table[next]; hole = next; }
            next = (next + 1) & mask;
        }
        self.table[hole] = NONE;
        let last = self.all.len() - 1;
        if i != last { let hash = self.all[last].hash; let mut at = hash as usize & mask; while self.table[at] == NONE || self.table[at] as usize & mask != last { at = (at + 1) & mask; } self.table[at] = place(hash, i, mask); }
        self.all.swap_remove(i)
    }
}
impl<K: Eq + Hash, V, S: BuildHasher> HashMap<K, V, S> {
    /// Where its number is in the table, and the number.
    #[inline] fn find<Q: Hash + Eq + ?Sized>(&self, hash: u64, k: &Q) -> Option<(usize, usize)> where K: Borrow<Q> {
        if self.all.is_empty() { return None }
        let mask = self.table.len() - 1;
        let mut at = hash as usize & mask;
        loop {
            let i = self.table[at];
            if i == NONE { return None }
            if (i ^ (hash >> 32) as u32) & !(mask as u32) == 0 { let i = i as usize & mask; if self.all[i].k.borrow() == k { return Some((at, i)) } }
            at = (at + 1) & mask;
        }
    }
    fn put(&mut self, hash: u64, k: K, v: V) -> usize { self.reserve(1); let at = self.free(hash); self.table[at] = place(hash, self.all.len(), self.table.len() - 1); self.all.push(Slot { hash, k, v }); self.all.len() - 1 }
    fn slot<Q: Hash + Eq + ?Sized>(&self, k: &Q) -> Option<usize> where K: Borrow<Q> { if self.all.is_empty() { return None } self.find(self.s.hash_one(k), k).map(|e| e.1) }
    pub fn get<Q: Hash + Eq + ?Sized>(&self, k: &Q) -> Option<&V> where K: Borrow<Q> { let i = self.slot(k)?; Some(&self.all[i].v) }
    pub fn get_mut<Q: Hash + Eq + ?Sized>(&mut self, k: &Q) -> Option<&mut V> where K: Borrow<Q> { let i = self.slot(k)?; Some(&mut self.all[i].v) }
    pub fn get_key_value<Q: Hash + Eq + ?Sized>(&self, k: &Q) -> Option<(&K, &V)> where K: Borrow<Q> { let i = self.slot(k)?; Some((&self.all[i].k, &self.all[i].v)) }
    pub fn contains_key<Q: Hash + Eq + ?Sized>(&self, k: &Q) -> bool where K: Borrow<Q> { self.slot(k).is_some() }
    pub fn insert(&mut self, k: K, v: V) -> Option<V> { let h = self.s.hash_one(&k); match self.find(h, &k) { Some((_, i)) => { Some(mem::replace(&mut self.all[i].v, v)) } None => { self.put(h, k, v); None } } }
    pub fn remove<Q: Hash + Eq + ?Sized>(&mut self, k: &Q) -> Option<V> where K: Borrow<Q> { let (at, _) = self.find(self.s.hash_one(k), k)?; Some(self.cut(at).v) }
    pub fn remove_entry<Q: Hash + Eq + ?Sized>(&mut self, k: &Q) -> Option<(K, V)> where K: Borrow<Q> { let (at, _) = self.find(self.s.hash_one(k), k)?; let e = self.cut(at); Some((e.k, e.v)) }
    pub fn entry(&mut self, k: K) -> Entry<K, V, S> { let hash = self.s.hash_one(&k); match self.find(hash, &k) { Some((at, i)) => Entry::Occupied(OccupiedEntry { m: self, at, i }), None => Entry::Vacant(VacantEntry { m: self, hash, k }) } }
}
pub enum Entry<K, V, S = RandomState> { Occupied(OccupiedEntry<K, V, S>), Vacant(VacantEntry<K, V, S>) }
pub struct OccupiedEntry<K, V, S = RandomState> { m: &mut HashMap<K, V, S>, at: usize, i: usize }
pub struct VacantEntry<K, V, S = RandomState> { m: &mut HashMap<K, V, S>, hash: u64, k: K }
impl<K: Eq + Hash, V, S: BuildHasher> Entry<K, V, S> {
    pub fn or_insert(self, v: V) -> &mut V { match self { Entry::Vacant(e) => e.insert(v), Entry::Occupied(e) => e.into_mut() } }
    pub fn or_insert_with(self, f: impl FnOnce() -> V) -> &mut V { match self { Entry::Vacant(e) => e.insert(f()), Entry::Occupied(e) => e.into_mut() } }
    pub fn or_default(self) -> &mut V where V: Default { self.or_insert_with(V::default) }
    pub fn and_modify(self, f: impl FnOnce(&mut V)) -> Self { match self { Entry::Occupied(mut e) => { f(e.get_mut()); Entry::Occupied(e) } e => e } }
}
impl<K: Eq + Hash, V, S: BuildHasher> VacantEntry<K, V, S> { pub fn insert(self, v: V) -> &mut V { let i = self.m.put(self.hash, self.k, v); &mut self.m.all[i].v } pub fn key(&self) -> &K { &self.k } }
impl<K, V, S> OccupiedEntry<K, V, S> {
    pub fn key(&self) -> &K { &self.m.all[self.i].k }
    pub fn get(&self) -> &V { &self.m.all[self.i].v }
    pub fn get_mut(&mut self) -> &mut V { &mut self.m.all[self.i].v }
    pub fn into_mut(self) -> &mut V { &mut self.m.all[self.i].v }
    pub fn insert(&mut self, v: V) -> V { mem::replace(self.get_mut(), v) }
    pub fn remove(self) -> V { self.m.cut(self.at).v }
}
pub struct Iter<K, V> { of: slice::Iter<Slot<K, V>> }
pub struct IterMut<K, V> { of: slice::IterMut<Slot<K, V>> }
pub struct IntoIter<K, V> { of: vec::IntoIter<Slot<K, V>> }
pub struct Keys<K, V> { of: Iter<K, V> }
pub struct Values<K, V> { of: Iter<K, V> }
pub struct ValuesMut<K, V> { of: IterMut<K, V> }
macro_rules! walk { ($($n:ident $e:ident => $out:expr, $item:ty;)*) => { $(
    impl<K, V> Iterator for $n<K, V> { type Item = $item; #[inline] fn next(&mut self) -> Option<$item> { match self.of.next() { Some($e) => Some($out), None => None } } fn size_hint(&self) -> (usize, Option<usize>) { self.of.size_hint() } }
    impl<K, V> ExactSizeIterator for $n<K, V> {}
)* } }
walk! { Iter e => (&e.k, &e.v), (&K, &V); IterMut e => (&e.k, &mut e.v), (&K, &mut V); IntoIter e => (e.k, e.v), (K, V); Keys e => e.0, &K; Values e => e.1, &V; ValuesMut e => e.1, &mut V; }
impl<K, V> Clone for Iter<K, V> { fn clone(&self) -> Self { Iter { of: self.of.clone() } } }
impl<K, V> Clone for Keys<K, V> { fn clone(&self) -> Self { Keys { of: self.of.clone() } } }
impl<K: fmt::Debug, V> fmt::Debug for Keys<K, V> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.debug_list().entries(self.clone()).finish() } }
impl<K, V: fmt::Debug> fmt::Debug for Values<K, V> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.debug_list().entries(self.clone()).finish() } }
impl<K, V> Clone for Values<K, V> { fn clone(&self) -> Self { Values { of: self.of.clone() } } }
impl<K, V, S> IntoIterator for HashMap<K, V, S> { type Item = (K, V); type IntoIter = IntoIter<K, V>; fn into_iter(self) -> IntoIter<K, V> { IntoIter { of: self.all.into_iter() } } }
impl<K, V, S> IntoIterator for &HashMap<K, V, S> { type Item = (&K, &V); type IntoIter = Iter<K, V>; fn into_iter(self) -> Iter<K, V> { self.iter() } }
impl<K, V, S> IntoIterator for &mut HashMap<K, V, S> { type Item = (&K, &mut V); type IntoIter = IterMut<K, V>; fn into_iter(self) -> IterMut<K, V> { self.iter_mut() } }
impl<K: Clone, V: Clone> Clone for Slot<K, V> { fn clone(&self) -> Self { Slot { hash: self.hash, k: self.k.clone(), v: self.v.clone() } } }
impl<K: Clone, V: Clone, S: Clone> Clone for HashMap<K, V, S> { fn clone(&self) -> Self { HashMap { all: self.all.clone(), table: self.table.clone(), s: self.s.clone() } } }
impl<K, V, S: Default> Default for HashMap<K, V, S> { fn default() -> Self { Self::with_hasher(S::default()) } }
impl<K: Eq + Hash, V: PartialEq, S: BuildHasher> PartialEq for HashMap<K, V, S> { fn eq(&self, o: &Self) -> bool { self.len() == o.len() && self.iter().all(|(k, v)| o.get(k).is_some_and(|w| *v == *w)) } }
impl<K: Eq + Hash, V: Eq, S: BuildHasher> Eq for HashMap<K, V, S> {}
impl<K: fmt::Debug, V: fmt::Debug, S> fmt::Debug for HashMap<K, V, S> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.debug_map().entries(self.iter()).finish() } }
impl<K: Eq + Hash, V, S: BuildHasher> Extend<(K, V)> for HashMap<K, V, S> { fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, i: I) { for (k, v) in i { self.insert(k, v); } } }
impl<K: Eq + Hash, V, S: BuildHasher + Default> FromIterator<(K, V)> for HashMap<K, V, S> { fn from_iter<I: IntoIterator<Item = (K, V)>>(i: I) -> Self { let mut m = Self::with_hasher(S::default()); m.extend(i); m } }
impl<K: Eq + Hash, V, const N: usize> From<[(K, V); N]> for HashMap<K, V> { fn from(a: [(K, V); N]) -> Self { a.into_iter().collect() } }
impl<K: Eq + Hash + Borrow<Q>, V, Q: Eq + Hash + ?Sized, S: BuildHasher> Index<&Q> for HashMap<K, V, S> { type Output = V; fn index(&self, k: &Q) -> &V { self.get(k).expect("no entry found for key") } }
