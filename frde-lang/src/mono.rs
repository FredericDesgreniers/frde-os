//! What is meant once all types are known: which function a call reaches, and what types that
//! were still open have become.
use crate::{
    check::HIDDEN,
    defs::*,
    infer::{FnTrait, From, Has, Infer, closure},
    ty::*,
    util::*,
};

/// Code for one set of types.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Inst {
    Fn(u32, Tys),
    Closure(u32, Tys),
    /// Drops a value where it is.
    Drop(Ty),
    /// Calls something of this type that is behind a pointer.
    Call(FnTrait, Ty, Ty),
    /// A closure that holds nothing, as a plain function.
    Plain(u32, Tys),
    /// Makes a struct or a variant from its fields.
    Make(u32, u32, Tys),
    /// Clones what has no code of its own for that, such as a tuple.
    Clone(Ty),
    /// What a constant or a static starts as. It takes nothing, and returns the value.
    Const(u32, Tys),
    Kept(BodyRef, Tys),
}
impl Inst {
    /// Whose body this is made from, if it has one that is written somewhere.
    pub fn whole(self) -> Option<frde_lives::Whole> {
        match self {
            Inst::Fn(f, _) => Some(frde_lives::Whole::Fn(f)),
            Inst::Const(c, _) => Some(frde_lives::Whole::ConstOrStatic(c)),
            Inst::Closure(c, _) | Inst::Plain(c, _) => closure(c).of.map(|o| o.0),
            Inst::Drop(_) | Inst::Call(..) | Inst::Make(..) | Inst::Clone(_) | Inst::Kept(..) => None,
        }
    }
}
/// A constant without a name. Each is itself.
#[derive(Clone, Copy, Debug)]
pub struct BodyRef(pub &'static crate::mir::Body);
impl PartialEq for BodyRef {
    fn eq(&self, o: &BodyRef) -> bool {
        std::ptr::eq(self.0, o.0)
    }
}
impl Eq for BodyRef {}
impl std::hash::Hash for BodyRef {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        (self.0 as *const crate::mir::Body as usize).hash(h)
    }
}

/// What a function returns that only says which traits that has.
pub fn behind(f: u32, n: u32) -> Option<Ty> {
    static ALL: Memo<u32, &'static [Ty]> = Memo::new();
    static SEEN: std::sync::Mutex<u32> = std::sync::Mutex::new(0);
    if let Some(l) = ALL.get(&f) {
        return Some(l[n as usize]);
    }
    let mut seen = SEEN.lock().unwrap();
    while *seen < HIDDEN.len() {
        let h = HIDDEN.get(*seen);
        ALL.put(h.f, &h.types[..]);
        *seen += 1;
    }
    drop(seen);
    ALL.get(&f).map(|l| l[n as usize])
}
pub fn knowing() -> Infer {
    let mut cx = Infer::new(vec![]);
    cx.looks_behind_impl_trait = true;
    cx
}

static TYPES: Memo<Ty, Ty> = Memo::new();
/// A type without parameters, with everything in it worked out.
pub fn settled(t: Ty) -> Ty {
    if !t.has(PROJ | OPAQUE) {
        return t;
    }
    if let Some(t) = TYPES.get(&t) {
        return t;
    }
    let shown = t.fold(&mut |u| match *u {
        Kind::Opaque(f, n, args) => {
            Some(settled(behind(f, n)?.subst(args)))
        }
        // What isn't open is quickly seen.
        _ => (!u.has(OPAQUE)).then_some(u),
    });
    let mut cx = knowing();
    let mut u = cx.normal(shown, Span(0));
    cx.settle();
    u = cx.full(u);
    if u != t && u.has(PROJ | OPAQUE) {
        u = settled(u);
    }
    TYPES.put(t, u)
}
pub fn settled_all(l: Tys) -> Tys {
    if l.iter().any(|t| t.has(PROJ | OPAQUE)) { list(&l.iter().map(|t| settled(*t)).collect::<Vec<_>>()) } else { l }
}
pub fn put(t: Ty, args: Tys) -> Ty {
    settled(t.subst(args))
}
pub fn put_all(l: Tys, args: Tys) -> Tys {
    settled_all(subst_all(l, args))
}

