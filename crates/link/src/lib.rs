//! What a machine and the screens that show it from elsewhere tell each other:
//! other tabs of a browser, or a browser on another computer.
//!
//! A screen starts from the machine's state and applies the events that follow, so it
//! can draw by itself. What a person does there goes to the machine as a command.
//!
//! Owns: the notes that go both ways, who has joined and on which screen, which past a screen may ask for, and how notes share one wire.
//! Never: changes the state in another way than by giving the harness a command, draws, moves bytes by itself, or decides who may connect.
//! Instead: rules go in `harness`, pictures in `shell`, a screen's own side in `web`, the wire in `kernel`, and whoever passes it on to browsers decides who gets in.
//! Distrusts: everything that a screen says: its notes, its name, the screen it wants, and how much it sends.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod host;
mod past;
mod wire;

pub use host::{carry_out, Host};
pub use past::{About, Answer};
pub use wire::{clean, close, say, Door, Line, Lines, MOST, START};

use alloc::{boxed::Box, string::String, vec::Vec};
use fos_harness::{Command, Event, State};
use fos_json::{FromJson, ToJson, Value};

/// What a machine and its other screens tell each other. In a browser, all tabs hear everything.
#[derive(Debug, ToJson, FromJson)]
#[json(rename_all = "lowercase")]
pub enum Note {
    /// The machine is somewhere else than before, so ask to join. For one tab, or for all.
    Here { tab: Option<String> },
    /// Let me join, on the screen that I had. `seen` is whether anyone can see me.
    Hello { tab: String, screen: Option<u64>, seen: bool },
    Welcome { tab: String, screen: u64, state: Box<State>, saying: Option<String>, durable: bool },
    /// There are too many already.
    Full { tab: String },
    /// What happened after the state had `after` events.
    Events { after: u64, events: Vec<Event>, beat: u64, saying: Option<String> },
    /// Whether anyone can see me. If so, the machine answers with `Heard`.
    Seen { tab: String, seen: bool },
    /// The machine is there. Someone who comes back to a page can't tell otherwise: a connection can die in silence.
    Heard { tab: String },
    Do { tab: String, n: u64, wanted: Wanted },
    /// The machine took what `Do` asked, or says why not.
    Did { tab: String, n: u64, refused: Option<String> },
    /// The past is only on the disk, so the others ask about it.
    Ask { tab: String, about: About },
    Told { tab: String, about: About, answer: Answer },
}

impl Note {
    /// Who says this, if it's something that the machine hears.
    fn from(&self) -> Option<&str> {
        match self {
            Note::Hello { tab, .. } | Note::Seen { tab, .. } | Note::Do { tab, .. } | Note::Ask { tab, .. } => Some(tab),
            Note::Here { .. } | Note::Welcome { .. } | Note::Full { .. } | Note::Events { .. } | Note::Heard { .. } | Note::Did { .. } | Note::Told { .. } => None,
        }
    }
    /// The only one that this is for.
    fn to(&self) -> Option<&str> {
        match self {
            Note::Here { tab } => tab.as_deref(),
            Note::Welcome { tab, .. } | Note::Full { tab } | Note::Heard { tab } | Note::Did { tab, .. } | Note::Told { tab, .. } => Some(tab),
            Note::Events { .. } | Note::Hello { .. } | Note::Seen { .. } | Note::Do { .. } | Note::Ask { .. } => None,
        }
    }
}

/// What a person wants from the machine, as in the shell's `Intent`.
#[derive(Clone, Debug, ToJson, FromJson)]
#[json(rename_all = "lowercase")]
pub enum Wanted {
    User(Command),
    View { name: String, action: Value },
}
