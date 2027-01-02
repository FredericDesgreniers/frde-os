//! The cryptography, which stays the Rust that experts wrote and checked. Home-made cryptography
//! isn't safe, and a new compiler is no place to try it either: whether a secret shows in how
//! long something takes depends on every step of the machine code.
//!
//! rustc makes one piece of this (`piece`), and `lib.frde` is how the system, which is written in
//! frde-lang, calls it. What rustc compiles itself, such as `xtask`, uses this file.
//!
//! Owns: secure connections with whoever a certificate names, random numbers, whether a passkey signed something, what a sign-in of this computer's own signs, and blocks of a disk that only a key opens.
//! Never: decides what is sent or when, what a signature is good for, or who gets a key, or has cryptography of its own.
//! Instead: requests are in `net`, what a person approved in `harness`, where a key comes from in the page (`crates/web/page`), and the cryptography comes from rustls and RustCrypto.
//! Distrusts: servers, their certificates, what arrives in their name, keys and signatures, and whoever can write to the disk.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;
pub mod disk;
mod passkey;
mod quantum;
mod signing;
mod tls;
pub use passkey::{hash, is_key, signed};
pub use rustls::ClientConfig;
pub use signing::{new_key, public_point, sign};
pub use tls::{config, Clock, Tls};

pub fn random(to: &mut [u8]) -> bool {
    getrandom::fill(to).is_ok()
}
