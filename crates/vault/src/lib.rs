//! The cryptography, which stays the Rust that experts wrote and checked. Home-made cryptography
//! isn't safe, and a new compiler is no place to try it either: whether a secret shows in how
//! long something takes depends on every step of the machine code.
//!
//! rustc makes one piece of this (`piece`), and `lib.frde` is how the system, which is written in
//! frde-lang, calls it. What rustc compiles itself, such as `xtask`, uses this file.
//!
//! Owns: secure connections with whoever a certificate names, random numbers, and whether a passkey signed something.
//! Never: decides what is sent or when, or what a signature is good for, or has cryptography of its own.
//! Instead: requests are in `net`, what a person approved in `harness`, and the cryptography comes from rustls and RustCrypto.
//! Distrusts: servers, their certificates, what arrives in their name, and keys and signatures.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;
mod passkey;
mod quantum;
mod tls;
pub use passkey::{hash, is_key, signed};
pub use rustls::ClientConfig;
pub use tls::{config, Clock, Tls};

/// Random numbers from the processor, or the system that this runs on. False if there are none.
pub fn random(to: &mut [u8]) -> bool {
    getrandom::fill(to).is_ok()
}
