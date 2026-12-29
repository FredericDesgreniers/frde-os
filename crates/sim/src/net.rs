//! Our network stack, a bad cable, and the internet in `far` at the other end of it.
use crate::{far::{self, Far}, Rng};
use fos_net::Net;
use std::collections::BTreeMap;

pub const MAC: fos_net::Mac = [2, 0, 0, 0, 0, 1];
const START: u64 = 1_800_000_000_000;
/// How often things go wrong, in percent of packets.
#[derive(Clone, Copy, Debug, Default)]
pub struct Trouble {
    pub lost: u64,
    pub repeated: u64,
    pub damaged: u64,
    /// Longest extra delay in milliseconds. Unequal delays reorder packets.
    pub delay: u64,
}

struct Wire {
    now: u64,
    /// Frames on their way, by arrival time and then by order sent.
    frames: BTreeMap<(u64, u64), Vec<u8>>,
    count: u64,
}
impl Wire {
    fn send(&mut self, rng: &mut Rng, t: &Trouble, frame: Vec<u8>) {
        if rng.below(100) < t.lost {
            return;
        }
        for _ in 0..1 + (rng.below(100) < t.repeated) as u32 {
            let mut f = frame.clone();
            if rng.below(100) < t.damaged {
                let i = rng.below(f.len() as u64) as usize;
                f[i] ^= 1 << rng.below(8);
            }
            self.count += 1;
            self.frames.insert((self.now + 1 + rng.below(t.delay + 1), self.count), f);
        }
    }
    fn arrive(&mut self) -> Option<Vec<u8>> {
        let first = self.frames.first_entry()?;
        (first.key().0 <= self.now).then(|| first.remove())
    }
}

pub struct Internet {
    rng: Rng,
    pub trouble: Trouble,
    /// The cable is plugged in.
    pub plugged: bool,
    /// DHCP servers can be told to stop answering.
    pub leases: bool,
    pub lease_secs: u32,
    now: u64,
    to_us: Wire,
    to_them: Wire,
    far: Far,
    /// Bodies posted, and how many times each arrived.
    pub posted: BTreeMap<String, u32>,
    pub net: Net,
    /// Every frame sent to us, when recording.
    pub record: Option<Vec<Vec<u8>>>,
}

impl Internet {
    pub fn new(seed: u64, trouble: Trouble) -> Self {
        let wire = || Wire { now: 0, frames: BTreeMap::new(), count: 0 };
        let mut random = Rng::new(seed ^ 0x9e7);
        Internet {
            rng: Rng::new(seed),
            trouble,
            plugged: true,
            leases: true,
            lease_secs: 3600,
            now: 0,
            to_us: wire(),
            to_them: wire(),
            far: Far::new(seed),
            posted: BTreeMap::new(),
            net: Net::new(MAC, Box::new(move || random.next()), &[far::authority()]),
            record: None,
        }
    }

    pub fn now(&self) -> u64 {
        self.now
    }

    pub fn start(&mut self, id: u64, r: fos_net::Request) {
        self.net.start(self.now, id, r);
    }

    /// Put a frame straight into our stack.
    pub fn inject(&mut self, frame: &[u8]) {
        self.net.receive(self.now, frame);
    }

    /// Let `ms` milliseconds pass.
    pub fn step(&mut self, ms: u64) {
        self.now += ms;
        self.to_us.now = self.now;
        self.to_them.now = self.now;
        self.net.link(self.now, self.plugged);
        if !self.plugged {
            self.to_us.frames.clear();
            self.to_them.frames.clear();
        }
        while let Some(f) = self.to_us.arrive() {
            self.net.receive(self.now, &f);
        }
        self.net.poll(self.now, START + self.now);
        while let Some(f) = self.net.transmit() {
            assert!(f.len() <= 1514, "frame too large");
            if nobody_home(&f) {
                continue;
            }
            self.to_them.send(&mut self.rng, &self.trouble, f);
        }
        let arrived = std::iter::from_fn(|| self.to_them.arrive()).collect();
        let (frames, posted) = self.far.step(self.now, self.leases.then_some(self.lease_secs), arrived);
        for body in posted {
            *self.posted.entry(body).or_default() += 1;
        }
        for f in frames {
            if let Some(r) = &mut self.record {
                r.push(f.clone());
            }
            self.to_us.send(&mut self.rng, &self.trouble, f);
        }
    }

    /// Run until every request has finished, or panic after `limit` milliseconds.
    pub fn finish(&mut self, count: usize, limit: u64) -> BTreeMap<u64, Result<fos_net::Response, fos_net::Failure>> {
        let end = self.now + limit;
        let mut done = BTreeMap::new();
        while done.len() < count {
            assert!(self.now < end, "still waiting for {} requests", count - done.len());
            self.step(4);
            done.extend(self.net.finished());
        }
        done
    }

    pub fn online(&mut self) {
        let end = self.now + 120_000;
        while self.net.address().is_none() {
            assert!(self.now < end, "never got an address");
            self.step(4);
        }
    }

}

/// Two addresses on the local network that nothing answers for.
fn nobody_home(f: &[u8]) -> bool {
    let to = if f[12..14] == [8, 6] { &f[38..42] } else { &f[30..34] };
    to == [10, 0, 0, 9] || to == [10, 0, 0, 200]
}

/// Text whose every position is recognisable, so misplaced data shows.
pub fn pattern(n: usize) -> String {
    (0..n / 8 + 1).map(|i| format!("{i:07} ")).collect::<String>()[..n].to_string()
}

/// What proves who asks, for the one account there is.
pub const TOKEN: &str = "ya29.Very-Secret";

/// Make a damaged frame's checksums right again, so it gets past the front door.
pub fn fix_checksums(f: &mut [u8]) {
    let sum = |parts: &[&[u8]], extra: u32| {
        let mut acc = extra;
        for p in parts {
            for c in p.chunks(2) {
                acc += (c[0] as u32) << 8 | *c.get(1).unwrap_or(&0) as u32;
            }
        }
        while acc > 0xffff {
            acc = (acc & 0xffff) + (acc >> 16);
        }
        (!(acc as u16)).to_be_bytes()
    };
    if f.len() < 34 || f[12..14] != [8, 0] {
        return;
    }
    let header = ((f[14] & 15) as usize * 4).max(20);
    let total = (u16::from_be_bytes([f[16], f[17]]) as usize).min(f.len() - 14);
    if total < header + 8 {
        return;
    }
    f[24..26].fill(0);
    let c = sum(&[&f[14..14 + header]], 0);
    f[24..26].copy_from_slice(&c);
    let (proto, body) = (f[23], 14 + header..14 + total);
    let at = body.start + match proto { 6 => 16, 17 => 6, 1 => 2, _ => return };
    if at + 2 > body.end {
        return;
    }
    f[at..at + 2].fill(0);
    let c = match proto {
        1 => sum(&[&f[body]], 0),
        _ => sum(&[&f[26..34], &f[body.clone()]], proto as u32 + body.len() as u32),
    };
    f[at..at + 2].copy_from_slice(&c);
}
