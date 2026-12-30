// Goes back and forth between two stacks, where each finds its own registers as they were. And then on as someone the system doesn't trust, which
// finds nothing in them. That works here too, since Linux gives this program the segments that it has already.
use std::arch::{x86_outer, x86_switch};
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
extern "C" fn outside() -> ! {
    println!("outside");
    std::process::exit(0)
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
    unsafe { x86_outer(outside as usize as u64, stack() + 40, 0x33, 0x2b) }
}
