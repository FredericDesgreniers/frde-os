//! What floats can do beyond arithmetic, and how they are read and written exactly.
use crate::{math as m, intrinsics as i, fmt, str::FromStr, cmp::Ordering};
macro_rules! floats {
    ($($t:ident $u:ident $s:ident $mant:literal $exp:literal $sqrt:ident $round:ident;)*) => { $(
        impl $t {
            pub const BITS_: u32 = $mant + $exp + 1;
            pub const MANTISSA_DIGITS: u32 = $mant + 1;
            pub const INFINITY: $t = 1.0 / 0.0;
            pub const NEG_INFINITY: $t = -1.0 / 0.0;
            pub const NAN: $t = $t::from_bits(((1 << ($exp + 1)) - 1) << ($mant - 1));
            pub const MAX: $t = $t::from_bits((((1 << $exp) - 1) << $mant) - 1);
            pub const MIN: $t = -$t::MAX;
            pub const MIN_POSITIVE: $t = $t::from_bits(1 << $mant);
            pub const EPSILON: $t = $t::from_bits(((1 << ($exp - 1)) - 1 - $mant) << $mant);
            #[inline] pub const fn to_bits(self) -> $u { unsafe { i::transmute(self) } }
            #[inline] pub const fn from_bits(b: $u) -> $t { unsafe { i::transmute(b) } }
            #[inline] pub const fn is_nan(self) -> bool { self != self }
            #[inline] pub const fn is_infinite(self) -> bool { self == $t::INFINITY || self == $t::NEG_INFINITY }
            #[inline] pub const fn is_finite(self) -> bool { self.abs() < $t::INFINITY }
            #[inline] pub const fn is_normal(self) -> bool { self.is_finite() && self.abs() >= $t::MIN_POSITIVE }
            #[inline] pub const fn is_sign_negative(self) -> bool { self.to_bits() >> ($mant + $exp) != 0 }
            #[inline] pub const fn is_sign_positive(self) -> bool { !self.is_sign_negative() }
            #[inline] pub const fn abs(self) -> $t { $t::from_bits(self.to_bits() & !(1 << ($mant + $exp))) }
            #[inline] pub const fn signum(self) -> $t { if self.is_nan() { self } else if self.is_sign_negative() { -1.0 } else { 1.0 } }
            #[inline] pub const fn copysign(self, o: $t) -> $t { let s = 1 << ($mant + $exp); $t::from_bits(self.to_bits() & !s | o.to_bits() & s) }
            #[inline] pub const fn max(self, o: $t) -> $t { let m = if self > o { self } else { o }; if o.is_nan() { self } else { m } }
            #[inline] pub const fn min(self, o: $t) -> $t { let m = if self < o { self } else { o }; if o.is_nan() { self } else { m } }
            #[inline] pub const fn clamp(self, a: $t, b: $t) -> $t { assert!(a <= b); let mut v = self; if v < a { v = a; } if v > b { v = b; } v }
            #[inline] pub const fn recip(self) -> $t { 1.0 / self }
            #[inline] pub const fn to_degrees(self) -> $t { self * (180.0 / 3.14159265358979323846264338327950288) }
            #[inline] pub const fn to_radians(self) -> $t { self * (3.14159265358979323846264338327950288 / 180.0) }
            #[inline] pub fn sqrt(self) -> $t { unsafe { i::$sqrt(self) } }
            #[inline] pub fn floor(self) -> $t { unsafe { i::$round::<1>(self) } }
            #[inline] pub fn ceil(self) -> $t { unsafe { i::$round::<2>(self) } }
            #[inline] pub fn trunc(self) -> $t { unsafe { i::$round::<3>(self) } }
            #[inline] pub fn round_ties_even(self) -> $t { unsafe { i::$round::<0>(self) } }
            #[inline] pub fn round(self) -> $t { let t = self.trunc(); if (self - t).abs() >= 0.5 { t + (1.0 as $t).copysign(self) } else { t } }
            #[inline] pub fn fract(self) -> $t { self - self.trunc() }
            pub fn powi(self, n: i32) -> $t { let (mut b, mut r, mut k) = (self, 1.0, n.unsigned_abs()); while k > 0 { if k & 1 == 1 { r *= b; } b *= b; k >>= 1; } if n < 0 { 1.0 / r } else { r } }
            pub fn div_euclid(self, o: $t) -> $t { let q = (self / o).trunc(); if self % o < 0.0 { if o > 0.0 { q - 1.0 } else { q + 1.0 } } else { q } }
            pub fn rem_euclid(self, o: $t) -> $t { let r = self % o; if r < 0.0 { r + o.abs() } else { r } }
            pub fn total_cmp(&self, o: &$t) -> Ordering { let f = |v: $t| { let b = v.to_bits() as $s; b ^ ((b >> ($mant + $exp)) as $u >> 1) as $s }; f(*self).cmp(&f(*o)) }
            #[inline] pub const fn to_le_bytes(self) -> [u8; ($mant + $exp + 1) / 8] { self.to_bits().to_le_bytes() }
            #[inline] pub const fn from_le_bytes(b: [u8; ($mant + $exp + 1) / 8]) -> $t { $t::from_bits($u::from_le_bytes(b)) }
            #[inline] pub const fn to_be_bytes(self) -> [u8; ($mant + $exp + 1) / 8] { self.to_bits().to_be_bytes() }
            #[inline] pub const fn from_be_bytes(b: [u8; ($mant + $exp + 1) / 8]) -> $t { $t::from_bits($u::from_be_bytes(b)) }
            /// As a whole number times a power of two.
            fn parts(self) -> (u64, i32) { let b = self.to_bits() as u64; let e = (b >> $mant & ((1 << $exp) - 1)) as i32; let m = b & ((1 << $mant) - 1); let bias = (1 << ($exp - 1)) - 1 + $mant; if e == 0 { (m, 1 - bias) } else { (m | 1 << $mant, e - bias) } }
            /// Writes it in the way that `fmt` asks for.
            pub(crate) fn show(self, f: &mut fmt::Formatter, debug: bool) -> fmt::Result {
                if self.is_nan() { return f.pad_number(true, "", "NaN") }
                let up = !self.is_sign_negative();
                if self.is_infinite() { return f.pad_number(up, "", "inf") }
                let (m, e) = self.parts();
                let mut s = String::new();
                match f.precision() {
                    Some(n) => fixed(m, e, n, &mut s),
                    None => { let (d, p) = if m == 0 { (0, 0) } else { shortest(self.abs() as f64, m, e, m == 1 << $mant && e > 2 - (1 << ($exp - 1)) - $mant, $mant == 23) }; if debug && m != 0 && (p + digits(d) > 16 || p + digits(d) < -3) { scientific(d, p, &mut s) } else { plain(d, p, &mut s); if debug && !s.contains('.') { s.push_str(".0"); } } }
                }
                f.pad_number(up, "", &s)
            }
            pub(crate) fn show_exp(self, f: &mut fmt::Formatter) -> fmt::Result { if self.is_nan() || self.is_infinite() { return fmt::Display::fmt(&self, f); } let (m, e) = self.parts(); if let Some(n) = f.precision() { let mut s = String::new(); exponent(m, e, n, &mut s); return f.pad_number(!self.is_sign_negative(), "", &s) } let (d, p) = if m == 0 { (0, 0) } else { shortest(self.abs() as f64, m, e, m == 1 << $mant && e > 2 - (1 << ($exp - 1)) - $mant, $mant == 23) }; let mut s = String::new(); scientific(d, p, &mut s); f.pad_number(!self.is_sign_negative(), "", &s) }
        }
        impl FromStr for $t {
            type Err = ParseFloatError;
            fn from_str(s: &str) -> Result<$t, ParseFloatError> {
                let (minus, read) = read(s)?;
                let v = match read { Read::Nan => $t::NAN, Read::Inf => $t::INFINITY, Read::Number(d, e) => $t::from_bits(nearest(&d, e, $mant, $exp) as $u) };
                Ok(if minus { -v } else { v })
            }
        }
    )* };
}
floats! { f64 u64 i64 52 11 sqrt64 round64; f32 u32 i32 23 8 sqrt32 round32; }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ParseFloatError { empty: bool }
impl fmt::Display for ParseFloatError { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str(if self.empty { "cannot parse float from empty string" } else { "invalid float literal" }) } }
impl crate::error::Error for ParseFloatError {}

