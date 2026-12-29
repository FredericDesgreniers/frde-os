use crate::{intrinsics as i, fmt, str::FromStr, cmp::Ordering};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IntErrorKind { Empty, InvalidDigit, PosOverflow, NegOverflow, Zero }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ParseIntError { pub(crate) kind: IntErrorKind }
impl ParseIntError { pub fn kind(&self) -> &IntErrorKind { &self.kind } }
impl fmt::Display for ParseIntError { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str(match self.kind { IntErrorKind::Empty => "cannot parse integer from empty string", IntErrorKind::InvalidDigit => "invalid digit found in string", IntErrorKind::PosOverflow => "number too large to fit in target type", IntErrorKind::NegOverflow => "number too small to fit in target type", IntErrorKind::Zero => "number would be zero for non-zero type" }) } }
impl crate::error::Error for ParseIntError {}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TryFromIntError;
impl fmt::Display for TryFromIntError { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("out of range integral type conversion attempted") } }
impl crate::error::Error for TryFromIntError {}
pub use crate::float::ParseFloatError;

macro_rules! ints {
    ($($t:ident $u:ident $s:ident $bits:literal $signed:literal;)*) => { $(
        impl $t {
            pub const BITS: u32 = $bits;
            pub const MIN: $t = if $signed { (1 as $t) << ($bits - 1) } else { 0 };
            pub const MAX: $t = !$t::MIN;
            #[inline] pub const fn wrapping_add(self, o: $t) -> $t { unsafe { i::add_wrap(self, o) } }
            #[inline] pub const fn wrapping_sub(self, o: $t) -> $t { unsafe { i::sub_wrap(self, o) } }
            #[inline] pub const fn wrapping_mul(self, o: $t) -> $t { unsafe { i::mul_wrap(self, o) } }
            #[inline] pub const fn wrapping_neg(self) -> $t { unsafe { i::sub_wrap(0, self) } }
            #[inline] pub const fn wrapping_div(self, o: $t) -> $t { if $signed && o == !0 { self.wrapping_neg() } else { self / o } }
            #[inline] pub const fn wrapping_rem(self, o: $t) -> $t { if $signed && o == !0 { 0 } else { self % o } }
            #[inline] pub const fn wrapping_shl(self, n: u32) -> $t { unsafe { i::shl_wrap(self, n) } }
            #[inline] pub const fn wrapping_shr(self, n: u32) -> $t { unsafe { i::shr_wrap(self, n) } }
            #[inline] pub const fn overflowing_add(self, o: $t) -> ($t, bool) { unsafe { (i::add_wrap(self, o), i::add_over(self, o)) } }
            #[inline] pub const fn overflowing_sub(self, o: $t) -> ($t, bool) { unsafe { (i::sub_wrap(self, o), i::sub_over(self, o)) } }
            #[inline] pub const fn overflowing_mul(self, o: $t) -> ($t, bool) { unsafe { (i::mul_wrap(self, o), i::mul_over(self, o)) } }
            #[inline] pub const fn overflowing_neg(self) -> ($t, bool) { (self.wrapping_neg(), if $signed { self == $t::MIN } else { self != 0 }) }
            pub const fn checked_next_multiple_of(self, o: $t) -> Option<$t> { if o == 0 { return None } match self % o { 0 => Some(self), r => self.checked_add(o - r) } }
            #[inline] pub const fn checked_add(self, o: $t) -> Option<$t> { unsafe { if i::add_over(self, o) { None } else { Some(i::add_wrap(self, o)) } } }
            #[inline] pub const fn checked_sub(self, o: $t) -> Option<$t> { unsafe { if i::sub_over(self, o) { None } else { Some(i::sub_wrap(self, o)) } } }
            #[inline] pub const fn checked_mul(self, o: $t) -> Option<$t> { unsafe { if i::mul_over(self, o) { None } else { Some(i::mul_wrap(self, o)) } } }
            #[inline] pub const fn checked_div(self, o: $t) -> Option<$t> { if o == 0 || $signed && o == !0 && self == $t::MIN { None } else { Some(self / o) } }
            #[inline] pub const fn checked_rem(self, o: $t) -> Option<$t> { if o == 0 || $signed && o == !0 && self == $t::MIN { None } else { Some(self % o) } }
            #[inline] pub const fn checked_neg(self) -> Option<$t> { (0 as $t).checked_sub(self) }
            #[inline] pub const fn checked_shl(self, n: u32) -> Option<$t> { if n < $bits { Some(self << n) } else { None } }
            #[inline] pub const fn checked_shr(self, n: u32) -> Option<$t> { if n < $bits { Some(self >> n) } else { None } }
            #[inline] pub const fn unbounded_shl(self, n: u32) -> $t { if n < $bits { self << n } else { 0 } }
            #[inline] pub const fn saturating_add(self, o: $t) -> $t { unsafe { if i::add_over(self, o) { if $signed && o < 0 { $t::MIN } else { $t::MAX } } else { i::add_wrap(self, o) } } }
            #[inline] pub const fn saturating_sub(self, o: $t) -> $t { unsafe { if i::sub_over(self, o) { if $signed && o < 0 { $t::MAX } else { $t::MIN } } else { i::sub_wrap(self, o) } } }
            #[inline] pub const fn saturating_mul(self, o: $t) -> $t { unsafe { if i::mul_over(self, o) { if $signed && ((self < 0) != (o < 0)) { $t::MIN } else { $t::MAX } } else { i::mul_wrap(self, o) } } }
            pub const fn saturating_pow(self, n: u32) -> $t { match self.checked_pow(n) { Some(v) => v, None => if $signed && self < 0 && n % 2 == 1 { $t::MIN } else { $t::MAX } } }
            pub const fn pow(self, mut n: u32) -> $t { let (mut b, mut r) = (self, 1 as $t); while n > 0 { if n & 1 == 1 { r *= b; } n >>= 1; if n > 0 { b *= b; } } r }
            pub const fn wrapping_pow(self, mut n: u32) -> $t { let (mut b, mut r) = (self, 1 as $t); while n > 0 { if n & 1 == 1 { r = r.wrapping_mul(b); } b = b.wrapping_mul(b); n >>= 1; } r }
            pub const fn checked_pow(self, mut n: u32) -> Option<$t> { let (mut b, mut r) = (self, 1 as $t); while n > 0 { if n & 1 == 1 { r = r.checked_mul(b)?; } n >>= 1; if n > 0 { b = b.checked_mul(b)?; } } Some(r) }
            #[inline] pub const fn count_ones(self) -> u32 { unsafe { i::count_ones(self) } }
            #[inline] pub const fn count_zeros(self) -> u32 { (!self).count_ones() }
            #[inline] pub const fn leading_zeros(self) -> u32 { unsafe { i::leading_zeros(self) } }
            #[inline] pub const fn trailing_zeros(self) -> u32 { unsafe { i::trailing_zeros(self) } }
            #[inline] pub const fn leading_ones(self) -> u32 { (!self).leading_zeros() }
            #[inline] pub const fn trailing_ones(self) -> u32 { (!self).trailing_zeros() }
            #[inline] pub const fn swap_bytes(self) -> $t { unsafe { i::swap_bytes(self) } }
            #[inline] pub const fn rotate_left(self, n: u32) -> $t { if $bits == 32 || $bits == 64 { return unsafe { i::rotate(self, n) } } let n = n % $bits; if n == 0 { self } else { ((self as $u) << n | (self as $u) >> ($bits - n)) as $t } }
            #[inline] pub const fn rotate_right(self, n: u32) -> $t { if $bits == 32 || $bits == 64 { return unsafe { i::rotate(self, i::sub_wrap(0, n)) } } let n = n % $bits; if n == 0 { self } else { ((self as $u) >> n | (self as $u) << ($bits - n)) as $t } }
            pub const fn reverse_bits(self) -> $t { let (mut v, mut r, mut k) = (self as $u, 0 as $u, 0); while k < $bits { r = r << 1 | v & 1; v >>= 1; k += 1; } r as $t }
            #[inline] pub const fn to_le(self) -> $t { self }
            #[inline] pub const fn to_be(self) -> $t { self.swap_bytes() }
            #[inline] pub const fn from_le(v: $t) -> $t { v }
            #[inline] pub const fn from_be(v: $t) -> $t { v.swap_bytes() }
            #[inline] pub const fn to_le_bytes(self) -> [u8; $bits / 8] { unsafe { i::transmute(self) } }
            #[inline] pub const fn to_ne_bytes(self) -> [u8; $bits / 8] { unsafe { i::transmute(self) } }
            #[inline] pub const fn to_be_bytes(self) -> [u8; $bits / 8] { unsafe { i::transmute(self.swap_bytes()) } }
            #[inline] pub const fn from_le_bytes(b: [u8; $bits / 8]) -> $t { unsafe { i::transmute(b) } }
            #[inline] pub const fn from_ne_bytes(b: [u8; $bits / 8]) -> $t { unsafe { i::transmute(b) } }
            #[inline] pub const fn from_be_bytes(b: [u8; $bits / 8]) -> $t { let v: $t = unsafe { i::transmute(b) }; v.swap_bytes() }
            pub const fn div_euclid(self, o: $t) -> $t { let q = self / o; if self % o < 0 { if o > 0 { q - 1 } else { q + 1 } } else { q } }
            pub const fn rem_euclid(self, o: $t) -> $t { let r = self % o; if r < 0 { if o < 0 { r - o } else { r + o } } else { r } }
            pub const fn ilog2(self) -> u32 { assert!(self > 0); $bits - 1 - self.leading_zeros() }
            pub const fn ilog10(self) -> u32 { assert!(self > 0); let (mut n, mut v) = (0, self); while v >= 10 { v /= 10; n += 1; } n }
            pub const fn checked_ilog2(self) -> Option<u32> { if self > 0 { Some(self.ilog2()) } else { None } }
            pub const fn checked_ilog10(self) -> Option<u32> { if self > 0 { Some(self.ilog10()) } else { None } }
            pub const fn isqrt(self) -> $t { assert!(self >= 0); if $bits <= 64 { return crate::num::root(self as u64) as $t } if self < 2 { return self } let mut x = (1 as $t) << (self.ilog2() / 2 + 1).min($bits - 2); loop { let y = (x + self / x) / 2; if y >= x { return x } x = y; } }
            #[inline] pub const fn abs_diff(self, o: $t) -> $u { if self < o { (o as $u).wrapping_sub(self as $u) } else { (self as $u).wrapping_sub(o as $u) } }
            pub const fn midpoint(self, o: $t) -> $t { (self & o) + ((self ^ o) >> 1) }
            #[inline] pub const fn min_value() -> $t { $t::MIN }
            #[inline] pub const fn max_value() -> $t { $t::MAX }
            pub fn from_str_radix(s: &str, radix: u32) -> Result<$t, ParseIntError> { Self::from_ascii_radix(s.as_bytes(), radix) }
            fn from_ascii_radix(b: &[u8], radix: u32) -> Result<$t, ParseIntError> {
                let fail = |kind| Err(ParseIntError { kind });
                if b.is_empty() { return fail(IntErrorKind::Empty) }
                let minus = $signed && b[0] == b'-';
                let digits = if (minus || b[0] == b'+') && b.len() > 1 { &b[1..] } else { b };
                let mut v = 0 as $t;
                let digit = |b: u8| if radix <= 10 { let d = (b as u32).wrapping_sub(48); if d < radix { Some(d) } else { None } } else { (b as char).to_digit(radix) };
                // So few always fit.
                if radix <= 16 && digits.len() <= $t::BITS as usize / 4 - $signed as usize {
                    for d in digits {
                        let Some(d) = digit(*d) else { return fail(IntErrorKind::InvalidDigit) };
                        v = v.wrapping_mul(radix as $t).wrapping_add(d as $t);
                    }
                    return Ok(if minus { (0 as $t).wrapping_sub(v) } else { v })
                }
                for d in digits {
                    let Some(d) = digit(*d) else { return fail(IntErrorKind::InvalidDigit) };
                    let next = match v.checked_mul(radix as $t) { None => None, Some(v) => if minus { v.checked_sub(d as $t) } else { v.checked_add(d as $t) } };
                    match next { Some(n) => v = n, None => return fail(if minus { IntErrorKind::NegOverflow } else { IntErrorKind::PosOverflow }) }
                }
                Ok(v)
            }
        }
        impl FromStr for $t { type Err = ParseIntError; fn from_str(s: &str) -> Result<$t, ParseIntError> { <$t>::from_str_radix(s, 10) } }
    )* };
}
ints! {
    u8 u8 i8 8 false; u16 u16 i16 16 false; u32 u32 i32 32 false; u64 u64 i64 64 false; usize usize isize 64 false; u128 u128 i128 128 false;
    i8 u8 i8 8 true; i16 u16 i16 16 true; i32 u32 i32 32 true; i64 u64 i64 64 true; isize usize isize 64 true; i128 u128 i128 128 true;
}
macro_rules! unsigned {
    ($($t:ident $s:ident)*) => { $(impl $t {
        #[inline] pub const fn div_ceil(self, o: $t) -> $t { let q = self / o; if self % o > 0 { q + 1 } else { q } }
        #[inline] pub const fn next_multiple_of(self, o: $t) -> $t { match self % o { 0 => self, r => self + (o - r) } }
        #[inline] pub const fn is_multiple_of(self, o: $t) -> bool { if o == 0 { self == 0 } else { self % o == 0 } }
        #[inline] pub const fn is_power_of_two(self) -> bool { self.count_ones() == 1 }
        #[inline] pub const fn next_power_of_two(self) -> $t { if self <= 1 { return 1 } (1 as $t) << ($t::BITS - (self - 1).leading_zeros()) }
        #[inline] pub const fn checked_next_power_of_two(self) -> Option<$t> { if self <= 1 { return Some(1) } (1 as $t).checked_shl($t::BITS - (self - 1).leading_zeros()) }
        #[inline] pub const fn cast_signed(self) -> $s { self as $s }
        pub const fn checked_add_signed(self, o: $s) -> Option<$t> { if o < 0 { self.checked_sub(o.unsigned_abs()) } else { self.checked_add(o as $t) } }
        pub const fn saturating_add_signed(self, o: $s) -> $t { if o < 0 { self.saturating_sub(o.unsigned_abs()) } else { self.saturating_add(o as $t) } }
        #[inline] pub const fn wrapping_add_signed(self, o: $s) -> $t { self.wrapping_add(o as $t) }
        pub const fn checked_signed_diff(self, o: $t) -> Option<$s> { let d = self.wrapping_sub(o) as $s; if (self >= o) == (d >= 0) { Some(d) } else { None } }
        #[inline] pub const fn unsigned_abs(self) -> $t { self }
    })* };
}
unsigned!(u8 i8 u16 i16 u32 i32 u64 i64 usize isize u128 i128);
macro_rules! signed {
    ($($t:ident $u:ident)*) => { $(impl $t {
        #[inline] pub const fn abs(self) -> $t { if self < 0 { -self } else { self } }
        #[inline] pub const fn signum(self) -> $t { if self < 0 { -1 } else if self > 0 { 1 } else { 0 } }
        #[inline] pub const fn is_negative(self) -> bool { self < 0 }
        #[inline] pub const fn is_positive(self) -> bool { self > 0 }
        #[inline] pub const fn unsigned_abs(self) -> $u { if self < 0 { self.wrapping_neg() as $u } else { self as $u } }
        #[inline] pub const fn wrapping_abs(self) -> $t { if self < 0 { self.wrapping_neg() } else { self } }
        #[inline] pub const fn checked_abs(self) -> Option<$t> { if self == $t::MIN { None } else { Some(self.abs()) } }
        #[inline] pub const fn saturating_abs(self) -> $t { if self == $t::MIN { $t::MAX } else { self.abs() } }
        #[inline] pub const fn saturating_neg(self) -> $t { if self == $t::MIN { $t::MAX } else { -self } }
        #[inline] pub const fn cast_unsigned(self) -> $u { self as $u }
        pub const fn checked_add_unsigned(self, o: $u) -> Option<$t> { let r = self.wrapping_add(o as $t); if r < self || (o > $t::MAX as $u && r == self) { None } else { Some(r) } }
        pub const fn saturating_add_unsigned(self, o: $u) -> $t { match self.checked_add_unsigned(o) { Some(v) => v, None => $t::MAX } }
        pub const fn saturating_sub_unsigned(self, o: $u) -> $t { let r = self.wrapping_sub(o as $t); if r > self { $t::MIN } else { r } }
    })* };
}
signed!(i8 u8 i16 u16 i32 u32 i64 u64 isize usize i128 u128);

