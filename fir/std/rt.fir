//! What the compiler calls, and what holds a program up on Linux if it doesn't bring its own.
use crate::{fmt, panic::PanicInfo, alloc::{GlobalAlloc, Layout}, arch::x86_syscall};
extern "fir" { fn the_panic(i: &PanicInfo) -> !; }
#[cold]
pub fn panic_at(a: fmt::Arguments, file: &static str, line: u32) -> ! { unsafe { the_panic(&PanicInfo { message: a, file, line }) } }
#[cold]
#[inline(never)]
pub fn assert_failed<A: fmt::Debug + ?Sized, B: fmt::Debug + ?Sized>(op: &str, l: &A, r: &B, why: Option<fmt::Arguments>, file: &static str, line: u32) -> ! { not_so(op, &l, &r, why, file, line) }
#[cold]
fn not_so(op: &str, l: &dyn fmt::Debug, r: &dyn fmt::Debug, why: Option<fmt::Arguments>, file: &static str, line: u32) -> ! {
    match why { Some(w) => panic_at(format_args!("assertion `left {op} right` failed: {w}\n  left: {l:?}\n right: {r:?}"), file, line), None => panic_at(format_args!("assertion `left {op} right` failed\n  left: {l:?}\n right: {r:?}"), file, line) }
}
/// Every check that the compiler adds ends here. `what` says which one.
#[lang = "check_failed"]
#[cold]
fn check_failed(what: u32, a: u64, b: u64, file: &static str, line: u32) -> ! {
    match what {
        0 => panic_at(format_args!("index out of bounds: the len is {b} but the index is {a}"), file, line),
        1 => panic_at(format_args!("attempt to add with overflow"), file, line),
        2 => panic_at(format_args!("attempt to subtract with overflow"), file, line),
        3 => panic_at(format_args!("attempt to multiply with overflow"), file, line),
        4 => panic_at(format_args!("attempt to divide by zero"), file, line),
        5 => panic_at(format_args!("attempt to calculate the remainder with a divisor of zero"), file, line),
        6 => panic_at(format_args!("attempt to divide with overflow"), file, line),
        7 => panic_at(format_args!("attempt to shift with overflow"), file, line),
        8 => panic_at(format_args!("attempt to negate with overflow"), file, line),
        9 => panic_at(format_args!("a requirement of this function was not met"), file, line),
        10 => panic_at(format_args!("this function broke its promise"), file, line),
        12 => panic_at(format_args!("the compiler showed something that isn't so"), file, line),
        _ => panic_at(format_args!("a loop broke its invariant"), file, line),
    }
}

