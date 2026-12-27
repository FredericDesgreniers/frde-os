//! The core of the OS: everything that happens is a command, decided into
//! events, made durable, and only then acted on.
//!
//! ```text
//! command -> check -> decide -> events -> log -> flush -> effects start
//!                                  \-> apply -> state -> screen
//! ```
//!
//! State is a pure function of the events, so a restart replays to exactly
//! where it was. Work in the outside world is an *effect*: its intent is logged
//! before it starts and its result after it ends. An agent is just another
//! source of commands, and may do anything the user can. Every event records who
//! caused it, so a later layer can judge commands before they are performed.
//!
//! Apps are reductions too. Each input an app takes, from anyone, is an event
//! that holds what it changed. Nothing of an app lives anywhere else.
//!
//! Events are kept after the state has moved on, so the past can be looked at,
//! searched and brought back. Old ticks are merged to save space.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod apps;
mod archive;
mod model;
mod past;
mod runtime;
mod state;
mod types;

pub use archive::read_state;
pub use model::{model_request, Reply, INSTRUCTIONS};
pub use past::Hit;
pub use fos_log::history::Moment;
pub use runtime::{Fatal, OpenReport, Outcome, Runtime, Start};
pub use state::{date, Chat, ChatItem, Effect, EffectState, File, Live, Signal, State, Timer, Turn, View, FILES_LISTED};
pub use fos_app::{Input, Press};
pub use types::*;
