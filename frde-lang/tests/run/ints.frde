// Every operation on whole numbers, with values that a compiler can't know.
use std::hint::black_box;
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        // Interesting values more often than chance has them.
        match self.0 >> 60 {
            0 => 0,
            1 => u64::MAX,
            2 => 1 << (self.0 & 63),
            3 => (1 << (self.0 & 63)) - 1,
            4 => self.0 & 15,
            5 => !(self.0 & 15),
            _ => self.0,
        }
    }
}
fn mix(h: &mut u64, v: u64) {
    *h = (*h ^ v).wrapping_mul(0x100000001b3).rotate_left(5);
}
macro_rules! all {
    ($($t:ident)*) => {$(
        fn $t(r: &mut Rng) -> u64 {
            let mut h = 7u64;
            for _ in 0..3000 {
                let (a, b) = (black_box(r.next() as $t), black_box(r.next() as $t));
                let s = r.next() as u32;
                macro_rules! m { ($e:expr) => { mix(&mut h, ($e) as u64) } }
                macro_rules! o { ($e:expr) => { match $e { Some(x) => { mix(&mut h, 1); m!(x) } None => mix(&mut h, 2) } } }
                m!(a.wrapping_add(b)); m!(a.wrapping_sub(b)); m!(a.wrapping_mul(b)); m!(a & b); m!(a | b); m!(a ^ b); m!(!a);
                m!(a.wrapping_shl(s)); m!(a.wrapping_shr(s)); m!(a.wrapping_neg());
                m!(a.saturating_add(b)); m!(a.saturating_sub(b)); m!(a.saturating_mul(b));
                o!(a.checked_add(b)); o!(a.checked_sub(b)); o!(a.checked_mul(b)); o!(a.checked_div(b)); o!(a.checked_rem(b));
                o!(a.checked_shl(s & 255)); o!(a.checked_shr(s & 127)); o!(a.checked_neg());
                m!(a < b); m!(a <= b); m!(a > b); m!(a >= b); m!(a == b); m!(a != b); m!(a.min(b)); m!(a.max(b));
                m!(a.count_ones()); m!(a.leading_zeros()); m!(a.trailing_zeros()); m!(a.swap_bytes());
                m!(a.rotate_left(s & 31)); m!(a.rotate_right(s & 31)); m!(a.leading_ones()); m!(a.trailing_ones());
                m!(a.wrapping_pow(s & 7)); o!(a.checked_pow(s & 7));
                let (x, y) = a.overflowing_add(b); m!(x); m!(y);
                let (x, y) = a.overflowing_sub(b); m!(x); m!(y);
                let (x, y) = a.overflowing_mul(b); m!(x); m!(y);
                if b != 0 && a.checked_div(b).is_some() { m!(a / b); m!(a % b); m!(a.div_euclid(b)); m!(a.rem_euclid(b)); }
                m!(a / 1); m!(a.wrapping_div(3)); m!(a.wrapping_div(7)); m!(a / 10); m!(a % 10); m!(a / 8); m!(a % 8); m!(a / 100); m!(a % 127);
                m!(a.to_le_bytes()[0]); m!($t::from_be_bytes(a.to_be_bytes())); m!($t::from_le_bytes(a.to_ne_bytes()));
                m!(a as u8); m!(a as i8); m!(a as u16); m!(a as i16); m!(a as u32); m!(a as i32); m!(a as u64); m!(a as i64); m!(a as usize);
                m!((a as f64).to_bits()); m!((a as f32).to_bits()); m!(a as u128 >> 3); m!((a as i128) >> 3);
                m!(a.abs_diff(b));
            }
            h
        }
    )*};
}
all!(u8 i8 u16 i16 u32 i32 u64 i64 usize isize u128 i128);
fn main() {
    let mut r = Rng(0x1234_5678_9abc_def1);
    println!("u8 {:x}", u8(&mut r));
    println!("i8 {:x}", i8(&mut r));
    println!("u16 {:x}", u16(&mut r));
    println!("i16 {:x}", i16(&mut r));
    println!("u32 {:x}", u32(&mut r));
    println!("i32 {:x}", i32(&mut r));
    println!("u64 {:x}", u64(&mut r));
    println!("i64 {:x}", i64(&mut r));
    println!("usize {:x}", usize(&mut r));
    println!("isize {:x}", isize(&mut r));
    println!("u128 {:x}", u128(&mut r));
    println!("i128 {:x}", i128(&mut r));
    println!("{} {} {} {}", u128::MAX, i128::MIN, i64::MIN, u8::MAX);
    println!("{:?} {:?} {:?}", "12".parse::<u8>(), "-129".parse::<i8>().is_err(), "+7".parse::<i64>());
    println!("{:#x} {:#010b} {:o} {:+} {:05} {:<5}| {:>5} {:^7}|", 255, 5, 64, 3, -42, 7, 8, 9);
    // Only the low bits of how far count, also when that is known while compiling.
    let (a, b) = (r.next() | 1, r.next());
    println!("{} {} {}", (a << 8 | b & 255).wrapping_shr(72), a.wrapping_shl(65), (a as i64).wrapping_shr(130));
    println!("{} {}", ((a as u32) << 9 | b as u32 & 511).wrapping_shr(41), ((a as u32) & 0xffff).wrapping_shl(33));
}
