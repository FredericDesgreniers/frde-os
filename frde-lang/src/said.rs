use crate::{defs::*, ir::{SaidOfNumber, T}, opt::Span as Reach, layout::*, lower::sig_of, own_fns::type_id, mono::{Inst, methods}, ty::*, util::*};

// WHY: a field of a struct, a variant or a tuple that is a whole number gets a name if only code that names the field can write it.
// Then what is put there anywhere in the program is all that can ever be read from it. What else could write it is looked for:
// whoever has the address of just this number, whoever makes something of one type look like another, whoever isn't compiled with
// it, and types with a form that others know too, such as devices. Such a field can be anything.
// Every way in which memory gets another type has to come through one of the functions of `Heard`: `looks_like`, `leaves` and `is_a`
// for a cast, `loses_size`, `becomes` for `transmute`, `overlaps` for a union, `foreign`, and `comes_from_somewhere_else` for bytes written over it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Said {
    Between(i64, i64),
    Field { of: Ty, variant: u32, field: u32 },
}
static ALL: Table<Said> = Table::new();
static IDS: Memo<Said, u32> = Memo::new();
// WHY: what one function does is the same whatever else is in the program, so it can be kept. Only `Known` puts those of all together.
#[derive(Default, Clone)]
pub struct Heard {
    pub all: Set<Word>,
    pub put_while_compiling: Map<SaidOfNumber, Reach>,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Word {
    SomeoneHasTheAddressOf(SaidOfNumber),
    // WHY: this type, and all that is behind the addresses in it.
    ComesFromSomewhereElse(Ty),
    AddressLosesSize(Ty, Ty),
    AskedForTypeId(Ty),
}
#[derive(Default)]
struct Behind {
    all: Vec<Ty>,
    open: bool,
}

fn of(s: Said) -> SaidOfNumber {
    // WHY: 0 is `SaidOfNumber::NOTHING`.
    SaidOfNumber::new(IDS.get_or_make(s, || ALL.add(s)) + 1)
}
pub fn between(lo: i64, hi: i64) -> SaidOfNumber {
    of(Said::Between(lo, hi))
}
pub fn field_of(t: Ty, v: u32, i: u32) -> SaidOfNumber {
    of(Said::Field { of: t, variant: v, field: i })
}
fn number(t: Ty) -> bool {
    matches!(*t, Kind::Int(i) if i.size() < 16)
}
fn others_can_write_its_fields(a: u32) -> bool {
    let it = adt(a);
    // WHY: whoever has a `&Cell` can write it, and `Heard` isn't told of that.
    it.lang.is_some_and(|l| l.str() == "unsafe_cell") || it.shape == Shape::Union || it.repr.c || it.repr.packed || it.repr.transparent
}
pub fn field(parent: Ty, v: u32, i: u32, t: Ty) -> SaidOfNumber {
    if !number(t) {
        return SaidOfNumber::NOTHING;
    }
    match *parent {
        Kind::Adt(a, _) if others_can_write_its_fields(a) => SaidOfNumber::NOTHING,
        Kind::Adt(a, l) if adt(a).variants[v as usize].fields[i as usize].is_how_many_or_a_place_among_them && layout(l[0]).size > 0 => most_in_memory(layout(l[0]).size),
        Kind::Adt(..) | Kind::Tuple(_) | Kind::Closure(..) => of(Said::Field { of: parent, variant: v, field: i }),
        _ => SaidOfNumber::NOTHING,
    }
}
pub fn length(t: Ty) -> SaidOfNumber {
    let size = match *t {
        Kind::Str => 1,
        Kind::Slice(e) => layout(e).size,
        _ => 0,
    };
    if size == 0 { SaidOfNumber::NOTHING } else { most_in_memory(size) }
}
// WHY: all of them are in memory, and addresses have 47 bits.
fn most_in_memory(size: u64) -> SaidOfNumber {
    between(0, ((1u64 << 47) / size) as i64)
}
pub fn part(t: Ty, at: u64) -> SaidOfNumber {
    match *t {
        Kind::Bool => between(0, 1),
        Kind::Char => between(0, 0x10ffff),
        Kind::Ref(_, u) if at == 8 => length(u),
        Kind::Adt(..) | Kind::Tuple(_) | Kind::Closure(..) => {
            let l = layout(t);
            if let Tag::Number { at: o, .. } = l.tag {
                let Kind::Adt(a, _) = *t else { return SaidOfNumber::NOTHING };
                let n = number_of_each_variant(a);
                let (lo, hi) = (n.iter().min().copied().unwrap_or(0), n.iter().max().copied().unwrap_or(0));
                return if o == at && lo >= 0 && hi < 128 { between(lo as i64, hi as i64) } else { SaidOfNumber::NOTHING };
            }
            if l.fields_at.len() != 1 || matches!(*t, Kind::Adt(a, _) if adt(a).shape == Shape::Union) {
                return SaidOfNumber::NOTHING;
            }
            for (i, (f, o)) in field_types_of(t, 0).iter().copied().zip(&l.fields_at[0]).enumerate() {
                if at >= *o && at < o + layout(f).size {
                    return if number(f) { field(t, 0, i as u32, f) } else { part(f, at - o) };
                }
            }
            SaidOfNumber::NOTHING
        }
        _ => SaidOfNumber::NOTHING,
    }
}
// WHY: every kind of type is named somewhere here, so that a new one can't be forgotten: these have no fields in them, or nobody
// knows them.
fn nothing_in(k: Kind) {
    match k {
        Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Str | Kind::Never | Kind::Const(_) | Kind::Error => {}
        Kind::Ref(..) | Kind::Ptr(..) | Kind::Slice(_) | Kind::Array(..) | Kind::Tuple(_) | Kind::Adt(..) | Kind::Fn(..) | Kind::FnDef(..) | Kind::Dyn(_) | Kind::Closure(..) => unreachable!("this has something in it"),
        Kind::Param(..) | Kind::Proj(..) | Kind::Opaque(..) | Kind::Infer(_) | Kind::At(_) | Kind::In(..) => unreachable!("by now it's known what this is"),
    }
}
// WHY: only what matters of how a type looks is in here: where in it is a number with a name, an address, or something that can look in
// more than one way. Types that are the same in this can be taken for each other.
#[derive(PartialEq, Eq, Hash)]
enum Look {
    Number(u32),
    To(Ty),
    Whole(Ty),
}
fn looks(t: Ty, at: u64, to: &mut Set<(u64, Look)>) {
    match *t {
        Kind::Ref(_, u) | Kind::Ptr(_, u) => drop(to.insert((at, Look::To(u)))),
        Kind::Array(..) | Kind::Slice(_) | Kind::Fn(..) | Kind::FnDef(..) | Kind::Dyn(_) => drop(to.insert((at, Look::Whole(t)))),
        Kind::Adt(a, _) if adt(a).variants.len() > 1 => drop(to.insert((at, Look::Whole(t)))),
        Kind::Adt(..) | Kind::Tuple(_) | Kind::Closure(..) => {
            for (i, (f, o)) in layout(t).fields_at.first().into_iter().flat_map(|l| field_types_of(t, 0).iter().copied().zip(l)).enumerate() {
                let n = field(t, 0, i as u32, f);
                if n != SaidOfNumber::NOTHING { drop(to.insert((at + o, Look::Number(n.n())))) } else { looks(f, at + o, to) }
            }
        }
        k => nothing_in(k),
    }
}
// WHY: an address of bytes, or of nothing, is used for anything, so it doesn't say what is really there.
fn is_just_bytes(t: Ty) -> bool {
    match *t {
        Kind::Dyn(_) | Kind::Str | Kind::Fn(..) => true,
        Kind::Slice(e) => layout(e).size <= 1,
        _ => layout(t).size <= 1,
    }
}
impl Heard {
    pub fn someone_has_the_address_of(&mut self, o: SaidOfNumber) {
        if o != SaidOfNumber::NOTHING {
            self.all.insert(Word::SomeoneHasTheAddressOf(o));
        }
    }
    pub fn looks_like(&mut self, a: Ty, b: Ty, at: Span) {
        // WHY: an address of a `T` and one of a `[T]` lead to the same, so only the `T` counts.
        let one = |mut t: Ty| {
            while let Kind::Array(e, _) | Kind::Slice(e) = *t {
                t = e;
            }
            t
        };
        let (p, q) = (one(a), one(b));
        if p == q {
            return;
        }
        if is_just_bytes(a) || is_just_bytes(b) {
            self.leaves(p, at);
            return self.is_a(q, at);
        }
        let (mut x, mut y) = (Set::default(), Set::default());
        looks(p, 0, &mut x);
        looks(q, 0, &mut y);
        if x != y || layout(p).size != layout(q).size {
            self.becomes(p, q);
        }
    }
    // WHY: the address then doesn't say how large the last field is. That stays the same memory with the same types in it, but the numbers
    // before it are fields of another type now.
    pub fn loses_size(&mut self, a: Ty, b: Ty) {
        if a != b {
            self.all.insert(Word::AddressLosesSize(a, b));
        }
    }
    // WHY: everything behind the addresses in it is taken for the other type too.
    pub fn becomes(&mut self, a: Ty, b: Ty) {
        if a != b {
            self.comes_from_somewhere_else(a);
            self.comes_from_somewhere_else(b);
        }
    }
    // WHY: the parts of a union lie on top of each other, so what is put in one is read from another.
    pub fn overlaps(&mut self, t: Ty) {
        if matches!(*t, Kind::Adt(a, _) if adt(a).shape == Shape::Union) && field_types_of(t, 0).iter().copied().filter(|f| layout(*f).size > 0).count() > 1 {
            self.comes_from_somewhere_else(t);
        }
    }
    // WHY: an address that is taken for a number, or for one of bytes, can become one of anything from there.
    pub fn leaves(&mut self, t: Ty, at: Span) {
        self.is_a(t, at)
    }
    // WHY: someone else can read and write what they like, also behind the addresses in these.
    pub fn foreign(&mut self, all: &[Ty], ret: Ty) {
        all.iter().chain([&ret]).for_each(|t| self.comes_from_somewhere_else(*t));
    }
    // WHY: bytes, or an address that was a number, are taken for this type. Whoever does that knows what is there, and we don't.
    // Only the standard library is believed that it's a place for a new one, except for `cast`, which others call.
    pub fn is_a(&mut self, t: Ty, at: Span) {
        if !in_library(at) || at.place().0.ends_with("/ptr.frde") {
            self.comes_from_somewhere_else(t)
        }
    }
    // WHY: where the library takes 0, or an address that is only as far from it as it has to be, nothing is there. Others can go on from it
    // to something that is.
    pub fn is_at(&mut self, t: Ty, n: i64, at: Span) {
        if !in_library(at) || n != 0 && n != layout(t).align as i64 {
            self.is_a(t, at)
        }
    }
    pub fn comes_from_somewhere_else(&mut self, t: Ty) {
        self.all.insert(Word::ComesFromSomewhereElse(t));
    }
    pub fn asked_for_type_id(&mut self, t: Ty) -> u64 {
        self.all.insert(Word::AskedForTypeId(t));
        type_id(t)
    }
    pub fn put_while_compiling(&mut self, o: SaidOfNumber, n: i64, t: T) {
        self.put(o, Reach::one(n, t));
    }
    fn put(&mut self, o: SaidOfNumber, s: Reach) {
        self.put_while_compiling.entry(o).and_modify(|x| *x = x.join(s)).or_insert(s);
    }
    pub fn with(&mut self, o: &Heard) {
        self.all.extend(&o.all);
        o.put_while_compiling.iter().for_each(|(o, s)| self.put(*o, *s));
    }
}
// WHY: the functions come in any order, so it has to come out the same in each.
#[derive(Default)]
pub struct Known {
    heard: Heard,
    can_be_anything: Set<u32>,
    // WHY: if a `dyn` can be anything, the types that got behind it can be too, also those that come later.
    behind: Map<Ty, Behind>,
    type_by_id: Map<u64, Ty>,
}
impl Known {
    pub fn new<'a>(all: impl Iterator<Item = &'a Heard>) -> Known {
        let mut k = Known::default();
        for h in all {
            for w in &h.all {
                k.word(*w);
            }
            h.put_while_compiling.iter().for_each(|(o, s)| k.heard.put(*o, *s));
        }
        k
    }
    fn word(&mut self, w: Word) {
        if !self.heard.all.insert(w) {
            return;
        }
        match w {
            Word::SomeoneHasTheAddressOf(o) => drop(self.can_be_anything.insert(o.n())),
            Word::ComesFromSomewhereElse(t) => {
                let mut p = Set::default();
                self.names(t, &mut Set::default(), &mut p);
                self.can_be_anything.extend(p);
            }
            Word::AddressLosesSize(a, b) => self.loses(a, b),
            Word::AskedForTypeId(t) => {
                if *self.type_by_id.entry(type_id(t)).or_insert(t) != t {
                    error(Span(0), format!("`{t}` has the same number as another type"));
                }
            }
        }
    }
    fn loses(&mut self, a: Ty, b: Ty) {
        match (*a, *b) {
            _ if a == b => {}
            (Kind::Ref(_, a) | Kind::Ptr(_, a), Kind::Ref(_, b) | Kind::Ptr(_, b)) => self.word(Word::AddressLosesSize(a, b)),
            // WHY: the value stays what it is. `behind` has its type, for when the `dyn` can be anything.
            (_, Kind::Dyn(_)) => {
                let it = self.behind.entry(b).or_default();
                it.all.push(a);
                if it.open {
                    self.word(Word::ComesFromSomewhereElse(a))
                }
            }
            (Kind::Array(e, _), Kind::Slice(f)) if e == f => {}
            (Kind::Adt(x, _), Kind::Adt(y, _)) if x == y => {
                for v in 0..adt(x).variants.len() as u32 {
                    for (i, (p, q)) in field_types_of(a, v).iter().copied().zip(field_types_of(b, v).iter().copied()).enumerate() {
                        for o in [field(a, v, i as u32, p), field(b, v, i as u32, q)] {
                            if o != SaidOfNumber::NOTHING {
                                self.word(Word::SomeoneHasTheAddressOf(o));
                            }
                        }
                        self.word(Word::AddressLosesSize(p, q));
                    }
                }
            }
            _ => {
                self.word(Word::ComesFromSomewhereElse(a));
                self.word(Word::ComesFromSomewhereElse(b));
            }
        }
    }
    fn names(&mut self, t: Ty, seen: &mut Set<Ty>, to: &mut Set<u32>) {
        if !seen.insert(t) {
            return;
        }
        match *t {
            Kind::Array(e, _) | Kind::Slice(e) | Kind::Ref(_, e) | Kind::Ptr(_, e) => self.names(e, seen, to),
            Kind::Adt(..) | Kind::Tuple(_) | Kind::Closure(..) => {
                for v in 0..layout(t).fields_at.len() as u32 {
                    for (i, f) in field_types_of(t, v).iter().copied().enumerate() {
                        let o = field(t, v, i as u32, f);
                        if o != SaidOfNumber::NOTHING { drop(to.insert(o.n())) } else { self.names(f, seen, to) }
                    }
                }
                if let Kind::Closure(c, args) = *t {
                    self.called(sig_of(Inst::ClosureAsFn(c, args)), seen, to);
                }
            }
            Kind::Dyn(_) => {
                let it = self.behind.entry(t).or_default();
                it.open = true;
                it.all.clone().into_iter().for_each(|t| self.names(t, seen, to));
                // WHY: its functions can now be taken for those of another one.
                methods(t).iter().for_each(|(f, args)| self.called(sig_of(Inst::Fn(*f, args)), seen, to));
            }
            Kind::Fn(_, all, ret) => self.called((all.to_vec(), ret), seen, to),
            Kind::FnDef(f, args) => self.called(sig_of(Inst::Fn(f, args)), seen, to),
            k => nothing_in(k),
        }
    }
    // WHY: who has the address of a function can take it for one with other types.
    fn called(&mut self, (all, ret): (Vec<Ty>, Ty), seen: &mut Set<Ty>, to: &mut Set<u32>) {
        all.into_iter().chain([ret]).for_each(|t| self.names(t, seen, to));
    }
    pub fn before_the_program_starts(&self, o: SaidOfNumber) -> Option<Reach> {
        if self.can_be_anything.contains(&o.n()) {
            return None;
        }
        // WHY: memory that nobody has written yet is often zero.
        let zero = Reach { u: (0, 0), s: (0, 0), slow: false };
        Some(self.heard.put_while_compiling.get(&o).map_or(zero, |s| s.join(zero)))
    }
}
pub fn always(o: SaidOfNumber) -> Option<Reach> {
    match *ALL.get(o.n() - 1) {
        Said::Between(lo, hi) => Some(Reach { u: (lo as u64, hi as u64), s: (lo, hi), slow: false }),
        Said::Field { .. } => None,
    }
}
pub fn said() -> u32 {
    ALL.len()
}
type Between = (i64, i64);
type TypeVariantAndField = (Ty, u32, u32);
pub fn stands_for(o: SaidOfNumber) -> Result<Between, TypeVariantAndField> {
    match *ALL.get(o.n() - 1) {
        Said::Between(lo, hi) => Ok((lo, hi)),
        Said::Field { of: t, variant: v, field: i } => Err((t, v, i)),
    }
}
pub fn name(o: SaidOfNumber) -> String {
    match *ALL.get(o.n() - 1) {
        Said::Between(lo, hi) => format!("{lo} to {hi}"),
        Said::Field { of: t, variant: v, field: i } => match *t {
            Kind::Adt(a, _) => {
                let it = &adt(a).variants[v as usize];
                let f = it.fields.get(i as usize).map_or(i.to_string(), |f| f.name.str().to_string());
                if adt(a).shape == Shape::Enum { format!("{t}::{}.{f}", it.name.sym.str()) } else { format!("{t}.{f}") }
            }
            _ => format!("{t}.{i}"),
        },
    }
}
