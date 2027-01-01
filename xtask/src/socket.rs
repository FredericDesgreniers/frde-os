//! The end of a WebSocket that connects. What comes from the other end is checked, also how long it says it is.
use crate::web::{base64, proof_that_it_was_read};
use std::io::{ErrorKind, Read, Write};

const LONGEST_HEAD: usize = 1 << 16;
const LONGEST_NOTE: usize = 125;
const PART: u8 = 0;
const TEXT: u8 = 1;
const BYTES: u8 = 2;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;
const LAST_PART: u8 = 0x80;

#[derive(Debug, PartialEq)]
pub enum Message {
    Text(String),
    Bytes(Vec<u8>),
    Ping,
    Pong,
    Close,
}

#[derive(Debug, PartialEq)]
pub enum Refused {
    With(u16),
    Broken,
}

#[derive(Debug, PartialEq)]
pub enum Nothing {
    Yet,
    Ever,
}

pub struct Socket<P> {
    pub pipe: P,
    came: Vec<u8>,
    begun: Option<(u8, Vec<u8>)>,
    longest_message: usize,
}

impl<P: Read + Write> Socket<P> {
    // WHY: no error repeats the address, because what is in it can be a secret.
    pub fn connect(mut pipe: P, host: &str, path: &str, longest_message: usize) -> Result<Self, Refused> {
        let key = base64(&random::<16>().ok_or(Refused::Broken)?);
        let ask = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\r\n");
        pipe.write_all(ask.as_bytes()).and_then(|_| pipe.flush()).map_err(|_| Refused::Broken)?;
        let mut came = vec![];
        let end = loop {
            if let Some(at) = came.windows(4).position(|w| w == b"\r\n\r\n") {
                break at + 4;
            }
            if came.len() > LONGEST_HEAD || !matches!(more(&mut pipe, &mut came), Ok(1..)) {
                return Err(Refused::Broken);
            }
        };
        let head = String::from_utf8_lossy(&came[..end]).into_owned();
        came.drain(..end);
        let status = head.strip_prefix("HTTP/1.1 ").and_then(|h| h.get(..3)?.parse().ok()).ok_or(Refused::Broken)?;
        if status != 101 {
            return Err(Refused::With(status));
        }
        let proof = head.lines().filter_map(|l| l.split_once(':')).find(|(name, _)| name.eq_ignore_ascii_case("sec-websocket-accept"));
        let speaks_it_too = proof.is_some_and(|(_, proof)| proof.trim() == proof_that_it_was_read(&key));
        if speaks_it_too { Ok(Socket { pipe, came, begun: None, longest_message }) } else { Err(Refused::Broken) }
    }

    pub fn send(&mut self, message: &Message) -> std::io::Result<()> {
        let (kind, body) = match message {
            Message::Text(t) => (TEXT, t.as_bytes()),
            Message::Bytes(b) => (BYTES, &b[..]),
            Message::Ping => (PING, &[][..]),
            Message::Pong => (PONG, &[][..]),
            Message::Close => (CLOSE, &[][..]),
        };
        self.put(kind, body)
    }

    fn put(&mut self, kind: u8, body: &[u8]) -> std::io::Result<()> {
        const MASKED: u8 = 0x80;
        let mask = random::<4>().ok_or(ErrorKind::Other)?;
        let mut out = vec![LAST_PART | kind];
        match body.len() {
            n @ 0..126 => out.push(MASKED | n as u8),
            n @ 126..0x10000 => {
                out.push(MASKED | 126);
                out.extend((n as u16).to_be_bytes());
            }
            n => {
                out.push(MASKED | 127);
                out.extend((n as u64).to_be_bytes());
            }
        }
        out.extend(mask);
        out.extend(body.iter().zip(mask.iter().cycle()).map(|(b, m)| b ^ m));
        self.pipe.write_all(&out)?;
        self.pipe.flush()
    }

