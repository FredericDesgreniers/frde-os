//! URLs, HTTP messages, and turning web pages into text an agent can read.
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};

/// Most of a response to download, so that an endless one can't fill the memory. No machine has room to keep more.
pub const MAX_BODY: usize = 8 << 20;
const MAX_HEAD: usize = 64 << 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    pub secure: bool,
    pub host: String,
    pub port: u16,
    /// Path and query, always starting with a slash.
    pub path: String,
}

impl Url {
    /// A missing scheme means https.
    pub fn parse(s: &str) -> Result<Url, String> {
        let s = s.trim();
        let (secure, rest) = match s.split_once("://") {
            Some((p, r)) if p.eq_ignore_ascii_case("https") => (true, r),
            Some((p, r)) if p.eq_ignore_ascii_case("http") => (false, r),
            Some(_) => return Err("only http and https addresses work".into()),
            None => (true, s),
        };
        let rest = rest.split('#').next().unwrap_or("");
        let cut = rest.find(['/', '?']).unwrap_or(rest.len());
        let (host, path) = rest.split_at(cut);
        let (host, port) = match host.rsplit_once(':') {
            Some((h, p)) => (h, p.parse().map_err(|_| "that port isn't a number".to_string())?),
            None => (host, if secure { 443 } else { 80 }),
        };
        let ok = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
        if host.is_empty() || host.len() > 253 || !host.chars().all(ok) || port == 0 {
            return Err("that isn't a web address I can use".into());
        }
        let mut path = String::from(if path.starts_with('/') { "" } else { "/" }) + path;
        if !path.bytes().all(|b| (0x21..0x7f).contains(&b)) {
            path = path.bytes().fold(String::new(), |mut p, b| {
                match b {
                    0x21..=0x7e => p.push(b as char),
                    _ => p += &format!("%{b:02X}"),
                }
                p
            });
        }
        Ok(Url { secure, host: host.to_ascii_lowercase(), port, path })
    }

    /// Where a redirect leads.
    pub fn join(&self, to: &str) -> Result<Url, String> {
        let at = if let Some(rest) = to.strip_prefix("//") {
            format!("{}://{rest}", self.scheme())
        } else if to.contains("://") {
            to.into()
        } else {
            let path = self.path.split('?').next().unwrap_or("/");
            let folder = &path[..=path.rfind('/').unwrap_or(0)];
            let path = match to.as_bytes().first() {
                Some(b'/') => to.to_string(),
                Some(b'?') => format!("{path}{to}"),
                _ => format!("{folder}{to}"),
            };
            format!("{}{path}", self.origin())
        };
        Url::parse(&at)
    }

    fn scheme(&self) -> &'static str {
        if self.secure { "https" } else { "http" }
    }
    pub fn origin(&self) -> String {
        format!("{}://{}:{}", self.scheme(), self.host, self.port)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Only this address will do. If the server points to another, that is the answer.
    pub only_here: bool,
}

