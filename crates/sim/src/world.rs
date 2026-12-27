//! The whole machine and its surroundings: disk, clock, power, model and an
//! outbox for messages. Things fail at any point, and the rules are checked throughout.
use crate::{disk::SimDisk, model, Rng};
use fos_harness::*;
use std::collections::BTreeMap;

const BLOCKS: u64 = 1024;

struct Work {
    due: u64,
    start: Start,
}

#[derive(Default, Debug, Clone)]
pub struct Stats {
    pub crashes: u64,
    pub disk_failures: u64,
    pub delivered: u64,
    pub uncertain: u64,
    pub turns: u64,
    pub fetched: u64,
    pub outages: u64,
    pub compactions: u64,
    pub unwritten: u64,
    pub app_inputs: u64,
}

pub struct World {
    pub seed: u64,
    rng: Rng,
    now: u64,
    rt: Option<Runtime<SimDisk>>,
    /// State after the last call that returned success.
    acked: State,
    work: Vec<Work>,
    /// Messages and posts that really went out, by effect id.
    outbox: BTreeMap<u64, u64>,
    /// Extra deliveries that the user or an agent explicitly asked for.
    repeats: BTreeMap<u64, u64>,
    faults: bool,
    pub stats: Stats,
}

impl World {
    pub fn new(seed: u64) -> Self {
        let disk = Runtime::format(SimDisk::new(BLOCKS, seed), seed | 1).expect("format");
        let mut w = World {
            seed,
            rng: Rng::new(seed ^ 0x77),
            now: 1_800_000_000_000,
            rt: None,
            acked: State::default(),
            work: vec![],
            outbox: BTreeMap::new(),
            repeats: BTreeMap::new(),
            faults: true,
            stats: Stats::default(),
        };
        w.boot(disk, State::default());
        w
    }

    fn rt(&mut self) -> &mut Runtime<SimDisk> {
        self.rt.as_mut().expect("machine is on")
    }

    /// Power back on. `memory` is what the machine had in memory when it died.
    fn boot(&mut self, mut disk: SimDisk, memory: State) {
        let mut tried = vec![];
        loop {
            disk.power_cycle();
            self.now += self.rng.below(20_000);
            // Sometimes the hardware clock comes back wrong.
            let clock = if self.rng.below(10) == 0 { self.now - 9_000_000 } else { self.now };
            tried.push(clock);
            if self.faults && self.rng.below(5) == 0 {
                disk.crash_in = Some(self.rng.below(6));
            }
            match Runtime::open(disk, clock) {
                Ok((mut rt, _)) => {
                    self.now = clock;
                    let got = rt.state().clone();
                    // Any earlier boot attempt that lost power may or may not have been recorded.
                    let boots = |base: &State, recorded: u32| {
                        let mut s = base.clone();
                        for (i, &at) in tried.iter().enumerate() {
                            if recorded >> i & 1 == 1 || i + 1 == tried.len() {
                                let at = at.max(s.now);
                                s.apply(&Event { at, by: Actor::System, cause: None, screen: 0, body: Body::Booted });
                            }
                        }
                        s
                    };
                    let ok = (0..1u32 << (tried.len() - 1))
                        .any(|r| boots(&self.acked, r) == got || boots(&memory, r) == got);
                    assert!(ok, "seed {}: recovered state is neither the last acknowledged nor the in-flight one", self.seed);
                    rt.device().crash_in = None;
                    self.acknowledge(got);
                    self.rt = Some(rt);
                    return;
                }
                Err((Fatal::Open(fos_log::OpenError::Io) , Some(d))) => disk = d,
                Err((Fatal::Disk, Some(d))) => disk = d,
                Err((e, _)) => panic!("seed {}: could not recover: {e:?}", self.seed),
            }
        }
    }

    /// Pull the plug, whatever is going on.
    fn crash(&mut self) {
        self.stats.crashes += 1;
        // Messages already handed over may still go out after we die.
        for w in std::mem::take(&mut self.work) {
            if !w.start.kind.repeatable() && self.rng.below(2) == 0 {
                self.deliver(&w.start);
            }
        }
        let rt = self.rt.take().expect("machine is on");
        let memory = rt.state().clone();
        self.boot(rt.into_device(), memory);
    }

