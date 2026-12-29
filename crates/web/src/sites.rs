//! Which sites a web page may reach, and how politely: only services that offer
//! an API for this and allow it, at the pace that they ask for. The list, with
//! links to them, is `page/sites.json`. `harness` tells the model about them.
//! Besides those, there's the visitor's own Google account, once they sign in.
use fos_effects::{To, Wire};
use fos_net::{Failure, Request, Response, Url, MAX_BODY};
use fos_json::FromJson;
use std::collections::{BTreeMap, VecDeque};

/// Where the page finds what costs money: the model. Not a site, so it has no line.
pub const SERVICES: &str = "/os/api";
/// The same for a page that only shows a machine on another computer: next to the page itself, whose address is a key.
pub const BESIDE: &str = ".";
/// How long an answer counts for the same question.
const FRESH_MS: u64 = 60_000;
const MOST_FRESH: usize = 20;
const MOST_WAITING: usize = 40;
/// A sign-in counts for a little less than it says, so that it doesn't expire on its way.
pub const SPARE_MS: u64 = 60_000;
/// Where proof of who the visitor is may be shown.
const ACCOUNT_SITES: [&str; 2] = ["www.googleapis.com", "gmail.googleapis.com"];

#[derive(FromJson)]
struct Site {
    name: String,
    link: String,
    /// What it wants to read next to that link.
    #[json(default)]
    credit: Option<String>,
    /// What its addresses start with.
    starts: Vec<String>,
    /// Milliseconds between the starts of two requests.
    gap: u64,
    #[json(rename = "atOnce")]
    at_once: usize,
    /// The header in which it wants to know who we are.
    #[json(default)]
    says: Option<String>,
}

fn sites() -> Vec<Site> {
    fos_json::from_str(include_str!("../page/sites.json")).expect("sites.json is a list of sites")
}

/// Many of them ask for a link to where their data is from: a text and an address.
pub fn credits() -> Vec<(String, String)> {
    let maps = ("Maps by OpenFreeMap, © OpenMapTiles, data from OpenStreetMap".into(), "https://www.openstreetmap.org/copyright".into());
    sites().into_iter().map(|s| (s.credit.unwrap_or(s.name), s.link)).chain([maps]).collect()
}

/// An address in full, written so that a browser can't read it as another.
fn clear(address: &str) -> Option<(String, String)> {
    let url = Url::parse(address).ok()?;
    if url.port != if url.secure { 443 } else { 80 } {
        return None;
    }
    // A browser would walk up from these, to what isn't on the list.
    let path = url.path.split('?').next()?.to_ascii_lowercase().replace("%2e", ".");
    if path.contains('\\') || path.split('/').any(|part| part == "." || part == "..") {
        return None;
    }
    Some((format!("https://{}{}", url.host, url.path), path))
}

/// The site of an address and the address in full, if it's on the list.
fn find(sites: &[Site], address: &str) -> Option<(usize, String)> {
    let (mut full, path) = clear(address)?;
    let site = sites.iter().position(|s| s.starts.iter().any(|start| full.starts_with(start)))?;
    // Wikipedia only answers other pages that say who may read it.
    if path == "/w/api.php" && !full.contains("origin=") {
        full += if full.contains('?') { "&origin=*" } else { "?origin=*" };
    }
    Some((site, full))
}

/// Requests that the page carries out.
pub struct Fetches {
    sites: Vec<Site>,
    /// For each site, what waits for its turn, and when the next may start.
    lines: Vec<(VecDeque<(u64, Request)>, u64)>,
    new: Vec<(u64, Request)>,
    /// Those the page is busy with, and their site. Also those that nobody waits
    /// for any more, because the site is still busy with them.
    busy: BTreeMap<u64, (Request, Option<usize>)>,
    recent: VecDeque<(u64, String, Response)>,
    done: Vec<(u64, Result<Response, Failure>)>,
    /// The start of answers from our own server, and whether that is news.
    parts: BTreeMap<u64, (Vec<u8>, bool)>,
    pub now: u64,
    /// Proof of who the visitor is at Google, and until when. Only in memory, and never in an answer that is kept.
    google: Option<(String, u64)>,
}

