use crate::{fmt, ops::Deref, cmp::Ordering};
pub trait Borrow<T: ?Sized> { fn borrow(&self) -> &T; }
pub trait BorrowMut<T: ?Sized>: Borrow<T> { fn borrow_mut(&mut self) -> &mut T; }
impl<T: ?Sized> Borrow<T> for T { #[inline] fn borrow(&self) -> &T { self } }
impl<T: ?Sized> Borrow<T> for &T { #[inline] fn borrow(&self) -> &T { *self } }
impl<T: ?Sized> Borrow<T> for &mut T { #[inline] fn borrow(&self) -> &T { *self } }
impl Borrow<str> for String { #[inline] fn borrow(&self) -> &str { self } }
impl<T> Borrow<[T]> for Vec<T> { #[inline] fn borrow(&self) -> &[T] { self } }
impl<T: ?Sized> Borrow<T> for Box<T> { #[inline] fn borrow(&self) -> &T { &**self } }
impl<T: ?Sized> Borrow<T> for crate::rc::Rc<T> { #[inline] fn borrow(&self) -> &T { &**self } }
impl<T, const N: usize> Borrow<[T]> for [T; N] { #[inline] fn borrow(&self) -> &[T] { self } }
pub trait ToOwned { type Owned: Borrow<Self>; fn to_owned(&self) -> Self::Owned; }
impl<T: Clone> ToOwned for T { type Owned = T; #[inline] fn to_owned(&self) -> T { self.clone() } }
impl ToOwned for str { type Owned = String; fn to_owned(&self) -> String { String::from(self) } }
impl<T: Clone> ToOwned for [T] { type Owned = Vec<T>; fn to_owned(&self) -> Vec<T> { self.to_vec() } }

pub enum Cow<B: ToOwned + ?Sized> { Borrowed(&B), Owned(B::Owned) }
use Cow::*;
impl<B: ToOwned + ?Sized> Cow<B> {
    pub fn is_borrowed(&self) -> bool { matches!(self, Borrowed(_)) }
    pub fn is_owned(&self) -> bool { matches!(self, Owned(_)) }
    pub fn into_owned(self) -> B::Owned { match self { Borrowed(b) => b.to_owned(), Owned(o) => o } }
    pub fn to_mut(&mut self) -> &mut B::Owned {
        if let Borrowed(b) = self { *self = Owned(b.to_owned()); }
        match self { Owned(o) => o, Borrowed(_) => unreachable!() }
    }
}
impl<B: ToOwned + ?Sized> Deref for Cow<B> { type Target = B; #[inline] fn deref(&self) -> &B { match self { Borrowed(b) => *b, Owned(o) => o.borrow() } } }
impl<B: ToOwned + ?Sized> Clone for Cow<B> { fn clone(&self) -> Self { match self { Borrowed(b) => Borrowed(*b), Owned(o) => { let b: &B = o.borrow(); Owned(b.to_owned()) } } } }
impl<B: ToOwned + ?Sized> AsRef<B> for Cow<B> { fn as_ref(&self) -> &B { &**self } }
impl<B: ToOwned + ?Sized> Borrow<B> for Cow<B> { fn borrow(&self) -> &B { &**self } }
impl<B: ToOwned + PartialEq<C> + ?Sized, C: ToOwned + ?Sized> PartialEq<Cow<C>> for Cow<B> { fn eq(&self, o: &Cow<C>) -> bool { **self == **o } }
impl<B: ToOwned + Eq + ?Sized> Eq for Cow<B> {}
impl<B: ToOwned + PartialOrd + ?Sized> PartialOrd for Cow<B> { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { (**self).partial_cmp(&**o) } }
impl<B: ToOwned + Ord + ?Sized> Ord for Cow<B> { fn cmp(&self, o: &Self) -> Ordering { (**self).cmp(&**o) } }
impl PartialEq<str> for Cow<str> { fn eq(&self, o: &str) -> bool { **self == *o } }
impl PartialEq<&str> for Cow<str> { fn eq(&self, o: &&str) -> bool { **self == **o } }
impl PartialEq<String> for Cow<str> { fn eq(&self, o: &String) -> bool { **self == **o } }
impl PartialEq<Cow<str>> for str { fn eq(&self, o: &Cow<str>) -> bool { *self == **o } }
impl PartialEq<Cow<str>> for &str { fn eq(&self, o: &Cow<str>) -> bool { **self == **o } }
impl PartialEq<Cow<str>> for String { fn eq(&self, o: &Cow<str>) -> bool { **self == **o } }
impl<B: ToOwned + fmt::Display + ?Sized> fmt::Display for Cow<B> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { (**self).fmt(f) } }
impl<B: ToOwned + fmt::Debug + ?Sized> fmt::Debug for Cow<B> { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { (**self).fmt(f) } }
impl<B: ToOwned + crate::hash::Hash + ?Sized> crate::hash::Hash for Cow<B> { fn hash<H: crate::hash::Hasher>(&self, h: &mut H) { (**self).hash(h) } }
impl<'a> From<&'a str> for Cow<'a, str> { fn from(s: &'a str) -> Self { Borrowed(s) } }
impl From<String> for Cow<str> { fn from(s: String) -> Self { Owned(s) } }
impl<'a> From<&'a String> for Cow<'a, str> { fn from(s: &'a String) -> Self { Borrowed(s.as_str()) } }
impl<'a, T: Clone> From<&'a [T]> for Cow<'a, [T]> { fn from(s: &'a [T]) -> Self { Borrowed(s) } }
impl<T: Clone> From<Vec<T>> for Cow<[T]> { fn from(s: Vec<T>) -> Self { Owned(s) } }
impl<B: ToOwned + ?Sized> Default for Cow<B> where B::Owned: Default { fn default() -> Self { Owned(B::Owned::default()) } }
