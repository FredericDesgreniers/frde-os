//! The machine in a browser, for when this computer has no display, as over SSH.
//! The address holds a random key, since anyone who has it can use the machine.
//!
//! The browser draws the screen itself, from what the machine tells it through `relay`.
//! At `/screen` it gets pictures of the machine's own screen instead, which also shows
//! what is wrong when the machine doesn't start. Those frames are read straight from the machine's memory, and only what changed is
//! sent, over one WebSocket that also carries the input.
use crate::{
    picture::Encoder,
    relay::Relay,
    site::Page,
    t3::T3,
    vm::{Machine, Picture, Qmp},
    web::{self, Said},
};
use fos_json::{json, Value};
use fos_t3::trust;
use std::{
    collections::VecDeque,
    fs,
    io::{Read, Write},
    net::{IpAddr, TcpListener, TcpStream, UdpSocket},
    os::unix::fs::{FileExt, OpenOptionsExt},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

const SCREEN: &str = include_str!("viewer.html");
/// Asks for a link to connect a computer, in every page that shows the machine. It's drawn there
/// because the link is a key, which the machine never sees.
const PAIRING: &str = include_str!("pairing.html");
/// Asks the person for their passkey. Only next to the page that draws the machine by itself, since pictures of its screen can't ask for it.
const APPROVALS: &str = include_str!("approvals.html");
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
    page: Page,
    relay: Arc<Relay>,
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
pub fn start(m: &Machine, page: Page, port: Option<u16>) -> std::io::Result<String> {
    let (listener, host, key) = match port {
        Some(port) => (TcpListener::bind(("127.0.0.1", port))?, "localhost".into(), kept_key(&m.dir.join("viewer-key"))?),
        None => (TcpListener::bind(("0.0.0.0", PORT)).or_else(|_| TcpListener::bind("0.0.0.0:0"))?, host(), new_key()?),
    };
    let address = format!("http://{host}:{}/{key}/", listener.local_addr()?.port());
    let v = Arc::new(Viewer {
        qmp: m.qmp.clone().expect("machine is on"),
        key,
        page,
        relay: Relay::start(m.wire.as_ref().expect("machine is on").try_clone()?)?,
        memory: m.memory.clone().expect("memory is shared"),
        picture: m.picture.clone(),
        mouse: Mutex::new(None),
        t3: m.outside.t3.clone(),
    });
    thread::spawn(move || {
        for s in listener.incoming().flatten() {
            let v = v.clone();
            let Ok(from) = s.peer_addr() else { continue };
            thread::spawn(move || v.serve(s, from.ip()));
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

/// What is in a file, in as many messages as the page likes. Nothing if there's more or less than it said.
/// What the page tells meanwhile, such as a pairing link, is no part of that: it's for `told`.
fn read_file(from: &mut impl Read, size: usize, told: impl Fn(&[u8])) -> Option<Vec<u8>> {
    let mut all = vec![];
    while all.len() < size {
        let part = match web::read_any(from, 1 << 16)? {
            Said::Bytes(part) => part,
            Said::Text(m) => {
                told(&m);
                continue;
            }
        };
        if part.is_empty() || part.len() > size - all.len() {
            return None;
        }
        all.extend(part);
    }
    Some(all)
}

fn with_pairing(page: &str) -> String {
    page.replace("</html>", &format!("{PAIRING}</html>"))
}

/// The page that draws the machine by itself, with all that is asked next to it.
pub fn with_sheets(page: &str) -> String {
    with_pairing(page).replace("</html>", &format!("{APPROVALS}</html>"))
}

impl Viewer {
    fn serve(&self, s: TcpStream, from: IpAddr) {
        let _ = s.set_nodelay(true);
        let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
        let Some(r) = web::read(&s) else { return };
        let Some(rest) = r.path.strip_prefix('/').and_then(|p| p.strip_prefix(self.key.as_str())) else {
            return web::answer(&s, "404 Not Found", "text/plain", b"Use the whole address, including its last part.");
        };
        let (rest, version) = rest.split_once("?v=").unwrap_or((rest, ""));
        match (rest, &r.websocket) {
            ("/", _) => web::answer(&s, "200 OK", "text/html; charset=utf-8", self.page.html.as_bytes()),
            ("/worker.js", _) => web::answer(&s, "200 OK", "text/javascript", self.page.worker.as_bytes()),
            // Its address changes with it, so browsers can keep it.
            ("/os.bin", _) => web::answer_with(&s, "200 OK", "application/wasm", "Content-Encoding: gzip\r\nCache-Control: private, max-age=31536000, immutable", &self.page.program),
            ("/link", Some(key)) => {
                let _ = s.set_read_timeout(None);
                if web::accept_socket(&s, key).is_err() {
                    return;
                }
                if version == self.page.version {
                    self.relay.serve(&s);
                } else {
                    // A page from another version could take what the machine says for something else.
                    let _ = (&s).write_all(&web::text("old"));
                }
            }
            // Only for whoever has the key, as everything here. The browser takes it for bytes and never for a page.
            ("/picture", None) => {
                let (status, file) = crate::pictures::answer(&self.t3, &r.body);
                web::answer_with(&s, status, "application/octet-stream", "Cache-Control: no-store\r\nX-Content-Type-Options: nosniff", &file);
            }
            ("/screen", _) => web::answer(&s, "200 OK", "text/html; charset=utf-8", with_pairing(SCREEN).as_bytes()),
            ("/pairing", Some(key)) => {
                let _ = s.set_read_timeout(None);
                if web::accept_socket(&s, key).is_ok() {
                    // A pairing link is a key, and this page isn't encrypted. So it may only be asked for where nobody can read along.
                    self.pairing(&s, trust::may_reach(false, from));
                }
            }
            ("/live", Some(key)) => {
                let _ = s.set_read_timeout(None);
                if web::accept_socket(&s, key).is_ok() {
                    self.live(&s);
                }
            }
            _ => web::answer(&s, "404 Not Found", "text/plain", b""),
        }
    }

    /// What a page tells and asks about computers with T3 Code, and files for a message there.
    fn pairing(&self, s: &TcpStream, private: bool) {
        let news: Mutex<Vec<Value>> = Mutex::new(vec![json!({"private": private})]);
        let closed = AtomicBool::new(false);
        let computers = || self.t3.computers().unwrap_or_default();
        thread::scope(|t| {
            t.spawn(|| {
                let mut to = s;
                let mut page = self.t3.page(private);
                while !closed.load(SeqCst) {
                    let mut tell = std::mem::take(&mut *news.lock().unwrap());
                    if page.wanted() {
                        tell.push(json!({"ask": true, "computers": computers()}));
                    }
                    if page.files_wanted() {
                        tell.push(json!({"choose": true}));
                    }
                    if tell.iter().any(|v| to.write_all(&web::text(&v.to_string())).is_err()) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                let _ = s.shutdown(std::net::Shutdown::Both);
            });
            let mut from = std::io::BufReader::new(s);
            let object = |m: &[u8]| fos_json::from_slice::<Value>(m).ok().filter(Value::is_object);
            let told = |v: Value| {
                if !private {
                    return;
                }
                // It asks another computer, which can take a while.
                let (news, computers) = (&news, &computers);
                t.spawn(move || {
                    if v["link"].is_null() && v["forget"].is_null() {
                        return news.lock().unwrap().push(json!({"ask": true, "computers": computers()}));
                    }
                    let (said, bad) = match self.t3.change(&v) { Ok(said) => (said, false), Err(why) => (why, true) };
                    news.lock().unwrap().push(json!({"said": said, "bad": bad, "computers": computers()}));
                });
            };
            while let Some(m) = web::read_any(&mut from, 1 << 16) {
                // Bytes are what is left of a file that went wrong.
                let Said::Text(m) = m else { continue };
                let Some(v) = object(&m) else { continue };
                // A file is no more secret than the screen, which this page shows as well.
                if v["file"].is_object() {
                    let done = self.t3.add(&v["file"], |size| {
                        news.lock().unwrap().push(json!({"send": true}));
                        read_file(&mut from, size, |m| object(m).into_iter().for_each(told))
                    });
                    news.lock().unwrap().push(json!({"added": done.is_ok(), "why": done.err()}));
                    continue;
                }
                told(v);
            }
            closed.store(true, SeqCst);
        });
    }

    /// One browser: frames go out on one thread while input comes in on this one.
    fn live(&self, s: &TcpStream) {
        // It may be a new visitor or a restarted machine, so find the pointer again.
        *self.mouse.lock().unwrap() = None;
        let (closed, waiting) = (AtomicBool::new(false), Mutex::new(VecDeque::new()));
        thread::scope(|t| {
            t.spawn(|| {
                self.send_frames(s, &closed, &waiting);
                let _ = s.shutdown(std::net::Shutdown::Both);
            });
            let mut from = std::io::BufReader::new(s);
            while let Some(m) = web::read_message(&mut from, 1 << 16) {
                // An empty message says that a frame has been drawn.
                if m.is_empty() {
                    waiting.lock().unwrap().pop_front();
                } else if let Ok(events) = fos_json::from_slice::<Vec<Value>>(&m) {
                    self.input(&events);
                }
            }
            closed.store(true, SeqCst);
        });
    }

    fn send_frames(&self, mut s: &TcpStream, closed: &AtomicBool, waiting: &Mutex<VecDeque<usize>>) {
        let mut encoder = Encoder::default();
        let mut last = None;
        let mut shown = vec![];
        let mut frame = vec![];
        let mut texts = vec![];
        while !closed.load(SeqCst) {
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

/// What decides in the page whether a text holds a pairing link, run by our own interpreter.
#[cfg(test)]
#[test]
fn links_are_noticed() {
    struct Nothing;
    impl fos_app::Host for Nothing {
        fn spent(&self, _: u64) {}
        fn now(&self) -> u64 { 0 }
        fn read(&self, _: &str) -> Option<String> { None }
        fn files(&self) -> Vec<String> { vec![] }
    }
    let code = PAIRING.split("// <links>").nth(1).unwrap();
    let find = |text: &str| {
        let code = format!("{code}\nlet found = findLink({}); function view() {{ return [] }}", json!(text));
        let (app, _) = fos_app::App::start(&code, &json!({}), &Nothing).unwrap();
        app.vars["found"].as_str().unwrap().to_string()
    };
    let links = [
        "http://127.0.0.1:3773/pair#token=ABC", "https://box.example/pair?token=A%20B", "https://box.example/#token=X", "HTTPS://BOX.EXAMPLE/pair#token=X",
        "https://app.t3.codes/pair?host=https%3A%2F%2Fbox.example%2F#token=X", "t3code://pair?pairingUrl=http%3A%2F%2F100.64.3.4%3A3773%2Fpair%23token%3DX",
    ];
    for link in links {
        for (before, after) in [("", ""), ("Pairing URL: ", ""), ("one\ntwo ", "\nthree"), (" ", " \n"), ("(", "")] {
            assert!(find(&format!("{before}{link}{after}")).ends_with(link), "{before}{link}{after}");
        }
    }
    for text in ["", "hello", "https://frde.me/os", "a pair of tokens", "token=5", "https://box.example/pair", "https://box.example/list?page=2#top"] {
        assert_eq!(find(text), "", "{text}");
    }
}

/// The page over a real socket: who could be overheard is never asked for a link, and one from there isn't used.
#[cfg(test)]
#[test]
fn links_only_from_where_nobody_reads_along() {
    let file = std::env::temp_dir().join(format!("fos-viewer-link-{}", std::process::id()));
    let memory = std::env::temp_dir().join(format!("fos-viewer-memory-{}", std::process::id()));
    let t3 = Arc::new(T3::default());
    t3.paired_in(file.clone());
    let v = Arc::new(Viewer {
        qmp: Qmp::nobody(),
        key: "key".into(),
        memory: Arc::new(fs::File::create(&memory).unwrap()),
        picture: Arc::default(),
        mouse: Mutex::new(None),
        t3: t3.clone(),
        page: Page { html: "<html></html>".into(), worker: String::new(), program: vec![], version: String::new() },
        relay: Relay::start(std::os::unix::net::UnixStream::pair().unwrap().0).unwrap(),
    });
    for (from, private) in [("192.168.1.5", false), ("8.8.8.8", false), ("100.64.0.1", true), ("127.0.0.1", true)] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let tcp = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        tcp.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
        let (v, s) = (v.clone(), listener.accept().unwrap().0);
        thread::spawn(move || v.serve(s, from.parse().unwrap()));
        let (mut page, _) = tungstenite::client("ws://localhost/key/pairing", tcp).unwrap();
        let mut hear = || page.read().ok().map(|m| fos_json::from_str::<Value>(m.to_text().unwrap()).unwrap());
        assert_eq!(hear(), Some(json!({"private": private})));
        let (status, _) = t3.answer(&json!({"method": "PUT", "url": "t3://pairing", "body": "{}"}));
        assert_eq!(status, if private { 200 } else { 409 });
        assert_eq!(hear(), private.then(|| json!({"ask": true, "computers": []})));
        page.send(tungstenite::Message::text(json!({"link": "https://CODE"}).to_string())).unwrap();
        let said = page.read().ok().map(|m| m.to_string());
        assert_eq!(said.is_some(), private);
        assert!(!said.unwrap_or_default().contains("CODE"));
        // A file may come from anywhere that the screen goes, and is only read once an app took it. Here is none.
        for junk in ["{\"file\": {}}", "{\"file\": {\"name\": 5, \"size\": -1}}"] {
            page.send(tungstenite::Message::text(junk)).unwrap();
            assert!(page.read().unwrap().to_string().contains("\"added\":false"));
        }
        // What is left of a file that went wrong tells nothing, although the same words would.
        page.send(tungstenite::Message::binary("{}")).unwrap();
        assert!(page.read().is_err());
        // Nonsense does no harm either.
        for junk in ["{\"file\": 7}", "{", "7", "null", "{\"link\": 5}", "{\"forget\": [1]}", "[{\"keys\": 1}]"] {
            page.send(tungstenite::Message::text(junk)).unwrap();
        }
        page.send(tungstenite::Message::text("{}")).unwrap();
        let mut last = None;
        while let Ok(m) = page.read() {
            last = Some(m.to_string());
        }
        assert_eq!(last.is_some(), private, "{last:?}");
    }
    fs::remove_file(&memory).unwrap();

    // One that is pasted while a file is on its way is told apart from it, or the key would go where the file goes. And
    // what is in a file tells nothing, whatever it looks like.
    let sent = |kind: u8, body: &str| [&[kind, 128 | body.len() as u8, 0, 0, 0, 0], body.as_bytes()].concat();
    let (link, forget) = (r#"{"link": "https://CODE"}"#, r#"{"forget": "workbench"}"#);
    let all = [sent(0x82, forget), sent(0x81, link), sent(0x82, "end")].concat();
    let told = std::cell::RefCell::new(vec![]);
    let file = read_file(&mut all.as_slice(), forget.len() + 3, |m| told.borrow_mut().push(m.to_vec())).unwrap();
    assert_eq!((file, told.into_inner()), (format!("{forget}end").into_bytes(), vec![link.as_bytes().to_vec()]));
}

/// What a page sends of a file is as long as it said, or it's nothing.
#[cfg(test)]
#[test]
fn files_are_as_long_as_was_said() {
    let sent = |parts: &[usize]| parts.iter().flat_map(|n| {
        let mut m = web::message(&vec![7; *n]);
        // From a browser, everything is masked.
        let mask = if *n < 126 { 2 } else { 4 };
        m[1] |= 128;
        m.splice(mask..mask, [0; 4]);
        m
    }).collect::<Vec<u8>>();
    let read = |parts: &[usize], size| read_file(&mut sent(parts).as_slice(), size, |_| panic!("it told nothing")).map(|b| b.len());
    assert_eq!((read(&[5], 5), read(&[30_000, 20_000], 50_000), read(&[5, 3], 5)), (Some(5), Some(50_000), Some(5)));
    assert_eq!((read(&[5], 6), read(&[5, 5], 7), read(&[0, 5], 5), read(&[], 1)), (None, None, None, None));
}

/// A pasted link would end up in the machine if one page went without.
#[cfg(test)]
#[test]
fn every_page_asks_for_links_by_itself() {
    let index = include_str!("../../crates/web/page/index.html");
    for page in [SCREEN, index] {
        assert_eq!(with_pairing(page).matches("<dialog id=\"pairing\"").count(), 1);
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
