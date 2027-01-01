use crate::{globals::*, infer::closure, ir::*, layout::*, lower, mono::*, said, ty::*, util::*};
use std::sync::Arc;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    sync::{
        atomic::{AtomicUsize, Ordering::*},
        OnceLock, RwLock,
    },
};

// WHY: always at the same place, so that every build does the same.
const HEAP: usize = 0x1e3a_0000_0000;
const HEAP_SIZE: usize = 1 << 35;
const FNS_SEEM_TO_BE_AT: usize = 0x1d3a_0000_0000;
// WHY: statics can change later, so nobody may look at them now. This is further than any address can be, so there is room for all
// numbers.
const STATICS_SEEM_TO_BE_AT: usize = 1 << 60;
const ROOM_FOR_ONE_STATIC: usize = 1 << 32;
const ADDRESSES_OF_STATICS: std::ops::Range<usize> = STATICS_SEEM_TO_BE_AT..STATICS_SEEM_TO_BE_AT << 1;
const STACK: usize = 64 << 20;
const MOST_STEPS: u64 = 1 << 30;
const PRIVATE_NEW_AND_ONLY_TAKEN_WHEN_USED: i32 = if cfg!(target_os = "macos") { 0x1042 } else { 0x104022 };

extern "C" {
    fn mmap(at: *mut u8, n: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
}
fn take(n: usize, align: usize) -> usize {
    static AT: AtomicUsize = AtomicUsize::new(0);
    static START: OnceLock<()> = OnceLock::new();
    START.get_or_init(|| {
        // SAFETY: nothing else is at this place, and only what is used takes memory.
        let p = unsafe { mmap(HEAP as *mut u8, HEAP_SIZE, 3, PRIVATE_NEW_AND_ONLY_TAKEN_WHEN_USED, -1, 0) };
        assert_eq!(p as usize, HEAP, "no room to run constants in");
        AT.store(HEAP + 64, SeqCst);
    });
    let n = n + 32 + align;
    let at = AT.fetch_add(n, Relaxed);
    assert!(at + n < HEAP + HEAP_SIZE, "constants take too much memory");
    (at + 16).next_multiple_of(align)
}
fn ours(at: usize, n: usize) -> bool {
    at >= HEAP && at.checked_add(n).is_some_and(|e| e <= HEAP + HEAP_SIZE)
}

static HOSTED: Memo<Gid, usize> = Memo::new();
static DATA_BY_ADDRESS: RwLock<BTreeMap<usize, (usize, Gid)>> = RwLock::new(BTreeMap::new());
fn address(g: Gid) -> usize {
    match get(g) {
        Global::Code(_) | Global::Foreign(_) | Global::PartOfAFunction(..) | Global::LeftByAPartOfAFunction => FNS_SEEM_TO_BE_AT + g as usize * 16,
        Global::Static(_) => STATICS_SEEM_TO_BE_AT + g as usize * ROOM_FOR_ONE_STATIC,
        Global::Data(b) => HOSTED.get(&g).unwrap_or_else(|| {
            let at = take(b.bytes.len(), b.align.max(16) as usize);
            // SAFETY: it was just taken, and is large enough.
            unsafe {
                std::ptr::copy_nonoverlapping(b.bytes.as_ptr(), at as *mut u8, b.bytes.len());
                for (o, g, add) in &b.links {
                    ((at + *o as usize) as *mut usize).write_unaligned((address(*g) as i64 + add) as usize);
                }
            }
            DATA_BY_ADDRESS.write().unwrap().insert(at, (b.bytes.len(), g));
            HOSTED.put(g, at)
        }),
    }
}
fn global_at(at: usize) -> Option<(Gid, i64)> {
    if (FNS_SEEM_TO_BE_AT..HEAP).contains(&at) {
        return Some((((at - FNS_SEEM_TO_BE_AT) / 16) as Gid, 0));
    }
    if ADDRESSES_OF_STATICS.contains(&at) {
        return Some((((at - STATICS_SEEM_TO_BE_AT) / ROOM_FOR_ONE_STATIC) as Gid, ((at - STATICS_SEEM_TO_BE_AT) % ROOM_FOR_ONE_STATIC) as i64));
    }
    if !ours(at, 0) {
        return None;
    }
    let all = DATA_BY_ADDRESS.read().unwrap();
    let (start, (n, g)) = all.range(..=at).next_back()?;
    (at <= start + n).then(|| (*g, (at - start) as i64))
}

thread_local! {
    static BUSY: RefCell<Vec<Inst>> = const { RefCell::new(vec![]) };
    static STACK_AT: Cell<usize> = const { Cell::new(0) };
}
pub struct Value {
    pub blob: Blob,
    pub heard: said::Heard,
}
static VALUES: Memo<Inst, Option<&'static Value>> = Memo::new();
pub fn value(i: Inst, at: Span) -> Option<&'static Value> {
    if let Some(v) = VALUES.get(&i) {
        if v.is_none() {
            what_this_thread_makes_is_wrong();
        }
        return v;
    }
    if BUSY.with(|b| b.borrow().contains(&i)) {
        error(at, format!("`{}` needs itself to know what it is", inst_name(i)));
        return None;
    }
    if let Some(v) = crate::front::value(i) {
        return VALUES.put(i, Some(keep(v)));
    }
    BUSY.with(|b| b.borrow_mut().push(i));
    let f = lower::lowered(i);
    let v = if lower::is_wrong(i) { None } else {
        let (_, t) = lower::sig_of(i);
        run(&f, t, at).map(|v| &*keep(v))
    };
    BUSY.with(|b| b.borrow_mut().pop());
    if v.is_none() {
        what_this_thread_makes_is_wrong();
    }
    VALUES.put(i, v)
}
const ALREADY_SAID: &str = "";
fn run(f: &lower::Packed, t: Ty, at: Span) -> Option<Value> {
    let l = layout(t);
    let mut m = Machine { steps: 0, objects: BTreeMap::new(), at, stack: 0, second: 0, end: 0, heard: f.heard.clone(), called: Map::default() };
    let to = take(l.size as usize, l.align as usize);
    m.objects.insert(to, (l.size as usize, l.align as u32));
    let args: Vec<i64> = if l.shape == Shape_::Memory { vec![to as i64] } else { vec![] };
    let r = match m.call(&f.f(), &args, true) {
        Ok(r) => r,
        Err(why) if why == ALREADY_SAID => return None,
        Err(why) => {
            error(m.at, why);
            return None;
        }
    };
    // SAFETY: there is room for a value of this type.
    unsafe {
        match l.shape {
            Shape_::One(t) => write(to, t, r[0]),
            Shape_::Two(t, u, o) => {
                write(to, t, r[0]);
                write(to + o as usize, u, r[1]);
            }
            _ => {}
        }
    }
    let mut w = Writer { objects: &m.objects, done: Map::default(), bad: None };
    let b = w.object(to, l.size as usize, l.align as u32, Some((t, 1)));
    if let Some(why) = w.bad {
        error(at, why);
        return None;
    }
    Some(Value { blob: b, heard: m.heard })
}

