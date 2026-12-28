//! The machine's screen in a browser, for when this computer has no display,
//! as over SSH. The address holds a random key, since anyone who has it can type.
//!
//! Frames are read straight from the machine's memory, and only what changed is
//! sent, over one WebSocket that also carries the input.
use crate::{
    picture::Encoder,
    t3::{Page, T3},
    vm::{Machine, Picture, Qmp},
    web,
};
use fos_json::{json, Value};
use std::{
    collections::VecDeque,
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream, UdpSocket},
    os::unix::fs::{FileExt, OpenOptionsExt},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

const PAGE: &str = include_str!("viewer.html");
const PORT: u16 = 8008;
/// Frames on their way at once, and bytes. Distant browsers need several frames
/// to stay smooth, while more bytes would only add delay on a slow connection.
const IN_FLIGHT: usize = 8;
const BYTES_IN_FLIGHT: usize = 48 << 10;
/// Most input the machine's keyboard and mouse queues surely hold.
const BURST: usize = 24;

struct Viewer {
    qmp: Qmp,
    key: String,
    memory: Arc<fs::File>,
    picture: Arc<Mutex<Option<Picture>>>,
    /// Where we last put the pointer.
    mouse: Mutex<Option<(i32, i32)>>,
    /// To ask for a pairing link in the page, where the machine can't see it.
    t3: Arc<T3>,
}

/// Start serving, and return the address to open. With a `port`, that address
/// stays the same, and only this computer can reach it: what passes it on to
/// others decides who they are.
pub fn start(m: &Machine, port: Option<u16>) -> std::io::Result<String> {
    let (listener, host, key) = match port {
        Some(port) => (TcpListener::bind(("127.0.0.1", port))?, "localhost".into(), kept_key(&m.dir.join("viewer-key"))?),
        None => (TcpListener::bind(("0.0.0.0", PORT)).or_else(|_| TcpListener::bind("0.0.0.0:0"))?, host(), new_key()?),
    };
    let address = format!("http://{host}:{}/{key}/", listener.local_addr()?.port());
    let v = Arc::new(Viewer {
        qmp: m.qmp.clone().expect("machine is on"),
        key,
        memory: m.memory.clone().expect("memory is shared"),
        picture: m.picture.clone(),
        mouse: Mutex::new(None),
        t3: m.outside.t3.clone(),
    });
    thread::spawn(move || {
        for s in listener.incoming().flatten() {
            let v = v.clone();
            thread::spawn(move || v.serve(s));
        }
    });
    Ok(address)
}

fn new_key() -> std::io::Result<String> {
    let mut random = [0u8; 12];
    fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
    Ok(random.iter().map(|b| format!("{b:02x}")).collect())
}

/// The key in this file, which gets a new one if it has none.
fn kept_key(file: &Path) -> std::io::Result<String> {
    if let Some(key) = fs::read_to_string(file).ok().filter(|k| k.len() == 24 && k.bytes().all(|b| b.is_ascii_hexdigit())) {
        return Ok(key);
    }
    let key = new_key()?;
    let _ = fs::remove_file(file);
    fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(file)?.write_all(key.as_bytes())?;
    Ok(key)
}

/// The address the user reached this computer by, or else its main one.
fn host() -> String {
    let ssh = std::env::var("SSH_CONNECTION").ok().and_then(|c| c.split(' ').nth(2).map(String::from));
    // Connecting a UDP socket sends nothing. It only picks a route.
    let main = || {
        let s = UdpSocket::bind("0.0.0.0:0").ok()?;
        s.connect("192.0.2.1:9").ok()?;
        Some(s.local_addr().ok()?.ip().to_string())
    };
    match ssh.or_else(main) {
        Some(ip) if ip.contains(':') => format!("[{ip}]"),
        Some(ip) => ip,
        None => "localhost".into(),
    }
}

