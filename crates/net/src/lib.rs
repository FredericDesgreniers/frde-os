//! Networking, from Ethernet frames up to web requests. There is no I/O here:
//! the kernel moves frames between this and the card, and the simulator moves
//! them between this and a network that misbehaves.
//!
//! ```text
//! Net (requests) -> http -> tls -> Stack: tcp, dns -> ip -> arp, dhcp -> frames
//! ```
//!
//! Owns: protocols, from frames to HTTPS, whether a failed request may have arrived, and turning an answer into text.
//! Never: knows about effects, agents or devices, or repeats a request that may change something.
//! Instead: effects go in `effects`, retries in `harness`, the card in `kernel`.
//! Distrusts: everything that arrives: packets, names, certificates and answers.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

mod http;
mod quantum;
mod stack;
mod tcp;
mod tls;
mod wire;

pub use http::{html_to_text, readable, Request, Response, Url, MAX_BODY};
pub use wire::{Ip, Mac};

use alloc::{boxed::Box, collections::BTreeMap, format, string::String, sync::Arc, vec::Vec};
use http::Reader;
use stack::{Resolved, Stack};
use tls::Tls;

const CONNECT_MS: u64 = 10_000;
/// Give up when nothing has arrived for this long.
const SILENCE_MS: u64 = 60_000;
/// Longest a whole request may take.
const TOTAL_MS: u64 = 110_000;
const MAX_REDIRECTS: u32 = 8;

/// Why a request didn't work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub reason: String,
    /// The server may have received it, so it may have had an effect.
    pub maybe: bool,
}

impl Failure {
    /// `sent` is false only if the request certainly never left.
    pub fn of(request: &Request, sent: bool, reason: String) -> Self {
        Failure { reason, maybe: sent && !request.repeatable() }
    }
}

enum Phase {
    Resolve,
    Connect { port: u16, since: u64, others: Vec<Ip> },
    Exchange { port: u16, tls: Option<Box<Tls>>, reader: Reader, heard: u64 },
}

struct Job {
    request: Request,
    url: Url,
    phase: Phase,
    redirects: u32,
    deadline: u64,
    /// The request left this machine, at least partly.
    sent: bool,
}

pub struct Net {
    stack: Stack,
    clock: tls::Clock,
    tls: Arc<rustls::ClientConfig>,
    jobs: BTreeMap<u64, Job>,
    done: Vec<(u64, Result<Response, Failure>)>,
}

impl Net {
    /// `random` must be hard to predict, since it protects connections and
    /// lookups from forgery. `authorities` are extra certificates to trust.
    pub fn new(mac: Mac, random: Box<dyn FnMut() -> u64>, authorities: &[Vec<u8>]) -> Self {
        let clock = tls::Clock::default();
        let tls = tls::config(&clock, authorities);
        Net { stack: Stack::new(mac, random), clock, tls, jobs: BTreeMap::new(), done: Vec::new() }
    }

    pub fn link(&mut self, now: u64, up: bool) {
        self.stack.link(now, up);
    }
    /// Our address, once the network has given us one.
    pub fn address(&self) -> Option<Ip> {
        self.stack.address()
    }
    pub fn receive(&mut self, now: u64, frame: &[u8]) {
        self.stack.receive(now, frame);
    }
    pub fn transmit(&mut self) -> Option<Vec<u8>> {
        self.stack.transmit()
    }

    /// Begin a request. It replaces an earlier one with the same id.
    pub fn start(&mut self, now: u64, id: u64, request: Request) {
        self.keep(now, |other| other != id);
        match Url::parse(&request.url) {
            Ok(url) => {
                self.jobs.insert(id, Job { request, url, phase: Phase::Resolve, redirects: 0, deadline: now + TOTAL_MS, sent: false });
            }
            Err(reason) => self.done.push((id, Err(Failure { reason, maybe: false }))),
        }
    }

    /// Drop requests nobody is waiting for any more.
    pub fn keep(&mut self, now: u64, wanted: impl Fn(u64) -> bool) {
        for (_, job) in self.jobs.extract_if(.., |id, _| !wanted(*id)) {
            if let Phase::Connect { port, .. } | Phase::Exchange { port, .. } = job.phase {
                self.stack.release(now, port, true);
            }
        }
    }

    pub fn finished(&mut self) -> Vec<(u64, Result<Response, Failure>)> {
        core::mem::take(&mut self.done)
    }

    /// `now` counts milliseconds and never jumps. `wall` is the time of day.
    pub fn poll(&mut self, now: u64, wall: u64) {
        self.clock.set(wall);
        self.stack.poll(now);
        let (stack, tls, done) = (&mut self.stack, &self.tls, &mut self.done);
        self.jobs.retain(|id, job| match job.step(now, stack, tls) {
            Ok(None) => true,
            Ok(Some(r)) => {
                done.push((*id, Ok(r)));
                false
            }
            Err(reason) => {
                if let Phase::Connect { port, .. } | Phase::Exchange { port, .. } = job.phase {
                    stack.release(now, port, true);
                }
                done.push((*id, Err(Failure::of(&job.request, job.sent, reason))));
                false
            }
        });
        // Send what the requests just queued.
        self.stack.poll(now);
    }
}

