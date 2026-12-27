//! Which sites a web page may reach, and how politely: only services that offer
//! an API for this and allow it, at the pace that they ask for. The list, with
//! links to them, is `page/sites.json`. `harness` tells the model about them.
use fos_effects::{To, Wire};
use fos_net::{Failure, Request, Response, Url, MAX_BODY};
use serde::Deserialize;
use std::collections::{BTreeMap, VecDeque};

/// Where the page finds what costs money: the model. Not a site, so it has no line.
pub const SERVICES: &str = "/os/api";
/// How long an answer counts for the same question.
const FRESH_MS: u64 = 60_000;
const MOST_FRESH: usize = 20;
const MOST_WAITING: usize = 40;

#[derive(Deserialize)]
struct Site {
    name: String,
    /// What its addresses start with.
    starts: Vec<String>,
    /// Milliseconds between the starts of two requests.
    gap: u64,
    #[serde(rename = "atOnce")]
    at_once: usize,
    /// The header in which it wants to know who we are.
    #[serde(default)]
    says: Option<String>,
}

/// The site of an address and the address in full, if it's on the list.
fn find(sites: &[Site], address: &str) -> Option<(usize, String)> {
    let url = Url::parse(address).ok()?;
    if url.port != if url.secure { 443 } else { 80 } {
        return None;
    }
    // A browser would walk up from these, to what isn't on the list.
    let path = url.path.split('?').next()?.to_ascii_lowercase().replace("%2e", ".");
    if path.contains('\\') || path.split('/').any(|part| part == "." || part == "..") {
        return None;
    }
    let mut full = format!("https://{}{}", url.host, url.path);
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
    now: u64,
}

impl Default for Fetches {
    fn default() -> Self {
        let sites: Vec<Site> = serde_json::from_str(include_str!("../page/sites.json")).expect("sites.json is a list of sites");
        let lines = sites.iter().map(|_| Default::default()).collect();
        Fetches { sites, lines, new: vec![], busy: BTreeMap::new(), recent: VecDeque::new(), done: vec![], parts: BTreeMap::new(), now: 0 }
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

    /// More of an answer that is still coming. Only our own server's are worth
    /// showing early. The whole answer comes at the end all the same.
    pub fn grew(&mut self, id: u64, more: &[u8]) {
        if let Some((_, None)) = self.busy.get(&id) {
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
    fn start(&mut self, _: u64, id: u64, to: To, mut request: Request) {
        if to == To::Service {
            self.parts.remove(&id);
            self.busy.insert(id, (request.clone(), None));
            return self.new.push((id, request));
        }
        if request.method != "GET" {
            return self.refuse(id, &request, "this demo can only read from the web, with GET".into());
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
        let sites: Vec<serde_json::Value> = serde_json::from_str(include_str!("../page/sites.json")).unwrap();
        for s in sites {
            let line = fos_harness::IN_A_PAGE.lines().find(|l| l.starts_with(&format!("- {}. ", s["name"].as_str().unwrap()))).expect("a line about it");
            assert!(line.contains(s["credit"].as_str().unwrap_or("")), "{line}");
            assert!(s["starts"].as_array().unwrap().iter().any(|a| line.contains(a.as_str().unwrap())), "{line}");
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
