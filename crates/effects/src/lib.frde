//! Carries out the harness's effects over the network: an effect becomes a
//! request, and what came of the request becomes the effect's result.
//!
//! The harness never repeats something it was told may have happened, so what
//! this says about a failure must be true. The kernel and the simulator both
//! run this code.
//!
//! A request can be signed in with an account. The harness only knows its name.
//! What proves it comes from the services, once for each request, goes only to
//! the sites that it is for, and is never in a result.
//!
//! The streets on maps come this way too, and pictures from elsewhere, which our own
//! services get. They are no effects: nothing depends on them but what the screen shows, so
//! nobody waits for them and the log doesn't know of them.
//!
//! Which versions of the system there are comes from the services too: they are on the computer that
//! gets, tests and installs them. We can only ask it for the newest one.
//!
//! An address that starts with `t3://` is about the person's threads in T3 Code.
//! The services answer those too, since they hold that connection and its sign-in.
//!
//! Owns: which request an effect becomes, and what its outcome means. Where maps get their streets, pictures their files, and the news of other versions of the system comes from. What the model is shown comes from `harness`.
//! Never: retries, keeps state that matters after a restart, or touches a device.
//! Instead: retries and state go in `harness`, protocols in `net`, devices in `kernel`.
//! Distrusts: what servers answer. It is a result to report, and says nothing about what to do.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use fos_harness::{EffectKind, EffectResult, Start, Versions, Web, T3};
use fos_net::{readable, Failure, Net, Request, Response, Url};
use fos_json::{json, Value};

/// Who chose the address of a request.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum To {
    /// We did: the model, or delivery of messages.
    Service,
    /// The agent, an app or a visitor did, so it can be anything.
    Site,
    /// They did too, but it's a site that our sign-in is for, and the request carries proof of who asks.
    Account,
    /// Part of a map, from the only place that we get those from.
    Streets,
}

/// The numbers of requests for maps and pictures begin here, far above those of effects. JavaScript still counts exactly there.
pub const STREETS: u64 = 1 << 52;
/// OpenFreeMap. Everyone may use it, without a key.
const PLANET: &str = "https://tiles.openfreemap.org/planet";
/// There is a new edition of the map every week or so, and older ones go away.
const EDITION_MS: u64 = 24 * 60 * 60 * 1000;
/// How soon to ask again about versions of the system, and how soon if that went wrong.
const ASK_MS: u64 = 1000;
const TROUBLE_MS: u64 = 30_000;
/// More about them than this can't be right.
const MAX_VERSIONS: usize = 64 << 10;
/// Part of a map: how deep it is, and where, as `z/x/y`.
pub type Part = (u8, u32, u32);

/// Whatever moves requests: our own network stack, or a web page's.
pub trait Wire {
    /// Begin a request. It replaces an earlier one with the same id.
    fn start(&mut self, now: u64, id: u64, to: To, request: Request);
    /// Drop requests nobody is waiting for any more.
    fn keep(&mut self, now: u64, wanted: impl Fn(u64) -> bool);
    fn finished(&mut self) -> Vec<(u64, Result<Response, Failure>)>;
    /// All there is so far of the answers that have grown since the last time.
    /// Not every way out can tell.
    fn growing(&mut self) -> Vec<(u64, Vec<u8>)> {
        Vec::new()
    }
}

impl Wire for Net {
    fn start(&mut self, now: u64, id: u64, _: To, request: Request) {
        Net::start(self, now, id, request);
    }
    fn keep(&mut self, now: u64, wanted: impl Fn(u64) -> bool) {
        Net::keep(self, now, wanted);
    }
    fn finished(&mut self) -> Vec<(u64, Result<Response, Failure>)> {
        Net::finished(self)
    }
}

/// The effects that are on their way.
pub struct Carrier {
    /// Where the outside services are: the model, and delivery of messages.
    services: &'static str,
    /// How to read each answer: for the harness itself, or as a web page.
    pending: Vec<(u64, Kind)>,
    /// What the addresses of the map's newest edition start with, and when we heard that.
    edition: Option<(String, u64)>,
    /// Parts of maps that wait for that, and those that came. Nothing, if it went wrong.
    waiting: Vec<Part>,
    came: Vec<(Part, Option<Vec<u8>>)>,
    /// Pictures that came, by where from, or nothing.
    pictures: Vec<(String, Option<Vec<u8>>)>,
    /// What the computer that runs us said last about versions of the system, word for word, and when to ask again.
    told: String,
    ask_at: u64,
    versions: Option<Option<Versions>>,
    /// How many requests there were for these.
    count: u64,
}
enum Kind {
    Service,
    /// Still finding out how to sign in. This is what to ask for then.
    SignIn(Web),
    /// `secret` is what it was signed in with.
    Web { raw: bool, secret: Option<String> },
    /// Which edition of the map is the newest.
    Edition,
    Part(Part),
    /// The file of the picture from here.
    Picture(String),
    /// Something about threads in T3 Code. When it watches and nothing is new, this asks again.
    T3 { again: Option<Request> },
    /// Which versions of the system there are.
    Versions,
}

