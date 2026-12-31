use crate::{util, defs::*, globals::*, infer::closure, keep::{File, Files}, ir::{self, sum, Abi, Blob, Gid, In, SaidOfNumber, Out, Outside}, lower::{self, Lowered, Packed}, mono::Inst, noted::{self, Whole}, opt::Span as Reach, pieces::{sources, Pieces}, run::{self, Value}, said::{self, Heard, Word}, ty::*, util::*};
use crate::mir::FnTrait;
use std::{path::Path, sync::OnceLock};

#[derive(Clone, Copy)]
enum KindOfNumber { Fn, Const, Adt, Trait }

// WHY: the first 16 bytes say who wrote it, the next 16 are a sum of the list that follows, and the last 8 are how long that is.
// After the list are the functions, each with a sum of its own in the list.
const BYTES_BEFORE_THE_LIST: usize = 16 + 16 + 8;

// WHY: if only the bodies of some functions changed since the last time, only those are looked at again. For that, what is outside of
// bodies has to be the same to the last byte, also in the libraries, and so has everything that a body can change for others: one
// that ran while compiling, or that returns something that only its body names. Otherwise nothing counts. Then all that a body can
// ask is as it was, so what was right is still right, and the same comes out. Functions that ask in which line they are count as
// changed when that is another one.
// WHY: numbers of functions and types are the same as long as nothing outside of bodies changed, which is looked at too. What macros
// declare in bodies, and closures, are told by whose they are, and places by their piece of the source.
// WHY: the file is distrusted, like in `keep`: another compiler could have written it, or something could have damaged it.
pub struct Front {
    file: File,
    who: u128,
    old: Option<Old>,
}
struct Old {
    bytes: &'static [u8],
    rest_of_the_list_at: usize,
    changed_or_in_another_line: Set<Whole>,
    // WHY: what these declare in their bodies, or hide behind `impl Trait`, is only there for others once they are checked.
    to_check_in_any_case: Set<Whole>,
    placed: Vec<BodyAndPieceWithLineAndColumn>,
    ran: Vec<Whole>,
    pieces: Pieces,
}
type BodyAndPieceWithLineAndColumn = (Whole, u32, u32, u32);

fn sum_of_all_outside_of_bodies(p: &Pieces, sums: &[u128]) -> u128 {
    let mut out = Out::default();
    for (i, (f, from)) in p.files_with_first_piece.iter().enumerate() {
        out.n(f.path.len() as u64);
        out.0.extend(f.path.as_bytes());
        out.n((p.files_with_first_piece.get(i + 1).map_or(p.all.len(), |f| f.1) - from) as u64);
    }
    for (p, sum) in p.all.iter().zip(sums) {
        out.byte(p.body.is_some() as u8);
        if p.body.is_none() {
            out.0.extend(sum.to_le_bytes());
        }
    }
    for s in places_of_all_early_by_number() {
        let (piece, by) = p.piece_and_offset(s).unwrap_or((0, 0));
        out.n(piece as u64);
        out.n(by as u64)
    }
    early().into_iter().for_each(|n| out.n(n as u64));
    sum(&out.0)
}
fn files_that_only_bodies_include() -> Vec<&'static util::File> {
    let read = noted::INCLUDED_WITH_SUM.lock().unwrap();
    let mut all: Vec<_> = files().into_iter().filter(|f| !is_source(f) && read.get(&f.path).is_some_and(|r| r.1)).collect();
    all.sort_by_key(|f| (&f.path, f.text));
    all
}
fn outermost(mut w: Whole, lates: &[noted::DeclaredInABody]) -> Option<Whole> {
    loop {
        let (k, n) = match w { Whole::Fn(f) => (KindOfNumber::Fn, f), Whole::ConstOrStatic(c) => (KindOfNumber::Const, c) };
        if n < early()[k as usize] {
            return Some(w);
        }
        w = lates.iter().find(|l| (l.from[k as usize]..l.to[k as usize]).contains(&n))?.by?.0;
    }
}
// WHY: what a macro declares in a body is only known once that is checked. So nothing can be kept if anyone could find some of it
// without its name: an impl or a trait, a type that a function hides, or attributes that could mean more than how it's
// compiled.
fn what_macros_declared_is_only_found_by_name() -> bool {
    let plain = |attrs: crate::ast::Attrs| attrs.iter().all(|a| ["inline", "cold", "doc", "allow", "expect", "must_use", "repr"].contains(&a.name.str()));
    let [fns, consts, adts, traits] = early();
    let to = counts();
    impls() == early_impls()
        && to[3] == traits
        && (fns..to[0]).all(|f| plain(func(f).ast.attrs) && !func(f).foreign && sig(f).returned_impl_traits.is_empty())
        && (consts..to[1]).all(|c| plain(konst(c).attrs) && !konst(c).foreign)
        && (adts..to[2]).all(|a| plain(adt(a).attrs))
}
fn whole(out: &mut Out, w: Whole) {
    match w {
        Whole::Fn(f) => out.n((f as u64) << 1),
        Whole::ConstOrStatic(c) => out.n((c as u64) << 1 | 1),
    }
}
fn u(from: &mut In) -> Option<u32> {
    from.n()?.try_into().ok()
}
fn read_whole(from: &mut In) -> Option<Whole> {
    let n = from.n()?;
    let (k, i) = (if n & 1 == 0 { KindOfNumber::Fn } else { KindOfNumber::Const }, u32::try_from(n >> 1).ok()?);
    (i < early()[k as usize]).then_some(if n & 1 == 0 { Whole::Fn(i) } else { Whole::ConstOrStatic(i) })
}
fn long(from: &mut In) -> Option<u128> {
    Some(from.whole()? as u128 | (from.whole()? as u128) << 64)
}
fn many<X>(from: &mut In, mut f: impl FnMut(&mut In) -> Option<X>) -> Option<Vec<X>> {
    let n = from.how_many_follow()?;
    (0..n).map(|_| f(from)).collect()
}
fn text(from: &mut In) -> Option<&'static str> {
    let n = from.how_many_follow()?;
    let (b, rest) = from.0.split_at(n);
    from.0 = rest;
    std::str::from_utf8(b).ok().map(|s| &*s.to_string().leak())
}
fn put_text(out: &mut Out, s: &str) {
    out.n(s.len() as u64);
    out.0.extend(s.as_bytes());
}

