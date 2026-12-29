//! Until when each borrow is needed, and that nothing happens until then to what is borrowed.
use crate::{body::*, relate::*, solve::*, *};

/// How much of a place something needs.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Reach {
    /// Only itself: what it leads to can stay in use.
    Shallow,
    /// Also what it leads to.
    Deep,
    /// What goes away with it.
    Drop,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Does {
    Read,
    Move,
    Assign,
    Borrow(bool),
    Drop,
    /// The place itself is gone.
    End,
}
pub struct Loan {
    pub place: Place,
    pub mutable: bool,
    /// It's only used once the function is called that it's for. Until then others can still look.
    pub waits: Option<Loc>,
    pub life: u32,
    pub at: (usize, usize),
    pub span: Span,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Touch {
    Use,
    Drop,
    Def,
}
/// For each local that a step uses, needs only to drop, or gives a value.
pub fn touches(s: &Step, f: &mut dyn FnMut(Loc, Touch)) {
    uses(s, &mut |v| if let Val::Copy(p) | Val::Move(p) = v { f(p.local, Touch::Use) });
    match s {
        Step::Set(_, Rv::Ref(_, q) | Rv::Raw(_, q) | Rv::Len(q) | Rv::Discr(q)) => f(q.local, Touch::Use),
        Step::Bound(_, p) => f(p.local, Touch::Use),
        Step::Drop(p) => f(p.local, Touch::Drop),
        Step::Dead(l) => f(*l, Touch::Def),
        _ => {}
    }
    if let Step::Set(p, _) | Step::Call(p, ..) = s {
        if p.path.is_empty() {
            f(p.local, Touch::Def);
        } else if p.path.iter().any(|x| x.0 == Pj::Deref) {
            f(p.local, Touch::Use);
        }
    }
}

struct Loans<'a, 'b, 'c> {
    c: &'c mut Check<'a, 'b>,
    live: Vec<Option<Vec<Vec<u64>>>>,
    /// What is still needed at the end of each block. Each local with lifetimes has two bits: that it's used later, and that
    /// it's dropped later.
    after: Vec<Vec<u64>>,
    /// What can't have a value at the start of each block, by the second of those bits. Nothing happens there when it's dropped.
    gone: Vec<Vec<u64>>,
    bits: Vec<u32>,
    words: usize,
}
const NONE: u32 = u32::MAX;
/// The second bit of each two.
const DROPS: u64 = 0xaaaa_aaaa_aaaa_aaaa;

