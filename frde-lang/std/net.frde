use crate::fmt;
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ipv4Addr { b: [u8; 4] }
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ipv6Addr { b: [u8; 16] }
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IpAddr { V4(Ipv4Addr), V6(Ipv6Addr) }
impl Ipv4Addr {
    pub const UNSPECIFIED: Ipv4Addr = Ipv4Addr { b: [0; 4] };
    pub const BROADCAST: Ipv4Addr = Ipv4Addr { b: [255; 4] };
    pub const LOCALHOST: Ipv4Addr = Ipv4Addr { b: [127, 0, 0, 1] };
    pub const fn new(a: u8, b: u8, c: u8, d: u8) -> Self { Ipv4Addr { b: [a, b, c, d] } }
    pub const fn octets(&self) -> [u8; 4] { self.b }
    pub const fn from_octets(b: [u8; 4]) -> Self { Ipv4Addr { b } }
    pub const fn to_bits(self) -> u32 { u32::from_be_bytes(self.b) }
    pub const fn from_bits(n: u32) -> Self { Ipv4Addr { b: n.to_be_bytes() } }
    pub const fn is_unspecified(&self) -> bool { self.to_bits() == 0 }
    pub const fn is_loopback(&self) -> bool { self.b[0] == 127 }
    pub const fn is_multicast(&self) -> bool { self.b[0] >= 224 && self.b[0] < 240 }
    pub const fn is_broadcast(&self) -> bool { self.to_bits() == u32::MAX }
    pub const fn is_private(&self) -> bool { match self.b { [10, ..] => true, [172, b, ..] => b >= 16 && b < 32, [192, 168, ..] => true, _ => false } }
    pub const fn is_link_local(&self) -> bool { self.b[0] == 169 && self.b[1] == 254 }
}
impl Ipv6Addr { pub const fn from_octets(b: [u8; 16]) -> Self { Ipv6Addr { b } } pub const fn octets(&self) -> [u8; 16] { self.b } pub const fn is_loopback(&self) -> bool { u128::from_be_bytes(self.b) == 1 } }
impl IpAddr { pub fn is_ipv4(&self) -> bool { matches!(self, IpAddr::V4(_)) } pub const fn is_loopback(&self) -> bool { match self { IpAddr::V4(a) => a.is_loopback(), IpAddr::V6(a) => a.is_loopback() } } }
impl From<[u8; 4]> for Ipv4Addr { fn from(b: [u8; 4]) -> Self { Ipv4Addr { b } } }
impl From<Ipv4Addr> for IpAddr { fn from(a: Ipv4Addr) -> Self { IpAddr::V4(a) } }
impl From<u32> for Ipv4Addr { fn from(n: u32) -> Self { Ipv4Addr::from_bits(n) } }
impl From<Ipv4Addr> for u32 { fn from(a: Ipv4Addr) -> u32 { a.to_bits() } }
impl fmt::Display for Ipv4Addr { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.pad(&format!("{}.{}.{}.{}", self.b[0], self.b[1], self.b[2], self.b[3])) } }
impl fmt::Debug for Ipv4Addr { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { fmt::Display::fmt(self, f) } }
/// Without zeros cut out, which nothing here needs.
impl fmt::Display for Ipv6Addr { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { for i in 0..8 { if i > 0 { f.write_str(":")?; } write!(f, "{:x}", u16::from_be_bytes([self.b[i * 2], self.b[i * 2 + 1]]))?; } Ok(()) } }
impl fmt::Debug for Ipv6Addr { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { fmt::Display::fmt(self, f) } }
impl fmt::Display for IpAddr { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { match self { IpAddr::V4(a) => a.fmt(f), IpAddr::V6(a) => a.fmt(f) } } }
impl fmt::Debug for IpAddr { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { fmt::Display::fmt(self, f) } }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AddrParseError;
impl crate::str::FromStr for Ipv4Addr {
    type Err = AddrParseError;
    fn from_str(s: &str) -> Result<Self, AddrParseError> {
        let (mut b, mut n) = ([0; 4], 0);
        for p in s.split('.') { if n == 4 || p.is_empty() || p.len() > 3 || (p.len() > 1 && p.starts_with('0')) || !p.bytes().all(|c| c.is_ascii_digit()) { return Err(AddrParseError) } b[n] = p.parse().map_err(|_| AddrParseError)?; n += 1; }
        if n == 4 { Ok(Ipv4Addr { b }) } else { Err(AddrParseError) }
    }
}
impl crate::str::FromStr for Ipv6Addr {
    type Err = AddrParseError;
    fn from_str(s: &str) -> Result<Self, AddrParseError> {
        // Groups before and after the one `::`, if there is one.
        let (head, tail) = match s.split_once("::") { Some((h, t)) => (h, Some(t)), None => (s, None) };
        let read = |s: &str, out: &mut Vec<u8>| -> Option<()> {
            if s.is_empty() { return Some(()) }
            let mut parts = s.split(':').peekable();
            while let Some(p) = parts.next() {
                if parts.peek().is_none() && p.contains('.') { out.extend_from_slice(&p.parse::<Ipv4Addr>().ok()?.octets()); return Some(()) }
                if p.is_empty() || p.len() > 4 || !p.bytes().all(|c| c.is_ascii_hexdigit()) { return None }
                out.extend_from_slice(&u16::from_str_radix(p, 16).ok()?.to_be_bytes());
            }
            Some(())
        };
        let (mut a, mut z) = (Vec::new(), Vec::new());
        // Digits with dots can only be at the very end.
        if tail.is_some() && head.contains('.') { return Err(AddrParseError) }
        if read(head, &mut a).is_none() || tail.is_some_and(|t| read(t, &mut z).is_none()) { return Err(AddrParseError) }
        let n = a.len() + z.len();
        if tail.is_none() && n != 16 || tail.is_some() && n > 14 { return Err(AddrParseError) }
        let mut b = [0; 16];
        b[..a.len()].copy_from_slice(&a);
        b[16 - z.len()..].copy_from_slice(&z);
        Ok(Ipv6Addr { b })
    }
}
impl crate::str::FromStr for IpAddr { type Err = AddrParseError; fn from_str(s: &str) -> Result<Self, AddrParseError> { if s.contains(':') { s.parse().map(IpAddr::V6) } else { s.parse().map(IpAddr::V4) } } }
