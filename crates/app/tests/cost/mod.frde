//! What code costs, for the tests that play the enemy. Also used by those in `sim`.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

/// Counts what each thread has in use, to see that no code can take all of it.
struct Counted;
thread_local! {
    static USED: Cell<isize> = const { Cell::new(0) };
    static MOST: Cell<isize> = const { Cell::new(0) };
}
fn count(bytes: isize) {
    // At the end of a thread there is nothing left to count with.
    let _ = USED.try_with(|used| {
        used.set(used.get() + bytes);
        let _ = MOST.try_with(|most| most.set(most.get().max(used.get())));
    });
}
// SAFETY: everything is passed on to the system's as it is.
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        count(l.size() as isize);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        count(-(l.size() as isize));
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static MEMORY: Counted = Counted;

/// The most nanoseconds that a step of code may take, whatever it does.
pub const STEP: u64 = 200;

/// Nanoseconds that this thread has worked. Unlike a clock, it doesn't matter to
/// this how busy the computer is with other things.
pub fn worked() -> u64 {
    #[repr(C)]
    struct Time(i64, i64);
    extern "C" {
        fn clock_gettime(clock: i32, to: *mut Time) -> i32;
    }
    const THREAD_CPUTIME: i32 = 3;
    let mut t = Time(0, 0);
    // SAFETY: this is the function's signature on 64-bit Linux, and `t` is ours.
    assert_eq!(unsafe { clock_gettime(THREAD_CPUTIME, &mut t) }, 0);
    t.0 as u64 * 1_000_000_000 + t.1 as u64
}

/// Bytes that this thread has in use now.
#[allow(dead_code, reason = "only one of those who include this needs it")]
pub fn held() -> isize {
    USED.get()
}

/// The most megabytes this needs at any moment, apart from what there was before.
pub fn used(run: impl FnOnce()) -> isize {
    let before = USED.get();
    MOST.set(before);
    run();
    (MOST.get() - before) >> 20
}
