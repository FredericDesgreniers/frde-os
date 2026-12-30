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

#[derive(Clone, Debug, Default)]
pub struct Clock {
    unix_seconds: Arc<AtomicU64>,
}
impl Clock {
    pub fn set(&self, unix_ms: u64) {
        self.unix_seconds.store(unix_ms / 1000, Relaxed);
    }
}
impl TimeProvider for Clock {
    fn current_time(&self) -> Option<UnixTime> {
        Some(UnixTime::since_unix_epoch(core::time::Duration::from_secs(self.unix_seconds.load(Relaxed))))
    }
}

pub fn config(clock: &Clock, extra_authorities: &[Vec<u8>]) -> Arc<ClientConfig> {
    let mut roots = RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    for der in extra_authorities {
        let _ = roots.add(CertificateDer::from(der.clone()));
    }
    let mut provider = rustls_rustcrypto::provider();
    let x25519 = *provider.kx_groups.iter().find(|g| g.name() == NamedGroup::X25519).expect("the provider has X25519");
    let favourite = 0;
    provider.kx_groups.insert(favourite, Box::leak(Box::new(Hybrid { x25519 })));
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
    pub said_goodbye: bool,
}

impl Tls {
    pub fn new(config: &Arc<ClientConfig>, host: &str) -> Result<Self, String> {
        let name = ServerName::try_from(String::from(host)).map_err(|_| String::from("that isn't a valid host name"))?;
        let conn = UnbufferedClientConnection::new(config.clone(), name).map_err(explain)?;
        Ok(Tls { conn, incoming: Vec::new(), outgoing: Vec::new(), said_goodbye: false })
    }

    pub fn send_after_handshake(&mut self, bytes: &[u8]) {
        self.outgoing.extend(bytes);
    }
    pub fn all_encrypted(&self) -> bool {
        self.outgoing.is_empty()
    }

    pub fn advance(&mut self, from_network: &[u8], to_network: &mut Vec<u8>, decrypted: &mut Vec<u8>) -> Result<(), String> {
        self.incoming.extend(from_network);
        loop {
            let UnbufferedStatus { mut discard, state } = self.conn.process_tls_records(&mut self.incoming);
            let mut wait = false;
            let result = match state {
                Err(e) => Err(explain(e)),
                Ok(ConnectionState::EncodeTlsData(mut s)) => {
                    let at = to_network.len();
                    to_network.resize(at + 4096, 0);
                    let mut n = s.encode(&mut to_network[at..]);
                    if let Err(EncodeError::InsufficientSize(need)) = &n {
                        to_network.resize(at + need.required_size, 0);
                        n = s.encode(&mut to_network[at..]);
                    }
                    to_network.truncate(at + n.as_ref().map_or(0, |n| *n));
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
                        let at = to_network.len();
                        to_network.resize(at + self.outgoing.len() + self.outgoing.len() / 64 + 256, 0);
                        let mut n = s.encrypt(&self.outgoing, &mut to_network[at..]);
                        if let Err(EncryptError::InsufficientSize(need)) = &n {
                            to_network.resize(at + need.required_size, 0);
                            n = s.encrypt(&self.outgoing, &mut to_network[at..]);
                        }
                        to_network.truncate(at + n.as_ref().map_or(0, |n| *n));
                        self.outgoing.clear();
                        n.map(|_| ()).map_err(|_| "couldn't encrypt the request".into())
                    }
                }
                Ok(ConnectionState::ReadTraffic(mut s)) => {
                    let mut r = Ok(());
                    while let Some(record) = s.next_record() {
                        match record {
                            Ok(rec) => {
                                decrypted.extend(rec.payload);
                                discard += rec.discard;
                            }
                            Err(e) => r = Err(explain(e)),
                        }
                    }
                    r
                }
                Ok(ConnectionState::PeerClosed) => {
                    self.said_goodbye = true;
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