impl Request {
    pub fn get(url: &str) -> Self {
        Request { method: "GET".into(), url: url.into(), ..Default::default() }
    }
    /// Safe to repeat, because it only asks for something.
    pub fn repeatable(&self) -> bool {
        matches!(self.method.as_str(), "GET" | "HEAD")
    }
    pub fn encode(&self, url: &Url, own_headers: bool) -> Vec<u8> {
        let default_port = if url.secure { 443 } else { 80 };
        let port = if url.port == default_port { String::new() } else { format!(":{}", url.port) };
        let mut h = format!("{} {} HTTP/1.1\r\nHost: {}{port}\r\nConnection: close\r\n", self.method, url.path, url.host);
        let given = |name: &str| own_headers && self.headers.iter().any(|(n, _)| n.eq_ignore_ascii_case(name));
        if !given("user-agent") {
            h += "User-Agent: os-agent/0.1\r\n";
        }
        if !given("accept") {
            h += "Accept: */*\r\n";
        }
        if own_headers {
            for (n, v) in &self.headers {
                // These describe the message itself, which is ours to get right.
                if !["host", "connection", "content-length", "transfer-encoding"].iter().any(|x| n.eq_ignore_ascii_case(x)) {
                    h += &format!("{n}: {v}\r\n");
                }
            }
        }
        if !self.body.is_empty() || !self.repeatable() {
            h += &format!("Content-Length: {}\r\n", self.body.len());
        }
        h += "\r\n";
        let mut m = h.into_bytes();
        m.extend(&self.body);
        m
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// There was more than we were willing to download.
    pub truncated: bool,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

enum Body {
    Head,
    Length(usize),
    Chunked,
    UntilEnd,
}

/// Reads a response as it arrives.
pub struct Reader {
    buf: Vec<u8>,
    body: Body,
    response: Response,
    no_body: bool,
}

impl Reader {
    pub fn new(method: &str) -> Self {
        Reader { buf: Vec::new(), body: Body::Head, response: Response::default(), no_body: method == "HEAD" }
    }

    /// Returns the response once it is complete. `ended` means nothing more will come.
    pub fn read(&mut self, bytes: &[u8], ended: bool) -> Result<Option<Response>, String> {
        self.buf.extend(bytes);
        loop {
            match self.body {
                Body::Head => {
                    let Some(end) = self.buf.windows(4).position(|w| w == b"\r\n\r\n") else {
                        if self.buf.len() > MAX_HEAD {
                            return Err("the answer's headers were too long".into());
                        }
                        return if ended { Err("the server hung up without answering".into()) } else { Ok(None) };
                    };
                    let head: Vec<u8> = self.buf.drain(..end + 4).collect();
                    self.head(&String::from_utf8_lossy(&head))?;
                }
                Body::Length(n) => {
                    if self.buf.len() >= n.min(MAX_BODY) {
                        self.buf.truncate(n.min(MAX_BODY));
                        self.response.truncated = n > MAX_BODY;
                        self.response.body = core::mem::take(&mut self.buf);
                        return Ok(Some(core::mem::take(&mut self.response)));
                    }
                    return if ended { Err("the answer was cut off".into()) } else { Ok(None) };
                }
                Body::Chunked => {
                    let done = self.chunk()?;
                    if done || self.response.body.len() >= MAX_BODY {
                        self.response.truncated = !done;
                        self.response.body.truncate(MAX_BODY);
                        return Ok(Some(core::mem::take(&mut self.response)));
                    }
                    if self.buf.len() > MAX_BODY {
                        return Err("the answer was too large".into());
                    }
                    return if ended { Err("the answer was cut off".into()) } else { Ok(None) };
                }
                Body::UntilEnd => {
                    if ended || self.buf.len() >= MAX_BODY {
                        self.response.truncated = !ended;
                        self.buf.truncate(MAX_BODY);
                        self.response.body = core::mem::take(&mut self.buf);
                        return Ok(Some(core::mem::take(&mut self.response)));
                    }
                    return Ok(None);
                }
            }
        }
    }

    fn head(&mut self, text: &str) -> Result<(), String> {
        let mut lines = text.split("\r\n");
        let first = lines.next().unwrap_or("");
        let status: u16 = first
            .strip_prefix("HTTP/1.")
            .and_then(|r| r.get(2..5))
            .and_then(|s| s.parse().ok())
            .ok_or("the server didn't answer in HTTP")?;
        let headers: Vec<_> = lines
            .filter_map(|l| l.split_once(':'))
            .map(|(n, v)| (n.trim().to_string(), v.trim().to_string()))
            .collect();
        self.response = Response { status, headers, ..Default::default() };
        if (100..200).contains(&status) {
            return Ok(()); // The real answer follows.
        }
        self.body = if self.no_body || status == 204 || status == 304 {
            Body::Length(0)
        } else if self.response.header("transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked")) {
            Body::Chunked
        } else if let Some(n) = self.response.header("content-length") {
            Body::Length(n.parse().map_err(|_| "the answer's length made no sense")?)
        } else {
            Body::UntilEnd
        };
        Ok(())
    }

    /// Take complete chunks. True when the last one has been read.
    fn chunk(&mut self) -> Result<bool, String> {
        let mut at = 0;
        let mut done = false;
        while let Some(line) = self.buf[at..].windows(2).position(|w| w == b"\r\n") {
            let size = core::str::from_utf8(&self.buf[at..at + line]).ok();
            let size = size.and_then(|s| usize::from_str_radix(s.split(';').next()?.trim(), 16).ok());
            let size = size.filter(|s| *s < 1 << 30).ok_or("the answer was garbled")?;
            let start = at + line + 2;
            if size == 0 {
                done = true;
                break;
            }
            let Some(data) = self.buf.get(start..start + size) else { break };
            self.response.body.extend(data);
            if self.buf.len() < start + size + 2 {
                // Its line ending hasn't arrived, so take this chunk next time.
                self.response.body.truncate(self.response.body.len() - size);
                break;
            }
            at = start + size + 2;
        }
        self.buf.drain(..at);
        Ok(done)
    }
}

/// The body as text, with web pages reduced to what a person would read.
/// `None` means it isn't text.
pub fn readable(r: &Response, raw: bool) -> Option<String> {
    let kind = r.header("content-type").unwrap_or("").to_ascii_lowercase();
    let text = match core::str::from_utf8(&r.body) {
        Ok(s) => s.to_string(),
        Err(_) if kind.contains("iso-8859-1") || kind.contains("windows-1252") => {
            r.body.iter().map(|b| *b as char).collect()
        }
        Err(_) if kind.starts_with("text/") || kind.contains("json") || kind.contains("xml") => {
            String::from_utf8_lossy(&r.body).into_owned()
        }
        Err(_) => return None,
    };
    if text.contains('\0') {
        return None;
    }
    let text = if kind.contains("html") && !raw { html_to_text(&text) } else { text };
    Some(text.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect())
}

/// Drop tags, scripts and styles, and keep the line structure.
pub fn html_to_text(html: &str) -> String {
    const BLOCKS: &[&str] = &[
        "p", "div", "br", "li", "ul", "ol", "tr", "table", "section", "article", "header", "footer", "nav", "main",
        "h1", "h2", "h3", "h4", "h5", "h6", "pre", "blockquote", "title", "hr", "dt", "dd", "form", "option",
    ];
    let mut out = String::new();
    let mut rest = html;
    // Spaces are added late, so that runs of them collapse.
    let mut space = false;
    while !rest.is_empty() {
        if let Some(tail) = rest.strip_prefix("<!--") {
            rest = tail.find("-->").map_or("", |i| &tail[i + 3..]);
            continue;
        }
        let tag = rest.as_bytes()[0] == b'<'
            && rest.as_bytes().get(1).is_some_and(|b| b.is_ascii_alphabetic() || matches!(b, b'/' | b'!' | b'?'));
        if tag {
            let body = &rest[1..rest.find('>').unwrap_or(rest.len())];
            rest = rest.get(body.len() + 2..).unwrap_or("");
            let name = body.trim_start_matches('/').split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("");
            let name = name.to_ascii_lowercase();
            if !body.starts_with('/') && matches!(name.as_str(), "script" | "style" | "noscript" | "svg" | "template") {
                rest = skip_to_end(rest, &name);
            } else if BLOCKS.contains(&name.as_str()) {
                out.truncate(out.trim_end_matches(' ').len());
                let breaks = out.len() - out.trim_end_matches('\n').len();
                let want = if matches!(name.as_str(), "br" | "li" | "tr" | "dt" | "dd" | "option") { 1 } else { 2 };
                if !out.is_empty() {
                    (breaks..want).for_each(|_| out.push('\n'));
                }
                if name == "li" && !body.starts_with('/') {
                    out += "- ";
                }
                space = false;
            } else if matches!(name.as_str(), "td" | "th") {
                space = true;
            }
            continue;
        }
        // The first character is text even if it's a stray `<` or `&`.
        let end = rest.char_indices().skip(1).find(|(_, c)| matches!(c, '<' | '&')).map_or(rest.len(), |(i, _)| i);
        let (piece, after) = match rest.strip_prefix('&').and_then(entity) {
            Some((c, len)) => (c.to_string(), &rest[1 + len..]),
            None => (rest[..end].to_string(), &rest[end..]),
        };
        rest = after;
        for c in piece.chars() {
            if c.is_whitespace() {
                space = true;
            } else {
                if space && !out.is_empty() && !out.ends_with(['\n', ' ']) {
                    out.push(' ');
                }
                space = false;
                out.push(c);
            }
        }
    }
    // An item with nothing in it leaves a lone dash behind.
    let lines: Vec<&str> = out.lines().map(str::trim_end).filter(|l| *l != "-").collect();
    lines.join("\n").trim().to_string()
}

fn skip_to_end<'a>(s: &'a str, name: &str) -> &'a str {
    let b = s.as_bytes();
    let mut at = 0;
    while let Some(i) = s[at..].find("</") {
        let start = at + i + 2;
        if b.get(start..start + name.len()).is_some_and(|t| t.eq_ignore_ascii_case(name.as_bytes())) {
            return s[start..].find('>').map_or("", |j| &s[start + j + 1..]);
        }
        at = start;
    }
    ""
}

/// Decode what follows an ampersand. Returns the character and the length used.
fn entity(s: &str) -> Option<(char, usize)> {
    let end = s.bytes().take(10).position(|b| b == b';')?;
    let name = &s[..end];
    let c = match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "bull" => '•',
        "middot" => '·',
        "copy" => '©',
        _ => {
            let n = name.strip_prefix('#')?;
            let code = match n.strip_prefix(['x', 'X']) {
                Some(h) => u32::from_str_radix(h, 16).ok()?,
                None => n.parse().ok()?,
            };
            char::from_u32(code)?
        }
    };
    Some((c, end + 1))
}
