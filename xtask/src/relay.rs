//! Passes notes on between the machine's wire and the browsers that follow it, as
//! `link` describes. Each browser has a WebSocket of its own here, and a number on the wire.
use crate::web;
use fos_link::{close, is_one_line, say, Line, Lines, LONGEST_NOTE};
use std::{
    collections::BTreeMap,
    io::{BufReader, Read, Write},
    net::{Shutdown, TcpStream},
    os::unix::net::UnixStream,
    sync::{
        atomic::{AtomicUsize, Ordering::SeqCst},
        mpsc::{channel, Receiver, Sender},
        Arc, Mutex,
    },
    thread,
};

/// The longest note from the machine: its whole state.
const MOST_FROM_MACHINE: usize = 64 << 20;
/// What can wait for a browser that is too slow. After that it has to join again.
const MOST_WAITING: usize = 96 << 20;
/// The most in one message, so that a slow browser notices that something comes.
const PART: usize = 32 << 10;

struct Browser {
    socket: TcpStream,
    to: Sender<String>,
    /// How many bytes it hasn't got yet.
    waiting: Arc<AtomicUsize>,
}

#[derive(Default)]
struct There {
    /// The machine can hear us. Before that, its firmware would, as it may for a moment when the machine restarts. A note is only text, so it does nothing there.
    started: bool,
    last: u32,
    browsers: BTreeMap<u32, Browser>,
}

impl There {
    fn remove(&mut self, who: u32) -> bool {
        self.browsers.remove(&who).map(|b| b.socket.shutdown(Shutdown::Both)).is_some()
    }
    fn clear(&mut self) {
        std::mem::take(&mut self.browsers).into_values().for_each(|b| drop(b.socket.shutdown(Shutdown::Both)));
    }
}

pub struct Relay {
    wire: Mutex<UnixStream>,
    there: Mutex<There>,
}

impl Relay {
    pub fn start(wire: UnixStream) -> std::io::Result<Arc<Relay>> {
        let mut from = wire.try_clone()?;
        let relay = Arc::new(Relay { wire: Mutex::new(wire), there: Mutex::default() });
        let r = relay.clone();
        thread::spawn(move || {
            let (mut lines, mut bytes) = (Lines::new(MOST_FROM_MACHINE), vec![0; 1 << 16]);
            while let Ok(n @ 1..) = from.read(&mut bytes) {
                lines.read(&bytes[..n]).into_iter().for_each(|l| r.hear(l));
            }
            let mut there = r.there.lock().unwrap();
            there.started = false;
            there.clear();
        });
        Ok(relay)
    }

    /// The machine says something.
    fn hear(&self, line: Line) {
        let mut there = self.there.lock().unwrap();
        match line {
            // It knows nobody anymore.
            Line::Start => {
                there.clear();
                there.started = true;
            }
            Line::Said(who, note) => {
                let Some(b) = there.browsers.get(&who) else { return };
                let slow = b.waiting.fetch_add(note.len(), SeqCst) + note.len() > MOST_WAITING;
                let taken = !slow && String::from_utf8(note).is_ok_and(|note| b.to.send(note).is_ok());
                if !taken {
                    there.remove(who);
                }
            }
            Line::Gone(who) | Line::TooLong(who) => drop(there.remove(who)),
        }
    }

    fn join(&self, s: &TcpStream) -> Option<(u32, Receiver<String>, Arc<AtomicUsize>)> {
        let mut there = self.there.lock().unwrap();
        if !there.started {
            return None;
        }
        let ((to, from), waiting) = (channel(), Arc::default());
        there.last += 1;
        let who = there.last;
        there.browsers.insert(who, Browser { socket: s.try_clone().ok()?, to, waiting: Arc::clone(&waiting) });
        Some((who, from, waiting))
    }

