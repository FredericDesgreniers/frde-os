//! Whether something to press is still the one it was, after the page was drawn anew.
use alloc::{collections::BTreeMap, format, rc::Rc, string::String, vec::Vec};
use core::{cell::OnceCell, ops::Range};
use fos_ui::{Said, Scene, Target, What};
use fos_json::Value;

/// Something to press, as someone saw, heard or held it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Thing {
    does: Does,
    /// Its label and the words on it, or else its icon.
    name: String,
    sign: String,
    /// All that its page says and where, and which of that is on it.
    page: Rc<[Said]>,
    on: Range<usize>,
    at: (i32, i32),
    /// How many there were on the page.
    of: usize,
}

#[derive(Clone, Debug, PartialEq)]
enum Does {
    Type(String),
    Act(Value),
    /// A map by its name, or its buttons.
    Look(String, i32),
    /// An app only numbers what can be pressed, and the next number may be another one's tomorrow.
    /// So it's known by what it and the page around it say, unless the app gave it a `key`.
    Call(Value),
}

/// Without its numbers.
fn wordy(s: &str) -> String {
    s.chars().filter(|c| !c.is_ascii_digit()).collect()
}

/// A number for all that is on a page and where, but for what only counts.
fn known(page: &[Said]) -> u64 {
    let mut seen = BTreeMap::<String, u32>::new();
    page.iter().for_each(|s| *seen.entry(wordy(&s.text)).or_default() += 1);
    let by = |s: &Said| {
        let text = Some(wordy(&s.text)).filter(|w| seen[w] == 1).unwrap_or_else(|| s.text.clone());
        format!("{text} {:?} {:?}\n", s.at, s.what)
    };
    page.iter().flat_map(|s| by(s).into_bytes()).fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

/// What a scene says, to know its things by.
pub(crate) struct Things<'a> {
    scene: &'a Scene,
    page: Rc<[Said]>,
    known: OnceCell<u64>,
    all: OnceCell<Vec<Thing>>,
}

