//! A small internet on the other end of a bad cable. Its TCP comes from smoltcp
//! and its TLS from ring and AWS-LC, so our stack is tested against other people's code.
use crate::Rng;
use fos_json::json;
use fos_net::Net;
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
use rustls::{pki_types::PrivateKeyDer, server::Acceptor, NamedGroup, ServerConfig, ServerConnection};
use smoltcp::{
    iface::{Config, Interface, SocketHandle, SocketSet},
    phy::{Device, DeviceCapabilities, Medium, RxToken, TxToken},
    socket::{tcp, udp},
    time::Instant,
    wire::{EthernetAddress, IpCidr, IpEndpoint, Ipv4Address},
};
use std::{
    collections::{BTreeMap, VecDeque},
    io::{Read, Write},
    sync::{Arc, OnceLock},
};

pub const MAC: fos_net::Mac = [2, 0, 0, 0, 0, 1];
const START: u64 = 1_800_000_000_000;
const SOCKETS: usize = 12;
/// Sites that answer over TLS, and what is special about them.
const SITES: &[&str] = &["good.test", "old.test", "expired.test", "wrong.test", "untrusted.test", "quantum.test", "both.test", "tiles.openfreemap.org"];

struct Keys {
    authority: Vec<u8>,
    sites: BTreeMap<&'static str, Arc<ServerConfig>>,
}

/// Making certificates is slow, so do it once for all tests.
#[allow(deprecated)] // ring has no post-quantum algorithms, and tests don't need them.
fn keys() -> &'static Keys {
    static KEYS: OnceLock<Keys> = OnceLock::new();
    KEYS.get_or_init(|| {
        let authority = |name: &str| {
            let mut p = CertificateParams::new(vec![]).unwrap();
            p.distinguished_name.push(rcgen::DnType::CommonName, name);
            p.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
            let key = KeyPair::generate().unwrap();
            let cert = p.self_signed(&key).unwrap();
            (cert.der().to_vec(), Issuer::new(p, key))
        };
        let (der, trusted) = authority("trusted");
        let (_, stranger) = authority("stranger");
        let site = |name: &'static str| {
            let wrong = name == "wrong.test";
            let mut p = CertificateParams::new(vec![if wrong { "other.test" } else { name }.to_string()]).unwrap();
            p.not_before = rcgen::date_time_ymd(2020, 1, 1);
            p.not_after = rcgen::date_time_ymd(if name == "expired.test" { 2021 } else { 2090 }, 1, 1);
            let key = KeyPair::generate().unwrap();
            let cert = p.signed_by(&key, if name == "untrusted.test" { &stranger } else { &trusted }).unwrap();
            let versions: &[_] = if name == "old.test" { &[&rustls::version::TLS12] } else { rustls::ALL_VERSIONS };
            let mut provider = rustls::crypto::ring::default_provider();
            if ["quantum.test", "both.test"].contains(&name) {
                use rustls::crypto::aws_lc_rs::{default_provider, kx_group::*};
                provider = default_provider();
                // The first takes nothing else, and the second also takes X25519.
                provider.kx_groups = if name == "both.test" { vec![X25519, X25519MLKEM768] } else { vec![X25519MLKEM768] };
            }
            let config = ServerConfig::builder_with_provider(Arc::new(provider))
                .with_protocol_versions(versions)
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(vec![cert.der().clone()], PrivateKeyDer::Pkcs8(key.serialize_der().into()))
                .unwrap();
            (name, Arc::new(config))
        };
        Keys { authority: der, sites: SITES.iter().map(|n| site(n)).collect() }
    })
}

/// How often things go wrong, in percent of packets.
#[derive(Clone, Copy, Debug, Default)]
pub struct Trouble {
    pub lost: u64,
    pub repeated: u64,
    pub damaged: u64,
    /// Longest extra delay in milliseconds. Unequal delays reorder packets.
    pub delay: u64,
}

