//! What has to be so for a value of one type to be used as another, for something generic to be used, and for a type to exist.
//! All of it is only written down here, as rules.
//!
//! What someone counts on and what someone else has to show for that are the two halves of one `Contract`: `assume` and
//! `show`. They're next to each other here, and so has to be whatever is added to them.
use crate::{solve::*, *};
use frde_form::mir::Said;

const CO: u8 = 1;
const CONTRA: u8 = 2;
pub const SAME: u8 = 3;
/// So many steps for one function are more than any that is right has needed.
const MOST: u32 = 2_000_000;
/// And so many reasons in each other.
const DEEPEST: u32 = 60;

pub struct Look<'a> {
    pub names: &'a dyn Names,
    whys: Whys<'a>,
    pub rules: Rules,
    /// What is known here.
    env: Vec<Pred>,
    /// Something that is known for any lifetimes was only shown for those with which these types can exist, as they were written.
    /// That can't always be seen any more, once the types of traits in it are worked out.
    when: Map<Pred, Vec<Ty>>,
    /// How many lifetimes and types the function has. Its lifetimes have the numbers from 1 on.
    pub lives: u32,
    pub types: u32,
    /// Those types, and then the lifetimes.
    pub all: Vec<Ty>,
    pub at: Span,
    /// Inside of which `for<..>` we are.
    world: u32,
    /// What can be called takes any lifetimes where nothing is known of it. Otherwise it takes what `fill` puts there.
    pub guess: bool,
    /// The type of what is made in the end. It can say more of something that can be called than a guess.
    pub made: Option<Ty>,
    /// The function whose `impl Trait` this makes, and what that really is.
    pub hides: Option<u32>,
    pub hidden: Vec<Option<(Ty, Tys)>>,
    /// What was shown already, by impls.
    shown: Map<(u32, Tys), Vec<Ty>>,
    worked_out: Map<Ty, Ty>,
    depth: u32,
    steps: u32,
}

/// What a closure does with lifetimes, seen from outside. It's something generic of which nobody wrote down the contract.
pub struct Closed {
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
    /// What it needs: the first lasts as long as the second.
    pub needs: Vec<(Ty, Ty)>,
    /// It returns something borrowed from itself, so it can only be called once.
    pub once: bool,
}
impl Closed {
    /// Whether this is a lifetime in what it takes or returns.
    fn own(&self, t: Ty) -> bool {
        matches!(*t, Kind::Param(i, _) if i != u32::MAX && i >= LIVES + self.lives as u32)
    }
}
impl Found {
    /// All that this says is that something it takes is what it returns.
    fn returned(&self, c: &Closed, (a, b): &(Ty, Ty)) -> bool {
        let ret = |t: Ty| {
            let mut is = false;
            self.ret.walk(&mut |u| is |= u == t);
            is
        };
        c.own(*a) && c.own(*b) && ret(*b) && !ret(*a) && self.needs.iter().filter(|e| e.1 == *b || e.0 == *b).count() == 1
    }
}
pub static CLOSED: Memo<u32, &'static Closed> = Memo::new();
pub fn closed(c: u32) -> &'static Closed {
    CLOSED.get(&c).expect("closures are looked at before what they are in")
}

/// What has to be so for a type to exist.
enum Exists {
    Lasts(Ty, Ty),
    Has(Pred),
}

