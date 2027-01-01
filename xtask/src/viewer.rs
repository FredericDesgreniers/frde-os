use crate::{
    picture::Encoder,
    relay::Relay,
    site::Page,
    t3::T3,
    vm::{Machine, Picture, Qmp, XYWidthHeight},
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

const PICTURES_OF_ITS_SCREEN: &str = include_str!("viewer.html");
const SHEET_FOR_PAIRING: &str = include_str!("pairing.html");
const SHEET_FOR_APPROVALS: &str = include_str!("approvals.html");
const PORT: u16 = 8008;
// WHY: distant browsers need several frames on their way to stay smooth, while more bytes would only add delay on a slow connection.
const FRAMES_IN_FLIGHT: usize = 8;
const BYTES_IN_FLIGHT: usize = 48 << 10;
const EVENTS_THAT_ITS_KEYBOARD_AND_MOUSE_HOLD: usize = 24;

struct Viewer {
    qmp: Qmp,
    // WHY: whoever has this can use the machine, so it's in every address.
    key: String,
    page: Page,
    relay: Arc<Relay>,
    memory: Arc<fs::File>,
    picture: Arc<Mutex<Option<Picture>>>,
    pointer: Mutex<Option<(i32, i32)>>,
    t3: Arc<T3>,
}

pub fn start(m: &Machine, page: Page, port_for_an_address_that_stays: Option<u16>) -> std::io::Result<String> {
    let (listener, host, key) = match port_for_an_address_that_stays {
        // WHY: only this computer can reach this one, because what passes it on to others decides who they are.
        Some(port) => (TcpListener::bind(("127.0.0.1", port))?, "localhost".into(), key_kept_in(&m.dir.join("viewer-key"))?),
        None => (TcpListener::bind(("0.0.0.0", PORT)).or_else(|_| TcpListener::bind("0.0.0.0:0"))?, name_or_address_of_this_computer(), new_key()?),
    };
    let address = format!("http://{host}:{}/{key}/", listener.local_addr()?.port());
    let v = Arc::new(Viewer {
        qmp: m.qmp.clone().expect("machine is on"),
        key,
        page,
        relay: Relay::start(m.wire_to_screens_elsewhere.as_ref().expect("machine is on").try_clone()?)?,
        memory: m.memory.clone().expect("memory is shared"),
        picture: m.picture.clone(),
        pointer: Mutex::new(None),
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

fn key_kept_in(file: &Path) -> std::io::Result<String> {
    if let Some(key) = fs::read_to_string(file).ok().filter(|k| k.len() == 24 && k.bytes().all(|b| b.is_ascii_hexdigit())) {
        return Ok(key);
    }
    let key = new_key()?;
    let _ = fs::remove_file(file);
    fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(file)?.write_all(key.as_bytes())?;
    Ok(key)
}

fn name_or_address_of_this_computer() -> String {
    let that_the_person_reached_by_ssh = std::env::var("SSH_CONNECTION").ok().and_then(|c| c.split(' ').nth(2).map(String::from));
    // WHY: connecting a UDP socket sends nothing. It only picks a route.
    let main = || {
        let s = UdpSocket::bind("0.0.0.0:0").ok()?;
        s.connect("192.0.2.1:9").ok()?;
        Some(s.local_addr().ok()?.ip().to_string())
    };
    match that_the_person_reached_by_ssh.or_else(main) {
        Some(ip) if ip.contains(':') => format!("[{ip}]"),
        Some(ip) => ip,
        None => "localhost".into(),
    }
}

fn read_file(from: &mut impl Read, size: usize, meanwhile_the_page_told: impl Fn(&[u8])) -> Option<Vec<u8>> {
    let mut all = vec![];
    while all.len() < size {
        let part = match web::read_text_or_bytes(from, 1 << 16)? {
            Said::Bytes(part) => part,
            Said::Text(m) => {
                meanwhile_the_page_told(&m);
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

fn with_sheet_for_pairing(page: &str) -> String {
    page.replace("</html>", &format!("{SHEET_FOR_PAIRING}</html>"))
}

pub fn with_sheets(page: &str) -> String {
    with_sheet_for_pairing(page).replace("</html>", &format!("{SHEET_FOR_APPROVALS}</html>"))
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
        if let Some(program) = self.page.program(rest) {
            let as_its_name_changes_with_it = "private, max-age=31536000, immutable";
            return program.answer(&s, &r, "application/wasm", as_its_name_changes_with_it);
        }
        match (rest, &r.websocket_key) {
            ("/", _) => self.page.html.answer(&s, &r, "text/html; charset=utf-8", "no-store"),
            ("/worker.js", _) => self.page.worker.answer(&s, &r, "text/javascript", "no-store"),
            ("/db", _) => self.page.database.answer(&s, &r, "text/html; charset=utf-8", "no-store"),
            ("/look.js", _) => self.page.looks_for_it.answer(&s, &r, "text/javascript", "no-store"),
            ("/link", Some(key)) => {
                let _ = s.set_read_timeout(None);
                let accepted = if r.takes_packed_messages { web::accept_for_a_packer(&s, key) } else { web::accept_socket(&s, key) };
                if accepted.is_err() {
                    return;
                }
                if version == self.page.version {
                    self.relay.serve_until_it_is_gone(&s, r.takes_packed_messages);
                } else {
                    // WHY: a page from another version could take what the machine says for something else.
                    let _ = (&s).write_all(&web::text_message("old"));
                }
            }
            ("/picture", None) => {
                let (status, file) = crate::pictures::answer(&self.t3, &r.body);
                let bytes_and_never_a_page = "application/octet-stream";
                web::answer_with(&s, status, bytes_and_never_a_page, "Cache-Control: no-store\r\nX-Content-Type-Options: nosniff", &file);
            }
            // WHY: no sheet for approvals, because pictures of the screen can't ask for a passkey.
            ("/screen", _) => web::answer(&s, "200 OK", "text/html; charset=utf-8", with_sheet_for_pairing(PICTURES_OF_ITS_SCREEN).as_bytes()),
            ("/pairing", Some(key)) => {
                let _ = s.set_read_timeout(None);
                if web::accept_socket(&s, key).is_ok() {
                    let nobody_can_read_a_link_on_the_way = trust::may_reach(false, from);
                    self.pairing_and_files(&s, nobody_can_read_a_link_on_the_way);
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

    fn pairing_and_files(&self, s: &TcpStream, private: bool) {
        let news: Mutex<Vec<Value>> = Mutex::new(vec![json!({"private": private})]);
        let closed = AtomicBool::new(false);
        let computers = || self.t3.computers().unwrap_or_default();
        thread::scope(|t| {
            t.spawn(|| {
                let mut to = s;
                let mut page = self.t3.page(private);
                while !closed.load(SeqCst) {
                    let mut tell = std::mem::take(&mut *news.lock().unwrap());
                    if page.wants_a_link_since_the_last_time() {
                        tell.push(json!({"ask": true, "computers": computers()}));
                    }
                    if page.wants_files_since_the_last_time() {
                        tell.push(json!({"choose": true}));
                    }
                    if tell.iter().any(|v| to.write_all(&web::text_message(&v.to_string())).is_err()) {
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
                // WHY: apart, because it asks another computer, which can take a while.
                let (news, computers) = (&news, &computers);
                t.spawn(move || {
                    if v["link"].is_null() && v["forget"].is_null() {
                        return news.lock().unwrap().push(json!({"ask": true, "computers": computers()}));
                    }
                    let (said, bad) = match self.t3.pair_or_forget(&v) { Ok(said) => (said, false), Err(why) => (why, true) };
                    news.lock().unwrap().push(json!({"said": said, "bad": bad, "computers": computers()}));
                });
            };
            while let Some(m) = web::read_text_or_bytes(&mut from, 1 << 16) {
                let said = match m {
                    Said::Text(m) => object(&m),
                    Said::Bytes(_left_of_a_file_that_went_wrong) => None,
                };
                let Some(v) = said else { continue };
                // WHY: also when it isn't private, because a file is no more secret than the screen, which this page shows as well.
                if v["file"].is_object() {
                    let done = self.t3.add_file(&v["file"], |size| {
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

    fn live(&self, s: &TcpStream) {
        // WHY: it may be a new visitor or a restarted machine, so we don't know where the pointer is.
        *self.pointer.lock().unwrap() = None;
        let (closed, waiting) = (AtomicBool::new(false), Mutex::new(VecDeque::new()));
        thread::scope(|t| {
            t.spawn(|| {
                self.send_frames(s, &closed, &waiting);
                let _ = s.shutdown(std::net::Shutdown::Both);
            });
            let mut from = std::io::BufReader::new(s);
            while let Some(m) = web::read_message(&mut from, 1 << 16) {
                let a_frame_was_drawn = m.is_empty();
                if a_frame_was_drawn {
                    waiting.lock().unwrap().pop_front();
                } else if let Ok(events) = fos_json::from_slice::<Vec<Value>>(&m) {
                    self.give_input(&events);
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
                w.len() < 2 || w.len() < FRAMES_IN_FLIGHT && w.iter().sum::<usize>() < BYTES_IN_FLIGHT
            };
            if let (true, Some((p, count))) = (ready, state) {
                if self.read_whole_frame(&p, count, &mut frame, &mut texts) {
                    last = state;
                    if texts != shown {
                        shown.clone_from(&texts);
                        if s.write_all(&web::text_message(&json!(texts).to_string())).is_err() {
                            return;
                        }
                    }
                    if let Some(m) = encoder.encode_what_changed(p.width, p.height, &frame) {
                        waiting.lock().unwrap().push_back(m.len());
                        if s.write_all(&web::bytes_message(&m)).is_err() {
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

    fn read_whole_frame(&self, p: &Picture, count: u64, frame: &mut Vec<u8>, texts: &mut Vec<XYWidthHeight>) -> bool {
        frame.resize(p.width * p.height * 4, 0);
        *texts = p.places_to_type_in(&self.memory);
        let was_drawing = count % 2 != 0;
        !was_drawing && self.memory.read_exact_at(frame, p.pixels).is_ok() && self.count(p) == count
    }

    fn give_input(&self, events: &[Value]) {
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
                self.put_pointer_at((x.clamp(0, 4000) as i32, y.clamp(0, 4000) as i32));
                out.push(button("left", down));
            }
            if out.len() >= EVENTS_THAT_ITS_KEYBOARD_AND_MOUSE_HOLD {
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

    fn put_pointer_at(&self, to: (i32, i32)) {
        // WHY: the mouse tells at most 127 pixels at a time and keeps only a few such reports, so what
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
        let mut at = self.pointer.lock().unwrap();
        // WHY: a mouse only reports movement, so without a known place it goes to the corner first.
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
fn links_are_noticed() {
    let state = fos_sim::state();
    let code = SHEET_FOR_PAIRING.split("// <links>").nth(1).unwrap();
    let find = |text: &str| {
        let code = format!("{code}\nlet found = findLink({}); function view() {{ return [] }}", json!(text));
        let (app, _) = fos_app::App::start(&code, &json!({}), &fos_harness::Live(&state, 0)).unwrap();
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

#[cfg(test)]
#[test]
fn links_only_from_where_nobody_reads_along() {
    use crate::socket::{Message, Socket};
    let file = std::env::temp_dir().join(format!("fos-viewer-link-{}", std::process::id()));
    let memory = std::env::temp_dir().join(format!("fos-viewer-memory-{}", std::process::id()));
    let t3 = Arc::new(T3::default());
    t3.paired_in(file.clone());
    let v = Arc::new(Viewer {
        qmp: Qmp::that_nobody_answers(),
        key: "key".into(),
        memory: Arc::new(fs::File::create(&memory).unwrap()),
        picture: Arc::default(),
        pointer: Mutex::new(None),
        t3: t3.clone(),
        page: Page::default(),
        relay: Relay::start(std::os::unix::net::UnixStream::pair().unwrap().0).unwrap(),
    });
    let text = |m| match m { Ok(Message::Text(t)) => Some(t), _ => None };
    for (from, private) in [("192.168.1.5", false), ("8.8.8.8", false), ("100.64.0.1", true), ("127.0.0.1", true)] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let tcp = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        tcp.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
        let (v, s) = (v.clone(), listener.accept().unwrap().0);
        thread::spawn(move || v.serve(s, from.parse().unwrap()));
        let mut page = Socket::connect(tcp, "localhost", "/key/pairing", 1 << 20).unwrap();
        let mut hear = || text(page.read()).map(|m| fos_json::from_str::<Value>(&m).unwrap());
        assert_eq!(hear(), Some(json!({"private": private})));
        let (status, _) = t3.answer(&json!({"method": "PUT", "url": "t3://pairing", "body": "{}"}));
        assert_eq!(status, if private { 200 } else { 409 });
        assert_eq!(hear(), private.then(|| json!({"ask": true, "computers": []})));
        page.send(&Message::Text(json!({"link": "https://CODE"}).to_string())).unwrap();
        let said = text(page.read());
        assert_eq!(said.is_some(), private);
        assert!(!said.unwrap_or_default().contains("CODE"));
        for file_that_no_app_took in ["{\"file\": {}}", "{\"file\": {\"name\": 5, \"size\": -1}}"] {
            page.send(&Message::Text(file_that_no_app_took.into())).unwrap();
            assert!(text(page.read()).unwrap().contains("\"added\":false"), "also a page that others can read may add files");
        }
        page.send(&Message::Bytes(b"{}".to_vec())).unwrap();
        assert!(page.read().is_err(), "what is left of a file tells nothing, although the same words would");
        for junk in ["{\"file\": 7}", "{", "7", "null", "{\"link\": 5}", "{\"forget\": [1]}", "[{\"keys\": 1}]"] {
            page.send(&Message::Text(junk.into())).unwrap();
        }
        page.send(&Message::Text("{}".into())).unwrap();
        let mut last = None;
        while let Some(m) = text(page.read()) {
            last = Some(m);
        }
        assert_eq!(last.is_some(), private, "{last:?}");
    }
    fs::remove_file(&memory).unwrap();
}

#[cfg(test)]
#[test]
fn a_link_pasted_while_a_file_is_sent_is_no_part_of_it() {
    let sent = |kind: u8, body: &str| [&[kind, 128 | body.len() as u8, 0, 0, 0, 0], body.as_bytes()].concat();
    const TEXT: u8 = 0x81;
    const BYTES: u8 = 0x82;
    let (link, file_like_an_order) = (r#"{"link": "https://CODE"}"#, r#"{"forget": "workbench"}"#);
    let all = [sent(BYTES, file_like_an_order), sent(TEXT, link), sent(BYTES, "end")].concat();
    let told = std::cell::RefCell::new(vec![]);
    let file = read_file(&mut all.as_slice(), file_like_an_order.len() + 3, |m| told.borrow_mut().push(m.to_vec())).unwrap();
    assert_eq!((file, told.into_inner()), (format!("{file_like_an_order}end").into_bytes(), vec![link.as_bytes().to_vec()]));
}

#[cfg(test)]
#[test]
fn a_file_is_as_long_as_was_said_or_nothing() {
    let sent = |parts: &[usize]| parts.iter().flat_map(|n| {
        let mut m = web::bytes_message(&vec![7; *n]);
        const MASKED_AS_FROM_A_BROWSER: u8 = 128;
        let mask = if *n < 126 { 2 } else { 4 };
        m[1] |= MASKED_AS_FROM_A_BROWSER;
        m.splice(mask..mask, [0; 4]);
        m
    }).collect::<Vec<u8>>();
    let read = |parts: &[usize], size| read_file(&mut sent(parts).as_slice(), size, |_| panic!("it told nothing")).map(|b| b.len());
    assert_eq!((read(&[5], 5), read(&[30_000, 20_000], 50_000), read(&[5, 3], 5)), (Some(5), Some(50_000), Some(5)));
    assert_eq!((read(&[5], 6), read(&[5, 5], 7), read(&[0, 5], 5), read(&[], 1)), (None, None, None, None));
}

// WHY: a pasted link would end up in the machine if one page went without.
#[cfg(test)]
#[test]
fn every_page_asks_for_links_by_itself() {
    let index = include_str!("../../crates/web/page/index.html");
    for page in [PICTURES_OF_ITS_SCREEN, index] {
        assert_eq!(with_sheet_for_pairing(page).matches("<dialog id=\"pairing\"").count(), 1);
    }
}

#[cfg(test)]
#[test]
fn the_key_of_an_address_that_stays_is_still_secret() {
    use std::os::unix::fs::PermissionsExt;
    let file = std::env::temp_dir().join(format!("fos-viewer-{}", std::process::id()));
    let _ = fs::remove_file(&file);
    let key = key_kept_in(&file).unwrap();
    assert_eq!(key.len(), 24);
    assert_eq!(key_kept_in(&file).unwrap(), key);
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    for easy_to_guess in ["", "ab", "/../../../../../../../../"] {
        fs::write(&file, easy_to_guess).unwrap();
        assert_eq!(key_kept_in(&file).unwrap().len(), 24);
        assert_ne!(fs::read_to_string(&file).unwrap(), easy_to_guess);
    }
    fs::remove_file(&file).unwrap();
}
