//! One outgoing TCP connection: reliable, ordered delivery over a network that
//! loses, repeats, reorders and damages packets.
use crate::wire::{Segment, ACK, FIN, PSH, RST, SYN};
use alloc::{
    collections::{BTreeMap, VecDeque},
    vec::Vec,
};

/// Slightly under the usual 1460, so packets also fit through tunnels.
const MSS: u16 = 1360;
const RECEIVE: usize = 65_535;
const CONNECT_TRIES: u32 = 4;
const TRIES: u32 = 9;
const MIN_RTO: u64 = 200;
const MAX_RTO: u64 = 15_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Refused,
    Reset,
    TimedOut,
}

/// A segment to send. The stack adds ports and addresses.
pub struct Out {
    pub seq: u32,
    pub ack: u32,
    pub flags: u8,
    pub window: u16,
    pub mss: Option<u16>,
    pub body: Vec<u8>,
}

pub struct Tcp {
    connected: bool,
    pub error: Option<Error>,

    /// Bytes not yet acknowledged, starting at `una`.
    unacked: VecDeque<u8>,
    una: u32,
    /// Next to send. Goes back to `una` when a timeout means "start over".
    nxt: u32,
    /// Highest ever sent.
    max: u32,
    fin: bool,
    fin_acked: bool,
    window: u32,
    mss: u32,
    congestion: u32,
    threshold: u32,
    duplicates: u32,
    /// Resending lost data until this is acknowledged.
    recover: Option<u32>,
    resend_first: bool,

    timer: Option<u64>,
    rto: u64,
    smooth: Option<(u64, u64)>,
    /// A sent sequence number being timed. Never one that was sent twice.
    timing: Option<(u32, u64)>,
    tries: u32,

    rcv: u32,
    received: VecDeque<u8>,
    /// Arrived ahead of a gap, by sequence number.
    early: BTreeMap<u32, Vec<u8>>,
    peer_fin: Option<u32>,
    peer_done: bool,
    ack_now: bool,
    advertised: usize,
}

/// `a - b`, for sequence numbers that wrap.
fn diff(a: u32, b: u32) -> i32 {
    a.wrapping_sub(b) as i32
}

impl Tcp {
    pub fn connect(now: u64, start: u32) -> Self {
        Tcp {
            connected: false,
            error: None,
            unacked: VecDeque::new(),
            una: start,
            nxt: start,
            max: start,
            fin: false,
            fin_acked: false,
            window: 0,
            mss: 536,
            congestion: 0,
            threshold: u32::MAX,
            duplicates: 0,
            recover: None,
            resend_first: false,
            timer: Some(now),
            rto: 1000,
            smooth: None,
            timing: None,
            tries: 0,
            rcv: 0,
            received: VecDeque::new(),
            early: BTreeMap::new(),
            peer_fin: None,
            peer_done: false,
            ack_now: false,
            advertised: RECEIVE,
        }
    }

    pub fn connected(&self) -> bool {
        self.connected
    }
    pub fn send(&mut self, bytes: &[u8]) {
        if !self.fin {
            self.unacked.extend(bytes);
        }
    }
    pub fn receive(&mut self) -> Vec<u8> {
        let got = self.received.drain(..).collect();
        // Tell the sender when a nearly closed window opens up again.
        if self.advertised < RECEIVE / 2 {
            self.ack_now = true;
        }
        got
    }
    /// The other side has sent everything it will.
    pub fn ended(&self) -> bool {
        self.peer_done && self.received.is_empty()
    }
    /// Nothing more to send. What is queued still goes out.
    pub fn close(&mut self) {
        self.fin = true;
    }
    pub fn finished(&self) -> bool {
        self.error.is_some() || (self.fin_acked && self.peer_done)
    }
    pub fn reset_segment(&self) -> Out {
        Out { flags: RST | ACK, ..self.segment(self.nxt, Vec::new()) }
    }

    fn fail(&mut self, e: Error) {
        self.error.get_or_insert(e);
    }
    fn space(&self) -> usize {
        RECEIVE.saturating_sub(self.received.len())
    }
    fn flight(&self) -> u32 {
        self.nxt.wrapping_sub(self.una)
    }

