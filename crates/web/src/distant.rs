//! The past, for a tab without the disk. It asks the machine, and the page is
//! drawn once the answers are here.
use fos_harness::{Hit, Moment, Past, State};
use fos_link::{About, Answer};

/// The questions for what is being looked at, with the answers so far.
#[derive(Default)]
pub struct Distant {
    asked: Vec<(About, Option<Answer>)>,
    new: Vec<About>,
}

impl Distant {
    /// Let `look` see what is known. It gets the same questions answered the next time if something was missing.
    pub fn show(&mut self, present: &State, look: impl FnOnce(&mut dyn Past) -> bool) -> bool {
        let found = look(&mut View { all: self, present, missing: false });
        if found {
            self.forget();
        }
        found
    }
    pub fn forget(&mut self) {
        self.asked.clear();
        self.new.clear();
    }
    /// What the machine should be asked now.
    pub fn questions(&mut self) -> Vec<About> {
        std::mem::take(&mut self.new)
    }
    pub fn hear(&mut self, about: About, answer: Answer) {
        if let Some((_, a)) = self.asked.iter_mut().find(|(q, _)| *q == about) {
            *a = Some(answer);
        }
    }
    pub fn asking(&self) -> bool {
        self.asked.iter().any(|(_, a)| a.is_none())
    }
}

struct View<'a> {
    all: &'a mut Distant,
    present: &'a State,
    missing: bool,
}

impl View<'_> {
    fn ask(&mut self, about: About) -> Option<Answer> {
        let known = self.all.asked.iter().find(|(q, _)| *q == about).map(|(_, a)| a.clone());
        let answer = known.unwrap_or_else(|| {
            self.all.asked.push((about.clone(), None));
            self.all.new.push(about);
            None
        });
        self.missing |= answer.is_none();
        answer
    }
}

impl Past for View<'_> {
    fn present(&self) -> &State {
        self.present
    }
    fn past(&mut self, when: Moment) -> Option<State> {
        let about = match when {
            Moment::Event(n) => About::Event(n),
            Moment::Time(at) => About::Time(at),
        };
        let Some(Answer::State(Some(s))) = self.ask(about) else { return None };
        Some(*s)
    }
    fn oldest(&mut self) -> Option<(u64, u64)> {
        let Some(Answer::Oldest(o)) = self.ask(About::Oldest) else { return None };
        o
    }
    fn after(&mut self, n: u64) -> Option<u64> {
        let Some(Answer::After(a)) = self.ask(About::After(n)) else { return None };
        a
    }
    fn find(&mut self, text: &str, before: Option<u64>, most: usize) -> (Vec<Hit>, Option<u64>) {
        let Some(Answer::Found(hits, more)) = self.ask(About::Find { text: text.into(), before, most }) else { return (vec![], None) };
        (hits, more)
    }
    fn waiting(&self) -> bool {
        self.missing
    }
}
