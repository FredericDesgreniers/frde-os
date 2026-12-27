//! From a network card to TCP connections: ARP, DHCP, DNS and routing. No I/O
//! happens here. Frames go in and out as bytes, and time is an argument.
use crate::{
    tcp::{Out, Tcp},
    wire::*,
};
use alloc::{
    boxed::Box,
    collections::{BTreeMap, VecDeque},
    string::String,
    vec,
    vec::Vec,
};

/// Frames waiting for the card. More than this and the oldest are dropped.
const MAX_QUEUE: usize = 256;
const ARP_LIFE: u64 = 300_000;
const ARP_RETRY: u64 = 1000;
const ARP_TRIES: u32 = 4;
const DNS_RETRY: u64 = 1200;
const DNS_TRIES: u32 = 8;
/// How long a finished connection stays to answer stragglers.
const LINGER: u64 = 10_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lease {
    pub address: Ip,
    mask: Ip,
    gateway: Option<Ip>,
    dns: Vec<Ip>,
    server: Ip,
    renew: u64,
    rebind: u64,
    end: u64,
}

enum Dhcp {
    Off,
    /// Looking for a server.
    Discover { id: u32, tries: u32, next: u64 },
    /// Asked a server for the address it offered.
    Request { id: u32, tries: u32, next: u64, address: Ip, server: Ip },
    Bound { id: u32, next: u64 },
}

enum Neighbour {
    Known { mac: Mac, until: u64 },
    Asking { tries: u32, next: u64, waiting: Vec<Vec<u8>> },
}

struct Lookup {
    id: u16,
    port: u16,
    tries: u32,
    next: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved {
    Waiting,
    Found(Vec<Ip>),
    /// The name doesn't exist, or has no IPv4 address.
    Missing,
    NoAnswer,
}

struct Connection {
    peer: (Ip, u16),
    tcp: Tcp,
    /// Nobody is using it any more; forget it at this time.
    until: Option<u64>,
}

pub struct Stack {
    mac: Mac,
    random: Box<dyn FnMut() -> u64>,
    out: VecDeque<Vec<u8>>,
    up: bool,
    dhcp: Dhcp,
    lease: Option<Lease>,
    neighbours: BTreeMap<Ip, Neighbour>,
    lookups: BTreeMap<String, Lookup>,
    names: BTreeMap<String, (Resolved, u64)>,
    /// The name server that answered last, to ask first next time.
    good_server: usize,
    connections: BTreeMap<u16, Connection>,
}

impl Stack {
    pub fn new(mac: Mac, random: Box<dyn FnMut() -> u64>) -> Self {
        Stack {
            mac,
            random,
            out: VecDeque::new(),
            up: false,
            dhcp: Dhcp::Off,
            lease: None,
            neighbours: BTreeMap::new(),
            lookups: BTreeMap::new(),
            names: BTreeMap::new(),
            good_server: 0,
            connections: BTreeMap::new(),
        }
    }

    pub fn address(&self) -> Option<Ip> {
        self.lease.as_ref().map(|l| l.address)
    }

    /// The cable was plugged in or pulled out.
    pub fn link(&mut self, now: u64, up: bool) {
        if up != self.up {
            self.up = up;
            self.lose_address(now);
            if !up {
                self.dhcp = Dhcp::Off;
                self.out.clear();
            }
        }
    }

    fn lose_address(&mut self, now: u64) {
        self.lease = None;
        self.neighbours.clear();
        self.names.clear();
        self.lookups.clear();
        for c in self.connections.values_mut() {
            c.tcp.error.get_or_insert(crate::tcp::Error::Reset);
        }
        self.dhcp = Dhcp::Discover { id: (self.random)() as u32, tries: 0, next: now };
    }

    pub fn transmit(&mut self) -> Option<Vec<u8>> {
        self.out.pop_front()
    }

    fn frame(&mut self, to: Mac, kind: u16, body: &[u8]) {
        if self.up {
            if self.out.len() >= MAX_QUEUE {
                self.out.pop_front();
            }
            self.out.push_back(ethernet(to, self.mac, kind, body));
        }
    }

    // ---- Receiving ----

    pub fn receive(&mut self, now: u64, frame: &[u8]) {
        let _ = self.accept(now, frame);
    }

