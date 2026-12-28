use crate::{Tile, TileId, WORLD};
use alloc::{collections::BTreeMap, vec::Vec};

/// How many tiles are asked for at the same time.
pub const AT_ONCE: usize = 4;
/// Enough for a few cities. What was looked at last stays.
const ROOM: usize = 48 << 20;
/// How far up to look for something to show until a tile is there. Farther away it says nothing useful.
const UP: u8 = 5;
/// How long to wait after a tile didn't come, in milliseconds, and at most.
const WAIT: (u64, u64) = (1000, 30_000);

struct Kept {
    tile: Tile,
    weight: usize,
    used: u64,
}

#[derive(Clone, Copy)]
struct Failed {
    times: u32,
    again: u64,
}

/// The tiles that were read, and which ones to ask for. It's a cache: without it a
/// map only takes longer.
pub struct Atlas {
    kept: BTreeMap<TileId, Kept>,
    weight: usize,
    asked: Vec<TileId>,
    /// What is on the screen.
    wanted: Vec<TileId>,
    failed: BTreeMap<TileId, Failed>,
    /// Counts up with every use, and in milliseconds.
    uses: u64,
    now: u64,
}

impl Default for Atlas {
    fn default() -> Self {
        let mut atlas = Atlas { kept: BTreeMap::new(), weight: 0, asked: Vec::new(), wanted: Vec::new(), failed: BTreeMap::new(), uses: 0, now: 0 };
        if let Ok(world) = Tile::read(WORLD) {
            atlas.keep(TileId::WORLD, world);
        }
        atlas
    }
}

impl Atlas {
    /// What there is for this tile: itself, or else one that it's a part of.
    pub fn best(&mut self, id: TileId) -> Option<(TileId, &Tile)> {
        let found = self.source(id)?;
        self.uses += 1;
        let kept = self.kept.get_mut(&found)?;
        kept.used = self.uses;
        Some((found, &kept.tile))
    }

    /// Which one that is.
    pub fn source(&self, id: TileId) -> Option<TileId> {
        let mut at = Some(id);
        for _ in 0..=UP {
            let id = at?;
            if self.kept.contains_key(&id) {
                return Some(id);
            }
            at = id.above();
        }
        None
    }

    /// Let this many milliseconds pass.
    pub fn pass(&mut self, ms: u64) {
        self.now = self.now.saturating_add(ms);
    }

    /// The next one to ask for, of those that are wanted.
    pub fn next(&mut self, wanted: impl Iterator<Item = TileId>) -> Option<TileId> {
        self.wanted.clear();
        self.wanted.extend(wanted);
        if self.asked.len() >= AT_ONCE {
            return None;
        }
        let id = self.wanted.iter().copied().find(|id| {
            let wait = self.failed.get(id).is_some_and(|f| f.again > self.now);
            id.exists() && !wait && !self.kept.contains_key(id) && !self.asked.contains(id)
        })?;
        self.asked.push(id);
        Some(id)
    }

    /// What came for a tile, or `None` if nothing did. Says whether there is something new to show.
    pub fn put(&mut self, id: TileId, data: Option<&[u8]>) -> bool {
        // Nobody can put in what wasn't asked for.
        let Some(at) = self.asked.iter().position(|a| *a == id) else { return false };
        self.asked.swap_remove(at);
        match data.map(Tile::read) {
            Some(Ok(tile)) => {
                self.failed.remove(&id);
                if self.keep(id, tile) {
                    return true;
                }
                // Asking for it again at once would never end.
                self.failed.insert(id, Failed { times: 1, again: self.now + WAIT.1 });
                false
            }
            _ => {
                let times = self.failed.get(&id).map_or(0, |f| f.times);
                let wait = (WAIT.0 << times.min(10)).min(WAIT.1);
                if self.failed.len() > 1000 {
                    self.failed.clear();
                }
                self.failed.insert(id, Failed { times: times + 1, again: self.now + wait });
                false
            }
        }
    }

    /// Whether tiles were asked for in vain, more than once, and none came since.
    pub fn is_cut_off(&self, mut wanted: impl Iterator<Item = TileId>) -> bool {
        wanted.any(|id| self.failed.get(&id).is_some_and(|f| f.times > 1))
    }

