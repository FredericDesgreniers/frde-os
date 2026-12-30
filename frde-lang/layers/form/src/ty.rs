use frde_base::*;
pub use frde_ir::Abi;
use std::{
    cell::RefCell,
    fmt,
    hash::{Hash, Hasher},
    ops::Deref,
    sync::RwLock,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Int {
    I8, I16, I32, I64, I128, Isize, U8, U16, U32, U64, U128, Usize,
}
impl Int {
    pub fn range_within_i128(self) -> (i128, i128) {
        let bits = self.size() * 8 - self.signed() as u32;
        let high = if bits >= 127 { i128::MAX } else { (1 << bits) - 1 };
        (if self.signed() { -high - 1 } else { 0 }, high)
    }
    pub fn size(self) -> u32 {
        use Int::*;
        match self {
            I8 | U8 => 1,
            I16 | U16 => 2,
            I32 | U32 => 4,
            I64 | U64 | Isize | Usize => 8,
            I128 | U128 => 16,
        }
    }
    pub fn signed(self) -> bool {
        self <= Int::Isize
    }
    pub fn name(self) -> &'static str {
        ["i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize"][self as usize]
    }
    pub const ALL: [Int; 12] = [Int::I8, Int::I16, Int::I32, Int::I64, Int::I128, Int::Isize, Int::U8, Int::U16, Int::U32, Int::U64, Int::U128, Int::Usize];
    pub fn of(s: Sym) -> Option<Int> {
        Int::ALL.into_iter().find(|i| i.name() == s.str())
    }
    pub fn wrap(self, v: i128) -> i128 {
        let bits = self.size() * 8;
        if bits == 128 {
            return v;
        }
        let cut = v & ((1 << bits) - 1);
        if self.signed() && cut >> (bits - 1) & 1 == 1 { cut - (1 << bits) } else { cut }
    }
}

pub type Tys = &'static [Ty];
type AdtId = u32;
type TraitId = u32;
type FnId = u32;
type ClosureId = u32;
type SelfAndArgs = Tys;
type ArgsWithoutSelf = Tys;
type ArgsOfOuterFn = Tys;
type LifeTy = Ty;
type BitCount = u8;
type NumberInThisRun = u32;

