use crate::{write::last_eight, Value};
use alloc::{boxed::Box, string::String, vec, vec::Vec};
use core::{fmt, iter, ops, slice};

/// Up to this many keys, looking at each is faster than anything else.
const FEW: usize = 8;

/// The keys and values of an object, in the order in which they were added.
#[derive(Clone, Default)]
pub struct Map {
    all: Vec<(String, Value)>,
    /// Where each key is, with more than a few.
    index: Option<Box<Index>>,
}

/// Places in the list of all pairs, by key.
#[derive(Clone)]
enum Index {
    /// By hash, with the hash next to the place, which counts from 1. At most half
    /// of it is in use, and a key is less than `FAR` after where it should be.
    Hashed(Vec<(u32, u32)>),
    /// Sorted by key. Whoever knows how the hashes are made can choose keys that all
    /// have the same one, and this stays fast then.
    Sorted(Vec<u32>),
}
const FREE: (u32, u32) = (0, 0);
const FAR: usize = 128;

fn hash(key: &str) -> u32 {
    // Any two numbers without a pattern.
    const MIX: [u64; 2] = [0x9e37_79b9_7f4a_7c15, 0xd1b5_4a32_d192_ed03];
    let mix = |a: u64, b: u64| {
        let all = u128::from(a ^ MIX[0]) * u128::from(b ^ MIX[1]);
        all as u64 ^ (all >> 64) as u64
    };
    let b = key.as_bytes();
    let mut h = b.len() as u64;
    if b.len() > 8 {
        // The last eight are left for the end, with some of these if they aren't whole.
        for eight in b[..b.len() - 1].as_chunks().0 {
            h = mix(h, u64::from_le_bytes(*eight));
        }
    }
    mix(h, last_eight(b)) as u32
}

impl Index {
    /// For pairs that have no key twice.
    fn new(all: &[(String, Value)]) -> Index {
        let mut index = Index::Hashed(vec![FREE; (all.len() * 2).next_power_of_two()]);
        for n in 0..all.len() {
            index.add(all, n);
        }
        index
    }

    fn sorted(all: &[(String, Value)]) -> Vec<u32> {
        let mut sorted: Vec<u32> = (0..all.len() as u32).collect();
        // Those with the same key stay in order.
        sorted.sort_by(|a, b| all[*a as usize].0.cmp(&all[*b as usize].0));
        sorted
    }

    fn find(&self, all: &[(String, Value)], key: &str) -> Option<usize> {
        match self {
            Index::Hashed(slots) => {
                let (h, mask) = (hash(key), slots.len() - 1);
                for n in 0..FAR {
                    let (other, at) = slots[(h as usize + n) & mask];
                    if at == 0 {
                        break;
                    }
                    if other == h && all[at as usize - 1].0 == key {
                        return Some(at as usize - 1);
                    }
                }
                None
            }
            Index::Sorted(s) => s.binary_search_by(|at| (*all[*at as usize].0).cmp(key)).ok().map(|n| s[n] as usize),
        }
    }

    /// Add the pair at `n`, whose key isn't there yet.
    fn add(&mut self, all: &[(String, Value)], n: usize) {
        match self {
            Index::Hashed(slots) if slots.len() < 2 * (n + 1) => {
                let mut more = vec![FREE; slots.len() * 2];
                let known = slots.iter().filter(|s| **s != FREE).all(|s| put(&mut more, *s));
                *self = if known { Index::Hashed(more) } else { Index::Sorted(Index::sorted(&all[..n])) };
                self.add(all, n);
            }
            Index::Hashed(slots) => {
                if !put(slots, (hash(&all[n].0), n as u32 + 1)) {
                    *self = Index::Sorted(Index::sorted(&all[..=n]));
                }
            }
            Index::Sorted(s) => {
                let at = s.partition_point(|at| all[*at as usize].0 < all[n].0);
                s.insert(at, n as u32);
            }
        }
    }

    /// Forget the pair at `n` with this key, after which all later ones move up.
    fn remove(&mut self, key: &str, n: usize) {
        let place = n as u32 + 1;
        match self {
            Index::Hashed(slots) => {
                let mask = slots.len() - 1;
                let start = hash(key) as usize;
                if let Some(mut gap) = (start..start + FAR).map(|at| at & mask).find(|at| slots[*at].1 == place) {
                    slots[gap] = FREE;
                    // Nothing may be behind a gap that it was put past.
                    let mut at = (gap + 1) & mask;
                    while slots[at] != FREE {
                        let past = at.wrapping_sub(slots[at].0 as usize) & mask;
                        if past >= (at.wrapping_sub(gap) & mask) {
                            slots.swap(gap, at);
                            gap = at;
                        }
                        at = (at + 1) & mask;
                    }
                }
                slots.iter_mut().for_each(|s| s.1 -= u32::from(s.1 > place));
            }
            Index::Sorted(s) => {
                s.retain(|at| *at != n as u32);
                s.iter_mut().for_each(|at| *at -= u32::from(*at > n as u32));
            }
        }
    }
}

