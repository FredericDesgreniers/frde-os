//! Blends one picture over another, a few hundred times: rows of 32-bit pixels, which lanes are made for.
fn blend(to: &mut [u32], from: &[u32], alpha: u32) {
    for (t, f) in to.iter_mut().zip(from) {
        let rb = ((*f & 0xff00ff) * alpha + (*t & 0xff00ff) * (256 - alpha)) >> 8 & 0xff00ff;
        let g = ((*f & 0xff00) * alpha + (*t & 0xff00) * (256 - alpha)) >> 8 & 0xff00;
        *t = rb | g;
    }
}
fn main() {
    let mut to: Vec<u32> = (0..1920 * 1080u32).map(|i| i.wrapping_mul(2654435761) >> 8).collect();
    let from: Vec<u32> = to.iter().rev().copied().collect();
    for i in 0..500 { blend(&mut to, &from, i % 257); }
    println!("{:08x}", to.iter().fold(0u32, |a, p| a.rotate_left(5) ^ p));
}
