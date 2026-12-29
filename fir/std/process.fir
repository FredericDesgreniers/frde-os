//! How a program ends.
pub fn exit(code: i32) -> ! { crate::rt::exit(code) }
pub fn abort() -> ! { crate::rt::exit(134) }
pub fn id() -> u32 { unsafe { crate::arch::x86_syscall(39, 0, 0, 0, 0, 0, 0) as u32 } }