/// Memory from Linux: small blocks in lists by size, large ones from the system itself.
pub struct System;
#[repr(C)]
struct Free { next: *mut Free }
/// What each thread keeps for itself, so that it only has to ask the others now and then.
pub(crate) struct Pool { lists: [*mut Free; SIZES], counts: [u32; SIZES] }
/// So many sizes of small blocks: every 16 bytes up to 128, and then four for every doubling, up to 32 kB.
const SIZES: usize = 40;
const fn size(c: usize) -> usize requires c < SIZES { if c < 8 { (c + 1) * 16 } else { (32 << (c - 8 >> 2)) * (5 + (c & 3)) } }
impl Pool {
    pub(crate) const fn new() -> Pool { Pool { lists: [0 as *mut Free; SIZES], counts: [0; SIZES] } }
    /// Gives some back to all.
    #[cold]
    unsafe fn give(&mut self, c: usize, n: u32) requires c < SIZES {
        let first = self.lists[c];
        if first.is_null() || n == 0 { return }
        let mut last = first;
        let mut had = 1;
        while had < n && !(*last).next.is_null() { last = (*last).next; had = had.wrapping_add(1); }
        self.lists[c] = (*last).next;
        self.counts[c] = self.counts[c].wrapping_sub(had);
        lock();
        (*last).next = LISTS[c];
        LISTS[c] = first;
        unlock();
    }
    pub(crate) unsafe fn end(&mut self) { for c in 0..SIZES { let n = self.counts[c]; self.give(c, n); } }
    /// One to use, and some more to keep.
    #[cold]
    unsafe fn fill(&mut self, c: usize) -> *mut u8 requires c < SIZES {
        let n = size(c);
        lock();
        let mut out = 0 as *mut u8;
        // In the order in which they are in memory, because what is made together is mostly read together.
        let mut last = 0 as *mut Free;
        for _ in 0..(65536 / n).clamp(1, 32) {
            let mut p = LISTS[c] as *mut u8;
            if !p.is_null() { LISTS[c] = (*(p as *mut Free)).next; } else {
                // Every block starts at a multiple of its own size, if that is a power of two.
                let step = n & n.wrapping_neg();
                let at = AT.wrapping_add(step.wrapping_sub(1)) & step.wrapping_neg();
                if at.wrapping_add(n) > END { let m = map_as(1 << 22, DIRTY); if m.is_null() { break } AT = m as usize; END = AT.wrapping_add(1 << 22); p = m; } else { p = at as *mut u8; }
                AT = (p as usize).wrapping_add(n);
            }
            if out.is_null() { out = p; } else { let p = p as *mut Free; (*p).next = 0 as *mut Free; if last.is_null() { self.lists[c] = p; } else { (*last).next = p; } last = p; self.counts[c] = self.counts[c].wrapping_add(1); }
        }
        unlock();
        out
    }
}
static mut LISTS: [*mut Free; SIZES] = [0 as *mut Free; SIZES];
static mut AT: usize = 0;
static mut END: usize = 0;
static LOCK: crate::sync::atomic::AtomicBool = crate::sync::atomic::AtomicBool::new(false);
fn lock() { while LOCK.swap(true, crate::sync::atomic::Ordering::Acquire) { crate::arch::pause() } }
fn unlock() { LOCK.store(false, crate::sync::atomic::Ordering::Release); }
/// Which of the sizes is enough for this, or more than there are.
#[inline]
fn class(l: Layout) -> usize {
    let n = if l.align() > 16 { l.size().max(l.align()).next_power_of_two() } else { l.size() };
    if n <= 128 { return n.max(1) - 1 >> 4 }
    let n = n - 1;
    let b = 63 - n.leading_zeros() as usize;
    b * 4 - 20 + (n >> (b - 2) & 3)
}
/// It doesn't have to be empty. Linux clears it even so.
const DIRTY: u64 = 0x4000022;
unsafe fn map(n: usize) -> *mut u8 { map_as(n, 0x22) }
unsafe fn map_as(n: usize, how: u64) -> *mut u8 { let r = x86_syscall(9, 0, n as u64, 3, how, !0, 0); if r < 0 { 0 as *mut u8 } else { r as usize as *mut u8 } }
/// How much is asked of Linux for this much: one of a few sizes, so that what is given back fits the next one.
fn large(n: usize) -> usize { let step = 1usize << (60 - n.leading_zeros() as usize).max(12); n.wrapping_add(step - 1) & step.wrapping_neg() }
/// Large blocks that were given back, in a list for each of those sizes. Getting them from Linux again would take
/// longer than using them.
static mut KEPT: [*mut Free; 80] = [0 as *mut Free; 80];
static mut HOLDS: usize = 0;
static mut NEXT: usize = 0;
/// On a web page, where asking for more is quick, and phones have less.
const MOST_KEPT: usize = if cfg!(target_arch = "wasm32") { 1 << 22 } else { 1 << 26 };
/// How large the blocks in a list are.
const fn size_kept(k: usize) -> usize requires k < 80 { (1 << (k / 8 + 12)) * (k % 8 + 8) }
/// Which list, and how much is asked for. Nothing for what is too large to be kept.
fn which(n: usize) -> (usize, usize) { let n = large(n); if n > MOST_KEPT / 4 { return (80, n) } let low = 63 - n.leading_zeros() as usize; (((low.max(15) - 15) * 8 + (n >> (low - 3) & 7)).min(79), n) }
unsafe fn kept(n: usize) -> *mut u8 {
    let (k, n) = which(n);
    if k >= 80 { return 0 as *mut u8 }
    lock();
    let p = KEPT[k];
    if !p.is_null() { KEPT[k] = (*p).next; HOLDS = HOLDS.wrapping_sub(n); }
    unlock();
    p as *mut u8
}
#[cold]
unsafe fn take_large(n: usize) -> *mut u8 { let p = kept(n); if p.is_null() { map_as(large(n), DIRTY) } else { p } }
#[cold]
unsafe fn give_large(p: *mut u8, n: usize) {
    let (k, n) = which(n);
    if k < 80 {
        lock();
        // What was used last is what is needed next, so when there is no room, others make place. They take turns.
        while HOLDS.wrapping_add(n) > MOST_KEPT {
            NEXT = if NEXT >= 79 { 0 } else { NEXT + 1 };
            let (p, n) = (KEPT[NEXT], size_kept(NEXT));
            if !p.is_null() { KEPT[NEXT] = (*p).next; HOLDS = HOLDS.wrapping_sub(n); x86_syscall(11, p as usize as u64, n as u64, 0, 0, 0, 0); }
        }
        (*(p as *mut Free)).next = KEPT[k];
        KEPT[k] = p as *mut Free;
        HOLDS = HOLDS.wrapping_add(n);
        unlock();
        return
    }
    x86_syscall(11, p as usize as u64, n as u64, 0, 0, 0, 0);
}
#[default_allocator]
pub static SYSTEM: System = System;
unsafe impl GlobalAlloc for System {
    #[inline]
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let c = class(l);
        if c >= SIZES { return take_large(l.size()) }
        let pool = crate::thread::pool();
        let p = pool.lists[c];
        if p.is_null() { return pool.fill(c) }
        pool.lists[c] = (*p).next;
        pool.counts[c] = pool.counts[c].wrapping_sub(1);
        p as *mut u8
    }
    #[inline]
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let c = class(l);
        if c >= SIZES { return give_large(p, l.size()) }
        let pool = crate::thread::pool();
        (*(p as *mut Free)).next = pool.lists[c];
        pool.lists[c] = p as *mut Free;
        pool.counts[c] = pool.counts[c].wrapping_add(1);
        if pool.counts[c] > 256 { pool.give(c, 128); }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let new = Layout::from_size_align_unchecked(n, l.align());
        if class(l) == class(new) && class(l) < SIZES { return p }
        if class(l) >= SIZES && class(new) >= SIZES { 
            let (had, new) = (large(l.size()), large(n));
            if had == new { return p }
            // Copying what isn't much is quicker than asking Linux to move it.
            // One that is there already has its memory, which Linux would have to find for what is added here.
            let q = if l.size() < 1 << 22 { kept(n) } else { 0 as *mut u8 };
            if !q.is_null() { crate::ptr::copy_nonoverlapping(p as *const u8, q, l.size().min(n)); give_large(p, l.size()); return q }
            if new > 1 << 20 { let r = x86_syscall(25, p as usize as u64, had as u64, new as u64, 1, 0, 0); return if r < 0 { 0 as *mut u8 } else { r as usize as *mut u8 } }
        }
        let q = self.alloc(new);
        if !q.is_null() { crate::ptr::copy_nonoverlapping(p as *const u8, q, l.size().min(n)); self.dealloc(p, l); }
        q
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 { if class(l) >= SIZES { let p = kept(l.size()); if p.is_null() { return map(large(l.size())) } p.write_bytes(0, l.size()); return p } let p = self.alloc(l); if !p.is_null() { p.write_bytes(0, l.size()); } p }
}
#[default_panic]
fn on_panic(i: &PanicInfo) -> ! { if crate::panic::hooked(i) { exit(101) } crate::io::eprint_args(format_args!("panicked at {}:{}:\n{}\n", i.file, i.line, i.message)); exit(101) }
pub fn exit(code: i32) -> ! { unsafe { x86_syscall(231, code as u64, 0, 0, 0, 0, 0); crate::intrinsics::abort() } }