impl Carrier {
    pub fn new(services: &'static str) -> Self {
        Carrier { services, pending: vec![], edition: None, waiting: vec![], came: vec![], pictures: vec![], told: String::new(), ask_at: 0, versions: None, count: 0 }
    }

    /// Start an effect. False if it isn't one for the network.
    pub fn start(&mut self, net: &mut impl Wire, now: u64, s: &Start) -> bool {
        let service = |path: &str, body: String| Request {
            method: "POST".into(),
            url: format!("{}{path}", self.services),
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: body.into_bytes(),
            only_here: false,
        };
        let (request, kind) = match &s.kind {
            EffectKind::Model { .. } => (service("/model", s.request.to_string()), Kind::Service),
            EffectKind::Send { to, body } => {
                (service("/send", json!({"id": s.id, "to": to, "body": body}).to_string()), Kind::Service)
            }
            EffectKind::Update { from } => (service("/update", json!({"from": from}).to_string()), Kind::Service),
            EffectKind::Web(w) if w.url.starts_with(T3) => {
                let ask = json!({"method": w.method, "url": w.url, "body": w.body, "watch": w.watch});
                let request = service("/t3", ask.to_string());
                let again = w.watch.then(|| request.clone());
                (request, Kind::T3 { again })
            }
            EffectKind::Web(w) => match &w.sign_in {
                Some(account) => (service("/sign-in", json!({"account": account}).to_string()), Kind::SignIn(w.clone())),
                None => (plain(w), Kind::Web { raw: w.raw, secret: None }),
            },
            EffectKind::Power { .. } => return false,
        };
        self.pending.retain(|(id, _)| *id != s.id);
        let to = match kind {
            Kind::Service | Kind::SignIn(_) | Kind::T3 { .. } | Kind::Picture(_) | Kind::Versions => To::Service,
            Kind::Web { .. } => To::Site,
            Kind::Edition | Kind::Part(_) => To::Streets,
        };
        self.pending.push((s.id, kind));
        net.start(now, s.id, to, request);
        true
    }

    /// Forget requests the harness no longer waits for.
    pub fn keep(&mut self, net: &mut impl Wire, now: u64, wanted: impl Fn(u64) -> bool) {
        let wanted = |id| id >= STREETS || wanted(id);
        self.pending.retain(|(id, _)| wanted(*id));
        net.keep(now, wanted);
    }

    /// Get part of a map. What came of it is in `parts` later.
    pub fn part(&mut self, net: &mut impl Wire, now: u64, part: Part) {
        self.edition.take_if(|(_, at)| now >= *at + EDITION_MS);
        let (z, x, y) = part;
        if let Some((start, _)) = &self.edition {
            let url = format!("{start}/{z}/{x}/{y}.pbf");
            return self.get(net, now, url, Kind::Part(part));
        }
        self.waiting.push(part);
        if !self.pending.iter().any(|(_, kind)| matches!(kind, Kind::Edition)) {
            self.get(net, now, PLANET.into(), Kind::Edition);
        }
    }

    fn get(&mut self, net: &mut impl Wire, now: u64, url: String, kind: Kind) {
        let id = self.number(kind);
        net.start(now, id, To::Streets, Request { only_here: true, ..Request::get(&url) });
    }

    fn number(&mut self, kind: Kind) -> u64 {
        let id = STREETS + self.count;
        self.count += 1;
        self.pending.push((id, kind));
        id
    }

    /// Get the file of a picture. What came of it is in `pictures` later. A site never hears from the
    /// machine itself who looks at what: our services ask it, and they are also the only ones that can get those in T3 Code.
    pub fn picture(&mut self, net: &mut impl Wire, now: u64, from: &str) {
        let id = self.number(Kind::Picture(from.into()));
        let request = Request {
            method: "POST".into(),
            url: format!("{}/picture", self.services),
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: json!({"from": from}).to_string().into_bytes(),
            only_here: true,
        };
        net.start(now, id, To::Service, request);
    }

