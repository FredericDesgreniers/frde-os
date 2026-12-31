//! What was made of functions the last time that this program was compiled, and the instructions for them, so that only those
//! are made again for which something changed.
//!
//! Every function that is kept has a key: a sum of all that whoever made it could hear. That is its own steps, and what
//! `whole::around` or `opt::Told` answered it, which is all that they were able to ask. So the key is the same exactly if it
//! would come out the same, and there is nothing that says which functions depend on what, and that could be wrong.
//!
//! Numbers of functions, data and places are other ones each time, so in a key and in what is kept they have names. A name
//! only has to be the only one like it in one program: what makes a function knows none of them, and has the same names
//! before and after. The only one that it can look behind is that of data, which is a sum of all that is in it. That a name mostly stays what it is, also when lines or functions around it change, is what makes
//! this fast, and not what makes it right.
//!
//! It distrusts the file: another compiler could have written it, or something could have damaged it. Then nothing was kept.
use crate::{asm::{CountedFrom, Need}, defs::*, emit::Code, globals::*, infer::CLOSURES, ir::{self, sum, Func, Gid, In, SaidOfNumber, Out, Outside, WithOtherNames}, mono::Inst, lower, noted, opt::{self, PutIn}, pieces::{sources, Piece}, said, ty::*, util::*};
use frde_lives::Whole;
use std::sync::{atomic::{AtomicBool, Ordering::*}, Mutex, OnceLock};

const ODD: [u64; 2] = [0x9e3779b97f4a7c15, 0xe7037ed1a0b428db];
fn mul(a: u64, b: u64) -> u64 {
    let n = a as u128 * b as u128;
    n as u64 ^ (n >> 64) as u64
}
fn name_of(l: &[u64]) -> u64 {
    l.iter().fold(ODD[0] ^ l.len() as u64, |n, x| mul(n ^ x, ODD[1]) ^ n.rotate_left(23))
}
fn text(s: &str) -> u64 {
    sum(s.as_bytes()) as u64
}

