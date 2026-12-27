//! Packet formats. Everything read here comes from strangers, so every access
//! is checked and anything malformed is simply not a packet.
use alloc::vec::Vec;

pub type Mac = [u8; 6];
pub type Ip = [u8; 4];
pub const BROADCAST_MAC: Mac = [255; 6];
pub const BROADCAST: Ip = [255; 4];
pub const ANY: Ip = [0; 4];
pub const ARP: u16 = 0x0806;
pub const IPV4: u16 = 0x0800;
pub const ICMP: u8 = 1;
pub const TCP: u8 = 6;
pub const UDP: u8 = 17;

pub fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
pub fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
pub fn ip_at(b: &[u8], i: usize) -> Option<Ip> {
    b.get(i..i + 4)?.try_into().ok()
}
pub fn mac_at(b: &[u8], i: usize) -> Option<Mac> {
    b.get(i..i + 6)?.try_into().ok()
}

fn sum(bytes: &[u8], mut acc: u32) -> u32 {
    for pair in bytes.chunks(2) {
        acc += (pair[0] as u32) << 8 | pair.get(1).copied().unwrap_or(0) as u32;
    }
    acc
}
fn fold(mut acc: u32) -> u16 {
    while acc > 0xffff {
        acc = (acc & 0xffff) + (acc >> 16);
    }
    !(acc as u16)
}
/// The internet checksum. Over data that includes a correct one, it is zero.
pub fn checksum(bytes: &[u8]) -> u16 {
    fold(sum(bytes, 0))
}
/// Checksum for TCP and UDP, which also covers the addresses.
fn checksum_with(src: Ip, dst: Ip, proto: u8, body: &[u8]) -> u16 {
    let pseudo = sum(&src, 0) + sum(&dst, 0) + proto as u32 + body.len() as u32;
    fold(sum(body, pseudo))
}

pub fn ethernet(to: Mac, from: Mac, kind: u16, body: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(14 + body.len().max(46));
    f.extend(to);
    f.extend(from);
    f.extend(kind.to_be_bytes());
    f.extend(body);
    f.resize(f.len().max(60), 0);
    f
}

pub fn arp(op: u16, from: (Mac, Ip), to: (Mac, Ip)) -> Vec<u8> {
    let mut p = Vec::with_capacity(28);
    p.extend([0, 1, 8, 0, 6, 4]);
    p.extend(op.to_be_bytes());
    p.extend(from.0);
    p.extend(from.1);
    p.extend(to.0);
    p.extend(to.1);
    p
}

pub struct IpPacket<'a> {
    pub src: Ip,
    pub dst: Ip,
    pub proto: u8,
    pub body: &'a [u8],
}
impl<'a> IpPacket<'a> {
    pub fn parse(b: &'a [u8]) -> Option<Self> {
        let first = *b.first()?;
        let header = (first & 15) as usize * 4;
        let total = u16_at(b, 2)? as usize;
        if first >> 4 != 4 || header < 20 || total < header || checksum(b.get(..header)?) != 0 {
            return None;
        }
        // We ask for no fragmentation, so fragments are not reassembled.
        if u16_at(b, 6)? & 0x3fff != 0 {
            return None;
        }
        Some(IpPacket { src: ip_at(b, 12)?, dst: ip_at(b, 16)?, proto: b[9], body: b.get(header..total)? })
    }
    pub fn build(&self) -> Vec<u8> {
        let mut p = Vec::with_capacity(20 + self.body.len());
        p.extend([0x45, 0]);
        p.extend((20 + self.body.len() as u16).to_be_bytes());
        p.extend([0, 0, 0x40, 0, 64, self.proto, 0, 0]);
        p.extend(self.src);
        p.extend(self.dst);
        let c = checksum(&p);
        p[10..12].copy_from_slice(&c.to_be_bytes());
        p.extend(self.body);
        p
    }
}

pub struct Udp<'a> {
    pub src: u16,
    pub dst: u16,
    pub body: &'a [u8],
}
impl<'a> Udp<'a> {
    pub fn parse(ip: &IpPacket<'a>) -> Option<Self> {
        let b = ip.body;
        let len = u16_at(b, 4)? as usize;
        let b = b.get(..len)?;
        // A checksum of zero means the sender didn't compute one.
        if u16_at(b, 6)? != 0 && checksum_with(ip.src, ip.dst, UDP, b) != 0 {
            return None;
        }
        Some(Udp { src: u16_at(b, 0)?, dst: u16_at(b, 2)?, body: b.get(8..)? })
    }
    pub fn build(&self, src: Ip, dst: Ip) -> Vec<u8> {
        let mut p = Vec::with_capacity(8 + self.body.len());
        p.extend(self.src.to_be_bytes());
        p.extend(self.dst.to_be_bytes());
        p.extend((8 + self.body.len() as u16).to_be_bytes());
        p.extend([0, 0]);
        p.extend(self.body);
        let c = checksum_with(src, dst, UDP, &p);
        p[6..8].copy_from_slice(&if c == 0 { 0xffff } else { c }.to_be_bytes());
        p
    }
}

pub const FIN: u8 = 1;
pub const SYN: u8 = 2;
pub const RST: u8 = 4;
pub const PSH: u8 = 8;
pub const ACK: u8 = 16;

#[derive(Clone, Debug)]
pub struct Segment<'a> {
    pub src: u16,
    pub dst: u16,
    pub seq: u32,
    pub ack: u32,
    pub flags: u8,
    pub window: u16,
    /// Largest segment the sender accepts. Only sent with SYN.
    pub mss: Option<u16>,
    pub body: &'a [u8],
}
impl<'a> Segment<'a> {
    pub fn parse(ip: &IpPacket<'a>) -> Option<Self> {
        let b = ip.body;
        let header = (*b.get(12)? >> 4) as usize * 4;
        if header < 20 || checksum_with(ip.src, ip.dst, TCP, b) != 0 {
            return None;
        }
        let mut options = b.get(20..header)?;
        let mut mss = None;
        while let Some(&kind) = options.first() {
            options = match kind {
                0 => break,
                1 => &options[1..],
                _ => {
                    let len = *options.get(1)? as usize;
                    if len < 2 {
                        return None;
                    }
                    if kind == 2 && len == 4 {
                        mss = u16_at(options, 2);
                    }
                    options.get(len..)?
                }
            };
        }
        Some(Segment {
            src: u16_at(b, 0)?,
            dst: u16_at(b, 2)?,
            seq: u32_at(b, 4)?,
            ack: u32_at(b, 8)?,
            flags: b[13],
            window: u16_at(b, 14)?,
            mss,
            body: &b[header..],
        })
    }
    pub fn build(&self, src: Ip, dst: Ip) -> Vec<u8> {
        let mut p = Vec::with_capacity(24 + self.body.len());
        p.extend(self.src.to_be_bytes());
        p.extend(self.dst.to_be_bytes());
        p.extend(self.seq.to_be_bytes());
        p.extend(self.ack.to_be_bytes());
        p.extend([if self.mss.is_some() { 0x60 } else { 0x50 }, self.flags]);
        p.extend(self.window.to_be_bytes());
        p.extend([0; 4]);
        if let Some(m) = self.mss {
            p.extend([2, 4]);
            p.extend(m.to_be_bytes());
        }
        p.extend(self.body);
        let c = checksum_with(src, dst, TCP, &p);
        p[16..18].copy_from_slice(&c.to_be_bytes());
        p
    }
    /// Sequence numbers this segment uses up.
    pub fn len(&self) -> u32 {
        self.body.len() as u32 + (self.flags & SYN != 0) as u32 + (self.flags & FIN != 0) as u32
    }
}
