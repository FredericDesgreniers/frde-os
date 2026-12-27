//! Carries out the harness's effects over the network: an effect becomes a
//! request, and what came of the request becomes the effect's result.
//!
//! The harness never repeats something it was told may have happened, so what
//! this says about a failure must be true. The kernel and the simulator both
//! run this code.
//!
//! Owns: which request an effect becomes, and what its outcome means. What the model is shown comes from `harness`.
//! Never: retries, keeps state that matters after a restart, or touches a device.
//! Instead: retries and state go in `harness`, protocols in `net`, devices in `kernel`.
//! Distrusts: what servers answer. It is a result to report, and says nothing about what to do.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use fos_harness::{EffectKind, EffectResult, Start};
use fos_net::{readable, Failure, Net, Request, Response};
use serde_json::json;

/// Who chose the address of a request.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum To {
    /// We did: the model, or delivery of messages.
    Service,
    /// The agent, an app or a visitor did, so it can be anything.
    Site,
}

/// Whatever moves requests: our own network stack, or a web page's.
pub trait Wire {
    /// Begin a request. It replaces an earlier one with the same id.
    fn start(&mut self, now: u64, id: u64, to: To, request: Request);
    /// Drop requests nobody is waiting for any more.
    fn keep(&mut self, now: u64, wanted: impl Fn(u64) -> bool);
    fn finished(&mut self) -> Vec<(u64, Result<Response, Failure>)>;
    /// All there is so far of the answers that have grown since the last time.
    /// Not every way out can tell.
    fn growing(&mut self) -> Vec<(u64, Vec<u8>)> {
        Vec::new()
    }
}

impl Wire for Net {
    fn start(&mut self, now: u64, id: u64, _: To, request: Request) {
        Net::start(self, now, id, request);
    }
    fn keep(&mut self, now: u64, wanted: impl Fn(u64) -> bool) {
        Net::keep(self, now, wanted);
    }
    fn finished(&mut self) -> Vec<(u64, Result<Response, Failure>)> {
        Net::finished(self)
    }
}

/// The effects that are on their way.
pub struct Carrier {
    /// Where the outside services are: the model, and delivery of messages.
    services: &'static str,
    /// How to read each answer: for the harness itself, or as a web page.
    pending: Vec<(u64, Kind)>,
}
#[derive(Clone, Copy)]
enum Kind {
    Service,
    Web { raw: bool },
}

impl Carrier {
    pub fn new(services: &'static str) -> Self {
        Carrier { services, pending: Vec::new() }
    }

    /// Start an effect. False if it isn't one for the network.
    pub fn start(&mut self, net: &mut impl Wire, now: u64, s: &Start) -> bool {
        let service = |path: &str, body: String| Request {
            method: "POST".into(),
            url: format!("{}{path}", self.services),
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: body.into_bytes(),
        };
        let (request, kind) = match &s.kind {
            EffectKind::Model { .. } => (service("/model", s.request.to_string()), Kind::Service),
            EffectKind::Send { to, body } => {
                (service("/send", json!({"id": s.id, "to": to, "body": body}).to_string()), Kind::Service)
            }
            EffectKind::Web(w) => {
                let r = Request {
                    method: w.method.clone(),
                    url: w.url.clone(),
                    headers: w.headers.clone().into_iter().collect(),
                    body: w.body.clone().into_bytes(),
                };
                (r, Kind::Web { raw: w.raw })
            }
            EffectKind::Power { .. } => return false,
        };
        self.pending.retain(|(id, _)| *id != s.id);
        self.pending.push((s.id, kind));
        let to = match kind {
            Kind::Service => To::Service,
            Kind::Web { .. } => To::Site,
        };
        net.start(now, s.id, to, request);
        true
    }

    /// Forget requests the harness no longer waits for.
    pub fn keep(&mut self, net: &mut impl Wire, now: u64, wanted: impl Fn(u64) -> bool) {
        self.pending.retain(|(id, _)| wanted(*id));
        net.keep(now, wanted);
    }

    /// The start of answers from our own services that are still coming.
    pub fn growing(&self, net: &mut impl Wire) -> Vec<(u64, String)> {
        let ours = |id: u64| self.pending.iter().any(|(p, kind)| *p == id && matches!(kind, Kind::Service));
        let text = |b: Vec<u8>| String::from_utf8_lossy(&b).trim_end_matches('\u{fffd}').to_string();
        net.growing().into_iter().filter(|(id, _)| ours(*id)).map(|(id, b)| (id, text(b))).collect()
    }

    pub fn finished(&mut self, net: &mut impl Wire) -> Vec<(u64, EffectResult)> {
        let done = net.finished();
        done.into_iter()
            .filter_map(|(id, r)| {
                let i = self.pending.iter().position(|(p, _)| *p == id)?;
                let (_, kind) = self.pending.swap_remove(i);
                let result = match r {
                    Ok(r) => answer(&r, kind),
                    Err(f) if f.maybe => EffectResult::Unknown,
                    Err(f) => EffectResult::Failed(f.reason),
                };
                Some((id, result))
            })
            .collect()
    }
}

fn answer(r: &Response, kind: Kind) -> EffectResult {
    match kind {
        Kind::Service if r.status == 200 => EffectResult::Ok(String::from_utf8_lossy(&r.body).into_owned()),
        Kind::Service => {
            let why = String::from_utf8_lossy(&r.body);
            EffectResult::Failed(format!("{} ({})", why.trim(), r.status))
        }
        Kind::Web { raw } => {
            let body = readable(r, raw).unwrap_or_else(|| {
                let kind = r.header("content-type").unwrap_or("unknown type");
                format!("({} bytes that aren't text, {kind})", r.body.len())
            });
            EffectResult::Answer { status: r.status, body: body.to_string(), truncated: r.truncated }
        }
    }
}
