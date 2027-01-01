use crate::web;
use fos_link::{close, is_one_line, say, Line, Lines, LONGEST_NOTE};
use std::{
    collections::BTreeMap,
    io::{BufReader, Read, Write},
    net::{Shutdown, TcpStream},
    os::unix::net::UnixStream,
    sync::{
        atomic::{AtomicUsize, Ordering::SeqCst},
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

const LONGEST_NOTE_FROM_THE_MACHINE: usize = 64 << 20;
const MOST_BYTES_WAITING_FOR_ONE_BROWSER: usize = 96 << 20;
// WHY: a slow browser only notices that something comes when a message is whole.
const MOST_IN_ONE_MESSAGE: usize = 8 << 10;

struct Browser {
    socket: TcpStream,
    to: Sender<String>,
    bytes_waiting: Arc<AtomicUsize>,
}

#[derive(Default)]
struct There {
    // WHY: until then its firmware would hear us. While a machine restarts it still may for a moment, but a note is only text and does nothing there.
    machine_listens: bool,
    last_number: u32,
    browsers: BTreeMap<u32, Browser>,
}

impl There {
    fn remove(&mut self, who: u32) -> bool {
        self.browsers.remove(&who).map(|b| b.socket.shutdown(Shutdown::Both)).is_some()
    }
    fn send_everyone_away(&mut self) {
        std::mem::take(&mut self.browsers).into_values().for_each(|b| drop(b.socket.shutdown(Shutdown::Both)));
    }
}

// WHY: a computer that sleeps or loses its network doesn't close anything. A browser answers a ping by itself, also for a hidden page.
#[derive(Clone, Copy)]
struct Silence {
    asks_every: Duration,
    is_gone_after: Duration,
}
const SILENCE: Silence = Silence { asks_every: Duration::from_secs(20), is_gone_after: Duration::from_secs(50) };

pub struct Relay {
    silence: Silence,
    wire: Mutex<UnixStream>,
    there: Mutex<There>,
}

impl Relay {
    pub fn start(wire: UnixStream) -> std::io::Result<Arc<Relay>> {
        Relay::with(wire, SILENCE)
    }

    fn with(wire: UnixStream, silence: Silence) -> std::io::Result<Arc<Relay>> {
        let mut from = wire.try_clone()?;
        let relay = Arc::new(Relay { silence, wire: Mutex::new(wire), there: Mutex::default() });
        let r = relay.clone();
        thread::spawn(move || {
            let (mut lines, mut bytes) = (Lines::new(LONGEST_NOTE_FROM_THE_MACHINE), vec![0; 1 << 16]);
            while let Ok(n @ 1..) = from.read(&mut bytes) {
                lines.read(&bytes[..n]).into_iter().for_each(|l| r.hear(l));
            }
            let mut there = r.there.lock().unwrap();
            there.machine_listens = false;
            there.send_everyone_away();
        });
        Ok(relay)
    }

    fn hear(&self, line: Line) {
        let mut there = self.there.lock().unwrap();
        match line {
            Line::Start => {
                there.send_everyone_away();
                there.machine_listens = true;
            }
            Line::Said(who, note) => {
                let Some(b) = there.browsers.get(&who) else { return };
                let too_slow = b.bytes_waiting.fetch_add(note.len(), SeqCst) + note.len() > MOST_BYTES_WAITING_FOR_ONE_BROWSER;
                let taken = !too_slow && String::from_utf8(note).is_ok_and(|note| b.to.send(note).is_ok());
                if !taken {
                    there.remove(who);
                }
            }
            Line::Gone(who) | Line::TooLong(who) => drop(there.remove(who)),
        }
    }

    fn join(&self, s: &TcpStream) -> Option<(u32, Receiver<String>, Arc<AtomicUsize>)> {
        let mut there = self.there.lock().unwrap();
        if !there.machine_listens {
            return None;
        }
        let ((to, from), bytes_waiting) = (channel(), Arc::default());
        there.last_number += 1;
        let who = there.last_number;
        there.browsers.insert(who, Browser { socket: s.try_clone().ok()?, to, bytes_waiting: Arc::clone(&bytes_waiting) });
        Some((who, from, bytes_waiting))
    }

    pub fn serve_until_it_is_gone(&self, s: &TcpStream, packs: bool) {
        if s.set_read_timeout(Some(self.silence.is_gone_after)).is_err() {
            return;
        }
        let Some((who, notes, bytes_waiting)) = self.join(s) else { return };
        thread::scope(|t| {
            t.spawn(move || {
                let (mut to, mut packer) = (s, packs.then(web::Packer::new));
                let mut asks_at = Instant::now() + self.silence.asks_every;
                loop {
                    if Instant::now() >= asks_at {
                        if to.write_all(&web::ping()).is_err() {
                            break;
                        }
                        asks_at = Instant::now() + self.silence.asks_every;
                    }
                    let note = match notes.recv_timeout(asks_at.saturating_duration_since(Instant::now())) {
                        Ok(note) => note,
                        Err(RecvTimeoutError::Timeout) => continue,
                        Err(RecvTimeoutError::Disconnected) => break,
                    };
                    let sent = messages_whose_last_ends_the_line(&note).try_for_each(|p| to.write_all(&packer.as_mut().map_or_else(|| web::text_message(&p), |k| k.text_message(&p))));
                    bytes_waiting.fetch_sub(note.len(), SeqCst);
                    if sent.is_err() {
                        break;
                    }
                }
                let _ = s.shutdown(Shutdown::Both);
            });
            let mut from = BufReader::new(s);
            while let Some(note) = web::read_message(&mut from, LONGEST_NOTE) {
                let speaks_for_others = !is_one_line(&note);
                if speaks_for_others || self.tell(&say(who, &note)).is_err() {
                    break;
                }
            }
            self.there.lock().unwrap().remove(who);
            let _ = self.tell(&close(who));
        });
    }

    fn tell(&self, line: &[u8]) -> std::io::Result<()> {
        self.wire.lock().unwrap().write_all(line)
    }
}

fn messages_whose_last_ends_the_line(note: &str) -> impl Iterator<Item = String> + '_ {
    let mut rest = Some(note);
    std::iter::from_fn(move || {
        let all = rest?;
        let (part, more) = all.split_at(all.floor_char_boundary(MOST_IN_ONE_MESSAGE));
        rest = Some(more).filter(|m| !m.is_empty());
        Some(if rest.is_some() { part.into() } else { format!("{part}\n") })
    })
}

#[cfg(test)]
#[test]
fn a_long_note_comes_in_parts() {
    for note in ["".to_string(), "a".into(), "a".repeat(MOST_IN_ONE_MESSAGE), "a".repeat(MOST_IN_ONE_MESSAGE + 1), format!("a{}", "\u{20ac}".repeat(MOST_IN_ONE_MESSAGE))] {
        let all: Vec<String> = messages_whose_last_ends_the_line(&note).collect();
        assert_eq!(all.concat(), format!("{note}\n"));
        assert!(all.iter().all(|p| p.len() <= MOST_IN_ONE_MESSAGE + 1) && all.iter().filter(|p| p.ends_with('\n')).count() == 1);
    }
}

#[cfg(test)]
#[test]
fn packed_notes_only_say_what_is_new() {
    use miniz_oxide::inflate::stream::{inflate, InflateState};
    use miniz_oxide::{DataFormat, MZFlush};
    let (mut packer, mut browser) = (web::Packer::new(), InflateState::new_boxed(DataFormat::Raw));
    let long: String = (0..9000).map(|n| format!("{n} \u{20ac}")).collect();
    let tick = |n: u32| format!("{{\"at\": {n}, \"event\": \"app_ran\"}}\n");
    let notes = [&*tick(1), &tick(2), "", &long, "\n", &tick(3), &tick(4), &long, &long, &tick(5)];
    let sizes = notes.map(|note| {
        let m = packer.text_message(note);
        let body = &m[match m[1] { 126 => 4, 127 => 10, _ => 2 }..];
        let (mut out, from) = (vec![0; note.len() + 1], [body, &[0, 0, 0xff, 0xff]].concat());
        let n = inflate(&mut browser, &from, &mut out, MZFlush::Sync).bytes_written;
        assert_eq!(std::str::from_utf8(&out[..n]), Ok(note));
        body.len()
    });
    assert!(sizes[1] * 2 < sizes[0] && sizes[3] < long.len() / 2, "{sizes:?}");
    assert!(sizes[6] < 16 && sizes[6] * 2 < sizes[5], "a short one comes with a table of codes: {sizes:?}");
}

#[cfg(test)]
mod made_up {
    use super::*;
    use std::{io::BufRead, net::TcpListener};

    pub struct MadeUpMachine {
        wire: UnixStream,
        heard: BufReader<UnixStream>,
        pub relay: Arc<Relay>,
        browsers: TcpListener,
    }

    impl MadeUpMachine {
        pub fn in_its_firmware() -> MadeUpMachine {
            Self::with(SILENCE)
        }
        pub(super) fn with(silence: Silence) -> MadeUpMachine {
            let (wire, ours) = UnixStream::pair().unwrap();
            wire.set_read_timeout(Some(crate::vm::STUCK)).unwrap();
            let heard = BufReader::new(wire.try_clone().unwrap());
            MadeUpMachine { wire, heard, relay: Relay::with(ours, silence).unwrap(), browsers: TcpListener::bind("127.0.0.1:0").unwrap() }
        }
        pub fn started() -> MadeUpMachine {
            let mut m = Self::in_its_firmware();
            m.starts();
            m
        }
        pub fn starts(&mut self) {
            self.says("BdsDxe: loading\n\nstart\n");
            while !self.relay.there.lock().unwrap().machine_listens {
                thread::sleep(Duration::from_millis(1));
            }
        }
        pub fn says(&mut self, lines: &str) {
            self.wire.write_all(lines.as_bytes()).unwrap();
        }
        pub fn hears(&mut self) -> String {
            let mut l = String::new();
            self.heard.read_line(&mut l).unwrap();
            l
        }
        pub fn browser(&self) -> PretendBrowser {
            let s = TcpStream::connect(self.browsers.local_addr().unwrap()).unwrap();
            s.set_read_timeout(Some(crate::vm::STUCK)).unwrap();
            let (theirs, r) = (self.browsers.accept().unwrap().0, self.relay.clone());
            thread::spawn(move || r.serve_until_it_is_gone(&theirs, false));
            PretendBrowser(s)
        }
        pub fn browser_and_its_number(&mut self) -> (PretendBrowser, String) {
            let b = self.browser();
            b.sends("{\"a\":1}");
            let line = self.hears();
            let number = line.split(' ').next().unwrap().to_string();
            assert_eq!(line, format!("{number} {{\"a\":1}}\n"));
            (b, number)
        }
    }

    pub struct PretendBrowser(TcpStream);

    impl PretendBrowser {
        pub fn sends(&self, text: &str) {
            const MASK_THAT_CHANGES_NOTHING: [u8; 4] = [0; 4];
            let length = match text.len() {
                n @ 0..=125 => vec![0x80 | n as u8],
                n => [&[0x80 | 126][..], &(n as u16).to_be_bytes()].concat(),
            };
            (&self.0).write_all(&[&[0x81][..], &length, &MASK_THAT_CHANGES_NOTHING, text.as_bytes()].concat()).unwrap()
        }
        pub fn gets(&self) -> Option<String> {
            let (mut s, mut head) = (&self.0, [0; 2]);
            if let Err(why) = s.read_exact(&mut head) {
                assert!(why.kind() != std::io::ErrorKind::WouldBlock, "it was neither told anything nor sent away");
                return None;
            }
            let mut length = head[1] as usize;
            if length == 126 {
                let mut more = [0; 2];
                s.read_exact(&mut more).ok()?;
                length = u16::from_be_bytes(more) as usize;
            }
            let mut body = vec![0; length];
            s.read_exact(&mut body).ok()?;
            Some(String::from_utf8(body).unwrap())
        }
    }
}

#[cfg(test)]
#[test]
fn nobody_is_let_in_while_the_firmware_would_hear_them() {
    let mut m = made_up::MadeUpMachine::in_its_firmware();
    assert_eq!(m.browser().gets(), None);
    m.starts();
    let _is_the_first_that_it_hears_of = m.browser_and_its_number();
}

#[cfg(test)]
#[test]
fn browsers_only_get_and_say_their_own() {
    let mut m = made_up::MadeUpMachine::started();
    let ((a, a_is), (b, b_is)) = (m.browser_and_its_number(), m.browser_and_its_number());
    assert_ne!(a_is, b_is);
    m.says(&format!("{a_is} for a\n{b_is} for b\n99 for nobody\n"));
    assert_eq!((a.gets(), b.gets()), (Some("for a\n".into()), Some("for b\n".into())));
    a.sends(&format!("x\n{b_is} y"));
    assert_eq!((m.hears(), a.gets()), (format!("{a_is}\n"), None), "someone who speaks for another isn't sent away, or the machine hears them");
    m.says(&format!("{b_is} the last\n"));
    assert_eq!(b.gets(), Some("the last\n".into()));
}

#[cfg(test)]
#[test]
fn a_machine_that_starts_again_knows_nobody() {
    let mut m = made_up::MadeUpMachine::started();
    let (b, b_is) = m.browser_and_its_number();
    m.says(&format!("{b_is} half a no\nstart\n"));
    while b.gets().is_some() {}
    assert!(m.relay.there.lock().unwrap().browsers.is_empty());
}

#[cfg(test)]
#[test]
fn whoever_still_reads_a_long_note_is_not_gone() {
    use fos_web::{Event, Tab};
    const GONE_AFTER: Duration = Duration::from_millis(1500);
    let mut m = made_up::MadeUpMachine::with(Silence { asks_every: Duration::from_millis(500), is_gone_after: GONE_AFTER });
    m.starts();
    let b = m.browser();
    let mut tab = Tab::<fos_sim::disk::SimDisk>::of_a_machine_on_another_computer("slow".into(), None, fos_sim::spaces());
    let (mut up, mut said) = (0, 0);
    let mut step = |tab: &mut Tab<_>, ms: u64| {
        up += ms;
        tab.step(up, up).unwrap();
        for note in tab.notes_for_other_tabs() {
            b.sends(&fos_json::to_string(&note));
            said += 1;
        }
        said
    };
    step(&mut tab, 1);
    let hello = m.hears();
    let who = hello.split(' ').next().unwrap();
    m.says(&format!("{who} {}\n", "x".repeat(40 * MOST_IN_ONE_MESSAGE)));
    let (began, mut parts) = (Instant::now(), 0);
    const A_SECOND_HERE_IS_SO_MANY_IN_THE_PAGE: u32 = 33;
    while began.elapsed() < GONE_AFTER * 3 {
        let part = b.gets().expect("it was sent away while it still read");
        if part.is_empty() {
            continue;
        }
        parts += 1;
        tab.event(0, Event::PartOfALongNoteCame, b"").unwrap();
        thread::sleep(Duration::from_millis(150));
        step(&mut tab, 150 * A_SECOND_HERE_IS_SO_MANY_IN_THE_PAGE as u64);
    }
    assert!(parts > 20 && m.hears().contains("\"got\""));
}

#[cfg(test)]
#[test]
fn whoever_no_longer_answers_is_gone() {
    let mut m = made_up::MadeUpMachine::with(Silence { asks_every: Duration::from_millis(50), is_gone_after: Duration::from_secs(1) });
    m.starts();
    let (b, b_is) = m.browser_and_its_number();
    let was_asked = b.gets();
    assert_eq!(was_asked, Some(String::new()));
    assert_eq!(m.hears(), format!("{b_is}\n"));
    while b.gets().is_some() {}
}
