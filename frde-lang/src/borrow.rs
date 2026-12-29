//! Nothing is used after it's gone, and nothing changes while someone looks at it.
//!
//! For each body this works out where what is borrowed can end up (`flow`), and from that until
//! when each borrow is needed. Whatever happens to the borrowed place before then has to go
//! together with it. It accepts what Rust accepts.
use crate::{defs::*, flow::*, infer::*, lives, mir::*, own::uses, ty::*, util::*};

/// How much of a place something needs.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Reach {
    /// Only itself: what it leads to can stay in use.
    Shallow,
    /// Also what it leads to.
    Deep,
    /// What goes away with it.
    Drop,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Does {
    Read,
    Write,
    Move,
    Assign,
    Borrow(bool),
    Drop,
    /// The place itself is gone.
    End,
}
struct Loan {
    place: Place,
    mutable: bool,
    /// It's only used once the function is called that it's for. Until then others can still look.
    waits: Option<Loc>,
    life: u32,
    at: (usize, usize),
    span: Span,
}
struct Check<'a, 'b> {
    net: &'b mut Net<'a>,
    around: Around<'b>,
    b: &'b Body,
    /// The types of the locals, with lifetimes.
    tys: Vec<Ty>,
    loans: Vec<Loan>,
    /// How long what a closure holds itself is there, if this is one that is called through a reference.
    holds: u32,
    /// How often each local is used, and whether that is only as an argument.
    once: Vec<u8>,
    live: Vec<Option<Vec<Vec<u64>>>>,
    /// What is still needed at the end of each block. Each local with lifetimes has two bits: that
    /// it's used later, and that it's dropped later.
    after: Vec<Vec<u64>>,
    /// What can't have a value at the start of each block, by the second of those bits. Nothing
    /// happens there when it's dropped.
    gone: Vec<Vec<u64>>,
    bits: Vec<u32>,
    words: usize,
}
const NONE: u32 = u32::MAX;
/// The second bit of each two.
const DROPS: u64 = 0xaaaa_aaaa_aaaa_aaaa;

/// What a body is of.
enum Of<'a> {
    Whole,
    /// A closure, with the types of what it holds as they are around it.
    Closure(u32, &'a [Ty]),
}