    pub fn read(&mut self) -> Result<Message, Nothing> {
        loop {
            while let Some((kind, is_last, body)) = self.whole_part()? {
                if let Some(message) = self.joined(kind, is_last, body)? {
                    return Ok(message);
                }
            }
            match more(&mut self.pipe, &mut self.came) {
                Ok(1..) => {}
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => return Err(Nothing::Yet),
                _ => return Err(Nothing::Ever),
            }
        }
    }

    fn whole_part(&mut self) -> Result<Option<(u8, bool, Vec<u8>)>, Nothing> {
        let [first, short, ref rest @ ..] = self.came[..] else { return Ok(None) };
        let (len, head) = match short {
            0..126 => (short as u64, 2),
            126 => match rest.first_chunk() { Some(n) => (u16::from_be_bytes(*n) as u64, 4), None => return Ok(None) },
            127 => match rest.first_chunk() { Some(n) => (u64::from_be_bytes(*n), 10), None => return Ok(None) },
            _only_who_connects_hides_its_bytes => return Err(Nothing::Ever),
        };
        let (kind, is_last) = (first & 15, first & LAST_PART != 0);
        let asks_for_what_we_did_not_offer = first & 0x70 != 0;
        let most = match kind {
            PART | TEXT | BYTES => self.longest_message - self.begun.as_ref().map_or(0, |(_, so_far)| so_far.len()),
            CLOSE | PING | PONG if is_last => LONGEST_NOTE,
            _ => return Err(Nothing::Ever),
        };
        if asks_for_what_we_did_not_offer || len > most as u64 {
            return Err(Nothing::Ever);
        }
        let end = head + len as usize;
        if self.came.len() < end {
            return Ok(None);
        }
        let body = self.came[head..end].to_vec();
        self.came.drain(..end);
        Ok(Some((kind, is_last, body)))
    }

    fn joined(&mut self, kind: u8, is_last: bool, body: Vec<u8>) -> Result<Option<Message>, Nothing> {
        match (kind, &mut self.begun) {
            (CLOSE, _) => return Ok(Some(Message::Close)),
            (PONG, _) => return Ok(Some(Message::Pong)),
            (PING, _) => {
                self.put(PONG, &body).map_err(|_| Nothing::Ever)?;
                return Ok(Some(Message::Ping));
            }
            (PART, Some((_, so_far))) => so_far.extend(body),
            (TEXT | BYTES, None) => self.begun = Some((kind, body)),
            _ => return Err(Nothing::Ever),
        }
        if !is_last {
            return Ok(None);
        }
        match self.begun.take() {
            Some((TEXT, all)) => String::from_utf8(all).map(|t| Some(Message::Text(t))).map_err(|_| Nothing::Ever),
            Some((_, all)) => Ok(Some(Message::Bytes(all))),
            None => Ok(None),
        }
    }
}

fn more(pipe: &mut impl Read, came: &mut Vec<u8>) -> std::io::Result<usize> {
    let mut part = [0; 1 << 14];
    loop {
        match pipe.read(&mut part) {
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            r => {
                let n = r?;
                came.extend_from_slice(&part[..n]);
                return Ok(n);
            }
        }
    }
}

