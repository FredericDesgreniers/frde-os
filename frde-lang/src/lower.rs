use crate::{
    ast::{self, BinOp},
    defs::*,
    globals::*,
    infer::{FnTrait, closure},
    ir::{self, *},
    layout::*,
    mir::{self, Agg, Con, Pj, Place, Rv, Step, Val},
    mono::*,
    pieces::{sources, Pieces},
    said,
    ty::*,
    util::*,
};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug)]
pub enum Vl {
    No,
    One(V),
    Two(V, V),
    Mem(V, i32, La),
}
#[derive(Clone, Copy)]
struct Pl {
    at: V,
    off: i32,
    // WHY: what comes along with a pointer to it, a length or a table, says how large it is. It's `NONE` where the type says it.
    meta: V,
    ty: Ty,
}
pub struct Build {
    pub f: Func,
    pub cur: B,
    args: Tys,
    pub at: Span,
    pub heard: said::Heard,
    only_runs_while_compiling: bool,
}
impl Build {
    fn new(args: Tys, at: Span) -> Build {
        let mut b = Build { f: Func::new(), cur: 0, args, at, heard: said::Heard::default(), only_runs_while_compiling: false };
        b.block();
        b
    }

    fn done(self) -> Lowered {
        Lowered { f: self.f, heard: self.heard }
    }
    // WHY: what was done to know a constant counts as if it was done here.
    fn value(&mut self, i: Inst) -> Option<&'static Blob> {
        let v = crate::run::value(i, self.at)?;
        self.heard.with(&v.heard);
        Some(&v.blob)
    }

    pub fn block(&mut self) -> B {
        self.f.blocks.push(ir::Block { params: vec![], all: vec![], end: ir::End::Never, cold: false });
        self.f.blocks.len() as B - 1
    }
    fn param(&mut self, b: B, t: T) -> V {
        let n = self.f.blocks[b as usize].params.len() as u32;
        let v = self.f.add(Op::Param(n), t);
        self.f.blocks[b as usize].params.push(v);
        v
    }
    pub fn put(&mut self, mut op: Op, t: T) -> V {
        if let Some(v) = self.f.known_or_made_simpler(&mut op, t) {
            return v;
        }
        let v = self.f.add(op, t);
        if !op.has_no_block() && op != Op::Gone {
            self.f.blocks[self.cur as usize].all.push(v);
        }
        v
    }
    fn end(&mut self, e: ir::End) {
        self.f.blocks[self.cur as usize].end = e;
    }
    pub fn never_goes_on_from_here(&mut self) {
        self.end(ir::End::Never);
        self.cur = self.block();
    }
    fn goto(&mut self, b: B) {
        self.end(ir::End::Goto(To::new(b)))
    }
    fn int(&mut self, t: T, n: i64) -> V {
        self.f.int(t, n)
    }
    pub fn word(&mut self, n: u64) -> V {
        self.f.int(T::I64, n as i64)
    }
    pub fn bin(&mut self, b: Bin, x: V, y: V) -> V {
        let t = self.f.t(x);
        self.put(Op::Bin(b, x, y), t)
    }
    pub fn cmp(&mut self, c: Cc, x: V, y: V) -> V {
        self.put(Op::Cmp(c, x, y), T::I8)
    }
    fn conv(&mut self, c: Conv, x: V, t: T) -> V {
        self.put(Op::Conv(c, x), t)
    }
    pub fn resize(&mut self, x: V, signed: bool, t: T) -> V {
        let from = self.f.t(x);
        match from.size().cmp(&t.size()) {
            std::cmp::Ordering::Equal => x,
            std::cmp::Ordering::Greater => self.conv(Conv::Cut, x, t),
            _ => self.conv(if signed { Conv::SignExtend } else { Conv::ZeroExtend }, x, t),
        }
    }
    fn not(&mut self, x: V) -> V {
        let one = self.int(T::I8, 1);
        self.bin(Bin::Xor, x, one)
    }
    fn and(&mut self, x: V, y: V) -> V {
        self.bin(Bin::And, x, y)
    }
    pub fn select(&mut self, c: V, x: V, y: V) -> V {
        let t = self.f.t(x);
        self.put(Op::Select(c, x, y), t)
    }
    pub fn global(&mut self, g: Gid) -> V {
        self.f.add(Op::Global(g, 0), T::I64)
    }
    pub fn addr(&mut self, at: V, off: i32) -> V {
        if off == 0 {
            return at;
        }
        let n = self.word(off as i64 as u64);
        self.bin(Bin::Add, at, n)
    }
    fn note_that_it_goes_to(&mut self, o: SaidOfNumber, x: V) {
        if o != SaidOfNumber::NOTHING {
            self.put(Op::Note(o, x), T::No);
        }
    }
    // WHY: `of_field` is the name of the field that the value was in.
    fn say_what_its_type_says(&mut self, v: Vl, t: Ty, of_field: SaidOfNumber) {
        let mut one = |x: V, at: u64| {
            if matches!(self.f.op(x), Op::Load(..) | Op::Param(_) | Op::Call(_) | Op::SecondResult(_)) {
                self.f.all[x as usize].of = if of_field != SaidOfNumber::NOTHING { of_field } else { said::part(t, at) };
            }
        };
        match (v, layout(t).shape) {
            (Vl::One(x), _) => one(x, 0),
            (Vl::Two(x, y), Shape_::Two(_, _, at)) => {
                one(x, 0);
                one(y, at);
            }
            (Vl::Two(_pointer, meta), _) => one(meta, 8),
            _ => {}
        }
    }
    fn field_at(&self, vars: &Locals, p: Place) -> SaidOfNumber {
        let [before @ .., (Pj::Field(i), t)] = p.path else { return SaidOfNumber::NOTHING };
        let (v, before) = match before {
            [before @ .., (Pj::AsVariant(v), _)] => (*v, before),
            _ => (0, before),
        };
        let parent = before.last().map_or(vars.at[p.local as usize].1, |l| self.ty(l.1));
        said::field(parent, v, *i, self.ty(*t))
    }
    fn load(&mut self, at: V, off: i32, t: T) -> V {
        self.put(Op::Load(at, off), t)
    }
    fn store(&mut self, at: V, off: i32, v: V) {
        self.put(Op::Store(at, off, v), T::No);
    }
    pub fn room(&mut self, l: La) -> V {
        let s = self.f.slot(l.size, l.align);
        self.f.slots[s as usize].used_bytes = l.bytes_with_meaning;
        self.f.add(Op::Slot(s, 0), T::I64)
    }
    pub fn load_as(&mut self, at: V, off: i32, l: La) -> Vl {
        match l.shape {
            Shape_::Nothing => Vl::No,
            Shape_::One(t) => Vl::One(self.load(at, off, t)),
            Shape_::Two(t, u, o) => {
                let x = self.load(at, off, t);
                Vl::Two(x, self.load(at, off + o as i32, u))
            }
            Shape_::Memory => Vl::Mem(at, off, l),
        }
    }
    pub fn store_as(&mut self, at: V, off: i32, l: La, v: Vl) {
        match (v, l.shape) {
            (Vl::No, _) => {}
            (Vl::One(x), _) => self.store(at, off, x),
            (Vl::Two(x, y), Shape_::Two(_, _, o)) => {
                self.store(at, off, x);
                self.store(at, off + o as i32, y);
            }
            (Vl::Two(..), _) => unreachable!(),
            (Vl::Mem(from, o, _), _) => {
                let to = self.addr(at, off);
                let from = self.addr(from, o);
                self.put(Op::CopyApartOrSame(to, from, l.size as u32), T::No);
            }
        }
    }
    fn ty(&self, t: Ty) -> Ty {
        put(t, self.args)
    }
    fn check(&mut self, bad: V, what: u8) {
        self.put(Op::StopIf(bad, what, self.at), T::No);
    }
    fn repeat_by_doubling(&mut self, at: V, el: La, x: Vl, n: u64) {
        self.store_as(at, 0, el, x);
        let mut done = 1;
        while done < n {
            let more = done.min(n - done);
            let (to, size) = (self.word(done * el.size), self.word(more * el.size));
            let to = self.bin(Bin::Add, at, to);
            self.put(Op::CopyOverlapping(to, at, size), T::No);
            done += more;
        }
    }
    pub fn loop_over(&mut self, n: V, f: impl FnOnce(&mut Build, V)) {
        let (head, inner, out) = (self.block(), self.block(), self.block());
        let zero = self.word(0);
        self.end(ir::End::Goto(To { b: head, args: vec![zero] }));
        let i = self.param(head, T::I64);
        self.cur = head;
        let more = self.cmp(Cc::LtU, i, n);
        self.end(ir::End::If(more, To::new(inner), To::new(out)));
        self.cur = inner;
        f(self, i);
        let one = self.word(1);
        let next = self.bin(Bin::Add, i, one);
        self.end(ir::End::Goto(To { b: head, args: vec![next] }));
        self.cur = out;
    }

    fn registers_for_a_call(&mut self, v: Vl, abi: Abi, to: &mut Vec<V>) {
        match v {
            Vl::No => {}
            Vl::One(x) => to.push(x),
            Vl::Two(x, y) => to.extend([x, y]),
            Vl::Mem(at, off, l) if abi == Abi::Own && !l.passed_as.is_empty() => {
                for (o, t) in &l.passed_as {
                    let v = self.load(at, off + *o as i32, *t);
                    to.push(v);
                }
            }
            Vl::Mem(at, off, _) => {
                let v = self.addr(at, off);
                to.push(v)
            }
        }
    }
    fn call(&mut self, to: Callee, vals: &[Vl], ret: Ty, dest: Option<(V, i32)>, abi: Abi, never: bool) -> Vl {
        let mut args = vec![];
        let l = layout(ret);
        let mut place = None;
        if l.shape == Shape_::Memory && !never {
            let (at, off) = dest.unwrap_or_else(|| (self.room(l), 0));
            let p = self.addr(at, off);
            args.push(p);
            place = Some((at, off));
        }
        for v in vals {
            self.registers_for_a_call(*v, abi, &mut args);
        }
        let rets = match l.shape {
            Shape_::One(t) if !never => (t, T::No),
            Shape_::Two(t, u, _) if !never => (t, u),
            _ => (T::No, T::No),
        };
        self.f.calls.push(Call { to, args, rets, abi, never_returns: never, effect: EffectOnMemory::ALL, at: self.at });
        let c = self.put(Op::Call(self.f.calls.len() as u32 - 1), rets.0);
        if never {
            self.end(ir::End::Never);
            self.cur = self.block();
            return Vl::No;
        }
        let v = match l.shape {
            Shape_::Nothing => Vl::No,
            Shape_::One(_) => Vl::One(c),
            Shape_::Two(_, u, _) => Vl::Two(c, self.put(Op::SecondResult(c), u)),
            Shape_::Memory => {
                let (at, off) = place.unwrap();
                return Vl::Mem(at, off, l);
            }
        };
        if let Some((at, off)) = dest {
            self.store_as(at, off, l, v);
        }
        v
    }
    pub fn call_inst(&mut self, i: Inst, vals: &[Vl], ret: Ty, dest: Option<(V, i32)>) -> Vl {
        let (abi, never) = match i {
            Inst::Fn(f, _) => (func(f).abi, ret.is_never()),
            _ => (Abi::Own, ret.is_never()),
        };
        self.call(Callee::Global(code(i)), vals, ret, dest, abi, never)
    }
    fn copy_that_may_change(&mut self, v: Vl, l: La) -> Vl {
        if let Vl::Mem(..) = v {
            let r = self.room(l);
            self.store_as(r, 0, l, v);
            return Vl::Mem(r, 0, l);
        }
        v
    }
    fn call_by_its_fn_trait(&mut self, k: FnTrait, t: Ty, me: Vl, args: &[(Ty, Vl)], ret: Ty, dest: Option<(V, i32)>) -> Vl {
        let vals = |first: Option<Vl>| first.into_iter().chain(args.iter().map(|a| a.1)).collect::<Vec<_>>();
        match *t {
            Kind::FnDef(f, a) => {
                let never = ret.is_never();
                self.call_fn(f, a, &vals(None), args.iter().map(|a| a.0).collect(), ret, dest, never)
            }
            Kind::Fn(abi, all, _) => {
                if abi.abi != Abi::Own {
                    self.heard.foreign(all, ret);
                }
                let p = match (k, me) {
                    (FnTrait::FnOnce, Vl::One(p)) => p,
                    (_, Vl::One(at)) => self.load(at, 0, T::I64),
                    _ => unreachable!(),
                };
                self.call(Callee::Ptr(p), &vals(None), ret, dest, abi.abi, ret.is_never())
            }
            Kind::Ref(_, u) => {
                let l = layout(t);
                let inner = match (k, me) {
                    (FnTrait::FnOnce, v) => v,
                    (_, Vl::One(at)) => self.load_as(at, 0, l),
                    _ => unreachable!(),
                };
                // WHY: the reference can be given to whatever asks for one.
                let how = if let Kind::Ref(true, _) = *t { FnTrait::FnMut } else { FnTrait::Fn };
                self.call_by_its_fn_trait(how, u, inner, args, ret, dest)
            }
            Kind::Closure(c, a) => {
                let own = *closure(c).kind.get().unwrap();
                let l = layout(t);
                let i = Inst::Closure(c, a);
                match (k, own) {
                    (FnTrait::FnOnce, FnTrait::FnOnce) => self.call_inst(i, &vals(Some(me)), ret, dest),
                    (FnTrait::FnOnce, _) => {
                        let at = match me {
                            Vl::Mem(at, off, _) => self.addr(at, off),
                            v => {
                                let r = self.room(l);
                                self.store_as(r, 0, l, v);
                                r
                            }
                        };
                        let v = self.call_inst(i, &vals(Some(Vl::One(at))), ret, dest);
                        self.drop_at(at, NONE, t);
                        v
                    }
                    (_, FnTrait::FnOnce) => unreachable!("{t} can only be called once"),
                    _ => self.call_inst(i, &vals(Some(me)), ret, dest),
                }
            }
            Kind::Dyn(_) => {
                let (at, table) = match me {
                    Vl::Two(a, b) => (a, b),
                    _ => unreachable!(),
                };
                let tr = match k {
                    FnTrait::Fn => t_fn(),
                    FnTrait::FnMut => t_fn_mut(),
                    FnTrait::FnOnce => t_fn_once(),
                };
                let n = methods(t).iter().position(|m| m.0 == trait_(tr).fns[0].1).unwrap();
                let p = self.load(table, 24 + n as i32 * 8, T::I64);
                self.call(Callee::Ptr(p), &vals(Some(Vl::One(at))), ret, dest, Abi::Own, ret.is_never())
            }
            // WHY: a type with an impl of its own gets all arguments in one.
            _ => {
                let all = Ty::tuple(&args.iter().map(|a| a.0).collect::<Vec<_>>());
                let l = layout(all);
                let r = self.room(l);
                let fields: Vec<(u32, La, Vl)> = args.iter().enumerate().map(|(i, (t, v))| (i as u32, layout(*t), *v)).collect();
                self.put_fields_together(r, 0, all, 0, &fields);
                let v = self.load_as(r, 0, l);
                let tr = match k {
                    FnTrait::Fn => t_fn(),
                    FnTrait::FnMut => t_fn_mut(),
                    FnTrait::FnOnce => t_fn_once(),
                };
                match reach(trait_(tr).fns[0].1, list(&[t, all])) {
                    Reach::Inst(i) => self.call_inst(i, &[me, v], ret, dest),
                    r => unreachable!("{r:?}"),
                }
            }
        }
    }
    fn call_fn(&mut self, f: u32, args: Tys, vals: &[Vl], tys: Vec<Ty>, ret: Ty, dest: Option<(V, i32)>, never: bool) -> Vl {
        match reach(f, args) {
            Reach::Inst(Inst::Ctor(a, v, args)) => {
                let t = mk(Kind::Adt(a, args));
                let l = layout(t);
                let (at, off) = dest.unwrap_or_else(|| (self.room(l), 0));
                let fields: Vec<(u32, La, Vl)> = vals.iter().enumerate().map(|(i, v)| (i as u32, layout(tys[i]), *v)).collect();
                self.put_fields_together(at, off, t, v, &fields);
                self.load_as(at, off, l)
            }
            Reach::Inst(i) => self.call_inst(i, vals, ret, dest),
            Reach::Foreign(f) => {
                let it = func(f);
                self.heard.foreign(&tys, ret);
                let name = ast::attr(it.ast.attrs, kw::link_name).and_then(|a| a.toks.iter().find(|t| t.sym != kw::Empty && t.sym.str() != "=")).map_or(it.name.sym, |t| t.sym);
                self.call(Callee::Global(crate::whole::by_name_for_other_languages(name)), vals, ret, dest, it.abi, never)
            }
            Reach::InTable(n) => {
                let Vl::Two(at, table) = vals[0] else { unreachable!() };
                let p = self.load(table, 24 + n as i32 * 8, T::I64);
                let mut all = vec![Vl::One(at)];
                all.extend_from_slice(&vals[1..]);
                // WHY: arguments that come in one are given one by one to what is behind the table.
                if let Kind::Dyn(_) = *args[0] {
                    if let Owner::Trait(t) = func(f).owner {
                        if [t_fn(), t_fn_mut(), t_fn_once()].contains(&t) {
                            let spread = self.values_in_a_tuple(tys[1], vals[1]);
                            all.truncate(1);
                            all.extend(spread.iter().map(|a| a.1));
                        }
                    }
                }
                self.call(Callee::Ptr(p), &all, ret, dest, Abi::Own, never)
            }
            Reach::CallOfFirstArg(k, t) => {
                let spread = self.values_in_a_tuple(tys[1], vals[1]);
                self.call_by_its_fn_trait(k, t, vals[0], &spread, ret, dest)
            }
            Reach::WrittenByTheCompiler(f, args) => {
                let v = crate::own_fns::call(self, func(f).name.sym.str(), args, vals, &tys, ret);
                if let Some((at, off)) = dest {
                    self.store_as(at, off, layout(ret), v);
                }
                v
            }
        }
    }
    fn values_in_a_tuple(&mut self, t: Ty, v: Vl) -> Vec<(Ty, Vl)> {
        let Kind::Tuple(tys) = *t else { unreachable!("{t}") };
        let l = layout(t);
        let at = match v {
            Vl::Mem(at, off, _) => self.addr(at, off),
            v => {
                let r = self.room(l);
                self.store_as(r, 0, l, v);
                r
            }
        };
        tys.iter().enumerate().map(|(i, t)| (*t, self.load_as(at, l.fields_at[0][i] as i32, layout(*t)))).collect()
    }
    fn drop_at(&mut self, at: V, meta: V, t: Ty) {
        if !drops(t) {
            return;
        }
        let v = if meta == NONE { Vl::One(at) } else { Vl::Two(at, meta) };
        self.call_inst(Inst::DropInPlace(t), &[v], Ty::unit(), None);
    }

    fn put_fields_together(&mut self, at: V, off: i32, t: Ty, v: u32, fields: &[(u32, La, Vl)]) {
        let l = layout(t);
        if l.fields_at.is_empty() {
            return;
        }
        let tys = if fields.iter().any(|f| matches!(f.2, Vl::One(_))) { field_types_of(t, v) } else { &[] };
        for (i, fl, x) in fields {
            if let Vl::One(x) = *x {
                self.note_that_it_goes_to(said::field(t, v, *i, tys[*i as usize]), x);
            }
            self.store_as(at, off + l.fields_at[v as usize][*i as usize] as i32, fl, *x);
        }
        match l.tag {
            Tag::OnlyVariant(_) => {}
            Tag::Number { at: o, t: tt } => {
                let Kind::Adt(a, _) = *t else { unreachable!() };
                let n = self.int(tt, number_of_each_variant(a)[v as usize] as i64);
                self.store(at, off + o as i32, n);
            }
            Tag::Gap { at: o, t: tt, any_other: main, first_variant: from, last_variant: to, number_of_first: first } => {
                if v == main && from == to {
                    // WHY: what is told by this value is something else, so it's not this value: a reference is never zero.
                    for (i, fl, x) in fields {
                        let there = l.fields_at[v as usize][*i as usize];
                        let x = match (*x, fl.shape) {
                            (Vl::One(x), _) if there == o => x,
                            (Vl::Two(x, _), _) if there == o => x,
                            (Vl::Two(_, y), Shape_::Two(_, _, second)) if there + second == o => y,
                            _ => continue,
                        };
                        if self.f.t(x) == tt && !tt.is_float() && !self.f.op(x).has_no_block() {
                            let n = self.int(tt, first as i64);
                            let c = self.cmp(Cc::Eq, x, n);
                            self.put(Op::StopIf(c, CANNOT_FAIL, self.at), T::No);
                        }
                    }
                }
                if v != main {
                    let n = self.int(if tt.is_float() { T::int(tt.size()) } else { tt }, first.wrapping_add((v.wrapping_sub(from)) as u64) as i64);
                    self.store(at, off + o as i32, n);
                }
            }
        }
    }
    fn place_of_its_variant_in_the_list(&mut self, t: Ty, l: La, mut read: impl FnMut(&mut Build, u64, T) -> V) -> V {
        match l.tag {
            Tag::OnlyVariant(v) => self.word(v as u64),
            Tag::Number { at, t: tt } => {
                let Kind::Adt(a, _) = *t else { unreachable!() };
                let nums = number_of_each_variant(a);
                let v = read(self, at, tt);
                let first = nums[0];
                if nums.iter().enumerate().all(|(i, n)| *n == first + i as i128) {
                    let wide = self.resize(v, first < 0, T::I64);
                    let n = self.word(first as u64);
                    return self.bin(Bin::Sub, wide, n);
                }
                let mut out = self.word(nums.len() as u64 - 1);
                for (i, n) in nums.iter().enumerate().rev().skip(1) {
                    let n = self.int(tt, *n as i64);
                    let same = self.cmp(Cc::Eq, v, n);
                    let i = self.word(i as u64);
                    out = self.select(same, i, out);
                }
                out
            }
            Tag::Gap { at, t: tt, any_other: main, first_variant: from, last_variant: to, number_of_first: first } => {
                let v = read(self, at, tt);
                let main = self.word(main as u64);
                let first = self.int(tt, first as i64);
                if from == to {
                    let same = self.cmp(Cc::Eq, v, first);
                    let from = self.word(from as u64);
                    return self.select(same, from, main);
                }
                let rel = self.bin(Bin::Sub, v, first);
                let most = self.int(tt, (to - from) as i64);
                let inside = self.cmp(Cc::LeU, rel, most);
                let wide = self.resize(rel, false, T::I64);
                let from = self.word(from as u64);
                let n = self.bin(Bin::Add, wide, from);
                self.select(inside, n, main)
            }
        }
    }
    pub fn declared_number_of_its_variant(&mut self, t: Ty, v: Vl) -> V {
        let Kind::Adt(a, _) = *t else { return self.word(0) };
        let l = layout(t);
        let nums = number_of_each_variant(a);
        if nums.is_empty() {
            return self.word(0);
        }
        if let (Tag::Number { at, t: tt }, true) = (l.tag, nums.len() > 1) {
            let v = self.part(v, at, tt, l);
            let signed = adt(a).repr.int.map_or(nums.iter().any(|n| *n < 0) || adt(a).repr.c, |i| i.signed());
            return self.resize(v, signed, T::I64);
        }
        let n = self.place_of_its_variant_in_the_list(t, l, |b, at, t| b.part(v, at, t, l));
        if nums.iter().enumerate().all(|(i, n)| *n == i as i128) {
            return n;
        }
        let mut out = self.word(nums[nums.len() - 1] as u64);
        for (i, x) in nums.iter().enumerate().rev().skip(1) {
            let i = self.word(i as u64);
            let same = self.cmp(Cc::Eq, n, i);
            let x = self.word(*x as u64);
            out = self.select(same, x, out);
        }
        out
    }
    fn part(&mut self, v: Vl, at: u64, t: T, l: La) -> V {
        let x = match v {
            Vl::One(x) => x,
            Vl::Two(x, _) if at == 0 => x,
            Vl::Two(_, y) => y,
            Vl::Mem(m, off, _) => return self.load(m, off + at as i32, t),
            Vl::No => unreachable!("{l:?}"),
        };
        if self.f.t(x) != t { self.conv(Conv::SameBits, x, t) } else { x }
    }
    pub fn from_blob(&mut self, b: &'static Blob, l: La) -> Vl {
        let mut read = |t: T, at: u64| {
            if let Some(k) = b.links.iter().find(|k| k.0 as u64 == at) {
                return self.f.add(Op::Global(k.1, k.2 as i32), T::I64);
            }
            let mut n = [0; 8];
            n[..t.size() as usize].copy_from_slice(&b.bytes[at as usize..(at + t.size()) as usize]);
            self.f.int(t, i64::from_le_bytes(n))
        };
        match l.shape {
            Shape_::Nothing => Vl::No,
            Shape_::One(t) => Vl::One(read(t, 0)),
            Shape_::Two(t, u, o) => {
                let x = read(t, 0);
                Vl::Two(x, read(u, o))
            }
            Shape_::Memory => Vl::Mem(self.global(data(b.clone())), 0, l),
        }
    }
    pub fn size_align(&mut self, t: Ty, meta: V) -> (V, V) {
        match pointer_carries(t) {
            PointerCarries::Nothing => {
                let l = layout(t);
                (self.word(l.size), self.word(l.align))
            }
            how => {
                match *t {
                    Kind::Str => return (meta, self.word(1)),
                    Kind::Slice(e) => {
                        let l = layout(e);
                        let n = self.word(l.size);
                        return (self.bin(Bin::Mul, meta, n), self.word(l.align));
                    }
                    Kind::Dyn(_) => return (self.load(meta, 8, T::I64), self.load(meta, 16, T::I64)),
                    _ => {}
                }
                let l = layout(t);
                let fields = field_types_of(t, 0);
                let last = *fields.last().unwrap();
                let (s, a) = self.size_align(last, meta);
                let own = self.word(l.align);
                let align = if how == PointerCarries::Table {
                    let less = self.cmp(Cc::LtU, a, own);
                    self.select(less, own, a)
                } else {
                    own
                };
                let start = self.start_of_the_last_field(l.fields_at[0][fields.len() - 1], how, meta);
                let end = self.bin(Bin::Add, start, s);
                (self.up(end, align), align)
            }
        }
    }
    fn up(&mut self, n: V, align: V) -> V {
        let one = self.word(1);
        let mask = self.bin(Bin::Sub, align, one);
        let sum = self.bin(Bin::Add, n, mask);
        let mask = self.put(Op::Un(Un::Not, mask), T::I64);
        self.bin(Bin::And, sum, mask)
    }
    fn start_of_the_last_field(&mut self, at: u64, how: PointerCarries, meta: V) -> V {
        let n = self.word(at);
        if how == PointerCarries::Table && at > 0 {
            let a = self.load(meta, 16, T::I64);
            return self.up(n, a);
        }
        n
    }

    fn arith(&mut self, op: BinOp, x: Vl, y: Vl, a: Ty, b: Ty) -> Vl {
        if let (Vl::Two(x, xh), Vl::Two(y, yh)) = (x, y) {
            return self.wide(op, (x, xh), (y, yh), a);
        }
        if let (Vl::Two(x, xh), Vl::One(n)) = (x, y) {
            let n = self.resize(n, false, T::I64);
            let most = self.word(128);
            let bad = self.cmp(Cc::GeU, n, most);
            self.check(bad, 7);
            let Kind::Int(i) = *a else { unreachable!() };
            return self.wide_shift(op == BinOp::Shl, i.signed(), (x, xh), n);
        }
        let (x, y) = match (x, y) {
            (Vl::One(x), Vl::One(y)) => (x, y),
            (Vl::One(x), Vl::Two(y, _)) => (x, y),
            _ => {
                let same = matches!(op, BinOp::Eq | BinOp::Le | BinOp::Ge);
                return Vl::One(self.int(T::I8, same as i64));
            }
        };
        let t = self.f.t(x);
        let signed = match *a {
            Kind::Int(i) => i.signed(),
            Kind::Float(_) => true,
            _ => false,
        };
        if let Some(c) = compares(op, signed) {
            return Vl::One(self.cmp(c, x, y));
        }
        if t.is_float() {
            let b = match op {
                BinOp::Add => Bin::Add,
                BinOp::Sub => Bin::Sub,
                BinOp::Mul => Bin::Mul,
                BinOp::Div => Bin::DivS,
                _ => {
                    let f = lang_fn(if t == T::F64 { "fmod64" } else { "fmod32" });
                    return self.call_inst(Inst::Fn(f, &[]), &[Vl::One(x), Vl::One(y)], a, None);
                }
            };
            return Vl::One(self.bin(b, x, y));
        }
        let at = self.at;
        let v = match op {
            BinOp::And => self.bin(Bin::And, x, y),
            BinOp::Or => self.bin(Bin::Or, x, y),
            BinOp::Xor => self.bin(Bin::Xor, x, y),
            BinOp::Add => self.put(Op::CheckedBin(Bin::Add, signed, x, y, at), t),
            BinOp::Sub => self.put(Op::CheckedBin(Bin::Sub, signed, x, y, at), t),
            BinOp::Mul => self.put(Op::CheckedBin(Bin::Mul, signed, x, y, at), t),
            BinOp::Div | BinOp::Rem => {
                let div = op == BinOp::Div;
                let zero = self.int(t, 0);
                let bad = self.cmp(Cc::Eq, y, zero);
                self.check(bad, if div { 4 } else { 5 });
                if signed {
                    let (least, minus) = (self.int(t, i64::MIN >> (64 - t.size() * 8)), self.int(t, -1));
                    let p = self.cmp(Cc::Eq, y, minus);
                    let q = self.cmp(Cc::Eq, x, least);
                    let bad = self.and(p, q);
                    self.check(bad, 6);
                }
                self.bin(match (div, signed) { (true, true) => Bin::DivS, (true, _) => Bin::DivU, (_, true) => Bin::RemS, _ => Bin::RemU }, x, y)
            }
            BinOp::Shl | BinOp::Shr => {
                let yt = self.f.t(y);
                let most = self.int(yt, t.size() as i64 * 8);
                let _ = b;
                let bad = self.cmp(Cc::GeU, y, most);
                self.check(bad, 7);
                let y = self.resize(y, false, t);
                self.bin(match (op, signed) { (BinOp::Shl, _) => Bin::Shl, (_, true) => Bin::ShrS, _ => Bin::ShrU }, x, y)
            }
            _ => unreachable!(),
        };
        Vl::One(v)
    }
    pub fn add_wide(&mut self, x: (V, V), y: (V, V)) -> (V, V) {
        let lo = self.bin(Bin::Add, x.0, y.0);
        let c = self.cmp(Cc::LtU, lo, x.0);
        let c = self.resize(c, false, T::I64);
        let hi = self.bin(Bin::Add, x.1, y.1);
        (lo, self.bin(Bin::Add, hi, c))
    }
    pub fn sub_wide(&mut self, x: (V, V), y: (V, V)) -> (V, V) {
        let lo = self.bin(Bin::Sub, x.0, y.0);
        let c = self.cmp(Cc::LtU, x.0, y.0);
        let c = self.resize(c, false, T::I64);
        let hi = self.bin(Bin::Sub, x.1, y.1);
        (lo, self.bin(Bin::Sub, hi, c))
    }
    pub fn mul_wide(&mut self, x: (V, V), y: (V, V)) -> (V, V) {
        let lo = self.bin(Bin::Mul, x.0, y.0);
        let hi = self.bin(Bin::HighU, x.0, y.0);
        let p = self.bin(Bin::Mul, x.0, y.1);
        let q = self.bin(Bin::Mul, x.1, y.0);
        let hi = self.bin(Bin::Add, hi, p);
        (lo, self.bin(Bin::Add, hi, q))
    }
    pub fn does_not_fit_in_128_bits(&mut self, op: BinOp, signed: bool, x: (V, V), y: (V, V), r: (V, V)) -> V {
        let zero = self.word(0);
        match (op, signed) {
            (BinOp::Add, false) => self.wide_cmp(Cc::LtU, r, x),
            (BinOp::Sub, false) => self.wide_cmp(Cc::LtU, x, y),
            (BinOp::Add | BinOp::Sub, true) => {
                // WHY: a sum didn't fit if its sign isn't that of either. A difference, if the two have other signs and its own isn't that of the first.
                let a = self.bin(Bin::Xor, x.1, r.1);
                let b = if op == BinOp::Add { self.bin(Bin::Xor, y.1, r.1) } else { self.bin(Bin::Xor, x.1, y.1) };
                let c = self.bin(Bin::And, a, b);
                self.cmp(Cc::LtS, c, zero)
            }
            _ => {
                let f = lang_fn(if signed { "mul_spills_i128" } else { "mul_spills_u128" });
                match self.call_inst(Inst::Fn(f, &[]), &[Vl::Two(x.0, x.1), Vl::Two(y.0, y.1)], Ty::bool(), None) {
                    Vl::One(v) => v,
                    _ => unreachable!(),
                }
            }
        }
    }
    fn wide_cmp(&mut self, c: Cc, x: (V, V), y: (V, V)) -> V {
        let lo = self.cmp(match c { Cc::LtS => Cc::LtU, Cc::LeS => Cc::LeU, Cc::GtS => Cc::GtU, Cc::GeS => Cc::GeU, c => c }, x.0, y.0);
        let same = self.cmp(Cc::Eq, x.1, y.1);
        match c {
            Cc::Eq => self.and(lo, same),
            Cc::Ne => {
                let hi = self.cmp(Cc::Ne, x.1, y.1);
                self.bin(Bin::Or, lo, hi)
            }
            _ => {
                let strict = match c { Cc::LeS => Cc::LtS, Cc::GeS => Cc::GtS, Cc::LeU => Cc::LtU, Cc::GeU => Cc::GtU, c => c };
                let hi = self.cmp(strict, x.1, y.1);
                self.select(same, lo, hi)
            }
        }
    }
    pub fn wide_shift(&mut self, left: bool, signed: bool, x: (V, V), n: V) -> Vl {
        // WHY: by 64 or more, one half moves into the other. The processor only looks at the lowest six bits.
        let (sixty, one, zero) = (self.word(63), self.word(1), self.word(0));
        let (big, small) = (self.word(64), self.bin(Bin::Sub, sixty, n));
        let far = self.cmp(Cc::GeU, n, big);
        if left {
            let lo = self.bin(Bin::Shl, x.0, n);
            let over = self.bin(Bin::ShrU, x.0, one);
            let over = self.bin(Bin::ShrU, over, small);
            let hi = self.bin(Bin::Shl, x.1, n);
            let hi = self.bin(Bin::Or, hi, over);
            let hi = self.select(far, lo, hi);
            Vl::Two(self.select(far, zero, lo), hi)
        } else {
            let how = if signed { Bin::ShrS } else { Bin::ShrU };
            let hi = self.bin(how, x.1, n);
            let over = self.bin(Bin::Shl, x.1, one);
            let over = self.bin(Bin::Shl, over, small);
            let lo = self.bin(Bin::ShrU, x.0, n);
            let lo = self.bin(Bin::Or, lo, over);
            let lo = self.select(far, hi, lo);
            let end = if signed { self.bin(Bin::ShrS, x.1, sixty) } else { zero };
            Vl::Two(lo, self.select(far, end, hi))
        }
    }
    fn wide(&mut self, op: BinOp, x: (V, V), y: (V, V), a: Ty) -> Vl {
        let signed = matches!(*a, Kind::Int(i) if i.signed());
        if let Some(c) = compares(op, signed) {
            return Vl::One(self.wide_cmp(c, x, y));
        }
        let two = |(a, b)| Vl::Two(a, b);
        match op {
            BinOp::And | BinOp::Or | BinOp::Xor => {
                let b = match op { BinOp::And => Bin::And, BinOp::Or => Bin::Or, _ => Bin::Xor };
                let lo = self.bin(b, x.0, y.0);
                Vl::Two(lo, self.bin(b, x.1, y.1))
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul => {
                let r = match op { BinOp::Add => self.add_wide(x, y), BinOp::Sub => self.sub_wide(x, y), _ => self.mul_wide(x, y) };
                let bad = self.does_not_fit_in_128_bits(op, signed, x, y, r);
                self.check(bad, match op { BinOp::Add => 1, BinOp::Sub => 2, _ => 3 });
                two(r)
            }
            BinOp::Shl | BinOp::Shr => {
                let (zero, most) = (self.word(0), self.word(128));
                let p = self.cmp(Cc::GeU, y.0, most);
                let q = self.cmp(Cc::Ne, y.1, zero);
                let bad = self.bin(Bin::Or, p, q);
                self.check(bad, 7);
                self.wide_shift(op == BinOp::Shl, signed, x, y.0)
            }
            _ => {
                let div = op == BinOp::Div;
                let (zero, minus, least) = (self.word(0), self.word(!0), self.word(1 << 63));
                let bad = self.wide_cmp(Cc::Eq, y, (zero, zero));
                self.check(bad, if div { 4 } else { 5 });
                if signed {
                    let p = self.wide_cmp(Cc::Eq, y, (minus, minus));
                    let q = self.wide_cmp(Cc::Eq, x, (zero, least));
                    let bad = self.and(p, q);
                    self.check(bad, 6);
                }
                let f = lang_fn(match (div, signed) { (true, false) => "div_u128", (true, true) => "div_i128", (_, false) => "rem_u128", _ => "rem_i128" });
                self.call_inst(Inst::Fn(f, &[]), &[two(x), two(y)], a, None)
            }
        }
    }
    fn cast(&mut self, v: Vl, from: Ty, to: Ty) -> Vl {
        let lf = layout(from);
        let signed = match *from {
            Kind::Int(i) => i.signed(),
            Kind::Adt(..) => {
                let n = self.declared_number_of_its_variant(from, v);
                return self.cast(Vl::One(n), Ty::int(Int::I64), to);
            }
            _ => false,
        };
        match (*to, lf.shape) {
            (Kind::Float(_), Shape_::Two(..)) => {
                let Vl::Two(lo, hi) = v else { unreachable!() };
                let f = lang_fn(if signed { "i128_to_f64" } else { "u128_to_f64" });
                let r = self.call_inst(Inst::Fn(f, &[]), &[Vl::Two(lo, hi)], mk(Kind::Float(64)), None);
                self.cast(r, mk(Kind::Float(64)), to)
            }
            (Kind::Int(i), Shape_::One(t)) if i.size() == 16 && t.is_float() => {
                let v = self.cast(v, from, mk(Kind::Float(64)));
                let f = lang_fn(if i.signed() { "f64_to_i128" } else { "f64_to_u128" });
                self.call_inst(Inst::Fn(f, &[]), &[v], to, None)
            }
            (Kind::Int(i), Shape_::One(_)) if i.size() == 16 => {
                let Vl::One(x) = v else { unreachable!() };
                let lo = self.resize(x, signed, T::I64);
                let hi = if signed {
                    let n = self.word(63);
                    self.bin(Bin::ShrS, lo, n)
                } else {
                    self.word(0)
                };
                Vl::Two(lo, hi)
            }
            (_, Shape_::Two(..)) => {
                let Vl::Two(lo, hi) = v else { unreachable!() };
                match layout(to).shape {
                    Shape_::Two(..) => Vl::Two(lo, hi),
                    Shape_::One(t) => Vl::One(self.resize(lo, false, t)),
                    _ => unreachable!(),
                }
            }
            (Kind::Float(_), Shape_::One(t)) => {
                let Vl::One(x) = v else { unreachable!() };
                let Shape_::One(u) = layout(to).shape else { unreachable!() };
                if t.is_float() {
                    return Vl::One(self.conv(Conv::FloatToFloat, x, u));
                }
                if !signed && t == T::I64 {
                    // WHY: the processor thinks that large ones are negative. They are halved, but the last bit still counts.
                    let (one, zero) = (self.word(1), self.word(0));
                    let half = self.bin(Bin::ShrU, x, one);
                    let last = self.bin(Bin::And, x, one);
                    let half = self.bin(Bin::Or, half, last);
                    let big = self.cmp(Cc::LtS, x, zero);
                    let y = self.select(big, half, x);
                    let f = self.conv(Conv::SignedToFloat, y, u);
                    let twice = self.bin(Bin::Add, f, f);
                    return Vl::One(self.select(big, twice, f));
                }
                let wide = self.resize(x, signed, T::I64);
                Vl::One(self.conv(Conv::SignedToFloat, wide, u))
            }
            (Kind::Int(i), Shape_::One(t)) if t.is_float() => {
                let Vl::One(x) = v else { unreachable!() };
                Vl::One(self.float_to_int(x, i))
            }
            (_, Shape_::One(_)) => {
                let Vl::One(x) = v else { unreachable!() };
                match layout(to).shape {
                    Shape_::One(t) => Vl::One(self.resize(x, signed, t)),
                    s => unreachable!("{from} as {to}: {s:?}"),
                }
            }
            _ => {
                if let Kind::FnDef(..) | Kind::Closure(..) = *from {
                    let p = self.fn_ptr(from);
                    return self.cast(Vl::One(p), Ty::usize(), to);
                }
                unreachable!("{from} as {to}")
            }
        }
    }
    // WHY: what doesn't fit becomes the nearest that does, and what isn't a number becomes zero.
    fn float_to_int(&mut self, was: V, i: Int) -> V {
        let x = was;
        let t = self.f.t(x);
        let to = T::int(i.size() as u64);
        let float = |b: &mut Build, v: f64| {
            let n = if t == T::F64 { v.to_bits() as i64 } else { (v as f32).to_bits() as i32 as i64 };
            b.int(t, n)
        };
        let bits = i.size() * 8;
        let least = float(self, if i.signed() { -((1u64 << (bits - 1)) as f64) } else { 0.0 });
        // WHY: without a sign, what isn't a number becomes zero here too.
        let x = if i.signed() && bits > 16 { x } else { self.put(Op::Bin(Bin::MaxOrSecond, x, least), t) };
        let v = match bits {
            8 | 16 => {
                let most = float(self, ((1u64 << (bits - i.signed() as u32)) - 1) as f64);
                let v = self.put(Op::Bin(Bin::MinOrSecond, x, most), t);
                self.conv(Conv::FloatToSigned, v, T::I32)
            }
            32 if !i.signed() => {
                // WHY: too large for 64 bits looks like 2^63.
                let v = self.conv(Conv::FloatToSigned, x, T::I64);
                let most = self.word(u32::MAX as u64);
                let over = self.cmp(Cc::GtU, v, most);
                self.select(over, most, v)
            }
            _ if !i.signed() => {
                // WHY: below 2^63 it's as with a sign. Above, less 2^63.
                let half = float(self, 9223372036854775808.0);
                let end = float(self, 18446744073709551616.0);
                let low = self.conv(Conv::FloatToSigned, x, T::I64);
                let less = self.bin(Bin::Sub, x, half);
                let high = self.conv(Conv::FloatToSigned, less, T::I64);
                let top = self.word(1 << 63);
                let high = self.bin(Bin::Xor, high, top);
                let small = self.cmp(Cc::LtS, x, half);
                let v = self.select(small, low, high);
                let all = self.word(!0);
                let fits = self.cmp(Cc::GeS, x, end);
                self.select(fits, all, v)
            }
            // WHY: what doesn't fit looks like the smallest number.
            _ => {
                let v = self.conv(Conv::FloatToSigned, x, to);
                let end = float(self, (1u64 << (bits - 1)) as f64);
                let over = self.cmp(Cc::GeS, x, end);
                let most = self.f.int(to, i64::MAX >> (64 - bits));
                self.select(over, most, v)
            }
        };
        if !i.signed() {
            return self.resize(v, false, to);
        }
        let real = self.cmp(Cc::Eq, was, was);
        let zero = self.f.int(self.f.t(v), 0);
        let v = self.select(real, v, zero);
        self.resize(v, false, to)
    }
    fn fn_ptr(&mut self, t: Ty) -> V {
        match *t {
            Kind::FnDef(f, a) => match reach(f, a) {
                Reach::Inst(i) => self.global(code(i)),
                Reach::Foreign(f) => self.global(crate::whole::by_name_for_other_languages(func(f).name.sym)),
                r => {
                    error(self.at, format!("this function has no address ({r:?})"));
                    self.word(0)
                }
            },
            Kind::Closure(c, a) => self.global(code(Inst::ClosureAsFn(c, a))),
            _ => unreachable!("{t}"),
        }
    }
    fn what_comes_along_once_its_type_is_forgotten(&mut self, from: Ty, to: Ty, old: Option<V>) -> V {
        match (*from, *to) {
            (Kind::Array(_, n), Kind::Slice(_)) => {
                let Kind::Const(n) = *n else { unreachable!() };
                self.word(n as u64)
            }
            (Kind::Dyn(_), Kind::Dyn(_)) => {
                let (a, b) = (methods(from), methods(to));
                // WHY: the table is the same if it starts with the same functions.
                if b.iter().zip(a).any(|(x, y)| x.0 != y.0) || b.len() > a.len() {
                    error(self.at, format!("a `{from}` can't become a `{to}` yet"));
                }
                old.unwrap()
            }
            (_, Kind::Dyn(_)) => {
                let t = table(from, to);
                self.global(t)
            }
            (Kind::Ref(_, a) | Kind::Ptr(_, a), Kind::Ref(_, b) | Kind::Ptr(_, b)) => self.what_comes_along_once_its_type_is_forgotten(a, b, old),
            (Kind::Adt(_, x), Kind::Adt(_, y)) => {
                let n = (0..x.len()).rev().find(|i| x[*i] != y[*i]);
                match n {
                    Some(n) => self.what_comes_along_once_its_type_is_forgotten(x[n], y[n], old),
                    None => old.unwrap(),
                }
            }
            (Kind::Slice(_), Kind::Slice(_)) | (Kind::Str, Kind::Str) => old.unwrap(),
            _ => unreachable!("{from} to {to}"),
        }
    }
}
fn compares(op: BinOp, signed: bool) -> Option<Cc> {
    Some(match (op, signed) {
        (BinOp::Eq, _) => Cc::Eq,
        (BinOp::Ne, _) => Cc::Ne,
        (BinOp::Lt, true) => Cc::LtS,
        (BinOp::Le, true) => Cc::LeS,
        (BinOp::Gt, true) => Cc::GtS,
        (BinOp::Ge, true) => Cc::GeS,
        (BinOp::Lt, _) => Cc::LtU,
        (BinOp::Le, _) => Cc::LeU,
        (BinOp::Gt, _) => Cc::GtU,
        (BinOp::Ge, _) => Cc::GeU,
        _ => return None,
    })
}
// WHY: the functions come after how to drop it, its size and its alignment.
pub fn table(t: Ty, d: Ty) -> Gid {
    static ALL: Memo<(Ty, Ty), Gid> = Memo::new();
    if let Some(g) = ALL.get(&(t, d)) {
        return g;
    }
    let l = layout(t);
    let mut b = Blob { bytes: vec![0; 8], links: vec![], align: 8 };
    if drops(t) {
        b.links.push((0, code(Inst::DropInPlace(t)), 0));
    }
    b.bytes.extend(l.size.to_le_bytes());
    b.bytes.extend(l.align.to_le_bytes());
    for (f, args) in methods(d) {
        let i = in_table(*f, t, list(&[&[t], &args[1..]].concat()));
        b.links.push((b.bytes.len() as u32, code(i), 0));
        b.bytes.extend([0; 8]);
    }
    ALL.put((t, d), data(b))
}

