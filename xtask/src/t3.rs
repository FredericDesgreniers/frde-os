//! T3 Code on the person's computers. What proves who we are stays on this
//! one: the machine asks for threads and never sees a key.
//!
//! Pairing works as with a phone: a link that works once makes a sign-in, bound
//! to a key that we make here, so the token alone is worth nothing.
use crate::connect;
use fos_t3::{trust, Ask, Bridge};
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
    signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING},
};
use rustls::{crypto::CryptoProvider, pki_types::ServerName, ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use fos_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    io::{ErrorKind, Read, Write},
    net::{IpAddr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs},
    path::{Path, PathBuf},
    process::exit,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
        Arc, Condvar, Mutex, MutexGuard, OnceLock,
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
use tungstenite::{protocol::WebSocketConfig, Message, WebSocket};

/// How soon something to send leaves, at the latest.
const TURN: Duration = Duration::from_millis(20);
/// How long a question that watches waits for someone to pair.
const UNPAIRED: Duration = Duration::from_secs(25);
/// How long one waits to hear again that the pairing is damaged.
const DAMAGED: Duration = Duration::from_secs(5);
/// Say something after this long, so that the other side has to answer.
const PING: Duration = Duration::from_secs(20);
const SILENCE: Duration = Duration::from_secs(50);
/// A token is good for an hour.
const RENEW: Duration = Duration::from_secs(45 * 60);
const REACH: Duration = Duration::from_secs(10);
/// How long an app has to say what a file is for.
const TAKEN: Duration = Duration::from_secs(5);
/// How long a file can take to T3 Code, also over a slow line. Its place there is kept for as long.
const CARRIED: Duration = Duration::from_secs(10 * 60);
/// How long a picture can take from there.
const BROUGHT: Duration = Duration::from_secs(60);
/// The largest frame to take. A long thread's first one can have several megabytes.
const MOST: usize = 128 << 20;

/// Where T3 Code is on this computer, unless someone changed it.
const HERE: &str = "http://127.0.0.1:3773";

const ACCESS: &str = "urn:ietf:params:oauth:token-type:access_token";

pub fn file() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config/frde-os/t3.json")
}

/// Cryptography that also withstands quantum computers, if the other side can too.
fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::aws_lc_rs::default_provider())
}

fn base64url(bytes: &[u8]) -> String {
    connect::base64(bytes).replace('+', "-").replace('/', "_").trim_end_matches('=').into()
}

/// The parts of an address that we use, if it's one that nobody on the way can read.
#[derive(Clone, Debug, PartialEq)]
struct Site {
    secure: bool,
    host: String,
    port: u16,
}

impl Site {
    fn parse(url: &str) -> Result<Site, String> {
        let bad = || format!("{url} isn't an address of T3 Code");
        let (scheme, rest) = url.split_once("://").ok_or_else(bad)?;
        let secure = match scheme { "https" => true, "http" => false, _ => return Err(bad()) };
        let place = rest.split(['/', '?', '#']).next().unwrap_or("");
        let (host, port) = match place.rsplit_once(':') {
            Some((h, p)) => (h, p.parse().map_err(|_| bad())?),
            None => (place, if secure { 443 } else { 80 }),
        };
        let host = host.to_ascii_lowercase();
        if host.is_empty() || !host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b)) {
            return Err(bad());
        }
        // T3 Code's app puts the address in the local network in a link. If that's this computer, it goes no further than here.
        let host = if !trust::may_name(secure, &host) && host.parse().is_ok_and(is_here) { "127.0.0.1".into() } else { host };
        let site = Site { secure, host, port };
        if !trust::may_name(site.secure, &site.host) {
            return Err(format!("{} isn't encrypted, so others in your network could read along. Choose another address for the link in T3 Code: T3 Connect, or one of Tailscale", site.origin()));
        }
        Ok(site)
    }

    /// The machines it leads to right now. A name may have been given another meaning since we
    /// were paired, and what isn't encrypted may only go to where nobody can read along.
    fn places(&self) -> Result<Vec<SocketAddr>, String> {
        let all = (self.host.as_str(), self.port).to_socket_addrs().map_err(|e| format!("{} can't be found: {e}", self.host))?;
        let places: Vec<SocketAddr> = all.filter(|a| trust::may_reach(self.secure, a.ip())).collect();
        if places.is_empty() { Err(format!("{} leads somewhere that isn't private", self.host)) } else { Ok(places) }
    }

    fn origin(&self) -> String {
        let usual = self.port == if self.secure { 443 } else { 80 };
        let port = if usual { String::new() } else { format!(":{}", self.port) };
        format!("http{}://{}{port}", if self.secure { "s" } else { "" }, self.host)
    }
}

/// Whether an address is one of this computer itself. Nobody can listen at another's.
fn is_here(ip: IpAddr) -> bool {
    TcpListener::bind((ip, 0)).is_ok()
}

/// Where a pairing link leads, and its code. There are links to the computer
/// itself, to T3 Code's website that name the computer, and for its app.
fn pairing(link: &str) -> Result<(Site, String), String> {
    let link = link.trim();
    if link.starts_with("t3code") {
        let inner = link.split_once('?').and_then(|(_, q)| q.split('&').find_map(|p| connect::decode(p.split_once('=')?.1)).filter(|u| u.contains("://")));
        return pairing(&inner.ok_or("that link has no address in it")?);
    }
    let (rest, hash) = link.split_once('#').unwrap_or((link, ""));
    let (at, query) = rest.split_once('?').unwrap_or((rest, ""));
    let find = |all: &str, name: &str| all.split('&').filter_map(|p| p.split_once('=')).find(|(n, _)| *n == name).and_then(|(_, v)| connect::decode(v));
    let code = find(hash, "token").or_else(|| find(query, "token")).filter(|c| !c.trim().is_empty());
    let code = code.ok_or("that isn't a pairing link. It has a code at the end, after #token=")?;
    Ok((Site::parse(&find(query, "host").unwrap_or(at.into()))?, code.trim().into()))
}

/// The code of a pairing link without the rest, as people read it off a screen.
fn bare(text: &str) -> Option<&str> {
    let text = text.trim();
    let fits = (4..=128).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b));
    fits.then_some(text)
}

/// Where a computer is, as people write it: `box.tail1.ts.net` is enough.
fn address(text: &str) -> Result<Site, String> {
    // Someone may paste a whole link here, and errors repeat the address.
    let text = text.trim().split(['?', '#']).next().unwrap_or("");
    if text.contains("://") {
        return Site::parse(text);
    }
    let place = text.split('/').next().unwrap_or("");
    let (host, port) = place.split_once(':').map_or((place, None), |(h, p)| (h, Some(p)));
    // It may be the code, in the wrong field. That is never looked up or repeated.
    if !host.contains('.') && !host.eq_ignore_ascii_case("localhost") {
        return Err("that isn't an address. One looks like laptop.example.ts.net".into());
    }
    match trust::may_name(false, &host.to_ascii_lowercase()) || host.parse().is_ok_and(is_here) {
        true => Site::parse(&format!("http://{host}:{}", port.unwrap_or("3773"))),
        false => Site::parse(&format!("https://{place}")),
    }
}

/// A computer that we're paired with.
struct Account {
    site: Site,
    /// The one that pairing gave. It makes new ones as long as the sign-in lasts.
    first: String,
    key: EcdsaKeyPair,
    random: SystemRandom,
    token: Mutex<Option<(String, Instant)>>,
}

/// Something went wrong, and whether trying again could help.
type Fault = (String, bool);

fn again<E: ToString>(e: E) -> Fault {
    (e.to_string(), true)
}

