pub mod btree_map;
pub mod btree_set;
pub mod vec_deque;
pub mod hash_map;
pub mod hash_set;
pub mod binary_heap;
pub use btree_map::BTreeMap;
pub use btree_set::BTreeSet;
pub use vec_deque::VecDeque;
pub use hash_map::HashMap;
pub use hash_set::HashSet;
pub use binary_heap::BinaryHeap;
pub use crate::vec::TryReserveError;
pub use crate::ops::Bound;
pub(crate) use crate::hash::RandomState as State;
/// The same maps and sets for the `hashbrown` library, with its way to find a place in them.
pub mod quick {
    pub(crate) use crate::hash::QuickState as State;
    #[path = "../hash_map.fir"] pub mod hash_map;
    #[path = "../hash_set.fir"] pub mod hash_set;
    pub use hash_map::HashMap;
    pub use hash_set::HashSet;
}
