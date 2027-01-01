use crate::{asm::*, outer, regs::*};
use frde_base::*;
use frde_ir::*;

type WhichCheck = u8;
pub struct Code {
    pub bytes: Vec<u8>,
    pub needs: Vec<(u32, Need)>,
    pub sites: Vec<(WhichCheck, Span)>,
    // WHY: this counts the address where it goes back to as well.
    pub stack: u32,
}
type Label = u32;
type NumberOfTheCheck = u32;
type Step = u32;
struct Emit<'a> {
    a: Asm,
    f: &'a Func,
    p: &'a Plan,
    // WHY: from the bottom of the frame, there is what goes to others, then these places of `unit` bytes, then the slots.
    spill_at: i32,
    unit: i32,
    slot_at: i32,
    frame: i32,
    saved: Vec<R>,
    sites: Vec<(WhichCheck, Span)>,
    ends_of_failed_checks: Vec<(Label, NumberOfTheCheck, Option<(V, V)>, Step)>,
    at: u32,
    left_the_flags_alone: bool,
    changed_the_flags_for_an_address: bool,
    nobody_asks_for_flags: bool,
    has_frame: bool,
    goes_on_there: bool,
}
#[derive(Clone, Copy, Debug)]
enum From {
    V(V),
    R(R),
    FrameOfTheCaller(i32),
}

pub(crate) fn go_past_empty_blocks(f: &mut Func, p: &mut Plan) {
    let mut to: Vec<Option<To>> = vec![None; f.blocks.len()];
    for b in &p.order {
        let x = &f.blocks[*b as usize];
        let own = p.start[*b as usize]..p.start[*b as usize] + 4 + x.all.len() as u32 * 2;
        if *b == 0 || p.frames_start.contains(b) || p.pieces_by_value_and_place.iter().any(|p| own.contains(&p.from)) || !x.all.iter().all(|i| p.fold[*i as usize]) {
            continue;
        }
        if let End::Goto(t) = &x.end {
            let still = f.blocks[t.b as usize].params.iter().zip(&t.args).all(|(q, a)| {
                p.loc[*q as usize] == Loc::No || !f.op(*a).has_no_block() && p.loc[*q as usize] == p.loc[in_whose_register(f, &p.fold, *a) as usize]
            });
            if still && t.b != *b {
                to[*b as usize] = Some(t.clone());
            }
        }
    }
    for b in &p.order {
        for t in f.blocks[*b as usize].end.targets_mut() {
            for _ in 0..9 {
                match &to[t.b as usize] {
                    Some(n) if t.args.is_empty() => *t = n.clone(),
                    _ => break,
                }
            }
        }
    }
    let mut used = vec![false; f.blocks.len()];
    used[0] = true;
    for b in &p.order {
        f.blocks[*b as usize].end.targets().for_each(|t| used[t.b as usize] = true);
    }
    p.order.retain(|b| used[*b as usize]);
}

pub(crate) fn loops_end_where_they_may_be_left(f: &Func, p: &mut Plan) {
    let n = p.order.len();
    let mut index = vec![NONE; f.blocks.len()];
    p.order.iter().enumerate().for_each(|(i, b)| index[*b as usize] = i as u32);
    for last in 1..n {
        let end = &f.blocks[p.order[last] as usize];
        let End::Goto(head) = &end.end else { continue };
        let first = index[head.b as usize] as usize;
        if end.cold || first == 0 || first >= last {
            continue;
        }
        let goes_back_from_elsewhere = (first..n).any(|k| k != last && f.blocks[p.order[k] as usize].end.targets().any(|t| t.b == head.b));
        if goes_back_from_elsewhere {
            continue;
        }
        let mut best: Option<(f32, bool, usize)> = None;
        let mut reached_from_later = first;
        for k in (first..last).rev() {
            let later = f.blocks[p.order[k + 1] as usize].end.targets().map(|t| index[t.b as usize] as usize).filter(|t| (first + 1..=k).contains(t)).min();
            reached_from_later = match (reached_from_later, later) { (r, None) => r, (r, Some(l)) if r == first => l, (r, Some(l)) => r.min(l) };
            let splits_a_loop_within = reached_from_later > first && reached_from_later <= k;
            let End::If(_, a, b) = &f.blocks[p.order[k] as usize].end else { continue };
            let (a, b) = (index[a.b as usize] as usize, index[b.b as usize] as usize);
            let out = if a == k + 1 { b } else if b == k + 1 { a } else { continue };
            if splits_a_loop_within || (first..=last).contains(&out) {
                continue;
            }
            let (often, goes_on_there) = (p.often[p.order[k + 1] as usize], out == last + 1);
            if best.is_none_or(|(o, g, _)| often < o || often == o && goes_on_there && !g) {
                best = Some((often, goes_on_there, k));
            }
        }
        if let Some((often, _, k)) = best {
            if often <= p.often[p.order[last] as usize] * 1.01 {
                p.order[first..=last].rotate_left(k + 1 - first);
                (first..=last).for_each(|i| index[p.order[i] as usize] = i as u32);
            }
        }
    }
}

pub fn emit(mut f: Func, me: Gid) -> Code {
    if crate::for_arm() {
        return crate::arm::emit(f);
    }
    frde_fast::many_at_a_time(&mut f);
    let mut p = plan(&mut f);
    #[cfg(feature = "sound")]
    if let Err(e) = crate::placed::check(&f, &p) {
        panic!("{}: {e}\n{f}", called(me));
    }
    go_past_empty_blocks(&mut f, &mut p);
    loops_end_where_they_may_be_left(&f, &mut p);
    let saved: Vec<R> = [RBX, RBP, 12, 13, 14, 15, RSI, RDI].into_iter().filter(|r| p.used >> r & 1 == 1 && (MAY_BE_CHANGED_BY_A_CALL >> r & 1 == 0 || f.abi == Abi::Efi && MAY_BE_CHANGED_BY_AN_EFI_CALL >> r & 1 == 0)).collect();
    // WHY: the registers for fractions that others under this ABI expect to stay.
    let floats: Vec<R> = if f.abi == Abi::Efi { (X + 6..X + 16).collect() } else { vec![] };
    let last_calls: Vec<Option<V>> = f.blocks.iter().map(|x| match &x.end {
        End::Return(l) if !p.lends_its_frame => call_that_is_last(&f, &x.all, l).map(|n| x.all[n]),
        _ => None,
    }).collect();
    let mut calls = false;
    let mut out = 0i32;
    for b in &p.order {
        for i in &f.blocks[*b as usize].all {
            calls |= matches!(f.op(*i), Op::Call(_) | Op::Special(..)) && last_calls[*b as usize] != Some(*i);
            if let Op::Call(c) = f.op(*i) {
                let c = &f.calls[c as usize];
                let n = args(c.abi, c.args.iter().map(|a| f.t(*a))).iter().filter_map(|l| if let Loc::S(s) = l { Some(*s as i32 + 1) } else { None }).max().unwrap_or(0);
                out = out.max(if c.abi == Abi::Efi { n.max(4) * 8 } else { n * 8 });
            }
        }
    }
    let spill_at = out;
    let unit = if f.all.iter().any(|i| i.t.is_many()) { 16 } else { 8 };
    let slot_at = (spill_at + (p.spills + p.spare) as i32 * unit + 15) & !15;
    let mut frame = slot_at + p.room as i32;
    let floats_at = (frame + 15) & !15;
    if !floats.is_empty() {
        frame = floats_at + floats.len() as i32 * 16;
    }
    // WHY: calls start with the stack at a multiple of 16, and this one came with 8 on top of it.
    let pushed = saved.len() as i32 * 8 + 8;
    if frame > 0 || calls {
        frame = ((frame + pushed + 15) & !15) - pushed;
    }
    let mut e = Emit { a: Asm { addresses_fit_in_31_bits: crate::ADDRESSES_FIT_IN_31_BITS.load(std::sync::atomic::Ordering::Relaxed), ..Asm::default() }, f: &f, p: &p, spill_at, unit, slot_at, frame, saved, sites: vec![], ends_of_failed_checks: vec![], at: 0, left_the_flags_alone: false, changed_the_flags_for_an_address: false, nobody_asks_for_flags: false, has_frame: true, goes_on_there: false };
    e.a.labels = vec![0; f.blocks.len()];
    if crate::EVERY_FUNCTION_MARKS_THAT_IT_WAS_ENTERED.load(std::sync::atomic::Ordering::Relaxed) {
        // WHY: this sets one byte to 1, which changes no register and no flag, so all that follows stays as it is.
        e.a.code.extend([0xc6, 5, 0, 0, 0, 0, 1]);
        e.a.needs.push((2, Need::MarkOfThisFunction));
    }
    let thunk = if f.abi == Abi::Interrupt { e.interrupt(me) } else { None };
    if p.frames_start.is_empty() {
        e.start_frame(true);
    }
    for (i, r) in floats.iter().enumerate() {
        e.a.store16(M::frame(floats_at + i as i32 * 16), *r);
    }
    let abi = if f.abi == Abi::Interrupt { Abi::Own } else { f.abi };
    let params = &f.blocks[0].params;
    let above = if p.frames_start.is_empty() { e.frame + e.saved.len() as i32 * 8 + 8 } else { 8 };
    let moves = params.iter().zip(args(abi, params.iter().map(|v| f.t(*v)))).map(|(v, l)| {
        let from = match l {
            Loc::R(r) => From::R(r),
            Loc::S(s) => From::FrameOfTheCaller(above + s as i32 * 8),
            _ => unreachable!(),
        };
        (p.loc[*v as usize], from, f.t(*v))
    }).collect();
    e.move_as_if_at_the_same_time(moves);
    let mut fetch: Vec<Piece> = p.pieces_by_value_and_place.iter().filter(|p| !p.made).copied().collect();
    fetch.sort_by_key(|p| p.from);
    for (n, b) in p.order.iter().enumerate() {
        e.a.label(*b);
        let next = p.order.get(n + 1).copied().unwrap_or(NONE);
        let x = &f.blocks[*b as usize];
        if p.frames_start.contains(b) {
            e.start_frame(frde_fast::may_return_from(&f, *b));
        }
        e.has_frame = !p.before_the_frame[*b as usize];
        let mut done = false;
        let start = p.start[*b as usize] + 2;
        for (k, i) in x.all.iter().enumerate() {
            e.at = start + k as u32 * 2;
            if p.fold[*i as usize] {
                continue;
            }
            let known = e.flags_still_compare();
            e.load_what_has_a_register_from_here(&fetch);
            e.say_whether_flags_still_compare(known);
            (e.changed_the_flags_for_an_address, e.left_the_flags_alone) = (false, false);
            e.goes_on_there = last_calls[*b as usize] == Some(*i);
            e.step(*i, x.all.get(k + 1).copied());
            if e.goes_on_there {
                break;
            }
            let leaves_them_alone = match f.op(*i) {
                Op::Load(..) | Op::VolatileLoad(_) | Op::Conv(..) | Op::SecondResult(_) => true,
                Op::Store(_, _, x) | Op::VolatileStore(_, x) => !p.fold[x as usize],
                Op::Bin(..) => e.left_the_flags_alone,
                _ => false,
            };
            e.say_whether_flags_still_compare(known && leaves_them_alone && !e.changed_the_flags_for_an_address);
            if let Op::Call(c) = f.op(*i) {
                done = f.calls[c as usize].never_returns;
            }
        }
        e.at = start + x.all.len() as u32 * 2;
        if last_calls[*b as usize].is_some() {
        } else if !done {
            e.load_what_has_a_register_from_here(&fetch);
            e.end(&x.end, next, &floats, floats_at);
        } else {
            // WHY: something has to be after the call, or it looks like it came from what is next.
            e.a.b(0x0f);
            e.a.b(0x0b);
        }
    }
    e.fails();
    e.a.finish_with_the_shortest_jumps(me);
    if let Some(n) = thunk {
        let len = e.a.labels[n as usize] as i32;
        for x in &mut e.a.needs {
            if let Need::Near(g, off @ -1, _) = &mut x.1 {
                if *g == me {
                    *off = len;
                }
            }
        }
    }
    Code { bytes: e.a.code, needs: e.a.needs, sites: e.sites, stack: (frame + pushed) as u32 }
}