/// What has a body of its own.
#[derive(Clone, Copy)]
pub enum Whole {
    Fn(u32),
    /// Or a static.
    Const(u32),
}
/// Checks a function or constant, and the closures in it.
pub fn check(it: Whole, b: &Body, inner: &[(u32, Body)], cx: &mut Infer) {
    look(b, cx, Of::Whole, Around { it, inner });
}
#[derive(Clone, Copy)]
struct Around<'a> {
    it: Whole,
    inner: &'a [(u32, Body)],
}
fn look(b: &Body, cx: &mut Infer, of: Of, around: Around) {
    // Nobody shows that the type of a constant can exist, so it doesn't count on that either.
    let (bounds, relies) = match around.it {
        Whole::Fn(f) => (&lives::sig(f).bounds, lives::relies(f)),
        Whole::Const(c) => (lives::const_bounds(c), lives::relies_impl(konst(c).owner)),
    };
    let types = bounds.types;
    let mut net = Net::new(cx, Some(bounds), b.span);
    let mut tys = vec![];
    let mut closure = None;
    // What it returns, where that can only be seen from its body.
    let mut ret = None;
    let (mut itself, mut holds) = (0, 0);
    // What this counts on, also in a closure in it. Whoever uses it shows that.
    for t in relies {
        net.rely(net.own_put(t));
    }
    match of {
        Of::Whole => {
            let mut all = vec![];
            match around.it {
                Whole::Fn(f) => {
                    let s = lives::sig(f);
                    net.hides = (!s.opaque.is_empty()).then_some(f);
                    all.push(s.ret);
                    all.extend(s.params);
                }
                Whole::Const(c) => {
                    all.push(net.show(net.own_put(lives::const_ty(c))));
                }
            }
            for (i, t) in all.into_iter().enumerate() {
                let t = net.own_put(t);
                let t = net.norm(t);
                let plain = b.vars[i].ty;
                if t.erase() == plain && !(i == 0 && net.hides.is_some()) {
                    tys.push(t);
                    continue;
                }
                if odd() && !(i == 0 && net.hides.is_some()) {
                    eprintln!("{}: {t} was said to be {plain}", b.span);
                }
                if i == 0 && can_call(plain) {
                    ret = Some(t);
                    tys.push(Ty::error());
                    continue;
                }
                let mine = net.fill(plain);
                if i == 0 {
                    net.flow(mine, t, 1);
                } else {
                    net.flow(t, mine, 1);
                }
                tys.push(mine);
            }
        }
        Of::Closure(c, held) => {
            let first = net.edges.len();
            net.guess = true;
            let held: Vec<Ty> = held.iter().map(|t| t.fold(&mut |t| match *t {
                Kind::Life(n) if n < lives::ANY => Some(net.fresh_own()),
                _ => (!t.has(LIFE)).then_some(t),
            })).collect();
            let lives = net.edges.len() - first;
            let own = |n: &mut Net, t: Ty| n.filled(t, &mut |n| n.fresh_own());
            let params: Vec<Ty> = b.vars[2..=b.params].iter().map(|v| own(&mut net, v.ty)).collect();
            net.guess = false;
            let ours: Vec<u32> = (first as u32..net.edges.len() as u32).collect();
            // What has to be so for its parameters to exist is for those to know who call it.
            for t in held.iter().chain(&params) {
                net.implied(*t, &mut |n, t, l| n.know(t, l));
            }
            let name = |t: &Ty| named(*t, &ours);
            let it = ClosureIn { types, lives, held: held.iter().map(name).collect(), params: params.iter().map(name).collect(), found: Default::default() };
            CLOSED.put(c, keep(it));
            let Kind::Closure(_, args) = *(match *b.vars[1].ty { Kind::Ref(_, t) => t, _ => b.vars[1].ty }) else { return };
            let args: Vec<Ty> = args.iter().copied().chain((0..lives).map(|i| mk(Kind::Life((first + i) as u32)))).collect();
            let me = mk(Kind::Closure(c, list(&args)));
            let me = match *b.vars[1].ty {
                Kind::Ref(m, _) => {
                    let l = net.fresh_own();
                    itself = net.number(l);
                    let h = net.fresh_own();
                    holds = net.number(h);
                    mk(Kind::In(l, me.refer(m)))
                }
                _ => me,
            };
            let t = b.vars[0].ty;
            tys.push(if can_call(t) { Ty::error() } else { net.fill(t) });
            tys.push(me);
            tys.extend(params);
            closure = Some((c, ours));
        }
    }
    net.made = tys.first().copied();
    let first = tys.len();
    for v in &b.vars[first..] {
        net.at = v.span;
        // Those that can be called are looked at below.
        tys.push(if can_call(v.ty) { Ty::error() } else { net.fill(v.ty) });
    }
    let mut c = Check::new(&mut net, around, b, tys, holds);
    c.count();
    c.callable(first);
    if let Some((_, ours)) = &mut closure {
        // What it returns is for those to know who call it too.
        let t = c.tys[0].fold(&mut |t| match *t {
            Kind::Life(n) if n < lives::ANY => {
                let l = c.net.fresh_own();
                ours.push(c.net.number(l));
                Some(l)
            }
            _ => (!t.has(LIFE)).then_some(t),
        });
        c.net.implied(t, &mut |n, t, l| n.know(t, l));
        c.net.flow(c.tys[0], t, 1);
        c.tys[0] = t;
    }
    if let Some(t) = ret {
        c.net.flow(c.tys[0], t, 1);
    }
    if let (Of::Whole, Some(f)) = (of, c.net.hides) {
        said_of_hidden(c.net, f);
    }
    c.types();
    let wrong = net_wrong(&mut c, closure, itself, holds);
    if !wrong {
        c.borrows();
    }
}
/// What an impl says has to go for the lifetimes that its trait says it for.
pub fn check_impl(i: u32) {
    let it = lives::impl_in(i);
    let Some((t, args)) = it.of else { return };
    if impl_(i).ast.negative {
        return;
    }
    let tr = trait_(t);
    let n = tr.generics.names.len();
    let at = impl_(i).span;
    let name = tr.name.sym;
    let mut cx = Infer::new(impl_preds(i).clone());
    // What the trait asks for itself, and of its types.
    if args.iter().any(|t| t.has(LIFE | PARAM)) || !impl_(i).types.is_empty() || !impl_(i).consts.is_empty() {
        let mut net = Net::new(&mut cx, Some(&it.bounds), at);
        let args: Vec<Ty> = args.iter().map(|t| net.own_put(*t)).collect();
        for t in &args {
            net.rely(*t);
        }
        let b = lives::trait_bounds(t);
        // That it has the trait is what is said here.
        let asks = lives::Bounds { types: b.types, lives: vec![], preds: lives::supers(t).to_vec(), outlives: b.outlives.clone() };
        net.need(&asks, &args);
        for (x, ..) in &impl_(i).types {
            // Whoever is given one counts on it that it can exist, for any lifetimes of its own that the trait allows.
            if let Some(ty) = lives::impl_type(i, *x) {
                let own: Vec<Ty> = tr.types.iter().find(|y| y.name == *x).map_or(&[][..], |y| y.ast.generics.lives).iter().map(|_| net.fresh_own()).collect();
                let inside: Vec<Ty> = args.iter().copied().chain(own.iter().copied()).collect();
                for (a, l) in lives::type_asks(t, *x) {
                    net.know(a.put(&inside, n), l.put(&inside, n));
                }
                let mut all = impl_(i).generics.identity().to_vec();
                all.extend((0..it.bounds.lives.len()).map(|k| mk(Kind::Life(1 + k as u32))));
                all.extend(own);
                net.show(ty.put(&all, it.bounds.types));
            }
            // Those with lifetimes of their own have more to say than fits in here.
            if tr.types.iter().any(|y| y.name == *x && y.ast.generics.lives.is_empty()) {
                net.need(lives::type_bounds(t, *x), &args);
            }
        }
        for (x, c) in &impl_(i).consts {
            let Some((_, said)) = tr.consts.iter().find(|y| y.0 == *x) else { continue };
            let mine = net.own_put(lives::const_ty(*c));
            let (mine, said) = (net.norm(mine), net.norm(lives::const_ty(*said).put(&args, n)));
            net.flow(mine, said, 1);
        }
        if !net.wrong().is_empty() {
            error(at, format!("`{name}` asks for something here to last longer than it's said to"));
        }
    }
    for (x, f) in &impl_(i).fns {
        let Some((_, g)) = tr.fns.iter().find(|y| y.0 == *x) else { continue };
        let (mine, said) = (lives::sig(*f), lives::sig(*g));
        if !mine.params.iter().chain([&mine.ret]).any(|t| t.has(LIFE | PARAM)) && mine.bounds.outlives.is_empty() || said.ret.has(OPAQUE) {
            continue;
        }
        let at = func(*f).name.span;
        // As the trait says it, for this impl: its lifetimes, and then those of the function there.
        let types = sig(*f).generics.identity();
        let (around, inner) = (it.bounds.lives.len(), tr.generics.lives.len());
        let own = (inner..said.bounds.lives.len()).map(|k| mk(Kind::Param(LIVES + (around + k - inner) as u32, kw::Under)));
        let all: Vec<Ty> = args[..n].iter().chain(&types[it.bounds.types..]).chain(&args[n..]).copied().chain(own).collect();
        let put = |t: Ty| t.put(&all, said.bounds.types);
        let known = lives::Bounds {
            types: types.len(),
            lives: [&it.bounds.lives[..], &said.bounds.lives[inner..]].concat(),
            preds: it.bounds.preds.iter().copied().chain(said.bounds.preds[lives::trait_bounds(t).preds.len()..].iter().map(|p| put_pred(*p, &all, said.bounds.types))).collect(),
            outlives: it.bounds.outlives.iter().copied().chain(said.bounds.outlives.iter().map(|(a, b)| (put(*a), put(*b)))).collect(),
        };
        // What the trait's function says of what it's generic over is all that is known of that.
        let plain: Vec<Ty> = all.iter().map(|t| t.erase()).collect();
        let mut env = impl_preds(i).clone();
        env.extend(sig(*g).preds[trait_preds(t).len()..].iter().map(|p| p.subst(&plain)));
        let mut cx = Infer::new(env);
        cx.take_apart();
        let mut net = Net::new(&mut cx, Some(&known), at);
        net.settle();
        let inside = |net: &mut Net, t: Ty| {
            let t = net.own_put(t);
            net.norm(t)
        };
        let params: Vec<Ty> = said.params.iter().map(|t| inside(&mut net, put(*t))).collect();
        for t in args.iter().copied().chain(said.params.iter().chain([&said.ret]).map(|t| put(*t))) {
            net.rely(net.own_put(t));
        }
        // The one here is used like that.
        let mut with = types.to_vec();
        with.extend((0..around).map(|k| mk(Kind::Life(1 + k as u32))));
        with.extend((around..mine.bounds.lives.len()).map(|_| net.fresh()));
        net.need(&mine.bounds, &with);
        for t in mine.params.iter().chain([&mine.ret]) {
            net.show(t.put(&with, mine.bounds.types));
        }
        for (a, b) in params.iter().zip(mine.params) {
            let b = net.norm(b.put(&with, mine.bounds.types));
            net.flow(*a, b, 1);
        }
        if !mine.ret.has(OPAQUE) {
            let (a, b) = (net.norm(mine.ret.put(&with, mine.bounds.types)), inside(&mut net, put(said.ret)));
            net.flow(a, b, 1);
        }
        let wrong = net.wrong();
        if !wrong.is_empty() {
            if odd() {
                eprintln!("{at}: {wrong:?}\n  {params:?} {:?}\n  {:?} {:?}", put(said.ret), mine.params, mine.ret);
            }
            error(at, format!("in `{name}`, `{x}` is said to work for other lifetimes than this does"));
        }
    }
}
/// A type of a closure as others see it.
fn named(t: Ty, ours: &[u32]) -> Ty {
    t.fold(&mut |t| match *t {
        Kind::Life(n) => ours.iter().position(|o| *o == n).map(|i| mk(Kind::Param(LIVES + i as u32, kw::Under))),
        _ => None,
    })
}
/// What a function says of the `impl Trait` that it returns has to be so for what that really is.
fn said_of_hidden(net: &mut Net, f: u32) {
    let s = lives::sig(f);
    let hidden = net.hidden.clone();
    for (n, preds) in s.opaque.iter().enumerate() {
        let Some(t) = hidden.get(n).copied() else { continue };
        for p in preds {
            let p = p.fold(&mut |u| match *u {
                Kind::Opaque(g, k, _) if g == f && k as usize == n => Some(t),
                Kind::Param(i, _) if i >= LIVES && i != u32::MAX => Some(mk(Kind::Life(1 + i - LIVES))),
                _ => None,
            });
            net.prove(p);
        }
    }
    for (t, l) in &s.bounds.outlives {
        if let Kind::Opaque(_, n, _) = **t {
            if let Some(t) = hidden.get(n as usize).copied() {
                let l = net.own_put(*l);
                net.outlives(t, l);
            }
        }
    }
}
/// Lifetimes that a function says nothing of can't depend on each other. What a closure needs of
/// them is for those to see to who make it and call it.
fn net_wrong(c: &mut Check, closure: Option<(u32, Vec<u32>)>, itself: u32, holds: u32) -> bool {
    let wrong = c.net.wrong();
    let Some((id, ours)) = closure else {
        if odd() && !wrong.is_empty() {
            eprintln!("{}: {wrong:?}", c.b.span);
            c.tys.iter().enumerate().for_each(|(i, t)| eprintln!("  _{i} {}: {t}", c.b.vars[i].name.map_or("", |n| n.str())));
            c.net.edges.iter().enumerate().for_each(|(i, e)| eprintln!("  {i} {} -> {e:?}", c.net.own[i]));
        }
        for (a, b, at) in &wrong {
            error(*at, c.why(*a, *b));
        }
        return !wrong.is_empty();
    };
    let outer = 1 + c.net.lives + c.net.types;
    let fine = |n: u32| n < outer || ours.contains(&n);
    let mut found = Found { ret: named(c.tys[0], &ours), all: ours.len(), edges: vec![], once: false };
    let mut bad = false;
    // Those who call it know more of what a type of a trait is worked out from.
    for (a, b, at) in wrong {
        let of = c.net.type_of(a).filter(|t| fine(b) && c.net.all_regions(*t).into_iter().all(fine));
        if let Some(t) = of {
            found.edges.push((named(t, &ours), named(mk(Kind::Life(b)), &ours)));
        } else if fine(a) && fine(b) {
            found.edges.push((named(mk(Kind::Life(a)), &ours), named(mk(Kind::Life(b)), &ours)));
        } else if a == itself && a != 0 && fine(b) {
            found.once = true;
        } else if a == holds && a != 0 {
            error(at, "this is borrowed from what the closure holds, and that is gone after it");
            bad = true;
        } else {
            error(at, "this has to work for any lifetime, but it doesn't");
            bad = true;
        }
    }
    let _ = held(id).found.set(found);
    bad
}