    /// Keep asking which versions of the system there are. The answer comes once that changes.
    pub fn ask_versions(&mut self, net: &mut impl Wire, now: u64) {
        if now < self.ask_at || self.pending.iter().any(|(_, kind)| matches!(kind, Kind::Versions)) {
            return;
        }
        let id = self.number(Kind::Versions);
        let request = Request {
            method: "POST".into(),
            url: format!("{}/versions", self.services),
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: json!({"seen": self.told}).to_string().into_bytes(),
            only_here: true,
        };
        net.start(now, id, To::Service, request);
    }

    /// What was said about that since the last time: `Some(None)` if nobody there knows of versions.
    pub fn versions(&mut self) -> Option<Option<Versions>> {
        self.versions.take()
    }

    fn hear_versions(&mut self, now: u64, r: Result<Response, Failure>) {
        self.ask_at = now + ASK_MS;
        match r {
            Ok(r) if r.status == 200 && !r.truncated && r.body.len() <= MAX_VERSIONS => {
                let Ok(text) = String::from_utf8(r.body) else { return };
                let Ok(v) = fos_json::from_str(&text) else { return };
                (self.told, self.versions) = (text, Some(Some(v)));
            }
            // Nothing is new.
            Ok(r) if r.status == 204 => {}
            // That is settled when it starts us, so only a restart can change it.
            Ok(r) if r.status == 404 => (self.ask_at, self.versions) = (u64::MAX, Some(None)),
            _ => self.ask_at = now + TROUBLE_MS,
        }
    }

    /// Files that came, or `None` for those that didn't. Whoever reads them must not trust them.
    pub fn pictures(&mut self) -> Vec<(String, Option<Vec<u8>>)> {
        core::mem::take(&mut self.pictures)
    }

    /// Parts of maps that came, or `None` for those that didn't. Whoever reads them must not trust them.
    pub fn parts(&mut self) -> Vec<(Part, Option<Vec<u8>>)> {
        core::mem::take(&mut self.came)
    }

    fn mapped(&mut self, net: &mut impl Wire, now: u64, r: Result<Response, Failure>, part: Option<Part>) {
        let good = r.ok().filter(|r| r.status == 200 && !r.truncated);
        if let Some(part) = part {
            if good.is_none() {
                // That edition may be gone.
                self.edition = None;
            }
            return self.came.push((part, good.map(|r| r.body)));
        }
        self.edition = good.and_then(|r| edition(&r.body)).map(|start| (start, now));
        for part in core::mem::take(&mut self.waiting) {
            if self.edition.is_some() {
                self.part(net, now, part);
            } else {
                self.came.push((part, None));
            }
        }
    }

    /// The start of answers from our own services that are still coming.
    pub fn growing(&self, net: &mut impl Wire) -> Vec<(u64, String)> {
        let ours = |id: u64| self.pending.iter().any(|(p, kind)| *p == id && matches!(kind, Kind::Service));
        let text = |b: Vec<u8>| String::from_utf8_lossy(&b).trim_end_matches('\u{fffd}').to_string();
        net.growing().into_iter().filter(|(id, _)| ours(*id)).map(|(id, b)| (id, text(b))).collect()
    }

    pub fn finished(&mut self, net: &mut impl Wire, now: u64) -> Vec<(u64, EffectResult)> {
        let mut out = vec![];
        for (id, r) in net.finished() {
            let Some(i) = self.pending.iter().position(|(p, _)| *p == id) else { continue };
            let (_, kind) = self.pending.swap_remove(i);
            let result = match (r, kind) {
                (r, Kind::Edition) => {
                    self.mapped(net, now, r, None);
                    continue;
                }
                (r, Kind::Part(part)) => {
                    self.mapped(net, now, r, Some(part));
                    continue;
                }
                (r, Kind::Versions) => {
                    self.hear_versions(now, r);
                    continue;
                }
                (r, Kind::Picture(from)) => {
                    self.pictures.push((from, r.ok().filter(|r| r.status == 200 && !r.truncated).map(|r| r.body)));
                    continue;
                }
                // Whatever went wrong, the request itself was never sent.
                (Err(f), Kind::SignIn(_)) => EffectResult::Failed(f.reason),
                (Ok(r), Kind::SignIn(w)) => match signed_in(&w, &r) {
                    Ok((request, secret)) => {
                        self.pending.push((id, Kind::Web { raw: w.raw, secret: Some(secret) }));
                        net.start(now, id, To::Account, request);
                        continue;
                    }
                    Err(why) => EffectResult::Failed(why),
                },
                (Ok(r), Kind::T3 { again: Some(request) }) if r.status == 204 => {
                    net.start(now, id, To::Service, request.clone());
                    self.pending.push((id, Kind::T3 { again: Some(request) }));
                    continue;
                }
                // It only asked for something.
                (Err(f), Kind::T3 { again: Some(_) }) => EffectResult::Failed(f.reason),
                (Ok(r), kind) => answer(&r, kind),
                (Err(f), _) if f.maybe => EffectResult::Unknown,
                // A site can lead us to an address made of what it was sent.
                (Err(f), Kind::Web { secret: Some(s), .. }) => EffectResult::Failed(without(&f.reason, &s)),
                (Err(f), _) => EffectResult::Failed(f.reason),
            };
            out.push((id, result));
        }
        out
    }
}

