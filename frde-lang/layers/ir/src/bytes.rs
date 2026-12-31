use crate::*;

#[inline]
pub fn siphash_round([a, b, c, d]: [u64; 4]) -> [u64; 4] {
    let (a, c) = (a.wrapping_add(b), c.wrapping_add(d));
    let (b, d) = (b.rotate_left(13) ^ a, d.rotate_left(16) ^ c);
    let (a, c) = (a.rotate_left(32).wrapping_add(d), c.wrapping_add(b));
    let (b, d) = (b.rotate_left(17) ^ c, d.rotate_left(21) ^ a);
    [a, b, c.rotate_left(32), d]
}
// WHY: SipHash-2-4 with 128 bits, and not one of our own: two of those forgot all that came before some numbers, which a program
// can have in it. Each round of this one can be undone, so that can't be.
pub fn sum(bytes: &[u8]) -> u128 {
    const KEY_OF_THE_PUBLISHED_EXAMPLES: (u64, u64) = (0x0706050403020100, 0x0f0e0d0c0b0a0908);
    let (k, l) = KEY_OF_THE_PUBLISHED_EXAMPLES;
    let mut v = [k ^ 0x736f6d6570736575, l ^ 0x646f72616e646f6d ^ 0xee, k ^ 0x6c7967656e657261, l ^ 0x7465646279746573];
    let mut take = |n: u64| {
        v[3] ^= n;
        v = siphash_round(siphash_round(v));
        v[0] ^= n;
    };
    let (all, rest) = bytes.as_chunks::<8>();
    all.iter().for_each(|b| take(u64::from_le_bytes(*b)));
    let mut last = [0; 8];
    last[..rest.len()].copy_from_slice(rest);
    last[7] = bytes.len() as u8;
    take(u64::from_le_bytes(last));
    let mut end = |more: [u64; 4]| {
        (0..4).for_each(|i| v[i] ^= more[i]);
        v = siphash_round(siphash_round(siphash_round(siphash_round(v))));
        (v[0] ^ v[1] ^ v[2] ^ v[3]) as u128
    };
    end([0, 0, 0xee, 0]) | end([0, 0xdd, 0, 0]) << 64
}

// WHY: what is outside of a function has another number each time that a program is compiled, so it's written by a name that lasts.
type LastingName = u64;
type BytesFromThere = u32;
pub trait LastingNames {
    fn thing(&self, g: Gid) -> Option<LastingName>;
    fn said(&self, o: SaidOfNumber) -> Option<LastingName>;
    fn place_near(&self, s: Span) -> (LastingName, BytesFromThere);
}
pub trait NumbersOfNow {
    fn thing(&self, n: LastingName) -> Option<Gid>;
    fn said(&self, n: LastingName) -> Option<SaidOfNumber>;
    fn place(&self, n: LastingName) -> Option<Span>;
}

