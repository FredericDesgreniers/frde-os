//! Apps that work for others: in the background, with outside services, and
//! when an agent asks them to.
use fos_harness::*;
use fos_sim::{disk::SimDisk, google::Google, Rng, EXTENSIONS};
use serde_json::{json, Value};

/// 27 December 2026, 14:00 UTC.
const NOW: u64 = 1_798_380_000_000;

fn runtime() -> Runtime<SimDisk> {
    let disk = Runtime::format(SimDisk::new(4096, 1), 1).unwrap();
    let mut rt = Runtime::open(disk, NOW, EXTENSIONS).ok().unwrap().0;
    rt.network(NOW, Some("10.0.0.7".into())).unwrap();
    rt
}
fn command(v: Value) -> Command {
    serde_json::from_value(v).unwrap()
}
fn user(rt: &mut Runtime<SimDisk>, now: u64, c: Value) -> Outcome {
    rt.submit(now, Actor::User, command(c)).unwrap()
}

/// A model that sends one list of commands per step, and notes the results it was shown.
struct Agent {
    steps: Vec<Vec<Value>>,
    seen: Vec<Value>,
}
/// Run until nothing is left to do, for at most `ms`.
fn live(rt: &mut Runtime<SimDisk>, now: &mut u64, ms: u64, agent: &mut Agent, web: &mut dyn FnMut(&Web) -> EffectResult) {
    let end = *now + ms;
    while *now < end {
        for s in rt.pump(*now).unwrap() {
            let r = match &s.kind {
                EffectKind::Web(w) => web(w),
                EffectKind::Model { .. } => {
                    agent.seen.push(s.request["results"].clone());
                    let commands = if agent.steps.is_empty() { vec![] } else { agent.steps.remove(0) };
                    EffectResult::Ok(json!({"say": "ok", "commands": commands}).to_string())
                }
                k => panic!("{k:?}"),
            };
            rt.effect_done(*now + 5, s.id, r).unwrap();
        }
        *now += 10;
    }
}
fn nobody() -> Agent {
    Agent { steps: vec![], seen: vec![] }
}
fn google(asked: &mut Vec<String>) -> impl FnMut(&Web) -> EffectResult + '_ {
    |w: &Web| {
        assert_eq!((w.sign_in.as_deref(), w.method.as_str()), (Some("google"), "GET"));
        asked.push(w.url.clone());
        let (status, body) = Google::default().answer(&w.url);
        EffectResult::Answer { status, body, truncated: false }
    }
}
fn screen(rt: &Runtime<SimDisk>, name: &str, now: u64) -> String {
    let v = &rt.state().views[name];
    assert_eq!(v.error, None);
    let live = Live(rt.state(), now);
    let tree = fos_app::Program::new(&v.code, v.born, &live).unwrap().view(&v.vars, &live).unwrap();
    serde_json::to_string(&tree).unwrap()
}
fn order(text: &str, words: &[&str]) {
    let at: Vec<usize> = words.iter().map(|w| text.find(w).unwrap_or_else(|| panic!("no {w} in {text}"))).collect();
    assert!(at.is_sorted(), "{words:?} at {at:?} in {text}");
}