impl<'a, 'b> Check<'a, 'b> {
    fn new(net: &'b mut Net<'a>, around: Around<'b>, b: &'b Body, tys: Vec<Ty>, holds: u32) -> Self {
        Check { around, b, tys, loans: vec![], holds, once: vec![0; b.vars.len()], live: vec![], after: vec![], gone: vec![], bits: vec![], words: 0, net }
    }
}
impl Check<'_, '_> {
    fn why(&self, a: u32, b: u32) -> String {
        let name = |n: u32| {
            let f = self.net.lives;
            if n == 0 {
                "`'static`".to_string()
            } else if n > f && n <= f + self.net.types {
                "a type that this is generic over".to_string()
            } else {
                "a lifetime".to_string()
            }
        };
        match (a, b) {
            (_, 0) => "this has to last forever, but it's only borrowed".into(),
            (a, _) if a > self.net.lives && a <= self.net.lives + self.net.types => "what is in this type may not last as long as it has to here".into(),
            _ => format!("this may not last as long as it has to here: nothing says that {} lasts longer than {}", name(a), name(b)),
        }
    }
    fn count(&mut self) {
        let add = |once: &mut Vec<u8>, l: Loc, n: u8| once[l as usize] = once[l as usize].saturating_add(n);
        for b in &self.b.blocks {
            for (s, _) in &b.steps {
                let call = matches!(s, Step::Call(..));
                uses(s, &mut |v| match v {
                    Val::Move(p) if call && p.path.is_empty() => add(&mut self.once, p.local, 1),
                    Val::Copy(p) | Val::Move(p) => add(&mut self.once, p.local, 2),
                    _ => {}
                });
                match s {
                    Step::Set(p, r) => {
                        if !p.path.is_empty() {
                            add(&mut self.once, p.local, 2);
                        }
                        if let Rv::Ref(_, q) | Rv::Raw(_, q) | Rv::Len(q) | Rv::Discr(q) = r {
                            add(&mut self.once, q.local, 2);
                        }
                    }
                    Step::Call(p, ..) if !p.path.is_empty() => add(&mut self.once, p.local, 2),
                    Step::Bound(_, p) => add(&mut self.once, p.local, 2),
                    _ => {}
                }
            }
        }
    }

    // ---- Types ----

