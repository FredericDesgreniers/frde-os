use super::{hash_of, names::SHARDS, Map};
use std::{collections::HashMap, hash::BuildHasherDefault, sync::{atomic::{AtomicU32, Ordering::{Acquire, Release}}, RwLock}};

pub struct Memo<K: 'static, V: 'static>([RwLock<Map<K, V>>; SHARDS]);
impl<K: std::hash::Hash + Eq, V: Clone> Memo<K, V> {
    pub const fn new() -> Memo<K, V> {
        Memo([const { RwLock::new(HashMap::with_hasher(BuildHasherDefault::new())) }; SHARDS])
    }
    pub fn get(&self, k: &K) -> Option<V> {
        self.0[(hash_of(k) >> 17) as usize % SHARDS].read().unwrap().get(k).cloned()
    }
    pub fn put(&self, k: K, v: V) -> V {
        self.0[(hash_of(&k) >> 17) as usize % SHARDS].write().unwrap().entry(k).or_insert(v).clone()
    }
    pub fn take(&self, k: &K) -> Option<V> {
        self.0[(hash_of(k) >> 17) as usize % SHARDS].write().unwrap().remove(k)
    }
    pub fn clear(&self) {
        self.0.iter().for_each(|m| *m.write().unwrap() = Map::default());
    }
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|m| m.read().unwrap().is_empty())
    }
    pub fn get_or_make(&self, k: K, make: impl FnOnce() -> V) -> V {
        if let Some(v) = self.get(&k) {
            return v;
        }
        self.0[(hash_of(&k) >> 17) as usize % SHARDS].write().unwrap().entry(k).or_insert_with(make).clone()
    }
}

static HOW_OFTEN_ANSWERS_CHANGED: AtomicU32 = AtomicU32::new(0);
pub fn answers_can_be_others_from_now_on() {
    HOW_OFTEN_ANSWERS_CHANGED.fetch_add(1, Release);
}
pub fn how_often_answers_changed() -> u32 {
    HOW_OFTEN_ANSWERS_CHANGED.load(Acquire)
}
type Since = u32;
// WHY: for answers that something declared later can change. It has none that are from before that.
pub struct MemoOfNow<K: 'static, V: 'static>([RwLock<(Since, Map<K, V>)>; SHARDS]);
impl<K: std::hash::Hash + Eq, V: Clone> MemoOfNow<K, V> {
    pub const fn new() -> MemoOfNow<K, V> {
        MemoOfNow([const { RwLock::new((0, HashMap::with_hasher(BuildHasherDefault::new()))) }; SHARDS])
    }
    pub fn get(&self, k: &K) -> Option<V> {
        let some = self.0[(hash_of(k) >> 17) as usize % SHARDS].read().unwrap();
        if some.0 == how_often_answers_changed() { some.1.get(k).cloned() } else { None }
    }
    pub fn put(&self, k: K, v: V) -> V {
        let mut some = self.0[(hash_of(&k) >> 17) as usize % SHARDS].write().unwrap();
        let now = how_often_answers_changed();
        if some.0 != now {
            *some = (now, Map::default());
        }
        some.1.entry(k).or_insert(v).clone()
    }
}