impl Emit<'_> {

    fn loc(&self, v: V) -> Loc {
        self.p.at(self.f, v, self.at)
    }
    fn place_when_made(&self, v: V) -> Loc {
        self.p.made(v).map_or(self.p.loc[v as usize], Loc::R)
    }
    fn all_places_when_made(&self, v: V, from: From, t: T) -> impl Iterator<Item = (Loc, From, T)> {
        [Some(self.p.loc[v as usize]), self.p.made(v).map(Loc::R)].into_iter().flatten().map(move |l| (l, from, t))
    }
    fn spill(&self, s: u32) -> M {
        M::frame(self.spill_at + s as i32 * self.unit)
    }
    fn t(&self, v: V) -> T {
        self.f.t(v)
    }
    fn wide(&self, v: V) -> u64 {
        self.t(v).size()
    }
    fn int(&self, v: V) -> Option<i64> {
        self.f.as_int(v)
    }
    fn small(&self, v: V) -> Option<i32> {
        self.f.as_int(v).and_then(|n| i32::try_from(n).ok())
    }
    fn slot(&mut self, s: u32, off: i32, r: R) -> M {
        let it = self.f.slots[s as usize];
        let m = M::frame(self.slot_at + self.p.slots[s as usize] as i32);
        if it.align > 16 {
            // WHY: whoever asks for this may still need what a comparison left in the flags, so they are saved around it.
            self.a.b(0x9c);
            self.a.lea(r, m.plus(it.align as i32 - 1 + 8));
            self.a.alu_int(Alu::And, 8, r, -(it.align as i32));
            self.a.b(0x9d);
            return M::at(r, off);
        }
        m.plus(off)
    }
    fn flags_still_compare(&self) -> bool {
        self.a.flags_compare.code_ends_at == self.a.code.len() as u32
    }
    fn say_whether_flags_still_compare(&mut self, known: bool) {
        if known {
            self.a.flags_compare.code_ends_at = self.a.code.len() as u32;
        }
    }
    fn load_what_has_a_register_from_here(&mut self, all: &[Piece]) {
        for p in all[all.partition_point(|p| p.from < self.at)..].iter().take_while(|p| p.from == self.at) {
            let Loc::S(s) = self.p.loc[p.v as usize] else { unreachable!() };
            let m = self.spill(s);
            if p.r >= X { self.a.fractions_mem(fractions::LOAD, self.wide(p.v), p.r, m) } else { self.a.load_with_zeros_above(8, p.r, m) }
        }
    }
    fn into(&mut self, r: R, v: V) {
        match self.f.op(v) {
            Op::Undef => {}
            Op::Int(n) if r >= X => {
                let size = self.wide(v);
                if n == 0 {
                    self.a.zerof(r);
                } else {
                    let m = self.constant_in_memory(n, size);
                    self.a.fractions_mem(fractions::LOAD, size, r, m);
                }
            }
            Op::Int(n) => {
                // WHY: only as many bits as it has, because that is shorter.
                let n = if self.wide(v) <= 4 { n as u32 as i64 } else { n };
                if self.nobody_asks_for_flags { self.a.set(r, n) } else { self.a.set_without_changing_flags(r, n) }
            }
            Op::Global(g, o) if self.a.addresses_fit_in_31_bits => {
                self.a.rex(false, 0, 0, r, false);
                self.a.b(0xb8 | r & 7);
                self.a.needs.push((self.a.code.len() as u32, Need::Near(g, o, CountedFrom::Zero)));
                self.a.d(0);
            }
            Op::Global(g, o) => self.a.lea(r, M { base: Base::ThingOfTheProgram(g), index: None, off: o }),
            Op::Slot(s, o) => {
                let m = self.slot(s, o, r);
                if m != M::at(r, 0) {
                    self.a.lea(r, m)
                }
            }
            _ => match self.loc(v) {
                Loc::R(q) if r >= X => self.a.movf(r, q),
                Loc::R(q) => {
                    if q != r {
                        self.a.mov(if self.wide(v) == 8 { 8 } else { 4 }, r, q)
                    }
                }
                Loc::S(s) => {
                    let m = self.spill(s);
                    if r >= X { self.a.fractions_mem(fractions::LOAD, self.wide(v), r, m) } else { self.a.load_with_zeros_above(self.wide(v).max(4), r, m) }
                }
                Loc::No => {
                    let (p, o) = read_by_the_step_that_uses_it(self.f, &self.p.fold, v).unwrap_or_else(|| unreachable!("v{v} {:?}", self.f.op(v)));
                    let m = self.mem(p, o, if r >= X { S2 } else { r });
                    if r >= X { self.a.fractions_mem(fractions::LOAD, self.wide(v), r, m) } else { self.a.load_with_zeros_above(self.wide(v), r, m) }
                }
            },
        }
    }
    fn reg(&mut self, v: V, other: R) -> R {
        if let Loc::R(r) = self.loc(v) {
            return r;
        }
        self.into(other, v);
        other
    }
    fn to(&self, v: V) -> R {
        match self.place_when_made(v) {
            Loc::R(r) => r,
            _ if self.t(v).is_float() => F1,
            _ => S1,
        }
    }
    fn done(&mut self, v: V, r: R) {
        if let (Some(_), Loc::S(s)) = (self.p.made(v), self.p.loc[v as usize]) {
            self.keep(s, r, self.t(v));
        }
        match self.place_when_made(v) {
            Loc::R(q) if q >= X => self.a.movf(q, r),
            Loc::R(q) => {
                if q != r {
                    self.a.mov(if self.wide(v) == 8 { 8 } else { 4 }, q, r)
                }
            }
            Loc::S(s) => self.keep(s, r, self.t(v)),
            Loc::No => {}
        }
    }
    fn keep(&mut self, s: u32, r: R, t: T) {
        let m = self.spill(s);
        if r >= X { self.a.fractions_mem(fractions::STORE, t.size().max(8), r, m) } else { self.a.store(8, m, r) }
    }
    fn in_memory(&mut self, v: V, s: R) -> Option<M> {
        match self.loc(v) {
            Loc::S(n) => Some(self.spill(n)),
            Loc::No => match self.f.op(v) {
                Op::Int(0) => None,
                Op::Int(n) if self.t(v).is_float() => Some(self.constant_in_memory(n, self.wide(v))),
                _ => read_by_the_step_that_uses_it(self.f, &self.p.fold, v).map(|(p, o)| self.mem(p, o, s)),
            },
            _ => None,
        }
    }
    fn constant_in_memory(&mut self, n: i64, size: u64) -> M {
        let g = (outer().expect("someone keeps the constants").number_for_bytes_that_never_change)(Blob { bytes: n.to_le_bytes()[..size as usize].to_vec(), links: vec![], align: size as u32 });
        M { base: Base::ThingOfTheProgram(g), index: None, off: 0 }
    }
    fn mem(&mut self, v: V, off: i32, s: R) -> M {
        let Addr { base, index } = addr(self.f, &self.p.fold, v);
        let index = index.map(|(i, k)| (i, k, self.loc(i)));
        if let (Op::Global(g, o), Some((i, k, l))) = (self.f.op(base), index) {
            if let (Loc::R(r), true) = (l, self.a.addresses_fit_in_31_bits) {
                return M { base: Base::ThingOfTheProgram(g), index: Some((r, k)), off: o + off };
            }
            // WHY: only the start of it can be named from here, so that goes into a register first.
            self.a.lea(s, M { base: Base::ThingOfTheProgram(g), index: None, off: o });
            if let Loc::R(r) = l {
                return M { base: Base::R(s), index: Some((r, k)), off };
            }
            let other = if s == S1 { S2 } else { S1 };
            self.a.push(other);
            if let Loc::S(n) = l {
                let m = self.spill(n).plus(8);
                self.a.load_with_zeros_above(8, other, m);
            } else {
                self.into(other, i);
            }
            self.a.lea(s, M { base: Base::R(s), index: Some((other, k)), off: 0 });
            self.a.pop(other);
            return M::at(s, off);
        }
        if let Some((i, k, l)) = index {
            if !matches!(l, Loc::R(_)) || matches!(self.f.op(base), Op::Slot(s, _) if self.f.slots[s as usize].align > 16) {
                self.into(s, i);
                self.changed_the_flags_for_an_address = true;
                if k > 0 {
                    self.a.shift_int(shifts::LEFT, 8, s, k);
                }
                return match (self.f.op(base), self.loc(base)) {
                    (Op::Slot(b, o), _) if self.f.slots[b as usize].align <= 16 => {
                        let m = self.slot(b, o + off, s);
                        M { index: Some((s, 0)), ..m }
                    }
                    (Op::Slot(b, o), _) => {
                        // WHY: both need room to be worked out, so one after the other.
                        let it = self.f.slots[b as usize];
                        let at = M::frame(self.slot_at + self.p.slots[b as usize] as i32);
                        let other = if s == S1 { S2 } else { S1 };
                        self.a.push(other);
                        self.a.lea(other, at.plus(it.align as i32 - 1 + 8));
                        self.a.alu_int(Alu::And, 8, other, -(it.align as i32));
                        self.a.alu(Alu::Add, 8, s, other);
                        self.a.pop(other);
                        M::at(s, o + off)
                    }
                    (_, Loc::R(b)) => M { base: Base::R(b), index: Some((s, 0)), off },
                    (_, Loc::S(b)) => {
                        let m = self.spill(b);
                        self.a.alu_mem(Alu::Add, 8, s, m);
                        M::at(s, off)
                    }
                    (Op::Int(n), _) => match i32::try_from(n + off as i64) {
                        Ok(o) => M::at(s, o),
                        Err(_) => {
                            let other = if s == S1 { S2 } else { S1 };
                            self.a.push(other);
                            self.a.set(other, n);
                            self.a.alu(Alu::Add, 8, s, other);
                            self.a.pop(other);
                            M::at(s, off)
                        }
                    },
                    (Op::Undef, _) => M::at(s, off),
                    (o, l) => unreachable!("{o:?} {l:?}"),
                };
            }
        }
        let index = index.map(|(_, k, l)| if let Loc::R(r) = l { (r, k) } else { unreachable!() });
        let m = match self.f.op(base) {
            Op::Slot(b, o) => self.slot(b, o + off, s),
            Op::Global(g, o) if index.is_none() => return M { base: Base::ThingOfTheProgram(g), index: None, off: o + off },
            Op::Int(n) if i32::try_from(n + off as i64).is_ok() => M { base: Base::None, index: None, off: (n + off as i64) as i32 },
            _ => M::at(self.reg(base, s), off),
        };
        M { index, ..m }
    }


    fn move_as_if_at_the_same_time(&mut self, all: Vec<(Loc, From, T)>) {
        self.nobody_asks_for_flags = true;
        self.move_all(all);
        self.nobody_asks_for_flags = false;
    }
    fn move_all(&mut self, mut all: Vec<(Loc, From, T)>) {
        let same = |e: &Emit, to: Loc, from: From| match from {
            From::R(r) => to == Loc::R(r),
            From::V(v) => !e.f.op(v).has_no_block() && e.loc(v) == to,
            From::FrameOfTheCaller(_) => false,
        };
        if cfg!(feature = "sound") {
            let twice = all.iter().enumerate().any(|(i, m)| m.0 != Loc::No && all[..i].iter().any(|n| n.0 == m.0));
            assert!(!twice, "two numbers are put in the same place\n{}", self.f);
        }
        all.retain(|m| m.0 != Loc::No && !same(self, m.0, m.1) && !matches!(m.1, From::V(v) if self.f.op(v) == Op::Undef));
        while !all.is_empty() {
            let mut any = false;
            let mut i = 0;
            while i < all.len() {
                let (to, from, t) = all[i];
                if all.iter().enumerate().any(|(j, m)| j != i && same(self, to, m.1)) {
                    i += 1;
                    continue;
                }
                all.swap_remove(i);
                self.one(to, from, t);
                any = true;
            }
            if !any {
                // WHY: they go around in a circle. With one taken out, it's a line.
                let (_, from, t) = all[0];
                let r = if t.is_float() { F1 } else { S1 };
                self.one(Loc::R(r), from, t);
                let at = match from {
                    From::R(r) => Loc::R(r),
                    From::V(v) => self.loc(v),
                    From::FrameOfTheCaller(_) => unreachable!(),
                };
                for m in &mut all {
                    if same(self, at, m.1) {
                        m.1 = From::R(r);
                    }
                }
            }
        }
    }
    fn one(&mut self, to: Loc, from: From, t: T) {
        let float = t.is_float();
        let r = match to {
            Loc::R(r) => r,
            _ => match from {
                From::R(r) => r,
                From::V(v) => match self.loc(v) {
                    Loc::R(r) => r,
                    _ if float => F2,
                    _ => S2,
                },
                _ if float => F2,
                _ => S2,
            },
        };
        match from {
            From::V(v) => {
                if self.loc(v) != Loc::R(r) || self.f.op(v).has_no_block() {
                    self.into(r, v)
                }
            }
            From::R(q) if float => self.a.movf(r, q),
            From::R(q) => {
                if q != r {
                    self.a.mov(8, r, q)
                }
            }
            From::FrameOfTheCaller(o) if float => self.a.fractions_mem(fractions::LOAD, t.size(), r, M::frame(o)),
            From::FrameOfTheCaller(o) => self.a.load_with_zeros_above(8, r, M::frame(o)),
        }
        if let Loc::S(s) = to {
            self.keep(s, r, t);
        }
    }


    fn fail_if(&mut self, c: u8, what: u8, at: Span, more: Option<(V, V)>) {
        let l = self.a.new_label();
        self.sites.push((what, at));
        self.ends_of_failed_checks.push((l, self.sites.len() as u32 - 1, more, self.at));
        self.a.jcc(c, l);
    }
    fn leave_frame(&mut self) {
        if self.has_frame {
            if self.frame > 0 {
                self.a.alu_int(Alu::Add, 8, RSP, self.frame);
            }
            for r in self.saved.clone().into_iter().rev() {
                self.a.pop(r);
            }
        }
    }
    fn start_frame(&mut self, may_return: bool) {
        let mut left = self.frame;
        if may_return {
            self.saved.clone().into_iter().for_each(|r| self.a.push(r));
        } else {
            left += self.saved.len() as i32 * 8;
        }
        if left > 0 {
            // WHY: a page that is there to catch overflows must never be jumped over.
            while left > 4096 {
                self.a.alu_int(Alu::Sub, 8, RSP, 4096);
                self.a.alu_mem_int(Alu::Or, 8, M::frame(0), 0);
                left -= 4096;
            }
            self.a.alu_int(Alu::Sub, 8, RSP, left);
        }
    }
    fn fails(&mut self) {
        for (l, site, more, at) in std::mem::take(&mut self.ends_of_failed_checks) {
            self.at = at;
            self.a.label(l);
            if let Some((x, y)) = more {
                let mut up = 0;
                // WHY: what was compared right in memory is read once more.
                let read = [x, y].iter().any(|v| read_by_the_step_that_uses_it(self.f, &self.p.fold, *v).is_some());
                if read {
                    self.into(S1, x);
                    self.into(S2, y);
                    self.a.push(S1);
                    self.a.push(S2);
                }
                for v in if read { vec![] } else { vec![x, y] } {
                    match self.loc(v) {
                        Loc::R(r) => self.a.push(r),
                        Loc::S(s) => {
                            let m = self.spill(s).plus(up);
                            self.a.rm(0, false, &[0xff], 6, m, false, 0);
                        }
                        Loc::No => {
                            let n = self.int(v).unwrap_or(0);
                            if let Ok(n) = i32::try_from(n) {
                                self.a.b(0x68);
                                self.a.d(n);
                            } else {
                                self.a.set(S1, n);
                                self.a.push(S1);
                            }
                        }
                    }
                    up += 8;
                }
            }
            self.a.b(0x68);
            self.a.needs.push((self.a.code.len() as u32, Need::NumberOfACheck(site)));
            self.a.d(0);
            self.a.b(0xe9);
            self.a.needs.push((self.a.code.len() as u32, Need::WhereChecksFail { with_two_numbers: more.is_some() }));
            self.a.d(0);
        }
    }
    fn condition_after_comparing(&mut self, c: Cc, x: V, y: V) -> u8 {
        let t = self.t(x);
        let size = t.size();
        if t.is_many() {
            assert_eq!(self.int(y), Some(0));
            let q = self.reg(x, F1);
            self.a.rr(0x66, false, &[0x0f, 0x38, 0x17], q - X, q - X, false);
            return cond(c);
        }
        if t.is_float() {
            // WHY: turned around so that something that isn't a number is never less.
            let (x, y, k) = match c {
                Cc::LtS | Cc::LtU => (y, x, 7),
                Cc::LeS | Cc::LeU => (y, x, AE),
                Cc::GtS | Cc::GtU => (x, y, 7),
                Cc::GeS | Cc::GeU => (x, y, AE),
                Cc::Eq => (x, y, E),
                Cc::Ne => (x, y, NE),
            };
            let a = self.reg(x, F1);
            if let Some(m) = self.in_memory(y, S2) {
                self.a.ucomis_mem(size, a, m);
            } else {
                let b = self.reg(y, F2);
                self.a.ucomis(size, a, b);
            }
            return k;
        }
        if self.flags_still_compare() && self.a.flags_compare.of == (x, y) {
            return cond(if self.a.flags_compare.turned_around { c.swap() } else { c });
        }
        let k = self.condition_after_comparing_ints(c, x, y, size);
        if let Some(turned) = k.1 {
            self.a.flags_compare = LastComparison { code_ends_at: self.a.code.len() as u32, of: (x, y), turned_around: turned };
        }
        k.0
    }
    // WHY: the second result says whether they were turned around. It's `None` if the flags can't answer every other question about these two.
    fn condition_after_comparing_ints(&mut self, c: Cc, x: V, y: V, size: u64) -> (u8, Option<bool>) {
        if let (Op::Bin(Bin::And, ..), true) = (self.f.op(x), self.p.fold[x as usize]) {
            self.test_for_bits_in_common(x);
            return (cond(c), None);
        }
        if let Some(n) = self.small(y) {
            match self.in_memory(x, S2) {
                Some(m) => self.a.alu_mem_int(Alu::Cmp, size, m, n),
                _ => {
                    let r = self.reg(x, S1);
                    // WHY: the last step may have told already whether it's zero.
                    if n == 0 && self.a.flags_are_of == (LastResult { code_ends_at: self.a.code.len() as u32, size, in_register: r }) {
                        match c {
                            Cc::Eq | Cc::Ne => return (cond(c), None),
                            Cc::LtS => return (S, None),
                            Cc::GeS => return (NS, None),
                            _ if self.a.nothing_was_carried => return (cond(c), None),
                            _ => {}
                        }
                    }
                    if n == 0 { self.a.test(size, r, r) } else { self.a.alu_int(Alu::Cmp, size, r, n) }
                }
            }
            return (cond(c), Some(false));
        }
        if read_by_the_step_that_uses_it(self.f, &self.p.fold, x).is_some() {
            let r = self.reg(y, S1);
            let m = self.in_memory(x, S2).unwrap();
            self.a.alu_mem(Alu::Cmp, size, r, m);
            return (cond(c.swap()), Some(true));
        }
        let r = self.reg(x, S1);
        match self.in_memory(y, S2) {
            Some(m) => self.a.alu_mem(Alu::Cmp, size, r, m),
            _ => {
                let q = self.reg(y, S2);
                self.a.alu(Alu::Cmp, size, r, q);
            }
        }
        (cond(c), Some(false))
    }
    fn test_for_bits_in_common(&mut self, v: V) {
        let Op::Bin(_, x, y) = self.f.op(v) else { unreachable!() };
        let size = self.t(v).size();
        let r = self.reg(x, S1);
        match self.small(y) {
            Some(n) => self.a.test_int(size, r, n),
            None => {
                let q = self.reg(y, S2);
                self.a.test(size, r, q);
            }
        }
    }
    // WHY: flags also say "the same" if one of two fractions isn't a number, and `P` is set only then. So with `Some(true)` that must not be so as well, and with `Some(false)` it's enough by itself.
    fn condition_for(&mut self, v: V) -> (u8, Option<bool>) {
        if self.p.fold[v as usize] && in_whose_register(self.f, &self.p.fold, v) == v {
            let Op::Cmp(c, x, y) = self.f.op(v) else {
                self.test_for_bits_in_common(v);
                return (NE, None);
            };
            let k = self.condition_after_comparing(c, x, y);
            let more = match c {
                _ if self.t(x).is_many() => None,
                Cc::Eq if self.t(x).is_float() => Some(true),
                Cc::Ne if self.t(x).is_float() => Some(false),
                _ => None,
            };
            return (k, more);
        }
        if let (Op::Cmp(c, x, y), true) = (self.f.op(v), self.flags_still_compare()) {
            if self.a.flags_compare.of == (x, y) {
                return (self.condition_after_comparing(c, x, y), None);
            }
        }
        match self.loc(v) {
            Loc::S(s) => {
                let m = self.spill(s);
                self.a.alu_mem_int(Alu::Cmp, 1, m, 0);
            }
            _ => {
                let r = self.reg(v, S1);
                self.a.test(1, r, r);
            }
        }
        (NE, None)
    }
    fn alu(&mut self, a: Alu, size: u64, r: R, v: V) {
        if let Some(n) = self.small(v) {
            return self.a.alu_int(a, size, r, n);
        }
        match self.in_memory(v, S2) {
            Some(m) => self.a.alu_mem(a, size, r, m),
            _ => {
                let q = self.reg(v, S2);
                self.a.alu(a, size, r, q);
            }
        }
    }
    fn start_with_the_first(&mut self, v: V, x: V, y: V, turns: bool) -> (R, V, bool) {
        let d = self.to(v);
        let there = |e: &Emit, y: V| !e.f.op(y).has_no_block() && e.loc(y) == Loc::R(d);
        if there(self, y) && !there(self, x) {
            if turns {
                return (d, x, false);
            }
            self.into(if d >= X { F2 } else { S2 }, y);
            self.into(d, x);
            return (d, y, true);
        }
        self.into(d, x);
        (d, y, false)
    }
    fn clear_above_32_bits(&mut self, r: R) {
        self.a.mov(4, r, r);
    }
    fn extended(&mut self, r: R, v: V, signed: bool) {
        let size = self.wide(v);
        if let Some(n) = self.int(v) {
            let n = if signed { n } else { cut(n, self.t(v)) as i64 };
            return self.a.set_without_changing_flags(r, if size == 8 { n } else { n as u32 as i64 });
        }
        if size >= 4 {
            return self.into(r, v);
        }
        match self.loc(v) {
            Loc::R(q) => self.a.extend(signed, size, 4, r, q),
            Loc::S(s) => {
                let m = self.spill(s);
                self.a.extend_mem(signed, size, 4, r, m);
            }
            _ => self.into(r, v),
        }
    }
    fn step(&mut self, v: V, next: Option<V>) {
        let t = self.t(v);
        let size = t.size();
        match self.f.op(v) {
            Op::Int(_) | Op::Undef | Op::Global(..) | Op::Slot(..) | Op::Param(_) | Op::Gone | Op::SlotDone(_) | Op::Note(..) | Op::SecondResult(_) => {}
            Op::Bin(b, x, y) if t.is_many() => self.many(v, b, x, y),
            Op::Bin(b, x, y) if t.is_float() => {
                let op = match b {
                    Bin::Add => fractions::ADD,
                    Bin::Sub => fractions::SUB,
                    Bin::Mul => fractions::MUL,
                    Bin::MinOrSecond => fractions::MIN,
                    Bin::MaxOrSecond => fractions::MAX,
                    Bin::And | Bin::Or | Bin::Xor => return self.bits_of_fractions(v, b, x, y),
                    _ => fractions::DIV,
                };
                let (d, y, moved) = self.start_with_the_first(v, x, y, matches!(b, Bin::Add | Bin::Mul));
                if moved {
                    self.a.fractions(op, size, d, F2);
                } else if let Some(m) = self.in_memory(y, S2) {
                    self.a.fractions_mem(op, size, d, m);
                } else {
                    let q = self.reg(y, F2);
                    self.a.fractions(op, size, d, q);
                }
                self.done(v, d);
            }
            Op::Bin(b, x, y) if self.p.fold[y as usize] && carry(self.f, v).is_some() => {
                let d = self.add_what_a_comparison_left(v, b, x, y);
                self.done(v, d);
            }
            Op::Bin(Bin::Add, x, y) if self.p.fold[y as usize] && is_one_lea(self.f, v) => {
                let Op::Bin(_, i, n) = self.f.op(y) else { unreachable!() };
                let index = Some((self.reg(i, S1), self.int(n).unwrap() as u8));
                let base = Base::R(self.reg(x, S2));
                let d = self.to(v);
                self.a.rm(0, size == 8, &[0x8d], d, M { base, index, off: 0 }, false, 0);
                self.left_the_flags_alone = true;
                self.done(v, d);
            }
            Op::Bin(b, x, y) => self.bin(v, b, x, y),
            Op::Un(u, x) => self.un(v, u, x),
            Op::Conv(c, x) => self.conv(v, c, x),
            Op::Cmp(c, x, y) => {
                let float = self.t(x).is_float() && !self.t(x).is_many();
                let k = self.condition_after_comparing(c, x, y);
                let known = self.flags_still_compare();
                let d = self.to(v);
                self.a.setcc(k, d);
                if float && matches!(c, Cc::Eq | Cc::Ne) {
                    // WHY: if one isn't a number, the flags say that they are the same.
                    self.a.setcc(if c == Cc::Eq { NP } else { P }, S2);
                    self.a.alu(if c == Cc::Eq { Alu::And } else { Alu::Or }, 1, d, S2);
                }
                self.done(v, d);
                self.say_whether_flags_still_compare(known);
            }
            Op::Select(c, x, y) => {
                let (k, more) = self.condition_for(c);
                let known = self.flags_still_compare() && !t.is_float();
                if t.is_float() {
                    let (l, end) = (self.a.new_label(), self.a.new_label());
                    // WHY: the result can be in the place of either one, so it's made in a register of its own first.
                    self.a.jcc(k ^ 1, l);
                    match more {
                        Some(true) => self.a.jcc(P, l),
                        Some(false) => {}
                        None => {}
                    }
                    self.into(F1, x);
                    self.a.jmp(end);
                    self.a.label(l);
                    if more == Some(false) {
                        let yes = self.a.new_label();
                        self.a.jcc(NP, yes);
                        self.into(F1, x);
                        self.a.jmp(end);
                        self.a.label(yes);
                    }
                    self.into(F1, y);
                    self.a.label(end);
                    return self.done(v, F1);
                }
                let wide = if size == 8 { 8 } else { 4 };
                let d = self.to(v);
                if !self.f.op(x).has_no_block() && self.loc(x) == Loc::R(d) && more.is_none() {
                    let q = self.reg(y, S2);
                    self.a.cmov(k ^ 1, wide, d, q);
                    self.done(v, d);
                    return self.say_whether_flags_still_compare(known);
                }
                let direct = self.f.op(x).has_no_block() || self.loc(x) != Loc::R(d);
                let r = if direct { d } else { S1 };
                self.into(r, y);
                let q = self.reg(x, S2);
                match more {
                    None => self.a.cmov(k, wide, r, q),
                    Some(false) => {
                        self.a.cmov(NE, wide, r, q);
                        self.a.cmov(P, wide, r, q);
                    }
                    Some(true) => {
                        // WHY: this needs two conditions, and `cmov` asks for one.
                        let l = self.a.new_label();
                        self.a.jcc(NE, l);
                        self.a.jcc(P, l);
                        self.a.mov(8, r, q);
                        self.a.label(l);
                    }
                }
                self.done(v, r);
                self.say_whether_flags_still_compare(known);
            }
            Op::CheckedBin(b, signed, x, y, at) if self.p.fold[y as usize] && carry(self.f, v).is_some() => {
                let d = self.add_what_a_comparison_left(v, b, x, y);
                self.fail_if(if signed { O } else { B }, if b == Bin::Add { 1 } else { 2 }, at, None);
                self.done(v, d);
            }
            Op::CheckedBin(b, signed, x, y, at) => {
                let what = match b {
                    Bin::Add => 1,
                    Bin::Sub => 2,
                    _ => 3,
                };
                if b == Bin::Mul {
                    let d = self.to(v);
                    let (r, k) = self.multiply_and_say_when_it_does_not_fit(d, signed, x, y);
                    self.fail_if(k, what, at, None);
                    return self.done(v, r);
                }
                let (d, y, moved) = self.start_with_the_first(v, x, y, b == Bin::Add);
                let a = if b == Bin::Add { Alu::Add } else { Alu::Sub };
                if moved { self.a.alu(a, size, d, S2) } else { self.alu(a, size, d, y) }
                self.fail_if(if signed { O } else { B }, what, at, None);
                self.done(v, d);
            }
            Op::Overflows(b, signed, x, y) => {
                let k = if b == Bin::Mul {
                    self.multiply_and_say_when_it_does_not_fit(S1, signed, x, y).1
                } else {
                    self.into(S1, x);
                    let s = self.wide(x);
                    self.alu(if b == Bin::Add { Alu::Add } else { Alu::Sub }, s, S1, y);
                    if signed { O } else { B }
                };
                self.a.setcc(k, S1);
                self.done(v, S1);
            }
            Op::StopIf(c, what, at) => {
                if let Some(n) = self.int(c) {
                    if n != 0 {
                        self.a.alu(Alu::Cmp, 4, RAX, RAX);
                        self.fail_if(E, what, at, None);
                    }
                    return;
                }
                let (k, more) = self.condition_for(c);
                match more {
                    Some(true) => {
                        let l = self.a.new_label();
                        self.a.jcc(P, l);
                        self.fail_if(k, what, at, None);
                        self.a.label(l);
                    }
                    Some(false) => {
                        self.fail_if(k, what, at, None);
                        self.fail_if(P, what, at, None);
                    }
                    None => self.fail_if(k, what, at, None),
                }
            }
            Op::StopUnlessLess(x, y, at) => {
                if self.int(x).is_some() && self.int(y).is_none() {
                    let k = self.condition_after_comparing(Cc::LeU, y, x);
                    return self.fail_if(k, 0, at, Some((x, y)));
                }
                let k = self.condition_after_comparing(Cc::GeU, x, y);
                self.fail_if(k, 0, at, Some((x, y)));
            }
            Op::Load(p, o) => {
                let m = self.mem(p, o, S2);
                let d = self.to(v);
                if t.is_float() { self.a.fractions_mem(fractions::LOAD, size, d, m) } else { self.a.load_with_zeros_above(size, d, m) }
                self.done(v, d);
            }
            Op::VolatileLoad(p) => {
                let m = self.mem(p, 0, S2);
                let d = self.to(v);
                if t.is_float() { self.a.fractions_mem(fractions::LOAD, size, d, m) } else { self.a.load_with_zeros_above(size, d, m) }
                self.done(v, d);
            }
            Op::Store(p, o, x) => self.put(p, o, x),
            Op::VolatileStore(p, x) => self.put(p, 0, x),
            Op::CopyApartOrSame(to, from, n) => self.copy(to, from, n),
            Op::CopyOverlapping(..) | Op::Fill(..) | Op::Compare(..) => unreachable!("these became calls"),
            Op::Atomic(a, p, x, y) => self.atomic(v, a, p, x, y),
            Op::Fence => self.a.code.extend([0x0f, 0xae, 0xf0]),
            Op::HideWhatIsKnown(x) => {
                let mut d = self.to(v);
                if let (S1 | F1, Loc::R(r), false) = (d, self.loc(x), self.f.op(x).has_no_block()) {
                    d = r;
                }
                self.into(d, x);
                self.done(v, d);
            }
            Op::Call(c) => self.call(v, c, next),
            Op::Special(x, l) => self.special(v, x, l),
            Op::SpecialThatStays(X86SameAllThroughAFunction::FirstWordOfThisThread) => {
                let d = self.to(v);
                self.a.b(0x64);
                self.a.load_with_zeros_above(8, d, M { base: Base::None, index: None, off: 0 });
                self.done(v, d);
            }
        }
    }
    fn add_what_a_comparison_left(&mut self, v: V, b: Bin, x: V, y: V) -> R {
        let (d, size) = (self.to(v), self.wide(v));
        let (Op::Conv(_, c), add) = (self.f.op(y), b == Bin::Add) else { unreachable!() };
        let Op::Cmp(c, p, q) = self.f.op(c) else { unreachable!() };
        let k = if matches!(c, Cc::Eq | Cc::Ne) {
            // WHY: only zero is less than one, and `B` and `AE` can be added without making a number of them.
            let r = self.reg(p, S1);
            self.a.alu_int(Alu::Cmp, self.wide(p), r, 1);
            if c == Cc::Eq { B } else { AE }
        } else {
            self.condition_after_comparing(c, p, q)
        };
        let known = self.flags_still_compare();
        if !matches!(k, B | AE) {
            self.a.setcc(k, S2);
            self.a.extend(false, 1, 4, S2, S2);
            self.into(d, x);
            self.a.alu(if add { Alu::Add } else { Alu::Sub }, size, d, S2);
            return d;
        }
        self.into(d, x);
        self.say_whether_flags_still_compare(known);
        // WHY: with `AE`, the flag says the opposite. So this adds or takes away one, and undoes that if the flag is set.
        let (n, a) = if k == B { (0, if add { Alu::Adc } else { Alu::Sbb }) } else { (-1, if add { Alu::Sbb } else { Alu::Adc }) };
        self.a.alu_int(a, size, d, n);
        d
    }
    fn many(&mut self, v: V, b: Bin, x: V, y: V) {
        let (t, each) = (self.t(v), self.t(v).each().size());
        let nth = each.trailing_zeros() as u8;
        let is_float = matches!(t.each(), T::F32 | T::F64);
        if let (Some(n), Bin::Shl | Bin::ShrS | Bin::ShrU) = (self.int(y), b) {
            let d = self.to(v);
            self.into(d, x);
            let how = match b { Bin::Shl => 6, Bin::ShrS => 4, _ => 2 };
            self.a.rr(0x66, false, &[0x0f, 0x70 + nth], how, d - X, false);
            self.a.b(n as u8);
            return self.done(v, d);
        }
        let (d, y, moved) = self.start_with_the_first(v, x, y, !matches!(b, Bin::Sub | Bin::AllOnesIfMoreS | Bin::DivS | Bin::MinOrSecond | Bin::MaxOrSecond));
        let q = if moved { F2 } else { self.reg(y, F2) };
        let (longer, op) = match (b, each) {
            (Bin::And, _) => (false, 0xdb),
            (Bin::Or, _) => (false, 0xeb),
            (Bin::Xor, _) => (false, 0xef),
            _ if is_float => (false, match b {
                Bin::Add => fractions::ADD,
                Bin::Mul => fractions::MUL,
                Bin::Sub => fractions::SUB,
                Bin::MinOrSecond => fractions::MIN,
                Bin::DivS => fractions::DIV,
                Bin::MaxOrSecond => fractions::MAX,
                _ => unreachable!("{b:?} of {t:?}"),
            }),
            (Bin::Add, 8) => (false, 0xd4),
            (Bin::Add, _) => (false, 0xfc + nth),
            (Bin::Sub, _) => (false, 0xf8 + nth),
            (Bin::Mul, 2) => (false, 0xd5),
            (Bin::Mul, 4) => (true, 0x40),
            (Bin::MulHalvesU, 8) => (false, 0xf4),
            (Bin::MulHalvesS, 8) => (true, 0x28),
            (Bin::MostU, 1) => (false, 0xde),
            (Bin::MostU, 2 | 4) => (true, 0x3d + nth),
            (Bin::LeastU, 1) => (false, 0xda),
            (Bin::LeastU, 2 | 4) => (true, 0x39 + nth),
            (Bin::MostS, 4) => (true, 0x3d),
            (Bin::LeastS, 4) => (true, 0x39),
            (Bin::AllOnesIfSame, 8) => (true, 0x29),
            (Bin::AllOnesIfSame, _) => (false, 0x74 + nth),
            (Bin::AllOnesIfMoreS, 1 | 2 | 4) => (false, 0x64 + nth),
            _ => unreachable!("{b:?} of {t:?}"),
        };
        let of_f32 = t == T::FourTimesF32 && !matches!(b, Bin::And | Bin::Or | Bin::Xor);
        let pre = if of_f32 { 0 } else { 0x66 };
        if longer { self.a.rr(pre, false, &[0x0f, 0x38, op], d - X, q - X, false) } else { self.a.rr(pre, false, &[0x0f, op], d - X, q - X, false) }
        self.done(v, d);
    }
    fn into_each(&mut self, d: R, x: V) {
        let size = self.t(x).size();
        match self.int(x) {
            Some(0) => return self.a.rr(0, false, &[0x0f, 0x57], d - X, d - X, false),
            Some(-1) if !self.t(x).is_float() => return self.a.rr(0x66, false, &[0x0f, 0x76], d - X, d - X, false),
            Some(n) => {
                let m = self.repeated_in_16_bytes(n, size);
                return self.a.load16(d, m);
            }
            None => {}
        }
        let q = if self.t(x).is_float() { self.reg(x, F2) } else {
            let r = self.reg(x, S2);
            self.a.bits(size.max(4), d, r);
            d
        };
        match size {
            1 => {
                self.a.rr(0x66, false, &[0x0f, 0xef], F2 - X, F2 - X, false);
                self.a.rr(0x66, false, &[0x0f, 0x38, 0], d - X, F2 - X, false);
            }
            2 => {
                self.a.rr(0xf2, false, &[0x0f, 0x70], d - X, d - X, false);
                self.a.b(0);
                self.a.rr(0x66, false, &[0x0f, 0x70], d - X, d - X, false);
                self.a.b(0);
            }
            _ => {
                self.a.rr(0x66, false, &[0x0f, 0x70], d - X, q - X, false);
                self.a.b(if size == 8 { 0x44 } else { 0 });
            }
        }
    }
    fn widened(&mut self, d: R, x: V, signed: bool, to: u64) {
        let from = self.t(x).size() * to / 16;
        let q = if self.t(x).is_float() { self.reg(x, F2) } else {
            let r = self.reg(x, S2);
            self.a.bits(self.t(x).size().max(4), d, r);
            d
        };
        let how = match (from, to) { (1, 2) => 0, (1, 4) => 1, (1, 8) => 2, (2, 4) => 3, (2, 8) => 4, _ => 5 };
        self.a.rr(0x66, false, &[0x0f, 0x38, how + if signed { 0x20 } else { 0x30 }], d - X, q - X, false);
    }
    fn bin(&mut self, v: V, b: Bin, x: V, y: V) {
        let t = self.t(v);
        let size = t.size();
        let wide = if size == 8 { 8 } else { 4 };
        match b {
            Bin::Add | Bin::Sub | Bin::And | Bin::Or | Bin::Xor => {
                // WHY: `lea` adds without changing what went in, so that needn't be copied before.
                if b == Bin::Add && size >= 4 {
                    if let (Loc::R(d), Loc::R(p)) = (self.place_when_made(v), self.loc(x)) {
                        match (self.small(y), self.loc(y)) {
                            (Some(n), _) if d != p => {
                                self.a.rm(0, size == 8, &[0x8d], d, M::at(p, n), false, 0);
                                self.left_the_flags_alone = true;
                                return self.done(v, d);
                            }
                            (None, Loc::R(q)) if d != p && d != q => {
                                self.a.rm(0, size == 8, &[0x8d], d, M { base: Base::R(p), index: Some((q, 0)), off: 0 }, false, 0);
                                self.left_the_flags_alone = true;
                                return self.done(v, d);
                            }
                            _ => {}
                        }
                    }
                    if let Op::Slot(s, o) = self.f.op(x) {
                        if let (Loc::R(q), true) = (self.loc(y), self.f.slots[s as usize].align <= 16) {
                            let m = self.slot(s, o, S1);
                            let d = self.to(v);
                            self.a.lea(d, M { index: Some((q, 0)), ..m });
                            return self.done(v, d);
                        }
                    }
                }
                let a = match b {
                    Bin::Add => Alu::Add,
                    Bin::Sub => Alu::Sub,
                    Bin::And => Alu::And,
                    Bin::Or => Alu::Or,
                    _ => Alu::Xor,
                };
                if let (Bin::And, Some(n @ (0xff | 0xffff)), Loc::R(q), true) = (b, self.int(y), self.loc(x), size >= 4) {
                    let d = self.to(v);
                    self.a.extend(false, if n == 0xff { 1 } else { 2 }, 4, d, q);
                    return self.done(v, d);
                }
                let (d, y, moved) = self.start_with_the_first(v, x, y, b != Bin::Sub);
                if b == Bin::And && self.int(y) == Some(0xffff_ffff) && !moved {
                    self.a.mov(4, d, d);
                } else if moved {
                    self.a.alu(a, wide, d, S2);
                } else {
                    self.alu(a, wide, d, y);
                }
                self.done(v, d);
            }
            Bin::Mul => {
                if let Some(n) = self.small(y) {
                    let d = self.to(v);
                    let p = self.reg(x, S2);
                    match n {
                        3 | 5 | 9 => self.a.rm(0, size == 8, &[0x8d], d, M { base: Base::R(p), index: Some((p, (n - 1).trailing_zeros() as u8)), off: 0 }, false, 0),
                        _ => self.a.mul_int(wide, d, p, n),
                    }
                    return self.done(v, d);
                }
                let (d, y, moved) = self.start_with_the_first(v, x, y, true);
                if moved {
                    self.a.mul(wide, d, S2);
                } else if let Some(m) = self.in_memory(y, S2) {
                    self.a.mul_mem(wide, d, m);
                } else {
                    let q = self.reg(y, S2);
                    self.a.mul(wide, d, q);
                }
                self.done(v, d);
            }
            Bin::MinOrSecond | Bin::MaxOrSecond | Bin::LeastU | Bin::MostU | Bin::LeastS | Bin::MostS | Bin::MulHalvesU | Bin::MulHalvesS | Bin::AllOnesIfSame | Bin::AllOnesIfMoreS => unreachable!("only for fractions, or for many at once"),
            Bin::Shl | Bin::ShrS | Bin::ShrU | Bin::Rol => {
                let k = match b {
                    Bin::Rol => shifts::AROUND_TO_THE_LEFT,
                    Bin::Shl => shifts::LEFT,
                    Bin::ShrU => shifts::RIGHT_WITH_ZEROS,
                    _ => shifts::RIGHT_WITH_ITS_SIGN,
                };
                let small = b != Bin::Shl && size < 4;
                let wide = if b == Bin::Rol { size } else { wide };
                if let Some(n) = self.int(y) {
                    let d = self.to(v);
                    if small { self.extended(d, x, b == Bin::ShrS) } else { self.into(d, x) }
                    let n = n as u8 & (size as u8 * 8 - 1);
                    if n > 0 {
                        self.a.shift_int(k, wide, d, n);
                    } else if size == 4 {
                        self.clear_above_32_bits(d);
                    }
                    return self.done(v, d);
                }
                // WHY: the count has to be in `cl`, where the other value may be.
                let d = self.to(v);
                if !self.f.op(x).has_no_block() && self.loc(x) == Loc::R(RCX) || !self.f.op(y).has_no_block() && self.loc(y) == Loc::R(d) {
                    if small { self.extended(S1, x, b == Bin::ShrS) } else { self.into(S1, x) }
                    self.into(RCX, y);
                    if size < 4 {
                        self.a.alu_int(Alu::And, 4, RCX, size as i32 * 8 - 1);
                    }
                    self.a.shift(k, wide, S1);
                    return self.done(v, S1);
                }
                self.into(RCX, y);
                if small { self.extended(d, x, b == Bin::ShrS) } else { self.into(d, x) }
                if size < 4 {
                    self.a.alu_int(Alu::And, 4, RCX, size as i32 * 8 - 1);
                }
                self.a.shift(k, wide, d);
                self.done(v, d);
            }
            Bin::DivS | Bin::DivU | Bin::RemS | Bin::RemU => {
                let signed = matches!(b, Bin::DivS | Bin::RemS);
                let q = if size < 4 || !matches!(self.loc(y), Loc::R(_)) {
                    self.extended(S1, y, signed);
                    S1
                } else {
                    self.reg(y, S1)
                };
                self.extended(RAX, x, signed);
                if signed {
                    // WHY: `cdq` fills the other register with its sign, as the division wants it.
                    if size == 8 {
                        self.a.b(0x48);
                    }
                    self.a.b(0x99);
                } else {
                    self.a.set(RDX, 0);
                }
                self.a.with_one_operand(if signed { one_operand::IDIV } else { one_operand::DIV }, wide, q);
                self.done(v, if matches!(b, Bin::DivS | Bin::DivU) { RAX } else { RDX });
            }
            Bin::HighS | Bin::HighU => {
                let signed = b == Bin::HighS;
                if size < 8 {
                    self.extended(RAX, x, signed);
                    self.extended(RDX, y, signed);
                    if size == 4 && signed {
                        self.a.extend(true, 4, 8, RAX, RAX);
                        self.a.extend(true, 4, 8, RDX, RDX);
                    } else if size == 4 {
                        self.clear_above_32_bits(RAX);
                        self.clear_above_32_bits(RDX);
                    }
                    self.a.mul(8, RAX, RDX);
                    self.a.shift_int(if signed { shifts::RIGHT_WITH_ITS_SIGN } else { shifts::RIGHT_WITH_ZEROS }, 8, RAX, size as u8 * 8);
                    return self.done(v, RAX);
                }
                let q = self.reg(y, S1);
                self.into(RAX, x);
                self.a.with_one_operand(if signed { one_operand::IMUL } else { one_operand::MUL }, 8, q);
                self.done(v, RDX);
            }
        }
    }
    fn multiply_and_say_when_it_does_not_fit(&mut self, d: R, signed: bool, x: V, y: V) -> (R, u8) {
        let size = self.wide(x);
        if let (true, Some(n)) = (signed && size >= 4, self.small(y)) {
            let q = self.reg(x, S1);
            self.a.mul_int(size, d, q, n);
            return (d, O);
        }
        if signed && size >= 2 {
            if let (Loc::R(p), Loc::R(q), true) = (self.loc(x), self.loc(y), d != S1) {
                let (p, q) = if q == d { (q, p) } else { (p, q) };
                if p != d {
                    self.a.mov(size, d, p);
                }
                self.a.mul(size, d, q);
                return (d, O);
            }
            self.into(S1, x);
            if let Some(m) = self.in_memory(y, S2) {
                self.a.mul_mem(size, S1, m);
            } else {
                let q = self.reg(y, S2);
                self.a.mul(size, S1, q);
            }
            return (S1, O);
        }
        if size == 8 {
            let q = self.reg(y, S1);
            self.into(RAX, x);
            self.a.with_one_operand(one_operand::MUL, 8, q);
            return (RAX, O);
        }
        self.extended(S1, x, signed);
        self.extended(S2, y, signed);
        self.a.mul(8, S1, S2);
        // WHY: the result fits if making it as wide again from its own bits gives the same.
        if signed {
            self.a.extend(true, 1, 8, S2, S1);
            self.a.alu(Alu::Cmp, 4, S2, S1);
        } else if size == 4 {
            self.a.mov(4, S2, S1);
            self.a.alu(Alu::Cmp, 8, S2, S1);
        } else {
            self.a.extend(false, size, 4, S2, S1);
            self.a.alu(Alu::Cmp, 4, S2, S1);
        }
        (S1, NE)
    }
    fn bits_of_fractions(&mut self, v: V, b: Bin, x: V, y: V) {
        let op = [0x0f, match b { Bin::And => 0x54, Bin::Or => 0x56, _ => 0x57 }];
        let (d, y, moved) = self.start_with_the_first(v, x, y, true);
        debug_assert!(!moved);
        if let Some(n) = self.int(y) {
            let m = self.repeated_in_16_bytes(n, self.wide(y));
            self.a.rm(0, false, &op, d - X, m, false, 0);
        } else {
            let q = self.reg(y, F2);
            self.a.rr(0, false, &op, d - X, q - X, false);
        }
        self.done(v, d)
    }
    fn repeated_in_16_bytes(&mut self, n: i64, size: u64) -> M {
        let g = (outer().expect("someone keeps the constants").number_for_bytes_that_never_change)(Blob { bytes: n.to_le_bytes()[..size as usize].repeat(16 / size as usize), links: vec![], align: 16 });
        M { base: Base::ThingOfTheProgram(g), index: None, off: 0 }
    }
    fn un(&mut self, v: V, u: Un, x: V) {
        let t = self.t(v);
        let size = t.size();
        let wide = if size == 8 { 8 } else { 4 };
        if t.is_many() {
            let (d, size) = (self.to(v), t.each().size());
            let pre = if size == 8 { 0x66 } else { 0 };
            match u {
                Un::Neg => {
                    self.into(d, x);
                    let m = self.repeated_in_16_bytes(if size == 8 { i64::MIN } else { 1 << 31 }, size);
                    self.a.rm(0, false, &[0x0f, 0x57], d - X, m, false, 0);
                }
                Un::Sqrt => {
                    let q = self.reg(x, F2);
                    self.a.rr(pre, false, &[0x0f, 0x51], d - X, q - X, false);
                }
                Un::Round(h) => {
                    let q = self.reg(x, F2);
                    self.a.rr(0x66, false, &[0x0f, 0x3a, if size == 8 { 9 } else { 8 }], d - X, q - X, false);
                    self.a.b(h | 8);
                }
                _ => unreachable!(),
            }
            return self.done(v, d);
        }
        if t.is_float() {
            let d = self.to(v);
            match u {
                Un::Neg => {
                    self.into(d, x);
                    let m = self.repeated_in_16_bytes(if size == 8 { i64::MIN } else { 1 << 31 }, size);
                    self.a.rm(0, false, &[0x0f, 0x57], d - X, m, false, 0);
                }
                Un::Sqrt => {
                    let q = self.reg(x, F2);
                    self.a.fractions(fractions::SQRT, size, d, q);
                }
                Un::Round(h) => {
                    let q = self.reg(x, F2);
                    self.a.rr(0x66, false, &[0x0f, 0x3a, if size == 8 { 0x0b } else { 0x0a }], d - X, q - X, false);
                    self.a.b(h | 8);
                }
                _ => unreachable!(),
            }
            return self.done(v, d);
        }
        match u {
            Un::Neg | Un::Not => {
                let d = self.to(v);
                self.into(d, x);
                self.a.with_one_operand(if u == Un::Neg { one_operand::NEG } else { one_operand::NOT }, wide, d);
                self.done(v, d);
            }
            Un::Swap => {
                let d = self.to(v);
                self.into(d, x);
                self.a.code.push(0x40 | ((wide == 8) as u8) << 3 | d >> 3);
                self.a.b(0x0f);
                self.a.b(0xc8 | d & 7);
                if size == 2 {
                    self.a.shift_int(shifts::RIGHT_WITH_ZEROS, 4, d, 16);
                }
                self.done(v, d);
            }
            Un::Ones => {
                self.extended(S1, x, false);
                self.a.rr(0xf3, wide == 8, &[0x0f, 0xb8], S1, S1, false);
                self.done(v, S1);
            }
            Un::Leading => {
                self.extended(S1, x, false);
                self.a.set(S2, size as i64 * 16 - 1);
                self.a.rr(0, wide == 8, &[0x0f, 0xbd], S1, S1, false);
                self.a.cmov(E, 4, S1, S2);
                self.a.alu_int(Alu::Xor, 4, S1, size as i32 * 8 - 1);
                self.done(v, S1);
            }
            Un::Trailing => {
                self.extended(S1, x, false);
                self.a.set(S2, size as i64 * 8);
                self.a.rr(0, wide == 8, &[0x0f, 0xbc], S1, S1, false);
                self.a.cmov(E, 4, S1, S2);
                self.done(v, S1);
            }
            _ => unreachable!(),
        }
    }
    fn conv(&mut self, v: V, c: Conv, x: V) {
        let (from, to) = (self.t(x), self.t(v));
        let d = self.to(v);
        match c {
            _ if self.loc(x) == Loc::No && !self.f.op(x).has_no_block() => {
                let m = self.in_memory(x, S2).unwrap();
                if c == Conv::Cut { self.a.load_with_zeros_above(to.size(), d, m) } else { self.a.extend_mem(c == Conv::SignExtend, from.size(), to.size(), d, m) }
            }
            Conv::ZeroExtend | Conv::SignExtend if to.is_many() => self.widened(d, x, c == Conv::SignExtend, to.each().size()),
            Conv::ZeroExtend | Conv::SignExtend => {
                let signed = c == Conv::SignExtend;
                // WHY: steps with 32 bits leave zeros in front.
                if !signed && has_zeros_in_front(self.f, x) {
                    if let Loc::R(q) = self.loc(x) {
                        if q != d {
                            self.a.mov(4, d, q);
                        }
                        return self.done(v, d);
                    }
                }
                match self.loc(x) {
                    Loc::R(q) => self.a.extend(signed, from.size(), to.size(), d, q),
                    Loc::S(s) => {
                        let m = self.spill(s);
                        self.a.extend_mem(signed, from.size(), to.size(), d, m);
                    }
                    _ => {
                        self.into(S2, x);
                        self.a.extend(signed, from.size(), to.size(), d, S2);
                    }
                }
            }
            Conv::Cut => match self.loc(x) {
                Loc::R(q) => {
                    if q != d {
                        self.a.mov(4, d, q)
                    }
                }
                _ => self.into(d, x),
            },
            Conv::SignedToFloat => {
                let q = if from.size() < 8 {
                    self.extended(S2, x, true);
                    self.a.extend(true, 4, 8, S2, S2);
                    S2
                } else {
                    self.reg(x, S2)
                };
                self.a.to_float(to.size(), d, q);
            }
            Conv::FloatToSigned => {
                let q = self.reg(x, F2);
                self.a.to_int(from.size(), d, q, to.size() == 8);
            }
            Conv::FloatToFloat => {
                let q = self.reg(x, F2);
                self.a.fractions(fractions::TO_THE_OTHER_SIZE, from.size(), d, q);
            }
            Conv::InEach => self.into_each(d, x),
            Conv::SameBits => {
                if from.is_float() == to.is_float() {
                    self.into(d, x);
                } else {
                    let q = self.reg(x, if from.is_float() { F2 } else { S2 });
                    self.a.bits(from.size(), d, q);
                }
            }
        }
        self.done(v, d);
    }
    fn put(&mut self, p: V, o: i32, x: V) {
        let size = self.wide(x);
        if self.f.op(x) == Op::Undef {
            return;
        }
        let m = self.mem(p, o, S2);
        if let (true, Op::Bin(b, _, y)) = (self.p.fold[x as usize], self.f.op(x)) {
            let a = match b {
                Bin::Add => Alu::Add,
                Bin::Sub => Alu::Sub,
                Bin::And => Alu::And,
                Bin::Or => Alu::Or,
                _ => Alu::Xor,
            };
            if let Some(n) = self.small(y) {
                return self.a.alu_mem_int(a, size, m, n);
            }
            let r = self.reg(y, S1);
            return self.a.alu_to_mem(a, size, m, r);
        }
        if self.t(x).is_float() {
            if let (Some(n), true) = (self.int(x), true) {
                if n == 0 || size == 4 {
                    return self.a.store_int(size, m, n as i32);
                }
            }
            let r = self.reg(x, F1);
            return self.a.fractions_mem(fractions::STORE, size, r, m);
        }
        if let Some(n) = self.small(x) {
            return self.a.store_int(size, m, n);
        }
        let r = self.reg(x, S1);
        self.a.store(size, m, r);
    }
    fn copy(&mut self, to: V, from: V, n: u32) {
        if n > LARGEST_COPY_WITHOUT_A_LOOP {
            let all = [(RDI, to), (RSI, from)].map(|(r, v)| (Loc::R(r), From::V(v), T::I64)).to_vec();
            self.move_as_if_at_the_same_time(all);
            let (mut left, mut at) = (n % 8, 0);
            if n <= 4096 {
                // WHY: the processor's own way to copy takes a while to start.
                self.a.set(RCX, (n / 32) as i64);
                let l = self.a.new_label();
                self.a.label(l);
                for (o, r) in [(0, F1), (16, F2)] {
                    self.a.load16(r, M::at(RSI, o));
                    self.a.store16(M::at(RDI, o), r);
                }
                self.a.lea(RSI, M::at(RSI, 32));
                self.a.lea(RDI, M::at(RDI, 32));
                self.a.alu_int(Alu::Sub, 4, RCX, 1);
                self.a.jcc(NE, l);
                if n % 32 >= 16 {
                    self.a.load16(F1, M::at(RSI, 0));
                    self.a.store16(M::at(RDI, 0), F1);
                    at = 16;
                }
                left = n % 16;
            } else {
                self.a.set(RCX, (n / 8) as i64);
                self.a.code.extend([0xf3, 0x48, 0xa5]);
            }
            while left > 0 {
                let s = if left >= 8 { 8 } else if left >= 4 { 4 } else if left >= 2 { 2 } else { 1 };
                self.a.load_with_zeros_above(s as u64, S1, M::at(RSI, at));
                self.a.store(s as u64, M::at(RDI, at), S1);
                at += s;
                left -= s as u32;
            }
            return;
        }
        let p = self.mem(from, 0, S1);
        let q = self.mem(to, 0, S2);
        // WHY: what is on the stack was mostly put there just now, a field at a time. Asking for more than one of them at once would have to wait until all of them have arrived in memory.
        let parts = n <= 64 && matches!(self.f.op(from), Op::Slot(..));
        let mut at = 0;
        while at < n {
            let left = n - at;
            // WHY: the end can be copied twice, which is less than many small steps.
            let (s, o) = match left {
                _ if parts => (1 << left.min(8).ilog2(), at),
                16.. => (16, at),
                9.. if n >= 16 => (16, n - 16),
                8.. => (8, at),
                5.. if n >= 8 => (8, n - 8),
                4.. => (4, at),
                2.. => (2, at),
                _ => (1, at),
            };
            let (p, q) = (p.plus(o as i32), q.plus(o as i32));
            match s {
                16 => {
                    self.a.load16(F1, p);
                    self.a.store16(q, F1);
                }
                8 | 4 => {
                    self.a.fractions_mem(fractions::LOAD, s, F1, p);
                    self.a.fractions_mem(fractions::STORE, s, F1, q);
                }
                _ => {
                    // WHY: small ones go through a register that no address is in, if there is one.
                    let r = [S1, S2].into_iter().find(|r| !uses(p, *r) && !uses(q, *r));
                    if let Some(r) = r {
                        self.a.load_with_zeros_above(s, r, p);
                        self.a.store(s, q, r);
                    } else {
                        let r = [RAX, RCX, RDX].into_iter().find(|r| !uses(p, *r) && !uses(q, *r)).unwrap();
                        self.a.push(r);
                        let up = |m: M| if m.base == Base::OwnFrame { m.plus(8) } else { m };
                        self.a.load_with_zeros_above(s, r, up(p));
                        self.a.store(s, up(q), r);
                        self.a.pop(r);
                    }
                }
            }
            at = o + s as u32;
        }
    }
    fn atomic(&mut self, v: V, a: At, p: V, x: V, y: V) {
        let t = if a == At::Store { self.t(x) } else { self.t(v) };
        let size = t.size();
        let pre = if size == 2 { 0x66 } else { 0 };
        let wide = size == 8;
        let small = size == 1;
        let m = self.mem(p, 0, S2);
        match a {
            At::Load => {
                let d = self.to(v);
                self.a.load_with_zeros_above(size, d, m);
                self.done(v, d);
            }
            At::Store => {
                let r = self.reg(x, S1);
                self.a.store(size, m, r);
            }
            At::Swap => {
                self.into(S1, x);
                self.a.rm(pre, wide, &[0x86 | !small as u8], S1, m, small, 0);
                self.done(v, S1);
            }
            At::Add => {
                self.into(S1, x);
                self.a.b(0xf0);
                self.a.rm(pre, wide, &[0x0f, 0xc0 | !small as u8], S1, m, small, 0);
                self.done(v, S1);
            }
            At::Cas => {
                self.into(RAX, x);
                let r = self.reg(y, S1);
                self.a.b(0xf0);
                self.a.rm(pre, wide, &[0x0f, 0xb0 | !small as u8], r, m, small, 0);
                self.done(v, RAX);
            }
        }
    }
    fn call(&mut self, v: V, c: u32, next: Option<V>) {
        let c = &self.f.calls[c as usize];
        let places = args(c.abi, c.args.iter().map(|a| self.t(*a)));
        for (k, r) in self.p.saves.get(&v).into_iter().flatten().enumerate() {
            let m = self.spill(self.p.spills + k as u32);
            if *r >= X { self.a.fractions_mem(fractions::STORE, 8, *r, m) } else { self.a.store(8, m, *r) }
        }
        let line = c.args.last().and_then(|a| self.small(*a)).filter(|n| *n > 0 && matches!(c.to, Callee::Global(g) if outer().is_some_and(|o| (o.tells_the_line_that_it_is_given_last)(g))));
        // WHY: first what goes on the stack, while everything is still where it was.
        for (k, (a, l)) in c.args.iter().zip(&places).enumerate() {
            if let Loc::S(s) = l {
                let m = M::frame(*s as i32 * 8);
                if self.t(*a).is_float() {
                    let r = self.reg(*a, F1);
                    self.a.fractions_mem(fractions::STORE, 8, r, m);
                } else if let Some(n) = self.small(*a) {
                    self.a.store_int(8, m, n);
                    if line.is_some() && k + 1 == places.len() {
                        self.the_last_four_bytes_are_the_line_of_a_panic();
                    }
                } else {
                    let r = self.reg(*a, S1);
                    self.a.store(8, m, r);
                }
            }
        }
        let mut moves: Vec<(Loc, From, T)> = c.args.iter().zip(&places).filter(|x| matches!(x.1, Loc::R(_))).map(|(a, l)| (*l, From::V(*a), self.t(*a))).collect();
        // WHY: others expect small numbers to fill at least 32 bits.
        let small: Vec<(R, u64)> = c.args.iter().zip(&places).filter(|x| c.abi != Abi::Own && self.wide(*x.0) < 4).filter_map(|(a, l)| if let Loc::R(r) = l { Some((*r, self.wide(*a))) } else { None }).collect();
        match c.to {
            Callee::Global(g) => {
                let last = moves.pop_if(|_| line.is_some() && matches!(places.last(), Some(Loc::R(_))));
                self.move_as_if_at_the_same_time(moves);
                if let (Some((Loc::R(r), ..)), Some(n)) = (last, line) {
                    self.a.set(r, n as i64);
                    self.the_last_four_bytes_are_the_line_of_a_panic();
                }
                for (r, n) in small {
                    self.a.extend(false, n, 4, r, r);
                }
                if self.goes_on_there {
                    self.leave_frame();
                    return self.a.go_on_in(g);
                }
                self.a.call(g);
            }
            Callee::Ptr(p) => {
                let table = read_by_the_step_that_uses_it(self.f, &self.p.fold, p).map(|(t, o)| (t, o, self.loc(t)));
                let at = match table {
                    Some((_, o, Loc::R(r))) if !(self.goes_on_there && self.saved.contains(&r)) && !moves.iter().any(|m| m.0 == Loc::R(r)) => Some(M::at(r, o)),
                    Some((t, o, _)) => {
                        moves.push((Loc::R(RAX), From::V(t), T::I64));
                        Some(M::at(RAX, o))
                    }
                    None => {
                        moves.push((Loc::R(RAX), From::V(p), T::I64));
                        None
                    }
                };
                self.move_as_if_at_the_same_time(moves);
                for (r, n) in small {
                    self.a.extend(false, n, 4, r, r);
                }
                let how = if self.goes_on_there {
                    self.leave_frame();
                    4
                } else {
                    2
                };
                match at {
                    Some(m) => self.a.rm(0, false, &[0xff], how, m, false, 0),
                    None => self.a.rr(0, false, &[0xff], how, RAX, false),
                }
                if self.goes_on_there {
                    return;
                }
            }
        }
        if c.rets.0 != T::No {
            let r = rets(c.rets);
            let mut back: Vec<(Loc, From, T)> = self.all_places_when_made(v, From::R(r[0]), c.rets.0).collect();
            if let Some(n) = next.filter(|n| self.f.op(*n) == Op::SecondResult(v)) {
                back.extend(self.all_places_when_made(n, From::R(r[1]), c.rets.1));
            }
            self.move_as_if_at_the_same_time(back);
        }
        for (k, r) in self.p.saves.get(&v).into_iter().flatten().enumerate() {
            let m = self.spill(self.p.spills + k as u32);
            if *r >= X { self.a.fractions_mem(fractions::LOAD, 8, *r, m) } else { self.a.load_with_zeros_above(8, *r, m) }
        }
    }
    fn the_last_four_bytes_are_the_line_of_a_panic(&mut self) {
        self.a.needs.push((self.a.code.len() as u32 - 4, Need::LineOfAPanic));
    }
    fn special(&mut self, v: V, x: X86, l: u32) {
        let l = self.f.args_of_special[l as usize].clone();
        let raw = |e: &mut Emit, b: &[u8]| e.a.code.extend_from_slice(b);
        let port = |e: &mut Emit| {
            // WHY: the port is a number of 16 bits, but more doesn't hurt.
            e.into(RDX, l[0]);
        };
        match x {
            X86::Trap => raw(self, &[0x0f, 0x0b]),
            X86::Pause => raw(self, &[0xf3, 0x90]),
            X86::Rdtsc => {
                raw(self, &[0x0f, 0x31]);
                self.a.shift_int(shifts::LEFT, 8, RDX, 32);
                self.a.alu(Alu::Or, 8, RAX, RDX);
                self.done(v, RAX);
            }
            X86::In(t) => {
                port(self);
                raw(self, match t { T::I8 => &[0xec], T::I16 => &[0x66, 0xed], _ => &[0xed] });
                self.done(v, RAX);
            }
            X86::Out(t) => {
                let all = vec![(Loc::R(RDX), From::V(l[0]), T::I64), (Loc::R(RAX), From::V(l[1]), T::I64)];
                self.move_as_if_at_the_same_time(all);
                raw(self, match t { T::I8 => &[0xee], T::I16 => &[0x66, 0xef], _ => &[0xef] });
            }
            X86::Cli => raw(self, &[0xfa]),
            X86::Sti => raw(self, &[0xfb]),
            X86::Hlt => raw(self, &[0xf4]),
            X86::StiHlt => raw(self, &[0xfb, 0xf4]),
            X86::Flags => {
                raw(self, &[0x9c]);
                self.a.pop(S1);
                self.done(v, S1);
            }
            X86::ReadCr(n) => {
                self.a.rr(0, false, &[0x0f, 0x20], n, S1, false);
                self.done(v, S1);
            }
            X86::WriteCr(n) => {
                let r = self.reg(l[0], S1);
                self.a.rr(0, false, &[0x0f, 0x22], n, r, false);
            }
            X86::Rdmsr => {
                self.into(RCX, l[0]);
                raw(self, &[0x0f, 0x32]);
                self.a.shift_int(shifts::LEFT, 8, RDX, 32);
                self.a.alu(Alu::Or, 8, RAX, RDX);
                self.done(v, RAX);
            }
            X86::Wrmsr => {
                let all = vec![(Loc::R(RCX), From::V(l[0]), T::I64), (Loc::R(RAX), From::V(l[1]), T::I64)];
                self.move_as_if_at_the_same_time(all);
                self.a.mov(8, RDX, RAX);
                self.a.shift_int(shifts::RIGHT_WITH_ZEROS, 8, RDX, 32);
                raw(self, &[0x0f, 0x30]);
            }
            X86::Lgdt => {
                let m = self.mem(l[0], 0, S1);
                self.a.rm(0, false, &[0x0f, 0x01], 2, m, false, 0);
                // WHY: the code segment changes by returning into it.
                self.extended(S1, l[1], false);
                self.a.push(S1);
                // WHY: the address is that of what comes after the return, 4 bytes on.
                raw(self, &[0x4c, 0x8d, 0x1d]);
                self.a.d(4);
                self.a.push(S1);
                raw(self, &[0x48, 0xcb]);
                self.extended(S1, l[2], false);
                for s in [3u8, 0, 2, 4, 5] {
                    self.a.rr(0, false, &[0x8e], s, S1, false);
                }
            }
            X86::Lidt => {
                let m = self.mem(l[0], 0, S1);
                self.a.rm(0, false, &[0x0f, 0x01], 3, m, false, 0);
            }
            X86::Ltr => {
                let r = self.reg(l[0], S1);
                self.a.rr(0, false, &[0x0f, 0x00], 3, r, false);
            }
            X86::Invlpg => {
                let m = self.mem(l[0], 0, S1);
                self.a.rm(0, false, &[0x0f, 0x01], 7, m, false, 0);
            }
            X86::Wbinvd => raw(self, &[0x0f, 0x09]),
            X86::Cpuid => {
                self.into(S1, l[2]);
                // WHY: what goes in isn't in any of these, because they are written.
                self.into(RAX, l[0]);
                self.into(RCX, l[1]);
                raw(self, &[0x0f, 0xa2]);
                for (i, r) in [RAX, RBX, RCX, RDX].into_iter().enumerate() {
                    self.a.store(4, M::at(S1, i as i32 * 4), r);
                }
            }
            X86::Rdrand => {
                let m = self.mem(l[0], 0, S2);
                self.a.rr(0, true, &[0x0f, 0xc7], 6, S1, false);
                self.a.store(8, m, S1);
                self.a.setcc(B, S1);
                self.done(v, S1);
            }
            X86::Enter => {
                self.into(S1, l[0]);
                self.into(S2, l[1]);
                self.into(RDI, l[2]);
                self.a.mov(8, RSP, S1);
                self.a.set(RBP, 0);
                self.a.rr(0, false, &[0xff], 2, S2, false);
                raw(self, &[0x0f, 0x0b]);
            }
            X86::Switch => {
                self.into(S1, l[0]);
                self.into(S2, l[1]);
                // WHY: push rbx, rbp and r12 to r15; sub rsp, 8; stmxcsr [rsp]. A function has to give these back as they were, and how fractions are rounded too.
                raw(self, &[0x53, 0x55, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57, 0x48, 0x83, 0xec, 8, 0x0f, 0xae, 0x1c, 0x24]);
                // WHY: the call puts the address of the next step on the stack, where it goes on later. That is a jump over the rest.
                raw(self, &[0xe8, 2, 0, 0, 0, 0xeb, 0]);
                let from = self.a.code.len();
                self.a.store(8, M::at(S1, 0), RSP);
                self.a.mov(8, RSP, S2);
                raw(self, &[0xc3]);
                self.a.code[from - 1] = (self.a.code.len() - from) as u8;
                raw(self, &[0x0f, 0xae, 0x14, 0x24, 0x48, 0x83, 0xc4, 8, 0x41, 0x5f, 0x41, 0x5e, 0x41, 0x5d, 0x41, 0x5c, 0x5d, 0x5b]);
            }
            X86::Outer => {
                let all = [RDI, RSI, RDX, RCX].into_iter().zip(&l).map(|(r, v)| (Loc::R(r), From::V(*v), T::I64)).collect();
                self.move_as_if_at_the_same_time(all);
                // WHY: push rcx, rsi, the flags, rdx and rdi: `iretq` goes to where these say, as if that had been interrupted.
                raw(self, &[0x51, 0x56, 0x68, 2, 2, 0, 0, 0x52, 0x57]);
                // WHY: nothing of ours stays in a register.
                for r in (0..16).filter(|r| *r != RSP) {
                    self.a.set(r, 0);
                }
                for i in 0..16 {
                    self.a.rr(0, false, &[0x0f, 0x57], i, i, false);
                }
                raw(self, &[0x48, 0xcf]);
            }
            X86::RepMovs | X86::RepStos => {
                let second = if x == X86::RepMovs { RSI } else { RAX };
                let all = [RDI, second, RCX].into_iter().zip(&l).map(|(r, v)| (Loc::R(r), From::V(*v), T::I64)).collect();
                self.move_as_if_at_the_same_time(all);
                raw(self, if x == X86::RepMovs { &[0xf3, 0xa4] } else { &[0xf3, 0x48, 0xab] });
            }
            X86::AnyHighBitOf64 => {
                let m = self.mem(l[0], 0, S2);
                self.a.load16(F1, m);
                for k in 1..4 {
                    self.a.load16(F2, m.plus(k * 16));
                    self.a.rr(0, false, &[0x0f, 0x56], F1 - X, F2 - X, false);
                }
                self.a.rr(0x66, false, &[0x0f, 0xd7], S1, F1 - X, false);
                self.a.test(4, S1, S1);
                self.a.setcc(NE, S1);
                self.done(v, S1);
            }
            X86::WhichOf16AreSame => {
                let m = self.mem(l[0], 0, S2);
                self.a.load16(F1, m);
                let m = self.mem(l[1], 0, S2);
                self.a.load16(F2, m);
                self.a.rr(0x66, false, &[0x0f, 0x74], F1 - X, F2 - X, false);
                self.a.rr(0x66, false, &[0x0f, 0xd7], S1, F1 - X, false);
                self.done(v, S1);
            }
            X86::Are64Same => {
                // WHY: this collects every bit that differs somewhere, so that there is one question in the end.
                let t = X + 13;
                for k in 0..4 {
                    let (a, b) = if k == 0 { (F1, F2) } else { (F2, t) };
                    let m = self.mem(l[0], k * 16, S2);
                    self.a.load16(a, m);
                    let m = self.mem(l[1], k * 16, S2);
                    self.a.load16(b, m);
                    self.a.rr(0x66, false, &[0x0f, 0xef], a - X, b - X, false);
                    if k > 0 {
                        self.a.rr(0x66, false, &[0x0f, 0xeb], F1 - X, F2 - X, false);
                    }
                }
                self.a.rr(0x66, false, &[0x0f, 0x38, 0x17], F1 - X, F1 - X, false);
                self.a.setcc(E, S1);
                self.done(v, S1);
            }
            X86::GrowWebMemory => panic!("only a web page can ask for memory like this"),
            X86::Syscall | X86::Clone => {
                let all = [RAX, RDI, RSI, RDX, 10, 8, 9].into_iter().zip(&l).map(|(r, v)| (Loc::R(r), From::V(*v), T::I64)).collect();
                self.move_as_if_at_the_same_time(all);
                raw(self, &[0x0f, 0x05]);
                if x == X86::Clone {
                    // WHY: the new thread is where the answer is 0. It takes what it's to call from its own stack:
                    // test eax, eax; jne over; pop rdi; pop rax; call rax; ud2
                    raw(self, &[0x85, 0xc0, 0x75, 6, 0x5f, 0x58, 0xff, 0xd0, 0x0f, 0x0b]);
                }
                self.done(v, RAX);
            }
        }
    }


    fn end(&mut self, e: &End, next: B, floats: &[R], floats_at: i32) {
        match e {
            End::Never => {
                self.a.b(0x0f);
                self.a.b(0x0b);
            }
            End::Goto(t) => {
                let moves = self.f.blocks[t.b as usize].params.iter().zip(&t.args).map(|(p, a)| (self.p.loc[*p as usize], From::V(*a), self.t(*p))).collect();
                self.move_as_if_at_the_same_time(moves);
                if t.b != next {
                    self.a.jmp(t.b);
                }
            }
            End::If(c, x, y) => {
                let (k, more) = self.condition_for(*c);
                match more {
                    None => {
                        if x.b == next {
                            self.a.jcc(k ^ 1, y.b);
                        } else if y.b != next && self.p.often[y.b as usize] > self.p.often[x.b as usize] {
                            self.a.jcc(k ^ 1, y.b);
                            self.a.jmp(x.b);
                        } else {
                            self.a.jcc(k, x.b);
                            if y.b != next {
                                self.a.jmp(y.b);
                            }
                        }
                    }
                    Some(true) => {
                        self.a.jcc(NE, y.b);
                        self.a.jcc(P, y.b);
                        if x.b != next {
                            self.a.jmp(x.b);
                        }
                    }
                    Some(false) => {
                        self.a.jcc(NE, x.b);
                        self.a.jcc(P, x.b);
                        if y.b != next {
                            self.a.jmp(y.b);
                        }
                    }
                }
            }
            End::Switch(c, l, d) => {
                let size = self.wide(*c);
                let r = self.reg(*c, S1);
                let mut l: Vec<(i64, B)> = l.iter().map(|x| (x.0, x.1.b)).collect();
                l.sort_unstable();
                if self.bits_of_cases(*c, r, &l, d.b, next) || self.table(*c, r, &l, d.b) {
                    return;
                }
                self.find_the_case_by_halves(r, size, &l, d.b);
                if d.b != next || l.len() > 3 {
                    self.a.jmp(d.b);
                }
            }
            End::Return(l) => {
                let to = rets(self.f.rets);
                let moves = l.iter().zip(to).map(|(v, r)| (Loc::R(r), From::V(*v), self.t(*v))).collect();
                self.move_as_if_at_the_same_time(moves);
                for (i, r) in floats.iter().enumerate() {
                    self.a.load16(*r, M::frame(floats_at + i as i32 * 16));
                }
                self.leave_frame();
                self.a.b(0xc3);
            }
        }
    }
    fn bits_of_cases(&mut self, c: V, r: R, l: &[(i64, B)], other: B, next: B) -> bool {
        let (Some(first), Some(last)) = (l.first(), l.last()) else { return false };
        let n = last.0.wrapping_sub(first.0) as u64;
        let mut to: Vec<(B, u64)> = vec![];
        if l.len() < 3 || n > 63 || i32::try_from(first.0).is_err() {
            return false;
        }
        for (k, b) in l {
            let bit = 1 << k.wrapping_sub(first.0);
            match to.iter_mut().find(|t| t.0 == *b) {
                Some(t) => t.1 |= bit,
                None => to.push((*b, bit)),
            }
        }
        if to.len() * 3 > l.len() || to.len() > 3 {
            return false;
        }
        let size = self.wide(c).max(4);
        self.number_of_case(c, r, first.0);
        self.a.alu_int(Alu::Cmp, size, S1, n as i32);
        let in_a_row = to.len() == 1 && l.len() as u64 == n + 1;
        if in_a_row {
            self.a.jcc(6, to[0].0);
        } else {
            self.a.jcc(7, other);
            for (b, bits) in to {
                let size = if n < 32 { 4 } else { 8 };
                self.a.set(S2, bits as i64);
                self.a.rr(0, size == 8, &[0x0f, 0xa3], S1, S2, false);
                self.a.jcc(B, b);
            }
        }
        if other != next {
            self.a.jmp(other);
        }
        true
    }
    fn number_of_case(&mut self, c: V, r: R, first: i64) {
        let size = self.wide(c);
        // WHY: the numbers are kept with their sign, so what is taken away may leave more than fits.
        if first >= 0 && size < 4 && has_zeros_in_front(self.f, c) {
            self.a.rm(0, false, &[0x8d], S1, M::at(r, -(first as i32)), false, 0);
        } else if first == 0 {
            if size < 4 { self.a.extend(false, size, 4, S1, r) } else { self.a.mov(size, S1, r) }
        } else {
            if size < 4 { self.a.extend(true, size, 4, S1, r) } else { self.a.mov(size, S1, r) }
            self.a.alu_int(Alu::Sub, size.max(4), S1, first as i32);
        }
    }
    fn table(&mut self, c: V, r: R, l: &[(i64, B)], other: B) -> bool {
        let (Some(first), Some(last)) = (l.first(), l.last()) else { return false };
        let n = last.0.wrapping_sub(first.0) as u64;
        if l.len() < 5 || n > l.len() as u64 * 4 || i32::try_from(first.0).is_err() {
            return false;
        }
        let size = self.wide(c);
        let mut to = vec![other; n as usize + 1];
        l.iter().for_each(|(k, b)| to[k.wrapping_sub(first.0) as usize] = *b);
        self.number_of_case(c, r, first.0);
        self.a.alu_int(Alu::Cmp, size.max(4), S1, n as i32);
        self.a.jcc(7, other);
        self.a.jump_by_table(S1, S2, to);
        true
    }
    // WHY: if it's none of the cases, it goes on after this.
    fn find_the_case_by_halves(&mut self, r: R, size: u64, l: &[(i64, B)], other: B) {
        let one = |e: &mut Emit, n: i64| {
            if let Ok(n) = i32::try_from(n) {
                if n == 0 { e.a.test(size, r, r) } else { e.a.alu_int(Alu::Cmp, size, r, n) }
            } else {
                e.a.set(S2, n);
                e.a.alu(Alu::Cmp, size, r, S2);
            }
        };
        if l.len() <= 3 {
            for (n, b) in l {
                one(self, *n);
                self.a.jcc(E, *b);
            }
            return;
        }
        let mid = l.len() / 2;
        one(self, l[mid].0);
        self.a.jcc(E, l[mid].1);
        let right = self.a.new_label();
        self.a.jcc(15, right);
        self.find_the_case_by_halves(r, size, &l[..mid], other);
        self.a.jmp(other);
        self.a.label(right);
        self.find_the_case_by_halves(r, size, &l[mid + 1..], other);
    }
    // WHY: everything has to be as it was afterwards. The function can change that on purpose: right below what it's given are rax, rcx, rdx, rsi, rdi and r8 to r11, down from there (below the number, if there is one).
    fn interrupt(&mut self, me: Gid) -> Option<u32> {
        let numbered = self.f.has_error_code;
        const ALL: [R; 9] = [RAX, RCX, RDX, RSI, RDI, 8, 9, 10, 11];
        for r in ALL {
            self.a.push(r);
        }
        // WHY: 40 bytes come from the processor, maybe 8 for the number, and 72 from here. This makes it a multiple of 16.
        let pad = if numbered { 8 } else { 0 };
        let room = 256 + pad;
        self.a.alu_int(Alu::Sub, 8, RSP, room);
        for i in 0..16 {
            self.a.store16(M::frame(i * 16), X + i as R);
        }
        let top = room + 72;
        if numbered {
            self.a.load_with_zeros_above(8, RSI, M::frame(top));
        }
        self.a.lea(RDI, M::frame(top + numbered as i32 * 8));
        self.a.b(0xfc);
        // WHY: this calls what comes right after this part, and how far that is gets known once the rest of it is written.
        self.a.b(0xe8);
        self.a.needs.push((self.a.code.len() as u32, Need::Near(me, -1, CountedFrom::BytesAfterThese(0))));
        self.a.d(0);
        for i in 0..16 {
            self.a.load16(X + i as R, M::frame(i * 16));
        }
        self.a.alu_int(Alu::Add, 8, RSP, room);
        for r in ALL.into_iter().rev() {
            self.a.pop(r);
        }
        if numbered {
            self.a.alu_int(Alu::Add, 8, RSP, 8);
        }
        self.a.b(0x48);
        self.a.b(0xcf);
        let l = self.a.new_label();
        self.a.label(l);
        Some(l)
    }
}
fn uses(m: M, r: R) -> bool {
    m.base == Base::R(r) || m.index.is_some_and(|i| i.0 == r)
}
