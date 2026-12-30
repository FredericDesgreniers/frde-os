//! Takes what is on the stack apart into single values, wherever nothing else can point at it.
use crate::*;

/// A part of a slot that is one value.
#[derive(Clone, Copy, Debug)]
struct Part {
    off: u32,
    size: u32,
    t: T,
    /// It stays in memory, because it's used in ways that overlap.
    kept: bool,
    var: u32,
}
#[derive(Default, Clone)]
struct Uses {
    escapes: bool,
    /// Where, how large, and as what.
    at: Vec<(u32, u32, T)>,
    parts: Vec<Part>,
}
const MOST_PARTS: usize = 40;

/// The value of each variable at the end of each block, as far as it's known. A long function has thousands of both and nearly
/// all of them aren't, so there is only room for those that are near one that is.
pub struct Ends {
    /// Where the values of the next `NEAR` variables are, for each block, or 0.
    at: Vec<u32>,
    row: usize,
    all: Vec<[V; NEAR]>,
}
const NEAR: usize = 16;
impl Ends {
    pub fn new(blocks: usize, vars: usize) -> Ends {
        let row = vars.div_ceil(NEAR);
        Ends { at: vec![0; blocks * row], row, all: vec![[NONE; NEAR]] }
    }
    fn get(&self, b: B, var: u32) -> V {
        self.all[self.at[b as usize * self.row + var as usize / NEAR] as usize][var as usize % NEAR]
    }
    fn set(&mut self, b: B, var: u32, v: V) {
        let at = &mut self.at[b as usize * self.row + var as usize / NEAR];
        if *at == 0 {
            *at = self.all.len() as u32;
            self.all.push([NONE; NEAR]);
        }
        self.all[*at as usize][var as usize % NEAR] = v;
    }
}

pub struct Ssa<'a> {
    pub f: &'a mut Func,
    pub now: Ends,
    pub types: Vec<T>,
    pub before: &'a Before,
    /// All blocks before it are done.
    pub sealed: Vec<bool>,
    pub waiting: Vec<Vec<(u32, V)>>,
}
impl Ssa<'_> {
    pub fn write(&mut self, var: u32, b: B, v: V) {
        self.now.set(b, var, v);
    }
    fn param(&mut self, var: u32, b: B) -> V {
        let n = self.f.blocks[b as usize].params.len() as u32;
        let v = self.f.add(Op::Param(n), self.types[var as usize]);
        self.f.blocks[b as usize].params.push(v);
        v
    }
    pub fn read(&mut self, var: u32, b: B) -> V {
        let v = self.now.get(b, var);
        if v != NONE {
            return v;
        }
        // Through blocks with one way in, without going deeper for each.
        let mut at = b;
        let mut way = vec![];
        let v = loop {
            let v = self.now.get(at, var);
            if v != NONE {
                break v;
            }
            way.push(at);
            if !self.sealed[at as usize] {
                let v = self.param(var, at);
                self.waiting[at as usize].push((var, v));
                break v;
            }
            match self.before[at as usize].len() {
                0 => break self.f.add(Op::Undef, self.types[var as usize]),
                1 => at = self.before[at as usize][0],
                _ => {
                    let v = self.param(var, at);
                    self.write(var, at, v);
                    self.fill(var, at);
                    break v;
                }
            }
        };
        for b in way {
            self.write(var, b, v);
        }
        v
    }
    /// Says on every way to a block what the variable is there.
    fn fill(&mut self, var: u32, b: B) {
        let before = self.before;
        let mut last = NONE;
        // Those that lead here more than once are next to each other.
        for p in &before[b as usize] {
            if std::mem::replace(&mut last, *p) == *p {
                continue;
            }
            let v = self.read(var, *p);
            for t in self.f.blocks[*p as usize].end.targets_mut() {
                if t.b == b {
                    t.args.push(v);
                }
            }
        }
    }
    pub fn seal(&mut self, b: B) {
        self.sealed[b as usize] = true;
        let mut i = 0;
        while i < self.waiting[b as usize].len() {
            let (var, _) = self.waiting[b as usize][i];
            self.fill(var, b);
            i += 1;
        }
    }
}

