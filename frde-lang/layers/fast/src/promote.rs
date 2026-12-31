use crate::*;

#[derive(Clone, Copy, Debug)]
struct Part {
    off: u32,
    size: u32,
    t: T,
    stays_in_memory: bool,
    var: u32,
}
#[derive(Clone, Copy, PartialEq)]
struct Access {
    offset: u32,
    size: u32,
    t: T,
}
#[derive(Default, Clone)]
struct Uses {
    escapes: bool,
    at: Vec<Access>,
    parts: Vec<Part>,
}
const MOST_PARTS: usize = 40;

// WHY: A long function has thousands of blocks and variables, and nearly all of the values aren't known. So there is only
// room for those that are near one that is.
pub struct Ends {
    where_in_all_or_0: Vec<u32>,
    row: usize,
    all: Vec<[V; NEAR]>,
}
const NEAR: usize = 16;
impl Ends {
    pub fn new(blocks: usize, vars: usize) -> Ends {
        let row = vars.div_ceil(NEAR);
        Ends { where_in_all_or_0: vec![0; blocks * row], row, all: vec![[NONE; NEAR]] }
    }
    fn get(&self, b: B, var: u32) -> V {
        self.all[self.where_in_all_or_0[b as usize * self.row + var as usize / NEAR] as usize][var as usize % NEAR]
    }
    fn set(&mut self, b: B, var: u32, v: V) {
        let at = &mut self.where_in_all_or_0[b as usize * self.row + var as usize / NEAR];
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
    pub before: &'a LeadingTo,
    pub all_before_are_done: Vec<bool>,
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
        let mut at = b;
        let mut came_through = vec![];
        let v = loop {
            let v = self.now.get(at, var);
            if v != NONE {
                break v;
            }
            came_through.push(at);
            if !self.all_before_are_done[at as usize] {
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
                    self.give_on_every_way_in(var, at);
                    break v;
                }
            }
        };
        for b in came_through {
            self.write(var, b, v);
        }
        v
    }
    fn give_on_every_way_in(&mut self, var: u32, b: B) {
        let before = self.before;
        let mut last = NONE;
        for p in &before[b as usize] {
            let leads_here_more_than_once = std::mem::replace(&mut last, *p) == *p;
            if leads_here_more_than_once {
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
        self.all_before_are_done[b as usize] = true;
        let mut i = 0;
        while i < self.waiting[b as usize].len() {
            let (var, _) = self.waiting[b as usize][i];
            self.give_on_every_way_in(var, b);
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

#[derive(Clone, Copy)]
struct Copied {
    slot: usize,
    offset: u32,
    size: u32,
}
#[derive(Clone, Copy)]
struct CopiedBetween {
    to: usize,
    to_offset: u32,
    from: usize,
    from_offset: u32,
    size: u32,
}
fn carry_uses_over(copies: &[CopiedBetween], uses: &mut [Uses]) {
    for round in 0.. {
        let mut more = false;
        for CopiedBetween { to: s, to_offset: o, from: r, from_offset: q, size: n } in copies {
            if uses[*s].escapes || uses[*r].escapes || (s, o) == (r, q) {
                continue;
            }
            for (a, ao, b, bo) in [(*s, *o, *r, *q), (*r, *q, *s, *o)] {
                for k in 0..uses[a].at.len() {
                    let Access { offset: x, size, t } = uses[a].at[k];
                    if x >= ao && x + size <= ao + n {
                        let y = Access { offset: x - ao + bo, size, t };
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
}
fn keep_in_memory_what_copies_cut_through(uses: &mut [Uses], copied: &[Copied], copies: &[CopiedBetween]) {
    loop {
        let mut more = false;
        for Copied { slot: s, offset: o, size: n } in copied {
            for p in &mut uses[*s].parts {
                if !p.stays_in_memory && p.off < o + n && *o < p.off + p.size && (p.off < *o || p.off + p.size > o + n) {
                    p.stays_in_memory = true;
                    more = true;
                }
            }
        }
        for CopiedBetween { to: s, to_offset: o, from: r, from_offset: q, size: n } in copies {
            if uses[*s].escapes || uses[*r].escapes {
                continue;
            }
            for (a, ao, b, bo) in [(*s, *o, *r, *q), (*r, *q, *s, *o)] {
                for k in 0..uses[a].parts.len() {
                    let p = uses[a].parts[k];
                    if p.stays_in_memory || p.off < ao || p.off >= ao + n {
                        continue;
                    }
                    let y = p.off - ao + bo;
                    let mut bad = false;
                    for w in &mut uses[b].parts {
                        if w.off < y + p.size && y < w.off + w.size && (w.off, w.size) != (y, p.size) {
                            bad = true;
                            if !w.stays_in_memory {
                                w.stays_in_memory = true;
                                more = true;
                            }
                        }
                    }
                    if bad {
                        uses[a].parts[k].stays_in_memory = true;
                        more = true;
                    }
                }
            }
        }
        if !more {
            break;
        }
    }
}
pub fn take_the_stack_apart(f: &mut Watched) -> bool {
    if f.slots.is_empty() {
        return false;
    }
    let over = f.over();
    let order = &over.order;
    let mut uses: Vec<Uses> = vec![Uses::default(); f.slots.len()];
    let mut copies: Vec<CopiedBetween> = vec![];
    let mut copied: Vec<Copied> = vec![];
    for b in order {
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
                            Some(o) => uses[s].at.push(Access { offset: o, size: t.size() as u32, t }),
                            None => uses[s].escapes = true,
                        }
                    }
                }
                Op::Store(p, o, v) => {
                    escape(v);
                    if let Some((s, so)) = slot_of(f, p) {
                        let t = f.t(v);
                        match range(f, s, so as i64 + o as i64, t.size() as u32) {
                            Some(o) => uses[s].at.push(Access { offset: o, size: t.size() as u32, t }),
                            None => uses[s].escapes = true,
                        }
                    }
                }
                Op::CopyApartOrSame(p, q, n) => {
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
                        copied.push(Copied { slot: s, offset: o, size: n });
                    }
                    if let [Some((s, o)), Some((r, q))] = ends {
                        copies.push(CopiedBetween { to: s, to_offset: o, from: r, from_offset: q, size: n });
                    }
                }
                Op::Fill(p, v, n) => {
                    if let Some((s, o)) = slot_of(f, p) {
                        match (f.as_int(v), f.as_int(n)) {
                            (Some(_), Some(n)) if n < 1 << 31 && range(f, s, o as i64, n as u32).is_some() => copied.push(Copied { slot: s, offset: o as u32, size: n as u32 }),
                            _ => uses[s].escapes = true,
                        }
                    }
                }
                Op::SlotDone(_) | Op::Note(..) => {}
                _ => f.uses(*i, &mut escape),
            }
        }
        b.end.uses(&mut |v| {
            if let Some((s, _)) = slot_of(f, v) {
                uses[s].escapes = true;
            }
        });
    }
    for u in &mut uses {
        u.at.sort_unstable_by_key(|a| (a.offset, a.size, a.t as u8));
        u.at.dedup();
        u.escapes |= u.at.len() > MOST_PARTS * 2;
    }
    carry_uses_over(&copies, &mut uses);
    for Copied { slot: s, offset: o, size: n } in &copied {
        let u = &mut uses[*s];
        if u.escapes {
            continue;
        }
        let mask = if f.slots[*s].size <= 128 { f.slots[*s].used_bytes } else { !0 };
        let needed = |i: u32, u: &Uses| (i >= 128 || mask >> i & 1 == 1) && !u.at.iter().any(|a| a.offset <= i && i < a.offset + a.size);
        let mut i = *o;
        while i < o + n {
            if !needed(i, u) {
                i += 1;
                continue;
            }
            let next = u.at.iter().filter(|a| a.offset > i).map(|a| a.offset).min().unwrap_or(o + n).min(o + n);
            let much_is_only_ever_copied = f.slots[*s].size > 256 && next - i > 64;
            if much_is_only_ever_copied {
                let in_one_piece = Access { offset: i, size: next - i, t: T::No };
                u.at.push(in_one_piece);
                i = next;
                continue;
            }
            let mut size = 8;
            while i % size != 0 || i + size > o + n || u.at.iter().any(|a| a.offset < i + size && i < a.offset + a.size) {
                size /= 2;
            }
            u.at.push(Access { offset: i, size, t: T::int(size as u64) });
            i += size;
        }
    }
    carry_uses_over(&copies, &mut uses);
    let mut count = 0;
    for u in &mut uses {
        if u.escapes {
            continue;
        }
        u.at.sort_unstable_by_key(|a| (a.offset, std::cmp::Reverse(a.size)));
        for Access { offset: o, size, t } in &u.at {
            match u.parts.last_mut() {
                Some(p) if *o < p.off + p.size => {
                    let end = (p.off + p.size).max(o + size);
                    if *t != p.t {
                        p.t = T::int(p.size as u64);
                    }
                    if end != p.off + p.size {
                        p.size = end - p.off;
                        p.t = T::int(p.size as u64);
                        p.stays_in_memory |= p.t == T::No;
                    }
                }
                _ => u.parts.push(Part { off: *o, size: *size, t: *t, stays_in_memory: *t == T::No, var: 0 }),
            }
        }
        if u.parts.len() > MOST_PARTS {
            u.escapes = true;
        }
    }
    keep_in_memory_what_copies_cut_through(&mut uses, &copied, &copies);
    let mut types = vec![];
    for u in &mut uses {
        if u.escapes {
            u.parts.clear();
            continue;
        }
        for p in &mut u.parts {
            if !p.stays_in_memory {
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
    let mut reachable = vec![false; f.blocks.len()];
    order.iter().for_each(|b| reachable[*b as usize] = true);
    let before = &over.before;
    let f = f.to_change();
    let blocks = f.blocks.len();
    let mut ways_in_left = before.counts();
    let mut s = Ssa { f, now: Ends::new(blocks, vars), types, before, all_before_are_done: vec![false; blocks], waiting: vec![vec![]; blocks] };
    s.all_before_are_done[0] = ways_in_left[0] == 0;
    for b in order.iter().copied() {
        if ways_in_left[b as usize] == 0 && !s.all_before_are_done[b as usize] {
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
            ways_in_left[n as usize] -= 1;
        }
    }
    for b in 0..blocks {
        if reachable[b] && !s.all_before_are_done[b] {
            s.seal(b as B);
        }
    }
    true
}
fn put(s: &mut Ssa, new: &mut Vec<V>, mut op: Op, t: T) -> V {
    if let Some(v) = s.f.known_or_made_simpler(&mut op, t) {
        return v;
    }
    let v = s.f.add(op, t);
    if !op.has_no_block() && op != Op::Gone {
        new.push(v);
    }
    v
}
fn bits_as_int(s: &mut Ssa, new: &mut Vec<V>, v: V) -> V {
    let t = s.f.t(v);
    if t.is_float() { put(s, new, Op::Conv(Conv::SameBits, v), T::int(t.size())) } else { v }
}
fn get_part(s: &mut Ssa, new: &mut Vec<V>, b: B, p: &Part, off: u32, t: T) -> V {
    let v = s.read(p.var, b);
    if t == p.t {
        return v;
    }
    let mut v = bits_as_int(s, new, v);
    if off > p.off {
        let n = s.f.int(s.f.t(v), ((off - p.off) * 8) as i64);
        v = put(s, new, Op::Bin(Bin::ShrU, v, n), s.f.t(v));
    }
    let small = T::int(t.size());
    if small != s.f.t(v) {
        v = put(s, new, Op::Conv(Conv::Cut, v), small);
    }
    if t.is_float() { put(s, new, Op::Conv(Conv::SameBits, v), t) } else { v }
}
fn set_part(s: &mut Ssa, new: &mut Vec<V>, b: B, p: &Part, off: u32, v: V) {
    let t = s.f.t(v);
    let mut v = v;
    if t != p.t {
        v = bits_as_int(s, new, v);
        let whole = T::int(p.size as u64);
        if t.size() < p.size as u64 {
            let old = s.read(p.var, b);
            let old = bits_as_int(s, new, old);
            v = put(s, new, Op::Conv(Conv::ZeroExtend, v), whole);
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
            v = put(s, new, Op::Conv(Conv::SameBits, v), p.t);
        }
    }
    s.write(p.var, b, v);
}
fn part_at(u: &Uses, o: u32) -> Option<&Part> {
    u.parts.iter().find(|p| p.off <= o && o < p.off + p.size && !p.stays_in_memory)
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
                    let value_for_whoever_used_it = Op::Conv(Conv::SameBits, v);
                    s.f.all[i as usize].op = value_for_whoever_used_it;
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
                    if p.stays_in_memory {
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
        Op::CopyApartOrSame(p, q, n) => {
            let (to, from) = (free(s.f, p), free(s.f, q));
            if to.is_none() && from.is_none() {
                new.push(i);
                return;
            }
            let mut pieces: Vec<(u32, u32)> = vec![];
            for x in [to, from] {
                if let Some((sl, o)) = x {
                    let o = o as u32;
                    for p in uses[sl].parts.iter().filter(|p| p.off < o + n && o < p.off + p.size) {
                        let (a, z) = (p.off.max(o) - o, (p.off + p.size).min(o + n) - o);
                        pieces.push((a, z));
                    }
                }
            }
            pieces.sort_unstable();
            pieces.dedup();
            let mut done = 0;
            for (a, z) in pieces {
                let a = a.max(done);
                if z <= a {
                    continue;
                }
                done = z;
                let tp = to.and_then(|(sl, o)| part_at(&uses[sl], o as u32 + a));
                let fp = from.and_then(|(sl, o)| part_at(&uses[sl], o as u32 + a));
                let nobody_looks_at_it = to.is_some_and(|(sl, o)| !uses[sl].parts.iter().any(|p| p.off < o as u32 + z && o as u32 + a < p.off + p.size));
                if nobody_looks_at_it {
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
                        put(s, new, Op::CopyApartOrSame(to, from, z - a), T::No);
                    }
                }
            }
            return;
        }
        Op::SlotDone(sl) if !uses[sl as usize].escapes => {
            for p in uses[sl as usize].parts.iter().filter(|p| !p.stays_in_memory) {
                let u = s.f.add(Op::Undef, p.t);
                s.write(p.var, b, u);
            }
            if uses[sl as usize].parts.iter().any(|p| p.stays_in_memory) {
                new.push(i);
            }
            return;
        }
        _ => {}
    }
    new.push(i);
}
