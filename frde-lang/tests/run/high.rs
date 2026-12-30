// Numbers as large as they can be: the upper half of a product, and what is left after dividing.
#[inline(never)]
fn high(x: u64) -> u128 { if x > u64::MAX - 9 { (x as u128 * x as u128) >> 64 } else { 0 } }
#[inline(never)]
fn some(x: u64, y: u64) -> bool { if x > 1 << 63 && y > 1 << 62 { ((x as u128 * y as u128) >> 64) as u64 > 1 << 61 } else { false } }
#[inline(never)]
fn left(x: u64) -> u64 { x % (1 << 63) }
fn main() {
    println!("{} {}", high(u64::MAX), high(u64::MAX - 9));
    println!("{} {}", some(u64::MAX, u64::MAX), some((1 << 63) + 1, (1 << 62) + 1));
    println!("{} {}", left(u64::MAX), left(1 << 63));
}
