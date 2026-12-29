//! Apps that work for others: in the background, with outside services, and
//! when an agent asks them to.
use fos_harness::*;
use fos_sim::{disk::SimDisk, google::Google, Rng, EXTENSIONS};
use fos_json::{json, Value};

/// 27 December 2026, 14:00 UTC.
const NOW: u64 = 1_798_380_000_000;

fn runtime() -> Runtime<SimDisk> {
    let disk = Runtime::format(SimDisk::new(4096, 1), 1).unwrap();
    let mut rt = Runtime::open(disk, NOW, EXTENSIONS).ok().unwrap().0;
    rt.network(NOW, Some("10.0.0.7".into())).unwrap();
    rt
}
fn command(v: Value) -> Command {
    fos_json::from_value(v).unwrap()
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
                    agent.seen.push(s.request.clone());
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
    fos_json::to_string(&tree)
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
    let first = agent.seen[1]["results"].to_string();
    order(&first, &["Install Calendar", "Calendar answered", "Standup", "Holiday", "Dentist"]);
    assert!(!first.contains("Breakfast"), "it's over: {first}");
    let second = agent.seen[2]["results"].as_array().unwrap().last().unwrap().to_string();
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
    assert!(agent.seen[1]["results"].to_string().contains("has expired"), "{:?}", agent.seen);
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
    let seen = agent.seen[1]["results"].to_string();
    assert!(seen.contains("Dinner on Friday?") && !seen.contains("invoice") && seen.contains("Boiler manual"), "{seen}");
    let seen = agent.seen[2]["results"].to_string();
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
    let request = agent.seen.last().unwrap();
    assert_eq!(request["actions"]["Sums"]["double"], "double n. with: {n}");
    assert!(request["can_install"].to_string().contains("Google Calendar"));

    drop(user(&mut rt, now, json!({"do": "prompt", "text": "go"})));
    let run = |action: &str, with: Value| json!({"do": "app.run", "name": "Sums", "action": action, "with": with});
    let mut agent = Agent { steps: vec![vec![run("double", json!({"n": 21})), run("double", json!(null)), run("fly", json!({})), run("double", json!({"n": 4}))]], seen: vec![] };
    live(&mut rt, &mut now, 200, &mut agent, &mut |_| panic!());
    let seen: Vec<&str> = agent.seen[1]["results"].as_array().unwrap().iter().map(|r| r["result"].as_str().unwrap()).collect();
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
    rt.submit_on(1, now, Actor::User, fos_json::from_value(json!({"do": "prompt", "text": "go"})).unwrap()).unwrap();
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
    assert!(rt.state().turns.is_empty() && agent.seen[1]["results"].to_string().contains("E stopped"), "{:?}", agent.seen);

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
    no(&mut rt, json!({"do": "app.install", "name": "Doom"}), "only Calendar, Mail, Maps and Threads can be");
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
    let offered = |rt: &Runtime<SimDisk>, list| model_request(rt.state(), list, 0, None, Value::Null)["can_install"].clone();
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

/// One step of an agent that thinks it's done, and what it was shown for it.
fn step(rt: &mut Runtime<SimDisk>, now: u64, commands: Value) -> Value {
    let start = rt.pump(now).unwrap().into_iter().find(|s| matches!(s.kind, EffectKind::Model { .. })).expect("the turn goes on");
    let done = commands.as_array().is_some_and(|c| !c.is_empty());
    rt.effect_done(now, start.id, EffectResult::Ok(json!({"say": "", "commands": commands, "done": done}).to_string())).unwrap();
    start.request
}
/// Answer the only request that is on its way.
fn answer(rt: &mut Runtime<SimDisk>, now: u64, body: String) {
    let start = rt.pump(now).unwrap().into_iter().find(|s| matches!(s.kind, EffectKind::Web(_))).expect("a request");
    rt.effect_done(now, start.id, EffectResult::Answer { status: 200, body, truncated: false }).unwrap();
}
/// A disk as large as the one in a browser.
fn big() -> Runtime<SimDisk> {
    let disk = Runtime::format(SimDisk::new(16384, 1), 1).unwrap();
    let mut rt = Runtime::open(disk, NOW, EXTENSIONS).ok().unwrap().0;
    rt.network(NOW, Some("10.0.0.7".into())).unwrap();
    rt
}
const ARTICLE: &str = "let state = {text: '', error: ''};
os({do: 'web.request', url: 'https://wiki.test/Canada', tag: 'a'});
function event(e) {
  if (e.type !== 'web') return;
  try { state.text = JSON.parse(e.body).text; state.error = '' } catch (x) { state.error = 'Could not parse the article.' }
}
function view() { return [{type: 'heading', text: 'Canada'}, {type: 'text', text: state.error || state.text.length + ' letters'}, {type: 'text', text: state.text}] }";

/// An agent that says it's done still gets to see what its app made of the answer, also
/// when the app hides that something went wrong. If all is well, it has nothing to add.
#[test]
fn an_agent_sees_what_its_app_shows() {
    let long = json!({"text": "Canada \"is\" large. ".repeat(20_000)}).to_string();
    for (body, shows) in [("{\"text\": \"cut o", "Canada | Could not parse the article."), (&*long, "Canada | 380000 letters")] {
        let mut rt = big();
        user(&mut rt, NOW, json!({"do": "prompt", "text": "canada"}));
        step(&mut rt, NOW, json!([{"do": "view.save", "name": "Canada", "code": ARTICLE}, {"do": "view.open", "name": "Canada"}]));
        assert_eq!(rt.state().turns.len(), 1, "it isn't over while the app waits");
        answer(&mut rt, NOW, body.into());
        let seen = step(&mut rt, NOW, json!([]));
        assert!(seen["open_app"]["shows"].as_str().unwrap().starts_with(shows), "{}", seen["open_app"]);
        assert!(screen(&rt, "Canada", NOW).len() > rt.state().views["Canada"].vars["state"]["text"].as_str().unwrap().len(), "all of it is on the page");
        let results = seen["results"].to_string();
        assert!(results.contains(&format!("GET https://wiki.test/Canada answered 200 with {} characters", body.chars().count())), "{results}");
        assert_eq!(results.contains("Could not parse"), shows.contains("Could not"));
        assert!(rt.state().turns.is_empty());
    }
    // Without a request there is nothing to wait for.
    let mut rt = big();
    user(&mut rt, NOW, json!({"do": "prompt", "text": "light"}));
    step(&mut rt, NOW, json!([{"do": "theme.set", "name": "light"}]));
    assert!(rt.state().turns.is_empty());
}

/// A long answer is kept whole, and an agent reads, searches and changes any part of it.
#[test]
fn a_long_answer_is_kept_whole() {
    let mut rt = big();
    let body: String = (0..40_000).map(|n| format!("é{n}\n")).collect();
    let ask = json!([{"do": "web.request", "url": "https://wiki.test/all"}]);
    let last = |v: &Value| v["results"].as_array().unwrap().last().unwrap()["result"].as_str().unwrap().to_string();
    let next = |rt: &mut Runtime<SimDisk>, commands: Value| {
        user(rt, NOW, json!({"do": "prompt", "text": "go"}));
        let start = rt.pump(NOW).unwrap().remove(0);
        rt.effect_done(NOW, start.id, EffectResult::Ok(json!({"commands": commands}).to_string())).unwrap();
        if commands[0]["do"] == "web.request" {
            answer(rt, NOW, body.clone());
        }
        last(&step(rt, NOW, json!([])))
    };
    let told = next(&mut rt, ask.clone());
    let path = rt.state().files.keys().next().unwrap().clone();
    // A page shows what a page can hold, and says how much more there is.
    let mut shown = |many: usize| {
        user(&mut rt, NOW, json!({"do": "file.write", "path": "long", "content": "é".repeat(many)}));
        let shown = fos_ui::Data::file(&Live(rt.state(), NOW), "long").unwrap();
        user(&mut rt, NOW, json!({"do": "file.delete", "path": "long"}));
        shown
    };
    assert!(shown(256 << 10) == "é".repeat(256 << 10));
    let shown = shown(300 << 10);
    assert!(shown.starts_with(&"é".repeat(256 << 10)) && shown.ends_with("…\n\nThis is only the start: 512 KB of 600 KB."));
    assert!(path.starts_with("web/wiki.test ") && *rt.state().files[&path].content == *body);
    assert!(told.contains(&format!("in {path}, which starts with:\né0\n")) && told.contains("from 32768") && told.len() < 50_000, "{told}");
    assert!(!rt.state().finished.iter().any(|f| rt.state().undoable(f.turn)), "reading isn't something to undo");

    let found = next(&mut rt, json!([{"do": "file.find", "path": path, "text": "É39999"}]));
    let at: usize = found.lines().nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert_eq!(body.chars().skip(at).take(6).collect::<String>(), "é39999");
    let many = next(&mut rt, json!([{"do": "file.find", "path": path, "text": "é399"}]));
    assert!(many.contains("in 111 places") && many.lines().count() == 21, "{many}");
    let rest: usize = many.split("the rest is from ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!(next(&mut rt, json!([{"do": "file.find", "path": path, "text": "é399", "from": rest}])).contains("in 91 places"));
    let read = next(&mut rt, json!([{"do": "file.read", "path": path, "from": at, "length": 6}]));
    let all = body.chars().count();
    assert_eq!(read, format!("{path} contains characters {at} to {} of {all}:\né39999", at + 6));
    let edit = |old: &str| json!([{"do": "file.edit", "path": path, "old": old, "new": "the end"}]);
    assert!(next(&mut rt, edit("é3999")).contains("11 times"));
    assert!(next(&mut rt, edit("nowhere")).contains("isn't in it"));
    next(&mut rt, edit("é39999\n"));
    assert!(rt.state().files[&path].content.ends_with("é39998\nthe end"));

    // It was changed, so now it's kept, and the others make way when something needs the room.
    for _ in 0..30 {
        next(&mut rt, ask.clone());
    }
    let left = rt.state().files.len();
    assert!(left > 2 && left < 20 && rt.state().files.contains_key(&path), "{left}");
    let note = "x".repeat(1_200_000);
    assert!(matches!(user(&mut rt, NOW, json!({"do": "file.write", "path": "mine", "content": note})), Outcome::Done(_)));
    assert!(rt.state().files.contains_key(&path) && rt.state().files["mine"].content.len() == note.len());
    assert!(rt.state().stored_bytes() <= 2 << 20 && rt.state().files.len() < left);
    let mut disk = rt.into_device();
    disk.power_cycle();
    let mut rt = Runtime::open(disk, NOW, EXTENSIONS).ok().unwrap().0;
    rt.network(NOW, Some("10.0.0.7".into())).unwrap();
    assert_eq!(rt.state().files["mine"].content.len(), note.len());
    // Nothing is cut in silence, even if it can't all be kept.
    user(&mut rt, NOW, json!({"do": "prompt", "text": "go"}));
    let start = rt.pump(NOW).unwrap().remove(0);
    rt.effect_done(NOW, start.id, EffectResult::Ok(json!({"commands": ask}).to_string())).unwrap();
    answer(&mut rt, NOW, "y".repeat(3 << 20));
    assert!(last(&step(&mut rt, NOW, json!([]))).contains("as far as there was room"));
}

/// An app hears when its answer couldn't be kept whole, and an agent of what was left out for it.
#[test]
fn nothing_is_left_out_in_silence() {
    let mut rt = big();
    let code = "let state = {}; function event(e) { if (e.type === 'web') state = {error: e.error, cut: e.truncated, status: e.status} }
const actions = {go: {about: 'go', run() { os({do: 'web.request', url: 'https://a.test/', tag: 'x'}) }}, all: {about: 'all', run() { return 'z'.repeat(200000) }}};";
    user(&mut rt, NOW, json!({"do": "view.save", "name": "A", "code": code}));
    user(&mut rt, NOW, json!({"do": "app.run", "name": "A", "action": "go"}));
    answer(&mut rt, NOW, "y".repeat(3 << 20));
    let state = &rt.state().views["A"].vars["state"];
    assert!(state["cut"] == true && state["status"] == 200 && state["error"].as_str().unwrap().contains("larger than there is room for"), "{state}");
    user(&mut rt, NOW, json!({"do": "prompt", "text": "go"}));
    let run = json!({"do": "app.run", "name": "A", "action": "all"});
    let start = rt.pump(NOW).unwrap().remove(0);
    rt.effect_done(NOW, start.id, EffectResult::Ok(json!({"commands": [run, run, run, run, run]}).to_string())).unwrap();
    let path = rt.state().files.keys().last().unwrap().clone();
    let read = json!([{"do": "file.read", "path": path, "from": 199_990}, {"do": "view.read", "name": "A", "from": 3, "length": 4}, {"do": "history.read", "ago": 0, "view": "A", "from": 3, "length": 4}]);
    let start = rt.pump(NOW).unwrap().remove(0);
    let seen = start.request;
    rt.effect_done(NOW, start.id, EffectResult::Ok(json!({"commands": read}).to_string())).unwrap();
    let seen: Vec<&str> = seen["results"].as_array().unwrap().iter().map(|r| r["result"].as_str().unwrap()).collect();
    assert_eq!(seen.len(), 5);
    assert!(seen[0].len() < 500 && seen[0].contains("made way"), "{}", seen[0]);
    assert!(seen[4].starts_with(&format!("A answered to all with 200000 characters. They are in {path}, which starts with:\nzzz")), "{}", &seen[4][..200]);
    let seen = step(&mut rt, NOW, json!([]))["results"].clone();
    let last = |n: usize| seen.as_array().unwrap().iter().rev().nth(n).unwrap()["result"].as_str().unwrap().to_string();
    assert!(last(2).ends_with("199990 to 200000 of 200000:\nzzzzzzzzzz"), "{}", last(2));
    assert!(last(1).starts_with("A is characters 3 to 7 of ") && last(1).ends_with(":\node\""), "{}", last(1));
    assert!(last(0).contains(" was characters 3 to 7 of ") && last(0).ends_with(":\node\""), "{}", last(0));

    // Every command runs, however many there are, and it's said how many results are not shown.
    user(&mut rt, NOW, json!({"do": "prompt", "text": "go"}));
    let many: Vec<Value> = (0..4000).map(|n| json!({"do": "file.write", "path": "a file with quite a long name, to have more to say", "content": n.to_string()})).chain([json!({"do": "file.read", "path": "nothing at all"})]).collect();
    let start = rt.pump(NOW).unwrap().remove(0);
    rt.effect_done(NOW, start.id, EffectResult::Ok(json!({"commands": many}).to_string())).unwrap();
    assert_eq!(&*rt.state().files["a file with quite a long name, to have more to say"].content, "3999");
    let results = step(&mut rt, NOW, json!([]))["results"].clone();
    let results = results.as_array().unwrap();
    let gone = 4001 + 1 - results.len();
    assert!(gone > 100 && results[0]["result"] == format!("{gone} earlier results made way for later ones"), "{}", results[0]);
    assert!(results.iter().map(|r| r["result"].as_str().unwrap().len()).sum::<usize>() < 140_000);

    // A reply that would take more memory than there is isn't read.
    user(&mut rt, NOW, json!({"do": "prompt", "text": "go"}));
    let start = rt.pump(NOW).unwrap().remove(0);
    rt.effect_done(NOW, start.id, EffectResult::Ok(format!("{{\"commands\": [{}0]}}", "0,".repeat(3 << 20)))).unwrap();
    assert!(step(&mut rt, NOW, json!([]))["results"].to_string().contains("too much in it at once"));

    // Long code and long requests that were interrupted are shown in part too.
    let code = format!("// {}\nfunction view() {{ return [] }}", "c".repeat(100_000));
    user(&mut rt, NOW, json!({"do": "view.save", "name": "Long", "code": code}));
    user(&mut rt, NOW, json!({"do": "view.open", "name": "Long"}));
    user(&mut rt, NOW, json!({"do": "web.request", "method": "POST", "url": "https://a.test/", "body": "b".repeat(100_000)}));
    let post = rt.pump(NOW).unwrap().remove(0);
    rt.effect_done(NOW, post.id, EffectResult::Unknown).unwrap();
    user(&mut rt, NOW, json!({"do": "prompt", "text": "go"}));
    let seen = step(&mut rt, NOW, json!([]));
    assert!(seen["open_app"]["code_cut"].as_str().unwrap().contains(&format!("{} bytes", code.len())) && seen["unsettled"][0]["id"] == post.id);
    assert!(seen["open_app"].to_string().len() + seen["unsettled"].to_string().len() < 40_000);
}

/// All that is kept goes into every snapshot, so whatever makes it grow is refused once it wouldn't fit.
#[test]
fn nothing_grows_past_the_storage() {
    let mut rt = big();
    let full = |out: Outcome| matches!(&out, Outcome::Rejected(why) if why.contains("storage is full"));
    let write = |path: &str, size: usize| json!({"do": "file.write", "path": path, "content": "x".repeat(size)});
    // A quarter of one of the two areas.
    let budget = fos_log::Log::open(big().into_device()).ok().unwrap().log.capacity_bytes() as usize / 4;
    let room = |rt: &Runtime<SimDisk>| budget - rt.state().stored_bytes();
    let app = "let a = 'small'; const actions = {grow: {about: 'g', run() { a = 'x'.repeat(50000) }}};";
    assert!(matches!(user(&mut rt, NOW, json!({"do": "view.save", "name": "A", "code": app})), Outcome::Done(_)));
    let starts_large = "let a = 'x'.repeat(5000); function view() { return [] }";
    user(&mut rt, NOW, json!({"do": "view.save", "name": "C", "code": starts_large}));
    user(&mut rt, NOW, json!({"do": "app.set", "name": "C", "values": {"a": ""}}));
    user(&mut rt, NOW, json!({"do": "file.write", "path": "small", "content": "one"}));
    let map = |name: &str| json!({"type": "map", "name": name, "center": [48, 2]});
    user(&mut rt, NOW, json!({"do": "view.save", "name": "M", "tree": {"type": "column", "children": [map("a"), map("b")]}}));
    let go = |map: &str, lat: i32| json!({"do": "map.move", "name": "M", "map": map, "center": [lat, 2]});
    user(&mut rt, NOW, go("a", 50));
    // A name and what is kept about a file count too.
    let before = room(&rt);
    user(&mut rt, NOW, write("empty", 0));
    let around = before - room(&rt) - "empty".len();
    let most = room(&rt) - "large".len() - around - 1000;
    assert!(full(user(&mut rt, NOW, write("large", most + 1001))));
    assert!(matches!(user(&mut rt, NOW, write("large", most)), Outcome::Done(_)));
    let long = "y".repeat(2000);
    for more in [
        write("small", 2000),
        json!({"do": "file.edit", "path": "small", "old": "one", "new": long}),
        json!({"do": "web.request", "method": "POST", "url": "https://a.test/", "body": long.repeat(4)}),
        json!({"do": "app.set", "name": "A", "values": {"a": long}}),
        json!({"do": "view.save", "name": "B", "code": format!("// {long}")}),
        // Its code is short, and what it starts with is not.
        json!({"do": "view.save", "name": "B", "code": starts_large}),
        json!({"do": "app.restart", "name": "C", "fresh": true}),
        json!({"do": "view.save", "name": "B", "tree": {"type": "text", "text": long}}),
    ] {
        assert!(full(user(&mut rt, NOW, more.clone())), "{}", more.to_string().chars().take(80).collect::<String>());
    }
    // What is on its way counts, until it has gone, apart from what is always possible.
    let post = json!({"do": "web.request", "method": "POST", "url": "https://a.test/", "body": "y".repeat(4700)});
    assert!(matches!(user(&mut rt, NOW, post.clone()), Outcome::Done(_)));
    assert!(full(user(&mut rt, NOW, post)));
    answer(&mut rt, NOW, String::new());
    // Something short that is only read is still read whole.
    let rest = room(&rt) - "rest".len() - around;
    user(&mut rt, NOW, write("rest", rest));
    assert_eq!(room(&rt), 0);
    user(&mut rt, NOW, json!({"do": "prompt", "text": "go"}));
    let start = rt.pump(NOW).unwrap().remove(0);
    rt.effect_done(NOW, start.id, EffectResult::Ok(json!({"commands": [{"do": "web.request", "url": "https://a.test/"}]}).to_string())).unwrap();
    answer(&mut rt, NOW, "s".repeat(20_000));
    let seen = step(&mut rt, NOW, json!([]))["results"].to_string();
    assert!(seen.contains(&"s".repeat(20_000)) && !seen.contains("only the start"));
    assert!(full(user(&mut rt, NOW, json!({"do": "file.move", "path": "small", "to": "a longer name"}))));
    // A map that was moved before takes no more than it does already.
    assert!(matches!(user(&mut rt, NOW, go("a", 51)), Outcome::Done(_)) && full(user(&mut rt, NOW, go("b", 51))));
    // An app that wants more stops.
    let out = user(&mut rt, NOW, json!({"do": "app.run", "name": "A", "action": "grow"}));
    assert!(full(out));
    let rt = Runtime::open(rt.into_device(), NOW, EXTENSIONS).ok().unwrap().0;
    assert_eq!(room(&rt), 0);
}

/// However greedy someone is, all that was accepted fits in a snapshot, or nothing could be saved after it.
#[test]
fn whatever_is_accepted_can_be_saved() {
    let zeros = |n: usize| "\u{1}".repeat(n);
    let app = "const many = n => String.fromCharCode(1).repeat(n); let kept = '';
const actions = {
  code: {about: 'c', run() { os({do: 'view.save', name: 'x', code: 'function view() { return [] } //' + many(1900000)}) }},
  keep: {about: 'k', run() { kept += many(100000) }},
  fail: {about: 'f', run() { throw new Error(many(3000000)) }},
  post: {about: 'p', run() { os({do: 'web.request', method: 'POST', url: 'https://a.test/', body: many(300000)}) }},
};";
    let run = |action: &str| json!({"do": "app.run", "name": "Greedy", "action": action});
    let headers: fos_json::Map = (0..50).map(|n| (format!("x-{n}"), "\"".repeat(7000).into())).collect();
    let mut rt = big();
    let area = fos_log::Log::open(big().into_device()).ok().unwrap().log.capacity_bytes() as usize;
    for (n, greedy) in [
        run("code"), run("keep"), run("fail"), run("post"),
        json!({"do": "view.save", "name": "#", "code": format!("function view() {{ return [] }} //{}", zeros(100_000))}),
        json!({"do": "web.request", "method": "POST", "url": "https://a.test/", "headers": headers}),
        json!({"do": "web.request", "method": "POST", "url": "https://a.test/#", "body": zeros(50_000)}),
        json!({"do": "message.send", "to": "sam", "body": "\n".repeat(8000) + "."}),
        json!({"do": "file.erase", "path": format!("#{}", "\"".repeat(100))}),
        json!({"do": "file.write", "path": "#", "content": "\n".repeat(200_000)}),
    ].into_iter().enumerate() {
        user(&mut rt, NOW, json!({"do": "view.save", "name": "Greedy", "code": app}));
        let times = if n == 8 { 20_000 } else { 100 };
        for i in 0..times {
            let one = greedy.to_string().replace('#', &format!("n{i}"));
            user(&mut rt, NOW, fos_json::from_str(&one).unwrap());
        }
        let size = fos_json::to_vec(rt.state()).len();
        assert!(size < area * 3 / 4, "{size} of {area} after {}", greedy.to_string().chars().take(80).collect::<String>());
        // On to the next with what it left, and with all of it again after a power cut.
        let mut disk = rt.into_device();
        disk.power_cycle();
        rt = Runtime::open(disk, NOW, EXTENSIONS).ok().unwrap().0;
        if n % 3 == 2 {
            rt = big();
        }
    }
    // Very many small apps, which all stopped for a reason that is long.
    let mut rt = big();
    let code = "let bad = false; function view() { return [] } function key() { if (bad) throw new Error(String.fromCharCode(1, 34).repeat(3000)) }";
    for n in 0..3000 {
        let name = format!("{n}{}", "\"".repeat(100));
        user(&mut rt, NOW, json!({"do": "view.save", "name": name, "code": code}));
        // It works when it's tried out.
        user(&mut rt, NOW, json!({"do": "app.set", "name": name, "values": {"bad": true}}));
        user(&mut rt, NOW, json!({"do": "app.key", "name": name, "key": "a"}));
    }
    let stopped = rt.state().views.values().filter(|v| v.error.is_some()).count();
    let size = fos_json::to_vec(rt.state()).len();
    assert!((1000..2500).contains(&stopped) && size < area * 3 / 4, "{stopped} take {size}");
    // What a request hears is counted too, whatever is in it.
    for _ in 0..8 {
        user(&mut rt, NOW, json!({"do": "prompt", "text": "go"}));
    }
    let bad: Vec<Value> = (0..200).map(|_| json!({"do": zeros(20_000)})).collect();
    for start in rt.pump(NOW).unwrap() {
        rt.effect_done(NOW, start.id, EffectResult::Ok(json!({"commands": bad}).to_string())).unwrap();
    }
    let size = fos_json::to_vec(rt.state()).len();
    assert!(rt.state().turns.len() == 8 && size < area * 3 / 4, "{size}");
    // Who has too much can always make it less.
    let mut rt = big();
    user(&mut rt, NOW, json!({"do": "file.write", "path": "a", "content": "x".repeat(1_000_000)}));
    assert!(matches!(user(&mut rt, NOW, json!({"do": "file.edit", "path": "a", "old": "x".repeat(1_000_000), "new": "y"})), Outcome::Done(_)));
}

/// Very many tiny things are too much at some point too, and before that all of them are saved.
#[test]
fn many_tiny_things_fit_in_a_snapshot() {
    let mut rt = big();
    let fill = |rt: &mut Runtime<SimDisk>, command: &dyn Fn(usize) -> Value| {
        for round in 0..20 {
            user(rt, NOW, json!({"do": "prompt", "text": "go"}));
            let start = rt.pump(NOW).unwrap().into_iter().find(|s| matches!(s.kind, EffectKind::Model { .. })).unwrap();
            let commands: Vec<Value> = (0..2000).map(|n| command(round * 2000 + n)).collect();
            rt.effect_done(NOW, start.id, EffectResult::Ok(json!({"commands": commands, "done": true}).to_string())).unwrap();
            // It hears that some didn't fit.
            if let Some(turn) = rt.state().turns.keys().next().copied() {
                user(rt, NOW, json!({"do": "turn.cancel", "turn": turn}));
                return;
            }
        }
        panic!("there is no end to it");
    };
    fill(&mut rt, &|n| json!({"do": "view.save", "name": format!("v{n}"), "tree": {"type": "divider"}}));
    assert!(rt.state().views.len() > 1000);
    for n in 0..1500 {
        user(&mut rt, NOW, json!({"do": "view.delete", "name": format!("v{n}")}));
    }
    fill(&mut rt, &|n| json!({"do": "file.write", "path": format!("f{n}"), "content": ""}));
    let there = (rt.state().files.len(), rt.state().views.len());
    assert!(there.0 > 5000, "{there:?}");
    for n in 0..400 {
        rt.pump(NOW + n).unwrap();
    }
    let opened = fos_log::Log::open(rt.into_device()).ok().unwrap();
    let area = opened.log.capacity_bytes() as usize;
    assert!(opened.snapshot.len() < area / 2, "{} of {area}", opened.snapshot.len());
    let rt = Runtime::open(opened.log.into_device(), NOW, EXTENSIONS).ok().unwrap().0;
    assert_eq!((rt.state().files.len(), rt.state().views.len()), there);
}

/// A request goes on for as long as it takes, and only stops when it has cost what it may.
#[test]
fn a_request_stops_at_its_budget() {
    // How many steps it takes, if someone changes the budget after the second.
    let steps = |last: &str, then: Option<f64>| {
        let mut rt = runtime();
        user(&mut rt, NOW, json!({"do": "prompt", "text": "go"}));
        let mut n = 0;
        while !rt.state().turns.is_empty() {
            let start = rt.pump(NOW).unwrap().into_iter().find(|s| matches!(s.kind, EffectKind::Model { .. }));
            let Some(start) = start else { continue };
            assert_eq!(start.request["budget"]["of"], if n < 2 { "$1.00".to_string() } else { format!("${:.2}", then.unwrap_or(1.0)) });
            rt.effect_done(NOW, start.id, EffectResult::Ok(json!({"commands": [{"do": "file.read", "path": "a"}]}).to_string() + last)).unwrap();
            n += 1;
            if let (2, Some(dollars)) = (n, then) {
                user(&mut rt, NOW, json!({"do": "budget.set", "dollars": dollars}));
            }
            assert!(n < 3000, "it never stops");
        }
        let said = &rt.state().chat.back().unwrap().text;
        assert!(said.contains("used its budget"), "{said}");
        n
    };
    assert_eq!(steps("\ncost 0.3", None), 4);
    assert_eq!(steps("\ncost 0.3", Some(2.0)), 7);
    assert_eq!(steps("\ncost 0.3", Some(0.5)), 2);
    // Many more than the 50 that it once had.
    assert_eq!(steps("\ncost 0.005", None), 200);
    // What nobody knows the price of, what is free, and a model that says so itself.
    for (last, n) in [("", 100), ("\ncost NaN", 100), ("\ncost -1", 100), ("\ncost 0", 2000), ("\ncost 0\ncost 0.3", 4)] {
        assert_eq!(steps(last, None), n, "{last}");
    }
}

/// Whoever asks itself to go on doesn't get a new budget with that, however many it starts.
#[test]
fn an_agent_that_asks_itself_stops_too() {
    let mut rt = runtime();
    for stops in ["never", "last", "first"] {
        user(&mut rt, NOW, json!({"do": "prompt", "text": "go"}));
        let mut n = 0;
        while !rt.state().turns.is_empty() {
            for s in rt.pump(NOW).unwrap() {
                n += 1;
                assert!(n < 100, "it goes on forever");
                let again = json!({"do": "prompt", "text": "go on"});
                let stop = json!({"do": "turn.cancel", "turn": s.request["turn"]});
                let commands = match stops {
                    "never" => json!([again, again]),
                    "last" => json!([again, again, stop]),
                    _ => json!([stop, again, again]),
                };
                rt.effect_done(NOW, s.id, EffectResult::Ok(json!({"commands": commands, "done": true}).to_string() + "\ncost 0.1")).unwrap();
            }
        }
        // After it stopped itself, nothing else that it said is done.
        assert!(if stops == "first" { n == 1 } else { n >= 10 }, "{stops}: {n}");
    }
    // What the person asks next does.
    user(&mut rt, NOW, json!({"do": "prompt", "text": "go"}));
    assert_eq!(rt.pump(NOW).unwrap()[0].request["budget"]["spent"], "$0.00");
}

/// However much an agent starts at once, all of it happens, only not all at the same time.
#[test]
fn what_is_too_much_at_once_waits() {
    let mut rt = big();
    for n in 0..30 {
        assert!(matches!(user(&mut rt, NOW, json!({"do": "prompt", "text": format!("{n}")})), Outcome::Done(_)));
        assert_eq!(rt.state().chat.back().unwrap().text.contains("has to wait"), n >= 8);
    }
    let (mut asked, mut sent, mut now) = (vec![], 0, NOW);
    let mut waiting: Vec<u64> = vec![];
    while !rt.state().turns.is_empty() || !rt.state().effects.is_empty() {
        let mut models = 0;
        for s in rt.pump(now).unwrap() {
            match s.kind {
                EffectKind::Model { .. } => {
                    models += 1;
                    asked.push(s.request["prompt"].as_str().unwrap().to_string());
                    let mut commands: Vec<Value> = vec![];
                    if asked.len() == 1 {
                        commands.extend((0..300).map(|n| json!({"do": "message.send", "to": "amy", "body": format!("{n}")})));
                        commands.extend((0..300).map(|n| json!({"do": "timer.set", "secs": 9000 + n, "label": format!("Egg {n}")})));
                    }
                    rt.effect_done(now, s.id, EffectResult::Ok(json!({"commands": commands, "done": true}).to_string())).unwrap();
                }
                _ => waiting.push(s.id),
            }
        }
        assert!(models <= 8 && waiting.len() <= 64, "{models} {}", waiting.len());
        // Half of them take longer.
        for id in waiting.split_off(waiting.len() / 2) {
            rt.effect_done(now, id, EffectResult::Ok("sent".into())).unwrap();
            sent += 1;
        }
        now += 10;
        assert!(now < NOW + 10_000, "something waits forever");
    }
    assert_eq!((asked, sent, rt.state().timers.len()), ((0..30).map(|n| n.to_string()).collect(), 300, 300));
    // The agent sees some of the timers, and can find the others.
    user(&mut rt, now, json!({"do": "prompt", "text": "eggs"}));
    let seen = step(&mut rt, now, json!([{"do": "timer.find", "text": "egg 299"}, {"do": "nothing"}]));
    assert_eq!((seen["timers"].as_array().unwrap().len(), &seen["timers"][0]["label"], &seen["timers_in_total"]), (60, &json!("Egg 0"), &json!(300)));
    let found = step(&mut rt, now, json!([]))["results"][0].to_string();
    assert!(found.contains("Egg 299 in 9") && !found.contains("Egg 298"), "{found}");
}

/// What a person asks and what an agent says or sends can be as long as a book.
#[test]
fn long_words_are_kept_whole() {
    let book = |n: usize| (0..n).map(|n| format!("Line {n}\n")).collect::<String>() + "The end";
    let mut rt = big();
    user(&mut rt, NOW, json!({"do": "prompt", "text": book(9000)}));
    let commands = json!([{"do": "message.send", "to": "amy", "body": book(8000)}, {"do": "nothing"}]);
    let start = rt.pump(NOW).unwrap().remove(0);
    let prompt = start.request["prompt"].as_str().unwrap();
    let path = rt.state().files.keys().next().unwrap().clone();
    assert!(prompt.starts_with("Line 0\nLine 1\n") && prompt.contains(&path) && prompt.len() < 8192, "{prompt}");
    assert_eq!(&*rt.state().files[&path].content, book(9000));
    rt.effect_done(NOW, start.id, EffectResult::Ok(json!({"say": book(7000), "commands": commands}).to_string())).unwrap();
    let said = rt.state().chat.iter().find(|c| c.from == fos_harness::Chat::Agent).unwrap().text.clone();
    let all = rt.state().files.iter().find(|(p, _)| said.contains(*p)).expect("it says where the rest is").1;
    assert_eq!(&*all.content, book(7000));
    let sent = rt.pump(NOW).unwrap().into_iter().find_map(|s| match s.kind { EffectKind::Send { body, .. } => Some(body), _ => None });
    assert_eq!(sent, Some(book(8000)));
    // When something else needs the room, only what the agent said goes. And its start stays, also when there's no room at all.
    let mut n = 0;
    while matches!(user(&mut rt, NOW, json!({"do": "file.write", "path": format!("f{n}"), "content": "x".repeat(60_000)})), Outcome::Done(_)) {
        n += 1;
    }
    let long: Vec<&String> = rt.state().files.keys().filter(|p| p.contains('/')).collect();
    assert_eq!(long, [&path]);
    user(&mut rt, NOW, json!({"do": "prompt", "text": "go"}));
    let start = rt.pump(NOW).unwrap().into_iter().find(|s| s.request["prompt"] == "go").unwrap();
    rt.effect_done(NOW, start.id, EffectResult::Ok(json!({"say": book(9000)}).to_string())).unwrap();
    let said = &rt.state().chat.back().unwrap().text;
    assert!(said.starts_with("Line 0\n") && said.contains("as far as there was room"), "{said}");
}

/// What waits, and timers, count for what they take, so that they can always be saved.
#[test]
fn what_waits_fits_in_a_snapshot() {
    // What everyone hears when a timer goes off isn't as long as its label.
    let mut rt = big();
    for n in 0..60 {
        assert!(matches!(user(&mut rt, NOW + n * 2000, json!({"do": "timer.set", "secs": 1, "label": "x".repeat(1_900_000)})), Outcome::Done(_)));
        rt.pump(NOW + n * 2000 + 1500).unwrap();
    }
    assert!(rt.state().timers.is_empty() && fos_json::to_vec(rt.state()).len() < 1 << 20);
    for command in [
        json!({"do": "prompt", "text": "\"".repeat(8000)}),
        json!({"do": "prompt", "text": format!("go{}", "\u{1}".repeat(8000))}),
        json!({"do": "timer.set", "secs": 9000, "label": "t"}),
        json!({"do": "timer.set", "secs": 9000, "label": "\n".repeat(5000)}),
        json!({"do": "message.send", "to": "amy", "body": "\"".repeat(1900)}),
    ] {
        let mut rt = big();
        rt.network(NOW, None).unwrap();
        let before = fos_json::to_vec(rt.state()).len();
        let mut n = 0;
        while matches!(user(&mut rt, NOW, command.clone()), Outcome::Done(_)) {
            n += 1;
            assert!(n < 50_000, "there is no end to it");
        }
        let size = fos_json::to_vec(rt.state()).len() - before;
        let area = 8 << 20;
        assert!(n > 100 && size < area / 2, "{n} take {size}: {}", &command.to_string()[..40]);
        let disk = rt.into_device();
        let rt = Runtime::open(disk, NOW, EXTENSIONS).ok().unwrap().0;
        assert_eq!(rt.state().turns.len() + rt.state().timers.len() + rt.state().effects.len(), n);
    }
}

/// An app that always asks for more, of a site that takes its time, doesn't keep a request going forever.
#[test]
fn a_request_doesnt_wait_forever() {
    let mut rt = big();
    let code = "let state = {n: 0}; function event(e) { if (e.type === 'web') ask() }
function ask() { state.n++; os({do: 'web.request', url: 'https://a.test/' + state.n, tag: 'x'}) }
const actions = {go: {about: 'go', run() { ask() }}};";
    user(&mut rt, NOW, json!({"do": "view.save", "name": "E", "code": code}));
    user(&mut rt, NOW, json!({"do": "prompt", "text": "go"}));
    step(&mut rt, NOW, json!([{"do": "app.run", "name": "E", "action": "go"}]));
    let n = |rt: &Runtime<SimDisk>| rt.state().views["E"].vars["state"]["n"].as_u64().unwrap();
    let mut now = NOW;
    let seen = loop {
        now += 20_000;
        assert!(n(&rt) < 200, "it still waits");
        let starts = rt.pump(now).unwrap();
        if let Some(s) = starts.iter().find(|s| matches!(s.kind, EffectKind::Model { .. })) {
            rt.effect_done(now, s.id, EffectResult::Ok("{\"say\": \"Going\", \"commands\": []}".into())).unwrap();
            break s.request["results"].to_string();
        }
        for s in starts {
            rt.effect_done(now, s.id, EffectResult::Answer { status: 200, body: "more".into(), truncated: false }).unwrap();
        }
    };
    assert!(seen.contains("goes on without you") && rt.state().turns.is_empty(), "{seen}");
    // The app goes on.
    let before = n(&rt);
    assert!(before > 40);
    for _ in 0..50 {
        now += 20_000;
        for s in rt.pump(now).unwrap() {
            rt.effect_done(now, s.id, EffectResult::Answer { status: 200, body: "more".into(), truncated: false }).unwrap();
        }
    }
    assert!(n(&rt) > before + 40 && rt.state().views["E"].error.is_none());
}

/// What is too much for the log at once is still saved, even if history has to miss it.
#[test]
fn a_flood_from_an_app_is_saved() {
    let mut rt = big();
    let code = "function view() { return {type: 'button', label: 'Go', action: () => { for (const c of ['a', 'b', 'c', 'd', 'e', 'f', 'z']) os({do: 'file.write', path: 'f', content: c.repeat(1500000)}) }} }";
    let saved = user(&mut rt, NOW, json!({"do": "view.save", "name": "Flood", "code": code}));
    assert!(matches!(saved, Outcome::Done(_)), "{saved:?}");
    for _ in 0..3 {
        let out = user(&mut rt, NOW, json!({"do": "app.press", "name": "Flood", "button": "Go"}));
        assert!(matches!(out, Outcome::Done(_)), "{out:?}");
        let mut disk = rt.into_device();
        disk.power_cycle();
        rt = Runtime::open(disk, NOW, EXTENSIONS).ok().unwrap().0;
        assert_eq!(*rt.state().files["f"].content, *"z".repeat(1_500_000));
        for n in 0..200 {
            rt.pump(NOW + n).unwrap();
        }
    }
}

/// Nor does it wait for an app that asks again and again for what is on its way already: the same
/// two things whenever either arrives, or what its own tick just asked for.
#[test]
fn a_request_doesnt_wait_forever_for_what_it_shares() {
    let two = "let state = {n: 0}; function event(e) { if (e.type === 'web') ask() }
function ask() { state.n++; for (const u of ['a', 'b']) os({do: 'web.request', url: 'https://a.test/' + u, tag: u}) }
const actions = {go: {about: 'go', run() { ask() }}};";
    let ticks = "let state = {n: 0}; let every = 20000; function event(e) { if (e.type === 'web') ask() }
function ask() { os({do: 'web.request', url: 'https://a.test/' + state.n, tag: 'x'}) }
function tick() { state.n++; ask() }
const actions = {go: {about: 'go', run() { ask() }}};";
    for code in [two, ticks] {
        let mut rt = big();
        user(&mut rt, NOW, json!({"do": "view.save", "name": "E", "code": code}));
        user(&mut rt, NOW, json!({"do": "view.open", "name": "E"}));
        user(&mut rt, NOW, json!({"do": "prompt", "text": "go"}));
        step(&mut rt, NOW, json!([{"do": "app.run", "name": "E", "action": "go"}]));
        // Each answer takes as long as a tick, so that nothing else holds the app back.
        let mut late = vec![];
        let goes_on = (1..200).any(|round| {
            let now = NOW + round * 20_000;
            let starts = rt.pump(now).unwrap();
            let model = starts.iter().any(|s| matches!(s.kind, EffectKind::Model { .. }));
            let web = starts.into_iter().filter(|s| matches!(s.kind, EffectKind::Web(_))).map(|s| s.id).collect();
            for id in std::mem::replace(&mut late, web) {
                rt.effect_done(now, id, EffectResult::Answer { status: 200, body: "more".into(), truncated: false }).unwrap();
            }
            model
        });
        assert!(goes_on, "the agent never hears anything: {code}");
    }
}

/// A build with a newer version of an app says so until it's installed, also to the agent, and
/// changes nothing by itself. What someone changed or made themselves isn't an old version.
#[test]
fn a_newer_version_is_offered() {
    const OLD: Extension = Extension::new("// Lamp: the light\nlet state = {on: false};\nconst actions = {press: {about: 'press', run() { state.on = true }}};\nfunction view() { return {type: 'text', text: 'old'} }\n");
    const NEW: Extension = Extension::new("// Lamp: the light\nlet state = {on: false};\nfunction view() { return {type: 'text', text: 'new'} }\n");
    let now = NOW;
    let done = |rt: &mut Runtime<SimDisk>, c: Value| assert!(matches!(user(rt, now, c.clone()), Outcome::Done(_)), "{c}");
    let boot = |rt: Runtime<SimDisk>, list: &'static [Extension]| Runtime::open(rt.into_device(), now, list).ok().unwrap().0;
    let newer = |rt: &Runtime<SimDisk>| rt.state().views["Lamp"].newer;
    let mut rt = Runtime::open(Runtime::format(SimDisk::new(1024, 1), 1).unwrap(), now, &[OLD]).ok().unwrap().0;
    // People don't type the capitals.
    done(&mut rt, json!({"do": "app.install", "name": "lamp"}));
    done(&mut rt, json!({"do": "app.run", "name": "Lamp", "action": "press"}));
    let rt = boot(rt, &[OLD]);
    assert!(!newer(&rt));

    let mut rt = boot(rt, &[NEW]);
    assert!(newer(&rt) && rt.state().views["Lamp"].code == OLD.code, "it's offered, and not put there");
    let told = model_request(rt.state(), &[NEW], 0, None, Value::Null)["can_install"].to_string();
    assert!(told.contains("newer version"), "{told}");
    // Once is enough, and a change to the old one doesn't make it new.
    done(&mut rt, json!({"do": "view.save", "name": "Lamp", "code": format!("{}// mine", OLD.code)}));
    let before = rt.state().events;
    let mut rt = boot(rt, &[NEW]);
    assert!(newer(&rt) && rt.state().events == before + 1);
    done(&mut rt, json!({"do": "app.install", "name": "Lamp"}));
    assert!(!newer(&rt) && rt.state().views["Lamp"].code == NEW.code);
    assert_eq!(rt.state().views["Lamp"].vars["state"]["on"], true, "what it holds stays");
    // Its person's own version of the newest isn't old.
    done(&mut rt, json!({"do": "view.save", "name": "Lamp", "code": format!("{}// mine", NEW.code)}));
    let rt = boot(rt, &[NEW]);
    assert!(!newer(&rt));
    // A build without it can't give it.
    let rt = boot(rt, &[OLD]);
    assert!(newer(&rt));
    let rt = boot(rt, &[]);
    assert!(!newer(&rt));

    // Something of their own with the same name.
    let mut rt = runtime();
    done(&mut rt, json!({"do": "view.save", "name": "Lamp", "code": "let state = 1; function view() { return [] }"}));
    let mut rt = boot(rt, &[NEW]);
    assert!(!newer(&rt));
    // One from before versions were kept has only its first line.
    done(&mut rt, json!({"do": "view.save", "name": "Lamp", "code": OLD.code}));
    assert!(!newer(&rt));
    assert!(newer(&boot(rt, &[NEW])));

    // The same, but it was as new as the build when that began to count, and its person changed it later.
    let mut rt = runtime();
    done(&mut rt, json!({"do": "view.save", "name": "Lamp", "code": NEW.code}));
    let mut rt = boot(rt, &[NEW]);
    done(&mut rt, json!({"do": "view.save", "name": "Lamp", "code": format!("{}// mine", NEW.code)}));
    assert!(!newer(&boot(rt, &[NEW])));
}