/// Whether there was a place for it that is near enough.
fn put(slots: &mut [(u32, u32)], it: (u32, u32)) -> bool {
    let mask = slots.len() - 1;
    let free = (0..FAR).map(|n| (it.0 as usize + n) & mask).find(|at| slots[*at] == FREE);
    if let Some(at) = free {
        slots[at] = it;
    }
    free.is_some()
}

type Pair<'a> = fn(&'a (String, Value)) -> (&'a String, &'a Value);
pub type Iter<'a> = iter::Map<slice::Iter<'a, (String, Value)>, Pair<'a>>;
type PairMut<'a> = fn(&'a mut (String, Value)) -> (&'a String, &'a mut Value);
pub type IterMut<'a> = iter::Map<slice::IterMut<'a, (String, Value)>, PairMut<'a>>;

impl Map {
    pub const fn new() -> Map {
        Map { all: Vec::new(), index: None }
    }

    /// Of a key that is there twice, the last value counts, in the first place.
    pub(crate) fn from_pairs(mut all: Vec<(String, Value)>) -> Map {
        if all.len() <= FEW {
            let mut n = 1;
            while n < all.len() {
                if let Some(first) = all[..n].iter().position(|(k, _)| *k == all[n].0) {
                    all[first].1 = all.remove(n).1;
                } else {
                    n += 1;
                }
            }
            return Map { all, index: None };
        }
        let mut index = Index::Hashed(vec![FREE; (all.len() * 2).next_power_of_two()]);
        for n in 0..all.len() {
            if matches!(index, Index::Sorted(_)) || index.find(&all, &all[n].0).is_some() {
                return Map::from_doubles(all);
            }
            index.add(&all, n);
        }
        Map { all, index: Some(Box::new(index)) }
    }

    /// The same when some keys may be there twice, or were made to be slow.
    fn from_doubles(mut all: Vec<(String, Value)>) -> Map {
        let sorted = Index::sorted(&all);
        let mut keep = vec![false; all.len()];
        let groups: Vec<(usize, usize)> =
            sorted.chunk_by(|a, b| all[*a as usize].0 == all[*b as usize].0).map(|g| (g[0] as usize, g[g.len() - 1] as usize)).collect();
        for (first, last) in groups {
            keep[first] = true;
            // The keys are the same, so only the value moves.
            all.swap(first, last);
        }
        let mut keep = keep.into_iter();
        all.retain(|_| keep.next() == Some(true));
        let index = (all.len() > FEW).then(|| Box::new(Index::new(&all)));
        Map { all, index }
    }

    pub fn len(&self) -> usize {
        self.all.len()
    }
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    fn place(&self, key: &str) -> Option<usize> {
        match &self.index {
            None => self.all.iter().position(|(k, _)| k == key),
            Some(index) => index.find(&self.all, key),
        }
    }
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.place(key).map(|n| &self.all[n].1)
    }
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        self.place(key).map(|n| &mut self.all[n].1)
    }
    pub fn contains_key(&self, key: &str) -> bool {
        self.place(key).is_some()
    }

    /// Set a key, which stays where it was if it's there already. Gives what it had.
    pub fn insert(&mut self, key: String, value: Value) -> Option<Value> {
        if let Some(old) = self.get_mut(&key) {
            return Some(core::mem::replace(old, value));
        }
        self.add(key, value);
        None
    }

    /// The value of a key, which is added if it isn't there.
    pub fn get_or_add(&mut self, key: &str) -> &mut Value {
        let n = self.place(key).unwrap_or_else(|| {
            self.add(key.into(), Value::Null);
            self.all.len() - 1
        });
        &mut self.all[n].1
    }

    /// Add a key that isn't there yet.
    fn add(&mut self, key: String, value: Value) {
        self.all.push((key, value));
        match &mut self.index {
            Some(index) => index.add(&self.all, self.all.len() - 1),
            None => self.find_again(),
        }
    }

    fn find_again(&mut self) {
        self.index = (self.all.len() > FEW).then(|| Box::new(Index::new(&self.all)));
    }

    /// The others stay in order.
    pub fn remove(&mut self, key: &str) -> Option<Value> {
        let n = self.place(key)?;
        if let Some(index) = &mut self.index {
            index.remove(key, n);
        }
        let (_, value) = self.all.remove(n);
        if self.all.len() <= FEW {
            self.index = None;
        }
        Some(value)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&String, &mut Value) -> bool) {
        let before = self.all.len();
        self.all.retain_mut(|(k, v)| keep(k, v));
        if self.all.len() != before {
            self.find_again();
        }
    }

    pub fn iter(&self) -> Iter<'_> {
        self.all.iter().map(|(k, v)| (k, v))
    }
    pub fn iter_mut(&mut self) -> IterMut<'_> {
        self.all.iter_mut().map(|(k, v)| (&*k, v))
    }
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &String> + ExactSizeIterator + Clone {
        self.all.iter().map(|(k, _)| k)
    }
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &Value> + ExactSizeIterator + Clone {
        self.all.iter().map(|(_, v)| v)
    }
    pub fn values_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut Value> + ExactSizeIterator {
        self.all.iter_mut().map(|(_, v)| v)
    }
}