impl Front {
    pub fn new(files: &mut Files) -> Front {
        let file = File { path: std::mem::take(&mut files.front.path), bytes: vec![] };
        let bytes = std::mem::take(&mut files.front.bytes).leak();
        Front { old: Old::new(bytes, files.who), who: files.who, file }
    }
    pub fn nothing_outside_of_bodies_changed(&self) -> bool {
        self.old.is_some()
    }
    pub fn needs(&self, w: Whole) -> bool {
        let late = match w { Whole::Fn(f) => f >= early()[KindOfNumber::Fn as usize], Whole::ConstOrStatic(c) => c >= early()[KindOfNumber::Const as usize] };
        self.old.as_ref().is_none_or(|o| late || o.to_check_in_any_case.contains(&w) || o.changed_or_in_another_line.contains(&w))
    }
    // WHY: the kept numbers of what bodies declared are only right once all that is in `to_check_in_any_case` was checked. If this can't be
    // read, nothing was kept.
    pub fn load(&mut self) -> bool {
        let Some(old) = &self.old else { return false };
        match Some(old).filter(|_| what_macros_declared_is_only_found_by_name()).and_then(KeptWithNumbersOfNow::new) {
            Some(l) => KEPT_WITH_NUMBERS_OF_NOW.set(l).is_ok(),
            None => {
                self.old = None;
                false
            }
        }
    }
    // WHY: it's written before anything is made fast, as what was lowered is gone then. What goes wrong after this is no reason not
    // to write it: all of it is right so far.
    pub fn save(&self, all: &[Gid]) {
        if KEPT_WITH_NUMBERS_OF_NOW.get().is_some_and(|l| l.made_again.load(std::sync::atomic::Ordering::Relaxed) < WORTH_WRITING_DOWN_ALL_AGAIN) {
            return;
        }
        // WHY: what only needed an impl to be right leaves no trace of that in its steps, so nobody could tell later that it's gone. No
        // test shows this without luck: whoever looks for one and isn't checked again is checked at the same time as who declares it.
        let bytes = Some(self.old.as_ref()).filter(|_| what_macros_declared_is_only_found_by_name()).and_then(Saver::new).and_then(|s| s.save(self.who, all));
        bytes.into_iter().for_each(|b| self.file.write(b));
    }
}
// WHY: to write down all of them costs more than to make a few again each time.
const WORTH_WRITING_DOWN_ALL_AGAIN: u32 = 400;

impl Old {
    fn new(bytes: &'static [u8], who: u128) -> Option<Old> {
        if bytes.len() < BYTES_BEFORE_THE_LIST || bytes[..16] != who.to_le_bytes() {
            return None;
        }
        let list = bytes[BYTES_BEFORE_THE_LIST..].get(..u64::from_le_bytes(bytes[32..40].try_into().unwrap()) as usize)?;
        if bytes[16..32] != sum(list).to_le_bytes() {
            return None;
        }
        let from = &mut In(list);
        let own = sources();
        let sums = own.sum_of_each();
        if long(from)? != sum_of_all_outside_of_bodies(own, &sums) {
            return None;
        }
        let mut more = vec![];
        for _ in 0..from.how_many_follow()? {
            let (path, was, source) = (text(from)?, long(from)?, from.byte()? != 0);
            let now = std::fs::read(path).ok().filter(|b| sum(b) == was)?;
            noted::included(Path::new(path), &now, source);
            if source {
                more.push(add_file(path, String::from_utf8(now).ok()?));
            }
        }
        for _ in 0..from.how_many_follow()? {
            let (key, was) = (text(from)?, long(from)?);
            let now = std::env::var(key).ok();
            if noted::answer(now.as_deref()) != was {
                return None;
            }
            noted::asked_of_the_environment(key, now.as_deref());
        }
        let mut changed = Set::default();
        let mut of: Map<usize, Vec<u32>> = Map::default();
        (0..early()[0]).for_each(|f| if let Some(b) = func(f).ast.body { of.entry(b as *const _ as usize).or_default().push(f) });
        for (p, now) in own.all.iter().zip(sums) {
            if let Some(b) = p.body {
                if long(from)? != now {
                    changed.extend(of.get(&(b as *const _ as usize)).into_iter().flatten().map(|f| Whole::Fn(*f)));
                }
            }
        }
        // WHY: `Saver::new` counted the pieces in this order, and what follows names them by their number.
        let pieces = Pieces::with_each_once(own, &more);
        let placed = many(from, |from| Some((read_whole(from)?, u(from)?, u(from)?, u(from)?)))?;
        for (w, p, line, column) in &placed {
            let (_, l, c) = Span(pieces.all.get(*p as usize)?.at).place();
            if (l, c) != (*line, *column) {
                changed.insert(*w);
            }
        }
        // WHY: what ran while compiling, and what is behind an `impl Trait`, also changes others that don't say so in what was kept.
        let (ran, hides) = (many(from, read_whole)?, many(from, read_whole)?);
        if changed.iter().any(|w| matches!(w, Whole::ConstOrStatic(_))) || ran.iter().chain(&hides).any(|w| changed.contains(w)) {
            return None;
        }
        let to_check_in_any_case = many(from, read_whole)?.into_iter().chain(hides).collect();
        Some(Old { bytes, rest_of_the_list_at: BYTES_BEFORE_THE_LIST + list.len() - from.0.len(), changed_or_in_another_line: changed, to_check_in_any_case, placed, ran, pieces })
    }
}

