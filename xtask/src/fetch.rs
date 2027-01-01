//! Asks other computers over HTTP, as the machine itself does it. No error repeats the address, because that can be a secret.
use crate::{connect::encode, pipe::Pipe};
use fos_net::{Reader, Request, Response, Url, MAX_BODY, MAX_REDIRECTS};
use std::{
    io::{ErrorKind, Read, Write},
    net::{SocketAddr, ToSocketAddrs},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub fn form(url: &str, fields: &[(&str, &str)]) -> Request {
    let body = fields.iter().map(|(name, value)| format!("{}={}", encode(name), encode(value))).collect::<Vec<_>>().join("&");
    post(url, "application/x-www-form-urlencoded", body.into_bytes())
}

pub fn post(url: &str, kind: &str, body: Vec<u8>) -> Request {
    Request { method: "POST".into(), url: url.into(), headers: vec![("Content-Type".into(), kind.into())], body, no_redirects: false }
}

pub fn anywhere(url: &Url, until: Instant) -> Result<Vec<SocketAddr>, String> {
    addresses(&url.host, url.port, until)
}

pub fn addresses(host: &str, port: u16, until: Instant) -> Result<Vec<SocketAddr>, String> {
    let host = host.to_string();
    let found = in_time(until, move || (host.as_str(), port).to_socket_addrs().map(Iterator::collect)).ok_or("nobody said in time where that is")?;
    found.map_err(|e| format!("nobody knows where that is: {e}"))
}

fn in_time<T: Send + 'static>(until: Instant, work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (done, when_done) = mpsc::channel();
    thread::spawn(move || done.send(work()));
    when_done.recv_timeout(until.saturating_duration_since(Instant::now())).ok()
}

pub fn fetch(request: &Request, within: Duration) -> Result<Response, String> {
    fetch_from(request, within, MAX_BODY, anywhere)
}

// WHY: `places` is asked again for each place that leads to another, and the connection goes to exactly what it answers.
pub fn fetch_from(request: &Request, within: Duration, most: usize, places: impl Fn(&Url, Instant) -> Result<Vec<SocketAddr>, String>) -> Result<Response, String> {
    let until = Instant::now() + within;
    let mut url = Url::parse(&request.url)?;
    for _ in 0..=MAX_REDIRECTS {
        let answer = once(request, &url, most, until, &places(&url, until)?)?;
        match request.leads_on(&url, &answer)? {
            Some(to) => url = to,
            None => return Ok(answer),
        }
    }
    Err("it only leads from one place to the next".into())
}

fn once(request: &Request, url: &Url, most: usize, until: Instant, places: &[SocketAddr]) -> Result<Response, String> {
    let mut pipe = Pipe::open(places, url.secure.then_some(&url.host), until)?;
    let sent = pipe.write_all(&request.encode(url));
    let hung_up = |e: &std::io::Error| matches!(e.kind(), ErrorKind::BrokenPipe | ErrorKind::ConnectionReset);
    if let Some(e) = sent.as_ref().err().filter(|e| !hung_up(e)) {
        return Err(pipe.why_it_is_not_secure.take().unwrap_or_else(|| e.to_string()));
    }
    let mut reader = Reader::of_at_most(most, &request.method);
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
    use std::net::TcpListener;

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
        assert_eq!(fetch_from(&Request { no_redirects: true, ..Request::get(&at) }, SOON, MAX_BODY, anywhere).unwrap().status, 302);
        let only_the_first = |u: &Url, until| if u.path == "/" { anywhere(u, until) } else { Err("not there".into()) };
        assert_eq!(fetch_from(&Request::get(&at), SOON, MAX_BODY, only_the_first).unwrap_err(), "not there");
    }

    #[test]
    fn what_never_ends_or_was_cut_off_is_an_error() {
        let (at, _asked) = answers(vec!["HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\ncut".into(), format!("HTTP/1.1 200 OK\r\n\r\n{}", "a".repeat(MAX_BODY + 1)), "SSH-2.0".into()]);
        for why in ["cut off", "too large", "without answering"] {
            let said = fetch(&Request::get(&at), SOON).unwrap_err();
            assert!(said.contains(why), "{said}");
        }
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let began = Instant::now();
        let said = fetch(&Request::get(&format!("http://{}/secret", silent.local_addr().unwrap())), Duration::from_millis(300)).unwrap_err();
        assert!(began.elapsed() < Duration::from_secs(5) && said.contains("too long"), "{said}");
    }

    #[test]
    fn nobody_waits_longer_than_was_said_for_work_that_takes_for_ever() {
        let began = Instant::now();
        assert_eq!(in_time(began + Duration::from_millis(50), || thread::sleep(SOON)), None);
        assert!(began.elapsed() < SOON / 2);
        assert_eq!(in_time(began + SOON, || 7), Some(7));
    }

    #[test]
    fn who_asks_says_how_much_is_too_much() {
        let (at, _asked) = answers(vec!["HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nnine char".into(), format!("HTTP/1.1 200 OK\r\n\r\n{}", "a".repeat(MAX_BODY + 1))]);
        assert!(fetch_from(&Request::get(&at), SOON, 8, anywhere).unwrap_err().contains("too large"));
        assert_eq!(fetch_from(&Request::get(&at), SOON, MAX_BODY + 1, anywhere).unwrap().body.len(), MAX_BODY + 1);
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
