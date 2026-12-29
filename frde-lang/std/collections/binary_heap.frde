//! Gives the largest first.
pub struct BinaryHeap<T> { v: Vec<T> }
impl<T> BinaryHeap<T> { pub const fn new() -> Self { BinaryHeap { v: Vec::new() } } pub fn len(&self) -> usize { self.v.len() } pub fn is_empty(&self) -> bool { self.v.is_empty() } pub fn peek(&self) -> Option<&T> { self.v.first() } pub fn into_vec(self) -> Vec<T> { self.v } pub fn iter(&self) -> crate::slice::Iter<T> { self.v.iter() } pub fn clear(&mut self) { self.v.clear() } }
impl<T: Ord> BinaryHeap<T> {
    pub fn push(&mut self, x: T) { self.v.push(x); let mut i = self.v.len() - 1; while i > 0 { let up = (i - 1) / 2; if self.v[i] <= self.v[up] { break } self.v.swap(i, up); i = up; } }
    pub fn pop(&mut self) -> Option<T> {
        if self.v.is_empty() { return None }
        let out = self.v.swap_remove(0);
        let (mut i, n) = (0, self.v.len());
        loop { let mut big = i; for c in [2 * i + 1, 2 * i + 2] { if c < n && self.v[c] > self.v[big] { big = c; } } if big == i { break } self.v.swap(i, big); i = big; }
        Some(out)
    }
    pub fn into_sorted_vec(self) -> Vec<T> { let mut v = self.v; v.sort(); v }
}
impl<T: Ord> Extend<T> for BinaryHeap<T> { fn extend<I: IntoIterator<Item = T>>(&mut self, i: I) { for v in i { self.push(v) } } }
impl<T: Ord> FromIterator<T> for BinaryHeap<T> { fn from_iter<I: IntoIterator<Item = T>>(i: I) -> Self { let mut h = BinaryHeap::new(); h.extend(i); h } }
impl<T: Clone> Clone for BinaryHeap<T> { fn clone(&self) -> Self { BinaryHeap { v: self.v.clone() } } }
impl<T> Default for BinaryHeap<T> { fn default() -> Self { BinaryHeap::new() } }