// WHY: what belongs to something that changed is `None`, and another `None` around that says that the file isn't as `save` writes it.
struct KeptWithNumbersOfNow {
    bytes: &'static [u8],
    things: Vec<Option<Gid>>,
    by: Map<Gid, u32>,
    types: Vec<Option<Ty>>,
    saids: Vec<Option<SaidOfNumber>>,
    pieces: Vec<Span>,
    place_length_and_sum: Vec<(usize, usize, u128)>,
    changed: Set<Whole>,
    made_again: std::sync::atomic::AtomicU32,
}
static KEPT_WITH_NUMBERS_OF_NOW: OnceLock<KeptWithNumbersOfNow> = OnceLock::new();
pub fn lowered(i: Inst) -> Option<Packed> {
    let l = KEPT_WITH_NUMBERS_OF_NOW.get()?;
    let it = l.find(code(i)).filter(|_| i.whole().is_none_or(|w| !l.changed.contains(&w))).and_then(|mut from| {
        let heard = l.heard(&mut from)?;
        let things = |from: &mut In| many(from, |from| ir::NumbersOfNow::thing(l, from.n()?));
        let (names, calls, steps) = (things(&mut from)?, things(&mut from)?, from.n()? as usize);
        if let Some(p) = Packed::as_if_lowered_again(from.0, &OnlyInOwnPieces(l), &heard, &names, &calls, steps) {
            return Some(p);
        }
        let out = Outside::read_before_the_function(&mut from, l)?;
        Some(Packed::new(Lowered { f: ir::read_after_outside(from, &out)?, heard }))
    });
    if it.is_none() {
        l.made_again.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    it
}
pub fn value(i: Inst) -> Option<Value> {
    let Inst::ConstOrStartOfStatic(c, []) = i else { return None };
    let l = KEPT_WITH_NUMBERS_OF_NOW.get()?;
    let mut from = l.find(global(Global::Static(c)))?;
    Some(Value { heard: l.heard(&mut from)?, blob: l.blob(&mut from)?? })
}
impl ir::NumbersOfNow for KeptWithNumbersOfNow {
    fn thing(&self, n: u64) -> Option<Gid> {
        *self.things.get(n as usize)?
    }
    fn said(&self, n: u64) -> Option<SaidOfNumber> {
        *self.saids.get(n as usize)?
    }
    fn place(&self, n: u64) -> Option<Span> {
        self.pieces.get(n as usize).copied()
    }
}
// WHY: what isn't in a piece that is there each time has another name when it's lowered again.
struct OnlyInOwnPieces<'a>(&'a KeptWithNumbersOfNow);
impl ir::NumbersOfNow for OnlyInOwnPieces<'_> {
    fn thing(&self, n: u64) -> Option<Gid> {
        self.0.thing(n)
    }
    fn said(&self, n: u64) -> Option<SaidOfNumber> {
        self.0.said(n)
    }
    fn place(&self, n: u64) -> Option<Span> {
        self.0.place(n).filter(|_| (n as usize) < sources().all.len())
    }
}
struct FirstNumbersOfWhatBodiesDeclared(Vec<Option<[u32; 4]>>);
impl FirstNumbersOfWhatBodiesDeclared {
    fn read(&self, from: &mut In, k: KindOfNumber) -> Option<Option<u32>> {
        let n = u(from)?;
        if n & 1 == 0 {
            return (n >> 1 < early()[k as usize]).then_some(Some(n >> 1));
        }
        let by = u(from)?;
        Some(self.0.get(n as usize >> 1)?.map(|l| l[k as usize] + by))
    }
    fn whole(&self, from: &mut In) -> Option<Option<Whole>> {
        Some(if from.byte()? == 0 { self.read(from, KindOfNumber::Fn)?.map(Whole::Fn) } else { self.read(from, KindOfNumber::Const)?.map(Whole::ConstOrStatic) })
    }
}
const HOWS: [Abi; 4] = [Abi::Own, Abi::C, Abi::Efi, Abi::Interrupt];
const FNS: [FnTrait; 3] = [FnTrait::Fn, FnTrait::FnMut, FnTrait::FnOnce];
fn one_ty(from: &mut In, all: &[Option<Ty>]) -> Option<Option<Ty>> {
    all.get(from.n()? as usize).copied()
}
fn tys(from: &mut In, all: &[Option<Ty>]) -> Option<Option<Tys>> {
    Some(many(from, |from| one_ty(from, all))?.into_iter().collect::<Option<Vec<_>>>().map(|l| list(&l)))
}
impl KeptWithNumbersOfNow {
    fn new(old: &Old) -> Option<KeptWithNumbersOfNow> {
        let end = BYTES_BEFORE_THE_LIST + u64::from_le_bytes(old.bytes[32..40].try_into().unwrap()) as usize;
        let from = &mut In(&old.bytes[old.rest_of_the_list_at..end]);
        let names: Vec<Sym> = many(from, text)?.into_iter().map(sym).collect();
        let name = |from: &mut In| names.get(from.n()? as usize).copied();
        let lates = noted::declared_in_bodies();
        let mut numbers = FirstNumbersOfWhatBodiesDeclared(vec![]);
        for _ in 0..from.how_many_follow()? {
            let (by, nth) = (numbers.whole(from)?, u(from)?);
            let count = [u(from)?, u(from)?, u(from)?, u(from)?];
            let there = by.filter(|w| outermost(*w, &lates).is_some_and(|w| !old.changed_or_in_another_line.contains(&w)));
            numbers.0.push(match there {
                Some(w) => Some(lates.iter().find(|l| l.by == Some((w, nth)) && (0..4).all(|k| l.to[k] - l.from[k] == count[k]))?.from),
                None => None,
            });
        }
        let gone = |w: Whole| outermost(w, &lates).is_none_or(|w| old.changed_or_in_another_line.contains(&w));
        let pieces: Vec<Span> = old.pieces.all.iter().map(|p| Span(p.at)).collect();
        let closures = many(from, |from| {
            let (by, nth, near, off) = (numbers.whole(from)?, u(from)?, *pieces.get(from.n()? as usize)?, u(from)?);
            Some(by.filter(|w| !gone(*w)).map(|w| noted::closure_of(w, nth, Span(near.0 + off))))
        })?;
        let n = from.how_many_follow()?;
        let mut types: Vec<Option<Ty>> = Vec::with_capacity(n);
        for _ in 0..n {
            let t = |from: &mut In| one_ty(from, &types);
            let l = |from: &mut In| tys(from, &types);
            let kind = match from.byte()? {
                0 => Some(Kind::Int(*Int::ALL.get(from.byte()? as usize)?)),
                1 => Some(Kind::Float(from.byte()?)),
                2 => Some(Kind::Bool),
                3 => Some(Kind::Char),
                4 => Some(Kind::Str),
                5 => Some(Kind::Never),
                k @ (6 | 7) => {
                    let m = from.byte()? != 0;
                    t(from)?.map(|t| if k == 6 { Kind::Ref(m, t) } else { Kind::Ptr(m, t) })
                }
                8 => t(from)?.map(Kind::Slice),
                9 => t(from)?.zip(t(from)?).map(|(t, n)| Kind::Array(t, n)),
                10 => l(from)?.map(Kind::Tuple),
                11 => numbers.read(from, KindOfNumber::Adt)?.zip(l(from)?).map(|(a, l)| Kind::Adt(a, l)),
                12 => {
                    let how = How { abi: *HOWS.get(from.byte()? as usize)?, risky: from.byte()? != 0 };
                    l(from)?.zip(t(from)?).map(|(l, r)| Kind::Fn(how, l, r))
                }
                13 => numbers.read(from, KindOfNumber::Fn)?.zip(l(from)?).map(|(f, l)| Kind::FnDef(f, l)),
                14 => closures.get(from.n()? as usize)?.zip(l(from)?).map(|(c, l)| Kind::Closure(c, l)),
                15 => {
                    let all = many(from, |from| {
                        let (of, args) = (numbers.read(from, KindOfNumber::Trait)?, l(from)?);
                        let binds = many(from, |from| Some((name(from)?, t(from)?)))?.into_iter().map(|(n, t)| Some((n, t?))).collect::<Option<Vec<_>>>();
                        Some(of.zip(args).zip(binds).map(|((of, args), b)| DynBound { of, args, binds: keep_all(b) }))
                    })?;
                    all.into_iter().collect::<Option<Vec<_>>>().map(|l| Kind::Dyn(keep_all(l)))
                }
                16 => Some(Kind::Param(u(from)?, name(from)?)),
                17 => {
                    let (of, n) = (numbers.read(from, KindOfNumber::Trait)?, name(from)?);
                    of.zip(l(from)?).map(|(of, l)| Kind::Proj(of, n, l))
                }
                18 => {
                    let (f, n) = (numbers.read(from, KindOfNumber::Fn)?, u(from)?);
                    f.zip(l(from)?).map(|(f, l)| Kind::Opaque(f, n, l))
                }
                19 => Some(Kind::Const(long(from)? as i128)),
                20 => {
                    let (a, v) = (numbers.read(from, KindOfNumber::Adt)?, u(from)?);
                    a.zip(l(from)?).map(|(a, l)| Kind::FnDef(ctor(a, v), l))
                }
                _ => return None,
            };
            types.push(kind.map(mk));
        }
        for c in &closures {
            let (kind, params, ret, holds) = (*FNS.get(from.byte()? as usize)?, tys(from, &types)?, one_ty(from, &types)?, tys(from, &types)?);
            if let Some(c) = c {
                // WHY: for a closure that was checked again, these are there already and the same.
                let it = closure(*c);
                let _ = (it.sig.set((params?, ret?)), it.holds.set(holds?.to_vec()));
                let _ = it.kind.set(kind);
            }
        }
        let saids = many(from, |from| {
            Some(match from.byte()? {
                0 => Some(said::between(from.i()?, from.i()?)),
                _ => {
                    let (t, v, i) = (one_ty(from, &types)?, u(from)?, u(from)?);
                    t.map(|t| said::field_of(t, v, i))
                }
            })
        })?;
        let mut it = KeptWithNumbersOfNow {
            bytes: old.bytes, things: vec![], by: Map::default(), types, saids, place_length_and_sum: vec![], changed: old.changed_or_in_another_line.clone(), made_again: Default::default(),
            pieces,
        };
        for _ in 0..from.how_many_follow()? {
            let t = |from: &mut In| one_ty(from, &it.types);
            let l = |from: &mut In| tys(from, &it.types);
            let g = match from.byte()? {
                0 => numbers.read(from, KindOfNumber::Fn)?.zip(l(from)?).map(|(f, l)| Inst::Fn(f, l)).map(Global::Code),
                1 => closures.get(from.n()? as usize)?.zip(l(from)?).map(|(c, l)| Inst::Closure(c, l)).map(Global::Code),
                2 => t(from)?.map(Inst::DropInPlace).map(Global::Code),
                3 => {
                    let k = *FNS.get(from.byte()? as usize)?;
                    t(from)?.zip(t(from)?).map(|(t, u)| Inst::CallBehindPointer(k, t, u)).map(Global::Code)
                }
                4 => closures.get(from.n()? as usize)?.zip(l(from)?).map(|(c, l)| Inst::ClosureAsFn(c, l)).map(Global::Code),
                5 => {
                    let (a, v) = (numbers.read(from, KindOfNumber::Adt)?, u(from)?);
                    a.zip(l(from)?).map(|(a, l)| Inst::Ctor(a, v, l)).map(Global::Code)
                }
                6 => t(from)?.map(Inst::CloneOfParts).map(Global::Code),
                7 => Some(Global::Foreign(name(from)?)),
                8 => numbers.read(from, KindOfNumber::Const)?.map(Global::Static),
                9 => it.blob(from)?.map(|b| Global::Data(keep(b))),
                _ => return None,
            };
            it.things.push(g.map(global));
        }
        it.by = it.things.iter().zip(0..).filter_map(|(g, i)| Some(((*g)?, i))).collect();
        let mut at = end;
        it.place_length_and_sum = many(from, |from| {
            let (n, sum) = (from.n()? as usize, long(from)?);
            at = at.checked_add(n)?;
            Some((at - n, n, sum))
        })?;
        from.0.is_empty().then_some(it)
    }
    fn find(&self, g: Gid) -> Option<In<'static>> {
        let (at, n, was) = *self.place_length_and_sum.get(*self.by.get(&g)? as usize)?;
        let b = self.bytes.get(at..at.checked_add(n)?)?;
        (n > 0 && sum(b) == was).then_some(In(b))
    }
    fn blob(&self, from: &mut In) -> Option<Option<Blob>> {
        let (align, n) = (u(from)?, from.how_many_follow()?);
        let (bytes, rest) = from.0.split_at(n);
        from.0 = rest;
        let links = many(from, |from| Some((u(from)?, *self.things.get(from.n()? as usize)?, from.i()?)))?;
        let links: Option<Vec<_>> = links.into_iter().map(|(at, to, by)| Some((at, to?, by))).collect();
        Some(links.map(|links| Blob { bytes: bytes.to_vec(), links, align }))
    }
    fn heard(&self, from: &mut In) -> Option<Heard> {
        let mut h = Heard::default();
        let said = |from: &mut In| *self.saids.get(from.n()? as usize)?;
        let ty = |from: &mut In| one_ty(from, &self.types)?;
        for _ in 0..from.how_many_follow()? {
            h.all.insert(match from.byte()? {
                0 => Word::SomeoneHasTheAddressOf(said(from)?),
                1 => Word::ComesFromSomewhereElse(ty(from)?),
                2 => Word::AddressLosesSize(ty(from)?, ty(from)?),
                _ => Word::AskedForTypeId(ty(from)?),
            });
        }
        for _ in 0..from.how_many_follow()? {
            h.put_while_compiling.insert(said(from)?, Reach { u: (from.n()?, from.n()?), s: (from.i()?, from.i()?), slow: from.byte()? != 0 });
        }
        Some(h)
    }
}

