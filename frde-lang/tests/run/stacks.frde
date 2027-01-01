// Goes back and forth between two stacks, where each finds its own registers as they were. And then on as someone the system doesn't trust, which
// finds nothing in them. That works here too, on x86, since Linux gives this program the segments that it has already.
use std::arch::x86_switch;
static mut HERE: u64 = 0;
static mut THERE: u64 = 0;
static mut SUM: u64 = 0;
#[inline(never)]
fn go(from: *mut u64, to: u64) {
    unsafe { x86_switch(from, to) }
}
extern "C" fn other() -> ! {
    let (mut a, mut b, mut c, mut d, mut e, mut f, mut x) = (1u64, 2u64, 3u64, 4u64, 5u64, 6u64, 0.5f64);
    loop {
        (a, b, c, d, e, f, x) = (b ^ 1, c + a, d ^ 5, e + b, f ^ 9, a + c, x * 1.5);
        unsafe { SUM = a + b * 3 + c * 5 + d * 7 + e * 11 + f * 13 + x as u64 }
        unsafe { go(&raw mut THERE, HERE) }
    }
}
#[cfg(target_arch = "x86_64")]
mod without_trust {
    use super::*;
    use std::arch::{x86_run_untrusted_with_empty_registers, x86_syscall};
    const SAVED_VECTORS: usize = 2;
    const NOTHING: usize = 1;
    const SAVED_WORDS: usize = 15;
    extern "C" fn outside(saved: *const u64) -> ! {
        let all: Vec<u64> = (0..SAVED_VECTORS + NOTHING + SAVED_WORDS).filter(|i| *i != SAVED_VECTORS).map(|i| unsafe { *saved.add(i) }).collect();
        assert_eq!(all, [0; SAVED_VECTORS + SAVED_WORDS], "something was left in a register");
        println!("outside");
        std::process::exit(0)
    }
    // Puts all registers on the stack, the vectors as one with all the bits that any of them has, and gives their address to `outside`.
    fn code_that_saves_registers() -> u64 {
        let mut code: Vec<u8> = vec![0x50, 0x51, 0x52, 0x53, 0x55, 0x56, 0x57];
        (0x50..0x58).for_each(|r| code.extend([0x41, r]));
        (1..8).for_each(|i| code.extend([0x66, 0x0f, 0xeb, 0xc0 | i]));
        (0..8).for_each(|i| code.extend([0x66, 0x41, 0x0f, 0xeb, 0xc0 | i]));
        code.extend([0x48, 0x83, 0xec, 24, 0x0f, 0x11, 0x04, 0x24]);
        code.extend([0x48, 0x89, 0xe7, 0x48, 0x83, 0xe4, 0xf0, 0x48, 0xb8]);
        code.extend((outside as usize as u64).to_le_bytes());
        code.extend([0xff, 0xd0]);
        let (mmap, read_write_run, private_and_empty) = (9, 7, 0x22);
        let at = unsafe { x86_syscall(mmap, 0, 4096, read_write_run, private_and_empty, !0, 0) };
        assert!(at > 0);
        unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), at as *mut u8, code.len()) }
        at as u64
    }
    pub fn run() -> ! {
        unsafe { x86_run_untrusted_with_empty_registers(code_that_saves_registers(), stack() + 40, 0x33, 0x2b) }
    }
}
#[cfg(not(target_arch = "x86_64"))]
mod without_trust {
    pub fn run() { println!("outside") }
}
fn stack() -> u64 {
    let s = Box::leak(vec![0u128; 8192].into_boxed_slice());
    s.as_ptr() as u64 + 8192 * 16 - 64
}
fn main() {
    let top = stack() + 40;
    unsafe {
        *((top - 8) as *mut u64) = other as usize as u64;
        THERE = top - 8;
    }
    let n = std::env::args().count() as u64;
    let (mut a, mut b, mut c, mut d, mut e, mut f, mut x) = (n, n + 1, n + 2, n + 3, n + 4, n + 5, n as f64);
    for _ in 0..5 {
        (a, b, c, d, e, f, x) = (b * 3, c + a, d ^ 5, e + b, f * 9, a + c, x / 3.0);
        unsafe { go(&raw mut HERE, THERE) }
        println!("{} {a} {b} {c} {d} {e} {f} {x:.4}", unsafe { SUM });
    }
    without_trust::run()
}