struct Wire {
    now: u64,
    /// Frames on their way, by arrival time and then by order sent.
    frames: BTreeMap<(u64, u64), Vec<u8>>,
    count: u64,
}
impl Wire {
    fn send(&mut self, rng: &mut Rng, t: &Trouble, frame: Vec<u8>) {
        if rng.below(100) < t.lost {
            return;
        }
        for _ in 0..1 + (rng.below(100) < t.repeated) as u32 {
            let mut f = frame.clone();
            if rng.below(100) < t.damaged {
                let i = rng.below(f.len() as u64) as usize;
                f[i] ^= 1 << rng.below(8);
            }
            self.count += 1;
            self.frames.insert((self.now + 1 + rng.below(t.delay + 1), self.count), f);
        }
    }
    fn arrive(&mut self) -> Option<Vec<u8>> {
        let first = self.frames.first_entry()?;
        (first.key().0 <= self.now).then(|| first.remove())
    }
}

#[derive(Default)]
struct Card {
    incoming: VecDeque<Vec<u8>>,
    outgoing: VecDeque<Vec<u8>>,
}
struct Rx(Vec<u8>);
struct Tx<'a>(&'a mut VecDeque<Vec<u8>>);
impl RxToken for Rx {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
        f(&self.0)
    }
}
impl TxToken for Tx<'_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut b = vec![0; len];
        let r = f(&mut b);
        self.0.push_back(b);
        r
    }
}
impl Device for Card {
    type RxToken<'a> = Rx;
    type TxToken<'a> = Tx<'a>;
    fn receive(&mut self, _: Instant) -> Option<(Rx, Tx<'_>)> {
        Some((Rx(self.incoming.pop_front()?), Tx(&mut self.outgoing)))
    }
    fn transmit(&mut self, _: Instant) -> Option<Tx<'_>> {
        Some(Tx(&mut self.outgoing))
    }
    fn capabilities(&self) -> DeviceCapabilities {
        let mut c = DeviceCapabilities::default();
        c.medium = Medium::Ethernet;
        c.max_transmission_unit = 1514;
        c
    }
}

struct Visitor {
    socket: SocketHandle,
    port: u16,
    tls: Option<ServerConnection>,
    /// The start of a TLS connection, until all of it is here.
    hello: Vec<u8>,
    /// The key exchange that the client named first.
    favourite: Option<NamedGroup>,
    request: Vec<u8>,
    answer: VecDeque<u8>,
    answered: bool,
}

pub struct Internet {
    rng: Rng,
    pub trouble: Trouble,
    /// The cable is plugged in.
    pub plugged: bool,
    /// DHCP servers can be told to stop answering.
    pub leases: bool,
    pub lease_secs: u32,
    now: u64,
    to_us: Wire,
    to_them: Wire,
    card: Card,
    iface: Interface,
    sockets: SocketSet<'static>,
    dhcp: SocketHandle,
    dns: SocketHandle,
    visitors: Vec<Visitor>,
    /// Bodies posted, and how many times each arrived.
    pub posted: BTreeMap<String, u32>,
    pub net: Net,
    /// Every frame sent to us, when recording.
    pub record: Option<Vec<Vec<u8>>>,
}

