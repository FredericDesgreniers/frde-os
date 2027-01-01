//! Reading and showing floats: any, short ones, long ones, and those just at the middle between two.
fn main() {
    let mut s = 0x1234_5678_9ABCu64; let mut h = 0u64;
    let mut next = || { s ^= s << 13; s ^= s >> 7; s ^= s << 17; s };
    for i in 0..60000u64 {
        let v = f64::from_bits(next());
        let t = match i % 8 { 0 => format!("{v}"), 1 => format!("{v:e}"), 2 => format!("{:.30e}", v), 3 => format!("{}.{}e{}", next(), next(), next() % 700) , 4 => format!("{}{}{}e-{}", next(), next(), next(), next() % 400),
            5 => format!("{:.60e}", f64::from_bits(next() >> 12)), 6 => format!("0.{}{}", "0".repeat((next() % 330) as usize), next()), _ => format!("{}", f32::from_bits(next() as u32)) };
        if t.contains("NaN") { continue }
        let (a, b) = (t.parse::<f64>().unwrap().to_bits(), t.parse::<f32>().unwrap().to_bits());
        h = (h ^ a).wrapping_mul(0x100000001b3) ^ b as u64;
        if i % 20000 < 8 { println!("{t} {a:x} {b:x}"); }
    }
    // Just at half, and a little beside it.
    for i in 0..400 { let v = f64::from_bits(next() & !(1 << 63) & !(1 << 62) | 0x3000 << 48); let w = f64::from_bits(v.to_bits() + 1); if !v.is_finite() { continue }
        let half = format!("{:.1100}", v); let up = format!("{:.1100}", w); let _ = up; let t = half.trim_end_matches('0');
        for t in [t.to_string(), format!("{t}00000000000000000000000000000000000000001")] { h = (h ^ t.parse::<f64>().unwrap().to_bits()).wrapping_mul(0x100000001b3) ^ i; h ^= t.parse::<f32>().unwrap().to_bits() as u64; } }
    for t in ["9007199254740993", "9007199254740993.0000000000000000000000000000000000001", "9007199254740992.99999999999999999999999999999999999999", "2.4703282292062327e-324", "2.4703282292062328e-324", "2.47032822920623272088284396434110686182e-324", "1.7976931348623158e308", "1.7976931348623159e308", "4.9e-324", "2.2250738585072011e-308", "3.4028235677973366e38", "3.4028235677973365e38", "7.006492321624085e-46", "16777217", "16777217.00000000000000000000000000000000000000000000001", "1e-400", "1e400"] { println!("{t} {:x} {:x}", t.parse::<f64>().unwrap().to_bits(), t.parse::<f32>().unwrap().to_bits()); }
    println!("{h:x}");
}
