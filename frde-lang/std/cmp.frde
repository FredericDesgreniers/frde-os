#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(i8)]
pub enum Ordering { Less = -1, Equal = 0, Greater = 1 }
use Ordering::*;
impl Ordering {
    #[inline]
    pub fn reverse(self) -> Ordering { match self { Less => Greater, Equal => Equal, Greater => Less } }
    #[inline]
    pub fn then(self, o: Ordering) -> Ordering { if let Equal = self { o } else { self } }
    #[inline]
    pub fn then_with(self, f: impl FnOnce() -> Ordering) -> Ordering { if let Equal = self { f() } else { self } }
    #[inline]
    pub fn is_lt(self) -> bool { (self as i8) < 0 }
    #[inline]
    pub fn is_gt(self) -> bool { (self as i8) > 0 }
    #[inline]
    pub fn is_le(self) -> bool { (self as i8) <= 0 }
    #[inline]
    pub fn is_ge(self) -> bool { (self as i8) >= 0 }
    #[inline]
    pub fn is_eq(self) -> bool { (self as i8) == 0 }
    #[inline]
    pub fn is_ne(self) -> bool { (self as i8) != 0 }
}
impl PartialOrd for Ordering { fn partial_cmp(&self, o: &Ordering) -> Option<Ordering> { Some((*self as i8).cmp(&(*o as i8))) } }
impl Ord for Ordering { fn cmp(&self, o: &Ordering) -> Ordering { (*self as i8).cmp(&(*o as i8)) } }