impl Internet {
    pub fn new(seed: u64, trouble: Trouble) -> Self {
        let mut card = Card::default();
        let mut config = Config::new(EthernetAddress([2, 0, 0, 0, 0, 2]).into());
        config.random_seed = seed;
        let mut iface = Interface::new(config, &mut card, Instant::from_millis(0));
        let gateway = Ipv4Address::new(10, 0, 0, 1);
        iface.update_ip_addrs(|a| a.push(IpCidr::new(gateway.into(), 24)).unwrap());
        // It answers for every address, so it can be the whole internet.
        iface.set_any_ip(true);
        iface.routes_mut().add_default_ipv4_route(gateway).unwrap();
        let mut sockets = SocketSet::new(vec![]);
        let mut udp = |port: u16| {
            let buffer = || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 16], vec![0; 16384]);
            let mut s = udp::Socket::new(buffer(), buffer());
            s.bind(port).unwrap();
            sockets.add(s)
        };
        let (dhcp, dns) = (udp(67), udp(53));
        let visitors = (0..2 * SOCKETS)
            .map(|i| {
                let buffer = || tcp::SocketBuffer::new(vec![0; 32768]);
                Visitor {
                    socket: sockets.add(tcp::Socket::new(buffer(), buffer())),
                    port: if i < SOCKETS { 80 } else { 443 },
                    tls: None,
                    hello: vec![],
                    favourite: None,
                    request: vec![],
                    answer: VecDeque::new(),
                    answered: false,
                }
            })
            .collect();
        let wire = || Wire { now: 0, frames: BTreeMap::new(), count: 0 };
        let mut random = Rng::new(seed ^ 0x9e7);
        Internet {
            rng: Rng::new(seed),
            trouble,
            plugged: true,
            leases: true,
            lease_secs: 3600,
            now: 0,
            to_us: wire(),
            to_them: wire(),
            card,
            iface,
            sockets,
            dhcp,
            dns,
            visitors,
            posted: BTreeMap::new(),
            net: Net::new(MAC, Box::new(move || random.next()), &[keys().authority.clone()]),
            record: None,
        }
    }

    pub fn now(&self) -> u64 {
        self.now
    }

    pub fn start(&mut self, id: u64, r: fos_net::Request) {
        self.net.start(self.now, id, r);
    }

    /// Put a frame straight into our stack.
    pub fn inject(&mut self, frame: &[u8]) {
        self.net.receive(self.now, frame);
    }

    /// Let `ms` milliseconds pass.
    pub fn step(&mut self, ms: u64) {
        self.now += ms;
        self.to_us.now = self.now;
        self.to_them.now = self.now;
        self.net.link(self.now, self.plugged);
        if !self.plugged {
            self.to_us.frames.clear();
            self.to_them.frames.clear();
        }
        while let Some(f) = self.to_us.arrive() {
            self.net.receive(self.now, &f);
        }
        self.net.poll(self.now, START + self.now);
        while let Some(f) = self.net.transmit() {
            assert!(f.len() <= 1514, "frame too large");
            if nobody_home(&f) {
                continue;
            }
            self.to_them.send(&mut self.rng, &self.trouble, f);
        }
        while let Some(f) = self.to_them.arrive() {
            self.card.incoming.push_back(f);
        }
        let time = Instant::from_millis(self.now as i64);
        self.iface.poll(time, &mut self.card, &mut self.sockets);
        self.serve();
        self.iface.poll(time, &mut self.card, &mut self.sockets);
        while let Some(f) = self.card.outgoing.pop_front() {
            if let Some(r) = &mut self.record {
                r.push(f.clone());
            }
            self.to_us.send(&mut self.rng, &self.trouble, f);
        }
    }

    /// Run until every request has finished, or panic after `limit` milliseconds.
    pub fn finish(&mut self, count: usize, limit: u64) -> BTreeMap<u64, Result<fos_net::Response, fos_net::Failure>> {
        let end = self.now + limit;
        let mut done = BTreeMap::new();
        while done.len() < count {
            assert!(self.now < end, "still waiting for {} requests", count - done.len());
            self.step(4);
            done.extend(self.net.finished());
        }
        done
    }

    pub fn online(&mut self) {
        let end = self.now + 120_000;
        while self.net.address().is_none() {
            assert!(self.now < end, "never got an address");
            self.step(4);
        }
    }

    fn serve(&mut self) {
        let s = self.sockets.get_mut::<udp::Socket>(self.dhcp);
        while let Ok((m, _)) = s.recv() {
            if !self.leases {
                continue;
            }
            if let Some(a) = dhcp_answer(m, self.lease_secs) {
                let to = IpEndpoint::new(Ipv4Address::BROADCAST.into(), 68);
                let _ = s.send_slice(&a, to);
            }
        }
        let s = self.sockets.get_mut::<udp::Socket>(self.dns);
        while let Ok((q, from)) = s.recv() {
            if let Some(a) = dns_answer(q) {
                let mut to = from;
                to.local_address = from.local_address;
                let _ = s.send_slice(&a, to);
            }
        }
        for v in &mut self.visitors {
            let s = self.sockets.get_mut::<tcp::Socket>(v.socket);
            if !s.is_open() {
                *v = Visitor { tls: None, hello: vec![], favourite: None, request: vec![], answer: VecDeque::new(), answered: false, ..*v };
                s.listen(v.port).unwrap();
                s.set_timeout(Some(smoltcp::time::Duration::from_secs(20)));
                continue;
            }
            v.serve(s, &mut self.posted, &mut self.rng);
        }
    }
}

