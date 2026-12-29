//! The simulated world without its network, which needs libraries that Fir doesn't compile. Everything else is
//! the same file.
#[path = "../../crates/sim/src/disk.rs"]
pub mod disk;
#[path = "../../crates/sim/src/looks.rs"]
pub mod looks;
#[path = "../../crates/sim/src/google.rs"]
pub mod google;
#[path = "../../crates/sim/src/model.rs"]
pub mod model;
#[path = "../../crates/sim/src/photo.rs"]
pub mod photo;
#[path = "../../crates/sim/src/t3.rs"]
pub mod t3;
#[path = "../../crates/sim/src/tiles.rs"]
pub mod tiles;
#[path = "../../crates/sim/src/world.rs"]
pub mod world;

/// What a computer offers to install.
pub const EXTENSIONS: &[fos_harness::Extension] = include!("../../extensions/computer.rs");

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
