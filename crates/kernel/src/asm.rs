//! The instructions that Rust has no words for. `asm.frde` has the same ones for frde-lang,
//! so nothing but them belongs here.
use crate::cpu::{on_interrupt, Pointer, VECTORS};
use crate::efi::Boot;
use core::{
    arch::{asm, global_asm},
    ptr,
};

pub unsafe fn outb(port: u16, v: u8) {
    asm!("out dx, al", in("dx") port, in("al") v, options(nomem, nostack))
}
pub unsafe fn inb(port: u16) -> u8 {
    let v;
    asm!("in al, dx", in("dx") port, out("al") v, options(nomem, nostack));
    v
}
pub unsafe fn outl(port: u16, v: u32) {
    asm!("out dx, eax", in("dx") port, in("eax") v, options(nomem, nostack))
}
pub unsafe fn inl(port: u16) -> u32 {
    let v;
    asm!("in eax, dx", in("dx") port, out("eax") v, options(nomem, nostack));
    v
}
pub fn cycles() -> u64 {
    // SAFETY: every processor that this runs on counts.
    unsafe { core::arch::x86_64::_rdtsc() }
}

pub fn flags() -> u64 {
    let v;
    // SAFETY: it leaves the stack as it was and only reads.
    unsafe { asm!("pushfq", "pop {}", out(reg) v) };
    v
}
pub unsafe fn cli() {
    asm!("cli")
}
pub unsafe fn sti() {
    asm!("sti")
}
pub unsafe fn hlt() {
    asm!("hlt")
}
/// As one, so that an interrupt in between still wakes it.
pub unsafe fn sti_hlt() {
    asm!("sti", "hlt")
}
pub unsafe fn read_cr0() -> u64 {
    let v;
    asm!("mov {}, cr0", out(reg) v);
    v
}
pub unsafe fn read_cr2() -> u64 {
    let v;
    asm!("mov {}, cr2", out(reg) v);
    v
}
pub unsafe fn read_cr3() -> u64 {
    let v;
    asm!("mov {}, cr3", out(reg) v);
    v
}
pub unsafe fn write_cr0(v: u64) {
    asm!("mov cr0, {}", in(reg) v)
}
pub unsafe fn write_cr3(v: u64) {
    asm!("mov cr3, {}", in(reg) v)
}
pub unsafe fn allow_no_execute() {
    asm!("rdmsr", "or eax, 0x800", "wrmsr", in("ecx") 0xc000_0080u32, out("eax") _, out("edx") _)
}

pub unsafe fn load(gdt: &Pointer, idt: &Pointer) {
    asm!(
        "lgdt [{gdt}]",
        "push 8",
        "lea {tmp}, [rip + 2f]",
        "push {tmp}",
        "retfq",
        "2:",
        "mov ds, {data:x}",
        "mov es, {data:x}",
        "mov ss, {data:x}",
        "mov fs, {data:x}",
        "mov gs, {data:x}",
        "mov {data:x}, 24",
        "ltr {data:x}",
        "lidt [{idt}]",
        gdt = in(reg) gdt,
        idt = in(reg) idt,
        tmp = out(reg) _,
        data = inout(reg) 16u64 => _,
    );
}

/// Continue in `main` on a fresh stack, with interrupts on.
pub unsafe fn enter(stack: u64, main: extern "efiapi" fn(&'static Boot) -> !, boot: &'static Boot) -> ! {
    asm!(
        "mov rsp, {stack}", "xor ebp, ebp", "sub rsp, 32", "sti", "call {main}", "ud2",
        stack = in(reg) stack, main = in(reg) main, in("rcx") boot, options(noreturn)
    )
}

#[repr(C)]
struct Frame {
    regs: [u64; 15],
    vector: u64,
    error: u64,
    rip: u64,
    cs: u64,
    flags: u64,
    rsp: u64,
    ss: u64,
}

global_asm!(
    r#"
.balign 16
isr_common:
    push rax
    push rbx
    push rcx
    push rdx
    push rsi
    push rdi
    push rbp
    push r8
    push r9
    push r10
    push r11
    push r12
    push r13
    push r14
    push r15
    cld
    mov rcx, rsp
    sub rsp, 32
    call {handler}
    add rsp, 32
    pop r15
    pop r14
    pop r13
    pop r12
    pop r11
    pop r10
    pop r9
    pop r8
    pop rbp
    pop rdi
    pop rsi
    pop rdx
    pop rcx
    pop rbx
    pop rax
    add rsp, 16
    iretq
.global isr_table
.balign 16
isr_table:
.irp n,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32,33,34,35,36,37,38,39,40,41,42,43,44,45,46,47
    .balign 16
    .if (\n == 8) || (\n >= 10 && \n <= 14) || (\n == 17) || (\n == 21) || (\n == 29) || (\n == 30)
    .else
    push 0
    .endif
    push \n
    jmp isr_common
.endr
"#,
    handler = sym saved
);
extern "C" {
    static isr_table: u8;
}

extern "efiapi" fn saved(f: &Frame) {
    on_interrupt(f.vector, f.error, f.rip, f.rsp)
}
/// Where the processor goes for each interrupt.
pub fn entries() -> [u64; VECTORS] {
    core::array::from_fn(|i| ptr::addr_of!(isr_table) as u64 + i as u64 * 16)
}