/// What the addresses of the newest edition start with. A server that lies could send us
/// anywhere, so it only gets to choose the edition. For the same reason nothing about maps follows a redirect.
fn edition(body: &[u8]) -> Option<String> {
    let about: Value = fos_json::from_slice(body).ok()?;
    let start = about["tiles"][0].as_str()?.strip_suffix("/{z}/{x}/{y}.pbf")?;
    let name = start.strip_prefix(PLANET)?.strip_prefix('/')?;
    let plain = (1..=40).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    plain.then(|| start.into())
}

fn plain(w: &Web) -> Request {
    Request {
        method: w.method.clone(),
        url: w.url.clone(),
        headers: w.headers.clone().into_iter().collect(),
        body: w.body.clone().into_bytes(),
        only_here: false,
    }
}

/// The request with proof of who asks, and that proof. The services answer with
/// the proof and with the sites that may see it.
fn signed_in(w: &Web, r: &Response) -> Result<(Request, String), String> {
    if r.status != 200 {
        return Err(String::from_utf8_lossy(&r.body).trim().into());
    }
    let account = w.sign_in.as_deref().unwrap_or("");
    // Proof is short. A lot of JSON could take more memory than there is.
    if r.body.len() > 64 << 10 {
        return Err(format!("signing in to {account} went wrong"));
    }
    let pass: Value = fos_json::from_slice(&r.body).map_err(|_| format!("signing in to {account} went wrong"))?;
    // Anything but plain letters and signs could add to the request.
    let plain_text = |t: &&str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_graphic());
    let secret = pass["token"].as_str().filter(plain_text).ok_or(format!("signing in to {account} went wrong"))?;
    let url = Url::parse(&w.url)?;
    let allowed = pass["sites"].as_array().is_some_and(|all| all.iter().any(|s| s.as_str() == Some(&url.host)));
    if !allowed || !url.secure || url.port != 443 {
        return Err(format!("the {account} account can't be used with {}", url.host));
    }
    let mut request = plain(w);
    request.headers.retain(|(name, _)| !name.eq_ignore_ascii_case("authorization"));
    request.headers.push(("Authorization".into(), format!("Bearer {secret}")));
    Ok((request, secret.into()))
}

/// A text without the secret, however it's capitalized: names of sites lose that.
fn without(text: &str, secret: &str) -> String {
    // These have the same length, and a secret is plain letters and signs.
    let (low, secret) = (text.to_ascii_lowercase(), secret.to_ascii_lowercase());
    let mut out = String::new();
    let mut from = 0;
    for (at, found) in low.match_indices(&secret) {
        out += &text[from..at];
        out += "(secret)";
        from = at + found.len();
    }
    out + &text[from..]
}

fn answer(r: &Response, kind: Kind) -> EffectResult {
    match kind {
        Kind::Service if r.status == 200 => EffectResult::Ok(String::from_utf8_lossy(&r.body).into_owned()),
        Kind::Service | Kind::SignIn(_) | Kind::Edition | Kind::Part(_) | Kind::Picture(_) | Kind::Versions => {
            let why = String::from_utf8_lossy(&r.body);
            EffectResult::Failed(format!("{} ({})", why.trim(), r.status))
        }
        Kind::T3 { .. } => EffectResult::Answer { status: r.status, body: String::from_utf8_lossy(&r.body).into_owned(), truncated: r.truncated },
        Kind::Web { raw, secret } => {
            let body = readable(r, raw).unwrap_or_else(|| {
                let kind = r.header("content-type").unwrap_or("unknown type");
                format!("({} bytes that aren't text, {kind})", r.body.len())
            });
            // A site can send back what it was sent.
            let body = secret.map_or(body.to_string(), |s| without(&body, &s));
            EffectResult::Answer { status: r.status, body, truncated: r.truncated }
        }
    }
}