impl Account {
    fn new(site: Site, first: String, key: &[u8]) -> Result<Account, String> {
        let random = SystemRandom::new();
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, key, &random).map_err(|_| "the key of the sign-in is damaged")?;
        Ok(Account { site, first, key, random, token: Mutex::new(None) })
    }

    /// Proof that whoever sends this one request has the key.
    fn proof(&self, method: &str, path: &str, token: Option<&str>) -> Result<String, String> {
        let point = self.key.public_key().as_ref();
        let head = json!({"typ": "dpop+jwt", "alg": "ES256", "jwk": {"kty": "EC", "crv": "P-256", "x": base64url(&point[1..33]), "y": base64url(&point[33..65])}});
        let mut once = [0; 16];
        self.random.fill(&mut once).map_err(|_| "this computer can't make random numbers")?;
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let mut claims = json!({"htm": method, "htu": format!("{}{path}", self.site.origin()), "jti": base64url(&once), "iat": now});
        if let Some(t) = token {
            claims["ath"] = json!(base64url(digest::digest(&digest::SHA256, t.as_bytes()).as_ref()));
        }
        let text = format!("{}.{}", base64url(head.to_string().as_bytes()), base64url(claims.to_string().as_bytes()));
        let signed = self.key.sign(&self.random, text.as_bytes()).map_err(|_| "signing failed")?;
        Ok(format!("{text}.{}", base64url(signed.as_ref())))
    }

    /// What everything that is asked of T3 Code goes through, with the address and the name to ask for.
    fn way(&self, path: &str, long: Duration) -> Result<(ureq::Agent, String, String), String> {
        let tls = ureq::tls::TlsConfig::builder().unversioned_rustls_crypto_provider(provider()).build();
        // A proxy that is meant for the web would be told what isn't encrypted.
        let config = ureq::Agent::config_builder().proxy(None).tls_config(tls).timeout_connect(Some(REACH)).timeout_global(Some(long)).http_status_as_error(false).max_redirects(0).build();
        // Unencrypted, it goes to a place that was checked, and not to what the name means a moment later.
        let at = match self.site.secure {
            true => format!("{}{path}", self.site.origin()),
            false => format!("http://{}{path}", self.site.places()?[0]),
        };
        let host = self.site.origin().split_once("://").map(|(_, h)| h.to_string()).unwrap_or_default();
        Ok((ureq::Agent::from(config), at, host))
    }

    /// One request, and the status and text of its answer. The text may hold a secret.
    fn ask(&self, method: &str, path: &str, token: Option<&str>, form: &[(&str, &str)]) -> Result<(u16, String), String> {
        let (agent, at, host) = self.way(path, Duration::from_secs(20))?;
        let proof = self.proof(method, path.split('?').next().unwrap_or(path), token)?;
        let bearer = token.map(|t| format!("DPoP {t}")).unwrap_or_default();
        let failed = |e: ureq::Error| format!("{} can't be reached: {e}", self.site.origin());
        let mut r = if method == "GET" {
            agent.get(at).header("host", host).header("dpop", proof).header("authorization", bearer).call().map_err(failed)?
        } else {
            let ask = agent.post(at).header("host", host).header("dpop", proof);
            let ask = if token.is_some() { ask.header("authorization", bearer) } else { ask };
            ask.send_form(form.iter().copied()).map_err(failed)?
        };
        let text = r.body_mut().with_config().limit(16 << 20).read_to_string().map_err(|e| format!("the answer was cut off: {e}"))?;
        Ok((r.status().as_u16(), text))
    }

    /// Trade a pairing code, or an older token, for a new one.
    fn trade(&self, what: &str, kind: &str) -> Result<String, Fault> {
        let form = [
            ("grant_type", "urn:ietf:params:oauth:grant-type:token-exchange"), ("subject_token", what), ("subject_token_type", kind),
            ("requested_token_type", ACCESS), ("client_label", "frde_os"), ("client_device_type", "desktop"), ("client_os", "frde_os"),
        ];
        // Only what pairs may name the device.
        let form = if kind == ACCESS { &form[..4] } else { &form[..] };
        let (status, text) = self.ask("POST", "/oauth/token", None, form).map_err(again)?;
        let v: Value = fos_json::from_str(&text).unwrap_or_default();
        match (status, trust::bound(&v)) {
            (200, Some(t)) => Ok(t.into()),
            (200, _) => Err(("this T3 Code is too old to bind the sign-in to a key. Update it first".into(), false)),
            (400..=403, _) => Err(("the sign-in is no longer valid, or the link was used already".into(), false)),
            _ => Err(again(format!("T3 Code answered {status}"))),
        }
    }

    fn token(&self) -> Result<String, Fault> {
        let mut kept = self.token.lock().unwrap();
        if let Some((t, _)) = kept.as_ref().filter(|(_, since)| since.elapsed() < RENEW) {
            return Ok(t.clone());
        }
        let new = self.trade(&self.first, ACCESS).map_err(|(why, more)| {
            (if more { why } else { "the sign-in has ended. Connect this computer again: open Threads, and then Computers".into() }, more)
        })?;
        *kept = Some((new.clone(), Instant::now()));
        Ok(new)
    }

    /// Send a file to where T3 Code said that it can go. That address is what lets it in, so
    /// nothing of the sign-in goes along, and no error repeats it.
    fn carry(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        let (agent, at, host) = self.way(path, CARRIED)?;
        let r = agent.post(at).header("host", host).header("content-type", "application/octet-stream").send(bytes);
        match r.map(|r| r.status().as_u16()) {
            Ok(200..=299) => Ok(()),
            Ok(404) => Err("T3 Code keeps no place for it any more. Add it once more".into()),
            Ok(413) => Err("it's too large for the way to that computer".into()),
            Ok(507) => Err("that computer's disk is full".into()),
            Ok(status) => Err(format!("T3 Code answered {status}")),
            Err(_) => Err("the connection was lost on the way".into()),
        }
    }

    /// Get a file from where T3 Code said that it is. As above, that address is all it takes, and no error repeats it.
    fn bring(&self, path: &str) -> Result<Vec<u8>, String> {
        let (agent, at, host) = self.way(path, BROUGHT)?;
        let mut r = agent.get(at).header("host", host).call().map_err(|_| "the connection was lost on the way")?;
        match r.status().as_u16() {
            200 => r.body_mut().with_config().limit(fos_net::MAX_BODY as u64).read_to_vec().map_err(|_| "it's too large, or it was cut off".into()),
            status => Err(format!("T3 Code answered {status}")),
        }
    }

    fn socket(&self) -> Result<WebSocket<Pipe>, Fault> {
        let token = self.token()?;
        let (status, text) = self.ask("POST", "/api/auth/websocket-ticket/rpc", Some(&token), &[]).map_err(again)?;
        if status == 401 {
            *self.token.lock().unwrap() = None;
        }
        let v: Value = fos_json::from_str(&text).unwrap_or_default();
        let ticket = v["ticket"].as_str().ok_or_else(|| again(format!("T3 Code gave no way in ({status})")))?;
        let proof = self.proof("GET", "/ws", Some(ticket)).map_err(again)?;
        let pipe = Pipe::open(&self.site).map_err(again)?;
        let at = format!("{}/ws?orchestrationProtocol=2&wsTicket={}&dpop={proof}", self.site.origin().replacen("http", "ws", 1), connect::encode(ticket));
        let config = WebSocketConfig::default().max_message_size(Some(MOST)).max_frame_size(Some(MOST));
        match tungstenite::client::client_with_config(at, pipe, Some(config)) {
            Ok((socket, _)) => {
                socket.get_ref().patience(TURN).map_err(again)?;
                Ok(socket)
            }
            // The error can repeat the address, and with it the ticket.
            Err(tungstenite::HandshakeError::Failure(tungstenite::Error::Http(r))) if r.status() == 426 => {
                Err(("this T3 Code speaks another version of its protocol than this system does".into(), false))
            }
            Err(tungstenite::HandshakeError::Failure(tungstenite::Error::Http(r))) => Err(again(format!("T3 Code answered {}", r.status().as_u16()))),
            Err(_) => Err(again("the connection broke while it was made")),
        }
    }
}