#[lang = "eq"]
pub trait PartialEq<Rhs: ?Sized = Self> {
    fn eq(&self, other: &Rhs) -> bool;
    #[inline]
    fn ne(&self, other: &Rhs) -> bool { !self.eq(other) }
}
pub trait Eq: PartialEq {}
#[lang = "partial_ord"]
pub trait PartialOrd<Rhs: ?Sized = Self>: PartialEq<Rhs> {
    fn partial_cmp(&self, other: &Rhs) -> Option<Ordering>;
    #[inline]
    fn lt(&self, other: &Rhs) -> bool { matches!(self.partial_cmp(other), Some(Less)) }
    #[inline]
    fn le(&self, other: &Rhs) -> bool { matches!(self.partial_cmp(other), Some(Less | Equal)) }
    #[inline]
    fn gt(&self, other: &Rhs) -> bool { matches!(self.partial_cmp(other), Some(Greater)) }
    #[inline]
    fn ge(&self, other: &Rhs) -> bool { matches!(self.partial_cmp(other), Some(Greater | Equal)) }
}
pub trait Ord: Eq + PartialOrd {
    fn cmp(&self, other: &Self) -> Ordering;
    #[inline]
    fn max(self, o: Self) -> Self where Self: Sized { if o < self { self } else { o } }
    #[inline]
    fn min(self, o: Self) -> Self where Self: Sized { if o < self { o } else { self } }
    #[inline]
    fn clamp(self, low: Self, high: Self) -> Self where Self: Sized {
        assert!(low <= high);
        if self < low { low } else if self > high { high } else { self }
    }
}
macro_rules! ints {
    ($($t:ty)*) => { $(
        impl PartialEq for $t { #[inline] fn eq(&self, o: &$t) -> bool { *self == *o } #[inline] fn ne(&self, o: &$t) -> bool { *self != *o } }
        impl Eq for $t {}
        impl PartialOrd for $t {
            #[inline] fn partial_cmp(&self, o: &$t) -> Option<Ordering> { Some(self.cmp(o)) }
            #[inline] fn lt(&self, o: &$t) -> bool { *self < *o }
            #[inline] fn le(&self, o: &$t) -> bool { *self <= *o }
            #[inline] fn gt(&self, o: &$t) -> bool { *self > *o }
            #[inline] fn ge(&self, o: &$t) -> bool { *self >= *o }
        }
        // 1 - 0, 0 - 0 or 0 - 1. The compiler knows this form.
        impl Ord for $t { #[inline] fn cmp(&self, o: &$t) -> Ordering { unsafe { crate::intrinsics::transmute(crate::intrinsics::sub_wrap((*self > *o) as i8, (*self < *o) as i8)) } } }
    )* };
}
ints!(u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize bool char);
macro_rules! floats {
    ($($t:ty)*) => { $(
        impl PartialEq for $t { #[inline] fn eq(&self, o: &$t) -> bool { *self == *o } #[inline] fn ne(&self, o: &$t) -> bool { *self != *o } }
        impl PartialOrd for $t {
            #[inline] fn partial_cmp(&self, o: &$t) -> Option<Ordering> { if *self < *o { Some(Less) } else if *self == *o { Some(Equal) } else if *self > *o { Some(Greater) } else { None } }
            #[inline] fn lt(&self, o: &$t) -> bool { *self < *o }
            #[inline] fn le(&self, o: &$t) -> bool { *self <= *o }
            #[inline] fn gt(&self, o: &$t) -> bool { *self > *o }
            #[inline] fn ge(&self, o: &$t) -> bool { *self >= *o }
        }
    )* };
}
floats!(f32 f64);
impl<A: PartialEq<B> + ?Sized, B: ?Sized> PartialEq<&B> for &A { #[inline] fn eq(&self, o: &&B) -> bool { **self == **o } }
impl<A: PartialEq<B> + ?Sized, B: ?Sized> PartialEq<&mut B> for &mut A { #[inline] fn eq(&self, o: &&mut B) -> bool { **self == **o } }
impl<A: Eq + ?Sized> Eq for &A {}
impl<A: Eq + ?Sized> Eq for &mut A {}
impl<A: PartialOrd<B> + ?Sized, B: ?Sized> PartialOrd<&B> for &A { #[inline] fn partial_cmp(&self, o: &&B) -> Option<Ordering> { (**self).partial_cmp(*o) } #[inline] fn lt(&self, o: &&B) -> bool { **self < **o } #[inline] fn le(&self, o: &&B) -> bool { **self <= **o } #[inline] fn gt(&self, o: &&B) -> bool { **self > **o } #[inline] fn ge(&self, o: &&B) -> bool { **self >= **o } }
impl<A: Ord + ?Sized> Ord for &A { #[inline] fn cmp(&self, o: &Self) -> Ordering { (**self).cmp(*o) } }
impl<A: PartialOrd<B> + ?Sized, B: ?Sized> PartialOrd<&mut B> for &mut A { #[inline] fn partial_cmp(&self, o: &&mut B) -> Option<Ordering> { (**self).partial_cmp(*o) } #[inline] fn lt(&self, o: &&mut B) -> bool { **self < **o } #[inline] fn le(&self, o: &&mut B) -> bool { **self <= **o } #[inline] fn gt(&self, o: &&mut B) -> bool { **self > **o } #[inline] fn ge(&self, o: &&mut B) -> bool { **self >= **o } }
impl<A: Ord + ?Sized> Ord for &mut A { #[inline] fn cmp(&self, o: &Self) -> Ordering { (**self).cmp(*o) } }
impl<T: ?Sized> PartialEq for *const T { #[inline] fn eq(&self, o: &*const T) -> bool { *self == *o } }
impl<T: ?Sized> PartialEq for *mut T { #[inline] fn eq(&self, o: &*mut T) -> bool { *self == *o } }
impl<T: ?Sized> Eq for *const T {}
impl<T: ?Sized> Eq for *mut T {}
impl<T> PartialOrd for *const T { fn partial_cmp(&self, o: &*const T) -> Option<Ordering> { (*self as usize).partial_cmp(&(*o as usize)) } }
impl<T> PartialOrd for *mut T { fn partial_cmp(&self, o: &*mut T) -> Option<Ordering> { (*self as usize).partial_cmp(&(*o as usize)) } }

macro_rules! tuple {
    ($($t:ident $i:tt)*) => {
        impl<$($t: PartialEq),*> PartialEq for ($($t,)*) { #[inline] fn eq(&self, o: &Self) -> bool { $(self.$i == o.$i)&&* } }
        impl<$($t: Eq),*> Eq for ($($t,)*) {}
        impl<$($t: PartialOrd),*> PartialOrd for ($($t,)*) {
            #[inline] fn partial_cmp(&self, o: &Self) -> Option<Ordering> { $(match self.$i.partial_cmp(&o.$i) { Some(Equal) => {} r => return r })* Some(Equal) }
        }
        impl<$($t: Ord),*> Ord for ($($t,)*) { #[inline] fn cmp(&self, o: &Self) -> Ordering { $(match self.$i.cmp(&o.$i) { Equal => {} r => return r })* Equal } }
    };
}
tuple!(A 0);
tuple!(A 0 B 1);
tuple!(A 0 B 1 C 2);
tuple!(A 0 B 1 C 2 D 3);
tuple!(A 0 B 1 C 2 D 3 E 4);
tuple!(A 0 B 1 C 2 D 3 E 4 F 5);
tuple!(A 0 B 1 C 2 D 3 E 4 F 5 G 6);
tuple!(A 0 B 1 C 2 D 3 E 4 F 5 G 6 H 7);
impl PartialEq for () { fn eq(&self, _: &()) -> bool { true } }
impl Eq for () {}
impl PartialOrd for () { fn partial_cmp(&self, _: &()) -> Option<Ordering> { Some(Equal) } }
impl Ord for () { fn cmp(&self, _: &()) -> Ordering { Equal } }

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct Reverse<T>(pub T);
impl<T: PartialOrd> PartialOrd for Reverse<T> { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { o.0.partial_cmp(&self.0) } }
impl<T: Ord> Ord for Reverse<T> { fn cmp(&self, o: &Self) -> Ordering { o.0.cmp(&self.0) } }

#[inline]
pub fn max<T: Ord>(a: T, b: T) -> T { a.max(b) }
#[inline]
pub fn min<T: Ord>(a: T, b: T) -> T { a.min(b) }

impl bool {
    #[inline]
    pub fn then<T>(self, f: impl FnOnce() -> T) -> Option<T> { if self { Some(f()) } else { None } }
    #[inline]
    pub fn then_some<T>(self, v: T) -> Option<T> { if self { Some(v) } else { None } }
}
