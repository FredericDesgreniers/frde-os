use crate::{alloc::{self, Layout}, fmt, ops::*, hash::{Hash, Hasher}, cmp::Ordering, mem};
/// One value on the heap. The compiler knows it: what's in it can be moved out, and it drops that itself.
#[lang = "box"]
pub struct Box<T: ?Sized> { p: crate::ptr::NonNull<T> }
#[lang = "box_free"]
#[inline]
unsafe fn box_free<T: ?Sized>(p: *mut T) { alloc::free(p as *mut u8, Layout::from_size_align_unchecked(crate::intrinsics::size_of_val(p), crate::intrinsics::align_of_val(p))) }
unsafe impl<T: Send + ?Sized> Send for Box<T> {}
unsafe impl<T: Sync + ?Sized> Sync for Box<T> {}
impl<T> Box<T> {
    #[inline] pub fn new(v: T) -> Box<T> { unsafe { let p = alloc::must(Layout::new::<T>()) as *mut T; p.write(v); Box::from_raw(p) } }
    #[inline] pub fn pin(v: T) -> Box<T> { Box::new(v) }
}
impl<T: ?Sized> Box<T> {
    #[inline] pub unsafe fn from_raw(p: *mut T) -> Box<T> { Box { p: crate::ptr::NonNull::new_unchecked(p) } }
    #[inline] pub fn into_raw(b: Box<T>) -> *mut T { let p = b.p.as_ptr(); mem::forget(b); p }
    #[inline] pub fn leak(b: Box<T>) -> &static mut T { unsafe { &mut *Box::into_raw(b) } }
    #[inline] pub fn as_ptr(b: &Box<T>) -> *const T { b.p.as_ptr() as *const T }
}
impl<T: ?Sized> Deref for Box<T> { type Target = T; #[inline] fn deref(&self) -> &T { unsafe { &*self.p.as_ptr() } } }
impl<T: ?Sized> DerefMut for Box<T> { #[inline] fn deref_mut(&mut self) -> &mut T { unsafe { &mut *self.p.as_ptr() } } }
impl<T: Clone> Clone for Box<T> { fn clone(&self) -> Self { Box::new((**self).clone()) } }
impl<T: Clone> Clone for Box<[T]> { fn clone(&self) -> Self { self.to_vec().into_boxed_slice() } }
impl Clone for Box<str> { fn clone(&self) -> Self { String::from(&**self).into_boxed_str() } }
impl<T: Default> Default for Box<T> { fn default() -> Self { Box::new(T::default()) } }
impl<T> Default for Box<[T]> { fn default() -> Self { Vec::new().into_boxed_slice() } }
impl Default for Box<str> { fn default() -> Self { String::new().into_boxed_str() } }
impl<T: PartialEq + ?Sized> PartialEq for Box<T> { fn eq(&self, o: &Self) -> bool { **self == **o } }
impl<T: Eq + ?Sized> Eq for Box<T> {}
impl<T: PartialOrd + ?Sized> PartialOrd for Box<T> { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { (**self).partial_cmp(&**o) } }
impl<T: Ord + ?Sized> Ord for Box<T> { fn cmp(&self, o: &Self) -> Ordering { (**self).cmp(&**o) } }
impl<T: Hash + ?Sized> Hash for Box<T> { fn hash<H: Hasher>(&self, h: &mut H) { (**self).hash(h) } }
impl<T: fmt::Debug + ?Sized> fmt::Debug for Box<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { (**self).fmt(f) } }
impl<T: fmt::Display + ?Sized> fmt::Display for Box<T> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { (**self).fmt(f) } }
impl<T> From<T> for Box<T> { fn from(v: T) -> Self { Box::new(v) } }
impl From<&str> for Box<str> { fn from(s: &str) -> Self { String::from(s).into_boxed_str() } }
impl From<String> for Box<str> { fn from(s: String) -> Self { s.into_boxed_str() } }
impl<T: Clone> From<&[T]> for Box<[T]> { fn from(s: &[T]) -> Self { s.to_vec().into_boxed_slice() } }
impl<T> From<Vec<T>> for Box<[T]> { fn from(v: Vec<T>) -> Self { v.into_boxed_slice() } }
impl<T, const N: usize> From<[T; N]> for Box<[T]> { fn from(v: [T; N]) -> Self { Vec::from(v).into_boxed_slice() } }
struct Said(String);
impl fmt::Debug for Said { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { self.0.fmt(f) } }
impl fmt::Display for Said { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.pad(&self.0) } }
impl crate::error::Error for Said {}
impl From<&str> for Box<dyn crate::error::Error> { fn from(s: &str) -> Self { Box::new(Said(String::from(s))) } }
impl From<String> for Box<dyn crate::error::Error> { fn from(s: String) -> Self { Box::new(Said(s)) } }
impl<E: crate::error::Error + 'static> From<E> for Box<dyn crate::error::Error> { fn from(e: E) -> Self { Box::new(e) } }
impl<T> FromIterator<T> for Box<[T]> { fn from_iter<I: IntoIterator<Item = T>>(i: I) -> Self { i.into_iter().collect::<Vec<T>>().into_boxed_slice() } }
impl<T: ?Sized> AsRef<T> for Box<T> { fn as_ref(&self) -> &T { &**self } }
impl<T: ?Sized> AsMut<T> for Box<T> { fn as_mut(&mut self) -> &mut T { &mut **self } }
impl<I: Iterator + ?Sized> Iterator for Box<I> { type Item = I::Item; #[inline] fn next(&mut self) -> Option<I::Item> { (**self).next() } fn size_hint(&self) -> (usize, Option<usize>) { (**self).size_hint() } }
impl<I: DoubleEndedIterator + ?Sized> DoubleEndedIterator for Box<I> { fn next_back(&mut self) -> Option<I::Item> { (**self).next_back() } }
impl<A, F: FnOnce<A> + ?Sized> FnOnce<A> for Box<F> { type Output = F::Output; #[inline] fn call_once(self, a: A) -> F::Output { <F as FnOnce<A>>::call_once(*self, a) } }
impl<A, F: FnMut<A> + ?Sized> FnMut<A> for Box<F> { #[inline] fn call_mut(&mut self, a: A) -> F::Output { (**self).call_mut(a) } }
impl<A, F: Fn<A> + ?Sized> Fn<A> for Box<F> { #[inline] fn call(&self, a: A) -> F::Output { (**self).call(a) } }
