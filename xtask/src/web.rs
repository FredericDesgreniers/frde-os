use miniz_oxide::{
    deflate::core::{compress_to_output, create_comp_flags_from_zip_params, CompressorOxide, TDEFLFlush},
    inflate::decompress_to_vec_with_limit,
};
use crate::sha1::Sha1;
use std::io::{BufRead, BufReader, Read, Write};

const LARGEST_REQUEST: u64 = 1 << 22;
const LEVEL: i32 = 6;
const FIXED_CODES: i32 = 4;
// WHY: a table of codes that fit takes about 12 bytes, and that is more than a better one saves in a short message.
const SHORTEST_WITH_CODES_OF_ITS_OWN: usize = 2048;

pub struct Request {
    pub path: String,
    pub body: Vec<u8>,
    pub websocket_key: Option<String>,
    pub takes_packed_messages: bool,
    accepts: String,
}

impl Request {
    pub fn accepts(&self, how: &str) -> bool {
        self.accepts.split(',').any(|a| a.trim().eq_ignore_ascii_case(how))
    }
}

fn remembers_all_messages(offers: &str) -> bool {
    offers.split(',').any(|o| o.split(';').next().is_some_and(|n| n.trim() == "permessage-deflate") && !o.contains("server_"))
}

pub fn read(from: impl Read) -> Option<Request> {
    let mut r = BufReader::new(from.take(LARGEST_REQUEST));
    let mut line = String::new();
    r.read_line(&mut line).ok()?;
    let mut words = line.split(' ');
    let path = words.nth(1)?.to_string();
    let (mut length, mut websocket_key, mut packed, mut accepts) = (0, None, false, String::new());
    loop {
        let mut h = String::new();
        r.read_line(&mut h).ok().filter(|n| *n > 0)?;
        match h.trim().split_once(':') {
            Some((n, v)) if n.eq_ignore_ascii_case("content-length") => length = v.trim().parse().ok()?,
            Some((n, v)) if n.eq_ignore_ascii_case("sec-websocket-key") => websocket_key = Some(v.trim().to_string()),
            Some((n, v)) if n.eq_ignore_ascii_case("sec-websocket-extensions") => packed |= remembers_all_messages(v),
            Some((n, v)) if n.eq_ignore_ascii_case("accept-encoding") => accepts = v.trim().to_string(),
            Some(_) => {}
            None => break,
        }
    }
    let mut body = vec![0; (length as u64 <= LARGEST_REQUEST).then_some(length)?];
    r.read_exact(&mut body).ok()?;
    Some(Request { path, body, websocket_key, takes_packed_messages: packed, accepts })
}

pub fn answer(to: impl Write, status: &str, kind: &str, body: &[u8]) {
    answer_with(to, status, kind, "Cache-Control: no-store", body);
}

pub fn answer_with(mut to: impl Write, status: &str, kind: &str, more: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n{more}\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = to.write_all(head.as_bytes()).and_then(|_| to.write_all(body)).and_then(|_| to.flush());
}

pub fn accept_socket(to: impl Write, key: &str) -> std::io::Result<()> {
    accept_with(to, key, "")
}

pub fn accept_for_a_packer(to: impl Write, key: &str) -> std::io::Result<()> {
    accept_with(to, key, "Sec-WebSocket-Extensions: permessage-deflate; client_no_context_takeover\r\n")
}

fn accept_with(mut to: impl Write, key: &str, more: &str) -> std::io::Result<()> {
    write!(
        to,
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n{more}\r\n",
        proof_that_it_was_read(key)
    )
}