    /// False if there is no room for it beside all that is on the screen.
    fn keep(&mut self, id: TileId, tile: Tile) -> bool {
        self.uses += 1;
        let kept = Kept { weight: tile.weight(), tile, used: self.uses };
        self.weight += kept.weight;
        if let Some(old) = self.kept.insert(id, kept) {
            self.weight -= old.weight;
        }
        while self.weight > ROOM {
            // The world is built in, and this one is about to be shown.
            let old = self.kept.iter().filter(|(k, _)| **k != TileId::WORLD && **k != id && !self.wanted.contains(k)).min_by_key(|(_, k)| k.used);
            let old = old.map_or(id, |(k, _)| *k);
            if let Some(gone) = self.kept.remove(&old) {
                self.weight -= gone.weight;
            }
            if old == id {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(z: u8, x: u32, y: u32) -> TileId {
        TileId { z, x, y }
    }

    #[test]
    fn a_tile_is_asked_for_once_and_again_after_it_failed() {
        let mut a = Atlas::default();
        let want = [id(3, 1, 1), id(3, 2, 1), id(3, 99, 1)];
        let next = |a: &mut Atlas| a.next(want.into_iter());
        assert_eq!([next(&mut a), next(&mut a), next(&mut a)], [Some(want[0]), Some(want[1]), None]);
        assert!(!a.put(want[0], None) && !a.put(want[1], Some(b"not a tile")));
        assert_eq!(next(&mut a), None);
        assert!(!a.is_cut_off(want.into_iter()));
        a.pass(1000);
        assert_eq!(next(&mut a), Some(want[0]));
        a.put(want[0], None);
        assert!(a.is_cut_off(want.into_iter()));
        // Each time it takes longer, but never too long.
        for _ in 0..20 {
            a.pass(30_000);
            assert_eq!(next(&mut a), Some(want[0]));
            a.put(want[0], None);
        }
        a.pass(30_000);
        assert_eq!(next(&mut a), Some(want[0]));
        assert!(a.put(want[0], Some(b"")));
        assert_eq!(a.source(want[0]), Some(want[0]));
        assert!(!a.is_cut_off(want.into_iter()));
        // Nobody asked for this one.
        assert!(!a.put(id(3, 5, 5), Some(b"")));
        assert_eq!(a.source(id(3, 5, 5)), Some(TileId::WORLD));
        assert_eq!(a.source(id(9, 5, 5)), None);
    }

    /// If what is on the screen is too much, some of it stays away instead of being asked for forever.
    #[test]
    fn what_is_on_the_screen_does_not_push_itself_out() {
        let mut a = Atlas::default();
        let all: Vec<TileId> = (0..30).map(|i| id(9, i, 0)).collect();
        let mut asked = 0;
        for _ in 0..200 {
            let Some(id) = a.next(all.iter().copied()) else { break };
            asked += 1;
            // As if each took a tenth of the room.
            a.weight += ROOM / 10;
            if !a.put(id, Some(b"")) {
                a.weight -= ROOM / 10;
            } else if let Some(k) = a.kept.get_mut(&id) {
                k.weight += ROOM / 10;
            }
            assert!(a.weight <= ROOM);
        }
        assert_eq!(asked, 30, "once each");
        assert!((8..=10).contains(&(a.kept.len() - 1)));
        // What is elsewhere makes room.
        a.pass(WAIT.1);
        assert_eq!(a.next([id(9, 100, 0)].into_iter()), Some(id(9, 100, 0)));
        a.weight += ROOM / 10;
        assert!(a.put(id(9, 100, 0), Some(b"")));
    }

    #[test]
    fn only_so_much_is_kept_and_the_world_always() {
        let mut a = Atlas::default();
        for i in 0..100 {
            let weight = ROOM / 10;
            a.keep(id(9, i, 0), Tile::default());
            // As if each were this large.
            let kept = a.kept.get_mut(&id(9, i, 0)).unwrap();
            a.weight += weight - kept.weight;
            kept.weight = weight;
            a.best(id(9, 0, 0));
        }
        assert!(a.kept.len() <= 12 && a.weight <= ROOM + ROOM / 10);
        assert!(a.source(TileId::WORLD).is_some() && a.source(id(9, 0, 0)).is_some() && a.source(id(9, 50, 0)).is_none());
    }
}
