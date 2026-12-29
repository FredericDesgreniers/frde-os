use crate::cmp::Ordering;
#[lang = "iterator"]
pub trait Iterator {
    type Item;
    fn next(&mut self) -> Option<Self::Item>;
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) { (0, None) }
    #[inline]
    fn count(self) -> usize where Self: Sized { self.fold(0usize, |n, _| n.wrapping_add(1)) }
    #[inline]
    fn last(self) -> Option<Self::Item> where Self: Sized { self.fold(None, |_, v| Some(v)) }
    // What is made of others passes `nth` and `fold` on to them, if they know a shorter way.
    #[inline]
    fn nth(&mut self, mut n: usize) -> Option<Self::Item> {
        while n > 0 { self.next()?; n -= 1; }
        self.next()
    }
    #[inline]
    fn step_by(self, n: usize) -> StepBy<Self> where Self: Sized { assert!(n != 0); StepBy { of: self, step: n - 1, first: true } }
    #[inline]
    fn chain<U: IntoIterator<Item = Self::Item>>(self, o: U) -> Chain<Self, U::IntoIter> where Self: Sized { Chain { a: Some(self), b: Some(o.into_iter()) } }
    #[inline]
    fn zip<U: IntoIterator>(self, o: U) -> Zip<Self, U::IntoIter> where Self: Sized { Zip { a: self, b: o.into_iter() } }
    #[inline]
    fn map<B, F: FnMut(Self::Item) -> B>(self, f: F) -> Map<Self, F> where Self: Sized { Map { of: self, f } }
    #[inline]
    fn for_each<F: FnMut(Self::Item)>(self, mut f: F) where Self: Sized { self.fold((), |_, v| f(v)) }
    #[inline]
    fn filter<P: FnMut(&Self::Item) -> bool>(self, f: P) -> Filter<Self, P> where Self: Sized { Filter { of: self, f } }
    #[inline]
    fn filter_map<B, F: FnMut(Self::Item) -> Option<B>>(self, f: F) -> FilterMap<Self, F> where Self: Sized { FilterMap { of: self, f } }
    #[inline]
    fn enumerate(self) -> Enumerate<Self> where Self: Sized { Enumerate { of: self, n: 0 } }
    #[inline]
    fn peekable(self) -> Peekable<Self> where Self: Sized { Peekable { of: self, seen: None } }
    #[inline]
    fn skip_while<P: FnMut(&Self::Item) -> bool>(self, f: P) -> SkipWhile<Self, P> where Self: Sized { SkipWhile { of: self, f, done: false } }
    #[inline]
    fn take_while<P: FnMut(&Self::Item) -> bool>(self, f: P) -> TakeWhile<Self, P> where Self: Sized { TakeWhile { of: self, f, done: false } }
    #[inline]
    fn map_while<B, P: FnMut(Self::Item) -> Option<B>>(self, f: P) -> MapWhile<Self, P> where Self: Sized { MapWhile { of: self, f } }
    #[inline]
    fn skip(self, n: usize) -> Skip<Self> where Self: Sized { Skip { of: self, n } }
    #[inline]
    fn take(self, n: usize) -> Take<Self> where Self: Sized { Take { of: self, n } }
    #[inline]
    fn scan<S, B, F: FnMut(&mut S, Self::Item) -> Option<B>>(self, start: S, f: F) -> Scan<Self, S, F> where Self: Sized { Scan { of: self, state: start, f } }
    #[inline]
    fn flat_map<U: IntoIterator, F: FnMut(Self::Item) -> U>(self, f: F) -> FlatMap<Self, U, F> where Self: Sized { FlatMap { of: self, f, front: None, back: None } }
    #[inline]
    fn flatten(self) -> Flatten<Self, Self::Item> where Self: Sized, Self::Item: IntoIterator { Flatten { of: self, front: None, back: None } }
    #[inline]
    fn fuse(self) -> Fuse<Self> where Self: Sized { Fuse { of: Some(self) } }
    #[inline]
    fn inspect<F: FnMut(&Self::Item)>(self, f: F) -> Inspect<Self, F> where Self: Sized { Inspect { of: self, f } }
    #[inline]
    fn by_ref(&mut self) -> &mut Self where Self: Sized { self }
    #[inline]
    fn collect<B: FromIterator<Self::Item>>(self) -> B where Self: Sized { B::from_iter(self) }
    fn partition<B: Default + Extend<Self::Item>, F: FnMut(&Self::Item) -> bool>(self, mut f: F) -> (B, B) where Self: Sized {
        let (mut a, mut b) = (B::default(), B::default());
        for v in self { if f(&v) { a.extend_one(v) } else { b.extend_one(v) } }
        (a, b)
    }
    #[inline]
    fn fold<B, F: FnMut(B, Self::Item) -> B>(mut self, start: B, mut f: F) -> B where Self: Sized {
        let mut all = start;
        while let Some(v) = self.next() { all = f(all, v); }
        all
    }
    fn try_fold<B, R: Tried<Good = B>, F: FnMut(B, Self::Item) -> R>(&mut self, start: B, mut f: F) -> R where Self: Sized {
        let mut all = start;
        while let Some(v) = self.next() { match f(all, v).split() { Ok(v) => all = v, Err(r) => return r } }
        R::good(all)
    }
    fn try_for_each<R: Tried<Good = ()>, F: FnMut(Self::Item) -> R>(&mut self, mut f: F) -> R where Self: Sized {
        while let Some(v) = self.next() { if let Err(r) = f(v).split() { return r } }
        R::good(())
    }
    fn reduce<F: FnMut(Self::Item, Self::Item) -> Self::Item>(mut self, f: F) -> Option<Self::Item> where Self: Sized { let first = self.next()?; Some(self.fold(first, f)) }
    #[inline]
    fn all<F: FnMut(Self::Item) -> bool>(&mut self, mut f: F) -> bool where Self: Sized { while let Some(v) = self.next() { if !f(v) { return false } } true }
    #[inline]
    fn any<F: FnMut(Self::Item) -> bool>(&mut self, mut f: F) -> bool where Self: Sized { while let Some(v) = self.next() { if f(v) { return true } } false }
    #[inline]
    fn find<P: FnMut(&Self::Item) -> bool>(&mut self, mut f: P) -> Option<Self::Item> where Self: Sized { while let Some(v) = self.next() { if f(&v) { return Some(v) } } None }
    #[inline]
    fn find_map<B, F: FnMut(Self::Item) -> Option<B>>(&mut self, mut f: F) -> Option<B> where Self: Sized { while let Some(v) = self.next() { if let Some(b) = f(v) { return Some(b) } } None }
    #[inline]
    fn position<P: FnMut(Self::Item) -> bool>(&mut self, mut f: P) -> Option<usize> where Self: Sized { let mut n = 0; while let Some(v) = self.next() { if f(v) { return Some(n) } n = n.wrapping_add(1); } None }
    #[inline]
    fn rposition<P: FnMut(Self::Item) -> bool>(&mut self, mut f: P) -> Option<usize> where Self: Sized + ExactSizeIterator + DoubleEndedIterator { let mut n = self.len(); while let Some(v) = self.next_back() { n -= 1; if f(v) { return Some(n) } } None }
    fn max(self) -> Option<Self::Item> where Self: Sized, Self::Item: Ord { self.reduce(|a, b| if b < a { a } else { b }) }
    fn min(self) -> Option<Self::Item> where Self: Sized, Self::Item: Ord { self.reduce(|a, b| if b < a { b } else { a }) }
    fn max_by_key<B: Ord, F: FnMut(&Self::Item) -> B>(mut self, mut f: F) -> Option<Self::Item> where Self: Sized {
        let mut best = self.next()?;
        let mut key = f(&best);
        while let Some(v) = self.next() { let k = f(&v); if !(k < key) { best = v; key = k; } }
        Some(best)
    }
    fn min_by_key<B: Ord, F: FnMut(&Self::Item) -> B>(mut self, mut f: F) -> Option<Self::Item> where Self: Sized {
        let mut best = self.next()?;
        let mut key = f(&best);
        while let Some(v) = self.next() { let k = f(&v); if k < key { best = v; key = k; } }
        Some(best)
    }
    fn max_by<F: FnMut(&Self::Item, &Self::Item) -> Ordering>(self, mut f: F) -> Option<Self::Item> where Self: Sized { self.reduce(|a, b| if f(&a, &b) == Ordering::Greater { a } else { b }) }
    fn min_by<F: FnMut(&Self::Item, &Self::Item) -> Ordering>(self, mut f: F) -> Option<Self::Item> where Self: Sized { self.reduce(|a, b| if f(&a, &b) == Ordering::Greater { b } else { a }) }
    #[inline]
    fn rev(self) -> Rev<Self> where Self: Sized + DoubleEndedIterator { Rev { of: self } }
    fn unzip<A, B, FA: Default + Extend<A>, FB: Default + Extend<B>>(self) -> (FA, FB) where Self: Sized + Iterator<Item = (A, B)> {
        let (mut a, mut b) = (FA::default(), FB::default());
        for (x, y) in self { a.extend_one(x); b.extend_one(y); }
        (a, b)
    }
    #[inline]
    fn copied<T: Copy>(self) -> Copied<Self> where Self: Sized + Iterator<Item = &T> { Copied { of: self } }
    #[inline]
    fn cloned<T: Clone>(self) -> Cloned<Self> where Self: Sized + Iterator<Item = &T> { Cloned { of: self } }
    #[inline]
    fn cycle(self) -> Cycle<Self> where Self: Sized + Clone { Cycle { first: self.clone(), now: self } }
    #[inline]
    fn sum<S: Sum<Self::Item>>(self) -> S where Self: Sized { S::sum(self) }
    #[inline]
    fn product<S: Product<Self::Item>>(self) -> S where Self: Sized { S::product(self) }
    fn cmp<I: IntoIterator<Item = Self::Item>>(mut self, o: I) -> Ordering where Self: Sized, Self::Item: Ord {
        let mut o = o.into_iter();
        loop {
            match (self.next(), o.next()) {
                (None, None) => return Ordering::Equal,
                (None, _) => return Ordering::Less,
                (_, None) => return Ordering::Greater,
                (Some(a), Some(b)) => { let c = a.cmp(&b); if c != Ordering::Equal { return c } }
            }
        }
    }
    fn partial_cmp<I: IntoIterator>(mut self, o: I) -> Option<Ordering> where Self: Sized, Self::Item: PartialOrd<I::Item> {
        let mut o = o.into_iter();
        loop {
            match (self.next(), o.next()) {
                (None, None) => return Some(Ordering::Equal),
                (None, _) => return Some(Ordering::Less),
                (_, None) => return Some(Ordering::Greater),
                (Some(a), Some(b)) => { let c = a.partial_cmp(&b); if c != Some(Ordering::Equal) { return c } }
            }
        }
    }
    fn eq<I: IntoIterator>(mut self, o: I) -> bool where Self: Sized, Self::Item: PartialEq<I::Item> {
        let mut o = o.into_iter();
        loop {
            match (self.next(), o.next()) {
                (None, None) => return true,
                (Some(a), Some(b)) => if !(a == b) { return false },
                _ => return false,
            }
        }
    }
    fn ne<I: IntoIterator>(self, o: I) -> bool where Self: Sized, Self::Item: PartialEq<I::Item> { !self.eq(o) }
    fn is_sorted(mut self) -> bool where Self: Sized, Self::Item: PartialOrd {
        let Some(mut last) = self.next() else { return true };
        while let Some(v) = self.next() { if !(last <= v) { return false } last = v; }
        true
    }
}
/// What a closure can return to stop early: an `Option`, a `Result` or a `ControlFlow`.
pub trait Tried: Sized { type Good; fn good(v: Self::Good) -> Self; fn split(self) -> Result<Self::Good, Self>; }
impl<T> Tried for Option<T> { type Good = T; fn good(v: T) -> Self { Some(v) } #[inline] fn split(self) -> Result<T, Self> { match self { Some(v) => Ok(v), None => Err(None) } } }
impl<T, E> Tried for Result<T, E> { type Good = T; fn good(v: T) -> Self { Ok(v) } #[inline] fn split(self) -> Result<T, Self> { match self { Ok(v) => Ok(v), Err(e) => Err(Err(e)) } } }
impl<B, C> Tried for crate::ops::ControlFlow<B, C> {
    type Good = C;
    fn good(v: C) -> Self { crate::ops::ControlFlow::Continue(v) }
    fn split(self) -> Result<C, Self> { match self { crate::ops::ControlFlow::Continue(v) => Ok(v), b => Err(b) } }
}

pub trait DoubleEndedIterator: Iterator {
    fn next_back(&mut self) -> Option<Self::Item>;
    #[inline]
    fn nth_back(&mut self, mut n: usize) -> Option<Self::Item> { while n > 0 { self.next_back()?; n -= 1; } self.next_back() }
    #[inline]
    fn rfind<P: FnMut(&Self::Item) -> bool>(&mut self, mut f: P) -> Option<Self::Item> where Self: Sized { while let Some(v) = self.next_back() { if f(&v) { return Some(v) } } None }
    #[inline]
    fn rfold<B, F: FnMut(B, Self::Item) -> B>(mut self, start: B, mut f: F) -> B where Self: Sized { let mut all = start; while let Some(v) = self.next_back() { all = f(all, v); } all }
}
pub trait ExactSizeIterator: Iterator { #[inline] fn len(&self) -> usize { self.size_hint().0 } #[inline] fn is_empty(&self) -> bool { self.len() == 0 } }
pub trait FusedIterator: Iterator {}
impl<I: Iterator + ?Sized> Iterator for &mut I { type Item = I::Item; #[inline] fn next(&mut self) -> Option<I::Item> { (**self).next() } #[inline] fn nth(&mut self, n: usize) -> Option<I::Item> { (**self).nth(n) } fn size_hint(&self) -> (usize, Option<usize>) { (**self).size_hint() } }
impl<I: DoubleEndedIterator + ?Sized> DoubleEndedIterator for &mut I { #[inline] fn next_back(&mut self) -> Option<I::Item> { (**self).next_back() } }
impl<I: ExactSizeIterator + ?Sized> ExactSizeIterator for &mut I {}

#[lang = "into_iterator"]
pub trait IntoIterator { type Item; type IntoIter: Iterator<Item = Self::Item>; fn into_iter(self) -> Self::IntoIter; }
impl<I: Iterator> IntoIterator for I { type Item = I::Item; type IntoIter = I; #[inline] fn into_iter(self) -> I { self } }
pub trait FromIterator<A>: Sized { fn from_iter<T: IntoIterator<Item = A>>(i: T) -> Self; }
pub trait Extend<A> { fn extend<T: IntoIterator<Item = A>>(&mut self, i: T); fn extend_one(&mut self, v: A) { self.extend(Some(v)); } }
impl<A, B, EA: Default + Extend<A>, EB: Default + Extend<B>> FromIterator<(A, B)> for (EA, EB) { fn from_iter<T: IntoIterator<Item = (A, B)>>(i: T) -> Self { i.into_iter().unzip() } }
impl FromIterator<()> for () { fn from_iter<T: IntoIterator<Item = ()>>(i: T) { i.into_iter().for_each(|_| {}) } }

pub trait Sum<A = Self>: Sized { fn sum<I: Iterator<Item = A>>(i: I) -> Self; }
pub trait Product<A = Self>: Sized { fn product<I: Iterator<Item = A>>(i: I) -> Self; }
macro_rules! sums {
    ($($t:ty = $zero:expr, $one:expr;)*) => { $(
        impl Sum for $t { #[inline] fn sum<I: Iterator<Item = $t>>(i: I) -> $t { i.fold($zero, |a, b| a + b) } }
        impl Sum<&$t> for $t { #[inline] fn sum<I: Iterator<Item = &$t>>(i: I) -> $t { i.fold($zero, |a, b| a + *b) } }
        impl Product for $t { #[inline] fn product<I: Iterator<Item = $t>>(i: I) -> $t { i.fold($one, |a, b| a * b) } }
        impl Product<&$t> for $t { #[inline] fn product<I: Iterator<Item = &$t>>(i: I) -> $t { i.fold($one, |a, b| a * *b) } }
    )* };
}
sums! { u8 = 0, 1; u16 = 0, 1; u32 = 0, 1; u64 = 0, 1; u128 = 0, 1; usize = 0, 1; i8 = 0, 1; i16 = 0, 1; i32 = 0, 1; i64 = 0, 1; i128 = 0, 1; isize = 0, 1; f32 = -0.0, 1.0; f64 = -0.0, 1.0; }

#[derive(Clone)]
pub struct Map<I, F> { of: I, f: F }
impl<B, I: Iterator, F: FnMut(I::Item) -> B> Iterator for Map<I, F> { type Item = B; #[inline] fn fold<A, G: FnMut(A, Self::Item) -> A>(self, start: A, mut g: G) -> A { let mut f = self.f; self.of.fold(start, |a, v| g(a, f(v))) } #[inline] fn next(&mut self) -> Option<B> { match self.of.next() { Some(v) => Some((self.f)(v)), None => None } } #[inline] fn size_hint(&self) -> (usize, Option<usize>) { self.of.size_hint() } }
impl<B, I: DoubleEndedIterator, F: FnMut(I::Item) -> B> DoubleEndedIterator for Map<I, F> { #[inline] fn rfold<A, G: FnMut(A, Self::Item) -> A>(self, start: A, mut g: G) -> A { let mut f = self.f; self.of.rfold(start, |a, v| g(a, f(v))) } #[inline] fn next_back(&mut self) -> Option<B> { match self.of.next_back() { Some(v) => Some((self.f)(v)), None => None } } }
impl<B, I: ExactSizeIterator, F: FnMut(I::Item) -> B> ExactSizeIterator for Map<I, F> {}

#[derive(Clone)]
pub struct Filter<I, P> { of: I, f: P }
impl<I: Iterator, P: FnMut(&I::Item) -> bool> Iterator for Filter<I, P> { type Item = I::Item; #[inline] fn fold<A, G: FnMut(A, Self::Item) -> A>(self, start: A, mut g: G) -> A { let mut f = self.f; self.of.fold(start, |a, v| if f(&v) { g(a, v) } else { a }) } #[inline] fn count(self) -> usize { let mut f = self.f; self.of.fold(0usize, |n, v| n.wrapping_add(f(&v) as usize)) } #[inline] fn next(&mut self) -> Option<I::Item> { while let Some(v) = self.of.next() { if (self.f)(&v) { return Some(v) } } None } fn size_hint(&self) -> (usize, Option<usize>) { (0, self.of.size_hint().1) } }
impl<I: DoubleEndedIterator, P: FnMut(&I::Item) -> bool> DoubleEndedIterator for Filter<I, P> { #[inline] fn rfold<A, G: FnMut(A, Self::Item) -> A>(self, start: A, mut g: G) -> A { let mut f = self.f; self.of.rfold(start, |a, v| if f(&v) { g(a, v) } else { a }) } #[inline] fn next_back(&mut self) -> Option<I::Item> { while let Some(v) = self.of.next_back() { if (self.f)(&v) { return Some(v) } } None } }

#[derive(Clone)]
pub struct FilterMap<I, F> { of: I, f: F }
impl<B, I: Iterator, F: FnMut(I::Item) -> Option<B>> Iterator for FilterMap<I, F> { type Item = B; #[inline] fn fold<A, G: FnMut(A, Self::Item) -> A>(self, start: A, mut g: G) -> A { let mut f = self.f; self.of.fold(start, |a, v| match f(v) { Some(v) => g(a, v), None => a }) } #[inline] fn next(&mut self) -> Option<B> { while let Some(v) = self.of.next() { if let Some(b) = (self.f)(v) { return Some(b) } } None } fn size_hint(&self) -> (usize, Option<usize>) { (0, self.of.size_hint().1) } }
impl<B, I: DoubleEndedIterator, F: FnMut(I::Item) -> Option<B>> DoubleEndedIterator for FilterMap<I, F> { #[inline] fn next_back(&mut self) -> Option<B> { while let Some(v) = self.of.next_back() { if let Some(b) = (self.f)(v) { return Some(b) } } None } }

#[derive(Clone)]
pub struct Enumerate<I> { of: I, n: usize }
impl<I: Iterator> Iterator for Enumerate<I> { type Item = (usize, I::Item); #[inline] fn fold<A, G: FnMut(A, Self::Item) -> A>(self, start: A, mut g: G) -> A { let mut n = self.n; self.of.fold(start, |a, v| { let i = n; n = i + 1; g(a, (i, v)) }) } #[inline] fn count(self) -> usize { self.of.count() } #[inline] fn nth(&mut self, k: usize) -> Option<(usize, I::Item)> { let v = self.of.nth(k)?; let n = self.n + k; self.n = n + 1; Some((n, v)) } #[inline] fn next(&mut self) -> Option<(usize, I::Item)> { let v = self.of.next()?; let n = self.n; self.n = n + 1; Some((n, v)) } #[inline] fn size_hint(&self) -> (usize, Option<usize>) { self.of.size_hint() } }
impl<I: ExactSizeIterator + DoubleEndedIterator> DoubleEndedIterator for Enumerate<I> { #[inline] fn next_back(&mut self) -> Option<(usize, I::Item)> { let v = self.of.next_back()?; let n = self.of.len(); Some((self.n + n, v)) } }
impl<I: ExactSizeIterator> ExactSizeIterator for Enumerate<I> {}

#[derive(Clone)]
pub struct Rev<I> { of: I }
impl<I: DoubleEndedIterator> Iterator for Rev<I> { type Item = I::Item; #[inline] fn fold<A, G: FnMut(A, Self::Item) -> A>(self, start: A, g: G) -> A { self.of.rfold(start, g) } #[inline] fn nth(&mut self, n: usize) -> Option<I::Item> { self.of.nth_back(n) } #[inline] fn next(&mut self) -> Option<I::Item> { self.of.next_back() } #[inline] fn size_hint(&self) -> (usize, Option<usize>) { self.of.size_hint() } }
impl<I: DoubleEndedIterator> DoubleEndedIterator for Rev<I> { #[inline] fn rfold<A, G: FnMut(A, Self::Item) -> A>(self, start: A, g: G) -> A { self.of.fold(start, g) } #[inline] fn nth_back(&mut self, n: usize) -> Option<I::Item> { self.of.nth(n) } #[inline] fn next_back(&mut self) -> Option<I::Item> { self.of.next() } }
impl<I: ExactSizeIterator + DoubleEndedIterator> ExactSizeIterator for Rev<I> {}

#[derive(Clone)]
pub struct Copied<I> { of: I }
impl<T: Copy, I: Iterator<Item = &T>> Iterator for Copied<I> { type Item = T; #[inline] fn fold<A, G: FnMut(A, Self::Item) -> A>(self, start: A, mut g: G) -> A { self.of.fold(start, |a, v| g(a, *v)) } #[inline] fn count(self) -> usize { self.of.count() } #[inline] fn nth(&mut self, n: usize) -> Option<T> { match self.of.nth(n) { Some(v) => Some(*v), None => None } } #[inline] fn next(&mut self) -> Option<T> { match self.of.next() { Some(v) => Some(*v), None => None } } #[inline] fn size_hint(&self) -> (usize, Option<usize>) { self.of.size_hint() } }
impl<T: Copy, I: DoubleEndedIterator<Item = &T>> DoubleEndedIterator for Copied<I> { #[inline] fn rfold<A, G: FnMut(A, Self::Item) -> A>(self, start: A, mut g: G) -> A { self.of.rfold(start, |a, v| g(a, *v)) } #[inline] fn nth_back(&mut self, n: usize) -> Option<T> { match self.of.nth_back(n) { Some(v) => Some(*v), None => None } } #[inline] fn next_back(&mut self) -> Option<T> { match self.of.next_back() { Some(v) => Some(*v), None => None } } }
impl<T: Copy, I: ExactSizeIterator<Item = &T>> ExactSizeIterator for Copied<I> {}
#[derive(Clone)]
pub struct Cloned<I> { of: I }
impl<T: Clone, I: Iterator<Item = &T>> Iterator for Cloned<I> { type Item = T; #[inline] fn fold<A, G: FnMut(A, Self::Item) -> A>(self, start: A, mut g: G) -> A { self.of.fold(start, |a, v| g(a, v.clone())) } #[inline] fn next(&mut self) -> Option<T> { match self.of.next() { Some(v) => Some(v.clone()), None => None } } #[inline] fn size_hint(&self) -> (usize, Option<usize>) { self.of.size_hint() } }
impl<T: Clone, I: DoubleEndedIterator<Item = &T>> DoubleEndedIterator for Cloned<I> { #[inline] fn next_back(&mut self) -> Option<T> { match self.of.next_back() { Some(v) => Some(v.clone()), None => None } } }
impl<T: Clone, I: ExactSizeIterator<Item = &T>> ExactSizeIterator for Cloned<I> {}

#[derive(Clone)]
pub struct Zip<A, B> { a: A, b: B }
impl<A: Iterator, B: Iterator> Iterator for Zip<A, B> {
    type Item = (A::Item, B::Item);
    #[inline]
    fn next(&mut self) -> Option<(A::Item, B::Item)> { let a = self.a.next()?; let b = self.b.next()?; Some((a, b)) }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let ((a, x), (b, y)) = (self.a.size_hint(), self.b.size_hint());
        (a.min(b), match (x, y) { (Some(x), Some(y)) => Some(x.min(y)), (x, None) => x, (None, y) => y })
    }
}
impl<A: DoubleEndedIterator + ExactSizeIterator, B: DoubleEndedIterator + ExactSizeIterator> DoubleEndedIterator for Zip<A, B> {
    fn next_back(&mut self) -> Option<(A::Item, B::Item)> {
        let (a, b) = (self.a.len(), self.b.len());
        for _ in b..a { self.a.next_back(); }
        for _ in a..b { self.b.next_back(); }
        Some((self.a.next_back()?, self.b.next_back()?))
    }
}
impl<A: ExactSizeIterator, B: ExactSizeIterator> ExactSizeIterator for Zip<A, B> {}
#[inline]
pub fn zip<A: IntoIterator, B: IntoIterator>(a: A, b: B) -> Zip<A::IntoIter, B::IntoIter> { a.into_iter().zip(b) }

#[derive(Clone)]
pub struct Chain<A, B> { a: Option<A>, b: Option<B> }
impl<A: Iterator, B: Iterator<Item = A::Item>> Iterator for Chain<A, B> {
    type Item = A::Item; 
    #[inline]
    fn fold<C, G: FnMut(C, Self::Item) -> C>(self, start: C, mut g: G) -> C {
        let mut all = start;
        if let Some(a) = self.a { all = a.fold(all, &mut g); }
        if let Some(b) = self.b { all = b.fold(all, g); }
        all
    }
    fn nth(&mut self, mut n: usize) -> Option<A::Item> {
        if let Some(a) = &mut self.a { while let Some(v) = a.next() { if n == 0 { return Some(v) } n -= 1; } self.a = None; }
        match &mut self.b { Some(b) => b.nth(n), None => None }
    }
    #[inline]
    fn next(&mut self) -> Option<A::Item> {
        if let Some(a) = &mut self.a { if let Some(v) = a.next() { return Some(v) } self.a = None; }
        match &mut self.b { Some(b) => b.next(), None => None }
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let (a, x) = self.a.as_ref().map_or((0, Some(0)), |a| a.size_hint());
        let (b, y) = self.b.as_ref().map_or((0, Some(0)), |b| b.size_hint());
        (a.saturating_add(b), match (x, y) { (Some(x), Some(y)) => x.checked_add(y), _ => None })
    }
}
impl<A: DoubleEndedIterator, B: DoubleEndedIterator<Item = A::Item>> DoubleEndedIterator for Chain<A, B> {
    #[inline]
    fn next_back(&mut self) -> Option<A::Item> {
        if let Some(b) = &mut self.b { if let Some(v) = b.next_back() { return Some(v) } self.b = None; }
        match &mut self.a { Some(a) => a.next_back(), None => None }
    }
}

pub struct Peekable<I: Iterator> { of: I, seen: Option<Option<I::Item>> }
impl<I: Iterator + Clone> Clone for Peekable<I> where I::Item: Clone { fn clone(&self) -> Self { Peekable { of: self.of.clone(), seen: self.seen.clone() } } }
impl<I: Iterator> Peekable<I> {
    #[inline]
    pub fn peek(&mut self) -> Option<&I::Item> { if self.seen.is_none() { self.seen = Some(self.of.next()); } match &self.seen { Some(Some(v)) => Some(v), _ => None } }
    #[inline]
    pub fn peek_mut(&mut self) -> Option<&mut I::Item> { if self.seen.is_none() { self.seen = Some(self.of.next()); } match &mut self.seen { Some(Some(v)) => Some(v), _ => None } }
    #[inline]
    pub fn next_if(&mut self, f: impl FnOnce(&I::Item) -> bool) -> Option<I::Item> {
        match self.next() { Some(v) => if f(&v) { Some(v) } else { self.seen = Some(Some(v)); None }, None => { self.seen = Some(None); None } }
    }
    pub fn next_if_eq<T: ?Sized>(&mut self, v: &T) -> Option<I::Item> where I::Item: PartialEq<T> { self.next_if(|n| n == v) }
}
impl<I: Iterator> Iterator for Peekable<I> {
    type Item = I::Item;
    #[inline]
    fn next(&mut self) -> Option<I::Item> { match self.seen.take() { Some(v) => v, None => self.of.next() } }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let more = match &self.seen { Some(None) => return (0, Some(0)), Some(Some(_)) => 1, None => 0 };
        let (a, b) = self.of.size_hint();
        (a.saturating_add(more), b.map(|b| b + more))
    }
}
impl<I: DoubleEndedIterator> DoubleEndedIterator for Peekable<I> {
    fn next_back(&mut self) -> Option<I::Item> { match &self.seen { Some(None) => None, Some(Some(_)) => self.of.next_back().or_else(|| self.seen.take().flatten()), None => self.of.next_back() } }
}
impl<I: ExactSizeIterator> ExactSizeIterator for Peekable<I> {}

#[derive(Clone)]
pub struct Skip<I> { of: I, n: usize }
impl<I: Iterator> Iterator for Skip<I> {
    type Item = I::Item; 
    #[inline]
    fn fold<A, G: FnMut(A, Self::Item) -> A>(mut self, start: A, g: G) -> A { if self.n > 0 && self.of.nth(self.n - 1).is_none() { return start } self.of.fold(start, g) }
    #[inline]
    fn nth(&mut self, k: usize) -> Option<I::Item> { if self.n > 0 { let n = crate::mem::take(&mut self.n); if self.of.nth(n - 1).is_none() { return None } } self.of.nth(k) }
    #[inline]
    fn next(&mut self) -> Option<I::Item> { if self.n > 0 { let n = crate::mem::take(&mut self.n); self.of.nth(n) } else { self.of.next() } }
    fn size_hint(&self) -> (usize, Option<usize>) { let (a, b) = self.of.size_hint(); (a.saturating_sub(self.n), b.map(|b| b.saturating_sub(self.n))) }
}
impl<I: DoubleEndedIterator + ExactSizeIterator> DoubleEndedIterator for Skip<I> { fn next_back(&mut self) -> Option<I::Item> { if self.of.len() > self.n { self.of.next_back() } else { None } } }
impl<I: ExactSizeIterator> ExactSizeIterator for Skip<I> {}

#[derive(Clone)]
pub struct Take<I> { of: I, n: usize }
impl<I: Iterator> Iterator for Take<I> {
    type Item = I::Item; 
    #[inline]
    fn nth(&mut self, k: usize) -> Option<I::Item> { if k < self.n { self.n -= k + 1; self.of.nth(k) } else { if self.n > 0 { let n = crate::mem::take(&mut self.n); self.of.nth(n - 1); } None } }
    #[inline]
    fn next(&mut self) -> Option<I::Item> { if self.n == 0 { None } else { self.n -= 1; self.of.next() } }
    fn size_hint(&self) -> (usize, Option<usize>) { let (a, b) = self.of.size_hint(); (a.min(self.n), Some(b.map_or(self.n, |b| b.min(self.n)))) }
}
impl<I: DoubleEndedIterator + ExactSizeIterator> DoubleEndedIterator for Take<I> {
    fn next_back(&mut self) -> Option<I::Item> {
        if self.n == 0 { return None }
        while self.of.len() > self.n { self.of.next_back(); }
        self.n -= 1;
        let v = self.of.next_back();
        if self.n > self.of.len() { self.n = self.of.len(); }
        v
    }
}
impl<I: ExactSizeIterator> ExactSizeIterator for Take<I> {}

#[derive(Clone)]
pub struct SkipWhile<I, P> { of: I, f: P, done: bool }
impl<I: Iterator, P: FnMut(&I::Item) -> bool> Iterator for SkipWhile<I, P> { type Item = I::Item; fn next(&mut self) -> Option<I::Item> { loop { let v = self.of.next()?; if self.done || !(self.f)(&v) { self.done = true; return Some(v) } } } }
#[derive(Clone)]
pub struct TakeWhile<I, P> { of: I, f: P, done: bool }
impl<I: Iterator, P: FnMut(&I::Item) -> bool> Iterator for TakeWhile<I, P> { type Item = I::Item; #[inline] fn next(&mut self) -> Option<I::Item> { if self.done { return None } let v = self.of.next()?; if (self.f)(&v) { Some(v) } else { self.done = true; None } } }
#[derive(Clone)]
pub struct MapWhile<I, P> { of: I, f: P }
impl<B, I: Iterator, P: FnMut(I::Item) -> Option<B>> Iterator for MapWhile<I, P> { type Item = B; #[inline] fn next(&mut self) -> Option<B> { (self.f)(self.of.next()?) } }
#[derive(Clone)]
pub struct Scan<I, S, F> { of: I, state: S, f: F }
impl<B, S, I: Iterator, F: FnMut(&mut S, I::Item) -> Option<B>> Iterator for Scan<I, S, F> { type Item = B; #[inline] fn next(&mut self) -> Option<B> { let v = self.of.next()?; (self.f)(&mut self.state, v) } }
#[derive(Clone)]
pub struct Inspect<I, F> { of: I, f: F }
impl<I: Iterator, F: FnMut(&I::Item)> Iterator for Inspect<I, F> { type Item = I::Item; fn next(&mut self) -> Option<I::Item> { let v = self.of.next()?; (self.f)(&v); Some(v) } fn size_hint(&self) -> (usize, Option<usize>) { self.of.size_hint() } }
#[derive(Clone)]
pub struct Fuse<I> { of: Option<I> }
impl<I: Iterator> Iterator for Fuse<I> { type Item = I::Item; fn next(&mut self) -> Option<I::Item> { let v = self.of.as_mut()?.next(); if v.is_none() { self.of = None; } v } }
#[derive(Clone)]
pub struct Cycle<I> { first: I, now: I }
impl<I: Iterator + Clone> Iterator for Cycle<I> { type Item = I::Item; fn next(&mut self) -> Option<I::Item> { match self.now.next() { None => { self.now = self.first.clone(); self.now.next() } v => v } } }

#[derive(Clone)]
pub struct StepBy<I> { of: I, step: usize, first: bool }
impl<I: Iterator> Iterator for StepBy<I> {
    type Item = I::Item;
    #[inline]
    fn next(&mut self) -> Option<I::Item> { if self.first { self.first = false; self.of.next() } else { self.of.nth(self.step) } }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let (a, b) = self.of.size_hint();
        let n = self.step + 1;
        if self.first { (if a == 0 { 0 } else { 1 + (a - 1) / n }, b.map(|b| if b == 0 { 0 } else { 1 + (b - 1) / n })) } else { (a / n, b.map(|b| b / n)) }
    }
}
impl<I: DoubleEndedIterator + ExactSizeIterator> DoubleEndedIterator for StepBy<I> {
    fn next_back(&mut self) -> Option<I::Item> {
        let n = self.of.len();
        let extra = if self.first { if n == 0 { 0 } else { (n - 1) % (self.step + 1) } } else { n % (self.step + 1) };
        if !self.first && n <= self.step { return None }
        self.of.nth_back(extra)
    }
}
impl<I: ExactSizeIterator> ExactSizeIterator for StepBy<I> {}

pub struct FlatMap<I, U: IntoIterator, F> { of: I, f: F, front: Option<U::IntoIter>, back: Option<U::IntoIter> }
impl<I: Clone, U: IntoIterator, F: Clone> Clone for FlatMap<I, U, F> where U::IntoIter: Clone { fn clone(&self) -> Self { FlatMap { of: self.of.clone(), f: self.f.clone(), front: self.front.clone(), back: self.back.clone() } } }
impl<I: Iterator, U: IntoIterator, F: FnMut(I::Item) -> U> Iterator for FlatMap<I, U, F> {
    type Item = U::Item; 
    #[inline]
    fn fold<A, G: FnMut(A, Self::Item) -> A>(self, start: A, mut g: G) -> A {
        let mut f = self.f; let mut all = start;
        if let Some(i) = self.front { all = i.fold(all, &mut g); }
        all = self.of.fold(all, |a, v| f(v).into_iter().fold(a, &mut g));
        if let Some(i) = self.back { all = i.fold(all, g); }
        all
    }
    #[inline]
    fn next(&mut self) -> Option<U::Item> {
        loop {
            if let Some(i) = &mut self.front { if let Some(v) = i.next() { return Some(v) } self.front = None; }
            match self.of.next() { Some(v) => self.front = Some((self.f)(v).into_iter()), None => return match &mut self.back { Some(b) => b.next(), None => None } }
        }
    }
    fn size_hint(&self) -> (usize, Option<usize>) { (self.front.as_ref().map_or(0, |f| f.size_hint().0), None) }
}
impl<I: DoubleEndedIterator, U: IntoIterator, F: FnMut(I::Item) -> U> DoubleEndedIterator for FlatMap<I, U, F> where U::IntoIter: DoubleEndedIterator {
    #[inline]
    fn next_back(&mut self) -> Option<U::Item> {
        loop {
            if let Some(i) = &mut self.back { if let Some(v) = i.next_back() { return Some(v) } self.back = None; }
            match self.of.next_back() { Some(v) => self.back = Some((self.f)(v).into_iter()), None => return match &mut self.front { Some(b) => b.next_back(), None => None } }
        }
    }
}
pub struct Flatten<I, U: IntoIterator> { of: I, front: Option<U::IntoIter>, back: Option<U::IntoIter> }
impl<I: Clone, U: IntoIterator> Clone for Flatten<I, U> where U::IntoIter: Clone { fn clone(&self) -> Self { Flatten { of: self.of.clone(), front: self.front.clone(), back: self.back.clone() } } }
impl<U: IntoIterator, I: Iterator<Item = U>> Iterator for Flatten<I, U> {
    type Item = U::Item; 
    #[inline]
    fn fold<A, G: FnMut(A, Self::Item) -> A>(self, start: A, mut g: G) -> A {
        let mut all = start;
        if let Some(i) = self.front { all = i.fold(all, &mut g); }
        all = self.of.fold(all, |a, v| v.into_iter().fold(a, &mut g));
        if let Some(i) = self.back { all = i.fold(all, g); }
        all
    }
    #[inline]
    fn next(&mut self) -> Option<U::Item> {
        loop {
            if let Some(i) = &mut self.front { if let Some(v) = i.next() { return Some(v) } self.front = None; }
            match self.of.next() { Some(v) => self.front = Some(v.into_iter()), None => return match &mut self.back { Some(b) => b.next(), None => None } }
        }
    }
}
impl<U: IntoIterator, I: DoubleEndedIterator<Item = U>> DoubleEndedIterator for Flatten<I, U> where U::IntoIter: DoubleEndedIterator {
    #[inline]
    fn next_back(&mut self) -> Option<U::Item> {
        loop {
            if let Some(i) = &mut self.back { if let Some(v) = i.next_back() { return Some(v) } self.back = None; }
            match self.of.next_back() { Some(v) => self.back = Some(v.into_iter()), None => return match &mut self.front { Some(b) => b.next_back(), None => None } }
        }
    }
}

pub type Once<T> = crate::option::IntoIter<T>;
#[inline]
pub fn once<T>(v: T) -> Once<T> { Some(v).into_iter() }
#[inline]
pub fn empty<T>() -> Once<T> { None.into_iter() }
#[derive(Clone)]
pub struct Repeat<T> { v: T }
impl<T: Clone> Iterator for Repeat<T> { type Item = T; #[inline] fn next(&mut self) -> Option<T> { Some(self.v.clone()) } }
pub fn repeat<T: Clone>(v: T) -> Repeat<T> { Repeat { v } }
#[derive(Clone)]
pub struct RepeatN<T> { v: T, n: usize }
impl<T: Clone> Iterator for RepeatN<T> { type Item = T; #[inline] fn next(&mut self) -> Option<T> { if self.n == 0 { return None } self.n -= 1; Some(self.v.clone()) } fn size_hint(&self) -> (usize, Option<usize>) { (self.n, Some(self.n)) } }
impl<T: Clone> DoubleEndedIterator for RepeatN<T> { fn next_back(&mut self) -> Option<T> { self.next() } }
impl<T: Clone> ExactSizeIterator for RepeatN<T> {}
pub fn repeat_n<T: Clone>(v: T, n: usize) -> RepeatN<T> { RepeatN { v, n } }
pub struct RepeatWith<F> { f: F }
impl<T, F: FnMut() -> T> Iterator for RepeatWith<F> { type Item = T; fn next(&mut self) -> Option<T> { Some((self.f)()) } }
pub fn repeat_with<T, F: FnMut() -> T>(f: F) -> RepeatWith<F> { RepeatWith { f } }
pub struct FromFn<F> { f: F }
impl<T, F: FnMut() -> Option<T>> Iterator for FromFn<F> { type Item = T; #[inline] fn next(&mut self) -> Option<T> { (self.f)() } }
pub fn from_fn<T, F: FnMut() -> Option<T>>(f: F) -> FromFn<F> { FromFn { f } }
pub struct Successors<T, F> { next: Option<T>, f: F }
impl<T, F: FnMut(&T) -> Option<T>> Iterator for Successors<T, F> { type Item = T; fn next(&mut self) -> Option<T> { let v = self.next.take()?; self.next = (self.f)(&v); Some(v) } }
pub fn successors<T, F: FnMut(&T) -> Option<T>>(first: Option<T>, f: F) -> Successors<T, F> { Successors { next: first, f } }

/// Something that ranges can count through.
pub trait Step: Clone + PartialOrd { fn up(&self, n: usize) -> Option<Self>; fn down(&self, n: usize) -> Option<Self>; fn between(a: &Self, b: &Self) -> usize; fn up_one(&self) -> Self; fn down_one(&self) -> Self; }
macro_rules! steps {
    ($($t:ident $u:ident)*) => { $(impl Step for $t {
        #[inline] fn up(&self, n: usize) -> Option<$t> { let m = n as $u; if m as usize != n { return None } let r = self.wrapping_add(m as $t); if r >= *self { Some(r) } else { None } }
        #[inline] fn down(&self, n: usize) -> Option<$t> { let m = n as $u; if m as usize != n { return None } let r = self.wrapping_sub(m as $t); if r <= *self { Some(r) } else { None } }
        #[inline] fn between(a: &$t, b: &$t) -> usize { if *a < *b { b.wrapping_sub(*a) as $u as usize } else { 0 } }
        #[inline] fn up_one(&self) -> $t { self.wrapping_add(1) }
        #[inline] fn down_one(&self) -> $t { self.wrapping_sub(1) }
    })* };
}
steps!(u8 u8 u16 u16 u32 u32 u64 u64 usize usize i8 u8 i16 u16 i32 u32 i64 u64 isize usize u128 u128 i128 u128);
impl Step for char {
    fn up(&self, n: usize) -> Option<char> { let mut c = (*self as u32).up(n)?; if (*self as u32) < 0xd800 && c >= 0xd800 { c += 0x800; } char::from_u32(c) }
    fn down(&self, n: usize) -> Option<char> { let mut c = (*self as u32).down(n)?; if (*self as u32) >= 0xe000 && c < 0xe000 { c -= 0x800; } char::from_u32(c) }
    fn between(a: &char, b: &char) -> usize { let n = u32::between(&(*a as u32), &(*b as u32)); if (*a as u32) < 0xd800 && (*b as u32) >= 0xe000 { n - 0x800 } else { n } }
    fn up_one(&self) -> char { self.up(1).unwrap_or('\0') }
    fn down_one(&self) -> char { self.down(1).unwrap_or('\0') }
}
use crate::ops::{Range, RangeFrom, RangeInclusive};
impl<T: Step> Iterator for Range<T> {
    type Item = T;
    #[inline]
    fn next(&mut self) -> Option<T> { if self.start < self.end { let n = self.start.up_one(); Some(crate::mem::replace(&mut self.start, n)) } else { None } }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) { let n = T::between(&self.start, &self.end); (n, Some(n)) }
    #[inline]
    fn nth(&mut self, n: usize) -> Option<T> {
        if let Some(v) = self.start.up(n) { if v < self.end { self.start = v.up_one(); return Some(v) } }
        self.start = self.end.clone();
        None
    }
}
impl<T: Step> DoubleEndedIterator for Range<T> {
    #[inline]
    fn next_back(&mut self) -> Option<T> { if self.start < self.end { self.end = self.end.down_one(); Some(self.end.clone()) } else { None } }
    #[inline]
    fn nth_back(&mut self, n: usize) -> Option<T> {
        if let Some(v) = self.end.down(n) { if v > self.start { self.end = v.down_one(); return Some(self.end.clone()) } }
        self.end = self.start.clone();
        None
    }
}
impl<T: Step> ExactSizeIterator for Range<T> {}
impl<T: Step> Iterator for RangeInclusive<T> {
    type Item = T;
    /// Knows that the last one is the last without having to look that up for each.
    #[inline]
    fn fold<A, G: FnMut(A, T) -> A>(self, start: A, mut g: G) -> A {
        if self.done || !(self.start <= self.end) { return start }
        let (mut all, mut v, end) = (start, self.start, self.end);
        while v < end { let n = v.up_one(); all = g(all, crate::mem::replace(&mut v, n)); }
        g(all, v)
    }
    #[inline]
    fn next(&mut self) -> Option<T> {
        if self.done || !(self.start <= self.end) { return None }
        if self.start < self.end { let n = self.start.up_one(); Some(crate::mem::replace(&mut self.start, n)) } else { self.done = true; Some(self.start.clone()) }
    }
    fn size_hint(&self) -> (usize, Option<usize>) { if self.is_empty() { (0, Some(0)) } else { let n = T::between(&self.start, &self.end).saturating_add(1); (n, Some(n)) } }
    #[inline]
    fn nth(&mut self, n: usize) -> Option<T> {
        if !self.is_empty() { if let Some(v) = self.start.up(n) { if v < self.end { self.start = v.up_one(); return Some(v) } if v == self.end { self.start = v.clone(); self.done = true; return Some(v) } } }
        self.done = true;
        None
    }
}
impl<T: Step> DoubleEndedIterator for RangeInclusive<T> {
    #[inline]
    fn rfold<A, G: FnMut(A, T) -> A>(self, start: A, mut g: G) -> A {
        if self.done || !(self.start <= self.end) { return start }
        let (mut all, mut v, first) = (start, self.end, self.start);
        while first < v { let n = v.down_one(); all = g(all, crate::mem::replace(&mut v, n)); }
        g(all, v)
    }
    #[inline]
    fn next_back(&mut self) -> Option<T> {
        if self.done || !(self.start <= self.end) { return None }
        if self.start < self.end { let n = self.end.down_one(); Some(crate::mem::replace(&mut self.end, n)) } else { self.done = true; Some(self.end.clone()) }
    }
}
impl<T: Step> ExactSizeIterator for RangeInclusive<T> {}
impl<T: Step> Iterator for RangeFrom<T> {
    type Item = T;
    #[inline]
    fn next(&mut self) -> Option<T> { let n = self.start.up(1).expect("a range without an end went too far"); Some(crate::mem::replace(&mut self.start, n)) }
    fn size_hint(&self) -> (usize, Option<usize>) { (usize::MAX, None) }
    #[inline]
    fn nth(&mut self, n: usize) -> Option<T> { let v = self.start.up(n)?; self.start = v.up_one(); Some(v) }
}