/// A connection, encrypted or not.
enum Pipe {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl Pipe {
    fn open(site: &Site) -> Result<Pipe, String> {
        let cant = |e: std::io::Error| format!("{} can't be reached: {e}", site.origin());
        let mut last = Err(String::new());
        for at in site.places()? {
            last = TcpStream::connect_timeout(&at, REACH).map_err(cant);
            if last.is_ok() {
                break;
            }
        }
        let tcp = last?;
        tcp.set_nodelay(true).and_then(|_| tcp.set_read_timeout(Some(REACH))).and_then(|_| tcp.set_write_timeout(Some(REACH))).map_err(cant)?;
        if !site.secure {
            return Ok(Pipe::Plain(tcp));
        }
        let roots = RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
        let config = ClientConfig::builder_with_provider(provider())
            .with_safe_default_protocol_versions()
            .map_err(|e| e.to_string())?
            .with_root_certificates(roots)
            .with_no_client_auth();
        let name = ServerName::try_from(site.host.clone()).map_err(|e| e.to_string())?;
        let conn = ClientConnection::new(Arc::new(config), name).map_err(|e| e.to_string())?;
        Ok(Pipe::Tls(Box::new(StreamOwned::new(conn, tcp))))
    }

    fn patience(&self, time: Duration) -> std::io::Result<()> {
        match self {
            Pipe::Plain(t) => t.set_read_timeout(Some(time)),
            Pipe::Tls(t) => t.sock.set_read_timeout(Some(time)),
        }
    }
}

impl Read for Pipe {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Pipe::Plain(t) => t.read(to),
            Pipe::Tls(t) => t.read(to),
        }
    }
}

impl Write for Pipe {
    fn write(&mut self, from: &[u8]) -> std::io::Result<usize> {
        match self {
            Pipe::Plain(t) => t.write(from),
            Pipe::Tls(t) => t.write(from),
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Pipe::Plain(t) => t.flush(),
            Pipe::Tls(t) => t.flush(),
        }
    }
}

/// The copy of the threads, which connections write and questions read.
struct Shared {
    bridge: Mutex<Bridge>,
    /// How to reach each computer, in the order that the bridge knows them.
    accounts: Vec<Arc<Account>>,
    news: Condvar,
    /// What is in the files that someone adds, from when a page has sent it until it's with T3 Code.
    files: Mutex<BTreeMap<String, Vec<u8>>>,
    /// Another one took its place.
    over: AtomicBool,
    start: Instant,
}

impl Shared {
    fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }
    /// A panic in one connection must not end the others.
    fn bridge(&self) -> MutexGuard<'_, Bridge> {
        self.bridge.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn open(accounts: Vec<(String, Account)>, start: Instant) -> Result<Arc<Shared>, String> {
        let mut word = [0; 8];
        SystemRandom::new().fill(&mut word).map_err(|_| "this computer can't make random numbers")?;
        let names: Vec<String> = accounts.iter().map(|(name, _)| name.clone()).collect();
        let bridge = Mutex::new(Bridge::new(&base64url(&word), &names));
        let accounts: Vec<Arc<Account>> = accounts.into_iter().map(|(_, a)| Arc::new(a)).collect();
        let shared = Arc::new(Shared { bridge, accounts: accounts.clone(), news: Condvar::new(), files: Mutex::default(), over: AtomicBool::new(false), start });
        for (n, account) in accounts.into_iter().enumerate() {
            let s = shared.clone();
            thread::spawn(move || s.stay_connected(n, &account));
        }
        Ok(shared)
    }

    fn stay_connected(self: &Arc<Self>, n: usize, account: &Arc<Account>) {
        let mut wait = 1;
        while !self.over.load(SeqCst) {
            let began = Instant::now();
            let (why, more) = self.talk(n, account);
            self.bridge().down(n, &why);
            self.news.notify_all();
            // After a while of working, it's worth trying again at once.
            wait = if began.elapsed() > Duration::from_secs(30) { 1 } else { (wait * 2).min(if more { 30 } else { 300 }) };
            for _ in 0..wait * 4 {
                if self.over.load(SeqCst) {
                    return;
                }
                // Also without a connection, or what waits for one would pile up.
                self.tidy();
                thread::sleep(Duration::from_millis(250));
            }
        }
    }

    fn tidy(&self) {
        let mut b = self.bridge();
        b.tidy(self.now());
        // What T3 Code refused, or didn't answer, goes nowhere any more.
        self.files.lock().unwrap_or_else(|e| e.into_inner()).retain(|file, _| b.waits(file));
    }

    /// Make a connection and keep it until it breaks. Says why it did.
    fn talk(self: &Arc<Self>, n: usize, account: &Arc<Account>) -> Fault {
        let mut socket = match account.socket() {
            Ok(s) => s,
            Err(f) => return f,
        };
        self.bridge().up(n);
        let (mut heard, mut said) = (Instant::now(), Instant::now());
        while !self.over.load(SeqCst) {
            self.tidy();
            let (out, fetches, uploads) = {
                let mut b = self.bridge();
                (b.say(n), b.fetches(n), b.uploads(n))
            };
            // They can take long, and the connection has to answer meanwhile. First, because each is told only once.
            for u in uploads {
                let (s, account) = (self.clone(), account.clone());
                thread::spawn(move || s.upload(&account, &u));
            }
            for frame in out {
                said = Instant::now();
                if socket.send(Message::text(frame)).is_err() {
                    return again("the connection was lost");
                }
            }
            for f in fetches {
                self.fetch(account, &f);
            }
            if said.elapsed() > PING {
                said = Instant::now();
                if socket.send(Message::Ping(Default::default())).is_err() {
                    return again("the connection was lost");
                }
                // Keeps the sign-in alive for as long as the connection is.
                if let Err((why, false)) = account.token() {
                    return (why, false);
                }
            }
            match socket.read() {
                Ok(Message::Text(frame)) => {
                    heard = Instant::now();
                    if let Err(why) = self.bridge().heard(n, &frame) {
                        return again(why);
                    }
                    self.news.notify_all();
                }
                Ok(Message::Close(_)) => return again("T3 Code ended the connection"),
                Ok(_) => heard = Instant::now(),
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    if heard.elapsed() > SILENCE {
                        return again("it stopped answering");
                    }
                }
                Err(_) => return again("the connection was lost"),
            }
        }
        again("another sign-in took its place")
    }

    /// The page sends what is in it while T3 Code makes a place for it, so either can be first.
    fn upload(&self, account: &Account, u: &fos_t3::Upload) {
        let since = Instant::now();
        let bytes = loop {
            if let Some(bytes) = self.files.lock().unwrap_or_else(|e| e.into_inner()).remove(&u.file) {
                break bytes;
            }
            if self.over.load(SeqCst) || since.elapsed() > CARRIED || !self.bridge().waits(&u.file) {
                return self.ended(&u.file, Err("it never came from the page"));
            }
            thread::sleep(TURN);
        };
        self.ended(&u.file, account.carry(&u.path, &bytes).as_ref().map(|_| ()).map_err(String::as_str));
    }

    fn ended(&self, file: &str, done: Result<(), &str>) {
        self.bridge().uploaded(file, done);
        self.news.notify_all();
    }

    fn fetch(&self, account: &Account, f: &fos_t3::Fetch) {
        let page = account.token().map_err(|(why, _)| why).and_then(|t| match account.ask("GET", &f.path, Some(&t), &[])? {
            (200, text) => Ok(text),
            (status, _) => Err(format!("T3 Code answered {status}")),
        });
        self.bridge().fetched(f.ticket, page.as_deref().map_err(String::as_str));
        self.news.notify_all();
    }

    /// The file of a picture: T3 Code says where it is, and that is asked for it.
    fn picture(&self, from: &str) -> Result<Vec<u8>, String> {
        let mut b = self.bridge();
        let ticket = b.picture(self.now(), from);
        let at = loop {
            if let Some(at) = b.shown(self.now(), ticket) {
                break at?;
            }
            if self.over.load(SeqCst) {
                b.forget(ticket);
                return Err("the sign-in to T3 Code just changed".into());
            }
            b = self.news.wait_timeout(b, Duration::from_millis(500)).unwrap_or_else(|e| e.into_inner()).0;
        };
        // It can take long, and everything else goes on meanwhile.
        drop(b);
        self.accounts.get(at.machine).ok_or("that computer is gone")?.bring(&at.path)
    }

    fn answer(&self, ask: &Ask) -> (u16, String) {
        let mut b = self.bridge();
        let ticket = b.ask(self.now(), ask);
        loop {
            if let Some(answer) = b.answer(self.now(), ticket) {
                return answer;
            }
            if self.over.load(SeqCst) {
                b.forget(ticket);
                // Whoever watches asks again, and then gets everything from the new one.
                return if ask.watch { (204, String::new()) } else { (503, "the sign-in to T3 Code just changed".into()) };
            }
            b = self.news.wait_timeout(b, Duration::from_millis(500)).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
}

/// What the machine asks. It connects when the first question comes, and again when the pairing changed.
#[derive(Default)]
pub struct T3 {
    /// Where the pairing is kept. Without one, as in tests, there is none.
    file: OnceLock<PathBuf>,
    open: Mutex<(Option<SystemTime>, Option<Arc<Shared>>)>,
    /// How often the machine wanted a pairing link, and how many pages there are now that can ask for one.
    wanted: AtomicUsize,
    pages: AtomicUsize,
    /// The same for files, which any page can have.
    files_wanted: AtomicUsize,
    screens: AtomicUsize,
    /// One change to the file at a time.
    changing: Mutex<()>,
}

/// A page that shows the machine's screen, as long as it does.
pub struct Page<'a> {
    t3: &'a T3,
    private: bool,
    seen: usize,
    files_seen: usize,
}