#[derive(Clone, Copy)]
pub enum Named {
    Adt(AdtId),
    Trait(TraitId),
    Fn(FnId),
}
pub static NAMES: std::sync::OnceLock<fn(Named) -> String> = std::sync::OnceLock::new();
fn name(n: Named) -> String {
    NAMES.get().map_or("?".into(), |f| f(n))
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Int(Int),
    Float(BitCount),
    Bool,
    Char,
    Str,
    Never,
    Ref(bool, Ty),
    Ptr(bool, Ty),
    Slice(Ty),
    Array(Ty, Ty),
    Tuple(Tys),
    Adt(AdtId, Tys),
    Fn(How, Tys, Ty),
    FnDef(FnId, Tys),
    Closure(ClosureId, ArgsOfOuterFn),
    Dyn(&'static [DynBound]),
    Param(u32, Sym),
    Proj(TraitId, Sym, SelfAndArgs),
    Opaque(FnId, u32, Tys),
    Infer(u32),
    At(Life),
    In(LifeTy, Ty),
    Const(i128),
    Error,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Life {
    Static,
    OfFor { fors_between: u16, nth: u16 },
    OfForNotKnownYet(u32),
    Given(u32),
    Arbitrary(u32),
    ToFind(u32),
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct How {
    pub abi: Abi,
    pub risky: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct DynBound {
    pub of: TraitId,
    pub args: ArgsWithoutSelf,
    pub binds: &'static [(Sym, Ty)],
}

pub struct TyS {
    pub kind: Kind,
    pub flags: u8,
    pub id: u32,
    types_in_it: u32,
    depth: u32,
}
#[derive(Clone, Copy)]
pub struct Ty(&'static TyS);

pub const INFER: u8 = 1;
pub const PARAM: u8 = 2;
pub const PROJ: u8 = 4;
pub const OPAQUE: u8 = 8;
pub const ERROR: u8 = 16;
pub const LIFE: u8 = 32;
pub const FOR: u8 = 64;
pub const FIRST_LIFE_PARAM: u32 = 1 << 16;

impl PartialEq for Ty {
    #[inline]
    fn eq(&self, o: &Ty) -> bool {
        std::ptr::eq(self.0, o.0)
    }
}
impl Eq for Ty {}
impl Hash for Ty {
    #[inline]
    fn hash<H: Hasher>(&self, h: &mut H) {
        h.write_u32(self.0.id)
    }
}
impl Deref for Ty {
    type Target = Kind;
    #[inline]
    fn deref(&self) -> &Kind {
        &self.0.kind
    }
}

const SHARDS: usize = 64;
struct ByKind(Ty);
impl std::borrow::Borrow<Kind> for ByKind {
    fn borrow(&self) -> &Kind {
        &self.0
    }
}
impl PartialEq for ByKind {
    fn eq(&self, o: &ByKind) -> bool {
        *self.0 == *o.0
    }
}
impl Eq for ByKind {}
impl Hash for ByKind {
    fn hash<H: Hasher>(&self, h: &mut H) {
        (*self.0).hash(h)
    }
}
static ALL: [RwLock<Set<ByKind>>; SHARDS] = [const { RwLock::new(Set::with_hasher(std::hash::BuildHasherDefault::new())) }; SHARDS];
static LISTS: [RwLock<Set<Tys>>; SHARDS] = [const { RwLock::new(Set::with_hasher(std::hash::BuildHasherDefault::new())) }; SHARDS];
static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
const LATEST_OF_EACH_THREAD: usize = 1 << 12;
thread_local! {
    static NEAR_TYPES: RefCell<Vec<Option<Ty>>> = RefCell::new(vec![None; LATEST_OF_EACH_THREAD]);
    static NEAR_LISTS: RefCell<Vec<Tys>> = RefCell::new(vec![&[]; LATEST_OF_EACH_THREAD]);
}
fn shard_and_place_among_latest(hash: u64) -> (usize, usize) {
    ((hash >> 17) as usize % SHARDS, (hash >> 23) as usize % LATEST_OF_EACH_THREAD)
}

// WHY: something generic can lead to itself with a bigger type each time. Nobody wants a type as big as these on purpose.
const HUGE_FROM_TYPES_IN_IT: u32 = 1 << 20;
const HUGE_FROM_DEPTH: u32 = 100;
type ReportHugeType = fn(Ty);
pub static ENDLESS: std::sync::OnceLock<ReportHugeType> = std::sync::OnceLock::new();

pub fn mk(kind: Kind) -> Ty {
    NEAR_TYPES.with(|near| {
        let (shard, at) = shard_and_place_among_latest(hash_of(&kind));
        if let Some(t) = near.borrow()[at].filter(|t| **t == kind) {
            return t;
        }
        let found = ALL[shard].read().unwrap().get(&kind).map(|t| t.0);
        let t = found.unwrap_or_else(|| {
            let mut w = ALL[shard].write().unwrap();
            if let Some(t) = w.get(&kind) {
                return t.0;
            }
            let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let (mut types_in_it, mut depth) = (1u32, 1);
            each_part(&kind, &mut |t| (types_in_it, depth) = (types_in_it.saturating_add(t.0.types_in_it), depth.max(t.0.depth + 1)));
            let t = Ty(keep(TyS { flags: flags(&kind), kind, id, types_in_it, depth }));
            w.insert(ByKind(t));
            t
        });
        near.borrow_mut()[at] = Some(t);
        if t.is_huge() {
            ENDLESS.get().inspect(|f| f(t));
        }
        t
    })
}
pub fn list(v: &[Ty]) -> Tys {
    if v.is_empty() {
        return &[];
    }
    NEAR_LISTS.with(|near| {
        let (shard, at) = shard_and_place_among_latest(hash_of(v));
        let l = near.borrow()[at];
        if l == v {
            return l;
        }
        let found = LISTS[shard].read().unwrap().get(v).copied();
        let l = found.unwrap_or_else(|| {
            let mut w = LISTS[shard].write().unwrap();
            if let Some(l) = w.get(v) {
                return *l;
            }
            let l = keep_all(v.to_vec());
            w.insert(l);
            l
        });
        near.borrow_mut()[at] = l;
        l
    })
}
fn flags(k: &Kind) -> u8 {
    let all = |l: &[Ty]| l.iter().fold(0, |f, t| f | t.flags());
    match k {
        Kind::Ref(_, t) | Kind::Ptr(_, t) | Kind::Slice(t) => t.flags(),
        Kind::Array(t, n) => t.flags() | n.flags(),
        Kind::Tuple(l) | Kind::Adt(_, l) | Kind::FnDef(_, l) | Kind::Closure(_, l) => all(l),
        Kind::Fn(_, l, r) => all(l) | r.flags(),
        Kind::Dyn(b) => b.iter().fold(0, |f, b| f | all(b.args) | b.binds.iter().fold(0, |f, b| f | b.1.flags())),
        Kind::Param(i, _) => if *i >= FIRST_LIFE_PARAM && *i != u32::MAX { PARAM | LIFE } else { PARAM },
        Kind::At(Life::OfFor { .. }) => LIFE | FOR,
        Kind::At(_) => LIFE,
        Kind::In(l, t) => LIFE | l.flags() | t.flags(),
        Kind::Proj(_, _, l) => PROJ | all(l),
        Kind::Opaque(_, _, l) => OPAQUE | all(l),
        Kind::Infer(_) => INFER,
        Kind::Error => ERROR,
        _ => 0,
    }
}

fn each_part(k: &Kind, f: &mut dyn FnMut(Ty)) {
    match *k {
        Kind::Ref(_, a) | Kind::Ptr(_, a) | Kind::Slice(a) => f(a),
        Kind::Array(a, b) | Kind::In(a, b) => {
            f(a);
            f(b);
        }
        Kind::Tuple(l) | Kind::Adt(_, l) | Kind::FnDef(_, l) | Kind::Closure(_, l) | Kind::Proj(_, _, l) | Kind::Opaque(_, _, l) => l.iter().for_each(|t| f(*t)),
        Kind::Fn(_, l, r) => {
            l.iter().for_each(|t| f(*t));
            f(r);
        }
        Kind::Dyn(b) => b.iter().for_each(|b| {
            b.args.iter().for_each(|t| f(*t));
            b.binds.iter().for_each(|b| f(b.1));
        }),
        _ => {}
    }
}

impl Ty {
    #[inline]
    pub fn flags(self) -> u8 {
        self.0.flags
    }
    #[inline]
    pub fn has(self, f: u8) -> bool {
        self.0.flags & f != 0
    }
    pub fn id(self) -> NumberInThisRun {
        self.0.id
    }
    pub fn is_huge(self) -> bool {
        self.0.types_in_it > HUGE_FROM_TYPES_IN_IT || self.0.depth > HUGE_FROM_DEPTH
    }
    pub fn unit() -> Ty {
        mk(Kind::Tuple(&[]))
    }
    pub fn never() -> Ty {
        mk(Kind::Never)
    }
    pub fn error() -> Ty {
        mk(Kind::Error)
    }
    pub fn bool() -> Ty {
        mk(Kind::Bool)
    }
    pub fn usize() -> Ty {
        mk(Kind::Int(Int::Usize))
    }
    pub fn int(i: Int) -> Ty {
        mk(Kind::Int(i))
    }
    pub fn str() -> Ty {
        mk(Kind::Str)
    }
    pub fn konst(v: i128) -> Ty {
        mk(Kind::Const(v))
    }
    pub fn tuple(v: &[Ty]) -> Ty {
        mk(Kind::Tuple(list(v)))
    }
    pub fn refer(self, m: bool) -> Ty {
        mk(Kind::Ref(m, self))
    }
    pub fn ptr(self, m: bool) -> Ty {
        mk(Kind::Ptr(m, self))
    }
    pub fn slice(self) -> Ty {
        mk(Kind::Slice(self))
    }
    pub fn array(self, n: u64) -> Ty {
        mk(Kind::Array(self, Ty::konst(n as i128)))
    }
    pub fn is_unit(self) -> bool {
        matches!(*self, Kind::Tuple([]))
    }
    pub fn is_never(self) -> bool {
        matches!(*self, Kind::Never)
    }
    pub fn fold(self, f: &mut dyn FnMut(Ty) -> Option<Ty>) -> Ty {
        if let Some(t) = f(self) {
            return t;
        }
        match *self {
            Kind::Ref(m, t) => mk(Kind::Ref(m, t.fold(f))),
            Kind::Ptr(m, t) => mk(Kind::Ptr(m, t.fold(f))),
            Kind::Slice(t) => mk(Kind::Slice(t.fold(f))),
            Kind::Array(t, n) => mk(Kind::Array(t.fold(f), n.fold(f))),
            Kind::Tuple(l) => mk(Kind::Tuple(fold_all(l, f))),
            Kind::Adt(d, l) => mk(Kind::Adt(d, fold_all(l, f))),
            Kind::FnDef(d, l) => mk(Kind::FnDef(d, fold_all(l, f))),
            Kind::Closure(d, l) => mk(Kind::Closure(d, fold_all(l, f))),
            Kind::Proj(d, n, l) => mk(Kind::Proj(d, n, fold_all(l, f))),
            Kind::Opaque(d, n, l) => mk(Kind::Opaque(d, n, fold_all(l, f))),
            Kind::Fn(a, l, r) => mk(Kind::Fn(a, fold_all(l, f), r.fold(f))),
            Kind::In(l, t) => {
                let l = l.fold(f);
                mk(Kind::In(l, t.fold(f)))
            }
            Kind::Dyn(b) => {
                let new: Vec<DynBound> = b
                    .iter()
                    .map(|b| DynBound { of: b.of, args: fold_all(b.args, f), binds: keep_all(b.binds.iter().map(|(n, t)| (*n, t.fold(f))).collect()) })
                    .collect();
                if new == b { self } else { mk(Kind::Dyn(keep_all(new))) }
            }
            _ => self,
        }
    }
    pub fn subst(self, args: &[Ty]) -> Ty {
        if !self.has(PARAM) {
            return self;
        }
        self.fold(&mut |t| match *t {
            Kind::Param(i, _) => Some(args.get(i as usize).copied().unwrap_or(t)),
            _ => (!t.has(PARAM)).then_some(t),
        })
    }
    pub fn put(self, types_then_lives: &[Ty], types: usize) -> Ty {
        if !self.has(PARAM) {
            return self;
        }
        self.fold(&mut |t| match *t {
            Kind::Param(u32::MAX, _) => None,
            Kind::Param(i, _) if i >= FIRST_LIFE_PARAM => Some(types_then_lives.get(types + (i - FIRST_LIFE_PARAM) as usize).copied().unwrap_or(t)),
            Kind::Param(i, _) => Some(types_then_lives.get(i as usize).copied().unwrap_or(t)),
            _ => (!t.has(PARAM)).then_some(t),
        })
    }
    pub fn without_lives(self) -> Ty {
        if !self.has(LIFE) {
            return self;
        }
        match *self {
            Kind::In(_, t) => t.without_lives(),
            Kind::Dyn(b) => mk(Kind::Dyn(keep_all(b.iter().map(|b| DynBound { of: b.of, args: all_without_lives(b.args), binds: keep_all(b.binds.iter().map(|(n, t)| (*n, t.without_lives())).collect()) }).collect()))),
            Kind::Tuple(l) => mk(Kind::Tuple(all_without_lives(l))),
            Kind::Adt(d, l) => mk(Kind::Adt(d, all_without_lives(l))),
            Kind::FnDef(d, l) => mk(Kind::FnDef(d, all_without_lives(l))),
            Kind::Closure(d, l) => mk(Kind::Closure(d, all_without_lives(l))),
            Kind::Proj(d, n, l) => mk(Kind::Proj(d, n, all_without_lives(l))),
            Kind::Opaque(d, n, l) => mk(Kind::Opaque(d, n, all_without_lives(l))),
            Kind::Ref(m, t) => mk(Kind::Ref(m, t.without_lives())),
            Kind::Ptr(m, t) => mk(Kind::Ptr(m, t.without_lives())),
            Kind::Slice(t) => mk(Kind::Slice(t.without_lives())),
            Kind::Array(t, n) => mk(Kind::Array(t.without_lives(), n)),
            Kind::Fn(a, l, r) => mk(Kind::Fn(a, all_without_lives(l), r.without_lives())),
            _ => self,
        }
    }
    pub fn is_life(self) -> bool {
        matches!(*self, Kind::At(_)) || matches!(*self, Kind::Param(i, _) if i >= FIRST_LIFE_PARAM && i != u32::MAX)
    }
    pub fn parts(self) -> Vec<Ty> {
        let mut out = vec![];
        each_part(&self, &mut |t| out.push(t));
        out
    }
    pub fn determines(self, is: &dyn Fn(Ty) -> bool) -> bool {
        let same_for_other_parts = matches!(*self, Kind::Proj(..));
        is(self) || !same_for_other_parts && self.parts().iter().any(|t| t.determines(is))
    }
    pub fn each_life_not_determined_by(self, by: &[Ty], f: &mut dyn FnMut(Ty)) {
        if by.iter().any(|t| t.determines(&|t| t == self)) {
            return;
        }
        if self.is_life() {
            return f(self);
        }
        self.parts().iter().for_each(|t| t.each_life_not_determined_by(by, f));
    }
    pub fn with_parts(self, new: &[Ty]) -> Ty {
        let mut new = new.iter().copied();
        let mut depth = 0;
        self.fold(&mut |t| {
            depth += 1;
            if depth == 1 { None } else { Some(new.next().unwrap_or(t)) }
        })
    }
    pub fn with_lives_of_its_for(self, with: &mut dyn FnMut(u16) -> Ty) -> Ty {
        self.fold_with_fors_around(0, &mut |t, depth| match *t {
            Kind::At(Life::OfFor { fors_between, nth }) if fors_between == depth => Some(with(nth)),
            _ => (!t.has(FOR)).then_some(t),
        })
    }
    pub fn has_life_of_outer_for(self) -> bool {
        let mut found = false;
        self.fold_with_fors_around(0, &mut |t, depth| {
            found |= matches!(*t, Kind::At(Life::OfFor { fors_between: d, nth: _ }) if d >= depth);
            (!t.has(FOR)).then_some(t)
        });
        found
    }
    pub fn fold_with_fors_around(self, fors_around: u16, f: &mut dyn FnMut(Ty, u16) -> Option<Ty>) -> Ty {
        if let Some(t) = f(self, fors_around) {
            return t;
        }
        let can_have_own_lives = matches!(*self, Kind::Fn(..) | Kind::Dyn(_));
        let new: Vec<Ty> = self.parts().into_iter().map(|t| t.fold_with_fors_around(fors_around + can_have_own_lives as u16, f)).collect();
        self.with_parts(&new)
    }
    pub fn walk(self, f: &mut dyn FnMut(Ty)) {
        self.fold(&mut |t| {
            f(t);
            None
        });
    }
}
pub fn fold_all(l: Tys, f: &mut dyn FnMut(Ty) -> Option<Ty>) -> Tys {
    let new: Vec<Ty> = l.iter().map(|t| t.fold(f)).collect();
    if new == l { l } else { list(&new) }
}
pub fn put_in(l: Tys, args: &[Ty], n: usize) -> Tys {
    list(&l.iter().map(|t| t.put(args, n)).collect::<Vec<_>>())
}
pub fn all_without_lives(l: Tys) -> Tys {
    if l.iter().all(|t| !t.has(LIFE)) {
        return l;
    }
    list(&l.iter().filter(|t| !t.is_life()).map(|t| t.without_lives()).collect::<Vec<_>>())
}
pub fn subst_all(l: Tys, args: &[Ty]) -> Tys {
    if l.iter().all(|t| !t.has(PARAM)) {
        return l;
    }
    let new: Vec<Ty> = l.iter().map(|t| t.subst(args)).collect();
    list(&new)
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let all = |f: &mut fmt::Formatter, l: &[Ty]| -> fmt::Result {
            for (i, t) in l.iter().enumerate() {
                write!(f, "{}{t}", if i > 0 { ", " } else { "" })?;
            }
            Ok(())
        };
        let args = |f: &mut fmt::Formatter, l: &[Ty]| -> fmt::Result {
            if l.is_empty() {
                return Ok(());
            }
            f.write_str("<")?;
            all(f, l)?;
            f.write_str(">")
        };
        match **self {
            Kind::Int(i) => f.write_str(i.name()),
            Kind::Float(b) => write!(f, "f{b}"),
            Kind::Bool => f.write_str("bool"),
            Kind::Char => f.write_str("char"),
            Kind::Str => f.write_str("str"),
            Kind::Never => f.write_str("!"),
            Kind::Ref(m, t) => write!(f, "&{}{t}", if m { "mut " } else { "" }),
            Kind::Ptr(m, t) => write!(f, "*{} {t}", if m { "mut" } else { "const" }),
            Kind::Slice(t) => write!(f, "[{t}]"),
            Kind::Array(t, n) => write!(f, "[{t}; {n}]"),
            Kind::Tuple(l) => {
                f.write_str("(")?;
                all(f, l)?;
                f.write_str(if l.len() == 1 { ",)" } else { ")" })
            }
            Kind::Adt(i, l) => {
                f.write_str(&name(Named::Adt(i)))?;
                args(f, l)
            }
            Kind::Fn(_, l, r) => {
                f.write_str("fn(")?;
                all(f, l)?;
                write!(f, ") -> {r}")
            }
            Kind::FnDef(i, l) => {
                match as_ctor(i) {
                    Some((a, v)) => write!(f, "fn {}#{v}", name(Named::Adt(a)))?,
                    None => write!(f, "fn {}", name(Named::Fn(i)))?,
                }
                args(f, l)
            }
            Kind::Closure(i, l) => {
                write!(f, "closure#{i}")?;
                args(f, l)
            }
            Kind::Dyn(b) => {
                f.write_str("dyn ")?;
                for (i, b) in b.iter().enumerate() {
                    write!(f, "{}{}", if i > 0 { " + " } else { "" }, name(Named::Trait(b.of)))?;
                    args(f, b.args)?;
                }
                Ok(())
            }
            Kind::Param(_, n) => write!(f, "{n}"),
            Kind::Proj(t, n, l) => {
                write!(f, "<{} as {}", l[0], name(Named::Trait(t)))?;
                args(f, &l[1..])?;
                write!(f, ">::{n}")
            }
            Kind::Opaque(i, _, l) => {
                write!(f, "impl(of {})", name(Named::Fn(i)))?;
                args(f, l)
            }
            Kind::Infer(_) => f.write_str("_"),
            Kind::At(Life::Static) => f.write_str("'static"),
            Kind::At(Life::OfFor { fors_between: d, nth: n }) => write!(f, "'any{d}.{n}"),
            Kind::At(Life::OfForNotKnownYet(_)) => f.write_str("'_"),
            Kind::At(Life::Given(n)) => write!(f, "'given{n}"),
            Kind::At(Life::Arbitrary(n)) => write!(f, "'all{n}"),
            Kind::At(Life::ToFind(n)) => write!(f, "'{n}"),
            Kind::In(l, t) => write!(f, "{l} {t}"),
            Kind::Const(v) => write!(f, "{v}"),
            Kind::Error => f.write_str("?"),
        }
    }
}
impl fmt::Debug for Ty {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{self}")
    }
}
impl fmt::Debug for Kind {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", mk(*self))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Pred {
    Trait(TraitId, SelfAndArgs),
    Proj(TraitId, Sym, SelfAndArgs, Ty),
}
impl Pred {
    pub fn subst(self, args: &[Ty]) -> Pred {
        match self {
            Pred::Trait(t, l) => Pred::Trait(t, subst_all(l, args)),
            Pred::Proj(t, n, l, ty) => Pred::Proj(t, n, subst_all(l, args), ty.subst(args)),
        }
    }
    pub fn fold(self, f: &mut dyn FnMut(Ty) -> Option<Ty>) -> Pred {
        match self {
            Pred::Trait(t, l) => Pred::Trait(t, fold_all(l, f)),
            Pred::Proj(t, n, l, ty) => {
                let l = fold_all(l, f);
                Pred::Proj(t, n, l, ty.fold(f))
            }
        }
    }
    pub fn each(self, f: &mut dyn FnMut(Ty)) {
        self.fold(&mut |t| {
            f(t);
            None
        });
    }
    pub fn parts(self) -> Vec<Ty> {
        match self {
            Pred::Trait(_, l) => l.to_vec(),
            Pred::Proj(_, _, l, ty) => l.iter().copied().chain([ty]).collect(),
        }
    }
    pub fn with_parts(self, new: &[Ty]) -> Pred {
        match self {
            Pred::Trait(t, _) => Pred::Trait(t, list(new)),
            Pred::Proj(t, n, l, _) => Pred::Proj(t, n, list(&new[..l.len()]), new[l.len()]),
        }
    }
    pub fn has(self, f: u8) -> bool {
        self.parts().iter().any(|t| t.has(f))
    }
    pub fn is_for_any_lives(self) -> bool {
        self.parts().iter().any(|t| t.has_life_of_outer_for())
    }
}

const CTOR: u32 = 1 << 31;
pub fn ctor(adt: AdtId, variant: u32) -> FnId {
    CTOR | adt << 11 | variant
}
pub fn as_ctor(f: FnId) -> Option<(AdtId, u32)> {
    (f & CTOR != 0).then_some(((f & !CTOR) >> 11, f & 2047))
}
