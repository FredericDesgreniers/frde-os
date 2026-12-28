//! T3 Code on the person's computers. What proves who we are stays on this
//! one: the machine asks for threads and never sees a key or an address.
//!
//! Pairing works as with a phone: a link that works once makes a sign-in, bound
//! to a key that we make here, so the token alone is worth nothing.
use crate::connect;
use fos_t3::{Ask, Bridge};
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
    signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING},
};
use rustls::{crypto::CryptoProvider, pki_types::ServerName, ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use serde_json::{json, Value};
use std::{
    fs,
    io::{ErrorKind, Read, Write},
    net::{IpAddr, Ipv4Addr, TcpStream, ToSocketAddrs},
    path::{Path, PathBuf},
    process::exit,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Arc, Condvar, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
use tungstenite::{protocol::WebSocketConfig, Message, WebSocket};

/// How soon something to send leaves, at the latest.
const TURN: Duration = Duration::from_millis(20);
/// How long a question that watches waits for someone to pair.
const UNPAIRED: Duration = Duration::from_secs(25);
/// Say something after this long, so that the other side has to answer.
const PING: Duration = Duration::from_secs(20);
const SILENCE: Duration = Duration::from_secs(50);
/// A token is good for an hour.
const RENEW: Duration = Duration::from_secs(45 * 60);
const REACH: Duration = Duration::from_secs(10);
/// The largest frame to take. A long thread's first one can have several megabytes.
const MOST: usize = 128 << 20;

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
        let site = Site { secure, host, port };
        if !site.secure && !site.private() {
            return Err(format!("{} isn't encrypted, so others could read along. Use an address that starts with https://, one of Tailscale, or this computer's own", site.origin()));
        }
        Ok(site)
    }

    /// This computer itself, or Tailscale, which encrypts everything.
    fn private(&self) -> bool {
        match self.host.parse::<Ipv4Addr>() {
            Ok(ip) => ip.is_loopback() || (ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64),
            Err(_) => self.host == "localhost" || self.host.ends_with(".ts.net"),
        }
    }

    fn origin(&self) -> String {
        let usual = self.port == if self.secure { 443 } else { 80 };
        let port = if usual { String::new() } else { format!(":{}", self.port) };
        format!("http{}://{}{port}", if self.secure { "s" } else { "" }, self.host)
    }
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

    /// One request, and the status and text of its answer. The text may hold a secret.
    fn ask(&self, method: &str, path: &str, token: Option<&str>, form: &[(&str, &str)]) -> Result<(u16, String), String> {
        let tls = ureq::tls::TlsConfig::builder().unversioned_rustls_crypto_provider(provider()).build();
        let config = ureq::Agent::config_builder().tls_config(tls).timeout_global(Some(Duration::from_secs(20))).http_status_as_error(false).max_redirects(0).build();
        let agent = ureq::Agent::from(config);
        let at = format!("{}{path}", self.site.origin());
        let proof = self.proof(method, path.split('?').next().unwrap_or(path), token)?;
        let bearer = token.map(|t| format!("DPoP {t}")).unwrap_or_default();
        let failed = |e: ureq::Error| format!("{} can't be reached: {e}", self.site.origin());
        let mut r = if method == "GET" {
            agent.get(at).header("dpop", proof).header("authorization", bearer).call().map_err(failed)?
        } else {
            let ask = agent.post(at).header("dpop", proof);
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
        let v: Value = serde_json::from_str(&text).unwrap_or_default();
        match (status, v["access_token"].as_str()) {
            (200, Some(t)) if v["token_type"].as_str().is_some_and(|k| k.eq_ignore_ascii_case("dpop")) => Ok(t.into()),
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
            (if more { why } else { "the sign-in has ended. Pair again with `./os connect t3` on the computer that runs this one".into() }, more)
        })?;
        *kept = Some((new.clone(), Instant::now()));
        Ok(new)
    }

    fn socket(&self) -> Result<WebSocket<Pipe>, Fault> {
        let token = self.token()?;
        let (status, text) = self.ask("POST", "/api/auth/websocket-ticket/rpc", Some(&token), &[]).map_err(again)?;
        if status == 401 {
            *self.token.lock().unwrap() = None;
        }
        let v: Value = serde_json::from_str(&text).unwrap_or_default();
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
        let mut last = Err(format!("nothing is called {}", site.host));
        for at in (site.host.as_str(), site.port).to_socket_addrs().map_err(cant)? {
            // The name may have been given another meaning since we were paired.
            if !site.secure && !matches!(at.ip(), IpAddr::V4(ip) if ip.is_loopback() || (ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64)) && !at.ip().is_loopback() {
                last = Err(format!("{} leads somewhere that isn't private", site.host));
                continue;
            }
            match TcpStream::connect_timeout(&at, REACH) {
                Ok(tcp) => {
                    last = Ok(tcp);
                    break;
                }
                Err(e) => last = Err(cant(e)),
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
    news: Condvar,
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

    fn open(accounts: Vec<(String, Account)>) -> Result<Arc<Shared>, String> {
        let mut word = [0; 8];
        SystemRandom::new().fill(&mut word).map_err(|_| "this computer can't make random numbers")?;
        let names: Vec<String> = accounts.iter().map(|(name, _)| name.clone()).collect();
        let bridge = Mutex::new(Bridge::new(&base64url(&word), &names));
        let shared = Arc::new(Shared { bridge, news: Condvar::new(), over: AtomicBool::new(false), start: Instant::now() });
        for (n, (_, account)) in accounts.into_iter().enumerate() {
            let s = shared.clone();
            thread::spawn(move || s.stay_connected(n, &Arc::new(account)));
        }
        Ok(shared)
    }

    fn stay_connected(&self, n: usize, account: &Arc<Account>) {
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
                thread::sleep(Duration::from_millis(250));
            }
        }
    }

    /// Make a connection and keep it until it breaks. Says why it did.
    fn talk(&self, n: usize, account: &Arc<Account>) -> Fault {
        let mut socket = match account.socket() {
            Ok(s) => s,
            Err(f) => return f,
        };
        self.bridge().up(n);
        let (mut heard, mut said) = (Instant::now(), Instant::now());
        while !self.over.load(SeqCst) {
            let (out, fetches) = {
                let mut b = self.bridge();
                b.tidy(self.now());
                (b.say(n), b.fetches(n))
            };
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

    fn fetch(&self, account: &Account, f: &fos_t3::Fetch) {
        let page = account.token().map_err(|(why, _)| why).and_then(|t| match account.ask("GET", &f.path, Some(&t), &[])? {
            (200, text) => Ok(text),
            (status, _) => Err(format!("T3 Code answered {status}")),
        });
        self.bridge().fetched(f.ticket, page.as_deref().map_err(String::as_str));
        self.news.notify_all();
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
pub struct T3 {
    file: PathBuf,
    open: Mutex<(Option<SystemTime>, Option<Arc<Shared>>)>,
}

impl T3 {
    pub fn at(file: PathBuf) -> T3 {
        T3 { file, open: Mutex::new((None, None)) }
    }

    fn shared(&self) -> Result<Option<Arc<Shared>>, String> {
        let stamp = fs::metadata(&self.file).and_then(|m| m.modified()).ok();
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        if open.0 != stamp {
            if let Some(old) = open.1.take() {
                old.over.store(true, SeqCst);
                old.news.notify_all();
            }
            let accounts = accounts(&kept(&self.file)?)?;
            open.1 = if accounts.is_empty() { None } else { Some(Shared::open(accounts)?) };
            open.0 = stamp;
        }
        Ok(open.1.clone())
    }

    /// Answer one question of the machine. This can take until there is something new.
    pub fn answer(&self, v: &Value) -> (u16, String) {
        let text = |name: &str| v[name].as_str().unwrap_or("").to_string();
        let ask = Ask { method: text("method"), url: text("url"), body: text("body"), watch: v["watch"] == true };
        let since = Instant::now();
        loop {
            match self.shared() {
                Ok(Some(s)) => return s.answer(&ask),
                // Whoever watches hears of it as soon as someone pairs.
                Ok(None) if ask.watch && since.elapsed() < UNPAIRED => thread::sleep(Duration::from_secs(1)),
                Ok(None) if ask.watch => return (204, String::new()),
                Ok(None) => return (424, "this computer isn't paired with T3 Code yet".into()),
                Err(why) => return (500, why),
            }
        }
    }
}

fn kept(file: &Path) -> Result<Value, String> {
    match fs::read_to_string(file) {
        Ok(text) => serde_json::from_str(&text).map_err(|_| format!("{} is damaged. Delete it and pair again", file.display())),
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
    let key = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new()).map_err(|_| "this computer can't make a key")?;
    let mut all = kept(file)?;
    let account = Account::new(site.clone(), String::new(), key.as_ref())?;
    let (_, about) = account.ask("GET", "/.well-known/t3/environment", None, &[])?;
    let about: Value = serde_json::from_str(&about).map_err(|_| format!("there's no T3 Code at {}", site.origin()))?;
    let plain = |s: &str| s.chars().filter(|c| !c.is_control()).take(60).collect::<String>().trim().to_string();
    let name = plain(name.or(about["label"].as_str()).unwrap_or(&site.host));
    let name = if name.is_empty() { site.host.clone() } else { name };
    let token = account.trade(&code, "urn:t3:params:oauth:token-type:environment-bootstrap").map_err(|(why, _)| why)?;
    let list = all["computers"].as_array_mut().ok_or("the pairing with T3 Code is damaged. Delete it and pair again")?;
    // Pairing again replaces the sign-in, and a name can stand for only one.
    list.retain(|c| c["name"] != *name && c["url"] != site.origin());
    list.push(json!({"name": name, "url": site.origin(), "token": token, "key": key.as_ref()}));
    connect::keep(file, &all)?;
    Ok(name)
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
        [forget, name] if forget == "forget" => kept(&file()).and_then(|mut all| {
            let list = all["computers"].as_array_mut().ok_or("nothing is paired")?;
            let before = list.len();
            list.retain(|c| c["name"] != **name);
            if list.len() == before {
                return Err(format!("nothing called {name} is paired"));
            }
            connect::keep(&file(), &all)?;
            println!("Forgot {name}. To end the sign-in too, remove this device in T3 Code's settings.");
            Ok(())
        }),
        [] => kept(&file()).map(|all| {
            for c in all["computers"].as_array().into_iter().flatten() {
                println!("{}  {}", c["name"].as_str().unwrap_or("?"), c["url"].as_str().unwrap_or("?"));
            }
            println!("To add a computer, run `t3 pair` there, and then here: ./os connect t3 <the link> [name]\nTo remove one: ./os connect t3 forget <name>");
        }),
        _ => Err("usage: ./os connect t3 [<pairing link> [name] | forget <name>]".into()),
    };
    if let Err(why) = result {
        eprintln!("{why}");
        exit(1);
    }
}

#[cfg(test)]
#[test]
#[ignore = "lab"]
fn lab() {
    let link = std::env::var("LAB").unwrap();
    let f = PathBuf::from(std::env::var("LABFILE").unwrap());
    if !link.is_empty() {
        println!("{:?}", pair(&f, &link, None));
    }
    let t = T3::at(f);
    let go = |m: &str, u: &str, b: &str, w: bool| {
        let s = Instant::now();
        let r = t.answer(&json!({"method": m, "url": u, "body": b, "watch": w}));
        println!("== {m} {u} {} ms, {} bytes\n{} {}", s.elapsed().as_millis(), r.1.len(), r.0, &r.1[..r.1.floor_char_boundary(3500)]);
        serde_json::from_str::<Value>(&r.1).unwrap_or_default()
    };
    let l = go("GET", "t3://threads", "", false);
    let id = l["threads"][0]["id"].as_str().unwrap().to_string();
    let c = go("GET", &format!("t3://threads/{id}"), "", false);
    go("GET", "t3://agents", "", false);
    go("GET", &format!("t3://threads/{id}/changes"), "", false);
    go("GET", "t3://search?q=poem", "", false);
    go("GET", &format!("t3://branches?project={}", l["about"]["projects"][0]["id"].as_str().unwrap()), "", false);
    let did = c["items"].as_array().unwrap().iter().find(|i| i["k"] == "did").unwrap()["id"].as_str().unwrap().to_string();
    go("GET", &format!("t3://threads/{id}/items/{}", connect::encode(&did)), "", false);
    if let Some(a) = c["items"].as_array().unwrap().iter().find(|i| i["k"] == "ask" && i["open"] == true) {
        go("PUT", &format!("t3://threads/{id}/answer"), &json!({"id": format!("lab{}", std::process::id()), "request": a["request"], "decision": "accept"}).to_string(), false);
    }
    go("PUT", &format!("t3://threads/{id}/send"), &json!({"id": format!("labs{}", std::process::id()), "text": "Say a haiku about boats, then list three boats in bold."}).to_string(), false);
    let mut at = c["cursor"].as_str().unwrap().to_string();
    for _ in 0..14 {
        let d = go("GET", &format!("t3://threads/{id}?after={at}"), "", true);
        if let Some(c) = d["cursor"].as_str() { at = c.into() }
        thread::sleep(Duration::from_millis(250));
    }
}
