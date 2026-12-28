//! Whether something to press is still the one it was, after the page was drawn anew.
use alloc::{string::String, vec::Vec};
use fos_ui::{Rect, Scene, Target};
use serde_json::Value;

/// Something to press, as someone saw, heard or held it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Thing {
    does: Does,
    /// The words on it and on its line, and its icon.
    says: String,
    at: (i32, i32),
    /// How many there were on the page.
    of: usize,
}

#[derive(Clone, Debug, PartialEq)]
enum Does {
    Type(String),
    Act(Value),
    /// An app only numbers what can be pressed, and the next number may be another one's tomorrow.
    /// So it's known by what it says.
    Call(Value),
}

/// What a scene says, to know its things by.
pub(crate) struct Things<'a>(&'a Scene, Vec<(Rect, String)>);

impl<'a> Things<'a> {
    pub fn of(scene: &'a Scene) -> Things<'a> {
        Things(scene, scene.words().into_iter().map(|(r, _, text)| (r, text)).collect())
    }

    pub fn get(&self, i: usize) -> Option<Thing> {
        let hit = self.0.hits.get(i)?;
        let does = match &hit.target {
            Target::Input { name, .. } => Does::Type(name.clone()),
            Target::Button { action, .. } | Target::Canvas { action, .. } if action["do"] == fos_app::CALL => Does::Call(action.clone()),
            Target::Button { action, .. } | Target::Canvas { action, .. } => Does::Act(action.clone()),
        };
        let mut says = String::new();
        if matches!(does, Does::Call(_)) {
            let (top, foot) = (hit.rect.y, hit.rect.y + hit.rect.h);
            for (_, text) in self.1.iter().filter(|(r, _)| r.y + r.h / 2 >= top && r.y + r.h / 2 < foot) {
                says += text;
                says.push(' ');
            }
            says += self.0.sign(hit.rect).unwrap_or("");
        }
        Some(Thing { does, says, at: (hit.rect.x, hit.rect.y), of: self.0.hits.len() })
    }

    /// Where this one is now, if it's the same page. Of several that are the same, `nth` says which.
    pub fn find(&self, was: &Thing, nth: usize) -> Option<usize> {
        (0..self.0.hits.len()).filter(|i| self.get(*i).is_some_and(|t| t.same(was))).nth(nth)
    }
}

impl Thing {
    pub fn same(&self, other: &Thing) -> bool {
        match (&self.does, &other.does) {
            (Does::Call(_), Does::Call(_)) => self.says == other.says,
            (a, b) => a == b,
        }
    }

    /// The same, or the same but for a number that goes on by itself, such as a clock beside it.
    pub fn still(&self, other: &Thing) -> bool {
        let words = |t: &Thing| t.says.chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
        self.same(other) || self.stayed(other) && self.does == other.does && words(self) == words(other)
    }

    /// Nothing came or went, and in this place there still is one of its kind.
    pub fn stayed(&self, other: &Thing) -> bool {
        let typed = |t: &Thing| matches!(t.does, Does::Type(_));
        (self.at, self.of, typed(self)) == (other.at, other.of, typed(other))
    }

    /// All that tells it from others, as one text.
    pub fn key(&self) -> String {
        match &self.does {
            Does::Call(_) => self.says.clone(),
            Does::Act(action) => serde_json::to_string(action).unwrap_or_default(),
            Does::Type(name) => name.clone(),
        }
    }
}
