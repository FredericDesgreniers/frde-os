//! Turns `ir` into instructions: those of x86-64, or WebAssembly.
//!
//! Owns: which register or place on the stack each value gets, the bytes of each instruction, and what is still open in them until everything has an address.
//! Never: changes what a function does, puts functions together into a program, or knows what a program is made from.
//! Instead: `fast` makes it better before, and whoever has all functions puts them together after.
//! Distrusts: itself: with `sound`, `placed` follows every value through the registers of a function.
pub mod asm;
pub mod emit;
pub mod halves;
#[cfg(feature = "sound")]
mod placed;
pub mod regs;
pub mod web;
use frde_ir::{Blob, Gid};
use std::sync::{atomic::AtomicBool, OnceLock};

/// Whether every function says that it's entered.
pub static MARKS: AtomicBool = AtomicBool::new(false);
pub static ADDRESSES_FIT_IN_31_BITS: AtomicBool = AtomicBool::new(false);
/// What only whoever hands out the numbers can say of one.
pub struct Outer {
    /// It's outside of the program.
    pub foreign: fn(Gid) -> bool,
    /// It tells the line that it's given last.
    pub panics: fn(Gid) -> bool,
    /// A number for these bytes, which never change.
    pub data: fn(Blob) -> Gid,
}
pub static OUTER: OnceLock<Outer> = OnceLock::new();
fn outer() -> Option<&'static Outer> {
    OUTER.get()
}
