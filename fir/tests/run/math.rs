fn main() {
    let v = [0.0f64, 1.0, -1.0, 0.5, 0.1, 2.0, 3.7, 10.0, 100.5, 1e-5, 1e5, 12345.678, 1e22, 0.999999, -0.3, 700.0];
    // Compared with some room, because C's versions differ in the last digit.
    let s = |x: f64| if x.is_finite() && x != 0.0 { format!("{:.13e}", x) } else { format!("{x}") };
    for a in v {
        println!("{a} {} {} {} {} {} {} {} {} {} {}", s(a.sin()), s(a.cos()), s(a.tan()), s(a.exp()), s(a.ln()), s(a.log2()), s(a.log10()), s(a.atan()), s(a.asin()), s(a.acos()));
        for b in v { println!("{} {} {}", s(a.powf(b)), s(a.atan2(b)), s(a.hypot(b))); for c in v { print!("{:?} {:?} ", a.mul_add(b, c), (a as f32).mul_add(b as f32, -c as f32)); } }
    }
}
