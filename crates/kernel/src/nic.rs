//! The network card, and the network requests the harness asks for.
use crate::{
    log,
    virtio::{self, Desc, Device, Queue},
};
use alloc::{
    boxed::Box,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use fos_harness::{EffectKind, EffectResult, Start};
use fos_net::{readable, Mac, Net, Request, Response};
use serde_json::json;

/// Where the outside services are: the model, and delivery of messages.
const SERVICES: &str = "http://10.0.2.100";

const HAS_MAC: u64 = 1 << 5;
const HAS_STATUS: u64 = 1 << 16;
const BUFFERS: usize = 128;
const BUFFER: usize = 2048;
/// Before every packet, for features we don't use.
const HEADER: usize = 12;

struct Card {
    device: Device,
    mac: Mac,
    receive: Queue<BUFFERS>,
    transmit: Queue<BUFFERS>,
    /// Buffers for both queues, shared with the device and never freed.
    incoming: *mut [u8; BUFFER],
    outgoing: *mut [u8; BUFFER],
    free: Vec<usize>,
}

impl Card {
    fn find() -> Option<Card> {
        let device = virtio::find(1, HAS_MAC | HAS_STATUS)?;
        let (receive, transmit) = (device.queue(0)?, device.queue(1)?);
        let buffers = || Box::into_raw(vec![[0u8; BUFFER]; BUFFERS].into_boxed_slice()).cast();
        let mac = core::array::from_fn(|i| unsafe { virtio::get::<u8>(device.config + i as u64) });
        let mut c = Card {
            device,
            mac,
            receive,
            transmit,
            incoming: buffers(),
            outgoing: buffers(),
            free: (0..BUFFERS).collect(),
        };
        (0..BUFFERS).for_each(|i| c.offer(i));
        c.device.ready();
        c.receive.ring();
        Some(c)
    }

    /// Give a buffer to the card to receive into.
    fn offer(&mut self, i: usize) {
        let addr = self.incoming.wrapping_add(i) as u64;
        self.receive.describe(i, Desc { addr, len: BUFFER as u32, flags: virtio::WRITE, next: 0 });
        self.receive.submit(i as u16);
    }

    fn plugged(&self) -> bool {
        self.device.features & HAS_STATUS == 0 || unsafe { virtio::get::<u16>(self.device.config + 6) } & 1 != 0
    }

    fn next(&mut self) -> Option<Vec<u8>> {
        let (i, len) = self.receive.done()?;
        // Copied out, because the card may reuse the buffer right away.
        let buffer = unsafe { self.incoming.add(i).read_volatile() };
        self.offer(i);
        Some(buffer[..len.min(BUFFER)].get(HEADER..).unwrap_or_default().to_vec())
    }

    fn send(&mut self, frame: &[u8]) {
        while let Some((i, _)) = self.transmit.done() {
            self.free.push(i);
        }
        // With no room left the packet is lost, which networks are allowed to do.
        if frame.len() > BUFFER - HEADER {
            return;
        }
        let Some(i) = self.free.pop() else { return };
        let mut buffer = [0; BUFFER];
        buffer[HEADER..][..frame.len()].copy_from_slice(frame);
        let at = self.outgoing.wrapping_add(i);
        unsafe { at.write_volatile(buffer) };
        self.transmit.describe(i, Desc { addr: at as u64, len: (HEADER + frame.len()) as u32, flags: 0, next: 0 });
        self.transmit.submit(i as u16);
        self.transmit.ring();
    }
}

fn random() -> u64 {
    let mut b = [0; 8];
    getrandom::getrandom(&mut b).expect("the processor has no random number generator");
    u64::from_le_bytes(b)
}

pub struct Network {
    card: Card,
    net: Net,
    /// How to read each answer: for the harness itself, or as a web page.
    pending: Vec<(u64, Kind)>,
}
#[derive(Clone, Copy)]
enum Kind {
    Service,
    Web { raw: bool },
}

impl Network {
    pub fn start() -> Option<Self> {
        if getrandom::getrandom(&mut [0; 8]).is_err() {
            log!("network: this processor can't make random numbers, so it's off");
            return None;
        }
        let Some(card) = Card::find() else {
            log!("network: no card found");
            return None;
        };
        let m = card.mac;
        log!("network: card {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", m[0], m[1], m[2], m[3], m[4], m[5]);
        Some(Network { net: Net::new(m, Box::new(random), &[]), card, pending: Vec::new() })
    }

    pub fn address(&self) -> Option<String> {
        self.net.address().map(|[a, b, c, d]| format!("{a}.{b}.{c}.{d}"))
    }

    /// Move packets both ways. True if any arrived.
    pub fn poll(&mut self, now: u64, wall: u64) -> bool {
        self.net.link(now, self.card.plugged());
        let mut arrived = false;
        // Leave time for everything else when packets never stop coming.
        for _ in 0..BUFFERS {
            let Some(frame) = self.card.next() else { break };
            self.net.receive(now, &frame);
            arrived = true;
        }
        if arrived {
            self.card.receive.ring();
        }
        self.net.poll(now, wall);
        while let Some(frame) = self.net.transmit() {
            self.card.send(&frame);
        }
        arrived
    }

    /// Start an effect. False if it isn't one for the network.
    pub fn carry_out(&mut self, now: u64, s: &Start) -> bool {
        let service = |path: &str, body: String| Request {
            method: "POST".into(),
            url: format!("{SERVICES}{path}"),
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
        self.net.start(now, s.id, request);
        true
    }

    /// Forget requests the harness no longer waits for.
    pub fn keep(&mut self, now: u64, wanted: impl Fn(u64) -> bool) {
        self.pending.retain(|(id, _)| wanted(*id));
        self.net.keep(now, wanted);
    }

    pub fn finished(&mut self) -> Vec<(u64, EffectResult)> {
        let done = self.net.finished();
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
