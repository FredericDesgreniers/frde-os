//! Which files something may quote. A file can only be added together with what it was
//! made from itself, because erasing any of those has to take the quote along.
use crate::state::{mark, State, ANY};
use alloc::{collections::BTreeSet, string::String, vec, vec::Vec};
use core::cell::RefCell;

/// More than this is as if it were all files.
const NAMED: usize = 100;

#[derive(Default)]
pub struct Quoted(RefCell<BTreeSet<String>>);

impl Quoted {
    /// A file, or what may become one, and what it was made from.
    pub fn file(&self, s: &State, path: &str) {
        let mut all = self.0.borrow_mut();
        // Its name can be there already, without these.
        all.extend(s.files.get(path).into_iter().flat_map(|f| f.of.iter().cloned()));
        if !all.contains(path) {
            all.insert(path.into());
        }
    }

    /// A name where there's no file now. Only a mark of it stays, because it may be words from one.
    pub fn missing(&self, s: &State, path: &str) {
        self.0.borrow_mut().insert(mark(path));
        // Of a file that is gone, nobody knows what it was made from. Whoever saw it saw that too.
        for t in s.turns.values() {
            if t.seen.iter().any(|p| p == path || p == ANY) && !self.0.borrow().contains(path) {
                self.list(&t.seen);
            }
        }
    }

    /// Any file at all.
    pub fn any(&self) {
        self.0.borrow_mut().insert(ANY.into());
    }

    /// What something else may quote, as it was noted then.
    pub fn list(&self, of: &[String]) {
        self.0.borrow_mut().extend(of.iter().cloned());
    }

    /// The same as another.
    pub fn add(&self, other: &Quoted) {
        self.0.borrow_mut().extend(other.0.borrow().iter().cloned());
    }

    pub fn is_empty(&self) -> bool {
        self.0.borrow().is_empty()
    }

    pub fn clear(&self) {
        self.0.take();
    }

    pub fn take(&self) -> Quoted {
        Quoted(RefCell::new(self.0.take()))
    }

    /// As it's noted in an event. Several are noted as one.
    pub fn noted(&self) -> Vec<String> {
        let all = self.0.borrow();
        if all.len() > NAMED { vec![ANY.into()] } else { all.iter().cloned().collect() }
    }
}
