//! Our network stack against a different one, over a cable that misbehaves.
use fos_net::*;
use fos_sim::{net::*, Rng};

const CLEAN: Trouble = Trouble { lost: 0, repeated: 0, damaged: 0, delay: 0 };

fn internet(seed: u64, t: Trouble) -> Internet {
    let mut i = Internet::new(seed, t);
    i.online();
    i
}
fn fetch(i: &mut Internet, url: &str) -> Result<Response, Failure> {
    i.start(1, Request::get(url));
    i.finish(1, 120_000).remove(&1).unwrap()
}
fn body(r: Result<Response, Failure>) -> String {
    String::from_utf8(r.unwrap().body).unwrap()
}
fn reason(r: Result<Response, Failure>) -> String {
    r.unwrap_err().reason
}

#[test]
fn fetches_every_kind_of_answer() {
    let mut i = internet(1, CLEAN);
    assert_eq!(i.net.address(), Some([10, 0, 0, 77]));
    assert_eq!(body(fetch(&mut i, "http://a.test/bytes/200000")), pattern(200_000));
    assert_eq!(body(fetch(&mut i, "http://a.test/chunked/50000")), pattern(50_000));
    assert_eq!(body(fetch(&mut i, "http://a.test/open/50000")), pattern(50_000));
    assert_eq!(body(fetch(&mut i, "http://93.1.1.1/bytes/0")), "");
    assert_eq!(body(fetch(&mut i, "http://a.test/redirect/3")), pattern(10));
    assert_eq!(body(fetch(&mut i, "http://a.test/early")), "late");
    assert_eq!(fetch(&mut i, "http://a.test/nothing").unwrap().status, 404);
    // The first of two addresses is dead.
    assert_eq!(body(fetch(&mut i, "http://half.test/bytes/9")), pattern(9));
    let page = fetch(&mut i, "http://a.test/page").unwrap();
    assert_eq!(readable(&page, false).unwrap(), "A page\n\nHello & welcome");
}

#[test]
fn explains_what_went_wrong() {
    let mut i = internet(2, CLEAN);
    assert!(reason(fetch(&mut i, "http://missing.test/")).contains("no site called missing.test"));
    assert!(reason(fetch(&mut i, "http://a.test:81/")).contains("can't be reached"));
    assert!(reason(fetch(&mut i, "http://a.test/redirect/50")).contains("too many times"));
    assert!(reason(fetch(&mut i, "http://a.test/short")).contains("cut off"));
    assert!(reason(fetch(&mut i, "ftp://a.test/")).contains("only http"));
    assert!(!reason(fetch(&mut i, "http://a.test/hang")).is_empty());
}

#[test]
fn https_works_and_rejects_impostors() {
    let mut i = internet(3, CLEAN);
    assert_eq!(body(fetch(&mut i, "https://good.test/secure")), "yes");
    assert_eq!(body(fetch(&mut i, "good.test/bytes/300000")), pattern(300_000));
    assert_eq!(body(fetch(&mut i, "https://old.test/bytes/70000")), pattern(70_000));
    for (site, why) in [("expired", "expired"), ("wrong", "different site"), ("untrusted", "authority I trust")] {
        let r = Request { method: "POST".into(), url: format!("https://{site}.test/"), body: b"secret".to_vec(), ..Default::default() };
        i.start(1, r);
        let f = i.finish(1, 60_000).remove(&1).unwrap().unwrap_err();
        assert!(f.reason.contains(why), "{site}: {}", f.reason);
        assert!(!f.maybe && i.posted.is_empty(), "{site}: sent a secret to an impostor");
    }
    // Before any certificate was issued.
    i.start(1, Request::get("https://good.test/"));
}

/// Traffic that someone records today must stay closed to a quantum computer.
#[test]
fn https_resists_quantum_computers() {
    let mut i = internet(5, CLEAN);
    assert_eq!(body(fetch(&mut i, "https://quantum.test/bytes/70000")), pattern(70_000));
    // It has to be our first choice, because many sites take whatever is named
    // first. An old one still gets what it knows.
    assert_eq!(body(fetch(&mut i, "https://both.test/exchange")), "X25519MLKEM768, favourite X25519MLKEM768");
    assert_eq!(body(fetch(&mut i, "https://good.test/exchange")), "secp384r1, favourite X25519MLKEM768");
}

#[test]
fn redirects_do_not_leak_headers() {
    let mut i = internet(4, CLEAN);
    let mut r = Request::get("http://a.test/headers");
    r.headers = vec![("Authorization".into(), "token".into()), ("Host".into(), "evil".into())];
    i.start(1, r.clone());
    let same = body(i.finish(1, 60_000).remove(&1).unwrap());
    assert!(same.contains("Authorization: token") && same.contains("Host: a.test\r\n") && !same.contains("evil"));
    r.url = "http://a.test/away".into();
    i.start(1, r);
    let other = body(i.finish(1, 60_000).remove(&1).unwrap());
    assert!(other.contains("Host: second.test") && !other.contains("token"), "{other}");
}