impl Page<'_> {
    /// Whether the machine wanted a link since the last time.
    pub fn wanted(&mut self) -> bool {
        let now = self.t3.wanted.load(SeqCst);
        core::mem::replace(&mut self.seen, now) != now && self.private
    }

    /// Whether it wanted files.
    pub fn files_wanted(&mut self) -> bool {
        let now = self.t3.files_wanted.load(SeqCst);
        core::mem::replace(&mut self.files_seen, now) != now
    }
}

impl Drop for Page<'_> {
    fn drop(&mut self) {
        self.t3.screens.fetch_sub(1, SeqCst);
        self.t3.pages.fetch_sub(usize::from(self.private), SeqCst);
    }
}

impl T3 {
    pub fn paired_in(&self, file: PathBuf) {
        let _ = self.file.set(file);
    }

    /// The page is drawn by this computer and not by the machine, so what is typed there stays here.
    /// Only a `private` one, where nobody can read along, may be asked for a link.
    pub fn page(&self, private: bool) -> Page<'_> {
        self.screens.fetch_add(1, SeqCst);
        self.pages.fetch_add(usize::from(private), SeqCst);
        Page { t3: self, private, seen: self.wanted.load(SeqCst), files_seen: self.files_wanted.load(SeqCst) }
    }

    /// Someone added a file in a page. This waits until an app says which message it's for, and only then
    /// `read` gets what is in it. Says why not, if it isn't for any.
    pub fn add(&self, v: &Value, read: impl FnOnce(usize) -> Option<Vec<u8>>) -> Result<(), String> {
        let (name, mime) = (v["name"].as_str().unwrap_or(""), v["type"].as_str().unwrap_or(""));
        let s = self.shared()?.ok_or("Open Threads and connect a computer first")?;
        let size = v["size"].as_u64().unwrap_or(0);
        let file = s.bridge().offer(s.now(), name, mime, size)?;
        s.news.notify_all();
        let since = Instant::now();
        while s.bridge().taken(&file).is_none() && since.elapsed() < TAKEN {
            thread::sleep(TURN);
        }
        // One that takes it at the last moment still gets it.
        s.bridge().withdraw(&file);
        if s.bridge().taken(&file) != Some(true) {
            return Err("Open a thread in Threads first, and then add it again".into());
        }
        match read(size as usize) {
            Some(bytes) => {
                s.files.lock().unwrap_or_else(|e| e.into_inner()).insert(file, bytes);
            }
            None => s.ended(&file, Err("the page was closed before all of it came")),
        }
        Ok(())
    }

    /// The names of the computers that we're paired with.
    pub fn computers(&self) -> Result<Vec<String>, String> {
        let all = kept(self.file.get().ok_or("this one has no place for a pairing")?)?;
        Ok(all["computers"].as_array().into_iter().flatten().filter_map(|c| c["name"].as_str().map(String::from)).collect())
    }

    /// What the person does on the page: use a link, or end a pairing. Returns what to say about it.
    pub fn change(&self, v: &Value) -> Result<String, String> {
        let file = self.file.get().ok_or("this one has no place for a pairing")?;
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let done = match (v["link"].as_str(), v["forget"].as_str()) {
            (Some(link), _) => match bare(link) {
                // An address that can't be read isn't the same as none: the code may be for another computer.
                Some(code) => match &v["at"] {
                    Value::Null => pair_with(file, code, "", HERE),
                    at => at.as_str().ok_or("that isn't an address".into()).and_then(|at| pair_with(file, code, at, HERE)),
                },
                None => pair(file, link, None),
            }.map(|name| format!("Connected to {name}.")),
            (_, Some(name)) => forget(file, name).map(|_| format!("Disconnected {name}. To end its sign-in too, remove frde_os in T3 Code's settings.")),
            _ => Err("there's nothing to do".into()),
        }?;
        // Whoever watches the old ones hears of it now, and not when it asks next.
        let _ = self.shared();
        Ok(done)
    }

    fn shared(&self) -> Result<Option<Arc<Shared>>, String> {
        let Some(file) = self.file.get() else { return Ok(None) };
        let stamp = fs::metadata(file).and_then(|m| m.modified()).ok();
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        if open.0 != stamp {
            if let Some(old) = open.1.take() {
                old.over.store(true, SeqCst);
                old.news.notify_all();
            }
            let accounts = accounts(&kept(file)?)?;
            open.1 = if accounts.is_empty() { None } else { Some(Shared::open(accounts, Instant::now())?) };
            open.0 = stamp;
        }
        Ok(open.1.clone())
    }

    /// The file of a picture in one of the person's threads.
    pub fn picture(&self, from: &str) -> Result<Vec<u8>, String> {
        self.shared()?.ok_or("this computer isn't paired with T3 Code yet")?.picture(from)
    }

    /// Answer one question of the machine. This can take until there is something new.
    pub fn answer(&self, v: &Value) -> (u16, String) {
        let ask = Ask::from(v);
        if ask.wants_pairing() {
            if self.pages.load(SeqCst) == 0 {
                return (409, "nobody has this screen open in a browser, and only there a link can be pasted".into());
            }
            self.wanted.fetch_add(1, SeqCst);
            return (200, "{}".into());
        }
        if ask.wants_files() {
            if self.screens.load(SeqCst) == 0 {
                return (409, "nobody has this screen open in a browser, and only there a file can be chosen".into());
            }
            self.files_wanted.fetch_add(1, SeqCst);
            return (200, "{}".into());
        }
        let since = Instant::now();
        loop {
            match self.shared() {
                Ok(Some(s)) => return s.answer(&ask),
                // Whoever watches hears of it as soon as someone pairs.
                Ok(None) if ask.can_wait() && since.elapsed() < UNPAIRED => thread::sleep(Duration::from_secs(1)),
                Ok(None) => return ask.unpaired(),
                Err(why) => {
                    // Whoever watches asks again at once.
                    thread::sleep(if ask.watch { DAMAGED } else { Duration::ZERO });
                    return (500, why);
                }
            }
        }
    }
}