/// What everything in the program is called, and back.
struct Names {
    things: Vec<u64>,
    saids: Vec<u64>,
    /// Where something begins that has a name, in order. Places are so far after one of these.
    places: Vec<(u32, u64)>,
    adts: Vec<u64>,
    traits: Vec<u64>,
    fns: Vec<u64>,
    consts: Vec<u64>,
    closures: Vec<u64>,
    types: Memo<u32, u64>,
    thing: Map<u64, Gid>,
    said: Map<u64, SaidOfNumber>,
    place: Map<u64, u32>,
}
/// If two have the same one, the second gets another one. In one body, what comes later has the higher number, so that
/// this is the same each time.
fn differ(l: &mut [u64]) {
    let mut seen: Map<u64, u64> = Map::with_capacity_and_hasher(l.len(), Default::default());
    for n in l {
        while let Some(more) = seen.get_mut(n) {
            *more += 1;
            *n = name_of(&[*n, *more]);
        }
        seen.insert(*n, 0);
    }
}
fn all<R: Send>(n: u32, f: impl std::ops::Fn(u32) -> R + Sync) -> Vec<R> {
    each(&(0..n).collect::<Vec<_>>(), |i| f(*i))
}
impl Names {
    fn new() -> Names {
        let files: Vec<(u32, u64)> = files().iter().map(|f| (f.start, text(short(&f.path)))).collect();
        let file = |s: Span| files[..files.partition_point(|f| f.0 <= s.0)].last().map_or(0, |f| f.1);
        let mut n = Names {
            things: vec![], saids: vec![], places: vec![], adts: vec![], traits: vec![], fns: vec![], consts: vec![], closures: vec![],
            types: Memo::new(), thing: Map::default(), said: Map::default(), place: Map::default(),
        };
        let item = |k: u64, of: u64, name: crate::ast::Name| name_of(&[k, file(name.span), of, text(name.sym.str())]);
        n.adts = all(adts(), |a| item(1, 0, adt(a).name));
        n.traits = all(traits(), |t| item(2, 0, trait_(t).name));
        differ(&mut n.adts);
        differ(&mut n.traits);
        let heads: Vec<u64> = all(impls(), |i| {
            let (t, of) = impl_head(i);
            name_of(&[3, file(impl_(i).span), n.ty(*t), of.map_or(0, |(t, l)| name_of(&[n.traits[t as usize], n.tys(l)]))])
        });
        let owner = |o: Owner| match o {
            Owner::None => 0,
            Owner::Impl(i) => heads[i as usize],
            Owner::Trait(t) => n.traits[t as usize],
        };
        let mut fns = all(funcs(), |f| item(4, owner(func(f).owner), func(f).name));
        let mut consts = all(konsts(), |c| item(5, owner(konst(c).owner), konst(c).name));
        // Which number something in a body got is luck. Whose it is isn't, and that is there already, as it was declared before.
        let [early_fns, early_consts, early_adts, early_traits] = early().map(|n| n as usize);
        for l in noted::declared_in_bodies() {
            let Some((by, nth)) = l.by else { continue };
            let by = match by { Whole::Fn(f) => fns[f as usize], Whole::ConstOrStatic(c) => consts[c as usize] };
            for (k, all) in [&mut fns, &mut consts, &mut n.adts, &mut n.traits].into_iter().enumerate() {
                (l.from[k]..l.to[k]).for_each(|i| all[i as usize] = name_of(&[61, k as u64, by, nth as u64, (i - l.from[k]) as u64]));
            }
        }
        differ(&mut fns);
        differ(&mut consts);
        (n.fns, n.consts) = (fns, consts);
        let mut places = files;
        places.push((0, 0));
        places.extend((0..early_adts as u32).map(|a| (adt(a).name.span.0, n.adts[a as usize])));
        places.extend((0..early_traits as u32).map(|t| (trait_(t).name.span.0, n.traits[t as usize])));
        places.extend((0..early_impls()).map(|i| (impl_(i).span.0, heads[i as usize])));
        places.extend((0..early_fns as u32).map(|f| (func(f).name.span.0, n.fns[f as usize])));
        places.extend((0..early_consts as u32).map(|c| (konst(c).name.span.0, n.consts[c as usize])));
        places.sort_unstable();
        places.dedup_by_key(|p| p.0);
        let mut names: Vec<u64> = places.iter().map(|p| p.1).collect();
        differ(&mut names);
        places.iter_mut().zip(names).for_each(|(p, n)| p.1 = n);
        n.places = places;
        let mut closures = all(CLOSURES.len(), |c| {
            let c = CLOSURES.get(c);
            match c.of {
                Some((Whole::Fn(f), nth)) => name_of(&[6, n.fns[f as usize], nth as u64]),
                Some((Whole::ConstOrStatic(c), nth)) => name_of(&[59, n.consts[c as usize], nth as u64]),
                None => name_of(&[60, n.at(c.at)]),
            }
        });
        differ(&mut closures);
        n.closures = closures;
        // What is in data is what it's called, with what the addresses in it are of.
        let mut things = all(globals(), |g| match get(g) {
            Global::Code(i) => n.inst(i),
            Global::Foreign(s) => name_of(&[7, text(s.str())]),
            Global::Static(c) => name_of(&[8, n.consts[c as usize]]),
            Global::Data(b) => {
                let s = sum(&b.bytes);
                name_of(&[9, s as u64, (s >> 64) as u64, b.align as u64])
            }
        });
        fn linked(g: Gid, all: &mut [u64], done: &mut [bool]) -> u64 {
            if let (Global::Data(b), false) = (get(g), std::mem::replace(&mut done[g as usize], true)) {
                for l in &b.links {
                    let to = linked(l.1, all, done);
                    all[g as usize] = name_of(&[all[g as usize], l.0 as u64, to, l.2 as u64]);
                }
            }
            all[g as usize]
        }
        let mut done = vec![false; things.len()];
        (0..things.len() as Gid).for_each(|g| drop(linked(g, &mut things, &mut done)));
        differ(&mut things);
        n.things = things;
        let mut saids = all(said::said(), |o| match said::stands_for(SaidOfNumber::new(o + 1)) {
            Ok((lo, hi)) => name_of(&[10, lo as u64, hi as u64]),
            Err((t, v, i)) => name_of(&[11, n.ty(t), v as u64, i as u64]),
        });
        differ(&mut saids);
        n.saids = saids;
        n.thing = n.things.iter().zip(0..).map(|(n, g)| (*n, g)).collect();
        n.said = n.saids.iter().zip(1..).map(|(n, o)| (*n, SaidOfNumber::new(o))).collect();
        n.place = n.places.iter().map(|(at, n)| (*n, *at)).collect();
        n
    }
    fn is_none_inside(&self, p: &Piece) -> bool {
        let first_after_its_start = self.places.partition_point(|(at, _)| *at <= p.at);
        self.places.get(first_after_its_start).is_none_or(|(at, _)| *at > p.at + p.text.len() as u32)
    }
    fn at(&self, s: Span) -> u64 {
        let (near, by) = ir::LastingNames::place_near(self, s);
        name_of(&[near, by as u64])
    }
    fn tys(&self, l: Tys) -> u64 {
        name_of(&l.iter().map(|t| self.ty(*t)).collect::<Vec<_>>())
    }
    fn ty(&self, t: Ty) -> u64 {
        if let Some(n) = self.types.get(&t.id()) {
            return n;
        }
        let n = match *t {
            Kind::Int(i) => name_of(&[20, text(&format!("{i:?}"))]),
            Kind::Float(n) => name_of(&[21, n as u64]),
            Kind::Bool => 22,
            Kind::Char => 23,
            Kind::Str => 24,
            Kind::Never => 25,
            Kind::Error => 26,
            Kind::Ref(m, t) => name_of(&[27, m as u64, self.ty(t)]),
            Kind::Ptr(m, t) => name_of(&[28, m as u64, self.ty(t)]),
            Kind::Slice(t) => name_of(&[29, self.ty(t)]),
            Kind::Array(t, n) => name_of(&[30, self.ty(t), self.ty(n)]),
            Kind::Tuple(l) => name_of(&[31, self.tys(l)]),
            Kind::Adt(a, l) => name_of(&[32, self.adts[a as usize], self.tys(l)]),
            Kind::Fn(how, l, r) => name_of(&[33, how.abi as u64, how.risky as u64, self.tys(l), self.ty(r)]),
            Kind::FnDef(f, l) => match as_ctor(f) {
                Some((a, v)) => name_of(&[44, self.adts[a as usize], v as u64, self.tys(l)]),
                None => name_of(&[34, self.fns[f as usize], self.tys(l)]),
            },
            Kind::Closure(c, l) => name_of(&[35, self.closures[c as usize], self.tys(l)]),
            Kind::Dyn(l) => name_of(&l.iter().map(|b| name_of(&[36, self.traits[b.of as usize], self.tys(b.args), name_of(&b.binds.iter().flat_map(|(n, t)| [text(n.str()), self.ty(*t)]).collect::<Vec<_>>())])).collect::<Vec<_>>()),
            Kind::Param(n, s) => name_of(&[37, n as u64, text(s.str())]),
            Kind::Proj(t, s, l) => name_of(&[38, self.traits[t as usize], text(s.str()), self.tys(l)]),
            Kind::Opaque(f, n, l) => name_of(&[39, f as u64, n as u64, self.tys(l)]),
            Kind::Infer(n) => name_of(&[40, n as u64]),
            Kind::At(l) => name_of(&[41, text(&format!("{l:?}"))]),
            Kind::In(a, b) => name_of(&[42, self.ty(a), self.ty(b)]),
            Kind::Const(n) => name_of(&[43, n as u64, (n >> 64) as u64]),
        };
        self.types.put(t.id(), n)
    }
    fn inst(&self, i: Inst) -> u64 {
        match i {
            Inst::Fn(f, l) => name_of(&[50, self.fns[f as usize], self.tys(l)]),
            Inst::Closure(c, l) => name_of(&[51, self.closures[c as usize], self.tys(l)]),
            Inst::DropInPlace(t) => name_of(&[52, self.ty(t)]),
            Inst::CallBehindPointer(k, t, u) => name_of(&[53, k as u64, self.ty(t), self.ty(u)]),
            Inst::ClosureAsFn(c, l) => name_of(&[54, self.closures[c as usize], self.tys(l)]),
            Inst::Ctor(a, v, l) => name_of(&[55, self.adts[a as usize], v as u64, self.tys(l)]),
            Inst::CloneOfParts(t) => name_of(&[56, self.ty(t)]),
            Inst::Const(c, l) => name_of(&[57, self.consts[c as usize], self.tys(l)]),
            Inst::ConstWithoutAName(b, l) => name_of(&[58, self.at(b.0.span), self.tys(l)]),
        }
    }
}
impl ir::LastingNames for Names {
    fn thing(&self, g: Gid) -> Option<u64> {
        self.things.get(g as usize).copied()
    }
    fn said(&self, o: SaidOfNumber) -> Option<u64> {
        self.saids.get(o.n() as usize - 1).copied()
    }
    fn place_near(&self, s: Span) -> (u64, u32) {
        let (at, name) = self.places[self.places.partition_point(|p| p.0 <= s.0) - 1];
        (name, s.0 - at)
    }
}
impl ir::NumbersOfNow for Names {
    fn thing(&self, n: u64) -> Option<Gid> {
        self.thing.get(&n).copied()
    }
    fn said(&self, n: u64) -> Option<SaidOfNumber> {
        self.said.get(&n).copied()
    }
    fn place(&self, n: u64) -> Option<Span> {
        self.place.get(&n).map(|n| Span(*n))
    }
}