#[test]
fn the_calendar() {
    let (mut rt, mut now, mut asked) = (runtime(), NOW, vec![]);
    // Whoever installs it gets the events in the same request.
    user(&mut rt, now, json!({"do": "prompt", "text": "what's on tomorrow?"}));
    let mut agent = Agent {
        steps: vec![vec![json!({"do": "app.install", "name": "Calendar"})], vec![json!({"do": "app.run", "name": "Calendar", "action": "upcoming", "with": {"words": "DENT"}})]],
        seen: vec![],
    };
    live(&mut rt, &mut now, 2000, &mut agent, &mut google(&mut asked));
    let first = agent.seen[1].to_string();
    order(&first, &["Install Calendar", "Calendar answered", "Standup", "Holiday", "Dentist"]);
    assert!(!first.contains("Breakfast"), "it's over: {first}");
    let second = agent.seen[2].as_array().unwrap().last().unwrap().to_string();
    assert!(second.contains("Dentist") && !second.contains("Holiday"), "{second}");
    assert!(rt.state().turns.is_empty() && rt.state().effects.is_empty());
    let file = |rt: &Runtime<SimDisk>| rt.state().files["calendar.txt"].content.to_string();
    let want = "2026-12-27 07:00-08:00 Breakfast\n2026-12-27 08:45-09:15 Standup\n2026-12-28 all day Holiday\n2026-12-28 14:30-15:00 Dentist";
    assert_eq!(file(&rt), want);
    order(&screen(&rt, "Calendar", now), &["just now", "Today", "Standup", "08:45-09:15", "Tomorrow", "Holiday", "all day", "Dentist"]);
    // Nothing of this is news for the person.
    let chat: Vec<&str> = rt.state().chat.iter().map(|c| c.text.as_str()).collect();
    assert!(!chat.iter().any(|c| c.contains("googleapis")), "{chat:?}");

    // It keeps itself up to date without being on screen, also after a restart,
    // and in a build that doesn't offer it.
    let before = asked.len();
    let mut disk = rt.into_device();
    disk.power_cycle();
    now += 11 * 60_000;
    let mut rt = Runtime::open(disk, now, &[]).ok().unwrap().0;
    rt.network(now, Some("10.0.0.7".into())).unwrap();
    let mut moved = |w: &Web| {
        asked.push(w.url.clone());
        let mut g = Google::default();
        g.events.retain(|e| e.0 != "Dentist");
        let (status, body) = g.answer(&w.url);
        EffectResult::Answer { status, body, truncated: false }
    };
    live(&mut rt, &mut now, 1000, &mut nobody(), &mut moved);
    assert!(!file(&rt).contains("Dentist"));
    assert_eq!(asked.len() - before, 2, "one round, though both the clock and the network said so");

    // A failure takes nothing away, and shows.
    let mut agent = Agent { steps: vec![vec![json!({"do": "app.run", "name": "Calendar", "action": "refresh"})]], seen: vec![] };
    user(&mut rt, now, json!({"do": "prompt", "text": "refresh it"}));
    live(&mut rt, &mut now, 1000, &mut agent, &mut |_| EffectResult::Failed("the sign-in to Google has expired".into()));
    assert!(agent.seen[1].to_string().contains("has expired"), "{:?}", agent.seen);
    order(&screen(&rt, "Calendar", now), &["may be out of date", "has expired", "Standup"]);
    assert!(file(&rt).contains("Standup"));
}

