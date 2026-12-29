//! The network card, and what is sent and received through it.
use crate::{
    log,
    virtio::{self, Desc, Device, Queue},
};
use alloc::{
    boxed::Box,
    format,
    string::String,
    vec,
    vec::Vec,
};
use fos_effects::{Carrier, Part};
use fos_harness::{EffectResult, Start, Versions};
use fos_net::{Mac, Net};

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
    getrandom::fill(&mut b).expect("the processor has no random number generator");
    u64::from_le_bytes(b)
}

pub struct Network {
    card: Card,
    net: Net,
    carrier: Carrier,
}

impl Network {
    pub fn start() -> Option<Self> {
        if getrandom::fill(&mut [0; 8]).is_err() {
            log!("network: this processor can't make random numbers, so it's off");
            return None;
        }
        let Some(card) = Card::find() else {
            log!("network: no card found");
            return None;
        };
        let m = card.mac;
        log!("network: card {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", m[0], m[1], m[2], m[3], m[4], m[5]);
        Some(Network { net: Net::new(m, Box::new(random), &[]), card, carrier: Carrier::new(SERVICES) })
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
        self.carrier.start(&mut self.net, now, s)
    }

    /// Forget requests the harness no longer waits for.
    pub fn keep(&mut self, now: u64, wanted: impl Fn(u64) -> bool) {
        self.carrier.keep(&mut self.net, now, wanted);
    }

    pub fn finished(&mut self, now: u64) -> Vec<(u64, EffectResult)> {
        self.carrier.finished(&mut self.net, now)
    }

    /// Get part of a map. What came of it is in `parts` later.
    pub fn part(&mut self, now: u64, part: Part) {
        self.carrier.part(&mut self.net, now, part);
    }
    /// Get a picture from elsewhere. What came of it is in `pictures` later.
    pub fn picture(&mut self, now: u64, from: &str) {
        self.carrier.picture(&mut self.net, now, from);
    }
    /// Hear which versions of the system there are, if that changed.
    pub fn versions(&mut self, now: u64) -> Option<Option<Versions>> {
        self.carrier.ask_versions(&mut self.net, now);
        self.carrier.versions()
    }
    pub fn pictures(&mut self) -> Vec<(String, Option<Vec<u8>>)> {
        self.carrier.pictures()
    }
    pub fn parts(&mut self) -> Vec<(Part, Option<Vec<u8>>)> {
        self.carrier.parts()
    }
}
