//! HTTPS. The protocol and cryptography come from rustls and RustCrypto, since
//! home-made cryptography isn't safe. This connects them to our TCP.
use crate::quantum::Hybrid;
use alloc::{boxed::Box, string::String, sync::Arc, vec::Vec};
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};
use rustls::{
    client::{Resumption, UnbufferedClientConnection},
    pki_types::{CertificateDer, ServerName, UnixTime},
    time_provider::TimeProvider,
    unbuffered::{ConnectionState, EncodeError, EncryptError, UnbufferedStatus},
    CertificateError, ClientConfig, Error, NamedGroup, RootCertStore,
};

/// The wall clock, for checking certificate dates.
#[derive(Clone, Debug, Default)]
pub struct Clock(Arc<AtomicU64>);
impl Clock {
    pub fn set(&self, ms: u64) {
        self.0.store(ms / 1000, Relaxed);
    }
}
impl TimeProvider for Clock {
    fn current_time(&self) -> Option<UnixTime> {
        Some(UnixTime::since_unix_epoch(core::time::Duration::from_secs(self.0.load(Relaxed))))
    }
}

/// Trust the usual public authorities, plus any extra ones given.
pub fn config(clock: &Clock, extra: &[Vec<u8>]) -> Arc<ClientConfig> {
    let mut roots = RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    for der in extra {
        let _ = roots.add(CertificateDer::from(der.clone()));
    }
    let mut provider = rustls_rustcrypto::provider();
    let x25519 = provider.kx_groups.iter().find(|g| g.name() == NamedGroup::X25519).expect("the provider has X25519");
    // First, so that it's used wherever the site can.
    provider.kx_groups.insert(0, Box::leak(Box::new(Hybrid(*x25519))));
    let mut c = ClientConfig::builder_with_details(Arc::new(provider), Arc::new(clock.clone()))
        .with_safe_default_protocol_versions()
        .expect("the provider supports TLS 1.2 and 1.3")
        .with_root_certificates(roots)
        .with_no_client_auth();
    c.resumption = Resumption::disabled();
    Arc::new(c)
}

pub struct Tls {
    conn: UnbufferedClientConnection,
    incoming: Vec<u8>,
    outgoing: Vec<u8>,
    /// The server said goodbye, so nothing was cut off.
    pub ended: bool,
}

impl Tls {
    pub fn new(config: &Arc<ClientConfig>, host: &str) -> Result<Self, String> {
        let name = ServerName::try_from(String::from(host)).map_err(|_| String::from("that isn't a valid host name"))?;
        let conn = UnbufferedClientConnection::new(config.clone(), name).map_err(explain)?;
        Ok(Tls { conn, incoming: Vec::new(), outgoing: Vec::new(), ended: false })
    }

    /// Queue data to be encrypted once the handshake is done.
    pub fn send(&mut self, bytes: &[u8]) {
        self.outgoing.extend(bytes);
    }
    /// Everything given to `send` has been encrypted.
    pub fn sent(&self) -> bool {
        self.outgoing.is_empty()
    }

    /// Feed bytes from the network. Adds what to send to `wire` and decrypted data to `plain`.
    pub fn advance(&mut self, from: &[u8], wire: &mut Vec<u8>, plain: &mut Vec<u8>) -> Result<(), String> {
        self.incoming.extend(from);
        loop {
            let UnbufferedStatus { mut discard, state } = self.conn.process_tls_records(&mut self.incoming);
            let mut wait = false;
            let result = match state {
                Err(e) => Err(explain(e)),
                Ok(ConnectionState::EncodeTlsData(mut s)) => {
                    let at = wire.len();
                    wire.resize(at + 4096, 0);
                    let mut n = s.encode(&mut wire[at..]);
                    if let Err(EncodeError::InsufficientSize(need)) = &n {
                        wire.resize(at + need.required_size, 0);
                        n = s.encode(&mut wire[at..]);
                    }
                    wire.truncate(at + n.as_ref().map_or(0, |n| *n));
                    n.map(|_| ()).map_err(|_| "couldn't write the handshake".into())
                }
                Ok(ConnectionState::TransmitTlsData(s)) => {
                    s.done();
                    Ok(())
                }
                Ok(ConnectionState::WriteTraffic(mut s)) => {
                    wait = self.outgoing.is_empty();
                    if wait {
                        Ok(())
                    } else {
                        let at = wire.len();
                        wire.resize(at + self.outgoing.len() + self.outgoing.len() / 64 + 256, 0);
                        let mut n = s.encrypt(&self.outgoing, &mut wire[at..]);
                        if let Err(EncryptError::InsufficientSize(need)) = &n {
                            wire.resize(at + need.required_size, 0);
                            n = s.encrypt(&self.outgoing, &mut wire[at..]);
                        }
                        wire.truncate(at + n.as_ref().map_or(0, |n| *n));
                        self.outgoing.clear();
                        n.map(|_| ()).map_err(|_| "couldn't encrypt the request".into())
                    }
                }
                Ok(ConnectionState::ReadTraffic(mut s)) => {
                    let mut r = Ok(());
                    while let Some(record) = s.next_record() {
                        match record {
                            Ok(rec) => {
                                plain.extend(rec.payload);
                                discard += rec.discard;
                            }
                            Err(e) => r = Err(explain(e)),
                        }
                    }
                    r
                }
                Ok(ConnectionState::PeerClosed) => {
                    self.ended = true;
                    Ok(())
                }
                Ok(ConnectionState::Closed | ConnectionState::BlockedHandshake) => {
                    wait = true;
                    Ok(())
                }
                Ok(_) => Err("unexpected data".into()),
            };
            self.incoming.drain(..discard.min(self.incoming.len()));
            result?;
            if wait {
                return Ok(());
            }
        }
    }
}

fn explain(e: Error) -> String {
    let why = match &e {
        Error::InvalidCertificate(c) => match c {
            CertificateError::Expired | CertificateError::ExpiredContext { .. } => "its certificate has expired",
            CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. } => {
                "its certificate isn't valid yet, so this computer's clock may be wrong"
            }
            CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
                "its certificate belongs to a different site"
            }
            CertificateError::UnknownIssuer => "its certificate isn't from an authority I trust",
            _ => return alloc::format!("the connection isn't secure: {e}"),
        },
        _ => return alloc::format!("the secure connection failed: {e}"),
    };
    alloc::format!("the connection isn't secure: {why}")
}