impl Default for Fetches {
    fn default() -> Self {
        let sites = sites();
        let lines = sites.iter().map(|_| Default::default()).collect();
        Fetches { sites, lines, new: vec![], busy: BTreeMap::new(), recent: VecDeque::new(), done: vec![], parts: BTreeMap::new(), now: 0, google: None }
    }
}

impl Fetches {
    fn refuse(&mut self, id: u64, request: &Request, reason: String) {
        self.done.push((id, Err(Failure::of(request, false, reason))));
    }

    /// Let those go whose turn it is, and return everything that the page should start.
    pub fn due(&mut self, now: u64) -> Vec<(u64, Request)> {
        self.now = now;
        self.recent.retain(|(at, ..)| at + FRESH_MS > now);
        for (i, (line, next)) in self.lines.iter_mut().enumerate() {
            while let Some((id, request)) = line.front() {
                if let Some((.., answer)) = self.recent.iter().find(|(_, url, _)| *url == request.url) {
                    self.done.push((*id, Ok(answer.clone())));
                    line.pop_front();
                    continue;
                }
                let going = self.busy.values().filter(|(_, site)| *site == Some(i)).count();
                if going >= self.sites[i].at_once || now < *next {
                    break;
                }
                *next = now + self.sites[i].gap;
                let (id, request) = line.pop_front().expect("there is one");
                self.busy.insert(id, (request.clone(), Some(i)));
                self.new.push((id, request));
            }
        }
        std::mem::take(&mut self.new)
    }

    /// Whether there is proof of who the visitor is at Google, that still counts.
    pub fn knows_visitor(&self, now: u64) -> bool {
        self.google.as_ref().is_some_and(|(_, until)| now < *until)
    }

    /// The visitor signed in to Google in the page, for this many seconds.
    pub fn signed_in(&mut self, token: String, seconds: u64) {
        self.google = Some((token, self.now.saturating_add(seconds.saturating_mul(1000).saturating_sub(SPARE_MS))));
    }

    /// The part of our services that is here: proof of who the visitor is, and where it may be shown.
    fn pass(&self, now: u64, question: &[u8]) -> Response {
        let account = fos_json::from_slice::<fos_json::Value>(question).unwrap_or_default();
        let google = self.google.as_ref().filter(|(_, until)| account["account"] == "google" && now < *until);
        let (status, body) = match google {
            Some((token, _)) => (200, fos_json::json!({"token": token, "sites": ACCOUNT_SITES}).to_string()),
            None => (403, "Google isn't connected, or that was more than an hour ago. Refresh in the app asks to connect it".into()),
        };
        Response { status, headers: vec![], body: body.into_bytes(), truncated: false }
    }

    /// More of an answer that is still coming. Only our own server's are worth
    /// showing early. The whole answer comes at the end all the same.
    pub fn grew(&mut self, id: u64, more: &[u8]) {
        if self.busy.get(&id).is_some_and(|(r, _)| r.url.starts_with(SERVICES)) {
            let (part, news) = self.parts.entry(id).or_default();
            part.extend(&more[..more.len().min(MAX_BODY - part.len())]);
            *news = true;
        }
    }

    /// The page has an answer to one of its requests. Others are ignored.
    pub fn answered(&mut self, id: u64, mut r: Response) {
        let Some((request, site)) = self.busy.remove(&id) else { return };
        self.parts.remove(&id);
        r.truncated |= r.body.len() > MAX_BODY;
        r.body.truncate(MAX_BODY);
        if site.is_some() && r.status == 200 {
            self.recent.push_back((self.now, request.url, r.clone()));
            if self.recent.len() > MOST_FRESH {
                self.recent.pop_front();
            }
        }
        self.done.push((id, Ok(r)));
    }

    /// One of the page's requests got no answer.
    pub fn failed(&mut self, id: u64, reason: String) {
        if let Some((request, _)) = self.busy.remove(&id) {
            self.parts.remove(&id);
            self.done.push((id, Err(Failure::of(&request, true, reason))));
        }
    }
}

