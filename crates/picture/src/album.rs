//! The pictures that were read, and which ones to ask for.
use crate::{fit, shrink::sized, Picture, MOST_KEPT};
use alloc::{collections::{BTreeMap, VecDeque}, string::String, vec::Vec};

/// How many are asked for at the same time.
pub const AT_ONCE: usize = 3;
/// Enough for what is around a few large screens. What was seen last stays.
const ROOM: usize = 48 << 20;
/// How long to wait after one didn't come, in milliseconds, and how often to try.
const WAIT: u64 = 2000;
const TRIES: u32 = 4;
/// One that was in sight this recently, in milliseconds, still is.
const IN_SIGHT: u64 = 1500;
/// How many can wait to be asked for. Of more, those that were passed first are forgotten.
const WAITING: usize = 40;
/// How many sizes and failures to know. It's little for each, but a page could go on forever.
const KNOWN: usize = 2000;

struct Kept {
    picture: Picture,
    /// What it was read for. For less than that, there is no better one in the file.
    room: (i32, i32),
    /// The same in the size that it was last drawn at.
    drawn: Option<Picture>,
    used: u64,
    seen: u64,
}

#[derive(Clone, Copy)]
struct Failed {
    times: u32,
    again: u64,
}

/// It's a cache: without it, pictures only take longer.
#[derive(Default)]
pub struct Album {
    kept: BTreeMap<String, Kept>,
    weight: usize,
    /// How large each is that ever came, so that its place on a page stays the same.
    sizes: BTreeMap<String, (i32, i32)>,
    asked: Vec<(String, (i32, i32))>,
    line: VecDeque<(String, (i32, i32))>,
    failed: BTreeMap<String, Failed>,
    /// When something else is to be seen in the place of each.
    news: BTreeMap<String, u64>,
    version: u64,
    told: u64,
    uses: u64,
    now: u64,
}

impl Kept {
    fn weight(&self) -> usize {
        (self.picture.px.len() + self.drawn.as_ref().map_or(0, |p| p.px.len())) * 4
    }
}

impl Album {
    /// How large the picture from here is, if that is known.
    pub fn size(&self, from: &str) -> Option<(i32, i32)> {
        self.sizes.get(from).copied()
    }

    /// Whether it was asked for in vain, and nothing else came.
    pub fn is_missing(&self, from: &str) -> bool {
        self.failed.contains_key(from) && !self.kept.contains_key(from)
    }

    /// Goes up when there is something else to see in its place.
    pub fn version(&self, from: &str) -> u64 {
        self.news.get(from).copied().unwrap_or(0)
    }

    /// Whether that happened to any since this was asked last.
    pub fn is_news(&mut self) -> bool {
        core::mem::replace(&mut self.told, self.version) != self.version
    }

    /// Let this many milliseconds pass.
    pub fn pass(&mut self, ms: u64) {
        self.now = self.now.saturating_add(ms);
    }

    /// What there is to draw, this large, or smaller if it would be larger than a screen. It's blurred if there is only a smaller one, until the sharper one is here.
    pub fn look(&mut self, from: &str, size: (i32, i32)) -> Option<&Picture> {
        self.uses += 1;
        let kept = self.kept.get_mut(from)?;
        (kept.used, kept.seen) = (self.uses, self.now);
        let is = |p: &Picture| (p.w, p.h) == size;
        if is(&kept.picture) || size.0 as i64 * size.1 as i64 > MOST_KEPT {
            return Some(&kept.picture);
        }
        if !kept.drawn.as_ref().is_some_and(is) {
            self.weight -= kept.weight();
            kept.drawn = Some(sized(&kept.picture, size));
            self.weight += kept.weight();
        }
        kept.drawn.as_ref()
    }

    /// It's in sight or close to that, and this large. Asks for it, unless it's there or was asked for.
    pub fn want(&mut self, from: &str, room: (i32, i32)) {
        let sharp = |k: &Kept| room.0 <= k.room.0 && room.1 <= k.room.1 || {
            let (p, (w, h)) = (&k.picture, fit(k.picture.size, room));
            p.w >= w && p.h >= h
        };
        let same = |(name, _): &(String, (i32, i32))| name == from;
        let there = match self.kept.get_mut(from) {
            Some(k) => {
                k.seen = self.now;
                sharp(k)
            }
            None => false,
        };
        let waits = self.failed.get(from).is_some_and(|f| f.times >= TRIES || f.again > self.now);
        if there || waits || self.asked.iter().any(same) {
            return;
        }
        match self.line.iter_mut().find(|l| same(l)) {
            Some(l) => l.1 = room,
            None => self.line.push_back((from.into(), room)),
        }
        if self.line.len() > WAITING {
            self.line.pop_front();
        }
    }

    /// The next one to ask for. What comes of it goes to `put`.
    pub fn wanted(&mut self) -> Option<String> {
        if self.asked.len() >= AT_ONCE {
            return None;
        }
        // Who scrolls past many first wants to see where they ended up.
        let next = self.line.pop_back()?;
        self.asked.push(next.clone());
        Some(next.0)
    }

