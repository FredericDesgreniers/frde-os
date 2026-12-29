//! How what is borrowed flows between types that have lifetimes.
//!
//! An edge from one lifetime to another says that what is borrowed for the first can be found in
//! what has the second, so that the first has to last at least as long. Lifetimes that a function
//! is generic over are `own`: nothing may flow between them unless it says so.
use crate::{
    defs::{a_box, adt, impl_, owner_of_type_in, t_clone, t_copy, t_fn, t_fn_mut, t_fn_once, trait_, Pred},
    infer::*,
    lives::*,
    ty::*,
    util::*,
};

pub struct Net<'a> {
    pub cx: &'a mut Infer,
    /// What is known here, with lifetimes.
    pub env: Vec<Pred>,
    /// For each lifetime, where it flows to.
    pub edges: Vec<Vec<(u32, Span)>>,
    /// Those that nothing is known of but what is in `known`. They last until the end.
    pub own: Vec<bool>,
    /// Those that stand for any, by which something is checked that has to hold for all. What was
    /// there before one of them can't depend on it.
    all: Vec<bool>,
    pub known: Vec<(u32, u32)>,
    /// Types of traits that aren't known here. Each has a lifetime that stands for it, and lasts at least as long as
    /// all these do, which it's worked out from.
    projected: Vec<(Ty, u32, Vec<u32>)>,
    /// Types of traits with lifetimes in them that are still to be found out, and what they have to last as long as.
    later: Vec<(Ty, u32, Span)>,
    /// How many lifetimes the function has. Behind them is one for each type that it's generic over,
    /// which stands for all in that type.
    pub lives: u32,
    pub types: u32,
    pub at: Span,
    /// What can be called takes any lifetimes where nothing is known of it. Otherwise it takes
    /// what `fill` puts there.
    pub guess: bool,
    /// The type of what is made in the end. It can say more of something that can be called than a guess.
    pub made: Option<Ty>,
    any: Map<u32, u32>,
    depth: u32,
    /// The function whose `impl Trait` this makes, and what that really is.
    pub hides: Option<u32>,
    pub hidden: Vec<Ty>,
}

/// What a closure does with lifetimes, seen from outside.
pub struct ClosureIn {
    pub types: usize,
    /// How many are in what it holds. Those of its parameters and result have numbers after that.
    pub lives: usize,
    pub held: Vec<Ty>,
    pub params: Vec<Ty>,
    /// Known once its body was looked at.
    pub found: std::sync::OnceLock<Found>,
}
pub struct Found {
    pub ret: Ty,
    pub all: usize,
    pub edges: Vec<(Ty, Ty)>,
    /// It returns something borrowed from itself, so it can only be called once.
    pub once: bool,
}
impl ClosureIn {
    /// Whether this is a lifetime in what it takes or returns.
    fn own(&self, t: Ty) -> bool {
        matches!(*t, Kind::Param(i, _) if i != u32::MAX && i >= LIVES + self.lives as u32)
    }
}
impl Found {
    /// All that this says is that something it takes is what it returns.
    fn returned(&self, c: &ClosureIn, (a, b): &(Ty, Ty)) -> bool {
        let ret = |t: Ty| {
            let mut is = false;
            self.ret.walk(&mut |u| is |= u == t);
            is
        };
        c.own(*a) && c.own(*b) && ret(*b) && !ret(*a) && self.edges.iter().filter(|e| e.1 == *b || e.0 == *b).count() == 1
    }
}
pub static CLOSED: Memo<u32, &'static ClosureIn> = Memo::new();

/// The lifetimes that can be any in what is said by these, but not further inside.
fn anys(l: &[Ty], out: &mut Vec<Ty>) {
    for t in l.iter().filter(|t| t.has(LIFE)) {
        match **t {
            Kind::Life(n) if n >= ANY => {
                if !out.contains(t) {
                    out.push(*t)
                }
            }
            Kind::Fn(..) | Kind::Dyn(_) => {}
            _ => anys(&t.parts(), out),
        }
    }
}
fn is_call(t: u32) -> bool {
    t == t_fn() || t == t_fn_mut() || t == t_fn_once()
}
pub fn held(c: u32) -> &'static ClosureIn {
    CLOSED.get(&c).expect("closures are looked at before what they are in")
}

const CO: u8 = 1;
const CONTRA: u8 = 2;
pub const SAME: u8 = 3;
/// For each type and lifetime that a struct is generic over, whether something that lasts longer
/// can be used in its place (`CO`), or something shorter (`CONTRA`), or neither.
fn varies(a: u32) -> &'static [u8] {
    static ALL: Memo<u32, &'static [u8]> = Memo::new();
    if let Some(v) = ALL.get(&a) {
        return v;
    }
    fn look(t: Ty, v: u8, n: usize, out: &mut [u8], of: &mut Map<u32, Vec<u8>>, new: &mut Vec<u32>) {
        let both = |w: u8| match w {
            0 => 0,
            SAME => SAME,
            CONTRA => v >> 1 & 1 | (v & 1) << 1,
            _ => v,
        };
        match *t {
            Kind::Param(u32::MAX, _) => {}
            Kind::Param(i, _) if i >= LIVES => out[n + (i - LIVES) as usize] |= v,
            Kind::Param(i, _) => out[i as usize] |= v,
            Kind::In(l, x) => {
                look(l, v, n, out, of, new);
                look(x, v, n, out, of, new);
            }
            Kind::Ref(true, x) | Kind::Ptr(true, x) if !matches!(*x, Kind::In(_, d) if matches!(*d, Kind::Dyn(_))) => look(x, both(SAME), n, out, of, new),
            Kind::Fn(_, l, r) => {
                l.iter().for_each(|x| look(*x, both(CONTRA), n, out, of, new));
                look(r, v, n, out, of, new);
            }
            Kind::Adt(b, l) => {
                let how = of.entry(b).or_insert_with(|| {
                    new.push(b);
                    vec![0; l.len()]
                }).clone();
                l.iter().zip(how).for_each(|(x, w)| if w != 0 { look(*x, both(w), n, out, of, new) });
            }
            Kind::Dyn(_) | Kind::Proj(..) | Kind::Opaque(..) | Kind::Closure(..) | Kind::FnDef(..) => t.parts().iter().for_each(|x| look(*x, SAME, n, out, of, new)),
            _ => t.parts().iter().for_each(|x| look(*x, v, n, out, of, new)),
        }
    }
    let count = |a: u32| adt(a).generics.names.len() + adt_lives(a);
    let mut of: Map<u32, Vec<u8>> = Map::default();
    of.insert(a, vec![0; count(a)]);
    let mut all = vec![a];
    loop {
        let mut changed = false;
        let mut i = 0;
        while i < all.len() {
            let b = all[i];
            let mut out = of[&b].clone();
            let n = adt(b).generics.names.len();
            match adt(b).lang.map_or("", |l| l.str()) {
                "unsafe_cell" => out[0] = SAME,
                "phantom" => out[0] = CO,
                _ => {
                    let mut new = vec![];
                    for t in field_types(b).iter().flatten() {
                        look(*t, CO, n, &mut out, &mut of, &mut new);
                    }
                    changed |= !new.is_empty();
                    all.extend(new);
                }
            }
            if of[&b] != out {
                of.insert(b, out);
                changed = true;
            }
            i += 1;
        }
        if !changed {
            break;
        }
    }
    for (b, v) in of {
        ALL.put(b, keep_all(v));
    }
    ALL.get(&a).unwrap()
}

