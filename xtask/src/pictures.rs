//! Gets the files of pictures, for the machine and for the browsers that show it. They come from the
//! person's T3 Code, or from the web. What isn't a picture is never passed on, so this is no way to read anything else.
use crate::t3::T3;
use fos_json::Value;
use fos_net::MAX_BODY;
use std::{net::{IpAddr, SocketAddr}, time::Duration};
use ureq::unversioned::{
    resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
    transport::{DefaultConnector, NextTimeout},
};

const LONG: Duration = Duration::from_secs(30);

/// Whether this address is somewhere on the internet. A page that someone else wrote could name a picture
/// on this computer or on a device next to it, and only asking for that can already do something there.
fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            let shared = a == 100 && b & 0xc0 == 64 || a == 192 && b == 0 && c == 0 || a == 198 && b & 0xfe == 18 || a == 0 || a >= 224;
            !(ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_documentation() || shared)
        }
        // Only what is given out so far, without the parts that stand for addresses of the other sort.
        IpAddr::V6(ip) => {
            let s = ip.segments();
            s[0] & 0xe000 == 0x2000 && s[0] != 0x2002 && !(s[0] == 0x2001 && (s[1] < 0x200 || s[1] == 0xdb8))
        }
    }
}

/// Finds only addresses on the internet. It's asked for each place that a site leads to, and what it says is where the connection goes.
#[derive(Debug, Default)]
struct Public(DefaultResolver);

impl Resolver for Public {
    fn resolve(&self, uri: &ureq::http::Uri, config: &ureq::config::Config, timeout: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let mut public = self.empty();
        self.0.resolve(uri, config, timeout)?.iter().filter(|a: &&SocketAddr| is_public(a.ip())).for_each(|a| public.push(*a));
        if public.is_empty() { Err(ureq::Error::HostNotFound) } else { Ok(public) }
    }
}

fn from_the_web(from: &str) -> Result<Vec<u8>, String> {
    // A proxy would look for the name itself, and find what we may not.
    let config = ureq::Agent::config_builder().https_only(true).proxy(None).timeout_global(Some(LONG)).max_redirects(4).build();
    let agent = ureq::Agent::with_parts(config, DefaultConnector::default(), Public::default());
    let mut r = agent.get(from).header("accept", "image/png, image/jpeg, image/gif").call().map_err(|e| e.to_string())?;
    r.body_mut().with_config().limit(MAX_BODY as u64).read_to_vec().map_err(|e| e.to_string())
}

/// The status and the body of an answer to `{"from": address}`.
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
            assert!(!is_public(here.parse().unwrap()), "{here}");
        }
        for there in ["1.1.1.1", "93.184.216.34", "100.10.0.1", "172.32.0.1", "2606:4700::1111", "2a00:1450:4001:81b::200e"] {
            assert!(is_public(there.parse().unwrap()), "{there}");
        }
    }

    /// Whatever a page names, nobody on this computer or next to it is even connected to.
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
        assert_eq!(came.load(SeqCst), 0);
    }
}
