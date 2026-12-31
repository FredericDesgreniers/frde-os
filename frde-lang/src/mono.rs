use crate::{
    check::HIDDEN,
    defs::*,
    infer::{FnTrait, From, Has, Infer, closure},
    ty::*,
    util::*,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Inst {
    Fn(u32, Tys),
    Closure(u32, Tys),
    DropInPlace(Ty),
    CallBehindPointer(FnTrait, Ty, Ty),
    ClosureAsFn(u32, Tys),
    Ctor(u32, u32, Tys),
    CloneOfParts(Ty),
    ConstOrStartOfStatic(u32, Tys),
    ConstWithoutAName(BodyRef, Tys),
}
impl Inst {
    pub fn whole(self) -> Option<frde_lives::Whole> {
        match self {
            Inst::Fn(f, _) => Some(frde_lives::Whole::Fn(f)),
            Inst::ConstOrStartOfStatic(c, _) => Some(frde_lives::Whole::ConstOrStatic(c)),
            Inst::Closure(c, _) | Inst::ClosureAsFn(c, _) => closure(c).of.map(|o| o.0),
            Inst::DropInPlace(_) | Inst::CallBehindPointer(..) | Inst::Ctor(..) | Inst::CloneOfParts(_) | Inst::ConstWithoutAName(..) => None,
        }
    }
}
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

pub fn type_behind_impl_trait_in_own_body(f: u32, n: u32) -> Option<Ty> {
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
type FnOfTrait = (u32, Tys);
thread_local!(static BEING_FOUND: std::cell::RefCell<Vec<FnOfTrait>> = const { std::cell::RefCell::new(vec![]) });
pub const RETURNS_A_TYPE_WITH_ITSELF_IN_IT: &str = "what this returns would have itself in it, so it would never end: return a `Box<dyn ..>`";
const MOST_TYPES_WITHIN_EACH_OTHER: u32 = 500;
pub fn type_behind_impl_trait(f: u32, n: u32, args: Tys) -> Option<Ty> {
    let Owner::Trait(_) = func(f).owner else { return Some(type_behind_impl_trait_in_own_body(f, n)?.subst(args)) };
    if args.iter().any(|t| t.has(INFER | PARAM)) {
        return None;
    }
    static ALL: Memo<FnOfTrait, &'static [Ty]> = Memo::new();
    let of = (f, settled_all(args));
    if let Some(l) = ALL.get(&of) {
        return Some(l[n as usize]);
    }
    refuse_one_that_leads_to_itself(of);
    BEING_FOUND.with_borrow_mut(|l| l.push(of));
    let types = types_behind_impl_traits_of_the_function_that_is_called(f, of.1).filter(|l| {
        let mut seen = Set::default();
        l.iter().all(|t| all_that_it_holds_is_found(*t, true, &mut seen))
    });
    BEING_FOUND.with_borrow_mut(|l| l.pop());
    Some(ALL.put(of, keep_all(types?))[n as usize])
}
fn refuse_one_that_leads_to_itself(of: FnOfTrait) {
    let first_in_the_source = BEING_FOUND.with_borrow(|l| l[l.iter().position(|x| *x == of)?..].iter().map(|x| x.0).min());
    let gets_bigger_each_time = || {
        let mut seen = Map::default();
        of.1.iter().any(|t| how_many_within_each_other(*t, &mut seen) > MOST_TYPES_WITHIN_EACH_OTHER)
    };
    if let Some(f) = first_in_the_source.or_else(|| gets_bigger_each_time().then_some(of.0)) {
        stop_with_error(func(f).name.span, RETURNS_A_TYPE_WITH_ITSELF_IN_IT.into());
    }
}
fn how_many_within_each_other(t: Ty, seen: &mut Map<Ty, u32>) -> u32 {
    if let Some(n) = seen.get(&t) {
        return *n;
    }
    let n = 1 + t.parts().iter().map(|t| how_many_within_each_other(*t, seen)).max().unwrap_or(0);
    seen.insert(t, n);
    n
}
fn all_that_it_holds_is_found(t: Ty, itself_and_not_its_address: bool, seen: &mut Set<(Ty, bool)>) -> bool {
    if !seen.insert((t, itself_and_not_its_address)) {
        return true;
    }
    let held: Vec<Ty> = match *t {
        Kind::Closure(c, args) => match closure(c).holds.get() {
            Some(l) => l.iter().map(|t| put(*t, args)).collect(),
            None => return false,
        },
        Kind::Adt(a, args) if itself_and_not_its_address => field_types(a).iter().flatten().map(|t| put(*t, args)).collect(),
        _ => vec![],
    };
    let parts_are_in_it = itself_and_not_its_address && matches!(*t, Kind::Tuple(_) | Kind::Array(..) | Kind::Slice(_));
    held.into_iter().all(|t| all_that_it_holds_is_found(t, itself_and_not_its_address, seen)) && t.parts().into_iter().all(|t| all_that_it_holds_is_found(t, parts_are_in_it, seen))
}
fn types_behind_impl_traits_of_the_function_that_is_called(f: u32, args: Tys) -> Option<Vec<Ty>> {
    let Reach::Inst(Inst::Fn(called, its_args)) = reach(f, args) else { return None };
    let mut cx = knowing();
    let types = if called == f {
        (0..sig(f).returned_impl_traits.len() as u32).map(|n| Some(type_behind_impl_trait_in_own_body(f, n)?.subst(args))).collect::<Option<_>>()?
    } else {
        let (ret, types, preds) = with_unknowns_for_impl_traits(&mut cx, f);
        let ret = cx.normal(ret.subst(args), Span(0));
        if !cx.unify(ret, put(sig(called).ret, its_args)) {
            return None;
        }
        preds.iter().for_each(|p| cx.need(p.subst(args), Span(0)));
        cx.settle();
        types
    };
    let types: Vec<Ty> = types.into_iter().map(|t| settled(cx.full(t))).collect();
    (!types.iter().any(|t| t.has(INFER | OPAQUE))).then_some(types)
}
pub fn with_unknowns_for_impl_traits(cx: &mut Infer, f: u32) -> (Ty, Vec<Ty>, Vec<Pred>) {
    let s = sig(f);
    let types = cx.fresh_args(s.returned_impl_traits.len());
    let mut show = |t: Ty| match *t {
        Kind::Opaque(g, n, _) if g == f => Some(types[n as usize]),
        _ => None,
    };
    let ret = s.ret.fold(&mut show);
    let preds = s.returned_impl_traits.iter().flatten().map(|p| p.fold(&mut show)).collect();
    (ret, types, preds)
}
pub fn knowing() -> Infer {
    let mut cx = Infer::new(vec![]);
    cx.looks_behind_impl_trait = true;
    cx
}

static TYPES: Memo<Ty, Ty> = Memo::new();
pub fn settled(t: Ty) -> Ty {
    if !t.has(PROJ | OPAQUE) {
        return t;
    }
    if let Some(t) = TYPES.get(&t) {
        return t;
    }
    let shown = t.fold(&mut |u| match *u {
        Kind::Opaque(f, n, args) => {
            Some(settled(type_behind_impl_trait(f, n, args)?))
        }
        // WHY: most types have no `impl Trait` in them, and the rest of it isn't looked at then, which is quicker.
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
// WHY: it can be copied, or it's cloned field by field and that is so for all of them. So `clone` gives the same bytes, and nothing
// has to happen when it goes.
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

// WHY: it is a number, or a choice of names that is compared the usual way, so two are the same when one number is.
pub fn same_when_one_number_is(t: Ty) -> bool {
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

#[derive(Clone, Copy, Debug)]
pub enum Reach {
    Inst(Inst),
    InTable(u32),
    CallOfFirstArg(FnTrait, Ty),
    WrittenByTheCompiler(u32, Tys),
    Foreign(u32),
}
pub fn reach(f: u32, args: Tys) -> Reach {
    if let Some((a, v)) = crate::infer::as_ctor(f) {
        return Reach::Inst(Inst::Ctor(a, v, args));
    }
    let it = func(f);
    if it.foreign {
        return if it.abi == Abi::Own { Reach::WrittenByTheCompiler(f, args) } else { Reach::Foreign(f) };
    }
    let Owner::Trait(tr) = it.owner else { return Reach::Inst(Inst::Fn(f, args)) };
    let n = trait_(tr).generics.names.len();
    let of = list(&args[..n]);
    let me = args[0];
    if let Kind::Dyn(_) = *me {
        if let Some(i) = slot(me, f) {
            return Reach::InTable(i);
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
                return Reach::CallOfFirstArg(k.1, me);
            }
            if tr == t_clone() && it.name.sym.str() == "clone" {
                return Reach::Inst(Inst::CloneOfParts(me));
            }
            Reach::Inst(Inst::Fn(f, args))
        }
    }
}

// WHY: the types are the `dyn` itself and then the arguments of the trait that the method is of.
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
            // WHY: the table of a `dyn` can only have what takes `self`, is generic over nothing itself and doesn't ask for `Self: Sized`.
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
pub fn nobody_changes_it_behind_a_ref(t: Ty) -> bool {
    static ALL: Memo<Ty, bool> = Memo::new();
    match *t {
        Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Str | Kind::Never | Kind::Ref(..) | Kind::Ptr(..) | Kind::Fn(..) | Kind::FnDef(..) => return true,
        Kind::Slice(e) | Kind::Array(e, _) => return nobody_changes_it_behind_a_ref(e),
        _ => {}
    }
    if let Some(b) = ALL.get(&t) {
        return b;
    }
    let b = match *t {
        Kind::Tuple(l) => l.iter().all(|t| nobody_changes_it_behind_a_ref(*t)),
        Kind::Closure(c, args) => closure(c).holds.get().unwrap().iter().all(|t| nobody_changes_it_behind_a_ref(put(*t, args))),
        Kind::Adt(a, args) => match adt(a).lang.map_or("", |l| l.str()) {
            "unsafe_cell" => false,
            "box" => true,
            _ => field_types(a).iter().flatten().all(|f| nobody_changes_it_behind_a_ref(put(*f, args))),
        },
        _ => false,
    };
    ALL.put(t, b)
}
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
        Inst::DropInPlace(t) => format!("drop<{t}>"),
        Inst::CallBehindPointer(k, t, _) => format!("call{k:?}<{t}>"),
        Inst::ClosureAsFn(c, a) => format!("plain closure#{c}{}", with(a)),
        Inst::Ctor(a, v, _) => format!("{}::{}", adt(a).name.sym, adt(a).variants[v as usize].name.sym),
        Inst::CloneOfParts(t) => format!("clone<{t}>"),
        Inst::ConstOrStartOfStatic(c, a) => format!("{}{}", konst(c).name.sym, with(a)),
        Inst::ConstWithoutAName(b, a) => format!("constant at {}{}", b.0.span, with(a)),
    }
}
