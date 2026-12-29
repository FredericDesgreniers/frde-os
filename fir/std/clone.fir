#[lang = "clone"]
pub trait Clone: Sized {
    fn clone(&self) -> Self;
    fn clone_from(&mut self, other: &Self) { *self = other.clone(); }
}
impl<T: Clone, const N: usize> Clone for [T; N] {
    fn clone(&self) -> Self { crate::array::from_fn(|i| self[i].clone()) }
}
