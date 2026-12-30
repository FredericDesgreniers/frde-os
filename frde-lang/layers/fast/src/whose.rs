//! Whose memory an address leads to: a slot of this function, what a parameter points at, or anybody's.
//! What nobody else can know of doesn't have to be read again after something else was written.
use crate::*;

fn bit(i: usize) -> u64 {
    1 << i.min(63)
}

/// Not looked at yet.
const NEW: u32 = u32::MAX;
/// It comes from elsewhere, and leads to nothing that only this function knows.
const OUT: u32 = u32::MAX - 1;
/// It can be anything.
const ANY: u32 = u32::MAX - 2;

pub struct Whose {
    /// The slot or parameter that each value was made from. The parameters come after the slots.
    from: Vec<u32>,
    /// Whether anybody else can know of it.
    kept: Vec<bool>,
    slots: u32,
    only: u64,
    fixed: u64,
}
impl Whose {
    /// For when nobody is going to ask.
    pub fn nobody() -> Whose {
        Whose { from: vec![], kept: vec![], slots: 0, only: 0, fixed: 0 }
    }
    pub fn new(f: &Func, order: &[B]) -> Whose {
        let slots = f.slots.len() as u32;
        let mut w = Whose { from: vec![NEW; f.all.len()], kept: vec![false; f.slots.len() + f.blocks[0].params.len()], slots, only: f.only, fixed: f.fixed };
        // What is the same everywhere is known from the start.
        for (i, x) in f.all.iter().enumerate() {
            match x.op {
                Op::Slot(s, _) => w.from[i] = s,
                Op::Global(..) => w.from[i] = OUT,
                _ => {}
            }
        }
        // Another time is only needed for what a way back brings to where it was looked at already.
        let mut seen = vec![false; f.blocks.len()];
        let mut more = true;
        while more {
            more = false;
            seen.fill(false);
            for b in order {
                let x = &f.blocks[*b as usize];
                seen[*b as usize] = true;
                if *b == 0 {
                    for (i, p) in x.params.iter().enumerate() {
                        let r = if i < 63 && f.points >> i & 1 != 0 { slots + i as u32 } else { OUT };
                        let r = w.both(r, w.from[*p as usize]);
                        w.set(*p, r);
                    }
                }
                for i in &x.all {
                    let r = w.made(f, f.op(*i));
                    w.set(*i, r);
                }
                for t in x.end.targets() {
                    for (p, a) in f.blocks[t.b as usize].params.iter().zip(&t.args) {
                        let r = w.both(w.from[*p as usize], w.root(f, *a));
                        more |= w.set(*p, r) && seen[t.b as usize];
                    }
                }
            }
        }
        for b in order {
            let x = &f.blocks[*b as usize];
            for i in &x.all {
                match f.op(*i) {
                    // Only what is behind it is used, or what comes of it can still be told apart.
                    Op::Load(..) | Op::Look(_) | Op::Copy(..) | Op::Cmp(..) | Op::Spills(..) | Op::Bound(..) | Op::Check(..) | Op::Note(..) | Op::Bin(Bin::Add | Bin::Sub, ..) | Op::Select(..) => {}
                    Op::Store(_, _, v) | Op::Put(_, v) | Op::Fill(_, v, _) => w.keep(f, v),
                    Op::Move(_, _, n) | Op::Compare(_, _, n) => w.keep(f, n),
                    Op::Atomic(_, _, a, b) => [a, b].into_iter().filter(|v| *v != NONE).for_each(|v| w.keep(f, v)),
                    Op::Call(c) => {
                        let c = &f.calls[c as usize];
                        if let Callee::Ptr(p) = c.to {
                            w.keep(f, p)
                        }
                        c.args.iter().enumerate().filter(|a| c.does.keeps & bit(a.0) != 0).for_each(|a| w.keep(f, *a.1))
                    }
                    _ => f.uses(*i, &mut |v| w.keep(f, v)),
                }
            }
            if let End::Return(l) = &x.end {
                l.iter().for_each(|v| w.keep(f, *v))
            }
        }
        w
    }
    fn set(&mut self, v: V, r: u32) -> bool {
        std::mem::replace(&mut self.from[v as usize], r) != r
    }
    fn keep(&mut self, f: &Func, v: V) {
        let r = self.root(f, v);
        if let Some(k) = self.kept.get_mut(r as usize) {
            *k = true
        }
    }
    /// It's the one or the other. Of what gets mixed up it isn't known any more who else has it.
    fn both(&mut self, a: u32, b: u32) -> u32 {
        match (a, b) {
            (NEW, x) | (x, NEW) => x,
            (a, b) if a == b => a,
            (a, b) => {
                for r in [a, b] {
                    if let Some(k) = self.kept.get_mut(r as usize) {
                        *k = true
                    }
                }
                ANY
            }
        }
    }
    fn made(&mut self, f: &Func, op: Op) -> u32 {
        match op {
            Op::Bin(Bin::Add, a, b) => match (self.root(f, a), self.root(f, b)) {
                (OUT | NEW, x) | (x, OUT | NEW) => x,
                (a, b) => self.both(a, b),
            },
            Op::Bin(Bin::Sub, a, b) => match (self.root(f, a), self.root(f, b)) {
                (x, OUT | NEW) => x,
                (ANY, _) | (_, ANY) => ANY,
                // How far they are apart.
                (a, b) if a == b => OUT,
                (a, b) => self.both(a, b),
            },
            Op::Select(_, a, b) => {
                let (a, b) = (self.root(f, a), self.root(f, b));
                self.both(a, b)
            }
            _ => OUT,
        }
    }
    fn root(&self, f: &Func, v: V) -> u32 {
        match self.from.get(v as usize) {
            // For a number, `NEW` stays: it's no address, or one that is written here.
            Some(r) => *r,
            // It was made after this was found out.
            None => match f.op(v) {
                Op::Slot(s, _) => s,
                Op::Int(_) | Op::Undef => NEW,
                Op::Global(..) => OUT,
                Op::Bin(Bin::Add, a, b) => match (self.root(f, a), self.root(f, b)) {
                    (OUT | NEW, x) | (x, OUT | NEW) => x,
                    _ => ANY,
                },
                _ => ANY,
            },
        }
    }
    fn param(&self, r: u32) -> Option<usize> {
        (r >= self.slots && r < ANY).then(|| (r - self.slots) as usize)
    }
    /// Nobody else can read or write it while this function runs.
    fn own(&self, r: u32) -> bool {
        self.kept.get(r as usize) == Some(&false) && self.param(r).is_none_or(|p| p < 63 && self.only >> p & 1 != 0)
    }
    /// Nobody else knows of this slot.
    pub fn alone(&self, s: u32) -> bool {
        !self.kept[s as usize]
    }
    /// It stays what it is, whoever knows of it.
    fn still(&self, r: u32) -> bool {
        self.param(r).is_some_and(|p| p < 63 && self.fixed >> p & 1 != 0)
    }
    /// Whether these never lead to the same, wherever they are in what they are part of.
    pub fn strangers(&self, f: &Func, p: V, q: V) -> bool {
        let (a, b) = (self.root(f, p), self.root(f, q));
        if a == b && a < ANY || a == ANY || b == ANY {
            return false;
        }
        let slot = |r: u32| r < self.slots;
        let global = |v: V, r: u32| match r {
            OUT => match f.op(base(f, v)) {
                Op::Global(g, _) => Some(g),
                _ => None,
            },
            _ => None,
        };
        match (global(p, a), global(q, b)) {
            (Some(a), Some(b)) => return a != b,
            (Some(_), None) if slot(b) => return true,
            (None, Some(_)) if slot(a) => return true,
            _ => {}
        }
        self.own(a) || self.own(b) || self.still(a) || self.still(b) || (slot(a) || self.param(a).is_some()) && slot(b) || slot(a) && self.param(b).is_some()
    }
    /// Whether what is written can't change what is read.
    pub fn apart(&self, f: &Func, (p, off, size): (V, i32, u64), (q, o, n): (V, i32, u64)) -> bool {
        if q == p {
            return o as i64 + n as i64 <= off as i64 || off as i64 + size as i64 <= o as i64;
        }
        self.strangers(f, p, q)
    }
    /// Whether what isn't simply written can change what is there: a call, something else that others see, or that a
    /// part of the stack is over.
    pub fn hits(&self, f: &Func, i: V, q: V) -> bool {
        let r = self.root(f, q);
        if self.still(r) {
            return false;
        }
        if let Op::Done(s) = f.op(i) {
            // Where others know of it, an address from elsewhere can lead there too.
            return r == s || self.kept.get(s as usize) != Some(&false) && r >= ANY && !matches!(f.op(base(f, q)), Op::Global(..));
        }
        let Op::Call(c) = f.op(i) else {
            // A slot that others don't know of can still be what this is about.
            return !self.own(r) || matches!(f.op(i), Op::Atomic(_, p, ..) | Op::Put(p, _) if !self.strangers(f, p, q));
        };
        let c = &f.calls[c as usize];
        c.does.wild && !self.own(r) || c.args.iter().enumerate().any(|(k, a)| c.does.changes & bit(k) != 0 && !matches!(f.op(*a), Op::Int(_)) && !self.strangers(f, *a, q))
    }
    /// What whoever calls this has to know of it.
    pub fn does(&self, f: &Func, order: &[B]) -> Does {
        let mut d = Does { keeps: 0, changes: 0, wild: false, rare: f.does.rare };
        for (i, k) in self.kept[self.slots as usize..].iter().enumerate() {
            // A number may be an address to whoever takes it, and nobody looked.
            if *k || i < 63 && f.points >> i & 1 == 0 {
                d.keeps |= bit(i)
            }
        }
        for b in order {
            let x = &f.blocks[*b as usize];
            // After this nobody looks.
            if matches!(x.end, End::Never) {
                continue;
            }
            for i in &x.all {
                let mut write = |v: V| match self.root(f, v) {
                    r if r < self.slots => {}
                    r => match self.param(r) {
                        Some(p) => d.changes |= bit(p),
                        None => d.wild = true,
                    },
                };
                match f.op(*i) {
                    Op::Store(p, ..) | Op::Copy(p, ..) | Op::Move(p, ..) | Op::Fill(p, ..) => write(p),
                    Op::Call(c) => {
                        let c = &f.calls[c as usize];
                        c.args.iter().enumerate().filter(|a| c.does.changes & bit(a.0) != 0 && !matches!(f.op(*a.1), Op::Int(_))).for_each(|a| write(*a.1));
                        d.wild |= c.does.wild;
                    }
                    // Others see this happen. And it's a write like any other to whoever only gave the address to this.
                    Op::Atomic(_, p, ..) | Op::Put(p, _) => {
                        write(p);
                        d.wild = true;
                    }
                    // What goes into a special one is kept, and with `wild` all that is kept can change.
                    Op::Fence | Op::Special(..) => d.wild = true,
                    _ => {}
                }
            }
        }
        // What was kept can be written by anybody who writes elsewhere.
        if d.wild {
            d.changes |= d.keeps
        }
        d
    }
}
/// The same for a function that is done.
pub fn does(f: &Func) -> Does {
    let order = f.order();
    Whose::new(f, &order).does(f, &order)
}