impl Viewer {
    fn serve(&self, s: TcpStream) {
        let _ = s.set_nodelay(true);
        let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
        let Some(r) = web::read(&s) else { return };
        let Some(rest) = r.path.strip_prefix('/').and_then(|p| p.strip_prefix(self.key.as_str())) else {
            return web::answer(&s, "404 Not Found", "text/plain", b"Use the whole address, including its last part.");
        };
        match (rest, &r.websocket) {
            ("/", _) => web::answer(&s, "200 OK", "text/html; charset=utf-8", PAGE.as_bytes()),
            ("/live", Some(key)) => {
                let _ = s.set_read_timeout(None);
                if web::accept_socket(&s, key).is_ok() {
                    self.live(&s);
                }
            }
            _ => web::answer(&s, "404 Not Found", "text/plain", b""),
        }
    }

    /// One browser: frames go out on one thread while input comes in on this one.
    fn live(&self, s: &TcpStream) {
        // It may be a new visitor or a restarted machine, so find the pointer again.
        *self.mouse.lock().unwrap() = None;
        let (closed, waiting) = (AtomicBool::new(false), Mutex::new(VecDeque::new()));
        // What to tell the page about computers with T3 Code.
        let news: Mutex<Vec<Value>> = Mutex::default();
        thread::scope(|t| {
            t.spawn(|| {
                self.send_frames(s, &closed, &waiting, &news, self.t3.page());
                let _ = s.shutdown(std::net::Shutdown::Both);
            });
            let mut from = std::io::BufReader::new(s);
            while let Some(m) = web::read_message(&mut from) {
                // An empty message says that a frame has been drawn.
                if m.is_empty() {
                    waiting.lock().unwrap().pop_front();
                } else if let Ok(events) = fos_json::from_slice::<Vec<Value>>(&m) {
                    self.input(&events);
                } else if let Ok(v) = fos_json::from_slice::<Value>(&m) {
                    // It asks another computer, which can take a while.
                    let news = &news;
                    t.spawn(move || {
                        let computers = || self.t3.computers().unwrap_or_default();
                        if v["link"].is_null() && v["forget"].is_null() {
                            return news.lock().unwrap().push(json!({"ask": true, "computers": computers()}));
                        }
                        let (said, bad) = match self.t3.change(&v) { Ok(said) => (said, false), Err(why) => (why, true) };
                        news.lock().unwrap().push(json!({"said": said, "bad": bad, "computers": computers()}));
                    });
                }
            }
            closed.store(true, SeqCst);
        });
    }

    fn send_frames(&self, mut s: &TcpStream, closed: &AtomicBool, waiting: &Mutex<VecDeque<usize>>, news: &Mutex<Vec<Value>>, mut page: Page) {
        let mut encoder = Encoder::default();
        let mut last = None;
        let mut shown = vec![];
        let mut frame = vec![];
        let mut texts = vec![];
        while !closed.load(SeqCst) {
            let mut tell = std::mem::take(&mut *news.lock().unwrap());
            if page.wanted() {
                tell.push(json!({"ask": true, "computers": self.t3.computers().unwrap_or_default()}));
            }
            for v in tell {
                if s.write_all(&web::text(&v.to_string())).is_err() {
                    return;
                }
            }
            let picture = *self.picture.lock().unwrap();
            let state = picture.map(|p| (p, self.count(&p)));
            let ready = state != last && {
                let w = waiting.lock().unwrap();
                w.len() < 2 || w.len() < IN_FLIGHT && w.iter().sum::<usize>() < BYTES_IN_FLIGHT
            };
            if let (true, Some((p, count))) = (ready, state) {
                if self.read_frame(&p, count, &mut frame, &mut texts) {
                    last = state;
                    if texts != shown {
                        shown.clone_from(&texts);
                        if s.write_all(&web::text(&json!(texts).to_string())).is_err() {
                            return;
                        }
                    }
                    if let Some(m) = encoder.encode(p.width, p.height, &frame) {
                        waiting.lock().unwrap().push_back(m.len());
                        if s.write_all(&web::message(&m)).is_err() {
                            return;
                        }
                    }
                    continue;
                }
            }
            thread::sleep(Duration::from_micros(500));
        }
    }

