//! The cryptography, which stays the Rust that experts wrote and checked. Home-made cryptography
//! isn't safe, and a new compiler is no place to try it either: whether a secret shows in how
//! long something takes depends on every step of the machine code.
//!
//! This wraps `tls.rs` of the net layer in a few plain functions for programs in frde-lang. It's built once
//! and then only linked, so it costs nothing when something else changes.
//!
//! It trusts who calls it with the addresses, as every C interface does. `frde-lang/shims` are the only callers.
#![no_std]
extern crate alloc;
#[path = "../../../crates/net/src/quantum.rs"]
mod quantum;
#[path = "../../../crates/net/src/tls.rs"]
mod tls;
use alloc::{boxed::Box, string::String, sync::Arc, vec::Vec};
use core::{
    alloc::{GlobalAlloc, Layout},
    sync::atomic::{AtomicPtr, AtomicU64, Ordering},
};

/// What the program gives it: memory, and what to do when something is wrong.
#[repr(C)]
pub struct Host {
    alloc: unsafe extern "C" fn(usize, usize) -> *mut u8,
    dealloc: unsafe extern "C" fn(*mut u8, usize, usize),
    panic: unsafe extern "C" fn(*const u8, usize) -> !,
}
static HOST: AtomicPtr<Host> = AtomicPtr::new(core::ptr::null_mut());
fn host() -> Option<&'static Host> {
    // SAFETY: whoever called `vault_start` said that it stays.
    unsafe { HOST.load(Ordering::Acquire).as_ref() }
}
/// It's called before anything else, and as often as one likes.
#[no_mangle]
pub extern "C" fn vault_start(host: &'static Host) {
    HOST.store(core::ptr::from_ref(host).cast_mut(), Ordering::Release);
}
struct Memory;
unsafe impl GlobalAlloc for Memory {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        match host() {
            Some(h) => (h.alloc)(l.size(), l.align()),
            None => core::ptr::null_mut(),
        }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if let Some(h) = host() {
            (h.dealloc)(p, l.size(), l.align())
        }
    }
}
#[global_allocator]
static MEMORY: Memory = Memory;
#[panic_handler]
fn panic(i: &core::panic::PanicInfo) -> ! {
    use core::fmt::Write;
    struct Line([u8; 256], usize);
    impl Write for Line {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            for b in s.bytes().take(256 - self.1) {
                self.0[self.1] = b;
                self.1 += 1;
            }
            Ok(())
        }
    }
    let mut l = Line([0; 256], 0);
    let _ = write!(l, "{i}");
    unsafe {
        match host() {
            Some(h) => (h.panic)(l.0.as_ptr(), l.1),
            None => loop {},
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Bytes {
    at: *const u8,
    n: usize,
}
impl Bytes {
    fn of(b: &[u8]) -> Bytes {
        Bytes { at: b.as_ptr(), n: b.len() }
    }
    unsafe fn get<'a>(self) -> &'a [u8] {
        if self.n == 0 { &[] } else { core::slice::from_raw_parts(self.at, self.n) }
    }
}
#[repr(C)]
pub struct Step {
    wire: Bytes,
    plain: Bytes,
    problem: Bytes,
    ended: bool,
    sent: bool,
}
pub struct Config {
    all: Arc<rustls::ClientConfig>,
    clock: tls::Clock,
    /// The seconds, in the program's own clock.
    from: *const AtomicU64,
}
impl Config {
    unsafe fn look_at_clock(&self) {
        self.clock.set((*self.from).load(Ordering::Relaxed) * 1000);
    }
}
#[derive(Default)]
struct Last {
    wire: Vec<u8>,
    plain: Vec<u8>,
    problem: String,
}
pub struct Conn {
    config: *const Config,
    /// None if it couldn't be made.
    tls: Option<tls::Tls>,
    /// What came of the last step, which whoever asked may still be reading.
    last: Last,
}

#[no_mangle]
pub unsafe extern "C" fn vault_config(clock: *const AtomicU64, extra: *const Bytes, n: usize) -> *const Config {
    let extra: Vec<Vec<u8>> = (0..n).map(|i| (*extra.add(i)).get().to_vec()).collect();
    let own = tls::Clock::default();
    Box::into_raw(Box::new(Config { all: tls::config(&own, &extra), clock: own, from: clock }))
}
/// It always gives a connection, so that the problem has a place to stay until it's closed.
#[no_mangle]
pub unsafe extern "C" fn vault_open(config: &Config, host: Bytes, step: &mut Step) -> *mut Conn {
    config.look_at_clock();
    let made = match core::str::from_utf8(host.get()) {
        Ok(h) => tls::Tls::new(&config.all, h),
        Err(_) => Err("that isn't a valid host name".into()),
    };
    let (tls, problem) = match made {
        Ok(tls) => (Some(tls), String::new()),
        Err(why) => (None, why),
    };
    let conn = Box::new(Conn { config, tls, last: Last { problem, ..Last::default() } });
    step.problem = Bytes::of(conn.last.problem.as_bytes());
    Box::into_raw(conn)
}
#[no_mangle]
pub unsafe extern "C" fn vault_send(conn: &mut Conn, bytes: Bytes) {
    if let Some(tls) = &mut conn.tls {
        tls.send(bytes.get());
    }
}
#[no_mangle]
pub unsafe extern "C" fn vault_step(conn: &mut Conn, from: Bytes, step: &mut Step) {
    (*conn.config).look_at_clock();
    let Some(tls) = &mut conn.tls else { return };
    let l = &mut conn.last;
    l.wire.clear();
    l.plain.clear();
    l.problem = tls.advance(from.get(), &mut l.wire, &mut l.plain).err().unwrap_or_default();
    *step = Step { wire: Bytes::of(&l.wire), plain: Bytes::of(&l.plain), problem: Bytes::of(l.problem.as_bytes()), ended: tls.ended, sent: tls.sent() };
}
#[no_mangle]
pub unsafe extern "C" fn vault_close(conn: *mut Conn) {
    drop(Box::from_raw(conn));
}
#[no_mangle]
pub unsafe extern "C" fn vault_random(to: *mut u8, n: usize) -> bool {
    n == 0 || getrandom::fill(core::slice::from_raw_parts_mut(to, n)).is_ok()
}
