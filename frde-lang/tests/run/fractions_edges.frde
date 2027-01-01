use std::hint::black_box as h;
fn main() {
    let l = [0.0f64, -0.0, 1.5, -1.5, 127.9, 128.0, -128.9, -129.0, 255.9, 256.0, 65535.9, 65536.0, -32768.9, -32769.0, 32767.9, 2147483647.0, 2147483647.9, 2147483648.0, -2147483648.9, -2147483649.0, 4294967295.0, 4294967295.9, 4294967296.0, 9.2e18, 9223372036854775807.0, -9223372036854775808.0, 1.8e19, 1.9e19, 1e30, -1e30, f64::INFINITY, f64::NEG_INFINITY, f64::NAN];
    for x in l {
        let x = h(x);
        println!("{x} {} {} {} {} {} {} {} {} {} {}", x as u8, x as i8, x as u16, x as i16, x as u32, x as i32, x as u64, x as i64, x as usize, x as isize);
        let y = x as f32;
        println!("{y} {} {} {} {} {} {} {} {} {}", y as u8, y as i8, y as u16, y as i16, y as u32, y as i32, y as u64, y as i64, y as u128 as u64);
        println!("{:?} {:?} {:?} {:?}", -x, y.abs(), -y, x.abs());
        for z in l {
            let z = h(z); let w = z as f32;
            println!("{:?} {:?} {:?} {:?} {:?}", x.min(z), x.max(z), y.min(w), y.max(w), y.copysign(w));
            println!("{:?} {:?} {:?}", if x < z { x } else { z }, if y > w { w } else { y }, if y <= w { w } else { y });
            println!("{:?}", f32::from_bits((y.to_bits() ^ 0x8000_0000) & w.to_bits() | 1));
            if !z.is_nan() { println!("{:?} {:?}", x.clamp(z.min(3.0), 7.0), y.clamp(-2.0, w.max(-1.0))); }
        }
    }
}
