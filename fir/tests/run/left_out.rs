// What a `cfg` leaves out isn't looked at, wherever it is.
#[path = "left_out/other.rs"]
mod other;
fn main() {
    #[cfg(target_arch = "none_like_this")]
    if true {
        use crate::other::missing;
        missing();
    }
    #[cfg(target_arch = "none_like_this")]
    {
        use nowhere::nothing;
        return nothing();
    }
    let n = { use std::cmp::max; max(2, 3) };
    #[cfg(target_arch = "none_like_this")]
    { use nowhere::again; again() }
    println!("{n}");
}
