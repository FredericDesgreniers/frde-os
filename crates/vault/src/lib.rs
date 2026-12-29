//! The cryptography, which stays the Rust that experts wrote and checked. Home-made cryptography
//! isn't safe, and a new compiler is no place to try it either: whether a secret shows in how
//! long something takes depends on every step of the machine code.
//!
//! rustc makes one piece of this (`piece`), and `lib.frde` is how the system, which is written in
//! frde-lang, calls it. What rustc compiles itself, such as `xtask`, uses this file.
//!
//! Owns: secure connections with whoever a certificate names, and random numbers.
//! Never: decides what is sent or when, or has cryptography of its own.
//! Instead: requests are in `net`, and the cryptography comes from rustls and RustCrypto.
//! Distrusts: servers, their certificates, and what arrives in their name.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;
mod quantum;
mod tls;
pub use rustls::ClientConfig;
pub use tls::{config, Clock, Tls};

/// Random numbers from the processor, or the system that this runs on. False if there are none.
pub fn random(to: &mut [u8]) -> bool {
    getrandom::fill(to).is_ok()
}
