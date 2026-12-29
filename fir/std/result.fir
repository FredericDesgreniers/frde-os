use crate::fmt::Debug;
#[lang = "result"]
#[derive(Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Result<T, E> { Ok(T), Err(E) }
impl<T: Clone, E: Clone> Clone for Result<T, E> { fn clone(&self) -> Self { match self { Ok(v) => Ok(v.clone()), Err(e) => Err(e.clone()) } } }

#[cold]
fn failed(what: &str, e: &dyn Debug) -> ! { panic!("{what}: {e:?}") }

impl<T, E> Result<T, E> {
    #[inline]
    pub const fn is_ok(&self) -> bool { matches!(self, Ok(_)) }
    #[inline]
    pub const fn is_err(&self) -> bool { matches!(self, Err(_)) }
    #[inline]
    pub fn is_ok_and(self, f: impl FnOnce(T) -> bool) -> bool { match self { Ok(v) => f(v), Err(_) => false } }
    #[inline]
    pub fn is_err_and(self, f: impl FnOnce(E) -> bool) -> bool { match self { Ok(_) => false, Err(e) => f(e) } }
    #[inline]
    pub fn ok(self) -> Option<T> { match self { Ok(v) => Some(v), Err(_) => None } }
    #[inline]
    pub fn err(self) -> Option<E> { match self { Ok(_) => None, Err(e) => Some(e) } }
    #[inline]
    pub const fn as_ref(&self) -> Result<&T, &E> { match self { Ok(v) => Ok(v), Err(e) => Err(e) } }
    #[inline]
    pub fn as_mut(&mut self) -> Result<&mut T, &mut E> { match self { Ok(v) => Ok(v), Err(e) => Err(e) } }
    #[inline]
    pub fn as_deref(&self) -> Result<&T::Target, &E> where T: crate::ops::Deref { match self { Ok(v) => Ok(v.deref()), Err(e) => Err(e) } }
    #[inline]
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Result<U, E> { match self { Ok(v) => Ok(f(v)), Err(e) => Err(e) } }
    #[inline]
    pub fn map_or<U>(self, d: U, f: impl FnOnce(T) -> U) -> U { match self { Ok(v) => f(v), Err(_) => d } }
    #[inline]
    pub fn map_or_else<U>(self, d: impl FnOnce(E) -> U, f: impl FnOnce(T) -> U) -> U { match self { Ok(v) => f(v), Err(e) => d(e) } }
    #[inline]
    pub fn map_err<F>(self, f: impl FnOnce(E) -> F) -> Result<T, F> { match self { Ok(v) => Ok(v), Err(e) => Err(f(e)) } }
    pub fn inspect_err(self, f: impl FnOnce(&E)) -> Self { if let Err(e) = &self { f(e) } self }
    #[inline]
    pub fn and<U>(self, o: Result<U, E>) -> Result<U, E> { match self { Ok(_) => o, Err(e) => Err(e) } }
    #[inline]
    pub fn and_then<U>(self, f: impl FnOnce(T) -> Result<U, E>) -> Result<U, E> { match self { Ok(v) => f(v), Err(e) => Err(e) } }
    #[inline]
    pub fn or<F>(self, o: Result<T, F>) -> Result<T, F> { match self { Ok(v) => Ok(v), Err(_) => o } }
    #[inline]
    pub fn or_else<F>(self, f: impl FnOnce(E) -> Result<T, F>) -> Result<T, F> { match self { Ok(v) => Ok(v), Err(e) => f(e) } }
    #[inline]
    pub fn unwrap_or(self, d: T) -> T { match self { Ok(v) => v, Err(_) => d } }
    #[inline]
    pub fn unwrap_or_else(self, f: impl FnOnce(E) -> T) -> T { match self { Ok(v) => v, Err(e) => f(e) } }
    #[inline]
    pub fn unwrap_or_default(self) -> T where T: Default { match self { Ok(v) => v, Err(_) => T::default() } }
    #[inline]
    pub fn unwrap(self) -> T where E: Debug { match self { Ok(v) => v, Err(e) => failed("called `Result::unwrap()` on an `Err` value", &e) } }
    #[inline]
    pub fn expect(self, why: &str) -> T where E: Debug { match self { Ok(v) => v, Err(e) => failed(why, &e) } }
    #[inline]
    pub fn expect_err(self, why: &str) -> E where T: Debug { match self { Err(e) => e, Ok(v) => failed(why, &v) } }
    pub fn unwrap_err(self) -> E where T: Debug { match self { Err(e) => e, Ok(v) => failed("called `Result::unwrap_err()` on an `Ok` value", &v) } }
    #[inline]
    pub fn iter(&self) -> crate::option::IntoIter<&T> { self.as_ref().ok().into_iter() }
}
impl<T, E> Result<&T, E> {
    pub fn copied(self) -> Result<T, E> where T: Copy { self.map(|v| *v) }
    pub fn cloned(self) -> Result<T, E> where T: Clone { self.map(|v| v.clone()) }
}
impl<T, E> Result<Option<T>, E> {
    pub fn transpose(self) -> Option<Result<T, E>> { match self { Ok(Some(v)) => Some(Ok(v)), Ok(None) => None, Err(e) => Some(Err(e)) } }
}
impl<T, E> Result<Result<T, E>, E> { pub fn flatten(self) -> Result<T, E> { match self { Ok(r) => r, Err(e) => Err(e) } } }
impl<T, E> IntoIterator for Result<T, E> { type Item = T; type IntoIter = crate::option::IntoIter<T>; fn into_iter(self) -> crate::option::IntoIter<T> { self.ok().into_iter() } }
impl<T, E> IntoIterator for &Result<T, E> { type Item = &T; type IntoIter = crate::option::IntoIter<&T>; fn into_iter(self) -> crate::option::IntoIter<&T> { self.iter() } }

struct Until<I, R> { of: I, stopped: R }
impl<T, E, I: Iterator<Item = Result<T, E>>> Iterator for Until<I, &mut Option<E>> {
    type Item = T;
    #[inline]
    fn next(&mut self) -> Option<T> {
        match self.of.next()? { Ok(v) => Some(v), Err(e) => { *self.stopped = Some(e); None } }
    }
}
impl<T, E, C: FromIterator<T>> FromIterator<Result<T, E>> for Result<C, E> {
    fn from_iter<I: IntoIterator<Item = Result<T, E>>>(i: I) -> Self {
        let mut stopped = None;
        let c: C = Until { of: i.into_iter(), stopped: &mut stopped }.collect();
        match stopped { None => Ok(c), Some(e) => Err(e) }
    }
}
impl<T, E, U: crate::iter::Sum<T>> crate::iter::Sum<Result<T, E>> for Result<U, E> {
    fn sum<I: Iterator<Item = Result<T, E>>>(i: I) -> Self {
        let mut stopped = None;
        let c: U = U::sum(Until { of: i, stopped: &mut stopped });
        match stopped { None => Ok(c), Some(e) => Err(e) }
    }
}