impl<'a> Net<'a> {
    /// For something that is generic, inside of which its lifetimes are its own.
    pub fn new(cx: &'a mut Infer, b: Option<&Bounds>, at: Span) -> Net<'a> {
        let (lives, types) = b.map_or((0, 0), |b| (b.lives.len(), b.types));
        let n = 1 + lives + types;
        let mut me = Net {
            cx, env: vec![], edges: vec![vec![]; n], own: vec![true; n], all: vec![false; n], known: vec![], projected: vec![], later: vec![], lives: lives as u32, types: types as u32,
            at, guess: false, made: None, any: Map::default(), depth: 0, hides: None, hidden: vec![],
        };
        if let Some(b) = b {
            for p in &b.preds {
                let p = me.inside(*p);
                me.assume(p);
            }
            // Their types can be those of traits, so that is only known now.
            for i in 0..me.env.len() {
                let p = me.env[i];
                if let Pred::Trait(t, args) = p {
                    let g = &trait_(t).generics;
                    for (a, l) in &trait_bounds(t).outlives {
                        me.know(a.put(args, g.names.len()), l.put(args, g.names.len()));
                    }
                }
            }
            for (a, l) in &b.outlives {
                let (a, l) = (me.own_put(*a), me.own_put(*l));
                me.know(a, l);
            }
        }
        me
    }
    /// What is known, also with the types of traits in it worked out: `F: Fn(Self::Item)` in an impl that says what `Item` is.
    pub fn settle(&mut self) {
        for i in 0..self.env.len() {
            let p = self.env[i];
            let mut open = false;
            p.each(&mut |t| open |= t.has(PROJ));
            if open {
                let p = match p {
                    Pred::Trait(t, l) => Pred::Trait(t, self.norm_all(l)),
                    Pred::Proj(t, n, l, ty) => Pred::Proj(t, n, self.norm_all(l), self.norm(ty)),
                };
                // Before the others, because it's looked for like that.
                if !self.env.contains(&p) {
                    self.env[i] = p;
                }
            }
        }
    }
    fn norm_all(&mut self, l: Tys) -> Tys {
        list(&l.iter().map(|t| self.norm(*t)).collect::<Vec<_>>())
    }
    fn assume(&mut self, p: Pred) {
        if self.env.contains(&p) {
            return;
        }
        self.env.push(p);
        if let Pred::Trait(t, args) = p {
            for s in supers(t) {
                let n = trait_(t).generics.names.len();
                self.assume(put_pred(*s, args, n));
            }
        }
    }
    /// The declaration's own lifetimes, as they are inside of it.
    pub fn own_put(&self, t: Ty) -> Ty {
        t.fold(&mut |t| match *t {
            Kind::Param(i, _) if i >= LIVES && i != u32::MAX => Some(mk(Kind::Life(1 + i - LIVES))),
            _ => (!t.has(LIFE)).then_some(t),
        })
    }
    fn inside(&self, p: Pred) -> Pred {
        p.fold(&mut |t| Some(self.own_put(t)))
    }

    // ---- Lifetimes ----

    pub fn fresh(&mut self) -> Ty {
        self.edges.push(vec![]);
        self.own.push(false);
        self.all.push(false);
        mk(Kind::Life(self.edges.len() as u32 - 1))
    }
    pub fn fresh_own(&mut self) -> Ty {
        let t = self.fresh();
        *self.own.last_mut().unwrap() = true;
        t
    }
    fn fresh_all(&mut self) -> Ty {
        let t = self.fresh_own();
        *self.all.last_mut().unwrap() = true;
        t
    }
    pub fn number(&mut self, l: Ty) -> u32 {
        match *l {
            Kind::Life(n) if n < ANY => n,
            Kind::Life(n) => match self.any.get(&n) {
                Some(m) => *m,
                None => {
                    let Kind::Life(m) = *self.fresh_all() else { unreachable!() };
                    self.any.insert(n, m);
                    m
                }
            },
            Kind::Param(i, _) if i >= LIVES => 1 + i - LIVES,
            _ => 0,
        }
    }
    pub fn edge(&mut self, a: Ty, b: Ty) {
        let (a, b) = (self.number(a), self.number(b));
        self.edge_n(a, b);
    }
    pub fn edge_n(&mut self, a: u32, b: u32) {
        // What lasts forever fits everywhere.
        if a != b && a != 0 && !self.edges[a as usize].iter().any(|e| e.0 == b) {
            self.edges[a as usize].push((b, self.at));
        }
    }
    /// All lifetimes in a type. A type that is only a name here has one that stands for what is in it.
    pub fn regions(&mut self, t: Ty, f: &mut dyn FnMut(&mut Self, u32)) {
        self.regions_but(t, true, f)
    }
    /// The same, with or without those that types of traits are worked out from.
    fn regions_but(&mut self, t: Ty, all: bool, f: &mut dyn FnMut(&mut Self, u32)) {
        if !t.has(LIFE | PARAM) && !matches!(*t, Kind::Closure(..)) {
            return t.parts().iter().filter(|t| holds_closure(**t)).for_each(|t| self.regions_but(*t, all, f));
        }
        match *t {
            Kind::Life(n) if n >= ANY => {}
            Kind::Life(n) => f(self, n),
            Kind::Param(i, _) if i < self.types => f(self, 1 + self.lives + i),
            // How many there are is only a number.
            Kind::Array(x, _) => self.regions_but(x, all, f),
            Kind::Proj(..) if !all => {}
            Kind::Closure(c, args) => {
                let c = held(c);
                c.held.iter().for_each(|h| self.regions_but(h.put(args, c.types), all, f));
            }
            _ => t.parts().iter().for_each(|t| self.regions_but(*t, all, f)),
        }
    }
    pub fn all_regions(&mut self, t: Ty) -> Vec<u32> {
        let mut out = vec![];
        self.regions(t, &mut |_, n| if !out.contains(&n) { out.push(n) });
        out
    }
    /// Everything in `t` has to last as long as `l`.
    pub fn outlives(&mut self, t: Ty, l: Ty) {
        if t.is_life() {
            return self.edge(t, l);
        }
        if self.said_to_last(t, l) {
            return;
        }
        let l = self.number(l);
        for p in self.projected(t) {
            match self.stands_for(p) {
                Some(n) => self.edge_n(n, l),
                None if self.all_regions(p).iter().any(|n| self.all[*n as usize]) => self.parts_outlive(p, l),
                None => self.later.push((p, l, self.at)),
            }
        }
        self.regions_but(t, false, &mut |s, n| s.edge_n(n, l));
    }
    /// The type of a trait lasts as long as all that it's worked out from.
    fn parts_outlive(&mut self, p: Ty, l: u32) {
        let l = mk(Kind::Life(l));
        p.parts().iter().for_each(|t| self.outlives(*t, l));
    }
    /// Once all is known of how lifetimes flow: one that is the same as one that was there before is that one, and then
    /// what is said of a type with that one goes for this one too.
    pub fn resolve(&mut self) {
        while let Some((p, l, at)) = self.later.pop() {
            let was = std::mem::replace(&mut self.at, at);
            let same: Vec<(u32, Option<u32>)> = self.all_regions(p).into_iter().map(|n| (n, self.same_own(n))).collect();
            if same.iter().all(|s| s.1.is_some()) {
                let t = p.fold(&mut |t| match *t {
                    Kind::Life(n) => same.iter().find(|s| s.0 == n).map(|s| mk(Kind::Life(s.1.unwrap()))),
                    _ => (!t.has(LIFE)).then_some(t),
                });
                self.outlives(t, mk(Kind::Life(l)));
            } else {
                self.parts_outlive(p, l);
            }
            self.at = was;
        }
    }
    /// The lifetime of those that are there from the start that has to be the same as this one.
    fn same_own(&self, n: u32) -> Option<u32> {
        let fine = |n: u32| self.own[n as usize] && !self.all[n as usize];
        if fine(n) {
            return Some(n);
        }
        self.reach(n).into_iter().map(|x| x.0).find(|o| fine(*o) && self.reach(*o).iter().any(|x| x.0 == n))
    }
    /// The lifetime that stands for a type of a trait, if it's worked out from what is known here.
    fn stands_for(&mut self, t: Ty) -> Option<u32> {
        if let Some(p) = self.projected.iter().find(|p| p.0 == t) {
            return Some(p.1);
        }
        // What stands for any lifetime was made later than what is here, so that has to stay in sight.
        if self.all_regions(t).iter().any(|n| !self.own[*n as usize] || self.all[*n as usize]) {
            return None;
        }
        let mut from = vec![];
        for t in t.parts() {
            for p in self.projected(t) {
                from.extend(self.stands_for(p));
            }
            self.regions_but(t, false, &mut |_, n| from.push(n));
        }
        let new = self.fresh_own();
        let new = self.number(new);
        self.projected.push((t, new, from));
        // And it can last longer if the trait says so.
        if let Kind::Proj(tr, name, args) = *t {
            for (_, l) in type_bounds(tr, name).outlives.iter().filter(|o| matches!(*o.0, Kind::Proj(u, n, _) if u == tr && n == name)) {
                let l = l.put(args, trait_(tr).generics.names.len());
                if matches!(*l, Kind::Life(n) if n < ANY) {
                    let l = self.number(l);
                    self.known.push((new, l));
                }
            }
        }
        Some(new)
    }
    /// What this lifetime stands for is worked out from these.
    fn from(&self, n: u32) -> Option<&[u32]> {
        self.projected.iter().find(|p| p.1 == n).map(|p| &p.2[..])
    }
    /// The type of a trait that this lifetime stands for.
    pub fn type_of(&self, n: u32) -> Option<Ty> {
        self.projected.iter().find(|p| p.1 == n).map(|p| p.0)
    }
    /// The types of traits in this of which it isn't known what they are.
    fn projected(&self, t: Ty) -> Vec<Ty> {
        let mut out = vec![];
        if t.has(PROJ) {
            match *t {
                Kind::Proj(..) => out.push(t),
                _ => t.parts().iter().for_each(|t| out.extend(self.projected(*t))),
            }
        }
        out
    }
    /// A type of a trait can last longer than what the trait is for, if the trait says so.
    fn said_to_last(&mut self, t: Ty, l: Ty) -> bool {
        match *t {
            Kind::Proj(tr, name, args) => type_bounds(tr, name).outlives.iter().any(|o| {
                let m = o.1.put(args, trait_(tr).generics.names.len());
                m == l || m == fixed()
            }),
            Kind::Opaque(f, n, args) => {
                let s = sig(f);
                s.bounds.outlives.iter().any(|(t, m)| matches!(**t, Kind::Opaque(g, k, _) if g == f && k == n) && {
                    let m = self.held_put(*m, f, n, args);
                    m == l || m == fixed()
                })
            }
            _ => false,
        }
    }
    pub fn know(&mut self, t: Ty, l: Ty) {
        let l = self.number(l);
        if t.is_life() {
            let t = self.number(t);
            return self.known.push((t, l));
        }
        // How long the type of a trait lasts says nothing of what it's worked out from.
        for p in self.projected(t) {
            if let Some(n) = self.stands_for(p) {
                self.known.push((n, l));
            }
        }
        self.regions_but(t, false, &mut |s, n| s.known.push((n, l)));
    }
    /// What must be so for a type like this to exist: what is behind a reference lasts longer. The type of a trait can
    /// turn out to be one that says nothing of what it's worked out from, so that isn't among it.
    pub fn implied(&mut self, t: Ty, f: &mut dyn FnMut(&mut Self, Ty, Ty)) {
        if !t.has(LIFE | PARAM) {
            return;
        }
        match *t {
            Kind::In(l, r) => {
                if let Kind::Ref(_, x) = *r {
                    f(self, x, l);
                }
            }
            Kind::Adt(a, args) => {
                let b = adt_bounds(a);
                for (t, l) in &b.outlives {
                    f(self, t.put(args, b.types), l.put(args, b.types));
                }
            }
            Kind::Fn(..) | Kind::Dyn(_) | Kind::Proj(..) => return,
            _ => {}
        }
        t.parts().iter().for_each(|t| self.implied(*t, f));
    }

    // ---- Types ----

    /// The type with a lifetime wherever there can be one.
    pub fn fill(&mut self, t: Ty) -> Ty {
        let t = self.filled(t, &mut |s| s.fresh());
        self.implied(t, &mut |s, t, l| s.outlives(t, l));
        t
    }
    pub fn filled(&mut self, t: Ty, new: &mut dyn FnMut(&mut Self) -> Ty) -> Ty {
        if self.plain(t) {
            return t;
        }
        match *t {
            Kind::Ref(m, x) => {
                let l = new(self);
                let x = self.filled(x, new);
                mk(Kind::In(l, x.refer(m)))
            }
            Kind::Dyn(b) => {
                let b = b.iter().map(|b| if is_call(b.of) {
                    let l = self.any_call(&[b.args[0], b.binds.first().map_or(Ty::unit(), |x| x.1)], new);
                    DynBound { of: b.of, args: list(&l[..1]), binds: keep_all(b.binds.iter().map(|x| (x.0, l[1])).collect()) }
                } else { DynBound {
                    of: b.of,
                    args: self.filled_all(b.args, new, trait_(b.of).generics.lives.len()),
                    binds: keep_all(b.binds.iter().map(|(n, t)| (*n, self.filled(*t, new))).collect()),
                } }).collect();
                let l = new(self);
                mk(Kind::In(l, mk(Kind::Dyn(keep_all(b)))))
            }
            Kind::Ptr(m, x) => self.filled(x, new).ptr(m),
            Kind::Slice(x) => self.filled(x, new).slice(),
            Kind::Array(x, n) => mk(Kind::Array(self.filled(x, new), n)),
            Kind::Tuple(l) => mk(Kind::Tuple(self.filled_all(l, new, 0))),
            Kind::Adt(a, l) => mk(Kind::Adt(a, self.filled_all(l, new, adt_lives(a)))),
            Kind::FnDef(f, l) => mk(Kind::FnDef(f, self.filled_all(l, new, 0))),
            Kind::Closure(c, l) => mk(Kind::Closure(c, self.filled_all(l, new, held(c).lives))),
            Kind::Proj(tr, n, l) => mk(Kind::Proj(tr, n, self.filled_all(l, new, trait_(tr).generics.lives.len() + type_lives(tr, n).len()))),
            Kind::Opaque(f, n, l) => mk(Kind::Opaque(f, n, self.filled_all(l, new, sig(f).held[n as usize].len()))),
            Kind::Fn(a, l, r) => {
                let l = self.any_call(&[l, &[r]].concat(), new);
                mk(Kind::Fn(a, list(&l[..l.len() - 1]), l[l.len() - 1]))
            }
            _ => t,
        }
    }
    fn filled_all(&mut self, l: Tys, new: &mut dyn FnMut(&mut Self) -> Ty, lives: usize) -> Tys {
        let mut out: Vec<Ty> = l.iter().map(|t| self.filled(*t, new)).collect();
        out.extend((0..lives).map(|_| new(self)));
        list(&out)
    }
    /// What something that can be called takes and returns. If it takes one lifetime, that's what it returns.
    fn any_call(&mut self, l: &[Ty], new: &mut dyn FnMut(&mut Self) -> Ty) -> Vec<Ty> {
        let (ret, params) = l.split_last().unwrap();
        let mut any = vec![];
        if !self.guess {
            return l.iter().map(|t| self.filled(*t, new)).collect();
        }
        let mut out: Vec<Ty> = params.iter().map(|t| self.filled(*t, &mut |_| {
            any.push(crate::defs::any_life());
            any[any.len() - 1]
        })).collect();
        out.push(match any[..] {
            [one] => self.filled(*ret, &mut |_| one),
            _ => self.filled(*ret, new),
        });
        out
    }
    /// Whether there is no place for a lifetime in a type.
    fn plain(&self, t: Ty) -> bool {
        static ALL: Memo<Ty, bool> = Memo::new();
        thread_local!(static NEAR: std::cell::RefCell<Map<Ty, bool>> = std::cell::RefCell::default());
        match *t {
            Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Str | Kind::Never | Kind::Param(..) | Kind::Const(_) | Kind::Error => return true,
            Kind::Ref(..) | Kind::Dyn(_) => return false,
            _ => {}
        }
        if let Some(b) = NEAR.with(|n| n.borrow().get(&t).copied()).or_else(|| ALL.get(&t)) {
            return b;
        }
        let own = match *t {
            Kind::Adt(a, _) => adt_lives(a),
            Kind::Closure(c, _) => held(c).lives,
            Kind::Proj(tr, n, _) => trait_(tr).generics.lives.len() + type_lives(tr, n).len(),
            Kind::Opaque(f, n, _) => sig(f).held[n as usize].len(),
            _ => 0,
        };
        let b = own == 0 && t.parts().iter().all(|t| self.plain(*t));
        NEAR.with(|n| n.borrow_mut().insert(t, b));
        ALL.put(t, b)
    }
    /// What can be any lifetime becomes a new one, or with `all` one that stands for all.
    pub fn choose(&mut self, l: &[Ty], all: bool) -> Vec<Ty> {
        let mut any = vec![];
        anys(l, &mut any);
        if any.is_empty() {
            return l.to_vec();
        }
        let new: Vec<Ty> = any.iter().map(|_| if all { self.fresh_all() } else { self.fresh() }).collect();
        let l: Vec<Ty> = l.iter().map(|t| t.fold(&mut |t| any.iter().position(|a| *a == t).map(|i| new[i]))).collect();
        if all {
            self.any_exist(&l);
        }
        l
    }

    /// A value of the first type goes where the second is.
    pub fn flow(&mut self, a: Ty, b: Ty, how: u8) {
        if a == b {
            return;
        }
        if how == CONTRA {
            return self.flow(b, a, CO);
        }
        if a.is_life() && b.is_life() {
            self.edge(a, b);
            if how == SAME {
                self.edge(b, a);
            }
            return;
        }
        match (*a, *b) {
            (_, Kind::Opaque(f, n, args)) if self.hides == Some(f) && !matches!(*a, Kind::Opaque(g, ..) if g == f) => self.hide(a, n, args),
            (Kind::In(l, x), Kind::In(m, y)) => {
                self.flow(l, m, how);
                self.flow(x, y, how);
            }
            // Which type is behind a pointer to a `dyn` can't change, so that can count as one that lasts shorter.
            (Kind::Ref(_, x), Kind::Ref(true, y)) | (Kind::Ptr(_, x), Kind::Ptr(true, y)) if matches!((*x, *y), (Kind::In(_, a), Kind::In(_, b)) if matches!((*a, *b), (Kind::Dyn(_), Kind::Dyn(_)))) => self.flow(x, y, how),
            (Kind::Ref(_, x), Kind::Ref(m, y)) | (Kind::Ptr(_, x), Kind::Ptr(m, y)) => self.flow(x, y, if m { SAME } else { how }),
            (Kind::Slice(x), Kind::Slice(y)) | (Kind::Array(x, _), Kind::Array(y, _)) => self.flow(x, y, how),
            (Kind::Tuple(l), Kind::Tuple(k)) if l.len() == k.len() => l.iter().zip(k).for_each(|(x, y)| self.flow(*x, *y, how)),
            (Kind::Adt(d, l), Kind::Adt(e, k)) if d == e && l.len() == k.len() => {
                for ((x, y), v) in l.iter().zip(k).zip(varies(d)) {
                    self.flow(*x, *y, if how == SAME { SAME } else { (*v).max(CO) });
                }
            }
            (Kind::Fn(_, l, r), Kind::Fn(_, k, s)) if l.len() == k.len() => {
                for (l, r, k, s) in [(l, r, k, s), (k, s, l, r)].into_iter().take(if how == SAME { 2 } else { 1 }) {
                    let y = self.choose(&[k, &[s]].concat(), true);
                    let x = self.choose(&[l, &[r]].concat(), false);
                    self.exist(&x);
                    for i in 0..l.len() {
                        self.flow(y[i], x[i], CO);
                    }
                    self.flow(x[l.len()], y[l.len()], CO);
                }
            }
            (Kind::Dyn(_), Kind::Dyn(_)) if a.parts().len() == b.parts().len() => {
                let y = self.choose(&b.parts(), true);
                let x = self.choose(&a.parts(), false);
                x.iter().zip(y).for_each(|(x, y)| self.flow(*x, y, SAME));
            }
            (Kind::Closure(c, l), Kind::Closure(d, k)) if c == d => l.iter().zip(k).for_each(|(x, y)| self.flow(*x, *y, SAME)),
            (Kind::FnDef(c, l), Kind::FnDef(d, k)) if c == d => l.iter().zip(k).for_each(|(x, y)| self.flow(*x, *y, SAME)),
            (Kind::Opaque(c, n, l), Kind::Opaque(d, m, k)) if c == d && n == m => l.iter().zip(k).for_each(|(x, y)| self.flow(*x, *y, SAME)),
            (Kind::Proj(c, n, l), Kind::Proj(d, m, k)) if c == d && n == m => l.iter().zip(k).for_each(|(x, y)| self.flow(*x, *y, SAME)),
            (Kind::Never | Kind::Error, _) | (_, Kind::Error) => {}
            _ => {
                if !a.has(LIFE | PARAM) && !b.has(LIFE | PARAM) {
                    return;
                }
                if odd() {
                    eprintln!("{}: these don't fit: {a} and {b}", self.at);
                }
                // Better too careful than wrong.
                let (x, y) = (self.all_regions(a), self.all_regions(b));
                for x in x {
                    for y in &y {
                        self.edge_n(x, *y);
                        self.edge_n(*y, x);
                    }
                }
            }
        }
    }
    /// What is really behind the `impl Trait` that this function returns can only hold on to what it says.
    fn hide(&mut self, t: Ty, n: u32, args: Tys) {
        while self.hidden.len() <= n as usize {
            self.hidden.push(Ty::error());
        }
        self.hidden[n as usize] = t;
        let all = self.fresh_own();
        let all_n = self.number(all);
        for l in args {
            self.regions(*l, &mut |s, r| s.known.push((r, all_n)));
        }
        for i in 0..self.types {
            self.known.push((1 + self.lives + i, all_n));
        }
        self.outlives(t, all);
    }

    // ---- Traits ----

    /// What is said of a type here or by what it is, with what follows from that.
    fn said_of(&mut self, t: Ty) -> Vec<Pred> {
        let mut out: Vec<Pred> = match *t {
            Kind::Proj(tr, n, args) => {
                let b = type_bounds(tr, n);
                b.preds.iter().map(|p| put_pred(*p, args, b.types)).collect()
            }
            Kind::Opaque(f, n, args) => {
                let s = sig(f);
                s.opaque[n as usize].iter().map(|p| p.fold(&mut |t| Some(self.held_put(t, f, n, args)))).collect()
            }
            Kind::In(_, d) => {
                let Kind::Dyn(b) = *d else { return vec![] };
                let mut out = vec![];
                for b in b {
                    let args = list(&[&[t], b.args].concat());
                    out.push(Pred::Trait(b.of, args));
                    for (n, ty) in b.binds {
                        if let Some((owner, args)) = owner_of_type_in(b.of, args, *n, true) {
                            out.push(Pred::Proj(owner, *n, args, *ty));
                        }
                    }
                }
                out
            }
            _ => return vec![],
        };
        let mut i = 0;
        while i < out.len() {
            if let Pred::Trait(t, args) = out[i] {
                for s in supers(t) {
                    let s = put_pred(*s, args, trait_(t).generics.names.len());
                    if !out.contains(&s) {
                        out.push(s);
                    }
                }
            }
            i += 1;
        }
        out
    }
    /// Something said by the signature of `f`, for an `impl Trait` of it with these arguments.
    fn held_put(&self, t: Ty, f: u32, n: u32, args: Tys) -> Ty {
        let s = sig(f);
        let held = &s.held[n as usize];
        t.fold(&mut |t| match *t {
            Kind::Param(u32::MAX, _) => None,
            Kind::Param(i, _) if i >= LIVES => Some(held.iter().position(|h| *h == t).map_or(fixed(), |k| args[s.bounds.types + k])),
            Kind::Param(i, _) => Some(args[i as usize]),
            _ => (!t.has(PARAM)).then_some(t),
        })
    }
    fn given(&mut self, want: impl Fn(&Pred) -> Option<Tys>, args: Tys) -> Option<Pred> {
        let plain = erase_all(args);
        let fits = |p: &Pred| want(p).is_some_and(|a| a.len() == args.len() && erase_all(a) == plain);
        let mut all: Vec<Pred> = self.env.iter().copied().filter(|p| fits(p)).collect();
        if all.is_empty() {
            all = self.said_of(args[0]).into_iter().filter(|p| fits(p)).collect();
        }
        // The one that fits as it is comes first.
        all.iter().copied().find(|p| want(p) == Some(args)).or(all.first().copied())
    }
    /// Make what is given for any lifetimes fit these arguments.
    fn fit(&mut self, p: Pred, with: Tys, args: Tys) -> Pred {
        let mut map = Map::default();
        with.iter().zip(args).for_each(|(w, a)| self.pair(*w, *a, &mut map));
        p.fold(&mut |t| map.get(&t).copied())
    }
    /// Find out what the parameters in the first type are, if it's the second one.
    fn pair(&mut self, p: Ty, a: Ty, map: &mut Map<Ty, Ty>) {
        if p == a && !p.has(PARAM) {
            return;
        }
        let open = matches!(*p, Kind::Param(i, _) if i != u32::MAX) || matches!(*p, Kind::Life(n) if n >= ANY);
        if open {
            return match map.get(&p) {
                Some(b) => self.flow(*b, a, SAME),
                None => {
                    map.insert(p, a);
                }
            };
        }
        if p.is_life() && a.is_life() {
            return self.flow(p, a, SAME);
        }
        if matches!(*p, Kind::Proj(..)) {
            return;
        }
        let (x, y) = (p.parts(), a.parts());
        if x.len() == y.len() {
            x.iter().zip(y).for_each(|(p, a)| self.pair(*p, a, map));
        }
    }
    /// What an impl is generic over, where it's for these arguments of its trait.
    fn pick(&mut self, i: u32, t: u32, args: Tys) -> Vec<Ty> {
        let it = impl_in(i);
        let g = &impl_(i).generics;
        let mut map = Map::default();
        let with = it.of.unwrap().1;
        with.iter().zip(args).for_each(|(w, a)| self.pair(*w, *a, &mut map));
        let mut out: Vec<Option<Ty>> = g.identity().iter().map(|p| map.get(p).copied()).collect();
        let open = out.iter().any(|t| t.is_none());
        if open {
            let plain = erase_all(args);
            if let Has::Yes(f) = self.cx.has(t, plain) {
                if let Some(From::Impl(_, made)) = self.cx.confirm(t, plain, f, self.at) {
                    self.cx.settle();
                    for (o, m) in out.iter_mut().zip(made) {
                        if o.is_none() {
                            let m = self.cx.full(*m);
                            *o = Some(self.fill(m));
                        }
                    }
                }
            }
        }
        for (k, n) in it.bounds.lives.iter().enumerate() {
            let p = mk(Kind::Param(LIVES + k as u32, *n));
            out.push(Some(map.get(&p).copied().unwrap_or_else(|| self.fresh())));
        }
        let out: Vec<Ty> = out.into_iter().map(|t| t.unwrap_or(Ty::error())).collect();
        if open {
            for p in &it.bounds.preds {
                if matches!(p, Pred::Proj(..)) {
                    self.prove(put_pred(*p, &out, it.bounds.types));
                }
            }
        }
        out
    }
    /// This is called more than once, or may be.
    pub fn often(&self, t: Ty) {
        if matches!(*t, Kind::Closure(c, _) if held(c).found.get().is_some_and(|f| f.once)) {
            error(self.at, "this closure returns something borrowed from itself, so it can only be called once");
        }
    }
    /// What can be called takes these and returns this.
    pub fn call(&mut self, t: Ty) -> Option<(Vec<Ty>, Ty)> {
        let (params, ret) = self.call_as(t, false)?;
        self.exist(&params);
        self.exist(&[ret]);
        Some((params, ret))
    }
    /// What is used relies on it that these types can exist, so whoever uses it has to see to that.
    pub fn exist(&mut self, all: &[Ty]) {
        all.iter().for_each(|t| self.implied(*t, &mut |s, t, l| s.outlives(t, l)));
    }
    /// Counts on it that a type exists. Whoever uses this has to `show` the same.
    pub fn rely(&mut self, t: Ty) -> Ty {
        let t = self.norm(t);
        self.implied(t, &mut |s, t, l| s.know(t, l));
        t
    }
    pub fn show(&mut self, t: Ty) -> Ty {
        let t = self.norm(t);
        self.exist(&[t]);
        t
    }
    /// What has to hold for any lifetime only has to for those with which these can exist, because whoever calls it
    /// shows that. Of the others nothing is known by this.
    fn any_exist(&mut self, all: &[Ty]) {
        all.iter().for_each(|t| self.implied(*t, &mut |s, t, l| {
            let n = s.number(l);
            if s.all[n as usize] {
                s.know(t, l)
            }
        }));
    }
    /// Whether a closure ties lifetimes of what it takes to each other in a way that isn't seen from outside: `call_as`
    /// can't say then that it takes any.
    pub fn ties(&self, t: Ty) -> bool {
        let Kind::Closure(c, _) = *t else { return false };
        let c = held(c);
        c.found.get().is_some_and(|f| f.edges.iter().any(|e| c.own(e.0) && c.own(e.1) && !f.returned(c, e)))
    }
    /// With `any`, what it can take with any lifetime stays like that.
    pub fn call_as(&mut self, t: Ty, any: bool) -> Option<(Vec<Ty>, Ty)> {
        match *t {
            Kind::In(_, r) if matches!(*r, Kind::Ref(..)) => {
                let Kind::Ref(_, x) = *r else { return None };
                if !any {
                    self.often(x);
                }
                self.call_as(x, any)
            }
            Kind::Adt(a, args) if a == a_box() => self.call_as(args[0], any),
            Kind::Fn(_, l, r) => {
                let l = [l, &[r]].concat();
                let mut l = if any { l } else { self.choose(&l, false) };
                let r = l.pop().unwrap();
                Some((l, r))
            }
            Kind::FnDef(f, args) => Some(self.call_fn(f, args, any)),
            Kind::Closure(c, args) => {
                let c = held(c);
                let f = c.found.get()?;
                let mut all = args.to_vec();
                if any {
                    // Only what the closure doesn't tie to anything else can be any lifetime.
                    let mut new: Vec<Option<Ty>> = vec![None; f.all - c.lives];
                    let mut returned = vec![];
                    for (a, b) in &f.edges {
                        let at = |t: Ty| if let Kind::Param(i, _) = *t { (i - LIVES) as usize - c.lives } else { 0 };
                        if f.returned(c, &(*a, *b)) {
                            returned.push((at(*a), at(*b)));
                            continue;
                        }
                        for t in [*a, *b] {
                            t.walk(&mut |t| if c.own(t) {
                                new[at(t)] = Some(self.fresh());
                            });
                        }
                    }
                    for n in 0..new.len() {
                        new[n].get_or_insert_with(crate::defs::any_life);
                    }
                    for (a, b) in returned {
                        new[b] = new[a];
                    }
                    all.extend(new.into_iter().flatten());
                    return Some((c.params.iter().map(|p| p.put(&all, c.types)).collect(), f.ret.put(&all, c.types)));
                }
                all.extend((c.lives..f.all).map(|_| self.fresh()));
                for (a, b) in &f.edges {
                    self.outlives(a.put(&all, c.types), b.put(&all, c.types));
                }
                Some((c.params.iter().map(|p| p.put(&all, c.types)).collect(), f.ret.put(&all, c.types)))
            }
            _ => {
                let mut all = self.env.clone();
                all.extend(self.said_of(t));
                let plain = t.erase();
                let with = all.iter().find_map(|p| match *p {
                    Pred::Trait(u, with) if is_call(u) && with[0].erase() == plain => Some(with),
                    _ => None,
                })?;
                let ret = all.iter().find_map(|p| match *p {
                    Pred::Proj(u, _, w, ret) if u == t_fn_once() && w[1] == with[1] && w[0].erase() == plain => Some(ret),
                    _ => None,
                });
                let ret = ret.unwrap_or_else(|| mk(Kind::Proj(t_fn_once(), kw::Output, with)));
                let l = [with[1], ret];
                let l = if any { l.to_vec() } else { self.choose(&l, false) };
                let Kind::Tuple(params) = *l[0] else { return None };
                Some((params.to_vec(), self.norm(l[1])))
            }
        }
    }
    /// A function by its name, with these types.
    pub fn call_fn(&mut self, f: u32, args: Tys, any: bool) -> (Vec<Ty>, Ty) {
        let new = |s: &mut Self| if any { crate::defs::any_life() } else { s.fresh() };
        if let Some((a, v)) = as_ctor(f) {
            let n = adt(a).generics.names.len();
            let mut all = args.to_vec();
            all.extend((0..adt_lives(a)).map(|_| new(self)));
            let l = field_types(a)[v as usize].iter().map(|t| self.norm(t.put(&all, n))).collect();
            return (l, mk(Kind::Adt(a, list(&all))));
        }
        let s = sig(f);
        let mut all = args.to_vec();
        all.extend((0..s.bounds.lives.len()).map(|_| new(self)));
        if !any {
            self.need(&s.bounds, &all);
        }
        let l: Vec<Ty> = s.params.iter().map(|t| self.norm(t.put(&all, s.bounds.types))).collect();
        if !any {
            self.exist(args);
            for t in relies(f) {
                self.show(t.put(&all, s.bounds.types));
            }
        }
        (l, self.norm(s.ret.put(&all, s.bounds.types)))
    }
    /// What has to hold for something generic with these arguments.
    pub fn need(&mut self, b: &Bounds, all: &[Ty]) {
        for (t, l) in &b.outlives {
            if let Kind::Opaque(..) = **t {
                continue;
            }
            let t = self.norm(t.put(all, b.types));
            self.outlives(t, l.put(all, b.types));
        }
        let mut chosen = Map::default();
        for p in &b.preds {
            let p = put_pred(*p, all, b.types);
            let mut any = matches!(p, Pred::Trait(t, _) if is_call(t));
            p.each(&mut |t| any |= t.has(LIFE | PARAM));
            if any {
                let p = self.for_all(p, &mut chosen);
                self.prove(p);
            }
        }
    }
    /// What has to hold for any lifetime does if it holds for one that nothing is known of.
    fn for_all(&mut self, p: Pred, chosen: &mut Map<Ty, Ty>) -> Pred {
        let mut any = vec![];
        match p {
            Pred::Trait(_, l) => anys(l, &mut any),
            Pred::Proj(_, _, l, t) => anys(&[l, &[t]].concat(), &mut any),
        }
        if any.is_empty() {
            return p;
        }
        for a in any {
            if !chosen.contains_key(&a) {
                let new = self.fresh_all();
                chosen.insert(a, new);
            }
        }
        let p = p.fold(&mut |t| chosen.get(&t).copied());
        match p {
            Pred::Trait(t, l) if is_call(t) => self.any_exist(&l[1..]),
            Pred::Proj(t, _, l, ret) if is_call(t) => self.any_exist(&[l[1], ret]),
            _ => {}
        }
        p
    }
    pub fn prove(&mut self, p: Pred) {
        if self.depth > 12 {
            return;
        }
        let mut any = matches!(p, Pred::Trait(t, _) if is_call(t));
        p.each(&mut |t| any |= t.has(LIFE | PARAM));
        if !any {
            return;
        }
        self.depth += 1;
        match p {
            Pred::Trait(t, args) => {
                let args = list(&args.iter().map(|t| self.norm(*t)).collect::<Vec<_>>());
                self.has(t, args);
            }
            Pred::Proj(t, n, args, ty) => {
                let found = self.norm(mk(Kind::Proj(t, n, args)));
                let ty = self.norm(ty);
                self.flow(found, ty, SAME);
            }
        }
        self.depth -= 1;
    }
    fn has(&mut self, t: u32, args: Tys) {
        if matches!(*args[0], Kind::In(_, d) if matches!(*d, Kind::Dyn(_))) {
            self.allowed(t, args);
        }
        if let Some(p) = self.given(|p| if let Pred::Trait(u, w) = p { (*u == t).then_some(*w) } else { None }, args) {
            if let Pred::Trait(_, with) = p {
                self.fit(p, with, args);
            }
            return;
        }
        if is_call(t) {
            if t != t_fn_once() {
                self.often(args[0]);
            }
            // What is given for any lifetime was there before what is found to take it.
            args[1].walk(&mut |t| { t.is_life().then(|| self.number(t)); });
            if let Some((params, _)) = self.call(args[0]) {
                if let Kind::Tuple(l) = *args[1] {
                    l.iter().zip(params).for_each(|(a, p)| self.flow(*a, p, CO));
                }
            }
            return;
        }
        if let (true, Kind::Tuple(l)) = (t == t_copy() || t == t_clone(), *args[0]) {
            return l.iter().for_each(|x| self.prove(Pred::Trait(t, list(&[*x]))));
        }
        if let Has::Yes(From::Impl(i, _)) = self.cx.has(t, erase_all(args)) {
            let all = self.pick(i, t, args);
            self.need(&impl_in(i).bounds, &all);
        }
    }
    /// What a trait asks of what it's generic over. Nobody has shown that yet for a `dyn` of it.
    fn allowed(&mut self, t: u32, args: Tys) {
        let n = trait_(t).generics.names.len();
        for (a, l) in &trait_bounds(t).outlives {
            if !matches!(**a, Kind::Param(0, _)) {
                self.outlives(a.put(args, n), l.put(args, n));
            }
        }
        // And of its types, which the `dyn` says what they are.
        for a in trait_(t).types.iter().filter(|a| a.ast.generics.lives.is_empty()) {
            self.need(type_bounds(t, a.name), &args);
        }
        for p in supers(t) {
            if let Pred::Trait(u, args) = put_pred(*p, args, n) {
                self.allowed(u, args);
            }
        }
    }
    /// The type with all types of traits in it worked out, as far as they are known.
    pub fn norm(&mut self, t: Ty) -> Ty {
        if !t.has(PROJ) {
            return t;
        }
        if let Kind::Proj(tr, name, args) = *t {
            let args = list(&args.iter().map(|a| self.norm(*a)).collect::<Vec<_>>());
            if self.depth > 40 {
                return mk(Kind::Proj(tr, name, args));
            }
            self.depth += 1;
            let t = self.project(tr, name, args);
            self.depth -= 1;
            return t;
        }
        let mut first = true;
        t.fold(&mut |t| if std::mem::take(&mut first) { None } else { Some(self.norm(t)) })
    }
    fn project(&mut self, t: u32, name: Sym, args: Tys) -> Ty {
        let same = mk(Kind::Proj(t, name, args));
        for (a, l) in type_asks(t, name) {
            let l = l.put(args, trait_(t).generics.names.len());
            if !matches!(*l, Kind::Life(n) if n >= ANY) {
                self.outlives(a.put(args, trait_(t).generics.names.len()), l);
            }
        }
        if let Some(p) = self.given(|p| if let Pred::Proj(u, n, w, _) = p { (*u == t && *n == name).then_some(*w) } else { None }, args) {
            let Pred::Proj(_, _, with, _) = p else { return same };
            let Pred::Proj(_, _, _, ty) = self.fit(p, with, args) else { return same };
            let again = matches!(*ty, Kind::Proj(u, n, w) if u == t && n == name && erase_all(w) == erase_all(args));
            return if again { ty } else { self.norm(ty) };
        }
        if t == t_fn_once() {
            if let Some((params, ret)) = self.call(args[0]) {
                if let Kind::Tuple(l) = *args[1] {
                    l.iter().zip(params).for_each(|(a, p)| self.flow(*a, p, CO));
                }
                return ret;
            }
        }
        let Has::Yes(From::Impl(i, _)) = self.cx.has(t, erase_all(args)) else { return same };
        let mut all = self.pick(i, t, args);
        // Behind what the trait is generic over is what only this type is.
        let g = &trait_(t).generics;
        all.extend(&args[(g.names.len() + g.lives.len()).min(args.len())..]);
        let ty = match impl_type(i, name) {
            Some(ty) => ty.put(&all, impl_in(i).bounds.types),
            None => match usual_type(t, name) {
                Some(ty) => ty.put(args, trait_(t).generics.names.len()),
                None => return same,
            },
        };
        self.norm(ty)
    }

    /// A pointer to something of a type becomes one to something that is only known by its trait or
    /// has a length that isn't known.
    pub fn unsize(&mut self, a: Ty, b: Ty, how: u8) {
        if a.erase() == b.erase() {
            return self.flow(a, b, how);
        }
        match (*a, *b) {
            (Kind::In(l, x), Kind::In(m, y)) if matches!((*x, *y), (Kind::Ref(..), Kind::Ref(..)) | (Kind::Dyn(_), Kind::Dyn(_))) => {
                self.edge(l, m);
                if let (Kind::Ref(_, x), Kind::Ref(mutable, y)) = (*x, *y) {
                    self.unsize(x, y, if mutable { SAME } else { how });
                } else {
                    x.parts().into_iter().zip(y.parts()).for_each(|(x, y)| self.flow(x, y, SAME));
                }
            }
            (Kind::In(_, x), Kind::Ptr(..)) if matches!(*x, Kind::Ref(..)) => self.unsize(x, b, how),
            (Kind::Ref(_, x) | Kind::Ptr(_, x), Kind::Ptr(m, y)) => self.unsize(x, y, if m { SAME } else { how }),
            (Kind::Array(x, _), Kind::Slice(y)) => self.flow(x, y, how),
            (_, Kind::In(l, d)) if matches!(*d, Kind::Dyn(_)) => {
                let Kind::Dyn(bounds) = *d else { return };
                self.outlives(a, l);
                let own = self.choose(&d.parts(), true);
                let mut own = own.into_iter();
                let mut chosen = Map::default();
                for b in bounds {
                    let args: Vec<Ty> = std::iter::once(a).chain(own.by_ref().take(b.args.len())).collect();
                    let args = list(&args);
                    let p = self.for_all(Pred::Trait(b.of, args), &mut chosen);
                    self.prove(p);
                    for (n, _) in b.binds {
                        let ty = own.next().unwrap();
                        if let Some((owner, args)) = owner_of_type_in(b.of, args, *n, true) {
                            let p = self.for_all(Pred::Proj(owner, *n, args, ty), &mut chosen);
                            self.prove(p);
                        }
                    }
                }
            }
            (Kind::Adt(d, l), Kind::Adt(e, k)) if d == e => l.iter().zip(k).for_each(|(x, y)| self.unsize(*x, *y, how)),
            _ => self.flow(a, b, how),
        }
    }

    /// The type that a value of the first type has as the second, which has no lifetimes yet.
    pub fn as_unsized(&mut self, a: Ty, b: Ty) -> Ty {
        if a.erase() == b {
            return a;
        }
        match (*a, *b) {
            (Kind::In(l, x), Kind::Ref(m, y)) => {
                let Kind::Ref(_, x) = *x else { return self.fill(b) };
                let x = self.as_unsized(x, y);
                mk(Kind::In(l, x.refer(m)))
            }
            (Kind::Adt(d, l), Kind::Adt(e, k)) if d == e => {
                let mut all: Vec<Ty> = l.iter().zip(k).map(|(x, y)| self.as_unsized(*x, *y)).collect();
                all.extend(&l[k.len()..]);
                mk(Kind::Adt(d, list(&all)))
            }
            (_, Kind::Dyn([one, more @ ..])) if is_call(one.of) => {
                let Some((params, ret)) = self.call_as(a, true) else { return self.fill(b) };
                let of = DynBound { of: one.of, args: list(&[Ty::tuple(&params)]), binds: keep_all(one.binds.iter().map(|x| (x.0, ret)).collect()) };
                let l = self.fresh();
                mk(Kind::In(l, mk(Kind::Dyn(keep_all([&[of], more].concat())))))
            }
            _ => self.fill(b),
        }
    }
    /// The types that a function is called with. What can be called has the lifetimes that its arguments say.
    pub fn types_for(&mut self, f: u32, types: Tys, given: &[Option<Ty>]) -> Vec<Ty> {
        fn find(p: Ty, a: Ty, i: u32) -> Option<Ty> {
            if matches!(*p, Kind::Param(n, _) if n == i) {
                return Some(a);
            }
            let (x, y) = (p.parts(), a.parts());
            if x.len() != y.len() {
                return None;
            }
            x.into_iter().zip(y).find_map(|(p, a)| find(p, a, i))
        }
        let params: Vec<Ty> = match as_ctor(f) {
            Some((a, v)) => field_types(a)[v as usize].clone(),
            None => sig(f).params.to_vec(),
        };
        types.iter().enumerate().map(|(i, t)| {
            let found = can_call(*t).then(|| params.iter().zip(given).find_map(|(p, a)| find(*p, (*a)?, i as u32))).flatten();
            match found.filter(|a| a.erase() == *t) {
                Some(a) => self.again(a),
                None => self.guessed(*t),
            }
        }).collect()
    }
    /// A type of which nothing is known, with something that can be called in it.
    pub fn guessed(&mut self, t: Ty) -> Ty {
        let mut said = vec![];
        if let Some(made) = self.made {
            made.walk(&mut |t| if let Kind::Fn(..) = *t { said.push(t) });
        }
        let was = std::mem::replace(&mut self.guess, true);
        let new = self.fill(t);
        self.guess = was;
        let new = new.fold(&mut |t| match *t {
            Kind::Fn(..) => said.iter().find(|s| s.erase() == t.erase()).copied(),
            _ => (!t.has(LIFE)).then_some(t),
        });
        self.again(new)
    }
    /// The same type with new lifetimes, except where it can be any.
    pub fn again(&mut self, t: Ty) -> Ty {
        let t = t.fold(&mut |t| match *t {
            Kind::Life(n) if n < ANY => Some(self.fresh()),
            _ => (!t.has(LIFE)).then_some(t),
        });
        self.implied(t, &mut |s, t, l| s.outlives(t, l));
        t
    }

    // ---- What follows ----

    /// All lifetimes that this one flows to, and how it gets there.
    pub fn reach(&self, from: u32) -> Vec<(u32, Span)> {
        let mut seen: Set<u32> = Set::default();
        seen.insert(from);
        let mut out = vec![(from, Span(0))];
        // Those that stand for any, but that can't last longer than something here: whoever lasts as long as that is
        // fine with all of them. So `for<'scope> FnOnce(&'scope Scope<'scope, 'env>)` only asks for `'env`.
        let mut less = vec![];
        let mut i = 0;
        while i < out.len() {
            let (n, at) = out[i];
            for (m, here) in &self.edges[n as usize] {
                let at = if at.0 == 0 { *here } else { at };
                let most = if self.all[*m as usize] && !self.all[from as usize] { self.known.iter().find(|k| k.1 == *m && k.0 != 0 && !self.all[k.0 as usize]) } else { None };
                if let Some((e, _)) = most {
                    less.push(*m);
                    if seen.insert(*e) {
                        out.push((*e, at));
                    }
                }
                if seen.insert(*m) {
                    out.push((*m, at));
                }
            }
            i += 1;
        }
        out.retain(|x| !less.contains(&x.0));
        out
    }
    pub fn is_known(&self, a: u32, b: u32) -> bool {
        let mut all = vec![a];
        let mut i = 0;
        while i < all.len() {
            let n = all[i];
            if n == b || n == 0 {
                return true;
            }
            for (x, y) in &self.known {
                if *x == n && !all.contains(y) {
                    all.push(*y);
                }
            }
            i += 1;
        }
        all.iter().any(|n| self.from(*n).is_some_and(|l| l.iter().all(|n| self.is_known(*n, b))))
    }
    /// What flows from one of the own lifetimes to another without being known to be right.
    pub fn wrong(&mut self) -> Vec<(u32, u32, Span)> {
        self.resolve();
        let mut out = vec![];
        for a in 1..self.edges.len() as u32 {
            if self.own[a as usize] {
                for (b, at) in self.reach(a) {
                    if (self.own[b as usize] || self.all[a as usize] && b < a) && b != a && !self.is_known(a, b) {
                        out.push((a, b, at));
                    }
                }
            }
        }
        out
    }
}
fn holds_closure(t: Ty) -> bool {
    matches!(*t, Kind::Closure(..)) || t.parts().iter().any(|t| holds_closure(*t))
}
pub fn put_pred(p: Pred, args: &[Ty], n: usize) -> Pred {
    p.fold(&mut |t| Some(t.put(args, n)))
}
/// Say where types with lifetimes don't fit, which would be a mistake in here.
pub fn odd() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("FRDE_ODD").is_ok())
}
/// Whether something in a type can be called, so that it matters if that is for any lifetime.
pub fn can_call(t: Ty) -> bool {
    match *t {
        Kind::Fn(..) | Kind::Closure(..) => true,
        Kind::Dyn(b) => b.iter().any(|b| is_call(b.of)),
        _ => t.parts().iter().any(|t| can_call(*t)),
    }
}