    fn place(&mut self, p: Place) -> Ty {
        let mut t = self.tys[p.local as usize];
        let mut variant = 0;
        for (pj, plain) in p.path {
            let u = match (*pj, *t) {
                (Pj::Variant(v), _) => {
                    variant = v;
                    continue;
                }
                (Pj::Deref, Kind::In(_, r)) => match *r {
                    Kind::Ref(_, x) => Some(x),
                    _ => None,
                },
                (Pj::Deref, Kind::Ptr(_, x)) => Some(x),
                (Pj::Deref, Kind::Adt(a, args)) if a == a_box() => Some(args[0]),
                (Pj::Field(i), Kind::Tuple(l)) => l.get(i as usize).copied(),
                (Pj::Field(i), Kind::Adt(a, args)) => {
                    let f = lives::field_types(a)[variant as usize][i as usize].put(args, adt(a).generics.names.len());
                    Some(self.net.norm(f))
                }
                (Pj::Field(i), Kind::Closure(c, args)) => {
                    let c = held(c);
                    Some(c.held[i as usize].put(args, c.types))
                }
                (Pj::Index(_) | Pj::Nth(_) | Pj::Last(_), Kind::Slice(x) | Kind::Array(x, _)) => Some(x),
                (Pj::Cut(..), Kind::Slice(x) | Kind::Array(x, _)) => Some(match **plain {
                    Kind::Array(_, n) => mk(Kind::Array(x, n)),
                    _ => x.slice(),
                }),
                _ => None,
            };
            variant = 0;
            t = match u {
                Some(u) if !odd() || u.erase() == *plain => u,
                _ => {
                    if odd() {
                        eprintln!("{}: {t} at {pj:?} is {u:?} and not {plain}", self.net.at);
                    }
                    self.net.fill(*plain)
                }
            };
        }
        t
    }
    /// The type of a value. What is known when it's compiled lasts forever.
    fn val(&mut self, v: &Val) -> Option<Ty> {
        match v {
            Val::Copy(p) | Val::Move(p) => Some(self.place(*p)),
            Val::Con(Con::Named(c, args), _) => {
                let args: Vec<Ty> = args.iter().map(|t| self.net.fill(*t)).collect();
                let it = konst(*c);
                let n = it.generics.names.len();
                let mut all = args;
                let lives = match it.owner {
                    Owner::Impl(i) => lives::impl_in(i).bounds.lives.len(),
                    Owner::Trait(t) => trait_(t).generics.lives.len(),
                    Owner::None => 0,
                };
                all.extend((0..lives).map(|_| self.net.fresh()));
                self.net.exist(&all);
                self.net.need(lives::const_bounds(*c), &all);
                for t in lives::relies_impl(it.owner) {
                    self.net.show(t.put(&all, n));
                }
                Some(self.net.show(lives::const_ty(*c).put(&all, n)))
            }
            Val::Con(Con::Static(c), t) => {
                let of = lives::const_ty(*c);
                Some(match **t {
                    Kind::Ptr(m, _) => of.ptr(m),
                    Kind::Ref(m, _) => mk(Kind::In(lives::fixed(), of.refer(m))),
                    _ => return None,
                })
            }
            Val::Con(Con::Kept(b), t) => {
                let t = self.net.fill(*t);
                let Kind::In(_, r) = *t else { return None };
                let Kind::Ref(_, inside) = *r else { return None };
                if inside.has(LIFE) {
                    // What it's made of says for how long that lasts.
                    let mut tys = vec![inside];
                    tys.extend(b.vars[1..].iter().map(|v| self.net.fill(v.ty)));
                    let mut c = Check::new(self.net, self.around, b, tys, 0);
                    c.count();
                    c.types();
                }
                Some(t)
            }
            _ => None,
        }
    }
    fn into(&mut self, v: &Val, to: Ty) {
        if !to.has(LIFE) && !matches!(v, Val::Con(..)) {
            return;
        }
        if let Some(t) = self.val(v) {
            self.net.flow(t, to, 1);
        }
    }
    /// The types of what can be called say with which lifetimes. That can only be seen where they come from.
    fn callable(&mut self, first: usize) {
        let mut open: Vec<Loc> = std::iter::once(0).chain(first..self.tys.len()).filter(|l| *self.tys[*l] == Kind::Error).map(|l| l as Loc).collect();
        while !open.is_empty() {
            let n = open.len();
            self.net.guess = true;
            for b in &self.b.blocks {
                for (s, at) in &b.steps {
                    let (Step::Set(p, _) | Step::Call(p, ..)) = s else { continue };
                    if !p.path.is_empty() || !open.contains(&p.local) {
                        continue;
                    }
                    self.net.at = *at;
                    let mut known = true;
                    self.touches(s, &mut |l, t| known &= t == Touch::Def || !open.contains(&l));
                    let plain = self.b.vars[p.local as usize].ty;
                    if !known {
                        continue;
                    }
                    if let Some(t) = self.made(s, plain) {
                        self.tys[p.local as usize] = self.net.again(t);
                        open.retain(|l| *l != p.local);
                    }
                }
            }
            if open.len() == n {
                let l = open.remove(0) as usize;
                let plain = self.b.vars[l].ty;
                if odd() {
                    eprintln!("{}: nothing says what _{l} {plain} is", self.b.vars[l].span);
                }
                self.ensure(plain);
                self.tys[l] = self.net.guessed(plain);
            }
            self.net.guess = false;
        }
    }
    /// Look at the closures in a type without knowing where they come from.
    fn ensure(&mut self, t: Ty) {
        let mut all = vec![];
        t.walk(&mut |t| if let Kind::Closure(c, _) = *t { all.push(c) });
        for c in all {
            if CLOSED.get(&c).is_none() {
                let holds = CLOSURES.get(c).holds.get().unwrap();
                holds.iter().for_each(|t| self.ensure(*t));
                let held = holds.iter().map(|t| self.net.fill(*t)).collect::<Vec<_>>();
                self.closure(c, &held);
            }
        }
    }
    /// Look at a closure once what it holds is known.
    fn closure(&mut self, c: u32, held: &[Ty]) {
        if CLOSED.get(&c).is_none() {
            let b = &self.around.inner.iter().find(|x| x.0 == c).unwrap().1;
            look(b, self.net.cx, Of::Closure(c, held), self.around);
        }
    }
    /// What is said of the type of a local where it goes: a field, or what is made in the end.
    fn goes(&self, l: Loc, depth: u32) -> Option<Ty> {
        if l == 0 {
            return self.net.made;
        }
        if depth > 20 {
            return None;
        }
        let mine = |v: &Val| matches!(v, Val::Copy(p) | Val::Move(p) if p.local == l && p.path.is_empty());
        self.b.blocks.iter().flat_map(|b| &b.steps).find_map(|(s, _)| match s {
            Step::Set(p, r) if p.path.is_empty() => {
                let to = || self.goes(p.local, depth + 1);
                match r {
                    Rv::Use(v) if mine(v) => to(),
                    // It can be a list there.
                    Rv::Unsize(v, ..) if mine(v) => to(),
                    Rv::Ref(_, q) if q.local == l && q.path.is_empty() => match *to()? {
                        Kind::In(_, r) => match *r {
                            Kind::Ref(_, t) => Some(t),
                            _ => None,
                        },
                        _ => None,
                    },
                    Rv::Agg(kind, _, all) => {
                        let i = all.iter().position(mine)?;
                        match kind {
                            Agg::Adt(a, v) => {
                                let t = lives::field_types(*a)[*v as usize][i];
                                if !t.has(PARAM) {
                                    return Some(t);
                                }
                                let Kind::Adt(_, args) = *to()? else { return None };
                                Some(t.put(args, adt(*a).generics.names.len()))
                            }
                            Agg::Tuple => match *to()? {
                                Kind::Tuple(l) => l.get(i).copied(),
                                _ => None,
                            },
                            Agg::Array => match *to()? {
                                Kind::Array(t, _) | Kind::Slice(t) => Some(t),
                                _ => None,
                            },
                            _ => None,
                        }
                    }
                    _ => None,
                }
            }
            Step::Call(_, Callee::Fn(f, _), all) => {
                let i = all.iter().position(mine)?;
                match as_ctor(*f) {
                    Some((a, v)) => lives::field_types(a)[v as usize].get(i).copied(),
                    None => lives::sig(*f).params.get(i).copied(),
                }
            }
            _ => None,
        })
    }
    /// The type of what a step makes, if that can be seen from it alone.
    fn made(&mut self, s: &Step, plain: Ty) -> Option<Ty> {
        let t = match s {
            Step::Set(to, r) => match r {
                Rv::Use(v) => self.val(v)?,
                Rv::Ref(m, q) => {
                    let t = self.place(*q);
                    mk(Kind::In(self.net.fresh(), t.refer(*m)))
                }
                Rv::Raw(m, q) => self.place(*q).ptr(*m),
                Rv::Unsize(v, ..) => {
                    let t = self.val(v)?;
                    self.net.as_unsized(t, plain)
                }
                Rv::FnPtr(from, _) => {
                    let Kind::Fn(abi, ..) = *plain else { return None };
                    if let (true, Some(t)) = (self.net.ties(*from), self.goes(to.local, 0)) {
                        if t.erase() == plain {
                            return Some(t.fold(&mut |t| match *t {
                                Kind::Param(i, _) if i >= LIVES => Some(self.net.fresh()),
                                _ => (!t.has(LIFE)).then_some(t),
                            }));
                        }
                    }
                    let t = self.net.fill(*from);
                    let (l, r) = self.net.call_as(t, true)?;
                    mk(Kind::Fn(abi, list(&l), r))
                }
                Rv::Agg(Agg::Tuple, _, l) => {
                    let mut all = vec![];
                    for (v, t) in l.iter().zip(if let Kind::Tuple(l) = *plain { l } else { &[] }) {
                        all.push(match self.val(v) {
                            Some(t) => t,
                            None => self.net.fill(*t),
                        });
                    }
                    Ty::tuple(&all)
                }
                Rv::Agg(Agg::Closure(c), _, l) => {
                    let holds = CLOSURES.get(*c).holds.get().unwrap();
                    let mut held = vec![];
                    for (v, t) in l.iter().zip(holds) {
                        held.push(match self.val(v) {
                            Some(t) => t,
                            None => self.net.fill(*t),
                        });
                    }
                    self.closure(*c, &held);
                    self.net.fill(plain)
                }
                Rv::Agg(Agg::Array, _, l) => {
                    let t = self.val(l.first()?)?;
                    let Kind::Array(_, n) = *plain else { return None };
                    mk(Kind::Array(t, n))
                }
                Rv::Agg(Agg::Adt(a, v), _, l) => {
                    let fields = &lives::field_types(*a)[*v as usize];
                    let t = self.net.guessed(plain);
                    let Kind::Adt(_, args) = *t else { return None };
                    // What an argument is can be seen where a field is just that.
                    let mut args = args.to_vec();
                    for (v, f) in l.iter().zip(fields) {
                        if let (Kind::Param(i, _), Some(t)) = (**f, self.val(v)) {
                            args[i as usize] = t;
                        }
                    }
                    mk(Kind::Adt(*a, list(&args)))
                }
                _ => return None,
            },
            Step::Call(_, Callee::Fn(f, targs), vals) => {
                let given: Vec<Option<Ty>> = vals.iter().map(|v| self.val(v)).collect();
                let all = self.net.types_for(*f, targs, &given);
                self.net.call_fn(*f, list(&all), false).1
            }
            Step::Call(_, Callee::Ptr(v, _), _) => {
                let t = self.val(v)?;
                self.net.call(t)?.1
            }
            Step::Call(_, Callee::By(..), vals) => {
                let t = self.val(&vals[0])?;
                self.net.call(t)?.1
            }
            _ => return None,
        };
        if odd() && t.erase() != plain {
            eprintln!("{}: {s:?} makes {t} and not {plain}", self.net.at);
        }
        (t.erase() == plain).then_some(t)
    }
    fn types(&mut self) {
        let b = self.b;
        for (i, bl) in b.blocks.iter().enumerate() {
            for (k, (s, at)) in bl.steps.iter().enumerate() {
                self.net.at = *at;
                match s {
                    Step::Set(p, r) => {
                        let to = self.place(*p);
                        self.set(*p, to, r, (i, k), *at);
                    }
                    Step::Call(p, c, args) => {
                        let to = self.place(*p);
                        let (params, ret, skip) = match c {
                            Callee::Fn(f, targs) => {
                                let given: Vec<Option<Ty>> = args.iter().map(|v| self.val(v)).collect();
                                let targs = self.net.types_for(*f, targs, &given);
                                let (p, r) = self.net.call_fn(*f, list(&targs), false);
                                (p, r, 0)
                            }
                            Callee::Ptr(v, t) => {
                                let t = match self.val(v) {
                                    Some(t) => t,
                                    None => self.net.fill(*t),
                                };
                                let Some((p, r)) = self.net.call(t) else { continue };
                                (p, r, 0)
                            }
                            Callee::By(..) => {
                                let Some(t) = self.val(&args[0]) else { continue };
                                let Some((p, r)) = self.net.call(t) else {
                                    if odd() {
                                        eprintln!("{}: {t} can't be called", at);
                                    }
                                    continue;
                                };
                                (p, r, 1)
                            }
                        };
                        for (v, t) in args[skip..].iter().zip(params) {
                            self.into(v, t);
                        }
                        self.net.flow(ret, to, 1);
                    }
                    _ => {}
                }
            }
        }
    }
    fn set(&mut self, p: Place, to: Ty, r: &Rv, at: (usize, usize), span: Span) {
        match r {
            Rv::Use(v) => self.into(v, to),
            Rv::Ref(m, q) => {
                let t = self.place(*q);
                let Kind::In(life, r) = *to else { return };
                let Kind::Ref(_, inner) = *r else { return };
                self.net.flow(t, inner, if *m { SAME } else { 1 });
                // What is borrowed through a reference can't last longer than that.
                let mut tracked = true;
                let mut behind = false;
                for i in (0..q.path.len()).rev() {
                    if q.path[i].0 == Pj::Deref {
                        let t = self.place(Place { local: q.local, path: &q.path[..i] });
                        match *t {
                            Kind::In(l, r) => {
                                self.net.edge(l, life);
                                // What a closure holds is gone after its only call, unlike what is behind a reference in it.
                                if i == 0 && q.local == 1 && self.holds != 0 && !behind {
                                    self.net.edge(mk(Kind::Life(self.holds)), life);
                                }
                                behind = true;
                                if matches!(*r, Kind::Ref(false, _)) {
                                    tracked = false;
                                    break;
                                }
                            }
                            Kind::Ptr(..) => {
                                tracked = false;
                                break;
                            }
                            _ => {}
                        }
                    }
                }
                if tracked {
                    let waits = (*m && p.path.is_empty() && self.b.vars[p.local as usize].name.is_none() && self.once[p.local as usize] == 1).then_some(p.local);
                    let life = self.net.number(life);
                    // Each borrow has a lifetime of its own.
                    let own = self.net.fresh();
                    let own = self.net.number(own);
                    self.net.edge_n(own, life);
                    self.loans.push(Loan { place: *q, mutable: *m, waits, life: own, at, span });
                }
            }
            Rv::Raw(m, q) => {
                let t = self.place(*q);
                if let Kind::Ptr(_, inner) = *to {
                    self.net.flow(t, inner, if *m { SAME } else { 1 });
                }
            }
            Rv::Cast(v, from, _) => {
                if let Some(t) = self.val(v) {
                    match (*t, *to) {
                        (Kind::In(_, r), Kind::Ptr(m, y)) => {
                            if let Kind::Ref(_, x) = *r {
                                if x.erase() == y.erase() {
                                    self.net.flow(x, y, if m { SAME } else { 1 });
                                }
                            }
                        }
                        _ if *from == to.erase() => self.net.flow(t, to, 1),
                        _ => {}
                    }
                }
            }
            Rv::Unsize(v, ..) => {
                if let Some(t) = self.val(v) {
                    self.net.unsize(t, to, 1);
                }
            }
            Rv::FnPtr(from, _) => {
                let t = self.net.fill(*from);
                let Kind::Fn(_, l, r) = *to else { return };
                let to = self.net.choose(&[l, &[r]].concat(), true);
                let Some((params, ret)) = self.net.call(t) else { return };
                to.iter().zip(params).for_each(|(a, p)| self.net.flow(*a, p, 1));
                self.net.flow(ret, to[l.len()], 1);
            }
            Rv::Agg(kind, _, vals) => match (kind, *to) {
                (Agg::Tuple, Kind::Tuple(l)) => vals.iter().zip(l).for_each(|(v, t)| self.into(v, *t)),
                (Agg::Array, Kind::Array(t, _)) => vals.iter().for_each(|v| self.into(v, t)),
                (Agg::Adt(a, v), Kind::Adt(_, args)) => {
                    let n = adt(*a).generics.names.len();
                    self.net.need(lives::adt_bounds(*a), args);
                    for (x, t) in vals.iter().zip(&lives::field_types(*a)[*v as usize]) {
                        let t = self.net.norm(t.put(args, n));
                        self.into(x, t);
                    }
                }
                (Agg::Closure(_), Kind::Closure(c, args)) => {
                    let c = held(c);
                    vals.iter().zip(&c.held).for_each(|(v, t)| self.into(v, t.put(args, c.types)));
                }
                _ => {}
            },
            Rv::Repeat(v, _) => {
                if let Kind::Array(t, _) = *to {
                    self.into(v, t);
                }
            }
            _ => {}
        }
    }