pub fn proof_that_it_was_read(key: &str) -> String {
    base64(&Sha1::digest(format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11")))
}

pub fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        for i in 0..4 {
            out.push(if i <= c.len() { LETTERS[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

pub fn bytes_message(body: &[u8]) -> Vec<u8> {
    wrap(0x82, body)
}

pub fn text_message(body: &str) -> Vec<u8> {
    wrap(0x81, body.as_bytes())
}

const PING: u8 = 0x89;
const PONG: u8 = 0x8a;
const END_OF_A_FLUSH: [u8; 4] = [0, 0, 0xff, 0xff];

#[derive(Clone, Copy, PartialEq)]
enum Codes {
    Fixed,
    OfItsOwn,
}

pub struct Packer {
    codes: Codes,
    remembers_what_it_packed: Box<CompressorOxide>,
}

impl Packer {
    pub fn new() -> Packer {
        Packer::with(Codes::Fixed)
    }

    fn with(codes: Codes) -> Packer {
        let strategy = if codes == Codes::Fixed { FIXED_CODES } else { 0 };
        Packer { codes, remembers_what_it_packed: Box::new(CompressorOxide::new(create_comp_flags_from_zip_params(LEVEL, -15, strategy))) }
    }

    pub fn text_message(&mut self, body: &str) -> Vec<u8> {
        let codes = if body.len() < SHORTEST_WITH_CODES_OF_ITS_OWN { Codes::Fixed } else { Codes::OfItsOwn };
        let only_knows_how_far_back_its_own_bytes_are = codes != self.codes;
        if only_knows_how_far_back_its_own_bytes_are {
            *self = Packer::with(codes);
        }
        let mut packed = vec![];
        compress_to_output(&mut self.remembers_what_it_packed, body.as_bytes(), TDEFLFlush::Sync, |b| {
            packed.extend(b);
            true
        });
        wrap(0xc1, packed.strip_suffix(&END_OF_A_FLUSH).expect("it was flushed"))
    }
}

pub fn ping() -> Vec<u8> {
    wrap(PING, &[])
}

fn unpack(mut packed: Vec<u8>, most: usize) -> Option<Vec<u8>> {
    packed.extend(END_OF_A_FLUSH);
    const EMPTY_LAST_BLOCK: [u8; 5] = [1, 0, 0, 0xff, 0xff];
    packed.extend(EMPTY_LAST_BLOCK);
    decompress_to_vec_with_limit(&packed, most).ok()
}

fn wrap(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut m = vec![kind];
    match body.len() {
        n @ 0..=125 => m.push(n as u8),
        n @ 126..=0xffff => {
            m.push(126);
            m.extend((n as u16).to_be_bytes());
        }
        n => {
            m.push(127);
            m.extend((n as u64).to_be_bytes());
        }
    }
    m.extend(body);
    m
}

pub fn read_message(from: &mut impl Read, most: usize) -> Option<Vec<u8>> {
    read_text_or_bytes(from, most).map(|m| match m { Said::Text(m) | Said::Bytes(m) => m })
}

#[derive(Debug, PartialEq)]
pub enum Said {
    Text(Vec<u8>),
    Bytes(Vec<u8>),
}

pub fn read_text_or_bytes(from: &mut impl Read, most: usize) -> Option<Said> {
    let (mut all, mut is_text, mut is_packed) = (vec![], false, false);
    loop {
        let mut head = [0; 2];
        from.read_exact(&mut head).ok()?;
        let len = match head[1] & 127 {
            126 => {
                let mut b = [0; 2];
                from.read_exact(&mut b).ok()?;
                u16::from_be_bytes(b) as usize
            }
            127 => {
                let mut b = [0; 8];
                from.read_exact(&mut b).ok()?;
                usize::try_from(u64::from_be_bytes(b)).ok()?
            }
            n => n as usize,
        };
        if len > most - all.len() {
            return None;
        }
        let mut mask = [0; 4];
        from.read_exact(&mut mask).ok()?;
        let mut body = vec![0; len];
        from.read_exact(&mut body).ok()?;
        body.iter_mut().enumerate().for_each(|(i, b)| *b ^= mask[i % 4]);
        let is_first_part = matches!(head[0] & 15, 1 | 2);
        if is_first_part {
            is_text = head[0] & 15 == 1;
            is_packed = head[0] & 0x40 != 0;
            head[0] &= !0x40;
        }
        match head[0] {
            0x80..=0x82 => {
                all.extend(body);
                if is_packed {
                    all = unpack(all, most)?;
                }
                return Some(if is_text { Said::Text(all) } else { Said::Bytes(all) });
            }
            0..=2 => all.extend(body),
            PING | PONG => {}
            _ => return None,
        }
    }
}

#[cfg(test)]
#[test]
fn socket_handshake_matches_the_standard() {
    let mut out = vec![];
    accept_socket(&mut out, "dGhlIHNhbXBsZSBub25jZQ==").unwrap();
    assert!(String::from_utf8(out).unwrap().contains("Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n"));
}

#[cfg(test)]
#[test]
fn junk_from_visitors_is_harmless() {
    let endless = std::io::repeat(b'a');
    assert!(read(endless).is_none(), "a line without an end");
    assert!(read(&b"GET / HTTP/1.1\r\nContent-Length: 99999999999\r\n\r\n"[..]).is_none());
    let good = b"POST /live?state=a&code=%41 HTTP/1.1\r\nContent-Length: 4\r\nSec-WebSocket-Key: a\r\n\r\nbody";
    assert_eq!(read(&good[..]).unwrap().body, b"body");
    let mut rng = fos_sim::Rng::new(1);
    for _ in 0..50_000 {
        let mut b = good.to_vec();
        for _ in 0..1 + rng.below(6) {
            let i = rng.below(b.len() as u64) as usize;
            b[i] = *rng.pick(&[0, b'\n', b':', b' ', b'9', 0x7f, 0x80, 0x81, 0xff]);
        }
        b.truncate(rng.below(b.len() as u64 + 1) as usize);
        if let Some(r) = read(&b[..]) {
            assert!(crate::connect::code_if_about_our_question(&r.path, "the question").is_err(), "they sign in for the person without knowing our question");
        }
        let mut m = &b[rng.below(b.len() as u64 + 1) as usize..];
        while read_message(&mut m, 1 << 16).is_some() {}
        let mut packed = from_browser(&Packer::new().text_message("a packed note, a packed note"));
        let i = 6 + rng.below(packed.len() as u64 - 6) as usize;
        packed[i] ^= 1 << rng.below(8);
        assert!(read_message(&mut &packed[..], 1 << 16).is_none_or(|m| m.len() <= 1 << 16));
    }
    let bomb = from_browser(&Packer::new().text_message(&"a".repeat(1 << 20)));
    assert!(bomb.len() < 1 << 14);
    assert_eq!(read_message(&mut &bomb[..], 1 << 20).unwrap().len(), 1 << 20);
    assert!(read_message(&mut &bomb[..], (1 << 20) - 1).is_none(), "a small message fills the memory");
}

#[cfg(test)]
fn from_browser(message: &[u8]) -> Vec<u8> {
    let mut m = message.to_vec();
    let mask = [2, 4, 10][match m[1] { 126 => 1, 127 => 2, _ => 0 }];
    m[1] |= 128;
    m.splice(mask..mask, [0; 4]);
    m
}

#[cfg(test)]
#[test]
fn only_what_a_browser_can_unpack_is_packed() {
    for (offers, wanted) in [
        ("permessage-deflate; client_max_window_bits", true),
        ("x-other, permessage-deflate", true),
        ("permessage-deflate; server_no_context_takeover", false),
        ("permessage-deflate; server_max_window_bits=9, permessage-deflate", true),
        ("x-permessage-deflate", false),
        ("", false),
    ] {
        let asked = format!("GET / HTTP/1.1\r\nSec-WebSocket-Extensions: {offers}\r\nAccept-Encoding: gzip, br\r\n\r\n");
        let r = read(asked.as_bytes()).unwrap();
        assert_eq!((r.takes_packed_messages, r.accepts("gzip"), r.accepts("zstd")), (wanted, true, false), "{offers}");
    }
}

#[cfg(test)]
#[test]
fn long_messages_come_in_parts() {
    let part = |kind: u8, len: usize| [&[kind, 0xff][..], &(len as u64).to_be_bytes(), &[0; 4], &vec![b'a'; len]].concat();
    let all = [part(0x01, 70_000), part(0x89, 3), part(0x00, 5), part(0x80, 7)].concat();
    assert_eq!(read_message(&mut &all[..], 70_012).unwrap().len(), 70_012);
    assert!(read_message(&mut &all[..], 70_011).is_none());
    assert!(read_message(&mut &[0x82, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff][..], 1 << 20).is_none());
}
