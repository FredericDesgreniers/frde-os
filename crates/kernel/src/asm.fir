//! What `asm.rs` says, in the words that Fir has for it.
use crate::cpu::{on_interrupt, Pointer, Racy, VECTORS};
use crate::efi::Boot;
use core::{arch::*, ptr};

pub use core::arch::{x86_in8 as inb, x86_in32 as inl, x86_out8 as outb, x86_out32 as outl};
pub use core::arch::cycles;
pub use core::arch::{x86_cli as cli, x86_sti as sti, x86_hlt as hlt, x86_sti_hlt as sti_hlt};
pub use core::arch::{x86_read_cr0 as read_cr0, x86_read_cr2 as read_cr2, x86_read_cr3 as read_cr3};
pub use core::arch::{x86_write_cr0 as write_cr0, x86_write_cr3 as write_cr3};

pub fn flags() -> u64 {
    // SAFETY: it only reads.
    unsafe { x86_flags() }
}
pub unsafe fn allow_no_execute() {
    x86_wrmsr(0xc000_0080, x86_rdmsr(0xc000_0080) | 0x800)
}
pub unsafe fn load(gdt: &Pointer, idt: &Pointer) {
    x86_lgdt(ptr::from_ref(gdt).cast(), 8, 16);
    x86_ltr(24);
    x86_lidt(ptr::from_ref(idt).cast());
}

pub unsafe fn enter(stack: u64, main: extern "efiapi" fn(&static Boot) -> !, boot: &static Boot) -> ! {
    static MAIN: Racy<Option<extern "efiapi" fn(&static Boot) -> !>> = Racy::new(None);
    *MAIN.get() = Some(main);
    extern "C" fn on_new_stack(boot: u64) -> ! {
        // SAFETY: `enter` has just put both there.
        unsafe {
            x86_sti();
            (*MAIN.get()).unwrap_unchecked()(&*(boot as *const Boot))
        }
    }
    x86_enter(stack, on_new_stack, ptr::from_ref(boot) as u64)
}

/// What the processor saves when it stops what it was doing.
#[repr(C)]
struct Frame {
    rip: u64,
    cs: u64,
    flags: u64,
    rsp: u64,
    ss: u64,
}

/// The compiler saves every register for functions like these. Some faults also bring a number.
extern "interrupt" fn plain<const N: u64>(f: &Frame) {
    on_interrupt(N, 0, f.rip, f.rsp)
}
extern "interrupt" fn numbered<const N: u64>(f: &Frame, error: u64) {
    on_interrupt(N, error, f.rip, f.rsp)
}
macro_rules! entries {
    ($($kind:ident $n:literal)*) => { [$($kind::<$n> as *const () as u64),*] };
}
pub fn entries() -> [u64; VECTORS] {
    entries![
        plain 0 plain 1 plain 2 plain 3 plain 4 plain 5 plain 6 plain 7
        numbered 8 plain 9 numbered 10 numbered 11 numbered 12 numbered 13 numbered 14 plain 15
        plain 16 numbered 17 plain 18 plain 19 plain 20 numbered 21 plain 22 plain 23
        plain 24 plain 25 plain 26 plain 27 plain 28 numbered 29 numbered 30 plain 31
        plain 32 plain 33 plain 34 plain 35 plain 36 plain 37 plain 38 plain 39
        plain 40 plain 41 plain 42 plain 43 plain 44 plain 45 plain 46 plain 47
    ]
}
