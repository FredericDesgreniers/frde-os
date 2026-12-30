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
    /// What was found out about it: that changes with it, and with all that leads to it, also through a reference. Of a list
    /// that is only how many there are, and that is with what leads to it.
    Known,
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
    pub until: Until,
    pub at: (usize, usize),
    pub span: Span,
}
/// How long it's needed.
#[derive(Clone, Copy)]
pub enum Until {
    /// While something with this lifetime is.
    Lasts(u32),
    /// Until the last use of this local. Nobody has a reference then, but what was found out about the place is counted on.
    Used(Loc),
}
#[derive(Clone, Copy, PartialEq)]
pub enum Touch {
    Use,
    Drop,
    Def,
}
fn indexes(p: Place, f: &mut dyn FnMut(Loc, Touch)) {
    p.path.iter().for_each(|x| if let Pj::CheckedIndex(l) = x.0 { f(l, Touch::Use) });
}
fn used(v: &Val, f: &mut dyn FnMut(Loc, Touch)) {
    if let Val::Copy(p) | Val::Move(p) = v {
        f(p.local, Touch::Use);
        indexes(*p, f);
    }
}
/// For each local that a step uses, needs only to drop, or gives a value.
pub fn touches(s: &Step, f: &mut dyn FnMut(Loc, Touch)) {
    each_value_used(s, &mut |v| used(v, f));
    match s {
        Step::Set(_, Rv::Ref(_, q) | Rv::Raw(_, q) | Rv::Len(q) | Rv::VariantIndex(q)) => used(&Val::Copy(*q), f),
        Step::CheckIndex { list: p, .. } => used(&Val::Copy(*p), f),
        Step::KeepFixed { place: p, while_used: l } => {
            f(*l, Touch::Use);
            used(&Val::Copy(*p), f)
        }
        Step::Drop(p) => {
            indexes(*p, f);
            f(p.local, Touch::Drop)
        }
        Step::Dead(l) => f(*l, Touch::Def),
        _ => {}
    }
    if let Step::Set(p, _) | Step::Call(p, ..) = s {
        indexes(*p, f);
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
        let mut until = vec![false; self.c.tys.len()];
        self.c.loans.iter().for_each(|l| if let Until::Used(l) = l.until { until[l as usize] = true });
        self.bits = self.c.tys.iter().zip(until).map(|(t, until)| {
            if !until && self.c.look.lives_in(*t).is_empty() {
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
        each_value_used(s, &mut |v| if let Val::Move(p) = v { if p.path.is_empty() { put(p.local, true) } });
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
        let mut on = |l: Loc, _| {
            let b = self.bits[l as usize];
            if b != NONE {
                live[b as usize / 64] |= 1 << (b % 64);
            }
        };
        match &b.end {
            End::Switch(v, ..) => used(v, &mut on),
            End::Return => on(0, Touch::Use),
            _ => {}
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
        let mut on = |b: u32| needs[b as usize / 64] |= 1 << (b % 64);
        match l.until {
            Until::Used(u) => on(self.bits[u as usize]),
            Until::Lasts(life) => for (n, _) in self.c.look.rules.reach(life) {
                forever |= self.c.look.rules.is(n) != Is::Open;
                with.get(n as usize).into_iter().flatten().for_each(|b| on(*b));
            },
        }
        // What was found out is used by a step before that changes anything.
        let known = matches!(l.until, Until::Used(_)) as usize;
        let b = self.c.b;
        // Once it isn't waiting any more, that is so for the rest of the way.
        let mut seen = vec![[false; 2]; b.blocks.len()];
        let mut todo = vec![(l.at.0, l.at.1 + 1, l.waits.is_some())];
        'next: while let Some((i, from, mut waits)) = todo.pop() {
            self.all_live(i);
            let steps = &b.blocks[i].steps;
            for k in from..=steps.len() {
                let needed = forever || self.live[i].as_ref().unwrap()[(k + known).min(steps.len())].iter().zip(&needs).any(|(a, b)| a & b != 0);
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
                                if self.overlap(l.place, o.place, if known > 0 { Reach::Known } else { Reach::Deep }) {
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
                    if l.place.path.iter().all(|x| x.0 != Pj::Deref) && !b.outlive_the_const.contains(&l.place.local) {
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
        // How many there are in a list is with the pointer to it, and nothing that is done to its elements changes that.
        fn count(list: Place, f: &mut dyn FnMut(Place, Reach, Does)) {
            if let Some(i) = list.path.iter().rposition(|x| x.0 == Pj::Deref) {
                f(Place { local: list.local, path: &list.path[..i] }, Reach::Shallow, Does::Read);
            }
        }
        each_value_used(s, &mut |v| match v {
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
                    Rv::VariantIndex(q) => f(*q, Reach::Shallow, Does::Read),
                    Rv::Len(q) => count(*q, f),
                    _ => {}
                }
                f(*p, Reach::Shallow, Does::Assign);
            }
            Step::Call(p, ..) => f(*p, Reach::Shallow, Does::Assign),
            Step::Drop(p) => f(*p, Reach::Drop, Does::Drop),
            // What is still in the box goes with it.
            Step::FreeEmptiedBox(p) => f(*p, Reach::Drop, Does::End),
            Step::Dead(l) => f(Place::of(*l), Reach::Shallow, Does::End),
            Step::CheckIndex { list: p, .. } => count(*p, f),
            Step::KeepFixed { .. } => {}
        }
    }
    fn clash(&self, l: &Loan, waits: bool, p: Place, reach: Reach, does: Does) -> bool {
        // Until the call that it's for, others can still look at what is borrowed.
        if p.local != l.place.local || (!l.mutable || waits) && matches!(does, Does::Read | Does::Borrow(false)) {
            return false;
        }
        self.overlap(l.place, p, if let Until::Used(_) = l.until { Reach::Known } else { reach })
    }
    /// Whether doing something with a place, as far as that reaches, does it with what is borrowed.
    fn overlap(&self, lent: Place, p: Place, reach: Reach) -> bool {
        if lent.local != p.local {
            return false;
        }
        let ty = |i: usize| if i == 0 { self.c.b.vars[lent.local as usize].ty } else { lent.path[i - 1].1 };
        for (i, (a, _)) in lent.path.iter().enumerate() {
            if reach == Reach::Drop && i >= p.path.len() && dropping(self.c.look.names, ty(i)).runs {
                return true;
            }
            let Some((b, _)) = p.path.get(i) else {
                // The borrowed place is further inside.
                match (*a, *ty(i)) {
                    _ if reach == Reach::Known => return true,
                    (Pj::Deref, _) if reach == Reach::Shallow => return false,
                    (Pj::Deref, Kind::Ref(false, _) | Kind::Ptr(..)) => return false,
                    (Pj::Deref, Kind::Ref(true, _)) if reach == Reach::Drop => return false,
                    _ => continue,
                }
            };
            match (*a, *b) {
                (Pj::CheckedIndex(_) | Pj::Nth { .. } | Pj::NthLastOfSlice { .. } | Pj::Rest { .. }, _) => match a.overlap_in_one_list(*b, array_len(ty(i))) {
                    Overlap::Never => return false,
                    // From here on they aren't counted in the same way.
                    Overlap::Maybe if matches!(a, Pj::Rest { .. }) || matches!(b, Pj::Rest { .. }) => return true,
                    Overlap::Same | Overlap::Maybe => {}
                },
                (a, b) if a == b => {}
                (Pj::Field(_), Pj::Field(_)) => {
                    let t = if let Some((Pj::AsVariant(_), _)) = i.checked_sub(1).map(|i| lent.path[i]) { return false } else { ty(i) };
                    if !matches!(*t, Kind::Adt(a, _) if self.c.look.names.adt(a).union) {
                        return false;
                    }
                    return true;
                }
                (Pj::AsVariant(_), Pj::AsVariant(_)) => return false,
                // Of the same place these can only be the same, so nobody knows what this is.
                (Pj::Deref | Pj::Field(_) | Pj::AsVariant(_), _) => return true,
            }
        }
        reach != Reach::Known || !matches!(*ty(lent.path.len()), Kind::Slice(_))
    }
    fn say(&self, l: &Loan, does: Does, at: Span) {
        let var = &self.c.b.vars[l.place.local as usize];
        let name = var.name.map_or("this value".to_string(), |n| format!("`{n}`"));
        let how = if l.mutable { "borrowed to be changed" } else { "borrowed" };
        let what = match does {
            // Of that, only what was there before the change goes away.
            Does::End | Does::Drop if matches!(l.until, Until::Used(_)) => "changed",
            Does::End | Does::Drop if var.name.is_none() => return error(l.span, "what is borrowed here is gone at the end of the statement, but it's still needed after that: keep it in a variable"),
            Does::End | Does::Drop => return error(l.span, format!("{name} doesn't last as long as this borrow of it is needed")),
            Does::Read => "looked at",
            Does::Assign => "changed",
            Does::Move => "given away",
            Does::Borrow(true) => "borrowed to be changed",
            Does::Borrow(false) => "borrowed",
        };
        error(at, match l.until {
            Until::Used(_) => format!("{name} can't be {what} here, because it was looked at, at {}, and what was found there is counted on later", l.span),
            Until::Lasts(_) => format!("{name} can't be {what} here, because it's {how} at {} and that is needed later", l.span),
        });
    }
}

/// What dropping a value of a type does. Nothing else says so: which lifetimes it needs then (`dropped`) and what of the borrowed
/// it touches (`overlap`) both come from here.
struct Dropping {
    /// Code of its own runs. That can read and change all that the value has, and what that leads to.
    runs: bool,
    /// What that code can look at, but for what it promises not to. Those lifetimes have to be there still.
    sees: Vec<Ty>,
    /// What is dropped with it. A box gives back its memory after that.
    inside: Vec<Ty>,
}
fn dropping(names: &dyn Names, t: Ty) -> Dropping {
    let only = |inside: Vec<Ty>| Dropping { runs: false, sees: vec![], inside };
    let any = || Dropping { runs: true, sees: vec![t], inside: vec![] };
    match *t {
        Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Str | Kind::Never | Kind::Const(_) | Kind::At(_) | Kind::Infer(_) | Kind::Error => only(vec![]),
        // What is behind these belongs to someone else.
        Kind::Ref(..) | Kind::Ptr(..) | Kind::Fn(..) | Kind::FnDef(..) => only(vec![]),
        Kind::In(_, r) if matches!(*r, Kind::Ref(..)) => only(vec![]),
        // It can be anything that lasts so long.
        Kind::In(..) | Kind::Dyn(_) | Kind::Param(..) | Kind::Proj(..) | Kind::Opaque(..) => any(),
        Kind::Tuple(l) => only(l.to_vec()),
        Kind::Slice(x) | Kind::Array(x, _) => only(vec![x]),
        Kind::Closure(c, args) => {
            let c = closed(c);
            only(c.held.iter().map(|t| t.put(args, c.types)).collect())
        }
        Kind::Adt(a, args) => {
            let it = names.adt(a);
            let n = it.contract.bounds.types;
            let mut inside: Vec<Ty> = it.fields.iter().flatten().map(|f| f.put(args, n)).collect();
            match (it.is, it.drops) {
                (Special::Kept, _) => only(vec![]),
                (Special::Box, _) => only(vec![args[0]]),
                (_, Drops::Yes) => any(),
                (_, Drops::Blind) => {
                    inside.extend(&args[..n]);
                    Dropping { runs: true, sees: args[n..].to_vec(), inside }
                }
                // Nobody knows what is in a union.
                (_, Drops::No) => only(if it.union { vec![] } else { inside }),
            }
        }
    }
}
/// The lifetimes that a value looks at when it's dropped.
pub fn dropped(look: &mut Look, t: Ty) -> Vec<u32> {
    fn inside(look: &mut Look, t: Ty, seen: &mut Vec<Ty>, out: &mut Vec<u32>) {
        if !matters(look.names, t) || seen.contains(&t) {
            return;
        }
        seen.push(t);
        let it = dropping(look.names, t);
        it.sees.iter().for_each(|t| out.extend(look.lives_in(*t)));
        for t in it.inside {
            let t = look.norm(t);
            inside(look, t, seen, out);
        }
    }
    let mut out = vec![];
    inside(look, t, &mut vec![], &mut out);
    out
}