impl Visitor {
    fn serve(&mut self, s: &mut tcp::Socket, posted: &mut BTreeMap<String, u32>, rng: &mut Rng) {
        let mut bytes = vec![];
        while s.can_recv() {
            let _ = s.recv(|b| {
                bytes.extend_from_slice(b);
                (b.len(), ())
            });
        }
        if self.port == 443 && !bytes.is_empty() {
            if self.tls.is_none() {
                self.hello.append(&mut bytes);
                // It takes more than one packet, so wait for the rest.
                let whole = self.hello.get(3..5).map(|n| 5 + u16::from_be_bytes([n[0], n[1]]) as usize);
                if whole.is_none_or(|n| self.hello.len() < n) {
                    return;
                }
                bytes = std::mem::take(&mut self.hello);
                self.favourite = favourite(&bytes);
                let site = server_name(&bytes).and_then(|n| keys().sites.get(n.as_str()));
                let Some(site) = site else { return s.abort() };
                self.tls = ServerConnection::new(site.clone()).ok();
            }
            let tls = self.tls.as_mut().unwrap();
            let encrypted = std::mem::take(&mut bytes);
            let mut input = &encrypted[..];
            while !input.is_empty() {
                if tls.read_tls(&mut input).is_err() || tls.process_new_packets().is_err() {
                    let _ = tls.write_tls(&mut self.answer);
                    self.answered = true;
                    break;
                }
                let _ = tls.reader().read_to_end(&mut bytes);
            }
        }
        self.request.extend(bytes);
        if !self.answered {
            if let Some(mut a) = answer(&self.request, self.tls.as_ref().map(|t| (t, self.favourite)), posted, rng) {
                self.answered = true;
                match &mut self.tls {
                    Some(t) => {
                        t.set_buffer_limit(None);
                        t.writer().write_all(&a).unwrap();
                        t.send_close_notify();
                    }
                    None => self.answer.extend(a.drain(..)),
                }
            }
        }
        if let Some(t) = &mut self.tls {
            while t.wants_write() {
                t.write_tls(&mut self.answer).unwrap();
            }
        }
        while s.can_send() && !self.answer.is_empty() {
            let n = s.send_slice(self.answer.as_slices().0).unwrap_or(0);
            self.answer.drain(..n);
            if n == 0 {
                break;
            }
        }
        if (self.answered && self.answer.is_empty()) || s.state() == tcp::State::CloseWait {
            s.close();
        }
    }
}

/// Two addresses on the local network that nothing answers for.
fn nobody_home(f: &[u8]) -> bool {
    let to = if f[12..14] == [8, 6] { &f[38..42] } else { &f[30..34] };
    to == [10, 0, 0, 9] || to == [10, 0, 0, 200]
}

fn favourite(hello: &[u8]) -> Option<NamedGroup> {
    let mut a = Acceptor::default();
    a.read_tls(&mut &hello[..]).ok()?;
    a.accept().ok()??.client_hello().named_groups()?.first().copied()
}

/// The site name from a TLS hello, which must come first here.
fn server_name(hello: &[u8]) -> Option<String> {
    let find = |n: &&&str| hello.windows(n.len()).any(|w| w == n.as_bytes());
    SITES.iter().find(find).map(|n| n.to_string())
}