    fn acknowledge(&mut self, new: State) {
        for (id, e) in &self.acked.effects {
            // Only a decision to repeat it takes an effect out of doubt and keeps it.
            if e.state == EffectState::Unknown && new.effects.get(id).is_some_and(|n| n.state != EffectState::Unknown) {
                *self.repeats.entry(*id).or_default() += 1;
            }
        }
        self.acked = new;
    }

    /// Unwrap a harness call; a disk failure means a restart.
    fn settle<T>(&mut self, r: Result<T, Fatal>) -> Option<T> {
        match r {
            Ok(v) => {
                // Until ticks are written, a power cut may take them back.
                if self.rt().settled() {
                    let state = self.rt().state().clone();
                    self.acknowledge(state);
                } else {
                    self.stats.unwritten += 1;
                }
                Some(v)
            }
            Err(Fatal::Disk) => {
                self.stats.disk_failures += 1;
                self.crash();
                None
            }
            Err(e) => panic!("seed {}: {e:?}", self.seed),
        }
    }

    fn deliver(&mut self, s: &Start) {
        self.stats.delivered += 1;
        let sent = self.outbox.entry(s.id).or_default();
        *sent += 1;
        let allowed = 1 + self.repeats.get(&s.id).copied().unwrap_or(0);
        assert!(*sent <= allowed, "seed {}: message {} sent {sent} times", self.seed, s.id);
    }

    fn submit(&mut self, c: Command) -> Option<Outcome> {
        let now = self.now;
        let r = self.rt().submit(now, Actor::User, c);
        self.settle(r)
    }

    fn user_action(&mut self) {
        let path = format!("f{}", self.rng.below(6));
        match self.rng.below(16) {
            0..=2 => {
                self.stats.turns += 1;
                self.submit(Command::Prompt { text: "do things".into() });
            }
            3 => {
                let content = "u".repeat(self.rng.below(6000) as usize);
                self.submit(Command::FileWrite { path, content });
            }
            4 => {
                self.submit(Command::FileDelete { path });
            }
            5 => {
                let body = format!("user {}", self.rng.next());
                self.submit(Command::MessageSend { to: "amy".into(), body });
            }
            6 => {
                let method = self.rng.pick(&["GET", "POST"]).to_string();
                let save = (self.rng.below(2) == 0).then_some(path);
                self.submit(Command::Web(Web { method, url: "b.test".into(), save, ..Default::default() }));
            }
            7 => {
                let reboot = self.rng.below(4) > 0;
                if self.rng.below(5) == 0 {
                    self.submit(Command::Power { reboot });
                }
            }
            8 => self.toggle_network(),
            9 => self.settle_unknown(),
            10 => {
                let turn = self.rt().state().turns.keys().next().copied();
                if let Some(turn) = turn {
                    self.submit(Command::CancelTurn { turn });
                }
            }
            11..=14 => {
                self.stats.app_inputs += 1;
                let name = self.rng.pick(&["v", "app"]).to_string();
                let command = match self.rng.below(6) {
                    0 => Command::ViewOpen { name, screen: None },
                    1 => Command::AppKey { name, key: "a".into() },
                    2 => Command::AppPress { name, press: Press { button: Some("go".into()), ..Default::default() } },
                    3 => Command::AppPress { name, press: Press { at: Some((3, 4)), ..Default::default() } },
                    4 => {
                        let values = serde_json::json!({"state.n": self.rng.below(9)});
                        Command::AppSet { name, values: values.as_object().cloned().unwrap_or_default() }
                    }
                    _ => Command::AppRestart { name, fresh: self.rng.below(2) == 0 },
                };
                self.submit(command);
            }
            _ => {
                let action = serde_json::json!({"do": "message.send", "to": "x", "body": "agent button"});
                let now = self.now;
                let r = self.rt().submit_raw(0, now, "v", &action);
                self.settle(r);
            }
        }
    }

