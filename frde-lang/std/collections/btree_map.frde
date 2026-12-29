//! A sorted map. It's a list of short sorted lists: finding something is two binary searches, going
//! through it is as fast as through an array, and putting something in moves one short list. The
//! outer list only moves when a short one is full or empty.
use crate::{intrinsics as i, fmt, ops::*, cmp::Ordering, borrow::Borrow, slice, vec, hash::{Hash, Hasher}, mem};
pub struct BTreeMap<K, V> { parts: Vec<Part<K, V>>, len: usize }
/// What is in a part, which is never empty. If the keys are numbers, the first one is here as well, so that finding
/// a part only has to look at the outer list.
#[derive(Clone)]
struct Part<K, V> { first: u64, list: Vec<(K, V)> }
impl<K, V> Part<K, V> { #[inline] fn new(list: Vec<(K, V)>) -> Self { let mut p = Part { first: 0, list }; p.note(); p } #[inline] fn note(&mut self) { if let (true, Some(e)) = (short::<K>(), self.list.first()) { self.first = place(&e.0); } } }
impl<K, V> IntoIterator for Part<K, V> { type Item = (K, V); type IntoIter = vec::IntoIter<(K, V)>; #[inline] fn into_iter(self) -> vec::IntoIter<(K, V)> { self.list.into_iter() } }
impl<K, V> IntoIterator for &Part<K, V> { type Item = &(K, V); type IntoIter = slice::Iter<(K, V)>; #[inline] fn into_iter(self) -> slice::Iter<(K, V)> { self.list.iter() } }
impl<K, V> IntoIterator for &mut Part<K, V> { type Item = &mut (K, V); type IntoIter = slice::IterMut<(K, V)>; #[inline] fn into_iter(self) -> slice::IterMut<(K, V)> { self.list.iter_mut() } }
/// Whether it's a number for which `place` works.
#[inline] fn short<K>() -> bool { unsafe { i::is_number::<K>() && mem::size_of::<K>() <= 8 } }
/// A number that is less for what is less.
#[inline]
fn place<K>(k: &K) -> u64 {
    let id = unsafe { i::type_id::<K>() };
    let is = |other: u64| id == other;
    // SAFETY: it's as large as what is read, and any bytes are such a number.
    unsafe {
        let v = match mem::size_of::<K>() { 1 => *(k as *const K as *const u8) as u64, 2 => *(k as *const K as *const u16) as u64, 4 => *(k as *const K as *const u32) as u64, _ => *(k as *const K as *const u64) };
        if is(i::type_id::<i8>()) || is(i::type_id::<i16>()) || is(i::type_id::<i32>()) || is(i::type_id::<i64>()) || is(i::type_id::<isize>()) { v ^ 1 << (mem::size_of::<K>() * 8 - 1) } else { v }
    }
}
#[derive(Clone, Copy)]
struct At { part: usize, i: usize }
impl<K, V> BTreeMap<K, V> {
    /// How long a part can be. Large values take longer to move than to look at, so there are fewer of them.
    const FULL: usize = if mem::size_of::<(K, V)>() > 128 { 16 } else { 64 };
    #[inline] pub const fn new() -> Self { BTreeMap { parts: Vec::new(), len: 0 } }
    #[inline] pub const fn len(&self) -> usize { self.len }
    #[inline] pub const fn is_empty(&self) -> bool { self.len == 0 }
    pub fn clear(&mut self) { self.parts.clear(); self.len = 0; }
    /// Where it is, or where it should go.
    fn find<Q: Ord + ?Sized>(&self, k: &Q) -> Result<At, At> where K: Borrow<Q> {
        // The last part that starts at or before it. No part is ever empty.
        // SAFETY: if it's the same type it's the same thing.
        let mut p = if short::<K>() && unsafe { i::type_id::<K>() == i::type_id::<Q>() } { let k = place(unsafe { &*(k as *const Q as *const K) }); self.parts.partition_point(|p| p.first <= k) } else { self.parts.partition_point(|p| p.list[0].0.borrow() <= k) };
        if p > 0 { p -= 1; }
        if p == self.parts.len() { return Err(At { part: 0, i: 0 }) }
        match self.parts[p].list.binary_search_by(|e| e.0.borrow().cmp(k)) { Ok(i) => Ok(At { part: p, i }), Err(i) => Err(At { part: p, i }) }
    }
    fn put(&mut self, at: At, k: K, v: V) -> At {
        self.len += 1;
        if self.parts.is_empty() { self.parts.push(Part::new(vec![(k, v)])); return at }
        let mut at = at;
        if self.parts[at.part].list.len() == Self::FULL {
            // What comes in order fills the parts up instead of leaving them half empty.
            let cut = if at.part + 1 == self.parts.len() && at.i == Self::FULL { Self::FULL } else { Self::FULL / 2 };
            let mut half = if cut == Self::FULL { Vec::with_capacity(Self::FULL) } else { let mut h = Vec::with_capacity(Self::FULL); h.append(&mut self.parts[at.part].list.split_off(cut)); h };
            if at.i > cut || cut == Self::FULL { at.i -= cut; half.insert(at.i, (k, v)); self.parts.insert(at.part + 1, Part::new(half)); at.part += 1; return at }
            self.parts.insert(at.part + 1, Part::new(half));
        }
        let part = &mut self.parts[at.part];
        part.list.insert(at.i, (k, v));
        if at.i == 0 { part.note(); }
        at
    }
    fn cut(&mut self, at: At) -> (K, V) {
        self.len -= 1;
        let part = &mut self.parts[at.part];
        let e = part.list.remove(at.i);
        if at.i == 0 { part.note(); }
        let n = part.list.len();
        if n == 0 { self.parts.remove(at.part); } else if n < Self::FULL / 4 && at.part + 1 < self.parts.len() && n + self.parts[at.part + 1].list.len() <= Self::FULL / 2 { let mut next = self.parts.remove(at.part + 1); self.parts[at.part].list.append(&mut next.list); }
        e
    }
    pub fn get<Q: Ord + ?Sized>(&self, k: &Q) -> Option<&V> where K: Borrow<Q> { let at = self.find(k).ok()?; Some(&self.parts[at.part].list[at.i].1) }
    pub fn get_mut<Q: Ord + ?Sized>(&mut self, k: &Q) -> Option<&mut V> where K: Borrow<Q> { let at = self.find(k).ok()?; Some(&mut self.parts[at.part].list[at.i].1) }
    pub fn get_key_value<Q: Ord + ?Sized>(&self, k: &Q) -> Option<(&K, &V)> where K: Borrow<Q> { let at = self.find(k).ok()?; let e = &self.parts[at.part].list[at.i]; Some((&e.0, &e.1)) }
    pub fn contains_key<Q: Ord + ?Sized>(&self, k: &Q) -> bool where K: Borrow<Q> { self.find(k).is_ok() }
    pub fn insert(&mut self, k: K, v: V) -> Option<V> where K: Ord { match self.find(&k) { Ok(at) => Some(mem::replace(&mut self.parts[at.part].list[at.i].1, v)), Err(at) => { self.put(at, k, v); None } } }
    pub fn remove<Q: Ord + ?Sized>(&mut self, k: &Q) -> Option<V> where K: Borrow<Q> { let at = self.find(k).ok()?; Some(self.cut(at).1) }
    pub fn remove_entry<Q: Ord + ?Sized>(&mut self, k: &Q) -> Option<(K, V)> where K: Borrow<Q> { let at = self.find(k).ok()?; Some(self.cut(at)) }
    pub fn entry(&mut self, k: K) -> Entry<K, V> where K: Ord { match self.find(&k) { Ok(at) => Entry::Occupied(OccupiedEntry { m: self, at }), Err(at) => Entry::Vacant(VacantEntry { m: self, at, k }) } }
    pub fn first_key_value(&self) -> Option<(&K, &V)> { self.iter().next() }
    pub fn last_key_value(&self) -> Option<(&K, &V)> { self.iter().next_back() }
    pub fn first_entry(&mut self) -> Option<OccupiedEntry<K, V>> { if self.len == 0 { None } else { Some(OccupiedEntry { m: self, at: At { part: 0, i: 0 } }) } }
    pub fn last_entry(&mut self) -> Option<OccupiedEntry<K, V>> { if self.len == 0 { None } else { let part = self.parts.len() - 1; let i = self.parts[part].list.len() - 1; Some(OccupiedEntry { m: self, at: At { part, i } }) } }
    pub fn pop_first(&mut self) -> Option<(K, V)> { if self.len == 0 { None } else { Some(self.cut(At { part: 0, i: 0 })) } }
    pub fn pop_last(&mut self) -> Option<(K, V)> { if self.len == 0 { None } else { let part = self.parts.len() - 1; let i = self.parts[part].list.len() - 1; Some(self.cut(At { part, i })) } }
    pub fn retain(&mut self, mut f: impl FnMut(&K, &mut V) -> bool) { for p in self.parts.iter_mut() { p.list.retain_mut(|e| f(&e.0, &mut e.1)); p.note(); } self.parts.retain(|p| !p.list.is_empty()); self.len = self.parts.iter().map(|p| p.list.len()).sum(); }
    pub fn append(&mut self, o: &mut Self) where K: Ord { for (k, v) in mem::take(o) { self.insert(k, v); } }
    pub fn split_off<Q: Ord + ?Sized>(&mut self, k: &Q) -> Self where K: Borrow<Q> {
        let at = match self.find(k) { Ok(at) | Err(at) => at };
        if self.parts.is_empty() { return BTreeMap::new() }
        let mut parts = self.parts.split_off(at.part + 1);
        let cut = self.parts[at.part].list.split_off(at.i);
        if !cut.is_empty() { parts.insert(0, Part::new(cut)); }
        if self.parts[at.part].list.is_empty() { self.parts.pop(); }
        let len = parts.iter().map(|p| p.list.len()).sum();
        self.len -= len;
        BTreeMap { parts, len }
    }
    /// Takes out what fits, one at a time, as it's asked for.
    pub fn extract_if<R: RangeBounds<K>, F: FnMut(&K, &mut V) -> bool>(&mut self, r: R, f: F) -> ExtractIf<K, V, R, F> where K: Ord { let at = self.ends(&r).0; ExtractIf { m: self, at, r, f } }
    pub fn iter(&self) -> Iter<K, V> { Iter { front: [].iter(), parts: self.parts.iter(), back: [].iter(), n: self.len } }
    pub fn iter_mut(&mut self) -> IterMut<K, V> { IterMut { front: [].iter_mut(), parts: self.parts.iter_mut(), back: [].iter_mut(), n: self.len } }
    pub fn keys(&self) -> Keys<K, V> { Keys { of: self.iter() } }
    pub fn values(&self) -> Values<K, V> { Values { of: self.iter() } }
    pub fn values_mut(&mut self) -> ValuesMut<K, V> { ValuesMut { of: self.iter_mut() } }
    pub fn into_keys(self) -> crate::iter::Map<IntoIter<K, V>, fn((K, V)) -> K> { self.into_iter().map(|e| e.0) }
    pub fn into_values(self) -> crate::iter::Map<IntoIter<K, V>, fn((K, V)) -> V> { self.into_iter().map(|e| e.1) }
    /// The first that isn't before the start, and the first that is after the end.
    fn ends<Q: Ord + ?Sized>(&self, r: &impl RangeBounds<Q>) -> (At, At) where K: Borrow<Q> {
        let a = match r.start_bound() { Bound::Unbounded => At { part: 0, i: 0 }, Bound::Included(k) => match self.find(k) { Ok(at) | Err(at) => at }, Bound::Excluded(k) => match self.find(k) { Ok(at) => At { part: at.part, i: at.i + 1 }, Err(at) => at } };
        let b = match r.end_bound() { Bound::Unbounded => At { part: self.parts.len(), i: 0 }, Bound::Excluded(k) => match self.find(k) { Ok(at) | Err(at) => at }, Bound::Included(k) => match self.find(k) { Ok(at) => At { part: at.part, i: at.i + 1 }, Err(at) => at } };
        match (r.start_bound(), r.end_bound()) { (Bound::Included(a) | Bound::Excluded(a), Bound::Included(b) | Bound::Excluded(b)) => if a > b { panic!("range start is greater than range end in BTreeMap") }, _ => {} }
        (a, b)
    }
    pub fn range<Q: Ord + ?Sized>(&self, r: impl RangeBounds<Q>) -> Range<K, V> where K: Borrow<Q> {
        let (a, b) = self.ends(&r);
        if self.parts.is_empty() || (a.part, a.i) >= (b.part, b.i) { return Range { front: [].iter(), parts: [].iter(), back: [].iter() } }
        if a.part == b.part { return Range { front: self.parts[a.part].list[a.i..b.i].iter(), parts: [].iter(), back: [].iter() } }
        Range { front: self.parts[a.part].list[a.i..].iter(), parts: self.parts[a.part + 1..b.part].iter(), back: if b.part < self.parts.len() { self.parts[b.part].list[..b.i].iter() } else { [].iter() } }
    }
    pub fn range_mut<Q: Ord + ?Sized>(&mut self, r: impl RangeBounds<Q>) -> RangeMut<K, V> where K: Borrow<Q> {
        let (a, b) = self.ends(&r);
        if self.parts.is_empty() || (a.part, a.i) >= (b.part, b.i) { return RangeMut { front: [].iter_mut(), parts: [].iter_mut(), back: [].iter_mut() } }
        if a.part == b.part { return RangeMut { front: self.parts[a.part].list[a.i..b.i].iter_mut(), parts: [].iter_mut(), back: [].iter_mut() } }
        let (head, tail) = self.parts.split_at_mut(b.part);
        let (first, middle) = head[a.part..].split_first_mut().unwrap();
        RangeMut { front: first.list[a.i..].iter_mut(), parts: middle.iter_mut(), back: match tail.first_mut() { Some(t) => t.list[..b.i].iter_mut(), None => [].iter_mut() } }
    }
}
/// The short lists one after the other, from both ends.
macro_rules! walk {
    ($n:ident $part:ident [$($r:tt)*] ($e:ident => $out:expr) $item:ty, $($count:ident)?) => {
        pub struct $n<K, V> { front: slice::$part<(K, V)>, parts: slice::$part<Part<K, V>>, back: slice::$part<(K, V)>, $($count: usize)? }
        impl<K, V> Iterator for $n<K, V> {
            type Item = $item;
            #[inline]
            fn next(&mut self) -> Option<$item> { loop { if let Some($e) = self.front.next() { $(self.$count = self.$count.wrapping_sub(1);)? return Some($out) } match self.parts.next() { Some(p) => self.front = p.into_iter(), None => return match self.back.next() { Some($e) => { $(self.$count = self.$count.wrapping_sub(1);)? Some($out) } None => None } } } }
            fn size_hint(&self) -> (usize, Option<usize>) { $(return (self.$count, Some(self.$count));)? (0, None) }
        }
        impl<K, V> DoubleEndedIterator for $n<K, V> {
            #[inline]
            fn next_back(&mut self) -> Option<$item> { loop { if let Some($e) = self.back.next_back() { $(self.$count = self.$count.wrapping_sub(1);)? return Some($out) } match self.parts.next_back() { Some(p) => self.back = p.into_iter(), None => return match self.front.next_back() { Some($e) => { $(self.$count = self.$count.wrapping_sub(1);)? Some($out) } None => None } } } }
        }
        $(impl<K, V> ExactSizeIterator for $n<K, V> { fn len(&self) -> usize { self.$count } })?
    };
}
walk!(Iter Iter [&] (e => (&e.0, &e.1)) (&K, &V), n);
walk!(IterMut IterMut [&mut] (e => (&e.0, &mut e.1)) (&K, &mut V), n);
walk!(Range Iter [&] (e => (&e.0, &e.1)) (&K, &V), );
walk!(RangeMut IterMut [&mut] (e => (&e.0, &mut e.1)) (&K, &mut V), );
impl<K, V> Clone for Iter<K, V> { fn clone(&self) -> Self { Iter { front: self.front.clone(), parts: self.parts.clone(), back: self.back.clone(), n: self.n } } }
impl<K, V> Clone for Range<K, V> { fn clone(&self) -> Self { Range { front: self.front.clone(), parts: self.parts.clone(), back: self.back.clone() } } }
macro_rules! one { ($($n:ident $of:ident $i:tt $item:ty;)*) => { $(
    pub struct $n<K, V> { of: $of<K, V> }
    impl<K, V> Iterator for $n<K, V> { type Item = $item; #[inline] fn next(&mut self) -> Option<$item> { match self.of.next() { Some(e) => Some(e.$i), None => None } } fn size_hint(&self) -> (usize, Option<usize>) { self.of.size_hint() } }
    impl<K, V> DoubleEndedIterator for $n<K, V> { #[inline] fn next_back(&mut self) -> Option<$item> { match self.of.next_back() { Some(e) => Some(e.$i), None => None } } }
    impl<K, V> ExactSizeIterator for $n<K, V> {}
)* } }
one! { Keys Iter 0 &K; Values Iter 1 &V; ValuesMut IterMut 1 &mut V; }
impl<K, V> Clone for Keys<K, V> { fn clone(&self) -> Self { Keys { of: self.of.clone() } } }
impl<K: fmt::Debug, V> fmt::Debug for Keys<K, V> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.debug_list().entries(self.clone()).finish() } }
impl<K, V: fmt::Debug> fmt::Debug for Values<K, V> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.debug_list().entries(self.clone()).finish() } }
impl<K, V> Clone for Values<K, V> { fn clone(&self) -> Self { Values { of: self.of.clone() } } }
pub struct IntoIter<K, V> { front: vec::IntoIter<(K, V)>, parts: vec::IntoIter<Part<K, V>>, back: vec::IntoIter<(K, V)>, n: usize }
impl<K, V> Iterator for IntoIter<K, V> { type Item = (K, V); fn next(&mut self) -> Option<(K, V)> { loop { if let Some(e) = self.front.next() { self.n -= 1; return Some(e) } match self.parts.next() { Some(p) => self.front = p.into_iter(), None => { let e = self.back.next()?; self.n -= 1; return Some(e) } } } } fn size_hint(&self) -> (usize, Option<usize>) { (self.n, Some(self.n)) } }
impl<K, V> DoubleEndedIterator for IntoIter<K, V> { fn next_back(&mut self) -> Option<(K, V)> { loop { if let Some(e) = self.back.next_back() { self.n -= 1; return Some(e) } match self.parts.next_back() { Some(p) => self.back = p.into_iter(), None => { let e = self.front.next_back()?; self.n -= 1; return Some(e) } } } } }
impl<K, V> ExactSizeIterator for IntoIter<K, V> {}
impl<K, V> IntoIterator for BTreeMap<K, V> { type Item = (K, V); type IntoIter = IntoIter<K, V>; fn into_iter(self) -> IntoIter<K, V> { IntoIter { front: Vec::new().into_iter(), parts: self.parts.into_iter(), back: Vec::new().into_iter(), n: self.len } } }
impl<K, V> IntoIterator for &BTreeMap<K, V> { type Item = (&K, &V); type IntoIter = Iter<K, V>; fn into_iter(self) -> Iter<K, V> { self.iter() } }
impl<K, V> IntoIterator for &mut BTreeMap<K, V> { type Item = (&K, &mut V); type IntoIter = IterMut<K, V>; fn into_iter(self) -> IterMut<K, V> { self.iter_mut() } }

pub enum Entry<K, V> { Vacant(VacantEntry<K, V>), Occupied(OccupiedEntry<K, V>) }
pub struct VacantEntry<K, V> { m: &mut BTreeMap<K, V>, at: At, k: K }
pub struct OccupiedEntry<K, V> { m: &mut BTreeMap<K, V>, at: At }
impl<K: Ord, V> Entry<K, V> {
    pub fn or_insert(self, v: V) -> &mut V { match self { Entry::Vacant(e) => e.insert(v), Entry::Occupied(e) => e.into_mut() } }
    pub fn or_insert_with(self, f: impl FnOnce() -> V) -> &mut V { match self { Entry::Vacant(e) => e.insert(f()), Entry::Occupied(e) => e.into_mut() } }
    pub fn or_default(self) -> &mut V where V: Default { self.or_insert_with(V::default) }
    pub fn and_modify(self, f: impl FnOnce(&mut V)) -> Self { match self { Entry::Occupied(mut e) => { f(e.get_mut()); Entry::Occupied(e) } e => e } }
    pub fn key(&self) -> &K { match self { Entry::Vacant(e) => &e.k, Entry::Occupied(e) => e.key() } }
}
impl<K, V> VacantEntry<K, V> { pub fn insert(self, v: V) -> &mut V { let at = self.m.put(self.at, self.k, v); &mut self.m.parts[at.part].list[at.i].1 } pub fn key(&self) -> &K { &self.k } pub fn into_key(self) -> K { self.k } }
impl<K, V> OccupiedEntry<K, V> {
    pub fn get(&self) -> &V { &self.m.parts[self.at.part].list[self.at.i].1 }
    pub fn get_mut(&mut self) -> &mut V { &mut self.m.parts[self.at.part].list[self.at.i].1 }
    pub fn into_mut(self) -> &mut V { &mut self.m.parts[self.at.part].list[self.at.i].1 }
    pub fn key(&self) -> &K { &self.m.parts[self.at.part].list[self.at.i].0 }
    pub fn insert(&mut self, v: V) -> V { mem::replace(self.get_mut(), v) }
    pub fn remove(self) -> V { self.m.cut(self.at).1 }
    pub fn remove_entry(self) -> (K, V) { self.m.cut(self.at) }
}
impl<K: Clone, V: Clone> Clone for BTreeMap<K, V> { fn clone(&self) -> Self { BTreeMap { parts: self.parts.clone(), len: self.len } } }
impl<K, V> Default for BTreeMap<K, V> { fn default() -> Self { BTreeMap::new() } }
impl<K: PartialEq, V: PartialEq> PartialEq for BTreeMap<K, V> { fn eq(&self, o: &Self) -> bool { self.len == o.len && self.iter().zip(o).all(|(a, b)| a == b) } }
impl<K: Eq, V: Eq> Eq for BTreeMap<K, V> {}
impl<K: PartialOrd, V: PartialOrd> PartialOrd for BTreeMap<K, V> { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { self.iter().partial_cmp(o.iter()) } }
impl<K: Ord, V: Ord> Ord for BTreeMap<K, V> { fn cmp(&self, o: &Self) -> Ordering { self.iter().cmp(o.iter()) } }
impl<K: Hash, V: Hash> Hash for BTreeMap<K, V> { fn hash<H: Hasher>(&self, h: &mut H) { h.write_usize(self.len); for e in self { e.hash(h) } } }
impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for BTreeMap<K, V> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.debug_map().entries(self.iter()).finish() } }
impl<K: Ord, V> Extend<(K, V)> for BTreeMap<K, V> { fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, i: I) { for (k, v) in i { self.insert(k, v); } } }
impl<K: Ord + Copy, V: Copy> Extend<(&K, &V)> for BTreeMap<K, V> { fn extend<I: IntoIterator<Item = (&K, &V)>>(&mut self, i: I) { for (k, v) in i { self.insert(*k, *v); } } }
impl<K: Ord, V> FromIterator<(K, V)> for BTreeMap<K, V> { fn from_iter<I: IntoIterator<Item = (K, V)>>(i: I) -> Self { let mut m = BTreeMap::new(); m.extend(i); m } }
impl<K: Ord, V, const N: usize> From<[(K, V); N]> for BTreeMap<K, V> { fn from(a: [(K, V); N]) -> Self { a.into_iter().collect() } }
impl<K: Borrow<Q> + Ord, V, Q: Ord + ?Sized> Index<&Q> for BTreeMap<K, V> { type Output = V; fn index(&self, k: &Q) -> &V { self.get(k).expect("no entry found for key") } }
pub struct ExtractIf<K, V, R, F> { m: &mut BTreeMap<K, V>, at: At, r: R, f: F }
impl<K: Ord, V, R: RangeBounds<K>, F: FnMut(&K, &mut V) -> bool> Iterator for ExtractIf<K, V, R, F> {
    type Item = (K, V);
    fn next(&mut self) -> Option<(K, V)> {
        while self.at.part < self.m.parts.len() {
            if self.at.i >= self.m.parts[self.at.part].list.len() { self.at = At { part: self.at.part + 1, i: 0 }; continue }
            let e = &mut self.m.parts[self.at.part].list[self.at.i];
            if !self.r.contains(&e.0) { return None }
            if (self.f)(&e.0, &mut e.1) { return Some(self.m.cut(self.at)) }
            self.at.i += 1;
        }
        None
    }
}
