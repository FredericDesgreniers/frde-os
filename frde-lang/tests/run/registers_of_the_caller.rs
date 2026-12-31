// A step can write registers by itself, also where no value of the function is in them. Whoever called it still finds its own there.
#[cfg(target_arch = "x86_64")]
#[inline(never)]
fn writes_rbx() { std::arch::cpuid(0, 0); }
#[cfg(not(target_arch = "x86_64"))]
fn writes_rbx() {}
#[inline(never)]
fn writes_rsi_and_rdi(to: &mut [u64], from: &[u64]) { to.copy_from_slice(from); }
#[inline(never)]
extern "efiapi" fn as_the_firmware_calls_it(n: u64) -> u64 {
    let (mut to, from) = ([0; 100], [n; 100]);
    writes_rsi_and_rdi(&mut to, &from);
    to[99]
}
fn with_all_registers_in_use(l: &[u64; 12], between: impl Fn(u64) -> u64) -> u64 {
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h, mut i, mut j, mut k, mut m] = *l;
    let mut sum = 0;
    for n in 0..5 {
        sum += between(n);
        (a, b, c, d, e, f, g, h, i, j, k, m) = (b + 1, c ^ n, d + a, e ^ 3, f + n, g ^ a, h + 5, i ^ b, j + c, k ^ 7, m + d, a ^ n);
    }
    [b, c, d, e, f, g, h, i, j, k, m].iter().fold(sum ^ a, |s, x| s.wrapping_mul(31) ^ x)
}
fn main() {
    let l: [u64; 12] = std::hint::black_box(std::array::from_fn(|n| n as u64 * 77));
    println!("{}", with_all_registers_in_use(&l, |n| { writes_rbx(); n }));
    println!("{}", with_all_registers_in_use(&l, |n| as_the_firmware_calls_it(n)));
    println!("{}", with_all_registers_in_use(&l, |n| n));
}
