//! HTTPS, when Fir compiles this layer. The Rust in `tls.rs` does the work, as a library of
//! its own (`fir/vault`), because home-made cryptography isn't safe. `fir/shims/rustls.fir` calls it.
use alloc::{sync::Arc, vec::Vec};
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};
use rustls::ClientConfig;
pub use rustls::Tls;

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
    Arc::new(ClientConfig::new(clock.0.clone(), extra))
}
