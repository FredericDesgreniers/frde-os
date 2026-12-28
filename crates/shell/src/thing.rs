//! Whether something to press is still the one it was, after the page was drawn anew.
use alloc::{collections::BTreeMap, format, rc::Rc, string::String, vec::Vec};
use core::cell::OnceCell;
use fos_ui::{Scene, Target};
use serde_json::Value;

/// Something to press, as someone saw, heard or held it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Thing {
    does: Does,
    /// The words on it, or else its icon.
    name: String,
    sign: &'static str,
    /// All that its page says, line by line, with the names of its icons.
    page: Rc<str>,
    /// Where each of those is.
    places: Rc<[(i32, i32)]>,
    at: (i32, i32),
    /// How many there were on the page.
    of: usize,
}

#[derive(Clone, Debug, PartialEq)]
enum Does {
    Type(String),
    Act(Value),
    /// An app only numbers what can be pressed, and the next number may be another one's tomorrow.
    /// So it's known by what it and the page around it say.
    Call(Value),
}

/// Without its numbers.
fn wordy(s: &str) -> String {
    s.chars().filter(|c| !c.is_ascii_digit()).collect()
}

/// A number for all that is on a page, but for what only counts.
fn known(page: &str) -> u64 {
    let mut seen = BTreeMap::<String, u32>::new();
    page.lines().for_each(|l| *seen.entry(wordy(l)).or_default() += 1);
    let by = |l: &str| Some(wordy(l)).filter(|w| seen[w] == 1).unwrap_or_else(|| l.into()) + "\n";
    page.lines().flat_map(|l| by(l).into_bytes()).fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

/// What a scene says, to know its things by.
pub(crate) struct Things<'a> {
    scene: &'a Scene,
    words: Vec<String>,
    page: Rc<str>,
    places: Rc<[(i32, i32)]>,
    known: OnceCell<u64>,
    all: OnceCell<Vec<Thing>>,
}

impl<'a> Things<'a> {
    pub fn of(scene: &'a Scene) -> Things<'a> {
        let words: Vec<_> = scene.words().into_iter().map(|(_, _, text)| text).collect();
        let mut page = String::new();
        let mut places = Vec::new();
        for (at, said) in scene.says() {
            places.push(at);
            page += said;
            page.push('\n');
        }
        Things { scene, words, page: page.into(), places: places.into(), known: OnceCell::new(), all: OnceCell::new() }
    }

    pub fn get(&self, i: usize) -> Option<Thing> {
        let hit = self.scene.hits.get(i)?;
        let does = match &hit.target {
            Target::Input { name, .. } => Does::Type(name.clone()),
            Target::Button { action, .. } | Target::Canvas { action, .. } if action["do"] == fos_app::CALL => Does::Call(action.clone()),
            Target::Button { action, .. } | Target::Canvas { action, .. } => Does::Act(action.clone()),
        };
        let words: Vec<&str> = self.words[hit.words.clone()].iter().map(|text| text.trim()).collect();
        let sign = hit.sign.unwrap_or("");
        let name = if words.is_empty() { sign.into() } else { words.join(" ") };
        // In a box, however far that is scrolled.
        let at = hit.inside.map_or((hit.rect.x, hit.rect.y), |(_, r)| (r.x, r.y));
        Some(Thing { does, name, sign, page: self.page.clone(), places: self.places.clone(), at, of: self.scene.hits.len() })
    }

    /// All that tells it from others, as one text. For what an app calls, that is another one as
    /// soon as something else on its page is, and whoever hears the page gets the new one with it.
    /// A clock would change it all the time, so a number only counts if there are lines that
    /// differ in nothing else. The only one of its name stays the same, as it does for the focus.
    pub fn key(&self, i: usize) -> Option<String> {
        let thing = self.all().get(i)?;
        let alone = || self.all().iter().filter(|t| t.named() == thing.named()).count() == 1;
        Some(match &thing.does {
            Does::Call(_) if alone() => format!("{:?}", thing.named()),
            Does::Call(action) => format!("{action} {:?} {} {:x} {}", thing.at, thing.of, self.known.get_or_init(|| known(&self.page)), thing.name),
            Does::Act(action) => serde_json::to_string(action).unwrap_or_default(),
            Does::Type(name) => name.clone(),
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
        let then_named = named(then);
        if let ([_], [one]) = (&then_named[..], &named(now)[..]) {
            return Some(*one);
        }
        // One that stayed where it is can say something else now, such as a switch. But not if
        // others do too, or if it was one of several and its page isn't the same without it.
        there?;
        if (0..then.len()).any(|j| j != i && then[j].named() != now[j].named()) {
            return None;
        }
        let there = &now[i];
        let rest = was.page.lines().count() == there.page.lines().count()
            && was.page.lines().zip(there.page.lines()).all(|(a, b)| a == b || a.trim() == was.name && b.trim() == there.name || a == was.sign && b == there.sign);
        (there.named() != was.named() && (rest || then_named.len() == 1 && now.iter().filter(|t| t.named() == there.named()).count() == 1)).then_some(i)
    }

    /// Where to go on if what was at `i` is gone: after the nearest one before it that is still
    /// there, which only has to look like it.
    pub fn after(&self, i: usize, new: &Things) -> usize {
        // What comes before it, and its name. That name is enough if no other has it.
        let only = |things: &Things, name| things.all().iter().filter(|t| t.named() == name).count() == 1;
        let like = |things: &Things, i: usize| {
            let hits = &things.scene.hits;
            let from = i.checked_sub(1).map_or(0, |i| hits[i].words.end).min(hits[i].words.start);
            things.words[from..hits[i].words.end].join("\n")
        };
        let there = |j: usize| {
            let (name, was) = (self.all()[j].named(), like(self, j));
            let alone = only(self, name) && only(new, name);
            (0..new.all().len()).find(|n| new.all()[*n].named() == name && (alone || like(new, *n) == was))
        };
        (0..i).rev().take(8).find_map(there).map_or(i.saturating_sub(8), |n| n + 1)
    }
}

impl Thing {
    /// Its name, and whether it's one to type in, which is never the same as one to press.
    fn named(&self) -> (bool, &str) {
        (matches!(self.does, Does::Type(_)), &self.name)
    }

    /// Whether a press that began on this one may end on it as it is `now`. What an app calls the
    /// same may be about something else once its page has changed, so then it may not. Only a
    /// number may have gone on by itself, such as a clock.
    pub fn still(&self, now: &Thing) -> bool {
        let Does::Call(_) = self.does else { return self.does == now.does };
        // What was elsewhere on the page and isn't there now didn't go on. It moved.
        let moved = |b: &str| self.page.lines().zip(now.page.lines()).any(|(l, m)| l == b && m != b);
        let went_on = |a: &str, b: &str| a == b || wordy(a) == wordy(b) && !moved(b);
        self.stayed(now) && self.does == now.does && wordy(&self.name) == wordy(&now.name) && self.sign == now.sign
            // Another number can be wider, and move what is beside it.
            && (self.page != now.page || self.places == now.places)
            && self.page.lines().count() == now.page.lines().count()
            && self.page.lines().zip(now.page.lines()).all(|(a, b)| went_on(a, b))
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
