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
//! that holds what it changed. Nothing of an app lives anywhere else. The
//! extensions that a build offers are only code to start from, which an agent may change.
//!
//! Events are kept after the state has moved on, so the past can be looked at,
//! searched and brought back. Old ticks are merged to save space.
//!
//! Owns: commands, events, state, effects, agent turns, what the model is shown, and what is retried.
//! Never: talks to a device or the network, draws, or changes state except by applying an event, reading an older snapshot, or erasing a file for good.
//! Instead: requests go in `effects`, pixels in `ui` and `shell`, the disk format in `log`.
//! Distrusts: commands from the model, apps and views, the results of effects, and what it hears about versions of the system.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod apps;
mod archive;
mod convert;
mod diary;
mod library;
mod model;
mod past;
mod quoted;
mod runtime;
mod state;
mod tools;
mod tour;
mod types;

pub use convert::convert;
pub use diary::{Told, Who};
pub use library::Extension;
pub use model::{model_request, Reply, INSTRUCTIONS, IN_A_PAGE};
pub use past::{Hit, Past};
pub use fos_log::history::Moment;
pub use runtime::{Fatal, OpenReport, Outcome, Runtime, Start};
pub use state::{date, Changed, Chat, ChatItem, Did, Effect, EffectState, Feedback, File, Finished, Live, Screen, Signal, ANY, State, Timer, Turn, View, FILES_LISTED};
pub use fos_app::{Input, Press};
pub use tour::Tour;
pub use types::*;