unsafe fn write(at: usize, t: T, v: i64) {
    let b = v.to_le_bytes();
    std::ptr::copy_nonoverlapping(b.as_ptr(), at as *mut u8, t.size() as usize);
}
unsafe fn read(at: usize, t: T) -> i64 {
    let mut b = [0; 8];
    std::ptr::copy_nonoverlapping(at as *const u8, b.as_mut_ptr(), t.size() as usize);
    sign(i64::from_le_bytes(b), t)
}
struct Machine {
    steps: u64,
    objects: BTreeMap<usize, SizeAndAlign>,
    at: Span,
    stack: usize,
    second: i64,
    end: usize,
    heard: said::Heard,
    called: Map<Inst, Arc<Func>>,
}
type Out<X> = Result<X, String>;
impl Machine {
    fn check(&self, at: i64, n: usize) -> Out<usize> {
        let p = at as usize;
        if ours(p, n) || n == 0 {
            return Ok(p);
        }
        Err(if ADDRESSES_OF_STATICS.contains(&p) { "a constant can't look at a static, because that can change".into() } else { "this looks at memory that isn't there".into() })
    }
    fn call(&mut self, f: &Func, args: &[i64], keep: bool) -> Out<[i64; 2]> {
        if self.stack == 0 {
            self.stack = STACK_AT.with(|s| {
                if s.get() == 0 {
                    s.set(take(STACK, 16));
                }
                s.get()
            });
            self.end = self.stack + STACK;
        }
        let before = self.stack;
        // WHY: what is made can point to something on the stack of the outermost function, so that isn't taken from ours, which is used
        // again.
        let slots: Vec<usize> = f.slots.iter().map(|Slot { size: n, align: a, .. }| {
            if keep {
                let p = take(*n as usize, *a as usize);
                self.objects.insert(p, (*n as usize, *a));
                return p;
            }
            let p = self.stack.next_multiple_of((*a).max(16) as usize);
            self.stack = p + *n as usize + 16;
            // WHY: what an earlier call left here mustn't get into what is made.
            if self.stack < self.end {
                // SAFETY: it's inside of the stack.
                unsafe { std::ptr::write_bytes(p as *mut u8, 0, *n as usize) };
            }
            p
        }).collect();
        if self.stack + (1 << 16) > self.end {
            return Err("this goes too deep".into());
        }
        let mut regs = vec![0i64; f.all.len()];
        for (i, op) in f.all.iter().enumerate() {
            regs[i] = match op.op {
                Op::Int(n) => n,
                Op::Slot(s, o) => slots[s as usize] as i64 + o as i64,
                Op::Global(g, o) => address(g) as i64 + o as i64,
                _ => 0,
            };
        }
        for (p, v) in f.blocks[0].params.iter().zip(args) {
            regs[*p as usize] = *v;
        }
        let mut b = 0u32;
        let r = loop {
            let block = &f.blocks[b as usize];
            self.steps += block.all.len() as u64 + 1;
            if self.steps > MOST_STEPS {
                return Err("this takes too long".into());
            }
            for i in &block.all {
                let it = f.all[*i as usize];
                let v = self.step(f, &mut regs, it)?;
                regs[*i as usize] = v;
            }
            let to = match &block.end {
                End::Goto(t) => t,
                End::If(c, x, y) => if regs[*c as usize] as u8 != 0 { x } else { y },
                End::Switch(c, l, d) => {
                    let v = regs[*c as usize];
                    l.iter().find(|x| x.0 == v).map_or(d, |x| &x.1)
                }
                End::Return(l) => break [l.first().map_or(0, |v| regs[*v as usize]), l.get(1).map_or(0, |v| regs[*v as usize])],
                End::Never => return Err("this never has a value".into()),
            };
            let vals: Vec<i64> = to.args.iter().map(|v| regs[*v as usize]).collect();
            b = to.b;
            for (p, v) in f.blocks[b as usize].params.iter().zip(vals) {
                regs[*p as usize] = v;
            }
        };
        self.stack = before;
        Ok(r)
    }
    fn step(&mut self, f: &Func, regs: &mut [i64], it: Ins) -> Out<i64> {
        let r = |v: V| regs[v as usize];
        let t = it.t;
        // SAFETY: every address is looked at before it's used.
        unsafe {
            Ok(match it.op {
                Op::Int(n) => n,
                Op::Undef | Op::Global(..) | Op::Slot(..) | Op::Param(_) | Op::Gone | Op::SlotDone(_) | Op::Fence => 0,
                Op::Note(o, v) => {
                    self.heard.put_while_compiling(o, r(v), f.t(v));
                    0
                }
                Op::Bin(b, x, y) => crate::ir::bin(b, r(x), r(y), t).ok_or("this divides by zero")?,
                Op::Un(u, x) => crate::ir::un(u, r(x), f.t(x)).unwrap(),
                Op::Conv(c, x) => crate::ir::conv(c, r(x), f.t(x), t),
                Op::Cmp(c, x, y) => crate::ir::compare(c, r(x), r(y), f.t(x)) as i64,
                Op::Select(c, x, y) => if r(c) as u8 != 0 { r(x) } else { r(y) },
                Op::CheckedBin(b, s, x, y, at) => match crate::ir::result_if_it_fits(b, s, r(x), r(y), t) {
                    Some(v) => v,
                    None => {
                        self.at = at;
                        return Err("this constant doesn't fit in its type".into());
                    }
                },
                Op::Overflows(b, s, x, y) => crate::ir::result_if_it_fits(b, s, r(x), r(y), f.t(x)).is_none() as i64,
                Op::StopIf(c, what, at) => {
                    if r(c) as u8 != 0 {
                        self.at = at;
                        return Err(format!("this constant stops with an error ({})", ["", "it doesn't fit", "it doesn't fit", "it doesn't fit", "it divides by zero", "it divides by zero", "it doesn't fit", "it shifts too far", "it doesn't fit"].get(what as usize).unwrap_or(&"a promise is broken")));
                    }
                    0
                }
                Op::StopUnlessLess(i, n, at) => {
                    if r(i) as u64 >= r(n) as u64 {
                        self.at = at;
                        return Err(format!("there is no place {} in a list of {}", r(i), r(n)));
                    }
                    0
                }
                Op::Load(p, o) => read(self.check(r(p) + o as i64, t.size() as usize)?, t),
                Op::VolatileLoad(p) => read(self.check(r(p), t.size() as usize)?, t),
                Op::Store(p, o, v) => {
                    let t = f.t(v);
                    write(self.check(r(p) + o as i64, t.size() as usize)?, t, r(v));
                    0
                }
                Op::VolatileStore(p, v) => {
                    let t = f.t(v);
                    write(self.check(r(p), t.size() as usize)?, t, r(v));
                    0
                }
                Op::CopyApartOrSame(to, from, n) => {
                    let n = n as usize;
                    std::ptr::copy(self.check(r(from), n)? as *const u8, self.check(r(to), n)? as *mut u8, n);
                    0
                }
                Op::CopyOverlapping(to, from, n) => {
                    let n = r(n) as usize;
                    std::ptr::copy(self.check(r(from), n)? as *const u8, self.check(r(to), n)? as *mut u8, n);
                    0
                }
                Op::Fill(to, b, n) => {
                    let n = r(n) as usize;
                    std::ptr::write_bytes(self.check(r(to), n)? as *mut u8, r(b) as u8, n);
                    0
                }
                Op::Compare(a, b, n) => {
                    let n = r(n) as usize;
                    let (a, b) = (self.check(r(a), n)?, self.check(r(b), n)?);
                    if n == 0 {
                        return Ok(0);
                    }
                    std::slice::from_raw_parts(a as *const u8, n).cmp(std::slice::from_raw_parts(b as *const u8, n)) as i64
                }
                Op::Atomic(a, p, x, y) => {
                    let t = if a == At::Store { f.t(x) } else { t };
                    let p = self.check(r(p), t.size() as usize)?;
                    let old = read(p, t);
                    match a {
                        At::Load => {}
                        At::Store | At::Swap => write(p, t, r(x)),
                        At::Add => write(p, t, old.wrapping_add(r(x))),
                        At::Cas => if old == r(x) { write(p, t, r(y)) },
                    }
                    old
                }
                Op::HideWhatIsKnown(v) => r(v),
                Op::Call(c) => {
                    let c = &f.calls[c as usize];
                    let args: Vec<i64> = c.args.iter().map(|v| r(*v)).collect();
                    let g = match c.to {
                        Callee::Global(g) => g,
                        Callee::Ptr(p) => global_at(r(p) as usize).ok_or("this calls something that isn't there")?.0,
                    };
                    let Global::Code(i) = get(g) else { return Err("a constant can't use what is written elsewhere".into()) };
                    if i == Inst::Fn(panic_fn(), &[]) {
                        return Err("this constant panics".into());
                    }
                    let to = self.called.get(&i).cloned().unwrap_or_else(|| {
                        let to = lower::lowered(i);
                        crate::noted::ran_while_compiling(i);
                        self.heard.with(&to.heard);
                        let f = Arc::new(to.f());
                        self.called.insert(i, f.clone());
                        f
                    });
                    if lower::is_wrong(i) {
                        return Err(ALREADY_SAID.into());
                    }
                    let got = self.call(&to, &args, false)?;
                    self.second = got[1];
                    got[0]
                }
                Op::SecondResult(_) => self.second,
                Op::Special(..) | Op::SpecialThatStays(_) => return Err("a constant can't do what only the processor can".into()),
            })
        }
    }
}

