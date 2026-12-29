//! Dividing by numbers that are known, next to what the processor says for ones that aren't.
use std::hint::black_box as b;
macro_rules! t { ($t:ty, $($d:literal)*) => {{
    let mut bad = 0u32; let mut h = 0u64;
    let mut l: Vec<$t> = vec![<$t>::MIN, <$t>::MAX, 0, 1, <$t>::MIN + 1, <$t>::MAX - 1, <$t>::MAX / 2, <$t>::MAX / 2 + 1];
    let mut x = 88172645463325252u64;
    for i in 0..3000u32 { x ^= x << 13; x ^= x >> 7; x ^= x << 17; l.push((x >> (i % 64)) as $t); }
    $( for k in 0..40 { l.push((<$t>::MAX / $d).wrapping_sub(k).wrapping_mul($d)); l.push((<$t>::MAX / $d).wrapping_sub(k).wrapping_mul($d).wrapping_sub(1)); }
       for n in &l { let n = *n; let d: $t = b($d); let (q, r) = (n / $d, n % $d);
        if q != n / d || r != n % d { bad += 1; } h = h.wrapping_mul(31).wrapping_add(q as u64).wrapping_add(r as u64); } )*
    println!("{} {bad} {h}", stringify!($t));
}} }
fn main() {
    t!(u8, 2 3 5 6 7 10 11 100 127 128 129 254 255); t!(i8, 2 3 5 7 10 100 127 -2 -3 -7 -127);
    t!(u16, 3 7 10 255 641 1000 32767 32769 65535); t!(i16, 3 7 10 255 -5 -1000 32767 -32767);
    t!(u32, 3 5 7 9 10 11 25 125 255 625 641 1000 1280 60000 6700417 1000000007 2147483647 2147483649 4294967295);
    t!(i32, 2 3 5 7 9 10 64 125 641 1000 -2 -3 -5 -7 -64 -1000 2147483647 -2147483647 1073741824);
    t!(u64, 3 5 6 7 9 10 11 14 28 100 641 1000 1000000007 6700417 4294967297 9223372036854775807 9223372036854775809 9223372036854775999 18446744073709551615 18446744073709551614 12297829382473034411 86400 1000000000);
    t!(i64, 2 3 5 6 7 9 10 100 641 1000 -2 -3 -7 -10 -1000 9223372036854775807 -9223372036854775807 4611686018427387904 1000000000);
}
