//! Just enough HTTP to serve the virtual machine and the viewer.
use sha1::{Digest, Sha1};
use std::io::{BufRead, BufReader, Read, Write};

/// The largest request that is read.
const MOST: u64 = 1 << 22;

pub struct Request {
    pub path: String,
    pub body: Vec<u8>,
    /// The key of a request to become a WebSocket.
    pub websocket: Option<String>,
}

pub fn read(from: impl Read) -> Option<Request> {
    // Whoever connects decides how much they send, so stop somewhere.
    let mut r = BufReader::new(from.take(MOST));
    let mut line = String::new();
    r.read_line(&mut line).ok()?;
    let mut words = line.split(' ');
    let path = words.nth(1)?.to_string();
    let (mut length, mut websocket) = (0, None);
    loop {
        let mut h = String::new();
        r.read_line(&mut h).ok().filter(|n| *n > 0)?;
        match h.trim().split_once(':') {
            Some((n, v)) if n.eq_ignore_ascii_case("content-length") => length = v.trim().parse().ok()?,
            Some((n, v)) if n.eq_ignore_ascii_case("sec-websocket-key") => websocket = Some(v.trim().to_string()),
            Some(_) => {}
            None => break,
        }
    }
    let mut body = vec![0; (length as u64 <= MOST).then_some(length)?];
    r.read_exact(&mut body).ok()?;
    Some(Request { path, body, websocket })
}

pub fn answer(to: impl Write, status: &str, kind: &str, body: &[u8]) {
    answer_with(to, status, kind, "Cache-Control: no-store", body);
}

/// The same, with other headers than that nobody may keep it.
pub fn answer_with(mut to: impl Write, status: &str, kind: &str, more: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n{more}\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = to.write_all(head.as_bytes()).and_then(|_| to.write_all(body)).and_then(|_| to.flush());
}

/// Turn a connection into a WebSocket, given the key from the browser's request.
pub fn accept_socket(mut to: impl Write, key: &str) -> std::io::Result<()> {
    let hash = Sha1::digest(format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11"));
    write!(
        to,
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
        base64(&hash)
    )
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

/// Wrap a binary message for the browser.
pub fn message(body: &[u8]) -> Vec<u8> {
    wrap(0x82, body)
}

/// The same for a text, so that the page can tell them apart.
pub fn text(body: &str) -> Vec<u8> {
    wrap(0x81, body.as_bytes())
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

/// The browser's next message, or `None` when it is gone or says more than `most` bytes.
pub fn read_message(from: &mut impl Read, most: usize) -> Option<Vec<u8>> {
    read_any(from, most).map(|m| match m { Said::Text(m) | Said::Bytes(m) => m })
}

/// What a page says in words, and what it only passes on, such as a part of a file. The one is never taken for the other.
#[derive(Debug, PartialEq)]
pub enum Said {
    Text(Vec<u8>),
    Bytes(Vec<u8>),
}

/// The same, told apart.
pub fn read_any(from: &mut impl Read, most: usize) -> Option<Said> {
    // Browsers send a long one in parts, and only the first says what it is.
    let (mut all, mut text) = (vec![], false);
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
        if matches!(head[0] & 15, 1 | 2) {
            text = head[0] & 15 == 1;
        }
        match head[0] {
            0x80..=0x82 => {
                all.extend(body);
                return Some(if text { Said::Text(all) } else { Said::Bytes(all) });
            }
            0..=2 => all.extend(body),
            0x89 | 0x8a => {} // Keep-alives.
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

/// Anyone who can reach the port can send anything.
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
        // Nor can they sign in for the person, without knowing our question.
        if let Some(r) = read(&b[..]) {
            assert!(crate::connect::code(&r.path, "the question").is_err());
        }
        let mut m = &b[rng.below(b.len() as u64 + 1) as usize..];
        while read_message(&mut m, 1 << 16).is_some() {}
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
