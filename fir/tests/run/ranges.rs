use std::hint::black_box as h;
macro_rules! all { ($($t:ident)*) => { $( {
    let l: Vec<$t> = [0 as $t, 1, 2, 7, 9, 10, 31, 32, 33, 47, 48, 49, 57, 58, 95, 96, 126, 127, $t::MAX, $t::MAX - 1, $t::MIN, $t::MIN + 1, $t::MAX / 2, $t::MAX / 2 + 1].into_iter().chain((1..100).map(|n| (0 as $t).wrapping_sub(n))).collect();
    let mut n = 0u64;
    for x in &l {
        let x = h(*x);
        let mut bit = |b: bool| n = n.rotate_left(1).wrapping_mul(3) ^ b as u64;
        bit(x >= 48 && x <= 57);
        bit(x < 48 || x > 57);
        bit(x > 9 && x < 33);
        bit(x > 9 && x != 10);
        bit(x >= 9 && x < 10);
        bit(x > $t::MAX - 1 || x == $t::MIN);
        bit(x < 32 && x > 47);
        bit(x < 32 || x > 31);
        bit(x != 1 && x != 2);
        bit(x == 1 || x == 2);
        bit(x <= 7 && x != 0);
        bit((x as u64) < 9 && x > 1);
        bit(matches!(x, 0..=7 | 9..=31));
        bit(matches!(x, 32..=126 | $t::MAX));
        if x >= 32 && x <= 96 { bit(x - 32 > 7) } else if x > 96 || x == 2 { bit(x % 2 == 0) }
        let place = |c: $t| (32..=126).contains(&c).then(|| c - 32);
        let y = h(x).wrapping_add(1);
        if let (Some(a), Some(b)) = (if y == 8 { Some(95) } else { place(y) }, place(x)) { bit(a as i32 * 95 + b as i32 > 2000) }
    }
    println!("{} {n:x}", stringify!($t));
} )* } }
fn main() {
    all!(i8 u8 i16 u16 i32 u32 i64 u64 isize usize);
    for c in ['a', 'z', '0', '9', '/', ':', '@', 'Z', '\u{ad}', '\u{200b}', '\u{fe0f}', '\u{1f3fb}'] {
        let c = h(c);
        println!("{} {} {} {}", c.is_ascii_alphanumeric(), c.is_ascii_punctuation(), c.is_control(), matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}'));
    }
}
