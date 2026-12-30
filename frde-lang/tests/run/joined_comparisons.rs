use std::hint::black_box as h;
#[inline(never)]
fn early(x: u32, y: u32, a: &mut [u32; 3]) {
    let low = x < 2;
    a[low as usize] += 1;
    if h(y) != 7 { if low { if x != 0 { a[2] += 1; return } } }
    a[2] += 100;
}
fn main() {
    let mut a = [0; 3];
    for x in 0..4 { for y in 6..9 { early(h(x), y, &mut a); } }
    println!("{a:?}");
}