    fn count(&self, p: &Picture) -> u64 {
        let mut b = [0; 8];
        let _ = self.memory.read_exact_at(&mut b, p.count);
        u64::from_le_bytes(b)
    }

    /// Copy a finished frame, and where it has texts to type in. False if the machine was
    /// drawing in the meantime.
    fn read_frame(&self, p: &Picture, count: u64, frame: &mut Vec<u8>, texts: &mut Vec<[u16; 4]>) -> bool {
        frame.resize(p.width * p.height * 4, 0);
        *texts = p.read_texts(&self.memory);
        count % 2 == 0 && self.memory.read_exact_at(frame, p.pixels).is_ok() && self.count(p) == count
    }

    fn input(&self, events: &[Value]) {
        let button = |b: &str, down: bool| json!({"type": "btn", "data": {"button": b, "down": down}});
        let mut out = vec![];
        for e in events {
            if let Some(keys) = e["keys"].as_array() {
                let key = |k: &Value, down: bool| {
                    json!({"type": "key", "data": {"down": down, "key": {"type": "qcode", "data": k}}})
                };
                out.extend(keys.iter().map(|k| key(k, true)));
                out.extend(keys.iter().rev().map(|k| key(k, false)));
            }
            if let Some(n) = e["wheel"].as_i64() {
                let b = if n > 0 { "wheel-down" } else { "wheel-up" };
                for _ in 0..n.unsigned_abs().min(20) {
                    out.extend([button(b, true), button(b, false)]);
                }
            }
            if let (Some(x), Some(y), Some(down)) = (e["x"].as_i64(), e["y"].as_i64(), e["down"].as_bool()) {
                self.push(&mut out);
                self.point((x.clamp(0, 4000) as i32, y.clamp(0, 4000) as i32));
                out.push(button("left", down));
            }
            if out.len() >= BURST {
                self.push(&mut out);
                thread::sleep(Duration::from_millis(8));
            }
        }
        self.push(&mut out);
    }

    fn push(&self, events: &mut Vec<Value>) {
        if !events.is_empty() {
            let _ = self.qmp.call("input-send-event", json!({"events": std::mem::take(events)}));
        }
    }

    /// Put the machine's pointer somewhere. The browser draws its own, so this
    /// only matters for clicks.
    fn point(&self, to: (i32, i32)) {
        // The mouse tells at most 127 pixels at a time and keeps only a few such reports, so what
        // is further has to go in steps. Otherwise the press comes before the pointer is there.
        let shift = |dx: i32, dy: i32| {
            let axis = |a: &str, v: i32| json!({"type": "rel", "data": {"axis": a, "value": v}});
            let steps = (dx.abs().max(dy.abs()) + 249) / 250;
            for i in 0..steps {
                let part = |d: i32| d * (i + 1) / steps - d * i / steps;
                self.push(&mut vec![axis("x", part(dx)), axis("y", part(dy))]);
                thread::sleep(Duration::from_millis(8));
            }
        };
        let mut at = self.mouse.lock().unwrap();
        // The mouse only reports movement, so find a known place first: the corner.
        let from = at.unwrap_or_else(|| {
            shift(-4000, -4000);
            (0, 0)
        });
        if from != to {
            shift(to.0 - from.0, to.1 - from.1);
        }
        *at = Some(to);
    }
}

#[cfg(test)]
#[test]
fn an_address_that_stays_is_still_secret() {
    use std::os::unix::fs::PermissionsExt;
    let file = std::env::temp_dir().join(format!("fos-viewer-{}", std::process::id()));
    let _ = fs::remove_file(&file);
    let key = kept_key(&file).unwrap();
    assert_eq!(key.len(), 24);
    assert_eq!(kept_key(&file).unwrap(), key);
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    // Half a key, as after a power cut, would be easy to guess.
    for broken in ["", "ab", "/../../../../../../../../"] {
        fs::write(&file, broken).unwrap();
        assert_eq!(kept_key(&file).unwrap().len(), 24);
        assert_ne!(fs::read_to_string(&file).unwrap(), broken);
    }
    fs::remove_file(&file).unwrap();
}
