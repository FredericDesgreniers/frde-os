use super::{hash_of, names::SHARDS, Map};
use std::{collections::HashMap, hash::BuildHasherDefault, sync::RwLock};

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
    pub fn get_or_make(&self, k: K, make: impl FnOnce() -> V) -> V {
        if let Some(v) = self.get(&k) {
            return v;
        }
        self.0[(hash_of(&k) >> 17) as usize % SHARDS].write().unwrap().entry(k).or_insert_with(make).clone()
    }
}
