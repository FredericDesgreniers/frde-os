//! Whether something to press is still the one it was, after the page was drawn anew.
use alloc::{format, rc::Rc, string::String, vec::Vec};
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

/// What a scene says, to know its things by.
pub(crate) struct Things<'a> {
    scene: &'a Scene,
    words: Vec<(Rect, String)>,
    page: Rc<str>,
}

impl<'a> Things<'a> {
    pub fn of(scene: &'a Scene) -> Things<'a> {
        let words: Vec<_> = scene.words().into_iter().map(|(r, _, text)| (r, text)).collect();
        let mut page = String::new();
        for (_, text) in &words {
            page += text;
            page.push('\n');
        }
        Things { scene, words, page: page.into() }
    }

    pub fn get(&self, i: usize) -> Option<Thing> {
        let hit = self.scene.hits.get(i)?;
        let does = match &hit.target {
            Target::Input { name, .. } => Does::Type(name.clone()),
            Target::Button { action, .. } | Target::Canvas { action, .. } if action["do"] == fos_app::CALL => Does::Call(action.clone()),
            Target::Button { action, .. } | Target::Canvas { action, .. } => Does::Act(action.clone()),
        };
        let mut says = String::new();
        if matches!(does, Does::Call(_)) {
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
        }
        Some(Thing { does, says, page: self.page.clone(), at: (hit.rect.x, hit.rect.y), of: self.scene.hits.len() })
    }

    /// Where this one is now, if it's the same page. Of several that are the same, `nth` says which.
    pub fn find(&self, was: &Thing, nth: usize) -> Option<usize> {
        (0..self.scene.hits.len()).filter(|i| self.get(*i).is_some_and(|t| t.same(was))).nth(nth)
    }
}

impl Thing {
    pub fn same(&self, other: &Thing) -> bool {
        match (&self.does, &other.does) {
            (Does::Call(_), Does::Call(_)) => self.says == other.says,
            (a, b) => a == b,
        }
    }

    /// Whether a press that began on this one may end on it as it is `now`. What an app calls the
    /// same may be about something else once its page has changed, so then it may not. Only a
    /// number may have gone on by itself, such as a clock.
    pub fn still(&self, now: &Thing) -> bool {
        let Does::Call(_) = self.does else { return self.does == now.does };
        let words = |s: &str| s.chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
        // One that was elsewhere on the page didn't go on. It moved.
        let went_on = |a: &str, b: &str| a == b || words(a) == words(b) && self.page.lines().all(|l| l != b);
        self.stayed(now) && self.does == now.does && words(&self.says) == words(&now.says)
            && self.page.lines().count() == now.page.lines().count()
            && self.page.lines().zip(now.page.lines()).all(|(a, b)| went_on(a, b))
    }

    /// Nothing came or went, and in this place there still is one of its kind.
    pub fn stayed(&self, other: &Thing) -> bool {
        let typed = |t: &Thing| matches!(t.does, Does::Type(_));
        (self.at, self.of, typed(self)) == (other.at, other.of, typed(other))
    }

    /// All that tells it from others, as one text. For what an app calls, that is another one as
    /// soon as anything on its page is, and whoever hears the page gets the new one with it.
    pub fn key(&self) -> String {
        match &self.does {
            Does::Call(action) => {
                let page = self.page.bytes().fold(0xcbf2_9ce4_8422_2325, |h: u64, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
                format!("{action} {:?} {page:x}\n{}", self.at, self.says)
            }
            Does::Act(action) => serde_json::to_string(action).unwrap_or_default(),
            Does::Type(name) => name.clone(),
        }
    }
}
