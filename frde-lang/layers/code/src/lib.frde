//! Turns `ir` into instructions: those of x86-64 or ARM, or WebAssembly.
//!
//! Owns: which register or place on the stack each value gets, the bytes of each instruction, and what is still open in them until everything has an address. Also
//! how a function is taken apart into what a list says runs often, and functions for the rest that it calls, which together do what it did.
//! Never: changes what a function does, puts functions together into a program, or knows what a program is made from.
//! Instead: `fast` makes it better before, and whoever has all functions puts them together after.
//! Distrusts: itself: with `sound`, `placed` follows every value through the registers of a function.
pub mod arm;
pub mod asm;
pub mod emit;
pub mod seldom;
#[cfg(feature = "sound")]
mod placed;
pub mod regs;
pub mod web;
use frde_ir::{Blob, Gid};
use std::sync::{atomic::AtomicBool, OnceLock};

pub static EVERY_FUNCTION_MARKS_THAT_IT_WAS_ENTERED: AtomicBool = AtomicBool::new(false);
pub static ADDRESSES_FIT_IN_31_BITS: AtomicBool = AtomicBool::new(false);
pub static FOR_ARM: AtomicBool = AtomicBool::new(false);
fn for_arm() -> bool {
    FOR_ARM.load(std::sync::atomic::Ordering::Relaxed)
}
// WHY: only whoever hands out the numbers can say this of one, and that is no layer that this one knows.
pub struct Outer {
    pub is_outside_of_the_program: fn(Gid) -> bool,
    pub tells_the_line_that_it_is_given_last: fn(Gid) -> bool,
    pub number_for_bytes_that_never_change: fn(Blob) -> Gid,
}
pub static OUTER: OnceLock<Outer> = OnceLock::new();
fn outer() -> Option<&'static Outer> {
    OUTER.get()
}
