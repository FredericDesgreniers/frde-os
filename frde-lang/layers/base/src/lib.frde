//! What every layer uses: memory, names as numbers, places in the source, errors, and threads.
//!
//! Owns: how memory is handed out, numbers for names, where those that the language itself uses have the same one each time, files and places in them, the list of mistakes, sums that nobody can choose what has, and how work is shared among threads.
//! Never: knows what a name, a place or a number means, or how a program is written.
//! Instead: that is in the layer that made it.
//! Distrusts: nothing. What is read from files is for `syntax` to look at.
//!
//! A compiler ends soon, so it takes memory in big pieces and keeps those until then. What is freed in them is used again, by any
//! thread. What `keep` has is never freed, and what is in `Nodes` is freed all at once.
mod errors;
mod hash;
mod memo;
mod memory;
mod names;
mod sha256;
mod source;
mod threads;
pub use {errors::*, hash::*, memo::*, memory::*, names::*, sha256::*, source::*, threads::*};
