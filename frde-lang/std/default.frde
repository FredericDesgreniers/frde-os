pub trait Default: Sized {
    fn default() -> Self;
}
macro_rules! zero {
    ($($t:ty = $v:expr,)*) => { $(impl Default for $t { #[inline] fn default() -> $t { $v } })* };
}
zero! {
    u8 = 0, u16 = 0, u32 = 0, u64 = 0, u128 = 0, usize = 0, i8 = 0, i16 = 0, i32 = 0, i64 = 0, i128 = 0, isize = 0,
    f32 = 0.0, f64 = 0.0, bool = false, char = '\0', () = (),
}
impl<T: Default, const N: usize> Default for [T; N] {
    fn default() -> [T; N] { crate::array::from_fn(|_| T::default()) }
}
impl Default for &str { fn default() -> Self { "" } }
impl<T> Default for &[T] { fn default() -> Self { &[] } }
macro_rules! tuple {
    ($($t:ident)*) => { impl<$($t: Default),*> Default for ($($t,)*) { fn default() -> Self { ($($t::default(),)*) } } };
}
tuple!(A);
tuple!(A B);
tuple!(A B C);
tuple!(A B C D);
tuple!(A B C D E);
tuple!(A B C D E F);
impl<T> Default for &mut [T] { fn default() -> Self { &mut [] } }