/// A site can't make us send something a second time, or to someone else.
#[test]
fn what_is_sent_does_not_follow_a_redirect() {
    let mut i = internet(4, CLEAN);
    i.start(1, Request { method: "POST".into(), url: "http://a.test/away".into(), body: b"once".to_vec(), ..Default::default() });
    let r = i.finish(1, 60_000).remove(&1).unwrap().unwrap();
    assert_eq!((r.status, i.posted.get("once")), (307, Some(&1)));
}

/// Requests of every kind over a terrible network. Answers must be exact,
/// posts must arrive at most once, and "it didn't happen" must be true.
fn chaos(seeds: std::ops::Range<u64>) {
    let (mut good, mut failed, mut unsure) = (0, 0, 0);
    let mut reasons = std::collections::BTreeMap::<String, u32>::new();
    for seed in seeds {
        let mut rng = Rng::new(seed);
        let t = Trouble {
            lost: rng.below(25),
            repeated: rng.below(15),
            damaged: rng.below(10),
            delay: rng.below(120),
        };
        let mut i = Internet::new(seed, t);
        i.online();
        let mut expect = vec![];
        for id in 0..8u64 {
            let n = rng.below(60_000) as usize;
            let secure = if rng.below(2) == 0 { "https://good.test" } else { "http://a.test" };
            if rng.below(3) == 0 {
                let text = format!("{id}:{}", pattern(n / 2));
                let r = Request { method: "POST".into(), url: format!("{secure}/"), body: text.clone().into(), ..Default::default() };
                i.start(id, r);
                expect.push((id, None, text));
            } else {
                let kind = *rng.pick(&["bytes", "chunked"]);
                i.start(id, Request::get(&format!("{secure}/{kind}/{n}")));
                expect.push((id, Some(n), String::new()));
            }
        }
        // Now and then the cable falls out for a moment.
        let pulled = rng.below(4) == 0;
        if pulled {
            for _ in 0..rng.below(1500) {
                i.step(4);
            }
            i.plugged = false;
            i.step(4);
            i.plugged = true;
        }
        let done = i.finish(8, 900_000);
        for (id, bytes, text) in expect {
            let sent = i.posted.get(&text).copied().unwrap_or(0);
            match (&done[&id], bytes) {
                (Ok(r), Some(n)) => {
                    assert!(r.body == pattern(n).as_bytes() && !r.truncated, "seed {seed}: request {id} was corrupted");
                    good += 1;
                }
                (Ok(r), None) => {
                    assert_eq!((r.status, sent), (200, 1), "seed {seed}: post {id}");
                    good += 1;
                }
                (Err(f), _) => {
                    assert!(sent <= 1, "seed {seed}: post {id} arrived {sent} times");
                    assert!(f.maybe || sent == 0, "seed {seed}: post {id} arrived, but we said it didn't");
                    *reasons.entry(format!("{}{}", if pulled { "pulled: " } else { "" }, f.reason)).or_default() += 1;
                    // A pulled cable is a good reason to fail. Mere packet loss rarely is.
                    failed += !pulled as u32;
                    unsure += f.maybe as u32;
                }
            }
        }
        let damaged = i.posted.keys().find(|k| !k.contains(':') || k.split_once(':').unwrap().1 != pattern(k.len() - 2));
        assert_eq!(damaged, None, "seed {seed}: a post was corrupted");
    }
    println!("good {good}, failed {failed}, unsure {unsure}: {reasons:#?}");
    assert!(good > 6 * failed && unsure > 0, "good {good}, failed {failed}, unsure {unsure}");
}
fn runs(first: u64) {
    let n = std::env::var("CHAOS_RUNS").ok().and_then(|n| n.parse().ok()).unwrap_or(60);
    chaos(first..first + n);
}
#[test] fn chaos_a() { runs(0) }
#[test] fn chaos_b() { runs(1_000_000) }
#[test] fn chaos_c() { runs(2_000_000) }
#[test] fn chaos_d() { runs(3_000_000) }

