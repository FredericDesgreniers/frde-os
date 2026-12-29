//! What only this kind of processor can do. In Rust these are assembly; here the compiler writes them.
#[cfg(target_arch = "wasm32")]
pub use crate::page::{cycles, x86_clone, x86_fs, x86_syscall};
extern "fir" {
    fn x86_pause();
    fn x86_rdtsc() -> u64;
    pub fn x86_in8(port: u16) -> u8;
    pub fn x86_in16(port: u16) -> u16;
    pub fn x86_in32(port: u16) -> u32;
    pub fn x86_out8(port: u16, v: u8);
    pub fn x86_out16(port: u16, v: u16);
    pub fn x86_out32(port: u16, v: u32);
    pub fn x86_cli();
    pub fn x86_sti();
    pub fn x86_hlt();
    /// Nothing can come between the two, so no interrupt is missed.
    pub fn x86_sti_hlt();
    pub fn x86_flags() -> u64;
    pub fn x86_read_cr0() -> u64;
    pub fn x86_write_cr0(v: u64);
    pub fn x86_read_cr2() -> u64;
    pub fn x86_read_cr3() -> u64;
    pub fn x86_write_cr3(v: u64);
    pub fn x86_read_cr4() -> u64;
    pub fn x86_write_cr4(v: u64);
    pub fn x86_rdmsr(n: u32) -> u64;
    pub fn x86_wrmsr(n: u32, v: u64);
    /// Loads the table of segments and puts these in all the registers that use it.
    pub fn x86_lgdt(table: *const u8, code: u16, data: u16);
    pub fn x86_lidt(table: *const u8);
    pub fn x86_ltr(sel: u16);
    pub fn x86_invlpg(at: u64);
    pub fn x86_wbinvd();
    fn x86_cpuid(leaf: u32, sub: u32, out: *mut u32);
    fn x86_rdrand(out: *mut u64) -> bool;
    /// Runs the function on another stack, and never comes back from it.
    pub fn x86_enter(stack: u64, f: extern "C" fn(u64) -> !, arg: u64) -> !;
    /// The word at the start of what belongs to this thread.
    #[cfg(target_arch = "x86_64")]
    pub fn x86_fs() -> u64;
    /// The system call that makes a thread, which takes what it calls, and with what, from its own stack.
    #[cfg(target_arch = "x86_64")]
    pub fn x86_clone(n: u64, flags: u64, stack: u64, parent: *mut u32, child: *mut u32, own: u64) -> i64;
    #[cfg(target_arch = "x86_64")]
    pub fn x86_syscall(n: u64, a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> i64;
}
#[inline] pub fn pause() { unsafe { x86_pause() } }
/// Counts up all the time.
#[cfg(target_arch = "x86_64")]
#[inline] pub fn cycles() -> u64 { unsafe { x86_rdtsc() } }
pub fn cpuid(leaf: u32, sub: u32) -> [u32; 4] { let mut r = [0; 4]; unsafe { x86_cpuid(leaf, sub, r.as_mut_ptr()) } r }
/// Real chance from the processor, if it has some right now.
pub fn random() -> Option<u64> { let mut v = 0; if unsafe { x86_rdrand(&mut v) } { Some(v) } else { None } }
