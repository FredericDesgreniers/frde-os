//! Whether something to press is still the one it was, after the page was drawn anew.
use alloc::{collections::BTreeMap, format, rc::Rc, string::String, vec::Vec};
use core::cell::OnceCell;
use fos_ui::{Rect, Scene, Target};
use serde_json::Value;

/// Something to press, as someone saw, heard or held it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Thing {
    does: Does,
    /// The words on it, on its line and on its card, and its icon.
    says: String,
    /// All that its page says, line by line.
    page: Rc<str>,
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
    words: Vec<(Rect, String)>,
    page: Rc<str>,
    known: OnceCell<u64>,
}

impl<'a> Things<'a> {
    pub fn of(scene: &'a Scene) -> Things<'a> {
        let words: Vec<_> = scene.words().into_iter().map(|(r, _, text)| (r, text)).collect();
        let mut page = String::new();
        for (_, text) in &words {
            page += text;
            page.push('\n');
        }
        Things { scene, words, page: page.into(), known: OnceCell::new() }
    }

    pub fn get(&self, i: usize) -> Option<Thing> {
        let hit = self.scene.hits.get(i)?;
        let does = match &hit.target {
            Target::Input { name, .. } => Does::Type(name.clone()),
            Target::Button { action, .. } | Target::Canvas { action, .. } if action["do"] == fos_app::CALL => Does::Call(action.clone()),
            Target::Button { action, .. } | Target::Canvas { action, .. } => Does::Act(action.clone()),
        };
        let mut says = String::new();
        let line = Rect { x: 0, w: i32::MAX, ..hit.rect };
        let around = |c: &Rect| c.intersect(&hit.rect) == hit.rect;
        let card = self.scene.cards().filter(around).min_by_key(|c| i64::from(c.w) * i64::from(c.h)).unwrap_or_default();
        for part in [hit.rect, line, card] {
            for (_, text) in self.words.iter().filter(|(r, _)| part.contains(r.x + r.w / 2, r.y + r.h / 2)) {
                says += text;
                says.push(' ');
            }
            says.push('\n');
        }
        says += self.scene.sign(hit.rect).unwrap_or("");
        // In a box, however far that is scrolled.
        let at = hit.inside.map_or((hit.rect.x, hit.rect.y), |(_, r)| (r.x, r.y));
        Some(Thing { does, says, page: self.page.clone(), at, of: self.scene.hits.len() })
    }

    /// All that tells it from others, as one text. For what an app calls, that is another one as
    /// soon as something else on its page is, and whoever hears the page gets the new one with it.
    /// A clock would change it all the time, so a number only counts if there are lines that
    /// differ in nothing else.
    pub fn key(&self, i: usize) -> Option<String> {
        let thing = self.get(i)?;
        Some(match &thing.does {
            Does::Call(action) => format!("{action} {:?} {} {:x} {}", thing.at, thing.of, self.known.get_or_init(|| known(&self.page)), thing.sign()),
            Does::Act(action) => serde_json::to_string(action).unwrap_or_default(),
            Does::Type(name) => name.clone(),
        })
    }

    /// Where this one is now. Whoever is on it presses it next, so if that could be one of
    /// several, it's nowhere.
    pub fn follow(&self, i: usize, new: &Things) -> Option<usize> {
        let was = self.get(i)?;
        let there = new.get(i).filter(|t| t.stayed(&was));
        if there.as_ref().is_some_and(|t| was.still(t)) {
            return Some(i);
        }
        let [then, now] = [self, new].map(|t| (0..t.scene.hits.len()).filter_map(|i| t.get(i)).collect::<Vec<_>>());
        let of = |all: &[Thing], like: &dyn Fn(&Thing) -> bool| (0..all.len()).filter(|i| like(&all[*i])).collect::<Vec<_>>();
        // Of several that do the same, any will do, so stay with the one in the same order.
        if !matches!(was.does, Does::Call(_)) {
            let (then, now) = (of(&then, &|t| t.does == was.does), of(&now, &|t| t.does == was.does));
            if !now.is_empty() {
                return now.get(then.iter().position(|j| *j == i)?).copied();
            }
        }
        // By its line, or else by its card, or else by its name alone. Everything around it can
        // change while it's still the one, such as "Next" under a question.
        let typed = |t: &Thing| matches!(t.does, Does::Type(_));
        let only = |all: &[Thing], like: &dyn Fn(&Thing) -> bool| <[usize; 1]>::try_from(of(all, &|t| typed(t) == typed(&was) && like(t))).ok().map(|[i]| i);
        let ways: [&dyn Fn(&Thing) -> bool; 3] = [&|t| t.name() == was.name() && t.line() == was.line(), &|t| t.says == was.says, &|t| t.name() == was.name()];
        if let Some(i) = ways.into_iter().find_map(|like| only(&then, like).and_then(|_| only(&now, like))) {
            return Some(i);
        }
        // One that stayed where it is can say something else now, such as a switch. With the same
        // name, it's another one of those.
        let there = there.filter(|t| t.name() != was.name())?;
        let alone = was.page.lines().count() == there.page.lines().count()
            && was.page.lines().zip(there.page.lines()).all(|(a, b)| a == b || a.trim() == was.name() && b.trim() == there.name());
        (alone || only(&then, ways[2]).is_some() && only(&now, &|t| t.name() == there.name()).is_some()).then_some(i)
    }
}

impl Thing {
    /// The words on it, or else its icon.
    fn name(&self) -> &str {
        let own = self.says.lines().next().unwrap_or("");
        if own.is_empty() { self.sign() } else { own.trim() }
    }
    fn sign(&self) -> &str {
        self.says.lines().nth(3).unwrap_or("")
    }

    /// What is on the same line, with its own words.
    fn line(&self) -> &str {
        self.says.lines().nth(1).unwrap_or("")
    }

    /// Whether a press that began on this one may end on it as it is `now`. What an app calls the
    /// same may be about something else once its page has changed, so then it may not. Only a
    /// number may have gone on by itself, such as a clock.
    pub fn still(&self, now: &Thing) -> bool {
        let Does::Call(_) = self.does else { return self.does == now.does };
        // What was elsewhere on the page and isn't there now didn't go on. It moved.
        let moved = |b: &str| self.page.lines().zip(now.page.lines()).any(|(l, m)| l == b && m != b);
        let went_on = |a: &str, b: &str| a == b || wordy(a) == wordy(b) && !moved(b);
        self.stayed(now) && self.does == now.does && wordy(&self.says) == wordy(&now.says)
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
