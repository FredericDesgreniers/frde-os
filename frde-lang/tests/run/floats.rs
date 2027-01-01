use std::hint::black_box;
fn main() {
    let v = [0.0f64, -0.0, 1.0, -1.5, 0.1, 1e300, -1e-300, 3.999, 1e15, 123456789.125, f64::MAX, f64::MIN_POSITIVE, f64::INFINITY, f64::NEG_INFINITY, f64::NAN, 2.5, -2.5, 0.5, 4503599627370497.5];
    let mut h = 0u64;
    let mut m = |x: f64| h = (h ^ if x.is_nan() { 1 } else { x.to_bits() }).wrapping_mul(0x100000001b3).rotate_left(9);
    for a in v {
        let a = black_box(a);
        for b in v {
            let b = black_box(b);
            m(a + b); m(a - b); m(a * b); m(a / b); m(a % b); m(a.min(b)); m(a.max(b)); m(a.copysign(b));
            m((a < b) as u8 as f64); m((a <= b) as u8 as f64); m((a > b) as u8 as f64); m((a >= b) as u8 as f64); m((a == b) as u8 as f64); m((a != b) as u8 as f64);
            m((!(a < b)) as u8 as f64); m(if a < b { 3.0 } else { 4.0 }); m(if a == b { 3.0 } else { 4.0 }); m(if a != b { 3.0 } else { 4.0 });
            m((a as f32 * b as f32) as f64); m((a as f32 / b as f32) as f64);
            m(a.partial_cmp(&b).map_or(9.0, |o| o as i32 as f64)); m(a.total_cmp(&b) as i32 as f64);
        }
        m(a.floor()); m(a.ceil()); m(a.round()); m(a.trunc()); m(a.abs()); m(a.sqrt()); m(-a); m(a.fract()); m(a.signum());
        m(a as i32 as f64); m(a as u8 as f64); m(a as i64 as f64); m(a as u64 as f64); m(a as i8 as f64); m(a as u128 as f64); m(a as f32 as f64);
        m((a as f32).round() as f64); m((a as f32).floor() as f64); m((a as f32) as i16 as f64);
        println!("{a} {a:?} {a:.2} {:?} {:e}", a as f32, a);
    }
    println!("{h:x}");
    for s in ["1", "0.1", "1e10", "-3.25e-7", "nan", "inf", "x", "", ".5", "5.", "179769313486231570000000000000000000000000000000000000000000000000000000", "2.2250738585072011e-308", "9007199254740993", "+1", "-", "+", ".", "e5", "1e", "1e+", "1e+2", "1E5", "1.e2", " 1", "1 ", "1_0", "0x10", "Infinity", "-INF", "+iNf", "infinit", "-NaN", "1e999", "-1e-999", "1\n", "٣", "00012.50"] {
        println!("{s} {:?} {:?}", s.parse::<f64>().ok(), s.parse::<f32>().ok());
    }
    // Whoever sends a long one to a server doesn't keep it from answering others.
    let long = "1".repeat(1 << 20);
    let began = std::time::Instant::now();
    for s in [format!("{long}x"), format!("{long}."), format!(".{long}e"), format!("1e{long}x"), format!("{long}.{long}x")] {
        println!("{} {:?}", s.len(), s.parse::<f64>().is_ok());
    }
    println!("{}", began.elapsed().as_secs() < 10);
    println!("{:8.3}|{:<8.1}|{:+}|{:08.2}", 3.14159, 2.0, 1.5, -1.5);
}
