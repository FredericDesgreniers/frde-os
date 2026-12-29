//! What Linux does elsewhere, on a web page or in `node`, which only have memory to give. There is one thread.
extern "fir" { fn wasm_grow(pages: u64) -> i64; }
/// Memory that nobody uses, in the order of its addresses. What it needs is in itself.
#[repr(C)]
struct Free { next: *mut Free, size: usize }
static mut FREE: Free = Free { next: 0 as *mut Free, size: 0 };

unsafe fn give(at: usize, size: usize) {
    let mut before = &raw mut FREE;
    while !(*before).next.is_null() && ((*before).next as usize) < at { before = (*before).next; }
    let new = at as *mut Free;
    new.write(Free { next: (*before).next, size });
    (*before).next = new;
    join(new);
    if before != &raw mut FREE { join(before); }
}
/// Two that touch become one.
unsafe fn join(a: *mut Free) {
    let b = (*a).next;
    if !b.is_null() && a as usize + (*a).size == b as usize { (*a).size += (*b).size; (*a).next = (*b).next; }
}
/// Pieces of 4 kB that are empty.
unsafe fn take(size: usize) -> i64 {
    let size = size.next_multiple_of(4096);
    loop {
        let mut before = &raw mut FREE;
        while !(*before).next.is_null() {
            let it = (*before).next;
            if (*it).size >= size {
                // The end of it, so that the rest stays where it is.
                (*it).size -= size;
                let at = it as usize + (*it).size;
                if (*it).size == 0 { (*before).next = (*it).next; }
                (at as *mut u8).write_bytes(0, size);
                return at as i64
            }
            before = it;
        }
        // Some more than is needed, because asking takes a while.
        let pages = size.div_ceil(65536).max(16);
        let mut had = wasm_grow(pages as u64);
        let mut got = pages;
        if had < 0 { got = size.div_ceil(65536); had = wasm_grow(got as u64); }
        if had < 0 { return -12 }
        give(had as usize * 65536, got * 65536);
    }
}

#[cfg(target_os = "node")]
#[link(wasm_import_module = "node")]
extern "C" {
    fn write(to: i32, text: *const u8, n: usize) -> i32;
    fn stop(code: i32);
    fn now() -> f64;
    /// Which test to run.
    fn turn() -> i32;
    fn test(name: *const u8, n: usize, fails: i32);
}
/// The few calls of Linux that the library can't do without. All others don't work.
pub unsafe fn x86_syscall(n: u64, a: u64, b: u64, c: u64, _: u64, _: u64, _: u64) -> i64 {
    match n {
        9 => take(b as usize),
        11 => { give(a as usize, (b as usize).next_multiple_of(4096)); 0 }
        25 => {
            let new = take(c as usize);
            if new >= 0 {
                crate::ptr::copy_nonoverlapping(a as usize as *const u8, new as usize as *mut u8, b.min(c) as usize);
                give(a as usize, (b as usize).next_multiple_of(4096));
            }
            new
        }
        #[cfg(target_os = "node")]
        1 => write(a as i32, b as usize as *const u8, c as usize) as i64,
        #[cfg(target_os = "node")]
        228 => { let ms = now(); (b as usize as *mut [u64; 2]).write([(ms / 1000.0) as u64, (ms % 1000.0 * 1e6) as u64]); 0 }
        #[cfg(target_os = "node")]
        231 => { stop(a as i32); -38 }
        39 => 1,
        _ => -38,
    }
}
pub unsafe fn x86_clone(_: u64, _: u64, _: u64, _: *mut u32, _: *mut u32, _: u64) -> i64 { -38 }
#[inline]
pub fn x86_fs() -> u64 { crate::thread::only() }
/// Each test runs in a program of its own, so whoever starts them says which one this is.
#[cfg(target_os = "node")]
pub(crate) unsafe fn run_test(all: &[crate::rt::Test]) {
    let Some(t) = all.get(turn() as usize) else { stop(-1); return };
    test(t.name.as_ptr(), t.name.len(), t.fails as i32);
    (t.f)();
}
/// There is no clock that everyone may read.
#[inline]
pub fn cycles() -> u64 { 0 }
