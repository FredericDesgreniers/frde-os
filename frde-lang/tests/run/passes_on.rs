//! What is made of other iterators passes `fold`, `rfold`, `nth` and `nth_back` on to them, because they can know a shorter way than one after the other.
use std::cell::Cell;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Asked { next: u32, fold: u32, rfold: u32, nth: u32, nth_back: u32 }
#[derive(Clone)]
struct Numbers<'a> { left: std::ops::Range<usize>, asked: &'a Cell<Asked> }
impl Numbers<'_> {
    fn count_it(&self, f: fn(&mut Asked)) {
        let mut a = self.asked.get();
        f(&mut a);
        self.asked.set(a);
    }
}
impl Iterator for Numbers<'_> {
    type Item = &'static usize;
    fn next(&mut self) -> Option<&'static usize> { self.count_it(|a| a.next += 1); self.left.next().map(|n| &ALL[n]) }
    fn nth(&mut self, n: usize) -> Option<&'static usize> { self.count_it(|a| a.nth += 1); self.left.nth(n).map(|n| &ALL[n]) }
    fn fold<A, F: FnMut(A, &'static usize) -> A>(self, start: A, mut f: F) -> A { self.count_it(|a| a.fold += 1); self.left.clone().fold(start, |a, n| f(a, &ALL[n])) }
    fn size_hint(&self) -> (usize, Option<usize>) { self.left.size_hint() }
}
impl DoubleEndedIterator for Numbers<'_> {
    fn next_back(&mut self) -> Option<&'static usize> { self.count_it(|a| a.next += 1); self.left.next_back().map(|n| &ALL[n]) }
    fn nth_back(&mut self, n: usize) -> Option<&'static usize> { self.count_it(|a| a.nth_back += 1); self.left.nth_back(n).map(|n| &ALL[n]) }
    fn rfold<A, F: FnMut(A, &'static usize) -> A>(self, start: A, mut f: F) -> A { self.count_it(|a| a.rfold += 1); self.left.clone().rfold(start, |a, n| f(a, &ALL[n])) }
}
impl ExactSizeIterator for Numbers<'_> {}
static ALL: [usize; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

macro_rules! asks {
    ($($name:literal: $n:ident => $e:expr, $($what:ident $times:literal)*;)*) => { $({
        let asked = Cell::new(Asked::default());
        let $n = Numbers { left: 0..10, asked: &asked };
        println!("{}: {:?}", $name, $e);
        let want = Asked { $($what: $times,)* ..Asked::default() };
        if asked.get() != want { println!("  WRONG: it asked for {:?}", asked.get()); }
    })* };
}

fn main() {
    let in_order = |a: usize, n: usize| (a * 3 + n) % 1009;
    asks! {
        "map": n => n.map(|v| v * 2).fold(0, in_order), fold 1;
        "map from behind": n => n.map(|v| v * 2).rfold(0, in_order), rfold 1;
        "filter": n => n.filter(|v| *v % 2 == 0).fold(0, |a, v| in_order(a, *v)), fold 1;
        "filter from behind": n => n.filter(|v| *v % 2 == 0).rfold(0, |a, v| in_order(a, *v)), rfold 1;
        "filter_map": n => n.filter_map(|v| v.checked_sub(4)).fold(0, in_order), fold 1;
        "enumerate": n => n.enumerate().fold(0, |a, (i, v)| in_order(a, i * v)), fold 1;
        "enumerate, one": n => n.enumerate().nth(4), nth 1;
        "rev": n => n.rev().fold(0, |a, v| in_order(a, *v)), rfold 1;
        "rev from behind": n => n.rev().rfold(0, |a, v| in_order(a, *v)), fold 1;
        "rev, one": n => n.rev().nth(3), nth_back 1;
        "rev, one from behind": n => n.rev().nth_back(3), nth 1;
        "copied": n => n.copied().fold(0, in_order), fold 1;
        "copied from behind": n => n.copied().rfold(0, in_order), rfold 1;
        "copied, one": n => n.copied().nth(4), nth 1;
        "copied, one from behind": n => n.copied().nth_back(4), nth_back 1;
        "cloned": n => n.cloned().fold(0, in_order), fold 1;
        "chain": n => n.clone().chain(n).fold(0, |a, v| in_order(a, *v)), fold 2;
        "chain, one of the second": n => (0..0).map(|n: usize| &ALL[n]).chain(n).nth(4), nth 1;
        "by reference, one": n => { let mut n = n; n.by_ref().skip(4).next() }, nth 1;
        "skip": n => n.skip(3).fold(0, |a, v| in_order(a, *v)), nth 1 fold 1;
        "skip, one": n => n.skip(3).nth(2), nth 2;
        "take, one": n => n.take(5).nth(2), nth 1;
        "flat_map": n => n.flat_map(|v| 0..*v).fold(0, in_order), fold 1;
        "flatten": n => n.map(|v| 0..*v).flatten().fold(0, in_order), fold 1;
        "step_by": n => n.step_by(4).map(|v| *v).collect::<Vec<_>>(), nth 3 next 1;
        "sum": n => n.sum::<usize>(), fold 1;
        "count": n => n.map(|v| v + 1).count(), fold 1;
        "last": n => n.map(|v| v + 1).last(), fold 1;
    }
}
