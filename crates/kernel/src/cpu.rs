//! Processor setup: segments, interrupts, page tables, ports and the timer.
use crate::efi::{Boot, Range};
use core::{
    arch::{asm, global_asm},
    cell::UnsafeCell,
    ptr,
    sync::atomic::{AtomicU64, Ordering::Relaxed},
};

/// A static that is only touched from one context at a time.
pub struct Racy<T>(UnsafeCell<T>);
unsafe impl<T> Sync for Racy<T> {}
impl<T> Racy<T> {
    pub const fn new(v: T) -> Self {
        Racy(UnsafeCell::new(v))
    }
    pub const fn get(&self) -> *mut T {
        self.0.get()
    }
}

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
    unsafe { core::arch::x86_64::_rdtsc() }
}

/// Run with interrupts off, for data shared with interrupt handlers.
pub fn quiet<R>(f: impl FnOnce() -> R) -> R {
    let flags: u64;
    unsafe { asm!("pushfq", "pop {}", "cli", out(reg) flags) };
    let r = f();
    if flags & 0x200 != 0 {
        unsafe { asm!("sti") };
    }
    r
}

/// Sleep until the next interrupt.
pub fn idle() {
    unsafe { asm!("sti", "hlt") }
}

pub const TICK_MS: u64 = 4;
static TICKS: AtomicU64 = AtomicU64::new(0);
static ALIVE: AtomicU64 = AtomicU64::new(0);
const WATCHDOG_MS: u64 = 15_000;

/// Milliseconds since boot.
pub fn uptime() -> u64 {
    TICKS.load(Relaxed) * TICK_MS
}
/// The main loop calls this. If it stops, the watchdog restarts the machine.
pub fn alive() {
    ALIVE.store(uptime(), Relaxed);
}

// ---- Interrupts ----

#[repr(C)]
pub struct Frame {
    regs: [u64; 15],
    vector: u64,
    error: u64,
    rip: u64,
    cs: u64,
    flags: u64,
    rsp: u64,
    ss: u64,
}

const VECTORS: usize = 48;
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
    handler = sym on_interrupt
);
extern "C" {
    static isr_table: u8;
}

extern "efiapi" fn on_interrupt(f: &mut Frame) {
    match f.vector {
        32 => {
            let t = TICKS.fetch_add(1, Relaxed) + 1;
            if t * TICK_MS > ALIVE.load(Relaxed) + WATCHDOG_MS {
                panic!("the main loop stopped responding (rip {:#x})", f.rip);
            }
        }
        33 | 44 => crate::ps2::on_interrupt(),
        34..=47 => {}
        n => {
            let addr: u64;
            unsafe { asm!("mov {}, cr2", out(reg) addr) };
            panic!("processor exception {n}, error {:#x}, at {:#x}, address {addr:#x}, stack {:#x}", f.error, f.rip, f.rsp);
        }
    }
    unsafe {
        if f.vector >= 40 {
            outb(0xa0, 0x20);
        }
        outb(0x20, 0x20);
    }
}

#[repr(C, packed)]
struct Pointer {
    limit: u16,
    base: u64,
}
#[repr(C, align(16))]
struct Tables {
    gdt: [u64; 5],
    idt: [[u64; 2]; VECTORS],
    tss: [u32; 26],
    fault_stack: [u8; 32768],
}
static TABLES: Racy<Tables> =
    Racy::new(Tables { gdt: [0; 5], idt: [[0; 2]; VECTORS], tss: [0; 26], fault_stack: [0; 32768] });

