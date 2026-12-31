use std::hint::black_box as hide;

#[inline(never)]
fn all_the_way_around(x: i32) -> u64 { (x as u32).rotate_left(32) as u64 }
#[inline(never)]
fn by(x: i32, n: u32) -> u64 { (x as u32).rotate_left(n) as u64 }
fn main() {
    let with_ones_above_32_bits: i64 = hide(-5);
    println!("{} {}", all_the_way_around(with_ones_above_32_bits as i32), by(with_ones_above_32_bits as i32, hide(32)));
    println!("{} {}", by(with_ones_above_32_bits as i32, hide(0)), by(with_ones_above_32_bits as i32, hide(33)));
    println!("{} {}", hide(0xfcu8).rotate_left(1), hide(0x8001u16).rotate_right(5));
}
