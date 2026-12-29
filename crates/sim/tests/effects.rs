//! From a command to a server and back, over a network that misbehaves: the
//! real harness, the code that carries out its effects, and our network stack.
use fos_effects::{Carrier, Part, To, Wire, STREETS};
use fos_harness::*;
use fos_net::{Failure, Request, Response};
use fos_sim::{disk::SimDisk, net::*, Rng};
use std::collections::{BTreeMap, BTreeSet};

const SERVICES: &str = "http://a.test";
const WALL: u64 = 1_800_000_000_000;

fn start(id: u64, kind: EffectKind) -> Start {
    Start { id, kind, request: fos_json::json!({"ask": 1}) }
}
fn carry(i: &mut Internet, kind: EffectKind) -> EffectResult {
    carry_with(i, &mut Carrier::new(SERVICES), kind)
}
fn carry_with(i: &mut Internet, c: &mut Carrier, kind: EffectKind) -> EffectResult {
    let now = i.now();
    assert!(c.start(&mut i.net, now, &start(1, kind)));
    for _ in 0..50_000 {
        i.step(4);
        let now = i.now();
        if let Some((1, r)) = c.finished(&mut i.net, now).pop() {
            return r;
        }
    }
    panic!("it never finished");
}
fn web(method: &str, url: &str) -> EffectKind {
    EffectKind::Web(Web { method: method.into(), url: url.into(), ..Default::default() })
}

