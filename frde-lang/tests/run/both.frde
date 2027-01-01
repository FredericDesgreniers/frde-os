// A call writes both of its results at once. With too few registers for all of the rest, they once got the same one.
#[inline(never)]
fn two(l: &[u64], k: u64) -> (u64, u64) {
    (l[k as usize % l.len()] + 1000, k + 7)
}
#[inline(never)]
fn more(x: u64) -> u64 {
    x.wrapping_mul(77).rotate_left(9)
}
fn both(l: &[u64], n: u64) -> u64 {
    let mut s = n;
    let [mut a0, mut a1, mut a2, mut a3, mut a4, mut a5, mut a6, mut a7] = [0, 1, 2, 3, 4, 5, 6, 7].map(|i: usize| l[i % l.len()]);
    for k in 0..n {
        let (x, y) = two(l, k);
        s ^= more(y);
        for i in 0..n {
            s = s.rotate_left(1) ^ x.wrapping_mul(i);
        }
        for i in 0..n {
            a0 = a0.wrapping_mul(3) ^ a1.wrapping_add(i);
            a1 = a1.wrapping_mul(3) ^ a2.wrapping_add(i);
            a2 = a2.wrapping_mul(3) ^ a3.wrapping_add(i);
            a3 = a3.wrapping_mul(3) ^ a4.wrapping_add(i);
            a4 = a4.wrapping_mul(3) ^ a5.wrapping_add(i);
            a5 = a5.wrapping_mul(3) ^ a6.wrapping_add(i);
            a6 = a6.wrapping_mul(3) ^ a7.wrapping_add(i);
            a7 = a7.wrapping_mul(3) ^ a0.wrapping_add(i);
        }
        s ^= more(s);
        s = s.wrapping_add(x).rotate_left(3);
        for i in 0..n {
            s = s.rotate_left(1) ^ y.wrapping_mul(i);
        }
    }
    s ^ a0 ^ a1 ^ a2 ^ a3 ^ a4 ^ a5 ^ a6 ^ a7
}
fn main() {
    println!("{}", both(&[3, 20, 37, 54, 71], 3));
}