fn kept(file: &Path) -> Result<Value, String> {
    match fs::read_to_string(file) {
        Ok(text) => fos_json::from_str(&text).map_err(|_| format!("{} is damaged. Delete it and pair again", file.display())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(json!({"computers": []})),
        Err(e) => Err(format!("{}: {e}", file.display())),
    }
}

fn accounts(v: &Value) -> Result<Vec<(String, Account)>, String> {
    v["computers"].as_array().into_iter().flatten().map(|c| {
        let text = |name: &str| c[name].as_str().ok_or("the pairing with T3 Code is damaged. Pair again".to_string());
        let key: Vec<u8> = c["key"].as_array().into_iter().flatten().filter_map(|b| b.as_u64()?.try_into().ok()).collect();
        Ok((text("name")?.into(), Account::new(Site::parse(text("url")?)?, text("token")?.into(), &key)?))
    }).collect()
}

/// Use a pairing link once, and keep what it gives in this file.
pub fn pair(file: &Path, link: &str, name: Option<&str>) -> Result<String, String> {
    let (site, code) = pairing(link)?;
    sign_in(file, site, &code, name)
}

/// The same with only the code. It doesn't say which computer it's for, and it's a key. So without an
/// address it only goes to T3 Code on this computer, and never to others to see whether it fits.
fn pair_with(file: &Path, code: &str, at: &str, here: &str) -> Result<String, String> {
    if !at.trim().is_empty() {
        return sign_in(file, address(at)?, code, None);
    }
    sign_in(file, Site::parse(here)?, code, None)
        .map_err(|why| format!("{why}. That was T3 Code on the computer that runs this system. If the code is from another one, fill in its address too, or paste the whole link"))
}

/// Returns the name it has now.
fn sign_in(file: &Path, site: Site, code: &str, name: Option<&str>) -> Result<String, String> {
    let key = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new()).map_err(|_| "this computer can't make a key")?;
    let mut all = kept(file)?;
    let mut account = Account::new(site.clone(), String::new(), key.as_ref())?;
    let (_, about) = account.ask("GET", "/.well-known/t3/environment", None, &[])?;
    let about: Value = fos_json::from_str(&about).map_err(|_| format!("there's no T3 Code at {}", site.origin()))?;
    let plain = |s: &str| s.chars().filter(|c| !c.is_control()).take(60).collect::<String>().trim().to_string();
    let name = plain(name.or(about["label"].as_str()).unwrap_or(&site.host));
    let name = if name.is_empty() { site.host.clone() } else { name };
    let token = account.trade(code, "urn:t3:params:oauth:token-type:environment-bootstrap").map_err(|(why, _)| why)?;
    // The link that a server prints when it starts gives a sign-in that can't go on. Better to hear that now.
    account.first.clone_from(&token);
    if let Err((_, false)) = account.token() {
        return Err("that link only lets someone in for an hour. Make one in T3 Code under Settings, Sharing & access, or with `t3 pair`".into());
    }
    let list = all["computers"].as_array_mut().ok_or("the pairing with T3 Code is damaged. Delete it and pair again")?;
    // Pairing again replaces the sign-in, and a name can stand for only one.
    list.retain(|c| c["name"] != *name && c["url"] != site.origin());
    list.push(json!({"name": name, "url": site.origin(), "token": token, "key": key.as_ref()}));
    connect::keep(file, &all)?;
    Ok(name)
}

fn forget(file: &Path, name: &str) -> Result<(), String> {
    let mut all = kept(file)?;
    let list = all["computers"].as_array_mut().ok_or("nothing is paired")?;
    let before = list.len();
    list.retain(|c| c["name"] != *name);
    if list.len() == before {
        return Err(format!("nothing called {name} is paired"));
    }
    connect::keep(file, &all)
}

const WARNING: &str = "The agents of T3 Code can run anything on your computer. Whoever can use this system, and whatever fools its agent, can then tell them what to do.";