static IMPLS: Memo<(u32, Tys), Option<From>> = Memo::new();
/// How a type has a trait, if it does.
pub fn how(tr: u32, args: Tys) -> Option<From> {
    if let Some(f) = IMPLS.get(&(tr, args)) {
        return f;
    }
    let mut cx = knowing();
    let f = match cx.has(tr, args) {
        Has::Yes(f) => cx.confirm(tr, args, f, Span(0)).map(|f| {
            cx.settle();
            match f {
                From::Impl(i, made) => From::Impl(i, settled_all(cx.full_all(made))),
                f => f,
            }
        }),
        _ => None,
    };
    IMPLS.put((tr, args), f)
}
pub fn has(tr: u32, t: Ty) -> bool {
    how(tr, list(&[t])).is_some()
}
pub fn is_copy(t: Ty) -> bool {
    match *t {
        Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Ref(false, _) | Kind::Ptr(..) | Kind::Fn(..) | Kind::FnDef(..) | Kind::Never => true,
        Kind::Ref(true, _) | Kind::Str | Kind::Slice(_) | Kind::Dyn(_) => false,
        _ => has(t_copy(), t),
    }
}
/// Whether `clone` gives the same bytes, and nothing has to happen when it goes: it can be copied, or it's cloned field by field and that is so for all of them.
pub fn is_plain(t: Ty) -> bool {
    static ALL: Memo<Ty, bool> = Memo::new();
    let b = match *t {
        Kind::Tuple(l) => l.iter().all(|t| is_plain(*t)),
        Kind::Array(e, _) => is_plain(e),
        Kind::Adt(a, args) if adt(a).lang.is_some_and(|l| l.str() == "option") || adt(a).attrs.iter().any(|a| a.name == kw::derive && a.toks.iter().any(|t| t.sym == kw::Clone)) => {
            if let Some(b) = ALL.get(&t) {
                return b;
            }
            ALL.put(t, is_copy(t) || !drops(t) && field_types(a).iter().flatten().all(|f| is_plain(put(*f, args))))
        }
        _ => is_copy(t),
    };
    b
}

/// Whether two of them are the same when one number is: it is one, or it's a choice of names that is compared the usual way.
pub fn is_easy(t: Ty) -> bool {
    match *t {
        Kind::Int(i) => i.size() <= 8,
        Kind::Bool | Kind::Char => true,
        Kind::Adt(a, _) => {
            let it = adt(a);
            it.shape == Shape::Enum && field_types(a).iter().all(|f| f.is_empty()) && it.attrs.iter().any(|a| a.name == kw::derive && a.toks.iter().any(|t| t.sym.str() == "PartialEq"))
        }
        _ => false,
    }
}

/// What a call of a function by its name comes to.
#[derive(Clone, Copy, Debug)]
pub enum Reach {
    Inst(Inst),
    /// Through the table of a `dyn`, at this place in it.
    Table(u32),
    /// A call of the first argument, which has this type.
    Call(FnTrait, Ty),
    /// The compiler writes it.
    Own(u32, Tys),
    /// It's in another object, by this name.
    Foreign(u32),
}
pub fn reach(f: u32, args: Tys) -> Reach {
    if let Some((a, v)) = crate::infer::as_ctor(f) {
        return Reach::Inst(Inst::Make(a, v, args));
    }
    let it = func(f);
    if it.foreign {
        return if it.abi == Abi::Own { Reach::Own(f, args) } else { Reach::Foreign(f) };
    }
    let Owner::Trait(tr) = it.owner else { return Reach::Inst(Inst::Fn(f, args)) };
    let n = trait_(tr).generics.names.len();
    let of = list(&args[..n]);
    let me = args[0];
    if let Kind::Dyn(_) = *me {
        if let Some(i) = slot(me, f) {
            return Reach::Table(i);
        }
    }
    let kinds = [(t_fn_once(), FnTrait::FnOnce), (t_fn_mut(), FnTrait::FnMut), (t_fn(), FnTrait::Fn)];
    match how(tr, of) {
        Some(From::Impl(i, made)) => match impl_(i).fns.iter().find(|x| x.0 == it.name.sym) {
            Some((_, g)) => Reach::Inst(Inst::Fn(*g, list(&[made, &args[n..]].concat()))),
            None => Reach::Inst(Inst::Fn(f, args)),
        },
        _ => {
            if let Some(k) = kinds.iter().find(|k| k.0 == tr) {
                return Reach::Call(k.1, me);
            }
            if tr == t_clone() && it.name.sym.str() == "clone" {
                return Reach::Inst(Inst::Clone(me));
            }
            Reach::Inst(Inst::Fn(f, args))
        }
    }
}