impl u8 {
    #[inline] pub const fn is_ascii(&self) -> bool { *self < 128 }
    #[inline] pub const fn is_ascii_digit(&self) -> bool { matches!(*self, b'0'..=b'9') }
    #[inline] pub const fn is_ascii_hexdigit(&self) -> bool { matches!(*self, b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F') }
    #[inline] pub const fn is_ascii_alphabetic(&self) -> bool { matches!(*self, b'a'..=b'z' | b'A'..=b'Z') }
    #[inline] pub const fn is_ascii_alphanumeric(&self) -> bool { matches!(*self, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9') }
    #[inline] pub const fn is_ascii_lowercase(&self) -> bool { matches!(*self, b'a'..=b'z') }
    #[inline] pub const fn is_ascii_uppercase(&self) -> bool { matches!(*self, b'A'..=b'Z') }
    #[inline] pub const fn is_ascii_whitespace(&self) -> bool { matches!(*self, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c') }
    #[inline] pub const fn is_ascii_punctuation(&self) -> bool { matches!(*self, b'!'..=b'/' | b':'..=b'@' | b'['..=b'`' | b'{'..=b'~') }
    #[inline] pub const fn is_ascii_graphic(&self) -> bool { matches!(*self, b'!'..=b'~') }
    #[inline] pub const fn is_ascii_control(&self) -> bool { *self < 32 || *self == 127 }
    #[inline] pub const fn to_ascii_lowercase(&self) -> u8 { if self.is_ascii_uppercase() { *self + 32 } else { *self } }
    #[inline] pub const fn to_ascii_uppercase(&self) -> u8 { if self.is_ascii_lowercase() { *self - 32 } else { *self } }
    #[inline] pub const fn eq_ignore_ascii_case(&self, o: &u8) -> bool { self.to_ascii_lowercase() == o.to_ascii_lowercase() }
    #[inline] pub fn make_ascii_lowercase(&mut self) { *self = self.to_ascii_lowercase(); }
    #[inline] pub fn make_ascii_uppercase(&mut self) { *self = self.to_ascii_uppercase(); }
}