fn digits(mut d: u64) -> i32 { let mut n = 1; while d >= 10 { d /= 10; n += 1; } n }
/// `d` times ten to the `p`, without an exponent.
fn plain(d: u64, p: i32, s: &mut String) {
    let mut b = fmt::Digits::new();
    let t = b.decimal(d);
    let zeros = |s: &mut String, n: i32| s.push_str(&"0".repeat(n as usize));
    if p >= 0 { s.push_str(t); if d != 0 { zeros(s, p); } return }
    let point = t.len() as i32 + p;
    if point > 0 { s.push_str(&t[..point as usize]); s.push('.'); s.push_str(&t[point as usize..]); } else { s.push_str("0."); zeros(s, -point); s.push_str(t); }
}
fn scientific(d: u64, p: i32, s: &mut String) {
    let mut b = fmt::Digits::new();
    let t = b.decimal(d);
    s.push_str(&t[..1]);
    if t.len() > 1 { s.push('.'); s.push_str(&t[1..]); }
    fmt::Write::write_fmt(s, format_args!("e{}", p + t.len() as i32 - 1)).ok();
}

/// A whole number of any size, with the smallest part first.
#[derive(Clone)]
struct Big { w: Vec<u32> }
impl Big {
    fn new(v: u64) -> Big { let mut b = Big { w: vec![v as u32, (v >> 32) as u32] }; b.trim(); b }
    fn trim(&mut self) { while self.w.last() == Some(&0) { self.w.pop(); } }
    fn mul(&mut self, k: u32) { let mut c = 0u64; for w in self.w.iter_mut() { c += *w as u64 * k as u64; *w = c as u32; c >>= 32; } if c > 0 { self.w.push(c as u32); } }
    fn add(&mut self, k: u32) { let mut c = k as u64; for w in self.w.iter_mut() { c += *w as u64; *w = c as u32; c >>= 32; if c == 0 { return } } if c > 0 { self.w.push(c as u32); } }
    fn pow10(&mut self, mut n: u32) { while n >= 9 { self.mul(1_000_000_000); n -= 9; } self.mul(10u32.pow(n)); }
    fn shl(&mut self, n: u32) {
        if self.w.is_empty() { return }
        let b = n % 32;
        if b > 0 { let mut c = 0; for w in self.w.iter_mut() { let v = *w; *w = v << b | c; c = v >> (32 - b); } if c > 0 { self.w.push(c); } }
        let whole = (n / 32) as usize;
        if whole > 0 { let mut w = vec![0u32; whole]; w.extend_from_slice(&self.w); self.w = w; }
    }
    fn cmp(&self, o: &Big) -> Ordering { if self.w.len() != o.w.len() { return self.w.len().cmp(&o.w.len()) } let mut i = self.w.len(); while i > 0 { i -= 1; if self.w[i] != o.w[i] { return self.w[i].cmp(&o.w[i]) } } Ordering::Equal }
    /// Only when `o` isn't larger.
    fn sub(&mut self, o: &Big) { let mut c = 0i64; for i in 0..self.w.len() { c += self.w[i] as i64 - o.w.get(i).copied().unwrap_or(0) as i64; self.w[i] = c as u32; c >>= 32; } self.trim(); }
    fn plus(&self, o: &Big) -> Big { let (mut w, mut c) = (Vec::new(), 0u64); for i in 0..self.w.len().max(o.w.len()) { c += self.w.get(i).copied().unwrap_or(0) as u64 + o.w.get(i).copied().unwrap_or(0) as u64; w.push(c as u32); c >>= 32; } if c > 0 { w.push(c as u32); } Big { w } }
    fn bits(&self) -> u32 { match self.w.last() { None => 0, Some(l) => self.w.len() as u32 * 32 - l.leading_zeros() } }
    /// Divides by a small number and gives what is left.
    fn div(&mut self, k: u32) -> u32 { let mut r = 0u64; let mut i = self.w.len(); while i > 0 { i -= 1; r = r << 32 | self.w[i] as u64; self.w[i] = (r / k as u64) as u32; r %= k as u64; } self.trim(); r as u32 }
    fn show(mut self, s: &mut String) { let mut parts = Vec::new(); while !self.w.is_empty() { parts.push(self.div(1_000_000_000)); } match parts.pop() { None => s.push('0'), Some(p) => fmt::Write::write_fmt(s, format_args!("{p}")).unwrap() } while let Some(p) = parts.pop() { fmt::Write::write_fmt(s, format_args!("{p:09}")).unwrap(); } }
}