fn put_all(l: &[Ty], args: &[Ty], n: usize) -> Vec<Ty> {
    l.iter().map(|t| t.put(args, n)).collect()
}
fn put_pred(p: Pred, args: &[Ty], n: usize) -> Pred {
    p.with_parts(&put_all(&p.parts(), args, n))
}
fn is_dyn(t: Ty) -> bool {
    matches!(*t, Kind::In(_, d) if matches!(*d, Kind::Dyn(_)))
}
/// How the types behind two pointers go together, if the second can be used to change what is there. Which type is behind a
/// `dyn` can't change, so that can count as one that lasts shorter.
fn behind(mutable: bool, x: Ty, y: Ty, how: u8) -> u8 {
    if mutable && !(is_dyn(x) && is_dyn(y)) { SAME } else { how }
}
/// For each type and lifetime that a struct is generic over, whether something that lasts longer can be used in its place
/// (`CO`), or something shorter (`CONTRA`), or neither.
fn varies(names: &dyn Names, a: u32) -> &'static [u8] {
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
            Kind::Ref(true, x) | Kind::Ptr(true, x) if !is_dyn(x) => look(x, both(SAME), n, out, of, new),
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
    let count = |a: u32| {
        let b = &names.adt(a).contract.bounds;
        b.types + b.lives.len()
    };
    let mut of: Map<u32, Vec<u8>> = Map::default();
    of.insert(a, vec![0; count(a)]);
    let mut all = vec![a];
    loop {
        let mut changed = false;
        let mut i = 0;
        while i < all.len() {
            let b = all[i];
            let it = names.adt(b);
            let mut out = of[&b].clone();
            match it.is {
                Special::Cell => out[0] = SAME,
                Special::Phantom => out[0] = CO,
                _ => {
                    let mut new = vec![];
                    for t in it.fields.iter().flatten() {
                        look(*t, CO, it.contract.bounds.types, &mut out, &mut of, &mut new);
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

impl<'a> Look<'a> {
    pub fn new(names: &'a dyn Names, whys: Whys<'a>, at: Span) -> Look<'a> {
        Look {
            names, whys, rules: Rules::new(), env: vec![], when: Map::default(), lives: 0, types: 0, all: vec![], at, world: 0, guess: false, made: None, hides: None, hidden: vec![],
            shown: Map::default(), worked_out: Map::default(), depth: 0, steps: 0,
        }
    }
    /// It can't be shown, whatever the lifetimes are.
    pub fn never(&mut self, why: String) {
        let at = self.at;
        if !self.rules.never.iter().any(|n| n.0 == at) {
            self.rules.never.push((at, why));
        }
    }
    /// What takes too many steps is refused, instead of letting it through.
    fn step(&mut self) -> bool {
        self.steps += 1;
        if self.steps == MOST || self.depth == DEEPEST {
            self.never("this is more than can be looked through".into());
        }
        self.steps < MOST && self.depth < DEEPEST
    }

    // ---- What is counted on, and what has to be shown for it ----

    /// Inside of something that is generic, this holds: whoever uses it has to `show` it.
    pub fn assume(&mut self, c: &Contract, all: &[Ty]) {
        let b = &c.bounds;
        for p in &b.preds {
            self.assume_pred(put_pred(*p, all, b.types));
        }
        // The types of traits are what is said now.
        self.settle();
        for (t, l) in &b.outlives {
            self.know(t.put(all, b.types), l.put(all, b.types));
        }
        for t in &c.exist {
            let t = t.put(all, b.types);
            self.asked(&[t], self.world).into_iter().for_each(|(_, a, l)| self.know(a, l));
            self.assume_exists(t, true);
        }
        for i in &b.numbers {
            self.know(all[*i as usize], mk(Kind::At(Life::Forever)));
        }
    }
    /// Whoever uses something generic with these has to show this.
    pub fn show(&mut self, c: &Contract, all: &[Ty]) {
        let b = &c.bounds;
        for p in &b.preds {
            self.prove(put_pred(*p, all, b.types));
        }
        for (t, l) in &b.outlives {
            self.lasts(t.put(all, b.types), l.put(all, b.types));
        }
        for t in &c.exist {
            self.exists(t.put(all, b.types));
        }
    }
    fn assume_pred(&mut self, p: Pred) {
        if self.env.contains(&p) {
            return;
        }
        self.env.push(p);
        if let Pred::Trait(t, args) = p {
            let tr = self.names.trait_(t);
            for s in &tr.supers {
                if let Some(s) = super_of(*s, args, tr) {
                    self.follows(p, s);
                    self.assume_pred(s);
                }
            }
            // Whoever wrote the impl has shown what the trait asks for.
            if !p.has(FOR) {
                for (a, l) in &tr.contract.bounds.outlives {
                    self.know(a.put(args, tr.contract.bounds.types), l.put(args, tr.contract.bounds.types));
                }
            }
        }
    }
    /// The second is known because the first is, so also only for the same lifetimes.
    fn follows(&mut self, p: Pred, s: Pred) {
        if s.has(FOR) && !self.env.contains(&s) {
            let when = self.when.get(&p).cloned().unwrap_or_else(|| p.parts());
            self.when.entry(s).or_insert(when);
        }
    }
    /// What is known, also with the types of traits in it worked out: `F: Fn(Self::Item)` in an impl that says what `Item` is.
    fn settle(&mut self) {
        for i in 0..self.env.len() {
            let p = self.env[i];
            if p.has(PROJ) {
                let mut l = p.parts();
                let n = l.len();
                if p.has(FOR) {
                    l.extend(self.when.get(&p).cloned().unwrap_or_else(|| p.parts()));
                }
                let l = self.norm_inside(&l, Some(n), false);
                let new = p.with_parts(&l[..n]);
                if p.has(FOR) {
                    self.when.insert(new, l[n..].to_vec());
                }
                self.env[i] = new;
            }
        }
    }
    /// What each type of a trait in these asks of a lifetime in this world, with that type: `where Self: 'a`.
    fn asked(&self, l: &[Ty], world: u32) -> Vec<(Ty, Ty, Ty)> {
        let mut out = vec![];
        l.iter().for_each(|t| t.walk(&mut |t| if let Kind::Proj(tr, name, args) = *t {
            let tr = self.names.trait_(tr);
            for (a, l) in tr.types.iter().filter(|x| x.name == name).flat_map(|x| &x.asks) {
                let (a, l) = (a.put(args, tr.contract.bounds.types), l.put(args, tr.contract.bounds.types));
                // What is about another `for<..>` in here isn't known yet.
                if !a.loose() && !l.loose() && (self.rules.world_of(self.rules.life(l)) == world || self.lives_in(a).iter().any(|n| self.rules.world_of(*n) == world)) {
                    out.push((t, a, l));
                }
            }
        }));
        out
    }
    /// Counts on it that a type exists. With `all`, also on what that says of nothing that stands for any lifetime.
    pub fn assume_exists(&mut self, t: Ty, all: bool) {
        let t = self.norm(t);
        let mut found = vec![];
        self.exists_if(t, &mut |e| if let Exists::Lasts(t, l) = e { found.push((t, l)) });
        for (t, l) in found {
            if all || self.rules.is(self.rules.life(l)) == Is::All || self.lives_in(t).iter().any(|n| self.rules.is(*n) == Is::All) {
                self.know(t, l);
            }
        }
    }
    /// Whoever is given a type counts on it that it can exist, so whoever gives it has to see to that.
    pub fn exists(&mut self, t: Ty) {
        let t = self.norm(t);
        let mut found = vec![];
        self.exists_if(t, &mut |e| found.push(e));
        for e in found {
            match e {
                Exists::Lasts(t, l) => self.lasts(t, l),
                Exists::Has(p) => self.prove(p),
            }
        }
    }
    /// What has to be so for a type to exist: what is behind a reference lasts longer. The type of a trait can turn out to be
    /// one that says nothing of what it's worked out from, and what can be called says it when it's called.
    fn exists_if(&mut self, t: Ty, f: &mut dyn FnMut(Exists)) {
        if !t.has(LIFE | PARAM) {
            return;
        }
        match *t {
            Kind::In(l, r) => {
                if let Kind::Ref(_, x) = *r {
                    f(Exists::Lasts(x, l));
                }
            }
            Kind::Adt(a, args) => {
                let b = &self.names.adt(a).contract.bounds;
                for (t, l) in &b.outlives {
                    f(Exists::Lasts(t.put(args, b.types), l.put(args, b.types)));
                }
                b.preds.iter().for_each(|p| f(Exists::Has(put_pred(*p, args, b.types))));
            }
            Kind::Fn(..) | Kind::Dyn(_) | Kind::Proj(..) => return,
            Kind::Closure(c, args) => {
                let c = closed(c);
                c.held.iter().for_each(|t| self.exists_if(t.put(args, c.types), f));
            }
            _ => {}
        }
        t.parts().iter().for_each(|t| self.exists_if(*t, f));
    }
    /// All in this type lasts at least as long as that lifetime.
    pub fn know(&mut self, t: Ty, l: Ty) {
        let t = self.norm(t);
        let l = self.rules.life(l);
        // That something for any lifetimes lasts says nothing of what it's worked out from.
        let t = t.at_depth(0, &mut |t, _| (matches!(*t, Kind::Proj(..) | Kind::Opaque(..)) && t.loose()).then(Ty::unit));
        for n in self.names_in(t) {
            let world = self.world;
            self.rules.know(n, l, world);
        }
    }
    /// It has to last at least as long as that.
    pub fn lasts(&mut self, t: Ty, l: Ty) {
        // For any at all is forever.
        let l = if l.has(FOR) { 0 } else { self.rules.life(l) };
        let t = self.norm(t);
        self.lasts_n(t, l);
    }
    fn lasts_n(&mut self, t: Ty, l: u32) {
        let at = self.at;
        for p in self.parts_that_last(t) {
            match *p {
                Kind::Proj(..) | Kind::Opaque(..) if self.open(p) => {
                    let said = self.said_to_last(p);
                    let from = self.worked_out_from(p);
                    self.rules.unsure(p, said, from, l, at);
                }
                _ => {
                    let n = self.number(p);
                    self.rules.lasts(n, l, at);
                }
            }
        }
    }
    /// The lifetimes and names in a type, all of which have to last for it to last.
    fn parts_that_last(&self, t: Ty) -> Vec<Ty> {
        fn look(names: &dyn Names, t: Ty, out: &mut Vec<Ty>) {
            if !matters(names, t) && !t.is_life() {
                return;
            }
            match *t {
                Kind::At(Life::Any(..)) | Kind::Param(u32::MAX, _) => {}
                // One for any lifetimes, in a `for<..>` in here, has no name of its own. It lasts if all does that it's worked out from.
                Kind::Proj(..) | Kind::Opaque(..) if t.loose() => t.parts().iter().for_each(|t| look(names, *t, out)),
                Kind::At(_) | Kind::Param(..) | Kind::Proj(..) | Kind::Opaque(..) => {
                    if !out.contains(&t) {
                        out.push(t);
                    }
                }
                // How many there are is only a number.
                Kind::Array(x, _) => look(names, x, out),
                Kind::Closure(c, args) => {
                    let c = closed(c);
                    c.held.iter().for_each(|h| look(names, h.put(args, c.types), out));
                }
                _ => t.parts().iter().for_each(|t| look(names, *t, out)),
            }
        }
        let mut out = vec![];
        look(self.names, t, &mut out);
        out
    }
    fn names_in(&mut self, t: Ty) -> Vec<u32> {
        self.parts_that_last(t).into_iter().map(|p| self.number(p)).collect()
    }
    /// Whether something in it is still to be found out.
    fn open(&self, t: Ty) -> bool {
        let mut open = false;
        t.walk(&mut |t| open |= matches!(*t, Kind::At(Life::Open(_))));
        open
    }
    /// The number of a lifetime, or of a type that is only a name here.
    fn number(&mut self, t: Ty) -> u32 {
        if t.is_life() {
            return self.rules.life(t);
        }
        if let Kind::Param(..) = *t {
            return self.rules.name(t, None).0;
        }
        let from = self.worked_out_from(t);
        let (n, new) = self.rules.name(t, from);
        if new {
            for l in self.said_to_last(t) {
                let world = self.rules.world_of(n);
                self.rules.know(n, l, world);
            }
        }
        n
    }
    /// The type of a trait lasts as long as all that it's worked out from. What a call returns doesn't: whoever is called can
    /// make that from something that its own type doesn't say.
    fn worked_out_from(&mut self, t: Ty) -> Option<Vec<u32>> {
        match *t {
            Kind::Proj(tr, ..) if matches!(self.names.trait_(tr).is, Known::Call(_)) => None,
            _ => Some(t.parts().iter().flat_map(|t| self.names_in(*t)).collect()),
        }
    }
    /// How long the trait or function says that a type lasts.
    fn said_to_last(&mut self, t: Ty) -> Vec<u32> {
        let (lasts, args, n) = match *t {
            Kind::Proj(tr, name, args) => {
                let tr = self.names.trait_(tr);
                (tr.types.iter().find(|a| a.name == name).map_or(&[][..], |a| &a.lasts), args, tr.contract.bounds.types)
            }
            Kind::Opaque(f, n, args) => {
                let f = self.names.func(f);
                (&f.hides[n as usize].lasts[..], args, f.contract.bounds.types)
            }
            _ => return vec![],
        };
        lasts.iter().map(|l| l.put(args, n)).filter(|l| !l.has(FOR)).map(|l| self.rules.life(l)).collect()
    }

    // ---- Lifetimes ----

    pub fn fresh(&mut self) -> Ty {
        self.rules.add(Is::Open, self.world)
    }
    /// One that nothing is known of here.
    pub fn given(&mut self) -> Ty {
        self.rules.add(Is::Given, 0)
    }
    /// All lifetimes in a type that something borrowed can flow into.
    pub fn lives_in(&self, t: Ty) -> Vec<u32> {
        let mut out = vec![];
        fn look(names: &dyn Names, r: &Rules, t: Ty, out: &mut Vec<u32>) {
            match *t {
                Kind::At(Life::Any(..)) => {}
                Kind::At(_) => {
                    let n = r.life(t);
                    if !out.contains(&n) {
                        out.push(n);
                    }
                }
                Kind::Closure(c, args) => {
                    let c = closed(c);
                    c.held.iter().for_each(|h| look(names, r, h.put(args, c.types), out));
                }
                _ if matters(names, t) => t.parts().iter().for_each(|t| look(names, r, *t, out)),
                _ => {}
            }
        }
        look(self.names, &self.rules, t, &mut out);
        out
    }
    /// The parts of a `for<..>`, with these lifetimes for those that can be any.
    fn opened(&mut self, l: &[Ty], new: &mut dyn FnMut(&mut Self) -> Ty) -> Vec<Ty> {
        let mut with: Vec<Option<Ty>> = vec![];
        l.iter().map(|t| t.open(&mut |n| {
            while with.len() <= n as usize {
                with.push(None);
            }
            *with[n as usize].get_or_insert_with(|| new(self))
        })).collect()
    }
    /// For some lifetimes, which are to be found out.
    fn for_some(&mut self, l: &[Ty]) -> Vec<Ty> {
        self.opened(l, &mut |s| s.fresh())
    }
    /// Does something with the parts of a `for<..>` that has to be right for any lifetimes. Those with which the first `exist`
    /// of these can't exist don't count, because whoever calls it shows that they do. Nor do those with which a type of a trait
    /// can't be named: whoever puts a lifetime in there shows what that asks for, in `projected`.
    fn for_all<R>(&mut self, l: &[Ty], exist: usize, f: impl FnOnce(&mut Self, &[Ty]) -> R) -> R {
        if !l.iter().any(|t| t.has(FOR)) {
            return f(self, l);
        }
        let was = self.world;
        self.world = self.rules.inside(was);
        let world = self.world;
        let l = self.opened(l, &mut |s| s.rules.add(Is::All, world));
        self.asked(&l, world).into_iter().for_each(|(_, a, l)| self.know(a, l));
        l.iter().take(exist).for_each(|t| self.assume_exists(*t, false));
        let r = f(self, &l);
        self.world = was;
        r
    }

    /// Does something that has to be right for any so many lifetimes.
    pub fn for_any(&mut self, n: usize, f: impl FnOnce(&mut Self, &[Ty])) {
        let was = self.world;
        self.world = self.rules.inside(was);
        let world = self.world;
        let l: Vec<Ty> = (0..n).map(|_| self.rules.add(Is::All, world)).collect();
        f(self, &l);
        self.world = was;
    }

    // ---- Types ----

    /// The type with a lifetime wherever there can be one, for which it can exist.
    pub fn fill(&mut self, t: Ty) -> Ty {
        let t = self.filled(t, 0, &mut |s, _| s.fresh());
        self.exists(t);
        t
    }
    /// Which one is for `new` to say, that is told in how many `for<..>` it is.
    pub fn filled(&mut self, t: Ty, depth: u16, new: &mut dyn FnMut(&mut Self, u16) -> Ty) -> Ty {
        if self.plain(t) {
            return t;
        }
        match *t {
            Kind::Ref(m, x) => {
                let l = new(self, depth);
                let x = self.filled(x, depth, new);
                mk(Kind::In(l, x.refer(m)))
            }
            Kind::Dyn(b) => {
                let b = b.iter().map(|b| {
                    let tr = self.names.trait_(b.of);
                    if let Known::Call(_) = tr.is {
                        let l = self.any_call(&[b.args[0], b.binds.first().map_or(Ty::unit(), |x| x.1)], depth, new);
                        return DynBound { of: b.of, args: list(&l[..1]), binds: keep_all(b.binds.iter().map(|x| (x.0, l[1])).collect()) };
                    }
                    DynBound {
                        of: b.of,
                        args: self.filled_all(b.args, depth + 1, new, tr.contract.bounds.lives.len()),
                        binds: keep_all(b.binds.iter().map(|(n, t)| (*n, self.filled(*t, depth + 1, new))).collect()),
                    }
                }).collect();
                let l = new(self, depth);
                mk(Kind::In(l, mk(Kind::Dyn(keep_all(b)))))
            }
            Kind::Ptr(m, x) => self.filled(x, depth, new).ptr(m),
            Kind::Slice(x) => self.filled(x, depth, new).slice(),
            Kind::Array(x, n) => mk(Kind::Array(self.filled(x, depth, new), n)),
            Kind::Tuple(l) => mk(Kind::Tuple(self.filled_all(l, depth, new, 0))),
            Kind::FnDef(f, l) => mk(Kind::FnDef(f, self.filled_all(l, depth, new, 0))),
            Kind::Adt(_, l) | Kind::Closure(_, l) | Kind::Proj(_, _, l) | Kind::Opaque(_, _, l) => {
                let l = self.filled_all(l, depth, new, own_lives(self.names, t));
                mk(match *t {
                    Kind::Adt(a, _) => Kind::Adt(a, l),
                    Kind::Closure(c, _) => Kind::Closure(c, l),
                    Kind::Proj(tr, n, _) => Kind::Proj(tr, n, l),
                    Kind::Opaque(f, n, _) => Kind::Opaque(f, n, l),
                    _ => unreachable!(),
                })
            }
            Kind::Fn(a, l, r) => {
                let l = self.any_call(&[l, &[r]].concat(), depth, new);
                mk(Kind::Fn(a, list(&l[..l.len() - 1]), l[l.len() - 1]))
            }
            _ => t,
        }
    }
    fn filled_all(&mut self, l: Tys, depth: u16, new: &mut dyn FnMut(&mut Self, u16) -> Ty, lives: usize) -> Tys {
        let mut out: Vec<Ty> = l.iter().map(|t| self.filled(*t, depth, new)).collect();
        out.extend((0..lives).map(|_| new(self, depth)));
        list(&out)
    }
    /// What something that can be called takes and returns. If it takes one lifetime, that's what it returns.
    fn any_call(&mut self, l: &[Ty], depth: u16, new: &mut dyn FnMut(&mut Self, u16) -> Ty) -> Vec<Ty> {
        let depth = depth + 1;
        if !self.guess {
            return l.iter().map(|t| self.filled(*t, depth, new)).collect();
        }
        let (ret, params) = l.split_last().unwrap();
        let mut n = 0;
        let mut out: Vec<Ty> = params.iter().map(|t| self.filled(*t, depth, &mut |_, d| {
            n += 1;
            mk(Kind::At(Life::Any(d - depth, n - 1)))
        })).collect();
        out.push(match n {
            1 => self.filled(*ret, depth, &mut |_, d| mk(Kind::At(Life::Any(d - depth, 0)))),
            _ => self.filled(*ret, depth, new),
        });
        out
    }
    /// Whether there is no place for a lifetime in a type.
    fn plain(&self, t: Ty) -> bool {
        static ALL: Memo<Ty, bool> = Memo::new();
        match *t {
            Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Str | Kind::Never | Kind::Param(..) | Kind::Const(_) | Kind::Error => true,
            Kind::Ref(..) | Kind::Dyn(_) => false,
            _ => ALL.get(&t).unwrap_or_else(|| ALL.put(t, own_lives(self.names, t) == 0 && t.parts().iter().all(|t| self.plain(*t)))),
        }
    }

    // ---- What someone wrote in a body ----

    /// That type here. `new` says which lifetime it is where none was written.
    pub fn written(&mut self, t: Ty, new: &mut dyn FnMut(&mut Self) -> Ty) -> Ty {
        let t = t.fold(&mut |t| match *t {
            Kind::At(Life::Open(_)) => Some(new(self)),
            // Nothing can be looked up for what isn't written.
            Kind::Proj(..) if t.has(ERROR) => Some(Ty::error()),
            _ => (!t.has(LIFE)).then_some(t),
        });
        let t = t.put(&self.all, self.types as usize);
        self.norm(t)
    }
    /// The type of something of which someone wrote the type: just that, and where a part wasn't written, all that fits.
    pub fn as_written(&mut self, said: Ty, plain: Ty) -> Ty {
        let t = self.written(said, &mut |s| s.fresh());
        if !t.has(ERROR) && t.erase() == plain {
            self.exists(t);
            return t;
        }
        let mine = self.guessed(plain);
        self.relate(mine, t, SAME);
        mine
    }
    /// What something generic is used with is what someone wrote there.
    fn is_written(&mut self, all: &[Ty], types: usize, me: Option<Ty>, said: Option<&Said>) {
        let Some(said) = said else { return };
        let (t, l) = all.split_at(types);
        for (mine, t) in t.iter().zip(said.types).chain(l.iter().zip(said.lives)) {
            let t = self.written(*t, &mut |s| s.fresh());
            self.relate(*mine, t, SAME);
        }
        if let (Some(me), Some(t)) = (me, said.me) {
            let me = self.norm(me.put(all, types));
            let t = self.written(t, &mut |s| s.fresh());
            self.relate(me, t, SAME);
        }
    }
    /// A constant with these types: all that it's generic over.
    pub fn const_with(&mut self, it: &Const, types: &[Ty], said: Option<&Said>) -> Vec<Ty> {
        let b = &it.contract.bounds;
        let mut all = types.to_vec();
        all.extend(b.lives.iter().map(|_| self.fresh()));
        self.is_written(&all, b.types, it.me, said);
        self.show(&it.contract, &all);
        all
    }

    /// A value of the first type is used as the second, or as `how` says.
    pub fn relate(&mut self, a: Ty, b: Ty, how: u8) {
        if a == b || !self.step() {
            return;
        }
        if how == CONTRA {
            return self.relate(b, a, CO);
        }
        if a.is_life() && b.is_life() {
            let (x, y, at) = (self.rules.life(a), self.rules.life(b), self.at);
            self.rules.lasts(x, y, at);
            if how == SAME {
                self.rules.lasts(y, x, at);
            }
            return;
        }
        match (*a, *b) {
            (Kind::Never | Kind::Error, _) | (_, Kind::Error) => {}
            (_, Kind::Opaque(f, n, args)) if self.hides == Some(f) && !matches!(*a, Kind::Opaque(g, ..) if g == f) => self.hide(a, n, args),
            (Kind::In(l, x), Kind::In(m, y)) => {
                self.relate(l, m, how);
                self.relate(x, y, how);
            }
            (Kind::Ref(_, x), Kind::Ref(m, y)) | (Kind::Ptr(_, x), Kind::Ptr(m, y)) => self.relate(x, y, behind(m, x, y, how)),
            (Kind::Slice(x), Kind::Slice(y)) | (Kind::Array(x, _), Kind::Array(y, _)) => self.relate(x, y, how),
            (Kind::Tuple(l), Kind::Tuple(k)) if l.len() == k.len() => l.iter().zip(k).for_each(|(x, y)| self.relate(*x, *y, how)),
            (Kind::Adt(d, l), Kind::Adt(e, k)) if d == e && l.len() == k.len() => {
                for ((x, y), v) in l.iter().zip(k).zip(varies(self.names, d)) {
                    self.relate(*x, *y, if how == SAME { SAME } else { (*v).max(CO) });
                }
            }
            (Kind::Fn(_, l, _), Kind::Fn(_, k, _)) if l.len() == k.len() => {
                for (a, b) in [(a, b), (b, a)].into_iter().take(if how == SAME { 2 } else { 1 }) {
                    self.for_all(&b.parts(), usize::MAX, |s, to| {
                        let from = s.for_some(&a.parts());
                        from.iter().for_each(|t| s.exists(*t));
                        let n = l.len();
                        to[..n].iter().zip(&from).for_each(|(t, f)| s.relate(*t, *f, CO));
                        s.relate(from[n], to[n], CO);
                    });
                }
            }
            (Kind::Dyn(l), Kind::Dyn(k)) if l.iter().zip(k).all(|(x, y)| x.of == y.of) && l.len() == k.len() => {
                for (a, b) in [(a, b), (b, a)].into_iter().take(if how == SAME { 2 } else { 1 }) {
                    let exist = self.exist_in(k);
                    self.for_all(&b.parts(), exist, |s, to| {
                        let from = s.for_some(&a.parts());
                        // It can be said for fewer lifetimes now, and then nobody sees any more for which ones it was so.
                        from.iter().take(exist).for_each(|t| s.exists(*t));
                        from.iter().zip(to).for_each(|(x, y)| s.relate(*x, *y, SAME));
                    });
                }
            }
            (Kind::Closure(c, l), Kind::Closure(d, k)) if c == d && l.len() == k.len() => self.relate_all(l, k),
            (Kind::FnDef(c, l), Kind::FnDef(d, k)) if c == d && l.len() == k.len() => self.relate_all(l, k),
            (Kind::Opaque(c, n, l), Kind::Opaque(d, m, k)) if c == d && n == m && l.len() == k.len() => self.relate_all(l, k),
            (Kind::Proj(c, n, l), Kind::Proj(d, m, k)) if c == d && n == m && l.len() == k.len() => self.relate_all(l, k),
            _ if !a.has(LIFE) && !b.has(LIFE) => {}
            _ => self.never(format!("a `{}` can't be a `{}` here", a.erase(), b.erase())),
        }
    }
    /// How many of the parts of a `dyn` exist, because whoever uses it shows that: what its trait is for, and what a call returns.
    fn exist_in(&self, b: &[DynBound]) -> usize {
        if matches!(self.names.trait_(b[0].of).is, Known::Call(_)) { usize::MAX } else { b[0].args.len() }
    }
    fn relate_all(&mut self, l: Tys, k: Tys) {
        l.iter().zip(k).for_each(|(x, y)| self.relate(*x, *y, SAME));
    }
    /// What is really behind the `impl Trait` that this function returns can only hold on to what it says.
    fn hide(&mut self, t: Ty, n: u32, args: Tys) {
        while self.hidden.len() <= n as usize {
            self.hidden.push(None);
        }
        // It's the same everywhere.
        if let Some((was, _)) = self.hidden[n as usize] {
            return self.relate(t, was, SAME);
        }
        self.hidden[n as usize] = Some((t, args));
        let all = self.given();
        for t in args {
            self.know(*t, all);
        }
        self.lasts(t, all);
    }
    /// What a function says of the `impl Trait` that it returns has to be so for what that really is.
    pub fn show_hidden(&mut self, f: u32) {
        let f = self.names.func(f);
        let n = f.contract.bounds.types;
        for (i, h) in f.hides.iter().enumerate() {
            // Nobody gets one if the function never returns.
            let Some(Some((t, args))) = self.hidden.get(i).copied() else { continue };
            for p in &h.preds {
                let p = put_pred(*p, args, n);
                self.prove(p.fold(&mut |u| match *u {
                    Kind::Opaque(g, k, _) if Some(g) == self.hides && k as usize == i => Some(t),
                    _ => None,
                }));
            }
            for l in &h.lasts {
                self.lasts(t, l.put(args, n));
            }
        }
    }

    // ---- Reasons ----

    /// What is said of a type by what it is, with what follows from that.
    fn said_of(&mut self, t: Ty) -> Vec<Pred> {
        let mut out: Vec<Pred> = match *t {
            Kind::Proj(tr, name, args) => {
                let tr = self.names.trait_(tr);
                tr.types.iter().filter(|a| a.name == name).flat_map(|a| &a.preds).map(|p| put_pred(*p, args, tr.contract.bounds.types)).collect()
            }
            Kind::Opaque(f, n, args) => {
                let f = self.names.func(f);
                f.hides[n as usize].preds.iter().map(|p| put_pred(*p, args, f.contract.bounds.types)).collect()
            }
            Kind::In(_, d) => {
                let Kind::Dyn(b) = *d else { return vec![] };
                b.iter().flat_map(|b| self.says(b, t)).collect()
            }
            _ => return vec![],
        };
        let mut i = 0;
        while i < out.len() {
            if let Pred::Trait(t, args) = out[i] {
                let tr = self.names.trait_(t);
                for s in &tr.supers {
                    if let Some(s) = super_of(*s, args, tr) {
                        self.follows(out[i], s);
                        if !out.contains(&s) {
                            out.push(s);
                        }
                    }
                }
            }
            i += 1;
        }
        out
    }
    /// What a `dyn` says of itself, or of what is made into one.
    fn says(&self, b: &DynBound, me: Ty) -> Vec<Pred> {
        let args = list(&[&[me], b.args].concat());
        let mut out = vec![Pred::Trait(b.of, args)];
        for (n, ty) in b.binds {
            if let Some((owner, args)) = self.owner_of(b.of, args, *n) {
                out.push(Pred::Proj(owner, *n, args, *ty));
            }
        }
        out
    }
    /// Which trait really has a type of this name, among this one and those that it needs.
    fn owner_of(&self, t: u32, args: Tys, name: Sym) -> Option<(u32, Tys)> {
        let tr = self.names.trait_(t);
        if tr.types.iter().any(|a| a.name == name) {
            return Some((t, args));
        }
        tr.supers.iter().find_map(|p| if let Pred::Trait(u, _) = p {
            let Pred::Trait(_, a) = super_of(*p, args, tr)? else { return None };
            self.owner_of(*u, a, name)
        } else {
            None
        })
    }
    /// What is said here, in the signature or by the type itself, that is this without its lifetimes. If there is more than
    /// one, it's one that is the same with them.
    fn said(&mut self, args: Tys, want: impl Fn(&Pred) -> Option<Tys>) -> Option<Pred> {
        let plain = erase_all(args);
        let fits = |p: &Pred| want(p).is_some_and(|a| a.len() == args.len() && erase_all(a) == plain);
        let mut all: Vec<Pred> = self.env.iter().copied().filter(|p| fits(p)).collect();
        if all.is_empty() {
            all = self.said_of(args[0]).into_iter().filter(|p| fits(p)).collect();
        }
        all.iter().copied().find(|p| want(p) == Some(args)).or(all.first().copied())
    }
    /// Find out what is generic in the first, which is a part of the head of an impl or of something said, if it's the second.
    /// What that doesn't tell comes to `rest`.
    fn bind(&mut self, w: Ty, a: Ty, map: &mut Map<Ty, Ty>, rest: &mut Vec<(Ty, Ty)>) {
        if w == a && !w.has(PARAM) {
            return;
        }
        if matches!(*w, Kind::Param(i, _) if i != u32::MAX) {
            return match map.get(&w) {
                Some(b) => self.relate(*b, a, SAME),
                None => drop(map.insert(w, a)),
            };
        }
        if w.is_life() && a.is_life() {
            return self.relate(w, a, SAME);
        }
        let (x, y) = (w.parts(), a.parts());
        // What is in a `for<..>` of its own can't be told apart from here.
        if matches!(*w, Kind::Proj(..) | Kind::Fn(..) | Kind::Dyn(_)) || x.len() != y.len() || w.with_parts(&y) != a {
            return rest.push((w, a));
        }
        x.iter().zip(y).for_each(|(w, a)| self.bind(*w, a, map, rest));
    }
    /// Makes what is said for any lifetimes fit these arguments, and returns the rest of what it says.
    fn fit(&mut self, p: Pred, args: Tys) -> Pred {
        // Whoever said it has only shown it for those that can exist.
        if p.has(FOR) {
            args.iter().for_each(|t| self.exists(*t));
        }
        let (mut map, mut rest) = (Map::default(), vec![]);
        // Of these, only the lifetimes that can be any are open.
        let mut l = p.parts();
        let n = l.len();
        l.extend(self.when.get(&p).into_iter().flatten());
        let l = self.opened_as_names(&l);
        l.iter().zip(args).for_each(|(w, a)| self.bind(*w, *a, &mut map, &mut rest));
        let mut put = |s: &mut Self, t: Ty| t.fold(&mut |t| match *t {
            Kind::Param(i, _) if i >= FREE && i != u32::MAX => Some(*map.entry(t).or_insert_with(|| s.fresh())),
            _ => (!t.has(PARAM)).then_some(t),
        });
        let l: Vec<Ty> = l.iter().map(|t| put(self, *t)).collect();
        for (w, a) in rest {
            let w = put(self, w);
            self.relate(w, a, SAME);
        }
        self.show_when(&l[n..]);
        p.with_parts(&l[..n])
    }
    /// What is known for any lifetimes is used with these.
    fn show_when(&mut self, l: &[Ty]) {
        l.iter().for_each(|t| self.exists(*t));
    }
    /// The parts of a `for<..>`, where each lifetime that can be any has a name.
    fn opened_as_names(&self, l: &[Ty]) -> Vec<Ty> {
        l.iter().map(|t| t.open(&mut |n| mk(Kind::Param(FREE + n as u32, kw::Under)))).collect()
    }
    /// It has to be shown that this is so, for any lifetimes that it's for.
    pub fn prove(&mut self, p: Pred) {
        if !p.parts().iter().any(|t| matters(self.names, *t)) {
            // Without lifetimes, it's the same everywhere.
            static DONE: Memo<Pred, bool> = Memo::new();
            if DONE.get(&p).is_some() {
                return;
            }
            DONE.put(p, true);
        }
        if !self.step() {
            return;
        }
        self.depth += 1;
        // What is returned exists too, because whoever calls it shows that.
        let (Pred::Trait(t, args) | Pred::Proj(t, _, args, _)) = p;
        let exist = args.len() + matches!(self.names.trait_(t).is, Known::Call(_)) as usize;
        self.for_all(&p.parts(), exist, |s, l| match p {
            Pred::Trait(t, _) => {
                let args = s.norm_all(l);
                s.has(t, list(&args));
            }
            Pred::Proj(t, n, ..) => {
                let (ty, args) = l.split_last().unwrap();
                let found = s.norm(mk(Kind::Proj(t, n, list(args))));
                let ty = s.norm(*ty);
                s.relate(found, ty, SAME);
            }
        });
        self.depth -= 1;
    }
    fn has(&mut self, t: u32, args: Tys) {
        let it = self.names.trait_(t);
        if let Known::Call(how) = it.is {
            if let Some((params, _)) = self.call(args[0], how != Fns::Once) {
                return self.takes(args[1], &params);
            }
        }
        if let Some(p) = self.said(args, |p| if let Pred::Trait(u, w) = p { (*u == t).then_some(*w) } else { None }) {
            self.fit(p, args);
            // Nobody wrote an impl for a `dyn`, so nobody has shown yet what the trait asks for.
            if is_dyn(args[0]) {
                self.allowed(t, args);
            }
            return;
        }
        match self.why(t, args) {
            Some(Why::Impl(i, made)) => drop(self.by_impl(i, made, t, args)),
            Some(Why::Parts) => {
                let parts = match *args[0] {
                    Kind::Closure(c, with) => {
                        let c = closed(c);
                        put_all(&c.held, with, c.types)
                    }
                    Kind::Array(x, _) => vec![x],
                    _ => args[0].parts(),
                };
                parts.into_iter().for_each(|x| self.prove(Pred::Trait(t, list(&[x]))));
            }
            Some(Why::Plain) => {}
            Some(Why::Said | Why::Calls) | None => self.never(format!("nothing here says why `{}` is `{}`", args[0].erase(), it.name)),
        }
    }
    /// What a trait asks of what it's generic over, and says of its types.
    fn allowed(&mut self, t: u32, args: Tys) {
        let tr = self.names.trait_(t);
        let b = &tr.contract.bounds;
        for (a, l) in b.outlives.iter().filter(|o| !matches!(*o.0, Kind::Param(0, _))) {
            self.lasts(a.put(args, b.types), l.put(args, b.types));
        }
        for a in tr.types.iter().filter(|a| a.lives == 0) {
            a.preds.iter().for_each(|p| self.prove(put_pred(*p, args, b.types)));
            let ty = self.norm(mk(Kind::Proj(t, a.name, args)));
            a.lasts.iter().for_each(|l| self.lasts(ty, l.put(args, b.types)));
        }
        for p in &tr.supers {
            if let Pred::Trait(u, args) = put_pred(*p, args, b.types) {
                self.allowed(u, args);
            }
        }
    }
    fn why(&self, t: u32, args: Tys) -> Option<Why> {
        (self.whys)(t, erase_all(args))
    }
    /// An impl is why these have its trait. Returns what it's generic over here.
    fn by_impl(&mut self, i: u32, made: Tys, t: u32, args: Tys) -> Vec<Ty> {
        if let Some(all) = self.shown.get(&(t, args)) {
            return all.clone();
        }
        // If it has nothing that stands for any lifetime in it, then it's the same everywhere.
        let was = self.world;
        let far = self.is_far(args);
        if far {
            self.world = 0;
        }
        let it = self.names.imp(i);
        let b = &it.contract.bounds;
        let (_, with) = it.of.unwrap();
        let (mut map, mut rest) = (Map::default(), vec![]);
        with.iter().zip(args).for_each(|(w, a)| self.bind(*w, *a, &mut map, &mut rest));
        let mut all = vec![Ty::error(); b.types + b.lives.len()];
        for (p, a) in map {
            if let Kind::Param(i, _) = *p {
                all[if i >= LIVES { b.types + (i - LIVES) as usize } else { i as usize }] = a;
            }
        }
        for n in 0..all.len() {
            if all[n] == Ty::error() {
                all[n] = match made.get(n) {
                    Some(m) if n < b.types => self.fill(*m),
                    _ => self.fresh(),
                };
            }
        }
        // It can lead to itself, and then it's shown if the rest is.
        if far {
            self.shown.insert((t, args), all.clone());
        }
        for (w, a) in rest {
            let w = self.norm(w.put(&all, b.types));
            self.relate(w, a, SAME);
        }
        if self.step() {
            self.depth += 1;
            self.show(&it.contract, &all);
            self.depth -= 1;
        }
        self.world = was;
        all
    }
    fn is_far(&self, l: &[Ty]) -> bool {
        l.iter().all(|t| self.lives_in(*t).iter().all(|n| self.rules.world_of(*n) == 0))
    }
    fn takes(&mut self, given: Ty, params: &[Ty]) {
        match *given {
            Kind::Tuple(l) if l.len() == params.len() => l.iter().zip(params).for_each(|(a, p)| self.relate(*a, *p, CO)),
            _ => self.never("this isn't what it can be called with".into()),
        }
    }

    // ---- What can be called ----

    /// What something that can be called takes and returns, for one call. Both have to exist then, and what it needs has to be so.
    /// Not for something that gets that from an impl.
    pub fn call(&mut self, t: Ty, often: bool) -> Option<(Vec<Ty>, Ty)> {
        let (params, ret) = match *t {
            Kind::In(_, r) if matches!(*r, Kind::Ref(..)) => return self.call(r.parts()[0], true),
            Kind::Adt(a, args) if a == self.names.boxed() => return self.call(args[0], often),
            Kind::Fn(..) => {
                let mut l = self.for_some(&t.parts());
                let ret = l.pop()?;
                (l, ret)
            }
            Kind::FnDef(f, args) => return Some(self.call_fn(f, args, None)),
            Kind::Closure(c, args) => {
                let c = closed(c);
                let f = c.found.get()?;
                if often && f.once {
                    self.never("this closure returns something borrowed from itself, so it can only be called once".into());
                }
                let mut all = args.to_vec();
                all.extend((c.lives..f.all).map(|_| self.fresh()));
                for (a, b) in &f.needs {
                    self.lasts(a.put(&all, c.types), b.put(&all, c.types));
                }
                (put_all(&c.params, &all, c.types), f.ret.put(&all, c.types))
            }
            Kind::Param(..) | Kind::Proj(..) | Kind::Opaque(..) | Kind::In(..) => {
                let l = self.said_call(t)?;
                let l = self.for_some(&l);
                self.show_when(&l[2..]);
                let Kind::Tuple(params) = *l[0] else { return None };
                (params.to_vec(), l[1])
            }
            _ => return None,
        };
        let params = self.norm_all(&params);
        let ret = self.norm(ret);
        params.iter().for_each(|t| self.exists(*t));
        self.exists(ret);
        Some((params, ret))
    }
    /// What is said of how this can be called: a tuple of what it takes, what it returns, and what has to exist for that.
    fn said_call(&mut self, t: Ty) -> Option<Vec<Ty>> {
        let mut all = self.env.clone();
        all.extend(self.said_of(t));
        let plain = t.erase();
        let once = self.names.call_once();
        let with = all.iter().find_map(|p| match *p {
            Pred::Trait(u, w) if matches!(self.names.trait_(u).is, Known::Call(_)) && w[0].erase() == plain => Some((w, *p)),
            _ => None,
        })?;
        let (with, is) = with;
        let ret = all.iter().find_map(|p| match *p {
            Pred::Proj(u, _, w, ret) if u == once && w[1] == with[1] && w[0].erase() == plain => Some((ret, *p)),
            _ => None,
        });
        let when = [Some(is), ret.map(|r| r.1)].into_iter().flatten().filter_map(|p| self.when.get(&p)).flatten();
        Some([with[1], ret.map_or_else(|| mk(Kind::Proj(once, kw::Output, with)), |r| r.0)].into_iter().chain(when.copied()).collect())
    }
    /// A function by its name, with these types.
    pub fn call_fn(&mut self, f: u32, args: Tys, said: Option<&Said>) -> (Vec<Ty>, Ty) {
        let it = self.names.func(f);
        let b = &it.contract.bounds;
        let mut all = args.to_vec();
        all.extend(b.lives.iter().map(|_| self.fresh()));
        self.is_written(&all, b.types, it.me, said);
        // Also those that it only has in it.
        args.iter().for_each(|t| self.exists(*t));
        self.call_with(it, &all)
    }
    pub fn call_with(&mut self, it: &Func, all: &[Ty]) -> (Vec<Ty>, Ty) {
        let b = &it.contract.bounds;
        self.show(&it.contract, all);
        let params = put_all(it.params, all, b.types);
        (self.norm_all(&params), self.norm(it.ret.put(all, b.types)))
    }

    // ---- Types of traits ----

    pub fn norm_all(&mut self, l: &[Ty]) -> Vec<Ty> {
        l.iter().map(|t| self.norm(*t)).collect()
    }
    /// The type with all types of traits in it worked out, as far as they are known.
    pub fn norm(&mut self, t: Ty) -> Ty {
        if !t.has(PROJ) {
            return t;
        }
        match *t {
            Kind::Proj(tr, name, args) => {
                let args = self.norm_all(args);
                self.project(tr, name, list(&args))
            }
            Kind::Fn(..) => t.with_parts(&self.norm_inside(&t.parts(), None, true)),
            Kind::Dyn(b) => {
                let calls = matches!(self.names.trait_(b[0].of).is, Known::Call(_));
                t.with_parts(&self.norm_inside(&t.parts(), None, calls))
            }
            _ => t.with_parts(&self.norm_all(&t.parts())),
        }
    }
    /// The same for the parts of a `for<..>`, which leaves what can be any as it is. If only the first `n` are meant, the others
    /// say for which lifetimes those are so, and stay as they are. Otherwise nobody can see that any more, so what a type of a
    /// trait asks for has to be so for all, unless it's still there by its name or, with `exist`, follows from what it's
    /// worked out to, because whoever calls this shows that this exists.
    fn norm_inside(&mut self, l: &[Ty], n: Option<usize>, exist: bool) -> Vec<Ty> {
        if !l.iter().any(|t| t.has(FOR)) {
            return self.norm_all(l);
        }
        let mut any = vec![];
        let was = self.world;
        self.world = self.rules.inside(was);
        let world = self.world;
        let l = self.opened(l, &mut |s| {
            any.push(s.rules.add(Is::All, world));
            any[any.len() - 1]
        });
        let asked = self.asked(&l, world);
        let l = match n {
            Some(n) => {
                asked.into_iter().for_each(|(_, a, l)| self.know(a, l));
                [self.norm_all(&l[..n]), l[n..].to_vec()].concat()
            }
            None => {
                let l = self.norm_all(&l);
                for (t, a, to) in asked {
                    let t = self.norm(t);
                    if matches!(*t, Kind::Proj(..)) && is_in(t, &l) {
                        self.know(a, to);
                    }
                }
                if exist {
                    l.iter().for_each(|t| self.assume_exists(*t, false));
                }
                l
            }
        };
        self.world = was;
        // The same as before, with what can be any as it was.
        let mut seen = vec![];
        let l: Vec<Ty> = l.iter().map(|t| t.at_depth(0, &mut |t, depth| any.contains(&t).then(|| {
            let n = seen.iter().position(|s| *s == t).unwrap_or_else(|| {
                seen.push(t);
                seen.len() - 1
            });
            mk(Kind::At(Life::Any(depth, n as u16)))
        }))).collect();
        if l.iter().any(|t| self.lives_in(*t).iter().any(|n| self.rules.world_of(*n) == world)) {
            self.never("it can't be seen here for which lifetimes this can be called".into());
        }
        l
    }
    fn project(&mut self, t: u32, name: Sym, args: Tys) -> Ty {
        let same = mk(Kind::Proj(t, name, args));
        if let Some(t) = self.worked_out.get(&same) {
            return *t;
        }
        if !self.step() {
            return same;
        }
        let was = self.world;
        let far = self.is_far(args);
        if far {
            self.world = 0;
        }
        self.depth += 1;
        let ty = self.projected(t, name, args, same);
        self.depth -= 1;
        self.world = was;
        if far {
            self.worked_out.insert(same, ty);
        }
        ty
    }
    fn projected(&mut self, t: u32, name: Sym, args: Tys, same: Ty) -> Ty {
        let tr = self.names.trait_(t);
        let (types, lives) = (tr.contract.bounds.types, tr.contract.bounds.lives.len());
        let Some(own) = tr.types.iter().find(|a| a.name == name) else { return same };
        for (a, l) in &own.asks {
            self.lasts(a.put(args, types), l.put(args, types));
        }
        if let Some(p) = self.said(args, |p| if let Pred::Proj(u, n, w, _) = p { (*u == t && *n == name).then_some(*w) } else { None }) {
            let Pred::Proj(_, _, _, ty) = self.fit(p, args) else { return same };
            // It can be said to be itself, for other lifetimes.
            let again = matches!(*ty, Kind::Proj(u, n, w) if u == t && n == name && erase_all(w) == erase_all(args));
            return if again { ty } else { self.norm(ty) };
        }
        if let Known::Call(_) = tr.is {
            if !self.is_name(args[0]) {
                if let Some((params, ret)) = self.call(args[0], false) {
                    self.takes(args[1], &params);
                    return ret;
                }
            }
        }
        // Its own lifetimes are behind those of the trait.
        let (head, inner) = args.split_at((types + lives).min(args.len()));
        let head = list(head);
        if let Some(Why::Impl(i, made)) = self.why(t, head) {
            let it = self.names.imp(i);
            let mut all = self.by_impl(i, made, t, head);
            all.extend(inner);
            let ty = match (it.types.iter().find(|x| x.0 == name), own.usual) {
                (Some((_, ty)), _) => ty.put(&all, it.contract.bounds.types),
                (None, Some(ty)) => ty.put(args, types),
                _ => return same,
            };
            return self.norm(ty);
        }
        // It's only a name here, but one that has to be there.
        self.prove(Pred::Trait(t, head));
        same
    }
    /// Whether nothing is known of a type but what is said of it.
    fn is_name(&self, t: Ty) -> bool {
        matches!(*t, Kind::Param(..) | Kind::Proj(..) | Kind::Opaque(..))
    }

    /// Something of the first type is borrowed as if it's of the second.
    pub fn lend(&mut self, a: Ty, b: Ty, mutable: bool) {
        self.relate(a, b, behind(mutable, a, b, CO));
    }
    /// A pointer to something of a type becomes one to something that is only known by its trait or has a length that isn't known.
    pub fn unsize(&mut self, a: Ty, b: Ty, how: u8) {
        if a.is_life() || a.erase() == b.erase() {
            return self.relate(a, b, how);
        }
        match (*a, *b) {
            (Kind::In(l, x), Kind::In(m, y)) if matches!((*x, *y), (Kind::Ref(..), Kind::Ref(..)) | (Kind::Dyn(_), Kind::Dyn(_))) => {
                self.relate(l, m, CO);
                match (*x, *y) {
                    (Kind::Ref(_, x), Kind::Ref(mutable, y)) => self.unsize(x, y, if mutable { SAME } else { how }),
                    // It says less now.
                    (Kind::Dyn(l), Kind::Dyn(k)) => self.for_all(&y.parts(), self.exist_in(k), |s, to| {
                        let from = s.for_some(&x.parts());
                        from.iter().take(l[0].args.len()).for_each(|t| s.exists(*t));
                        if l[0].of != k[0].of {
                            s.never("this can't be made into another `dyn`".into());
                        }
                        from.iter().zip(to).for_each(|(x, y)| s.relate(*x, *y, SAME));
                    }),
                    _ => unreachable!(),
                }
            }
            (Kind::In(_, x), Kind::Ptr(..)) if matches!(*x, Kind::Ref(..)) => self.unsize(x, b, how),
            (Kind::Ref(_, x) | Kind::Ptr(_, x), Kind::Ptr(m, y)) => self.unsize(x, y, if m { SAME } else { how }),
            (Kind::Array(x, _), Kind::Slice(y)) => self.relate(x, y, how),
            (_, Kind::In(l, d)) if matches!(*d, Kind::Dyn(_)) => {
                let Kind::Dyn(bounds) = *d else { return };
                self.lasts(a, l);
                // From now on, what it says is all that is known, so all of that has to be so.
                bounds.iter().flat_map(|b| self.says(b, a)).collect::<Vec<_>>().into_iter().for_each(|p| self.prove(p));
            }
            (Kind::Adt(d, l), Kind::Adt(e, k)) if d == e && l.len() == k.len() => {
                // As in `relate`: what can change in there stays the same.
                for ((x, y), v) in l.iter().zip(k).zip(varies(self.names, d)) {
                    self.unsize(*x, *y, if how == SAME { SAME } else { (*v).max(CO) });
                }
            }
            _ => self.never(format!("a `{}` can't be made into a `{}`", a.erase(), b.erase())),
        }
    }
    /// What someone makes into another type with `as`, or what happens by itself without a step of its own.
    pub fn cast(&mut self, a: Ty, b: Ty) {
        match (*a, *b) {
            (Kind::Never | Kind::Error, _) | (_, Kind::Error) => {}
            // What is behind a pointer is for `unsafe` to know, but not how long a `dyn` lasts: that says what can be called.
            (Kind::Ptr(_, x), Kind::Ptr(_, y)) => self.cast_dyn(x, y),
            // An `unsafe fn` too, or one that is called in another way.
            (Kind::Fn(..), Kind::Fn(..)) => self.relate(a, b, CO),
            _ if a.erase() == b.erase() => self.relate(a, b, CO),
            (Kind::In(_, r), Kind::Ptr(m, y)) => match *r {
                Kind::Ref(_, x) => match *x {
                    _ if x.erase() == y.erase() => self.lend(x, y, m),
                    // The first of a list.
                    Kind::Array(x, _) if x.erase() == y.erase() => self.lend(x, y, m),
                    // Something else is for `unsafe` to know.
                    _ => {}
                },
                _ => self.never("this isn't a pointer".into()),
            },
            // Numbers, and pointers as numbers.
            (Kind::Int(_) | Kind::Float(_) | Kind::Bool | Kind::Char | Kind::Adt(..) | Kind::Ptr(..) | Kind::Fn(..) | Kind::FnDef(..) | Kind::In(..), Kind::Int(_) | Kind::Float(_) | Kind::Char) => {}
            (Kind::Int(_) | Kind::Fn(..) | Kind::FnDef(..), Kind::Ptr(..)) => {}
            _ => self.never(format!("nobody knows how a `{}` becomes a `{}`", a.erase(), b.erase())),
        }
    }
    fn cast_dyn(&mut self, x: Ty, y: Ty) {
        match (*x, *y) {
            _ if x.erase() != y.erase() => {}
            (Kind::In(..), Kind::In(..)) if is_dyn(x) => self.relate(x, y, CO),
            // It can be the last thing in a struct.
            (Kind::Adt(d, l), Kind::Adt(..)) => {
                let last = self.names.adt(d).contract.bounds.types.wrapping_sub(1);
                if let (Some(x), Kind::Adt(_, k)) = (l.get(last), *y) {
                    self.cast_dyn(*x, k[last]);
                }
            }
            _ => {}
        }
    }
    // ---- Which types to choose ----
    //
    // Where a body doesn't say which lifetimes something is for, this finds a good answer. A bad one can only make the rules
    // refuse something, because they have to hold for whatever is chosen here.

    /// What something that can be called takes and returns, where what it can take with any lifetime stays like that.
    pub fn call_as(&mut self, t: Ty) -> Option<(Vec<Ty>, Ty)> {
        let (mut l, ret) = self.call_as_said(t)?;
        l.push(ret);
        let mut l = self.norm_inside(&l, None, true);
        let ret = l.pop()?;
        Some((l, ret))
    }
    fn call_as_said(&mut self, t: Ty) -> Option<(Vec<Ty>, Ty)> {
        let any = |n: usize| mk(Kind::At(Life::Any(0, n as u16)));
        match *t {
            Kind::In(_, r) if matches!(*r, Kind::Ref(..)) => self.call_as_said(r.parts()[0]),
            Kind::Adt(a, args) if a == self.names.boxed() => self.call_as_said(args[0]),
            Kind::Fn(_, l, r) => Some((l.to_vec(), r)),
            Kind::FnDef(f, args) => {
                let it = self.names.func(f);
                let b = &it.contract.bounds;
                let mut all = args.to_vec();
                // Only what it's given can come with any lifetime.
                for n in 0..b.lives.len() {
                    let l = mk(Kind::Param(LIVES + n as u32, b.lives[n]));
                    all.push(if is_in(l, it.params) { any(n) } else { self.fresh() });
                }
                Some((put_deep(it.params, &all, b.types)?, put_deep(&[it.ret], &all, b.types)?[0]))
            }
            Kind::Closure(c, args) => {
                let c = closed(c);
                let f = c.found.get()?;
                // Only what the closure doesn't tie to anything else can be any lifetime.
                let mut new: Vec<Option<Ty>> = vec![None; f.all - c.lives];
                let mut returned = vec![];
                for (a, b) in &f.needs {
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
                let mut n = 0;
                for i in 0..new.len() {
                    if new[i].is_none() && is_in(mk(Kind::Param(LIVES + (c.lives + i) as u32, kw::Under)), &c.params) {
                        new[i] = Some(any(n));
                        n += 1;
                    }
                }
                for (a, b) in returned {
                    new[b] = new[a];
                }
                for t in &mut new {
                    t.get_or_insert_with(|| self.fresh());
                }
                let all: Vec<Ty> = args.iter().copied().chain(new.into_iter().flatten()).collect();
                Some((put_deep(&c.params, &all, c.types)?, put_deep(&[f.ret], &all, c.types)?[0]))
            }
            _ => {
                let l = self.said_call(t)?;
                let Kind::Tuple(params) = *l[0] else { return None };
                Some((params.to_vec(), l[1]))
            }
        }
    }
    /// Whether a closure ties lifetimes of what it takes to each other in a way that isn't seen from outside: `call_as`
    /// can't say then that it takes any.
    pub fn ties(&self, t: Ty) -> bool {
        let Kind::Closure(c, _) = *t else { return false };
        let c = closed(c);
        c.found.get().is_some_and(|f| f.needs.iter().any(|e| c.own(e.0) && c.own(e.1) && !f.returned(c, e)))
    }
    /// Something that can be called becomes a pointer to it, that says with which lifetimes.
    pub fn point(&mut self, t: Ty, to: Ty) {
        let Kind::Fn(_, l, _) = *to else { return self.never("this isn't a pointer to a function".into()) };
        self.for_all(&to.parts(), usize::MAX, |s, to| match s.call(t, true) {
            Some((params, ret)) => {
                to.iter().zip(params).for_each(|(a, p)| s.relate(*a, p, CO));
                s.relate(ret, to[l.len()], CO);
            }
            None => s.never("nothing says how this can be called".into()),
        });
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
            (_, Kind::Dyn([one, more @ ..])) if matches!(self.names.trait_(one.of).is, Known::Call(_)) => {
                let Some((params, ret)) = self.call_as(a) else { return self.fill(b) };
                let of = DynBound { of: one.of, args: list(&[Ty::tuple(&params)]), binds: keep_all(one.binds.iter().map(|x| (x.0, ret)).collect()) };
                let l = self.fresh();
                mk(Kind::In(l, mk(Kind::Dyn(keep_all([&[of], more].concat())))))
            }
            _ => self.fill(b),
        }
    }
    /// The types that a function is called with. What can be called has the lifetimes that its arguments say.
    pub fn types_for(&mut self, f: u32, types: Tys, given: &[Option<Ty>], said: Option<&Said>) -> Vec<Ty> {
        let params = self.names.func(f).params;
        types.iter().enumerate().map(|(i, t)| {
            if let Some(s) = said.and_then(|s| s.types.get(i)).filter(|s| **s != Ty::error()) {
                return self.as_written(*s, *t);
            }
            let found = self.can_call(*t).then(|| params.iter().zip(given).find_map(|(p, a)| found_in(*p, (*a)?, i as u32))).flatten();
            match found.filter(|a| a.erase() == *t && !a.loose()) {
                Some(a) => self.again(a),
                None => self.guessed(*t),
            }
        }).collect()
    }
    /// A type of which nothing is known, with something that can be called in it.
    pub fn guessed(&mut self, t: Ty) -> Ty {
        let mut said = vec![];
        if let Some(made) = self.made {
            made.walk(&mut |t| if matches!(*t, Kind::Fn(..)) && !t.loose() { said.push(t) });
        }
        let was = std::mem::replace(&mut self.guess, true);
        let new = self.filled(t, 0, &mut |s, _| s.fresh());
        self.guess = was;
        let new = new.fold(&mut |t| match *t {
            Kind::Fn(..) => said.iter().find(|s| s.erase() == t.erase()).copied(),
            _ => (!t.has(LIFE)).then_some(t),
        });
        self.again(new)
    }
    /// The same type with new lifetimes, except where it can be any. Those that were the same still are.
    pub fn again(&mut self, t: Ty) -> Ty {
        let mut new: Map<Ty, Ty> = Map::default();
        let t = t.fold(&mut |t| if t.is_life() && !t.has(FOR) { Some(*new.entry(t).or_insert_with(|| self.fresh())) } else { (!t.has(LIFE)).then_some(t) });
        self.exists(t);
        t
    }
    /// Whether something in a type can be called, so that it matters if that is for any lifetime.
    pub fn can_call(&self, t: Ty) -> bool {
        match *t {
            Kind::Fn(..) | Kind::Closure(..) => true,
            Kind::Dyn(b) => b.iter().any(|b| matches!(self.names.trait_(b.of).is, Known::Call(_))),
            _ => t.parts().iter().any(|t| self.can_call(*t)),
        }
    }
    /// All that doesn't hold.
    pub fn wrong(&mut self) -> Vec<Wrong> {
        let mut rules = std::mem::replace(&mut self.rules, Rules::new());
        let wrong = rules.solve(&mut |r, t| {
            std::mem::swap(r, &mut self.rules);
            let n = self.number(t);
            std::mem::swap(r, &mut self.rules);
            n
        });
        self.rules = rules;
        wrong
    }
    /// For whoever changes this.
    pub fn tell(&self, wrong: &[Wrong]) {
        if wrong.is_empty() && self.rules.never.is_empty() {
            return;
        }
        for w in wrong {
            eprintln!("{}: {} doesn't last as long as {}", w.at, self.rules.ty(w.a), self.rules.ty(w.b));
        }
        self.rules.never.iter().for_each(|n| eprintln!("{}: {}", n.0, n.1));
        self.env.iter().for_each(|p| eprintln!("  known: {p:?}"));
        self.rules.tell();
    }
}
/// Names from here on stand for a lifetime that can be any.
const FREE: u32 = 1 << 24;
/// What a trait needs, for these arguments of it. Not if that would have to be said for lifetimes from further out.
fn super_of(p: Pred, args: Tys, tr: &Trait) -> Option<Pred> {
    if args.iter().any(|a| a.has(FOR)) {
        return Some(p.with_parts(&put_deep(&p.parts(), args, tr.contract.bounds.types)?));
    }
    Some(put_pred(p, args, tr.contract.bounds.types))
}
/// As `put`, for arguments that belong to the `for<..>` that this is in. They can't go into another one in it.
fn put_deep(l: &[Ty], args: &[Ty], n: usize) -> Option<Vec<Ty>> {
    let mut fine = true;
    let l = l.iter().map(|t| t.at_depth(0, &mut |t, depth| match *t {
        Kind::Param(i, _) if i != u32::MAX => {
            let a = args.get(if i >= LIVES { n + (i - LIVES) as usize } else { i as usize }).copied()?;
            fine &= depth == 0 || !a.has(FOR);
            Some(a)
        }
        _ => (!t.has(PARAM)).then_some(t),
    })).collect();
    fine.then_some(l)
}
/// What the parameter `i` is in `a`, which is the same type as `p` with something for its parameters.
pub fn found_in(p: Ty, a: Ty, i: u32) -> Option<Ty> {
    if matches!(*p, Kind::Param(n, _) if n == i) {
        return Some(a);
    }
    let (x, y) = (p.parts(), a.parts());
    if x.len() != y.len() {
        return None;
    }
    x.into_iter().zip(y).find_map(|(p, a)| found_in(p, a, i))
}
fn is_in(l: Ty, all: &[Ty]) -> bool {
    let mut found = false;
    all.iter().for_each(|t| t.walk(&mut |t| found |= t == l));
    found
}
/// How many lifetimes a type has in its own list.
fn own_lives(names: &dyn Names, t: Ty) -> usize {
    match *t {
        Kind::Adt(a, _) => names.adt(a).contract.bounds.lives.len(),
        Kind::Closure(c, _) => closed(c).lives,
        Kind::Proj(tr, n, _) => {
            let tr = names.trait_(tr);
            tr.contract.bounds.lives.len() + tr.types.iter().find(|a| a.name == n).map_or(0, |a| a.lives)
        }
        Kind::Opaque(f, n, _) => names.func(f).hides[n as usize].holds.len(),
        _ => 0,
    }
}
