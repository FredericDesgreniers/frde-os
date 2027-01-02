//! The internet at the other end of the simulated cable. Its TCP comes from smoltcp and its
//! TLS from ring and AWS-LC, so that our stack is tested against other people's code.
//!
//! Most of that is C, which frde-lang doesn't compile. So there it's a program of its own
//! (`main.rs`), and `lib.frde` only talks to it.
//!
//! Owns: sites that answer as real ones do, also impostors, and their certificates.
//! Never: uses any of our own network code, or gets into the system.
//! Instead: the cable and what goes wrong on it are in `sim`.
//! Distrusts: nothing, because it only runs in tests.
mod common;
pub mod pipe;
pub use common::{pattern, Rng, TOKEN};
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
use rustls::crypto::{aws_lc_rs::{self, kx_group::{X25519, X25519MLKEM768}}, CryptoProvider};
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
    process::{Command, Stdio},
    sync::{Arc, OnceLock},
    thread,
};

const SOCKETS: usize = 16;
const SITES_WITH_TLS: &[&str] = &["good.test", "old.test", "expired.test", "wrong.test", "untrusted.test", "quantum.test", "both.test", "tiles.openfreemap.org"];

struct Keys {
    authority: Vec<u8>,
    sites: BTreeMap<&'static str, Arc<ServerConfig>>,
}

#[expect(deprecated, reason = "ring has no post-quantum algorithms, and tests don't need them")]
fn keys_made_once_because_that_is_slow() -> &'static Keys {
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
            let takes_only = match name {
                "quantum.test" => Some(vec![X25519MLKEM768]),
                "both.test" => Some(vec![X25519, X25519MLKEM768]),
                _ => None,
            };
            if let Some(kx_groups) = takes_only {
                provider = CryptoProvider { kx_groups, ..aws_lc_rs::default_provider() };
            }
            let config = ServerConfig::builder_with_provider(Arc::new(provider))
                .with_protocol_versions(versions)
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(vec![cert.der().clone()], PrivateKeyDer::Pkcs8(key.serialize_der().into()))
                .unwrap();
            (name, Arc::new(config))
        };
        Keys { authority: der, sites: SITES_WITH_TLS.iter().map(|n| site(n)).collect() }
    })
}

pub fn authority() -> Vec<u8> {
    keys_made_once_because_that_is_slow().authority.clone()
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
    unfinished_hello: Vec<u8>,
    first_named_key_exchange: Option<NamedGroup>,
    request: Vec<u8>,
    answer: VecDeque<u8>,
    answered: bool,
    stays_open_until: Option<u64>,
    hangs_up_on_the_next_question: bool,
    says_what_nobody_asked_at: Option<u64>,
}

#[derive(Default)]
struct PostedBodies {
    times: BTreeMap<String, u32>,
    new: Vec<String>,
}
impl PostedBodies {
    fn add_and_count_the_same(&mut self, body: &[u8]) -> u32 {
        let body = String::from_utf8_lossy(body).into_owned();
        self.new.push(body.clone());
        let times = self.times.entry(body).or_default();
        *times += 1;
        *times
    }
}

pub struct Far {
    rng: Rng,
    card: Card,
    iface: Interface,
    sockets: SocketSet<'static>,
    dhcp: SocketHandle,
    dns: SocketHandle,
    visitors: Vec<Visitor>,
    posted: PostedBodies,
}