// ---- What takes more than a few steps of the processor ----

#[lang = "fmod64"]
fn fmod64(a: f64, b: f64) -> f64 {
    let (mut x, y, sign) = (a.to_bits() & !(1 << 63), b.to_bits() & !(1 << 63), a.to_bits() & (1 << 63));
    if y == 0 || x >= 0x7ff << 52 || y > 0x7ff << 52 { return f64::NAN }
    if x < y { return a }
    // Long division, one bit at a time, which is exact.
    let split = |v: u64| { let e = (v >> 52) as i32; if e == 0 { let z = v.leading_zeros() as i32 - 11; (v << z as u32, 1 - z) } else { (v & ((1 << 52) - 1) | 1 << 52, e) } };
    let ((mut m, mut e), (n, f)) = (split(x), split(y));
    loop { if m >= n { m -= n; } if e == f { break } m <<= 1; e -= 1; }
    if m == 0 { return f64::from_bits(sign) }
    let z = m.leading_zeros() as i32 - 11;
    m <<= z as u32; e -= z;
    x = if e > 0 { m & ((1 << 52) - 1) | (e as u64) << 52 } else { m >> (1 - e) as u32 };
    f64::from_bits(x | sign)
}
#[lang = "fmod32"]
fn fmod32(a: f32, b: f32) -> f32 { fmod64(a as f64, b as f64) as f32 }
#[lang = "mul_spills_u128"]
fn mul_spills_u128(a: u128, b: u128) -> bool {
    let (al, ah, bl, bh) = (a as u64, (a >> 64) as u64, b as u64, (b >> 64) as u64);
    if ah == 0 && bh == 0 { return false }
    if ah != 0 && bh != 0 { return true }
    unsafe {
        let cross = if ah != 0 { crate::intrinsics::mul_wide(ah, bl) } else { crate::intrinsics::mul_wide(al, bh) };
        if cross >> 64 != 0 { return true }
        let low = crate::intrinsics::mul_wide(al, bl);
        crate::intrinsics::add_over(cross as u64, (low >> 64) as u64)
    }
}
#[lang = "mul_spills_i128"]
fn mul_spills_i128(a: i128, b: i128) -> bool {
    let (x, y) = (a.unsigned_abs(), b.unsigned_abs());
    if mul_spills_u128(x, y) { return true }
    let r = x.wrapping_mul(y);
    if (a < 0) != (b < 0) { r > 1 << 127 } else { r >= 1 << 127 }
}
fn div_rem(a: u128, b: u128) -> (u128, u128) {
    if (a >> 64) == 0 && (b >> 64) == 0 { return ((a as u64 / b as u64) as u128, (a as u64 % b as u64) as u128) }
    if a < b { return (0, a) }
    let mut n = b.leading_zeros() - a.leading_zeros();
    let (mut d, mut r, mut q) = (b << n, a, 0u128);
    loop {
        q <<= 1;
        if r >= d { r = r.wrapping_sub(d); q |= 1; }
        if n == 0 { return (q, r) }
        n -= 1;
        d >>= 1;
    }
}
#[lang = "div_u128"]
fn div_u128(a: u128, b: u128) -> u128 { div_rem(a, b).0 }
#[lang = "rem_u128"]
fn rem_u128(a: u128, b: u128) -> u128 { div_rem(a, b).1 }
#[lang = "div_i128"]
fn div_i128(a: i128, b: i128) -> i128 { let q = div_rem(a.unsigned_abs(), b.unsigned_abs()).0 as i128; if (a < 0) != (b < 0) { q.wrapping_neg() } else { q } }
#[lang = "rem_i128"]
fn rem_i128(a: i128, b: i128) -> i128 { let r = div_rem(a.unsigned_abs(), b.unsigned_abs()).1 as i128; if a < 0 { r.wrapping_neg() } else { r } }
#[lang = "u128_to_f64"]
fn u128_to_f64(a: u128) -> f64 {
    if a == 0 { return 0.0 }
    // The highest 64 bits, where the last one says whether anything below it was cut off.
    let z = a.leading_zeros();
    let top = a << z;
    let m = (top >> 64) as u64 | ((top as u64 != 0) as u64);
    let f = m as f64;
    f * f64::from_bits(((64 - z as i64 + 1023) as u64) << 52)
}
#[lang = "i128_to_f64"]
fn i128_to_f64(a: i128) -> f64 { let f = u128_to_f64(a.unsigned_abs()); if a < 0 { -f } else { f } }
#[lang = "f64_to_u128"]
fn f64_to_u128(a: f64) -> u128 {
    if !(a >= 1.0) { return 0 }
    let e = (a.to_bits() >> 52) as i32 - 1023;
    if e >= 128 { return !0 }
    let m = (a.to_bits() & ((1 << 52) - 1) | 1 << 52) as u128;
    if e >= 52 { m << (e - 52) as u32 } else { m >> (52 - e) as u32 }
}
#[lang = "f64_to_i128"]
fn f64_to_i128(a: f64) -> i128 {
    let m = f64_to_u128(a.abs());
    if a < 0.0 { if m >= 1 << 127 { i128::MIN } else { -(m as i128) } } else if m >= 1 << 127 { i128::MAX } else { m as i128 }
}

