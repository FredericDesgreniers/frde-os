//! What the compiler writes itself.
extern "fir" {
    pub fn size_of<T>() -> usize;
    pub fn align_of<T>() -> usize;
    pub fn size_of_val<T: ?Sized>(v: *const T) -> usize;
    pub fn align_of_val<T: ?Sized>(v: *const T) -> usize;
    pub fn needs_drop<T: ?Sized>() -> bool;
    /// A whole number, a letter or a truth value: the same if the bytes are.
    pub fn is_number<T: ?Sized>() -> bool;
    /// It can be copied, by copying its bytes.
    pub fn is_copy<T>() -> bool;
    /// A clone of it is the same bytes.
    pub fn is_plain<T: ?Sized>() -> bool;
    /// Whether two are the same if and only if the number that each of them is is.
    pub fn is_easy<T: ?Sized>() -> bool;
    pub fn type_name<T: ?Sized>() -> &static str;
    pub fn type_id<T: ?Sized>() -> u64;
    pub fn drop_in_place<T: ?Sized>(p: *mut T);
    pub fn read<T>(p: *const T) -> T;
    pub fn write<T>(p: *mut T, v: T);
    pub fn volatile_read<T>(p: *const T) -> T;
    pub fn volatile_write<T>(p: *mut T, v: T);
    /// Counted in values, not bytes. They may overlap.
    pub fn copy<T>(from: *const T, to: *mut T, n: usize);
    pub fn copy_apart<T>(from: *const T, to: *mut T, n: usize);
    pub fn fill_bytes<T>(to: *mut T, b: u8, n: usize);
    pub fn compare_bytes(a: *const u8, b: *const u8, n: usize) -> i32;
    pub fn offset<T>(p: *const T, n: isize) -> *const T;
    pub fn transmute<A, B>(v: A) -> B;
    pub fn uninit<T>() -> T;
    pub fn discriminant<T: ?Sized>(v: &T) -> isize;
    pub fn slice_parts<T>(p: *const T, n: usize) -> *const [T];
    pub fn slice_len<T>(p: *const [T]) -> usize;

    pub fn add_wrap<T>(a: T, b: T) -> T;
    pub fn sub_wrap<T>(a: T, b: T) -> T;
    pub fn mul_wrap<T>(a: T, b: T) -> T;
    pub fn mul_wide(a: u64, b: u64) -> u128;
    pub fn add_over<T>(a: T, b: T) -> bool;
    pub fn sub_over<T>(a: T, b: T) -> bool;
    pub fn mul_over<T>(a: T, b: T) -> bool;
    pub fn shl_wrap<T>(a: T, n: u32) -> T;
    pub fn shr_wrap<T>(a: T, n: u32) -> T;
    pub fn count_ones<T>(a: T) -> u32;
    pub fn leading_zeros<T>(a: T) -> u32;
    /// To the left, for 32 and 64 bits.
    pub fn rotate<T>(a: T, n: u32) -> T;
    pub fn trailing_zeros<T>(a: T) -> u32;
    pub fn swap_bytes<T>(a: T) -> T;
    pub fn sqrt64(a: f64) -> f64;
    pub fn sqrt32(a: f32) -> f32;
    pub fn round64<const HOW: usize>(a: f64) -> f64;
    pub fn round32<const HOW: usize>(a: f32) -> f32;

    pub fn atomic_load<T>(p: *const T) -> T;
    pub fn atomic_store<T>(p: *mut T, v: T);
    pub fn atomic_swap<T>(p: *mut T, v: T) -> T;
    pub fn atomic_add<T>(p: *mut T, v: T) -> T;
    /// What was there. It was `old` if the swap happened.
    pub fn atomic_cas<T>(p: *mut T, old: T, new: T) -> T;
    pub fn atomic_fence();
    pub fn compiler_fence();
    pub fn abort() -> !;
    /// It's a mistake that nothing can recover from to come here.
    pub fn unreachable() -> !;
    /// Large copies and fills, which the processor does by itself. The second one counts in words.
    pub fn x86_rep_movs(to: *mut u8, from: *const u8, n: usize);
    pub fn x86_rep_stos(to: *mut u8, w: u64, n: usize);
    /// Whether any of the 64 bytes here isn't ASCII.
    pub fn x86_high(p: *const u8) -> bool;
    /// Which of the 16 bytes here and there are the same, with the lowest bit for the first one.
    pub fn x86_same(a: *const u8, b: *const u8) -> u32;
    /// Whether 64 bytes are the same.
    pub fn x86_same64(a: *const u8, b: *const u8) -> bool;
    pub fn hide<T>(v: T) -> T;
}
#[inline]
pub fn discriminant_value<T: ?Sized>(v: &T) -> isize {
    unsafe { discriminant(v) }
}