const TS: [T; 13] = [T::I8, T::I16, T::I32, T::I64, T::F32, T::F64, T::SixteenTimes8, T::EightTimes16, T::FourTimes32, T::TwoTimes64, T::FourTimesF32, T::TwoTimesF64, T::No];
const SOMETHING_IS_SAID: u8 = 128;
const BINS: [Bin; 26] = [
    Bin::Add, Bin::Sub, Bin::Mul, Bin::DivS, Bin::DivU, Bin::RemS, Bin::RemU, Bin::And, Bin::Or, Bin::Xor, Bin::Shl, Bin::ShrS, Bin::ShrU, Bin::Rol, Bin::HighU, Bin::HighS, Bin::MinOrSecond, Bin::MaxOrSecond, Bin::LeastU, Bin::MostU, Bin::LeastS, Bin::MostS, Bin::MulHalvesU, Bin::MulHalvesS, Bin::AllOnesIfSame, Bin::AllOnesIfMoreS,
];
const CONVS: [Conv; 8] = [Conv::ZeroExtend, Conv::SignExtend, Conv::Cut, Conv::SignedToFloat, Conv::FloatToSigned, Conv::FloatToFloat, Conv::SameBits, Conv::InEach];
const CCS: [Cc; 10] = [Cc::Eq, Cc::Ne, Cc::LtS, Cc::LeS, Cc::GtS, Cc::GeS, Cc::LtU, Cc::LeU, Cc::GtU, Cc::GeU];
const ATS: [At; 5] = [At::Load, At::Store, At::Swap, At::Add, At::Cas];
const ABIS: [Abi; 4] = [Abi::Own, Abi::C, Abi::Efi, Abi::Interrupt];
const INLINES: [Inline; 4] = [Inline::May, Inline::Want, Inline::Always, Inline::Never];
const UNS: [Un; 7] = [Un::Neg, Un::Not, Un::Leading, Un::Trailing, Un::Ones, Un::Swap, Un::Sqrt];
const X86S: [X86; 26] = [
    X86::Trap, X86::Pause, X86::Rdtsc, X86::Cli, X86::Sti, X86::Hlt, X86::StiHlt, X86::Flags, X86::Rdmsr, X86::Wrmsr, X86::Lgdt, X86::Lidt, X86::Ltr, X86::Invlpg, X86::Wbinvd, X86::Cpuid, X86::Rdrand, X86::Enter, X86::Switch, X86::Outer, X86::Syscall,
    X86::Clone, X86::RepMovs, X86::RepStos, X86::WhichOf16AreSame, X86::Are64Same,
];
fn at<X: PartialEq>(all: &[X], x: &X) -> u8 {
    all.iter().position(|y| y == x).expect("each has a place in its list") as u8
}

#[derive(Default)]
pub struct Out(pub Vec<u8>);
impl Out {
    pub fn byte(&mut self, b: u8) {
        self.0.push(b)
    }
    pub fn n(&mut self, mut n: u64) {
        while n >= 128 {
            self.0.push(n as u8 | 128);
            n >>= 7;
        }
        self.0.push(n as u8)
    }
    pub fn i(&mut self, n: i64) {
        self.n((n << 1 ^ n >> 63) as u64)
    }
    pub fn whole(&mut self, n: u64) {
        self.0.extend_from_slice(&n.to_le_bytes())
    }
    pub fn t(&mut self, t: T) {
        self.byte(at(&TS, &t))
    }
    pub fn does(&mut self, d: &EffectOnMemory) {
        let EffectOnMemory { keeps_args: keeps, writes_behind_args: changes, writes_elsewhere: wild, said_to_be_rare: rare } = *d;
        self.n(!keeps);
        self.n(!changes);
        self.byte(wild as u8 | (rare as u8) << 1)
    }
}
pub struct In<'a>(pub &'a [u8]);
impl<'a> In<'a> {
    pub fn byte(&mut self) -> Option<u8> {
        let (b, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*b)
    }
    pub fn n(&mut self) -> Option<u64> {
        let (mut n, mut by) = (0, 0);
        loop {
            let b = self.byte()?;
            n |= (b as u64 & 127) << by;
            if b < 128 {
                return Some(n);
            }
            by += 7;
            if by > 63 {
                return None;
            }
        }
    }
    fn u(&mut self) -> Option<u32> {
        self.n()?.try_into().ok()
    }
    pub fn i(&mut self) -> Option<i64> {
        let n = self.n()?;
        Some((n >> 1) as i64 ^ -((n & 1) as i64))
    }
    fn small(&mut self) -> Option<i32> {
        self.i()?.try_into().ok()
    }
    pub fn whole(&mut self) -> Option<u64> {
        let (n, rest) = self.0.split_first_chunk::<8>()?;
        self.0 = rest;
        Some(u64::from_le_bytes(*n))
    }
    // WHY: each of them takes at least a byte, so there can't be more, and nobody makes room for what isn't there.
    pub fn how_many_follow(&mut self) -> Option<usize> {
        self.n().map(|n| n as usize).filter(|n| *n <= self.0.len())
    }
    fn one<X: Copy>(&mut self, all: &[X]) -> Option<X> {
        all.get(self.byte()? as usize).copied()
    }
    pub fn t(&mut self) -> Option<T> {
        self.one(&TS)
    }
    fn yes(&mut self) -> Option<bool> {
        self.one(&[false, true])
    }
    fn vs(&mut self) -> Option<Vec<V>> {
        let n = self.how_many_follow()?;
        (0..n).map(|_| self.u()).collect()
    }
    pub fn does(&mut self) -> Option<EffectOnMemory> {
        let (keeps, changes, b) = (!self.n()?, !self.n()?, self.byte()?);
        Some(EffectOnMemory { keeps_args: keeps, writes_behind_args: changes, writes_elsewhere: b & 1 != 0, said_to_be_rare: b & 2 != 0 })
    }
}