pub fn in_table(f: u32, t: Ty, args: Tys) -> Inst {
    let i = match reach(f, args) {
        Reach::Inst(i) => i,
        Reach::CallOfFirstArg(k, t) => {
            let all = args[1];
            match *t {
                // WHY: what's behind the pointer is just what the closure wants.
                Kind::Closure(c, a) if k != FnTrait::FnOnce && *closure(c).kind.get().unwrap() != FnTrait::FnOnce => Inst::Closure(c, a),
                _ => Inst::CallBehindPointer(k, t, all),
            }
        }
        r => unreachable!("{r:?}"),
    };
    // WHY: an `FnOnce` gets a pointer here, and so does what gets its arguments in one.
    match (i, func(f).owner) {
        (Inst::Fn(..), Owner::Trait(tr)) if [t_fn(), t_fn_mut(), t_fn_once()].contains(&tr) => {
            let k = if tr == t_fn() { FnTrait::Fn } else if tr == t_fn_mut() { FnTrait::FnMut } else { FnTrait::FnOnce };
            Inst::CallBehindPointer(k, t, args[1])
        }
        _ => i,
    }
}

pub fn sig_of(i: Inst) -> (Vec<Ty>, Ty) {
    match i {
        Inst::Fn(f, args) => {
            let s = sig(f);
            (s.params.iter().map(|t| put(*t, args)).collect(), put(s.ret, args))
        }
        Inst::Closure(c, args) => {
            let it = closure(c);
            let me = mk(Kind::Closure(c, args));
            let me = match it.kind.get().unwrap() {
                FnTrait::FnOnce => me,
                k => me.refer(*k == FnTrait::FnMut),
            };
            let (p, r) = it.sig.get().unwrap();
            (std::iter::once(me).chain(p.iter().map(|t| put(*t, args))).collect(), put(*r, args))
        }
        Inst::DropInPlace(t) => (vec![t.ptr(true)], Ty::unit()),
        Inst::CallBehindPointer(_, t, args) => {
            let ret = settled(mk(Kind::Proj(t_fn_once(), kw::Output, list(&[t, args]))));
            let Kind::Tuple(l) = *args else { unreachable!() };
            (std::iter::once(t.ptr(true)).chain(l.iter().copied()).collect(), ret)
        }
        Inst::ClosureAsFn(c, args) => {
            let (p, r) = closure(c).sig.get().unwrap();
            (p.iter().map(|t| put(*t, args)).collect(), put(*r, args))
        }
        Inst::Ctor(a, v, args) => {
            let t = mk(Kind::Adt(a, args));
            (field_types_of(t, v).to_vec(), t)
        }
        Inst::CloneOfParts(t) => (vec![t.refer(false)], t),
        Inst::ConstOrStartOfStatic(c, args) => (vec![], put(const_ty(c), args)),
        Inst::ConstWithoutAName(b, args) => (vec![], put(b.0.vars[mir::Body::RETURNED as usize].ty, args)),
    }
}

