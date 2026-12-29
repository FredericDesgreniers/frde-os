#[lang = "from"]
pub trait From<T>: Sized { fn from(v: T) -> Self; }
pub trait Into<T>: Sized { fn into(self) -> T; }
pub trait TryFrom<T>: Sized { type Error; fn try_from(v: T) -> Result<Self, Self::Error>; }
pub trait TryInto<T>: Sized { type Error; fn try_into(self) -> Result<T, Self::Error>; }
pub trait AsRef<T: ?Sized> { fn as_ref(&self) -> &T; }
pub trait AsMut<T: ?Sized> { fn as_mut(&mut self) -> &mut T; }
impl<T> From<T> for T { #[inline] fn from(v: T) -> T { v } }
impl<T, U: From<T>> Into<U> for T { #[inline] fn into(self) -> U { U::from(self) } }
impl<T, U: TryFrom<T>> TryInto<U> for T { type Error = U::Error; #[inline] fn try_into(self) -> Result<U, U::Error> { U::try_from(self) } }
impl<T: AsRef<U> + ?Sized, U: ?Sized> AsRef<U> for &T { #[inline] fn as_ref(&self) -> &U { (**self).as_ref() } }
impl<T: AsRef<U> + ?Sized, U: ?Sized> AsRef<U> for &mut T { #[inline] fn as_ref(&self) -> &U { (**self).as_ref() } }
impl AsRef<str> for str { #[inline] fn as_ref(&self) -> &str { self } }
impl AsRef<[u8]> for str { #[inline] fn as_ref(&self) -> &[u8] { self.as_bytes() } }
impl<T> AsRef<[T]> for [T] { #[inline] fn as_ref(&self) -> &[T] { self } }
impl<T> AsMut<[T]> for [T] { #[inline] fn as_mut(&mut self) -> &mut [T] { self } }
impl<T, const N: usize> AsRef<[T]> for [T; N] { #[inline] fn as_ref(&self) -> &[T] { self } }
impl<T, const N: usize> AsMut<[T]> for [T; N] { #[inline] fn as_mut(&mut self) -> &mut [T] { self } }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Infallible {}
impl crate::fmt::Display for Infallible { fn fmt(&self, _: &mut crate::fmt::Formatter) -> crate::fmt::Result { Ok(()) } }
#[inline]
pub fn identity<T>(v: T) -> T { v }