    fn toggle_network(&mut self) {
        let up = self.rt().state().network.is_some();
        let address = (!up || !self.faults).then(|| "10.0.0.7".to_string());
        self.stats.outages += address.is_none() as u64;
        let now = self.now;
        let r = self.rt().network(now, address);
        self.settle(r);
    }

    fn settle_unknown(&mut self) {
        let id = self.rt().state().effects.iter().find(|(_, e)| e.state == EffectState::Unknown).map(|(id, _)| *id);
        if let Some(id) = id {
            self.stats.uncertain += 1;
            let again = self.rng.below(2) == 0;
            self.submit(Command::Resolve { id, again });
        }
    }

    /// Start new work, and finish whatever is due, not always successfully.
    fn machine(&mut self) {
        // Every start of the machine begins without a network.
        if self.rt().state().network.is_none() && self.rng.below(4) == 0 {
            self.toggle_network();
        }
        let now = self.now;
        let gen = self.rt().log().generation();
        let r = self.rt().pump(now);
        let Some(starts) = self.settle(r) else { return };
        self.stats.compactions += self.rt().log().generation().saturating_sub(gen);
        let online = self.rt().state().network.is_some();
        for start in starts {
            assert!(online || !start.kind.needs_network(), "seed {}: {start:?} without a network", self.seed);
            if matches!(start.kind, EffectKind::Power { .. }) {
                return self.crash();
            }
            let slow = if self.faults && self.rng.below(12) == 0 { 200_000 } else { 0 };
            let due = now + self.rng.below(4000) + slow;
            self.work.push(Work { due, start });
        }
        let mut i = 0;
        while i < self.work.len() {
            if self.work[i].due > now {
                i += 1;
                continue;
            }
            let w = self.work.remove(i);
            let failure = if self.faults { self.rng.below(10) } else { 9 };
            let result = match (&w.start.kind, failure) {
                (_, 0) => EffectResult::Failed("offline".into()),
                (k, 1) if !k.repeatable() => {
                    if self.rng.below(2) == 0 {
                        self.deliver(&w.start);
                    }
                    EffectResult::Unknown
                }
                (_, 2) => continue, // the answer never arrives
                (EffectKind::Model { turn }, _) => EffectResult::Ok(model::chaotic(&mut self.rng, *turn)),
                (EffectKind::Web(web), _) => {
                    if web.repeatable() {
                        self.stats.fetched += 1;
                    } else {
                        self.deliver(&w.start);
                    }
                    let body = "p".repeat(self.rng.below(9000) as usize);
                    EffectResult::Answer { status: *self.rng.pick(&[200, 404]), body, truncated: false }
                }
                _ => {
                    self.deliver(&w.start);
                    EffectResult::Ok("sent".into())
                }
            };
            let twice = self.rng.below(20) == 0;
            for _ in 0..1 + twice as u32 {
                let r = self.rt().effect_done(now, w.start.id, result.clone());
                if self.settle(r).is_none() {
                    return;
                }
            }
        }
    }

    pub fn run(&mut self, steps: u64) {
        for _ in 0..steps {
            let most = *self.rng.pick(&[90, 3000]);
            self.now += self.rng.below(most);
            if self.rng.below(12) == 0 {
                // Fail during one of the next few disk operations.
                let n = self.rng.below(8);
                self.rt().device().crash_in = Some(n);
            }
            if self.rng.below(3) == 0 {
                self.user_action();
            }
            self.machine();
            if self.rng.below(40) == 0 {
                self.crash();
            }
            if self.rng.below(60) == 0 {
                // One mirror slowly rots.
                let b = self.rng.below(BLOCKS / 2);
                self.rt().device().rot(b);
            }
        }
        self.heal();
    }

    /// With faults gone, everything in progress must finish by itself.
    fn heal(&mut self) {
        self.faults = false;
        self.crash();
        for _ in 0..600 {
            self.now += 2000;
            self.machine();
            self.settle_unknown();
        }
        let s = self.rt().state();
        assert!(s.turns.is_empty(), "stuck turns: {:?}", s.turns);
        assert!(s.effects.is_empty(), "stuck effects: {:?}", s.effects);
    }
}
