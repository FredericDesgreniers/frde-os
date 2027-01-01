use crate::{body::*, relate::*, solve::*, *};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Reach {
    OnlyItself,
    AlsoWhatItLeadsTo,
    WhatGoesWithIt,
    WhatWasFoundOut,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Does {
    Read,
    Move,
    Assign,
    Borrow(bool),
    Drop,
    Gone,
}
pub struct Loan {
    pub place: Place,
    pub mutable: bool,
    pub waits_for_call_with: Option<Loc>,
    pub until: Until,
    pub at: (usize, usize),
    pub span: Span,
}
#[derive(Clone, Copy)]
pub enum Until {
    LifeEnds(u32),
    LastUseOf(Loc),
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
    needed_before_each_step: Vec<Option<Vec<Vec<u64>>>>,
    needed_after: Vec<Vec<u64>>,
    without_value_at_start: Vec<Vec<u64>>,
    bits: Vec<u32>,
    words: usize,
}
const NONE: u32 = u32::MAX;
const BITS_PER_LOCAL: u32 = 2;
const BOTH_BITS: u64 = 3;
const DROPPED_LATER: u32 = 1;
const ALL_DROPPED_LATER: u64 = 0xaaaa_aaaa_aaaa_aaaa;

pub fn check_borrows(c: &mut Check, lives_when_dropped: Vec<Vec<u32>>) {
    if !c.loans.is_empty() {
        Loans { c, needed_before_each_step: vec![], needed_after: vec![], without_value_at_start: vec![], bits: vec![], words: 0 }.check(lives_when_dropped);
    }
}
impl Loans<'_, '_, '_> {
    fn needed_before(&self, s: &Step, live: &mut [u64]) {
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
                    live[b as usize / 64] &= !(BOTH_BITS << (b % 64));
                }
                Touch::Use | Touch::Drop => {
                    let b = if t == Touch::Drop { b + DROPPED_LATER } else { b };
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
        let mut until = vec![false; self.c.types_with_lives.len()];
        self.c.loans.iter().for_each(|l| if let Until::LastUseOf(l) = l.until { until[l as usize] = true });
        self.bits = self.c.types_with_lives.iter().zip(until).map(|(t, until)| {
            if !until && self.c.look.lives_a_borrow_can_be_in(*t).is_empty() {
                return NONE;
            }
            k += BITS_PER_LOCAL;
            k - BITS_PER_LOCAL
        }).collect();
        self.words = (k as usize).div_ceil(64);
        self.needed_after = vec![vec![0; self.words]; n];
        self.needed_before_each_step = vec![None; n];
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
                for (a, b) in self.needed_after[*p as usize].iter_mut().zip(&live) {
                    new |= *b & !*a != 0;
                    *a |= b;
                }
                if new && !std::mem::replace(&mut queued[*p as usize], true) {
                    todo.push(*p);
                }
            }
        }
    }
    fn update_without_value(&self, s: &Step, gone: &mut [u64]) {
        let mut put = |l: Loc, is: bool| {
            let b = self.bits[l as usize];
            if b != NONE {
                let (w, m) = ((b + DROPPED_LATER) as usize / 64, 1 << ((b + DROPPED_LATER) % 64));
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
    fn find_without_value(&mut self) {
        let n = self.c.b.blocks.len();
        let mut all: Vec<Option<Vec<u64>>> = vec![None; n];
        let mut first = vec![!0; self.words];
        for l in 1..=self.c.b.params {
            let b = self.bits[l];
            if b != NONE {
                first[(b + DROPPED_LATER) as usize / 64] &= !(1 << ((b + DROPPED_LATER) % 64));
            }
        }
        all[0] = Some(first);
        let mut todo = vec![0u32];
        while let Some(i) = todo.pop() {
            let mut gone = all[i as usize].clone().unwrap();
            self.c.b.blocks[i as usize].steps.iter().for_each(|s| self.update_without_value(&s.0, &mut gone));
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
        self.without_value_at_start = all.into_iter().map(|g| g.unwrap_or(vec![!0; self.words])).collect();
    }
    fn at_end(&self, i: usize) -> Vec<u64> {
        let mut live = self.needed_after[i].clone();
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
            self.needed_before(s, &mut live);
        }
        live
    }
    fn find_needed_in_block(&mut self, i: usize) {
        if self.needed_before_each_step[i].is_none() {
            let mut live = self.at_end(i);
            let mut all = vec![live.clone()];
            for (s, _) in self.c.b.blocks[i].steps.iter().rev() {
                self.needed_before(s, &mut live);
                all.push(live.clone());
            }
            all.reverse();
            let mut gone = self.without_value_at_start[i].clone();
            for (k, live) in all.iter_mut().enumerate() {
                live.iter_mut().zip(&gone).for_each(|(l, g)| *l &= !(g & ALL_DROPPED_LATER));
                if let Some((s, _)) = self.c.b.blocks[i].steps.get(k) {
                    self.update_without_value(s, &mut gone);
                }
            }
            self.needed_before_each_step[i] = Some(all);
        }
    }

    fn check(&mut self, lives_when_dropped: Vec<Vec<u32>>) {
        self.liveness();
        self.find_without_value();
        let mut bits_by_life: Vec<Vec<u32>> = vec![vec![]; self.c.look.rules.len()];
        for (l, drops) in lives_when_dropped.into_iter().enumerate().filter(|x| self.bits[x.0] != NONE) {
            let b = self.bits[l];
            self.c.look.lives_a_borrow_can_be_in(self.c.types_with_lives[l]).into_iter().for_each(|n| bits_by_life[n as usize].push(b));
            drops.into_iter().for_each(|n| bits_by_life[n as usize].push(b + DROPPED_LATER));
        }
        let loans = std::mem::take(&mut self.c.loans);
        for l in &loans {
            self.loan(l, &bits_by_life, &loans);
        }
    }
    fn loan(&mut self, l: &Loan, bits_by_life: &[Vec<u32>], all: &[Loan]) {
        let mut needs = vec![0u64; self.words];
        let mut forever = false;
        let mut forever_as_static = false;
        let mut on = |b: u32| needs[b as usize / 64] |= 1 << (b % 64);
        match l.until {
            Until::LastUseOf(u) => on(self.bits[u as usize]),
            Until::LifeEnds(life) => for (n, _) in self.c.look.rules.all_to_outlive(life) {
                forever |= self.c.look.rules.is(n) != Is::ToFind;
                forever_as_static |= self.c.look.rules.is(n) == Is::Forever;
                bits_by_life.get(n as usize).into_iter().flatten().for_each(|b| on(*b));
            },
        }
        let names = self.c.look.names;
        let outlives_its_function = forever_as_static && names.memory_stays_while_someone_can_reach_it();
        let is_in_the_local_or_a_box_of_it = || {
            let types = std::iter::once(self.c.b.vars[l.place.local as usize].ty).chain(l.place.path.iter().map(|x| x.1));
            l.place.path.iter().zip(types).all(|(x, of)| x.0 != Pj::Deref || matches!(*of, Kind::Adt(a, _) if a == names.boxed()))
        };
        if outlives_its_function && is_in_the_local_or_a_box_of_it() {
            self.c.is_lent_forever(l.place.local);
        }
        // WHY: what was found out is used by a step before that changes anything.
        let one_step_later = matches!(l.until, Until::LastUseOf(_)) as usize;
        let b = self.c.b;
        let mut seen_by_waiting = vec![[false; 2]; b.blocks.len()];
        let mut todo = vec![(l.at.0, l.at.1 + 1, l.waits_for_call_with.is_some())];
        'next: while let Some((i, from, mut waits)) = todo.pop() {
            self.find_needed_in_block(i);
            let steps = &b.blocks[i].steps;
            for k in from..=steps.len() {
                let needed = forever || self.needed_before_each_step[i].as_ref().unwrap()[(k + one_step_later).min(steps.len())].iter().zip(&needs).any(|(a, b)| a & b != 0);
                if !needed {
                    continue 'next;
                }
                let Some((s, at)) = steps.get(k) else { break };
                let mut bad = None;
                let only_ends = match s {
                    _ if !outlives_its_function => false,
                    Step::Dead(_) => true,
                    Step::Drop(p) => !names.drop_can_be_seen(p.path.last().map_or(self.c.b.vars[p.local as usize].ty, |x| x.1)),
                    _ => false,
                };
                self.does(s, &mut |p, reach, does| {
                    if !only_ends && bad.is_none() && self.clash(l, waits, p, reach, does) {
                        bad = Some(does);
                    }
                });
                if let (None, Step::Call(_, _, args)) = (bad, s) {
                    for v in args.iter() {
                        if let Val::Move(p) = v {
                            waits &= l.waits_for_call_with != Some(p.local);
                            if let Some(o) = all.iter().find(|o| o.waits_for_call_with == Some(p.local) && p.path.is_empty() && !std::ptr::eq(*o, l)) {
                                if self.touches_what_is_lent(l.place, o.place, if one_step_later > 0 { Reach::WhatWasFoundOut } else { Reach::AlsoWhatItLeadsTo }) {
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
                    if self.clash(l, waits, p, Reach::AlsoWhatItLeadsTo, Does::Read) {
                        return self.say(l, Does::Read, b.blocks[i].span);
                    }
                }
                End::Return => {
                    if !outlives_its_function && l.place.path.iter().all(|x| x.0 != Pj::Deref) && !b.outlive_the_const.contains(&l.place.local) {
                        return self.say(l, Does::Gone, l.span);
                    }
                }
                _ => {}
            }
            b.blocks[i].end.each(|t| {
                if !std::mem::replace(&mut seen_by_waiting[t as usize][waits as usize], true) {
                    todo.push((t as usize, 0, waits));
                }
            });
        }
    }
    fn does(&self, s: &Step, f: &mut dyn FnMut(Place, Reach, Does)) {
        // WHY: how many there are in a list is with the pointer to it, and nothing that is done to its elements changes that.
        fn count(list: Place, f: &mut dyn FnMut(Place, Reach, Does)) {
            if let Some(i) = list.path.iter().rposition(|x| x.0 == Pj::Deref) {
                f(Place { local: list.local, path: &list.path[..i] }, Reach::OnlyItself, Does::Read);
            }
        }
        each_value_used(s, &mut |v| match v {
            Val::Copy(p) => f(*p, Reach::AlsoWhatItLeadsTo, Does::Read),
            Val::Move(p) => f(*p, Reach::AlsoWhatItLeadsTo, Does::Move),
            _ => {}
        });
        match s {
            Step::Set(p, r) => {
                match r {
                    Rv::Ref(m, q) => {
                        f(*q, Reach::AlsoWhatItLeadsTo, Does::Borrow(*m && !self.c.waits_for_its_call(*p, *m)));
                    }
                    Rv::Raw(m, q) => f(*q, Reach::AlsoWhatItLeadsTo, Does::Borrow(*m)),
                    Rv::VariantIndex(q) => f(*q, Reach::OnlyItself, Does::Read),
                    Rv::Len(q) => count(*q, f),
                    _ => {}
                }
                f(*p, Reach::OnlyItself, Does::Assign);
            }
            Step::Call(p, ..) => f(*p, Reach::OnlyItself, Does::Assign),
            Step::Drop(p) => f(*p, Reach::WhatGoesWithIt, Does::Drop),
            Step::FreeEmptiedBox(p) => f(*p, Reach::WhatGoesWithIt, Does::Gone),
            Step::Dead(l) => f(Place::of(*l), Reach::OnlyItself, Does::Gone),
            Step::CheckIndex { list: p, .. } => count(*p, f),
            Step::KeepFixed { .. } => {}
        }
    }
    fn clash(&self, l: &Loan, waits: bool, p: Place, reach: Reach, does: Does) -> bool {
        if p.local != l.place.local || (!l.mutable || waits) && matches!(does, Does::Read | Does::Borrow(false)) {
            return false;
        }
        self.touches_what_is_lent(l.place, p, if let Until::LastUseOf(_) = l.until { Reach::WhatWasFoundOut } else { reach })
    }
    fn touches_what_is_lent(&self, lent: Place, p: Place, reach: Reach) -> bool {
        if lent.local != p.local {
            return false;
        }
        let ty = |i: usize| if i == 0 { self.c.b.vars[lent.local as usize].ty } else { lent.path[i - 1].1 };
        for (i, (a, _)) in lent.path.iter().enumerate() {
            if reach == Reach::WhatGoesWithIt && i >= p.path.len() && dropping(self.c.look.names, ty(i)).runs_own_code {
                return true;
            }
            let Some((b, _)) = p.path.get(i) else {
                match (*a, *ty(i)) {
                    _ if reach == Reach::WhatWasFoundOut => return true,
                    (Pj::Deref, _) if reach == Reach::OnlyItself => return false,
                    (Pj::Deref, Kind::Ref(false, _) | Kind::Ptr(..)) => return false,
                    (Pj::Deref, Kind::Ref(true, _)) if reach == Reach::WhatGoesWithIt => return false,
                    _ => continue,
                }
            };
            match (*a, *b) {
                (Pj::CheckedIndex(_) | Pj::Nth { .. } | Pj::NthLastOfSlice { .. } | Pj::Rest { .. }, _) => match a.overlap_in_one_list(*b, array_len(ty(i))) {
                    Overlap::Never => return false,
                    // WHY: from here on they aren't counted in the same way.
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
                // WHY: the same place can only lead on in the same way, so nobody knows what this is.
                (Pj::Deref | Pj::Field(_) | Pj::AsVariant(_), _) => return true,
            }
        }
        // WHY: what was found out about a list is only how many there are, and that is with the pointer to it.
        reach != Reach::WhatWasFoundOut || !matches!(*ty(lent.path.len()), Kind::Slice(_))
    }
    fn say(&self, l: &Loan, does: Does, at: Span) {
        let var = &self.c.b.vars[l.place.local as usize];
        let name = var.name.map_or("this value".to_string(), |n| format!("`{n}`"));
        let how = if l.mutable { "borrowed to be changed" } else { "borrowed" };
        let what = match does {
            // WHY: of that, only what was there before the change goes away.
            Does::Gone | Does::Drop if matches!(l.until, Until::LastUseOf(_)) => "changed",
            Does::Gone | Does::Drop if var.name.is_none() => return error(l.span, "what is borrowed here is gone at the end of the statement, but it's still needed after that: keep it in a variable"),
            Does::Gone | Does::Drop => return error(l.span, format!("{name} doesn't last as long as this borrow of it is needed")),
            Does::Read => "looked at",
            Does::Assign => "changed",
            Does::Move => "given away",
            Does::Borrow(true) => "borrowed to be changed",
            Does::Borrow(false) => "borrowed",
        };
        error(at, match l.until {
            Until::LastUseOf(_) => format!("{name} can't be {what} here, because it was looked at, at {}, and what was found there is counted on later", l.span),
            Until::LifeEnds(_) => format!("{name} can't be {what} here, because it's {how} at {} and that is needed later", l.span),
        });
    }
}

struct Dropping {
    runs_own_code: bool,
    looks_at: Vec<Ty>,
    drops_too: Vec<Ty>,
}
fn dropping(names: &dyn Names, t: Ty) -> Dropping {
    let only = |inside: Vec<Ty>| Dropping { runs_own_code: false, looks_at: vec![], drops_too: inside };
    let any = || Dropping { runs_own_code: true, looks_at: vec![t], drops_too: vec![] };
    match *t {
        Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Str | Kind::Never | Kind::Const(_) | Kind::At(_) | Kind::Infer(_) | Kind::Error => only(vec![]),
        Kind::Ref(..) | Kind::Ptr(..) | Kind::Fn(..) | Kind::FnDef(..) => only(vec![]),
        Kind::In(_, r) if matches!(*r, Kind::Ref(..)) => only(vec![]),
        Kind::In(..) | Kind::Dyn(_) | Kind::Param(..) | Kind::Proj(..) | Kind::Opaque(..) => any(),
        Kind::Tuple(l) => only(l.to_vec()),
        Kind::Slice(x) | Kind::Array(x, _) => only(vec![x]),
        Kind::Closure(c, args) => {
            let c = closed(c);
            only(c.held.iter().map(|t| t.put(args, c.type_count)).collect())
        }
        Kind::Adt(a, args) => {
            let it = names.adt(a);
            let n = it.contract.bounds.type_count;
            let mut inside: Vec<Ty> = it.fields.iter().flatten().map(|f| f.put(args, n)).collect();
            match (it.is, it.drops) {
                (Special::ManuallyDrop, _) => only(vec![]),
                (Special::Box, _) => only(vec![args[0]]),
                (_, Drops::ByOwnCode) => any(),
                (_, Drops::ByOwnCodeThatOnlyDropsItsParams) => {
                    inside.extend(&args[..n]);
                    Dropping { runs_own_code: true, looks_at: args[n..].to_vec(), drops_too: inside }
                }
                // WHY: nobody knows what is in a union.
                (_, Drops::OnlyItsFields) => only(if it.union { vec![] } else { inside }),
            }
        }
    }
}
pub fn lives_looked_at_when_dropped(look: &mut Look, t: Ty) -> Vec<u32> {
    fn inside(look: &mut Look, t: Ty, seen: &mut Vec<Ty>, out: &mut Vec<u32>) {
        if !lives_matter(look.names, t) || seen.contains(&t) {
            return;
        }
        seen.push(t);
        let it = dropping(look.names, t);
        it.looks_at.iter().for_each(|t| out.extend(look.lives_a_borrow_can_be_in(*t)));
        for t in it.drops_too {
            let t = look.norm(t);
            inside(look, t, seen, out);
        }
    }
    let mut out = vec![];
    inside(look, t, &mut vec![], &mut out);
    out
}