struct Saver {
    pieces: Pieces,
    lates: Vec<noted::DeclaredInABody>,
    placed: Vec<BodyAndPieceWithLineAndColumn>,
    ran: Vec<Whole>,
    names: Vec<Sym>,
    called: Map<Sym, u32>,
    types_after_those_in_them: Out,
    ty: Map<Ty, u32>,
    closures: Vec<u32>,
    closure: Map<u32, u32>,
    things: Vec<u32>,
}
impl ir::LastingNames for Saver {
    fn thing(&self, g: Gid) -> Option<u64> {
        self.things.get(g as usize).filter(|n| **n != u32::MAX).map(|n| *n as u64)
    }
    fn said(&self, o: SaidOfNumber) -> Option<u64> {
        Some(o.n() as u64 - 1)
    }
    fn place_near(&self, s: Span) -> (u64, u32) {
        const IN_NO_FILE: u64 = u64::MAX;
        self.pieces.piece_and_offset(s).map_or((IN_NO_FILE, 0), |(p, by)| (p as u64, by))
    }
}
impl Saver {
    fn new(old: Option<&Old>) -> Option<Saver> {
        let lates = noted::declared_in_bodies();
        let own = sources();
        let pieces = Pieces::with_each_once(own, &files_that_only_bodies_include());
        let mut placed: Vec<BodyAndPieceWithLineAndColumn> = vec![];
        let mut ran: Set<Whole> = Set::default();
        if let Some(o) = old {
            placed.extend(o.placed.iter().filter(|p| !o.changed_or_in_another_line.contains(&p.0)));
            ran.extend(&o.ran);
        }
        for (w, at) in noted::ASKED_IN_WHICH_LINE_IT_IS.lock().unwrap().iter() {
            let (p, _) = pieces.piece_and_offset(*at)?;
            let (_, line, column) = Span(pieces.all[p].at).place();
            // WHY: if it wasn't asked in a body, anyone can know the line by now, so nothing can be kept.
            placed.push((outermost((*w)?, &lates)?, p as u32, line, column));
        }
        for w in noted::RAN_WHILE_COMPILING.lock().unwrap().iter().flatten() {
            ran.insert(outermost(*w, &lates)?);
        }
        placed.sort_unstable_by_key(|p| (p.1, p.2, p.3, key(p.0)));
        placed.dedup();
        let ran = in_order(ran.into_iter().collect());
        Some(Saver {
            pieces, lates, placed, ran, names: vec![], called: Map::default(), types_after_those_in_them: Out::default(), ty: Map::default(), closures: vec![], closure: Map::default(), things: vec![u32::MAX; globals() as usize],
        })
    }
    fn number(&self, out: &mut Out, k: KindOfNumber, n: u32) -> Option<()> {
        if n < early()[k as usize] {
            out.n((n as u64) << 1);
            return Some(());
        }
        let i = self.lates.iter().position(|l| (l.from[k as usize]..l.to[k as usize]).contains(&n))?;
        out.n((i as u64) << 1 | 1);
        out.n((n - self.lates[i].from[k as usize]) as u64);
        Some(())
    }
    fn whole(&self, out: &mut Out, w: Whole) -> Option<()> {
        match w {
            Whole::Fn(f) => {
                out.byte(0);
                self.number(out, KindOfNumber::Fn, f)
            }
            Whole::ConstOrStatic(c) => {
                out.byte(1);
                self.number(out, KindOfNumber::Const, c)
            }
        }
    }
    fn name(&mut self, s: Sym) -> u64 {
        *self.called.entry(s).or_insert_with(|| {
            self.names.push(s);
            self.names.len() as u32 - 1
        }) as u64
    }
    fn closed(&mut self, c: u32) -> u64 {
        *self.closure.entry(c).or_insert_with(|| {
            self.closures.push(c);
            self.closures.len() as u32 - 1
        }) as u64
    }
    fn number_of_type(&mut self, t: Ty) -> Option<u64> {
        if let Some(n) = self.ty.get(&t) {
            return Some(*n as u64);
        }
        let mut out = Out::default();
        match *t {
            Kind::Int(i) => {
                out.byte(0);
                out.byte(i as u8)
            }
            Kind::Float(n) => {
                out.byte(1);
                out.byte(n)
            }
            Kind::Bool => out.byte(2),
            Kind::Char => out.byte(3),
            Kind::Str => out.byte(4),
            Kind::Never => out.byte(5),
            Kind::Ref(m, u) | Kind::Ptr(m, u) => {
                let n = self.number_of_type(u)?;
                out.byte(if matches!(*t, Kind::Ref(..)) { 6 } else { 7 });
                out.byte(m as u8);
                out.n(n)
            }
            Kind::Slice(e) => {
                let n = self.number_of_type(e)?;
                out.byte(8);
                out.n(n)
            }
            Kind::Array(e, n) => {
                let l = [self.number_of_type(e)?, self.number_of_type(n)?];
                out.byte(9);
                l.into_iter().for_each(|n| out.n(n))
            }
            Kind::Tuple(l) => {
                out.byte(10);
                self.tys(&mut out, l)?
            }
            Kind::Adt(a, l) => {
                out.byte(11);
                self.number(&mut out, KindOfNumber::Adt, a)?;
                self.tys(&mut out, l)?
            }
            Kind::Fn(how, l, r) => {
                out.byte(12);
                out.byte(HOWS.iter().position(|a| *a == how.abi)? as u8);
                out.byte(how.risky as u8);
                self.tys(&mut out, l)?;
                self.put(&mut out, r)?
            }
            Kind::FnDef(f, l) => {
                match as_ctor(f) {
                    Some((a, v)) => {
                        out.byte(20);
                        self.number(&mut out, KindOfNumber::Adt, a)?;
                        out.n(v as u64)
                    }
                    None => {
                        out.byte(13);
                        self.number(&mut out, KindOfNumber::Fn, f)?
                    }
                }
                self.tys(&mut out, l)?
            }
            Kind::Closure(c, l) => {
                out.byte(14);
                out.n(self.closed(c));
                self.tys(&mut out, l)?
            }
            Kind::Dyn(all) => {
                out.byte(15);
                out.n(all.len() as u64);
                for b in all {
                    self.number(&mut out, KindOfNumber::Trait, b.of)?;
                    self.tys(&mut out, b.args)?;
                    out.n(b.binds.len() as u64);
                    for (n, t) in b.binds {
                        out.n(self.name(*n));
                        self.put(&mut out, *t)?
                    }
                }
            }
            Kind::Param(i, n) => {
                out.byte(16);
                out.n(i as u64);
                out.n(self.name(n))
            }
            Kind::Proj(of, n, l) => {
                out.byte(17);
                self.number(&mut out, KindOfNumber::Trait, of)?;
                out.n(self.name(n));
                self.tys(&mut out, l)?
            }
            Kind::Opaque(f, n, l) => {
                out.byte(18);
                self.number(&mut out, KindOfNumber::Fn, f)?;
                out.n(n as u64);
                self.tys(&mut out, l)?
            }
            Kind::Const(n) => {
                out.byte(19);
                out.0.extend(n.to_le_bytes())
            }
            Kind::Infer(_) | Kind::At(_) | Kind::In(..) | Kind::Error => return None,
        }
        self.types_after_those_in_them.0.extend(out.0);
        let n = self.ty.len() as u32;
        self.ty.insert(t, n);
        Some(n as u64)
    }
    fn put(&mut self, out: &mut Out, t: Ty) -> Option<()> {
        out.n(self.number_of_type(t)?);
        Some(())
    }
    fn tys(&mut self, out: &mut Out, l: &[Ty]) -> Option<()> {
        out.n(l.len() as u64);
        l.iter().try_for_each(|t| self.put(out, *t))
    }
    fn blob(&self, out: &mut Out, b: &Blob) -> Option<()> {
        out.n(b.align as u64);
        out.n(b.bytes.len() as u64);
        out.0.extend_from_slice(&b.bytes);
        out.n(b.links.len() as u64);
        for (at, g, by) in &b.links {
            out.n(*at as u64);
            out.n(ir::LastingNames::thing(self, *g)?);
            out.i(*by)
        }
        Some(())
    }
    fn heard(&self, out: &mut Out, h: &Heard) -> Option<()> {
        let ty = |t: &Ty| Some(*self.ty.get(t)? as u64);
        out.n(h.all.len() as u64);
        for w in &h.all {
            match w {
                Word::SomeoneHasTheAddressOf(o) => {
                    out.byte(0);
                    out.n(o.n() as u64 - 1)
                }
                Word::ComesFromSomewhereElse(t) => {
                    out.byte(1);
                    out.n(ty(t)?)
                }
                Word::AddressLosesSize(a, b) => {
                    out.byte(2);
                    out.n(ty(a)?);
                    out.n(ty(b)?)
                }
                Word::AskedForTypeId(t) => {
                    out.byte(3);
                    out.n(ty(t)?)
                }
            }
        }
        out.n(h.put_while_compiling.len() as u64);
        for (o, s) in &h.put_while_compiling {
            out.n(o.n() as u64 - 1);
            [s.u.0, s.u.1].into_iter().for_each(|n| out.n(n));
            [s.s.0, s.s.1].into_iter().for_each(|n| out.i(n));
            out.byte(s.slow as u8)
        }
        Some(())
    }
    fn save(mut self, who: u128, all: &[Gid]) -> Option<Vec<u8>> {
        // WHY: data is read back in this order, and needs what it leads to. That comes first, and nothing else here leads to data.
        let mut order: Vec<Gid> = all.iter().copied().filter(|g| !matches!(get(*g), Global::Data(_))).collect();
        fn after(g: Gid, seen: &mut Set<Gid>, order: &mut Vec<Gid>) {
            if let Global::Data(b) = get(g) {
                if seen.insert(g) {
                    b.links.iter().for_each(|l| after(l.1, seen, order));
                    order.push(g);
                }
            }
        }
        let mut seen = Set::default();
        all.iter().for_each(|g| after(*g, &mut seen, &mut order));
        order.iter().zip(0..).for_each(|(g, i)| self.things[*g as usize] = i);

        let mut things = Out::default();
        things.n(order.len() as u64);
        for g in &order {
            let out = &mut things;
            match get(*g) {
                Global::Code(i) => match i {
                    Inst::Fn(f, l) => {
                        out.byte(0);
                        self.number(out, KindOfNumber::Fn, f)?;
                        self.tys(out, l)?
                    }
                    Inst::Closure(c, l) | Inst::ClosureAsFn(c, l) => {
                        out.byte(if matches!(i, Inst::Closure(..)) { 1 } else { 4 });
                        out.n(self.closed(c));
                        self.tys(out, l)?
                    }
                    Inst::DropInPlace(t) | Inst::CloneOfParts(t) => {
                        out.byte(if matches!(i, Inst::DropInPlace(_)) { 2 } else { 6 });
                        self.put(out, t)?
                    }
                    Inst::CallBehindPointer(k, t, u) => {
                        out.byte(3);
                        out.byte(k as u8);
                        self.put(out, t)?;
                        self.put(out, u)?
                    }
                    Inst::Ctor(a, v, l) => {
                        out.byte(5);
                        self.number(out, KindOfNumber::Adt, a)?;
                        out.n(v as u64);
                        self.tys(out, l)?
                    }
                    Inst::ConstOrStartOfStatic(..) | Inst::ConstWithoutAName(..) => return None,
                },
                Global::Foreign(s) => {
                    out.byte(7);
                    out.n(self.name(s))
                }
                Global::Static(c) => {
                    out.byte(8);
                    self.number(out, KindOfNumber::Const, c)?
                }
                Global::PartOfAFunction(..) | Global::LeftByAPartOfAFunction => unreachable!("the linker makes these, after everything else"),
                Global::Data(b) => {
                    out.byte(9);
                    self.blob(out, b)?
                }
            }
        }
        let mut saids = Out::default();
        saids.n(said::said() as u64);
        for o in 1..=said::said() {
            match said::stands_for(SaidOfNumber::new(o)) {
                Ok((lo, hi)) => {
                    saids.byte(0);
                    saids.i(lo);
                    saids.i(hi)
                }
                Err((t, v, i)) => {
                    saids.byte(1);
                    self.put(&mut saids, t)?;
                    saids.n(v as u64);
                    saids.n(i as u64)
                }
            }
        }
        // WHY: the threads below can only read `self`, so all types get their numbers before.
        let here: Vec<Option<std::sync::Arc<lower::Packed>>> = order.iter().map(|g| if let Global::Code(i) = get(*g) { Some(lower::lowered(i)) } else { None }).collect();
        let with: Vec<Option<(Option<&lower::Packed>, &Heard, Option<&Blob>)>> = order.iter().zip(&here).map(|(g, l)| match get(*g) {
            Global::Code(_) => l.as_ref().map(|l| (Some(&**l), &l.heard, None)),
            Global::Static(s) => run::value(Inst::ConstOrStartOfStatic(s, &[]), Span(0)).map(|v| (None, &v.heard, Some(&v.blob))),
            _ => None,
        }).collect();
        for w in with.iter().flatten().flat_map(|w| &w.1.all) {
            match w {
                Word::SomeoneHasTheAddressOf(_) => {}
                Word::ComesFromSomewhereElse(t) | Word::AskedForTypeId(t) => drop(self.number_of_type(*t)?),
                Word::AddressLosesSize(a, b) => drop((self.number_of_type(*a)?, self.number_of_type(*b)?)),
            }
        }
        let mut closed = Out::default();
        let mut i = 0;
        while let Some(c) = self.closures.get(i).copied() {
            let it = closure(c);
            let (params, ret) = it.sig.get()?;
            closed.byte(*it.kind.get()? as u8);
            self.tys(&mut closed, params)?;
            self.put(&mut closed, *ret)?;
            self.tys(&mut closed, it.holds.get()?)?;
            i += 1;
        }
        let parts = each(&with, |w| {
            let mut out = Out::default();
            if let Some((f, heard, blob)) = w {
                self.heard(&mut out, heard)?;
                match (f, blob) {
                    (Some(f), _) => {
                        for l in [&f.names, &f.calls_as_often_as_made] {
                            out.n(l.len() as u64);
                            for g in l.iter() {
                                out.n(ir::LastingNames::thing(&self, *g)?);
                            }
                        }
                        out.n(f.steps as u64);
                        match f.with_other_names(&self)?.if_places_have_names_themselves() {
                            Some(b) => out.0.extend(b),
                            None => out.0.extend(ir::write(&f.f(), &self)?),
                        }
                    }
                    (_, Some(b)) => self.blob(&mut out, b)?,
                    _ => {}
                }
            }
            let n = sum(&out.0);
            Some((out.0, n))
        }).into_iter().collect::<Option<Vec<_>>>()?;

        let mut out = Out::default();
        let own = sources();
        let sums = own.sum_of_each();
        out.0.extend(sum_of_all_outside_of_bodies(own, &sums).to_le_bytes());
        let read = noted::INCLUDED_WITH_SUM.lock().unwrap();
        out.n(read.len() as u64);
        for (path, (sum, source)) in read.iter() {
            put_text(&mut out, path);
            out.0.extend(sum.to_le_bytes());
            out.byte(*source as u8)
        }
        let asked = noted::ASKED_OF_THE_ENVIRONMENT.lock().unwrap();
        out.n(asked.len() as u64);
        for (key, sum) in asked.iter() {
            put_text(&mut out, key);
            out.0.extend(sum.to_le_bytes())
        }
        own.all.iter().zip(&sums).filter(|p| p.0.body.is_some()).for_each(|p| out.0.extend(p.1.to_le_bytes()));
        out.n(self.placed.len() as u64);
        for (w, p, line, column) in &self.placed {
            whole(&mut out, *w);
            [*p, *line, *column].into_iter().for_each(|n| out.n(n as u64))
        }
        out.n(self.ran.len() as u64);
        self.ran.iter().for_each(|w| whole(&mut out, *w));
        let hides: Vec<u32> = (0..early()[0]).filter(|f| !sig(*f).returned_impl_traits.is_empty()).collect();
        out.n(hides.len() as u64);
        hides.into_iter().for_each(|f| whole(&mut out, Whole::Fn(f)));
        let to_check_in_any_case = in_order(self.lates.iter().map(|l| outermost(l.by?.0, &self.lates)).collect::<Option<_>>()?);
        out.n(to_check_in_any_case.len() as u64);
        to_check_in_any_case.into_iter().for_each(|w| whole(&mut out, w));
        out.n(self.names.len() as u64);
        self.names.iter().for_each(|s| put_text(&mut out, s.str()));
        out.n(self.lates.len() as u64);
        for l in &self.lates {
            let (w, nth) = l.by?;
            self.whole(&mut out, w)?;
            out.n(nth as u64);
            (0..4).for_each(|k| out.n((l.to[k] - l.from[k]) as u64))
        }
        out.n(self.closures.len() as u64);
        for c in &self.closures {
            let it = closure(*c);
            let (w, nth) = it.of?;
            self.whole(&mut out, w)?;
            out.n(nth as u64);
            let (p, by) = self.pieces.piece_and_offset(it.at)?;
            out.n(p as u64);
            out.n(by as u64)
        }
        out.n(self.ty.len() as u64);
        for l in [&self.types_after_those_in_them, &closed, &saids, &things] {
            out.0.extend_from_slice(&l.0)
        }
        out.n(parts.len() as u64);
        for (b, sum) in &parts {
            out.n(b.len() as u64);
            out.0.extend(sum.to_le_bytes())
        }
        let mut file = Vec::with_capacity(BYTES_BEFORE_THE_LIST + out.0.len() + parts.iter().map(|p| p.0.len()).sum::<usize>());
        file.extend(who.to_le_bytes());
        file.extend(sum(&out.0).to_le_bytes());
        file.extend((out.0.len() as u64).to_le_bytes());
        file.extend_from_slice(&out.0);
        parts.iter().for_each(|p| file.extend_from_slice(&p.0));
        Some(file)
    }
}
fn in_order(mut l: Vec<Whole>) -> Vec<Whole> {
    l.sort_unstable_by_key(|w| key(*w));
    l.dedup();
    l
}
fn key(w: Whole) -> (bool, u32) {
    match w { Whole::Fn(f) => (false, f), Whole::ConstOrStatic(c) => (true, c) }
}
