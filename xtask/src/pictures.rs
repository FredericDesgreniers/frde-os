use crate::{fetch::{anywhere, fetch_from}, t3::T3};
use fos_json::Value;
use fos_net::{Request, Url, MAX_BODY};
use std::{net::{IpAddr, SocketAddr}, time::{Duration, Instant}};

const LONG: Duration = Duration::from_secs(30);

// WHY: anyone can write a page that names a place on this computer or next to it, and only asking there can already do something.
fn is_on_the_internet(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            let shared = a == 100 && b & 0xc0 == 64 || a == 192 && b == 0 && c == 0 || a == 198 && b & 0xfe == 18 || a == 0 || a >= 224;
            !(ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_documentation() || shared)
        }
        IpAddr::V6(ip) => {
            let s = ip.segments();
            let is_given_out = s[0] & 0xe000 == 0x2000;
            let stands_for_a_v4_address = s[0] == 0x2002;
            let is_special = s[0] == 0x2001 && (s[1] < 0x200 || s[1] == 0xdb8);
            is_given_out && !stands_for_a_v4_address && !is_special
        }
    }
}

fn only_on_the_internet(url: &Url, until: Instant) -> Result<Vec<SocketAddr>, String> {
    if !url.secure {
        return Err("only encrypted addresses work for pictures".into());
    }
    let public: Vec<SocketAddr> = anywhere(url, until)?.into_iter().filter(|a| is_on_the_internet(a.ip())).collect();
    if public.is_empty() { Err("that isn't on the internet".into()) } else { Ok(public) }
}

fn from_the_web(from: &str) -> Result<Vec<u8>, String> {
    let mut ask = Request::get(from);
    ask.headers.push(("Accept".into(), "image/png, image/jpeg, image/gif".into()));
    let r = fetch_from(&ask, LONG, MAX_BODY, only_on_the_internet)?;
    if r.status == 200 { Ok(r.body) } else { Err(format!("that site answered {}", r.status)) }
}

pub fn answer(t3: &T3, asked: &[u8]) -> (&'static str, Vec<u8>) {
    let v: Value = fos_json::from_slice(asked).unwrap_or_default();
    let from = v["from"].as_str().unwrap_or("");
    let file = if from.starts_with("t3://") { t3.picture(from) } else { from_the_web(from) };
    match file {
        Ok(file) if fos_picture::Kind::of(&file).is_some() => ("200 OK", file),
        Ok(_) => ("415 Unsupported Media Type", b"that isn't a PNG, a JPEG or a GIF".to_vec()),
        Err(why) => ("502 Bad Gateway", why.into_bytes()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, net::TcpListener, sync::{atomic::{AtomicUsize, Ordering::SeqCst}, Arc}, thread};

    #[test]
    fn only_from_the_internet() {
        for here in ["127.0.0.1", "10.0.0.1", "172.16.3.4", "192.168.1.1", "169.254.169.254", "100.100.1.2", "0.0.0.0", "255.255.255.255", "224.0.0.1", "192.0.0.8", "198.18.0.1", "::1", "::", "fe80::1", "fd7a:115c:a1e0::1", "::ffff:127.0.0.1", "64:ff9b::7f00:1", "2002:7f00:1::", "2001::1", "ff02::1"] {
            assert!(!is_on_the_internet(here.parse().unwrap()), "{here}");
        }
        for there in ["1.1.1.1", "93.184.216.34", "100.10.0.1", "172.32.0.1", "2606:4700::1111", "2a00:1450:4001:81b::200e"] {
            assert!(is_on_the_internet(there.parse().unwrap()), "{there}");
        }
    }

    #[test]
    fn nobody_close_by_is_asked() {
        let (l, came) = (TcpListener::bind("127.0.0.1:0").unwrap(), Arc::new(AtomicUsize::new(0)));
        let (port, count) = (l.local_addr().unwrap().port(), came.clone());
        thread::spawn(move || l.incoming().flatten().for_each(|mut s| {
            count.fetch_add(1, SeqCst);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nGIF89a");
        }));
        let t3 = T3::default();
        for from in [format!("https://127.0.0.1:{port}/x.png"), format!("https://localhost:{port}/x.png"), format!("https://[::ffff:127.0.0.1]:{port}/"), format!("http://127.0.0.1:{port}/x.png"), format!("https://2130706433:{port}/"), "file:///etc/passwd".into(), "".into(), "t3://threads/x/pictures/y".into()] {
            let (status, body) = answer(&t3, fos_json::json!({"from": from}).to_string().as_bytes());
            assert_eq!(status, "502 Bad Gateway", "{from}: {}", String::from_utf8_lossy(&body));
        }
        assert_eq!(answer(&t3, b"\xff[").0, "502 Bad Gateway");
        assert_eq!(came.load(SeqCst), 0, "asking alone can already do something there");
    }
}
