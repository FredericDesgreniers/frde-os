#[lang = "drop"]
pub trait Drop { fn drop(&mut self); }

#[lang = "fn_once"]
pub trait FnOnce<Args> { type Output; fn call_once(self, args: Args) -> Self::Output; }
#[lang = "fn_mut"]
pub trait FnMut<Args>: FnOnce<Args> { fn call_mut(&mut self, args: Args) -> Self::Output; }
#[lang = "fn"]
pub trait Fn<Args>: FnMut<Args> { fn call(&self, args: Args) -> Self::Output; }
#[lang = "add"]
pub trait Add<Rhs = Self> { type Output; fn add(self, rhs: Rhs) -> Self::Output; }
#[lang = "add_assign"]
pub trait AddAssign<Rhs = Self> { fn add_assign(&mut self, rhs: Rhs); }
#[lang = "sub"]
pub trait Sub<Rhs = Self> { type Output; fn sub(self, rhs: Rhs) -> Self::Output; }
#[lang = "sub_assign"]
pub trait SubAssign<Rhs = Self> { fn sub_assign(&mut self, rhs: Rhs); }
#[lang = "mul"]
pub trait Mul<Rhs = Self> { type Output; fn mul(self, rhs: Rhs) -> Self::Output; }
#[lang = "mul_assign"]
pub trait MulAssign<Rhs = Self> { fn mul_assign(&mut self, rhs: Rhs); }
#[lang = "div"]
pub trait Div<Rhs = Self> { type Output; fn div(self, rhs: Rhs) -> Self::Output; }
#[lang = "div_assign"]
pub trait DivAssign<Rhs = Self> { fn div_assign(&mut self, rhs: Rhs); }
#[lang = "rem"]
pub trait Rem<Rhs = Self> { type Output; fn rem(self, rhs: Rhs) -> Self::Output; }
#[lang = "rem_assign"]
pub trait RemAssign<Rhs = Self> { fn rem_assign(&mut self, rhs: Rhs); }
#[lang = "bitand"]
pub trait BitAnd<Rhs = Self> { type Output; fn bitand(self, rhs: Rhs) -> Self::Output; }
#[lang = "bitand_assign"]
pub trait BitAndAssign<Rhs = Self> { fn bitand_assign(&mut self, rhs: Rhs); }
#[lang = "bitor"]
pub trait BitOr<Rhs = Self> { type Output; fn bitor(self, rhs: Rhs) -> Self::Output; }
#[lang = "bitor_assign"]
pub trait BitOrAssign<Rhs = Self> { fn bitor_assign(&mut self, rhs: Rhs); }
#[lang = "bitxor"]
pub trait BitXor<Rhs = Self> { type Output; fn bitxor(self, rhs: Rhs) -> Self::Output; }
#[lang = "bitxor_assign"]
pub trait BitXorAssign<Rhs = Self> { fn bitxor_assign(&mut self, rhs: Rhs); }
#[lang = "shl"]
pub trait Shl<Rhs = Self> { type Output; fn shl(self, rhs: Rhs) -> Self::Output; }
#[lang = "shl_assign"]
pub trait ShlAssign<Rhs = Self> { fn shl_assign(&mut self, rhs: Rhs); }
#[lang = "shr"]
pub trait Shr<Rhs = Self> { type Output; fn shr(self, rhs: Rhs) -> Self::Output; }
#[lang = "shr_assign"]
pub trait ShrAssign<Rhs = Self> { fn shr_assign(&mut self, rhs: Rhs); }
#[lang = "neg"]
pub trait Neg { type Output; fn neg(self) -> Self::Output; }
#[lang = "not"]
pub trait Not { type Output; fn not(self) -> Self::Output; }
macro_rules! ops {
    ($tr:ident $f:ident $as:ident $fa:ident $op:tt $opa:tt $($t:ty)*) => { $(
        impl $tr for $t { type Output = $t; #[inline] fn $f(self, rhs: $t) -> $t { self $op rhs } }
        impl $tr<&$t> for $t { type Output = $t; #[inline] fn $f(self, rhs: &$t) -> $t { self $op *rhs } }
        impl $tr<$t> for &$t { type Output = $t; #[inline] fn $f(self, rhs: $t) -> $t { *self $op rhs } }
        impl $tr<&$t> for &$t { type Output = $t; #[inline] fn $f(self, rhs: &$t) -> $t { *self $op *rhs } }
        impl $as for $t { #[inline] fn $fa(&mut self, rhs: $t) { *self $opa rhs } }
        impl $as<&$t> for $t { #[inline] fn $fa(&mut self, rhs: &$t) { *self $opa *rhs } }
    )* };
}
ops!(Add add AddAssign add_assign + += u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize f32 f64);
ops!(Sub sub SubAssign sub_assign - -= u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize f32 f64);
ops!(Mul mul MulAssign mul_assign * *= u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize f32 f64);
ops!(Div div DivAssign div_assign / /= u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize f32 f64);
ops!(Rem rem RemAssign rem_assign % %= u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize f32 f64);
ops!(BitAnd bitand BitAndAssign bitand_assign & &= u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize bool);
ops!(BitOr bitor BitOrAssign bitor_assign | |= u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize bool);
ops!(BitXor bitxor BitXorAssign bitxor_assign ^ ^= u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize bool);
macro_rules! shifts {
    ($($t:ident)*) => { $(shifts!(@one $t u8 u16 u32 u64 usize i8 i16 i32 i64 isize);)* };
    (@one $t:ident $($r:ident)*) => { $(
        impl Shl<$r> for $t { type Output = $t; #[inline] fn shl(self, rhs: $r) -> $t { self << rhs } }
        impl Shr<$r> for $t { type Output = $t; #[inline] fn shr(self, rhs: $r) -> $t { self >> rhs } }
        impl ShlAssign<$r> for $t { #[inline] fn shl_assign(&mut self, rhs: $r) { *self = *self << rhs } }
        impl ShrAssign<$r> for $t { #[inline] fn shr_assign(&mut self, rhs: $r) { *self = *self >> rhs } }
    )* };
}
shifts!(u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize);
macro_rules! signs {
    ($($t:ty)*) => { $(
        impl Neg for $t { type Output = $t; #[inline] fn neg(self) -> $t { -self } }
        impl Neg for &$t { type Output = $t; #[inline] fn neg(self) -> $t { -*self } }
    )* };
}
signs!(i8 i16 i32 i64 i128 isize f32 f64);
macro_rules! nots {
    ($($t:ty)*) => { $(
        impl Not for $t { type Output = $t; #[inline] fn not(self) -> $t { !self } }
        impl Not for &$t { type Output = $t; #[inline] fn not(self) -> $t { !*self } }
    )* };
}
nots!(u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize bool);

#[lang = "deref"]
pub trait Deref { type Target: ?Sized; fn deref(&self) -> &Self::Target; }
#[lang = "deref_mut"]
pub trait DerefMut: Deref { fn deref_mut(&mut self) -> &mut Self::Target; }
impl<T: ?Sized> Deref for &T { type Target = T; #[inline] fn deref(&self) -> &T { *self } }
impl<T: ?Sized> Deref for &mut T { type Target = T; #[inline] fn deref(&self) -> &T { *self } }
impl<T: ?Sized> DerefMut for &mut T { #[inline] fn deref_mut(&mut self) -> &mut T { *self } }

#[lang = "index"]
pub trait Index<Idx: ?Sized> { type Output: ?Sized; fn index(&self, i: Idx) -> &Self::Output; }
#[lang = "index_mut"]
pub trait IndexMut<Idx: ?Sized>: Index<Idx> { fn index_mut(&mut self, i: Idx) -> &mut Self::Output; }

#[lang = "range"]
#[derive(Clone, PartialEq, Eq, Hash, Default)]
pub struct Range<T> { pub start: T, pub end: T }
#[lang = "range_from"]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct RangeFrom<T> { pub start: T }
#[lang = "range_to"]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct RangeTo<T> { pub end: T }
#[lang = "range_inclusive"]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct RangeInclusive<T> { pub(crate) start: T, pub(crate) end: T, pub(crate) done: bool }
#[lang = "range_to_inclusive"]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct RangeToInclusive<T> { pub end: T }
#[lang = "range_full"]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct RangeFull;

impl<T: PartialOrd> Range<T> {
    #[inline]
    pub fn contains(&self, v: &T) -> bool { *v >= self.start && *v < self.end }
    #[inline]
    pub fn is_empty(&self) -> bool { !(self.start < self.end) }
}
impl<T: PartialOrd> RangeInclusive<T> {
    #[inline]
    pub fn contains(&self, v: &T) -> bool { *v >= self.start && *v <= self.end }
    #[inline]
    pub fn is_empty(&self) -> bool { self.done || !(self.start <= self.end) }
}
impl<T> RangeInclusive<T> {
    pub fn new(start: T, end: T) -> Self { RangeInclusive { start, end, done: false } }
    #[inline]
    pub fn start(&self) -> &T { &self.start }
    #[inline]
    pub fn end(&self) -> &T { &self.end }
    pub fn into_inner(self) -> (T, T) { (self.start, self.end) }
}
impl<T: PartialOrd> RangeFrom<T> { pub fn contains(&self, v: &T) -> bool { *v >= self.start } }
impl<T: PartialOrd> RangeTo<T> { pub fn contains(&self, v: &T) -> bool { *v < self.end } }
impl<T: PartialOrd> RangeToInclusive<T> { pub fn contains(&self, v: &T) -> bool { *v <= self.end } }
use crate::fmt;
impl<T: fmt::Debug> fmt::Debug for Range<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { self.start.fmt(f)?; f.write_str("..")?; self.end.fmt(f) }
}
impl<T: fmt::Debug> fmt::Debug for RangeInclusive<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { self.start.fmt(f)?; f.write_str("..=")?; self.end.fmt(f) }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bound<T> { Included(T), Excluded(T), Unbounded }
impl<T: Clone> Bound<&T> {
    pub fn cloned(self) -> Bound<T> {
        match self { Bound::Included(v) => Bound::Included(v.clone()), Bound::Excluded(v) => Bound::Excluded(v.clone()), Bound::Unbounded => Bound::Unbounded }
    }
}
pub trait RangeBounds<T: ?Sized> { fn start_bound(&self) -> Bound<&T>; fn end_bound(&self) -> Bound<&T>;
    fn contains<U: PartialOrd<T> + ?Sized>(&self, v: &U) -> bool where T: PartialOrd<U> {
        (match self.start_bound() { Bound::Included(a) => a <= v, Bound::Excluded(a) => a < v, Bound::Unbounded => true }) && (match self.end_bound() { Bound::Included(b) => v <= b, Bound::Excluded(b) => v < b, Bound::Unbounded => true })
    }
}
impl<T> RangeBounds<T> for Range<T> { fn start_bound(&self) -> Bound<&T> { Bound::Included(&self.start) } fn end_bound(&self) -> Bound<&T> { Bound::Excluded(&self.end) } }
impl<T> RangeBounds<T> for RangeInclusive<T> { fn start_bound(&self) -> Bound<&T> { Bound::Included(&self.start) } fn end_bound(&self) -> Bound<&T> { Bound::Included(&self.end) } }
impl<T> RangeBounds<T> for RangeFrom<T> { fn start_bound(&self) -> Bound<&T> { Bound::Included(&self.start) } fn end_bound(&self) -> Bound<&T> { Bound::Unbounded } }
impl<T> RangeBounds<T> for RangeTo<T> { fn start_bound(&self) -> Bound<&T> { Bound::Unbounded } fn end_bound(&self) -> Bound<&T> { Bound::Excluded(&self.end) } }
impl<T> RangeBounds<T> for RangeToInclusive<T> { fn start_bound(&self) -> Bound<&T> { Bound::Unbounded } fn end_bound(&self) -> Bound<&T> { Bound::Included(&self.end) } }
impl<T: ?Sized> RangeBounds<T> for RangeFull { fn start_bound(&self) -> Bound<&T> { Bound::Unbounded } fn end_bound(&self) -> Bound<&T> { Bound::Unbounded } }
impl<T> RangeBounds<T> for (Bound<T>, Bound<T>) {
    fn start_bound(&self) -> Bound<&T> { match &self.0 { Bound::Included(v) => Bound::Included(v), Bound::Excluded(v) => Bound::Excluded(v), Bound::Unbounded => Bound::Unbounded } }
    fn end_bound(&self) -> Bound<&T> { match &self.1 { Bound::Included(v) => Bound::Included(v), Bound::Excluded(v) => Bound::Excluded(v), Bound::Unbounded => Bound::Unbounded } }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ControlFlow<B, C = ()> { Continue(C), Break(B) }
impl<B, C> ControlFlow<B, C> {
    pub fn is_break(&self) -> bool { matches!(self, ControlFlow::Break(_)) }
    pub fn break_value(self) -> Option<B> { match self { ControlFlow::Break(b) => Some(b), _ => None } }
}