/// The methods that the table of a `dyn` has, in order. Each comes with the arguments of its trait after `Self`.
pub fn methods(d: Ty) -> &'static [(u32, Tys)] {
    static ALL: Memo<Ty, &'static [(u32, Tys)]> = Memo::new();
    if let Some(l) = ALL.get(&d) {
        return l;
    }
    let Kind::Dyn(bounds) = *d else { return &[] };
    let mut todo: Vec<(u32, Tys)> = bounds.iter().rev().map(|b| (b.of, list(&[&[d], b.args].concat()))).collect();
    let mut seen: Vec<u32> = vec![];
    let mut out = vec![];
    while let Some((t, args)) = todo.pop() {
        if seen.contains(&t) {
            continue;
        }
        seen.push(t);
        for p in supers(t) {
            if let Pred::Trait(s, a) = p.subst(args) {
                todo.push((s, settled_all(a)));
            }
        }
        for (_, f) in &trait_(t).fns {
            // Only what can be called without knowing the type.
            let ast = &func(*f).ast;
            let own = sig(*f).generics.names.len() > trait_(t).generics.names.len();
            if ast.first_param_is_self && !own && sig(*f).generics.unsized_[0] {
                out.push((*f, args));
            }
        }
    }
    ALL.put(d, keep_all(out))
}
fn slot(d: Ty, f: u32) -> Option<u32> {
    methods(d).iter().position(|m| m.0 == f).map(|i| i as u32)
}
/// Whether dropping a value of this type does anything.
pub fn drops(t: Ty) -> bool {
    static ALL: Memo<Ty, bool> = Memo::new();
    match *t {
        Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Str | Kind::Never | Kind::Ref(..) | Kind::Ptr(..) | Kind::Fn(..) | Kind::FnDef(..) | Kind::Const(_) => return false,
        Kind::Dyn(_) => return true,
        Kind::Slice(e) => return drops(e),
        Kind::Array(e, n) => return *n != Kind::Const(0) && drops(e),
        _ => {}
    }
    if let Some(b) = ALL.get(&t) {
        return b;
    }
    let b = match *t {
        Kind::Tuple(l) => l.iter().any(|t| drops(*t)),
        Kind::Closure(c, args) => closure(c).holds.get().unwrap().iter().any(|t| drops(put(*t, args))),
        Kind::Adt(a, args) => match adt(a).lang.map_or("", |l| l.str()) {
            "manually_drop" => false,
            "box" => true,
            _ => adt(a).shape != Shape::Union && (drop_impl(t).is_some() || field_types(a).iter().flatten().any(|f| drops(put(*f, args)))),
        },
        _ => false,
    };
    ALL.put(t, b)
}
/// Whether nobody can change it as long as there is a `&` to it.
pub fn frozen(t: Ty) -> bool {
    static ALL: Memo<Ty, bool> = Memo::new();
    match *t {
        Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Str | Kind::Never | Kind::Ref(..) | Kind::Ptr(..) | Kind::Fn(..) | Kind::FnDef(..) => return true,
        Kind::Slice(e) | Kind::Array(e, _) => return frozen(e),
        _ => {}
    }
    if let Some(b) = ALL.get(&t) {
        return b;
    }
    let b = match *t {
        Kind::Tuple(l) => l.iter().all(|t| frozen(*t)),
        Kind::Closure(c, args) => closure(c).holds.get().unwrap().iter().all(|t| frozen(put(*t, args))),
        Kind::Adt(a, args) => match adt(a).lang.map_or("", |l| l.str()) {
            "unsafe_cell" => false,
            "box" => true,
            _ => field_types(a).iter().flatten().all(|f| frozen(put(*f, args))),
        },
        _ => false,
    };
    ALL.put(t, b)
}
/// The function that a type wants called when it's dropped.
pub fn drop_impl(t: Ty) -> Option<Inst> {
    let l = list(&[t]);
    impls_for(t_drop(), head_of(t)).next()?;
    match how(t_drop(), l)? {
        From::Impl(i, made) => Some(Inst::Fn(impl_(i).fns[0].1, made)),
        _ => None,
    }
}
pub fn inst_name(i: Inst) -> String {
    let with = |a: Tys| if a.is_empty() { String::new() } else { format!("<{}>", a.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(", ")) };
    match i {
        Inst::Fn(f, a) => format!("{}{}", fn_name(f), with(a)),
        Inst::Closure(c, a) => format!("closure#{c}{}", with(a)),
        Inst::Drop(t) => format!("drop<{t}>"),
        Inst::Call(k, t, _) => format!("call{k:?}<{t}>"),
        Inst::Plain(c, a) => format!("plain closure#{c}{}", with(a)),
        Inst::Make(a, v, _) => format!("{}::{}", adt(a).name.sym, adt(a).variants[v as usize].name.sym),
        Inst::Clone(t) => format!("clone<{t}>"),
        Inst::Const(c, a) => format!("{}{}", konst(c).name.sym, with(a)),
        Inst::Kept(b, a) => format!("constant at {}{}", b.0.span, with(a)),
    }
}
