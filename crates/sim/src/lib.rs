//! Simulated world. Everything is driven by one seed, so any failure replays exactly.
//!
//! Owns: simulated hardware, internet and people, and the tests that check the rules.
//! Never: copies logic from the system, or is used by it.
//! Instead: logic worth testing goes in the library it belongs to, so that the kernel runs it too.
//! Distrusts: nothing, because it only runs in tests.
pub mod disk;
pub mod far;
pub mod looks;
pub mod google;
pub mod model;
pub mod net;
pub mod photo;
pub mod pipe;
pub mod t3;
pub mod tiles;
pub mod world;

/// What a computer offers to install.
pub const EXTENSIONS: &[fos_harness::Extension] = include!("../../../extensions/computer.rs");

/// SplitMix64: tiny, seedable and good enough for tests.
#[derive(Clone, Debug)]
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5851_F42D_4C95_7F2D)
    }
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next() % n }
    }
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }
}