#[test]
fn the_mail() {
    let (mut rt, mut now, mut asked) = (runtime(), NOW, vec![]);
    assert!(matches!(user(&mut rt, now, json!({"do": "app.install", "name": "Mail"})), Outcome::Done(_)));
    live(&mut rt, &mut now, 1000, &mut nobody(), &mut google(&mut asked));
    let shown = screen(&rt, "Mail", now);
    order(&shown, &["Dinner on Friday?", "Robin Vale", "1 h ago, new", "It's on me", "Your invoice", "Billing"]);
    assert!(!shown.contains("Boiler"));

    let run = |action: &str, with: Value| json!({"do": "app.run", "name": "Mail", "action": action, "with": with});
    let mut agent = Agent {
        steps: vec![
            vec![run("inbox", json!({"unread": true})), run("search", json!({"words": "boiler"}))],
            vec![run("read", json!({"id": "old"})), run("search", json!({"words": "nothing like it"}))],
        ],
        seen: vec![],
    };
    user(&mut rt, now, json!({"do": "prompt", "text": "what's the boiler code?"}));
    live(&mut rt, &mut now, 1000, &mut agent, &mut google(&mut asked));
    let seen = agent.seen[1].to_string();
    assert!(seen.contains("Dinner on Friday?") && !seen.contains("invoice") && seen.contains("Boiler manual"), "{seen}");
    let seen = agent.seen[2].to_string();
    assert!(seen.contains("The code for the boiler is 7305.") && seen.contains(r#"\"found\":[]"#), "{seen}");

    // The person still sees the inbox, until they search for something.
    assert!(!screen(&rt, "Mail", now).contains("Boiler"));
    user(&mut rt, now, json!({"do": "app.press", "name": "Mail", "button": "Search", "form": {"words": "boiler"}}));
    live(&mut rt, &mut now, 500, &mut nobody(), &mut google(&mut asked));
    order(&screen(&rt, "Mail", now), &["Found in your mail", "Boiler manual"]);
    user(&mut rt, now, json!({"do": "app.press", "name": "Mail", "button": "Back to the inbox"}));

    // A new mail arrives, and only that one is downloaded.
    let before = asked.len();
    let mut more = |w: &Web| {
        asked.push(w.url.clone());
        let mut g = Google::default();
        g.mails.insert(0, ("m3", "Sam <sam@a.test>", "Running late", "Ten minutes.", true));
        let (status, body) = g.answer(&w.url);
        EffectResult::Answer { status, body, truncated: false }
    };
    now += 5 * 60_000;
    live(&mut rt, &mut now, 1000, &mut nobody(), &mut more);
    order(&screen(&rt, "Mail", now), &["Running late", "Dinner on Friday?", "Your invoice"]);
    assert_eq!(asked.len() - before, 3, "{:?}", &asked[before..]);

    // A person reads one, also when it's so long that the answer is cut off.
    let press = |rt: &mut Runtime<SimDisk>, now, button: &str| {
        let done = user(rt, now, json!({"do": "app.press", "name": "Mail", "button": button}));
        assert!(matches!(done, Outcome::Done(_)), "{done:?}");
    };
    press(&mut rt, now, "Read");
    live(&mut rt, &mut now, 500, &mut nobody(), &mut |w| {
        let mut g = Google::default();
        g.mails.push(("m3", "", "", "Ten minutes, maybe more. And then a lot of other things.", true));
        let body = g.answer(&w.url).1;
        let cut = body.find("text/html").unwrap() - 45;
        EffectResult::Answer { status: 200, body: body[..cut].into(), truncated: true }
    });
    order(&screen(&rt, "Mail", now), &["Running late", "Ten minutes, maybe more."]);
    press(&mut rt, now, "Back");
    order(&screen(&rt, "Mail", now), &["Search", "Running late", "Your invoice"]);
}

/// Counts what it asks and hears.
const COUNTER: &str = "
let state = {asked: 0, told: 0, wrong: 0};
let every = 60000;
function ask(tag) { state.asked++; os({do: 'web.request', url: 'https://a.test/' + state.asked, tag}) }
function tick() { ask('tick') }
function event(e) {
  if (e.type !== 'web') return;
  state.told++;
  if (e.status === 200 ? e.body !== 'fine' : e.status !== 0 || !e.error) state.wrong++;
  if (e.tag === 'twice') return ask('once');
  return {heard: e.tag, status: e.status};
}
const actions = {
  ask: {about: 'ask the web. with: {tag}', run(w) { ask(w.tag) }},
  double: {about: 'double n. with: {n}', run: w => w.n * 2},
};";

/// Whatever fails and whenever the power does, an app hears of each request
/// once, and the turn that waits for it goes on after that.
fn chaos(seed: u64, count: &mut [u32; 5]) {
    let mut rng = Rng::new(seed);
    let mut now = NOW;
    let disk = Runtime::format(SimDisk::new(2048, seed), seed | 1).unwrap();
    let mut rt = Some(Runtime::open(disk, now, EXTENSIONS).ok().unwrap().0);
    assert!(matches!(user(rt.as_mut().unwrap(), now, json!({"do": "view.save", "name": "C", "code": COUNTER})), Outcome::Done(_)));
    let mut work: Vec<Start> = vec![];
    for step in 0..400 {
        let most = *rng.pick(&[500, 500, 500, 500, 500, 500, 500, 500, 500, 40_000]);
        now += rng.below(most);
        let mut m = rt.take().unwrap();
        // Towards the end everything works again.
        let trouble = step < 300;
        if trouble && rng.below(15) == 0 {
            m.device().crash_in = Some(rng.below(5));
        }
        let mut turn = |m: &mut Runtime<SimDisk>| -> Result<(), Fatal> {
            if rng.below(12) == 0 || m.state().network.is_none() {
                m.network(now, (rng.below(4) > 0 || !trouble).then(|| "10.0.0.7".into()))?;
            }
            match rng.below(20) {
                0 if trouble && m.state().turns.len() < 4 => drop(m.submit(now, Actor::User, Command::Prompt { text: "go".into() })?),
                1 if trouble && m.state().effects.len() < 20 => {
                    let tag = *rng.pick(&["once", "twice"]);
                    m.submit(now, Actor::User, command(json!({"do": "app.run", "name": "C", "action": "ask", "with": {"tag": tag}})))?;
                }
                _ => {}
            }
            work.extend(m.pump(now)?);
            while !work.is_empty() && (rng.below(3) > 0 || !trouble) {
                let s = work.swap_remove(rng.below(work.len() as u64) as usize);
                let r = match (&s.kind, if trouble { rng.below(8) } else { 9 }) {
                    (_, 0) => EffectResult::Failed("offline".into()),
                    (_, 1) => EffectResult::Unknown,
                    (EffectKind::Model { .. }, _) => {
                        let results = s.request["results"].to_string();
                        count[0] += results.contains("heard") as u32;
                        let ask = |tag: &str| json!({"do": "app.run", "name": "C", "action": "ask", "with": {"tag": tag}});
                        let commands = if rng.below(3) == 0 { vec![] } else { vec![ask("twice"), ask("once")] };
                        EffectResult::Ok(json!({"commands": commands}).to_string())
                    }
                    _ => EffectResult::Answer { status: 200, body: "fine".into(), truncated: false },
                };
                m.effect_done(now, s.id, r.clone())?;
                if rng.below(6) == 0 {
                    m.effect_done(now, s.id, r)?;
                }
            }
            Ok(())
        };
        let on = turn(&mut m).is_ok() && !(trouble && rng.below(30) == 0);
        if !on {
            count[1] += 1;
            count[2] += work.iter().any(|s| matches!(s.kind, EffectKind::Web(_))) as u32;
            work.clear();
            let mut disk = m.into_device();
            disk.power_cycle();
            m = Runtime::open(disk, now, EXTENSIONS).ok().unwrap().0;
        }
        let s = m.state();
        let v = &s.views["C"];
        assert_eq!(v.error, None, "seed {seed}");
        let n = |name: &str| v.vars["state"][name].as_u64().unwrap();
        let waiting = s.effects.values().filter(|e| matches!(e.kind, EffectKind::Web(_))).count() as u64;
        assert_eq!(n("asked"), n("told") + waiting, "seed {seed}, step {step}");
        assert_eq!(n("wrong"), 0, "seed {seed}");
        count[3] = count[3].max(n("told") as u32);
        count[4] += s.effects.values().any(|e| e.turn.is_some()) as u32;
        rt = Some(m);
    }
    let mut rt = rt.unwrap();
    user(&mut rt, now, json!({"do": "view.delete", "name": "C"}));
    live(&mut rt, &mut now, 60_000, &mut nobody(), &mut |_| EffectResult::Failed("gone".into()));
    assert!(rt.state().turns.is_empty() && rt.state().effects.is_empty(), "seed {seed}: {:?}", rt.state().effects);
}
fn runs(first: u64) {
    let n = std::env::var("CHAOS_RUNS").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
    let mut count = [0; 5];
    (first..first + n).for_each(|seed| chaos(seed, &mut count));
    println!("{count:?}");
    // Turns got answers, power failed, also with requests on their way, and turns waited.
    assert!(count.iter().all(|c| *c > 0), "{count:?}");
}
#[test] fn chaos_a() { runs(0) }
#[test] fn chaos_b() { runs(1_000_000) }
#[test]
fn replay() {
    if let Ok(seed) = std::env::var("SEED") {
        chaos(seed.parse().unwrap(), &mut [0; 5]);
    }
}

/// An agent makes itself a tool in one request, and has it in the next.
#[test]
fn an_agent_makes_its_own_tools() {
    let (mut rt, mut now) = (runtime(), NOW);
    let ask = |rt: &mut Runtime<SimDisk>| drop(user(rt, now, json!({"do": "prompt", "text": "go"})));
    ask(&mut rt);
    let mut agent = Agent { steps: vec![vec![json!({"do": "view.save", "name": "Sums", "code": COUNTER})]], seen: vec![] };
    live(&mut rt, &mut now, 200, &mut agent, &mut |_| panic!());
    let request = model_request(rt.state(), EXTENSIONS, 0);
    assert_eq!(request["actions"]["Sums"]["double"], "double n. with: {n}");
    assert!(request["can_install"].to_string().contains("Google Calendar"));

    drop(user(&mut rt, now, json!({"do": "prompt", "text": "go"})));
    let run = |action: &str, with: Value| json!({"do": "app.run", "name": "Sums", "action": action, "with": with});
    let mut agent = Agent { steps: vec![vec![run("double", json!({"n": 21})), run("double", json!(null)), run("fly", json!({})), run("double", json!({"n": 4}))]], seen: vec![] };
    live(&mut rt, &mut now, 200, &mut agent, &mut |_| panic!());
    let seen: Vec<&str> = agent.seen[1].as_array().unwrap().iter().map(|r| r.as_str().unwrap()).collect();
    assert_eq!((seen[0], seen[3]), ("Sums answered to double: 42", "Sums answered to double: 8"));
    assert!(seen[1].contains("rejected") && seen[2].contains("only: ask, double"), "{seen:?}");
}

/// What an app opens once its answer is there opens on the screen where the agent was asked.
#[test]
fn an_answer_opens_where_it_was_asked() {
    let (mut rt, mut now) = (runtime(), NOW);
    let code = "function event(e) { if (e.type === 'web') os({do: 'view.open', name: 'W'}) }
const actions = {ask: {about: 'ask', run() { os({do: 'web.request', url: 'https://a.test/', tag: 'x'}) }}};";
    user(&mut rt, now, json!({"do": "view.save", "name": "W", "code": code}));
    assert!(rt.screen(now, 1, true).unwrap());
    rt.submit_on(1, now, Actor::User, serde_json::from_value(json!({"do": "prompt", "text": "go"})).unwrap()).unwrap();
    // Meanwhile the person does something on the other one.
    user(&mut rt, now, json!({"do": "theme.set", "name": "light"}));
    let mut agent = Agent { steps: vec![vec![json!({"do": "app.run", "name": "W", "action": "ask"})]], seen: vec![] };
    live(&mut rt, &mut now, 200, &mut agent, &mut |_| EffectResult::Answer { status: 200, body: "fine".into(), truncated: false });
    assert_eq!((rt.state().open_on(0), rt.state().open_on(1)), (None, Some("W")));
}

/// A stopped turn doesn't come back, and what an app does by itself is limited.
#[test]
fn stopping_and_limits() {
    let (mut rt, mut now) = (runtime(), NOW);
    let endless = "let state = {n: 0}; function event(e) { if (e.type === 'web') ask() }
function ask() { state.n++; os({do: 'web.request', url: 'https://a.test/' + state.n, tag: 'x'}) }
const actions = {go: {about: 'go', run() { ask() }}};";
    user(&mut rt, now, json!({"do": "view.save", "name": "E", "code": endless}));
    user(&mut rt, now, json!({"do": "prompt", "text": "go"}));
    let mut agent = Agent { steps: vec![vec![json!({"do": "app.run", "name": "E", "action": "go"})]], seen: vec![] };
    live(&mut rt, &mut now, 5000, &mut agent, &mut |_| EffectResult::Failed("no".into()));
    assert!(rt.state().views["E"].error.as_ref().unwrap().contains("too many commands"));
    assert!(rt.state().turns.is_empty() && agent.seen[1].to_string().contains("E stopped"), "{:?}", agent.seen);

    // While it's waiting for an app, a turn can be stopped.
    user(&mut rt, now, json!({"do": "app.restart", "name": "E"}));
    user(&mut rt, now, json!({"do": "prompt", "text": "go"}));
    let turn = *rt.state().turns.keys().next().unwrap();
    let start = rt.pump(now).unwrap().remove(0);
    rt.effect_done(now, start.id, EffectResult::Ok(json!({"commands": [{"do": "app.run", "name": "E", "action": "go"}]}).to_string())).unwrap();
    let request = rt.pump(now).unwrap().remove(0);
    user(&mut rt, now, json!({"do": "turn.cancel", "turn": turn}));
    rt.effect_done(now, request.id, EffectResult::Failed("no".into())).unwrap();
    assert!(rt.state().turns.is_empty());
    // The next one is the app's own.
    assert!(rt.state().effects.values().all(|e| e.turn.is_none()));

    // What it was about to send is not sent, and what the app sends by itself is.
    rt.network(now, None).unwrap();
    let posts = "function event() {}
const actions = {post: {about: 'post', run() { for (const n of [1, 2]) os({do: 'web.request', method: 'POST', url: 'https://a.test/', body: 'same', tag: 'p'}) }}};";
    user(&mut rt, now, json!({"do": "view.save", "name": "P", "code": posts}));
    user(&mut rt, now, json!({"do": "app.run", "name": "P", "action": "post"}));
    let waiting = |rt: &Runtime<SimDisk>| rt.state().effects.values().filter(|e| matches!(&e.kind, EffectKind::Web(w) if w.body == "same")).count();
    assert_eq!(waiting(&rt), 2, "equal posts are two posts");
    rt.network(now, Some("here".into())).unwrap();
    user(&mut rt, now, json!({"do": "prompt", "text": "go"}));
    let turn = *rt.state().turns.keys().next().unwrap();
    let start = rt.pump(now).unwrap().into_iter().find(|s| matches!(s.kind, EffectKind::Model { .. })).unwrap();
    rt.network(now, None).unwrap();
    let steps = json!({"commands": [{"do": "app.run", "name": "P", "action": "post"}, {"do": "message.send", "to": "amy", "body": "hi"}]});
    rt.effect_done(now, start.id, EffectResult::Ok(steps.to_string())).unwrap();
    let messages = |rt: &Runtime<SimDisk>| rt.state().effects.values().filter(|e| matches!(e.kind, EffectKind::Send { .. })).count();
    assert_eq!((waiting(&rt), messages(&rt)), (4, 1));
    user(&mut rt, now, json!({"do": "turn.cancel", "turn": turn}));
    assert_eq!((waiting(&rt), messages(&rt)), (2, 0));
    user(&mut rt, now, json!({"do": "view.delete", "name": "P"}));

    // Without a network, asking again and again for the same thing is asking once.
    rt.network(now, None).unwrap();
    let again = "let every = 60000; function tick() { os({do: 'web.request', url: 'https://b.test/', tag: 'x'}) } function event() {}";
    user(&mut rt, now, json!({"do": "view.delete", "name": "E"}));
    assert!(matches!(user(&mut rt, now, json!({"do": "view.save", "name": "A", "code": again})), Outcome::Done(_)));
    for _ in 0..200 {
        now += 60_000;
        assert_eq!(rt.pump(now).unwrap(), []);
    }
    let same = |e: &&Effect| matches!(&e.kind, EffectKind::Web(w) if w.url == "https://b.test/");
    assert_eq!(rt.state().effects.values().filter(same).count(), 1);
    assert_eq!(rt.state().views["A"].error, None);

    let no = |rt: &mut Runtime<SimDisk>, c: Value, why: &str| {
        assert!(matches!(user(rt, now, c), Outcome::Rejected(w) if w.contains(why)), "{why}");
    };
    no(&mut rt, json!({"do": "app.install", "name": "Doom"}), "only Calendar, Mail and Maps can be");
    no(&mut rt, json!({"do": "web.request", "url": "http://a.test", "sign_in": "google"}), "https://");
    no(&mut rt, json!({"do": "web.request", "url": "https://a.test", "save": "a", "tag": "b"}), "not both");
}

/// A post that may have gone through is never repeated by itself. The app is
/// told so once, and hears the answer if someone decides to send it again.
#[test]
fn an_interrupted_post() {
    let (mut rt, now) = (runtime(), NOW);
    let code = "let state = {heard: []}; function event(e) { if (e.type === 'web') state.heard.push(e.error || e.status) }
const actions = {post: {about: 'post', run() { os({do: 'web.request', method: 'POST', url: 'https://a.test/', body: 'x', tag: 'p'}) }}};";
    user(&mut rt, now, json!({"do": "view.save", "name": "P", "code": code}));
    user(&mut rt, now, json!({"do": "app.run", "name": "P", "action": "post"}));
    let id = rt.pump(now).unwrap().remove(0).id;
    for _ in 0..2 {
        rt.effect_done(now, id, EffectResult::Unknown).unwrap();
        assert_eq!(rt.pump(now).unwrap(), []);
    }
    let heard = |rt: &Runtime<SimDisk>| rt.state().views["P"].vars["state"]["heard"].clone();
    assert_eq!(heard(&rt), json!(["it was interrupted, and may or may not have gone through"]));
    user(&mut rt, now, json!({"do": "effect.resolve", "id": id, "again": true}));
    assert_eq!(rt.pump(now).unwrap().remove(0).id, id);
    rt.effect_done(now, id, EffectResult::Answer { status: 201, body: String::new(), truncated: false }).unwrap();
    assert_eq!(heard(&rt)[1], 201);
    assert!(rt.state().effects.is_empty());
}

/// Each build has its own list, so that nobody is offered what isn't for them.
#[test]
fn only_what_a_build_offers_can_be_installed() {
    const LAMP: Extension = Extension::new("// Lamp: the light on the desk\nlet state = {on: false};\nfunction view() { return [] }\n");
    let now = NOW;
    let mut rt = Runtime::open(Runtime::format(SimDisk::new(1024, 1), 1).unwrap(), now, &[LAMP]).ok().unwrap().0;
    let offered = |rt: &Runtime<SimDisk>, list| model_request(rt.state(), list, 0)["can_install"].clone();
    assert_eq!(offered(&rt, &[LAMP]), json!([{"name": "Lamp", "about": "the light on the desk"}]));
    let mail = json!({"do": "app.install", "name": "Mail"});
    assert!(matches!(user(&mut rt, now, mail.clone()), Outcome::Rejected(w) if w.contains("Lamp") && !w.contains("Calendar")));
    assert!(matches!(user(&mut rt, now, json!({"do": "app.install", "name": "Lamp"})), Outcome::Done(_)));
    assert_eq!(offered(&rt, &[LAMP]), json!([]));

    // Another build keeps what was installed, but doesn't offer it.
    let mut rt = Runtime::open(rt.into_device(), now, EXTENSIONS).ok().unwrap().0;
    assert_eq!(rt.state().views["Lamp"].vars["state"]["on"], false);
    assert!(matches!(user(&mut rt, now, json!({"do": "app.install", "name": "Lamp"})), Outcome::Rejected(_)));
    assert!(matches!(user(&mut rt, now, mail), Outcome::Done(_)));
}

#[test]
fn the_first_line_of_an_extension_says_what_it_is() {
    let e = Extension::new("// Été: it's: warm\nlet a = 1;\n");
    assert_eq!((e.name, e.about, e.code), ("Été", "it's: warm", "// Été: it's: warm\nlet a = 1;\n"));
    for bad in ["", "// ", "let a = 1;", "// Name\n// b: c", "// : about", "// Name: ", "// Name:\nabout", "// Name: \nabout"] {
        assert!(std::panic::catch_unwind(|| Extension::new(bad)).is_err(), "{bad:?}");
    }
}

/// Places as Photon has them, and the way from one to another as OSRM does.
fn atlas(w: &Web) -> EffectResult {
    assert_eq!((w.method.as_str(), w.sign_in.as_deref(), w.headers["User-Agent"].as_str()), ("GET", None, "frde_os"));
    let one = |name: &str, kind: &str, lat: f64, lon: f64| json!({"type": "Feature", "properties": {"type": kind, "name": name, "street": "Avenue Anatole France", "housenumber": "5", "city": "Paris", "country": "France"}, "geometry": {"type": "Point", "coordinates": [lon, lat]}});
    let body = if let Some(route) = w.url.strip_prefix("https://routing.openstreetmap.de/routed-bike/route/v1/driving/") {
        assert!(route == "2.2945,48.8584;2.3376,48.8606?overview=full&geometries=geojson", "{route}");
        let line: Vec<_> = (0..200).map(|i| json!([2.2945 + i as f64 * 0.0002, 48.8584 + i as f64 * 0.00001])).collect();
        json!({"code": "Ok", "routes": [{"distance": 3962.7, "duration": 1214.5, "geometry": {"type": "LineString", "coordinates": line}}]})
    } else if w.url.contains("/routed-") {
        return EffectResult::Answer { status: 400, body: json!({"code": "NoRoute", "message": "Impossible route between points"}).to_string(), truncated: false };
    } else {
        let words = w.url.strip_prefix("https://photon.komoot.io/api/?q=").unwrap().split('&').next().unwrap();
        let all = [("Eiffel%20Tower", one("Eiffel Tower", "house", 48.8584, 2.2945)), ("Louvre", one("Louvre", "house", 48.8606, 2.3376)), ("museum", one("Louvre", "house", 48.8606, 2.3376))];
        let mut found: Vec<Value> = all.into_iter().filter(|(w, _)| *w == words).map(|(_, f)| f).collect();
        if words == "museum" {
            found.push(one("Musée d'Orsay", "house", 48.86, 2.3265));
        }
        json!({"type": "FeatureCollection", "features": found})
    };
    EffectResult::Answer { status: 200, body: body.to_string(), truncated: false }
}

/// An agent asks for a place and a route, gets what it can use elsewhere, and the
/// person sees both on the map.
#[test]
fn maps_find_places_and_the_way() {
    let (mut rt, mut now) = (runtime(), NOW);
    user(&mut rt, now, json!({"do": "prompt", "text": "how do I cycle from the Eiffel Tower to the Louvre?"}));
    let run = |action: &str, with: Value| vec![json!({"do": "app.run", "name": "Maps", "action": action, "with": with})];
    let mut agent = Agent {
        steps: vec![
            vec![json!({"do": "app.install", "name": "Maps"})], run("find", json!({"words": "museum"})),
            run("route", json!({"from": "Eiffel Tower", "to": "48.8606, 2.3376", "by": "bike"})),
            run("route", json!({"from": "Eiffel Tower", "to": "Louvre", "by": "car"})), run("route", json!({"from": "Nowhere", "to": "Louvre"})),
            run("route", json!({"from": "Louvre"})), run("find", json!({})), run("route", json!({"from": ",", "to": "Louvre"})),
        ],
        seen: vec![],
    };
    let mut web = |w: &Web| atlas(w);
    live(&mut rt, &mut now, 5000, &mut agent, &mut web);
    let seen: Vec<String> = agent.seen.iter().map(Value::to_string).collect();
    assert!(seen[2].contains("Musée d'Orsay") && seen[2].contains("Avenue Anatole France 5, Paris, France"), "{}", seen[2]);
    assert!(seen[3].contains("\\\"km\\\":4,") || seen[3].contains("\"km\":4,"), "{}", seen[3]);
    // A model reads that, so it isn't all 200 points of it.
    assert!(seen[3].matches("[48.").count() < 70, "{}", seen[3]);
    for (n, why) in [(4, "no way to go there"), (5, "can't find Nowhere"), (6, "needs a place"), (7, "say what to look for"), (8, "can't find ,")] {
        assert!(seen[n].contains(why), "{}", seen[n]);
    }

    // And by hand.
    user(&mut rt, now, json!({"do": "view.open", "name": "Maps"}));
    user(&mut rt, now, json!({"do": "app.press", "name": "Maps", "button": "Find", "form": {"words": "museum"}}));
    live(&mut rt, &mut now, 100, &mut nobody(), &mut web);
    order(&screen(&rt, "Maps", now), &["Louvre", "Musée d'Orsay", "Directions"]);
    // Two are called that, on the map and in the list, and either will do.
    user(&mut rt, now, json!({"do": "app.press", "name": "Maps", "button": "Musée d'Orsay"}));
    assert!(screen(&rt, "Maps", now).contains("Go to Musée d'Orsay"));
    user(&mut rt, now, json!({"do": "app.press", "name": "Maps", "button": "Go to Musée d'Orsay"}));
    assert_eq!(rt.state().views["Maps"].vars["state"]["to"], "48.86000, 2.32650");
    user(&mut rt, now, json!({"do": "app.press", "name": "Maps", "button": "Cycle", "form": {"from": "Eiffel Tower", "to": "Louvre"}}));
    live(&mut rt, &mut now, 100, &mut nobody(), &mut web);
    let shown = screen(&rt, "Maps", now);
    order(&shown, &["20 min, 4.0 km: cycle from Eiffel Tower to Louvre", "\"type\":\"map\""]);
    assert!(shown.contains("\"path\"") && !shown.contains("no way"));
    // Then it finds what is near where the map is now.
    user(&mut rt, now, json!({"do": "map.move", "name": "Maps", "map": "Maps", "center": [48.85, 2.35], "zoom": 14}));
    live(&mut rt, &mut now, 100, &mut nobody(), &mut web);
    user(&mut rt, now, json!({"do": "app.press", "name": "Maps", "button": "Find", "form": {"words": "museum"}}));
    let mut near = |w: &Web| {
        assert!(w.url.ends_with("&lat=48.85&lon=2.35&zoom=14"), "{}", w.url);
        atlas(w)
    };
    live(&mut rt, &mut now, 100, &mut nobody(), &mut near);
    // Services that are away or talk nonsense are only a message.
    for answer in [EffectResult::Failed("offline".into()), EffectResult::Answer { status: 429, body: "slow down".into(), truncated: false }, EffectResult::Answer { status: 200, body: "<html>".into(), truncated: false }] {
        user(&mut rt, now, json!({"do": "app.press", "name": "Maps", "button": "Find", "form": {"words": "museum"}}));
        live(&mut rt, &mut now, 100, &mut nobody(), &mut |_: &Web| answer.clone());
        assert!(!rt.state().views["Maps"].vars["state"]["error"].as_str().unwrap().is_empty());
        screen(&rt, "Maps", now);
    }
    // Of what a service says about places, only those are left that are some.
    let at = |c: Value| json!({"properties": {"name": {"a": 1}, "city": 7, "type": []}, "geometry": {"coordinates": c}});
    for features in [json!([null, 1, {}, {"geometry": 1}, at(json!([2, 91])), at(json!(["x", 1])), at(json!({})), at(json!([2.5, 48.5]))]), json!({"a": 1}), json!(null)] {
        let some = features.is_array();
        user(&mut rt, now, json!({"do": "app.press", "name": "Maps", "button": "Find", "form": {"words": "museum"}}));
        live(&mut rt, &mut now, 100, &mut nobody(), &mut |_: &Web| EffectResult::Answer { status: 200, body: json!({"features": features}).to_string(), truncated: false });
        assert_eq!(rt.state().views["Maps"].vars["state"]["places"].as_array().unwrap().len(), some as usize);
        order(&screen(&rt, "Maps", now), &["\"type\":\"map\"", "Directions"]);
    }
    let many = vec![at(json!([2.5, 48.5])); 400];
    user(&mut rt, now, json!({"do": "app.press", "name": "Maps", "button": "Find", "form": {"words": "museum"}}));
    live(&mut rt, &mut now, 100, &mut nobody(), &mut |_: &Web| EffectResult::Answer { status: 200, body: json!({"features": many}).to_string(), truncated: false });
    assert_eq!(rt.state().views["Maps"].vars["state"]["places"].as_array().unwrap().len(), 8);
    order(&screen(&rt, "Maps", now), &["\"type\":\"map\"", "Directions"]);
    // Every corner of a long way doesn't come through, so then it asks for less.
    let mut asked = vec![];
    user(&mut rt, now, json!({"do": "app.press", "name": "Maps", "button": "Cycle", "form": {"from": "48.8584, 2.2945", "to": "48.8606, 2.3376"}}));
    live(&mut rt, &mut now, 100, &mut nobody(), &mut |w: &Web| {
        asked.push(w.url.clone());
        match w.url.contains("overview=full") {
            true => EffectResult::Answer { status: 200, body: "{\"code\": \"Ok\", \"rou".into(), truncated: true },
            false => EffectResult::Answer { status: 200, body: json!({"routes": [{"distance": 3962.7, "duration": 1214.5, "geometry": {"coordinates": [[2.2945, 48.8584], [2.3376, 48.8606]]}}]}).to_string(), truncated: false },
        }
    });
    assert!(asked.len() == 2 && asked[1].contains("overview=simplified"), "{asked:?}");
    order(&screen(&rt, "Maps", now), &["20 min, 4.0 km: cycle"]);
}