type SizeAndAlign = (usize, u32);
struct Writer<'a> {
    objects: &'a BTreeMap<usize, SizeAndAlign>,
    done: Map<usize, Gid>,
    bad: Option<String>,
}
fn has_links(t: Ty) -> bool {
    static ALL: Memo<Ty, bool> = Memo::new();
    match *t {
        Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Str | Kind::Never | Kind::FnDef(..) => false,
        Kind::Ref(..) | Kind::Ptr(..) | Kind::Fn(..) | Kind::Dyn(_) => true,
        Kind::Array(e, _) | Kind::Slice(e) => has_links(e),
        Kind::Tuple(l) => l.iter().any(|t| has_links(*t)),
        Kind::Closure(c, _) if closure(c).holds.get().is_some_and(|h| h.is_empty()) => false,
        Kind::Adt(a, _) => ALL.get(&t).unwrap_or_else(|| {
            let n = crate::defs::adt(a).variants.len() as u32;
            let b = (0..n).any(|v| field_types_of(t, v).iter().any(|f| has_links(*f)));
            ALL.put(t, b)
        }),
        _ => true,
    }
}
fn is_zero(at: usize, n: usize) -> bool {
    // SAFETY: it is one of the objects.
    unsafe { std::slice::from_raw_parts(at as *const u8, n) }.chunks(4096).all(|c| c.iter().fold(0, |a, b| a | b) == 0)
}
fn copy(at: usize, from: usize, n: usize, b: &mut Blob) {
    // SAFETY: it is one of the objects.
    b.bytes[from..from + n].copy_from_slice(unsafe { std::slice::from_raw_parts((at + from) as *const u8, n) });
}
impl Writer<'_> {
    fn object(&mut self, at: usize, n: usize, align: u32, of: Option<(Ty, usize)>) -> Blob {
        let mut b = Blob { bytes: vec![0; n], links: vec![], align };
        match of {
            Some((t, count)) if has_links(t) => {
                for i in 0..count {
                    self.walk(t, at, i * layout(t).size as usize, &mut b);
                }
            }
            Some(_) => copy(at, 0, n, &mut b),
            None => self.scan(at, 0, n, &mut b),
        }
        b
    }
    // WHY: without a type, every word that looks like one of our addresses is taken for one.
    fn scan(&mut self, at: usize, from: usize, n: usize, b: &mut Blob) {
        copy(at, from, n, b);
        let mut o = (at + from).next_multiple_of(8) - at;
        while o + 8 <= from + n {
            self.pointer(at, o, None, b);
            o += 8;
        }
    }
    // WHY: between the parts of a value can be old addresses, which are other ones each time, so only the parts are written down.
    fn walk(&mut self, t: Ty, at: usize, off: usize, b: &mut Blob) {
        if !has_links(t) {
            return copy(at, off, layout(t).size as usize, b);
        }
        match *t {
            Kind::Ref(m, u) | Kind::Ptr(m, u) => {
                let how = pointer_carries(u);
                // SAFETY: a value of this type is here.
                let meta = if how != PointerCarries::Nothing { unsafe { read(at + off + 8, T::I64) as usize } } else { 1 };
                let of = match (how, *u) {
                    (PointerCarries::Nothing, _) => Some((u, 1)),
                    (_, Kind::Str) => Some((Ty::int(Int::U8), meta)),
                    (_, Kind::Slice(e)) => Some((e, meta)),
                    _ => None,
                };
                let of = of.filter(|_| matches!(*t, Kind::Ref(..)));
                if m && matches!(*t, Kind::Ref(..)) && of.is_none_or(|(t, n)| layout(t).size as usize * n > 0) {
                    self.bad = Some("a constant can't lead to something that can change".into());
                }
                copy(at, off, layout(t).size as usize, b);
                self.pointer(at, off, of, b);
                if how == PointerCarries::Table {
                    self.pointer(at, off + 8, None, b);
                }
            }
            Kind::Fn(..) => {
                copy(at, off, 8, b);
                self.pointer(at, off, None, b);
            }
            Kind::Array(e, n) => {
                let Kind::Const(n) = *n else { return };
                let size = layout(e).size as usize;
                // WHY: to go through a large table one by one takes long, and one that is all zero has no addresses in it.
                if is_zero(at + off, size * n as usize) {
                    return;
                }
                for i in 0..n as usize {
                    self.walk(e, at, off + i * size, b);
                }
            }
            Kind::Adt(a, _) if crate::defs::adt(a).shape == crate::defs::Shape::Union => self.scan(at, off, layout(t).size as usize, b),
            _ => {
                let l = layout(t);
                if l.fields_at.is_empty() {
                    return copy(at, off, l.size as usize, b);
                }
                if let Tag::Number { at: o, t } | Tag::Gap { at: o, t, .. } = l.tag {
                    copy(at, off + o as usize, t.size() as usize, b);
                }
                // SAFETY: a value of this type is here.
                let v = unsafe {
                    match l.tag {
                        Tag::OnlyVariant(v) => v,
                        Tag::Number { at: o, t: tt } => {
                            let Kind::Adt(a, _) = *t else { unreachable!() };
                            let n = read(at + off + o as usize, tt);
                            crate::defs::number_of_each_variant(a).iter().position(|x| sign(*x as i64, tt) == n).unwrap_or(0) as u32
                        }
                        Tag::Gap { at: o, t: tt, any_other: main, first_variant: from, last_variant: to, number_of_first: first } => {
                            let rel = cut((read(at + off + o as usize, tt)).wrapping_sub(first as i64), tt);
                            if rel <= (to - from) as u64 { from + rel as u32 } else { main }
                        }
                    }
                };
                for (i, f) in field_types_of(t, v).iter().copied().enumerate() {
                    self.walk(f, at, off + l.fields_at[v as usize][i] as usize, b);
                }
            }
        }
    }
    fn pointer(&mut self, at: usize, off: usize, of: Option<(Ty, usize)>, b: &mut Blob) {
        // SAFETY: it's inside of an object.
        let p = unsafe { read(at + off, T::I64) } as usize;
        let link = if let Some(n) = global_at(p) {
            Some(n)
        } else if ours(p, 0) {
            match self.objects.range(..=p).next_back() {
                Some((start, (n, align))) if p <= start + n && *n > 0 => {
                    let g = match self.done.get(start) {
                        Some(g) => *g,
                        None => {
                            let of = of.filter(|(t, count)| p == *start && layout(*t).size as usize * count == *n);
                            let blob = self.object(*start, *n, *align, of);
                            let g = data(blob);
                            self.done.insert(*start, g);
                            g
                        }
                    };
                    Some((g, (p - start) as i64))
                }
                _ => None,
            }
        } else {
            return;
        };
        let zero = match link {
            Some((g, add)) => {
                b.links.push((off as u32, g, add));
                0u64
            }
            // WHY: nobody may look there, but a reference is never null.
            None => 16,
        };
        b.bytes[off..off + 8].copy_from_slice(&zero.to_le_bytes());
    }
}

pub fn never_changes_even_behind_a_ref(t: Ty) -> bool {
    crate::build::is_frozen(&mut knowing(), t, 0)
}
