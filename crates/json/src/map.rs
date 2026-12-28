use crate::Value;
use alloc::{boxed::Box, collections::BTreeMap, string::String, vec, vec::Vec};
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
    /// By hash. The low bits hold its place in
    /// the list, which counts from 1, and the ones above are those of its hash. At most a
    /// quarter is in use, and a key is less than `FAR` after where it should be.
    Hashed(Vec<u32>),
    /// Sorted by key. Whoever knows how the hashes are made can choose keys that all
    /// have the same one, and this stays fast then, also for all keys that come after them.
    Sorted(BTreeMap<String, u32>),
}
const FREE: u32 = 0;
const FAR: usize = 128;

fn hash(key: &str) -> u32 {
    // Any two numbers without a pattern.
    const MIX: [u64; 2] = [0x9e37_79b9_7f4a_7c15, 0xd1b5_4a32_d192_ed03];
    let mix = |a: u64, b: u64| {
        let all = u128::from(a ^ MIX[0]) * u128::from(b ^ MIX[1]);
        all as u64 ^ (all >> 64) as u64
    };
    // Two parts that cover all of up to 16 bytes, so that most keys take the same way.
    let b = key.as_bytes();
    let four = |b: &[u8; 4]| u64::from(u32::from_le_bytes(*b));
    let (first, last) = match (b.first_chunk(), b.last_chunk()) {
        (Some(first), Some(last)) => (u64::from_le_bytes(*first), u64::from_le_bytes(*last)),
        _ => match (b.first_chunk(), b.last_chunk()) {
            (Some(first), Some(last)) => (four(first), four(last)),
            _ => (b.iter().fold(0, |all, b| all << 8 | u64::from(*b)), 0),
        },
    };
    let mut h = b.len() as u64;
    if b.len() > 16 {
        // Those before the last eight, and some of these if they aren't whole.
        for eight in b[8..b.len() - 1].as_chunks().0 {
            h = mix(h, u64::from_le_bytes(*eight));
        }
    }
    mix(h.rotate_left(32) ^ first, last) as u32
}

impl Index {
    /// For pairs that have no key twice.
    fn new(all: &[(String, Value)]) -> Index {
        let mut index = Index::empty(all.len());
        for n in 0..all.len() {
            index.add(all, n);
        }
        index
    }

    /// With room for this many.
    fn empty(len: usize) -> Index {
        Index::Hashed(vec![FREE; (len * 4).next_power_of_two()])
    }

    fn sorted(all: &[(String, Value)]) -> Index {
        Index::Sorted(all.iter().zip(0..).map(|((k, _), n)| (k.clone(), n)).collect())
    }

    fn find(&self, all: &[(String, Value)], key: &str) -> Option<usize> {
        match self {
            Index::Hashed(slots) => {
                let h = hash(key);
                for place in places(h, slots.len()) {
                    let slot = slots[place];
                    if slot == FREE {
                        break;
                    }
                    let at = slot & low(slots);
                    if slot - at == h & !low(slots) && all[at as usize - 1].0 == key {
                        return Some(at as usize - 1);
                    }
                }
                None
            }
            Index::Sorted(s) => s.get(key).map(|n| *n as usize),
        }
    }

    /// Add the pair at `n`, whose key isn't there yet.
    fn add(&mut self, all: &[(String, Value)], n: usize) {
        match self {
            Index::Hashed(slots) if slots.len() < 4 * (n + 1) => {
                let mut more = vec![FREE; slots.len() * 2];
                let near = all[..n].iter().zip(1..).all(|((k, _), at)| put(&mut more, hash(k), at));
                *self = if near { Index::Hashed(more) } else { Index::sorted(&all[..n]) };
                self.add(all, n);
            }
            Index::Hashed(slots) => {
                if !put(slots, hash(&all[n].0), n as u32 + 1) {
                    *self = Index::sorted(&all[..=n]);
                }
            }
            Index::Sorted(s) => {
                s.insert(all[n].0.clone(), n as u32);
            }
        }
    }

    /// Forget the pair at `n` with this key, after which all later ones move up.
    fn remove(&mut self, all: &[(String, Value)], key: &str, n: usize) {
        let place = n as u32 + 1;
        match self {
            Index::Hashed(slots) => {
                let (mask, low) = (slots.len() - 1, low(slots));
                if let Some(mut gap) = places(hash(key), slots.len()).find(|at| slots[*at] & low == place) {
                    slots[gap] = FREE;
                    // Nothing may be behind a gap that it was put past.
                    let mut at = (gap + 1) & mask;
                    while slots[at] != FREE {
                        let past = at.wrapping_sub(hash(&all[(slots[at] & low) as usize - 1].0) as usize) & mask;
                        if past >= (at.wrapping_sub(gap) & mask) {
                            slots.swap(gap, at);
                            gap = at;
                        }
                        at = (at + 1) & mask;
                    }
                }
                slots.iter_mut().for_each(|s| *s -= u32::from(*s & low > place));
            }
            Index::Sorted(s) => {
                s.remove(key);
                s.values_mut().for_each(|at| *at -= u32::from(*at > n as u32));
            }
        }
    }
}

/// Where a hash may be, starting where it should be.
fn places(hash: u32, len: usize) -> impl Iterator<Item = usize> {
    let from = hash as usize;
    (from..from + FAR).map(move |n| n & (len - 1))
}

/// The bits that hold a place in the list.
fn low(slots: &[u32]) -> u32 {
    slots.len() as u32 / 2 - 1
}

/// Whether there was a place for it that is near enough.
fn put(slots: &mut [u32], hash: u32, at: u32) -> bool {
    let free = places(hash, slots.len()).find(|place| slots[*place] == FREE);
    if let Some(place) = free {
        slots[place] = hash & !low(slots) | at;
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
        let mut index = Index::empty(all.len());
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
        let mut sorted: Vec<u32> = (0..all.len() as u32).collect();
        // Those with the same key stay in order.
        sorted.sort_by(|a, b| all[*a as usize].0.cmp(&all[*b as usize].0));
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
            index.remove(&self.all, key, n);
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
