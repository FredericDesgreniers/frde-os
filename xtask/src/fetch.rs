//! Asks other computers over HTTP, as the machine itself does it. No error repeats the address, because that can be a secret.
use crate::{connect::encode, pipe::Pipe};
use fos_net::{Reader, Request, Response, Url};
use std::{
    io::{ErrorKind, Read, Write},
    net::{SocketAddr, ToSocketAddrs},
    time::{Duration, Instant},
};

pub const ONLY_WHERE_IT_SAYS: usize = 0;
const AS_MANY_AS_BROWSERS_HAVE_PATIENCE_FOR: usize = 10;

pub fn form(url: &str, fields: &[(&str, &str)]) -> Request {
    let body = fields.iter().map(|(name, value)| format!("{}={}", encode(name), encode(value))).collect::<Vec<_>>().join("&");
    post(url, "application/x-www-form-urlencoded", body.into_bytes())
}

pub fn post(url: &str, kind: &str, body: Vec<u8>) -> Request {
    Request { method: "POST".into(), url: url.into(), headers: vec![("Content-Type".into(), kind.into())], body, no_redirects: false }
}

pub fn anywhere(url: &Url) -> Result<Vec<SocketAddr>, String> {
    (url.host.as_str(), url.port).to_socket_addrs().map(Iterator::collect).map_err(|e| format!("nobody knows where that is: {e}"))
}

pub fn fetch(request: &Request, within: Duration) -> Result<Response, String> {
    fetch_from(request, within, AS_MANY_AS_BROWSERS_HAVE_PATIENCE_FOR, anywhere)
}

// WHY: `places` is asked again for each place that leads to another, and the connection goes to exactly what it answers.
pub fn fetch_from(request: &Request, within: Duration, redirects: usize, places: impl Fn(&Url) -> Result<Vec<SocketAddr>, String>) -> Result<Response, String> {
    let until = Instant::now() + within;
    let first = Url::parse(&request.url)?;
    let mut url = first.clone();
    for left in (0..=redirects).rev() {
        let answer = once(request, &url, url.origin() == first.origin(), until, &places(&url)?)?;
        let leads_on = matches!(answer.status, 301 | 302 | 303 | 307 | 308) && request.repeatable() && redirects > 0;
        match answer.header("location").filter(|_| leads_on) {
            Some(_) if left == 0 => break,
            Some(to) => url = url.after_redirect(to)?,
            None => return Ok(answer),
        }
    }
    Err("it only leads from one place to the next".into())
}

fn once(request: &Request, url: &Url, own_headers: bool, until: Instant, places: &[SocketAddr]) -> Result<Response, String> {
    let mut pipe = Pipe::open(places, url.secure.then_some(&url.host), until)?;
    let sent = pipe.write_all(&request.encode(url, own_headers));
    let mut reader = Reader::new(&request.method);
    let mut part = [0; 1 << 14];
    loop {
        // WHY: who doesn't want all of a large file can answer why before it has all of it, and hang up.
        let n = match pipe.read(&mut part) {
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            r => r.map_err(|e| pipe.why_it_is_not_secure.take().unwrap_or_else(|| sent.as_ref().err().unwrap_or(&e).to_string()))?,
        };
        match reader.read(&part[..n], n == 0)? {
            Some(answer) if answer.truncated => return Err("it's too large".into()),
            Some(answer) => return Ok(answer),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, sync::mpsc, thread};

    const SOON: Duration = Duration::from_secs(20);

    fn answers(all: Vec<String>) -> (String, mpsc::Receiver<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://localhost:{}", l.local_addr().unwrap().port());
        let (asked, was_asked) = mpsc::channel();
        thread::spawn(move || {
            for answer in all {
                let mut s = l.accept().unwrap().0;
                let r = crate::web::read(s.try_clone().unwrap()).unwrap();
                asked.send(format!("{} {}", r.path, String::from_utf8(r.body).unwrap())).unwrap();
                s.write_all(answer.as_bytes()).unwrap();
            }
        });
        (at, was_asked)
    }

    #[test]
    fn sends_a_form_and_follows_to_another_place() {
        let (at, was_asked) = answers(vec!["HTTP/1.1 403 No\r\nContent-Length: 2\r\n\r\nno".into(), "HTTP/1.1 302 X\r\nLocation: /there?x\r\nContent-Length: 0\r\n\r\n".into(), "HTTP/1.1 200 OK\r\n\r\nall until the end".into()]);
        let refused = fetch(&form(&format!("{at}/form"), &[("a b", "c&d=é"), ("e", "")]), SOON).unwrap();
        assert_eq!((refused.status, &refused.body[..], was_asked.recv().unwrap().as_str()), (403, &b"no"[..], "/form a%20b=c%26d%3D%C3%A9&e="));
        let found = fetch(&Request::get(&format!("{at}/here")), SOON).unwrap();
        assert_eq!((found.status, &found.body[..]), (200, &b"all until the end"[..]));
        assert_eq!((was_asked.recv().unwrap().as_str(), was_asked.recv().unwrap().as_str()), ("/here ", "/there?x "));
    }

    #[test]
    fn nobody_leads_it_around_for_ever_or_where_it_may_not_go() {
        let (at, _asked) = answers(vec!["HTTP/1.1 302 X\r\nLocation: /again\r\nContent-Length: 0\r\n\r\n".into(); 20]);
        assert!(fetch(&Request::get(&at), SOON).unwrap_err().contains("one place to the next"));
        assert_eq!(fetch_from(&Request::get(&at), SOON, ONLY_WHERE_IT_SAYS, anywhere).unwrap().status, 302);
        let only_the_first = |u: &Url| if u.path == "/" { anywhere(u) } else { Err("not there".into()) };
        assert_eq!(fetch_from(&Request::get(&at), SOON, 3, only_the_first).unwrap_err(), "not there");
    }

    #[test]
    fn what_never_ends_or_was_cut_off_is_an_error() {
        let (at, _asked) = answers(vec!["HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\ncut".into(), format!("HTTP/1.1 200 OK\r\n\r\n{}", "a".repeat(fos_net::MAX_BODY + 1)), "SSH-2.0".into()]);
        for why in ["cut off", "too large", "without answering"] {
            let said = fetch(&Request::get(&at), SOON).unwrap_err();
            assert!(said.contains(why), "{said}");
        }
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let began = Instant::now();
        let said = fetch(&Request::get(&format!("http://{}/secret", silent.local_addr().unwrap())), Duration::from_millis(300)).unwrap_err();
        assert!(began.elapsed() < Duration::from_secs(5) && !said.contains("secret"), "{said}");
    }

    #[test]
    fn a_server_that_speaks_no_tls_hears_nothing_of_the_request() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("https://localhost:{}/secret", l.local_addr().unwrap().port());
        let heard = thread::spawn(move || {
            let mut s = l.accept().unwrap().0;
            let mut all = [0; 1 << 14];
            let n = s.read(&mut all).unwrap();
            s.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").unwrap();
            all[..n].to_vec()
        });
        let said = fetch(&Request::get(&at), SOON).unwrap_err();
        assert!(said.contains("secure connection failed"), "{said}");
        assert!(!heard.join().unwrap().windows(6).any(|w| w == b"secret"));
    }
}
