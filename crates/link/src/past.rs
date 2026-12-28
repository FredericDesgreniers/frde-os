//! The past is only on the machine's disk, so screens elsewhere ask about it.
use alloc::{boxed::Box, string::String, vec::Vec};
use fos_harness::{Hit, Moment, Past, State};
use fos_json::{FromJson, ToJson};

/// A question about the past, as in `Past`.
#[derive(Clone, Debug, PartialEq, ToJson, FromJson)]
#[json(rename_all = "lowercase")]
pub enum About {
    Event(u64),
    Time(u64),
    Oldest,
    After(u64),
    Find { text: String, before: Option<u64>, most: usize },
}

#[derive(Clone, Debug, ToJson, FromJson)]
#[json(rename_all = "lowercase")]
pub enum Answer {
    State(Option<Box<State>>),
    Oldest(Option<(u64, u64)>),
    After(Option<u64>),
    Found(Vec<Hit>, Option<u64>),
}

impl About {
    pub fn answer(&self, all: &mut dyn Past) -> Answer {
        match self {
            About::Event(n) => Answer::State(all.past(Moment::Event(*n)).map(Box::new)),
            About::Time(at) => Answer::State(all.past(Moment::Time(*at)).map(Box::new)),
            About::Oldest => Answer::Oldest(all.oldest()),
            About::After(n) => Answer::After(all.after(*n)),
            About::Find { text, before, most } => {
                let (hits, more) = all.find(text, *before, (*most).min(100));
                Answer::Found(hits, more)
            }
        }
    }
}