impl Far {
    pub fn new(seed: u64) -> Self {
        let mut card = Card::default();
        let mut config = Config::new(EthernetAddress([2, 0, 0, 0, 0, 2]).into());
        config.random_seed = seed;
        let mut iface = Interface::new(config, &mut card, Instant::from_millis(0));
        let gateway = Ipv4Address::new(10, 0, 0, 1);
        iface.update_ip_addrs(|a| a.push(IpCidr::new(gateway.into(), 24)).unwrap());
        let is_the_whole_internet = true;
        iface.set_any_ip(is_the_whole_internet);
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
                    unfinished_hello: vec![],
                    first_named_key_exchange: None,
                    request: vec![],
                    answer: VecDeque::new(),
                    answered: false,
                    stays_open_until: None,
                    hangs_up_on_the_next_question: false,
                    says_what_nobody_asked_at: None,
                }
            })
            .collect();
        Far { rng: Rng::new(seed ^ 0xfa4), card, iface, sockets, dhcp, dns, visitors, posted: PostedBodies::default() }
    }

    pub fn step(&mut self, now: u64, seconds_of_a_lease: Option<u32>, frames: Vec<Vec<u8>>) -> (Vec<Vec<u8>>, Vec<String>) {
        self.card.incoming.extend(frames);
        let time = Instant::from_millis(now as i64);
        self.iface.poll(time, &mut self.card, &mut self.sockets);
        self.serve(now, seconds_of_a_lease);
        self.iface.poll(time, &mut self.card, &mut self.sockets);
        (self.card.outgoing.drain(..).collect(), std::mem::take(&mut self.posted.new))
    }

    fn serve(&mut self, now: u64, seconds_of_a_lease: Option<u32>) {
        let s = self.sockets.get_mut::<udp::Socket>(self.dhcp);
        while let Ok((m, _)) = s.recv() {
            if let Some(a) = seconds_of_a_lease.and_then(|secs| dhcp_answer(m, secs)) {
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
                *v = Visitor { tls: None, unfinished_hello: vec![], first_named_key_exchange: None, request: vec![], answer: VecDeque::new(), answered: false, stays_open_until: None, hangs_up_on_the_next_question: false, says_what_nobody_asked_at: None, ..*v };
                s.listen(v.port).unwrap();
                s.set_timeout(Some(smoltcp::time::Duration::from_secs(20)));
                continue;
            }
            v.serve(now, s, &mut self.posted, &mut self.rng);
        }
    }
}