pub fn run(args: &[String]) {
    let result = match args {
        [link] | [link, _] if link.contains("://") => {
            println!("{WARNING}\n\nType \"I understand\" to go on:");
            connect::agreed().and_then(|_| pair(&file(), link, args.get(1).map(String::as_str))).map(|name| {
                println!("Paired with {name}. If the system is running, it's there right away: open Threads, or ask it to install Threads.");
            })
        }
        [word, name] if word == "forget" => forget(&file(), name).map(|_| {
            println!("Forgot {name}. To end the sign-in too, remove this device in T3 Code's settings.");
        }),
        [] => kept(&file()).map(|all| {
            for c in all["computers"].as_array().into_iter().flatten() {
                println!("{}  {}", c["name"].as_str().unwrap_or("?"), c["url"].as_str().unwrap_or("?"));
            }
            println!("To add a computer, open Threads and press Connect a computer. Or run `t3 pair` there, and then here: ./os connect t3 <the link> [name]\nTo remove one: ./os connect t3 forget <name>");
        }),
        _ => Err("usage: ./os connect t3 [<pairing link> [name] | forget <name>]".into()),
    };
    if let Err(why) = result {
        eprintln!("{why}");
        exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fos_sim::t3::T3 as Fake;
    use ring::signature::{UnparsedPublicKey, ECDSA_P256_SHA256_FIXED};
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn links_that_pair() {
        let plain = |link: &str| pairing(link).map(|(s, code)| (s.origin(), code));
        let ok = |origin: &str, code: &str| Ok((origin.to_string(), code.to_string()));
        assert_eq!(plain("http://127.0.0.1:3773/pair#token=ABC"), ok("http://127.0.0.1:3773", "ABC"));
        assert_eq!(plain(" https://box.example/pair?token=A%20B \n"), ok("https://box.example", "A B"));
        assert_eq!(plain("http://laptop.tail1.ts.net:3773/pair#token=X"), ok("http://laptop.tail1.ts.net:3773", "X"));
        assert_eq!(plain("https://app.t3.codes/pair?host=https%3A%2F%2Fbox.example%2F#token=X"), ok("https://box.example", "X"));
        assert_eq!(plain("t3code://pair?url=http%3A%2F%2F100.64.3.4%3A3773%2Fpair%23token%3DX"), ok("http://100.64.3.4:3773", "X"));
        // Others on the way could read these, or they aren't what they seem.
        for bad in [
            "http://192.0.2.5:3773/pair#token=X", "http://box.example/pair#token=X", "http://100.128.0.1/pair#token=X", "http://evilts.net/#token=X",
            "https://app.t3.codes/pair?host=http%3A%2F%2F192.0.2.1#token=X", "https://a@b.example/#token=X", "ftp://127.0.0.1/#token=X", "https://box.example/pair",
            "https:///#token=X", "https://box.example:99999/#token=X", "t3code://pair", "", "#token=X",
        ] {
            assert!(pairing(bad).is_err(), "{bad}");
        }
        // The address that this computer has in its network is this computer.
        let way = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
        if way.connect("192.0.2.1:9").is_ok() {
            let mine = way.local_addr().unwrap().ip();
            assert!(plain(&format!("http://{mine}:3773/pair#token=X")).is_ok_and(|(at, _)| at == "http://127.0.0.1:3773" || trust::may_reach(false, mine)), "{mine}");
            // Also as people type it.
            assert!(address(&mine.to_string()).is_ok_and(|s| s.origin() == "http://127.0.0.1:3773" || trust::may_reach(false, mine)), "{mine}");
        }
        // A name that was private can lead somewhere else later.
        for (host, ok) in [("127.0.0.1", true), ("localhost", true), ("100.64.0.1", true), ("192.0.2.5", false), ("8.8.8.8", false)] {
            let site = |secure| Site { secure, host: host.into(), port: 80 };
            assert_eq!((site(false).places().is_ok(), site(true).places().is_ok()), (ok, true), "{host}");
        }
    }

    fn unbase64(s: &str) -> Vec<u8> {
        let of = |b: u8| b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_".iter().position(|c| *c == b).unwrap() as u32;
        let (mut out, mut bits, mut n) = (vec![], 0u32, 0);
        for b in s.bytes() {
            (bits, n) = (bits << 6 | of(b), n + 6);
            if n >= 8 {
                n -= 8;
                out.push((bits >> n) as u8);
            }
        }
        out
    }

    /// Whether this proves that who asks has the key, for exactly this request. Returns the key.
    fn proven(proof: &str, method: &str, at: &str, token: Option<&str>, used: &mut Vec<String>) -> Vec<u8> {
        let parts: Vec<&str> = proof.split('.').collect();
        let json = |p: &str| fos_json::from_slice::<Value>(&unbase64(p)).unwrap();
        let (head, claims) = (json(parts[0]), json(parts[1]));
        let mut key = vec![4];
        key.extend(unbase64(head["jwk"]["x"].as_str().unwrap()));
        key.extend(unbase64(head["jwk"]["y"].as_str().unwrap()));
        let said = format!("{}.{}", parts[0], parts[1]);
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &key).verify(said.as_bytes(), &unbase64(parts[2])).expect("the signature is good");
        assert_eq!((claims["htm"].as_str(), claims["htu"].as_str()), (Some(method), Some(at)));
        assert_eq!(claims["ath"].as_str().map(String::from), token.map(|t| base64url(digest::digest(&digest::SHA256, t.as_bytes()).as_ref())));
        let once = claims["jti"].as_str().unwrap().to_string();
        assert!(!used.contains(&once), "a proof is for once");
        used.push(once);
        key
    }

    /// How the server behaves.
    #[derive(Clone, Copy, PartialEq)]
    enum Mood { Fine, Refuses, Nonsense, Loose, Once }

    struct Server {
        t3: Fake,
        mood: Mood,
        key: Vec<u8>,
        used: Vec<String>,
        /// Cut every connection there is.
        cut: usize,
        connected: usize,
        /// The files that arrived.
        files: Vec<String>,
    }

    /// The parts of T3 Code's server that signing in needs, and its threads.
    fn server() -> (u16, Arc<Mutex<Server>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let all = Arc::new(Mutex::new(Server { t3: Fake::default(), mood: Mood::Fine, key: vec![], used: vec![], cut: 0, connected: 0, files: vec![] }));
        let shared = all.clone();
        thread::spawn(move || for tcp in listener.incoming().flatten() {
            let s = shared.clone();
            thread::spawn(move || serve(tcp, port, &s));
        });
        (port, all)
    }

    fn serve(mut tcp: TcpStream, port: u16, all: &Mutex<Server>) {
        let mut seen = [0; 4096];
        let n = tcp.peek(&mut seen).unwrap();
        let first = String::from_utf8_lossy(&seen[..n]).into_owned();
        if first.starts_with("GET /ws?") {
            let query = first.split([' ', '?']).nth(2).unwrap().to_string();
            let find = |name: &str| query.split('&').find_map(|p| p.strip_prefix(name)).unwrap().to_string();
            let mut socket = tungstenite::accept(tcp).unwrap();
            socket.get_ref().set_read_timeout(Some(Duration::from_millis(5))).unwrap();
            let cut = {
                let mut s = all.lock().unwrap();
                assert_eq!(find("wsTicket="), "ticket-secret");
                let mut used = core::mem::take(&mut s.used);
                assert_eq!(proven(&find("dpop="), "GET", &format!("http://127.0.0.1:{port}/ws"), Some("ticket-secret"), &mut used), s.key);
                s.used = used;
                s.t3.connect();
                s.connected += 1;
                s.cut
            };
            loop {
                let mut s = all.lock().unwrap();
                if s.cut != cut {
                    return;
                }
                for frame in s.t3.say() {
                    socket.send(Message::text(frame)).unwrap();
                }
                drop(s);
                match socket.read() {
                    Ok(Message::Text(t)) => all.lock().unwrap().t3.hear(&t),
                    Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                    Err(_) => return,
                    _ => {}
                }
            }
        }
        // Everything else is one short request.
        let (mut text, mut part) = (String::new(), [0; 4096]);
        tcp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let body = loop {
            let n = tcp.read(&mut part).unwrap_or(0);
            text.push_str(&String::from_utf8_lossy(&part[..n]));
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let length = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length: ").map(|n| n.parse().unwrap())).unwrap_or(0);
                if body.len() >= length || n == 0 {
                    break body.to_string();
                }
            } else if n == 0 {
                return;
            }
        };
        let header = |name: &str| text.lines().find_map(|l| l.split_once(": ").filter(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.to_string()));
        assert_eq!(header("host").unwrap(), format!("127.0.0.1:{port}"));
        let path = text.split(' ').nth(1).unwrap().to_string();
        let at = format!("http://127.0.0.1:{port}{path}");
        let mut s = all.lock().unwrap();
        let mut used = core::mem::take(&mut s.used);
        let (status, answer) = match (s.mood, path.as_str()) {
            (_, "/.well-known/t3/environment") => (200, json!({"label": "work\u{7}bench"}).to_string()),
            (Mood::Refuses, _) => (401, format!("no: {body}")),
            (Mood::Nonsense, _) => (200, format!("<html>{text}")),
            // A token that is good for whoever has it.
            (Mood::Loose, "/oauth/token") => (200, json!({"access_token": "loose", "token_type": "Bearer"}).to_string()),
            (_, "/oauth/token") => {
                let key = proven(&header("dpop").unwrap(), "POST", &at, None, &mut used);
                let token = if body.contains("subject_token=CODE&") {
                    s.key = key;
                    "first-secret"
                } else if s.mood == Mood::Once {
                    s.used = used;
                    drop(s);
                    let _ = write!(tcp, "HTTP/1.1 401 X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    return;
                } else {
                    assert!(body.contains("subject_token=first-secret&") && key == s.key, "{body}");
                    "token-secret"
                };
                (200, json!({"access_token": token, "token_type": "DPoP"}).to_string())
            }
            (_, place) if place.starts_with("/api/attachments/upload/") => {
                assert!(header("authorization").is_none() && header("dpop").is_none(), "the address is enough");
                let fine = s.t3.uploaded(place, body.len());
                s.files.push(body);
                (if fine { 204 } else { 404 }, String::new())
            }
            (_, place) if place.starts_with("/api/assets/") => {
                assert!(header("authorization").is_none() && header("dpop").is_none(), "the address is enough");
                if place.ends_with("notes.png") { (200, "secret notes".into()) } else if place.ends_with("gone") { (404, String::new()) } else { (200, "GIF89a and more".into()) }
            }
            (_, "/api/auth/websocket-ticket/rpc") => {
                assert_eq!(header("authorization").unwrap(), "DPoP token-secret");
                assert_eq!(proven(&header("dpop").unwrap(), "POST", &at, Some("token-secret"), &mut used), s.key);
                (200, json!({"ticket": "ticket-secret"}).to_string())
            }
            _ => (404, String::new()),
        };
        s.used = used;
        drop(s);
        let _ = write!(tcp, "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len());
    }

    fn folder(name: &str) -> PathBuf {
        let at = std::env::temp_dir().join(format!("fos-t3-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        at.join("t3.json")
    }
    fn ask(t: &T3, method: &str, url: &str, body: Value, watch: bool) -> (u16, Value) {
        let (status, text) = t.answer(&json!({"method": method, "url": url, "body": body.to_string(), "watch": watch}));
        assert!(!text.contains("secret") && !text.contains("eyJ"), "{text}");
        (status, fos_json::from_str(&text).unwrap_or(json!(text)))
    }

    /// Whoever set up a proxy for the web didn't mean this, and it could read along. The environment
    /// is that of a whole program, so this one runs itself again with another.
    #[test]
    fn a_proxy_hears_nothing() {
        const LINK: &str = "FOS_T3_TEST_LINK";
        if let Ok(link) = std::env::var(LINK) {
            let file = folder("proxy");
            pair(&file, &link, None).unwrap();
            fs::remove_dir_all(file.parent().unwrap()).unwrap();
            return;
        }
        let (port, _) = server();
        let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
        proxy.set_nonblocking(true).unwrap();
        let at = format!("http://{}", proxy.local_addr().unwrap());
        let mut again = std::process::Command::new(std::env::current_exe().unwrap());
        again.args(["--exact", "t3::tests::a_proxy_hears_nothing"]).env(LINK, format!("http://127.0.0.1:{port}/pair#token=CODE"));
        ["http_proxy", "HTTP_PROXY", "https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"].iter().for_each(|name| { again.env(name, &at); });
        let done = again.env_remove("no_proxy").env_remove("NO_PROXY").output().unwrap();
        assert!(proxy.accept().is_err(), "the proxy was asked");
        let said = String::from_utf8_lossy(&done.stdout);
        assert!(done.status.success() && said.contains("1 passed"), "{said}");
    }

    /// A picture comes from T3 Code without the sign-in, and nothing that isn't one comes this way.
    #[test]
    fn pictures_from_a_thread() {
        let (port, _) = server();
        let file = folder("pictures");
        let t = T3::default();
        t.paired_in(file.clone());
        pair(&file, &format!("http://127.0.0.1:{port}/pair#token=CODE"), None).unwrap();
        let thread = ask(&t, "GET", "t3://threads", json!(null), false).1["threads"][0]["id"].as_str().unwrap().to_string();
        let get = |what: &str| crate::pictures::answer(&t, json!({"from": format!("t3://threads/{thread}/pictures{what}")}).to_string().as_bytes());
        assert_eq!(get("/shot-1"), ("200 OK", b"GIF89a and more".to_vec()));
        assert_eq!(get("?path=out%2Fa.gif").0, "200 OK");
        for (what, status) in [("?path=notes.png", "415 Unsupported Media Type"), ("/gone", "502 Bad Gateway"), ("/missing", "502 Bad Gateway"), ("", "502 Bad Gateway")] {
            let (got, body) = get(what);
            let said = String::from_utf8_lossy(&body);
            assert!(got == status && !said.contains("secret") && !said.contains("signed"), "{what}: {got} {said}");
        }
        fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }

    /// From a pairing link to a message that arrives, over a real socket, also after the connection broke.
    #[test]
    fn pairing_and_talking() {
        let (port, server) = server();
        let file = folder("talk");
        let t = T3::default();
        assert_eq!(ask(&t, "GET", "t3://threads", json!(null), false).0, 424, "it doesn't know of any pairing");
        t.paired_in(file.clone());
        assert_eq!(ask(&t, "GET", "t3://threads", json!(null), false).0, 424);
        assert_eq!(pair(&file, &format!("http://127.0.0.1:{port}/pair#token=CODE"), None).unwrap(), "workbench");
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        let (status, list) = ask(&t, "GET", "t3://threads", json!(null), false);
        assert_eq!((status, &list["threads"][0]["title"]), (200, &json!("Fix the login page")));
        let thread = list["threads"][0]["id"].as_str().unwrap().to_string();
        let send = |n: u32| ask(&t, "PUT", &format!("t3://threads/{thread}/send"), json!({"id": format!("message-{n}"), "text": format!("Hello {n}")}), false);
        assert_eq!(send(1).0, 200);
        // Whoever watches hears of what happens there.
        let after = format!("t3://threads?after={}", list["cursor"].as_str().unwrap());
        assert_eq!(ask(&t, "GET", &after, json!(null), true).0, 200);
        // The connection breaks, and comes back by itself.
        server.lock().unwrap().cut += 1;
        let since = Instant::now();
        while server.lock().unwrap().connected < 2 {
            assert!(since.elapsed() < Duration::from_secs(20), "it never came back");
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!((send(1).0, send(2).0), (200, 200));
        let messages: Vec<String> = server.lock().unwrap().t3.messages.iter().map(|(_, m)| m.clone()).collect();
        assert_eq!(messages, ["Hello 1", "Hello 2"]);
        // Pairing again takes the place of the first time.
        pair(&file, &format!("http://127.0.0.1:{port}/pair#token=CODE"), Some("Desk")).unwrap();
        let kept: Value = fos_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!((kept["computers"].as_array().unwrap().len(), &kept["computers"][0]["name"]), (1, &json!("Desk")));
        assert_eq!(ask(&t, "GET", "t3://threads", json!(null), false).1["about"]["machines"][0]["name"], "Desk");
        fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }

    /// A file from the page to T3 Code: only once an app says what it's for, and nobody else hears what is in it.
    #[test]
    fn a_file_from_the_page() {
        let (port, server) = server();
        let (file, t) = (folder("files"), &T3::default());
        t.paired_in(file.clone());
        let about = |size: usize| json!({"name": "a.txt", "type": "text/plain", "size": size});
        let never = |_: usize| -> Option<Vec<u8>> { panic!("nobody took it") };
        assert!(t.add(&about(5), never).unwrap_err().contains("connect a computer"));
        pair(&file, &format!("http://127.0.0.1:{port}/pair#token=CODE"), None).unwrap();
        assert_eq!(ask(t, "PUT", "t3://files", json!({}), false).0, 409, "nobody would see the question");
        // A page that others could read along with can be asked for files, but not for a link.
        let mut page = t.page(false);
        assert_eq!((ask(t, "PUT", "t3://files", json!({}), false).0, ask(t, "PUT", "t3://pairing", json!({}), false).0), (200, 409));
        assert_eq!((page.files_wanted(), page.files_wanted(), page.wanted()), (true, false, false));

        let list = ask(t, "GET", "t3://threads", json!(null), false).1;
        let thread = list["threads"][0]["id"].as_str().unwrap();
        let news = |cursor: &Value| ask(t, "GET", &format!("t3://threads?after={}", cursor.as_str().unwrap()), json!(null), true).1;
        assert!(t.add(&about(5), never).unwrap_err().contains("Open a thread"));
        // An app takes the next ones, as Threads does, and hears how they end.
        let taking = |bytes: Option<&'static str>, size: usize| thread::scope(|all| {
            let cursor = ask(t, "GET", "t3://threads", json!(null), false).1["cursor"].clone();
            let news = &news;
            let app = all.spawn(move || {
                let mut at = news(&cursor);
                loop {
                    let f = at["files"][0].clone();
                    match f["state"].as_str() {
                        Some("new") => assert_eq!(ask(t, "PUT", &format!("t3://files/{}", f["id"].as_str().unwrap()), json!({"id": "take-it-1", "to": thread}), false).0, 200),
                        Some("here" | "failed") => return f,
                        _ => {}
                    }
                    at = news(&at["cursor"]);
                }
            });
            t.add(&about(size), |n| { assert_eq!(n, size); bytes.map(|b| b.as_bytes().to_vec()) }).unwrap();
            app.join().unwrap()
        });
        let here = taking(Some("Hello"), 5);
        assert_eq!((&here["state"], &here["place"]), (&json!("here"), &json!("pending-0")));
        assert_eq!(server.lock().unwrap().files, ["Hello"]);
        // The page goes away in the middle.
        assert_eq!(taking(None, 5)["why"], "the page was closed before all of it came");
        // What isn't as long as was said is refused there.
        let short = taking(Some("Hel"), 5);
        assert_eq!((&short["state"], &short["why"]), (&json!("failed"), &json!("T3 Code keeps no place for it any more. Add it once more")));
        assert!(t.shared().unwrap().unwrap().files.lock().unwrap().is_empty());
        // While its computer is off, a file isn't kept forever either. This one came a minute ago.
        server.lock().unwrap().mood = Mood::Refuses;
        let off = Shared::open(accounts(&kept(&file).unwrap()).unwrap(), Instant::now() - Duration::from_secs(60)).unwrap();
        let late = off.bridge().offer(0, "a.txt", "text/plain", 9).unwrap();
        off.bridge().ask(0, &Ask { method: "PUT".into(), url: format!("t3://files/{late}"), body: json!({"id": "take-it-1", "to": thread}).to_string(), watch: false });
        off.files.lock().unwrap().insert(late.clone(), vec![0; 9]);
        assert!(off.bridge().waits(&late));
        let since = Instant::now();
        while off.bridge().waits(&late) || !off.files.lock().unwrap().is_empty() {
            assert!(since.elapsed() < Duration::from_secs(10), "it's kept for nobody");
            thread::sleep(TURN);
        }
        off.over.store(true, SeqCst);
        fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }

    /// Without a command: the machine wants a link, a page asks for it, and the machine only hears that it's paired.
    #[test]
    fn a_link_pasted_on_the_page() {
        let (port, server) = server();
        let (file, t) = (folder("page"), T3::default());
        t.paired_in(file.clone());
        let want = || ask(&t, "PUT", "t3://pairing", json!({}), false).0;
        assert_eq!(want(), 409, "nobody would see the question");
        let (mut one, mut two) = (t.page(true), t.page(true));
        assert!(!one.wanted());
        assert_eq!(want(), 200);
        assert_eq!((one.wanted(), one.wanted(), two.wanted()), (true, false, true));
        let link = format!("http://127.0.0.1:{port}/pair#token=CODE");
        for bad in ["", "hello", "https://CODE", "http://192.0.2.1/pair#token=CODE"] {
            let why = t.change(&json!({"link": bad})).unwrap_err();
            assert!(!why.contains("CODE"), "{why}");
        }
        // A code alone goes where the person says, and nowhere else, also not when that isn't somewhere it may go.
        for bad in [json!("http://192.0.2.1"), json!("CODE"), json!("nobody@127.0.0.1")] {
            let why = t.change(&json!({"link": "CODE", "at": bad})).unwrap_err();
            assert!(!why.to_uppercase().contains("CODE@") && !why.contains("CODE isn't") && !why.contains("computer that runs this system"), "{bad}: {why}");
        }
        for odd in [json!(3773), json!([format!("127.0.0.1:{port}")])] {
            let why = t.change(&json!({"link": "CODE", "at": odd})).unwrap_err();
            assert!(!why.contains("computer that runs this system"), "it isn't as if there was none: {why}");
        }
        assert!(server.lock().unwrap().key.is_empty(), "it was given to nobody so far");
        assert_eq!(t.change(&json!({"link": "CODE", "at": format!("127.0.0.1:{port}")})).unwrap(), "Connected to workbench.");
        // The server knows one key at a time, so this one has to be in before there's another.
        assert_eq!(ask(&t, "GET", "t3://threads", json!(null), false).0, 200);
        t.change(&json!({"forget": "workbench"})).unwrap();
        assert_eq!(t.change(&json!({"link": link})).unwrap(), "Connected to workbench.");
        assert_eq!(t.computers().unwrap(), ["workbench"]);
        assert_eq!(ask(&t, "GET", "t3://threads", json!(null), false).0, 200);
        // It asks for one more, and can end this one. Who watches hears of that at once.
        assert_eq!(want(), 200);
        let old = t.shared().unwrap().unwrap();
        assert_eq!(t.change(&json!({"link": link})).unwrap(), "Connected to workbench.");
        assert!(old.over.load(SeqCst));
        assert!(t.change(&json!({"forget": "other"})).is_err());
        t.change(&json!({"forget": "workbench"})).unwrap();
        assert_eq!(ask(&t, "GET", "t3://threads?after=x", json!(null), true).0, 424, "whoever knows threads hears that they're gone");
        assert!(t.computers().unwrap().is_empty());
        assert_eq!(ask(&t, "GET", "t3://threads", json!(null), false).0, 424);
        drop((one, two));
        assert_eq!(want(), 409);
        fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }

    /// Only the code: it goes to T3 Code on this computer, or where the person says, and nowhere else.
    #[test]
    fn a_code_without_its_link() {
        for (text, code) in [(" ABCD2345WXYZ\n", Some("ABCD2345WXYZ")), ("AB-CD_2", Some("AB-CD_2")), ("", None), ("two words", None), ("http://127.0.0.1/pair#token=X", None), ("box.example", None)] {
            assert_eq!(bare(text), code, "{text}");
        }
        let at = |text: &str| address(text).map(|s| s.origin());
        for (text, origin) in [
            ("box.tail1.ts.net", "http://box.tail1.ts.net:3773"), ("100.64.3.4:4000", "http://100.64.3.4:4000"), (" localhost/ ", "http://localhost:3773"),
            ("a.t3.example", "https://a.t3.example"), ("https://box.tail1.ts.net/pair", "https://box.tail1.ts.net"), ("box.tail1.ts.net:3773/pair#token=X", "http://box.tail1.ts.net:3773"),
        ] {
            assert_eq!(at(text).as_deref(), Ok(origin), "{text}");
        }
        for bad in ["", "http://192.0.2.5:3773", "a b", "http://box.example/pair#token=SECRET", "nobody@box.example", "SECRET", "secret:3773"] {
            assert!(!at(bad).unwrap_err().to_uppercase().contains("SECRET"), "{bad}");
        }

        let ((port, one), (other, two)) = (server(), server());
        let (file, here) = (folder("code"), format!("http://127.0.0.1:{port}"));
        one.lock().unwrap().mood = Mood::Refuses;
        let why = pair_with(&file, "CODE", "", &here).unwrap_err();
        assert!(why.contains("used already") && why.contains("address") && !why.contains("CODE"), "{why}");
        one.lock().unwrap().mood = Mood::Once;
        let why = pair_with(&file, "CODE", "", &here).unwrap_err();
        assert!(why.contains("for an hour"), "the reason stays: {why}");
        assert!(two.lock().unwrap().key.is_empty() && !file.exists());
        assert_eq!(pair_with(&file, "CODE", &format!("127.0.0.1:{other}"), &here).unwrap(), "workbench");
        one.lock().unwrap().mood = Mood::Fine;
        assert_eq!(pair_with(&file, "CODE", " ", &here).unwrap(), "workbench");
        let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let why = pair_with(&file, "CODE", "", &format!("http://{nobody}")).unwrap_err();
        assert!(why.contains("can't be reached") && !why.contains("CODE"), "{why}");
        fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }

    /// A server that says no, or sends back what it was sent, gets nothing of ours into an answer or a message.
    #[test]
    fn servers_that_give_it_away() {
        let (port, server) = server();
        let (file, link) = (folder("bad"), format!("http://127.0.0.1:{port}/pair#token=CODE"));
        for mood in [Mood::Refuses, Mood::Nonsense, Mood::Loose, Mood::Once] {
            server.lock().unwrap().mood = mood;
            let why = pair(&file, &link, None).unwrap_err();
            assert!(!why.contains("CODE") && !why.contains("eyJ") && !file.exists(), "{why}");
        }
        server.lock().unwrap().mood = Mood::Fine;
        pair(&file, &link, None).unwrap();
        for mood in [Mood::Refuses, Mood::Nonsense] {
            server.lock().unwrap().mood = mood;
            let t = T3::default();
            t.paired_in(file.clone());
            let since = Instant::now();
            // It takes a moment until the first try has failed.
            let why = loop {
                let (status, why) = ask(&t, "GET", "t3://agents", json!(null), false);
                assert!(status == 503 || status == 504, "{status} {why}");
                if !why.to_string().contains("onnecting") || since.elapsed() > Duration::from_secs(10) {
                    break why;
                }
                thread::sleep(Duration::from_millis(50));
            };
            println!("{why}");
        }
        // A damaged file is never a way in.
        fs::write(&file, r#"{"computers": [{"name": "x", "url": "http://192.0.2.1", "token": "first-secret", "key": []}]}"#).unwrap();
        let t = T3::default();
        t.paired_in(file.clone());
        assert_eq!(ask(&t, "GET", "t3://threads", json!(null), false).0, 500);
        // Whoever watches would ask again at once, so that answer takes its time.
        let since = Instant::now();
        assert_eq!(ask(&t, "GET", "t3://threads", json!(null), true).0, 500);
        assert!(since.elapsed() >= DAMAGED);
        fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }
}