impl<'a> Things<'a> {
    pub fn of(scene: &'a Scene) -> Things<'a> {
        Things { scene, page: scene.says.as_slice().into(), known: OnceCell::new(), all: OnceCell::new() }
    }

    pub fn get(&self, i: usize) -> Option<Thing> {
        let hit = self.scene.hits.get(i)?;
        let does = match &hit.target {
            Target::Input { name, .. } => Does::Type(name.clone()),
            Target::Map { name, .. } => Does::Look(name.clone(), 0),
            Target::Zoom { map, by } => Does::Look(map.clone(), *by),
            Target::Button { action, .. } | Target::Canvas { action, .. } if action["do"] == fos_app::CALL => Does::Call(action.clone()),
            Target::Button { action, .. } | Target::Canvas { action, .. } => Does::Act(action.clone()),
        };
        let on = || self.scene.says[hit.says.clone()].iter();
        let words: Vec<&str> = on().filter(|s| s.what != What::Icon).map(|s| s.text.trim()).collect();
        let sign = on().find(|s| s.what == What::Icon).map_or(String::new(), |s| s.text.clone());
        let name = if words.is_empty() { sign.clone() } else { words.join(" ") };
        // In a box, however far that is scrolled.
        let at = hit.inside.map_or((hit.rect.x, hit.rect.y), |(_, r)| (r.x, r.y));
        Some(Thing { does, name, sign, page: self.page.clone(), on: hit.says.clone(), at, of: self.scene.hits.len() })
    }

    /// All that tells it from others, as one text. For what an app calls, that is another one as
    /// soon as something else on its page is, and whoever hears the page gets the new one with it.
    /// A clock would change it all the time, so a number only counts if there are lines that
    /// differ in nothing else. The only one of its name stays the same, as it does for the focus.
    pub fn key(&self, i: usize) -> Option<String> {
        let thing = self.all().get(i)?;
        let alone = || self.all().iter().filter(|t| t.named() == thing.named()).count() == 1;
        if let Some(key) = thing.vouched().filter(|k| self.all().iter().filter(|t| t.vouched() == Some(k)).count() == 1) {
            return Some(format!("key {key}"));
        }
        Some(match &thing.does {
            Does::Call(_) if alone() => format!("{:?}", thing.named()),
            Does::Call(action) => format!("{action} {:?} {} {:x} {}", thing.at, thing.of, self.known.get_or_init(|| known(&self.page)), thing.name),
            Does::Act(action) => fos_json::to_string(action),
            Does::Type(name) => name.clone(),
            Does::Look(map, by) => format!("{map} {by}"),
        })
    }

    fn all(&self) -> &[Thing] {
        self.all.get_or_init(|| (0..self.scene.hits.len()).filter_map(|i| self.get(i)).collect())
    }

    /// Where this one is now. Whoever is on it presses it next, so if that could be one of
    /// several, it's nowhere.
    pub fn follow(&self, i: usize, new: &Things) -> Option<usize> {
        let was = self.get(i)?;
        let there = new.get(i).filter(|t| t.stayed(&was));
        if there.as_ref().is_some_and(|t| was.still(t)) {
            return Some(i);
        }
        let (then, now) = (self.all(), new.all());
        if let Some(key) = was.vouched() {
            let mut same = (0..now.len()).filter(|i| now[*i].vouched() == Some(key));
            if let (Some(i), None) = (same.next(), same.next()) {
                return Some(i);
            }
        }
        // Of several that do the same, any will do, so stay with the one in the same order.
        if !matches!(was.does, Does::Call(_)) {
            let same = |all: &[Thing]| (0..all.len()).filter(|i| all[*i].does == was.does).collect::<Vec<_>>();
            let (then, now) = (same(then), same(now));
            if !now.is_empty() {
                return now.get(then.iter().position(|j| *j == i)?).copied();
            }
        }
        // The only one of its name stays the same, whatever the page around it says, such as "Next"
        // under a question. Of several, no guess at which one it was is always right.
        let named = |all: &[Thing]| (0..all.len()).filter(|i| all[*i].named() == was.named()).collect::<Vec<_>>();
        let (then_named, now_named) = (named(then), named(now));
        if then_named.len() == 1 && now_named.len() == 1 {
            return Some(now_named[0]);
        }
        // One that stayed where it is can say something else now, such as a switch. But not if
        // others do too, or if it was one of several and its page isn't the same without it.
        there?;
        if (0..then.len()).any(|j| j != i && then[j].named() != now[j].named()) {
            return None;
        }
        let there = &now[i];
        (there.named() != was.named() && (was.around_is_still(there) || then_named.len() == 1 && now.iter().filter(|t| t.named() == there.named()).count() == 1)).then_some(i)
    }

    /// Where to go on if what was at `i` is gone: after the nearest one before it that is still
    /// there, which only has to look like it.
    pub fn after(&self, i: usize, new: &Things) -> usize {
        // What comes before it, and its name. That name is enough if no other has it.
        let only = |things: &Things, name| things.all().iter().filter(|t| t.named() == name).count() == 1;
        let like = |things: &Things, i: usize| {
            let on = |i: usize| &things.scene.hits[i].says;
            let from = i.checked_sub(1).map_or(0, |i| on(i).end).min(on(i).start);
            things.page[from..on(i).end].iter().map(|s| s.text.clone()).collect::<Vec<_>>()
        };
        let there = |j: usize| {
            let (name, was) = (self.all()[j].named(), like(self, j));
            let alone = only(self, name) && only(new, name);
            (0..new.all().len()).find(|n| new.all()[*n].named() == name && (alone || like(new, *n) == was))
        };
        (0..i).rev().take(8).find_map(there).map_or(i.saturating_sub(8), |n| n + 1)
    }
}

/// Whether nothing on a page changed or moved, but for numbers that went on, such as a clock.
fn same(old: &[Said], new: &[Said]) -> bool {
    let pairs = || old.iter().zip(new);
    // What was elsewhere and isn't there now didn't go on. It moved.
    let moved = |b: &Said| pairs().any(|(o, n)| o.text == b.text && n.text != b.text);
    let stayed = |a: &Said, b: &Said| a.text == b.text && a.at.0 == b.at.0;
    // One that got wider can begin further to the left, by no more than that.
    let went_on = |a: &Said, b: &Said| a.text != b.text && wordy(&a.text) == wordy(&b.text) && !moved(b)
        && (a.at.0 - b.at.0).abs() <= (a.rect.w - b.rect.w).abs();
    old.len() == new.len() && pairs().all(|(a, b)| a.what == b.what && a.at.1 == b.at.1 && (stayed(a, b) || went_on(a, b)))
}

impl Thing {
    /// Its name, and whether it's one to type in, which is never the same as one to press.
    fn named(&self) -> (bool, &str) {
        (matches!(self.does, Does::Type(_)), &self.name)
    }

    /// The name by which its app says that it always does the same, whatever the page around it says.
    fn vouched(&self) -> Option<&str> {
        let Does::Call(action) = &self.does else { return None };
        action["key"].as_str().filter(|k| !k.is_empty())
    }

    /// Whether a press that began on this one may end on it as it is `now`. What an app calls the
    /// same may be about something else once its page has changed, so then it may not. Only a
    /// number may have gone on by itself, such as a clock.
    pub fn still(&self, now: &Thing) -> bool {
        let Does::Call(_) = self.does else { return self.does == now.does };
        if self.vouched().is_some() && self.vouched() == now.vouched() {
            return true;
        }
        self.stayed(now) && self.does == now.does && wordy(&self.name) == wordy(&now.name) && self.sign == now.sign && same(&self.page, &now.page)
    }

    /// Whether a page went on by itself all around this one.
    fn around_is_still(&self, now: &Thing) -> bool {
        let around = |t: &Thing| [&t.page[..t.on.start], &t.page[t.on.end..]].concat();
        self.on.start == now.on.start && same(&around(self), &around(now))
    }

    /// Whether a tap that began on this picture or text may end on it. Around those, anything can
    /// change all the time, as in a game.
    pub fn here(&self, now: &Thing) -> bool {
        self.does == now.does && self.stayed(now)
    }

    /// Nothing came or went, and in this place there still is one of its kind.
    fn stayed(&self, other: &Thing) -> bool {
        let typed = |t: &Thing| matches!(t.does, Does::Type(_));
        (self.at, self.of, typed(self)) == (other.at, other.of, typed(other))
    }
}
