//! Only as much as a program needs to say something on Linux.
use crate::{fmt, arch::x86_syscall};
struct Out { fd: u64 }
impl fmt::Write for Out { fn write_str(&mut self, s: &str) -> fmt::Result { let mut b = s.as_bytes(); while !b.is_empty() { let n = unsafe { x86_syscall(1, self.fd, b.as_ptr() as usize as u64, b.len() as u64, 0, 0, 0) }; if n <= 0 { return Err(fmt::Error) } b = &b[n as usize..]; } Ok(()) } }
/// Written at once, so that lines of several threads don't mix.
pub fn print_args(a: fmt::Arguments) { let s = fmt::format(a); fmt::Write::write_str(&mut Out { fd: 1 }, &s).ok(); }
pub fn eprint_args(a: fmt::Arguments) { let s = fmt::format(a); fmt::Write::write_str(&mut Out { fd: 2 }, &s).ok(); }