impl Wire for Fetches {
    fn start(&mut self, now: u64, id: u64, to: To, mut request: Request) {
        if to == To::Service && request.url.strip_prefix(SERVICES) == Some("/sign-in") {
            return self.done.push((id, Ok(self.pass(now, &request.body))));
        }
        // `effects` decides what that is, and gets it a few at a time.
        if to == To::Service || to == To::Streets {
            self.parts.remove(&id);
            self.busy.insert(id, (request.clone(), None));
            return self.new.push((id, request));
        }
        if request.method != "GET" {
            return self.refuse(id, &request, "this demo can only read from the web, with GET".into());
        }
        if to == To::Account {
            let Some((url, _)) = clear(&request.url) else {
                return self.refuse(id, &request, "that address can't be used with an account".into());
            };
            request.url = url;
            request.headers.retain(|(name, _)| name == "Authorization");
            self.busy.insert(id, (request.clone(), None));
            return self.new.push((id, request));
        }
        let Some((site, url)) = find(&self.sites, &request.url) else {
            let names: Vec<_> = self.sites.iter().map(|s| s.name.as_str()).collect();
            let why = format!("this demo only uses services that allow it, through their APIs: {}", names.join(", "));
            return self.refuse(id, &request, why);
        };
        if self.lines[site].0.len() >= MOST_WAITING {
            let why = format!("too many requests to {} at once", self.sites[site].name);
            return self.refuse(id, &request, why);
        }
        request.url = url;
        // None of these APIs needs any other, and a browser would first ask the site whether it may.
        request.headers = self.sites[site].says.iter().map(|h| (h.clone(), "frde-os-demo (https://frde.me/os)".into())).collect();
        self.lines[site].0.push_back((id, request));
    }
    fn keep(&mut self, _: u64, wanted: impl Fn(u64) -> bool) {
        for (line, _) in &mut self.lines {
            line.retain(|(id, _)| wanted(*id));
        }
    }
    fn finished(&mut self) -> Vec<(u64, Result<Response, Failure>)> {
        std::mem::take(&mut self.done)
    }
    fn growing(&mut self) -> Vec<(u64, Vec<u8>)> {
        let news = self.parts.iter_mut().filter(|(_, (_, news))| *news);
        news.map(|(id, (part, news))| {
            *news = false;
            (*id, part.clone())
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_apis_however_the_address_is_written() {
        let sites = Fetches::default().sites;
        let found = |a: &str| find(&sites, a).map(|(_, url)| url);
        let rates = "api.frankfurter.dev/v1/latest";
        for a in [rates.to_string(), format!("http://{rates}"), "https://API.frankfurter.dev:443/v1/latest#x".into()] {
            assert_eq!(found(&a), Some(format!("https://{rates}")), "{a}");
        }
        for bad in [
            "news.ycombinator.com", "https://en.wikipedia.org/wiki/Rust", "https://api.frankfurter.dev/v1/../x",
            "https://api.frankfurter.dev/v1/%2E%2e/x", "https://api.frankfurter.dev/v1/..", "https://api.frankfurter.dev/v1/..\\x",
            "https://api.frankfurter.dev.evil.test/v1/", "https://api.frankfurter.dev@evil.test/v1/", "https://u:p@api.frankfurter.dev/v1/latest",
            "https://api.frankfurter.dev:8080/v1/latest", "http://api.frankfurter.dev:443/v1/latest", "file:///etc/passwd", "", "http://localhost", "/os/api/model",
        ] {
            assert_eq!(found(bad), None, "{bad}");
        }
        let wiki = "https://en.wikipedia.org/w/api.php?action=query";
        assert_eq!(found(wiki), Some(format!("{wiki}&origin=*")));
        // A dot in a question is only a question.
        assert!(found("https://api.tvmaze.com/search/shows?q=a/../b").is_some());
    }

    #[test]
    fn the_model_hears_of_every_site() {
        let sites: Vec<fos_json::Value> = fos_json::from_str(include_str!("../page/sites.json")).unwrap();
        for s in sites {
            let line = fos_harness::IN_A_PAGE.lines().find(|l| l.starts_with(&format!("- {}. ", s["name"].as_str().unwrap()))).expect("a line about it");
            assert!(line.contains(s["credit"].as_str().unwrap_or("")), "{line}");
            assert!(s["starts"].as_array().unwrap().iter().any(|a| line.contains(a.as_str().unwrap())), "{line}");
        }
    }

    #[test]
    fn an_account_can_only_be_read_and_never_waits() {
        let mut f = Fetches::default();
        let ask = |f: &mut Fetches, id: u64, method: &str, url: &str| {
            let headers = vec![("X-Other".into(), "x".into()), ("Authorization".into(), "Bearer t".into())];
            f.start(0, id, To::Account, Request { method: method.into(), headers, ..Request::get(url) });
        };
        ask(&mut f, 1, "GET", "https://WWW.googleapis.com/calendar/v3/x?a=1#b");
        let due = f.due(0);
        assert_eq!(due[0].1.url, "https://www.googleapis.com/calendar/v3/x?a=1");
        assert_eq!(due[0].1.headers, [("Authorization".to_string(), "Bearer t".to_string())]);
        // Someone else's answer to the same question isn't theirs.
        f.answered(1, Response { status: 200, headers: vec![], body: b"private".to_vec(), truncated: false });
        f.finished();
        ask(&mut f, 2, "GET", "https://www.googleapis.com/calendar/v3/x?a=1");
        assert_eq!(f.due(0).len(), 1);
        for (method, url) in [("POST", "https://www.googleapis.com/x"), ("GET", "https://www.googleapis.com/..\\x"), ("GET", "https://www.googleapis.com:444/x"), ("GET", "")] {
            ask(&mut f, 3, method, url);
            assert!(f.due(0).is_empty() && f.finished()[0].1.as_ref().is_err_and(|e| !e.maybe), "{method} {url}");
        }
    }

    #[test]
    fn a_second_try_starts_with_nothing() {
        let mut f = Fetches::default();
        let ask = |f: &mut Fetches| f.start(0, 1, To::Service, Request::get("/os/api/model"));
        ask(&mut f);
        f.grew(1, b"ab");
        f.grew(2, b"nobody asked");
        f.grew(1, b"c");
        assert_eq!(f.growing(), [(1, b"abc".to_vec())]);
        assert_eq!(f.growing(), []);
        f.grew(1, &vec![0; MAX_BODY + 1]);
        assert_eq!(f.growing()[0].1.len(), MAX_BODY);
        ask(&mut f);
        f.grew(1, b"d");
        assert_eq!(f.growing(), [(1, b"d".to_vec())]);
    }

    #[test]
    fn requests_keep_to_the_pace_of_a_site() {
        let mut f = Fetches::default();
        let ask = |f: &mut Fetches, id: u64, n: u64| f.start(0, id, To::Site, Request::get(&format!("https://api.crossref.org/works?query={n}")));
        let answer = |body: &str| Response { status: 200, headers: vec![], body: body.into(), truncated: false };
        for id in 0..5 {
            ask(&mut f, id, id % 3);
        }
        let mut starts = vec![];
        for now in (0..8000).step_by(50) {
            for (id, _) in f.due(now) {
                starts.push(now);
                f.answered(id, answer("x"));
            }
        }
        // Three questions, since two were asked twice.
        assert_eq!(starts, [0, 1100, 2200]);
        assert_eq!(f.finished().len(), 5);

        // One that nobody waits for still keeps the site busy.
        ask(&mut f, 10, 10);
        ask(&mut f, 11, 11);
        assert_eq!(f.due(10_000).len(), 1);
        f.keep(0, |id| id == 11);
        assert!(f.due(20_000).is_empty());
        f.failed(10, "gone".into());
        assert_eq!(f.due(20_000).len(), 1);
        // A failure isn't kept, and an answer only for a minute.
        f.answered(11, answer("x"));
        f.finished();
        ask(&mut f, 12, 10);
        ask(&mut f, 13, 11);
        assert_eq!(f.due(90_000).len(), 1);

        for id in 100..200 {
            ask(&mut f, id, id);
        }
        let refused = f.finished();
        assert!(!refused.is_empty() && refused.iter().all(|(_, r)| r.as_ref().is_err_and(|f| !f.maybe)));
    }
}