impl Job {
    fn step(&mut self, now: u64, stack: &mut Stack, config: &Arc<rustls::ClientConfig>) -> Result<Option<Response>, String> {
        let host = &self.url.host;
        if now > self.deadline {
            return Err(format!("{host} took too long"));
        }
        match &mut self.phase {
            Phase::Resolve => {
                if stack.address().is_none() {
                    return Err("there's no network".into());
                }
                let mut parts = host.split('.').map(|p| p.parse::<u8>().ok());
                let literal = match (parts.next(), parts.next(), parts.next(), parts.next(), parts.next()) {
                    (Some(Some(a)), Some(Some(b)), Some(Some(c)), Some(Some(d)), None) => Some([a, b, c, d]),
                    _ => None,
                };
                let mut found = match literal {
                    Some(ip) => alloc::vec![ip],
                    None => match stack.resolve(now, host) {
                        Resolved::Waiting => return Ok(None),
                        Resolved::Found(ips) => ips,
                        Resolved::Missing => return Err(format!("there's no site called {host}")),
                        Resolved::NoAnswer => return Err(format!("nothing could tell me where {host} is")),
                    },
                };
                let port = stack.connect(now, (found.remove(0), self.url.port));
                self.phase = Phase::Connect { port, since: now, others: found };
                Ok(None)
            }
            Phase::Connect { port, since, others } => {
                let (connected, error) = stack.tcp(*port).map_or((false, true), |t| (t.connected(), t.error.is_some()));
                if error || now > *since + CONNECT_MS {
                    if others.is_empty() {
                        return Err(format!("{host} can't be reached"));
                    }
                    stack.release(now, *port, true);
                    *port = stack.connect(now, (others.remove(0), self.url.port));
                    *since = now;
                    return Ok(None);
                }
                if !connected {
                    return Ok(None);
                }
                let port = *port;
                // A redirect to another site must not carry credentials along.
                let own = Url::parse(&self.request.url).is_ok_and(|u| u.origin() == self.url.origin());
                let message = self.request.encode(&self.url, own);
                let tls = if self.url.secure {
                    let mut t = Tls::new(config, host)?;
                    t.send(&message);
                    let mut wire = Vec::new();
                    t.advance(&[], &mut wire, &mut Vec::new())?;
                    if let Some(c) = stack.tcp(port) {
                        c.send(&wire);
                    }
                    Some(Box::new(t))
                } else {
                    self.sent = true;
                    if let Some(c) = stack.tcp(port) {
                        c.send(&message);
                    }
                    None
                };
                self.phase = Phase::Exchange { port, tls, reader: Reader::new(&self.request.method), heard: now };
                Ok(None)
            }
            Phase::Exchange { port, tls, reader, heard } => {
                let port = *port;
                let Some(tcp) = stack.tcp(port) else { return Err("the connection was lost".into()) };
                let bytes = tcp.receive();
                let ended = tcp.ended();
                let error = tcp.error;
                if !bytes.is_empty() {
                    *heard = now;
                }
                let mut plain = Vec::new();
                let bytes = match tls {
                    Some(t) if !bytes.is_empty() || ended => {
                        let mut wire = Vec::new();
                        let r = t.advance(&bytes, &mut wire, &mut plain);
                        self.sent |= t.sent();
                        tcp.send(&wire);
                        r?;
                        plain
                    }
                    Some(_) => plain,
                    None => bytes,
                };
                let goodbye = tls.as_ref().map(|t| t.ended);
                let over = ended || error.is_some() || goodbye == Some(true);
                let answer = reader.read(&bytes, over).map_err(|e| match error {
                    Some(_) => format!("the connection to {host} was lost"),
                    None => e,
                });
                match answer? {
                    Some(mut r) => {
                        // Without a goodbye, someone may have cut the end off.
                        let open_ended = r.header("content-length").is_none() && r.header("transfer-encoding").is_none();
                        r.truncated |= open_ended && (goodbye == Some(false) || error.is_some());
                        stack.release(now, port, r.truncated);
                        self.redirect(r)
                    }
                    None if now > *heard + SILENCE_MS => Err(format!("{host} stopped answering")),
                    None => Ok(None),
                }
            }
        }
    }

    fn redirect(&mut self, r: Response) -> Result<Option<Response>, String> {
        let to = r.header("location").filter(|_| !self.request.only_here && self.request.repeatable() && matches!(r.status, 301..=303 | 307 | 308));
        let Some(to) = to else { return Ok(Some(r)) };
        self.redirects += 1;
        if self.redirects > MAX_REDIRECTS {
            return Err("it redirected too many times".into());
        }
        self.url = self.url.join(to)?;
        self.phase = Phase::Resolve;
        Ok(None)
    }
}