    /// The file that came, or `None` if none did.
    pub fn put(&mut self, from: &str, file: Option<&[u8]>) {
        // Nobody can put in what wasn't asked for.
        let Some(at) = self.asked.iter().position(|(name, _)| name == from) else { return };
        let (name, room) = self.asked.swap_remove(at);
        self.version += 1;
        if self.sizes.len() + self.failed.len() + self.news.len() > KNOWN {
            self.sizes.retain(|n, _| self.kept.contains_key(n));
            self.news.retain(|n, _| self.kept.contains_key(n));
            self.failed.clear();
        }
        self.news.insert(name.clone(), self.version);
        match file.map(|f| Picture::read(f, room)) {
            Some(Ok(picture)) => {
                self.failed.remove(&name);
                self.sizes.insert(name.clone(), picture.size);
                if !self.keep(name.clone(), picture, room) {
                    // Asking for it again at once would never end.
                    self.failed.insert(name, Failed { times: 1, again: self.now + 15 * WAIT });
                }
            }
            // The same file will be damaged again.
            Some(Err(_)) => drop(self.failed.insert(name, Failed { times: TRIES, again: 0 })),
            None => {
                let times = self.failed.get(&name).map_or(0, |f| f.times) + 1;
                self.failed.insert(name, Failed { times, again: self.now + (WAIT << times.min(4)) });
            }
        }
    }

    /// False if there is no room for it beside all that is in sight.
    fn keep(&mut self, name: String, picture: Picture, room: (i32, i32)) -> bool {
        self.uses += 1;
        let kept = Kept { picture, room, drawn: None, used: self.uses, seen: self.now };
        self.weight += kept.weight();
        if let Some(old) = self.kept.insert(name.clone(), kept) {
            self.weight -= old.weight();
        }
        while self.weight > ROOM {
            let old = self.kept.iter().filter(|(n, k)| **n != name && k.seen + IN_SIGHT < self.now).min_by_key(|(_, k)| k.used);
            let old = old.map_or(name.clone(), |(n, _)| n.clone());
            if let Some(gone) = self.kept.remove(&old) {
                self.weight -= gone.weight();
            }
            if old == name {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::{format, vec};

    /// The smallest file there is: one dot.
    const DOT: &[u8] = b"GIF89a\x01\0\x01\0\x80\0\0\xff\0\0\0\0\0,\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;";

    #[test]
    fn a_picture_is_asked_for_once_and_a_few_times_more_after_it_failed() {
        let mut a = Album::default();
        a.want("x", (10, 10));
        a.want("x", (20, 20));
        assert_eq!((a.wanted().as_deref(), a.wanted()), (Some("x"), None));
        a.want("x", (20, 20));
        assert_eq!(a.wanted(), None);
        assert!(!a.is_missing("x"));
        let mut asked = 1;
        for _ in 0..1000 {
            a.put("x", None);
            assert!(a.is_missing("x"));
            a.pass(1000);
            a.want("x", (20, 20));
            asked += usize::from(a.wanted().is_some());
        }
        assert_eq!(asked, TRIES as usize);

        // What came is there, and nobody asks again. What nobody asked for doesn't get in.
        a.put("y", Some(DOT));
        assert_eq!(a.look("y", (1, 1)), None);
        a.want("y", (20, 20));
        a.wanted();
        let before = a.version("y");
        a.put("y", Some(DOT));
        assert!(a.look("y", (1, 1)).is_some_and(|p| p.px == [0xff0000]) && a.size("y") == Some((1, 1)) && a.version("y") > before);
        a.want("y", (900, 900));
        assert_eq!(a.wanted(), None);
        // A file that isn't one won't be a better one later.
        a.want("z", (20, 20));
        a.wanted();
        a.put("z", Some(b"<html>"));
        a.pass(1 << 40);
        a.want("z", (20, 20));
        assert!(a.is_missing("z") && a.wanted().is_none());
    }

    #[test]
    fn what_is_in_sight_stays_and_there_is_an_end_to_it() {
        let mut a = Album::default();
        let large = |n: usize| Picture { size: (9999, 9999), w: 1024, h: n as i32, px: vec![0; 1024 * n], solid: true };
        for i in 0..40 {
            assert!(a.keep(format!("{i}"), large(1024), (1024, 1024)));
            a.pass(IN_SIGHT + 1);
            a.want("0", (1, 1));
            assert!(a.weight <= ROOM);
        }
        assert!(a.look("0", (1, 1)).is_some() && a.look("1", (1, 1)).is_none() && a.look("39", (1, 1)).is_some());
        // Too much at once, so the last one has no place.
        let mut b = Album::default();
        let kept = (0..20).filter(|i| b.keep(format!("{i}"), large(1024), (1024, 1024))).count();
        assert_eq!((kept, b.kept.len(), b.weight), (12, 12, ROOM));
        // One that came smaller than its place won't be larger another time.
        b.want("3", (1024, 1024));
        assert_eq!(b.wanted(), None);
        // One that is wanted larger is asked for again, and seen meanwhile.
        b.want("3", (2000, 2000));
        assert_eq!(b.wanted().as_deref(), Some("3"));
        assert!(b.look("3", (1, 1)).is_some());
        for i in 0..3 * KNOWN {
            b.want(&format!("n{i}"), (1, 1));
            b.wanted();
            b.put(&format!("n{i}"), None);
        }
        assert!(b.failed.len() + b.sizes.len() + b.news.len() <= KNOWN + 3);
    }
}
