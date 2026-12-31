//! The same as `system.frde`, for the tools, which Rust compiles.

// SAFETY: whoever calls this has made sure of what the system wants for `what`.
pub unsafe fn ask(what: usize, with: [usize; 6]) -> usize {
    let mut out = what;
    // SAFETY: whoever calls this knows what it does.
    unsafe {
        core::arch::asm!("syscall", inout("rax") out, in("rdi") with[0], in("rsi") with[1], in("rdx") with[2], in("r10") with[3],
            in("r8") with[4], in("r9") with[5], out("rcx") _, out("r11") _);
    }
    out
}