    /// One browser, until it's gone. Without a machine that listens, it has to try again.
    pub fn serve(&self, s: &TcpStream, packs: bool) {
        let Some((who, notes, waiting)) = self.join(s) else { return };
        thread::scope(|t| {
            t.spawn(|| {
                let (mut to, mut packer) = (s, packs.then(web::Packer::new));
                for note in notes {
                    let sent = parts(&note).try_for_each(|p| to.write_all(&packer.as_mut().map_or_else(|| web::text(&p), |k| k.text(&p))));
                    waiting.fetch_sub(note.len(), SeqCst);
                    if sent.is_err() {
                        break;
                    }
                }
                let _ = s.shutdown(Shutdown::Both);
            });
            let mut from = BufReader::new(s);
            while let Some(note) = web::read_message(&mut from, LONGEST_NOTE) {
                // More than one line would be someone who speaks for others.
                if !is_one_line(&note) || self.tell(&say(who, &note)).is_err() {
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

/// A note as messages. The last one ends with a new line, which is never in a note.
fn parts(note: &str) -> impl Iterator<Item = String> + '_ {
    let mut rest = Some(note);
    std::iter::from_fn(move || {
        let all = rest?;
        let (part, more) = all.split_at(all.floor_char_boundary(PART));
        rest = Some(more).filter(|m| !m.is_empty());
        Some(if rest.is_some() { part.into() } else { format!("{part}\n") })
    })
}

#[cfg(test)]
#[test]
fn a_long_note_comes_in_parts() {
    for note in ["".to_string(), "a".into(), "a".repeat(PART), "a".repeat(PART + 1), format!("a{}", "\u{20ac}".repeat(PART))] {
        let all: Vec<String> = parts(&note).collect();
        assert_eq!(all.concat(), format!("{note}\n"));
        assert!(all.iter().all(|p| p.len() <= PART + 1) && all.iter().filter(|p| p.ends_with('\n')).count() == 1);
    }
}

#[cfg(test)]
#[test]
fn packed_notes_only_say_what_is_new() {
    use miniz_oxide::inflate::stream::{inflate, InflateState};
    use miniz_oxide::{DataFormat, MZFlush};
    let (mut packer, mut browser) = (web::Packer::new(), InflateState::new_boxed(DataFormat::Raw));
    let long: String = (0..9000).map(|n| format!("{n} \u{20ac}")).collect();
    let notes = ["{\"at\": 1, \"event\": \"app_ran\"}\n", "{\"at\": 2, \"event\": \"app_ran\"}\n", "", &long, "\n"];
    let sizes = notes.map(|note| {
        let m = packer.text(note);
        let body = &m[match m[1] { 126 => 4, 127 => 10, _ => 2 }..];
        let (mut out, from) = (vec![0; note.len() + 1], [body, &[0, 0, 0xff, 0xff]].concat());
        let n = inflate(&mut browser, &from, &mut out, MZFlush::Sync).bytes_written;
        assert_eq!(std::str::from_utf8(&out[..n]), Ok(note));
        body.len()
    });
    assert!(sizes[1] * 2 < sizes[0] && sizes[3] < long.len() / 2, "{sizes:?}");
}

/// With a made-up machine at the other end of the wire.
#[cfg(test)]
#[test]
fn browsers_only_get_and_say_their_own() {
    use std::{io::BufRead, net::TcpListener, time::Duration};
    let (machine, ours) = UnixStream::pair().unwrap();
    machine.set_read_timeout(Some(crate::vm::STUCK)).unwrap();
    let relay = Relay::start(ours).unwrap();
    let mut heard = BufReader::new(machine.try_clone().unwrap());
    let mut line = || {
        let mut l = String::new();
        heard.read_line(&mut l).unwrap();
        l
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let browser = || {
        let s = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        s.set_read_timeout(Some(crate::vm::STUCK)).unwrap();
        let (theirs, r) = (listener.accept().unwrap().0, relay.clone());
        thread::spawn(move || r.serve(&theirs, false));
        s
    };
    // As a browser sends it, with a mask that changes nothing.
    let send = |mut s: &TcpStream, text: &str| s.write_all(&[&[0x81, 0x80 | text.len() as u8, 0, 0, 0, 0], text.as_bytes()].concat()).unwrap();
    let get = |mut s: &TcpStream| {
        let mut head = [0; 2];
        s.read_exact(&mut head).ok()?;
        let mut body = vec![0; head[1] as usize];
        s.read_exact(&mut body).ok()?;
        Some(String::from_utf8(body).unwrap())
    };

    // Before the machine is there, nothing goes to its firmware.
    assert_eq!(get(&browser()), None);
    (&machine).write_all(b"BdsDxe: loading\n\nstart\n").unwrap();
    while !relay.there.lock().unwrap().started {
        thread::sleep(Duration::from_millis(1));
    }
    let (a, b) = (browser(), browser());
    // Which of them was first isn't sure.
    send(&a, "{\"a\":1}");
    let first = line();
    let a_is = first.split(' ').next().unwrap().to_string();
    assert_eq!(first, format!("{a_is} {{\"a\":1}}\n"));
    send(&b, "b");
    let b_is = line().split(' ').next().unwrap().to_string();
    assert_ne!(a_is, b_is);
    (&machine).write_all(format!("{a_is} for a\n{b_is} for b\n99 for nobody\n").as_bytes()).unwrap();
    assert_eq!((get(&a), get(&b)), (Some("for a\n".into()), Some("for b\n".into())));
    // Someone who speaks for another is sent away, and the machine only hears that.
    send(&a, &format!("x\n{b_is} y"));
    assert_eq!((line(), get(&a)), (format!("{a_is}\n"), None));
    // A machine that starts again knows nobody.
    (&machine).write_all(format!("{b_is} the last\n").as_bytes()).unwrap();
    assert_eq!(get(&b), Some("the last\n".into()));
    (&machine).write_all(format!("{b_is} half a no\nstart\n").as_bytes()).unwrap();
    while get(&b).is_some() {}
    assert!(relay.there.lock().unwrap().browsers.is_empty());
}
