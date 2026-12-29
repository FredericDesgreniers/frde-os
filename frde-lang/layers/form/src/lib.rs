//! What the layers in the middle hand to each other: types, what is said of them, and the steps of a body.
//!
//! Owns: the form of these. Each type is there once, so two are the same if they are in the same place.
//! Never: works out a type, looks for an impl, or knows what is declared: it only has numbers for that.
//! Instead: `names` knows what the numbers mean, `types` what a body means, and `lives` how long it lasts.
//! Distrusts: nothing. Whoever makes one of these sees to it that it's right.
pub mod mir;
pub mod ty;