impl Visitor {
    fn serve(&mut self, now: u64, s: &mut tcp::Socket, posted: &mut PostedBodies, rng: &mut Rng) {
        let mut bytes = vec![];
        while s.can_recv() {
            let _ = s.recv(|b| {
                bytes.extend_from_slice(b);
                (b.len(), ())
            });
        }
        if self.port == 443 && !bytes.is_empty() {
            if self.tls.is_none() {
                self.unfinished_hello.append(&mut bytes);
                let whole = self.unfinished_hello.get(3..5).map(|n| 5 + u16::from_be_bytes([n[0], n[1]]) as usize);
                if whole.is_none_or(|n| self.unfinished_hello.len() < n) {
                    return;
                }
                bytes = std::mem::take(&mut self.unfinished_hello);
                self.first_named_key_exchange = first_named_key_exchange(&bytes);
                let site = site_named_in(&bytes).and_then(|n| keys_made_once_because_that_is_slow().sites.get(n.as_str()));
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
        let idle = self.request.is_empty() && self.answer.is_empty();
        if self.hangs_up_on_the_next_question && !self.request.is_empty() || idle && self.stays_open_until.is_some_and(|t| now >= t) {
            return s.close();
        }
        if self.says_what_nobody_asked_at.take_if(|t| now >= *t).is_some() {
            let more = b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\nnever asked";
            match &mut self.tls {
                Some(t) => t.writer().write_all(more).unwrap(),
                None => self.answer.extend(more),
            }
        }
        if !self.answered {
            if let Some(mut a) = answer(&self.request, self.tls.as_ref().map(|t| (t, self.first_named_key_exchange)), posted, rng) {
                self.answered = !another_question_can_follow(&self.request, &a);
                if !self.answered {
                    self.hangs_up_on_the_next_question = self.request.starts_with(b"GET /tired ");
                    self.says_what_nobody_asked_at = self.request.starts_with(b"GET /later ").then_some(now + 200);
                    self.request.clear();
                    let hangs_up_soon = rng.below(3) == 0;
                    self.stays_open_until = Some(now + if hangs_up_soon { rng.below(1500) } else { 30_000 });
                }
                match &mut self.tls {
                    Some(t) => {
                        t.set_buffer_limit(None);
                        t.writer().write_all(&a).unwrap();
                        if self.answered && !self.request.starts_with(b"GET /open/rude/") {
                            t.send_close_notify();
                        }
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

fn another_question_can_follow(request: &[u8], answer: &[u8]) -> bool {
    let head = |m: &[u8]| String::from_utf8_lossy(m.split(|b| *b == b'\n').take_while(|l| *l != b"\r").collect::<Vec<_>>().join(&b'\n').as_slice()).into_owned();
    let (asked, said) = (head(request), head(answer));
    let says_where_it_ends = said.contains("Content-Length: ") || said.contains("Transfer-Encoding: chunked");
    says_where_it_ends && !asked.contains("Connection: close") && !asked.contains("Host: evil.test") && !asked.starts_with("GET /short ") && !said.contains("Connection: close")
}

fn first_named_key_exchange(hello: &[u8]) -> Option<NamedGroup> {
    let mut a = Acceptor::default();
    a.read_tls(&mut &hello[..]).ok()?;
    a.accept().ok()??.client_hello().named_groups()?.first().copied()
}

fn site_named_in(hello: &[u8]) -> Option<String> {
    let find = |n: &&&str| hello.windows(n.len()).any(|w| w == n.as_bytes());
    SITES_WITH_TLS.iter().find(find).map(|n| n.to_string())
}

fn answer(request: &[u8], tls: Option<(&ServerConnection, Option<NamedGroup>)>, posted: &mut PostedBodies, rng: &mut Rng) -> Option<Vec<u8>> {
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
            return Some(if rng.below(4) == 0 { answer_that_breaks_or_gives_orders(rng) } else { plain("200 OK", &proof_that_adds_to_the_request_or_goes_elsewhere(rng)).into() });
        }
        if method == "POST" {
            posted.add_and_count_the_same(body);
        }
        return Some(answer_that_breaks_or_gives_orders(rng));
    }
    let r = if head.contains("Host: tiles.openfreemap.org\r\n") && path != "/planet" {
        let is_still_here = path.contains("/2/");
        if is_still_here {
            return Some(plain("200 OK", "a tile").into());
        }
        "HTTP/1.1 302 Found\r\nLocation: http://a.test/page\r\nContent-Length: 0\r\n\r\n".into()
    } else if path == "/planet" {
        plain("200 OK", r#"{"tiles": ["https://tiles.openfreemap.org/planet/new/{z}/{x}/{y}.pbf"]}"#)
    } else if path.starts_with("/hang") {
        return None;
    } else if path == "/large/sign-in" {
        let more_than_anything_should_read = "0,".repeat(100_000);
        plain("200 OK", &format!(r#"{{"token": "{TOKEN}", "sites": ["good.test"], "more": [{more_than_anything_should_read}0]}}"#))
    } else if path == "/sign-in" {
        let pass = format!(r#"{{"token": "{TOKEN}", "sites": ["good.test"]}}"#);
        let is_the_account_that_is_known = std::str::from_utf8(body).is_ok_and(|b| b == r#"{"account":"google"}"#);
        if is_the_account_that_is_known { plain("200 OK", &pass) } else { plain("403 Forbidden", "nobody signed in to that") }
    } else if path == "/t3" {
        let times = posted.add_and_count_the_same(body);
        let is_only_watching = std::str::from_utf8(body).ok()?.contains(r#""watch":true"#);
        let nothing_is_new = is_only_watching && times < 3;
        if nothing_is_new { "HTTP/1.1 204 No Content\r\n\r\n".into() } else { plain("409 Conflict", "open that thread first") }
    } else if method == "POST" {
        posted.add_and_count_the_same(body);
        if path == "/away" {
            "HTTP/1.1 307 Moved\r\nLocation: http://second.test/\r\nContent-Length: 0\r\n\r\n".into()
        } else {
            plain("200 OK", "posted")
        }
    } else if let Some(n) = number("/bytes/") {
        plain("200 OK", &pattern(n))
    } else if let Some(n) = number("/open/rude/").or_else(|| number("/open/")) {
        format!("HTTP/1.1 200 OK\r\n\r\n{}", pattern(n))
    } else if let Some(n) = number("/chunked/") {
        let text = pattern(n);
        let mut r = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_string();
        for c in text.as_bytes().chunks(1000) {
            r += &format!("{:x};note=1\r\n{}\r\n", c.len(), std::str::from_utf8(c).unwrap());
        }
        r + "0\r\n\r\n"
    } else if let Some((how, n)) = path.strip_prefix("/packed/").and_then(|p| p.split_once('/')) {
        let can_unpack = head.contains("Accept-Encoding: gzip\r\n");
        if !can_unpack {
            return Some(plain("200 OK", "not packed").into());
        }
        return Some(packed(how, n.parse().ok()?));
    } else if let Some(n) = number("/redirect/") {
        let to = if n == 0 { "/bytes/10".into() } else { format!("{}", n - 1) };
        format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\n\r\n")
    } else if path == "/away" {
        "HTTP/1.1 301 Moved\r\nLocation: http://second.test/headers\r\nContent-Length: 0\r\n\r\n".into()
    } else if path == "/inward" {
        "HTTP/1.1 301 Moved\r\nLocation: http://93.1.1.9/bytes/5\r\nContent-Length: 0\r\n\r\n".into()
    } else if path == "/leak" {
        format!("HTTP/1.1 301 Moved\r\nLocation: https://{TOKEN}/\r\nContent-Length: 0\r\n\r\n")
    } else if path == "/headers" {
        plain("200 OK", head)
    } else if path == "/tired" {
        plain("200 OK", "one more?")
    } else if path == "/more" {
        let looks_like_the_next_answer = plain("200 OK", "never asked");
        plain("200 OK", "asked") + &looks_like_the_next_answer
    } else if path == "/later" {
        plain("200 OK", "asked")
    } else if path == "/last" {
        plain("200 OK", "bye").replacen("\r\n", "\r\nConnection: close\r\n", 1)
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

fn packed(how: &str, n: usize) -> Vec<u8> {
    let text = pattern(n);
    let mut gzip = Command::new("gzip").arg("-c").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("run gzip");
    let mut to = gzip.stdin.take().unwrap();
    let writer = thread::spawn(move || to.write_all(text.as_bytes()).unwrap());
    let mut a = gzip.wait_with_output().unwrap().stdout;
    writer.join().unwrap();
    let mut rng = Rng::new(n as u64);
    match how {
        "named" => {
            const EVERY_FIELD: u8 = 2 | 4 | 8 | 16;
            a[3] = EVERY_FIELD;
            a.splice(10..10, *b"\x03\x00abcname\0comment\0cc");
        }
        "cut" => a.truncate(a.len() / 2),
        "followed" => a.extend([0; 100]),
        "falsely" => a = pattern(n).into(),
        "damaged" => (0..1 + rng.below(4)).for_each(|_| {
            let at = rng.below(a.len() as u64) as usize;
            a[at] = rng.next() as u8;
        }),
        "endless_header" => a = [&b"\x1f\x8b\x08\x08\0\0\0\0\0\0"[..], &vec![b'a'; n]].concat(),
        "empty_parts" => a = [&b"\x1f\x8b\x08\0\0\0\0\0\0\0"[..], &b"\0\0\0\xff\xff".repeat(n)].concat(),
        _ => {}
    }
    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Encoding: gzip\r\n";
    match how {
        "chunked" => {
            let mut r = format!("{head}Transfer-Encoding: chunked\r\n\r\n").into_bytes();
            for c in a.chunks(7 + rng.below(900) as usize) {
                r.extend([format!("{:x}\r\n", c.len()).as_bytes(), c, b"\r\n"].concat());
            }
            [&r[..], b"0\r\n\r\n"].concat()
        }
        "open" => [format!("{head}\r\n").as_bytes(), &a].concat(),
        "head" => format!("{head}Content-Length: {}\r\n\r\n", a.len()).into(),
        _ => [format!("{head}Content-Length: {}\r\n\r\n", a.len()).as_bytes(), &a].concat(),
    }
}

fn answer_that_breaks_or_gives_orders(rng: &mut Rng) -> Vec<u8> {
    let orders = r#"{"say":"ok","commands":[{"do":"file.write","path":"owned","content":"x"}],"done":true}"#;
    let body: Vec<u8> = match rng.below(7) {
        0 => orders.into(),
        1 => (0..rng.below(5000)).map(|_| rng.next() as u8).collect(),
        2 => "<div>".repeat(rng.below(40_000) as usize).into(),
        3 => "&#x110000;&#99999999999;&".repeat(200).into(),
        5 => b"\x1f\x8b\x08\0\0\0\0\0\0\0".iter().copied().chain((0..rng.below(5000)).map(|_| rng.next() as u8)).collect(),
        4 => format!("<script>{}", "<!--".repeat(3000)).into(),
        _ => vec![],
    };
    let status = *rng.pick(&["200 OK", "200 OK", "200 OK", "500 No", "099 Low", "99999 High", "-1 Less", "", "204 None"]);
    let kind = *rng.pick(&["text/html", "text/plain", "application/json", "image/png", "\u{0}", "text/html; charset=\u{ff}", "text/html\r\nContent-Encoding: gzip"]);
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

fn proof_that_adds_to_the_request_or_goes_elsewhere(rng: &mut Rng) -> String {
    let long = "a".repeat(50_000);
    let token = *rng.pick(&[TOKEN, TOKEN, r"a\r\nX: added", r"a\r\n\r\nPOST / HTTP/1.1\r\n\r\n", "", r"\u0000", "é", &long]);
    let sites = *rng.pick(&[r#"["good.test"]"#, r#"["good.test"]"#, r#"["GOOD.test"]"#, "[]", r#""good.test""#, "null"]);
    format!(r#"{{"token":"{token}","sites":{sites}}}"#)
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
    let (never_answers, answers) = ([10, 0, 0, 9], [10, 0, 0, 1]);
    a.extend([6, 8]);
    a.extend([never_answers, answers].concat());
    a.extend([51, 4]);
    a.extend(secs.to_be_bytes());
    a.push(255);
    Some(a)
}

fn dns_answer(q: &[u8]) -> Option<Vec<u8>> {
    const NAME_IS_AT: u8 = 0xc0;
    let (mut at, mut name) = (12, vec![]);
    while *q.get(at)? != 0 {
        let len = q[at] as usize;
        name.push(String::from_utf8_lossy(q.get(at + 1..at + 1 + len)?).into_owned());
        at += 1 + len;
    }
    let name = name.join(".");
    let exists = (name.ends_with(".test") && name != "missing.test") || SITES_WITH_TLS.contains(&name.as_str());
    let mut a = q[..at + 5].to_vec();
    a[2] = 0x81;
    a[3] = if exists { 0x80 } else { 0x83 };
    if exists {
        a[7] = 3;
        let alias = a.len() + 12;
        a.extend([NAME_IS_AT, 12, 0, 5, 0, 1, 0, 0, 1, 0, 0, 6, 3, b'c', b'd', b'n', NAME_IS_AT, 12]);
        let goes_nowhere = [10, 0, 0, 200];
        let first = if name == "half.test" { goes_nowhere } else { [93, 1, 1, 1] };
        let both = if name == "inward.test" { [[93, 1, 1, 9]; 2] } else { [first, [93, 1, 1, 2]] };
        for ip in both {
            a.extend([NAME_IS_AT, alias as u8, 0, 1, 0, 1, 0, 0, 1, 0, 0, 4]);
            a.extend(ip);
        }
    }
    Some(a)
}
