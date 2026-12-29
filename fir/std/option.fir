use crate::mem;
#[lang = "option"]
#[derive(Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Option<T> { None, Some(T) }
impl<T: Clone> Clone for Option<T> {
    #[inline]
    fn clone(&self) -> Self { match self { Some(v) => Some(v.clone()), None => None } }
}
impl<T> Default for Option<T> { #[inline] fn default() -> Self { None } }
impl<T> From<T> for Option<T> { fn from(v: T) -> Self { Some(v) } }

#[cold]
fn missing() -> ! { panic!("called `Option::unwrap()` on a `None` value") }

impl<T> Option<T> {
    #[inline]
    pub const fn is_some(&self) -> bool { matches!(self, Some(_)) }
    #[inline]
    pub const fn is_none(&self) -> bool { matches!(self, None) }
    #[inline]
    pub fn is_some_and(self, f: impl FnOnce(T) -> bool) -> bool { match self { Some(v) => f(v), None => false } }
    #[inline]
    pub fn is_none_or(self, f: impl FnOnce(T) -> bool) -> bool { match self { Some(v) => f(v), None => true } }
    #[inline]
    pub const fn as_ref(&self) -> Option<&T> { match self { Some(v) => Some(v), None => None } }
    #[inline]
    pub fn as_mut(&mut self) -> Option<&mut T> { match self { Some(v) => Some(v), None => None } }
    #[inline]
    pub fn expect(self, why: &str) -> T { match self { Some(v) => v, None => panic!("{why}") } }
    #[inline]
    pub const fn unwrap(self) -> T { match self { Some(v) => v, None => missing() } }
    #[inline]
    pub fn unwrap_or(self, d: T) -> T { match self { Some(v) => v, None => d } }
    #[inline]
    pub fn unwrap_or_else(self, f: impl FnOnce() -> T) -> T { match self { Some(v) => v, None => f() } }
    #[inline]
    pub fn unwrap_or_default(self) -> T where T: Default { match self { Some(v) => v, None => T::default() } }
    #[inline]
    pub unsafe fn unwrap_unchecked(self) -> T { match self { Some(v) => v, None => crate::intrinsics::unreachable() } }
    #[inline]
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Option<U> { match self { Some(v) => Some(f(v)), None => None } }
    #[inline]
    pub fn inspect(self, f: impl FnOnce(&T)) -> Self { if let Some(v) = &self { f(v) } self }
    #[inline]
    pub fn map_or<U>(self, d: U, f: impl FnOnce(T) -> U) -> U { match self { Some(v) => f(v), None => d } }
    #[inline]
    pub fn map_or_else<U>(self, d: impl FnOnce() -> U, f: impl FnOnce(T) -> U) -> U { match self { Some(v) => f(v), None => d() } }
    #[inline]
    pub fn ok_or<E>(self, e: E) -> Result<T, E> { match self { Some(v) => Ok(v), None => Err(e) } }
    #[inline]
    pub fn ok_or_else<E>(self, e: impl FnOnce() -> E) -> Result<T, E> { match self { Some(v) => Ok(v), None => Err(e()) } }
    #[inline]
    pub fn and<U>(self, o: Option<U>) -> Option<U> { match self { Some(_) => o, None => None } }
    #[inline]
    pub fn and_then<U>(self, f: impl FnOnce(T) -> Option<U>) -> Option<U> { match self { Some(v) => f(v), None => None } }
    #[inline]
    pub fn filter(self, f: impl FnOnce(&T) -> bool) -> Self { if let Some(v) = self { if f(&v) { return Some(v); } } None }
    #[inline]
    pub fn or(self, o: Option<T>) -> Self { match self { Some(v) => Some(v), None => o } }
    #[inline]
    pub fn or_else(self, f: impl FnOnce() -> Option<T>) -> Self { match self { Some(v) => Some(v), None => f() } }
    pub fn xor(self, o: Option<T>) -> Self { match (self, o) { (Some(a), None) => Some(a), (None, Some(b)) => Some(b), _ => None } }
    #[inline]
    pub fn insert(&mut self, v: T) -> &mut T { *self = Some(v); self.as_mut().unwrap() }
    #[inline]
    pub fn get_or_insert(&mut self, v: T) -> &mut T { if self.is_none() { *self = Some(v); } self.as_mut().unwrap() }
    #[inline]
    pub fn get_or_insert_with(&mut self, f: impl FnOnce() -> T) -> &mut T { if self.is_none() { *self = Some(f()); } self.as_mut().unwrap() }
    #[inline]
    pub fn get_or_insert_default(&mut self) -> &mut T where T: Default { self.get_or_insert_with(T::default) }
    #[inline]
    pub fn take(&mut self) -> Option<T> { mem::replace(self, None) }
    pub fn take_if(&mut self, f: impl FnOnce(&mut T) -> bool) -> Option<T> { if self.as_mut().map_or(false, f) { self.take() } else { None } }
    #[inline]
    pub fn replace(&mut self, v: T) -> Option<T> { mem::replace(self, Some(v)) }
    pub fn zip<U>(self, o: Option<U>) -> Option<(T, U)> { match (self, o) { (Some(a), Some(b)) => Some((a, b)), _ => None } }
    #[inline]
    pub fn iter(&self) -> IntoIter<&T> { IntoIter { v: self.as_ref() } }
    #[inline]
    pub fn iter_mut(&mut self) -> IntoIter<&mut T> { IntoIter { v: self.as_mut() } }
    #[inline]
    pub fn as_deref(&self) -> Option<&T::Target> where T: crate::ops::Deref { match self { Some(v) => Some(v.deref()), None => None } }
    #[inline]
    pub fn as_deref_mut(&mut self) -> Option<&mut T::Target> where T: crate::ops::DerefMut { match self { Some(v) => Some(v.deref_mut()), None => None } }
    pub fn as_slice(&self) -> &[T] { match self { Some(v) => crate::slice::from_ref(v), None => &[] } }
}
impl<T> Option<&T> {
    #[inline]
    pub const fn copied(self) -> Option<T> where T: Copy { match self { Some(v) => Some(*v), None => None } }
    #[inline]
    pub fn cloned(self) -> Option<T> where T: Clone { match self { Some(v) => Some(v.clone()), None => None } }
}
impl<T> Option<&mut T> {
    #[inline]
    pub fn copied(self) -> Option<T> where T: Copy { match self { Some(v) => Some(*v), None => None } }
    #[inline]
    pub fn cloned(self) -> Option<T> where T: Clone { match self { Some(v) => Some(v.clone()), None => None } }
}
impl<T, E> Option<Result<T, E>> {
    pub fn transpose(self) -> Result<Option<T>, E> { match self { Some(Ok(v)) => Ok(Some(v)), Some(Err(e)) => Err(e), None => Ok(None) } }
}
impl<T> Option<Option<T>> { pub fn flatten(self) -> Option<T> { match self { Some(v) => v, None => None } } }

#[derive(Clone)]
pub struct IntoIter<T> { v: Option<T> }
impl<T> Iterator for IntoIter<T> {
    type Item = T;
    #[inline]
    fn next(&mut self) -> Option<T> { self.v.take() }
    fn size_hint(&self) -> (usize, Option<usize>) { let n = self.v.is_some() as usize; (n, Some(n)) }
}
impl<T> DoubleEndedIterator for IntoIter<T> { #[inline] fn next_back(&mut self) -> Option<T> { self.v.take() } }
impl<T> ExactSizeIterator for IntoIter<T> {}
impl<T> IntoIterator for Option<T> { type Item = T; type IntoIter = IntoIter<T>; #[inline] fn into_iter(self) -> IntoIter<T> { IntoIter { v: self } } }
impl<T> IntoIterator for &Option<T> { type Item = &T; type IntoIter = IntoIter<&T>; #[inline] fn into_iter(self) -> IntoIter<&T> { self.iter() } }
impl<T> IntoIterator for &mut Option<T> { type Item = &mut T; type IntoIter = IntoIter<&mut T>; #[inline] fn into_iter(self) -> IntoIter<&mut T> { self.iter_mut() } }

/// Goes on as long as there are values, and remembers what stopped it.
struct Until<I, R> { of: I, stopped: R }
impl<T, I: Iterator<Item = Option<T>>> Iterator for Until<I, &mut bool> {
    type Item = T;
    #[inline]
    fn next(&mut self) -> Option<T> {
        match self.of.next()? { Some(v) => Some(v), None => { *self.stopped = true; None } }
    }
}
impl<T, C: FromIterator<T>> FromIterator<Option<T>> for Option<C> {
    fn from_iter<I: IntoIterator<Item = Option<T>>>(i: I) -> Self {
        let mut stopped = false;
        let c: C = Until { of: i.into_iter(), stopped: &mut stopped }.collect();
        if stopped { None } else { Some(c) }
    }
}
impl<T, U: crate::iter::Sum<T>> crate::iter::Sum<Option<T>> for Option<U> {
    fn sum<I: Iterator<Item = Option<T>>>(i: I) -> Self {
        let mut stopped = false;
        let c: U = U::sum(Until { of: i, stopped: &mut stopped });
        if stopped { None } else { Some(c) }
    }
}