    fn accept(&mut self, now: u64, f: &[u8]) -> Option<()> {
        let to = mac_at(f, 0)?;
        if !self.up || (to != self.mac && to != BROADCAST_MAC) {
            return None;
        }
        let body = f.get(14..)?;
        match u16_at(f, 12)? {
            ARP => self.on_arp(now, body),
            IPV4 => {
                let ip = IpPacket::parse(body)?;
                let mine = self.address().is_some_and(|a| a == ip.dst);
                match ip.proto {
                    UDP => {
                        let udp = Udp::parse(&ip)?;
                        match (udp.src, udp.dst) {
                            // Before we have an address, answers may come to any address.
                            (67, 68) => self.on_dhcp(now, udp.body),
                            (53, _) if mine => self.on_dns(now, ip.src, &udp),
                            _ => None,
                        }
                    }
                    TCP if mine => self.on_tcp(now, &ip),
                    ICMP if mine => self.on_ping(now, &ip),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn on_arp(&mut self, now: u64, p: &[u8]) -> Option<()> {
        let ours = self.address()?;
        if p.get(..6)? != [0, 1, 8, 0, 6, 4] {
            return None;
        }
        let (op, mac, ip, target) = (u16_at(p, 6)?, mac_at(p, 8)?, ip_at(p, 14)?, ip_at(p, 24)?);
        if target != ours || mac[0] & 1 != 0 {
            return None;
        }
        // Learn only from hosts we asked about, or already talk to.
        if let Some(n) = self.neighbours.get_mut(&ip) {
            let old = core::mem::replace(n, Neighbour::Known { mac, until: now + ARP_LIFE });
            if let Neighbour::Asking { waiting, .. } = old {
                for packet in waiting {
                    self.frame(mac, IPV4, &packet);
                }
            }
        }
        if op == 1 {
            self.frame(mac, ARP, &arp(2, (self.mac, ours), (mac, ip)));
        }
        Some(())
    }

    fn on_ping(&mut self, now: u64, ip: &IpPacket) -> Option<()> {
        if ip.body.len() < 8 || ip.body[0] != 8 || checksum(ip.body) != 0 {
            return None;
        }
        let mut reply = ip.body.to_vec();
        reply[0] = 0;
        reply[2..4].fill(0);
        let c = checksum(&reply);
        reply[2..4].copy_from_slice(&c.to_be_bytes());
        self.send_ip(now, ip.src, ICMP, &reply);
        Some(())
    }

    fn on_tcp(&mut self, now: u64, ip: &IpPacket) -> Option<()> {
        let s = Segment::parse(ip)?;
        match self.connections.get_mut(&s.dst) {
            Some(c) if c.peer == (ip.src, s.src) => c.tcp.on_segment(now, &s),
            // Nothing here: say so, unless that would answer a reset with a reset.
            _ if s.flags & RST == 0 => {
                let (seq, ack, flags) = match s.flags & ACK {
                    0 => (0, s.seq.wrapping_add(s.len()), RST | ACK),
                    _ => (s.ack, 0, RST),
                };
                let out = Out { seq, ack, flags, window: 0, mss: None, body: vec![] };
                self.send_tcp(now, s.dst, (ip.src, s.src), out);
            }
            _ => {}
        }
        Some(())
    }

    // ---- Sending ----

    fn send_tcp(&mut self, now: u64, port: u16, peer: (Ip, u16), o: Out) {
        let Some(from) = self.address() else { return };
        let s = Segment {
            src: port,
            dst: peer.1,
            seq: o.seq,
            ack: o.ack,
            flags: o.flags,
            window: o.window,
            mss: o.mss,
            body: &o.body,
        };
        self.send_ip(now, peer.0, TCP, &s.build(from, peer.0));
    }

    fn send_udp(&mut self, now: u64, port: u16, to: (Ip, u16), body: &[u8]) {
        let Some(from) = self.address() else { return };
        self.send_ip(now, to.0, UDP, &Udp { src: port, dst: to.1, body }.build(from, to.0));
    }

    fn send_ip(&mut self, now: u64, dst: Ip, proto: u8, body: &[u8]) {
        let Some(l) = &self.lease else { return };
        let packet = IpPacket { src: l.address, dst, proto, body }.build();
        let near = (0..4).all(|i| (dst[i] ^ l.address[i]) & l.mask[i] == 0);
        let Some(hop) = (if near { Some(dst) } else { l.gateway }) else { return };
        match self.neighbours.get_mut(&hop) {
            Some(Neighbour::Known { mac, until }) if *until > now => {
                let mac = *mac;
                self.frame(mac, IPV4, &packet);
            }
            Some(Neighbour::Asking { waiting, .. }) => {
                if waiting.len() < 16 {
                    waiting.push(packet);
                }
            }
            _ => {
                if self.neighbours.len() >= 256 {
                    self.neighbours.clear();
                }
                self.neighbours.insert(hop, Neighbour::Asking { tries: 0, next: now, waiting: vec![packet] });
                self.ask_neighbours(now);
            }
        }
    }

    fn ask_neighbours(&mut self, now: u64) {
        let Some(ours) = self.address() else { return };
        let mut ask = vec![];
        self.neighbours.retain(|ip, n| match n {
            Neighbour::Known { until, .. } => *until > now,
            Neighbour::Asking { tries, next, .. } => {
                if now >= *next {
                    if *tries >= ARP_TRIES {
                        return false;
                    }
                    *tries += 1;
                    *next = now + ARP_RETRY;
                    ask.push(*ip);
                }
                true
            }
        });
        for ip in ask {
            self.frame(BROADCAST_MAC, ARP, &arp(1, (self.mac, ours), ([0; 6], ip)));
        }
    }

    /// Do whatever is due. Call after receiving and at least every few milliseconds.
    pub fn poll(&mut self, now: u64) {
        if !self.up {
            return;
        }
        self.poll_dhcp(now);
        self.ask_neighbours(now);
        self.poll_dns(now);
        for port in self.connections.keys().copied().collect::<Vec<_>>() {
            while self.out.len() < MAX_QUEUE / 2 {
                let Some(c) = self.connections.get_mut(&port) else { break };
                let Some(o) = c.tcp.output(now) else { break };
                let peer = c.peer;
                self.send_tcp(now, port, peer, o);
            }
        }
        self.connections.retain(|_, c| c.until.is_none_or(|t| now < t && c.tcp.error.is_none()));
    }

    // ---- DHCP ----

    fn poll_dhcp(&mut self, now: u64) {
        if self.lease.as_ref().is_some_and(|l| now >= l.end) {
            self.lose_address(now);
        }
        let lease = self.lease.clone();
        let wait = |tries: u32| 1000u64 << tries.min(4);
        match &mut self.dhcp {
            Dhcp::Discover { id, tries, next } if now >= *next => {
                *next = now + wait(*tries);
                *tries += 1;
                let m = dhcp_message(*id, self.mac, ANY, 1, &[]);
                self.broadcast_dhcp(&m);
            }
            Dhcp::Request { id, tries, next, address, server } if now >= *next => {
                if *tries >= 4 {
                    self.dhcp = Dhcp::Discover { id: (self.random)() as u32, tries: 0, next: now };
                    return;
                }
                *next = now + wait(*tries);
                *tries += 1;
                let m = dhcp_message(*id, self.mac, ANY, 3, &[(50, *address), (54, *server)]);
                self.broadcast_dhcp(&m);
            }
            Dhcp::Bound { id, next } => {
                let Some(l) = lease else { return };
                if now >= l.renew && now >= *next {
                    *next = now + ((l.end - now) / 4).clamp(1000, 60_000);
                    let m = dhcp_message(*id, self.mac, l.address, 3, &[]);
                    if now < l.rebind {
                        self.send_udp(now, 68, (l.server, 67), &m);
                    } else {
                        self.broadcast_dhcp(&m);
                    }
                }
            }
            _ => {}
        }
    }

    fn broadcast_dhcp(&mut self, m: &[u8]) {
        let from = self.address().unwrap_or(ANY);
        let udp = Udp { src: 68, dst: 67, body: m }.build(from, BROADCAST);
        let ip = IpPacket { src: from, dst: BROADCAST, proto: UDP, body: &udp }.build();
        self.frame(BROADCAST_MAC, IPV4, &ip);
    }

    fn on_dhcp(&mut self, now: u64, m: &[u8]) -> Option<()> {
        if m.first() != Some(&2) || mac_at(m, 28)? != self.mac || m.get(236..240)? != [99, 130, 83, 99] {
            return None;
        }
        let id = u32_at(m, 4)?;
        let address = ip_at(m, 16)?;
        let (mut kind, mut mask, mut gateway, mut dns) = (0, [255, 255, 255, 0], None, vec![]);
        let (mut server, mut life, mut renew, mut rebind) = (None, None, None, None);
        let mut o = &m[240..];
        while let Some(&tag) = o.first() {
            if tag == 0 {
                o = &o[1..];
                continue;
            }
            if tag == 255 {
                break;
            }
            let len = *o.get(1)? as usize;
            let v = o.get(2..2 + len)?;
            match tag {
                53 => kind = *v.first()?,
                1 => mask = ip_at(v, 0)?,
                3 => gateway = ip_at(v, 0),
                6 => dns = v.as_chunks().0.iter().take(3).copied().collect(),
                54 => server = ip_at(v, 0),
                51 => life = u32_at(v, 0),
                58 => renew = u32_at(v, 0),
                59 => rebind = u32_at(v, 0),
                _ => {}
            }
            o = &o[2 + len..];
        }
        let usable = address[0] != 0 && address[0] != 127 && address[0] < 224;
        match (&self.dhcp, kind) {
            (Dhcp::Discover { id: ours, .. }, 2) if *ours == id && usable => {
                self.dhcp = Dhcp::Request { id, tries: 0, next: now, address, server: server? };
            }
            (Dhcp::Request { id: ours, .. } | Dhcp::Bound { id: ours, .. }, 5) if *ours == id && usable => {
                // Times come from the network, so keep them sane and in order.
                let life = life.unwrap_or(3600).max(20) as u64 * 1000;
                let renew = renew.map_or(life / 2, |t| t as u64 * 1000).clamp(5000, life / 2);
                let rebind = rebind.map_or(life / 8 * 7, |t| t as u64 * 1000).clamp(renew, life / 8 * 7);
                if self.address().is_some_and(|a| a != address) {
                    self.lose_address(now);
                }
                self.lease = Some(Lease {
                    address,
                    mask,
                    gateway,
                    dns,
                    server: server?,
                    renew: now + renew,
                    rebind: now + rebind,
                    end: now + life,
                });
                self.dhcp = Dhcp::Bound { id, next: 0 };
            }
            (Dhcp::Request { id: ours, .. } | Dhcp::Bound { id: ours, .. }, 6) if *ours == id => {
                self.lose_address(now);
            }
            _ => {}
        }
        Some(())
    }

    // ---- DNS ----

    /// Look a name up. Call again until it stops saying `Waiting`.
    pub fn resolve(&mut self, now: u64, name: &str) -> Resolved {
        let name = name.trim_end_matches('.').to_ascii_lowercase();
        if let Some((r, until)) = self.names.get(&name) {
            if *until > now {
                return r.clone();
            }
            self.names.remove(&name);
        }
        if self.lease.as_ref().is_none_or(|l| l.dns.is_empty()) {
            return Resolved::NoAnswer;
        }
        if !self.lookups.contains_key(&name) {
            if question(0, &name).is_none() {
                return Resolved::Missing;
            }
            let r = (self.random)();
            self.lookups.insert(name, Lookup { id: r as u16, port: 49152 + (r >> 16) as u16 % 16000, tries: 0, next: now });
        }
        Resolved::Waiting
    }

    fn remember(&mut self, now: u64, name: String, r: Resolved, secs: u32) {
        if self.names.len() >= 128 {
            self.names.clear();
        }
        self.names.insert(name, (r, now + secs.clamp(5, 3600) as u64 * 1000));
    }

    fn poll_dns(&mut self, now: u64) {
        let Some(servers) = self.lease.as_ref().map(|l| l.dns.clone()) else { return };
        let mut send = vec![];
        let mut failed = vec![];
        for (name, l) in &mut self.lookups {
            if now >= l.next {
                if l.tries >= DNS_TRIES {
                    failed.push(name.clone());
                    continue;
                }
                send.push((l.port, servers[(self.good_server + l.tries as usize) % servers.len()], question(l.id, name)));
                l.tries += 1;
                l.next = now + DNS_RETRY;
            }
        }
        for (port, server, q) in send {
            self.send_udp(now, port, (server, 53), &q.unwrap_or_default());
        }
        for name in failed {
            self.lookups.remove(&name);
            self.remember(now, name, Resolved::NoAnswer, 5);
        }
    }

    fn on_dns(&mut self, now: u64, from: Ip, udp: &Udp) -> Option<()> {
        let server = self.lease.as_ref()?.dns.iter().position(|s| *s == from)?;
        let m = udp.body;
        let id = u16_at(m, 0)?;
        let name = self.lookups.iter().find(|(_, l)| l.port == udp.dst && l.id == id).map(|(n, _)| n.clone())?;
        let flags = u16_at(m, 2)?;
        let (asked, mut at) = read_name(m, 12)?;
        if flags & 0x8000 == 0 || u16_at(m, 4)? != 1 || asked != name || u16_at(m, at)? != 1 {
            return None;
        }
        at += 4;
        let (mut found, mut life) = (vec![], 3600);
        match flags & 15 {
            0 => {
                for _ in 0..u16_at(m, 6)? {
                    let (_, next) = read_name(m, at)?;
                    let (kind, class) = (u16_at(m, next)?, u16_at(m, next + 2)?);
                    let (secs, len) = (u32_at(m, next + 4)?, u16_at(m, next + 8)? as usize);
                    let data = m.get(next + 10..next + 10 + len)?;
                    // Aliases come first, then the addresses of what they lead to.
                    if (kind, class, len) == (1, 1, 4) && found.len() < 8 {
                        found.push(ip_at(data, 0)?);
                    }
                    life = life.min(secs);
                    at = next + 10 + len;
                }
            }
            3 => life = 30,
            // The server is having trouble. The next try may go to another one.
            _ => return None,
        }
        self.good_server = server;
        self.lookups.remove(&name);
        let r = if found.is_empty() { Resolved::Missing } else { Resolved::Found(found) };
        self.remember(now, name, r, life);
        Some(())
    }

    // ---- TCP connections ----

    /// Start connecting. The returned number stands for the connection.
    pub fn connect(&mut self, now: u64, to: (Ip, u16)) -> u16 {
        let mut port;
        loop {
            port = 49152 + (self.random)() as u16 % 16384;
            if !self.connections.contains_key(&port) {
                break;
            }
        }
        let start = (self.random)() as u32;
        self.connections.insert(port, Connection { peer: to, tcp: Tcp::connect(now, start), until: None });
        port
    }

    pub fn tcp(&mut self, port: u16) -> Option<&mut Tcp> {
        self.connections.get_mut(&port).filter(|c| c.until.is_none()).map(|c| &mut c.tcp)
    }

    /// Finish politely in the background, or cut it off.
    pub fn release(&mut self, now: u64, port: u16, abort: bool) {
        let Some(c) = self.connections.get_mut(&port) else { return };
        c.tcp.close();
        c.until = Some(now + LINGER);
        if abort {
            let c = self.connections.remove(&port);
            if let Some(c) = c.filter(|c| c.tcp.connected() && !c.tcp.finished()) {
                self.send_tcp(now, port, c.peer, c.tcp.reset_segment());
            }
        }
    }
}

fn dhcp_message(id: u32, mac: Mac, current: Ip, kind: u8, extra: &[(u8, Ip)]) -> Vec<u8> {
    let mut m = vec![1, 1, 6, 0];
    m.extend(id.to_be_bytes());
    // Ask for broadcast answers while we have no address to send them to.
    m.extend([0, 0, if current == ANY { 0x80 } else { 0 }, 0]);
    m.extend(current);
    m.extend([0; 12]);
    m.extend(mac);
    m.resize(236, 0);
    m.extend([99, 130, 83, 99, 53, 1, kind]);
    for (tag, ip) in extra {
        m.extend([*tag, 4]);
        m.extend(ip);
    }
    m.extend([55, 6, 1, 3, 6, 51, 58, 59, 255]);
    m.resize(m.len().max(300), 0);
    m
}

/// A DNS question for a name's IPv4 addresses, if the name can be written as one.
fn question(id: u16, name: &str) -> Option<Vec<u8>> {
    let mut m = Vec::from(id.to_be_bytes());
    m.extend([1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in name.split('.') {
        if label.is_empty() || label.len() > 63 {
            return None;
        }
        m.push(label.len() as u8);
        m.extend(label.bytes());
    }
    m.extend([0, 0, 1, 0, 1]);
    (m.len() <= 12 + 255 + 4).then_some(m)
}

/// Read a name, following compression pointers. Returns where it ended.
fn read_name(m: &[u8], mut at: usize) -> Option<(String, usize)> {
    let (mut name, mut end) = (String::new(), None);
    // Each step uses up a label or a pointer, so loops run out of steps.
    for _ in 0..128 {
        let len = *m.get(at)? as usize;
        match len {
            0 => return Some((name, end.unwrap_or(at + 1))),
            1..=63 => {
                if !name.is_empty() {
                    name.push('.');
                }
                name.extend(m.get(at + 1..at + 1 + len)?.iter().map(|b| b.to_ascii_lowercase() as char));
                at += 1 + len;
            }
            192.. => {
                end.get_or_insert(at + 2);
                at = (len & 63) << 8 | *m.get(at + 1)? as usize;
            }
            _ => return None,
        }
    }
    None
}