    // ---- Until when something is needed ----

    /// The lifetimes that a value looks at when it's dropped.
    fn dropped(&mut self, t: Ty, seen: &mut Vec<Ty>, out: &mut Vec<u32>) {
        if !t.has(LIFE) && !matches!(*t, Kind::Closure(..)) || seen.contains(&t) {
            return;
        }
        seen.push(t);
        let add = |s: &mut Self, t: Ty, out: &mut Vec<u32>| s.net.regions(t, &mut |_, n| out.push(n));
        match *t {
            Kind::In(_, r) if matches!(*r, Kind::Ref(..)) => {}
            Kind::In(..) | Kind::Opaque(..) | Kind::Proj(..) => add(self, t, out),
            Kind::Tuple(l) => l.iter().for_each(|t| self.dropped(*t, seen, out)),
            Kind::Slice(x) | Kind::Array(x, _) => self.dropped(x, seen, out),
            Kind::Closure(c, args) => {
                let c = held(c);
                c.held.iter().for_each(|t| self.dropped(t.put(args, c.types), seen, out));
            }
            Kind::Adt(a, args) => {
                let it = adt(a);
                let n = it.generics.names.len();
                if it.lang.is_some_and(|l| l.str() == "manually_drop") {
                    return;
                }
                if a == a_box() {
                    return self.dropped(args[0], seen, out);
                }
                if let Some(i) = impls_for(t_drop(), Head::Adt(a)).next() {
                    // `unsafe impl Drop` promises that it does nothing with the types but drop them.
                    if !impl_(i).ast.is_unsafe {
                        return add(self, t, out);
                    }
                    args[n..].iter().for_each(|l| add(self, *l, out));
                    args[..n].iter().for_each(|t| self.dropped(*t, seen, out));
                }
                for f in lives::field_types(a).iter().flatten() {
                    let f = self.net.norm(f.put(args, n));
                    self.dropped(f, seen, out);
                }
            }
            _ => {}
        }
    }
    /// For each local that this uses, needs only to drop, or gives a value.
    fn touches(&self, s: &Step, f: &mut dyn FnMut(Loc, Touch)) {
        uses(s, &mut |v| if let Val::Copy(p) | Val::Move(p) = v { f(p.local, Touch::Use) });
        match s {
            Step::Set(_, Rv::Ref(_, q) | Rv::Raw(_, q) | Rv::Len(q) | Rv::Discr(q)) => f(q.local, Touch::Use),
            Step::Bound(_, p) => f(p.local, Touch::Use),
            Step::Drop(p) => f(p.local, Touch::Drop),
            Step::Dead(l) => f(*l, Touch::Def),
            _ => {}
        }
        if let Step::Set(p, _) | Step::Call(p, ..) = s {
            if p.path.is_empty() {
                f(p.local, Touch::Def);
            } else if p.path.iter().any(|x| x.0 == Pj::Deref) {
                f(p.local, Touch::Use);
            }
        }
    }
    /// What is needed before a step, from what is needed after it.
    fn before(&self, s: &Step, live: &mut [u64]) {
        let mut on = [NONE; 8];
        let mut more = vec![];
        let mut n = 0;
        self.touches(s, &mut |l, t| {
            let b = self.bits[l as usize];
            if b == NONE {
                return;
            }
            match t {
                Touch::Def => {
                    live[b as usize / 64] &= !(3 << (b % 64));
                }
                Touch::Use | Touch::Drop => {
                    let b = b + (t == Touch::Drop) as u32;
                    if n < 8 {
                        on[n] = b;
                        n += 1;
                    } else {
                        more.push(b);
                    }
                }
            }
        });
        for b in on[..n].iter().chain(&more) {
            live[*b as usize / 64] |= 1 << (b % 64);
        }
    }
    fn liveness(&mut self) {
        let n = self.b.blocks.len();
        let mut k = 0;
        self.bits = self.tys.iter().map(|t| {
            if !t.has(LIFE) && !matches!(**t, Kind::Closure(..)) {
                return NONE;
            }
            k += 2;
            k - 2
        }).collect();
        self.words = (k as usize).div_ceil(64);
        self.after = vec![vec![0; self.words]; n];
        self.live = vec![None; n];
        let mut into: Vec<Vec<u32>> = vec![vec![]; n];
        for (i, b) in self.b.blocks.iter().enumerate() {
            b.end.each(|t| into[t as usize].push(i as u32));
        }
        let mut todo: Vec<u32> = (0..n as u32).collect();
        let mut queued = vec![true; n];
        while let Some(i) = todo.pop() {
            queued[i as usize] = false;
            let live = self.at_start(i as usize);
            for p in &into[i as usize] {
                let mut new = false;
                for (a, b) in self.after[*p as usize].iter_mut().zip(&live) {
                    new |= *b & !*a != 0;
                    *a |= b;
                }
                if new && !std::mem::replace(&mut queued[*p as usize], true) {
                    todo.push(*p);
                }
            }
        }
    }
    /// Whether locals still have a value after a step.
    fn moved(&self, s: &Step, gone: &mut [u64]) {
        let mut put = |l: Loc, is: bool| {
            let b = self.bits[l as usize];
            if b != NONE {
                let (w, m) = ((b + 1) as usize / 64, 1 << ((b + 1) % 64));
                gone[w] = if is { gone[w] | m } else { gone[w] & !m };
            }
        };
        uses(s, &mut |v| if let Val::Move(p) = v { if p.path.is_empty() { put(p.local, true) } });
        match s {
            Step::Set(p, _) | Step::Call(p, ..) => put(p.local, false),
            Step::Dead(l) => put(*l, true),
            Step::Drop(p) if p.path.is_empty() => put(p.local, true),
            _ => {}
        }
    }
    fn find_gone(&mut self) {
        let n = self.b.blocks.len();
        let mut all: Vec<Option<Vec<u64>>> = vec![None; n];
        let mut first = vec![!0; self.words];
        for l in 1..=self.b.params {
            let b = self.bits[l];
            if b != NONE {
                first[(b + 1) as usize / 64] &= !(1 << ((b + 1) % 64));
            }
        }
        all[0] = Some(first);
        let mut todo = vec![0u32];
        while let Some(i) = todo.pop() {
            let mut gone = all[i as usize].clone().unwrap();
            self.b.blocks[i as usize].steps.iter().for_each(|s| self.moved(&s.0, &mut gone));
            self.b.blocks[i as usize].end.each(|t| match &mut all[t as usize] {
                Some(old) => {
                    let mut new = false;
                    for (a, b) in old.iter_mut().zip(&gone) {
                        new |= *a & !*b != 0;
                        *a &= b;
                    }
                    if new && !todo.contains(&t) {
                        todo.push(t);
                    }
                }
                e => {
                    *e = Some(gone.clone());
                    todo.push(t);
                }
            });
        }
        self.gone = all.into_iter().map(|g| g.unwrap_or(vec![!0; self.words])).collect();
    }
    fn at_end(&self, i: usize) -> Vec<u64> {
        let mut live = self.after[i].clone();
        let b = &self.b.blocks[i];
        let used = match b.end {
            End::Switch(Val::Copy(p) | Val::Move(p), ..) => p.local,
            End::Return => 0,
            _ => return live,
        };
        let b = self.bits[used as usize];
        if b != NONE {
            live[b as usize / 64] |= 1 << (b % 64);
        }
        live
    }
    fn at_start(&self, i: usize) -> Vec<u64> {
        let mut live = self.at_end(i);
        for (s, _) in self.b.blocks[i].steps.iter().rev() {
            self.before(s, &mut live);
        }
        live
    }
    /// What is needed before each step of a block, and before its end.
    fn all_live(&mut self, i: usize) {
        if self.live[i].is_none() {
            let mut live = self.at_end(i);
            let mut all = vec![live.clone()];
            for (s, _) in self.b.blocks[i].steps.iter().rev() {
                self.before(s, &mut live);
                all.push(live.clone());
            }
            all.reverse();
            let mut gone = self.gone[i].clone();
            for (k, live) in all.iter_mut().enumerate() {
                live.iter_mut().zip(&gone).for_each(|(l, g)| *l &= !(g & DROPS));
                if let Some((s, _)) = self.b.blocks[i].steps.get(k) {
                    self.moved(s, &mut gone);
                }
            }
            self.live[i] = Some(all);
        }
    }