// ---- Memory ----

#[inline]
unsafe fn word(p: *const u8, o: usize) -> u64 { crate::intrinsics::read(p.add(o) as *const u64) }
#[inline]
unsafe fn put_word(p: *mut u8, o: usize, v: u64) { crate::intrinsics::write(p.add(o) as *mut u64, v) }
/// Everything is read before anything is written that it could be under, so these may overlap.
#[lang = "mem_move"]
#[inline(never)]
unsafe fn mem_move(to: *mut u8, from: *const u8, n: usize) {
    use crate::intrinsics as i;
    if n >= 16 {
        if n <= 32 {
            let (a, b, c, d) = (word(from, 0), word(from, 8), word(from, n - 16), word(from, n - 8));
            put_word(to, 0, a); put_word(to, 8, b); put_word(to, n - 16, c); put_word(to, n - 8, d);
            return;
        }
        // The last 16 bytes, for when what is left isn't enough for a whole step.
        if (to as usize).wrapping_sub(from as usize) >= n {
            let (c, d) = (word(from, n - 16), word(from, n - 8));
            let mut o = 0;
            // On a web page this is right for all of them, also behind each other.
            if cfg!(target_arch = "wasm32") && n >= 128 { i::x86_rep_movs(to, from, n); return }
            // The processor is quick with much at once, but not if the one is right behind the other.
            if n >= 1024 && (from as usize).wrapping_sub(to as usize) >= 64 { i::x86_rep_movs(to, from, n); return }
            while i::sub_wrap(n, o) > 64 { i::copy_apart(from.add(o) as *const [u8; 64], to.add(o) as *mut [u8; 64], 1); o = i::add_wrap(o, 64); }
            while i::sub_wrap(n, o) > 16 { i::copy_apart(from.add(o) as *const [u8; 16], to.add(o) as *mut [u8; 16], 1); o = i::add_wrap(o, 16); }
            put_word(to, n - 16, c); put_word(to, n - 8, d);
        } else {
            if cfg!(target_arch = "wasm32") && n >= 128 { i::x86_rep_movs(to, from, n); return }
            let (a, b) = (word(from, 0), word(from, 8));
            let mut o = n;
            while o > 16 { o = i::sub_wrap(o, 16); i::copy_apart(from.add(o) as *const [u8; 16], to.add(o) as *mut [u8; 16], 1); }
            put_word(to, 0, a); put_word(to, 8, b);
        }
    } else if n >= 8 {
        let (a, b) = (word(from, 0), word(from, n - 8));
        put_word(to, 0, a); put_word(to, n - 8, b);
    } else if n >= 4 {
        let (a, b) = (i::read(from as *const u32), i::read(from.add(n - 4) as *const u32));
        i::write(to as *mut u32, a); i::write(to.add(n - 4) as *mut u32, b);
    } else if n > 0 {
        let (a, b, c) = (i::read(from), i::read(from.add(n / 2)), i::read(from.add(n - 1)));
        i::write(to, a); i::write(to.add(n / 2), b); i::write(to.add(n - 1), c);
    }
}
#[lang = "mem_fill"]
#[inline(never)]
unsafe fn mem_fill(to: *mut u8, b: u8, n: usize) {
    use crate::intrinsics as i;
    let w = i::mul_wrap(b as u64, 0x0101010101010101);
    if n >= 8 {
        if n >= 512 { i::x86_rep_stos(to, w, n / 8); }
        else {
            let pair = [w, w];
            let mut o = 0;
            while i::sub_wrap(n, o) > 16 { i::write(to.add(o) as *mut [u64; 2], pair); o = i::add_wrap(o, 16); }
            put_word(to, if n >= 16 { n - 16 } else { 0 }, w);
        }
        put_word(to, n - 8, w);
    } else if n >= 4 { i::write(to as *mut u32, w as u32); i::write(to.add(n - 4) as *mut u32, w as u32); }
    else if n > 0 { i::write(to, b); i::write(to.add(n / 2), b); i::write(to.add(n - 1), b); }
}
#[lang = "mem_compare"]
#[inline(never)]
unsafe fn mem_compare(a: *const u8, b: *const u8, n: usize) -> i32 {
    use crate::intrinsics as i;
    let order = |x: u64, y: u64| { let (x, y) = (x.swap_bytes(), y.swap_bytes()); if x < y { -1 } else if x > y { 1 } else { 0 } };
    if n >= 8 {
        let mut o = 0;
        if n >= 64 {
            // Where two times 16 bytes aren't the same is found below.
            let whole = n & !63;
            while i::x86_same64(a.add(o), b.add(o)) { o = i::add_wrap(o, 64); if o == whole { break } }
            while i::sub_wrap(n, o) >= 32 && i::x86_same(a.add(o), b.add(o)) & i::x86_same(a.add(o + 16), b.add(o + 16)) == 0xffff { o = i::add_wrap(o, 32); }
        }
        while i::sub_wrap(n, o) >= 8 { let (x, y) = (word(a, o), word(b, o)); if x != y { return order(x, y) } o = i::add_wrap(o, 8); }
        return order(word(a, n - 8), word(b, n - 8));
    }
    if n >= 4 {
        let four = |p: *const u8, o: usize| i::read(p.add(o) as *const u32) as u64;
        let (x, y) = (four(a, 0), four(b, 0));
        return if x != y { order(x, y) } else { order(four(a, n - 4), four(b, n - 4)) }
    }
    let mut o = 0;
    while o < n { let (x, y) = (i::read(a.add(o)), i::read(b.add(o))); if x != y { return if x < y { -1 } else { 1 } } o = i::add_wrap(o, 1); }
    0
}