/// `drops` has for each local the lifetimes that it looks at when it's dropped.
pub fn borrows(c: &mut Check, drops: Vec<Vec<u32>>) {
    if !c.loans.is_empty() {
        Loans { c, live: vec![], after: vec![], gone: vec![], bits: vec![], words: 0 }.check(drops);
    }
}
impl Loans<'_, '_, '_> {
    /// What is needed before a step, from what is needed after it.
    fn before(&self, s: &Step, live: &mut [u64]) {
        let mut on = [NONE; 8];
        let mut more = vec![];
        let mut n = 0;
        touches(s, &mut |l, t| {
            let b = self.bits[l as usize];
            if b == NONE {
                return;
            }
            match t {
                Touch::Def => {
                    live[b as usize / 64] &= !(3 << (b % 64));
                }
                Touch::Use | Touch::Drop => {
                    let b = b + (t == Touch::Drop) as u32;
                    if n < 8 {
                        on[n] = b;
                        n += 1;
                    } else {
                        more.push(b);
                    }
                }
            }
        });
        for b in on[..n].iter().chain(&more) {
            live[*b as usize / 64] |= 1 << (b % 64);
        }
    }
    fn liveness(&mut self) {
        let n = self.c.b.blocks.len();
        let mut k = 0;
        self.bits = self.c.tys.iter().map(|t| {
            if self.c.look.lives_in(*t).is_empty() {
                return NONE;
            }
            k += 2;
            k - 2
        }).collect();
        self.words = (k as usize).div_ceil(64);
        self.after = vec![vec![0; self.words]; n];
        self.live = vec![None; n];
        let mut into: Vec<Vec<u32>> = vec![vec![]; n];
        for (i, b) in self.c.b.blocks.iter().enumerate() {
            b.end.each(|t| into[t as usize].push(i as u32));
        }
        let mut todo: Vec<u32> = (0..n as u32).collect();
        let mut queued = vec![true; n];
        while let Some(i) = todo.pop() {
            queued[i as usize] = false;
            let live = self.at_start(i as usize);
            for p in &into[i as usize] {
                let mut new = false;
                for (a, b) in self.after[*p as usize].iter_mut().zip(&live) {
                    new |= *b & !*a != 0;
                    *a |= b;
                }
                if new && !std::mem::replace(&mut queued[*p as usize], true) {
                    todo.push(*p);
                }
            }
        }
    }
    /// Whether locals still have a value after a step.
    fn moved(&self, s: &Step, gone: &mut [u64]) {
        let mut put = |l: Loc, is: bool| {
            let b = self.bits[l as usize];
            if b != NONE {
                let (w, m) = ((b + 1) as usize / 64, 1 << ((b + 1) % 64));
                gone[w] = if is { gone[w] | m } else { gone[w] & !m };
            }
        };
        uses(s, &mut |v| if let Val::Move(p) = v { if p.path.is_empty() { put(p.local, true) } });
        match s {
            Step::Set(p, _) | Step::Call(p, ..) => put(p.local, false),
            Step::Dead(l) => put(*l, true),
            Step::Drop(p) if p.path.is_empty() => put(p.local, true),
            _ => {}
        }
    }
    fn find_gone(&mut self) {
        let n = self.c.b.blocks.len();
        let mut all: Vec<Option<Vec<u64>>> = vec![None; n];
        let mut first = vec![!0; self.words];
        for l in 1..=self.c.b.params {
            let b = self.bits[l];
            if b != NONE {
                first[(b + 1) as usize / 64] &= !(1 << ((b + 1) % 64));
            }
        }
        all[0] = Some(first);
        let mut todo = vec![0u32];
        while let Some(i) = todo.pop() {
            let mut gone = all[i as usize].clone().unwrap();
            self.c.b.blocks[i as usize].steps.iter().for_each(|s| self.moved(&s.0, &mut gone));
            self.c.b.blocks[i as usize].end.each(|t| match &mut all[t as usize] {
                Some(old) => {
                    let mut new = false;
                    for (a, b) in old.iter_mut().zip(&gone) {
                        new |= *a & !*b != 0;
                        *a &= b;
                    }
                    if new && !todo.contains(&t) {
                        todo.push(t);
                    }
                }
                e => {
                    *e = Some(gone.clone());
                    todo.push(t);
                }
            });
        }
        self.gone = all.into_iter().map(|g| g.unwrap_or(vec![!0; self.words])).collect();
    }
    fn at_end(&self, i: usize) -> Vec<u64> {
        let mut live = self.after[i].clone();
        let b = &self.c.b.blocks[i];
        let used = match b.end {
            End::Switch(Val::Copy(p) | Val::Move(p), ..) => p.local,
            End::Return => 0,
            _ => return live,
        };
        let b = self.bits[used as usize];
        if b != NONE {
            live[b as usize / 64] |= 1 << (b % 64);
        }
        live
    }
    fn at_start(&self, i: usize) -> Vec<u64> {
        let mut live = self.at_end(i);
        for (s, _) in self.c.b.blocks[i].steps.iter().rev() {
            self.before(s, &mut live);
        }
        live
    }
    /// What is needed before each step of a block, and before its end.
    fn all_live(&mut self, i: usize) {
        if self.live[i].is_none() {
            let mut live = self.at_end(i);
            let mut all = vec![live.clone()];
            for (s, _) in self.c.b.blocks[i].steps.iter().rev() {
                self.before(s, &mut live);
                all.push(live.clone());
            }
            all.reverse();
            let mut gone = self.gone[i].clone();
            for (k, live) in all.iter_mut().enumerate() {
                live.iter_mut().zip(&gone).for_each(|(l, g)| *l &= !(g & DROPS));
                if let Some((s, _)) = self.c.b.blocks[i].steps.get(k) {
                    self.moved(s, &mut gone);
                }
            }
            self.live[i] = Some(all);
        }
    }

    // ---- Borrows ----

    fn check(&mut self, drops: Vec<Vec<u32>>) {
        self.liveness();
        self.find_gone();
        // Which locals have each lifetime in them.
        let mut with: Vec<Vec<u32>> = vec![vec![]; self.c.look.rules.len()];
        for (l, drops) in drops.into_iter().enumerate().filter(|x| self.bits[x.0] != NONE) {
            let b = self.bits[l];
            self.c.look.lives_in(self.c.tys[l]).into_iter().for_each(|n| with[n as usize].push(b));
            drops.into_iter().for_each(|n| with[n as usize].push(b + 1));
        }
        let loans = std::mem::take(&mut self.c.loans);
        for l in &loans {
            self.loan(l, &with, &loans);
        }
    }
    fn loan(&mut self, l: &Loan, with: &[Vec<u32>], all: &[Loan]) {
        let mut needs = vec![0u64; self.words];
        let mut forever = false;
        for (n, _) in self.c.look.rules.reach(l.life) {
            forever |= self.c.look.rules.is(n) != Is::Open;
            if let Some(w) = with.get(n as usize) {
                w.iter().for_each(|b| needs[*b as usize / 64] |= 1 << (b % 64));
            }
        }
        let b = self.c.b;
        // Once it isn't waiting any more, that is so for the rest of the way.
        let mut seen = vec![[false; 2]; b.blocks.len()];
        let mut todo = vec![(l.at.0, l.at.1 + 1, l.waits.is_some())];
        'next: while let Some((i, from, mut waits)) = todo.pop() {
            self.all_live(i);
            let steps = &b.blocks[i].steps;
            for k in from..=steps.len() {
                let needed = forever || self.live[i].as_ref().unwrap()[k].iter().zip(&needs).any(|(a, b)| a & b != 0);
                if !needed {
                    continue 'next;
                }
                let Some((s, at)) = steps.get(k) else { break };
                let mut bad = None;
                self.does(s, &mut |p, reach, does| {
                    if bad.is_none() && self.clash(l, waits, p, reach, does) {
                        bad = Some(does);
                    }
                });
                // The call that a borrow waited for.
                if let (None, Step::Call(_, _, args)) = (bad, s) {
                    for v in args.iter() {
                        if let Val::Move(p) = v {
                            waits &= l.waits != Some(p.local);
                            if let Some(o) = all.iter().find(|o| o.waits == Some(p.local) && p.path.is_empty() && !std::ptr::eq(*o, l)) {
                                if self.overlap(l.place, o.place, Reach::Deep) {
                                    bad = Some(Does::Borrow(true));
                                }
                            }
                        }
                    }
                }
                if let Some(does) = bad {
                    return self.say(l, does, *at);
                }
                if let Step::Set(p, _) | Step::Call(p, ..) = s {
                    if l.place.starts_with(*p) {
                        continue 'next;
                    }
                }
                if matches!(s, Step::Dead(d) if *d == l.place.local) {
                    continue 'next;
                }
            }
            match b.blocks[i].end {
                End::Switch(Val::Copy(p) | Val::Move(p), ..) => {
                    if self.clash(l, waits, p, Reach::Deep, Does::Read) {
                        return self.say(l, Does::Read, b.blocks[i].span);
                    }
                }
                End::Return => {
                    if l.place.path.iter().all(|x| x.0 != Pj::Deref) && !b.stay.contains(&l.place.local) {
                        return self.say(l, Does::End, l.span);
                    }
                }
                _ => {}
            }
            b.blocks[i].end.each(|t| {
                if !std::mem::replace(&mut seen[t as usize][waits as usize], true) {
                    todo.push((t as usize, 0, waits));
                }
            });
        }
    }
    /// What a step does with places, in order.
    fn does(&self, s: &Step, f: &mut dyn FnMut(Place, Reach, Does)) {
        uses(s, &mut |v| match v {
            Val::Copy(p) => f(*p, Reach::Deep, Does::Read),
            Val::Move(p) => f(*p, Reach::Deep, Does::Move),
            _ => {}
        });
        match s {
            Step::Set(p, r) => {
                match r {
                    Rv::Ref(m, q) => {
                        f(*q, Reach::Deep, Does::Borrow(*m && !self.c.waits(*p, *m)));
                    }
                    Rv::Raw(m, q) => f(*q, Reach::Deep, Does::Borrow(*m)),
                    Rv::Len(q) | Rv::Discr(q) => f(*q, Reach::Shallow, Does::Read),
                    _ => {}
                }
                f(*p, Reach::Shallow, Does::Assign);
            }
            Step::Call(p, ..) => f(*p, Reach::Shallow, Does::Assign),
            Step::Drop(p) => f(*p, Reach::Drop, Does::Drop),
            Step::Free(p) => f(*p, Reach::Shallow, Does::End),
            Step::Dead(l) => f(Place::of(*l), Reach::Shallow, Does::End),
            Step::Bound(_, p) => f(*p, Reach::Shallow, Does::Read),
        }
    }
    fn clash(&self, l: &Loan, waits: bool, p: Place, reach: Reach, does: Does) -> bool {
        // Until the call that it's for, others can still look at what is borrowed.
        if p.local != l.place.local || (!l.mutable || waits) && matches!(does, Does::Read | Does::Borrow(false)) {
            return false;
        }
        self.overlap(l.place, p, reach)
    }
    /// Whether doing something with a place, as far as that reaches, does it with what is borrowed.
    fn overlap(&self, lent: Place, p: Place, reach: Reach) -> bool {
        if lent.local != p.local {
            return false;
        }
        let ty = |i: usize| if i == 0 { self.c.b.vars[lent.local as usize].ty } else { lent.path[i - 1].1 };
        for (i, (a, _)) in lent.path.iter().enumerate() {
            let Some((b, _)) = p.path.get(i) else {
                // The borrowed place is further inside.
                match (*a, *ty(i)) {
                    (Pj::Deref, _) if reach == Reach::Shallow => return false,
                    (Pj::Deref, Kind::Ref(false, _) | Kind::Ptr(..)) => return false,
                    (Pj::Deref, Kind::Ref(true, _)) if reach == Reach::Drop => return false,
                    _ => continue,
                }
            };
            match (*a, *b) {
                (a, b) if a == b => {}
                (Pj::Field(_), Pj::Field(_)) => {
                    let t = if let Some((Pj::Variant(_), _)) = i.checked_sub(1).map(|i| lent.path[i]) { return false } else { ty(i) };
                    if !matches!(*t, Kind::Adt(a, _) if self.c.look.names.adt(a).union) {
                        return false;
                    }
                    return true;
                }
                (Pj::Variant(_), Pj::Variant(_)) => return false,
                (Pj::Nth(_), Pj::Nth(_)) | (Pj::Last(_), Pj::Last(_)) => return false,
                (Pj::Nth(n), Pj::Cut(from, _)) | (Pj::Cut(from, _), Pj::Nth(n)) if n < from => return false,
                (Pj::Last(n), Pj::Cut(_, to)) | (Pj::Cut(_, to), Pj::Last(n)) if n <= to => return false,
                (Pj::Cut(..), _) | (_, Pj::Cut(..)) => return true,
                _ => {}
            }
        }
        true
    }
    fn say(&self, l: &Loan, does: Does, at: Span) {
        let var = &self.c.b.vars[l.place.local as usize];
        let name = var.name.map_or("this value".to_string(), |n| format!("`{n}`"));
        let how = if l.mutable { "borrowed to be changed" } else { "borrowed" };
        let what = match does {
            Does::End | Does::Drop if var.name.is_none() => return error(l.span, "what is borrowed here is gone at the end of the statement, but it's still needed after that: keep it in a variable"),
            Does::End | Does::Drop => return error(l.span, format!("{name} doesn't last as long as this borrow of it is needed")),
            Does::Read => "looked at",
            Does::Assign => "changed",
            Does::Move => "given away",
            Does::Borrow(true) => "borrowed to be changed",
            Does::Borrow(false) => "borrowed",
        };
        error(at, format!("{name} can't be {what} here, because it's {how} at {} and that is needed later", l.span));
    }
}