pub struct Lowered {
    pub f: Func,
    pub heard: said::Heard,
}
// WHY: there are many times more of these than the program has in the end, so they wait for their turn in a tenth of the room.
pub struct Packed {
    bytes: Box<[u8]>,
    pub heard: said::Heard,
    pub names: Box<[Gid]>,
    pub calls_as_often_as_made: Box<[Gid]>,
    pub steps: usize,
}
// WHY: in one run of the compiler, the number of something is a name for it. Places are counted from their piece of the source, so that
// all but these names is the same the next time.
struct Itself(&'static Pieces);
const FIRST_NAME_OF_A_PLACE_IN_NO_PIECE: u64 = 1 << 32;
impl ir::LastingNames for Itself {
    fn thing(&self, g: Gid) -> Option<u64> {
        Some(g as u64)
    }
    fn said(&self, o: SaidOfNumber) -> Option<u64> {
        Some(o.n() as u64)
    }
    fn place_near(&self, s: Span) -> (u64, u32) {
        self.0.piece_and_offset(s).map_or((FIRST_NAME_OF_A_PLACE_IN_NO_PIECE | s.0 as u64, 0), |(p, by)| (p as u64, by))
    }
}
impl ir::NumbersOfNow for Itself {
    fn thing(&self, n: u64) -> Option<Gid> {
        Some(n as Gid)
    }
    fn said(&self, n: u64) -> Option<SaidOfNumber> {
        Some(SaidOfNumber::new(n as u32))
    }
    fn place(&self, n: u64) -> Option<Span> {
        Some(if n < FIRST_NAME_OF_A_PLACE_IN_NO_PIECE { Span(self.0.all[n as usize].at) } else { Span(n as u32) })
    }
}
struct ItselfOnlyIn<'a>(&'a [bool]);
impl ir::NumbersOfNow for ItselfOnlyIn<'_> {
    fn thing(&self, n: u64) -> Option<Gid> {
        ir::NumbersOfNow::thing(&Itself(sources()), n)
    }
    fn said(&self, n: u64) -> Option<SaidOfNumber> {
        ir::NumbersOfNow::said(&Itself(sources()), n)
    }
    fn place(&self, n: u64) -> Option<Span> {
        Itself(sources()).place(n).filter(|_| self.0.get(n as usize) == Some(&true))
    }
}
impl Packed {
    pub fn as_if_lowered_again(written: &[u8], was: &dyn ir::NumbersOfNow, heard: &said::Heard, names: &[Gid], calls_as_often_as_made: &[Gid], steps: usize) -> Option<Packed> {
        let bytes = ir::with_other_names(written, was, &Itself(sources()))?.if_places_have_names_themselves()?.into();
        Some(Packed { bytes, heard: heard.clone(), names: names.into(), calls_as_often_as_made: calls_as_often_as_made.into(), steps })
    }
    pub fn new(Lowered { f, heard }: Lowered) -> Packed {
        Packed {
            bytes: ir::write(&f, &Itself(sources())).expect("everything has a number").into(),
            heard,
            names: f.all.iter().filter_map(|i| if let Op::Global(g, _) = i.op { Some(g) } else { None }).collect(),
            calls_as_often_as_made: f.calls.iter().filter_map(|c| if let Callee::Global(g) = c.to { Some(g) } else { None }).collect(),
            steps: f.steps(),
        }
    }
    // WHY: two that differ only in whom they call have the same bytes after the list of whom they lead to, but for one that calls the
    // same twice where the other doesn't. Those only stay two functions.
    pub fn hash_without_whom_it_calls(&self) -> u64 {
        hash_of(&(ir::after_the_things_it_leads_to(&self.bytes), &self.names))
    }
    pub fn with_other_names(&self, by: &dyn ir::LastingNames) -> Option<ir::WithOtherNames> {
        ir::with_other_names(&self.bytes, &Itself(sources()), by)
    }
    pub fn with_other_names_if_all_its_places_are_in(&self, pieces: &[bool], by: &dyn ir::LastingNames) -> Option<ir::WithOtherNames> {
        ir::with_other_names(&self.bytes, &ItselfOnlyIn(pieces), by)
    }
    pub fn f(&self) -> Func {
        let mut from = In(&self.bytes);
        Outside::read_before_the_function(&mut from, &Itself(sources())).and_then(|out| ir::read_after_outside(from, &out)).expect("it's as it was written")
    }
}
static LOWERED: Memo<Inst, Arc<Packed>> = Memo::new();
static WRONG: Mutex<Vec<Inst>> = Mutex::new(vec![]);
pub fn is_wrong(i: Inst) -> bool {
    failed() && WRONG.lock().unwrap().contains(&i)
}
pub fn lowered(i: Inst) -> Arc<Packed> {
    LOWERED.get(&i).unwrap_or_else(|| {
        crate::ends::count_the_types_it_is_made_for(i);
        let was = LOWERED_NOW.replace(Some(i));
        let before = mistakes_of_this_thread();
        let f = crate::front::lowered(i).unwrap_or_else(|| Packed::new(lower(i)));
        if mistakes_of_this_thread() > before {
            WRONG.lock().unwrap().push(i);
        }
        let f = LOWERED.put(i, Arc::new(f));
        LOWERED_NOW.set(was);
        f
    })
}
pub fn forget(i: Inst) {
    LOWERED.take(&i);
}
fn lower(i: Inst) -> Lowered {
    let (params, ret) = sig_of(i);
    let args = match i {
        Inst::Fn(_, a) | Inst::Closure(_, a) | Inst::ClosureAsFn(_, a) | Inst::Ctor(_, _, a) | Inst::ConstOrStartOfStatic(_, a) | Inst::ConstWithoutAName(_, a) => a,
        _ => &[],
    };
    let mut b = Build::new(args, Span(0));
    let l = layout(ret);
    b.f.never_returns = ret.is_never();
    b.only_runs_while_compiling = matches!(i, Inst::ConstOrStartOfStatic(..) | Inst::ConstWithoutAName(..));
    if let Inst::Fn(f, _) = i {
        b.f.abi = func(f).abi;
        if b.f.abi != Abi::Own || crate::whole::name_for_other_languages(f).is_some() {
            b.heard.foreign(&params, ret);
        }
    }
    b.f.rets = match l.shape {
        _ if b.f.never_returns => (T::No, T::No),
        Shape_::One(t) => (t, T::No),
        Shape_::Two(t, u, _) => (t, u),
        _ => (T::No, T::No),
    };
    let to = if l.shape == Shape_::Memory && !b.f.never_returns { Some(b.param(0, T::I64)) } else { None };
    if to.is_some() {
        (b.f.address_params, b.f.params_nobody_else_uses) = (1, 1);
        b.f.first_param_is_empty_room_for_the_result = true;
    }
    let vals: Vec<Vl> = params.iter().map(|t| {
        let v = b.entry(*t);
        b.say_what_its_type_says(v, *t, SaidOfNumber::NOTHING);
        v
    }).collect();
    match i {
        Inst::Fn(f, _) => {
            let it = func(f);
            b.f.has_error_code = it.abi == Abi::Interrupt && params.len() > 1;
            if ast::has(it.ast.attrs, kw::cold) {
                b.f.effect.said_to_be_rare = true;
                b.f.inline = Inline::Never;
            }
            if let Some(a) = ast::attr(it.ast.attrs, kw::inline) {
                b.f.inline = if a.toks.iter().any(|t| t.sym.str() == "never") { Inline::Never } else { Inline::Want };
            }
            b.f.has_contract_or_proof = it.ast.role != ast::Role::Plain || it.ast.must_never_fail;
            if matches!(it.ast.role, ast::Role::OutsideOfContract | ast::Role::AsWritten) {
                b.f.inline = Inline::Always;
            }
            let Some(body) = fn_body(f) else {
                if it.ast.body.is_none() {
                    error(it.name.span, format!("`{}` has no body", inst_name(i)));
                }
                what_this_thread_makes_is_wrong();
                return b.done();
            };
            b.body(&body, vals, to, l);
        }
        Inst::Closure(c, _) => {
            b.f.inline = Inline::Want;
            b.body(&closure_body(c), vals, to, l)
        }
        Inst::ConstOrStartOfStatic(c, _) => match const_body(c) {
            Some(body) => b.body(&body, vals, to, l),
            None if konst(c).ast.value.is_none() => error(konst(c).name.span, "this constant has no value"),
            None => what_this_thread_makes_is_wrong(),
        },
        Inst::ConstWithoutAName(body, _) => b.body(body.0, vals, to, l),
        Inst::DropInPlace(t) => {
            let (at, meta) = match vals[0] {
                Vl::Two(a, m) => (a, m),
                Vl::One(a) => (a, NONE),
                _ => unreachable!(),
            };
            b.drop_glue(t, at, meta);
            b.end(ir::End::Return(vec![]));
        }
        Inst::CallBehindPointer(k, t, _) => {
            let me = match (k, vals[0]) {
                (FnTrait::FnOnce, Vl::One(p)) => b.load_as(p, 0, layout(t)),
                (_, v) => v,
            };
            let args: Vec<(Ty, Vl)> = params[1..].iter().copied().zip(vals[1..].iter().copied()).collect();
            let v = b.call_by_its_fn_trait(k, t, me, &args, ret, to.map(|t| (t, 0)));
            b.give(v);
        }
        Inst::ClosureAsFn(c, a) => {
            let t = mk(Kind::Closure(c, a));
            let me = match closure(c).kind.get().unwrap() {
                FnTrait::FnOnce => Vl::No,
                _ => Vl::One(b.room(layout(t))),
            };
            let all: Vec<Vl> = std::iter::once(me).chain(vals).collect();
            let v = b.call_inst(Inst::Closure(c, a), &all, ret, to.map(|t| (t, 0)));
            b.give(v);
        }
        Inst::Ctor(_, v, _) => {
            let fields: Vec<(u32, La, Vl)> = vals.iter().enumerate().map(|(i, v)| (i as u32, layout(params[i]), *v)).collect();
            let at = to.unwrap_or_else(|| b.room(l));
            b.put_fields_together(at, 0, ret, v, &fields);
            let v = b.load_as(at, 0, l);
            b.give(v);
        }
        Inst::CloneOfParts(t) => {
            let Vl::One(from) = vals[0] else { unreachable!() };
            let at = to.unwrap_or_else(|| b.room(l));
            if is_copy(t) {
                let v = b.load_as(from, 0, l);
                b.store_as(at, 0, l, v);
            } else {
                for (i, ft) in field_types_of(t, 0).iter().copied().enumerate() {
                    let off = l.fields_at[0][i] as i32;
                    let p = b.addr(from, off);
                    let clone = trait_(t_clone()).fns.iter().find(|f| f.0 == kw::clone).unwrap().1;
                    if is_copy(ft) {
                        let v = b.load_as(p, 0, layout(ft));
                        b.store_as(at, off, layout(ft), v);
                    } else {
                        b.call_fn(clone, list(&[ft]), &[Vl::One(p)], vec![ft.refer(false)], ft, Some((at, off)), false);
                    }
                }
            }
            let v = b.load_as(at, 0, l);
            b.give(v);
        }
    }
    b.done()
}
impl Build {
    fn give(&mut self, v: Vl) {
        let mut out = vec![];
        match v {
            Vl::One(x) => out.push(x),
            Vl::Two(x, y) => out.extend([x, y]),
            _ => {}
        }
        self.end(ir::End::Return(out));
    }
    fn entry(&mut self, t: Ty) -> Vl {
        let l = layout(t);
        let n = self.f.blocks[0].params.len();
        let (points, only, fixed) = match *t {
            Kind::Ref(true, _) => (true, true, false),
            Kind::Ref(false, u) => (true, false, nobody_changes_it_behind_a_ref(u)),
            Kind::Ptr(..) => (true, false, false),
            _ => (l.shape == Shape_::Memory && (self.f.abi != Abi::Own || l.passed_as.is_empty()), true, false),
        };
        if points && n < 63 {
            self.f.address_params |= 1 << n;
            self.f.params_nobody_else_uses |= (only as u64) << n;
            self.f.params_nobody_writes |= (fixed as u64) << n;
        }
        if pointer_carries(t) != PointerCarries::Nothing {
            return Vl::Two(self.param(0, T::I64), self.param(0, T::I64));
        }
        match l.shape {
            Shape_::Nothing => Vl::No,
            Shape_::One(t) => Vl::One(self.param(0, t)),
            Shape_::Two(t, u, _) => Vl::Two(self.param(0, t), self.param(0, u)),
            Shape_::Memory if self.f.abi == Abi::Own && !l.passed_as.is_empty() => {
                let r = self.room(l);
                for (o, t) in &l.passed_as {
                    let v = self.param(0, *t);
                    self.store(r, *o as i32, v);
                }
                Vl::Mem(r, 0, l)
            }
            Shape_::Memory => Vl::Mem(self.param(0, T::I64), 0, l),
        }
    }
    fn drop_fields(&mut self, t: Ty, v: u32, at: V, meta: V) {
        let l = layout(t);
        let fields = field_types_of(t, v);
        for (i, f) in fields.iter().enumerate() {
            if !drops(*f) {
                continue;
            }
            let how = if i + 1 == fields.len() { pointer_carries(*f) } else { PointerCarries::Nothing };
            if how != PointerCarries::Nothing {
                let o = self.start_of_the_last_field(l.fields_at[v as usize][i], how, meta);
                let p = self.bin(Bin::Add, at, o);
                self.drop_at(p, meta, *f);
            } else {
                let p = self.addr(at, l.fields_at[v as usize][i] as i32);
                self.drop_at(p, NONE, *f);
            }
        }
    }
    fn drop_glue(&mut self, t: Ty, at: V, meta: V) {
        match *t {
            Kind::Dyn(_) => {
                let f = self.load(meta, 0, T::I64);
                let zero = self.word(0);
                let some = self.cmp(Cc::Ne, f, zero);
                let (yes, out) = (self.block(), self.block());
                self.end(ir::End::If(some, To::new(yes), To::new(out)));
                self.cur = yes;
                self.call(Callee::Ptr(f), &[Vl::One(at)], Ty::unit(), None, Abi::Own, false);
                self.goto(out);
                self.cur = out;
            }
            Kind::Slice(e) | Kind::Array(e, _) => {
                let n = match *t {
                    Kind::Array(_, n) => {
                        let Kind::Const(n) = *n else { unreachable!() };
                        self.word(n as u64)
                    }
                    _ => meta,
                };
                let size = layout(e).size;
                self.loop_over(n, |b, i| {
                    let s = b.word(size);
                    let o = b.bin(Bin::Mul, i, s);
                    let p = b.bin(Bin::Add, at, o);
                    b.drop_at(p, NONE, e);
                });
            }
            Kind::Tuple(_) | Kind::Closure(..) => self.drop_fields(t, 0, at, meta),
            Kind::Adt(a, args) if adt(a).lang.is_some_and(|l| l.str() == "box") => {
                let u = args[0];
                let p = self.load(at, 0, T::I64);
                let m = if pointer_carries(u) != PointerCarries::Nothing { self.load(at, 8, T::I64) } else { NONE };
                self.drop_at(p, m, u);
                self.free(u, p, m);
            }
            Kind::Adt(a, _) => {
                if let Some(i) = drop_impl(t) {
                    let v = if meta == NONE { Vl::One(at) } else { Vl::Two(at, meta) };
                    self.call_inst(i, &[v], Ty::unit(), None);
                }
                if adt(a).shape == Shape::Union {
                    return;
                }
                if adt(a).shape == Shape::Struct {
                    return self.drop_fields(t, 0, at, meta);
                }
                let with: Vec<u32> = (0..adt(a).variants.len() as u32).filter(|v| !layout_never(t, *v) && field_types_of(t, *v).iter().any(|f| drops(*f))).collect();
                if with.is_empty() {
                    return;
                }
                let l = layout(t);
                let v = self.place_of_its_variant_in_the_list(t, l, |b, o, tt| b.load(at, o as i32, tt));
                let from = self.cur;
                let out = self.block();
                let mut cases = vec![];
                for w in with {
                    let b = self.block();
                    cases.push((w as i64, To::new(b)));
                    self.cur = b;
                    self.drop_fields(t, w, at, meta);
                    self.goto(out);
                }
                self.cur = from;
                self.end(ir::End::Switch(v, cases, To::new(out)));
                self.cur = out;
            }
            _ => unreachable!("{t}"),
        }
    }
    fn free(&mut self, of: Ty, p: V, meta: V) {
        let v = if meta == NONE { Vl::One(p) } else { Vl::Two(p, meta) };
        self.call_inst(Inst::Fn(f_box_free(), list(&[of])), &[v], Ty::unit(), None);
    }
}
fn layout_never(t: Ty, v: u32) -> bool {
    field_types_of(t, v).iter().any(|f| layout(*f).impossible)
}