struct NamedOnce<K> {
    at: Map<K, u32>,
    in_order_of_first_use: Vec<LastingName>,
}
impl<K: Copy + Eq + std::hash::Hash> NamedOnce<K> {
    fn new() -> NamedOnce<K> {
        NamedOnce { at: Map::default(), in_order_of_first_use: vec![] }
    }
    fn of(&mut self, k: K, name: impl FnOnce() -> Option<u64>) -> Option<u64> {
        if let Some(n) = self.at.get(&k) {
            return Some(*n as u64);
        }
        self.in_order_of_first_use.push(name()?);
        self.at.insert(k, self.in_order_of_first_use.len() as u32 - 1);
        Some(self.in_order_of_first_use.len() as u64 - 1)
    }
}
struct Writer<'a> {
    out: Out,
    by: &'a dyn LastingNames,
    things: NamedOnce<Gid>,
    saids: NamedOnce<SaidOfNumber>,
    places: NamedOnce<u64>,
}
impl Writer<'_> {
    fn thing(&mut self, g: Gid) -> Option<()> {
        let n = self.things.of(g, || self.by.thing(g))?;
        self.out.n(n);
        Some(())
    }
    fn place(&mut self, s: Span) {
        if s == Span(0) {
            return self.out.n(0);
        }
        let (near, by) = self.by.place_near(s);
        let n = self.places.of(near, || Some(near)).unwrap_or(0);
        self.out.n(n + 1);
        self.out.n(by as u64)
    }
    fn vs(&mut self, l: &[V]) {
        self.out.n(l.len() as u64);
        l.iter().for_each(|v| self.out.n(*v as u64))
    }
    fn to(&mut self, t: &To) {
        self.out.n(t.b as u64);
        self.vs(&t.args)
    }
    fn t(&mut self, t: T) {
        self.out.t(t)
    }
    fn ts(&mut self, (a, b): (T, T)) {
        self.t(a);
        self.t(b)
    }
    fn op(&mut self, op: &Op) -> Option<()> {
        let mut say = |which_op: u8, uses: &[V]| {
            self.out.byte(which_op);
            uses.iter().for_each(|v| self.out.n(*v as u64))
        };
        match *op {
            Op::Int(n) => {
                say(0, &[]);
                self.out.i(n)
            }
            Op::Undef => say(1, &[]),
            Op::Global(g, o) => {
                say(2, &[]);
                self.thing(g)?;
                self.out.i(o as i64)
            }
            Op::Slot(s, o) => {
                say(3, &[s]);
                self.out.i(o as i64)
            }
            Op::Param(n) => say(4, &[n]),
            Op::Bin(b, x, y) => {
                say(5, &[x, y]);
                self.out.byte(at(&BINS, &b))
            }
            Op::Un(u, x) => {
                say(6, &[x]);
                match u {
                    Un::Round(n) => {
                        self.out.byte(255);
                        self.out.byte(n)
                    }
                    u => self.out.byte(at(&UNS, &u)),
                }
            }
            Op::Conv(c, x) => {
                say(7, &[x]);
                self.out.byte(at(&CONVS, &c))
            }
            Op::Cmp(c, x, y) => {
                say(8, &[x, y]);
                self.out.byte(at(&CCS, &c))
            }
            Op::Select(c, x, y) => say(9, &[c, x, y]),
            Op::CheckedBin(b, s, x, y, p) => {
                say(10, &[x, y]);
                self.out.byte(at(&BINS, &b));
                self.out.byte(s as u8);
                self.place(p)
            }
            Op::Overflows(b, s, x, y) => {
                say(11, &[x, y]);
                self.out.byte(at(&BINS, &b));
                self.out.byte(s as u8)
            }
            Op::StopIf(x, n, p) => {
                say(12, &[x]);
                self.out.byte(n);
                self.place(p)
            }
            Op::StopUnlessLess(x, y, p) => {
                say(13, &[x, y]);
                self.place(p)
            }
            Op::Load(p, o) => {
                say(14, &[p]);
                self.out.i(o as i64)
            }
            Op::Store(p, o, x) => {
                say(15, &[p, x]);
                self.out.i(o as i64)
            }
            Op::VolatileLoad(p) => say(16, &[p]),
            Op::VolatileStore(p, x) => say(17, &[p, x]),
            Op::CopyApartOrSame(p, q, n) => say(18, &[p, q, n]),
            Op::CopyOverlapping(p, q, n) => say(19, &[p, q, n]),
            Op::Fill(p, q, n) => say(20, &[p, q, n]),
            Op::Compare(p, q, n) => say(21, &[p, q, n]),
            Op::Atomic(a, p, x, y) => {
                say(22, &[p, x, y]);
                self.out.byte(at(&ATS, &a))
            }
            Op::Fence => say(23, &[]),
            Op::Call(c) => say(24, &[c]),
            Op::SecondResult(c) => say(25, &[c]),
            Op::Special(x, l) => {
                say(26, &[l]);
                let (k, n) = match x {
                    X86::In(t) => (100, at(&TS, &t)),
                    X86::Out(t) => (101, at(&TS, &t)),
                    X86::ReadCr(n) => (102, n),
                    X86::WriteCr(n) => (103, n),
                    X86::AnyHighBitOf64 => (104, 0),
                    X86::GrowWebMemory => (105, 0),
                    x => (at(&X86S, &x), 0),
                };
                self.out.byte(k);
                self.out.byte(n)
            }
            Op::HideWhatIsKnown(x) => say(27, &[x]),
            Op::SlotDone(s) => say(28, &[s]),
            Op::Note(o, x) => {
                say(29, &[x]);
                self.said(o)?
            }
            Op::Gone => say(30, &[]),
            Op::SpecialThatStays(X86SameAllThroughAFunction::FirstWordOfThisThread) => say(31, &[]),
        }
        Some(())
    }
    fn said(&mut self, o: SaidOfNumber) -> Option<()> {
        if o == SaidOfNumber::NOTHING {
            self.out.n(0);
            return Some(());
        }
        let n = self.saids.of(o, || self.by.said(o))?;
        self.out.n(n + 1);
        Some(())
    }
}
fn ints_with_the_last_of_those_that_are_the_same(all: &[Ins]) -> Map<(T, i64), V> {
    all.iter().enumerate().filter_map(|(v, i)| if let Op::Int(n) = i.op { Some(((i.t, n), v as V)) } else { None }).collect()
}
pub fn write(f: &Func, by: &dyn LastingNames) -> Option<Vec<u8>> {
    let Func { all, blocks, calls, args_of_special: lists, slots, rets, abi, inline, never_returns: never, has_contract_or_proof: careful, has_error_code: numbered, first_param_is_empty_room_for_the_result: room, address_params: points, params_nobody_else_uses: only, params_nobody_writes: fixed, effect: does, ints: known } = f;
    let mut w = Writer { out: Out(Vec::with_capacity(all.len() * 6 + 64)), by, things: NamedOnce::new(), saids: NamedOnce::new(), places: NamedOnce::new() };
    w.out.n(all.len() as u64);
    for Ins { op, t, of } in all {
        w.out.byte(at(&TS, t) | if *of == SaidOfNumber::NOTHING { 0 } else { SOMETHING_IS_SAID });
        if *of != SaidOfNumber::NOTHING {
            w.said(*of)?;
        }
        w.op(op)?;
    }
    w.out.n(blocks.len() as u64);
    for Block { params, all, end, cold } in blocks {
        w.vs(params);
        w.vs(all);
        w.out.byte(*cold as u8);
        match end {
            End::Goto(t) => {
                w.out.byte(0);
                w.to(t)
            }
            End::If(c, x, y) => {
                w.out.byte(1);
                w.out.n(*c as u64);
                w.to(x);
                w.to(y)
            }
            End::Switch(c, l, d) => {
                w.out.byte(2);
                w.out.n(*c as u64);
                w.out.n(l.len() as u64);
                for (n, t) in l {
                    w.out.i(*n);
                    w.to(t)
                }
                w.to(d)
            }
            End::Return(l) => {
                w.out.byte(3);
                w.vs(l)
            }
            End::Never => w.out.byte(4),
        }
    }
    w.out.n(calls.len() as u64);
    for Call { to, args, rets, abi, never_returns: never, effect: does, at: p } in calls {
        match to {
            Callee::Global(g) => {
                w.out.byte(0);
                w.thing(*g)?
            }
            Callee::Ptr(v) => {
                w.out.byte(1);
                w.out.n(*v as u64)
            }
        }
        w.vs(args);
        w.ts(*rets);
        w.out.byte(at(&ABIS, abi));
        w.out.byte(*never as u8);
        w.out.does(does);
        w.place(*p)
    }
    w.out.n(lists.len() as u64);
    lists.iter().for_each(|l| w.vs(l));
    w.out.n(slots.len() as u64);
    for Slot { size, align, used_bytes: used } in slots {
        w.out.n(*size as u64);
        w.out.n(*align as u64);
        w.out.n(!*used as u64);
        w.out.n((!*used >> 64) as u64)
    }
    w.ts(*rets);
    w.out.byte(at(&ABIS, abi));
    w.out.byte(at(&INLINES, inline));
    w.out.byte(*never as u8 | (*careful as u8) << 1 | (*numbered as u8) << 2 | (*room as u8) << 3);
    [points, only, fixed].into_iter().for_each(|n| w.out.n(*n));
    w.out.does(does);
    let usual = *known == ints_with_the_last_of_those_that_are_the_same(all);
    w.out.byte(usual as u8);
    if !usual {
        let mut l: Vec<_> = known.iter().map(|((t, n), v)| (at(&TS, t), *n, *v)).collect();
        l.sort_unstable();
        w.out.n(l.len() as u64);
        for (t, n, v) in l {
            w.out.byte(t);
            w.out.i(n);
            w.out.n(v as u64)
        }
    }
    let mut out = Out(Vec::with_capacity(w.out.0.len() + 8 * (w.things.in_order_of_first_use.len() + w.saids.in_order_of_first_use.len() + w.places.in_order_of_first_use.len()) + 12));
    for l in [&w.things.in_order_of_first_use, &w.saids.in_order_of_first_use, &w.places.in_order_of_first_use] {
        out.n(l.len() as u64);
        l.iter().for_each(|n| out.whole(*n));
    }
    out.0.extend_from_slice(&w.out.0);
    Some(out.0)
}