/// With exactly `n` digits after the point. What is exactly in the middle goes to the even side.
/// With so many digits after the first.
fn exponent(m: u64, e: i32, n: usize, s: &mut String) {
    let mut all = String::new();
    fixed(m, e, 1100, &mut all);
    let point = all.find('.').unwrap_or(all.len()) as i32;
    let mut d: Vec<u8> = all.bytes().filter(|b| *b != b'.').collect();
    let zeros = d.iter().take_while(|b| **b == b'0').count();
    let mut power = if m == 0 { 0 } else { point - 1 - zeros as i32 };
    d.drain(..if m == 0 { 0 } else { zeros });
    d.resize(d.len().max(n + 2), b'0');
    let up = d[n + 1] > b'5' || d[n + 1] == b'5' && (d[n + 2..].iter().any(|b| *b != b'0') || d[n] & 1 == 1);
    d.truncate(n + 1);
    if up {
        let nines = d.iter().rev().take_while(|b| **b == b'9').count();
        let at = d.len() - nines;
        d[at..].fill(b'0');
        if at == 0 { d.insert(0, b'1'); d.pop(); power += 1; } else { d[at - 1] += 1; }
    }
    s.push(d[0] as char);
    if n > 0 { s.push('.'); s.push_str(crate::str::from_utf8(&d[1..]).unwrap()); }
    fmt::Write::write_fmt(s, format_args!("e{power}")).ok();
}
fn fixed(m: u64, e: i32, n: usize, s: &mut String) {
    let mut v = Big::new(m);
    // After this many digits, every float has ended.
    let real = n.min(1100);
    v.pow10(real as u32);
    if e >= 0 { v.shl(e as u32); } else {
        let k = (-e) as u32;
        let (word, bit) = ((k / 32) as usize, k % 32);
        let half = { let (w, b) = (((k - 1) / 32) as usize, (k - 1) % 32); v.w.get(w).is_some_and(|x| *x >> b & 1 == 1) };
        let rest = half && { let (w, b) = (((k - 1) / 32) as usize, (k - 1) % 32); v.w[..w].iter().any(|x| *x != 0) || v.w[w] & ((1u32 << b) - 1) != 0 };
        let mut w = Vec::new();
        let mut i = word;
        while i < v.w.len() { let hi = v.w.get(i + 1).copied().unwrap_or(0); w.push(if bit == 0 { v.w[i] } else { v.w[i] >> bit | hi << (32 - bit) }); i += 1; }
        v = Big { w };
        v.trim();
        if half && (rest || v.w.first().is_some_and(|x| x & 1 == 1)) { if v.w.is_empty() { v.w.push(1); } else { v.add(1); } }
    }
    let mut t = String::new();
    v.show(&mut t);
    if n == 0 { s.push_str(&t); return }
    if t.len() <= real { s.push_str("0."); for _ in t.len()..real { s.push('0') } s.push_str(&t); } else { let (a, b) = t.split_at(t.len() - real); s.push_str(a); s.push('.'); s.push_str(b); }
    for _ in real..n { s.push('0') }
}