macro_rules! fits { ($($a:ident: $($b:ident)*;)*) => { $($(impl From<$a> for $b { #[inline] fn from(v: $a) -> $b { v as $b } })*)* } }
fits! {
    u8: u16 u32 u64 u128 usize i16 i32 i64 i128 isize f32 f64;
    u16: u32 u64 u128 usize i32 i64 i128 f32 f64;
    u32: u64 u128 i64 i128 f64;
    u64: u128 i128;
    i8: i16 i32 i64 i128 isize f32 f64;
    i16: i32 i64 i128 isize f32 f64;
    i32: i64 i128 f64;
    i64: i128;
    f32: f64;
    bool: u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize;
}
macro_rules! may_fit { ($($a:ident: $($b:ident)*;)*) => { $($(impl TryFrom<$a> for $b { type Error = TryFromIntError; #[inline] fn try_from(v: $a) -> Result<$b, TryFromIntError> { let r = v as $b; if r as $a == v && (r < 0) == (v < 0) { Ok(r) } else { Err(TryFromIntError) } } })*)* } }
may_fit! {
    u8: i8;
    u16: u8 i8 i16 isize;
    u32: u8 u16 i8 i16 i32 usize isize;
    u64: u8 u16 u32 i8 i16 i32 i64 usize isize;
    u128: u8 u16 u32 u64 i8 i16 i32 i64 i128 usize isize;
    usize: u8 u16 u32 u64 u128 i8 i16 i32 i64 i128 isize;
    i8: u8 u16 u32 u64 u128 usize;
    i16: u8 u16 u32 u64 u128 i8 usize;
    i32: u8 u16 u32 u64 u128 i8 i16 usize isize;
    i64: u8 u16 u32 u64 u128 i8 i16 i32 usize isize;
    i128: u8 u16 u32 u64 u128 i8 i16 i32 i64 usize isize;
    isize: u8 u16 u32 u64 u128 i8 i16 i32 i64 i128 usize;
}
macro_rules! already { ($($t:ident)*) => { $(impl TryFrom<$t> for $t { type Error = crate::convert::Infallible; #[inline] fn try_from(v: $t) -> Result<$t, crate::convert::Infallible> { Ok(v) } })* } }
already!(u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize);
macro_rules! always { ($($a:ident: $($b:ident)*;)*) => { $($(impl TryFrom<$a> for $b { type Error = crate::convert::Infallible; #[inline] fn try_from(v: $a) -> Result<$b, crate::convert::Infallible> { Ok(v as $b) } })*)* } }
always! { u8: u16 u32 u64 u128 usize i16 i32 i64 i128 isize; u16: u32 u64 u128 usize i32 i64 i128; u32: u64 u128 i64 i128; u64: u128 i128; i8: i16 i32 i64 i128 isize; i16: i32 i64 i128 isize; i32: i64 i128; i64: i128; }

/// A number that wraps around instead of stopping.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct Wrapping<T>(pub T);
macro_rules! wrapping { ($($t:ident)*) => { $(
    impl crate::ops::Add for Wrapping<$t> { type Output = Self; #[inline] fn add(self, o: Self) -> Self { Wrapping(self.0.wrapping_add(o.0)) } }
    impl crate::ops::Sub for Wrapping<$t> { type Output = Self; #[inline] fn sub(self, o: Self) -> Self { Wrapping(self.0.wrapping_sub(o.0)) } }
    impl crate::ops::Mul for Wrapping<$t> { type Output = Self; #[inline] fn mul(self, o: Self) -> Self { Wrapping(self.0.wrapping_mul(o.0)) } }
    impl crate::ops::AddAssign for Wrapping<$t> { #[inline] fn add_assign(&mut self, o: Self) { *self = *self + o; } }
    impl crate::ops::SubAssign for Wrapping<$t> { #[inline] fn sub_assign(&mut self, o: Self) { *self = *self - o; } }
)* } }
wrapping!(u8 u16 u32 u64 usize i8 i16 i32 i64 isize);

/// A number that isn't zero, so that an `Option` of it takes no more room.
#[lang = "non_zero"]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NonZero<T> { v: T }
macro_rules! non_zero { ($($t:ident $n:ident)*) => { $(
    pub type $n = NonZero<$t>;
    impl NonZero<$t> {
        #[inline] pub const fn new(v: $t) -> Option<Self> { if v == 0 { None } else { Some(NonZero { v }) } }
        #[inline] pub const unsafe fn new_unchecked(v: $t) -> Self { NonZero { v } }
        #[inline] pub const fn get(self) -> $t { self.v }
        pub const MIN: Self = NonZero { v: 1 };
    }
    impl From<NonZero<$t>> for $t { fn from(v: NonZero<$t>) -> $t { v.v } }
    impl TryFrom<$t> for NonZero<$t> { type Error = TryFromIntError; fn try_from(v: $t) -> Result<Self, TryFromIntError> { Self::new(v).ok_or(TryFromIntError) } }
)* } }
non_zero!(u8 NonZeroU8 u16 NonZeroU16 u32 NonZeroU32 u64 NonZeroU64 usize NonZeroUsize i32 NonZeroI32 i64 NonZeroI64);
impl<T: fmt::Debug> fmt::Debug for NonZero<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { self.v.fmt(f) } }
impl<T: fmt::Display> fmt::Display for NonZero<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { self.v.fmt(f) } }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FpCategory { Nan, Infinite, Zero, Subnormal, Normal }
/// The processor finds the root of a fraction, which can be off by one for what doesn't fit in one exactly.
pub(crate) const fn root(n: u64) -> u64 {
    let r = unsafe { crate::intrinsics::sqrt64(n as f64) } as u64;
    let r = if r > 0xffff_ffff { 0xffff_ffff } else { r };
    if r.wrapping_mul(r) > n { r.wrapping_sub(1) } else { r }
}
