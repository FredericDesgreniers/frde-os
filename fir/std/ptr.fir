use crate::{intrinsics as i, fmt};
#[inline]
pub const fn from_ref<T: ?Sized>(v: &T) -> *const T { v }
#[inline]
pub const fn from_mut<T: ?Sized>(v: &mut T) -> *mut T { v }
#[inline]
pub const fn null<T>() -> *const T { 0usize as *const T }
#[inline]
pub const fn null_mut<T>() -> *mut T { 0usize as *mut T }
#[inline]
pub const fn dangling<T>() -> *const T { crate::mem::align_of::<T>() as *const T }
#[inline]
pub unsafe fn read<T>(p: *const T) -> T { i::read(p) }
#[inline]
pub unsafe fn write<T>(p: *mut T, v: T) { i::write(p, v) }
#[inline]
pub unsafe fn read_volatile<T>(p: *const T) -> T { i::volatile_read(p) }
#[inline]
pub unsafe fn write_volatile<T>(p: *mut T, v: T) { i::volatile_write(p, v) }
#[inline]
pub unsafe fn copy<T>(from: *const T, to: *mut T, n: usize) { i::copy(from, to, n) }
#[inline]
pub unsafe fn copy_nonoverlapping<T>(from: *const T, to: *mut T, n: usize) { i::copy_apart(from, to, n) }
#[inline]
pub unsafe fn write_bytes<T>(to: *mut T, b: u8, n: usize) { i::fill_bytes(to, b, n) }
#[inline]
pub unsafe fn drop_in_place<T: ?Sized>(p: *mut T) { i::drop_in_place(p) }
#[inline]
pub unsafe fn swap<T>(a: *mut T, b: *mut T) { let x = i::read(a); i::copy(b as *const T, a, 1); i::write(b, x); }
#[inline]
pub unsafe fn replace<T>(p: *mut T, v: T) -> T { let old = i::read(p); i::write(p, v); old }
#[inline]
pub fn eq<T: ?Sized>(a: *const T, b: *const T) -> bool { a as *const u8 == b as *const u8 }
#[inline]
pub fn addr_eq<T: ?Sized, U: ?Sized>(a: *const T, b: *const U) -> bool { a as *const u8 == b as *const u8 }
#[inline]
pub fn slice_from_raw_parts<T>(p: *const T, n: usize) -> *const [T] { unsafe { i::slice_parts(p, n) } }
#[inline]
pub fn slice_from_raw_parts_mut<T>(p: *mut T, n: usize) -> *mut [T] { unsafe { i::slice_parts(p, n) as *mut [T] } }
#[macro_export]
macro_rules! addr_of { ($e:expr) => { &raw const $e } }
#[macro_export]
macro_rules! addr_of_mut { ($e:expr) => { &raw mut $e } }
macro_rules! pointer {
    ($($p:tt)*) => {
        impl<T: ?Sized> $($p)* T {
            #[inline] pub const fn is_null(self) -> bool { self as *const u8 as usize == 0 }
            #[inline] pub const fn cast<U>(self) -> $($p)* U { self as $($p)* U }
            #[inline] pub fn addr(self) -> usize { self as *const u8 as usize }
            #[inline] pub const fn cast_mut(self) -> *mut T { self as *mut T }
            #[inline] pub const fn cast_const(self) -> *const T { self as *const T }
            #[inline] pub unsafe fn as_ref(self) -> Option<&static T> { if self.is_null() { None } else { Some(&*self) } }
        }
        impl<T> $($p)* T {
            #[inline] pub const unsafe fn add(self, n: usize) -> Self { i::offset(self as *const T, n as isize) as Self }
            #[inline] pub const unsafe fn sub(self, n: usize) -> Self { i::offset(self as *const T, i::sub_wrap(0, n as isize)) as Self }
            #[inline] pub const unsafe fn offset(self, n: isize) -> Self { i::offset(self as *const T, n) as Self }
            #[inline] pub const fn wrapping_add(self, n: usize) -> Self { unsafe { i::offset(self as *const T, n as isize) as Self } }
            #[inline] pub const fn wrapping_sub(self, n: usize) -> Self { unsafe { i::offset(self as *const T, i::sub_wrap(0, n as isize)) as Self } }
            #[inline] pub const unsafe fn offset_from(self, o: *const T) -> isize { (self as *const u8 as usize as isize - o as *const u8 as usize as isize) / crate::mem::size_of::<T>() as isize }
            #[inline] pub const unsafe fn read(self) -> T { i::read(self as *const T) }
            #[inline] pub unsafe fn read_volatile(self) -> T { i::volatile_read(self as *const T) }
            #[inline] pub unsafe fn read_unaligned(self) -> T { i::read(self as *const T) }
        }
        impl<T: ?Sized> fmt::Debug for $($p)* T { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("0x")?; fmt::LowerHex::fmt(&self.addr(), f) } }
        impl<T: ?Sized> fmt::Pointer for $($p)* T { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("0x")?; fmt::LowerHex::fmt(&self.addr(), f) } }
    };
}
pointer!(*const);
pointer!(*mut);
impl<T: ?Sized> *mut T { #[inline] pub unsafe fn as_mut(self) -> Option<&static mut T> { if self.is_null() { None } else { Some(&mut *self) } } #[inline] pub unsafe fn drop_in_place(self) { i::drop_in_place(self) } }
impl<T> *mut T {
    #[inline] pub unsafe fn write(self, v: T) { i::write(self, v) }
    #[inline] pub unsafe fn write_volatile(self, v: T) { i::volatile_write(self, v) }
    #[inline] pub unsafe fn write_unaligned(self, v: T) { i::write(self, v) }
    #[inline] pub unsafe fn write_bytes(self, b: u8, n: usize) { i::fill_bytes(self, b, n) }
}

/// A pointer that is never null, so that an `Option` of it takes no more room.
#[lang = "non_null"]
pub struct NonNull<T: ?Sized> { p: *const T }
impl<T: ?Sized> Clone for NonNull<T> { #[inline] fn clone(&self) -> Self { *self } }
impl<T: ?Sized> Copy for NonNull<T> {}
impl<T: ?Sized> PartialEq for NonNull<T> { fn eq(&self, o: &Self) -> bool { eq(self.p, o.p) } }
impl<T: ?Sized> Eq for NonNull<T> {}
impl<T: ?Sized> NonNull<T> {
    #[inline] pub const unsafe fn new_unchecked(p: *mut T) -> Self { NonNull { p } }
    #[inline] pub fn new(p: *mut T) -> Option<Self> { if p.is_null() { None } else { Some(NonNull { p }) } }
    #[inline] pub const fn as_ptr(self) -> *mut T { self.p as *mut T }
    #[inline] pub unsafe fn as_ref(&self) -> &T { &*self.p }
    #[inline] pub unsafe fn as_mut(&mut self) -> &mut T { &mut *(self.p as *mut T) }
    #[inline] pub fn cast<U>(self) -> NonNull<U> { NonNull { p: self.p as *const U } }
}
impl<T> NonNull<T> { #[inline] pub const fn dangling() -> Self { NonNull { p: dangling::<T>() } } }
impl<T: ?Sized> From<&mut T> for NonNull<T> { fn from(r: &mut T) -> Self { NonNull { p: r } } }
impl<T: ?Sized> From<&T> for NonNull<T> { fn from(r: &T) -> Self { NonNull { p: r } } }
impl<T: ?Sized> fmt::Debug for NonNull<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { self.p.fmt(f) } }