/// The fewest digits that still read back as the same float.
fn shortest(v: f64, m: u64, e: i32, edge: bool, single: bool) -> (u64, i32) {
    // Most numbers in practice have few digits, and those are quick to find.
    let mut p = 1.0;
    let mut k = 0;
    let most = if single { 1e6 } else { 1e15 };
    while k <= 15 && v * p < most {
        let n = (v * p).round();
        if n >= 1.0 && (if single { (n / p) as f32 == v as f32 } else { n / p == v }) { let mut n = n as u64; let mut e = -k; while n % 10 == 0 { n /= 10; e += 1; } return (n, e) }
        p *= 10.0;
        k += 1;
    }
    if let Some(r) = short(m, e, edge) { return r }
    // Steele and White's way, with numbers of any size: r / s is what is left, and low and high are how far off it may be.
    let even = m % 2 == 0;
    let (mut r, mut s, mut low, mut high) = (Big::new(m), Big::new(1), Big::new(1), Big::new(1));
    let k = if edge { 2 } else { 1 };
    if e >= 0 { r.shl(e as u32 + k); s.shl(k); low.shl(e as u32); high.shl(e as u32 + k - 1); } else { r.shl(k); s.shl((-e) as u32 + k); high.shl(k - 1); }
    let mut p = 0;
    let too_big = |r: &Big, high: &Big, s: &Big| { let c = r.plus(high).cmp(s); c == Ordering::Greater || (even && c == Ordering::Equal) };
    while too_big(&r, &high, &s) { s.mul(10); p += 1; }
    loop { let (mut r2, mut h2) = (r.clone(), high.clone()); r2.mul(10); h2.mul(10); if too_big(&r2, &h2, &s) { break } r = r2; high = h2; low.mul(10); p -= 1; }
    let mut d = 0u64;
    loop {
        r.mul(10); low.mul(10); high.mul(10);
        p -= 1;
        let mut q = 0;
        while r.cmp(&s) != Ordering::Less { r.sub(&s); q += 1; }
        let c = r.cmp(&low);
        let end_low = c == Ordering::Less || (even && c == Ordering::Equal);
        let end_high = too_big(&r, &high, &s);
        if end_low || end_high {
            if end_high && (!end_low || { let mut r2 = r.clone(); r2.mul(2); r2.cmp(&s) != Ordering::Less }) { q += 1; }
            d = d * 10 + q;
            while d % 10 == 0 { d /= 10; p += 1; }
            return (d, p)
        }
        d = d * 10 + q;
    }
}