// ---- The start and the end of a program on Linux ----

static mut ARGS: *const usize = 0 as *const usize;
#[lang = "begin"]
unsafe fn begin(stack: *const usize) { ARGS = stack; crate::thread::first(); }
#[lang = "end"]
fn end() -> ! { exit(0) }
/// What the program was started with, from its own name on.
pub fn arg(n: usize) -> Option<&static str> {
    unsafe {
        if ARGS.is_null() || n >= *ARGS { return None }
        let p = *ARGS.add(n + 1) as *const u8;
        let mut len = 0;
        while *p.add(len) != 0 { len += 1; }
        Some(crate::str::from_utf8(crate::slice::from_raw_parts(p, len)).expect("what the program was started with isn't text"))
    }
}

// ---- Contracts ----

/// This is so: it was looked at just before, by whoever this is between. The compiler takes the answer
/// for true, or doesn't ask at all.
#[lang = "assume"]
#[inline]
pub fn assume<F: FnOnce() -> bool>(f: F) -> bool { f() }
/// What something was before a function did its work.
#[lang = "old"]
#[inline]
pub fn old<T: Copy, F: FnOnce() -> T>(f: F) -> T { f() }

// ---- What C programs find in their library ----

#[no_mangle]
unsafe extern "C" fn clock_gettime(clock: i32, to: *mut u8) -> i32 { x86_syscall(228, clock as i64 as u64, to as usize as u64, 0, 0, 0, 0) as i32 }