/// The order doesn't matter, as everywhere in JSON.
impl PartialEq for Map {
    fn eq(&self, other: &Map) -> bool {
        // Mostly they are in the same order, and then nothing has to be looked for.
        self.len() == other.len()
            && self.all.iter().zip(&other.all).all(|(a, b)| if a.0 == b.0 { a.1 == b.1 } else { other.get(&a.0) == Some(&a.1) })
    }
}
impl Eq for Map {}

impl fmt::Debug for Map {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl ops::Index<&str> for Map {
    type Output = Value;
    fn index(&self, key: &str) -> &Value {
        self.get(key).unwrap_or(&Value::Null)
    }
}

impl FromIterator<(String, Value)> for Map {
    fn from_iter<I: IntoIterator<Item = (String, Value)>>(all: I) -> Map {
        Map::from_pairs(all.into_iter().collect())
    }
}
impl Extend<(String, Value)> for Map {
    fn extend<I: IntoIterator<Item = (String, Value)>>(&mut self, more: I) {
        let mut all = core::mem::take(self).all;
        all.extend(more);
        *self = Map::from_pairs(all);
    }
}
impl IntoIterator for Map {
    type Item = (String, Value);
    type IntoIter = vec::IntoIter<(String, Value)>;
    fn into_iter(self) -> Self::IntoIter {
        self.all.into_iter()
    }
}
impl<'a> IntoIterator for &'a Map {
    type Item = (&'a String, &'a Value);
    type IntoIter = Iter<'a>;
    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}
impl<'a> IntoIterator for &'a mut Map {
    type Item = (&'a String, &'a mut Value);
    type IntoIter = IterMut<'a>;
    fn into_iter(self) -> IterMut<'a> {
        self.iter_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;

    #[test]
    fn keys_made_to_collide_are_sorted_instead() {
        // They all belong in the same place, in any map of up to 8192.
        let bad: Vec<String> = (0..).map(|n| format!("k{n}")).filter(|k| hash(k) % (1 << 14) == 7).take(2 * FAR).collect();
        let good: Vec<String> = (0..3000).map(|n| format!("g{n}")).collect();
        let sorted = |m: &Map| matches!(m.index.as_deref(), Some(Index::Sorted(_)));
        let pairs = |keys: &[String]| keys.iter().map(|k| (k.clone(), Value::from(k.len()))).collect::<Vec<_>>();
        assert!(!sorted(&Map::from_pairs(pairs(&good))));

        let all = [bad.as_slice(), &good].concat();
        let mut one_by_one = Map::new();
        for (k, v) in pairs(&all) {
            assert_eq!(one_by_one.insert(k, v), None);
        }
        let at_once = Map::from_pairs(pairs(&all));
        assert!(sorted(&one_by_one) && sorted(&at_once));
        for mut m in [one_by_one, at_once] {
            assert!(m.keys().eq(&all) && all.iter().all(|k| m[k.as_str()] == k.len()));
            assert_eq!(m.get("k"), None);
            for (n, k) in bad.iter().enumerate() {
                assert!(m.remove(k).is_some() && !m.contains_key(k) && m.len() == all.len() - n - 1);
            }
            assert!(good.iter().all(|k| m.contains_key(k)));
        }
    }
}
