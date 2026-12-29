use crate::{float, Error, Result};
use alloc::string::String;
use core::fmt::{self, NumBuffer};

/// A whole number that fits in 64 bits is kept exactly. Any other is an `f64`,
/// and never infinite or not a number.
#[derive(Clone, Copy, PartialEq)]
pub struct Number(pub(crate) N);

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum N {
    Whole(u64),
    /// Always less than 0, so that each number has one form.
    Minus(i64),
    Float(f64),
}

impl Eq for Number {}

impl Number {
    pub fn from_f64(n: f64) -> Option<Number> {
        n.is_finite().then_some(Number(N::Float(n)))
    }
    pub fn as_u64(&self) -> Option<u64> {
        if let N::Whole(n) = self.0 { Some(n) } else { None }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self.0 {
            N::Whole(n) => n.try_into().ok(),
            N::Minus(n) => Some(n),
            N::Float(_) => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        Some(match self.0 {
            N::Whole(n) => n as f64,
            N::Minus(n) => n as f64,
            N::Float(n) => n,
        })
    }
    pub(crate) fn write(self, out: &mut String) {
        match self.0 {
            N::Whole(n) => out.push_str(n.format_into(&mut NumBuffer::new())),
            N::Minus(n) => out.push_str(n.format_into(&mut NumBuffer::new())),
            N::Float(n) => float::write(n, out),
        }
    }

    /// As one of the types below.
    pub(crate) fn fit<T: TryFrom<u64> + TryFrom<i64>>(self, wanted: &str) -> Result<T> {
        let fits = match self.0 {
            N::Whole(n) => T::try_from(n).ok(),
            N::Minus(n) => T::try_from(n).ok(),
            N::Float(_) => return Err(Error::new(alloc::format!("invalid type: floating point `{self}`, expected {wanted}"))),
        };
        fits.ok_or_else(|| Error::new(alloc::format!("invalid value: integer `{self}`, expected {wanted}")))
    }
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&crate::to_string(self))
    }
}
impl fmt::Debug for Number {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Number({self})")
    }
}

macro_rules! whole {
    ($($t:ty)*) => {$(
        impl From<$t> for Number {
            fn from(n: $t) -> Number {
                #[allow(unused_comparisons, reason = "for the types that are never less than 0")]
                Number(if n < 0 { N::Minus(n as i64) } else { N::Whole(n as u64) })
            }
        }
    )*};
}
whole!(u8 u16 u32 u64 usize i8 i16 i32 i64 isize);