enum Read { Nan, Inf, Number(Vec<u8>, i64) }
/// The digits without the point, and the power of ten that they are to be multiplied by.
fn read(s: &str) -> Result<(bool, Read), ParseFloatError> {
    let bad = ParseFloatError { empty: s.is_empty() };
    let b = s.as_bytes();
    let (minus, b) = match b.first() { Some(b'-') => (true, &b[1..]), Some(b'+') => (false, &b[1..]), _ => (false, b) };
    if b.eq_ignore_ascii_case(b"nan") { return Ok((minus, Read::Nan)) }
    if b.eq_ignore_ascii_case(b"inf") || b.eq_ignore_ascii_case(b"infinity") { return Ok((minus, Read::Inf)) }
    let (mut d, mut e, mut i, mut any) = (Vec::new(), 0i64, 0, false);
    while i < b.len() && b[i].is_ascii_digit() { any = true; if !d.is_empty() || b[i] != b'0' { d.push(b[i] - b'0'); } i += 1; }
    if i < b.len() && b[i] == b'.' { i += 1; while i < b.len() && b[i].is_ascii_digit() { any = true; if !d.is_empty() || b[i] != b'0' { d.push(b[i] - b'0'); } e -= 1; i += 1; } }
    if !any { return Err(bad) }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        let down = match b.get(i) { Some(b'-') => { i += 1; true } Some(b'+') => { i += 1; false } _ => false };
        if i == b.len() { return Err(bad) }
        let mut x = 0i64;
        while i < b.len() && b[i].is_ascii_digit() { x = (x * 10 + (b[i] - b'0') as i64).min(1_000_000); i += 1; }
        e += if down { -x } else { x };
    }
    if i < b.len() { return Err(bad) }
    while d.last() == Some(&0) { d.pop(); e += 1; }
    Ok((minus, Read::Number(d, e)))
}
/// All powers of five that fit.
const FIVES: [u128; 56] = { let mut all = [1u128; 56]; let mut i = 1; while i < 56 { all[i] = all[i - 1] * 5; i += 1; } all };
/// The last of them and one divided by it, both with their first bit set.
const FAR: (u128, u128) = {
    let p = FIVES[55] << FIVES[55].leading_zeros();
    let (mut r, mut q, mut i) = (1u128 << 127, 0u128, 0);
    while i < 128 { let over = r >> 127 == 1; r = r << 1; q <<= 1; if over || r >= p { r = r.wrapping_sub(p); q |= 1; } i += 1; }
    (p, q)
};
/// The first half of a product.
fn high(a: u128, b: u128) -> u128 {
    let (al, ah, bl, bh) = (a as u64 as u128, a >> 64, b as u64 as u128, b >> 64);
    let (x, y) = (ah * bl, al * bh);
    let mid = (al * bl >> 64) + (x as u64 as u128) + (y as u64 as u128);
    ah * bh + (x >> 64) + (y >> 64) + (mid >> 64)
}
/// That with its first bit set, and by how much it was moved.
fn times(a: u128, b: u128) -> (u128, i32) {
    let h = high(a, b);
    let by = h.leading_zeros();
    (h << by, 128 - by as i32)
}
/// The same as the rest of `shortest` for nearly all numbers, but with 128 bits instead of all of them.
/// Nothing if what is left out could matter.
fn short(m: u64, e: i32, edge: bool) -> Option<(u64, i32)> {
    // Times this power of ten it has about 17 digits before the point.
    let k = 16 - ((63 - m.leading_zeros() as i32 + e) * 78_913 >> 18);
    let (p, x) = power(k);
    // All in quarters of what the last bit is worth. Closer than halfway to the next float is still this one.
    let m = m * 4;
    let by = (m as u128).leading_zeros() - 1;
    let n = -(128 + x + e - 2 - by as i32);
    if n < 64 || n > 120 { return None }
    let one = 1u128 << n;
    let at = |m: u64| { let v = high(p, (m as u128) << by); let rest = v & (one - 1); ((v >> n) as u64, rest, rest < 4096 || one - rest < 4096) };
    let ((lo, _, a), (v, rest, _), (hi, _, b)) = (at(m - if edge { 1 } else { 2 }), at(m), at(m + 2));
    if a || b || lo == hi { return None }
    let lo = lo + 1;
    // With as many zeros at the end as there can be.
    let (mut t, mut z) = (1u64, 0);
    while hi / (t * 10) * (t * 10) >= lo { t *= 10; z += 1; }
    let (down, r) = (v / t, v % t);
    let far = 2 * r as i64 - t as i64;
    let up = if far.abs() <= 2 {
        let far = far as i128 * one as i128 + 2 * rest as i128;
        if far.abs() < 16384 { return None }
        far > 0
    } else { far > 0 };
    let d = if up && (down + 1) * t <= hi || down * t < lo { down + 1 } else { down };
    Some((d, z - k))
}
/// Ten to the `e` is about the first times two to the second.
fn power(mut e: i32) -> (u128, i32) {
    static ALL: [u128; 56] = FIVES;
    let up = ALL[55].leading_zeros() as i32;
    let (mut m, mut x) = (1u128 << 127, e - 127);
    while e < 0 { let (h, by) = times(m, FAR.1); m = h; x += by - 255 + up; e += 55; }
    while e >= 55 { let (h, by) = times(m, FAR.0); m = h; x += by - up; e -= 55; }
    let p = ALL[e as usize];
    let (h, by) = times(m, p << p.leading_zeros());
    (h, x + by - p.leading_zeros() as i32)
}
/// The same as `nearest` for nearly all numbers, but with 128 bits instead of all of them. Nothing if
/// what is left out could matter.
fn near(d: &[u8], e: i64, mant: u32, exp: u32) -> Option<u64> {
    let first = &d[..d.len().min(38)];
    let mut m = 0u128;
    for x in first { m = m * 10 + *x as u128; }
    // It's m * 2^x.
    let (p, up) = power((e + (d.len() - first.len()) as i64) as i32);
    let by = m.leading_zeros();
    let (m, down) = times(m << by, p);
    let x = up + down - by as i32;
    let bias = (1 << (exp - 1)) - 1;
    // What the last bit that fits is worth.
    let mut unit = (x + 127 - mant as i32).max(1 - bias - mant as i32);
    let cut = unit - x;
    if cut > 130 { return Some(0) }
    if cut >= 128 { return None }
    let (mut v, rest, half) = ((m >> cut) as u64, m & ((1 << cut) - 1), 1u128 << (cut - 1));
    // Each product is wrong by a few at most.
    if rest.abs_diff(half) < 4096 { return None }
    if rest > half { v += 1; }
    if v >> (mant + 1) != 0 { v >>= 1; unit += 1; }
    if v >> mant == 0 { return Some(v) }
    let biased = unit + bias + mant as i32;
    if biased >= (1 << exp) - 1 { return Some(((1 << exp) - 1) << mant) }
    Some((biased as u64) << mant | v & ((1 << mant) - 1))
}
/// The bits of the float that is closest.
fn nearest(d: &[u8], e: i64, mant: u32, exp: u32) -> u64 {
    if d.is_empty() || (d.len() as i64 + e) < -400 { return 0 }
    let infinite = ((1u64 << exp) - 1) << mant;
    if d.len() as i64 + e > 400 { return infinite }
    if d.len() <= 15 && mant == 52 && e >= -22 && e <= 22 {
        // Both are exact, so what comes out is rounded only once.
        let mut n = 0u64;
        for x in d { n = n * 10 + *x as u64; }
        let mut p = 1.0f64;
        for _ in 0..e.unsigned_abs() { p *= 10.0; }
        return (if e < 0 { n as f64 / p } else { n as f64 * p }).to_bits();
    }
    if let Some(v) = near(d, e, mant, exp) { return v }
    let (mut n, mut q) = (Big { w: Vec::new() }, Big::new(1));
    for x in d { n.mul(10); if n.w.is_empty() { if *x > 0 { n.w.push(*x as u32); } } else { n.add(*x as u32); } }
    if e >= 0 { n.pow10(e as u32); } else { q.pow10((-e) as u32); }
    // Shifted so that the whole part of n / q has two bits more than fit, or one more than that.
    let mut shift = n.bits() as i32 - q.bits() as i32 - (mant as i32 + 2);
    // Below this the exponent stays the same, and there are fewer bits.
    let least = 2 - (1 << (exp - 1)) - mant as i32 - 2;
    if shift < least { shift = least; }
    if shift >= 0 { q.shl(shift as u32); } else { n.shl((-shift) as u32); }
    let mut v = 0u64;
    let mut k = (n.bits() as i32 - q.bits() as i32).max(0);
    q.shl(k as u32);
    loop {
        v <<= 1;
        if n.cmp(&q) != Ordering::Less { n.sub(&q); v |= 1; }
        if k == 0 { break }
        k -= 1;
        n.shl(1);
    }
    let mut sticky = !n.w.is_empty();
    let mut x = shift;
    // Down to the bits that fit.
    let mut half = false;
    while v >> (mant + 1) != 0 || x < least + 2 { sticky |= half; half = v & 1 == 1; v >>= 1; x += 1; }
    if half && (sticky || v & 1 == 1) { v += 1; if v >> (mant + 1) != 0 { v >>= 1; x += 1; } }
    if v >> mant == 0 { return v }
    let biased = x + (1 << (exp - 1)) - 1 + mant as i32;
    if biased >= (1 << exp) - 1 { return infinite }
    (biased as u64) << mant | (v & ((1 << mant) - 1))
}

