//! The standard library of Fir. Everything a program finds without asking for it is in `prelude`.
pub mod intrinsics;
pub mod marker;
pub mod ops;
pub mod cmp;
pub mod clone;
pub mod default;
pub mod convert;
pub mod option;
pub mod result;
pub mod iter;
pub mod array;
pub mod slice;
pub mod str;
pub mod char;
pub mod num;
pub mod float;
mod math;
pub mod fmt;
pub mod mem;
pub mod ptr;
pub mod cell;
pub mod hash;
pub mod hint;
pub mod borrow;
pub mod alloc;
pub mod boxed;
pub mod vec;
pub mod string;
pub mod rc;
pub mod sync;
pub mod collections;
pub mod error;
pub mod net;
pub mod any;
pub mod panic;
pub mod rt;
pub mod io;
pub mod env;
pub mod fs;
pub mod path;
pub mod process;
pub mod arch;
#[cfg(target_arch = "wasm32")]
mod page;
pub mod time;
pub mod thread;
mod unicode;

pub use fmt::format;
pub mod u8 { pub const MAX: u8 = 255; }
pub mod u16 { pub const MAX: u16 = 65535; }
pub mod u32 { pub const MAX: u32 = 4294967295; }
pub mod u64 { pub const MAX: u64 = 18446744073709551615; }
macro_rules! consts { ($($n:ident $v:literal)*) => {
    pub mod f32 { pub mod consts { $(pub const $n: f32 = $v;)* } }
    pub mod f64 { pub mod consts { $(pub const $n: f64 = $v;)* } }
} }
consts! {
    PI 3.14159265358979323846264338327950288
    TAU 6.28318530717958647692528676655900577
    E 2.71828182845904523536028747135266250
    FRAC_PI_2 1.57079632679489661923132169163975144
    FRAC_PI_3 1.04719755119659774615421446109316763
    FRAC_PI_4 0.785398163397448309615660845819875721
    FRAC_PI_6 0.523598775598298873077107230546583814
    FRAC_PI_8 0.39269908169872415480783042290993786
    FRAC_1_PI 0.318309886183790671537767526745028724
    FRAC_2_PI 0.636619772367581343075535053490057448
    FRAC_2_SQRT_PI 1.12837916709551257389615890312154517
    FRAC_1_SQRT_2 0.707106781186547524400844362104849039
    LN_2 0.693147180559945309417232121458176568
    LN_10 2.30258509299404568401799145468436421
    LOG2_E 1.44269504088896340735992468100189214
    LOG10_E 0.434294481903251827651128918916605082
    LOG2_10 3.32192809488736234787031942948939018
    LOG10_2 0.301029995663981195213738894724493027
    SQRT_2 1.41421356237309504880168872420969808
}

pub mod prelude {
    pub use crate::marker::{Copy, Send, Sized, Sync, Unpin};
    pub use crate::ops::{Drop, Fn, FnMut, FnOnce};
    pub use crate::cmp::{Eq, Ord, PartialEq, PartialOrd};
    pub use crate::clone::Clone;
    pub use crate::default::Default;
    pub use crate::convert::{AsMut, AsRef, From, Into, TryFrom, TryInto};
    pub use crate::option::Option::{self, None, Some};
    pub use crate::result::Result::{self, Err, Ok};
    pub use crate::iter::{DoubleEndedIterator, ExactSizeIterator, Extend, FromIterator, IntoIterator, Iterator};
    pub use crate::mem::{align_of, align_of_val, drop, size_of, size_of_val};
    pub use crate::boxed::Box;
    pub use crate::vec::Vec;
    pub use crate::string::{String, ToString};
    pub use crate::borrow::ToOwned;
}
pub mod ffi { pub use crate::path::{OsStr, OsString}; #[repr(u8)] #[allow(non_camel_case_types)] pub enum c_void { A, B } pub type c_int = i32; pub type c_uint = u32; pub type c_char = i8; pub type c_long = i64; }
