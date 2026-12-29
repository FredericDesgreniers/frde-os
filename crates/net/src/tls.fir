//! HTTPS, when Fir compiles this layer. The Rust in `tls.rs` does the work, as a library
//! of its own (`fir/vault`), because home-made cryptography isn't safe.
use alloc::{string::String, sync::Arc, vec::Vec};
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};
use rustls::ClientConfig;

/// Some bytes that belong to the other side.
#[repr(C)]
struct Bytes { at: *const u8, n: usize }
/// What came of a step. It's valid until the next call for the same connection.
#[repr(C)]
struct Step { wire: Bytes, plain: Bytes, problem: Bytes, ended: bool, sent: bool }

/// What the vault needs from here, since it has nothing of its own.
#[repr(C)]
struct Host { alloc: extern "C" fn(usize, usize) -> *mut u8, dealloc: extern "C" fn(*mut u8, usize, usize), panic: extern "C" fn(*const u8, usize) -> ! }
static HOST: Host = Host { alloc: take, dealloc: give, panic: broken };
extern "C" fn take(size: usize, align: usize) -> *mut u8 {
    unsafe { alloc::alloc::alloc(alloc::alloc::Layout::from_size_align_unchecked(size, align)) }
}
extern "C" fn give(p: *mut u8, size: usize, align: usize) {
    unsafe { alloc::alloc::dealloc(p, alloc::alloc::Layout::from_size_align_unchecked(size, align)) }
}
extern "C" fn broken(why: *const u8, n: usize) -> ! {
    panic!("{}", String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(why, n) }))
}

extern "C" {
    fn vault_start(host: *const Host);
    fn vault_config(clock: *const AtomicU64, extra: *const Bytes, n: usize) -> usize;
    fn vault_open(config: usize, host: Bytes, step: *mut Step) -> usize;
    fn vault_send(conn: usize, bytes: Bytes);
    fn vault_step(conn: usize, from: Bytes, step: *mut Step);
    fn vault_close(conn: usize);
}
impl Bytes {
    fn of(b: &[u8]) -> Bytes { Bytes { at: b.as_ptr(), n: b.len() } }
    const NONE: Bytes = Bytes { at: core::ptr::null(), n: 0 };
    /// What the vault answers is text or bytes that stay until the next call.
    fn copy(&self, to: &mut Vec<u8>) {
        if self.n > 0 {
            to.extend_from_slice(unsafe { core::slice::from_raw_parts(self.at, self.n) });
        }
    }
    fn text(&self) -> String {
        let mut v = Vec::new();
        self.copy(&mut v);
        String::from_utf8_lossy(&v).into_owned()
    }
}
impl Step {
    const NONE: Step = Step { wire: Bytes::NONE, plain: Bytes::NONE, problem: Bytes::NONE, ended: false, sent: true };
}

/// The wall clock, for checking certificate dates.
#[derive(Clone, Debug, Default)]
pub struct Clock(Arc<AtomicU64>);
impl Clock {
    pub fn set(&self, ms: u64) {
        self.0.store(ms / 1000, Relaxed);
    }
}

/// Trust the usual public authorities, plus any extra ones given.
pub fn config(clock: &Clock, extra: &[Vec<u8>]) -> Arc<ClientConfig> {
    let extra: Vec<Bytes> = extra.iter().map(|e| Bytes::of(e)).collect();
    // The vault reads the clock from now on, so this one is never given back.
    let clock = Arc::into_raw(clock.0.clone());
    unsafe { vault_start(&HOST) };
    Arc::new(ClientConfig(unsafe { vault_config(clock, extra.as_ptr(), extra.len()) }))
}

pub struct Tls {
    conn: usize,
    sent: bool,
    /// The server said goodbye, so nothing was cut off.
    pub ended: bool,
}
impl Drop for Tls {
    fn drop(&mut self) {
        unsafe { vault_close(self.conn) }
    }
}
impl Tls {
    pub fn new(config: &Arc<ClientConfig>, host: &str) -> Result<Self, String> {
        let mut step = Step::NONE;
        match unsafe { vault_open(config.0, Bytes::of(host.as_bytes()), &mut step) } {
            0 => Err(step.problem.text()),
            conn => Ok(Tls { conn, sent: true, ended: false }),
        }
    }
    /// Queue data to be encrypted once the handshake is done.
    pub fn send(&mut self, bytes: &[u8]) {
        self.sent &= bytes.is_empty();
        unsafe { vault_send(self.conn, Bytes::of(bytes)) }
    }
    /// Everything given to `send` has been encrypted.
    pub fn sent(&self) -> bool {
        self.sent
    }
    /// Feed bytes from the network. Adds what to send to `wire` and decrypted data to `plain`.
    pub fn advance(&mut self, from: &[u8], wire: &mut Vec<u8>, plain: &mut Vec<u8>) -> Result<(), String> {
        let mut step = Step::NONE;
        unsafe { vault_step(self.conn, Bytes::of(from), &mut step) };
        step.wire.copy(wire);
        step.plain.copy(plain);
        (self.ended, self.sent) = (step.ended, step.sent);
        if step.problem.n > 0 { Err(step.problem.text()) } else { Ok(()) }
    }
}