/// The file starts with who wrote it, a sum of all of its list, how long that is, and how often it was written. Then
/// comes the list, in the order of the keys, and then what is in it.
const HEAD: usize = 16 + 16 + 4 + 4;
const LINE: usize = 16 + 16 + 8 + 4 + 4;
/// One that nobody needed for so many times is forgotten.
const TIMES: u32 = 8;
#[derive(Clone, Copy)]
struct Line {
    key: u128,
    sum: u128,
    at: u64,
    len: u32,
    /// When it was last needed.
    when: u32,
}
fn number<const N: usize>(b: &[u8], at: usize) -> [u8; N] {
    b[at..at + N].try_into().unwrap()
}
#[derive(Default)]
struct Pack {
    bytes: Vec<u8>,
    lines: usize,
    times: u32,
}
impl Pack {
    /// Nothing if someone else wrote it, or if it isn't as it was written.
    fn read(bytes: Vec<u8>, who: u128) -> Option<Pack> {
        if bytes.len() < HEAD || u128::from_le_bytes(number(&bytes, 0)) != who {
            return None;
        }
        let (lines, times) = (u32::from_le_bytes(number(&bytes, 32)) as usize, u32::from_le_bytes(number(&bytes, 36)));
        let list = bytes.get(32..HEAD + lines * LINE)?;
        (u128::from_le_bytes(number(&bytes, 16)) == sum(list)).then_some(Pack { bytes, lines, times })
    }
    fn line(&self, i: usize) -> Line {
        let (b, at) = (&self.bytes, HEAD + i * LINE);
        Line {
            key: u128::from_le_bytes(number(b, at)),
            sum: u128::from_le_bytes(number(b, at + 16)),
            at: u64::from_le_bytes(number(b, at + 32)),
            len: u32::from_le_bytes(number(b, at + 40)),
            when: u32::from_le_bytes(number(b, at + 44)),
        }
    }
    fn of(&self, l: &Line) -> Option<&[u8]> {
        self.bytes.get(l.at as usize..l.at as usize + l.len as usize)
    }
    fn find(&self, key: u128) -> Option<(usize, Line)> {
        let (mut from, mut to) = (0, self.lines);
        while from < to {
            let mid = (from + to) / 2;
            let l = self.line(mid);
            match l.key.cmp(&key) {
                std::cmp::Ordering::Equal => return Some((mid, l)),
                std::cmp::Ordering::Less => from = mid + 1,
                std::cmp::Ordering::Greater => to = mid,
            }
        }
        None
    }
}
/// What is there from the last time, as it is in the files. Nobody looked at it yet.
pub struct Files {
    /// Another compiler could make something else of the same.
    pub who: u128,
    pub front: File,
    fast: File,
}
pub struct File {
    pub path: std::path::PathBuf,
    pub bytes: Vec<u8>,
}
impl Files {
    /// `what` tells this program from others, and is all that matters besides its source and the compiler.
    pub fn read(folder: std::path::PathBuf, what: &str) -> Option<Files> {
        let who = sum(&[&sum(&std::fs::read("/proc/self/exe").ok()?).to_le_bytes(), what.as_bytes()].concat());
        std::fs::create_dir_all(&folder).ok()?;
        let file = |name: String| {
            let path = folder.join(name);
            File { bytes: std::fs::read(&path).unwrap_or_default(), path }
        };
        // The first half is of one copy of the sources. What was made fast can be the same in others.
        let here = text(&format!("{what} {}", crate::std_root().display()));
        Some(Files { who, front: file(format!("{here:016x}.front")), fast: file(format!("{:016x}", text(what))) })
    }
}
impl File {
    /// Others can be at it too. Each writes its own, and the last one stays. If that doesn't work, there is nothing next time.
    pub fn write(&self, bytes: Vec<u8>) {
        let mine = self.path.with_extension(std::process::id().to_string());
        if std::fs::write(&mine, bytes).and_then(|_| std::fs::rename(&mine, &self.path)).is_err() {
            let _ = std::fs::remove_file(&mine);
        }
    }
}
fn write_span(out: &mut Out, s: &opt::Span) {
    out.byte(1 + s.slow as u8);
    [s.u.0, s.u.1].into_iter().for_each(|n| out.n(n));
    [s.s.0, s.s.1].into_iter().for_each(|n| out.i(n));
}
fn read_span(from: &mut In) -> Option<opt::Span> {
    let slow = match from.byte()? {
        1 => false,
        2 => true,
        _ => return None,
    };
    Some(opt::Span { u: (from.n()?, from.n()?), s: (from.i()?, from.i()?), slow })
}
/// All that is needed to make something again only if it has to be. Without it, everything is made.
pub struct Keeper {
    names: Names,
    file: File,
    who: u128,
    old: Pack,
    needed: Vec<AtomicBool>,
    new: Mutex<Vec<(u128, u128, Vec<u8>)>>,
    /// The sum of each function as it became, if everything in it has a name.
    sums: Vec<OnceLock<u128>>,
    pieces_with_no_name_inside: Vec<bool>,
}
pub struct Kept(Option<Keeper>);
impl Kept {
    pub fn new(files: Option<Files>) -> Kept {
        Kept(files.map(|Files { who, mut fast, .. }| {
            let old = Pack::read(std::mem::take(&mut fast.bytes), who).unwrap_or_default();
            let names = Names::new();
            Keeper {
                pieces_with_no_name_inside: sources().all.iter().map(|p| names.is_none_inside(p)).collect(),
                names,
                file: fast,
                who,
                needed: (0..old.lines).map(|_| AtomicBool::new(false)).collect(),
                old,
                new: Mutex::default(),
                sums: (0..globals()).map(|_| OnceLock::new()).collect(),
            }
        }))
    }
    /// What has this key, or else what `make` makes, and the sum of it.
    pub fn or<F: std::ops::Fn(&Keeper) -> Option<u128>>(&self, key: F, make: impl FnOnce() -> Func) -> (Func, Option<u128>) {
        let Some(k) = &self.0 else { return (make(), None) };
        let Some(key) = key(k) else { return (make(), None) };
        if let Some((f, sum)) = k.find(key) {
            return (f, Some(sum));
        }
        let f = make();
        let Some(b) = ir::write(&f, &k.names) else { return (f, None) };
        let n = sum(&b);
        k.new.lock().unwrap().push((key, n, b));
        (f, Some(n))
    }
    /// The instructions for this one, or else those that `make` makes. All that goes into them is what it's made of, except in
    /// one for interrupts, which leads to itself.
    pub fn code(&self, f: &Func, make: impl FnOnce() -> Code) -> Code {
        let Some(k) = self.0.as_ref().filter(|_| f.abi != Abi::Interrupt) else { return make() };
        let Some(mut key) = ir::write(f, &k.names) else { return make() };
        key.extend(b"code");
        let key = sum(&key);
        if let Some(c) = k.old(key, |b| k.read_code(b)) {
            return c.0;
        }
        let c = make();
        if let Some(b) = k.write_code(&c) {
            k.new.lock().unwrap().push((key, sum(&b), b));
        }
        c
    }
    pub fn what_it_does_if_told(&self, g: Gid, answers: &dyn std::ops::Fn() -> Vec<Option<opt::Span>>, make: &dyn std::ops::Fn() -> opt::WhatOneDoes) -> opt::WhatOneDoes {
        let Some((k, key)) = self.0.as_ref().and_then(|k| Some((k, k.key_of_what_it_does(g, &answers())?))) else { return make() };
        if let Some((d, _)) = k.old(key, |b| k.read_what_one_does(b)) {
            return d;
        }
        let d = make();
        if let Some(b) = k.write_what_one_does(&d) {
            k.new.lock().unwrap().push((key, sum(&b), b));
        }
        d
    }
    /// How much was made, and how much came from before.
    pub fn told(&self) -> String {
        let Some(k) = &self.0 else { return "nothing".into() };
        format!("{} kept, {} new", k.needed.iter().filter(|n| n.load(Relaxed)).count(), k.new.lock().unwrap().len())
    }
    /// This is how that one became.
    pub fn is(&self, g: Gid, sum: Option<u128>) {
        if let (Some(k), Some(sum)) = (&self.0, sum) {
            let _ = k.sums[g as usize].set(sum);
        }
    }
    /// Writes it down for the next time.
    pub fn save(&self) {
        let Some(k) = &self.0 else { return };
        let mut new = std::mem::take(&mut *k.new.lock().unwrap());
        if new.is_empty() {
            return;
        }
        new.sort_unstable_by_key(|n| n.0);
        new.dedup_by_key(|n| n.0);
        let now = k.old.times + 1;
        let mut all: Vec<(Line, &[u8])> = new.iter().map(|(key, sum, b)| (Line { key: *key, sum: *sum, at: 0, len: b.len() as u32, when: now }, &b[..])).collect();
        let mut rest = vec![];
        for i in 0..k.old.lines {
            let l = k.old.line(i);
            let Some(b) = k.old.of(&l) else { continue };
            if k.needed[i].load(Relaxed) {
                all.push((Line { when: now, ..l }, b));
            } else if now - l.when < TIMES {
                rest.push((l, b));
            }
        }
        // Those that nobody needed this time never take more room than the others.
        rest.sort_by_key(|(l, _)| std::cmp::Reverse(l.when));
        let mut room: usize = all.iter().map(|x| x.1.len()).sum();
        all.extend(rest.into_iter().take_while(|(_, b)| {
            room = room.saturating_sub(b.len());
            room > 0
        }));
        all.sort_unstable_by_key(|x| x.0.key);
        // One that was damaged is made again, and is there twice now.
        all.dedup_by_key(|x| x.0.key);
        let mut at = HEAD + all.len() * LINE;
        let mut out = Vec::with_capacity(at + all.iter().map(|x| x.1.len()).sum::<usize>());
        out.extend(k.who.to_le_bytes());
        out.extend([0; 16]);
        out.extend((all.len() as u32).to_le_bytes());
        out.extend(now.to_le_bytes());
        for (l, b) in &all {
            out.extend(l.key.to_le_bytes());
            out.extend(l.sum.to_le_bytes());
            out.extend((at as u64).to_le_bytes());
            out.extend(l.len.to_le_bytes());
            out.extend(l.when.to_le_bytes());
            at += b.len();
        }
        let list = sum(&out[32..]);
        out[16..32].copy_from_slice(&list.to_le_bytes());
        all.iter().for_each(|x| out.extend_from_slice(x.1));
        k.file.write(out);
    }
}
impl Keeper {
    /// What has this key, if `read` can make something of it, and the sum of it.
    fn old<R>(&self, key: u128, read: impl FnOnce(In) -> Option<R>) -> Option<(R, u128)> {
        let (i, l) = self.old.find(key)?;
        let r = read(In(self.old.of(&l).filter(|b| sum(b) == l.sum)?))?;
        self.needed[i].store(true, Relaxed);
        Some((r, l.sum))
    }
    fn find(&self, key: u128) -> Option<(Func, u128)> {
        self.old(key, |mut from| {
            let out = Outside::read_before_the_function(&mut from, &self.names)?;
            ir::read_after_outside(from, &out)
        })
    }
    fn write_code(&self, c: &Code) -> Option<Vec<u8>> {
        let Code { bytes, needs, sites, stack } = c;
        let mut out = Out(Vec::with_capacity(bytes.len() + needs.len() * 13 + sites.len() * 11 + 16));
        out.n(*stack as u64);
        out.n(bytes.len() as u64);
        out.0.extend_from_slice(bytes);
        out.n(needs.len() as u64);
        for (at, n) in needs {
            out.n(*at as u64);
            match n {
                Need::Near(g, off, after) => {
                    // Numbers and tables that only the instructions need are made with them, after all others got a name.
                    match (ir::LastingNames::thing(&self.names, *g), get(*g)) {
                        (Some(n), _) => {
                            out.byte(0);
                            out.whole(n);
                        }
                        (None, Global::Data(b)) => {
                            out.byte(5);
                            out.n(b.align as u64);
                            out.n(b.bytes.len() as u64);
                            out.0.extend_from_slice(&b.bytes);
                            out.n(b.links.len() as u64);
                            for (at, g, by) in &b.links {
                                out.n(*at as u64);
                                out.whole(ir::LastingNames::thing(&self.names, *g)?);
                                out.i(*by);
                            }
                        }
                        _ => return None,
                    }
                    out.i(*off as i64);
                    out.byte(after.to_byte());
                }
                Need::Site(n) => {
                    out.byte(1);
                    out.n(*n as u64);
                }
                Need::Fail(two) => out.byte(2 + *two as u8),
                Need::Line => out.byte(4),
                Need::Mark => return None,
            }
        }
        out.n(sites.len() as u64);
        for (what, s) in sites {
            out.byte(*what);
            let (near, by) = ir::LastingNames::place_near(&self.names, *s);
            out.whole(near);
            out.n(by as u64);
        }
        Some(out.0)
    }
    fn read_code(&self, mut from: In) -> Option<Code> {
        let u = |from: &mut In| u32::try_from(from.n()?).ok();
        let list = |from: &mut In| {
            let n = from.how_many_follow()?;
            let (bytes, rest) = from.0.split_at(n);
            from.0 = rest;
            Some(bytes.to_vec())
        };
        let stack = u(&mut from)?;
        let bytes = list(&mut from)?;
        let n = from.how_many_follow()?;
        let mut needs = Vec::with_capacity(n);
        for _ in 0..n {
            let at = u(&mut from)?;
            needs.push((at, match from.byte()? {
                kind @ (0 | 5) => {
                    let g = if kind == 0 {
                        ir::NumbersOfNow::thing(&self.names, from.whole()?)?
                    } else {
                        let (align, bytes, n) = (u(&mut from)?, list(&mut from)?, from.how_many_follow()?);
                        let links = (0..n).map(|_| Some((u(&mut from)?, ir::NumbersOfNow::thing(&self.names, from.whole()?)?, from.i()?))).collect::<Option<_>>()?;
                        data(Blob { bytes, links, align })
                    };
                    Need::Near(g, from.i()?.try_into().ok()?, CountedFrom::from_byte(from.byte()?))
                }
                1 => Need::Site(u(&mut from)?),
                2 => Need::Fail(false),
                3 => Need::Fail(true),
                4 => Need::Line,
                _ => return None,
            }));
        }
        let n = from.how_many_follow()?;
        let mut sites = Vec::with_capacity(n);
        for _ in 0..n {
            let what = from.byte()?;
            sites.push((what, Span(ir::NumbersOfNow::place(&self.names, from.whole()?)?.0.checked_add(u(&mut from)?)?)));
        }
        from.0.is_empty().then(|| Code { bytes, needs, sites, stack })
    }
    /// For a function as it was written, with what it hears of others.
    pub fn first(&self, f: &lower::Packed, first_that_is_the_same: &dyn std::ops::Fn(Gid) -> Gid, near: &Map<Gid, HeardOfAnother>) -> Option<u128> {
        let mut out = Out::default();
        match f.with_other_names_if_all_its_places_are_in(&self.pieces_with_no_name_inside, &self.names) {
            Some(WithOtherNames { written, from_there_to_each_place }) => {
                out.0 = written;
                from_there_to_each_place.into_iter().for_each(|by| out.n(by as u64));
                out.byte(0);
            }
            None => {
                out.0 = ir::write(&f.f(), &self.names)?;
                out.byte(1);
            }
        }
        let others: Vec<(usize, Gid)> = f.calls.iter().map(|g| first_that_is_the_same(*g)).enumerate().filter(|(i, g)| f.calls[*i] != *g).collect();
        out.n(others.len() as u64);
        for (i, g) in others {
            out.n(i as u64);
            out.whole(ir::LastingNames::thing(&self.names, g)?);
        }
        // Whoever makes it asks by the name, so the order doesn't matter.
        let mut all = near.iter().map(|(g, n)| Some((ir::LastingNames::thing(&self.names, *g)?, *g, n))).collect::<Option<Vec<_>>>()?;
        all.sort_unstable_by_key(|x| x.0);
        for (name, g, n) in all {
            let HeardOfAnother { called_only_once, means, effect_if_made, code_if_it_matters } = n;
            out.whole(name);
            let (kind, door) = match means {
                Meaning::Other => (0, None),
                Meaning::Assume => (1, None),
                Meaning::Old => (2, None),
                Meaning::OutsideOfContract(f) => (3, Some(f)),
            };
            out.byte(kind | (*called_only_once as u8) << 2 | (effect_if_made.is_some() as u8) << 3 | (code_if_it_matters.is_some() as u8) << 4);
            effect_if_made.iter().for_each(|d| out.does(d));
            if code_if_it_matters.is_some() {
                out.0.extend(self.sums[g as usize].get()?.to_le_bytes());
            }
            if let Some(f) = door {
                out.0.extend(sum(&ir::write(f, &self.names)?).to_le_bytes());
            }
        }
        out.byte(1);
        Some(sum(&out.0))
    }
    /// For one that was made already, with what is known of the numbers in the program.
    pub fn again(&self, g: Gid, told: &[Option<opt::Span>]) -> Option<u128> {
        let mut out = self.what_it_is_and_is_told(g, told)?;
        out.byte(2);
        Some(sum(&out.0))
    }
    fn key_of_what_it_does(&self, g: Gid, told: &[Option<opt::Span>]) -> Option<u128> {
        let mut out = self.what_it_is_and_is_told(g, told)?;
        let who_gives_back_what_it_does = ir::LastingNames::thing(&self.names, g)?;
        out.whole(who_gives_back_what_it_does);
        out.byte(3);
        Some(sum(&out.0))
    }
    fn what_it_is_and_is_told(&self, g: Gid, told: &[Option<opt::Span>]) -> Option<Out> {
        let mut out = Out(self.sums[g as usize].get()?.to_le_bytes().to_vec());
        for s in told {
            match s {
                None => out.byte(0),
                Some(s) => write_span(&mut out, s),
            }
        }
        Some(out)
    }
    fn write_what_one_does(&self, d: &opt::WhatOneDoes) -> Option<Vec<u8>> {
        let mut out = Out::default();
        out.n(d.puts.len() as u64);
        for (x, s, t) in &d.puts {
            match x {
                PutIn::Of(o) => {
                    out.byte(0);
                    out.whole(ir::LastingNames::said(&self.names, *o)?);
                }
                PutIn::Param(g, n) => {
                    out.byte(1);
                    out.whole(ir::LastingNames::thing(&self.names, *g)?);
                    out.n(*n as u64);
                }
                PutIn::Ret(g, second) => {
                    out.byte(2 + *second as u8);
                    out.whole(ir::LastingNames::thing(&self.names, *g)?);
                }
            }
            write_span(&mut out, s);
            out.t(*t);
        }
        for g in &d.calls {
            out.whole(ir::LastingNames::thing(&self.names, *g)?);
        }
        Some(out.0)
    }
    fn read_what_one_does(&self, mut from: In) -> Option<opt::WhatOneDoes> {
        let thing = |from: &mut In| ir::NumbersOfNow::thing(&self.names, from.whole()?);
        let n = from.how_many_follow()?;
        let mut puts = Vec::with_capacity(n);
        for _ in 0..n {
            let x = match from.byte()? {
                0 => PutIn::Of(ir::NumbersOfNow::said(&self.names, from.whole()?)?),
                1 => PutIn::Param(thing(&mut from)?, from.n()?.try_into().ok()?),
                second @ (2 | 3) => PutIn::Ret(thing(&mut from)?, second == 3),
                _ => return None,
            };
            puts.push((x, read_span(&mut from)?, from.t()?));
        }
        let mut calls = Vec::with_capacity(from.0.len() / 8);
        while !from.0.is_empty() {
            calls.push(thing(&mut from)?);
        }
        Some(opt::WhatOneDoes { puts, calls })
    }
}