    // ---- Borrows ----

    fn borrows(&mut self) {
        if self.loans.is_empty() {
            return;
        }
        self.liveness();
        self.find_gone();
        // Which locals have each lifetime in them.
        let mut with: Vec<Vec<u32>> = vec![vec![]; self.net.edges.len()];
        for l in 0..self.tys.len() {
            let b = self.bits[l];
            if b == NONE {
                continue;
            }
            let t = self.tys[l];
            self.net.regions(t, &mut |_, n| with[n as usize].push(b));
            let mut out = vec![];
            self.dropped(t, &mut vec![], &mut out);
            out.into_iter().for_each(|n| with[n as usize].push(b + 1));
        }
        let loans = std::mem::take(&mut self.loans);
        for l in &loans {
            self.loan(l, &with, &loans);
        }
    }
    fn loan(&mut self, l: &Loan, with: &[Vec<u32>], all: &[Loan]) {
        let mut needs = vec![0u64; self.words];
        let mut forever = false;
        for (n, _) in self.net.reach(l.life) {
            forever |= self.net.own[n as usize];
            if let Some(w) = with.get(n as usize) {
                w.iter().for_each(|b| needs[*b as usize / 64] |= 1 << (b % 64));
            }
        }
        let b = self.b;
        // Once it isn't waiting any more, that is so for the rest of the way.
        let mut seen = vec![[false; 2]; b.blocks.len()];
        let mut todo = vec![(l.at.0, l.at.1 + 1, l.waits.is_some())];
        'next: while let Some((i, from, mut waits)) = todo.pop() {
            self.all_live(i);
            let steps = &b.blocks[i].steps;
            for k in from..=steps.len() {
                let needed = forever || self.live[i].as_ref().unwrap()[k].iter().zip(&needs).any(|(a, b)| a & b != 0);
                if !needed {
                    continue 'next;
                }
                let Some((s, at)) = steps.get(k) else { break };
                let mut bad = None;
                self.does(s, &mut |p, reach, does| {
                    if bad.is_none() && self.clash(l, waits, p, reach, does) {
                        bad = Some((p, does));
                    }
                });
                // The call that a borrow waited for.
                if let (None, Step::Call(_, _, args)) = (bad, s) {
                    for v in args.iter() {
                        if let Val::Move(p) = v {
                            waits &= l.waits != Some(p.local);
                            if let Some(o) = all.iter().find(|o| o.waits == Some(p.local) && p.path.is_empty() && !std::ptr::eq(*o, l)) {
                                if self.overlap(l.place, o.place, Reach::Deep) {
                                    bad = Some((o.place, Does::Borrow(true)));
                                }
                            }
                        }
                    }
                }
                if let Some((p, does)) = bad {
                    if odd() {
                        let live = &self.live[i].as_ref().unwrap()[k];
                        for v in 0..self.tys.len() {
                            let b = self.bits[v];
                            for (d, how) in [(0, "used"), (1, "dropped")] {
                                if b != NONE && live[b as usize / 64] >> ((b + d) % 64) & 1 == 1 && needs[b as usize / 64] >> ((b + d) % 64) & 1 == 1 {
                                    eprintln!("{at}: _{v} {} of {} is {how} later (needed forever: {forever}, loan {} in block {i})", self.b.vars[v].name.map_or("", |n| n.str()), self.tys[v], l.life);
                                }
                            }
                        }
                    }
                    return self.say(l, p, does, *at);
                }
                if let Step::Set(p, _) | Step::Call(p, ..) = s {
                    if l.place.starts_with(*p) {
                        continue 'next;
                    }
                }
                if matches!(s, Step::Dead(d) if *d == l.place.local) {
                    continue 'next;
                }
            }
            match b.blocks[i].end {
                End::Switch(Val::Copy(p) | Val::Move(p), ..) => {
                    if self.clash(l, waits, p, Reach::Deep, Does::Read) {
                        return self.say(l, p, Does::Read, b.blocks[i].span);
                    }
                }
                End::Return => {
                    let p = Place::of(l.place.local);
                    if l.place.path.iter().all(|x| x.0 != Pj::Deref) && !b.stay.contains(&l.place.local) {
                        return self.say(l, p, Does::End, l.span);
                    }
                }
                _ => {}
            }
            b.blocks[i].end.each(|t| {
                if !std::mem::replace(&mut seen[t as usize][waits as usize], true) {
                    todo.push((t as usize, 0, waits));
                }
            });
        }
    }
    /// What a step does with places, in order.
    fn does(&self, s: &Step, f: &mut dyn FnMut(Place, Reach, Does)) {
        uses(s, &mut |v| match v {
            Val::Copy(p) => f(*p, Reach::Deep, Does::Read),
            Val::Move(p) => f(*p, Reach::Deep, Does::Move),
            _ => {}
        });
        match s {
            Step::Set(p, r) => {
                match r {
                    Rv::Ref(m, q) => {
                        let waits = *m && p.path.is_empty() && self.b.vars[p.local as usize].name.is_none() && self.once[p.local as usize] == 1;
                        f(*q, Reach::Deep, Does::Borrow(*m && !waits));
                    }
                    Rv::Raw(m, q) => f(*q, Reach::Deep, Does::Borrow(*m)),
                    Rv::Len(q) | Rv::Discr(q) => f(*q, Reach::Shallow, Does::Read),
                    _ => {}
                }
                f(*p, Reach::Shallow, Does::Assign);
            }
            Step::Call(p, ..) => f(*p, Reach::Shallow, Does::Assign),
            Step::Drop(p) => f(*p, Reach::Drop, Does::Drop),
            Step::Free(p) => f(*p, Reach::Shallow, Does::End),
            Step::Dead(l) => f(Place::of(*l), Reach::Shallow, Does::End),
            Step::Bound(_, p) => f(*p, Reach::Shallow, Does::Read),
        }
    }
    fn clash(&self, l: &Loan, waits: bool, p: Place, reach: Reach, does: Does) -> bool {
        // Until the call that it's for, others can still look at what is borrowed.
        if p.local != l.place.local || (!l.mutable || waits) && matches!(does, Does::Read | Does::Borrow(false)) {
            return false;
        }
        self.overlap(l.place, p, reach)
    }
    /// Whether doing something with a place, as far as that reaches, does it with what is borrowed.
    fn overlap(&self, lent: Place, p: Place, reach: Reach) -> bool {
        if lent.local != p.local {
            return false;
        }
        let ty = |i: usize| if i == 0 { self.b.vars[lent.local as usize].ty } else { lent.path[i - 1].1 };
        for (i, (a, _)) in lent.path.iter().enumerate() {
            let Some((b, _)) = p.path.get(i) else {
                // The borrowed place is further inside.
                match (*a, *ty(i)) {
                    (Pj::Deref, _) if reach == Reach::Shallow => return false,
                    (Pj::Deref, Kind::Ref(false, _) | Kind::Ptr(..)) => return false,
                    (Pj::Deref, Kind::Ref(true, _)) if reach == Reach::Drop => return false,
                    _ => continue,
                }
            };
            match (*a, *b) {
                (a, b) if a == b => {}
                (Pj::Field(_), Pj::Field(_)) => {
                    let t = if let Some((Pj::Variant(_), _)) = i.checked_sub(1).map(|i| lent.path[i]) { return false } else { ty(i) };
                    if !matches!(*t, Kind::Adt(a, _) if adt(a).shape == Shape::Union) {
                        return false;
                    }
                    return true;
                }
                (Pj::Variant(_), Pj::Variant(_)) => return false,
                (Pj::Nth(_), Pj::Nth(_)) | (Pj::Last(_), Pj::Last(_)) => return false,
                (Pj::Nth(n), Pj::Cut(from, _)) | (Pj::Cut(from, _), Pj::Nth(n)) if n < from => return false,
                (Pj::Last(n), Pj::Cut(_, to)) | (Pj::Cut(_, to), Pj::Last(n)) if n <= to => return false,
                (Pj::Cut(..), _) | (_, Pj::Cut(..)) => return true,
                _ => {}
            }
        }
        true
    }
    fn say(&self, l: &Loan, p: Place, does: Does, at: Span) {
        let var = &self.b.vars[l.place.local as usize];
        let name = var.name.map_or("this value".to_string(), |n| format!("`{n}`"));
        let how = if l.mutable { "borrowed to be changed" } else { "borrowed" };
        let _ = p;
        let what = match does {
            Does::End | Does::Drop if var.name.is_none() => return error(l.span, "what is borrowed here is gone at the end of the statement, but it's still needed after that: keep it in a variable"),
            Does::End | Does::Drop => return error(l.span, format!("{name} doesn't last as long as this borrow of it is needed")),
            Does::Read => "looked at",
            Does::Write | Does::Assign => "changed",
            Does::Move => "given away",
            Does::Borrow(true) => "borrowed to be changed",
            Does::Borrow(false) => "borrowed",
        };
        error(at, format!("{name} can't be {what} here, because it's {how} at {} and that is needed later", l.span));
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Touch {
    Use,
    Drop,
    Def,
}
