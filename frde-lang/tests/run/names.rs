// The first way to a name goes through a module that keeps it to itself, and the second one shows it.
mod numbers {
    mod inner {
        pub const FIVE: u32 = 5;
        pub fn six() -> u32 { FIVE + 1 }
    }
    pub use inner::*;
}
mod user {
    use super::numbers::*;
    pub fn eleven() -> u32 { FIVE + six() }
}
use user::*;
use numbers::*;
fn main() {
    println!("{} {} {}", FIVE, six(), eleven());
}