fn slot_of(f: &Func, v: V) -> Option<(usize, i32)> {
    match f.op(v) {
        Op::Slot(s, o) => Some((s as usize, o)),
        _ => None,
    }
}
fn range(f: &Func, s: usize, o: i64, n: u32) -> Option<u32> {
    (o >= 0 && o + n as i64 <= f.slots[s].size as i64).then_some(o as u32)
}

/// Whether anything was.
pub fn promote(f: &mut Func) -> bool {
    if f.slots.is_empty() {
        return false;
    }
    let order = f.order();
    let mut uses: Vec<Uses> = vec![Uses::default(); f.slots.len()];
    // What copies between two that may both be taken apart: where, from where, and how much.
    let mut copies: Vec<(usize, u32, usize, u32, u32)> = vec![];
    let mut copied: Vec<(usize, u32, u32)> = vec![];
    for b in &order {
        let b = &f.blocks[*b as usize];
        for i in &b.all {
            let mut escape = |v: V| {
                if let Some((s, _)) = slot_of(f, v) {
                    uses[s].escapes = true;
                }
            };
            match f.op(*i) {
                Op::Load(p, o) => {
                    if let Some((s, so)) = slot_of(f, p) {
                        let t = f.t(*i);
                        match range(f, s, so as i64 + o as i64, t.size() as u32) {
                            Some(o) => uses[s].at.push((o, t.size() as u32, t)),
                            None => uses[s].escapes = true,
                        }
                    }
                }
                Op::Store(p, o, v) => {
                    escape(v);
                    if let Some((s, so)) = slot_of(f, p) {
                        let t = f.t(v);
                        match range(f, s, so as i64 + o as i64, t.size() as u32) {
                            Some(o) => uses[s].at.push((o, t.size() as u32, t)),
                            None => uses[s].escapes = true,
                        }
                    }
                }
                Op::Copy(p, q, n) => {
                    let mut ends = [None; 2];
                    for (k, v) in [p, q].into_iter().enumerate() {
                        if let Some((s, o)) = slot_of(f, v) {
                            match range(f, s, o as i64, n) {
                                Some(o) => ends[k] = Some((s, o)),
                                None => uses[s].escapes = true,
                            }
                        }
                    }
                    for (s, o) in ends.into_iter().flatten() {
                        copied.push((s, o, n));
                    }
                    if let [Some((s, o)), Some((r, q))] = ends {
                        copies.push((s, o, r, q, n));
                    }
                }
                Op::Fill(p, v, n) => {
                    if let Some((s, o)) = slot_of(f, p) {
                        match (f.as_int(v), f.as_int(n)) {
                            (Some(_), Some(n)) if n < 1 << 31 && range(f, s, o as i64, n as u32).is_some() => copied.push((s, o as u32, n as u32)),
                            _ => uses[s].escapes = true,
                        }
                    }
                }
                Op::Done(_) | Op::Note(..) => {}
                _ => f.uses(*i, &mut escape),
            }
        }
        b.end.uses(&mut |v| {
            if let Some((s, _)) = slot_of(f, v) {
                uses[s].escapes = true;
            }
        });
    }
    // Copies carry over how the other side is used. What only ever is copied goes in words.
    for u in &mut uses {
        u.at.sort_unstable_by_key(|a| (a.0, a.1, a.2 as u8));
        u.at.dedup();
        u.escapes |= u.at.len() > MOST_PARTS * 2;
    }
    let carry = |uses: &mut Vec<Uses>| {
        for round in 0.. {
            let mut more = false;
            for (s, o, r, q, n) in &copies {
                if uses[*s].escapes || uses[*r].escapes || (s, o) == (r, q) {
                    continue;
                }
                for (a, ao, b, bo) in [(*s, *o, *r, *q), (*r, *q, *s, *o)] {
                    for k in 0..uses[a].at.len() {
                        let (x, size, t) = uses[a].at[k];
                        if x >= ao && x + size <= ao + n {
                            let y = (x - ao + bo, size, t);
                            if !uses[b].at.contains(&y) {
                                uses[b].at.push(y);
                                more = true;
                            }
                        }
                    }
                }
                for s in [*s, *r] {
                    if round > 12 || uses[s].at.len() > MOST_PARTS * 2 {
                        uses[s].escapes = true;
                    }
                }
            }
            if !more {
                return;
            }
        }
    };
    carry(&mut uses);
    for (s, o, n) in &copied {
        let u = &mut uses[*s];
        if u.escapes {
            continue;
        }
        let mask = if f.slots[*s].size <= 128 { f.slots[*s].used } else { !0 };
        let needed = |i: u32, u: &Uses| (i >= 128 || mask >> i & 1 == 1) && !u.at.iter().any(|a| a.0 <= i && i < a.0 + a.1);
        let mut i = *o;
        while i < o + n {
            if !needed(i, u) {
                i += 1;
                continue;
            }
            // Much that is only ever copied stays where it is, in one piece.
            let next = u.at.iter().filter(|a| a.0 > i).map(|a| a.0).min().unwrap_or(o + n).min(o + n);
            if f.slots[*s].size > 256 && next - i > 64 {
                u.at.push((i, next - i, T::No));
                i = next;
                continue;
            }
            let mut size = 8;
            while i % size != 0 || i + size > o + n || u.at.iter().any(|a| a.0 < i + size && i < a.0 + a.1) {
                size /= 2;
            }
            u.at.push((i, size, T::int(size as u64)));
            i += size;
        }
    }
    carry(&mut uses);
    let mut count = 0;
    for (s, u) in uses.iter_mut().enumerate() {
        if u.escapes {
            continue;
        }
        u.at.sort_unstable_by_key(|a| (a.0, std::cmp::Reverse(a.1)));
        for (o, size, t) in &u.at {
            match u.parts.last_mut() {
                Some(p) if *o < p.off + p.size => {
                    let end = (p.off + p.size).max(o + size);
                    if *t != p.t {
                        p.t = T::int(p.size as u64);
                    }
                    if end != p.off + p.size {
                        p.size = end - p.off;
                        p.t = T::int(p.size as u64);
                        p.kept |= p.t == T::No;
                    }
                }
                _ => u.parts.push(Part { off: *o, size: *size, t: *t, kept: *t == T::No, var: 0 }),
            }
        }
        if u.parts.len() > MOST_PARTS {
            u.escapes = true;
        }
        let _ = s;
    }
    // A copy that cuts through a part, or puts parts together differently, has to go through memory.
    loop {
        let mut more = false;
        for (s, o, n) in &copied {
            for p in &mut uses[*s].parts {
                if !p.kept && p.off < o + n && *o < p.off + p.size && (p.off < *o || p.off + p.size > o + n) {
                    p.kept = true;
                    more = true;
                }
            }
        }
        for (s, o, r, q, n) in &copies {
            if uses[*s].escapes || uses[*r].escapes {
                continue;
            }
            for (a, ao, b, bo) in [(*s, *o, *r, *q), (*r, *q, *s, *o)] {
                for k in 0..uses[a].parts.len() {
                    let p = uses[a].parts[k];
                    if p.kept || p.off < ao || p.off >= ao + n {
                        continue;
                    }
                    let y = p.off - ao + bo;
                    let mut bad = false;
                    for w in &mut uses[b].parts {
                        if w.off < y + p.size && y < w.off + w.size && (w.off, w.size) != (y, p.size) {
                            bad = true;
                            if !w.kept {
                                w.kept = true;
                                more = true;
                            }
                        }
                    }
                    if bad {
                        uses[a].parts[k].kept = true;
                        more = true;
                    }
                }
            }
        }
        if !more {
            break;
        }
    }
    let mut types = vec![];
    for u in &mut uses {
        if u.escapes {
            u.parts.clear();
            continue;
        }
        for p in &mut u.parts {
            if !p.kept {
                p.var = count;
                types.push(p.t);
                count += 1;
            }
        }
    }
    let vars = count as usize;
    if vars == 0 {
        return false;
    }
    // A block that nothing leads to doesn't count.
    let mut there = vec![false; f.blocks.len()];
    order.iter().for_each(|b| there[*b as usize] = true);
    let before = Before::new(f, &order);
    let blocks = f.blocks.len();
    let mut left = before.counts();
    let mut s = Ssa { f, now: Ends::new(blocks, vars), types, before: &before, sealed: vec![false; blocks], waiting: vec![vec![]; blocks] };
    s.sealed[0] = left[0] == 0;
    for b in order {
        if left[b as usize] == 0 && !s.sealed[b as usize] {
            s.seal(b);
        }
        let old = std::mem::take(&mut s.f.blocks[b as usize].all);
        let mut new = Vec::with_capacity(old.len());
        for i in old {
            step(&mut s, &uses, b, i, &mut new);
        }
        s.f.blocks[b as usize].all = new;
        let next: Vec<B> = s.f.blocks[b as usize].end.targets().map(|t| t.b).collect();
        for n in next {
            left[n as usize] -= 1;
        }
    }
    for b in 0..blocks {
        if there[b] && !s.sealed[b] {
            s.seal(b as B);
        }
    }
    true
}
fn put(s: &mut Ssa, new: &mut Vec<V>, mut op: Op, t: T) -> V {
    if let Some(v) = s.f.simple(&mut op, t) {
        return v;
    }
    let v = s.f.add(op, t);
    if !op.floats() && op != Op::Gone {
        new.push(v);
    }
    v
}
/// The bits as a number.
fn as_int(s: &mut Ssa, new: &mut Vec<V>, v: V) -> V {
    let t = s.f.t(v);
    if t.is_float() { put(s, new, Op::Conv(Conv::Bits, v), T::int(t.size())) } else { v }
}
fn get_part(s: &mut Ssa, new: &mut Vec<V>, b: B, p: &Part, off: u32, t: T) -> V {
    let v = s.read(p.var, b);
    if t == p.t {
        return v;
    }
    let mut v = as_int(s, new, v);
    if off > p.off {
        let n = s.f.int(s.f.t(v), ((off - p.off) * 8) as i64);
        v = put(s, new, Op::Bin(Bin::ShrU, v, n), s.f.t(v));
    }
    let small = T::int(t.size());
    if small != s.f.t(v) {
        v = put(s, new, Op::Conv(Conv::Cut, v), small);
    }
    if t.is_float() { put(s, new, Op::Conv(Conv::Bits, v), t) } else { v }
}
fn set_part(s: &mut Ssa, new: &mut Vec<V>, b: B, p: &Part, off: u32, v: V) {
    let t = s.f.t(v);
    let mut v = v;
    if t != p.t {
        v = as_int(s, new, v);
        let whole = T::int(p.size as u64);
        if t.size() < p.size as u64 {
            let old = s.read(p.var, b);
            let old = as_int(s, new, old);
            v = put(s, new, Op::Conv(Conv::Zero, v), whole);
            let by = (off - p.off) * 8;
            if by > 0 {
                let n = s.f.int(whole, by as i64);
                v = put(s, new, Op::Bin(Bin::Shl, v, n), whole);
            }
            if s.f.op(old) != Op::Undef {
                let mask = (cut(-1, T::int(t.size())) << by) as i64;
                let m = s.f.int(whole, !mask);
                let rest = put(s, new, Op::Bin(Bin::And, old, m), whole);
                v = put(s, new, Op::Bin(Bin::Or, rest, v), whole);
            }
        }
        if p.t.is_float() {
            v = put(s, new, Op::Conv(Conv::Bits, v), p.t);
        }
    }
    s.write(p.var, b, v);
}
fn part_at(u: &Uses, o: u32) -> Option<&Part> {
    u.parts.iter().find(|p| p.off <= o && o < p.off + p.size && !p.kept)
}
fn step(s: &mut Ssa, uses: &[Uses], b: B, i: V, new: &mut Vec<V>) {
    let free = |f: &Func, v: V| slot_of(f, v).filter(|(s, _)| !uses[*s].escapes);
    match s.f.op(i) {
        Op::Load(p, o) => {
            if let Some((sl, so)) = free(s.f, p) {
                let o = (so + o) as u32;
                if let Some(p) = part_at(&uses[sl], o) {
                    let t = s.f.t(i);
                    let v = get_part(s, new, b, p, o, t);
                    // Whoever used it finds the value through this.
                    s.f.all[i as usize].op = Op::Conv(Conv::Bits, v);
                    new.push(i);
                    return;
                }
            }
        }
        Op::Store(p, o, v) => {
            if let Some((sl, so)) = free(s.f, p) {
                let o = (so + o) as u32;
                if let Some(p) = part_at(&uses[sl], o) {
                    return set_part(s, new, b, p, o, v);
                }
            }
        }
        Op::Fill(p, v, n) => {
            if let Some((sl, o)) = free(s.f, p) {
                let (o, n) = (o as u32, s.f.as_int(n).unwrap() as u32);
                let byte = s.f.as_int(v).unwrap() as u8;
                for p in uses[sl].parts.iter().filter(|p| p.off < o + n && o < p.off + p.size) {
                    if p.kept {
                        let (from, to) = (p.off.max(o), (p.off + p.size).min(o + n));
                        let at = s.f.add(Op::Slot(sl as u32, from as i32), T::I64);
                        let size = s.f.int(T::I64, (to - from) as i64);
                        put(s, new, Op::Fill(at, v, size), T::No);
                    } else {
                        let c = s.f.int(p.t, sign(u64::from_le_bytes([byte; 8]) as i64, p.t));
                        s.write(p.var, b, c);
                    }
                }
                return;
            }
        }
        Op::Copy(p, q, n) => {
            let (to, from) = (free(s.f, p), free(s.f, q));
            if to.is_none() && from.is_none() {
                new.push(i);
                return;
            }
            // Piece by piece: each is a value on at least one side, or stays a copy.
            let mut cuts: Vec<(u32, u32)> = vec![];
            for (x, other) in [(to, from), (from, to)] {
                if let Some((sl, o)) = x {
                    let o = o as u32;
                    for p in uses[sl].parts.iter().filter(|p| p.off < o + n && o < p.off + p.size) {
                        let (a, z) = (p.off.max(o) - o, (p.off + p.size).min(o + n) - o);
                        cuts.push((a, z));
                    }
                    let _ = other;
                }
            }
            cuts.sort_unstable();
            cuts.dedup();
            let mut done = 0;
            for (a, z) in cuts {
                let a = a.max(done);
                if z <= a {
                    continue;
                }
                done = z;
                let tp = to.and_then(|(sl, o)| part_at(&uses[sl], o as u32 + a));
                let fp = from.and_then(|(sl, o)| part_at(&uses[sl], o as u32 + a));
                // Nobody looks at it in the end.
                if to.is_some_and(|(sl, o)| !uses[sl].parts.iter().any(|p| p.off < o as u32 + z && o as u32 + a < p.off + p.size)) {
                    continue;
                }
                match (tp, fp) {
                    (Some(t), Some(_)) => {
                        let v = get_part(s, new, b, fp.unwrap(), from.unwrap().1 as u32 + a, t.t);
                        s.write(t.var, b, v);
                    }
                    (Some(t), None) => {
                        let v = put(s, new, Op::Load(q, a as i32), t.t);
                        s.write(t.var, b, v);
                    }
                    (None, Some(x)) => {
                        let v = s.read(x.var, b);
                        put(s, new, Op::Store(p, a as i32, v), T::No);
                    }
                    (None, None) => {
                        let x = s.f.int(T::I64, a as i64);
                        let to = put(s, new, Op::Bin(Bin::Add, p, x), T::I64);
                        let from = put(s, new, Op::Bin(Bin::Add, q, x), T::I64);
                        put(s, new, Op::Copy(to, from, z - a), T::No);
                    }
                }
            }
            return;
        }
        Op::Done(sl) if !uses[sl as usize].escapes => {
            for p in uses[sl as usize].parts.iter().filter(|p| !p.kept) {
                let u = s.f.add(Op::Undef, p.t);
                s.write(p.var, b, u);
            }
            if uses[sl as usize].parts.iter().any(|p| p.kept) {
                new.push(i);
            }
            return;
        }
        _ => {}
    }
    new.push(i);
}