unsafe fn load_tables() {
    let t = &mut *TABLES.get();
    // Faults get their own stack, so running out of stack is still reported.
    let stack = (ptr::addr_of!(t.fault_stack) as u64 + 32768) & !15;
    t.tss[9] = stack as u32;
    t.tss[10] = (stack >> 32) as u32;
    t.tss[25] = 104 << 16;
    let tss = ptr::addr_of!(t.tss) as u64;
    t.gdt = [
        0,
        0x00af_9b00_0000_ffff,
        0x00cf_9300_0000_ffff,
        103 | (tss & 0xff_ffff) << 16 | 0x89 << 40 | (tss >> 24 & 0xff) << 56,
        tss >> 32,
    ];
    for (i, e) in t.idt.iter_mut().enumerate() {
        let h = ptr::addr_of!(isr_table) as u64 + i as u64 * 16;
        let ist = matches!(i, 8 | 13 | 14) as u64;
        *e = [(h & 0xffff) | 8 << 16 | ist << 32 | 0x8e << 40 | (h >> 16 & 0xffff) << 48, h >> 32];
    }
    let gdt = Pointer { limit: 39, base: t.gdt.as_ptr() as u64 };
    let idt = Pointer { limit: (VECTORS * 16 - 1) as u16, base: t.idt.as_ptr() as u64 };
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
        gdt = in(reg) &gdt,
        idt = in(reg) &idt,
        tmp = out(reg) _,
        data = inout(reg) 16u64 => _,
    );
}

unsafe fn start_timer_and_irqs() {
    // Move the interrupt controllers to vectors 32-47, clear of CPU exceptions.
    for (port, v) in [
        (0x20, 0x11), (0xa0, 0x11), (0x21, 32), (0xa1, 40), (0x21, 4), (0xa1, 2), (0x21, 1), (0xa1, 1),
        // Enable timer, keyboard, cascade and mouse.
        (0x21, !0b0000_0111), (0xa1, !0b0001_0000),
    ] {
        outb(port, v);
        outb(0x80, 0);
    }
    let divisor = (1_193_182 * TICK_MS / 1000) as u16;
    outb(0x43, 0x34);
    outb(0x40, divisor as u8);
    outb(0x40, (divisor >> 8) as u8);
}

// ---- Page tables ----

const PRESENT: u64 = 1;
const WRITE: u64 = 2;
const DEVICE: u64 = 0x18; // uncached
const LARGE: u64 = 0x80;
const NO_EXEC: u64 = 1 << 63;
const ADDR: u64 = 0x000f_ffff_ffff_f000;
const BIG: u64 = 2 << 20;
/// Memory for page tables, taken from the front of the heap.
const TABLE_POOL: u64 = 4 << 20;
const STACK: u64 = 4 << 20;

struct Paging {
    root: u64,
    next: u64,
    end: u64,
    firmware_root: u64,
}
static PAGING: Racy<Paging> = Racy::new(Paging { root: 0, next: 0, end: 0, firmware_root: 0 });

impl Paging {
    unsafe fn table(&mut self) -> u64 {
        assert!(self.next < self.end, "out of page tables");
        let t = self.next;
        self.next += 4096;
        ptr::write_bytes(t as *mut u8, 0, 4096);
        t
    }
    unsafe fn slot(&mut self, addr: u64, level: u32) -> *mut u64 {
        let mut table = self.root;
        for l in (level + 1..=3).rev() {
            let e = (table as *mut u64).add((addr >> (12 + 9 * l) & 511) as usize);
            if *e & PRESENT == 0 {
                *e = self.table() | PRESENT | WRITE;
            } else if *e & LARGE != 0 {
                // Split a 2 MiB page into 4 KiB ones with the same settings.
                let (base, flags) = (*e & ADDR & !(BIG - 1), *e & !ADDR & !LARGE);
                let t = self.table();
                for i in 0..512 {
                    (t as *mut u64).add(i as usize).write((base + i * 4096) | flags);
                }
                *e = t | PRESENT | WRITE;
            }
            table = *e & ADDR;
        }
        (table as *mut u64).add((addr >> (12 + 9 * level) & 511) as usize)
    }
    /// Map memory at its own address, in 2 MiB pages.
    unsafe fn map_big(&mut self, r: Range, flags: u64) {
        let mut a = r.start & !(BIG - 1);
        while a < r.start + r.len {
            let e = self.slot(a, 1);
            if *e & PRESENT == 0 {
                *e = a | flags | PRESENT | LARGE;
            }
            a += BIG;
        }
    }
    unsafe fn set_small(&mut self, r: Range, flags: u64) {
        let mut a = r.start & !4095;
        while a < r.start + r.len {
            *self.slot(a, 0) = if flags == 0 { 0 } else { a | flags | PRESENT };
            a += 4096;
        }
    }
}