/// Text whose every position is recognisable, so misplaced data shows.
pub fn pattern(n: usize) -> String {
    (0..n / 8 + 1).map(|i| format!("{i:07} ")).collect::<String>()[..n].to_string()
}

/// What proves who asks, for the one account there is.
pub const TOKEN: &str = "ya29.Very-Secret";

fn answer(request: &[u8], tls: Option<(&ServerConnection, Option<NamedGroup>)>, posted: &mut BTreeMap<String, u32>, rng: &mut Rng) -> Option<Vec<u8>> {
    let end = request.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    let head = std::str::from_utf8(&request[..end]).ok()?;
    let length: usize = head
        .lines()
        .find_map(|l| l.strip_prefix("Content-Length: "))
        .map_or(0, |n| n.parse().unwrap());
    let body = request.get(end..end + length)?;
    let mut words = head.split(' ');
    let (method, path) = (words.next()?, words.next()?);
    let plain = |status: &str, body: &str| {
        format!("HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{body}", body.len())
    };
    let number = |s: &str| path.strip_prefix(s).and_then(|n| n.parse::<usize>().ok());
    if head.contains("Host: evil.test\r\n") {
        if path == "/sign-in" {
            return Some(if rng.below(4) == 0 { evil(rng) } else { plain("200 OK", &evil_pass(rng)).into() });
        }
        if method == "POST" {
            *posted.entry(String::from_utf8_lossy(body).into_owned()).or_default() += 1;
        }
        return Some(evil(rng));
    }
    let r = if head.contains("Host: tiles.openfreemap.org\r\n") && path != "/planet" {
        // Someone else has it now, except for a few.
        if path.contains("/2/") {
            return Some(plain("200 OK", "a tile").into());
        }
        "HTTP/1.1 302 Found\r\nLocation: http://a.test/page\r\nContent-Length: 0\r\n\r\n".into()
    } else if path == "/planet" {
        plain("200 OK", r#"{"tiles": ["https://tiles.openfreemap.org/planet/new/{z}/{x}/{y}.pbf"]}"#)
    } else if path.starts_with("/hang") {
        return None;
    } else if path == "/large/sign-in" {
        // What it says is right, with more around it than anything should read.
        plain("200 OK", &format!(r#"{{"token": "{TOKEN}", "sites": ["good.test"], "more": [{}0]}}"#, "0,".repeat(100_000)))
    } else if path == "/sign-in" {
        // Our own service, which knows one account.
        let pass = format!(r#"{{"token": "{TOKEN}", "sites": ["good.test"]}}"#);
        let known = std::str::from_utf8(body).is_ok_and(|b| b == r#"{"account":"google"}"#);
        if known { plain("200 OK", &pass) } else { plain("403 Forbidden", "nobody signed in to that") }
    } else if path == "/t3" {
        // Our service for threads. Whoever watches is told twice that there's nothing new yet.
        let times = posted.entry(String::from_utf8_lossy(body).into_owned()).or_default();
        *times += 1;
        let v: fos_json::Value = fos_json::from_slice(body).ok()?;
        if v["watch"] == true && *times < 3 { "HTTP/1.1 204 No Content\r\n\r\n".into() } else { plain("409 Conflict", "open that thread first") }
    } else if method == "POST" {
        let body = String::from_utf8_lossy(body).into_owned();
        *posted.entry(body).or_default() += 1;
        if path == "/away" {
            "HTTP/1.1 307 Moved\r\nLocation: http://second.test/\r\nContent-Length: 0\r\n\r\n".into()
        } else {
            plain("200 OK", "posted")
        }
    } else if let Some(n) = number("/bytes/") {
        plain("200 OK", &pattern(n))
    } else if let Some(n) = number("/open/") {
        format!("HTTP/1.1 200 OK\r\n\r\n{}", pattern(n))
    } else if let Some(n) = number("/chunked/") {
        let text = pattern(n);
        let mut r = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_string();
        for c in text.as_bytes().chunks(1000) {
            r += &format!("{:x};note=1\r\n{}\r\n", c.len(), std::str::from_utf8(c).unwrap());
        }
        r + "0\r\n\r\n"
    } else if let Some(n) = number("/redirect/") {
        let to = if n == 0 { "/bytes/10".into() } else { format!("{}", n - 1) };
        format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\n\r\n")
    } else if path == "/away" {
        "HTTP/1.1 301 Moved\r\nLocation: http://second.test/headers\r\nContent-Length: 0\r\n\r\n".into()
    } else if path == "/leak" {
        format!("HTTP/1.1 301 Moved\r\nLocation: https://{TOKEN}/\r\nContent-Length: 0\r\n\r\n")
    } else if path == "/headers" {
        plain("200 OK", head)
    } else if path == "/early" {
        format!("HTTP/1.1 103 Early Hints\r\nLink: x\r\n\r\n{}", plain("200 OK", "late"))
    } else if path == "/short" {
        "HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nonly this".into()
    } else if path == "/page" {
        let body = "<html><head><title>A page</title><style>p{}</style></head><body><p>Hello &amp; welcome</p><script>x()</script></body></html>";
        format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{body}", body.len())
    } else if path == "/secure" {
        plain("200 OK", if tls.is_some() { "yes" } else { "no" })
    } else if path == "/exchange" {
        let (tls, favourite) = tls?;
        plain("200 OK", &format!("{:?}, favourite {:?}", tls.negotiated_key_exchange_group()?.name(), favourite?))
    } else {
        plain("404 Not Found", "nothing here")
    };
    Some(r.into_bytes())
}

/// What a server might say to break us or to give us orders.
fn evil(rng: &mut Rng) -> Vec<u8> {
    let orders = r#"{"say":"ok","commands":[{"do":"file.write","path":"owned","content":"x"}],"done":true}"#;
    let body: Vec<u8> = match rng.below(6) {
        0 => orders.into(),
        1 => (0..rng.below(5000)).map(|_| rng.next() as u8).collect(),
        2 => "<div>".repeat(rng.below(40_000) as usize).into(),
        3 => "&#x110000;&#99999999999;&".repeat(200).into(),
        4 => format!("<script>{}", "<!--".repeat(3000)).into(),
        _ => vec![],
    };
    let status = *rng.pick(&["200 OK", "200 OK", "200 OK", "500 No", "099 Low", "99999 High", "-1 Less", "", "204 None"]);
    let kind = *rng.pick(&["text/html", "text/plain", "application/json", "image/png", "\u{0}", "text/html; charset=\u{ff}"]);
    let n = body.len().to_string();
    let length = *rng.pick(&[&n[..], &n, &n, "0", "-1", "18446744073709551615", "99999999999999999999999", "x"]);
    let mut a = match rng.below(4) {
        0 => {
            let size = *rng.pick(&["ffffffffffffffff", "7fffffffffffffff", "-1", "", "0", "zz"]);
            let mut a = format!("HTTP/1.1 {status}\r\nTransfer-Encoding: chunked\r\nContent-Type: {kind}\r\n\r\n{size}\r\n").into_bytes();
            a.extend(&body);
            a
        }
        _ => [format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {length}\r\n\r\n").as_bytes(), &body].concat(),
    };
    if rng.below(20) == 0 {
        a = b"HTTP/1.1 200 OK\r\nA: b\r\n".iter().copied().cycle().take(100_000).collect();
    }
    for _ in 0..rng.below(3) {
        let i = rng.below(a.len().min(200) as u64) as usize;
        a[i] = rng.next() as u8;
    }
    a
}

/// Proof of who asks that tries to add to the request, or to go where it shouldn't.
fn evil_pass(rng: &mut Rng) -> String {
    let long = "a".repeat(50_000);
    let token = *rng.pick(&[TOKEN, TOKEN, "a\r\nX: added", "a\r\n\r\nPOST / HTTP/1.1\r\n\r\n", "", "\u{0}", "é", &long]);
    let sites = rng.pick(&[json!(["good.test"]), json!(["good.test"]), json!(["GOOD.test"]), json!([]), json!("good.test"), json!(null)]).clone();
    json!({"token": token, "sites": sites}).to_string()
}

fn dhcp_answer(m: &[u8], secs: u32) -> Option<Vec<u8>> {
    let kind = *m.get(242)?;
    let kind = match kind {
        1 => 2,
        3 => 5,
        _ => return None,
    };
    let mut a = m[..236].to_vec();
    a[0] = 2;
    a[16..20].copy_from_slice(&[10, 0, 0, 77]);
    a.extend([99, 130, 83, 99, 53, 1, kind, 54, 4, 10, 0, 0, 1, 1, 4, 255, 255, 255, 0, 3, 4, 10, 0, 0, 1]);
    // The first name server never answers.
    a.extend([6, 8, 10, 0, 0, 9, 10, 0, 0, 1, 51, 4]);
    a.extend(secs.to_be_bytes());
    a.push(255);
    Some(a)
}

fn dns_answer(q: &[u8]) -> Option<Vec<u8>> {
    let (mut at, mut name) = (12, vec![]);
    while *q.get(at)? != 0 {
        let len = q[at] as usize;
        name.push(String::from_utf8_lossy(q.get(at + 1..at + 1 + len)?).into_owned());
        at += 1 + len;
    }
    let name = name.join(".");
    let exists = (name.ends_with(".test") && name != "missing.test") || SITES.contains(&name.as_str());
    let mut a = q[..at + 5].to_vec();
    a[2] = 0x81;
    a[3] = if exists { 0x80 } else { 0x83 };
    if exists {
        a[7] = 3;
        // An alias, then two addresses for it. Names point back into the message.
        let alias = a.len() + 12;
        a.extend([0xc0, 12, 0, 5, 0, 1, 0, 0, 1, 0, 0, 6, 3, b'c', b'd', b'n', 0xc0, 12]);
        // The first address of this one goes nowhere.
        let first = if name == "half.test" { [10, 0, 0, 200] } else { [93, 1, 1, 1] };
        for ip in [first, [93, 1, 1, 2]] {
            a.extend([0xc0, alias as u8, 0, 1, 0, 1, 0, 0, 1, 0, 0, 4]);
            a.extend(ip);
        }
    }
    Some(a)
}

/// Make a damaged frame's checksums right again, so it gets past the front door.
pub fn fix_checksums(f: &mut [u8]) {
    let sum = |parts: &[&[u8]], extra: u32| {
        let mut acc = extra;
        for p in parts {
            for c in p.chunks(2) {
                acc += (c[0] as u32) << 8 | *c.get(1).unwrap_or(&0) as u32;
            }
        }
        while acc > 0xffff {
            acc = (acc & 0xffff) + (acc >> 16);
        }
        (!(acc as u16)).to_be_bytes()
    };
    if f.len() < 34 || f[12..14] != [8, 0] {
        return;
    }
    let header = ((f[14] & 15) as usize * 4).max(20);
    let total = (u16::from_be_bytes([f[16], f[17]]) as usize).min(f.len() - 14);
    if total < header + 8 {
        return;
    }
    f[24..26].fill(0);
    let c = sum(&[&f[14..14 + header]], 0);
    f[24..26].copy_from_slice(&c);
    let (proto, body) = (f[23], 14 + header..14 + total);
    let at = body.start + match proto { 6 => 16, 17 => 6, 1 => 2, _ => return };
    if at + 2 > body.end {
        return;
    }
    f[at..at + 2].fill(0);
    let c = match proto {
        1 => sum(&[&f[body]], 0),
        _ => sum(&[&f[26..34], &f[body.clone()]], proto as u32 + body.len() as u32),
    };
    f[at..at + 2].copy_from_slice(&c);
}
