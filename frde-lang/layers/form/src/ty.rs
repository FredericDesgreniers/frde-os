//! Types. Each exists once, so two are the same if they are in the same place.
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
    /// The lowest and the highest, as far as that fits in here.
    pub fn range(self) -> (i128, i128) {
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
    /// Cut a number to what fits, as arithmetic that wraps does.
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

/// Something that is declared, by its number.
#[derive(Clone, Copy)]
pub enum Named {
    Adt(u32),
    Trait(u32),
    Fn(u32),
}
/// What people call it. Whoever hands out the numbers knows.
pub static NAMES: std::sync::OnceLock<fn(Named) -> String> = std::sync::OnceLock::new();
fn name(n: Named) -> String {
    NAMES.get().map_or("?".into(), |f| f(n))
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Int(Int),
    /// 32 or 64 bits.
    Float(u8),
    Bool,
    Char,
    Str,
    Never,
    Ref(bool, Ty),
    Ptr(bool, Ty),
    Slice(Ty),
    Array(Ty, Ty),
    Tuple(Tys),
    Adt(u32, Tys),
    Fn(How, Tys, Ty),
    /// A function by its name. It has a type of its own.
    FnDef(u32, Tys),
    /// Which one, and what the function around it is generic over.
    Closure(u32, Tys),
    Dyn(&'static [DynBound]),
    Param(u32, Sym),
    /// A type of a trait: the trait, its name, and `Self` with the arguments of the trait.
    Proj(u32, Sym, Tys),
    /// What a function returns if it only says which traits that has.
    Opaque(u32, u32, Tys),
    Infer(u32),
    /// How long something may be used. Only types that are read for the check of lifetimes have these.
    At(Life),
    /// A reference or a `dyn` with its lifetime.
    In(Ty, Ty),
    /// The value of a constant, where that is an argument.
    Const(i128),
    Error,
}
/// How long something may be used. Lifetimes in a declaration are parameters from `LIVES` on until it's used.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Life {
    /// `'static`
    Forever,
    /// Any at all, for each use: it belongs to the `for<..>` that is so many further out than the nearest, and is this one of
    /// those that that has. What can be called, a `dyn` and a `Pred` are such a `for<..>`, also if it has none.
    Any(u16, u16),
    /// The same, while the type it's in is still being read, and nobody knows yet which `for<..>` it belongs to.
    Unplaced(u32),
    /// Whoever uses what is looked at gives it. Nothing is known of it but what is said.
    Given(u32),
    /// It stands for all that there are, to see whether something holds for any.
    All(u32),
    /// Still to be found out.
    Open(u32),
}
/// How the function that a pointer leads to is called.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct How {
    pub abi: Abi,
    /// Only in `unsafe`.
    pub risky: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct DynBound {
    pub of: u32,
    /// Without `Self`.
    pub args: Tys,
    pub binds: &'static [(Sym, Ty)],
}

pub struct TyS {
    pub kind: Kind,
    pub flags: u8,
    pub id: u32,
    /// How many types it's made of, and how many are in each other.
    size: u32,
    deep: u32,
}
#[derive(Clone, Copy)]
pub struct Ty(&'static TyS);

pub const INFER: u8 = 1;
pub const PARAM: u8 = 2;
pub const PROJ: u8 = 4;
pub const OPAQUE: u8 = 8;
pub const ERROR: u8 = 16;
pub const LIFE: u8 = 32;
/// It has a `Life::Any` in it.
pub const FOR: u8 = 64;
/// A parameter that is a lifetime has its number after this.
pub const LIVES: u32 = 1 << 16;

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
/// A type that is found by its kind, which is only in the type itself.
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
/// So many types each thread finds without asking the others: the last one for each place, which its hash says.
const NEAR: usize = 1 << 12;
thread_local! {
    static NEAR_TYPES: RefCell<Vec<Option<Ty>>> = RefCell::new(vec![None; NEAR]);
    static NEAR_LISTS: RefCell<Vec<Tys>> = RefCell::new(vec![&[]; NEAR]);
}
/// Which of the shards something is in, and its place in what a thread has.
fn places(hash: u64) -> (usize, usize) {
    ((hash >> 17) as usize % SHARDS, (hash >> 23) as usize % NEAR)
}

/// No type that someone wants is as big as this. Something generic can lead to itself with a bigger one each time, and that has no end.
const MOST: (u32, u32) = (1 << 20, 100);
/// Told of a type that is too big, if it has a name. Whoever hands out the names says what is wrong then.
pub static ENDLESS: std::sync::OnceLock<fn(Ty)> = std::sync::OnceLock::new();

pub fn mk(kind: Kind) -> Ty {
    NEAR_TYPES.with(|near| {
        let (shard, at) = places(hash_of(&kind));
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
            let (mut size, mut deep) = (1u32, 1);
            parts(&kind, &mut |t| (size, deep) = (size.saturating_add(t.0.size), deep.max(t.0.deep + 1)));
            let t = Ty(keep(TyS { flags: flags(&kind), kind, id, size, deep }));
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
        let (shard, at) = places(hash_of(v));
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
        Kind::Param(i, _) => if *i >= LIVES && *i != u32::MAX { PARAM | LIFE } else { PARAM },
        Kind::At(Life::Any(..)) => LIFE | FOR,
        Kind::At(_) => LIFE,
        Kind::In(l, t) => LIFE | l.flags() | t.flags(),
        Kind::Proj(_, _, l) => PROJ | all(l),
        Kind::Opaque(_, _, l) => OPAQUE | all(l),
        Kind::Infer(_) => INFER,
        Kind::Error => ERROR,
        _ => 0,
    }
}

fn parts(k: &Kind, f: &mut dyn FnMut(Ty)) {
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
    /// Its number, which nothing else has while this runs.
    pub fn id(self) -> u32 {
        self.0.id
    }
    pub fn is_huge(self) -> bool {
        self.0.size > MOST.0 || self.0.deep > MOST.1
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
    /// The type with every part changed by `f`, from the outside in, where `f` returns something.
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
    /// As `subst`, for arguments with lifetimes behind the first `n`, which are types.
    pub fn put(self, args: &[Ty], n: usize) -> Ty {
        if !self.has(PARAM) {
            return self;
        }
        self.fold(&mut |t| match *t {
            Kind::Param(u32::MAX, _) => None,
            Kind::Param(i, _) if i >= LIVES => Some(args.get(n + (i - LIVES) as usize).copied().unwrap_or(t)),
            Kind::Param(i, _) => Some(args.get(i as usize).copied().unwrap_or(t)),
            _ => (!t.has(PARAM)).then_some(t),
        })
    }
    /// Without lifetimes.
    pub fn erase(self) -> Ty {
        if !self.has(LIFE) {
            return self;
        }
        match *self {
            Kind::In(_, t) => t.erase(),
            Kind::Dyn(b) => mk(Kind::Dyn(keep_all(b.iter().map(|b| DynBound { of: b.of, args: erase_all(b.args), binds: keep_all(b.binds.iter().map(|(n, t)| (*n, t.erase())).collect()) }).collect()))),
            Kind::Tuple(l) => mk(Kind::Tuple(erase_all(l))),
            Kind::Adt(d, l) => mk(Kind::Adt(d, erase_all(l))),
            Kind::FnDef(d, l) => mk(Kind::FnDef(d, erase_all(l))),
            Kind::Closure(d, l) => mk(Kind::Closure(d, erase_all(l))),
            Kind::Proj(d, n, l) => mk(Kind::Proj(d, n, erase_all(l))),
            Kind::Opaque(d, n, l) => mk(Kind::Opaque(d, n, erase_all(l))),
            Kind::Ref(m, t) => mk(Kind::Ref(m, t.erase())),
            Kind::Ptr(m, t) => mk(Kind::Ptr(m, t.erase())),
            Kind::Slice(t) => mk(Kind::Slice(t.erase())),
            Kind::Array(t, n) => mk(Kind::Array(t.erase(), n)),
            Kind::Fn(a, l, r) => mk(Kind::Fn(a, erase_all(l), r.erase())),
            _ => self,
        }
    }
    pub fn is_life(self) -> bool {
        matches!(*self, Kind::At(_)) || matches!(*self, Kind::Param(i, _) if i >= LIVES && i != u32::MAX)
    }
    /// Everything directly in a type.
    pub fn parts(self) -> Vec<Ty> {
        let mut out = vec![];
        parts(&self, &mut |t| out.push(t));
        out
    }
    /// Whether a lifetime is known once this type is. That in a type of a trait can be another one for the same.
    pub fn tells(self, is: &dyn Fn(Ty) -> bool) -> bool {
        is(self) || !matches!(*self, Kind::Proj(..)) && self.parts().iter().any(|t| t.tells(is))
    }
    /// The lifetimes in this type that aren't known once those types are. What is in there as a whole is known.
    pub fn untold(self, by: &[Ty], f: &mut dyn FnMut(Ty)) {
        if by.iter().any(|t| t.tells(&|t| t == self)) {
            return;
        }
        if self.is_life() {
            return f(self);
        }
        self.parts().iter().for_each(|t| t.untold(by, f));
    }
    /// The same with other parts, in the order of `parts`.
    pub fn with_parts(self, new: &[Ty]) -> Ty {
        let mut new = new.iter().copied();
        let mut depth = 0;
        self.fold(&mut |t| {
            depth += 1;
            if depth == 1 { None } else { Some(new.next().unwrap_or(t)) }
        })
    }
    /// Something in a `for<..>`, with the lifetimes that this has filled in.
    pub fn open(self, with: &mut dyn FnMut(u16) -> Ty) -> Ty {
        self.at_depth(0, &mut |t, depth| match *t {
            Kind::At(Life::Any(d, n)) if d == depth => Some(with(n)),
            _ => (!t.has(FOR)).then_some(t),
        })
    }
    /// Whether it has a lifetime of a `for<..>` around it, without which it says nothing.
    pub fn loose(self) -> bool {
        let mut loose = false;
        self.at_depth(0, &mut |t, depth| {
            loose |= matches!(*t, Kind::At(Life::Any(d, _)) if d >= depth);
            (!t.has(FOR)).then_some(t)
        });
        loose
    }
    /// The type with every part changed by `f`, which is also told how many `for<..>` there are around it in here.
    pub fn at_depth(self, depth: u16, f: &mut dyn FnMut(Ty, u16) -> Option<Ty>) -> Ty {
        if let Some(t) = f(self, depth) {
            return t;
        }
        let further = depth + matches!(*self, Kind::Fn(..) | Kind::Dyn(_)) as u16;
        let new: Vec<Ty> = self.parts().into_iter().map(|t| t.at_depth(further, f)).collect();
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
pub fn erase_all(l: Tys) -> Tys {
    if l.iter().all(|t| !t.has(LIFE)) {
        return l;
    }
    list(&l.iter().filter(|t| !t.is_life()).map(|t| t.erase()).collect::<Vec<_>>())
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
            Kind::At(Life::Forever) => f.write_str("'static"),
            Kind::At(Life::Any(d, n)) => write!(f, "'any{d}.{n}"),
            Kind::At(Life::Unplaced(_)) => f.write_str("'_"),
            Kind::At(Life::Given(n)) => write!(f, "'given{n}"),
            Kind::At(Life::All(n)) => write!(f, "'all{n}"),
            Kind::At(Life::Open(n)) => write!(f, "'{n}"),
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

/// What is said of a type.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Pred {
    /// A trait, and `Self` with its arguments.
    Trait(u32, Tys),
    /// A type of a trait is this.
    Proj(u32, Sym, Tys, Ty),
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
    /// Everything directly in it, and the same with others.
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
    /// Whether it's said for any lifetimes. A `for<..>` inside of a type in it, such as `fn(&u8)`, doesn't make it that.
    pub fn loose(self) -> bool {
        self.parts().iter().any(|t| t.loose())
    }
}

const CTOR: u32 = 1 << 31;
/// A struct or variant with fields, as a function that makes one.
pub fn ctor(adt: u32, variant: u32) -> u32 {
    CTOR | adt << 11 | variant
}
pub fn as_ctor(f: u32) -> Option<(u32, u32)> {
    (f & CTOR != 0).then_some(((f & !CTOR) >> 11, f & 2047))
}