/// Make a device's registers reachable.
pub fn map_device(start: u64, len: u64) {
    unsafe {
        (*PAGING.get()).map_big(Range { start, len }, WRITE | DEVICE | NO_EXEC);
        asm!("mov {t}, cr3", "mov cr3, {t}", t = out(reg) _);
    }
}

/// Give the kernel its own memory layout. Only its code can execute, code and
/// constants can't be written, and address zero and the end of the stack are
/// unmapped so that mistakes stop at once.
unsafe fn protect_memory(boot: &Boot, tables: u64, stack: u64) {
    let p = &mut *PAGING.get();
    asm!("mov {}, cr3", out(reg) p.firmware_root);
    p.next = tables;
    p.end = tables + TABLE_POOL;
    p.root = p.table();
    p.map_big(Range { start: 0, len: boot.ram_top.max(4 << 30) }, WRITE | NO_EXEC);
    if let Some(s) = boot.screen {
        p.map_big(Range { start: s.base as u64, len: s.bytes }, WRITE | NO_EXEC);
    }
    p.set_small(Range { start: 0, len: 4096 }, 0);
    p.set_small(Range { start: stack, len: 4096 }, 0);

    let base = boot.image.start;
    let at = |o: u64| (base + o) as *const u8;
    let pe = at(0x3c).cast::<u32>().read_unaligned() as u64;
    let count = at(pe + 6).cast::<u16>().read_unaligned() as u64;
    let optional = at(pe + 20).cast::<u16>().read_unaligned() as u64;
    p.set_small(Range { start: base, len: 4096 }, NO_EXEC);
    for i in 0..count {
        let s = pe + 24 + optional + i * 40;
        let size = at(s + 8).cast::<u32>().read_unaligned() as u64;
        let rva = at(s + 12).cast::<u32>().read_unaligned() as u64;
        let kind = at(s + 36).cast::<u32>().read_unaligned();
        let exec = if kind & 0x2000_0000 != 0 { 0 } else { NO_EXEC };
        let write = if kind & 0x8000_0000 != 0 { WRITE } else { 0 };
        p.set_small(Range { start: base + rva, len: size }, exec | write | if exec | write == 0 { 1 } else { 0 });
    }

    asm!(
        "mov ecx, 0xc0000080", "rdmsr", "or eax, 0x800", "wrmsr", // allow no-execute
        "mov cr3, {root}",
        "mov rax, cr0", "or rax, 0x10000", "mov cr0, rax", // read-only applies to us too
        root = in(reg) p.root, out("rax") _, out("rcx") _, out("rdx") _,
    );
}

/// Set the machine up, then continue in `main` on a fresh stack.
///
/// # Safety
/// Call once, right after leaving boot services.
pub unsafe fn start(boot: Boot, main: extern "efiapi" fn(&'static Boot) -> !) -> ! {
    static BOOT: Racy<Option<Boot>> = Racy::new(None);
    asm!("cli");
    let start = boot.heap.start.next_multiple_of(BIG);
    let end = boot.heap.start + boot.heap.len;
    assert!(end > start + TABLE_POOL + STACK + (64 << 20), "not enough memory");
    let stack = start + TABLE_POOL;
    load_tables();
    protect_memory(&boot, start, stack);
    crate::heap::HEAP.init((stack + STACK) as usize, (end - stack - STACK) as usize);
    start_timer_and_irqs();
    *BOOT.get() = Some(boot);
    let boot = (*BOOT.get()).as_ref().unwrap_unchecked();
    asm!(
        "mov rsp, {stack}", "xor ebp, ebp", "sub rsp, 32", "sti", "call {main}", "ud2",
        stack = in(reg) stack + STACK, main = in(reg) main, in("rcx") boot, options(noreturn)
    )
}

/// Restart or power off. Falls back to older methods if the firmware won't.
pub fn power(boot: Option<&Boot>, off: bool) -> ! {
    unsafe {
        asm!("cli");
        if let Some(b) = boot {
            let root = (*PAGING.get()).firmware_root;
            asm!("mov cr3, {}", in(reg) root);
            crate::efi::reset(b, off);
        }
        outb(0xcf9, 0x06);
        outb(0x64, 0xfe);
        loop {
            asm!("hlt")
        }
    }
}