pub fn after_the_things_it_leads_to(written: &[u8]) -> &[u8] {
    let mut from = In(written);
    let bytes_of_things = from.how_many_follow().unwrap_or(0) * size_of::<LastingName>();
    from.0.get(bytes_of_things..).unwrap_or_default()
}
pub struct Outside {
    things: Vec<Gid>,
    saids: Vec<SaidOfNumber>,
    places: Vec<Span>,
}
impl Outside {
    pub fn read_before_the_function(from: &mut In, now: &dyn NumbersOfNow) -> Option<Outside> {
        let mut names = || {
            let n = from.how_many_follow()?;
            (0..n).map(|_| from.whole()).collect::<Option<Vec<u64>>>()
        };
        let (things, saids, places) = (names()?, names()?, names()?);
        Some(Outside {
            things: things.into_iter().map(|n| now.thing(n)).collect::<Option<_>>()?,
            saids: saids.into_iter().map(|n| now.said(n)).collect::<Option<_>>()?,
            places: places.into_iter().map(|n| now.place(n)).collect::<Option<_>>()?,
        })
    }
}
pub struct WithOtherNames {
    pub written: Vec<u8>,
    pub from_there_to_each_place: Vec<BytesFromThere>,
}
impl WithOtherNames {
    pub fn if_places_have_names_themselves(self) -> Option<Vec<u8>> {
        self.from_there_to_each_place.iter().all(|by| *by == 0).then_some(self.written)
    }
}
pub fn with_other_names(written: &[u8], was: &dyn NumbersOfNow, by: &dyn LastingNames) -> Option<WithOtherNames> {
    let mut from = In(written);
    let Outside { things, saids, places } = Outside::read_before_the_function(&mut from, was)?;
    let mut out = Out(Vec::with_capacity(written.len()));
    out.n(things.len() as u64);
    for g in things {
        out.whole(by.thing(g)?);
    }
    out.n(saids.len() as u64);
    for o in saids {
        out.whole(by.said(o)?);
    }
    out.n(places.len() as u64);
    let from_there_to_each_place = places.into_iter().map(|s| {
        let (near, more) = by.place_near(s);
        out.whole(near);
        more
    }).collect();
    out.0.extend_from_slice(from.0);
    Some(WithOtherNames { written: out.0, from_there_to_each_place })
}
struct Reader<'a> {
    from: In<'a>,
    out: &'a Outside,
}
impl Reader<'_> {
    fn thing(&mut self) -> Option<Gid> {
        self.out.things.get(self.from.n()? as usize).copied()
    }
    fn said(&mut self) -> Option<SaidOfNumber> {
        match self.from.n()? {
            0 => Some(SaidOfNumber::NOTHING),
            n => self.out.saids.get(n as usize - 1).copied(),
        }
    }
    fn place(&mut self) -> Option<Span> {
        match self.from.n()? {
            0 => Some(Span(0)),
            n => Some(Span(self.out.places.get(n as usize - 1)?.0.checked_add(self.from.u()?)?)),
        }
    }
    fn to(&mut self) -> Option<To> {
        Some(To { b: self.from.u()?, args: self.from.vs()? })
    }
    fn ts(&mut self) -> Option<(T, T)> {
        Some((self.from.one(&TS)?, self.from.one(&TS)?))
    }
    fn op(&mut self) -> Option<Op> {
        let r = &mut self.from;
        Some(match r.byte()? {
            0 => Op::Int(r.i()?),
            1 => Op::Undef,
            2 => {
                let g = self.thing()?;
                Op::Global(g, self.from.small()?)
            }
            3 => Op::Slot(r.u()?, r.small()?),
            4 => Op::Param(r.u()?),
            5 => {
                let (x, y) = (r.u()?, r.u()?);
                Op::Bin(r.one(&BINS)?, x, y)
            }
            6 => {
                let x = r.u()?;
                Op::Un(match r.byte()? { 255 => Un::Round(r.byte()?), n => *UNS.get(n as usize)? }, x)
            }
            7 => {
                let x = r.u()?;
                Op::Conv(r.one(&CONVS)?, x)
            }
            8 => {
                let (x, y) = (r.u()?, r.u()?);
                Op::Cmp(r.one(&CCS)?, x, y)
            }
            9 => Op::Select(r.u()?, r.u()?, r.u()?),
            10 => {
                let (x, y, b, s) = (r.u()?, r.u()?, r.one(&BINS)?, r.yes()?);
                Op::CheckedBin(b, s, x, y, self.place()?)
            }
            11 => {
                let (x, y) = (r.u()?, r.u()?);
                Op::Overflows(r.one(&BINS)?, r.yes()?, x, y)
            }
            12 => {
                let (x, n) = (r.u()?, r.byte()?);
                Op::StopIf(x, n, self.place()?)
            }
            13 => {
                let (x, y) = (r.u()?, r.u()?);
                Op::StopUnlessLess(x, y, self.place()?)
            }
            14 => Op::Load(r.u()?, r.small()?),
            15 => {
                let (p, x) = (r.u()?, r.u()?);
                Op::Store(p, r.small()?, x)
            }
            16 => Op::VolatileLoad(r.u()?),
            17 => Op::VolatileStore(r.u()?, r.u()?),
            18 => Op::CopyApartOrSame(r.u()?, r.u()?, r.u()?),
            19 => Op::CopyOverlapping(r.u()?, r.u()?, r.u()?),
            20 => Op::Fill(r.u()?, r.u()?, r.u()?),
            21 => Op::Compare(r.u()?, r.u()?, r.u()?),
            22 => {
                let (p, x, y) = (r.u()?, r.u()?, r.u()?);
                Op::Atomic(r.one(&ATS)?, p, x, y)
            }
            23 => Op::Fence,
            24 => Op::Call(r.u()?),
            25 => Op::SecondResult(r.u()?),
            26 => {
                let (l, k, n) = (r.u()?, r.byte()?, r.byte()?);
                let x = match k {
                    100 => X86::In(*TS.get(n as usize)?),
                    101 => X86::Out(*TS.get(n as usize)?),
                    102 => X86::ReadCr(n),
                    103 => X86::WriteCr(n),
                    104 => X86::AnyHighBitOf64,
                    105 => X86::GrowWebMemory,
                    k => *X86S.get(k as usize)?,
                };
                Op::Special(x, l)
            }
            27 => Op::HideWhatIsKnown(r.u()?),
            28 => Op::SlotDone(r.u()?),
            29 => {
                let x = r.u()?;
                Op::Note(self.said()?, x)
            }
            30 => Op::Gone,
            31 => Op::SpecialThatStays(X86SameAllThroughAFunction::FirstWordOfThisThread),
            _ => return None,
        })
    }
}
pub fn read_after_outside(from: In, out: &Outside) -> Option<Func> {
    let mut r = Reader { from, out };
    let n = r.from.how_many_follow()?;
    let mut all = Vec::with_capacity(n);
    for _ in 0..n {
        let b = r.from.byte()?;
        let of = if b & SOMETHING_IS_SAID != 0 { r.said()? } else { SaidOfNumber::NOTHING };
        all.push(Ins { t: *TS.get((b & !SOMETHING_IS_SAID) as usize)?, of, op: r.op()? });
    }
    let n = r.from.how_many_follow()?;
    let mut blocks = Vec::with_capacity(n);
    for _ in 0..n {
        let (params, all, cold) = (r.from.vs()?, r.from.vs()?, r.from.yes()?);
        let end = match r.from.byte()? {
            0 => End::Goto(r.to()?),
            1 => End::If(r.from.u()?, r.to()?, r.to()?),
            2 => {
                let (c, n) = (r.from.u()?, r.from.how_many_follow()?);
                let l = (0..n).map(|_| Some((r.from.i()?, r.to()?))).collect::<Option<Vec<_>>>()?;
                End::Switch(c, l, r.to()?)
            }
            3 => End::Return(r.from.vs()?),
            4 => End::Never,
            _ => return None,
        };
        blocks.push(Block { params, all, end, cold });
    }
    let n = r.from.how_many_follow()?;
    let mut calls = Vec::with_capacity(n);
    for _ in 0..n {
        let to = if r.from.yes()? { Callee::Ptr(r.from.u()?) } else { Callee::Global(r.thing()?) };
        calls.push(Call { to, args: r.from.vs()?, rets: r.ts()?, abi: r.from.one(&ABIS)?, never_returns: r.from.yes()?, effect: r.from.does()?, at: r.place()? });
    }
    let n = r.from.how_many_follow()?;
    let lists = (0..n).map(|_| r.from.vs()).collect::<Option<Vec<_>>>()?;
    let n = r.from.how_many_follow()?;
    let mut slots = Vec::with_capacity(n);
    for _ in 0..n {
        let (size, align, low, high) = (r.from.u()?, r.from.u()?, r.from.n()?, r.from.n()?);
        slots.push(Slot { size, align, used_bytes: !(low as u128 | (high as u128) << 64) });
    }
    let (rets, abi, inline, b) = (r.ts()?, r.from.one(&ABIS)?, r.from.one(&INLINES)?, r.from.byte()?);
    let (points, only, fixed, does) = (r.from.n()?, r.from.n()?, r.from.n()?, r.from.does()?);
    let known = if r.from.yes()? {
        ints_with_the_last_of_those_that_are_the_same(&all)
    } else {
        let n = r.from.how_many_follow()?;
        (0..n).map(|_| Some(((r.from.one(&TS)?, r.from.i()?), r.from.u()?))).collect::<Option<_>>()?
    };
    r.from.0.is_empty().then(|| Func { all, blocks, calls, args_of_special: lists, slots, rets, abi, inline, never_returns: b & 1 != 0, has_contract_or_proof: b & 2 != 0, has_error_code: b & 4 != 0, first_param_is_empty_room_for_the_result: b & 8 != 0, address_params: points, params_nobody_else_uses: only, params_nobody_writes: fixed, effect: does, ints: known })
}