struct Locals {
    at: Vec<(V, Ty)>,
    // WHY: something points at it, so it can be reached in other ways.
    taken: Vec<bool>,
    fresh: Vec<bool>,
    // WHY: a slot only has the address of one of these, and each time that it comes to be it has another.
    lent_forever: Vec<mir::Loc>,
}
impl Locals {
    fn is_new_again_after(&self, body: &mir::Body, l: mir::Loc, (block, step): (usize, usize)) -> bool {
        let mut seen = vec![false; body.blocks.len()];
        let mut todo = vec![(block, step + 1)];
        while let Some((b, from)) = todo.pop() {
            if body.blocks[b].steps[from..].iter().any(|(s, _)| matches!(s, Step::Set(p, _) | Step::Call(p, ..) if p.local == l)) {
                return true;
            }
            body.blocks[b].end.each(|t| if !std::mem::replace(&mut seen[t as usize], true) { todo.push((t as usize, 0)) });
        }
        false
    }
}
impl Build {
    fn where_is(&mut self, vars: &Locals, l: mir::Loc) -> V {
        let at = vars.at[l as usize].0;
        if vars.lent_forever.contains(&l) { self.load(at, 0, T::I64) } else { at }
    }
    fn room_that_stays(&mut self, slot: V, l: La) {
        let (size, align) = (self.word(l.size), self.word(l.align));
        if let Vl::One(at) = self.call_inst(Inst::Fn(f_room_that_stays(), list(&[])), &[Vl::One(size), Vl::One(align)], Ty::unit().ptr(true), None) {
            self.store(slot, 0, at);
        }
    }
    fn body(&mut self, body: &mir::Body, vals: Vec<Vl>, to: Option<V>, ret: La) {
        let mut taken = vec![false; body.vars.len()];
        for b in &body.blocks {
            for (s, _) in &b.steps {
                if let Step::Set(_, Rv::Ref(_, p) | Rv::Raw(_, p)) = s {
                    if !p.path.iter().any(|x| x.0 == Pj::Deref) {
                        taken[p.local as usize] = true;
                    }
                }
            }
        }
        self.at = body.span;
        let mut vars = Locals { at: vec![], taken, fresh: body.vars.iter().map(|v| v.name.is_none() || !v.mutable).collect(), lent_forever: body.lent_forever.clone() };
        for (i, v) in body.vars.iter().enumerate() {
            let t = self.ty(v.ty);
            if vars.lent_forever.contains(&(i as mir::Loc)) {
                let (l, slot) = (layout(t), self.room(layout(Ty::unit().ptr(true))));
                self.room_that_stays(slot, l);
                vars.at.push((slot, t));
                if let Some(v) = (i > 0).then(|| vals.get(i - 1)).flatten() {
                    let at = self.load(slot, 0, T::I64);
                    self.store_as(at, 0, l, *v);
                }
                continue;
            }
            if i == 0 {
                if let Some(to) = to {
                    vars.at.push((to, t));
                    continue;
                }
            }
            if let Some(Vl::Mem(at, ..)) = (i > 0).then(|| vals.get(i - 1)).flatten() {
                vars.at.push((*at, t));
                continue;
            }
            // WHY: what has no size is only there by its address, with what comes along.
            if let (true, Some(v @ Vl::Two(..))) = (pointer_carries(t) != PointerCarries::Nothing, (i > 0).then(|| vals.get(i - 1)).flatten()) {
                let s = self.f.slot(16, 8);
                let r = self.f.add(Op::Slot(s, 0), T::I64);
                self.store_as(r, 0, layout(Ty::str().ptr(false)), *v);
                vars.at.push((r, t));
                continue;
            }
            let l = layout(t);
            let r = self.room(l);
            vars.at.push((r, t));
            if let Some(v) = (i > 0).then(|| vals.get(i - 1)).flatten() {
                self.store_as(r, 0, l, *v);
            }
        }
        let first = self.f.blocks.len() as B;
        for _ in &body.blocks {
            self.block();
        }
        self.goto(first);
        for (n, b) in body.blocks.iter().enumerate() {
            self.cur = first + n as B;
            for (k, (s, at)) in b.steps.iter().enumerate() {
                self.at = *at;
                match s {
                    Step::Dead(l) if vars.lent_forever.contains(l) => if vars.is_new_again_after(body, *l, (n, k)) {
                        let (slot, t) = vars.at[*l as usize];
                        self.room_that_stays(slot, layout(t));
                    },
                    Step::Drop(p) if vars.lent_forever.contains(&p.local) && !crate::js::does_something_when_dropped(self.place(&vars, *p).ty) => {}
                    s => self.step(&vars, s),
                }
            }
            self.at = b.span;
            match b.end {
                mir::End::Goto(b) => self.goto(first + b),
                mir::End::Never => self.end(ir::End::Never),
                mir::End::Return => {
                    if self.f.never_returns {
                        self.end(ir::End::Never);
                        continue;
                    }
                    let v = match ret.shape {
                        Shape_::Memory => Vl::No,
                        _ => self.load_as(vars.at[0].0, 0, ret),
                    };
                    self.give(v);
                }
                mir::End::Switch(v, of, cases, d) => {
                    // WHY: when all cases are named, the last one is what is left.
                    let left = &body.blocks[d as usize];
                    let (cases, d) = match cases {
                        [first @ .., last] if left.steps.is_empty() && matches!(left.end, mir::End::Never) => (first, last.1),
                        _ => (cases, d),
                    };
                    match self.val(&vars, &v, false) {
                        Vl::One(x) => {
                            if let ([(n @ 0..=1, b)], Kind::Bool) = (cases, &*of) {
                                let (yes, no) = if *n == 1 { (*b, d) } else { (d, *b) };
                                self.end(ir::End::If(x, To::new(first + yes), To::new(first + no)));
                            } else if let [(n, b)] = cases {
                                let k = self.int(self.f.t(x), *n as i64);
                                let c = self.cmp(Cc::Eq, x, k);
                                self.end(ir::End::If(c, To::new(first + b), To::new(first + d)));
                            } else {
                                let t = self.f.t(x);
                                let cases = cases.iter().map(|(n, b)| (sign(*n as i64, t), To::new(first + b))).collect();
                                self.end(ir::End::Switch(x, cases, To::new(first + d)));
                            }
                        }
                        Vl::Two(lo, hi) => {
                            // WHY: it's too wide for one register, so it's compared with one after the other.
                            for (n, b) in cases {
                                let (p, q) = (self.word(*n as u64), self.word((*n >> 64) as u64));
                                let c = self.wide_cmp(Cc::Eq, (lo, hi), (p, q));
                                let next = self.block();
                                self.end(ir::End::If(c, To::new(first + b), To::new(next)));
                                self.cur = next;
                            }
                            self.goto(first + d);
                        }
                        _ => self.goto(first + d),
                    }
                }
            }
        }
    }
    fn place(&mut self, vars: &Locals, p: Place) -> Pl {
        let (at, ty) = (self.where_is(vars, p.local), vars.at[p.local as usize].1);
        let mut pl = Pl { at, off: 0, meta: NONE, ty };
        if !p.path.is_empty() || pointer_carries(ty) != PointerCarries::Nothing {
            if pointer_carries(ty) != PointerCarries::Nothing {
                pl.at = self.load(at, 0, T::I64);
                pl.meta = self.load(at, 8, T::I64);
                self.f.all[pl.meta as usize].of = said::length(ty);
            }
        }
        let mut variant = 0;
        for (j, t) in p.path {
            let ty = self.ty(*t);
            match *j {
                Pj::Deref => {
                    let (at, off) = (pl.at, pl.off);
                    pl.at = self.load(at, off, T::I64);
                    pl.meta = if pointer_carries(ty) != PointerCarries::Nothing { self.load(at, off + 8, T::I64) } else { NONE };
                    // WHY: a raw pointer can say that there is more than what is in memory, as long as nobody goes there.
                    if pl.meta != NONE && !matches!(*pl.ty, Kind::Ptr(..)) {
                        self.f.all[pl.meta as usize].of = said::length(ty);
                    }
                    pl.off = 0;
                }
                Pj::AsVariant(v) => {
                    variant = v;
                    continue;
                }
                Pj::Field(i) => {
                    self.heard.overlaps(pl.ty);
                    let l = layout(pl.ty);
                    let o = l.fields_at[variant as usize][i as usize];
                    let how = pointer_carries(ty);
                    if how == PointerCarries::Table && pl.meta != NONE {
                        let o = self.start_of_the_last_field(o, how, pl.meta);
                        pl.at = self.bin(Bin::Add, pl.at, o);
                    } else {
                        pl.off += o as i32;
                    }
                    if how == PointerCarries::Nothing {
                        pl.meta = NONE;
                    }
                }
                Pj::CheckedIndex(i) => {
                    let x = self.where_is(vars, i);
                    let i = self.load(x, 0, T::I64);
                    let s = self.word(layout(ty).size);
                    let o = self.bin(Bin::Mul, i, s);
                    pl.at = self.bin(Bin::Add, pl.at, o);
                    pl.meta = NONE;
                }
                Pj::Nth { at: n, .. } => {
                    pl.off += (n * layout(ty).size) as i32;
                    pl.meta = NONE;
                }
                Pj::NthLastOfSlice { at_from_1: n, .. } => {
                    let size = layout(ty).size;
                    if let Kind::Array(_, k) = *pl.ty {
                        let Kind::Const(k) = *k else { unreachable!() };
                        pl.off += ((k as u64 - n) * size) as i32;
                    } else {
                        let (n, s) = (self.word(n), self.word(size));
                        let i = self.bin(Bin::Sub, pl.meta, n);
                        let o = self.bin(Bin::Mul, i, s);
                        pl.at = self.bin(Bin::Add, pl.at, o);
                    }
                    pl.meta = NONE;
                }
                Pj::Rest { without_first: a, without_last: b } => {
                    let e = match *pl.ty {
                        Kind::Array(e, _) | Kind::Slice(e) => e,
                        _ => unreachable!(),
                    };
                    pl.off += (a * layout(e).size) as i32;
                    if pl.meta != NONE {
                        let n = self.word(a + b);
                        pl.meta = self.bin(Bin::Sub, pl.meta, n);
                    }
                }
            }
            variant = 0;
            pl.ty = ty;
        }
        pl
    }
    fn val(&mut self, vars: &Locals, v: &Val, own: bool) -> Vl {
        match v {
            Val::Copy(p) | Val::Move(p) => {
                let pl = self.place(vars, *p);
                if pointer_carries(pl.ty) != PointerCarries::Nothing {
                    let at = self.addr(pl.at, pl.off);
                    return Vl::Two(at, pl.meta);
                }
                let l = layout(pl.ty);
                let x = self.load_as(pl.at, pl.off, l);
                let o = self.field_at(vars, *p);
                self.say_what_its_type_says(x, pl.ty, o);
                if own && matches!(v, Val::Copy(_)) { self.copy_that_may_change(x, l) } else { x }
            }
            Val::Con(c, t) => {
                let t = self.ty(*t);
                let l = layout(t);
                let x = self.con(c, t, l);
                if own { self.copy_that_may_change(x, l) } else { x }
            }
        }
    }
    fn con(&mut self, c: &Con, t: Ty, l: La) -> Vl {
        match *c {
            Con::Int(n) => match (n.get(), l.shape) {
                (n, Shape_::One(T::F64)) => Vl::One(self.int(T::F64, (n as f64).to_bits() as i64)),
                (n, Shape_::One(T::F32)) => Vl::One(self.int(T::F32, (n as f32).to_bits() as i64)),
                (n, Shape_::One(t)) => Vl::One(self.int(t, n as i64)),
                (n, Shape_::Two(..)) => Vl::Two(self.word(n as u64), self.word((n >> 64) as u64)),
                _ => Vl::No,
            },
            Con::Float(x) => Vl::One(match l.shape {
                Shape_::One(T::F32) => self.int(T::F32, (x as f32).to_bits() as i64),
                _ => self.int(T::F64, x.to_bits() as i64),
            }),
            Con::Str(s) => Vl::Two(self.global(text(s.str().as_bytes())), self.word(s.str().len() as u64)),
            Con::Bytes(s) => {
                // WHY: each character is a byte.
                let b: Vec<u8> = s.str().chars().map(|c| c as u8).collect();
                let at = self.global(text(&b));
                match l.shape {
                    Shape_::Two(..) => Vl::Two(at, self.word(b.len() as u64)),
                    Shape_::One(T::I64) if matches!(*t, Kind::Ref(..)) => Vl::One(at),
                    _ => self.load_as(at, 0, l),
                }
            }
            Con::ConstParam(p) => {
                let Kind::Const(n) = *self.ty(p) else { unreachable!() };
                self.con(&Con::int(n), t, l)
            }
            Con::AllInItsType | Con::FnWithWritten(_) => Vl::No,
            Con::NamedConst(k, (args, _)) => {
                let i = match const_that_is_meant(k, put_all(args, self.args)) {
                    Some(i) => i,
                    None => {
                        error(self.at, "this constant has no value");
                        return Vl::No;
                    }
                };
                match self.value(i) {
                    Some(b) => self.from_blob(b, l),
                    None => self.anything_after_a_mistake(l),
                }
            }
            Con::AddressOfUnnamedConst(b) => {
                let i = Inst::ConstWithoutAName(BodyRef(b), self.args);
                match self.value(i) {
                    Some(b) => {
                        let g = data(b.clone());
                        let v = self.global(g);
                        if let Shape_::Two(..) = l.shape {
                            // WHY: only an array can become a list, and that comes later.
                            unreachable!()
                        }
                        Vl::One(v)
                    }
                    None => self.anything_after_a_mistake(l),
                }
            }
            Con::AddressOfStatic(s) => {
                let g = if konst(s).foreign {
                    let t = self.ty(const_ty(s));
                    self.heard.foreign(&[], t);
                    Global::Foreign(konst(s).name.sym)
                } else {
                    Global::Static(s)
                };
                Vl::One(self.global(global(g)))
            }
        }
    }
    // WHY: it goes on after a mistake, so that others can be found too.
    pub fn anything_after_a_mistake(&mut self, l: La) -> Vl {
        match l.shape {
            Shape_::Nothing => Vl::No,
            Shape_::One(t) => Vl::One(self.int(t, 0)),
            Shape_::Two(t, u, _) => Vl::Two(self.int(t, 0), self.int(u, 0)),
            Shape_::Memory => Vl::Mem(self.room(l), 0, l),
        }
    }
    fn step(&mut self, vars: &Locals, s: &Step) {
        match s {
            Step::Set(p, rv) => self.set(vars, *p, rv),
            Step::Call(p, to, args) => {
                let ret = {
                    let t = vars.at[p.local as usize].1;
                    p.path.last().map_or(t, |l| self.ty(l.1))
                };
                let vals: Vec<Vl> = args.iter().map(|a| self.val(vars, a, true)).collect();
                let tys: Vec<Ty> = args.iter().map(|a| self.val_ty(vars, a)).collect();
                // WHY: the result goes straight to where it belongs if nobody can look there in the meantime.
                let l = p.local as usize;
                let given = args.iter().any(|a| matches!(a, Val::Move(q) if q.local == p.local));
                let direct = p.path.is_empty() && !given && (!vars.taken[l] || vars.fresh[l]);
                let pl = self.place(vars, *p);
                let lay = layout(ret);
                let dest = (direct || lay.shape != Shape_::Memory).then_some((pl.at, pl.off));
                let v = match to {
                    mir::Callee::Fn(f, a, _) => {
                        let a = put_all(a, self.args);
                        let never = ret.is_never() || put(sig(real(*f)).ret, if real(*f) == *f { a } else { &[] }).is_never();
                        self.call_fn(*f, a, &vals, tys, ret, dest, never)
                    }
                    mir::Callee::Ptr(v, t) => {
                        let Vl::One(p) = self.val(vars, v, false) else { unreachable!() };
                        let Kind::Fn(abi, all, r) = *self.ty(*t) else { unreachable!() };
                        if abi.abi != Abi::Own {
                            self.heard.foreign(all, ret);
                        }
                        self.call(Callee::Ptr(p), &vals, ret, dest, abi.abi, r.is_never())
                    }
                    mir::Callee::ByTraitOfFirstArg(k, t) => {
                        let t = self.ty(*t);
                        let args: Vec<(Ty, Vl)> = tys[1..].iter().copied().zip(vals[1..].iter().copied()).collect();
                        self.call_by_its_fn_trait(*k, t, vals[0], &args, ret, dest)
                    }
                };
                if let Vl::One(x) = v {
                    let o = self.field_at(vars, *p);
                    self.note_that_it_goes_to(o, x);
                }
                if dest.is_none() {
                    self.store_as(pl.at, pl.off, lay, v);
                }
            }
            Step::Drop(p) => {
                let pl = self.place(vars, *p);
                if drops(pl.ty) {
                    let at = self.addr(pl.at, pl.off);
                    self.drop_at(at, pl.meta, pl.ty);
                }
            }
            Step::FreeEmptiedBox(p) => {
                let pl = self.place(vars, *p);
                let Kind::Adt(_, args) = *pl.ty else { unreachable!() };
                let at = self.load(pl.at, pl.off, T::I64);
                let m = if pointer_carries(args[0]) != PointerCarries::Nothing { self.load(pl.at, pl.off + 8, T::I64) } else { NONE };
                self.free(args[0], at, m);
            }
            Step::Dead(l) => {
                if let Op::Slot(s, 0) = self.f.op(vars.at[*l as usize].0) {
                    self.put(Op::SlotDone(s), T::No);
                }
            }
            Step::CheckIndex { index: i, list: p } => {
                let at = self.where_is(vars, *i);
                let i = self.load(at, 0, T::I64);
                let n = self.len(vars, *p);
                self.put(Op::StopUnlessLess(i, n, self.at), T::No);
            }
            Step::KeepFixed { .. } => {}
        }
    }
    fn val_ty(&mut self, vars: &Locals, v: &Val) -> Ty {
        match v {
            Val::Copy(p) | Val::Move(p) => p.path.last().map_or(vars.at[p.local as usize].1, |l| self.ty(l.1)),
            Val::Con(_, t) => self.ty(*t),
        }
    }
    fn len(&mut self, vars: &Locals, p: Place) -> V {
        let t = p.path.last().map_or(vars.at[p.local as usize].1, |l| self.ty(l.1));
        if let Kind::Array(_, n) = *t {
            let Kind::Const(n) = *n else { unreachable!() };
            return self.word(n as u64);
        }
        self.place(vars, p).meta
    }
    fn set(&mut self, vars: &Locals, p: Place, rv: &Rv) {
        let ty = p.path.last().map_or(vars.at[p.local as usize].1, |l| self.ty(l.1));
        let l = layout(ty);
        let v = match rv {
            Rv::Use(v) => self.val(vars, v, false),
            Rv::Ref(_, q) | Rv::Raw(_, q) => {
                if !matches!(rv, Rv::Ref(false, _)) {
                    let o = self.field_at(vars, *q);
                    self.heard.someone_has_the_address_of(o);
                }
                // WHY: from a raw address of one part, others can go on to the parts next to it.
                if let Rv::Raw(..) = rv {
                    let whole = q.path.iter().rposition(|l| l.0 == Pj::Deref);
                    if q.path[whole.map_or(0, |n| n + 1)..].iter().any(|l| matches!(l.0, Pj::Field(_))) {
                        let t = whole.map_or(vars.at[q.local as usize].1, |n| self.ty(q.path[n].1));
                        self.heard.leaves(t, self.at);
                    }
                }
                let q = self.place(vars, *q);
                let at = self.addr(q.at, q.off);
                if q.meta != NONE { Vl::Two(at, q.meta) } else { Vl::One(at) }
            }
            Rv::Bin(op, [a, b], x, y) => {
                let (a, b) = (self.val(vars, a, false), self.val(vars, b, false));
                let (x, y) = (self.ty(*x), self.ty(*y));
                self.arith(*op, a, b, x, y)
            }
            Rv::Neg(v, t) => {
                let t = self.ty(*t);
                match self.val(vars, v, false) {
                    Vl::One(x) if self.f.t(x).is_float() => Vl::One(self.put(Op::Un(Un::Neg, x), self.f.t(x))),
                    Vl::One(x) => {
                        let zero = self.int(self.f.t(x), 0);
                        // WHY: the smallest has no other side.
                        let least = self.int(self.f.t(x), i64::MIN >> (64 - self.f.t(x).size() * 8));
                        let bad = self.cmp(Cc::Eq, x, least);
                        self.check(bad, 8);
                        Vl::One(self.bin(Bin::Sub, zero, x))
                    }
                    Vl::Two(x, y) => {
                        let zero = self.word(0);
                        self.wide(BinOp::Sub, (zero, zero), (x, y), t)
                    }
                    v => v,
                }
            }
            Rv::Not(v, t) => {
                let t = self.ty(*t);
                match self.val(vars, v, false) {
                    Vl::One(x) if *t == Kind::Bool => Vl::One(self.not(x)),
                    Vl::One(x) => Vl::One(self.put(Op::Un(Un::Not, x), self.f.t(x))),
                    Vl::Two(x, y) => {
                        let x = self.put(Op::Un(Un::Not, x), T::I64);
                        Vl::Two(x, self.put(Op::Un(Un::Not, y), T::I64))
                    }
                    v => v,
                }
            }
            Rv::Cast(v, from, to) => {
                let v = self.val(vars, v, false);
                let (from, to) = (self.ty(*from), self.ty(*to));
                match (&*from, &*to) {
                    _ if from == to || from.is_never() => {}
                    (Kind::Ptr(_, a) | Kind::Ref(_, a), Kind::Ptr(_, b)) => self.heard.looks_like(*a, *b, self.at),
                    (Kind::Ptr(_, a) | Kind::Ref(_, a), _) => self.heard.leaves(*a, self.at),
                    (Kind::Fn(..) | Kind::FnDef(..) | Kind::Closure(..), _) => {
                        self.heard.leaves(from, self.at);
                        if let Kind::Ptr(_, b) = *to {
                            self.heard.is_a(b, self.at);
                        }
                    }
                    (Kind::Int(_), Kind::Ptr(_, b)) => match v {
                        Vl::One(x) if let Some(n) = self.f.as_int(x) => self.heard.is_at(*b, n, self.at),
                        _ => self.heard.is_a(*b, self.at),
                    },
                    (Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Adt(..), Kind::Int(_) | Kind::Float(_) | Kind::Char) => {}
                    _ => unreachable!("{from} as {to}"),
                }
                self.cast(v, from, to)
            }
            Rv::Unsize(v, from, to) => {
                let v = self.val(vars, v, false);
                let (from, to) = (self.ty(*from), self.ty(*to));
                self.heard.loses_size(from, to);
                let (at, old) = match v {
                    Vl::One(x) => (x, None),
                    Vl::Two(x, m) => (x, Some(m)),
                    _ => unreachable!("{from} to {to}"),
                };
                Vl::Two(at, self.what_comes_along_once_its_type_is_forgotten(from, to, old))
            }
            Rv::FnPtr(from, _) => {
                let t = self.ty(*from);
                Vl::One(self.fn_ptr(t))
            }
            Rv::Len(q) => Vl::One(self.len(vars, *q)),
            Rv::VariantIndex(q) => {
                let q = self.place(vars, *q);
                let l = layout(q.ty);
                Vl::One(self.place_of_its_variant_in_the_list(q.ty, l, |b, o, t| b.load(q.at, q.off + o as i32, t)))
            }
            Rv::Agg(..) | Rv::Repeat(..) => return self.agg(vars, p, ty, l, rv),
        };
        if let Vl::One(x) = v {
            let o = self.field_at(vars, p);
            self.note_that_it_goes_to(o, x);
        }
        let to = self.place(vars, p);
        self.store_as(to.at, to.off, l, v);
    }
    fn agg(&mut self, vars: &Locals, p: Place, ty: Ty, l: La, rv: &Rv) {
        match rv {
            Rv::Agg(a, _, vals) => {
                let behind = p.path.iter().any(|x| x.0 == Pj::Deref);
                let mut fields = vec![];
                for (i, v) in vals.iter().enumerate() {
                    let t = self.val_ty(vars, v);
                    let fl = layout(t);
                    let mut x = self.val(vars, v, false);
                    if let (Vl::Mem(..), Val::Copy(q) | Val::Move(q)) = (x, v) {
                        // WHY: it may be in what is overwritten.
                        if q.local == p.local || behind || q.path.iter().any(|x| x.0 == Pj::Deref) && vars.taken[p.local as usize] {
                            x = self.copy_that_may_change(x, fl);
                        }
                    }
                    fields.push((i as u32, fl, x));
                }
                let to = self.place(vars, p);
                match a {
                    Agg::Array => {
                        for (i, fl, x) in fields {
                            self.store_as(to.at, to.off + (i as u64 * fl.size) as i32, fl, x);
                        }
                    }
                    Agg::Adt(_, v) => self.put_fields_together(to.at, to.off, ty, *v, &fields),
                    Agg::Tuple | Agg::Closure(_) => self.put_fields_together(to.at, to.off, ty, 0, &fields),
                }
            }
            Rv::Repeat(v, _) => {
                let Kind::Array(e, n) = *ty else { unreachable!() };
                let Kind::Const(n) = *n else { unreachable!() };
                let el = layout(e);
                let x = self.val(vars, v, false);
                let to = self.place(vars, p);
                if l.size == 0 {
                    return;
                }
                let at = self.addr(to.at, to.off);
                // WHY: bytes that are all the same can be written at once.
                let same = match x {
                    Vl::One(v) => match self.f.as_int(v) {
                        Some(b) => {
                            let t = self.f.t(v);
                            let c = cut(b, t);
                            (c == cut((c & 255).wrapping_mul(0x0101010101010101) as i64, t)).then(|| self.f.int(T::I8, c as i64))
                        }
                        None if self.f.t(v) == T::I8 => Some(v),
                        None => None,
                    },
                    Vl::Two(p, q) if [p, q].iter().all(|v| self.f.as_int(*v) == Some(0)) && el.size == self.f.t(p).size() + self.f.t(q).size() => Some(self.f.int(T::I8, 0)),
                    _ => None,
                };
                if n > 4 || same.is_some() && n > 1 {
                    if let Some(b) = same {
                        let s = self.word(l.size);
                        self.put(Op::Fill(at, b, s), T::No);
                        return;
                    }
                }
                if n <= 4 {
                    for i in 0..n as u64 {
                        self.store_as(at, (i * el.size) as i32, el, x);
                    }
                    return;
                }
                if self.only_runs_while_compiling {
                    return self.repeat_by_doubling(at, el, x, n as u64);
                }
                let n = self.word(n as u64);
                self.loop_over(n, |b, i| {
                    let s = b.word(el.size);
                    let o = b.bin(Bin::Mul, i, s);
                    let p = b.bin(Bin::Add, at, o);
                    b.store_as(p, 0, el, x);
                });
            }
            _ => unreachable!(),
        }
    }
}
pub fn real(f: u32) -> u32 {
    if crate::infer::as_ctor(f).is_some() { lang_fn("box_free") } else { f }
}
pub fn const_that_is_meant(k: u32, args: Tys) -> Option<Inst> {
    let it = konst(k);
    if let Owner::Trait(tr) = it.owner {
        let n = trait_(tr).generics.names.len();
        if let Some(From::Impl(i, made)) = how(tr, list(&args[..n])) {
            if let Some((_, c)) = impl_(i).consts.iter().find(|c| c.0 == it.name.sym) {
                return Some(Inst::ConstOrStartOfStatic(*c, list(&[made, &args[n..]].concat())));
            }
        }
    }
    it.ast.value.map(|_| Inst::ConstOrStartOfStatic(k, args))
}
use crate::infer::From;
thread_local! {
    // WHY: it's there to say it when something breaks.
    pub static LOWERED_NOW: std::cell::Cell<Option<Inst>> = const { std::cell::Cell::new(None) };
}
