use crate::intrinsics as i;
#[inline]
pub const fn size_of<T>() -> usize { unsafe { i::size_of::<T>() } }
#[inline]
pub const fn align_of<T>() -> usize { unsafe { i::align_of::<T>() } }
#[inline]
pub fn size_of_val<T: ?Sized>(v: &T) -> usize { unsafe { i::size_of_val(v) } }
#[inline]
pub fn align_of_val<T: ?Sized>(v: &T) -> usize { unsafe { i::align_of_val(v) } }
#[inline]
pub const fn needs_drop<T: ?Sized>() -> bool { unsafe { i::needs_drop::<T>() } }
#[inline]
pub fn drop<T>(_v: T) {}
#[inline]
pub fn forget<T>(v: T) { ManuallyDrop::new(v); }
#[inline]
pub fn replace<T>(to: &mut T, v: T) -> T { unsafe { let old = i::read(to); i::write(to, v); old } }
#[inline]
pub fn take<T: Default>(from: &mut T) -> T { replace(from, T::default()) }
#[inline]
pub fn swap<T>(a: &mut T, b: &mut T) { unsafe { let x = i::read(a); i::copy_apart(b as *const T, a, 1); i::write(b, x); } }
#[inline]
pub unsafe fn zeroed<T>() -> T { let mut v = MaybeUninit::<T>::uninit(); i::fill_bytes(v.as_mut_ptr(), 0, 1); v.assume_init() }
#[inline]
pub unsafe fn transmute<A, B>(v: A) -> B { i::transmute(v) }
#[inline]
pub fn discriminant<T>(v: &T) -> Discriminant<T> { Discriminant(i::discriminant_value(v), crate::marker::PhantomData) }
pub struct Discriminant<T>(isize, crate::marker::PhantomData<*const T>);
impl<T> PartialEq for Discriminant<T> { #[inline] fn eq(&self, o: &Self) -> bool { self.0 == o.0 } }
impl<T> Eq for Discriminant<T> {}
impl<T> Clone for Discriminant<T> { fn clone(&self) -> Self { *self } }
impl<T> Copy for Discriminant<T> {}
impl<T> crate::hash::Hash for Discriminant<T> { fn hash<H: crate::hash::Hasher>(&self, h: &mut H) { self.0.hash(h) } }

/// Holds a value, but never drops it.
#[lang = "manually_drop"]
#[derive(Clone, Copy)]
pub struct ManuallyDrop<T> { v: T }
impl<T> ManuallyDrop<T> {
    #[inline]
    pub const fn new(v: T) -> Self { ManuallyDrop { v } }
    #[inline]
    pub fn into_inner(self) -> T { unsafe { i::read(&self.v) } }
    #[inline]
    pub unsafe fn take(from: &mut Self) -> T { i::read(&from.v) }
    #[inline]
    pub unsafe fn drop(from: &mut Self) { i::drop_in_place(&mut from.v) }
}
impl<T> crate::ops::Deref for ManuallyDrop<T> { type Target = T; #[inline] fn deref(&self) -> &T { &self.v } }
impl<T> crate::ops::DerefMut for ManuallyDrop<T> { #[inline] fn deref_mut(&mut self) -> &mut T { &mut self.v } }

/// Room for a value that may not be there yet.
pub union MaybeUninit<T> { none: (), v: ManuallyDrop<T> }
impl<T> MaybeUninit<T> {
    #[inline]
    pub const fn uninit() -> Self { MaybeUninit { none: () } }
    #[inline]
    pub const fn new(v: T) -> Self { MaybeUninit { v: ManuallyDrop::new(v) } }
    #[inline]
    pub unsafe fn assume_init(self) -> T { i::read(&self as *const Self as *const T) }
    #[inline]
    pub unsafe fn assume_init_ref(&self) -> &T { &*(self as *const Self as *const T) }
    #[inline]
    pub fn as_ptr(&self) -> *const T { self as *const Self as *const T }
    #[inline]
    pub fn as_mut_ptr(&mut self) -> *mut T { self as *mut Self as *mut T }
    #[inline]
    pub fn write(&mut self, v: T) -> &mut T { unsafe { i::write(self.as_mut_ptr(), v); &mut *self.as_mut_ptr() } }
}
/// The same value `n` times, which can be copied as it is.
pub(crate) unsafe fn fill_same<T>(p: *mut T, v: &T, n: usize) {
    let b = v as *const T as *const u8;
    let size = size_of::<T>();
    if n == 0 || size == 0 { return }
    let mut same = size <= 32;
    let mut k = 1;
    while same && k < size { same = *b.add(k) == *b; k += 1; }
    if same { return i::fill_bytes(p, *b, n) }
    if n < 8 { let mut k = 0; while k < n { i::copy_apart(v as *const T, p.add(k), 1); k += 1; } return }
    // What is there already is copied to what comes after it, twice as much each time.
    i::copy_apart(v as *const T, p, 1);
    let most = (4096 / size).max(1);
    let mut done = 1;
    while done < n {
        let more = done.min(n - done).min(most);
        i::copy_apart(p as *const T, p.add(done), more);
        done += more;
    }
}
pub(crate) unsafe fn is_zero<T>(v: &T) -> bool { let b = v as *const T as *const u8; let mut k = 0; while k < size_of::<T>() { if *b.add(k) != 0 { return false } k += 1; } true }
