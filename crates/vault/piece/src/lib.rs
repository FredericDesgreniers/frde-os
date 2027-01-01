//! The vault as one piece of machine code, with a few plain functions around it. It's built once and
//! then only linked, so it costs nothing when something else changes.
//!
//! It trusts who calls it with the addresses, as every C interface does. `../src/lib.frde` is the only caller.
#![no_std]
extern crate alloc;
use alloc::{boxed::Box, string::String, sync::Arc, vec::Vec};
use core::{
    alloc::{GlobalAlloc, Layout},
    sync::atomic::{AtomicPtr, AtomicU64, Ordering},
};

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
    said_goodbye: bool,
    all_encrypted: bool,
}
pub struct Config {
    all: Arc<fos_vault::ClientConfig>,
    clock: fos_vault::Clock,
    host_unix_seconds: *const AtomicU64,
}
impl Config {
    unsafe fn look_at_clock(&self) {
        self.clock.set((*self.host_unix_seconds).load(Ordering::Relaxed) * 1000);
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
    tls_if_it_could_be_made: Option<fos_vault::Tls>,
    maybe_still_read_by_the_host: Last,
}

#[no_mangle]
pub unsafe extern "C" fn vault_config(clock: *const AtomicU64, extra: *const Bytes, n: usize) -> *const Config {
    let extra: Vec<Vec<u8>> = (0..n).map(|i| (*extra.add(i)).get().to_vec()).collect();
    let own = fos_vault::Clock::default();
    Box::into_raw(Box::new(Config { all: fos_vault::config(&own, &extra), clock: own, host_unix_seconds: clock }))
}
// WHY: a connection that can't be made is given too, so that the problem has a place to stay until it's closed.
#[no_mangle]
pub unsafe extern "C" fn vault_open(config: &Config, host: Bytes, step: &mut Step) -> *mut Conn {
    config.look_at_clock();
    let made = match core::str::from_utf8(host.get()) {
        Ok(h) => fos_vault::Tls::new(&config.all, h),
        Err(_) => Err("that isn't a valid host name".into()),
    };
    let (tls, problem) = match made {
        Ok(tls) => (Some(tls), String::new()),
        Err(why) => (None, why),
    };
    let conn = Box::new(Conn { config, tls_if_it_could_be_made: tls, maybe_still_read_by_the_host: Last { problem, ..Last::default() } });
    step.problem = Bytes::of(conn.maybe_still_read_by_the_host.problem.as_bytes());
    Box::into_raw(conn)
}
#[no_mangle]
pub unsafe extern "C" fn vault_send(conn: &mut Conn, bytes: Bytes) {
    if let Some(tls) = &mut conn.tls_if_it_could_be_made {
        tls.send_after_handshake(bytes.get());
    }
}
#[no_mangle]
pub unsafe extern "C" fn vault_step(conn: &mut Conn, from: Bytes, step: &mut Step) {
    (*conn.config).look_at_clock();
    let Some(tls) = &mut conn.tls_if_it_could_be_made else { return };
    let l = &mut conn.maybe_still_read_by_the_host;
    l.wire.clear();
    l.plain.clear();
    l.problem = tls.advance(from.get(), &mut l.wire, &mut l.plain).err().unwrap_or_default();
    *step = Step { wire: Bytes::of(&l.wire), plain: Bytes::of(&l.plain), problem: Bytes::of(l.problem.as_bytes()), said_goodbye: tls.said_goodbye, all_encrypted: tls.all_encrypted() };
}
#[no_mangle]
pub unsafe extern "C" fn vault_close(conn: *mut Conn) {
    drop(Box::from_raw(conn));
}
#[no_mangle]
pub unsafe extern "C" fn vault_random(to: *mut u8, n: usize) -> bool {
    n == 0 || fos_vault::random(core::slice::from_raw_parts_mut(to, n))
}
#[no_mangle]
pub unsafe extern "C" fn vault_hash(of: Bytes, to: &mut [u8; 32]) {
    *to = fos_vault::hash(of.get());
}
#[no_mangle]
pub unsafe extern "C" fn vault_new_key(to: &mut [u8; 256]) -> usize {
    let Some(key) = fos_vault::new_key().filter(|k| k.len() <= to.len()) else { return 0 };
    to[..key.len()].copy_from_slice(&key);
    key.len()
}
#[no_mangle]
pub unsafe extern "C" fn vault_public_point(key: Bytes, to: &mut [u8; 65]) -> bool {
    fos_vault::public_point(key.get()).map(|p| *to = p).is_some()
}
#[no_mangle]
pub unsafe extern "C" fn vault_sign(key: Bytes, what: Bytes, to: &mut [u8; 64]) -> bool {
    fos_vault::sign(key.get(), what.get()).map(|s| *to = s).is_some()
}
#[no_mangle]
pub unsafe extern "C" fn vault_is_key(key: Bytes) -> bool {
    fos_vault::is_key(key.get())
}
#[no_mangle]
pub unsafe extern "C" fn vault_signed(key: Bytes, what: Bytes, signature: Bytes) -> bool {
    fos_vault::signed(key.get(), what.get(), signature.get())
}