// ---- Tests ----

#[repr(C)]
pub struct Test { pub name: &static str, pub f: fn(), pub fails: bool }
extern "fir" { fn the_tests() -> &static [Test]; }
/// Runs every test in a process of its own, so that one that breaks doesn't take the others along.
/// With words after the name of the program, only those that have one of them in their name.
#[lang = "run_tests"]
fn run_tests() {
    let all = unsafe { the_tests() };
    #[cfg(target_os = "node")]
    return unsafe { crate::page::run_test(all) };
    let mut names = crate::vec::Vec::new();
    let mut n = 1;
    let mut together = 16;
    while let Some(a) = arg(n) { if a == "--one" { together = 1; } else { names.push(a); } n += 1; }
    let mut running: crate::vec::Vec<(i64, &Test)> = crate::vec::Vec::new();
    let (mut good, mut bad) = (0, 0);
    let mut rest = all.iter().filter(|t| names.is_empty() || names.iter().any(|n| t.name.contains(n)));
    loop {
        if running.len() < together {
            if let Some(t) = rest.next() {
                let p = unsafe { x86_syscall(57, 0, 0, 0, 0, 0, 0) };
                if p == 0 { unsafe { x86_syscall(37, 300, 0, 0, 0, 0, 0); } (t.f)(); exit(0) }
                running.push((p, t));
                continue;
            }
        }
        if running.is_empty() { break }
        let mut state = 0u32;
        let p = unsafe { x86_syscall(61, !0, &raw mut state as usize as u64, 0, 0, 0, 0) };
        let Some(i) = running.iter().position(|r| r.0 == p) else { continue };
        let t = running.swap_remove(i).1;
        if (state != 0) == t.fails { good += 1; } else {
            bad += 1;
            crate::println!("{} {}", t.name, if state & 127 != 0 { crate::format!("was ended by signal {}", state & 127) } else { "failed".into() });
        }
    }
    crate::println!("{good} passed, {bad} failed");
    if bad > 0 { exit(1) }
}
