// It's the same as zero for all that compare, and still has its sign.
const OFF: f64 = -0.0;
fn main() {
    println!("{} {} {}", OFF == 0.0, OFF != 0.0, -0.0f32 == 0.0);
    println!("{}", match -0.0f64 { 0.0 => "zero", _ => "no" });
    println!("{} {:?} {}", OFF < 0.0, OFF, OFF.is_sign_negative());
    println!("{} {} {}", 1.0 / OFF, OFF + 0.0, OFF as i32);
}