fn random<const N: usize>() -> Option<[u8; N]> {
    let mut bytes = [0; N];
    fos_vault::random(&mut bytes).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web;
    use std::{collections::VecDeque, os::unix::net::UnixStream, thread};

    const MOST: usize = 70_000;

    fn pair(answers: impl FnOnce(&mut UnixStream, &web::Request) + Send + 'static) -> Result<Socket<UnixStream>, Refused> {
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        thread::spawn(move || {
            let mut head = vec![];
            while !head.ends_with(b"\r\n\r\n") {
                let mut b = [0];
                theirs.read_exact(&mut b).unwrap();
                head.push(b[0]);
            }
            let asked = web::read(&head[..]).unwrap();
            answers(&mut theirs, &asked);
        });
        Socket::connect(ours, "here", "/way/in?a=b", MOST)
    }

    #[test]
    fn says_and_hears_messages_of_any_length() {
        let mut s = pair(|s, asked| {
            assert_eq!(asked.path, "/way/in?a=b");
            web::accept_socket(&mut *s, asked.websocket_key.as_ref().unwrap()).unwrap();
            while let Some(m) = web::read_text_or_bytes(s, MOST) {
                let back = match m {
                    web::Said::Text(t) => web::text_message(std::str::from_utf8(&t).unwrap()),
                    web::Said::Bytes(b) => web::bytes_message(&b),
                };
                s.write_all(&back).unwrap();
            }
        })
        .unwrap();
        for len in [0, 1, 125, 126, 65_535, 65_536, MOST] {
            for m in [Message::Text("é".repeat(len / 2)), Message::Bytes(vec![0xff; len])] {
                s.send(&m).unwrap();
                assert!(s.read().unwrap() == m, "{len}");
            }
        }
    }

    #[test]
    fn who_does_not_answer_as_it_should_is_refused() {
        let with = |answer: &'static str| pair(move |s, _| s.write_all(answer.as_bytes()).unwrap()).err().unwrap();
        assert_eq!(with("HTTP/1.1 426 Upgrade Required\r\n\r\n"), Refused::With(426));
        for answer in ["", "HTTP/1.1 101 Fine\r\n", "HTTP/1.1 101 Fine\r\n\r\n", "HTTP/1.1 101 Fine\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n", "HTTP/1.1 é\r\n\r\n", "SSH-2.0\r\n\r\n"] {
            assert_eq!(with(answer), Refused::Broken, "{answer}");
        }
        let endless = pair(|s, _| while s.write_all(&[b'a'; 1000]).is_ok() {});
        assert_eq!(endless.err(), Some(Refused::Broken));
    }

    struct Comes {
        in_pieces: VecDeque<Vec<u8>>,
        was_sent: Vec<u8>,
    }
    impl Read for Comes {
        fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
            match self.in_pieces.pop_front() {
                Some(p) if p.is_empty() => Err(ErrorKind::WouldBlock.into()),
                Some(p) => {
                    to[..p.len()].copy_from_slice(&p);
                    Ok(p.len())
                }
                None => Ok(0),
            }
        }
    }
    impl Write for Comes {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.was_sent.extend(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    fn of(in_pieces: impl IntoIterator<Item = Vec<u8>>) -> Socket<Comes> {
        Socket { pipe: Comes { in_pieces: in_pieces.into_iter().collect(), was_sent: vec![] }, came: vec![], begun: None, longest_message: 10 }
    }

    #[test]
    fn nothing_is_lost_while_it_waits_for_the_rest() {
        let all = [&[1, 3][..], b"one", &[0x89, 2], b"hi", &[0x80, 3], b"two", &[0x8a, 0], &[0x82, 1, 7], &[0x88, 0]].concat();
        let mut s = of(all.iter().flat_map(|b| [vec![*b], vec![]]));
        let mut heard = vec![];
        loop {
            match s.read() {
                Err(Nothing::Yet) => {}
                Err(Nothing::Ever) => break,
                Ok(m) => heard.push(m),
            }
        }
        assert_eq!(heard, [Message::Ping, Message::Text("onetwo".into()), Message::Pong, Message::Bytes(vec![7]), Message::Close]);
        let sent = &s.pipe.was_sent;
        assert_eq!((&sent[..2], sent[6] ^ sent[2], sent[7] ^ sent[3]), (&[0x8a, 0x82][..], b'h', b'i'), "an answer says the same as the question");
    }

    #[test]
    fn what_breaks_the_rules_ends_it() {
        for wrong in [
            &[0x81, 0x80, 0, 0, 0, 0][..], &[0xc1, 0], &[0x83, 0], &[0x80, 0], &[0x09, 0], &[0x89, 126, 0, 126], &[1, 0, 0x81, 0], &[0x81, 1, 0xff],
            &[0x82, 11], &[2, 6, 0, 0, 0, 0, 0, 0, 0x80, 5], &[0x82, 127, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff], &[0x82, 126, 1, 0],
        ] {
            let mut s = of([wrong.to_vec(), vec![]]);
            assert_eq!(s.read(), Err(Nothing::Ever), "{wrong:?}");
        }
    }
}