    pub fn on_segment(&mut self, now: u64, s: &Segment) {
        if self.error.is_some() {
            return;
        }
        if !self.connected {
            // `una` is our SYN, which takes up one number.
            if s.flags & ACK == 0 || s.ack != self.una.wrapping_add(1) {
                return;
            }
            if s.flags & RST != 0 {
                return self.fail(Error::Refused);
            }
            if s.flags & SYN != 0 {
                self.connected = true;
                self.una = s.ack;
                self.nxt = s.ack;
                self.max = s.ack;
                self.rcv = s.seq.wrapping_add(1);
                self.window = s.window as u32;
                self.mss = s.mss.unwrap_or(536).clamp(64, MSS) as u32;
                self.congestion = self.mss * 10;
                if let (1, Some((_, at))) = (self.tries, self.timing.take()) {
                    self.measured(now - at);
                }
                self.tries = 0;
                self.timer = None;
                self.ack_now = true;
            }
            return;
        }

        let offset = diff(s.seq, self.rcv);
        if s.flags & RST != 0 {
            // Only believe a reset that knows exactly where we are.
            if offset == 0 {
                self.fail(Error::Reset);
            } else if (0..RECEIVE as i32).contains(&offset) {
                self.ack_now = true;
            }
            return;
        }
        if s.flags & SYN != 0 {
            self.ack_now = true;
            return;
        }
        if s.flags & ACK == 0 {
            return;
        }
        self.on_ack(now, s);
        if s.len() > 0 {
            self.ack_now = true;
            self.on_data(s, offset);
        }
    }

    fn on_ack(&mut self, now: u64, s: &Segment) {
        let acked = diff(s.ack, self.una);
        if acked < 0 || acked > diff(self.max, self.una) {
            // Old, or for something we never sent.
            self.ack_now |= acked > 0;
            return;
        }
        let window = s.window as u32;
        let probing = self.window == 0;
        if acked == 0 {
            if s.len() == 0 && window == self.window && self.flight() > 0 {
                self.duplicates += 1;
                if self.duplicates == 3 && self.recover.is_none() {
                    // Three repeats mean one packet was lost, not all of them.
                    self.threshold = (self.flight() / 2).max(2 * self.mss);
                    self.congestion = self.threshold;
                    self.recover = Some(self.max);
                    self.resend_first = true;
                    self.timing = None;
                }
            }
            if probing {
                // It answered, so it is alive, however long it stays full.
                self.tries = 0;
            }
        } else {
            let data = (acked as usize).min(self.unacked.len());
            self.unacked.drain(..data);
            self.fin_acked |= acked as usize > data;
            self.una = s.ack;
            if diff(self.nxt, self.una) < 0 {
                self.nxt = self.una;
            }
            self.duplicates = 0;
            self.tries = 0;
            if let Some((seq, at)) = self.timing {
                if diff(self.una, seq) >= 0 {
                    self.timing = None;
                    self.measured(now - at);
                }
            }
            match self.recover {
                Some(r) if diff(self.una, r) < 0 => self.resend_first = true,
                _ => {
                    self.recover = None;
                    let step = if self.congestion < self.threshold {
                        (acked as u32).min(self.mss)
                    } else {
                        (self.mss * self.mss / self.congestion).max(1)
                    };
                    self.congestion = self.congestion.saturating_add(step).min(1 << 20);
                }
            }
            self.timer = (self.flight() > 0 && !self.fin_acked).then_some(now + self.rto);
        }
        self.window = window;
        if probing && window > 0 {
            // Whatever probed a full window was thrown away.
            self.nxt = self.una;
            self.timer = None;
        }
    }

    fn on_data(&mut self, s: &Segment, offset: i32) {
        if s.flags & FIN != 0 {
            self.peer_fin.get_or_insert(s.seq.wrapping_add(s.body.len() as u32));
        }
        let space = self.space() as i64;
        let (start, end) = (offset as i64, offset as i64 + s.body.len() as i64);
        if start < space && end > 0 {
            let body = &s.body[(-start).max(0) as usize..(space.min(end) - start) as usize];
            if start <= 0 {
                self.take(body);
            } else {
                let stored: usize = self.early.values().map(Vec::len).sum();
                let old = self.early.get(&s.seq).map_or(0, Vec::len);
                if body.len() > old && stored - old + body.len() <= RECEIVE && self.early.len() < 256 {
                    self.early.insert(s.seq, body.to_vec());
                }
            }
        }
        // Fill in whatever the gap was hiding.
        let rcv = self.rcv;
        while let Some((seq, bytes)) = self
            .early
            .iter()
            .find(|(seq, _)| diff(**seq, self.rcv) <= 0)
            .map(|(seq, bytes)| (*seq, bytes.clone()))
        {
            self.early.remove(&seq);
            let seen = -diff(seq, self.rcv) as usize;
            if let Some(new) = bytes.get(seen..) {
                self.take(&new[..new.len().min(self.space())]);
            }
        }
        debug_assert!(diff(self.rcv, rcv) >= 0);
        if self.peer_fin == Some(self.rcv) && !self.peer_done {
            self.rcv = self.rcv.wrapping_add(1);
            self.peer_done = true;
        }
    }

