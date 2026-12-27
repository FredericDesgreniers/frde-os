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
//! Owns: commands, events, state, effects, agent turns, what the model is shown, and what is retried.
//! Never: talks to a device or the network, draws, or changes state except by applying an event or reading an older snapshot.
//! Instead: requests go in `effects`, pixels in `ui` and `shell`, the disk format in `log`.
//! Distrusts: commands from the model, apps and views, and the results of effects.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod apps;
mod model;
mod runtime;
mod state;
mod types;

pub use model::{model_request, Reply, INSTRUCTIONS, IN_A_PAGE};
pub use runtime::{Fatal, OpenReport, Outcome, Runtime, Start};
pub use state::{Chat, ChatItem, Effect, EffectState, File, Live, Screen, Signal, State, Timer, Turn, View};
pub use fos_app::{Input, Press};
pub use types::*;