macro_rules! math { ($($t:ident $fma:ident;)*) => { $( impl $t {
    pub fn mul_add(self, a: $t, b: $t) -> $t { m::$fma(self, a, b) }
    pub fn powf(self, y: $t) -> $t { m::pow(self as f64, y as f64) as $t }
    pub fn exp(self) -> $t { m::exp(self as f64) as $t }
    pub fn exp2(self) -> $t { m::pow(2.0, self as f64) as $t }
    pub fn ln(self) -> $t { m::log(self as f64) as $t }
    pub fn log2(self) -> $t { m::log2(self as f64) as $t }
    pub fn log10(self) -> $t { m::log10(self as f64) as $t }
    pub fn log(self, base: $t) -> $t { self.ln() / base.ln() }
    pub fn sin(self) -> $t { m::sin(self as f64) as $t }
    pub fn cos(self) -> $t { m::cos(self as f64) as $t }
    pub fn sin_cos(self) -> ($t, $t) { (self.sin(), self.cos()) }
    pub fn tan(self) -> $t { m::tan(self as f64) as $t }
    pub fn asin(self) -> $t { m::asin(self as f64) as $t }
    pub fn acos(self) -> $t { m::acos(self as f64) as $t }
    pub fn atan(self) -> $t { m::atan(self as f64) as $t }
    pub fn atan2(self, x: $t) -> $t { m::atan2(self as f64, x as f64) as $t }
    pub fn hypot(self, o: $t) -> $t { m::hypot(self as f64, o as f64) as $t }
} )* } }
math! { f64 fma; f32 fmaf; }