    fn take(&mut self, bytes: &[u8]) {
        if !self.peer_done {
            self.received.extend(bytes);
            self.rcv = self.rcv.wrapping_add(bytes.len() as u32);
        }
    }

    fn measured(&mut self, rtt: u64) {
        let (s, v) = match self.smooth {
            None => (rtt, rtt / 2),
            Some((s, v)) => ((7 * s + rtt) / 8, (3 * v + s.abs_diff(rtt)) / 4),
        };
        self.smooth = Some((s, v));
        self.rto = (s + 4 * v).clamp(MIN_RTO, MAX_RTO);
    }

    fn segment(&self, seq: u32, body: Vec<u8>) -> Out {
        Out { seq, ack: self.rcv, flags: ACK, window: self.space() as u16, mss: None, body }
    }

    /// The next segment to put on the wire, if any. Call until it returns `None`.
    pub fn output(&mut self, now: u64) -> Option<Out> {
        if self.error.is_some() {
            return None;
        }
        let due = self.timer.is_some_and(|t| now >= t);
        if !self.connected {
            if !due {
                return None;
            }
            if self.tries >= CONNECT_TRIES {
                self.fail(Error::TimedOut);
                return None;
            }
            self.timing = Some((self.una, now));
            self.timer = Some(now + (self.rto << self.tries));
            self.tries += 1;
            return Some(Out { ack: 0, flags: SYN, mss: Some(MSS), ..self.segment(self.una, Vec::new()) });
        }

        let mut probe = false;
        if due {
            self.timer = None;
            self.tries += 1;
            if self.tries > TRIES {
                self.fail(Error::TimedOut);
                return None;
            }
            self.rto = (self.rto * 2).min(MAX_RTO);
            if self.window == 0 {
                probe = true;
            } else {
                self.threshold = (self.flight() / 2).max(2 * self.mss);
                self.congestion = self.mss;
            }
            self.nxt = self.una;
            self.recover = None;
            self.duplicates = 0;
            self.timing = None;
        }

        if core::mem::take(&mut self.resend_first) && self.flight() > 0 {
            let len = self.unacked.len().min(self.mss as usize).min(self.flight() as usize);
            return Some(self.data(self.una, len, now, false));
        }

        // Everything after the data is our FIN, which counts as one more.
        let sent = self.flight() as usize;
        let total = self.unacked.len() + (self.fin && !self.fin_acked) as usize;
        if sent < total {
            let allowed = if probe { 1 } else { self.window.min(self.congestion) as usize };
            let room = allowed.saturating_sub(sent);
            let len = (self.unacked.len() - sent.min(self.unacked.len())).min(self.mss as usize).min(room);
            let only_fin = sent == self.unacked.len();
            if len > 0 || only_fin {
                return Some(self.data(self.nxt, len, now, true));
            }
            if self.timer.is_none() {
                self.timer = Some(now + self.rto);
            }
        }
        if core::mem::take(&mut self.ack_now) {
            self.advertised = self.space();
            return Some(self.segment(self.nxt, Vec::new()));
        }
        None
    }

    fn data(&mut self, seq: u32, len: usize, now: u64, advance: bool) -> Out {
        let from = seq.wrapping_sub(self.una) as usize;
        let body: Vec<u8> = self.unacked.iter().skip(from).take(len).copied().collect();
        let fin = self.fin && from + len == self.unacked.len();
        let mut out = self.segment(seq, body);
        out.flags |= if fin { FIN } else { 0 } | if len > 0 { PSH } else { 0 };
        self.ack_now = false;
        self.advertised = self.space();
        if advance {
            self.nxt = seq.wrapping_add(len as u32 + fin as u32);
            let fresh = seq == self.max;
            if diff(self.nxt, self.max) > 0 {
                self.max = self.nxt;
            }
            if fresh && self.timing.is_none() {
                self.timing = Some((self.nxt, now));
            }
        }
        if self.timer.is_none() || !advance {
            self.timer = Some(now + self.rto);
        }
        out
    }
}