#[test]
fn every_effect_becomes_a_request() {
    let mut i = Internet::new(1, Trouble { lost: 0, repeated: 0, damaged: 0, delay: 0 });
    i.online();
    assert_eq!(carry(&mut i, EffectKind::Model { turn: 1 }), EffectResult::Ok("posted".into()));
    assert_eq!(carry(&mut i, EffectKind::Send { to: "sam".into(), body: "hi".into() }), EffectResult::Ok("posted".into()));
    let posted: Vec<_> = i.posted.keys().map(String::as_str).collect();
    assert_eq!(posted, [r#"{"ask":1}"#, r#"{"id":1,"to":"sam","body":"hi"}"#]);
    let page = EffectResult::Answer { status: 200, body: "A page\n\nHello & welcome".into(), truncated: false };
    assert_eq!(carry(&mut i, web("GET", "http://a.test/page")), page);
    assert!(matches!(carry(&mut i, web("GET", "http://a.test/nothing")), EffectResult::Answer { status: 404, .. }));
    assert!(matches!(carry(&mut i, web("POST", "http://missing.test/")), EffectResult::Failed(_)));
    let now = i.now();
    assert!(!Carrier::new(SERVICES).start(&mut i.net, now, &start(1, EffectKind::Power { reboot: true })));
}

/// Threads are asked about at our services, and whoever watches hears only what is new.
#[test]
fn asking_about_threads() {
    let mut i = Internet::new(1, Trouble { lost: 0, repeated: 0, damaged: 0, delay: 0 });
    i.online();
    let said = EffectResult::Answer { status: 409, body: "open that thread first".into(), truncated: false };
    let send = Web { method: "PUT".into(), url: "t3://threads/a/send".into(), body: "{}".into(), ..Default::default() };
    assert_eq!(carry(&mut i, EffectKind::Web(send)), said);
    assert_eq!(core::mem::take(&mut i.posted), [(r#"{"method":"PUT","url":"t3://threads/a/send","body":"{}","watch":false}"#.to_string(), 1)].into());
    let watch = || EffectKind::Web(Web { method: "GET".into(), url: "t3://threads".into(), watch: true, tag: Some("list".into()), ..Default::default() });
    assert_eq!(carry(&mut i, watch()), said);
    assert_eq!(i.posted.values().copied().collect::<Vec<_>>(), [3]);
    // Nothing was changed by asking, so nobody has to wonder whether it arrived.
    for services in ["http://missing.test", "http://10.0.0.200"] {
        assert!(matches!(carry_with(&mut i, &mut Carrier::new(services), watch()), EffectResult::Failed(_)), "{services}");
    }
}

fn leaks(r: &EffectResult) -> bool {
    format!("{r:?}").to_lowercase().contains(&TOKEN.to_lowercase())
}

/// Signing in works, only where it should, and what proves it is never seen.
#[test]
fn signing_in() {
    let mut i = Internet::new(1, Trouble { lost: 0, repeated: 0, damaged: 0, delay: 0 });
    i.online();
    let mut get = |account: &str, url: &str| {
        let headers = [("authorization".to_string(), "Bearer mine".to_string())].into();
        let r = carry(&mut i, EffectKind::Web(Web { method: "GET".into(), url: url.into(), headers, sign_in: Some(account.into()), ..Default::default() }));
        assert!(!leaks(&r), "{r:?}");
        r
    };
    // This page shows what it was sent.
    let EffectResult::Answer { status: 200, body, .. } = get("google", "https://good.test/headers") else { panic!() };
    assert!(body.contains("Authorization: Bearer (secret)") && !body.contains("mine"), "{body}");
    // The page this leads to does too, but is on another site.
    let EffectResult::Answer { status: 200, body, .. } = get("google", "https://good.test/away") else { panic!() };
    assert!(!body.contains("uthorization"), "{body}");
    // This one leads to an address made of what it was sent, which is then in the reason.
    let EffectResult::Failed(why) = get("google", "https://good.test/leak") else { panic!() };
    assert!(why.contains("(secret)"), "{why}");
    for url in ["https://second.test/headers", "http://good.test/headers", "https://good.test:444/headers", "https://good.test@second.test/", "https://good.test.second.test/"] {
        let EffectResult::Failed(why) = get("google", url) else { panic!("{url}") };
        assert!(why.contains("can't be used") || why.contains("isn't a web address"), "{url}: {why}");
    }
    assert_eq!(get("bank", "https://good.test/headers"), EffectResult::Failed("nobody signed in to that".into()));
}

/// Whatever happens while signing in, the request itself was never sent.
#[test]
fn cut_off_while_signing_in() {
    // The last ones are asked. One never answers, and the other answers with far too much.
    for services in ["http://missing.test", "http://10.0.0.200", "http://a.test/hang", "http://a.test/large"] {
        let mut i = Internet::new(1, Trouble { lost: 0, repeated: 0, damaged: 0, delay: 0 });
        i.online();
        let mut c = Carrier::new(services);
        let post = Web { method: "POST".into(), url: "https://good.test/".into(), body: "x".into(), sign_in: Some("google".into()), ..Default::default() };
        let result = carry_with(&mut i, &mut c, EffectKind::Web(post));
        assert!(matches!(result, EffectResult::Failed(_)) && i.posted.is_empty(), "{services}: {result:?}");
    }
}

/// Messages and posts go out at most once, and what we say about them is true,
/// also when packets get lost and the power fails.
fn chaos(seed: u64, count: &mut BTreeMap<&str, u32>) {
    let mut rng = Rng::new(seed);
    let trouble = Trouble { lost: rng.below(30), repeated: rng.below(15), damaged: rng.below(10), delay: rng.below(120) };
    let mut i = Internet::new(seed, trouble);
    let disk = Runtime::format(SimDisk::new(1024, seed), seed | 1).unwrap();
    let mut rt = Runtime::open(disk, WALL, fos_sim::EXTENSIONS).ok().unwrap().0;
    let mut c = Carrier::new(SERVICES);
    let texts: Vec<String> = (0..6).map(|n| format!("<{n}>{}", pattern(rng.below(20_000) as usize))).collect();
    for body in &texts {
        let command = if rng.below(2) == 0 {
            Command::MessageSend { to: "amy".into(), body: body[..body.len().min(1000)].into() }
        } else {
            let url = *rng.pick(&["http://a.test/", "https://good.test/", "https://good.test/", "http://missing.test/"]);
            let sign_in = (url == "https://good.test/" && rng.below(4) > 0).then(|| "google".to_string());
            Command::Web(Web { method: "POST".into(), url: url.into(), body: body.clone(), sign_in, ..Default::default() })
        };
        assert!(matches!(rt.submit(WALL, Actor::User, command), Ok(Outcome::Done(_))), "seed {seed}");
    }
    // In some runs the machine loses power, and in some the cable falls out.
    let mut power_cut = (rng.below(3) == 0).then(|| 500 + rng.below(4000));
    let pulled = if rng.below(3) == 0 { 500 + rng.below(4000) } else { u64::MAX - 100 };
    let mut results = BTreeMap::new();
    let mut started = BTreeMap::new();
    let mut signed = BTreeSet::new();
    for _ in 0..100_000 {
        let now = i.now();
        rt.network(WALL + now, i.net.address().map(|a| format!("{a:?}"))).unwrap();
        for s in rt.pump(WALL + now).unwrap() {
            let (EffectKind::Send { body, .. } | EffectKind::Web(Web { body, .. })) = &s.kind else { unreachable!() };
            if matches!(&s.kind, EffectKind::Web(Web { sign_in: Some(_), .. })) {
                signed.insert(s.id);
            }
            let again = started.insert(s.id, body[..3].to_string());
            assert_eq!(again, None, "seed {seed}: effect {} started twice", s.id);
            c.start(&mut i.net, now, &s);
        }
        c.keep(&mut i.net, now, |id| rt.state().awaited(id));
        i.plugged = !(pulled..pulled + 100).contains(&now);
        i.step(4);
        let now = i.now();
        for (id, r) in c.finished(&mut i.net, now) {
            results.insert(id, r.clone());
            rt.effect_done(WALL + i.now(), id, r).unwrap();
        }
        if power_cut.is_some_and(|at| i.now() > at) {
            // The machine loses its memory, but what was sent is on its way.
            power_cut = None;
            *count.entry("power cuts").or_default() += 1;
            let now = i.now();
            i.net.keep(now, |_| false);
            c = Carrier::new(SERVICES);
            let mut disk = rt.into_device();
            disk.power_cycle();
            rt = Runtime::open(disk, WALL + now, fos_sim::EXTENSIONS).ok().unwrap().0;
        }
        if rt.state().effects.values().all(|e| e.state == EffectState::Unknown) {
            break;
        }
    }
    assert_eq!(started.len(), texts.len(), "seed {seed}: something never started");
    for (id, text) in started {
        let sent: u32 = i.posted.iter().filter(|(k, _)| k.contains(&text)).map(|(_, n)| n).sum();
        assert!(sent <= 1, "seed {seed}: effect {id} arrived {sent} times");
        let kind = match results.get(&id) {
            Some(EffectResult::Failed(why)) => {
                assert_eq!(sent, 0, "seed {seed}: effect {id} arrived, but we said it didn't: {why}");
                "failed"
            }
            Some(EffectResult::Unknown) => "unknown",
            Some(_) => {
                assert_eq!(sent, 1, "seed {seed}: effect {id} never arrived, but we said it did");
                "good"
            }
            None => "interrupted",
        };
        let unsure = rt.state().effects.get(&id).is_some_and(|e| e.state == EffectState::Unknown);
        assert_eq!(unsure, matches!(kind, "unknown" | "interrupted"), "seed {seed}: effect {id} is {kind}");
        *count.entry(kind).or_default() += 1;
        // These take two requests, and what a failure means depends on which one it hit.
        match results.get(&id).filter(|_| signed.contains(&id)) {
            Some(EffectResult::Failed(why)) if why.contains("a.test") => *count.entry("not signed in").or_default() += 1,
            Some(EffectResult::Unknown) => *count.entry("signed in, then unknown").or_default() += 1,
            Some(EffectResult::Answer { .. }) => *count.entry("signed in, then good").or_default() += 1,
            _ => {}
        }
    }
}
fn runs(first: u64) {
    let n = std::env::var("CHAOS_RUNS").ok().and_then(|n| n.parse().ok()).unwrap_or(200);
    let mut count = BTreeMap::new();
    (first..first + n).for_each(|seed| chaos(seed, &mut count));
    println!("{count:?}");
    // If any of these is missing, the run proved nothing about it.
    for kind in ["good", "failed", "unknown", "interrupted", "power cuts", "not signed in", "signed in, then unknown", "signed in, then good"] {
        assert!(count.contains_key(kind), "no {kind}: {count:?}");
    }
}
#[test] fn chaos_a() { runs(0) }
#[test] fn chaos_b() { runs(1_000_000) }

/// Servers that answer with nonsense, bombs and orders. Whatever they say is
/// only a result: nothing breaks, nothing is obeyed, and a request that arrived
/// is never reported as one that didn't.
fn hostile(seeds: std::ops::Range<u64>) {
    let mut count = BTreeMap::<&str, u32>::new();
    for seed in seeds {
        let mut i = Internet::new(seed, Trouble { lost: 0, repeated: 0, damaged: 0, delay: 0 });
        i.online();
        let mut rt = Runtime::open(Runtime::format(SimDisk::new(1024, seed), seed | 1).unwrap(), WALL, fos_sim::EXTENSIONS).ok().unwrap().0;
        let mut c = Carrier::new("http://evil.test");
        let ask = |method: &str, body: &str, raw| Command::Web(Web { method: method.into(), url: "http://evil.test/".into(), body: body.into(), raw, ..Default::default() });
        let signed = |method: &str, body: &str| Command::Web(Web { method: method.into(), url: "https://good.test/headers".into(), body: body.into(), sign_in: Some("google".into()), ..Default::default() });
        for command in [
            signed("GET", ""), signed("POST", "four"),
            ask("GET", "", false), ask("GET", "", true), ask("POST", "one", false), ask("POST", "two", true),
            Command::MessageSend { to: "amy".into(), body: "three".into() },
        ] {
            assert!(matches!(rt.submit(WALL, Actor::User, command), Ok(Outcome::Done(_))), "seed {seed}");
        }
        let mut kinds = BTreeMap::new();
        for _ in 0..100_000 {
            let now = i.now();
            rt.network(WALL + now, i.net.address().map(|a| format!("{a:?}"))).unwrap();
            for s in rt.pump(WALL + now).unwrap() {
                kinds.insert(s.id, s.kind.clone());
                c.start(&mut i.net, now, &s);
            }
            c.keep(&mut i.net, now, |id| rt.state().awaited(id));
            i.step(4);
            for (id, r) in c.finished(&mut i.net, now) {
                *count.entry(match &r {
                    EffectResult::Ok(_) => "ok",
                    EffectResult::Answer { .. } => "answer",
                    EffectResult::Filed { .. } => panic!("only the harness makes files"),
                    EffectResult::Failed(_) => "failed",
                    EffectResult::Unknown => "unknown",
                }).or_default() += 1;
                assert!(!leaks(&r), "seed {seed}: {r:?}");
                // Signing in is only as good as what our services say, but it never leaks or adds anything.
                if let (EffectKind::Web(Web { sign_in: Some(_), .. }), EffectResult::Answer { body, .. }) = (&kinds[&id], &r) {
                    assert!(!body.contains("X: added"), "seed {seed}: {body}");
                    *count.entry("signed in").or_default() += 1;
                }
                if let (EffectKind::Web(w), EffectResult::Failed(why)) = (&kinds[&id], &r) {
                    let sent = i.posted.get(&w.body).copied().unwrap_or(0);
                    assert!(w.repeatable() || sent == 0, "seed {seed}: \"{}\" arrived, but we said it didn't: {why}", w.body);
                }
                rt.effect_done(WALL + i.now(), id, r).unwrap();
            }
            if rt.state().effects.values().all(|e| e.state == EffectState::Unknown) {
                break;
            }
        }
        let s = rt.state();
        assert!(s.effects.values().all(|e| e.state == EffectState::Unknown), "seed {seed}: something never ended");
        assert!(i.posted.values().all(|n| *n == 1), "seed {seed}: sent twice: {:?}", i.posted);
        assert!(s.files.is_empty() && s.views.is_empty() && s.turns.is_empty(), "seed {seed}: it obeyed a server");
    }
    for kind in ["ok", "answer", "failed", "unknown", "signed in"] {
        assert!(count.contains_key(kind), "no {kind}: {count:?}");
    }
}
#[test] fn hostile_a() { hostile(0..150) }
#[test] fn hostile_b() { hostile(1000..1150) }

/// A way out where the test is the server.
#[derive(Default)]
struct Post {
    asked: Vec<(u64, To, Request)>,
    came: Vec<(u64, Result<Response, Failure>)>,
}
impl Wire for Post {
    fn start(&mut self, _: u64, id: u64, to: To, request: Request) {
        self.asked.push((id, to, request));
    }
    fn keep(&mut self, _: u64, wanted: impl Fn(u64) -> bool) {
        self.asked.retain(|a| wanted(a.0));
    }
    fn finished(&mut self) -> Vec<(u64, Result<Response, Failure>)> {
        std::mem::take(&mut self.came)
    }
}
impl Post {
    /// Answer all that was asked, and return the addresses.
    fn serve(&mut self, answer: impl Fn(&str) -> (u16, Vec<u8>)) -> Vec<String> {
        std::mem::take(&mut self.asked).into_iter().map(|(id, to, r)| {
            assert!((STREETS..1 << 53).contains(&id) && to == To::Streets && r.method == "GET" && r.headers.is_empty() && r.body.is_empty());
            let (status, body) = answer(&r.url);
            self.came.push((id, Ok(Response { status, headers: vec![], body, truncated: false })));
            r.url
        }).collect()
    }
}

const PLANET: &str = "https://tiles.openfreemap.org/planet";
fn about(tiles: &str) -> Vec<u8> {
    fos_json::json!({"tiles": [tiles]}).to_string().into_bytes()
}

/// Our own services get pictures. Nothing waits for them, and what isn't a whole file is none.
#[test]
fn pictures_come_from_the_services() {
    let (mut net, mut c) = (Post::default(), Carrier::new(SERVICES));
    let from = ["https://a.test/x.png", "t3://threads/a/pictures/b", "https://b.test/cut", "https://b.test/gone", "https://b.test/down"];
    from.iter().for_each(|f| c.picture(&mut net, 0, f));
    c.keep(&mut net, 0, |_| false);
    for (id, to, r) in std::mem::take(&mut net.asked) {
        assert!(to == To::Service && id >= STREETS && r.only_here && r.method == "POST" && r.url == format!("{SERVICES}/picture"), "{r:?}");
        let asked: fos_json::Value = fos_json::from_slice(&r.body).unwrap();
        let from = asked["from"].as_str().unwrap();
        net.came.push((id, if from.ends_with("down") {
            Err(Failure { reason: "x".into(), maybe: true })
        } else {
            Ok(Response { status: if from.ends_with("gone") { 502 } else { 200 }, headers: vec![], body: from.into(), truncated: from.ends_with("cut") })
        }));
    }
    assert_eq!(c.finished(&mut net, 0), []);
    let came = c.pictures();
    assert_eq!(came.iter().map(|(f, _)| &**f).collect::<Vec<_>>(), from);
    assert_eq!(came.into_iter().map(|(_, file)| file).collect::<Vec<_>>(), [Some(from[0].into()), Some(from[1].into()), None, None, None]);
    assert_eq!(c.pictures(), []);
}

/// Parts of maps come from the newest edition, and no effect gets in their way.
#[test]
fn streets_come_from_the_newest_edition() {
    let (mut net, mut c) = (Post::default(), Carrier::new(SERVICES));
    let newest = |url: &str| (200, if url == PLANET { about(&format!("{PLANET}/2026_a/{{z}}/{{x}}/{{y}}.pbf")) } else { url.into() });
    let parts: [Part; 2] = [(1, 0, 1), (14, 8000, 5000)];
    parts.iter().for_each(|p| c.part(&mut net, 0, *p));
    assert_eq!(net.serve(newest), [PLANET], "it asks once");
    // No effect waits for these, and they go on all the same.
    assert_eq!(c.finished(&mut net, 0), []);
    c.keep(&mut net, 0, |_| false);
    assert_eq!(net.serve(newest), [format!("{PLANET}/2026_a/1/0/1.pbf"), format!("{PLANET}/2026_a/14/8000/5000.pbf")]);
    assert_eq!(c.finished(&mut net, 0), []);
    assert_eq!(c.parts(), parts.map(|(z, x, y)| ((z, x, y), Some(format!("{PLANET}/2026_a/{z}/{x}/{y}.pbf").into_bytes()))));
    assert_eq!(c.parts(), []);
    // It knows the edition for a day.
    c.part(&mut net, 86_000_000, (2, 1, 1));
    assert_eq!(net.serve(newest).len(), 1);
    c.finished(&mut net, 86_000_000);
    c.parts();
    c.part(&mut net, 86_400_000, (2, 1, 1));
    assert_eq!(net.serve(|_| (500, vec![])), [PLANET]);
    c.finished(&mut net, 86_400_000);
    assert_eq!(c.parts(), [((2, 1, 1), None)], "whoever waits hears that it went wrong");
    // Or until that is gone.
    c.part(&mut net, 86_400_000, (2, 1, 1));
    net.serve(newest);
    c.finished(&mut net, 86_400_000);
    net.serve(|_| (404, b"no".to_vec()));
    c.finished(&mut net, 86_400_000);
    assert_eq!(c.parts(), [((2, 1, 1), None)]);
    c.part(&mut net, 86_400_000, (2, 1, 1));
    assert_eq!(net.serve(newest), [PLANET]);
}

/// The server that says where the map is can't send us anywhere else.
#[test]
fn a_map_can_not_lead_elsewhere() {
    for tiles in [
        "https://evil.test/planet/a/{z}/{x}/{y}.pbf", "http://tiles.openfreemap.org/planet/a/{z}/{x}/{y}.pbf",
        "https://tiles.openfreemap.org/planet/../x/{z}/{x}/{y}.pbf", "https://tiles.openfreemap.org/planet@evil.test/a/{z}/{x}/{y}.pbf",
        "https://tiles.openfreemap.org/planet/a?x=/{z}/{x}/{y}.pbf", "https://tiles.openfreemap.org/planet//{z}/{x}/{y}.pbf",
        "https://tiles.openfreemap.org/planet/a", "", "{z}",
    ] {
        let (mut net, mut c) = (Post::default(), Carrier::new(SERVICES));
        c.part(&mut net, 0, (1, 0, 0));
        net.serve(|_| (200, about(tiles)));
        c.finished(&mut net, 0);
        assert_eq!((net.asked.len(), c.parts()), (0, vec![((1, 0, 0), None)]), "{tiles}");
    }
    let long = format!("{PLANET}/{}/{{z}}/{{x}}/{{y}}.pbf", "a".repeat(41));
    let (mut net, mut c) = (Post::default(), Carrier::new(SERVICES));
    c.part(&mut net, 0, (1, 0, 0));
    net.serve(|_| (200, about(&long)));
    c.finished(&mut net, 0);
    assert_eq!((net.asked.len(), c.parts()), (0, vec![((1, 0, 0), None)]));
    for junk in ["[]", "{\"tiles\": 7}", "{\"tiles\": []}", "\u{0}"] {
        let (mut net, mut c) = (Post::default(), Carrier::new(SERVICES));
        c.part(&mut net, 0, (1, 0, 0));
        net.serve(|_| (200, junk.into()));
        c.finished(&mut net, 0);
        assert_eq!(c.parts(), [((1, 0, 0), None)], "{junk}");
    }
}

/// Nor by saying that it has moved, on the real network.
#[test]
fn a_map_follows_nobody() {
    let mut i = Internet::new(1, Trouble { lost: 0, repeated: 0, damaged: 0, delay: 0 });
    i.online();
    let mut c = Carrier::new(SERVICES);
    // The first is there, so all of the way to it works, and the second has moved.
    for (part, comes) in [((2, 0, 0), Some(b"a tile".to_vec())), ((1, 0, 0), None)] {
        let now = i.now();
        c.part(&mut i.net, now, part);
        let came = (0..50_000).find_map(|_| {
            i.step(4);
            let now = i.now();
            c.finished(&mut i.net, now);
            c.parts().pop()
        });
        assert_eq!(came, Some((part, comes)));
    }
}

#[test]
fn replay() {
    if let Ok(seed) = std::env::var("SEED") {
        chaos(seed.parse().unwrap(), &mut BTreeMap::new());
    }
}

/// Answer the one question about versions, and return what it says we have seen.
fn say_versions(net: &mut Post, c: &mut Carrier, now: u64, status: u16, body: &[u8]) -> String {
    c.ask_versions(net, now);
    let [(id, to, r)] = &std::mem::take(&mut net.asked)[..] else { panic!("one question") };
    assert!(*to == To::Service && *id >= STREETS && r.only_here && r.url == format!("{SERVICES}/versions"), "{r:?}");
    net.came.push((*id, Ok(Response { status, headers: vec![], body: body.into(), truncated: false })));
    c.finished(net, now);
    let asked: fos_json::Value = fos_json::from_slice(&r.body).unwrap();
    asked["seen"].as_str().unwrap().into()
}

/// The computer that runs us tells which versions there are, once for each change.
#[test]
fn hearing_of_versions() {
    let (mut net, mut c) = (Post::default(), Carrier::new(SERVICES));
    let one = r#"{"now":{"name":"one"}}"#;
    assert_eq!(say_versions(&mut net, &mut c, 0, 200, one.as_bytes()), "");
    assert_eq!(c.versions().flatten().unwrap().now.name, "one");
    assert!(c.versions().is_none());
    // Not all the time, also if it always answers at once.
    c.ask_versions(&mut net, 500);
    assert!(net.asked.is_empty());
    assert_eq!(say_versions(&mut net, &mut c, 1000, 204, b""), one);
    assert!(c.versions().is_none());
    // All of it, as an updater writes it.
    let one = r#"{"now": {"name": "one", "news": [], "more": 0}, "ready": {"name": "two", "news": ["Ferries"], "more": 3}, "last": {"at": 1798556400000, "failed": null}}"#;
    say_versions(&mut net, &mut c, 50_000, 200, one.as_bytes());
    let ready = Release { name: "two".into(), news: vec!["Ferries".into()], more: 3 };
    let all = Versions { now: Release { name: "one".into(), ..Default::default() }, ready: Some(ready), last: Some(Attempt { at: 1_798_556_400_000, failed: None }) };
    assert_eq!(c.versions(), Some(Some(all)));
    say_versions(&mut net, &mut c, 900_000, 404, b"");
    assert_eq!(c.versions(), Some(None));
    c.ask_versions(&mut net, 900_000_000);
    assert!(net.asked.is_empty(), "nobody there knows");
}

/// What makes no sense says nothing, and doesn't count as seen.
#[test]
fn hostile_answers_about_versions() {
    let (mut net, mut c) = (Post::default(), Carrier::new(SERVICES));
    let one = r#"{"now":{"name":"one"}}"#;
    say_versions(&mut net, &mut c, 0, 200, one.as_bytes());
    c.versions();
    let long = format!(r#"{{"now":{{"name":"{}"}}}}"#, "x".repeat(70_000));
    for (n, (status, bad)) in [(200, "junk"), (200, "\u{0}"), (302, one), (200, "{}"), (200, r#"{"now":{"name":7}}"#), (200, &long), (500, "no")].into_iter().enumerate() {
        assert_eq!(say_versions(&mut net, &mut c, 100_000 * (n as u64 + 1), status, bad.as_bytes()), one, "{status}");
        assert!(c.versions().is_none(), "{status}");
    }
    // Nor does a part of an answer.
    c.ask_versions(&mut net, 5_000_000);
    let id = net.asked.pop().unwrap().0;
    net.came.push((id, Ok(Response { status: 200, headers: vec![], body: r#"{"now":{"name":"two"}}"#.into(), truncated: true })));
    c.finished(&mut net, 5_000_000);
    assert!(c.versions().is_none());
}

/// It can't fill the storage or the screen, nor ask for anything in our name.
#[test]
fn hostile_versions() {
    let mut rt = Runtime::open(Runtime::format(SimDisk::new(1024, 1), 1).unwrap(), WALL, fos_sim::EXTENSIONS).ok().unwrap().0;
    let mut rng = Rng::new(7);
    let text = |rng: &mut Rng| {
        let bits = ["two\nlines", "\u{1b}[2J", "\u{202e}", "🙂", "\0", "word ", "\"\\", "{{x}}"];
        (0..rng.below(2000)).map(|_| *rng.pick(&bits)).collect::<String>()
    };
    let releases = |rng: &mut Rng| Release { name: text(rng), news: (0..rng.below(60)).map(|_| text(rng)).collect(), more: rng.next() };
    for n in 0..200 {
        let (mut now, ready) = (releases(&mut rng), (n % 3 > 0).then(|| releases(&mut rng)));
        // A name that isn't fit to show is nobody's.
        rt.versions(WALL + n, Some(Versions { now: now.clone(), ..Default::default() })).unwrap();
        assert!(rt.state().versions.is_none(), "{:?}", now.name);
        now.name = format!("n {}", n % 7);
        let last = (n % 5 == 0).then(|| Attempt { at: n, failed: Some("\n".repeat(5000) + &"x".repeat(5000)) });
        rt.versions(WALL + n, Some(Versions { now, ready, last })).unwrap();
        let s = rt.state();
        assert!(fos_json::to_string(&s.versions).len() < 40_000);
        assert!(s.chat.len() <= 1, "it only has one line in the conversation");
        assert!(s.chat.iter().all(|c| c.text.len() < 3000 && !c.text.contains(['\n', '\0', '\u{1b}'])), "{:?}", s.chat);
        assert!(s.effects.is_empty() && s.turns.is_empty() && !s.updating);
    }
}