/// Junk frames, most of them real ones with a few bytes changed and the
/// checksums put right, while requests are running. Nothing may crash or stall.
fn fuzz(seeds: std::ops::Range<u64>) {
    for seed in seeds {
        let mut rng = Rng::new(seed);
        let mut i = Internet::new(seed, CLEAN);
        i.record = Some(vec![]);
        for _ in 0..400 {
            i.step(4);
            if i.net.address().is_some() && rng.below(20) == 0 {
                i.start(rng.below(4), Request::get(rng.pick(&["http://a.test/chunked/9000", "https://good.test/bytes/9000", "https://quantum.test/bytes/9000", "http://a.test/open/3000"])));
            }
            for _ in 0..rng.below(4) {
                let seen = i.record.as_ref().unwrap();
                let mut f = if seen.is_empty() || rng.below(10) == 0 {
                    (0..rng.below(1514)).map(|_| rng.next() as u8).collect()
                } else {
                    let latest = seen.len().saturating_sub(12);
                    seen[latest + rng.below((seen.len() - latest) as u64) as usize].clone()
                };
                for _ in 0..1 + rng.below(5) {
                    if f.len() > 14 {
                        // Mostly in the headers, where it hurts.
                        let within = if rng.below(3) == 0 { f.len() } else { f.len().min(80) } as u64;
                        let at = 12 + rng.below(within - 12) as usize;
                        f[at] = *rng.pick(&[0, 1, 0x7f, 0x80, 0xff, rng.clone().next() as u8]);
                    }
                }
                if rng.below(6) == 0 {
                    f.truncate(rng.below(f.len() as u64 + 1) as usize);
                }
                fix_checksums(&mut f);
                i.inject(&f);
            }
        }
        // It must still work once the attacker is gone.
        i.plugged = false;
        i.step(4);
        i.net.keep(i.now(), |_| false);
        i.net.finished();
        i.plugged = true;
        i.online();
        assert_eq!(body(fetch(&mut i, "http://a.test/bytes/5000")), pattern(5000), "seed {seed}");
    }
}
#[test] fn fuzz_a() { fuzz(0..150) }
#[test] fn fuzz_b() { fuzz(1000..1150) }
#[test] fn fuzz_c() { fuzz(2000..2150) }

#[test]
fn keeps_its_address_for_days_and_gives_it_up_when_told_nothing() {
    let mut i = internet(5, CLEAN);
    for _ in 0..3 * 24 * 60 * 6 {
        i.step(10_000);
        assert!(i.net.address().is_some(), "lost the address at {}", i.now());
    }
    i.leases = false;
    for _ in 0..70 * 6 {
        i.step(10_000);
    }
    assert_eq!(i.net.address(), None, "kept an address it had no right to");
    assert!(reason(fetch(&mut i, "http://a.test/")).contains("no network"));
    i.leases = true;
    i.online();
}

#[test]
fn a_pulled_cable_ends_requests_quickly() {
    let mut i = internet(6, CLEAN);
    i.start(1, Request::get("http://a.test/hang"));
    (0..50).for_each(|_| i.step(4));
    i.plugged = false;
    let f = i.finish(1, 1000).remove(&1).unwrap().unwrap_err();
    assert!(!f.maybe, "{f:?}");
    assert_eq!(i.net.address(), None);
}

#[test]
fn addresses() {
    let u = |s: &str| Url::parse(s).unwrap();
    assert_eq!(u("Example.com"), Url { secure: true, host: "example.com".into(), port: 443, path: "/".into() });
    assert_eq!(u("http://a:8080?q=1#x").path, "/?q=1");
    assert_eq!(u("http://a/b c/é").path, "/b%20c/%C3%A9");
    for bad in ["", "http://", "http://a:0/", "http://a:99999/", "http://user@a/", "javascript://x\n", "http://a b/"] {
        assert!(Url::parse(bad).is_err(), "{bad}");
    }
    let from = u("http://a/x/y?z");
    for (to, want) in [("/q", "/q"), ("q", "/x/q"), ("?q", "/x/y?q"), ("//b/q", "/q"), ("https://c/q", "/q")] {
        assert_eq!(from.join(to).unwrap().path, want, "{to}");
    }
    assert_eq!(from.join("//b/q").unwrap().host, "b");
}

#[test]
fn pages_become_text() {
    let t = |s: &str| html_to_text(s);
    assert_eq!(t("<h1>Hi</h1><ul><li>one<li>two</ul>a&nbsp;&#x41;&#66; &bogus; 1 < 2 & 3"), "Hi\n\n- one\n- two\n\na AB &bogus; 1 < 2 & 3");
    assert_eq!(t("a<!-- <p>no</p> -->b<SCRIPT>if (a</b) {}</Script>c<style>x"), "abc");
    assert_eq!(t("<p>a\n   b</p>\n\n<p></p><p>c<br>d"), "a b\n\nc\nd");
    // Broken markup must not crash.
    let pieces = ["<", ">", "</", "&", ";", "&#", "script", "p", "é", " ", "<!--", "-->", "li", "\n", "🙂", "<script>", "x"];
    for seed in 0..20_000 {
        let mut rng = Rng::new(seed);
        let s: String = (0..rng.below(14)).map(|_| *rng.pick(&pieces)).collect();
        t(&s);
    }
}
