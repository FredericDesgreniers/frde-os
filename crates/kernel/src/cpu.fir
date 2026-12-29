//! Processor setup: segments, interrupts, page tables, ports and the timer.
use crate::efi::{Boot, Range};
use core::{
    arch::*,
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

pub use core::arch::{x86_in8 as inb, x86_in32 as inl, x86_out8 as outb, x86_out32 as outl};
pub use core::arch::cycles;

/// Run with interrupts off, for data shared with interrupt handlers.
pub fn quiet<R>(f: impl FnOnce() -> R) -> R {
    let flags = unsafe { x86_flags() };
    unsafe { x86_cli() };
    let r = f();
    if flags & 0x200 != 0 {
        unsafe { x86_sti() };
    }
    r
}

/// Sleep until the next interrupt.
pub fn idle() {
    unsafe { x86_sti_hlt() }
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

/// What the processor saves when it stops what it was doing.
#[repr(C)]
pub struct Frame {
    rip: u64,
    cs: u64,
    flags: u64,
    rsp: u64,
    ss: u64,
}

const VECTORS: usize = 48;
/// The compiler saves every register for functions like these. Some faults also bring a number.
extern "interrupt" fn plain<const N: u64>(f: &Frame) {
    on_interrupt(N, 0, f)
}
extern "interrupt" fn numbered<const N: u64>(f: &Frame, error: u64) {
    on_interrupt(N, error, f)
}
macro_rules! entries {
    ($($kind:ident $n:literal)*) => { [$($kind::<$n> as *const () as u64),*] };
}
fn entries() -> [u64; VECTORS] {
    entries![
        plain 0 plain 1 plain 2 plain 3 plain 4 plain 5 plain 6 plain 7
        numbered 8 plain 9 numbered 10 numbered 11 numbered 12 numbered 13 numbered 14 plain 15
        plain 16 numbered 17 plain 18 plain 19 plain 20 numbered 21 plain 22 plain 23
        plain 24 plain 25 plain 26 plain 27 plain 28 numbered 29 numbered 30 plain 31
        plain 32 plain 33 plain 34 plain 35 plain 36 plain 37 plain 38 plain 39
        plain 40 plain 41 plain 42 plain 43 plain 44 plain 45 plain 46 plain 47
    ]
}

fn on_interrupt(vector: u64, error: u64, f: &Frame) {
    match vector {
        32 => {
            let t = TICKS.fetch_add(1, Relaxed) + 1;
            if t * TICK_MS > ALIVE.load(Relaxed) + WATCHDOG_MS {
                panic!("the main loop stopped responding (rip {:#x})", f.rip);
            }
        }
        33 | 44 => crate::ps2::on_interrupt(),
        34..=47 => {}
        n => {
            let addr = unsafe { x86_read_cr2() };
            panic!("processor exception {n}, error {error:#x}, at {:#x}, address {addr:#x}, stack {:#x}", f.rip, f.rsp);
        }
    }
    unsafe {
        if vector >= 40 {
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
    for (i, (e, h)) in t.idt.iter_mut().zip(entries()).enumerate() {
        let ist = matches!(i, 8 | 13 | 14) as u64;
        *e = [(h & 0xffff) | 8 << 16 | ist << 32 | 0x8e << 40 | (h >> 16 & 0xffff) << 48, h >> 32];
    }
    let gdt = Pointer { limit: 39, base: t.gdt.as_ptr() as u64 };
    let idt = Pointer { limit: (VECTORS * 16 - 1) as u16, base: t.idt.as_ptr() as u64 };
    x86_lgdt(ptr::addr_of!(gdt).cast(), 8, 16);
    x86_ltr(24);
    x86_lidt(ptr::addr_of!(idt).cast());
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
        x86_write_cr3(x86_read_cr3());
    }
}

/// Give the kernel its own memory layout. Only its code can execute, code and
/// constants can't be written, and address zero and the end of the stack are
/// unmapped so that mistakes stop at once.
unsafe fn protect_memory(boot: &Boot, tables: u64, stack: u64) {
    let p = &mut *PAGING.get();
    p.firmware_root = x86_read_cr3();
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

    x86_wrmsr(0xc000_0080, x86_rdmsr(0xc000_0080) | 0x800); // allow no-execute
    x86_write_cr3(p.root);
    x86_write_cr0(x86_read_cr0() | 0x10000); // read-only applies to us too
}

/// Set the machine up, then continue in `main` on a fresh stack.
///
/// # Safety
/// Call once, right after leaving boot services.
pub unsafe fn start(boot: Boot, main: extern "efiapi" fn(&static Boot) -> !) -> ! {
    static BOOT: Racy<Option<Boot>> = Racy::new(None);
    x86_cli();
    let start = boot.heap.start.next_multiple_of(BIG);
    let end = boot.heap.start + boot.heap.len;
    assert!(end > start + TABLE_POOL + STACK + (64 << 20), "not enough memory");
    let stack = start + TABLE_POOL;
    load_tables();
    protect_memory(&boot, start, stack);
    crate::HEAP.init((stack + STACK) as usize, (end - stack - STACK) as usize);
    start_timer_and_irqs();
    *BOOT.get() = Some(boot);
    let boot = (*BOOT.get()).as_ref().unwrap_unchecked();
    static MAIN: Racy<Option<extern "efiapi" fn(&static Boot) -> !>> = Racy::new(None);
    *MAIN.get() = Some(main);
    extern "C" fn on_new_stack(boot: u64) -> ! {
        // SAFETY: `start` has just put both there.
        unsafe {
            x86_sti();
            (*MAIN.get()).unwrap_unchecked()(&*(boot as *const Boot))
        }
    }
    x86_enter(stack + STACK, on_new_stack, boot as *const Boot as u64)
}

/// Restart or power off. Falls back to older methods if the firmware won't.
pub fn power(boot: Option<&Boot>, off: bool) -> ! {
    unsafe {
        x86_cli();
        if let Some(b) = boot {
            let root = (*PAGING.get()).firmware_root;
            x86_write_cr3(root);
            crate::efi::reset(b, off);
        }
        outb(0xcf9, 0x06);
        outb(0x64, 0xfe);
        loop {
            x86_hlt()
        }
    }
}
