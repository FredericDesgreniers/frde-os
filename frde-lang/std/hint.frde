#[inline]
pub fn spin_loop() { crate::arch::pause() }
#[inline]
pub fn black_box<T>(v: T) -> T { unsafe { crate::intrinsics::hide(v) } }
#[inline]
pub unsafe fn unreachable_unchecked() -> ! { crate::intrinsics::unreachable() }