/// The lifetimes that a value looks at when it's dropped.
pub fn dropped(look: &mut Look, t: Ty) -> Vec<u32> {
    fn inside(look: &mut Look, t: Ty, seen: &mut Vec<Ty>, out: &mut Vec<u32>) {
        if !matters(look.names, t) || seen.contains(&t) {
            return;
        }
        seen.push(t);
        match *t {
            Kind::In(_, r) if matches!(*r, Kind::Ref(..)) => {}
            // It can be anything that lasts so long, and look at it.
            Kind::In(..) | Kind::Opaque(..) | Kind::Proj(..) => out.extend(look.lives_in(t)),
            Kind::Tuple(l) => l.iter().for_each(|t| inside(look, *t, seen, out)),
            Kind::Slice(x) | Kind::Array(x, _) => inside(look, x, seen, out),
            Kind::Closure(c, args) => {
                let c = closed(c);
                c.held.iter().for_each(|t| inside(look, t.put(args, c.types), seen, out));
            }
            Kind::Adt(a, args) => {
                let it = look.names.adt(a);
                let n = it.contract.bounds.types;
                match (it.is, it.drops) {
                    (Special::Kept, _) => return,
                    (Special::Box, _) => return inside(look, args[0], seen, out),
                    (_, Drops::Yes) => return out.extend(look.lives_in(t)),
                    (_, Drops::Blind) => {
                        args[n..].iter().for_each(|l| out.extend(look.lives_in(*l)));
                        args[..n].iter().for_each(|t| inside(look, *t, seen, out));
                    }
                    (_, Drops::No) => {}
                }
                for f in it.fields.iter().flatten() {
                    let f = look.norm(f.put(args, n));
                    inside(look, f, seen, out);
                }
            }
            _ => {}
        }
    }
    let mut out = vec![];
    inside(look, t, &mut vec![], &mut out);
    out
}
